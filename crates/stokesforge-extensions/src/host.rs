//! The host side of an extension process: two threads and a mailbox.
//!
//! ```text
//!  UI thread ---post(Job)---> [mailbox] ---> writer thread ---> child stdin
//!      ^                         (never touches a pipe)
//!      |<--wake + drain_events()-- events <--- reader thread <--- child stdout
//! ```
//!
//! - The UI thread only locks a small mutex: [`Host::post`] never writes to a
//!   pipe, so a child that stopped reading (full pipe) cannot freeze the
//!   interface. The writer thread owns the child's stdin; the reader thread
//!   owns its stdout.
//! - **Mailbox** ([`Mailbox`]): previews share a **single slot** (a newer
//!   preview replaces the older one, which is simply never sent); commits queue
//!   in order and are **never overwritten or dropped** while the host lives.
//!   A commit leaves before a preview. Only one job is in flight at a time: the
//!   next leaves when the answer to the previous one came back, so while the
//!   child is busy, a hundred previews cost one run, with the last settings.
//! - **Columns** are sent once per (slot, source, epoch, version)
//!   ([`ColumnCache`]): the source because columns built at once share version
//!   0, the epoch because versions restart in a new project.
//! - **Status**: `Preparing` while uv builds the environment (deferred hosts
//!   only), `Starting` until the child's hello, `Ready`, `Busy { since }`
//!   while a run is in flight, `SetupFailed` when no process could be
//!   prepared (#641), `Crashed` when the process ends or breaks the
//!   protocol (the host never restarts it by itself), `Stopped` after
//!   [`Host::stop`]. The host never decides that a run hangs: it exposes
//!   [`Host::busy_since`] and the caller picks a threshold (#617).
//! - A crash or a stop empties the mailbox: nothing is sent to a new process.
//! - Every state change that the UI may want to show calls `wake`.
//! - A panic in the reader thread is a crash, never a panic of the application.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use stokesforge_id::NodeId;

use crate::environment::Cancel;
use crate::frame::{read_message, write_message, FrameError};
use crate::handshake::{expect_child_hello, PROTOCOL};
use crate::launch::{self, LaunchError, Launcher};
use crate::message::{ChildMessage, HostMessage, Purpose};
use crate::ui::{DescribeError, UiDescription};

/// Callback that wakes the UI (same shape as the application state's).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Why no process could be prepared for an extension (#641). Raw English (the
/// log of the extension, never a dialog): the application phrases the kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetupFailure {
    /// uv could not build the environment: no uv, no network, an unknown
    /// package, a broken `# /// script` block.
    #[error("{0}")]
    Packages(String),
    /// The Python the user picked cannot run extensions (too old, no numpy,
    /// not an absolute path, not there).
    #[error("{0}")]
    Interpreter(String),
}

/// State of the process, as the UI shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// The Python environment of the extension is being prepared (uv
    /// downloading Python and packages, #641): no process yet. Only a host
    /// from [`Host::start_deferred`] is ever in it.
    Preparing,
    /// Started, no hello yet.
    Starting,
    /// Idle.
    Ready,
    /// A run is in flight since this instant.
    Busy {
        /// When the run left.
        since: Instant,
    },
    /// The process ended or broke the protocol; the text says how.
    Crashed(String),
    /// The environment could not be prepared (no uv, no network, an unknown
    /// package, a broken block, an interpreter that cannot run extensions):
    /// no process ever ran. The text says why (#641).
    SetupFailed(SetupFailure),
    /// Stopped by [`Host::stop`] (or dropped).
    Stopped,
}

impl Status {
    /// True once nothing more will happen: crashed, set-up failed or stopped.
    pub fn is_over(&self) -> bool {
        matches!(
            self,
            Status::Crashed(_) | Status::SetupFailed(_) | Status::Stopped
        )
    }
}

/// What the values of a [`ColumnData`] were read from. Host side only: it
/// never goes on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnSource {
    /// A column of the project.
    Column(NodeId),
    /// One row of a worksheet, read across its columns (#767).
    Row {
        /// The worksheet.
        sheet: NodeId,
        /// The row, 0 = the first.
        row: usize,
    },
}

