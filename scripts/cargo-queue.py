#!/usr/bin/python3 -I
"""Local build queue and build modes for cargo (#476).

One stdlib-only file, two roles.

* Shim: installed as a copy named `cargo` in front of the real one (see
  scripts/cargo-queue-install.sh). Heavy subcommands wait in a small local queue (one file per
  waiting cargo, held under flock), then run the real cargo inside a systemd user scope whose
  slice carries the limits of the current mode. Everything else goes straight to the real cargo.
* CLI: `cargo-queue.py mode [full|dev|background]`, `auto on|off`, `status [--json]`, `apply`,
  `profile-restore`. suivi.py imports this file to drive the same functions from the tracking page.

The numbers of the modes live only in MODES below. A queued build gets its job count from the mode
when it starts and keeps it; a live mode change only moves weight, memory, quota and affinity.

Disk guard (#648): below SF_DISK_FLOOR_KB of free space (40 GB) a queued heavy build is refused before it waits and
again when its turn comes; between the floor and SF_DISK_WARN_KB (80 GB) it runs with one warning line.
SF_CARGO_QUEUE=off skips it with the queue. A merge build (SF_CARGO_QUEUE_MERGE=1, deliver.sh) has rank 0 and the lower
SF_DISK_MERGE_FLOOR_KB (20 GB) and no -j limit (all cores, still in the slice). Seams: SF_DF_AVAIL_KB, SF_DF_AVAIL_FILE. Defaults mirrored from scripts/workflow-lib.sh.

Power profile (#477): a mode with a `profile` (FullIA: "performance") switches the GNOME power profile
on entering the mode, on mains only, and puts back the profile found on entry when the mode is left, unless
the user changed it in between. What was found lives in `profile.json` (see "power profile" below).
"""
import ctypes
import fcntl
import json
import os
import re
import signal
import subprocess
import sys
import time

# Per mode. slots: builds running at once. cpu_weight: CPUWeight of the slice (only matters under
# contention, so the GUI wins). cpu_quota_pct: percent of the whole machine (None = no cap).
# cpus: None or "ecore" (E-cores only, from /sys/devices/cpu_atom/cpus; ignored when absent).
# jobs: cargo/nextest/libtest job count given to a queued build (None = cargo's default).
# memory_high: MemoryHigh of the slice. fallback_nice: nice value when no systemd scope is possible.
# Measured 2026-11-06 (clean workspace build, power-saver 20 W): a 50 % CPUQuota was slower, used more
# energy and disturbed frames more than `-j 11`; E-cores only was the slowest; MemoryHigh 12G cost no
# time on a clean test build (anon memory of one test build is 5-6 GiB, the rest is cache). Two builds at
# once gain 14-19 % over two in a row; a third gains 6 % on plain builds and nothing on test builds. Table in #476.
# 2026-12-09 (#608): `dev` lowered from 11 to 6 jobs per build (2 x 6 = 12 of the 22 threads), because two
# builds of 11 slowed the desktop too much; not measured, the user judges the feel in use.
# cpu_quota_pct and cpus stay as knobs, unused by the current modes.
# profile: GNOME power profile set while the mode is effective (None = no link, no call at all). Measured
# 2026-11-06 on mains (#477): `performance` (32 W) against `balanced` (28 W) is 13-16 % faster alone and
# 21-33 % with two builds at once, for 3-8 % more energy and 6-14 C more; the fans reach 4800-5600 rpm.
MODES = {
    "full": {"slots": 2, "cpu_weight": 100, "cpu_quota_pct": None, "cpus": None, "jobs": None, "memory_high": "20G", "fallback_nice": 0,
             "profile": "performance"},
    "dev": {"slots": 2, "cpu_weight": 20, "cpu_quota_pct": None, "cpus": None, "jobs": 6, "memory_high": "20G", "fallback_nice": 10,
            "profile": None},
    "background": {"slots": 1, "cpu_weight": 10, "cpu_quota_pct": None, "cpus": None, "jobs": 6, "memory_high": "12G", "fallback_nice": 19,
                   "profile": None},
}
# Queue classes (#517). A ticket's name carries its rank (`w-<rank>-<ns>-<pid>`; snapshot and suivi.py parse it):
# 0 = typed by the user or SF_CARGO_QUEUE=first, then the rank of the class. Lower rank starts first, ties by arrival.
# small_lane: may use the extra slot of the small lane (background mode only, see `small_lane_free`).
# ages: a waiter of the class counts as rank 1 once it has waited SF_CARGO_QUEUE_AGE seconds (default 300).
# jobs: None = the mode's jobs. `low` (#523, the template refresh, SF_CARGO_QUEUE_CLASS=low only): rank 3, always
# behind every other waiter even typed at a tty, never ages (#573), never in `background` mode (LOW_NEVER_MODES),
# where it never heads the queue either, -j2.
CLASSES = {
    "small": {"rank": 1, "small_lane": True, "ages": False, "jobs": None},
    "big": {"rank": 2, "small_lane": False, "ages": True, "jobs": None},
    "low": {"rank": 3, "small_lane": False, "ages": False, "jobs": 2},
}
LOW_NEVER_MODES = ("background",)   # a low build stays queued there, even with a free slot and nobody waiting
LANE_MODES = ("background",)    # the small lane exists only here: 1 slot + 1 small lane (#476 ruled out a third build)
LANE_MIN_MEM_KB = 4 * 1024 * 1024
WAIT_LOG_MAX = 1024 * 1024
DEFAULT_MODE = "dev"
SLICE = "sfbuild.slice"     # no dash: a dash would nest the slice under another one
MARKER = "SF_CARGO_QUEUE_HELD"

