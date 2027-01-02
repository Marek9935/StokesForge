# Rendering details

Read from `stokesforge-rendering` when the task touches the drawing order, layers, Typst, a continuous gesture, or the tests.

## Panel drawing order

Each step depends on what the previous one learnt (`docs/rendering.md` § The order in which a panel is plotted):

1. prepare each series as geometry (axis scale applied); framing and drawing read **the same** geometry;
2. frame the axes on it (data plus the margins of `framing::AutoMargins`, one rule `framing::auto_frame` shared with `interact::fit_range`), see `docs/rendering.md` § Automatic framing (#529) ; a new graph writes the result once and never reframes;
3. build the plotting area — the pixel width exists only here;
4. decimate (LTTB), which needs that width;
5. paint in pixels;
6. the legend last, measured by the same path as the axes; with layers over this one, painted after the last of them (#172); an axis layer paints none and a whole-figure legend is painted after every panel (#775); each drawn line carries its curve's own layer and rank (`DrawnLegendRow::curve`, #771), which can be another layer than the legend's.

Two decisions already arbitrated: the log scale transforms **values**, not the coordinate type (`docs/rendering.md` § The logarithmic scale transforms the data, not the type); clipping is done **in pixels**, after projection (`docs/rendering.md` § Clipping: in pixels, not in data). Symbols outside the plot area are left out, whiskers cut at the edge (no cap at a cut end), bars entirely outside not painted (#690): filtered in `pipeline::paint_series` after `map`, never inside `paint` (the legend calls `paint::symbol_at`).

## Overlaid layers (#167, #168)

A `PanelSpec` with `overlay: Some(OverlaySpec)` covers the last ordinary layer of its cell; the pipeline reserves the **union** of the cell's graduation areas (`CellPlan`). A layer is identified as the Layer point of `.claude/rules/windows.md` says (in the renderer: `DrawnPanel::index`). Several layers' axes on one side stack in bands. Tests: `stokesforge-render/tests/geometry.rs`, `stokesforge-render-svg/tests/layers.rs`.

## Selection handles (#98)

Placed and drawn by `stokesforge_render::series_selection` (generic over the backend), laid by `GraphView` **over** the cached figure: selecting rebuilds nothing, and export never sees them.

## Typst (firm dependency)

Always compiled; `cargo test --workspace` covers it (`docs/rendering.md` § Typst (R8)). Which texts go through Typst, `is_rich` and the texture lifetime: `.claude/rules/rendering.md`. `collect_shapes` / `render_to_string` draw everything as plain text — the tests' witness; `collect_shapes_with_typst`, `render_to_string_with_typst` and `with_typst()` go through Typst. `GraphView` always does. Text colour (`formula::ink`) enters compilation and cache key: a formula is never tinted afterwards. SVG text stays `<text>` by default (`SvgTextMode`), outlines being an option. A formula that fails to compile shows as raw text, `$…$` included (invariant 10). Interface word: Typst text between `$…$` is « Math » on screen and in keys (`plot-math-*`); « Formula » is reserved for a column computation.

## Preview on the view, one write in the model

A continuous gesture (dragging free text, editing in place, moving a title or the legend) never edits the model each frame: the preview sits on the view (`GraphView::set_annotation_preview`, `set_text_preview`, counted in `view_generation`), and the app sends **one** action at the end — one history entry. `hold_preview` keeps it until the model catches up. App side: `app::graph_window::annotation_interactions`, editors in `app/graph_text_edit.rs` (`commit_annotation_editor`). Pan is Ctrl + drag or middle-click drag, decided on press (`decide_nav`), never a plain drag (#318).

Hit-testing (`hit.rs`, #385): an axis is its tick marks and numbers as drawn (`AxisArea::reach`, plus `AXIS_OUTER_MARGIN_POINTS`, #746), never its whole reserved band, **and** its line (a strip of `AXIS_LINE_TOLERANCE_POINTS` screen points inside the plot area edge; callers pass `1 / display_scale` to `component_at_scaled`). Never hard-code figure pixels for a tolerance; on that strip a curve under the pointer beats the axis (#529), the axis wins off the curve.

## Errors

`RenderError` lives in `stokesforge-render` (#255); `stokesforge-render-egui` re-exports it. Never redefine it in a backend: `stokesforge-app-state/src/errors.rs` reads it without egui.

## Tests

The architecture guards of rendering are listed in `docs/tests.md` § Guards not to break (`measurement.rs`, `agreement.rs`, `feathering.rs`, `no_ui_dependency.rs`, `view`/`interact` modules, `interaction.rs`, `cache_session.rs`). Also: `stokesforge-render-egui/tests/shapes.rs` (each backend's anchoring conventions). Touching Typst: the plain-text witness stays intact, and an unchanged formula title is not recompiled (`cache_session.rs`).

- Grid slack (#505): `PlotSpec::grid_slack` is empty space outside the outer cells of a Regular Grid. It is added to the **outer gutters** in `ExplicitGrid::build` (after the Left/Top floors), so the outer cells and `size_with_frames` include it, `fit_figure_size` freezes it like a band, and `FigureLayout::grid_outline()` / `grid_slack` give the grid without it (the handles of `grid_gesture` and the box outlines of the mode read the outline). Free ignores it; the switch to Free sets `free_page` to the image. Never subtract it from a size to "get the figure".
- Layer gestures (#398, #426, #491): only in the Page Layout Mode (`.claude/rules/rendering.md`; test `no_layout_drag_outside_the_mode`). In the mode on a Regular Grid a drag inside a graph, off every handle, is `DragKind::MoveCell` (target outlined by the overlay, nothing previewed, one `GridCellMoved` on release); the four edge bands it uses are `edge_band.rs` (`GraphView::drop_place` decides, `paint_drop_places` shows; computed from `grid_outline()`, so they stick to the graphs, not to the slack), shared with the drop of columns; it also decides the internal lines between two graphs (`stokesforge_render::grid_line_at`, #504), where a release is a `Beside` the cell on the near side. Handles are chosen at the press and drop zones exist only during a move, so they never compete. A press must be read with the display scale of the last drawn frame: test at another scale after a quiet frame at that scale.
