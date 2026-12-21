#!/usr/bin/env python3
"""Work-package colours and who holds them (#441). Standard library only.

    python3 -I scripts/suivi.py <command> ...

The single source of truth is ../_stokesforge/.suivi/ (override: SF_SUIVI_DIR):

    issues/<n>.json        one record per issue: colour, last_colour, kind
                           (issue|package), parent, subs, name, state, waiting,
                           wait_kind, what, since, owner{session,pid,pid_start,at},
                           done_at, line (absent = main; #480, see below),
                           paused {at, by, worktrees:[{dir, branch, head}], kept?} (#563: a full pause, see PAUSE)
    ended/<session_id>     empty files touched by the SessionEnd hook (a later SessionStart of that session re-takes its issues, #624)
    qcm/<id>/data.js       the decisions (injected into the form template when served)
    qcm/<id>/meta.json     {issue, title, created, created_ts (epoch), cards, finished, finished_at}
    qcm-log.tsv            append-only log of the forms (#520): refused / forced / posed / first-answer; no title text,
                           rotated at 1 MiB, a write failure never fails a command
    qcm/<id>/answers/<code>.json   one record per card (written by the page's POST)
    removed-qcm/<id>/      a form withdrawn by `qcm withdraw` or the page's « Retirer » (#479): the whole
                           folder moved, meta carries withdrawn_at/_ts/_by; its number is never reused
    tests/<n>-<k>.json     trial entry: title, intro, where, steps, expect, try, commit, date,
                           status (todo|ok|retour), comment, reviewed (written by the
                           page's POST and by `test add|merged`; `settled` {at, by, commit?, note?} by
                           `test settle` or the page's « Classer », #496: a handled retour keeps status "retour";
                           any later answer with a status from the page clears it; it counts as OK for
                           the merge condition; deliver.sh refuses an unsettled retour)
    tests/<n>-<k>.images/  screenshots of an entry (#456); the entry's `images` field lists names only
    qcm/<id>/images/<code>/  screenshots of a form card; the answer's `images` lists names only
    removed-tests/<n>-<k>.json   an entry withdrawn by `test remove` (archive, with removed_at;
                           outside tests/ so nothing reads it, and its number is never reused;
                           its screenshots move to removed-tests/<n>-<k>.images/)
    Screenshots: PNG, JPEG, GIF or WebP, named by the server (content hash), 10 MB each, no
    count limit per entry or card (the pages warn past 5; the server stops at 100 as a sanity bound). Above MAX_IMAGES_TOTAL (512 MB, all folders together) the oldest files are
    deleted after an upload; the JSON is never rewritten, a name left without its file is shown
    as "removed by the size limit".
    control.json           result of the last `check`
    merge/<root>.json      the live click {at, key} (see MERGE REQUEST)
    deliver/<root>.json    the stored merge (`merge-message`, #531): {issue, msg, wait_tag, head, branch, stored_at, run};
                           run = {state running|retesting|ok|failed|interrupted, reason, rc, merge, pid, pid_start, launched}
    deliver/<root>.msg     the stored merge message (a copy); deliver/<root>.log the output of the run

THE RULE. An issue holds its colour if, and only if, (a) the Claude session that
owns it is alive, or (b) one of its QCMs is open, or (c) one of its trial entries
(with a `try` field) is still todo. Otherwise it is PAUSED: the colour is free,
the worktree stays. On resume (`claim`) the issue gets its previous colour back if
nobody took it, else the first free one. "Held" is computed when read, never
stored: a crash pauses an issue with no process left to write.

Writes go through a temporary file and os.replace. Colour allocation takes the
directory lock ../_stokesforge/.colour.lock (same lock as chantier.sh). Reads take
no lock. Test seams: SF_SUIVI_DIR, SF_CLAUDE_PROJECTS (default ~/.claude/projects), SF_TODAY=YYYY-MM-DD, SF_SUIVI_LOCK_WAIT (seconds),
SF_SUIVI_SLOW (seconds slept inside a claim's critical section), SF_SUIVI_CI=off (no CI watcher),
SF_SUIVI_CI_POLL / SF_SUIVI_CI_TIMEOUT (seconds).

GITLAB LABELS (#467). `serve` runs a second daemon thread (about 120 s, state labels.json) that makes
the GitLab issues say where they stand: `en-cours` (held, as the tracking page reads it; a package
parent while a sub-issue is), `en-pause` (a record that holds nothing), none for done, unstarted or
closed issues. The tracking state wins over a hand edit; demotion held -> paused waits 10 min
(SF_SUIVI_LABELS_SETTLE, seconds). Waiting labels `attente-rc` (an -rcN or a final tag proves it) and
`attente-final` (final tag only) hide `en-pause`; the machine adds one only for `tag-wait <n> rc|final
[--jobs a,b] [--step "gesture -> what you see"]... [--files exe,tar.gz,rpm,deb,manual] [--human "text"]`
(tagwait/<n>.json, label added once) and removes them at closure. Tags
are read on GitLab (tags.json; the first run seeds, nothing is done): at a new tag each waiting issue
gets a comment with its job results (GitHub public API, SF_SUIVI_TAGJOBS_API) and, unless a job failed,
a card in « En attente » (a trial entry without `try`); the card ticked OK closes the issue and drops
the label in one PUT. Only PUT with add_labels/remove_labels (never `labels=`). Any failed, timed-out
or empty read writes nothing. The thread runs only for the real state folder: with SF_SUIVI_DIR or
--state it stays off unless SF_SUIVI_LABELS=on (off forces it off). `labels sync [--dry-run]` is one
pass by hand; `tag-check <tag> --dry-run` reads and writes nothing.

TAG CARDS (#497). A card names each built file the trial needs (`--files`; the job that builds it joins
the issue's jobs), with its direct link read from the generic package `stokesforge` at the tag's
version (`/-/package_files/<id>/download`, the highest id of a repeated name; the predictable generic URL
when GitLab cannot be read, after retrying at each poll until the 6 h cap), the package page, the hand
route (Package registry; Releases on a final tag), the declared steps, or "nothing to do by hand" for
a jobs-only proof. The registry is read before the comment: an unreadable one writes nothing. The
service (not a test, not `tag-check`) also downloads those files to ~/Downloads/StokesForge-<version>/
(SF_SUIVI_DOWNLOAD=on|off, SF_SUIVI_DOWNLOAD_DIR): a file of the same size is kept, `<name>.part` is
renamed when complete, a failure only adds a warning to the card. `tag-check <tag> --card <n> [--files k]`
prints the card JSON for issue n: GETs only, no download.

CI WATCHER (#452). `serve` runs a daemon thread that polls the CI of the newest commit of `main`
every ~120 s through `scripts/ci-status.sh --head` (glab, one PROJECT_ID): the Linux and Windows jobs
all come back as GitLab statuses (scripts/gitlab-status.py JOBS). It writes ci.json; /api/state carries
`ci` = {verdict: green|red|pending|unknown, names, reason, sha, last_red}. Green needs every blocking
job present and SUCCESS (`robustness` is non-blocking); any doubt (CANCELED, glab or network failure,
timeout, unparsable, stale file older than 3 polls) is `unknown`, never green. A red stays in
`last_red` until a newer head is green. The colour rule and the
`pending` count do not depend on it.

WAIT (#454). `wait <n> [--timeout S]` blocks, polling local files every 5 s, until an event the
agent must read: a trial entry of the issue's package answered (status or comment changed) or a
decision form finished. It prints one line per event and a last line (what stays open, whether to
re-arm), then exits 0 so a background run wakes the agent. It also exits 0 with one line when there
is nothing left to wait for (done, paused, taken, session gone, nothing open) or after 72 h. Exit 1:
no record, or the session is not the owner. `.suivi/heard/<root>.json` {session, seen} remembers what
was reported (only suivi.py writes it, just before printing; another session starts afresh).
`.suivi/waits/<root>.json` {pid, pid_start, session, started} registers the wait (stale = pid_start
mismatch), `waits/log` records SIGTERM/SIGHUP. When to wake is ONE function, `should_wake`. A wait never
holds a colour and never writes issues/ or tests/. `news <n>` prints and records the unseen events.
MERGE REQUEST (#531). The page merges by itself; Claude's permissions are never involved. Beforehand the agent runs
`merge-message <n> <file> [--wait-tag rc|final]` (the checks of deliver.sh: first line `Merge #<n>:`, nothing closing on a
line, no --wait-tag on a line); it stores deliver/<root>.json with the branch head. The « Fusionner » button exists only when
every `try` entry of the group is OK (or a retour settled) AND a message is stored; between the last OK and the stored
message the card reads « L'agent prepare la fusion ». The click POSTs /api/issue/<n>/merge (409 unless both hold; a second
click while a run lives is a no-op, 200); that writes merge/<root>.json {at, key} (live only while the condition holds and no
entry changed since: a retour before the launch means no run) and starts `deliver-run <root>` in a transient
`systemd-run --user` unit at normal priority (the service itself runs Nice=19 / idle and KillMode=process keeps the
detached refresh of deliver.sh alive); the server never waits for it. `deliver-run` runs the MAIN checkout's
scripts/deliver.sh with it as cwd (a push without ssh-agent fails fast: BatchMode). Exit 3 (main moved) reruns
scripts/test-all.sh in the issue's worktree and delivers again, 3 deliver runs at most. The result (state, reason = the
last `deliver:` line, merge commit) is written atomically to the record; a live state whose process is gone reads
`interrupted`. After a failure the button comes back only when the agent stores the message again (a store clears the run).
The wait wakes the agent on the click (informational: it must NOT run deliver.sh), on `delivered as <M>` (it cleans up)
and on `delivery failed: <reason> (log <path>)`. `test merged` (run by deliver.sh) deletes the click file. A merge ready and
not delivered keeps the wait open. /api/state carries merge_prepared and merge_run {state, reason, merge}, no timestamp.
Seams: SF_SUIVI_DELIVER (fake deliver command), SF_SUIVI_TESTALL (fake test-all), SF_SUIVI_DELIVER_LAUNCH=direct (setsid
child, no systemd-run), SF_SUIVI_WAIT_POLL (seconds), SF_SUIVI_WAIT_SETTLE (delay for a Retour or comment, default 180 s).
`hook-wait` (PostToolUse hook, asyncRewake) arms that same wait after a `suivi.py` call on an issue the
session owns: exit 2 with the text on stderr for an event, exit 0 silent otherwise. `hook-news` (SessionStart / UserPromptSubmit hooks) prints and records an owning session's unseen events
(a SessionStart of the same session first re-takes its issues with the new process, #624),
or tells a new session which issues hold unread answers; it always exits 0.

STATUS (#593). `status [<n>] [--json]` prints the LIVE state of each work package, computed from the files and never from the
agent's declared `--state`: after the colour line, `| form 593-1 3/6 answered` (or `finished (unread)`), `trial: 2 ok, 1 todo,
1 retour (1 unsettled)`, `merge: agent prepares | message stored, waits for the user's click | click received | running |
delivered as <sha> | failed: <reason>` and `next: user|agent|none`; then one line `overlap: #<a> \u2194 #<b>: <k> files (<3 paths>, \u2026)` per pair of work packages (parent + sub-issues = one) that change a file
in common (files vs the merge-base of local main, worktree incl. uncommitted tracked changes, else the branch tip; `--json` key `overlaps`, #600);
then ONE line `done (2 d): #<n> <sha> <time>, ...` (newest first) for the
issues done in the last 2 days (the run of `deliver/<root>.json`, else the entries' commit, else the `Merge #<n>` commit of main).
`status <n>` prints only that issue (a done one as `done: #<n> <name> merged as <sha> at <time>`), whatever its state (held, paused, done, or `unknown`). `--json` adds `live`, `merged`,
`recent` and `query` keys, none of the old ones changes (the page's /api/state is built apart). #648: a `disk` key ({avail_kb, warn_kb, floor_kb, level ok|warn|floor}; also in /api/state, where the page
shows a banner under the warning level) and, only below the warning, one text line `disk: <n> GB free (warning under 80 GB, floor 40 GB)`. Read-only: it never
records what was heard, never arms a wait, and `hook_issue` ignores it. A note from another session is a snapshot: run it.

PAUSE (#563). `chantier.sh --pause <n>` pushes the branch, removes the worktree and calls `pause <n> --full --removed
dir:branch:head ...`: owner dropped, colour freed EVEN with a trial entry or a form open (nothing else changes), the
record carries `paused`, a stored merge message is dropped. The entries and forms stay in « En attente »: read-time,
/api/state shows them with `paused: true` and the grey square, tests/*.json is never rewritten. A paused issue's merge is
refused (the button is hidden, POST 409, deliver.sh). `resumed <n>` (end of a resume) clears it; `paused <n>` exits 0
when it is set; `paused-info`, `owner-check`, `deliver-live`, `pause-summary`, `trial-todo`, `trial-kept` serve the scripts.
When the last entry of a paused issue is answered the service starts `chantier.sh --tidy-trial <n>` detached
(tests: SF_SUIVI_TIDY_LAUNCH=direct|off, SF_SUIVI_TIDY_SCRIPT): it removes the folder `try.sh` recreated for the trial.

INTEGRATION LINE (#480). An issue may target an integration branch (today `PostV1.1`) instead of `main`.
The record field `line` names it; absent means `main`. `claim --line L` writes it and every claim rewrites
it (a claim without `--line` removes it); a sub-issue without its own line inherits its parent's.
`line <n>` prints the line of an issue (`main` if none): it reads the records only, no git or glab call
beyond locating the state folder. A declared line whose branch is missing is refused by the scripts that
need it, never answered with `main`. The permanent worktrees `line-*` are not work-package worktrees:
`status` and `check` ignore them. The CI watcher polls `main` (ci.json) and every known line
(ci-line-<name>.json); /api/state carries `lines` = {line: ci view}.

A record migrated from the old layout carries `legacy: true`: it counts as held
until the issue is claimed, paused or done (its session is unknown).

Commands: claim, line, line-clear, line-trial, status, set, pause, paused, paused-info, resumed, owner-check, deliver-live,
trial-todo, pause-summary, trial-kept, done, release-line, check, migrate,
members, is-package, merge-message, deliver-run, session-end, hook-wait, hook-news, wait, news, serve (the local page, 127.0.0.1 only),
test add|merged|remove|settle|unsettled|list, qcm pose|answers|withdraw|list, import-online, tag-wait, labels sync, tag-check.
"""
import argparse
import datetime
import errno
import glob
import hashlib
import html
import http.server
import importlib.util
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time

PAUSED_SQUARE = "⬜"
COLOURS = ["🟦", "🟩", "🟧", "🟪", "🟥", "🟨"]
STATES = ["questions", "code", "essai", "fusion"]
WAIT_KINDS = ["you", "dep", "ag"]


class Fail(Exception):
    pass


# --------------------------------------------------------------- fixed lines
# The lines printed by pause, done and release-line: the user reads them in the
# orchestrator's report, copied as they are.
# lang: fr begin
def colour_line(kind, *a):
    if kind == "freed":
        return "Couleur %s libérée." % a[0]
    if kind == "kept":
        return "Couleur %s reste prise : %s" % (a[0], a[1])
    if kind == "nocolour":
        return "Ce dossier ne tenait aucune couleur."
    if kind == "paused":
        return "Paquet #%s en pause : couleur %s libérée." % (a[0], a[1])
    if kind == "paused-issue":
        return "Dossier #%s en pause : couleur %s libérée." % (a[0], a[1])
    if kind == "paused-sub":
        return "Sous-issue #%s en pause : le paquet #%s garde la couleur %s." % (a[0], a[1], a[2])
    if kind == "paused-already":
        return "#%s déjà en pause (aucune couleur prise)." % a[0]
    if kind == "done-paused":
        return "Paquet #%s terminé (il n'avait plus de couleur)." % a[0]
    if kind == "done-issue":
        return "Dossier #%s terminé (il n'avait plus de couleur)." % a[0]
    if kind == "reason-package":
        return "paquet #%s, prochaine sous-issue ; après la dernière : scripts/chantier.sh --done %s" % (a[0], a[0])
    if kind == "reason-qcm":
        return "un QCM de l'issue est ouvert"
    if kind == "reason-legacy":
        return "état à confirmer par sa session"
    if kind == "reason-trial":
        return "un essai de l'issue est en attente"
    raise ValueError(kind)
# lang: fr end


# ------------------------------------------------------------------- paths
def git(*args, cwd=None):
    r = subprocess.run(["git", *args], capture_output=True, text=True, cwd=cwd)
    return r.stdout.strip() if r.returncode == 0 else ""


def git_rc(*args, cwd=None):
    """(exit code, stdout) of a git command: git() hides the exit code."""
    r = subprocess.run(["git", *args], capture_output=True, text=True, cwd=cwd)
    return r.returncode, r.stdout


_MAIN_DIR_CACHE = {}


def main_dir():
    """The main checkout. Cached per working directory (#642): the repository does not change during a
    run, and uncached this was one `git` fork per call, hundreds per state build. A failure is not cached."""
    key = os.getcwd()
    if key not in _MAIN_DIR_CACHE:
        common = git("rev-parse", "--path-format=absolute", "--git-common-dir")
        if not common:
            return ""
        _MAIN_DIR_CACHE[key] = os.path.dirname(common)
    return _MAIN_DIR_CACHE[key]


def suivi_dir():
    env = os.environ.get("SF_SUIVI_DIR")
    if env:
        return os.path.abspath(env)
    m = main_dir()
    if not m:
        raise Fail("not inside the StokesForge repository (and SF_SUIVI_DIR is not set)")
    return os.path.abspath(os.path.join(os.path.dirname(m), "_stokesforge", ".suivi"))


def lock_dir():
    return os.path.join(os.path.dirname(suivi_dir()), ".colour.lock")


def worktrees():
    """Paths of the linked worktrees (every one but the main checkout)."""
    m = main_dir()
    if not m:
        return []
    out = git("-C", m, "worktree", "list", "--porcelain")
    paths = [l[len("worktree "):] for l in out.splitlines() if l.startswith("worktree ")]
    return [p for p in paths if os.path.realpath(p) != os.path.realpath(m)]


def issue_of(path):
    """Issue number of a worktree: folder feature<n><letters>, else the branch."""
    mt = re.match(r"^feature(\d+)[a-z]*$", os.path.basename(path))
    if mt:
        return int(mt.group(1))
    br = git("-C", path, "symbolic-ref", "--short", "HEAD")
    mt = re.match(r"^feature/(\d+)-", br)
    return int(mt.group(1)) if mt else None


def today():
    t = os.environ.get("SF_TODAY")
    return datetime.date.fromisoformat(t) if t else datetime.date.today()


# ------------------------------------------------------------------ storage
def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = os.path.join(os.path.dirname(path), ".%s.tmp.%d" % (os.path.basename(path), os.getpid()))
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)
        f.write("\n")
    os.replace(tmp, path)


