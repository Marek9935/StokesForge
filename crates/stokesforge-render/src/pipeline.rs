//! The Plotters pipeline, **written once for both backends**.
//!
//! # Why this module is not in each of the two backend crates
//!
//! The end criterion of the work package is "axes in the same place, checked
//! by a test" (`roadmap-rendu.md`). A test can notice a disagreement; it
//! cannot prevent one from arising. If the egui backend and the SVG backend
//! each called their own `ChartBuilder`, the slightest divergence in margin,
//! font size or call order would become a disagreement to find after the
//! fact. Here there is **only one** sequence of Plotters calls, generic over
//! `DB: DrawingBackend`, and the two backends now differ only in the way
//! they put pixels down.
//!
//! This is the transposition of the rule phase R5 gives itself — "no feature
//! enters a single backend" — to the level where it is free: structure,
//! rather than discipline. **R5 did not have to write a single line of
//! rendering in a backend**: everything the phase adds — plot types, scales,
//! legend, panels, decimation — is here.
//!
//! # Scope, phase R5
//!
//! The real `PlotSpec`: the six [`stokesforge_plot::PlotType`]s, the two
//! [`stokesforge_plot::AxisScale`]s, the secondary axis, the line and marker
//! styles, the legend, the panel grid, and LTTB decimation. What is still
//! missing is flagged by a `// R6:` or `// R7:` at the exact place where it
//! will be inserted, not by a list at the top of the file that would go
//! stale.
//!
//! # How a panel is drawn, in order
//!
//! The order is not free, and each step depends on what the previous one
//! learned:
//!
//! 1. **prepare** each series into geometry ([`crate::series`]), which
//!    applies the scale of its axis and bins the histograms. The framing and
//!    the drawing will read the same geometry, so they cannot read it
//!    differently;
//! 2. **frame** the axes on this geometry;
//! 3. **build** the plot area — only there does the width in pixels exist;
//! 4. **decimate** ([`crate::decimate`]), which needs this width;
//! 5. **paint**, in pixels ([`crate::paint`]);
//! 6. **the legend**, on top, and measured by the same path as the axes
//!    ([`crate::legend`]);
//! 7. **the free texts** (issue #35), on the very top: centered on their data
//!    point, projected like a series; a point outside the framing is not
//!    drawn, a text can overflow onto the ticks.
//!
//! # Where text measurement enters the geometry
//!
//! This is not anecdotal, and it is what makes the agreement test (R4.5,
//! extended in R5.6) more than a formality: `DrawingArea::titled` — called as
//! soon as the graph or a panel has a title — asks `estimate_text_size` for
//! the height of the title, then **moves the top of the plot area down** by
//! that height. A measurement wrong by a few pixels therefore shifts the
//! whole area, axes included, without any error being raised. This is
//! exactly the silent defect described in `architecture-choisie.md` §4.4,
//! and the agreement test catches it there. The legend goes through the same
//! path, for the same reason ([`crate::legend`]).
//!
//! # Two text styles, depending on the role
//!
//! The ticks take `text_style` (`epaint` layout); graph title, panel titles,
//! axis titles and legend take [`rich_style`], which the backends compile
//! through Typst (issue #32, see [`crate::formula`]). It is here, and only
//! here, that the role of a text is decided.

use plotters::coord::Shift;
use plotters::prelude::*;
use stokesforge_core::resolve::{ResolvedPanel, ResolvedPlot};
use stokesforge_plot::{
    AxisSide as PlotAxisSide, AxisSpec, AxisTransform, FreeFrame, FreePage, LayerPlacement,
    PanelSpec, PlotSpec, ReferenceLine, SeriesRef, TextAnchor, TextTarget, TickDirection,
    TickNotation,
};

use crate::clip::{self, PixelBounds};
use crate::color::{auto_ink, composite, over_white, parse_hex, rgba_or};
use crate::decimate;
use crate::formula::literal_style_font;
use crate::framing::{self, AutoMargins, AxisRole};
use crate::legend;
use crate::paint::{self, opaque, rgba, PAPER};
use crate::scale;
use crate::series::{self, Geometry, Prepared};
use crate::texts::FigureTexts;

/// Size (in Plotters' sense) of the graph title.
pub const TITLE_SIZE: f64 = TextRole::Title.built_in();
/// Size (in Plotters' sense) of a panel title.
///
/// Smaller than the graph's: in a grid, the graph title must remain the one
/// read first.
pub const PANEL_TITLE_SIZE: f64 = TextRole::PanelTitle.built_in();
/// Size (in Plotters' sense) of the tick numbers.
pub const LABEL_SIZE: f64 = TextRole::Label.built_in();
/// Size (in Plotters' sense) of the axis titles.
pub const AXIS_DESC_SIZE: f64 = TextRole::AxisTitle.built_in();
/// Outer margin of the graph, in backend units.
pub const MARGIN: u32 = 12;
/// Height reserved for the ticks and the title of the bottom axis.
pub const X_LABEL_AREA: u32 = 52;
/// Width reserved for the ticks and the title of a vertical axis.
pub const Y_LABEL_AREA: u32 = 64;
/// Tick area of a mirror axis without labels (#176): the tick marks alone.
/// Reserved only when the mirror draws marks outside the frame (ticks or
/// minor ticks, direction not `In`); a mirror with no marks, or only inward
/// ones (the closed frame of the Light and Dark themes, #649), needs no band.
pub const BARE_LABEL_AREA: u32 = 12;
/// Depth of the tick marks and tick labels of the bottom axis inside its
/// area; the rest is the title zone. A colour bar under a frame whose axis
/// has no title starts here (#499).
const X_TICKS_DEPTH: u32 = 30;
/// Same for a right axis: width of its tick marks and labels.
const Y_TICKS_DEPTH: u32 = 46;
/// Font family requested from Plotters. It is translated into
/// [`epaint::FontFamily::Proportional`] by [`crate::text::font_id`]; what
/// Plotters does with it by itself does not matter, its fonts being
/// disabled.
pub const FONT_FAMILY: &str = "sans-serif";

/// Number of cells beyond which the declared grid is abandoned in favor of a
/// compact grid.
///
/// `PlotSpec::rows()` and `columns()` are `max(position) + 1`: a panel
/// position coming from a file can be anything (nothing bounds it on
/// reading, and the spec documents it with `saturating_add`), so a declared
/// grid can be billions of cells for two panels. Splitting the area into so
/// many is impossible; the fallback is described in [`grid_of`].
pub const MAX_CELLS: usize = 256;

use stokesforge_plot::{
    GraphBase, GraphText, OverlaySpec, TextRole, MAX_FRAME_SIZE, MIN_FRAME_SIZE,
};
pub use stokesforge_plot::{DEFAULT_FIGURE_SIZE, FALLBACK_FRAME, MIN_CELL};

/// Which axes of a drawn layer had data to frame, see [`DrawnPanel::has_data`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AxesWithData {
    /// Bottom axis.
    pub x: bool,
    /// Left axis.
    pub y: bool,
}

/// The points the axis scales of a panel hide because they are outside the
/// scale's domain (#684): a finite value a logarithm, a reciprocal or a
/// probability scale cannot place. Never a `NaN` or an empty cell. A point
/// refused by both its axes counts once in [`Self::total`] and once in each
/// axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HiddenPoints {
    /// Points hidden, each counted once.
    pub total: usize,
    /// Of them, those the bottom axis refuses.
    pub bottom: usize,
    /// Those the left axis refuses.
    pub left: usize,
    /// Those the top axis refuses (the X axis of a superimposed layer).
    pub top: usize,
    /// Those the right axis refuses (the Y axis of a right axis layer).
    pub right: usize,
    /// Points of the series on the bottom axis that had a finite value to
    /// place, hidden or drawn: the "of M" of the note under Type.
    pub of_bottom: usize,
    /// Same for the left axis.
    pub of_left: usize,
    /// Same for the top axis.
    pub of_top: usize,
    /// Same for the right axis.
    pub of_right: usize,
}

/// What a panel ended up drawing — enough to write a test without rereading
/// pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnPanel {
    /// Which axes had data to frame (#529): an axis without any is framed on
    /// `0..1`, a placeholder that a caller freezing the automatic ranges must
    /// not write.
    pub has_data: AxesWithData,
    /// Index of the layer in [`PlotSpec::panels`]: the identity of a layer
    /// (several layers can be superimposed in the same cell).
    pub index: usize,
    /// The layer is superimposed on another (#167): its X axis is on top if
    /// `x_top`, its Y axis on the right if `y_right`.
    pub overlay: Option<stokesforge_plot::OverlaySpec>,
    /// Declared position of the panel in the grid.
    pub row: usize,
    /// Same, as a column.
    pub column: usize,
    /// Bounds kept on X, **in data space**: on a logarithmic scale, these are
    /// indeed values and not their logarithms.
    pub x_range: (f64, f64),
    /// Same for the left ordinate.
    pub y_range: (f64, f64),
    /// Top-left corner of the plot area, in backend pixels.
    ///
    /// Added in R7 (task 7.2/7.3): this is what, combined with
    /// [`Self::pixel_size`] and the bounds above, gives the pixel ↔ data
    /// correspondence that `interact::PanelTransform` builds — without
    /// rediscovering the grid computation or the tick areas, since it is the
    /// pixels **actually** allocated by Plotters
    /// (`plotting.get_base_pixel()`) that are copied here, not an
    /// approximation rebuilt on the side.
    pub pixel_origin: (i32, i32),
    /// Dimensions of the plot area, in backend pixels.
    pub pixel_size: (u32, u32),
    /// Top-left corner of the **cell** of the grid this layer lives in (#394),
    /// in backend pixels. Several layers of the same cell share it; the cell
    /// is what the resize handles and the layer badges are built from.
    pub cell_origin: (i32, i32),
    /// Dimensions of the cell, in backend pixels.
    pub cell_size: (u32, u32),
    /// Rank of the cell in the drawing order, 0 for the one drawn first
    /// (#398). Always 0 on the grid, where cells never overlap; in free
    /// placement the cells are drawn by ascending stacking key, and a cell
    /// with a higher rank hides what lies under its outer rectangle
    /// ([`crate::hit`]).
    pub cell_rank: usize,
    /// Scale of the abscissa axis, as it was applied.
    pub x_scale: AxisTransform,
    /// Scale of the left ordinate.
    pub y_scale: AxisTransform,
    /// Number of series actually drawn.
    pub drawn_series: usize,
    /// Number of series set aside because their reference is broken. Never an
    /// error: `architecture-choisie.md` §11.1 makes it a first-class state,
    /// to display and not to hide — they appear in the legend, in grey and
    /// annotated.
    pub broken_series: usize,
    /// Number of series whose plot type comes from a more recent version of
    /// StokesForge (C5, level 2): nothing is drawn, nothing is lost.
    pub unknown_series: usize,
    /// Number of entries written in the legend.
    pub legend_entries: usize,
    /// Number of points removed by LTTB decimation.
    pub decimated_points: usize,
    /// Points the axis scales hide because they are out of their domain
    /// (#684), per axis.
    pub hidden_points: HiddenPoints,
    /// Tick areas actually allocated around the plot area — enough to find,
    /// without rereading pixels, which axis (or which axis title) is under a
    /// click ([`crate::hit`]).
    pub axis_areas: AxisAreas,
    /// The free texts actually drawn (issue #35), in spec order; a text
    /// outside the visible framing is not listed.
    pub annotations: Vec<DrawnAnnotation>,
    /// The graphic objects actually drawn (issue #76), in spec order (from
    /// bottom to top). Unlike a free text, an object that overflows the
    /// visible framing is listed: it is drawn clipped, but can be picked by
    /// its visible part.
    pub shapes: Vec<crate::shapes::DrawnShape>,
    /// The legend of this layer was painted over the texts and shapes of its
    /// plot (several layers, or a whole figure, #775): it is picked before
    /// them.
    pub legend_above_objects: bool,
    /// That legend is the one of the whole figure, painted after every cell:
    /// it is picked even where a cell in front of this one lies under it.
    pub figure_legend: bool,
    /// Visible geometry of the series, after decimation and clipping (#83).
    pub series_geometry: Vec<crate::series_selection::DrawnSeries>,
    /// The titles and the legend of this panel (issue #53): panel title, axis
    /// titles, legend frame. A text in its default place is listed too, with
    /// an **approximate** position (Plotters places it itself); this is
    /// enough to pick it and to start from there when it is moved.
    pub texts: Vec<DrawnText>,
    /// The rows of the legend, one per drawn entry.
    pub legend_rows: Vec<DrawnLegendRow>,
}

/// A title or a legend as it was drawn (issue #53).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnText {
    /// The designated text.
    pub target: TextTarget,
    /// Center, in backend pixels.
    pub center: (f64, f64),
    /// Size of the **unrotated** text, in backend pixels.
    pub size: (u32, u32),
    /// Rotation, in degrees, counterclockwise (vertical axis titles).
    pub rotation: f64,
    /// True if the text is placed on its anchor ([`TextAnchor`]), false if it
    /// is in its default place — then `center` is approximate.
    pub anchored: bool,
}

impl DrawnText {
    /// True if the pixel `(x, y)` falls in the rotated rectangle of the text.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        rotated_contains(self.center, self.size, self.rotation, x, y)
    }
}

/// A row of the legend: the entry it shows, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnLegendRow {
    /// The series of the row: the layer that holds it (#771) and its rank in
    /// that layer's `series`.
    pub curve: SeriesRef,
    /// The other series of a line merged by a whole-figure legend (#775).
    pub also: Vec<SeriesRef>,
    /// Horizontal middle of the entry's cell, in backend pixels (#507).
    pub center_x: f64,
    /// Width of the cell: the whole frame for a lone column.
    pub width: f64,
    /// Vertical middle of the row, in backend pixels.
    pub center_y: f64,
    /// Height of the row.
    pub height: f64,
}

impl DrawnLegendRow {
    /// Every series this line stands for, [`Self::curve`] first.
    pub fn curves(&self) -> impl Iterator<Item = SeriesRef> + '_ {
        std::iter::once(self.curve).chain(self.also.iter().copied())
    }
}

/// A free text as it was drawn — enough to pick it under the pointer
/// ([`crate::hit`]), rotation included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnAnnotation {
    /// Index in `PanelSpec::annotations`.
    pub index: usize,
    /// Center of the text, in backend pixels.
    pub center: (f64, f64),
    /// Size of the **unrotated** text, in backend pixels.
    pub size: (u32, u32),
    /// Rotation, in degrees, counterclockwise.
    pub rotation: f64,
}

impl DrawnAnnotation {
    /// True if the pixel `(x, y)` falls in the rotated rectangle of the text.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        rotated_contains(self.center, self.size, self.rotation, x, y)
    }
}

/// Is the pixel `(x, y)` inside the rectangle `size` centered at `center` and
/// rotated by `rotation` degrees (counterclockwise)?
fn rotated_contains(center: (f64, f64), size: (u32, u32), rotation: f64, x: f64, y: f64) -> bool {
    let (dx, dy) = (x - center.0, y - center.1);
    // The text is rotated counterclockwise on screen (y axis downward); we
    // bring the point back into the frame of the straight text by the
    // inverse rotation.
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (u, v) = (dx * cos - dy * sin, dx * sin + dy * cos);
    u.abs() <= size.0 as f64 / 2.0 && v.abs() <= size.1 as f64 / 2.0
}

/// A tick area: its thickness in pixels (0 if the axis is hidden or absent),
/// and how much of it the axis really occupies, from the plot area outward;
/// the rest is blank or holds the axis title.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AxisArea {
    /// Thickness, in backend pixels, perpendicular to the axis.
    pub size: u32,
    /// Depth, from the inner edge of the area, of what is drawn there: the
    /// tick marks and the numbers, title excluded (#746). At most `size`.
    pub reach: u32,
    /// Depth past which a point of `reach` is on the tick numbers rather than
    /// on the line or the tick marks (#756); 0 when no number is written.
    pub labels_from: u32,
    /// How far the end numbers go past the plot area along the axis (#756):
    /// left and right of a horizontal one, above and below a vertical one.
    pub overhang: (u32, u32),
    /// Distance, in pixels, between the plot area and the inner edge of the
    /// area: 0 in general, a multiple of `size` for the axis of a
    /// superimposed layer stacked behind the axes of older layers (#168).
    pub offset: u32,
}

/// The tick areas of a panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AxisAreas {
    /// Below the plot area (abscissa).
    pub bottom: AxisArea,
    /// On the left (main ordinate).
    pub left: AxisArea,
    /// On the right: the mirror of the left axis, or the Y axis of a
    /// superimposed layer (#167).
    pub right: AxisArea,
    /// Above the plot area: the X axis of a superimposed layer (#167).
    pub top: AxisArea,
}

/// What a graph ended up drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnPlot {
    /// The panels actually drawn, in spec order.
    pub panels: Vec<DrawnPanel>,
    /// Number of panels set aside for lack of room ([`MIN_CELL`]).
    pub omitted_panels: usize,
    /// Total number of series drawn, all panels together.
    pub drawn_series: usize,
    /// Total number of broken references.
    pub broken_series: usize,
    /// Total number of series with an unknown plot type.
    pub unknown_series: usize,
    /// Total number of points removed by decimation.
    pub decimated_points: usize,
    /// Total number of points the axis scales hide (#684), all panels
    /// together.
    pub hidden_points: usize,
    /// Height, in backend pixels, of the graph title band at the top of the
    /// figure (0 without a title).
    pub title_height: u32,
    /// The graph title as it was drawn (issue #53); `None` without a
    /// title.
    pub title: Option<DrawnText>,
}

impl DrawnPlot {
    /// The X framing of the first panel — the convenience of the common case,
    /// which has only one.
    pub fn x_range(&self) -> (f64, f64) {
        self.panels.first().map_or((0.0, 1.0), |p| p.x_range)
    }

    /// The Y framing of the first panel.
    pub fn y_range(&self) -> (f64, f64) {
        self.panels.first().map_or((0.0, 1.0), |p| p.y_range)
    }

    /// The panel with the given index.
    pub fn panel(&self, index: usize) -> Option<&DrawnPanel> {
        self.panels.get(index)
    }
}

/// The background of the figure, white if it is not readable.
fn figure_background(spec: &PlotSpec) -> (u8, u8, u8, u8) {
    rgba_or(&spec.background, opaque(PAPER))
}

/// Whether the graph has no background colour at all (alpha 0). An empty or
/// unreadable background is the opaque paper, not clear; one with any alpha
/// from 1 up is not clear either (#646: the export's hit rectangle).
pub fn figure_background_is_clear(spec: &PlotSpec) -> bool {
    figure_background(spec).3 == 0
}

/// Automatic ink of the figure: that of any text and any scale whose color is
/// left empty, and of the handles of a selected series (#98) — white on a
/// dark background, dark otherwise. A (semi-)transparent background is judged
/// composited on white, as the screen paints it.
pub fn figure_ink(spec: &PlotSpec) -> (u8, u8, u8) {
    ink_on(spec.graph_text(), figure_background(spec))
}

/// The automatic ink on `background` (#634): the one stored in the graph's
/// base while the background is still the one it was computed for (a later
/// version of the rule does not change an old file), else the live rule.
pub fn ink_on(graph: GraphText<'_>, background: (u8, u8, u8, u8)) -> (u8, u8, u8) {
    if let Some(base) = graph.base {
        if let (Some(ink), Some(computed)) = (parse_hex(&base.ink), parse_hex(&base.ink_background))
        {
            if computed == background {
                return (ink.0, ink.1, ink.2);
            }
        }
    }
    auto_ink(over_white(background))
}

/// Writes the base of `spec` (#634) if there is none, and keeps its stored ink
/// in step with the figure's background: today's rule is computed once for
/// the background the graph has, and recomputed when the user changes it
/// (Light / Dark). `true` if something was written. Data-independent.
pub fn freeze_base(spec: &mut PlotSpec) -> bool {
    let mut written = spec.fix_base();
    let background = figure_background(spec);
    let hex = |c: (u8, u8, u8, u8)| format!("#{:02X}{:02X}{:02X}{:02X}", c.0, c.1, c.2, c.3);
    let wanted = hex(background);
    if let Some(base) = spec.base.as_mut() {
        let stale =
            parse_hex(&base.ink_background) != Some(background) || parse_hex(&base.ink).is_none();
        if stale {
            let ink = auto_ink(over_white(background));
            base.ink = format!("#{:02X}{:02X}{:02X}", ink.0, ink.1, ink.2);
            base.ink_background = wanted;
            written = true;
        }
    }
    written
}

/// The graph-level colours (#550): what a part left on automatic follows.
///
/// One resolver per role. A part takes its own colour if it is readable, else
/// the graph-level colour if it is set and readable, else the automatic ink.
/// An unreadable graph-level value is as good as an empty one. The text
/// role reaches every text (graph and layer titles, axis titles, free texts,
/// legend text, colour bar labels); strokes (legend frame, shape and bar
/// outlines) keep the automatic ink.
#[derive(Debug, Clone, Copy, Default)]
struct GraphInks {
    text: Option<(u8, u8, u8, u8)>,
    axes: Option<(u8, u8, u8, u8)>,
}

impl GraphInks {
    fn of(spec: &PlotSpec) -> Self {
        Self {
            text: parse_hex(&spec.text_color),
            axes: parse_hex(&spec.axes_color),
        }
    }

    /// Text role: own colour, else graph-level text colour, else `ink`.
    fn text(&self, local: &str, ink: (u8, u8, u8)) -> (u8, u8, u8, u8) {
        parse_hex(local).or(self.text).unwrap_or(opaque(ink))
    }

    /// Axes role: own colour, else graph-level axes colour, else `ink`.
    fn axes(&self, local: &str, ink: (u8, u8, u8)) -> (u8, u8, u8, u8) {
        parse_hex(local).or(self.axes).unwrap_or(opaque(ink))
    }
}

/// Draws the resolved graph on the given backend.
///
/// Consumes the backend — this is Plotters' convention
/// ([`IntoDrawingArea`]) and it is right: a backend serves only one figure.
pub fn draw<DB: DrawingBackend>(
    backend: DB,
    plot: &ResolvedPlot<'_>,
) -> Result<DrawnPlot, DrawingAreaErrorKind<DB::ErrorType>> {
    draw_with_texts(backend, plot, &FigureTexts::default())
}

/// [`draw`] with the texts of the figure ([`FigureTexts`]) in the language of
/// the caller. [`draw`] uses the English default.
pub fn draw_with_texts<DB: DrawingBackend>(
    backend: DB,
    plot: &ResolvedPlot<'_>,
    texts: &FigureTexts,
) -> Result<DrawnPlot, DrawingAreaErrorKind<DB::ErrorType>> {
    let root = backend.into_drawing_area();
    draw_on_with_texts(&root, plot, texts)
}

/// Draws the resolved graph on an already built drawing area.
///
/// Separate from [`draw`] so that a caller that already owns a
/// [`DrawingArea`] does not have to make another.
pub fn draw_on<DB: DrawingBackend>(
    root: &DrawingArea<DB, Shift>,
    plot: &ResolvedPlot<'_>,
) -> Result<DrawnPlot, DrawingAreaErrorKind<DB::ErrorType>> {
    draw_on_with_texts(root, plot, &FigureTexts::default())
}

