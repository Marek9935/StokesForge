//! Composition of a graph from the columns of a workbook (#257): the
//! rules that read the [`Tree`] and build [`SeriesSpec`]s or read a
//! [`PlotSpec`], with no interface and no sentence.
//!
//! They used to live in `stokesforge-app/src/state.rs`, where `pyst` and the CLI
//! could not see them and redid part of them by hand (the palette, the
//! search for the abscissa). They are here so that **the interface, `pyst` and
//! the analyses apply the same rule**:
//!
//! - **pairing**, OriginLab style: each Y column is paired with the
//!   nearest X column to its **left** in the sheet (role
//!   [`ColumnRole::X`]), including unselected X columns; a Yn
//!   (Y2, Y3, Y4) follows the same rule with the Xn columns ([`x_for`],
//!   [`series_from_columns`]). With no X to the left, the abscissa stays implicit
//!   (row number);
//! - **error pairing** (#360): the first column of role
//!   [`ColumnRole::YError`] (resp. [`ColumnRole::XError`]) to the **right** of
//!   a Y column (Y2–Y4 too), before the next ordinate column (any of Y, Y2,
//!   Y3, Y4), fills `y_error` (`x_error`), selected or not ([`errors_for`]);
//! - **palette**: the color of a series is that of its rank
//!   ([`SeriesSpec::from_palette`]), never written by hand;
//! - **layers**: the ordinary layer that an overlay layer covers
//!   ([`overlay_base`]) and the Xn/Yn role layer of a base layer
//!   ([`role_layer_of`]);
//! - **reading the spec**: [`current_plot_spec`], [`panel_plot_type`],
//!   [`spec_has_x`].
//!
//! This module mutates nothing: it builds values that the caller sends through
//! an undoable command (invariant 1). It produces no text:
//! the interface passes the translated name of the "row" series as a parameter
//! ([`row_series`]).

use std::collections::BTreeMap;

use stokesforge_id::NodeId;
use stokesforge_plot::{
    AxisSide, AxisSpec, FreeFrame, LayerPlacement, OverlaySpec, PanelSpec, PlotSpec, PlotType,
    SeriesAxis, SeriesSpec,
};

use crate::column::ColumnRole;
use crate::formula::Formula;
use crate::node::{Node, NodeKind};
use crate::tree::Tree;

/// The series to plot for a selection of columns, split by layer
/// (#167, #168): the main layer and the overlay layers of the roles
/// X2/Y2, X3/Y3 and X4/Y4.
#[derive(Debug, Default)]
pub struct PlannedSeries {
    /// Y-role series, on the main axes.
    pub primary: Vec<SeriesSpec>,
    /// Y2, Y3 and Y4 role series (in that order): each on the overlay
    /// layer of its number (X axis on top, Y axis on the right).
    pub overlays: [Vec<SeriesSpec>; OVERLAY_ROLES],
}

/// Number of overlay layers fed by the Xn/Yn roles (X2…X4).
pub const OVERLAY_ROLES: usize =
    (OverlaySpec::LAST_ROLE_LAYER - OverlaySpec::FIRST_ROLE_LAYER + 1) as usize;

impl PlannedSeries {
    /// No series, neither main nor overlay.
    pub fn is_empty(&self) -> bool {
        self.primary.is_empty() && self.overlays.iter().all(Vec::is_empty)
    }

    /// The series of all overlay layers, from layer 2 to layer 4.
    pub fn overlay_series(&self) -> impl Iterator<Item = &SeriesSpec> {
        self.overlays.iter().flatten()
    }
}

/// The columns of `sheet`, in sheet order (empty if `sheet` is
/// not a node of the tree).
fn sheet_columns(tree: &Tree, sheet: NodeId) -> Vec<NodeId> {
    tree.node(sheet)
        .map(Node::children)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|id| {
            tree.node(*id)
                .is_some_and(|node| node.as_column().is_some())
        })
        .collect()
}

fn role_of(tree: &Tree, id: NodeId) -> Option<ColumnRole> {
    tree.node(id)
        .and_then(Node::as_column)
        .map(|column| column.meta().role)
}

/// The column of role `x_role` nearest **to the left** of the column at
/// rank `position` in `columns`.
fn nearest_left(
    tree: &Tree,
    columns: &[NodeId],
    position: usize,
    x_role: ColumnRole,
) -> Option<NodeId> {
    columns[..position]
        .iter()
        .rev()
        .copied()
        .find(|id| role_of(tree, *id) == Some(x_role))
}

/// The X column paired with column `y`: the X (Xn if `y` has role Yn) nearest
/// to its left in its sheet, `None` with no X to the left or if `y`
/// is not a column of a sheet. It is the rule of
/// [`series_from_columns`], for whoever wants only the abscissa (attachment of an
/// analysis, `pyst.plot(y)` without `x=`).
pub fn x_for(tree: &Tree, y: NodeId) -> Option<NodeId> {
    let sheet = tree.node(y).and_then(Node::parent)?;
    let columns = sheet_columns(tree, sheet);
    let position = columns.iter().position(|id| *id == y)?;
    let x_role = role_of(tree, y)?.paired_x().unwrap_or(ColumnRole::X);
    nearest_left(tree, &columns, position, x_role)
}

/// The X column of each column a formula reads the X of
/// ([`Formula::columns_needing_x`]), by the rule of [`x_for`] (#402). A column
/// with no X to its left is left out of the map: the formula computes as
/// [`crate::formula::FormulaError::NoPairedX`].
///
/// One function for the recalculation (fingerprint, dependency order) and for
/// the message of the formula cell: they cannot disagree on the X.
pub fn paired_x_columns(tree: &Tree, formula: &Formula) -> BTreeMap<NodeId, NodeId> {
    formula
        .columns_needing_x()
        .into_iter()
        .filter_map(|y| x_for(tree, y).map(|x| (y, x)))
        .collect()
}

/// The first column of role `error_role` to the **right** of the column at
/// rank `position` in `columns`, before the next ordinate column (Y, Y2, Y3
/// or Y4).
fn first_error_right(
    tree: &Tree,
    columns: &[NodeId],
    position: usize,
    error_role: ColumnRole,
) -> Option<NodeId> {
    for id in &columns[position + 1..] {
        match role_of(tree, *id) {
            Some(role) if role == error_role => return Some(*id),
            Some(ColumnRole::Y | ColumnRole::Y2 | ColumnRole::Y3 | ColumnRole::Y4) => return None,
            _ => {}
        }
    }
    None
}

/// The error columns paired with column `y`, as `(x_error, y_error)`: the first
/// X Error (resp. Y Error) column to its right in its sheet, before the next
/// ordinate column (#360). `(None, None)` if `y` is not a column of a sheet
/// or is not an ordinate. It is the rule of [`series_from_columns`], for
/// whoever wants only the error columns (`pyst.plot(y)`).
pub fn errors_for(tree: &Tree, y: NodeId) -> (Option<NodeId>, Option<NodeId>) {
    let Some(sheet) = tree.node(y).and_then(Node::parent) else {
        return (None, None);
    };
    let columns = sheet_columns(tree, sheet);
    let Some(position) = columns.iter().position(|id| *id == y) else {
        return (None, None);
    };
    if role_of(tree, y).and_then(ColumnRole::paired_x).is_none() {
        return (None, None);
    }
    (
        first_error_right(tree, &columns, position, ColumnRole::XError),
        first_error_right(tree, &columns, position, ColumnRole::YError),
    )
}

/// Builds the series of the selection `columns` of `sheet`: the columns of
/// role Y (or Y2, Y3, Y4) present in `columns`, in the order they appear
/// in the sheet, each paired with its X ([`x_for`]) — including an unselected
/// X. The Yn go into [`PlannedSeries::overlays`].
///
/// Each series takes the palette color of its rank, `start_index` included
/// (`overlay_starts` for the overlay layers): an offset useful when adding
/// series to a graph, which continues the palette after the series already
/// present instead of restarting from zero. Returns empty lists if
/// `columns` holds no Y or Y2 — this is what callers read
/// to refuse an empty graph or an empty addition.
pub fn series_from_columns(
    tree: &Tree,
    sheet: NodeId,
    columns: &[NodeId],
    plot_type: &PlotType,
    start_index: usize,
    overlay_starts: [usize; OVERLAY_ROLES],
) -> PlannedSeries {
    let ordered = sheet_columns(tree, sheet);
    let mut planned = PlannedSeries::default();
    for (position, column) in ordered.iter().enumerate() {
        if !columns.contains(column) {
            continue;
        }
        let Some(role) = role_of(tree, *column) else {
            continue;
        };
        let (list, start) = match role {
            ColumnRole::Y => (&mut planned.primary, start_index),
            ColumnRole::Y2 | ColumnRole::Y3 | ColumnRole::Y4 => {
                let slot = role.layer().map_or(0, |layer| {
                    usize::from(layer - OverlaySpec::FIRST_ROLE_LAYER)
                });
                (&mut planned.overlays[slot], overlay_starts[slot])
            }
            _ => continue,
        };
        let x_role = role.paired_x().unwrap_or(ColumnRole::X);
        let mut spec = SeriesSpec::from_palette(*column, start + list.len());
        spec.x = nearest_left(tree, &ordered, position, x_role);
        spec.x_error = first_error_right(tree, &ordered, position, ColumnRole::XError);
        spec.y_error = first_error_right(tree, &ordered, position, ColumnRole::YError);
        spec.plot_type = plot_type.clone();
        list.push(spec);
    }
    planned
}

/// The "row" series (#166) of `rows`, anchored on `anchor`, with the
/// palette colors from rank `start`. `name` gives the name of the
/// series of a row (0 = the first): an interface sentence, which this crate
/// cannot write.
pub fn row_series(
    anchor: NodeId,
    rows: &[usize],
    start: usize,
    plot_type: &PlotType,
    name: impl Fn(usize) -> String,
) -> Vec<SeriesSpec> {
    rows.iter()
        .enumerate()
        .map(|(offset, &row)| {
            let mut series = SeriesSpec::from_palette(anchor, start + offset);
            series.row = Some(row);
            series.name = name(row);
            series.plot_type = plot_type.clone();
            series
        })
        .collect()
}

/// The columns of `sheet` that carry a finite x' value, in sheet
/// order (#164, #166).
pub fn x_prime_columns(tree: &Tree, sheet: NodeId) -> Vec<NodeId> {
    sheet_columns(tree, sheet)
        .into_iter()
        .filter(|id| {
            tree.node(*id)
                .and_then(Node::as_column)
                .is_some_and(|column| column.meta().x_prime.is_some_and(f64::is_finite))
        })
        .collect()
}

/// Does the graph already have an X: a series whose abscissa comes from a column
/// of role X, or a "row" series (abscissa = x')? Decides whether dropping
/// rows raises the axis question (#166).
pub fn spec_has_x(spec: &PlotSpec) -> bool {
    spec.panels
        .iter()
        .flat_map(|panel| &panel.series)
        .any(|series| series.x.is_some() || series.row.is_some())
}

/// The ordinary layer that `panel` covers (itself if it is ordinary):
/// the last ordinary layer that precedes it in its cell.
pub fn overlay_base(spec: &PlotSpec, panel: usize) -> usize {
    let Some(target) = spec.panels.get(panel) else {
        return panel;
    };
    if target.overlay.is_none() {
        return panel;
    }
    (0..panel)
        .rev()
        .find(|index| {
            spec.panels.get(*index).is_some_and(|candidate| {
                candidate.overlay.is_none()
                    && (candidate.row, candidate.column) == (target.row, target.column)
            })
        })
        .unwrap_or(panel)
}

/// The index of the role layer numbered `layer` (2 to 4: X axis on top, Y axis
/// on the right, [`OverlaySpec::role_layer`]) placed on the ordinary layer `base`,
/// if it exists.
pub fn role_layer_of(spec: &PlotSpec, base: usize, layer: u8) -> Option<usize> {
    let cell = spec
        .panels
        .get(base)
        .map(|panel| (panel.row, panel.column))?;
    (base + 1..spec.panels.len()).find(|index| {
        spec.panels.get(*index).is_some_and(|panel| {
            panel.overlay == Some(OverlaySpec::role_layer(layer))
                && (panel.row, panel.column) == cell
        })
    })
}

/// Maximum number of overlay layers of a cell, whatever creates them ("New
/// Axis Layer", a move to the right), "row" layers included. Independent of
/// the three Xn/Yn roles ([`OVERLAY_ROLES`]): a two-axis layer with no free
/// role number keeps number 0.
pub const MAX_OVERLAYS: usize = 4;

/// The overlay layers of the cell of layer `panel`.
fn overlays_in_cell(spec: &PlotSpec, panel: usize) -> impl Iterator<Item = &PanelSpec> {
    let cell = spec
        .panels
        .get(panel)
        .map(|target| (target.row, target.column));
    spec.panels.iter().filter(move |candidate| {
        candidate.overlay.is_some() && Some((candidate.row, candidate.column)) == cell
    })
}

/// Does the cell of layer `panel` already hold [`MAX_OVERLAYS`] overlay
/// layers? Then "New Axis Layer" is greyed out.
pub fn overlays_full(spec: &PlotSpec, panel: usize) -> bool {
    overlays_in_cell(spec, panel).count() >= MAX_OVERLAYS
}

/// The smallest role layer number (2 to 4) that no layer of the cell
/// of layer `panel` holds: that of a new two-axis layer (#168).
/// `None` if all three are taken.
pub fn free_role_layer(spec: &PlotSpec, panel: usize) -> Option<u8> {
    (OverlaySpec::FIRST_ROLE_LAYER..=OverlaySpec::LAST_ROLE_LAYER).find(|layer| {
        !overlays_in_cell(spec, panel).any(|candidate| {
            candidate
                .overlay
                .is_some_and(|overlay| overlay.layer == *layer)
        })
    })
}

/// Is `panel` a right axis layer (#769): an overlay that draws only its own Y
/// axis, on the right, and follows the X of the layer it covers?
pub fn is_right_axis_layer(panel: &PanelSpec) -> bool {
    panel
        .overlay
        .is_some_and(|overlay| overlay.y_right && !overlay.x_top)
}

/// The right axis layers of the cell of layer `panel`, in declaration order.
pub fn right_axis_layers(spec: &PlotSpec, panel: usize) -> Vec<usize> {
    let Some(cell) = spec.panels.get(panel).map(|p| (p.row, p.column)) else {
        return Vec::new();
    };
    spec.panels
        .iter()
        .enumerate()
        .filter(|(_, p)| is_right_axis_layer(p) && (p.row, p.column) == cell)
        .map(|(index, _)| index)
        .collect()
}

/// Can the curves of layer `panel` change Y side? Only those of an ordinary
/// layer or of a right axis layer: any other layer has its own X axis, and a
/// move would change the abscissa too.
pub fn can_change_y_side(spec: &PlotSpec, panel: usize) -> bool {
    spec.panels
        .get(panel)
        .is_some_and(|p| p.overlay.is_none() || is_right_axis_layer(p))
}

/// Is the right side of the cell of layer `panel` taken by a real axis: a
/// right axis layer, or (older graphs) a curve on the right scale of the layer
/// itself?
fn right_side_taken(spec: &PlotSpec, panel: usize) -> bool {
    spec.panels
        .get(panel)
        .is_some_and(PanelSpec::uses_right_axis)
        || !right_axis_layers(spec, panel).is_empty()
}

/// [`PanelSpec::frame_closed`] with the right axis layers of the cell taken
/// into account (#769): their axis closes the right side.
pub fn frame_closed(spec: &PlotSpec, panel: usize) -> bool {
    spec.panels
        .get(panel)
        .is_some_and(|p| p.frame_closed_with(right_side_taken(spec, panel)))
}

/// [`PanelSpec::set_frame_closed`] with the right axis layers of the cell taken
/// into account (#769). `false` if `panel` does not exist.
pub fn set_frame_closed(spec: &mut PlotSpec, panel: usize, closed: bool) -> bool {
    let taken = right_side_taken(spec, panel);
    let Some(target) = spec.panels.get_mut(panel) else {
        return false;
    };
    target.set_frame_closed_with(closed, taken);
    true
}

/// Gives the Y axis of a new right axis layer the look of the left axis of the
/// layer it covers (fonts, colours, ticks). Never its title, range, scale or
/// reference lines: those belong to the data of that axis.
fn take_look(axis: &mut AxisSpec, base: &AxisSpec) {
    axis.title_color = base.title_color.clone();
    axis.title_font = base.title_font.clone();
    axis.tick_color = base.tick_color.clone();
    axis.tick_mark_color = base.tick_mark_color.clone();
    axis.tick_labels = base.tick_labels;
    axis.ticks = base.ticks;
    axis.tick_direction = base.tick_direction;
    axis.minor_ticks = base.minor_ticks;
    axis.minor_tick_count = base.minor_tick_count;
    axis.label_every = base.label_every;
    axis.tick_length = base.tick_length;
    axis.minor_tick_length = base.minor_tick_length;
    axis.tick_width = base.tick_width;
    axis.tick_label_size = base.tick_label_size;
}

