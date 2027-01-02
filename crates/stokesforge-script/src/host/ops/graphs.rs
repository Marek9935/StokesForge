//! The graph operations of the runner (#639, lot L3c): `plot`, `set_graph`, the
//! series groups, the color bar and the themes.
//!
//! Every operation here is the JSON door to logic that never named a Python
//! object: [`crate::graph::plot_native`], [`crate::set_graph::set_graph_native`],
//! the `*_native` functions of [`crate::groups`] and the theme functions of
//! [`crate::themes`]. What is decoded here is what the PyO3 glue of the
//! embedded engine used to read from Python objects, with the **same messages**
//! and kinds, in the same order.
//!
//! # Conventions of the arguments
//!
//! - a handle is `{"id", "epoch"}`; `panel` is `[row, column]`;
//! - `options` (`plot`, `set_graph`) is a list of `[key, value]` pairs, so the
//!   order the script wrote is the order the options are read in (and the first
//!   refused one is the one reported), as with a Python dict;
//! - a `float` that is NaN or infinite cannot travel in JSON: the stub sends
//!   the strings `"nan"`, `"inf"` or `"-inf"`, which a number decoder reads
//!   back (so `line_width=nan` is still "must be finite and positive"); any
//!   value the stub cannot express is `{"$unsupported": "<type name>"}`, which
//!   no decoder accepts;
//! - a signature argument of the wrong type is refused with the kind `type`
//!   (the runner raises `TypeError`, as the PyO3 extraction did); a wrong
//!   **option** of `plot` or `set_graph` stays `invalid_value`;
//! - an absent key and `null` are both "not given", except where the doc of the
//!   operation says `null` means something (`x_error=None`, `text_scale=None`,
//!   `plot_left=None`, `row_column=None`, `set_series_group(group=None)`).
//!
//! | op                 | arguments (besides `graph`, `panel`)                   | answer |
//! |--------------------|--------------------------------------------------------|--------|
//! | `plot`             | `y`, `x?`, `graph?`, `name?`, `parent?`, `options`       | handle |
//! | `set_graph`        | `axis`, `unit`, `options`                               | `{}`   |
//! | `series`           | none                                                    | rows   |
//! | `series_groups`    | none                                                    | rows   |
//! | `group_series`     | `indices`, `name?`                                      | group  |
//! | `set_series_group` | `index`, `group?`                                       | rank   |
//! | `rename_group`     | `group`, `name`                                         | `{}`   |
//! | `ungroup`          | `group`                                                 | `{}`   |
//! | `remove_group`     | `group`                                                 | `{}`   |
//! | `set_group_style`  | `group`, `line_style?`, `line_width?`, `symbol?`, `symbol_size?` | `{}` |
//! | `apply_gradient`   | `group`, `gradient`                                     | `{}`   |
//! | `color_bar`        | `groups?`, `value_from?`, `row_column?`, ...            | `{}`   |
//! | `apply_theme`      | `theme`, `families?`, `add_missing_layers`              | `{warning}` |
//! | `themes`           | none                                                    | rows   |
//!
//! `apply_theme` answers its warning in the result instead of the `warnings`
//! channel: the stub shows it with `warnings.warn_explicit`, so that it shows
//! every time, even from the same line of a loop (as the embedded engine did).

use serde_json::{json, Value};
use stokesforge_core::NodeId;
use stokesforge_plot::{
    AxisScale, BinCount, LegendPosition, LengthUnit, LineStyle, PlotType, ReferenceLine,
    SeriesSpec, MAX_FIGURE_EXTENT, MAX_FRAME_SIZE, MIN_FRAME_SIZE,
};

use super::dispatch::{Answer, Refusal};
use crate::bridge::{HostError, Side};
use crate::context::ScriptContext;
use crate::graph::{
    line_style_from, plot_native, symbol_from, ColorOption, Member, Request, Target, PLOT_OPTIONS,
};
use crate::groups::{self, ColorBarArgs, Gradient, GroupStyle, Panel, RowColumn};
use crate::set_graph::{
    set_graph_native, short_number, Changes, LENGTH_TOLERANCE, SET_GRAPH_OPTIONS,
};
use crate::themes;

/// The operations served here.
pub(crate) const OPS: &[&str] = &[
    "plot",
    "set_graph",
    "series",
    "series_groups",
    "group_series",
    "set_series_group",
    "rename_group",
    "ungroup",
    "remove_group",
    "set_group_style",
    "apply_gradient",
    "color_bar",
    "apply_theme",
    "themes",
];

fn invalid(message: impl Into<String>) -> HostError {
    HostError::InvalidValue(message.into())
}

/// The one parser of a tick notation name (`set_graph`, #689).
fn tick_notation_named(name: &str) -> Result<stokesforge_plot::TickNotation, HostError> {
    use stokesforge_plot::TickNotation;
    match name {
        "automatic" => Ok(TickNotation::Automatic),
        "decimal" => Ok(TickNotation::Decimal),
        "scientific" => Ok(TickNotation::Scientific),
        "engineering" => Ok(TickNotation::Engineering),
        _ => Err(invalid(
            "unknown tick label notation: use automatic, decimal, scientific or engineering",
        )),
    }
}