/// [`draw_on`] with the texts of the figure ([`FigureTexts`]).
pub fn draw_on_with_texts<DB: DrawingBackend>(
    root: &DrawingArea<DB, Shift>,
    plot: &ResolvedPlot<'_>,
    figure_texts: &FigureTexts,
) -> Result<DrawnPlot, DrawingAreaErrorKind<DB::ErrorType>> {
    let spec = plot.spec;
    let background = figure_background(spec);
    let ink = figure_ink(spec);
    // A background of zero opacity is not painted at all: the exported figure
    // (SVG, PNG, PDF) has no background, to blend into another
    // presentation.
    if background.3 > 0 {
        root.fill(&rgba(background))?;
    }

    // `titled` measures the title and lowers the top of the area by as much:
    // the point where `estimate_text_size` enters the geometry (see the head
    // doc).
    //
    // A moved title (issue #53) keeps its band, **empty**: the layout does not
    // depend on where the title is placed — otherwise the plot area would
    // change size on drop, and the title, anchored to the data, would jump. It
    // is drawn on its anchor once the panels are done, on top.
    let graph_inks = GraphInks::of(spec);
    let title_color = graph_inks.text(&spec.title_color, ink);
    let title_style = font_style(
        &spec.title_font,
        spec.graph_text().base_size(TextRole::Title),
        spec.graph_text(),
        title_color,
        root.dim_in_pixel().0,
    );
    let title_anchor =
        usable_anchor(spec.title_anchor).filter(|_| spec.title_visible && !spec.title.is_empty());
    let area = if !spec.title_visible || spec.title.is_empty() {
        root.clone()
    } else if title_anchor.is_some() {
        reserve_title_band(root, &spec.title, &title_style)?
    } else {
        root.titled(&spec.title, title_style.clone())?
    };
    let title_height = (area.get_base_pixel().1 - root.get_base_pixel().1).max(0) as u32;
    let (root_width, _) = root.dim_in_pixel();
    let mut drawn_title = if !spec.title_visible || spec.title.is_empty() || title_anchor.is_some()
    {
        None
    } else {
        let size = root.estimate_text_size(&spec.title, &title_style)?;
        Some(DrawnText {
            target: TextTarget::Title,
            center: (root_width as f64 / 2.0, title_height as f64 / 2.0),
            size,
            rotation: 0.0,
            anchored: false,
        })
    };

    let mut drawn = DrawnPlot {
        panels: Vec::with_capacity(plot.panels.len()),
        omitted_panels: 0,
        drawn_series: 0,
        broken_series: 0,
        unknown_series: 0,
        decimated_points: 0,
        hidden_points: 0,
        title_height,
        title: None,
    };
    let mut first_projection: Option<(usize, Projection)> = None;

    // The whole figure, in screen coordinates: moved texts (titles, legend,
    // free texts) are drawn there without being brought back into the cell or
    // the plot area (`BackendCoordOnly` clips each point to the rectangle of
    // its area, #163).
    let canvas = root.use_screen_coord();
    let free_placement = spec.layer_placement == LayerPlacement::Free;
    let layout = if free_placement {
        free_layout_of(spec)
    } else {
        grid_of(spec, plot.panels.len())
    };
    let (area_width, area_height) = area.dim_in_pixel();

    // The tick areas of each cell: the union of what its layers ask for, so
    // that superimposed layers (#167) share an identical plot area. `bases`
    // keeps, per cell, the last ordinary layer drawn: the one a superimposed
    // layer covers. The ranks of the superimposed layers come with them.
    let (plans, ranks, bar_offsets) = cell_plans(spec, &layout, &area)?;

    // Free placement (#398): every cell is its stored frame plus its own
    // gutters, placed where the frame says. `cells` is indexed by the cell key
    // (the index of its base layer); the other entries are never read.
    let free = if free_placement {
        Some(FreeLayout::build(
            spec,
            &layout,
            &plans,
            Some(root_width),
            &mut |text, font, size, width| {
                text_band(root, text, font, size, spec.graph_text(), width)
            },
            &mut |_| Ok(title_height),
        )?)
    } else {
        None
    };
    let mut free_paddings: std::collections::HashMap<usize, Padding> =
        std::collections::HashMap::new();
    let (explicit, cells) = if let Some(free) = &free {
        let mut cells: Vec<DrawingArea<DB, Shift>> = (0..plot.panels.len())
            .map(|_| area.clone().shrink((0, 0), (0, 0)))
            .collect();
        for placed in free.place((area_width, area_height)) {
            if let Some(slot) = cells.get_mut(placed.key) {
                *slot = area.clone().shrink(
                    (placed.outer.0 as i32, placed.outer.1 as i32),
                    (placed.outer.2, placed.outer.3),
                );
            }
            free_paddings.insert(placed.key, placed.padding);
        }
        (None, cells)
    } else {
        // Stored frames (#394): the cells are as large as their frame plus the
        // bands of their axes; a legacy graph (nothing stored) shares the area
        // equally, bands inside.
        let explicit = match explicit_frames(spec) {
            Some(frames) => {
                let edges = edge_reserves(spec, &layout, &frames.0, &area);
                Some(ExplicitGrid::build(
                    spec,
                    &layout,
                    &plans,
                    frames,
                    &edges,
                    Some(root_width),
                    &mut |text, font, size, width| {
                        text_band(root, text, font, size, spec.graph_text(), width)
                    },
                    &mut |_| Ok(title_height),
                )?)
            }
            None => None,
        };
        let (column_breaks, row_breaks) = match &explicit {
            Some(grid) => (
                fit_breaks(Some(&grid.outer_widths()), layout.columns, area_width),
                fit_breaks(Some(&grid.outer_heights()), layout.rows, area_height),
            ),
            None => (
                fit_breaks(None, layout.columns, area_width),
                fit_breaks(None, layout.rows, area_height),
            ),
        };
        let cells = grid_cells(&area, &column_breaks, &row_breaks);
        (explicit, cells)
    };
    let mut bases = std::collections::HashMap::new();
    // The legend of an ordinary layer also lists the curves of the
    // superimposed layers that cover it (#172): `overlays_of` gives, per
    // ordinary layer index, the superimposed layers that follow it in its
    // cell.
    let mut overlays_of: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    let mut last_base: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (index, panel) in plot.panels.iter().enumerate() {
        let Some(cell) = layout.cells.get(index).copied() else {
            continue;
        };
        if panel.spec.overlay.is_none() {
            last_base.insert(cell, index);
        } else if let Some(base) = last_base.get(&cell) {
            overlays_of.entry(*base).or_default().push(index);
        }
    }

    // Drawing order (#398): spec order on the grid; in free placement the
    // cells go by ascending stacking key (ties: creation order), each cell's
    // layers together, base first. `cell_ranks` numbers the cells in that order.
    let mut order: Vec<usize> = (0..plot.panels.len()).collect();
    let cell_of = |index: usize| layout.cells.get(index).copied().unwrap_or(index);
    if free_placement {
        order.sort_by_key(|&index| {
            let cell = cell_of(index);
            let stack = plot
                .panels
                .get(cell)
                .and_then(|p| p.spec.free_frame)
                .map_or(0, |frame| frame.stack);
            (stack, cell, index)
        });
    }
    let mut cell_ranks: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    if free_placement {
        for &index in &order {
            let next = cell_ranks.len();
            cell_ranks.entry(cell_of(index)).or_insert(next);
        }
    }
    // Outer rectangles of the cells already drawn, and the cells whose
    // background has been decided.
    // The legends waiting for the layers over theirs, keyed by the last of
    // those layers.
    let mut waiting: std::collections::HashMap<usize, (usize, PendingLegend<'_>)> =
        std::collections::HashMap::new();
    // The texts and shapes of a plot with several layers wait for the curves
    // of its last one (#775), keyed by that layer.
    let last_of_plot: std::collections::HashMap<usize, usize> = overlays_of
        .iter()
        .filter_map(|(&base, layers)| layers.last().map(|&last| (base, layers, last)))
        .flat_map(|(base, layers, last)| {
            std::iter::once(base)
                .chain(layers.iter().copied())
                .map(move |layer| (layer, last))
        })
        .collect();
    let mut objects_waiting: std::collections::HashMap<usize, Vec<PendingObjects<'_, DB>>> =
        std::collections::HashMap::new();
    // « List curves of: Whole figure » (#775): every plot hands its lines to
    // one legend, painted after the last panel.
    let figure_legend = plot.spec.figure_legend();
    let mut of_figure: Vec<(usize, PendingLegend<'_>)> = Vec::new();
    let mut behind: Vec<(i32, i32, u32, u32)> = Vec::new();
    let mut backed: std::collections::HashSet<usize> = std::collections::HashSet::new();

    for &index in &order {
        let Some(panel) = plot.panels.get(index) else {
            continue;
        };
        let Some(cell_index) = layout.cells.get(index).copied() else {
            drawn.omitted_panels += 1;
            continue;
        };
        let Some(cell) = cells.get(cell_index) else {
            drawn.omitted_panels += 1;
            continue;
        };
        let (w, h) = cell.dim_in_pixel();
        if w < MIN_CELL.0 || h < MIN_CELL.1 {
            drawn.omitted_panels += 1;
            continue;
        }
        let plan = plans.get(&cell_index).copied().unwrap_or_default();
        let padding = if free_placement {
            Some(free_paddings.get(&cell_index).copied().unwrap_or_default())
        } else {
            explicit
                .as_ref()
                .map(|grid| grid.padding(cell_index, layout.columns))
        };
        let overlay_panels: Vec<(usize, &ResolvedPanel<'_>)> = overlays_of
            .get(&index)
            .into_iter()
            .flatten()
            .filter_map(|&i| plot.panels.get(i).map(|panel| (i, panel)))
            .collect();
        // Free placement: the background of the cell, painted under its
        // layers (#398). Explicit color: always. Auto: only where the cell
        // covers another one drawn before it (white if the graph has no
        // color, else the graph's), so a figure without overlap stays
        // exactly as it was, transparent exports included.
        let mut panel_background = background;
        if free_placement && backed.insert(cell_index) {
            let (x0, y0) = cell.get_base_pixel();
            let rect = (x0, y0, w, h);
            let explicit = plot
                .panels
                .get(cell_index)
                .and_then(|base| parse_hex(&base.spec.layer_background));
            let covers = behind.iter().any(|other| rects_overlap(*other, rect));
            let fill = explicit.or_else(|| {
                covers.then(|| {
                    if background.3 > 0 {
                        background
                    } else {
                        opaque(PAPER)
                    }
                })
            });
            if let Some(fill) = fill.filter(|fill| fill.3 > 0) {
                cell.fill(&rgba(fill))?;
                panel_background = composite(fill, background);
            }
            behind.push(rect);
        }
        let (mut panel_drawn, projection, frame, legend, objects) = draw_panel(
            cell,
            &canvas,
            panel,
            index,
            panel_background,
            plan,
            padding,
            ranks.get(index).copied().unwrap_or_default(),
            bar_offsets.get(index).copied().unwrap_or_default(),
            bases.get(&cell_index),
            &overlay_panels,
            figure_legend.is_some(),
            plot.spec.decimal_comma,
            plot.spec.graph_text(),
            figure_texts,
            graph_inks,
        )?;
        if panel.spec.overlay.is_none() {
            bases.insert(cell_index, frame);
        }
        // The graph title anchor reads the layer of lowest index, whatever
        // the drawing order (#398).
        if first_projection.as_ref().is_none_or(|(at, _)| index < *at) {
            first_projection = Some((index, projection));
        }
        panel_drawn.cell_rank = cell_ranks.get(&cell_index).copied().unwrap_or(0);
        drawn.drawn_series += panel_drawn.drawn_series;
        drawn.broken_series += panel_drawn.broken_series;
        drawn.unknown_series += panel_drawn.unknown_series;
        drawn.decimated_points += panel_drawn.decimated_points;
        drawn.hidden_points += panel_drawn.hidden_points.total;
        drawn.panels.push(panel_drawn);
        match (
            legend,
            overlays_of.get(&index).and_then(|layers| layers.last()),
        ) {
            (Some(legend), _) if figure_legend.is_some() => of_figure.push((index, legend)),
            (Some(legend), Some(&last)) => {
                waiting.insert(last, (index, legend));
            }
            _ => {}
        }
        let last = last_of_plot.get(&index).copied().unwrap_or(index);
        objects_waiting.entry(last).or_default().push(objects);
        if let Some(layers) = objects_waiting.remove(&index) {
            let graph = plot.spec.graph_text();
            paint_objects(&canvas, &mut drawn, layers, graph, &graph_inks)?;
        }
        // The legend of an ordinary layer lists the curves of the layers over
        // it (#172): it is painted after all of them, so none crosses it.
        if let Some((base, legend)) = waiting.remove(&index) {
            paint_pending(&canvas, figure_texts, &mut drawn, base, legend)?;
        }
    }
    if let Some(holder) = figure_legend {
        if let Some(legend) = whole_figure_legend(plot.spec, holder, of_figure, figure_texts) {
            paint_pending(&canvas, figure_texts, &mut drawn, holder, legend)?;
            if let Some(panel) = drawn.panels.iter_mut().find(|p| p.index == holder) {
                panel.figure_legend = true;
            }
        }
    }

    if let Some(anchor) = title_anchor {
        // The graph title belongs to no panel: its anchor is read in the
        // frame of the first drawn panel. With no possible projection (omitted
        // panel, logarithmic axis ≤ 0), it falls back to the top center of
        // the figure rather than disappearing.
        let pixel = first_projection
            .as_ref()
            .and_then(|(_, projection)| projection.pixel(anchor))
            .unwrap_or(((root_width / 2) as i32, (MARGIN + 12) as i32));
        let size = draw_centered_text(root, &spec.title, &title_style, 0.0, pixel)?;
        drawn_title = Some(DrawnText {
            target: TextTarget::Title,
            center: (pixel.0 as f64, pixel.1 as f64),
            size,
            rotation: 0.0,
            anchored: true,
        });
    }
    drawn.title = drawn_title;
    // `panels` stays in spec order whatever the drawing order was.
    drawn.panels.sort_by_key(|panel| panel.index);

    root.present()?;
    Ok(drawn)
}

/// True if two pixel rectangles `(x, y, width, height)` share some area
/// (touching edges do not count).
fn rects_overlap(a: (i32, i32, u32, u32), b: (i32, i32, u32, u32)) -> bool {
    let (ax1, ay1) = (
        i64::from(a.0) + i64::from(a.2),
        i64::from(a.1) + i64::from(a.3),
    );
    let (bx1, by1) = (
        i64::from(b.0) + i64::from(b.2),
        i64::from(b.1) + i64::from(b.3),
    );
    i64::from(a.0) < bx1 && i64::from(b.0) < ax1 && i64::from(a.1) < by1 && i64::from(b.1) < ay1
}

/// The stored frame sizes of a graph whose grid is the declared one: `(widths,
/// heights)` in points, or `None` for a legacy graph (no stored frame, so
/// shared equally, bands inside). An axis with nothing stored beside one with
/// something reads [`FALLBACK_FRAME`]. A grid abandoned for [`MAX_CELLS`] reads
/// the legacy split, whatever is stored.
fn explicit_frames(spec: &PlotSpec) -> Option<(Vec<f64>, Vec<f64>)> {
    if !declared_grid(spec) {
        return None;
    }
    let (widths, heights) = (
        spec.sanitized_frame_widths(),
        spec.sanitized_frame_heights(),
    );
    if widths.is_none() && heights.is_none() {
        return None;
    }
    Some((
        widths.unwrap_or_else(|| vec![FALLBACK_FRAME.0; spec.columns()]),
        heights.unwrap_or_else(|| vec![FALLBACK_FRAME.1; spec.rows()]),
    ))
}

/// True if the grid the panels declare is small enough to be used as is
/// ([`MAX_CELLS`]).
fn declared_grid(spec: &PlotSpec) -> bool {
    spec.rows()
        .checked_mul(spec.columns())
        .is_some_and(|cells| cells <= MAX_CELLS)
}

/// The `count + 1` breakpoints (first `0`, last `total`) that cut `total`
/// pixels along one axis of the grid.
///
/// With `sizes` (points, one per column or row: the **outer** size, frame and
/// bands) they are the **rounded prefix sums**, scaled to `total`: rounding
/// each size alone would drift, and the screen and the export would no longer
/// agree to the pixel. Scaling is the identity when `total` is the figure's
/// own size (the sum rounded), which is how [`figure_layout`] and
/// [`draw_on_with_texts`] stay the same arithmetic; it only does something for
/// a backend whose size differs from the layout's (tests, legacy callers).
/// Without `sizes` (legacy) the cut is Plotters' `split_evenly`.
fn fit_breaks(sizes: Option<&[f64]>, count: usize, total: u32) -> Vec<u32> {
    let count = count.max(1);
    let Some(sizes) = sizes.filter(|s| s.len() == count) else {
        let n = count as u32;
        return (0..=count as u32)
            .map(|i| i * (total / n) + i.min(total % n))
            .collect();
    };
    let sum: f64 = sizes.iter().sum();
    let mut acc = 0.0;
    let mut breaks = vec![0];
    for size in sizes {
        acc += size;
        let at = (acc * f64::from(total) / sum).round();
        breaks.push((at as u32).min(total));
    }
    if let Some(last) = breaks.last_mut() {
        *last = total;
    }
    breaks
}

/// The cells of a grid, row by row, cut from `area` at the given breakpoints.
fn grid_cells<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    column_breaks: &[u32],
    row_breaks: &[u32],
) -> Vec<DrawingArea<DB, Shift>> {
    let mut cells = Vec::new();
    for rows in row_breaks.windows(2) {
        for columns in column_breaks.windows(2) {
            cells.push(area.clone().shrink(
                (columns[0] as i32, rows[0] as i32),
                (columns[1] - columns[0], rows[1] - rows[0]),
            ));
        }
    }
    cells
}

/// The bands one cell asks for around its plot area, in points: margin plus
/// the tick and title areas of its axes (no cap, the frame is fixed and the
/// bands come on top of it), and the title of its panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Gutters {
    left: u32,
    right: u32,
    /// Margin and top axis area, **without** the panel title band.
    top: u32,
    bottom: u32,
    /// Height of the panel title band (0 without a visible title).
    band: u32,
}

impl CellPlan {
    /// The bands of the cell, `band` being its panel title band.
    fn gutters(&self, band: u32) -> Gutters {
        let area = |visible: bool, wanted: u32| if visible { wanted } else { 0 };
        Gutters {
            left: MARGIN + area(self.left, self.left_area()),
            right: MARGIN + area(self.right, self.right_wanted()) + self.bar_right
                - self.tuck_right(self.right_wanted_area()),
            top: MARGIN + area(self.top, self.top_wanted()),
            bottom: MARGIN + area(self.bottom, self.bottom_area()) + self.bar_bottom
                - self.tuck_bottom(area(self.bottom, self.bottom_area())),
            band,
        }
    }
}

/// What [`cell_plans`] returns: the plan of each cell, the rank of each layer
/// among the superimposed ones, and where the band of its colour bar starts.
type CellPlans = (
    std::collections::HashMap<usize, CellPlan>,
    Vec<(u32, u32)>,
    Vec<(u32, u32)>,
);

/// The room a column needs beside its frame so that the first and the last
/// number of its horizontal axes are never cut by the figure edge (#529, A5):
/// `(left, right)` in pixels from the frame edge, 0 where nothing overhangs.
///
/// Only an axis whose range is **written** (`has_explicit_range`) can be read
/// without the data, and every graph writes its ranges now (#529, frozen
/// ranges); an axis still on Auto (no data yet, a file not opened by the
/// application, the CLI) asks for nothing and keeps the old margin. The ticks
/// are the ones the draw places: same tick count (the plot width is the
/// stored frame width, so there is no circularity), same format, same
/// "label every", measured like the draw measures them. The reserve is the
/// overhang beyond the frame edge, so a column whose edge labels fit inside
/// [`MARGIN`] (or whose last tick is not at the edge) is not widened: the
/// grid takes the larger of the two.
fn edge_reserves<DB: DrawingBackend>(
    spec: &PlotSpec,
    layout: &Layout,
    frame_widths: &[f64],
    probe: &DrawingArea<DB, Shift>,
) -> Vec<(u32, u32)> {
    let mut reserves = vec![(0_u32, 0_u32); layout.columns];
    for (index, panel) in spec.panels.iter().enumerate() {
        // The numbers of this layer's X axis, at the size of that axis (#545).
        let style = tick_style(spec.graph_text(), &panel.bottom.tick_font(), (0, 0, 0, 255));
        let width_of = |text: &str| -> f64 {
            probe
                .estimate_text_size(text, &style)
                .map_or(0.0, |size| f64::from(size.0))
        };
        let Some(cell) = layout.cells.get(index).copied() else {
            continue;
        };
        // A layer that follows the X axis of the one it covers adds none.
        if panel.overlay.is_some_and(|overlay| !overlay.x_top) {
            continue;
        }
        let axis = &panel.bottom;
        // The bottom numbers only reserve room when written; the guard covers
        // them alone, the derived top numbers below have their own (#657).
        let bottom_labels = axis.visible && axis.tick_labels;
        let Some(((low, high), reversed)) = explicit_range(axis, axis.transform()) else {
            continue;
        };
        let column = cell % layout.columns;
        let Some(length) = frame_widths.get(column).copied().filter(|l| *l > 0.0) else {
            continue;
        };
        let range = if axis.inverted || reversed {
            (high, low)
        } else {
            (low, high)
        };
        let comma = spec.decimal_comma;
        if bottom_labels {
            let count = scale::tick_count_scaled(
                axis.transform(),
                range,
                length,
                scale::AxisDirection::Horizontal,
                comma,
                axis.tick_label_multiplier(),
                scale::LabelForm::of(axis),
                &width_of,
            );
            let format = scale::TickFormat::scaled(
                axis.transform(),
                range,
                count,
                axis.tick_label_multiplier(),
            )
            .with_notation(axis.tick_label_notation, axis.tick_label_digits())
            .with_decimal_comma(comma)
            .with_label_every(axis.label_every, range, count)
            .with_collisions(length, &width_of);
            for tick in scale::key_points_scaled(
                axis.transform(),
                range,
                count,
                axis.tick_label_multiplier(),
            ) {
                let text = format.format(tick);
                if text.is_empty() {
                    continue;
                }
                let half = width_of(&text) / 2.0;
                let position = (tick - range.0) / (range.1 - range.0) * length;
                // One pixel more than the text: the measure is an estimate.
                let left = (half - position).ceil() + 1.0;
                let right = (position + half - length).ceil() + 1.0;
                let slot = &mut reserves[column];
                if left > 1.0 {
                    slot.0 = slot.0.max(left as u32);
                }
                if right > 1.0 {
                    slot.1 = slot.1.max(right as u32);
                }
            }
        }
        // The numbers of a derived top axis (#657) overhang the frame edge
        // too, measured at the size of the top axis.
        let Some(derivation) = panel.derived_top().filter(|_| panel.top.tick_labels) else {
            continue;
        };
        let top = &panel.top;
        let top_style = tick_style(spec.graph_text(), &top.tick_font(), (0, 0, 0, 255));
        let top_width = |text: &str| -> f64 {
            probe
                .estimate_text_size(text, &top_style)
                .map_or(0.0, |size| f64::from(size.0))
        };
        let count = scale::derived_tick_count(
            derivation,
            axis.transform(),
            range,
            length,
            comma,
            scale::LabelForm::of(top),
            &top_width,
        );
        let ticks = scale::DerivedTicks::new(
            derivation,
            axis.transform(),
            range,
            count,
            top.minor_tick_count,
        )
        .with_notation(top.tick_label_notation, top.tick_label_digits())
        .with_decimal_comma(comma)
        .with_label_every(top.label_every)
        .with_collisions(length, &top_width);
        for tick in ticks.majors() {
            let text = ticks.label(tick);
            if text.is_empty() {
                continue;
            }
            let half = top_width(&text) / 2.0;
            let position = (tick - range.0) / (range.1 - range.0) * length;
            let left = (half - position).ceil() + 1.0;
            let right = (position + half - length).ceil() + 1.0;
            let slot = &mut reserves[column];
            if left > 1.0 {
                slot.0 = slot.0.max(left as u32);
            }
            if right > 1.0 {
                slot.1 = slot.1.max(right as u32);
            }
        }
    }
    reserves
}

/// The plans of the cells (union of what their layers ask for) and the rank of
/// each layer among the superimposed ones of its cell, from the spec alone.
fn cell_plans<DB: DrawingBackend>(
    spec: &PlotSpec,
    layout: &Layout,
    probe: &DrawingArea<DB, Shift>,
) -> Result<CellPlans, DrawingAreaErrorKind<DB::ErrorType>> {
    let mut plans: std::collections::HashMap<usize, CellPlan> = std::collections::HashMap::new();
    // The rank of each superimposed layer among those of its cell that show an
    // axis on the same side (#168): 0 against the plot area. It comes from the
    // order of the layers, never from a stored level: a deleted layer
    // therefore leaves no empty band.
    let mut ranks: Vec<(u32, u32)> = Vec::with_capacity(spec.panels.len());
    // The bands of the colour bars of the earlier layers of the cell: where
    // the band of this layer's bar starts (bottom, right), #499.
    let mut offsets: Vec<(u32, u32)> = Vec::with_capacity(spec.panels.len());
    for (index, panel) in spec.panels.iter().enumerate() {
        if let Some(cell) = layout.cells.get(index) {
            let plan = plans.entry(*cell).or_default();
            ranks.push((plan.top_levels, plan.right_levels));
            offsets.push((plan.bar_bottom, plan.bar_right));
            plan.add(
                panel,
                crate::color_bar::band(
                    panel.color_bar_in_order().as_deref(),
                    &panel.legend.font,
                    spec.graph_text(),
                    probe,
                )?,
                spec.graph_text(),
                ScientificWidths::of(panel, spec.graph_text(), probe),
                FaceRooms::of(panel, spec.graph_text(), probe),
            );
        } else {
            ranks.push((0, 0));
            offsets.push((0, 0));
        }
    }
    Ok((plans, ranks, offsets))
}

/// Measures a title: `(text, font, default size, figure width)` to the height
/// of the band it takes.
type MeasureBand<'a, E> =
    dyn FnMut(&str, &stokesforge_plot::TextFont, f64, u32) -> Result<u32, E> + 'a;

/// The title band of the panels of each cell, measured by `measure`: the
/// tallest of the layers that own a title (an overlaid layer covering another
/// has none, as `draw_panel` decides).
fn panel_bands<E>(
    spec: &PlotSpec,
    layout: &Layout,
    width: u32,
    measure: &mut MeasureBand<'_, E>,
) -> Result<std::collections::HashMap<usize, u32>, E> {
    let mut bands = std::collections::HashMap::new();
    let mut with_base = std::collections::HashSet::new();
    for (index, panel) in spec.panels.iter().enumerate() {
        let Some(cell) = layout.cells.get(index).copied() else {
            continue;
        };
        if panel.overlay.is_some() && with_base.contains(&cell) {
            continue;
        }
        if panel.overlay.is_none() {
            with_base.insert(cell);
        }
        if panel.title_visible && !panel.title.is_empty() {
            let band = measure(
                &panel.title,
                &panel.title_font,
                spec.graph_text().base_size(TextRole::PanelTitle),
                width,
            )?;
            let entry = bands.entry(cell).or_insert(0);
            *entry = (*entry).max(band);
        }
    }
    Ok(bands)
}

/// The geometry of a graph with stored frames (#394): where the cells are, and
/// the bands each column and row keeps around its frame. **One copy**, read by
/// [`figure_layout`] (sizes) and by [`draw_on_with_texts`] (drawing).
///
/// The frames of a column share their left and right edges, those of a row
/// their top and bottom edges: the bands of a column are the largest left and
/// right bands of its cells, those of a row the largest top (title included)
/// and bottom ones. A cell asking for less than its column or row keeps
/// the difference empty. Rows and columns without a cell keep the margin.
struct ExplicitGrid {
    /// Width of each column's frame, in points.
    frame_widths: Vec<f64>,
    /// Height of each row's frame, in points.
    frame_heights: Vec<f64>,
    /// `(left, right)` bands of each column.
    column_gutters: Vec<(u32, u32)>,
    /// `(top, bottom)` bands of each row, panel title included in `top`.
    row_gutters: Vec<(u32, u32)>,
    /// The gutters of each cell, by cell index.
    cells: std::collections::HashMap<usize, Gutters>,
    /// Width of the figure the panel titles were measured at.
    width: u32,
    /// Height of the graph title band, above the rows.
    title_band: u32,
    /// True if the figure is [`Placement::fixed`] and something asks for more
    /// than the reserve (an axis beyond the one per side, a title, a value of
    /// Left or Top too small for the axes and title): the image grows anyway.
    overflow: bool,
    /// Smallest Left the axes of the first column allow, in points.
    min_left: u32,
    /// Smallest Top the axes of the first row and the graph title allow.
    min_top: u32,
    /// Empty space kept outside the outer cells (#505), `[left, top, right,
    /// bottom]`, already part of the outer gutters.
    slack: [u32; 4],
}

/// How the figure is placed around its frames (#405): the "Fixed" figure size
/// and the position of the first frame, from the spec.
#[derive(Debug, Clone, Copy, Default)]
struct Placement {
    /// "Figure size = Fixed": the bands of four axes are reserved.
    fixed: bool,
    /// Left edge of the image to the frame of column 0, in points; `None` =
    /// Auto.
    left: Option<u32>,
    /// Top edge of the image (title band included) to the frame of row 0.
    top: Option<u32>,
}

impl Placement {
    fn of(spec: &PlotSpec) -> Self {
        Self {
            fixed: spec.fixed_figure,
            left: spec.sanitized_figure_left().map(|v| v.round() as u32),
            top: spec.sanitized_figure_top().map(|v| v.round() as u32),
        }
    }
}

/// The height of the graph title band of a figure of the given width.
type MeasureTitle<'a, E> = dyn FnMut(u32) -> Result<u32, E> + 'a;

impl ExplicitGrid {
    /// `width`: the width of the figure when the caller imposes one (the
    /// backend being drawn on), otherwise the sum of the columns.
    #[allow(clippy::too_many_arguments)]
    fn build<E>(
        spec: &PlotSpec,
        layout: &Layout,
        plans: &std::collections::HashMap<usize, CellPlan>,
        frames: (Vec<f64>, Vec<f64>),
        edges: &[(u32, u32)],
        width: Option<u32>,
        measure: &mut MeasureBand<'_, E>,
        measure_title: &mut MeasureTitle<'_, E>,
    ) -> Result<Self, E> {
        let (frame_widths, frame_heights) = frames;
        let place = Placement::of(spec);
        let (reserve_left, reserve_bottom) = CellPlan::reserve_of(spec.graph_text());
        let reserve_x = MARGIN + reserve_left;
        let reserve_y = MARGIN + reserve_bottom;
        let mut overflow = false;
        // Horizontally first: the width of the figure sets the width of the
        // title boxes, hence the height of the panel title bands.
        let mut column_gutters = vec![(MARGIN, MARGIN); layout.columns];
        let mut seen_column = vec![false; layout.columns];
        for (&cell, plan) in plans {
            let column = cell % layout.columns;
            let gutters = plan.gutters(0);
            let slot = &mut column_gutters[column];
            *slot = if std::mem::replace(&mut seen_column[column], true) {
                (slot.0.max(gutters.left), slot.1.max(gutters.right))
            } else {
                (gutters.left, gutters.right)
            };
        }
        // The edge numbers of the horizontal axes must fit (#529, A5).
        for (slot, edge) in column_gutters.iter_mut().zip(edges) {
            *slot = (slot.0.max(edge.0), slot.1.max(edge.1));
        }
        let min_left = column_gutters.first().map_or(MARGIN, |g| g.0);
        for (column, slot) in column_gutters.iter_mut().enumerate() {
            // The floor of a side: the position the user asked for, which
            // replaces the reserve, or the reserve of one axis (Fixed).
            let left_floor = match (column, place.left) {
                (0, Some(left)) => left,
                _ if place.fixed => reserve_x,
                _ => 0,
            };
            let right_floor = if place.fixed { reserve_x } else { 0 };
            overflow |= place.fixed && (slot.0 > left_floor || slot.1 > right_floor);
            *slot = (slot.0.max(left_floor), slot.1.max(right_floor));
        }
        // #505: the empty space the page keeps around the grid is part of the
        // outer gutters, after the floors: the frames do not move for it.
        let slack = spec.sanitized_grid_slack().unwrap_or_default();
        let slack = [slack.left, slack.top, slack.right, slack.bottom].map(|v| v.round() as u32);
        if let Some(first) = column_gutters.first_mut() {
            first.0 += slack[0];
        }
        if let Some(last) = column_gutters.last_mut() {
            last.1 += slack[2];
        }
        let width = width.unwrap_or_else(|| {
            frame_widths
                .iter()
                .zip(&column_gutters)
                .map(|(frame, (left, right))| frame + f64::from(*left) + f64::from(*right))
                .sum::<f64>()
                .round() as u32
        });
        let title_band = measure_title(width)?;
        let bands = panel_bands(spec, layout, width, measure)?;
        let mut row_gutters = vec![(MARGIN, MARGIN); layout.rows];
        let mut seen_row = vec![false; layout.rows];
        let mut cells = std::collections::HashMap::new();
        let mut natural_top = vec![MARGIN; layout.rows];
        for (&cell, plan) in plans {
            let row = cell / layout.columns;
            let gutters = plan.gutters(bands.get(&cell).copied().unwrap_or(0));
            let slot = &mut row_gutters[row];
            let top = gutters.top + gutters.band;
            natural_top[row] = natural_top[row].max(top);
            // A graph title is never part of the reserve; neither is a panel
            // title (F2).
            let top = if place.fixed && !(row == 0 && place.top.is_some()) {
                overflow |= gutters.top > reserve_y || gutters.band > 0;
                gutters.top.max(reserve_y) + gutters.band
            } else {
                top
            };
            let bottom = if place.fixed {
                overflow |= gutters.bottom > reserve_y;
                gutters.bottom.max(reserve_y)
            } else {
                gutters.bottom
            };
            *slot = if std::mem::replace(&mut seen_row[row], true) {
                (slot.0.max(top), slot.1.max(bottom))
            } else {
                (top, bottom)
            };
            cells.insert(cell, gutters);
        }
        for (row, slot) in row_gutters.iter_mut().enumerate() {
            if place.fixed && !seen_row[row] {
                *slot = (reserve_y, reserve_y);
            }
            if row == 0 {
                if let Some(wanted) = place.top {
                    overflow |= place.fixed && title_band + natural_top[0] > wanted;
                    slot.0 = slot.0.max(wanted.saturating_sub(title_band));
                } else if place.fixed && title_band > 0 {
                    overflow = true;
                }
            }
        }
        let min_top = title_band + natural_top.first().copied().unwrap_or(MARGIN);
        if let Some(first) = row_gutters.first_mut() {
            first.0 += slack[1];
        }
        if let Some(last) = row_gutters.last_mut() {
            last.1 += slack[3];
        }
        Ok(Self {
            frame_widths,
            frame_heights,
            column_gutters,
            row_gutters,
            cells,
            width,
            title_band,
            overflow,
            min_left,
            min_top,
            slack,
        })
    }

    /// Outer width of each column: frame plus bands, in points.
    fn outer_widths(&self) -> Vec<f64> {
        self.frame_widths
            .iter()
            .zip(&self.column_gutters)
            .map(|(frame, (left, right))| frame + f64::from(*left) + f64::from(*right))
            .collect()
    }

    /// Outer height of each row: frame plus bands, in points.
    fn outer_heights(&self) -> Vec<f64> {
        self.frame_heights
            .iter()
            .zip(&self.row_gutters)
            .map(|(frame, (top, bottom))| frame + f64::from(*top) + f64::from(*bottom))
            .collect()
    }

    /// What a cell must leave empty around its chart beyond its own bands, to
    /// line its frame up with those of its column and row. `top` is measured
    /// from the top edge of the cell **including** the panel title band the
    /// layer takes off itself.
    fn padding(&self, cell: usize, columns: usize) -> Padding {
        let own = self.cells.get(&cell).copied().unwrap_or_default();
        let (left, right) = self.column_gutters[cell % columns];
        let (top, bottom) = self.row_gutters[cell / columns];
        Padding {
            left: left.saturating_sub(own.left),
            top: top.saturating_sub(own.top),
            right: right.saturating_sub(own.right),
            bottom: bottom.saturating_sub(own.bottom),
        }
    }
}

/// Space a cell leaves around its chart to line its frame up (see
/// [`ExplicitGrid::padding`]); all zero in a legacy graph.
#[derive(Debug, Clone, Copy, Default)]
struct Padding {
    left: u32,
    /// From the top edge of the cell, panel title band included.
    top: u32,
    right: u32,
    bottom: u32,
}

/// One cell of a [`FreeLayout`], in the coordinates the frames are stored in.
#[derive(Debug, Clone, Copy)]
struct FreeCell {
    /// Index of the base layer of the cell: its key in [`Layout::cells`].
    key: usize,
    row: usize,
    column: usize,
    /// Outer rectangle (frame, own gutters, panel title band): `(x, y, width,
    /// height)`.
    outer: (f64, f64, f64, f64),
    /// The gutters of the cell, raised to the reserve of one axis when the
    /// figure is Fixed; `band` is the panel title band.
    gutters: Gutters,
    /// What the layer must leave empty to reach `gutters` (Fixed only).
    padding: Padding,
}

/// A cell of a [`FreeLayout`] placed in pixels, relative to the area under the
/// graph title band.
#[derive(Debug, Clone, Copy)]
struct PlacedCell {
    key: usize,
    row: usize,
    column: usize,
    /// `(x, y, width, height)` of the outer rectangle.
    outer: (u32, u32, u32, u32),
    /// `(x, y, width, height)` of the frame (plot area).
    frame: (u32, u32, u32, u32),
    padding: Padding,
}

/// The geometry of a graph in free placement (#398): each cell is its stored
/// frame plus its **own** gutters, nothing is aligned, and the image is the
/// bounding box of the outer rectangles under the graph title band. **One
/// copy**, read by [`figure_layout`] and by [`draw_on_with_texts`], like
/// [`ExplicitGrid`]. Every outer edge is rounded once, in [`FreeLayout::place`].
struct FreeLayout {
    cells: Vec<FreeCell>,
    /// Stored coordinates of the top-left corner of the bounding box.
    origin: (f64, f64),
    /// Width and height of the bounding box, in points.
    extent: (f64, f64),
    /// Height of the graph title band, above the cells.
    title_band: u32,
    overflow: bool,
}

/// The cells of a graph in free placement: every layer is keyed by the index
/// of the base layer of its `(row, column)` (its first ordinary layer, or its
/// first layer when only overlays are left). Never `row * columns + column`:
/// beyond [`MAX_CELLS`] that product means nothing.
fn free_layout_of(spec: &PlotSpec) -> Layout {
    Layout {
        rows: spec.rows(),
        columns: spec.columns(),
        cells: spec.cell_bases(),
    }
}

impl FreeLayout {
    /// `width`: the width of the figure when the caller imposes one (the
    /// backend being drawn on), otherwise the width of the bounding box.
    fn build<E>(
        spec: &PlotSpec,
        layout: &Layout,
        plans: &std::collections::HashMap<usize, CellPlan>,
        width: Option<u32>,
        measure: &mut MeasureBand<'_, E>,
        measure_title: &mut MeasureTitle<'_, E>,
    ) -> Result<Self, E> {
        let fixed = spec.fixed_figure;
        let (reserve_left, reserve_bottom) = CellPlan::reserve_of(spec.graph_text());
        let reserve_x = MARGIN + reserve_left;
        let reserve_y = MARGIN + reserve_bottom;
        let keys: Vec<usize> = layout
            .cells
            .iter()
            .enumerate()
            .filter(|(index, key)| index == *key)
            .map(|(_, key)| *key)
            .collect();
        let mut overflow = false;
        // Horizontally first: the width of the figure sets the width of the
        // title boxes, hence the height of the panel title bands.
        let mut cells: Vec<FreeCell> = Vec::with_capacity(keys.len());
        let (mut x_min, mut x_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for &key in &keys {
            let panel = &spec.panels[key];
            let own = plans.get(&key).copied().unwrap_or_default().gutters(0);
            let mut gutters = own;
            if fixed {
                overflow |= own.left > reserve_x || own.right > reserve_x;
                gutters.left = own.left.max(reserve_x);
                gutters.right = own.right.max(reserve_x);
            }
            let frame = panel.sanitized_free_frame();
            let x0 = frame.left - f64::from(gutters.left);
            let x1 = frame.left + frame.width + f64::from(gutters.right);
            x_min = x_min.min(x0);
            x_max = x_max.max(x1);
            cells.push(FreeCell {
                key,
                row: panel.row,
                column: panel.column,
                outer: (x0, 0.0, x1 - x0, 0.0),
                gutters,
                padding: Padding {
                    left: gutters.left - own.left,
                    right: gutters.right - own.right,
                    ..Padding::default()
                },
            });
        }
        // #426: the page is the minimum figure; content leaving it grows it.
        let page = spec.sanitized_free_page();
        if let Some(page) = page {
            x_min = x_min.min(page.left);
            x_max = x_max.max(page.left + page.width);
        }
        let width = width.unwrap_or_else(|| (x_max - x_min).round() as u32);
        let title_band = measure_title(width)?;
        let bands = panel_bands(spec, layout, width, measure)?;
        let (mut y_min, mut y_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for cell in &mut cells {
            let frame = spec.panels[cell.key].sanitized_free_frame();
            let own = plans
                .get(&cell.key)
                .copied()
                .unwrap_or_default()
                .gutters(bands.get(&cell.key).copied().unwrap_or(0));
            // A graph title is never part of the reserve; neither is a panel
            // title.
            overflow |= fixed && (own.top > reserve_y || own.bottom > reserve_y || own.band > 0);
            let mut gutters = cell.gutters;
            gutters.top = if fixed {
                own.top.max(reserve_y)
            } else {
                own.top
            };
            gutters.bottom = if fixed {
                own.bottom.max(reserve_y)
            } else {
                own.bottom
            };
            gutters.band = own.band;
            let y0 = frame.top - f64::from(gutters.top) - f64::from(gutters.band);
            let y1 = frame.top + frame.height + f64::from(gutters.bottom);
            y_min = y_min.min(y0);
            y_max = y_max.max(y1);
            cell.outer.1 = y0;
            cell.outer.3 = y1 - y0;
            cell.padding.top = gutters.band + gutters.top - own.top;
            cell.padding.bottom = gutters.bottom - own.bottom;
            cell.gutters = gutters;
        }
        if let Some(page) = page {
            y_min = y_min.min(page.top);
            y_max = y_max.max(page.top + page.height);
        }
        overflow |= fixed && title_band > 0;
        Ok(Self {
            cells,
            origin: (x_min, y_min),
            extent: ((x_max - x_min).max(0.0), (y_max - y_min).max(0.0)),
            title_band,
            overflow,
        })
    }

    /// The natural size of the area under the title band, in pixels.
    fn natural_size(&self) -> (u32, u32) {
        (self.extent.0.round() as u32, self.extent.1.round() as u32)
    }

    /// The cells in pixels, relative to an area `total` pixels large (the
    /// natural size for the figure itself). Each outer edge is rounded once;
    /// a backend whose size differs scales the cells, as [`fit_breaks`] does.
    fn place(&self, total: (u32, u32)) -> Vec<PlacedCell> {
        let natural = self.natural_size();
        let scale = |total: u32, natural: u32, extent: f64| {
            if total == natural || extent <= 0.0 {
                1.0
            } else {
                f64::from(total) / extent
            }
        };
        let (sx, sy) = (
            scale(total.0, natural.0, self.extent.0),
            scale(total.1, natural.1, self.extent.1),
        );
        let edge = |value: f64, scale: f64, total: u32| -> u32 {
            ((value * scale).round().max(0.0) as u32).min(total)
        };
        self.cells
            .iter()
            .map(|cell| {
                let x0 = edge(cell.outer.0 - self.origin.0, sx, total.0);
                let x1 = edge(cell.outer.0 + cell.outer.2 - self.origin.0, sx, total.0);
                let y0 = edge(cell.outer.1 - self.origin.1, sy, total.1);
                let y1 = edge(cell.outer.1 + cell.outer.3 - self.origin.1, sy, total.1);
                let g = cell.gutters;
                let (w, h) = (x1 - x0, y1 - y0);
                let frame = (
                    x0 + g.left,
                    y0 + g.band + g.top,
                    w.saturating_sub(g.left + g.right),
                    h.saturating_sub(g.band + g.top + g.bottom),
                );
                PlacedCell {
                    key: cell.key,
                    row: cell.row,
                    column: cell.column,
                    outer: (x0, y0, w, h),
                    frame,
                    padding: cell.padding,
                }
            })
            .collect()
    }
}

/// The size of a figure and where its cells and frames are: **the single
/// place** where the frames, the axis bands, the title band and the page meet
/// (#394). The screen (`paint_scaled`), the three exports, the figure copy, the
/// `pyst` export, the PNG resolution labels and the "contain" ratio of the
/// window all read it, so the figure has the same size everywhere.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureLayout {
    /// Width and height of the figure in points (= SVG units = PDF points =
    /// PNG pixels at x1).
    pub size: (u32, u32),
    /// Height of the title band, inside `size`; `0` without a visible title.
    pub title_band: u32,
    /// Outer column breakpoints, from `0` to `size.0`: `columns + 1` of them.
    /// A column runs from one to the next, axis bands included.
    pub column_breaks: Vec<u32>,
    /// Outer row breakpoints under the title band, from `0` to `size.1 -
    /// title_band`: `rows + 1` of them.
    pub row_breaks: Vec<u32>,
    /// `(left, right)` bands of each column, around its frames; empty for a
    /// legacy graph (nothing stored: no frame to place).
    pub column_gutters: Vec<(u32, u32)>,
    /// `(top, bottom)` bands of each row (top: margin, top axis and panel
    /// title), empty for a legacy graph.
    pub row_gutters: Vec<(u32, u32)>,
    /// Width of the frame of each column in points: the stored one
    /// (sanitized) or, for a legacy graph, the one it is drawn with
    /// ([`legacy_frames`]; empty beyond [`MAX_CELLS`]). What the size fields
    /// of Graph Properties show.
    pub frame_widths: Vec<f64>,
    /// Height of the frame of each row in points, same rule.
    pub frame_heights: Vec<f64>,
    /// True if the figure is "Fixed" ([`PlotSpec::fixed_figure`]) and the
    /// image is nevertheless larger than the reserve of four axes: an axis
    /// beyond the one per side, a title, or a Left / Top too small (#405). The
    /// frame has not moved; Graph Properties and the status bar say so.
    pub fixed_overflow: bool,
    /// Smallest Left the axes of the first column allow, in points (#405):
    /// below it, the value is raised to it. `0` for a legacy graph.
    pub min_left: u32,
    /// Smallest Top the first row's axes and the graph title allow, in
    /// points (#405). `0` for a legacy graph.
    pub min_top: u32,
    /// How the cells are placed (#398). In [`LayerPlacement::Free`] the grid
    /// vectors above (`column_breaks`, `row_breaks`, the gutters, the frame
    /// sizes) are empty and the cells are in `free_cells`.
    pub placement: LayerPlacement,
    /// The cells of a free figure, one per `(row, column)`, **back to front**:
    /// the order they are drawn in (ascending stacking key, ties by base layer
    /// index), so the last one is the front-most (#398); empty on the grid.
    pub free_cells: Vec<FreeCellRect>,
    /// Stored coordinates of the top-left corner of the image, below the
    /// title band, in points (free placement; `(0, 0)` on the grid). A stored
    /// `left` is `left - free_origin.0` from the image edge.
    pub free_origin: (f64, f64),
    /// Empty space between the outer cells of a regular grid and the edge of
    /// the image (#505), in points `[left, top, right, bottom]`; all zero
    /// without any, in free placement and for a legacy graph. It is **part of**
    /// `column_gutters` / `row_gutters` and of the outer cells of
    /// [`FigureLayout::cell_rect`]: [`FigureLayout::grid_outline`] is the grid
    /// without it.
    pub grid_slack: [u32; 4],
}

/// A cell of a free figure (#398) in figure coordinates, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeCellRect {
    /// Index of the base layer of the cell in [`PlotSpec::panels`].
    pub base: usize,
    /// Grid identity of the cell.
    pub row: usize,
    /// Grid identity of the cell.
    pub column: usize,
    /// Outer rectangle `(x, y, width, height)`: frame, bands and panel title,
    /// the graph title band included in `y`.
    pub outer: (u32, u32, u32, u32),
    /// The frame (plot area) `(x, y, width, height)`.
    pub frame: (u32, u32, u32, u32),
}

impl FigureLayout {
    /// True if the graph stores its frames (grid) or its cell frames (free);
    /// false for a legacy graph.
    pub fn is_explicit(&self) -> bool {
        self.placement == LayerPlacement::Free || !self.column_gutters.is_empty()
    }

    /// The image area under the title band in stored page coordinates, i.e.
    /// the figure as the page the Page Layout Mode draws (#426). `None` on
    /// the grid.
    pub fn free_page_rect(&self) -> Option<FreePage> {
        (self.placement == LayerPlacement::Free).then(|| FreePage {
            left: self.free_origin.0,
            top: self.free_origin.1,
            width: f64::from(self.size.0),
            height: f64::from(self.size.1.saturating_sub(self.title_band)),
        })
    }

    /// The free cell with this grid identity (free placement only).
    fn free_cell(&self, row: usize, column: usize) -> Option<&FreeCellRect> {
        self.free_cells
            .iter()
            .find(|cell| cell.row == row && cell.column == column)
    }

    /// The size the figure would have with these frame sizes and the bands it
    /// has now, in points: what Graph Properties shows while a size is being
    /// typed, before it is applied. A legacy layout has no band to keep apart,
    /// its own size comes back.
    pub fn size_with_frames(&self, widths: &[f64], heights: &[f64]) -> (f64, f64) {
        if !self.is_explicit() || self.placement == LayerPlacement::Free {
            return (f64::from(self.size.0), f64::from(self.size.1));
        }
        let bands = |gutters: &[(u32, u32)]| -> f64 {
            gutters
                .iter()
                .map(|(before, after)| f64::from(*before + *after))
                .sum()
        };
        (
            widths.iter().sum::<f64>() + bands(&self.column_gutters),
            heights.iter().sum::<f64>() + bands(&self.row_gutters) + f64::from(self.title_band),
        )
    }

    /// The rectangle of grid cell `(row, column)` in figure coordinates:
    /// `(x, y, width, height)`, the title band included in `y`. The **outer**
    /// cell: the frame and its bands.
    pub fn cell_rect(&self, row: usize, column: usize) -> Option<(u32, u32, u32, u32)> {
        if self.placement == LayerPlacement::Free {
            return self.free_cell(row, column).map(|cell| cell.outer);
        }
        let (x0, x1) = (
            *self.column_breaks.get(column)?,
            *self.column_breaks.get(column + 1)?,
        );
        let (y0, y1) = (*self.row_breaks.get(row)?, *self.row_breaks.get(row + 1)?);
        Some((x0, y0 + self.title_band, x1 - x0, y1 - y0))
    }

    /// The rectangle the grid occupies without its [`FigureLayout::grid_slack`]:
    /// `(left, top, right, bottom)` in figure coordinates, the title band
    /// included in `top` and `bottom` (#505). The whole image when there is no
    /// slack. `None` for a layout without a grid.
    pub fn grid_outline(&self) -> Option<(u32, u32, u32, u32)> {
        let band = self.title_band;
        let [left, top, right, bottom] = self.grid_slack;
        Some((
            self.column_breaks.first()? + left,
            self.row_breaks.first()? + band + top,
            self.column_breaks.last()?.saturating_sub(right),
            self.row_breaks
                .last()?
                .saturating_add(band)
                .saturating_sub(bottom),
        ))
    }

    /// The frame (plot area) shared by the cells of `(row, column)`, in figure
    /// coordinates: `(x, y, width, height)`. `None` for a legacy graph or a
    /// cell outside the grid. The frames of a column share `x` and `width`,
    /// those of a row `y` and `height`.
    pub fn frame_rect(&self, row: usize, column: usize) -> Option<(u32, u32, u32, u32)> {
        if self.placement == LayerPlacement::Free {
            return self.free_cell(row, column).map(|cell| cell.frame);
        }
        let (x, y, width, height) = self.cell_rect(row, column)?;
        let (left, right) = *self.column_gutters.get(column)?;
        let (top, bottom) = *self.row_gutters.get(row)?;
        Some((
            x + left,
            y + top,
            width.saturating_sub(left + right),
            height.saturating_sub(top + bottom),
        ))
    }
}

/// The layout of the figure of `spec`, the titles measured on `probe`: any
/// drawing area of the backend that will draw it (its size does not matter,
/// only its text measurement does, Typst included — invariant 4).
pub fn figure_layout<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
) -> Result<FigureLayout, DrawingAreaErrorKind<DB::ErrorType>> {
    if spec.layer_placement == LayerPlacement::Free {
        let layout = free_layout_of(spec);
        let (plans, _, _) = cell_plans(spec, &layout, probe)?;
        let free = FreeLayout::build(
            spec,
            &layout,
            &plans,
            None,
            &mut |text, font, size, width| {
                text_band(probe, text, font, size, spec.graph_text(), width)
            },
            &mut |width| graph_title_band(spec, probe, width),
        )?;
        let natural = free.natural_size();
        let band = free.title_band;
        let mut placed = free.place(natural);
        // Back to front, the order cells are drawn in (#398).
        placed.sort_by_key(|cell| {
            let stack = spec
                .panels
                .get(cell.key)
                .and_then(|p| p.free_frame)
                .map_or(0, |frame| frame.stack);
            (stack, cell.key)
        });
        let free_cells = placed
            .iter()
            .map(|cell| FreeCellRect {
                base: cell.key,
                row: cell.row,
                column: cell.column,
                outer: (
                    cell.outer.0,
                    cell.outer.1 + band,
                    cell.outer.2,
                    cell.outer.3,
                ),
                frame: (
                    cell.frame.0,
                    cell.frame.1 + band,
                    cell.frame.2,
                    cell.frame.3,
                ),
            })
            .collect();
        return Ok(FigureLayout {
            size: (natural.0, natural.1.saturating_add(band)),
            title_band: band,
            column_breaks: Vec::new(),
            row_breaks: Vec::new(),
            column_gutters: Vec::new(),
            row_gutters: Vec::new(),
            frame_widths: Vec::new(),
            frame_heights: Vec::new(),
            fixed_overflow: free.overflow,
            min_left: 0,
            min_top: 0,
            placement: LayerPlacement::Free,
            free_cells,
            free_origin: free.origin,
            grid_slack: [0; 4],
        });
    }
    let layout = grid_of(spec, spec.panels.len());
    let Some(frames) = explicit_frames(spec) else {
        // Legacy: 480 x 360 pt, the title band inside.
        let band = graph_title_band(spec, probe, DEFAULT_FIGURE_SIZE.0)?;
        let (frame_widths, frame_heights) = drawn_legacy_frames(spec, probe)?.unwrap_or_default();
        return Ok(FigureLayout {
            size: DEFAULT_FIGURE_SIZE,
            title_band: band,
            column_breaks: fit_breaks(None, layout.columns, DEFAULT_FIGURE_SIZE.0),
            row_breaks: fit_breaks(
                None,
                layout.rows,
                DEFAULT_FIGURE_SIZE.1.saturating_sub(band),
            ),
            column_gutters: Vec::new(),
            row_gutters: Vec::new(),
            frame_widths,
            frame_heights,
            fixed_overflow: false,
            min_left: 0,
            min_top: 0,
            placement: LayerPlacement::Grid,
            free_cells: Vec::new(),
            free_origin: (0.0, 0.0),
            grid_slack: [0; 4],
        });
    };
    let (plans, _, _) = cell_plans(spec, &layout, probe)?;
    let edges = edge_reserves(spec, &layout, &frames.0, probe);
    let grid = ExplicitGrid::build(
        spec,
        &layout,
        &plans,
        frames,
        &edges,
        None,
        &mut |text, font, size, width| text_band(probe, text, font, size, spec.graph_text(), width),
        &mut |width| graph_title_band(spec, probe, width),
    )?;
    let band = grid.title_band;
    let area_height = grid.outer_heights().iter().sum::<f64>().round() as u32;
    Ok(FigureLayout {
        size: (grid.width, area_height.saturating_add(band)),
        title_band: band,
        column_breaks: fit_breaks(Some(&grid.outer_widths()), layout.columns, grid.width),
        row_breaks: fit_breaks(Some(&grid.outer_heights()), layout.rows, area_height),
        column_gutters: grid.column_gutters,
        row_gutters: grid.row_gutters,
        frame_widths: grid.frame_widths,
        frame_heights: grid.frame_heights,
        fixed_overflow: grid.overflow,
        min_left: grid.min_left,
        min_top: grid.min_top,
        placement: LayerPlacement::Grid,
        free_cells: Vec::new(),
        free_origin: (0.0, 0.0),
        grid_slack: grid.slack,
    })
}