/// Adds an overlay with `axes` on the ordinary layer `base` and returns its
/// index: the one creation of "New Axis Layer" and of a move to the right
/// (#769). The caller checks [`overlays_full`] and switches off the mirrors the
/// new axis replaces. `None` if `base` does not exist.
pub fn push_overlay(spec: &mut PlotSpec, base: usize, axes: OverlaySpec) -> Option<usize> {
    let base = spec.panels.get(base)?;
    let mut layer = PanelSpec::overlay_on(base, axes);
    if axes.y_right && !axes.x_top {
        take_look(&mut layer.left, &base.left);
    }
    spec.panels.push(layer);
    Some(spec.panels.len() - 1)
}

/// An overlay that draws its axis at the top or on the right takes the cell's
/// mirror there (#396): the mirror is switched off in the same spec, hence in
/// the same undoable command as the creation of the overlay. Applied to every
/// overlay of `spec`; a mirror that is not requested stays untouched.
pub fn switch_off_mirrors_under_overlays(spec: &mut PlotSpec) {
    let taken: Vec<((usize, usize), AxisSide)> = spec
        .panels
        .iter()
        .flat_map(|panel| {
            let overlay = panel.overlay?;
            Some([
                (overlay.x_top && panel.bottom.visible)
                    .then_some(((panel.row, panel.column), AxisSide::Top)),
                (overlay.y_right && panel.left.visible)
                    .then_some(((panel.row, panel.column), AxisSide::Right)),
            ])
        })
        .flatten()
        .flatten()
        .collect();
    for (cell, place) in taken {
        for panel in spec.panels.iter_mut() {
            if (panel.row, panel.column) != cell || panel.overlay.is_some() {
                continue;
            }
            if place == AxisSide::Top && panel.top.mirror {
                panel.top.mirror = false;
                // The unit derived from the bottom axis (#657) goes with its
                // mirror; Undo gives both back.
                panel.top.derived = None;
            } else if place == AxisSide::Right && panel.mirrors_right() {
                panel.right.mirror = false;
            }
        }
    }
}

/// Where a curve or a group is moved (#769).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisTarget {
    /// The ordinary layer of the cell.
    Left,
    /// This right axis layer of the cell.
    Right(usize),
    /// A right axis layer created for it.
    NewRight,
}

/// The index of the layer `target` designates for the curves of layer `panel`,
/// creating it if asked. `None` if the move is impossible.
fn destination(spec: &mut PlotSpec, panel: usize, target: AxisTarget) -> Option<usize> {
    if !can_change_y_side(spec, panel) {
        return None;
    }
    match target {
        AxisTarget::Left => Some(overlay_base(spec, panel)),
        AxisTarget::Right(layer) => right_axis_layers(spec, panel)
            .contains(&layer)
            .then_some(layer),
        AxisTarget::NewRight => {
            if overlays_full(spec, panel) {
                return None;
            }
            push_overlay(
                spec,
                overlay_base(spec, panel),
                OverlaySpec::new(false, true),
            )
        }
    }
}

/// Moves the curve `index` of layer `panel` to the Y side `target` asks for,
/// at the end of the target layer, keeping its colour, style, name and
/// visibility. A grouped curve leaves its group, whose other curves stay
/// together. Returns its new `(layer, rank)`; `None`, with `spec` unchanged, if
/// it is already there or cannot move.
pub fn move_series_to_side(
    spec: &mut PlotSpec,
    panel: usize,
    index: usize,
    target: AxisTarget,
) -> Option<(usize, usize)> {
    let series = spec.panels.get(panel)?.series.get(index)?;
    let legacy_right = series.axis == SeriesAxis::Right;
    let to = destination(spec, panel, target)?;
    if to == panel {
        // An older graph may still hold a curve on the right scale of the
        // layer: going Left is the only thing left to do with it.
        if !legacy_right || target != AxisTarget::Left {
            return None;
        }
        spec.panels.get_mut(panel)?.series.get_mut(index)?.axis = SeriesAxis::Left;
        return Some((panel, index));
    }
    let source = spec.panels.get_mut(panel)?;
    let index = source.leave_group(index).unwrap_or(index);
    let mut series = source.series.get(index)?.clone();
    source.remove_series(index);
    series.axis = SeriesAxis::Left;
    let dest = spec.panels.get_mut(to)?;
    dest.series.push(series);
    Some((to, dest.series.len() - 1))
}

/// [`move_series_to_side`] for a whole group, which keeps its name, gradient and
/// segment of the colour bar under a free group number of the target layer. A
/// bar copied while the source keeps one loses its dragged place, so that the
/// two are not drawn one on the other.
/// Returns the new `(layer, group)`.
pub fn move_group_to_side(
    spec: &mut PlotSpec,
    panel: usize,
    group: u32,
    target: AxisTarget,
) -> Option<(usize, u32)> {
    let source = spec.panels.get(panel)?;
    let members = source.group_members(group);
    let first = *members.first()?;
    let legacy_right = source.series.get(first)?.axis == SeriesAxis::Right;
    let to = destination(spec, panel, target)?;
    if to == panel {
        if !legacy_right || target != AxisTarget::Left {
            return None;
        }
        for member in members {
            spec.panels.get_mut(panel)?.series.get_mut(member)?.axis = SeriesAxis::Left;
        }
        return Some((panel, group));
    }
    let id = spec.panels.get(to)?.next_group_id();
    let source = spec.panels.get_mut(panel)?;
    let moved: Vec<SeriesSpec> = members
        .iter()
        .filter_map(|member| source.series.get(*member))
        .map(|series| {
            let mut series = series.clone();
            series.group = Some(id);
            series.axis = SeriesAxis::Left;
            series
        })
        .collect();
    let name = source.group_names.get(&group).cloned();
    let gradient = source.group_gradients.get(&group).cloned();
    let bar = source.color_bar.clone();
    let segment = bar.as_ref().and_then(|bar| bar.segment_of(group).cloned());
    source.remove_group(group);
    // A bar the move empties goes with its group: the target gets its settings.
    if segment.is_some()
        && source
            .color_bar
            .as_ref()
            .is_some_and(|bar| bar.segments.is_empty())
    {
        source.color_bar = None;
    }
    let source_keeps_bar = source.color_bar.is_some();
    let dest = spec.panels.get_mut(to)?;
    dest.series.extend(moved);
    if let Some(name) = name {
        dest.group_names.insert(id, name);
    }
    if let Some(gradient) = gradient {
        dest.group_gradients.insert(id, gradient);
    }
    if let (Some(mut segment), Some(bar)) = (segment, bar) {
        segment.group = id;
        match &mut dest.color_bar {
            Some(existing) => existing.segments.push(segment),
            None => {
                let mut copy = bar;
                copy.segments = vec![segment];
                if source_keeps_bar {
                    copy.anchor = None;
                }
                dest.color_bar = Some(copy);
            }
        }
    }
    Some((to, id))
}

/// Largest grid (rows x columns) of cells: the one the renderer lays out
/// as declared (`stokesforge_render::pipeline::MAX_CELLS`; core cannot depend
/// on the renderer). Beyond it the renderer falls back to declaration
/// order, so adding a cell past it is refused.
pub const MAX_GRID_CELLS: usize = 256;

/// Where a new cell goes relative to a reference cell (#357).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSide {
    /// In the same row, one column to the right.
    Right,
    /// In the same column, one row below.
    Below,
    /// In the same row, in the reference's column; the reference shifts right.
    Left,
    /// In the same column, in the reference's row; the reference shifts down.
    Above,
}

/// Adds an empty cell beside the cell of layer `panel` (#357) and returns the
/// index of its layer (always the last one: existing indices do not move).
///
/// A **whole grid column** (Right) or **row** (Below) is inserted (#394): every
/// layer on the far side of the reference shifts one column (row) further,
/// whatever its row (column), with its overlay layers; the other rows (columns)
/// get a hole where the new cell is. The new column (row) takes the frame width
/// (height) of the reference cell, so the new plot area is exactly the
/// reference's and the figure grows by the new cell's bands and frame. A graph
/// without stored frames (legacy, empty vectors) stays so: core does not
/// measure, the application materializes the frames before editing.
/// `None`, with the spec unchanged, if `panel` does not exist, if a position
/// would overflow (rows and columns are free `usize`s once read from a file)
/// or if the grid would exceed [`MAX_GRID_CELLS`].
pub fn insert_cell(spec: &mut PlotSpec, panel: usize, side: CellSide) -> Option<usize> {
    insert_cell_with(spec, panel, side, &Gutters::default())
}

/// The measured space around each grid column and row outside its frame (the
/// axis bands and margins, in points): what a new line costs beside its frame.
/// Core does not measure; the application hands it over so a new line can be
/// paid for from the empty space of the grid ([`eat_slack`]). Missing entries
/// read 0.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gutters {
    /// Per column: the space left and right of its frame.
    pub columns: Vec<f64>,
    /// Per row: the space above and below its frame.
    pub rows: Vec<f64>,
}

/// [`insert_cell`] with the measured `gutters` of the grid (#505, F1).
pub fn insert_cell_with(
    spec: &mut PlotSpec,
    panel: usize,
    side: CellSide,
    gutters: &Gutters,
) -> Option<usize> {
    if spec.layer_placement == LayerPlacement::Free {
        return insert_free_cell(spec, panel, side);
    }
    let base = spec.panels.get(overlay_base(spec, panel))?;
    let position = (base.row, base.column);
    insert_cell_at_with(spec, position, side, gutters)
}

/// [`insert_cell`] by **grid position** (#503): the new column (row) opens
/// beside the grid position `(row, column)` whether a graph sits there or it is
/// a hole, and the new cell takes its place in it. The one code path of
/// [`insert_cell`] (which resolves its layer to a position) and of the drop
/// zones, which are positions of the grid, not layers. `None`, with the spec
/// unchanged, on free placement (no grid), a position outside the grid, or the
/// refusals of [`insert_cell`].
pub fn insert_cell_at(
    spec: &mut PlotSpec,
    position: (usize, usize),
    side: CellSide,
) -> Option<usize> {
    insert_cell_at_with(spec, position, side, &Gutters::default())
}

/// [`insert_cell_at`] with the measured `gutters` of the grid (#505, F1).
pub fn insert_cell_at_with(
    spec: &mut PlotSpec,
    (row, column): (usize, usize),
    side: CellSide,
    gutters: &Gutters,
) -> Option<usize> {
    if spec.layer_placement == LayerPlacement::Free
        || row >= spec.rows()
        || column >= spec.columns()
    {
        return None;
    }
    // The sizes, read before the positions move.
    let mut widths = spec.sanitized_frame_widths();
    let mut heights = spec.sanitized_frame_heights();
    let (new_row, new_column) = open_line(
        spec,
        (row, column),
        (row, column),
        side,
        &mut widths,
        &mut heights,
        gutters,
    )?;
    if let Some(widths) = widths {
        spec.frame_widths = widths;
    }
    if let Some(heights) = heights {
        spec.frame_heights = heights;
    }
    spec.panels.push(PanelSpec::at(new_row, new_column));
    Some(spec.panels.len() - 1)
}

/// Opens an empty grid column (Right) or row (Below) beside the cell `(row,
/// column)` and returns the position of the new cell in it (#394, #491): every
/// layer on the far side of the reference shifts one column (row) further, the
/// size of the column (row) of `sized_like` (the reference for an insert, the
/// moved graph's own cell for a move) is inserted in `widths` (`heights`) at
/// the new place, and the empty space of the grid on that axis pays for it first
/// ([`eat_slack`]). Shared by [`insert_cell`] and [`move_cell`]. `None`, with the
/// spec and the sizes unchanged, if a position would overflow or the grid would
/// exceed [`MAX_GRID_CELLS`].
fn open_line(
    spec: &mut PlotSpec,
    (row, column): (usize, usize),
    sized_like: (usize, usize),
    side: CellSide,
    widths: &mut Option<Vec<f64>>,
    heights: &mut Option<Vec<f64>>,
    gutters: &Gutters,
) -> Option<(usize, usize)> {
    let (new_row, new_column) = match side {
        CellSide::Right => (row, column.checked_add(1)?),
        CellSide::Below => (row.checked_add(1)?, column),
        CellSide::Left | CellSide::Above => (row, column),
    };
    let shifts = |candidate: &PanelSpec| match side {
        CellSide::Right => candidate.column > column,
        CellSide::Below => candidate.row > row,
        CellSide::Left => candidate.column >= column,
        CellSide::Above => candidate.row >= row,
    };
    let shifted = |candidate: &PanelSpec| -> Option<(usize, usize)> {
        Some(match side {
            CellSide::Right | CellSide::Left => (candidate.row, candidate.column.checked_add(1)?),
            CellSide::Below | CellSide::Above => (candidate.row.checked_add(1)?, candidate.column),
        })
    };
    // Checks everything before touching the spec.
    let mut rows = new_row.checked_add(1)?;
    let mut columns = new_column.checked_add(1)?;
    for candidate in spec.panels.iter() {
        let (r, c) = if shifts(candidate) {
            shifted(candidate)?
        } else {
            (candidate.row, candidate.column)
        };
        rows = rows.max(r.checked_add(1)?);
        columns = columns.max(c.checked_add(1)?);
    }
    if rows.checked_mul(columns)? > MAX_GRID_CELLS {
        return None;
    }
    for candidate in spec.panels.iter_mut().filter(|candidate| shifts(candidate)) {
        match side {
            CellSide::Right | CellSide::Left => candidate.column += 1,
            CellSide::Below | CellSide::Above => candidate.row += 1,
        }
    }
    match side {
        CellSide::Right | CellSide::Left => {
            if let Some(widths) = widths {
                let size = widths[sized_like.1];
                widths.insert(new_column, size);
                eat_slack(
                    spec,
                    true,
                    size + gutters.columns.get(sized_like.1).copied().unwrap_or(0.0),
                );
            }
        }
        CellSide::Below | CellSide::Above => {
            if let Some(heights) = heights {
                let size = heights[sized_like.0];
                heights.insert(new_row, size);
                eat_slack(
                    spec,
                    false,
                    size + gutters.rows.get(sized_like.0).copied().unwrap_or(0.0),
                );
            }
        }
    }
    Some((new_row, new_column))
}

/// The new line first uses the empty space of the grid on its axis (#505, F1),
/// `size` being its frame and its measured gutters: a new column eats the right space then the left, a new row the bottom space
/// then the top, each down to 0, so the page grows only by what the space could
/// not cover. The one place where an opened line meets `grid_slack`; removing a
/// line leaves the space alone.
fn eat_slack(spec: &mut PlotSpec, column: bool, mut size: f64) {
    let Some(mut slack) = spec.sanitized_grid_slack() else {
        return;
    };
    let (first, second) = if column {
        (&mut slack.right, &mut slack.left)
    } else {
        (&mut slack.bottom, &mut slack.top)
    };
    for side in [first, second] {
        let taken = side.min(size);
        *side -= taken;
        size -= taken;
    }
    spec.grid_slack = Some(slack).filter(|slack| !slack.is_zero());
}

/// [`insert_cell`] in free placement (#398): nothing shifts and no frame size
/// is stored per column, the new cell only needs an identity no other cell
/// has: past the last column of the reference row (Right) or the last row of
/// the reference column (Below). The caller gives it its frame
/// ([`set_free_frame`]).
fn insert_free_cell(spec: &mut PlotSpec, panel: usize, side: CellSide) -> Option<usize> {
    let base = spec.panels.get(spec.cell_bases().get(panel).copied()?)?;
    let (row, column) = (base.row, base.column);
    // Free placement shifts nothing: Left/Above only need an unused identity too.
    let (new_row, new_column) = match side {
        CellSide::Right | CellSide::Left => (
            row,
            spec.panels
                .iter()
                .filter(|p| p.row == row)
                .map(|p| p.column)
                .max()?
                .checked_add(1)?,
        ),
        CellSide::Below | CellSide::Above => (
            spec.panels
                .iter()
                .filter(|p| p.column == column)
                .map(|p| p.row)
                .max()?
                .checked_add(1)?,
            column,
        ),
    };
    let rows = spec.rows().max(new_row.checked_add(1)?);
    let columns = spec.columns().max(new_column.checked_add(1)?);
    if rows.checked_mul(columns)? > MAX_GRID_CELLS {
        return None;
    }
    // The new cell is in front of every other one (#398).
    let front = spec
        .panels
        .iter()
        .filter_map(|p| p.free_frame)
        .map(|frame| frame.stack)
        .max()
        .map_or(0, |top| top.saturating_add(1));
    spec.panels.push(PanelSpec {
        free_frame: Some(FreeFrame {
            stack: front,
            ..FreeFrame::FALLBACK
        }),
        ..PanelSpec::at(new_row, new_column)
    });
    Some(spec.panels.len() - 1)
}

/// Which dimension of the grid a frame size belongs to (#394).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAxis {
    /// The width of the frame of a grid column.
    Column,
    /// The height of the frame of a grid row.
    Row,
}