/// The one parser of an axis scale name (`plot` and `set_graph`, #656):
/// `log` and `log10` are the same base-10 scale.
fn axis_scale_named(name: &str) -> Result<AxisScale, HostError> {
    match name {
        "linear" => Ok(AxisScale::Linear),
        "log" | "log10" => Ok(AxisScale::Log),
        "ln" => Ok(AxisScale::Ln),
        "log2" => Ok(AxisScale::Log2),
        "reciprocal" => Ok(AxisScale::Reciprocal),
        "offset_reciprocal" => Ok(AxisScale::OffsetReciprocal),
        "probability" => Ok(AxisScale::Probability),
        "probit" => Ok(AxisScale::Probit),
        "logit" => Ok(AxisScale::Logit),
        _ => Err(invalid(
            "unknown axis scale: use linear, log (or log10), ln, log2, reciprocal, offset_reciprocal, probability, probit or logit",
        )),
    }
}

fn answer(value: Value) -> Result<Answer, Refusal> {
    Ok(Answer {
        result: Some(value),
        ..Answer::default()
    })
}

fn handle_json(target: Target) -> Value {
    json!({ "id": target.0.raw(), "epoch": target.1 })
}

/// A handle `{id, epoch}`.
fn target(value: &Value, what: &str) -> Result<Target, HostError> {
    let id = value.get("id").and_then(Value::as_u64);
    let epoch = value.get("epoch").and_then(Value::as_u64);
    match (id, epoch) {
        (Some(id), Some(epoch)) => Ok((NodeId::from_raw(id), epoch)),
        _ => Err(invalid(format!("{what} must be a handle"))),
    }
}

/// A key of the arguments that is present and not `null`.
fn given<'a>(args: &'a Value, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|value| !value.is_null())
}

/// A wrong-type refusal of a **signature** argument: the runner raises
/// `TypeError`, as the PyO3 extraction did. (An **option** of `plot` or
/// `set_graph` of the wrong type stays an `InvalidValueError`.)
fn typed<T>(result: Result<T, HostError>) -> Result<T, Refusal> {
    result.map_err(|error| match error {
        HostError::InvalidValue(message) => Refusal {
            kind: "type",
            message,
        },
        other => other.into(),
    })
}

fn required<'a>(args: &'a Value, key: &str) -> Result<&'a Value, Refusal> {
    typed(given(args, key).ok_or_else(|| invalid(format!("argument '{key}' is required"))))
}

fn panel_of(args: &Value) -> Result<(usize, usize), Refusal> {
    typed(panel_raw(args))
}

fn panel_raw(args: &Value) -> Result<(usize, usize), HostError> {
    let pair = args.get("panel").and_then(Value::as_array);
    let number = |rank: usize| {
        pair.and_then(|pair| pair.get(rank))
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    match (pair.map(Vec::len), number(0), number(1)) {
        (Some(2), Some(row), Some(column)) => Ok((row, column)),
        _ => Err(invalid("panel must be a (row, column) pair of integers")),
    }
}

/// One item of `x_reference_lines` / `y_reference_lines`: a finite number (a
/// data value, whatever the scale: one it cannot place is kept and not drawn),
/// or a dict `{"value", "color", "line_style"}` (#686).
fn reference_line(key: &str, item: &Value) -> Result<ReferenceLine, HostError> {
    let invalid = |what: &str| HostError::InvalidValue(format!("{key}: {what}"));
    let number = |value: &Value| {
        value
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| invalid("a line is a finite number or a dict with a finite 'value'"))
    };
    let Some(fields) = item.as_object() else {
        return Ok(ReferenceLine::new(number(item)?));
    };
    let value = fields
        .get("value")
        .ok_or_else(|| invalid("a dict needs a 'value'"))?;
    let mut line = ReferenceLine::new(number(value)?);
    for (name, field) in fields {
        match name.as_str() {
            "value" => {}
            "color" => {
                let text = field
                    .as_str()
                    .filter(|t| t.is_empty() || stokesforge_plot::parse_hex(t).is_some())
                    .ok_or_else(|| {
                        invalid("color must be a hexadecimal RGB or RGBA color, or an empty string")
                    })?;
                line.color = text.to_owned();
            }
            "line_style" => {
                line.style = field
                    .as_str()
                    .and_then(|name| line_style_from(name).ok())
                    .filter(|style| !matches!(style, LineStyle::None | LineStyle::DashDot))
                    .ok_or_else(|| invalid("line_style must be solid, dash or dot"))?;
            }
            _ => return Err(invalid("a dict has the keys value, color and line_style")),
        }
    }
    Ok(line)
}

/// A number, or a number JSON cannot carry (the strings `"nan"`, `"inf"` and
/// `"-inf"`, see the module doc), or nothing (a bool is not a number here).
fn float(value: &Value) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    match value.as_str()? {
        "nan" => Some(f64::NAN),
        "inf" => Some(f64::INFINITY),
        "-inf" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

fn uint32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn string_of<'a>(value: &'a Value, key: &str) -> Result<&'a str, HostError> {
    value
        .as_str()
        .ok_or_else(|| invalid(format!("{key} must be a string")))
}

