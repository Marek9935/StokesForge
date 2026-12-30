#!/usr/bin/env python3
"""Tests for .claude/skills/run-stokesforge/driver.py: no display, no Xlib, stdlib only.

Run: python3 scripts/driver-test.py
Fake compositors and apps are plain `sleep` processes; the X and reservation folders
are redirected to a temporary folder through the SF_X_*/SF_RESERVE_DIR seams.
"""
import contextlib, importlib.util, io, json, os, pathlib, signal, subprocess, sys, tempfile, threading, time, unittest, warnings
warnings.simplefilter("ignore", ResourceWarning)

HERE = pathlib.Path(__file__).resolve().parent
DRIVER = HERE.parent / ".claude/skills/run-stokesforge/driver.py"


def load(env):
    """Imports a fresh copy of the driver under the given environment."""
    for k in ("SF_RUN_DIR", "SF_DISPLAY", "SF_VISIBLE", "SF_X_SOCKET_DIR", "SF_X_LOCK_DIR",
              "SF_RESERVE_DIR", "SF_STOP_GRACE", "SF_SETTLE_FRAMES", "SF_SETTLE_QUIET", "SF_SETTLE_CAP",
              "SF_SETTLE_GAP", "SF_SETTLE_HOLD"):
        os.environ.pop(k, None)
    os.environ.update(env)
    spec = importlib.util.spec_from_file_location("driver_under_test", DRIVER)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class Base(unittest.TestCase):
    def setUp(self):
        self._env = dict(os.environ)
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.xs, self.xl, self.res, self.run = (self.tmp / d for d in ("xs", "xl", "res", "run"))
        for d in (self.xs, self.xl, self.run):
            d.mkdir()
        self.env = {"SF_RUN_DIR": str(self.run), "SF_X_SOCKET_DIR": str(self.xs),
                    "SF_X_LOCK_DIR": str(self.xl), "SF_RESERVE_DIR": str(self.res)}
        self.pids = []

    def tearDown(self):
        for p in self.pids:
            try:
                os.killpg(p, signal.SIGKILL)
            except OSError:
                pass
        os.environ.clear()
        os.environ.update(self._env)

    def child_env(self):
        return dict(os.environ, **self.env)

    def holder(self):
        """A process that reserves a display, prints its number, and holds it until stdin closes."""
        code = (f"import importlib.util,sys;s=importlib.util.spec_from_file_location('d',{str(DRIVER)!r});"
                "m=importlib.util.module_from_spec(s);s.loader.exec_module(m);"
                "n,fd=m.reserve_display();print(n,flush=True);sys.stdin.read()")
        p = subprocess.Popen([sys.executable, "-I", "-c", code], stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE, text=True, env=self.child_env())
        n = int(p.stdout.readline())
        return p, n

    def detached(self, mod, name, argv, env=None):
        """Starts a fake process through the driver from a short-lived parent, so it is
        reparented (no zombie) like the real ones; returns its pid."""
        code = (f"import importlib.util;s=importlib.util.spec_from_file_location('d',{str(DRIVER)!r});"
                "m=importlib.util.module_from_spec(s);s.loader.exec_module(m);"
                f"m.RUN.mkdir(parents=True,exist_ok=True);m.spawn({name!r},{argv!r})")
        subprocess.run([sys.executable, "-I", "-c", code], env=self.child_env(), check=True)
        pid = int((self.run / f"{name}.pid").read_text())
        self.pids.append(pid)
        return pid


def gone(pid):
    try:
        os.kill(pid, 0)
        return False
    except ProcessLookupError:
        return True


def wait_gone(pid, t=5):
    end = time.time() + t
    while time.time() < end:
        if gone(pid):
            return True
        time.sleep(0.05)
    return gone(pid)


