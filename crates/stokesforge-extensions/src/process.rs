//! The extension process behind a trait (#617).
//!
//! The application state talks to [`ExtensionProcess`], never to [`Host`]
//! itself, so that its tests need no child binary: the real implementation is
//! [`Host`], an in-memory one (`fake`, feature `test-support`) answers from a
//! closure. [`ProcessStarter`] is the one thing that creates a process; the
//! real ones, [`HostStarter`] and [`PythonStarter`], go through [`launch::start`].
//!
//! The contract is the one of [`Host`]: `post` never blocks on a pipe, a
//! crash or a stop empties the mailbox, every change the UI may want to show
//! calls the `wake` given at start.

use std::path::{Path, PathBuf};

use crate::host::{Event, Host, Job, PostError, Status, Wake};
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

    /// Where the process of `file` writes its log, if it has one.
    fn log_path(&self, file: &Path) -> Option<PathBuf>;
}

/// The real starter: the application's own binary in `--extension-host` mode.
#[derive(Debug, Clone)]
pub struct HostStarter {
    exe: PathBuf,
    logs: PathBuf,
}

impl HostStarter {
    /// A starter that runs `exe` and writes the logs under `logs`
    /// (`<logs>/extensions/<stem>.log`).
    pub fn new(exe: impl Into<PathBuf>, logs: impl Into<PathBuf>) -> Self {
        HostStarter {
            exe: exe.into(),
            logs: logs.into(),
        }
    }
}

impl ProcessStarter for HostStarter {
    fn start(&self, file: &Path, wake: Wake) -> Result<Box<dyn ExtensionProcess>, LaunchError> {
        let launcher = Launcher::extension_host(&self.exe, file);
        let host = Host::start(&launcher, &launch::log_path(&self.logs, file), wake)?;
        Ok(Box::new(host))
    }

    fn log_path(&self, file: &Path) -> Option<PathBuf> {
        Some(launch::log_path(&self.logs, file))
    }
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
