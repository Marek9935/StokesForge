//! Native plotting from pyst: explicit option conversion, then commands.
//!
//! No engine here: the script produces the same PlotSpec as the interface.
//! Empty series names stay automatic: the shared rendering reads them as
//! literal text, without interpreting a column's markup. Titles and labels
//! explicitly given, on the other hand, are Typst markup.
//! Without a `title` option, a new graph stays untitled (#103); adding a
//! series to an existing graph keeps its title.
//! The first cell is extended without rewriting the others or its settings:
//! its ordinary layer, or its right Y axis layer with `axis="right"` (#769).
//! Several `y` columns at once (#196) form a group, like the series added
//! together from the interface (`push_series_batch`).

use stokesforge_commands::Command;
use stokesforge_core::{compose, NodeId, NodeKind};
use stokesforge_plot::{
    AxisScale, AxisSpec, LineStyle, PlotSpec, ScaleDomain, SeriesSpec, SymbolShape,
};
use stokesforge_session::Snapshot;

use crate::bridge::{self, HostError, Side};
use crate::context::ScriptContext;

pub(crate) type Target = (NodeId, u64);

/// Rust data only: it crosses Python::detach, never a Python object.
/// The `color=` option: a string (`scalar`, valid for all the series of the
/// batch) or a list with one color per series.
pub(crate) struct ColorOption {
    pub(crate) list: Vec<String>,
    pub(crate) scalar: bool,
}

/// One `plot` call, decoded by the JSON decoder of the runner (`host/ops/graphs.rs`).
pub(crate) struct Request {
    pub(crate) references: Vec<Target>,
    /// One series per entry: y column, own (or shared) x column and name.
    pub(crate) members: Vec<Member>,
    pub(crate) group_name: Option<String>,
    pub(crate) graph: Option<Target>,
    pub(crate) parent: Option<Target>,
    pub(crate) name: Option<String>,
    pub(crate) series: SeriesSpec,
    /// `axis=`: the right one draws in the right Y axis layer of the cell.
    pub(crate) side: Side,
    /// `x_error=` / `y_error=` given (a handle, or `None` to go without):
    /// the pairing by role (#360) then does not apply to that error.
    pub(crate) explicit_errors: [bool; 2],
    /// One color per series (list) or one for all (string), #207.
    pub(crate) color: Option<ColorOption>,
    pub(crate) title: Option<String>,
    pub(crate) x_title: Option<String>,
    pub(crate) y_title: Option<String>,
    pub(crate) x_scale: Option<AxisScale>,
    pub(crate) y_scale: Option<AxisScale>,
    /// `x_scale_offset` / `y_scale_offset`: the offset of an Offset Reciprocal axis.
    pub(crate) x_scale_offset: Option<f64>,
    pub(crate) y_scale_offset: Option<f64>,
    pub(crate) x_bounds: (Option<f64>, Option<f64>),
    pub(crate) y_bounds: (Option<f64>, Option<f64>),
}

/// The columns of one series of the batch; empty `label` = automatic name.
pub(crate) struct Member {
    pub(crate) y: NodeId,
    pub(crate) x: Option<NodeId>,
    pub(crate) label: String,
}

/// The options `plot` accepts (`**options`), in one place: the error message
/// for an unknown option and the surface test (`tests/frozen_api.rs`, #331)
/// start from this list. An option added to `plot`'s `match` goes in here
/// too, and in "Frozen API V1" (`docs/python-and-scripting.md`).
pub(crate) const PLOT_OPTIONS: &[&str] = &[
    "plot_type",
    "color",
    "line_style",
    "line_width",
    "symbol",
    "symbol_size",
    "label",
    "group_name",
    "title",
    "x_title",
    "y_title",
    "x_scale",
    "y_scale",
    "x_scale_offset",
    "y_scale_offset",
    "x_from",
    "x_to",
    "y_from",
    "y_to",
    "axis",
    "x_error",
    "y_error",
    "histogram_bins",
    "symbol_every",
];

pub(crate) fn line_style_from(name: &str) -> Result<LineStyle, HostError> {
    Ok(match name {
        "none" => LineStyle::None,
        "solid" => LineStyle::Solid,
        "dash" => LineStyle::Dash,
        "dot" => LineStyle::Dot,
        "dash_dot" => LineStyle::DashDot,
        _ => {
            return Err(HostError::InvalidValue(
                "unknown line_style: use none, solid, dash, dot or dash_dot".into(),
            ))
        }
    })
}

