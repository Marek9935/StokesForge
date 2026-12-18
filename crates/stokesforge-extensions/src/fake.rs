//! An in-memory extension process, for the tests of the crates above (feature
//! `test-support`, never in a normal build).
//!
//! It keeps the contract of [`crate::host::Host`] that the application relies
//! on, with the **same** [`Mailbox`] (previews share one slot, commits queue,
//! a commit leaves before a preview, one job in flight), but no thread and no
//! pipe: the test drives it.
//!
//! - [`FakeProcess::take_next`] moves the next job out of the mailbox (status
//!   `Busy`); [`FakeProcess::answer`] finishes it with the closure's reply;
//!   [`FakeProcess::step`] does both; [`FakeProcess::run_pending`] empties the
//!   mailbox. A test that wants "the child is busy while the user keeps
//!   dragging" calls `take_next`, posts more, then `answer`.
//! - [`FakeProcess::crash`] ends it like a dead process (mailbox emptied).
//! - [`FakeStarter`] is the [`ProcessStarter`] of a test: it hands out
//!   [`FakeProcess`]es and keeps a handle on each.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::host::{Event, Job, Mailbox, OutputData, PostError, Queued, Status, Wake};
use crate::launch::LaunchError;
use crate::message::Purpose;
use crate::process::{ExtensionProcess, ProcessStarter};
use crate::ui::{DescribeError, UiDescription};

/// What the fake tool answers to a job.
#[derive(Debug, Clone, PartialEq)]
pub enum FakeReply {
    /// A result.
    Outputs {
        /// The outputs.
        outputs: Vec<OutputData>,
        /// The notes of the tool.
        notes: Option<serde_json::Map<String, serde_json::Value>>,
        /// The tool asks for a rescale.
        rescale: bool,
    },
    /// An error of the tool.
    Failure {
        /// Machine-readable kind.
        kind: String,
        /// Detail.
        message: String,
    },
}

type Compute = Box<dyn FnMut(&Job) -> FakeReply + Send>;

struct State {
    status: Status,
    mailbox: Mailbox,
    in_flight: Option<Queued>,
    events: Vec<Event>,
    tools: Vec<String>,
    ui: Option<Result<UiDescription, DescribeError>>,
    next_id: u64,
    left: Vec<Job>,
    compute: Compute,
}

struct Shared {
    state: Mutex<State>,
    wake: Wake,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A handle on an in-memory process; clones share the process.
#[derive(Clone)]
pub struct FakeProcess {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for FakeProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeProcess")
            .field("status", &self.status())
            .finish()
    }
}

impl FakeProcess {
    /// A ready process with one tool, no panel and a tool that answers with
    /// an empty result.
    pub fn new(wake: Wake) -> Self {
        FakeProcess {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    status: Status::Ready,
                    mailbox: Mailbox::default(),
                    in_flight: None,
                    events: Vec::new(),
                    tools: vec!["tool".to_string()],
                    ui: None,
                    next_id: 1,
                    left: Vec::new(),
                    compute: Box::new(|_| FakeReply::Outputs {
                        outputs: Vec::new(),
                        notes: None,
                        rescale: false,
                    }),
                }),
                wake,
            }),
        }
    }

    /// Sets what the tool answers.
    pub fn set_compute(&self, compute: impl FnMut(&Job) -> FakeReply + Send + 'static) {
        lock(&self.shared.state).compute = Box::new(compute);
    }

    /// Sets the panel the process declares.
    pub fn set_ui(&self, ui: Option<Result<UiDescription, DescribeError>>) {
        lock(&self.shared.state).ui = ui;
    }

    /// Sets the tools the process announces.
    pub fn set_tools(&self, tools: Vec<String>) {
        lock(&self.shared.state).tools = tools;
    }

    /// Puts the process in any status (`Preparing`, `SetupFailed`…): the
    /// mailbox is emptied when it is over (#641).
    pub fn set_status(&self, status: Status) {
        {
            let mut state = lock(&self.shared.state);
            if status.is_over() {
                state.mailbox.clear();
                state.in_flight = None;
            }
            state.status = status;
        }
        (self.shared.wake)();
    }

    /// Goes back to `Starting` (no hello yet).
    pub fn set_starting(&self) {
        lock(&self.shared.state).status = Status::Starting;
    }

    /// The hello arrives: `Starting` becomes `Ready`.
    pub fn hello(&self) {
        {
            let mut state = lock(&self.shared.state);
            if state.status == Status::Starting {
                state.status = Status::Ready;
            }
        }
        (self.shared.wake)();
    }

    /// Moves the next job out of the mailbox: the status becomes `Busy`.
    /// `None` if the process is not ready or nothing waits.
    pub fn take_next(&self) -> Option<u64> {
        let mut state = lock(&self.shared.state);
        if state.status != Status::Ready {
            return None;
        }
        let queued = state.mailbox.take()?;
        let id = queued.request_id;
        state.left.push(queued.job.clone());
        state.status = Status::Busy {
            since: Instant::now(),
        };
        state.in_flight = Some(queued);
        Some(id)
    }

    /// Finishes the job in flight with the reply of the tool; `false` if none.
    pub fn answer(&self) -> bool {
        {
            let mut state = lock(&self.shared.state);
            let Some(queued) = state.in_flight.take() else {
                return false;
            };
            let reply = (state.compute)(&queued.job);
            let purpose = queued.job.purpose;
            let event = match reply {
                FakeReply::Outputs {
                    outputs,
                    notes,
                    rescale,
                } => Event::Finished {
                    request_id: queued.request_id,
                    purpose,
                    outputs,
                    notes,
                    rescale,
                },
                FakeReply::Failure { kind, message } => Event::Failed {
                    request_id: Some(queued.request_id),
                    purpose: Some(purpose),
                    kind,
                    message,
                },
            };
            state.events.push(event);
            state.status = Status::Ready;
        }
        (self.shared.wake)();
        true
    }

    /// `take_next` then `answer`; `false` if nothing was waiting.
    pub fn step(&self) -> bool {
        self.take_next().is_some() && self.answer()
    }

    /// Runs every pending job; returns how many left.
    pub fn run_pending(&self) -> usize {
        let mut count = 0;
        while self.step() {
            count += 1;
        }
        count
    }

    /// Makes the process look dead: the mailbox is emptied.
    pub fn crash(&self, reason: &str) {
        {
            let mut state = lock(&self.shared.state);
            state.status = Status::Crashed(reason.to_string());
            state.mailbox.clear();
            state.in_flight = None;
        }
        (self.shared.wake)();
    }

    /// Makes the status `Busy` since `since` (to test the Stop threshold).
    pub fn set_busy_since(&self, since: Instant) {
        lock(&self.shared.state).status = Status::Busy { since };
    }

    /// Every job that left the mailbox so far, in order.
    pub fn left(&self) -> Vec<Job> {
        lock(&self.shared.state).left.clone()
    }

    /// The purposes of the jobs that left, in order.
    pub fn left_purposes(&self) -> Vec<Purpose> {
        lock(&self.shared.state)
            .left
            .iter()
            .map(|j| j.purpose)
            .collect()
    }
}

