//! The write of an extension's declared result (#616): one request, one
//! undoable history entry named after the extension, one interruptible
//! recalculation.
//!
//! The extension read columns at the start of its gesture and now sends what it
//! computed. Everything it assumed travels in the request (epoch, version of
//! each column read) and is checked **here**, by the actor, before any write
//! (invariant of F6): a refusal leaves the model, the history and every version
//! untouched. The write itself is a macro labelled
//! [`HistoryLabel::Extension`] made only of existing commands (invariant 1):
//! `AddColumn` (the notes of a new column ride inside its `Column`), `SetCells`
//! with `expected_version`, and `SetColumnMeta` for the notes of an existing
//! column. The renaming of an untouched import sheet and the binding of kept
//! formulas fold into the same entry, as for any gesture.
//!
//! **Rows** (#767). A write may carry rows of a worksheet the extension read
//! ([`ExtensionRow`]): they are checked by their **values** and transposed
//! first, by `TransposeRows`, into the linked sheet "Sourceᵀ" (created, or
//! reused with its "Row N" columns), in the same entry. New columns
//! ([`NewColumnSheet::RowsOf`]) and notes then go to that sheet: a row has no
//! other way in.
//!
//! **Follow-up** ([`FollowUp`], #617): the caller may attach a closure that,
//! once the columns are written and **inside the same macro**, builds more
//! commands from the tree as it then stands and the identifiers of the columns
//! created (plot the result, hide the source, rescale the axes). They land in
//! the same history entry, so one Ctrl+Z undoes data and graphs together. Only
//! plot-spec commands are accepted; the session knows no rendering and the
//! closure is built by the application state, never from a Python object.
//!
//! The reply leaves as soon as the entry is closed; the formulas are then
//! recalculated once, interruptibly. A Stop undoes the whole entry. A panic
//! while applying aborts the macro and answers [`ExtensionWriteError::Panicked`];
//! a panic during the recalculation keeps the entry, recomputes everything and
//! frees the gauge. The actor survives both.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use stokesforge_commands::{Command, CommandError, History, HistoryLabel};
use stokesforge_core::{
    read_row, same_cells, Column, ColumnMeta, ColumnRole, ColumnType, ExtensionNoteEntry, NodeId,
    NodeKind, NoteValue, Project, Tree, ValueBlock,
};

use crate::actor::{bind_kept_formulas, purge_orphaned_geometries, RawWatch};
use crate::error::SessionError;
use crate::gauge::{RecalcEnd, RecalcGauge};
use crate::recalc::Recalculator;
use crate::snapshot::{BoundReport, Revision};
use crate::WindowGeometry;

/// The notes of one extension about one column: setting name to value.
pub type NoteEntry = ExtensionNoteEntry;

/// What an extension sends back at the end of its gesture.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionWrite {
    /// Name of the extension: the label of the history entry and the key of
    /// its entry in the column notes.
    pub extension: String,
    /// `Snapshot::epoch` seen when the gesture started.
    pub epoch: u64,
    /// The columns the extension read, with `Column::version()` as seen at the
    /// start of the gesture. Every column written or annotated must be here.
    pub reads: Vec<(NodeId, u64)>,
    /// The rows the extension read, transposed by the write.
    pub rows: Vec<ExtensionRow>,
    /// Columns to create (at the end of their sheet).
    pub new_columns: Vec<NewExtensionColumn>,
    /// Columns whose values are replaced from row 0.
    pub overwrites: Vec<ExtensionOverwrite>,
    /// Notes to store on existing columns.
    pub notes: Vec<ExtensionNotesWrite>,
    /// More commands to run in the same entry once the columns are written.
    pub follow_up: Option<FollowUp>,
}

