//! How values cross the channel (#639, lot L3a): the Rust half of
//! `python/pyst/_values.py`.
//!
//! - a **handle** is `{"id", "epoch"}`;
//! - a **float** is a JSON number, except NaN and the infinities, which are the
//!   strings `"nan"`, `"inf"`, `"-inf"`; in a list of cells a string is a text, so
//!   there they are `{"f": ...}` ([`enc_cell_f64`]). The header of protocol 1
//!   holds no non-finite number, and `null` is never a NaN (`None`, `""`, NaN and
//!   `-0.0` stay four different cells);
//! - a **list** that can be long travels as JSON bytes packed in the block
//!   ([`pack_json`], [`unpack_json`]): the header is capped at 1 MiB.

use serde_json::{json, Value};
use stokesforge_core::NodeId;

use crate::host::dispatch::Refusal;
use crate::wire::{block_len_for_bytes, pack_bytes, unpack_bytes};

/// A refused value (`InvalidValueError`).
pub(crate) fn invalid(message: impl Into<String>) -> Refusal {
    Refusal {
        kind: "invalid_value",
        message: message.into(),
    }
}

/// A call that does not read as it should: the runner's bug, not the script's.
pub(crate) fn malformed(what: &str) -> Refusal {
    Refusal::runtime(format!("the call has no valid {what}"))
}

/// A float as the header can say it: a number, or `"nan"`, `"inf"`, `"-inf"`
/// (the convention of every lot; `-0.0` is the number `-0.0`).
pub(crate) fn enc_f64(value: f64) -> Value {
    if value.is_nan() {
        json!("nan")
    } else if value == f64::INFINITY {
        json!("inf")
    } else if value == f64::NEG_INFINITY {
        json!("-inf")
    } else {
        json!(value)
    }
}

/// The float a header holds (see [`enc_f64`]).
pub(crate) fn dec_f64(value: &Value) -> Option<f64> {
    match value.as_str() {
        Some("nan") => Some(f64::NAN),
        Some("inf") => Some(f64::INFINITY),
        Some("-inf") => Some(f64::NEG_INFINITY),
        Some(_) => None,
        None => value.as_f64(),
    }
}

/// A float **cell**: a string is a text there, so the non-finite ones are
/// `{"f": "nan" | "inf" | "-inf"}`.
pub(crate) fn enc_cell_f64(value: f64) -> Value {
    match enc_f64(value) {
        Value::String(tag) => json!({ "f": tag }),
        number => number,
    }
}

/// The float of a number cell (see [`enc_cell_f64`]).
pub(crate) fn dec_cell_f64(value: &Value) -> Option<f64> {
    match value.get("f") {
        Some(tag) => dec_f64(tag),
        None if value.is_number() => value.as_f64(),
        None => None,
    }
}

/// `{"id", "epoch"}`.
pub(crate) fn node_json(id: NodeId, epoch: u64) -> Value {
    json!({ "id": id.raw(), "epoch": epoch })
}

/// The handle held by an object `{"id", "epoch"}`.
pub(crate) fn node_of(value: &Value) -> Result<(NodeId, u64), Refusal> {
    let field = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| malformed(&format!("`{name}`")))
    };
    Ok((NodeId::from_raw(field("id")?), field("epoch")?))
}

/// The primary handle of a call: `id` and `epoch` at the top of the arguments.
pub(crate) fn handle(args: &Value) -> Result<(NodeId, u64), Refusal> {
    node_of(args)
}

/// The primary handle, when the call carries one.
pub(crate) fn opt_handle(args: &Value) -> Result<Option<(NodeId, u64)>, Refusal> {
    if args.get("id").is_none() {
        return Ok(None);
    }
    handle(args).map(Some)
}

/// A handle under `key` of the arguments.
pub(crate) fn handle_at(args: &Value, key: &str) -> Result<(NodeId, u64), Refusal> {
    node_of(
        args.get(key)
            .ok_or_else(|| malformed(&format!("`{key}`")))?,
    )
}

/// A handle under `key`, absent or `null` meaning none.
pub(crate) fn opt_handle_at(args: &Value, key: &str) -> Result<Option<(NodeId, u64)>, Refusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => node_of(value).map(Some),
    }
}

/// A text argument.
pub(crate) fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| malformed(&format!("`{key}`")))
}

/// A text argument that may be absent or `null`.
pub(crate) fn opt_str_arg(args: &Value, key: &str) -> Result<Option<String>, Refusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(malformed(&format!("`{key}`"))),
    }
}

/// An unsigned argument.
pub(crate) fn usize_arg(args: &Value, key: &str) -> Result<usize, Refusal> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| malformed(&format!("`{key}`")))
}

/// An unsigned argument that may be absent or `null`.
pub(crate) fn opt_usize_arg(args: &Value, key: &str) -> Result<Option<usize>, Refusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => usize_arg(args, key).map(Some),
    }
}

/// A float argument (see [`enc_f64`]).
pub(crate) fn f64_arg(args: &Value, key: &str) -> Result<f64, Refusal> {
    args.get(key)
        .and_then(dec_f64)
        .ok_or_else(|| malformed(&format!("`{key}`")))
}

/// A `[row, column]` argument.
pub(crate) fn pair_arg(args: &Value, key: &str) -> Result<(usize, usize), Refusal> {
    let pair = args
        .get(key)
        .and_then(Value::as_array)
        .filter(|pair| pair.len() == 2)
        .ok_or_else(|| malformed(&format!("`{key}`")))?;
    let part = |value: &Value| {
        value
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
            .ok_or_else(|| malformed(&format!("`{key}`")))
    };
    Ok((part(&pair[0])?, part(&pair[1])?))
}

/// A JSON value as the bytes of a block: `(length in bytes, block)`.
pub(crate) fn pack_json(value: &Value) -> (usize, Vec<f64>) {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    (bytes.len(), pack_bytes(&bytes))
}

/// The JSON value held by the first `len` bytes of a block.
pub(crate) fn unpack_json(block: &[f64], len: usize) -> Result<Value, Refusal> {
    if block_len_for_bytes(len) > block.len() {
        return Err(malformed("block"));
    }
    serde_json::from_slice(&unpack_bytes(block, len))
        .map_err(|error| Refusal::runtime(format!("the call's block is not JSON: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_floats_json_cannot_say_survive_bit_for_bit() {
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.0,
            0.0,
            1.5,
            f64::MIN_POSITIVE,
            1e300,
        ] {
            for (encode, decode) in [
                (
                    enc_f64 as fn(f64) -> Value,
                    dec_f64 as fn(&Value) -> Option<f64>,
                ),
                (enc_cell_f64, dec_cell_f64),
            ] {
                let text = serde_json::to_string(&encode(value)).unwrap();
                assert!(!text.contains("null"), "{value}: {text}");
                let back = decode(&serde_json::from_str(&text).unwrap()).unwrap();
                assert_eq!(back.to_bits(), value.to_bits(), "{value}: {text}");
            }
        }
    }

    #[test]
    fn a_json_list_round_trips_through_a_block() {
        let value = json!([null, "", "μ\nλ", 12.5, { "f": "nan" }]);
        let (len, block) = pack_json(&value);
        assert_eq!(block.len(), block_len_for_bytes(len));
        assert_eq!(unpack_json(&block, len).unwrap(), value);
        assert!(unpack_json(&block, len + 64).is_err());
    }
}
