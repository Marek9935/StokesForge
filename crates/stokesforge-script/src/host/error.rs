//! Error type of the out-of-process script engine.
//!
//! These errors belong to the **host**: starting the runner process, losing it,
//! reading a script file, engine availability. An error *of the script itself*
//! is not one of them: it lands in [`crate::ScriptOutcome::error`] with its
//! Python traceback, because a script that raises an exception is a result,
//! not an engine failure.
//!
//! The `Display` is raw English; the application phrases every variant itself
//! (`stokesforge-app-state`, `errors::script`).

use stokesforge_extensions::launch::LaunchError;

/// Host error around the execution of a script.
#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    /// The operating system refused to create a thread of the engine.
    #[error("could not create the script thread: {0}")]
    Thread(#[from] std::io::Error),
    /// The files of the runner could not be written under the runtime folder.
    #[error("could not write the files of the script runner: {0}")]
    Install(std::io::Error),
    /// The Python process could not be started (no such interpreter, no log
    /// file). Raw English from the launcher.
    #[error("could not start the Python process: {0}")]
    Launch(#[from] LaunchError),
    /// The Python process started but never reached the runner's greeting: it
    /// ended, spoke another protocol, or reported a failure of its own.
    #[error("the Python process did not start properly: {0}")]
    Startup(String),
    /// The Python process ended while a script was running (it crashed, was
    /// killed, or the script called `os._exit`). The script's changes were
    /// undone; the next run starts a new process with a fresh namespace.
    #[error("the Python process ended during the script: {0}")]
    ProcessEnded(String),
    /// The script file could not be read (#552). Raw English; the application
    /// puts it into a sentence.
    #[error("could not read the script file {}: {source}", .path.display())]
    ReadFile {
        /// The file that was asked for.
        path: std::path::PathBuf,
        /// Why it could not be read.
        source: std::io::Error,
    },
    /// A script is already running: the foundation allows **one at a time**.
    #[error("a script is already running")]
    Busy,
    /// The script engine is stopped (after [`crate::host::ScriptEngine::shutdown`],
    /// or because its thread panicked): no script can run anymore.
    #[error("the script engine is stopped")]
    Stopped,
}
