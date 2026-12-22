---
name: stokesforge-rendering
description: Work on StokesForge rendering — plots, axes, legend, zoom/pan, SVG/PDF/PNG export, Typst. Use when touching stokesforge-render* or for a visual symptom (« figure décalée » (figure shifted), « texte tronqué » (text cut off), screen differs from export, figure not refreshing).
---

Rendering is where a bug can be silent: the rules below guard against a wrong figure that looks right, not against a compile error.

## Read and load

`docs/rendering.md` § What to know before modifying, then load `stokesforge-render` **first** and only then the target backend (`.claude/rules.md` § Routing). The silent traps are written once: `.claude/rules.md` § The most expensive pitfalls ; `.claude/rules/rendering.md` § Rendering: silent pitfalls. Read both before writing.

```text
stokesforge-render            all rendering, generic over DrawingBackend
   ↑                       ↑
stokesforge-render-egui   stokesforge-render-svg
   (screen)                (SVG → PDF via krilla-svg, PNG via resvg)
```

## Steps

Each step is an action; the reason behind it is in `.claude/rules/rendering.md` § Rendering: silent pitfalls (read it first, it is not repeated here).

1. **Place the feature in `stokesforge-render`**, generic over the backend (invariant 5). The only living exception is `stokesforge-render-egui::feathering`. A data translation (a mixed cell becoming `NaN`) happens upstream, once.
2. **Measure text only through `stokesforge_render::text`** (invariant 4); a legend-like element is drawn by hand, like `stokesforge_render::legend`.
3. **Read the figure size from `pipeline::figure_layout` only** (#394): a new reader of the size (export, copy, label, ratio) calls `GraphView::figure_layout` on screen or `render_svg::figure_size` for files, never a constant.
4. **Total image size** (#407): `pipeline::fit_figure_size` sets the width or height of the whole image by scaling the frames in proportion (bands as `figure_layout` gives them, no iteration); fit the width, then call again for the height (title bands are measured at the figure width). Free: scale about the top-left of the frames, bisection on the bounding box. A target outside `range` comes back at the nearest end with `raised`; never clamp elsewhere (`docs/rendering.md`, "Setting the total size").
5. **Free placement** (#398, `layer_placement = Free`): `FreeLayout::build` is the one copy, like `ExplicitGrid`, checked before `explicit_frames`; cells keyed by base layer index (`PlotSpec::cell_bases`), never `row * columns + column`; each outer edge rounded once in `FreeLayout::place`; `cell_rect`/`frame_rect` answer by `(row, column)`. Drawing order and picking follow `DrawnPanel::cell_rank`, never a forward scan over `panels`. A change to the grid layout checks the free one too (`docs/rendering.md`, "Free placement of the cells").
6. **Page Layout Mode** (#426): a *view* of `GraphView` (`layout_mode.rs`), never the model: entering, leaving, hovering and the strip's Snap / step send nothing and keep the cache `Reused`; only a released drag (`GridFramesEdited`, `LayoutEdited`) or the strip's Grid mode toggle (`SetLayerPlacement`, after `commit_layout_edit`) reach it. The mode reads the placement from the figure *as drawn*; a Regular grid is never converted, never nudged, and has no page corners (removed on purpose, #512, never to be reimplemented). The app shell (`app/page_layout.rs`) reserves the strip's height from the previous frame so `rect` is stable. The padlock of the figure size is the application's, per graph (`AppState::size_lock` / `set_size_lock`, closed in Graph Properties, `app/plot_settings.rs`), and `app/page_layout.rs` publishes it to every graph window (`docs/rendering.md`, "The Page Layout Mode in the app").
7. **Leave the cache key alone** — `(revision, rect, pixels_per_point, view_generation)`: feathering never enters it (invariant 6); a selection enters neither the key nor the pipeline; zoom and pan stay in `ViewState`, never in the `PlotSpec`.
8. **No `f64` rule in `stokesforge-render-egui`**: framing, zoom, pan, nearest point live in `stokesforge-render` (`view`, `interact`); egui keeps only the `Pos2` adapter. A screen painted outside `GraphView` (analysis preview) paints in the app but takes all geometry from `stokesforge-render`.
9. **Choose a figure text's style in the pipeline**: `rich_style` (Typst) or `literal_style` (text taken from a column).
10. **Variables in a graph text** (#501): `#ln`, `#u`… (the one table `VARIABLES`) are bound by `variables::bind` / `bind_spec`, called by every entry point **before** `resolve_spec` and `figure_layout`; the legend template and typed series names use the same binder; a new variable is one row of the table (the help of every Typst field follows). A fix that adds a text or an entry point checks `docs/rendering.md` § Text variables.
11. **Number of ticks** (#397): `scale::tick_count` once per axis in `draw_panel`, passed to every label, tick mark, minor tick, decimals and "Label every" call. Never `DEFAULT_LABELS` or a recomputed count at a call site (`docs/rendering.md`, "Tick count follows the axis length").
12. **Axis scales** (#656): a scale is an `AxisScale` variant plus its offset (`AxisSpec::transform()` gives an `AxisTransform`, never a bare `AxisScale` where an offset can matter). Ticks come from the one `scale::key_points` / `minor_key_points` (uneven for Reciprocal, Offset Reciprocal, Probability, Probit, Logit, and for Log10 / Ln / Log2 over fewer than three whole powers: `scale::ticks_as_data`, #680), imposed on Plotters through `scale::TickedRange`: never `linear_key_points` for an axis, never a second tick list (`docs/rendering.md`). Domain in `ScaleDomain`, framing side in `scale::Side`, zoom and pan edge in `scale::confine`.
13. **No purely automatic value** (#634): a new built-in size, metric, family, tick or colour that an Auto field starts from is a field of `GraphBase` (also classed in `theme_family::every_field_has_a_family`), read through `GraphText::base_size` (text), `with_base` (legend), `ink_on` (ink) and so on, never a bare constant; the layout keeps measuring against `TextRole::built_in`. A value derived from data (ranges, colour-bar ends) is written by `freeze_auto_ranges`, never during a recalculation. The legend place is never written (#663): an automatic legend is laid out from its corner and `GraphBase::legend_margin`, a dragged one from its nearest corner by `LegendSpec::offset` (never data); only a legacy data anchor is converted at opening. Witnesses: `stokesforge-render-svg/tests/freeze_base.rs`, `stokesforge-app-state/tests/frozen_base.rs` (`docs/rendering.md`, "Automatic framing (#529)").
14. **Tick label factor** (#676): the factor is read through `AxisSpec::tick_label_multiplier` (1 on the scales that write powers or probits) and the ticks are picked among round **displayed** numbers: `key_points_scaled`, `minor_key_points_scaled`, `TickedRange::new_scaled` and `TickFormat::scaled(.., multiplier)`, with the same multiplier at every call site of `draw_panel`, the edge reserves and `tick_count_scaled` (the paragraph "Tick label factor" of `docs/rendering.md`). Never a label written from `inverse(..) * factor` outside `TickFormat`.
14a. **Tick notation** (#689): the scientific form of an axis (one form for all its labels, from 1e6 up, 3 significant digits) is decided once in `TickFormat::scaled` (`scientific_axis`) and written by `format_scientific`; never a label notation chosen per tick or outside `TickFormat`, never a band grown for wide labels (`docs/rendering.md`, "Tick notation").
15. **Add the feature's witness** to `stokesforge-render-egui/tests/agreement.rs`: a variant of the graph that changes the feature must give a different figure. Read the existing witnesses of `agreement.rs` and `stokesforge-render/tests/measurement.rs` first (`docs/tests.md` § The witness, without which an equality test proves nothing).

Panel drawing order, overlaid layers, Typst paths, preview-then-one-write gestures and the test map: [references/render-details.md](references/render-details.md).

Done when the feature lives in `stokesforge-render`, its witness is in `agreement.rs`, the cache key is unchanged (or the change is justified in the report), and `stokesforge-verification` is green; a visual change is also **looked at** with `run-stokesforge`.
