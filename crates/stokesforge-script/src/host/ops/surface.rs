//! The flat `pyst` operations of lot L3a (#639): navigation, reads, writes,
//! undo, save, import, export, sheet editing, Script Settings and `graph_size`.
//!
//! Each arm decodes the JSON arguments the runner sent (`python/pyst/_surface.py`
//! is the other half), calls the same function of the bridge the embedded
//! engine called, and encodes the answer. The refusals and their messages are
//! the bridge's. The values that need care (floats, cells, Script Settings
//! trees) are described in [`super::ops_values`].
//!
//! | op | arguments (besides the handle `id`, `epoch`) | answer |
//! |----|----------------------------------------------|--------|
//! | `children` | optional handle | `{json_len}` + the handles as JSON in the block |
//! | `info` | none | `{name, kind, parent, row_count, column}` |
//! | `values` | none | `{cells: "float", version}` + the floats, or `{cells: "mixed", version, json_len}` + JSON |
//! | `set_values` | `form` = `array` (block of floats) or `cells` (`cells_len`, JSON cells in the block), `expected_version?` | `{}` |
//! | `undo`, `redo` | none | `{done}` |
//! | `save` | `path?` | `{}` |
//! | `export_graph` | `path`, `png_scale` | `{}` |
//! | `import_file` | `path`, `recipe?` | `{sheets: [handle]}` |
//! | `create_workbook` / `create_worksheet` / `create_column` | `name?`, `parent` / `workbook` / `worksheet`, `column_type` | a handle |
//! | `rename`, `remove` | `name` / none | `{}` |
//! | `set_column_meta` | `fields: [[key, kind, value]]` | `{}` |
//! | `add_shape`, `remove_shape` | see the arms | `{index}` / `{}` |
//! | `insert_rows`, `delete_rows`, `set_column_type`, `move`, `duplicate`, `set_note` | see the arms | `{}` or a handle |
//! | `transpose_rows` | `rows` | `{sheet, x, columns}` (handles) |
//! | `settings`, `set_settings` | none / `tree_len` (the tagged tree as JSON in the block) | `{json_len}` + the tagged tree / `{}` |
//! | `graph_size` | `unit` | the dictionary, lengths in `unit` |

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Map, Value};
use stokesforge_commands::Command;
use stokesforge_core::script_settings::{Scalar, SettingsValue};
use stokesforge_core::{
    Column, ColumnRole, ColumnType, ColumnValues, MixedCell, NodeId, NodeKind, ValueBlock,
};

use super::ops_values::{
    dec_cell_f64, dec_f64, enc_cell_f64, enc_f64, f64_arg, handle, handle_at, invalid, malformed,
    node_json, opt_handle, opt_handle_at, opt_str_arg, opt_usize_arg, pack_json, pair_arg, str_arg,
    unpack_json, usize_arg,
};
use crate::bridge;
use crate::context::ScriptContext;
use crate::host::dispatch::{Answer, Refusal};
use crate::{graph_size, settings, sheet_edit};

/// Version of the `pyst` API, `"MAJOR.MINOR"` (`pyst.__api_version__`, #356).
///
/// Alpha while it is `0.x`: any change of surface (addition or break) bumps the
/// minor. `scripts/versions-aligned.sh` checks it against the frozen snapshot
/// `tests/api-witnesses/v<version>.txt` (see docs/python-and-scripting.md). A
/// test keeps `python/pyst/__init__.py` equal to this.
pub const PYST_API_VERSION: &str = "0.24";

/// The fields that `set_column_meta` accepts, in one place: the error
/// message for an unknown field and the surface test (`tests/frozen_api.rs`,
/// #331) start from this list.
pub(crate) const COLUMN_META_FIELDS: &[&str] = &[
    "role",
    "long_name",
    "unit",
    "comment",
    "display_format",
    "formula",
    "keep_data",
];

