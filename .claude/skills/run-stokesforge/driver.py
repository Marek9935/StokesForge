#!/usr/bin/env python3
"""Driver for stokesforge-app: headless mutter + rootful Xwayland + XTEST injection + capture.

Subcommands (each call is independent; state lives in $SF_RUN_DIR):
  start [file.stf]      reserves a free display (:99, :100...), starts the compositor and
                        Xwayland, then the app (X11), and waits for the first frame.
                        Invisible mode (default when `mutter` and `dbus-run-session` exist and
                        SF_VISIBLE is unset): a headless mutter on its own Wayland socket
                        `sf-<n>`, nothing appears on the desktop. Visible mode otherwise:
                        Xwayland opens a window in the current Wayland session.
  where                 prints the display, the run folder and the mode; reserves nothing
  ss FILE.png [--crop WxH+X+Y] [--max-width N]
                        captures the X screen (the whole root window) once the app's picture
                        has settled (#677, at least 0.6 s after the last input); --crop keeps that
                        rectangle (inside the screen), --max-width shrinks a wider image to N
                        pixels (never enlarges). Both only after the capture: the picture
                        is smaller to read (#517)
  click X Y [MODS+]left|right|double   moves the pointer and clicks (MODS: ctrl, shift, alt)
  drag X1 Y1 X2 Y2 [MODS]   hover, press, move in steps, release
  move X Y              glides the pointer to X Y without a pause, then waits for the picture
  key NAME [NAME...]    keys (e.g. ctrl+n, F2, Return, Escape)
  type TEXT             types text
  stop [app]            kills the app, Xwayland and the compositor (process groups);
                        `stop app` kills only the app
"""
import json, os, re, subprocess, sys, time, signal, pathlib, shutil, fcntl

ROOT = pathlib.Path(__file__).resolve().parents[3]
# One run folder per checkout (worktree): two sessions never share a display.
RUN = pathlib.Path(os.environ.get("SF_RUN_DIR", f"/tmp/stokesforge-run/{ROOT.name}"))


# --- Display reservation -------------------------------------------------
# The reservation folder does not depend on SF_RUN_DIR: all checkouts share it.
# A display number is held by a non-blocking flock on `<n>.lock`; the fd is passed
# to the compositor and to Xwayland, so the kernel frees the number when they die.

def x_socket_dir():
    return pathlib.Path(os.environ.get("SF_X_SOCKET_DIR", "/tmp/.X11-unix"))


def x_lock_dir():
    return pathlib.Path(os.environ.get("SF_X_LOCK_DIR", "/tmp"))


def reserve_dir():
    return pathlib.Path(os.environ.get("SF_RESERVE_DIR", "/tmp/stokesforge-run/.displays"))


def reserve_display(first=99):
    """Returns (n, fd): a free display number and the inheritable fd holding its lock.
    Never creates /tmp/.X<n>-lock: Xwayland owns it."""
    rd = reserve_dir()
    rd.mkdir(parents=True, exist_ok=True)
    n = first
    while True:
        if (x_socket_dir() / f"X{n}").exists() or (x_lock_dir() / f".X{n}-lock").exists():
            n += 1
            continue
        fd = os.open(rd / f"{n}.lock", os.O_RDWR | os.O_CREAT, 0o600)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            os.close(fd)
            n += 1
            continue
        os.set_inheritable(fd, True)
        return n, fd


def current_display():
    """SF_DISPLAY wins, then the display `start` wrote, else :99."""
    if os.environ.get("SF_DISPLAY"):
        return os.environ["SF_DISPLAY"]
    try:
        return (RUN / "display").read_text().strip()
    except Exception:
        return ":99"


def choose_mode(env=None, which=shutil.which):
    """'invisible' (headless mutter) or 'visible'; a pure function of env and tools."""
    env = os.environ if env is None else env
    if env.get("SF_VISIBLE"):
        return "visible"
    if which("mutter") and which("dbus-run-session"):
        return "invisible"
    return "visible"


