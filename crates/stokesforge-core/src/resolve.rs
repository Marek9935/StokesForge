//! Resolution of a [`PlotSpec`] against the current tree: turns
//! references (`NodeId`) into data ready to plot.
//!
//! Port of `legacy-python/src/stokesforge/plot/resolve.py`. This is the only module
//! of the crate that knows `stokesforge-plot` — exactly as `resolve.py` was
//! the only module of `stokesforge.plot` that knew `stokesforge.core` on the Python side. The
//! boundary is the same, just inverted: there the neutral layer imported
//! the model to resolve; here the model imports the neutral
//! layer to carry the spec (`NodeKind::Graph`), and resolution remains
//! the place that brings them together.
//!
//! # Broken references: a first-class state, not an exception
//!
//! Quote from the top-level documentation of `resolve.py`, carried over as is
//! (it is directly decision §11.1 of `architecture-choisie.md`):
//!
//! > The stance of Python is to make it a **first-class state**
//! > rather than an exception: `ResolvedSeries` always exists, with
//! > `missing` non-empty and `ok` false.
//!
//! Nothing crashes; the series is not removed from the spec; it stays visible,
//! marked as a broken reference ([`ResolvedSeries::broken`]). Renaming or
//! moving the referenced column breaks nothing (the reference is a
//! `NodeId`); deleting it produces this detectable state, never a silently
//! empty series.
//!
//! # Zero copy
//!
//! The columns of the model are already `Arc<Vec<f64>>`
//! ([`Column::float_values`]). Resolution clones the `Arc` (a reference
//! counter increment), never the buffer: [`ResolvedValues`] is a view
//! on the same memory as the column, possibly truncated to the common prefix
//! of a series whose columns have different lengths.
//!
//! **One exception, and only one**: a mixed-type column
//! ([`stokesforge_core::ColumnType::Mixed`](crate::ColumnType::Mixed)) has no
//! contiguous `f64` buffer — its cells are a `Vec<MixedCell>` — and there is
//! therefore nothing to share. [`Column::numeric_view`] materializes one, where
//! text and empty cells are `NaN`, which the renderer already discards:
//! a mixed column plots exactly its numeric cells. The cost is
//! `O(n)` per resolution and **per mixed column referenced by a series**,
//! never per column of the project, and it touches no homogeneous column.
//!
//! # What is not ported, and why
//!
//! `prepare()` and `ComputeCancelled` of `resolve.py` are **specific to
//! Python's async**: `prepare()` wraps `resolve_spec` in a progress
//! report and a cooperative cancellation designed for a background-thread
//! computation (`stokesforge.ui.plot_worker`, `QThread`). This mechanism does not exist
//! on the Rust side — automatic recalculation is neither built nor planned
//! (`architecture-choisie.md` §11.4) — and porting it would invent a
//! cancellation infrastructure that nothing depends on yet. [`resolve_spec`]
//! covers the part that remains: resolution itself, which never walks
//! the data (cost independent of the number of points, as in
//! Python). The histogram precomputation that `prepare()` interleaved is
//! available separately ([`histogram`]): a future renderer calls it
//! itself on the `Histogram` series it meets.

use std::num::NonZeroU32;
use std::sync::Arc;

use stokesforge_plot::{
    ColorBarSpec, LegendField, LegendText, LegendTextFrom, PanelSpec, PlotSpec, SeriesSpec,
};

use crate::column::Column;
use crate::id::NodeId;
use crate::node::Node;
use crate::tree::Tree;

/// Role of a series reference that could not be resolved.
///
/// Replaces the strings `"x"`/`"y"`/`"xErr"`/`"yErr"` of `resolve.py` with a
/// closed set — same reasoning as everywhere else in the Rust port
/// (`stokesforge-plot`): a named enumeration rather than a vocabulary of
/// strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissingRole {
    /// X column.
    X,
    /// Y column.
    Y,
    /// X error bar column.
    XError,
    /// Y error bar column.
    YError,
}

/// Zero-copy view, possibly truncated, on the resolved `f64` values
/// of a column.
///
/// Carries the same `Arc` as the original [`Column`]: cloning it only increments
/// a reference counter, never the bytes. The length carried here
/// may be smaller than that of the buffer — it is the common prefix of a
/// series whose columns do not have the same length (columns of free
/// length, a decision of the core), instead of a refusal to plot.
#[derive(Debug, Clone)]
pub struct ResolvedValues {
    data: Arc<Vec<f64>>,
    len: usize,
}

impl ResolvedValues {
    fn new(data: Arc<Vec<f64>>, len: usize) -> Self {
        debug_assert!(
            len <= data.len(),
            "a resolved view cannot exceed its buffer"
        );
        Self { data, len }
    }

    /// The values, up to the possible truncation.
    pub fn as_slice(&self) -> &[f64] {
        &self.data[..self.len]
    }

    /// Number of visible values (after possible truncation).
    pub fn len(&self) -> usize {
        self.len
    }

    /// True if no value is visible.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// A resolved series and its arrays, or the description of what is missing.
///
/// Borrows `spec` from the caller rather than cloning it: `SeriesSpec` does not
/// carry a large buffer (it is identities and style), but nothing
/// forces duplicating even the light part when a borrow is enough —
/// unlike `resolve.py`, where the Python dataclass is in any case
/// an object shared by reference.
#[derive(Debug)]
pub struct ResolvedSeries<'s> {
    /// The original series.
    pub spec: &'s SeriesSpec,
    /// Displayed name: the spec's if set, otherwise that of the Y
    /// column, otherwise [`SeriesLabel::Missing`]. Data, not a sentence: the
    /// interface phrases the placeholders.
    pub label: SeriesLabel,
    /// X values. `None` if the series has none (histogram) or if the
    /// reference is broken.
    pub x: Option<ResolvedValues>,
    /// Y values. `None` only if the reference is broken.
    pub y: Option<ResolvedValues>,
    /// X error bars, if requested and resolved.
    pub x_error: Option<ResolvedValues>,
    /// Y error bars, if requested and resolved.
    pub y_error: Option<ResolvedValues>,
    /// Roles whose referenced column cannot be found. Non-empty ⇔ the
    /// series is a broken reference ([`ResolvedSeries::broken`]).
    pub missing: Vec<MissingRole>,
    /// True if the resolved columns did not all have the same length:
    /// the plot then covers their common prefix instead of being refused.
    pub truncated: bool,
    /// True if a plotted column is written by an out-of-date analysis calculation
    /// (#198). The rendering knows no more: it greys the series out and places its
    /// marker; where the staleness comes from remains the model's business.
    pub stale: bool,
    /// The value that places the series on its layer's colour bar (#499),
    /// read from the bar's value source by [`series_value`]. `None` without
    /// a bar, or when the series has no readable number there.
    pub value: Option<f64>,
}

impl<'s> ResolvedSeries<'s> {
    /// True if the series is plottable as it is.
    pub fn ok(&self) -> bool {
        self.missing.is_empty() && self.y.as_ref().is_some_and(|y| !y.is_empty())
    }

    /// True if at least one referenced column cannot be found.
    pub fn broken(&self) -> bool {
        !self.missing.is_empty()
    }

    /// Number of points of the series (0 if the reference is broken).
    pub fn point_count(&self) -> usize {
        self.y.as_ref().map_or(0, ResolvedValues::len)
    }
}

/// A resolved panel: the original panel, and its resolved series in
/// stacking order.
#[derive(Debug)]
pub struct ResolvedPanel<'s> {
    /// The original panel.
    pub spec: &'s PanelSpec,
    /// Its series, resolved, in the same order.
    pub series: Vec<ResolvedSeries<'s>>,
}

/// A resolved graph: all its panels, resolved.
#[derive(Debug)]
pub struct ResolvedPlot<'s> {
    /// The original spec.
    pub spec: &'s PlotSpec,
    /// Its panels, resolved, in the same order.
    pub panels: Vec<ResolvedPanel<'s>>,
}

impl<'s> ResolvedPlot<'s> {
    /// The series whose reference is broken, all panels together.
    pub fn broken_series(&self) -> impl Iterator<Item = &ResolvedSeries<'s>> {
        self.panels
            .iter()
            .flat_map(|panel| panel.series.iter())
            .filter(|series| series.broken())
    }

    /// Total number of plotted points, all panels and series together.
    pub fn point_count(&self) -> usize {
        self.panels
            .iter()
            .flat_map(|panel| panel.series.iter())
            .map(ResolvedSeries::point_count)
            .sum()
    }
}