class Reservation(Base):
    def test_threads_get_distinct_numbers(self):
        d = load(self.env)
        got, lock = [], threading.Lock()
        def work():
            n, fd = d.reserve_display()
            with lock:
                got.append(n)
        ts = [threading.Thread(target=work) for _ in range(8)]
        [t.start() for t in ts]; [t.join() for t in ts]
        self.assertEqual(sorted(got), list(range(99, 107)))

    def test_processes_get_distinct_numbers(self):
        hs = [self.holder() for _ in range(4)]
        try:
            self.assertEqual(sorted(n for _, n in hs), [99, 100, 101, 102])
        finally:
            for p, _ in hs:
                p.stdin.close(); p.wait()

    def test_existing_x_socket_or_lock_is_skipped(self):
        d = load(self.env)
        (self.xs / "X99").touch()
        self.assertEqual(d.reserve_display()[0], 100)
        (self.xl / ".X101-lock").touch()
        self.assertEqual(d.reserve_display()[0], 102)

    def test_driver_never_creates_the_x_lock(self):
        d = load(self.env)
        d.reserve_display()
        self.assertEqual(list(self.xl.iterdir()), [])

    def test_killed_holder_frees_the_number(self):
        p, n = self.holder()
        self.assertEqual(n, 99)
        p.kill(); p.wait()
        d = load(self.env)
        self.assertEqual(d.reserve_display()[0], 99)

    def test_where_reserves_nothing(self):
        env = dict(self.child_env())
        subprocess.run([sys.executable, "-I", str(DRIVER), "where"], env=env, check=True,
                       capture_output=True)
        self.assertFalse(self.res.exists() and any(self.res.iterdir()))

    def test_import_reserves_nothing(self):
        load(self.env)
        self.assertFalse(self.res.exists())

    def test_sf_display_is_used_and_reserves_nothing(self):
        d = load(dict(self.env, SF_DISPLAY=":123"))
        self.assertEqual(d.current_display(), ":123")
        self.assertFalse(self.res.exists() and any(self.res.iterdir()))


class Mode(Base):
    def test_mode_clauses(self):
        d = load(self.env)
        both = lambda n: "/x/" + n
        self.assertEqual(d.choose_mode({}, both), "invisible")
        self.assertEqual(d.choose_mode({}, lambda n: None if n == "mutter" else "/x"), "visible")
        self.assertEqual(d.choose_mode({}, lambda n: None if n == "dbus-run-session" else "/x"), "visible")
        self.assertEqual(d.choose_mode({"SF_VISIBLE": "1"}, both), "visible")

    def test_where_prints_mode(self):
        out = subprocess.run([sys.executable, "-I", str(DRIVER), "where"], env=self.child_env(),
                             check=True, capture_output=True, text=True).stdout
        self.assertRegex(out, r"mode=(visible|invisible)")

    def test_environments(self):
        d = load(self.env)
        base = {"WAYLAND_DISPLAY": "wayland-0", "PATH": "/bin"}
        self.assertEqual(d.xwayland_env(base, "sf-99")["WAYLAND_DISPLAY"], "sf-99")
        self.assertEqual(d.xwayland_env(base, None)["WAYLAND_DISPLAY"], "wayland-0")
        self.assertNotIn("WAYLAND_DISPLAY", d.app_env(base, ":99", "/c"))
        self.assertEqual(d.app_env(base, ":99", "/c")["DISPLAY"], ":99")
        self.assertEqual(d.wayland_name(":100"), "sf-100")
        self.assertEqual(d.compositor_argv("sf-9")[:2], ["dbus-run-session", "--"])


class Stop(Base):
    def test_stop_leaves_nothing_child_included(self):
        d = load(self.env)
        marker = self.tmp / "child-got-term"
        grandchild = (f"import signal,sys,time;"
                      f"signal.signal(signal.SIGTERM,lambda *a:(open({str(marker)!r},'w').close(),sys.exit(0)));"
                      "time.sleep(300)")
        comp = self.detached(d, "compositor", ["sh", "-c", f"python3 -c \"{grandchild}\" & wait"])
        xw = self.detached(d, "xwayland", ["sleep", "300"])
        app = self.detached(d, "app", ["sleep", "300"])
        time.sleep(0.8)
        d.stop([])
        for pid in [comp, xw, app]:
            self.assertTrue(wait_gone(pid), pid)
        time.sleep(0.3)
        self.assertTrue(marker.exists(), "the compositor's child did not get SIGTERM")

    def test_term_ignoring_process_is_killed_after_the_grace(self):
        d = load(dict(self.env, SF_STOP_GRACE="0.5"))
        pid = self.detached(d, "app", ["sh", "-c", "trap '' TERM; while :; do sleep 1; done"])
        time.sleep(0.3)
        d.stop([])
        self.assertTrue(wait_gone(pid))

    def test_stop_app_keeps_compositor_and_xwayland(self):
        d = load(self.env)
        comp = self.detached(d, "compositor", ["sleep", "300"])
        xw = self.detached(d, "xwayland", ["sleep", "300"])
        app = self.detached(d, "app", ["sleep", "300"])
        d.stop(["app"])
        self.assertTrue(wait_gone(app))
        self.assertFalse(gone(comp)); self.assertFalse(gone(xw))
        # and the CLI dispatch passes the argument
        out = subprocess.run([sys.executable, "-I", str(DRIVER), "stop", "app"], env=self.child_env())
        self.assertFalse(gone(comp)); self.assertFalse(gone(xw))

    def test_stop_twice_and_pidfiles_removed(self):
        d = load(self.env)
        self.detached(d, "app", ["sleep", "300"])
        d.stop([]); d.stop([])
        for n in ("app", "xwayland", "compositor"):
            self.assertFalse((self.run / f"{n}.pid").exists())

    def test_stale_pid_is_not_killed(self):
        d = load(self.env)
        other = subprocess.Popen(["sleep", "300"])  # same process group as the test: pid != pgid
        self.pids_other = other
        (self.run / "app.pid").write_text(str(other.pid))
        d.stop([])
        time.sleep(0.2)
        self.assertIsNone(other.poll())
        other.kill(); other.wait()
        (self.run / "app.pid").write_text("999999")
        d.stop([])  # no error


