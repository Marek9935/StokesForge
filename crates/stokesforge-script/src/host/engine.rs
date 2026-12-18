//! The host side of the script runner: an engine thread that owns the process.
//!
//! # One write group per run, kept on the host
//!
//! The context ([`crate::context::ScriptContext`]) opens an exclusive macro at the
//! first mutation, like the embedded engine did. A read-only run leaves the
//! session available. When the runner says `done`, the group is committed or
//! aborted (exception, Stop requested). **New**: if the process ends in the
//! middle of a run (it crashed, was killed, `os._exit`), the group is aborted:
//! the session is never left reserved by a script that no longer exists.
//!
//! # Threads
//!
//! * the **engine thread** (`stokesforge-script`) starts the process, reads its
//!   frames and serves the calls, one run at a time;
//! * an **interruption thread** (`stokesforge-script-irq`) exists so that
//!   [`ScriptEngine::interrupt`] **never** blocks: it writes the `interrupt`
//!   frame, which may wait for the pipe, in place of the caller.
//!
//! # Two flags, not one
//!
//! `busy` is set by [`ScriptEngine::run`] **before** the work is sent: it serves
//! the [`ScriptError::Busy`] refusal. `running` is set when the runner says
//! `started`, that is once the file environment is set up and the script is about
//! to start, and it is what [`ScriptEngine::is_running`] returns.
//!
//! # Stop, in two halves
//!
//! 1. the host **answers the next call** of the script with `interrupted`: it
//!    catches a script that loops while calling the API, at no extra cost;
//! 2. the runner raises `KeyboardInterrupt` in its main thread
//!    (`PyThreadState_SetAsyncExc` from its reader thread, `_client.Link`): it
//!    catches a **pure** Python loop.
//!
//! Stop never kills the process (as it never did): a long native call (a numpy
//! operation on ten million points) runs to the end. A script that swallows
//! the exception in a pure Python loop that never calls `pyst` resists; one that
//! calls `pyst` is stopped by the first half.
//!
//! The `interrupt` frame names the **generation** of the run it targets, so a
//! Stop that arrives after the end of a run never hits the next one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

use stokesforge_core::NodeId;
use stokesforge_extensions::frame::{read_message, write_message, FrameError};
use stokesforge_extensions::launch::{self, Launcher};
use stokesforge_session::SessionHandle;

use super::dispatch::{self, Answer, Refusal};
use super::error::ScriptError;
use crate::context::{ScriptContext, Shared};
use crate::outcome::ScriptOutcome;
use crate::runtime::{self, RunnerScript};
use crate::themes::ThemeLibrary;
use crate::wire::{
    chunks, pack_bytes, split_done, ChildMessage, HostMessage, Source as WireSource, PROTOCOL,
};

/// Where the standard error of the Python process goes.
#[derive(Debug, Clone)]
enum Stderr {
    /// A log file, emptied at the first start and appended to afterwards.
    Log(PathBuf),
    /// The host's own (the command line).
    Inherit,
}

/// The interpreter the scripts run in, and the folders around it.
#[derive(Debug, Clone)]
pub struct ScriptPython {
    python: PathBuf,
    runtime: PathBuf,
    stderr: Stderr,
}

impl ScriptPython {
    /// `python`: an **absolute** path to the interpreter (the one uv prepared,
    /// see `UvEnvironment::prepare_default`; never found through `PATH`).
    /// `runtime`: the folder the `pyst` package is written under. `log`: where
    /// the process's standard error goes (`print` at the C level, a crash
    /// message, the traceback of a broken start).
    pub fn new(
        python: impl Into<PathBuf>,
        runtime: impl Into<PathBuf>,
        log: impl Into<PathBuf>,
    ) -> Self {
        Self {
            python: python.into(),
            runtime: runtime.into(),
            stderr: Stderr::Log(log.into()),
        }
    }

    /// The process writes its standard error where the host's goes (the
    /// command line: the user reads it in the terminal).
    #[must_use]
    pub fn inherit_stderr(mut self) -> Self {
        self.stderr = Stderr::Inherit;
        self
    }
}

/// A job to run and the single-use reply channel that is its own.
struct Job {
    source: Source,
    reply: mpsc::Sender<Result<ScriptOutcome, ScriptError>>,
}

/// What a job runs.
enum Source {
    /// Python text, in the console's persistent namespace.
    Text(String),
    /// A Python file (#552), read on the engine thread and run in a fresh
    /// namespace with its folder importable.
    File(PathBuf),
}