fn optional_string(args: &Value, key: &str) -> Result<Option<String>, Refusal> {
    typed(
        given(args, key)
            .map(|value| string_of(value, key).map(str::to_owned))
            .transpose(),
    )
}

fn optional_float(args: &Value, key: &str) -> Result<Option<f64>, Refusal> {
    typed(
        given(args, key)
            .map(|value| float(value).ok_or_else(|| invalid(format!("{key} must be a number"))))
            .transpose(),
    )
}

fn optional_bool(args: &Value, key: &str) -> Result<Option<bool>, Refusal> {
    typed(
        given(args, key)
            .map(|value| {
                value
                    .as_bool()
                    .ok_or_else(|| invalid(format!("{key} must be True or False")))
            })
            .transpose(),
    )
}

fn uint_of(value: &Value, key: &str) -> Result<u32, Refusal> {
    typed(uint32(value).ok_or_else(|| invalid(format!("{key} must be a non-negative integer"))))
}

/// A list of strings, or `None` if `value` is not one.
fn strings(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// The `options` pairs, in the order the script wrote them.
fn option_pairs(args: &Value) -> Result<Vec<(&str, &Value)>, HostError> {
    let Some(pairs) = args.get("options").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    pairs
        .iter()
        .map(|pair| {
            let key = pair.get(0).and_then(Value::as_str);
            let value = pair.get(1);
            key.zip(value)
                .ok_or_else(|| invalid("the options are a list of [key, value] pairs"))
        })
        .collect()
}

/// A column handle list (`y`, `x`).
fn column_targets(value: &Value, what: &str) -> Result<Vec<Target>, HostError> {
    let refused = || invalid(format!("{what} must be a column handle or a list of them"));
    let list = value.as_array().ok_or_else(refused)?;
    if list.is_empty() {
        return Err(invalid(format!("{what} must not be an empty list")));
    }
    list.iter()
        .map(|item| target(item, what).map_err(|_| refused()))
        .collect()
}

/// Serves one of [`OPS`].
pub(crate) fn serve(context: &ScriptContext, op: &str, args: &Value) -> Result<Answer, Refusal> {
    match op {
        "plot" => {
            let name = optional_string(args, "name")?;
            let target = plot_native(context, plot_request(args, name)?)?;
            Ok(Answer {
                result: Some(handle_json(target)),
                warnings: context.take_warnings(),
                ..Answer::default()
            })
        }
        "set_graph" => {
            set_graph(context, args)?;
            Ok(Answer {
                warnings: context.take_warnings(),
                ..Answer::default()
            })
        }
        "apply_theme" => {
            let warning = apply_theme(context, args)?;
            answer(json!({ "warning": warning }))
        }
        "themes" => {
            let rows: Vec<Value> = themes::list_native(context)?
                .into_iter()
                .map(|info| {
                    json!({
                        "name": info.name,
                        "key": info.key,
                        "source": info.source,
                        "modified": info.modified,
                    })
                })
                .collect();
            answer(Value::Array(rows))
        }
        _ => serve_groups(context, op, args),
    }
}

// -- plot ---------------------------------------------------------------------

fn plot_request(args: &Value, name: Option<String>) -> Result<Request, HostError> {
    let graph = given(args, "graph")
        .map(|value| target(value, "graph"))
        .transpose()?;
    let parent = given(args, "parent")
        .map(|value| target(value, "parent"))
        .transpose()?;
    if graph.is_some() && (name.is_some() || parent.is_some()) {
        return Err(invalid("name and parent apply only when creating a graph"));
    }
    let ys = column_targets(given(args, "y").unwrap_or(&Value::Null), "y")?;
    let xs = match given(args, "x") {
        None => vec![None; ys.len()],
        Some(x) => {
            let xs = column_targets(x, "x")?;
            match xs.len() {
                1 => vec![Some(xs[0]); ys.len()],
                n if n == ys.len() => xs.into_iter().map(Some).collect(),
                _ => return Err(invalid("x must be one column or one column per y")),
            }
        }
    };
    let mut references: Vec<Target> = ys.clone();
    references.extend(xs.iter().flatten().copied());
    let mut labels: Option<Vec<String>> = None;
    let mut request = Request {
        references,
        members: ys
            .iter()
            .zip(&xs)
            .map(|(y, x)| Member {
                y: y.0,
                x: x.map(|x| x.0),
                label: String::new(),
            })
            .collect(),
        group_name: None,
        graph,
        parent,
        name,
        series: SeriesSpec::new(ys[0].0),
        side: Side::Left,
        explicit_errors: [false; 2],
        color: None,
        title: None,
        x_title: None,
        y_title: None,
        x_scale: None,
        y_scale: None,
        x_scale_offset: None,
        y_scale_offset: None,
        x_bounds: (None, None),
        y_bounds: (None, None),
    };
    for (key, value) in option_pairs(args)? {
        let string = || string_of(value, key);
        let positive = || {
            let n = float(value).ok_or_else(|| invalid(format!("{key} must be a number")))?;
            if !n.is_finite() || n <= 0.0 {
                return Err(invalid(format!("{key} must be finite and positive")));
            }
            Ok(n)
        };
        match key {
            "plot_type" => {
                request.series.plot_type = match string()? {
                    "line" => PlotType::Line,
                    "scatter" => PlotType::Scatter,
                    "line_scatter" => PlotType::LineScatter,
                    "bar" => PlotType::Bar,
                    "histogram" => PlotType::Histogram,
                    "error_bar" => PlotType::ErrorBar,
                    _ => {
                        return Err(invalid(
                            "unknown plot_type: use line, scatter, line_scatter, bar, histogram or error_bar",
                        ))
                    }
                }
            }
            "color" => {
                let (list, scalar) = match strings(value) {
                    Some(list) => (list, false),
                    None => (vec![string()?.to_owned()], true),
                };
                if list
                    .iter()
                    .any(|c| stokesforge_plot::parse_hex(c).is_none())
                {
                    return Err(invalid(
                        "color must be a hexadecimal RGB or RGBA color, or a list of them",
                    ));
                }
                request.color = Some(ColorOption { list, scalar });
            }
            "line_style" => request.series.line.style = line_style_from(string()?)?,
            "line_width" => request.series.line.width = positive()?,
            "symbol_size" => request.series.symbol.size = positive()?,
            "symbol" => request.series.symbol.shape = symbol_from(string()?)?,
            "label" => {
                labels = Some(match strings(value) {
                    Some(list) => list,
                    None => vec![string()?.to_owned()],
                })
            }
            "group_name" => request.group_name = Some(string()?.to_owned()),
            "title" => request.title = Some(string()?.to_owned()),
            "x_title" => request.x_title = Some(string()?.to_owned()),
            "y_title" => request.y_title = Some(string()?.to_owned()),
            "x_scale" | "y_scale" => {
                let scale = axis_scale_named(string()?)?;
                if key == "x_scale" {
                    request.x_scale = Some(scale);
                } else {
                    request.y_scale = Some(scale);
                }
            }
            "x_scale_offset" | "y_scale_offset" => {
                let offset = float(value)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))?;
                if key == "x_scale_offset" {
                    request.x_scale_offset = Some(offset);
                } else {
                    request.y_scale_offset = Some(offset);
                }
            }
            "x_from" | "x_to" | "y_from" | "y_to" => {
                let bound = float(value)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))?;
                let bounds = if key.starts_with('x') {
                    &mut request.x_bounds
                } else {
                    &mut request.y_bounds
                };
                if key.ends_with("from") {
                    bounds.0 = Some(bound);
                } else {
                    bounds.1 = Some(bound);
                }
            }
            "axis" => {
                request.side = Side::from_name(string()?)
                    .ok_or_else(|| invalid("unknown series axis: use left or right"))?
            }
            "x_error" | "y_error" if value.is_null() => {
                // Explicit `None`: no error bars, the pairing by role is skipped.
                request.explicit_errors[usize::from(key == "y_error")] = true;
            }
            "x_error" | "y_error" => {
                request.explicit_errors[usize::from(key == "y_error")] = true;
                let handle = target(value, key)
                    .map_err(|_| invalid(format!("{key} must be a column handle")))?;
                if request.members.len() > 1 {
                    return Err(invalid(format!("{key} applies to a single series")));
                }
                request.references.push(handle);
                if key == "x_error" {
                    request.series.x_error = Some(handle.0);
                } else {
                    request.series.y_error = Some(handle.0);
                }
            }
            "symbol_every" => {
                let count = uint32(value)
                    .ok_or_else(|| invalid("symbol_every must be a positive integer"))?;
                request.series.symbol.every = stokesforge_plot::SymbolEvery::new(count)
                    .ok_or_else(|| invalid("symbol_every must be a positive integer"))?;
            }
            "histogram_bins" => {
                let count = uint32(value)
                    .ok_or_else(|| invalid("histogram_bins must be a positive integer"))?;
                request.series.histogram_bins = BinCount::new(count).ok_or_else(|| {
                    invalid(format!(
                        "histogram_bins must be between 1 and {}",
                        stokesforge_plot::MAX_HISTOGRAM_BINS
                    ))
                })?;
            }
            _ => {
                return Err(invalid(format!(
                    "unknown plot option: {key} (accepted: {})",
                    PLOT_OPTIONS.join(", ")
                )))
            }
        }
    }
    if let Some(labels) = labels {
        if labels.len() != request.members.len() {
            return Err(invalid(
                "label must be one string, or a list with one name per series",
            ));
        }
        for (member, label) in request.members.iter_mut().zip(labels) {
            member.label = label;
        }
    }
    if let Some(color) = &request.color {
        if !color.scalar && color.list.len() != request.members.len() {
            return Err(invalid(
                "color must be one color, or a list with one color per series",
            ));
        }
    }
    if request.group_name.is_some() && request.members.len() < 2 {
        return Err(invalid("group_name needs several series"));
    }
    Ok(request)
}

