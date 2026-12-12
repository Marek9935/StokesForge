//! The only place that starts an extension process.
//!
//! Everything else (host, tests, the future application code) goes through
//! [`start`]. One function means one place where the pipes are wired, where the
//! standard error goes to the log file, and where Windows must not open a
//! console window.
//!
//! - The child's **stdin and stdout** are the protocol channel.
//! - Its **stderr** is the log file (emptied at each start): tracebacks,
//!   `print` and `os.write(1, ...)` of the extension end up there too, because
//!   the child moves the channel away from fd 1 and points fd 1 at fd 2 (see
//!   [`crate::child`]).
//! - Starts are serialized by a mutex: on Windows, a handle that is inheritable
//!   while another thread spawns leaks into the other child, which then keeps a
//!   pipe open and defeats the end-of-file detection.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

/// Command-line flag that puts `stokesforge-app` in extension-host mode; the
/// path of the extension file follows. Shared with the child side.
pub const EXTENSION_HOST_FLAG: &str = "--extension-host";

/// The log file of an extension: `<logs>/extensions/<file stem>.log`. The caller
/// gets `<logs>` from `stokesforge_import::config_dir::log_dir`; [`start`]
/// empties the file at each start and nothing caps its size (documented).
pub fn log_path(logs: &Path, extension_file: &Path) -> PathBuf {
    let stem = extension_file
        .file_stem()
        .map_or_else(|| OsString::from("extension"), OsString::from);
    let mut name = stem;
    name.push(".log");
    logs.join("extensions").join(name)
}

static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// What to run.
#[derive(Debug, Clone)]
pub struct Launcher {
    program: PathBuf,
    args: Vec<OsString>,
}

impl Launcher {
    /// A program with no argument.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Launcher {
            program: program.into(),
            args: Vec::new(),
        }
    }

    /// Adds an argument.
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// The application in extension-host mode on `file`.
    pub fn extension_host(exe: impl Into<PathBuf>, file: &Path) -> Self {
        Launcher::new(exe)
            .arg(EXTENSION_HOST_FLAG)
            .arg(file.as_os_str())
    }

    /// The program path.
    pub fn program(&self) -> &Path {
        &self.program
    }
}

/// The started process and its two protocol pipes.
#[derive(Debug)]
pub struct Channel {
    /// The process.
    pub child: Child,
    /// Host to child.
    pub stdin: ChildStdin,
    /// Child to host.
    pub stdout: ChildStdout,
}

/// Why a process could not be started. Raw English.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    /// The log file could not be created.
    #[error("cannot create the log file {path}: {source}")]
    Log {
        /// The log path.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The program could not be started.
    #[error("cannot start {program}: {source}")]
    Spawn {
        /// The program path.
        program: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
}

/// Starts the process with piped stdin/stdout and stderr in `log` (created,
/// with its folder, and emptied).
pub fn start(launcher: &Launcher, log: &Path) -> Result<Channel, LaunchError> {
    let log_error = |source| LaunchError::Log {
        path: log.to_path_buf(),
        source,
    };
    if let Some(folder) = log.parent() {
        std::fs::create_dir_all(folder).map_err(log_error)?;
    }
    let log_file = File::create(log).map_err(log_error)?;
    let mut command = Command::new(&launcher.program);
    command
        .args(&launcher.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log_file));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _guard = SPAWN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut child = command.spawn().map_err(|source| LaunchError::Spawn {
        program: launcher.program.clone(),
        source,
    })?;
    // Both are `Some`: they were requested piped just above.
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(LaunchError::Spawn {
            program: launcher.program.clone(),
            source: std::io::Error::other("the pipes of the process are missing"),
        });
    };
    Ok(Channel {
        child,
        stdin,
        stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_of_an_extension_is_named_after_its_file() {
        assert_eq!(
            log_path(Path::new("/l"), Path::new("/home/me/smooth.py")),
            Path::new("/l/extensions/smooth.log")
        );
    }
}
