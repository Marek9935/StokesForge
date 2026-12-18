"""The script runner process (#639), started by the host as
``<python> -I -B -X utf8 <runtime>/pyst/_runner.py``.

It speaks protocol 1 (``_protocol.py``) on the channel it was given as stdin and
stdout, and runs the Python the user typed in the console or wrote in a file.
Order of start, which matters:

1. **Before importing anything else**, the channel is moved to private
   non-inheritable descriptors; fd 0 points at the null device and fd 1 at fd 2.
   A C ``printf`` or an ``os.write(1, ...)`` of a script then lands on the error
   output of the process (the log, or the terminal of the CLI) and cannot
   corrupt a frame.
2. Hello, then the loop: one ``run`` at a time on the **main thread**.

What it keeps from one run to the next (the console):

- the **namespace** of text runs: a variable set by one run is visible to the
  next. A file run gets a fresh namespace.

What each run does:

- ``sys.stdout`` and ``sys.stderr`` are replaced (once) by relays that write to a
  per-run buffer while the main thread runs a script and to the real output
  otherwise; the buffers travel back in ``done``;
- ``SystemExit`` is a normal end for ``exit()``, ``exit(0)``, ``sys.exit(None)``
  and an error for any other code (decision V2 of #552);
- the interruption is armed once the script is about to start and disarmed
  before its result is formatted (see ``_client.Link``).

A **reader thread** owns the channel input. It hands replies and runs to the
main thread, serves ``interrupt`` itself (the main thread may be inside a
script), and ends the process with ``os._exit`` the moment the host goes away,
even while a script loops. The host also guarantees the death of the process
(``launch.rs``: ``PR_SET_PDEATHSIG`` on Linux, a job object on Windows).
"""

import os
import sys


def _take_channel():
    """Moves the channel away from fd 0 and 1; returns ``(input, output)`` fds."""
    if sys.platform == "win32":
        import msvcrt

        channel_in = os.dup(0)
        channel_out = os.dup(1)
        msvcrt.setmode(channel_in, os.O_BINARY)
        msvcrt.setmode(channel_out, os.O_BINARY)
    else:
        # `os.dup` gives non-inheritable descriptors: a grandchild never sees them.
        channel_in = os.dup(0)
        channel_out = os.dup(1)
    null = os.open(os.devnull, os.O_RDWR)
    os.dup2(null, 0)
    os.dup2(2, 1)
    os.close(null)
    return channel_in, channel_out


def _pad(data):
    """Bytes padded with zeros to a whole number of float64 (the block unit)."""
    return data + b"\0" * (-len(data) % 8)


class _Relay:
    """``sys.stdout`` / ``sys.stderr`` while a script may run.

    Writes of the main thread go to the buffer of the current run while one is
    open; every other write (another thread, or no run) goes to the real stream,
    which is the error output of the process.
    """

    def __init__(self, real, runner, name):
        self._real = real
        self._runner = runner
        self._name = name
        self.encoding = "utf-8"
        self.errors = "replace"

    def _buffer(self):
        import threading

        parts = self._runner.capture.get(self._name)
        if parts is not None and threading.current_thread() is threading.main_thread():
            return parts
        return None

    def write(self, text):
        if not isinstance(text, str):
            raise TypeError("write() argument must be str, not %s" % type(text).__name__)
        parts = self._buffer()
        if parts is None:
            return self._real.write(text)
        parts.append(text)
        return len(text)

    def writelines(self, lines):
        for line in lines:
            self.write(line)

    def flush(self):
        if self._buffer() is None:
            self._real.flush()

    def isatty(self):
        return False

    def writable(self):
        return True

    def __getattr__(self, name):
        return getattr(self._real, name)