pub(crate) fn symbol_from(name: &str) -> Result<SymbolShape, HostError> {
    Ok(match name {
        "none" => SymbolShape::None,
        "circle" => SymbolShape::Circle,
        "square" => SymbolShape::Square,
        "triangle" => SymbolShape::Triangle,
        "diamond" => SymbolShape::Diamond,
        "plus" => SymbolShape::Plus,
        "cross" => SymbolShape::Cross,
        _ => {
            return Err(HostError::InvalidValue(
                "unknown symbol: use none, circle, square, triangle, diamond, plus or cross".into(),
            ))
        }
    })
}

/// The `from ... to` bounds of an axis: both or neither, different; `from >
/// to` is allowed and draws the axis reversed.
pub(crate) fn axis_range(
    axis: &str,
    (from, to): (Option<f64>, Option<f64>),
) -> Result<Option<(f64, f64)>, HostError> {
    match (from, to) {
        (None, None) => Ok(None),
        (Some(from), Some(to)) if from != to => Ok(Some((from, to))),
        (Some(_), Some(_)) => Err(HostError::InvalidValue(format!(
            "{axis}_from and {axis}_to must differ"
        ))),
        _ => Err(HostError::InvalidValue(format!(
            "{axis}_from and {axis}_to must be given together"
        ))),
    }
}

pub(crate) fn update_axis(
    axis: &mut AxisSpec,
    title: &Option<String>,
    scale: Option<AxisScale>,
    offset: Option<f64>,
    range: Option<(f64, f64)>,
) -> Result<(), HostError> {
    if let Some(title) = title {
        axis.label.clone_from(title);
    }
    if let Some(scale) = scale {
        axis.scale = scale;
    }
    if let Some(offset) = offset {
        axis.scale_offset = offset;
    }
    // A scale picked over a frozen range it cannot show: back to Auto, as in
    // Graph Properties (#656); a range given in the same call is checked below.
    if scale.is_some() && range.is_none() {
        let transform = axis.transform();
        if axis.has_explicit_range()
            && axis
                .range_min
                .zip(axis.range_max)
                .is_some_and(|bounds| !transform.accepts_range(bounds))
        {
            axis.auto_range = true;
        }
    }
    if let Some((min, max)) = range {
        axis.auto_range = false;
        axis.range_min = Some(min);
        axis.range_max = Some(max);
    }
    if axis.has_explicit_range()
        && axis
            .range_min
            .zip(axis.range_max)
            .is_some_and(|bounds| !axis.transform().accepts_range(bounds))
    {
        return Err(HostError::InvalidValue(
            match axis.scale.domain() {
                ScaleDomain::Positive => "logarithmic axis bounds must be positive",
                ScaleDomain::NonZero => {
                    "reciprocal axis bounds must be on one side of 0, and not 0"
                }
                ScaleDomain::ShiftedNonZero => {
                    "offset reciprocal axis bounds must be on one side of -offset"
                }
                ScaleDomain::Fraction => {
                    "probability, probit and logit axis bounds must be between 0 and 1"
                }
                ScaleDomain::All => "axis bounds are not valid on this scale",
            }
            .into(),
        ));
    }
    // The direction is read from the order of the bounds (#344): `x_inverted=True` on
    // (1, 5) gives (5, 1), `x_from=5, x_to=1` gives a reversed axis. The `pyst`
    // surface (`x_inverted`, `x_auto_range`) does not change.
    *axis = axis.orient();
    Ok(())
}