DISPLAY = current_display()
APP = pathlib.Path(os.environ.get("SF_APP", ROOT / "target/debug/stokesforge-app"))


def choose_geom(env, mode):
    """(geometry, seeded): the screen size and whether the driver picked it. An explicit
    SF_GEOMETRY wins; the invisible screen is large (1920x1200), the visible one stays 1400x900."""
    if env.get("SF_GEOMETRY"):
        return env["SF_GEOMETRY"], False
    return ("1920x1200", True) if mode == "invisible" else ("1400x900", False)


GEOM = choose_geom(os.environ, choose_mode())[0]


def stack_geom(env, wl):
    """(geometry, seed) of a stack being created: `wl` is the headless compositor's Wayland name,
    None when the stack is visible (by choice or after the compositor failed)."""
    return choose_geom(env, "invisible" if wl else "visible")


def seed_main_window(path, w, h):
    """Gives a fresh run folder a main window of w x h, unless its preferences already have a
    `main_window` key or cannot be read as JSON (then the file stays as it is)."""
    path = pathlib.Path(path)
    try:
        prefs = json.loads(path.read_text()) if path.exists() else {}
    except Exception:
        return
    if not isinstance(prefs, dict) or "main_window" in prefs:
        return
    prefs["main_window"] = {"width": w, "height": h, "maximized": False}
    path.write_text(json.dumps(prefs, indent=2))


def wayland_name(display):
    return "sf-" + display.lstrip(":")


def compositor_argv(wl, geom=GEOM):
    # dbus-run-session keeps mutter off the user's own bus.
    return ["dbus-run-session", "--", "mutter", "--headless", "--no-x11",
            "--wayland-display", wl, "--virtual-monitor", geom]


def xwayland_env(base, wl=None):
    """Environment of Xwayland: pointed at the headless compositor when there is one."""
    env = dict(base)
    if wl:
        env["WAYLAND_DISPLAY"] = wl
    return env


def app_env(base, display, config_dir):
    """The app is an X11 client: it never sees the Wayland socket."""
    env = dict(base, DISPLAY=display, STOKESFORGE_X11="1", STOKESFORGE_DEMO="1",
               STOKESFORGE_CONFIG_DIR=str(config_dir))
    env.pop("WAYLAND_DISPLAY", None)
    return env


def pidfile(name):
    return RUN / f"{name}.pid"


def read_pid(name):
    try:
        return int(pidfile(name).read_text())
    except Exception:
        return None


def alive(name):
    pid = read_pid(name)
    if pid is None:
        return False
    try:
        os.kill(pid, 0)
        return True
    except Exception:
        return False


def spawn(name, argv, env=None, fds=()):
    log = open(RUN / f"{name}.log", "w")
    p = subprocess.Popen(argv, stdout=log, stderr=subprocess.STDOUT, env=env,
                         start_new_session=True, pass_fds=tuple(fds))
    pidfile(name).write_text(str(p.pid))
    return p


def where(args=()):
    print(f"display={DISPLAY} run={RUN} mode={choose_mode()}")


def wait_for(path, timeout):
    end = time.time() + timeout
    while time.time() < end:
        if pathlib.Path(path).exists():
            return True
        time.sleep(0.2)
    return pathlib.Path(path).exists()


def stack_usable():
    if not alive("xwayland"):
        return False
    # A recorded compositor that died takes the whole stack with it.
    return not (pidfile("compositor").exists() and not alive("compositor"))