class Runner:
    def __init__(self, protocol, client, inp, out):
        self.protocol = protocol
        self.client = client
        self.inp = inp
        self.link = client.Link(protocol, out)
        client.bind(self.link)
        #: Buffers of the run in progress: ``{"out": [...], "err": [...]}``, or empty.
        self.capture = {}
        self.console = None
        self.helper = None

    # -- reader thread --------------------------------------------------------

    def start_reader(self):
        import threading

        thread = threading.Thread(target=self._read, name="stokesforge-reader", daemon=True)
        thread.start()

    def _read(self):
        protocol = self.protocol
        while True:
            try:
                header, block = protocol.read_frame(self.inp)
            except (protocol.Eof, OSError, ValueError):
                os._exit(0)
            except protocol.ProtocolError as err:
                sys.__stderr__.write("protocol error from the host: %s\n" % (err,))
                os._exit(2)
            kind = header.get("type")
            if kind == "interrupt":
                generation = header.get("generation")
                if isinstance(generation, int):
                    self.link.interrupt(generation)
            elif kind == "shutdown":
                os._exit(0)
            else:
                self.link.inbox.put((header, block))

    # -- main thread ----------------------------------------------------------

    def serve(self):
        import builtins

        protocol = self.protocol
        link = self.link
        sys.stdout = _Relay(sys.stdout, self, "out")
        sys.stderr = _Relay(sys.stderr, self, "err")
        # Imported now, once: never under an interruption.
        import traceback  # noqa: F401
        import types  # noqa: F401

        import pyst

        self.pyst = pyst
        self.console = {
            "__name__": "__main__",
            "__builtins__": builtins,
            "pyst": pyst,
        }
        self.start_reader()
        link.send(protocol.child_hello([]))
        header, _ = link.inbox.get()
        if header.get("type") != "hello":
            os._exit(1)
        if header.get("protocol") != protocol.PROTOCOL:
            link.send(
                protocol.error_message(
                    "protocol_mismatch",
                    "protocol version %r against ours %d"
                    % (header.get("protocol"), protocol.PROTOCOL),
                )
            )
            os._exit(1)
        while True:
            header, block = link.inbox.get()
            kind = header.get("type")
            if kind == "run":
                self.run(header, block)
            elif kind != "reply":
                # A ``reply`` here is the late answer to a call a Stop cut
                # short (the interruption landed between the write and the
                # read): nobody waits for it.
                os._exit(2)

    def run(self, header, block):
        import builtins
        import traceback

        link = self.link
        data = block[: header.get("len", 0)]
        generation = header["generation"]
        is_file = header.get("source") == "file"
        path = header.get("path")
        error = None
        files = None
        state = None
        environment = None
        namespace = self.console
        self.capture = {"out": [], "err": []}
        if is_file:
            try:
                files = self._files()
                absolute = os.path.abspath(path)
                state, module = files.enter(os.path.dirname(absolute), absolute, builtins, self.pyst)
                environment = (state, os.path.dirname(absolute))
                namespace = module.__dict__
            except BaseException as failure:
                error = self._format(traceback, failure, skip=False)
        raised = None
        if error is None:
            link.arm(generation)
            try:
                try:
                    link.send({"type": "started", "generation": generation})
                    if is_file:
                        code = compile(data, absolute, "exec", 0, True)
                    else:
                        text = data.decode("utf-8", "replace")
                        if "\0" in text:
                            raise ValueError("the script source contains a null byte")
                        code = compile(text, "<string>", "exec")
                    exec(code, namespace)
                finally:
                    link.disarm()
            except BaseException as failure:
                raised = failure
            # A second exception may have been armed before `disarm` completed.
            link.disarm()
            if raised is not None and not self._clean_exit(raised):
                error = self._format(traceback, raised, skip=True)
        interrupted = link.was_interrupted()
        out = "".join(self.capture.get("out", ()))
        err = "".join(self.capture.get("err", ()))
        self.capture = {}
        if environment is not None:
            try:
                files.leave(*environment)
            except BaseException as failure:
                err += self._format(traceback, failure, skip=False)
        self._done(generation, out, err, error, interrupted)

    @staticmethod
    def _clean_exit(failure):
        """``exit()``, ``exit(0)`` and ``sys.exit(None)`` end a script normally."""
        if not isinstance(failure, SystemExit):
            return False
        code = failure.code
        return code is None or (isinstance(code, int) and code == 0)

    @staticmethod
    def _format(traceback, failure, skip):
        """The exception with its full traceback; ``skip`` drops the runner's own frame."""
        trace = failure.__traceback__
        if skip and trace is not None:
            trace = trace.tb_next
        return "".join(traceback.format_exception(type(failure), failure, trace))

    def _files(self):
        if self.helper is None:
            from pyst import _files

            self.helper = _files
        return self.helper

    def _done(self, generation, out, err, error, interrupted):
        texts = [out.encode("utf-8", "replace"), err.encode("utf-8", "replace")]
        if error is not None:
            texts.append(error.encode("utf-8", "replace"))
        header = {
            "type": "done",
            "generation": generation,
            "stdout_len": len(texts[0]),
            "stderr_len": len(texts[1]),
            "has_error": error is not None,
            "error_len": len(texts[2]) if error is not None else 0,
            "interrupted": interrupted,
        }
        try:
            self.link.send(header, _pad(b"".join(texts)))
        except ValueError:
            message = "the output of the script is too large for the channel to the host"
            text = message.encode("utf-8")
            header.update(
                stdout_len=0, stderr_len=0, has_error=True, error_len=len(text), interrupted=interrupted
            )
            self.link.send(header, _pad(text))


def main():
    channel_in, channel_out = _take_channel()
    # The error output is a log or a terminal: UTF-8, line by line.
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
        except (AttributeError, ValueError):
            pass
    package_parent = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    sys.dont_write_bytecode = True
    # Stays on `sys.path`: a script file may `import pyst` itself.
    sys.path.insert(0, package_parent)
    from pyst import _client, _protocol

    _protocol.check_little_endian()
    out = open(channel_out, "wb", buffering=0)
    inp = open(channel_in, "rb")
    Runner(_protocol, _client, inp, out).serve()


if __name__ == "__main__":
    main()
