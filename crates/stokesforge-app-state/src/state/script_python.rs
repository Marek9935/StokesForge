//! The Python the console and the script files run in (#639).
//!
//! One Python for everything: the one StokesForge's own uv installs and manages
//! (the **default environment**, numpy and scipy), the same the extensions
//! without a PEP 723 block get. Nothing here runs at start-up: the preparation
//! happens in the detached thread of the **first** run
//! (`AppState::start_script`), and takes a few seconds, or minutes the very
//! first time (uv downloads Python and the packages), then no time at all.
//!
//! # Where
//!
//! * the interpreter, uv's cache and the runner files: under
//!   [`stokesforge_import::config_dir::python_dir`], the folder of the
//!   extensions;
//! * the log of the preparation (`script-environment.log`) and the one of the
//!   Python process (`script.log`): in [`stokesforge_import::config_dir::log_dir`].
//!
//! # The override
//!
//! [`SCRIPT_PYTHON_VARIABLE`] (`STOKESFORGE_SCRIPT_PYTHON`), an absolute path to
//! an interpreter, replaces uv. It is for tests and development (a fixed,
//! already prepared Python, no network); the default path never reads `PATH`.

use std::ffi::OsString;
use std::path::PathBuf;

use stokesforge_extensions::environment::{find_uv, UvEnvironment};
use stokesforge_extensions::launch::note_in_log;
use stokesforge_script::host::ScriptPython;

/// The variable that picks a fixed interpreter instead of uv's environment.
pub const SCRIPT_PYTHON_VARIABLE: &str = "STOKESFORGE_SCRIPT_PYTHON";

/// Why the interpreter could not be prepared, and where the log says more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PrepareFailure {
    /// The log of the preparation.
    pub log: PathBuf,
}

/// The folders the preparation works in.
struct Folders {
    python_root: PathBuf,
    logs: PathBuf,
}

fn folders() -> Option<Folders> {
    Some(Folders {
        python_root: stokesforge_import::config_dir::python_dir()?,
        logs: stokesforge_import::config_dir::log_dir()?,
    })
}

/// Prepares the interpreter of the scripts: `fixed` (the value of
/// [`SCRIPT_PYTHON_VARIABLE`]) if it names an existing absolute file, else the
/// default uv environment. Blocking: called from the detached run thread.
pub(super) fn prepare(fixed: Option<OsString>) -> Result<ScriptPython, PrepareFailure> {
    let Some(Folders { python_root, logs }) = folders() else {
        // No configuration folder at all: nowhere to write a log either.
        return Err(PrepareFailure {
            log: PathBuf::from("script-environment.log"),
        });
    };
    let log = logs.join("script-environment.log");
    let failed = |reason: String| {
        note_in_log(&log, &format!("[stokesforge] {reason}"));
        PrepareFailure { log: log.clone() }
    };
    std::fs::create_dir_all(&logs)
        .map_err(|err| failed(format!("cannot create {}: {err}", logs.display())))?;
    let uv = UvEnvironment::new(find_uv().unwrap_or_default(), &python_root)
        .with_python_dist(stokesforge_extensions::environment::find_python_dist());
    let runtime = uv.runtime_dir();
    std::fs::create_dir_all(&runtime)
        .map_err(|err| failed(format!("cannot create {}: {err}", runtime.display())))?;
    let interpreter = match fixed.filter(|value| !value.is_empty()).map(PathBuf::from) {
        Some(path) if path.is_absolute() && path.is_file() => path,
        Some(path) => {
            return Err(failed(format!(
                "{SCRIPT_PYTHON_VARIABLE} is not an absolute path to a file: {}",
                path.display()
            )))
        }
        None => {
            if find_uv().is_none() {
                return Err(failed(format!(
                    "uv was not found: set {} to its absolute path, or put it next to the executable",
                    stokesforge_extensions::environment::UV_VARIABLE
                )));
            }
            uv.prepare_default(&log).map_err(&failed)?
        }
    };
    Ok(ScriptPython::new(
        interpreter,
        runtime,
        logs.join("script.log"),
    ))
}
