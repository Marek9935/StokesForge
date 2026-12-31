# Application: graphs

Continuation of the table of contents [`README.md`](README.md). Contents: plotting from a workbook, dragging columns or rows to a graph, graph properties, rules shared with rendering.

### Plotting from a workbook

In addition to the types (Numeric, Mixed) and the "Role" submenu, the row of
letters offers a "Plot" submenu (Line, Scatter, Line + Symbol, Bar) that creates a graph from
the current column selection. It has the same target as the other two
submenus (`target_columns`: the whole selected range if the clicked column is
part of it, otherwise that column alone). The new graph is named "<workbook> plot" (then "<workbook> plot 2"… numbered after the highest existing number, `Project::next_graph_name`) and is added without a
title in the folder that contains the workbook (`Command::AddGraph`, no
separate entry for the sheet) and opens at once in its own tab.

The pairing of columns into series follows the Origin convention rather than an
arbitrary choice: among the targeted columns, each column with the Y role
(`ColumnRole::Y`, `ColumnMeta::role`) becomes a series, paired with the
nearest X column to its **left** in the sheet. Unselected X columns count
too, since the X shared by several curves usually has no reason to be
clicked again at each plot. A Y column with no X to its left keeps an implicit
X (the row index). A column of any other role (X, Z, error bar, label,
none) never produces a series on its own. A selection with no Y column
therefore creates no graph: a right-click on a range of purely X columns, for
example, does nothing rather than opening an empty graph. Each series takes the
palette color of its rank (`SeriesSpec::from_palette`).

