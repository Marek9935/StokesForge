# Mouse gestures: the matrix (#299)

The mouse equivalent of [`menus.md`](menus.md): **what each gesture does on
each surface**. A new surface, or a new gesture on an existing surface, is
filed here; a gesture that differs from the same action elsewhere is
reported against this page. Keyboard shortcuts are in
`widgets/keys.rs` (registry) and `docs/application/README.md`, not here.

This page describes the **real state of the code** (surveyed on 2026-10-20, then replayed
in the real application: see "Verification"). The analysis preview is
aligned with the graph since #270 (D3 of #299).

Before changing a family of gestures, and for the feedback checklist: `.claude/skills/stokesforge-feature/references/ui-exploration.md`.

## The model

- **The object first**: you click or drag the object itself (a curve,
  a cell, a handle), you do not go through a mode.
- **Tools live in the Tools bar** (Pointer, Text, Zoom, shapes) and
  nowhere else. The only justified exception: the analysis tools of the
  analysis window (see "Guard" below).
- **The same gesture, the same action**, from one surface to another: Ctrl + wheel
  zooms, double-click opens the settings or reframes, right-click opens the menu
  of the targeted object (and selects it if it was not, cf. `menus.md`).

## Legend

`Ctrl` means `Command` on macOS (`modifiers.command`). "—": the
gesture does nothing on this surface.

## The pick mode (#630)

Source: `app/pick_mode.rs`, `grid/pick_overlay.rs`. Started by **Pick in Workbook** in the analysis window, which hides while it lasts. A violet frame surrounds every window (the grid itself has no violet); a refused action makes it flash.