class Gestures(Base):
    def setUp(self):
        super().setUp()
        self.d = load(self.env)

    def kinds(self, ev):
        return [e[0] for e in ev if e[0] not in ("sleep", "frame", "settle")]

    def test_plain_clicks_unchanged(self):
        for how, btn, n in (("left", 1, 1), ("right", 3, 1), ("double", 1, 2)):
            ev = self.d.plan_click(10, 20, how)
            self.assertEqual([e for e in ev if e[0] == "btndown"], [("btndown", btn)] * n)
            self.assertEqual(self.kinds(ev).count("btnup"), n)
            self.assertFalse([e for e in ev if e[0].startswith("key")])
            self.assertEqual(self.kinds(ev)[:3], ["move"] * 3)

    def test_shift_click_wraps_the_button(self):
        ev = self.d.plan_click(10, 20, "shift+left")
        k = self.kinds(ev)
        self.assertEqual(k[3:], ["keydown", "btndown", "btnup", "keyup"])
        self.assertEqual(ev[[e[0] for e in ev].index("keydown")], ("keydown", "Shift_L"))

    def test_two_modifiers_release_in_reverse(self):
        ev = [e for e in self.d.plan_click(1, 1, "shift+ctrl+left") if e[0].startswith("key")]
        self.assertEqual(ev, [("keydown", "Shift_L"), ("keydown", "Control_L"),
                              ("keyup", "Control_L"), ("keyup", "Shift_L")])

    def test_unknown_modifier_refused(self):
        with self.assertRaises(SystemExit):
            self.d.plan_click(1, 1, "meta+left")
        with self.assertRaises(SystemExit):
            self.d.plan_drag(1, 1, 5, 5, ["meta"])

    def test_drag_order(self):
        ev = self.d.plan_drag(100, 100, 200, 160, ["shift"])
        k = self.kinds(ev)
        self.assertEqual(k[:3], ["move"] * 3)               # hover before press
        self.assertLess(max(i for i, e in enumerate(ev) if e[0] == "move" and e[1:] == (100, 100)),
                        [e[0] for e in ev].index("btndown"))
        down = [e[0] for e in ev].index("btndown")
        up = [e[0] for e in ev].index("btnup")
        moves = [e for e in ev[down:up] if e[0] == "move"]
        self.assertGreaterEqual(len(moves), 10)
        self.assertEqual(moves[-1], ("move", 200, 160))
        self.assertEqual(k[-2:], ["btnup", "keyup"])         # release last
        self.assertLess([e[0] for e in ev].index("keydown"), down)

    def long_sleeps(self, ev):
        return [e for e in ev if e[0] == "sleep" and e[1] >= 0.3]

    def test_click_plans_wait_for_frames_not_for_a_clock(self):
        for how in ("left", "right", "double", "shift+left"):
            ev = self.d.plan_click(10, 20, how)
            self.assertEqual(self.long_sleeps(ev), [], how)
            self.assertEqual(ev[-1], ("settle",))
            # a frame event right after each of the three hover moves, before the press
            down = [e[0] for e in ev].index("btndown")
            head = ev[:down]
            self.assertEqual([e[0] for e in head[:6]], ["move", "frame"] * 3)

    def test_move_glides_without_a_pause(self):
        ev = self.d.plan_move(480, 412, 697, 456)
        moves = [e[1:] for e in ev if e[0] == "move"]
        self.assertGreaterEqual(len(moves), 20)
        self.assertEqual(moves[-1], (697, 456))
        self.assertEqual(moves, sorted(moves))                     # straight on, never back
        self.assertEqual(ev[-1], ("settle",))
        self.assertEqual({e[0] for e in ev[:-1]}, {"move", "sleep"})  # no wait on the way
        self.assertLessEqual(max(e[1] for e in ev if e[0] == "sleep"), 0.02)

    def test_drag_plan_waits_for_frames_only_after_the_press(self):
        ev = self.d.plan_drag(100, 100, 200, 160)
        self.assertEqual(self.long_sleeps(ev), [])
        down = [e[0] for e in ev].index("btndown")
        self.assertEqual(ev[down + 1], ("frame",))  # a frame wait is the press-and-hold (live: moves windows and handles)
        self.assertEqual([e[0] for e in ev[:6]], ["move", "frame"] * 3)
        self.assertEqual(ev[-1], ("settle",))
        self.assertIn(("frame",), ev[down:])