**Error columns** (#360): the first column with the Y Error role
(`ColumnRole::YError`) to the **right** of a Y column (Y2, Y3, Y4 too), before
the next ordinate column (any of Y, Y2, Y3, Y4), fills `SeriesSpec::y_error`;
the same for X Error and `x_error`. An unselected error column counts too, like
X; an error column to the left of its Y pairs with nothing. The bars are drawn
on **every** plot type that has points (Line, Scatter, Line + Symbol, Bar,
Error Bars) as soon as the series carries an error column; a Histogram has no
point to put a whisker on and ignores it. Two Y columns in a row each need
their own error column right after them.

This rule lives in `stokesforge_core::compose::series_from_columns` (#257:
`pyst.plot` and the appendix of an analysis apply it too, `x_for` and
`errors_for`);
`AppState::plot_columns` (`stokesforge-app-state/src/state.rs`) only emits the
command and the failure messages, and the context menu only chooses the plot
type and pushes `Action::PlotColumns`. A second
action, `Action::AddSeriesToGraph`, applies the same pairing rule but
re-reads the current `PlotSpec` of an existing graph to **add** series to it
(`Command::SetPlotSpec`) without touching those already there. It serves
the drag and drop from a workbook to an open graph, described
below.

### Dragging a column selection to a graph

A second path to `Action::AddSeriesToGraph`, complementary to the "Plot"
submenu: you **grab the edge** of a block of selected columns, like an Excel
selection, and drop it on an open graph (#160).

**Precondition.** A selection of **whole columns** (row of letters,
corner box, Ctrl+A; non-contiguous included, #159):
`AppState::column_drag_payload` returns `None` for cells, rows or a
header field. The gesture carries **all** the selected columns, in
sheet order.

**Grip.** `app::grid::column_grip_bands` (a pure function, tested alone) places
a thin band (`COLUMN_GRIP_HALF_WIDTH`, 3 pt on each side) on each outer
edge of a block of consecutive selected columns (two
pairs for two separate blocks), from the first header field to the bottom of the
grid. The **row of letters is excluded**: its column edges are used
for resizing (`egui_extras`), which keeps priority. The bands are
placed after the table (so above the cells) but exist only on these
edges: the selection-extending drag of `cell_widget` keeps the whole
surface of the cells. The cursor is `Grab` on hover and `Grabbing` during the drag;
a marker (icon from the icon component + number of columns) follows the
pointer; Esc cancels (`DragPayload::cancel`).

**Payload.** A typed `state::ColumnDragPayload { sheet, columns }` (not a
string), carried by the native mechanism of egui 0.36
through `stokesforge_ui_memory::DragPayload` (#728).

**Target.** Each `Tab::Graph` is wrapped by `app::graph_window::graph_drop_target`
(called by `tab_contents`, the only entry point shared by the dock and the
detached tabs): a hover with an active `ColumnDragPayload` draws a
discreet outline around the graph; a release above it converts the payload
into `Action::AddSeriesToGraph` via `state::drop_payload_action`. Releasing
elsewhere does nothing. The action carries the targeted **layer** (`panel`) and
**does not impose a plot type** (`plot_type: None`): the series take
the type of the **last series** of the layer, `Line` for an empty layer
(`compose::panel_plot_type`). A single undoable command (`SetPlotSpec`).
The targeted layer is the graph's **active layer** (#161, below):
`graph_drop_target` and "Send to" read `published_active_panel`.

### The x' row and dragging rows to a graph (#164, #166)

**The x' row.** Fifth field of the stacked header, **above** the long name
(`HeaderField::XPrime`, rank -5; `HeaderField::COUNT` gives the number of
fields, `rank`/`from_rank` the mapping with the header/data axis): one
**numeric** value per column (`ColumnMeta::x_prime`), entered like the
other fields. An empty text clears it, and a text that is not a finite number
is refused (status bar, nothing is written). `Action::SetColumnXPrime`, copy,
paste, clear and Tab follow the other fields; the mutation remains
`Command::SetColumnMeta` (one undo step). **Import**: subheader role
`x_prime` (`SubheaderRoles::x_prime`, row "x'" of the wizard,
code `X'` of the preview), read with the numeric format of the recipe.
**Metadata**: the metadata window of a column offers, in front of each numeric
value of the file, "Use as x'" (the mini selector: the chosen key
feeds the x' row of this column).

**Dragging rows.** The same gesture as for columns, on **whole rows**
(row-number gutter): `AppState::row_drag_payload` offers it only
if the sheet has at least one x' value. The grip is on the top or bottom edge of a
block (`app::grid::row_grip_bands`, pure, the edges are read from the selection
and not from the painted rows; the gutter stays free), `Grab` /
`Grabbing` cursors, "n rows" marker, Esc. The payload is `state::RowDragPayload`, the target is
`graph_drop_target` → `Action::AddRowsToGraph { axis: RowAxis::Ask }`. **One
row = one series** (`SeriesSpec::row`), named "Row n" on creation. Axis:
a graph **without X** (no series with a column X and no row series) receives
the series on the main X axis of the active layer, without a question; a graph
**with X** opens the choice dialog of `app/confirmations.rs`
(`modal_dialog_with`, called by `StokesForgeApp::blocking_confirmations`): "Create Axis" (default) adds a layer overlaid with
an X axis at the top (`OverlaySpec { x_top, y_right: false }`), "Use Present Axis"
keeps the targeted layer, "Cancel" abandons (`Action::ConfirmRowDrop`). A
single `SetPlotSpec`: a single undo step, layer included. **Menus**: on a
selection of whole rows of a sheet with x' (right-click on a row number,
Workbook menu), Plot creates a graph of rows (`Action::PlotRows`, same plot
types) and Send to sends the rows (same axis question as on drop);
the column menu is no longer offered in this case. Without x', a selection of
rows keeps the menu of the columns they cross for **Plot / Send to / drag and
drop** (`row_drag_payload` is `None`, `status-row-no-x-prime`); the **analysis**
no longer falls back to those columns (#493), see below.

**Analyzing a row (#253).** `Analysis ▸` is active on a "row" curve (right-click
on the curve, Object Manager, Graph › Selection, same menu everywhere) and on
whole rows of the gutter (Analysis menu of the workbook, right-click on the numbers). The
gesture does not analyze the row: it creates or completes the **linked transposed sheet**
("Sheet1ᵀ"), then opens the window on its "Row N" column. The result follows a column
(results workbook, "Replace original data" acts on the column of the transposed sheet,
no series is added to the graph of rows). A group that mixes column curves and
row curves is disabled (`analysis-needs-same-curves`). A text column makes the gesture refuse, naming it by its letter, and so does a Y
column without x' when **others have one** (partial x'). When **no** Y column has
an x' (#493: `AppState::analysis_rows_target`, whole rows of a sheet with a Y
column), the sheet is transposed all the same with x' = 1, 2, 3... (the rank of the
Y columns, "Column number", only in the transposed sheet) and the
"No x' Values" alert is raised after every such analysis (it offers Cancel
Analysis); the right-click of those rows is the rows menu with Plot and Send to
grayed out ("Set x' values to plot a row"), Analysis active. The transposed sheet carries
a band at the top of the grid (`app/transpose_ui.rs`): origin, "Out of date" when the
source has changed, "Values edited" when a value of a linked column has been edited, the list
"Follows: X value / Row number" (#784, `Action::SetTransposeFollow`), a red second line when a
followed value is gone, and Recalculate (Relink with confirmation in the latter case). A
transposition refused by the X values opens "Rows Not Transposed"
(`AppState::follow_rows_offer`), for an analysis as for an extension. Model details:
[`../data-model.md`](../data-model.md), "Linked transposed sheets (#253)".

**Overlaid layers (#167).** Graph › New Axis Layer (Top X, Right Y, Top X Right Y),
also in the right-click of the figure on the layer under the click (#662),
adds, through `Action::AddLayer`, a `PanelSpec::overlay_on` to the base layer of the
active layer. The columns with role **Y2, Y3, Y4** (paired with the nearest **X2, X3, X4** to
their left) go, when the graph is created (Plot) as well as on drop or "Send
to", each to its own numbered layer (X axis at the top, Y axis on the right, own
scales; the axes stack outward, the oldest against the plot
area, #168), reused if it exists. "New Axis Layer" is disabled at four
overlaid layers per cell (`MAX_OVERLAYS`); a layer with two axes takes the first
free number, 0 once the three are taken. A **right axis layer** (`y_right`
without `x_top`) is also what **Y axis: Right** of the series window uses
(#769, `stokesforge_core::compose`): it takes the look of the base left axis,
never its title, range, scale or reference lines. Zoom, pan and the zoom rectangle act on the
**scales**: the gesture, expressed in pixels of the plot area (shared by the
layers of a cell), applies to all the own scales of all the
layers of the cell (X and Y of the ordinary layer; top X / right Y of
an overlaid layer), so the ticks stay aligned. A
linked scale has no framing of its own (`Framing` per scale, `Gesture`,
`GraphView::commit_gesture`). **A single axis**: the wheel (Ctrl) and the drag
over an axis (line and ticks, not its title) frame only that scale
(`commit_axis_gesture`); the target of a drag is frozen at its first
frame (`NavDrag`), so the cursor can leave the axis. The other scales, linked
or not, do not move. The zoom rectangle stays a plot-area gesture. Rendering: `docs/rendering.md`.

**Active layer (#161).** `GraphView::active_panel(spec)`: the last layer
selected, an interface state outside the `.stf` and outside history, carried by the view
(so identical in a detached window), revalidated on read (layer gone:
the first one). It changes on a click, a right-click or the start of a drag in
the plot area of a layer, on the selection of an object of the layer (figure or
Object Manager, `follow_selection`), on a click on the node of the layer, of its
group or of its axes in the Object Manager, and on the **numbered marker** painted
at the top left of the layer's own **cell** (`layer_badges`, #395: the outer cell
rectangle drawn by the render, `GraphView::cell_rect_screen`, so it follows live
handle previews and the contained scale; overlays of one cell side by side in
layer order; a layer not drawn keeps the window corner; never in the export or
the copy). The window publishes the active layer in egui's memory
(`published_active_panel`) for the menus that do not have the view. These follow the
active layer: the drop of columns, "Send to" and Graph › Add Text; the
gestures that designate a point (right-click, tools) target their own layer.

**Between two system windows: no drag (#165).** The drop works within one
OS window (dock or detached window), not from one to the other: under
Wayland the source window keeps the pointer while the button is held, the
graph of the other window sees neither hover nor release, and a real
`wl_data_device` drag and drop would cost several days. Decision: no
cross-window drag, replaced by **"Send to <graph>"**
(`grid/send_to_graph.rs`, fed by `app/graph_targets.rs`), the same `Action::AddSeriesToGraph` as the drop, to
**every open graph**, attached or detached. It sits next to "Plot",
in the right-click of the column letters, in that of any cell of a
selection of **whole columns or rows** (cell, row number,
header field, corner: same menu as the letters, applied to the columns of the
selection, `selection_context_menu`) and in the Workbook menu. From three
graphs on, a "Send to Graph" submenu; with no open graph, the entry is
absent.

### Graph properties

The settings of a graph live in a **floating window, a tree at the left and its page at the right**
(`app::plot_settings::plot_settings_window`), a **modal dialog** (`modal_dialog`, `src/app/dialogs.rs`):
in the foreground, the rest of the interface no longer receives any click, and a
click elsewhere makes its outline flash dark red
(`theme::blocked_flash_color`). Two buttons at the bottom: **OK** (default,
Enter outside text input) and **Cancel** (also the cross and Esc); their
texts come from the catalog (`dialog-ok`, `dialog-cancel`). The
gestures apply live to the graph (preview) but inside a **history
macro** opened when the window opens: OK closes it, giving a
single entry, so one Ctrl+Z undoes everything (`AppState::close_plot_settings`);
Cancel aborts it and restores the previous graph
(`AppState::cancel_plot_settings`). During the macro, undo/redo and
save are refused (`stokesforge-commands`), as are the writes of a
detached window (another sender identity: refused by the session) and the
actions it sends up to the root: `AppState::open_dialog` (every dialog, not
only this one) makes the root refuse them and the window of the gesture say
why in its 5-second band (`app/window_band.rs`, #471). Every
grouped operation ends with `AppState::end_grouped_macro`, which refreshes
the snapshot (otherwise `can_undo`/the label stay stale, issue #22). The window is built
from the same building block as the content windows (`show_window_in_layer`,
`window_header`, `floating_resize_handles`), with the same frame and the same title
bar, and not from a raw `egui::Window`; only the layer order and the
full-screen layer that captures clicks set it apart. This layer is
**invisible**: no dark veil over the rest of the application, so the
graph rendering stays visible during the adjustment (issue #20). The tree
(`plot_settings/tree.rs`, #686) has one row per page: Essentials, Graph, Page, then each
layer with its axes, Reference lines, Legend and Color bar, then Theme. The
parts of a layer hang from its row by the `tree_lines` guides, and the tree
widens with the window. A row names the page, the layer and the axis; choosing it
writes nothing. ↑ and ↓ walk it and skip greyed rows, Tab leaves it (S-K9). The
sub-tabs of an axis page use the strip of the sheets (`tab_strip`, issue #19).
The detached OS
windows, other viewports, are not covered by this blocking. The window
takes no space while it is closed.
It replaces the former fixed panel on the right of the workspace, displayed
permanently as soon as a graph was active. Its state (which graph, which
tab, which axis) is `state::PlotSettings`, in `AppState`; it is opened
by `Action::OpenPlotSettings { graph, tab, axis, section }` (`section`: the
sub-tab of an axis page, Scale when none is named).

**Double-click on the figure** (#113): on an axis, a curve or a graphic
object, it opens their settings (`GraphEvent::OpenAxisProperties`,
`OpenSeriesProperties`, `OpenShapeProperties`, translated by
`graph_window::annotation_interactions`); on a text, it keeps in-place editing;
in the bare plot area, it resets the zoom. In the Object Manager,
every row (graph, layer, groups, series, axes, objects) opens its
settings on double-click. On a graph with several layers, a double-click
on an axis and its context menu open the axis page of the targeted layer,
with the same `Action::OpenObjectProperties` as the Object Manager. The address
is that of the layer in the grid, independent of the rank of the plotted panels.

**Essentials (#686, `plot_settings/essentials.rs`).** The first row, and the
page of every route that names no axis, legend, curve or part: Graph menu
**Graph Properties…**, the toolbar button, a right-click on the graph
background and the graph row of the Object Manager. It shows framed blocks
(Graph; one per axis with settings of its own, mirror sides and the sides an
overlaid layer does not draw left out; Legend)
made of the rows of the detailed pages, in one column, or two when each gets
at least 350 pt. **More…** opens the detailed page (the selected layer's for
Legend); an axis page reached from another page, by **More…** or by its tree
row, then shows the sub-tab last drawn on any axis
(`AppState::axis_section`, kept until the application closes, stored in no
file). The tree scrolls to the row of the page whenever the page changes.
Several axes can write their range in the same pass, so
`BodyOutcome::range_write` is a list.

**Axis pages: four sides (#396).** Under each layer the tree always lists Bottom,
Left, Right, Top, on an ordinary layer as on an overlaid one: an axis is named
**where it is drawn**. Which `PanelSpec` field a side edits, and whether another
layer holds the side, is one rule, `stokesforge_app_state::cell_sides`
(`side_use`, `sides`, `place_of`, `usable_place`), shared with the Object
Manager (`AxisRef::is_mirror` / `blocked` ask it; its visible behavior did not
change). An address in the spec is a **field** (`AxisRef`, `TextTarget`, hit
test of the figure); every opener turns it into a side with `place_of`
(`Action::OpenObjectProperties`, `graph_window::plot_target` for the header of the
context menu).
- Ordinary layer: each side edits its own field; Top is always a mirror, Right
  a mirror while no series is attached to it (a real axis otherwise).
- Overlaid layer (with an ordinary layer to cover): **Top** edits its X axis
  (`bottom`), **Right** its Y axis (`left`); **Bottom** and **Left** belong to the
  covered layer and are greyed out. Its `top` and `right` fields are never drawn
  and never edited. These two tabs carry the layer's **Own scale** box
  (`OverlaySpec::x_top` / `y_right`, on Scale) and, like every ordinary axis, **Show axis** (`AxisSpec::visible`, on Axis).
  With Own scale unticked, the scale fields and Show axis are greyed (tooltip
  `disabled-axis-own-scale-off`) because the layer follows the covered layer.
  Hiding the axis never moves the curves: the scale is kept.
- A side is **taken** when another layer draws there: the Top / Right of the
  ordinary layer while an overlay draws its axis (`x_top && bottom.visible`,
  `y_right && left.visible`) on a mirror; the overlay's Top / Right while the
  ordinary layer displays its mirror; the overlay's Bottom / Left always. Two
  overlays never take a side from each other (their axes stack outward, #168).
  The tab is greyed with a `disabled-axis-side-*` bubble that says who holds the
  side and what to do (S-G1, S-G2).
- The chosen tab falls back, when greyed, to the other side of the same axis
  (Bottom/Top, Left/Right), then to the first available tab
  (`usable_place`, applied by `axes_settings_page` on every frame).
- Conflict: creating an overlay axis at the top or on the right while the
  mirror is displayed (Graph › New Axis Layer, drop of rows with "Create Axis",
  Y2/Y3/Y4 plotting) switches the mirror off **in the same command**
  (`switch_off_mirrors_under_overlays`): one Undo gives both back. An old file
  with both keeps the overlay drawn and the mirror blocked; the model is not
  changed on load, and the mirror tab is available again once the overlay hides
  its axis.
- The hit test reports the field it drew: `hit::AxisSide::Top` for the top mirror
  of an ordinary layer (so a click on it opens the Top tab), `Bottom` / `Left` for
  an overlay's X / Y axis, which `place_of` turns into Top / Right.
- In the Object Manager and the Graph menu, a mirror row is greyed while an overlay
  draws its axis there, and an overlay's axis row is greyed while the mirror is
  displayed; both use `VisibilityTarget::blocked_reason` (the tab bubble's text).
  The Graph menu mirror toggles already went through the same `visibility`, so they
  cannot turn a mirror on under a displayed overlay axis.
- Each axis of an overlay keeps its own colors on the figure: the top axis those of
  `bottom`, the right axis those of `left` (`pipeline.rs`).

**Titles, axis titles and legend** (issue #53): they are targeted like a free
text. Double-click on a title or an axis title → in-place editor
(`app::graph_text_edit::text_editor_ui`, one field; Enter or a click elsewhere confirms, Esc
cancels); on a legend entry, whatever layer its curve is on (#771) → renames
the series (`SetLegendEntryName`,
empty = name derived from the column); on the legend frame, nothing (it has no
text of its own). A drag moves the text (a title or axis title is anchored to the
data: it follows the zoom; the legend is attached to the plot frame from its
nearest corner, `Action::SetLegendOffset`, and stays put when the data are
zoomed, #663); a right-click offers "Edit Text" and "Reset Position" (disabled while
the text is in place), and "Graph" → "Text" → "Reset Text Positions" resets everything
at once. Each confirmed gesture is **one** `Action` (`SetTextAnchor`,
`SetLegendOffset`, `ResetTextAnchors`, `SetTextContent`, `SetLegendEntryName`), so one
`SetPlotSpec`, one history entry; the position is saved in the
`.stf` and applies on export.

**Free texts** (issue #35): right-click in a plot area →
"Add Text" at the clicked point, or "Graph" → "Text" → "Add Text"
(at the center of the first panel). The text is edited **in place**: a field placed
over the text, and above it a color / size / rotation bar
(`app::graph_text_edit::annotation_editor_ui`); Enter or a click elsewhere confirms, Esc cancels.
The field is written **in the rendering frame** (issue #37): centered on the center
of the rendered text, at the font size of the text (body × display scale of
the figure), upright even if the text is rotated. Its placement is the pure
function `stokesforge_render_egui::annotation_field`. Since an emptied text is no longer plotted,
the editor keeps the last known frame. While you type, the field has a light
background; as soon as it loses focus (you adjust the rotation or the size), it becomes
transparent and the **rotated** preview is visible (issue #36); a click in its frame
gives control back to the input. The final size differs slightly after
recompilation by Typst (a `$…$` formula is typeset differently from its source).
Double-click or right-click → "Edit Text" reopen the editor; a click
selects (blue outline), Del or "Delete" removes it; a drag
moves it. The preview lives in the view (`GraphView::set_annotation_preview`) and
the editor state in egui's memory, under the identifier of the view: the same
code for the floating window and the detached window, nothing in
`AppState`. Each confirmed gesture is **one** `Action::SetAnnotation` or
`RemoveAnnotation`, so one `SetPlotSpec` or `EditPlotSpec`, one history entry. The saved
colors are published every frame in egui's memory
(`toolbar::publish_saved_colors`, read through `toolbar::saved_colors`) so that the editor's picker offers them too
in a detached window.

**Graphic objects** (issue #76): four tools of the "Tools" bar
(`GraphTool::Rectangle`, `Ellipse`, `Line`, `Arrow`); a click inserts a
shape of default size (#153): square rectangle and circular ellipse of
48 × 48 px, horizontal line or arrow of 80 px, in figure pixels from
the clicked point. A drag draws the object freely (preview in the view); the
click or release gives control back to the Pointer tool and selects the object.
With the Pointer: a click selects (outline and handles),
dragging the body moves it (Ctrl + drag or middle click + drag moves the view
instead of the object, #318), dragging a handle resizes, Del removes it.
Holding Shift during the resize keeps the on-screen proportions
at the start of the gesture: the opposite corner stays fixed, a side handle keeps
the opposite side and the center of the other dimension. A line or arrow keeps
its initial direction. Without Shift, the dimensions stay free; a shape
that is initially flat stays free because it has no defined width/height ratio.
These gestures are shared by floating and detached graphs. The
"Graph" menu and the right-click on the object: "Bring to Front", "Send to Back",
"Delete Object" (`graph_window::shape_order_buttons`). Each confirmed gesture is **one**
`Action::SetShape` / `RemoveShape` / `ReorderShape`, so one `SetPlotSpec` or
`EditPlotSpec`. The
"object format" part of the `Tools` bar (issue #64, merged by #93;
`object_format.rs`) sets the selected object: stroke color, fill color (disabled for
a line or an arrow; opacity is the alpha of the picker, `#RRGGBBAA`),
thickness. Each setting is a model field set by an `Action::SetShape`
(`StokesForgeApp::format_object`, `app/format.rs`). On the script side: `pyst.add_shape` / `pyst.remove_shape` (`docs/python-and-scripting.md`).

**Exporting the graph** (issue #34): "Graph" → "Export" → "Export
Graph…" menu, Ctrl+E (active graph only), or right-click on the figure (including
in a detached window). An `rfd` picker (SVG, PDF, PNG) proposes
the name of the graph (`state::export_file_name`); the format follows the extension,
`.svg` if it is missing. `app::graph_window::request_graph_export` reads the zoom of the view
(`GraphView::framed_spec`) and pushes `Action::ExportGraph { path, spec }`;
`AppState` writes the file (`stokesforge-render-svg`, Typst text included) and says so
in the status bar. No command: the model is not touched. The
PNG resolution (×1, ×2, ×4; ×4 by default, i.e. 1920 × 1440 px) is set in
"Graph" → "Export" → "PNG Resolution" or in Preferences › Export
(`Action::SetPngExportScale`, kept from one launch to the next:
`preferences.json`, `png_export_scale`, read leniently, a value outside the
list gives ×4). The text of exported SVGs (#162) is set in
"Graph" → "Export" → "SVG Text": **Text** (default; selectable
`<text>`, font named but not embedded) or **Outlines**; the choice is
kept from one launch to the next (`preferences.json`, `Action::SetSvgTextMode`,
no command, no history, no `.stf`) and applies to SVG only; Preferences ›
Export sets the same two preferences.

**Copying the graph to another application** (issue #149): "Graph"
→ "Export" → "Copy Graph" menu, or **Ctrl+C** when a graph window is active in the
foreground (floating or detached), **no object** is selected in it
(series, free text, shape, title or legend: `selected_manager_target`, the
selection of the Object Manager is that of the view) and no input field
has focus (`keyboard_focus_outside_grid`). The clipboard receives the
**same figure in three representations**, offered together: SVG, PNG, PDF,
in this order of preference; the receiving application chooses, and
many prefer PNG. The framing is that of the displayed view (zoom and
pan, `GraphView::framed_spec`); the size, the fonts and the background are those of
the export to a file, and the PNG follows "PNG Resolution". Ctrl+C in a
cell, a sheet or the Project Manager is unchanged: the Project Manager
removes its own `Event::Copy` when it has focus, and `figure_copy` runs
before the panels and the contents, so that a grid visible behind the
graph window does not receive the same event.

Chain: `app::figure_copy::request_figure_copy` (the root, from `ui()`,
or the viewport of a detached graph) pushes `Action::CopyGraphFigure { spec }`;
`AppState::copy_graph_figure` composes the figure **once**
(`stokesforge_render_svg::export_bytes_many`) and prepares the representations
(`take_figure_clipboard`); the root window then offers them
(`StokesForgeApp::offer_figure`, which alone knows its display through
`eframe::Frame`) through `stokesforge-clipboard`. A format that fails alone is omitted
and named in the message; if none is ready, or if the system refuses, the status
bar gives the cause. No command: neither the model nor the history
changes.

Why a separate crate: neither egui (`Context::copy_text`) nor `arboard` can
offer `image/svg+xml` or `application/pdf`, nor several types at once.
`stokesforge-clipboard` carries one backend per display: **Wayland** through
`Clipboard::store_formats` of the `vendor/smithay-clipboard` patch (the worker already
shared with egui-winit, see `vendor/winit/STOKESFORGE.md`), **X11** through an
owner of the `CLIPBOARD` selection (`TARGETS`, one type per
representation, no `INCR`: a representation larger than an X request
is not offered), **Windows** (one registered format per representation:
`PNG`, `image/svg+xml`, `application/pdf`; an offer that holds an OLE object goes
through OLE, see "On Windows" below) and **macOS** (`NSPasteboard`, UTI
`public.svg-image`, `public.png`, `com.adobe.pdf`). Under Wayland the
compositor accepts the selection only from the focused window that has just
received an input: the offer therefore starts from the gesture, and otherwise it is lost without
an error, like the text of egui-winit.

Verified: the composition and order of the three formats, the gesture (selection,
focus, active tab, event consumed) and the menu entry by tests;
X11 against a real server (`cargo test -p stokesforge-clipboard --test it x11:: --
--ignored`, XWayland is enough). **Not run by the CI or here**: real Wayland,
Windows and macOS (the last two only compile,
`cargo check -p stokesforge-clipboard --target x86_64-pc-windows-gnu` and
`aarch64-apple-darwin`). Manual Wayland check: launch the application,
select a graph in the foreground with nothing selected in it, Ctrl+C, then
`wl-paste -l` must list `image/svg+xml`, `image/png` and `application/pdf`
(`wl-paste -t image/png > figure.png` to read a representation).

**Copy Graph with Data** (#576): "Graph" → "Export" and the right-click "Export",
after "Copy Graph"; both entries show their shortcut (Ctrl+C, and Ctrl+Shift+C
for this one, #661, `SHORTCUT_COPY_GRAPH_WITH_DATA`, decorative). Ctrl+Shift+C
on a graph (docked or detached) is this copy: `egui-winit` sends the same
`Event::Copy`, the Shift is the one held in this pass **or** at the end of the previous pass of the viewport (`held_figure_copy_shift`, #709: it forgives a Shift released a hair early, the same in the root with or without a workbook and in every detached graph; its key is private to figure copy and written on every pass, the grid's paste memo is another key);
in a workbook it stays the grid's Copy Full Columns.
`Action::CopyGraphWithData { graph, spec }`
runs the same chain, including the question about an out-of-date calculation,
so the data are taken after a recalculation. Only the SVG carries the
graph payload (`persistence.md`, "Graph payload", #661: the PNG and the PDF are
byte for byte those of "Copy Graph"). The carried graph takes the framing of the image (a view
neither zoomed nor panned leaves the axes on Auto) and keeps its stale warning
even when the image is copied without it; the project does not change. Never
greyed out (#577): with only PDF or PNG ticked, nothing carries the data in an image,
but LibreOffice still gets its object (below). Data over 64 MiB, or that cannot
be built, leave the plain image and an orange message.

**The optional "Editable STF graph" checkbox** (#661,
`CopyFormat::Object`, label and hover `preferences-copy-object`; default state in
the one function `default_copy_object_entry`: ticked since #788, with the Windows note
`preferences-copy-object-note` in plain sight under it (only where the object is copied
alone, `copy_object_only`: the Windows build); an older list without it reads it
ticked, a saved state is kept, and an old `"data"` entry of a trial is skipped by
`read_copy_formats`). It is stored as the last entry of the list but is not a
row: the three images stay the draggable rows (`reorder_list.rs`), the checkbox
sits under them and `normalize_copy_formats` keeps it last. It never counts as
"a format offered": the last ticked image stays locked, the first image is
ticked again if only the object is on, and the checkbox is never locked. Ticked,
Ctrl+C and Copy Graph offer the ticked images **plain** (no data in the SVG or
the PNG) and the LibreOffice drawing last (the OLE object before the plain SVG
picture, #577); status `status-graph-copied-data`. On Windows
(`copy_object_only`) the copy is the OLE object and its EMF alone, like Copy Graph
with Data (`status-graph-copied-object`). Data over the cap or that cannot be
built: the ticked images alone, plain, with the orange
`status-graph-copied-without-data`, on every platform. Unticked: Ctrl+C is
unchanged. Copy Graph with Data and Ctrl+Shift+C ignore it. The receiving
application chooses among the formats; the order is only a preference.

This copy also offers a LibreOffice drawing
(`stokesforge_clipboard::mime::DRAWING`, `Drawing Format` on Windows,
`figure_drawing::drawing_document`): a flat ODF drawing whose frame holds, **in
this order** (measured: with the picture first LibreOffice loses the object),
a `draw:object-ole` (base64 of `ole_object::write(payload)`, #610) and a
`draw:image` with the PLAIN SVG preview (no payload inside; the PNG when the SVG
cannot be drawn; when SVG is not ticked an SVG is rendered for the drawing
alone), at the physical size of the figure. Impress and Draw re-encode a pasted
`image/svg+xml` or `image/png`, data lost, but keep the object of a pasted
drawing byte for byte, through `.odp` and `.pptx`. macOS has no such type.

**On Windows, Copy Graph with Data offers the OLE object only** (#579, lot L4; form
579-3, R1). `AppState::copy_object_only` (default `cfg!(windows)`; the tests of
the other platforms turn it on with `set_copy_object_only`) sends the copy to
`copy_graph_object` instead of the chain above: the payload goes through
`ole_object::write` and the figure through `ExportFormat::Emf`, and
`keep_object_copy` keeps both or neither (a payload over the cap, an object that
cannot be written or a picture that cannot be made, such as a figure over 32 MiB
of EMF, fails the copy with its usual sentence and offers nothing: never an
object without its picture, nor the earlier copy). No SVG, PNG, PDF or LibreOffice
drawing is offered, on purpose: measured in the real Office (note 4442277852 of
#579), Word, PowerPoint, Excel, Impress and Writer paste the object only when the
list is the object and its pictures; a plain image next to it makes them take the
image. Price accepted: OnlyOffice pastes nothing (and cannot reopen the object, `docs/windows.md` § OnlyOffice); elsewhere, "Copy Graph" gives the
picture. `figure_copy.rs` offers `mime::OLE_OBJECT` (naming the stream that holds
the picture, `ole_object::PREVIEW_STREAM`) then `mime::EMF`; `stokesforge-clipboard`
knows nothing of StokesForge and does the rest in `ole.rs`: it reads the class
from the root storage and the user type from `\x01CompObj`, copies the file into
a new one with the picture added as the `Preview` stream (after a paste Office may
start the server only to draw: it reads the picture there), and puts ONE
`IDataObject` (`Agile = false`) on the clipboard through `OleSetClipboard` with,
in this order, `Embed Source` (storage), `Object Descriptor`, `CF_ENHMETAFILE`,
`CF_METAFILEPICT`, `Star Embed Source (XML)` (the whole compound file) and
`Star Object Descriptor (XML)` (LibreOffice's descriptor, checked against an
80-byte capture of LibreOffice copying an OLE object), then `OleFlushClipboard`
at once so that the copy outlives the application and a busy application cannot
block a paste. The size is the frame of the EMF. The status bar says "Graph copied
with its data as an object". Proven on Linux for the two representations and the
descriptors, and under Wine for the clipboard itself (`docs/tests.md`); only a real
Office proves the paste. The menu entry is never greyed, on Windows either.

**Edit this object** (#577, shared with #579): `stokesforge-app --edit-object
<folder>/object.bin [--document <name>]` is started by another program (the
LibreOffice module, later the COM server) on the graph of a document. It skips
`startup::plan`, the first-run marker and `scan_recovery`, opens the project of
the object (`ole_object::read`, else a bare `SFGP` envelope, told by content;
`graph_payload::decode_document` names the graph shown) untitled and clean, and
shows that graph. The neutral core is `state/object_edit.rs` (knows no file, no
LibreOffice, no COM); the file transport is `object_files.rs`, a thread with its
own channels (`ObjectWire`), so no disk work or waiting runs under the state
lock or on the interface thread.

- Ctrl+S, File ▸ Save and the Save button update the document at once, with no
  confirmation (not even for a calculation out of date). The update holds the
  **whole project** (`graph_payload::build_project`, marked with
  `document_graph`), the plain SVG and a 300 dpi PNG of the ORIGINAL graph framed as
  the window shows it, and its size in points. The project counts as saved only
  when the caller answers `delivered`; a `failed` keeps it unsaved; a late
  `delivered` still counts. On Windows (#579) the update also carries the vector
  picture as an enhanced metafile (`ObjectUpdate::emf`, written as
  `preview.emf`; `ExportFormat::Emf` beside the SVG and the PNG, switched by
  `set_object_emf`, on by default on Windows only). An EMF that cannot be made
  (too big) is left out and never refuses the update. The renames of the
  transport are retried for 2 s on « access denied » and « sharing violation »
  (an antivirus holding a file; Windows only; `retry_while_held`); the LibreOffice
  module retries its own for 1 s (`retry_held`), because Windows refuses to replace
  a file the other side is reading.
- LibreOffice on Windows (#612): with both the module and the OLE registration, a
  double-click goes through the module alone (one window; the module answers the
  click), and LibreOffice's « Edit Object » entry still goes through OLE. Writer
  keeps the OLE server running to draw the object: the module puts the object
  back to rest before it rewrites the stream, reads the picture as
  `ReplacementGraphic` (Writer refuses to read `Graphic`) holds Writer's own undo,
  so that one Ctrl+Z takes back one update, and redraws the window, because Writer
  does not repaint a new picture of the same size.
- The cause the caller gives for a `failed` is told in a sentence for the words
  of the COM server (`not-saved`: the document did not keep the change, Ctrl+S
  tries again, Save As keeps a copy; also `save-refused`, `container-busy`,
  `document-closed`, `no-document`: `error-object-*` keys); any other cause (the
  LibreOffice module speaks its own words) goes into `error-object-refused` as
  it came. The work stays unsaved and the window open in every case. A `raise`
  restores a minimised window before it focuses it (`app.rs`,
  `take_object_raise`).
- Closing the window (cross, Ctrl+Q, Quit) sends what is not sent and closes once
  accepted; nothing changed, nothing sent. A failed send (no answer in 15 s, over
  64 MiB, graph deleted) keeps the window and the NEXT close asks the usual
  question. A text being typed on the graph (a title, a note: it lives only in
  the window) is committed first (`commit_view_entries`, for Save, Save As and
  the close). `finish` (the caller's: the document is closing) does the same as a
  close: it cancels a Properties preview not validated with OK, asks the window
  to commit the typed text on its next pass (`take_object_finish_request`,
  `serve_object_finish`, served by the root or a detached graph window) and goes
  on by itself after about 2 s if no window passes (a hidden window on Wayland may
  get none; the wait exists only while a graph text is being typed,
  `set_object_typing`, published at each pass: otherwise `finish` goes on at once). Once
  the update is answered, the server thread itself ends the process (`install_finish_exit`,
  `take_finish_quit_ready`: session shutdown, exit 0 or 10), without a pass of a window that
  may be covered. A `finish` that cannot be carried out (graph deleted, over the cap,
  no picture, update refused) leaves the window open and says why
  (`take_object_finish_refusal`; the file transport writes `finished.txt` =
  `refused <cause>`, the LibreOffice module then creates `gone` and lets the
  document close). `gone` keeps the window, Save behaves as Save As.
- `pending` and `flush` (#579, Word): a container that closes a document drops the
  object with `IOleObject::Close(OLECLOSE_NOSAVE)` after asking `IPersistStorage::IsDirty`
  (false), so a change not sent with Ctrl+S would be lost. While the window holds unsent
  work (`has_unsaved_work`, or a graph text being typed) the server tick publishes it
  (`poll_object_link`, every 250 ms, `LinkEnds::pending`) and `object_files.rs` keeps an
  empty `pending` file in the folder. The COM server then answers `IsDirty` S_OK, writes
  `flush` at once, and its `IPersistStorage::Save` (in place, not a copy) writes `flush`
  again if needed and waits (10 s at most) for the update. Each `flush` file is one
  `CallerEvent::Flush` (it can repeat; `object_flush`): a graph text being typed is
  committed first (the wait of `finish`), then one update goes if there is unsent work,
  and the window stays: no `after_save`, no quit, a Properties dialog not validated with OK
  is NOT cancelled (unlike `finish`). The file is removed once the update is announced
  (`update.txt`) or when the state says none is coming (`LinkEnds::flush_over`: nothing to
  send, an update already in flight, the graph deleted, over the cap, the caller gone). A
  refused flush says the usual message and writes NO `finished.txt`. The picture
  formats of `GetData` (cf=14, cf=3) also flush and wait first: Word asks the picture at
  the start of its own save, before `IsDirty` and `Save`, and PowerPoint just before
  `Close` (third Windows trial: the file kept the old picture beside the new data).
  An update that answers a flush (of `Save`, `IsDirty` or `GetData`) is installed
  (the document shows it) but **held**: no `SaveObject`, because Word asks `IsDirty`
  before its « Save? » question and the answer may be « Don't save ». The
  `SaveCompleted` of a save in place (or into a new storage) answers it `ok`; a
  `Close(NOSAVE)` answers it `ok` WITHOUT storing it (decision 628-3 T1: « Don't save »
  drops the change with the document in every program, the application, which then has
  `finish`, exits and no window stays); a `Close` that saves stores it first (`SaveObject`, then `finish`); held 60 s
  with none of these (« Cancel »), it goes by `SaveObject` like an update of Ctrl+S
  (`HOLD_FOR`). During a `Close(NOSAVE)` no update is ever put into the document, not
  even by `SaveObject`: one that arrives meanwhile is answered `ok` too and dropped
  (`link::update_verdict`, `Verdict::Dropped`). PowerPoint calls `Close(SAVEIFDIRTY)` BEFORE its question
  (#628, decision forms 628-1 and 628-2: PowerPoint decides). A `Close` with a saving option
  probes the document first (`IOleClientSite::GetMoniker` with `ONLYIFTHERE`, the file behind
  it, the Running Object Table, the file stamp: size and modification time, never the creation
  time) and stores the change (so « Save » keeps it). If the document is in the table with a
  local file, the application gets `wait` instead of `ok`, never `gone`, and the server
  follows the presentation about once a second (`confirm_due`, `link::close_verdict`): file
  changed = `ok`; document still in the table = keep waiting with no time limit
  (`CONFIRM_LIMIT`, « Cancel »), `wait` renewed every 10 s; document gone from the table, or
  the table cannot be asked, or the file missing once out of it = `ok` too (« Don't save »
  drops the change with the presentation, the application, which has `finish`, exits). So
  StokesForge only stays open while the presentation stays open after its question. A file
  missing while the document is still in the table is Office renaming its new file over the
  old one: wait. Nothing detectable (new presentation never saved, no moniker, not a local
  file, not in the table at `Close`): `ok` at once, no `wait`, as before. Every container
  takes this path (no host-name test: the probe in `close`). The log carries return codes
  and booleans, never a name. A change made
  less than about 0.5 s (one tick, one look of the transport, one look of the server)
  before Word saves may be missed. PowerPoint: measured on Windows, a graph scaled
  to 50 % KEEPS its scale when its height changes (the shape grows in proportion;
  PowerPoint never tells the server the shape's size). When the
  size changes the server sends the new picture and NO `RequestNewObjectLayout`:
  PowerPoint resized the shape for the request and again for the picture, so a change
  of height counted twice (240 x 150 pt became 241.5 x 216.75 instead of 240 x 180;
  a pasted 480 x 360 graph sent at 480 x 240 became 463.25 x 231.6). Measured by COM
  in PowerPoint and Word 2024: without the request both take the new size once (Word
  is the same either way, the width kept).
- While an update is in flight (sent, deferred or not yet answered), the status bar
  shows it with the work-in-progress building block (S-P1, S-P2; `object_send_work`,
  `status-object-sending-work`), not as a plain notice that fades to "Ready" while a
  COM server answers `wait` (PowerPoint's question, then « Cancel », #628). A close asked
  meanwhile changes the label (`status-object-closing-work`): the cross does not close
  at once, it closes once the document took the graph. Stop (`Action::StopObjectSend`,
  `stop_object_send`) gives up waiting: the transport withdraws `update.txt` if it still
  names that update (`ObjectWire::withdrawals`), no failure is told to the caller, a late
  `ok` still counts, the close that waited is cancelled like a refused one (the next close
  asks the usual question), the window and the unsent work stay
  (`status-object-send-stopped`).
- While a long recalculation has not reached the snapshot (`applied_revision`
  ahead), a send is deferred (status "sending") and goes by itself, once, when it
  ends (`release_deferred_send`, from `finish_recalc` and `poll_object_link`);
  a close or `finish` waits for it. Only the update in flight can refuse a close:
  the late failure of an older one is dropped.
- `raise` (the caller's second double-click on an open graph; the module shows no
  message): the file may hold an xdg-activation token, read by `object_files.rs`
  (`CallerEvent::Raise(Option<String>)`, opaque in the core; the future COM caller
  passes none). On Wayland the SERVER THREAD serves it on the window itself
  (`install_window_raiser`, `main.rs`: `hand_over_activation_token` of the patched winit,
  `vendor/winit/STOKESFORGE.md`, then `focus_window`, which sends
  `xdg_activation_v1.activate` and flushes the connection), because a window fully covered
  by the caller's gets no frame and so no pass; without a token: an attention request
  instead. Other platforms: `follow_edited_object` sends `Focus` + attention in a pass. The module gets the token from GTK 3's
  launch context, inside the click handler, only when GTK 3 is loaded in soffice.
- The graph deleted: update refused, "undo the deletion". Over the cap: refused,
  the old object stays. New Project and Open are greyed (`can_new_project` is
  false while linked; `replace_project_blocked` gives the reason).
- Exit code: 0 at least one update accepted, 10 none, 11 unreadable object.

**Export with data** (#576): every Export Graph… entry opens the Export Graph
window (`Action::AskExportGraph`, `export_window.rs`), then the system picker.
With Include data, `Action::ExportGraph { data: Some(graph), .. }` writes the
same payload as the copy, with the framing of the exported image. Over the cap,
or a `.png` or `.pdf` typed in the picker (only an SVG carries the data since
#688, `ExportKind::carries_data`: the box is greyed for the others), writes the
plain file with an orange message. A PNG with data from an older version is
still opened, with an Info message (`status-figure-old-png`).

**Opening an image** (`state/figure_file.rs`): `Action::OpenProject` of an
`.svg` or `.png` checks the data before anything is asked, then goes through the
same unsaved-work question as a `.stf`. It gives an untitled, clean project
(Save asks where; the image is never written) and the shell shows its graph
window. A drop of such an image, alone, queues it
(`take_figure_to_open`) and the shell sends the same `OpenProject`, in the same
window; a dropped image without data stays data to import. Several files, or an
import, analysis or script in the way, refuse the drop. Nothing is recorded as
recent: there is no recent-projects list.

**Opening a document** (#578, `state/office_document.rs`, `app/document_graphs.rs`):
`Action::OpenProject` of a `.docx`, `.pptx`, `.odt` or `.odp` scans the document
by content (`stokesforge_persistence::office_document::scan`: OLE objects of
#610 and pictures with data of #576, whatever the entries are called) and
decodes each graph once; the row keeps the decoded project, which opening takes
(the document is never read twice). Before anything about unsaved work is
asked: no graph is the « not opened » alert (with the count of the parts of the
document that could not be read); a single graph (a single row, readable) is
**added to the current project** at once, with no question about unsaved work,
the status message naming the document and, in a presentation, the slide; several
rows open the **Open from Document** window (`Action::SelectDocumentGraph`,
`ToggleDocumentGraph`, `SelectDocumentGraphRange`, `SelectAllDocumentGraphs`,
`OpenDocumentGraphs`, `OpenDocumentGraph`, `CloseDocumentGraphs`;
`OpenDialog::DocumentGraphs`). Rows are selected (#623: no box; click, Ctrl+click,
Shift+click, Space, ↑ ↓); Open takes every selected row, a double-click takes
that row alone. Nothing replaces the project and nothing is asked about unsaved
work: the rows are **added** (`insert_document_rows`) in one
`MacroKind::AddDocumentGraphs` group, so one Undo removes them all. Each row is
captured with `NodeCopy::capture_all` over all the children of its root (hidden
books included), made external (its identifiers belong to another project) and
inserted at the project root with one `Command::InsertCopies` of its own (two
decoded projects allocate the same identifiers, so rows cannot share a call);
a name already taken in the project or by an earlier row gets `unique_copy_name`
(`Graph1 copy 1`, case ignored), and each graph keeps plotting the copy of its own
book. The project themes and saved colours are merged into the project's by
`SetProjectThemes` and `SetSavedColors` in the same group (the project's own
first, then the rows in order, the first one kept on a name clash); correction
traces are not carried. The automatic ranges of the rows are written before the
copy, like at loading (#529). The warnings of discarded calculations are said for
every row, and `take_opened_figure_graphs` gives the graph window of each row (the
application opens them after any `OpenProject` or document action). Thumbnails are PNG drawn once when the list opens, from
the data (`stokesforge-render-svg`, twice the pixels of a 96 x 64 point box). A
drop of a document acts like File ▸ Open (`take_figure_to_open`); several files
or something open in the way refuse it; a zip with another extension (`.xlsx`,
`.ods`, `.odg`) opens the same way when it holds graphs and stays data to import
otherwise (not offered by File ▸ Open, not guarded by a test of its own). The
linked object mode refuses it (`disabled-object-edit-add-graphs`).

**Tabs** (`state::PlotSettingsTab`, `plot-tab-*` keys, in English):
"General" (title and its color, background, Text color and Axes color, Font and Text scale), "Plot Area" (layer title,
grid lines), "Axes" (one side of the cell at a time, chosen in the vertical
tree, then the sub-tabs Axis (show, color, title), Scale, Ticks (with the
gridlines) and Labels; see "Axis pages: four sides" below),
"Legend" and "Theme". The series no longer have a tab (#179): they have their
own window, **Series Properties**, described below. The texts of the whole window are `plot-*` keys
of the `en` catalog (tooltip in a `.hint` attribute), following the glossary
`docs/ui-texts.md`; the names that are typed in (titles, series names)
are data, never translated. The theme names and the texts the figure draws by itself
(broken-reference placeholder, « … and N more » line, row series name) are
catalog keys (`plot-theme-*`, `graph-series-*`, `graph-legend-more`, `graph-row-series`).

**Graph texts**: title, panel title, axis label and unit, series name
are composed by Typst and read as **markup** (`docs/rendering.md`
§ Typst (R8)). Each of these fields (`formula_field`) carries on its right a small
greyed help icon (#197, `hover_help.rs`) whose bubble, on hover, recalls
the syntax (`formula_help`, issue #33): `$lambda$`, `$x_2$`, `$"cm"^(-1)$`,
`*bold*`, `\$` for a dollar, and names Typst with the address of its reference.
It replaces the collapsible "Math syntax" memo: the link with the field is
visible and the help no longer takes up height. Any future field that accepts
Typst text (interface side: "Math", #322) goes through `formula_field`; any other hover help, through `hover_help`.
The test `each_reminder_example_compiles` checks that each example compiles. A
series name left empty takes that of the column, displayed as is.

**Graph font and Text scale (Graph page, #545)**: two rows under the global
colour rows (`global_text_rows` in `graph-properties/plot_settings/graph_page.rs`), stored on the graph
(`PlotSpec::text_font`, `text_scale`) and **read by rendering**, not written into
the local fields. **Font** is the same list as the format toolbar (« Graph font »
= the embedded default); **Text scale (%)** takes 25 to 400, Auto = 100 %. Every
text left on Auto follows them (graph and layer titles, axis titles, tick
numbers, legend, colour bar, free texts created since #545); a text whose family
or size was set by hand keeps it, the size absolute (`GraphText`, `stokesforge-plot`: the one place
that decides, see `docs/rendering.md` § Graph font and text scale). The format
toolbar's size shows « Auto (N) » with the size drawn, scale included. The window
is one history step (`GraphProperties`); Cancel writes nothing. The Title fonts
theme family carries both. `pyst.set_graph(text_font=…, text_scale=…)`.

**Every text size is a field of Graph Properties (#545, after the trial)**, an
Auto-capable number field like the Legend page's (`text_size_row`,
`quantities::TEXT_FORMAT_SIZE`): Graph › **Title size** under Title color,
Plot Area › **Layer title size** under Layer title, Axes › **Axis title size**
under the axis title color and **Tick label size** under Show tick labels
(Labels; none on a mirror axis, which follows the opposite one), Legend ›
**Font size (pt)**. Auto reads « Auto (N) », N = built-in size times the graph
scale, in full (the size field is `wide`); a typed size is **absolute** (the
scale does not multiply it, and the field shows what was typed). The tick label
size is `AxisSpec::tick_label_size` (`Option<f64>`, per axis), classed in the
Axes theme family, read through `GraphText::size` for measuring, tick count,
edge reserves and drawing. Both views (toolbar, Graph Properties) edit the same
fields; the window stays one history step.

**Global colors (Graph page, #542)**: Text color and Axes color
(`plot-general-text-color`, `plot-general-axes-color`; the background is the row
above them; they were on the Theme page, form 514-4 V5) are laid out with the
other rows of the Graph page's form (`global_color_rows` in `graph-properties/plot_settings/graph_page.rs`, no
collapsible section, S-L5). A global color is **written into the graph-level
field only** (`PlotSpec::text_color` / `axes_color`, through
`set_text_color`/`set_axes_color`, #550): a part with its own colour keeps it,
and the parts left on automatic follow the global colour (resolution order in
`docs/rendering.md`). Under each row a grey note says how many parts have their own color (`PlotSpec::parts_with_own_text_color` / `parts_with_own_axes_color`, plural key `plot-general-own-colors-note`); the button « Reset Parts to Graph Settings » (`plot-general-reset-parts`, `PlotSpec::reset_parts_to_graph`, below the Font and Text scale rows, greyed when no part has its own color, font or size: `reset_parts_enabled` adds `parts_with_own_font_or_size`) clears those own colors and puts every hand-set font family and size back to Auto in the draft (graph title, layer titles, axis titles, per-axis `tick_label_size`, legend font, color bar font (#614), free texts: family empty and `follows_graph_size = true`; one undo step on OK). It never touches the graph's Font, Text scale, Text color and Axes color, the curves, the graph title's own Title color, the backgrounds, the legend frame or the tick mark colors. The Auto choice of a part's color picker reads « Auto (graph color) » (`plot-color-auto-graph`); the General rows keep « Auto (contrasts with background) ». Light and Dark put every part back to automatic (G2). Painting writes nothing: a value is written only when the user
changed it. Everything stays in the draft of the window: a single history step
on confirmation. `stokesforge_plot::THEMES` (Light and Dark) now only holds the
colors of the two first built-in themes (`builtin_themes`); the old two-button
list of the Theme page and `figure_texts::theme_name` are gone.

**"Theme" tab: the theme manager (#542, S5 of #514)**. The shared picker
(`shared-pieces/theme_picker.rs`: rows Project and Mine, specimen tiles, More themes)
chooses a theme (`AppState::theme_selection`, session state; a theme that goes
falls back to Work). The picker scrolls; the controls stay at the foot of the
page (`graph-properties/theme_manager.rs`, their height measured the frame before because
they wrap): in one wrapping row **Save Theme As…** (the #541 window, from this
graph as the Properties draft holds it: `AppState::spec_for_theme`, never the
model alone), **Rename…** (the Rename Theme window, `rename_theme_window.rs`),
**Update From This Graph**, **Delete**
(destructive look); then the box **Use for new graphs** with its « ? » and
**Apply Theme…**. What each control allows, with the reason when it is greyed,
is `AppState::theme_buttons` (`ThemeButtons`: Rename and Delete greyed on a
built-in and on the Copied Theme; Use for new graphs on a project theme; a library that is
read-only greys what writes it). Library writes (`AppState::rename_user_theme`,
`overwrite_user_theme`) are not in
the history: **Delete of a user theme asks a confirmation**
(`pending_theme_delete`, `confirmations::theme_delete_window`, Cancel is the
default); a project theme is `Command::SetProjectThemes`: a delete is **undoable
and asks nothing**. Opened from Graph Properties, a project change joins the
Graph Properties macro, so Cancel takes it back, like any other change of the
window. A renamed user theme keeps its id and so its use count; a renamed
project theme moves its count (`UserThemes::move_use`). **Apply Theme…**
opens the #541 window **into the draft** (`ApplyThemeWindow::new_into_draft`,
`Action::OpenApplyThemeIntoDraft`): its preview starts from the draft, Apply
puts `themed_spec(...)` into the draft and commits it as any other edit
(no history step of its own; OK keeps it, Cancel of Graph Properties takes it
back), and counts the use. **Use for new graphs** and the Preferences row
**Default theme** (Display › New, choice: None, the built-ins, the user's themes)
are one setting (`Action::SetNewGraphTheme`, `AppState::new_graph_theme`).
The windows opened from the tab (Apply Theme, Save Theme As, Rename Theme, the
delete confirmation) are painted **before** Graph Properties in
`show_edit_dialogs`: Escape goes to the first modal painted, and must close
only the one on top.

**Themes engine (#538, engine only: no screen yet)**. A graph theme is a style
snapshot of a whole graph, applied to other graphs **by families** (#514, forms
514-1 to 514-4). `stokesforge_plot::GraphTheme::capture` copies a `PlotSpec` and
strips every data reference (series columns and names, free texts, shapes,
dragged positions, legend and colour bar row columns, colour bar segments,
group names, stale warning); two graphs that differ only by data give equal
themes. `ThemeFamily` names the nine families (Background, Texts, Title fonts,
Axes, Axis ranges, Size and page, Legend, Curves, Colour bar; stable `key()`),
`ThemeFamilies` is the checked set, and `PlotSpec::apply_theme_families` copies
only the checked ones. Each style field is in exactly one family or in « never »:
the table is the destructuring guard `every_field_has_a_family` at the end of
`theme_family.rs`, which stops compiling when a field is added to `PlotSpec`,
`PanelSpec`, `AxisSpec`, `SeriesSpec`, `LegendSpec` or `ColorBarSpec` without a
class. Shape mismatch: layer `i` of the target takes theme layer `min(i, last)`;
curves cycle inside a layer; grid widths and heights go by index, the surplus
takes the last; free frames go by index with a surplus layer **offset** to the
right of the last frame (`SURPLUS_GAP`), never on the same frame. Axis ranges
carry From and To only (#529); an axis that ends on a log scale with a range
that is impossible for log goes back to automatic. What needs the project lives
in `stokesforge-app-state::theme_apply`: switching grid and free placement
through `frame_sizes::set_placement_in_draft` when the Size and page family is
applied, and the « Add missing layers » option (off by default: only the
existing layers are styled; on: empty layers are added beside or below, like
the theme's own layout). **Themes are lists of parts (#635)**: Colours, Fonts,
Axes, Legend, Curves, Size (`ThemePart`, `GraphTheme::parts`). The families
engine above is what each part copies (`ThemePart::families`), except Colours,
which is one gate, `PlotSpec::apply_theme_parts`: every non-curve colour with
Colours, none without. The software themes (Work, Light, Dark, Slides, Slides Dark)
are complete themes setting Colours, Fonts, Axes and Legend (and Size, #649); a theme without
Curves keeps the curves, the automatic ones follow the background's palette
(`DARK_PALETTE`) and the ones a theme gave return to automatic
(`CurveColorSource`: Automatic, FromTheme, Picked; every gesture that writes a
colour by hand sets Picked). A graph follows a theme of the file by id
(`PlotSpec::theme`); the file carries a copy of every theme used. The windows and
gestures are `stokesforge-app-state::state::themes` (`Action::ApplyThemeToGraphs`,
`ApplyThemeIntoDraft`, `SaveGraphAsTheme`…), one `MacroKind::ApplyTheme` step for
N graphs, `Command::AddGraphThemed` for a new graph (Work by default, #649). The
theme an older graph equals is derived, never stored
(`AppState::refresh_theme_links`). `from_colors` and a record flagged
`colors_only` read as a theme that sets Colours alone.

**Built-in themes (#544, S7 of #514; the picker tiles are #541)**.
`stokesforge_app_state::builtin_themes` is the catalogue, in this fixed order
(the index is `ThemeRef::Builtin`, the key is the stable identity in
`user_themes.json`, the displayed name is the catalog key `plot-theme-<key>`):
Light (`light`), Dark (`dark`), Article (`article`), Slides
(`presentation`), Slides Dark (`presentation-dark`) and Work (`work`), each built with the
ordinary constructors and passed through `GraphTheme::capture` (so it holds no
data). **Light and Dark have a closed frame (#649)**: the top and right axes
are mirrors drawn as plain continuous lines, with no tick marks (major or
minor), no numbers and no title (`PanelSpec::set_frame_closed`, then the
mirrors' ticks off; `set_frame_closed` itself still copies the ticks, the hand
gesture keeps that), and so is every new graph. They set Colours, Fonts, Axes
and Legend. **Article** is Light closed in black and white and sets every part:
plot area 8.5 x 6.4 cm (a journal column), text scale 60 %, nine curves (the
style cycles solid, dash, dot and the colour among black, dark grey `#555555`
and light grey `#999999` shifts by one each block of three, so nine curves are
distinct before the list repeats: apply cycles `theme.series[j % len]`).
**Slides** stays open, sets the software parts and Size (plot area 24 x 16
cm, 3:2; text scale 150 %, thick tick marks; its 3 pt curves are not applied,
Curves is not set); **Slides Dark** is its dark twin
(`builtin_themes::SIZED_PARTS`, shared with Light and Dark). A closed slide: close a Slides graph by hand
and save it as a User theme. **Work** (#649) is Slides' look in the light
colours for working on data: open frame, texts at 150 %, thick tick marks, no
grid, no frame around the legend (D6 of #507), plot area 18 x 12 cm (3:2), no
dark version; it is the first theme of the Default group
(`builtin_themes::DISPLAY_ORDER`: Work, then the catalogue order, so Light and
Dark keep the indices of the predefined colours) and the theme of new graphs
while the user chose none (`builtin_themes::WORK`). The six older built-ins of #514 (Publication,
Publication Wide, Fit + Residuals, Kinetics, Side by Side, Color Map) were
removed by #649: a script naming one gets the unknown-theme error, a
`themes.json` that mentions one drops it silently, and a `.stf` keeps its own
copy. A right axis layer over a closed frame has its own numbers and ticks
(#769). **No built-in
has a grid.** **A built-in never changes (#649)**: there is no override and no
Restore original. Saving "Light" makes the user's own "Light" in User, next to
the Default one (`UserThemes` holds no override; a version 1 file's overrides
become user themes when read). Every theme has an **origin**
(`stokesforge_plot::ThemeOrigin`: Default, User, File); a file copy keeps the
of the theme it came from, names are unique per origin, and the list shows the
origin (`ThemeItem::origin`) only when two copies of the file share a name.
Names of user and project themes are never translated; a user theme may take
the English name of a built-in. Order in the picker (`UserThemes::ranked`):
the first two built-ins **always first**, then every other theme by use count, ties in
catalogue order, then creation order.

**Theme specimens (#543, S6 of #514; the tiles are drawn by the picker of #541)**. A tile
shows what a theme looks like by drawing its **structure and style on reference
data shipped with the application**: `stokesforge_app_state::theme_specimen`.
The reference project (`reference_tree`) is built once, lazily and
deterministically, and is never part of the user's project nor saved: a
« Wavelength » (nm) column with three Gaussian bands « Molecule A/B/C » (a.u.),
and a « Reaction time » (h) column with two groups of three « Conversion »
(mol/L) curves, each with its x' value for a colour bar. Long names and units
are filled, so axis titles that read column variables look real.
`specimen(&GraphTheme) -> PlotSpec` keeps the theme's whole structure and style
and replaces the data layer by layer: 1, 2 or at least 3 ungrouped series give
1, 2 or 3 curves in the theme's series styles, in order; at most 2 groups of at
most 3 curves keep their gradient, name and colour bar segment (the segments of
dropped groups go, and the bar with them when none is left); a layer without
series gets one curve; axis ranges are automatic; annotations and shapes are
dropped. A theme with no curve of its own (Light, Dark, Slides, Slides Dark) is a fresh
new graph in its colours with three Gaussians. The drawing is cached per theme and scaled whole by
`stokesforge_render_egui::drawings` (`docs/rendering.md`).

**Theme gestures and the Apply Theme window (#541, S4 of #514; tiles #543)**.
Copy Theme puts the style of one graph on the application's **own** theme
clipboard (`AppState::theme_clipboard`, never the system clipboard; Ctrl+C
still copies the graph); Paste Theme gives its Style and Size families to the
graphs among the targets in one undo step with no window (never the texts nor
the axis ranges, `theme_window::paste_families`). The targets of the three
right-click entries are graphs only: the right-clicked graph, or the graphs
selected in the Project Manager; folder contents are not included
(`AppState::graphs_among`). **Apply Theme…** opens a window whose state is
`AppState::apply_theme_window` (`theme_window::ApplyThemeWindow`): targets,
chosen theme (`ThemeSource`: the copied one or a `ThemeRef`), ticked families
(Style = six parts with a mixed state, Size, Texts, Axis ranges; a new window
ticks all but the ranges), « Add missing layers » (off) and the **hovered
override** of the preview. Hover first: `shown_theme`, `shown_families` and
`shown_add_missing` are what the preview draws, the choice changes only on a
click. `AppState::apply_preview` is the first target before and after
(`theme_apply::themed_spec`). Apply (`Action::ConfirmApplyTheme`) is the S1
`apply_theme` (one `ApplyTheme` macro, one Ctrl+Z), counts the use of the theme
(`record_theme_use`, so the ranking learns it) and closes; it is greyed with
its reason while no family is ticked. **Save Theme As…** (`SaveThemeWindow`,
`Action::SaveThemeAs`) keeps the style of a graph under a name in **Mine** (the
user library of #539: not undoable, survives a restart) or in the **Project**
(`SetProjectThemes` of #540: one undo step); a refused name says why in the
footer and keeps the window open, and Mine is forced to Project while the
themes file is read-only. Errors go through `errors::theme::error_message`.

The **picker** (`shared-pieces/theme_picker.rs`, one component, #542 reuses it) draws the
rows Project then Mine, two columns by three rows per row group, the last cell
of a full group being the drop-down More themes; the copied theme comes first,
in italics. Each tile draws the
specimen through ONE `ScaledDrawings<DrawKey>` held by `StokesForgeApp` (built at
the first use; the large view of the hovered tile, about 480 pt, and the Apply
Theme preview have their own keys so that the tile and its large view never
rescale each other); `retain_listed` lets go of the drawings of themes that are
no longer listed. The preview draws the real first target through the same set,
at natural size scaled whole.

**Color picker** (`crate::color_picker`): every color of the
window is chosen with a swatch button (`color_field`/`color_button`)
that opens a pop-up window, **collapsed**: palette, "Auto"
when the color can be automatic, saved colors and hexadecimal input
(`#RRGGBB`, or `#RRGGBBAA` with the opacity). The **"Custom color"** box
(a checkbox since S-C5, #227) expands the rest: Save Color and its destination, swatch (saturation ×
lightness square with a hue bar, or **color wheel** with a
value bar; the "Square | Wheel" choice is a set of underlined tabs, `tab_strip`
(#170, point 7) and is kept in egui's memory, `stokesforge_picker_shape`), **opacity**, RGB and HSL input. The picker always reopens
collapsed (`color_picker::custom_id`). This window is an `egui::Area` managed
by `color_button` (and not an `egui::Popup`, of which egui allows only one
open instance: the list of a dropdown menu would close it); it
closes on Esc or on a click outside it and its lists. A transparent color shows on a
checkerboard (in the swatch of the picker). **One palette per use** (`stokesforge_plot::ColorUsage`):

- **curves**: a tool of its own, with a choice of named palettes
  (`stokesforge_plot::CURVE_PALETTES`: StokesForge, Tableau 10, Okabe-Ito readable by
  the colorblind, ColorBrewer Set1/Dark2/Paired, gradients Viridis, Plasma,
  grays), each with its dark and light shades. The palettes live
  in `stokesforge-plot`, so that a future change can color several curves
  at once (palette or gradient);
- **text**: readable inks;
- **backgrounds**: first **"No color"** (`#ffffff00`,
  `stokesforge_plot::TRANSPARENT`), which is also the **default background** of a new
  graph (`PlotSpec::default`): the exported figure has no background,
  to blend into another presentation; on screen, it shows on
  a **white** background painted by the application under the figure
  (`app::graph_window::display_backdrop`), never exported. Then light backgrounds, and dark
  backgrounds (the automatic text turns white, see `docs/rendering.md`). An
  empty background (files written before this default) stays white.

**Saved colors**: "Save Color" keeps the current color
**in the project** (by default: undoable command `SetSavedColors`,
saved in the `.stf`) or **for the user** (file
`couleurs.json` in the StokesForge configuration folder (`STOKESFORGE_CONFIG_DIR`
or the system folder, `docs/application/theme-i18n-system.md`), next to the
import recipes, outside history: `stokesforge_app_state::user_colors`), as chosen
(`state::SaveTarget`). A saved color reappears only in the
palette of its use; right-click on it to remove it
(`Action::SaveColor`/`RemoveSavedColor`). The picker touches neither the
model nor the disk: it leaves requests in a `PickerEnv`, which
`plot_settings_contents` translates into actions.

The color is confirmed at the end of the gesture (click on a swatch, end of
drag, field confirmed, closing), never pixel by pixel. Every new
color setting goes through this picker, with the use that matches it.

**Three ways to open it**:

- **right-click on a component of the graph** (`app::graph_window::graph_context_menu`):
  title, plot area, axis, axis title, curve, legend. A legend entry has its own
  menu (`legend_entry_menu`), whose **Show in Legend** tick (#757) takes the
  entry's curve (on an axis layer too, #771), or the selected curves it belongs
  to; those lines are outlined while the menu is open (`docs/rendering.md`). The other menus are that
  of the targeted object (`object_node_menu`), whose "Properties…" opens the page that
  sets this component (`state::PlotTarget::settings_page`); on the background and the
  plot area: Add Text, Insert Object, Export, Properties…. The component
  under the pointer is found by `stokesforge_render::hit::component_at`, on the
  geometry actually allocated by Plotters (plot area, tick
  areas, title band), not on a reconstruction. An axis is picked on its
  numbers, its tick marks and its line, plus a few points on each side (#385,
  #746), before a curve; the blank beyond is the background. The right-click
  **without** a drag opens the menu; the secondary drag stays the rubber-band
  zoom. Same path in floating and detached windows
  (`graph_view_contents`);
- the **"Graph" menu** of the menu bar, present only when
  the active tab is a graph (`state::active_graph`, tested without a window):
  a "Properties" submenu with one entry per tab, and "Reset Zoom". So no setting
  is reachable **only** by right-click;
- reopening the window on another graph first confirms the draft of the
  previous one.

Closing the window confirms whatever still differs from the model
(`AppState::close_plot_settings`), for example a text field that has not
yet lost focus.

**It edits the `PlotSpec` through a draft, never directly.**
`state::PlotEdit { graph, spec, selected_series }` is a whole `PlotSpec`
held outside history until confirmation. It is the same principle as
`NoteEdit`/`HeaderEdit` (deferred input, local buffer, command sent
only on confirmation), generalized to a whole object rather than a single
field: the panel mixes a dozen small widgets (title, axes,
style of each series, legend) that must all see and modify the **same**
draft. `AppState::begin_plot_edit(graph)`, called every frame by
`app::plot_settings::plot_settings_window` before painting anything, overwrites the
draft only if there is none yet or it was about another graph.
Repainting the same frame on the same graph must never erase input
in progress, and changing graph must never let the draft of the
previous one leak. A draft **with no input in progress** (equal to
`PlotEdit::base`, the model spec it started from) does, however, follow the
model: after Undo, Redo, a script or a column drag and drop,
the window shows the up-to-date spec instead of stale values
that a later confirmation would write back over the undo. `AppState::commit_plot_edit` sends
`Action::SetPlotSpec { graph, spec }` → `Command::SetPlotSpec`, but
only if the draft differs from the current spec of the model (`PartialEq`
comparison on `PlotSpec`, which derives cleanly down to the leaves):
without this guard, releasing a slider that has not moved or losing the focus
of an unmodified text field would stack a history entry identical to the
previous one.

**Anti-inflation strategy for history**, three families of widgets each tied
to a different confirmation trigger, rather than a commit at every
keystroke/pixel:

- **text** (titles, axis labels, colors as `#RRGGBB`): `lost_focus()`.
  The field is modified live in the draft at each keystroke (immediate
  visual feedback), but `commit_plot_edit` is called only on loss of
  focus, exactly like `note_contents`/`cell_widget`;
- **numeric drag** (line thickness, marker size, manual axis
  limits, `egui::DragValue`): `drag_stopped() || lost_focus()`.
  The value changes at each pixel of the drag in the draft, but is
  sent only on mouse release or keyboard confirmation;
- **checkbox / dropdown menu** (scale, visibility, grid, plot
  type, legend position...): a single discrete event per click,
  confirmed at once. There is nothing to debounce, since by construction there is never
  a burst of `changed()` events for these widgets.

Each widget of `graph_properties::plot_settings::plot_settings_contents` (and of its helper functions
`axis_editor`/`series_editor`/`legend_editor`) accumulates into a simple
local boolean `commit`, set to `true` by any widget that has just
finished an interaction; `commit_plot_edit` is called only once, at the
very end of the function, never widget by widget.

**What the window edits**, touching only fields that really exist
in `stokesforge-plot` (read before writing, as requested):

- **Graph**: `PlotSpec::title`, `background`;
- **Plot area** (`PlotSpec::panels`[0] only, see below):
  `PanelSpec::title`, grid of the bottom and left axes;
- **Axes**: the four sides of the cell, Bottom, Left, Right, Top, on every
  layer (#396, "Axis pages: four sides" below): `AxisSpec::label`,
  `unit`, `scale` (`AxisScale::Linear`/`Log`), `visible` (Axis), `grid`
  (Ticks), the
  "From" / "to" limits (#344: **neither an "Inverted axis" box nor an "Auto range" box**;
  "From" and "to" are always editable, show the computed limits as long as
  `auto_range` is true (in display order, the upper limit first
  on an inverted axis), an input freezes both limits (`auto_range` false,
  `inverted = De > À`), the "Auto" button makes `auto_range` true again keeping
  the direction), then the "Ticks" section (tick marks, direction, minor ticks,
  gridlines) and its collapsible "Advanced" block (`tick_length`, `minor_tick_length`,
  `tick_width`, `tick_mark_color`, closed by default, `Form::collapsible`);
  `graph-properties/plot_settings/axes_page.rs`, `axis_editor` and `mirror_axis_editor` (same
  sections, each for itself);
- **Series** (#179: separate window, `graph-properties/curve_settings.rs`; `PlotSettingsTab::Series`
  is no longer in `PlotSettingsTab::ALL` but selects this page in
  `plot_settings_window`: same draft, another title `curve-window-title`, another
  egui identity and another size; opened by the double-click on a curve of the
  figure or on its row of the Object Manager, `Properties…` and Graph › Properties ›
  Series…). A list on the left arranged like the Object Manager (#197, `PanelSpec::slots`):
  a single series is a `list_row` row, a group is a **collapsible node**
  (collapsing hides no curve) whose members are in a `tree_lines` branch;
  Move Up / Move Down under it move **what is selected** (#510): the whole
  group on a group page (`PanelSpec::move_group`, the page stays on it), one
  series on a curve page (`move_series`: its rank in the group, or a jump over
  a whole group). **The selection chooses the page** (#510,
  `PlotEdit::selected_group`, UI state): a group header opens the **group
  page** (`group_page`), a curve the **curve page** (`curve_page`); there is
  no "Edit: This series only / Whole group" choice, and one single highlight
  in the list (the header only on a group page, a row only on a curve page).
  The **group page** has: `group_editor` (the group's **name**, field
  confirmed on loss of focus, empty = "Group n"; **Ungroup**, the series stay
  as single series with their style; **Delete Group**, the group and its
  series; both give the page back to a curve), then **Colors**: the
  **gradient** (#178, always active; the colour bar is not here, it is the
  Color bar page of Graph Properties, #510), then the line and symbol of the
  whole group: the first member is edited and what changes is copied into each
  member (`propagate_style`); the colors are not offered (the gradient gives
  them, #213). The Symbol section shows if at least one member draws symbols, with the values of the first of them, and `propagate_style` copies shape, size and density only to the members that draw symbols (#547). The **curve page** has the fields of one series
  (`series_curve_editor`: name, plot type, Bins or Width, Y axis, error
  columns, Show in legend), its **group** (dropdown None / group name / New
  group, and "Leave Group" which detaches it; group created on simultaneous
  add, #177; entering a group places the series after its members), then its
  own line and symbol (`series_style_editor`), colors editable (they override the gradient, hover `curve-color-overrides-gradient`, #510 D4), greyed with their
  reason only while the bar gives them. The fields of a page carry a
  `TargetPage` key (`stokesforge_widgets::target_page`) that tells a group page from a curve page.
  Gradients:
  provided (`GRADIENT_PRESETS`), saved (project or user, suffix
  "(Project)" / "(User)", Delete button disabled outside a saved gradient) or
  custom with N colors (name + target + Save). Each entry of the list
  shows its colors (`gradient_swatch`) before its name, and the dot can be clicked like the name; the band below
  shows that of the group. It is applied **as soon as it is chosen** (or as soon as a
  stop changes), without a button: it spreads the colors in the order of the
  draft's list, which OK confirms and Cancel undoes. The **group remembers** its
  stops (`PanelSpec::group_gradients`, in the `.stf`): the list re-reads the
  choice from it (`identify_choice`), **empty** (and the band disabled) as long as none has
  been chosen; a series that joins the group (`set_series_group`) receives its
  color. In the Object Manager, the node under the layer is called "Series"; a
  group there is a **parent node like the others** (#197): collapse triangle
  (initial collapse = that of "Series", #139), mixed visibility box that
  controls only its members (`VisibilityTarget::SeriesGroup`), name editable in
  place (F2 or Rename, Enter confirms, Esc cancels), selection (the `GraphView`
  keeps `selected_group`, valid as long as the series that designates it is
  selected; the handles of all its curves are painted), double-click
  = series window opened on its first series, right-click
  (`object_node_menu`: Select Members, Rename, Move Up / Down, Ungroup, Hide,
  Delete, Properties…; on a curve, Group gathers the selected curves of the
  layer into one new group, Object Manager only, #720). In the series window, the group header follows the
  same rule (#208): highlighted when its group page is shown, a click
  chooses that page (#510); the double-click of a group in the Object Manager
  opens it. Del deletes the group **and its series** (the
  gesture distinct from dissolving it); Ctrl+↑/↓ moves it as a block. Actions:
  `RenameSeriesGroup`, `GroupSeries`, `UngroupSeries`, `MoveSeriesGroup`, `MoveSeries`,
  `RemovePlotObject`.
  Former description of the list: (`egui::ScrollArea` bounded in height,
  `selectable_label` per series, label `state::series_list_label`: the name
  of the series if set, shown as the legend renders it (#766), otherwise the long name of the Y column, otherwise
  its node name, otherwise the `graph-series-broken-reference` placeholder:
  `stokesforge_core::series_label` returns data (`SeriesLabel`: `Text`, `Row`,
  `Missing`) and `figure_texts::series_label_text` phrases it), then, for the chosen
  series: `SeriesSpec::name`,
  `plot_type` (`PlotType`, all variants except `Unknown`, see
  below), `visible`, `show_in_legend`, `line` (`LineSpec::color`, `style`,
  `width`) and `symbol` (`SymbolSpec::shape`, `size`, `every`, `color`; the whole Symbol section is drawn only when `plot_type.draws_symbols()`, hidden values kept, and « Symbol every » is greyed with `disabled-symbol-every-no-shape` when the shape is None, #547); under the plot
  type, **Bins** (`histogram_bins`, whole number 1 to `MAX_HISTOGRAM_BINS`,
  written through `BinCount::new`) for a Histogram series only, and **Width
  (X units)** (`bar_width`) for a Bar series only (#359). Width follows S-C4:
  an emptied field or the word `auto` gives `None`, shown in gray as
  "Auto (<width>)" with the value of `stokesforge_core::resolve::bar_width`;
  a finite value above 0.000001 fixes it. They are on the curve page (this curve) and on the group page when EVERY
  member has that type (hidden on a mixed group, #510 D2: `series_group_editor`,
  copied by `propagate_style`); the plot
  type stays per series. Both go through the draft and `commit_plot_edit`
  (one history entry per validated entry); then **Y axis: Left / Right**
  (#358, #769): the choice moves the series between the ordinary layer and a
  right axis layer of the cell (`compose::move_series_to_side`, a new layer when
  there is none; several right axis layers are listed by layer number), at the
  end of the target layer, keeping colour, style, name and visibility; a grouped
  curve leaves its group. The group page moves the whole group with its name,
  gradient and color bar segment (`move_group_to_side`). An emptied right axis
  layer stays once the change was confirmed with OK; before OK, going back
  leaves nothing (`PlotEdit::side_moves`: straight back restores the draft
  exactly; after other edits the curve takes its rank and group again and a
  layer created in the window goes, its mirror coming back). One draft edit (one Undo); the page and the selection follow.
  **Right** is greyed when the cell is full and has no right axis layer, the
  whole field on a layer with its own X axis. Nothing writes
  `SeriesSpec::axis = Right` from the application any more; `pyst` `axis`
  still does. Then **Y error** and
  **X error** (#360, `SeriesSpec::y_error` / `x_error`): "None" first, then the
  other columns of the Y column's worksheet
  (`stokesforge_app_state::analysis::error_candidates`, plus the column
  already in use if it sits elsewhere). Choosing one, or None, goes through the
  draft like any field (one history entry). **Per series, never copied to the
  group**: an error column is data, not style, so it is not on the group page. Not shown for a "row" series (#166) nor for a Histogram. Deleting a
  column that serves as error breaks the whole series (`MissingRole::YError`),
  exactly like deleting its X column does (invariant 10: the series degrades,
  it does not crash);
- **Legend**: `LegendSpec::visible`, `position`.

**`PlotType::Unknown` never appears in the dropdown menu**, but a
series that carries it is still displayed: the plot type field becomes a
read-only text ("type unknown to this version, not editable"),
the rest (name, visibility, style...) stays editable as usual. This is
invariant 10 ("a data defect degrades, it does not crash") applied
to this window: offering `Unknown` in the list would suggest that one can go back to
it, whereas nothing can rebuild a variant of which this reader
knows only the name and raw bytes (C5, level 2,
`guide-de-correction-robustesse.md` §F3).

**What is not done**, explicitly out of scope for this work package:

- **no adding/removing of a series from the window**:
  that remains the role of the "Plot" submenu and of the drag and drop already
  described above (cells of the grid have their own gestures, below);
- **zoom/pan are not part of it, and must never be**:
  `stokesforge_render_egui::ViewState` lives on `GraphView`, outside the `PlotSpec`
  (`docs/invariants.md`, `.claude/rules.md`): this window has and will have
  no navigation field; confusing the two would break the rendering/model
  boundary that the whole rendering work package upholds.


## Rules shared with rendering

Two rules are **not** rewritten in the interface (issue #25):
the syntax of the `#RRGGBB[AA]` colors (`stokesforge_plot::parse_hex`, of which
`color_picker::parse_hex` is only an adapter) and the displayed name of a series
(`stokesforge_core::series_label`, called by the legend **and** by the list of
series of the graph properties through `series_list_label`). The RGB/HSL
transformations remain specific to the picker.

## Grid of cells (#357)

A graph is a grid of **cells** (`PanelSpec::row`/`column`); a cell holds an
ordinary layer and its overlay layers. Two gestures add a cell, one deletes it;
all three are a single `Command::EditPlotSpec` (one undo step), with the reasons
`PlotEditKind::AddCell` and `RemoveCell`.

- **Layout > New Layer Beside > Left / Right / Above / Below** (`Action::AddCell`, empty
  `columns`), on the **active layer**'s cell. Greyed out when the grid would pass
  `compose::MAX_GRID_CELLS` (256, the size the renderer lays out as declared).
- **Columns dropped on one of the four bands** of the figure
  (`GraphView::drop_place` in `stokesforge_render_egui::edge_band`, band
  `EDGE_BAND_WIDTH` = 24 pt, widened to `MIN_EDGE_BAND_PX` screen pixels on a sparse screen by `edge_band_width`; painted during the drag by `GraphView::paint_drop_places`):
  each band is cut into `BandSegment`s (`GraphView::band_segments`: one per row or column of a regular grid, one per band in Free placement), drawn as pale strips, the one under the pointer filled. A segment is a grid **position**, not a graph: row `k` at the outer column for the left and right bands, column `k` at the outer row for the top and bottom ones (`DropAnchor::Cell`); the drop opens the new column or row there (`compose::insert_cell_at`, `MoveTarget::NewLine`) whoever sits at that position, the moving graph or a hole included, so the new line opens at the row or column drawn. Only a Free figure, which has no grid, anchors on the layer nearest the pointer (`DropAnchor::Panel`). The bands are mitred at 45 degrees in the corners like a picture frame (`band_polygon`): in a corner square the nearer edge decides, no band takes it whole, and the hit test (`polygon_contains`) is made on the very polygons that are painted, so drawing and drop cannot disagree (`DropPlace::segment`). The top band is at the figure's very top, over
  the title, #503. Dropped on an **internal line** between two graphs (`stokesforge_render::grid_line_at`, the reach of the resize handles), the new cell goes between them (#504, one mechanism for both gestures): the line between columns `n` and `n+1` at row `r` is `NewLine { row: r, column: n, side: Right }` (rows likewise with `Below`), a position like a band's, so a hole or the moving graph on either side needs no special case; it is shown as a bar as thick as a band (`EDGE_BAND_WIDTH`), centred on the line, filled like the active band. While columns are dragged, a floating graph window not in front that keeps the pointer for `SPRING_LOAD_DELAY` (`stokesforge_app_state::spring_load`, timer per window kept in the egui memory by `spring_load_raise`, `graph_window.rs`) is raised with `Context::move_to_top`; the end-of-frame resync of `floating_tabs` follows. Detached windows are out of reach. The series are planned like a drop on the graph
  (`AppState::add_columns_to_spec`, plot type of the reference layer); the Y2-Y4
  role layers go on the **new** cell. Without a Y column: `error-add-no-y`, no cell.
  Detached windows go through the same `graph_drop_target`.
- **Object Manager > layer > Delete** (and the Delete key after choosing the
  node) removes the cell and its overlay layers; on an overlay layer, that layer
  only. The last cell is refused (entry greyed, `error-last-layer`).

`compose::insert_cell` (#394): Right inserts a **whole grid column** after the
reference cell's (every cell at a greater column moves +1, whatever its row, with
its overlays; the other rows get a hole where the new cell is), Below a whole row;
the new column (row) takes the **frame** width (height) of the reference cell, so
the new plot area is exactly the reference's (4/3 stays 4/3) and the figure grows
by that frame plus the new cell's bands. The new layer is appended last, so
existing indices do not move. `compose::remove_cell` removes the column (row) a
deleted cell leaves empty, with its frame, so the figure shrinks by that column's
outer width; a column (row) that still holds a cell stays, with a hole. It resets
the graph `title_anchor` when layer 0 goes (it is in the frame of the first
layer).

### Graph size (#394)

A graph stores the **plot area** (the frame) of each grid column and row
(`PlotSpec::frame_widths` / `frame_heights`, points); the margins, the axis bands
and the title band are added around it. Adding an axis or a title grows the
image, never the frame; see `docs/rendering.md`, "Figure size, frames and bands".

- **Graph Properties > Page** (#426): the "Figure size" first (the
  frames plus the bands the figure has now, `FigureLayout::size_with_frames`,
  two fields and the padlock shared with the Page Layout Mode strip), then the
  Layer Placement. The plot area rows are in the closed **Advanced** block
  (`plot_area_rows`; the written exception of S-L8): one field per column
  ("Plot area width (cm)", "Plot area width, column 2 (cm)"…) and per row
  ("Plot area height…"), in the unit of Preferences > General > Length unit (cm
  by default, mm, pt, in; `length_unit::LengthUnit`, the file keeps points). The
  stored model is the same as before the move. The fields edit the draft of the window like
  the others (one undo step for the window); a graph from an old file is first
  given the frames it is drawn with (`frame_sizes::set_size_in_draft`, from the
  published `FigureLayout::frame_widths`), so the other plot areas keep their
  size. The fields are `quantities::frame_size` (36 to 2000 pt, wide enough for
  six digits).
- **Total size (#407).** **Figure size** is two editable fields `[width] × [height]`
  and a padlock (`total_row`, `type_total` in `graph-properties/plot_settings/size_page.rs`;
  `quantities::figure_total`). Typing one calls `frame_sizes::set_total_in_draft`
  (`stokesforge_render::pipeline::fit_figure_size`: every frame in proportion,
  bands untouched; a Free graph scales frames and positions about the corner of
  the layers) on the draft, so the frame fields read the new frames the same
  frame, and the commit is one `SetPlotSpec`. A value outside the range the fit
  reports is brought to its nearest end: the field turns orange with the bubble
  `plot-size-total-raised` / `-lowered`, a note the panel keeps for 2 s and lends to
  the field (`TotalNote`, #755) (the minimum shown **rounded up** in the
  unit, so typing it back is accepted). The padlock is `PlotEdit::size_lock:
  Option<SizeLock>`: window state like `selected_series`, `None` when the window
  opens, kept by the draft realignment and Undo, never in the `.stf`. Closed, it
  holds the height / width ratio of the image at that moment, and a typed total
  sets the other axis from the **applied** value (`set_total_in_draft`'s
  `lock_ratio`). The ratio never goes stale: the one place that knows the image
  (`total_row`, once per frame) calls `SizeLock::follow` with the image size, and
  any change nobody announced (a frame field, a frame drag, Undo / Redo, Left,
  Top, a title or an axis) takes the ratio again from it; what a typed total
  does itself, a raise included, is announced by `adopt_next` and keeps the
  ratio. `pyst` sets the same with `figure_width` / `figure_height`
  (`docs/python-and-scripting.md`).
- **`Action::SetFrameSize { graph, axis: FrameAxis, index, size }`**
  (`PlotEditKind::ResizeCell`, "Resize Plot Area", one `EditPlotSpec`, one undo
  step) fixes a legacy graph, clamps the size to `[MIN_FRAME_SIZE,
  MAX_FRAME_SIZE]` and sends nothing if the size is unchanged or outside the grid.
  The mouse handles of the outer boundary of a cell (#394) are gone (#426): a grid
  is pulled with the mouse only in the Page Layout Mode, which commits
  `Action::SetGridFrames` (all columns and rows at once).
- **Advanced › Figure size, Left, Top (#405).** The Page page has a closed **Advanced**
  block (S-L8, `Form::collapsible`) at the bottom with **When axes are added**:
  Grows with the axes (default) / Fixed (`PlotSpec::fixed_figure`; reserve of one
  axis per side, see `docs/rendering.md`), after the plot area rows, which also
  hold **Plot area, from the left edge** and **from the top edge** (`quantities::figure_offset`, Auto when
  empty, never below `FigureLayout::min_left` / `min_top`: a smaller value is
  raised and the field's bubble says why). While a Fixed figure is bigger than
  its reserve, a note on that page says so (`status-figure-grew`, also put in the
  status bar when the change is made). All edits go through the draft
  (`frame_sizes::set_fixed_in_draft`, `set_offset_in_draft`: a legacy draft is
  given its frames in the same edit). Left and Top are typed here (or set by `pyst`); the mouse
  handles of the figure's left and top edges (#405) are gone (#426), and with
  them `Action::SetFigureOffsets`, `PlotEditKind::PlaceFigure` and the window's
  pulled-edge growth (`anchor_shift`). The status
  warning of a Fixed figure that grew in the window is given again when the
  window closes (`figure_grew_in_window`), the macro's own notice would hide it.
- **The window follows the figure.** `FigureFollow` (`window_placement.rs`, shell
  only, invariant 2) records the figure size each graph window published
  (`published_figure_size`) and the display scale of its view. When the size
  changes (a cell added or removed, Undo and Redo, the Size fields, an axis or a title that makes the image grow, `pyst`), a floating
  window grows or shrinks by the difference at the scale it had, top-left fixed,
  to the right and down, clamped to the **visible** part of the workspace (the scroll area's viewport, with no fixed cap such as 1920 × 1080 (#582), so the title bar and buttons stay reachable; beyond it the window stops and the figure is contained, and the window follows the CONTAINED figure on the other side too (no blank band; `FigureFollow::resize`, with the scale from before the clamp kept so Undo restores it); `floating_room`, `viewport_room`); a
  detached OS window does the same through `ViewportCommand::InnerSize`, clamped
  to the monitor (`follow_figure_in_viewport`). A maximized window does not
  resize (the figure is contained; it keeps its record so that restoring resizes
  nothing). The first frame of a graph after opening or loading a project has
  no previous value: no resize (`figure_follow` is cleared with the windows).
- **Legacy graphs (G7).** Opening one changes nothing and writes nothing. Its
  first edit, whatever it is (a field, a title, an axis, a layer, a curve), fixes
  the frames it was drawn with in the very command of the edit
  (`AppState::with_fixed_frames`, `frame_sizes::fix_from`); where the cells of a
  column or row had different frames, the largest is kept, so the figure (and
  its window) grows by the difference, at that first edit only (#742: chosen
  over shrinking a plot area). Add Layer and Delete
  fix them before they edit the grid.
- A new graph is created legacy and fixed at once (`frame_sizes::fix_new`), so
  its figure is exactly 480 × 360 pt, explicit; a title added later grows the
  figure by its band (`pyst.plot` included). The default theme then sets its
  size (Light, Dark, Article: plot area 241 × 181 pt, 8.5 × 6.4 cm rounded to
  whole points; Slides: 680 × 454 pt; trial of #649), so a graph made in the
  application starts at its theme's size and a script's graph at 480 × 360. Beside / Below layers have the frame
  of their reference layer. `pyst` sets the plot areas with `plot_width` / `plot_height` and the whole image with `figure_width` / `figure_height`.

**Indices that follow a removal** (and its undo): `ViewState::remap_panels`
(framings), `GraphView::remap_layers` (active layer, selection, gestures in
progress), driven by `StokesForgeApp::follow_layer_changes` with the exact map of a
deletion (`compose::remap_after_removal`) or, for Undo/Redo, the content match
`compose::remap_between`. The new cell becomes the active layer.

### Free layer placement (#398)

**Graph Properties > Page > Layer placement** chooses **Regular grid**
(default, everything above) or **Free** (`PlotSpec::layer_placement`,
`frame_sizes::set_placement_in_draft`, in the draft like every field: one undo
step for the window). Grid to Free leaves every plot area where it is drawn and
the image as it is (`render_svg::free_frames_from_grid`, a legacy graph is given
its frames first). Free to grid is `compose::set_grid_placement`: layers whose
vertical extents overlap share a row, left to right inside a row, then each
column takes its widest frame and each row its tallest.

In Free, **Page** shows the **Figure size** first and the Layer Placement. The
**Plot area** page of each layer holds its **Layer Background**, **Position,
left**, **Position, top**, **Plot area width** and **Plot area height**, and a
note (`free_layer_rows`, #686). Width and Height are the plot area
(`quantities::frame_size`, 36 to 2000 pt). The two positions are **stable page
coordinates** (`frame_sizes::free_fields`): exactly the stored
`FreeFrame::left` / `top`, in the Preferences unit, so a value is read back as
typed, a layer that does not move keeps its numbers whatever the others do, and
they can be negative (`quantities::free_position`, the `±MAX_FIGURE_EXTENT / 2`
range of `FreeFrame::sanitized`). The origin is the top-left corner of the image
at the moment the graph went Free (`free_frames_from_grid`), so right after
switching the numbers are the former distances from the image edge. Top does not
include the graph title band, so showing or hiding the title changes neither the
stored nor the shown numbers (with a title, the first Top reads the band less
than the old distance). The image still surrounds the layers (it may grow on the
left or above). The figure Left / Top and the per-column and per-row fields are
hidden and stay stored for the way back. **Figure size = Fixed** applies per
layer. A click activates the layer drawn under the cursor, found from the drawn plot
areas, never from grid breakpoints.

**Mouse gestures (#398, #426).** `docs/gestures.md` has the matrix. A layer is moved
and resized with the mouse only in the Page Layout Mode (`layout_mode.rs`, geometry in
`stokesforge_render::free_gesture`; magnets snap its edges to the other layers',
Shift: none); the old gestures of the Pointer tool (a plain drag in the plot area
moves the layer, its outer boundary resizes it) were removed in #426, with their
cursors, so outside the mode the plot area of a Free layer behaves like a Regular
graph's: a plain drag does nothing. The mode signals `GraphEvent::LayoutEdited`,
which `graph_window.rs` turns into `Action::SetFreeLayout` (one `EditPlotSpec`,
`PlotEditKind::MoveLayer` when only positions change, `ResizeLayer` when a size does,
`ResizeFigure` when the page does). On a **Regular Grid** the outer edge of the first and last row and column, over a graph, is a handle too (#505): `GraphEvent::GridFramesEdited` carries the new `slack` (`Some` only for that gesture), `Action::SetGridFrames { slack }` writes `PlotSpec::grid_slack` with the frames (`Resize Plot Area`), and the empty space is drawn inside the figure with a dashed page outline. Rule P1: the page size changes through the page tools (Figure size, Fit Page to Layout), in Free through a graph box moved, nudged or resized past the page (#512: `free_gesture::moved_box` and `nudged_box` return the grown page, `LayoutEdited` carries it, `Action::SetFreeLayout` keeps the gesture's label `Move Layer` / `Resize Layer` even when the page grows, and the typed Figure size is its own `Action::SetFreeFigure`, `Resize Figure`) and through an outer edge pulled outward or the Alt-held "row alone" drag of an internal line (P2; Shift is snap off everywhere): they eat the slack of their side first, then the page grows by the rest (#512; the slack is screen only, the export keeps the space). The history label stays `Resize Plot Area`; `set_grid_frames` does not announce the edit to the padlock of Figure size (`adopt_size_lock` stays for `figure: true`), so the lock takes the new proportions from the new image. The strip and the Layout menu have **Fit Page to Layout** (`Action::FitPageToLayout`, `PlotEditKind::FitPage`, `frame_sizes::spec_fitted_to_layers`): Grid clears the slack, Free sets `free_page` to the bounding box of the graph boxes (`free_gesture::page_fitted_to_layers`; the margin of a new figure is already in the boxes, `FIT_PAGE_EXTRA_MARGIN` adds none); nothing to fit sends nothing. There are no page corners (#512): the four L-shaped handles were removed on purpose, by the user's decision, and are never to be reimplemented. `stokesforge-render-egui/src/handle_follow.rs` (the follow of the dragged handle, the zoom-out at the edge of the drawing area, the rule that nothing shrinks while the pointer is outside) and its host plumbing (`GraphView::handle_drag_rect`, `set_layout_contain`, `advance_handle_drag`, called from `graph_window.rs`) serve the outer edges and Alt lines of a Regular Grid and the moves and resizes of Free graph boxes (`free_follow`: the leading edge of the box is the handle, the anchor the opposite page side, chosen live for a move). **Fit Layout to Page** (`Action::FitLayoutToPage { graph }`, `PlotEditKind::FitLayout`, `frame_sizes::spec_layout_fitted_to_page`; strip and Layout menu, the padlock plays no part) is the inverse of Fit Page to Layout: the graphs scale to fill the page, which keeps its size (Grid: `grid_gesture::layout_fitted_to_page`, one factor per axis through `scaled_axis`, slack to 0; Free: `free_gesture::boxes_fitted_to_page`). Always one factor per axis, padlock open or closed; nothing to do sends nothing. On a **Regular Grid** (#491) a drag that starts inside a graph, off
every handle, and the arrow keys move that graph: `GraphEvent::GridCellMoved` becomes `Action::MoveGridCell`
(one `EditPlotSpec`, `PlotEditKind::MoveLayer`), whose work is `compose::move_cell` (to a cell: swap or
hole; or `MoveTarget::NewLine` at a grid position, or `Beside` the cell of a layer, a new column or row made by `open_line`, the same code as
`insert_cell`; the new line takes the **moved graph's own** column width / row height (`sized_like`, #512), where `insert_cell` uses the reference's); a column or row left empty goes through `close_empty_lines`, the collapse `remove_cell`
uses too. A release on an internal line between two graphs is a `MoveTarget::Beside` too (`GraphView::drop_place`, #504), so it is the same single `MoveLayer` step. Only the `row` / `column` of the moved layers change, never the layer numbers. The four edge bands
(`stokesforge_render_egui::edge_band`, #503) are shared with the drop of workbook columns in `graph_window.rs`.
`FigureFollow` also remembers the image's origin (`free_origin`):
`observe` returns a step when the origin moves while the size stays, and the
shell moves the floating window by the shift at the kept scale
(`FigureFollow::origin_follow`, `shifted_corner`); Undo and Redo go through the
same path (`AppState::placement_step_revision` is gone, #426). A detached OS window follows the same moves
(`follow_figure_in_viewport` sends `ViewportCommand::OuterPosition`, kept on the
monitor); on native Wayland the client does not know where its window is
(`outer_rect` is `None`): nothing is sent and the window stays where it is.
Anything that maps a rank of
`DrawnPlot::panels` to a layer goes through `.index`, never the position.

**Stacking and Background (#398, batch 2a).** Overlapping layers are drawn in
stacking order (`FreeFrame::stack`, ties: creation order). **Bring to Front** and
**Send to Back** (`compose::bring_to_front` / `send_to_back`, rewriting the keys
of all cells to `0..n`) keep the layer numbers; they are in the right-click of a
layer (plot area or blank figure: the active layer) and in its Object Manager
node, only in Free, grayed out with a reason when already in front / at the back.
`Action::BringLayerToFront` / `SendLayerToBack` / `SetLayerBackground` are each
one `EditPlotSpec` step (`PlotEditKind::BringLayerToFront`, `SendLayerToBack`,
`LayerBackground`). A layer added beside is created in front. **Layer Background** is
a color field on the **Plot area** page of a layer (Free only): **Auto** by
default, see `docs/rendering.md`. Going back to the grid drops the stacking keys
and keeps the colors.

**Layout menu and selection of layers (#398, batch 3).** The **Layout** bar menu
and the right-click's `Layout ▸` (`docs/menus.md`) hold Layer Placement, New
Layer Beside, Align, Same Width / Height, Distribute, Bring to Front / Send to
Back and Delete Layer. A Shift + click on a layer (plot area or badge) toggles its
cell in the **selection of layers**, stored in the view
(`GraphView::extra_layers`, base indices in click order; the active layer is the
reference and is never listed) and published each frame like the active layer
(`published_layer_selection`) for the bar. `Action::ArrangeLayers { graph, active,
extra, arrange }` acts on `compose::arrange_targets`: the selected cells, or every
cell with fewer than two selected; Align and Same by frames, Distribute by outer
rectangles with the extremes fixed. Each is one `EditPlotSpec` (`AlignLayers`,
`MatchLayerSize`, `DistributeLayers`); `Action::SetLayerPlacement` (`LayerPlacement`)
switches Regular Grid / Free from the menu. A curve hidden by a layer in front of
its cell shows no selection handle there (`hit::hidden_by_front`,
`GraphView::series_handle_centers`). Undo and Redo are read in the same frame as a drag's release
after the drag is committed (`collect_shortcuts_deferring_history`), so Ctrl+Z
undoes the drag.

**Add Layer Beside** in Free writes the frame of the new layer in the same
`EditPlotSpec(AddCell)` (`frame_sizes::place_beside`, `render::place_beside`):
the active layer's frame size, the same top (Right) or the same left (Below),
and never over another layer (further along if the place is taken). **Delete
Layer** moves no other layer; the image shrinks around what is left. Neither
`AppState` nor `with_fixed_frames` ever puts a Free spec back on the grid
(`frame_sizes::is_legacy` is false in Free). `pyst` refuses the size keys on a
Free graph (`docs/python-and-scripting.md`).
