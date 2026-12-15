# SPDX-License-Identifier: GPL-3.0-or-later
# StokesForge, the LibreOffice module (#577).
"""Double-click a StokesForge graph in LibreOffice, edit it in StokesForge, get it back.

Identifier ``org.stokesforge.libreoffice``. This file is the whole module: the pure
functions come first and import without LibreOffice (plain ``python3``); the UNO part
is at the end. Tests: ``python3 scripts/libreoffice-module-test.py``.

Contract with StokesForge (the Rust side follows this text)
-----------------------------------------------------------
* The module recognizes a StokesForge object by its CONTENT only (never by name or
  progId): the stream starts with the Compound File signature D0CF11E0A1B11AE1 and
  contains ``SFGP`` at an offset that is a multiple of 64.
* On a double-click on such an object it makes a private temporary folder (mode 0700),
  writes the object's bytes to ``object.bin`` there and starts, detached, without ever
  blocking the LibreOffice user interface::

      <program> --edit-object <folder>/object.bin --document <document title>

* ``object.bin`` in the folder is only the input, never rewritten. Each time
  StokesForge updates the graph it prepares ``update-N.tmp/`` (``object.bin``,
  ``preview.svg`` and/or ``preview.png``, ``size.txt`` = ``W H`` in points), renames it
  ``update-N/``, then writes ``update.txt`` = ``N`` (temporary file + rename) LAST. The
  module watches ``update.txt`` (inode, mtime or size) from a background thread until
  the program has ended, plus one last look after it ends, and applies the update on
  LibreOffice's main thread, IN PLACE: it overwrites the object's own stream with
  ``update-N/object.bin``, sets the preview (SVG first, else PNG) and marks the
  document modified. The frame keeps its width; its height follows ``size.txt``.
* The module answers in ``done.txt`` (temporary file + rename): ``N ok``,
  ``N failed <cause>``, or ``N wait`` when the main thread has not run the update after
  about 5 s (a dialog is open): StokesForge then restarts its 15 s.
* Exit code of the program: 0 modified, 10 unchanged, 11 object unreadable (StokesForge
  shows the message itself), anything else a crash: the module shows "StokesForge closed
  unexpectedly. The graph in the document keeps its last update."
* Document closed or object gone: the module creates the empty file ``gone`` in the
  folder (and applies nothing more). The folder is deleted only once the program has
  ended and the last update is answered.
* The program is, in order: the first line of ``program.txt`` beside this file (written
  by StokesForge when it builds the .oxt; may be absent), ``stokesforge``, then
  ``stokesforge-app`` found on PATH. If none exists the user gets a message box.
* A second double-click on an object whose program is still running starts nothing: the
  module writes the file ``raise`` in the folder (temp file + rename, so it is never
  half written) and shows no message. The file holds an xdg-activation token, or nothing.
  The token is asked from GTK 3 inside the double-click handler (the click is what makes it
  valid) and only when LibreOffice's GTK 3 interface is already loaded in the process on a
  Wayland display; StokesForge uses it to come to the front. Without a token it asks for
  the front the best it can.
* Objects of 20 to 50 MB work: streams are read and written in chunks.
* On any other object or picture LibreOffice behaves as usual. A handler that fails
  returns False: an exception escaping a handler kills soffice.

Tested in Impress and Draw on Linux, in Impress and Writer on Windows (with the OLE server
registered). Writer on Linux and macOS are UNTESTED.
"""
import collections
import os
import shutil
import subprocess
import tempfile
import threading
import time
import traceback

try:
    import uno
    import unohelper
    from com.sun.star.awt import XCallback, XMouseClickHandler
    from com.sun.star.util import XCloseListener
    from com.sun.star.document import XDocumentEventListener, XUndoAction
    from com.sun.star.task import XJob
    _Base = unohelper.Base