/// Builds the commands of a write's follow-up from the tree after the columns
/// were written and the identifiers of the columns created, in the order of
/// `new_columns`. Runs on the actor, inside the write's macro: it must be
/// quick, and a panic is an [`ExtensionWriteError::Panicked`] that keeps
/// nothing.
///
/// Only `EditPlotSpec` and `SetPlotSpec` are accepted; anything else refuses
/// the whole write ([`ExtensionWriteError::FollowUpRefused`]). Two follow-ups
/// are equal when they are the same closure (`Arc::ptr_eq`): the write stays
/// `Clone` for the client's retries.
#[derive(Clone)]
pub struct FollowUp(Arc<FollowUpFn>);

type FollowUpFn = dyn Fn(&Tree, &[NodeId]) -> Vec<Command> + Send + Sync;

impl FollowUp {
    /// Wraps a closure.
    pub fn new(build: impl Fn(&Tree, &[NodeId]) -> Vec<Command> + Send + Sync + 'static) -> Self {
        FollowUp(Arc::new(build))
    }

    fn commands(&self, tree: &Tree, created: &[NodeId]) -> Vec<Command> {
        (self.0)(tree, created)
    }
}

impl std::fmt::Debug for FollowUp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FollowUp(..)")
    }
}

impl PartialEq for FollowUp {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A row of a worksheet the extension read (#767).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionRow {
    /// The worksheet the row was read from.
    pub sheet: NodeId,
    /// The row, 0 = the first.
    pub row: usize,
    /// The values as read (`stokesforge_core::read_row(..).y`): the write is
    /// refused if the row no longer holds them.
    pub values: Vec<f64>,
    /// The extension's whole entry about the column "Row N" of the linked
    /// sheet, like [`ExtensionNotesWrite::entry`]; `None` leaves it.
    pub notes: Option<NoteEntry>,
}

/// The worksheet that receives a new column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewColumnSheet {
    /// This worksheet.
    Sheet(NodeId),
    /// The linked transposed sheet of this worksheet, for which the write
    /// must carry rows (it may not exist yet).
    RowsOf(NodeId),
}

/// A column to create: its name is the extension's declared name, kept as the
/// column's long name (the short name is the automatic letter).
#[derive(Debug, Clone, PartialEq)]
pub struct NewExtensionColumn {
    /// Worksheet that receives the column.
    pub sheet: NewColumnSheet,
    /// Declared name, stored as the long name.
    pub name: String,
    /// Values, `NaN` for a missing one.
    pub values: Vec<f64>,
    /// Notes of this extension about the new column.
    pub notes: Option<NoteEntry>,
}

/// New values for an existing numeric column.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionOverwrite {
    /// Column to write.
    pub column: NodeId,
    /// New values from row 0; fewer rows than the column has is refused.
    pub values: Vec<f64>,
}

/// The notes of this extension about an existing column.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionNotesWrite {
    /// Annotated column.
    pub column: NodeId,
    /// The extension's whole entry: it replaces the previous one; empty
    /// removes it.
    pub entry: NoteEntry,
}

/// Result of a write that went through.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionWriteOutcome {
    /// Revision after the write (the end of the recalculation adds one).
    pub revision: Revision,
    /// Identifiers of the created columns, in the order of `new_columns`.
    pub created: Vec<NodeId>,
}

/// Why a column cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWritableReason {
    /// A mixed column (numbers and texts).
    Mixed,
    /// A formula column: its values come from the formula.
    Formula,
    /// An output column of an analysis calculation.
    AnalysisOutput,
    /// Not a column, or not a column a user can address.
    NotAColumn,
}

impl std::fmt::Display for NotWritableReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotWritableReason::Mixed => "mixed column",
            NotWritableReason::Formula => "formula column",
            NotWritableReason::AnalysisOutput => "analysis output column",
            NotWritableReason::NotAColumn => "not a column",
        })
    }
}