# Disk guard (#648). MIRROR of scripts/workflow-lib.sh (SF_DISK_*_KB; the shell file is the one place that
# documents them, suivi.py mirrors them too, and scripts/cargo-queue-test.py checks the three defaults agree).
# Free space below the floor refuses every queued heavy build; between floor and warn: one warning line.
# A merge build (SF_CARGO_QUEUE_MERGE=1, set by scripts/deliver.sh) has the lower merge floor and rank 0.
DISK_WARN_KB = 80 * 1024 * 1024
DISK_FLOOR_KB = 40 * 1024 * 1024
DISK_MERGE_FLOOR_KB = 20 * 1024 * 1024

HEAVY = {"build", "b", "check", "c", "clippy", "test", "t", "bench", "nextest", "run", "r", "doc", "d",
         "rustc", "rustdoc", "fix", "install", "miri"}
GLOBAL_WITH_VALUE = {"--color", "--config", "-Z", "-C"}
HELP_FLAGS = {"--help", "-h", "--version", "-V", "--list"}
FORWARDED = (signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT)
AWAY_MS = 600000


# ---------------------------------------------------------------- paths and state
def state_dir():
    d = os.environ.get("SF_CARGO_QUEUE_DIR")
    if d:
        return d
    base = os.environ.get("XDG_STATE_HOME") or os.path.join(os.path.expanduser("~"), ".local", "state")
    return os.path.join(base, "stokesforge", "cargo-queue")


def slice_name():
    return os.environ.get("SF_CARGO_QUEUE_SLICE") or SLICE


def installed_path():
    p = os.environ.get("SF_CARGO_QUEUE_INSTALLED")
    if p:
        return p
    return os.path.join(os.path.expanduser("~"), ".local", "share", "stokesforge", "cargo-queue", "bin", "cargo")


def poll_seconds():
    return float(os.environ.get("SF_CARGO_QUEUE_POLL", "0.5"))


def write_atomic(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = "%s.%d.tmp" % (path, os.getpid())
    with open(tmp, "w") as f:
        f.write(text)
    os.replace(tmp, path)


def read_state():
    try:
        with open(os.path.join(state_dir(), "mode.json")) as f:
            d = json.load(f)
        if not isinstance(d, dict):
            d = {}
    except (OSError, ValueError):
        d = {}
    sel = d.get("selected") if d.get("selected") in MODES else DEFAULT_MODE
    eff = d.get("effective") if d.get("effective") in MODES else sel
    return {"selected": sel, "auto": bool(d.get("auto")), "effective": eff, "why": str(d.get("why") or "selected")}


def write_state(st):
    write_atomic(os.path.join(state_dir(), "mode.json"), json.dumps(st, sort_keys=True) + "\n")


def effective_mode():
    return read_state()["effective"]


# ---------------------------------------------------------------- power profile (#477)
# net.hadess.PowerProfiles on the system bus. Never raises, never prompts, never waits long: a refusal ends
# as a note code in profile.json. The record is the only memory: absent = nothing to put back.
#   {"set": "performance", "found": "balanced", "wrote": true}   we wrote `set` over `found`
#   {"wrote": false, "note": "..."}                             we touched nothing (already set, failure, hands off)
#   {"wrote": false, "waiting": "balanced"}                     FullIA on battery; `balanced` was active: enter on mains
# Level based and idempotent: effective mode with a profile and no record = entry; effective mode without one
# and a record = exit; anything else makes no call. Always called under ModeLock.
# While the mode has a profile the tick (follow=True) also follows the power source, record in hand: mains =
# `set`, battery = `found`. The user's own change always wins: a profile other than the one we expect ends our
# part (record {"wrote": false}) until the mode is left. No record = no entry from the tick (upgrade rule).
PROFILES = ("power-saver", "balanced", "performance")
PROFILE_NOTES = {"read-failed": "cannot read the power profile; left as it is",
                 "write-failed": "the power profile change was refused; left as it is",
                 "restore-failed": "cannot put the power profile back; will retry"}
PROFILE_BUS = ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles")


def profile_enabled():
    """SF_CARGO_QUEUE_PROFILE=on|off overrides; by default on only for the real state (no SF_CARGO_QUEUE_DIR)."""
    v = os.environ.get("SF_CARGO_QUEUE_PROFILE")
    return v == "on" if v in ("on", "off") else not os.environ.get("SF_CARGO_QUEUE_DIR")


def profile_timeout():
    try:
        return max(0.1, float(os.environ.get("SF_CARGO_QUEUE_PROFILE_TIMEOUT", "5")))
    except ValueError:
        return 5.0


def busctl(*args):
    """(returncode, stdout); returncode None when the call timed out, 127 when it cannot run."""
    t = profile_timeout()
    cmd = ["busctl", "--system", "--allow-interactive-authorization=false", "--timeout=%d" % max(1, int(t)), *args]
    try:
        r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=t)
    except subprocess.TimeoutExpired:
        return None, ""
    except (OSError, subprocess.SubprocessError):
        return 127, ""
    return r.returncode, r.stdout


def read_profile():
    """The active profile name, or None when it cannot be read or is not one of the three known names."""
    rc, out = busctl("get-property", *PROFILE_BUS, "ActiveProfile")
    m = re.fullmatch(r'\s*s\s+"([a-z-]+)"\s*', out) if rc == 0 else None
    return m.group(1) if m and m.group(1) in PROFILES else None


def write_profile(name):
    """'ok', 'fail' (refused or cannot run) or 'timeout' (outcome unknown)."""
    if name not in PROFILES:
        return "fail"
    rc, _ = busctl("set-property", *PROFILE_BUS, "ActiveProfile", "s", name)
    return "timeout" if rc is None else "ok" if rc == 0 else "fail"


def profile_record_path():
    return os.path.join(state_dir(), "profile.json")