/// Sets the frame width of grid column `index` or the frame height of grid row
/// `index` to `size` points, brought into `[MIN_FRAME_SIZE, MAX_FRAME_SIZE]`
/// (#394). The other columns and rows keep their frame, so the figure grows or
/// shrinks by the difference. `false`, with the spec unchanged, if the size is
/// not finite, the index is outside the grid or the graph is legacy (no stored
/// frames: the application materializes them first, core does not measure).
pub fn set_frame_size(spec: &mut PlotSpec, axis: FrameAxis, index: usize, size: f64) -> bool {
    if !size.is_finite() {
        return false;
    }
    let sizes = match axis {
        FrameAxis::Column => spec.sanitized_frame_widths(),
        FrameAxis::Row => spec.sanitized_frame_heights(),
    };
    let Some(mut sizes) = sizes.filter(|sizes| index < sizes.len()) else {
        return false;
    };
    sizes[index] = size.clamp(
        stokesforge_plot::MIN_FRAME_SIZE,
        stokesforge_plot::MAX_FRAME_SIZE,
    );
    match axis {
        FrameAxis::Column => spec.frame_widths = sizes,
        FrameAxis::Row => spec.frame_heights = sizes,
    }
    true
}

/// Which offset of the first frame from the edge of the image (#405).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigureOffset {
    /// Left edge of the image to the frame of the first column.
    Left,
    /// Top edge of the image (graph title included) to the frame of the first
    /// row.
    Top,
}

/// Sets Left or Top of the figure to `value` points (`None`: Auto), brought
/// into `[0, MAX_FRAME_SIZE]` (#405). `false`, with the spec unchanged, if the
/// value is not finite or negative, or the graph is legacy (no stored frames:
/// the application materializes them first, core does not measure).
pub fn set_figure_offset(spec: &mut PlotSpec, which: FigureOffset, value: Option<f64>) -> bool {
    if spec.frame_widths.is_empty() && spec.frame_heights.is_empty() {
        return false;
    }
    let value = match value {
        Some(v) if !v.is_finite() || v < 0.0 => return false,
        Some(v) => Some(v.min(stokesforge_plot::MAX_FRAME_SIZE)),
        None => None,
    };
    match which {
        FigureOffset::Left => spec.figure_left = value,
        FigureOffset::Top => spec.figure_top = value,
    }
    true
}

/// Sets "Figure size = Fixed" (#405). `false`, with the spec unchanged, if the
/// graph is legacy (the application materializes the frames first).
pub fn set_fixed_figure(spec: &mut PlotSpec, fixed: bool) -> bool {
    if spec.frame_widths.is_empty() && spec.frame_heights.is_empty() {
        return false;
    }
    spec.fixed_figure = fixed;
    true
}

/// Puts the graph in free placement (#398) with `frames`, one entry per layer
/// in spec order: the frame of each ordinary layer, `None` for an overlaid one
/// (it uses its base's; a frame given to it is dropped). `false`, with the spec
/// unchanged, if `frames` does not have one entry per layer. The grid fields
/// ([`PlotSpec::frame_widths`], `figure_left`…) stay stored, ignored until the
/// graph goes back to the grid. Core does not measure: the frames of a graph
/// leaving the grid come from `stokesforge_render::pipeline::free_frames_from_grid`.
pub fn set_free_placement(spec: &mut PlotSpec, frames: &[Option<FreeFrame>]) -> bool {
    if frames.len() != spec.panels.len() {
        return false;
    }
    spec.layer_placement = LayerPlacement::Free;
    // #505: the empty space around the grid is the caller's page now (it sets
    // `free_page` before); the field belongs to the regular grid only.
    spec.grid_slack = None;
    for (panel, frame) in spec.panels.iter_mut().zip(frames) {
        panel.free_frame = if panel.overlay.is_some() {
            None
        } else {
            *frame
        };
    }
    true
}

/// Puts the graph back on the regular grid (#398, L7 then C4), from the
/// positions of the free frames alone (pure, no measurement):
///
/// - panels whose vertical extents overlap share a row, transitively (A over
///   B, B over C: one row even if A and C do not meet); extents that only touch
///   make two rows; rows run top to bottom;
/// - inside a row, panels take columns left to right;
/// - each column then takes its widest frame, each row its tallest (C4: no
///   frame shrinks).
///
/// Overlaid layers follow the new identity of their base; the free frames are
/// dropped. `false`, with the spec unchanged, if the graph is not free or the
/// grid would exceed [`MAX_GRID_CELLS`].
pub fn set_grid_placement(spec: &mut PlotSpec) -> bool {
    if spec.layer_placement != LayerPlacement::Free {
        return false;
    }
    let bases = spec.cell_bases();
    // One entry per cell: (old identity, frame, index of its base layer).
    let mut cells: Vec<((usize, usize), FreeFrame, usize)> = Vec::new();
    for (index, &base) in bases.iter().enumerate() {
        if base == index {
            let panel = &spec.panels[index];
            cells.push((
                (panel.row, panel.column),
                panel.sanitized_free_frame(),
                index,
            ));
        }
    }
    // L7: rows by transitive overlap of the vertical extents.
    cells.sort_by(|a, b| a.1.top.total_cmp(&b.1.top).then(a.2.cmp(&b.2)));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut reach = f64::NEG_INFINITY;
    for (at, (_, frame, _)) in cells.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if frame.top < reach => {
                row.push(at);
                reach = reach.max(frame.top + frame.height);
            }
            _ => {
                rows.push(vec![at]);
                reach = frame.top + frame.height;
            }
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| {
            cells[*a]
                .1
                .left
                .total_cmp(&cells[*b].1.left)
                .then(cells[*a].2.cmp(&cells[*b].2))
        });
    }
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
    if rows
        .len()
        .checked_mul(columns)
        .is_none_or(|n| n > MAX_GRID_CELLS)
    {
        return false;
    }
    // C4: the largest frame of each column and each row.
    let mut widths = vec![0.0_f64; columns];
    let mut heights = vec![0.0_f64; rows.len()];
    let mut identity: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    for (row, members) in rows.iter().enumerate() {
        for (column, &at) in members.iter().enumerate() {
            let (old, frame, _) = &cells[at];
            widths[column] = widths[column].max(frame.width);
            heights[row] = heights[row].max(frame.height);
            identity.insert(*old, (row, column));
        }
    }
    for panel in spec.panels.iter_mut() {
        if let Some(&(row, column)) = identity.get(&(panel.row, panel.column)) {
            panel.row = row;
            panel.column = column;
        }
        panel.free_frame = None;
    }
    spec.frame_widths = widths;
    spec.frame_heights = heights;
    spec.layer_placement = LayerPlacement::Grid;
    // #426: the page belongs to Free placement only.
    spec.free_page = None;
    spec.grid_slack = None;
    true
}

/// Which number of a free frame (#398).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeField {
    /// Left edge of the frame.
    Left,
    /// Top edge of the frame.
    Top,
    /// Width of the frame.
    Width,
    /// Height of the frame.
    Height,
}

/// Sets one number of the free frame of the cell of layer `panel` (#398; an
/// overlaid layer writes its base's), brought into bounds like
/// [`FreeFrame::sanitized`]. A cell with no frame yet starts from the fallback
/// frame. `false`, with the spec unchanged, in grid placement, for a missing
/// layer or a value that is not finite.
pub fn set_free_frame(spec: &mut PlotSpec, panel: usize, field: FreeField, value: f64) -> bool {
    if spec.layer_placement != LayerPlacement::Free || !value.is_finite() {
        return false;
    }
    let Some(&base) = spec.cell_bases().get(panel) else {
        return false;
    };
    let mut frame = spec.panels[base].sanitized_free_frame();
    match field {
        FreeField::Left => frame.left = value,
        FreeField::Top => frame.top = value,
        FreeField::Width => frame.width = value,
        FreeField::Height => frame.height = value,
    }
    if let Some(target) = spec.panels.get_mut(base) {
        target.free_frame = Some(frame.sanitized());
    }
    true
}

/// Which edge or center the layers of an Align line up on (#398, L4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignEdge {
    /// Bottom edges of the frames.
    Bottom,
    /// Top edges of the frames.
    Top,
    /// Vertical centers of the frames.
    VCenter,
    /// Left edges of the frames.
    Left,
    /// Right edges of the frames.
    Right,
    /// Horizontal centers of the frames.
    HCenter,
}

/// Which size of the reference the other layers take (#398, L4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    /// Width of the plot area.
    Width,
    /// Height of the plot area.
    Height,
}

/// The cells an arrange action (Align, Same Width…) acts on (#398, L5), as
/// base layer indices: `active` is the reference and comes first, then the
/// `extra` selected layers, an overlay standing for its base and a cell
/// counted once. With fewer than two distinct cells, every cell of the graph:
/// the active one first, then the others in creation order.
pub fn arrange_targets(spec: &PlotSpec, active: usize, extra: &[usize]) -> Vec<usize> {
    let bases = spec.cell_bases();
    let mut picked: Vec<usize> = Vec::new();
    for panel in std::iter::once(&active).chain(extra) {
        if let Some(&base) = bases.get(*panel) {
            if !picked.contains(&base) {
                picked.push(base);
            }
        }
    }
    if picked.len() >= 2 {
        return picked;
    }
    let mut all: Vec<usize> = bases
        .iter()
        .enumerate()
        .filter_map(|(index, &base)| (index == base).then_some(index))
        .collect();
    if let Some(&first) = picked.first() {
        all.retain(|&base| base != first);
        all.insert(0, first);
    }
    all
}

/// The base cells of `targets` with their frames, the reference first; `None`
/// in grid placement, for a missing layer or an empty list.
fn target_frames(spec: &PlotSpec, targets: &[usize]) -> Option<Vec<(usize, FreeFrame)>> {
    if spec.layer_placement != LayerPlacement::Free || targets.is_empty() {
        return None;
    }
    let bases = spec.cell_bases();
    let mut out: Vec<(usize, FreeFrame)> = Vec::with_capacity(targets.len());
    for panel in targets {
        let base = *bases.get(*panel)?;
        if !out.iter().any(|(b, _)| *b == base) {
            out.push((base, spec.panels[base].sanitized_free_frame()));
        }
    }
    Some(out)
}

/// Lines the plot areas of `targets` (base layers, the **first is the
/// reference** and does not move) up on one edge or center of the
/// reference's frame (#398, L4, L5). Frames, not outer rectangles, like the
/// magnets; sizes and stacking keys are kept. `false`, with the spec
/// unchanged, in grid placement or for a missing layer.
pub fn align_layers(spec: &mut PlotSpec, targets: &[usize], edge: AlignEdge) -> bool {
    let Some(frames) = target_frames(spec, targets) else {
        return false;
    };
    let reference = frames[0].1;
    for (base, mut frame) in frames.into_iter().skip(1) {
        match edge {
            AlignEdge::Bottom => frame.top = reference.top + reference.height - frame.height,
            AlignEdge::Top => frame.top = reference.top,
            AlignEdge::VCenter => {
                frame.top = reference.top + (reference.height - frame.height) / 2.0;
            }
            AlignEdge::Left => frame.left = reference.left,
            AlignEdge::Right => frame.left = reference.left + reference.width - frame.width,
            AlignEdge::HCenter => {
                frame.left = reference.left + (reference.width - frame.width) / 2.0;
            }
        }
        if let Some(panel) = spec.panels.get_mut(base) {
            panel.free_frame = Some(frame.sanitized());
        }
    }
    true
}

/// Gives the plot areas of `targets` (the first is the reference) the width
/// or the height of the reference's, their left and top kept (#398, L4, L5).
/// `false`, with the spec unchanged, in grid placement or for a missing layer.
pub fn match_layer_size(spec: &mut PlotSpec, targets: &[usize], dimension: Dimension) -> bool {
    let Some(frames) = target_frames(spec, targets) else {
        return false;
    };
    let reference = frames[0].1;
    for (base, mut frame) in frames.into_iter().skip(1) {
        match dimension {
            Dimension::Width => frame.width = reference.width,
            Dimension::Height => frame.height = reference.height,
        }
        if let Some(panel) = spec.panels.get_mut(base) {
            panel.free_frame = Some(frame.sanitized());
        }
    }
    true
}

/// Rewrites the stacking keys of the cells to `0..n` following `order` (base
/// layer indices, back to front), so no key ever overflows.
fn restack(spec: &mut PlotSpec, order: &[usize]) {
    for (rank, &base) in order.iter().enumerate() {
        let Some(panel) = spec.panels.get_mut(base) else {
            continue;
        };
        let mut frame = panel.sanitized_free_frame();
        frame.stack = i32::try_from(rank).unwrap_or(i32::MAX);
        panel.free_frame = Some(frame);
    }
}

/// Puts the cell of layer `panel` (an overlay acts on its base) in front of
/// all the others (#398). Layer numbers are kept; only the drawing order
/// changes. `false`, with the spec unchanged, in grid placement, for a
/// missing layer or when the cell is already in front.
pub fn bring_to_front(spec: &mut PlotSpec, panel: usize) -> bool {
    move_in_stack(spec, panel, true)
}

/// Puts the cell of layer `panel` behind all the others (#398); see
/// [`bring_to_front`].
pub fn send_to_back(spec: &mut PlotSpec, panel: usize) -> bool {
    move_in_stack(spec, panel, false)
}

fn move_in_stack(spec: &mut PlotSpec, panel: usize, front: bool) -> bool {
    if spec.layer_placement != LayerPlacement::Free {
        return false;
    }
    let Some(&base) = spec.cell_bases().get(panel) else {
        return false;
    };
    let mut order = spec.free_draw_order();
    let Some(at) = order.iter().position(|&b| b == base) else {
        return false;
    };
    if (front && at + 1 == order.len()) || (!front && at == 0) {
        return false;
    }
    order.remove(at);
    if front {
        order.push(base);
    } else {
        order.insert(0, base);
    }
    restack(spec, &order);
    true
}

/// True if the cell of layer `panel` is in front of every other cell (or
/// alone): there is nothing to bring forward (#398).
pub fn is_in_front(spec: &PlotSpec, panel: usize) -> bool {
    let Some(&base) = spec.cell_bases().get(panel) else {
        return true;
    };
    spec.free_draw_order().last() == Some(&base)
}

/// True if the cell of layer `panel` is behind every other cell (or alone).
pub fn is_at_back(spec: &PlotSpec, panel: usize) -> bool {
    let Some(&base) = spec.cell_bases().get(panel) else {
        return true;
    };
    spec.free_draw_order().first() == Some(&base)
}

/// Sets the background of the cell of layer `panel` (#398; an overlay writes
/// its base's): empty = Auto, else a color string. `false`, with the spec
/// unchanged, in grid placement or for a missing layer.
pub fn set_layer_background(spec: &mut PlotSpec, panel: usize, color: &str) -> bool {
    if spec.layer_placement != LayerPlacement::Free {
        return false;
    }
    let Some(&base) = spec.cell_bases().get(panel) else {
        return false;
    };
    if let Some(target) = spec.panels.get_mut(base) {
        target.layer_background = color.to_string();
    }
    true
}

