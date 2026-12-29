"""Graphs, series groups, the color bar and themes (#639, lot L3c).

Thin stubs: each function checks what the host cannot (the type of a handle, an
integer, the shape of ``panel``), sends one ``call`` and builds what the reply
holds. The rules (options, bounds, messages) live in the application
(``stokesforge-script``, ``host/ops/graphs.rs``).

Wire conventions (see that file): a handle is ``{"id", "epoch"}``, ``panel`` is
``[row, column]``, ``**options`` travel as a list of ``[key, value]`` pairs in the
order the script wrote them, and a float that JSON cannot carry (NaN, infinity)
is sent as the string ``"nan"``, ``"inf"`` or ``"-inf"``.
"""

import math
import numbers
import operator
import sys
import warnings

from ._client import InvalidValueError, call
from ._values import Handle, handle_json, make_handle


def _ref(handle, name="graph"):
    """The wire form of a handle argument; anything else is a ``TypeError``."""
    return handle_json(handle, name)


def _make(result):
    return make_handle(result)


def _uint(value, name, limit):
    """A non-negative integer argument (``u32``, ``usize``): ``TypeError``/``OverflowError``."""
    try:
        number = operator.index(value)
    except TypeError:
        raise TypeError(
            "argument '%s': '%s' object cannot be interpreted as an integer"
            % (name, type(value).__name__)
        ) from None
    if number < 0:
        raise OverflowError("can't convert negative int to unsigned")
    if number > limit:
        raise OverflowError("Python int too large to convert to the host's integer")
    return number


_U32 = 2**32 - 1
_USIZE = 2**64 - 1


def _panel(panel):
    try:
        row, column = panel
    except (TypeError, ValueError):
        raise TypeError("argument 'panel': expected a tuple of length 2") from None
    return [_uint(row, "panel", _USIZE), _uint(column, "panel", _USIZE)]


def _json(value):
    """A script value in a form the frame can carry (see the module doc)."""
    if value is None or isinstance(value, (bool, str)):
        return value
    if isinstance(value, int):
        return int(value)
    if isinstance(value, float):
        if math.isfinite(value):
            return float(value)
        return "nan" if math.isnan(value) else ("inf" if value > 0 else "-inf")
    if isinstance(value, (list, tuple)):
        return [_json(item) for item in value]
    numpy = sys.modules.get("numpy")
    if numpy is not None and isinstance(value, numpy.bool_):
        return bool(value)
    if isinstance(value, numbers.Integral):
        return int(value)
    if isinstance(value, numbers.Real):
        return _json(float(value))
    return {"$unsupported": type(value).__name__}


def _options(options, handles=()):
    """``**options`` as ordered pairs; the keys in ``handles`` take a handle (or ``None``)."""
    pairs = []
    for key, value in options.items():
        if key in handles and value is not None:
            if not isinstance(value, Handle):
                raise InvalidValueError("%s must be a column handle" % key)
            value = handle_json(value)
        else:
            value = _json(value)
        pairs.append([key, value])
    return pairs


def _columns(value, what):
    if isinstance(value, Handle):
        return [_ref(value, what)]
    if isinstance(value, (list, tuple)) and all(isinstance(item, Handle) for item in value):
        return [_ref(item, what) for item in value]
    raise InvalidValueError("%s must be a column handle or a list of them" % what)


def _layer(graph, panel, axis):
    """The wire form of the layer a group function reads."""
    return {"graph": _ref(graph), "panel": _panel(panel), "axis": _json(axis)}


def plot(y, x=None, *, graph=None, name=None, parent=None, **options):
    """Creates a native graph (or adds series to ``graph``) and returns its handle.

    ``y`` is a column handle or a list of at least two that form a series
    group; ``x`` a shared column or one per ``y``. Options: ``plot_type``,
    ``color``, ``line_style``, ``line_width``, ``symbol``, ``symbol_size``,
    ``symbol_every``, ``label``, ``group_name``, ``title``, ``x_title``,
    ``y_title``, ``x_scale``/``y_scale``, ``x_from``/``x_to``,
    ``y_from``/``y_to``, ``axis``, ``x_error``/``y_error``,
    ``histogram_bins``. With ``axis="right"`` the series and the Y options go
    to the right Y axis layer of the panel, created if missing. One run is one
    undoable group.
    """
    args = {
        "y": _columns(y, "y"),
        "x": None if x is None else _columns(x, "x"),
        "graph": None if graph is None else _ref(graph, "graph"),
        "parent": None if parent is None else _ref(parent, "parent"),
        "name": _json(name),
        "options": _options(options, handles=("x_error", "y_error")),
    }
    return _make(call("plot", args)[0])


def set_graph(graph, *, panel=(0, 0), axis="left", unit="cm", **options):
    """Sets an existing graph through the keys of the Graph Properties window.

    A single history entry (``pyst.undo()`` undoes it); keys not given change
    nothing. An unknown key or unit, a value of the wrong type or refused bounds
    raise ``InvalidValueError`` without writing anything. With
    ``axis="right"`` the Y keys set the Y axis of the panel's right Y axis
    layer, created if missing.
    """
    call(
        "set_graph",
        {
            "graph": _ref(graph),
            "panel": _panel(panel),
            "axis": _json(axis),
            "unit": _json(unit),
            "options": _set_graph_options(options),
        },
    )


def _set_graph_options(options):
    """:func:`_options`, plus the dicts a reference line list may hold."""
    pairs = _options(options)
    for pair in pairs:
        value = options[pair[0]]
        if pair[0].endswith("_reference_lines") and isinstance(value, (list, tuple)):
            pair[1] = [
                {str(k): _json(v) for k, v in item.items()}
                if isinstance(item, dict)
                else _json(item)
                for item in value
            ]
    return pairs