def read_profile_record():
    """The record, or None (absent or corrupt: nothing to put back)."""
    try:
        with open(profile_record_path()) as f:
            d = json.load(f)
    except (OSError, ValueError):
        return None
    if not isinstance(d, dict) or not isinstance(d.get("wrote"), bool):
        return None
    if d["wrote"] and not (d.get("set") in PROFILES and d.get("found") in PROFILES):
        return None
    return {"wrote": d["wrote"], "set": d.get("set"), "found": d.get("found"),
            "waiting": d.get("waiting") if d.get("waiting") in PROFILES else None,
            "note": d.get("note") if d.get("note") in PROFILE_NOTES else ""}


def save_profile_record(rec):
    write_atomic(profile_record_path(), json.dumps(rec, sort_keys=True) + "\n")


def drop_profile_record():
    try:
        os.unlink(profile_record_path())
    except OSError:
        pass


def profile_enter(want):
    if read_on_battery():       # FullIA on battery: nothing written; remember what is active for the way back to mains
        current = read_profile()
        return save_profile_record({"wrote": False} if current is None else {"wrote": False, "waiting": current})
    found = read_profile()
    if found is None:
        return save_profile_record({"wrote": False, "note": "read-failed"})
    if found == want:
        return save_profile_record({"wrote": False})
    save_profile_record({"wrote": True, "set": want, "found": found})      # write-ahead: a crash leaves the trace
    if write_profile(want) == "fail":
        save_profile_record({"wrote": False, "note": "write-failed"})
    # a timeout keeps wrote:true: the exit compares the current profile before writing anything


def profile_exit(rec):
    if not rec["wrote"]:
        return drop_profile_record()
    current = read_profile()
    if current is None:
        return save_profile_record(dict(rec, note="restore-failed"))
    if current != rec["set"]:       # the user changed it in between (or it never took): not ours to touch
        return drop_profile_record()
    if write_profile(rec["found"]) == "ok":
        return drop_profile_record()
    save_profile_record(dict(rec, note="restore-failed"))


def profile_follow(want, rec):
    """The tick, with a record and a mode that has a profile: battery puts `found` back, mains sets `want`."""
    if rec["wrote"]:
        if not read_on_battery():
            return
        current = read_profile()
        if current is None:
            return save_profile_record(dict(rec, note="restore-failed"))
        if current != rec["set"]:
            return save_profile_record({"wrote": False})
        if write_profile(rec["found"]) == "ok":
            return save_profile_record({"wrote": False, "waiting": rec["found"]})
        return save_profile_record(dict(rec, note="restore-failed"))
    if rec["waiting"] and not read_on_battery():
        current = read_profile()
        if current is None:
            return
        if current == rec["waiting"]:
            return profile_enter(want)
        save_profile_record({"wrote": False})


def sync_profile(effective, allow_enter=True, follow=False):
    """Bring the power profile in line with the effective mode (None: no mode, put back). Call under ModeLock.
    Never raises."""
    if not profile_enabled():
        return
    try:
        want = MODES[effective].get("profile") if effective else None
        rec = read_profile_record()
        if want and rec is None:
            if allow_enter:
                profile_enter(want)
        elif not want and rec is not None:
            profile_exit(rec)
        elif want and follow:
            profile_follow(want, rec)
    except Exception:
        pass


class ModeLock:
    """Serialises every writer of mode.json and profile.json, threads included (one fd per open). Readers
    never take it. Never held inside QueueLock, and busctl is never called inside QueueLock."""

    def __enter__(self):
        os.makedirs(state_dir(), exist_ok=True)
        self.fd = os.open(os.path.join(state_dir(), "mode.lock"), os.O_CREAT | os.O_RDWR, 0o600)
        fcntl.flock(self.fd, fcntl.LOCK_EX)
        return self

    def __exit__(self, *a):
        os.close(self.fd)


def profile_note():
    """Note code of the record ('' when none): what the page and the CLI report."""
    rec = read_profile_record()
    return rec["note"] if rec else ""


# ---------------------------------------------------------------- applying a mode
def nproc():
    return os.cpu_count() or 1


def cpu_list(text):
    out = []
    for part in text.strip().split(","):
        if not part:
            continue
        a, _, b = part.partition("-")
        out.extend(range(int(a), int(b or a) + 1))
    return out


def mode_cpus(mode):
    """CPU set for the mode, or None for 'all'."""
    if MODES[mode].get("cpus") != "ecore":
        return None
    try:
        with open("/sys/devices/cpu_atom/cpus") as f:
            return cpu_list(f.read()) or None
    except (OSError, ValueError):
        return None


def all_cpus():
    try:
        with open("/sys/devices/system/cpu/online") as f:
            return cpu_list(f.read())
    except (OSError, ValueError):
        return list(range(nproc()))


def slice_properties(mode):
    m = MODES[mode]
    quota = "" if m["cpu_quota_pct"] is None else "%d%%" % (nproc() * m["cpu_quota_pct"])
    return ["CPUWeight=%d" % m["cpu_weight"], "CPUQuota=" + quota, "MemoryHigh=%s" % m["memory_high"]]


def apply_slice(mode):
    """Set the slice limits for `mode` on the user manager. True when it worked."""
    try:
        r = subprocess.run(["systemctl", "--user", "set-property", "--runtime", slice_name(), *slice_properties(mode)],
                           stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15)
        return r.returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def slice_cgroup_dir():
    """Directory of the slice in the cgroup tree, from the user manager's own path."""
    try:
        with open("/proc/self/cgroup") as f:
            line = [x for x in f.read().splitlines() if x.startswith("0::")][0]
    except (OSError, IndexError):
        return None
    parts = line[3:].split("/")
    for i, p in enumerate(parts):
        if p.startswith("user@") and p.endswith(".service"):
            root = os.environ.get("SF_CARGO_QUEUE_CGROOT", "/sys/fs/cgroup")
            return os.path.join(root, *parts[:i + 1], slice_name())
    return None


def cgroup_pids(d):
    pids = []
    for base, _dirs, _files in os.walk(d):
        try:
            with open(os.path.join(base, "cgroup.procs")) as f:
                pids += [int(x) for x in f.read().split()]
        except (OSError, ValueError):
            pass
    return pids


