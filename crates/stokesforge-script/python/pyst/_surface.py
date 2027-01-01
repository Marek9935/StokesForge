"""The flat ``pyst`` functions of lot L3a (#639): navigation, reads, writes, undo,
save, import, export, sheet editing, Script Settings and ``graph_size``.

Every function checks its arguments the way the embedded surface did (same
exceptions, same messages), sends one ``call`` to the host and builds what the
answer holds. The operations are in ``stokesforge-script/src/host/ops/surface.rs``.
"""

import datetime
import sys

from ._client import InvalidValueError, call
from ._values import (
    MAX_COLUMN_ROWS,
    check_f64,
    check_opt_str,
    check_opt_usize,
    check_panel,
    check_str,
    check_usize,
    dec_cell_float,
    dec_float,
    enc_cell_float,
    enc_float,
    floats,
    handle_json,
    json_block,
    make_handle,
    path_text,
    read_json,
)


def _numpy():
    """``numpy`` if a script already imported it (an array cannot exist otherwise)."""
    return sys.modules.get("numpy")


def _with(args, **more):
    """``args`` with the keyword arguments that are not ``None``."""
    args.update({key: value for key, value in more.items() if value is not None})
    return args


def _check_count(count):
    if count > MAX_COLUMN_ROWS:
        raise InvalidValueError(
            "column length %d exceeds the limit of %d rows" % (count, MAX_COLUMN_ROWS)
        )


# -- numeric arrays ----------------------------------------------------------------------


def _array_block(values):
    """The float64 bytes of a one-dimensional numpy float64 array (a copy)."""
    numpy = _numpy()
    if numpy is not None and isinstance(values, numpy.ndarray):
        _check_count(values.size)
    if numpy is not None and numpy.ma.is_masked(values):
        raise InvalidValueError(
            "MaskedArrayError: masked numpy array (`%s`) refused: at least one value is "
            "masked and would be copied as real data if accepted "
            "— call `.filled(float('nan'))` (masked cell -> missing "
            "value of the model) or `.compressed()` (masked cell -> dropped) "
            "before `pyst.set_column`" % type(values).__name__
        )
    if numpy is None or not isinstance(values, numpy.ndarray):
        raise InvalidValueError(
            "TypeError: expected a one-dimensional numpy float64 array, got an object of type `%s`"
            % type(values).__name__
        )
    if values.ndim != 1:
        raise InvalidValueError(
            "TypeError: expected a one-dimensional numpy array, got %d dimensions (shape [%s])"
            % (values.ndim, ", ".join(str(n) for n in values.shape))
        )
    if values.dtype != numpy.dtype("float64"):
        raise InvalidValueError(
            "TypeError: expected a numpy float64 array, got an array of `%s`" % values.dtype
        )
    return numpy.asarray(values, dtype="<f8", order="C").tobytes()


# -- navigation and reads ----------------------------------------------------------------


def resolve(path):
    """Resolves an object path and returns an opaque handle.

    The grammar is StokesForge's: ``[Book1]Sheet1!ColA``, possibly prefixed with
    folders (``/Runs/[Book1]Sheet1!ColA``).

    Raises ``UnknownPathError`` if the path is malformed **or** designates
    nothing: for a script, both cases are the same dead end.
    """
    return make_handle(call("resolve", {"path": check_str(path, "path")})[0])


def root():
    """Returns the handle of the current project's root folder."""
    return make_handle(call("root")[0])


def children(handle=None):
    """Returns the direct children in their order: folders and windows of a
    folder, sheets of a workbook, columns of a sheet. Without a handle, starts
    from the root folder. A column or another sheet of the tree returns an empty
    list. A stale handle raises ``BrokenReferenceError``."""
    args = {} if handle is None else handle_json(handle)
    result, block = call("children", args)
    return [make_handle(item) for item in read_json(result, block)]


