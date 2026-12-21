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
//!
//! # The Python child (#638)
//!
//! [`Launcher::python_child`] runs `<python> -I -B <child script> <extension
//! file>` (see [`crate::python`]). `<python>` must be an **absolute** path
//! ([`LaunchError::Spawn`] otherwise): no program is ever found through `PATH`
//! (a source guard test forbids a literal `python`, `py` or `uv` command). The
//! environment is controlled: every `PYTHON*` and `UV_*` variable is removed.
//!
//! The host guarantees that this child dies with it, since the child cannot
//! always do it itself (a tool stuck in C code holds the interpreter lock, so
//! its watcher thread never runs):
//!
//! - **Linux**: `prctl(PR_SET_PDEATHSIG, SIGKILL)` in the child before `exec`,
//!   then a check of `getppid` (a host that died in between is noticed). The
//!   signal fires when the **thread** that spawned dies, not the process, so a
//!   Python child is always spawned by one thread that lives as long as the
//!   process (`spawner`), never by the caller's thread.
//! - **Windows**: the child is assigned to a job object with
//!   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` that the process holds for ever, so
//!   the system kills the children when the host process ends. Written from the
//!   documentation, **to prove on a real Windows**.
//! - Other systems: the watcher thread of the child only.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use crate::python::PythonChild;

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

/// Creates the log of an extension (and its folder) empty.
pub fn reset_log(log: &Path) -> Result<(), LaunchError> {
    let error = |source| LaunchError::Log {
        path: log.to_path_buf(),
        source,
    };
    if let Some(folder) = log.parent() {
        std::fs::create_dir_all(folder).map_err(error)?;
    }
    File::create(log).map(drop).map_err(error)
}

/// Appends a line to the log, best effort (the log is where a failure is told).
pub fn note_in_log(log: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        let _ = writeln!(file, "{line}");
    }
}

static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// What to run.
#[derive(Debug, Clone)]
pub struct Launcher {
    program: PathBuf,
    args: Vec<OsString>,
    /// A Python child: controlled environment, dies with the host.
    python: bool,
    /// Keep what the log already holds (what uv wrote while preparing the
    /// environment) instead of emptying it.
    append_log: bool,
    /// The child's stderr is the host's own (the CLI, where the user reads it in
    /// the terminal) instead of the log file; no log is created then.
    inherit_stderr: bool,
}