/// The `axis=` of `set_graph` and of the group functions.
fn side_of(args: &Value) -> Result<Side, Refusal> {
    let name = typed(string_of(required(args, "axis")?, "axis"))?;
    Side::from_name(name).ok_or_else(|| invalid("unknown axis: use left or right").into())
}

// -- set_graph ----------------------------------------------------------------

fn set_graph(context: &ScriptContext, args: &Value) -> Result<(), Refusal> {
    let graph = target(required(args, "graph")?, "graph")?;
    let panel = panel_of(args)?;
    let side = side_of(args)?;
    let unit = LengthUnit::from_symbol(typed(string_of(required(args, "unit")?, "unit"))?)
        .ok_or_else(|| invalid("unknown unit: use cm, mm, pt or in"))?;
    let changes = changes_of(&option_pairs(args)?, unit)?;
    Ok(set_graph_native(
        context, graph.0, graph.1, panel, side, &changes,
    )?)
}

/// The keys of `set_graph`, read and checked (`Changes::parse` of the PyO3
/// surface, on JSON values).
fn changes_of(options: &[(&str, &Value)], unit: LengthUnit) -> Result<Changes, HostError> {
    let mut changes = Changes {
        unit,
        ..Changes::default()
    };
    for &(key, value) in options {
        let string = || string_of(value, key);
        let boolean = || {
            value
                .as_bool()
                .ok_or_else(|| invalid(format!("{key} must be True or False")))
        };
        // Empty = automatic, otherwise `#RRGGBB` or `#RRGGBBAA`.
        let color = || {
            let text = string()?;
            if !text.is_empty() && stokesforge_plot::parse_hex(text).is_none() {
                return Err(invalid(format!(
                    "{key} must be a hexadecimal RGB or RGBA color, or an empty string"
                )));
            }
            Ok(text.to_owned())
        };
        let scale = || axis_scale_named(string()?);
        let finite = || {
            float(value)
                .filter(|v| v.is_finite())
                .ok_or_else(|| invalid(format!("{key} must be a finite number")))
        };
        // A length in `unit`, refused (never brought back) outside
        // `[low, high]` points; the message gives the range in `unit`.
        let length = |low: f64, high: f64| {
            let points = unit.to_points(finite()?);
            if points < low - LENGTH_TOLERANCE || points > high + LENGTH_TOLERANCE {
                return Err(invalid(format!(
                    "{key} must be between {} and {} {}",
                    short_number(unit.from_points(low)),
                    short_number(unit.from_points(high)),
                    unit.symbol()
                )));
            }
            Ok(points.clamp(low, high))
        };
        // A legend length in points (D4: never `unit`), refused outside
        // `[low, high]`.
        let points = |low: f64, high: f64| {
            let number = finite()?;
            if number < low || number > high {
                return Err(invalid(format!(
                    "{key} must be between {} and {} pt",
                    short_number(low),
                    short_number(high)
                )));
            }
            Ok(number)
        };
        // Left / Top: a length from the image edge, or `None` = Auto.
        let offset = || {
            if value.is_null() {
                Ok(None)
            } else {
                length(0.0, MAX_FRAME_SIZE).map(Some)
            }
        };
        // A page coordinate: may be negative, refused beyond the bound the
        // stored position is brought into.
        let position = || length(-MAX_FIGURE_EXTENT / 2.0, MAX_FIGURE_EXTENT / 2.0);
        match key {
            "layer_placement" => {
                changes.free_placement = Some(match string()? {
                    "grid" => false,
                    "free" => true,
                    _ => return Err(invalid("unknown layer placement: use grid or free")),
                })
            }
            "layer_left" => changes.layer_left = Some(position()?),
            "layer_top" => changes.layer_top = Some(position()?),
            "plot_width" => changes.plot_width = Some(length(MIN_FRAME_SIZE, MAX_FRAME_SIZE)?),
            "plot_height" => changes.plot_height = Some(length(MIN_FRAME_SIZE, MAX_FRAME_SIZE)?),
            "figure_width" => changes.figure_width = Some(unit.to_points(finite()?)),
            "figure_height" => changes.figure_height = Some(unit.to_points(finite()?)),
            "plot_left" => changes.plot_left = Some(offset()?),
            "plot_top" => changes.plot_top = Some(offset()?),
            "fixed_size" => changes.fixed_size = Some(boolean()?),
            "title" => changes.title = Some(string()?.to_owned()),
            "title_visible" => changes.title_visible = Some(boolean()?),
            "title_color" => changes.title_color = Some(color()?),
            "text_color" => changes.text_color = Some(color()?),
            "axes_color" => changes.axes_color = Some(color()?),
            "background" => changes.background = Some(color()?),
            "stale_warning" => changes.stale_warning = Some(boolean()?),
            "decimal_comma" => changes.decimal_comma = Some(boolean()?),
            "text_font" => changes.text_font = Some(string()?.trim().to_owned()),
            "text_scale" => {
                // A percentage (25 to 400), or `None` = Auto (100 %).
                changes.text_scale = Some(if value.is_null() {
                    None
                } else {
                    let (low, high) = (
                        stokesforge_plot::GraphText::SCALE_RANGE.0 * 100.0,
                        stokesforge_plot::GraphText::SCALE_RANGE.1 * 100.0,
                    );
                    let percent = float(value)
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| invalid("text_scale must be a finite number"))?;
                    if percent < low || percent > high {
                        return Err(invalid(format!(
                            "text_scale must be between {} and {} %",
                            short_number(low),
                            short_number(high)
                        )));
                    }
                    Some(percent)
                })
            }
            "panel_title" => changes.panel_title = Some(string()?.to_owned()),
            "x_title" => changes.x.title = Some(string()?.to_owned()),
            "y_title" => changes.y.title = Some(string()?.to_owned()),
            "x_scale" => changes.x.scale = Some(scale()?),
            "y_scale" => changes.y.scale = Some(scale()?),
            "x_scale_offset" | "y_scale_offset" => {
                let offset = float(value)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))?;
                if key == "x_scale_offset" {
                    changes.x.offset = Some(offset);
                } else {
                    changes.y.offset = Some(offset);
                }
            }
            "x_from" => changes.x.bounds.0 = Some(finite()?),
            "x_to" => changes.x.bounds.1 = Some(finite()?),
            "y_from" => changes.y.bounds.0 = Some(finite()?),
            "y_to" => changes.y.bounds.1 = Some(finite()?),
            "x_auto_range" => changes.x.auto_range = Some(boolean()?),
            "y_auto_range" => changes.y.auto_range = Some(boolean()?),
            "x_inverted" => changes.x.inverted = Some(boolean()?),
            "y_inverted" => changes.y.inverted = Some(boolean()?),
            "x_grid" => changes.x.grid = Some(boolean()?),
            "y_grid" => changes.y.grid = Some(boolean()?),
            "x_reference_lines" | "y_reference_lines" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| invalid(format!("{key} must be a list")))?;
                let lines = items
                    .iter()
                    .map(|item| reference_line(key, item))
                    .collect::<Result<Vec<_>, _>>()?;
                if key == "x_reference_lines" {
                    changes.x.reference_lines = Some(lines);
                } else {
                    changes.y.reference_lines = Some(lines);
                }
            }
            "x_tick_label_factor" | "y_tick_label_factor" => {
                // Finite and above 0, whatever the scale (kept on a scale that
                // ignores it): a bad value is refused, nothing is changed.
                let factor = float(value)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or_else(|| invalid(format!("{key} must be a finite number above 0")))?;
                if key == "x_tick_label_factor" {
                    changes.x.tick_label_factor = Some(factor);
                } else {
                    changes.y.tick_label_factor = Some(factor);
                }
            }
            "x_tick_label_digits" | "y_tick_label_digits" => {
                // A whole number from 1 to 10 (a float, a bool or a string is
                // refused): nothing changes on a bad value.
                let digits = value
                    .as_i64()
                    .filter(|v| (1..=10).contains(v))
                    .ok_or_else(|| invalid(format!("{key} must be a whole number from 1 to 10")))?
                    as u8;
                if key == "x_tick_label_digits" {
                    changes.x.tick_label_digits = Some(digits);
                } else {
                    changes.y.tick_label_digits = Some(digits);
                }
            }
            "x_tick_label_notation" | "y_tick_label_notation" => {
                let notation = tick_notation_named(string()?)?;
                if key == "x_tick_label_notation" {
                    changes.x.tick_label_notation = Some(notation);
                } else {
                    changes.y.tick_label_notation = Some(notation);
                }
            }
            "x_top_unit" => {
                use stokesforge_plot::AxisDerivation as D;
                changes.top_unit = Some(match string()? {
                    "same" => None,
                    "nm_to_wavenumber" => Some(D::NmToWavenumber),
                    "nm_to_ev" => Some(D::NmToEv),
                    "wavenumber_to_nm" => Some(D::WavenumberToNm),
                    "wavenumber_to_ev" => Some(D::WavenumberToEv),
                    "ev_to_nm" => Some(D::EvToNm),
                    _ => {
                        return Err(invalid(
                            "unknown x_top_unit: use same, nm_to_wavenumber, nm_to_ev, \
                             wavenumber_to_nm, wavenumber_to_ev or ev_to_nm",
                        ))
                    }
                })
            }
            "x_top_title" => changes.top_title = Some(string()?.to_owned()),
            "x_visible" => changes.x.visible = Some(boolean()?),
            "y_visible" => changes.y.visible = Some(boolean()?),
            "legend_curves" => {
                changes.legend_whole_figure = Some(match string()? {
                    "plot" => false,
                    "figure" => true,
                    _ => return Err(invalid("unknown legend_curves: use plot or figure")),
                });
            }
            "legend_visible" => changes.legend_visible = Some(boolean()?),
            "legend_position" => changes.legend_position = Some(match string()? {
                "top_left" => LegendPosition::TopLeft,
                "top_right" => LegendPosition::TopRight,
                "bottom_left" => LegendPosition::BottomLeft,
                "bottom_right" => LegendPosition::BottomRight,
                _ => return Err(invalid(
                    "unknown legend position: use top_left, top_right, bottom_left or bottom_right",
                )),
            }),
            "legend_text_from" => {
                let from = stokesforge_plot::LegendTextFrom::from_key(string()?);
                if matches!(from, stokesforge_plot::LegendTextFrom::Unknown(_)) {
                    return Err(invalid(
                        "unknown legend text source: use long_name, comments, x_prime, units, short_name, long_name_units, long_name_comments or custom",
                    ));
                }
                changes.legend_text_from = Some(from);
            }
            "legend_template" => changes.legend_template = Some(string()?.to_owned()),
            "legend_frame" => changes.legend_frame = Some(boolean()?),
            "legend_frame_color" => changes.legend_frame_color = Some(color()?),
            "legend_frame_width" => {
                changes.legend_frame_width =
                    Some(points(0.25, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
            }
            "legend_background" => changes.legend_background = Some(color()?),
            "legend_columns" => {
                changes.legend_columns = Some(
                    uint32(value)
                        .filter(|n| (1..=1000).contains(n))
                        .ok_or_else(|| {
                            invalid(format!("{key} must be an integer between 1 and 1000"))
                        })?,
                )
            }
            "legend_row_gap" => {
                changes.legend_row_gap =
                    Some(points(0.0, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
            }
            "legend_column_gap" => {
                changes.legend_column_gap =
                    Some(points(0.0, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
            }
            "legend_swatch_length" => {
                changes.legend_swatch_length = Some(points(
                    stokesforge_plot::LegendSpec::MIN_SWATCH_LENGTH,
                    stokesforge_plot::LegendSpec::MAX_LENGTH,
                )?)
            }
            _ => {
                return Err(invalid(format!(
                    "unknown graph option: {key} (accepted: {})",
                    SET_GRAPH_OPTIONS.join(", ")
                )))
            }
        }
    }
    if (changes.figure_width.is_some() || changes.figure_height.is_some())
        && (changes.plot_width.is_some() || changes.plot_height.is_some())
    {
        return Err(invalid(
            "figure_width and figure_height cannot be combined with plot_width or plot_height: give the size of the image or the size of the plot area",
        ));
    }
    Ok(changes)
}

// -- series groups and the color bar -------------------------------------------

fn serve_groups(context: &ScriptContext, op: &str, args: &Value) -> Result<Answer, Refusal> {
    let graph = target(required(args, "graph")?, "graph")?;
    let panel = Panel {
        cell: panel_of(args)?,
        side: side_of(args)?,
    };
    let group = || uint_of(required(args, "group")?, "group");
    match op {
        "series" => {
            let rows: Vec<Value> = groups::series_native(context, graph.0, graph.1, panel)?
                .into_iter()
                .enumerate()
                .map(|(rank, row)| {
                    json!({
                        "index": rank,
                        "name": row.name,
                        "group": row.group,
                        "color": row.color,
                        "visible": row.visible,
                        "y": handle_json((row.y, graph.1)),
                    })
                })
                .collect();
            answer(Value::Array(rows))
        }
        "series_groups" => {
            let rows: Vec<Value> = groups::series_groups_native(context, graph.0, graph.1, panel)?
                .into_iter()
                .map(|row| json!({ "id": row.id, "name": row.name, "members": row.members }))
                .collect();
            answer(Value::Array(rows))
        }
        "group_series" => {
            let indices = typed(
                required(args, "indices")?
                    .as_array()
                    .and_then(|list| {
                        list.iter()
                            .map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()))
                            .collect::<Option<Vec<usize>>>()
                    })
                    .ok_or_else(|| invalid("indices must be a list of non-negative integers")),
            )?;
            let name = optional_string(args, "name")?;
            let id = groups::group_series_native(context, graph, panel, &indices, name.as_deref())?;
            answer(json!(id))
        }
        "set_series_group" => {
            let index = typed(
                required(args, "index")?
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| invalid("index must be a non-negative integer")),
            )?;
            let to = given(args, "group")
                .map(|value| uint_of(value, "group"))
                .transpose()?;
            let rank = groups::set_series_group_native(context, graph, panel, index, to)?;
            answer(json!(rank))
        }
        "rename_group" => {
            let name = typed(string_of(required(args, "name")?, "name"))?;
            groups::rename_group_native(context, graph, panel, group()?, name)?;
            Ok(Answer::default())
        }
        "ungroup" => {
            groups::ungroup_native(context, graph, panel, group()?)?;
            Ok(Answer::default())
        }
        "remove_group" => {
            groups::remove_group_native(context, graph, panel, group()?)?;
            Ok(Answer::default())
        }
        "set_group_style" => {
            let style = GroupStyle {
                line_style: optional_string(args, "line_style")?
                    .map(|name| line_style_from(&name))
                    .transpose()?,
                line_width: optional_float(args, "line_width")?,
                symbol: optional_string(args, "symbol")?
                    .map(|name| symbol_from(&name))
                    .transpose()?,
                symbol_size: optional_float(args, "symbol_size")?,
            };
            style.check()?;
            groups::set_group_style_native(context, graph, panel, group()?, &style)?;
            Ok(Answer::default())
        }
        "apply_gradient" => {
            let value = required(args, "gradient")?;
            let requested = match value.as_str() {
                Some(name) => Gradient::Named(name.to_owned()),
                None => Gradient::Stops(strings(value).ok_or_else(|| {
                    invalid("gradient must be a name or a list of \"#RRGGBB\" colors")
                })?),
            };
            groups::apply_gradient_native(context, graph, panel, group()?, &requested)?;
            Ok(Answer::default())
        }
        "color_bar" => {
            color_bar(context, graph, panel, args)?;
            Ok(Answer::default())
        }
        other => Err(Refusal {
            kind: "runtime",
            message: format!("the host has no graph operation named {other:?}"),
        }),
    }
}