/// The free frames a graph on the **grid** would keep if it went to free
/// placement (#398): one entry per panel in spec order, `None` for an
/// overlaid layer (it uses its base's). Each frame sits where the grid draws it
/// now (position from [`FigureLayout::frame_rect`], title band taken off the
/// top) and has the width and height of the stored grid frames, so the figure
/// does not change. `None` if the graph is already free, legacy (its frames
/// are fixed first, [`legacy_frames`]) or has a grid abandoned for
/// [`MAX_CELLS`].
pub fn free_frames_from_grid<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
) -> Result<Option<Vec<Option<FreeFrame>>>, DrawingAreaErrorKind<DB::ErrorType>> {
    if spec.layer_placement == LayerPlacement::Free {
        return Ok(None);
    }
    let (Some(widths), Some(heights)) = (
        spec.sanitized_frame_widths(),
        spec.sanitized_frame_heights(),
    ) else {
        return Ok(None);
    };
    if !declared_grid(spec) {
        return Ok(None);
    }
    let layout = figure_layout(spec, probe)?;
    let mut frames = Vec::with_capacity(spec.panels.len());
    for panel in spec.panels.iter() {
        if panel.overlay.is_some() {
            frames.push(None);
            continue;
        }
        let (Some((x, y, _, _)), Some(&width), Some(&height)) = (
            layout.frame_rect(panel.row, panel.column),
            widths.get(panel.column),
            heights.get(panel.row),
        ) else {
            return Ok(None);
        };
        frames.push(Some(FreeFrame {
            left: f64::from(x),
            top: f64::from(y.saturating_sub(layout.title_band)),
            width,
            height,
            stack: 0,
        }));
    }
    Ok(Some(frames))
}

/// The new frame of each cell moved by an arrangement: `(base layer, frame)`.
pub type CellFrames = Vec<(usize, FreeFrame)>;

/// The axis along which layers are distributed (#398, L4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistributeAxis {
    /// Left to right: only the lefts change.
    Horizontal,
    /// Top to bottom: only the tops change.
    Vertical,
}

/// The new frames of `targets` (base layers) of a **free** graph spread along
/// `axis` with equal gaps between their **outer** rectangles (frame plus axis
/// bands, #398, L4), measured like the export. The cells are ordered by outer
/// center (ties: base index); the first and the last stay put, and only the
/// coordinate along `axis` changes. A gap may be negative. Returns every cell
/// with its frame, in that order. `None` if the graph is not free, a target is
/// not a cell of it, or there are fewer than three distinct cells.
pub fn distribute_frames<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
    targets: &[usize],
    axis: DistributeAxis,
) -> Result<Option<CellFrames>, DrawingAreaErrorKind<DB::ErrorType>> {
    if spec.layer_placement != LayerPlacement::Free {
        return Ok(None);
    }
    let bases = spec.cell_bases();
    let mut cells: Vec<usize> = Vec::new();
    for panel in targets {
        let Some(&base) = bases.get(*panel) else {
            return Ok(None);
        };
        if !cells.contains(&base) {
            cells.push(base);
        }
    }
    if cells.len() < 3 {
        return Ok(None);
    }
    let layout = figure_layout(spec, probe)?;
    // `(base, start, size)` of each outer rectangle along the axis.
    let mut spans: Vec<(usize, f64, f64)> = Vec::with_capacity(cells.len());
    for &base in &cells {
        let Some(cell) = layout.free_cells.iter().find(|cell| cell.base == base) else {
            return Ok(None);
        };
        let (x, y, w, h) = cell.outer;
        let (start, size) = match axis {
            DistributeAxis::Horizontal => (f64::from(x), f64::from(w)),
            DistributeAxis::Vertical => (f64::from(y), f64::from(h)),
        };
        spans.push((base, start, size));
    }
    spans.sort_by(|a, b| {
        (a.1 + a.2 / 2.0)
            .total_cmp(&(b.1 + b.2 / 2.0))
            .then(a.0.cmp(&b.0))
    });
    let first = spans[0];
    let last = spans[spans.len() - 1];
    let sizes: f64 = spans.iter().map(|span| span.2).sum();
    let gap = (last.1 + last.2 - first.1 - sizes) / (spans.len() - 1) as f64;
    let mut at = first.1;
    let mut out = Vec::with_capacity(spans.len());
    for (base, start, size) in spans {
        let mut frame = spec.panels[base].sanitized_free_frame();
        let shift = at - start;
        match axis {
            DistributeAxis::Horizontal => frame.left += shift,
            DistributeAxis::Vertical => frame.top += shift,
        }
        out.push((base, frame));
        at += size + gap;
    }
    Ok(Some(out))
}

/// The side of the image whose total size is set (#407).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeAxis {
    /// The width of the image.
    Width,
    /// The height of the image, graph title band included.
    Height,
}

/// The frames a figure fit gives back, to write into the spec
/// ([`FittedFigure::apply_to`]).
#[derive(Debug, Clone, PartialEq)]
pub enum FittedFrames {
    /// Frame width of each column and frame height of each row (the axis not
    /// fitted comes back unchanged).
    Grid {
        /// Frame width of each column, in points.
        widths: Vec<f64>,
        /// Frame height of each row, in points.
        heights: Vec<f64>,
    },
    /// The new frame of each cell of a free graph, `(base layer, frame)`.
    Free(CellFrames),
}

/// The result of [`fit_figure_size`] (#407).
#[derive(Debug, Clone, PartialEq)]
pub struct FittedFigure {
    /// The frames that give the image the (possibly adjusted) size.
    pub frames: FittedFrames,
    /// The smallest and the largest size the image can take along the axis, in
    /// points, with the bands and the proportions as they are now.
    pub range: (f64, f64),
    /// True if the target was outside `range`: the frames are those of the
    /// nearest end (raised to the minimum, or lowered to the maximum).
    pub raised: bool,
    /// The new page of a Free graph that has one (#426); `None` everywhere
    /// else. [`FittedFigure::apply_to`] writes it.
    pub page: Option<FreePage>,
}

impl FittedFigure {
    /// Writes the fitted frames (and page) into `spec`.
    pub fn apply_to(&self, spec: &mut PlotSpec) {
        if let Some(page) = self.page {
            spec.free_page = Some(page);
        }
        match &self.frames {
            FittedFrames::Grid { widths, heights } => {
                spec.frame_widths = widths.clone();
                spec.frame_heights = heights.clone();
            }
            FittedFrames::Free(cells) => {
                for (base, frame) in cells {
                    if let Some(panel) = spec.panels.get_mut(*base) {
                        panel.free_frame = Some(*frame);
                    }
                }
            }
        }
    }
}

/// How many samples [`fit_free_axis`] takes of the size as a function of the
/// scale, to find its range and the neighborhood of the target.
const FIT_SAMPLES: usize = 64;
/// Bisection steps inside the bracket of the target.
const FIT_STEPS: usize = 60;

/// The scales a list of frame sizes can take while every one stays in
/// `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]` and their sum within
/// [`stokesforge_plot::MAX_FIGURE_EXTENT`]: `(smallest, largest)`.
fn scale_bounds(sizes: &[f64]) -> Option<(f64, f64)> {
    let min = sizes.iter().copied().fold(f64::INFINITY, f64::min);
    let max = sizes.iter().copied().fold(0.0, f64::max);
    let sum: f64 = sizes.iter().sum();
    if sizes.is_empty() || min.is_nan() || min <= 0.0 || !sum.is_finite() {
        return None;
    }
    let low = MIN_FRAME_SIZE / min;
    let high = (MAX_FRAME_SIZE / max).min(stokesforge_plot::MAX_FIGURE_EXTENT / sum);
    Some((low.min(high), high))
}

/// One cell of a free graph along one axis: where its frame starts, its
/// length, and the bands before and after it (frame to outer edge).
#[derive(Debug, Clone, Copy)]
struct Span {
    pos: f64,
    len: f64,
    before: f64,
    after: f64,
}

/// The extent of the bounding box of the outer rectangles when every `pos`
/// and `len` is scaled by `scale` about `origin` and the bands stay.
fn scaled_extent(spans: &[Span], origin: f64, scale: f64) -> f64 {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for span in spans {
        let start = origin + scale * (span.pos - origin);
        low = low.min(start - span.before);
        high = high.max(start + scale * span.len + span.after);
    }
    (high - low).max(0.0)
}

/// The new total size of a figure along `axis`, the frames changing in
/// proportion and the bands (axes, titles, Fixed reserve, Left and Top) staying
/// as they are now (#407). The frames of a grid all take the same factor on
/// that axis; so do the sizes and the positions of a free graph, about the
/// top-left corner of its frames.
///
/// The size can reach `range` (the smallest frame at [`MIN_FRAME_SIZE`], the
/// largest at [`MAX_FRAME_SIZE`], the sums within the figure bound and the free
/// positions within bounds); a `target_pt` outside it comes back adjusted to
/// the nearest end, with `raised` set. The image is whole points: the size is
/// reached to half a point. Fitting the width changes the width of the title
/// boxes, hence the bands of the other axis: **fit the width first and call
/// again for the height**, which measures the figure as it then is.
///
/// `None` for a legacy graph (its frames are fixed first, [`legacy_frames`]),
/// a target that is not finite, or a graph with nothing to scale.
pub fn fit_figure_size<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
    axis: SizeAxis,
    target_pt: f64,
) -> Result<Option<FittedFigure>, DrawingAreaErrorKind<DB::ErrorType>> {
    if !target_pt.is_finite() {
        return Ok(None);
    }
    let layout = figure_layout(spec, probe)?;
    if !layout.is_explicit() {
        return Ok(None);
    }
    if layout.placement == LayerPlacement::Free {
        if spec.sanitized_free_page().is_some() {
            return Ok(fit_free_page_axis(spec, &layout, axis, target_pt));
        }
        return Ok(fit_free_axis(spec, &layout, axis, target_pt));
    }
    let (sizes, bands) = match axis {
        SizeAxis::Width => (
            &layout.frame_widths,
            layout
                .column_gutters
                .iter()
                .map(|(a, b)| f64::from(*a + *b))
                .sum::<f64>(),
        ),
        SizeAxis::Height => (
            &layout.frame_heights,
            layout
                .row_gutters
                .iter()
                .map(|(a, b)| f64::from(*a + *b))
                .sum::<f64>()
                + f64::from(layout.title_band),
        ),
    };
    let Some((low, high)) = scale_bounds(sizes) else {
        return Ok(None);
    };
    let sum: f64 = sizes.iter().sum();
    let range = (bands + low * sum, bands + high * sum);
    let wanted = target_pt.clamp(range.0, range.1);
    let scale = ((wanted - bands) / sum).clamp(low, high);
    let scaled: Vec<f64> = sizes
        .iter()
        .map(|size| (size * scale).clamp(MIN_FRAME_SIZE, MAX_FRAME_SIZE))
        .collect();
    let (widths, heights) = match axis {
        SizeAxis::Width => (scaled, layout.frame_heights.clone()),
        SizeAxis::Height => (layout.frame_widths.clone(), scaled),
    };
    Ok(Some(FittedFigure {
        frames: FittedFrames::Grid { widths, heights },
        range,
        raised: wanted != target_pt,
        page: None,
    }))
}

/// The span of every cell of a free layout along `axis`: `(base layer, its
/// frame, span)`.
fn free_spans(
    spec: &PlotSpec,
    layout: &FigureLayout,
    axis: SizeAxis,
) -> Option<Vec<(usize, FreeFrame, Span)>> {
    layout
        .free_cells
        .iter()
        .map(|cell| {
            let frame = spec.panels.get(cell.base)?.sanitized_free_frame();
            let (outer, rect) = (cell.outer, cell.frame);
            let span = match axis {
                SizeAxis::Width => {
                    let before = rect.0.saturating_sub(outer.0);
                    Span {
                        pos: frame.left,
                        len: frame.width,
                        before: f64::from(before),
                        after: f64::from(outer.2.saturating_sub(rect.2).saturating_sub(before)),
                    }
                }
                SizeAxis::Height => {
                    let before = rect.1.saturating_sub(outer.1);
                    Span {
                        pos: frame.top,
                        len: frame.height,
                        before: f64::from(before),
                        after: f64::from(outer.3.saturating_sub(rect.3).saturating_sub(before)),
                    }
                }
            };
            Some((cell.base, frame, span))
        })
        .collect()
}