| Gesture | On | Effect |
|---|---|---|
| Click | column letter, header rows or cell of any workbook, docked or detached | the selection becomes this column alone (a column selected in another workbook is deselected) and it is the anchor; the whole column is painted the way a column selected by a click on its letter is, in the violet of the mode; nothing is edited |
| Hover | a refused column | says why in a tooltip, the click does nothing; no highlight on hover |
| Double-click | column letter, header rows or cell | picks that column at once |
| Ctrl+click | column letter, header rows or cell, while picking the references of a **Linear Combination Fit** (#644) | toggles that column in the selection, in any workbook (several workbooks at once), and it is the anchor; nothing is added to the form until **Use These Columns**, which adds every selected column in click order (the first fills the target row, the others append rows; past 8 the extra ones are not added and the refusal flashes); a column already used, the analysed series, an X column or a text column never enters the selection and says why on hover; for the other pick purpose it is a plain click |
| Shift+click | column letter, header rows or cell, while picking the references of a **Linear Combination Fit** (#644) | selects the range from the anchor (the column last clicked, with or without Ctrl, resolved by `AppState` when the action is dispatched, never read by the window) to the clicked column, replacing the previous selection; an X column, text or empty column, the analysed series and a column already used are left out of the range; with the anchor in another sheet (or none) it is a plain click; for the other pick purpose it selects the clicked column only |
| Drag | across the column letters (or any column of the grid), same purpose | selects the range dragged over, from the column where the press began; same exclusions |
| Click | **Use This Column** / **Use These Columns** (hint, main window; the label changes when more than one column is selected) | confirms the selection; a range fills the target row with its first column and appends one row per other column, in column order; past 8 references the rest is not added and the frames flash; no double-click commits a range |
| Esc | any window | ends the pick; the analysis window returns unchanged |
| Double-click, window tabs, sheet tabs, scrolling, moving, resizing, maximizing, closing (cross) | Project Manager entry, windows, grids | work as usual; nothing is put back at the end |
| Typing, Ctrl+Z, drops, menus that modify, delete | anywhere | refused: the frames flash, no message |
| Detach, Reattach | window and panel headers, Window menu | greyed out, tooltip says why |

## The graph (figure)

Source: `render-egui/lib.rs` (navigation, objects), `render-egui/shape_tools.rs`
(shapes); the menu is set by `app/graph_window.rs`. A plain drag depends on the
**active tool** of the Tools bar.

| Gesture | On | Effect |
|---|---|---|
| Click | curve, free text, shape, title, legend | selects the object (only the Pointer tool selects a curve) |
| Click | tick numbers of an axis (#756) | selects the numbers of that axis side, boxed on every side that writes them (a mirror's numbers are its source's); no Object Manager row. A click on the line or tick marks selects the axis, as do the right-click and the double-click on either; Ctrl + drag on the numbers still pans that scale; a curve drawn over them is picked instead. The Format bar sets their font, size, bold, italic and number colour (not the line's; alignment does nothing), Delete hides them (and the mirror's) |
| Click | empty area | deselects; activates the clicked layer; Text tool: places a text |
| Ctrl+C, Ctrl+Shift+C | graph window in front | copies the graph (with its data when Shift is held); with a curve, text, shape, title, legend or colour bar selected it copies nothing and says to press Esc first (#149, #791); a text field, a focused Project Manager or an open dialog keeps the key |
| Esc | graph window in front, something selected | deselects everything, all kinds in one press: curves, groups, free texts, shapes, titles, legends, colour bars, other selected layers and the Object Manager node; the tool, the active layer and the framing stay; no undo step (#791). Whatever else uses the key takes it first, one thing per press: a dialog, an open menu or list, an editor or a field, the pick mode, the Page Layout Mode, a focused Project Manager, a press in progress on the pointer |
| Ctrl + click | curve, free text, shape, title, axis title, tick numbers, legend or colour bar, Pointer tool (#705, #732) | toggles the object in the selection (on release only; Ctrl + drag still pans, #318); the object toggled in is the lead (when Ctrl takes the lead out, the one added last before it leads); every selected curve shows its handles, every selected text or shape its box; while several texts and shapes are selected none has a resize handle of its own (a line or an arrow is marked at both endpoints), one box with handles surrounds the set (#731), and the handles of an object come back when one is left. Texts and shapes of a layer are one kind ("free objects") and can be selected together. Ctrl + click on empty space leaves the selection alone. Titles, axis titles, tick numbers, legends and colour bars are one more kind, gathered **across layers** (a Ctrl+click on a legend entry selects the legend); a set of them has one box per member and no width or colour bar handle. On another kind, or another layer for any other kind, it replaces the selection |
| Drop of columns | one of the four bands of the figure (left, right, top, bottom; `EDGE_BAND_WIDTH`) | new column or row on the side of the band, at the row or column of the strip under the pointer (a grid position, whatever sits there), with the series (#357, #503). The bands are 24 pt wide and mitred at 45 degrees in the corners, like a picture frame: in a corner the nearer edge decides. The top band is at the figure's very top, over the title. While dragging, the four bands are shown pale, the strip under the pointer filled. Released on an **internal line** between two graphs (`grid_line_at`, same reach as the resize handles, `BOUNDARY_SIDE_PX`; vertical or horizontal; the nearest line at a crossing; outer edges and the title band have none), the new cell goes between them, at the position of the pointer's row (column) on the near side of the line (`NewLine`), whether a graph or a hole is there (#504); the line is shown as a bar 24 pt thick, filled like an active band. The edge bands win where they overlap a line. **Spring-loaded raise** (#504): a floating graph window that is not in front, with the dragged columns held over its visible part for `SPRING_LOAD_DELAY` (1 s, `stokesforge_app_state::spring_load`), comes to the front so the drop can land on it; leaving it restarts the timer, ending the drag first does nothing; view state only, no undo step. A detached window is out of reach (its OS window receives nothing during a drag started in the main window) |
| Undo, Redo, Graph Properties | Free, window | the image grows or shrinks around the layers: when its origin moves (a layer placed left of / above it) the floating window moves by `(new origin - old origin) x scale` and resizes by the growth, so page coordinates stay still on screen. Limited to the workspace (what the edge refuses is given back later); a maximized, docked or detached window does not move |
| Click | shared area of two overlapping layers, Free (#398) | the layer **in front** (highest stacking key, ties: the newest) is picked and activated; what lies under the outer rectangle of a layer drawn after it (plot area, axes, texts, shapes) cannot be picked, in `hit::component_at` and in `GraphView::panel_at` alike. On the grid every layer has rank 0: nothing is hidden |
| Shift + click | plot area or number badge of a layer, **Free**, Pointer tool (#398) | **adds the layer's cell to the selection of layers, or removes it when already in** (toggle); the active layer stays the reference, the selected object is left alone and no move starts. A plain click on a layer or badge clears the selection; so do renumbering the layers (delete, Undo of a delete) and going back to the grid. Kept after an Align / Same / Distribute. The selected frames get a thin outline over the figure (never exported), the extra badges a selection-colored outline. Used by the Layout menu |
| Drag | plot area, Pointer or Text tool, **Grid or Free** | — (nothing: no pan on a plain drag, #318, and no move of a layer; layers are moved and resized only in the Page Layout Mode, #426) |
| Priority of a plain Pointer drag (#398, #426) | | analysis handles (egui widgets on top) > text, shape, title, legend > nothing. Ctrl or middle-button drag pans before everything; the Zoom, Text and shape tools are unchanged. No edge of a cell, of a layer or of the figure is a handle outside the Page Layout Mode, and the cursor stays the default one there |
| Drag, Ctrl held or not | a handle of the selected shape, line or arrow, Pointer tool (#731) | resizes it. Ctrl keeps the centre at the press: the opposite side or end mirrors the pulled one (a side handle leaves the other direction alone); Shift keeps the proportions (a line keeps its direction); both together do both. Read live |
| Drag | an axis | — (nothing; panning a scale is done with Ctrl or middle click) |
| Drag | free text, shape, title or legend, Pointer tool | moves the object (a width handle resizes it). A text or shape that belongs to a selection of several moves the whole selection (#705): one gesture, one history entry (`SetFreeObjects`), each member by the same pixel gap through its own axes (right Y axis, logarithmic axes), a shape keeping its exact size on linear axes; while several are selected no member has a handle of its own, so a press on any member away from a handle of the set box moves the set. A text or shape outside the selection moves alone and becomes the selection. A title, axis title, legend or colour bar of a selection of several moves them all the same way, by the same pixel gap, in one history entry (`SetLinkedTexts`, #732), each recomputed at every frame from its start position since a moved title frees its band; such a set has no box with handles. Ctrl + drag still pans |
| Drag | a handle of the box around several selected texts and shapes, Pointer tool (#731) | scales every shape and the gaps together, in figure pixels, each through its own axes; a text keeps its font and is never mirrored: its centre is mapped (factors and anchor taken on the centres and shape ends, so the opposite member stays and the pulled one follows the pointer), and its width, when it has one, is scaled along the text; one history entry (`SetFreeObjects`). A corner scales both directions, a side one; with Shift a corner or a side scales both by one factor (a side about the middle of the other direction); with Ctrl every member keeps its own centre and scales by the factor of the box about the box's centre (a text without a width is unchanged), Ctrl+Shift with one factor for both; Ctrl and Shift are read live; past the opposite edge the set mirrors, and it keeps a minimum size. A direction in which the members do not spread (two horizontal lines on one line) has no handle. A corner wins over a side; a handle wins over a member under it |
| Drag | plot area, Zoom tool | zoom rectangle (beyond 4 px) |
| Drag | plot area, shape tool | draws the shape; a click without movement places the default size |
| Double-click | free text, title, legend entry (one series name) | in-place editing (a legend entry: whichever Y axis its curve is on, #771); the legend frame between entries does nothing |
| Double-click | curve, shape, axis (its numbers or its line, #385) | opens its settings; on the axis line a curve under the pointer (its line or a marker, even half outside the frame) beats the axis, the axis wins elsewhere on the line (#529) |
| Double-click | empty area (away from an axis line), margins, the blank past the numbers of an axis (#746) | reframes (resets the zoom) |
| Wheel | — | — (the wheel alone does not zoom, #62) |
| Ctrl + wheel (or pinch) | plot area | zoom anchored under the pointer |
| Ctrl + wheel | an axis | zoom of this scale only |
| Ctrl + drag, or middle click + drag | plot area, any tool, including over a text, a title, a shape, the legend or an analysis handle (except a primary Ctrl + drag starting on a resize handle of the set box or of the selected shape, with the Pointer tool, which resizes, #731; the middle button always pans) | moves the view (pan); no zoom rectangle, no shape drawn, no object moved; outside the graph frame: — |
| Ctrl + drag, or middle click + drag | an axis | moves only the scale of this axis (same gesture as the analysis preview, #318) |
| Ctrl + click | plot area, Text or shape tool | — (no text placed, no shape, no return to the Pointer) |
| Right-click | any object or the area | selects the target and opens its menu; a legend entry keeps the selection and its menu has the **Show in Legend** tick of its curve (#757), the lines the tick acts on being outlined in blue (in both legends for a curve listed twice, #771) while the menu is open (no selection, nothing left once closed), the menu of a curve having the same tick, which is the way back once every line is hidden; on the background it carries Copy Theme · Paste Theme · Apply Theme… (#541) |
| Shift + wheel | — | — |
| Click | **Bold** or **Italic** button of the Text bar (#587) | a **toggle that shows its state**: pressed when every character of the range is bold (italic), a partly bold range is not pressed. Range: the selection of the field being edited, the whole text of a selected title or free text outside editing; a selected legend or colour bar has no text: outside editing its whole box takes a flag of its font (#756), pressed when the flag shown is on (a colour bar follows the legend's until set on its own). Click on an unpressed button: everything in the range becomes bold, once (the bold pieces inside are unwrapped, then one `#strong[…]`). Click on a pressed one: the bold goes off **exactly that range**, a longer `#strong[Spectre Raman brut]` is split around "Raman"; `#strong[#emph[x]]` loses only the bold. A cursor with no selection inside bold: what is typed next is not bold (the tag is closed and reopened at the cursor); outside bold it opens an empty tag as before. B and I are independent. Hand-typed `*x*`, `_x_`, `#text(weight: "bold")[…]`, `#text(style: "italic")[…]` count and are removed the same way (only the bold-making argument of a `#text(…)`); math, raw and `\*` do not. A selection that cuts a tag's code is widened to the whole tag. One click, one undo step |

### The graph in the Page Layout Mode (#426)

`Layout ▸ Page Layout Mode` (view state: no action, no undo step). The mode reads the
placement of the figure **as drawn**; every gesture below is one undo step, with a live
preview and no event before the release. Handles: 7x7 squares and 4x18 pills in the
selection colour, solid on the selected graph, faint on the one under the pointer. The
bands are 6 + 20 + 20 screen px wide in both placements; every inner reach is
`min(wanted, E/4)`, `E` the extent of the graph on that axis.

**There are no page corners (#512).** The four L-shaped corner handles that once resized the page were removed **on purpose**, by the user's decision: never reimplement them. The page changes size through the page tools (Figure size field, Fit Page to Layout) and through the graphs: an outer edge of a Regular Grid, or an internal line pulled with Alt, pulled outward, eats the empty space of its side and then grows the page (G7, G8, P1 below); in Free by moving or resizing a graph past the page (rows below). **Follow rules** of a handle that may grow the page (module `handle_follow` of `stokesforge-render-egui`, born at the press for an outer edge and an Alt line, and in Free for a move or a resize by a side or a corner of a graph box; never for an internal line without Alt, a boundary between two touching graphs or a move of a grid cell). In Free the handle is the **leading edge of the box** (the edge that goes out of the page; for a move the pointer is usually inside the box, so "at the edge" and "pinned" mean that edge, never the pointer itself), and for a move the anchor is chosen live, per axis, by the side the box goes out of (the other page side, put where the press page is drawn now so that nothing jumps): per dragged axis the anchor is the opposite page edge, fixed on the screen for the whole drag (the figure is drawn in the rectangle anchored there, `GraphView::handle_drag_rect`), and only the absolute pointer is read (no cursor lock, no warp, same in a virtual machine). The handle stays under the pointer inside the drawing area; at its edge, pushing further grows the page 1:1 with the outward movement of the pointer and the display zooms out (one uniform scale, never zooming back in during the drag). While the pointer is outside the area on a dragged side, moving back inward shrinks nothing and growth resumes only past the farthest point it had reached; once back inside, the handle follows the pointer again at the current scale. A pointer held still grows nothing. Each axis stops at the geometry maximum probed at the press (a frame at `MAX_FRAME_SIZE`, the sum of the frames of the axis at `MAX_FIGURE_EXTENT`), the display frozen. Snap, glide and Shift keep their meaning (Shift: no snap; Ctrl means nothing here). The release is one step and the page re-fits and re-centres; leaving the mode (Esc) in the middle commits nothing. Host plumbing: `set_layout_contain`, `advance_handle_drag`, `handle_drag_rect`.

| Gesture | On | Effect |
|---|---|---|
| Drag | line between two columns or two rows, **Regular Grid** | the column (row) trades size with its neighbour on the other side of the line; the figure keeps its size; one `SetGridFrames` (`Resize Cell`) |
| Drag | corner shared by several graphs, Regular Grid | moves every internal line it lies on (middle of a 2x2: column and row together); a corner on one line and on the figure's edge moves that line, one-axis cursor |
| Drag | **outer edge** of the first or last row or column, over a graph, Regular Grid (#505) | that row (column) alone changes size: pulled inward by `p`, its plot area shrinks by `p` and the page keeps the empty space `p` on that side (the **slack**, `PlotSpec::grid_slack`, the page keeps its size, drawn dashed in the mode); pulled outward it eats the slack of that side, then **the page grows by the rest** (page = frames + bands + slack; no edge stops at the page edge any more); the stops are the frame maximum and the sum of the frames of the axis at `MAX_FIGURE_EXTENT`. The undo step is the gesture's own, `Resize Plot Area`, whether the page grows or not; the padlock of Figure size is ignored by the gesture and takes the new proportions from the new image. Not over a hole of the grid. No gesture for a middle row. Geometry `grid_gesture::resized_edge`; one `SetGridFrames` carrying the slack (`Resize Plot Area`) |
| Alt + drag | internal line between two rows (columns), Regular Grid, Alt held at the press (#505, G9, P2) | the row above (column left of) the line takes the whole change alone, every other row keeps its size; the slack on the bottom (right) absorbs the difference, as for G7/G8 (`grid_gesture::resized_line_alone`); outward, when that slack is used up the page grows too, with the same stops. A corner holding a row and a column line applies the rule to both. One undo step, `Resize Plot Area`. Without Alt the line trades with its neighbour. **Shift** keeps one meaning in the whole mode, snap and magnets off (Alt + Shift: row alone without snap). Rule P1: the page size changes through the page tools (Figure size field, Fit Page to Layout), through an outer edge or an Alt line pulled outward past the empty space (#512), in Free through a graph moved, nudged or resized past the page (#512), and when adding or emptying a row or column (a drop into a band, a drop between two lines, a move that collapses a line, Delete Layer) changes the page by that row or column, but a new row (column) first uses the empty space of the grid on its axis, the bottom space then the top (the right then the left), each down to 0, and the page grows only by what that space could not cover (`compose::open_line` / `eat_slack`, one step; Undo gives the space back with the size). There is no « Page edge reached » message any more |

| Drag | inside a graph (off every handle), **Regular Grid**, editable grid (#491) | moves the graph; nothing changes until the release. The target cell under the pointer is outlined (screen only): a graph there swaps places with it, an empty cell takes the graph. The four edge bands of the grid outline (without the slack of #505, so they stick to the graphs) (`EDGE_BAND_WIDTH`, the bands of the drop of columns, #357, #503, one code in `stokesforge_render_egui::edge_band`) are shown while dragging as pale segments (one per row or column, 24 pt wide, mitred at 45 degrees in the corners), the segment under the pointer filled; released in one, the graph goes into a **new column** (left or right band) or **new row** (top or bottom band) opened at the row or column of that segment, a grid position, whoever sits there (the moving graph itself included: graph 1 of a 2x2 dropped on the left band of its row gives `[1 _ 2; _ 3 4]`). Released on an **internal line** between two graphs (`grid_line_at`, the reach of the resize handles, vertical or horizontal, the nearest line at a crossing; a line wins over the cell under the pointer; the edge bands win over a line), the graph goes into a new column (row) there: `MoveTarget::NewLine` at the position of the pointer's row (column) on the near side of the line, whether a graph, a hole or the moving graph itself is there (#504). `[A B; C _]`, C released on the A|B line, gives `[A C B]`. The new column (row) takes the moved graph's own column width (row height), read before its old line collapses (`open_line`'s `sized_like`; #512), so the graph keeps its size; dropped into an empty cell of an existing column or row it takes that line's size, nothing is inserted; a new graph inserted (`insert_cell`) still takes the reference's. A column or row the move empties disappears with its size (the collapse of Delete Layer, `compose::close_empty_lines`). Release on its own cell or outside the figure: nothing. A click without moving only selects. Boundary and corner handles keep priority. One `MoveGridCell` (`Move Layer`); layer numbers never change |
| Arrows (Shift: still one cell) | Regular Grid, editable grid (#491) | the selected graph moves one cell in that direction (a swap or an empty cell); at the edge of the grid nothing; each key is one `MoveGridCell` |
| Drag | inside a graph, handles, **Free** | moves / resizes the graph; magnets and the grid snap (**Shift** disables; they keep the press page). **The box is no longer held inside the page (#512):** a box moved past the page, or a side or corner pulled past it, grows the page to contain it, on the sides where it goes out of the page **and** past its own start (growing left or up lowers `page.left` / `page.top`; the stored frames of the other graphs do not change; a corner grows both axes). Moving back brings the page back down to the press page at most (it is recomputed from the press every frame). The stops: a page at most `MAX_FIGURE_EXTENT` long and inside `±MAX_FIGURE_EXTENT / 2` (`free_gesture::moved_box` returns the grown page, `extent_limits`), the frame maximum, the minimum size. Follow rules as above (the host reads the stops at the press by asking `moved_box` for a huge pull each way). Release: one `LayoutEdited` with the frame and the grown page; the undo step is the gesture's own, `Move Layer` or `Resize Layer`, even when the page grows; the padlock of Figure size is ignored and takes the new proportions from the new image (rule P1); Esc or leaving the mode commits nothing |
| Drag | line between two touching graphs, Free | centre band (6 px): both graphs; side band (20 px): the graph on the pointer's side, single arrow |
| Arrows, Shift + arrows | Free | nudge the selected graphs by one grid step (ten with Shift); a graph nudged past the page grows the page too (`free_gesture::nudged_box` returns the grown page, one step per nudge, the page of a selection is the union), only the figure extent holds it; a burst is one `SetFreeLayout` 0.7 s after the last key, on leaving the mode or before any strip action |
| `G` | the mode | turns Snap on or off |
| Esc | the graph window has the focus | leaves the mode and gives the window back (below). It never leaves the mode from another window: with Graph Properties or any modal open, Esc closes that window and the mode stays; with a dialog open in the main window, Esc, `G` and the arrows of a detached graph do nothing and the window's band says why (#460); in a text field of the strip the first Esc gives the field back (the typed text is dropped) and the second leaves. The root reads the key at the start of the frame, before any window is painted, so a workbook painted behind the graph does not take it |

Entering the mode **maximises** a floating graph window; leaving it (Esc, the toolbar or menu toggle, Restore, the Window menu, closing or deleting the graph, loading a project) gives its previous state back: position and size of a floating window never move while it is maximised, and a window that was already maximised stays so. A detached window is maximised and restored the same way (unless it was already maximised), and its own Restore button leaves the mode; restoring it from outside the application (an OS shortcut) leaves the mode on. Detaching, closing or reattaching a detached window leaves the mode. The saved window state is the one from before the mode (the project is not marked modified by entering it). Entering and leaving add no undo step; leaving commits a nudge in progress.

The strip (module page_layout of the app) adds: Figure size with the padlock and, beside it, **Fit Page to Layout** and **Fit Layout to Page** (K1: `FitLayoutToPage { graph }`, one `Fit Layout to Page` step; the inverse: the graphs scale to fill the page, which keeps its size. Regular Grid: one factor per axis, bands frozen, the empty space goes to 0; Free: the graph boxes map affinely from their bounding box to the page; the padlock plays no part (always one factor per axis, open or closed); greyed with a reason when there is nothing to do, `frame_sizes::spec_layout_fitted_to_page`) (Fit Page to Layout, #505: `FitPageToLayout`, one `Fit Page to Layout` step; Regular Grid: clears the slack; Free: the page becomes the bounding box of the graph boxes, margins included, graphs unmoved; greyed with a reason when there is nothing to fit, `frame_sizes::page_fit_available`), X Y W H of the selected
graph (X and Y greyed on the grid; W and H trade with the right neighbour, the last
with its left), Align / Same Size / Distribute (greyed with a reason on the grid), Snap
and a two-state toggle Coarse | Fine (view state, never in the spec, greyed with a reason while Snap is off), the **Grid mode:** toggle Regular | Free
(`SetLayerPlacement`, one undo step), and *When axes are added* (Grows with the axes | Fixed). A two-state toggle
shows both states at once with the current one highlighted; it is ONE button: a click anywhere on it, on either part, switches to the other state, and hovering outlines the whole button in green (`widgets/state_toggle.rs`). A pending nudge is committed before any of them reaches the model.

## The analysis window preview

Source: `analysis-forms/analysis_preview.rs` (preview), `app/analysis_handles.rs`
(handles on the graph). The gesture of a plain click and drag comes from the
analysis: the window shows a **Point / Zone** selector (two outlined texts
that toggle, a justified exception of #299) only for peak
detection; the other analyses have a single gesture, with nothing to choose. There is
no longer a Zoom tool or a reframe button.

| Gesture | On | Effect |
|---|---|---|
| Click | preview, Point gesture | adds a point, a peak seed or a bound depending on the analysis (Shift: snapped to the curve) |
| Drag | preview, Zone gesture | draws a zone or a range |
| Double-click | preview | reframes (original frame) |
| Double-click | a value of the results zone, the Results pane (`shared-pieces/result_table.rs`, #564) | copies the bare exact number (a dot, no unit, no uncertainty); the copy icon beside it does the same; a mouse drag selects text, tabs kept between cells |
| Wheel | — | — (the wheel alone no longer zooms) |
| Ctrl + wheel (or pinch) | plot | zoom anchored under the pointer, same factor as the graph |
| Ctrl + wheel | an axis (X ticks under the plot, Y ticks on the left) | zoom of this scale only |
| Ctrl + drag | plot | moves the view (the content follows the cursor, inverted axis included); does not draw a zone; the modifier is read at the start of the drag |
| Ctrl + drag | an axis | moves only this scale |
| Ctrl + click | — | — (nothing) |
| Shift + wheel | plot, whatever the gesture | changes the snap average (1 point per notch, one raw wheel event per notch); the snap circle grows with the averaged area; the frame does not move |
| Right-click | preview | removes the nearest point or zone |
| Drag | a handle on the graph (`app/analysis_handles.rs`) | moves the handle of the computation; immediate preview |

## The grid (workbook)

Source: `grid/grid.rs`. The wheel scrolls the sheet (egui bars);
Ctrl + wheel is not taken.

| Gesture | On | Effect |
|---|---|---|
| Click | cell | selects the cell |
| Ctrl + click | cell | adds or removes the cell |
| Shift + click | cell | extends the last rectangle |
| Drag | cell | rectangle selection; **past an edge of the grid it keeps scrolling** (#535, below the table) |
| Ctrl + drag | cell | adds a rectangle, the previous ones stay |
| Double-click | cell or header field | in-place editing |
| Click, Ctrl, Shift, drag | column letter | selects, toggles, extends or adds columns (same modifiers). A drag started here keeps selecting whole columns, whatever the pointer's vertical position (over header fields, cells, row numbers), until the release (#629) |
| Click, Shift + click, drag | row number | selects the rows |
| Click | corner box "#" | selects all |
| Drag | left or right edge of a column selection, under the row of letters (or top or bottom edge of a block of rows, if the sheet has an x' row) | drops a plot on a graph |
| Drag past the edge | from a cell | **the grid scrolls on both axes** (all four edges) while the button stays down and the selection keeps extending to the cell at the edge (#535). Header rows and column letters are the top edge, row numbers the left edge: the selection stays a cell rectangle |
| Drag past the edge | from a column letter or a header field | scrolls horizontally only |
| Drag past the edge | from a row number | scrolls vertically only; header-row labels do not scroll |
| Right-click | cell, header, letter, row | if outside the selection, replaces it with the target; opens the selection menu |
| Right-click › Reset Width | column letter (or Workbook › Columns) | resets the selected columns to the default width (54); not undoable, disabled without a stored width (#330) |
| Right-click › Reset Column Widths | sheet tab (or Workbook › Sheet) | resets all the columns of the sheet, and the row-number gutter, to their default width (#330) |
| Right-click › Move ▸ | column letter (or Workbook › Columns) | moves the selected columns within their sheet: to the start, to the end, or one place left or right each (the gap between non-contiguous columns stays); a single Ctrl+Z; no drag (dragging on the letters already selects) |

**Drag past the edge (#535).** As in a spreadsheet, the pointer is never held or locked during a selection drag (no gesture of the Page Layout Mode locks it either, #512): it may leave the grid and even the window, and the system cursor is untouched. The signed distance of the pointer past an edge of the grid viewport (0 inside) sets the scroll **speed** on that axis (`stokesforge_app_state::grid_autoscroll` over the pure `stokesforge_render::edge_push`: `SPEED_PER_PUSH` points per second per point of distance, capped at `MAX_SPEED`, times the frame time, at most `MAX_FRAME_TIME`): the further past the edge, the faster, and the grid keeps scrolling with the hand still. Back over the grid the scroll stops and the hovered cell extends the selection as in a plain drag. Axes follow the zone the drag started in (a cell: both; a letter or header field: horizontal; a row number: vertical). Past the last row or column nothing is added. A click never scrolls, nor a drag of columns or rows onto a graph, a text drag in a cell editor or a column resize.

## The list of the graphs of a document (#578)

Source: `app/document_graphs.rs` (rows painted like the trees above, with a
thumbnail; the window is the **Open from Document** `Choice` of
`docs/windows.md`). A row that cannot be read answers nothing.

| Gesture | On | Effect |
|---|---|---|
| Click | row | selects that row alone (the highlight of a list row) |
| Ctrl+click (Cmd on macOS) | row | toggles the selection of that row (#623) |
| Shift+click | row | selects the readable rows between the anchor and that row |
| Double-click | row | adds that graph alone to the current project, whatever the selection |
| Space | list | toggles the selection of the focused row |
| ↑, ↓ | list | selects the previous or next readable row alone, without wrapping |
| Select All, Select None | footer | selects every readable row, or none |
| Enter, Esc | window | Open the selected rows (greyed while none is selected), Cancel |

There is no box on a row: a selected row is highlighted like a Project Manager
row, a damaged row is never selected (Ctrl, Shift and Select All skip it).

## The trees: Object Manager and Project Manager

Sources: `app/object_manager_ui.rs`, `widgets/list_row.rs`, `widgets/reorder_list.rs`,
`app/project_manager.rs`. The whole row responds, except the visibility box.

| Gesture | On | Effect |
|---|---|---|
| Click | row, or layer / "Series" / "Axes" header (OM) | selects the object (and activates it, for a layer) and gives the panel the keyboard focus; a header, like an axis row, is shown selected like a row (list-row highlight and accent strip, bold) and the objects selected before are cleared (with nothing selected, only the layer becomes active and the tool stays); never "Objects" (#726, #737). After any pointer gesture in the figure (a layer badge, a click, a drag or Shift+click, in Page Layout Mode too) the highlight is on the active layer's header, or on no header while an object or text is selected; a click on an axis line or its tick marks (on its numbers it selects them, #756; Pointer tool, no modifier, outside Page Layout Mode) activates its layer and highlights the axis row, as a right-click does when nothing is selected. Folding never changes the selection: the row of a selected thing hidden in a folded node lights its nearest visible ancestor in its place ("Axes", "Series", the series group, "Titles and Legend", "Objects" or the layer), and unfolding lights the row again; with the titles not listed, a selected one lights the layer row, the graph title nothing (#738, #760); keys never act on that ancestor; they do nothing while the lead (the object clicked last) is hidden (except Delete on a title, legend or colour bar, which hides it, #738), and act on the whole selection, hidden members included, while it is visible; ↑ and ↓ start from the lit row (#737). Delete typed in the figure never removes a layer |
| Ctrl + click | curve, text, shape or group row (OM) | toggles the row in the selection; the row toggled in is the lead (#705). A row of another layer or of another kind (curves, free objects, groups), is replaced by the row alone |
| Shift + click | curve, text, shape or group row (OM) | range anchor → row in list order (texts, then shapes), clipped to the kind and the layer; the clicked row is the lead (#705) |
| Right-click | curve, text, shape or group row (OM), object of the figure | inside the selection of several: keeps it and makes that object the lead (Edit Text, Rename, Ungroup and Select Members act on it, Delete on the whole selection); outside: replaces it by the object (#705). Group (Object Manager only) on two or more selected curves gathers them into one series group, one history entry, and selects the new group (#720) |
| Click | graph title, title, legend or colour bar row (OM) | selects the text in the figure, as a click on the figure does; Delete then hides it and keeps its text, also while its category is collapsed or the titles are not listed (#738) |
| Delete | layer node (OM) | deletes the cell and its overlay layers (an overlay layer alone); the last cell is refused; the header must be the one shown selected (#357, #737) |
| Enter | layer / "Series" / "Axes" header (OM) | opens its Properties, like the double-click (#737) |
| Click | row (PM) | selects the window or the folder, and nothing else: no opening, no expansion (#423) |
| Ctrl + click | row (PM) | toggles the row in the selection |
| Shift + click | row (PM) | range anchor → target in tree order, collapsed folders included: the folder and its windows enter the selection and the action (Delete, Open, Close, Cut, Copy) (Ctrl + Shift: adds the range) |
| F2 | row (PM focused) | renames in place, like the menu's Rename (there is no slow click, #423) |
| ↑, ↓ | row (OM, PM focused) | selects the previous or next visible row, without opening (S-K9); in the OM the layer, "Series" and "Axes" headers and the axis rows are rows of the walk, in reading order, and arriving on a header does what its click does (the layer becomes active, the objects are cleared) (#737); Shift+↑/↓: PM and OM extend the selection from the anchor (the Shift-click range; in the OM over the rows of the lead's kind and layer, #705); Alt+↓ has no effect |
| →, ← | row (PM focused) | → expands a closed folder, then goes to its first child; ← collapses an open folder, otherwise goes to the parent folder; nothing at the root level (#423) |
| Click, then ↑, ↓ | row of the tree of Graph Properties | chooses the page, the layer and the axis, writing nothing; the arrows go to the next row that can be chosen (greyed sides skipped), Tab leaves the tree (S-K9, #686) |
| Click, Ctrl + click, Shift + click | curve row or group header (Graph Properties > Series list) | the rule of the Project Manager (#705): plain selects the row alone, Ctrl toggles it, Shift takes the range from the anchor in list order; the lead is the row last clicked and the right-hand page edits it alone; the whole set is also the selection of the figure and of the Object Manager. Curves and headers are two kinds: a click on the other kind replaces the selection by that row. Several headers drag and move together, like several curves |
| Drag | curve row or group header (Series list) | a selected row takes the whole selection: during the drag only the grabbed row moves (it floats under the pointer with a "+N" badge, N being the other selected rows), the others disappear from the list until the drop; on the drop they come back gathered in list order at the grabbed row's place, the set kept at the new ranks; an unselected row goes alone, without badge, and becomes the selection (#705); Escape, or a release outside the window (#701), brings them back at their place, nothing moved, the selection kept; "End of the list" moves up with the rows closing up during a block drag (the drop target is the label where it is) |
| Move Up, Move Down | buttons under the Series list | the selected curve or group header, or the whole selection as a block one step; greyed when one of them cannot move (#705) |
| Click | empty strip under the last row | clears the selection: the next new window or Paste goes to the root (#425) |
| Ctrl + C, Ctrl + X, Ctrl + V, Delete, F2, Ctrl + D, Enter, arrows | PM focused | the panel owns these keys while it has the focus (a click inside it, cleared by a click anywhere else or by its window losing the system focus): the graph or workbook in front does not copy its figure, delete its object, paste or move its cells (`project_manager::owns_keyboard`, #423) |
| Ctrl + X | row (PM focused) | cuts the selection: rows dimmed; Paste of that copy moves them (one history entry), into the selected folder, which expands |
| Enter | row (OM, PM focused) | PM: opens the window, expands or collapses the folder; OM: opens the settings of the selected series or object (like the double-click) |
| Double-click | row (OM) | opens the settings of the object |
| Double-click | row (PM) | window: activates or restores it, never closes it; folder: toggles it once (without a modifier) |
| Drag | row (OM) | reorders; the moved series, group or free object stays selected at its new place after the drop, also through Undo and Redo (#705); a selected row takes the whole selection of its kind (during the drag only the grabbed row is drawn, floating with a "+N" badge, the N others disappear from the list; on the drop they come back gathered in list order at the grabbed row's place, one entry; Escape, or a release outside the window (#701), brings them back at their place, nothing moved; "End of the list" moves up with the rows closing up (the drop target is the label where it is); texts among texts, shapes among shapes, groups among groups: `ReorderObject.also`, `PlaceSeriesGroup.also`), an unselected one goes alone and becomes the selection; on a graph, moves the object |
| Ctrl+↑ / Ctrl+↓ | curve or group row (OM focused) | moves the curve or group one step, or the whole selection as a block (#705; `MoveSeriesBlock`, `MoveGroupsBlock`; nothing moves if one cannot) |
| Delete | curve, text, shape or group row (OM focused), object of the figure | removes the object, or all the selected ones in one history entry (#705) |
| Delete | selected title, axis title, legend or colour bar (figure or OM focused) | hides it, its text kept (#746); nothing if already hidden |
| Drag | row (PM) | moves the row, or the whole selection when the row is selected (an unselected row goes alone and becomes the selection), always a move, never a copy (#425). Folder row: top quarter inserts before it, middle drops inside it (folder highlighted), bottom quarter inserts after it (before its first child when it is open with children); window row: upper half before, lower half after. Inserting between rows puts the folder in manual order. A closed folder hovered for 1 s opens. Escape cancels; one release is one history entry; a folder into itself or a taken name is refused like Paste |
| Drag, release below the last row | PM | drops inside the root (#425), order unchanged |
| Right-click | empty strip under the last row (always at least two rows tall) | root menu: Add Folder · Paste ─ Sort (#425) (the selection is cleared first) |
| File ▸ New ▸ Add Workbook / Add Graph / Add Note, File bar | PM selection | creates in the selected folder, or in the folder of the selected window; the root for none or several rows; that folder expands (#425) |
| Right-click | row | if outside the selection, replaces it; menu of the object (a single menu, `menus.md`); a graph row adds Copy Theme · Paste Theme · Apply Theme… on the graphs of the selection (#541) |
| Hover, click | tile or box of the Apply Theme window | resting on a tile or a box previews it; a click chooses (#541); resting on a tile also shows its specimen large; the arrows move the choice from tile to tile; resting on the preview shows Before |
| Right-click › Add Folder | folder (PM) | creates a folder "FolderN" in this folder, expands it and puts the name of the new folder in in-place editing (creation and name = two history entries) |
| Right-click | OM background | panel settings |
| Wheel, Ctrl + wheel | — | scrolls the list; Ctrl + wheel is not taken |

## Tabs (tab strips)

Source: `widgets/tab_strip.rs`.

| Gesture | On | Effect |
|---|---|---|
| Click | tab | activates |
| Double-click | tab (renaming strip) | renames in place |
| Right-click | tab | tab menu |
| Right-click | empty strip or add button | add menu |

## Dropping files on a window (#552)

| Gesture | On | Effect |
|---|---|---|
| Drop a `.py` or `.pyst` file (any case) | the main window, a detached window, a workbook, the Project Manager | opens the confirmation « Run Script » (`[Cancel] [Run]`, Cancel default, centred on the window) that names the file and its folder; Run runs that file like File ▸ Run Script File… (console shown, one Ctrl+Z), Cancel, Escape and the cross do nothing. The file never goes to data import. Several scripts in one drop: refused with one message. While a script runs, without Python, or with the import window or the Origin chooser open: a message, no dialog. The other files of the drop follow their usual path. Opening a project never runs a script |

## Windows

Sources: `app/window_chrome.rs`, `app/dialogs.rs`, `app/window_detach.rs`,
`app/window_stack.rs`.

| Gesture | On | Effect |
|---|---|---|
| Drag | title bar | moves the window (it never detaches: only the header icon does). A detached window hands the move (and a drag on its edges the resize) to the OS through `app/os_gesture.rs`, which also releases the pointer in egui so every grab works (#457) |
| Drag | edge or corner | resizes |
| Click | title bar icon | minimizes, detaches (workbook and graph only), closes (depending on the icon) |
| Click | window behind | brings it to the front (the click also acts on what it targets in the window) |
| Click outside a modal dialog | background | blocked; the outline blinks |
| Keys (Delete, Esc, arrows, typing, Ctrl+C/X/V) | window in front | go to the window in front of its viewport only (#727); a window behind takes none, whatever it holds selected |

## Fields and selectors

| Gesture | On | Effect |
|---|---|---|
| Wheel | hovered number field (`widgets/number_field.rs`) | changes the value by one step, or by one entry of the proposed list; the wheel is consumed (the window does not scroll) |
| Ctrl + wheel | number field | not taken (reserved for zoom) |
| Click | field arrow | opens the list |
| Click | name of a font field (`widgets/font_list.rs`: Format bar, General and Legend of Graph Properties) | selects the whole name; the list stays closed |
| Typing | font field | the list opens below, filtered by the typed words (any order, case ignored); Enter picks the highlighted row or the first match |
| Click, Alt + ↓ | `▼` of a font field | the whole list, on the current font, name selected |
| ↑ / ↓ | open font list | highlights the previous / next font (no wrap, titles skipped); on the closed field and with the wheel: nothing |
| Esc | open font list | one press closes it and gives the old name back; it never reaches the canvas text editor nor the dialog |
| Tab, click elsewhere | open font list | closes, the old name comes back, nothing is picked |
| Click, drag | square, wheel, bar of the color picker (`widgets/color_picker.rs`) | chooses the color |
| Right-click | swatch of a saved color | removes it |
| Wheel | file grid of the import (`import-wizard/import_body/grid.rs`) | scrolls the grid; Shift + wheel scrolls sideways; a role bar or menu open on a selection closes |
| Click, drag | line numbers and cells of the file grid | selects lines, cells or columns; the role bar opens beside the selection |
| Right-click | selection of the file grid | the same roles as a menu |
| Wheel, hover | import screen under Save as Template, Manage Templates or Forget Template (`app/import_wizard.rs`) | not taken: the screen below is painted with the pointer and the wheel hidden, only the open window reacts |

## The guard

Two guards of `crates/stokesforge-app/tests/guards.rs` hold this page.

- **`no_tool_picker_outside_the_tools_bar`** (#299, D1, D5): a
  choice (`choice`, selectable button, radio) whose arguments name a
  tool (`tool`) is refused outside `toolbar.rs`, unless it carries, in the
  twelve lines that precede it, the exemption marker
  `// TOOL-IN-WINDOW(#299): <justification>` with a non-empty
  justification. A departure from the guideline is therefore justified in the code, and here.
- **`no_gesture_outside_the_matrix`** (#299, D4): every production file
  that reads a wheel (`scroll_delta`, `zoom_delta`, `MouseWheel`) or a
  double-click (`double_clicked`) must be cited below; a cited file that
  no longer exists also fails the guard. It does not judge the gesture, it
  forces it to be filed in the matrix.

Surfaces read (paths relative to `src/`; `render-egui/` for
`stokesforge-render-egui`, `app-state/` for `stokesforge-app-state`, `widgets/` for
`stokesforge-widgets`, `shared-pieces/` for `stokesforge-shared-pieces`, `analysis-forms/` for
`stokesforge-analysis-forms`, `import-wizard/` for `stokesforge-import-wizard`, `grid/` for `stokesforge-grid`):

- `render-egui/lib.rs`, `render-egui/shape_tools.rs`: the graph;
- `analysis-forms/analysis_preview.rs`, `app/analysis_handles.rs`: the analysis preview;
- `shared-pieces/result_table.rs`: the values of the analysis window and of the Results pane;
- `grid/grid.rs`, `grid/pick_overlay.rs`: the grid;
- `app/object_manager_ui.rs`, `app/project_manager.rs`: the trees;
- `widgets/tab_strip.rs`: the tabs;
- `app/window_chrome.rs`: the windows;
- `widgets/number_field.rs`, `widgets/font_list.rs`, `widgets/color_picker.rs`: the fields (`widgets/font_list.rs` reads no wheel);
- `import-wizard/import_body/grid.rs`: the file grid of the import;
- `app/import_wizard.rs`: the import screen, which hides the wheel from itself under its template windows.

## Verification (2026-10-20)

**Graph, before #318**: the lines below that say "drag = pan" and
"drag an axis" describe the behavior **from before #318** (the Pointer
moved the view on a plain drag, without reading Ctrl). Today: Ctrl or
middle click + drag, covered by the interaction and session tests of
stokesforge-render-egui (see docs/tests.md), replayed in the application after #318. The gesture is read
at press time: Ctrl released along the way, the pan continues; pressed along the way, nothing.

Replayed in the real application (`run-stokesforge` driver, X11 under
Xwayland, mouse and wheel injected through XTEST). One line per gesture of the
matrix; "read in the code" = not replayed.

**Analysis preview**: the lines below that concern it (wheel = zoom,
Zoom tool, Ctrl + drag = zone) describe the behavior **from before #270**;
the preview table above is today's, covered by the tests
of `analysis-forms/analysis_preview.rs` (`zone_tests`) and verified in the application after
#270. Shift + wheel: egui files the wheel under Shift in the horizontal axis
(`smooth_scroll_delta.x`); the preview reads both axes of the raw events (one per notch; `smooth_scroll_delta` spread one notch over several frames), otherwise the average
never changed for real.

- **Confirmed**: click on a window behind; graph: Wheel alone without
  zoom, Ctrl + wheel (area, anchored), Ctrl + wheel on an axis (this scale
  only), drag = pan (before #318), drag an axis (before #318), Zoom tool (rectangle), double-click
  curve (settings), double-click empty area (reframes), click and drag of the
  legend; grid: click, Ctrl + click, Shift + click, drag, Ctrl + drag,
  column letter (click, Shift, Ctrl), row number (click, Shift), box "#",
  double-click cell (editing), right-click, drag the edge of a column
  to a graph (series added); PM: click, Ctrl + click, slow click
  (renamed; removed by #423); tabs: click, double-click (renames); windows: drag the
  title bar, resize by the corner, click outside a modal dialog
  (blocked; the blinking of the outline was not observed); analysis
  preview (Integral window): Wheel (zoom), Ctrl + wheel (no
  effect), drag in Zone tool, drag in Zoom tool, double-click (reframes),
  right-click (removes the zone).
- **Fixed**: Ctrl + drag of the graph (pan, not "—"); Ctrl + drag of
  the preview (draws a zone); drag a PM row (nothing, no
  drag and drop); drag edge of the grid (left/right edges under the
  letters); slow click (triggered by the delay, not by a second click; removed by #423).
- **Not replayed, read in the code**: Shift + wheel of the graph; click
  Text and shape tools; double-click of a text, the title, a legend entry, a shape, an axis;
  width handle; drag of the analysis
  handles on the graph; preview: Point tool (disabled in Integral),
  Shift + snapped click, Shift + wheel; Ctrl + wheel of the grid (sheet
  too short to scroll); double-click and right-click of the PM rows;
  the whole Object Manager (drag, double-click, right-click); right-click on
  tab, strip, add button; title bar icons, detaching;
  PM Shift + click; number fields (wheel); color picker; import
  preview.

**Re-read against the code (#381, 2026-10-29), not replayed in the application**:
the double-click of a legend entry edits that series name in place
(`render-egui/lib.rs` `GraphEvent::EditLegendEntry`, handled in
`app/graph_window.rs`); a double-click on the legend text target itself returns
without an event. The Object Manager rows match the code: click and
right-click select, double-click and Enter open the properties
(`app/object_manager_ui.rs`), arrows move the selection and Shift+arrows and
Alt+Down are swallowed (`widgets/list_row.rs` `read_navigation`), the background
right-click opens the settings. Not confirmed: an actual drag-and-drop
reorder of OM rows with the mouse (read only through the unit tests), the
Ctrl + wheel of the grid, and the right-click menu of the import preview row
number (the code attaches a context menu to the selection, `import-wizard/import_body/grid.rs`,
but its content was not read).