/// The operations of this lot (`root`, `resolve`, `column` and `set_column` are
/// the base ones of `dispatch.rs`).
pub(crate) const OPS: &[&str] = &[
    "children",
    "info",
    "values",
    "set_values",
    "undo",
    "redo",
    "save",
    "export_graph",
    "import_file",
    "create_workbook",
    "create_worksheet",
    "create_column",
    "rename",
    "remove",
    "set_column_meta",
    "add_shape",
    "remove_shape",
    "insert_rows",
    "delete_rows",
    "set_column_type",
    "move",
    "duplicate",
    "set_note",
    "transpose_rows",
    "settings",
    "set_settings",
    "graph_size",
];

fn result(value: Value) -> Result<Answer, Refusal> {
    Ok(Answer {
        result: Some(value),
        ..Answer::default()
    })
}

fn done() -> Result<Answer, Refusal> {
    Ok(Answer::default())
}

fn created((id, epoch): (NodeId, u64)) -> Result<Answer, Refusal> {
    result(node_json(id, epoch))
}

/// The column type named on the script side: `numeric`, `datetime` or `mixed`.
fn parse_column_type(name: &str) -> Result<ColumnType, Refusal> {
    match name {
        "numeric" => Ok(ColumnType::Numeric),
        "datetime" => Ok(ColumnType::DateTime),
        "mixed" => Ok(ColumnType::Mixed),
        _ => Err(invalid(
            "unknown column type: use numeric, datetime or mixed",
        )),
    }
}

/// Refuses before copying large arrays or crossing the actor. The cap is the
/// model's, not a second value to keep in agreement.
fn check_value_count(count: usize) -> Result<(), Refusal> {
    let limit = stokesforge_core::column::MAX_COLUMN_ROWS;
    if count > limit {
        return Err(invalid(format!(
            "column length {count} exceeds the limit of {limit} rows"
        )));
    }
    Ok(())
}

fn role_name(role: ColumnRole) -> &'static str {
    match role {
        ColumnRole::X => "x",
        ColumnRole::Y => "y",
        ColumnRole::X2 => "x2",
        ColumnRole::Y2 => "y2",
        ColumnRole::X3 => "x3",
        ColumnRole::Y3 => "y3",
        ColumnRole::X4 => "x4",
        ColumnRole::Y4 => "y4",
        ColumnRole::Z => "z",
        ColumnRole::XError => "x_error",
        ColumnRole::YError => "y_error",
        ColumnRole::Label => "label",
        ColumnRole::None => "none",
    }
}

fn kind_name(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Folder { .. } => "folder",
        NodeKind::Workbook { .. } => "workbook",
        NodeKind::Worksheet { .. } => "worksheet",
        NodeKind::Column(_) => "column",
        NodeKind::Graph { .. } => "graph",
        NodeKind::Note { .. } => "note",
        NodeKind::ScriptSettings { .. } => "script_settings",
        NodeKind::Unknown(_) => "unknown",
    }
}

/// `pyst.info`: the dictionary of a node, detached from the model.
fn info(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let (node, row_count, formula) = bridge::info(context.session(), id, epoch)?;
    let column = node.as_column().map(|column| {
        let meta = column.meta();
        json!({
            "type": match column.column_type() {
                ColumnType::Numeric => "numeric",
                ColumnType::DateTime => "datetime",
                ColumnType::Mixed => "mixed",
            },
            "role": role_name(meta.role),
            "long_name": meta.long_name.as_str(),
            "unit": meta.unit.as_str(),
            "comment": meta.comment.as_str(),
            "x_prime": meta.x_prime.map(enc_f64),
            "display_format": meta.display_format.as_str(),
            // In letters: today's, `#REF` for a read column that is no longer
            // in the sheet (a `#REF` formula is not rewritten).
            "formula": formula,
            "version": column.version(),
        })
    });
    result(json!({
        "name": node.name(),
        "kind": kind_name(node.kind()),
        "parent": node.parent().map(|parent| node_json(parent, epoch)),
        "row_count": row_count,
        "column": column,
    }))
}

