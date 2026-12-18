//! Script Settings from a script (#548, lot L4): `pyst.settings` reads the
//! TOML of a Script Settings object as a dict, `pyst.set_settings` writes
//! values into it.
//!
//! The model keeps the raw text; the parsing, the type rules and the editing
//! that keeps comments and order live in `stokesforge_core::script_settings`.
//! Here only the conversion between Python values and the neutral
//! [`SettingsValue`] tree happens, in the script's Python process (the host
//! never holds a Python value, invariant 9). A write is one
//! `SetScriptSettingsText` in the script's single group. Hints (choices,
//! bounds) never refuse a script; a missing key is created and a wrong type
//! is refused, naming the key, with nothing written (decisions U2, U4, U5).
//!
//! The host half ([`read_settings`], [`write_settings`]) is plain Rust and
//! serves the out-of-process runner (`host/ops/surface.rs`), which converts the
//! Python values to [`SettingsValue`] in the child (#639).

use stokesforge_commands::Command;
use stokesforge_core::script_settings::{self, SettingsValue};

use crate::bridge::{self, HostError};
use crate::context::ScriptContext;

/// The stored text and name of a Script Settings object.
fn stored_text(
    snapshot: &stokesforge_session::Snapshot,
    id: stokesforge_core::NodeId,
    epoch: u64,
) -> Result<(String, String), HostError> {
    let node = bridge::checked_node(snapshot, id, epoch)?;
    match node.kind() {
        stokesforge_core::NodeKind::ScriptSettings { text, .. } => {
            Ok((node.name().to_owned(), text.clone()))
        }
        _ => Err(HostError::InvalidValue(format!(
            "{id} is not a Script Settings object"
        ))),
    }
}

/// The settings of a Script Settings object as a neutral tree (see
/// `pyst.settings`).
pub(crate) fn read_settings(
    context: &ScriptContext,
    id: stokesforge_core::NodeId,
    epoch: u64,
) -> Result<SettingsValue, HostError> {
    let snapshot = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?;
    let (name, text) = stored_text(&snapshot, id, epoch)?;
    let doc = script_settings::parse(&text)
        .map_err(|error| HostError::InvalidValue(format!("{name}: {error}")))?;
    Ok(doc.to_values())
}

/// Writes values into a Script Settings object (see `pyst.set_settings`).
pub(crate) fn write_settings(
    context: &ScriptContext,
    id: stokesforge_core::NodeId,
    epoch: u64,
    tree: &SettingsValue,
) -> Result<(), HostError> {
    let snapshot = bridge::write_snapshot(context, id, epoch)?;
    let (name, text) = stored_text(&snapshot, id, epoch)?;
    let updated = script_settings::apply_values(&text, tree)
        .map_err(|error| HostError::InvalidValue(format!("{name}: {error}")))?;
    if !script_settings::same_text(&updated, &text) {
        context
            .session()
            .execute(Command::SetScriptSettingsText { id, text: updated })
            .map_err(HostError::from_session)?;
    }
    Ok(())
}