def move_running(mode):
    """Put the threads of the slice's processes on the CPU set of `mode`. Returns how many were set."""
    d = slice_cgroup_dir()
    if not d or not os.path.isdir(d):
        return 0
    cpus = mode_cpus(mode) or all_cpus()
    n = 0
    for pid in cgroup_pids(d):
        try:
            tids = [int(t) for t in os.listdir("/proc/%d/task" % pid)]
        except (OSError, ValueError):
            continue
        for tid in tids:
            try:
                os.sched_setaffinity(tid, cpus)
                n += 1
            except OSError:
                pass
    return n


def apply_mode(mode):
    ok = apply_slice(mode)
    move_running(mode)
    return ok


# ---------------------------------------------------------------- auto variation
def auto_decide(selected, idle_ms, on_battery, away_ms=AWAY_MS):
    """(mode, why): battery wins, then an absent user, else the selected mode. idle_ms None = unknown."""
    if on_battery:
        return "background", "battery"
    if idle_ms is not None and idle_ms >= away_ms:
        return "full", "away"
    return selected, "selected"


def read_idle_ms():
    try:
        r = subprocess.run(["gdbus", "call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor",
                            "--object-path", "/org/gnome/Mutter/IdleMonitor/Core",
                            "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"],
                           stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.SubprocessError):
        return None
    m = re.search(r"uint64\s+(\d+)", r.stdout) if r.returncode == 0 else None
    return int(m.group(1)) if m else None


def read_on_battery(root=None):
    """True only when a laptop battery (type Battery, name BAT*) reports Discharging. Mains, USB and
    device batteries (a pen, a mouse) are ignored: their `online`/`status` mean something else."""
    root = root or os.environ.get("SF_CARGO_QUEUE_POWER_DIR", "/sys/class/power_supply")
    try:
        names = sorted(os.listdir(root))
    except OSError:
        return False
    for n in names:
        if not n.startswith("BAT"):
            continue
        try:
            with open(os.path.join(root, n, "type")) as f:
                if f.read().strip() != "Battery":
                    continue
            with open(os.path.join(root, n, "status")) as f:
                if f.read().strip() == "Discharging":
                    return True
        except OSError:
            pass
    return False


def set_mode(selected=None, auto=None, effective=None, why=None, apply=True, only_if_auto=False):
    """Write mode.json, sync the power profile and apply the effective mode to the slice. Returns the new
    state. only_if_auto: give up (state returned as it is) when Auto was switched off meanwhile."""
    if selected is not None and selected not in MODES:
        raise ValueError("unknown mode: %s" % selected)
    idle = battery = None
    if effective is None and (auto if auto is not None else read_state()["auto"]):
        idle, battery = read_idle_ms(), read_on_battery()      # slow reads stay outside the lock
    with ModeLock():
        st = read_state()
        if only_if_auto and not st["auto"]:
            return st
        if selected is not None:
            st["selected"] = selected
        if auto is not None:
            st["auto"] = bool(auto)
        if effective is None:
            if st["auto"]:
                if idle is None and battery is None:       # Auto came on between the two reads: rare, read now
                    idle, battery = read_idle_ms(), read_on_battery()
                effective, why = auto_decide(st["selected"], idle, bool(battery))
            else:
                effective, why = st["selected"], "selected"
        st["effective"], st["why"] = effective, why or "selected"
        write_state(st)
        sync_profile(st["effective"])
    if apply:
        apply_mode(st["effective"])
    return st


def profile_exit_pass():
    """Put the power profile back when a record outlives the mode that made it (crash, stale copy, a failed
    restore), and follow the power source while FullIA lasts. Never enters without a record: a mode.json already in FullIA at upgrade must not start the fans."""
    if read_profile_record() is None:
        return
    with ModeLock():
        sync_profile(read_state()["effective"], allow_enter=False, follow=True)


def auto_tick():
    """One pass of the auto variation; applies a change of the effective mode. Returns the state."""
    profile_exit_pass()
    st = read_state()
    if not st["auto"]:
        return st
    eff, why = auto_decide(st["selected"], read_idle_ms(), read_on_battery())
    if (eff, why) != (st["effective"], st["why"]):
        return set_mode(effective=eff, why=why, only_if_auto=True)
    return st


# ---------------------------------------------------------------- the queue
def queue_dir():
    return os.path.join(state_dir(), "queue")


class QueueLock:
    """The short lock around every look at the queue. Its fd is not inherited (PEP 446)."""

    def __enter__(self):
        os.makedirs(queue_dir(), exist_ok=True)
        self.fd = os.open(os.path.join(state_dir(), "queue.lock"), os.O_CREAT | os.O_RDWR, 0o600)
        fcntl.flock(self.fd, fcntl.LOCK_EX)
        return self

    def __exit__(self, *a):
        os.close(self.fd)


def probe_dead(path):
    """True when nobody holds the ticket's flock (its owner is gone). Never unlinks."""
    try:
        fd = os.open(path, os.O_RDONLY)
    except OSError:
        return False
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except OSError:
        return False
    finally:
        os.close(fd)


def read_ticket(path):
    try:
        with open(path) as f:
            d = json.load(f)
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError):
        return {}


def list_tickets(purge=False, own=None):
    """Sorted [(name, info)] of live tickets. With purge, unlinks the dead ones. Call under QueueLock."""
    out = []
    try:
        names = sorted(n for n in os.listdir(queue_dir()) if n[:2] in ("w-", "r-") and n.endswith(".json"))
    except OSError:
        return out
    for n in names:
        p = os.path.join(queue_dir(), n)
        if n != own and probe_dead(p):
            if purge:
                try:
                    os.unlink(p)
                except OSError:
                    pass
            continue
        out.append((n, read_ticket(p)))
    return out