except ImportError:  # plain python3: tests of the pure functions
    uno = unohelper = None

    class _Base:
        pass

    class XCallback:
        pass

    class XMouseClickHandler:
        pass

    class XJob:
        pass

    class XCloseListener:
        pass

    class XUndoAction:
        pass

    class XDocumentEventListener:
        pass

LOG = os.environ.get("SF_LO_LOG")
HERE = os.path.dirname(os.path.abspath(__file__))
CFB_SIGNATURE = bytes.fromhex("D0CF11E0A1B11AE1")
MARKER = b"SFGP"
POLL_SECONDS = 0.3
CLOSE_WAIT = 10.0
CHUNK = 1 << 20
WAIT_AFTER = 5.0  # seconds before answering "N wait"
CRASHED = "StokesForge closed unexpectedly. The graph in the document keeps its last update."
NOT_FOUND = ("StokesForge was not found. Install this module again from StokesForge: "
             "Preferences ▸ Export ▸ Copy Graph.")


def log(*a):
    """Debug log, only when SF_LO_LOG names a file."""
    if LOG:
        try:
            with open(LOG, "a", encoding="utf-8", errors="backslashreplace") as f:
                f.write(" ".join(map(str, a)) + "\n")
        except OSError:
            pass


def is_windows():
    return os.name == "nt"


def retry_held(op, limit=1.0, step=0.02, clock=None, pause=None, windows=None):
    """Runs `op()`. On Windows a file held open by another program (an antivirus, the indexer,
    StokesForge itself) refuses for a moment with PermissionError: try again every `step`
    seconds, for `limit` seconds at most, then log and raise the last refusal. Any other error,
    and any system but Windows, gets one try."""
    clock = clock or time.monotonic
    pause = pause or time.sleep
    if windows is None:
        windows = is_windows()
    started = clock()
    while True:
        try:
            return op()
        except PermissionError as error:
            if not windows:
                raise
            if clock() - started >= limit:
                log("held file, gave up after", limit, "s:", error)
                raise
            pause(step)


def safe(default):
    """Decorator: an exception that escapes a handler kills soffice, so return `default`."""
    def wrap(fn):
        def inner(*args, **kw):
            try:
                return fn(*args, **kw)
            except BaseException:  # noqa: BLE001 - nothing may reach LibreOffice
                log("EXC", fn.__name__, traceback.format_exc())
                return default
        inner.__name__ = fn.__name__
        return inner
    return wrap


# ---- pure functions -------------------------------------------------------------

def is_stokesforge_object(data):
    """True when `data` is a CFB file holding a StokesForge payload (see the docstring)."""
    if not data or data[:8] != CFB_SIGNATURE:
        return False
    at = data.find(MARKER)
    while at >= 0:
        if at % 64 == 0:
            return True
        at = data.find(MARKER, at + 1)
    return False


def parse_size(text):
    """`W H` in points -> (w, h) floats, or None when unusable."""
    try:
        w, h = (float(x) for x in text.split())
    except (ValueError, AttributeError):
        return None
    return (w, h) if w > 0 and h > 0 else None


def frame_size_after_update(width, height, figure):
    """New (width, height) of the frame, same unit as the inputs.

    This rule may still change: today the frame keeps its width and its height follows
    the proportions of the new figure `figure` = (w, h). Without a figure, unchanged.
    """
    if figure is None:
        return width, height
    return width, int(round(width * figure[1] / figure[0]))


def find_program(here=HERE, which=shutil.which, isfile=os.path.isfile):
    """The program to start, or None: program.txt beside the component, `stokesforge`, `stokesforge-app`."""
    saved = os.path.join(here, "program.txt")
    if isfile(saved):
        try:
            with open(saved, encoding="utf-8") as f:
                first = f.readline().strip()
        except OSError:
            first = ""
        if first and isfile(first):
            return first
    for name in ("stokesforge", "stokesforge-app"):
        found = which(name)
        if found:
            return found
    return None


