//! The complete description of a graph, and the addressing of its series.

use std::ops::Deref;

use stokesforge_id::NodeId;

use crate::graph_base::GraphBase;
use crate::panel::{FreePage, PanelSpec};
use crate::series::SeriesSpec;
use crate::text_anchor::TextAnchor;
use crate::text_font::{GraphText, TextFont};

/// The panels of a graph: **at least one, always**.
///
/// This is the only invariant of the crate that the type system does not give
/// for free, so it is held by construction rather than checked: the
/// `Vec` is private, and no public operation can empty it. A graph
/// without a panel could not be rendered, and the Python version caught it at
/// each construction (`tuple(panels) or (PanelSpec(),)`) — here there is
/// nothing to catch because there is no state to catch.
#[derive(Debug, Clone, PartialEq)]
pub struct Panels(Vec<PanelSpec>);

impl Panels {
    /// A single panel.
    pub fn one(panel: PanelSpec) -> Self {
        Self(vec![panel])
    }

    /// The given panels, in order. **An empty sequence gives a default
    /// panel** rather than an error: this is the behavior of the Python
    /// version, and the only one that makes sense — refusing would force every caller to
    /// handle a case that has no interesting repair.
    pub fn new(panels: impl IntoIterator<Item = PanelSpec>) -> Self {
        let panels: Vec<PanelSpec> = panels.into_iter().collect();
        if panels.is_empty() {
            Self::default()
        } else {
            Self(panels)
        }
    }

    /// Adds a panel at the end.
    pub fn push(&mut self, panel: PanelSpec) {
        self.0.push(panel);
    }

    /// Removes the panels whose index is in `indices` (unknown or repeated
    /// indices are ignored). Refused, and nothing changed, if it would remove
    /// them all: the list stays non-empty. Returns whether it removed.
    pub fn remove_indices(&mut self, indices: &[usize]) -> bool {
        let keep = |index: usize| !indices.contains(&index);
        if !(0..self.0.len()).any(keep) || !(0..self.0.len()).any(|i| !keep(i)) {
            return false;
        }
        let mut index = 0;
        self.0.retain(|_| {
            let kept = keep(index);
            index += 1;
            kept
        });
        true
    }

    /// Mutable access to the panel `index`.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut PanelSpec> {
        self.0.get_mut(index)
    }

    /// The panels, mutable one by one (their number does not change: the
    /// list stays non-empty).
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, PanelSpec> {
        self.0.iter_mut()
    }

    /// The panels, read-only.
    pub fn as_slice(&self) -> &[PanelSpec] {
        &self.0
    }
}

impl Default for Panels {
    fn default() -> Self {
        Self(vec![PanelSpec::default()])
    }
}

impl Deref for Panels {
    type Target = [PanelSpec];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<PanelSpec> for Panels {
    fn from(panel: PanelSpec) -> Self {
        Self::one(panel)
    }
}

impl From<Vec<PanelSpec>> for Panels {
    fn from(panels: Vec<PanelSpec>) -> Self {
        Self::new(panels)
    }
}

/// Address of a series in a [`PlotSpec`]: the panel, then the rank in that
/// panel.
///
/// This replaces the opaque identifier that the Python version attached
/// to each series. An address is only valid for the `PlotSpec` value
/// it came from: the spec being immutable and rebuilt at each
/// change, there is no address to keep alive across an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeriesRef {
    /// Index of the panel in [`PlotSpec::panels`].
    pub panel: usize,
    /// Rank of the series in that panel.
    pub index: usize,
}

impl SeriesRef {
    /// Address of the series `index` of the panel `panel`.
    pub const fn new(panel: usize, index: usize) -> Self {
        Self { panel, index }
    }
}

/// Address of a series group (#197): the panel, then the group number
/// in that panel. Like [`SeriesRef`], it is only valid for the [`PlotSpec`]
/// value it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeriesGroupRef {
    /// Index of the panel in [`PlotSpec::panels`].
    pub panel: usize,
    /// Number of the group in that panel.
    pub group: u32,
}

impl SeriesGroupRef {
    /// Address of the group `group` of the panel `panel`.
    pub const fn new(panel: usize, group: u32) -> Self {
        Self { panel, group }
    }
}

impl std::fmt::Display for SeriesRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "series {} of panel {}", self.index, self.panel)
    }
}

/// No color: white with zero opacity. The default background of a graph.
pub const TRANSPARENT: &str = "#ffffff00";

/// Default size of a StokesForge figure, in points — `(width, height)`.
///
/// The meaning of a file that records no frame size (`frame_widths` and
/// `frame_heights` empty): a 480 × 360 pt figure shared equally between the
/// cells, axis bands and title band inside. **Fixed for good** (invariant 12):
/// changing it would change every old file. A new graph does not rely on it:
/// it is given explicit frames at creation, chosen so that its figure is this
/// size.
pub const DEFAULT_FIGURE_SIZE: (u32, u32) = (480, 360);