/// The layers that deleting layer `panel` removes (#357): an overlay layer
/// alone; an ordinary layer (a cell) with all the overlay layers of its cell.
/// Empty if `panel` does not exist.
pub fn layers_removed_with(spec: &PlotSpec, panel: usize) -> Vec<usize> {
    let Some(target) = spec.panels.get(panel) else {
        return Vec::new();
    };
    if target.overlay.is_some() {
        return vec![panel];
    }
    let cell = (target.row, target.column);
    spec.panels
        .iter()
        .enumerate()
        .filter(|(index, candidate)| {
            *index == panel
                || (candidate.overlay.is_some() && (candidate.row, candidate.column) == cell)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Can layer `panel` be deleted (#357)? An overlay layer always; an ordinary
/// layer only if another cell remains (a graph keeps at least one).
pub fn can_remove_layer(spec: &PlotSpec, panel: usize) -> bool {
    match spec.panels.get(panel) {
        None => false,
        Some(target) if target.overlay.is_some() => true,
        Some(_) => spec.panels.iter().filter(|p| p.overlay.is_none()).count() >= 2,
    }
}

/// Deletes layer `panel` (#357, see [`layers_removed_with`]). A grid column
/// (row) left with no layer disappears with its width (height), so the layers
/// beyond it move back one column (row) and the figure shrinks by that size
/// (#394); a column (row) that still holds another cell stays, the deleted cell
/// leaving a hole. The graph title position is in the frame of the first layer,
/// so it is forgotten when that layer goes. `false`, with the spec unchanged, if
/// [`can_remove_layer`] says no.
pub fn remove_cell(spec: &mut PlotSpec, panel: usize) -> bool {
    if !can_remove_layer(spec, panel) {
        return false;
    }
    let removed = layers_removed_with(spec, panel);
    let Some(target) = spec.panels.get(panel) else {
        return false;
    };
    let is_cell = target.overlay.is_none();
    let (row, column) = (target.row, target.column);
    let widths = spec.sanitized_frame_widths();
    let heights = spec.sanitized_frame_heights();
    if !spec.panels.remove_indices(&removed) {
        return false;
    }
    if removed.contains(&0) {
        spec.title_anchor = None;
    }
    if is_cell {
        close_empty_lines(spec, (row, column), widths, heights);
    }
    true
}

/// Closes the grid column and the grid row of the cell `(row, column)` that no
/// layer occupies any more, with their width and height (#394, #491): the layers
/// beyond move back one column (row) and `widths` / `heights` (the sizes read
/// before the cell went) replace the stored ones. A column (row) that still
/// holds a layer stays. The one collapse of Delete Layer ([`remove_cell`]) and
/// of moving a graph ([`move_cell`]).
fn close_empty_lines(
    spec: &mut PlotSpec,
    (row, column): (usize, usize),
    widths: Option<Vec<f64>>,
    heights: Option<Vec<f64>>,
) {
    if !spec
        .panels
        .iter()
        .any(|candidate| candidate.column == column)
    {
        for candidate in spec.panels.iter_mut() {
            if candidate.column > column {
                candidate.column -= 1;
            }
        }
        if let Some(mut widths) = widths {
            if column < widths.len() {
                widths.remove(column);
            }
            spec.frame_widths = widths;
        }
    }
    if !spec.panels.iter().any(|candidate| candidate.row == row) {
        for candidate in spec.panels.iter_mut() {
            if candidate.row > row {
                candidate.row -= 1;
            }
        }
        if let Some(mut heights) = heights {
            if row < heights.len() {
                heights.remove(row);
            }
            spec.frame_heights = heights;
        }
    }
}

/// Where a graph goes when it is moved on a regular grid (#491).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTarget {
    /// The cell `(row, column)` of the grid as it is: a hole takes the graph, a
    /// graph there swaps places with it.
    Cell {
        /// Row of the target cell.
        row: usize,
        /// Column of the target cell.
        column: usize,
    },
    /// A new column (Left, Right) or row (Above, Below) opened beside the grid
    /// **position** `(row, column)`, which may be a hole or the graph's own cell
    /// (#503): the graph takes its place in the new line, at `row` for a new
    /// column and at `column` for a new row. What a drop zone designates.
    NewLine {
        /// Row of the reference position.
        row: usize,
        /// Column of the reference position.
        column: usize,
        /// Which side of it the new line opens.
        side: CellSide,
    },
    /// [`MoveTarget::NewLine`] at the position of the cell of layer `panel`.
    Beside {
        /// A layer of the reference cell.
        panel: usize,
        /// Which side of it.
        side: CellSide,
    },
}

/// Moves the graph of layer `panel` (with the overlay layers of its cell) on the
/// regular grid (#491): to a cell (swap if occupied, hole accepted) or into a
/// new column / row beside another cell. Layer indices never change, only the
/// `row` / `column` of the layers that move. A column (row) the move leaves empty
/// disappears with its size, by the same code as Delete Layer
/// ([`close_empty_lines`]). `false`, with the spec unchanged, on free placement,
/// a missing layer or cell, a [`MoveTarget::Cell`] that is the graph's own cell, a move that
/// changes nothing, or a grid that would exceed [`MAX_GRID_CELLS`].
pub fn move_cell(spec: &mut PlotSpec, panel: usize, target: MoveTarget) -> bool {
    move_cell_with(spec, panel, target, &Gutters::default())
}

/// [`move_cell`] with the measured `gutters` of the grid (#505, F1).
pub fn move_cell_with(
    spec: &mut PlotSpec,
    panel: usize,
    target: MoveTarget,
    gutters: &Gutters,
) -> bool {
    if spec.layer_placement == LayerPlacement::Free {
        return false;
    }
    let Some(base) = spec.panels.get(overlay_base(spec, panel)) else {
        return false;
    };
    let source = (base.row, base.column);
    let before = positions(spec);
    let mut candidate = spec.clone();
    let mut widths = candidate.sanitized_frame_widths();
    let mut heights = candidate.sanitized_frame_heights();
    match target {
        MoveTarget::Cell { row, column } => {
            if (row, column) == source || row >= candidate.rows() || column >= candidate.columns() {
                return false;
            }
            for layer in candidate.panels.iter_mut() {
                if (layer.row, layer.column) == (row, column) {
                    (layer.row, layer.column) = source;
                } else if (layer.row, layer.column) == source {
                    (layer.row, layer.column) = (row, column);
                }
            }
        }
        MoveTarget::NewLine { .. } | MoveTarget::Beside { .. } => {
            let (reference, side) = match target {
                MoveTarget::NewLine { row, column, side } => ((row, column), side),
                MoveTarget::Beside {
                    panel: reference,
                    side,
                } => {
                    let Some(reference) = candidate.panels.get(overlay_base(&candidate, reference))
                    else {
                        return false;
                    };
                    ((reference.row, reference.column), side)
                }
                MoveTarget::Cell { .. } => return false,
            };
            if reference.0 >= candidate.rows() || reference.1 >= candidate.columns() {
                return false;
            }
            // The new line takes the moved graph's own column width (row height).
            let Some(new_cell) = open_line(
                &mut candidate,
                reference,
                source,
                side,
                &mut widths,
                &mut heights,
                gutters,
            ) else {
                return false;
            };
            // The graph may have shifted with the far side of the reference.
            let Some(travelling) = candidate
                .panels
                .get(overlay_base(spec, panel))
                .map(|layer| (layer.row, layer.column))
            else {
                return false;
            };
            for layer in candidate.panels.iter_mut() {
                if (layer.row, layer.column) == travelling {
                    (layer.row, layer.column) = new_cell;
                }
            }
            // The sizes with the new line in, then the collapse of the old one.
            if let Some(widths) = &widths {
                candidate.frame_widths.clone_from(widths);
            }
            if let Some(heights) = &heights {
                candidate.frame_heights.clone_from(heights);
            }
            close_empty_lines(&mut candidate, travelling, widths, heights);
            return commit_move(spec, candidate, &before);
        }
    }
    close_empty_lines(&mut candidate, source, widths, heights);
    commit_move(spec, candidate, &before)
}

/// The `(row, column)` of every layer, in layer order.
fn positions(spec: &PlotSpec) -> Vec<(usize, usize)> {
    spec.panels.iter().map(|p| (p.row, p.column)).collect()
}

/// Puts the moved `candidate` in `spec` if it differs from it (`before` being
/// its positions).
fn commit_move(spec: &mut PlotSpec, candidate: PlotSpec, before: &[(usize, usize)]) -> bool {
    // Positions only: putting a graph in the new row right under itself would
    // otherwise "move" it by giving it the size of its neighbour.
    let changed = positions(&candidate) != before;
    if changed {
        *spec = candidate;
    }
    changed
}

/// Where each layer of a spec went after `removed` (sorted or not) layers
/// were deleted: `None` for a deleted layer, the new index otherwise.
pub fn remap_after_removal(len: usize, removed: &[usize]) -> Vec<Option<usize>> {
    let mut next = 0;
    (0..len)
        .map(|index| {
            if removed.contains(&index) {
                None
            } else {
                next += 1;
                Some(next - 1)
            }
        })
        .collect()
}

/// Where each layer of `previous` is in `next` when layers were added or
/// removed by history (undo, redo): layers match in order, by content (their
/// position in the grid aside). `None` for a layer that is gone.
pub fn remap_between(previous: &PlotSpec, next: &PlotSpec) -> Vec<Option<usize>> {
    let same = |a: &PanelSpec, b: &PanelSpec| {
        let mut b = b.clone();
        b.row = a.row;
        b.column = a.column;
        b.free_frame = a.free_frame;
        b.layer_background = a.layer_background.clone();
        *a == b
    };
    let mut from = 0;
    previous
        .panels
        .iter()
        .map(|old| {
            let found = (from..next.panels.len()).find(|j| same(old, &next.panels[*j]))?;
            from = found + 1;
            Some(found)
        })
        .collect()
}

/// The current [`PlotSpec`] of `graph`, or `None` if it is not a graph of
/// this project.
pub fn current_plot_spec(tree: &Tree, graph: NodeId) -> Option<PlotSpec> {
    match tree.node(graph)?.kind() {
        NodeKind::Graph { spec, .. } => Some(spec.clone()),
        _ => None,
    }
}

/// Plot type of the series added to `panel` when the gesture names
/// none: that of its **last** series (a layer that mixes several
/// gives the last), [`PlotType::Line`] for an empty layer.
pub fn panel_plot_type(panel: &PanelSpec) -> PlotType {
    panel
        .series
        .last()
        .map_or(PlotType::Line, |series| series.plot_type.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Column, ColumnMeta, Project};
    use stokesforge_plot::{palette_color, Panels, DEFAULT_PALETTE};

    /// A workbook whose columns, in order, carry the given roles
    /// (named `c0`, `c1`…).
    fn sheet_with(roles: &[ColumnRole]) -> (Project, NodeId, Vec<NodeId>) {
        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let columns: Vec<NodeId> = roles
            .iter()
            .enumerate()
            .map(|(i, role)| {
                let id = project
                    .add_column(
                        sheet,
                        None,
                        Some(&format!("c{i}")),
                        Column::from_f64(&[1.0, 2.0, 3.0]),
                    )
                    .unwrap();
                project
                    .set_column_meta(
                        id,
                        ColumnMeta {
                            role: *role,
                            ..ColumnMeta::default()
                        },
                    )
                    .unwrap();
                id
            })
            .collect();
        (project, sheet, columns)
    }

    use ColumnRole::{None as NoRole, XError, YError, X, X2, X3, X4, Y, Y2, Y3, Y4};

    /// Pairing of the error columns for the selection `selected` of a sheet.
    fn planned_for(roles: &[ColumnRole], selected: &[usize]) -> (PlannedSeries, Vec<NodeId>) {
        let (project, sheet, c) = sheet_with(roles);
        let ids: Vec<NodeId> = selected.iter().map(|i| c[*i]).collect();
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &ids,
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        (planned, c)
    }

    #[test]
    fn the_y_error_to_the_right_fills_y_error_even_unselected() {
        let (p, c) = planned_for(&[X, Y, YError], &[1]);
        assert_eq!(p.primary[0].y_error, Some(c[2]));
        assert_eq!(p.primary[0].x_error, None);
    }

    #[test]
    fn the_error_pairs_with_the_y_that_precedes_it_not_the_first_y() {
        let (p, c) = planned_for(&[X, Y, Y, YError], &[1, 2]);
        assert_eq!(p.primary[0].y_error, None);
        assert_eq!(p.primary[1].y_error, Some(c[3]));
    }

    #[test]
    fn the_first_error_column_wins() {
        let (p, c) = planned_for(&[X, Y, YError, YError], &[1]);
        assert_eq!(p.primary[0].y_error, Some(c[2]));
    }

    #[test]
    fn both_error_roles_pair() {
        let (p, c) = planned_for(&[X, Y, XError, YError], &[1]);
        assert_eq!(p.primary[0].x_error, Some(c[2]));
        assert_eq!(p.primary[0].y_error, Some(c[3]));
    }

    #[test]
    fn an_error_column_to_the_left_does_not_pair() {
        let (p, _) = planned_for(&[X, YError, Y], &[2]);
        assert_eq!(p.primary[0].y_error, None);
    }

    #[test]
    fn an_x_column_between_does_not_stop_the_scan() {
        let (p, c) = planned_for(&[X, Y, X, YError], &[1]);
        assert_eq!(p.primary[0].y_error, Some(c[3]));
    }

    #[test]
    fn a_y2_pairs_with_its_error_on_the_overlay_series() {
        let (p, c) = planned_for(&[X, Y, X2, Y2, YError], &[1, 3]);
        assert_eq!(p.primary[0].y_error, None, "stopped by the Y2");
        assert_eq!(p.overlays[0][0].y_error, Some(c[4]));
    }

    #[test]
    fn errors_for_follows_the_rule_of_the_plot() {
        let (project, _sheet, c) = sheet_with(&[X, Y, XError, YError, Y]);
        let tree = project.tree();
        assert_eq!(errors_for(tree, c[1]), (Some(c[2]), Some(c[3])));
        assert_eq!(errors_for(tree, c[4]), (None, None));
        assert_eq!(errors_for(tree, c[0]), (None, None), "not an ordinate");
    }

    #[test]
    fn each_y_takes_the_nearest_x_to_its_left_even_if_unselected() {
        // X0 Y1 X2 Y3 Y4: Y1 -> X0, Y3 and Y4 -> X2 (the nearest to the left).
        let (project, sheet, c) = sheet_with(&[X, Y, X, Y, Y]);
        let tree = project.tree();
        // Only the Y are selected: the X are not, yet they still serve.
        let planned = series_from_columns(
            tree,
            sheet,
            &[c[1], c[3], c[4]],
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        let pairs: Vec<(Option<NodeId>, NodeId)> =
            planned.primary.iter().map(|s| (s.x, s.y)).collect();
        assert_eq!(
            pairs,
            [(Some(c[0]), c[1]), (Some(c[2]), c[3]), (Some(c[2]), c[4])]
        );
        assert!(planned.overlays.iter().all(Vec::is_empty));
        // The witness: a pairing "to the right" would give another X.
        assert_ne!(planned.primary[0].x, Some(c[2]));
    }

    #[test]
    fn a_y2_pairs_with_x2_and_goes_to_the_second_layer() {
        // X0 Y1 X2_2 Y2_3: Y2 ignores X0 and takes X2.
        let (project, sheet, c) = sheet_with(&[X, Y, X2, Y2]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &[c[1], c[3]],
            &PlotType::Scatter,
            0,
            [0; OVERLAY_ROLES],
        );
        assert_eq!(planned.primary.len(), 1);
        assert_eq!(planned.primary[0].x, Some(c[0]));
        assert_eq!(planned.overlays[0].len(), 1);
        assert_eq!(planned.overlays[0][0].x, Some(c[2]));
        assert_eq!(planned.overlays[0][0].y, c[3]);
        assert!(planned
            .primary
            .iter()
            .chain(&planned.overlays[0])
            .all(|s| s.plot_type == PlotType::Scatter));
    }

    /// #168: Y3 and Y4 pair with X3 and X4 (never with X or X2) and go to
    /// their own layer; a Y3 without Y2 does not fill layer 2.
    #[test]
    fn y3_and_y4_pair_with_their_x_and_go_to_their_layer() {
        let (project, sheet, c) = sheet_with(&[X, Y, X2, Y2, X3, Y3, X4, Y4]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &c,
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        let pairs = |i: usize| -> Vec<(Option<NodeId>, NodeId)> {
            planned.overlays[i].iter().map(|s| (s.x, s.y)).collect()
        };
        assert_eq!(pairs(0), [(Some(c[2]), c[3])]);
        assert_eq!(pairs(1), [(Some(c[4]), c[5])]);
        assert_eq!(pairs(2), [(Some(c[6]), c[7])]);
        assert_eq!(x_for(project.tree(), c[7]), Some(c[6]));

        let (project, sheet, c) = sheet_with(&[X, Y, X3, Y3]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &[c[1], c[3]],
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        assert!(planned.overlays[0].is_empty(), "no Y2: layer 2 empty");
        assert_eq!(planned.overlays[1].len(), 1);
        assert_eq!(planned.overlay_series().count(), 1);
    }

    #[test]
    fn without_x_to_the_left_the_abscissa_stays_implicit_and_without_y_nothing_is_planned() {
        // Y0 X1 Y2: Y0 has no X to its left, Y2 has X1.
        let (project, sheet, c) = sheet_with(&[Y, X, Y]);
        let tree = project.tree();
        let planned = series_from_columns(tree, sheet, &c, &PlotType::Line, 0, [0; OVERLAY_ROLES]);
        assert_eq!(planned.primary[0].x, None);
        assert_eq!(planned.primary[1].x, Some(c[1]));
        // A Y2 without X2 to the left stays implicit too, even with an X.
        let (project, sheet, c) = sheet_with(&[X, Y2]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &c,
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        assert_eq!(planned.overlays[0][0].x, None);
        // No Y or Y2 column selected: empty.
        let (project, sheet, c) = sheet_with(&[X, NoRole]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &c,
            &PlotType::Line,
            0,
            [0; OVERLAY_ROLES],
        );
        assert!(planned.is_empty());
    }

    #[test]
    fn x_for_follows_the_same_rule_as_series_from_columns() {
        let (project, _sheet, c) = sheet_with(&[Y, X, Y, X2, Y2, Y]);
        let tree = project.tree();
        assert_eq!(x_for(tree, c[0]), None, "no X to the left");
        assert_eq!(x_for(tree, c[2]), Some(c[1]));
        assert_eq!(x_for(tree, c[4]), Some(c[3]), "a Y2 takes X2");
        assert_eq!(x_for(tree, c[5]), Some(c[1]), "a Y ignores X2");
        // Not a column: nothing.
        assert_eq!(x_for(tree, tree.root()), None);
    }

    /// Gives column `at` the formula `text` (read in letters).
    fn set_formula(project: &mut Project, at: NodeId, text: &str) {
        let formula = project.tree().formula_from_letters(at, text).unwrap();
        let mut meta = project
            .tree()
            .node(at)
            .and_then(Node::as_column)
            .unwrap()
            .meta()
            .clone();
        meta.formula = Some(formula);
        project.set_column_meta(at, meta).unwrap();
    }

    #[test]
    fn the_formula_x_follows_the_roles_and_the_position_of_the_column() {
        // c0 X, c1 Y, c2 Y (formula column).
        let (mut project, _sheet, c) = sheet_with(&[X, Y, Y]);
        set_formula(&mut project, c[2], "B / at(B, 2)");
        let compiled = |p: &Project| {
            p.tree()
                .node(c[2])
                .and_then(Node::as_column)
                .unwrap()
                .meta()
                .formula
                .clone()
                .unwrap()
                .compile()
                .unwrap()
        };
        let pairs = |p: &Project| paired_x_columns(p.tree(), &compiled(p));
        assert_eq!(pairs(&project), BTreeMap::from([(c[1], c[0])]));
        assert!(!project.tree().formula_lacks_paired_x(c[2]));
        // B no longer has an X to its left: the pairing disappears.
        let mut meta = project
            .tree()
            .node(c[0])
            .and_then(Node::as_column)
            .unwrap()
            .meta()
            .clone();
        meta.role = Y;
        project.set_column_meta(c[0], meta).unwrap();
        assert_eq!(pairs(&project), BTreeMap::new());
        assert!(project.tree().formula_lacks_paired_x(c[2]));
        // A formula that needs no X is never short of one.
        set_formula(&mut project, c[2], "B / max(B)");
        assert!(!project.tree().formula_lacks_paired_x(c[2]));
    }

    #[test]
    fn a_formula_whose_every_cell_is_empty_found_no_point() {
        let (mut project, _sheet, c) = sheet_with(&[X, Y, Y]);
        set_formula(&mut project, c[2], "at(B, 900)");
        let all_empty = |p: &mut Project| {
            let n = 3;
            p.set_length(c[2], n).unwrap();
            p.set_column_type(c[2], crate::column::ColumnType::Mixed)
                .unwrap();
            p.set_values(
                c[2],
                0,
                crate::column::ValueBlock::Mixed(vec![crate::column::MixedCell::Empty; n]),
            )
            .unwrap();
        };
        // Cells not yet written as empty: a number among them.
        assert!(!project.tree().formula_found_no_point(c[2]));
        all_empty(&mut project);
        assert!(project.tree().formula_found_no_point(c[2]));
        // `---` is another message, a number is a result.
        project
            .set_values(
                c[2],
                1,
                crate::column::ValueBlock::Mixed(vec![crate::column::MixedCell::Text(
                    "---".into(),
                )]),
            )
            .unwrap();
        assert!(!project.tree().formula_found_no_point(c[2]));
        // No column function: no such message.
        all_empty(&mut project);
        set_formula(&mut project, c[2], "B * 2");
        assert!(!project.tree().formula_found_no_point(c[2]));
    }

    #[test]
    fn the_palette_follows_the_rank_with_the_offset_of_each_layer() {
        let (project, sheet, c) = sheet_with(&[X, Y, Y, X2, Y2]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &[c[1], c[2], c[4]],
            &PlotType::Line,
            3,
            [7, 0, 0],
        );
        let colors: Vec<&str> = planned
            .primary
            .iter()
            .map(|s| s.line.color.as_str())
            .collect();
        assert_eq!(colors, [palette_color(3), palette_color(4)]);
        assert_eq!(planned.overlays[0][0].line.color, palette_color(7));
        // Line and markers together.
        assert!(planned
            .primary
            .iter()
            .chain(&planned.overlays[0])
            .all(|s| s.symbol.color == s.line.color));
        // The rank wraps around the palette.
        let (project, sheet, c) = sheet_with(&[Y]);
        let planned = series_from_columns(
            project.tree(),
            sheet,
            &c,
            &PlotType::Line,
            DEFAULT_PALETTE.len(),
            [0; OVERLAY_ROLES],
        );
        assert_eq!(planned.primary[0].line.color, DEFAULT_PALETTE[0]);
    }

    #[test]
    fn row_series_take_the_palette_of_the_rank_and_the_given_name() {
        let (_project, _sheet, c) = sheet_with(&[Y]);
        let series = row_series(c[0], &[4, 9], 2, &PlotType::Scatter, |row| {
            format!("row {}", row + 1)
        });
        assert_eq!(series.len(), 2);
        assert_eq!((series[0].row, series[1].row), (Some(4), Some(9)));
        assert_eq!(
            (series[0].name.as_str(), series[1].name.as_str()),
            ("row 5", "row 10")
        );
        assert_eq!(series[0].line.color, palette_color(2));
        assert_eq!(series[1].line.color, palette_color(3));
        assert_eq!(series[1].symbol.color, palette_color(3));
        assert!(series.iter().all(|s| s.y == c[0] && s.x.is_none()));
        assert!(series.iter().all(|s| s.plot_type == PlotType::Scatter));
    }

    #[test]
    fn x_prime_columns_are_those_whose_value_is_finite() {
        let (mut project, sheet, c) = sheet_with(&[Y, Y, Y, Y]);
        for (id, x_prime) in [
            (c[0], None),
            (c[1], Some(1.5)),
            (c[2], Some(f64::NAN)),
            (c[3], Some(0.0)),
        ] {
            project
                .set_column_meta(
                    id,
                    ColumnMeta {
                        x_prime,
                        ..ColumnMeta::default()
                    },
                )
                .unwrap();
        }
        assert_eq!(x_prime_columns(project.tree(), sheet), [c[1], c[3]]);
    }

    /// A spec with three layers: ordinary, overlaid X2/Y2, ordinary in cell (0, 1).
    fn spec_with_layers() -> PlotSpec {
        let base = PanelSpec::default();
        let second = PanelSpec::overlay_on(&base, OverlaySpec::SECOND_AXES);
        let rows = PanelSpec::overlay_on(&base, OverlaySpec::TOP_X);
        let elsewhere = PanelSpec::at(0, 1);
        PlotSpec {
            panels: Panels::new(vec![base, rows, second, elsewhere]),
            ..PlotSpec::default()
        }
    }

    #[test]
    fn an_overlay_layer_covers_the_last_ordinary_layer_of_its_cell() {
        let spec = spec_with_layers();
        assert_eq!(overlay_base(&spec, 0), 0, "ordinary: itself");
        assert_eq!(overlay_base(&spec, 1), 0);
        assert_eq!(overlay_base(&spec, 2), 0);
        assert_eq!(overlay_base(&spec, 3), 3);
        assert_eq!(overlay_base(&spec, 9), 9, "nonexistent: unchanged");
    }

    #[test]
    fn the_second_layer_is_the_two_axes_one_not_the_rows_one() {
        let spec = spec_with_layers();
        // Layer 1 (X on top only) is not the second layer: layer 2 is.
        assert_eq!(role_layer_of(&spec, 0, 2), Some(2));
        assert_eq!(role_layer_of(&spec, 0, 3), None, "no layer 3");
        assert_eq!(role_layer_of(&spec, 3, 2), None, "other cell");
        assert_eq!(role_layer_of(&spec, 9, 2), None);
    }

    /// #168: a role layer is found by its **number**, not by its
    /// position: layer 3 is that of Y3 even without a layer 2 before it.
    #[test]
    fn a_role_layer_is_found_by_its_number() {
        let base = PanelSpec::default();
        let third = PanelSpec::overlay_on(&base, OverlaySpec::role_layer(3));
        let spec = PlotSpec {
            panels: Panels::new(vec![base, third]),
            ..PlotSpec::default()
        };
        assert_eq!(role_layer_of(&spec, 0, 3), Some(1));
        assert_eq!(role_layer_of(&spec, 0, 2), None);
    }

    #[test]
    fn the_graph_has_an_x_through_an_x_column_or_a_row_series() {
        let (_project, _sheet, c) = sheet_with(&[X, Y]);
        let mut spec = PlotSpec::default();
        assert!(!spec_has_x(&spec));
        spec.panels
            .get_mut(0)
            .unwrap()
            .series
            .push(SeriesSpec::new(c[1]));
        assert!(!spec_has_x(&spec), "implicit abscissa: no X");
        spec.panels
            .get_mut(0)
            .unwrap()
            .series
            .push(SeriesSpec::new_xy(c[0], c[1]));
        assert!(spec_has_x(&spec));
        let mut rows = PlotSpec::default();
        let mut series = SeriesSpec::new(c[1]);
        series.row = Some(0);
        rows.panels.get_mut(0).unwrap().series.push(series);
        assert!(spec_has_x(&rows));
    }

    #[test]
    fn the_plot_type_of_a_layer_is_that_of_its_last_series() {
        let (_project, _sheet, c) = sheet_with(&[Y]);
        let mut panel = PanelSpec::default();
        assert_eq!(panel_plot_type(&panel), PlotType::Line, "empty layer");
        let mut a = SeriesSpec::new(c[0]);
        a.plot_type = PlotType::Scatter;
        let b = SeriesSpec::new(c[0]);
        panel.series = vec![a, b];
        assert_eq!(panel_plot_type(&panel), PlotType::Line);
        panel.series.reverse();
        assert_eq!(panel_plot_type(&panel), PlotType::Scatter);
    }

    #[test]
    fn the_current_spec_is_the_graphs_and_nothing_else() {
        let (mut project, sheet, _c) = sheet_with(&[Y]);
        let spec = spec_with_layers();
        let graph = project
            .add_graph(project.root(), Some("G"), spec.clone())
            .unwrap();
        let tree = project.tree();
        assert_eq!(current_plot_spec(tree, graph), Some(spec));
        assert_eq!(current_plot_spec(tree, sheet), None, "a sheet");
        assert_eq!(current_plot_spec(tree, NodeId::from_raw(987_654)), None);
    }

    /// Position (row, column) and overlay flag of every layer, in order.
    fn grid(spec: &PlotSpec) -> Vec<(usize, usize, bool)> {
        spec.panels
            .iter()
            .map(|p| (p.row, p.column, p.overlay.is_some()))
            .collect()
    }

    fn spec_of(cells: &[(usize, usize)]) -> PlotSpec {
        PlotSpec {
            panels: Panels::new(cells.iter().map(|(r, c)| PanelSpec::at(*r, *c))),
            ..PlotSpec::default()
        }
    }

    #[test]
    fn insert_right_in_a_single_cell_graph_appends_cell_zero_one() {
        let mut spec = PlotSpec::default();
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Right), Some(1));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 1, false)]);
    }

    #[test]
    fn insert_right_shifts_every_cell_beyond_the_column_with_its_overlays() {
        let base = PanelSpec::at(0, 1);
        let mut spec = PlotSpec {
            panels: Panels::new(vec![
                PanelSpec::at(0, 0),
                base.clone(),
                PanelSpec::overlay_on(&base, OverlaySpec::TOP_X),
                PanelSpec::overlay_on(&base, OverlaySpec::SECOND_AXES),
                PanelSpec::at(1, 1),
            ]),
            ..PlotSpec::default()
        };
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Right), Some(5));
        assert_eq!(
            grid(&spec),
            [
                (0, 0, false),
                (0, 2, false),
                (0, 2, true),
                (0, 2, true),
                (1, 2, false), // other row: the whole column is inserted
                (0, 1, false), // the new cell
            ]
        );
        assert_eq!(overlay_base(&spec, 2), 1, "overlays still cover their base");
        assert_eq!(overlay_base(&spec, 3), 1);
    }

    #[test]
    fn insert_below_shifts_every_cell_below_the_row() {
        let mut spec = spec_of(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Below), Some(4));
        assert_eq!(
            grid(&spec),
            [
                (0, 0, false),
                (0, 1, false),
                (2, 0, false),
                (2, 1, false),
                (1, 0, false),
            ]
        );
    }

    #[test]
    fn insert_right_in_a_grid_inserts_a_whole_column_leaving_a_hole_in_the_other_rows() {
        let mut spec = spec_of(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(insert_cell(&mut spec, 2, CellSide::Right), Some(4));
        assert_eq!(
            grid(&spec),
            [
                (0, 0, false),
                (0, 2, false),
                (1, 0, false),
                (1, 2, false),
                (1, 1, false), // the new cell; (0, 1) is a hole
            ]
        );
    }

    #[test]
    fn insert_from_an_overlay_uses_the_cell_of_its_base() {
        let base = PanelSpec::at(0, 0);
        let mut spec = PlotSpec {
            panels: Panels::new(vec![
                base.clone(),
                PanelSpec::overlay_on(&base, OverlaySpec::TOP_X),
            ]),
            ..PlotSpec::default()
        };
        assert_eq!(insert_cell(&mut spec, 1, CellSide::Right), Some(2));
        assert_eq!(grid(&spec)[2], (0, 1, false));
    }

    #[test]
    fn insert_refuses_overflow_and_a_grid_beyond_the_cap_without_touching_the_spec() {
        let mut spec = spec_of(&[(0, usize::MAX)]);
        let before = spec.clone();
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Right), None);
        assert_eq!(
            insert_cell(&mut spec, 0, CellSide::Below),
            None,
            "grid too big"
        );
        assert_eq!(spec, before);
        let mut spec = spec_of(&[(usize::MAX, 0)]);
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Below), None);

        let mut full = spec_of(&[(0, 0), (0, MAX_GRID_CELLS - 1)]);
        let before = full.clone();
        assert_eq!(insert_cell(&mut full, 0, CellSide::Right), None, "cap");
        assert_eq!(full, before);
        assert_eq!(
            insert_cell(&mut full, 9, CellSide::Right),
            None,
            "no such layer"
        );
    }

    #[test]
    fn remove_a_cell_takes_its_overlays_and_leaves_a_hole_when_its_column_and_row_stay_used() {
        let first = PanelSpec::at(0, 0);
        let mut spec = PlotSpec {
            panels: Panels::new(vec![
                PanelSpec::at(0, 1),
                first.clone(),
                PanelSpec::overlay_on(&first, OverlaySpec::TOP_X),
                PanelSpec::overlay_on(&first, OverlaySpec::SECOND_AXES),
                PanelSpec::at(1, 0),
            ]),
            ..PlotSpec::default()
        };
        // Removes the cell (0, 0): 3 layers. Its column holds (1, 0) and its
        // row holds (0, 1): nothing shifts, (0, 0) becomes a hole.
        assert!(remove_cell(&mut spec, 1));
        assert_eq!(grid(&spec), [(0, 1, false), (1, 0, false)]);
    }

    #[test]
    fn remove_the_only_cell_of_a_row_moves_the_rows_below_up() {
        let mut spec = spec_of(&[(0, 0), (1, 0), (2, 0)]);
        assert!(remove_cell(&mut spec, 1));
        assert_eq!(grid(&spec), [(0, 0, false), (1, 0, false)]);
    }

    #[test]
    fn remove_the_only_cell_is_refused_and_an_overlay_alone_leaves_its_base() {
        let mut one = PlotSpec::default();
        assert!(!remove_cell(&mut one, 0));
        assert_eq!(one, PlotSpec::default());

        let mut spec = spec_with_layers();
        let before = spec.clone();
        assert!(!remove_cell(&mut spec, 9));
        assert!(remove_cell(&mut spec, 1));
        assert_eq!(spec.panels.len(), 3);
        assert_eq!(spec.panels[0], before.panels[0], "base untouched");
        assert_eq!(spec.panels[1], before.panels[2], "the other overlay stays");
    }

    #[test]
    fn remove_the_first_cell_forgets_the_title_position() {
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        spec.title_anchor = Some(stokesforge_plot::TextAnchor::new(0.5, 0.5));
        assert!(remove_cell(&mut spec, 1));
        assert!(spec.title_anchor.is_some(), "another cell: kept");
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        spec.title_anchor = Some(stokesforge_plot::TextAnchor::new(0.5, 0.5));
        assert!(remove_cell(&mut spec, 0));
        assert_eq!(spec.title_anchor, None);
    }

    #[test]
    fn remaps_follow_a_removal() {
        assert_eq!(
            remap_after_removal(4, &[1, 2]),
            [Some(0), None, None, Some(1)]
        );
        let mut before = spec_of(&[(0, 0), (0, 1)]);
        before.panels.get_mut(1).unwrap().title_visible = false;
        let after = spec_of(&[(0, 0)]);
        assert_eq!(remap_between(&before, &after), [Some(0), None]);
        assert_eq!(remap_between(&after, &before), [Some(0)]);
    }

    fn sized(cells: &[(usize, usize)], widths: &[f64], heights: &[f64]) -> PlotSpec {
        PlotSpec {
            frame_widths: widths.to_vec(),
            frame_heights: heights.to_vec(),
            ..spec_of(cells)
        }
    }

    #[test]
    fn insert_right_inserts_the_reference_width_next_to_the_reference_column() {
        let mut spec = sized(&[(0, 0), (0, 1)], &[300.0, 200.0], &[250.0]);
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Right), Some(2));
        assert_eq!(spec.frame_widths, [300.0, 300.0, 200.0]);
        assert_eq!(
            spec.frame_heights,
            [250.0],
            "a column leaves the heights alone"
        );
    }

    #[test]
    fn insert_below_inserts_the_reference_height_and_keeps_the_widths() {
        let mut spec = sized(&[(0, 0), (1, 0)], &[400.0], &[250.0, 100.0]);
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Below), Some(2));
        assert_eq!(spec.frame_heights, [250.0, 250.0, 100.0]);
        assert_eq!(spec.frame_widths, [400.0]);
    }

    fn slack(left: f64, top: f64, right: f64, bottom: f64) -> stokesforge_plot::GridSlack {
        stokesforge_plot::GridSlack {
            left,
            top,
            right,
            bottom,
        }
    }

    /// #505 (F1): a new row eats the bottom space then the top one, a new
    /// column the right then the left, each down to 0; what the space cannot
    /// cover stays to the page. Witness: `eat_slack` not called.
    #[test]
    fn a_new_line_first_uses_the_empty_space_of_its_axis() {
        let two = || {
            sized(
                &[(0, 0), (0, 1), (1, 0), (1, 1)],
                &[300.0, 200.0],
                &[140.0, 100.0],
            )
        };
        // Slack 50 below, new row of 140: all of it used, 90 left to the page.
        let mut spec = two();
        spec.grid_slack = Some(slack(0.0, 0.0, 0.0, 50.0));
        assert!(insert_cell_at(&mut spec, (0, 0), CellSide::Below).is_some());
        assert_eq!(spec.grid_slack, None);
        assert_eq!(spec.frame_heights, [140.0, 140.0, 100.0]);
        // Slack 200 below: 60 left, the row is paid for.
        let mut spec = two();
        spec.grid_slack = Some(slack(0.0, 0.0, 0.0, 200.0));
        assert!(insert_cell_at(&mut spec, (0, 0), CellSide::Below).is_some());
        assert_eq!(spec.grid_slack, Some(slack(0.0, 0.0, 0.0, 60.0)));
        // Bottom first, then top.
        let mut spec = two();
        spec.grid_slack = Some(slack(7.0, 100.0, 0.0, 50.0));
        assert!(insert_cell_at(&mut spec, (0, 0), CellSide::Below).is_some());
        assert_eq!(spec.grid_slack, Some(slack(7.0, 10.0, 0.0, 0.0)));
        // The measured gutters of the line are paid too: 140 + 20 = 160.
        let mut spec = two();
        spec.grid_slack = Some(slack(0.0, 0.0, 0.0, 200.0));
        let gutters = Gutters {
            columns: Vec::new(),
            rows: vec![20.0, 5.0],
        };
        assert!(insert_cell_at_with(&mut spec, (0, 0), CellSide::Below, &gutters).is_some());
        assert_eq!(spec.grid_slack, Some(slack(0.0, 0.0, 0.0, 40.0)));
        // A column: right then left; the vertical space is not touched.
        let mut spec = two();
        spec.grid_slack = Some(slack(400.0, 9.0, 120.0, 30.0));
        assert!(insert_cell_at(&mut spec, (0, 0), CellSide::Right).is_some());
        assert_eq!(spec.grid_slack, Some(slack(220.0, 9.0, 0.0, 30.0)));
        // The move that opens a line pays the same way.
        let mut spec = two();
        spec.grid_slack = Some(slack(0.0, 0.0, 0.0, 50.0));
        assert!(move_cell(
            &mut spec,
            0,
            MoveTarget::NewLine {
                row: 1,
                column: 1,
                side: CellSide::Below
            }
        ));
        assert_eq!(spec.grid_slack, None);
    }

    #[test]
    fn a_new_cell_has_the_frame_of_its_reference() {
        let mut spec = sized(&[(0, 0)], &[392.0], &[294.0]);
        insert_cell(&mut spec, 0, CellSide::Right);
        assert_eq!(spec.sanitized_frame_widths(), Some(vec![392.0, 392.0]));
        assert_eq!(spec.sanitized_frame_heights(), Some(vec![294.0]));
    }

    #[test]
    fn inserting_in_a_legacy_graph_leaves_the_sizes_unstored() {
        let mut spec = spec_of(&[(0, 0)]);
        insert_cell(&mut spec, 0, CellSide::Right);
        assert!(spec.frame_widths.is_empty() && spec.frame_heights.is_empty());
    }

    #[test]
    fn removing_the_last_cell_of_a_column_or_row_removes_its_size() {
        let mut spec = sized(&[(0, 0), (0, 1), (0, 2)], &[100.0, 200.0, 300.0], &[250.0]);
        assert!(remove_cell(&mut spec, 1));
        assert_eq!(spec.frame_widths, [100.0, 300.0], "figure shrinks by 200");
        assert_eq!(spec.frame_heights, [250.0]);

        let mut spec = sized(&[(0, 0), (1, 0)], &[400.0], &[250.0, 100.0]);
        assert!(remove_cell(&mut spec, 0));
        assert_eq!(spec.frame_heights, [100.0]);
        assert_eq!(spec.frame_widths, [400.0]);
    }

    #[test]
    fn removing_a_cell_whose_column_stays_used_keeps_the_sizes() {
        let mut spec = sized(
            &[(0, 0), (0, 1), (1, 0), (1, 1)],
            &[100.0, 200.0],
            &[50.0, 60.0],
        );
        assert!(remove_cell(&mut spec, 3));
        assert_eq!(spec.frame_widths, [100.0, 200.0]);
        assert_eq!(spec.frame_heights, [50.0, 60.0]);
    }

    fn cell_of(row: usize, column: usize) -> MoveTarget {
        MoveTarget::Cell { row, column }
    }

    #[test]
    fn moving_onto_a_graph_swaps_the_two_cells_and_keeps_the_layer_numbers() {
        let mut spec = sized(&[(0, 0), (1, 0)], &[400.0], &[250.0, 100.0]);
        assert!(move_cell(&mut spec, 0, cell_of(1, 0)));
        assert_eq!(grid(&spec), [(1, 0, false), (0, 0, false)]);
        assert_eq!(spec.frame_heights, [250.0, 100.0], "sizes stay");
    }

    #[test]
    fn insert_left_shifts_the_reference_and_inserts_its_width_before_it() {
        // [A B], reference B: A stays, the new cell is at (0, 1), B goes to (0, 2).
        let mut spec = sized(&[(0, 0), (0, 1)], &[300.0, 200.0], &[250.0]);
        assert_eq!(insert_cell(&mut spec, 1, CellSide::Left), Some(2));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 2, false), (0, 1, false)]);
        assert_eq!(spec.frame_widths, [300.0, 200.0, 200.0]);
        assert_eq!(spec.frame_heights, [250.0]);
    }

    #[test]
    fn insert_above_shifts_the_base_and_its_overlay_down() {
        let base = PanelSpec::at(0, 0);
        let mut spec = PlotSpec {
            panels: Panels::new(vec![
                base.clone(),
                PanelSpec::overlay_on(&base, OverlaySpec::TOP_X),
            ]),
            frame_widths: vec![300.0],
            frame_heights: vec![250.0],
            ..PlotSpec::default()
        };
        assert_eq!(insert_cell(&mut spec, 0, CellSide::Above), Some(2));
        assert_eq!(
            grid(&spec),
            [(1, 0, false), (1, 0, true), (0, 0, false)],
            "new cell on top, base and overlay both one row down"
        );
        assert_eq!(spec.frame_heights, [250.0, 250.0]);
    }

    #[test]
    fn moving_beside_right_from_another_row_closes_the_emptied_row() {
        // [A B; C _], C right of A -> [A C B] on one row, one height.
        let mut spec = sized(&[(0, 0), (0, 1), (1, 0)], &[100.0, 200.0], &[50.0, 60.0]);
        let target = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 2, target));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 2, false), (0, 1, false)]);
        assert_eq!(
            spec.frame_heights,
            [50.0],
            "C's row is gone with its height"
        );
        assert_eq!(spec.frame_widths, [100.0, 100.0, 200.0]);
    }

    #[test]
    fn moving_beside_left_opens_a_column_and_collapses_the_emptied_one_or_refuses() {
        // [A B; C D], A left of B -> [_ A B; C _ D].
        let mut spec = spec_of(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        let target = MoveTarget::Beside {
            panel: 1,
            side: CellSide::Left,
        };
        assert!(move_cell(&mut spec, 0, target));
        assert_eq!(
            grid(&spec),
            [(0, 1, false), (0, 2, false), (1, 0, false), (1, 2, false)]
        );
        // [A B], A left of B: lands where it was, the emptied column closes.
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        let before = spec.clone();
        assert!(!move_cell(&mut spec, 0, target));
        assert_eq!(spec, before);
    }

    /// #503 (retour 2): a drop zone is a grid position. Dropping graph 1 of
    /// [1 2; 3 4] on the left of its own cell opens column 0 and puts it at the
    /// top of it: [1 _ 2; _ 3 4], not on a row of another cell.
    /// Witness: resolving the position to the nearest cell other than the moved
    /// one (the old drop) lands the graph on the second row.
    #[test]
    fn a_new_line_beside_the_graphs_own_position_opens_there() {
        let mut spec = sized(
            &[(0, 0), (0, 1), (1, 0), (1, 1)],
            &[100.0, 200.0],
            &[50.0, 60.0],
        );
        let target = MoveTarget::NewLine {
            row: 0,
            column: 0,
            side: CellSide::Left,
        };
        assert!(move_cell(&mut spec, 0, target));
        assert_eq!(
            grid(&spec),
            [(0, 0, false), (0, 2, false), (1, 1, false), (1, 2, false)]
        );
        assert_eq!(spec.frame_widths, [100.0, 100.0, 200.0]);
        assert_eq!(spec.frame_heights, [50.0, 60.0]);
        // The same on the right of its own cell: [_ 1 2; 3 _ 4].
        let mut spec = spec_of(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        let target = MoveTarget::NewLine {
            row: 0,
            column: 0,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 0, target));
        assert_eq!(
            grid(&spec),
            [(0, 1, false), (0, 2, false), (1, 0, false), (1, 2, false)]
        );
    }

    #[test]
    fn a_new_line_beside_a_hole_or_a_graph_that_stays_put_is_refused_cleanly() {
        // [A B] with A to the left of its own cell: nothing changes.
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        let before = spec.clone();
        let own = MoveTarget::NewLine {
            row: 0,
            column: 0,
            side: CellSide::Left,
        };
        assert!(!move_cell(&mut spec, 0, own));
        assert_eq!(spec, before);
        // A position outside the grid.
        let outside = MoveTarget::NewLine {
            row: 4,
            column: 0,
            side: CellSide::Left,
        };
        assert!(!move_cell(&mut spec, 0, outside));
        assert_eq!(spec, before);
        // [A B; C _]: C on the right of the hole (1, 1)... into a new column 2.
        let mut spec = spec_of(&[(0, 0), (0, 1), (1, 0)]);
        let hole = MoveTarget::NewLine {
            row: 1,
            column: 1,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 2, hole));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 1, false), (1, 2, false)]);
    }

    /// Adding a cell by position: [_ 2; 3 4], a cell on the left of the hole
    /// (0, 0) opens column 0 and takes (0, 0): [N _ 2; _ 3 4].
    #[test]
    fn inserting_a_cell_by_position_works_on_a_hole() {
        let mut spec = sized(&[(0, 1), (1, 0), (1, 1)], &[100.0, 200.0], &[50.0, 60.0]);
        assert_eq!(insert_cell_at(&mut spec, (0, 0), CellSide::Left), Some(3));
        assert_eq!(
            grid(&spec),
            [(0, 2, false), (1, 1, false), (1, 2, false), (0, 0, false)]
        );
        assert_eq!(spec.frame_widths, [100.0, 100.0, 200.0]);
        let before = spec.clone();
        assert_eq!(insert_cell_at(&mut spec, (9, 0), CellSide::Left), None);
        assert_eq!(spec, before, "outside the grid: unchanged");
        let mut free = spec_of(&[(0, 0)]);
        free.layer_placement = LayerPlacement::Free;
        assert_eq!(insert_cell_at(&mut free, (0, 0), CellSide::Right), None);
    }

    #[test]
    fn the_overlays_of_a_cell_travel_with_it() {
        let first = PanelSpec::at(0, 0);
        let mut spec = PlotSpec {
            panels: Panels::new(vec![
                first.clone(),
                PanelSpec::at(0, 1),
                PanelSpec::overlay_on(&first, OverlaySpec::TOP_X),
            ]),
            ..PlotSpec::default()
        };
        assert!(move_cell(&mut spec, 2, cell_of(0, 1)), "from an overlay");
        assert_eq!(grid(&spec), [(0, 1, false), (0, 0, false), (0, 1, true)]);
    }

    #[test]
    fn moving_onto_a_hole_leaves_a_hole_when_the_old_row_and_column_stay_used() {
        let mut spec = sized(&[(0, 0), (0, 1), (1, 0)], &[100.0, 200.0], &[50.0, 60.0]);
        assert!(move_cell(&mut spec, 0, cell_of(1, 1)));
        assert_eq!(grid(&spec), [(1, 1, false), (0, 1, false), (1, 0, false)]);
        assert_eq!(spec.frame_widths, [100.0, 200.0]);
        assert_eq!(spec.frame_heights, [50.0, 60.0]);
    }

    #[test]
    fn a_move_that_empties_a_column_closes_it_like_delete_layer_does() {
        // Column 0 holds only graph 0, which goes into the hole (1, 2).
        let cells = [(0, 0), (0, 1), (0, 2), (1, 1)];
        let mut moved = sized(&cells, &[100.0, 200.0, 300.0], &[50.0, 60.0]);
        assert!(move_cell(&mut moved, 0, cell_of(1, 2)));
        let mut deleted = sized(&cells, &[100.0, 200.0, 300.0], &[50.0, 60.0]);
        assert!(remove_cell(&mut deleted, 0));
        assert_eq!(moved.frame_widths, deleted.frame_widths, "same collapse");
        assert_eq!(moved.frame_heights, deleted.frame_heights);
        assert_eq!(moved.frame_widths, [200.0, 300.0]);
        assert_eq!(
            grid(&moved),
            [(1, 1, false), (0, 0, false), (0, 1, false), (1, 0, false)]
        );
    }

    #[test]
    fn a_move_that_empties_a_row_closes_it_with_its_height() {
        // Row 0 holds only graph 0, which goes into the hole (1, 0).
        let mut spec = sized(
            &[(0, 0), (1, 1), (2, 0)],
            &[100.0, 200.0],
            &[50.0, 60.0, 70.0],
        );
        assert!(move_cell(&mut spec, 0, cell_of(1, 0)));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 1, false), (1, 0, false)]);
        assert_eq!(spec.frame_heights, [60.0, 70.0]);
        assert_eq!(spec.frame_widths, [100.0, 200.0], "both columns stay");
    }

    #[test]
    fn moving_beside_below_makes_a_new_row_and_closes_the_emptied_column() {
        // [A B] -> [A; B]
        let mut spec = sized(&[(0, 0), (0, 1)], &[100.0, 200.0], &[50.0]);
        let target = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Below,
        };
        assert!(move_cell(&mut spec, 1, target));
        assert_eq!(grid(&spec), [(0, 0, false), (1, 0, false)]);
        assert_eq!(
            spec.frame_widths,
            [100.0],
            "B's column is gone with its width"
        );
        assert_eq!(
            spec.frame_heights,
            [50.0, 50.0],
            "the new row has A's height"
        );
    }

    #[test]
    fn moving_beside_right_makes_a_new_column_and_closes_the_emptied_row() {
        // [A; B] -> [A B]
        let mut spec = sized(&[(0, 0), (1, 0)], &[100.0], &[50.0, 70.0]);
        let target = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 1, target));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 1, false)]);
        assert_eq!(spec.frame_widths, [100.0, 100.0]);
        assert_eq!(
            spec.frame_heights,
            [50.0],
            "B's row is gone with its height"
        );
    }

    /// #512: a graph moved into a NEW column takes its own column width there,
    /// not the reference's. [A B; C D] widths 125 / 69, C (column 0) goes to a
    /// new column on the far right, then between A and B.
    /// Witness: `open_line` sized like the reference (the old rule) gives 69 / 125.
    #[test]
    fn a_graph_moved_into_a_new_column_brings_its_own_column_width() {
        let grid4 = [(0, 0), (0, 1), (1, 0), (1, 1)];
        let mut spec = sized(&grid4, &[125.0, 69.0], &[50.0, 60.0]);
        let right = MoveTarget::NewLine {
            row: 0,
            column: 1,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 2, right));
        assert_eq!(
            grid(&spec),
            [(0, 0, false), (0, 1, false), (0, 2, false), (1, 1, false)]
        );
        assert_eq!(spec.frame_widths, [125.0, 69.0, 125.0]);
        let mut spec = sized(&grid4, &[125.0, 69.0], &[50.0, 60.0]);
        let between = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Right,
        };
        assert!(move_cell(&mut spec, 2, between));
        assert_eq!(spec.frame_widths, [125.0, 125.0, 69.0]);
    }

    /// #512: the same for a new row, which takes the moved graph's row height.
    /// Witness: sized like the reference gives 50.
    #[test]
    fn a_graph_moved_into_a_new_row_brings_its_own_row_height() {
        // [A B; C D] heights 50 / 60, B (row 0) goes under D (row 1).
        let mut spec = sized(
            &[(0, 0), (0, 1), (1, 0), (1, 1)],
            &[100.0, 200.0],
            &[50.0, 60.0],
        );
        let below = MoveTarget::Beside {
            panel: 3,
            side: CellSide::Below,
        };
        assert!(move_cell(&mut spec, 1, below));
        assert_eq!(spec.frame_heights, [50.0, 60.0, 50.0]);
        // And from the other row: C (row 1) under A (row 0).
        let mut spec = sized(
            &[(0, 0), (0, 1), (1, 0), (1, 1)],
            &[100.0, 200.0],
            &[50.0, 60.0],
        );
        let below = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Below,
        };
        assert!(move_cell(&mut spec, 3, below));
        assert_eq!(spec.frame_heights, [50.0, 60.0, 60.0]);
    }

    /// #512: into an empty cell of an existing column the graph keeps that
    /// column's width: the grid adds no constraint, no size is inserted.
    /// Witness: always giving the moved width to the column.
    #[test]
    fn a_graph_moved_into_a_hole_of_an_existing_column_takes_that_column_width() {
        let mut spec = sized(&[(0, 0), (0, 1), (1, 0)], &[125.0, 69.0], &[50.0, 60.0]);
        assert!(move_cell(&mut spec, 2, cell_of(1, 1)));
        assert_eq!(grid(&spec), [(0, 0, false), (0, 1, false), (1, 1, false)]);
        assert_eq!(spec.frame_widths, [125.0, 69.0]);
    }

    /// #512: inserting a NEW graph keeps the reference's size.
    /// Witness: sizing from another column.
    #[test]
    fn insert_cell_still_takes_the_reference_column_width() {
        let mut spec = sized(&[(0, 0), (0, 1)], &[125.0, 69.0], &[50.0]);
        assert_eq!(insert_cell(&mut spec, 1, CellSide::Right), Some(2));
        assert_eq!(spec.frame_widths, [125.0, 69.0, 69.0]);
    }

    #[test]
    fn moving_beside_a_cell_on_the_far_side_of_the_graph_shifts_it_too() {
        // [A B C] -> B goes under C: [A C; . B] with the columns closed.
        let mut spec = sized(&[(0, 0), (0, 1), (0, 2)], &[1.0e2, 2.0e2, 3.0e2], &[50.0]);
        let target = MoveTarget::Beside {
            panel: 2,
            side: CellSide::Below,
        };
        assert!(move_cell(&mut spec, 1, target));
        assert_eq!(grid(&spec), [(0, 0, false), (1, 1, false), (0, 1, false)]);
        assert_eq!(spec.frame_widths, [100.0, 300.0]);
        assert_eq!(spec.frame_heights, [50.0, 50.0]);
    }

    #[test]
    fn a_move_that_changes_nothing_or_cannot_be_done_leaves_the_spec_alone() {
        let mut spec = sized(&[(0, 0), (0, 1)], &[100.0, 200.0], &[50.0]);
        let before = spec.clone();
        assert!(!move_cell(&mut spec, 0, cell_of(0, 0)), "own cell");
        assert!(!move_cell(&mut spec, 9, cell_of(0, 1)), "no such layer");
        assert!(!move_cell(&mut spec, 0, cell_of(5, 5)), "outside the grid");
        let beside_self = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Right,
        };
        assert!(!move_cell(&mut spec, 0, beside_self), "beside itself");
        // [A; B] with B below A already: the move gives the same grid.
        let mut stacked = sized(&[(0, 0), (1, 0)], &[100.0], &[50.0, 60.0]);
        let again = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Below,
        };
        let stacked_before = stacked.clone();
        assert!(!move_cell(&mut stacked, 1, again), "identical result");
        assert_eq!(stacked, stacked_before);
        assert_eq!(spec, before);
        let mut full = spec_of(&[(0, 0), (0, MAX_GRID_CELLS - 1)]);
        let full_before = full.clone();
        let beside = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Right,
        };
        assert!(!move_cell(&mut full, 1, beside), "cap");
        assert_eq!(full, full_before);
    }

    #[test]
    fn a_free_figure_cannot_be_moved_by_cell() {
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        spec.layer_placement = LayerPlacement::Free;
        let before = spec.clone();
        assert!(!move_cell(&mut spec, 0, cell_of(0, 1)));
        assert_eq!(spec, before);
    }

    #[test]
    fn moving_in_a_legacy_graph_keeps_the_sizes_unstored() {
        let mut spec = spec_of(&[(0, 0), (0, 1)]);
        let target = MoveTarget::Beside {
            panel: 0,
            side: CellSide::Below,
        };
        assert!(move_cell(&mut spec, 1, target));
        assert_eq!(grid(&spec), [(0, 0, false), (1, 0, false)]);
        assert!(spec.frame_widths.is_empty() && spec.frame_heights.is_empty());
    }

    #[test]
    fn set_frame_size_clamps_and_touches_one_entry() {
        let mut spec = sized(&[(0, 0), (0, 1)], &[300.0, 200.0], &[250.0]);
        assert!(set_frame_size(&mut spec, FrameAxis::Column, 1, 123.5));
        assert_eq!(spec.frame_widths, [300.0, 123.5]);
        assert!(set_frame_size(&mut spec, FrameAxis::Row, 0, 1e9));
        assert_eq!(spec.frame_heights, [stokesforge_plot::MAX_FRAME_SIZE]);
        assert!(set_frame_size(&mut spec, FrameAxis::Row, 0, 1.0));
        assert_eq!(spec.frame_heights, [stokesforge_plot::MIN_FRAME_SIZE]);
    }

    #[test]
    fn set_frame_size_refuses_a_legacy_graph_a_bad_index_and_a_bad_size() {
        let mut legacy = spec_of(&[(0, 0)]);
        assert!(!set_frame_size(&mut legacy, FrameAxis::Column, 0, 300.0));
        let mut spec = sized(&[(0, 0)], &[300.0], &[250.0]);
        let before = spec.clone();
        assert!(!set_frame_size(&mut spec, FrameAxis::Column, 1, 300.0));
        assert!(!set_frame_size(&mut spec, FrameAxis::Row, 0, f64::NAN));
        assert_eq!(spec, before);
    }

    #[test]
    fn figure_offsets_are_clamped_cleared_and_refuse_nan_negative_and_legacy() {
        let mut spec = sized(&[(0, 0)], &[300.0], &[250.0]);
        assert!(set_figure_offset(
            &mut spec,
            FigureOffset::Left,
            Some(150.0)
        ));
        assert!(set_figure_offset(&mut spec, FigureOffset::Top, Some(1e9)));
        assert_eq!(spec.figure_left, Some(150.0));
        assert_eq!(spec.figure_top, Some(stokesforge_plot::MAX_FRAME_SIZE));
        assert!(set_figure_offset(&mut spec, FigureOffset::Left, None));
        assert_eq!(spec.figure_left, None);
        let before = spec.clone();
        for bad in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(!set_figure_offset(&mut spec, FigureOffset::Left, Some(bad)));
        }
        assert_eq!(spec, before);
        let mut legacy = spec_of(&[(0, 0)]);
        assert!(!set_figure_offset(
            &mut legacy,
            FigureOffset::Top,
            Some(10.0)
        ));
        assert!(!set_fixed_figure(&mut legacy, true));
        assert!(!legacy.fixed_figure && legacy.figure_top.is_none());
        assert!(set_fixed_figure(&mut spec, true) && spec.fixed_figure);
    }
}

