//! Series groups from pyst (#196): reading, creating, changing.
//!
//! No rule here: everything goes through the `PanelSpec` gestures that the
//! interface also uses (`group_series`, `set_series_group`, `rename_group`,
//! `dissolve_group`, `remove_group`, `apply_group_gradient`), and the write is
//! a `SetPlotSpec` in the script's undoable group. The targeted layer is the
//! ordinary layer of the cell `panel=(row, column)`, like `add_shape`.
//! Group numbers are those of the spec: stable as long as the group exists,
//! never reused while a name reserves them.

use stokesforge_core::NodeId;
use stokesforge_plot::{LineStyle, PanelSpec, SymbolShape, GRADIENT_PRESETS};
use stokesforge_session::Snapshot;

use crate::bridge::{self, HostError};
use crate::context::ScriptContext;

pub(crate) type Panel = (usize, usize);

/// Changes the graph's `panel` and returns what `edit` computes; a
/// gesture that does not change the spec writes nothing. `edit` runs on the
/// snapshot read before the write group's reservation, then again on the one
/// it freezes if it just opened the macro (#67).
pub(crate) fn edit_panel<T>(
    context: &ScriptContext,
    graph: NodeId,
    epoch: u64,
    panel: Panel,
    edit: impl Fn(&mut PanelSpec, &Snapshot) -> Result<T, HostError>,
) -> Result<T, HostError> {
    let prepare = |snapshot: &Snapshot| {
        let before = bridge::graph_spec(snapshot, graph, epoch)?;
        let mut spec = before.clone();
        let layer = bridge::base_layer_at(&spec, panel.0, panel.1).ok_or_else(|| {
            HostError::InvalidValue(format!(
                "the graph has no panel at row {}, column {}",
                panel.0, panel.1
            ))
        })?;
        let panel = spec
            .panels
            .get_mut(layer)
            .ok_or_else(|| HostError::InvalidValue("the graph has no such panel".to_owned()))?;
        let value = edit(panel, snapshot)?;
        // A gesture with no effect writes nothing: no empty history entry,
        // no macro opened for nothing.
        let changed = spec != before;
        Ok::<_, HostError>((spec, value, changed))
    };
    let session = context.session();
    let snapshot = session.snapshot().map_err(HostError::from_session)?;
    let (mut spec, mut value, mut changed) = prepare(&snapshot)?;
    if !changed {
        return Ok(value);
    }
    if context.begin_write()? {
        let snapshot = session.snapshot().map_err(HostError::from_session)?;
        (spec, value, changed) = prepare(&snapshot)?;
    }
    if changed {
        bridge::set_graph_spec(session, graph, spec)?;
    }
    Ok(value)
}

fn unknown_group(group: u32) -> HostError {
    HostError::InvalidValue(format!("the panel has no group {group}"))
}

/// One series of the panel, as `pyst.series` lists it.
pub(crate) struct SeriesRow {
    pub(crate) name: String,
    pub(crate) group: Option<u32>,
    pub(crate) color: String,
    pub(crate) visible: bool,
    pub(crate) y: NodeId,
}

/// One group of the panel, as `pyst.series_groups` lists it.
pub(crate) struct GroupRow {
    pub(crate) id: u32,
    pub(crate) name: Option<String>,
    pub(crate) members: Vec<usize>,
}

/// The panel's series, in drawing order, each with its group.
pub(crate) fn series_native(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    panel: Panel,
) -> Result<Vec<SeriesRow>, HostError> {
    let snapshot = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?;
    let spec = bridge::graph_spec(&snapshot, id, epoch)?;
    let layer = bridge::base_layer_at(&spec, panel.0, panel.1).ok_or_else(|| {
        HostError::InvalidValue(format!(
            "the graph has no panel at row {}, column {}",
            panel.0, panel.1
        ))
    })?;
    Ok(spec.panels[layer]
        .series
        .iter()
        .map(|s| SeriesRow {
            name: s.name.clone(),
            group: s.group,
            color: s.line.color.clone(),
            visible: s.visible,
            y: s.y,
        })
        .collect())
}

/// The panel's groups, in drawing order.
pub(crate) fn series_groups_native(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    panel: Panel,
) -> Result<Vec<GroupRow>, HostError> {
    let snapshot = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?;
    let spec = bridge::graph_spec(&snapshot, id, epoch)?;
    let layer = bridge::base_layer_at(&spec, panel.0, panel.1).ok_or_else(|| {
        HostError::InvalidValue(format!(
            "the graph has no panel at row {}, column {}",
            panel.0, panel.1
        ))
    })?;
    let panel = &spec.panels[layer];
    Ok(panel
        .group_ids()
        .into_iter()
        .map(|group| GroupRow {
            id: group,
            name: panel.group_label(group).map(str::to_owned),
            members: panel.group_members(group),
        })
        .collect())
}