/// Message sent to the engine thread.
enum Message {
    Run(Job),
    Stop,
}

/// Message sent to the interruption thread.
enum InterruptMessage {
    /// Tell the runner to interrupt the run of this generation.
    Now(u64),
    Stop,
}

/// The channel to the process, shared with the interruption thread and `Drop`.
#[derive(Default)]
struct Writer {
    stdin: Mutex<Option<std::process::ChildStdin>>,
}

impl Writer {
    /// Writes one frame; `false` if there is no process or the pipe is broken.
    fn send(&self, message: &HostMessage, block: &[f64]) -> bool {
        let Ok(mut guard) = self.stdin.lock() else {
            return false;
        };
        let Some(stdin) = guard.as_mut() else {
            return false;
        };
        write_message(stdin, message, block).is_ok()
    }

    fn set(&self, stdin: Option<std::process::ChildStdin>) {
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = stdin;
        }
    }
}

/// The script engine: a permanent service that owns the runner process.
///
/// `run` can be called from any thread; this is how the interface calls it,
/// without ever touching Python itself.
pub struct ScriptEngine {
    jobs: mpsc::Sender<Message>,
    interrupts: mpsc::Sender<InterruptMessage>,
    shared: Arc<Shared>,
    writer: Arc<Writer>,
    engine_thread: Option<JoinHandle<()>>,
    interrupt_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for ScriptEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptEngine")
            .field("running", &self.is_running())
            .finish_non_exhaustive()
    }
}