/// Column registered under `id`, or `None` if the reference is broken.
///
/// `None` covers two cases deliberately indistinct for the caller: node
/// absent from the current tree (deleted, awaiting an `undo`), or node
/// present but not a column. In both there is nothing to
/// plot — port of `resolve_column` (`resolve.py` line 68), which treats these
/// two cases the same way on the Python side (`project.registry.get` returning either
/// nothing, or an object of another type).
pub fn resolve_column(tree: &Tree, id: NodeId) -> Option<&Column> {
    tree.node(id).and_then(Node::as_column)
}

/// Displayed name of a series, as data. Core makes no sentence: the
/// placeholders are phrased by the interface (Fluent keys in
/// `stokesforge-app-state`, English default in the renderer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesLabel {
    /// A name: the spec's, the long name of the Y column, or its node name.
    Text(String),
    /// A custom legend template (#499): the template as typed and the
    /// fields of the entry's column. The renderer binds the variables
    /// (`stokesforge_render::variables::bind`, the one binder of #501, which
    /// core does not depend on). Drawn with the rich style, like a typed
    /// name. A list (Object Manager, series list) shows the plain text the
    /// interface layer gets by evaluating it.
    Template {
        template: String,
        fields: ColumnFields,
    },
    /// A typed name (`SeriesSpec::name`, #501): Typst markup as typed, and the
    /// fields of the series' own column for its variables. A list shows the
    /// plain text of what the legend renders (#766); the editors keep the
    /// source.
    Typed { name: String, fields: ColumnFields },
    /// An unnamed "row" series (#166): the 0-based row (the interface shows
    /// `row + 1`, as the grid does).
    Row(usize),
    /// An unnamed series whose Y column no longer exists.
    Missing,
}

impl SeriesLabel {
    /// The name if there is one (`Text`), otherwise `None`.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// The text of the five legend variables of one column (#499, #501): what the
/// legend template and every Typst text of a graph read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnFields {
    pub long_name: String,
    pub short_name: String,
    pub units: String,
    pub comments: String,
    pub x_prime: String,
    /// The fields of every column of the worksheet, for `#col.C` (#501).
    /// Empty unless the text asked for it ([`with_sheet`]): `column_fields`
    /// never fills it.
    pub sheet: Vec<ColumnFields>,
}

impl ColumnFields {
    /// The text of one field.
    pub fn get(&self, field: LegendField) -> &str {
        match field {
            LegendField::LongName => &self.long_name,
            LegendField::ShortName => &self.short_name,
            LegendField::Units => &self.units,
            LegendField::Comments => &self.comments,
            LegendField::XPrime => &self.x_prime,
        }
    }
}

/// The fields of the column `column`; `None` if it is not a column of the tree
/// (a broken reference). **Single source** of the legend and of the Typst
/// variables of the graph texts.
pub fn column_fields(tree: &Tree, column: NodeId) -> Option<ColumnFields> {
    let node = tree.node(column).filter(|node| node.kind().is_column())?;
    let meta = node.as_column().map(Column::meta);
    Some(ColumnFields {
        long_name: meta.map(|m| m.long_name.clone()).unwrap_or_default(),
        short_name: node.name().to_string(),
        units: meta.map(|m| m.unit.clone()).unwrap_or_default(),
        comments: meta.map(|m| m.comment.clone()).unwrap_or_default(),
        x_prime: meta
            .and_then(|m| m.x_prime)
            .map(crate::number_format::format_grid)
            .unwrap_or_default(),
        sheet: Vec::new(),
    })
}

/// The fields of every column of the worksheet that holds `column`, in sheet
/// order (#501, `#col.C`). Empty if `column` is not a column of the tree.
pub fn sheet_fields(tree: &Tree, column: NodeId) -> Vec<ColumnFields> {
    let Ok(Some(sheet)) = tree.parent(column) else {
        return Vec::new();
    };
    let Ok(children) = tree.children(sheet) else {
        return Vec::new();
    };
    children
        .iter()
        .filter_map(|id| column_fields(tree, *id))
        .collect()
}

/// `fields` with its worksheet attached when `text` may read `col` (#501):
/// the other texts carry nothing extra.
pub fn with_sheet(
    mut fields: ColumnFields,
    tree: &Tree,
    column: NodeId,
    text: &str,
) -> ColumnFields {
    if text.contains("col") {
        fields.sheet = sheet_fields(tree, column);
    }
    fields
}

/// A graph text whose variables read a column (#501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTarget {
    /// The graph title: the first layer that has a series.
    Graph,
    /// A layer's title or one of its annotations.
    Layer(usize),
    /// Title of the bottom axis of a layer.
    BottomAxis(usize),
    /// Title of the top axis of a layer.
    TopAxis(usize),
    /// Title of the left axis of a layer.
    LeftAxis(usize),
    /// Title of the right axis of a layer: a mirror, which reads no column.
    RightAxis(usize),
    /// Break label of a colour bar: the first series of that group.
    Group(usize, u32),
    /// The colour bar's title: the first group of the bar, in graph order.
    ColorBar(usize),
}

/// The column the variables of a text of `target` read (#501, Origin-like): the
/// X column of the first series for a bottom or top axis, the Y column of the
/// first series for a left axis (a right axis is the left one of its layer), the Y column of the
/// first series of the layer for a title or an annotation, the Y column of the
/// first series of the group for a colour bar. A hidden series counts, a row
/// series (#166) does not. `None`: no such series, or its column is gone (the
/// caller shows the broken reference).
pub fn text_context(tree: &Tree, spec: &PlotSpec, target: TextTarget) -> Option<NodeId> {
    let column_of = |series: &SeriesSpec, x: bool| -> Option<NodeId> {
        let id = if x { series.x } else { Some(series.y) }?;
        column_fields(tree, id).map(|_| id)
    };
    let first = |panel: usize, keep: &dyn Fn(&SeriesSpec) -> bool| {
        spec.panels
            .get(panel)
            .and_then(|panel| panel.series.iter().find(|s| s.row.is_none() && keep(s)))
    };
    match target {
        TextTarget::Graph => spec
            .panels
            .iter()
            .position(|panel| panel.series.iter().any(|s| s.row.is_none()))
            .and_then(|panel| text_context(tree, spec, TextTarget::Layer(panel))),
        TextTarget::Layer(panel) => first(panel, &|_| true).and_then(|s| column_of(s, false)),
        TextTarget::BottomAxis(panel) | TextTarget::TopAxis(panel) => {
            // An ordinary layer with no curve of its own (all of them on a
            // right Y axis layer, #769) reads the X of the layers that follow
            // its X axis.
            let empty = spec
                .panels
                .get(panel)
                .is_some_and(|p| p.overlay.is_none() && p.series.is_empty());
            let followed = || {
                crate::compose::right_axis_layers(spec, panel)
                    .into_iter()
                    .filter(|index| empty && crate::compose::overlay_base(spec, *index) == panel)
                    .find_map(|index| first(index, &|_| true))
            };
            first(panel, &|_| true)
                .or_else(followed)
                .and_then(|s| column_of(s, true))
        }
        TextTarget::LeftAxis(panel) => first(panel, &|_| true).and_then(|s| column_of(s, false)),
        TextTarget::RightAxis(_) => None,
        TextTarget::Group(panel, group) => {
            first(panel, &|s| s.group == Some(group)).and_then(|s| column_of(s, false))
        }
        TextTarget::ColorBar(panel) => {
            let layer = spec.panels.get(panel)?;
            let bar = layer.color_bar_in_order()?;
            let group = bar.segments.first()?.group;
            text_context(tree, spec, TextTarget::Group(panel, group))
        }
    }
}

/// Gives the axes of a **new** graph their default title (#506): the Typst
/// template [`stokesforge_plot::AXIS_TITLE_TEMPLATE`], on each axis whose
/// context column exists *now*, so it never draws « broken reference » (an
/// empty graph, a row series, a Y without X stay untitled). Only the bottom
/// and left axes of a layer are filled; an overlaid layer's bottom (the X
/// drawn on top, #167) stays empty, its left (the Y2, Y3, Y4 column) is
/// filled. An axis that already has a title keeps it. Later additions (Add
/// Layer, more series) fill nothing: call this at creation only.
pub fn with_default_axis_titles(tree: &Tree, mut spec: PlotSpec) -> PlotSpec {
    for index in 0..spec.panels.len() {
        let overlay = spec.panels.get(index).is_some_and(|p| p.overlay.is_some());
        let bottom = !overlay && text_context(tree, &spec, TextTarget::BottomAxis(index)).is_some();
        let left = text_context(tree, &spec, TextTarget::LeftAxis(index)).is_some();
        let Some(panel) = spec.panels.get_mut(index) else {
            continue;
        };
        for (fill, axis) in [(bottom, &mut panel.bottom), (left, &mut panel.left)] {
            if fill && axis.label.is_empty() {
                axis.label = stokesforge_plot::AXIS_TITLE_TEMPLATE.to_owned();
            }
        }
    }
    spec
}