/// One mixed cell as JSON: `null` empty, a string, a number or a tagged float.
fn cell_json(cell: &MixedCell) -> Value {
    match cell {
        MixedCell::Empty => Value::Null,
        MixedCell::Number(value) => enc_cell_f64(*value),
        MixedCell::Text(text) => Value::String(text.clone()),
    }
}

/// `pyst.values`: the cells as stored.
fn values(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let (values, version) = bridge::column_values(context.session(), id, epoch)?;
    context.remember_version(id, epoch, version);
    match values {
        ColumnValues::Float(buffer) => Ok(Answer {
            result: Some(json!({ "cells": "float", "version": version })),
            block: Some(buffer),
            warnings: Vec::new(),
        }),
        ColumnValues::Mixed(cells) => {
            let list = Value::Array(cells.iter().map(cell_json).collect());
            let (len, block) = pack_json(&list);
            Ok(Answer {
                result: Some(json!({ "cells": "mixed", "version": version, "json_len": len })),
                block: Some(Arc::new(block)),
                warnings: Vec::new(),
            })
        }
    }
}

/// The cells of `set_values` sent as JSON.
fn decode_cells(list: &Value) -> Result<Vec<MixedCell>, Refusal> {
    let items = list.as_array().ok_or_else(|| malformed("cells"))?;
    check_value_count(items.len())?;
    items
        .iter()
        .map(|item| match item {
            Value::Null => Ok(MixedCell::Empty),
            Value::String(text) => Ok(MixedCell::Text(text.clone())),
            other => dec_cell_f64(other)
                .map(MixedCell::Number)
                .ok_or_else(|| malformed("cell")),
        })
        .collect()
}

fn set_values(context: &ScriptContext, args: &Value, block: Vec<f64>) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let expected = args.get("expected_version").and_then(Value::as_u64);
    let cells = match str_arg(args, "form")? {
        "array" => {
            check_value_count(block.len())?;
            ValueBlock::Float(block)
        }
        "cells" => {
            let list = unpack_json(&block, usize_arg(args, "cells_len")?)?;
            ValueBlock::Mixed(decode_cells(&list)?)
        }
        _ => return Err(malformed("`form`")),
    };
    bridge::set_values(context, id, epoch, cells, expected)?;
    done()
}

/// `pyst.set_column_meta`: the same checks, in the same order, as the
/// embedded surface. `fields` is `[[key, kind, value]]` in the order the script
/// wrote them, `kind` being `str`, `none`, `bool` or `other`.
fn set_column_meta(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let fields = args
        .get("fields")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed("`fields`"))?;
    let mut changes: Vec<(String, Option<String>)> = Vec::new();
    let mut keep_data = false;
    for field in fields {
        let (key, kind, value) = match field.as_array().map(Vec::as_slice) {
            Some([Value::String(key), Value::String(kind), value]) => (key, kind.as_str(), value),
            _ => return Err(malformed("`fields`")),
        };
        if !COLUMN_META_FIELDS.contains(&key.as_str()) {
            return Err(invalid(format!(
                "unknown column metadata field: {key} (accepted: {})",
                COLUMN_META_FIELDS.join(", ")
            )));
        }
        if key == "keep_data" {
            // A bool, not a string: refused otherwise (`True` is the only
            // value that does something).
            if kind != "bool" {
                return Err(invalid("keep_data must be a bool"));
            }
            keep_data = value.as_bool().unwrap_or(false);
            continue;
        }
        let value = match (key.as_str(), kind) {
            ("formula", "none") => None,
            (_, "str") => Some(
                value
                    .as_str()
                    .ok_or_else(|| malformed("`fields`"))?
                    .to_owned(),
            ),
            _ => return Err(invalid(format!("{key} must be a string"))),
        };
        changes.push((key.clone(), value));
    }
    if keep_data
        && !changes
            .iter()
            .any(|(key, value)| key == "formula" && value.is_none())
    {
        return Err(invalid("keep_data=True only goes with formula=None"));
    }
    bridge::set_column_meta(context, id, epoch, changes, keep_data)?;
    done()
}