impl ScriptEngine {
    /// Starts the engine and the Python process, and waits for the runner's
    /// greeting: an `Ok` means "a script can start".
    ///
    /// `session` is the handle to the actor that scripts will drive; `python`
    /// says where the interpreter is.
    ///
    /// # Errors
    ///
    /// [`ScriptError::Thread`] if the system refuses to create a thread,
    /// [`ScriptError::Install`] if the runner files cannot be written,
    /// [`ScriptError::Launch`] if the interpreter cannot be started,
    /// [`ScriptError::Startup`] if it starts but the runner does not greet.
    pub fn spawn(session: SessionHandle, python: ScriptPython) -> Result<Self, ScriptError> {
        // The engine is always a sender distinct from its caller: a plain
        // clone provided by the host must not absorb its writes into the
        // script's macro (nor let the script abort the host's own).
        let session = session.with_new_identity();
        let runner = runtime::install(&python.runtime).map_err(ScriptError::Install)?;
        let shared = Arc::new(Shared::default());
        let writer = Arc::new(Writer::default());
        let (jobs_tx, jobs_rx) = mpsc::channel();
        let (init_tx, init_rx) = mpsc::channel();

        let mut engine = Engine {
            python,
            runner,
            context: Arc::new(ScriptContext::new(session, Arc::clone(&shared))),
            shared: Arc::clone(&shared),
            writer: Arc::clone(&writer),
            child: None,
            started_before: false,
        };
        let engine_thread = thread::Builder::new()
            .name("stokesforge-script".to_owned())
            .spawn(move || {
                let first = engine.ensure_child();
                let failed = first.is_err();
                let _ = init_tx.send(first);
                if !failed {
                    engine.serve(&jobs_rx);
                }
                engine.stop_child();
            })?;
        match init_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = engine_thread.join();
                return Err(error);
            }
            // The thread vanished without a word: only a panic can do that.
            Err(_) => {
                let _ = engine_thread.join();
                return Err(ScriptError::Stopped);
            }
        }

        let (interrupts_tx, interrupts_rx) = mpsc::channel();
        let irq_writer = Arc::clone(&writer);
        let interrupt_thread = match thread::Builder::new()
            .name("stokesforge-script-irq".to_owned())
            .spawn(move || interrupt_main(&interrupts_rx, &irq_writer))
        {
            Ok(thread) => thread,
            Err(error) => {
                // Do not leave an orphaned engine thread behind.
                let _ = jobs_tx.send(Message::Stop);
                let _ = engine_thread.join();
                return Err(ScriptError::Thread(error));
            }
        };
        Ok(Self {
            jobs: jobs_tx,
            interrupts: interrupts_tx,
            shared,
            writer,
            engine_thread: Some(engine_thread),
            interrupt_thread: Some(interrupt_thread),
        })
    }

    /// Tells the engine under which path the project is saved (`None`: it is not
    /// yet). This is what `pyst.save()` writes; the host calls it
    /// before each run. Touches neither the session nor Python.
    pub fn set_project_path(&self, path: Option<PathBuf>) {
        if let Ok(mut current) = self.shared.project_path.lock() {
            *current = path;
        }
    }

    /// Tells the engine which themes `pyst.apply_theme` and `pyst.themes` know
    /// besides those of the project (#546). The host calls it before **each**
    /// run (the engine is reused, the library changes between runs). `None`:
    /// the original built-ins, by key and English name.
    pub fn set_theme_library(&self, library: Option<ThemeLibrary>) {
        if let Ok(mut current) = self.shared.theme_library.lock() {
            *current = library.map(Arc::new);
        }
    }

    /// Forbids `pyst.save()` (without argument) from overwriting `path`: the host
    /// puts there the source of a read that discarded data. `pyst.save_as`
    /// stays allowed. To be set again before each run.
    pub fn set_protected_path(&self, path: Option<PathBuf>) {
        if let Ok(mut current) = self.shared.protected_path.lock() {
            *current = path;
        }
    }

    /// `(model, geometry)` revision of the script's last `save`/`save_as`
    /// since the last call, once only: the host takes it so as not to
    /// leave the project "modified".
    pub fn take_saved_revision(&self) -> Option<(u64, u64)> {
        self.shared
            .saved_revision
            .lock()
            .ok()
            .and_then(|mut saved| saved.take())
    }

    /// The project's current path as the script sees it: the one set by
    /// [`Self::set_project_path`], or that of a `pyst.save_as` since.
    pub fn project_path(&self) -> Option<PathBuf> {
        self.shared
            .project_path
            .lock()
            .ok()
            .and_then(|path| path.clone())
    }

    /// Runs a Python source and **blocks** until it ends.
    ///
    /// Callable from any thread. The namespace is **kept from one run to the
    /// next**, as in a console, for as long as the Python process lives: a
    /// variable set by a script stays visible to the next. A process that died
    /// (see [`ScriptError::ProcessEnded`]) is replaced by a fresh one, with a
    /// fresh namespace.
    ///
    /// # Errors
    ///
    /// [`ScriptError::Busy`] if a script is already running,
    /// [`ScriptError::Stopped`] if the engine is stopped,
    /// [`ScriptError::ProcessEnded`] if the Python process ended during the run.
    /// An exception **of the script** is not an error here: it is returned in
    /// [`ScriptOutcome::error`], with its traceback.
    pub fn run(&self, source: &str) -> Result<ScriptOutcome, ScriptError> {
        self.submit(Source::Text(source.to_owned()))
    }

    /// Runs a Python **file** like `python file.py` and **blocks** until it ends
    /// (#552).
    ///
    /// The file is read on the engine thread, and its bytes are compiled in the
    /// runner, so a byte order mark, CRLF line ends, an encoding declaration and
    /// `from __future__` are accepted. It runs in a **fresh namespace**,
    /// discarded at the end (the console's variables do not move and do not see
    /// it), with `__name__ == "__main__"`, an absolute `__file__`,
    /// `sys.argv == [path]`, and the folder of `path` first in `sys.path`.
    /// Nothing is written next to the file (no `__pycache__`). After the run,
    /// `sys.path`, `sys.argv`, `sys.modules["__main__"]` are as before and the
    /// modules imported from the script's folder are forgotten.
    ///
    /// # Errors
    ///
    /// [`ScriptError::ReadFile`] if the file cannot be read, plus the errors of
    /// [`ScriptEngine::run`].
    pub fn run_file(&self, path: &Path) -> Result<ScriptOutcome, ScriptError> {
        self.submit(Source::File(path.to_path_buf()))
    }

    /// Sends a job to the engine thread and waits for its reply.
    fn submit(&self, source: Source) -> Result<ScriptOutcome, ScriptError> {
        if self
            .shared
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(ScriptError::Busy);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let job = Job {
            source,
            reply: reply_tx,
        };
        if self.jobs.send(Message::Run(job)).is_err() {
            self.shared.busy.store(false, Ordering::Release);
            return Err(ScriptError::Stopped);
        }
        reply_rx
            .recv()
            .map_err(|_| {
                self.shared.busy.store(false, Ordering::Release);
                ScriptError::Stopped
            })
            .and_then(|reply| reply)
    }

    /// Requests the running script to stop. No effect if there is none.
    ///
    /// **Does not block**: sets a flag (the host answers the next call of the
    /// script with `interrupted`) and posts a message to the interruption
    /// thread, which tells the runner.
    pub fn interrupt(&self) {
        self.shared
            .interrupt_requested
            .store(true, Ordering::Release);
        let generation = self.shared.generation.load(Ordering::Acquire);
        let _ = self.interrupts.send(InterruptMessage::Now(generation));
    }

    /// True while a script is running.
    ///
    /// Becomes true when the runner says the script is about to start, not as
    /// soon as [`ScriptEngine::run`] is called: this offset is what makes an
    /// interruption requested "while it is running" impossible to lose.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    /// Stops both threads and the Python process, and waits for the threads.
    ///
    /// If a script is still running, its run is carried to completion before
    /// the stop; the stop is not an interruption. Call
    /// [`ScriptEngine::interrupt`] first if you want to cut it short.
    ///
    /// # Errors
    ///
    /// [`ScriptError::Stopped`] if either thread panicked.
    pub fn shutdown(mut self) -> Result<(), ScriptError> {
        let _ = self.jobs.send(Message::Stop);
        let _ = self.interrupts.send(InterruptMessage::Stop);
        let mut panicked = false;
        if let Some(thread) = self.engine_thread.take() {
            panicked |= thread.join().is_err();
        }
        if let Some(thread) = self.interrupt_thread.take() {
            panicked |= thread.join().is_err();
        }
        if panicked {
            return Err(ScriptError::Stopped);
        }
        Ok(())
    }
}