class FakeWorld:
    """A fake clock, a fake app and a fake screen for settle_loop. Time only moves when the
    loop waits (count, pump); `frames` are the times the app draws, `changes` the times the
    picture changes. A call counter raises if a broken loop never ends."""

    def __init__(self, frames=(), changes=(), queued=(), forced_frame=True, limit=20000, grab_cost=0.0):
        self.grab_cost = grab_cost
        self.t, self.last = 0.0, -1e9
        self.frames = sorted(list(frames) + list(queued))
        self.changes = sorted(changes)
        self.forced_frame, self.calls, self.limit = forced_frame, 0, limit
        self.pumps = 0

    def tick(self):
        self.calls += 1
        if self.calls > self.limit:
            raise AssertionError("runaway loop")

    def _take(self):
        n = sum(1 for f in self.frames if self.last < f <= self.t + 1e-9)
        self.last = self.t + 1e-9
        return n

    def now(self):
        self.tick()
        return self.t

    def count(self, timeout):
        self.tick()
        self.t += timeout
        return self._take()

    def pump(self):
        self.tick()
        self.pumps += 1
        if self.forced_frame:
            self.frames.append(self.t + 0.005)
        self.t += 0.01
        return self._take()

    def grab(self):
        self.tick()
        pic = b"pic%d" % sum(1 for c in self.changes if c <= self.t + 1e-9)
        self.t += self.grab_cost  # the picture is taken at the start, the transfer takes time
        return pic

    def run(self, d, cap=10.0, quiet=0.3, gap=0.06, min_frames=3, credit=0):
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            pic = d.settle_loop(self.count, self.pump, self.grab, self.now, cap, quiet, gap, min_frames, credit)
        return pic, err.getvalue()