def series(graph, *, panel=(0, 0), axis="left"):
    """The panel's series, in drawing order, each with its group.

    ``axis="right"`` reads the series of the panel's right Y axis layer, with
    their ranks in that layer. The group functions take the same ``axis``.
    """
    result = call("series", _layer(graph, panel, axis))[0]
    rows = []
    for row in result:
        row = dict(row)
        row["y"] = _make(row["y"])
        rows.append(row)
    return rows


def series_groups(graph, *, panel=(0, 0), axis="left"):
    """The panel's groups, in drawing order: ``id``, ``name`` and ``members``."""
    return call("series_groups", _layer(graph, panel, axis))[0]


def group_series(graph, indices, *, name=None, panel=(0, 0), axis="left"):
    """Gathers the series ``indices`` into a new group and returns its number."""
    if isinstance(indices, (str, bytes)) or not hasattr(indices, "__iter__"):
        raise TypeError("argument 'indices': expected a sequence of integers")
    ranks = [_uint(index, "indices", _USIZE) for index in indices]
    args = dict(_layer(graph, panel, axis), indices=ranks, name=_json(name))
    return call("group_series", args)[0]


def set_series_group(graph, index, group, *, panel=(0, 0), axis="left"):
    """Puts series ``index`` into ``group`` (or out of its group with ``None``); returns its new rank."""
    args = dict(
        _layer(graph, panel, axis),
        index=_uint(index, "index", _USIZE),
        group=None if group is None else _uint(group, "group", _U32),
    )
    return call("set_series_group", args)[0]


def rename_group(graph, group, name, *, panel=(0, 0), axis="left"):
    """Names the group; ``""`` makes the name automatic."""
    args = dict(_layer(graph, panel, axis), group=_uint(group, "group", _U32), name=_json(name))
    call("rename_group", args)


def ungroup(graph, group, *, panel=(0, 0), axis="left"):
    """Dissolves the group: the series stay, with their style."""
    args = dict(_layer(graph, panel, axis), group=_uint(group, "group", _U32))
    call("ungroup", args)


def remove_group(graph, group, *, panel=(0, 0), axis="left"):
    """Removes the group and its series."""
    args = dict(_layer(graph, panel, axis), group=_uint(group, "group", _U32))
    call("remove_group", args)


def set_group_style(
    graph,
    group,
    *,
    panel=(0, 0),
    axis="left",
    line_style=None,
    line_width=None,
    symbol=None,
    symbol_size=None,
):
    """Common style: each given option is set on all the members of the group."""
    args = dict(
        _layer(graph, panel, axis),
        group=_uint(group, "group", _U32),
        line_style=_json(line_style),
        line_width=_json(line_width),
        symbol=_json(symbol),
        symbol_size=_json(symbol_size),
    )
    call("set_group_style", args)


def apply_gradient(graph, group, gradient, *, panel=(0, 0), axis="left"):
    """Spreads a color gradient over the group's members.

    ``gradient``: the id of a built-in gradient, the name of a gradient saved in
    the project, or a list of ``"#RRGGBB"`` stops.
    """
    args = dict(
        _layer(graph, panel, axis),
        group=_uint(group, "group", _U32),
        gradient=_json(gradient),
    )
    call("apply_gradient", args)


def color_bar(
    graph,
    groups=None,
    *,
    value_from=None,
    row_column=...,
    chain=None,
    scale=None,
    orientation=None,
    position=None,
    ticks=None,
    title=None,
    labels=None,
    ranges=None,
    length=None,
    thickness=None,
    visible=None,
    panel=(0, 0),
    axis="left",
):
    """Sets the color bar of the panel (#499); an option left out keeps its value.

    ``row_column``: left out keeps the column, ``None`` clears it, a column
    handle sets it. One undo step.
    """
    args = {
        **_layer(graph, panel, axis),
        "groups": None if groups is None else [_uint(g, "groups", _U32) for g in groups],
        "value_from": _json(value_from),
        "chain": _json(chain),
        "scale": _json(scale),
        "orientation": _json(orientation),
        "position": _json(position),
        "ticks": _json(ticks),
        "title": _json(title),
        "labels": _json(labels),
        "ranges": _json(ranges),
        "length": _json(length),
        "thickness": _json(thickness),
        "visible": _json(visible),
    }
    if row_column is not ...:
        args["row_column"] = None if row_column is None else _ref(row_column, "row_column")
    call("color_bar", args)


def apply_theme(graph, theme, *, families=None, add_missing_layers=False):
    """Applies the graph theme ``theme`` to ``graph``, in the script's undoable group.

    Raises ``UnknownThemeError`` for a name no theme answers to,
    ``InvalidValueError`` for a bad family or a handle that is not a graph,
    ``BrokenReferenceError`` for a stale handle. When several themes answer to
    the name a ``UserWarning`` names the one applied and the ones ignored.
    """
    args = {
        "graph": _ref(graph),
        "theme": _json(theme),
        "families": _json(families),
        "add_missing_layers": _json(add_missing_layers),
    }
    warning = call("apply_theme", args)[0].get("warning")
    if warning:
        # Shown every time, even from the same line of a loop: an explicit
        # registry-less warning skips the "once per place" filter.
        warnings.warn_explicit(warning, UserWarning, "<pyst.apply_theme>", 1)


def themes():
    """The themes a script can name: ``name``, ``key``, ``source`` and ``modified``."""
    return call("themes")[0]