fn add_shape(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let points = args
        .get("points")
        .and_then(Value::as_array)
        .filter(|points| points.len() == 4)
        .ok_or_else(|| malformed("`points`"))?;
    let point = |index: usize| dec_f64(&points[index]).ok_or_else(|| malformed("`points`"));
    let shape = bridge::ShapeArgs {
        kind: str_arg(args, "kind")?.to_owned(),
        points: (point(0)?, point(1)?, point(2)?, point(3)?),
        panel: pair_arg(args, "panel")?,
        axis: str_arg(args, "axis")?.to_owned(),
        line_color: str_arg(args, "line_color")?.to_owned(),
        line_width: f64_arg(args, "line_width")?,
        fill_color: str_arg(args, "fill_color")?.to_owned(),
    };
    let index = bridge::add_shape(context, id, epoch, &shape)?;
    result(json!({ "index": index }))
}

/// Tags one Script Settings value: `{"k": kind, "v": value}`.
fn settings_json(value: &SettingsValue) -> Value {
    match value {
        SettingsValue::Scalar(scalar) => match scalar {
            Scalar::String(text) => json!({ "k": "str", "v": text }),
            Scalar::Integer(number) => json!({ "k": "int", "v": number }),
            Scalar::Float(number) => json!({ "k": "float", "v": enc_f64(*number) }),
            Scalar::Bool(flag) => json!({ "k": "bool", "v": flag }),
            Scalar::OffsetDateTime(text) => json!({ "k": "offset_datetime", "v": text }),
            Scalar::LocalDateTime(text) => json!({ "k": "local_datetime", "v": text }),
            Scalar::LocalDate(text) => json!({ "k": "date", "v": text }),
            Scalar::LocalTime(text) => json!({ "k": "time", "v": text }),
        },
        SettingsValue::List(items) => {
            json!({ "k": "list", "v": items.iter().map(settings_json).collect::<Vec<_>>() })
        }
        SettingsValue::Map(entries) => json!({
            "k": "map",
            "v": entries
                .iter()
                .map(|(key, item)| json!([key, settings_json(item)]))
                .collect::<Vec<_>>(),
        }),
    }
}

/// The tree a script sent (see [`settings_json`]).
fn settings_value(value: &Value) -> Result<SettingsValue, Refusal> {
    let kind = value
        .get("k")
        .and_then(Value::as_str)
        .ok_or_else(|| malformed("settings value"))?;
    let inner = value.get("v").ok_or_else(|| malformed("settings value"))?;
    let text = || {
        inner
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| malformed("settings text"))
    };
    Ok(match kind {
        "str" => SettingsValue::Scalar(Scalar::String(text()?)),
        "int" => SettingsValue::Scalar(Scalar::Integer(
            inner
                .as_i64()
                .ok_or_else(|| malformed("settings integer"))?,
        )),
        "float" => SettingsValue::Scalar(Scalar::Float(
            dec_f64(inner).ok_or_else(|| malformed("settings float"))?,
        )),
        "bool" => SettingsValue::Scalar(Scalar::Bool(
            inner.as_bool().ok_or_else(|| malformed("settings bool"))?,
        )),
        "offset_datetime" => SettingsValue::Scalar(Scalar::OffsetDateTime(text()?)),
        "local_datetime" => SettingsValue::Scalar(Scalar::LocalDateTime(text()?)),
        "date" => SettingsValue::Scalar(Scalar::LocalDate(text()?)),
        "time" => SettingsValue::Scalar(Scalar::LocalTime(text()?)),
        "list" => SettingsValue::List(
            inner
                .as_array()
                .ok_or_else(|| malformed("settings list"))?
                .iter()
                .map(settings_value)
                .collect::<Result<_, _>>()?,
        ),
        "map" => SettingsValue::Map(
            inner
                .as_array()
                .ok_or_else(|| malformed("settings map"))?
                .iter()
                .map(|entry| match entry.as_array().map(Vec::as_slice) {
                    Some([Value::String(key), item]) => Ok((key.clone(), settings_value(item)?)),
                    _ => Err(malformed("settings map")),
                })
                .collect::<Result<_, _>>()?,
        ),
        _ => return Err(malformed("settings value")),
    })
}