#[cfg(test)]
mod free_placement_tests {
    use super::*;
    use stokesforge_plot::Panels;

    fn cell(row: usize, column: usize, frame: (f64, f64, f64, f64)) -> PanelSpec {
        PanelSpec {
            free_frame: Some(FreeFrame {
                left: frame.0,
                top: frame.1,
                width: frame.2,
                height: frame.3,
                stack: 0,
            }),
            ..PanelSpec::at(row, column)
        }
    }

    fn free(panels: Vec<PanelSpec>) -> PlotSpec {
        PlotSpec {
            layer_placement: LayerPlacement::Free,
            ..PlotSpec::empty("free").with_panels(Panels::new(panels))
        }
    }

    fn identities(spec: &PlotSpec) -> Vec<(usize, usize)> {
        spec.panels.iter().map(|p| (p.row, p.column)).collect()
    }

    fn three() -> PlotSpec {
        free(vec![
            cell(0, 0, (100.0, 50.0, 300.0, 200.0)),
            cell(0, 1, (500.0, 10.0, 200.0, 100.0)),
            cell(0, 2, (800.0, 120.0, 150.0, 300.0)),
        ])
    }

    fn frame(spec: &PlotSpec, panel: usize) -> FreeFrame {
        spec.panels[panel].sanitized_free_frame()
    }