def start(args):
    global DISPLAY
    RUN.mkdir(parents=True, exist_ok=True)
    if not APP.exists():
        sys.exit(f"{APP} missing: cargo build -p stokesforge-app")
    seed = None  # (w, h) of the main window, only for a stack this call creates
    if not stack_usable():
        stop([])
        fd = None
        if os.environ.get("SF_DISPLAY"):
            DISPLAY = os.environ["SF_DISPLAY"]
        else:
            n, fd = reserve_display()
            DISPLAY = f":{n}"
        (RUN / "display").write_text(DISPLAY)
        fds = [fd] if fd is not None else []
        wl = None
        if choose_mode() == "invisible":
            wl = wayland_name(DISPLAY)
            sock = pathlib.Path(os.environ.get("XDG_RUNTIME_DIR", "/run/user/%d" % os.getuid())) / wl
            spawn("compositor", compositor_argv(wl, stack_geom(os.environ, wl)[0]), None, fds)
            timeout = float(os.environ.get("SF_COMPOSITOR_TIMEOUT", "10"))
            if not wait_for(sock, timeout):
                print(f"headless mutter gave no socket {sock} after {timeout:g} s "
                      f"(see {RUN}/compositor.log): falling back to visible mode")
                kill_group("compositor")
                pidfile("compositor").unlink(missing_ok=True)
                wl = None
        xenv = xwayland_env(os.environ, wl)
        geom, seeded = stack_geom(os.environ, wl)  # after a fallback: visible size, no seed
        if seeded:  # the screen minus 20 px each way
            sw, sh = parse_geom(geom)
            seed = (sw - 20, sh - 20)
        spawn("xwayland", ["Xwayland", DISPLAY, "-geometry", geom, "-noreset"], xenv, fds)
        if fd is not None:
            os.close(fd)
        wait_for(x_socket_dir() / f"X{DISPLAY.lstrip(':')}", 10)
    if alive("app"):
        stop(["app"])
    # The app writes its preferences under $RUN/config, never the user's own (#332).
    (RUN / "config").mkdir(exist_ok=True)
    if seed:
        seed_main_window(RUN / "config" / "preferences.json", *seed)
    spawn("app", [str(APP), *args], app_env(os.environ, DISPLAY, RUN / "config"))
    time.sleep(10)  # the first wgpu/llvmpipe render is slow
    print("app:", "alive" if alive("app") else "DEAD (see app.log)")
    focus()


