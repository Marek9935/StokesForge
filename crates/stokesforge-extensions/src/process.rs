//! The extension process behind a trait (#617).
//!
//! The application state talks to [`ExtensionProcess`], never to [`Host`]
//! itself, so that its tests need no child binary: the real implementation is
//! [`Host`], an in-memory one (`fake`, feature `test-support`) answers from a
//! closure. [`ProcessStarter`] is the one thing that creates a process; the
//! real ones, [`PythonStarter`] (a fixed interpreter) and [`UvStarter`] (the
//! uv-managed Python), go through [`launch::start`].
//!
//! The contract is the one of [`Host`]: `post` never blocks on a pipe, a
//! crash or a stop empties the mailbox, every change the UI may want to show
//! calls the `wake` given at start.

use std::path::{Path, PathBuf};

use crate::environment::{check_interpreter, find_python_dist, find_uv, Cancel, UvEnvironment};
use crate::host::{Event, Host, Job, PostError, SetupFailure, Status, Wake};
use crate::launch::{self, LaunchError, Launcher};
use crate::python::{self, PythonChild};
use crate::ui::{DescribeError, UiDescription};

/// A running (or ended) extension process, as the application state sees it.
pub trait ExtensionProcess: Send + Sync + std::fmt::Debug {
    /// Posts a job without blocking (see [`Host::post`]).
    fn post(&self, job: Job) -> Result<u64, PostError>;
    /// Current status.
    fn status(&self) -> Status;
    /// Takes the events reported since the last call.
    fn drain_events(&self) -> Vec<Event>;
    /// Tools announced by the child (empty before its hello).
    fn tools(&self) -> Vec<String>;
    /// The panel the child declared (see [`Host::ui`]).
    fn ui(&self) -> Option<Result<UiDescription, DescribeError>>;
    /// Number of jobs waiting in the mailbox.
    fn pending(&self) -> usize;
    /// Ends the process now; pending jobs are dropped. Idempotent.
    fn stop(&self);
}

impl ExtensionProcess for Host {
    fn post(&self, job: Job) -> Result<u64, PostError> {
        Host::post(self, job)
    }
    fn status(&self) -> Status {
        Host::status(self)
    }
    fn drain_events(&self) -> Vec<Event> {
        Host::drain_events(self)
    }
    fn tools(&self) -> Vec<String> {
        Host::tools(self)
    }
    fn ui(&self) -> Option<Result<UiDescription, DescribeError>> {
        Host::ui(self)
    }
    fn pending(&self) -> usize {
        Host::pending(self)
    }
    fn stop(&self) {
        Host::stop(self);
    }
}

/// Starts the process of an extension file.
pub trait ProcessStarter: Send + Sync {
    /// Starts the process of `file`; `wake` is called on every change the UI
    /// may want to show.
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError>;

    /// [`Self::start`] in the interpreter the user picked for `file` (#641),
    /// an absolute path, instead of the starter's own Python. A starter with
    /// no notion of interpreter ignores it.
    fn start_with_interpreter(
        &self,
        file: &Path,
        interpreter: &Path,
        wake: Wake,
    ) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let _ = interpreter;
        self.start(file, wake)
    }

    /// Where the process of `file` writes its log, if it has one.
    fn log_path(&self, file: &Path) -> Option<PathBuf>;
}

/// The pure-Python child (#638): `<python> -I -B <child script> <file>` with an
/// explicit absolute interpreter, never found through `PATH`. The child dies
/// with the host (see [`launch`]).
#[derive(Debug, Clone)]
pub struct PythonStarter {
    python: PathBuf,
    child: PythonChild,
    logs: PathBuf,
}

impl PythonStarter {
    /// A starter that runs `python` (an absolute path) on the embedded child,
    /// written under `runtime` (see [`python::install`]), and writes the logs
    /// under `logs`.
    pub fn new(
        python: impl Into<PathBuf>,
        runtime: &Path,
        logs: impl Into<PathBuf>,
    ) -> std::io::Result<Self> {
        Ok(PythonStarter {
            python: python.into(),
            child: python::install(runtime)?,
            logs: logs.into(),
        })
    }
}

impl ProcessStarter for PythonStarter {
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let launcher = Launcher::python_child(&self.python, &self.child, file);
        let host = Host::start(&launcher, &launch::log_path(&self.logs, file), wake)?;
        Ok(Box::new(host))
    }

    fn log_path(&self, file: &Path) -> Option<PathBuf> {
        Some(launch::log_path(&self.logs, file))
    }
}