    /// Align puts the others on the reference's edge or center and touches
    /// nothing else. Witness: Bottom written with `top`, or Top and Bottom
    /// swapped.
    #[test]
    fn align_lines_the_frames_up_on_the_reference() {
        let reference = frame(&three(), 0);
        for (edge, check) in [
            (AlignEdge::Bottom, 0),
            (AlignEdge::Top, 1),
            (AlignEdge::VCenter, 2),
            (AlignEdge::Left, 3),
            (AlignEdge::Right, 4),
            (AlignEdge::HCenter, 5),
        ] {
            let mut spec = three();
            assert!(align_layers(&mut spec, &[0, 1, 2], edge));
            assert_eq!(frame(&spec, 0), reference, "the reference stays");
            for panel in [1, 2] {
                let (before, after) = (frame(&three(), panel), frame(&spec, panel));
                assert_eq!((after.width, after.height), (before.width, before.height));
                assert_eq!(after.stack, before.stack);
                let key = |f: FreeFrame| match check {
                    0 => f.top + f.height,
                    1 => f.top,
                    2 => f.top + f.height / 2.0,
                    3 => f.left,
                    4 => f.left + f.width,
                    _ => f.left + f.width / 2.0,
                };
                assert_eq!(key(after), key(reference), "{edge:?} panel {panel}");
                // The other coordinate is kept.
                if check <= 2 {
                    assert_eq!(after.left, before.left);
                } else {
                    assert_eq!(after.top, before.top);
                }
            }
        }
    }

