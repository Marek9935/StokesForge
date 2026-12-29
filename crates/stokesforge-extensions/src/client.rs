//! The session client of the extension host: turns a declared result into
//! `apply_extension_write` and applies the retry rules.
//!
//! It has its **own identity** in the session (`SessionHandle::with_new_identity`,
//! A4): its writes are not absorbed into a macro another client holds. The
//! caller builds the client on a sink, which the real `SessionHandle`
//! implements by calling `apply_extension_write`.
//!
//! Rules (decided in #616/#615):
//!
//! - The write is stamped with the epoch and the column versions **of the
//!   gesture start** and is never re-stamped: a commit that comes back after a
//!   project `Load` meets `StaleEpoch` and is discarded, the project is
//!   untouched.
//! - `Busy` (another client holds an open macro): wait and retry, up to a
//!   generous timeout. The client has a **single slot**: a newer submitted write
//!   replaces the one being retried (the last result wins, one Ctrl+Z).
//! - `StaleRead` (a read column changed during the computation): ask the
//!   caller to recompute with fresh data, **at most twice**, then report the
//!   error.
//! - Anything else is reported as is.
//!
//! A worker thread does the waiting; the UI thread calls [`WriteClient::submit`]
//! (never blocks) and [`WriteClient::drain_reports`] after `wake`.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::host::{OutputData, Wake};
use stokesforge_id::NodeId;
use stokesforge_session::{
    ExtensionNotesWrite, ExtensionOverwrite, ExtensionRow, ExtensionWrite, ExtensionWriteError,
    ExtensionWriteOutcome, FollowUp, NewColumnSheet, NewExtensionColumn, NoteEntry, NoteValue,
    SessionHandle,
};

/// Most recomputations after a `StaleRead`.
pub const MAX_RECOMPUTES: usize = 2;

/// What the client writes to: the session.
pub trait ExtensionSink: Send + Sync + 'static {
    /// Applies one write (`SessionHandle::apply_extension_write`).
    fn apply_extension_write(
        &self,
        write: ExtensionWrite,
    ) -> Result<ExtensionWriteOutcome, ExtensionWriteError>;
}

impl ExtensionSink for SessionHandle {
    fn apply_extension_write(
        &self,
        write: ExtensionWrite,
    ) -> Result<ExtensionWriteOutcome, ExtensionWriteError> {
        SessionHandle::apply_extension_write(self, write)
    }
}

/// Recomputes the write with fresh data after a `StaleRead`; `None` gives up.
pub type Recompute = Box<dyn FnMut() -> Option<ExtensionWrite> + Send>;

/// A write to apply and how to redo it.
pub struct WriteJob {
    /// The write.
    pub write: ExtensionWrite,
    /// Called after a `StaleRead`.
    pub recompute: Recompute,
}

/// What became of a submitted write.
#[derive(Debug, PartialEq)]
pub enum WriteReport {
    /// Applied.
    Applied(ExtensionWriteOutcome),
    /// A newer write replaced it before it was applied.
    Superseded,
    /// The project was replaced: nothing written, nothing to tell the user.
    Discarded,
    /// Refused or failed; the text of the error goes to the extension.
    Failed(ExtensionWriteError),
}

#[derive(Default)]
struct ClientState {
    pending: Option<WriteJob>,
    reports: VecDeque<WriteReport>,
    closed: bool,
}

struct ClientShared {
    state: Mutex<ClientState>,
    changed: Condvar,
    wake: Wake,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The client: a worker thread and a single slot.
pub struct WriteClient {
    shared: Arc<ClientShared>,
}

impl WriteClient {
    /// A client with the default timing (retry every 50 ms, give up on a
    /// session that stays busy after 30 s).
    pub fn new<S: ExtensionSink>(sink: Arc<S>, wake: Wake) -> Self {
        Self::with_timing(
            sink,
            wake,
            Duration::from_millis(50),
            Duration::from_secs(30),
        )
    }