def signature(path):
    """What identifies a version of the file: (inode, mtime, size), None when missing."""
    try:
        st = os.stat(path)
    except OSError:
        return None
    return (st.st_ino, st.st_mtime_ns, st.st_size)


def has_changed(previous, current):
    return current is not None and current != previous


def pick_preview(folder):
    """The preview file to show, SVG first, else PNG, or None."""
    for name in ("preview.svg", "preview.png"):
        p = os.path.join(folder, name)
        if os.path.isfile(p):
            return p
    return None


def read_figure_size(folder):
    try:
        with open(os.path.join(folder, "size.txt"), encoding="utf-8") as f:
            return parse_size(f.read())
    except OSError:
        return None


def read_update_number(folder):
    def read():
        with open(os.path.join(folder, "update.txt"), encoding="utf-8") as f:
            return f.read().strip()
    try:
        return retry_held(read)
    except OSError:
        return "?"


def write_done(folder, text):
    """done.txt by temporary file + rename."""
    tmp = os.path.join(folder, "done.txt.tmp")
    def put():
        with open(tmp, "w", encoding="utf-8") as f:
            f.write(text)
        os.replace(tmp, os.path.join(folder, "done.txt"))
    try:
        retry_held(put)
    except OSError:
        pass


def read_finished(folder):
    """The cause when StokesForge could not carry out `finish` (finished.txt = "refused <cause>"),
    else None. StokesForge then keeps its window and the document may close at once."""
    try:
        with open(os.path.join(folder, "finished.txt"), encoding="utf-8") as f:
            text = f.read().strip()
    except OSError:
        return None
    if text.split(None, 1)[:1] != ["refused"]:
        return None
    return text[len("refused"):].strip()


def exit_message(code):
    """Message for the exit code of the program, or None: 0, 10 and 11 need none (11: StokesForge says it)."""
    return None if code in (0, 10, 11) else CRASHED


def watch(folder, is_running, on_change, tick=None, interval=POLL_SECONDS):
    """Calls `on_change()` each time update.txt changes, until the program ended and a
    last look found nothing new. `tick()` runs at each turn. Runs in a thread."""
    path = os.path.join(folder, "update.txt")
    seen = signature(path)
    while True:
        running = is_running()
        now = signature(path)
        if has_changed(seen, now):
            seen = now
            on_change()
        if tick:
            tick()
        if not running:
            return
        time.sleep(interval)


# ---- UNO part ---------------------------------------------------------------------

def read_all(ins):
    ins.seek(0)
    parts = []
    while True:
        n, chunk = ins.readBytes(None, CHUNK)
        if n <= 0:
            return b"".join(parts)
        parts.append(bytes(chunk))


def object_of(shape):
    """The embedded object of a shape; it may be None on the first access."""
    for _ in range(2):
        eo = shape.EmbeddedObject
        if eo is not None:
            return eo
    return None


def selected_object(controller):
    """The selected OLE shape (Draw, Impress) or text embedded object (Writer), else None."""
    sel = controller.getSelection()
    if sel is None:
        return None
    if sel.supportsService("com.sun.star.text.TextEmbeddedObject"):  # Writer: tested on Windows, untested elsewhere
        return sel
    if not hasattr(sel, "getCount") or sel.getCount() != 1:
        return None
    shape = sel.getByIndex(0)
    return shape if shape.supportsService("com.sun.star.drawing.OLE2Shape") else None


def get_size(shape):
    try:
        s = shape.Size
        return s.Width, s.Height
    except AttributeError:
        return shape.Width, shape.Height  # Writer


def set_size(shape, width, height):
    try:
        s = shape.Size
        s.Width, s.Height = width, height
        shape.Size = s
    except AttributeError:
        shape.Width, shape.Height = width, height


def is_writer(shape):
    return shape.supportsService("com.sun.star.text.TextEmbeddedObject")