fn color_bar(
    context: &ScriptContext,
    graph: Target,
    panel: Panel,
    args: &Value,
) -> Result<(), Refusal> {
    let row_column = match args.get("row_column") {
        None => RowColumn::Keep,
        Some(Value::Null) => RowColumn::Clear,
        Some(value) => RowColumn::Set(typed(target(value, "row_column"))?.0),
    };
    let groups = typed(
        given(args, "groups")
            .map(|value| {
                value
                    .as_array()
                    .and_then(|list| list.iter().map(uint32).collect::<Option<Vec<u32>>>())
                    .ok_or_else(|| invalid("groups must be a list of group numbers"))
            })
            .transpose(),
    )?;
    let labels = typed(
        given(args, "labels")
            .map(|value| strings(value).ok_or_else(|| invalid("labels must be a list of strings")))
            .transpose(),
    )?;
    let ranges = typed(
        given(args, "ranges")
            .map(|value| {
                let refused = || invalid("ranges must be a list of (from, to) pairs");
                let end = |value: Option<&Value>| match value {
                    None => Err(refused()),
                    Some(Value::Null) => Ok(None),
                    Some(value) => float(value).map(Some).ok_or_else(refused),
                };
                value
                    .as_array()
                    .ok_or_else(refused)?
                    .iter()
                    .map(|pair| {
                        let pair = pair
                            .as_array()
                            .filter(|pair| pair.len() == 2)
                            .ok_or_else(refused)?;
                        Ok((end(pair.first())?, end(pair.get(1))?))
                    })
                    .collect::<Result<Vec<_>, HostError>>()
            })
            .transpose(),
    )?;
    let color_bar_args = ColorBarArgs {
        groups,
        value_from: optional_string(args, "value_from")?,
        row_column,
        chain: optional_bool(args, "chain")?,
        scale: optional_string(args, "scale")?,
        orientation: optional_string(args, "orientation")?,
        position: optional_string(args, "position")?,
        ticks: optional_string(args, "ticks")?,
        title: optional_string(args, "title")?,
        labels,
        ranges,
        length: optional_float(args, "length")?,
        thickness: optional_float(args, "thickness")?,
        visible: optional_bool(args, "visible")?,
    };
    Ok(groups::color_bar_native(
        context,
        graph,
        panel,
        color_bar_args,
    )?)
}