/// Refusal or failure of an extension write.
///
/// Not `Clone`/`PartialEq` by derive (`SessionError` is neither); `PartialEq`
/// is written by hand and treats two `Session` errors as equal only when both
/// are [`SessionError::Disconnected`].
#[derive(Debug, thiserror::Error)]
pub enum ExtensionWriteError {
    /// The project was replaced since the gesture started.
    #[error("the project was replaced since the extension started")]
    StaleEpoch,
    /// What the extension read changed since the gesture started.
    #[error("{column} changed since the extension read it")]
    StaleRead {
        /// The column that changed (or is gone); for a row, its worksheet.
        column: NodeId,
    },
    /// Another client holds an open macro: retry later.
    #[error("another change is in progress")]
    Busy,
    /// A written or annotated column was not among the columns read.
    #[error("column {column} was not read by the extension")]
    Unseen {
        /// The unseen column.
        column: NodeId,
    },
    /// The column cannot receive values.
    #[error("column {column} cannot be written: {reason}")]
    NotWritable {
        /// The refused column.
        column: NodeId,
        /// Why.
        reason: NotWritableReason,
    },
    /// The target of a new column is not a worksheet an extension can use.
    #[error("{node} is not a worksheet")]
    NotASheet {
        /// The refused node.
        node: NodeId,
    },
    /// The new values are fewer than the rows the column has.
    #[error("column {column} has {len} rows, the result has only {new_len}")]
    Shortening {
        /// The column.
        column: NodeId,
        /// Its rows now.
        len: usize,
        /// Rows of the result.
        new_len: usize,
    },
    /// The follow-up built a command that is not a plot-spec edit.
    #[error("the follow-up of the write built a command that is not allowed: {command}")]
    FollowUpRefused {
        /// Kind of the refused command.
        command: String,
    },
    /// A note number is NaN or infinite.
    #[error("a note number is not finite")]
    NonFinite,
    /// The write panicked in the actor; nothing was kept.
    #[error("the write failed unexpectedly")]
    Panicked,
    /// The session itself failed (actor gone, a command refused).
    #[error(transparent)]
    Session(SessionError),
}

impl PartialEq for ExtensionWriteError {
    fn eq(&self, other: &Self) -> bool {
        use ExtensionWriteError as E;
        match (self, other) {
            (E::StaleEpoch, E::StaleEpoch)
            | (E::Busy, E::Busy)
            | (E::NonFinite, E::NonFinite)
            | (E::Panicked, E::Panicked) => true,
            (E::FollowUpRefused { command: a }, E::FollowUpRefused { command: b }) => a == b,
            (E::StaleRead { column: a }, E::StaleRead { column: b })
            | (E::Unseen { column: a }, E::Unseen { column: b }) => a == b,
            (
                E::NotWritable {
                    column: a,
                    reason: ra,
                },
                E::NotWritable {
                    column: b,
                    reason: rb,
                },
            ) => a == b && ra == rb,
            (E::NotASheet { node: a }, E::NotASheet { node: b }) => a == b,
            (
                E::Shortening {
                    column: a,
                    len: la,
                    new_len: na,
                },
                E::Shortening {
                    column: b,
                    len: lb,
                    new_len: nb,
                },
            ) => a == b && la == lb && na == nb,
            (E::Session(SessionError::Disconnected), E::Session(SessionError::Disconnected)) => {
                true
            }
            _ => false,
        }
    }
}

/// What the actor lends to one extension write.
pub(crate) struct Env<'a> {
    pub project: &'a mut Project,
    pub history: &'a mut History,
    pub formulas: &'a mut Recalculator,
    pub bound: &'a mut BoundReport,
    pub revision: &'a mut Revision,
    pub epoch: u64,
    pub geometries: &'a mut HashMap<NodeId, WindowGeometry>,
    pub geometry_revision: &'a mut u64,
    pub gauge: &'a Arc<RecalcGauge>,
}

/// The column a note goes to.
#[derive(Clone, Copy)]
enum NoteTarget {
    Column(NodeId),
    /// The column "Row N" of the linked sheet, known once the rows are
    /// transposed.
    Row {
        sheet: NodeId,
        row: usize,
    },
}

/// A row to transpose, with the values the extension read in it.
type ReadRow = (usize, Vec<f64>);