/// Dimensions below which a **legacy** cell is no longer a plot area, in
/// points — `(width, height)`.
///
/// A panel smaller than this has room for neither its ticks nor its frame;
/// the renderer counts it as omitted rather than drawing a mess. Only legacy
/// grids (and the compact fallback grid) can come to it: a stored frame is at
/// least [`MIN_FRAME_SIZE`] and the axis bands are added around it. Data, hence
/// here (invariant 3).
pub const MIN_CELL: (u32, u32) = (48, 36);

/// Lower bound of a stored frame size, in points (≈ 1.3 cm).
pub const MIN_FRAME_SIZE: f64 = 36.0;

/// Upper bound of a stored frame size, in points (≈ 70 cm): a PNG export
/// enlarges the figure up to four times, and a hostile file must not ask for
/// the moon.
pub const MAX_FRAME_SIZE: f64 = 2000.0;

/// Frame a missing entry of a stored vector reads as, in points —
/// `(width, height)`: the frame of a new, empty, untitled graph (the
/// 480 × 360 pt figure minus its margins and the bands of its two axes).
pub const FALLBACK_FRAME: (f64, f64) = (392.0, 284.0);

/// Upper bound of the sum of the frame sizes along one axis of the grid, in
/// points: a grid of 256 cells of 2000 pt would otherwise ask for a figure of
/// half a million points. A sum beyond it is scaled down, proportionally.
pub const MAX_FIGURE_EXTENT: f64 = 20_000.0;

/// How the cells of a graph are placed (#398).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerPlacement {
    /// The regular grid of #394: one width per column, one height per row.
    #[default]
    Grid,
    /// Free placement: each cell holds its own frame
    /// ([`crate::PanelSpec::free_frame`]), overlap allowed. `(row, column)`
    /// stays the identity of a cell.
    Free,
}

/// The complete description of a graph: the only object a renderer will read.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotSpec {
    /// Title of the graph.
    pub title: String,
    /// Visibility of the title, independent of its content (#85).
    pub title_visible: bool,
    /// Panels, at least one.
    pub panels: Panels,
    /// Background of the graph (`#RRGGBB` or `#RRGGBBAA`). By default **no
    /// color** ([`TRANSPARENT`]): the exported figure has no background and
    /// fits as is into another presentation. Empty = white background
    /// (what files written before this choice carry).
    pub background: String,
    /// Color of the graph title (`#RRGGBB`). Empty = automatic: the ink
    /// that contrasts with the background (dark on a light background, white on a dark
    /// one), like all the text and axes left automatic.
    pub title_color: String,
    /// Graph-level text colour (`#RRGGBB`), #550: what every text left on
    /// automatic colour (graph title, axis titles, free texts) is drawn in.
    /// A part with its own colour keeps it. Empty = no graph-level colour:
    /// the automatic ink. Written by [`PlotSpec::set_text_color`] only.
    pub text_color: String,
    /// Graph-level axes colour (`#RRGGBB`), #550: the colour of the line,
    /// ticks, labels and grid of every axis whose own scale colour is empty.
    /// Empty = the automatic ink. Written by [`PlotSpec::set_axes_color`].
    pub axes_color: String,
    /// Position of the graph title if it was moved (issue #53), in the
    /// data frame of the first panel; `None` = its default place.
    pub title_anchor: Option<TextAnchor>,
    /// Font and size of the graph title (issue #78).
    pub title_font: TextFont,
    /// Flag the series with a column coming from an out-of-date calculation: greyed
    /// line and "!" triangle (#198). Setting of the graph, kept with it; the
    /// confirmation on export offers a copy without the warning.
    pub stale_warning: bool,
    /// Decimal separator of the ticks: `false` = point, `true` = comma
    /// (#223, S-N4 → S-R9). Setting **of the graph**, independent of the
    /// interface language; applies to the screen and to exports.
    pub decimal_comma: bool,
    /// Width of the **plot area** (the frame) of each grid column, in points
    /// (#394). Entry `i` is column `i`. The axis bands and margins are added
    /// around it, so the figure grows with them and the frame never moves.
    /// **Empty = legacy**: the figure is [`DEFAULT_FIGURE_SIZE`] wide, shared
    /// equally, the bands inside. Read through
    /// [`PlotSpec::sanitized_frame_widths`].
    pub frame_widths: Vec<f64>,
    /// Height of the plot area (the frame) of each grid row, in points
    /// (#394); the graph title band and the axis bands are added around.
    /// Empty = legacy. Read through [`PlotSpec::sanitized_frame_heights`].
    pub frame_heights: Vec<f64>,
    /// "Figure size = Fixed" (#405): the figure reserves the bands of four
    /// axes (one per side) from the start, so that adding or removing an axis
    /// leaves the image and the frame exactly as they are. An axis beyond the
    /// reserve, or a title, still grows the image (the frame never moves).
    /// Only meaningful with stored frames; a legacy graph ignores it.
    pub fixed_figure: bool,
    /// Distance from the left edge of the image to the frame of the first
    /// column, in points (#405); `None` = Auto (what the axes need, or the
    /// reserve of one axis when [`PlotSpec::fixed_figure`]). Read through
    /// [`PlotSpec::sanitized_figure_left`].
    pub figure_left: Option<f64>,
    /// Distance from the top edge of the image (graph title band included) to
    /// the frame of the first row, in points (#405); `None` = Auto. Read
    /// through [`PlotSpec::sanitized_figure_top`].
    pub figure_top: Option<f64>,
    /// Placement of the cells (#398): the regular grid (default) or free
    /// frames. In `Free`, [`PlotSpec::frame_widths`], [`PlotSpec::frame_heights`],
    /// `figure_left` and `figure_top` are kept stored but ignored.
    pub layer_placement: LayerPlacement,
    /// Page of a Free graph (#426): the minimum figure, in the stored page
    /// coordinates of [`crate::FreeFrame`]. `None` = today's behaviour (the
    /// figure is the bounding box of the cells). Read only in `Free`; read
    /// through [`PlotSpec::sanitized_free_page`].
    pub free_page: Option<FreePage>,
    /// Empty space the page keeps around the grid (#505): what remains when
    /// the outer edge of a row or column was pulled inward in the Page Layout
    /// Mode and the page did not follow. `None` = no empty space (the figure
    /// hugs the grid). Read only on the regular grid, through
    /// [`PlotSpec::sanitized_grid_slack`].
    pub grid_slack: Option<GridSlack>,
    /// Graph font (#545): the family of every text left on Auto, ticks and
    /// colour-bar numbers included. Empty = the embedded default. A text whose
    /// own family is set keeps it. Read through [`PlotSpec::graph_text`].
    pub text_font: String,
    /// Text scale (#545): multiplier of every Auto size; `None` = 100 %.
    /// Read through [`PlotSpec::graph_text`], which sanitizes it.
    pub text_scale: Option<f64>,
    /// The base of the graph (#634): the value every Auto field starts from,
    /// written in the file at creation (and at opening for an old file). `None`
    /// = no base yet, today's constants are used. Read through
    /// [`PlotSpec::graph_text`], which sanitizes it.
    pub base: Option<GraphBase>,
    /// The project theme this graph follows (#635): the id of an entry of
    /// `Tree::project_themes`. A link, not a copy: the graph's own values stay
    /// in the spec. `None` = no theme. An id the project no longer holds reads
    /// as « No theme » (invariant 10). Never part of a theme
    /// ([`crate::GraphTheme::capture`] clears it).
    pub theme: Option<stokesforge_id::NodeId>,
}