/// Gathers the series `indices` into a new group and returns its number.
pub(crate) fn group_series_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    indices: &[usize],
    name: Option<&str>,
) -> Result<u32, HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        let group = panel.group_series(indices).ok_or_else(|| {
            HostError::InvalidValue(
                "indices must be distinct ranks of series of the panel".to_owned(),
            )
        })?;
        if let Some(name) = name {
            panel.rename_group(group, name);
        }
        Ok(group)
    })
}

/// Puts series `index` into `group`, or out of its group; returns its new rank.
pub(crate) fn set_series_group_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    index: usize,
    group: Option<u32>,
) -> Result<usize, HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        let Some(series) = panel.series.get(index) else {
            return Err(HostError::InvalidValue(format!("no series {index}")));
        };
        if let Some(group) = group {
            if !panel.group_ids().contains(&group) {
                return Err(unknown_group(group));
            }
        }
        if series.group == group {
            return Ok(index);
        }
        panel
            .set_series_group(index, group)
            .ok_or_else(|| HostError::InvalidValue(format!("series {index} cannot move")))
    })
}

/// Names the group; `""` makes the name automatic.
pub(crate) fn rename_group_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    group: u32,
    name: &str,
) -> Result<(), HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        if !panel.group_ids().contains(&group) {
            return Err(unknown_group(group));
        }
        panel.rename_group(group, name);
        Ok(())
    })
}

/// Dissolves the group: the series stay, with their style.
pub(crate) fn ungroup_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    group: u32,
) -> Result<(), HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        panel
            .dissolve_group(group)
            .then_some(())
            .ok_or_else(|| unknown_group(group))
    })
}

/// Removes the group **and its series**.
pub(crate) fn remove_group_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    group: u32,
) -> Result<(), HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        panel
            .remove_group(group)
            .then_some(())
            .ok_or_else(|| unknown_group(group))
    })
}

/// The options of `set_group_style`, read and checked.
pub(crate) struct GroupStyle {
    pub(crate) line_style: Option<LineStyle>,
    pub(crate) line_width: Option<f64>,
    pub(crate) symbol: Option<SymbolShape>,
    pub(crate) symbol_size: Option<f64>,
}

impl GroupStyle {
    /// Refuses a width or size that is not finite and positive.
    pub(crate) fn check(&self) -> Result<(), HostError> {
        for (name, value) in [
            ("line_width", self.line_width),
            ("symbol_size", self.symbol_size),
        ] {
            if value.is_some_and(|n| !n.is_finite() || n <= 0.0) {
                return Err(HostError::InvalidValue(format!(
                    "{name} must be finite and positive"
                )));
            }
        }
        Ok(())
    }
}

/// Common style: each given option is set on all the members.
pub(crate) fn set_group_style_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    group: u32,
    style: &GroupStyle,
) -> Result<(), HostError> {
    edit_panel(context, id, epoch, panel, |panel, _| {
        let members = panel.group_members(group);
        if members.is_empty() {
            return Err(unknown_group(group));
        }
        for index in members {
            let series = &mut panel.series[index];
            // A style given by a script is a choice: no theme gives it back.
            if style.line_style.is_some()
                || style.line_width.is_some()
                || style.symbol.is_some()
                || style.symbol_size.is_some()
            {
                series.color_source = stokesforge_plot::CurveColorSource::Picked;
            }
            if let Some(style) = style.line_style {
                series.line.style = style;
            }
            if let Some(width) = style.line_width {
                series.line.width = width;
            }
            if let Some(shape) = style.symbol {
                series.symbol.shape = shape;
            }
            if let Some(size) = style.symbol_size {
                series.symbol.size = size;
            }
        }
        Ok(())
    })
}

/// Spreads a color gradient over the group's members.
pub(crate) fn apply_gradient_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    group: u32,
    requested: &Gradient,
) -> Result<(), HostError> {
    edit_panel(context, id, epoch, panel, |panel, snapshot| {
        if !panel.group_ids().contains(&group) {
            return Err(unknown_group(group));
        }
        let stops = requested.stops(snapshot)?;
        // Retained too (#499): the color bar reads the group's gradient.
        panel.set_group_gradient(group, &stops);
        Ok(())
    })
}

/// A choice of a keyed enum (`ColorBarScale`, ...) from the key a script wrote;
/// a key outside `choices` is refused with the list of the accepted ones.
fn bar_choice<T: Clone + PartialEq>(
    what: &str,
    key: &str,
    choices: &[T],
    from_key: impl Fn(&str) -> T,
    key_of: impl Fn(&T) -> String,
) -> Result<T, HostError> {
    let value = from_key(key);
    if choices.contains(&value) {
        return Ok(value);
    }
    let accepted: Vec<String> = choices.iter().map(key_of).collect();
    Err(HostError::InvalidValue(format!(
        "unknown {what} \"{key}\": use {}",
        accepted.join(", ")
    )))
}