/// A column the run reads. `values` is shared, never copied by `post`.
#[derive(Debug, Clone)]
pub struct ColumnData {
    /// Opaque slot chosen by the caller (no node identity on the wire).
    pub slot: u32,
    /// What the values were read from: two sources may carry the same version
    /// in the same slot (#767).
    pub source: ColumnSource,
    /// Project epoch.
    pub epoch: u64,
    /// Version of the source: it changes whenever `values` do (the column
    /// version; for a row, a fingerprint of the values).
    pub version: u64,
    /// The values.
    pub values: Arc<Vec<f64>>,
}

/// A run to post.
#[derive(Debug, Clone)]
pub struct Job {
    /// Tool name.
    pub tool: String,
    /// Settings.
    pub settings: serde_json::Value,
    /// Column arguments, in order.
    pub columns: Vec<ColumnData>,
    /// Preview or commit.
    pub purpose: Purpose,
}

/// A named output of a finished run.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputData {
    /// Output name.
    pub name: String,
    /// Output values.
    pub values: Vec<f64>,
    /// The `inputs` id of the declared UI whose curve this output replaces.
    pub replaces: Option<String>,
}

/// What the reader thread reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A run finished.
    Finished {
        /// The request this answers.
        request_id: u64,
        /// Its purpose.
        purpose: Purpose,
        /// The outputs.
        outputs: Vec<OutputData>,
        /// Notes the tool declared.
        notes: Option<serde_json::Map<String, serde_json::Value>>,
        /// The tool asks for the axes to be rescaled.
        rescale: bool,
    },
    /// The tool (or the process) reported an error.
    Failed {
        /// The request, if the error is about one.
        request_id: Option<u64>,
        /// Its purpose, if known.
        purpose: Option<Purpose>,
        /// Machine-readable kind.
        kind: String,
        /// Detail.
        message: String,
    },
}

/// Why a job could not be posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PostError {
    /// The process is crashed or stopped: start a new host.
    #[error("the extension process is not running")]
    NotRunning,
}

/// A queued job with its identifier.
#[derive(Debug)]
pub struct Queued {
    /// Identifier answered by the child.
    pub request_id: u64,
    /// The job.
    pub job: Job,
}

/// Single slot for previews, ordered queue for commits.
#[derive(Debug, Default)]
pub struct Mailbox {
    preview: Option<Queued>,
    commits: VecDeque<Queued>,
}

impl Mailbox {
    /// Adds a job: a preview replaces the pending preview, a commit queues.
    pub fn post(&mut self, queued: Queued) {
        match queued.job.purpose {
            Purpose::Preview => self.preview = Some(queued),
            Purpose::Commit => self.commits.push_back(queued),
        }
    }

    /// Next job to send: the oldest commit, else the pending preview.
    pub fn take(&mut self) -> Option<Queued> {
        self.commits.pop_front().or_else(|| self.preview.take())
    }

    /// Drops everything pending.
    pub fn clear(&mut self) {
        self.preview = None;
        self.commits.clear();
    }

    /// Number of pending jobs.
    pub fn len(&self) -> usize {
        usize::from(self.preview.is_some()) + self.commits.len()
    }

    /// True if nothing is pending.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Remembers which block the child holds for each slot, so that a column is
/// sent once per (source, epoch, version).
#[derive(Debug, Default)]
pub struct ColumnCache {
    sent: HashMap<u32, (ColumnSource, u64, u64)>,
}

impl ColumnCache {
    /// Writes the frames of `queued`: the column blocks the child does not have
    /// yet, then the `run`. Returns the number of blocks written.
    pub fn encode_job<W: Write>(
        &mut self,
        out: &mut W,
        queued: &Queued,
    ) -> Result<usize, FrameError> {
        let mut blocks = 0;
        for column in &queued.job.columns {
            let key = (column.source, column.epoch, column.version);
            if self.sent.get(&column.slot) == Some(&key) {
                continue;
            }
            write_message(
                out,
                &HostMessage::Columns {
                    slot: column.slot,
                    epoch: column.epoch,
                    version: column.version,
                    len: column.values.len(),
                },
                &column.values,
            )?;
            self.sent.insert(column.slot, key);
            blocks += 1;
        }
        write_message(
            out,
            &HostMessage::Run {
                request_id: queued.request_id,
                tool: queued.job.tool.clone(),
                settings: queued.job.settings.clone(),
                slots: queued.job.columns.iter().map(|c| c.slot).collect(),
                purpose: queued.job.purpose,
            },
            &[],
        )?;
        Ok(blocks)
    }
}

#[derive(Debug)]
struct State {
    status: Status,
    mailbox: Mailbox,
    in_flight: Option<(u64, Purpose)>,
    events: VecDeque<Event>,
    tools: Vec<String>,
    ui: Option<Result<UiDescription, DescribeError>>,
    next_id: u64,
    stopping: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    /// `None` while a deferred start is still preparing its environment.
    child: Mutex<Option<Child>>,
    pid: AtomicU32,
    wake: Wake,
    /// Raised by `stop`: ends the preparation of a deferred start (uv).
    cancel: Cancel,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn new(child: Option<Child>, wake: Wake, status: Status) -> Arc<Shared> {
        let pid = child.as_ref().map_or(0, Child::id);
        Arc::new(Shared {
            state: Mutex::new(State {
                status,
                mailbox: Mailbox::default(),
                in_flight: None,
                events: VecDeque::new(),
                tools: Vec::new(),
                ui: None,
                next_id: 1,
                stopping: false,
            }),
            changed: Condvar::new(),
            child: Mutex::new(child),
            pid: AtomicU32::new(pid),
            wake,
            cancel: Cancel::default(),
        })
    }