def info(handle):
    """Describes a node through a dictionary independent of the model: ``name``,
    ``kind``, ``parent`` (handle or None), ``row_count`` (sheet/column, otherwise
    None), ``column`` (a column's metadata, otherwise None). A sheet's row count
    is the maximum of its columns' lengths, zero if it is empty. The metadata
    include ``type``, ``role``, ``long_name``, ``unit``, ``comment``, ``x_prime``,
    ``display_format``, ``formula`` (in letters) and ``version``. A stale handle
    raises ``BrokenReferenceError``; no read changes the history."""
    result, _ = call("info", handle_json(handle))
    parent = result["parent"]
    column = result["column"]
    if column is not None and column["x_prime"] is not None:
        column["x_prime"] = dec_float(column["x_prime"])
    return {
        "name": result["name"],
        "kind": result["kind"],
        "parent": None if parent is None else make_handle(parent),
        "row_count": result["row_count"],
        "column": column,
    }


def _cell(cell):
    if cell is None or isinstance(cell, str):
        return cell
    return dec_cell_float(cell)


def values(handle):
    """Copies a column's stored cells into a Python tuple: ``float``, ``str`` or
    ``None``. Never reparses a numeric text and keeps the distinctions between
    empty cell, empty string and NaN number. Dates stay POSIX timestamps in
    seconds. The tuple is a snapshot; for a numeric array, use ``column``.
    Raises ``InvalidValueError`` on another node, ``BrokenReferenceError`` on a
    stale handle."""
    result, block = call("values", handle_json(handle))
    if result["cells"] == "float":
        return tuple(floats(block))
    return tuple(_cell(cell) for cell in read_json(result, block))


def column(handle):
    """Returns a numpy array, **read-only**, holding the column's values.

    **A copy, not a view of the model**: the script runs in its own process, so
    the array is a snapshot of the column (bit for bit, NaN and ``-0.0``
    included). A write made after the read never shows in it: read the column
    again after any write.

    Raises ``BrokenReferenceError`` if the handle designates nothing anymore, and
    ``InvalidValueError`` if it does not designate a numeric column (a sheet, a
    workbook, a text column)."""
    import numpy

    _, block = call("column", handle_json(handle))
    return numpy.frombuffer(block, dtype="<f8")


# -- writes ------------------------------------------------------------------------------


def set_column(handle, values, *, expected_version=None):
    """Writes ``values`` into the column, **through the command bus**: the write
    enters the history and is undone by ``pyst.undo()`` as by the window's
    ``Ctrl+Z``.

    ``values`` must be a one-dimensional ``float64`` numpy array; non-contiguous
    arrays (``v[::2]``) are accepted. The values are **copied** to the host.

    The length must stay exactly the column's. Any other length raises
    ``InvalidValueError`` before any command. To change the length and write
    text, use ``set_values``.

    Protected write: the column must be unchanged since the script's last read
    (``column``/``values``), otherwise ``ConcurrentWriteError`` at once, with no
    retry and no overwrite. ``expected_version`` (optional, the ``version``
    returned by ``info``) replaces this read version. A column the script never
    read is not protected. ``undo()`` forgets the versions read."""
    args = handle_json(handle)
    expected = check_opt_usize(expected_version, "expected_version")
    block = _array_block(values)
    call("set_column", _with(args, expected_version=expected), block)


def undo():
    """Undoes one step of the session's history stack.

    Returns ``True`` if something was undone, **``False`` if there was nothing**,
    never an exception: an empty stack is not an error, it is the case the
    interface translates as a greyed-out button.

    There is **only one stack** in the session: ``pyst.undo()`` undoes a command
    that came from the interface just as well as one from the script."""
    return bool(call("undo")[0]["done"])


def redo():
    """Redoes the most recently undone entry, symmetric to ``undo``.

    Returns ``True`` if something was redone, ``False`` if there was nothing
    (never an exception). A write group opened by the script is first committed,
    which empties the redo stack: a ``redo()`` placed right after writes
    therefore returns ``False``. It redoes a command from the interface just as
    well as a command from the script."""
    return bool(call("redo")[0]["done"])