def read_json(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def load_all():
    recs = {}
    for p in sorted(glob.glob(os.path.join(suivi_dir(), "issues", "*.json"))):
        r = read_json(p)
        if isinstance(r, dict) and str(r.get("issue", "")).isdigit():
            r["issue"] = int(r["issue"])
            recs[r["issue"]] = r
    return recs


def save(r):
    write_json(os.path.join(suivi_dir(), "issues", "%d.json" % r["issue"]), r)


class Lock:
    """The colour lock (mkdir is atomic; waits up to 10 s, or `wait` seconds when given)."""

    def __init__(self, wait=None):
        self.wait = wait

    def __enter__(self):
        d = lock_dir()
        os.makedirs(os.path.dirname(d), exist_ok=True)
        wait = float(os.environ.get("SF_SUIVI_LOCK_WAIT", "10")) if self.wait is None else self.wait
        for _ in range(int(wait * 10)):
            try:
                os.mkdir(d)
                return self
            except FileExistsError:
                time.sleep(0.1)
        try:
            age = int(time.time() - os.stat(d).st_mtime)
        except OSError:
            age = -1
        raise Fail("lock %s is held (age %d s); remove it if no script is running" % (d, age))

    def __exit__(self, *exc):
        try:
            os.rmdir(lock_dir())
        except OSError:
            pass


# -------------------------------------------------------------- held / owner
def pid_start(pid):
    """Start time (field 22 of /proc/<pid>/stat), None if gone or a zombie."""
    try:
        with open("/proc/%d/stat" % int(pid)) as f:
            s = f.read()
        rest = s[s.rindex(")") + 2:].split()
        if rest[0] == "Z":
            return None
        return int(rest[19])
    except (OSError, ValueError, IndexError):
        return None


def owner_alive(r):
    o = r.get("owner")
    if not o:
        return False
    st = pid_start(o.get("pid", -1))
    if st is None or st != o.get("pid_start"):
        return False
    sid = str(o.get("session", ""))
    if sid and "/" not in sid:
        try:
            if os.stat(os.path.join(suivi_dir(), "ended", sid)).st_mtime > float(o.get("at", 0)):
                return False
        except OSError:
            pass
    return True


def qcm_open_ids(n):
    """The ids of the open (unfinished, not withdrawn) forms of issue `n`."""
    out = []
    for p in sorted(glob.glob(os.path.join(suivi_dir(), "qcm", "*", "meta.json")), key=natural):
        m = read_json(p)
        if isinstance(m, dict) and str(m.get("issue")) == str(n) and not m.get("finished"):
            out.append(os.path.basename(os.path.dirname(p)))
    return out


def qcm_open(n):
    return bool(qcm_open_ids(n))


def trial_pending(n):
    for p in glob.glob(os.path.join(suivi_dir(), "tests", "%s-*.json" % n)):
        t = read_json(p)
        if isinstance(t, dict) and t.get("status") == "todo" and t.get("try"):
            return True
    return False


def held_by(r):
    """Why the issue holds its colour: a list of 'agent', 'qcm', 'essai' (empty = paused)."""
    if r.get("done_at") or not r.get("colour"):
        return []
    why = []
    if owner_alive(r):
        why.append("agent")
    if qcm_open(r["issue"]):
        why.append("qcm")
    if trial_pending(r["issue"]):
        why.append("essai")
    if r.get("legacy"):
        why.append("legacy")
    return why


def claude_projects():
    return os.environ.get("SF_CLAUDE_PROJECTS") or os.path.expanduser("~/.claude/projects")


def agent_idle_min(r):
    """Whole minutes since the owner session last wrote (newest mtime of its transcript and
    its subagents' transcripts), None if the owner is not alive or no file is found. Stat
    only: the transcripts are private and never read. Whole minutes keep the ETag steady."""
    if not owner_alive(r):
        return None
    sid = str((r.get("owner") or {}).get("session", ""))
    if not sid or "/" in sid or sid.startswith("."):
        return None
    base = claude_projects()
    paths = glob.glob(os.path.join(glob.escape(base), "*", glob.escape(sid) + ".jsonl"))
    paths += glob.glob(os.path.join(glob.escape(base), "*", glob.escape(sid), "subagents", "*.jsonl"))
    newest = None
    for p in paths:
        try:
            m = os.stat(p).st_mtime
        except OSError:
            continue
        newest = m if newest is None else max(newest, m)
    return None if newest is None else max(0, int((time.time() - newest) // 60))


def group_of(r):
    return r.get("parent") or r["issue"]


def pick_colour(recs, r, avoid=()):
    """Previous colour if free, else the first free; None if all six are held."""
    taken = {x["colour"] for x in recs.values() if group_of(x) != group_of(r) and held_by(x)}
    taken |= set(avoid)
    prev = r.get("colour") or r.get("last_colour")
    if prev in COLOURS and prev not in taken:
        return prev
    return next((c for c in COLOURS if c not in taken), None)


def all_taken():
    return Fail("6 work packages in progress (%s): finish or remove one first (git worktree list)" % "".join(COLOURS))


# ------------------------------------------------------------------- claim
def find_claude_pid():
    pid = os.getppid()
    for _ in range(12):
        try:
            with open("/proc/%d/comm" % pid) as f:
                comm = f.read().strip()
            with open("/proc/%d/stat" % pid) as f:
                ppid = int(f.read().rsplit(")", 1)[1].split()[1])
        except (OSError, ValueError, IndexError):
            return None
        if "claude" in comm.lower():
            return pid
        if ppid <= 1:
            return None
        pid = ppid
    return None


def current_owner():
    sid = os.environ.get("CLAUDE_CODE_SESSION_ID")
    if not sid:
        return None
    pid = os.environ.get("CLAUDE_PID")
    pid = int(pid) if pid and pid.isdigit() else find_claude_pid()
    start = pid_start(pid) if pid else None
    if start is None:
        return None
    return {"session": sid, "pid": pid, "pid_start": start, "at": time.time()}


def new_record(n):
    return {"issue": n, "kind": "issue", "parent": None, "subs": [], "name": "", "colour": None,
            "last_colour": None, "state": "questions", "waiting": "", "wait_kind": "", "what": "",
            "since": None, "owner": None, "done_at": None, "legacy": False}


LINE_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")
LINE_WT_RE = re.compile(r"^line-")


def check_line(line):
    if not LINE_RE.fullmatch(line or ""):
        raise Fail("not a line name: %r" % line)
    return line


def line_of(recs, n):
    """The integration line of issue n: its own `line`, else its parent's, else `main`."""
    r = recs.get(n)
    if r is None:
        return "main"
    line = r.get("line")
    if not line and r.get("parent") is not None:
        line = (recs.get(r["parent"]) or {}).get("line")
    return line or "main"


def is_line_wt(path):
    """A permanent worktree of an integration line (../_stokesforge/line-<name>), not a work package's."""
    return bool(LINE_WT_RE.match(os.path.basename(path)))


def claim_into(recs, n, owner, name=None, parent=None, subs=None, package=False, avoid=(), line=None, set_line=True):
    """Claim issue n in `recs` (memory only). Returns the changed records.
    `line` is written on n and replaces any earlier one (None removes it); a parent claimed on
    behalf of a sub-issue keeps its own (set_line=False)."""
    changed = []
    if parent is not None:
        p, pc = claim_into(recs, parent, owner, package=True, avoid=avoid, set_line=False)
        changed += pc
        r = recs.get(n) or new_record(n)
        r["parent"] = parent
        colour = p["colour"]
    else:
        r = recs.get(n) or new_record(n)
        colour = pick_colour(recs, r, avoid)
        if colour is None:
            raise all_taken()
    if r.get("colour") != colour or not held_by(r):
        r["since"] = today().isoformat()
    r["colour"] = colour
    r["done_at"] = None
    r["legacy"] = False
    if set_line:
        if line and line != "main":
            r["line"] = line
        else:
            r.pop("line", None)
    if package or subs is not None:
        r["kind"] = "package"
    if subs is not None:
        r["subs"] = subs
    if name:
        r["name"] = name
    if owner:
        r["owner"] = owner
    recs[n] = r
    return r, changed + [r]


def cmd_claim(a):
    owner = current_owner()
    if owner is None and not a.dry_run:
        sys.stderr.write("suivi: no Claude session (CLAUDE_CODE_SESSION_ID / CLAUDE_PID): "
                         "#%d will not be held by an agent\n" % a.issue)
    subs = None
    if a.sub:
        subs = []
        for s in a.sub:
            m, _, t = s.partition("=")
            subs.append({"n": int(m), "title": t})
    avoid = a.avoid.split() if a.avoid else []
    line = check_line(a.line) if a.line else None
    if a.dry_run:
        recs = load_all()
        r, _ = claim_into(recs, a.issue, owner, a.name, a.parent, subs, a.package or bool(subs), avoid, line)
        print(r["colour"])
        return 0
    with Lock():
        recs = load_all()
        time.sleep(float(os.environ.get("SF_SUIVI_SLOW", "0")))   # test seam: widens the race window
        r, changed = claim_into(recs, a.issue, owner, a.name, a.parent, subs, a.package or bool(subs), avoid, line)
        for x in changed:
            save(x)
    print(r["colour"])
    return 0


def cmd_line(a):
    print(line_of(load_all(), a.issue))
    return 0


def cmd_line_clear(a):
    """The line has landed: drop `line` from every record that carries it (scripts/line.sh land)."""
    check_line(a.line)
    n = 0
    with Lock():
        for r in load_all().values():
            if r.get("line") == a.line:
                r.pop("line")
                save(r)
                n += 1
    print("%d record%s cleared" % (n, "" if n == 1 else "s"))
    return 0


def cmd_line_trial(a):
    """Exit 0 if the user's OK on the whole line is recorded: at least one trial entry of issue
    `issue` whose `try` command ends with `try.sh <line>`, and every such entry OK."""
    check_line(a.line)
    mine = [t for t in load_tests(a.issue) if str(t.get("try", "")).strip().endswith("try.sh " + a.line)]
    if not mine:
        print("no trial entry of #%d tries the line %s (suivi.py test add %d ...: try \"scripts/try.sh %s\")"
              % (a.issue, a.line, a.issue, a.line))
        return 1
    todo = [t["id"] for t in mine if t.get("status", "todo") != "ok"]
    if todo:
        print("the trial of the line %s is not OK yet: %s" % (a.line, ", ".join(todo)))
        return 1
    return 0


# --------------------------------------------------------------------- set
def need(recs, n):
    if n not in recs:
        raise Fail("no work package #%d (run scripts/chantier.sh %d first)" % (n, n))
    return recs[n]


def cmd_set(a):
    with Lock():
        recs = load_all()
        r = need(recs, a.issue)
        if a.wait == "you":
            # An action only the user can do is a card on the page, never a terminal note alone (#483).
            if not (trial_pending(a.issue) or qcm_open(a.issue)):
                if not a.force:
                    raise Fail("#%d has no card for the user: `--wait you` is only a complement. Put the action on "
                               "the tracking page: suivi.py test add %d entries.json (with `try`, and "
                               "\"kind\": \"measure\" for a measurement) or suivi.py qcm pose %d data.js; "
                               "or pass --force and justify it in the report" % (a.issue, a.issue, a.issue))
                sys.stderr.write("suivi: --force: `--wait you` on #%d with no card on the page; the report must "
                                 "justify it\n" % a.issue)
        # state and what are kept when not passed. waiting and wait_kind are an agent note:
        # the next `set` erases them unless it restates them (E1, #449).
        for key, val in (("state", a.state), ("what", a.what)):
            if val is not None:
                r[key] = val
        r["waiting"] = a.waiting or ""
        r["wait_kind"] = a.wait or ""
        save(r)
    return 0


# ------------------------------------------------------------ pause / done
def free_colour(r):
    r["last_colour"] = r.get("colour") or r.get("last_colour")
    r["colour"] = None


def parse_removed(items):
    out = []
    for v in items or []:
        d, _, rest = v.partition(":")
        b, _, h = rest.partition(":")
        if not d or not b or not h:
            raise Fail("--removed wants dir:branch:head, got %r" % v)
        out.append({"dir": d, "branch": b, "head": h})
    return out


def is_paused(recs, n):
    r = recs.get(n)
    return bool(r and r.get("paused"))


def group_paused(recs, root):
    return any(is_paused(recs, m) for m in members_of(recs, root))


def issue_paused(recs, n):
    """The issue itself or its package parent is paused (#563)."""
    r = recs.get(n) or {}
    return is_paused(recs, n) or is_paused(recs, r.get("parent"))


def drop_stored_merge(root):
    for p in (deliver_path(root), deliver_msg_path(root)):
        try:
            os.remove(p)
        except OSError:
            pass


def cmd_pause(a):
    with Lock():
        recs = load_all()
        r = need(recs, a.issue)
        was = r.get("colour")
        r["owner"] = None
        r["legacy"] = False
        if a.full:
            prev = r.get("paused") if isinstance(r.get("paused"), dict) else {}
            r["paused"] = {"at": prev.get("at") or datetime.datetime.now().isoformat(timespec="seconds"),
                           "by": os.environ.get("CLAUDE_CODE_SESSION_ID") or "cli",
                           "worktrees": parse_removed(a.removed)}
            free_colour(r)                 # even with a trial entry or a form open: they stay in « En attente »
            drop_stored_merge(group_of(r))
            if r.get("kind") == "package":
                for x in recs.values():
                    if x.get("parent") == a.issue and not x.get("done_at") and x.get("colour"):
                        x["owner"] = None
                        free_colour(x)
                        save(x)
        elif not held_by(r):
            free_colour(r)
        save(r)
        parent = recs.get(r.get("parent")) if r.get("parent") else None
        label = "paused" if r.get("kind") == "package" else "paused-issue"
        if parent and a.full and parent.get("colour"):
            print(colour_line("paused-sub", a.issue, parent["issue"], parent["colour"]))
        elif r.get("colour"):
            print(colour_line("kept", r["colour"], why_text(r)))
        elif was:
            print(colour_line(label, a.issue, was))
        else:
            print(colour_line("paused-already", a.issue))
    return 0


def cmd_paused(a):
    return 0 if issue_paused(load_all(), a.issue) else 1


def cmd_paused_info(a):
    p = (load_all().get(a.issue) or {}).get("paused")
    if not isinstance(p, dict):
        return 1
    json.dump(p, sys.stdout, ensure_ascii=False)
    print()
    return 0


def cmd_resumed(a):
    """End of a resume: the pause marks of the issue and of its package parent go, LAST (a killed resume merges again)."""
    with Lock():
        recs = load_all()
        for n in (a.issue, (recs.get(a.issue) or {}).get("parent")):
            r = recs.get(n)
            if r and "paused" in r:
                r.pop("paused")
                save(r)
    return 0


def cmd_trial_kept(a):
    """The reason the service or try.sh left a pause-trial folder in place (the page says so); `--clear` removes it."""
    with Lock():
        r = need(load_all(), a.issue)
        if not isinstance(r.get("paused"), dict):
            return 1
        if a.clear:
            r["paused"].pop("kept", None)
        elif a.code:
            r["paused"]["kept"] = a.code
        save(r)
    return 0


def cmd_owner_check(a):
    settle_owner_check(a.issue)
    return 0


def cmd_deliver_live(a):
    recs = load_all()
    run = effective_run(deliver_record(group_of(recs[a.issue]))) if a.issue in recs else None
    return 0 if run and run["state"] in RUN_LIVE else 1


def cmd_trial_todo(a):
    print(sum(1 for t in load_tests(a.issue) if t.get("status", "todo") == "todo"))
    return 0


def cmd_pause_summary(a):
    """Lines for the pause comment on GitLab: open entries and forms, entries citing the removed folder."""
    n = a.issue
    todo = [t for t in sorted(load_tests(n), key=lambda t: natural(t["id"])) if t.get("status", "todo") == "todo"]
    forms = qcm_open_ids(n)
    pat = re.compile(r"feature%d[a-z]*/" % n)

    def cites(t):
        vals = [t.get("try", "")] + list(t.get("where") or []) + list(t.get("steps") or [])
        return any(pat.search(str(v)) for v in vals)
    print("Open trial entries: " + (", ".join("%s (%s)" % (t["id"], t.get("title", "")) for t in todo) or "none"))
    print("Open forms: " + (", ".join(forms) or "none"))
    cited = [t["id"] for t in sorted(load_tests(n), key=lambda t: natural(t["id"])) if cites(t)]
    if cited:
        print("Entries whose steps cite feature%d/ paths (re-read them after the resume): %s" % (n, ", ".join(cited)))
    return 0


def why_text(r):
    return ", ".join({"agent": "agent", "qcm": colour_line("reason-qcm"), "essai": colour_line("reason-trial"),
                      "legacy": colour_line("reason-legacy")}[w]
                     for w in held_by(r))


def cmd_done(a):
    with Lock():
        recs = load_all()
        r = need(recs, a.issue)
        had = bool(held_by(r))
        colour = r.get("colour")
        r["done_at"] = today().isoformat()
        r["owner"] = None
        r["legacy"] = False
        free_colour(r)
        save(r)
        if had and colour:
            print(colour_line("freed", colour))
        else:
            print(colour_line("done-paused" if r.get("kind") == "package" else "done-issue", a.issue))
    return 0


def cmd_is_package(a):
    r = load_all().get(a.issue)
    return 0 if r and r.get("kind") == "package" else 1


def members_of(recs, n):
    ids = [n] + [x["issue"] for x in recs.values() if x.get("parent") == n]
    ids += [s["n"] for s in (recs.get(n) or {}).get("subs", [])]
    return sorted(set(ids))


def cmd_members(a):
    print(" ".join(str(i) for i in members_of(load_all(), a.issue)))
    return 0


def cmd_release_line(a):
    """The line printed after a worktree of issue n was removed (call it AFTER the removal)."""
    with Lock():
        recs = load_all()
        r = recs.get(a.issue)
        if r is None or not (r.get("colour") or r.get("last_colour")):
            print(colour_line("nocolour"))
            return 0
        colour = r.get("colour") or r.get("last_colour")
        sibs = [os.path.basename(w) for w in worktrees() if issue_of(w) == a.issue]
        reason = None
        blocking = False
        if sibs:
            reason, blocking = ", ".join(sibs), True
        elif qcm_open(a.issue):
            reason, blocking = colour_line("reason-qcm"), True
        elif trial_pending(a.issue):
            reason, blocking = colour_line("reason-trial"), True
        elif r.get("parent") and r["parent"] in recs and held_by(recs[r["parent"]]):
            reason = colour_line("reason-package", r["parent"])
        if a.mark_done and not blocking:
            r["done_at"] = today().isoformat()
            r["owner"] = None
            r["legacy"] = False
            free_colour(r)
            save(r)
        print(colour_line("kept", colour, reason) if reason else colour_line("freed", colour))
    return 0


# ------------------------------------------------------------------ status
def days_since(iso):
    try:
        d = datetime.date.fromisoformat(iso)
    except (TypeError, ValueError):
        return iso, 0
    return iso, (today() - d).days


def pause_view(r):
    """Steady fields of a full pause for the page (#563): the branch kept, why a trial folder stayed. No timestamp (ETag)."""
    p = r.get("paused")
    if not isinstance(p, dict):
        return {}
    wts = p.get("worktrees") or []
    return {"pause": {"branch": (wts[0].get("branch") if wts and isinstance(wts[0], dict) else "") or "",
                      "kept": p.get("kept") or ""}}


def build_status():
    recs = load_all()
    wts = worktrees()
    by_issue = {}
    colourless = []
    for w in wts:
        if is_line_wt(w):
            continue
        n = issue_of(w)
        if n in recs:
            by_issue.setdefault(n, []).append(os.path.basename(w))
        else:
            colourless.append(os.path.basename(w))
    members = {}
    for r in recs.values():
        members.setdefault(group_of(r), []).append(r)

    def group_wts(g):
        return sorted(w for m in members.get(g, []) for w in by_issue.get(m["issue"], []))

    answered = {m.get("issue") for m in map(read_json, glob.glob(os.path.join(suivi_dir(), "qcm", "*", "meta.json")))
                if isinstance(m, dict) and m.get("finished")}
    colours = []
    for c in COLOURS:
        held = [r for r in recs.values() if r.get("colour") == c and held_by(r)]
        if not held:
            colours.append({"colour": c, "free": True})
            continue
        groups = sorted({group_of(r) for r in held})
        g = groups[0]
        gh = [r for r in held if group_of(r) == g]
        parent = recs.get(g)
        pkg = parent if parent and parent.get("kind") == "package" else None
        lead = next((r for r in gh if r["issue"] != g), gh[0])
        since, days = days_since(min(r.get("since") or "9999" for r in gh))
        why = sorted({w for r in gh for w in held_by(r)})
        holder = next((r for r in gh if "agent" in held_by(r)), None)
        colours.append({
            "colour": c, "free": False, "issue": g, "issues": groups,
            "package": {"parent": g, "subs": pkg.get("subs", [])} if pkg else None,
            "name": (pkg or lead).get("name", ""), "state": lead.get("state", ""),
            "what": lead.get("what", ""), "waiting": lead.get("waiting", ""), "wait_kind": lead.get("wait_kind", ""),
            **({"line": line_of(recs, lead["issue"])} if line_of(recs, lead["issue"]) != "main" else {}),
            "held_by": why, "agent_idle_min": agent_idle_min(holder) if holder else None,
            **wait_view(recs, g), "qcm_answered": any(m in answered for m in members_of(recs, g)),
            "worktrees": group_wts(g), "since": since, "days": days})
    paused, done = [], []
    for r in recs.values():
        if r.get("done_at"):
            done.append({"issue": r["issue"], "name": r.get("name", ""), "done_at": r["done_at"]})
        elif not held_by(r) and r.get("parent") is None:
            since, days = days_since(r.get("since"))
            paused.append({"issue": r["issue"], "kind": r.get("kind", "issue"), "name": r.get("name", ""),
                           "last_colour": r.get("colour") or r.get("last_colour"), "subs": r.get("subs", []),
                           "what": r.get("what", ""), "agent_idle_min": agent_idle_min(r),
                           **wait_view(recs, r["issue"]), **pause_view(r),
                           "worktrees": group_wts(r["issue"]), "since": since, "days": days})
        elif not held_by(r):
            since, days = days_since(r.get("since"))
            paused.append({"issue": r["issue"], "kind": "issue", "parent": r["parent"], "name": r.get("name", ""),
                           "last_colour": r.get("colour") or r.get("last_colour"), "subs": [],
                           "what": r.get("what", ""), "agent_idle_min": agent_idle_min(r),
                           **wait_view(recs, group_of(r)), **pause_view(r),
                           "worktrees": by_issue.get(r["issue"], []), "since": since, "days": days})
    done.sort(key=lambda d: (d["done_at"], d["issue"]), reverse=True)
    return {"colours": colours, "paused": sorted(paused, key=lambda p: p["issue"]),
            "colourless": sorted(colourless), "done": done}


# Disk guard (#648). MIRROR of scripts/workflow-lib.sh (SF_DISK_*_KB, the one place that documents them; the
# cargo queue mirrors them too, and scripts/cargo-queue-test.py checks the three defaults agree).
DISK_WARN_KB = 80 * 1024 * 1024
DISK_FLOOR_KB = 40 * 1024 * 1024


def _env_kb(name, default):
    try:
        return int(os.environ.get(name, default))
    except ValueError:
        return default


def disk_view():
    """Free space of the dev volume: {avail_kb, warn_kb, floor_kb, level: ok|warn|floor} (seam SF_DF_AVAIL_KB), or
    None when it cannot be read."""
    warn, floor = _env_kb("SF_DISK_WARN_KB", DISK_WARN_KB), _env_kb("SF_DISK_FLOOR_KB", DISK_FLOOR_KB)
    try:
        if os.environ.get("SF_DF_AVAIL_KB"):
            avail = int(os.environ["SF_DF_AVAIL_KB"])
        else:
            st = os.statvfs(main_dir())
            avail = st.f_bavail * st.f_frsize // 1024
    except (OSError, ValueError):
        return None
    return {"avail_kb": avail, "warn_kb": warn, "floor_kb": floor,
            "level": "floor" if avail < floor else "warn" if avail < warn else "ok"}


def disk_text(d):
    """The `disk:` line of `status`, only below the warning level."""
    if not d or d["level"] == "ok":
        return None
    return "disk: %d GB free (warning under %d GB, floor %d GB)" % (
        d["avail_kb"] // 1024 // 1024, d["warn_kb"] // 1024 // 1024, d["floor_kb"] // 1024 // 1024)


DONE_WINDOW_DAYS = 2        # `status` lists a done issue for this many days (done_at is a date: about 48 h)


def short_sha(sha):
    return str(sha or "")[:8]


def live_view(recs, root):
    """The LIVE state of a work package (#593), computed from the files only (never from the agent's declared
    `--state`): open and unread forms, trial entry counts, the merge step, and who acts next. Read-only: it
    reads the heard file but never records anything, and arms no wait. Same notion of who acts as the page's cardLine."""
    members = members_of(recs, root)
    items, open_forms, todos = scan_group(members, root)
    sid = owner_session(recs.get(root))
    unseen = {e["id"] for e in unseen_events(items, load_heard(root, sid))}
    forms = []
    for qid in open_forms:
        pr = qcm_progress(qid, read_json(os.path.join(qcm_dir(qid), "meta.json")) or {})
        forms.append({"id": qid, "answered": pr["answered"], "total": pr["total"], "finished": False})
    for it in items.values():
        if it["kind"] == "form" and it["id"] in unseen:
            forms.append({"id": it["id"][len("qcm:"):], "answered": None, "total": None, "finished": True})
    tests = [it for it in items.values() if it["kind"] == "test"]
    counts = {"ok": sum(1 for t in tests if t["status"] == "ok"), "todo": len(todos),
              "retour": sum(1 for t in tests if t["status"] == "retour"),
              "unsettled": sum(1 for t in tests if t["status"] == "retour" and not t["settled"])}
    ready = merge_ready(items)
    drec = deliver_record(root)
    run = effective_run(drec)
    paused = group_paused(recs, root)
    clicked = any(it["kind"] == "merge" for it in items.values())
    merge = None
    if run:
        st = run["state"]
        if st in RUN_LIVE:
            merge = ("running", "running")
        elif st == "ok":
            merge = ("delivered", "delivered as %s" % (short_sha(run.get("merge")) or "?"))
        else:
            merge = ("failed", "failed: %s" % (run.get("reason") or "unknown"))
    elif ready and paused:
        merge = ("paused", "paused, resume the issue to merge")
    elif ready and clicked:
        merge = ("click", "click received")
    elif ready and drec:
        merge = ("stored", "message stored, waits for the user's click")
    elif ready:
        merge = ("preparing", "agent prepares")
    user_open = any(not f["finished"] for f in forms) or counts["todo"] > 0 or (merge is not None and merge[0] == "stored")
    if user_open:
        nxt = "user"
    elif merge is not None and merge[0] == "running":
        nxt = "none"
    else:
        nxt = "agent"
    return {"forms": forms, "trial": counts if tests else None,
            "merge": {"step": merge[0], "text": merge[1]} if merge else None, "next": nxt}


def live_text(v):
    parts = []
    for f in v["forms"]:
        parts.append("form %s finished (unread)" % f["id"] if f["finished"]
                     else "form %s %d/%d answered" % (f["id"], f["answered"], f["total"]))
    t = v["trial"]
    if t:
        bits = ["%d ok" % t["ok"], "%d todo" % t["todo"]]
        if t["retour"]:
            bits.append("%d retour (%d unsettled)" % (t["retour"], t["unsettled"]))
        parts.append("trial: " + ", ".join(bits))
    if v["merge"]:
        parts.append("merge: " + v["merge"]["text"])
    parts.append("next: " + v["next"])
    return "; ".join(parts)


def done_view(r):
    """How a done issue was merged: {merge: sha or "", at: "YYYY-MM-DD HH:MM" or ""}. Sources, in order: the stored
    run of the package (`deliver/<root>.json`), the `commit` of its merged trial entries, the `Merge #<n>` commit of main."""
    root = group_of(r)
    run = effective_run(deliver_record(root))
    sha, at = "", ""
    if run and run.get("state") == "ok":
        sha = run.get("merge") or ""
        ts = run.get("ended")
        if ts is None:
            try:
                ts = os.stat(deliver_log_path(root)).st_mtime
            except OSError:
                ts = run.get("launched")
        if ts:
            at = datetime.datetime.fromtimestamp(float(ts)).strftime("%Y-%m-%d %H:%M")
    if not sha:
        sha = next((str(t["commit"]) for t in load_tests(r["issue"]) if t.get("commit")), "")
    if not sha:         # a merge older than the stored runs: the `Merge #<n>` commit on main
        m = main_dir()
        out = git("log", "main", "--first-parent", "-1", "--extended-regexp", "--grep=^Merge #%d[: ]" % r["issue"],
                  "--format=%H %cI", cwd=m) if m else ""
        if out:
            sha, when = out.split(" ", 1)
            try:
                at = datetime.datetime.fromisoformat(when).strftime("%Y-%m-%d %H:%M")
            except ValueError:
                pass
    return {"merge": sha, "at": at}


def done_text(e):
    return "done: #%d %s merged as %s at %s" % (e["issue"], e["name"], short_sha(e["merged"]["merge"]) or "unknown sha",
                                               e["merged"]["at"] or e["done_at"])


OVERLAP_SHOWN = 3           # paths named on an `overlap:` line


def package_files(recs):
    """{package root: set of files it changes against the merge-base of local `main`} (#600). A package is the
    parent and all its sub-issues: the files of all its worktrees (committed and uncommitted tracked changes) are
    merged. A paused package without a folder reads its branch tip. A git failure skips that worktree or branch,
    never the command: `status` is read-only and runs often. One merge-base and one diff per worktree, no network."""
    m = main_dir()
    files = {}
    if not m:
        return files

    def diff_of(where, tip):
        base = git("-C", where, "merge-base", "main", tip)
        if not base:
            return None
        rc, out = git_rc("-C", where, "diff", "--name-only", base, *([] if tip == "HEAD" else [tip]))
        return set(out.split("\n")) - {""} if rc == 0 else None

    live = {r["issue"] for r in recs.values() if not r.get("done_at")}
    with_wt = set()
    for w in worktrees():
        n = issue_of(w) if not is_line_wt(w) else None
        if n not in live or not os.path.isdir(w):
            continue
        with_wt.add(n)
        try:
            got = diff_of(w, "HEAD")
        except Exception:
            got = None
        if got is not None:
            files.setdefault(group_of(recs[n]), set()).update(got)
    branches = {}
    for b in git("-C", m, "for-each-ref", "--format=%(refname:short)", "refs/heads/feature/").splitlines():
        mt = re.match(r"^feature/(\d+)-", b)
        if mt:
            branches.setdefault(int(mt.group(1)), b)
    for n in sorted(live - with_wt):
        if n in branches and not held_by(recs[n]):
            try:
                got = diff_of(m, branches[n])
            except Exception:
                got = None
            if got is not None:
                files.setdefault(group_of(recs[n]), set()).update(got)
    return {g: f for g, f in files.items() if f}


def overlaps_of(recs):
    """Pairs of work packages that change a file in common (#600): [{"issues": [a, b], "files": [...]}], by issue numbers."""
    files = package_files(recs)
    out = []
    for a in sorted(files):
        for b in sorted(files):
            if a < b and files[a] & files[b]:
                out.append({"issues": [a, b], "files": sorted(files[a] & files[b])})
    return out


def overlap_text(o):
    fs = o["files"]
    more = ", \u2026" if len(fs) > OVERLAP_SHOWN else ""
    return "overlap: #%d \u2194 #%d: %d file%s (%s%s)" % (o["issues"][0], o["issues"][1], len(fs), "" if len(fs) == 1 else "s",
                                                      ", ".join(fs[:OVERLAP_SHOWN]), more)


def status_decorate(s, recs):
    """New keys only: `live` on every held colour and paused entry; `merged` and `recent` on every done entry;
    `overlaps` (#600) for the work packages that change the same files."""
    s["overlaps"] = overlaps_of(recs)
    for e in s["colours"]:
        if not e["free"]:
            e["live"] = live_view(recs, e["issue"])
    for p in s["paused"]:
        p["live"] = live_view(recs, group_of(recs[p["issue"]]))
    for d in s["done"]:
        d["merged"] = done_view(recs[d["issue"]])
        d["recent"] = days_since(d["done_at"])[1] <= DONE_WINDOW_DAYS
    return s


def status_filter(s, recs, n):
    """Only what concerns issue `n`: its colour (held directly or through its package), its pause, its done line."""
    r = recs.get(n)
    if r is None:
        return dict(s, colours=[], paused=[], overlaps=[o for o in s["overlaps"] if n in o["issues"]], colourless=[w for w in s["colourless"] if issue_of(w) == n], done=[],
                    query={"issue": n, "found": False})
    root = group_of(r)
    cols = [e for e in s["colours"] if not e["free"] and (e["issue"] == root or n in e["issues"])]
    return dict(s, colours=cols, overlaps=[o for o in s["overlaps"] if root in o["issues"]], paused=[p for p in s["paused"] if p["issue"] in (n, root)],
                colourless=[], done=[d for d in s["done"] if d["issue"] == n], query={"issue": n, "found": True})


def cmd_status(a):
    recs = load_all()
    s = status_decorate(build_status(), recs)
    s["disk"] = disk_view()
    if a.issue is not None:
        s = status_filter(s, recs, a.issue)
    if a.json:
        s = dict(s, labels=read_json(labels_path()))
        json.dump(s, sys.stdout, ensure_ascii=False, indent=1)
        print()
        return 0
    if a.issue is not None and not (s["colours"] or s["paused"] or s["done"] or s["colourless"]):
        print("#%d: %s" % (a.issue, "unknown (no record, no worktree)" if not s["query"]["found"]
                           else "no colour, not paused, not done (nothing recorded)"))
    for e in s["colours"]:
        if e["free"]:
            print(e["colour"], "free")
            continue
        if e["package"]:
            who = "package #%d (%s)" % (e["package"]["parent"], ", ".join("#%d" % x["n"] for x in e["package"]["subs"]))
        else:
            who = "#%d" % e["issue"]
        flag = "  CONFLICT: " + ", ".join("#%d" % i for i in e["issues"]) if len(e["issues"]) > 1 else ""
        parts = [e["colour"], who, e["name"], "[%s]" % e["state"] if e["state"] else "",
                 "held by " + "+".join(e["held_by"]), " ".join(e["worktrees"]),
                 "since", e["since"], "(%d d)" % e["days"] + flag, "| " + live_text(e["live"])]
        print(" ".join(p for p in parts if p))
    if s["colourless"]:
        print("no colour:", " ".join(s["colourless"]))
    for p in s["paused"]:
        what = "package #%d" % p["issue"] if p["kind"] == "package" else "#%d" % p["issue"]
        print("paused: %s %s since %s (%d d) %s | %s" % (what, p["name"], p["since"], p["days"], " ".join(p["worktrees"]),
                                                       live_text(p["live"])))
    for o in s["overlaps"]:
        print(overlap_text(o))
    if a.issue is not None:
        for d in s["done"]:
            print(done_text(d))
    else:           # one line, newest first: the relaying session reads it at every call
        recent = sorted((d for d in s["done"] if d["recent"]), key=lambda d: d["merged"]["at"] or d["done_at"], reverse=True)
        if recent:
            print("done (%d d): %s" % (DONE_WINDOW_DAYS, ", ".join(
                "#%d %s %s" % (d["issue"], short_sha(d["merged"]["merge"]) or "?", d["merged"]["at"] or d["done_at"])
                for d in recent)))
    if a.issue is None:
        for l in labels_status_lines():
            print(l)
        if disk_text(s.get("disk")):
            print(disk_text(s["disk"]))
    return 0


# ------------------------------------------------------------------- check
def cmd_check(a):
    recs = load_all()
    wts = [w for w in worktrees() if not is_line_wt(w)]
    problems = []
    seen = {}
    for r in recs.values():
        if held_by(r):
            seen.setdefault(r["colour"], set()).add(group_of(r))
    for c, groups in seen.items():
        if len(groups) > 1:
            problems.append("colour %s is held by %s" % (c, ", ".join("#%d" % g for g in sorted(groups))))
    wt_issues = {issue_of(w) for w in wts}
    for r in recs.values():
        if r.get("kind") != "package" and not r.get("done_at") and not r.get("paused") and r["issue"] not in wt_issues:
            problems.append("issue #%d has a record but no worktree and is not done" % r["issue"])
    for w in wts:
        if issue_of(w) not in recs:
            problems.append("worktree %s has no record" % os.path.basename(w))
    by_issue = {}
    for q in open_qcms():
        by_issue.setdefault(q["issue"], []).append(q["id"])
    for n, ids in sorted(by_issue.items(), key=lambda kv: str(kv[0])):
        if len(ids) > 1:
            problems.append("issue #%s has %d open forms: %s (withdraw the extra one with qcm withdraw)"
                            % (n, len(ids), ", ".join(ids)))
    for t in sorted(load_tests(), key=lambda t: natural(t["id"])):
        n = t["id"].split("-")[0]
        r = recs.get(int(n)) if n.isdigit() else None
        if t.get("status") == "retour" and not t.get("settled") and (r is None or r.get("done_at")):
            problems.append("entry %s is an unsettled retour of issue #%s (%s): suivi.py test settle %s --note ..."
                            % (t["id"], n, "done" if r else "no record", t["id"]))
        if t.get("status") == "ok" and str(t.get("idea") or "").strip() and not t.get("settled") and r is not None and r.get("done_at"):
            problems.append("entry %s carries an unsettled idea on done issue #%s: suivi.py test settle %s --note \"#N\" (later) or --commit (done)"
                            % (t["id"], n, t["id"]))
    owner = os.environ.get("CLAUDE_CODE_SESSION_ID") or "cli"
    write_json(os.path.join(suivi_dir(), "control.json"),
               {"at": datetime.datetime.now().isoformat(timespec="seconds"), "by": owner, "problems": problems})
    for p in problems:
        print(p)
    return 1 if problems else 0


# ----------------------------------------------------------------- migrate
def cmd_migrate(a):
    """Create the records of the old layout (git-dir colour files, .packages), once."""
    with Lock():
        recs = load_all()
        made = []
        pdir = os.path.join(os.path.dirname(suivi_dir()), ".packages")
        member_of = {}
        for p in sorted(glob.glob(os.path.join(pdir, "*"))):
            if not os.path.isfile(p) or not os.path.basename(p).isdigit():
                continue
            n = int(os.path.basename(p))
            lines = open(p, encoding="utf-8").read().split("\n")
            colour = lines[0].strip() or None
            subs = []
            for l in lines[1:]:
                m, _, t = l.partition("\t")
                if m.isdigit():
                    subs.append({"n": int(m), "title": t})
                    member_of[int(m)] = n
            since = datetime.date.fromtimestamp(os.path.getmtime(p)).isoformat()
            if n not in recs:
                r = new_record(n)
                r.update(kind="package", subs=subs, colour=colour, last_colour=colour, since=since,
                         legacy=bool(colour))
                recs[n] = r
                save(r)
                made.append(n)
        for w in worktrees():
            n = issue_of(w)
            if n is None or n in recs:
                continue
            f = os.path.join(git("-C", w, "rev-parse", "--absolute-git-dir"), "stokesforge-colour")
            if not os.path.isfile(f):
                continue
            colour = open(f, encoding="utf-8").read().strip() or None
            r = new_record(n)
            # Other sessions may be running with no owner recorded: hold the colour until
            # the issue is claimed, paused or done (the worktree is live, we just listed it).
            r.update(parent=member_of.get(n), colour=colour, last_colour=colour, legacy=bool(colour),
                     since=datetime.date.fromtimestamp(os.path.getmtime(f)).isoformat())
            recs[n] = r
            save(r)
            made.append(n)
    print("migrated: %s" % (" ".join("#%d" % n for n in made) or "nothing to do"))
    return 0


# ------------------------------------------------------------- session-end
def cmd_session_end(a):
    """SessionEnd hook: touch ended/<session_id>. Never fails, takes no lock."""
    try:
        data = json.loads(sys.stdin.read())
        sid = str(data["session_id"])
        if not re.fullmatch(r"[A-Za-z0-9._-]+", sid) or sid in (".", ".."):
            return 0
        d = os.path.join(suivi_dir(), "ended")
        if not os.path.isdir(os.path.dirname(d)):
            return 0
        os.makedirs(d, exist_ok=True)
        p = os.path.join(d, sid)
        with open(p, "a"):
            pass
        os.utime(p, None)
    except Exception:
        pass
    return 0


# -------------------------------------------------------------------- wait
WAIT_TIMEOUT = 72 * 3600     # wall clock, then the wait says so and the agent re-arms
BASE_FP = "todo|"            # fingerprint of a trial entry nobody answered: not an event


def wait_poll():
    try:
        return max(0.01, float(os.environ.get("SF_SUIVI_WAIT_POLL", "5")))
    except ValueError:
        return 5.0


def wait_settle():
    try:
        return max(0.0, float(os.environ.get("SF_SUIVI_WAIT_SETTLE", "180")))
    except ValueError:
        return 180.0


def should_wake(events, todos, last_change, now, settle):
    """THE wake policy (#454), the only place that decides. `events` are the unseen ones
    (kind, status, comment, images), `todos` the watched `try` entries still `todo`, `last_change` the time
    of the latest change of any watched entry, `settle` the delay in seconds.
    Wake only when the agent has something to do: a finished form, or no `todo` left (at once);
    a Retour, a comment or an image while entries remain `todo` (settle after the last change of any entry,
    each change restarting it). A plain OK with `todo` left wakes nothing and stays unseen."""
    if not events:
        return False
    if any(e["kind"] in ("form", "merge", "withdrawn", "deliver") for e in events) or todos == 0:
        return True
    if any(e["status"] == "retour" or e["comment"] or e.get("images") or e.get("idea") for e in events):
        return now - last_change >= settle
    return False


def waits_dir():
    return os.path.join(suivi_dir(), "waits")


def heard_path(root):
    return os.path.join(suivi_dir(), "heard", "%d.json" % root)


def load_heard(root, sid):
    """What session `sid` heard of group `root`. An empty `sid` is an issue nobody owns (paused, #563):
    it keeps what its last session heard, so answers already handled do not read as unread."""
    d = read_json(heard_path(root))
    if isinstance(d, dict) and isinstance(d.get("seen"), dict) and (d.get("session") == sid if sid else True):
        return d["seen"]
    return {}


def save_heard(root, sid, seen):
    write_json(heard_path(root), {"session": sid, "seen": seen})


def merge_path(root):
    return os.path.join(suivi_dir(), "merge", "%d.json" % root)


def settled_by(t):
    s = t.get("settled")
    return str(s.get("by", "")) if isinstance(s, dict) else ("" if not s else "?")


def merge_ready(items):
    """The merge condition: at least one `try` entry and every one of them OK, or a retour settled (#496)."""
    tests = [it for it in items.values() if it["kind"] == "test"]
    return bool(tests) and all(it["status"] == "ok" or (it["status"] == "retour" and it["settled"]) for it in tests)


def merge_key(items):
    """What a merge request is bound to: any change of a trial entry (a Retour, an un-tick and a new
    tick) voids it, since each rewrite moves the file's mtime."""
    raw = json.dumps(sorted((it["id"], it["status"], it["comment"], it["mns"], it["settled"]) for it in items.values()
                            if it["kind"] == "test"))
    return hashlib.sha1(raw.encode("utf-8")).hexdigest()[:16]


def merge_request(root, items):
    """The live merge request {at, key} for the group, or None (no file, condition gone, entries changed)."""
    d = read_json(merge_path(root))
    if isinstance(d, dict) and merge_ready(items) and d.get("key") == merge_key(items):
        return d
    return None


# ------------------------------------------------------------------ deliver (#531)
# The page's « Fusionner » click makes `serve` start `scripts/deliver.sh` itself, so Claude's permission
# system is never involved in a merge. The agent only STORES the message beforehand (`merge-message`) and cleans up
# afterwards. Everything about a merge of a package root lives in deliver/<root>.json:
#   {issue, msg, wait_tag, head, branch, run}   run = null | {state, reason, rc, merge, pid, pid_start, launched}
# state: running | retesting (exit 3 loop) | ok | failed | interrupted (a live state whose process is gone).
RUN_LIVE = ("running", "retesting")
RUN_STATES = RUN_LIVE + ("ok", "failed", "interrupted")
LAUNCH_GRACE = 60            # seconds a launched run may take to register its pid before it reads as interrupted
DELIVER_ATTEMPTS = 3         # deliver.sh runs in one click (exit 3 = main moved: retest, deliver again)
CLOSING_RE = re.compile(r"\b(clos(e|es|ed)|fix(es|ed)?|resolv(e|es|ed)) +#[0-9]+", re.I)


def deliver_path(root):
    return os.path.join(suivi_dir(), "deliver", "%d.json" % root)


def deliver_log_path(root):
    return os.path.join(suivi_dir(), "deliver", "%d.log" % root)


def deliver_msg_path(root):
    return os.path.join(suivi_dir(), "deliver", "%d.msg" % root)


def deliver_record(root):
    """The stored merge preparation of the group, or None."""
    d = read_json(deliver_path(root))
    return d if isinstance(d, dict) and isinstance(d.get("issue"), int) and d.get("msg") else None


def effective_run(rec):
    """The run of a record as it reads now: a live state whose process is gone is `interrupted`."""
    run = rec.get("run") if rec else None
    if not isinstance(run, dict) or run.get("state") not in RUN_STATES:
        return None
    if run["state"] in RUN_LIVE:
        pid = run.get("pid")
        if pid is None:
            dead = time.time() - float(run.get("launched") or 0) > LAUNCH_GRACE
        else:
            dead = pid_start(pid) != run.get("pid_start")
        if dead:
            return dict(run, state="interrupted", reason="the run stopped before it finished (see the log)")
    return run


def deliver_patch(root, run=None, **top):
    """Atomic update of the record: merge `run` fields into its run (None leaves it), set top-level fields."""
    with Lock():
        rec = deliver_record(root)
        if rec is None:
            return None
        if run is not None:
            rec["run"] = dict(rec.get("run") or {}, **run)
        rec.update(top)
        write_json(deliver_path(root), rec)
        return rec


def issue_branch(n):
    """(branch, head sha, worktree path or "") of the issue's single branch feature/<n>-*."""
    m = main_dir()
    if not m:
        raise Fail("not inside the StokesForge repository")
    rc, out = git_rc("-C", m, "for-each-ref", "--format=%(refname:short) %(objectname)", "refs/heads/feature/")
    hits = [l.split() for l in out.splitlines() if re.match(r"feature/%d-" % n, l)]
    if len(hits) != 1:
        raise Fail("%s branch feature/%d-*" % ("no" if not hits else "several", n))
    branch, sha = hits[0]
    wt = ""
    rc, out = git_rc("-C", m, "worktree", "list", "--porcelain")
    cur = ""
    for l in out.splitlines():
        if l.startswith("worktree "):
            cur = l[len("worktree "):]
        elif l == "branch refs/heads/" + branch:
            wt = cur
    return branch, sha, wt


def cmd_merge_message(a):
    """Store the merge message of an issue, once all its trial entries are OK; the page's button then appears (#531).
    The same checks as deliver.sh, so a refusal comes now and not at the click."""
    recs = load_all()
    if a.issue not in recs:
        raise Fail("no record for #%d" % a.issue)
    root = group_of(recs[a.issue])
    try:
        with open(a.file, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise Fail("cannot read the message file %s: %s" % (a.file, e))
    first = text.split("\n", 1)[0]
    if not first.startswith("Merge #%d:" % a.issue):
        raise Fail("the first line of the message must start with 'Merge #%d:' (got: %s)" % (a.issue, first))
    line = line_of(recs, a.issue)
    if line != "main":
        if a.wait_tag:
            raise Fail("#%d is on the line %s: --wait-tag is for main, a line merge proves nothing yet" % (a.issue, line))
        if CLOSING_RE.search(text):
            raise Fail("#%d is on the line %s: the message may not close an issue (Closes/Fixes/Resolves #n); write Refs #n"
                       % (a.issue, line))
    if a.wait_tag and re.search(r"\b(clos(e|es|ed)|fix(es|ed)?|resolv(e|es|ed)) +#%d\b" % a.issue, text, re.I):
        raise Fail("the message closes #%d, but --wait-tag keeps it open until the tag: remove that line" % a.issue)
    branch, head, _ = issue_branch(a.issue)
    ideas = unsettled_ideas(a.issue)
    with Lock():
        os.makedirs(os.path.dirname(deliver_path(root)), exist_ok=True)
        tmp = deliver_msg_path(root) + ".tmp.%d" % os.getpid()
        with open(tmp, "w", encoding="utf-8") as f:
            f.write(text)
        os.replace(tmp, deliver_msg_path(root))
        write_json(deliver_path(root), {"issue": a.issue, "msg": deliver_msg_path(root), "wait_tag": a.wait_tag or "",
                                        "head": head, "branch": branch, "stored_at": time.time(), "run": None})
        try:
            os.unlink(merge_path(root))          # a new preparation starts from a clean click
        except OSError:
            pass
    if ideas:
        print("note: #%d has unsettled ideas (they do not block): %s" % (a.issue, " ".join(ideas)))
    print("merge message stored for #%d (branch head %s): the page's « Fusionner » appears once every entry is OK" % (a.issue, head[:8]))
    hint_not_listening(a.issue)
    return 0


def deliver_env():
    """Environment of the delivery: a push without an agent must fail fast, not wait for a prompt."""
    e = dict(os.environ)
    e["GIT_TERMINAL_PROMPT"] = "0"
    ssh = e.get("GIT_SSH_COMMAND") or "ssh"
    if "BatchMode" not in ssh:
        ssh += " -o BatchMode=yes"
    e["GIT_SSH_COMMAND"] = ssh
    return e


def deliver_launch_argv(root, main, script, python, setenv):
    """Pure: the command that starts the wrapper OUTSIDE the service's cgroup and priority. The service runs Nice=19 / idle
    and a plain child would inherit that and die with `systemctl --user restart stokesforge-suivi`; a transient unit
    starts at normal priority. No Nice and no CPU/IO class on purpose. KillMode=process: deliver.sh starts a detached
    refresh with `setsid -f`, which must outlive the unit's main process."""
    argv = ["systemd-run", "--user", "--collect", "--unit=stokesforge-deliver-%d" % root,
            "--working-directory=" + main, "-p", "KillMode=process"]
    argv += ["--setenv=%s=%s" % (k, v) for k, v in sorted(setenv.items())]
    return argv + ["--", python, "-I", script, "deliver-run", str(root)]


DELIVER_PASS_ENV = ("SF_SUIVI_DIR", "PATH", "SSH_AUTH_SOCK", "WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR",
                    "DBUS_SESSION_BUS_ADDRESS")


def launch_deliver(root):
    """Start the wrapper without blocking the single-threaded server; a start that fails is a failed run."""
    main, script = main_dir(), os.path.abspath(__file__)
    direct = os.environ.get("SF_SUIVI_DELIVER_LAUNCH") == "direct"
    if direct:
        argv = [sys.executable, "-I", script, "deliver-run", str(root)]
    else:
        argv = deliver_launch_argv(root, main, script, sys.executable,
                                   {k: os.environ[k] for k in DELIVER_PASS_ENV if os.environ.get(k)})

    def go():
        try:
            p = subprocess.Popen(argv, cwd=main, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                 text=True, start_new_session=direct)
            err = p.communicate()[1]
            if p.returncode != 0 and not direct:
                raise OSError((err or "").strip() or "exit %d" % p.returncode)
        except Exception as e:
            cur = effective_run(deliver_record(root))
            if cur is None or cur.get("pid") is None:
                deliver_patch(root, {"state": "failed", "reason": "could not start the run: %s" % e})
    threading.Thread(target=go, daemon=True).start()


def tidy_argv(n, main, script, setenv):
    """Pure: the detached command of the removal of a pause-trial folder (#563), like the merge: a transient unit."""
    return (["systemd-run", "--user", "--collect", "--unit=stokesforge-tidy-%d" % n, "--working-directory=" + main]
            + ["--setenv=%s=%s" % (k, v) for k, v in sorted(setenv.items())] + ["--", script, "--tidy-trial", str(n)])


_ANSWER_LOCK = threading.Lock()


def write_answer(tid, t):
    """Write an answered entry and say whether no entry of its issue is left todo, as one step (#651): two answers
    arriving together each see the entries as they stood right after their own write, so only the answer that
    closed the trial starts the tidy. A check made later (after a slow first `git`) saw the other answer too."""
    n = tid.split("-")[0]
    with _ANSWER_LOCK:
        write_json(test_path(tid), t)
        try:
            return n.isdigit() and not any(e.get("status", "todo") == "todo" for e in load_tests(int(n)))
        except Exception:
            return False


def tidy_trial_after_answer(tid):
    """The answer to `tid` left no entry todo (`write_answer`): when its issue is paused and its pause-trial folder
    exists, start `chantier.sh --tidy-trial` detached (the request thread never waits; the script re-checks
    everything and refuses when unsure)."""
    mode = os.environ.get("SF_SUIVI_TIDY_LAUNCH", "")
    n = tid.split("-")[0]
    try:
        if mode == "off" or not n.isdigit():
            return
        n = int(n)
        recs = load_all()
        main = main_dir()
        if not main or not is_paused(recs, n):
            return
        if not os.path.isdir(os.path.join(os.path.dirname(suivi_dir()), "feature%d" % n)):
            return
        script = os.environ.get("SF_SUIVI_TIDY_SCRIPT") or os.path.join(main, "scripts", "chantier.sh")   # test seam
        if mode == "direct":
            argv = [script, "--tidy-trial", str(n)]
        else:
            argv = tidy_argv(n, main, script, {k: os.environ[k] for k in DELIVER_PASS_ENV if os.environ.get(k)})
        proc = subprocess.Popen(argv, cwd=main, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, start_new_session=True)
        threading.Thread(target=proc.wait, daemon=True).start()
    except Exception:
        pass


def logged_run(argv, cwd, log):
    """Run argv appending to the log; (rc, the output of this run)."""
    with open(log, "a", encoding="utf-8") as f:
        f.flush()
        start = f.tell()
        f.write("$ %s   (cwd %s)\n" % (" ".join(argv), cwd))
        f.flush()
        try:
            rc = subprocess.run(argv, cwd=cwd, env=deliver_env(), stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.STDOUT).returncode
        except OSError as e:
            f.write("cannot start: %s\n" % e)
            rc = 127
    with open(log, encoding="utf-8", errors="replace") as f:
        f.seek(start)
        return rc, f.read()


def cmd_deliver_run(a):
    """The run itself (started by launch_deliver in a fresh process, reads everything from disk): deliver.sh from the
    main checkout, retest and retry on exit 3, the result written atomically to the record."""
    root, me = a.root, os.getpid()
    with Lock():
        rec = deliver_record(root)
        run = (rec or {}).get("run")
        if not isinstance(run, dict) or run.get("state") != "running" or run.get("pid") is not None:
            raise Fail("nothing to run for #%d" % root)
        run.update(pid=me, pid_start=pid_start(me))
        write_json(deliver_path(root), rec)
    try:
        return deliver_loop(root, rec)
    except BaseException as e:
        deliver_patch(root, {"state": "failed", "reason": "the run crashed: %s" % e})
        raise


def deliver_loop(root, rec):
    n, main = rec["issue"], main_dir()
    log = deliver_log_path(root)
    open(log, "w").close()
    recs = load_all()
    items, _, _ = scan_group(members_of(recs, root), root) if root in recs else ({}, 0, 0)
    if not any(it["kind"] == "merge" for it in items.values()):      # a retour (or anything voiding the click) came first
        with Lock():
            cur = deliver_record(root)
            if cur:
                cur["run"] = None
                write_json(deliver_path(root), cur)
        print("deliver-run: the merge request is no longer live; nothing run")
        return 1
    fake = os.environ.get("SF_SUIVI_DELIVER")
    deliver = shlex.split(fake) if fake else [os.path.join(main, "scripts", "deliver.sh")]
    for attempt in range(1, DELIVER_ATTEMPTS + 1):
        try:
            branch, head, wt = issue_branch(n)
        except Fail as e:
            return deliver_end(root, "failed", "branch lost: %s" % e)
        if head != rec["head"]:
            return deliver_end(root, "failed", "branch changed after the preparation: store the message again")
        args = (["--wait-tag", rec["wait_tag"]] if rec.get("wait_tag") else []) + [str(n), rec["msg"]]
        rc, out = logged_run(deliver + args, main, log)
        lines = [l[len("deliver: "):] for l in out.splitlines() if l.startswith("deliver: ")]
        if rc == 0:
            m = re.search(r"merged and pushed as ([0-9a-f]{7,40})", out)
            return deliver_end(root, "ok", "", rc=0, merge=m.group(1) if m else "")
        if rc != 3:
            return deliver_end(root, "failed", lines[-1] if lines else "deliver.sh exited %d" % rc, rc=rc)
        if attempt == DELIVER_ATTEMPTS:
            return deliver_end(root, "failed", "main moved again: %d attempts used" % attempt, rc=3)
        if not wt:
            return deliver_end(root, "failed", "main moved and the branch has no worktree to retest in", rc=3)
        deliver_patch(root, {"state": "retesting"})
        testall = os.environ.get("SF_SUIVI_TESTALL")
        trc, _ = logged_run(shlex.split(testall) if testall else [os.path.join(wt, "scripts", "test-all.sh")], wt, log)
        if trc != 0:
            return deliver_end(root, "failed", "tests are red after main moved (see the log)", rc=trc)
        try:
            rec = deliver_patch(root, {"state": "running"}, head=issue_branch(n)[1]) or rec
        except Fail as e:
            return deliver_end(root, "failed", "branch lost: %s" % e)
    return 1


def deliver_end(root, state, reason, **extra):
    deliver_patch(root, dict({"state": state, "reason": reason, "ended": time.time()}, **extra))
    return 0 if state == "ok" else 1


def scan_group(members, root=None):
    """(items, open_forms, open_todos) for the issues in `members`. items: key -> {id, fp, line}.
    With `root`, a live merge request of the group is an item too."""
    items, forms, todos = {}, [], []
    for m in members:
        for p in sorted(glob.glob(os.path.join(tests_dir(), "%s-*.json" % m)), key=natural):
            tid = os.path.basename(p)[:-5]
            t = read_json(p)
            if not safe_id(tid) or not isinstance(t, dict) or "try" not in t:
                continue
            status, comment = t.get("status", "todo"), str(t.get("comment") or "").strip()
            by_user = status == "retour" and settled_by(t) == "user"
            if status == "todo":
                todos.append(tid)
            try:
                mtime = os.stat(p).st_mtime
            except OSError:
                mtime = 0.0
            try:
                mns = os.stat(p).st_mtime_ns
            except OSError:
                mns = 0
            imgs = listed_images(t)
            idea = str(t.get("idea") or "").strip() if status == "ok" else ""
            items[tid] = {"id": tid, "kind": "test", "status": status, "comment": comment, "mtime": mtime, "mns": mns,
                          "idea": idea,
                          "images": imgs, "settled": bool(t.get("settled")),
                          # no images: BASE_FP stays valid. A settle by the user is an answer (#496); an agent's is silent.
                          "fp": "%s|%s" % (status, comment) + ("|" + ",".join(imgs) if imgs else "") + ("|settled-by-user" if by_user else "")
                          + ("|idea:" + idea if idea else ""),
                          "line": "\n".join(["%s %s%s%s" % (tid, "ok + idea" if idea else status,
                                                           ": " + (idea if idea else comment) if (idea or comment) else "",
                                                           " (settled by the user on the page)" if by_user else "")]
                                            + image_lines(test_images_dir(tid), imgs))}
        for p in glob.glob(os.path.join(suivi_dir(), "qcm", "%s-*" % m, "meta.json")):
            qid = os.path.basename(os.path.dirname(p))
            meta = read_json(p)
            if not safe_id(qid) or not isinstance(meta, dict) or not re.fullmatch(r"%d-\d+" % m, qid):
                continue
            if not meta.get("finished"):
                forms.append(qid)
                continue
            ans = load_answers(qid)
            digest = hashlib.sha1(json.dumps(ans, sort_keys=True).encode("utf-8")).hexdigest()[:16]
            pr = qcm_progress(qid, meta)
            items["qcm:" + qid] = {"id": "qcm:" + qid, "kind": "form", "status": "", "comment": "", "mtime": 0.0,
                                   "fp": "finished|" + digest,
                                   "line": "form %s finished, %d/%d answered, read with: suivi.py qcm answers %s"
                                           % (qid, pr["answered"], pr["total"], qid)}
    items.update(withdrawn_items(members, root))
    req = merge_request(root, items) if root is not None else None
    if req:
        items["merge:%d" % root] = {"id": "merge:%d" % root, "kind": "merge", "status": "", "comment": "", "mtime": 0.0,
                                    "fp": "requested|%s" % req.get("at", ""),
                                    "line": "#%d merge requested on the page by the user: the page now runs the merge itself, "
                                            "do NOT run deliver.sh; wait for « delivered as »" % root}
    drec = deliver_record(root) if root is not None else None
    run = effective_run(drec)
    if run and run["state"] in ("ok", "failed", "interrupted"):
        if run["state"] == "ok":
            line = "#%d delivered as %s: clean up (scripts/chantier.sh --release %d) and report" % (root, run.get("merge") or "?", root)
        else:
            line = "#%d delivery failed: %s (log %s); fix it, then store the message again (suivi.py merge-message)" % (
                root, run.get("reason") or "unknown", deliver_log_path(root))
        items["deliver:%d" % root] = {"id": "deliver:%d" % root, "kind": "deliver", "status": "", "comment": "", "mtime": 0.0,
                                      "fp": "%s|%s|%s|%s" % (run["state"], run.get("merge", ""), run.get("reason", ""), drec.get("stored_at", "")), "line": line}
    return items, forms, todos


def withdrawn_items(members, root):
    """Forms the user withdrew on the page (#479) since the owner of `root` claimed it: one event each,
    so the waiting agent learns that a form it expects will never be answered."""
    r = read_json(os.path.join(suivi_dir(), "issues", "%d.json" % root)) if root is not None else None
    since = float(((r or {}).get("owner") or {}).get("at") or 0)
    out = {}
    for m in members:
        for p in glob.glob(os.path.join(removed_qcm_dir(), "%s-*" % m, "meta.json")):
            qid = os.path.basename(os.path.dirname(p))
            meta = read_json(p)
            if not safe_id(qid) or not isinstance(meta, dict) or not re.fullmatch(r"%d-\d+" % m, qid):
                continue
            ts = meta.get("withdrawn_ts")
            if meta.get("withdrawn_by") != "page" or not isinstance(ts, (int, float)) or ts < since:
                continue
            n = len(load_answers(qid, archived=True))
            out["withdrawn:" + qid] = {
                "id": "withdrawn:" + qid, "kind": "withdrawn", "status": "", "comment": "", "mtime": 0.0, "fp": "withdrawn|%s" % ts,
                "line": "form %s withdrawn on the page by the user, %s" % (
                    qid, "%d answer%s recorded, read with: suivi.py qcm answers %s" % (n, "" if n == 1 else "s", qid)
                    if n else "no answer recorded: do not wait for it")}
    return out


def unseen_events(items, seen):
    out = []
    for key in sorted(items, key=natural):
        it = items[key]
        if seen.get(key, BASE_FP if it["kind"] == "test" else None) != it["fp"]:
            out.append(it)
    return out


def owner_session(b):
    return str(((b or {}).get("owner") or {}).get("session", ""))


def wait_context(n, sid=None):
    """(session id, root, records, base record). Fails when there is no record or the session is not the owner."""
    sid = os.environ.get("CLAUDE_CODE_SESSION_ID") or "" if sid is None else sid
    recs = load_all()
    r = recs.get(n)
    if r is None:
        raise Fail("no record for #%d (run scripts/chantier.sh %d first)" % (n, n))
    root = group_of(r)
    b = recs.get(root) or r
    if not sid or owner_session(b) != sid:
        raise Fail("this session does not own #%d: scripts/chantier.sh %d claims it" % (n, root))
    return sid, root, recs, b


def live_wait(root):
    """The live registration of a wait on `root`, or None (stale = pid_start mismatch)."""
    reg = read_json(os.path.join(waits_dir(), "%d.json" % root))
    if not isinstance(reg, dict):
        return None
    st = pid_start(reg.get("pid", -1))
    return reg if st is not None and st == reg.get("pid_start") else None


def listening(recs, root):
    sid = owner_session(recs.get(root))
    reg = live_wait(root)
    return bool(sid and reg and reg.get("session") == sid)


def merge_run_view(root):
    """What the page needs of the stored merge (#531), no timestamp (ETag): whether the agent prepared it, and its run."""
    rec = deliver_record(root)
    run = effective_run(rec)
    return {"merge_prepared": rec is not None,
            "merge_run": {"state": run["state"], "reason": run.get("reason", ""), "merge": run.get("merge", "")} if run else None}


def wait_view(recs, root):
    """Computed `listening` and `unread` of a group: steady values, no timestamp (ETag)."""
    items, _, _ = scan_group(members_of(recs, root), root)
    sid = owner_session(recs.get(root))
    return {"listening": listening(recs, root), "unread": len([e for e in unseen_events(items, load_heard(root, sid)) if e["kind"] != "withdrawn"]),
            "merge_ready": merge_ready(items), "merge_requested": any(it["kind"] == "merge" for it in items.values()),
            "paused": group_paused(recs, root), **merge_run_view(root)}


def exit_reason(b, sid):
    """The word and sentence of an exit decided from the record alone, or None."""
    end = "nothing to do, end the turn without a message."
    if b is None:
        return "paused: the record is gone; " + end
    if b.get("done_at"):
        return "done: the issue is done; " + end
    if not b.get("owner"):
        return "paused: the issue is paused; " + end
    if owner_session(b) != sid:
        return "taken: another session owns the issue; " + end
    if not owner_alive(b):
        return "session gone: the owner session has ended; " + end
    return None


def open_summary(n, forms, todos, hook=False, ready=False):
    parts = []
    if ready:
        parts.append("merge ready, waiting for the user's go-ahead")
    if forms:
        parts.append("%d open form%s" % (len(forms), "" if len(forms) == 1 else "s"))
    if todos:
        parts.append("%d trial entr%s to tick" % (len(todos), "y" if len(todos) == 1 else "ies"))
    if not parts:
        return "Nothing else is open."
    if hook:
        return ("Still open: %s. The wait resumes by itself at your next suivi.py call on #%d." % (", ".join(parts), n))
    return "Still open: %s. Re-arm: python3 scripts/suivi.py wait %d" % (", ".join(parts), n)


def record_events(root, sid, events):
    seen = load_heard(root, sid)
    for e in events:
        seen[e["id"]] = e["fp"]
    save_heard(root, sid, seen)


def report_events(n, root, sid, events, forms, todos):
    record_events(root, sid, events)
    for e in events:
        print(e["line"])
    print(open_summary(n, forms, todos), flush=True)


def log_wait(text):
    try:
        os.makedirs(waits_dir(), exist_ok=True)
        with open(os.path.join(waits_dir(), "log"), "a", encoding="utf-8") as f:
            f.write("%s %s\n" % (datetime.datetime.now().isoformat(timespec="seconds"), text))
    except Exception:
        pass


def cmd_wait(a):
    os.environ["SF_SUIVI_DIR"] = suivi_dir()      # frozen: no git fork per tick, survives a removed cwd
    kind, text = wait_session(a.issue, os.environ.get("CLAUDE_CODE_SESSION_ID") or "", a.timeout, False)
    print(text, flush=True)
    return 0


def wait_session(n, sid, timeout, hook):
    """Register, wait, unregister. Returns (kind, text): kind `event` (text = the lines to report,
    already recorded) or `end` (an exit line), or `already`. Fails when the session is not the owner."""
    sid, root, recs, _ = wait_context(n, sid)
    me = os.getpid()
    mine = os.path.join(waits_dir(), "%d.json" % root)
    with Lock():
        reg = live_wait(root)
        if reg is not None and reg.get("pid") != me:
            if reg.get("session") == sid:
                return "already", ("already listening: a wait on #%d is running (pid %s); nothing to do."
                                   % (root, reg.get("pid")))
            raise Fail("another session already waits on #%d" % root)
        write_json(mine, {"pid": me, "pid_start": pid_start(me), "session": sid, "started": time.time()})

    def on_signal(signum, frame):
        log_wait("%s pid=%d #%d session=%s" % (signal.Signals(signum).name, me, root, sid))
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, on_signal)
    signal.signal(signal.SIGHUP, on_signal)
    try:
        return wait_loop(n, sid, root, timeout, hook)
    finally:
        reg = read_json(mine)
        if isinstance(reg, dict) and reg.get("pid") == me:
            try:
                os.unlink(mine)
            except OSError:
                pass


def wait_loop(n, sid, root, timeout, hook):
    started = time.time()
    poll, settle = wait_poll(), wait_settle()
    timeout = WAIT_TIMEOUT if timeout is None else timeout
    while True:
        recs = load_all()
        b = recs.get(root) or recs.get(n)
        line = exit_reason(b, sid)
        if line:
            return "end", line
        items, forms, todos = scan_group(members_of(recs, root), root)
        events = unseen_events(items, load_heard(root, sid))
        ready = merge_ready(items)
        now = time.time()
        last_change = max([it["mtime"] for it in items.values() if it["kind"] == "test"], default=0.0)
        if should_wake(events, len(todos), last_change, now, settle):
            record_events(root, sid, events)          # just before reporting, never earlier
            return "event", "\n".join([e["line"] for e in events] + [open_summary(n, forms, todos, hook, ready)])
        if not events and not forms and not todos and not ready:
            return "end", ("nothing open: no open form, no trial entry to tick, nothing unread; "
                           "nothing to do, end the turn without a message.")
        if now - started >= timeout:
            return "end", ("timeout: nothing happened for %d h. Re-arm: python3 scripts/suivi.py wait %d"
                           % (max(1, int(timeout // 3600)), n))
        time.sleep(min(poll, max(0.01, started + timeout - now)))


HOOK_CMD_RE = re.compile(r"suivi\.py\s+(?:(?:qcm\s+(?:pose|answers|withdraw)|test\s+(?:add|remove|merged)|set|news|merge-message)\s+(\d+)"
                         r"|test\s+list\s+--issue\s+(\d+))")


def hook_issue(command):
    """The issue number of a `suivi.py` call in a shell command, or None."""
    m = HOOK_CMD_RE.search(command or "")
    return int(m.group(1) or m.group(2)) if m else None


def cmd_hook_wait(a):
    """PostToolUse (Bash, asyncRewake) hook: arm the wait after a `suivi.py` call on an issue this
    session owns. Exit 2 only for an event, the text on STDERR (that wakes the model); every other
    outcome is exit 0 and silent, so no turn is wasted. Never exits 2 by accident."""
    try:
        data = json.loads(sys.stdin.read())
        sid = str(data["session_id"])
        n = hook_issue(data["tool_input"]["command"])
        d = fast_state_dir()
        if n is None or not sid or not d or not os.path.isdir(os.path.join(d, "issues")):
            return 0
        os.environ["SF_SUIVI_DIR"] = d
        sid, root, recs, _ = wait_context(n, sid)
        items, forms, todos = scan_group(members_of(recs, root), root)
        if not (forms or todos or merge_ready(items) or unseen_events(items, load_heard(root, sid))) \
                or live_wait(root) is not None:
            return 0
        kind, text = wait_session(n, sid, None, True)
        if kind == "event":
            sys.stderr.write(text + "\n")
            sys.stderr.flush()
            return 2
    except BaseException:
        pass
    return 0


def cmd_news(a):
    sid, root, recs, _ = wait_context(a.issue)
    items, forms, todos = scan_group(members_of(recs, root), root)
    events = unseen_events(items, load_heard(root, sid))
    if not events:
        print("no news. " + open_summary(a.issue, forms, todos))
        return 0
    report_events(a.issue, root, sid, events, forms, todos)
    return 0


def hint_not_listening(n):
    recs = load_all()
    r = recs.get(n)
    root = group_of(r) if r else n
    if not listening(recs, root):
        sys.stderr.write("suivi: nobody is listening for #%d yet: the PostToolUse hook arms the wait after "
                         "this command (no hook in this session: run python3 scripts/suivi.py wait %d "
                         "in the background)\n" % (n, n))


def fast_state_dir():
    """The state folder without a git call, from $CLAUDE_PROJECT_DIR (main checkout or a worktree
    beside it); None when it cannot be told."""
    if os.environ.get("SF_SUIVI_DIR"):
        return os.environ["SF_SUIVI_DIR"]
    proj = os.environ.get("CLAUDE_PROJECT_DIR")
    if not proj:
        return None
    proj = os.path.abspath(proj)
    if re.fullmatch(r"feature\d+[a-z]*", os.path.basename(proj)) and os.path.basename(os.path.dirname(proj)) == "_stokesforge":
        return os.path.join(os.path.dirname(proj), ".suivi")
    return os.path.join(os.path.dirname(proj), "_stokesforge", ".suivi")


def refresh_owner(sid):
    """A resumed session (same session_id, new Claude Code process, #624) keeps its issues: rewrite only
    `owner` of every open, unpaused record this session owns. Not `claim_into`: that drops `line` and
    resets `since`. A colour taken meanwhile by another group is swapped for a free one; with none
    free the record stays untouched (paused). Waits at most 2 s for the lock, spends no git call."""
    pid = os.environ.get("CLAUDE_PID", "")
    pid = int(pid) if pid.isdigit() else find_claude_pid()
    start = pid_start(pid) if pid else None
    if not pid or start is None:
        return
    with Lock(wait=2):
        recs = load_all()
        for n in sorted(recs):
            r = recs[n]
            if owner_session(r) != sid or r.get("done_at") or r.get("paused"):
                continue
            colour = r.get("colour")
            if colour and any(x["colour"] == colour and group_of(x) != group_of(r) and held_by(x)
                              for x in recs.values()):
                colour = pick_colour(recs, r)
                if colour is None:
                    print("#%d: all colours are taken, the issue stays paused: scripts/chantier.sh %d once one is free" % (n, n))
                    continue
            r["owner"] = {"session": sid, "pid": pid, "pid_start": start, "at": time.time()}
            if colour:
                r["colour"] = colour
            save(r)


def cmd_hook_news(a):
    """SessionStart / UserPromptSubmit hook: reads {session_id, ...} on stdin. Never fails (exit 2
    would block the user's message), spends no git call. Takes the colour lock for at most 2 s, and
    only on SessionStart, to re-take the issues of a resumed session (`refresh_owner`)."""
    try:
        data = json.loads(sys.stdin.read())
        sid = str(data["session_id"])
        d = fast_state_dir()
        if not sid or not d or not os.path.isdir(os.path.join(d, "issues")):
            return 0
        os.environ["SF_SUIVI_DIR"] = d
        if data.get("hook_event_name") == "SessionStart" and safe_id(sid):
            try:
                refresh_owner(sid)
            except Exception:
                pass
        recs = load_all()
        roots = {}
        for r in recs.values():
            if not r.get("done_at"):
                roots.setdefault(group_of(r), recs.get(group_of(r)) or r)
        mine = sorted(g for g, b in roots.items() if owner_session(b) == sid)
        if mine:
            for g in mine:
                items, forms, todos = scan_group(members_of(recs, g), g)
                events = unseen_events(items, load_heard(g, sid))
                if events:
                    report_events(g, g, sid, events, forms, todos)
                if (forms or todos or merge_ready(items)) and live_wait(g) is None:
                    print("no wait running for #%d: any suivi.py call on the issue re-arms it, for example "
                          "suivi.py news %d" % (g, g))
        else:
            late = []
            for g, b in sorted(roots.items()):
                if b.get("owner") and owner_alive(b):
                    continue
                items, _, _ = scan_group(members_of(recs, g), g)
                if [e for e in unseen_events(items, load_heard(g, owner_session(b))) if e["kind"] != "withdrawn"]:
                    late.append("#%d" % g)
            if late:
                print("Answers wait for %s (no live session owns them): lance <n> reads them." % ", ".join(late))
    except Exception:
        pass
    return 0


# ------------------------------------------------------------ trial entries
ID_RE = re.compile(r"[A-Za-z0-9_.-]+")
TEST_FIELDS = {"title": str, "intro": str, "where": list, "steps": list, "expect": str, "try": str, "commit": str,
               "date": str, "colour": str, "name": str, "kind": str, "goal": str, "around": str, "idea": str}
TEST_KINDS = ("measure",)    # `kind`: an action only the user's hands can do, before any code (#483)
TEST_STATUSES = ("todo", "ok", "retour")
MAX_UNMERGED = 5      # E2: trial entries with `try` per issue, unless `test add --force`
MAX_CARDS = 8         # #520: cards per decision form (a list card counts as one), unless `qcm pose --force`
QCM_LOG_MAX = 1024 * 1024


def safe_id(s):
    """An id that is one plain file name: no slash, no leading dot."""
    return bool(s) and ID_RE.fullmatch(s) is not None and not s.startswith(".")


def tests_dir():
    return os.path.join(suivi_dir(), "tests")


def test_path(tid):
    return os.path.join(tests_dir(), tid + ".json")


# ------------------------------------------------------------ images (#456)
# Screenshots attached to a trial entry (tests/<id>.images/) or a QCM card (qcm/<id>/images/<code>/).
# The server names the file (content hash + extension from the magic bytes), never the client; an
# entry or an answer lists names only, never paths. The `*.json` globs do not see these folders.
MAX_IMAGE = 10 * 1024 * 1024       # bytes per image
MAX_IMAGES = 100                   # sanity bound against abuse only; the pages warn past 5 but never refuse
# Global cap on every stored screenshot (trial entries, QCM cards, removed-tests/ archives): above it the
# oldest files (by mtime) are deleted after an upload, files only, never an entry's JSON. The env variable
# is for the tests (a small cap); nobody sets it for real.
MAX_IMAGES_TOTAL = int(os.environ.get("SF_SUIVI_MAX_IMAGES_TOTAL") or 512 * 1024 * 1024)
REMOVED_BY_CAP = "image removed by the size limit: "
IMAGE_TYPES = {"png": "image/png", "jpg": "image/jpeg", "gif": "image/gif", "webp": "image/webp"}
IMAGE_NAME_RE = re.compile(r"[0-9a-f]{24}\.(png|jpg|gif|webp)")


def sniff_image(data):
    """The extension of a PNG, JPEG, GIF or WebP by its magic bytes, else None (SVG and the rest are refused)."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    if data.startswith(b"\xff\xd8\xff"):
        return "jpg"
    if data.startswith((b"GIF87a", b"GIF89a")):
        return "gif"
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "webp"
    return None


def store_image(folder, data, ext):
    """Write the bytes under their hash name (atomic; the same bytes twice are one file); return the name."""
    name = "%s.%s" % (hashlib.sha1(data).hexdigest()[:24], ext)
    path = os.path.join(folder, name)
    if os.path.isfile(path):
        os.utime(path)                     # the same bytes again count as new for the size cap
    else:
        os.makedirs(folder, exist_ok=True)
        tmp = os.path.join(folder, ".%s.tmp.%d" % (name, os.getpid()))
        with open(tmp, "wb") as f:
            f.write(data)
        os.replace(tmp, path)
    return name


def test_images_dir(tid):
    return os.path.join(tests_dir(), tid + ".images")


def qcm_images_dir(qid, code, archived=False):
    return os.path.join(removed_qcm_dir() if archived else os.path.join(suivi_dir(), "qcm"), qid, "images", code)


def stored_images():
    """[(mtime, size, path)] of every stored screenshot: trial folders, QCM folders, the removed-tests/ and removed-qcm/ archives."""
    pats = [os.path.join(tests_dir(), "*.images", "*"), os.path.join(suivi_dir(), "qcm", "*", "images", "*", "*"),
            os.path.join(removed_dir(), "*.images", "*"), os.path.join(removed_qcm_dir(), "*", "images", "*", "*")]
    out = []
    for pat in pats:
        for p in glob.glob(pat):
            if not IMAGE_NAME_RE.fullmatch(os.path.basename(p)):
                continue
            try:
                st = os.stat(p)
            except OSError:
                continue
            out.append((st.st_mtime_ns, st.st_size, p))
    return out


def enforce_image_cap(keep):
    """While the stored screenshots exceed MAX_IMAGES_TOTAL, delete the oldest by mtime, except `keep`
    (the file just uploaded). Files only: no entry is rewritten, so the state's ETag and the wake do not move."""
    files = stored_images()
    total = sum(f[1] for f in files)
    keep = os.path.abspath(keep)
    for _, size, p in sorted(files):
        if total <= MAX_IMAGES_TOTAL:
            break
        if os.path.abspath(p) == keep:
            continue
        try:
            os.unlink(p)
        except OSError:
            continue
        total -= size
        try:
            os.rmdir(os.path.dirname(p))      # only when the folder is now empty
        except OSError:
            pass


def check_image_names(value, folder, recorded=()):
    """(names, None) for a list of at most MAX_IMAGES (a large sanity bound, not a user limit) names of files in `folder` (duplicates dropped), else (None, sentence).
    A name already in the stored record whose file the size cap removed is dropped silently."""
    if not isinstance(value, list) or not all(isinstance(v, str) for v in value):
        return None, "images must be a list of names"
    names = list(dict.fromkeys(value))
    if len(names) > MAX_IMAGES:
        return None, "at most %d images" % MAX_IMAGES
    for n in list(names):
        if not IMAGE_NAME_RE.fullmatch(n):
            return None, "unknown image %r" % n
        if not os.path.isfile(os.path.join(folder, n)):
            if n in recorded:
                names.remove(n)
                continue
            return None, "unknown image %r" % n
    return names, None


def prune_images(folder, keep):
    """Delete the stored images that are not listed (and the folder once empty)."""
    try:
        for n in os.listdir(folder):
            if n not in keep:
                os.unlink(os.path.join(folder, n))
        os.rmdir(folder)
    except OSError:
        pass


def listed_images(rec):
    """The valid image names an entry or answer lists (junk ignored)."""
    v = rec.get("images") if isinstance(rec, dict) else None
    return [n for n in v if isinstance(n, str) and IMAGE_NAME_RE.fullmatch(n)] if isinstance(v, list) else []


def image_lines(folder, names):
    """CLI lines `  image: <absolute path>` for the listed images; one whose file is gone (the size cap
    deleted it) says so instead of naming a path that does not open."""
    return [("  image: " + os.path.abspath(os.path.join(folder, n))) if os.path.isfile(os.path.join(folder, n))
            else "  " + REMOVED_BY_CAP + n for n in names]


def load_tests(issue=None):
    out = []
    for p in sorted(glob.glob(os.path.join(tests_dir(), "*.json"))):
        tid = os.path.basename(p)[:-5]
        t = read_json(p)
        if not safe_id(tid) or not isinstance(t, dict):
            continue
        if issue is not None and not tid.startswith("%s-" % issue):
            continue
        out.append(dict(t, id=tid))
    return out


def natural(tid):
    return [int(x) if x.isdigit() else x for x in re.split(r"(\d+)", tid)]


def check_entry(e):
    if not isinstance(e, dict):
        raise Fail("a trial entry must be a JSON object")
    for k, v in e.items():
        if k not in TEST_FIELDS:
            raise Fail("unknown field %r (allowed: %s)" % (k, ", ".join(sorted(TEST_FIELDS))))
        if not isinstance(v, TEST_FIELDS[k]):
            raise Fail("field %r must be a %s" % (k, TEST_FIELDS[k].__name__))
        if isinstance(v, list) and not all(isinstance(x, str) for x in v):
            raise Fail("field %r must be a list of strings" % k)
        if k == "kind" and v not in TEST_KINDS:
            raise Fail("field 'kind' must be one of: %s (got %r)" % (", ".join(TEST_KINDS), v))
    if "try" in e and e.get("kind") != "measure" and not str(e.get("goal") or "").strip():
        raise Fail("field 'goal' is required on an entry with `try`: one line, what this series tests (#518)")


TRY_AGENT_RE = re.compile(r"scripts/try\.sh(?:\s+(.*))?", re.S)


def try_script(issue):
    """The try.sh that knows the issue's branch: the one of its integration line's worktree, else the main
    checkout's (#622). A line's try.sh can be ahead of main's (an option only the line has)."""
    line = line_of(load_all(), issue)
    base = main_dir()
    if line != "main":
        base = os.path.join(os.path.dirname(main_dir()), "_stokesforge", "line-" + line)
    return os.path.join(base, "scripts", "try.sh")


def build_try(issue, args):
    """`cd <main checkout> && <try.sh of the issue's line> <args>`: runs from any folder, with the right script."""
    return "cd %s && %s%s" % (shlex.quote(main_dir()), shlex.quote(try_script(issue)),
                              "".join(" " + shlex.quote(x) for x in args))


def normalize_try(issue, e):
    """#622: the `try` command of an entry is built here, never typed by the agent. The agent writes
    `scripts/try.sh <args>`; the stored command is `cd <main> && <the line's try.sh> <args>`, and it is
    proved first: the script exists and `--dry-run` accepts the arguments (options known to THAT script,
    the issue's worktree found, the project file present). A refusal gives try.sh's own reason."""
    cmd = str(e.get("try") or "").strip()
    if "try" not in e or e.get("kind") == "measure":
        return
    m = TRY_AGENT_RE.fullmatch(cmd)
    if m:
        argv = shlex.split(m.group(1) or "")
    else:
        argv = None
        try:
            parts = shlex.split(cmd)
        except ValueError:
            parts = []
        if len(parts) >= 4 and parts[0] == "cd" and parts[2] == "&&" and parts[1] == main_dir() \
                and parts[3] == try_script(issue):
            argv = parts[4:]
    if argv is None:
        raise Fail("field 'try' must be `scripts/try.sh <args>` (the script builds the full command, #622); got %r" % cmd)
    script = try_script(issue)
    if not os.path.isfile(script):
        raise Fail("the try command of #%d needs %s, which does not exist (the line's worktree, scripts/line.sh)"
                   % (issue, script))
    r = subprocess.run([script, "--dry-run", *argv], capture_output=True, text=True, cwd=main_dir())
    if r.returncode != 0:
        raise Fail("this try command does not run (%s --dry-run %s): %s"
                   % (script, " ".join(argv), (r.stderr.strip() or r.stdout.strip() or "exit %d" % r.returncode)))
    e["try"] = build_try(issue, argv)


def check_batch(entries):
    """#518: a batch of routes ends with « Essaie autour » on at least one entry (the series' last route)."""
    routes = [e for e in entries if "try" in e and e.get("kind") != "measure"]
    if routes and not any(str(e.get("around") or "").strip() for e in routes):
        raise Fail("no entry of the batch has `around`: put « Essaie autour : … » (what to try beside the route) "
                   "on the last entry (#518)")


def removed_dir():
    return os.path.join(suivi_dir(), "removed-tests")


def used_numbers(issue):
    """Numbers already taken for the issue: live entries and the archive of removed ones."""
    out = []
    for t in load_tests(issue):
        out.append(t["id"])
    for p in glob.glob(os.path.join(removed_dir(), "%d-*.json" % issue)):
        out.append(os.path.basename(p)[:-5])
    return [int(m.group(1)) for tid in out for m in [re.fullmatch(r"%d-(\d+)" % issue, tid)] if m]


def cmd_test_add(a):
    try:
        with open(a.file, encoding="utf-8") as f:
            data = json.load(f)
    except (OSError, ValueError) as e:
        raise Fail("cannot read %s: %s" % (a.file, e))
    entries = data if isinstance(data, list) else [data]
    for e in entries:
        check_entry(e)
        normalize_try(a.issue, e)
    check_batch(entries)
    rec = load_all().get(a.issue) or {}
    ids = []
    with Lock():
        unmerged = sum(1 for t in load_tests(a.issue) if "try" in t)
        incoming = sum(1 for e in entries if "try" in e)
        if unmerged + incoming > MAX_UNMERGED:
            if not a.force:
                raise Fail("#%d would have %d entries to try (%d already + %d new); the limit is %d: group them "
                           "into fewer guided walk-throughs, or pass --force and justify it in the report"
                           % (a.issue, unmerged + incoming, unmerged, incoming, MAX_UNMERGED))
            sys.stderr.write("suivi: --force: %d entries to try on #%d (limit %d); the report must justify it\n"
                             % (unmerged + incoming, a.issue, MAX_UNMERGED))
        k = max(used_numbers(a.issue), default=0)
        for e in entries:
            k += 1
            t = dict(e)
            t.setdefault("colour", rec.get("colour") or rec.get("last_colour") or "")
            t.setdefault("name", rec.get("name", ""))
            t.setdefault("date", today().isoformat())
            t.update(n=a.issue, status="todo")
            write_json(test_path("%d-%d" % (a.issue, k)), t)
            ids.append("%d-%d" % (a.issue, k))
    print(" ".join(ids))
    hint_not_listening(a.issue)
    return 0


HEX_RE = re.compile(r"[0-9a-fA-F]{4,40}")


def same_commit(stored, ref):
    """Hex values compare by prefix (either way), case-insensitive; anything else, exactly."""
    stored = str(stored)
    if HEX_RE.fullmatch(stored) and HEX_RE.fullmatch(ref):
        a, b = stored.lower(), ref.lower()
        return a.startswith(b) or b.startswith(a)
    return stored == ref


def check_merge_commit(issue, commit):
    """L2: the full hash of `commit`, or Fail. Real commit, on main (on the issue's integration line
    when its record declares one, #480), containing every feature/<issue>-* branch still there,
    message citing #<issue>."""
    rc, out = git_rc("rev-parse", "--verify", "--quiet", commit + "^{commit}")
    if rc != 0:
        raise Fail("no such commit in this repository: %s" % commit)
    full = out.strip()
    line = line_of(load_all(), issue)
    if line != "main" and git_rc("rev-parse", "--verify", "--quiet", "refs/heads/" + line)[0] != 0:
        raise Fail("the line %s of #%d has no local branch" % (line, issue))
    if git_rc("merge-base", "--is-ancestor", full, line)[0] != 0:
        raise Fail("commit %s is not on %s" % (commit, line))
    rc, out = git_rc("for-each-ref", "--format=%(refname:short)", "refs/heads/feature/%d-*" % issue)
    for br in out.split():
        if git_rc("merge-base", "--is-ancestor", br, full)[0] != 0:
            raise Fail("commit %s does not contain the branch %s" % (commit, br))
    rc, msg = git_rc("log", "-1", "--format=%B", full)
    if not re.search(r"#%d(?!\d)" % issue, msg):
        raise Fail("the message of commit %s does not cite #%d" % (commit, issue))
    return full


def cmd_test_merged(a):
    if not HEX_RE.fullmatch(a.commit):
        raise Fail("not a commit hash: %r" % a.commit)
    full = check_merge_commit(a.issue, a.commit)
    with Lock():
        recs = load_all()
        for g in {a.issue, group_of(recs[a.issue]) if a.issue in recs else a.issue}:
            try:
                os.unlink(merge_path(g))
            except OSError:
                pass
        ts = load_tests(a.issue)
        if a.replace is not None:
            hit = [t for t in ts if "commit" in t and same_commit(t["commit"], a.replace)]
            if not hit:
                raise Fail("no entry of #%d carries the commit %r" % (a.issue, a.replace))
            for t in hit:
                tid = t.pop("id")
                t["commit"] = full
                write_json(test_path(tid), t)
            print("%d entr%s replaced" % (len(hit), "y" if len(hit) == 1 else "ies"))
            return 0
        tries = [t for t in ts if "try" in t]
        if tries:
            for t in tries:
                tid = t.pop("id")
                t.pop("try")
                t["commit"] = full
                write_json(test_path(tid), t)
            print("%d entr%s merged" % (len(tries), "y" if len(tries) == 1 else "ies"))
            return 0
        others = [str(t["commit"]) for t in ts if t.get("commit") and not same_commit(t["commit"], full)]
        if others:
            raise Fail("the entries of #%d already carry the commit %s, not %s; to correct it: "
                       "suivi.py test merged %d %s --replace %s" % (a.issue, others[0], full, a.issue, a.commit, others[0]))
        if any(t.get("commit") for t in ts):
            print("already recorded")
        else:
            print("no entries")
    return 0


def is_answered(t):
    return t.get("status", "todo") != "todo" or bool(str(t.get("comment") or "").strip()) or bool(listed_images(t))


def cmd_test_remove(a):
    require_issue_owner(a.issue, "remove its trial entries")
    with Lock():
        picked = []
        for tid in a.ids:
            if not re.fullmatch(r"%d-\d+" % a.issue, tid):
                raise Fail("%r is not an entry of #%d" % (tid, a.issue))
            t = read_json(test_path(tid))
            if not isinstance(t, dict):
                raise Fail("no entry %s" % tid)
            if "try" not in t:
                raise Fail("%s is merged (no `try`): a merged entry is never removed" % tid)
            picked.append((tid, t))
        answered = [(tid, t) for tid, t in picked if is_answered(t)]
        if answered and not a.answered:
            raise Fail("answered entries need --answered: " + "; ".join(
                "%s [%s] %r" % (tid, t.get("status", "todo"), t.get("comment", "")) for tid, t in answered))
        stamp = datetime.datetime.now().isoformat(timespec="seconds")
        archived = []
        for tid, t in picked:
            write_json(os.path.join(removed_dir(), tid + ".json"), dict(t, removed_at=stamp))
            os.unlink(test_path(tid))
            if os.path.isdir(test_images_dir(tid)):
                dest = os.path.join(removed_dir(), tid + ".images")
                shutil.move(test_images_dir(tid), dest)
                archived.append(dest)
    for tid, t in answered:
        print("answered %s [%s] %s" % (tid, t.get("status", "todo"), t.get("comment", "")))
    for dest in archived:
        print("images archived: " + os.path.abspath(dest))
    print("%d entr%s removed" % (len(picked), "y" if len(picked) == 1 else "ies"))
    return 0


def settle_owner_check(n):
    """#496: settling needs no claim, but a live session other than the caller must not be overruled."""
    recs = load_all()
    me = current_owner()
    for r in (recs.get(n), recs.get((recs.get(n) or {}).get("parent"))):
        if r and owner_alive(r) and (me is None or str((r.get("owner") or {}).get("session", "")) != me["session"]):
            raise Fail("#%d is owned by another live session: only it may settle its entries" % r["issue"])


def cmd_test_settle(a):
    m = re.fullmatch(r"(\d+)-\d+", a.id)
    if not m:
        raise Fail("%r is not an entry id (<issue>-<k>)" % a.id)
    settle_owner_check(int(m.group(1)))
    full = None
    if a.commit:
        rc, out = git_rc("rev-parse", "--verify", "--quiet", a.commit + "^{commit}")
        if rc != 0:
            raise Fail("no such commit in this repository: %s" % a.commit)
        full = out.strip()
    with Lock():
        t = read_json(test_path(a.id))
        if not isinstance(t, dict):
            raise Fail("no entry %s" % a.id)
        idea_ok = t.get("status") == "ok" and str(t.get("idea") or "").strip()
        if t.get("status", "todo") != "retour" and not idea_ok:
            raise Fail("%s is %s: only a retour or an OK with an idea can be settled" % (a.id, t.get("status", "todo")))
        if t.get("settled"):
            raise Fail("%s is already settled" % a.id)
        s = {"at": datetime.datetime.now().isoformat(timespec="seconds"), "by": "agent"}
        if full:
            s["commit"] = full
        if a.note is not None:
            s["note"] = a.note
        t["settled"] = s
        write_json(test_path(a.id), t)
    print("settled %s%s" % (a.id, " (%s)" % full[:8] if full else ""))
    return 0


def unsettled_retours(n):
    return [t["id"] for t in sorted(load_tests(n), key=lambda t: natural(t["id"]))
            if t.get("status") == "retour" and not t.get("settled")]


def unsettled_ideas(n):
    """#518: the `OK + idea` entries of issue n the agent has not settled (they never block a merge)."""
    return [t["id"] for t in sorted(load_tests(n), key=lambda t: natural(t["id"]))
            if t.get("status") == "ok" and str(t.get("idea") or "").strip() and not t.get("settled")]


def cmd_test_unsettled(a):
    """Read-only (#496): the retours of issue n nobody settled. Exit 1 and one id per line if any.
    `--ideas` (#518) lists the unsettled `OK + idea` entries instead; they never block (exit 0)."""
    if getattr(a, "ideas", False):
        for tid in unsettled_ideas(a.issue):
            print(tid)
        return 0
    ids = unsettled_retours(a.issue)
    for tid in ids:
        print(tid)
    return 1 if ids else 0


def cmd_test_list(a):
    for t in sorted(load_tests(a.issue), key=lambda t: natural(t["id"])):
        print("%s\t%s\t%s%s%s%s" % (t["id"], t.get("status", "todo"), t.get("title", ""),
                                  "\t(try)" if t.get("try") else "", "\t(settled)" if t.get("settled") else "",
                                  "\t(idea)" if str(t.get("idea") or "").strip() and not t.get("settled") else ""))
        for line in image_lines(test_images_dir(t["id"]), listed_images(t)):
            print(line)
    return 0


def cmd_import_online(a):
    """Copy the `tests/*` documents of an ArtifactData export into the local state, once."""
    src = os.path.join(a.out_dir, "tests")
    if not os.path.isdir(src):
        raise Fail("no tests/ folder in %s" % a.out_dir)
    new = same = kept = 0
    bad = []
    with Lock():
        for p in sorted(glob.glob(os.path.join(src, "*.json"))):
            doc = read_json(p)
            stem = os.path.basename(p)[:-5]
            if not isinstance(doc, dict):
                bad.append(stem)
                continue
            tid = str(doc["id"]) if "id" in doc else stem
            data = doc["data"] if isinstance(doc.get("data"), dict) else doc
            if not safe_id(tid) or not safe_id(stem):
                bad.append(tid)
                continue
            data = {k: v for k, v in data.items() if k != "id" and not k.startswith("_")}
            if isinstance(data.get("try"), dict):
                data.pop("try")
            dest = test_path(tid)
            have = read_json(dest)
            if have is None:
                write_json(dest, data)
                new += 1
            elif have == data:
                same += 1
            else:
                kept += 1      # a local entry wins: it may hold a newer review
    for b in bad:
        sys.stderr.write("suivi: skipped unsafe or unreadable document %r\n" % b)
    print("imported %d, unchanged %d, kept local %d, rejected %d" % (new, same, kept, len(bad)))
    return 1 if bad else 0


# ------------------------------------------------------------------- QCM
TEMPLATE = os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, ".claude", "skills",
                        "stokesforge-bug-report", "references", "decision-form.html")
# lang: fr
DATA_START = "/* DONNÉES — début"
DATA_END = "/* DONNÉES — fin */"


def read_template():
    try:
        with open(TEMPLATE, encoding="utf-8") as f:
            return f.read()
    except OSError as e:
        raise Fail("cannot read the form template %s: %s" % (os.path.normpath(TEMPLATE), e))


def inject_qcm(data, title):
    """The template with `data` between the DONNÉES markers and `title` in <title>."""
    t = read_template()
    i = t.find(DATA_START)
    j = t.find(DATA_END)
    k = t.find("*/", i)
    if i < 0 or j < 0 or k < 0 or j < i:
        raise Fail("the template has lost its DONNÉES markers")
    if "</script" in data.lower():
        raise Fail("data.js must not contain </script")
    t = t[:i] + DATA_START + " */\n" + data.strip("\n") + "\n" + t[j:]
    if title:
        t = re.sub(r"<title>.*?</title>", lambda m: "<title>%s</title>" % html.escape(title, quote=False), t, count=1)
    return t


def node_run(code, label):
    if not shutil.which("node"):
        raise Fail("node is required to check a form but is not installed")
    with tempfile.TemporaryDirectory() as tmp:
        p = os.path.join(tmp, "check.js")
        with open(p, "w", encoding="utf-8") as f:
            f.write(code)
        r = subprocess.run(["node", p], capture_output=True, text=True, timeout=30)
    if r.returncode != 0:
        raise Fail("%s does not run:\n%s" % (label, r.stderr.strip()))
    return r.stdout


def check_form(data):
    """Syntax-check the page script built with `data`, evaluate the data, return the cards
    [{c, t, k, lines, hasO, ctx, avpts, o}] (texts only, no sketches)."""
    page = inject_qcm(data, "")
    m = re.search(r"<script>(.*)</script>", page, re.S)
    if not m:
        raise Fail("the template has no script")
    with tempfile.TemporaryDirectory() as tmp:
        p = os.path.join(tmp, "page.js")
        with open(p, "w", encoding="utf-8") as f:
            f.write(m.group(1))
        if not shutil.which("node"):
            raise Fail("node is required to check a form but is not installed")
        r = subprocess.run(["node", "--check", p], capture_output=True, text=True, timeout=30)
        if r.returncode != 0:
            raise Fail("the form script has a syntax error:\n%s" % r.stderr.strip())
    head = read_template()
    head = head[head.index("<script>") + len("<script>"):head.index(DATA_START)]
    # sketches (`m`) are never read: only the sentences a card shows
    probe = ("process.stdout.write(JSON.stringify(D.map(x=>({c:x.c,t:x.t,k:x.k,lines:x.lines,hasO:x.o!==undefined,ctx:x.ctx,"
             "avpts:x.av&&x.av.pts,o:Array.isArray(x.o)?x.o.map(y=>({t:y.t,pts:y.pts,plus:y.plus,moins:y.moins})):null}))));")
    out = node_run(head + "\n" + data + "\n" + probe, "data.js")
    try:
        cards = json.loads(out)
    except ValueError:
        raise Fail("data.js defines no D array")
    if not isinstance(cards, list) or len(cards) < 1:
        raise Fail("data.js defines no card")
    return cards


def removed_qcm_dir():
    return os.path.join(suivi_dir(), "removed-qcm")


def qcm_log(event, issue, qid="", detail=""):
    """One line in <suivi>/qcm-log.tsv (#520): time, event, issue, form id, detail. Never a title; never fails the command."""
    clean = lambda x: re.sub(r"[\t\r\n]", " ", str(x))
    try:
        path = os.path.join(suivi_dir(), "qcm-log.tsv")
        os.makedirs(suivi_dir(), exist_ok=True)
        try:
            if os.path.getsize(path) > QCM_LOG_MAX:
                os.replace(path, path + ".1")
        except OSError:
            pass
        fields = [time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), event, issue, qid, detail]
        fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
        try:
            os.write(fd, ("\t".join(clean(f) for f in fields) + "\n").encode())
        finally:
            os.close(fd)
    except Exception:
        pass


CODE_WORD = re.compile(r"`|::|\.rs\b|\b[a-z][a-z0-9]*(?:_[a-z0-9]+)+\b")
CAMEL_WORD = re.compile(r"\b[A-Z][a-z0-9]+(?:[A-Z][a-z0-9]*)+\b")
CAMEL_OK = {"StokesForge", "GitLab", "GitHub", "OpenGL", "PyO3", "JavaScript", "PowerPoint"}
MAX_BULLET_WORDS = 20


def card_texts(c):
    """[(where, text)] of every sentence a card shows (never a sketch)."""
    out = [("title", c.get("t"))]
    for key, name in (("ctx", "ctx"), ("avpts", "av.pts"), ("lines", "lines")):
        out += [("%s" % name, x) for x in (c.get(key) or [])]
    for o in c.get("o") or []:
        out += [("option title", o.get("t")), ("option plus", o.get("plus")), ("option moins", o.get("moins"))]
        out += [("option pts", x) for x in (o.get("pts") or [])]
    return [(w, x) for w, x in out if isinstance(x, str) and x]


def form_problems(cards):
    """[(code, message)] of the pose checks that `--force` overrides (#520); the first one refuses."""
    out = []
    if len(cards) > MAX_CARDS:
        out.append(("cap", "the form has %d cards; the limit is %d (a list card counts as one). Pose it in two steps: the "
                           "essentials first, the rest after it is finished" % (len(cards), MAX_CARDS)))
    for c in cards:
        if c.get("k") == "list" and (not isinstance(c.get("lines"), list) or not c["lines"] or c.get("hasO")):
            out.append(("shape", "card %s: a list card (k:'list') needs a non-empty `lines` array and no `o`" % c.get("c")))
        for where, text in card_texts(c):
            m = CODE_WORD.search(text)
            if m:
                out.append(("jargon", "card %s: code word %r in %s; say it in plain words (the window or the gesture, "
                                      "not the function or file name)" % (c.get("c"), m.group(0), where)))
    return out


def form_warnings(cards):
    out = []
    for c in cards:
        for where, text in card_texts(c):
            if where != "title" and len(text.split()) > MAX_BULLET_WORDS:
                out.append("card %s: a bullet in %s has %d words (aim for 12)" % (c.get("c"), where, len(text.split())))
            camel = [w for w in CAMEL_WORD.findall(text) if w not in CAMEL_OK]
            if camel:
                out.append("card %s: %s looks like a code name in %s" % (c.get("c"), camel[0], where))
    return out


def norm_title(t):
    return " ".join(str(t or "").split()).casefold()


def withdrawn_answered(issue):
    """[(form id, answered records)] of the withdrawn forms of `issue` that hold a real answer
    (`plus_tard` is not one)."""
    out = []
    for p in sorted(glob.glob(os.path.join(removed_qcm_dir(), "%d-*" % issue, "meta.json")), key=natural):
        qid = os.path.basename(os.path.dirname(p))
        if not safe_id(qid) or not re.fullmatch(r"%d-\d+" % issue, qid):
            continue
        real = [r for r in load_answers(qid, archived=True).values() if r.get("statut") != "plus_tard"]
        if real:
            out.append((qid, real))
    return out


def cmd_qcm_pose(a):
    try:
        with open(a.data, encoding="utf-8") as f:
            data = f.read()
    except OSError as e:
        raise Fail("cannot read %s: %s" % (a.data, e))
    try:
        cards = check_form(data)
    except Fail:
        qcm_log("refused", a.issue, "", "syntax")
        raise
    forced = []
    for code, msg in form_problems(cards):
        if not a.force:
            qcm_log("refused", a.issue, "", code)
            raise Fail("%s (to pose anyway and justify it in the report: add --force after the data file)" % msg)
        sys.stderr.write("suivi: --force: %s; the report must justify it\n" % msg)
        if code not in forced:
            forced.append(code)
    for w in form_warnings(cards):
        sys.stderr.write("suivi: warning: %s\n" % w)
    with Lock():
        open_ids = qcm_open_ids(a.issue)
        if open_ids and not a.force:
            qcm_log("refused", a.issue, "", "open")
            raise Fail("#%d already has an open form: %s. A new batch is posed after the first one is finished; "
                       "to drop the open one: suivi.py qcm withdraw %s; to pose anyway (justify it in your "
                       "report): suivi.py qcm pose %d %s --force (after the data file)"
                       % (a.issue, ", ".join(open_ids), open_ids[0], a.issue, a.data))
        old = withdrawn_answered(a.issue)
        asked = {norm_title(r.get("question")): (qid, r.get("question")) for qid, rs in old for r in rs}
        repeats = [(c.get("t"), asked[norm_title(c.get("t"))]) for c in cards if norm_title(c.get("t")) in asked]
        if open_ids and "open" not in forced:
            forced.append("open")
        if repeats and a.force:
            forced.append("repeat")
        if repeats and not a.force:
            qcm_log("refused", a.issue, "", "repeat")
            raise Fail("the new form asks again what a withdrawn form already had answered: %s. Reuse those "
                       "answers instead (suivi.py qcm answers <id>), or pose anyway with --force after the "
                       "data file" % "; ".join("%r (answered in %s as %r)" % (t, qid, q) for t, (qid, q) in repeats))
        for qid, rs in old:
            sys.stderr.write("suivi: withdrawn form %s holds %d answer%s; do not ask them again. read: suivi.py qcm answers %s\n"
                             % (qid, len(rs), "" if len(rs) == 1 else "s", qid))
        ks = []
        for base in (os.path.join(suivi_dir(), "qcm"), removed_qcm_dir()):
            ks += [int(x.rsplit("-", 1)[1]) for x in (os.listdir(base) if os.path.isdir(base) else [])
                   if re.fullmatch(r"%d-\d+" % a.issue, x)]
        qid = "%d-%d" % (a.issue, max(ks, default=0) + 1)
        d = qcm_dir(qid)
        os.makedirs(os.path.join(d, "answers"))
        with open(os.path.join(d, "data.js"), "w", encoding="utf-8") as f:
            f.write(data)
        write_json(os.path.join(d, "meta.json"), {"issue": a.issue, "title": a.title or "", "created": today().isoformat(),
                                                  "created_ts": time.time(), "cards": len(cards), "finished": False})
    if forced:
        qcm_log("forced", a.issue, qid, ",".join(forced))
    qcm_log("posed", a.issue, qid, len(cards))
    print(qid)
    print("http://127.0.0.1:%d/qcm/%s" % (int(os.environ.get("SF_SUIVI_PORT", "8441")), qid))
    hint_not_listening(a.issue)
    return 0


def require_issue_owner(n, what):
    """The calling session must own #n or its parent (as `test remove` always required)."""
    owner = current_owner()
    recs = load_all()
    rec = recs.get(n)
    if owner is None or rec is None:
        raise Fail("only the session that owns #%d may %s (run scripts/chantier.sh %d first)" % (n, what, n))
    sessions = {str((rec.get("owner") or {}).get("session", ""))}
    if rec.get("parent") in recs:
        sessions.add(str((recs[rec["parent"]].get("owner") or {}).get("session", "")))
    sessions.discard("")
    if owner["session"] not in sessions:
        raise Fail("#%d belongs to another session (or to none): scripts/chantier.sh %d claims it" % (n, n))


# lang: fr begin
GONE_TEXT = "Ce questionnaire a été retiré : il n’existe plus. Retourne à la page de suivi pour voir ce qui t’attend."
# lang: fr end


class Refused(Fail):
    def __init__(self, msg, code):
        super().__init__(msg)
        self.code = code


def withdraw_form(qid, by, answered_ok, who=None):
    """Move the whole folder of an open form to removed-qcm/ (#479). Returns (meta, answers).
    Raises Refused (code = HTTP status) for an unknown, finished or answered-without-flag form."""
    if not safe_id(qid):
        raise Refused("bad id", 400)
    with Lock():
        meta = read_json(os.path.join(qcm_dir(qid), "meta.json"))
        if not isinstance(meta, dict):
            raise Refused("no such open form: %s%s" % (qid, " (already withdrawn)" if os.path.isdir(
                os.path.join(removed_qcm_dir(), qid)) else ""), 404)
        if who is not None:
            require_issue_owner(int(meta.get("issue")), "withdraw its forms")
        if meta.get("finished"):
            raise Refused("%s is finished: a finished form is never withdrawn" % qid, 409)
        answers = load_answers(qid)
        if answers and not answered_ok:
            raise Refused("%s holds %d answer%s; withdraw it with --answered if you mean it (the answers are "
                          "printed and kept in removed-qcm/%s)" % (qid, len(answers), "" if len(answers) == 1 else "s", qid), 409)
        os.makedirs(removed_qcm_dir(), exist_ok=True)
        os.rename(qcm_dir(qid), os.path.join(removed_qcm_dir(), qid))
        meta.update(withdrawn_at=datetime.datetime.now().isoformat(timespec="seconds"), withdrawn_ts=time.time(),
                    withdrawn_by=by)
        write_json(os.path.join(removed_qcm_dir(), qid, "meta.json"), meta)
    return meta, answers


def answer_line(code, r):
    status = "later" if r.get("statut") == "plus_tard" else ("recommended" if r.get("recommande") else "chosen")
    line = "%s [%s] %s -> %s" % (code, status, r.get("question", ""), r.get("choix", ""))
    if r.get("commentaire"):
        line += " -- " + r["commentaire"]
    if isinstance(r.get("discuter"), str):         # list card (#520): the lines the user marked
        line += "".join("\n  to discuss: " + x for x in r["discuter"].split("\n") if x)
    return line


def cmd_qcm_withdraw(a):
    m = re.fullmatch(r"(\d+)-\d+", a.id)
    if not m:
        raise Fail("%r is not a form id (<issue>-<k>)" % a.id)
    try:
        meta, answers = withdraw_form(a.id, "cli", a.answered, who=True)
    except Refused as e:
        raise Fail(str(e))
    for code in sorted(answers, key=natural):
        print("answered " + answer_line(code, answers[code]))
        for extra in image_lines(qcm_images_dir(a.id, code, True), listed_images(answers[code])):
            print(extra)
    print("%s withdrawn%s" % (a.id, ", answers kept: suivi.py qcm answers %s" % a.id if answers else ""))
    return 0


def cmd_qcm_answers(a):
    meta = read_json(os.path.join(qcm_dir(a.id), "meta.json")) if safe_id(a.id) else None
    archived = False
    if not isinstance(meta, dict) and safe_id(a.id):
        meta = read_json(os.path.join(removed_qcm_dir(), a.id, "meta.json"))
        archived = isinstance(meta, dict)
    if not isinstance(meta, dict):
        raise Fail("no such QCM: %s" % a.id)
    answers = load_answers(a.id, archived=archived)
    if a.json:
        for code, r in answers.items():       # paths are made at display time, never stored
            lines = image_lines(qcm_images_dir(a.id, code, archived), listed_images(r))
            paths = [x[len("  image: "):] for x in lines if x.startswith("  image: ")]
            gone = [x[len("  " + REMOVED_BY_CAP):] for x in lines if x.startswith("  " + REMOVED_BY_CAP)]
            if paths:
                r["image_paths"] = paths
            if gone:
                r["images_removed_by_size_limit"] = gone
        print(json.dumps({"id": a.id, "meta": meta, "answers": answers}, ensure_ascii=False, indent=2, sort_keys=True))
        return 0
    pr = qcm_progress(a.id, meta, archived)
    print("QCM %s (issue #%s) %s: %d/%d answered, %s" % (a.id, meta.get("issue"), meta.get("title", ""), pr["answered"],
                                                          pr["total"], "withdrawn" if archived else "finished" if meta.get("finished") else "open"))
    for code in sorted(answers, key=natural):
        print(answer_line(code, answers[code]))
        for extra in image_lines(qcm_images_dir(a.id, code, archived), listed_images(answers[code])):
            print(extra)
    return 0


def cmd_qcm_list(a):
    for q in all_qcms():
        if (a.open and q["finished"]) or (a.issue is not None and str(q["issue"]) != str(a.issue)):
            continue
        print("%s\tissue #%s\t%d/%d\t%s\t%s" % (q["id"], q["issue"], q["progress"]["answered"], q["progress"]["total"],
                                                 "finished" if q["finished"] else "open", q["title"]))
    return 0


# ------------------------------------------------------------------ server
MAX_BODY = 256 * 1024
PAGE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "suivi-page.html")
# img-src data: lets the inline SVG tab icon load; 'self' lets the attached screenshots (#456) load from
# this server's own image routes; nothing else is fetched as an image.
CSP = ("default-src 'none'; img-src 'self' data:; script-src 'unsafe-inline'; style-src 'unsafe-inline' https://fonts.googleapis.com; "
       "font-src https://fonts.gstatic.com; connect-src 'self'; base-uri 'none'; form-action 'none'; "
       "frame-ancestors 'none'")


def qcm_dir(qid):
    return os.path.join(suivi_dir(), "qcm", qid)


def load_answers(qid, archived=False):
    out = {}
    base = os.path.join(removed_qcm_dir(), qid) if archived else qcm_dir(qid)
    for p in sorted(glob.glob(os.path.join(base, "answers", "*.json"))):
        code = os.path.basename(p)[:-5]
        r = read_json(p)
        if safe_id(code) and isinstance(r, dict):
            out[code] = r
    return out


def qcm_progress(qid, meta, archived=False):
    answered = sum(1 for r in load_answers(qid, archived).values() if r.get("statut") != "plus_tard")
    return {"answered": answered, "total": meta.get("cards") or 0}


def all_qcms(with_finished=True):
    """Every form; `with_finished=False` skips the finished ones before reading their answers (#642: about 180
    forms and growing, and the page only shows the open ones)."""
    out = []
    for p in sorted(glob.glob(os.path.join(suivi_dir(), "qcm", "*", "meta.json")), key=natural):
        qid = os.path.basename(os.path.dirname(p))
        m = read_json(p)
        if not safe_id(qid) or not isinstance(m, dict):
            continue
        finished = bool(m.get("finished"))
        if finished and not with_finished:
            continue
        out.append({"id": qid, "issue": m.get("issue"), "title": m.get("title", ""), "finished": finished,
                    "progress": qcm_progress(qid, m), "since": m.get("created", "")})
    return out


def open_qcms():
    return all_qcms(with_finished=False)


# ------------------------------------------------------------ CI watcher (#452)
HERE = os.path.dirname(os.path.abspath(__file__))
CI_STATUS = os.path.join(HERE, "ci-status.sh")
# Same list as JOBS of scripts/gitlab-status.py (a test compares them).
CI_JOBS = ("fmt", "licenses", "clippy", "test", "robustness", "manual", "linux-packages",
           "test-windows", "dist-windows")
CI_NON_BLOCKING = ("robustness",)      # a failure is posted as skipped, not failed
CI_PENDING_MAX = 3600                  # seconds a head may stay pending before it is `unknown`
CI_VERDICTS = ("green", "red", "pending", "unknown")


def ci_enabled():
    return os.environ.get("SF_SUIVI_CI") != "off"


def ci_poll_seconds():
    try:
        return max(0.05, float(os.environ.get("SF_SUIVI_CI_POLL", "120")))
    except ValueError:
        return 120.0


def ci_path():
    return os.path.join(suivi_dir(), "ci.json")


def ci_parse_jobs(text):
    """(sha, {job: STATUS}) from `ci-status.sh --head` output; sha is None if absent."""
    sha, jobs = None, {}
    for line in text.splitlines():
        m = re.match(r"HEAD ([0-9a-f]{7,64})$", line)
        if m:
            sha = m.group(1)
            continue
        if line.startswith("== commit comments"):
            break
        m = re.match(r"(\S+)\s+([A-Za-z_]+)\s+\|", line)
        if m:
            jobs[m.group(1).split("/")[-1]] = m.group(2).upper()
    return sha, jobs


def ci_job_verdict(jobs):
    """(verdict, names) for the blocking jobs (Linux and Windows); only SUCCESS everywhere is green."""
    blocking = [j for j in CI_JOBS if j not in CI_NON_BLOCKING]
    failed = [j for j in blocking if jobs.get(j) == "FAILED"]
    if failed:
        return "red", failed
    odd = [j for j in blocking if jobs.get(j) in ("CANCELED", "SKIPPED")]
    if odd:
        return "unknown", odd
    waiting = [j for j in blocking if jobs.get(j) != "SUCCESS"]
    if waiting:
        return "pending", waiting
    return "green", []


def ci_run(cmd, timeout):
    """Run cmd in its own process group; on timeout kill the whole group (glab included)."""
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                         start_new_session=True, cwd=os.path.dirname(HERE))
    try:
        out, err = p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(p.pid, 9)
        except OSError:
            pass
        p.communicate()
        raise
    return p.returncode, out, err


def ci_line_path(line):
    return os.path.join(suivi_dir(), "ci-line-%s.json" % line)


def ci_lines():
    """The integration lines to watch: those of the records (done ones too: a line waits for its landing)
    and of the permanent line worktrees."""
    out = {r["line"] for r in load_all().values() if LINE_RE.fullmatch(str(r.get("line") or ""))}
    for w in worktrees():
        if is_line_wt(w):
            b = git("-C", w, "symbolic-ref", "--short", "HEAD")
            if LINE_RE.fullmatch(b or ""):
                out.add(b)
    return sorted(out - {"main"})


def ci_poll(prev, now=None, ref="main"):
    """One reading of the head of `ref` (main or an integration line). Never raises: any doubt is `unknown`."""
    now = time.time() if now is None else now
    prev = prev if isinstance(prev, dict) else {}
    out = {"checked_at": now, "sha": None, "verdict": "unknown", "names": [], "reason": "",
           "last_red": prev.get("last_red"), "since": prev.get("since")}
    try:
        timeout = float(os.environ.get("SF_SUIVI_CI_TIMEOUT", "60"))
        rc, text, err = ci_run(["bash", CI_STATUS, "--head", ref], timeout)
        sha, jobs = ci_parse_jobs(text)
        out["sha"] = sha
        if sha is None:
            out["reason"] = "no head read from GitLab (exit %s)" % rc
            return out
        if prev.get("sha") == sha and prev.get("verdict") == "green":   # only green is final: a red CI may be re-run
            for k in ("verdict", "names", "reason"):
                out[k] = prev.get(k, out[k])
            out["last_red"] = prev.get("last_red")
            return out
        if prev.get("sha") != sha:
            out["since"] = now
        if rc == 2:
            verdict, names, reason = "pending", [], "no GitLab pipeline for this commit yet"
        elif rc != 0 or not jobs:
            verdict, names, reason = "unknown", [], "ci-status.sh failed (exit %s)" % rc
        else:
            verdict, names = ci_job_verdict(jobs)
            reason = ""
        if verdict == "pending" and now - (out["since"] or now) > CI_PENDING_MAX:
            verdict, reason = "unknown", "still pending after %d min" % (CI_PENDING_MAX // 60)
        out.update(verdict=verdict, names=names, reason=reason)
        if verdict == "red":
            out["last_red"] = {"sha": sha, "names": names}
        elif verdict == "green":
            out["last_red"] = None
    except Exception as e:
        out.update(verdict="unknown", names=[], reason="watcher error: %s" % type(e).__name__)
    return out


def ci_view(path=None):
    """What /api/state shows: computed when read; missing, corrupt or stale is `unknown`."""
    d = read_json(path or ci_path())
    view = {"verdict": "unknown", "names": [], "reason": "no reading yet", "sha": None, "last_red": None}
    if not isinstance(d, dict):
        return view
    lr = d.get("last_red")
    if isinstance(lr, dict) and isinstance(lr.get("names"), list):
        view["last_red"] = {"sha": str(lr.get("sha", ""))[:8], "names": [str(n) for n in lr["names"]]}
    if isinstance(d.get("sha"), str):
        view["sha"] = d["sha"][:8]
    at = d.get("checked_at")
    if not isinstance(at, (int, float)) or isinstance(at, bool) or time.time() - at > 3 * ci_poll_seconds():
        view["reason"] = "reading too old"
        return view
    if d.get("verdict") in CI_VERDICTS:
        view["verdict"] = d["verdict"]
        view["names"] = [str(n) for n in d.get("names", [])] if isinstance(d.get("names"), list) else []
        view["reason"] = str(d.get("reason") or "")
    return view


def ci_loop(path):
    while True:
        try:
            write_json(path, ci_poll(read_json(path)))
        except Exception:
            pass
        try:
            for ln in ci_lines():
                lp = ci_line_path(ln)
                write_json(lp, ci_poll(read_json(lp), ref=ln))
        except Exception:
            pass
        time.sleep(ci_poll_seconds())


# ------------------------------------------------- GitLab labels and tags (#467)
# The service shows the tracking state on the GitLab issues (`en-cours`, `en-pause`) and treats the
# issues that wait for a tag (`attente-rc`, `attente-final`). Every GitLab read that fails, times
# out or comes back empty aborts the whole pass: it writes nothing and tries again at the next poll.
GITLAB_PROJECT = 86104040
TAGJOBS_API = "https://api.github.com/repos/Marek9935/StokesForge/actions"
LABEL_CUR, LABEL_PAUSE = "en-cours", "en-pause"
LABEL_MANAGED = (LABEL_CUR, LABEL_PAUSE)
LABEL_WAITS = {"rc": "attente-rc", "final": "attente-final"}
LABEL_ALL = LABEL_MANAGED + tuple(LABEL_WAITS.values())
# Jobs reported for a hand-placed waiting label (no tagwait record); `pages` only on a final tag.
RELEASE_JOBS = ("release-linux", "test-linux-packages", "upload-linux-packages", "release-manual",
                "dist-windows", "publier")
FAILED_CONCLUSIONS = ("failure", "timed_out", "cancelled", "startup_failure", "action_required")
FINAL_TAG_RE = re.compile(r"v\d+\.\d+\.\d+")
GITLAB_WEB = "https://gitlab.com/askrzypczak/stokesforge"
GITLAB_GENERIC = "https://gitlab.com/api/v4/projects/askrzypczak%2Fstokesforge/packages/generic/stokesforge"
# lang: fr begin
# Built files a trial may need (#497): kind -> (name pattern as scripts/release-publish.sh, label, job that builds it).
FILE_KINDS = {
    "exe": ("StokesForge-{v}-windows-setup.exe", "Installeur Windows", "dist-windows"),
    "tar.gz": ("StokesForge-{v}-linux-x86_64.tar.gz", "Archive Linux", "release-linux"),
    "rpm": ("StokesForge-{v}-linux-x86_64.rpm", "Paquet rpm", "upload-linux-packages"),
    "deb": ("StokesForge-{v}-linux-x86_64.deb", "Paquet deb", "upload-linux-packages"),
    "manual": ("StokesForge-{v}-manual.tar.gz", "Manuel", "release-manual"),
}
# lang: fr end
DOWNLOAD_TIMEOUT = 600.0     # seconds per file, all included
_DOWNLOADS_ON = []           # the real service turns it on; SF_SUIVI_DOWNLOAD=on|off overrides (tests, tag-check)


class LabelFail(Exception):
    pass


def labels_poll_seconds():
    try:
        return max(0.05, float(os.environ.get("SF_SUIVI_LABELS_POLL", "120")))
    except ValueError:
        return 120.0


def labels_settle():
    try:
        return max(0.0, float(os.environ.get("SF_SUIVI_LABELS_SETTLE", "600")))
    except ValueError:
        return 600.0


def labels_path():
    return os.path.join(suivi_dir(), "labels.json")


def tags_path():
    return os.path.join(suivi_dir(), "tags.json")


def tagwait_path(n):
    return os.path.join(suivi_dir(), "tagwait", "%d.json" % n)


def load_tagwait():
    out = {}
    for p in sorted(glob.glob(os.path.join(suivi_dir(), "tagwait", "*.json"))):
        d = read_json(p)
        if isinstance(d, dict) and str(d.get("issue", "")).isdigit() and d.get("kind") in LABEL_WAITS:
            out[int(d["issue"])] = d
    return out


def label_wanted(recs):
    """{issue: 'en-cours'|'en-pause'} for the records that deserve one; done or absent = none.
    Pure over the records: no git, no GitLab. Same reading as the tracking page (`held_by`); a
    package parent counts as held while one of its sub-issues is."""
    held = {n: bool(held_by(r)) for n, r in recs.items()}
    group_held = {group_of(r) for n, r in recs.items() if held[n]}
    out = {}
    for n, r in recs.items():
        if r.get("done_at"):
            continue
        out[n] = LABEL_CUR if held[n] or (r.get("parent") is None and n in group_held) else LABEL_PAUSE
    return out


def gl_run(cmd):
    timeout = float(os.environ.get("SF_SUIVI_LABELS_TIMEOUT", "30"))
    try:
        rc, out, err = ci_run(cmd, timeout)
    except subprocess.TimeoutExpired:
        raise LabelFail("glab timed out")
    except OSError as e:
        raise LabelFail("cannot run glab: %s" % e)
    if rc != 0:
        raise LabelFail("glab failed (exit %s)" % rc)
    return out


def gl_get(path):
    out = gl_run(["glab", "api", path])
    if not out.strip():
        raise LabelFail("empty answer from GitLab")
    try:
        return json.loads(out)
    except ValueError:
        raise LabelFail("unreadable answer from GitLab")


def gl_list(path):
    """Every page of a list endpoint; anything but a JSON list is a failure."""
    out, page = [], 1
    while page <= 20:
        d = gl_get("%s%sper_page=100&page=%d" % (path, "&" if "?" in path else "?", page))
        if not isinstance(d, list):
            raise LabelFail("GitLab did not answer a list")
        out += d
        if len(d) < 100:
            return out
        page += 1
    return out


def issues_path(query):
    return "projects/%d/issues?%s" % (GITLAB_PROJECT, query)


def label_read(numbers):
    """{iid: {'state', 'labels'}} for every issue that carries a managed label, plus `numbers`."""
    remote = {}

    def take(i):
        if isinstance(i, dict) and isinstance(i.get("iid"), int):
            remote[i["iid"]] = {"state": i.get("state"), "labels": {str(x) for x in i.get("labels") or []}}
    for label in LABEL_ALL:
        for i in gl_list(issues_path("labels=%s&state=all" % label)):
            take(i)
    rest = sorted(set(numbers) - set(remote))
    for k in range(0, len(rest), 40):
        for i in gl_list(issues_path("&".join("iids[]=%d" % n for n in rest[k:k + 40]) + "&state=all")):
            take(i)
    return remote


def label_plan(wanted, remote, declared, now, settle, demote):
    """(puts, demote): one put per issue whose labels change, as {issue, add, remove, close, declared}.
    The tracking state wins over a hand edit of en-cours / en-pause; waiting labels are only added
    when declared and removed at closure. A demotion held -> paused waits `settle` seconds."""
    puts, new_demote = [], {}
    for n in sorted(remote):
        rem = remote[n]
        cur = rem["labels"] & set(LABEL_ALL)
        add, remove, dec = set(), set(), False
        if rem["state"] == "closed":
            remove = cur
        else:
            tgt = wanted.get(n)
            if tgt == LABEL_PAUSE and LABEL_CUR in cur:
                new_demote[str(n)] = demote.get(str(n), now)
                if now - new_demote[str(n)] < settle:
                    tgt = LABEL_CUR
            waiting = bool(cur & set(LABEL_WAITS.values())) or n in declared
            if tgt == LABEL_PAUSE and waiting:
                tgt = None
            want = {tgt} if tgt else set()
            add, remove = want - cur, (cur & set(LABEL_MANAGED)) - want
            if n in declared:
                lab = LABEL_WAITS[declared[n]["kind"]]
                if lab not in cur:
                    add.add(lab)
                dec = True
        if add or remove:
            puts.append({"issue": n, "add": sorted(add), "remove": sorted(remove), "close": False, "declared": dec})
    return puts, new_demote


def put_cmd(p):
    cmd = ["glab", "api", "--method", "PUT", "projects/%d/issues/%d" % (GITLAB_PROJECT, p["issue"])]
    if p["add"]:
        cmd += ["-f", "add_labels=" + ",".join(p["add"])]
    if p["remove"]:
        cmd += ["-f", "remove_labels=" + ",".join(p["remove"])]
    if p.get("close"):
        cmd += ["-f", "state_event=close"]
    return cmd


def put_text(p):
    return "PUT #%d add=%s remove=%s%s" % (p["issue"], ",".join(p["add"]) or "-", ",".join(p["remove"]) or "-",
                                           " close" if p.get("close") else "")


def mark_added(n):
    d = read_json(tagwait_path(n))
    if isinstance(d, dict):
        d["added_at"] = time.time()
        write_json(tagwait_path(n), d)


def label_pass(prev, now=None, dry=False):
    """One reconciliation of the labels. Returns (state, lines); never raises. Writes nothing to
    GitLab on any failed read, nothing at all if `dry`."""
    now = time.time() if now is None else now
    prev = prev if isinstance(prev, dict) else {}
    st = {"checked_at": now, "ok": False, "reason": "", "synced_at": prev.get("synced_at"),
          "demote": prev.get("demote") if isinstance(prev.get("demote"), dict) else {},
          "waiting": prev.get("waiting", []), "writes": 0}
    lines = []
    try:
        recs = load_all()
        declared = {n: d for n, d in load_tagwait().items() if not d.get("added_at")}
        remote = label_read(set(recs) | set(declared))
        puts, st["demote"] = label_plan(label_wanted(recs), remote, declared, now, labels_settle(), st["demote"])
        failed = 0
        for p in puts:
            lines.append(put_text(p))
            if dry:
                continue
            try:
                gl_run(put_cmd(p))
                st["writes"] += 1
                if p["declared"]:
                    mark_added(p["issue"])
            except LabelFail as e:
                failed += 1
                st["reason"] = "PUT #%d: %s" % (p["issue"], e)
        st["waiting"] = [{"issue": n, "label": sorted(r["labels"] & set(LABEL_WAITS.values()))}
                         for n, r in sorted(remote.items()) if r["state"] != "closed" and r["labels"] & set(LABEL_WAITS.values())]
        st["ok"] = failed == 0
        if st["ok"]:
            st["synced_at"] = now
    except LabelFail as e:
        st["reason"] = str(e)
    except Exception as e:
        st["reason"] = "labels error: %s" % type(e).__name__
    return st, lines


# ----- tags: comment + card on each waiting issue
def tag_kind(name):
    return "final" if FINAL_TAG_RE.fullmatch(name) else "rc"


def http_json(url):
    import urllib.request
    req = urllib.request.Request(url, headers={"Accept": "application/vnd.github+json", "User-Agent": "stokesforge-suivi"})
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return json.load(r)
    except Exception as e:
        raise LabelFail("GitHub: %s" % type(e).__name__)


def job_verdict(name, jobs):
    """'ok'|'failed'|'pending'|'skipped'|'missing' for a job name; a matrix `name (leg)` counts as ok
    only if every leg succeeded, and a failed step of a `continue-on-error` job is a failure."""
    legs = [j for j in jobs if j.get("name") == name or str(j.get("name", "")).startswith(name + " (")]
    if not legs:
        return "missing"
    if any(j.get("conclusion") in FAILED_CONCLUSIONS or any(s.get("conclusion") == "failure" for s in j.get("steps") or [])
           for j in legs):
        return "failed"
    if any(j.get("status") != "completed" for j in legs):
        return "pending"
    return "ok" if all(j.get("conclusion") == "success" for j in legs) else "skipped"


def github_jobs(tag, sha):
    """(found, jobs, open) of the CI run of the tag's own commit; a run of another sha is ignored.
    `open` is True while that run is not completed (GitHub lists a `needs:` job only once queued)."""
    base = os.environ.get("SF_SUIVI_TAGJOBS_API", TAGJOBS_API)
    runs = http_json("%s/runs?event=push&branch=%s&per_page=30" % (base, tag)).get("workflow_runs") or []
    runs = [r for r in runs if r.get("head_sha") == sha and r.get("name", "CI") == "CI"]
    if not runs:
        return False, [], False
    run = max(runs, key=lambda r: (str(r.get("created_at", "")), r.get("id", 0)))
    jobs = http_json("%s/runs/%s/jobs?per_page=100&filter=latest" % (base, run["id"])).get("jobs") or []
    return True, jobs, run.get("status") != "completed"


def pages_verdict(tag, sha):
    """The `pages` job of a GitLab pipeline of the tag's own commit (not the external one)."""
    for p in gl_list("projects/%d/pipelines?ref=%s" % (GITLAB_PROJECT, tag)):
        if p.get("sha") != sha or p.get("source") == "external":
            continue
        for j in gl_list("projects/%d/pipelines/%s/jobs" % (GITLAB_PROJECT, p["id"])):
            if j.get("name") == "pages":
                st = j.get("status")
                return "ok" if st == "success" else "failed" if st in ("failed", "canceled") else \
                    "skipped" if st == "skipped" else "pending"
    return "missing"


def tag_version(tag):
    """The package version of a tag: the tag without its leading `v` (as release-upload.sh)."""
    return tag[1:] if tag.startswith("v") else tag


def package_lookup(version):
    """What the generic package `stokesforge` at exactly `version` holds: {'id': package id or None,
    'files': {name: {'id', 'size'}}}. GitLab's name/version filters are fuzzy (`third-party-licenses`
    and other versions come back), so the answer is filtered again; a repeated file name keeps the
    highest id. Raises LabelFail when GitLab cannot be read."""
    pk = [p for p in gl_list("projects/%d/packages?package_type=generic&package_name=stokesforge&package_version=%s"
                             % (GITLAB_PROJECT, version))
          if isinstance(p, dict) and p.get("name") == "stokesforge" and p.get("version") == version
          and isinstance(p.get("id"), int)]
    if not pk:
        return {"id": None, "files": {}}
    pid = max(p["id"] for p in pk)
    files = {}
    for f in gl_list("projects/%d/packages/%d/package_files" % (GITLAB_PROJECT, pid)):
        if not (isinstance(f, dict) and isinstance(f.get("id"), int) and f.get("file_name")):
            continue
        if f["file_name"] not in files or f["id"] > files[f["file_name"]]["id"]:
            files[f["file_name"]] = {"id": f["id"], "size": f.get("size") if isinstance(f.get("size"), int) else None}
    return {"id": pid, "files": files}


def file_entries(version, kinds, pkg):
    """[(kind, file name, url or None, size or None)]; url None = read OK but the file is not in the
    registry; `pkg` None = the registry could not be read, the predictable generic URL stands in."""
    out = []
    for k in kinds:
        name = FILE_KINDS[k][0].format(v=version)
        if pkg is None:
            out.append((k, name, "%s/%s/%s" % (GITLAB_GENERIC, version, name), None))
        elif name in pkg["files"]:
            f = pkg["files"][name]
            out.append((k, name, "%s/-/package_files/%d/download" % (GITLAB_WEB, f["id"]), f["size"]))
        else:
            out.append((k, name, None, None))
    return out


def download_enabled():
    v = os.environ.get("SF_SUIVI_DOWNLOAD")
    return v == "on" if v in ("on", "off") else bool(_DOWNLOADS_ON)


def download_dir(version):
    base = os.environ.get("SF_SUIVI_DOWNLOAD_DIR") or os.path.expanduser("~/Downloads")
    return os.path.join(base, "StokesForge-%s" % version)


def open_url(url, timeout):
    import urllib.request
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "stokesforge-suivi"}), timeout=timeout)


def fetch_one(url, dest, size):
    """'present' (same size already there, nothing read) or 'fetched'; raises on any failure. The
    bytes go to `<dest>.part`, renamed only when complete; the whole file has DOWNLOAD_TIMEOUT s."""
    if size is not None and os.path.isfile(dest) and os.path.getsize(dest) == size:
        return "present"
    deadline = time.time() + DOWNLOAD_TIMEOUT
    part = dest + ".part"
    with open_url(url, 60) as r:
        want = r.headers.get("Content-Length")
        want = int(want) if want and want.isdigit() else None
        if want is not None and os.path.isfile(dest) and os.path.getsize(dest) == want:
            return "present"
        got = 0
        try:
            with open(part, "wb") as f:
                while True:
                    chunk = r.read(1 << 20)
                    if not chunk:
                        break
                    f.write(chunk)
                    got += len(chunk)
                    if time.time() > deadline:
                        raise Fail("download timed out")
            if want is not None and got != want:
                raise Fail("download cut short")
            os.replace(part, dest)
        except BaseException:
            if os.path.exists(part):
                os.remove(part)
            raise
    return "fetched"


def download_files(version, entries):
    """{file name: 'present'|'fetched'|'failed'} for the entries that have a url. Never raises."""
    out = {}
    folder = download_dir(version)
    for _, name, url, size in entries:
        if not url:
            continue
        try:
            os.makedirs(folder, exist_ok=True)
            out[name] = fetch_one(url, os.path.join(folder, name), size)
        except Exception:
            out[name] = "failed"
    return out


def wanted_jobs(n, declared, kind):
    d = declared.get(n)
    builders = [FILE_KINDS[k][2] for k in (d or {}).get("files") or [] if k in FILE_KINDS]
    if d and d.get("jobs"):
        return list(d["jobs"]) + [b for b in dict.fromkeys(builders) if b not in d["jobs"]]
    return list(RELEASE_JOBS) + (["pages"] if kind == "final" else [])


def waiting_issues(kind):
    """{iid: set(labels)} of the open issues that carry a waiting label this tag handles."""
    out = {}
    labels = [LABEL_WAITS["rc"]] + ([LABEL_WAITS["final"]] if kind == "final" else [])
    for lab in labels:
        for i in gl_list(issues_path("labels=%s&state=opened" % lab)):
            if isinstance(i, dict) and isinstance(i.get("iid"), int):
                out.setdefault(i["iid"], set()).add(lab)
    return out


# lang: fr begin
def tag_steps(n, d):
    steps = ([d["human"]] if d and d.get("human") else []) + [x for x in (d or {}).get("steps") or [] if isinstance(x, str)]
    if steps:
        return steps
    jobs = (d or {}).get("jobs") or []
    if len(jobs) == 1:
        return ["Rien à faire à la main : le job %s est vert, coche OK." % jobs[0]]
    if jobs:
        return ["Rien à faire à la main : les jobs %s sont verts, coche OK." % ", ".join(jobs)]
    return ["Relis l'issue #%d : ce que le tag devait prouver l'est-il ?" % n]


def tag_where(tag, n, info):
    v = tag_version(tag)
    info = info or {}
    out = []
    pkg = info.get("pkg")
    dl = info.get("dl") or {}
    for k, name, url, _ in file_entries(v, info.get("kinds") or [], pkg):
        label = FILE_KINDS[k][1]
        out.append("%s : %s" % (label, url) if url else "⚠ %s absent du registre (%s)" % (label, name))
    if pkg and pkg.get("id"):
        out.append("Page du paquet : %s/-/packages/%d" % (GITLAB_WEB, pkg["id"]))
    shown = download_dir(v)
    home = os.path.expanduser("~")
    shown = "~" + shown[len(home):] if shown.startswith(home + os.sep) else shown
    for status, fmt in (("present", "✔ déjà dans {d}/ : {n}"), ("fetched", "✔ téléchargé dans {d}/ : {n}"),
                        ("failed", "⚠ téléchargement raté : {n} (lien ci-dessus)")):
        names = [x for x, st in dl.items() if st == status]
        if names:
            out.append(fmt.format(d=shown, n=", ".join(names)))
    out.append("À la main : GitLab → Deploy → Package registry → stokesforge %s (pas third-party-licenses) : %s/-/packages"
               % (v, GITLAB_WEB))
    if tag_kind(tag) == "final":
        out.append("Sur un tag final, les fichiers sont aussi sous Deploy → Releases : %s/-/releases" % GITLAB_WEB)
    out.append("L'issue #%d : %s/-/issues/%d" % (n, GITLAB_WEB, n))
    return out


def tag_card(tag, n, declared, results, info=None):
    d = declared.get(n)
    ok = ", ".join(j for j, v in results if v == "ok") or "aucun"
    return {"title": "Tag %s : vérifier #%d" % (tag, n),
            "intro": "Le tag %s est posé. Jobs réussis : %s." % (tag, ok),
            "where": tag_where(tag, n, info),
            "steps": tag_steps(n, d),
            "expect": "Coche OK si la preuve est faite : l'issue #%d sera fermée et son étiquette retirée. "
                      "Retour la laisse ouverte." % n,
            "colour": "", "name": "Tag %s" % tag}
# lang: fr end


def tag_comment(tag, sha, results, ran):
    lines = ["Tag `%s` (commit `%s`): job results from the GitHub run." % (tag, sha[:8])]
    if not ran:
        lines.append("No GitHub run was read for this commit: nothing is proved.")
    for j, v in results:
        lines.append("- `%s`: %s" % (j, v if v != "missing" else "missing (no proof)"))
    return "\n".join(lines)


def tag_save(d):
    write_json(tags_path(), d)


def new_card(card, today_s):
    with Lock():
        n = int(card.pop("issue"))
        k = max(used_numbers(n), default=0) + 1
        t = dict(card, date=today_s, n=n, status="todo")
        write_json(test_path("%d-%d" % (n, k)), t)
        return "%d-%d" % (n, k)


def tag_report(tag, sha, d, now, dry, lines, force=False):
    """Comment and card on each issue waiting for `tag`. True when the tag is finished (nothing
    left to retry); False to try again at the next poll (job still running, GitHub unreadable)."""
    kind = tag_kind(tag)
    first = (d.setdefault("pending", {}).setdefault(tag, {"first": now}))["first"]
    waiting = waiting_issues(kind)
    handled = d.setdefault("handled", {}).setdefault(tag, {})
    todo = [n for n in sorted(waiting) if not (handled.get(str(n)) or {}).get("comment")]
    if not todo:
        return True
    declared = load_tagwait()
    cap = float(os.environ.get("SF_SUIVI_TAG_CAP", str(6 * 3600)))
    expired = force or now - first > cap
    try:
        ran, jobs, run_open = github_jobs(tag, sha)
        unreadable = None
    except LabelFail as e:
        ran, jobs, run_open, unreadable = False, [], False, str(e)
    wanted = {n: wanted_jobs(n, declared, kind) for n in todo}
    need_pages = any("pages" in w for w in wanted.values())
    pages = pages_verdict(tag, sha) if need_pages and not unreadable else "missing"
    res = {}
    for n in todo:
        res[n] = [(j, pages if j == "pages" else (job_verdict(j, jobs) if ran else "missing")) for j in wanted[n]]
    pending = any(v == "pending" for r in res.values() for _, v in r)
    # A job GitHub does not list yet (a `needs:` job is listed once queued) is not proof while the run is open.
    not_started = run_open and any(v == "missing" for r in res.values() for j, v in r if j != "pages")
    undecided = unreadable or not ran or pending or not_started
    if undecided and not expired:
        why = unreadable or ("no run for this commit" if not ran else "job running" if pending else "job not started yet")
        lines.append("%s: not decided yet (%s); retry later" % (tag, why))
        return False
    # The registry is read BEFORE any comment: once `comment` is set the issue leaves `todo`, so a later
    # failure would lose the card. An unreadable registry retries at the next poll, like GitHub, until
    # the cap; then the card goes out with the predictable generic URLs.
    def kinds_of(n):
        return [k for k in (declared.get(n) or {}).get("files") or [] if k in FILE_KINDS]
    carded = [n for n in todo if kinds_of(n) and not any(v == "failed" for _, v in res[n])
              and (all(v == "ok" for _, v in res[n]) or n not in declared)]
    pkg = None
    if carded:
        try:
            pkg = package_lookup(tag_version(tag))
        except LabelFail as e:
            if not expired:
                lines.append("%s: package registry unreadable (%s); retry later" % (tag, e))
                return False
            lines.append("%s: package registry unreadable (%s); predictable URLs on the cards" % (tag, e))
    dls = {}
    if carded and download_enabled() and not dry:
        for n in carded:
            ents = file_entries(tag_version(tag), kinds_of(n), pkg)
            dls[n] = download_files(tag_version(tag), ents)
    for n in todo:
        results = res[n]
        h = handled.setdefault(str(n), {})
        lines.append("#%d: comment on %s: %s" % (n, tag, ", ".join("%s=%s" % x for x in results)))
        failed = any(v == "failed" for _, v in results)
        hand = n not in declared
        proven = all(v == "ok" for _, v in results) or (hand and not failed)
        if dry:
            lines.append("#%d: %s" % (n, "card to tick" if proven else "no card (a job failed or lacks proof)"))
            continue
        gl_run(["glab", "api", "--method", "POST", "projects/%d/issues/%d/notes" % (GITLAB_PROJECT, n),
                "-f", "body=" + tag_comment(tag, sha, results, ran)])
        h["comment"] = True
        tag_save(d)
        if proven:
            info = {"kinds": kinds_of(n), "pkg": pkg, "dl": dls.get(n)}
            card = tag_card(tag, n, declared, results, info)
            card["issue"] = n
            h["card"] = new_card(card, today().isoformat())
            tag_save(d)
    return True


def tag_close_ok(d, dry, lines):
    """A card ticked OK closes its issue and drops its waiting labels, in one PUT."""
    for tag, per in sorted((d.get("handled") or {}).items()):
        for n, h in sorted(per.items()):
            if not isinstance(h, dict) or not h.get("card") or h.get("closed"):
                continue
            t = read_json(test_path(h["card"]))
            if not isinstance(t, dict) or t.get("status") != "ok":
                continue
            p = {"issue": int(n), "add": [], "remove": sorted(LABEL_WAITS.values()), "close": True}
            lines.append(put_text(p))
            if not dry:
                gl_run(put_cmd(p))
                h["closed"] = True
                tag_save(d)


def tag_pass(now=None, dry=False):
    """Detect new tags on GitLab and report on them. Returns lines; raises LabelFail."""
    now = time.time() if now is None else now
    lines = []
    d = read_json(tags_path())
    d = d if isinstance(d, dict) else {}
    tags = gl_list("projects/%d/repository/tags" % GITLAB_PROJECT)
    names = {t["name"]: (t.get("commit") or {}).get("id", "") for t in tags if isinstance(t, dict) and t.get("name")}
    if not d.get("seeded"):                    # first run: what exists is history, nothing is done
        if not dry:
            tag_save({"seeded": now, "seen": sorted(names), "pending": {}, "handled": {}})
        lines.append("tags: first run, %d existing tags seen" % len(names))
        return lines
    gh_poll = float(os.environ.get("SF_SUIVI_TAGJOBS_POLL", "600"))
    for tag in [t["name"] for t in reversed(tags) if isinstance(t, dict) and t.get("name") not in d.get("seen", [])]:
        pend = d.setdefault("pending", {}).setdefault(tag, {"first": now})
        if now - pend.get("last_try", 0) < gh_poll:
            continue
        pend["last_try"] = now
        if tag_report(tag, names[tag], d, now, dry, lines):
            d["seen"] = sorted(set(d.get("seen", [])) | {tag})
            d["pending"].pop(tag, None)
        if not dry:
            tag_save(d)
    tag_close_ok(d, dry, lines)
    return lines


def labels_pass(prev, now=None):
    """One turn of the service: labels, then tags. Never raises."""
    st, _ = label_pass(prev, now)
    if st["ok"]:
        try:
            tag_pass(now)
        except LabelFail as e:
            st["reason"] = "tags: %s" % e
        except Exception as e:
            st["reason"] = "tags error: %s" % type(e).__name__
    return st


def labels_loop(path):
    while True:
        try:
            write_json(path, labels_pass(read_json(path)))
        except Exception:
            pass
        time.sleep(labels_poll_seconds())


def labels_enabled(real_dir):
    """On only for the real state folder (or SF_SUIVI_LABELS=on): a test never reaches GitLab."""
    seam = os.environ.get("SF_SUIVI_LABELS")
    return seam == "on" if seam in ("on", "off") else real_dir


def file_kinds_arg(text):
    kinds = [k for k in text.split(",") if k]
    bad = [k for k in kinds if k not in FILE_KINDS]
    if bad or not kinds:
        raise argparse.ArgumentTypeError("unknown file kind %s (allowed: %s)" % (", ".join(bad) or "(none)", ", ".join(FILE_KINDS)))
    return list(dict.fromkeys(kinds))


def cmd_tag_wait(a):
    """Merge with an earlier declaration (#497): the kind comes from this call, the jobs, the steps
    and the files stay unless this call gives new ones, `added_at` stays only while the kind (so the
    label) is unchanged, otherwise the service adds the new waiting label. `--human` is one step."""
    p = tagwait_path(a.issue)
    old = read_json(p)
    old = old if isinstance(old, dict) else {}
    new_steps = bool(a.step or a.human)
    rec = {"issue": a.issue, "kind": a.kind,
           "jobs": [j for j in a.jobs.split(",") if j] if a.jobs else (old.get("jobs") or []),
           "human": (a.human or "") if new_steps else old.get("human") or "",
           "steps": list(a.step or []) if new_steps else old.get("steps") or [],
           "files": a.files if a.files else old.get("files") or [],
           "declared_at": time.time()}
    loose = [st for st in (rec["steps"] if new_steps else []) if "\u2192" not in st]
    if loose:
        print("tag-wait: warning: %d step(s) without the arrow (gesture -> what you see), kept as given" % len(loose),
              file=sys.stderr)
    if old.get("added_at") and old.get("kind") == a.kind:
        rec["added_at"] = old["added_at"]
    write_json(p, rec)
    print("tag-wait: #%d waits for %s; the service adds the label %s within about %d s"
          % (a.issue, "a final tag" if a.kind == "final" else "an -rcN or a final tag", LABEL_WAITS[a.kind],
             labels_poll_seconds()))
    return 0


def cmd_labels_sync(a):
    st, lines = label_pass(read_json(labels_path()), dry=a.dry_run)
    for l in lines:
        print(("dry-run: " if a.dry_run else "") + l)
    if not lines and st["ok"]:
        print("labels already in sync")
    if not a.dry_run:
        write_json(labels_path(), st)
    if not st["ok"]:
        print("suivi: labels sync failed: %s" % st["reason"], file=sys.stderr)
        return 1
    return 0


def cmd_tag_check(a):
    if a.card is not None:
        return print_sample_card(a)
    if not a.dry_run:
        raise Fail("tag-check needs --dry-run (or --card N)")
    lines = []
    try:
        d = gl_get("projects/%d/repository/tags/%s" % (GITLAB_PROJECT, a.tag))
        sha = ((d.get("commit") if isinstance(d, dict) else None) or {}).get("id", "")
        if not sha:
            raise Fail("GitLab has no tag %s" % a.tag)
        tag_report(a.tag, sha, {}, time.time(), True, lines, force=True)
    except LabelFail as e:
        raise Fail(str(e))
    print("\n".join(lines) or "no issue waits for %s" % a.tag)
    return 0


def print_sample_card(a):
    """The card tag_report would build for issue `a.card` at tag `a.tag`, as JSON: GET calls only,
    no comment, no download, nothing written. The jobs are shown as green."""
    declared = load_tagwait()
    d = dict(declared.get(a.card) or {})
    if a.files:
        d["files"] = a.files
    if d:
        d.setdefault("issue", a.card)
        declared[a.card] = d
    kinds = [k for k in d.get("files") or [] if k in FILE_KINDS]
    pkg = None
    if kinds:
        try:
            pkg = package_lookup(tag_version(a.tag))
        except LabelFail as e:
            print("tag-check: registry unreadable (%s); predictable URLs" % e, file=sys.stderr)
    results = [(j, "ok") for j in wanted_jobs(a.card, declared, tag_kind(a.tag))]
    print(json.dumps(tag_card(a.tag, a.card, declared, results, {"kinds": kinds, "pkg": pkg, "dl": None}),
                     ensure_ascii=False, indent=2))
    return 0


def labels_status_lines():
    d = read_json(labels_path())
    if not isinstance(d, dict):
        return ["labels: no reading yet"]
    at = d.get("checked_at")
    ago = "%d s ago" % (time.time() - at) if isinstance(at, (int, float)) else "?"
    out = ["labels: last check %s, %s%s" % (ago, "ok" if d.get("ok") else "FAILED", "" if d.get("ok") else " (%s)" % d.get("reason"))]
    for w in d.get("waiting") or []:
        out.append("labels: #%s waits (%s)" % (w.get("issue"), ", ".join(w.get("label") or [])))
    return out


# ------------------------------------------------------------ build modes (#476)
# The queue and the three build modes live in scripts/cargo-queue.py; the page drives them through
# these few functions. Loaded from this file's own directory, by path (the name has a hyphen).
_CQ = []


def cargo_queue():
    if not _CQ:
        path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "cargo-queue.py")
        spec = importlib.util.spec_from_file_location("sf_cargo_queue", path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        _CQ.append(mod)
    return _CQ[0]


def build_queue_view():
    """What the page shows of the build modes. Stable between two polls (start timestamps, no durations).
    Any failure reads as not installed: it must never break /api/state."""
    try:
        d = cargo_queue().status_dict()
        if not d["installed"]:
            return {"installed": False}
        job = lambda i: {"pid": i.get("pid"), "cwd": str(i.get("cwd") or ""), "command": str(i.get("command") or ""),
                         "start": int(i.get("start") or 0)}
        return {"installed": True, "stale": d["stale"], "selected": d["selected"], "effective": d["effective"],
                "auto": d["auto"], "why": d["why"], "modes": d["modes"], "nproc": d["nproc"],
                "running": [job(i) for i in d["running"]], "waiting": [job(i) for i in d["waiting"]],
                "profile_note": str(d.get("profile_note") or "")}
    except Exception:
        return {"installed": False}


def build_auto_enabled(real_dir):
    """The auto-mode thread runs for the real state only; SF_SUIVI_BUILD_AUTO=on/off overrides (tests)."""
    v = os.environ.get("SF_SUIVI_BUILD_AUTO")
    return v == "on" if v in ("on", "off") else real_dir


def build_auto_loop():
    while True:
        try:
            cargo_queue().auto_tick()
        except Exception:
            pass
        try:
            time.sleep(max(0.05, float(os.environ.get("SF_SUIVI_BUILD_AUTO_POLL", "30"))))
        except ValueError:
            time.sleep(30)


def line_rows():
    """{line: CI view + the issues declared on the line, delivered or not} for the tracking page (#480)."""
    recs = load_all()
    committed = {t.get("n") for t in load_tests() if t.get("commit")}
    rows = {}
    for ln in ci_lines():
        row = ci_view(ci_line_path(ln))
        row["issues"] = [{"issue": n, "name": r.get("name", ""),
                          "delivered": bool(r.get("done_at")) or n in committed}
                         for n, r in sorted(recs.items()) if line_of(recs, n) == ln and r.get("kind") != "package"]
        rows[ln] = row
    return rows


_STATE_CACHE = {"at": 0.0, "body": None}
_STATE_LOCK = threading.Lock()
STATE_TTL = float(os.environ.get("SF_SUIVI_STATE_TTL", "1.0"))


def state_body(ttl=None):
    """The JSON body of /api/state, rebuilt at most once per `ttl` seconds (#642) so concurrent pollers share
    one build. A write (POST) calls `invalidate_state()` so the page sees its own change at once."""
    ttl = STATE_TTL if ttl is None else ttl
    with _STATE_LOCK:
        now = time.monotonic()
        if _STATE_CACHE["body"] is None or now - _STATE_CACHE["at"] >= ttl:
            _STATE_CACHE["body"] = json.dumps(build_state(), ensure_ascii=False, sort_keys=True).encode("utf-8")
            _STATE_CACHE["at"] = time.monotonic()
        return _STATE_CACHE["body"]


def invalidate_state():
    _STATE_CACHE["body"] = None


def build_state():
    s = build_status()
    recs = load_all()
    tests = sorted(load_tests(), key=lambda t: natural(t["id"]))
    qcms = open_qcms()
    for t in tests:        # #563: computed at read, the entry file is never rewritten (its mtime is part of merge_key)
        n = t["id"].split("-")[0]
        if n.isdigit() and is_paused(recs, int(n)):
            t["paused"], t["colour"] = True, PAUSED_SQUARE
    for q in qcms:
        if isinstance(q.get("issue"), int) and is_paused(recs, q["issue"]):
            q["paused"] = True
    return {"colours": s["colours"], "paused": s["paused"], "colourless": s["colourless"],
            "done": s["done"][:10], "qcms": qcms, "tests": tests,
            "control": read_json(os.path.join(suivi_dir(), "control.json")), "ci": ci_view(),
            "lines": line_rows(),
            "build_queue": build_queue_view(), "disk": disk_view(),
            "pending": len(qcms) + sum(1 for t in tests if t.get("status", "todo") == "todo")}


class Handler(http.server.BaseHTTPRequestHandler):
    server_version = "suivi"
    protocol_version = "HTTP/1.0"      # one request per connection: a single thread never waits on an idle client
    timeout = 5

    def log_message(self, *args):
        pass

    # -- plumbing
    def send(self, code, body=b"", ctype="text/plain; charset=utf-8", extra=(), cache="no-store"):
        if isinstance(body, str):
            body = body.encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", cache)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", CSP)
        for k, v in extra:
            self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def fail(self, code, msg):
        self.send(code, msg + "\n")

    def allowed_origins(self):
        port = self.server.server_address[1]
        return ("http://127.0.0.1:%d" % port, "http://localhost:%d" % port)

    def guard(self, write=False):
        """Host (DNS rebinding), Origin (cross-site pages) and the custom header on writes."""
        port = self.server.server_address[1]
        if self.headers.get("Host") not in ("127.0.0.1:%d" % port, "localhost:%d" % port):
            self.fail(403, "forbidden host")
            return False
        origin = self.headers.get("Origin")
        if origin is not None and origin not in self.allowed_origins():
            self.fail(403, "forbidden origin")
            return False
        if write and self.headers.get("X-Suivi") != "1":
            self.fail(403, "missing X-Suivi header")
            return False
        return True

    def route(self):
        return self.path.split("?", 1)[0]

    # -- methods
    def do_OPTIONS(self):
        if not self.guard():
            return
        self.send(204, extra=[("Allow", "GET, POST, OPTIONS")])

    def do_GET(self):
        if not self.guard():
            return
        path = self.route()
        if path == "/":
            try:
                with open(PAGE, "rb") as f:
                    page = f.read()
            except OSError:
                return self.fail(500, "page missing: %s" % PAGE)
            return self.send(200, page, "text/html; charset=utf-8")
        if path == "/api/state":
            try:
                body = state_body()
            except Exception as e:     # a half-written folder must not kill the server
                return self.fail(500, "state unreadable: %s" % e)
            etag = '"%s"' % hashlib.sha1(body).hexdigest()[:20]
            if self.headers.get("If-None-Match") == etag:
                return self.send(304, extra=[("ETag", etag)])
            return self.send(200, body, "application/json; charset=utf-8", [("ETag", etag)])
        if path.startswith("/qcm/"):
            if not safe_id(path[len("/qcm/"):]):
                return self.fail(400, "bad id")
            return self.qcm_page(path[len("/qcm/"):])
        m = re.fullmatch(r"/api/tests/([^/]+)/images/([^/]+)", path)
        if m:
            return self.get_image(test_images_dir(m.group(1)) if safe_id(m.group(1)) else None, m.group(2))
        m = re.fullmatch(r"/api/qcm/([^/]+)/images/([^/]+)/([^/]+)", path)
        if m:
            ok = safe_id(m.group(1)) and safe_id(m.group(2))
            return self.get_image(qcm_images_dir(m.group(1), m.group(2)) if ok else None, m.group(3))
        m = re.fullmatch(r"/api/qcm/([^/]+)/answers", path)
        if m:
            qid = m.group(1)
            meta = read_json(os.path.join(qcm_dir(qid), "meta.json")) if safe_id(qid) else None
            if not isinstance(meta, dict):
                return self.missing_qcm(qid)
            body = {"finished": bool(meta.get("finished")), "answers": load_answers(qid)}
            return self.send(200, json.dumps(body, ensure_ascii=False), "application/json; charset=utf-8")
        self.fail(404, "not found")

    def missing_qcm(self, qid):
        """404 for an unknown form, 410 for one withdrawn (the page says so instead of « server down »)."""
        if safe_id(qid) and os.path.isdir(os.path.join(removed_qcm_dir(), qid)):
            return self.fail(410, GONE_TEXT)
        return self.fail(404, "no such QCM")

    def get_image(self, folder, name):
        """A stored screenshot. The name is checked against the strict pattern (hash + extension), the type
        comes from the extension through a server table, and a page of another site may not embed it."""
        if self.headers.get("Sec-Fetch-Site", "same-origin") not in ("same-origin", "none"):
            return self.fail(403, "cross-site request")
        if folder is None or not IMAGE_NAME_RE.fullmatch(name):
            return self.fail(400, "bad id")
        try:
            with open(os.path.join(folder, name), "rb") as f:
                data = f.read()
        except OSError:
            return self.fail(404, "no such image")
        self.send(200, data, IMAGE_TYPES[name.rsplit(".", 1)[1]],
                  [("Cross-Origin-Resource-Policy", "same-origin")], cache="private, max-age=31536000, immutable")

    def qcm_page(self, qid):
        meta = read_json(os.path.join(qcm_dir(qid), "meta.json"))
        if not isinstance(meta, dict):
            return self.missing_qcm(qid)
        try:
            with open(os.path.join(qcm_dir(qid), "data.js"), encoding="utf-8") as f:
                data = f.read()
            html = inject_qcm(data, meta.get("title", ""))
        except (OSError, Fail) as e:
            return self.fail(500, "QCM unreadable: %s" % e)
        self.send(200, html, "text/html; charset=utf-8")

    def do_HEAD(self):
        self.do_GET()

    def read_body(self):
        """The JSON body, or None after an error reply."""
        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            self.fail(400, "bad Content-Length")
            return None
        if length < 0:
            self.fail(400, "bad Content-Length")
            return None
        if length > MAX_BODY:
            left = min(length, 4 * MAX_BODY)       # drain, or the client sees a reset instead of the 413
            while left > 0:
                chunk = self.rfile.read(min(65536, left))
                if not chunk:
                    break
                left -= len(chunk)
            self.fail(413, "body larger than %d bytes" % MAX_BODY)
            return None
        try:
            return json.loads(self.rfile.read(length) or b"null")
        except ValueError:
            self.fail(400, "body is not JSON")
            return None

    def read_raw(self):
        """The raw body of an image upload (not JSON), or None after an error reply. A body shorter than
        its Content-Length is an error; one longer than MAX_IMAGE is a 413."""
        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            self.fail(400, "bad Content-Length")
            return None
        if length <= 0:
            self.fail(400, "empty body")
            return None
        if length > MAX_IMAGE:
            left = min(length, 2 * MAX_IMAGE)       # drain, or the client sees a reset instead of the 413
            while left > 0:
                try:
                    chunk = self.rfile.read(min(65536, left))
                except OSError:
                    break
                if not chunk:
                    break
                left -= len(chunk)
            self.fail(413, "image larger than %d bytes" % MAX_IMAGE)
            return None
        chunks, left = [], length
        while left > 0:
            try:
                chunk = self.rfile.read(min(65536, left))
            except OSError:
                chunk = b""
            if not chunk:
                break
            chunks.append(chunk)
            left -= len(chunk)
        if left:
            self.fail(400, "body shorter than its Content-Length")
            return None
        return b"".join(chunks)

    def upload_image(self, folder):
        data = self.read_raw()
        if data is None:
            return
        ext = sniff_image(data)
        if ext is None:
            return self.fail(415, "not a PNG, JPEG, GIF or WebP image")
        name = store_image(folder, data, ext)
        enforce_image_cap(os.path.join(folder, name))
        self.send(200, json.dumps({"ok": True, "name": name}), "application/json")

    def do_POST(self):
        invalidate_state()
        if not self.guard(write=True):
            return
        path = self.route()
        m = re.fullmatch(r"/api/tests/([^/]+)/images", path)
        if m:
            tid = m.group(1)
            if not safe_id(tid):
                return self.fail(400, "bad id")
            if not isinstance(read_json(test_path(tid)), dict):
                return self.fail(404, "no such trial entry")
            return self.upload_image(test_images_dir(tid))
        m = re.fullmatch(r"/api/qcm/([^/]+)/images/([^/]+)", path)
        if m:
            qid, code = m.groups()
            if not safe_id(qid) or not safe_id(code):
                return self.fail(400, "bad id")
            if not isinstance(read_json(os.path.join(qcm_dir(qid), "meta.json")), dict):
                return self.missing_qcm(qid)
            return self.upload_image(qcm_images_dir(qid, code))
        if path.startswith("/api/tests/"):
            return self.post_test(path[len("/api/tests/"):])
        m = re.fullmatch(r"/api/qcm/([^/]+)/(answer|finish|withdraw)", path)
        if m:
            return self.post_qcm(m.group(1), m.group(2))
        m = re.fullmatch(r"/api/issue/(\d+)/merge", path)
        if m:
            return self.post_merge(int(m.group(1)))
        if path == "/api/build-mode":
            return self.post_build_mode()
        self.fail(404, "not found")

    def post_build_mode(self):
        """Select a build mode and/or switch the auto variation (#476)."""
        body = self.read_body()
        if body is None:
            return
        cq = cargo_queue()
        if not isinstance(body, dict) or not ({"mode", "auto"} & set(body)):
            return self.fail(400, "expected an object with mode and/or auto")
        if "mode" in body and body["mode"] not in cq.MODES:
            return self.fail(400, "mode must be one of %s" % ", ".join(cq.MODES))
        if "auto" in body and not isinstance(body["auto"], bool):
            return self.fail(400, "auto must be true or false")
        if not build_queue_view()["installed"]:
            return self.fail(409, "the cargo queue is not installed: run scripts/cargo-queue-install.sh")
        try:
            cq.set_mode(selected=body.get("mode"), auto=body.get("auto"))
        except Exception as e:
            return self.fail(500, "cannot change the mode: %s" % e)
        self.send(200, json.dumps({"ok": True, "build_queue": build_queue_view()}), "application/json")

    def post_merge(self, n):
        """The user's click: start the merge itself (#531). Never blocks: the run is a separate process."""
        if self.read_body() is None:
            return
        recs = load_all()
        if n not in recs:
            return self.fail(409, "no such issue")
        root = group_of(recs[n])
        if group_paused(recs, root):
            return self.fail(409, "the issue is paused: resume it (lance #%d) before merging" % n)
        items, _, _ = scan_group(members_of(recs, root), root)
        if not merge_ready(items):
            return self.fail(409, "the merge condition does not hold: every trial entry must be OK")
        with Lock():
            rec = deliver_record(root)
            if rec is None:
                return self.fail(409, "the agent has not prepared the merge yet (no stored message)")
            run = effective_run(rec)
            if run and run["state"] in RUN_LIVE:                  # a second click: the run in progress stands
                return self.send(200, json.dumps({"ok": True}), "application/json")
            if run:
                return self.fail(409, "the last run ended (%s): the agent must store the message again" % run["state"])
            write_json(merge_path(root), {"at": datetime.datetime.now().isoformat(timespec="microseconds"),
                                          "key": merge_key(items)})
            rec["run"] = {"state": "running", "launched": time.time()}
            write_json(deliver_path(root), rec)
        launch_deliver(root)
        self.send(200, json.dumps({"ok": True}), "application/json")

    def post_qcm(self, qid, what):
        if not safe_id(qid):
            return self.fail(400, "bad id")
        mp = os.path.join(qcm_dir(qid), "meta.json")
        body = self.read_body()
        if body is None:
            return
        if what == "withdraw":
            try:
                withdraw_form(qid, "page", True)
            except Refused as e:
                return self.fail(e.code, str(e))
            except Fail as e:
                return self.fail(503, str(e))
            return self.send(200, json.dumps({"ok": True}), "application/json")
        if what == "answer" and (not isinstance(body, dict) or not isinstance(body.get("code"), str) or not safe_id(body["code"])):
            return self.fail(400, "expected an object with a safe string code")
        if what == "answer" and not all(isinstance(v, (str, int, bool, type(None))) for k, v in body.items() if k != "images"):
            return self.fail(400, "answer fields must be plain values")
        try:
            with Lock():              # a withdrawal moves the folder: read and write under the same lock
                meta = read_json(mp)
                if not isinstance(meta, dict):
                    return self.missing_qcm(qid)
                if what == "finish":
                    meta["finished"] = True
                    meta["finished_at"] = datetime.datetime.now().isoformat(timespec="seconds")
                    write_json(mp, meta)
                else:
                    ap = os.path.join(qcm_dir(qid), "answers", body["code"] + ".json")
                    first = not glob.glob(os.path.join(qcm_dir(qid), "answers", "*.json"))
                    if "images" in body:
                        names, err = check_image_names(body["images"], qcm_images_dir(qid, body["code"]), listed_images(read_json(ap)))
                        if err:
                            return self.fail(400, err)
                        body = dict(body, images=names)
                        if not names:
                            del body["images"]
                    write_json(ap, body)
                    prune_images(qcm_images_dir(qid, body["code"]), body.get("images", []))      # the record is the truth
                    if first:
                        ts = meta.get("created_ts")
                        qcm_log("first-answer", meta.get("issue", ""), qid,
                                "%.0f" % max(0.0, time.time() - ts) if isinstance(ts, (int, float)) else "")
        except Fail as e:
            return self.fail(503, str(e))
        self.send(200, json.dumps({"ok": True}), "application/json")

    def post_test(self, tid):
        if not safe_id(tid):
            return self.fail(400, "bad id")
        body = self.read_body()
        if body is None:
            return
        if not isinstance(body, dict) or not ({"status", "comment", "images", "settle", "idea"} & set(body)):
            return self.fail(400, "expected an object with status, comment, images and/or settle")
        if "settle" in body and (body["settle"] is not True or set(body) != {"settle"}):
            return self.fail(400, "settle is {\"settle\": true} alone")
        if "status" in body and body["status"] not in TEST_STATUSES:
            return self.fail(400, "status must be one of %s" % ", ".join(TEST_STATUSES))
        if "comment" in body and not isinstance(body["comment"], str):
            return self.fail(400, "comment must be a string")
        if "idea" in body:
            if not isinstance(body["idea"], str) or not body["idea"].strip():
                return self.fail(400, "idea must be a non-empty string")
            if body.get("status") != "ok":
                return self.fail(400, "an idea goes with status ok")
        if "settle" in body:      # #496: the user files a retour as handled; no `reviewed`, the retour date stays
            try:
                with Lock():
                    t = read_json(test_path(tid))
                    if not isinstance(t, dict):
                        return self.fail(404, "no such trial entry")
                    if t.get("status", "todo") != "retour":
                        return self.fail(409, "only a retour can be settled")
                    if t.get("settled"):
                        return self.fail(409, "already settled")
                    t["settled"] = {"at": datetime.datetime.now().isoformat(timespec="seconds"), "by": "user"}
                    write_json(test_path(tid), t)
            except Fail as e:
                return self.fail(503, str(e))
            return self.send(200, json.dumps({"ok": True}), "application/json")
        t = read_json(test_path(tid))
        if not isinstance(t, dict):
            return self.fail(404, "no such trial entry")
        if "images" in body:
            names, err = check_image_names(body["images"], test_images_dir(tid), listed_images(t))
            if err:
                return self.fail(400, err)
            if names:
                t["images"] = names
            else:
                t.pop("images", None)
        if "status" in body:
            t.pop("idea", None)         # #518: an idea belongs to the answer that carried it
        for k in ("status", "comment", "idea"):
            if k in body:
                t[k] = body[k].strip() if k == "idea" else body[k]
        if "status" in body:
            t.pop("settled", None)      # a new answer reopens: a retour sent again is a new retour (#496)
        t["reviewed"] = datetime.datetime.now().isoformat(timespec="seconds")
        none_todo = write_answer(tid, t)
        if "images" in body:
            prune_images(test_images_dir(tid), t.get("images", []))
        self.send(200, json.dumps({"ok": True}), "application/json")
        if "status" in body and none_todo:
            tidy_trial_after_answer(tid)

    def other(self):
        if self.guard():
            self.send(405, "method not allowed\n", extra=[("Allow", "GET, POST, OPTIONS")])

    do_PUT = do_DELETE = do_PATCH = other


def cmd_serve(a):
    port = a.port if a.port is not None else int(os.environ.get("SF_SUIVI_PORT", "8441"))
    real_dir = not a.state and not os.environ.get("SF_SUIVI_DIR")
    if a.state:
        os.environ["SF_SUIVI_DIR"] = os.path.abspath(a.state)
    state = suivi_dir()
    try:
        srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
    except OSError as e:
        if e.errno == errno.EADDRINUSE:
            raise Fail("port %d is already in use (another suivi.py serve? see `ss -ltnp`)" % port)
        raise Fail("cannot listen on 127.0.0.1:%d: %s" % (port, e))
    if ci_enabled():
        import threading
        threading.Thread(target=ci_loop, args=(ci_path(),), daemon=True).start()
    if build_auto_enabled(real_dir):
        import threading
        threading.Thread(target=build_auto_loop, daemon=True).start()
    if labels_enabled(real_dir):
        import threading
        _DOWNLOADS_ON.append(True)
        threading.Thread(target=labels_loop, args=(labels_path(),), daemon=True).start()
    print("suivi: listening on http://127.0.0.1:%d/ (state %s)" % (srv.server_address[1], state), flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


# -------------------------------------------------------------------- main
def parser():
    ap = argparse.ArgumentParser(prog="suivi.py", description=__doc__.split("\n\n")[0], allow_abbrev=False)
    sp = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, help_):
        p = sp.add_parser(name, help=help_, allow_abbrev=False)
        p.set_defaults(fn=fn)
        return p

    p = add("claim", cmd_claim, "take (or resume) an issue for this session; prints its colour")
    p.add_argument("issue", type=int)
    p.add_argument("--parent", type=int)
    p.add_argument("--name")
    p.add_argument("--package", action="store_true")
    p.add_argument("--sub", action="append", metavar="N=TITLE", help="a sub-issue (makes the issue a package)")
    p.add_argument("--dry-run", action="store_true", help="print the colour it would take, write nothing")
    p.add_argument("--avoid", help="colours to treat as taken (dry run promises)")
    p.add_argument("--line", help="the integration branch the issue targets (#480); absent = main, and removes an earlier one")
    p = add("line-clear", cmd_line_clear, "the line landed: remove `line` from every record that has it")
    p.add_argument("line")
    p = add("line-trial", cmd_line_trial, "exit 0 if the trial entries of <issue> that try <line> are all OK")
    p.add_argument("issue", type=int)
    p.add_argument("line")
    p = add("line", cmd_line, "the integration line of an issue (main if none); reads the records only")
    p.add_argument("issue", type=int)
    p = add("status", cmd_status, "the LIVE state of each work package and the packages that change the same files (read-only); `status <n>`: only that issue")
    p.add_argument("issue", type=int, nargs="?")
    p.add_argument("--json", action="store_true")
    p = add("set", cmd_set, "state of an issue")
    p.add_argument("issue", type=int)
    p.add_argument("--state", choices=STATES)
    p.add_argument("--what")
    p.add_argument("--wait", choices=WAIT_KINDS)
    p.add_argument("--waiting")
    p.add_argument("--force", action="store_true", help="allow `--wait you` with no card on the page")
    p = add("pause", cmd_pause, "drop the owner (the colour is freed unless a QCM or a trial holds it)")
    p.add_argument("issue", type=int)
    p.add_argument("--full", action="store_true", help="a full pause (#563): colour freed even with open cards, `paused` recorded")
    p.add_argument("--removed", action="append", metavar="DIR:BRANCH:HEAD", help="a worktree removed by the full pause")
    for name, fn, h in (("paused", cmd_paused, "exit 0 when the issue is paused (#563)"),
                        ("paused-info", cmd_paused_info, "print the `paused` record of the issue as JSON"),
                        ("resumed", cmd_resumed, "clear the pause marks of the issue (end of a resume)"),
                        ("owner-check", cmd_owner_check, "refuse when another live session owns the issue"),
                        ("deliver-live", cmd_deliver_live, "exit 0 when a deliver run of the issue lives"),
                        ("trial-todo", cmd_trial_todo, "print how many trial entries of the issue are still todo"),
                        ("pause-summary", cmd_pause_summary, "open entries and forms, for the pause comment"),
                        ("trial-kept", cmd_trial_kept, "note why a pause-trial folder was kept (or --clear)")):
        q = add(name, fn, h)
        q.add_argument("issue", type=int)
        if name == "trial-kept":
            q.add_argument("code", nargs="?", default="")
            q.add_argument("--clear", action="store_true")
    p = add("done", cmd_done, "the issue is finished: colour freed")
    p.add_argument("issue", type=int)
    p = add("release-line", cmd_release_line, "the line to report after a worktree of the issue was removed")
    p.add_argument("issue", type=int)
    p.add_argument("--mark-done", action="store_true", help="also mark the issue done if nothing holds it")
    add("check", cmd_check, "list inconsistencies (exit 1 if any)")
    add("migrate", cmd_migrate, "create records from the old colour files, once")
    p = add("members", cmd_members, "the issue and its sub-issues")
    p.add_argument("issue", type=int)
    p = add("is-package", cmd_is_package, "exit 0 if the issue is a package")
    p.add_argument("issue", type=int)
    add("session-end", cmd_session_end, "SessionEnd hook: reads {session_id, reason} on stdin")
    add("hook-wait", cmd_hook_wait, "PostToolUse hook: arm the wait; exit 2 (text on stderr) only for an event")
    add("hook-news", cmd_hook_news, "SessionStart/UserPromptSubmit hook: reads {session_id} on stdin, always exits 0")
    p = add("wait", cmd_wait, "block until a trial entry is answered or a form finished (background; #454)")
    p.add_argument("issue", type=int)
    p.add_argument("--timeout", type=float, metavar="S", help="seconds before giving up (default 72 h)")
    p = add("news", cmd_news, "print and record the events not yet reported to this session")
    p.add_argument("issue", type=int)
    p = add("merge-message", cmd_merge_message, "store the merge message of an issue; the page's Fusionner button needs it (#531)")
    p.add_argument("issue", type=int)
    p.add_argument("file")
    p.add_argument("--wait-tag", choices=("rc", "final"), help="as deliver.sh --wait-tag: the issue stays open until the tag")
    p = add("deliver-run", cmd_deliver_run, "internal: the merge run started by the page's click (reads everything from disk)")
    p.add_argument("root", type=int)
    p = add("tag-wait", cmd_tag_wait, "declare that the issue waits for a tag (the service adds the label)")
    p.add_argument("issue", type=int)
    p.add_argument("kind", choices=sorted(LABEL_WAITS))
    p.add_argument("--jobs", help="comma-separated GitHub/GitLab jobs that prove it")
    p.add_argument("--human", help="what the user must check by eye (French, shown on the card); one step")
    p.add_argument("--step", action="append", metavar="'GESTURE → WHAT YOU SEE'",
                   help="one trial step (French), repeatable; replaces the earlier steps")
    p.add_argument("--files", type=file_kinds_arg, metavar="KINDS",
                   help="built files the trial needs, comma-separated: %s (the card links them, #497)" % ", ".join(FILE_KINDS))
    q = add("labels", None, "GitLab labels en-cours / en-pause (#467)").add_subparsers(dest="lcmd", required=True)
    x = q.add_parser("sync", help="one reconciliation pass by hand", allow_abbrev=False)
    x.set_defaults(fn=cmd_labels_sync)
    x.add_argument("--dry-run", action="store_true", help="print the PUTs, write nothing")
    p = add("tag-check", cmd_tag_check, "read-only: what the service would report for a tag")
    p.add_argument("tag")
    p.add_argument("--dry-run", action="store_true", help="required without --card: this command never writes")
    p.add_argument("--card", type=int, metavar="N", help="print the JSON card the service would make for issue N (GETs only, no download)")
    p.add_argument("--files", type=file_kinds_arg, metavar="KINDS", help="with --card: use these file kinds instead of the declaration's")
    p = add("serve", cmd_serve, "serve the local tracking page on 127.0.0.1 only")
    p.add_argument("--port", type=int, help="default 8441 (env SF_SUIVI_PORT); 0 = any free port")
    p.add_argument("--state", help="state folder (default: ../_stokesforge/.suivi)")
    t = add("test", None, "trial entries (tests/<n>-<k>.json)").add_subparsers(dest="tcmd", required=True)
    for name, fn, h in (("add", cmd_test_add, "add entries from a JSON file (one object or a list)"),
                        ("merged", cmd_test_merged, "set the merge commit and drop `try` on the issue's entries"),
                        ("remove", cmd_test_remove, "withdraw the session's own unmerged entries (archived)"),
                        ("settle", cmd_test_settle, "mark a handled retour (or an OK + idea, #518) as settled (#496)"),
                        ("unsettled", cmd_test_unsettled, "read-only: the unsettled retours of an issue (exit 1 if any)"),
                        ("list", cmd_test_list, "list the entries")):
        q = t.add_parser(name, help=h, allow_abbrev=False)
        q.set_defaults(fn=fn)
        if name == "add":
            q.add_argument("issue", type=int)
            q.add_argument("file")
            q.add_argument("--force", action="store_true", help="exceed the limit of %d entries to try" % MAX_UNMERGED)
        elif name == "merged":
            q.add_argument("issue", type=int)
            q.add_argument("commit")
            q.add_argument("--replace", metavar="OLD", help="correct entries that carry the commit OLD")
        elif name == "remove":
            q.add_argument("issue", type=int)
            q.add_argument("ids", nargs="+")
            q.add_argument("--answered", action="store_true", help="also remove entries ticked or commented")
        elif name == "unsettled":
            q.add_argument("issue", type=int)
            q.add_argument("--ideas", action="store_true", help="list the unsettled OK + idea entries instead (exit 0, #518)")
        elif name == "settle":
            q.add_argument("id")
            q.add_argument("--commit", help="the commit that handled it (any commit of this repository)")
            q.add_argument("--note", help="free text, stored as is")
        else:
            q.add_argument("--issue", type=int)
    q = add("qcm", None, "decision forms (qcm/<id>/)").add_subparsers(dest="qcmd", required=True)
    for name, fn, h in (("pose", cmd_qcm_pose, "check data.js, create the form qcm/<n>-<k>, print its id and URL"),
                        ("answers", cmd_qcm_answers, "the answers recorded so far (readable, or --json)"),
                        ("withdraw", cmd_qcm_withdraw, "withdraw an open form (archived in removed-qcm/, answers kept)"),
                        ("list", cmd_qcm_list, "list the forms")):
        x = q.add_parser(name, help=h, allow_abbrev=False)
        x.set_defaults(fn=fn)
        if name == "pose":
            x.add_argument("issue", type=int)
            x.add_argument("data")
            x.add_argument("--title", default="")
            x.add_argument("--force", action="store_true",
                           help="pose although the issue has an open form, the card repeats an answered question, "
                                "the form has more than %d cards, a list card is malformed or a card holds a code word" % MAX_CARDS)
        elif name == "withdraw":
            x.add_argument("id")
            x.add_argument("--answered", action="store_true", help="also withdraw a form that holds answers")
        elif name == "answers":
            x.add_argument("id")
            x.add_argument("--json", action="store_true")
        else:
            x.add_argument("--open", action="store_true")
            x.add_argument("--issue", type=int)
    p = add("import-online", cmd_import_online, "import the tests/* documents of an ArtifactData export, once")
    p.add_argument("out_dir")
    return ap


def main(argv=None):
    try:
        a = parser().parse_args(argv)
    except SystemExit:
        if (argv if argv is not None else sys.argv[1:])[:1] == ["hook-wait"]:
            return 0           # an exit 2 from argparse would wake the model for nothing
        raise
    try:
        return a.fn(a)
    except Fail as e:
        print("suivi: %s" % e, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