/// One checked step of the write.
enum Op {
    Transpose {
        source: NodeId,
        rows: Vec<ReadRow>,
    },
    Add {
        sheet: NewColumnSheet,
        column: Box<Column>,
    },
    Overwrite {
        column: NodeId,
        values: Vec<f64>,
        version: u64,
    },
    Notes {
        target: NoteTarget,
        entry: NoteEntry,
    },
}

/// What the macro left once closed.
struct Applied {
    created: Vec<NodeId>,
    recorded: bool,
    bound_now: u64,
}

/// Serves one request: checks, applies, replies, recalculates.
pub(crate) fn serve(
    write: ExtensionWrite,
    env: &mut Env<'_>,
    reply: Sender<Result<ExtensionWriteOutcome, ExtensionWriteError>>,
) {
    let ops = match check(&write, env) {
        Ok(ops) => ops,
        Err(error) => {
            let _ = reply.send(Err(error));
            return;
        }
    };
    if ops.is_empty() {
        let _ = reply.send(Ok(ExtensionWriteOutcome {
            revision: *env.revision,
            created: Vec::new(),
        }));
        return;
    }

    let applied = catch_unwind(AssertUnwindSafe(|| {
        apply(&write.extension, &ops, write.follow_up.as_ref(), env)
    }));
    let applied = match applied {
        Ok(Ok(applied)) => applied,
        Ok(Err(error)) => {
            // A command refused in the middle: the macro was aborted.
            *env.revision += 1;
            env.formulas.run(env.project);
            let _ = reply.send(Err(error));
            return;
        }
        Err(_) => {
            recover_after_panic(env);
            *env.revision += 1;
            let _ = reply.send(Err(ExtensionWriteError::Panicked));
            return;
        }
    };
    if !applied.recorded {
        let _ = reply.send(Ok(ExtensionWriteOutcome {
            revision: *env.revision,
            created: applied.created,
        }));
        return;
    }

    *env.revision += 1;
    let id = env.gauge.begin();
    let _ = reply.send(Ok(ExtensionWriteOutcome {
        revision: *env.revision,
        created: applied.created,
    }));
    let stop_gauge = Arc::clone(env.gauge);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let completed = env
            .formulas
            .run_interruptible(env.project, move || stop_gauge.stop_requested(id));
        let mut end = RecalcEnd::Done;
        if !completed {
            // Stop: undo the whole entry like Ctrl+Z, then recalculate what
            // the interrupted pass may have rewritten.
            if matches!(env.history.undo(env.project), Ok(true)) {
                end = RecalcEnd::Stopped;
                env.bound.retract(applied.bound_now);
            }
            env.formulas.run(env.project);
        }
        end
    }));
    let end = match outcome {
        Ok(end) => end,
        Err(_) => {
            // The entry stands; the pass is redone from scratch.
            recover_after_panic(env);
            RecalcEnd::Done
        }
    };
    if purge_orphaned_geometries(env.project, env.geometries) {
        *env.geometry_revision += 1;
    }
    *env.revision += 1;
    env.gauge.finish(id, end);
}

/// After a panic: close every open macro by aborting it, forget what the
/// recalculation believed it had evaluated and recompute everything.
fn recover_after_panic(env: &mut Env<'_>) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        while env.history.in_macro() {
            if env.history.abort_macro(env.project).is_err() {
                break;
            }
        }
        env.formulas.forget();
        env.formulas.run(env.project);
    }));
}