def snapshot():
    if not os.path.isdir(queue_dir()):
        return [], []
    with QueueLock():
        items = list_tickets()
    run = [dict(i, prio=int(n.split("-")[1])) for n, i in items if n.startswith("r-")]
    wait = [dict(i, prio=int(n.split("-")[1])) for n, i in items if n.startswith("w-")]
    return run, wait


def typed_by_user():
    """A person typed this in a terminal: stderr is a tty and no agent marker. SF_CARGO_QUEUE=first keeps
    its own meaning (head of the queue, still waits for a slot), so it never counts as typed."""
    return (sys.stderr.isatty() and not os.environ.get("CLAUDECODE")
            and os.environ.get("SF_CARGO_QUEUE") != "first")


def human_prio():
    if os.environ.get("SF_CARGO_QUEUE") == "first":
        return 0
    return 0 if sys.stderr.isatty() and not os.environ.get("CLAUDECODE") else 1


def find_root(cwd):
    """The build root: CARGO_TARGET_DIR, else the nearest ancestor of cwd holding Cargo.lock, else cwd."""
    t = os.environ.get("CARGO_TARGET_DIR")
    if t:
        return os.path.realpath(t)
    d = os.path.realpath(cwd)
    while True:
        if os.path.exists(os.path.join(d, "Cargo.lock")):
            return d
        up = os.path.dirname(d)
        if up == d:
            return os.path.realpath(cwd)
        d = up


def env_kb(name, default):
    try:
        return int(os.environ.get(name, default))
    except ValueError:
        return default


def avail_kb(root):
    """Free kB of the volume holding `root` (seams SF_DF_AVAIL_KB, and SF_DF_AVAIL_FILE: a file holding the
    number, so a test can change it while a build waits); None when unreadable."""
    if os.environ.get("SF_DF_AVAIL_FILE"):
        try:
            with open(os.environ["SF_DF_AVAIL_FILE"]) as f:
                return int(f.read().strip())
        except (OSError, ValueError):
            return None
    if os.environ.get("SF_DF_AVAIL_KB"):
        return env_kb("SF_DF_AVAIL_KB", 0)
    d = root
    while d and not os.path.exists(d):
        up = os.path.dirname(d)
        if up == d:
            break
        d = up
    try:
        st = os.statvfs(d)
        return st.f_bavail * st.f_frsize // 1024
    except OSError:
        return None


def is_merge():
    return os.environ.get("SF_CARGO_QUEUE_MERGE") == "1"


def disk_verdict(root):
    """(refusal text or None, warning text or None) for a heavy build whose target lives under `root`."""
    avail = avail_kb(root)
    if avail is None:
        return None, None
    warn = env_kb("SF_DISK_WARN_KB", DISK_WARN_KB)
    merge = is_merge()
    floor = env_kb("SF_DISK_MERGE_FLOOR_KB", DISK_MERGE_FLOOR_KB) if merge else env_kb("SF_DISK_FLOOR_KB", DISK_FLOOR_KB)
    gb = lambda kb: "%.1f GB" % (kb / 1024 / 1024)
    if avail < floor:
        return ("cargo-queue: refused: %s free on the volume of %s, below the %sfloor of %s. Free space first: release delivered "
                "packages (scripts/chantier.sh --release <n>), then scripts/template-target.sh prune. (SF_CARGO_QUEUE=off skips the queue.)"
                % (gb(avail), root, "merge " if merge else "", gb(floor))), None
    if avail < warn:
        return None, "cargo-queue: warning: only %s free on the volume of %s (warning under %s, floor %s)" % (gb(avail), root, gb(warn), gb(floor))
    return None, None


def mem_available_kb():
    """MemAvailable in kB (seam SF_CARGO_QUEUE_MEMINFO), None when unreadable."""
    try:
        with open(os.environ.get("SF_CARGO_QUEUE_MEMINFO") or "/proc/meminfo") as f:
            for line in f:
                if line.startswith("MemAvailable:"):
                    return int(line.split()[1])
    except (OSError, ValueError, IndexError):
        pass
    return None


def env_seconds(name, default):
    try:
        return float(os.environ.get(name, default))
    except ValueError:
        return float(default)


def ticket_rank(name):
    return int(name.split("-")[1])


def low_blocked(cls, mode):
    """A low ticket cannot start in this mode (#573); it must never sit ahead of a waiter that can."""
    return cls == "low" and mode in LOW_NEVER_MODES


def effective_key(name, info, now, age, mode):
    """Sort key of a waiter: (blocked here, rank, arrival). A waiter of an ageing class that has waited `age` s counts as rank 1."""
    rank = ticket_rank(name)
    if rank > 1 and CLASSES.get(info.get("class"), {}).get("ages") and now - info.get("start", now) >= age:
        rank = 1
    return (low_blocked(info.get("class"), mode), rank, name.split("-")[2], name)