// -- themes -------------------------------------------------------------------

/// Applies a theme; the answer is the warning to show, if several themes
/// answered to the name.
fn apply_theme(context: &ScriptContext, args: &Value) -> Result<Option<String>, Refusal> {
    let graph = target(required(args, "graph")?, "graph")?;
    let theme = typed(string_of(required(args, "theme")?, "theme"))?;
    let names = given(args, "families")
        .map(|value| {
            strings(value).ok_or_else(|| {
                invalid("families is a list of family names, for example ['curves', 'axes']")
            })
        })
        .transpose()?;
    let add_missing = optional_bool(args, "add_missing_layers")?.unwrap_or(false);
    let library = context.theme_library();
    let families = themes::parse_families(names.as_deref(), library.as_deref())?;
    Ok(themes::apply_native(
        context,
        graph.0,
        graph.1,
        theme,
        families,
        add_missing,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_cannot_travel_is_read_back_and_a_bool_is_no_number() {
        assert!(float(&json!("nan")).unwrap().is_nan());
        assert_eq!(float(&json!("-inf")), Some(f64::NEG_INFINITY));
        assert_eq!(float(&json!(3)), Some(3.0));
        assert_eq!(float(&json!(true)), None);
        assert_eq!(float(&json!("1")), None);
        assert_eq!(float(&json!({ "$unsupported": "dict" })), None);
    }

    #[test]
    fn options_keep_the_order_the_script_wrote_them_in() {
        let args = json!({ "options": [["y_title", "b"], ["x_title", "a"]] });
        let pairs = option_pairs(&args).unwrap();
        assert_eq!(pairs[0].0, "y_title");
        assert_eq!(pairs[1].0, "x_title");
    }

    #[test]
    fn the_first_refused_option_is_the_one_reported() {
        let args = json!({ "options": [["line_width", -1], ["nope", 1]] });
        let y = json!([{ "id": 1, "epoch": 1 }]);
        let args = json!({ "y": y, "options": args["options"] });
        let error = plot_request(&args, None).err().unwrap();
        assert!(matches!(error, HostError::InvalidValue(m) if m.contains("line_width")));
    }
}