/// Every refusal, before the first write. The order is stable: busy, epoch,
/// read versions, row values and sheets, unseen columns, target sheets,
/// writable columns and shortening, notes.
fn check(write: &ExtensionWrite, env: &Env<'_>) -> Result<Vec<Op>, ExtensionWriteError> {
    use ExtensionWriteError as E;
    if env.history.in_macro() {
        return Err(E::Busy);
    }
    if write.epoch != env.epoch {
        return Err(E::StaleEpoch);
    }
    let tree = env.project.tree();
    let mut read: HashMap<NodeId, u64> = HashMap::new();
    for (id, version) in &write.reads {
        match tree.node(*id).and_then(|node| node.as_column()) {
            Some(column) if column.version() == *version => {
                read.insert(*id, *version);
            }
            _ => return Err(E::StaleRead { column: *id }),
        }
    }
    for row in &write.rows {
        let now = read_row(tree, row.sheet, row.row)
            .map_err(|error| E::Session(SessionError::Command(CommandError::from(error))))?;
        if !now.same_values(&row.values) {
            return Err(E::StaleRead { column: row.sheet });
        }
        if !is_usable_sheet(env.project, row.sheet) {
            return Err(E::NotASheet { node: row.sheet });
        }
    }
    // A column named twice: the last statement wins.
    let overwrites = last_wins(&write.overwrites, |o| o.column);
    let notes = last_wins(&write.notes, |n| n.column);
    for column in overwrites
        .iter()
        .map(|o| o.column)
        .chain(notes.iter().map(|n| n.column))
    {
        if !read.contains_key(&column) {
            return Err(E::Unseen { column });
        }
    }
    for new in &write.new_columns {
        let (node, usable) = match new.sheet {
            NewColumnSheet::Sheet(sheet) => (sheet, is_usable_sheet(env.project, sheet)),
            NewColumnSheet::RowsOf(source) => {
                (source, write.rows.iter().any(|row| row.sheet == source))
            }
        };
        if !usable {
            return Err(E::NotASheet { node });
        }
    }
    for overwrite in &overwrites {
        let column = overwrite.column;
        let not_writable = |reason| E::NotWritable { column, reason };
        let Some(node) = tree.node(column).and_then(|node| node.as_column()) else {
            return Err(not_writable(NotWritableReason::NotAColumn));
        };
        if tree
            .parent(column)
            .ok()
            .flatten()
            .is_some_and(|sheet| !is_usable_sheet(env.project, sheet))
        {
            return Err(not_writable(NotWritableReason::NotAColumn));
        }
        // Formula and analysis output first: their values are often of a
        // mixed type, and the reason that matters is where they come from.
        if node.meta().formula.is_some() {
            return Err(not_writable(NotWritableReason::Formula));
        }
        if tree.calculation_of_column(column).is_some() {
            return Err(not_writable(NotWritableReason::AnalysisOutput));
        }
        if node.column_type() == ColumnType::Mixed {
            return Err(not_writable(NotWritableReason::Mixed));
        }
        if overwrite.values.len() < node.len() {
            return Err(E::Shortening {
                column,
                len: node.len(),
                new_len: overwrite.values.len(),
            });
        }
    }
    for note in &notes {
        if tree
            .node(note.column)
            .and_then(|node| node.as_column())
            .is_none()
        {
            return Err(E::NotWritable {
                column: note.column,
                reason: NotWritableReason::NotAColumn,
            });
        }
    }
    let finite = |entry: &NoteEntry| {
        entry
            .values()
            .all(|value| !matches!(value, NoteValue::Number(n) if !n.is_finite()))
    };
    if notes.iter().any(|n| !finite(&n.entry))
        || write
            .rows
            .iter()
            .any(|r| r.notes.as_ref().is_some_and(|entry| !finite(entry)))
        || write
            .new_columns
            .iter()
            .any(|n| n.notes.as_ref().is_some_and(|entry| !finite(entry)))
    {
        return Err(E::NonFinite);
    }

    // The rows first: the targets and notes below live in their sheets.
    let mut transposed: Vec<(NodeId, Vec<ReadRow>)> = Vec::new();
    for row in &write.rows {
        match transposed
            .iter_mut()
            .find(|(source, _)| *source == row.sheet)
        {
            Some((_, rows)) => rows.push((row.row, row.values.clone())),
            None => transposed.push((row.sheet, vec![(row.row, row.values.clone())])),
        }
    }
    let mut ops: Vec<Op> = transposed
        .into_iter()
        .map(|(source, rows)| Op::Transpose { source, rows })
        .collect();
    for new in &write.new_columns {
        let mut meta = ColumnMeta {
            role: ColumnRole::Y,
            long_name: new.name.clone(),
            ..Default::default()
        };
        if let Some(entry) = new.notes.as_ref().filter(|entry| !entry.is_empty()) {
            meta.extension_notes = BTreeMap::from([(write.extension.clone(), entry.clone())]);
        }
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(new.values.clone()),
            meta,
        )
        .map_err(|error| E::Session(SessionError::Command(CommandError::from(error))))?;
        ops.push(Op::Add {
            sheet: new.sheet,
            column: Box::new(column),
        });
    }
    for overwrite in overwrites {
        let version = read.get(&overwrite.column).copied().unwrap_or_default();
        ops.push(Op::Overwrite {
            column: overwrite.column,
            values: overwrite.values.clone(),
            version,
        });
    }
    for note in notes {
        let before = tree
            .node(note.column)
            .and_then(|node| node.as_column())
            .and_then(|column| column.meta().extension_notes.get(&write.extension));
        let unchanged = match before {
            Some(before) => *before == note.entry,
            None => note.entry.is_empty(),
        };
        if !unchanged {
            ops.push(Op::Notes {
                target: NoteTarget::Column(note.column),
                entry: note.entry.clone(),
            });
        }
    }
    for row in last_wins(&write.rows, |r| (r.sheet, r.row)) {
        if let Some(entry) = &row.notes {
            ops.push(Op::Notes {
                target: NoteTarget::Row {
                    sheet: row.sheet,
                    row: row.row,
                },
                entry: entry.clone(),
            });
        }
    }
    Ok(ops)
}