def save():
    """Saves the project at the current path (that of the file opened in the
    application, or of the last ``save_as``).

    The script's write group is first **committed** (like ``undo``): what
    precedes the save is no longer undone if the script fails afterward. Saving
    is not an undoable command and does not touch the history. Handles stay
    valid.

    Raises ``InvalidValueError`` if the project has no path yet (use
    ``save_as``), or if the write fails."""
    call("save")


def save_as(path):
    """Saves the project under ``path`` (text or ``pathlib.Path``), which becomes
    the current path of ``save()``. Same write-group commit and same errors as
    ``save``. Handles stay valid."""
    call("save", {"path": path_text(path)})


def export_graph(graph, path, *, png_scale=4.0):
    """Exports a graph to a file, with the same rendering as the application's
    export (Typst included). The format comes from the extension of ``path``
    (text or ``pathlib.Path``): ``.svg`` (text kept as text), ``.pdf`` or ``.png``
    (``png_scale``: factor applied to the figure's size, 4 by default like the
    application). Does not change the project.

    Raises ``InvalidValueError`` for an unknown extension, a non-positive
    ``png_scale``, a handle that is not a graph, or an impossible write;
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(graph, "graph")
    args["path"] = path_text(path)
    args["png_scale"] = enc_float(check_f64(png_scale, "png_scale"))
    call("export_graph", args)


def import_file(path, recipe=None):
    """Imports a file into a new workbook and returns the handles of its sheets.
    ``recipe`` names a saved template; without this name, the template is chosen
    automatically, otherwise the permissive recipe. Columns, roles, metadata and
    source are those of the wizard. A single Ctrl+Z (or ``pyst.undo()``) undoes
    the whole import. An unreadable file or an unknown template raises
    ``InvalidValueError`` without touching the project."""
    args = {"path": path_text(path)}
    _with(args, recipe=check_opt_str(recipe, "recipe"))
    return [make_handle(sheet) for sheet in call("import_file", args)[0]["sheets"]]


def create_workbook(name=None, parent=None):
    """Creates an empty workbook in ``parent`` (folder), or in the root. Without a
    name, uses the first free BookN. Returns a stable handle."""
    args = {}
    if parent is not None:
        args["parent"] = handle_json(parent, "parent")
    _with(args, name=check_opt_str(name, "name"))
    return make_handle(call("create_workbook", args)[0])


def create_worksheet(workbook, name=None):
    """Creates an empty sheet at the end of the workbook. Without a name, uses
    SheetN."""
    args = {"workbook": handle_json(workbook, "workbook")}
    _with(args, name=check_opt_str(name, "name"))
    return make_handle(call("create_worksheet", args)[0])


def create_column(worksheet, name=None, column_type="numeric"):
    """Creates an empty column at the end of the sheet, of type numeric, datetime
    or mixed. Text columns use mixed. Without a name, uses A, B, C..."""
    args = {
        "worksheet": handle_json(worksheet, "worksheet"),
        "column_type": check_str(column_type, "column_type"),
    }
    _with(args, name=check_opt_str(name, "name"))
    return make_handle(call("create_column", args)[0])


def rename(handle, name):
    """Renames an object without changing its handle. The model's name rules
    apply: non-empty name, at most 255 characters, unique within the parent."""
    args = handle_json(handle)
    args["name"] = check_str(name, "name")
    call("rename", args)


def remove(handle):
    """Deletes the object and its descendants. The handle becomes valid again
    after an undo. The project root cannot be deleted."""
    call("remove", handle_json(handle))


def set_values(handle, values, *, expected_version=None):
    """Replaces all the cells, lengthening or truncating this one column. Accepts
    a 1D numpy float64 or an iterable of float/int/str/None. Numeric/datetime
    refuse texts and turn None into NaN; mixed keeps None, empty text, numeric
    text, NaN and signed zero distinct. Copies the inputs; the type and metadata
    stay unchanged. ``True`` and ``False`` are refused (``InvalidValueError``,
    column unchanged). The write and the truncation of the tail form a single
    atomic operation. The column must be unchanged since the script's last read
    (``column``/``values``), or since ``expected_version`` if given (optional):
    otherwise ``ConcurrentWriteError`` at once, with no overwrite. A column never
    read is not protected."""
    args = handle_json(handle)
    expected = check_opt_usize(expected_version, "expected_version")
    numpy = _numpy()
    if numpy is not None and isinstance(values, numpy.ndarray):
        args.update(form="array")
        call("set_values", _with(args, expected_version=expected), _array_block(values))
        return
    cells = _cells(values)
    length, block = json_block(cells)
    args.update(form="cells", cells_len=length)
    call("set_values", _with(args, expected_version=expected), block)


def _cells(values):
    """The cells of an iterable, checked and encoded for the header."""
    if isinstance(values, str):
        raise InvalidValueError("expected an iterable of cells, not a single string")
    # Do not trust __len__ to bound the iteration: a generator has none, and a
    # user object can lie. Counting protects against both.
    try:
        length = len(values)
    except Exception:
        length = None
    if length is not None:
        _check_count(length)
    try:
        iterator = iter(values)
    except TypeError:
        raise InvalidValueError("expected an iterable of float, int, str or None cells") from None
    cells = []
    for value in iterator:
        _check_count(len(cells) + 1)
        if value is None:
            cells.append(None)
        elif isinstance(value, str):
            cells.append(str(value))
        elif isinstance(value, bool):
            # bool is a subclass of int: test for it first, otherwise True/False
            # would be silently written as 1.0/0.0.
            raise InvalidValueError("bool is not a valid cell: convert it explicitly to int or float")
        elif isinstance(value, (int, float)):
            try:
                number = float(value)
            except OverflowError as error:
                raise InvalidValueError("OverflowError: %s" % error) from None
            if isinstance(value, int) and abs(value) > 9007199254740992:
                raise InvalidValueError(
                    "integer outside the exact float64 range: convert it explicitly before writing"
                )
            cells.append(enc_cell_float(number))
        else:
            raise InvalidValueError(
                "expected a float, int, str or None cell; convert other values explicitly"
            )
    return cells


def set_column_meta(handle, **metadata):
    """Changes only the named fields: role (x, y, x2, y2, x3, y3, x4, y4, z,
    x_error, y_error, label, none), long_name, unit, comment, display_format,
    formula. Values are str; ``formula=None`` removes the formula **and its
    computed values**, like the interface; ``keep_data=True`` (only with
    ``formula=None``) keeps the values as plain data. The formula is entered in
    letters: a letter that designates no column of the sheet, the column itself
    or ``#REF`` raise ``InvalidValueError``. Type, version and provenance are
    preserved. A formula column refuses writes."""
    args = handle_json(handle)
    fields = []
    for key, value in metadata.items():
        if isinstance(value, str):
            fields.append([key, "str", str(value)])
        elif value is None:
            fields.append([key, "none", None])
        elif isinstance(value, bool):
            fields.append([key, "bool", value])
        else:
            fields.append([key, "other", None])
    args["fields"] = fields
    call("set_column_meta", args)


def add_shape(
    graph,
    kind,
    x1,
    y1,
    x2,
    y2,
    *,
    panel=(0, 0),
    axis="left",
    line_color="",
    line_width=1.5,
    fill_color="",
):
    """Places a graphic object on a graph and returns its rank in the panel.

    ``kind``: ``"rectangle"``, ``"ellipse"``, ``"line"`` or ``"arrow"`` (head at
    ``(x2, y2)``). Points are in the panel's **data coordinates** ``panel = (row,
    column)`` and of the ``axis`` ordinate (``"left"`` or ``"right"``): the object
    follows the zoom. ``"right"`` places it in the panel's right Y axis layer,
    created if missing, and the rank is its rank there. Colors ``"#RRGGBB"`` or ``"#RRGGBBAA"``; ``line_color=""`` =
    automatic, ``fill_color=""`` = no fill. The object is placed above the others.
    A run's writes are grouped: a ``pyst.undo()`` or Ctrl+Z undoes them together."""
    args = handle_json(graph, "graph")
    args.update(
        kind=check_str(kind, "kind"),
        points=[enc_float(check_f64(v, n)) for v, n in ((x1, "x1"), (y1, "y1"), (x2, "x2"), (y2, "y2"))],
        panel=check_panel(panel),
        axis=check_str(axis, "axis"),
        line_color=check_str(line_color, "line_color"),
        line_width=enc_float(check_f64(line_width, "line_width")),
        fill_color=check_str(fill_color, "fill_color"),
    )
    return call("add_shape", args)[0]["index"]