    /// Same Width gives the reference's width and keeps left and top.
    /// Witness: assigning the height.
    #[test]
    fn match_size_takes_the_reference_dimension_only() {
        let mut spec = three();
        assert!(match_layer_size(&mut spec, &[0, 1, 2], Dimension::Width));
        for panel in [1, 2] {
            let (before, after) = (frame(&three(), panel), frame(&spec, panel));
            assert_eq!(after.width, 300.0);
            assert_eq!(after.height, before.height);
            assert_eq!((after.left, after.top), (before.left, before.top));
        }
        let mut spec = three();
        assert!(match_layer_size(&mut spec, &[0, 1], Dimension::Height));
        assert_eq!(frame(&spec, 1).height, 200.0);
        assert_eq!(frame(&spec, 1).width, 200.0);
        assert_eq!(frame(&spec, 2), frame(&three(), 2), "not selected");
    }

    /// On the grid, or for a missing layer, nothing changes. Witness: the
    /// Free guard removed.
    #[test]
    fn arranging_is_refused_on_the_grid_and_for_a_missing_layer() {
        let mut grid = three();
        grid.layer_placement = LayerPlacement::Grid;
        let before = grid.clone();
        assert!(!align_layers(&mut grid, &[0, 1], AlignEdge::Left));
        assert!(!match_layer_size(&mut grid, &[0, 1], Dimension::Width));
        assert_eq!(grid, before);
        let mut spec = three();
        let before = spec.clone();
        assert!(!align_layers(&mut spec, &[0, 9], AlignEdge::Left));
        assert!(!match_layer_size(&mut spec, &[0, 9], Dimension::Width));
        assert_eq!(spec, before);
    }

    /// An overlay of the reference counts as the reference: one cell, so every
    /// cell is targeted, active first. Witness: returning the selection as given.
    #[test]
    fn targets_collapse_overlays_and_fall_back_to_all_cells() {
        let mut spec = three();
        let mut overlay = PanelSpec::at(0, 1);
        overlay.overlay = Some(Default::default());
        spec.panels.push(overlay);
        // Panel 3 is an overlay of the cell of panel 1.
        assert_eq!(arrange_targets(&spec, 1, &[3]), [1, 0, 2]);
        assert_eq!(arrange_targets(&spec, 2, &[]), [2, 0, 1]);
        // Several distinct cells: the selection, reference first, no duplicates.
        assert_eq!(arrange_targets(&spec, 2, &[0, 3, 0]), [2, 0, 1]);
        assert_eq!(arrange_targets(&spec, 1, &[2]), [1, 2]);
    }

