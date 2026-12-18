//! Shared by the tests of the out-of-process runner (#639).
//!
//! The interpreter comes from `STOKESFORGE_SCRIPT_PYTHON`, else
//! `STOKESFORGE_EXTENSION_PYTHON`, else `STOKESFORGE_PYTHON_HOME` (a prefix with
//! numpy and scipy). Without one the tests print `SKIPPED` and pass, so a plain
//! `cargo test --workspace` stays green on a machine with no interpreter, unless
//! `STOKESFORGE_REQUIRE_PYTHON=1` (CI, `scripts/test-all.sh`): then a missing
//! interpreter is a failure.
//!
//! Nothing waits without a bound: a watchdog kills a process that is still
//! there after a number of seconds, and [`bounded`] fails a test that does not
//! return.
#![allow(dead_code)]

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// The interpreter of the tests, or `None` (the test is then skipped).
pub fn python() -> Option<PathBuf> {
    let from_variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let found = from_variable("STOKESFORGE_SCRIPT_PYTHON")
        .or_else(|| from_variable("STOKESFORGE_EXTENSION_PYTHON"))
        .or_else(|| {
            let home = from_variable("STOKESFORGE_PYTHON_HOME")?;
            Some(if cfg!(windows) {
                home.join("python.exe")
            } else {
                home.join("bin").join("python3")
            })
        })
        .filter(|path| path.is_file());
    if found.is_none() {
        assert!(
            std::env::var_os("STOKESFORGE_REQUIRE_PYTHON").is_none_or(|value| value != "1"),
            "no interpreter, and STOKESFORGE_REQUIRE_PYTHON=1 forbids skipping \
             (set STOKESFORGE_SCRIPT_PYTHON or STOKESFORGE_PYTHON_HOME)"
        );
        eprintln!(
            "SKIPPED: no interpreter (set STOKESFORGE_SCRIPT_PYTHON, STOKESFORGE_EXTENSION_PYTHON \
             or STOKESFORGE_PYTHON_HOME)"
        );
    }
    found
}

/// Skips the test when there is no interpreter.
#[macro_export]
macro_rules! python_or_skip {
    () => {
        match $crate::common::python() {
            Some(python) => python,
            None => return,
        }
    };
}

/// Kills a process that is still running after `seconds`, unless dropped
/// first: a test blocked on a pipe read fails instead of hanging.
pub struct Watchdog {
    cancel: Option<mpsc::Sender<()>>,
    fired: Arc<AtomicBool>,
}

impl Watchdog {
    pub fn new(pid: u32, seconds: u64) -> Watchdog {
        let (cancel, cancelled) = mpsc::channel::<()>();
        let fired = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&fired);
        std::thread::spawn(move || {
            if cancelled
                .recv_timeout(Duration::from_secs(seconds))
                .is_err_and(|e| e == mpsc::RecvTimeoutError::Timeout)
            {
                flag.store(true, Ordering::SeqCst);
                let pid = pid.to_string();
                let _ = if cfg!(windows) {
                    std::process::Command::new("taskkill")
                        .args(["/F", "/PID", &pid])
                        .output()
                } else {
                    std::process::Command::new("kill")
                        .args(["-9", &pid])
                        .output()
                };
            }
        });
        Watchdog {
            cancel: Some(cancel),
            fired,
        }
    }

    /// Panics if the watchdog had to kill the process.
    pub fn assert_quiet(&self, what: &str) {
        assert!(
            !self.fired.load(Ordering::SeqCst),
            "timed out: {what} (the process was killed by the watchdog)"
        );
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.cancel.take();
    }
}

/// Runs `body` on a thread and fails the test if it has not returned after
/// `seconds` (the thread is left behind; the process ends with the test binary
/// and the Python children die with it).
pub fn bounded<T: Send + 'static>(
    what: &str,
    seconds: u64,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(body());
    });
    match rx.recv_timeout(Duration::from_secs(seconds)) {
        Ok(value) => value,
        Err(error) => panic!("{what}: no answer after {seconds} s ({error})"),
    }
}

/// An out-of-process script engine on its own runtime folder: derefs to
/// [`stokesforge_script::host::ScriptEngine`] and keeps the folder alive.
pub struct HostEngine {
    engine: stokesforge_script::host::ScriptEngine,
    _dir: tempfile::TempDir,
}

impl std::ops::Deref for HostEngine {
    type Target = stokesforge_script::host::ScriptEngine;

    fn deref(&self) -> &Self::Target {
        &self.engine
    }
}

impl HostEngine {
    /// Stops the engine and waits for its thread.
    pub fn shutdown(self) -> Result<(), stokesforge_script::host::ScriptError> {
        self.engine.shutdown()
    }
}

/// Starts the out-of-process engine over `session` with the tests' interpreter.
///
/// Panics without an interpreter (these tests exercise the whole surface; the
/// message says how to give one).
pub fn host_engine(session: stokesforge_session::SessionHandle) -> HostEngine {
    let python = python().expect(
        "the pyst tests need an interpreter with numpy: set STOKESFORGE_SCRIPT_PYTHON \
         or STOKESFORGE_PYTHON_HOME",
    );
    let dir = tempfile::tempdir().unwrap();
    let launch = stokesforge_script::host::ScriptPython::new(
        python,
        dir.path().join("runtime"),
        dir.path().join("log.txt"),
    );
    let engine = stokesforge_script::host::ScriptEngine::spawn(session, launch).unwrap();
    HostEngine { engine, _dir: dir }
}