    /// Starts the writer and reader threads of a started process.
    fn run_channel(shared: &Arc<Shared>, stdin: ChildStdin, stdout: ChildStdout) {
        let writer_shared = Arc::clone(shared);
        std::thread::spawn(move || writer_loop(writer_shared, stdin));
        let reader_shared = Arc::clone(shared);
        std::thread::spawn(move || {
            let guarded = Arc::clone(&reader_shared);
            if catch_unwind(AssertUnwindSafe(|| reader_loop(guarded, stdout))).is_err() {
                reader_shared.crash("internal error in the reader of the channel".into());
            }
        });
    }

    /// Ends the session as crashed (unless it was stopped): kills and reaps the
    /// process, empties the mailbox, wakes the UI. The process is reaped
    /// before `Crashed` is published, so whoever sees the crash also sees the
    /// process gone (#647: a poll between the two flaked on Windows, where the
    /// kill takes longer).
    fn crash(&self, reason: String) {
        self.end(Status::Crashed(reason));
    }

    /// [`Self::crash`] with the status to end in. The process is killed and
    /// reaped before that status is published (#647).
    fn end(&self, over: Status) {
        let finished = |state: &State| state.stopping || state.status.is_over();
        if finished(&lock(&self.state)) {
            return;
        }
        self.kill_and_reap();
        {
            let mut state = lock(&self.state);
            if finished(&state) {
                return;
            }
            state.status = over;
            state.mailbox.clear();
            state.in_flight = None;
        }
        self.changed.notify_all();
        (self.wake)();
    }

    fn kill_and_reap(&self) {
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A running (or ended) extension process.
pub struct Host {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("pid", &self.pid())
            .field("status", &self.status())
            .finish()
    }
}

impl Host {
    /// Starts the process through [`launch::start`] and its two threads.
    pub fn start(launcher: &Launcher, log: &Path, wake: Wake) -> Result<Host, LaunchError> {
        let channel = launch::start(launcher, log)?;
        let shared = Shared::new(Some(channel.child), wake, Status::Starting);
        Shared::run_channel(&shared, channel.stdin, channel.stdout);
        Ok(Host { shared })
    }