/// The `row_column` option of `color_bar`: not given keeps the column, `None`
/// clears it, a column sets it.
pub(crate) enum RowColumn {
    Keep,
    Clear,
    Set(NodeId),
}

/// The options of `color_bar`, as the surface read them.
pub(crate) struct ColorBarArgs {
    pub(crate) groups: Option<Vec<u32>>,
    pub(crate) value_from: Option<String>,
    pub(crate) row_column: RowColumn,
    pub(crate) chain: Option<bool>,
    pub(crate) scale: Option<String>,
    pub(crate) orientation: Option<String>,
    pub(crate) position: Option<String>,
    pub(crate) ticks: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) labels: Option<Vec<String>>,
    pub(crate) ranges: Option<Vec<(Option<f64>, Option<f64>)>>,
    pub(crate) length: Option<f64>,
    pub(crate) thickness: Option<f64>,
    pub(crate) visible: Option<bool>,
}

/// Sets the color bar of the panel (#499), the options being those of
/// `pyst.color_bar`. Every option is read and checked before anything is
/// written: a refused one changes nothing.
pub(crate) fn color_bar_native(
    context: &ScriptContext,
    (id, epoch): (NodeId, u64),
    panel: Panel,
    args: ColorBarArgs,
) -> Result<(), HostError> {
    let ColorBarArgs {
        groups,
        value_from,
        row_column,
        chain,
        scale,
        orientation,
        position,
        ticks,
        title,
        labels,
        ranges,
        length,
        thickness,
        visible,
    } = args;
    use stokesforge_plot::{
        ColorBarOrientation, ColorBarPosition, ColorBarScale, ColorBarSegment, ColorBarSpec,
        ColorBarTicks, ColorBarValue,
    };
    let row_column: Option<Option<NodeId>> = match row_column {
        RowColumn::Keep => None,
        RowColumn::Clear => Some(None),
        RowColumn::Set(id) => Some(Some(id)),
    };
    // Every option is read before anything is written: a refused one changes
    // nothing.
    let parsed = (|| -> Result<_, HostError> {
        Ok((
            value_from
                .as_deref()
                .map(|key| {
                    bar_choice(
                        "value source",
                        key,
                        ColorBarValue::CHOICES,
                        ColorBarValue::from_key,
                        |v| v.key().to_owned(),
                    )
                })
                .transpose()?,
            scale
                .as_deref()
                .map(|key| {
                    bar_choice(
                        "scale",
                        key,
                        ColorBarScale::CHOICES,
                        ColorBarScale::from_key,
                        |v| v.key().to_owned(),
                    )
                })
                .transpose()?,
            orientation
                .as_deref()
                .map(|key| {
                    bar_choice(
                        "orientation",
                        key,
                        ColorBarOrientation::CHOICES,
                        ColorBarOrientation::from_key,
                        |v| v.key().to_owned(),
                    )
                })
                .transpose()?,
            position
                .as_deref()
                .map(|key| {
                    bar_choice(
                        "position",
                        key,
                        ColorBarPosition::CHOICES,
                        ColorBarPosition::from_key,
                        |v| v.key().to_owned(),
                    )
                })
                .transpose()?,
            ticks
                .as_deref()
                .map(|key| {
                    bar_choice(
                        "ticks",
                        key,
                        ColorBarTicks::CHOICES,
                        ColorBarTicks::from_key,
                        |v| v.key().to_owned(),
                    )
                })
                .transpose()?,
        ))
    })()?;
    let (value_from, scale, orientation, position, ticks) = parsed;
    for (name, value) in [("length", length), ("thickness", thickness)] {
        if value.is_some_and(|value| !value.is_finite()) {
            return Err(HostError::InvalidValue(format!(
                "{name} must be a finite number of points"
            )));
        }
    }
    if let Some(groups) = &groups {
        let mut seen = Vec::new();
        for group in groups {
            if seen.contains(group) {
                return Err(HostError::InvalidValue(format!(
                    "group {group} is listed twice"
                )));
            }
            seen.push(*group);
        }
        for (name, len) in [
            ("labels", labels.as_ref().map(Vec::len)),
            ("ranges", ranges.as_ref().map(Vec::len)),
        ] {
            if len.is_some_and(|len| len != groups.len()) {
                return Err(HostError::InvalidValue(format!(
                    "{name} needs one entry per group ({} groups)",
                    groups.len()
                )));
            }
        }
    }
    edit_panel(context, id, epoch, panel, |panel, _| {
        let mut bar = panel.color_bar.clone().unwrap_or_default();
        if let Some(groups) = &groups {
            let mut segments = Vec::with_capacity(groups.len());
            for (rank, group) in groups.iter().enumerate() {
                if !panel.group_ids().contains(group) {
                    return Err(unknown_group(*group));
                }
                let mut segment = bar
                    .segment_of(*group)
                    .cloned()
                    .unwrap_or_else(|| ColorBarSegment::new(*group));
                if let Some(labels) = &labels {
                    segment.label.clone_from(&labels[rank]);
                }
                if let Some(ranges) = &ranges {
                    (segment.from, segment.to) = ranges[rank];
                }
                segments.push(segment);
            }
            bar.segments = segments;
        } else if labels.is_some() || ranges.is_some() {
            let count = bar.segments.len();
            for (name, len) in [
                ("labels", labels.as_ref().map(Vec::len)),
                ("ranges", ranges.as_ref().map(Vec::len)),
            ] {
                if len.is_some_and(|len| len != count) {
                    return Err(HostError::InvalidValue(format!(
                        "{name} needs one entry per group on the bar ({count})"
                    )));
                }
            }
            for (rank, segment) in bar.segments.iter_mut().enumerate() {
                if let Some(labels) = &labels {
                    segment.label.clone_from(&labels[rank]);
                }
                if let Some(ranges) = &ranges {
                    (segment.from, segment.to) = ranges[rank];
                }
            }
        }
        if let Some(value) = &value_from {
            bar.value = value.clone();
        }
        if let Some(column) = row_column {
            bar.row_column = column;
        }
        if let Some(chain) = chain {
            bar.chain = chain;
        }
        if let Some(scale) = &scale {
            bar.scale = scale.clone();
        }
        if let Some(orientation) = &orientation {
            bar.orientation = orientation.clone();
        }
        if let Some(position) = &position {
            bar.position = position.clone();
            // A place named in a script wins over a dragged position.
            bar.anchor = None;
        }
        if let Some(ticks) = &ticks {
            bar.ticks = ticks.clone();
        }
        if let Some(title) = &title {
            bar.title.clone_from(title);
        }
        // Bounded like a pulled handle; the length applies to a bar
        // inside the frame only.
        if length.is_some() {
            bar.length = ColorBarSpec::clamp_size(length, ColorBarSpec::MIN_LENGTH);
        }
        if thickness.is_some() {
            bar.thickness = ColorBarSpec::clamp_size(thickness, ColorBarSpec::MIN_THICKNESS);
        }
        // A new bar is shown; an existing one keeps its visibility.
        if let Some(visible) = visible {
            bar.visible = visible;
        }
        // The graph's order wins over the order of the list.
        let bar = bar.in_graph_order(&panel.group_ids()).into_owned();
        let on_bar: Vec<u32> = bar.segments.iter().map(|segment| segment.group).collect();
        panel.color_bar = Some(bar);
        for group in on_bar {
            if panel.group_gradient(group).is_none() {
                let first: Vec<&str> = GRADIENT_PRESETS[0].stops.to_vec();
                panel.set_group_gradient(group, &first);
            }
        }
        Ok(())
    })
}