/// The starter of the application (#638, a trial): the extension runs in a
/// Python that StokesForge's own uv installed, with the packages its
/// `# /// script` block asks for (see [`crate::environment`]).
///
/// `start` returns at once with a host in the status `Starting`: preparing the
/// environment may take minutes on first use (downloads), so it runs on a
/// thread of its own ([`Host::start_deferred`]). Any failure there (no uv, no
/// network, an unknown package, a broken block) ends the host as crashed, with
/// the reason and uv's own output in the log of the extension.
#[derive(Debug, Clone)]
pub struct UvStarter {
    uv: Option<PathBuf>,
    python_dist: Option<PathBuf>,
    root: PathBuf,
    logs: PathBuf,
}

impl UvStarter {
    /// A starter that runs uv at `uv` (absolute; `None` when none was found:
    /// every start then fails with that reason in the log), with everything
    /// uv writes under `root` and the logs under `logs`.
    pub fn new(uv: Option<PathBuf>, root: impl Into<PathBuf>, logs: impl Into<PathBuf>) -> Self {
        UvStarter {
            uv,
            python_dist: None,
            root: root.into(),
            logs: logs.into(),
        }
    }

    /// The same, with the python-dist folder tried before the network (#641).
    #[must_use]
    pub fn with_python_dist(mut self, python_dist: Option<PathBuf>) -> Self {
        self.python_dist = python_dist;
        self
    }

    /// The starter of this process: uv found by [`find_uv`], the shipped
    /// Python and packages by [`find_python_dist`].
    pub fn discover(root: impl Into<PathBuf>, logs: impl Into<PathBuf>) -> Self {
        UvStarter::new(find_uv(), root, logs).with_python_dist(find_python_dist())
    }

    fn prepare(
        &self,
        file: &Path,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<(Launcher, PathBuf), String> {
        let uv = self.uv.clone().ok_or_else(|| {
            format!(
                "uv was not found: set {} to its absolute path, or put it next to the executable",
                crate::environment::UV_VARIABLE
            )
        })?;
        let environment =
            UvEnvironment::new(uv, &self.root).with_python_dist(self.python_dist.clone());
        std::fs::create_dir_all(environment.runtime_dir())
            .map_err(|err| format!("cannot create the runtime folder: {err}"))?;
        let child = python::install(&environment.runtime_dir())
            .map_err(|err| format!("cannot write the Python child: {err}"))?;
        crate::inventory::note_start(&environment, file, crate::inventory::now_secs());
        let interpreter = environment.prepare_cancellable(file, log, cancel)?;
        let launcher = Launcher::python_child(interpreter, &child, file).append_log();
        Ok((launcher, log.to_path_buf()))
    }
}

impl ProcessStarter for UvStarter {
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let log = launch::log_path(&self.logs, file);
        // The log is emptied here, before the thread: what follows only appends.
        launch::reset_log(&log)?;
        let starter = self.clone();
        let file = file.to_path_buf();
        let host = Host::start_deferred(wake, move |cancel| {
            starter
                .prepare(&file, &log, cancel)
                .inspect_err(|reason| {
                    launch::note_in_log(&log, &format!("[stokesforge] {reason}"));
                })
                .map_err(SetupFailure::Packages)
        });
        Ok(Box::new(host))
    }

    /// The interpreter the user picked (#641): no uv and no PEP 723 block (the
    /// user manages the packages), only the check of
    /// [`crate::environment::check_interpreter`] before the hello. Uses only
    /// the folders of this starter, never `PATH`.
    fn start_with_interpreter(
        &self,
        file: &Path,
        interpreter: &Path,
        wake: Wake,
    ) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let log = launch::log_path(&self.logs, file);
        launch::reset_log(&log)?;
        let runtime = UvEnvironment::new(PathBuf::new(), &self.root).runtime_dir();
        let file = file.to_path_buf();
        let interpreter = interpreter.to_path_buf();
        let host = Host::start_deferred(wake, move |cancel| {
            let fail = |reason: String| {
                launch::note_in_log(&log, &format!("[stokesforge] {reason}"));
                SetupFailure::Interpreter(reason)
            };
            check_interpreter(&interpreter, &log, cancel).map_err(fail)?;
            std::fs::create_dir_all(&runtime).map_err(|err| {
                SetupFailure::Packages(format!("cannot create the runtime folder: {err}"))
            })?;
            let child = python::install(&runtime).map_err(|err| {
                SetupFailure::Packages(format!("cannot write the Python child: {err}"))
            })?;
            let launcher = Launcher::python_child(&interpreter, &child, &file).append_log();
            Ok((launcher, log.clone()))
        });
        Ok(Box::new(host))
    }

    fn log_path(&self, file: &Path) -> Option<PathBuf> {
        Some(launch::log_path(&self.logs, file))
    }
}