class Ticket:
    def __init__(self, command, cls="big"):
        self.path = None
        self.fd = None
        self.name = None
        self.command = command
        self.cls = cls
        self.cwd = os.getcwd()
        self.root = find_root(self.cwd)      # outside the lock: it walks the disk
        self.lane = ""                        # normal | extra | typed, once started
        self.t0 = time.time()
        self.ahead_at_entry = 0
        self.logged = False
        rank = 0 if is_merge() or (human_prio() == 0 and cls != "low") else CLASSES[cls]["rank"]
        with QueueLock():
            self.name = "w-%d-%020d-%d.json" % (rank, time.time_ns(), os.getpid())
            self.path = os.path.join(queue_dir(), self.name)
            self.fd = os.open(self.path, os.O_CREAT | os.O_RDWR, 0o600)
            fcntl.flock(self.fd, fcntl.LOCK_EX)
            self.write()

    def write(self):
        data = {"pid": os.getpid(), "cwd": self.cwd, "command": self.command, "start": time.time(),
                "target": os.environ.get("CARGO_TARGET_DIR", ""), "class": self.cls, "root": self.root,
                "lane": self.lane}
        os.ftruncate(self.fd, 0)
        os.pwrite(self.fd, json.dumps(data).encode(), 0)

    def promote(self, lane="normal"):
        new = "r-" + self.name[2:]
        os.rename(self.path, os.path.join(queue_dir(), new))   # same inode: the flock stays
        self.name, self.path = new, os.path.join(queue_dir(), new)
        self.lane = lane
        self.write()

    def release(self):
        if self.fd is None:
            return
        try:
            os.unlink(self.path)
        except OSError:
            pass
        os.close(self.fd)
        self.fd = None

    def log_wait(self, outcome):
        """One line in <state_dir>/waits.tsv, written outside QueueLock. A kill -9 writes nothing."""
        if self.logged:
            return
        self.logged = True
        clean = lambda x: re.sub(r"[\t\r\n]", " ", str(x))
        try:
            path = os.path.join(state_dir(), "waits.tsv")
            os.makedirs(state_dir(), exist_ok=True)
            try:
                if os.path.getsize(path) > WAIT_LOG_MAX:
                    os.replace(path, path + ".1")
            except OSError:
                pass
            fields = [time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "%.1f" % (time.time() - self.t0), outcome,
                      self.lane or "normal", self.cls, effective_mode(), self.ahead_at_entry, os.getpid(), self.cwd,
                      self.command]
            fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
            try:
                os.write(fd, ("\t".join(clean(f) for f in fields) + "\n").encode())
            finally:
                os.close(fd)
        except OSError:
            pass


