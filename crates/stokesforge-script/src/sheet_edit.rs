//! Workbook editing from pyst (#331, batch 2, S5): rows, column type,
//! move, duplication, text of a note.
//!
//! No rule here: each call sends the undoable command that the interface
//! also uses (`InsertRows`, `DeleteRows`, `SetColumnType`, `Move`,
//! `DuplicateWorksheet`/`InsertCopy`, `SetNoteText`), in the script's
//! undoable group. Handles are revalidated under the reservation.
//! A column write by the script updates the version it had read of that
//! column: its following writes do not refuse themselves.
//!
//! The logic is plain Rust over the host context, served to the out-of-process
//! runner by `host/ops/surface.rs` (#639).

use stokesforge_commands::Command;
use stokesforge_core::{same_name_ignoring_case, x_prime_left_out, ColumnType, NodeCopy, NodeId};

use crate::bridge::{self, HostError};
use crate::context::ScriptContext;

/// The columns of worksheet `sheet` (the ones that rows touch).
fn sheet_columns(
    context: &ScriptContext,
    sheet: NodeId,
    epoch: u64,
) -> Result<Vec<NodeId>, HostError> {
    let snapshot = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?;
    Ok(bridge::checked_node(&snapshot, sheet, epoch)?
        .children()
        .iter()
        .copied()
        .filter(|id| {
            snapshot
                .tree
                .node(*id)
                .is_some_and(|node| node.as_column().is_some())
        })
        .collect())
}

/// Inserts (`insert`) or deletes rows at the worksheet level.
pub(crate) fn edit_rows(
    context: &ScriptContext,
    sheet: NodeId,
    epoch: u64,
    at: usize,
    count: usize,
    insert: bool,
) -> Result<(), HostError> {
    let snapshot = bridge::write_snapshot(context, sheet, epoch)?;
    if !bridge::checked_node(&snapshot, sheet, epoch)?
        .kind()
        .is_worksheet()
    {
        return Err(HostError::InvalidValue(format!(
            "{sheet} is not a worksheet"
        )));
    }
    // The model silently ignores a range outside all the columns; for a
    // script, that is a typo that is better reported.
    let rows = sheet_columns(context, sheet, epoch)?
        .into_iter()
        .filter_map(|id| snapshot.tree.node(id)?.as_column().map(|c| c.len()))
        .max()
        .unwrap_or(0);
    if (insert && at > rows) || (!insert && at >= rows) {
        return Err(HostError::InvalidValue(format!(
            "row {at} is outside the worksheet, which has {rows} rows"
        )));
    }
    let command = if insert {
        Command::InsertRows { sheet, at, count }
    } else {
        Command::DeleteRows { sheet, at, count }
    };
    context
        .session()
        .execute(command)
        .map_err(HostError::from_session)?;
    for column in sheet_columns(context, sheet, epoch)? {
        bridge::retain_written_version(context, column, epoch)?;
    }
    Ok(())
}

/// Refuses a row count above the model's cap, before any command.
pub(crate) fn check_row_count(count: usize) -> Result<(), HostError> {
    let limit = stokesforge_core::column::MAX_COLUMN_ROWS;
    if count > limit {
        return Err(HostError::InvalidValue(format!(
            "row count {count} exceeds the limit of {limit} rows"
        )));
    }
    Ok(())
}

/// Changes a column's type (see `pyst.set_column_type`).
pub(crate) fn change_column_type(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    column_type: ColumnType,
) -> Result<(), HostError> {
    let snapshot = bridge::write_snapshot(context, id, epoch)?;
    if bridge::checked_node(&snapshot, id, epoch)?
        .as_column()
        .is_none()
    {
        return Err(HostError::InvalidValue(format!("{id} is not a column")));
    }
    context
        .session()
        .execute(Command::SetColumnType {
            column: id,
            column_type,
        })
        .map_err(HostError::from_session)?;
    bridge::retain_written_version(context, id, epoch)
}

/// Moves an object under `parent` (see `pyst.move`).
pub(crate) fn move_under(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    parent: (NodeId, u64),
    index: Option<usize>,
) -> Result<(), HostError> {
    let (parent_id, parent_epoch) = parent;
    let snapshot = bridge::write_snapshot(context, id, epoch)?;
    let target = bridge::checked_node(&snapshot, parent_id, parent_epoch)?;
    let node = bridge::checked_node(&snapshot, id, epoch)?;
    let others = target.children().len() - usize::from(node.parent() == Some(parent_id));
    context
        .session()
        .execute(Command::Move {
            id,
            new_parent: parent_id,
            index: index.unwrap_or(others),
        })
        .map(|_| ())
        .map_err(HostError::from_session)
}