    /// A client with explicit timing.
    pub fn with_timing<S: ExtensionSink>(
        sink: Arc<S>,
        wake: Wake,
        retry_delay: Duration,
        busy_timeout: Duration,
    ) -> Self {
        let shared = Arc::new(ClientShared {
            state: Mutex::new(ClientState::default()),
            changed: Condvar::new(),
            wake,
        });
        let worker = Arc::clone(&shared);
        std::thread::spawn(move || worker_loop(worker, sink, retry_delay, busy_timeout));
        WriteClient { shared }
    }

    /// Submits a write; replaces the pending one (reported `Superseded`).
    pub fn submit(&self, job: WriteJob) {
        let replaced = lock(&self.shared.state).pending.replace(job).is_some();
        if replaced {
            push_report(&self.shared, WriteReport::Superseded);
        }
        self.shared.changed.notify_all();
    }

    /// Takes the reports since the last call.
    pub fn drain_reports(&self) -> Vec<WriteReport> {
        lock(&self.shared.state).reports.drain(..).collect()
    }
}

impl Drop for WriteClient {
    fn drop(&mut self) {
        lock(&self.shared.state).closed = true;
        self.shared.changed.notify_all();
    }
}

fn push_report(shared: &ClientShared, report: WriteReport) {
    lock(&shared.state).reports.push_back(report);
    (shared.wake)();
}

fn worker_loop<S: ExtensionSink>(
    shared: Arc<ClientShared>,
    sink: Arc<S>,
    retry_delay: Duration,
    busy_timeout: Duration,
) {
    loop {
        let job = {
            let mut state = lock(&shared.state);
            loop {
                if state.closed {
                    return;
                }
                if let Some(job) = state.pending.take() {
                    break job;
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let report = process(&shared, sink.as_ref(), job, retry_delay, busy_timeout);
        push_report(&shared, report);
    }
}

/// Applies one job with the retry rules.
fn process<S: ExtensionSink>(
    shared: &ClientShared,
    sink: &S,
    mut job: WriteJob,
    retry_delay: Duration,
    busy_timeout: Duration,
) -> WriteReport {
    let started = Instant::now();
    let mut recomputes = 0;
    loop {
        match sink.apply_extension_write(job.write.clone()) {
            Ok(outcome) => return WriteReport::Applied(outcome),
            Err(ExtensionWriteError::Busy) => {
                if started.elapsed() >= busy_timeout {
                    return WriteReport::Failed(ExtensionWriteError::Busy);
                }
                // Wait, but wake at once if a newer write arrives or we close.
                let state = lock(&shared.state);
                let (state, _) = shared
                    .changed
                    .wait_timeout_while(state, retry_delay, |s| s.pending.is_none() && !s.closed)
                    .unwrap_or_else(PoisonError::into_inner);
                if state.closed || state.pending.is_some() {
                    return WriteReport::Superseded;
                }
            }
            Err(error @ ExtensionWriteError::StaleRead { .. }) => {
                if recomputes >= MAX_RECOMPUTES {
                    return WriteReport::Failed(error);
                }
                recomputes += 1;
                match (job.recompute)() {
                    Some(fresh) => job.write = fresh,
                    None => return WriteReport::Failed(error),
                }
                if lock(&shared.state).pending.is_some() {
                    return WriteReport::Superseded;
                }
            }
            Err(ExtensionWriteError::StaleEpoch) => return WriteReport::Discarded,
            Err(other) => return WriteReport::Failed(other),
        }
    }
}

/// Where an output of the extension goes.
#[derive(Debug, Clone, PartialEq)]
pub enum OutputTarget {
    /// A new column at the end of a worksheet.
    NewColumn {
        /// The worksheet.
        sheet: NodeId,
    },
    /// A new column in the linked transposed sheet of the worksheet `source`,
    /// whose rows the declaration carries (#767).
    NewColumnOfRows {
        /// The worksheet the rows were read from.
        source: NodeId,
    },
    /// An existing column, overwritten.
    Overwrite {
        /// The column.
        column: NodeId,
    },
}

/// What the tool declared and what the gesture saw: everything needed to turn
/// the outputs into a write.
#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    /// Extension name.
    pub extension: String,
    /// Epoch at gesture start.
    pub epoch: u64,
    /// Column versions at gesture start.
    pub reads: Vec<(NodeId, u64)>,
    /// Rows read at gesture start (#767), with `notes` left `None`:
    /// [`build_write`] puts the notes of the run on them.
    pub rows: Vec<ExtensionRow>,
    /// Output name and destination, in the order of the new columns.
    pub targets: Vec<(String, OutputTarget)>,
    /// Commands to run in the same history entry once the columns are written
    /// (plot, hide, rescale), built by the caller.
    pub follow_up: Option<FollowUp>,
}

/// Why a result does not match its declaration.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DeclareError {
    /// The tool returned an output it did not declare.
    #[error("the result holds the undeclared output {name}")]
    UnknownOutput {
        /// The output name.
        name: String,
    },
    /// The tool did not return a declared output.
    #[error("the result lacks the declared output {name}")]
    MissingOutput {
        /// The output name.
        name: String,
    },
    /// A note is neither a number nor a text.
    #[error("the note {setting} is neither a number nor a text")]
    BadNote {
        /// The setting name.
        setting: String,
    },
}

fn note_entry(
    notes: &serde_json::Map<String, serde_json::Value>,
) -> Result<NoteEntry, DeclareError> {
    notes
        .iter()
        .map(|(name, value)| {
            let value = match value {
                serde_json::Value::Number(n) => n.as_f64().map(NoteValue::Number),
                serde_json::Value::String(s) => Some(NoteValue::Text(s.clone())),
                _ => None,
            };
            value
                .map(|v| (name.clone(), v))
                .ok_or(DeclareError::BadNote {
                    setting: name.clone(),
                })
        })
        .collect()
}

/// Builds the write of a result: each declared output goes to its target; the
/// notes, if any, go on every written column **and on every column the run
/// read** (the Data columns and rows): they are the source of truth for the values the
/// extension's panel shows when it is opened again. Pass the settings of the
/// gesture as `notes` when the tool declared none. The declaration's
/// follow-up rides in the write.
pub fn build_write(
    declaration: &Declaration,
    outputs: Vec<OutputData>,
    notes: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Result<ExtensionWrite, DeclareError> {
    if let Some(extra) = outputs
        .iter()
        .find(|o| declaration.targets.iter().all(|(name, _)| *name != o.name))
    {
        return Err(DeclareError::UnknownOutput {
            name: extra.name.clone(),
        });
    }
    let entry = match notes {
        Some(map) if !map.is_empty() => Some(note_entry(map)?),
        _ => None,
    };
    let mut write = ExtensionWrite {
        extension: declaration.extension.clone(),
        epoch: declaration.epoch,
        reads: declaration.reads.clone(),
        rows: declaration.rows.clone(),
        new_columns: Vec::new(),
        overwrites: Vec::new(),
        notes: Vec::new(),
        follow_up: declaration.follow_up.clone(),
    };
    for (name, target) in &declaration.targets {
        let Some(output) = outputs.iter().find(|o| o.name == *name) else {
            return Err(DeclareError::MissingOutput { name: name.clone() });
        };
        let new_column = |sheet| NewExtensionColumn {
            sheet,
            name: name.clone(),
            values: output.values.clone(),
            notes: entry.clone(),
        };
        match target {
            OutputTarget::NewColumn { sheet } => write
                .new_columns
                .push(new_column(NewColumnSheet::Sheet(*sheet))),
            OutputTarget::NewColumnOfRows { source } => write
                .new_columns
                .push(new_column(NewColumnSheet::RowsOf(*source))),
            OutputTarget::Overwrite { column } => {
                write.overwrites.push(ExtensionOverwrite {
                    column: *column,
                    values: output.values.clone(),
                });
                if let Some(entry) = &entry {
                    write.notes.push(ExtensionNotesWrite {
                        column: *column,
                        entry: entry.clone(),
                    });
                }
            }
        }
    }
    if let Some(entry) = &entry {
        for row in &mut write.rows {
            row.notes = Some(entry.clone());
        }
        for (column, _) in &declaration.reads {
            if write.notes.iter().all(|n| n.column != *column) {
                write.notes.push(ExtensionNotesWrite {
                    column: *column,
                    entry: entry.clone(),
                });
            }
        }
    }
    Ok(write)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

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

    impl ExtensionSink for FakeSession {
        fn apply_extension_write(
            &self,
            write: ExtensionWrite,
        ) -> Result<ExtensionWriteOutcome, ExtensionWriteError> {
            FakeSession::apply_extension_write(self, write)
        }
    }

    fn write(tag: &str, epoch: u64) -> ExtensionWrite {
        ExtensionWrite {
            extension: tag.into(),
            epoch,
            reads: vec![(NodeId::from_raw(1), 1)],
            rows: Vec::new(),
            new_columns: vec![],
            overwrites: vec![],
            notes: vec![],
            follow_up: None,
        }
    }

    fn job(tag: &str, epoch: u64) -> WriteJob {
        WriteJob {
            write: write(tag, epoch),
            recompute: Box::new(|| None),
        }
    }

    /// Wake that counts, and a way to wait for reports without sleeping blind.
    struct Waiter {
        count: AtomicUsize,
        gate: (Mutex<()>, Condvar),
    }
    impl Waiter {
        fn new() -> Arc<Self> {
            Arc::new(Waiter {
                count: AtomicUsize::new(0),
                gate: (Mutex::new(()), Condvar::new()),
            })
        }
        fn wake(self: &Arc<Self>) -> Wake {
            let me = Arc::clone(self);
            Arc::new(move || {
                me.count.fetch_add(1, Ordering::SeqCst);
                let _g = lock(&me.gate.0);
                me.gate.1.notify_all();
            })
        }
        fn wait_until(&self, mut done: impl FnMut() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut guard = lock(&self.gate.0);
            while !done() {
                assert!(Instant::now() < deadline, "timed out");
                guard = self
                    .gate
                    .1
                    .wait_timeout(guard, Duration::from_millis(20))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }
    }

    fn client(session: &Arc<FakeSession>, waiter: &Arc<Waiter>) -> WriteClient {
        WriteClient::with_timing(
            Arc::clone(session),
            waiter.wake(),
            Duration::from_millis(5),
            Duration::from_secs(30),
        )
    }

    fn reports(client: &WriteClient, waiter: &Waiter, n: usize) -> Vec<WriteReport> {
        let mut all = Vec::new();
        waiter.wait_until(|| {
            all.extend(client.drain_reports());
            all.len() >= n
        });
        all
    }

    /// #767: the rows of a declaration ride in the write with the notes of the
    /// run, and their output targets the sheet of those rows. Witness: leave
    /// the notes off the rows.
    #[test]
    fn the_rows_of_a_declaration_get_the_notes_and_the_target_of_their_sheet() {
        let sheet = NodeId::from_raw(3);
        let declaration = Declaration {
            extension: "gain".into(),
            epoch: 1,
            reads: Vec::new(),
            rows: vec![ExtensionRow {
                sheet,
                row: 2,
                values: vec![1.0],
                notes: None,
            }],
            targets: vec![(
                "out".into(),
                OutputTarget::NewColumnOfRows { source: sheet },
            )],
            follow_up: None,
        };
        let outputs = vec![OutputData {
            name: "out".into(),
            values: vec![2.0],
            replaces: None,
        }];
        let notes = serde_json::json!({ "gain": 2.0 });
        let write = build_write(&declaration, outputs, notes.as_object()).expect("write");
        assert_eq!(write.new_columns[0].sheet, NewColumnSheet::RowsOf(sheet));
        let expected = NoteEntry::from([("gain".to_string(), NoteValue::Number(2.0))]);
        assert_eq!(write.rows[0].notes, Some(expected));
    }

    #[test]
    fn a_free_session_applies_the_write() {
        let session = Arc::new(FakeSession::new(1));
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(job("a", 1));
        let got = reports(&client, &waiter, 1);
        assert!(matches!(got[0], WriteReport::Applied(_)));
        assert_eq!(lock(&session.applied).len(), 1);
    }

    #[test]
    fn when_another_client_holds_a_macro_it_retries_and_only_the_last_result_is_applied() {
        let session = Arc::new(FakeSession::new(1));
        session.set_busy(true);
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(job("first", 1));
        // The first write was tried and refused (the retry loop is running).
        waiter.wait_until(|| session.call_count() >= 2);
        client.submit(job("second", 1));
        waiter.wait_until(|| lock(&session.calls).iter().any(|w| w.extension == "second"));
        session.set_busy(false);
        let got = reports(&client, &waiter, 2);
        assert!(got.contains(&WriteReport::Superseded));
        assert!(got.iter().any(|r| matches!(r, WriteReport::Applied(_))));
        let applied = lock(&session.applied);
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].extension, "second");
    }

    #[test]
    fn a_session_busy_for_too_long_is_reported() {
        let session = Arc::new(FakeSession::new(1));
        session.set_busy(true);
        let waiter = Waiter::new();
        let client = WriteClient::with_timing(
            Arc::clone(&session),
            waiter.wake(),
            Duration::from_millis(2),
            Duration::from_millis(30),
        );
        client.submit(job("a", 1));
        let got = reports(&client, &waiter, 1);
        assert_eq!(got[0], WriteReport::Failed(ExtensionWriteError::Busy));
    }

    #[test]
    fn versions_changing_during_the_calculation_allow_two_recomputes_then_an_error() {
        let session = Arc::new(FakeSession::new(1));
        let stale = || ExtensionWriteError::StaleRead {
            column: NodeId::from_raw(1),
        };
        for _ in 0..5 {
            session.script(Err(stale()));
        }
        let recomputed = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&recomputed);
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(WriteJob {
            write: write("a", 1),
            recompute: Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Some(write("a", 1))
            }),
        });
        let got = reports(&client, &waiter, 1);
        assert_eq!(got[0], WriteReport::Failed(stale()));
        assert_eq!(recomputed.load(Ordering::SeqCst), MAX_RECOMPUTES);
        assert_eq!(session.call_count(), MAX_RECOMPUTES + 1);
    }

    #[test]
    fn a_recompute_that_succeeds_ends_the_loop() {
        let session = Arc::new(FakeSession::new(1));
        session.script(Err(ExtensionWriteError::StaleRead {
            column: NodeId::from_raw(1),
        }));
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(WriteJob {
            write: write("old", 1),
            recompute: Box::new(|| Some(write("fresh", 1))),
        });
        let got = reports(&client, &waiter, 1);
        assert!(matches!(got[0], WriteReport::Applied(_)));
        assert_eq!(lock(&session.applied)[0].extension, "fresh");
    }

    #[test]
    fn a_late_commit_after_a_load_leaves_the_project_untouched() {
        // The project was replaced (epoch 2) after the gesture started in epoch 1.
        let session = Arc::new(FakeSession::new(2));
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(job("late", 1));
        let got = reports(&client, &waiter, 1);
        assert_eq!(got[0], WriteReport::Discarded);
        assert!(lock(&session.applied).is_empty());
        // The write reached the session with the epoch of the request, unchanged.
        assert_eq!(lock(&session.calls)[0].epoch, 1);
        assert_eq!(session.call_count(), 1);
    }

    #[test]
    fn another_error_is_reported_without_retry() {
        let session = Arc::new(FakeSession::new(1));
        session.script(Err(ExtensionWriteError::NonFinite));
        let waiter = Waiter::new();
        let client = client(&session, &waiter);
        client.submit(job("a", 1));
        let got = reports(&client, &waiter, 1);
        assert_eq!(got[0], WriteReport::Failed(ExtensionWriteError::NonFinite));
        assert_eq!(session.call_count(), 1);
    }

    fn declaration() -> Declaration {
        Declaration {
            extension: "smooth".into(),
            epoch: 3,
            reads: vec![(NodeId::from_raw(5), 9)],
            rows: Vec::new(),
            targets: vec![
                (
                    "smoothed".into(),
                    OutputTarget::NewColumn {
                        sheet: NodeId::from_raw(2),
                    },
                ),
                (
                    "y".into(),
                    OutputTarget::Overwrite {
                        column: NodeId::from_raw(5),
                    },
                ),
            ],
            follow_up: None,
        }
    }

    fn out(name: &str, values: &[f64]) -> OutputData {
        OutputData {
            name: name.into(),
            values: values.to_vec(),
            replaces: None,
        }
    }

    #[test]
    fn outputs_go_to_their_declared_targets_with_the_notes() {
        let notes = serde_json::json!({"width": 3, "mode": "box"});
        let notes = notes.as_object().unwrap();
        let w = build_write(
            &declaration(),
            vec![out("y", &[1.0]), out("smoothed", &[2.0, 3.0])],
            Some(notes),
        )
        .unwrap();
        assert_eq!((w.epoch, w.extension.as_str()), (3, "smooth"));
        assert_eq!(w.new_columns[0].name, "smoothed");
        assert_eq!(w.new_columns[0].values, vec![2.0, 3.0]);
        assert_eq!(w.overwrites[0].column, NodeId::from_raw(5));
        assert_eq!(w.notes.len(), 1);
        assert_eq!(
            w.new_columns[0].notes.as_ref().unwrap()["width"],
            NoteValue::Number(3.0)
        );
    }

    #[test]
    fn a_result_that_differs_from_its_declaration_is_refused() {
        assert!(matches!(
            build_write(&declaration(), vec![out("smoothed", &[1.0])], None),
            Err(DeclareError::MissingOutput { .. })
        ));
        assert!(matches!(
            build_write(
                &declaration(),
                vec![out("smoothed", &[]), out("y", &[]), out("z", &[])],
                None
            ),
            Err(DeclareError::UnknownOutput { .. })
        ));
        let bad = serde_json::json!({"flag": true});
        assert!(matches!(
            build_write(
                &declaration(),
                vec![out("smoothed", &[]), out("y", &[])],
                bad.as_object()
            ),
            Err(DeclareError::BadNote { .. })
        ));
    }

    #[test]
    fn the_notes_also_go_on_every_column_the_run_read() {
        let mut declaration = declaration();
        declaration.reads = vec![
            (NodeId::from_raw(5), 9),
            (NodeId::from_raw(6), 2),
            (NodeId::from_raw(7), 4),
        ];
        let notes = serde_json::json!({"width": 3});
        let w = build_write(
            &declaration,
            vec![out("y", &[1.0]), out("smoothed", &[2.0])],
            notes.as_object(),
        )
        .unwrap();
        // Column 5 is overwritten (one entry, not two); 6 and 7 are Data only.
        let mut annotated: Vec<NodeId> = w.notes.iter().map(|n| n.column).collect();
        annotated.sort_by_key(|id| id.raw());
        assert_eq!(
            annotated,
            vec![
                NodeId::from_raw(5),
                NodeId::from_raw(6),
                NodeId::from_raw(7)
            ]
        );
        assert!(w
            .notes
            .iter()
            .all(|n| n.entry["width"] == NoteValue::Number(3.0)));
        // No notes, no annotation of the Data columns.
        let none = build_write(
            &declaration,
            vec![out("y", &[1.0]), out("smoothed", &[2.0])],
            None,
        )
        .unwrap();
        assert!(none.notes.is_empty());
    }

    #[test]
    fn the_follow_up_of_the_declaration_rides_in_the_write() {
        let mut declaration = declaration();
        let follow_up = FollowUp::new(|_, _| Vec::new());
        declaration.follow_up = Some(follow_up.clone());
        let w = build_write(
            &declaration,
            vec![out("y", &[1.0]), out("smoothed", &[2.0])],
            None,
        )
        .unwrap();
        assert_eq!(w.follow_up, Some(follow_up));
    }
}