def describe_ticket(info, running):
    since = ""
    if info.get("start"):
        since = ", %s %d min" % ("running" if running else "waiting", int((time.time() - info["start"]) // 60))
    cls = " (%s)" % info["class"] if info.get("class") else ""
    return "pid %s%s%s in %s: %s" % (info.get("pid", "?"), cls, since, info.get("cwd", "?"), info.get("command", "?"))


def span_text(secs):
    secs = int(secs)
    return "%dm%02ds" % (secs // 60, secs % 60) if secs >= 60 else "%ds" % secs


def small_lane_free(root, running, mem_kb):
    """May a small waiter start in the extra slot? `running` are the info dicts of running tickets; mem_kb was
    read beforehand (outside the lock)."""
    if any(i.get("lane") == "extra" for i in running):
        return False
    if mem_kb is None or mem_kb < LANE_MIN_MEM_KB:
        return False
    return not any(i.get("root") == root for i in running)


def wait_turn(ticket):
    """Block until this ticket may run. Prints who is ahead. A command typed by the user skips the wait."""
    last_key, last_print, last_auto = None, 0.0, 0.0
    if typed_by_user() and ticket.cls != "low":     # the user's own terminal starts at once; the ticket still counts as running
        with QueueLock():
            list_tickets(purge=True, own=ticket.name)
            ticket.promote("typed")
        ticket.log_wait("started")
        return
    first = True
    age = env_seconds("SF_CARGO_QUEUE_AGE", 300)
    while True:
        now = time.time()
        if now - last_auto > 10:
            last_auto = now
            if read_state()["auto"]:
                auto_tick()
        mode = effective_mode()
        slots = MODES[mode]["slots"]
        lane_cls = mode in LANE_MODES and CLASSES[ticket.cls]["small_lane"]
        mem_kb = mem_available_kb() if lane_cls else None      # read outside the lock
        lane = None
        with QueueLock():
            items = list_tickets(purge=True, own=ticket.name)
            running = [x for x in items if x[0].startswith("r-")]
            waiting = [x for x in items if x[0].startswith("w-")]
            order = sorted(waiting, key=lambda x: effective_key(x[0], x[1], now, age, mode))
            normal_running = [x for x in running if x[1].get("lane") != "extra"]
            if low_blocked(ticket.cls, mode):
                pass
            elif len(normal_running) < slots and order and order[0][0] == ticket.name:
                lane = "normal"
            elif lane_cls:
                small = [x for x in order if CLASSES.get(x[1].get("class"), {}).get("small_lane")]
                if (small and small[0][0] == ticket.name and len(running) < slots + 1
                        and small_lane_free(ticket.root, [i for _, i in running], mem_kb)):
                    lane = "extra"
            if lane:
                ticket.promote(lane)
            else:
                ahead = running + order[:[n for n, _ in order].index(ticket.name)]
        if lane:
            waited = time.time() - ticket.t0
            if waited >= 1:
                print("cargo-queue: started after %d s (lane %s)" % (round(waited), lane), file=sys.stderr, flush=True)
            ticket.log_wait("started")
            return
        if first:
            first, ticket.ahead_at_entry = False, len(ahead)
        key = tuple(n for n, _ in ahead)
        if key != last_key or now - last_print >= env_seconds("SF_CARGO_QUEUE_PRINT", 30):
            changed = key != last_key
            last_key, last_print = key, now
            how = "%d at a time" % slots + (" + 1 small lane" if mode in LANE_MODES else "")
            lines = ["cargo-queue: waiting %s, %d ahead (position %d, class %s, mode %s, %s). SF_CARGO_QUEUE=off skips the queue."
                     % (span_text(now - ticket.t0), len(ahead), len(ahead) + 1, ticket.cls, mode, how)]
            if changed:
                lines += ["  - " + describe_ticket(i, n.startswith("r-")) for n, i in ahead]
            print("\n".join(lines), file=sys.stderr, flush=True)
        time.sleep(poll_seconds())


# ---------------------------------------------------------------- the shim
def find_real_cargo():
    me = os.path.realpath(__file__)
    mydir = os.path.dirname(me)
    for d in os.environ.get("PATH", "").split(os.pathsep):
        if not d:
            continue
        if os.path.realpath(d) == mydir:
            continue
        c = os.path.join(d, "cargo")
        if os.path.isfile(c) and os.access(c, os.X_OK) and os.path.realpath(c) != me:
            return c
    return None


def parse_args(args):
    """(index, name) of the subcommand, skipping +toolchain and global flags; (None, None) if absent."""
    i = 0
    while i < len(args):
        a = args[i]
        if a.startswith("+") and i == 0:
            i += 1
        elif a in GLOBAL_WITH_VALUE:
            i += 2
        elif a.startswith("-"):
            i += 1
        else:
            return i, a
    return None, None


BUILD_SUBS = {"build", "b", "check", "c", "clippy", "run", "r"}
TEST_SUBS = {"test", "t", "nextest"}
# Flags that take a value (next word or `=`); a flag in neither set, followed by a bare word, makes the call
# big ("when in doubt: big").
VALUE_FLAGS = {"-p", "--package", "--test", "--bin", "--example", "--bench", "-j", "--jobs", "--features", "-F",
               "--target", "--target-dir", "--manifest-path", "--profile", "--cargo-profile", "--message-format",
               "-E", "--filter-expr", "--color", "--config", "-Z", "-C", "--exclude", "--test-threads",
               "--cargo-message-format", "--run-ignored", "--partition", "--retries"}
BOOL_FLAGS = {"--lib", "--bins", "--tests", "--examples", "--benches", "--doc", "--all-targets", "--all-features",
              "--no-default-features", "--locked", "--offline", "--frozen", "-v", "-vv", "--verbose", "-q",
              "--quiet", "--no-run", "--no-fail-fast", "--keep-going", "--timings", "--ignore-rust-version",
              "--no-capture", "--nocapture", "--fail-fast"}


def classify(args):
    """'small' or 'big' for a heavy cargo call (see CLASSES). SF_CARGO_QUEUE_CLASS=small|big|low overrides it."""
    ov = os.environ.get("SF_CARGO_QUEUE_CLASS")
    if ov in CLASSES:
        return ov
    if ov:
        print("cargo-queue: warning: SF_CARGO_QUEUE_CLASS=%r ignored (small, big or low)" % ov, file=sys.stderr, flush=True)
    idx, sub = parse_args(args)
    if sub not in BUILD_SUBS and sub not in TEST_SUBS:
        return "big"
    rest = list(args[idx + 1:])
    after = []
    if "--" in rest:
        k = rest.index("--")
        rest, after = rest[:k], rest[k + 1:]
    if sub == "nextest":
        if not rest or rest[0] != "run":
            return "big"
        rest = rest[1:]
    pkgs, narrowing, i = 0, any(a and not a.startswith("-") for a in after), 0
    while i < len(rest):
        a, name, inline = rest[i], rest[i], None
        if a.startswith("--") and "=" in a:
            name, inline = a.split("=", 1)
        elif a.startswith("-p") and len(a) > 2 and not a.startswith("--"):
            name, inline = "-p", a[2:]
        if name in ("--workspace", "--all", "--exclude", "--release"):
            return "big"
        valued = name in VALUE_FLAGS
        if valued and inline is None:
            i += 1
            inline = rest[i] if i < len(rest) else ""
        if name in ("-p", "--package"):
            pkgs += 1
        elif name in ("--profile", "--cargo-profile"):
            if inline not in ("dev", "test"):
                return "big"
        elif name in ("--test", "-E", "--filter-expr", "--lib"):
            narrowing = True
        elif not valued and name.startswith("-"):
            if name not in BOOL_FLAGS and i + 1 < len(rest) and not rest[i + 1].startswith("-"):
                return "big"      # unknown flag, may take the next word: in doubt, big
        elif not name.startswith("-"):
            narrowing = True      # a positional word: the test-name filter
        i += 1
    if sub in BUILD_SUBS:
        return "small" if 1 <= pkgs <= 2 else "big"
    return "small" if pkgs == 1 and narrowing else "big"


def wants_help(args):
    for a in args:
        if a == "--":
            return False
        if a in HELP_FLAGS:
            return True
    return False


def parent_comm():
    try:
        with open("/proc/%d/comm" % os.getppid()) as f:
            return f.read().strip()
    except OSError:
        return ""


def passes_through(args):
    """Why this call skips the queue, or None."""
    if os.environ.get("SF_CARGO_QUEUE") == "off":
        return "off"
    if os.environ.get(MARKER):
        return "nested"
    if parent_comm().startswith("rust-analyzer"):
        return "rust-analyzer"
    idx, sub = parse_args(args)
    if sub is None or sub not in HEAVY:
        return "not heavy"
    if wants_help(args):
        return "help"
    return None


def set_pdeathsig():
    try:
        ctypes.CDLL(None, use_errno=True).prctl(1, int(signal.SIGTERM), 0, 0, 0)   # PR_SET_PDEATHSIG
    except (OSError, AttributeError):
        pass


class Run:
    """Signal state shared with the handlers: the child to forward to, the ticket to drop."""
    child = None
    ticket = None


def on_signal(signum, _frame):
    if Run.child is not None and Run.child.poll() is None:
        try:
            Run.child.send_signal(signum)
        except OSError:
            pass
        return
    die_by(signum)


def die_by(signum):
    if Run.ticket is not None:
        if not Run.ticket.lane:
            Run.ticket.log_wait("gave-up")
        Run.ticket.release()
    signal.signal(signum, signal.SIG_DFL)
    os.kill(os.getpid(), signum)
    sys.exit(128 + signum)


def run_in_scope(real, args, mode, use_scope, cls=None):
    """Run the real cargo as a child and return its exit status (negative: killed by that signal)."""
    cpus = mode_cpus(mode)
    nice = MODES[mode]["fallback_nice"]
    env = dict(os.environ)
    env[MARKER] = "1"
    jobs = CLASSES.get(cls, {}).get("jobs") or MODES[mode].get("jobs")
    if is_merge():      # #648: a merge frees its worktree once done; it gets every core (still in the slice)
        jobs = None
    if jobs:       # the caller's own value wins; a -j on the command line wins over the variable
        for k in ("CARGO_BUILD_JOBS", "NEXTEST_TEST_THREADS", "RUST_TEST_THREADS"):
            env.setdefault(k, str(jobs))

    def pre():
        try:
            with open("/proc/self/oom_score_adj", "w") as f:
                f.write("500")
        except OSError:
            pass
        set_pdeathsig()
        if cpus:
            try:
                os.sched_setaffinity(0, cpus)
            except OSError:
                pass
        if not use_scope and nice:
            try:
                os.nice(nice)
            except OSError:
                pass

    cmd = [real, *args]
    if use_scope:
        cmd = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=" + slice_name(), "--"] + cmd
    Run.child = subprocess.Popen(cmd, env=env, preexec_fn=pre)
    try:
        return Run.child.wait()
    finally:
        Run.child = None


def shim(argv):
    args = argv[1:]
    real = find_real_cargo()
    if real is None:
        print("cargo-queue: no real cargo found on PATH after this shim", file=sys.stderr)
        return 127
    if passes_through(args):
        os.execv(real, [real, *args])
    idx, sub = parse_args(args)
    for s in FORWARDED:
        signal.signal(s, on_signal)
    refusal, warning = disk_verdict(find_root(os.getcwd()))
    if refusal:
        print(refusal, file=sys.stderr, flush=True)
        return 1
    if warning:
        print(warning, file=sys.stderr, flush=True)
    ticket = Ticket("cargo " + " ".join(args), classify(args))
    Run.ticket = ticket
    wait_turn(ticket)
    refusal, _ = disk_verdict(ticket.root)      # the disk may have filled while this build waited
    if refusal:
        print(refusal, file=sys.stderr, flush=True)
        ticket.log_wait("refused")
        ticket.release()
        Run.ticket = None
        return 1
    mode = effective_mode()
    use_scope = apply_slice(mode)
    if not use_scope:
        print("cargo-queue: warning: cannot set the build slice (no user systemd?); running without limits, nice %d"
              % MODES[mode]["fallback_nice"], file=sys.stderr, flush=True)
    is_run = sub in ("run", "r")
    run_args = args
    if is_run:      # build in the queue; the application itself runs outside it
        end = args.index("--") if "--" in args else len(args)
        run_args = args[:idx] + ["build"] + args[idx + 1:end]
    rc = run_in_scope(real, run_args, mode, use_scope, ticket.cls)
    if rc < 0:
        die_by(-rc)
    ticket.release()
    Run.ticket = None
    if is_run and rc == 0:
        os.execv(real, [real, *args])
    return rc


# ---------------------------------------------------------------- status and CLI
def status_dict():
    st = read_state()
    me = os.path.realpath(__file__)
    inst = installed_path()
    installed = os.path.isfile(inst)
    stale = False
    if installed:
        try:
            with open(inst, "rb") as a, open(me, "rb") as b:
                stale = a.read() != b.read()
        except OSError:
            stale = True
    try:
        run, wait = snapshot()
    except OSError:
        run, wait = [], []
    return {"installed": installed, "stale": stale, "selected": st["selected"], "effective": st["effective"],
            "auto": st["auto"], "why": st["why"], "modes": MODES, "nproc": nproc(), "running": run, "waiting": wait,
            "profile_note": profile_note()}


def report_profile_note():
    note = profile_note()
    if note:
        print("cargo-queue: " + PROFILE_NOTES[note], file=sys.stderr)


def main(argv):
    if len(argv) < 2 or argv[1] in ("-h", "--help"):
        print(__doc__)
        return 0 if len(argv) > 1 else 2
    cmd, rest = argv[1], argv[2:]
    if cmd == "mode":
        if not rest:
            st = read_state()
            print("%s (effective %s, %s)" % (st["selected"], st["effective"], st["why"]))
            return 0
        if rest[0] not in MODES:
            print("unknown mode %r; one of: %s" % (rest[0], ", ".join(MODES)), file=sys.stderr)
            return 2
        st = set_mode(selected=rest[0])
        print("mode %s (effective %s)" % (st["selected"], st["effective"]))
        report_profile_note()
        return 0
    if cmd == "auto":
        if rest not in (["on"], ["off"]):
            print("usage: auto on|off", file=sys.stderr)
            return 2
        st = set_mode(auto=rest[0] == "on")
        print("auto %s (effective %s, %s)" % (rest[0], st["effective"], st["why"]))
        report_profile_note()
        return 0
    if cmd == "status":
        d = status_dict()
        if "--json" in rest:
            print(json.dumps(d, sort_keys=True))
        else:
            print("mode %s (effective %s, %s), auto %s, %d running, %d waiting, %s" % (
                d["selected"], d["effective"], d["why"], "on" if d["auto"] else "off", len(d["running"]),
                len(d["waiting"]), "installed" + (" (stale)" if d["stale"] else "") if d["installed"] else "not installed"))
            for i in d["running"]:
                print("  running: " + describe_ticket(i, True))
            for i in d["waiting"]:
                print("  waiting: " + describe_ticket(i, False))
            if d["profile_note"]:
                print("  power profile: " + PROFILE_NOTES[d["profile_note"]])
        return 0
    if cmd == "apply":
        ok = apply_mode(effective_mode())
        print("applied %s%s" % (effective_mode(), "" if ok else " (systemctl failed)"))
        return 0 if ok else 1
    if cmd == "profile-restore":       # used by cargo-queue-uninstall.sh: put the profile back, forget the record
        with ModeLock():
            sync_profile(None, allow_enter=False)
        report_profile_note()
        return 0
    print("unknown command %r" % cmd, file=sys.stderr)
    return 2


if __name__ == "__main__":
    if os.path.basename(sys.argv[0]) == "cargo":
        sys.exit(shim(sys.argv))
    sys.exit(main(sys.argv))