    /// A host whose process is started later (#638): returns at once with the
    /// status `Preparing` (`Starting` once the environment is ready), and
    /// `prepare` runs on a thread of its own. It may take minutes (a Python environment built on first use); it returns the
    /// launcher and the log of the process, or the reason why there is none,
    /// which ends the host as `SetupFailed`. Jobs posted meanwhile wait in the
    /// mailbox like in any `Starting` host. A stop during the preparation
    /// prevents the start.
    pub fn start_deferred<F>(wake: Wake, prepare: F) -> Host
    where
        F: FnOnce(&Cancel) -> Result<(Launcher, PathBuf), SetupFailure> + Send + 'static,
    {
        let shared = Shared::new(None, wake, Status::Preparing);
        let thread_shared = Arc::clone(&shared);
        std::thread::spawn(move || {
            let shared = thread_shared;
            let cancel = shared.cancel.clone();
            let prepared =
                catch_unwind(AssertUnwindSafe(|| prepare(&cancel))).unwrap_or_else(|_| {
                    Err(SetupFailure::Packages(
                        "internal error while preparing the environment".into(),
                    ))
                });
            let (launcher, log) = match prepared {
                Ok(ready) => ready,
                Err(reason) => return shared.end(Status::SetupFailed(reason)),
            };
            {
                let mut state = lock(&shared.state);
                if state.stopping {
                    return;
                }
                if state.status == Status::Preparing {
                    state.status = Status::Starting;
                }
            }
            (shared.wake)();
            let channel = match launch::start(&launcher, &log) {
                Ok(channel) => channel,
                Err(err) => return shared.crash(err.to_string()),
            };
            shared.pid.store(channel.child.id(), Ordering::Relaxed);
            *lock(&shared.child) = Some(channel.child);
            if lock(&shared.state).stopping {
                // `stop` ran between the check and the store: it found no child.
                shared.kill_and_reap();
                return;
            }
            Shared::run_channel(&shared, channel.stdin, channel.stdout);
        });
        Host { shared }
    }

    /// Posts a job without ever blocking on the process. Returns the request
    /// identifier its answer will carry (a preview replaced before it left is
    /// never answered).
    pub fn post(&self, job: Job) -> Result<u64, PostError> {
        let id = {
            let mut state = lock(&self.shared.state);
            if state.status.is_over() {
                return Err(PostError::NotRunning);
            }
            let id = state.next_id;
            state.next_id += 1;
            state.mailbox.post(Queued {
                request_id: id,
                job,
            });
            id
        };
        self.shared.changed.notify_all();
        Ok(id)
    }

    /// Current status.
    pub fn status(&self) -> Status {
        lock(&self.shared.state).status.clone()
    }

    /// Since when a run is in flight, if one is.
    pub fn busy_since(&self) -> Option<Instant> {
        match lock(&self.shared.state).status {
            Status::Busy { since } => Some(since),
            _ => None,
        }
    }

    /// Takes the events reported since the last call.
    pub fn drain_events(&self) -> Vec<Event> {
        lock(&self.shared.state).events.drain(..).collect()
    }

    /// Tools announced by the child (empty before its hello).
    pub fn tools(&self) -> Vec<String> {
        lock(&self.shared.state).tools.clone()
    }

    /// The panel the extension declared: `None` before its hello or when it
    /// declared none, `Some(Err(..))` when the description is broken (the
    /// process is kept: the caller shows the error).
    pub fn ui(&self) -> Option<Result<UiDescription, DescribeError>> {
        lock(&self.shared.state).ui.clone()
    }

    /// Number of jobs waiting in the mailbox.
    pub fn pending(&self) -> usize {
        lock(&self.shared.state).mailbox.len()
    }

    /// Process identifier.
    pub fn pid(&self) -> u32 {
        self.shared.pid.load(Ordering::Relaxed)
    }

    /// True once the process has been reaped (or has ended).
    pub fn has_exited(&self) -> bool {
        lock(&self.shared.child)
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(Some(_))))
    }

