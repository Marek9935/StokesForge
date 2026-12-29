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

A panel of its own
------------------
Without more, StokesForge shows a plain panel. To get sliders, buttons and a
Data field per curve, declare the panel once, anywhere in the file, with
:func:`ui`::

    from stokesforge_extension import tool, ui, slider, choice, button, Result

    ui(
        title="Smooth",
        inputs=[("y", "Curve")],          # one Data row per column argument
        widgets=[
            slider("width", "Width", min=1, max=99, step=2, default=5),
            choice("mode", "Mode", ["box", "gauss"], default="box"),
            button("apply", "Apply", rescale=True),
        ],
    )

    @tool
    def smooth(settings, y):
        s = ...  # settings == {"width": 5, "mode": "box"}: {widget id: value}
        return Result({"y2": s}, notes=settings, replaces={"y2": "y"})

* ``inputs`` is a list of ``(id, label)`` pairs (or ``{"id", "label"}``
  dicts): the i-th input is the i-th column argument of the tool.
* Widgets: :func:`slider` (always shown with its number field), :func:`number`,
  :func:`choice` (a list of texts), :func:`button` (``rescale=True``: the
  commit also rescales the axes) and :func:`text` (a static label).
* Ids are unique over the inputs and the widgets together. ``settings`` holds
  one entry per slider, number and choice, keyed by its id.
* ``Result(..., replaces={output: input id})`` says which curve an output
  stands for: StokesForge draws it in place of that curve. ``rescale=True``
  asks to rescale the axes (honoured for a button).
* ``keep_results`` of :func:`ui` (``True`` by default): each curve the user
  works on keeps its own result, and stays in the Data list. With ``False``
  the panel has one result, which the next curve replaces.
* A curve can be plotted from a row of a worksheet; to compute on it, it is
  transposed first. ``transpose_rows`` of :func:`ui` (``False`` by default):
  with ``True``, StokesForge transposes the row the user picks (the sheet
  "Sourceᵀ") and the extension works on the new column, like any other. With
  ``False`` it is sent nothing, and the panel asks the user to transpose the
  row by hand.
* A mistake in the description (an empty label, ``min >= max``, a duplicate
  id, a newer ``version``) is reported in the extension's window; the process
  keeps running.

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

_TOOLS = {}
_UI = None

#: Version of the description :func:`ui` sends (the host refuses a newer one).
UI_VERSION = 1


class Result:
    """The outputs of a tool and, optionally, settings to record as notes.

    ``replaces`` maps an output name to the id of the declared input (see
    :func:`ui`) whose curve it replaces; ``rescale`` asks to rescale the axes.
    """

    def __init__(self, outputs, notes=None, *, replaces=None, rescale=False):
        self.outputs = outputs
        self.notes = notes
        self.replaces = replaces
        self.rescale = rescale


def slider(id, label, min, max, default, step=None):
    """A slider (always drawn with its number field)."""
    widget = {"type": "slider", "id": id, "label": label,
              "min": min, "max": max, "default": default}
    if step is not None:
        widget["step"] = step
    return widget


def number(id, label, default, min=None, max=None):
    """A number field, optionally bounded."""
    widget = {"type": "number", "id": id, "label": label, "default": default}
    if min is not None:
        widget["min"] = min
    if max is not None:
        widget["max"] = max
    return widget


def choice(id, label, options, default):
    """A list: one of ``options`` (texts), ``default`` among them."""
    return {"type": "list", "id": id, "label": label,
            "options": list(options), "default": default}


def button(id, label, rescale=False):
    """A button: the gesture commits at once."""
    return {"type": "button", "id": id, "label": label, "rescale": bool(rescale)}


def text(text):
    """A static label."""
    return {"type": "text", "text": text}


def ui(title="", inputs=(), widgets=(), keep_results=True,
       transpose_rows=False):
    """Declares the panel of the extension (see the module documentation).

    Call it once; a second call replaces the first. Only the shape is built
    here: StokesForge validates the description when the extension starts and
    shows what is wrong without stopping the process.
    """
    global _UI
    rows = []
    for item in inputs:
        if isinstance(item, dict):
            rows.append({"id": item.get("id"), "label": item.get("label")})
        else:
            id, label = item
            rows.append({"id": id, "label": label})
    _UI = {"version": UI_VERSION, "title": title, "inputs": rows,
           "widgets": list(widgets), "keep_results": keep_results,
           "transpose_rows": transpose_rows}
    return _UI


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