    /// A overlaps B, B overlaps C, A does not meet C: one row. Witness: a
    /// grouping that only compares with the first member makes two rows.
    #[test]
    fn rows_are_grouped_transitively() {
        let mut spec = free(vec![
            cell(0, 0, (0.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (200.0, 80.0, 100.0, 100.0)),
            cell(0, 2, (400.0, 170.0, 100.0, 100.0)),
        ]);
        assert!(set_grid_placement(&mut spec));
        assert_eq!(identities(&spec), [(0, 0), (0, 1), (0, 2)]);
        assert_eq!(spec.layer_placement, LayerPlacement::Grid);
    }

    /// Extents that only touch are two rows. Witness: `<=` instead of `<`.
    #[test]
    fn touching_vertical_extents_make_two_rows() {
        let mut spec = free(vec![
            cell(0, 0, (0.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (200.0, 100.0, 100.0, 50.0)),
        ]);
        assert!(set_grid_placement(&mut spec));
        assert_eq!(identities(&spec), [(0, 0), (1, 0)]);
    }

    /// Inside a row the columns run left to right, rows top to bottom,
    /// whatever the old identities were.
    #[test]
    fn a_row_is_ordered_by_left_and_rows_by_top() {
        let mut spec = free(vec![
            cell(0, 0, (300.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (0.0, 20.0, 100.0, 100.0)),
            cell(0, 2, (50.0, 500.0, 100.0, 100.0)),
        ]);
        assert!(set_grid_placement(&mut spec));
        assert_eq!(identities(&spec), [(0, 1), (0, 0), (1, 0)]);
    }

    /// C4: each column takes its widest frame, each row its tallest.
    /// Witness: `min` instead of `max`.
    #[test]
    fn the_grid_takes_the_largest_frame_of_each_column_and_row() {
        let mut spec = free(vec![
            cell(0, 0, (0.0, 0.0, 100.0, 80.0)),
            cell(0, 1, (200.0, 10.0, 150.0, 120.0)),
            cell(1, 0, (0.0, 400.0, 180.0, 60.0)),
        ]);
        assert!(set_grid_placement(&mut spec));
        assert_eq!(spec.frame_widths, vec![180.0, 150.0]);
        assert_eq!(spec.frame_heights, vec![120.0, 60.0]);
        assert!(spec.panels.iter().all(|p| p.free_frame.is_none()));
    }

    /// #426: leaving Free placement drops the page.
    #[test]
    fn leaving_free_placement_clears_the_page() {
        let mut spec = free(vec![cell(0, 0, (0.0, 0.0, 100.0, 80.0))]);
        spec.free_page = Some(stokesforge_plot::FreePage {
            left: 0.0,
            top: 0.0,
            width: 300.0,
            height: 200.0,
        });
        assert!(set_grid_placement(&mut spec));
        assert_eq!(spec.free_page, None);
    }

    #[test]
    fn overlays_follow_the_old_identity_of_their_base() {
        let base_a = cell(0, 0, (300.0, 0.0, 100.0, 100.0));
        let base_b = cell(0, 1, (0.0, 0.0, 100.0, 100.0));
        let overlay = PanelSpec::overlay_on(&base_a, OverlaySpec::new(true, true));
        let mut spec = free(vec![base_a, overlay, base_b]);
        assert!(set_grid_placement(&mut spec));
        // B (left 0) is now column 0, A column 1; A's overlay goes with A.
        assert_eq!(identities(&spec), [(0, 1), (0, 1), (0, 0)]);
    }

    #[test]
    fn going_to_the_grid_needs_a_free_graph_and_a_bounded_grid() {
        let mut grid = PlotSpec::empty("grid");
        assert!(!set_grid_placement(&mut grid));
        // 17 rows, the first with 17 cells: 17 x 17 > 256.
        let mut panels: Vec<PanelSpec> = (0..17)
            .map(|i| cell(0, i, (i as f64 * 200.0, 0.0, 100.0, 100.0)))
            .collect();
        panels.extend((1..17).map(|i| cell(i, 0, (0.0, i as f64 * 200.0, 100.0, 100.0))));
        let mut spec = free(panels);
        let before = spec.clone();
        assert!(!set_grid_placement(&mut spec));
        assert_eq!(spec, before, "refused, unchanged");
    }

    #[test]
    fn free_placement_stores_frames_on_base_layers_only() {
        let base = PanelSpec::at(0, 0);
        let overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        let mut spec = PlotSpec::empty("g").with_panels(Panels::new(vec![base, overlay]));
        let frame = FreeFrame {
            left: -10.0,
            top: 5.0,
            width: 300.0,
            height: 200.0,
            stack: 0,
        };
        assert!(
            !set_free_placement(&mut spec, &[Some(frame)]),
            "wrong length"
        );
        assert_eq!(spec.layer_placement, LayerPlacement::Grid);
        assert!(set_free_placement(&mut spec, &[Some(frame), Some(frame)]));
        assert_eq!(spec.layer_placement, LayerPlacement::Free);
        assert_eq!(spec.panels[0].free_frame, Some(frame));
        assert_eq!(spec.panels[1].free_frame, None, "an overlay has none");
    }

    #[test]
    fn set_free_frame_on_an_overlay_writes_its_base() {
        let base = cell(0, 0, (0.0, 0.0, 300.0, 200.0));
        let overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        let mut spec = free(vec![base, overlay]);
        assert!(set_free_frame(&mut spec, 1, FreeField::Left, -50.0));
        assert_eq!(spec.panels[0].free_frame.map(|f| f.left), Some(-50.0));
        assert_eq!(spec.panels[1].free_frame, None);
        assert!(set_free_frame(&mut spec, 0, FreeField::Width, 1e300));
        assert_eq!(
            spec.panels[0].free_frame.map(|f| f.width),
            Some(stokesforge_plot::MAX_FRAME_SIZE)
        );
    }

    #[test]
    fn set_free_frame_refuses_the_grid_a_missing_layer_and_non_finite_values() {
        let mut grid = PlotSpec::empty("g");
        assert!(!set_free_frame(&mut grid, 0, FreeField::Left, 1.0));
        let mut spec = free(vec![cell(0, 0, (0.0, 0.0, 300.0, 200.0))]);
        let before = spec.clone();
        assert!(!set_free_frame(&mut spec, 5, FreeField::Left, 1.0));
        assert!(!set_free_frame(&mut spec, 0, FreeField::Top, f64::NAN));
        assert_eq!(spec, before);
    }

    fn stacked_three() -> PlotSpec {
        free(vec![
            cell(0, 0, (0.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (50.0, 0.0, 100.0, 100.0)),
            cell(0, 2, (100.0, 0.0, 100.0, 100.0)),
        ])
    }

    /// Witness: ties broken by descending index give [2, 1, 0].
    #[test]
    fn equal_stacking_keys_are_drawn_in_creation_order() {
        assert_eq!(stacked_three().free_draw_order(), [0, 1, 2]);
    }

    #[test]
    fn bring_to_front_and_send_to_back_reorder_without_renumbering() {
        let mut spec = stacked_three();
        assert!(bring_to_front(&mut spec, 0));
        assert_eq!(spec.free_draw_order(), [1, 2, 0]);
        assert!(is_in_front(&spec, 0) && !is_at_back(&spec, 0));
        assert!(!bring_to_front(&mut spec, 0), "already in front");
        assert!(send_to_back(&mut spec, 2));
        assert_eq!(spec.free_draw_order(), [2, 1, 0]);
        let keys: Vec<i32> = spec
            .panels
            .iter()
            .map(|p| p.free_frame.unwrap().stack)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, [0, 1, 2], "keys rewritten to 0..n, no overflow");
        assert_eq!(
            spec.panels
                .iter()
                .map(|p| (p.row, p.column))
                .collect::<Vec<_>>(),
            [(0, 0), (0, 1), (0, 2)],
            "layer numbers are kept"
        );
    }

    #[test]
    fn send_to_back_puts_the_cell_behind_the_others() {
        let mut spec = stacked_three();
        assert!(send_to_back(&mut spec, 2));
        assert_eq!(spec.free_draw_order(), [2, 0, 1]);
    }

    /// Witness: writing the key on the overlay instead of its base.
    #[test]
    fn an_overlay_acts_on_its_base_cell() {
        let mut spec = stacked_three();
        let overlay = PanelSpec::overlay_on(&spec.panels[0], OverlaySpec::new(true, true));
        let mut panels: Vec<PanelSpec> = spec.panels.iter().cloned().collect();
        panels.insert(1, overlay);
        spec.panels = Panels::new(panels);
        assert!(bring_to_front(&mut spec, 1));
        assert_eq!(spec.free_draw_order(), [2, 3, 0]);
        assert_eq!(spec.panels[1].free_frame, None, "an overlay has none");
        assert!(set_layer_background(&mut spec, 1, "#ff0000"));
        assert_eq!(spec.panels[0].layer_background, "#ff0000");
        assert_eq!(spec.panels[1].layer_background, "");
    }

    #[test]
    fn stacking_and_background_are_refused_on_the_grid() {
        let mut spec = PlotSpec::default();
        assert!(!bring_to_front(&mut spec, 0));
        assert!(!send_to_back(&mut spec, 0));
        assert!(!set_layer_background(&mut spec, 0, "#fff"));
    }

    /// Going back to the grid drops the stacking key and keeps the color.
    #[test]
    fn leaving_free_clears_the_stack_and_keeps_the_background() {
        let mut spec = stacked_three();
        assert!(bring_to_front(&mut spec, 0));
        assert!(set_layer_background(&mut spec, 0, "#ff0000"));
        assert!(set_grid_placement(&mut spec));
        assert!(spec.panels.iter().all(|p| p.free_frame.is_none()));
        assert_eq!(spec.panels[0].layer_background, "#ff0000");
    }

    /// In free placement a new cell only gets an unused identity: nothing
    /// shifts, no column width is stored.
    #[test]
    fn inserting_a_cell_in_free_placement_only_allocates_an_identity() {
        let mut spec = free(vec![
            cell(0, 0, (0.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (200.0, 0.0, 100.0, 100.0)),
        ]);
        let before: Vec<PanelSpec> = spec.panels.iter().cloned().collect();
        let at = insert_cell(&mut spec, 0, CellSide::Right).expect("inserted");
        assert_eq!(at, 2);
        assert_eq!((spec.panels[2].row, spec.panels[2].column), (0, 2));
        // The new cell is in front of the others (#398); its frame is the
        // fallback until the caller gives it one.
        let new_frame = spec.panels[2].free_frame.expect("a frame");
        assert_eq!(new_frame.stack, 1);
        assert_eq!(spec.free_draw_order(), [0, 1, 2]);
        assert_eq!(
            spec.panels.iter().take(2).cloned().collect::<Vec<_>>(),
            before
        );
        assert!(spec.frame_widths.is_empty());
        let below = insert_cell(&mut spec, 0, CellSide::Below).expect("inserted");
        assert_eq!((spec.panels[below].row, spec.panels[below].column), (1, 0));
    }

    /// Deleting a cell leaves the frames of the others alone.
    #[test]
    fn removing_a_cell_in_free_placement_keeps_the_other_frames() {
        let mut spec = free(vec![
            cell(0, 0, (-30.0, 0.0, 100.0, 100.0)),
            cell(0, 1, (200.0, 40.0, 120.0, 90.0)),
        ]);
        let kept = spec.panels[1].free_frame;
        assert!(remove_cell(&mut spec, 0));
        assert_eq!(spec.panels[0].free_frame, kept);
    }

    /// Layers that differ only by their free frame are the same layer.
    /// Witness: the `free_frame` line of `remap_between` removed.
    #[test]
    fn remap_between_ignores_the_free_frame() {
        let before = free(vec![cell(0, 0, (0.0, 0.0, 100.0, 100.0))]);
        let after = free(vec![cell(0, 0, (50.0, 20.0, 300.0, 200.0))]);
        assert_eq!(remap_between(&before, &after), vec![Some(0)]);
    }
}

#[cfg(test)]
mod y_side_tests {
    use super::*;
    use stokesforge_plot::{
        ColorBarSegment, ColorBarSpec, Panels, ReferenceLine, TextAnchor, TextFont,
    };

    fn curve(name: &str) -> SeriesSpec {
        let mut series = SeriesSpec::from_palette(NodeId::from_raw(1), 0);
        series.name = name.to_owned();
        series.line.color = format!("#00000{}", name.len());
        series.visible = false;
        series
    }

    fn spec(names: &[&str]) -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        panel.series = names.iter().map(|name| curve(name)).collect();
        PlotSpec::empty("T").with_panels(Panels::new(vec![panel]))
    }

    fn names(spec: &PlotSpec, layer: usize) -> Vec<&str> {
        spec.panels[layer]
            .series
            .iter()
            .map(|series| series.name.as_str())
            .collect()
    }

    #[test]
    fn a_curve_moves_right_into_a_layer_the_next_one_reuses_and_back() {
        let mut spec = spec(&["a", "bb", "ccc"]);
        let base_left = &mut spec.panels.get_mut(0).unwrap().left;
        base_left.label = "Base title".into();
        base_left.auto_range = false;
        (base_left.range_min, base_left.range_max) = (Some(1.0), Some(2.0));
        base_left.tick_color = "#ff0000".into();
        base_left.title_font = TextFont {
            size: Some(21.0),
            ..TextFont::default()
        };
        base_left.minor_ticks = false;
        base_left.reference_lines = vec![ReferenceLine::new(1.5)];
        let original = spec.clone();

        let moved = move_series_to_side(&mut spec, 0, 1, AxisTarget::NewRight);
        assert_eq!(moved, Some((1, 0)));
        assert!(is_right_axis_layer(&spec.panels[1]));
        assert_eq!(spec.panels[1].series[0], original.panels[0].series[1]);
        let right = &spec.panels[1].left;
        assert_eq!(right.tick_color, "#ff0000");
        assert_eq!(right.title_font, original.panels[0].left.title_font);
        assert!(!right.minor_ticks);
        assert!(right.label.is_empty() && right.auto_range && right.reference_lines.is_empty());
        assert_eq!(right.range_min, None);

        let layer = right_axis_layers(&spec, 0)[0];
        let moved = move_series_to_side(&mut spec, 0, 1, AxisTarget::Right(layer));
        assert_eq!(moved, Some((1, 1)));
        assert_eq!(spec.panels.len(), 2, "reused");
        assert_eq!(names(&spec, 0), ["a"]);
        assert_eq!(names(&spec, 1), ["bb", "ccc"]);

        assert_eq!(
            move_series_to_side(&mut spec, 1, 0, AxisTarget::Left),
            Some((0, 1))
        );
        assert_eq!(names(&spec, 0), ["a", "bb"]);
        assert_eq!(names(&spec, 1), ["ccc"]);
        assert_eq!(spec.panels[0].series[1], original.panels[0].series[1]);
    }

    #[test]
    fn the_emptied_right_layer_stays() {
        let mut spec = spec(&["a"]);
        move_series_to_side(&mut spec, 0, 0, AxisTarget::NewRight).unwrap();
        let layer = &mut spec.panels.get_mut(1).unwrap().left;
        layer.label = "Right".into();
        layer.auto_range = false;
        (layer.range_min, layer.range_max) = (Some(0.0), Some(5.0));
        let axis = layer.clone();
        move_series_to_side(&mut spec, 1, 0, AxisTarget::Left).unwrap();
        assert_eq!(spec.panels.len(), 2);
        assert_eq!(spec.panels[1].left, axis);
    }

    #[test]
    fn a_grouped_curve_leaves_its_group() {
        let mut spec = spec(&[]);
        let panel = spec.panels.get_mut(0).unwrap();
        panel.push_series_batch(vec![curve("a"), curve("bb"), curve("ccc")]);
        panel.group_names.insert(1, "Trio".into());
        let moved = move_series_to_side(&mut spec, 0, 1, AxisTarget::NewRight);
        assert_eq!(moved, Some((1, 0)));
        assert_eq!(names(&spec, 0), ["a", "ccc"]);
        assert_eq!(spec.panels[0].group_members(1), [0, 1]);
        assert_eq!(spec.panels[1].series[0].group, None);
        assert_eq!(spec.panels[1].series[0].name, "bb");
    }

    #[test]
    fn a_group_moves_with_its_name_gradient_and_segment() {
        let mut spec = spec(&["solo"]);
        let panel = spec.panels.get_mut(0).unwrap();
        panel.push_series_batch(vec![curve("a"), curve("bb")]);
        panel.group_names.insert(1, "Pair".into());
        panel.group_gradients.insert(1, vec!["#000000".into()]);
        let mut segment = ColorBarSegment::new(1);
        segment.label = "K".into();
        panel.color_bar = Some(ColorBarSpec {
            segments: vec![segment],
            ..ColorBarSpec::default()
        });
        let colors: Vec<_> = panel.series[1..].iter().map(|s| s.line.clone()).collect();

        let moved = move_group_to_side(&mut spec, 0, 1, AxisTarget::NewRight);
        assert_eq!(moved, Some((1, 1)));
        let right = &spec.panels[1];
        assert_eq!(names(&spec, 0), ["solo"]);
        assert_eq!(names(&spec, 1), ["a", "bb"]);
        assert_eq!(right.group_members(1), [0, 1]);
        assert_eq!(right.group_label(1), Some("Pair"));
        assert_eq!(
            right.group_gradient(1),
            Some(["#000000".to_string()].as_slice())
        );
        let bar = right.color_bar.as_ref().unwrap();
        assert_eq!(bar.segment_of(1).unwrap().label, "K");
        assert_eq!(
            right
                .series
                .iter()
                .map(|s| s.line.clone())
                .collect::<Vec<_>>(),
            colors
        );
        assert!(spec.panels[0].group_names.is_empty());
        assert!(spec.panels[0].color_bar.is_none());

        let back = move_group_to_side(&mut spec, 1, 1, AxisTarget::Left);
        assert_eq!(back, Some((0, 1)));
        assert_eq!(names(&spec, 0), ["solo", "a", "bb"]);
        assert_eq!(spec.panels[0].group_label(1), Some("Pair"));
        assert!(spec.panels[0]
            .color_bar
            .as_ref()
            .unwrap()
            .segment_of(1)
            .is_some());
    }

    #[test]
    fn a_copied_colour_bar_is_not_drawn_on_the_one_that_stays() {
        let mut spec = spec(&[]);
        let panel = spec.panels.get_mut(0).unwrap();
        panel.push_series_batch(vec![curve("a"), curve("bb")]);
        panel.push_series_batch(vec![curve("c"), curve("dd")]);
        let anchor = Some(TextAnchor::new(1.0, 2.0));
        panel.color_bar = Some(ColorBarSpec {
            segments: vec![ColorBarSegment::new(1), ColorBarSegment::new(2)],
            anchor,
            ..ColorBarSpec::default()
        });

        move_group_to_side(&mut spec, 0, 1, AxisTarget::NewRight).unwrap();
        let bar = |p: usize| spec.panels[p].color_bar.as_ref().unwrap();
        assert_eq!(bar(0).anchor, anchor);
        assert_eq!(bar(1).anchor, None);
    }

    #[test]
    fn a_full_cell_refuses_a_new_right_layer_and_a_layer_with_its_own_x_never_moves() {
        let mut spec = spec(&["a"]);
        for count in 0..MAX_OVERLAYS {
            assert!(!overlays_full(&spec, 0), "{count} layers");
            push_overlay(&mut spec, 0, OverlaySpec::TOP_X).unwrap();
        }
        assert_eq!(MAX_OVERLAYS, 4);
        assert!(overlays_full(&spec, 0));
        let before = spec.clone();
        assert_eq!(
            move_series_to_side(&mut spec, 0, 0, AxisTarget::NewRight),
            None
        );
        spec.panels.get_mut(1).unwrap().series.push(curve("top"));
        assert_eq!(move_series_to_side(&mut spec, 1, 0, AxisTarget::Left), None);
        spec.panels.get_mut(1).unwrap().series.clear();
        assert_eq!(spec, before);
    }

    /// The closed frame reads the same before and after the move, although the
    /// right mirror gives way to the layer's axis.
    #[test]
    fn a_right_axis_layer_keeps_the_frame_closed() {
        let mut spec = spec(&["a", "bb"]);
        set_frame_closed(&mut spec, 0, true);
        assert!(frame_closed(&spec, 0));
        move_series_to_side(&mut spec, 0, 1, AxisTarget::NewRight).unwrap();
        spec.panels.get_mut(0).unwrap().right.mirror = false;
        assert!(frame_closed(&spec, 0));
        set_frame_closed(&mut spec, 0, false);
        assert!(!frame_closed(&spec, 0));
        set_frame_closed(&mut spec, 0, true);
        assert!(frame_closed(&spec, 0));
        assert!(
            !spec.panels[0].right.mirror,
            "the layer holds the right side"
        );
        assert!(spec.panels[0].top.mirror);
    }
}