/// The size of the image of a free layout as the frames and bands add up, in
/// points **before** the whole-point rounding of [`FigureLayout::size`]:
/// `(width, height)` (#407). What a total field shows, so that a size typed and
/// reached reads back as typed.
pub fn free_extent(spec: &PlotSpec, layout: &FigureLayout) -> Option<(f64, f64)> {
    let page = spec.sanitized_free_page();
    let along = |axis| -> Option<f64> {
        let spans: Vec<Span> = free_spans(spec, layout, axis)?
            .into_iter()
            .map(|(_, _, span)| span)
            .collect();
        let origin = spans
            .iter()
            .map(|span| span.pos)
            .fold(f64::INFINITY, f64::min);
        let extra = match axis {
            SizeAxis::Width => 0.0,
            SizeAxis::Height => f64::from(layout.title_band),
        };
        if !origin.is_finite() {
            return None;
        }
        let Some(page) = page else {
            return Some(scaled_extent(&spans, origin, 1.0) + extra);
        };
        // The page is the minimum figure (#426): union with the boxes.
        let (mut low, mut high) = match axis {
            SizeAxis::Width => (page.left, page.left + page.width),
            SizeAxis::Height => (page.top, page.top + page.height),
        };
        for span in &spans {
            low = low.min(span.pos - span.before);
            high = high.max(span.pos + span.len + span.after);
        }
        Some((high - low).max(0.0) + extra)
    };
    Some((along(SizeAxis::Width)?, along(SizeAxis::Height)?))
}

/// [`fit_figure_size`] for a free graph **with a page** (#426): no search.
/// The new page extent along `axis` is the target (minus the title band for
/// the height), brought into `[MIN_FRAME_SIZE, MAX_FIGURE_EXTENT]`; the boxes
/// are mapped affinely from the current page (the image area as it is now) to
/// the new one ([`crate::free_gesture::scaled_to_page`]), their bands staying.
fn fit_free_page_axis(
    spec: &PlotSpec,
    layout: &FigureLayout,
    axis: SizeAxis,
    target_pt: f64,
) -> Option<FittedFigure> {
    let from = layout.free_page_rect()?;
    let extra = match axis {
        SizeAxis::Width => 0.0,
        SizeAxis::Height => f64::from(layout.title_band),
    };
    let range = (
        MIN_FRAME_SIZE + extra,
        stokesforge_plot::MAX_FIGURE_EXTENT + extra,
    );
    let wanted = target_pt.clamp(range.0, range.1);
    let mut to = from;
    match axis {
        SizeAxis::Width => to.width = wanted - extra,
        SizeAxis::Height => to.height = wanted - extra,
    }
    let boxes = crate::free_gesture::graph_boxes(spec, layout);
    Some(FittedFigure {
        frames: FittedFrames::Free(crate::free_gesture::scaled_to_page(&boxes, from, to)),
        range,
        raised: wanted != target_pt,
        page: Some(to),
    })
}

/// [`fit_figure_size`] for a free graph: the scale is found on the bounding
/// box of the outer rectangles, which is piecewise linear in it and not
/// necessarily monotone, so the size is sampled and the scale nearest to the
/// target is refined by bisection.
fn fit_free_axis(
    spec: &PlotSpec,
    layout: &FigureLayout,
    axis: SizeAxis,
    target_pt: f64,
) -> Option<FittedFigure> {
    struct Cell {
        base: usize,
        frame: FreeFrame,
        span: Span,
    }
    let cells: Vec<Cell> = free_spans(spec, layout, axis)?
        .into_iter()
        .map(|(base, frame, span)| Cell { base, frame, span })
        .collect();
    let spans: Vec<Span> = cells.iter().map(|cell| cell.span).collect();
    let lens: Vec<f64> = spans.iter().map(|span| span.len).collect();
    let (mut low, mut high) = scale_bounds(&lens)?;
    let origin = spans
        .iter()
        .map(|span| span.pos)
        .fold(f64::INFINITY, f64::min);
    // Positions stay within the bounds a frame is read with.
    let limit = stokesforge_plot::MAX_FIGURE_EXTENT / 2.0;
    for span in &spans {
        let from_origin = span.pos - origin;
        if from_origin > 0.0 {
            high = high.min((limit - origin) / from_origin);
        }
    }
    low = low.min(high);
    // The graph title band comes on top of the height of the cells.
    let extra = match axis {
        SizeAxis::Width => 0.0,
        SizeAxis::Height => f64::from(layout.title_band),
    };
    let size_at = |scale: f64| scaled_extent(&spans, origin, scale) + extra;
    let samples: Vec<(f64, f64)> = (0..=FIT_SAMPLES)
        .map(|i| {
            let scale = low + (high - low) * i as f64 / FIT_SAMPLES as f64;
            (scale, size_at(scale))
        })
        .filter(|(_, size)| *size <= stokesforge_plot::MAX_FIGURE_EXTENT + extra)
        .collect();
    let first = *samples.first()?;
    let (mut smallest, mut largest) = (first, first);
    for &sample in &samples {
        if sample.1 < smallest.1 {
            smallest = sample;
        }
        if sample.1 > largest.1 {
            largest = sample;
        }
    }
    let range = (smallest.1, largest.1);
    let wanted = target_pt.clamp(range.0, range.1);
    let scale = if wanted <= range.0 {
        smallest.0
    } else if wanted >= range.1 {
        largest.0
    } else {
        // The first bracket of the target, else the nearest sample.
        let bracket = samples
            .windows(2)
            .find(|pair| (pair[0].1 - wanted) * (pair[1].1 - wanted) <= 0.0);
        match bracket {
            Some(pair) => {
                let (mut a, mut b) = (pair[0], pair[1]);
                for _ in 0..FIT_STEPS {
                    let mid = (a.0 + b.0) / 2.0;
                    let at = (mid, size_at(mid));
                    if (a.1 - wanted) * (at.1 - wanted) <= 0.0 {
                        b = at;
                    } else {
                        a = at;
                    }
                }
                if (a.1 - wanted).abs() <= (b.1 - wanted).abs() {
                    a.0
                } else {
                    b.0
                }
            }
            None => {
                samples
                    .iter()
                    .min_by(|x, y| (x.1 - wanted).abs().total_cmp(&(y.1 - wanted).abs()))?
                    .0
            }
        }
    };
    let fitted = cells
        .iter()
        .map(|cell| {
            let mut frame = cell.frame;
            match axis {
                SizeAxis::Width => {
                    frame.left = origin + scale * (frame.left - origin);
                    frame.width *= scale;
                }
                SizeAxis::Height => {
                    frame.top = origin + scale * (frame.top - origin);
                    frame.height *= scale;
                }
            }
            (cell.base, frame.sanitized())
        })
        .collect();
    Some(FittedFigure {
        frames: FittedFrames::Free(fitted),
        range,
        raised: wanted != target_pt,
        page: None,
    })
}

/// A rectangle in stored coordinates, `(x0, y0, x1, y1)`.
type StoredRect = (f64, f64, f64, f64);

/// Where a new layer goes beside an existing one (#398, L8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BesideSide {
    /// To the right: same top, same frame size.
    Right,
    /// Below: same left, same frame size.
    Below,
    /// To the left: same top, same frame size.
    Left,
    /// Above: same left, same frame size.
    Above,
}

/// The frame of a layer added beside the cell of `panel` in a **free** graph
/// (#398, L8): the same frame size as that cell, the same top (right) or the
/// same left (below), and an outer rectangle (frame plus the bands of a new
/// default layer) that overlaps no existing cell. If the place is taken, it
/// moves past the obstacle, at most `panels + 1` times. `None` if the graph is
/// not free or `panel` is not a layer of it.
pub fn place_beside<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
    panel: usize,
    side: BesideSide,
) -> Result<Option<FreeFrame>, DrawingAreaErrorKind<DB::ErrorType>> {
    if spec.layer_placement != LayerPlacement::Free {
        return Ok(None);
    }
    let Some(origin_panel) = spec.panels.get(panel) else {
        return Ok(None);
    };
    let layout = figure_layout(spec, probe)?;
    // The outer rectangles in stored coordinates, `(x0, y0, x1, y1)`.
    let (ox, oy) = layout.free_origin;
    let band = f64::from(layout.title_band);
    let outers: Vec<(usize, usize, StoredRect)> = layout
        .free_cells
        .iter()
        .map(|cell| {
            let (x, y, w, h) = cell.outer;
            let x0 = f64::from(x) + ox;
            let y0 = f64::from(y) - band + oy;
            (
                cell.row,
                cell.column,
                (x0, y0, x0 + f64::from(w), y0 + f64::from(h)),
            )
        })
        .collect();
    let Some(base) = outers
        .iter()
        .find(|(row, column, _)| (*row, *column) == (origin_panel.row, origin_panel.column))
    else {
        return Ok(None);
    };
    let base_outer = base.2;
    let frame = spec.panels[spec.cell_bases()[panel]].sanitized_free_frame();
    // The bands a new, default layer asks for around its frame.
    let mut plan = CellPlan::default();
    plan.add(
        &PanelSpec::default(),
        (0, 0),
        spec.graph_text(),
        ScientificWidths::default(),
        FaceRooms::default(),
    );
    let new = plan.gutters(0);
    let (new_left, new_top) = (f64::from(new.left), f64::from(new.top));
    let (width, height) = (
        frame.width + new_left + f64::from(new.right),
        frame.height + new_top + f64::from(new.bottom),
    );
    // Candidate outer rectangle, `(x0, y0)`; the size is fixed.
    let mut candidate = match side {
        BesideSide::Right => (base_outer.2, frame.top - new_top),
        BesideSide::Below => (frame.left - new_left, base_outer.3),
        BesideSide::Left => (base_outer.0 - width, frame.top - new_top),
        BesideSide::Above => (frame.left - new_left, base_outer.1 - height),
    };
    for _ in 0..=outers.len() {
        let taken = outers.iter().find(|(_, _, o)| {
            candidate.0 < o.2
                && o.0 < candidate.0 + width
                && candidate.1 < o.3
                && o.1 < candidate.1 + height
        });
        let Some((_, _, o)) = taken else { break };
        match side {
            BesideSide::Right => candidate.0 = o.2,
            BesideSide::Below => candidate.1 = o.3,
            BesideSide::Left => candidate.0 = o.0 - width,
            BesideSide::Above => candidate.1 = o.1 - height,
        }
    }
    Ok(Some(FreeFrame {
        left: candidate.0 + new_left,
        top: candidate.1 + new_top,
        width: frame.width,
        height: frame.height,
        stack: frame.stack,
    }))
}

/// Frame sizes of a graph in points: `(widths, heights)`, one per grid column
/// and row.
pub type FrameSizes = (Vec<f64>, Vec<f64>);

/// The frame sizes a **legacy** graph (nothing stored) is drawn with, in
/// points: `(widths, heights)`, one per grid column and row, the largest of the
/// frames of the cells when they differ (#394, G7). What the application stores
/// before it replaces a legacy spec, so that no plot area shrinks and only what
/// is edited moves; a cell whose bands are larger than its neighbours' gets the
/// larger plot area too, so the figure grows by the difference (#742, chosen
/// over keeping the figure size). Measured on `probe` like the
/// figure. `None` if the graph already stores frames, or its grid is the
/// compact fallback (too many cells to be an editable grid).
pub fn legacy_frames<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
) -> Result<Option<FrameSizes>, DrawingAreaErrorKind<DB::ErrorType>> {
    if spec.layer_placement == LayerPlacement::Free || explicit_frames(spec).is_some() {
        return Ok(None);
    }
    drawn_legacy_frames(spec, probe)
}

/// [`legacy_frames`] of a spec taken to be legacy.
fn drawn_legacy_frames<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
) -> Result<Option<FrameSizes>, DrawingAreaErrorKind<DB::ErrorType>> {
    if !declared_grid(spec) {
        return Ok(None);
    }
    let layout = grid_of(spec, spec.panels.len());
    let (width, total_height) = DEFAULT_FIGURE_SIZE;
    let band = graph_title_band(spec, probe, width)?;
    let column_breaks = fit_breaks(None, layout.columns, width);
    let row_breaks = fit_breaks(None, layout.rows, total_height.saturating_sub(band));
    let (plans, _, _) = cell_plans(spec, &layout, probe)?;
    let bands = panel_bands(spec, &layout, width, &mut |text, font, size, width| {
        text_band(probe, text, font, size, spec.graph_text(), width)
    })?;
    let mut widths = vec![0.0_f64; layout.columns];
    let mut heights = vec![0.0_f64; layout.rows];
    for (&cell, plan) in &plans {
        let (row, column) = (cell / layout.columns, cell % layout.columns);
        let outer = (
            column_breaks[column + 1] - column_breaks[column],
            row_breaks[row + 1] - row_breaks[row],
        );
        if outer.0 < MIN_CELL.0 || outer.1 < MIN_CELL.1 {
            continue;
        }
        // The cell as `draw_panel` carves it: the title band first, then the
        // label areas capped at a third, then the margins and the band of the
        // colour bars less what tucks into an untitled axis area (#743: without
        // it the frame was measured larger than drawn, and the explicit grid
        // added the band around it, growing the figure at the first edit).
        // The one-unit hairline of a mirror is paid back by the margin, so it
        // does not count.
        let inner_height = outer
            .1
            .saturating_sub(bands.get(&cell).copied().unwrap_or(0));
        let right_area = label_area(plan.right, plan.right_wanted(), outer.0);
        let bottom_area = label_area(plan.bottom, plan.bottom_area(), inner_height);
        let lost_x = 2 * MARGIN
            + label_area(plan.left, plan.left_area(), outer.0)
            + right_area
            + plan.bar_right
            - plan.tuck_right(right_area);
        let lost_y = 2 * MARGIN
            + bottom_area
            + label_area(plan.top, plan.top_wanted(), inner_height)
            + plan.bar_bottom
            - plan.tuck_bottom(bottom_area);
        widths[column] = widths[column].max(f64::from(outer.0.saturating_sub(lost_x)));
        heights[row] = heights[row].max(f64::from(inner_height.saturating_sub(lost_y)));
    }
    let settle = |sizes: Vec<f64>, fallback: f64| -> Vec<f64> {
        sizes
            .into_iter()
            .map(|size| {
                if size > 0.0 {
                    size.clamp(MIN_FRAME_SIZE, MAX_FRAME_SIZE)
                } else {
                    fallback
                }
            })
            .collect()
    };
    Ok(Some((
        settle(widths, FALLBACK_FRAME.0),
        settle(heights, FALLBACK_FRAME.1),
    )))
}

/// Height of the band a title takes in a figure `width` wide: the text height
/// plus two margins of at most 5 px. Same measure and same formula as
/// `DrawingArea::titled` and [`reserve_title_band`].
fn text_band<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    text: &str,
    font: &stokesforge_plot::TextFont,
    size: f64,
    graph: GraphText<'_>,
    width: u32,
) -> Result<u32, DrawingAreaErrorKind<DB::ErrorType>> {
    let style = font_style(font, size, graph, (0, 0, 0, 255), width);
    let (_, text_height) = area.estimate_text_size(text, &style)?;
    Ok(text_height + (text_height / 2).min(5) * 2)
}

/// Height of the band the graph title takes in a figure `width` wide (0
/// without a visible title).
fn graph_title_band<DB: DrawingBackend>(
    spec: &PlotSpec,
    probe: &DrawingArea<DB, Shift>,
    width: u32,
) -> Result<u32, DrawingAreaErrorKind<DB::ErrorType>> {
    if !spec.title_visible || spec.title.is_empty() {
        return Ok(0);
    }
    text_band(
        probe,
        &spec.title,
        &spec.title_font,
        spec.graph_text().base_size(TextRole::Title),
        spec.graph_text(),
        width,
    )
}

/// The area under the band a title would occupy, **without** writing the
/// title: the same height as Plotters' `DrawingArea::titled` (text height
/// plus two margins of at most 5 px), measured by the same path.
fn reserve_title_band<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    text: &str,
    style: &TextStyle<'_>,
) -> Result<DrawingArea<DB, Shift>, DrawingAreaErrorKind<DB::ErrorType>> {
    let (_, text_height) = area.estimate_text_size(text, style)?;
    let band = text_height + (text_height / 2).min(5) * 2;
    let (width, height) = area.dim_in_pixel();
    Ok(area
        .clone()
        .shrink((0, band as i32), (width, height.saturating_sub(band))))
}

/// The anchor, if usable ([`TextAnchor::is_finite`]): a damaged anchor leaves
/// the text in its default place.
fn usable_anchor(anchor: Option<TextAnchor>) -> Option<TextAnchor> {
    anchor.filter(TextAnchor::is_finite)
}

/// The plot area of a panel and its framings: enough to place a
/// [`TextAnchor`] in pixels — the same correspondence as
/// `crate::interact::PanelTransform`, which serves the drag.
struct Projection {
    origin: (i32, i32),
    size: (u32, u32),
    ranges: Ranges,
}

impl Projection {
    /// The pixel of the anchor — **without** requiring that it fall within
    /// the framing: a title lives outside the plot area. `None` if the scale
    /// has no image of this value (≤ 0 on a logarithmic axis) or if the
    /// framing is degenerate.
    fn pixel(&self, anchor: TextAnchor) -> Option<(i32, i32)> {
        let (y_scale, y_range) = self.ranges.y;
        let fraction = |scale: AxisTransform, (low, high): (f64, f64), value: f64| {
            let t = scale::forward(scale, value)?;
            (high != low).then_some((t - low) / (high - low))
        };
        let fx = fraction(self.ranges.x.0, self.ranges.x.1, anchor.x)?;
        let fy = fraction(y_scale, y_range, anchor.y)?;
        Some((
            self.origin.0 + (fx * self.size.0 as f64).round() as i32,
            self.origin.1 + ((1.0 - fy) * self.size.1 as f64).round() as i32,
        ))
    }
}

/// Draws `text` (Typst) centered on `pixel`, rotated by `rotation` degrees
/// (counterclockwise), and returns the size of the **straight** text,
/// measured by the same path as everything else.
pub(crate) fn draw_centered_text<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    text: &str,
    style: &TextStyle<'static>,
    rotation: f64,
    pixel: plotters_backend::BackendCoord,
) -> Result<(u32, u32), DrawingAreaErrorKind<DB::ErrorType>> {
    use plotters::style::text_anchor::{HPos, Pos, VPos};
    let centered = Pos::new(HPos::Center, VPos::Center);
    let straight = style.pos(centered);
    // The style of an entered rich text carries the font of its area in its
    // family (`formula::rich_style_font`): the rotated style takes it over.
    let font = match style.font.get_family() {
        FontFamily::Name(name) => crate::formula::font_of_family(name),
        _ => None,
    };
    let family = crate::formula::family_with_face(
        crate::formula::family_with_layout(
            crate::formula::rotated_family_font(rotation, font),
            crate::formula::layout_of(style),
        ),
        crate::formula::face_of(style),
    );
    let turned = TextStyle {
        font: (family.as_str(), style.font.get_size()).into_font(),
        color: style.color,
        pos: centered,
    };
    let measured = area.estimate_text_size(text, &straight)?;
    area.draw(&Text::new(text, pixel, &turned))?;
    Ok(measured)
}

/// The panel grid: how many rows, how many columns, and in which cell each
/// panel goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Rows of the grid.
    pub rows: usize,
    /// Columns of the grid.
    pub columns: usize,
    /// Cell index of each panel, in spec order.
    pub cells: Vec<usize>,
}

/// Distributes the panels into a grid — task R5.4.
///
/// The nominal case is the one the roadmap describes: `spec.rows()` ×
/// `spec.columns()`, each panel in the cell its `row`/`column` designates.
/// Two panels at the same position are superimposed, the last one wins — this
/// is not a state the rendering has to arbitrate.
///
/// **The fallback exists because positions are not bounded.** `row` and
/// `column` are free `usize`s that nothing validates when a file is read
/// (`stokesforge-plot` documents it, and `PlotSpec::rows` already protects
/// itself with a `saturating_add`). Two panels at `0` and at `usize::MAX`
/// declare a grid of `usize::MAX` rows: impossible to split. Beyond
/// [`MAX_CELLS`], the panels are therefore laid out **in declaration order**
/// in the squarest grid that contains them. The figure is then not the one
/// the spec describes, but it is readable and deterministic, and both
/// backends produce it identically — which is the only property this module
/// has the right to promise.
pub fn grid_of(spec: &PlotSpec, panels: usize) -> Layout {
    let rows = spec.rows();
    let columns = spec.columns();
    let declared = rows
        .checked_mul(columns)
        .filter(|cells| *cells <= MAX_CELLS);
    if declared.is_some() {
        return Layout {
            rows,
            columns,
            cells: spec
                .panels
                .iter()
                .map(|panel| panel.row * columns + panel.column)
                .collect(),
        };
    }

    let count = panels.max(1);
    let columns = (count as f64).sqrt().ceil() as usize;
    let columns = columns.max(1);
    Layout {
        rows: count.div_ceil(columns),
        columns,
        cells: (0..panels).collect(),
    }
}

/// The tick areas reserved in a grid cell: the union of what all its layers
/// ask for, so that superimposed layers (#167) have exactly the same plot
/// area.
#[derive(Debug, Clone, Copy, Default)]
struct CellPlan {
    bottom: bool,
    top: bool,
    left: bool,
    right: bool,
    /// A superimposed layer of the cell has its own axis at the top / on the
    /// right: it takes precedence over a mirror axis (#176).
    top_overlay: bool,
    right_overlay: bool,
    /// Number of superimposed layers of the cell that show their axis at the
    /// top / on the right: each has its band, stacked outward in the order of
    /// the layers (#168).
    top_levels: u32,
    right_levels: u32,
    /// An ordinary layer of the cell asks for a mirror axis at the top / on
    /// the right, and whether one of them keeps its labels.
    top_mirror: bool,
    right_mirror: bool,
    top_labels: bool,
    right_labels: bool,
    /// A mirror of the cell draws tick marks outside the frame: only then
    /// does a mirror without labels reserve `BARE_LABEL_AREA`.
    top_marks: bool,
    right_marks: bool,
    /// Bands a colour bar of the cell asks under / right of the frame, past
    /// the axis areas (#499); the largest of its layers.
    bar_bottom: u32,
    bar_right: u32,
    /// A title is written in the bottom / right axis area of the cell (the
    /// bottom axis of an ordinary layer, the right axis of a superimposed
    /// one; a mirror has none): the title zone is then used, else a colour
    /// bar is tucked right after the tick labels (#499).
    bottom_title: bool,
    right_title: bool,
    /// Room the resolved text sizes add to the axis areas (#545), the largest
    /// of the layers: zero at the built-in sizes.
    grow_bottom: Grow,
    grow_left: Grow,
    grow_top: Grow,
    grow_right: Grow,
    /// Width the left / right band needs to write Scientific tick labels
    /// clear of the axis title (#696): template label, gap and title height,
    /// the largest of the layers whose band writes them; zero for every other
    /// notation. The room is what exceeds the band without it
    /// ([`Self::room_left`]), never part of [`Grow`] (it follows the digits).
    need_left: u32,
    need_right: u32,
    /// Factor of the default bands under a graph scale below 100 % (#545).
    shrink: BandShrink,
}

/// The factor the default axis bands are scaled by: the graph scale when it
/// is below 100 %, else 1 (a band never grows from the scale alone, and a
/// hand-set size never shrinks it). The default is 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BandShrink(f64);

impl Default for BandShrink {
    fn default() -> Self {
        Self(1.0)
    }
}

impl BandShrink {
    fn of(graph: GraphText<'_>) -> Self {
        Self(graph.scale.clamp(GraphText::SCALE_RANGE.0, 1.0))
    }

    /// A built-in band depth, scaled (exact at 1).
    fn band(self, base: u32) -> u32 {
        (f64::from(base) * self.0).round() as u32
    }

    /// A built-in text size, scaled and kept in the size range.
    fn text(self, built_in: f64) -> f64 {
        (built_in * self.0).max(stokesforge_plot::TextFont::SIZE_RANGE.0.min(built_in))
    }
}

/// What an axis area gains from larger text (#545): `ticks` for the tick
/// marks and numbers, `title` for the axis title, in pixels. Both zero at the
/// built-in sizes, so the bands of an untouched graph do not move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Grow {
    ticks: u32,
    title: u32,
}

impl Grow {
    /// An axis of the given depth of ticks (`ticks_depth`) and title zone
    /// (`title_zone`), with its title font under the graph settings.
    fn of(
        axis: &AxisSpec,
        graph: GraphText<'_>,
        shrink: BandShrink,
        ticks_depth: u32,
        title_zone: u32,
    ) -> Self {
        Self {
            ticks: grown_room(
                shrink.band(ticks_depth),
                graph.size(axis.tick_label_size, graph.base_size(TextRole::Label)),
                shrink.text(LABEL_SIZE),
            ),
            title: grown_room(
                shrink.band(title_zone),
                axis.title_font
                    .resolved_size(graph, graph.base_size(TextRole::AxisTitle)),
                shrink.text(AXIS_DESC_SIZE),
            ),
        }
    }

    fn total(self) -> u32 {
        self.ticks + self.title
    }

    fn max(self, other: Self) -> Self {
        Self {
            ticks: self.ticks.max(other.ticks),
            title: self.title.max(other.title),
        }
    }
}

impl CellPlan {
    /// Height of the bottom axis area: today's [`X_LABEL_AREA`] plus the
    /// growth of the text (#545).
    fn bottom_area(&self) -> u32 {
        self.shrink.band(X_LABEL_AREA) + self.grow_bottom.total()
    }

    /// Width of the left axis area (same rule).
    fn left_area(&self) -> u32 {
        self.band_left() + self.room_left()
    }

    /// The left band without the Scientific room.
    fn band_left(&self) -> u32 {
        self.shrink.band(Y_LABEL_AREA) + self.grow_left.total()
    }

    /// Scientific room of the left band (#696): what the labels need beyond
    /// the band the text sizes give.
    fn room_left(&self) -> u32 {
        self.need_left.saturating_sub(self.band_left())
    }

    /// The right band without the Scientific room.
    fn band_right(&self) -> u32 {
        self.shrink.band(Y_LABEL_AREA) + self.grow_right.total()
    }

    /// Same for the right band.
    fn room_right(&self) -> u32 {
        self.need_right.saturating_sub(self.band_right())
    }

    /// Height of one top axis band (same rule).
    fn top_unit(&self) -> u32 {
        self.shrink.band(X_LABEL_AREA) + self.grow_top.total()
    }

    /// Width of one right axis band (same rule).
    fn right_unit(&self) -> u32 {
        self.band_right() + self.room_right()
    }

    /// The axis areas `(left, bottom)` of a default layer under the graph
    /// settings: what a "Fixed" figure reserves per side.
    fn reserve_of(graph: GraphText<'_>) -> (u32, u32) {
        let mut plan = CellPlan::default();
        plan.add(
            &PanelSpec::default(),
            (0, 0),
            graph,
            ScientificWidths::default(),
            FaceRooms::default(),
        );
        (plan.left_area(), plan.bottom_area())
    }

    fn add(
        &mut self,
        spec: &PanelSpec,
        (bar_bottom, bar_right): (u32, u32),
        graph: GraphText<'_>,
        widths: ScientificWidths,
        faces: FaceRooms,
    ) {
        self.shrink = BandShrink::of(graph);
        let shrink = self.shrink;
        let x_axis = |axis: &AxisSpec| {
            Grow::of(
                axis,
                graph,
                shrink,
                X_TICKS_DEPTH,
                X_LABEL_AREA - X_TICKS_DEPTH,
            )
        };
        let y_axis = |axis: &AxisSpec| {
            Grow::of(
                axis,
                graph,
                shrink,
                Y_TICKS_DEPTH,
                Y_LABEL_AREA - Y_TICKS_DEPTH,
            )
        };
        // The room of a styled tick font goes to the bands the numbers are
        // written in: an overlaid layer writes its X axis at the top and its
        // Y axis on the right, a mirror repeats its source (#756).
        let writes = |side| spec.writes_tick_numbers(side);
        let overlaid = spec.overlay.is_some();
        let room = |written: bool, pixels: u32| if written { pixels } else { 0 };
        let (x, y) = (
            writes(stokesforge_plot::AxisSide::Bottom),
            writes(stokesforge_plot::AxisSide::Left),
        );
        let below = room(!overlaid && x, faces.x);
        let beside = room(!overlaid && y, faces.y);
        let top = writes(stokesforge_plot::AxisSide::Top);
        let right = writes(stokesforge_plot::AxisSide::Right);
        let above = room(if overlaid { x } else { top }, faces.x);
        let across = room(if overlaid { y } else { right }, faces.y);
        let wider = |mut grow: Grow, room: u32| {
            grow.ticks += room;
            grow
        };
        self.grow_bottom = self.grow_bottom.max(wider(x_axis(&spec.bottom), below));
        self.grow_left = self.grow_left.max(wider(y_axis(&spec.left), beside));
        self.grow_top = self
            .grow_top
            .max(x_axis(&spec.top))
            .max(wider(x_axis(&spec.bottom), above));
        self.grow_right = self
            .grow_right
            .max(y_axis(&spec.right))
            .max(wider(y_axis(&spec.left), across));
        // The bands of the bars of the cell stack, in the order of the layers
        // (a layer draws its bar after the bands of the previous ones).
        self.bar_bottom += bar_bottom;
        self.bar_right += bar_right;
        let titled = |axis: &AxisSpec| axis.title_visible && !axis.display_label().is_empty();
        match spec.overlay {
            Some(overlay) => {
                // The axis of an overlaid layer at the right is its left one.
                if overlay.y_right && spec.left.visible && spec.left.tick_labels {
                    self.need_right = self.need_right.max(need(widths.left, widths.left_title));
                }
                self.right_title |= overlay.y_right && spec.left.visible && titled(&spec.left);
                self.top_overlay |= overlay.x_top && spec.bottom.visible;
                self.right_overlay |= overlay.y_right && spec.left.visible;
                self.top_levels += u32::from(overlay.x_top && spec.bottom.visible);
                self.right_levels += u32::from(overlay.y_right && spec.left.visible);
                self.top |= overlay.x_top && spec.bottom.visible;
                self.right |= overlay.y_right && spec.left.visible;
            }
            None => {
                if spec.mirrors_top() {
                    self.top_mirror = true;
                    self.top = true;
                    self.top_labels |= spec.top.tick_labels;
                    self.top_marks |= marks_outside(&spec.top);
                    // The title of a derived unit (#657) needs the full band.
                    self.top_labels |= spec.derived_top().is_some()
                        && spec.top.title_visible
                        && !spec.top.display_label().is_empty();
                }
                if spec.mirrors_right() {
                    self.right_mirror = true;
                    self.right = true;
                    self.right_labels |= spec.right.tick_labels;
                    self.right_marks |= marks_outside(&spec.right);
                    // A mirror writes the numbers of its source, the left axis.
                    // (a mirror has no title of its own)
                    if spec.right.tick_labels && widths.left > 0 {
                        self.need_right = self.need_right.max(widths.left);
                    }
                }
                if spec.left.visible && spec.left.tick_labels {
                    self.need_left = self.need_left.max(need(widths.left, widths.left_title));
                }
                self.bottom_title |= titled(&spec.bottom);
                self.bottom |= spec.bottom.visible;
                self.left |= spec.left.visible;
            }
        }
    }
}