impl Drop for ScriptEngine {
    /// Requests both threads to stop **without waiting for them**, and closes
    /// the channel: the Python process sees the end of its input and ends, even
    /// if a script loops forever (the run then ends with
    /// [`ScriptError::ProcessEnded`]). Whoever wants the guarantee that
    /// everything is over calls [`ScriptEngine::shutdown`].
    fn drop(&mut self) {
        let _ = self.jobs.send(Message::Stop);
        let _ = self.interrupts.send(InterruptMessage::Stop);
        if self.engine_thread.is_some() {
            self.writer.set(None);
        }
    }
}

/// Interruption thread loop.
fn interrupt_main(messages: &mpsc::Receiver<InterruptMessage>, writer: &Writer) {
    while let Ok(message) = messages.recv() {
        match message {
            InterruptMessage::Stop => break,
            InterruptMessage::Now(generation) => {
                writer.send(&HostMessage::Interrupt { generation }, &[]);
            }
        }
    }
}

/// The process and what the host reads from it.
struct ChildProcess {
    process: Child,
    stdout: ChildStdout,
}

/// What the engine thread owns.
struct Engine {
    python: ScriptPython,
    runner: RunnerScript,
    context: Arc<ScriptContext>,
    shared: Arc<Shared>,
    writer: Arc<Writer>,
    child: Option<ChildProcess>,
    /// The log is emptied at the first start, appended to afterwards.
    started_before: bool,
}

/// What the loop reading the runner's frames ended with.
enum Ended {
    /// `done`: the text and the child's idea of the interruption.
    Done {
        stdout: String,
        stderr: String,
        error: Option<String>,
        interrupted: bool,
    },
    /// The process is gone or broke the protocol.
    Lost(String),
}

impl Engine {
    /// The job loop.
    fn serve(&mut self, jobs: &mpsc::Receiver<Message>) {
        for message in jobs {
            match message {
                Message::Stop => break,
                Message::Run(job) => {
                    let outcome = self.execute(&job.source);
                    // The `busy` flag drops BEFORE the reply: otherwise a client
                    // that relaunches at once would still see the engine busy.
                    self.shared.busy.store(false, Ordering::Release);
                    let _ = job.reply.send(outcome);
                }
            }
        }
    }