impl Launcher {
    /// A program with no argument.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Launcher {
            program: program.into(),
            args: Vec::new(),
            python: false,
            append_log: false,
            inherit_stderr: false,
        }
    }

    /// The Python child of `file`: `<python> -I -B <script> <file>`. `python`
    /// must be an absolute path; the child dies with the host and runs with a
    /// controlled environment (see the module documentation).
    pub fn python_child(python: impl Into<PathBuf>, child: &PythonChild, file: &Path) -> Self {
        let mut launcher = Launcher::new(python)
            .arg("-I")
            .arg("-B")
            .arg(child.script().as_os_str())
            .arg(file.as_os_str());
        launcher.python = true;
        launcher
    }

    /// The Python **script runner** of #639: `<python> -I -B -X utf8 <script>`,
    /// no further argument. Same absolute-path rule, controlled environment and
    /// death with the host as [`Launcher::python_child`]. `-X utf8` makes the
    /// text the script reads and writes UTF-8 on every platform.
    pub fn python_runner(python: impl Into<PathBuf>, script: &Path) -> Self {
        let mut launcher = Launcher::new(python)
            .arg("-I")
            .arg("-B")
            .arg("-X")
            .arg("utf8")
            .arg(script.as_os_str());
        launcher.python = true;
        launcher
    }

    /// The child's standard error is the host's own, not the log file.
    pub fn inherit_stderr(mut self) -> Self {
        self.inherit_stderr = true;
        self
    }

    /// The log is appended to, not emptied: it already holds the output of uv.
    pub fn append_log(mut self) -> Self {
        self.append_log = true;
        self
    }

    /// Adds an argument.
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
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
/// with its folder, and emptied), or inherited ([`Launcher::inherit_stderr`]:
/// `log` is then not touched).
pub fn start(launcher: &Launcher, log: &Path) -> Result<Channel, LaunchError> {
    let log_error = |source| LaunchError::Log {
        path: log.to_path_buf(),
        source,
    };
    if let Some(folder) = log.parent().filter(|_| !launcher.inherit_stderr) {
        std::fs::create_dir_all(folder).map_err(log_error)?;
    }
    let log_file = if launcher.inherit_stderr {
        None
    } else {
        let opened = if launcher.append_log {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log)
        } else {
            File::create(log)
        };
        Some(opened.map_err(log_error)?)
    };
    if launcher.python && !launcher.program.is_absolute() {
        return Err(LaunchError::Spawn {
            program: launcher.program.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the interpreter must be an absolute path, never found through PATH",
            ),
        });
    }
    let mut command = Command::new(&launcher.program);
    command
        .args(&launcher.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log_file.map_or_else(Stdio::inherit, Stdio::from));
    if launcher.python {
        clean_environment(&mut command);
        #[cfg(target_os = "linux")]
        die_with_parent(&mut command);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _guard = SPAWN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let spawned = if launcher.python {
        spawn_python(command)
    } else {
        command.spawn()
    };
    let mut child = spawned.map_err(|source| LaunchError::Spawn {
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

/// Removes every `PYTHON*` and `UV_*` variable of the inherited environment
/// (names compared in upper case: Windows names are case-insensitive).
fn clean_environment(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("PYTHON") || upper.starts_with("UV_") {
            command.env_remove(&name);
        }
    }
}

/// Linux: the child gets `SIGKILL` when its parent thread dies. Checked right
/// away against the parent captured now: a parent that died before the call
/// would never send the signal.
#[cfg(target_os = "linux")]
fn die_with_parent(command: &mut Command) {
    use std::ffi::c_ulong;
    use std::os::unix::process::CommandExt;

    extern "C" {
        fn prctl(option: i32, ...) -> i32;
        fn getppid() -> i32;
        fn getpid() -> i32;
    }
    const PR_SET_PDEATHSIG: i32 = 1;
    const SIGKILL: c_ulong = 9;
    const ESRCH: i32 = 3;
    // SAFETY: `getpid` has no precondition.
    let parent = unsafe { getpid() };
    // SAFETY: the closure runs between `fork` and `exec` and calls only
    // `prctl` and `getppid`, which are async-signal-safe, and allocates nothing.
    unsafe {
        command.pre_exec(move || {
            if prctl(PR_SET_PDEATHSIG, SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if getppid() != parent {
                return Err(std::io::Error::from_raw_os_error(ESRCH));
            }
            Ok(())
        });
    }
}

/// Spawns a helper process (uv) so that it dies with the host, like a Python
/// child: PDEATHSIG through the spawner thread on Linux, the job object on
/// Windows (#641). The environment is the caller's.
pub(crate) fn spawn_tied(command: Command) -> std::io::Result<Child> {
    #[cfg(target_os = "linux")]
    let command = {
        let mut command = command;
        die_with_parent(&mut command);
        command
    };
    spawn_python(command)
}

/// Spawns a Python child so that it dies with the host (see the module
/// documentation).
#[cfg(target_os = "linux")]
fn spawn_python(command: Command) -> std::io::Result<Child> {
    spawner::spawn(command)
}

#[cfg(target_os = "windows")]
fn spawn_python(mut command: Command) -> std::io::Result<Child> {
    let child = command.spawn()?;
    job::assign(&child);
    Ok(child)
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn spawn_python(mut command: Command) -> std::io::Result<Child> {
    command.spawn()
}

/// The thread that spawns every Python child on Linux. `PR_SET_PDEATHSIG`
/// ties a child to the **thread** that created it: a caller on a short-lived
/// thread (a worker, a test) would kill its child with it. This thread starts
/// on the first spawn and lives as long as the process.
#[cfg(target_os = "linux")]
mod spawner {
    use std::process::{Child, Command};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock, PoisonError};

    type Job = (Command, Sender<std::io::Result<Child>>);

    static SPAWNER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

    pub fn spawn(command: Command) -> std::io::Result<Child> {
        let sender = SPAWNER.get_or_init(|| {
            let (tx, rx) = channel::<Job>();
            std::thread::Builder::new()
                .name("stokesforge-spawner".into())
                .spawn(move || {
                    for (mut command, reply) in rx {
                        let _ = reply.send(command.spawn());
                    }
                })
                .ok();
            Mutex::new(tx)
        });
        let (reply, answer) = channel();
        sender
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send((command, reply))
            .map_err(|_| std::io::Error::other("the spawner thread is gone"))?;
        answer
            .recv()
            .map_err(|_| std::io::Error::other("the spawner thread is gone"))?
    }
}

/// Windows: one job object for the process, with kill-on-close. Its handle is
/// never closed: when the host process ends, the system closes it and kills
/// every child assigned to it. Written from the documentation, to prove on a
/// real Windows.
#[cfg(target_os = "windows")]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;

    type Handle = *mut c_void;

    #[repr(C)]
    struct BasicLimits {
        per_process_user_time: i64,
        per_job_user_time: i64,
        limit_flags: u32,
        minimum_working_set: usize,
        maximum_working_set: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_counters: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            class: i32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    }

    struct JobHandle(usize);

    static JOB: OnceLock<Option<JobHandle>> = OnceLock::new();

    fn create() -> Option<JobHandle> {
        // SAFETY: plain Win32 calls; the structure is `repr(C)` and zeroed but
        // for the flag, and the handle is kept for the life of the process.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: ExtendedLimits = std::mem::zeroed();
            info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                (&raw const info).cast(),
                std::mem::size_of::<ExtendedLimits>() as u32,
            );
            (set != 0).then_some(JobHandle(job as usize))
        }
    }

    /// Puts the child in the job. A failure is not fatal: the watcher thread
    /// of the child remains.
    pub fn assign(child: &Child) {
        if let Some(JobHandle(job)) = JOB.get_or_init(create) {
            // SAFETY: both handles are valid; the child handle is owned by `child`.
            unsafe {
                AssignProcessToJobObject(*job as Handle, child.as_raw_handle());
            }
        }
    }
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