/// Gap kept between a tick label and its neighbours, in pixels: 5 on the
/// frame side and 5 on the title side (#689, the fixed band holds the labels
/// with it).
const LABEL_GAP: u32 = 10;

/// The [`face_room`] of the two axes of a layer that carry numbers.
#[derive(Debug, Clone, Copy, Default)]
struct FaceRooms {
    x: u32,
    y: u32,
}

impl FaceRooms {
    fn of<DB: DrawingBackend>(
        panel: &PanelSpec,
        graph: GraphText<'_>,
        probe: &DrawingArea<DB, Shift>,
    ) -> Self {
        Self {
            x: face_room(&panel.bottom, graph, false, probe),
            y: face_room(&panel.left, graph, true, probe),
        }
    }
}

/// The width of the Scientific tick labels of the left axis
/// of a layer (template label plus [`LABEL_GAP`]), from [`scientific_width`];
/// the gating (visible, writes labels, which band) is [`CellPlan::add`]'s.
#[derive(Debug, Clone, Copy, Default)]
struct ScientificWidths {
    left: u32,
    /// Height of the rotated title of the left axis (0 without one),
    /// measured when the axis is Scientific.
    left_title: u32,
}

impl ScientificWidths {
    /// The width and title height of the left axis of `panel`: the Y axis of
    /// every layer, also the one a mirror repeats.
    fn of<DB: DrawingBackend>(
        panel: &PanelSpec,
        graph: GraphText<'_>,
        probe: &DrawingArea<DB, Shift>,
    ) -> Self {
        let width = |axis| scientific_width(axis, graph, probe);
        let title = |axis: &AxisSpec, width: u32| {
            if width == 0 {
                0
            } else {
                title_height(axis, graph, probe)
            }
        };
        let left = width(&panel.left);
        Self {
            left,
            left_title: title(&panel.left, left),
        }
    }
}

/// Width a Y axis needs, from the left edge of its band, to write its tick
/// labels in Scientific notation (#696): the template label plus
/// [`LABEL_GAP`]; zero for any other notation.
///
/// The template is the widest label the axis's digits setting can write,
/// "-8." + (digits - 1) "8" + "×10⁻⁸⁸" (digits = 1: "-8×10⁻⁸⁸"), measured
/// through the probe at the axis's label size. It follows the digits and the
/// font, never the data, so a graph does not move when its values change.
fn scientific_width<DB: DrawingBackend>(
    axis: &AxisSpec,
    graph: GraphText<'_>,
    probe: &DrawingArea<DB, Shift>,
) -> u32 {
    if axis.tick_label_notation != TickNotation::Scientific {
        return 0;
    }
    let digits = axis.tick_label_digits();
    let mantissa = if digits > 1 {
        format!("-8.{}", "8".repeat(digits - 1))
    } else {
        "-8".to_owned()
    };
    let template = format!("{mantissa}×10⁻⁸⁸");
    let style = tick_style(graph, &axis.tick_font(), (0, 0, 0, 255));
    let width = probe
        .estimate_text_size(&template, &style)
        .map_or(0, |size| size.0);
    width + LABEL_GAP
}

/// Height of the rotated title of `axis`, as the backend measures it (Typst
/// included, invariant 4) on a fixed one-line sample ([`TITLE_SAMPLE`]): 0 when the title is hidden or its label
/// empty (nothing to keep clear of). A hand-dragged title counts as shown (its
/// band grows anyway).
fn title_height<DB: DrawingBackend>(
    axis: &AxisSpec,
    graph: GraphText<'_>,
    probe: &DrawingArea<DB, Shift>,
) -> u32 {
    let label = axis.display_label();
    if !axis.title_visible || label.is_empty() {
        return 0;
    }
    // A title box narrower than the figure only wraps it: the single line is
    // measured.
    let style = font_style(
        &axis.title_font,
        graph.base_size(TextRole::AxisTitle),
        graph,
        (0, 0, 0, 255),
        u32::MAX,
    );
    probe
        .estimate_text_size(TITLE_SAMPLE, &style)
        .map_or(0, |size| size.1)
}

/// The text the title height is measured on: one line with an ascender and a
/// descender, so that the room depends on the title's size and family, never
/// on its text (a formula or a long title would otherwise move the band).
const TITLE_SAMPLE: &str = "Hg";

/// What a band needs for labels `width` wide (from [`scientific_width`]) beside
/// a rotated title `title` high, which Plotters places flush against the outer
/// edge: their sum, 0 for no Scientific labels. The room of the band is
/// `max(0, need - the band without room)`, read by [`CellPlan::room_left`] /
/// [`CellPlan::room_right`].
fn need(width: u32, title: u32) -> u32 {
    if width == 0 {
        0
    } else {
        width + title
    }
}

/// Depth reached outside the frame by each axis of a layer, title excluded,
/// and where its numbers start: the source of [`AxisArea::reach`] and
/// [`AxisArea::labels_from`].
#[derive(Debug, Clone, Copy, Default)]
struct Reaches {
    bottom: Reach,
    left: Reach,
    right: Reach,
    top: Reach,
}

/// One axis of [`Reaches`].
#[derive(Debug, Clone, Copy, Default)]
struct Reach {
    depth: u32,
    labels_from: u32,
    overhang: (u32, u32),
}

/// Depth from the axis line to the far edge of its `numbers`, `gap` pixels away
/// from the line: their greatest width `beside` a vertical axis, their height
/// along a horizontal one. 0 when no number is written.
fn numbers_depth<DB: DrawingBackend>(
    area: &DrawingArea<DB, Shift>,
    numbers: &[String],
    style: &TextStyle<'static>,
    beside: bool,
    gap: u32,
) -> Result<u32, DrawingAreaErrorKind<DB::ErrorType>> {
    let mut depth = 0;
    for number in numbers.iter().filter(|number| !number.is_empty()) {
        let (width, height) = area.estimate_text_size(number, style)?;
        depth = depth.max(gap + if beside { width } else { height });
    }
    Ok(depth)
}

/// Depth of the tick marks of `axis` outside the frame, 0 when it has none
/// there.
fn marks_reach(axis: &AxisSpec, base: Option<&GraphBase>, plot_size: (u32, u32)) -> u32 {
    if !marks_outside(axis) {
        return 0;
    }
    let ink = (0, 0, 0, 255);
    let major = MarkStyle::major(axis, base, plot_size, ink).len;
    let minor = MarkStyle::minor(axis, base, plot_size, ink).len;
    let longest = [(axis.ticks, major), (axis.minor_ticks, minor)]
        .into_iter()
        .filter_map(|(shown, len)| shown.then_some(len))
        .max();
    longest.unwrap_or(0).unsigned_abs()
}

/// The mirror axis draws tick marks outside the frame.
fn marks_outside(axis: &AxisSpec) -> bool {
    (axis.ticks || axis.minor_ticks) && axis.tick_direction != TickDirection::In
}

impl CellPlan {
    /// How far a bar under the frame climbs into the bottom axis area: the
    /// part meant for the axis title when none is written. Never more than
    /// the area given.
    fn tuck_bottom(&self, area: u32) -> u32 {
        if self.bar_bottom > 0 && self.bottom && !self.bottom_title {
            self.bottom_area()
                .saturating_sub(self.shrink.band(X_TICKS_DEPTH) + self.grow_bottom.ticks)
                .min(area)
        } else {
            0
        }
    }

    /// Same for a bar right of the frame and the right axis area.
    fn tuck_right(&self, area: u32) -> u32 {
        if self.bar_right > 0 && self.right && !self.right_title && area == self.right_unit() {
            self.band_right()
                .saturating_sub(self.shrink.band(Y_TICKS_DEPTH) + self.grow_right.ticks)
                .min(area)
        } else {
            0
        }
    }

    /// The right area as `gutters` reserves it.
    fn right_wanted_area(&self) -> u32 {
        if self.right {
            self.right_wanted()
        } else {
            0
        }
    }

    /// Bands of the right area when superimposed layers show an axis there:
    /// one per layer (#168).
    fn right_slots(&self) -> u32 {
        self.right_levels.max(1)
    }

    /// The top mirror is drawn: requested, and no own axis of a
    /// superimposed layer at that place.
    fn mirror_top(&self) -> bool {
        self.top_mirror && !self.top_overlay
    }

    /// The right mirror is drawn, same rule.
    fn mirror_right(&self) -> bool {
        self.right_mirror && !self.right_overlay
    }

    /// The wanted size for the top area: a mirror without labels only needs
    /// its tick marks.
    fn top_wanted(&self) -> u32 {
        if self.top_overlay {
            self.top_unit().saturating_mul(self.top_levels.max(1))
        } else if self.top_labels {
            self.top_unit()
        } else if self.top_marks {
            BARE_LABEL_AREA
        } else {
            0
        }
    }

    /// Same for the right area.
    fn right_wanted(&self) -> u32 {
        if self.right_overlay {
            self.right_unit().saturating_mul(self.right_slots())
        } else if self.right_labels {
            self.right_unit()
        } else if self.right_marks {
            BARE_LABEL_AREA
        } else {
            0
        }
    }
}

/// What a superimposed layer (#167) inherits from the ordinary layer it covers.
struct BaseFrame<DB: DrawingBackend> {
    area: DrawingArea<DB, Shift>,
    x_range: (f64, f64),
    y_range: (f64, f64),
    x_scale: AxisTransform,
    y_scale: AxisTransform,
    /// Tick counts of the covered axes (#397): a superimposed layer aligns its
    /// ticks on them.
    x_count: usize,
    y_count: usize,
    /// Side of their pole the covered axes show: a layer that follows one
    /// hides the same points.
    x_side: scale::Side,
    y_side: scale::Side,
}

/// The legend of a panel, measured and placed but not painted yet.
struct PendingLegend<'a> {
    spec: stokesforge_plot::LegendSpec,
    entries: Vec<Prepared<'a>>,
    /// The series of each entry, in the order of `entries`: one, or several
    /// merged into one line by a whole-figure legend (#775).
    curves: Vec<Vec<SeriesRef>>,
    text: legend::LegendText<'static>,
    colors: legend::LegendColors,
    place: legend::LegendPlace,
    margin: i32,
    origin: (i32, i32),
    size: (u32, u32),
    /// Where the legend's box goes among the texts of its panel.
    at: usize,
}

impl PendingLegend<'_> {
    /// Paints the legend, publishes its rows in `drawn` and returns the text
    /// of its box, to be listed at `at`.
    fn paint<DB: DrawingBackend>(
        self,
        canvas: &DrawingArea<DB, Shift>,
        figure_texts: &FigureTexts,
        drawn: &mut DrawnPanel,
    ) -> Result<Option<DrawnText>, DrawingAreaErrorKind<DB::ErrorType>> {
        let entries: Vec<&Prepared<'_>> = self.entries.iter().collect();
        let inscribed = legend::draw(
            canvas,
            self.origin,
            self.size,
            &self.spec,
            &entries,
            &self.text,
            figure_texts,
            self.colors,
            self.place,
            self.margin,
        )?;
        drawn.legend_entries = inscribed.entries;
        let mut text = None;
        if let Some(((left, top), (frame_w, frame_h))) = inscribed.frame {
            text = Some(DrawnText {
                target: TextTarget::Legend { panel: drawn.index },
                center: (
                    left as f64 + frame_w as f64 / 2.0,
                    top as f64 + frame_h as f64 / 2.0,
                ),
                size: (frame_w, frame_h),
                rotation: 0.0,
                anchored: self.place != legend::LegendPlace::Corner,
            });
            drawn.legend_rows = inscribed
                .rows
                .iter()
                .zip(&self.curves)
                .map(|(cell, curves)| DrawnLegendRow {
                    curve: curves[0],
                    also: curves[1..].to_vec(),
                    center_x: cell.center_x,
                    width: cell.width,
                    center_y: cell.center_y,
                    height: cell.height,
                })
                .collect();
        }
        Ok(text)
    }
}

/// A shape of a layer, projected and not painted yet.
struct PendingShape<'a, DB: DrawingBackend> {
    /// The plot area for an object that moves with the data (clipped there),
    /// the figure for a fixed one.
    area: DrawingArea<DB, Shift>,
    bounds: Option<PixelBounds>,
    spec: &'a stokesforge_plot::ShapeSpec,
    drawn: crate::shapes::DrawnShape,
}

/// The shapes and free texts of a layer, painted at once or, when its plot has
/// other layers, after the curves of all of them (#775).
struct PendingObjects<'a, DB: DrawingBackend> {
    /// Index of the layer in [`PlotSpec::panels`].
    layer: usize,
    ink: (u8, u8, u8),
    shapes: Vec<PendingShape<'a, DB>>,
    /// Rank, text and pixel of its centre.
    texts: Vec<(
        usize,
        &'a stokesforge_plot::AnnotationSpec,
        plotters_backend::BackendCoord,
    )>,
}

/// Paints the objects of the layers of one plot, every shape before every text,
/// layers in order, and publishes them in `drawn`.
fn paint_objects<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    drawn: &mut DrawnPlot,
    layers: Vec<PendingObjects<'_, DB>>,
    graph: GraphText<'_>,
    graph_inks: &GraphInks,
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    for layer in &layers {
        let Some(panel) = drawn.panels.iter_mut().find(|p| p.index == layer.layer) else {
            continue;
        };
        for shape in &layer.shapes {
            crate::shapes::draw_shape(
                &shape.area,
                shape.spec,
                shape.drawn.p1,
                shape.drawn.p2,
                shape.bounds,
                layer.ink,
            )?;
            panel.shapes.push(shape.drawn);
        }
    }
    for layer in &layers {
        let Some(panel) = drawn.panels.iter_mut().find(|p| p.index == layer.layer) else {
            continue;
        };
        for &(index, annotation, pixel) in &layer.texts {
            if let Some(text) = draw_annotation(
                canvas, annotation, index, pixel, layer.ink, graph, graph_inks,
            )? {
                panel.annotations.push(text);
            }
        }
    }
    Ok(())
}

/// Paints the legend of panel `holder` and lists its box among its texts.
fn paint_pending<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    figure_texts: &FigureTexts,
    drawn: &mut DrawnPlot,
    holder: usize,
    legend: PendingLegend<'_>,
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    if let Some(panel) = drawn.panels.iter_mut().find(|p| p.index == holder) {
        panel.legend_above_objects = true;
        let at = legend.at;
        if let Some(text) = legend.paint(canvas, figure_texts, panel)? {
            panel.texts.insert(at.min(panel.texts.len()), text);
        }
    }
    Ok(())
}

/// The legend of the panel `holder` with the lines of every plot (#775), in
/// the order of the layers, lines with the same text and the same look made
/// one across plots. `None` if `holder` was not drawn.
fn whole_figure_legend<'a>(
    spec: &PlotSpec,
    holder: usize,
    mut legends: Vec<(usize, PendingLegend<'a>)>,
    figure_texts: &FigureTexts,
) -> Option<PendingLegend<'a>> {
    let mut lines: Vec<(Vec<SeriesRef>, Prepared<'a>)> = Vec::new();
    let place = legends.iter().position(|(index, _)| *index == holder)?;
    for (_, legend) in &mut legends {
        lines.extend(
            std::mem::take(&mut legend.curves)
                .into_iter()
                .zip(std::mem::take(&mut legend.entries)),
        );
    }
    lines.sort_by_key(|(curves, _)| (curves[0].panel, curves[0].index));
    // (text, typed, look, plots) of each line kept.
    let mut kept: Vec<(String, bool, legend::SampleLook, Vec<usize>)> = Vec::new();
    let mut merged = legends.swap_remove(place).1;
    for (curves, entry) in lines {
        let text = entry.legend_text(figure_texts);
        let typed = entry.legend_is_typed();
        let look = legend::SampleLook::of(&entry);
        let plot = spec.plot_base(curves[0].panel);
        // Two curves of one plot are never merged.
        let line = kept.iter().position(|(t, y, l, plots)| {
            *t == text && *y == typed && *l == look && !plots.contains(&plot)
        });
        match line {
            Some(line) => {
                kept[line].3.push(plot);
                merged.curves[line].extend(curves);
            }
            None => {
                kept.push((text, typed, look, vec![plot]));
                merged.curves.push(curves);
                merged.entries.push(entry);
            }
        }
    }
    Some(merged)
}

/// What [`draw_panel`] returns: what it drew, its projection, its frame and,
/// when other layers cover it, its legend still to paint.
type DrawnCell<'a, DB> = (
    DrawnPanel,
    Projection,
    BaseFrame<DB>,
    Option<PendingLegend<'a>>,
    PendingObjects<'a, DB>,
);