/// Builds from one snapshot, both BEFORE and AFTER the exclusive reservation.
fn build_spec(
    snapshot: &Snapshot,
    request: &Request,
    parent: Target,
) -> Result<PlotSpec, HostError> {
    for &(id, epoch) in &request.references {
        let node = bridge::checked_node(snapshot, id, epoch)?;
        if node.as_column().is_none() {
            return Err(HostError::InvalidValue(
                "plot expects column handles".into(),
            ));
        }
    }
    let mut spec = if let Some((id, epoch)) = request.graph {
        let node = bridge::checked_node(snapshot, id, epoch)?;
        match node.kind() {
            NodeKind::Graph { spec, .. } => spec.clone(),
            _ => {
                return Err(HostError::InvalidValue(
                    "graph must be a graph handle".into(),
                ))
            }
        }
    } else {
        let node = bridge::checked_node(snapshot, parent.0, parent.1)?;
        if !node.kind().is_folder() {
            return Err(HostError::InvalidValue(
                "parent must be a folder handle".into(),
            ));
        }
        // A new graph has no legend frame (#507, D6), like the application's.
        let mut fresh = PlotSpec::default();
        for panel in fresh.panels.iter_mut() {
            panel.legend.frame = false;
        }
        fresh
    };
    if let Some(title) = &request.title {
        spec.title.clone_from(title);
    }
    let cell = spec
        .panels
        .first()
        .map(|panel| (panel.row, panel.column))
        .ok_or_else(|| HostError::InvalidValue("graph has no panel".into()))?;
    let layer = bridge::layer_or_new(&mut spec, cell, request.side)?;
    let base = compose::overlay_base(&spec, layer);
    // The palette rank counts every curve of the cell (#769), so the first
    // curve on the right does not take the colour of the first on the left.
    let drawn: usize = spec
        .panels
        .iter()
        .filter(|panel| (panel.row, panel.column) == cell)
        .map(|panel| panel.series.len())
        .sum();
    let batch: Vec<SeriesSpec> = request
        .members
        .iter()
        .enumerate()
        .map(|(rank, member)| {
            let mut series = request.series.clone();
            series.y = member.y;
            // An explicit `x=` wins; otherwise the nearest X column to the
            // left by role, like the window, and the row number if the
            // sheet has none (`compose::x_for`, #257).
            series.x = member
                .x
                .or_else(|| compose::x_for(&snapshot.tree, member.y));
            // Error columns: the first X Error / Y Error to the right of the
            // y, unless `x_error=` / `y_error=` said otherwise (#360).
            let (paired_x, paired_y) = compose::errors_for(&snapshot.tree, member.y);
            if !request.explicit_errors[0] {
                series.x_error = paired_x;
            }
            if !request.explicit_errors[1] {
                series.y_error = paired_y;
            }
            series.name.clone_from(&member.label);
            // Without `color=`, the palette color of the series' rank in the
            // cell (`SeriesSpec::from_palette`, line and markers).
            let palette = SeriesSpec::from_palette(member.y, drawn + rank);
            let chosen =
                request
                    .color
                    .as_ref()
                    .map(|c| if c.scalar { &c.list[0] } else { &c.list[rank] });
            match chosen {
                Some(color) => {
                    series.line.color.clone_from(color);
                    series.symbol.color.clone_from(color);
                    series.color_source = stokesforge_plot::CurveColorSource::Picked;
                }
                None => {
                    series.line.color = palette.line.color;
                    series.symbol.color = palette.symbol.color;
                }
            }
            series
        })
        .collect();
    let no_layer = || HostError::InvalidValue("graph has no panel".into());
    update_axis(
        &mut spec.panels.get_mut(base).ok_or_else(no_layer)?.bottom,
        &request.x_title,
        request.x_scale,
        request.x_scale_offset,
        axis_range("x", request.x_bounds)?,
    )?;
    let panel = spec.panels.get_mut(layer).ok_or_else(no_layer)?;
    update_axis(
        &mut panel.left,
        &request.y_title,
        request.y_scale,
        request.y_scale_offset,
        axis_range("y", request.y_bounds)?,
    )?;
    let first = panel.series.len();
    panel.push_series_batch(batch);
    if let Some(name) = &request.group_name {
        if let Some(group) = panel.series[first].group {
            panel.rename_group(group, name);
        }
    }
    if request.graph.is_none() {
        // A new graph titles its axes from the columns, like the
        // application's (#506); a title given to `plot()` (even empty) wins.
        let filled =
            stokesforge_core::resolve::with_default_axis_titles(&snapshot.tree, spec.clone());
        if request.x_title.is_none() {
            if let (Some(from), Some(to)) = (filled.panels.get(base), spec.panels.get_mut(base)) {
                to.bottom.label.clone_from(&from.bottom.label);
            }
        }
        if request.y_title.is_none() {
            if let (Some(from), Some(to)) = (filled.panels.get(layer), spec.panels.get_mut(layer)) {
                to.left.label.clone_from(&from.left.label);
            }
        }
    }
    Ok(spec)
}

pub(crate) fn plot_native(context: &ScriptContext, request: Request) -> Result<Target, HostError> {
    let session = context.session();
    let snapshot = session.snapshot().map_err(HostError::from_session)?;
    let parent = request
        .parent
        .unwrap_or((snapshot.tree.root(), snapshot.epoch));
    let mut spec = build_spec(&snapshot, &request, parent)?;
    if context.begin_write()? {
        let snapshot = session.snapshot().map_err(HostError::from_session)?;
        spec = build_spec(&snapshot, &request, parent)?;
    }
    if let Some((graph, epoch)) = request.graph {
        if let Some(warning) = bridge::set_graph_spec(session, graph, spec)? {
            context.warn(warning);
        }
        Ok((graph, epoch))
    } else {
        bridge::fix_frames(&snapshot.tree, None, &mut spec);
        bridge::freeze_ranges(&snapshot.tree, &mut spec);
        if let Some(warning) = bridge::hidden_warning(&snapshot.tree, None, &spec) {
            context.warn(warning);
        }
        let id = bridge::add_created_node(
            session,
            parent.0,
            Command::AddGraph {
                parent: parent.0,
                name: request.name,
                spec,
            },
        )?;
        Ok((id, parent.1))
    }
}