impl ExtensionProcess for FakeProcess {
    fn post(&self, job: Job) -> Result<u64, PostError> {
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
        Ok(id)
    }

    fn status(&self) -> Status {
        lock(&self.shared.state).status.clone()
    }

    fn drain_events(&self) -> Vec<Event> {
        std::mem::take(&mut lock(&self.shared.state).events)
    }

    fn tools(&self) -> Vec<String> {
        lock(&self.shared.state).tools.clone()
    }

    fn ui(&self) -> Option<Result<UiDescription, DescribeError>> {
        lock(&self.shared.state).ui.clone()
    }

    fn pending(&self) -> usize {
        lock(&self.shared.state).mailbox.len()
    }

    fn stop(&self) {
        let mut state = lock(&self.shared.state);
        state.status = Status::Stopped;
        state.mailbox.clear();
        state.in_flight = None;
    }
}

/// How a [`FakeStarter`] builds each process.
type Setup = Box<dyn Fn(&FakeProcess) + Send + Sync>;

/// The starter of a test: every `start` makes a [`FakeProcess`] and keeps a
/// handle on it.
pub struct FakeStarter {
    started: Mutex<Vec<(PathBuf, FakeProcess)>>,
    setup: Mutex<Setup>,
    refuse: Mutex<Option<String>>,
    interpreters: Mutex<Vec<(PathBuf, PathBuf)>>,
    logs: Option<PathBuf>,
}

impl FakeStarter {
    /// A starter whose processes are plain [`FakeProcess::new`].
    pub fn new() -> Arc<Self> {
        Arc::new(FakeStarter {
            started: Mutex::new(Vec::new()),
            setup: Mutex::new(Box::new(|_| {})),
            refuse: Mutex::new(None),
            interpreters: Mutex::new(Vec::new()),
            logs: Some(PathBuf::from("logs")),
        })
    }

    /// Sets what is done to each new process (panel, tool, tools…).
    pub fn set_setup(&self, setup: impl Fn(&FakeProcess) + Send + Sync + 'static) {
        *lock(&self.setup) = Box::new(setup);
    }

    /// The next `start` fails with this message (once).
    pub fn refuse_next(&self, message: &str) {
        *lock(&self.refuse) = Some(message.to_string());
    }

    /// How many processes were started.
    pub fn starts(&self) -> usize {
        lock(&self.started).len()
    }

    /// The `index`-th process started.
    pub fn process(&self, index: usize) -> Option<FakeProcess> {
        lock(&self.started).get(index).map(|(_, p)| p.clone())
    }

    /// The last process started.
    pub fn last(&self) -> Option<FakeProcess> {
        lock(&self.started).last().map(|(_, p)| p.clone())
    }

    /// The (file, interpreter) pairs of the starts that were given an
    /// interpreter picked by the user (#641), in order.
    pub fn interpreters(&self) -> Vec<(PathBuf, PathBuf)> {
        lock(&self.interpreters).clone()
    }

    /// The file the `index`-th process was started on.
    pub fn file(&self, index: usize) -> Option<PathBuf> {
        lock(&self.started).get(index).map(|(f, _)| f.clone())
    }
}

impl ProcessStarter for FakeStarter {
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        if let Some(message) = lock(&self.refuse).take() {
            return Err(LaunchError::Spawn {
                program: file.to_path_buf(),
                source: std::io::Error::other(message),
            });
        }
        let process = FakeProcess::new(wake);
        (lock(&self.setup))(&process);
        lock(&self.started).push((file.to_path_buf(), process.clone()));
        Ok(Box::new(process))
    }

    fn start_with_interpreter(
        &self,
        file: &Path,
        interpreter: &Path,
        wake: Wake,
    ) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        lock(&self.interpreters).push((file.to_path_buf(), interpreter.to_path_buf()));
        self.start(file, wake)
    }

    fn log_path(&self, file: &Path) -> Option<PathBuf> {
        self.logs
            .as_ref()
            .map(|logs| crate::launch::log_path(logs, file))
    }
}