def graphic_of(shape):
    """The picture of the object. Writer refuses to read `Graphic` (it only takes it) and gives the
    picture as `ReplacementGraphic` (measured, LibreOffice 26.8)."""
    return shape.ReplacementGraphic if is_writer(shape) else shape.Graphic


def settle(eo):
    """On Windows, Writer keeps the OLE server of the object running to draw it, with the old graph
    in its memory: put the object back to rest before its stream is rewritten. An object being
    edited through OLE (state 2 and above) is left alone."""
    if getattr(eo, "CurrentState", 0) == 1:
        eo.changeState(0)


class State:
    """What an update changes in the shape: the object's bytes, its preview, its size."""
    def __init__(self, data, graphic, size):
        self.data, self.graphic, self.size = data, graphic, size


def capture(shape):
    eo = object_of(shape)
    return State(read_all(eo.getStream().getInputStream()), graphic_of(shape), get_size(shape))


def write_object(shape, data):
    """Overwrites the object's own stream with `data`, in place, in chunks."""
    eo = object_of(shape)
    if eo is None:
        raise RuntimeError("object gone")
    settle(eo)
    stream = eo.getStream()
    out = stream.getOutputStream()
    out.truncate()
    if hasattr(out, "seek"):
        out.seek(0)
    else:
        stream.getInputStream().seek(0)
    view = memoryview(data)
    for at in range(0, len(data), CHUNK):
        out.writeBytes(uno.ByteSequence(bytes(view[at:at + CHUNK])))
    out.flush()


def show(shape, graphic, size):
    """Puts the picture and the size of the object. The size is always written, even unchanged:
    Impress does not repaint a new picture by itself, only a size (measured, LibreOffice 26.8)."""
    if graphic is not None:
        shape.Graphic = graphic
    set_size(shape, *size)


def repaint(shape, model):
    """Writer does not repaint a new picture whose size did not change (the old one stays on screen until
    the page scrolls: measured, LibreOffice 26.8): redraw the window of the document."""
    if not is_writer(shape):
        return
    try:
        window = model.getCurrentController().getFrame().getComponentWindow()
        window.invalidate(1 | 8)  # com.sun.star.awt.InvalidateStyle CHILDREN | UPDATE
    except BaseException:  # noqa: BLE001 - only the display is late, the update counts
        log("no repaint", traceback.format_exc())


def apply_state(shape, state):
    write_object(shape, state.data)
    show(shape, state.graphic, state.size)


def hold_undo(model):
    """Stops the document from recording its own undo steps while an update is applied (Writer adds one
    for the size) and returns what starts it again."""
    try:
        manager = model.getUndoManager()
        manager.lock()
        return manager.unlock
    except BaseException:  # noqa: BLE001 - no undo manager: the update still counts
        return lambda: None


class UpdateAction(_Base, XUndoAction):
    """LibreOffice's Ctrl+Z / Ctrl+Y of one update: puts the previous / new state back into
    the same shape, and does nothing when the shape is gone."""
    Title = "Update Graph"

    def __init__(self, shape, model, before, after):
        self.shape, self.model, self.before, self.after = shape, model, before, after

    def getTitle(self):
        return self.Title

    def _put(self, state):
        if not object_alive(self.shape):
            return
        apply_state(self.shape, state)
        repaint(self.shape, self.model)
        self.model.setModified(True)

    @safe(None)
    def undo(self):
        self._put(self.before)

    @safe(None)
    def redo(self):
        self._put(self.after)


class Main(_Base, XCallback):
    """Runs functions posted from other threads on LibreOffice's main thread, in order."""
    def __init__(self, ctx):
        self.ctx = ctx
        self.queue = collections.deque()

    def post(self, fn):
        self.queue.append(fn)
        cb = self.ctx.ServiceManager.createInstanceWithContext("com.sun.star.awt.AsyncCallback", self.ctx)
        cb.addCallback(self, None)

    @safe(None)
    def notify(self, data):
        fn = self.queue.popleft()
        fn()


