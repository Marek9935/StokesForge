"""StokesForge script surface: navigation, reading, writing, undo, import,
saving and figure export.

    pyst.root()                     -> Handle (root folder)
    pyst.children(handle=None)      -> list[Handle] (ordered direct children)
    pyst.info(handle)               -> dict (name, kind, parent, rows, metadata)
    pyst.values(handle)             -> tuple (copy of the float/str/None cells)
    pyst.resolve(path)              -> Handle
    pyst.column(handle)             -> numpy.ndarray (read-only, a copy of the column)
    pyst.set_column(handle, values) -> None (goes through the history)
    pyst.create_workbook(name=None, parent=None) -> Handle (empty workbook)
    pyst.create_worksheet(workbook, name=None) -> Handle
    pyst.create_column(worksheet, name=None, column_type="numeric") -> Handle
    pyst.rename(handle, name)       -> None
    pyst.remove(handle)             -> None
    pyst.set_values(handle, values) -> None (replacement, length included)
    pyst.set_column_meta(handle, **metadata) -> None (formula=None removes the formula and
                  its values; keep_data=True keeps them as plain data)
    pyst.plot(y, x=None, *, graph=None, name=None, parent=None, **options) -> Handle
                  (y: a column, or a list of columns = a series group;
                   label=[...] one name per series, group_name='...')
    pyst.set_graph(graph, *, panel=(0, 0), axis='left', unit='cm', **options) -> None (titles,
                  scales, bounds, legend, plot areas, image size...; one history entry; keys in
                  help(pyst.set_graph))
    pyst.graph_size(graph, *, unit='cm') -> dict (width, height, plot_widths, plot_heights,
                  plot_left, plot_top, fixed_size, layer_placement, layers; lengths in `unit`)
    pyst.insert_rows(worksheet, at, count=1) -> None
    pyst.delete_rows(worksheet, at, count=1) -> None
    pyst.set_column_type(column, column_type) -> None ('numeric', 'datetime', 'mixed'; refused on a formula column)
    pyst.move(handle, parent, index=None) -> None (index among the other children; default: last)
    pyst.duplicate(handle, name=None) -> Handle (the copy, in the same parent)
    pyst.set_note(note, text) -> None
    pyst.transpose_rows(worksheet, rows) -> dict (sheet, x, columns: the linked transposed
                  sheet of rows 0 = the first)
    pyst.series(graph, *, panel=(0, 0)) -> list[dict] (index, name, group, color, visible, y)
    pyst.series_groups(graph, *, panel=(0, 0)) -> list[dict] (id, name, members)
    pyst.group_series(graph, indices, *, name=None, panel=(0, 0)) -> int (group number)
    pyst.set_series_group(graph, index, group, *, panel=(0, 0)) -> int (new rank;
                  group=None takes the series out of its group)
    pyst.rename_group(graph, group, name, *, panel=(0, 0)) -> None ('' = automatic name)
    pyst.ungroup(graph, group, *, panel=(0, 0)) -> None (the series stay)
    pyst.remove_group(graph, group, *, panel=(0, 0)) -> None (also removes the series)
    pyst.set_group_style(graph, group, *, panel=(0, 0), line_style=None, line_width=None,
                  symbol=None, symbol_size=None) -> None
    pyst.apply_gradient(graph, group, gradient, *, panel=(0, 0)) -> None (name of a built-in
                  or project-saved color gradient, or list of '#RRGGBB' stops)
    pyst.add_shape(graph, kind, x1, y1, x2, y2, *, panel=(0, 0), axis='left',
                  line_color='', line_width=1.5, fill_color='') -> int
    pyst.remove_shape(graph, index, *, panel=(0, 0)) -> None
    pyst.undo()                     -> bool (False if nothing to undo)
    pyst.redo()                     -> bool (False if nothing to redo)
    pyst.save()                     -> None (at the project's current path)
    pyst.save_as(path)              -> None (and path becomes the current path)
    pyst.export_graph(graph, path, *, png_scale=4.0) -> None (.svg, .pdf or .png)
    pyst.import_file(path, recipe=None) -> list[Handle] (sheets of a new workbook)
    pyst.analysis.baseline / correct / integrate / fit / peaks / reconvolve /
        deconvolve(y, x=None, ...) -> dict (see help(pyst.analysis))
    pyst.analysis.readiness(kind, **options) -> dict (what is missing before a calculation)

    pyst.apply_theme(graph, theme, *, families=None, add_missing_layers=False) -> None
    pyst.themes()                   -> list[dict] (name, key, source, modified)

Errors: UnknownPathError, BrokenReferenceError, InvalidValueError,
          ConcurrentWriteError, UnknownThemeError (a kind of InvalidValueError).

Known limits of this surface:
  - the output (print) is returned only at the end of the script, not as it is produced;
  - a single Ctrl+Z undoes the script's writes;
    an uncaught error or a requested stop undoes the current group;
  - undo() ends then undoes the current group;
  - set_column requires the exact length; set_values also replaces the length;
  - other clients cannot write during the script's group;
  - a Handle does not survive a project reload (BrokenReferenceError
    on next use);
  - atexit never runs (the interpreter is not finalized): anything that
    must be written to disk must be written explicitly;
  - an interruption does not cut a long native call (a numpy operation on
    ten million points will run to completion).
"""

# The channel and the errors (the way ``call`` reaches the host is private).
from ._client import (
    BrokenReferenceError,
    ConcurrentWriteError,
    InvalidValueError,
    UnknownPathError,
    UnknownThemeError,
)
from ._values import Handle

# The flat functions of lot L3a.
from ._surface import (
    add_shape,
    children,
    column,
    create_column,
    create_workbook,
    create_worksheet,
    delete_rows,
    duplicate,
    export_graph,
    graph_size,
    import_file,
    info,
    insert_rows,
    move,
    redo,
    remove,
    remove_shape,
    rename,
    resolve,
    root,
    save,
    save_as,
    set_column,
    set_column_meta,
    set_column_type,
    set_note,
    set_settings,
    set_values,
    settings,
    transpose_rows,
    undo,
    values,
)

#: Version of the ``pyst`` API (``MAJOR.MINOR``, alpha while ``0.x``); a Rust
#: test keeps it equal to ``PYST_API_VERSION``.
__api_version__ = "0.25"

from . import analysis  # noqa: E402,F401  (the submodule)

# Graphs, series groups, color bar and themes (lot L3c).
from ._graphs import (  # noqa: E402,F401
    apply_gradient, apply_theme, color_bar, group_series, plot, remove_group,
    rename_group, series, series_groups, set_graph, set_group_style,
    set_series_group, themes, ungroup,
)