/// Displayed name of a series: `SeriesSpec::name` if set, otherwise the
/// long name of the Y column, otherwise its node name, otherwise
/// [`SeriesLabel::Missing`] if the column no longer exists.
///
/// **Single source**: the graph legend (via [`resolve_series`]) and the
/// series list of the properties window (`stokesforge-app`) both call it,
/// so that a rename or a rule change reaches
/// both (issue #25). It lives here, in `stokesforge-core`, because it is
/// the place that knows how to read a column; the interface need not rewrite it.
///
/// `text` is the « Text from » setting of the legend that lists the series
/// (#499): which header row gives the text. A typed name still wins; with
/// the default setting the result is the one described above. An empty chosen
/// row gives an **empty** text (no fallback), except for the default source.
pub fn series_label(series: &SeriesSpec, tree: &Tree, text: &LegendText) -> SeriesLabel {
    if !series.name.is_empty() {
        let fields = if series.row.is_some() {
            ColumnFields::default()
        } else {
            with_sheet(
                column_fields(tree, series.y).unwrap_or_default(),
                tree,
                series.y,
                &series.name,
            )
        };
        return SeriesLabel::Typed {
            name: series.name.clone(),
            fields,
        };
    }
    if let Some(row) = series.row {
        // "Row" series (#166): the row is its name, as in the grid, or the
        // cell of a chosen column on that row (#499).
        return match text.row_column.and_then(|id| row_cell_text(tree, id, row)) {
            Some(cell) => SeriesLabel::Text(cell),
            None => SeriesLabel::Row(row),
        };
    }
    let Some(y_node) = tree.node(series.y).filter(|node| node.kind().is_column()) else {
        return SeriesLabel::Missing;
    };
    let fields = column_fields(tree, series.y).unwrap_or_default();
    let long_name = fields.long_name.as_str();
    let field = |field: LegendField| -> String { fields.get(field).to_owned() };
    let joined = |first: LegendField, separator: &str, second: LegendField, wrap: bool| {
        let (a, b) = (field(first), field(second));
        match (a.is_empty(), b.is_empty()) {
            (_, true) => a,
            (true, false) if wrap => format!("({b})"),
            (true, false) => b,
            (false, false) if wrap => format!("{a} ({b})"),
            (false, false) => format!("{a}{separator}{b}"),
        }
    };
    match &text.from {
        LegendTextFrom::LongName | LegendTextFrom::Unknown(_) => {
            SeriesLabel::Text(if long_name.is_empty() {
                y_node.name().to_string()
            } else {
                long_name.to_string()
            })
        }
        LegendTextFrom::Comments => SeriesLabel::Text(field(LegendField::Comments)),
        LegendTextFrom::XPrime => SeriesLabel::Text(field(LegendField::XPrime)),
        LegendTextFrom::Units => SeriesLabel::Text(field(LegendField::Units)),
        LegendTextFrom::ShortName => SeriesLabel::Text(field(LegendField::ShortName)),
        LegendTextFrom::LongNameUnits => {
            SeriesLabel::Text(joined(LegendField::LongName, "", LegendField::Units, true))
        }
        LegendTextFrom::LongNameComments => SeriesLabel::Text(joined(
            LegendField::LongName,
            ", ",
            LegendField::Comments,
            false,
        )),
        LegendTextFrom::Custom => SeriesLabel::Template {
            template: text.template.clone(),
            fields: with_sheet(fields, tree, series.y, &text.template),
        },
    }
}

/// The value that places `series` on a colour bar (#499, C2), read from the
/// bar's value source `bar.value`: the x' row by default, or the comments,
/// long name, short name or units row, whose text must be a single number
/// (`number_format::parse_input`; « 57 min » is no value). A row series reads
/// the cell of `bar.row_column` on its row. `None` if there is no readable
/// finite number: the curve keeps its colour and is reported.
pub fn series_value(series: &SeriesSpec, tree: &Tree, bar: &ColorBarSpec) -> Option<f64> {
    if let Some(row) = series.row {
        let id = bar.row_column?;
        let column = tree.node(id)?.as_column()?;
        return match column.cell(row) {
            crate::column::MixedCell::Number(value) => value.is_finite().then_some(value),
            crate::column::MixedCell::Text(text) => crate::number_format::parse_input(&text),
            crate::column::MixedCell::Empty => None,
        };
    }
    let node = tree.node(series.y).filter(|node| node.kind().is_column())?;
    let meta = node.as_column().map(Column::meta)?;
    match bar.value.field() {
        LegendField::XPrime => meta.x_prime.filter(|value| value.is_finite()),
        LegendField::Comments => crate::number_format::parse_input(&meta.comment),
        LegendField::Units => crate::number_format::parse_input(&meta.unit),
        LegendField::LongName => crate::number_format::parse_input(&meta.long_name),
        LegendField::ShortName => crate::number_format::parse_input(node.name()),
    }
}

/// Text of the cell `row` of the column `id` (#499), `None` if the column no
/// longer exists (the label then falls back to « Row N »).
fn row_cell_text(tree: &Tree, id: NodeId, row: usize) -> Option<String> {
    let column = tree.node(id)?.as_column()?;
    Some(match column.cell(row) {
        crate::column::MixedCell::Empty => String::new(),
        crate::column::MixedCell::Number(value) => crate::number_format::format_grid(value),
        crate::column::MixedCell::Text(text) => text,
    })
}

/// `f64` view of a column referenced by `id`, or `None` if the reference is
/// broken (port of `_numeric`, `resolve.py` line 77). There is no longer a
/// non-plottable column type: a `Mixed` column — including a
/// fully textual column — plots its numeric cells and is `NaN`
/// elsewhere (see [`Column::numeric_view`]).
///
/// Zero copy for a numeric or date-time column; one copy for a
/// **mixed** column, which has no contiguous `f64` buffer to share — see
/// [`Column::numeric_view`], which carries the detail and the cost of this sole
/// exception to the "zero copy" property of this module.
fn resolve_numeric(tree: &Tree, id: NodeId) -> Option<Arc<Vec<f64>>> {
    resolve_column(tree, id).and_then(Column::numeric_view)
}

/// Resolves a series. Never raises: a broken reference is a state
/// (port of `resolve_series`, `resolve.py` line 165).
pub fn resolve_series<'s>(tree: &Tree, series: &'s SeriesSpec) -> ResolvedSeries<'s> {
    resolve_series_in(tree, series, &LegendText::default())
}

/// [`resolve_series`] for a series listed by a legend whose « Text from »
/// setting is `text` (#499).
pub fn resolve_series_in<'s>(
    tree: &Tree,
    series: &'s SeriesSpec,
    text: &LegendText,
) -> ResolvedSeries<'s> {
    let mut resolved = resolve_series_data(tree, series, text);
    resolved.stale = [Some(series.y), series.x, series.x_error, series.y_error]
        .into_iter()
        .flatten()
        .any(|column| column_is_stale(tree, column));
    resolved
}

/// True if `column` is written by an out-of-date analysis calculation.
fn column_is_stale(tree: &Tree, column: NodeId) -> bool {
    tree.calculation_of_column(column)
        .and_then(|(id, _)| tree.calculation(id))
        .is_some_and(|calc| calc.stale.is_some())
}