class Settle(Base):
    """settle_loop (#677): the wait for the app's picture, with a fake clock and fake frames."""

    def setUp(self):
        super().setUp()
        self.d = load(self.env)

    def test_old_picture_twice_is_not_settled_before_the_app_drew(self):
        # the app answers after 0.2 s: until then two grabs of the OLD picture are identical
        w = FakeWorld(frames=(0.2, 0.25, 0.3), changes=(0.2,))
        pic, err = w.run(self.d, quiet=0.1)
        self.assertEqual((pic, err), (b"pic1", ""))

    def test_frames_queued_before_the_call_do_not_count(self):
        w = FakeWorld(frames=(0.5, 0.55, 0.6), changes=(0.5,), queued=(-0.3, -0.2, -0.1))
        pic, err = w.run(self.d, quiet=0.1)
        self.assertEqual((pic, err), (b"pic1", ""))

    def test_frames_the_gesture_already_drew_count_as_seen(self):
        # the picture changed before the call (the gesture drew 3 frames, already counted)
        w = FakeWorld(changes=(-0.1,))
        pic, err = w.run(self.d, quiet=0.1, credit=3)
        self.assertEqual((pic, err), (b"pic1", ""))
        self.assertLess(w.t, 0.3)
        # without the credit the loop waits for the frames: it pumps, then ends at the cap
        w = FakeWorld(changes=(-0.1,), forced_frame=False)
        pic, err = w.run(self.d, cap=1.0, quiet=0.1, credit=0)
        self.assertIn("not settled", err)

    def test_forced_frame_must_be_seen_between_the_grabs(self):
        w = FakeWorld(forced_frame=False)
        pic, err = w.run(self.d, cap=1.0, quiet=0.1, min_frames=0)
        self.assertEqual(pic, b"pic0")
        self.assertIn("picture not settled after 1 s", err)
        self.assertGreaterEqual(w.t, 1.0)

    def test_repaints_every_100_ms_for_a_second_then_idle_gives_the_final_picture(self):
        ticks = [round(0.1 * i, 1) for i in range(1, 11)]
        w = FakeWorld(frames=ticks, changes=ticks)
        pic, err = w.run(self.d)
        self.assertEqual((pic, err), (b"pic10", ""))

    def test_blinking_every_500_ms_settles_before_the_cap(self):
        blinks = [0.5 * i for i in range(1, 400)]
        w = FakeWorld(frames=blinks, changes=blinks)
        pic, err = w.run(self.d)
        self.assertEqual(err, "")
        self.assertLess(w.t, 10.0)

    def test_blinking_with_slow_grabs_does_not_lock_on_one_phase(self):
        blinks = [0.5 * i for i in range(1, 400)]
        w = FakeWorld(frames=blinks, changes=blinks, grab_cost=0.15)
        pic, err = w.run(self.d, quiet=self.d.SETTLE_QUIET, gap=self.d.SETTLE_GAP)
        self.assertEqual(err, "")
        self.assertLess(w.t, 9.0)

    def test_busy_loop_with_jitter_gives_the_final_picture(self):
        # the app repaints about every 100 ms (+-40 ms) until 1 s, then its picture changes
        ticks = [0.1, 0.2, 0.3, 0.47, 0.57, 0.7, 0.8, 0.9, 1.0]  # one late poll: a 170 ms gap
        w = FakeWorld(frames=ticks, changes=[1.0])
        pic, err = w.run(self.d, quiet=self.d.SETTLE_QUIET, gap=self.d.SETTLE_GAP)
        self.assertEqual((pic, err), (b"pic1", ""))

    def test_endless_change_returns_at_the_cap_with_a_warning_and_the_last_picture(self):
        ticks = [0.05 * i for i in range(1, 1000)]
        w = FakeWorld(frames=ticks, changes=ticks)
        pic, err = w.run(self.d, cap=2.0)
        self.assertEqual(err.count("warning: picture not settled after 2 s"), 1)
        self.assertEqual(pic, b"pic%d" % sum(1 for c in ticks if c <= w.t + 1e-9))
        self.assertLess(w.t, 2.5)

    def test_app_gone_returns_the_picture_without_a_traceback(self):
        w = FakeWorld()
        def gone():
            raise self.d.AppGone()
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            pic = self.d.settle_loop(w.count, gone, w.grab, w.now, 10, 0.3, 0.06, 3)
        self.assertEqual((pic, err.getvalue()), (b"pic0", ""))

    def test_constants_read_their_environment_variables(self):
        d = load(dict(self.env, SF_SETTLE_FRAMES="5", SF_SETTLE_QUIET="0.2", SF_SETTLE_CAP="7",
                      SF_SETTLE_GAP="0.1", SF_SETTLE_HOLD="1.5"))
        self.assertEqual((d.SETTLE_MIN_FRAMES, d.SETTLE_QUIET, d.SETTLE_CAP, d.SETTLE_GAP, d.HOLD),
                         (5, 0.2, 7.0, 0.1, 1.5))
        d = load(self.env)
        self.assertEqual((d.SETTLE_MIN_FRAMES, d.SETTLE_QUIET, d.SETTLE_CAP, d.HOLD), (3, 0.25, 10.0, 0.6))


class Hold(Base):
    def setUp(self):
        super().setUp()
        self.d = load(self.env)
        self.slept = []

    def hold_at(self, stamp, now=1000.0):
        if stamp is not None:
            (self.run / "last-input").write_text(stamp)
        self.slept.clear()
        self.d.hold(sleep=self.slept.append, now=lambda: now)
        return self.slept

    def test_waits_for_the_rest_of_the_hold(self):
        (waited,) = self.hold_at(repr(999.8))
        self.assertAlmostEqual(waited, 0.4)

    def test_no_wait_without_a_usable_stamp(self):
        self.assertEqual(self.hold_at(None), [])           # missing
        self.assertEqual(self.hold_at("not a number"), [])  # unreadable
        self.assertEqual(self.hold_at(repr(990.0)), [])     # old

    def test_crop_is_checked_against_the_real_screen(self):
        d = load(self.env)
        self.assertEqual(d.parse_ss(["a.png", "--crop", "100x100+1700+1000"], "1920x1200")[1], (100, 100, 1700, 1000))
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            d.parse_ss(["a.png", "--crop", "100x100+1700+1000"], "1400x900")

    def test_pixel_format_is_checked(self):
        self.d.check_pixel_format(24, 32, True)
        self.d.check_pixel_format(32, 32, True)
        for args in ((16, 16, True), (24, 24, True), (24, 32, False)):
            with self.assertRaises(SystemExit) as cm:
                self.d.check_pixel_format(*args)
            self.assertIn("little-endian", str(cm.exception))