/// Draws a panel in its cell.
#[allow(clippy::too_many_arguments)]
fn draw_panel<'a, DB: DrawingBackend>(
    cell: &DrawingArea<DB, Shift>,
    canvas: &DrawingArea<DB, Shift>,
    panel: &ResolvedPanel<'a>,
    index: usize,
    background: (u8, u8, u8, u8),
    plan: CellPlan,
    padding: Option<Padding>,
    rank: (u32, u32),
    bar_offset: (u32, u32),
    base: Option<&BaseFrame<DB>>,
    legend_overlays: &[(usize, &ResolvedPanel<'a>)],
    defer_legend: bool,
    decimal_comma: bool,
    graph: GraphText<'_>,
    figure_texts: &FigureTexts,
    graph_inks: GraphInks,
) -> Result<DrawnCell<'a, DB>, DrawingAreaErrorKind<DB::ErrorType>> {
    let spec = panel.spec;
    let figure_width = canvas.dim_in_pixel().0;
    // A superimposed layer without a layer to cover is drawn like an ordinary
    // layer.
    let overlay = spec.overlay.filter(|_| base.is_some());
    let base = base.filter(|_| overlay.is_some());
    let x_own = overlay.is_none_or(|o| o.x_top);
    let y_own = overlay.is_none_or(|o| o.y_right);
    // Automatic ink of the panel, see `draw_on`.
    let ink = ink_on(graph, background);
    let x_scale = match base {
        Some(base) if !x_own => base.x_scale,
        _ => spec.bottom.transform(),
    };
    let y_scale = match base {
        Some(base) if !y_own => base.y_scale,
        _ => spec.left.transform(),
    };

    // 1 — preparation. An invisible series appears nowhere: neither drawn,
    // nor framed, nor in the legend.
    // `source` keeps the rank of each series in `PanelSpec::series`: the
    // legend designates its rows by this rank (issue #53).
    let value_colors = crate::color_bar::value_colors(panel);
    let (source, mut prepared): (Vec<usize>, Vec<Prepared<'_>>) = panel
        .series
        .iter()
        .enumerate()
        .filter(|(_, series)| series.spec.visible)
        .map(|(rank, series)| {
            let mut prepared = series::prepare(series, x_scale, y_scale);
            prepared.value_color.clone_from(&value_colors[rank]);
            (rank, prepared)
        })
        .unzip();
    // The curves of the layers over this one: framed by the axes they follow
    // (below), and listed in the legend after those of this layer.
    let mut layer_curves: Vec<SeriesRef> = Vec::new();
    let layers: Vec<(OverlaySpec, Vec<Prepared<'_>>)> = legend_overlays
        .iter()
        .map(|&(layer_index, layer)| {
            let own = layer.spec.overlay.unwrap_or_default();
            let x = if own.x_top {
                layer.spec.bottom.transform()
            } else {
                x_scale
            };
            let y = if own.y_right {
                layer.spec.left.transform()
            } else {
                y_scale
            };
            let colors = crate::color_bar::value_colors(layer);
            let series = layer
                .series
                .iter()
                .zip(colors)
                .enumerate()
                .filter(|(_, (series, _))| series.spec.visible)
                .map(|(rank, (series, color))| {
                    layer_curves.push(SeriesRef::new(layer_index, rank));
                    let mut prepared = series::prepare(series, x, y);
                    prepared.value_color = color;
                    prepared
                })
                .collect();
            (own, series)
        })
        .collect();

    // Mirror axes (#176), except where a superimposed layer has its own axis.
    let mirror_top = overlay.is_none() && plan.mirror_top() && spec.mirrors_top();
    let mirror_right = overlay.is_none() && plan.mirror_right() && spec.mirrors_right();
    // The top mirror shows a unit derived from the bottom axis (#657).
    let derived_top = spec.derived_top().filter(|_| mirror_top);

    // 2 — framing, in the transformed space.
    let margins = figure_texts.margins;
    let x_framing = framed_by(&prepared, &layers, |overlay| overlay.x_top);
    let y_framing = framed_by(&prepared, &layers, |overlay| overlay.y_right);
    let x_data = extent_of(&x_framing, series::x_extent_on, x_scale);
    let y_data = extent_of(&y_framing, series::y_extent_on, y_scale);
    // Points on the far side of a reciprocal pole are clipped by the framing
    // above: they are hidden like the out-of-domain ones (#684).
    let x_side = match base {
        Some(base) if !x_own => base.x_side,
        _ => framed_side(&x_framing, series::x_extent_on, &spec.bottom, x_scale),
    };
    let y_side = match base {
        Some(base) if !y_own => base.y_side,
        _ => framed_side(&y_framing, series::y_extent_on, &spec.left, y_scale),
    };
    let y_baseline = needs_baseline(&y_framing);
    for series in &mut prepared {
        series::count_far_side(series, x_side, y_side);
    }
    let x_range = match base {
        Some(base) if !x_own => base.x_range,
        _ => axis_range(
            &spec.bottom,
            x_scale,
            x_data,
            false,
            AxisRole::Horizontal,
            margins,
        ),
    };
    let y_range = match base {
        Some(base) if !y_own => base.y_range,
        _ => axis_range(
            &spec.left,
            y_scale,
            y_data,
            y_baseline,
            AxisRole::Vertical,
            margins,
        ),
    };
    // 3 — the plot area. The panel title lowers it, as the graph title lowers
    // the whole figure.
    // A moved title (issue #53) keeps its empty band, see `draw_on`.
    let panel_title_anchor =
        usable_anchor(spec.title_anchor).filter(|_| spec.title_visible && !spec.title.is_empty());
    let title_style = font_style(
        &spec.title_font,
        graph.base_size(TextRole::PanelTitle),
        graph,
        graph_inks.text(&spec.title_color, ink),
        canvas.dim_in_pixel().0,
    );
    let area = if let Some(base) = base {
        // Linked dimension: the plot area of the covered layer, title
        // included; a superimposed layer has no title of its own.
        base.area.clone()
    } else {
        let titled = if !spec.title_visible || spec.title.is_empty() {
            cell.clone()
        } else if panel_title_anchor.is_some() {
            reserve_title_band(cell, &spec.title, &title_style)?
        } else {
            cell.titled(&spec.title, title_style.clone())?
        };
        match padding {
            // Stored frames: the space this cell lacks to line its frame up
            // with those of its column and row (its title band is already
            // taken off the top).
            Some(pad) => {
                let band = (titled.get_base_pixel().1 - cell.get_base_pixel().1).max(0) as u32;
                let (w, h) = titled.dim_in_pixel();
                let top = pad.top.saturating_sub(band);
                titled.shrink(
                    (pad.left as i32, top as i32),
                    (
                        w.saturating_sub(pad.left + pad.right),
                        h.saturating_sub(top + pad.bottom),
                    ),
                )
            }
            None => titled,
        }
    };
    let mut texts: Vec<DrawnText> = Vec::new();
    if base.is_none()
        && spec.title_visible
        && !spec.title.is_empty()
        && panel_title_anchor.is_none()
    {
        let band = (area.get_base_pixel().1 - cell.get_base_pixel().1).max(0);
        let cell_origin = cell.get_base_pixel();
        let (cell_w, _) = cell.dim_in_pixel();
        texts.push(DrawnText {
            target: TextTarget::PanelTitle { panel: index },
            center: (
                cell_origin.0 as f64 + cell_w as f64 / 2.0,
                cell_origin.1 as f64 + band as f64 / 2.0,
            ),
            size: cell.estimate_text_size(&spec.title, &title_style)?,
            rotation: 0.0,
            anchored: false,
        });
    }
    let (width, height) = area.dim_in_pixel();
    // The tick areas are capped at a third of the cell: in a grid, 64 px of
    // labels on a 150 px panel would leave nothing to draw.
    // With stored frames there is no cap: the bands come on top of a frame
    // of fixed size, and `padding` says so.
    let area_of = |visible: bool, wanted: u32, available: u32| {
        if padding.is_some() {
            if visible {
                wanted
            } else {
                0
            }
        } else {
            label_area(visible, wanted, available)
        }
    };
    let x_label_area = area_of(plan.bottom, plan.bottom_area(), height);
    let top_label_area = area_of(plan.top, plan.top_wanted(), height);
    let y_label_area = area_of(plan.left, plan.left_area(), width);
    let right_label_area = area_of(plan.right, plan.right_wanted(), width);

    // Plotters draws the line of a secondary axis only in a label area that
    // exists: a mirror with no band (no marks outside, #649) takes a one-unit
    // area paid back by the margin, so the plot area does not move.
    let hairline = |mirrored: bool, area: u32| u32::from(mirrored && area == 0);
    let top_hair = hairline(plan.mirror_top() && plan.top, top_label_area);
    let right_hair = hairline(plan.mirror_right() && plan.right, right_label_area);
    let mut builder = ChartBuilder::on(&area);
    builder
        .margin(MARGIN)
        .margin_top(MARGIN - top_hair)
        .x_label_area_size(x_label_area)
        .top_x_label_area_size(top_label_area + top_hair)
        .y_label_area_size(y_label_area)
        .right_y_label_area_size(right_label_area + right_hair);
    // The band of the colour bars of the cell (#499) comes after the axis
    // areas, inside the margin; a bar under an axis without a title climbs
    // into the title zone. In a legacy layout (no stored frames) the band
    // takes its share of the fixed canvas, so the frame gives way.
    let tuck = (
        plan.tuck_bottom(x_label_area),
        plan.tuck_right(right_label_area),
    );
    builder
        .margin_bottom(MARGIN + plan.bar_bottom - tuck.0)
        .margin_right(MARGIN + plan.bar_right - tuck.1 - right_hair);
    // The length of the axes in pixels (#397), before any range matters: the
    // plot area only depends on the margins and the fixed label bands. The
    // tick count of each axis is chosen once, here, and given to everything
    // that places or writes a tick.
    let (axis_width, axis_height) = builder
        .build_cartesian_2d(0.0..1.0, 0.0..1.0)?
        .plotting_area()
        .dim_in_pixel();
    // Each axis counts its ticks with the numbers at its own size (#545).
    let style_of = |axis: &AxisSpec| tick_style(graph, &axis.tick_font(), opaque(ink));
    let count_of = |scale: AxisTransform,
                    range: (f64, f64),
                    horizontal: bool,
                    multiplier: f64,
                    form: scale::LabelForm,
                    style: &TextStyle<'static>|
     -> usize {
        if horizontal {
            let width = |text: &str| -> f64 {
                area.estimate_text_size(text, style)
                    .map_or(0.0, |size| f64::from(size.0))
            };
            scale::tick_count_scaled(
                scale,
                range,
                f64::from(axis_width),
                scale::AxisDirection::Horizontal,
                decimal_comma,
                multiplier,
                form,
                &width,
            )
        } else {
            let height = |text: &str| -> f64 {
                area.estimate_text_size(text, style)
                    .map_or(0.0, |size| f64::from(size.1))
            };
            scale::tick_count_scaled(
                scale,
                range,
                f64::from(axis_height),
                scale::AxisDirection::Vertical,
                decimal_comma,
                multiplier,
                form,
                &height,
            )
        }
    };
    let x_count = match base {
        Some(base) if !x_own => base.x_count,
        _ => count_of(
            x_scale,
            x_range,
            true,
            spec.bottom.tick_label_multiplier(),
            scale::LabelForm::of(&spec.bottom),
            &style_of(&spec.bottom),
        ),
    };
    // The ticks of a derived top axis: round values of its own unit, placed on
    // the bottom range, counted and measured on their own text (#657).
    let derived_ticks = derived_top.map(|derivation| {
        let style = style_of(&spec.top);
        let width = |text: &str| -> f64 {
            area.estimate_text_size(text, &style)
                .map_or(0.0, |size| f64::from(size.0))
        };
        let length = f64::from(axis_width);
        let count = scale::derived_tick_count(
            derivation,
            x_scale,
            x_range,
            length,
            decimal_comma,
            scale::LabelForm::of(&spec.top),
            &width,
        );
        scale::DerivedTicks::new(
            derivation,
            x_scale,
            x_range,
            count,
            spec.top.minor_tick_count,
        )
        .with_notation(spec.top.tick_label_notation, spec.top.tick_label_digits())
        .with_decimal_comma(decimal_comma)
        .with_label_every(spec.top.label_every)
        .with_collisions(length, &width)
    });
    let y_count = match base {
        Some(base) if !y_own => base.y_count,
        _ => count_of(
            y_scale,
            y_range,
            false,
            spec.left.tick_label_multiplier(),
            scale::LabelForm::of(&spec.left),
            &style_of(&spec.left),
        ),
    };
    // What the labels of each axis are multiplied by (#676): the ticks, the
    // minor ticks and the grid fall on round displayed numbers. A mirror shows
    // its source's numbers.
    let x_mult = spec.bottom.tick_label_multiplier();
    let y_mult = spec.left.tick_label_multiplier();
    let chart = builder.build_cartesian_2d(
        scale::TickedRange::new_scaled(
            x_scale,
            x_range,
            x_count,
            spec.bottom.minor_ticks || spec.top.minor_ticks,
            x_mult,
        ),
        scale::TickedRange::new_scaled(y_scale, y_range, y_count, spec.left.minor_ticks, y_mult),
    )?;

    // The secondary axis is **always** attached, even unused: it takes from
    // the main axis only the top and right areas, which do not exist when
    // they were not asked for. A single shape of `chart` for both cases,
    // hence a single drawing path — the price of a branch here would be the
    // same series code twice.
    let mut chart = chart.set_secondary_coord(
        match &derived_ticks {
            Some(ticks) => scale::TickedRange::with_points(
                x_range,
                ticks.majors(),
                if spec.top.minor_ticks {
                    ticks.minors()
                } else {
                    Vec::new()
                },
            ),
            None => scale::TickedRange::new_scaled(
                x_scale,
                x_range,
                x_count,
                spec.bottom.minor_ticks || spec.top.minor_ticks,
                x_mult,
            ),
        },
        scale::TickedRange::new_scaled(y_scale, y_range, y_count, spec.right.minor_ticks, y_mult),
    );
    // The tick areas of this layer alone: an axis has an area only where it
    // is displayed (the cell plan reserves it for the other layers too).
    // For a superimposed layer, the band of its axis: the area of the cell
    // shared in equal parts between the axes stacked there, its own shifted
    // by `rank` bands outward (#168).
    let top_stride = top_label_area / plan.top_levels.max(1);
    let right_stride = right_label_area / plan.right_slots();
    let top_offset = rank.0 * top_stride;
    let right_offset = rank.1 * right_stride;
    let (x_area, top_area, y_area, right_area) = match overlay {
        Some(o) => (
            0,
            if o.x_top && spec.bottom.visible {
                top_stride
            } else {
                0
            },
            0,
            if o.y_right && spec.left.visible {
                right_stride
            } else {
                0
            },
        ),
        None => (
            if spec.bottom.visible { x_label_area } else { 0 },
            if mirror_top { top_label_area } else { 0 },
            if spec.left.visible { y_label_area } else { 0 },
            if mirror_right {
                if plan.right_overlay {
                    right_stride
                } else {
                    right_label_area
                }
            } else {
                0
            },
        ),
    };

    // Pixel positions of the ticks, for the tick marks the pipeline draws itself
    // (#344): those Plotters gives to its labels, on the same interval,
    // projected by the plot area.
    let frame = {
        let plotting = chart.plotting_area();
        (plotting.get_base_pixel(), plotting.dim_in_pixel())
    };
    let ticks_of =
        |scale: AxisTransform, range: (f64, f64), count: usize, multiplier: f64| -> Vec<f64> {
            scale::key_points_scaled(scale, range, count, multiplier)
        };
    let x_ticks_px: Vec<i32> = ticks_of(x_scale, x_range, x_count, x_mult)
        .into_iter()
        .map(|v| chart.plotting_area().map_coordinate(&(v, y_range.0)).0)
        .collect();
    let y_ticks_px: Vec<i32> = ticks_of(y_scale, y_range, y_count, y_mult)
        .into_iter()
        .map(|v| chart.plotting_area().map_coordinate(&(x_range.0, v)).1)
        .collect();
    // The top and right axes are projected by the secondary frame, whose
    // rounding sometimes differs by a pixel from that of the main frame.
    let x2_ticks_px: Vec<i32> = match &derived_ticks {
        Some(ticks) => ticks.majors(),
        None => ticks_of(x_scale, x_range, x_count, x_mult),
    }
    .into_iter()
    .map(|v| {
        chart
            .secondary_plotting_area()
            .map_coordinate(&(v, y_range.0))
            .0
    })
    .collect();
    // The right mirror: the left ticks, projected by the secondary frame.
    let y2_ticks_px: Vec<i32> = ticks_of(y_scale, y_range, y_count, y_mult)
        .into_iter()
        .map(|v| {
            chart
                .secondary_plotting_area()
                .map_coordinate(&(x_range.0, v))
                .1
        })
        .collect();

    // The minor ticks (#344): positions computed as values, then projected
    // like the major ticks (never interpolated between the pixels of those:
    // rounding, inverted axis, log scale).
    let minor_of = |axis: &AxisSpec,
                    scale: AxisTransform,
                    range: (f64, f64),
                    count: usize,
                    multiplier: f64| {
        if axis.minor_ticks {
            scale::minor_key_points_scaled(scale, range, axis.minor_tick_count, count, multiplier)
        } else {
            Vec::new()
        }
    };
    let x_minor_px: Vec<i32> = minor_of(&spec.bottom, x_scale, x_range, x_count, x_mult)
        .into_iter()
        .map(|v| chart.plotting_area().map_coordinate(&(v, y_range.0)).0)
        .collect();
    let y_minor_px: Vec<i32> = minor_of(&spec.left, y_scale, y_range, y_count, y_mult)
        .into_iter()
        .map(|v| chart.plotting_area().map_coordinate(&(x_range.0, v)).1)
        .collect();
    let x2_minor_px: Vec<i32> = match &derived_ticks {
        Some(ticks) if spec.top.minor_ticks => ticks.minors(),
        Some(_) => Vec::new(),
        None => minor_of(&spec.top, x_scale, x_range, x_count, x_mult),
    }
    .into_iter()
    .map(|v| {
        chart
            .secondary_plotting_area()
            .map_coordinate(&(v, y_range.0))
            .0
    })
    .collect();
    let y2_minor_px: Vec<i32> = minor_of(&spec.right, y_scale, y_range, y_count, y_mult)
        .into_iter()
        .map(|v| {
            chart
                .secondary_plotting_area()
                .map_coordinate(&(x_range.0, v))
                .1
        })
        .collect();

    // 4 — the axes. Each axis has its own colors (title, scale), and
    // Plotters' `configure_mesh` has only one title style and one axis line
    // style for both: the bottom axis and the left one are therefore drawn in
    // two passes, each cutting the other axis. The geometry does not depend
    // on it — the tick areas are fixed by the `ChartBuilder` above.
    // A moved axis title is no longer written by Plotters (the tick area
    // stays reserved): it is placed on its anchor further down.
    let axis_anchor = |axis: &AxisSpec| {
        usable_anchor(axis.title_anchor)
            .filter(|_| axis.title_visible && !axis.display_label().is_empty())
    };
    let bottom_anchor = axis_anchor(&spec.bottom);
    // The hidden Y axis of a superimposed layer has no title, moved by hand or
    // not (#754): a right axis layer hides its axis as a whole.
    let left_anchor = axis_anchor(&spec.left).filter(|_| overlay.is_none() || spec.left.visible);
    let right_anchor = axis_anchor(&spec.right);
    let plotters_desc = |axis: &AxisSpec, anchor: Option<TextAnchor>| {
        if !axis.title_visible || anchor.is_some() {
            String::new()
        } else {
            axis.display_label()
        }
    };
    // The labels of an uneven scale that would touch are dropped (#656), each
    // axis measuring its numbers at its own size.
    let collide = |format: scale::TickFormat,
                   horizontal: bool,
                   style: &TextStyle<'static>|
     -> scale::TickFormat {
        if horizontal {
            let width = |text: &str| -> f64 {
                area.estimate_text_size(text, style)
                    .map_or(0.0, |size| f64::from(size.0))
            };
            format.with_collisions(f64::from(axis_width), &width)
        } else {
            let height = |text: &str| -> f64 {
                area.estimate_text_size(text, style)
                    .map_or(0.0, |size| f64::from(size.1))
            };
            format.with_collisions(f64::from(axis_height), &height)
        }
    };
    let tick_x = collide(
        scale::TickFormat::scaled(x_scale, x_range, x_count, x_mult)
            .with_notation(
                spec.bottom.tick_label_notation,
                spec.bottom.tick_label_digits(),
            )
            .with_decimal_comma(decimal_comma),
        true,
        &style_of(&spec.bottom),
    );
    let tick_y = collide(
        scale::TickFormat::scaled(y_scale, y_range, y_count, y_mult)
            .with_notation(spec.left.tick_label_notation, spec.left.tick_label_digits())
            .with_decimal_comma(decimal_comma),
        false,
        &style_of(&spec.left),
    );
    // The numbers of an axis: none (#176, the tick marks stay), all, or one in n
    // (#344).
    let shown_x = |axis: &AxisSpec| -> Box<dyn Fn(&f64) -> String> {
        if axis.tick_labels {
            let format = tick_x
                .clone()
                .with_label_every(axis.label_every, x_range, x_count);
            Box::new(move |value| format.format(*value))
        } else {
            Box::new(|_| String::new())
        }
    };
    let shown_y = |axis: &AxisSpec| -> Box<dyn Fn(&f64) -> String> {
        if axis.tick_labels {
            let format = tick_y
                .clone()
                .with_label_every(axis.label_every, y_range, y_count);
            Box::new(move |value| format.format(*value))
        } else {
            Box::new(|_| String::new())
        }
    };
    let labels_bottom = shown_x(&spec.bottom);
    let labels_top: Box<dyn Fn(&f64) -> String> = match &derived_ticks {
        Some(ticks) if spec.top.tick_labels => {
            let ticks = ticks.clone();
            Box::new(move |value| ticks.label(*value))
        }
        Some(_) => Box::new(|_| String::new()),
        None => shown_x(&spec.top),
    };
    let top_anchor = derived_top.and_then(|_| axis_anchor(&spec.top));
    let labels_left = shown_y(&spec.left);
    let labels_right = shown_y(&spec.right);
    // A superimposed layer has neither a bottom axis nor a left axis: its axes
    // are displayed at the top and on the right, through Plotters' secondary
    // axes (same frame as the layer itself, see below).
    if overlay.is_none() {
        let colors = AxisColors::of(&spec.bottom, ink, &graph_inks, figure_width, graph);
        let custom = custom_ticks(&spec.bottom, graph.base, frame.1);
        for pass in mesh_passes(custom, spec.bottom.tick_labels) {
            let mut mesh = chart.configure_mesh();
            colors.apply(&mut mesh);
            mesh.disable_y_mesh().disable_y_axis();
            if pass.rest {
                mesh.x_desc(plotters_desc(&spec.bottom, bottom_anchor));
            }
            if !pass.rest || !spec.bottom.grid {
                mesh.disable_x_mesh();
            }
            if !spec.bottom.visible {
                mesh.disable_x_axis();
            }
            if !pass.line {
                mesh.axis_style(NO_INK);
            }
            if pass.zero_ticks {
                mesh.set_all_tick_mark_size(0);
            }
            mesh.x_label_formatter(&*labels_bottom)
                .x_labels(pass.count(x_count));
            mesh.draw()?;
        }
        if custom && spec.bottom.visible {
            draw_ticks(
                canvas,
                PlotAxisSide::Bottom,
                &spec.bottom,
                &x_ticks_px,
                frame,
                graph.base,
                colors.ticks,
            )?;
        }
        if spec.bottom.visible {
            draw_minor_ticks(
                canvas,
                PlotAxisSide::Bottom,
                &spec.bottom,
                &x_minor_px,
                frame,
                graph.base,
                colors.ticks,
            )?;
        }
    }
    if overlay.is_none() {
        let colors = AxisColors::of(&spec.left, ink, &graph_inks, figure_width, graph);
        let custom = custom_ticks(&spec.left, graph.base, frame.1);
        for pass in mesh_passes(custom, spec.left.tick_labels) {
            let mut mesh = chart.configure_mesh();
            colors.apply(&mut mesh);
            mesh.disable_x_mesh().disable_x_axis();
            if pass.rest {
                mesh.y_desc(plotters_desc(&spec.left, left_anchor));
            }
            if !pass.rest || !spec.left.grid {
                mesh.disable_y_mesh();
            }
            if !spec.left.visible {
                mesh.disable_y_axis();
            }
            if !pass.line {
                mesh.axis_style(NO_INK);
            }
            if pass.zero_ticks {
                mesh.set_all_tick_mark_size(0);
            }
            mesh.y_label_formatter(&*labels_left)
                .y_labels(pass.count(y_count));
            mesh.draw()?;
        }
        if custom && spec.left.visible {
            draw_ticks(
                canvas,
                PlotAxisSide::Left,
                &spec.left,
                &y_ticks_px,
                frame,
                graph.base,
                colors.ticks,
            )?;
        }
        if spec.left.visible {
            draw_minor_ticks(
                canvas,
                PlotAxisSide::Left,
                &spec.left,
                &y_minor_px,
                frame,
                graph.base,
                colors.ticks,
            )?;
        }
    }

    // The mirror axes (#176): same scale, bounds and ticks as the bottom and
    // the left, without a title. Each repeats the colours and number size of
    // its source (#782).
    if mirror_top || mirror_right {
        let top_colors = AxisColors::of(&spec.bottom, ink, &graph_inks, figure_width, graph);
        let right_colors = AxisColors::of(&spec.left, ink, &graph_inks, figure_width, graph);
        // Plotters styles both secondary axes at once. When the two sources
        // differ, each side writes its numbers in a pass of its own with no
        // ink for the lines, and the lines and tick marks are drawn here.
        let split = mirror_top
            && mirror_right
            && (top_colors.ticks != right_colors.ticks
                || top_colors.numbers != right_colors.numbers
                || spec.bottom.tick_font() != spec.left.tick_font());
        let colors = if mirror_top {
            &top_colors
        } else {
            &right_colors
        };
        let custom_top = mirror_top && custom_ticks(&spec.top, graph.base, frame.1);
        let custom_right = mirror_right && custom_ticks(&spec.right, graph.base, frame.1);
        let custom = split || custom_top || custom_right;
        let labels =
            (mirror_top && spec.top.tick_labels) || (mirror_right && spec.right.tick_labels);
        if split {
            if labels {
                for (x, y, side_colors) in [(x_count, 0, &top_colors), (0, y_count, &right_colors)]
                {
                    let mut mesh = chart.configure_secondary_axes();
                    mesh.label_style(side_colors.tick_style.clone())
                        .axis_style(NO_INK);
                    mesh.x_label_formatter(&*labels_top).x_labels(x);
                    mesh.y_label_formatter(&*labels_right).y_labels(y);
                    mesh.draw()?;
                }
            }
            for (side, colors) in [
                (PlotAxisSide::Top, &top_colors),
                (PlotAxisSide::Right, &right_colors),
            ] {
                draw_mirror_line(canvas, side, frame, colors.ticks)?;
            }
        } else {
            for pass in mesh_passes(custom, labels) {
                let mut mesh = chart.configure_secondary_axes();
                mesh.label_style(colors.tick_style.clone())
                    .axis_style(rgba(colors.ticks));
                if !pass.line {
                    mesh.axis_style(NO_INK);
                }
                if pass.zero_ticks {
                    mesh.set_all_tick_mark_size(0);
                }
                if mirror_top {
                    mesh.x_label_formatter(&*labels_top)
                        .x_labels(pass.count(x_count));
                } else {
                    mesh.x_labels(0);
                }
                if mirror_right {
                    mesh.y_label_formatter(&*labels_right)
                        .y_labels(pass.count(y_count));
                } else {
                    mesh.y_labels(0);
                }
                mesh.draw()?;
            }
        }
        if custom {
            if mirror_top {
                draw_ticks(
                    canvas,
                    PlotAxisSide::Top,
                    &spec.top,
                    &x2_ticks_px,
                    frame,
                    graph.base,
                    top_colors.ticks,
                )?;
            }
            if mirror_right {
                draw_ticks(
                    canvas,
                    PlotAxisSide::Right,
                    &spec.right,
                    &y2_ticks_px,
                    frame,
                    graph.base,
                    right_colors.ticks,
                )?;
            }
        }
        if mirror_top {
            draw_minor_ticks(
                canvas,
                PlotAxisSide::Top,
                &spec.top,
                &x2_minor_px,
                frame,
                graph.base,
                top_colors.ticks,
            )?;
        }
        if mirror_right {
            draw_minor_ticks(
                canvas,
                PlotAxisSide::Right,
                &spec.right,
                &y2_minor_px,
                frame,
                graph.base,
                right_colors.ticks,
            )?;
        }
    }

    // The axes of a superimposed layer: each in an "axis only" area that
    // takes the edges of the plot area along the axis direction and sits in
    // its band (Plotters sticks the secondary axis to the plot area; an axis
    // further out asks for another, #168). Each axis keeps its own colors
    // (#396): the top one those of the layer's X axis (`bottom`), the right
    // one those of its Y axis (`left`). The tick settings are those of an
    // ordinary axis (#763). Plotters sizes its tick marks on the smaller side
    // of the area it draws in, here a thin strip (0 px): the length is given
    // in pixels, measured on the real plot area (`frame.1`), and the home-made
    // marks start on the line of the strip, not on the frame.
    if let Some(o) = overlay {
        // The grid of its own axes (#772): the lines Plotters gives an
        // ordinary axis (light, then bold), at the places of the tick marks,
        // projected by the secondary frame (up to a pixel off the main one).
        // Like that of an ordinary axis, it stays when the axis is hidden.
        let (main, second) = (chart.plotting_area(), chart.secondary_plotting_area());
        let coord = main.as_coord_spec();
        let grid_ink = |axis: &AxisSpec| graph_inks.axes(&axis.tick_color, ink);
        if o.x_top && spec.bottom.grid {
            let pixels = grid_points(coord.x_spec(), x_count)
                .map(|points| points.map(|v| second.map_coordinate(&(v, y_range.0)).0));
            draw_grid(
                canvas,
                PlotAxisSide::Top,
                pixels,
                frame,
                grid_ink(&spec.bottom),
            )?;
        }
        if o.y_right && spec.left.grid {
            let pixels = grid_points(coord.y_spec(), y_count)
                .map(|points| points.map(|v| second.map_coordinate(&(x_range.0, v)).1));
            draw_grid(
                canvas,
                PlotAxisSide::Right,
                pixels,
                frame,
                grid_ink(&spec.left),
            )?;
        }
        // The strips take the edges of the plot area as drawn (`frame`),
        // whatever bands surround it (axis areas, colour bars, hairlines).
        let (base_x, base_y) = area.get_base_pixel();
        let left = (frame.0 .0 - base_x).max(0) as u32;
        let top = (frame.0 .1 - base_y).max(0) as u32;
        let right = width.saturating_sub(left + frame.1 .0);
        let bottom = height.saturating_sub(top + frame.1 .1);
        let show_x = o.x_top && spec.bottom.visible && top_area > 0;
        let show_y = o.y_right && spec.left.visible && right_area > 0;
        let colors_x = AxisColors::of(&spec.bottom, ink, &graph_inks, figure_width, graph);
        let colors_y = AxisColors::of(&spec.left, ink, &graph_inks, figure_width, graph);
        let stub = 4;
        if show_x {
            let y0 = top.saturating_sub(MARGIN + top_offset + top_area);
            let h = (2 * MARGIN + top_area + stub).min(height.saturating_sub(y0));
            if h > 2 * MARGIN + top_area {
                let sub = area.clone().shrink((0, y0 as i32), (width, h));
                let mut b = ChartBuilder::on(&sub);
                b.margin(MARGIN)
                    .margin_left(left)
                    .margin_right(right)
                    .top_x_label_area_size(top_area);
                let mut axis = b
                    .build_cartesian_2d(
                        scale::TickedRange::new_scaled(x_scale, x_range, x_count, false, x_mult),
                        scale::TickedRange::new_scaled(y_scale, y_range, y_count, false, y_mult),
                    )?
                    .set_secondary_coord(
                        scale::TickedRange::new_scaled(x_scale, x_range, x_count, false, x_mult),
                        scale::TickedRange::new_scaled(y_scale, y_range, y_count, false, y_mult),
                    );
                let custom = custom_ticks(&spec.bottom, graph.base, frame.1);
                for pass in mesh_passes(custom, spec.bottom.tick_labels) {
                    let mut mesh = axis.configure_secondary_axes();
                    mesh.label_style(colors_x.tick_style.clone())
                        .axis_desc_style(colors_x.title_style.clone())
                        .axis_style(rgba(colors_x.ticks));
                    if pass.rest {
                        mesh.x_desc(plotters_desc(&spec.bottom, bottom_anchor));
                    }
                    if !pass.line {
                        mesh.axis_style(NO_INK);
                    }
                    mesh.set_all_tick_mark_size(if pass.zero_ticks {
                        0
                    } else {
                        tick_length(frame.1)
                    });
                    mesh.x_label_formatter(&*labels_bottom)
                        .x_labels(pass.count(x_count))
                        .y_labels(0);
                    mesh.draw()?;
                }
                // The strip starts on the axis line of its band.
                let strip = axis.secondary_plotting_area();
                let on_line = ((frame.0 .0, strip.get_base_pixel().1), frame.1);
                let along = |values: &[f64]| -> Vec<i32> {
                    values
                        .iter()
                        .map(|&v| strip.map_coordinate(&(v, y_range.0)).0)
                        .collect()
                };
                if custom {
                    draw_ticks(
                        canvas,
                        PlotAxisSide::Top,
                        &spec.bottom,
                        &along(&ticks_of(x_scale, x_range, x_count, x_mult)),
                        on_line,
                        graph.base,
                        colors_x.ticks,
                    )?;
                }
                draw_minor_ticks(
                    canvas,
                    PlotAxisSide::Top,
                    &spec.bottom,
                    &along(&minor_of(&spec.bottom, x_scale, x_range, x_count, x_mult)),
                    on_line,
                    graph.base,
                    colors_x.ticks,
                )?;
            }
        }
        if show_y {
            // The right edge of the "axis only" area is that of the band.
            let right_edge = left + frame.1 .0 + right_offset + right_area + MARGIN;
            let x0 = right_edge.saturating_sub(2 * MARGIN + right_area + stub);
            let w = right_edge - x0;
            if w > 2 * MARGIN + right_area {
                let sub = area.clone().shrink((x0 as i32, 0), (w, height));
                let mut b = ChartBuilder::on(&sub);
                b.margin(MARGIN)
                    .margin_top(top)
                    .margin_bottom(bottom)
                    .right_y_label_area_size(right_area);
                let mut axis = b
                    .build_cartesian_2d(
                        scale::TickedRange::new_scaled(x_scale, x_range, x_count, false, x_mult),
                        scale::TickedRange::new_scaled(y_scale, y_range, y_count, false, y_mult),
                    )?
                    .set_secondary_coord(
                        scale::TickedRange::new_scaled(x_scale, x_range, x_count, false, x_mult),
                        scale::TickedRange::new_scaled(y_scale, y_range, y_count, false, y_mult),
                    );
                let custom = custom_ticks(&spec.left, graph.base, frame.1);
                for pass in mesh_passes(custom, spec.left.tick_labels) {
                    let mut mesh = axis.configure_secondary_axes();
                    mesh.label_style(colors_y.tick_style.clone())
                        .axis_desc_style(colors_y.title_style.clone())
                        .axis_style(rgba(colors_y.ticks));
                    if pass.rest {
                        mesh.y_desc(plotters_desc(&spec.left, left_anchor));
                    }
                    if !pass.line {
                        mesh.axis_style(NO_INK);
                    }
                    mesh.set_all_tick_mark_size(if pass.zero_ticks {
                        0
                    } else {
                        tick_length(frame.1)
                    });
                    mesh.y_label_formatter(&*labels_left)
                        .y_labels(pass.count(y_count))
                        .x_labels(0);
                    mesh.draw()?;
                }
                let strip = axis.secondary_plotting_area();
                let line_x = strip.get_base_pixel().0 + strip.dim_in_pixel().0 as i32;
                let on_line = ((line_x - frame.1 .0 as i32, frame.0 .1), frame.1);
                let along = |values: &[f64]| -> Vec<i32> {
                    values
                        .iter()
                        .map(|&v| strip.map_coordinate(&(x_range.0, v)).1)
                        .collect()
                };
                if custom {
                    draw_ticks(
                        canvas,
                        PlotAxisSide::Right,
                        &spec.left,
                        &along(&ticks_of(y_scale, y_range, y_count, y_mult)),
                        on_line,
                        graph.base,
                        colors_y.ticks,
                    )?;
                }
                draw_minor_ticks(
                    canvas,
                    PlotAxisSide::Right,
                    &spec.left,
                    &along(&minor_of(&spec.left, y_scale, y_range, y_count, y_mult)),
                    on_line,
                    graph.base,
                    colors_y.ticks,
                )?;
            }
        }
    }

    // The reference lines (#665): under the series, over the grid and the axes
    // Plotters drew above. Each scale has its own list: the bottom and left
    // axes of a layer and the own axes of a superimposed layer, whose Y lines
    // stay when its axis is hidden (#754); a mirror axis has none. Positions
    // are projected like the minor ticks, by the plot area of the axis.
    {
        let ink_of = |axis: &AxisSpec| graph_inks.axes(&axis.tick_color, ink);
        let (do_x, do_y) = match overlay {
            Some(o) => (o.x_top && x_own && spec.bottom.visible, o.y_right && y_own),
            None => (true, true),
        };
        if do_x {
            let pixels: Vec<(i32, &ReferenceLine)> =
                reference_positions(&spec.bottom.reference_lines, x_scale, x_range)
                    .into_iter()
                    .map(|(t, line)| {
                        (
                            chart.plotting_area().map_coordinate(&(t, y_range.0)).0,
                            line,
                        )
                    })
                    .collect();
            draw_reference_lines(
                canvas,
                PlotAxisSide::Bottom,
                &pixels,
                frame,
                ink_of(&spec.bottom),
            )?;
        }
        if do_y {
            let pixels: Vec<(i32, &ReferenceLine)> =
                reference_positions(&spec.left.reference_lines, y_scale, y_range)
                    .into_iter()
                    .map(|(t, line)| {
                        (
                            chart.plotting_area().map_coordinate(&(x_range.0, t)).1,
                            line,
                        )
                    })
                    .collect();
            draw_reference_lines(
                canvas,
                PlotAxisSide::Left,
                &pixels,
                frame,
                ink_of(&spec.left),
            )?;
        }
    }

    // 5 — the series, in pixels.
    let plotting = chart.plotting_area();
    let origin = plotting.get_base_pixel();
    let size = plotting.dim_in_pixel();
    let screen = plotting.use_screen_coord();
    let threshold = decimate::threshold_for_width(size.0);

    // Plotters draws a vertical axis one pixel outside the area (on the left,
    // or on the right) and a horizontal axis one pixel outside it (at the
    // bottom, or at the top): the common corners of two drawn axes stay empty.
    // We fill them, for the whole cell (the plan gathers the axes of all its
    // layers), from the ordinary layer.
    if overlay.is_none() {
        let (left, right) = (origin.0 - 1, origin.0 + size.0 as i32);
        let (top, bottom) = (origin.1 - 1, origin.1 + size.1 as i32);
        let ink = rgba(AxisColors::of(&spec.bottom, ink, &graph_inks, figure_width, graph).ticks);
        for (vertical, horizontal, x, y) in [
            (plan.left, plan.bottom, left, bottom),
            (plan.right, plan.bottom, right, bottom),
            (plan.left, plan.top, left, top),
            (plan.right, plan.top, right, top),
        ] {
            if vertical && horizontal {
                // L-shaped, covering both axis lines: a simple corner point
                // would only join them diagonally.
                let along_x = if x == left { x + 1 } else { x - 1 };
                let along_y = if y == top { y + 1 } else { y - 1 };
                canvas.draw(&PathElement::new(
                    vec![(along_x, y), (x, y), (x, along_y)],
                    ink,
                ))?;
            }
        }
    }

    // How far each axis goes out of the frame (#746): the numbers Plotters was
    // given, measured in the style it wrote them in, and the tick marks.
    let reaches = {
        let x_values = ticks_of(x_scale, x_range, x_count, x_mult);
        let y_values = ticks_of(y_scale, y_range, y_count, y_mult);
        let numbers = |values: &[f64], format: &dyn Fn(&f64) -> String| -> Vec<String> {
            values.iter().map(format).collect()
        };
        let style = |axis: &AxisSpec| {
            AxisColors::of(axis, ink, &graph_inks, figure_width, graph).tick_style
        };
        let depth = |numbers: &[String], style: &TextStyle<'static>, beside: bool, gap: u32| {
            numbers_depth(&area, numbers, style, beside, gap)
        };
        let gap = 2 * tick_length(frame.1).unsigned_abs();
        let marks = |axis: &AxisSpec| marks_reach(axis, graph.base, frame.1);
        // The numbers start `gap` away from the line; the marks end before.
        let from = |numbers: &[String], marks: u32| -> u32 {
            if numbers.iter().all(String::is_empty) {
                0
            } else {
                marks.clamp(gap / 2, gap).max(1)
            }
        };
        // The numbers are centred on their ticks: the end ones go past the
        // plot area by up to half their size.
        let overhang = |values: &[f64],
                        numbers: &[String],
                        style: &TextStyle<'static>,
                        beside: bool|
         -> Result<(u32, u32), DrawingAreaErrorKind<DB::ErrorType>> {
            let (start, length) = if beside {
                (origin.1, size.1)
            } else {
                (origin.0, size.0)
            };
            let end = start + length as i32;
            let (mut before, mut after) = (0, 0);
            for (&value, number) in values.iter().zip(numbers) {
                if number.is_empty() {
                    continue;
                }
                let (width, height) = area.estimate_text_size(number, style)?;
                let plotting = chart.plotting_area();
                let (at, extent) = if beside {
                    (plotting.map_coordinate(&(x_range.0, value)).1, height)
                } else {
                    (plotting.map_coordinate(&(value, y_range.0)).0, width)
                };
                let half = extent.div_ceil(2) as i32;
                before = before.max(start - (at - half));
                after = after.max(at + half - end);
            }
            Ok((before.unsigned_abs(), after.unsigned_abs()))
        };
        let side = |values: &[f64],
                    format: &dyn Fn(&f64) -> String,
                    style: &TextStyle<'static>,
                    beside: bool,
                    marks: u32|
         -> Result<Reach, DrawingAreaErrorKind<DB::ErrorType>> {
            let numbers = numbers(values, format);
            Ok(Reach {
                depth: depth(&numbers, style, beside, gap)?.max(marks),
                labels_from: from(&numbers, marks),
                overhang: overhang(values, &numbers, style, beside)?,
            })
        };
        match overlay {
            Some(_) => Reaches {
                top: side(
                    &x_values,
                    &*labels_bottom,
                    &style(&spec.bottom),
                    false,
                    marks(&spec.bottom),
                )?,
                right: side(
                    &y_values,
                    &*labels_left,
                    &style(&spec.left),
                    true,
                    marks(&spec.left),
                )?,
                ..Reaches::default()
            },
            None => {
                let top_values = match &derived_ticks {
                    Some(ticks) => ticks.majors(),
                    None => x_values.clone(),
                };
                Reaches {
                    bottom: side(
                        &x_values,
                        &*labels_bottom,
                        &style(&spec.bottom),
                        false,
                        marks(&spec.bottom),
                    )?,
                    left: side(
                        &y_values,
                        &*labels_left,
                        &style(&spec.left),
                        true,
                        marks(&spec.left),
                    )?,
                    right: side(
                        &y_values,
                        &*labels_right,
                        &style(&spec.left),
                        true,
                        marks(&spec.right),
                    )?,
                    top: side(
                        &top_values,
                        &*labels_top,
                        &style(&spec.bottom),
                        false,
                        marks(&spec.top),
                    )?,
                }
            }
        }
    };

    let mut drawn = DrawnPanel {
        index,
        overlay,
        row: spec.row,
        column: spec.column,
        has_data: AxesWithData {
            x: x_data.is_some(),
            y: y_data.is_some(),
        },
        x_range: data_range(x_scale, x_range),
        y_range: data_range(y_scale, y_range),
        pixel_origin: origin,
        pixel_size: size,
        cell_rank: 0,
        cell_origin: cell.get_base_pixel(),
        cell_size: cell.dim_in_pixel(),
        x_scale,
        y_scale,
        drawn_series: 0,
        broken_series: 0,
        unknown_series: 0,
        legend_entries: 0,
        decimated_points: 0,
        hidden_points: HiddenPoints::default(),
        axis_areas: AxisAreas {
            bottom: AxisArea {
                size: x_area,
                reach: reaches.bottom.depth.min(x_area),
                labels_from: reaches.bottom.labels_from,
                overhang: reaches.bottom.overhang,
                offset: 0,
            },
            left: AxisArea {
                size: y_area,
                reach: reaches.left.depth.min(y_area),
                labels_from: reaches.left.labels_from,
                overhang: reaches.left.overhang,
                offset: 0,
            },
            right: AxisArea {
                size: right_area,
                reach: reaches.right.depth.min(right_area),
                labels_from: reaches.right.labels_from,
                overhang: reaches.right.overhang,
                offset: if overlay.is_some() { right_offset } else { 0 },
            },
            top: AxisArea {
                size: top_area,
                reach: reaches.top.depth.min(top_area),
                labels_from: reaches.top.labels_from,
                overhang: reaches.top.overhang,
                offset: if overlay.is_some() { top_offset } else { 0 },
            },
        },
        annotations: Vec::new(),
        shapes: Vec::new(),
        legend_above_objects: false,
        figure_legend: false,
        series_geometry: Vec::new(),
        texts: Vec::new(),
        legend_rows: Vec::new(),
    };

    // The axis titles in their default place: approximate position (Plotters
    // places them against the outer edge of the tick area), enough to pick
    // them and to start from there when they are moved (issue #53).
    let (plot_x, plot_y) = (origin.0 as f64, origin.1 as f64);
    let (plot_w, plot_h) = (size.0 as f64, size.1 as f64);
    // `side` is the axis of the spec, `place` the edge where it is displayed
    // (a superimposed layer puts its X axis at the top and its Y axis on the
    // right, #167).
    let placed: [(
        &AxisSpec,
        Option<TextAnchor>,
        PlotAxisSide,
        PlotAxisSide,
        u32,
    ); 2] = match overlay {
        Some(_) => [
            (
                &spec.bottom,
                bottom_anchor,
                PlotAxisSide::Bottom,
                PlotAxisSide::Top,
                top_area,
            ),
            (
                &spec.left,
                left_anchor,
                PlotAxisSide::Left,
                PlotAxisSide::Right,
                right_area,
            ),
        ],
        None => [
            (
                &spec.bottom,
                bottom_anchor,
                PlotAxisSide::Bottom,
                PlotAxisSide::Bottom,
                x_area,
            ),
            (
                &spec.left,
                left_anchor,
                PlotAxisSide::Left,
                PlotAxisSide::Left,
                y_area,
            ),
        ],
    };
    for (axis, anchor, side, place, area_size) in placed {
        let label = axis.display_label();
        if !axis.title_visible || label.is_empty() || anchor.is_some() || area_size == 0 {
            continue;
        }
        let colors = AxisColors::of(axis, ink, &graph_inks, figure_width, graph);
        let text_size = area.estimate_text_size(&label, &colors.title_style)?;
        let half = text_size.1 as f64 / 2.0;
        let area_size = area_size as f64;
        // A stacked superimposed-layer axis (#168) is shifted outward.
        let shift = match (overlay.is_some(), place) {
            (true, PlotAxisSide::Top) => top_offset as f64,
            (true, PlotAxisSide::Right) => right_offset as f64,
            _ => 0.0,
        };
        let (center, rotation) = match place {
            PlotAxisSide::Left => ((plot_x - area_size + half, plot_y + plot_h / 2.0), 90.0),
            PlotAxisSide::Right => (
                (
                    plot_x + plot_w + shift + area_size - half,
                    plot_y + plot_h / 2.0,
                ),
                -90.0,
            ),
            PlotAxisSide::Top => (
                (plot_x + plot_w / 2.0, plot_y - shift - area_size + half),
                0.0,
            ),
            PlotAxisSide::Bottom => (
                (plot_x + plot_w / 2.0, plot_y + plot_h + area_size - half),
                0.0,
            ),
        };
        texts.push(DrawnText {
            target: TextTarget::AxisTitle { panel: index, side },
            center,
            size: text_size,
            rotation,
            anchored: false,
        });
    }

    // The title of a derived top axis (#657), in its default place: written
    // here, in the colours of the top axis, and listed for the pick like the
    // others.
    if derived_top.is_some() && top_area > 0 && top_anchor.is_none() {
        let axis = &spec.top;
        let label = axis.display_label();
        if axis.title_visible && !label.is_empty() {
            let colors = AxisColors::of(axis, ink, &graph_inks, figure_width, graph);
            let text_size = area.estimate_text_size(&label, &colors.title_style)?;
            let center = (
                plot_x + plot_w / 2.0,
                plot_y - f64::from(top_area) + text_size.1 as f64 / 2.0,
            );
            let measured = draw_centered_text(
                canvas,
                &label,
                &colors.title_style,
                0.0,
                (center.0 as i32, center.1 as i32),
            )?;
            texts.push(DrawnText {
                target: TextTarget::AxisTitle {
                    panel: index,
                    side: PlotAxisSide::Top,
                },
                center,
                size: measured,
                rotation: 0.0,
                anchored: false,
            });
        }
    }

    // The plot rectangle, in pixels: it is against this that the segments of
    // a curve are clipped before `paint::polyline` (see `crate::clip`), and
    // not against the framing in data — a logarithmic axis would not be
    // linear there (head doc of `clip`).
    let bounds = PixelBounds::of_panel(origin, size);

    for (rank, series) in source.iter().copied().zip(&mut prepared) {
        if series.broken {
            drawn.broken_series += 1;
            continue;
        }
        if series.unknown_type {
            drawn.unknown_series += 1;
            continue;
        }
        // Counted before the empty-geometry test: a series whose every point
        // is hidden has an empty geometry.
        let horizontal = overlay.is_some_and(|o| o.x_top);
        let vertical_right = overlay.is_some_and(|o| o.y_right);
        drawn.hidden_points.total += series.hidden;
        if horizontal {
            drawn.hidden_points.top += series.hidden_x;
            drawn.hidden_points.of_top += series.considered_x;
        } else {
            drawn.hidden_points.bottom += series.hidden_x;
            drawn.hidden_points.of_bottom += series.considered_x;
        }
        if vertical_right {
            drawn.hidden_points.right += series.hidden_y;
            drawn.hidden_points.of_right += series.considered_y;
        } else {
            drawn.hidden_points.left += series.hidden_y;
            drawn.hidden_points.of_left += series.considered_y;
        }
        if series.geometry.is_empty() {
            continue;
        }
        let (removed, mut geometry) = paint_series(
            &screen,
            |point| chart.plotting_area().map_coordinate(&point),
            series,
            threshold,
            (x_range, y_range),
            bounds,
            ink,
        )?;
        geometry.index = rank;
        drawn.series_geometry.push(geometry);
        series.decimated = removed;
        drawn.decimated_points += removed;
        drawn.drawn_series += 1;
    }

    // 6 — the legend, on top, and measured like the axes.
    let projection = Projection {
        origin,
        size,
        ranges: Ranges {
            x: (x_scale, x_range),
            y: (y_scale, y_range),
        },
    };
    // A dragged legend hangs on the plot frame (#663); a legend still
    // anchored in data (a file not converted yet, e.g. a plain load for a
    // CLI export) is drawn at its projected centre; else at its corner.
    let legend_place = if !spec.legend.visible {
        legend::LegendPlace::Corner
    } else if let Some(offset) = spec.legend.offset.filter(|o| o.is_finite()) {
        legend::LegendPlace::Offset {
            corner: offset.corner,
            dx: offset.x.round() as i32,
            dy: offset.y.round() as i32,
        }
    } else if let Some(centre) =
        usable_anchor(spec.legend.legacy_anchor).and_then(|anchor| projection.pixel(anchor))
    {
        legend::LegendPlace::Centre(centre)
    } else {
        legend::LegendPlace::Corner
    };
    // The curves of the superimposed layers follow, layer by layer (#172),
    // each with its own layer and rank: their lines are picked like the
    // others (#771).
    let (curves, entries): (Vec<SeriesRef>, Vec<Prepared<'a>>) = source
        .into_iter()
        .map(|rank| SeriesRef::new(index, rank))
        .zip(prepared)
        .chain(
            layer_curves
                .into_iter()
                .zip(layers.into_iter().flat_map(|(_, series)| series)),
        )
        .filter(|(_, series)| series.in_legend())
        .unzip();
    let legend_ink = graph_inks.text(&spec.legend.color, ink);
    let pending = PendingLegend {
        spec: spec.legend.with_base(graph.base),
        entries,
        curves: curves.into_iter().map(|curve| vec![curve]).collect(),
        text: legend::LegendText {
            typed: font_style(
                &spec.legend.font,
                graph.base_size(TextRole::Label),
                graph,
                legend_ink,
                canvas.dim_in_pixel().0,
            ),
            literal: crate::formula::with_face(
                literal_style_font(
                    spec.legend
                        .font
                        .resolved_size(graph, graph.base_size(TextRole::Label)),
                    legend_ink,
                    spec.legend.font.resolved_family(graph),
                ),
                (spec.legend.font.is_bold(), spec.legend.font.is_italic()),
            ),
        },
        colors: legend::LegendColors {
            // Automatic background = the panel's (#507).
            background: rgba_or(&spec.legend.background, background),
            ink,
            frame: crate::color::rgb_or(&spec.legend.frame_color, ink),
        },
        place: legend_place,
        margin: stokesforge_plot::LegendSpec::margin_px(graph.base),
        origin,
        size,
        at: texts.len(),
    };
    // Without a layer over this one, the legend is painted here, under the
    // colour bar, the moved titles and the free texts; else [`draw_on`]
    // paints it after the last of those layers.
    let pending = if overlay.is_some() {
        // An axis layer has no legend: its plot's one lists its curves (#775).
        None
    } else if legend_overlays.is_empty() && !defer_legend {
        texts.extend(pending.paint(canvas, figure_texts, &mut drawn)?);
        None
    } else {
        Some(pending)
    };

    // The colour bar (#499), after the legend.
    if let Some(bar) = spec.color_bar_in_order().filter(|bar| bar.visible) {
        let bar = &*bar;
        let segments = crate::color_bar::bar_segments(panel);
        let bar_ink = graph_inks.text("", ink);
        // The bar's own font, its empty fields following the legend's (#614).
        let bar_font = bar.shown_font(&spec.legend.font);
        let placed = crate::color_bar::draw(
            canvas,
            bar,
            &bar_font,
            graph,
            &segments,
            &crate::color_bar::BarFrame {
                frame: (origin, size),
                outside: (
                    origin.0 + size.0 as i32 + right_label_area as i32 - tuck.1 as i32
                        + bar_offset.1 as i32,
                    origin.1 + size.1 as i32 + x_label_area as i32 - tuck.0 as i32
                        + bar_offset.0 as i32,
                ),
                reserved: true,
                center: usable_anchor(bar.anchor).and_then(|anchor| projection.pixel(anchor)),
            },
            &{
                let (small, tick) = crate::color_bar::label_styles(&bar_font, graph, bar_ink);
                crate::color_bar::BarStyles {
                    rich: font_style(
                        &bar_font,
                        graph.base_size(TextRole::AxisTitle),
                        graph,
                        bar_ink,
                        canvas.dim_in_pixel().0,
                    ),
                    small,
                    tick,
                    ink,
                }
            },
        )?;
        if let Some(((left, top), (width, height))) = placed {
            texts.push(DrawnText {
                target: TextTarget::ColorBar { panel: index },
                center: (
                    left as f64 + width as f64 / 2.0,
                    top as f64 + height as f64 / 2.0,
                ),
                size: (width, height),
                rotation: 0.0,
                anchored: usable_anchor(bar.anchor).is_some(),
            });
        }
    }

    // The moved titles, placed on their anchor (issue #53): on top of the
    // series and the legend, like the free texts right after.
    let centered = |anchor: TextAnchor| {
        projection.pixel(anchor).unwrap_or((
            origin.0 + (size.0 / 2) as i32,
            origin.1 + (size.1 / 2) as i32,
        ))
    };
    if let Some(anchor) = panel_title_anchor {
        let pixel = centered(anchor);
        let measured = draw_centered_text(canvas, &spec.title, &title_style, 0.0, pixel)?;
        texts.push(DrawnText {
            target: TextTarget::PanelTitle { panel: index },
            center: (pixel.0 as f64, pixel.1 as f64),
            size: measured,
            rotation: 0.0,
            anchored: true,
        });
    }
    for (axis, anchor, side, rotation) in [
        (&spec.bottom, bottom_anchor, PlotAxisSide::Bottom, 0.0),
        (&spec.left, left_anchor, PlotAxisSide::Left, 90.0),
        (&spec.right, right_anchor, PlotAxisSide::Right, -90.0),
        (&spec.top, top_anchor, PlotAxisSide::Top, 0.0),
    ] {
        let Some(anchor) = anchor else { continue };
        let pixel = centered(anchor);
        let colors = AxisColors::of(axis, ink, &graph_inks, figure_width, graph);
        let measured = draw_centered_text(
            canvas,
            &axis.display_label(),
            &colors.title_style,
            rotation,
            pixel,
        )?;
        texts.push(DrawnText {
            target: TextTarget::AxisTitle { panel: index, side },
            center: (pixel.0 as f64, pixel.1 as f64),
            size: measured,
            rotation,
            anchored: true,
        });
    }
    drawn.texts = texts;

    let ranges = Ranges {
        x: (x_scale, x_range),
        y: (y_scale, y_range),
    };

    // 6 bis — the graphic objects (issue #76), from bottom to top, under the
    // free texts. Projected without a test of membership in the framing: a
    // rectangle that overflows the zoom is clipped, not omitted. A fixed one
    // (#775) counts from the plot area and is never clipped by it. Painted by
    // [`draw_on`], at once or after the curves of the whole plot.
    let pixel_of = |corner: Option<stokesforge_plot::LegendPosition>, x: f64, y: f64| {
        if let Some(corner) = corner {
            if !(x.is_finite() && y.is_finite()) {
                return None;
            }
            let (x, y) = crate::interact::corner_to_pixel(
                corner,
                (f64::from(origin.0), f64::from(origin.1)),
                (f64::from(size.0), f64::from(size.1)),
                (x, y),
            );
            return Some((x.round() as i32, y.round() as i32));
        }
        let point = ranges.forward(x, y)?;
        Some(chart.plotting_area().map_coordinate(&point))
    };
    let mut objects = PendingObjects {
        layer: index,
        ink,
        shapes: Vec::new(),
        texts: Vec::new(),
    };
    for (index, shape) in spec.shapes.iter().enumerate() {
        if !shape.visible || !shape.is_finite() {
            continue;
        }
        let corner = shape.frame_corner;
        let (Some(a), Some(b)) = (
            pixel_of(corner, shape.x1, shape.y1),
            pixel_of(corner, shape.x2, shape.y2),
        ) else {
            continue;
        };
        let fixed = corner.is_some();
        objects.shapes.push(PendingShape {
            area: if fixed {
                canvas.clone()
            } else {
                screen.clone()
            },
            bounds: bounds.filter(|_| !fixed),
            spec: shape,
            drawn: crate::shapes::DrawnShape {
                index,
                kind: shape.kind,
                p1: (a.0 as f64, a.1 as f64),
                p2: (b.0 as f64, b.1 as f64),
                filled: shape.kind.is_closed() && parse_hex(&shape.fill_color).is_some(),
                width: shape.effective_width(),
                fixed,
            },
        });
    }

    // 7 — the free texts, on the very top (issue #35). Like an anchored
    // title, they are not bounded to the framing: a text placed in the
    // margins is still drawn (#163).
    for (index, annotation) in spec.annotations.iter().enumerate() {
        if !annotation.visible {
            continue;
        }
        if let Some(pixel) = pixel_of(annotation.frame_corner, annotation.x, annotation.y) {
            objects.texts.push((index, annotation, pixel));
        }
    }

    // R7: the crosshair, the elastic zoom rectangle and point picking are
    // painted **on top of** what precedes, and above all on top of the
    // `Shape` cache — so not here, lest the whole pipeline be replayed at each
    // mouse move (`architecture-choisie.md` §4.2, task 7.3).
    let frame = BaseFrame {
        area,
        x_range,
        y_range,
        x_scale,
        y_scale,
        x_count,
        y_count,
        x_side,
        y_side,
    };
    Ok((drawn, projection, frame, pending, objects))
}

/// The framings of a panel, in the transformed space, with their scale —
/// enough to project a data point like a series.
struct Ranges {
    x: (AxisTransform, (f64, f64)),
    y: (AxisTransform, (f64, f64)),
}

impl Ranges {
    /// The point `(x, y)` in the transformed space, **without** a test of
    /// membership in the framing (graphic objects #76, free texts #163);
    /// `None` only if the scale cannot represent it (≤ 0 on a log axis).
    fn forward(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        Some((scale::forward(self.x.0, x)?, scale::forward(self.y.0, y)?))
    }
}

/// Draws a free text centered on `pixel`, and returns what was drawn.
///
/// Entered rich text (Typst), rotated by Typst at a free angle
/// ([`crate::formula::rotated_family`]). The reported size is that of the
/// **straight** text, measured by the same path: the pickable rectangle is
/// this rectangle, rotated around the center.
fn draw_annotation<DB: DrawingBackend>(
    screen: &DrawingArea<DB, Shift>,
    annotation: &stokesforge_plot::AnnotationSpec,
    index: usize,
    pixel: plotters_backend::BackendCoord,
    ink: (u8, u8, u8),
    graph: GraphText<'_>,
    graph_inks: &GraphInks,
) -> Result<Option<DrawnAnnotation>, DrawingAreaErrorKind<DB::ErrorType>> {
    if annotation.text.is_empty() {
        return Ok(None);
    }
    let color = graph_inks.text(&annotation.color, ink);
    let size = annotation.resolved_size(graph);
    let rotation = annotation.effective_rotation();
    // A fixed width (fraction of the figure, capped to it) makes the text wrap
    // in a box of this width (#244).
    let layout = annotation.effective_width().map(|fraction| {
        (
            // Rounded to the pixel: the style's family name is retained
            // forever (`formula::interned`), one width per value.
            (fraction * f64::from(screen.dim_in_pixel().0))
                .round()
                .max(1.0),
            annotation.align,
        )
    });
    let (width, height) = draw_centered_text(
        screen,
        &annotation.text,
        &crate::formula::rich_style_layout(size, color, annotation.resolved_family(graph), layout),
        rotation,
        pixel,
    )?;
    Ok(Some(DrawnAnnotation {
        index,
        center: (pixel.0 as f64, pixel.1 as f64),
        size: (width, height),
        rotation,
    }))
}

/// Paints the error-bar whiskers of a series (any type that carries them,
/// #360) and records their clipped pixel segments for selection.
fn paint_whiskers<DB: DrawingBackend>(
    screen: &DrawingArea<DB, Shift>,
    whiskers: &[crate::series::Whisker],
    map: &impl Fn((f64, f64)) -> plotters_backend::BackendCoord,
    series: &Prepared<'_>,
    bounds: Option<PixelBounds>,
    geometry: &mut crate::series_selection::DrawnSeries,
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    if whiskers.is_empty() {
        return Ok(());
    }
    let line = series.line();
    // Clipped in pixels (#690): a whisker leaving the plot area is cut at the
    // edge, and carries a cap only at an end the clip did not move.
    let mut segments: Vec<paint::WhiskerSegment> = Vec::with_capacity(whiskers.len());
    for (from, to) in whiskers {
        let (a, b) = (map(*from), map(*to));
        match bounds {
            Some(bounds) => {
                let (fa, fb) = ((a.0 as f64, a.1 as f64), (b.0 as f64, b.1 as f64));
                if let Some((ca, cb)) = clip::clip_segment(bounds, fa, fb) {
                    let round = |p: (f64, f64)| (p.0.round() as i32, p.1.round() as i32);
                    segments.push((round(ca), round(cb), ca == fa, cb == fb));
                }
            }
            None => segments.push((a, b, true, true)),
        }
    }
    if series.stale {
        paint::whiskers(screen, &segments, &paint::grayed(&line))?;
    } else {
        paint::whiskers(screen, &segments, &line)?;
    }
    geometry
        .whiskers
        .extend(segments.iter().map(|&(a, b, _, _)| (a, b)));
    Ok(())
}

/// Paints a prepared series, and returns the number of points that
/// decimation removed.
fn paint_series<DB: DrawingBackend>(
    screen: &DrawingArea<DB, Shift>,
    map: impl Fn((f64, f64)) -> plotters_backend::BackendCoord,
    series: &Prepared<'_>,
    threshold: usize,
    ranges: ((f64, f64), (f64, f64)),
    bounds: Option<PixelBounds>,
    ink: (u8, u8, u8),
) -> Result<(usize, crate::series_selection::DrawnSeries), DrawingAreaErrorKind<DB::ErrorType>> {
    let mut geometry = crate::series_selection::DrawnSeries::default();
    let spec = series.spec;
    let line = series.line();
    let symbol = series.symbol();
    match &series.geometry {
        Geometry::Nothing => Ok((0, geometry)),
        Geometry::Bars { bars, whiskers } => {
            // The baseline of a bar is zero when the axis can represent it,
            // and the bottom of the framing otherwise — on a logarithmic
            // scale, zero has no place.
            let baseline = scale_baseline(ranges.1);
            // A bar whose whole rectangle lies outside the plot area is not
            // painted (#690): it would otherwise flatten onto the frame.
            let rects: Vec<_> = bars
                .iter()
                .map(|(left, right, top)| (map((*left, *top)), map((*right, baseline))))
                .filter(|&(a, b)| {
                    bounds.is_none_or(|bounds| {
                        (a.0.max(b.0) as f64) >= bounds.x_min
                            && (a.0.min(b.0) as f64) <= bounds.x_max
                            && (a.1.max(b.1) as f64) >= bounds.y_min
                            && (a.1.min(b.1) as f64) <= bounds.y_max
                    })
                })
                .collect();
            if series.stale {
                paint::bars(screen, &rects, &paint::grayed(&line), ink)?;
            } else {
                paint::bars(screen, &rects, &line, ink)?;
            }
            // `a` is the corner on the value side, `b` the corner on the
            // baseline side: the free end of the bar (the place of its
            // selection handle, #98) is read before the rectangle is normalized.
            (geometry.bars, geometry.bar_tips) = rects
                .into_iter()
                .filter_map(|(a, b)| {
                    let (mut left, mut right) = (a.0.min(b.0), a.0.max(b.0));
                    let (mut top, mut bottom) = (a.1.min(b.1), a.1.max(b.1));
                    if let Some(bounds) = bounds {
                        left = left.max(bounds.x_min as i32);
                        right = right.min(bounds.x_max as i32);
                        top = top.max(bounds.y_min as i32);
                        bottom = bottom.min(bounds.y_max as i32);
                    }
                    // `clamp` only once the rectangle is judged non-empty: it
                    // panics on inverted bounds.
                    (left <= right && top <= bottom).then(|| {
                        let tip = ((left + right) / 2, a.1.clamp(top, bottom));
                        (((left, top), (right, bottom)), tip)
                    })
                })
                .unzip();
            paint_whiskers(screen, whiskers, &map, series, bounds, &mut geometry)?;
            if series.stale {
                if let Some(&tip) = geometry.bar_tips.last() {
                    paint::stale_marker(screen, stale_marker_at(tip, bounds))?;
                }
            }
            Ok((0, geometry))
        }
        Geometry::Curve {
            points,
            rows,
            whiskers,
        } => {
            // Decimating a series with whiskers would dissociate the error
            // bars from their points; decimating a scatter without a line
            // makes no sense either, LTTB reasoning along a path.
            let decimable =
                spec.plot_type.draws_line() && whiskers.is_empty() && points.len() > threshold;
            let decimated = decimable.then(|| decimate::lttb(points, threshold));
            let drawn_points: &[(f64, f64)] = decimated.as_deref().unwrap_or(points);
            let removed = points.len() - drawn_points.len();

            if spec.plot_type.draws_line() && spec.line.style != stokesforge_plot::LineStyle::None {
                // Plotters' integer endpoints fix the frame (last pixel
                // included, inverted Y axis). Interpolating in the already
                // transformed space avoids its per-vertex rounding: when
                // zooming out, this made steps on the Jasco spectrum (#150).
                let (xr, yr) = ranges;
                let a = map((xr.0, yr.0));
                let b = map((xr.1, yr.1));
                let precise: Vec<_> = drawn_points
                    .iter()
                    .map(|&(x, y)| {
                        (
                            a.0 as f64 + (x - xr.0) / (xr.1 - xr.0) * (b.0 - a.0) as f64,
                            a.1 as f64 + (y - yr.0) / (yr.1 - yr.0) * (b.1 - a.1) as f64,
                        )
                    })
                    .collect();
                // Geometric clipping against the plot rectangle, **before**
                // `paint::polyline_f64`: a segment that crosses the panel is
                // cut at the real intersection rather than brought back onto
                // the edge per component (the defect documented at the top of
                // `crate::paint`, fixed by `crate::clip`). With a framing
                // that does not overflow the data, each segment stays entirely
                // inside `bounds` and this clipping changes nothing:
                // `clip_segment` then returns the segment as is.
                match bounds {
                    Some(bounds) => {
                        for run in clip::clip_polyline_f64(bounds, &precise) {
                            paint::polyline_f64(screen, &run, &line, series.stale)?;
                            geometry.paths.push(quantized_path(&run));
                        }
                    }
                    None => {
                        paint::polyline_f64(screen, &precise, &line, series.stale)?;
                        geometry.paths.push(quantized_path(&precise));
                    }
                }
            }
            paint_whiskers(screen, whiskers, &map, series, bounds, &mut geometry)?;
            if spec.plot_type.draws_symbols()
                && spec.symbol.shape != stokesforge_plot::SymbolShape::None
            {
                // Density 1 keeps the decimated points, as before (#547);
                // above 1 the symbols are picked by data row among all the
                // points, so a decimated curve keeps the same symbols.
                let every = spec.symbol.every;
                let thinned;
                let symbol_points: &[(f64, f64)] = if every == stokesforge_plot::SymbolEvery::ONE {
                    drawn_points
                } else {
                    thinned = series::thin_symbols(points, rows, every);
                    &thinned
                };
                // Symbols outside the plot area are left out (#690), in
                // pixels after `map`: painted = selectable. Never in data
                // space (invariant 10).
                let mapped: Vec<_> = symbol_points
                    .iter()
                    .map(|point| map(*point))
                    .filter(|&(x, y)| {
                        bounds.is_none_or(|b| {
                            x as f64 >= b.x_min
                                && x as f64 <= b.x_max
                                && y as f64 >= b.y_min
                                && y as f64 <= b.y_max
                        })
                    })
                    .collect();
                paint::symbols(screen, &mapped, &symbol, series.stale)?;
                geometry.points = mapped;
            }
            if series.stale {
                if let Some(&last) = drawn_points.last() {
                    paint::stale_marker(screen, stale_marker_at(map(last), bounds))?;
                }
            }
            Ok((removed, geometry))
        }
    }
}

/// Where to put the marker of an out-of-date series: just above its last
/// point (it does not hide it), brought back into the plot rectangle.
fn stale_marker_at(point: (i32, i32), bounds: Option<PixelBounds>) -> (i32, i32) {
    const INSET: i32 = 10;
    let (x, y) = (point.0, point.1 - 12);
    match bounds {
        Some(b) => (
            x.clamp(
                b.x_min as i32 + INSET,
                (b.x_max as i32 - INSET).max(b.x_min as i32 + INSET),
            ),
            y.clamp(
                b.y_min as i32 + INSET,
                (b.y_max as i32 - INSET).max(b.y_min as i32 + INSET),
            ),
        ),
        None => (x, y),
    }
}

/// Picking geometry identical to the vertices actually sent to the backend
/// (sixteenths of a pixel), rather than a second integer rounding.
fn quantized_path(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    points
        .iter()
        .copied()
        .map(|p| crate::subpixel::decode(crate::subpixel::encode(p)))
        .collect()
}

/// The baseline of the bars, in the transformed space.
fn scale_baseline((low, high): (f64, f64)) -> f64 {
    let (bottom, top) = if low <= high {
        (low, high)
    } else {
        (high, low)
    };
    0.0f64.clamp(bottom, top)
}

/// The series an axis of a layer frames: those of the layer, then those of the
/// layers over it that follow this axis, not `has_own` one (#769).
fn framed_by<'a, 's>(
    own: &'a [Prepared<'s>],
    layers: &'a [(OverlaySpec, Vec<Prepared<'s>>)],
    has_own: fn(OverlaySpec) -> bool,
) -> Vec<&'a Prepared<'s>> {
    let followers = layers
        .iter()
        .filter(|(overlay, _)| !has_own(*overlay))
        .flat_map(|(_, series)| series);
    own.iter().chain(followers).collect()
}