/// The empty space between the outer cells of a regular grid and the edge of
/// the image, on each side, in points (#505). Plain data (invariant 3).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GridSlack {
    /// Space left of the first column.
    pub left: f64,
    /// Space above the first row (under the graph title band).
    pub top: f64,
    /// Space right of the last column.
    pub right: f64,
    /// Space below the last row.
    pub bottom: f64,
}

impl GridSlack {
    /// This slack made usable: a non-finite or negative side reads `0`, each
    /// side is brought into `[0, MAX_FRAME_SIZE]` and the two sides of an
    /// axis are scaled down together if their sum goes beyond
    /// [`MAX_FRAME_SIZE`], so the image stays bounded (invariant 10).
    pub fn sanitized(self) -> GridSlack {
        let side = |v: f64| {
            if v.is_finite() && v > 0.0 {
                v.min(MAX_FRAME_SIZE)
            } else {
                0.0
            }
        };
        let pair = |a: f64, b: f64| {
            let (a, b) = (side(a), side(b));
            let sum = a + b;
            if sum > MAX_FRAME_SIZE {
                let factor = MAX_FRAME_SIZE / sum;
                (a * factor, b * factor)
            } else {
                (a, b)
            }
        };
        let (left, right) = pair(self.left, self.right);
        let (top, bottom) = pair(self.top, self.bottom);
        GridSlack {
            left,
            top,
            right,
            bottom,
        }
    }

    /// True if no side holds any space.
    pub fn is_zero(&self) -> bool {
        self.left == 0.0 && self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0
    }
}

/// A stored size made usable: a missing, non-finite or non-positive entry
/// takes `fallback`, then every entry is brought into
/// `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]`,
/// and a sum beyond [`MAX_FIGURE_EXTENT`] is scaled down.
fn sanitized_sizes(stored: &[f64], count: usize, fallback: f64) -> Vec<f64> {
    let mut sizes: Vec<f64> = (0..count)
        .map(|i| {
            let value = stored
                .get(i)
                .copied()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(fallback);
            value.clamp(MIN_FRAME_SIZE, MAX_FRAME_SIZE)
        })
        .collect();
    let sum: f64 = sizes.iter().sum();
    if sum > MAX_FIGURE_EXTENT {
        let factor = MAX_FIGURE_EXTENT / sum;
        sizes.iter_mut().for_each(|size| *size *= factor);
    }
    sizes
}