/// `pyst.graph_size`: the lengths in `unit`.
fn graph_size_op(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let unit = graph_size::parse_length_unit(str_arg(args, "unit")?)?;
    let (id, epoch) = handle(args)?;
    let sizes = graph_size::read_sizes(context.session(), id, epoch)?;
    let convert = |points: f64| enc_f64(unit.from_points(points));
    let all = |points: &[f64]| points.iter().copied().map(convert).collect::<Vec<_>>();
    let layers: Vec<Value> = sizes
        .layers
        .iter()
        .flatten()
        .map(|layer| {
            let mut item = Map::new();
            item.insert("panel".into(), json!([layer.panel.0, layer.panel.1]));
            for (name, points) in ["left", "top", "width", "height"]
                .into_iter()
                .zip(layer.frame)
            {
                item.insert(name.into(), convert(points));
            }
            Value::Object(item)
        })
        .collect();
    result(json!({
        "width": convert(sizes.size.0),
        "height": convert(sizes.size.1),
        "plot_widths": all(&sizes.widths),
        "plot_heights": all(&sizes.heights),
        "plot_left": sizes.left.map(convert),
        "plot_top": sizes.top.map(convert),
        "fixed_size": sizes.fixed,
        "layer_placement": if sizes.layers.is_some() { "free" } else { "grid" },
        "layers": layers,
    }))
}