/// The items of `items` keyed by `key`, the last one of each key kept, in the
/// order of first appearance.
fn last_wins<T, K: std::hash::Hash + Eq + Copy>(items: &[T], key: impl Fn(&T) -> K) -> Vec<&T> {
    let mut seen = HashSet::new();
    let mut kept: Vec<&T> = Vec::new();
    for item in items.iter().rev() {
        if seen.insert(key(item)) {
            kept.push(item);
        }
    }
    kept.reverse();
    kept
}

/// A worksheet outside the hidden workbook that holds the copies of analyses.
fn is_usable_sheet(project: &Project, sheet: NodeId) -> bool {
    let tree = project.tree();
    if !matches!(
        tree.node(sheet).map(|node| node.kind()),
        Some(NodeKind::Worksheet { .. })
    ) {
        return false;
    }
    !matches!(
        tree.parent(sheet)
            .ok()
            .flatten()
            .and_then(|book| tree.node(book))
            .map(|node| node.kind()),
        Some(NodeKind::Workbook { meta, .. }) if meta.hidden
    )
}

/// Name of a command's variant, for a refusal.
fn command_name(command: &Command) -> String {
    format!("{command:?}")
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .collect()
}

/// The linked transposed sheet of `source`, once its rows are transposed.
fn rows_sheet(tree: &Tree, source: NodeId) -> Result<NodeId, ExtensionWriteError> {
    tree.transposed_from(source)
        .map(|(sheet, _)| sheet)
        .ok_or(ExtensionWriteError::NotASheet { node: source })
}

/// The column a target stands for in `tree`.
fn note_column(tree: &Tree, target: NoteTarget) -> Option<NodeId> {
    match target {
        NoteTarget::Column(column) => Some(column),
        NoteTarget::Row { sheet, row } => tree
            .transposed_from(sheet)?
            .1
            .rows
            .iter()
            .find(|r| r.row == row)
            .map(|r| r.column),
    }
}

/// The commands a follow-up may build.
fn allowed_in_follow_up(command: &Command) -> bool {
    matches!(
        command,
        Command::EditPlotSpec { .. } | Command::SetPlotSpec { .. }
    )
}