    /// Starts the process if there is none, and greets it.
    fn ensure_child(&mut self) -> Result<(), ScriptError> {
        if self.child.is_some() {
            return Ok(());
        }
        let mut launcher = Launcher::python_runner(&self.python.python, self.runner.script());
        let log = match &self.python.stderr {
            Stderr::Log(log) => {
                if self.started_before {
                    launcher = launcher.append_log();
                }
                log.clone()
            }
            Stderr::Inherit => {
                launcher = launcher.inherit_stderr();
                PathBuf::new()
            }
        };
        self.started_before = true;
        let channel = launch::start(&launcher, &log)?;
        let launch::Channel {
            child: process,
            stdin,
            mut stdout,
        } = channel;
        self.writer.set(Some(stdin));
        let greeting = read_message::<_, ChildMessage>(&mut stdout);
        let failure = match greeting {
            Ok((ChildMessage::Hello { protocol }, _)) if protocol == PROTOCOL => {
                if self
                    .writer
                    .send(&HostMessage::Hello { protocol: PROTOCOL }, &[])
                {
                    self.child = Some(ChildProcess { process, stdout });
                    return Ok(());
                }
                "the process closed its input".to_owned()
            }
            Ok((ChildMessage::Hello { protocol }, _)) => {
                format!("it speaks protocol {protocol}, this application {PROTOCOL}")
            }
            Ok((ChildMessage::Error { message, .. }, _)) => message,
            Ok((other, _)) => format!("expected a greeting, got {other:?}"),
            Err(FrameError::Eof) => "it ended before it greeted the application".to_owned(),
            Err(error) => error.to_string(),
        };
        self.child = Some(ChildProcess { process, stdout });
        let status = self.stop_child();
        Err(ScriptError::Startup(match status {
            Some(status) => format!("{failure} ({status})"),
            None => failure,
        }))
    }

    /// Ends the process, if any, and says how it ended. Closing the input
    /// asks it to leave; the kill is for a process stuck in native code
    /// (nothing of a script's Python state needs to survive).
    fn stop_child(&mut self) -> Option<String> {
        self.writer.send(&HostMessage::Shutdown, &[]);
        self.writer.set(None);
        let mut child = self.child.take()?;
        let _ = child.process.kill();
        child.process.wait().ok().map(|status| status.to_string())
    }

    /// Runs a job: file read, process ensured, `run` sent, calls served.
    fn execute(&mut self, source: &Source) -> Result<ScriptOutcome, ScriptError> {
        let (kind, path, bytes) = match source {
            Source::Text(text) => (WireSource::Text, None, text.clone().into_bytes()),
            Source::File(path) => {
                let bytes = std::fs::read(path).map_err(|error| ScriptError::ReadFile {
                    path: path.clone(),
                    source: error,
                })?;
                (
                    WireSource::File,
                    Some(path.to_string_lossy().into_owned()),
                    bytes,
                )
            }
        };
        self.ensure_child()?;

        // Reset BEFORE the run is sent: an interruption requested while
        // `is_running()` is already true can no longer be erased by this line.
        self.shared
            .interrupt_requested
            .store(false, Ordering::Release);
        let generation = self.shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
        // A file run is its own run: the versions read by the console do not
        // protect it, and it does not protect the console.
        let console_versions: Option<HashMap<(NodeId, u64), u64>> =
            path.as_ref().map(|_| self.context.take_versions());

        let run = HostMessage::Run {
            generation,
            source: kind,
            path,
            len: bytes.len(),
        };
        let ended = if self.writer.send(&run, &pack_bytes(&bytes)) {
            self.read_run(generation)
        } else {
            Ended::Lost("the process closed its input".to_owned())
        };
        self.shared.running.store(false, Ordering::Release);

        let result = match ended {
            Ended::Done {
                stdout,
                stderr,
                mut error,
                interrupted,
            } => {
                let interrupted = interrupted || self.context.interrupt_requested();
                // The group is closed with the script gone for good: a refused
                // commit is an error of the run, not of the engine.
                if let Err(refused) = self.context.finish_write(error.is_none() && !interrupted) {
                    let refusal = Refusal::from(refused);
                    error.get_or_insert_with(|| {
                        format!("pyst: {}: {}", refusal.kind, refusal.message)
                    });
                }
                Ok(ScriptOutcome {
                    stdout,
                    stderr,
                    error,
                    interrupted,
                })
            }
            Ended::Lost(why) => {
                // The script is gone: whatever it wrote goes with it.
                let _ = self.context.finish_write(false);
                let status = self.stop_child();
                Err(ScriptError::ProcessEnded(match status {
                    Some(status) => format!("{why} ({status})"),
                    None => why,
                }))
            }
        };
        if let Some(versions) = console_versions {
            self.context.restore_versions(versions);
        }
        result
    }