pub(crate) enum Gradient {
    Named(String),
    Stops(Vec<String>),
}

impl Gradient {
    fn stops(&self, snapshot: &Snapshot) -> Result<Vec<String>, HostError> {
        let stops = match self {
            Self::Named(name) => {
                let wanted = name.trim().to_lowercase();
                if let Some(preset) = GRADIENT_PRESETS.iter().find(|p| p.id == wanted) {
                    preset.stops.iter().map(|s| (*s).to_owned()).collect()
                } else if let Some(saved) = snapshot
                    .tree
                    .saved_colors()
                    .gradients
                    .iter()
                    .find(|g| g.name.to_lowercase() == wanted)
                {
                    saved.stops.clone()
                } else {
                    let ids: Vec<&str> = GRADIENT_PRESETS.iter().map(|p| p.id).collect();
                    return Err(HostError::InvalidValue(format!(
                        "unknown gradient \"{name}\": use a list of colors, a gradient saved in the project, or one of {}",
                        ids.join(", ")
                    )));
                }
            }
            Self::Stops(stops) => stops.clone(),
        };
        if stops.is_empty()
            || stops
                .iter()
                .any(|s| stokesforge_plot::parse_hex(s).is_none())
        {
            return Err(HostError::InvalidValue(
                "a gradient needs at least one color, each \"#RRGGBB\"".to_owned(),
            ));
        }
        Ok(stops)
    }
}