fn resolve_series_data<'s>(
    tree: &Tree,
    series: &'s SeriesSpec,
    text: &LegendText,
) -> ResolvedSeries<'s> {
    let label = series_label(series, tree, text);
    if let Some(row) = series.row {
        return resolve_row_series(tree, series, row, label);
    }
    let mut missing = Vec::new();

    let y = resolve_numeric(tree, series.y);
    if y.is_none() {
        missing.push(MissingRole::Y);
    }

    let mut x = None;
    if series.plot_type.needs_x() {
        if let Some(x_id) = series.x {
            x = resolve_numeric(tree, x_id);
            if x.is_none() {
                missing.push(MissingRole::X);
            }
        }
    }

    let mut x_error = None;
    if let Some(id) = series.x_error {
        x_error = resolve_numeric(tree, id);
        if x_error.is_none() {
            missing.push(MissingRole::XError);
        }
    }

    let mut y_error = None;
    if let Some(id) = series.y_error {
        y_error = resolve_numeric(tree, id);
        if y_error.is_none() {
            missing.push(MissingRole::YError);
        }
    }

    if !missing.is_empty() {
        return ResolvedSeries {
            spec: series,
            label,
            x: None,
            y: None,
            x_error: None,
            y_error: None,
            missing,
            truncated: false,
            stale: false,
            value: None,
        };
    }

    // Columns of free length (a decision of the core): the plot covers the
    // common prefix instead of being refused.
    //
    // A10 (`guide-de-correction-robustesse.md` §F1): `n` — the number of
    // points of the series — comes only from the **data** columns (`x`,
    // `y`), which go in pairs and are truncated together. The error
    // columns are **per-point annotations**: they do not take part in
    // this computation, otherwise a too-short (or empty) error column
    // would truncate the signal itself — which is exactly the anomaly.
    let lengths: Vec<usize> = [&x, &y]
        .into_iter()
        .flatten()
        .map(|values| values.len())
        .collect();
    let n = lengths.iter().copied().min().unwrap_or(0);
    let error_lengths: Vec<usize> = [&x_error, &y_error]
        .into_iter()
        .flatten()
        .map(|values| values.len())
        .collect();
    let truncated =
        lengths.iter().any(|&len| len != n) || error_lengths.iter().any(|&len| len != n);

    if x.is_none() && series.plot_type.needs_x() {
        // Implicit x: the row index, Origin style when no X
        // column is designated. Built on the fly, never stored.
        x = Some(Arc::new((0..n).map(|i| i as f64).collect()));
    }

    ResolvedSeries {
        spec: series,
        label,
        x: x.map(|values| ResolvedValues::new(values, n)),
        y: y.map(|values| ResolvedValues::new(values, n)),
        x_error: x_error.map(|values| conform_error_values(values, n)),
        y_error: y_error.map(|values| conform_error_values(values, n)),
        missing,
        truncated,
        stale: false,
        value: None,
    }
}

/// Resolves a "row" series (#166): one value per column of the sheet of
/// `series.y` that carries a finite x' value, in sheet order —
/// y = the cell of row `row` (`NaN` if the column is shorter,
/// or if the cell is not a number), x = the x' of the
/// column. A sheet with no x' column gives an empty series, not a
/// broken reference; only the loss of the anchor column (`y`) is one.
fn resolve_row_series<'s>(
    tree: &Tree,
    series: &'s SeriesSpec,
    row: usize,
    label: SeriesLabel,
) -> ResolvedSeries<'s> {
    let broken = |label: SeriesLabel| ResolvedSeries {
        spec: series,
        label,
        x: None,
        y: None,
        x_error: None,
        y_error: None,
        missing: vec![MissingRole::Y],
        truncated: false,
        stale: false,
        value: None,
    };
    let Some(sheet) =
        resolve_column(tree, series.y).and_then(|_| tree.parent(series.y).ok().flatten())
    else {
        return broken(label);
    };
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for &id in tree.node(sheet).map(Node::children).unwrap_or_default() {
        let Some(column) = resolve_column(tree, id) else {
            continue;
        };
        let Some(x_prime) = column.meta().x_prime.filter(|value| value.is_finite()) else {
            continue;
        };
        x.push(x_prime);
        y.push(
            column
                .numeric_view()
                .and_then(|values| values.get(row).copied())
                .unwrap_or(f64::NAN),
        );
    }
    let n = x.len();
    ResolvedSeries {
        spec: series,
        label,
        x: Some(ResolvedValues::new(Arc::new(x), n)),
        y: Some(ResolvedValues::new(Arc::new(y), n)),
        x_error: None,
        y_error: None,
        missing: Vec::new(),
        truncated: false,
        stale: false,
        value: None,
    }
}

/// Conforms an error column (error bar in X or in Y) to the length
/// `n` of the data it annotates (A10, `guide-de-correction-robustesse.md`
/// §F1): truncated if it is longer, **padded with `NaN`** — the model's
/// missing value — if it is shorter, never the reverse
/// (shortening `x`/`y` to align with it).
///
/// Zero copy in the usual case (enough values, or too many): it is only
/// a truncated view on the same `Arc`, like [`ResolvedValues::new`]
/// everywhere else. A too-short error column is the rare case; it
/// alone pays a copy (the original buffer, padded with `NaN`), rather than
/// making `x`/`y` pay for a truncation that would lose measurements.
fn conform_error_values(values: Arc<Vec<f64>>, n: usize) -> ResolvedValues {
    if values.len() >= n {
        return ResolvedValues::new(values, n);
    }
    let mut padded = (*values).clone();
    padded.resize(n, f64::NAN);
    ResolvedValues::new(Arc::new(padded), n)
}

/// Resolves all the series of a panel, in order, read by its own text
/// setting. [`resolve_spec`] reads that of the legend that shows them.
pub fn resolve_panel<'s>(tree: &Tree, panel: &'s PanelSpec) -> ResolvedPanel<'s> {
    resolve_panel_in(tree, panel, &panel.legend.text)
}

fn resolve_panel_in<'s>(tree: &Tree, panel: &'s PanelSpec, text: &LegendText) -> ResolvedPanel<'s> {
    ResolvedPanel {
        spec: panel,
        series: panel
            .series
            .iter()
            .map(|series| {
                let mut resolved = resolve_series_in(tree, series, text);
                resolved.value = panel
                    .color_bar
                    .as_ref()
                    .and_then(|bar| series_value(series, tree, bar));
                resolved
            })
            .collect(),
    }
}

/// Resolves all the series of a graph. Never raises.
///
/// Cost independent of the number of points: one `NodeId` resolution and one
/// `Arc` clone per referenced column, never a copy of the data
/// (port of `resolve_spec`, `resolve.py` line 227).
pub fn resolve_spec<'s>(tree: &Tree, spec: &'s PlotSpec) -> ResolvedPlot<'s> {
    let mut panels: Vec<ResolvedPanel<'s>> = spec
        .panels
        .iter()
        .enumerate()
        .map(|(index, panel)| resolve_panel_in(tree, panel, spec.legend_text_of(index)))
        .collect();
    // The graph may waive the warning for out-of-date series (#198).
    if !spec.stale_warning {
        for series in panels.iter_mut().flat_map(|panel| panel.series.iter_mut()) {
            series.stale = false;
        }
    }
    ResolvedPlot { spec, panels }
}

/// Width of the bars: the requested one if positive, otherwise 80% of the
/// median step of the x values.
///
/// Here, in the core, and not in a renderer: the deduction must not
/// give two different widths depending on the engine that paints — this is the
/// same reason that gave birth to `PlotSpec` (port of `bar_width`,
/// `resolve.py` line 287).
///
/// `requested` is already an `Option<f64>` rather than the Python `float`
/// zero sentinel: this is the decision of R2 (`SeriesSpec::bar_width`,
/// `None` = deduced), so no `> 0` test to do here to tell it apart
/// from an explicit value of zero.
pub fn bar_width(x: Option<&[f64]>, requested: Option<f64>) -> f64 {
    // A6 — an absurd requested width (negative, zero, NaN or infinite)
    // is not a width: it is treated as absent and we fall back on
    // the deduction, rather than returning it as is to the renderer.
    if let Some(requested) = requested.filter(|w| w.is_finite() && *w > 0.0) {
        return requested;
    }
    let Some(x) = x else {
        return 1.0;
    };
    if x.len() < 2 {
        return 1.0;
    }
    let mut sorted = x.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut steps: Vec<f64> = sorted
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|step| step.is_finite() && *step > 0.0)
        .collect();
    if steps.is_empty() {
        return 1.0;
    }
    steps.sort_by(f64::total_cmp);
    median_of_sorted(&steps) * 0.8
}

