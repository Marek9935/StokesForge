# Rendering

Three crates, and one rule that explains how they are split: **a plotting
feature never goes into a single backend** (invariant 5).

```text
stokesforge-render          all the rendering, generic over DrawingBackend
   ↑                        ↑
stokesforge-render-egui    stokesforge-render-svg
  (screen)              (SVG → PDF, PNG)
```

The two backends differ only in **how they put pixels down**. Everything
else — series types, scales, primitives, legend, decimation, clipping,
formulas — is in `stokesforge-render`.

**Who does what for interaction (#262).** Every `f64` computation — pixel ↔
data, zoom, pan, rubber-band rectangle, framing from a gesture, nearest
point — lives in `stokesforge-render` (`interact`, `view`, `hit`,
`series_selection`) and is tested without egui. `stokesforge-render-egui` keeps
only what touches egui: reading the wheel and the drag (`handle_navigation`),
converting `Pos2` ↔ `(f64, f64)` (`nearest_point` is an adapter there: it
applies `HIT_RADIUS` and returns a `PointHit` as a `Pos2`), putting down the
`Shape`s (`backend`, `scaled`, `cache`, `shape_tools`, `typst_screen`) and
*feathering*. `GraphView` holds a `ViewState` as a field and calls
`ViewState::commit_gesture` with the panels of the last plotted figure.

## `stokesforge-render` — the common base

| Module | What it holds |
|---|---|
| `text` | **the single source of text measurement** (invariant 4) |
| `fonts` | font choice, three embedded pairs or one system font |
| `pipeline` | the sequence of Plotters calls, written once |
| `series` | the six `PlotType`s translated into geometry |
| `scale` | the axis scales, including the logarithmic one |
| `paint` | the pixel primitives: sub-pixel strokes, markers, bars, whiskers |
| `clip` | geometric clipping of a polyline against the plot rectangle |
| `framing` | the margins of the automatic framing (`AutoMargins`) and the one rule that applies them (`auto_frame`, #529): see § Automatic framing |
| `legend` | the legend, laid out by hand |
| `decimate` | LTTB |
| `interact` | pixel ↔ data mapping of a plotted panel (`PanelTransform`, `Gesture`) and the point nearest the cursor (`nearest_point`, cursor as `(f64, f64)`, #262). For a caller that paints by itself (analysis preview, #261): `PanelTransform::new` (fractional area in `f64`, bounds in display order), `fit_range` / `axis_frame` (initial frame: the same rule and margins as the graph, `framing::auto_frame`, #529, #269; remembered bounds, inversion) and `snap_to_curve` (nearest point in X, average over *n* points; `snap_to_curve_zone` also returns the averaged zone, min and max abscissas and the real number of points, #334). `scale::axis_ticks` gives the ticks and their label through the pipeline path (`linear_key_points` + `label_count` + `TickFormat`) |
| `view` | the view state — zoom and pan (`ViewState`, `Framing`) — and the framing a gesture gives (`commit_gesture`, `commit_axis_gesture`), without egui (#262) |
| `hit` | component (title, plot area, axis, axis title) under a pixel, on the geometry allocated by Plotters (`DrawnPlot::title_height`, `DrawnPanel::axis_areas`) |
| `series_selection` | series under a pixel, on its actually plotted pixels, and handles of the selected series (#98) |
| `color` | reading of the spec's `#RRGGBB` colors (adapter of `stokesforge_plot::parse_hex`, the **single source** shared with the interface's picker), and the automatic ink contrasting with the background (`auto_ink`) |
| `formula` | Typst (a firm dependency, not a feature): the "rich text" style of titles, axis titles and legend, compilation, the cache |
| `sample` | two witness figures with explicit titles |

Curves keep their fractional coordinates after projection and clipping, then
are plotted to one sixteenth of a pixel on screen and in the SVG/PDF/PNG
exports (#150). Dashes follow the same precision. This avoids artificial
steps when zooming out, without smoothing the data; LTTB decimation is
unchanged. `stokesforge-render-egui/tests/jasco_zoom_out.rs` checks the two
framings of the real file `test/import/JascoUV_vis.csv`, fidelity to the
measurements and agreement of the screen/SVG vertices. To look at the same
figures:

```sh
STOKESFORGE_JASCO_CAPTURE=/tmp/jasco150 cargo test -p stokesforge-render-egui --test it jasco_zoom_out::
```

The titles of `sample::minimal()` and `sample::realistic()` are kept
to exercise the title bands and text measurement in the screen/export
agreement tests and the rendering benches (#103). These samples do not install
a default title: graphs created by the application, demo included,
or by `pyst.plot` without a `title` option have no title. The pipeline reserves
no band when `PlotSpec::title` is empty.

### Transparency

Any color of the spec can carry an opacity (`#RRGGBBAA`,
`color::rgba_or`): strokes, markers, bars, text, scales, background. A graph's
default background has no color (`stokesforge_plot::TRANSPARENT`).
A background of zero opacity is **not painted**: the SVG, PNG or PDF export has
no background (`stokesforge-render-svg`, test `a_colorless_background_gives_a_transparent_png`).
On screen, `stokesforge-app` paints a white under the figure
(`app::graph_window::display_backdrop`):
this white lives in the application, never in this crate, or it would be exported.
To choose the automatic ink, a (semi-)transparent background is judged
composited on white (`color::over_white`).

**Hit rectangle (#646).** A figure with nothing under it is selected in Word or
PowerPoint only by a click on a drawn line. The **EMF of the embedded object**
(Copy Graph with Data, the OLE update) therefore carries, when the background alpha
is 0 (`pipeline::figure_background_is_clear`; alpha 1 to 255, or an empty or
unreadable background, is a background and gets nothing), a full-size rectangle
filled with the stock null brush and pen: GDI draws nothing, and Office counts it
for the click. It is spliced into the SVG document the EMF is derived from, **after**
the pipeline, in `render-svg`'s `export.rs` (`render_svg::add_hit_area`, first child of
the root `<svg>`, `id="stokesforge-hit-area"`, fill-opacity 0), not in
`stokesforge-render`: it must not exist on screen, and the SVG backend of Plotters
drops an alpha-0 shape anyway; `emf.rs` recognises the id. It is **opt-in per call**
(`ExportOptions::hit_area`, `export_bytes_*_with_options`; on in `AppState`'s
`OFFICE_EXPORT`, off by default) and only the EMF takes it (`takes_hit_area`).

**SVG, PNG and PDF carry nothing**, on purpose. Measured on Windows 11 with Office
LTSC 2024 (trial 646-1, then the branch build): Word and PowerPoint select an SVG
picture (pasted from Copy Graph, or inserted from a file) by an empty area **only**
if something is painted there. A rectangle at `fill-opacity="0"` is ignored; the
same rectangle at **1/255** (`fill="#000000" fill-opacity="0.003921569"`, the least
an 8-bit alpha holds) makes the whole picture selectable and is the only solution
found for SVG. It was declined: it is still a change to the figure (a full-page
object in Inkscape or Illustrator, a fill that a PowerPoint "Graphics Fill" could
reveal), so a transparent graph pasted as SVG is still selected by a drawn line. To
offer it one day, let `takes_hit_area` accept `ExportFormat::Svg` and splice at
1/255. A PNG keeps alpha 0 and a PDF is unchanged. `examples/hit_area_kit.rs`
writes the variants tried in Office (SVG none, alpha 0, 1/255; EMF none and null
brush; the PNG).

### Text and scale colors: automatic ink

The graph title (`PlotSpec::title_color`), the title of each axis
(`AxisSpec::title_color`) and its scale (`AxisSpec::tick_color`: axis line,
ticks, labels, and the grid, taken at 20 % / 10 % opacity)
have their own color. An empty string means **automatic**:
`color::auto_ink(fond)`, white on a dark background, dark on a light one
(the choice with the best WCAG contrast ratio). Since #550 the graph carries a
**graph-level text colour** (`PlotSpec::text_color`) and **axes colour**
(`PlotSpec::axes_color`), and each part resolves its colour in this order: its
own colour if set, else the graph-level colour if set and readable, else the
automatic ink. One resolver per role in `pipeline.rs` (`GraphInks::text`,
`GraphInks::axes`): text for the graph title, the layer titles, the axis titles,
the free texts, the legend text and the colour bar labels; axes for the line, ticks, labels and grid of each axis. An unreadable
graph-level value is as good as an empty one. The text role also reaches the layer
titles, the legend text and the colour bar labels; the strokes (legend frame,
shape outlines, bar outlines) keep the automatic ink. Without any colour set,
the automatic ink is used for the
panel title, the frame and text of the legend, and the outline of bars. A dark
background therefore turns everything in automatic color to white at once —
on screen as in the export, since the pipeline is shared
(`stokesforge-render-svg/tests/colors.rs`).

Width of a free text, a title or an axis title (#244): `AnnotationSpec::width` / `TextFont::width` is a fraction of the
figure (bounded to `[MIN_WIDTH, 1]`, `effective_width`), `align` a `TextAlign`. The
pipeline derives a width in backend pixels from it (rounded: the family name
is kept forever), which travels in the **style family**, after the
font (`formula::family_with_layout`, separator `\u{1f}`); `formula::source`
then wraps the text in `#box(width: …pt)[#align(…)[…]]` (inside the rotation
if there is one). The whole box is the page: the size rendered at selection
is that of the box, the anchor stays its center. Both backends go
through `source`. For an area, `pipeline::font_style` takes the width of the figure (also for a vertical title); the legend does not use it. Tests: `the_width_of_an_axis_title_wraps_it`, `a_fixed_width_wraps_the_text`
(`render-egui/tests/annotations.rs`), `pulling_the_handle_fixes_the_width`
(`cache_session.rs`).

Font of a text area (issues #77, #78): the font and size of a
title, an axis title, the legend and a free text are fields of the
area (`stokesforge_plot::TextFont`), not content. The pipeline derives the style from it
(`pipeline::font_style`, size bounded to 4-200) and the font travels in the
**style family** (`formula::rich_style_font`: `stokesforge-typst|Fira Sans`, like
the angle of a rotated text); `formula::source` then puts `#set text(font: …)`
and `#show math.equation: set text(font: …)` before the text, and both backends
ignore it. The Math font follows (`math_family_for`): Libertinus Sans →
Libertinus Math, Fira Sans → Fira Math, Noto Sans → Noto Sans Math, a
system font → Noto Sans Math (fallback). Tests: `formula.rs`
(`an_areas_font_is_set_in_the_source_with_its_math`), `geometry.rs`
(`the_font_size_of_a_text_box_changes_its_size`), `stokesforge-render-svg/tests/typst.rs`.

Bold and italic of a whole area (#756): the legend and the colour bar hold no
markup, so `TextFont::bold` / `italic` say it (titles keep `#strong` / `#emph`
in their text). `formula::with_face` adds the flags to the style family and
`formula::source` puts `#set text(weight: "bold")` / `#set text(style: "italic")`
before the text, so both backends measure and draw the same faces; a family
without the face falls back as for a title. The legend entries, the bar's title,
break labels and tick labels follow (a styled bar's ticks are literal Typst, like
a bar with a set font); unset, the styles are those of before. The bar follows
the legend flag by flag (`ColorBarSpec::shown_font`), `Some(false)` overriding.
The `epaint` fallback of a text that does not compile stays regular. Tests:
`color_bar.rs` and `legend_box.rs` of `stokesforge-render-svg`,
`a_bold_legend_is_wider_on_screen`.

### Text variables and the legend text (#501, #499)

Legend text (#499): the text of each entry is `core::series_label(series, tree,
spec.legend_text_of(layer))`, the single function the legend and the series lists
read (#25): the setting of the legend that **shows** the line (#775), never of the
curve's own layer. `LegendText` (`stokesforge-plot/src/legend.rs`) says which header row
gives it; a typed name still wins; an empty chosen row is an empty entry (only
the default Long Name source falls back to the short name). A custom template is
Typst that reads the text variables below. `SeriesLabel::Template { template,
fields }` and `SeriesLabel::Typed { name, fields }` carry the text **as typed**
and the raw fields of the entry's own column (core never builds Typst); the
renderer binds them (`Prepared::legend_text`) and draws them with the rich style
(`Prepared::legend_is_typed`), every other label literally. A broken series with
a template says only that it is broken. The lists (Object Manager, series list,
curve picker of an extension panel) show `formula::plain_text` of the bound
template or typed name (#766, `state::series_list_entry`; memoized without a size
limit, as a list asks for every row on every frame). An empty text gives the grey
fallback of the lists (a row series: its row number), as does a template that
does not compile; a typed name that does not compile shows as typed, like in the
legend, and so does the name of a series whose Y column is gone. The legend-entry
name editor starts from `state::series_legend_label`, which keeps a typed name
as typed. « Custom… » starts from `LegendTextFrom::template()` of the
previous choice (`LegendText::choose_custom`, never over a typed template). A
row series ignores the template. Test: `stokesforge-render-egui/tests/agreement.rs`
(`#499` and `#501` sections).

Text variables (#501): **one binder** gives the variables to every Typst text of
a graph, the legend included. `VARIABLES` (`stokesforge-plot/src/legend.rs`, the
one table: `long-name`/`ln`, `short-name`/`sn`, `units`/`u`, `comments`/`c`,
`x-prime`/`xp`, the same names in every language; the help of every Typst field
lists them from it, `figure_texts::variable_help_rows`). `variables::bind(text,
values)` (`stokesforge-render/src/variables.rs`) puts in front of the text one
`#let name = "value";` per variable it **uses as code** (`#ln`, `#if u != ""
[…]`), the values as Typst string literals (`typst_string`: only `\` and `"`
escaped, so they draw literally, #33), on one line framed by two comments that
draw nothing. A math identifier (`$ln(x)$`) is never a variable, so the
logarithm stays the logarithm; a text that uses no variable comes back
byte-identical (same cache entry, same pixels); a `#let` of the user comes after
the preamble and wins. `variables::bind_spec(tree, spec, texts)` binds the
whole spec — graph and layer titles, axis titles (label and unit composed
first), free texts, colour-bar title and break labels — and **every entry point
calls it before `resolve_spec` and `figure_layout`** (screen, the three exports,
the copy, `pyst`, `frame_sizes`), so the size is measured on what is drawn. The
stored spec is never changed; Ctrl+Z restores the text.

Which column a text reads (`core::resolve::text_context`, Origin-like): a
bottom or top axis title the X column of the first series of the layer (an
ordinary layer without a series reads its right Y axis layers, which follow its
X axis, #769); a left
or right axis title the Y column of the first series on that side; a graph or
layer title and a free text the Y column of the first series of the layer (the
graph title: of the first layer that has one); a colour-bar break label the Y
column of the first series of its group, its title the first group of the bar;
a legend entry its own series. A hidden series counts, a row series does not.
`core::resolve::column_fields` gives the fields (the same for the legend). A
reference with no column (no series, column deleted) makes every variable the
translated « (broken reference) » of `FigureTexts`, on screen and in export.
One exception (#769): an axis title that is exactly the untouched default
`AXIS_TITLE_TEMPLATE`, on a layer without curves and with no column to read, draws nothing and reserves what
an untitled axis does; the stored text stays, so it comes back with a curve.

Explicit column (#501, lot 4, syntax of lot 5): `col` is a Typst dictionary,
`#col.A.ln` (any of the ten names: `.long-name`, `.u`, `.xp`…) reads column `A`,
whatever the context column; a name that is not a Typst identifier uses the
standard `#col.at("Abs 1").ln`. `A` is the **Short Name**, looked up in the
worksheet of the text's context column (a legend entry: of its series' column);
no other sheet. The binder (`used_in`) parses the text (code only, never math,
never a `.col` field) and collects the names it reads: the field accesses
`col.<ident>` and the literal `col.at("<name>")`. The one-line preamble then
holds `#let col = ("A": (long-name: "…", ln: "…", …), …);`, one dictionary per
collected name, every value a `typst_string`. A collected name that is no
column of the sheet (unknown, deleted, no context column) is still in the
dictionary with every field « (broken reference) », so the text compiles (no
red frame). Any other use (`#col.at(x)`, a bare `#col`, a method) puts **the
whole sheet** in. Core attaches the sheet (`ColumnFields::sheet`,
`resolve::with_sheet`) only when the text contains `col`, so the other texts are
byte-identical and borrowed. `strip_preamble` walks any `#let …;` to the `;`
outside a string. Renaming a Short Name breaks the references to it. The help
row of every field: `#col.A.ln`.

When Typst refuses a bound text, the `epaint` fallback (invariant 10) draws and
measures what the user typed: `formula::fallback_text` strips the preamble, so a
failed template shows `#ln #nope`, never the `#let` lines. The editors (the
Graph Properties fields, the in-place editor) show the typed source, never the
value. A field diagnoses `variables::diagnose_text`
(the text bound to empty values): `#ln` is valid, `#nope` is red. Tests:
`variables.rs` (binder, `bind_spec` by text kind, broken reference, `col`), `resolve.rs`
(`text_context`), `frame_sizes` in `shell.rs`, `agreement.rs` (legend template,
typed name, variable title on screen and in the SVG, `col` in an axis title and a typed name), `graph-properties/plot_settings/axis_title.rs`
(`a_variable_is_valid_in_a_text_field_and_an_unknown_name_is_red`).

### One legend per plot (#775)

A plot is an ordinary layer and the axis layers over it (`PlotSpec::plot_base`).
Only the ordinary layer's `LegendSpec` is drawn: an axis layer's stays in the
model (its font still feeds a colour bar of that layer) and `draw_panel` returns
no legend for it. `PlotSpec::legend_of(layer)` names the legend that lists a
layer, `listed_layers(holder)` the reverse, and every reader goes through them.

`LegendSpec::whole_figure` (« List curves of: Whole figure ») makes one legend
list every plot: `figure_legend()` is the first ordinary layer with it, whether
its legend is shown or not (hiding it must not bring the other legends back),
and `set_legend_whole_figure` keeps it on one legend at most. It goes with its
plot when that is deleted. `draw_on` then collects the entries of every plot,
sorts them by layer, merges the equal ones and paints the holder's box after the
last panel. Two entries share a line when they read the same text (typed or
literal) and have the same `legend::SampleLook` (what `series_key` draws: bar
fill, or line and symbol specs, and the broken state) and come from different
plots. `DrawnLegendRow::also` holds the other curves of a merged line.

### Fixed objects and drawing order (#775)

`PanelTransform::object_to_pixel` and `pixel_to_object` are the one reading of
the coordinates of a free text or a shape: data, or, with `frame_corner`, points
from a corner of the plot area (`corner_to_pixel`, `pixel_to_corner`, which the
pipeline uses as well). Hit boxes and handles read the drawn pixels. A fixed
object is drawn on the figure, not clipped by the plot area.

`with_move_with_data` converts between the two so that the object stays on the
same pixel. Plotters places a data point over one pixel less than the size of the
plot area and cuts it toward the origin, hence its own arithmetic there. The
screen converts with the frames as drawn, zoom included
(`GraphView::layer_transforms`). Deleting an axis layer converts with the export
layout (`frame_sizes::layer_transforms`), positions counted from the plot frame.

A lone layer draws its legend, then its shapes, then its texts. A plot with axis
layers draws the curves of all its layers, then every shape and then every text
(layers in order), then the legend; a whole-figure legend is painted last.
`DrawnPanel::legend_above_objects` makes the hit test follow that order. A theme
never carries `frame_corner`: objects are not part of a theme.

Legend box (#507): `LegendSpec` carries the frame (shown, colour, thickness in
pt), the background (empty = the panel's, else `#RRGGBB[AA]`), the number of
columns, the row and column gaps and the swatch length; every empty / `None`
value is today's constant (`LegendSpec::DEFAULT_*`, read through the clamping
`*_pt` accessors), so a file that never set them draws the same pixels.
`legend::draw` lays the entries out **column-major** (fill down first, then the
next column; columns capped at the entries, one column width per column), the
« … and N more » line spans the full width under the grid, and
`DrawnLegendRow` carries the series of the line (`curve`: its layer's index in
the spec and its rank there) and `center_x` / `width` next to `center_y` / `height`:
`hit::component_at` checks x as well, so a second column picks its own series,
and `legend_entry_screen_box` returns the entry's cell (a lone column still
spans the whole frame). The legend never moves the plot area: an automatic
legend (no anchor) is laid out at its corner, `legend_margin` pixels (the
graph base's, 8 by default) from the plot area's edges, from the box size
measured at each draw, so it grows **inward** when a name gets longer, a curve
is added or the font grows, and it follows neither zoom, pan nor typed From/To
(#663). **Overflow (#663):** a box wider than the plot area keeps its margin
from the area's left edge and leaves through the right one, unclipped, with no
warning (`left.max(margin)`); a box taller than the area lists only the rows
that fit inside the area less the margin (at least one entry), then the
« … and N more » line, whose row is counted in the room; more columns bring
the entries back (`rows_fit` per column; it applies to a dragged legend too).
**A dragged legend** (`LegendSpec::offset`, `LegendOffset`) is attached to the
plot frame from its nearest corner, in figure pixels, positive inward: the box
grows away from that corner (`LegendPlace::Offset`), may be dropped outside the
frame, and zoom, pan and typed From/To never move it. `legend::offset_for_box`
is the one rule (corner = quadrant of the box's centre against the area's
centre, exactly in the middle left/top) shared by the drag
(`GraphEvent::LegendMoved`, `Action::SetLegendOffset`) and by the conversion of
an old data anchor; a non-finite offset reads as no offset (invariant 10). An
old file's anchor (`legacy_anchor`, the centre in data) is converted at opening
by `freeze_auto_ranges` (`convert_legacy_legend`, drawn with the export's
measurement, so within a pixel; a hidden legend waits for the command that shows
it; a plain load such as a CLI export still draws it at its projected centre).
Titles, axis titles and the colour bar keep their data anchors. A **thick frame is a
closed path**, not a `Rectangle`: the SVG backend of Plotters writes no width
for a rectangle outline (frame off != thickness 0, and `paint::stroke_width`
rounds, minimum 1). The object-manager thumbnail keeps the 26 pt swatch
(`legend::KEY_WIDTH`). The colour bar has its own font (#614), see "Colour bar" below. Tests:
`geometry.rs` (`the_default_legend_box_keeps_todays_formula`,
`three_entries_on_two_columns_fill_down_first`), `hit.rs`,
`render-svg/tests/legend_box.rs`, `agreement.rs` (`#507`).

The title and the legend are **selected** by a click (`GraphView::selected_text`,
blue frame like a free text, issue #77); a legend entry designates the
whole legend, which can also be moved by dragging it from an entry.

Fonts in text (issue #63, **replaced** for the choice of font by what
precedes — the bar no longer puts down a font tag; a `#text(font: …)`
typed by hand is still read): a text can name its font,
`#text(font: "Fira Sans")[…]`. The Typst `World` (`formula::requested_fonts`)
reads these names in the markup and loads the requested family, embedded
(Libertinus Sans, Fira Sans, Noto Sans) otherwise installed on the machine
(`fonts::available_families`, `fontdb` database scanned once). Not found:
Typst falls back to the document font, the text does not disappear — but the
figure changes from one machine to another, since only the embedded fonts
travel. Bold comes from the `wght` axis of Noto Sans; italic from the
italic face of Noto Sans embedded with it (Typst does not fake italics).
Fira Sans embeds Regular, Bold, Italic and Bold Italic, Libertinus Sans
Regular, Bold and Italic (#584; `FontSet::sans_faces`, Regular first), and the
`World` knows them all: `#strong` and `#emph` draw real faces on screen and
in the three exports, with or without a `#text(font:)`. Libertinus Sans has
**no Bold Italic**: bold and italic together draw the Italic at regular weight
(Typst picks the style before the weight), and the click on **Bold** or
**Italic** that leaves the selection asking for a face its family does not have
says it in the status bar, in orange (`status-font-face-missing`; decided at the
click by `formula::face_gap` and `text_format::styles_in`, S-M4 / S-R18 of
`docs/interface-standard.md`). What counts as bold or italic is read from the
Typst syntax tree by one function, `markup_nodes::markup_nodes` (#587): the
wrapper nodes of a text (`#strong[…]`, `*…*`, `#text(weight: "bold")[…]`, any
other call with a content block, math and raw as indivisible nodes) with their
character ranges. The Bold / Italic buttons (state and removal), `styles_in` and
therefore this message all go through it, so a hand-typed `*x*` asks for the
bold face like `#strong[x]`, and math `$a_b$` or an escaped `\*` ask for
nothing. The same message follows a gesture that changes a
**font** under text that already has the tags (the Font list of the bar, the
font of the whole graph in Graph Properties, a theme): `AppState::dispatch`
compares `face_gaps::face_gaps` of the graph before and after `SetTextFont`,
`SetAnnotation`, `SetPlotSpec` and the theme applies, and says the first gap the
gesture created (a gap already there, Undo and Redo, a hand-typed
`#text(font:)` say nothing). In the Graph Properties window the history macro's
own notice ("Edit Graph Properties") hides the line, so `end_plot_macro` says it
again at close if the gap is still there. An installed family brings **all**
its faces (`fonts::family_faces`: Regular, Bold, Italic, Bold Italic, Light,
...) and Typst picks by style and weight, so `#strong` / `#emph` on a system
font use its real Bold / Italic (#574); a family with only a Regular face stays
regular (no faked bold).

`formula::diagnose(texte)` returns the Typst error message of a rich text (or
`None`), memoized per text: rendering falls back to plain text by itself, and the interface
(`plot_settings::formula_field`, #240) uses it to paint the field red.

A Typst formula follows the same color (issue #30): the backends pass
`style.color()` to the compilation (`formula::ink`), which puts
`#set text(fill: rgb(…))`. The color is therefore **in the rasterized image** or
in the SVG fragment, not a tint applied afterwards: a color written in the
formula itself (`#text(fill: red)[…]`) keeps priority. A text of
zero opacity draws nothing, formula included.

Plotters' `configure_mesh` has only one axis-title style and one
axis-line style for the two main axes: the bottom axis and the left one
are therefore plotted in **two passes**, each cutting out the other axis
(`pipeline::AxisColors`). The geometry does not depend on it.

### The order in which a panel is plotted

This order is not arbitrary; each step depends on what the previous one
learned.

1. **prepare** each series into geometry (`series`) — the scale of its axis is
   applied, histograms are binned. Framing and plotting will then read
   **the same** geometry, so they cannot read it differently;
2. **frame** the axes on this geometry;
3. **build** the plot area — only here does the width in
   pixels exist;
4. **decimate** (`decimate`), which needs this width;
5. **paint**, in pixels (`paint`);
6. **the legend** last, on top, and measured by the same path as the
   axes (under the colour bar, the moved titles and the free texts; with
   layers over this one, after the last of them, #172).

None of this knows the type of the plotted columns: the pipeline receives
`ResolvedValues`, that is `f64`s, and it already discards non-finite points.
This is what let **mixed-type columns** come in
without a line of rendering moving: `stokesforge_core::Column::numeric_view` gives `NaN`
for a text or empty cell, so a mixed column plots exactly its
numeric cells (`stokesforge-render/tests/geometry.rs`,
`a_mixed_column_draws_only_its_numeric_cells`). The right place
for this kind of translation is always that one — upstream, once — and
never a backend (invariant 5).

### Two Plotters traps, to know before touching rendering

`plotters` is taken **without its fonts** (`default-features = false`).

- A `DrawingBackend` that does not override `draw_text` **panics** at the
  first tick.
- One that does not override `estimate_text_size` measures text by the
  **number of UTF-8 bytes** — silently.

And the blind spot that follows: `configure_series_labels` and `MultiLineText`
measure the text **themselves**, through `FontData::estimate_layout`, hence by the
naive heuristic, **never** through `estimate_text_size`. This is the precise
reason why `legend` is written by hand rather than delegated.

Where measurement enters the geometry, concretely: `DrawingArea::titled` —
called as soon as a graph or panel has a title — asks `estimate_text_size` for the
height of the title, then **lowers the top of the plot area** by that
height. A measurement that is wrong by a few pixels moves the whole area, axes
included, without raising any error.

### Why plotting goes down to pixels

Three needs do not go through `ChartContext::draw_series`:

- **stroke styles** — a dash is measured in pixels, not in data
  units, and `DashedLineSeries` knows only a two-beat pattern;
- **markers** — Plotters has no ready-made element for the square, the
  diamond or the straight cross;
- **the legend**, for the reason above.

Going down to pixels costs neither fidelity nor agreement: it is the same code, in
the shared pipeline, that computes the integer coordinates; the two backends
see only a `draw_path`, a `draw_rect` or a `draw_circle` already resolved.

### The logarithmic scale transforms the data, not the type

Plotters can do a log axis (`LogRange`) and that is **not** what is
done: `LogRange` changes the *type* of the coordinate, hence the type of the
`ChartContext`. With two axes, two scales and a secondary axis, the function
that plots a panel would exist in **eight** monomorphizations — exactly the
divergence the single pipeline exists to prevent, coming back in through the
type system's door.

Here: a single coordinate type, linear `f64`, and the scale applied **to the
values**. Only two places know there is a scale: the input
(`forward`) and the labeling (`format_tick`). The price, in one line: the
ticks are **decades**, not the minor ticks that `LogRange`
knows how to put down.

**Tick label factor (#676).** `AxisSpec::tick_label_factor` multiplies the **displayed** tick values (0.1 reads 10 with 100). Only the scales whose labels are decimal data values read the factor (`AxisScale::takes_label_factor`: Linear, Reciprocal, Offset Reciprocal, Probability, Logit); it is kept but ignored on Log10, Ln, Log2 and Probit, by `AxisSpec::tick_label_multiplier` and again by `scale::effective_multiplier`. Data, framing and `AxisTransform` never read it, but the **ticks do**: they are picked among round **displayed** numbers (form 676-1 card F3), through the `_scaled` twins `key_points_scaled`, `minor_key_points_scaled`, `uneven_ticks_scaled` and `TickedRange::new_scaled` (factor 2.54 gives 0.5, 1, 1.5 on a linear axis: the interval `range * m` goes to Plotters and the points come back divided by `m`; Reciprocal takes `decade_candidates(range * m) / m`; Offset Reciprocal and the narrow fallback take Plotters' values of the displayed interval; Probability and Logit keep their fraction candidates, so with a factor that is not a power of ten the labels are products). `TickFormat::scaled(.., multiplier)` is the funnel (`new` is the factor 1): decimals come from the displayed numbers, `with_label_every` reads its own multiplier. The pipeline gives the same multiplier to the edge reserves, `count_of`, the tick marks, the minor ticks, the grid and the formats; `tick_count_scaled` and `with_collisions` measure the displayed text. A mirror axis uses its source's formatter. The analysis preview (`axis_ticks`) and the colour bar stay in data units. A product that overflows writes an empty label. Witnesses: `scale.rs` tests, `render-svg/tests/tick_density.rs` and `edge_labels.rs`, `render-egui/tests/agreement.rs`, battery `b13`.

**Tick notation (#689).** `AxisSpec::tick_label_notation` (`TickNotation`: Automatic, the default, Decimal, Scientific, Engineering) chooses how an axis writes its labels; nothing is chosen from the numbers, so the fixed label bands (`Y_LABEL_AREA` 64, `X_LABEL_AREA` 52) do not grow and a wide label may overlap the axis title (accepted; "-1234567" still fits the 66 px before the image edge: `MARGIN` + `Y_LABEL_AREA` minus the label gap). **The one exception is the Scientific room (#696):** a Y axis that is visible, writes tick labels and is in Scientific makes its label band wide enough to keep them clear of its rotated title. `CellPlan` keeps, per side, the width needed (`need_left` / `need_right`, the largest of the cell's layers): `scientific_width` (the template label plus `LABEL_GAP`) plus the height of the title of the axis whose band it is (`need`; 0 when that title is hidden or its label empty, a hand-dragged title still counts), measured on a fixed one-line sample ("Hg") at the title's size and family: the room covers a one-line title of that size, never its text, so graphs with the same notation and digits stay aligned whatever their titles (a wrapped or multi-line title is not counted). The template is the widest label the axis's digits setting can write ("-8.", digits - 1 times "8", "×10⁻⁸⁸"), measured through the probe at the axis's label size (graph scale and fonts follow). The room is `max(0, need - the band drawn without it)` (`room_left()` / `room_right()`, the band being `band_left()` / `band_right()`, growth of the text of all the layers included), added in `left_area` / `right_unit` and left out by `tuck_right`, never part of `Grow`. It follows the digits, never the data. The frame keeps its size and the image grows (a Fixed figure reports `fixed_overflow`, a Free cell keeps its stored Left). Which axis decides: left band = `spec.left`, right mirror with labels = its source `spec.left` (a mirror has no title), overlaid right axis = the layer's `spec.left`. Automatic, Decimal and Engineering keep today's bands to the pixel; the X axis is untouched. **Automatic is the code of the scale as it always was** (`TickFormat::automatic_label`); the others go through `TickFormat::notated_label` and the writers `format_positional`, `format_scientific` and `format_engineering` (`scale::write_notation`), set by `TickFormat::with_notation(notation, digits)` at **every** site (edge reserves, `count_of`, `collide`, the secondary axis) and by `scale::LabelForm` in `tick_count_scaled`; the colour bar and the analysis preview (`axis_ticks`) stay Automatic. The value written is the tick times the factor, the decimal comma is applied after ("1,5M"), the minus is ASCII, a tick closer to 0 than 1e-9 of the largest is "0". Scientific: "1.5×10⁶", `AxisSpec::tick_label_digits` significant digits (1 to 10, default `DEFAULT_TICK_LABEL_DIGITS` = 2), a fixed count, zeros kept ("1.0×10⁶"), plain rounding. Engineering: the exponent a multiple of three, the SI prefixes y z a f p n µ (U+00B5) m, none, k M G T P E Z Y (kilo is a lowercase "k"), the integer part never rounded ("250k" at 2 digits, "1.50M" at 3), a carry moves to the next prefix ("1.00M"), beyond the prefixes the ×10ⁿ form. Decimal: positional, twelve significant digits, never an exponent. Per scale: Linear, Reciprocal, Offset Reciprocal, Probability, Logit and the data ticks of Log10, Log2 write the value (0.5 reads "5.0×10⁻¹" or "500m"); the Log10 decades read "10000000", "10⁶", "1M"; Log2 powers read the number in full, or rounded at the digits; **Ln** (powers of e) and **Probit** (probits) ignore the setting. A mirror axis uses its source's; a **derived top axis** (#657) writes its own numbers through `DerivedTicks` with the **top** axis's notation and digits (`DerivedTicks::with_notation`, `derived_tick_count` takes the top's `LabelForm`), never the bottom's, and the bottom's factor never applies. Witnesses: `render-svg/tests/derived_top.rs`, `scale.rs` tests,  `render-svg/tests/tick_notation.rs`, `tick_density.rs`, `edge_labels.rs`, `mirrors.rs`, `render-egui/tests/agreement.rs`, battery `b13`.

On a log scale, zero and negatives have no image: they are removed from the
plot, as `NaN`s already are.

**Three logarithmic scales (#656).** `AxisScale` is `Linear`, `Log` (log10),
`Ln` and `Log2`. `forward` is `log10`, `ln` or `log2`, `inverse` the matching
power, and the domain (`x > 0`) is the single predicate `AxisScale::accepts` /
`ScaleDomain` of `stokesforge-plot`, shared by the settings dialog, `pyst` and
the themes. The transformed axis is the same line for the three, in another
unit, so a point lands on the same pixel; the major ticks are evenly spaced
integers in the transformed space (Plotters' path is unchanged, lowered until
every key point is whole): powers of 10, of e, of 2. Over **fewer than three
whole powers** (`scale::ticks_as_data`, #680: 1 to 10, or 2 to 7, or e to e²)
the axis writes round **data values** instead, through the uneven-ticks path
below (2, 3, 4, 5, 6, 7; 2, 5, 10, 20, 50; 1, 2, 5, 10; Plotters' nice values on
a very narrow range), never a power and never a raw `f64`; each label carries
its own decimals, at most the axis's (0.02, 0.1, 1, 10, not 1.00 or 10.0, #685),
and `e` notation outside [1e-4, 1e6): the one predicate
depends on the scale and the range only, so the count loop of `tick_count`
cannot flip it; such an axis behaves like the uneven scales (every candidate a tick, colliding labels dropped by `TickFormat::with_collisions`). An Auto axis of one decade is in that case too; two decades or
more keep their ticks. Labels over three powers or more: `Log` as before; `Ln` `e⁻¹`, `e⁰`, `e¹`… (one function,
`format_ln_power`); `Log2` decimal (1, 2, 4, 8…) from 2⁻⁶ to 2²⁰, `2ⁿ` with
Unicode superscripts beyond. Ticks never go through Typst. Minor ticks: `Log`
keeps 2 to 9; `Ln` and `Log2` have none until the major step exceeds one unit,
then the interleaved powers. A later scale adds a variant, a `forward`/`inverse`
pair, a domain and a label function, nothing else.

**Reciprocal, Offset Reciprocal, Probability, Probit, Logit (#656).** Still a
transform of the values: `forward` is -1/x, -1/(x + offset) (increasing, so
"From" stays left or bottom and `explicit_range` reads `low < high` the same
way), the normal quantile (Wichura AS241, `normal_quantile`) for Probability and
Probit, ln(x / (1 - x)) for Logit. The scale and its offset travel as an
`AxisTransform` (`AxisSpec::transform()`), never as a bare `AxisScale`. The
domain is `ScaleDomain` (non-zero, shifted non-zero, open interval (0, 1)).
**Uneven ticks.** Those of Reciprocal, Offset Reciprocal, Probability and Logit
are not evenly spaced in the transformed space (Probit is: it is labelled in
probits, 5 + the quantile, like a linear axis on `t`: 3, 4, 5, 6, 7, finer when
zoomed in), so **one** function, `scale::key_points`, gives the major ticks
(nice data values mapped to the transformed space, the most important first up
to the tick count: 1-2-5 per
decade for Reciprocal and for a logarithmic axis over fewer than three powers, Plotters' nice data values for Offset Reciprocal, the
fraction table 0.001, 0.01, 0.05, 0.1, 0.2… 0.99, 0.999 for the fraction
scales; `minor_key_points` gives the rest). Tick marks, labels, grid, the label
reserves, `tick_count` and the analysis preview all read it. Labels and grid
come from Plotters through `scale::TickedRange`, the single coordinate of every
axis: it delegates to `RangedCoordf64` (no pixel moves for Linear and the logs)
and imposes these key points for the uneven scales, so the screen and the SVG
agree (invariant 5). #657 (a top axis in 1/λ) reuses it. **Colliding labels:**
the ticks stay, and `TickFormat::with_collisions` keeps a label only if it
clears the labels already kept, taken from the most important (round decades,
then 2 and 5, then the rest), so 0.5 to 20 on Reciprocal keeps every round
value that fits and not just the decades; the tick of a dropped label stays
unlabelled. Labels: fractions for Probability and Logit, probits for Probit
(`probit_label`, the one function), data values for the reciprocal scales. Framing: a reciprocal axis keeps one side of the pole
(`scale::Side`: positive when there is data on it) and a margin never carries an
edge across it; a fraction axis never frames 0 or 1 (`scale::confine` caps the
transformed bounds). Zoom and pan stop at the pole and at 0 and 1.

**Hidden points (#684).** The points an axis scale cannot place are counted by
the pass that drops them (`series::prepare`: `Prepared::hidden`, `hidden_x`,
`hidden_y`), once per point even when both axes refuse it, only for a finite
value (never a `NaN`, an empty cell, a broken or unknown series; a histogram
counts its values, not its bins). The points on the far side of a reciprocal
pole, clipped by the framing, are counted too (`series::count_far_side`): the
side shown is the one of the range (typed, or frozen at the command, #529) or,
under Auto, the one Auto keeps. A point beyond a range on the shown side is not
hidden by a pole and is not counted. The counts
sit on `DrawnPanel::hidden_points` (per axis, `HiddenPoints`) and
`DrawnPlot::hidden_points` (total), identical on screen and in the SVG (the
agreement test). The one entry point for a caller with no drawing of its own is
`stokesforge_render_svg::hidden_points`, which always draws the geometry (unlike
`freeze_auto_ranges`, it does not stop when every range is frozen). With no
value, or one value, in the domain, `framing::auto_frame` takes the scale's
usual range: 1 %..99 % for Probability, Probit and Logit (widened to hold a value
in the tails), the decade or the power holding the value for the logarithms (1
to the base with none), half to double the value for Reciprocal and Offset
Reciprocal (1 to 10 with none, in `x + offset` for the latter).

### Reference lines (#665)

`AxisSpec::reference_lines` (`Vec<ReferenceLine>`: value, colour, dash) holds straight lines at data values, drawn across the plot area
**without the grid** (Origin's Reference Lines). `pipeline` draws them in **one**
place for both backends (invariant 5), after the axes and the grid Plotters
drew in the same mesh pass and **before the series**, so they are under the
curves. Look: one pixel, with the line's dash (`LineStyle`: Solid, Dash, Dot,
cut by `paint::dashes`, #686). Its colour, when empty or unreadable (Auto), is
the scale colour (`AxisSpec::tick_color`, or the graph's axes colour) at 50 %
opacity (`REFERENCE_LINE_OPACITY`: more than the grid's 20 % and 10 %, less than
the axis line), dashed or not; a picked colour is drawn exactly as picked. A line is drawn only when the
axis scale accepts the value (`scale::forward` gives an image: `AxisTransform::accepts`,
so 0 is drawn on Linear and on Offset Reciprocal, not on Log, Ln, Log2,
Reciprocal, Probability, Probit, Logit) **and** its image lies strictly inside
the visible range, whichever order the bounds are in (an inverted axis draws
it); nothing is drawn on the frame's edge, nothing is ever drawn outside the
frame, never a panic on a non-finite value. A reference line never takes part in
the automatic framing (0 does not stretch a 1..5 axis). Which axes: bottom and
left of an ordinary layer and the own axes of an overlaid layer (its top and
right; the lines of its Y axis stay when that axis is hidden, #754). A mirror
axis (top, right) has no list and draws nothing. Themes never set them (`theme_family`: `never`, data
values like the range) and `GraphTheme::capture` leaves them behind.

### Clipping: in pixels, not in data

A logarithmic axis is linear only in the transformed space; a straight line
in data coordinates is therefore not necessarily a straight line there — but it
**becomes** a straight line again once projected to pixels, the
pixel ↔ transformed projection always being affine. A segment/rectangle
intersection is an operation on straight lines: it must be done after the projection.

Algorithm: Liang-Barsky on an axis-aligned rectangle (the plot
rectangle is never tilted).

Markers, whiskers and bars are clipped the same way (#690), whatever the
scale: a symbol whose centre is outside the plot rectangle is not painted (nor
selectable; a centre exactly on the edge stays), a whisker is cut at the edge
and carries a cap only at an end the clip did not move, a bar entirely outside
is not painted. Plotters' truncation onto the edge is never relied on. The
filter works on pixels after the projection, never on data (invariant 10: a
value beyond the range is not hidden data), and never inside `paint`, whose
`symbol_at` also draws the legend.

### LTTB: what it fixes, and what it does not

This is written here rather than diluted elsewhere, because the measurement contradicts
intuition:

| series | points/series | total | tessellation | what LTTB removes |
|---|---|---|---|---|
| 50 | 6,000 | 300 k | 18.3 ms | ~73 % of the points |
| 500 | 600 | 300 k | 22.7 ms | **nothing** |

600 points spread over 1,600 px are already undersampled. The document's load
case — 500 spectra of 600 points — gets its load from the **number of
series**, not their length; the lever that covers it is *feathering*,
not this one. LTTB serves **the other case**: a few very long series, the one
of acquisition.

*Largest Triangle Three Buckets* picks in each slice the point forming
the largest triangle with the point kept on the left and the average of the
right slice: concretely, **it keeps the peaks**, where "one point in
N" loses them.

### Large-curve bench (#141)

The manual test `stokesforge-render-egui/tests/curve_bench.rs` compares
100,000, 1,000,000 and 10,000,000 points **in total**, spread over one or ten
series. It uses the shared pipeline, `ShapeCache`, `ViewState` and the
real egui tessellation, without a window or a GPU renderer. The kept bench calls
`pipeline::draw_on`, with normal LTTB. The experimental mode without LTTB was
removed after the measurements: no public API dedicated to the bench is added.
Its historical results stay recorded below; they are no longer
replayed by this command. The existing screen/SVG agreement tests cover
production decimation. The bench is `#[ignore]`, outside ordinary CI.

```sh
cargo test -p stokesforge-render-egui --release --test it curve_bench::curve_bench_large_volumes -- --ignored --nocapture --test-threads=1
```

`STOKESFORGE_BENCH_POINTS=100000,1000000` limits the volumes;
`STOKESFORGE_BENCH_FRAMES=5` sets the number of frames per regime (at least
3). Each `IMAGE` line gives the medians of the pipeline (resolution,
preparation, framing, LTTB, projection, clipping, Plotters and collection), of
the egui frame before tessellation, of the tessellation and of the CPU total, then
the maximum of the total, the mesh bytes and the removed points. The medians
per phase do not necessarily add up to the median of the total.

Protocol: 800 × 600 figure, scale 1, numeric columns, shared
abscissas, deterministic signal with two frequencies, no title or legend
(hence no Typst compilation). One warm-up frame is excluded. "Cold"
means the **shape cache invalidated**, not the fonts or the CPU caches.
The zoom varies a central framing of about 80 % with full anti-aliasing;
the pan moves this framing with the cut fringe, as during a drag.
The "warm" frames repeat the last framing without changing the generation;
they correspond to a frame repainted during a pause of the gesture.
`window_warm` keeps the initial framing and the key (cost of the graph when
its window is moved; the application chrome is excluded).

The `PHASES` lines measure `series::prepare` and the isolated LTTB separately
on its geometry, at the real threshold of the plot area. They help identify
the CPU cost, but **must not be subtracted** from the pipeline: allocations
and memory locality differ. The mesh bytes are
a quantity to upload, **not a GPU time**: neither submission, nor driver,
nor rasterization, nor presentation/vsync is measured. The total also excludes
freeing the meshes after measurement, the model and startup.

#### Measurements of 6 October 2026

Intel Core Ultra 7 155H (22 logical processors), Linux x86-64, Rust 1.98.1,
egui 0.36.2, `release` profile, five frames per regime. Non-dedicated
work machine, CPU frequency and affinity not fixed. The tables below
come from the second pass, after our builds finished; they are not
guarantees for other machines nor a native window throughput.

With LTTB (median CPU times in ms; isolated preparation and LTTB outside the total):

| Total points | Series | Isolated preparation | Isolated LTTB | Zoom pipeline | Zoom tessellation | Cold zoom total | Cold pan total | Window, warm cache |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | 1 | 0.27 | 0.17 | 1.03 | 0.04 | 1.08 | 1.06 | 0.05 |
| 100,000 | 10 | 0.28 | 0.36 | 1.42 | 0.53 | 1.97 | 1.91 | 0.75 |
| 250,000 | 1 | 1.84 | 0.78 | 4.78 | 0.10 | 4.94 | 3.43 | 0.11 |
| 250,000 | 10 | 1.37 | 1.21 | 5.57 | 1.52 | 7.21 | 3.44 | 1.53 |
| 500,000 | 1 | 1.81 | 1.22 | 7.33 | 0.08 | 7.44 | 7.71 | 0.10 |
| 500,000 | 10 | 2.22 | 1.66 | 8.25 | 0.88 | 9.20 | 9.53 | 1.48 |
| 1,000,000 | 1 | 3.03 | 1.74 | 10.48 | 0.05 | 10.55 | 10.36 | 0.05 |
| 1,000,000 | 10 | 2.90 | 2.08 | 10.95 | 0.61 | 11.59 | 11.40 | 0.68 |
| 2,000,000 | 1 | 6.75 | 4.35 | 23.93 | 0.06 | 24.02 | 24.20 | 0.07 |
| 2,000,000 | 10 | 6.56 | 4.11 | 23.20 | 0.86 | 24.09 | 24.22 | 0.89 |
| 5,000,000 | 1 | 34.82 | 9.01 | 80.70 | 0.07 | 80.83 | 79.43 | 0.06 |
| 5,000,000 | 10 | 34.15 | 9.67 | 79.73 | 0.75 | 80.54 | 81.20 | 0.87 |
| 10,000,000 | 1 | 66.97 | 17.43 | 159.85 | 0.06 | 159.96 | 153.72 | 0.05 |
| 10,000,000 | 10 | 71.69 | 18.92 | 163.00 | 0.93 | 163.94 | 163.88 | 0.86 |

The witness without LTTB confirms its usefulness (median CPU times in ms):

| Total points | Series | Cold zoom | Cold pan | Window, warm cache | Window meshes (decimal MB) |
|---:|---:|---:|---:|---:|---:|
| 100,000 | 1 | 7.24 | 3.66 | 5.20 | 15.58 |
| 100,000 | 10 | 11.10 | 4.54 | 10.47 | 19.03 |
| 1,000,000 | 1 | 82.03 | 55.58 | 53.97 | 152.36 |
| 1,000,000 | 10 | 80.85 | 80.28 | 63.36 | 155.74 |
| 10,000,000 | 1 | 971.67 | 821.00 | 633.80 | 1520.35 |
| 10,000,000 | 10 | 821.90 | 732.42 | 525.63 | 1523.50 |

**Reading for the CPU/GPU decision.** The 60 frames/s budget is
16.7 ms for the **whole** frame, of which the bench measures only the CPU part of the
graph. The million points stay under this budget in the reference pass;
the cases of two million and above exceed it. The observed crossing
is therefore bracketed between one and two million points in total on this
machine, for these curves and this width. It does not define a cap
of the model: the data stay plottable, the interaction slows down.

At ten million, more than 99 % of the CPU total during zoom/pan with LTTB belongs
to the frame before tessellation. The threshold is 1,424 points per series: the final
mesh is small, but preparing, framing and decimating still walk over the whole
data at each generation. The warm-cache frames with LTTB
stay small; without LTTB the cache keeps huge paths that egui
re-tessellates and clones at each frame (up to about 1.52 GB of meshes at the
initial framing).

A first pass during builds gave about 30–32 ms at
a million points (one series) and 191–410 ms at ten million; the second gives
about 10–11 ms and 154–160 ms. This spread justifies keeping manual
measurements and medians, rather than a timing assertion in CI.

**Decision:** the GPU path is dropped at the end of this experiment (#141).
These measurements do not justify developing Vello or a direct wgpu
path for the already-decimated long curves: replacing only
the tessellation removes almost nothing of the measured CPU cost. The lead to study
together is the reuse of the prepared geometry and/or a multi-level
decimation, keeping scientific fidelity and backend agreement.
No optimization or GPU path is implemented here.

The real GPU upload remains **unmeasured**; separating it requires a bench with a
native renderer and a synchronization protocol. The pipeline still groups
preparation/framing/projection/clipping and Plotters calls: the side measurements
isolate the algorithms, not exactly their share in each frame. The
conclusion concerns a few long curves; it does not settle the case
of hundreds of small series, nor the cost of Typst, of mixed columns or
of high-resolution rendering.

### Fonts

Three embedded text + Math pairs (Libertinus, Fira, Noto — SIL OFL 1.1,
provenance in `vendor/fonts/README.md`; the text font brings its bold and
italic faces, `FontSet::sans_faces`, #584), or a system font by its name
with fallback on Noto.

`text::font_definitions` stays the single source of measurement: this module gives it
a **parameter** (`FontChoice`) instead of freezing it. Hence a single entry
point `fonts::resolve`, and not two functions "for the screen" / "for
the export" — a caller that changed font on one side only would reproduce
exactly the defect `text.rs` exists to prevent.

### Graph font and text scale (#545)

`PlotSpec::text_font` and `text_scale` are the **graph default** of every text
left on Auto; `PlotSpec::graph_text()` (sanitized: a non-finite scale is 100 %,
others clamped to 25-400 %) gives a `stokesforge_plot::GraphText`, and **that is
the one place that decides** a text's size and family: `GraphText::size` (own
size, else the built-in size of the role times the scale, clamped to
`TextFont::SIZE_RANGE`) and `GraphText::family` (own family, else the graph's,
else the embedded default). Today a size set by hand is absolute and the scale
does not multiply it (decided after the trial of #545: what is typed is what is drawn). The role
constants are `TITLE_SIZE`, `PANEL_TITLE_SIZE`, `AXIS_DESC_SIZE` (axis titles and
free texts that follow the graph, `AnnotationSpec::follows_graph_size`) and
`LABEL_SIZE` (ticks, legend, colour bar). Rich texts go through `font_style`;
**tick numbers** go through `tick_style(graph, axis.tick_label_size, …)`, per
axis (#545: a size set by hand on the axis is absolute, else the built-in size
times the scale; the tick count, the edge reserves and `Grow` read the same
per-axis size): with no graph font they are the
`epaint` text of before (so an untouched graph keeps its pixels), with one they
are literal Typst text in that family like the colour-bar numbers.

**Style of the tick numbers (#756).** `tick_style(graph, &axis.tick_font(), …)`:
an axis with its own family, bold or italic writes literal Typst
(`with_face`), otherwise the styles are those above. The label bands grow by
`face_room`: the excess of a fixed sample (`TICK_SAMPLE`) in the styled font
over the graph font, both measured by Typst (width beside Y, height along X),
never by the data; it goes to the bands the numbers are written in (overlay:
top and right; mirror: from its source). The numbers take
`tick_label_color`, else the colour of the line (`AxisColors::numbers`). A
mirror, the derived top included, writes with the style of its source. Tests:
`render-svg/tests/tick_font.rs`, `agreement.rs`.

**Invariant 4 holds**: the size that measures is the size that draws
(`edge_reserves`, tick count, `text_band`, `Grow`, the drawing all read the same
`GraphText`). The axis areas grow with the resolved sizes (`CellPlan::grow_*`,
`grown_room`: today's tick depth and title zone times the ratio above the
built-in size, never shrunk by a hand-set size), so the frame keeps its size and the figure
grows around it; at the built-in sizes every band is today's constant, to the
pixel. Only a **graph scale** under 100 % shrinks the default bands
(`BandShrink`: tick depth, title zone and area times the scale, the growth rule
then measured against the scaled built-in size), so small text keeps its axis
title close to the ticks; at 100 % and above nothing moves.

## `stokesforge-render-egui` — the screen

`GraphView` is what the UI really holds: a cache, plus the link between a
session `Snapshot` and a `Graph` node.

### The backend collects, it does not paint

`EguiBackend` holds no `Painter`: it writes into a `&mut Vec<Shape>`
that is lent to it. egui is in immediate mode — it repaints at every mouse
movement. A backend that drew into a `Painter` would replay the whole
Plotters pipeline at **every frame**, even a still one. With a collector, the
result is cached and a frame without change costs one
`painter.extend(...)`.

### Automatic framing (#529)

An axis without an explicit range takes the extent of the data plus margins, in percent of that extent (`framing::AutoMargins`, `framing::auto_frame`; `pipeline::padded` and `interact::fit_range` both call it, so the graph and the analysis preview agree, #269). The margins are per edge of the frame: defaults left 0, right 0, bottom 1, top 5. The horizontal axis takes left and right, the vertical axes (left and Y2) bottom and top. On an inverted axis (Inverted, or From > To) bottom and top stay the edges of the frame, so `bottom` applies to the high bound. A bound that lands on the zero baseline of positive bars takes no margin (the bars sit on the frame); a constant series or a single point widens by 5 % of its value (1 at zero); a logarithmic axis (any base) snaps to whole units of its transformed space (decades, powers of e or of 2) and ignores the margins; no data gives `0..1`; a margin that would overflow leaves the bound where it is (invariant 10). X error bars and bar edges are part of the horizontal extent, Y error bars of the vertical one. An axis shared by a layer and the layers over it (X without `x_top`, Y without `y_right`) takes the curves of all of them (`pipeline::framed_by`, #769): drawn, frozen, and on a reciprocal scale the side of the pole, which the following layers hide from too. An overlaid layer's own axis (its Y2 or its own top X) takes this same rule on its own data and is never aligned on the covered layer's ticks (#529 form 529-5 replaced the #174 alignment). The margins reach the pipeline in `FigureTexts::margins` (`FigureTexts::with_margins`), never in the `PlotSpec`; `GraphView::set_figure_texts` drops the screen cache when they change, and an export must be given the same ones as the screen.

**Edge numbers (#529, A5).** The first and the last number of a horizontal axis are never cut by the figure edge. `pipeline::edge_reserves` reads the **written** range of each cell's bottom axis (the top one for an overlay with its own X), takes the ticks the draw places (same `tick_count` with the stored frame width as length, so there is no circularity; same `TickFormat` and "Label every"), measures the numbers like the draw does and returns, per column, how far the first and the last overhang the frame edge. `ExplicitGrid::build` takes the larger of that and the usual gutter, so the figure grows its outer margin just enough, only when a tick sits at the edge and its label is wider than `MARGIN`; screen, exports and `figure_layout` share it (invariant 5). An axis still on Auto (no data yet, a file opened by the CLI) asks for nothing and keeps the old margin; a legacy graph (no stored frames) and the free placement are not reserved either.

**Generalised (#634): nothing purely automatic.** The same discipline applies to every default taken from a constant. `PlotSpec::base` (`stokesforge_plot::GraphBase`) holds the built-in text sizes (title, layer title, axis title, label), the font family, the legend metrics, the tick marks in pixels, the colour-bar strip thickness and the automatic ink with its background; it is written at creation and, for an old file, at opening (`pipeline::freeze_base`, called wherever `freeze_ranges` is, plus the load normaliser; it depends on no data, so it also runs during a recalculation, and it rewrites the ink when the background changed). Resolution is `hand-set > graph-level (GraphText: family, scale, colours) > base > constant`: `GraphText::base_size(TextRole)` replaces the role constant as the *starting size* of an Auto text (the scale still multiplies it), `PlotSpec::graph_text()` takes the family from the base when the graph has none, `LegendSpec::with_base` fills the legend metrics and `LegendSpec::margin_px` gives the corner margin (`legend_margin`, #663), `MarkStyle` and `custom_ticks` read the tick pixels (a base equal to what Plotters would draw keeps the default path, so pixels do not move), `color_bar::thick` the strip, and `pipeline::ink_on` the ink (stored ink only while the background is the same). The layout bands keep measuring against `TextRole::built_in`. Absent base = the constants, to the pixel. `freeze_auto_ranges` also writes what is derived from data or layout: colour-bar segment ends and the width of bars (never the place of an automatic legend: it is laid out from its corner and the base margin at each draw, #663; it only converts an old dragged data anchor into an offset). Setting a family other than the embedded default (`GraphBase::DEFAULT_FAMILY`, exact match after trim) makes the tick numbers literal Typst text; the embedded default reads as no family in `graph_text()` (`GraphBase::chosen_family`), so writing the base never changes the drawing (#740). A graph `text_font` always wins, "Noto Sans" included. Not in the base: figure margins (stay computed), title and colour-bar anchors, minor tick count.

**Frozen ranges (#529).** The automatic range is computed once, at creation, and written. `stokesforge_render_svg::freeze_auto_ranges(tree, spec, margins, measurer, choice)` draws the spec once with the export's measurement and copies `DrawnPanel::x_range` / `y_range` into the `bottom` / `left` axes still on Auto (`auto_range = false`, From/To in data space, in the axis direction via `AxisSpec::orient`). It draws rather than calling `padded` so that the written range is the single drawn one (the drawing is the one source of `DrawnPanel::x_range` / `y_range`, on the export's measurement); an axis the layer does not own (`overlay.x_top` / `y_right` unticked) is skipped, and an axis with no data (`DrawnPanel::has_data`) stays on Auto until a command gives it some. The application calls it in `AppState::execute` (new graph, Add Layer, Y2 added by an add, analysis graphs), `pyst` in `bridge::freeze_ranges` (default margins); the Auto button of the Axes page calls it on a copy of the draft. `auto_range = true` stays readable and drawn (old files). Reset Zoom (`ViewState::reset`) falls back on the written range, since it is now the spec's explicit framing.

### The cache key has exactly four terms

`(revision, rect, pixels_per_point, view_generation)`

- **`revision`** — the counter of `stokesforge-session`; the renderer becomes
  one more client of the same protocol, there was nothing to invent;
- **`rect`** — the logical rectangle passed to the pipeline; a direct call can
  change its size, whereas the application keeps the figure's own size
  (`figure_layout`, below) and transforms the shapes on output to resize the
  window without re-laying out the axes and texts. A new cell size is a new
  revision, hence a miss; a window resize is a hit;
- **`pixels_per_point`** — the exception that `epaint` itself documents:
  `Shape::Text` depends on it and must be rebuilt when it changes;
- **`view_generation`** — the counter of `ViewState`, which goes up at each
  committed zoom, pan or rubber-band rectangle. Zoom **changes the plotted geometry**,
  so it must invalidate. A counter rather than the bounds: an integer is enough to
  invalidate, the framing value does not have to pass through there.

- the **language of the figure texts** (#369) — the placeholder of a broken
  reference, the « … and N more » line and the name of a row series are not in
  the graph description: the application supplies a `FigureTexts`
  (`stokesforge-app-state/src/figure_texts.rs`) and `GraphView::set_figure_texts`
  folds a change of its language **tag** into `preview_generation` (same
  counter as the previews; never compare closures, never rebuild every frame).
  The plain `pipeline::draw`, `export_*` and `render_to_string` keep the English
  default (script, CLI); `*_with_texts` variants take the struct. Both backends
  must receive the same texts, since the legend text is measured once and
  places the axes (invariants 4 and 5). A broken series is drawn as literal
  text (never Typst markup), in every language (invariant 10).

What is deliberately **not** in it: *feathering* (invariant 6).

### Zoom and pan are not model mutations

A wheel zoom is an **ephemeral view framing**. Sending it through an
undoable command would make it a history entry just like a
rename — and nobody wants to undo a zoom with `Ctrl+Z`.

`ViewState` (`stokesforge_render::view`) therefore lives next to the model, on `GraphView`, and never touches the
`PlotSpec` stored in the `Tree`. The mechanism reuses what already existed:
`AxisSpec::has_explicit_range` makes an explicit framing win over the computed
data; `ViewState::apply` sets `auto_range = false` and the two bounds on
a **clone** of the spec, just before resolving. Only the trigger is
new.

**A range written replaces the zoom of its axis (#583).** The framing wins
over the stored `AxisSpec`, so a From / To typed in the Axes page, its Auto
button, or a range written by a script would stay invisible until Reset Zoom.
`ViewState::clear_scale` removes the framing of that one scale (the other axes
keep theirs; the panel entry goes when none is left, the generation moves only
if something was removed) through `GraphView::clear_axis_framing`. The Axes
page publishes `(graph, layer, field)` for a typed From / To or an Auto click,
even when the model does not change (`BodyOutcome::range_write` of `graph-properties/plot_settings.rs`, handed back by `plot_settings_window`;
an overlaid layer with its own scale writes its own bottom / left), and
`AppState::take_script_range_writes` reports the ranges a script run changed
(compared before and after the run). `StokesForgeApp::drop_zoom_of_written_ranges`
drains both through `with_graph_view`, docked and detached alike. Undo and the
widening of an added curve do not feed them, and nothing goes into the history:
the zoom stays out of it.

**Overlaid layers (#167).** A `PanelSpec` carrying `overlay: Some(OverlaySpec
{ x_top, y_right })` covers the last ordinary layer of its cell (same
`row`/`column`). For each cell, the pipeline reserves the **union** of the tick
areas requested by its layers (`CellPlan`), so that all of them have the same
plot area (linked dimension); the overlaid layer inherits the area of the
covered layer (`BaseFrame`), and has neither title nor background. Its `bottom` axis
is its X axis, displayed **on top** with its own scale if `x_top` (otherwise the X scale
is that of the covered layer, framed on the curves of both), likewise `left` / `y_right` for the Y axis on the right.
Its axes are plotted by Plotters' secondary axes; its series
are on its one Y scale. A second Y scale in a plot area is a **right axis layer**
(`y_right` without `x_top`), never a second scale in a layer (#769): hiding its
axis (`left.visible` false) removes its band and its title, moved by hand or not,
and keeps its scale, curves, reference lines, shapes and texts (#754, #768).
`AxisSpec::grid` of its own axes (`bottom` if `x_top`, `left` if `y_right`) draws
their grid across the plot area, axis or tick labels hidden or not (#772): `draw_grid` takes the
key points of Plotters' mesh and projects them by the secondary frame, like the tick
marks (so up to a pixel off the layer's curves and reference lines, on the main frame). It passes over the curves of the covered
layer, drawn before. Several grids in one plot area are the user's choice.
Its axes obey the tick settings of an ordinary axis
(#763; same mesh passes, `draw_ticks` and `draw_minor_ticks`). Plotters sizes
tick marks as 5 % of the smaller side of the area it draws in, a thin strip
here (0 px): `draw_panel` therefore sets `set_all_tick_mark_size` to
`tick_length` of the real plot area, and starts the home-made marks on the line
of the strip (offset from the frame for a stacked axis). `DrawnPanel::axis_areas.top` holds the top
area; `PlotComponent::Axis` keeps the side **of the spec** (`Bottom`/`Left`) even
when the axis is displayed on top or on the right. Test: `geometry.rs`,
`stokesforge-render-svg/tests/layers.rs`.

**Stacked axes (#168).** Several overlaid layers of the same cell can
display an axis on the same side: each has its **band** (area of the cell divided
by the number of layers displaying an axis there, `CellPlan::top_levels` /
`right_slots`, capped like any area at a third of the cell), placed outward in
**layer order** — the oldest against the plot area. The rank comes from this order (`ranks` in `draw_on`), never from a stored
level: a layer with no displayed axis, or a deleted one, leaves no empty band.
Since Plotters sticks the secondary axis to the plot area, each layer axis is
plotted in an "axis only" area (`area.shrink`) that takes the edges of the
plot area along the axis direction and is placed at its band. Those edges are
read from the plot area as drawn (`frame`), never summed again from the axis
areas: a colour bar band (#499) is not in that sum, and the numbers would no
longer match the curves.
`AxisArea::offset` is the distance from the band to the plot area, which
`hit::axis_component_at` counts.

**Target of an axis (#385, #746).** Outside the frame, an axis is picked over its
tick marks and its numbers, as deep as they were really drawn
(`AxisArea::reach`, measured by the pipeline), plus `AXIS_OUTER_MARGIN_POINTS`
(4). The numbers are their own component, `PlotComponent::TickLabels`: a point
deeper than `AxisArea::labels_from` (the end of the tick marks, between half
the gap and the gap before the numbers; 0 when none is written); nearer the
frame it is `PlotComponent::Axis`, and `PlotComponent::axis` reads both, which
is what every axis gesture does today. The rest of the band reserved for it picks nothing: it is the background of
the figure, except the axis title, picked on its own text (`TextTarget`). Inside
the frame, a strip along the edge picks the axis too,
`AXIS_LINE_TOLERANCE_POINTS` (2) wide. Both tolerances are **screen points**: the
caller passes `1 / display_scale`, the figure pixels of one point, to
`hit::component_at_scaled` (`GraphView::component_at` does; HiDPI and enlarged
figures keep the same target). The strip is clamped to a quarter of the plot
area; none for a band with `offset > 0` or an edge with no axis area (`size == 0`); nearest edge wins in a
corner. All axis gestures go through `component_at`, so they work there too.
On the strip a curve under the pointer beats the axis (#529: double-click
looks for a shape, then a curve, then the axis; a marker on the frame edge is
picked from outside the frame too; right-click looks for a curve only on the
plot area); off the curve the strip picks the axis. Shapes, texts and
annotations keep their priority. Test: `geometry.rs`, `layers.rs`, `hit.rs`.

**No handle outside the Page Layout Mode (#426).** The outer boundary of a cell
(#394), the left and top edges of the figure (#405) and the edges and the plot
area of a Free layer (#398) were once mouse handles of the Pointer tool; they are
gone (`hit::cell_edge_at`, `figure_edge_at`, `free_handle_at`, `GraphView`'s
`FrameDrag` / `FreeDrag` and their cursors, `FIGURE_GRAB_MARGIN`). Resizing and
moving with the mouse exists only in the mode (below). What stays: the sizes are
still changed by the Size fields of Graph Properties (`Action::SetFrameSize`, the
draft), `pyst` and the mode, and `GraphView::layout_is_free` still serves Shift +
click. `FramePreview` is the mode's preview only (`grid`, `frees`, `page`), applied to
the spec clone by `figure_layout` and the cache build so the figure and the window
that follows it see the new layout live; model untouched. Never in the exports.
Test: `render-egui/tests/cell_handles.rs` (`no_layout_drag_outside_the_mode`).

**Shared legend (#172).** The legend of an ordinary layer lists its
curves first, then, layer by layer in the order of `PlotSpec::panels`, those of the
overlaid layers that cover it (`overlays_of` in `draw_on`, prepared
by `draw_panel` with the own scales of each layer). The legend of the
overlaid layer stays hidden when it is created; showing it produces a
second one, limited to its curves. Every row is addressed by its curve's
own layer and rank (#771), which for the added rows is not the legend's layer:
`PlotComponent::LegendEntry` gives both, the panel whose legend is drawn and
the curve. The tick of Show in Legend, the name written and the text the rename
starts from act on the curve's layer; selection, drag, Reset Position, Hide
Legend and the toolbar font act on the legend's. It is painted after every layer of its cell, so
no curve of an overlaid layer crosses it (`PendingLegend`, painted by
`draw_on`; in free placement the cells drawn later still cover it); it then
also covers the free texts, moved titles and colour bar of its own layer
where they overlap. With no layer over it, it is painted in its own layer,
under those. Test: `geometry.rs`, `layers.rs`.

**Mirror axes (#176).** On an ordinary layer, `AxisSpec::mirror` of the top
(`top`) and the right (`right`) plots
an axis that takes the scale, bounds and ticks of the bottom and
left, **without a title**, through Plotters' secondary axes. An overlaid
layer of the cell that occupies this side wins (`CellPlan::mirror_top` /
`mirror_right`). `AxisSpec::tick_labels` false keeps the line and the tick marks without
the numbers (empty formatter); the tick area of a mirror without labels
is only `BARE_LABEL_AREA`, and only when the mirror draws marks outside the
frame (`ticks` or `minor_ticks`, direction not `In`; `CellPlan::top_marks` /
`right_marks`). A mirror with no marks or inward marks reserves no band, so a
closed frame has the plot area of an open one (test
`figure_layout.rs::a_mirror_reserves_its_band_only_for_tick_marks_outside_the_frame`). Plotters draws a
secondary axis line only inside a label area that exists, so the drawn mirror
with no band takes a one-unit area paid back by the margin (`top_hair` /
`right_hair` in `draw_panel`'s builder): the plot area does not move and the
line stays (`mirrors.rs::a_bare_stroke_keeps_the_line_without_tick_marks_or_numbers`). Test: `stokesforge-render-svg/tests/mirrors.rs`.
A mirror writes in the colours and number size of the axis it repeats, the top
from `bottom` and the right from `left` (#782). Plotters styles both secondary
axes at once: when the two differ, `pipeline` writes each side's numbers in its
own pass without ink and draws the two lines itself (`draw_mirror_line`).
**Derived top axis (#657).** The top mirror of an ordinary layer can show a unit
computed point for point from the bottom axis (`AxisSpec::derived`, an
`AxisDerivation` preset: nm to cm⁻¹ and eV, cm⁻¹ to nm and eV, eV to nm; pure
`forward` / `inverse` in `stokesforge-plot`), read through
`PanelSpec::derived_top` (only while the top is a mirror, over a Linear or Log10
bottom, never on an overlaid layer). Its ticks are **not** the bottom's:
`scale::DerivedTicks` treats the derived unit as an axis of its own (Linear for
`k * x`, Reciprocal for `k / x` over a linear bottom, Log over a log bottom),
takes the major and minor ticks, the round values and the collision filter of
that scale, writes the numbers through `TickFormat` (one formatter, so a
notation rule of `TickFormat` reaches them) and gives their **positions in the
bottom's transformed space**, imposed on the secondary X range by
`TickedRange::with_points`. `derived_tick_count` counts them on their own text.
A bottom range that holds 0 under `k / x` ticks both branches by hand
(`crossing_ticks`: negative on the left, nothing at 0 nor in a fiftieth of the
span around it). The top follows zoom and pan (it reads the range drawn), flips
with an inverted bottom, never applies the bottom's *Multiply labels by*, leaves
the minor ticks unlabelled. `edge_reserves` measures the top numbers too, the
title is `top.label` (empty by default), written by the pipeline at the outer
edge of the top band and listed as a `TextTarget::AxisTitle` of the top side
(pickable, draggable). An overlay with its own top hides the derivation
(`cell_sides::switch_off_mirrors_under_overlays` clears it, Undo restores it).
Under a closed frame the derived top keeps its numbers, major and minor ticks:
`PanelSpec::give_top_axis_its_numbers`
is called by `set_frame_closed`, by a theme's Axes part, by the Unit list and by
`pyst.set_graph(x_top_unit=)`; a closed top without a unit stays the plain line.
Over a short range the round candidates (1, 2, 5, 3...) may leave fewer than four
majors (1.55 to 3.10 eV holds only 2 and 3): the ticks then take the nice values
of the unit (`DERIVED_MIN_MAJORS`).
Tests: `scale.rs`, `render-svg/tests/derived_top.rs`, `agreement.rs`.
The Light and Dark themes (#649) are a closed frame whose mirrors have no
tick marks either (`ticks` and `minor_ticks` false): plain lines. A right axis
layer over a closed frame has its own numbers and ticks, those of its own `left`
axis (#649, #769).

**Tick marks and tick direction (#344).** `AxisSpec::ticks` (plotted tick marks) and
`AxisSpec::tick_direction` (`TickDirection`: `Out` default, `In`, `Both`)
apply to the four sides of an ordinary layer and to the axes of an overlaid
layer (#763). The default (`ticks` true, `Out`) stays **entirely with Plotters**
(`custom_ticks` false): existing figures are pixel-identical. Otherwise:
Plotters plots tick marks only with the axis line and places the numbers at twice
their length (`tick_size < 0` even moves the line); the axis therefore goes through
two mesh passes (`mesh_passes`): the numbers alone (line of zero alpha,
original gap), then the line alone (tick marks of zero length, no tick
requested). The pipeline then plots the tick marks itself
(`draw_ticks`, `PathElement`, hence identical in egui and SVG) at the ticks
of `scale::linear_key_points`, projected by the primary frame (bottom, left)
or secondary frame (top, right: rounding there sometimes differs by a pixel). Length =
that of Plotters (`tick_length`, 5 px at most). In a "home-made" mesh, a
neighboring axis left at default has its `Out` tick marks plotted by the pipeline too, at the
same pixel. **Minor ticks (#344).** `AxisSpec::minor_ticks` (**true** for a new axis;
an old file that lacks the field reads back false; independent of `ticks`:
they can be plotted alone) plots tick marks of half the length of the
major ones (`draw_minor_ticks`, rounded up), in the same direction, even
when the major tick marks stay with Plotters (`custom_ticks` false). Their number between two
major ones is `AxisSpec::minor_tick_count` (`None` = automatic; the field is
shown on a linear axis only, #656). `AxisSpec::label_every` writes only one number in n, the
first always (`TickFormat::with_label_every`, formatter per axis: the top has
its own). Positions
by `scale::minor_key_points`, in values then projected like the major
ticks: linear, the major step cut in 5 (in 4 for mantissa 2:
0.2 → 0.05), extended to the bounds; logarithmic, the multiples 2 to 9 of
each decade, or the interleaved decades when the step exceeds a decade;
none under a decade of step; `Ln` and `Log2`: no minor tick under one unit
of step, then the interleaved powers. Over fewer than three powers
(`ticks_as_data`): the round data values left out of the major ticks (2 and 5
major, 3, 4, 6, 7 minor). Never on a major tick.
Plotters' light grid is not
aligned with them. Tests: `scale.rs`, `mirrors.rs`, `agreement.rs`.

**"Advanced" settings for tick marks (#344).** `AxisSpec::tick_length` (major
tick marks), `minor_tick_length` (minor ones), `tick_width` and `tick_mark_color`
(`None` / empty = Auto). Units: figure pixels for lengths, points
for the thickness (rounded to the integer by Plotters). Auto: major tick marks
keep Plotters' length (`tick_length`, 5 px at most), minor ones are
half of **the effective major tick mark** (major at 10 → minor at 5), 1 pt, the
scale color (`tick_color`, distinct from the tick mark color: line
and numbers keep theirs). The style is set **in `draw_marks` only**
(`MarkStyle`, invariant 5); a non-finite length reads as Auto, a negative
length is 0 (no tick mark) and `MAX_TICK_LENGTH` (50 px) bounds it, the thickness
goes through `paint::stroke_width` (1 to 64): the raw value stays in the file,
rendering bounds it (invariant 10). A setting moves the axis to home-made tick marks
(`custom_ticks`), like a direction other than "Outward"; the numbers
then keep their original gap, so a long tick mark (outward) can
touch them. Tests: `mirrors.rs` (length, Auto minor, color, thickness,
out-of-bounds values), `agreement.rs` (screen = export; the color is invisible there,
it is guarded by `mirrors.rs`).

**Axis direction.** `axis_range` always reads "one or the other" (`inverted`
or `range_min > range_max`), without adding them. `AxisSpec::orient` (crate
`stokesforge-plot`) brings an axis to its canonical form without changing the rendering:
`inverted` true as soon as the **used** bounds (non-Auto) are decreasing,
and an inverted axis puts its remembered bounds back in decreasing order; test
`an_oriented_axis_is_drawn_like_the_original_axis` (`geometry.rs`).

Tests: `mirrors.rs` (SVG), `agreement.rs`
(`the_custom_ticks_agree_and_change_the_figure`).

The own linear scales of an overlaid layer are **not** joined to those of the
covered layer: its own axis (Y2, own top X) takes its own automatic range
(`framing::auto_frame` with the margins, see the margins rule above) and its
ticks are its own; data 0..1 over a base 4..6 frame about -0.01..1.05 with the
default margins. #529 form 529-5 replaced the #174 alignment, which left 40 to
60 % of the axis empty in common cases (to share a graduation, stay on Y1).
Linear ticks are written without decimals when they
are all integers, with the same number of decimals otherwise
(`scale::TickFormat`, #175); all axes go through a formatter.

**Tick count follows the axis length (#397).** `scale::tick_count` is the **only**
source of the number of ticks asked of Plotters. `draw_panel` computes it **once
per axis** (x, y, y2) from the plot area's pixel length (a throwaway
`build_cartesian_2d` on the same builder, before any range is known) and hands it to
everything that places or writes a tick: the labels of every mesh (bottom, left,
secondary, mirrors, overlay axes), the home-made tick marks, the minor ticks
(`minor_key_points`), the decimals and the "Label every" origin
(`TickFormat::new` / `with_label_every`), and the analysis preview (`axis_ticks`). A caller that
rebuilt its own count would put the marks and the numbers at different places:
there is no count-less entry point left (`max_label_count` is only the upper bound).
The rule: one tick per `TICK_SPACING_X` (29 px, horizontal) or `TICK_SPACING_Y`
(20 px, vertical), at most `max_label_count` (11, or one per power on a log
axis that writes powers); then, while two neighbouring labels, **measured through the backend**
(`estimate_text_size`: width on a horizontal axis, height on a vertical one) and
kept `MIN_LABEL_GAP` (6 px) apart, would touch, one tick fewer (never below 2).
The spacings are calibrated so that a default one-cell graph (frame
392 x 284 px) keeps its 11 ticks on both axes: raising one changes every
default figure. "Label every" applies on top, and the safety net ignores it
(it measures all the labels). An overlaid layer on a cell keeps the covered axis'
count for the axis it shares. Tests: `scale::tests`, `stokesforge-render-svg/tests/tick_density.rs`,
`the_two_backends_agree_on_the_ticks_of_a_narrow_cell`. The corners where two plotted axes
meet are filled (1 px L-shaped segment per corner, `draw_panel`, test
`the_axes_meet_at_the_corners`).

A layer is identified by its **index in `PlotSpec::panels`**
(`DrawnPanel::index`), **not by its rank in `DrawnPlot::panels`**: the latter
omits the panels too small to be plotted (`MIN_CELL`), which shifts its
ranks. `(row, column)` serves only for the grid: several layers can
overlay in the same cell (#167), so they do not identify them.

The pan is the same for all tools (#318): Ctrl + drag or middle click +
drag, a single scale if the gesture starts from an axis; it is decided at
press (`NavDrag`, `decide_nav`) and takes precedence over the drags of objects,
zoom rectangle and plotting. Feathering is turned off only during a
real gesture (pan, rectangle, moved or plotted object), not for a drag without effect.

Wired gestures: Ctrl+wheel (zoom; the wheel alone does nothing), double-click
(reset), plus crosshair and point designation (`PointHit`, radius
`HIT_RADIUS`). The main drag depends on the view's **tool**
(`GraphTool`, issue #62, a view setting like the framing, never undoable):
`Pointer` (default) moves texts and objects (a plain drag no longer
scrolls the view), `ZoomBox` plots the rubber-band zoom rectangle, `Text` puts down a text on click
(`GraphEvent::PlaceText`, then back to the pointer). The right click is no longer a
zoom gesture: it opens the context menu.

### The anti-aliasing lever

*Feathering* — the one-pixel fringe that `epaint` adds to each stroke — weighs
**78 % of the tessellation cost**: 22.1 ms per frame with it, **4.88 ms without**, on
the same graph of 300,000 points. It is the most profitable lever of the work package,
and it was not in the plan before the measurement.

It is turned off when the drag starts and restored on release: aliasing
is not visible on a moving image, and it is exactly during the
movement that the 22.1 ms hurt. So it is not a setting exposed to the
user, it is a **state of the rendering**.

`stokesforge-render-egui::feathering` is the only living exception to invariant 5,
and it is not really one: `TessellationOptions` is a setting of the
egui stack, downstream of the collection of `Shape`s, and an SVG triangulates nothing. There
is nothing to put on the other side.

It is a free function taking the `Context` — and not a method of
`GraphView` — because `TessellationOptions` applies to the **whole window**:
two views that each set it would set two contradictory values.

## `stokesforge-render-svg` — the export

> « L'export est au `PlotSpec` ce que la persistance était au modèle : la seule
> chose qui prouve que la couche neutre est réellement neutre. »

That is why it is written **at the same time** as the screen backend, not after.

This crate knows neither `egui`, nor `eframe`, nor `winit` (`tests/no_ui_dependency.rs`),
and yet measures text exactly like the screen — the measurement comes
from `epaint`, pulled in by `stokesforge-render`. Practical consequence: **rendering is tested
without a graphics server**, hence in continuous integration.

`MeasuredSvgBackend` is a **wrapper** around `plotters-svg::SVGBackend`,
not a rewritten backend: ~800 lines maintained upstream already do everything
needed; they lack only `estimate_text_size`, and that is precisely the one that
matters.

PDF and PNG are **not backends**: they are conversions of the
`String` that `render_to_string` already returns — `usvg` + `krilla-svg` for one (krilla, #586),
`usvg` + `resvg` for the other. The PNG takes a multiplicative scale factor,
not a size in pixels: the document stays vector until
rasterization.

A decision not announced by the plans, taken while writing the PDF: **load
the system fonts at conversion**. Without `fontdb`, `usvg` reports no
error and **silently drops all the text** — measured: 599 `Tj` operators
become zero. An export without a single title or axis label is not a
minor fidelity defect, it is a mute graph. Fallback on the embedded Noto safety net
if no system font fits; the PNG reuses the same
policy as is.

The PDF engine is `krilla-svg` (#586), which replaced the archived `svg2pdf`.
It reads `font-weight` and `font-style` of each `<text>` and embeds a variable
font **at that instance**: a bold word in the default font (variable Noto Sans)
is a real bold face in the PDF, still selectable text (the SVG Text mode writes
the weight Typst draws, from the font instance). The PDF has no `/Producer` and
no date. Locked by `tests/typst.rs`
(`a_bold_title_in_the_default_font_is_bold_in_the_pdf`).

**Export from the application** (issue #34) goes through `export::export_to_file`
(`ExportFormat` read from the extension: `.svg`, `.pdf`, `.png` at a given
enlargement), **always with Typst**: `render_to_string_with_typst`, then
`document_to_pdf` or `document_to_png` on this SVG. The application passes it the
spec framed by the view (`GraphView::framed_spec`): the current zoom is exported,
without touching the model. `export::export_bytes_many` returns several formats of the
same figure while composing it only once (the copy to the clipboard,
#149, asks for three); each conversion fails alone. The size is `render_svg::figure_size(spec, …)` (#394), the one at which the screen lays
out the figure (see "Figure size and cells"). The display white of a transparent background stays on screen.
The inlined Typst fragment redeclares `xmlns:xlink` (its glyphs are
`<use xlink:href>`): without it `usvg` refused the document, hence any PDF or PNG
of a graph with Typst text (`a_typst_graph_exports_to_svg_pdf_and_png`).

**The vector picture of an embedded object (#579, lot L2).** `ExportFormat::Emf`
(`emf.rs`, `document_to_emf`) derives a Windows enhanced metafile from the SVG in
outlines mode, like the PNG: `usvg` tree, then GDI records, pure Rust and tested
on Linux. It is **not** an export file format: `from_path` does not know `.emf`;
it is the picture an embedded object shows in Word and PowerPoint, made by the
application and carried by `stokesforge-ole`. Rules: the header's `rclFrame` is
the figure in 0.01 mm rounded once (`points x 2540 / 72`), never rounded to screen
pixels; coordinates are whole units of `k` x 0.01 mm (35 per point, `k` growing
only past 850 pt so that they stay within 16 bits for `GetWinMetaFileBits`) and the
reference device of the header is exactly that unit; Y points down, nothing is
flipped; transforms are flattened into the points; clips are
`EMR_SELECTCLIPPATH` inside `SaveDC` / `RestoreDC`; brushes and pens are created on
a colour change and deleted when replaced (never inside a saved state, since
`RestoreDC` selects them again). GDI has no alpha: a translucent colour is blended
with white (so two translucent lines drawn over each other no longer darken, the
major and minor grid lines show it), a fully transparent fill draws nothing, a
gradient is its mean colour, a pattern a mid grey, masks and filters are ignored,
an image is blended with white. The one transparent fill that is written is the
hit rectangle of a graph without a background (#646, see Transparency): the path
marked `stokesforge-hit-area` is filled over the whole frame with the stock
`NULL_BRUSH` and `NULL_PEN` (never a white blend, nothing visible), and the
selected brush and pen are forgotten so the next fill selects its own. A figure over 32 MiB of EMF is an error
(`EmfError::TooLarge`). Compared with the PNG under Wine
(`stokesforge-ole/examples/emf_play.rs`, figures of `examples/emf_figures.rs`):
mean difference 0.4 to 3.7 of 255; GDI draws without anti-aliasing.

## Typst (R8)

**Every** graph or panel title, every axis title and every legend entry goes through Typst, with or without `$`; tick labels never (issue #32).
Two text engines side by side did not align. The role is decided by
the pipeline, in the style: `formula::rich_style` sets the reserved family
`stokesforge-typst`, and the two backends branch on `formula::is_rich`, for
measurement as for drawing. No field is added to `stokesforge_plot`: **no
migration of the `.stf` format**. The text is therefore compiled as **Typst
markup**: `$…$` for math mode, `*gras*`, `\$` for a dollar.

So that neighboring labels align, `compile` puts before the text an invisible
**strut** of zero width, bounded from the font's ascent to its descent: ordinary text, subscripts and simple superscripts all have the same box and
the same baseline (19.07 pt high at 14 pt for Noto); a taller formula (fraction,
sum) enlarges the box without being cut. A mixed legend therefore has
rows of the same height.

**Free texts** (issue #35): plotted last, on top of the legend,
centered (`HPos`/`VPos::Center`) on their data point projected like a
series (`scale::forward`, same plot area); a point ≤ 0 on a log axis
is not plotted, but a point outside the framing is
(#163, lifting of the 2026-10-01 decision): the text can be put in the
margins, title band or tick area, on screen as in the export. A free angle does not
go through Plotters (`FontTransform`: quarter turns only): it travels
in the style (`formula::rotated_family`, family `stokesforge-typst@<degrés>`) and
`formula::source` wraps the text in `#stokesforge-rotate` (Typst
`rotate(reflow: true)`, the strut inside the rotation), whose page matches the
rotated box — the centered anchor stays the center of the text. `DrawnPanel::annotations`
reports center, size of the upright text and rotation: `hit` designates the **rotated**
rectangle (`PlotComponent::Annotation`, priority). On the screen side,
`GraphView` holds the preview of an edit or a drag
(`set_annotation_preview`, applied to the clone like the zoom, counter added to
`view_generation`), the selection and the `GraphEvent` signals (double-click,
text released); the validated preview stays displayed until the model changes
(`hold_preview`). The editor's input field (`annotation_field`, issue
#37) is put on the center and size of this rendered text, never rotated: a free
`DragValue` angle (fractional, tiny, negative) remains a valid Typst
duration (`formula::source`, issue #36 — the assumption of a `1e-7deg` format
was wrong: Rust's decimal format has no exponent). Without Typst (witness, fallback), the text is plain and not rotated.

**Graphic objects** (issue #76): rectangle, ellipse, line, arrow
(`stokesforge_render::shapes`), plotted by the shared pipeline between the legend and
the free texts (step "6 bis"), hence identical on screen and in the export.
The two points are projected **without** a framing membership test
(`Ranges::forward`) then clipped in pixels: stroke by `clip_polyline`
(closed outline), fill by Sutherland-Hodgman (`clip_polygon`), arrowhead
omitted if it is outside the frame. The ellipse is a convex polygon whose number of sides follows the radius in pixels (`ellipse_segments`: chord less than 0.1 px from the arc, #91).
The outline (rectangle, ellipse, line, arrow shaft) is plotted **at sub-pixel precision**: Plotters accepts only integer coordinates, which aliased the circle whatever the number of sides. Convention read by both backends (`stokesforge_render::subpixel`): fixed points ×16 and a flag in the thickness; the screen decodes in `draw_path`, the export rewrites the marked `<polyline>`s (`stokesforge-render-svg::subpixel::resolve`, called by each export entry point). `SubpixelPath` goes through a `CoordMapper` without `Rect::truncate`, which would crush the fixed points. A backend that ignores the convention plots these paths sixteen times too big.
Free placement gestures (#398): the dashed magnet guides of a layer being moved
or resized are painted by `GraphView::paint_overlay` from `free_drag.guides`, over
the figure, never in the cached `Vec<Shape>` (not exported, like the zoom
rectangle); the moved frame itself goes through `FramePreview.free` and
`preview_generation`, nothing in the cache key (invariant 6).
`DrawnPanel::shapes` (`DrawnShape`, unclipped pixels) serves `hit`:
`PlotComponent::Shape`, designated **on its stroke** (or inside it if filled)
in the plot area, under the free texts. On the screen side, `GraphView`
(`shape_tools.rs`) holds the preview (`set_shape_preview`, same mechanism as
texts), the selection, the eight handles of a rectangle or an ellipse (two
ends for a line), the plotting tools (`GraphTool::Rectangle`…) and
the single signal `GraphEvent::ShapeChanged` on release. A click inserts a
shape of default size in figure pixels; Shift constrains the
resizing to the ratio of the projected dimensions at the start of the gesture,
including on logarithmic axes (#153, `shape_tools::resized_points`).
The preview is converted to data coordinates before validation:
the export finds the same geometry through the shared pipeline. A move on
linear axes is done **in data** (the plotted points are rounded to the
pixel).

**Movable titles and legend** (issue #53): graph title, panel title,
axis titles and legend frame carry an optional `TextAnchor`
(`stokesforge-plot::text_anchor`, center in panel **data**, not bounded to the
framing: a title lives outside the plot area). Without an anchor, Plotters puts the
text down (title band, tick area, legend corner); with an
anchor, the pipeline plots it itself, centered on the projected point
(`Projection::pixel`, without requiring it to be inside the framing), on top of the
series — **both backends, hence the SVG/PDF/PNG export**. **The layout does not
change**: a moved title keeps its band, empty (`reserve_title_band`,
same height as `DrawingArea::titled`, locked by an equality test of the
plot areas), and a moved axis title keeps its tick area —
otherwise the plot area would change on release and the title, anchored to the data,
would jump. A non-finite anchor is ignored (`TextAnchor::is_finite`); if the
projection fails (≤ 0 on a log axis), the text falls back to the center of the plot
area. `DrawnPanel::texts`, `DrawnPlot::title` and `DrawnPanel::legend_rows`
report center, size and rotation of each text — **approximate** for a
text at its default place (Plotters puts it down), exact for an anchored text —
and `hit::component_at` returns `PlotComponent::Text(TextTarget)` /
`LegendEntry`, before the plot area that they cover. On the screen side,
`GraphView::handle_text_drag` moves the center of the text with the pointer
(preview `set_text_preview`, same pattern as free texts) and the
double-click emits `GraphEvent::EditText` / `EditLegendEntry`. On a graphic object, a curve or an axis (#113), it
emits `OpenShapeProperties` / `OpenSeriesProperties` / `OpenAxisProperties` — the application
(`app::graph_window::annotation_interactions`) translates axes and curves into
`Action::OpenObjectProperties`, like the
double-click of a row of the Object Manager; elsewhere, it resets the zoom.
For an axis, the application reads `DrawnPanel::index` in the designated `DrawnPanel`
and opens the properties of the matching layer, even if other panels
were omitted from the rendering. The context menu keeps this address at the click.

**Automatically taken text** (issue #33): a series name left empty
takes the long name or the column name, often imported from an instrument
(`Abs_280 #1`). Read as markup, `_` would open italics and `#` code.
The legend therefore gives it `formula::literal_style` (family
`stokesforge-typst-literal`), like the « … and N more » line: the Typst branch
of the backends passes it through `formula::source`, which wraps it in a Typst string
`#"…"` (`formula::escape`) — composed by Typst, displayed as is, without
typographic quotes or `...` turned into an ellipsis. The path
without Typst (test witness, fallback) displays the original text, never
its escaped form. A **typed** name stays intended markup.

The split follows the same rule as the rest:

| Where | What |
|---|---|
| `stokesforge-render/formula.rs` | the minimal Typst `World`, the compilation, the cache that amortizes it between two frames |
| `stokesforge-render-egui/typst_screen.rs` | `typst-render` → RGBA → texture → `Shape::Mesh` |
| `stokesforge-render-svg/typst_export.rs` | witnesses, `splice`, `SvgTextMode`; `typst-svg` fragments (Outlines mode) |
| `stokesforge-render-svg/typst_text.rs` | `<text>` emitter of a Typst `Frame` (Text mode, #162) |

On the export side, the mechanism deserves to be known before touching it: `SVGBackend`
writes directly into its target `String` and its field is private, so
it is impossible to inject XML at drawing time. The workaround is a
**witness rectangle** — a unique color per witness (red fixed to an
improbable value, green and blue encoding a counter), put in place of the text,
then substituted by `splice` once the whole document is written, after
rechecking the position and the size.

**Text or outlines** (#162, decision of 2026-10-07; it closes open point
no. 6 of `architecture-choisie.md`). `typst-svg` always writes its glyphs as
outlines; to keep a figure editable (Inkscape, Illustrator), the
`SvgTextMode::Text` mode — **the default** — replaces its fragment with that of
`typst_text::frame_to_svg`, a home-made emitter that walks the compiled `Frame`:
one `<text>` per run, one character per glyph with the position (`x`/`y`) that
Typst computed, `font-family` naming the family followed by a generic
family (`'Noto Sans', sans-serif`), never an `@font-face` nor a subset —
the reader must have the font, otherwise their software substitutes. The
`font-weight` and `font-style` come from the font **instance Typst draws** (#586):
the `wght`, `ital` and `slnt` coordinates of a variable font (embedded Noto Sans
bold: 700 although the file says 400), else the file's own variant (static
families, Noto Italic file); nothing is written for 400 and normal. A glyph that the
`cmap` table does not link exactly to its character (stretched delimiter, math
variant, ligature) goes back **to outline, that glyph alone**; shapes
(fraction bar, root) stay `<path>`s. The witnesses and `splice` are
unchanged: only the content of the fragment changes, so the geometry as little
as possible (checked by overlaying the two renderings). The **ticks** carry
the same family as the Typst texts (`MeasuredSvgBackend::with_font`; the
measurement stays that of `epaint` on the same font). `SvgTextMode::Outlines` keeps
the `typst-svg` behavior and also passes the ticks through Typst (escaped
literal text): no `<text>` in the document.

The option lives in `ExportFormat::Svg { text }` and applies **only to SVG**:
the PDF is derived from an SVG in Text mode (selectable text; `usvg` must therefore
find the embedded fonts, which `pdf::ensure_embedded_fallback` loads all
into the `fontdb`), the PNG from an SVG in outlines, independent of the installed
fonts. `export_bytes_many` composes one SVG per requested mode. On the
application side: "Graph › Export › SVG Text" (`Action::SetSvgTextMode`),
preference kept in `preferences.json` (`svg_text`), never in the `.stf` (also set in
Preferences › Export);
the copy to the clipboard (#149) always takes Text. The PDF is
reproducible: two exports of the same SVG give the same bytes (locked by
`the_grouped_export_returns_the_same_bytes_as_the_isolated_export`).

Typst is no longer a Cargo feature (issue #29): `typst`, `typst-layout`,
`typst-render` and `typst-svg` (all `=0.15.1`) are firm dependencies of the
three crates, always compiled, and `cargo test --workspace` exercises these
paths. What remains optional is the **backend's execution path**:
`collect_shapes` (screen) and `render_to_string` (SVG export, hence PDF and PNG which
rely on it) plot everything as `Shape::Text` / plain text;
`collect_shapes_with_typst`, `render_to_string_with_typst` and `with_typst()`
pass formulas through Typst. The plain-text path serves as the **witness** of the
tests. The application exports through `export::export_to_file`, hence with Typst
(issue #34); `render_to_string`, `render_to_pdf` and `render_to_png` remain the
raw path of the tests and of the `figure` example.

A rich text that does not compile never makes the rendering fail: the plain
text, `$…$` included, is displayed as is by `epaint`, measurement included
(invariant 10). It is the only case where a title or a legend entry is
not composed by Typst.

### Screen side: `GraphView` always goes through Typst

`GraphView` (hence `stokesforge-app`) always calls `collect_shapes_with_typst`. It
resolves the Typst fonts **once**, at its creation (`TypstScreen::with_fonts`);
if this resolution fails, everything stays plain text. It holds a
`FormulaCache<FormulaTexture>` between two rebuilds of the figure, bounded by
`FORMULA_CACHE_LIMIT` (256): beyond it, once the figure is rebuilt, the cache
drops the entries nobody holds (`evict_unshared`), never an entry a displayed
mesh needs: the cache only memoizes, the owner of the shapes holds the textures
(`ShapeCache::textures`, filled through `TypstScreen::holding`; `ScaledShapes`
holds its own, originals included; #508). Textures are therefore recompiled only if the text
of a formula, its size, its color (issue #30) or the `pixels_per_point`
changes, not at every rebuild.

`TypstScreen::measure` goes through this same cache, on **the same entry** as
drawing: measuring then drawing a formula compiles it only once (before,
each measurement recompiled).

Two R8 defects, which stayed invisible as long as the application did not display
Typst, were seen at the first capture and fixed:

- **the mesh sheared the texture**: `typst_screen::mesh` replaces the
  vertices of `Mesh::add_rect_with_uv` and must follow **its** order
  (top-left, top-right, bottom-left, bottom-right), otherwise each
  formula is displayed as noise in a box that is nonetheless right — the
  bounding box does not see it, the test
  `every_mesh_vertex_carries_the_texture_of_its_corner` does;
- **the page cut off subscripts and descenders**: Typst bounds a line from
  the cap height to the baseline; `compile` sets
  `top-edge`/`bottom-edge: "bounds"` so that the page goes to the bottom of
  the ink (`a_subscript_or_descender_is_not_cut_off_by_the_page`). The height
  of a label therefore varies with its content; the alignment of baselines
  between neighboring labels belongs to issue #32.

A formula enlarged with the window (`paint_scaled`) stays sharp (issue #31):
see "Enlarging a graph without blurring the text" below.

## The preview tree (#617)

While an extension's slider is dragged, the graph shows values the model does not
hold. `stokesforge-core::preview` holds a `PreviewSet` (column to entries
`{epoch, base_version, values: Arc<Vec<f64>>, stamp}`), owned by the shell, never
by the `Project`: not saved, not undoable, in no snapshot.
`Tree::previewed(&PreviewSet, epoch) -> Option<Tree>` clones the tree (the map of
`Arc<Node>`, 16-byte pairs) and replaces the previewed columns with ones that
share the preview buffers (no value copied, same version, same metadata); `None`
when no entry applies. An entry applies only to the `(epoch, base version)` it was
computed from, so a project `Load` or a write to the column drops it by itself;
when two entries apply to a column the highest stamp (latest gesture) wins.

**For drawing only.** The preview tree feeds the graph painting and its layout,
nothing else: never an export (SVG, PDF, PNG), never the computation of an axis
frozen by a command, never a save, never the grid. The shell keeps the preview
out of `AppState::snapshot`.

`GraphView::set_data_preview(generation, Option<Arc<Tree>>)` takes it: the tree
replaces `snapshot.tree` in `figure_layout` and `paint_with_layout` (the figure,
its hover and its overlay) and nothing else. The generation of the application's
`DataPreview` goes into `preview_generation`, hence into the figure memo key and
the view generation of the shape cache; an identical generation rebuilds nothing,
and it never reaches the feathering (invariant 6). The windows read the preview
from the context (`extension_panel::published`) in `graph_view_contents` alone
(guard `the_preview_of_an_extension_is_read_by_the_graph_window_alone`); test
`stokesforge-render-egui/tests/data_preview.rs`.

## What to know before modifying

- **The only place in the work package where a bug is silent is text
  measurement.** Before touching it, read `stokesforge-render/src/text.rs` and invariant 4.
- The net is `stokesforge-render-egui/tests/agreement.rs`. If it changes, read its two
  families of **witnesses** first: without them, an equality test between two
  paths passes just as well because both are right as because both
  are wrong in the same way.
- The sample graphs live in `stokesforge-render::sample`, hence in a production
  crate, because the agreement test (in `render-egui`) and the visual
  example (in `render-svg`) must cover **the same** graph and the
  two crates cannot depend on each other. To look at it:
  `cargo run -p stokesforge-render-svg --example figure`.
- The tests: `render/tests/{measurement,geometry,no_ui_dependency}.rs`,
  `render-egui/tests/{agreement,shapes,cache_session,feathering,interaction,typst}.rs`,
  `render-svg/tests/{export,no_ui_dependency,pdf,typst}.rs`. On the Typst side:
  `cache_session.rs` (`graph_view_passe_un_titre_formule_par_typst`,
  `rebuilding_the_figure_does_not_recompile_an_unchanged_title`) locks that
  `GraphView` goes through Typst and does not recompile an unchanged title;
  `typst_screen.rs` (`measuring_then_drawing_shares_a_single_entry`,
  `every_mesh_vertex_carries_the_texture_of_its_corner`) locks the
  sharing of the cache entry between measurement and drawing and the vertex order;
  `formula.rs` (`a_subscript_or_descender_is_not_cut_off_by_the_page`) the
  page height; `render-egui/tests/typst.rs`
  (`the_texture_of_a_formula_takes_the_text_color`) and
  `render-svg/tests/colors.rs` (`a_typst_title_takes_the_automatic_ink`,
  `a_typst_title_follows_title_color`) the color, texture pixels and
  SVG fragment included; `render-egui/tests/typst.rs`
  (`a_title_without_dollar_is_measured_and_drawn_by_typst`,
  `screen_and_export_place_the_typst_texts_at_the_same_place`,
  `a_mixed_legend_has_lines_of_the_same_height`) and
  `formula.rs` (`simple_labels_all_have_the_same_height`) the routing
  by role and the strut (#32).

### Figure size, frames and bands (#394)

What a graph stores is the **plot area**, the *frame*: `PlotSpec::frame_widths`
(one per grid column) and `frame_heights` (one per grid row), in points (1 pt =
1 SVG unit = 1 PDF point = 1 PNG pixel at ×1). The margins, the axis bands and
the title bands are added **around** the frame, so adding or removing an axis or
the graph title grows or shrinks the *image*, never the frame.

- `PlotSpec::sanitized_frame_widths()` / `sanitized_frame_heights()` read them
  **sanitized**: a missing, non-finite or non-positive entry reads
  `FALLBACK_FRAME` (392 × 284 pt), each entry is clamped to
  `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]` (36 to 2000 pt), a sum beyond
  `MAX_FIGURE_EXTENT` (20000 pt) is scaled down. `MIN_CELL` (48 × 36) stays as
  the omission threshold of *legacy* and fallback grids only: a stored frame
  plus its margins is never below it.
- **Empty vectors are legacy, for good** (invariant 12): 480 × 360 pt shared
  equally between the cells, axis bands and title band **inside**, the label
  areas capped at a third of the cell. That path is `main`'s algorithm, byte for
  byte (the goldens guard it). A grid beyond `MAX_CELLS` also reads it.
- **`pipeline::figure_layout(spec, probe)` is the one place** where frames,
  bands and page meet; `ExplicitGrid::build` does the arithmetic and
  `draw_on_with_texts` reads the same structure to cut the cells. Per cell, the
  bands are `MARGIN` plus what its plan asks (`CellPlan::gutters`: left
  `Y_LABEL_AREA`, right `right_wanted`, top `top_wanted` plus the measured panel
  title, bottom `X_LABEL_AREA`; **no cap**). The plan reads only the `PanelSpec`s
  (`cell_plans`), so no data tree is needed. **Frames are aligned**: column `j`
  takes the largest left and right bands of its cells, row `i` the largest top
  (title included) and bottom bands; outer width = `left + frame + right`. A cell
  that asks for less keeps the difference empty (`Padding`, applied after its
  panel title), an empty cell takes its column's and row's bands. Order: widths,
  figure width, graph and panel title bands measured at that width (the title
  box is a fraction of it), heights, figure height = title band + Σ(top + frame +
  bottom). Plotters receives the outer cell, so the plot area it carves equals
  the frame (±1 px of prefix-sum rounding). It returns `FigureLayout { size,
  title_band, column_breaks, row_breaks, column_gutters, row_gutters,
  frame_widths, frame_heights }`; breakpoints are **rounded prefix sums** of the
  outer sizes (never each rounded alone, or screen ≠ export). `FigureLayout::
  cell_rect` is the outer cell, `frame_rect` the frame, `size_with_frames` the
  size a draft would give. `probe` is any drawing area of the backend that will
  draw the figure: only its text measurement matters, Typst titles included
  (invariant 4). Overlay layers: union of the plans, as before. A Y axis in
  Scientific notation adds its measured room to the left band or the right unit
  (`scientific_width`, #696; see Tick notation): the frame keeps its size, the
  image grows.
- **Fixed figure size, Left and Top (#405).** `PlotSpec::fixed_figure`,
  `figure_left`, `figure_top` (`Placement` in `pipeline.rs`) only act on the
  explicit path, so the legacy algorithm and `drawn_legacy_frames` ignore them
  (goldens untouched). In `ExplicitGrid::build` the gutters are floored: in
  Fixed mode every column has left and right `>= MARGIN + Y_LABEL_AREA` (76) and
  every row top and bottom `>= MARGIN + X_LABEL_AREA` (64), the panel title band
  coming **on top** of the top floor and the graph title band above the rows
  (F2: no reserve for a title). Left (Top), when set, **replaces** the reserve of
  column 0 (row 0) in Fixed mode and is a plain floor in Grows mode; Top counts
  from the image top, title band included (`slot.0 >= Top - title_band`). A value
  below what the axes need is raised (`FigureLayout::min_left`, `min_top`).
  When the floors are not enough (a second right axis, a title, a small Left) the
  image grows anyway and `FigureLayout::fixed_overflow` is true; the frame keeps
  its size, and its distance to the right and bottom edge. Growing at the left
  or the top moves it inside the image, which is why the window follows the
  figure on that side while those edges are dragged. The title band is measured
  once (`ExplicitGrid::title_band`) and used by the layout and the drawing path.
- Everyone reads it: `draw`, `GraphView::figure_layout` (screen, memoized by
  graph, revision, pixels per point and preview generation; published per graph
  by `graph_view_contents` for the menus, the size fields and the window), the
  exports through `render_svg::figure_layout` / `figure_size`, the figure copy,
  the `pyst` export, the PNG resolution labels and the "contain" ratio.
- `DrawnPanel::cell_origin` / `cell_size` publish the **outer** cell in backend
  pixels (an overlay shares its base layer's cell): the future drag handles sit
  on its boundary, after the tick numbers and the axis title. They are screen
  markers and never enter the pipeline. `pixel_origin` / `pixel_size` stay the
  frame.
- **A legacy graph is fixed before it is replaced (G7).**
  `pipeline::legacy_frames` computes the frames a legacy graph is drawn with (the
  largest per column and row when the cells of one column differ), carving each
  cell as `draw_panel` does, the band of its colour bars included less what tucks
  into an untitled axis area (#743: a one-layer graph with a bar keeps its figure) and
  `render_svg::fix_legacy_frames(reference, target)` writes them into the new
  spec, the reference being the spec as it is *now*. The application
  (`AppState::execute`: `SetPlotSpec`, `EditPlotSpec`, `AddGraph`; Add Layer and
  Delete before they edit the grid) and `pyst` (`bridge::set_graph_spec`,
  `plot`) call it, so the edit moves the bands and never shrinks a plot area;
  where the cells of a row (column) have different bands, the largest plot area
  is kept, the others grow to it and the figure grows by the difference (the
  demo's Axes graph, 480 × 360 to 480 × 412 pt; PlotTypes, to 513 × 364 pt),
  kept on purpose (#742: no plot area shrinks); nothing is written at load, nothing is added to the history. A new graph is created
  legacy and fixed at once: its figure is exactly 480 × 360 pt, explicit
  (frame 392 × 284 pt without a title); the default theme then gives it its
  own size (`docs/application/graph.md`). An automatic legend
  is laid out from its corner at each draw (#663), so a theme that changes the
  frame size or the texts needs no release; a dragged legend (offset) stays.

### Free placement of the cells (#398)

`PlotSpec::layer_placement` is `Grid` (default, everything above) or `Free`.
In `Free` each cell holds its own frame (`PanelSpec::free_frame`: `left`, `top`,
`width`, `height` in points, the plot area), stored on the base layer of the
cell; overlay layers use their base's. `(row, column)` stays the identity of a
cell (overlay lookup, `pyst` `panel=`, what an older version draws as a grid).

- **`FreeLayout::build` is the one copy**, read by `figure_layout` and by
  `draw_on_with_texts` like `ExplicitGrid`. It is checked **before**
  `explicit_frames`, and a free graph is never legacy (`legacy_frames` returns
  `None`). Each cell is its frame plus its **own** gutters (`CellPlan::gutters`,
  panel title band included on top): no alignment between cells, padding 0. The
  image is the bounding box of the outer rectangles, the graph title band on
  top. Horizontal pass first (the width sets the panel title bands), then the
  bands, as `ExplicitGrid`.
- **Cells are keyed by the index of their base layer** (`PlotSpec::cell_bases`),
  never by `row * columns + column`: beyond `MAX_CELLS` that product means
  nothing (`grid_of` falls back to declaration order). Every outer edge is rounded
  once, in `FreeLayout::place`; a backend whose size differs scales the cells like
  `fit_breaks` (identity at the figure's own size).
- `FigureLayout` in free placement: `placement`, `free_cells` (base index, outer
  and frame rectangles in px, title band included in `y`) and `free_origin` (the
  stored coordinates of the image's top-left corner, below the title band).
  `cell_rect` / `frame_rect` answer by `(row, column)`; `is_explicit` is true;
  `column_breaks`, `row_breaks`, the gutters and `frame_widths/heights` are empty.
- **Stacking and background (#398, batch 2a).** `FreeFrame::stack` orders the
  cells: `draw_on_with_texts` draws them by `(stack, base index)` (ties =
  creation order), each cell's layers together, base first; `FigureLayout::
  free_cells` is listed in that order (back to front, the last is in front).
  Before the first layer of a cell, its **outer rectangle** is filled with its
  background: an explicit `PanelSpec::layer_background` always, **Auto** (empty
  or unreadable) only when that rectangle overlaps one already drawn (white if
  the graph's background has no opacity, else the graph's color), so a figure
  without overlap is byte-identical to before and a transparent export stays
  transparent. The layer's background, composited over the graph's, is the
  background of the automatic ink (`draw_panel`). `DrawnPlot::panels` stays in
  spec order whatever the drawing order; each `DrawnPanel` carries its
  `cell_rank` (0 = drawn first; always 0 on the grid) and `cell_origin` /
  `cell_size`, its outer rectangle. **Occlusion:** an object of a cell lying
  under the outer rectangle of a cell with a higher rank is not pickable
  (`hit::front_to_back`, `GraphView::panel_at`). The one exception is the legend
  of the whole figure (`DrawnPanel::figure_legend`, #775), painted after every
  cell and picked wherever it lies. The graph title anchor is
  projected through layer index 0, not the first layer drawn (smallest index
  drawn if layer 0 is omitted).
- **#405 in free placement.** `figure_left` / `figure_top` are ignored (kept
  stored, they come back on the grid). Fixed raises each of a cell's four gutters
  to the reserve of one axis (a title is never reserved); `fixed_overflow` works
  as on the grid.
- **Conversions.** `pipeline::free_frames_from_grid` (grid to free: positions
  from `frame_rect`, sizes from the stored frames, so nothing moves) and
  `pipeline::place_beside` (L8: same frame, same top for Right, same left for
  Below, outer rectangles never overlapping, jumping past an obstacle at most
  `panels + 1` times), with `render_svg` wrappers next to `fix_legacy_frames`.
  The way back (`compose::set_grid_placement`) is pure and lives in core: rows by
  transitive overlap of the vertical extents, left to right inside a row, then
  the largest frame per column and row.

### Setting the total size (#407)

`pipeline::fit_figure_size(spec, probe, axis, target_pt)` (wrapper
`stokesforge_render_svg::fit_figure_size`) gives the frames that make the image
`target_pt` wide or high, with every frame **keeping its proportion**: the axis
bands, margins, titles, Fixed reserve and Left / Top stay as
`figure_layout` gives them.

- **Grid.** One `figure_layout`, then arithmetic: width `s = (T - sum of column
  gutters) / sum of frame widths`; height the same with the row gutters plus the
  title band. The horizontal bands are constants (no iteration; tick density,
  #397, changes none). The graph and panel title bands are measured at the
  figure width, so **fit the width, then call again for the height**
  (`app-state::set_total_in_draft` and `pyst` do).
- **Free.** Positions and sizes scale about the top-left corner of the frames'
  bounding box (so the top-left layer keeps its numbers), the bands staying. The
  size of the bounding box is piecewise linear and not necessarily monotone in
  the scale: it is sampled, the first bracket of the target is bisected, else
  the nearest sample is kept.
- **Range.** The smallest size is reached when the smallest frame hits
  `MIN_FRAME_SIZE`, the largest when the largest hits `MAX_FRAME_SIZE`, the sum
  of the frames hits `MAX_FIGURE_EXTENT` or a free position reaches
  `MAX_FIGURE_EXTENT / 2`. A target outside comes back at the nearest end with
  `FittedFigure::raised`; the caller shows it (Graph Properties) or refuses with
  the range (`pyst`, never clamped). A non-finite target, or a legacy graph (its
  frames are fixed first), gives `None`. The image is whole points: the size
  lands within half a point. Tests: `render/tests/figure_layout.rs` ("Total
  image size"), `render-svg/tests/figure_size.rs`, robustness `b13`.

### The Page Layout Mode in the app (#426)

The mode itself is in `render-egui::layout_mode` (boxes, handles, drags; geometry in
`render::free_gesture` and `render::grid_gesture`); the app owns what surrounds it
(`app/page_layout.rs`). Three rules to keep when touching the shell:

- **A view, not the model.** Entering or leaving sends nothing. The only strip
  control that touches the model is the Grid mode choice (`SetLayerPlacement`), and a
  pending nudge burst is committed first (`flush_layout_edit`, which turns the
  `LayoutEdited` event into its action *before* the toggle's), because a placement
  change drops the burst.
- **The figure's rectangle is stable.** The strip's height is reserved from the
  previous frame, in whole points, so the cache key (`rect`) does not move while the
  user types or the rows wrap. Rulers and `LAYOUT_GRAB_MARGIN` shrink the contain
  rectangle, they never change the figure's own layout (invariant 5).
- **The padlock is the application's** (`AppState::size_lock`, `Action::SetSizeLock`,
  published to the graph windows each frame):
  Graph Properties and the strip share it (the Figure size fields read it; Fit Layout to Page does not, it always scales one factor per axis). A committed scale of the figure adopts the next
  image (`SizeLock::adopt_next`), so a rounding never drifts the ratio.
- **A window is maximised while the mode lasts, and the keys are read first.**
  `app/layout_window.rs` maximises a floating window on entering and a detached one
  through its OS window (`follow_mode_maximize`; safe on Wayland since the vendored winit
  reports a covered root as occluded (the root only, it opts in), #457, `vendor/winit/STOKESFORGE.md`), reconciles
  each frame (a floating graph whose window is no longer the maximised one leaves the mode;
  the Restore button of a detached header leaves it too) and reports the pre-mode state to the
  saved window views. The keys (Esc, `G`, arrows) are read by `begin_layout_frame` at the
  start of the root frame and at the top of a detached viewport, never in
  `graph_view_contents`: a workbook painted behind the graph would take Esc first, and a
  modal's Esc would reach the mode. Witnesses: `layout_window.rs` tests.

### Enlarging a graph without blurring the text

`GraphView::paint_scaled` lays the figure out at its own size (`GraphView::figure_layout`, #394) then scales it to
the window. epaint's `Shape::transform` stretches the mesh of a text already
rasterized at the logical size: enlarged, it becomes blurry (issue
#18). `stokesforge_render_egui::scaled` therefore re-lays out each `Shape::Text` at the
displayed size (font × scale) and keeps the result by
`(clé du cache, rectangle affiché)`. Positions stay those of the logical
layout: the text measurement (invariant 4) is not redone.

A Typst formula is a textured `Shape::Mesh`: its mesh is transformed
like any shape (same place, same box), but designates **another texture**,
the same formula rasterized at `pixels_per_point × échelle` by
`FormulaTexture::rerender` from the already compiled document (issue #31) — no
recompilation, no new measurement. These enlarged textures live in
`ScaledShapes`, outside the view's `FormulaCache` (they do not count in
`FORMULA_CACHE_LIMIT`), and are reused as long as the scale does not change.
`ScaledShapes` holds an `Arc` of every texture its meshes point to, the
originals of scale 1 included, and its key carries `build` (the miss counter of
the shape cache): a rebuild of the figure under the same display key never
serves stale scaled shapes (#508). An
image never exceeds `max_texture_side`: beyond it, the resolution is
capped. Rasterizing directly at the displayed scale during collection was
ruled out: the displayed rectangle would have entered the main cache key, hence
the whole pipeline replayed at each step of a resize. Tests:
`scaled.rs` (`an_enlarged_formula_is_rasterized_at_the_displayed_size`,
`moving_without_enlarging_rasterizes_nothing`) and `cache_session.rs`
(`an_enlarged_graph_paints_its_formulas_at_the_displayed_size`).

The mesh of a formula is also **snapped to the physical pixel grid**
(`scaled::snap_to_pixels`, issue #86): top-left corner on a whole
pixel, box at the exact size of the texture. Placed or stretched at a fraction of a
pixel, the image was blended with its neighbors by linear filtering — blur
mostly visible on a small text (reduced figure), barely on a large one. The
shift stays under one pixel; the layout is not touched
(`a_reduced_formula_is_snapped_to_the_pixels`). Outside the `scaled` path
(`paint` with logical rectangle = displayed rectangle) the snapping is not
applied.

### Small drawings of whole figures (#543)

`stokesforge_render_egui::drawings::ScaledDrawings<K>` keeps, per key, a figure
drawn **once at its natural size** (`pipeline::figure_layout` for the size, the
ordinary pipeline for the shapes) and paints it scaled whole into a rectangle
(`paint`, centred, at most `max_scale`; `draw_scaled` is draw then paint). It is
what the theme tiles and their hover zoom use (`docs/application/graph.md`,
« Theme specimens »). Pitfalls:

- **One measurer, the application's fonts.** The set owns the `TextMeasurer`,
  the `FormulaCache` and the resolved Typst fonts, built from the same
  definitions as a `GraphView`; the application holds one set and every key
  shares it. No private static measurer, and never the Typst-less path: titles
  would be measured and drawn differently from the graph.
- **Textures are held, not memoized.** Each entry's `ShapeCache` holds the
  formula textures of its shapes (`TypstScreen::holding`) and its `ScaledShapes`
  those of its scaled meshes; the memo is only trimmed with `evict_unshared`
  after the new entry exists (invariant of #508 above), so a title never
  vanishes from a tile. Locked by
  `a_title_survives_the_eviction_of_unshared_formulas`.
- **Invalidation.** An entry is valid while its `PlotSpec` (by value) and the
  pixel density are the ones it was drawn with; the tree under a key must not
  change (the specimens' reference tree never does). A new theme style or a new
  density draws again; `retain` lets go of deleted keys.

## Out-of-date series (#198)

The rendering knows nothing about the model: the core sets `ResolvedSeries.stale`
(`resolve_series`, cancelled by `resolve_spec` when `PlotSpec::stale_warning`
is false) and `series::Prepared.stale` carries it down to drawing. A marked
series is plotted like a broken series (reuses the `broken` parameter of
`paint`, grey stroke `STALE_FILL`/`STALE_EDGE`) and gets a warning triangle
made of primitives (`paint::stale_marker`, without text measurement) just above
its last point (`pipeline::stale_marker_at`, brought back into the plot area). Both
backends inherit it; the end-to-end test is in
`stokesforge-app/src/app/stale_export.rs`.

## Visibility and selection (#81–85)

The `SeriesSpec::visible` filter precedes preparation, autoscale and legend.
Hidden free texts, shapes and titles are omitted along with their designation geometry. `title_visible` applies to the title of the graph, the panel and
the axis, with or without an anchor; the content and font stay remembered. A
hidden graph or panel title no longer reserves its band. Axes
keep their tick area when only their title is hidden. This
rule lives in the shared pipeline, so it applies in SVG, PDF and PNG too.

**Error bars on every type** (#360): `series::prepare` builds the whiskers
(`Geometry::Curve` and `Geometry::Bars`, `whiskers`) from the resolved
`x_error` / `y_error` columns alone, whatever the `PlotType`: Line, Scatter,
Line + Symbol, Bar and Error Bars all carry them, and a series without an error
column carries none. A Histogram ignores them (its bars are counts, not
measured points). `pipeline::paint_whiskers` draws them for curves and bars;
the Y extent of the framing includes them. The `ErrorBar` type keeps its
meaning (line and markers); it no longer is the only one that shows whiskers.

`DrawnPanel::series_geometry` keeps the pixels of the series after decimation,
projection and clipping (line runs, whiskers,
markers, bars and free end of each bar). `series_selection` designates
them; `GraphView` paints the selection there without modifying the figure cache or
the model. Ranks stay those of the spec, even when a series is hidden.

**Aimed legend line (#757).** While the menu of a legend line is open,
`GraphView::paint_legend_marks` outlines, in the selection blue and slightly
inside its entry cell, the line of every curve the **Show in Legend** tick acts
on, in every legend that lists it (#771). `graph_context_menu` calls it with
the list given to the tick, read in the menu's own painting, so the mark lasts exactly as long as the menu. Screen
only: nothing in the cache key, the pipeline or the export, and no selection (a
selected curve would take Del from a selected legend).

A selected series is **not highlighted** (#98): its plot stays
intact, and small filled squares mark it, as in OriginLab —
`HANDLE_SIDE` (5 px side) every `HANDLE_SPACING` (50 px), measured **along
the plot** and **in display pixels**, hence independent of the data density,
of LTTB, of the zoom and of the window size
(`series_selection::along_path`, start and end of each run marked).
A cloud without a line gets its squares on a regular subset of its
markers, bars at the middle of their free end, value side
(`thinned`, same spacing); whiskers carry none. Color:
`pipeline::figure_ink`, the automatic ink of the figure background (black on
a light background, white on a dark one). The placement and drawing
(`paint_handles`, generic over `DrawingBackend`) live in
`stokesforge-render`; `GraphView` calls them on top of the cached figure,
with an `EguiBackend` set on the displayed rectangle. The handles are therefore
neither in the cache key (selecting rebuilds nothing) nor in the pipeline
(the SVG/PDF/PNG export does not see them): the selection is a view state,
like the zoom. Tests: `series_selection.rs` (spacing, end, display scale,
cloud and bars), `geometry.rs` (free end of a negative bar, whiskers
outside the runs, ink), `render-egui/tests/interaction.rs`
(`selected_series_carries_handles_without_changing_its_plot`). The
selection of a graphic object keeps its own frame and handles
(`shape_tools.rs`).
Object Manager uses `series_swatch`, which calls the shared legend swatch
(`legend::series_key`), without redrawing the style in the application.

`GraphView::select_annotation` / `select_text` complete the selection of
series and object from the tree, including for hidden contents; only one
kind is selected at a time. Revalidation discards the addresses
absent from the spec. The properties and the format bars reuse this
same view in a detached window.

Colour bar, lot 1 (#499 step C): `stokesforge-render/src/color_bar.rs::value_colors(panel)`
gives the colour each series takes from its value on the layer's bar
(`ResolvedSeries::value`, read by `core::series_value`); `Prepared::value_color`
carries it, `Prepared::line()` / `symbol()` hand the painting a `Cow` copy so the
spec is never changed, and `Prepared::in_legend()` drops a series that has one
(drawn entries and `entry_ranks` share that predicate). The bar itself is drawn
in a later lot.

Colour bar, lot 2 (#499 step C): `color_bar::draw` runs after `legend::draw`. Each segment is a rounded bar (a cap and two
circles per end) whose body is `Rectangle` stripes of 2 points reaching under the next one, never narrower than 3
(egui draws a rectangle of 2 points or less as a faint line: seams on a scaled figure) (no gradient element in Plotters); the ticks are `scale::format_tick` through the
epaint measurement, never Typst; the title and the break labels are `formula::rich_style`; a break is a
drawn triangle (`Polygon`), not a glyph, centred on the gap and touching the bar's top, its tick and value label centred on
the gap, its label under the bar after the value label, smaller (`BarStyles::small`); ticks leave the bar's edge outwards. Below / Right of the frame the bar owns a **band**
(`color_bar::band(spec)`, a function of the spec alone, fixed thicknesses) that `CellPlan` adds to the
gutters on that side: the image grows (and a Fixed figure reports `fixed_overflow`), the frame never
changes, and `draw_panel` gives the chart `margin_bottom/right(MARGIN + band)` **for every layer of the
cell** (superimposed layers must keep the same plot area). A bar climbs into the title zone of the bottom
or right axis area when no title is written there (`CellPlan::tuck_bottom` / `tuck_right`): under the
frame the title is that of the bottom axis of an ordinary layer (the X title of an overlaid layer is on top),
on the right that of the Y axis of a right axis layer (a mirror has none). Those two places force the orientation
(Below horizontal, Right vertical); corners and a dragged bar (`anchor`, wins over the position) are
inside the frame and ask no band. In the legacy layout (no stored frame, no padding) nothing is reserved
and an outside place draws at the bottom right corner. `DrawnText { ColorBar }` serves picking and drag
exactly like the legend (`TextTarget::ColorBar` has a font of its own (#614, `ColorBarSpec::font`; each empty field follows the legend's through `ColorBarSpec::shown_font`, the width and alignment staying the legend's; `band` and `draw` both read the merged font, so screen and export agree. Title, ticks and break labels are measured through the same single measure. **Auto sizes:** the ticks and the break labels take the size of the axis tick labels (`LABEL_SIZE` times the graph scale; the old 0.8 break scale is gone), the title the size of the axis titles (`AXIS_DESC_SIZE`); a size set on the bar, else on the legend, replaces them all. The band rows grow with a size above those built-in sizes. #634 will later write the resolved Auto values into the file; today nothing is written) and has no colour, is not listed in
the Object Manager). Test: `figure_layout.rs` (band), `agreement.rs` (stripes, ticks, labels on both
backends), `cache_session.rs` (click and drag).

Colour bar, size (#499): `ColorBarSpec::length` / `thickness` (points, `None` = automatic, bounded 20 / 4 to 4000) replace the automatic strip length (inside the frame only: below / right the strip follows the frame, the length is remembered) and `THICK`; `band` and `cross_size` read the thickness, the texts keep their size and are laid out around the strip by the one `draw`. The handles are `bar_resize.rs` of `stokesforge-render-egui` (look and grab radius of `shape_tools`): `color_bar::resize_handles` says which (eight for a dragged bar; the ones facing the frame for a corner bar; one for Below / Right), `color_bar::resized` is the pure arithmetic (bounds, opposite edge fixed for a dragged bar), the gesture is measured on the screen with the scale at the press (the figure grows with the band, so its scale moves during the pull). One `GraphEvent::ColorBarResized` on release becomes `Action::SetColorBarSize`, one `EditPlotSpec(ColorBar)` entry. Tests: `render/src/color_bar.rs` (arithmetic), `cache_session.rs` (gesture), `render-svg/tests/color_bar.rs`, `agreement.rs` (custom size on both backends).

Colour bar, log scale: on a log scale only the curves whose value is <= 0 have no value (they keep their stored colour and the ordinary legend entry); the range and the ticks come from the valid values only.