/// The first free "<name> copy N" among `parent`'s children.
fn free_copy_name(
    snapshot: &stokesforge_session::Snapshot,
    parent: NodeId,
    origin: &str,
) -> String {
    let taken = |name: &str| {
        snapshot
            .tree
            .children(parent)
            .unwrap_or_default()
            .iter()
            .any(|id| {
                snapshot
                    .tree
                    .node(*id)
                    .is_some_and(|node| same_name_ignoring_case(node.name(), name))
            })
    };
    (1u64..)
        .map(|number| format!("{origin} copy {number}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| origin.to_owned())
}

/// Duplicates an object in the same parent and returns the copy (see
/// `pyst.duplicate`).
pub(crate) fn duplicate_node(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    name: Option<String>,
) -> Result<NodeId, HostError> {
    let snapshot = bridge::write_snapshot(context, id, epoch)?;
    let node = bridge::checked_node(&snapshot, id, epoch)?;
    let parent = node
        .parent()
        .ok_or_else(|| HostError::InvalidValue("the project root cannot be duplicated".into()))?;
    let name = name.unwrap_or_else(|| free_copy_name(&snapshot, parent, node.name()));
    let command = if node.kind().is_worksheet() {
        Command::DuplicateWorksheet { sheet: id, name }
    } else {
        Command::InsertCopy {
            parent,
            copy: NodeCopy::capture(&snapshot.tree, id).map_err(HostError::from_core)?,
            name,
        }
    };
    let before = snapshot.tree.children(parent).unwrap_or_default().to_vec();
    context
        .session()
        .execute(command)
        .map_err(HostError::from_session)?;
    // Under the script's macro, nobody else writes: the child that
    // appeared is the copy.
    let after = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?;
    after
        .tree
        .children(parent)
        .unwrap_or_default()
        .iter()
        .copied()
        .find(|child| !before.contains(child))
        .ok_or_else(|| HostError::InvalidValue("the copy was not created".into()))
}

/// What `pyst.transpose_rows` returns.
pub(crate) struct Transposed {
    /// The linked sheet "Sourceᵀ".
    pub(crate) sheet: NodeId,
    /// Its x' column.
    pub(crate) x: NodeId,
    /// The column of each row asked for, in that order.
    pub(crate) columns: Vec<NodeId>,
    /// The x' column holds column numbers: a script must not read them as X.
    pub(crate) warning: Option<String>,
}

/// Creates or completes the linked transposed sheet of `source` (see
/// `pyst.transpose_rows`).
pub(crate) fn transpose_rows(
    context: &ScriptContext,
    source: NodeId,
    epoch: u64,
    rows: Vec<usize>,
) -> Result<Transposed, HostError> {
    let snapshot = bridge::write_snapshot(context, source, epoch)?;
    if !bridge::checked_node(&snapshot, source, epoch)?
        .kind()
        .is_worksheet()
    {
        return Err(HostError::InvalidValue(format!(
            "{source} is not a worksheet"
        )));
    }
    // The model reads a row past the end as missing values: for a script, that
    // is a typo.
    let count = sheet_columns(context, source, epoch)?
        .into_iter()
        .filter_map(|id| snapshot.tree.node(id)?.as_column().map(|c| c.len()))
        .max()
        .unwrap_or(0);
    if let Some(row) = rows.iter().find(|row| **row >= count) {
        return Err(HostError::InvalidValue(format!(
            "row {row} is outside the worksheet, which has {count} rows"
        )));
    }
    if let Some((letter, name)) = x_prime_left_out(&snapshot.tree, source) {
        return Err(HostError::InvalidValue(format!(
            "cannot transpose: column {letter} ({name}) has an x' value but not the role Y, \
             so it would be left out"
        )));
    }
    context
        .session()
        .execute(Command::TransposeRows {
            source,
            rows: rows.clone(),
        })
        .map_err(HostError::from_session)?;
    let tree = context
        .session()
        .snapshot()
        .map_err(HostError::from_session)?
        .tree;
    let missing = || HostError::InvalidValue("the transposed columns were not created".into());
    let (sheet, link) = tree.transposed_from(source).ok_or_else(missing)?;
    let columns = link
        .row_columns(&tree, &rows)
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(missing)?;
    let warning = link.is_index_mode().then(|| {
        "the worksheet has no x' value: the x column of the transposed sheet holds column numbers"
            .to_owned()
    });
    for column in sheet_columns(context, sheet, epoch)? {
        bridge::retain_written_version(context, column, epoch)?;
    }
    Ok(Transposed {
        sheet,
        x: link.x_column,
        columns,
        warning,
    })
}

/// Replaces a note's text (see `pyst.set_note`).
pub(crate) fn set_note_text(
    context: &ScriptContext,
    id: NodeId,
    epoch: u64,
    text: String,
) -> Result<(), HostError> {
    bridge::mutate_node(context, id, epoch, Command::SetNoteText { id, text })
}