def kill_group(name, grace=None):
    """SIGTERM the process group started under `name`, SIGKILL it after the grace."""
    grace = float(os.environ.get("SF_STOP_GRACE", "3")) if grace is None else grace
    pid = read_pid(name)
    if pid is None:
        return
    try:
        # start_new_session made the pid its own group leader; a stale pid names no group.
        os.killpg(pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        return
    end = time.time() + grace
    while time.time() < end:
        try:
            os.killpg(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.1)
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def stop(args=()):
    names = ["app"] if args else ["app", "xwayland", "compositor"]
    for name in names:
        kill_group(name)
        pidfile(name).unlink(missing_ok=True)


def xconn():
    from Xlib import display
    return display.Display(DISPLAY)


# --- Gestures: a pure planner of events, a thin executor -------------------

MODS = {"ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L"}


def parse_mods(names):
    out = []
    for m in names:
        if m.lower() not in MODS:
            sys.exit(f"unknown modifier: {m} (ctrl, shift, alt)")
        out.append(MODS[m.lower()])
    return out


# --- Waiting for the picture (#677): frames, not a clock ----------------------
# A gesture ends, and `ss` captures, when the app's picture has settled. The wait is
# a pure loop over injected callables (tested with a fake clock); `Clock` adapts it to
# X: DAMAGE on the root reports every frame the app draws, an Expose sent to the app
# window forces one more repaint without touching the pointer.
SETTLE_MIN_FRAMES = int(os.environ.get("SF_SETTLE_FRAMES", "3"))  # frames drawn after the input
SETTLE_QUIET = float(os.environ.get("SF_SETTLE_QUIET", "0.25"))    # the app draws nothing for this long (< 0.5 s: cursor blink)
SETTLE_CAP = float(os.environ.get("SF_SETTLE_CAP", "10"))         # give up after this long (slow debug app under load)
SETTLE_GAP = float(os.environ.get("SF_SETTLE_GAP", "0.06"))       # idle time between the two grabs
HOLD = float(os.environ.get("SF_SETTLE_HOLD", "0.6"))             # `ss` never grabs sooner after the last input


class AppGone(Exception):
    """The app window no longer exists (the gesture closed the app)."""


def settle_loop(count, pump, grab, now, cap, quiet, gap, min_frames, credit=0):
    """Returns the settled picture (bytes). Callables: count(t) waits t seconds and returns the
    frames the app drew meanwhile (t = 0: only the frames already queued); pump() forces one
    frame and returns how many frames it saw; grab() returns the picture; now() is the clock.
    Settled = min_frames frames drawn after the call (`credit` frames the caller already saw after
    its input count; a forced frame counts too, its Expose being queued behind the input), then
    the app draws nothing for `quiet`, then picture A and picture B, taken around one forced frame and
    `gap` of idle, are identical and that frame was seen. At `cap`: one warning on stderr and
    the last picture. The app gone: the picture as it is."""
    end = now() + cap
    count(0)  # frames queued before the call may predate the input: not counted
    seen = credit
    attempt = 0
    try:
        while seen < min_frames and now() < end:
            got = count(0.15)
            if not got:
                got = pump()
            seen += got
        if seen < min_frames:
            return _unsettled(grab, cap)
        while True:
            still = False
            # A slow grab makes A..B as long as the gap between two cursor blinks, and each retry
            # would start at the same phase: shift the start of every retry a little.
            count(0.05 * (attempt % 8))
            attempt += 1
            while count(quiet):
                if now() >= end:
                    still = True
                    break
            a = grab()
            forced = pump()
            count(gap)
            b = grab()
            if a == b and forced and not still:
                return b
            if now() >= end:
                return _unsettled(lambda: b, cap)
    except AppGone:
        return grab()


def _unsettled(grab, cap):
    print("warning: picture not settled after %g s (the app keeps drawing or does not answer)" % cap,
          file=sys.stderr)
    return grab()


def hold_wait(last, now, hold):
    """Seconds still to wait so that `hold` seconds passed since `last` (None = no stamp)."""
    return 0.0 if last is None else max(0.0, hold - (now - last))


def mark_input():
    (RUN / "last-input").write_text(repr(time.time()))


def hold(sleep=time.sleep, now=time.time):
    """The app's own delayed repaints (a tooltip, the busy indicator) come 0.5 s after the last
    input: a capture never starts sooner than HOLD after the last stamped gesture."""
    try:
        last = float((RUN / "last-input").read_text())
    except Exception:
        last = None
    wait = hold_wait(last, now(), HOLD)
    if wait > 0:
        sleep(wait)


def walk_windows(w):
    for c in w.query_tree().children:
        yield c
        yield from walk_windows(c)


def find_app_window(d):
    """The app's window (the first with a name or a class), or None."""
    for w in walk_windows(d.screen().root):
        try:
            if w.get_wm_name() or w.get_wm_class():
                return w
        except Exception:
            pass
    return None


def check_pixel_format(depth, bpp, little_endian):
    """The capture is encoded as BGRA 8 bits: refuse any other screen format."""
    if depth not in (24, 32) or bpp != 32 or not little_endian:
        sys.exit("driver: the X screen is depth %d, %d bits per pixel, %s-endian: "
                 "only 24/32 bit little-endian pixels are supported"
                 % (depth, bpp, "little" if little_endian else "big"))


class Clock:
    def __init__(self, d):
        try:
            from Xlib.ext import damage
        except ImportError:
            import Xlib
            sys.exit("driver: python-xlib %s has no DAMAGE extension: install python-xlib >= 0.33"
                     % ".".join(str(v) for v in Xlib.__version__))
        import select
        self.d, self.select = d, select.select
        if not d.has_extension("DAMAGE"):
            sys.exit("driver: the X server has no DAMAGE extension")
        d.damage_query_version()
        self.root = d.screen().root
        self.geo = self.root.get_geometry()
        bpp = next((f.bits_per_pixel for f in d.display.info.pixmap_formats
                    if f.depth == self.geo.depth), 0)
        check_pixel_format(self.geo.depth, bpp, d.display.info.image_byte_order == 0)
        self.dmg = self.root.damage_create(damage.DamageReportRawRectangles)
        self.event = d.extension_event.DamageNotify
        self.win = None
        d.sync()

    def count(self, timeout):
        """Waits `timeout` seconds; returns the frames (damage reports) drawn meanwhile."""
        n, end = 0, time.monotonic() + timeout
        while True:
            while self.d.pending_events():
                if self.d.next_event().type == self.event:
                    n += 1
            left = end - time.monotonic()
            if left <= 0 or not self.select([self.d.display.socket], [], [], left)[0]:
                return n

    def frames(self, n=2, timeout=0.5):
        """Waits for n frames, at most `timeout` seconds; returns how many came."""
        got, end = 0, time.monotonic() + timeout
        while got < n and time.monotonic() < end:
            got += self.count(min(0.01, max(0.0, end - time.monotonic())))
        return got

    def pump(self):
        """One frame forced by an Expose sent to the app window: the pointer, the hover and the
        focus stay as they are. The input injected before it is queued ahead of it."""
        from Xlib import X, error, protocol
        try:
            if self.win is None:
                self.win = find_app_window(self.d)
            if self.win is None:
                raise AppGone()
            g = self.win.get_geometry()
            self.win.send_event(protocol.event.Expose(window=self.win, x=0, y=0, width=g.width,
                                                      height=g.height, count=0),
                                event_mask=X.ExposureMask)
            self.d.sync()
        except (error.BadWindow, error.BadDrawable, error.ConnectionClosedError):
            raise AppGone()  # any other X error is a real one and propagates
        return self.frames(1)

    def grab(self):
        from Xlib import X
        return self.root.get_image(0, 0, self.geo.width, self.geo.height, X.ZPixmap, 0xFFFFFFFF).data

    def settle(self, min_frames=None):
        """The settled picture; the frames drawn since the last input count as seen.
        Sound only because the frame queue is drained before every injected input (execute,
        key, type): crediting those frames and counting the forced one would otherwise accept
        a stale picture. Any new way to inject input must drain first."""
        credit = self.count(0)
        return settle_loop(self.count, self.pump, self.grab, time.monotonic, SETTLE_CAP,
                           SETTLE_QUIET, SETTLE_GAP,
                           SETTLE_MIN_FRAMES if min_frames is None else min_frames, credit)


def hover_events(x, y):
    # egui must see the hover one frame BEFORE the click: a frame is awaited after each move.
    return [("move", x, y), ("frame",), ("move", x + 1, y), ("frame",), ("move", x, y), ("frame",)]


def plan_click(x, y, how="left"):
    x, y = int(x), int(y)
    *mods, kind = how.split("+")
    if kind not in ("left", "right", "double"):
        sys.exit(f"unknown click: {how} ([mods+]left|right|double)")
    mods = parse_mods(mods)
    btn = 3 if kind == "right" else 1
    ev = hover_events(x, y)
    ev += [("keydown", m) for m in mods]
    for _ in range(2 if kind == "double" else 1):
        ev += [("btndown", btn), ("sleep", 0.05), ("btnup", btn), ("sleep", 0.08)]
    ev += [("keyup", m) for m in reversed(mods)]
    ev.append(("settle",))
    return ev


def plan_drag(x1, y1, x2, y2, mods=(), steps=30):
    """Model: scripts/perf/drag.py (hover, press, 0.3 s, steps every 20 ms, wait, release)."""
    x1, y1, x2, y2 = int(x1), int(y1), int(x2), int(y2)
    mods = parse_mods(mods)
    ev = hover_events(x1, y1)
    ev += [("keydown", m) for m in mods]
    ev += [("btndown", 1), ("frame",)]
    for i in range(1, steps + 1):
        ev += [("move", x1 + (x2 - x1) * i // steps, y1 + (y2 - y1) * i // steps),
               ("sleep", 0.02)]
    ev += [("frame",), ("btnup", 1)]
    ev += [("keyup", m) for m in reversed(mods)]
    ev.append(("settle",))
    return ev


def plan_move(x0, y0, x, y, steps=40):
    """A glide like a hand's (#787): egui keeps a submenu open only while the pointer moves
    towards it, so a rest on another entry of the parent menu closes it. No wait on the way."""
    x0, y0, x, y = int(x0), int(y0), int(x), int(y)
    ev = []
    for i in range(1, steps + 1):
        ev += [("move", x0 + (x - x0) * i // steps, y0 + (y - y0) * i // steps), ("sleep", 0.008)]
    ev.append(("settle",))
    return ev


def execute(events):
    from Xlib import X, XK
    from Xlib.ext import xtest
    d = xconn()
    clock = Clock(d)
    code = lambda m: d.keysym_to_keycode(XK.string_to_keysym(m))
    for e in events:
        if e[0] == "sleep":
            time.sleep(e[1]); continue
        if e[0] == "frame":
            clock.frames(2, 0.5); continue
        if e[0] == "settle":
            mark_input(); clock.settle(); continue
        clock.count(0)  # frames drawn before this input prove nothing about it
        if e[0] == "move":
            xtest.fake_input(d, X.MotionNotify, x=e[1], y=e[2])
        elif e[0] == "btndown":
            xtest.fake_input(d, X.ButtonPress, e[1])
        elif e[0] == "btnup":
            xtest.fake_input(d, X.ButtonRelease, e[1])
        elif e[0] == "keydown":
            xtest.fake_input(d, X.KeyPress, code(e[1]))
        elif e[0] == "keyup":
            xtest.fake_input(d, X.KeyRelease, code(e[1]))
        d.sync()


def click(x, y, how="left"):
    execute(plan_click(x, y, how))


def drag(x1, y1, x2, y2, mods=()):
    execute(plan_drag(x1, y1, x2, y2, mods))


def move(x, y):
    here = xconn().screen().root.query_pointer()
    execute(plan_move(here.root_x, here.root_y, x, y))


def press(d, keysym_name, mods=()):
    from Xlib import X, XK
    from Xlib.ext import xtest
    ks = XK.string_to_keysym(keysym_name)
    if ks == 0:
        sys.exit(f"unknown key: {keysym_name}")
    code = d.keysym_to_keycode(ks)
    # Shift needed if the keysym is in the 2nd column of the keyboard table
    # (capitals, '_', '#', '(' ...).
    shift = d.keycode_to_keysym(code, 0) != ks and d.keycode_to_keysym(code, 1) == ks
    modcodes = [d.keysym_to_keycode(XK.string_to_keysym(m)) for m in mods]
    if shift:
        modcodes.append(d.keysym_to_keycode(XK.string_to_keysym("Shift_L")))
    for m in modcodes:
        xtest.fake_input(d, X.KeyPress, m)
    xtest.fake_input(d, X.KeyPress, code); d.sync(); time.sleep(0.04)
    xtest.fake_input(d, X.KeyRelease, code)
    for m in reversed(modcodes):
        xtest.fake_input(d, X.KeyRelease, m)
    d.sync(); time.sleep(0.12)


def focus():
    """Without a window manager, nobody gives keyboard focus."""
    from Xlib import X
    d = xconn()
    w = find_app_window(d)
    if w is None:
        sys.exit("app window not found")
    w.map(); w.set_input_focus(X.RevertToParent, X.CurrentTime)
    d.sync()


def key(names):
    d = xconn()
    clock = Clock(d)
    for n in names:
        parts = n.split("+")
        clock.count(0)
        press(d, parts[-1], [MODS[m.lower()] for m in parts[:-1]])
    mark_input(); clock.settle()


def type_text(text):
    d = xconn()
    names = {" ": "space", ".": "period", ",": "comma", "-": "minus", "_": "underscore",
             "=": "equal", "(": "parenleft", ")": "parenright", "\n": "Return", "/": "slash",
             "#": "numbersign", '"': "quotedbl", ":": "colon", "[": "bracketleft",
             "]": "bracketright", "!": "exclam", "*": "asterisk", "$": "dollar", "^": "asciicircum"}
    clock = Clock(d)
    for c in text:
        clock.count(0)
        press(d, names.get(c, c))
    mark_input(); clock.settle()


def parse_geom(text):
    """'WxH' -> (w, h)."""
    m = re.fullmatch(r"(\d+)x(\d+)", text)
    return (int(m.group(1)), int(m.group(2))) if m else None


def parse_ss(argv, geom=None):
    """Arguments after `ss` -> (path, crop, maxw); crop is (w, h, x, y) or None. Exit 2 with a message when bad."""
    sw, sh = parse_geom(geom or GEOM) or (1400, 900)

    def bad(msg):
        print("ss: " + msg, file=sys.stderr)
        raise SystemExit(2)

    path, crop, maxw, i = None, None, None, 0
    while i < len(argv):
        a = argv[i]
        if a == "--crop" or a == "--max-width":
            if i + 1 >= len(argv):
                bad(a + " needs a value")
            v = argv[i + 1]
            i += 2
            if a == "--crop":
                m = re.fullmatch(r"(\d+)x(\d+)\+(\d+)\+(\d+)", v)
                if not m:
                    bad("--crop needs WxH+X+Y with an offset, got %r" % v)
                w, h, x, y = (int(g) for g in m.groups())
                if w <= 0 or h <= 0 or x + w > sw or y + h > sh:
                    bad("--crop %s is outside the %dx%d screen" % (v, sw, sh))
                crop = (w, h, x, y)
            else:
                if not re.fullmatch(r"\d+", v) or int(v) <= 0:
                    bad("--max-width needs a positive number, got %r" % v)
                maxw = int(v)
        elif a.startswith("-"):
            bad("unknown option %r" % a)
        elif path is None:
            path = a
            i += 1
        else:
            bad("one file only, got %r too" % a)
    if path is None:
        bad("usage: ss FILE.png [--crop WxH+X+Y] [--max-width N]")
    return path, crop, maxw


def raw_argv(geom, crop, maxw, path):
    """The ImageMagick command that encodes the raw BGRA capture (read on stdin) of a geom = (w, h)
    screen into `path`, cropping and shrinking on the way."""
    argv = ["magick", "-size", "%dx%d" % geom, "-depth", "8", "bgra:-", "-alpha", "off"]
    if crop is not None:
        argv += ["-crop", "%dx%d+%d+%d" % crop, "+repage"]
    if maxw is not None:
        argv += ["-resize", "%dx>" % maxw]
    return argv + [path]


def ss(argv):
    clock = Clock(xconn())
    path, crop, maxw = parse_ss(argv, "%dx%d" % (clock.geo.width, clock.geo.height))
    hold()
    data = clock.settle(1)  # no input of its own: `hold` covered the app's delayed repaints
    subprocess.run(raw_argv((clock.geo.width, clock.geo.height), crop, maxw, path),
                   input=data, check=True)
    if crop is not None or maxw is not None:
        size = subprocess.run(["magick", "identify", "-format", "%wx%h", path], check=True,
                              capture_output=True, text=True).stdout
        print("%s %s" % (path, size))
    else:
        print(path)


if __name__ == "__main__":
    cmd, *a = sys.argv[1:] or ["-h"]
    if cmd == "start": start(a)
    elif cmd == "stop": stop(a)
    elif cmd == "where": where()
    elif cmd == "ss": ss(a)
    elif cmd == "click": click(a[0], a[1], a[2] if len(a) > 2 else "left")
    elif cmd == "drag": drag(*a[:4], a[4].split("+") if len(a) > 4 else ())
    elif cmd == "move": move(a[0], a[1])
    elif cmd == "key": key(a)
    elif cmd == "focus": focus()
    elif cmd == "type": type_text(" ".join(a))
    else: print(__doc__)