def remove_shape(graph, index, *, panel=(0, 0), axis="left"):
    """Removes the graphic object of rank ``index`` from panel ``panel``, or
    from its right Y axis layer with ``axis="right"``. The objects above it move
    down one rank. Undoable by ``pyst.undo()``."""
    args = handle_json(graph, "graph")
    args.update(
        index=check_usize(index, "index"),
        panel=check_panel(panel),
        axis=check_str(axis, "axis"),
    )
    call("remove_shape", args)


# -- sheet editing -----------------------------------------------------------------------


def insert_rows(worksheet, at, count=1):
    """Inserts ``count`` empty rows (one by default) at row ``at`` (0 = at the top)
    of the worksheet: all its columns of at least ``at`` rows grow, the following
    cells move down. An ``at`` equal to the worksheet's row count appends at the
    end; a column shorter than ``at`` is not touched. Undoable with
    ``pyst.undo()``.

    Raises ``InvalidValueError`` for a handle that is not a worksheet, an ``at``
    past the last row or a total above the model's cap; ``BrokenReferenceError``
    for a stale handle."""
    args = handle_json(worksheet, "worksheet")
    args.update(at=check_usize(at, "at"), count=check_usize(count, "count"))
    call("insert_rows", args)


def delete_rows(worksheet, at, count=1):
    """Deletes ``count`` rows (one by default) starting at row ``at`` (0 = the
    first) in the worksheet's columns that have a row ``at``, and moves up what
    follows. Undoable with ``pyst.undo()``, which returns the removed cells.

    Raises ``InvalidValueError`` for a handle that is not a worksheet or an ``at``
    past the last row; ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(worksheet, "worksheet")
    args.update(at=check_usize(at, "at"), count=check_usize(count, "count"))
    call("delete_rows", args)


def set_column_type(column, column_type):
    """Changes a column's type: ``'numeric'``, ``'datetime'`` or ``'mixed'`` (text
    columns are ``'mixed'``). **The conversion can lose values** (a text turned
    into ``'numeric'`` does not read back); ``pyst.undo()`` restores type and
    values. Role, unit and name stay. A formula column or a calculation output
    keeps its type (#431).

    Raises ``InvalidValueError`` for an unknown type, a handle that is not a
    column, or a formula column or calculation output (read-only column);
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(column, "column")
    args["column_type"] = check_str(column_type, "column_type")
    call("set_column_type", args)


def move(handle, parent, index=None):
    """Moves an object under ``parent`` (folder, workbook or worksheet depending on
    its kind) to position ``index`` among ``parent``'s other children; without
    ``index``, last. With the same parent, it is a plain reordering. The handle
    stays valid. Undoable with ``pyst.undo()``.

    Raises ``InvalidValueError`` if ``parent`` does not accept this kind of object,
    if the move is circular, if the name is already taken in ``parent``, if
    ``index`` is out of bounds or if the object is the root;
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(handle)
    args["parent"] = handle_json(parent, "parent")
    _with(args, index=check_opt_usize(index, "index"))
    call("move", args)


def duplicate(handle, name=None):
    """Duplicates an object (and its descendants, with new identifiers) in the same
    parent and returns the copy's handle. A worksheet is copied right after the
    original, other objects at the end of the parent. ``name`` names the copy;
    without it, the first free "<name> copy N". Undoable with ``pyst.undo()``.

    Raises ``InvalidValueError`` for the root, a refused or already taken name, or
    an object the model does not copy; ``BrokenReferenceError`` for a stale
    handle."""
    args = handle_json(handle)
    _with(args, name=check_opt_str(name, "name"))
    return make_handle(call("duplicate", args)[0])


def transpose_rows(worksheet, rows):
    """Puts rows of a worksheet (0 = the first) into its linked transposed sheet
    "<Name>ᵀ", as analysing a row does: the sheet is created, or completed
    if it exists, and stays linked to its source. Only the columns of role Y are
    read. Returns a dict of handles: ``sheet``, ``x`` (the x' column) and
    ``columns`` (one per row asked for, in that order). Undoable with
    ``pyst.undo()``.

    Warns if the worksheet has no x' value: ``x`` then holds column numbers.

    Raises ``InvalidValueError`` for a handle that is not a worksheet, no row, a
    row past the last one, a column the transposition refuses (text, missing x',
    an x' on a column that is not Y) or ambiguous X values;
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(worksheet, "worksheet")
    args["rows"] = [check_usize(row, "rows") for row in rows]
    result = call("transpose_rows", args)[0]
    return {
        "sheet": make_handle(result["sheet"]),
        "x": make_handle(result["x"]),
        "columns": [make_handle(column) for column in result["columns"]],
    }


def set_note(note, text):
    """Replaces a note's text (``text`` is the whole text, line breaks included).
    Undoable with ``pyst.undo()``.

    Raises ``InvalidValueError`` if the handle is not a note;
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(note, "note")
    args["text"] = check_str(text, "text")
    call("set_note", args)


# -- Script Settings ---------------------------------------------------------------------


def _settings_to_python(node):
    kind, value = node["k"], node["v"]
    if kind in ("str", "bool"):
        return value
    if kind == "int":
        return int(value)
    if kind == "float":
        return dec_float(value)
    if kind in ("offset_datetime", "local_datetime"):
        return datetime.datetime.fromisoformat(value)
    if kind == "date":
        return datetime.date.fromisoformat(value)
    if kind == "time":
        return datetime.time.fromisoformat(value)
    if kind == "list":
        return [_settings_to_python(item) for item in value]
    return {key: _settings_to_python(item) for key, item in value}


def _settings_node(value, path):
    # ``bool`` is an ``int`` and ``datetime`` is a ``date``: the narrower first.
    if isinstance(value, bool):
        return {"k": "bool", "v": bool(value)}
    if isinstance(value, datetime.datetime):
        aware = value.tzinfo is not None
        return {"k": "offset_datetime" if aware else "local_datetime", "v": value.isoformat()}
    if isinstance(value, datetime.date):
        return {"k": "date", "v": value.isoformat()}
    if isinstance(value, datetime.time):
        if value.tzinfo is not None:
            raise InvalidValueError("%s: a time with a time zone cannot be stored" % path)
        return {"k": "time", "v": value.isoformat()}
    if isinstance(value, int):
        number = int(value)
        if not -(2**63) <= number < 2**63:
            raise InvalidValueError("%s: the integer does not fit in 64 bits" % path)
        return {"k": "int", "v": number}
    if isinstance(value, float):
        return {"k": "float", "v": enc_float(float(value))}
    if isinstance(value, str):
        return {"k": "str", "v": str(value)}
    if isinstance(value, dict):
        entries = []
        for key, item in value.items():
            if not isinstance(key, str):
                raise InvalidValueError("%s: keys must be text" % path)
            child = key if not path else "%s.%s" % (path, key)
            entries.append([str(key), _settings_node(item, child)])
        return {"k": "map", "v": entries}
    if isinstance(value, (list, tuple)):
        return {"k": "list", "v": [_settings_node(item, path) for item in value]}
    raise InvalidValueError(
        "%s: a value of type %s cannot be stored in settings"
        % (path if path else "(root)", type(value).__name__)
    )


def settings(target):
    """Reads a Script Settings object as a dict, in file order: text, ``int``
    (exact), ``float``, ``bool``, ``datetime.date`` / ``datetime.datetime`` /
    ``datetime.time`` by the kind written in the file, lists, nested dicts for
    tables, and a list of dicts for ``[[x]]``.

    Raises ``InvalidValueError`` for a handle that is not a Script Settings
    object, or whose stored text is not exact TOML (the message names the object,
    the line and the parser's reason); ``BrokenReferenceError`` for a stale
    handle."""
    result, block = call("settings", handle_json(target, "target"))
    return _settings_to_python(read_json(result, block))


def set_settings(target, values):
    """Writes values into a Script Settings object: ``values`` is a dict (a nested
    dict for a table). A key that exists takes the new value, which must have the
    type of the stored one (an ``int`` is accepted for a float key); a missing key
    is created; the keys you do not name stay. Comments, order and spacing stay.
    Hints in comments (choices, bounds) do not refuse a script. One undo entry,
    inside the script's group.

    Raises ``InvalidValueError`` for a handle that is not a Script Settings
    object, a value that cannot be stored, a wrong type (the message names the
    key), or a stored text that is not exact TOML; nothing is written then.
    ``BrokenReferenceError`` for a stale handle."""
    args = handle_json(target, "target")
    if not isinstance(values, dict):
        raise TypeError(
            "argument 'values': '%s' object cannot be converted to 'PyDict'" % type(values).__name__
        )
    length, block = json_block(_settings_node(values, ""))
    args["tree_len"] = length
    call("set_settings", args, block)


# -- graph size --------------------------------------------------------------------------


def graph_size(graph, *, unit="cm"):
    """Reads the size of a graph: its total image size, the plot areas of its grid
    columns and rows, the Left / Top of the first plot area and whether the figure
    size is Fixed.

    Returns a ``dict`` in ``unit`` (``'cm'`` by default, ``'mm'``, ``'pt'`` or
    ``'in'``): ``width`` and ``height`` (the image, read-only: it follows the plot
    areas and the axes, titles and legend around them), ``plot_widths`` (one per
    grid column) and ``plot_heights`` (one per grid row), ``plot_left`` and
    ``plot_top`` (``None`` = Auto, otherwise the distance from the image edge,
    raised to the smallest value the axes allow) and ``fixed_size`` (``bool``). A
    graph from an old file, which stores no plot area, reports the ones it is
    drawn with and stays as it is. ``layer_placement`` is ``'grid'`` or ``'free'``
    (#411). A graph with free layer placement (#398) reports its image size, empty
    ``plot_widths`` and ``plot_heights``, ``None`` for ``plot_left`` and
    ``plot_top``, and ``layers`` (``[]`` on the grid): one ``dict`` per cell in
    stacking order, ``panel`` (``(row, column)``), ``left``, ``top`` (stable page
    coordinates as stored, may be negative), ``width`` and ``height``.

    Raises ``InvalidValueError`` for an unknown unit, ``BrokenReferenceError`` for
    a stale handle."""
    args = handle_json(graph, "graph")
    args["unit"] = check_str(unit, "unit")
    result, _ = call("graph_size", args)

    def optional(value):
        return None if value is None else dec_float(value)

    layers = []
    for layer in result["layers"]:
        item = {"panel": tuple(layer["panel"])}
        for name in ("left", "top", "width", "height"):
            item[name] = dec_float(layer[name])
        layers.append(item)
    return {
        "width": dec_float(result["width"]),
        "height": dec_float(result["height"]),
        "plot_widths": [dec_float(v) for v in result["plot_widths"]],
        "plot_heights": [dec_float(v) for v in result["plot_heights"]],
        "plot_left": optional(result["plot_left"]),
        "plot_top": optional(result["plot_top"]),
        "fixed_size": result["fixed_size"],
        "layer_placement": result["layer_placement"],
        "layers": layers,
    }