class Session:
    """One running StokesForge edit: the folder, the shape, the program."""
    def __init__(self, ctx, ctrl, shape, folder, proc):
        self.ctx, self.ctrl, self.shape, self.folder, self.proc = ctx, ctrl, shape, folder, proc
        self.lock = threading.Lock()
        self.pending = None     # (N, time posted) of an update not yet applied
        self.doc_gone = False
        self.watch_done = threading.Event()
        self.handled = set()    # numbers already applied and answered

    def running(self):
        return self.proc.poll() is None

    def delete_folder(self):
        shutil.rmtree(self.folder, ignore_errors=True)

    def mark_gone(self):
        self.doc_gone = True
        try:
            open(os.path.join(self.folder, "gone"), "w").close()
        except OSError:
            pass

    # background thread
    def posted(self, main):
        """update.txt changed: queue the update, remember it for the wait answer."""
        number = read_update_number(self.folder)
        with self.lock:
            self.pending = (number, time.time())
        main.post(lambda: self.update(number))

    def tick(self):
        with self.lock:
            if self.pending and time.time() - self.pending[1] > WAIT_AFTER:
                write_done(self.folder, self.pending[0] + " wait")
                self.pending = (self.pending[0], time.time())

    # main thread
    def prepare_close(self, ctx):
        """The document is about to close: ask StokesForge to finish, apply its last update,
        wait at most CLOSE_WAIT seconds while LibreOffice keeps processing events."""
        if self.doc_gone or not self.running():
            return
        try:
            open(os.path.join(self.folder, "finish"), "w").close()
        except OSError:
            return
        toolkit = ctx.ServiceManager.createInstanceWithContext("com.sun.star.awt.Toolkit", ctx)
        end = time.time() + CLOSE_WAIT
        while time.time() < end:
            toolkit.processEventsToIdle()
            with self.lock:
                todo = self.pending
            if todo:
                self.update(todo[0])  # directly: posted callbacks do not run in this loop
            if self.watch_done.is_set() and todo is None:
                return
            cause = read_finished(self.folder)
            if cause is not None and todo is None:
                log("close: StokesForge refused to finish:", cause)
                self.mark_gone()  # it keeps its window; the document closes with the last graph accepted
                return
            time.sleep(0.05)
        log("close: StokesForge did not finish in time")
        self.mark_gone()

    def answer(self, number, text):
        with self.lock:
            self.pending = None
            write_done(self.folder, "%s %s" % (number, text))

    def update(self, number):
        if number in self.handled:
            return
        self.handled.add(number)
        try:
            if self.doc_gone:
                return self.answer(number, "failed document closed")
            with open(os.path.join(self.folder, "update-%s" % number, "object.bin"), "rb") as f:
                data = f.read()
            if not is_stokesforge_object(data):
                return self.answer(number, "failed not a StokesForge object")
            model = self.ctrl.getModel()
            before = capture(self.shape)
            sub = os.path.join(self.folder, "update-%s" % number)
            preview = pick_preview(sub)
            graphic = before.graphic
            if preview:
                gp = self.ctx.ServiceManager.createInstanceWithContext("com.sun.star.graphic.GraphicProvider", self.ctx)
                p = uno.createUnoStruct("com.sun.star.beans.PropertyValue")
                p.Name, p.Value = "URL", uno.systemPathToFileUrl(preview)
                graphic = gp.queryGraphic((p,))
            w, h = get_size(self.shape)
            release_undo = hold_undo(model)
            try:
                write_object(self.shape, data)
                show(self.shape, graphic, frame_size_after_update(w, h, read_figure_size(sub)))
            finally:
                release_undo()
            repaint(self.shape, model)
            model.setModified(True)
            try:
                model.getUndoManager().addUndoAction(UpdateAction(
                    self.shape, model, before, State(data, graphic, get_size(self.shape))))
            except BaseException:  # noqa: BLE001 - no undo manager: the update still counts
                log("no undo action", traceback.format_exc())
            self.answer(number, "ok")
            shutil.rmtree(sub, ignore_errors=True)
            log("updated", number, len(data))
        except BaseException as e:  # noqa: BLE001 - document or shape gone, or any failure
            log("update failed", traceback.format_exc())
            if not object_alive(self.shape):
                self.mark_gone()
                return self.answer(number, "failed document closed")
            self.answer(number, "failed " + (str(e).replace("\n", " ")[:200] or type(e).__name__))