class Geometry(Base):
    def test_geometry_choice(self):
        d = load(self.env)
        self.assertEqual(d.choose_geom({}, "invisible"), ("1920x1200", True))
        self.assertEqual(d.choose_geom({}, "visible"), ("1400x900", False))
        self.assertEqual(d.choose_geom({"SF_GEOMETRY": "800x600"}, "invisible"), ("800x600", False))
        self.assertEqual(d.choose_geom({"SF_GEOMETRY": "800x600"}, "visible"), ("800x600", False))

    def test_stack_geometry_follows_the_mode_actually_used(self):
        d = load(self.env)
        self.assertEqual(d.stack_geom({}, "sf-99"), ("1920x1200", True))
        self.assertEqual(d.stack_geom({}, None), ("1400x900", False))  # visible, or fallen back
        self.assertEqual(d.stack_geom({"SF_GEOMETRY": "800x600"}, "sf-99"), ("800x600", False))

    def test_seed_main_window(self):
        d = load(self.env)
        f = self.tmp / "p.json"
        want = {"width": 1900, "height": 1180, "maximized": False}
        d.seed_main_window(f, 1900, 1180)                      # missing: created
        self.assertEqual(json.loads(f.read_text()), {"main_window": want})
        f.write_text('{"language": "fr"}')                      # other keys kept
        d.seed_main_window(f, 1900, 1180)
        self.assertEqual(json.loads(f.read_text()), {"language": "fr", "main_window": want})
        for text in ('{"main_window": {"width": 5}}', "{not json", "[1]"):  # left as is
            f.write_text(text)
            d.seed_main_window(f, 1900, 1180)
            self.assertEqual(f.read_text(), text)


class Capture(Base):
    """`ss` options (#517): pure argument parsing and the ImageMagick command."""

    def setUp(self):
        super().setUp()
        self.d = load(dict(self.env, SF_GEOMETRY="1400x900"))

    def test_parse_ss_accepts(self):
        p = self.d.parse_ss
        self.assertEqual(p(["a.png"]), ("a.png", None, None))
        self.assertEqual(p(["a.png", "--crop", "300x200+10+20"]), ("a.png", (300, 200, 10, 20), None))
        self.assertEqual(p(["--max-width", "800", "a.png"]), ("a.png", None, 800))
        self.assertEqual(p(["a.png", "--crop", "1400x900+0+0", "--max-width", "5"]), ("a.png", (1400, 900, 0, 0), 5))

    def test_parse_ss_refuses_with_exit_2(self):
        for argv in (["a.png", "--crop", "300x200"], ["a.png", "--crop", "300x200+1400+0"],
                     ["a.png", "--crop", "300x200+1200+0"], ["a.png", "--crop", "0x200+0+0"],
                     ["a.png", "--max-width", "0"], ["a.png", "--max-width", "-3"], ["a.png", "--max-width", "x"],
                     ["a.png", "--crop"], ["a.png", "--bogus"], [], ["a.png", "b.png"]):
            with self.assertRaises(SystemExit) as cm, contextlib.redirect_stderr(io.StringIO()) as err:
                self.d.parse_ss(argv)
            self.assertEqual(cm.exception.code, 2, argv)
            self.assertIn("ss:", err.getvalue())

    def test_raw_argv(self):
        ra = self.d.raw_argv
        head = ["magick", "-size", "1400x900", "-depth", "8", "bgra:-", "-alpha", "off"]
        self.assertEqual(ra((1400, 900), None, None, "a.png"), head + ["a.png"])
        self.assertEqual(ra((1400, 900), (300, 200, 10, 20), 800, "a.png"),
                         head + ["-crop", "300x200+10+20", "+repage", "-resize", "800x>", "a.png"])
        self.assertEqual(ra((1400, 900), None, 800, "a.png"), head + ["-resize", "800x>", "a.png"])
        self.assertEqual(ra((1400, 900), (1, 2, 3, 4), None, "a.png"),
                         head + ["-crop", "1x2+3+4", "+repage", "a.png"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