    /// Kills the process now and reaps it. Pending jobs are dropped (a commit
    /// pending at Stop writes nothing). Idempotent.
    pub fn stop(&self) {
        // First: a preparation still running (uv building the environment) is
        // killed by its own thread within a few tens of milliseconds.
        self.shared.cancel.cancel();
        {
            let mut state = lock(&self.shared.state);
            state.stopping = true;
            if !matches!(state.status, Status::Crashed(_) | Status::SetupFailed(_)) {
                state.status = Status::Stopped;
            }
            state.mailbox.clear();
            state.in_flight = None;
        }
        self.shared.changed.notify_all();
        self.shared.kill_and_reap();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

fn writer_loop(shared: Arc<Shared>, mut stdin: ChildStdin) {
    if write_message(&mut stdin, &HostMessage::Hello { protocol: PROTOCOL }, &[]).is_err() {
        shared.crash("the extension process closed its input".into());
        return;
    }
    let mut cache = ColumnCache::default();
    loop {
        let queued = {
            let mut state = lock(&shared.state);
            loop {
                if state.stopping || state.status.is_over() {
                    return;
                }
                if state.status == Status::Ready {
                    if let Some(queued) = state.mailbox.take() {
                        state.status = Status::Busy {
                            since: Instant::now(),
                        };
                        state.in_flight = Some((queued.request_id, queued.job.purpose));
                        break queued;
                    }
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        // No lock is held while writing: a full pipe blocks only this thread.
        let mut frames = Vec::new();
        let written = cache.encode_job(&mut frames, &queued).and_then(|_| {
            stdin
                .write_all(&frames)
                .and_then(|_| stdin.flush())
                .map_err(FrameError::from)
        });
        if let Err(err) = written {
            shared.crash(format!("cannot write to the extension process: {err}"));
            return;
        }
        (shared.wake)();
    }
}

fn reader_loop(shared: Arc<Shared>, mut stdout: ChildStdout) {
    let hello = match expect_child_hello(&mut stdout) {
        Ok(hello) => hello,
        Err(err) => {
            shared.crash(describe_end(&shared, err));
            return;
        }
    };
    {
        let mut state = lock(&shared.state);
        if state.stopping {
            return;
        }
        state.tools = hello.tools;
        state.ui = hello.ui.as_ref().map(UiDescription::parse);
        state.status = Status::Ready;
    }
    shared.changed.notify_all();
    (shared.wake)();
    loop {
        match read_message::<_, ChildMessage>(&mut stdout) {
            Ok((message, block)) => {
                if let Err(reason) = handle_message(&shared, message, block) {
                    shared.crash(reason);
                    return;
                }
            }
            Err(err) => {
                shared.crash(describe_end(&shared, err));
                return;
            }
        }
    }
}

/// Words for the end of the channel, with the exit status if the process is
/// already gone.
fn describe_end(shared: &Shared, err: FrameError) -> String {
    match err {
        FrameError::Eof => {
            let status = lock(&shared.child)
                .as_mut()
                .and_then(|child| child.try_wait().ok().flatten());
            match status {
                Some(status) => format!("the extension process ended ({status})"),
                None => "the extension process closed its output".to_string(),
            }
        }
        other => format!("protocol error: {other}"),
    }
}

fn handle_message(shared: &Shared, message: ChildMessage, block: Vec<f64>) -> Result<(), String> {
    let mut state = lock(&shared.state);
    if state.stopping {
        return Ok(());
    }
    match message {
        ChildMessage::Hello { .. } => return Err("protocol error: second hello".into()),
        ChildMessage::Result {
            request_id,
            outputs,
            notes,
            rescale,
        } => {
            let Some((expected, purpose)) = state.in_flight else {
                return Err(format!("protocol error: unexpected result {request_id}"));
            };
            if expected != request_id {
                return Err(format!(
                    "protocol error: result {request_id}, expected {expected}"
                ));
            }
            let mut start = 0;
            let outputs = outputs
                .into_iter()
                .map(|o| {
                    let values = block[start..start + o.len].to_vec();
                    start += o.len;
                    OutputData {
                        name: o.name,
                        values,
                        replaces: o.replaces,
                    }
                })
                .collect();
            state.events.push_back(Event::Finished {
                request_id,
                purpose,
                outputs,
                notes,
                rescale,
            });
            state.in_flight = None;
            state.status = Status::Ready;
        }
        ChildMessage::Error {
            request_id,
            kind,
            message,
        } => {
            let purpose = match (state.in_flight, request_id) {
                (Some((id, purpose)), Some(wanted)) if id == wanted => Some(purpose),
                _ => None,
            };
            if purpose.is_some() {
                state.in_flight = None;
                state.status = Status::Ready;
            }
            state.events.push_back(Event::Failed {
                request_id,
                purpose,
                kind,
                message,
            });
        }
    }
    drop(state);
    shared.changed.notify_all();
    (shared.wake)();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::read_message;
    use serde_json::json;

    fn job(purpose: Purpose, tag: i64, columns: Vec<ColumnData>) -> Job {
        Job {
            tool: "t".into(),
            settings: json!({ "tag": tag }),
            columns,
            purpose,
        }
    }

    fn queued(id: u64, purpose: Purpose, tag: i64) -> Queued {
        Queued {
            request_id: id,
            job: job(purpose, tag, vec![]),
        }
    }

    fn column(slot: u32, epoch: u64, version: u64) -> ColumnData {
        ColumnData {
            slot,
            source: ColumnSource::Column(NodeId::from_raw(1)),
            epoch,
            version,
            values: Arc::new(vec![1.0, 2.0, 3.0]),
        }
    }

    #[test]
    fn a_hundred_previews_while_busy_send_one_with_the_last_settings() {
        let mut mailbox = Mailbox::default();
        for i in 0..100 {
            mailbox.post(queued(i + 1, Purpose::Preview, i as i64));
        }
        assert_eq!(mailbox.len(), 1);
        let sent = mailbox.take().unwrap();
        assert_eq!(sent.job.settings, json!({ "tag": 99 }));
        assert!(mailbox.take().is_none());
    }

    #[test]
    fn a_commit_leaves_before_the_preview_and_is_never_overwritten() {
        let mut mailbox = Mailbox::default();
        mailbox.post(queued(1, Purpose::Commit, 1));
        mailbox.post(queued(2, Purpose::Preview, 2));
        mailbox.post(queued(3, Purpose::Preview, 3));
        mailbox.post(queued(4, Purpose::Commit, 4));
        let order: Vec<u64> = std::iter::from_fn(|| mailbox.take())
            .map(|q| q.request_id)
            .collect();
        assert_eq!(order, vec![1, 4, 3]);
    }

    #[test]
    fn a_preview_posted_before_a_commit_still_gives_way_to_it() {
        let mut mailbox = Mailbox::default();
        mailbox.post(queued(1, Purpose::Preview, 1));
        mailbox.post(queued(2, Purpose::Commit, 2));
        assert_eq!(mailbox.take().unwrap().request_id, 2);
        assert_eq!(mailbox.take().unwrap().request_id, 1);
    }

    fn count_blocks(bytes: &[u8]) -> (usize, usize) {
        let mut input = bytes;
        let (mut columns, mut runs) = (0, 0);
        while !input.is_empty() {
            match read_message::<_, HostMessage>(&mut input).unwrap().0 {
                HostMessage::Columns { .. } => columns += 1,
                HostMessage::Run { .. } => runs += 1,
                _ => {}
            }
        }
        (columns, runs)
    }

    #[test]
    fn the_same_column_version_is_sent_once() {
        let mut cache = ColumnCache::default();
        let mut out = Vec::new();
        for id in 1..=3 {
            let q = Queued {
                request_id: id,
                job: job(Purpose::Preview, 0, vec![column(7, 1, 5)]),
            };
            cache.encode_job(&mut out, &q).unwrap();
        }
        assert_eq!(count_blocks(&out), (1, 3));
    }

    #[test]
    fn a_new_version_or_a_new_epoch_is_sent_again() {
        let mut cache = ColumnCache::default();
        let mut out = Vec::new();
        for (epoch, version) in [(1, 5), (1, 6), (2, 6), (2, 6)] {
            let q = Queued {
                request_id: 1,
                job: job(Purpose::Commit, 0, vec![column(7, epoch, version)]),
            };
            cache.encode_job(&mut out, &q).unwrap();
        }
        // (1,5), (1,6) and (2,6) are three sends; the last repeats (2,6).
        assert_eq!(count_blocks(&out), (3, 4));
    }

    /// Built columns are born at version 0: picking another one into the same
    /// slot must still send its block (#767).
    #[test]
    fn another_source_of_the_same_version_is_sent_again() {
        let mut cache = ColumnCache::default();
        let mut out = Vec::new();
        let sheet = NodeId::from_raw(9);
        let sources = [
            ColumnSource::Column(NodeId::from_raw(1)),
            ColumnSource::Column(NodeId::from_raw(2)),
            ColumnSource::Row { sheet, row: 0 },
            ColumnSource::Row { sheet, row: 1 },
            ColumnSource::Row { sheet, row: 1 },
        ];
        for source in sources {
            let q = Queued {
                request_id: 1,
                job: job(
                    Purpose::Commit,
                    0,
                    vec![ColumnData {
                        source,
                        ..column(7, 1, 0)
                    }],
                ),
            };
            cache.encode_job(&mut out, &q).unwrap();
        }
        assert_eq!(count_blocks(&out), (4, 5));
    }

    #[test]
    fn two_slots_are_independent() {
        let mut cache = ColumnCache::default();
        let mut out = Vec::new();
        let q = Queued {
            request_id: 1,
            job: job(Purpose::Commit, 0, vec![column(1, 1, 1), column(2, 1, 1)]),
        };
        cache.encode_job(&mut out, &q).unwrap();
        assert_eq!(count_blocks(&out), (2, 1));
    }
}