/// True if at least one series rests on a baseline.
fn needs_baseline(prepared: &[&Prepared<'_>]) -> bool {
    prepared
        .iter()
        .any(|series| series.geometry.needs_baseline())
}

/// Extent of a set of prepared series.
fn extent_of(
    prepared: &[&Prepared<'_>],
    extent: impl Fn(&Geometry, scale::Side) -> Option<(f64, f64)>,
    scale: AxisTransform,
) -> Option<(f64, f64)> {
    let all = extent_on(prepared, &extent, scale::Side::Both)?;
    // A reciprocal axis frames one side of its pole: the positive one when
    // some data lies on it, and the rest is hidden (invariant 10, #656).
    match scale::Side::of(scale, all.0) {
        scale::Side::Both => Some(all),
        side => extent_on(prepared, &extent, side),
    }
}

/// The side of its pole a reciprocal axis shows (#684), `Both` when the scale
/// has no pole. An axis that follows another layer's takes that layer's side
/// instead. A
/// typed or frozen range lies on one side of the pole (a range across it is
/// refused): that is the side shown, and the points on the other one are
/// hidden by the pole. Under Auto it is the side [`extent_of`] picks from the
/// data. A point outside a range on the shown side is not hidden by a pole.
fn framed_side(
    prepared: &[&Prepared<'_>],
    extent: impl Fn(&Geometry, scale::Side) -> Option<(f64, f64)>,
    spec: &AxisSpec,
    scale: AxisTransform,
) -> scale::Side {
    if let Some(((low, _), _)) = explicit_range(spec, scale) {
        return scale::Side::of(scale, low);
    }
    extent_on(prepared, &extent, scale::Side::Both)
        .map_or(scale::Side::Both, |all| scale::Side::of(scale, all.0))
}

/// [`extent_of`] on one side of the pole.
fn extent_on(
    prepared: &[&Prepared<'_>],
    extent: &impl Fn(&Geometry, scale::Side) -> Option<(f64, f64)>,
    side: scale::Side,
) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut seen = false;
    for series in prepared {
        if series.broken {
            continue;
        }
        if let Some((low, high)) = extent(&series.geometry, side) {
            min = min.min(low);
            max = max.max(high);
            seen = true;
        }
    }
    seen.then_some((min, max))
}

/// The written framing of an axis, if complete and representable on `scale`:
/// its bounds in the transformed space, low first, and whether it was written
/// from high to low (the axis is then drawn reversed). The one reading of
/// `range_min` / `range_max`, shared by [`axis_range`] and [`edge_reserves`].
fn explicit_range(spec: &AxisSpec, scale: AxisTransform) -> Option<((f64, f64), bool)> {
    if !spec.has_explicit_range() {
        return None;
    }
    match (spec.range_min, spec.range_max) {
        (Some(min), Some(max))
            if min.is_finite()
                && max.is_finite()
                && min != max
                // On the same side of a pole, inside the domain.
                && scale.accepts_range((min, max)) =>
        {
            let (low, high) = (min.min(max), min.max(max));
            match (scale::forward(scale, low), scale::forward(scale, high)) {
                (Some(low), Some(high)) if low != high => Some(((low, high), min > max)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Bounds of an axis, in the transformed space.
///
/// The explicit framing of the spec takes precedence if it is complete **and**
/// representable on the chosen scale; otherwise the extent of the data;
/// otherwise `0..1`. A framing "from 800 to 400" (`range_min > range_max`)
/// draws the axis reversed, like [`AxisSpec::inverted`]: the two do not add up.
fn axis_range(
    spec: &AxisSpec,
    scale: AxisTransform,
    data: Option<(f64, f64)>,
    with_baseline: bool,
    role: AxisRole,
    margins: AutoMargins,
) -> (f64, f64) {
    let explicit = explicit_range(spec, scale);
    let reversed = explicit.is_some_and(|(_, reversed)| reversed);
    let explicit = explicit.map(|(range, _)| range);

    let (min, max) = match explicit {
        Some(range) => range,
        None => padded(
            scale,
            data,
            with_baseline,
            role,
            margins,
            spec.inverted || reversed,
        ),
    };
    if spec.inverted || reversed {
        (max, min)
    } else {
        (min, max)
    }
}

/// The extent of the data, widened by what it takes to be a framing: the
/// one rule of [`framing::auto_frame`] (#529), shared with the analysis
/// preview. `inverted` says the axis is drawn reversed, so that `Bottom` and
/// `Top` stay the edges of the frame.
fn padded(
    scale: AxisTransform,
    data: Option<(f64, f64)>,
    with_baseline: bool,
    role: AxisRole,
    margins: AutoMargins,
    inverted: bool,
) -> (f64, f64) {
    // A bar that does not show where it starts lies about its height.
    let baseline = if with_baseline {
        scale::forward(scale, 0.0)
    } else {
        None
    };
    framing::auto_frame(scale, role, margins, inverted, data, baseline)
}

/// Puts a transformed interval back into the data space, to be reported to
/// the caller.
fn data_range(scale: AxisTransform, (low, high): (f64, f64)) -> (f64, f64) {
    (scale::inverse(scale, low), scale::inverse(scale, high))
}

/// Effective tick area: the requested one, capped at a third of the available
/// dimension, zero if the axis is hidden.
fn label_area(visible: bool, wanted: u32, available: u32) -> u32 {
    if !visible {
        return 0;
    }
    wanted.min(available / 3)
}

/// The style of the **ticks**, at the given size and in the given color
/// (opacity included): laid out by `epaint`, never by Typst. Titles, axis
/// titles and legend take [`rich_style`] (issue #32).
pub(crate) fn text_style(size: f64, color: (u8, u8, u8, u8)) -> TextStyle<'static> {
    (FONT_FAMILY, size).into_font().color(&rgba(color))
}

/// The style of the **ticks** under the graph settings (#545): the size of
/// `font` when set by hand on the axis (absolute), else the Auto size of the
/// tick numbers times the graph scale, in the family of `font`, else in the
/// graph font (#756). Without a family nor a face this is [`text_style`] (laid
/// out by `epaint`, never by Typst, so an untouched graph keeps its pixels);
/// with one, the numbers are laid out like a colour-bar tick, as literal text
/// ([`crate::formula::literal_style_font`]), in bold and italic as asked.
pub(crate) fn tick_style(
    graph: GraphText<'_>,
    font: &stokesforge_plot::TextFont,
    color: (u8, u8, u8, u8),
) -> TextStyle<'static> {
    let size = graph.size(font.size, graph.base_size(TextRole::Label));
    let face = (font.is_bold(), font.is_italic());
    match font.resolved_family(graph) {
        None if face == (false, false) => text_style(size, color),
        family => crate::formula::with_face(
            crate::formula::literal_style_font(size, color, family),
            face,
        ),
    }
}

/// The text a tick font is compared on ([`face_room`]): a wide number.
const TICK_SAMPLE: &str = "-8888.8";

/// Room the numbers of `axis` need beyond what their size asks (#756), because
/// of their own family, bold or italic: the growth of a fixed sample, its
/// width beside a vertical axis, its height along a horizontal one, both
/// measured by Typst. Zero without any of the three, so that the bands of an
/// unstyled graph do not move. It never follows the data. Which bands get it
/// is [`CellPlan::add`]'s: the numbers may be written by a mirror alone.
fn face_room<DB: DrawingBackend>(
    axis: &AxisSpec,
    graph: GraphText<'_>,
    beside: bool,
    probe: &DrawingArea<DB, Shift>,
) -> u32 {
    let font = axis.tick_font();
    let own = !font.family.trim().is_empty() || font.is_bold() || font.is_italic();
    if !own {
        return 0;
    }
    let size = graph.size(font.size, graph.base_size(TextRole::Label));
    let plain = crate::formula::literal_style_font(size, (0, 0, 0, 255), graph.family);
    let styled = tick_style(graph, &font, (0, 0, 0, 255));
    let extent = |style: &TextStyle<'static>| {
        probe
            .estimate_text_size(TICK_SAMPLE, style)
            .map_or(0, |(width, height)| if beside { width } else { height })
    };
    extent(&styled).saturating_sub(extent(&plain))
}

/// Extra room a text asks above today's, in pixels: `base` grown by the ratio
/// of the resolved `size` to the built-in one, never shrunk (a smaller text
/// keeps today's room, so a graph at the defaults keeps its bands to the
/// pixel).
pub(crate) fn grown_room(base: u32, size: f64, built_in: f64) -> u32 {
    let ratio = size / built_in;
    if ratio > 1.0 {
        (f64::from(base) * (ratio - 1.0)).round() as u32
    } else {
        0
    }
}

/// The style of an entered rich text (title, axis title, legend): the given
/// color, the size and font of its area (issues #77, #78), `default_size` and
/// the graph's font when they are not set.
///
/// `figure_width` is the width of the figure in backend pixels: an area width
/// (#244) is a fraction of it, rounded to the pixel (the style's family name
/// is retained forever), and also holds for a vertical title.
///
/// `graph` supplies the graph font and the scale of an Auto size (#545).
fn font_style(
    font: &stokesforge_plot::TextFont,
    default_size: f64,
    graph: GraphText<'_>,
    color: (u8, u8, u8, u8),
    figure_width: u32,
) -> TextStyle<'static> {
    let layout = font.effective_width().map(|fraction| {
        (
            (fraction * f64::from(figure_width)).round().max(1.0),
            font.align,
        )
    });
    crate::formula::with_face(
        crate::formula::rich_style_layout(
            font.resolved_size(graph, default_size),
            color,
            font.resolved_family(graph),
            layout,
        ),
        (font.is_bold(), font.is_italic()),
    )
}

/// Opacity of the main grid lines, in the color of the scale — the one
/// Plotters gives by default on black.
const GRID_BOLD_OPACITY: f64 = 0.2;
/// Opacity of the secondary grid lines.
const GRID_LIGHT_OPACITY: f64 = 0.1;
/// Opacity of a reference line (#665): the colour of the scale, more present
/// than the grid (0.2 and 0.1) and fainter than the axis line itself.
const REFERENCE_LINE_OPACITY: f64 = 0.5;

/// A tint with no effect: Plotters skips drawings of zero alpha (egui and SVG alike).
const NO_INK: RGBAColor = RGBAColor(0, 0, 0, 0.0);

/// The tick marks of this axis are not Plotters' (#344): cut, of a direction
/// other than outward, or set in "Advanced" (length, thickness, color). The
/// default stays Plotters', so that existing figures do not move by a pixel.
fn custom_ticks(axis: &AxisSpec, base: Option<&GraphBase>, plot_size: (u32, u32)) -> bool {
    !axis.ticks
        || axis.tick_direction != TickDirection::Out
        || axis.tick_length.is_some()
        || axis.tick_width.is_some()
        || !axis.tick_mark_color.is_empty()
        || base.is_some_and(|base| {
            // A base that says what Plotters would draw anyway keeps the
            // default path (#634): only a different value switches.
            base.major_tick_px(plot_size.0.min(plot_size.1)) != tick_length(plot_size)
                || base.tick_width_pt() != 1.0
        })
}

/// One pass of `configure_mesh` / `configure_secondary_axes` on an axis.
///
/// Plotters only draws the tick marks along with the axis line, and places the
/// numbers at twice the length of the tick marks: without tick marks, they stick to
/// the line. An axis with custom tick marks therefore takes two passes: the
/// numbers alone (line and tick marks of zero alpha, original gap), then the line
/// alone (tick marks of zero length, empty numbers). The pipeline then draws the
/// tick marks ([`draw_ticks`]).
#[derive(Debug, Clone, Copy)]
struct MeshPass {
    /// Grid and title: a single pass draws them.
    rest: bool,
    /// Ticks are requested, with what the formatter writes (otherwise none).
    labels: bool,
    /// The axis line is drawn (otherwise of zero alpha).
    line: bool,
    /// Tick marks of zero length.
    zero_ticks: bool,
}

impl MeshPass {
    /// Number of ticks to request: none in the "line only" pass, which writes
    /// nothing (not even an empty text).
    fn count(self, count: usize) -> usize {
        if self.labels {
            count
        } else {
            0
        }
    }
}

fn mesh_passes(custom: bool, labels: bool) -> Vec<MeshPass> {
    match (custom, labels) {
        (false, _) => vec![MeshPass {
            rest: true,
            labels: true,
            line: true,
            zero_ticks: false,
        }],
        (true, true) => vec![
            MeshPass {
                rest: true,
                labels: true,
                line: false,
                zero_ticks: false,
            },
            MeshPass {
                rest: false,
                labels: false,
                line: true,
                zero_ticks: true,
            },
        ],
        // The ticks are still requested, the formatter writing nothing:
        // Plotters takes its grid lines from their number (#774).
        (true, false) => vec![MeshPass {
            rest: true,
            labels: true,
            line: true,
            zero_ticks: true,
        }],
    }
}

/// Length of Plotters' tick marks: 5 % of the smaller side of the plot area,
/// capped at 5 px (`(5u32).percent().max(5)`: `max` bounds from above, it
/// does not guarantee a minimum).
fn tick_length(size: (u32, u32)) -> i32 {
    ((f64::from(size.0.min(size.1)) * 0.05).round() as i32).min(5)
}

/// Cap of a tick mark length requested by hand (#344): a value coming from a file
/// or a script can be anything (invariant 10).
const MAX_TICK_LENGTH: f64 = 50.0;

/// The tick marks of one side, "Advanced" settings resolved (#344): length in
/// pixels, thickness and color. The style is set only by [`draw_marks`].
#[derive(Clone, Copy)]
struct MarkStyle {
    len: i32,
    width: u32,
    color: (u8, u8, u8, u8),
}

impl MarkStyle {
    /// The major tick marks: the requested length if it is a finite number
    /// (bounded to `0..=MAX_TICK_LENGTH`), otherwise the automatic one.
    fn major(
        axis: &AxisSpec,
        base: Option<&GraphBase>,
        plot_size: (u32, u32),
        ink: (u8, u8, u8, u8),
    ) -> Self {
        let len = match axis.tick_length {
            Some(len) if len.is_finite() => len.clamp(0.0, MAX_TICK_LENGTH).round() as i32,
            _ => base.map_or_else(
                || tick_length(plot_size),
                |base| base.major_tick_px(plot_size.0.min(plot_size.1)),
            ),
        };
        Self::with_len(axis, base, len, ink)
    }

    /// The minor tick marks: the requested length, otherwise half (rounded up) of
    /// the effective major tick marks.
    fn minor(
        axis: &AxisSpec,
        base: Option<&GraphBase>,
        plot_size: (u32, u32),
        ink: (u8, u8, u8, u8),
    ) -> Self {
        let len = match axis.minor_tick_length {
            Some(len) if len.is_finite() => len.clamp(0.0, MAX_TICK_LENGTH).round() as i32,
            _ => match (axis.tick_length, base) {
                // A hand-set major length keeps the half rule (#344).
                (None, Some(base)) => {
                    base.minor_tick_px(Self::major(axis, Some(base), plot_size, ink).len)
                }
                _ => (Self::major(axis, base, plot_size, ink).len + 1) / 2,
            },
        };
        Self::with_len(axis, base, len, ink)
    }

    fn with_len(
        axis: &AxisSpec,
        base: Option<&GraphBase>,
        len: i32,
        ink: (u8, u8, u8, u8),
    ) -> Self {
        Self {
            len,
            width: axis.tick_width.map_or_else(
                || base.map_or(1, |base| paint::stroke_width(base.tick_width_pt())),
                paint::stroke_width,
            ),
            color: rgba_or(&axis.tick_mark_color, ink),
        }
    }
}

/// Where the reference lines of an axis fall, in the transformed space of the
/// axis: only a value the scale accepts (`forward` gives an image) and that
/// lies strictly inside the visible range, in either order of its bounds
/// (#665). Never moves the framing; a value off the scale is not drawn.
fn reference_positions(
    lines: &[ReferenceLine],
    scale: AxisTransform,
    range: (f64, f64),
) -> Vec<(f64, &ReferenceLine)> {
    let (low, high) = (range.0.min(range.1), range.0.max(range.1));
    lines
        .iter()
        .filter_map(|line| Some((scale::forward(scale, line.value)?, line)))
        .filter(|(t, _)| *t > low && *t < high)
        .collect()
}

/// Draws reference lines across the plot area: a thin line per pixel position,
/// vertical for the bottom axis, horizontal for the left and right ones, with
/// the dash of the line. A line with no readable colour takes the colour of the
/// scale at [`REFERENCE_LINE_OPACITY`]; a picked one is drawn as picked (#686).
fn draw_reference_lines<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    positions: &[(i32, &ReferenceLine)],
    frame: ((i32, i32), (u32, u32)),
    ink: (u8, u8, u8, u8),
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    let ((x0, y0), size) = frame;
    let (w, h) = (size.0 as i32, size.1 as i32);
    for &(position, line) in positions {
        let color = match parse_hex(&line.color) {
            Some(picked) => rgba(picked),
            None => rgba(ink).mix(REFERENCE_LINE_OPACITY),
        };
        let style = color.stroke_width(1);
        let points = match side {
            PlotAxisSide::Bottom | PlotAxisSide::Top => vec![(position, y0), (position, y0 + h)],
            PlotAxisSide::Left | PlotAxisSide::Right => vec![(x0, position), (x0 + w, position)],
        };
        match paint::dash_pattern(line.style) {
            None => canvas.draw(&PathElement::new(points, style))?,
            // Not `paint::polyline`: its style would lose the faded opacity.
            Some(pattern) => {
                for run in paint::dashes(&points, pattern) {
                    if run.len() >= 2 {
                        canvas.draw(&PathElement::new(run, style))?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The values of the light and of the bold grid lines of an axis asked for
/// `count` ticks: the key points Plotters' own mesh takes (ten light steps at
/// most per tick).
fn grid_points(axis: &scale::TickedRange, count: usize) -> [std::vec::IntoIter<f64>; 2] {
    use plotters::coord::ranged1d::{BoldPoints, LightPoints, Ranged};
    [
        axis.key_points(LightPoints::new(count, count.saturating_mul(10))),
        axis.key_points(BoldPoints(count)),
    ]
    .map(Vec::into_iter)
}

/// Draws the light then the bold grid lines of one side across the plot area,
/// in the colour of its scale, faded as Plotters' mesh is ([`AxisColors::apply`]).
fn draw_grid<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    [light, bold]: [impl Iterator<Item = i32>; 2],
    frame: ((i32, i32), (u32, u32)),
    ink: (u8, u8, u8, u8),
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    let ((x0, y0), size) = frame;
    let (x1, y1) = (x0 + size.0 as i32 - 1, y0 + size.1 as i32 - 1);
    for (positions, opacity) in [(light, GRID_LIGHT_OPACITY), (bold, GRID_BOLD_OPACITY)] {
        let style = rgba(ink).mix(opacity).stroke_width(1);
        for at in positions {
            let points = match side {
                PlotAxisSide::Bottom | PlotAxisSide::Top => vec![(at, y0), (at, y1)],
                PlotAxisSide::Left | PlotAxisSide::Right => vec![(x0, at), (x1, at)],
            };
            canvas.draw(&PathElement::new(points, style))?;
        }
    }
    Ok(())
}

/// The line of a mirror axis where Plotters puts that of a secondary axis: one
/// pixel outside the plot area, ending one pixel past its far side.
fn draw_mirror_line<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    frame: ((i32, i32), (u32, u32)),
    ink: (u8, u8, u8, u8),
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    let ((x0, y0), size) = frame;
    let (w, h) = (size.0 as i32, size.1 as i32);
    let points = match side {
        PlotAxisSide::Right => vec![(x0 + w, y0), (x0 + w, y0 + h)],
        _ => vec![(x0, y0 - 1), (x0 + w, y0 - 1)],
    };
    canvas.draw(&PathElement::new(points, rgba(ink)))
}

/// Draws the tick marks of one side: one segment per tick, on either side of the
/// axis line according to [`TickDirection`]. Same geometry as Plotters for
/// "outward" (the line is one pixel from the plot area).
fn draw_ticks<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    axis: &AxisSpec,
    positions: &[i32],
    frame: ((i32, i32), (u32, u32)),
    base: Option<&GraphBase>,
    ink: (u8, u8, u8, u8),
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    if !axis.ticks {
        return Ok(());
    }
    draw_marks(
        canvas,
        side,
        axis.tick_direction,
        positions,
        frame,
        MarkStyle::major(axis, base, frame.1, ink),
    )
}

/// Draws the minor ticks of one side (#344): half the length of the major
/// tick marks (rounded up) unless set in "Advanced", same direction. Nothing
/// when the minor ticks are off.
fn draw_minor_ticks<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    axis: &AxisSpec,
    positions: &[i32],
    frame: ((i32, i32), (u32, u32)),
    base: Option<&GraphBase>,
    ink: (u8, u8, u8, u8),
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    if !axis.minor_ticks {
        return Ok(());
    }
    draw_marks(
        canvas,
        side,
        axis.tick_direction,
        positions,
        frame,
        MarkStyle::minor(axis, base, frame.1, ink),
    )
}

/// A segment of length `style.len` per position, on either side of the axis
/// line according to `direction`. The only place that sets the style of the
/// tick marks (invariant 5: a single write for both backends).
fn draw_marks<DB: DrawingBackend>(
    canvas: &DrawingArea<DB, Shift>,
    side: PlotAxisSide,
    direction: TickDirection,
    positions: &[i32],
    frame: ((i32, i32), (u32, u32)),
    style: MarkStyle,
) -> Result<(), DrawingAreaErrorKind<DB::ErrorType>> {
    let MarkStyle { len, width, color } = style;
    if len == 0 {
        return Ok(());
    }
    let ((x0, y0), size) = frame;
    let (w, h) = (size.0 as i32, size.1 as i32);
    // Outward direction on the perpendicular, and pixel of the line.
    let (outward, line) = match side {
        PlotAxisSide::Left => (-1, x0 - 1),
        PlotAxisSide::Right => (1, x0 + w),
        PlotAxisSide::Top => (-1, y0 - 1),
        PlotAxisSide::Bottom => (1, y0 + h),
    };
    let (from, to) = match direction {
        TickDirection::Out => (0, outward * len),
        TickDirection::In => (0, -outward * len),
        TickDirection::Both => (-len, len),
    };
    let (low, high) = match side {
        PlotAxisSide::Left | PlotAxisSide::Right => (y0, y0 + h - 1),
        PlotAxisSide::Top | PlotAxisSide::Bottom => (x0, x0 + w - 1),
    };
    let horizontal_axis = matches!(side, PlotAxisSide::Top | PlotAxisSide::Bottom);
    // "Both" is symmetric: a negative `from` is enough whichever the side.
    let (a, b) = (line + from, line + to);
    for &p in positions.iter().filter(|&&p| p >= low && p <= high) {
        let points = if horizontal_axis {
            vec![(p, a), (p, b)]
        } else {
            vec![(a, p), (b, p)]
        };
        canvas.draw(&PathElement::new(
            points,
            ShapeStyle {
                color: rgba(color).to_rgba(),
                filled: false,
                stroke_width: width,
            },
        ))?;
    }
    Ok(())
}

/// Effective colors of an axis: its own, else the graph-level ones, else the
/// automatic ink (#550, see [`GraphInks`]).
struct AxisColors {
    ticks: (u8, u8, u8, u8),
    /// The colour of the tick numbers (#756).
    numbers: (u8, u8, u8, u8),
    /// The style of the tick numbers under the graph settings (#545).
    tick_style: TextStyle<'static>,
    /// The style of the axis title: color, font and size of its area.
    title_style: TextStyle<'static>,
}

impl AxisColors {
    fn of(
        axis: &AxisSpec,
        ink: (u8, u8, u8),
        graph_inks: &GraphInks,
        figure_width: u32,
        graph: GraphText<'_>,
    ) -> Self {
        let title = graph_inks.text(&axis.title_color, ink);
        let ticks = graph_inks.axes(&axis.tick_color, ink);
        // The numbers' own colour (#756), else that of the line.
        let numbers = parse_hex(&axis.tick_label_color).unwrap_or(ticks);
        Self {
            ticks,
            numbers,
            tick_style: tick_style(graph, &axis.tick_font(), numbers),
            title_style: font_style(
                &axis.title_font,
                graph.base_size(TextRole::AxisTitle),
                graph,
                title,
                figure_width,
            ),
        }
    }

    /// Sets these colors on a pass of `configure_mesh`: labels and axis line
    /// in the color of the scale, grid in the same, attenuated, axis title in
    /// its own.
    fn apply<X, Y, DB>(&self, mesh: &mut plotters::chart::MeshStyle<'_, '_, X, Y, DB>)
    where
        X: plotters::coord::ranged1d::Ranged<ValueType = f64>
            + plotters::coord::ranged1d::ValueFormatter<f64>,
        Y: plotters::coord::ranged1d::Ranged<ValueType = f64>
            + plotters::coord::ranged1d::ValueFormatter<f64>,
        DB: DrawingBackend,
    {
        let ticks = rgba(self.ticks);
        mesh.label_style(self.tick_style.clone())
            .axis_desc_style(self.title_style.clone())
            .axis_style(ticks)
            .bold_line_style(ticks.mix(GRID_BOLD_OPACITY))
            .light_line_style(ticks.mix(GRID_LIGHT_OPACITY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::{AxisScale, PanelSpec, Panels};

    fn spec_with(panels: Vec<PanelSpec>) -> PlotSpec {
        PlotSpec::empty("Grid").with_panels(Panels::new(panels))
    }

    /// "From 800 to 400" draws the axis reversed; "from 400 to 800" the right
    /// way round; the "Reverse axis" box on top does not add up.
    #[test]
    fn a_framing_from_800_to_400_draws_the_axis_reversed() {
        let mut axis = AxisSpec {
            auto_range: false,
            range_min: Some(800.0),
            range_max: Some(400.0),
            ..AxisSpec::default()
        };
        assert_eq!(
            axis_range(
                &axis,
                AxisScale::Linear.into(),
                None,
                false,
                AxisRole::Vertical,
                AutoMargins::default()
            ),
            (800.0, 400.0)
        );
        axis.range_min = Some(400.0);
        axis.range_max = Some(800.0);
        assert_eq!(
            axis_range(
                &axis,
                AxisScale::Linear.into(),
                None,
                false,
                AxisRole::Vertical,
                AutoMargins::default()
            ),
            (400.0, 800.0)
        );
        axis.inverted = true;
        assert_eq!(
            axis_range(
                &axis,
                AxisScale::Linear.into(),
                None,
                false,
                AxisRole::Vertical,
                AutoMargins::default()
            ),
            (800.0, 400.0)
        );
        axis.range_min = Some(800.0);
        axis.range_max = Some(400.0);
        assert_eq!(
            axis_range(
                &axis,
                AxisScale::Linear.into(),
                None,
                false,
                AxisRole::Vertical,
                AutoMargins::default()
            ),
            (800.0, 400.0)
        );
    }

    fn auto(
        scale: AxisScale,
        data: Option<(f64, f64)>,
        baseline: bool,
        role: AxisRole,
        inverted: bool,
    ) -> (f64, f64) {
        let axis = AxisSpec {
            inverted,
            ..AxisSpec::default()
        };
        axis_range(
            &axis,
            scale.into(),
            data,
            baseline,
            role,
            AutoMargins::default(),
        )
    }

    fn near(actual: (f64, f64), expected: (f64, f64)) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-9 && (actual.1 - expected.1).abs() < 1e-9,
            "{actual:?} != {expected:?}"
        );
    }

    /// #529: the horizontal axis runs edge to edge, the vertical ones leave
    /// 1 % below and 5 % above; `Bottom` is the bottom of the frame.
    #[test]
    fn the_automatic_framing_follows_the_axis_role() {
        use AxisScale::Linear;
        near(
            auto(Linear, Some((0.0, 2.0)), false, AxisRole::Horizontal, false),
            (0.0, 2.0),
        );
        near(
            auto(Linear, Some((10.0, 30.0)), false, AxisRole::Vertical, false),
            (9.8, 31.0),
        );
        // Inverted: the axis is returned high bound first, with the bottom
        // margin (1 %) on the high bound.
        near(
            auto(Linear, Some((10.0, 30.0)), false, AxisRole::Vertical, true),
            (30.2, 9.0),
        );
        // Constant series: still a non-empty spread.
        let (low, high) = auto(Linear, Some((4.0, 4.0)), false, AxisRole::Horizontal, false);
        assert!(low < high);
        // Positive bars sit on the frame whatever the bottom margin is.
        let bars = auto(Linear, Some((3.0, 7.0)), true, AxisRole::Vertical, false);
        assert_eq!(bars.0, 0.0);
        // Log: decades, margins ignored.
        assert_eq!(
            auto(
                AxisScale::Log,
                Some((0.0, 3.0)),
                false,
                AxisRole::Vertical,
                false
            ),
            scale::snap_to_decades((0.0, 3.0))
        );
        assert_eq!(
            auto(Linear, None, false, AxisRole::Vertical, false),
            (0.0, 1.0)
        );
    }

    #[test]
    fn x_error_bars_and_bar_edges_enter_the_horizontal_extent() {
        let curve = Geometry::Curve {
            points: vec![(0.0, 1.0), (2.0, 1.0)],
            rows: vec![0, 1],
            whiskers: vec![((1.0, 1.0), (3.0, 1.0))],
        };
        assert_eq!(series::x_extent(&curve), Some((0.0, 3.0)));
        let bars = Geometry::Bars {
            bars: vec![(-0.5, 0.5, 1.0), (1.5, 2.5, 1.0)],
            whiskers: Vec::new(),
        };
        let x = series::x_extent(&bars).expect("extent");
        near(
            framing::auto_frame(
                AxisScale::Linear,
                AxisRole::Horizontal,
                AutoMargins::default(),
                false,
                Some(x),
                None,
            ),
            (-0.5, 2.5),
        );
    }

    #[test]
    fn the_declared_grid_is_the_spec_one() {
        let spec = spec_with(vec![
            PanelSpec::at(0, 0),
            PanelSpec::at(0, 1),
            PanelSpec::at(1, 0),
        ]);
        let layout = grid_of(&spec, 3);
        assert_eq!((layout.rows, layout.columns), (2, 2));
        // Row by row order, like `split_evenly`.
        assert_eq!(layout.cells, vec![0, 1, 2]);
    }

    #[test]
    fn a_hole_in_the_grid_stays_a_hole() {
        let spec = spec_with(vec![PanelSpec::at(0, 0), PanelSpec::at(1, 2)]);
        let layout = grid_of(&spec, 2);
        assert_eq!((layout.rows, layout.columns), (2, 3));
        assert_eq!(layout.cells, vec![0, 5]);
    }

    #[test]
    fn an_oversized_position_does_not_split_into_infinity() {
        // The case `PlotSpec::rows` already documents: a position coming from
        // a file is bounded by nothing.
        let spec = spec_with(vec![PanelSpec::at(0, 0), PanelSpec::at(usize::MAX, 0)]);
        let layout = grid_of(&spec, 2);
        assert!(
            layout.rows * layout.columns <= MAX_CELLS,
            "{layout:?} cannot be split"
        );
        assert_eq!(layout.cells, vec![0, 1]);
    }

    #[test]
    fn the_baseline_stays_within_the_framing() {
        assert_eq!(scale_baseline((-5.0, 5.0)), 0.0);
        // On a logarithmic scale, the framing does not contain zero: the bars
        // start from the bottom of the axis.
        assert_eq!(scale_baseline((1.0, 3.0)), 1.0);
        // Inverted axis: the bottom is the larger of the two bounds.
        assert_eq!(scale_baseline((5.0, -5.0)), 0.0);
        assert_eq!(scale_baseline((3.0, 1.0)), 1.0);
    }

    #[test]
    fn a_tick_area_does_not_eat_the_cell() {
        assert_eq!(label_area(true, 64, 600), 64);
        assert_eq!(label_area(true, 64, 90), 30);
        assert_eq!(label_area(false, 64, 600), 0);
    }
}
