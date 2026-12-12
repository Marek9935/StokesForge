//! STUB until lot 1 lands (#616).
//!
//! Mirrors, with the exact names and shapes, the session API of
//! `616-notes/api-contract.md` (`stokesforge-session`, re-exported at its
//! root), so that [`crate::client`] can be written and tested before lot 1
//! exists. At merge time this module is deleted and `crate::session_api_stub`
//! is replaced by the real imports (`stokesforge_session::{ExtensionWrite, ...}`,
//! `stokesforge_core::{NoteValue, ...}`).
//!
//! Differences to resolve at merge: the real `ExtensionWrite` (and the types
//! inside it) must derive `Clone` (a busy retry sends the same write again);
//! `ExtensionSink` must be implemented for the real `SessionHandle` by a call
//! to `apply_extension_write`; `SessionError` here is a placeholder.
//!
//! [`FakeSession`] is the in-memory session the client tests run against.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

pub use stokesforge_id::NodeId;

/// Revision counter of the session.
pub type Revision = u64;

/// A note value: a number or a text.
#[derive(Debug, Clone, PartialEq)]
pub enum NoteValue {
    /// A finite number.
    Number(f64),
    /// A text.
    Text(String),
}

/// Settings of one extension, by name.
pub type NoteEntry = BTreeMap<String, NoteValue>;

/// A whole write of one gesture: one undoable entry, or nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionWrite {
    /// History label name and key of the notes entry.
    pub extension: String,
    /// Epoch seen at gesture start.
    pub epoch: u64,
    /// `(column, version)` seen at gesture start.
    pub reads: Vec<(NodeId, u64)>,
    /// Columns to create.
    pub new_columns: Vec<NewExtensionColumn>,
    /// Columns to overwrite.
    pub overwrites: Vec<ExtensionOverwrite>,
    /// Notes to set.
    pub notes: Vec<ExtensionNotesWrite>,
}

/// A column to create.
#[derive(Debug, Clone, PartialEq)]
pub struct NewExtensionColumn {
    /// Worksheet that receives it.
    pub sheet: NodeId,
    /// Name.
    pub name: String,
    /// Values.
    pub values: Vec<f64>,
    /// Notes entry.
    pub notes: Option<NoteEntry>,
}

/// A column to overwrite.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionOverwrite {
    /// The column.
    pub column: NodeId,
    /// New values.
    pub values: Vec<f64>,
}

/// A notes entry to set (empty entry removes it).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionNotesWrite {
    /// The column.
    pub column: NodeId,
    /// The entry.
    pub entry: NoteEntry,
}

/// Result of an applied write.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionWriteOutcome {
    /// Revision after the write.
    pub revision: Revision,
    /// New columns, in the order of `new_columns`.
    pub created: Vec<NodeId>,
}

/// Why a column cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWritableReason {
    /// A mixed column.
    Mixed,
    /// A formula column.
    Formula,
    /// An analysis output.
    AnalysisOutput,
    /// Not a column.
    NotAColumn,
}

/// Placeholder of the session's own error.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("session error: {0}")]
pub struct SessionError(pub String);

/// Why a write was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExtensionWriteError {
    /// The project was replaced since the gesture started.
    #[error("the project was replaced since the gesture started")]
    StaleEpoch,
    /// A read column changed since the gesture started.
    #[error("column {column} changed since the gesture started")]
    StaleRead {
        /// The column.
        column: NodeId,
    },
    /// Another client holds an open macro.
    #[error("another client holds an open macro")]
    Busy,
    /// A written column was not read.
    #[error("column {column} was not read by the gesture")]
    Unseen {
        /// The column.
        column: NodeId,
    },
    /// The column cannot be written.
    #[error("column {column} cannot be written: {reason:?}")]
    NotWritable {
        /// The column.
        column: NodeId,
        /// Why.
        reason: NotWritableReason,
    },
    /// The target of a new column is not a worksheet.
    #[error("{node} is not a worksheet")]
    NotASheet {
        /// The node.
        node: NodeId,
    },
    /// An overwrite would shorten the column.
    #[error("column {column} would shrink from {len} to {new_len} rows")]
    Shortening {
        /// The column.
        column: NodeId,
        /// Current length.
        len: usize,
        /// New length.
        new_len: usize,
    },
    /// A note number is not finite.
    #[error("a note holds a number that is not finite")]
    NonFinite,
    /// The write panicked inside the session.
    #[error("the write panicked")]
    Panicked,
    /// The session itself failed.
    #[error("{0}")]
    Session(SessionError),
}

/// In-memory session: scriptable answers, records every call.
#[derive(Debug)]
pub struct FakeSession {
    /// Current epoch of the fake project.
    pub epoch: AtomicU64,
    busy: AtomicBool,
    scripted: Mutex<VecDeque<Result<ExtensionWriteOutcome, ExtensionWriteError>>>,
    /// Every write received, applied or not, in order.
    pub calls: Mutex<Vec<ExtensionWrite>>,
    /// Writes that were applied.
    pub applied: Mutex<Vec<ExtensionWrite>>,
    next_revision: AtomicU64,
}

impl FakeSession {
    /// A fake project at `epoch`.
    pub fn new(epoch: u64) -> Self {
        FakeSession {
            epoch: AtomicU64::new(epoch),
            busy: AtomicBool::new(false),
            scripted: Mutex::new(VecDeque::new()),
            calls: Mutex::new(Vec::new()),
            applied: Mutex::new(Vec::new()),
            next_revision: AtomicU64::new(1),
        }
    }

    /// While true, every call answers `Busy`.
    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
    }

    /// Queues an answer used by the next call (before the default behaviour).
    pub fn script(&self, answer: Result<ExtensionWriteOutcome, ExtensionWriteError>) {
        lock(&self.scripted).push_back(answer);
    }

    /// Number of calls received so far.
    pub fn call_count(&self) -> usize {
        lock(&self.calls).len()
    }

    /// The write behaviour (`SessionHandle::apply_extension_write`).
    pub fn apply_extension_write(
        &self,
        write: ExtensionWrite,
    ) -> Result<ExtensionWriteOutcome, ExtensionWriteError> {
        lock(&self.calls).push(write.clone());
        if self.busy.load(Ordering::SeqCst) {
            return Err(ExtensionWriteError::Busy);
        }
        let answer = match lock(&self.scripted).pop_front() {
            Some(answer) => answer,
            None if write.epoch != self.epoch.load(Ordering::SeqCst) => {
                Err(ExtensionWriteError::StaleEpoch)
            }
            None => Ok(ExtensionWriteOutcome {
                revision: self.next_revision.fetch_add(1, Ordering::SeqCst),
                created: (0..write.new_columns.len())
                    .map(|i| NodeId::from_raw(1000 + i as u64))
                    .collect(),
            }),
        };
        if answer.is_ok() {
            lock(&self.applied).push(write);
        }
        answer
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
