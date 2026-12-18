"""The extension process, pure Python (#638).

Started by the host as ``<python> -I -B _child.py <extension file>``; it speaks
protocol 1 (``_protocol.py``) on the channel it was given as stdin and stdout.
Order of start, which matters:

1. **Before importing anything but the standard library**, the channel is
   moved to private non-inheritable descriptors; fd 0 is pointed at the null
   device and fd 1 at fd 2 (the log). A top-level ``print``, a C ``printf`` or
   an ``os.write(1, ...)`` of the extension then lands in the log and cannot
   corrupt a frame. (Windows: the channel is put in binary mode.)
2. numpy is imported, then the extension file is run (its folder first on
   ``sys.path``, no ``__pycache__``). A failure here is an ``error`` without
   request id, then the process ends.
3. Hello, then the frame loop: one tool at a time on the main thread.

A **watcher thread** owns the channel input and ends the process with
``os._exit`` the moment the host goes away, even while a tool loops in Python
code. A tool stuck in C code that never releases the interpreter lock cannot
be reached by any thread: the host guarantees the death of the child itself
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


def _load_protocol():
    """Imports ``_protocol.py`` without running the package ``__init__``."""
    import importlib.util

    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_protocol.py")
    spec = importlib.util.spec_from_file_location("_stokesforge_protocol", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["_stokesforge_protocol"] = module
    spec.loader.exec_module(module)
    return module


def main():
    channel_in, channel_out = _take_channel()
    # The log is a file: say what we write, as UTF-8, line by line.
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
        except (AttributeError, ValueError):
            pass
    protocol = _load_protocol()
    out = open(channel_out, "wb", buffering=0)
    inp = open(channel_in, "rb")

    def fail(kind, message):
        try:
            protocol.write_frame(out, protocol.error_message(kind, message))
        finally:
            os._exit(1)

    import traceback

    path = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else None
    if path is None:
        fail("usage", "the child needs the path of the extension file")
    package_parent = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    sys.dont_write_bytecode = True
    try:
        protocol.check_little_endian()
        sys.path.insert(0, package_parent)
        import numpy as np
    except BaseException:
        text = traceback.format_exc()
        sys.stderr.write(text)
        fail("python_unavailable", text)
    try:
        import stokesforge_extension as api

        tools, ui = _load_extension(api, path)
    except BaseException:
        text = traceback.format_exc()
        sys.stderr.write(text)
        fail("import_error", text)
    # `package_parent` must not shadow the extension's own modules.
    try:
        sys.path.remove(package_parent)
    except ValueError:
        pass
    _serve(protocol, api, np, inp, out, tools, ui)


def _load_extension(api, path):
    """Runs the extension file once: ``(tool names, ui description or None)``."""
    import json
    import types

    folder = os.path.dirname(path)
    sys.path.insert(0, folder)
    sys.argv = [path]
    api._TOOLS.clear()
    api._UI = None
    with open(path, "rb") as handle:
        source = handle.read()
    main_module = types.ModuleType("__main__")
    main_module.__file__ = path
    sys.modules["__main__"] = main_module
    exec(compile(source, path, "exec", 0, True), main_module.__dict__)
    if not api._TOOLS:
        raise RuntimeError("no tool registered: decorate a function with @tool")
    ui = api._UI
    if ui is not None:
        # Checks that the description can be written as JSON (no nan).
        json.dumps(ui, allow_nan=False)
    return list(api._TOOLS), ui


def _start_watcher(protocol, inp, queue):
    import threading

    def watch():
        while True:
            try:
                header, block = protocol.read_frame(inp)
            except (protocol.Eof, OSError):
                os._exit(0)
            except protocol.ProtocolError as err:
                sys.stderr.write("protocol error from the host: %s\n" % (err,))
                os._exit(2)
            queue.put((header, block))
            if header.get("type") == "shutdown":
                return

    thread = threading.Thread(target=watch, name="stokesforge-watcher", daemon=True)
    thread.start()


def _serve(protocol, api, np, inp, out, tools, ui):
    import queue as queue_module
    import traceback

    incoming = queue_module.Queue()
    _start_watcher(protocol, inp, incoming)
    protocol.write_frame(out, protocol.child_hello(tools, ui))
    header, _ = incoming.get()
    if header.get("type") != "hello":
        os._exit(1)
    if header.get("protocol") != protocol.PROTOCOL:
        protocol.write_frame(
            out,
            protocol.error_message(
                "protocol_mismatch",
                "protocol version %r against ours %d"
                % (header.get("protocol"), protocol.PROTOCOL),
            ),
        )
        os._exit(1)
    columns = {}
    while True:
        header, block = incoming.get()
        kind = header.get("type")
        if kind == "shutdown":
            os._exit(0)
        if kind == "columns":
            if header.get("len") != len(block) // 8:
                os._exit(2)
            # A read-only view of immutable bytes: `a[0] = 1` raises ValueError.
            columns[header["slot"]] = np.frombuffer(block, dtype="<f8")
        elif kind == "run":
            request_id = header["request_id"]
            try:
                answer = _run(protocol, api, np, columns, header)
            except BaseException:
                text = traceback.format_exc()
                sys.stderr.write(text)
                answer = (
                    protocol.error_message("tool_error", text, request_id),
                    b"",
                )
            try:
                protocol.write_frame(out, *answer)
            except ValueError:
                text = traceback.format_exc()
                sys.stderr.write(text)
                protocol.write_frame(out, protocol.error_message("tool_error", text, request_id))
        else:
            os._exit(2)


def _output(np, name, values):
    if not isinstance(name, str):
        raise TypeError("an output name must be a text, got %r" % (name,))
    array = np.asarray(values, dtype=np.float64)
    if array.ndim != 1:
        raise ValueError(
            "output %r must be a one-dimensional list of numbers, got %d dimensions"
            % (name, array.ndim)
        )
    return name, array


def _run(protocol, api, np, columns, header):
    """Calls one tool; returns the ``result`` header and its block."""
    tool_name = header["tool"]
    function = api._TOOLS.get(tool_name)
    if function is None:
        raise LookupError("unknown tool %r" % (tool_name,))
    slots = header.get("slots", [])
    missing = [slot for slot in slots if slot not in columns]
    if missing:
        return (
            protocol.error_message(
                "unknown_slot",
                "slot %d was never received" % missing[0],
                header["request_id"],
            ),
            b"",
        )
    args = [columns[slot] for slot in slots]
    returned = function(header.get("settings", {}), *args)
    notes = None
    replaces = {}
    rescale = False
    if isinstance(returned, api.Result):
        notes = returned.notes
        replaces = returned.replaces or {}
        rescale = bool(returned.rescale)
        returned = returned.outputs
    if isinstance(returned, dict):
        outputs = [_output(np, key, value) for key, value in returned.items()]
    else:
        outputs = [_output(np, "result", returned)]
    names = [name for name, _ in outputs]
    for name, target in replaces.items():
        if name not in names or not isinstance(target, str):
            raise ValueError(
                "replaces: %r is not an output (outputs: %s) or its input id is not a text"
                % (name, ", ".join(names))
            )
    if notes is not None and not isinstance(notes, dict):
        raise TypeError("notes must be a dict of setting name to number or text")
    try:
        sys.stdout.flush()
    except ValueError:
        pass
    result = {
        "type": "result",
        "request_id": header["request_id"],
        "outputs": [],
    }
    for name, array in outputs:
        entry = {"name": name, "len": int(array.shape[0])}
        if name in replaces:
            entry["replaces"] = replaces[name]
        result["outputs"].append(entry)
    if notes:
        result["notes"] = notes
    if rescale:
        result["rescale"] = True
    block = b"".join(array.astype("<f8", copy=False).tobytes() for _, array in outputs)
    return result, block


if __name__ == "__main__":
    main()