/// Applies the checked steps inside one labelled macro and closes it.
fn apply(
    name: &str,
    ops: &[Op],
    follow_up: Option<&FollowUp>,
    env: &mut Env<'_>,
) -> Result<Applied, ExtensionWriteError> {
    let session = |error: CommandError| ExtensionWriteError::Session(SessionError::Command(error));
    let watch = RawWatch::capture(env.project.tree(), env.history);
    env.history
        .begin_macro_labelled(HistoryLabel::Extension {
            name: name.to_string(),
        })
        .map_err(session)?;
    let mut created = Vec::new();
    let mut recorded = false;
    let steps = (|| -> Result<(), ExtensionWriteError> {
        for op in ops {
            let command = match op {
                Op::Transpose { source, rows } => Command::TransposeRows {
                    source: *source,
                    rows: rows.iter().map(|(row, _)| *row).collect(),
                },
                Op::Add { sheet, column } => Command::AddColumn {
                    sheet: match sheet {
                        NewColumnSheet::Sheet(sheet) => *sheet,
                        NewColumnSheet::RowsOf(source) => rows_sheet(env.project.tree(), *source)?,
                    },
                    index: None,
                    name: None,
                    column: (**column).clone(),
                },
                Op::Overwrite {
                    column,
                    values,
                    version,
                } => Command::SetCells {
                    column: *column,
                    start: 0,
                    values: ValueBlock::Float(values.clone()),
                    expected_version: Some(*version),
                },
                Op::Notes { target, entry } => {
                    let tree = env.project.tree();
                    let Some((column, mut meta)) = note_column(tree, *target).and_then(|column| {
                        let meta = tree.node(column)?.as_column()?.meta().clone();
                        Some((column, meta))
                    }) else {
                        continue;
                    };
                    let before = meta.extension_notes.get(name);
                    if before.map_or(entry.is_empty(), |before| before == entry) {
                        continue;
                    }
                    if entry.is_empty() {
                        meta.extension_notes.remove(name);
                    } else {
                        meta.extension_notes.insert(name.to_string(), entry.clone());
                    }
                    Command::SetColumnMeta { column, meta }
                }
            };
            let sheet = match &command {
                Command::AddColumn { sheet, .. } => Some(*sheet),
                _ => None,
            };
            recorded |= env
                .history
                .execute_recorded(env.project, command)
                .map_err(session)?;
            // `TransposeRows` keeps a "Row N" column edited by hand: the
            // result would then stand beside numbers it was not computed from.
            if let Op::Transpose { source, rows } = op {
                let tree = env.project.tree();
                let holds = |row: usize, values: &[f64]| {
                    note_column(
                        tree,
                        NoteTarget::Row {
                            sheet: *source,
                            row,
                        },
                    )
                    .and_then(|column| tree.node(column)?.as_column()?.numeric_view())
                    .is_some_and(|now| same_cells(&now, values))
                };
                if !rows.iter().all(|(row, values)| holds(*row, values)) {
                    return Err(ExtensionWriteError::StaleRead { column: *source });
                }
            }
            if let Some(sheet) = sheet {
                if let Some(id) = env
                    .project
                    .tree()
                    .children(sheet)
                    .ok()
                    .and_then(|children| children.last())
                {
                    created.push(*id);
                }
            }
            #[cfg(test)]
            env.gauge.panic_in_write_if_asked();
        }
        if let Some(follow_up) = follow_up {
            let commands = follow_up.commands(env.project.tree(), &created);
            if let Some(refused) = commands.iter().find(|c| !allowed_in_follow_up(c)) {
                return Err(ExtensionWriteError::FollowUpRefused {
                    command: command_name(refused),
                });
            }
            for command in commands {
                recorded |= env
                    .history
                    .execute_recorded(env.project, command)
                    .map_err(session)?;
            }
        }
        Ok(())
    })();
    if let Err(error) = steps {
        let _ = env.history.abort_macro(env.project);
        return Err(error);
    }
    let mut bound_now = 0;
    if recorded {
        watch.rename_changed(env.project, env.history);
        bound_now = bind_kept_formulas(env.project, env.history, env.bound);
    }
    env.history.end_macro(env.project).map_err(session)?;
    Ok(Applied {
        created,
        recorded,
        bound_now,
    })
}
