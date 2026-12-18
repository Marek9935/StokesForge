"""The script side of the channel to the host (#639), standard library only.

One :class:`Link` per runner process holds everything the main thread and the
reader thread share: the channel, the inbox of messages the host sent, and the
interruption state. :func:`call` is what every ``pyst`` function goes through:
it refuses to run outside the main thread, writes one ``call`` message and
waits for the matching ``reply``.

Interruption (the child half of Stop, see ``_runner.py``): the reader thread
asks the link to interrupt a run. A run is addressed by its **generation**, a
number the host chose when it sent ``run``; a request for another generation,
or one that arrives while nothing runs, does nothing. The request raises
``KeyboardInterrupt`` in the main thread with ``PyThreadState_SetAsyncExc``,
**except** while the main thread is writing a frame (the *shield*): an
exception in the middle of a frame would leave half a frame in the channel, so
the request waits and is raised right after the write.
"""

import ctypes
import os
import queue
import threading
import warnings

STOP_MESSAGE = "script interrupted at the request of StokesForge"
THREAD_MESSAGE = "the pyst surface can only be used from the StokesForge script thread"


#: The variable that lowers the chunk size, for tests (``wire::CHUNK_VARIABLE``).
CHUNK_VARIABLE = "STOKESFORGE_SCRIPT_CHUNK_F64"


def chunk_bytes():
    """The most bytes of block one frame of a call carries: the frame cap
    (``wire::chunk_f64``), or the smaller value of the test variable."""
    size = 1 << 25
    try:
        size = min(size, max(1, int(os.environ.get(CHUNK_VARIABLE, size))))
    except ValueError:
        pass
    return size * 8


class UnknownPathError(Exception):
    """The given path is malformed, or does not designate any object of the project."""


class BrokenReferenceError(Exception):
    """The handle designates an object absent from the current project."""


class InvalidValueError(Exception):
    """Value refused: wrong type, wrong length, or object of an unexpected kind."""


class ConcurrentWriteError(Exception):
    """The column changed after the script read it: read it again, then write."""


class UnknownThemeError(InvalidValueError):
    """No theme answers to that name."""


#: Reply ``kind`` to exception class. Anything else is a ``RuntimeError``.
_ERRORS = {
    "unknown_path": UnknownPathError,
    "broken_reference": BrokenReferenceError,
    "invalid_value": InvalidValueError,
    "concurrent_write": ConcurrentWriteError,
    "unknown_theme": UnknownThemeError,
    "type": TypeError,
}


class Link:
    """The channel and the interruption state of one runner process."""

    def __init__(self, protocol, out):
        self.protocol = protocol
        self.out = out
        #: Messages from the host that are not an interrupt (replies, runs).
        self.inbox = queue.Queue()
        #: Guards the fields below; never held across I/O.
        self.lock = threading.Lock()
        self.main_ident = threading.get_ident()
        self.running = False
        self.generation = 0
        #: True while the main thread writes a frame.
        self.shield = False
        #: An interrupt arrived while shielded: raise it after the write.
        self.pending = False
        #: An interrupt was accepted for the current run.
        self.interrupted = False
        self.next_id = 0

    # -- writing (main thread) ------------------------------------------------

    def send(self, header, block=b""):
        """Writes one frame, or the several frames of a ``call`` whose block is
        larger than one chunk (every one but the last has ``more``, see
        ``wire.rs``); an interrupt cannot cut the sequence."""
        step = chunk_bytes()
        if header.get("type") != "call" or len(block) <= step:
            frames = [self.protocol.encode_frame(header, block)]
        else:
            frames = None
        with self.lock:
            self.shield = True
        try:
            if frames is not None:
                for frame in frames:
                    self.protocol.write_all(self.out, frame)
            else:
                view = memoryview(block)
                for start in range(0, len(view), step):
                    piece = view[start : start + step]
                    part = dict(header, len=len(piece) // 8)
                    if start + step < len(view):
                        part["more"] = True
                    self.protocol.write_all(self.out, self.protocol.encode_frame(part, piece))
        finally:
            with self.lock:
                self.shield = False
                pending = self.pending
                self.pending = False
        if pending:
            raise KeyboardInterrupt(STOP_MESSAGE)

    # -- interruption ---------------------------------------------------------

    def interrupt(self, generation):
        """Reader thread: interrupts the run of this generation, if it runs."""
        with self.lock:
            if not self.running or generation != self.generation:
                return
            self.interrupted = True
            if self.shield:
                self.pending = True
            else:
                self._fire(ctypes.py_object(KeyboardInterrupt))

    def _fire(self, exception):
        ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(self.main_ident), exception)

    def arm(self, generation):
        """Main thread: a run of this generation now accepts interrupts."""
        with self.lock:
            self.generation = generation
            self.interrupted = False
            self.pending = False
            self.running = True

    def disarm(self):
        """Main thread: no interrupt can be armed anymore, none stays pending.

        Order matters: first ``running`` drops, under the lock the reader also
        takes, so nothing new is armed; then the one that may already be
        pending is removed. A late exception raised inside this code only makes
        the loop go round again.
        """
        while True:
            try:
                with self.lock:
                    self.running = False
                break
            except BaseException:
                continue
        while True:
            try:
                self._fire(None)
                break
            except BaseException:
                continue

    def was_interrupted(self):
        with self.lock:
            return self.interrupted


_link = None


def bind(link):
    """Runner: makes ``link`` the channel of this process."""
    global _link
    _link = link


def call(op, args=None, block=b""):
    """One operation of the host: returns ``(result, block bytes)``.

    Raises the exception the reply names. Only the main thread may call.
    """
    link = _link
    if link is None or threading.current_thread() is not threading.main_thread():
        raise RuntimeError(THREAD_MESSAGE)
    link.next_id += 1
    request = link.next_id
    header = {"type": "call", "id": request, "op": op, "args": {} if args is None else args}
    header["len"] = len(block) // 8
    link.send(header, block)
    parts = []
    while True:
        reply, data = link.inbox.get()
        if reply.get("type") == "reply" and reply.get("id") == request:
            if reply.get("more"):
                parts.append(data)
                continue
            if parts:
                parts.append(data)
                data = b"".join(parts)
            break
    for text in reply.get("warnings") or ():
        warnings.warn(text, stacklevel=3)
    if reply.get("ok"):
        return reply.get("result"), data
    kind = reply.get("kind")
    message = reply.get("message") or ""
    if kind == "type":
        raise TypeError(message)
    if kind == "interrupted":
        raise KeyboardInterrupt(message or STOP_MESSAGE)
    raise _ERRORS.get(kind, RuntimeError)(message)
