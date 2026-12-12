"""stokesforge_extension: write a StokesForge extension (#616).

An extension is one Python file. It runs in its own process, never inside
StokesForge: if it crashes or loops forever, only that process is lost.

What you write
--------------
One function per tool. It receives the settings the user chose and the columns
they picked, and returns values::

    from stokesforge_extension import tool

    @tool
    def scale(settings, a):
        # settings: a dict of plain numbers and texts, e.g. {"factor": 2.0}
        # a: the first selected column, a read-only float64 numpy array
        return a * settings.get("factor", 1.0)

The returned values become a new column. To name several outputs, or to record
settings on the written columns, return a dict or a :class:`Result`::

    return {"low": a - 1, "high": a + 1}
    return Result({"smoothed": s}, notes={"window": settings["window"]})

Rules
-----
* No hidden state: a tool must give the same answer for the same settings and
  columns. StokesForge may restart the process between two gestures.
* Columns are read-only. ``a[0] = 1`` raises ``ValueError``; compute a new
  array instead.
* Missing values are ``nan``. Only finite numbers and texts are accepted in
  ``settings`` and ``notes`` (``nan`` and ``inf`` are refused there).
* ``print`` and anything written to stdout or stderr goes to the extension's
  log file, never to the screen. A traceback is written there too.
* The folder of the file is first on ``sys.path``, so ``import helper`` finds
  ``helper.py`` next to your file. Nothing is written next to it (no
  ``__pycache__``). The StokesForge scripting module ``pyst`` is not available.
"""

import json
import os
import sys
import types

import numpy as np

_TOOLS = {}


class Result:
    """The outputs of a tool and, optionally, settings to record as notes."""

    def __init__(self, outputs, notes=None):
        self.outputs = outputs
        self.notes = notes


def tool(function=None, *, name=None):
    """Registers ``function(settings, *columns)`` as a tool.

    Use ``@tool`` or ``@tool(name="other name")``. The default name is the
    function name.
    """

    def register(fn):
        _TOOLS[name or fn.__name__] = fn
        return fn

    if function is not None:
        return register(function)
    return register


def _load(path):
    """Runs the extension file once and returns the names of its tools."""
    path = os.path.abspath(os.fspath(path))
    folder = os.path.dirname(path)
    sys.dont_write_bytecode = True
    sys.path.insert(0, folder)
    sys.argv = [path]
    try:
        sys.stdout.reconfigure(line_buffering=True)
    except (AttributeError, ValueError):
        pass
    _TOOLS.clear()
    with open(path, "rb") as handle:
        source = handle.read()
    main = types.ModuleType("__main__")
    main.__file__ = path
    sys.modules["__main__"] = main
    exec(compile(source, path, "exec", 0, True), main.__dict__)
    if not _TOOLS:
        raise RuntimeError("no tool registered: decorate a function with @tool")
    return list(_TOOLS)


def _output(name, values):
    if not isinstance(name, str):
        raise TypeError("an output name must be a text, got %r" % (name,))
    array = np.asarray(values, dtype=np.float64)
    if array.ndim != 1:
        raise ValueError(
            "output %r must be a one-dimensional list of numbers, got %d dimensions"
            % (name, array.ndim)
        )
    return name, np.ascontiguousarray(array)


def _run(tool_name, settings_json, columns):
    """Calls one tool; returns ``([(name, array)], notes_json or None)``."""
    function = _TOOLS.get(tool_name)
    if function is None:
        raise LookupError("unknown tool %r" % (tool_name,))
    settings = json.loads(settings_json)
    returned = function(settings, *columns)
    notes = None
    if isinstance(returned, Result):
        notes = returned.notes
        returned = returned.outputs
    if isinstance(returned, dict):
        outputs = [_output(key, value) for key, value in returned.items()]
    else:
        outputs = [_output("result", returned)]
    try:
        sys.stdout.flush()
    except ValueError:
        pass
    notes_json = None if not notes else json.dumps(notes, allow_nan=False)
    return outputs, notes_json