/// A stored offset of the frame made usable (#405).
fn sanitized_offset(stored: Option<f64>) -> Option<f64> {
    stored
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v.min(MAX_FRAME_SIZE))
}

impl PlotSpec {
    /// The width of the frame of each grid column in points, sanitized, or
    /// `None` if the graph is legacy (no stored width). Always
    /// [`PlotSpec::columns`] entries: a missing, non-finite or non-positive
    /// entry reads [`FALLBACK_FRAME`], every entry is clamped to
    /// `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]`; entries beyond the grid are ignored
    /// (but kept in the field).
    pub fn sanitized_frame_widths(&self) -> Option<Vec<f64>> {
        (!self.frame_widths.is_empty())
            .then(|| sanitized_sizes(&self.frame_widths, self.columns(), FALLBACK_FRAME.0))
    }

    /// The graph-wide text settings, sanitized (#545): a blank family is none,
    /// a missing or non-finite scale is 100 %, any other is clamped to
    /// [`GraphText::SCALE_RANGE`]. The stored base (#634) is sanitized too; a
    /// base family equal to the embedded default reads as no family (the
    /// ordinary text path), so a base of `GraphBase::current()` draws like no
    /// base (#740). A graph `text_font` always wins, whatever its value.
    pub fn graph_text(&self) -> GraphText<'_> {
        let family = self.text_font.trim();
        // The graph family, else the one stored in the base (#634).
        let family = if family.is_empty() {
            self.base.as_ref().and_then(GraphBase::chosen_family)
        } else {
            Some(family)
        };
        GraphText {
            family,
            scale: self
                .text_scale
                .filter(|scale| scale.is_finite())
                .map_or(1.0, |scale| {
                    scale.clamp(GraphText::SCALE_RANGE.0, GraphText::SCALE_RANGE.1)
                }),
            base: self.base.as_ref(),
        }
    }

    /// Writes the base (#634) if the graph has none: today's constants, so
    /// the graph is drawn exactly as before and a later version that changes a
    /// constant cannot move it. `true` if something was written. Called where
    /// a spec is created or changed by a command, and by the load normaliser;
    /// data-independent, so it is also safe during a recalculation.
    pub fn fix_base(&mut self) -> bool {
        if self.base.is_some() {
            return false;
        }
        self.base = Some(GraphBase::current());
        true
    }

    /// The base the Auto fields of this graph start from (#634): the stored
    /// one, sanitized, else today's constants.
    pub fn base_in_use(&self) -> GraphBase {
        self.base
            .as_ref()
            .map_or_else(GraphBase::current, GraphBase::sanitized)
    }

    /// [`PlotSpec::grid_slack`] made usable (see [`GridSlack::sanitized`]);
    /// `None` when there is none or it is all zero.
    pub fn sanitized_grid_slack(&self) -> Option<GridSlack> {
        self.grid_slack
            .map(GridSlack::sanitized)
            .filter(|slack| !slack.is_zero())
    }

    /// [`PlotSpec::free_page`] made usable (see [`FreePage::sanitized`]).
    pub fn sanitized_free_page(&self) -> Option<FreePage> {
        self.free_page.and_then(FreePage::sanitized)
    }

    /// The height of the frame of each grid row in points, sanitized (see
    /// [`PlotSpec::sanitized_frame_widths`]), or `None` if the graph is legacy.
    pub fn sanitized_frame_heights(&self) -> Option<Vec<f64>> {
        (!self.frame_heights.is_empty())
            .then(|| sanitized_sizes(&self.frame_heights, self.rows(), FALLBACK_FRAME.1))
    }

    /// [`PlotSpec::figure_left`] made usable: finite, brought into
    /// `[0, MAX_FRAME_SIZE]`; a non-finite or negative value reads `None`
    /// (Auto).
    pub fn sanitized_figure_left(&self) -> Option<f64> {
        sanitized_offset(self.figure_left)
    }

    /// [`PlotSpec::figure_top`] made usable (see
    /// [`PlotSpec::sanitized_figure_left`]).
    pub fn sanitized_figure_top(&self) -> Option<f64> {
        sanitized_offset(self.figure_top)
    }

    /// The base layer of the cell of each layer (#398), by index: the first
    /// ordinary layer of its `(row, column)`, or its first layer when only
    /// overlaid ones are left. The key of a cell in free placement; never
    /// `row * columns + column`, which means nothing beyond the grid limits.
    pub fn cell_bases(&self) -> Vec<usize> {
        let mut bases: std::collections::HashMap<(usize, usize), usize> =
            std::collections::HashMap::new();
        for (index, panel) in self.panels.iter().enumerate() {
            let base = bases.entry((panel.row, panel.column)).or_insert(index);
            if panel.overlay.is_none() && self.panels[*base].overlay.is_some() {
                *base = index;
            }
        }
        self.panels
            .iter()
            .map(|panel| bases[&(panel.row, panel.column)])
            .collect()
    }

    /// The ordinary layer of the plot that holds the layer `panel` (#775): the
    /// last ordinary layer that precedes it in its cell, itself if it is
    /// ordinary or covers none. A plot is that layer and the axis layers over
    /// it; only it has a legend.
    pub fn plot_base(&self, panel: usize) -> usize {
        let Some(target) = self.panels.get(panel) else {
            return panel;
        };
        if target.overlay.is_none() {
            return panel;
        }
        (0..panel)
            .rev()
            .find(|&index| {
                self.panels.get(index).is_some_and(|candidate| {
                    candidate.overlay.is_none()
                        && (candidate.row, candidate.column) == (target.row, target.column)
                })
            })
            .unwrap_or(panel)
    }

    /// The layer whose legend lists the curves of the whole figure (#775), if
    /// one does. It applies whether that legend is shown or not: hiding it
    /// hides the figure's legend, it does not bring the others back.
    pub fn figure_legend(&self) -> Option<usize> {
        (0..self.panels.len())
            .find(|&index| self.plot_base(index) == index && self.panels[index].legend.whole_figure)
    }

    /// The layer whose legend lists the curves of the layer `panel` (#775):
    /// the figure's one if there is one, else that of its plot.
    pub fn legend_of(&self, panel: usize) -> usize {
        self.figure_legend()
            .unwrap_or_else(|| self.plot_base(panel))
    }

    /// The text setting every legend line and series list of the layer `panel`
    /// reads (#775): that of the legend that shows it.
    pub fn legend_text_of(&self, panel: usize) -> &crate::LegendText {
        // The list of panels is never empty.
        let holder = self.panels.get(self.legend_of(panel));
        &holder.unwrap_or(&self.panels[0]).legend.text
    }

    /// The layers whose curves the legend of the layer `holder` lists (#775),
    /// in the order of the layers; none if it holds no drawn legend.
    pub fn listed_layers(&self, holder: usize) -> Vec<usize> {
        (0..self.panels.len())
            .filter(|&index| self.legend_of(index) == holder)
            .collect()
    }

    /// Sets « List curves of » on the legend of the plot of `panel` (#775).
    /// Turning it on turns it off everywhere else: one legend of a figure at
    /// most lists it whole. `true` if something changed.
    pub fn set_legend_whole_figure(&mut self, panel: usize, whole: bool) -> bool {
        let holder = self.plot_base(panel);
        let mut changed = false;
        for (index, layer) in self.panels.iter_mut().enumerate() {
            let wanted = if index == holder {
                whole
            } else {
                layer.legend.whole_figure && !whole
            };
            changed |= layer.legend.whole_figure != wanted;
            layer.legend.whole_figure = wanted;
        }
        changed
    }

    /// Gives each plot its one legend (#775), for a graph read from a file
    /// written when axis layers had their own. The legend of the ordinary layer
    /// is kept, except when it is hidden and one of an axis layer is shown with
    /// curves: that legend moves to the ordinary layer, and the curves no shown
    /// legend listed leave the legend, so the same lines remain. Axis layers
    /// end with a hidden legend. A graph without a shown axis legend is
    /// untouched.
    pub fn merge_axis_legends(&mut self) {
        let bases: Vec<usize> = (0..self.panels.len())
            .map(|index| self.plot_base(index))
            .collect();
        for (holder, &base) in bases.iter().enumerate() {
            if holder != base {
                continue;
            }
            let axis_layers: Vec<usize> = (0..self.panels.len())
                .filter(|&index| index != base && bases[index] == base)
                .collect();
            if axis_layers.is_empty() {
                continue;
            }
            let shown: Vec<usize> = axis_layers
                .iter()
                .copied()
                .filter(|&index| {
                    let layer = &self.panels[index];
                    layer.legend.visible
                        && layer.series.iter().any(|s| s.visible && s.show_in_legend)
                })
                .collect();
            let moved = shown
                .first()
                .filter(|_| !self.panels[base].legend.visible)
                .map(|&first| self.panels[first].legend.clone());
            if let Some(legend) = moved {
                for &index in std::iter::once(&base).chain(&axis_layers) {
                    if !shown.contains(&index) {
                        if let Some(layer) = self.panels.get_mut(index) {
                            layer
                                .series
                                .iter_mut()
                                .for_each(|s| s.show_in_legend = false);
                        }
                    }
                }
                if let Some(layer) = self.panels.get_mut(base) {
                    let row_column = layer.legend.text.row_column;
                    layer.legend = legend;
                    // An anchor from before #663 is in the data of the axis
                    // layer: read on this layer's ranges it would land
                    // elsewhere, so the legend takes its corner instead.
                    layer.legend.legacy_anchor = None;
                    layer.legend.text.row_column = layer.legend.text.row_column.or(row_column);
                }
            }
            for &index in &axis_layers {
                // The column a « row » curve is named from, set on the axis
                // legend, is still read from the plot's one legend.
                let row_column = self.panels[index].legend.text.row_column;
                if let Some(layer) = self.panels.get_mut(base) {
                    layer.legend.text.row_column = layer.legend.text.row_column.or(row_column);
                }
                if let Some(layer) = self.panels.get_mut(index) {
                    // The rest of the record stays: its font is what a colour
                    // bar of that layer follows.
                    layer.legend.visible = false;
                    layer.legend.whole_figure = false;
                }
            }
        }
    }

    /// The base layers of the cells in free placement (#398), back to front:
    /// ascending [`crate::FreeFrame::stack`], ties by ascending base layer
    /// index (creation order). A cell with no frame reads stack 0.
    pub fn free_draw_order(&self) -> Vec<usize> {
        let mut bases: Vec<usize> = self
            .cell_bases()
            .into_iter()
            .enumerate()
            .filter_map(|(index, base)| (index == base).then_some(index))
            .collect();
        bases.sort_by_key(|&base| {
            (
                self.panels[base].free_frame.map_or(0, |frame| frame.stack),
                base,
            )
        });
        bases
    }

    /// An empty but valid graph: one panel, no series.
    pub fn empty(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Number of rows of the panel grid.
    ///
    /// B2 (`guide-de-correction-robustesse.md` §F3/F4/rendu) —
    /// `saturating_add(1)`: a panel position coming from a file can
    /// be `usize::MAX` (nothing bounds it on read, see C5/the
    /// reader), and `+ 1` panics in debug, overflows to 0 in release.
    pub fn rows(&self) -> usize {
        self.panels
            .iter()
            .map(|p| p.row)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    /// Number of columns of the panel grid. Not to be confused with
    /// [`PlotSpec::referenced_columns`]: here they are grid columns,
    /// there data columns. See [`PlotSpec::rows`] for the
    /// `saturating_add`.
    pub fn columns(&self) -> usize {
        self.panels
            .iter()
            .map(|p| p.column)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    /// Brings each axis of each panel to its canonical form
    /// ([`crate::AxisSpec::orient`]). On opening a file and after a script;
    /// the rendering of an oriented spec is that of the original spec.
    pub fn orient_axes(&mut self) {
        for panel in self.panels.iter_mut() {
            for axis in [
                &mut panel.bottom,
                &mut panel.left,
                &mut panel.right,
                &mut panel.top,
            ] {
                *axis = axis.orient();
            }
        }
    }

    /// All the series of the graph, with their address, panel by panel.
    pub fn iter_series(&self) -> impl Iterator<Item = (SeriesRef, &SeriesSpec)> {
        self.panels.iter().enumerate().flat_map(|(panel, spec)| {
            spec.series
                .iter()
                .enumerate()
                .map(move |(index, series)| (SeriesRef::new(panel, index), series))
        })
    }

    /// The series at this address, if it exists.
    pub fn series_at(&self, at: SeriesRef) -> Option<&SeriesSpec> {
        self.panels.get(at.panel)?.series.get(at.index)
    }

    /// The series at this address, mutable.
    pub fn series_at_mut(&mut self, at: SeriesRef) -> Option<&mut SeriesSpec> {
        self.panels.get_mut(at.panel)?.series.get_mut(at.index)
    }

    /// Total number of series, all panels together.
    pub fn series_count(&self) -> usize {
        self.panels.iter().map(|p| p.series.len()).sum()
    }

    /// Columns referenced by all the series, without duplicates, in
    /// order of first appearance.
    ///
    /// This is the list that resolution will look up in the tree, and the one
    /// that a column deletion will have to consult to know which graphs
    /// it breaks.
    pub fn referenced_columns(&self) -> Vec<NodeId> {
        let mut seen: Vec<NodeId> = Vec::new();
        for (_, series) in self.iter_series() {
            for column in series.referenced_columns() {
                if !seen.contains(&column) {
                    seen.push(column);
                }
            }
        }
        seen
    }

    /// True if a series of the graph references this column.
    pub fn references(&self, column: NodeId) -> bool {
        self.panels.iter().any(|p| p.references(column))
    }

    /// The same graph with other panels.
    pub fn with_panels(self, panels: impl Into<Panels>) -> Self {
        Self {
            panels: panels.into(),
            ..self
        }
    }
}

impl Default for PlotSpec {
    fn default() -> Self {
        Self {
            title: String::new(),
            panels: Panels::default(),
            background: TRANSPARENT.to_string(),
            title_color: String::new(),
            text_color: String::new(),
            axes_color: String::new(),
            title_visible: true,
            title_anchor: None,
            title_font: TextFont::default(),
            stale_warning: true,
            decimal_comma: false,
            frame_widths: Vec::new(),
            frame_heights: Vec::new(),
            fixed_figure: false,
            figure_left: None,
            figure_top: None,
            layer_placement: LayerPlacement::Grid,
            free_page: None,
            grid_slack: None,
            text_font: String::new(),
            text_scale: None,
            base: None,
            theme: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A base family equal to the embedded default reads as no family (#740),
    /// a graph font always wins. Witness: the comparison removed (first two
    /// cases), or applied to `text_font` too (last case).
    #[test]
    fn the_embedded_default_family_of_the_base_reads_as_none() {
        let mut spec = PlotSpec {
            base: Some(GraphBase::current()),
            ..PlotSpec::default()
        };
        assert_eq!(spec.graph_text().family, None);
        spec.base = Some(GraphBase {
            family: " Noto Sans ".into(),
            ..GraphBase::current()
        });
        assert_eq!(spec.graph_text().family, None);
        spec.base = Some(GraphBase {
            family: "Fira Sans".into(),
            ..GraphBase::current()
        });
        assert_eq!(spec.graph_text().family, Some("Fira Sans"));
        spec.base = Some(GraphBase::current());
        spec.text_font = "Noto Sans".into();
        assert_eq!(spec.graph_text().family, Some("Noto Sans"));
    }

    /// A new graph has no background: "no color" is the default.
    #[test]
    fn the_default_background_has_no_color() {
        assert_eq!(PlotSpec::default().background, TRANSPARENT);
        assert_eq!(PlotSpec::empty("Title").background, TRANSPARENT);
        assert!(TRANSPARENT.ends_with("00"), "zero opacity");
    }

    #[test]
    fn panels_are_never_empty_even_when_asked_to_be() {
        assert_eq!(Panels::new(Vec::new()).len(), 1);
        assert_eq!(Panels::default().len(), 1);
    }

    #[test]
    fn panels_keep_the_order_they_were_given() {
        let panels = Panels::new([PanelSpec::at(0, 0), PanelSpec::at(1, 0)]);
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[1].row, 1);
    }

    fn three_columns() -> PlotSpec {
        PlotSpec::default().with_panels(Panels::new([
            PanelSpec::at(0, 0),
            PanelSpec::at(0, 1),
            PanelSpec::at(0, 2),
        ]))
    }

    /// Hostile or damaged widths become usable ones, never a panic.
    #[test]
    fn stored_widths_are_sanitized() {
        let fallback = FALLBACK_FRAME.0;
        let mut spec = three_columns();
        assert_eq!(
            spec.sanitized_frame_widths(),
            None,
            "legacy: nothing stored"
        );
        spec.frame_widths = vec![200.0, f64::NAN, -5.0];
        assert_eq!(
            spec.sanitized_frame_widths(),
            Some(vec![200.0, fallback, fallback])
        );
        spec.frame_widths = vec![1.0, 1e9, f64::INFINITY];
        assert_eq!(
            spec.sanitized_frame_widths(),
            Some(vec![MIN_FRAME_SIZE, MAX_FRAME_SIZE, fallback])
        );
        spec.frame_widths = vec![300.0];
        assert_eq!(
            spec.sanitized_frame_widths(),
            Some(vec![300.0, fallback, fallback])
        );
        spec.frame_widths = vec![300.0, 300.0, 300.0, 999.0, 999.0];
        assert_eq!(
            spec.sanitized_frame_widths().unwrap().len(),
            3,
            "extra entries ignored"
        );
        assert_eq!(spec.frame_widths.len(), 5, "but kept for the round trip");
    }

    #[test]
    fn a_figure_beyond_the_extent_cap_is_scaled_down_proportionally() {
        let mut spec = PlotSpec::default().with_panels(Panels::new(
            (0..20).map(|c| PanelSpec::at(0, c)).collect::<Vec<_>>(),
        ));
        spec.frame_widths = vec![MAX_FRAME_SIZE; 20];
        let widths = spec.sanitized_frame_widths().unwrap();
        assert!((widths.iter().sum::<f64>() - MAX_FIGURE_EXTENT).abs() < 1e-6);
        assert!(widths.iter().all(|w| (w - 1000.0).abs() < 1e-9));
    }

    #[test]
    fn stored_heights_are_sanitized() {
        let mut spec = PlotSpec {
            frame_heights: vec![0.0],
            ..PlotSpec::default()
        };
        assert_eq!(spec.sanitized_frame_heights(), Some(vec![FALLBACK_FRAME.1]));
        spec.frame_heights = vec![5.0];
        assert_eq!(spec.sanitized_frame_heights(), Some(vec![MIN_FRAME_SIZE]));
    }

    #[test]
    fn a_stored_offset_is_sanitized() {
        let mut spec = PlotSpec::default();
        assert_eq!(spec.sanitized_figure_left(), None);
        spec.figure_left = Some(150.0);
        assert_eq!(spec.sanitized_figure_left(), Some(150.0));
        spec.figure_top = Some(1e12);
        assert_eq!(spec.sanitized_figure_top(), Some(MAX_FRAME_SIZE));
        for bad in [f64::NAN, f64::INFINITY, -3.0] {
            spec.figure_left = Some(bad);
            assert_eq!(spec.sanitized_figure_left(), None, "{bad}");
        }
    }

    #[test]
    fn a_series_ref_reads_as_english() {
        assert_eq!(SeriesRef::new(1, 0).to_string(), "series 0 of panel 1");
    }

    /// A plot: an ordinary layer and an axis layer over it, a curve each, with
    /// the visibility of their legends.
    fn two_legends(base_visible: bool, axis_visible: bool) -> PlotSpec {
        let curve = || SeriesSpec::new(NodeId::from_raw(1));
        let mut base = PanelSpec::at(0, 0);
        base.series = vec![curve()];
        base.legend.visible = base_visible;
        base.legend.columns = 3;
        let mut axis = PanelSpec::overlay_on(&base, crate::OverlaySpec::new(false, true));
        axis.series = vec![curve()];
        axis.legend.visible = axis_visible;
        axis.legend.position = crate::LegendPosition::BottomLeft;
        PlotSpec::empty("t").with_panels(vec![base, axis])
    }

    /// Lines listed per layer.
    fn listed(spec: &PlotSpec) -> Vec<bool> {
        spec.panels
            .iter()
            .map(|panel| panel.series[0].show_in_legend)
            .collect()
    }

    /// #775, old files: both legends shown, the plot's one is kept.
    #[test]
    fn both_legends_shown_keep_the_plot_one() {
        let mut spec = two_legends(true, true);
        spec.merge_axis_legends();
        let (base, axis) = (&spec.panels[0].legend, &spec.panels[1].legend);
        assert!(base.visible && !axis.visible);
        assert_eq!(base.columns, 3);
        assert_eq!(base.position, crate::LegendPosition::TopRight);
        assert_eq!(listed(&spec), [true, true]);
    }

    /// #775: only the axis legend shown, it moves to the plot and the same
    /// lines remain.
    #[test]
    fn an_axis_legend_alone_moves_to_the_plot_with_the_same_lines() {
        let mut spec = two_legends(false, true);
        spec.merge_axis_legends();
        let (base, axis) = (&spec.panels[0].legend, &spec.panels[1].legend);
        assert!(base.visible && !axis.visible);
        assert_eq!(base.position, crate::LegendPosition::BottomLeft);
        assert_eq!(listed(&spec), [false, true]);
        // Converting again changes nothing.
        let once = spec.clone();
        spec.merge_axis_legends();
        assert_eq!(spec, once);
    }

    /// #775: a data anchor of the axis layer (a file from before #663) means
    /// nothing on the plot's ranges; the moved legend takes its corner, keeping
    /// an offset, which is counted from the same frame. Witness: the anchor
    /// kept on the moved legend.
    #[test]
    fn a_moved_legend_drops_its_data_anchor() {
        let mut spec = two_legends(false, true);
        let offset = crate::LegendOffset {
            corner: crate::LegendPosition::BottomRight,
            x: 7.0,
            y: 9.0,
        };
        let axis = &mut spec.panels.get_mut(1).unwrap().legend;
        axis.legacy_anchor = Some(crate::TextAnchor::new(3.0, 400.0));
        axis.offset = Some(offset);
        spec.merge_axis_legends();
        let base = &spec.panels[0].legend;
        assert_eq!(base.legacy_anchor, None);
        assert_eq!(base.offset, Some(offset));
        assert_eq!(base.position, crate::LegendPosition::BottomLeft);
    }

    /// #775: both hidden, nothing changes.
    #[test]
    fn hidden_legends_are_left_alone() {
        let mut spec = two_legends(false, false);
        let before = spec.clone();
        spec.merge_axis_legends();
        assert_eq!(spec, before);
    }

    /// #775: turning « Whole figure » on takes it from the other legend, and an
    /// axis layer means its plot.
    #[test]
    fn one_legend_of_a_figure_at_most_lists_it_whole() {
        let mut spec = two_legends(true, false);
        spec.panels.push(PanelSpec::at(0, 1));
        assert!(spec.set_legend_whole_figure(2, true));
        assert_eq!(spec.figure_legend(), Some(2));
        assert_eq!(spec.listed_layers(2), [0, 1, 2]);
        assert!(spec.set_legend_whole_figure(1, true));
        assert_eq!(spec.figure_legend(), Some(0));
        assert!(!spec.panels[2].legend.whole_figure);
        assert!(!spec.set_legend_whole_figure(0, true));
        assert!(spec.set_legend_whole_figure(0, false));
        assert_eq!(spec.listed_layers(0), [0, 1]);
        assert_eq!(spec.listed_layers(2), [2]);
    }
}