def object_alive(shape):
    try:
        return object_of(shape) is not None
    except BaseException:  # noqa: BLE001
        return False


SESSIONS = []


class CloseEvents(_Base, XDocumentEventListener):
    """Asks StokesForge to finish before the document closes (before LibreOffice's own prompt)."""
    def __init__(self, ctx, session):
        self.ctx, self.session = ctx, session

    @safe(None)
    def documentEventOccured(self, event):
        log("event", event.EventName)
        if event.EventName in CLOSE_EVENTS:
            self.session.prepare_close(self.ctx)

    @safe(None)
    def disposing(self, source):
        pass


CLOSE_EVENTS = ("OnPrepareViewClosing",)


class ModelGone(_Base, XCloseListener):
    """The document is closed: tell StokesForge through the `gone` file."""
    def __init__(self, session):
        self.session = session

    @safe(None)
    def queryClosing(self, source, ownership):
        return None

    @safe(None)
    def notifyClosing(self, source):
        self.session.mark_gone()

    @safe(None)
    def disposing(self, source):
        self.session.mark_gone()


def gtk3_loaded(maps_path="/proc/self/maps"):
    """True when LibreOffice's GTK 3 interface lives in this process: importing Gdk 3 into a
    process that runs the GTK 4 or Qt interface could crash soffice."""
    try:
        with open(maps_path) as f:
            text = f.read()
    except OSError:
        return False
    return "libvclplug_gtk3" in text and "libgtk-3" in text


def activation_token(loaded=gtk3_loaded):
    """An xdg-activation token from GTK 3's launch context, or "". Never raises."""
    try:
        if not loaded():
            return ""
        import gi
        gi.require_version("Gdk", "3.0")
        from gi.repository import Gdk, Gio
        display = Gdk.Display.get_default()
        if display is None or "Wayland" not in type(display).__name__:
            return ""
        context = display.get_app_launch_context()
        info = Gio.AppInfo.create_from_commandline("stokesforge", "StokesForge", Gio.AppInfoCreateFlags.NONE)
        token = context.get_startup_notify_id(info, [])
        return token if isinstance(token, str) else ""
    except BaseException:  # noqa: BLE001
        return ""


def write_raise(folder, token):
    """Writes ``raise`` (the token, maybe empty) whole: temp file then rename."""
    tmp = os.path.join(folder, "raise.tmp")

    def put():
        with open(tmp, "w", encoding="utf-8") as f:
            f.write(token or "")
        os.replace(tmp, os.path.join(folder, "raise"))
    try:
        retry_held(put)
    except OSError:
        pass