    /// Reads the runner's frames until `done`, serving its calls.
    fn read_run(&mut self, generation: u64) -> Ended {
        // The chunks of a call whose last frame has not come yet.
        let mut pending: Option<(u64, Vec<f64>)> = None;
        loop {
            let Some(child) = self.child.as_mut() else {
                return Ended::Lost("there is no process".to_owned());
            };
            let (message, block) = match read_message::<_, ChildMessage>(&mut child.stdout) {
                Ok(frame) => frame,
                Err(FrameError::Eof) => return Ended::Lost("it ended".to_owned()),
                Err(error) => return Ended::Lost(format!("its channel broke: {error}")),
            };
            match message {
                ChildMessage::Started {
                    generation: started,
                } => {
                    if started == generation {
                        self.shared.running.store(true, Ordering::Release);
                    }
                }
                ChildMessage::Call {
                    id, op, args, more, ..
                } => {
                    // A large block arrives in several frames of one call (see
                    // `wire`): keep them until the last one.
                    let mut block = block;
                    if let Some((pending_id, mut earlier)) = pending.take() {
                        if pending_id != id {
                            return Ended::Lost(format!(
                                "call {id} came in the middle of the chunks of call {pending_id}"
                            ));
                        }
                        earlier.append(&mut block);
                        block = earlier;
                    }
                    if more {
                        pending = Some((id, block));
                        continue;
                    }
                    let (message, values) = self.answer(id, &op, &args, block);
                    if !self.send_reply(&message, &values) {
                        return Ended::Lost("it closed its input".to_owned());
                    }
                }
                ChildMessage::Done {
                    generation: done,
                    stdout_len,
                    stderr_len,
                    has_error,
                    error_len,
                    interrupted,
                } if done == generation => {
                    let text = split_done(&block, stdout_len, stderr_len, has_error, error_len);
                    return Ended::Done {
                        stdout: text.stdout,
                        stderr: text.stderr,
                        error: text.error,
                        interrupted,
                    };
                }
                ChildMessage::Error { kind, message } => {
                    return Ended::Lost(format!("{kind}: {message}"));
                }
                other @ (ChildMessage::Hello { .. } | ChildMessage::Done { .. }) => {
                    return Ended::Lost(format!("unexpected message {other:?}"));
                }
            }
        }
    }

    /// Writes a reply, cut into frames when its block is larger than one chunk.
    /// Every frame is written on its own, so a Stop is never held back behind a
    /// large reply.
    fn send_reply(&self, message: &HostMessage, values: &[f64]) -> bool {
        let pieces: Vec<&[f64]> = chunks(values).collect();
        let last = pieces.len() - 1;
        for (index, piece) in pieces.into_iter().enumerate() {
            let sent = match message {
                HostMessage::Reply {
                    id,
                    ok,
                    result,
                    kind,
                    message,
                    warnings,
                    ..
                } => HostMessage::Reply {
                    id: *id,
                    ok: *ok,
                    result: result.clone(),
                    kind: kind.clone(),
                    message: message.clone(),
                    warnings: warnings.clone(),
                    len: piece.len(),
                    more: index != last,
                },
                other => other.clone(),
            };
            if !self.writer.send(&sent, piece) {
                return false;
            }
        }
        true
    }

    /// The reply to one call. Half one of Stop: with an interruption
    /// requested, the answer is `interrupted` and nothing is done.
    fn answer(
        &self,
        id: u64,
        op: &str,
        args: &serde_json::Value,
        block: Vec<f64>,
    ) -> (HostMessage, Arc<Vec<f64>>) {
        let served = if self.context.interrupt_requested() {
            Err(Refusal {
                kind: "interrupted",
                message: "script interrupted at the request of StokesForge".to_owned(),
            })
        } else {
            dispatch::serve(&self.context, op, args, block)
        };
        match served {
            Ok(Answer {
                result,
                block,
                warnings,
            }) => {
                // The column's own buffer goes to the pipe, not a copy of it.
                let values = block.unwrap_or_default();
                (
                    HostMessage::Reply {
                        id,
                        ok: true,
                        result,
                        kind: None,
                        message: None,
                        warnings,
                        len: values.len(),
                        more: false,
                    },
                    values,
                )
            }
            Err(refusal) => (
                HostMessage::Reply {
                    id,
                    ok: false,
                    result: None,
                    kind: Some(refusal.kind.to_owned()),
                    message: Some(refusal.message),
                    warnings: Vec::new(),
                    len: 0,
                    more: false,
                },
                Arc::default(),
            ),
        }
    }
}