/// Median of an already sorted slice (mean of the two central values if
/// the length is even, like `numpy.median`).
fn median_of_sorted(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

/// Bounds and counts of a histogram, `NaN` excluded ("finite" in the Python
/// code).
///
/// In the core, with no heavy computation dependency (no `numpy` — nor a
/// Rust equivalent like `ndarray`: `stokesforge-core` stays free of
/// computation dependencies, brief of phase R3), so that the computation is
/// testable alone and shared by any future renderer (port of `histogram`,
/// `resolve.py` line 304). `bins` is already a `NonZeroU32` on the
/// `SeriesSpec::histogram_bins` side — no `max(1, …)` to redo here, R2 has
/// already made it impossible to express zero classes.
pub fn histogram(values: &[f64], bins: NonZeroU32) -> (Vec<f64>, Vec<f64>) {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return (vec![0.0], Vec::new());
    }
    let bins = bins.get() as usize;

    let mut min = finite[0];
    let mut max = finite[0];
    for &v in &finite[1..] {
        min = min.min(v);
        max = max.max(v);
    }
    // `numpy.histogram` widens a degenerate interval by 0.5 on each
    // side rather than dividing by a zero width.
    let (first_edge, last_edge) = if min == max {
        (min - 0.5, max + 0.5)
    } else {
        (min, max)
    };

    // A5 (`guide-de-correction-robustesse.md`, "A deadline, not a
    // cause") — `last_edge - first_edge` can overflow `f64` (two values
    // close to `±f64::MAX`), which made `width = +inf`, then `NaN`
    // bounds (`inf * 0.0`) and a count that put everything in bin
    // 0. We avoid any non-finite intermediate:
    //
    // - the bounds are computed by convex combination
    //   `first*(1-t) + last*t`, which always stays within `[first, last]`
    //   (hence finite) whatever `first`/`last`, without ever going through
    //   a difference that could overflow;
    // - the position of a value in the histogram is computed via
    //   `half_width = last/2 - first/2` — half the width, but
    //   computed by dividing each bound by two first, never
    //   overflowing — then `t = (v/2 - first/2) / half_width`, which gives the
    //   same result as `(v - first) / width` without ever materializing a
    //   non-finite difference.
    let half_width = last_edge / 2.0 - first_edge / 2.0;

    let edges: Vec<f64> = (0..=bins)
        .map(|i| {
            let t = (i as f64) / (bins as f64);
            first_edge * (1.0 - t) + last_edge * t
        })
        .collect();

    let mut counts = vec![0.0f64; bins];
    for &v in &finite {
        let t = (v / 2.0 - first_edge / 2.0) / half_width;
        let position = t * bins as f64;
        let index = (position.floor() as isize).clamp(0, bins as isize - 1) as usize;
        counts[index] += 1.0;
    }

    (edges, counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::{Column, ColumnMeta, ColumnType, ValueBlock};
    use crate::node::WindowMeta;
    use crate::project::Project;
    use stokesforge_plot::{PanelSpec, PlotType, SeriesSpec};

    fn numeric_column(values: &[f64]) -> Column {
        Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(values.to_vec()),
            ColumnMeta::default(),
        )
        .expect("valid numeric column")
    }

    /// Fixture: a project with a sheet containing the columns `x`, `y`
    /// (two points) and `text` (an entirely textual mixed column, with no
    /// numeric content), plus a graph.
    struct Fixture {
        project: Project,
        x: NodeId,
        y: NodeId,
        text: NodeId,
        graph: NodeId,
    }

    impl Fixture {
        fn new() -> Self {
            let mut project = Project::new("Demo").expect("valid project");
            let root = project.root();
            let book = project.add_empty_workbook(root, None).expect("workbook");
            let sheet = project.add_worksheet(book, None).expect("sheet");
            let x = project
                .add_column(sheet, None, Some("X"), numeric_column(&[0.0, 1.0, 2.0]))
                .expect("column X");
            let y = project
                .add_column(sheet, None, Some("Y"), numeric_column(&[10.0, 20.0, 30.0]))
                .expect("column Y");
            let text = project
                .add_column(
                    sheet,
                    None,
                    Some("T"),
                    Column::from_text(&[Some("a".to_string()), Some("b".to_string())]),
                )
                .expect("text column");
            let graph = project
                .add_graph(root, None, PlotSpec::default())
                .expect("graph");
            Self {
                project,
                x,
                y,
                text,
                graph,
            }
        }
    }

    #[test]
    fn a_fully_resolved_series_carries_zero_copy_views() {
        let f = Fixture::new();
        let series = SeriesSpec::new_xy(f.x, f.y);
        let resolved = resolve_series(f.project.tree(), &series);

        assert!(resolved.ok());
        assert!(!resolved.broken());
        assert_eq!(resolved.missing, Vec::new());
        assert_eq!(resolved.point_count(), 3);
        assert_eq!(resolved.x.unwrap().as_slice(), &[0.0, 1.0, 2.0]);
        assert_eq!(resolved.y.unwrap().as_slice(), &[10.0, 20.0, 30.0]);
    }

    /// Task 3.6, first part: renaming a column referenced by a
    /// graph leaves the graph resolvable — the reference is a `NodeId`, the
    /// rename does not touch it (decision §11.1 of `architecture-choisie.md`).
    #[test]
    fn renaming_the_referenced_column_leaves_the_series_resolvable() {
        let f = Fixture::new();
        let mut project = f.project;
        let series = SeriesSpec::new_xy(f.x, f.y);

        let before = resolve_series(project.tree(), &series);
        assert!(before.ok());

        project.rename(f.y, "Voltage").expect("valid rename");

        let after = resolve_series(project.tree(), &series);
        assert!(after.ok(), "the rename must not break resolution");
        assert!(!after.broken());
        assert_eq!(after.y.unwrap().as_slice(), &[10.0, 20.0, 30.0]);
        // The displayed name follows the rename: the column is now called
        // "Voltage", and nothing in the spec freezes the old name "Y".
        assert_eq!(
            series_label(&series, project.tree(), &LegendText::default()),
            SeriesLabel::Text("Voltage".to_string()),
            "the displayed name must follow the column rename"
        );
    }

    /// Task 3.6, second part: deleting the referenced column produces an
    /// **explicit** broken reference in the resolution result — never
    /// a silently empty series. It is `ResolvedSeries::ok() == false`
    /// with `missing` non-empty, not a panic nor a series removed from the spec.
    #[test]
    fn a_broken_reference_is_a_state_not_a_panic() {
        let f = Fixture::new();
        let mut project = f.project;
        project.remove(f.y).expect("deletion of column Y");
        let series = SeriesSpec::new_xy(f.x, f.y);

        let resolved = resolve_series(project.tree(), &series);

        assert!(!resolved.ok());
        assert!(resolved.broken());
        assert_eq!(resolved.missing, vec![MissingRole::Y]);
        assert!(resolved.y.is_none());
        assert!(
            resolved.x.is_none(),
            "the whole series is marked, not just Y"
        );
        assert_eq!(
            resolved.label,
            SeriesLabel::Missing,
            "an unnamed series with no Y column is data, not a sentence"
        );
    }

    /// There is no longer a non-plottable column type (`Text` disappeared in
    /// favor of `Mixed`): an entirely textual column resolves its
    /// series normally, simply without a single numeric point — this
    /// is not a broken reference.
    #[test]
    fn a_fully_textual_column_resolves_with_no_numeric_points() {
        let f = Fixture::new();
        let series = SeriesSpec::new(f.text);
        let resolved = resolve_series(f.project.tree(), &series);
        assert!(resolved.ok(), "a mixed column is never a broken reference");
        assert!(resolved.missing.is_empty());
        let slice = resolved.y.expect("resolved y values");
        assert!(slice.as_slice().iter().all(|value| value.is_nan()));
    }

    /// A **mixed** column is plottable, unlike a text column:
    /// the series resolves, and only the numeric cells carry a
    /// value — the others are `NaN`, which the renderer already discards.
    #[test]
    fn a_mixed_column_resolves_and_only_its_numbers_carry_a_value() {
        use crate::column::MixedCell;

        let mut project = Project::new("Demo").expect("valid project");
        let root = project.root();
        let book = project.add_empty_workbook(root, None).expect("workbook");
        let sheet = project.add_worksheet(book, None).expect("sheet");
        let y = project
            .add_column(
                sheet,
                None,
                Some("Y"),
                Column::from_mixed(&[
                    MixedCell::Number(1.2),
                    MixedCell::Text("n/a".to_string()),
                    MixedCell::Empty,
                    MixedCell::Number(1.5),
                ]),
            )
            .expect("mixed column");

        let series = SeriesSpec::new(y);
        let resolved = resolve_series(project.tree(), &series);

        assert!(resolved.ok(), "a mixed column is not a broken reference");
        assert!(!resolved.broken());
        assert_eq!(resolved.point_count(), 4);
        let values = resolved.y.expect("resolved y values");
        let slice = values.as_slice();
        assert_eq!(slice[0], 1.2);
        assert!(slice[1].is_nan(), "the text cell is not plotted");
        assert!(slice[2].is_nan(), "the empty cell is not plotted");
        assert_eq!(slice[3], 1.5);
    }

    /// A "kinetics" sheet: A, B, C have an x' (0, 10, 20), D does not.
    fn kinetics() -> (Project, NodeId, Vec<NodeId>) {
        let mut project = Project::new("Kinetics").expect("valid project");
        let root = project.root();
        let book = project.add_empty_workbook(root, None).expect("workbook");
        let sheet = project.add_worksheet(book, None).expect("sheet");
        let mut ids = Vec::new();
        for (name, values, x_prime) in [
            ("A", [1.0, 2.0, 3.0], Some(0.0)),
            ("B", [4.0, 5.0, 6.0], Some(10.0)),
            ("C", [7.0, 8.0, 9.0], Some(20.0)),
            ("D", [0.0, 0.0, 0.0], None),
        ] {
            let id = project
                .add_column(sheet, None, Some(name), Column::from_f64(&values))
                .expect("column");
            let mut meta = project
                .tree()
                .node(id)
                .unwrap()
                .as_column()
                .unwrap()
                .meta()
                .clone();
            meta.x_prime = x_prime;
            project.set_column_meta(id, meta).expect("x'");
            ids.push(id);
        }
        (project, sheet, ids)
    }

    /// #166: a "row" series plots, for each column that carries an x',
    /// the cell of its row at the abscissa x'; the column without an x' is not in it.
    #[test]
    fn a_row_series_plots_the_row_against_the_x_prime_of_each_column() {
        let (project, _, ids) = kinetics();
        let series = SeriesSpec {
            row: Some(1),
            ..SeriesSpec::new(ids[0])
        };
        let resolved = resolve_series(project.tree(), &series);
        assert!(resolved.ok());
        assert_eq!(resolved.label, SeriesLabel::Row(1));
        assert_eq!(resolved.point_count(), 3);
        assert_eq!(resolved.x.as_ref().unwrap().as_slice(), &[0.0, 10.0, 20.0]);
        assert_eq!(resolved.y.as_ref().unwrap().as_slice(), &[2.0, 5.0, 8.0]);
    }

    /// A `row` read from a file may be `usize::MAX`: the label must
    /// not overflow (#316).
    #[test]
    fn a_row_series_label_does_not_overflow_on_the_largest_row() {
        let (project, _, ids) = kinetics();
        let series = SeriesSpec {
            row: Some(usize::MAX),
            ..SeriesSpec::new(ids[0])
        };
        assert_eq!(
            series_label(&series, project.tree(), &LegendText::default()),
            SeriesLabel::Row(usize::MAX)
        );
    }

    /// A row beyond a shorter column is `NaN` (the point is not
    /// plotted), and the abscissa of an explicit `x` is ignored.
    #[test]
    fn a_row_series_reads_nan_past_a_short_column_and_ignores_x() {
        let (project, _, ids) = kinetics();
        let series = SeriesSpec {
            row: Some(7),
            x: Some(ids[1]),
            ..SeriesSpec::new(ids[0])
        };
        let resolved = resolve_series(project.tree(), &series);
        assert!(resolved.ok());
        assert_eq!(resolved.x.as_ref().unwrap().as_slice(), &[0.0, 10.0, 20.0]);
        assert!(resolved
            .y
            .as_ref()
            .unwrap()
            .as_slice()
            .iter()
            .all(|v| v.is_nan()));
    }

    /// Without an x' column in the sheet, the series is empty but not broken;
    /// without its anchor column, it is.
    #[test]
    fn a_row_series_is_empty_without_x_prime_and_broken_without_its_anchor() {
        let (mut project, _, ids) = kinetics();
        for id in &ids[..3] {
            let mut meta = project
                .tree()
                .node(*id)
                .unwrap()
                .as_column()
                .unwrap()
                .meta()
                .clone();
            meta.x_prime = None;
            project.set_column_meta(*id, meta).expect("x'");
        }
        let series = SeriesSpec {
            row: Some(0),
            ..SeriesSpec::new(ids[0])
        };
        let resolved = resolve_series(project.tree(), &series);
        assert!(!resolved.broken(), "empty, not broken");
        assert_eq!(resolved.point_count(), 0);

        project.remove(ids[0]).expect("deletion");
        let resolved = resolve_series(project.tree(), &series);
        assert!(resolved.broken());
        assert_eq!(resolved.missing, vec![MissingRole::Y]);
    }

    #[test]
    fn no_x_column_means_the_implicit_row_index() {
        let f = Fixture::new();
        let series = SeriesSpec::new(f.y);
        let resolved = resolve_series(f.project.tree(), &series);
        assert!(resolved.ok());
        assert_eq!(resolved.x.unwrap().as_slice(), &[0.0, 1.0, 2.0]);
    }

    #[test]
    fn a_histogram_series_never_asks_for_x() {
        let f = Fixture::new();
        let series = SeriesSpec {
            plot_type: PlotType::Histogram,
            ..SeriesSpec::new(f.y)
        };
        let resolved = resolve_series(f.project.tree(), &series);
        assert!(resolved.ok());
        assert!(resolved.x.is_none());
    }

    #[test]
    fn mismatched_lengths_truncate_to_the_common_prefix() {
        let mut project = Project::new("Demo").expect("valid project");
        let root = project.root();
        let book = project.add_empty_workbook(root, None).expect("workbook");
        let sheet = project.add_worksheet(book, None).expect("sheet");
        let x = project
            .add_column(
                sheet,
                None,
                Some("X"),
                numeric_column(&[0.0, 1.0, 2.0, 3.0]),
            )
            .expect("column X");
        let y = project
            .add_column(sheet, None, Some("Y"), numeric_column(&[10.0, 20.0]))
            .expect("column Y, shorter");

        let series = SeriesSpec::new_xy(x, y);
        let resolved = resolve_series(project.tree(), &series);

        assert!(resolved.ok());
        assert!(resolved.truncated);
        assert_eq!(resolved.x.unwrap().as_slice(), &[0.0, 1.0]);
        assert_eq!(resolved.y.unwrap().as_slice(), &[10.0, 20.0]);
    }

    #[test]
    fn explicit_name_wins_over_the_column_name() {
        let f = Fixture::new();
        let series = SeriesSpec {
            name: "My series".to_string(),
            ..SeriesSpec::new(f.y)
        };
        assert_eq!(
            series_label(&series, f.project.tree(), &LegendText::default()),
            SeriesLabel::Typed {
                name: "My series".to_string(),
                fields: column_fields(f.project.tree(), f.y).expect("column"),
            }
        );
    }

    #[test]
    fn empty_name_falls_back_to_the_long_name_then_the_column_name() {
        let f = Fixture::new();
        let series = SeriesSpec::new(f.y);
        assert_eq!(
            series_label(&series, f.project.tree(), &LegendText::default()),
            SeriesLabel::Text("Y".to_string())
        );

        let mut project = f.project;
        project
            .set_column_meta(
                f.y,
                ColumnMeta {
                    long_name: "Voltage".to_string(),
                    ..ColumnMeta::default()
                },
            )
            .expect("valid metadata");
        assert_eq!(
            series_label(&series, project.tree(), &LegendText::default()),
            SeriesLabel::Text("Voltage".to_string())
        );
    }

    /// A project whose column `Y` carries every header row (#499).
    fn headers() -> (Project, NodeId, NodeId) {
        let f = Fixture::new();
        let mut project = f.project;
        project
            .set_column_meta(
                f.y,
                ColumnMeta {
                    long_name: "Abs *max* #1".to_string(),
                    unit: "u.a.".to_string(),
                    comment: "scan 3".to_string(),
                    x_prime: Some(57.0),
                    ..ColumnMeta::default()
                },
            )
            .expect("meta");
        (project, f.x, f.y)
    }

    /// #501: a project whose X, Y and T columns carry the long names XL, YL
    /// and TL, and a layer with a hidden series (X, Y, left, group 1) before a
    /// right-hand one (X, T, group 2).
    fn context_fixture() -> (Project, PlotSpec, [NodeId; 3]) {
        let f = Fixture::new();
        let mut project = f.project;
        for (id, name) in [(f.x, "XL"), (f.y, "YL"), (f.text, "TL")] {
            project
                .set_column_meta(
                    id,
                    ColumnMeta {
                        long_name: name.to_string(),
                        ..ColumnMeta::default()
                    },
                )
                .expect("meta");
        }
        let mut first = SeriesSpec::new_xy(f.x, f.y);
        first.visible = false;
        first.group = Some(1);
        let mut second = SeriesSpec::new_xy(f.x, f.text);
        second.group = Some(2);
        let mut panel = PanelSpec::default();
        panel.series.push(first);
        panel.series.push(second);
        let mut bar = ColorBarSpec::default();
        bar.segments.push(stokesforge_plot::ColorBarSegment::new(2));
        panel.color_bar = Some(bar);
        // A right axis layer whose curve reads the text column.
        let mut right =
            PanelSpec::overlay_on(&panel, stokesforge_plot::OverlaySpec::new(false, true));
        right.series.push(SeriesSpec::new_xy(f.x, f.text));
        let spec = PlotSpec {
            panels: vec![panel, right].into(),
            ..PlotSpec::default()
        };
        (project, spec, [f.x, f.y, f.text])
    }

    #[test]
    fn a_text_context_follows_the_origin_like_rules() {
        let (project, spec, [x, y, t]) = context_fixture();
        let at = |target| text_context(project.tree(), &spec, target);
        // Axis titles: X of the first series; Y of the first series of the
        // layer, a right axis being the left one of its layer.
        assert_eq!(at(TextTarget::BottomAxis(0)), Some(x));
        assert_eq!(at(TextTarget::TopAxis(0)), Some(x));
        assert_eq!(
            at(TextTarget::LeftAxis(0)),
            Some(y),
            "a hidden series counts"
        );
        assert_eq!(at(TextTarget::LeftAxis(1)), Some(t));
        assert_eq!(at(TextTarget::RightAxis(0)), None, "a mirror");
        // Titles and annotations: Y of the layer's first series.
        assert_eq!(at(TextTarget::Graph), Some(y));
        assert_eq!(at(TextTarget::Layer(0)), Some(y));
        // Colour bar: the first series of its group.
        assert_eq!(at(TextTarget::Group(0, 2)), Some(t));
        assert_eq!(at(TextTarget::Group(0, 1)), Some(y));
        assert_eq!(at(TextTarget::ColorBar(0)), Some(t));
        assert_eq!(at(TextTarget::Group(0, 9)), None);
        assert_eq!(at(TextTarget::Layer(5)), None);
    }

    #[test]
    fn a_text_context_skips_row_series_and_reports_broken_columns() {
        let (mut project, mut spec, [_, y, _]) = context_fixture();
        let mut row = SeriesSpec::new(y);
        row.row = Some(0);
        spec.panels.get_mut(0).expect("layer").series.insert(0, row);
        assert_eq!(
            text_context(project.tree(), &spec, TextTarget::Layer(0)),
            Some(y)
        );
        let empty = PlotSpec {
            panels: vec![PanelSpec::default()].into(),
            ..PlotSpec::default()
        };
        assert_eq!(
            text_context(project.tree(), &empty, TextTarget::Graph),
            None
        );
        project.remove(y).expect("delete");
        assert_eq!(
            text_context(project.tree(), &spec, TextTarget::Layer(0)),
            None
        );
        assert_eq!(column_fields(project.tree(), y), None);
    }

    fn from(from: LegendTextFrom) -> LegendText {
        LegendText {
            from,
            ..LegendText::default()
        }
    }

    fn label_of(project: &Project, series: &SeriesSpec, text: &LegendText) -> SeriesLabel {
        series_label(series, project.tree(), text)
    }

    #[test]
    fn each_text_source_reads_its_header_row() {
        let (project, _, y) = headers();
        let series = SeriesSpec::new(y);
        let text = |source| label_of(&project, &series, &from(source));
        let plain = |s: &str| SeriesLabel::Text(s.to_string());
        assert_eq!(text(LegendTextFrom::LongName), plain("Abs *max* #1"));
        assert_eq!(text(LegendTextFrom::Comments), plain("scan 3"));
        assert_eq!(text(LegendTextFrom::Units), plain("u.a."));
        assert_eq!(text(LegendTextFrom::XPrime), plain("57"));
        assert_eq!(text(LegendTextFrom::ShortName), plain("Y"));
        assert_eq!(
            text(LegendTextFrom::LongNameUnits),
            plain("Abs *max* #1 (u.a.)")
        );
        assert_eq!(
            text(LegendTextFrom::LongNameComments),
            plain("Abs *max* #1, scan 3")
        );
    }

    /// Witness: a fallback on Long Name / short name for the other sources
    /// would turn this empty text into « Y ».
    #[test]
    fn an_empty_chosen_row_gives_an_empty_text_without_fallback() {
        let f = Fixture::new();
        let series = SeriesSpec::new(f.y);
        for source in [
            LegendTextFrom::Comments,
            LegendTextFrom::Units,
            LegendTextFrom::XPrime,
        ] {
            assert_eq!(
                label_of(&f.project, &series, &from(source)),
                SeriesLabel::Text(String::new())
            );
        }
        // The default source keeps today's chain: long name, then short name.
        assert_eq!(
            label_of(&f.project, &series, &LegendText::default()),
            SeriesLabel::Text("Y".to_string())
        );
    }

    /// Witness: reading the source before the typed name would show the comment.
    #[test]
    fn a_typed_name_wins_over_the_text_source() {
        let (project, _, y) = headers();
        let series = SeriesSpec {
            name: "mine".to_string(),
            ..SeriesSpec::new(y)
        };
        assert_eq!(
            label_of(&project, &series, &from(LegendTextFrom::Comments)),
            SeriesLabel::Typed {
                name: "mine".to_string(),
                fields: column_fields(project.tree(), y).expect("column"),
            }
        );
    }

    /// Witness: applying the column source to a row series would read the
    /// header of its anchor column instead of « Row N ».
    #[test]
    fn a_row_series_shows_its_row_or_the_cell_of_a_chosen_column() {
        let (project, x, y) = headers();
        let series = SeriesSpec {
            row: Some(1),
            ..SeriesSpec::new(y)
        };
        let by_comment = from(LegendTextFrom::Comments);
        assert_eq!(
            label_of(&project, &series, &by_comment),
            SeriesLabel::Row(1)
        );
        let chosen = LegendText {
            row_column: Some(x),
            ..by_comment
        };
        assert_eq!(
            label_of(&project, &series, &chosen),
            SeriesLabel::Text("1".to_string())
        );
        // A row beyond the column gives an empty text, a vanished column the
        // default « Row N ».
        let beyond = SeriesSpec {
            row: Some(40),
            ..series.clone()
        };
        assert_eq!(
            label_of(&project, &beyond, &chosen),
            SeriesLabel::Text(String::new())
        );
        let gone = LegendText {
            row_column: Some(NodeId::from_raw(9999)),
            ..chosen
        };
        assert_eq!(label_of(&project, &series, &gone), SeriesLabel::Row(1));
    }

    fn bar_from(value: stokesforge_plot::ColorBarValue) -> ColorBarSpec {
        ColorBarSpec {
            value,
            ..ColorBarSpec::default()
        }
    }

    /// #499 step C: the value of a curve is read from the bar's source;
    /// a text must be a single number. Witness: reading x' whatever the
    /// source gives 57 for the comment case.
    #[test]
    fn a_curve_reads_its_value_from_the_chosen_header_row() {
        use stokesforge_plot::ColorBarValue;
        let (mut project, _, y) = headers();
        let series = SeriesSpec::new(y);
        let value =
            |project: &Project, source| series_value(&series, project.tree(), &bar_from(source));
        assert_eq!(value(&project, ColorBarValue::XPrime), Some(57.0));
        // « scan 3 » is no number.
        assert_eq!(value(&project, ColorBarValue::Comments), None);
        let meta = |comment: &str| ColumnMeta {
            comment: comment.to_string(),
            x_prime: Some(57.0),
            ..ColumnMeta::default()
        };
        project.set_column_meta(y, meta("12,5")).expect("meta");
        assert_eq!(value(&project, ColorBarValue::Comments), Some(12.5));
        project.set_column_meta(y, meta("57 min")).expect("meta");
        assert_eq!(value(&project, ColorBarValue::Comments), None);
        // An unknown source reads x'.
        assert_eq!(
            value(&project, ColorBarValue::Unknown("later".into())),
            Some(57.0)
        );
    }

    /// A row series reads the cell of the chosen column on its row; without
    /// a column, or past the data, it has no value.
    #[test]
    fn a_row_series_reads_the_cell_of_the_bars_column() {
        let (project, x, y) = headers();
        let series = SeriesSpec {
            row: Some(1),
            ..SeriesSpec::new(y)
        };
        let none = ColorBarSpec::default();
        assert_eq!(series_value(&series, project.tree(), &none), None);
        let chosen = ColorBarSpec {
            row_column: Some(x),
            ..ColorBarSpec::default()
        };
        // Column X holds 0, 1, 2: row 1 is 1.
        assert_eq!(series_value(&series, project.tree(), &chosen), Some(1.0));
        let beyond = SeriesSpec {
            row: Some(40),
            ..series
        };
        assert_eq!(series_value(&beyond, project.tree(), &chosen), None);
    }

    /// The value reaches `ResolvedSeries::value` only through a bar.
    #[test]
    fn the_resolved_series_carries_the_value_only_with_a_bar() {
        let (project, _, y) = headers();
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new(y));
        assert_eq!(resolve_panel(project.tree(), &panel).series[0].value, None);
        panel.color_bar = Some(ColorBarSpec::default());
        assert_eq!(
            resolve_panel(project.tree(), &panel).series[0].value,
            Some(57.0)
        );
    }

    /// F5 (#499): a number inserted in a legend text is shown as the grid
    /// shows it (6 significant digits), not at full precision. Witness: the
    /// exact formatter gives `0.19633687222225316`.
    #[test]
    fn numbers_in_a_legend_text_read_like_the_grid() {
        let f = Fixture::new();
        let mut project = f.project;
        project
            .set_column_meta(
                f.y,
                ColumnMeta {
                    x_prime: Some(0.19633687222225316),
                    ..ColumnMeta::default()
                },
            )
            .expect("meta");
        let shown = SeriesLabel::Text("0.196337".to_string());
        assert_eq!(
            label_of(
                &project,
                &SeriesSpec::new(f.y),
                &from(LegendTextFrom::XPrime)
            ),
            shown
        );
        // The cell of a chosen column on a row series.
        let sheet = project.tree().parent(f.y).expect("parent").expect("sheet");
        let values = project
            .add_column(
                sheet,
                None,
                Some("V"),
                numeric_column(&[0.19633687222225316]),
            )
            .expect("column V");
        let series = SeriesSpec {
            row: Some(0),
            ..SeriesSpec::new(f.y)
        };
        let chosen = LegendText {
            row_column: Some(values),
            ..LegendText::default()
        };
        assert_eq!(label_of(&project, &series, &chosen), shown);
    }

    /// Witness: core keeps the template as typed and the column text raw:
    /// the renderer, not core, quotes it.
    #[test]
    fn a_custom_template_reads_the_column_text_through_variables() {
        let (project, _, y) = headers();
        let series = SeriesSpec::new(y);
        let custom = LegendText {
            from: LegendTextFrom::Custom,
            template: "*#ln* #if u != \"\" [(#u)]".to_string(),
            row_column: None,
        };
        let SeriesLabel::Template { template, fields } = label_of(&project, &series, &custom)
        else {
            panic!("a template label");
        };
        // Core hands over the template as typed and the raw column fields: the
        // renderer binds them (the one binder of #501), no preamble here.
        assert_eq!(template, "*#ln* #if u != \"\" [(#u)]");
        assert_eq!(fields.long_name, "Abs *max* #1");
        assert_eq!(fields.units, "u.a.");
        assert_eq!(fields.short_name, "Y");
        assert_eq!(fields.x_prime, "57");
    }

    #[test]
    fn the_legend_text_follows_the_panel_in_a_resolved_plot() {
        let (project, x, y) = headers();
        let mut panel = PanelSpec::default();
        panel.legend.text = from(LegendTextFrom::Comments);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let spec = PlotSpec {
            panels: vec![panel].into(),
            ..PlotSpec::default()
        };
        let resolved = resolve_spec(project.tree(), &spec);
        assert_eq!(
            resolved.panels[0].series[0].label,
            SeriesLabel::Text("scan 3".to_string())
        );
    }

    #[test]
    fn resolve_spec_walks_every_panel_and_series() {
        let f = Fixture::new();
        let mut project = f.project;
        // A broken reference, for the second series: delete the column
        // it targeted rather than go through a text column, which now
        // always resolves (see `a_fully_textual_column_resolves_with_no_numeric_points`).
        project.remove(f.text).expect("deletion of the text column");
        let spec = PlotSpec {
            panels: vec![
                PanelSpec {
                    series: vec![SeriesSpec::new_xy(f.x, f.y)],
                    ..PanelSpec::at(0, 0)
                },
                PanelSpec {
                    series: vec![SeriesSpec::new(f.text)],
                    ..PanelSpec::at(1, 0)
                },
            ]
            .into(),
            ..PlotSpec::empty("Two panels")
        };

        let resolved = resolve_spec(project.tree(), &spec);

        assert_eq!(resolved.panels.len(), 2);
        assert_eq!(resolved.point_count(), 3);
        assert_eq!(resolved.broken_series().count(), 1);
    }

    #[test]
    fn bar_width_prefers_the_requested_value() {
        assert_eq!(bar_width(Some(&[0.0, 1.0, 2.0]), Some(0.3)), 0.3);
    }

    #[test]
    fn bar_width_without_x_or_a_single_point_defaults_to_one() {
        assert_eq!(bar_width(None, None), 1.0);
        assert_eq!(bar_width(Some(&[1.0]), None), 1.0);
    }

    #[test]
    fn bar_width_deduces_eighty_percent_of_the_median_step() {
        // Constant step of 2 → deduced width 1.6.
        assert_eq!(bar_width(Some(&[0.0, 2.0, 4.0, 6.0]), None), 1.6);
    }

    #[test]
    fn bar_width_ignores_non_finite_and_non_positive_steps() {
        // A duplicate produces a zero step, excluded; NaN too.
        assert_eq!(bar_width(Some(&[0.0, 0.0, 1.0, f64::NAN]), None), 0.8);
    }

    #[test]
    fn histogram_of_an_all_nan_slice_is_the_empty_case() {
        let (edges, counts) = histogram(&[f64::NAN, f64::NAN], NonZeroU32::new(10).unwrap());
        assert_eq!(edges, vec![0.0]);
        assert!(counts.is_empty());
    }

    #[test]
    fn histogram_excludes_non_finite_values() {
        let values = [0.0, 1.0, 2.0, 3.0, f64::NAN, f64::INFINITY];
        let (edges, counts) = histogram(&values, NonZeroU32::new(4).unwrap());
        assert_eq!(edges.len(), 5);
        assert_eq!(edges.first().copied(), Some(0.0));
        assert_eq!(edges.last().copied(), Some(3.0));
        let total: f64 = counts.iter().sum();
        assert_eq!(total, 4.0, "the two non-finite values are excluded");
    }

    #[test]
    fn histogram_of_a_single_repeated_value_widens_the_degenerate_range() {
        let (edges, counts) = histogram(&[5.0, 5.0, 5.0], NonZeroU32::new(2).unwrap());
        assert_eq!(edges, vec![4.5, 5.0, 5.5]);
        // All the values fall into the right bin with this
        // implementation (inclusive right edge): the total count is
        // preserved, which is the property that matters.
        let total: f64 = counts.iter().sum();
        assert_eq!(total, 3.0);
    }

    #[test]
    fn window_meta_default_is_used_for_fixture_windows() {
        // Sanity check of the fixture itself: the graph exists and its window
        // is the default.
        let f = Fixture::new();
        let node = f.project.tree().get(f.graph).expect("graph present");
        assert!(matches!(
            node.kind(),
            crate::node::NodeKind::Graph { meta, .. } if *meta == WindowMeta::default()
        ));
    }

    /// #775: every line reads « Text from » of the legend that shows it, an
    /// axis layer's curve that of its plot, every plot's that of the figure's
    /// legend. A typed name stays. Witness: `resolve_spec` reading each
    /// panel's own setting.
    #[test]
    fn every_line_reads_the_text_setting_of_its_legend() {
        use stokesforge_plot::{LegendTextFrom, OverlaySpec, PanelSpec, Panels, PlotSpec};
        let mut project = Project::new("Legend").expect("project");
        let root = project.root();
        let book = project.add_workbook(root, Some("B")).expect("book");
        let sheet = project.tree().children(book).expect("sheet")[0];
        let y = project
            .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0]))
            .expect("column");
        let curve = || SeriesSpec::new(y);
        let mut base = PanelSpec::at(0, 0);
        base.series = vec![curve()];
        base.legend.text.from = LegendTextFrom::Custom;
        base.legend.text.template = "base".into();
        let mut axis = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        axis.series = vec![curve(), curve()];
        axis.series[1].name = "typed".into();
        axis.legend.text.from = LegendTextFrom::Custom;
        axis.legend.text.template = "axis".into();
        let mut other = PanelSpec::at(0, 1);
        other.series = vec![curve()];
        let mut spec = PlotSpec::empty("T").with_panels(Panels::new(vec![base, axis, other]));
        let texts = |spec: &PlotSpec| -> Vec<String> {
            resolve_spec(project.tree(), spec)
                .panels
                .iter()
                .flat_map(|panel| &panel.series)
                .map(|series| match &series.label {
                    SeriesLabel::Template { template, .. } => template.clone(),
                    SeriesLabel::Typed { name, .. } => name.clone(),
                    SeriesLabel::Text(text) => text.clone(),
                    _ => String::new(),
                })
                .collect()
        };
        assert_eq!(texts(&spec), ["base", "base", "typed", "Y"]);
        spec.set_legend_whole_figure(0, true);
        assert_eq!(texts(&spec), ["base", "base", "typed", "base"]);
    }
}