def start_edit(ctx, ctrl, main, shape):
    """Starts StokesForge on `shape`. Returns True when the double-click is handled."""
    for s in list(SESSIONS):
        if not s.running():
            SESSIONS.remove(s)
        elif s.shape == shape:
            write_raise(s.folder, activation_token())
            return True
    eo = object_of(shape)
    if eo is None or not hasattr(eo, "getStream"):
        return False
    data = read_all(eo.getStream().getInputStream())
    if not is_stokesforge_object(data):
        return False
    program = find_program()
    if program is None:
        message_box(ctx, ctrl, NOT_FOUND)
        return True
    folder = tempfile.mkdtemp(prefix="stokesforge-")  # mode 0700
    with open(os.path.join(folder, "object.bin"), "wb") as f:
        view = memoryview(data)
        for at in range(0, len(data), CHUNK):
            f.write(view[at:at + CHUNK])
    try:
        title = ctrl.getModel().getTitle()
    except BaseException:  # noqa: BLE001
        title = ""
    argv = [program, "--edit-object", os.path.join(folder, "object.bin"), "--document", title]
    kw = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    if os.name == "posix":
        kw["start_new_session"] = True
    else:
        kw["creationflags"] = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    try:
        proc = subprocess.Popen(argv, **kw)
    except OSError:
        shutil.rmtree(folder, ignore_errors=True)
        message_box(ctx, ctrl, NOT_FOUND)
        return True
    session = Session(ctx, ctrl, shape, folder, proc)
    SESSIONS.append(session)
    try:
        ctrl.getModel().addDocumentEventListener(CloseEvents(ctx, session))
    except BaseException:  # noqa: BLE001
        log("no document event listener", traceback.format_exc())
    try:
        ctrl.getModel().addCloseListener(ModelGone(session))
    except BaseException:  # noqa: BLE001
        log("no close listener", traceback.format_exc())
    log("started", argv)

    def background():
        try:
            watch(folder, session.running, lambda: session.posted(main), session.tick)
        finally:
            session.watch_done.set()
            msg = exit_message(proc.poll())
            if msg and not session.doc_gone:
                main.post(lambda: message_box(ctx, ctrl, msg))
            main.post(session.delete_folder)  # after the last update: callbacks run in order

    threading.Thread(target=background, daemon=True).start()
    return True


def message_box(ctx, ctrl, text):
    try:
        toolkit = ctx.ServiceManager.createInstanceWithContext("com.sun.star.awt.Toolkit", ctx)
        parent = ctrl.getFrame().getContainerWindow()
        box = toolkit.createMessageBox(parent, uno.Enum("com.sun.star.awt.MessageBoxType", "INFOBOX"), 1, "StokesForge", text)
        box.execute()
    except BaseException:  # noqa: BLE001
        log("message box failed", traceback.format_exc())


class Click(_Base, XMouseClickHandler):
    """One handler per controller."""
    def __init__(self, ctx, ctrl, main, on_dispose=None):
        self.ctx, self.ctrl, self.main, self.on_dispose = ctx, ctrl, main, on_dispose

    @safe(False)
    def mousePressed(self, ev):
        if ev.ClickCount != 2:
            return False
        shape = selected_object(self.ctrl)
        if shape is None:
            return False
        return bool(start_edit(self.ctx, self.ctrl, self.main, shape))

    @safe(False)
    def mouseReleased(self, ev):
        return False

    @safe(None)
    def disposing(self, source):
        for s in SESSIONS:
            if s.ctrl == self.ctrl:
                s.mark_gone()  # document closed: the program notices, the folder stays until it ends
        if self.on_dispose:
            self.on_dispose(self)


HANDLED = []  # (controller, handler)


def _forget(handler):
    HANDLED[:] = [(c, h) for c, h in HANDLED if h is not handler]


class Job(_Base, XJob):
    def __init__(self, ctx):
        self.ctx = ctx
        self.main = Main(ctx)

    @safe(None)
    def execute(self, args):
        env = {}
        for a in args:
            if a.Name == "Environment":
                for e in a.Value:
                    env[e.Name] = e.Value
        model = env.get("Model")
        ctrl = model.getCurrentController() if model is not None else None
        if ctrl is None or not hasattr(ctrl, "addMouseClickHandler"):
            return None
        if any(c == ctrl for c, _ in HANDLED):
            return None
        handler = Click(self.ctx, ctrl, self.main, _forget)
        HANDLED.append((ctrl, handler))
        ctrl.addMouseClickHandler(handler)
        log("handler on", env.get("EventName"))
        return None


if unohelper is not None:
    g_ImplementationHelper = unohelper.ImplementationHelper()
    g_ImplementationHelper.addImplementation(Job, "org.stokesforge.DoubleClick", ("com.sun.star.task.Job",))