/// `pyst.transpose_rows`: the handles of the linked sheet, its x' column and
/// the columns of the rows.
fn transpose_rows(context: &ScriptContext, args: &Value) -> Result<Answer, Refusal> {
    let (id, epoch) = handle(args)?;
    let rows = args
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed("`rows`"))?;
    check_value_count(rows.len())?;
    let rows = rows
        .iter()
        .map(|row| {
            row.as_u64()
                .and_then(|row| usize::try_from(row).ok())
                .ok_or_else(|| malformed("`rows`"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let made = sheet_edit::transpose_rows(context, id, epoch, rows)?;
    Ok(Answer {
        result: Some(json!({
            "sheet": node_json(made.sheet, epoch),
            "x": node_json(made.x, epoch),
            "columns": made
                .columns
                .into_iter()
                .map(|column| node_json(column, epoch))
                .collect::<Vec<_>>(),
        })),
        warnings: made.warning.into_iter().collect(),
        ..Answer::default()
    })
}

/// Serves one operation of this lot.
pub(crate) fn serve(
    context: &ScriptContext,
    op: &str,
    args: &Value,
    block: Vec<f64>,
) -> Result<Answer, Refusal> {
    let session = context.session();
    match op {
        "children" => {
            let list = bridge::children(session, opt_handle(args)?)?;
            let list = Value::Array(list.into_iter().map(|(id, e)| node_json(id, e)).collect());
            let (len, block) = pack_json(&list);
            Ok(Answer {
                result: Some(json!({ "json_len": len })),
                block: Some(Arc::new(block)),
                warnings: Vec::new(),
            })
        }
        "info" => info(context, args),
        "values" => values(context, args),
        "set_values" => set_values(context, args, block),
        "undo" => result(json!({ "done": bridge::undo(context)? })),
        "redo" => result(json!({ "done": bridge::redo(context)? })),
        "save" => {
            let path = opt_str_arg(args, "path")?;
            bridge::save(context, path.as_deref().map(Path::new))?;
            done()
        }
        "export_graph" => {
            let (id, epoch) = handle(args)?;
            let scale = f64_arg(args, "png_scale")? as f32;
            bridge::export_graph(session, id, epoch, Path::new(str_arg(args, "path")?), scale)?;
            done()
        }
        "import_file" => {
            let recipe = opt_str_arg(args, "recipe")?;
            let sheets = bridge::import_file(
                context,
                Path::new(str_arg(args, "path")?),
                recipe.as_deref(),
            )?;
            result(json!({
                "sheets": sheets.into_iter().map(|(id, e)| node_json(id, e)).collect::<Vec<_>>(),
            }))
        }
        "create_workbook" => {
            let name = opt_str_arg(args, "name")?;
            let parent = opt_handle_at(args, "parent")?;
            created(bridge::create_node(context, parent, |parent| {
                Command::AddEmptyWorkbook { parent, name }
            })?)
        }
        "create_worksheet" => {
            let name = opt_str_arg(args, "name")?;
            let parent = handle_at(args, "workbook")?;
            created(bridge::create_node(context, Some(parent), |book| {
                Command::AddWorksheet { book, name }
            })?)
        }
        "create_column" => {
            let name = opt_str_arg(args, "name")?;
            let column_type = parse_column_type(str_arg(args, "column_type")?)?;
            let parent = handle_at(args, "worksheet")?;
            created(bridge::create_node(context, Some(parent), |sheet| {
                Command::AddColumn {
                    sheet,
                    index: None,
                    name,
                    column: Column::new(column_type),
                }
            })?)
        }
        "rename" => {
            let (id, epoch) = handle(args)?;
            let name = str_arg(args, "name")?.to_owned();
            bridge::mutate_node(context, id, epoch, Command::Rename { id, name })?;
            done()
        }
        "remove" => {
            let (id, epoch) = handle(args)?;
            bridge::mutate_node(context, id, epoch, Command::RemoveNode { id })?;
            done()
        }
        "set_column_meta" => set_column_meta(context, args),
        "add_shape" => add_shape(context, args),
        "remove_shape" => {
            let (id, epoch) = handle(args)?;
            let panel = pair_arg(args, "panel")?;
            let side = bridge::Side::from_name(str_arg(args, "axis")?).ok_or_else(|| {
                bridge::HostError::InvalidValue("unknown axis: use left or right".to_owned())
            })?;
            bridge::remove_shape(context, id, epoch, panel, side, usize_arg(args, "index")?)?;
            done()
        }
        "insert_rows" | "delete_rows" => {
            let (id, epoch) = handle(args)?;
            let (at, count) = (usize_arg(args, "at")?, usize_arg(args, "count")?);
            let insert = op == "insert_rows";
            if insert {
                sheet_edit::check_row_count(count)?;
            }
            sheet_edit::edit_rows(context, id, epoch, at, count, insert)?;
            done()
        }
        "set_column_type" => {
            let column_type = parse_column_type(str_arg(args, "column_type")?)?;
            let (id, epoch) = handle(args)?;
            sheet_edit::change_column_type(context, id, epoch, column_type)?;
            done()
        }
        "move" => {
            let (id, epoch) = handle(args)?;
            let parent = handle_at(args, "parent")?;
            sheet_edit::move_under(context, id, epoch, parent, opt_usize_arg(args, "index")?)?;
            done()
        }
        "duplicate" => {
            let (id, epoch) = handle(args)?;
            let name = opt_str_arg(args, "name")?;
            created((sheet_edit::duplicate_node(context, id, epoch, name)?, epoch))
        }
        "transpose_rows" => transpose_rows(context, args),
        "set_note" => {
            let (id, epoch) = handle(args)?;
            let text = str_arg(args, "text")?.to_owned();
            sheet_edit::set_note_text(context, id, epoch, text)?;
            done()
        }
        "settings" => {
            let (id, epoch) = handle(args)?;
            let tree = settings::read_settings(context, id, epoch)?;
            let (len, block) = pack_json(&settings_json(&tree));
            Ok(Answer {
                result: Some(json!({ "json_len": len })),
                block: Some(Arc::new(block)),
                warnings: Vec::new(),
            })
        }
        "set_settings" => {
            let (id, epoch) = handle(args)?;
            let tree = settings_value(&unpack_json(&block, usize_arg(args, "tree_len")?)?)?;
            settings::write_settings(context, id, epoch, &tree)?;
            done()
        }
        "graph_size" => graph_size_op(context, args),
        other => Err(Refusal::runtime(format!(
            "the host has no operation named {other:?}"
        ))),
    }
}
