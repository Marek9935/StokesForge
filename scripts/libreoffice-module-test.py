#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests for integrations/libreoffice/stokesforge_lo.py (#577): pure functions only, no LibreOffice.

Run: python3 scripts/libreoffice-module-test.py
The end-to-end run in a real LibreOffice is a manual harness, not part of CI.
"""
import importlib.util, os, pathlib, shutil, sys, tempfile, threading, unittest

HERE = pathlib.Path(__file__).resolve().parent
MODULE = HERE.parent / "integrations/libreoffice/stokesforge_lo.py"
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("stokesforge_lo", MODULE)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

SIG = bytes.fromhex("D0CF11E0A1B11AE1")


def cfb_like(marker_at):
    """A CFB-looking blob with SFGP at `marker_at` (None: no marker)."""
    b = bytearray(SIG + bytes(2048))
    if marker_at is not None:
        b[marker_at:marker_at + 4] = b"SFGP"
    return bytes(b)


class Recognition(unittest.TestCase):
    def test_object_with_marker_aligned(self):
        self.assertTrue(m.is_stokesforge_object(cfb_like(512)))
        self.assertTrue(m.is_stokesforge_object(cfb_like(64)))

    def test_ole_file_without_marker(self):
        self.assertFalse(m.is_stokesforge_object(cfb_like(None)))

    def test_marker_not_aligned(self):
        self.assertFalse(m.is_stokesforge_object(cfb_like(513)))
        self.assertFalse(m.is_stokesforge_object(cfb_like(100)))

    def test_unaligned_then_aligned(self):
        b = bytearray(cfb_like(100)); b[256:260] = b"SFGP"
        self.assertTrue(m.is_stokesforge_object(bytes(b)))

    def test_picture_and_empty(self):
        self.assertFalse(m.is_stokesforge_object(b"\x89PNG\r\n\x1a\n" + b"SFGP" * 100))
        self.assertFalse(m.is_stokesforge_object(b""))
        self.assertFalse(m.is_stokesforge_object(None))


class Size(unittest.TestCase):
    def test_keeps_width_height_follows(self):
        self.assertEqual(m.frame_size_after_update(10000, 5000, (400.0, 100.0)), (10000, 2500))
        self.assertEqual(m.frame_size_after_update(10000, 5000, (100.0, 200.0)), (10000, 20000))

    def test_no_figure_unchanged(self):
        self.assertEqual(m.frame_size_after_update(10000, 5000, None), (10000, 5000))

    def test_parse(self):
        self.assertEqual(m.parse_size("400 300\n"), (400.0, 300.0))
        self.assertIsNone(m.parse_size("0 5"))
        self.assertIsNone(m.parse_size("abc"))
        self.assertIsNone(m.parse_size("1 2 3"))


class Program(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.exe = self.tmp / "sf-exe"; self.exe.write_text("")

    def which(self, found):
        return lambda name: found.get(name)

    def test_program_txt_first(self):
        (self.tmp / "program.txt").write_text(str(self.exe) + "\n")
        got = m.find_program(str(self.tmp), self.which({"stokesforge": "/bin/a", "stokesforge-app": "/bin/b"}))
        self.assertEqual(got, str(self.exe))

    def test_program_txt_missing_target_falls_through(self):
        (self.tmp / "program.txt").write_text(str(self.tmp / "nothing"))
        self.assertEqual(m.find_program(str(self.tmp), self.which({"stokesforge": "/bin/a"})), "/bin/a")

    def test_stokesforge_before_app(self):
        found = {"stokesforge": "/bin/a", "stokesforge-app": "/bin/b"}
        self.assertEqual(m.find_program(str(self.tmp), self.which(found)), "/bin/a")
        self.assertEqual(m.find_program(str(self.tmp), self.which({"stokesforge-app": "/bin/b"})), "/bin/b")

    def test_none(self):
        self.assertIsNone(m.find_program(str(self.tmp), self.which({})))


class Watching(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def rename_update(self, n):
        t = self.tmp / "update.txt.tmp"; t.write_text(str(n)); os.replace(t, self.tmp / "update.txt")

    def run_watch(self, script):
        """`script` is a list of steps run each time is_running is asked; the program ends after them."""
        calls = []; steps = iter(script)

        def is_running():
            step = next(steps, None)
            if step is None:
                return False
            step()
            return True
        m.watch(str(self.tmp), is_running, lambda: calls.append(1), interval=0)
        return len(calls)

    def test_rename_seen_once(self):
        self.assertEqual(self.run_watch([lambda: self.rename_update(1), lambda: None, lambda: None]), 1)

    def test_no_change_no_update(self):
        self.assertEqual(self.run_watch([lambda: None, lambda: None]), 0)

    def test_two_updates(self):
        self.assertEqual(self.run_watch([lambda: self.rename_update(1), lambda: self.rename_update(2)]), 2)

    def test_last_look_after_the_program_ends(self):
        # the update lands during the last poll of the running program: seen by the final look
        self.assertEqual(self.run_watch([lambda: self.rename_update(1)]), 1)

    def test_object_bin_alone_is_not_the_signal(self):
        self.assertEqual(self.run_watch([lambda: (self.tmp / "object.bin").write_bytes(b"x")]), 0)

    def test_tick_runs_each_turn(self):
        ticks = []; steps = iter([1, 2, 3])
        m.watch(str(self.tmp), lambda: next(steps, None) is not None, lambda: None, lambda: ticks.append(1), interval=0)
        self.assertEqual(len(ticks), 4)


class Misc(unittest.TestCase):
    def test_done_and_exit_messages(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        m.write_done(tmp, "3 ok")
        self.assertEqual(pathlib.Path(tmp, "done.txt").read_text(), "3 ok")
        self.assertEqual([m.exit_message(c) for c in (0, 10, 11)], [None, None, None])
        self.assertEqual(m.exit_message(1), m.CRASHED)
        self.assertEqual(m.exit_message(-9), m.CRASHED)

    def test_wait_answer_after_five_seconds(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        s = m.Session(None, None, None, tmp, None)
        s.pending = ("4", 0.0)  # posted long ago
        s.tick()
        self.assertEqual(pathlib.Path(tmp, "done.txt").read_text(), "4 wait")
        s.answer("4", "ok")
        self.assertEqual(pathlib.Path(tmp, "done.txt").read_text(), "4 ok")
        self.assertIsNone(s.pending)

    def test_gone_file_keeps_folder(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        s = m.Session(None, None, None, tmp, None); s.mark_gone()
        self.assertTrue(pathlib.Path(tmp, "gone").exists() and s.doc_gone)

    def test_update_after_gone_is_refused(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        s = m.Session(None, None, None, tmp, None); s.mark_gone(); s.update("2")
        self.assertEqual(pathlib.Path(tmp, "done.txt").read_text(), "2 failed document closed")

    def test_undo_on_a_gone_shape_does_nothing(self):
        class Gone:
            @property
            def EmbeddedObject(self): raise RuntimeError("disposed")
        class Model:
            def setModified(self, v): raise AssertionError("must not touch the document")
        act = m.UpdateAction(Gone(), Model(), m.State(b"a", None, (1, 2)), m.State(b"b", None, (1, 2)))
        self.assertIsNone(act.undo()); self.assertIsNone(act.redo())
        self.assertEqual(act.getTitle(), "Update Graph")

    def test_undo_error_never_escapes(self):
        class Alive:
            EmbeddedObject = object()
        class Model:
            def setModified(self, v): pass
        act = m.UpdateAction(Alive(), Model(), m.State(b"a", None, (1, 2)), m.State(b"b", None, (1, 2)))
        self.assertIsNone(act.undo())  # apply_state fails (no UNO here): swallowed

    def test_an_unchanged_size_is_written_after_the_picture(self):
        """Impress repaints a new picture only when the size is written again (trial of #577)."""
        calls = []
        class Shape:
            def __setattr__(self, name, value): calls.append(name)
            @property
            def Size(self):
                class S: Width, Height = 100, 50
                return S()
        m.show(Shape(), "picture", (100, 50))
        self.assertEqual(calls, ["Graphic", "Size"])

    def test_same_update_answered_once(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        s = m.Session(None, None, None, tmp, None); s.mark_gone(); s.update("2")
        pathlib.Path(tmp, "done.txt").unlink(); s.update("2")
        self.assertFalse(pathlib.Path(tmp, "done.txt").exists())

    def _closing(self, running, finished):
        class Proc:
            def poll(self): return None if running else 0
        class Toolkit:
            def processEventsToIdle(self): pass
        class SM:
            def createInstanceWithContext(self, name, ctx): return Toolkit()
        class Ctx: ServiceManager = SM()
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        s = m.Session(None, None, None, tmp, Proc())
        if finished: s.watch_done.set()
        old = m.CLOSE_WAIT; m.CLOSE_WAIT = 0.3
        try: s.prepare_close(Ctx())
        finally: m.CLOSE_WAIT = old
        return tmp, s

    def test_close_without_program_asks_nothing(self):
        tmp, s = self._closing(running=False, finished=True)
        self.assertFalse(pathlib.Path(tmp, "finish").exists())

    def test_close_asks_finish_and_returns_when_done(self):
        tmp, s = self._closing(running=True, finished=True)
        self.assertTrue(pathlib.Path(tmp, "finish").exists()); self.assertFalse(s.doc_gone)

    def test_close_gives_up_and_says_gone(self):
        tmp, s = self._closing(running=True, finished=False)
        self.assertTrue(pathlib.Path(tmp, "finish").exists() and pathlib.Path(tmp, "gone").exists() and s.doc_gone)

    def test_finished_txt_is_read_by_the_pure_function(self):
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        self.assertIsNone(m.read_finished(tmp))
        pathlib.Path(tmp, "finished.txt").write_text("refused The graph was deleted.")
        self.assertEqual(m.read_finished(tmp), "The graph was deleted.")
        pathlib.Path(tmp, "finished.txt").write_text("something else")
        self.assertIsNone(m.read_finished(tmp))

    def test_close_stops_waiting_when_finish_is_refused(self):
        class Proc:
            def poll(self): return None
        class Toolkit:
            def processEventsToIdle(self): pass
        class SM:
            def createInstanceWithContext(self, name, ctx): return Toolkit()
        class Ctx: ServiceManager = SM()
        tmp = tempfile.mkdtemp(); self.addCleanup(shutil.rmtree, tmp, True)
        pathlib.Path(tmp, "finished.txt").write_text("refused over the cap")
        s = m.Session(None, None, None, tmp, Proc())
        old = m.CLOSE_WAIT; m.CLOSE_WAIT = 30.0  # would fail the test by waiting
        import time; start = time.time()
        try: s.prepare_close(Ctx())
        finally: m.CLOSE_WAIT = old
        self.assertLess(time.time() - start, 5.0)
        self.assertTrue(pathlib.Path(tmp, "gone").exists() and s.doc_gone)

    def test_handler_that_raises_returns_false(self):
        class Boom:
            @property
            def ClickCount(self):
                raise RuntimeError("boom")
        h = m.Click(None, None, None)
        self.assertIs(h.mousePressed(Boom()), False)

    def test_handler_without_selection_returns_false(self):
        class Ev: ClickCount = 2
        class Ctrl:
            def getSelection(self): return None
        self.assertIs(m.Click(None, Ctrl(), None).mousePressed(Ev()), False)

    def test_single_click_ignored(self):
        class Ev: ClickCount = 1
        self.assertIs(m.Click(None, None, None).mousePressed(Ev()), False)


class SecondDoubleClick(unittest.TestCase):
    """A second double-click on an open graph: no message, a `raise` that may hold a token."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.saved = (m.activation_token, m.message_box, list(m.SESSIONS))
        self.addCleanup(self.restore)
        self.boxes = []
        m.message_box = lambda *a: self.boxes.append(a)
        shape = object()
        self.shape = shape

        class S:
            folder = self.tmp
            def running(s): return True
        S.shape = shape
        m.SESSIONS[:] = [S()]

    def restore(self):
        m.activation_token, m.message_box = self.saved[0], self.saved[1]
        m.SESSIONS[:] = self.saved[2]

    def test_raise_holds_the_token_and_no_message(self):
        m.activation_token = lambda: "tok-42"
        self.assertTrue(m.start_edit(None, None, None, self.shape))
        self.assertEqual(pathlib.Path(self.tmp, "raise").read_text(), "tok-42")
        self.assertEqual(self.boxes, [], "no message box any more")
        self.assertFalse(pathlib.Path(self.tmp, "raise.tmp").exists(), "renamed, not left")

    def test_raise_without_token_is_empty(self):
        m.activation_token = lambda: ""
        self.assertTrue(m.start_edit(None, None, None, self.shape))
        self.assertEqual(pathlib.Path(self.tmp, "raise").read_text(), "")
        self.assertEqual(self.boxes, [])

    def test_a_failing_token_gives_an_empty_one(self):
        def boom(): raise RuntimeError("no display")
        self.assertEqual(m.activation_token(loaded=boom), "")

    def test_gtk3_absent_asks_nothing(self):
        asked = []
        real = sys.modules.get("gi")
        sys.modules["gi"] = None  # an import would fail loudly: it must not even be tried
        self.addCleanup(lambda: sys.modules.__setitem__("gi", real) if real else sys.modules.pop("gi", None))
        self.assertEqual(m.activation_token(loaded=lambda: asked.append(1) or False), "")
        self.assertEqual(asked, [1])

    def test_gtk3_loaded_is_read_from_the_maps(self):
        maps = pathlib.Path(self.tmp, "maps")
        maps.write_text("7f /usr/lib64/libreoffice/program/libvclplug_gtk3lo.so\n7f /usr/lib64/libgtk-3.so.0\n")
        self.assertTrue(m.gtk3_loaded(str(maps)))
        maps.write_text("7f /usr/lib64/libreoffice/program/libvclplug_gtk4lo.so\n7f /usr/lib64/libgtk-4.so.1\n")
        self.assertFalse(m.gtk3_loaded(str(maps)))
        self.assertFalse(m.gtk3_loaded(str(maps) + ".missing"))


if __name__ == "__main__":
    unittest.main()
