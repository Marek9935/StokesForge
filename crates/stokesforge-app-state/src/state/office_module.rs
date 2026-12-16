//! The LibreOffice module, installed and removed from Preferences (#577).
//!
//! StokesForge's module for LibreOffice is an `.oxt` extension (`office_package`);
//! this file runs `unopkg`, LibreOffice's package manager, to install, update and
//! remove it, and to look at what is installed. No egui: the page only draws
//! [`OfficeModule`] and pushes `Action::OfficeModule`.
//!
//! What was measured (Linux, LibreOffice 26.8):
//! - `unopkg` takes a second with LibreOffice closed and **hangs** while it runs,
//!   so a job first looks for a process `soffice.bin` of the user and, if there is
//!   one, runs nothing; every run also has a timeout after which its whole process
//!   group is killed;
//! - `unopkg list <id>` exits 0 and prints `Identifier:` and `Version:` lines when
//!   the extension is deployed, exits 1 with `There is no such extension deployed`
//!   when it is not.
//!
//! What was measured (Windows, LibreOffice 26.8):
//! - `unopkg.com` (the console one) answers in about a second, with piped output
//!   in CRLF lines, the same texts and the same exit codes as on Linux;
//! - while LibreOffice is open it does **not** hang: it starts a hidden
//!   `soffice --nologo --nodefault --accept=pipe` on the DEFAULT profile, answers,
//!   and leaves that process running. So the same guard applies: no run while a
//!   `soffice.bin` runs in this session;
//! - the program is found in the registry (`HKCU` then `HKLM`,
//!   `SOFTWARE\LibreOffice\UNO\InstallPath`), then in `Program Files`, then on
//!   `PATH`; a run has no console window, and a timeout kills the process tree
//!   (`taskkill /T`).
//!
//! Nothing here runs on the interface thread nor under the state lock (#475): a
//! job is a thread whose single reply is collected by [`AppState::poll_office_module`]
//! in the server tick. The system (finding `unopkg`, the process list, running a
//! program, writing the package) sits behind [`OfficeSystem`], so that the tests
//! never run a real `unopkg`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use super::AppState;
use crate::office_package::{self, EXTENSION_ID};

/// How long one `unopkg` run may take (it takes about a second when it works).
pub const UNOPKG_TIMEOUT: Duration = Duration::from_secs(30);

/// Is the section shown on this system? Linux and Windows (macOS is not measured).
pub fn shown_on(os: &str) -> bool {
    os == "linux" || os == "windows"
}

/// What is known of the module on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum OfficeStatus {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// No `unopkg` found: LibreOffice is not installed (or sandboxed).
    NoOffice,
    NotInstalled,
    /// Installed, in the version of this StokesForge.
    Installed,
    /// Installed, in another version.
    OtherVersion(String),
    /// LibreOffice is open: `unopkg` would hang, so nothing is known.
    OfficeOpen,
}

/// What a job does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfficeJob {
    Look,
    Install,
    Remove,
}

/// Why a run of `unopkg` failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfficeCause {
    /// No answer within [`UNOPKG_TIMEOUT`]; the run was killed.
    TimedOut,
    /// `unopkg` refused: its own words, in English.
    Output(String),
    /// A file or a process could not be made.
    Io {
        kind: std::io::ErrorKind,
        detail: String,
    },
}

/// A job that failed, with the job (the sentence says what was being done).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficeFailure {
    pub job: OfficeJob,
    pub cause: OfficeCause,
}

impl std::fmt::Display for OfficeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.cause {
            OfficeCause::TimedOut => write!(f, "unopkg did not answer"),
            OfficeCause::Output(text) => write!(f, "unopkg failed: {text}"),
            OfficeCause::Io { detail, .. } => write!(f, "{detail}"),
        }
    }
}

/// What the page says besides the status, after the last job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfficeNotice {
    /// The job did not run because LibreOffice is open.
    Open,
    Failed(OfficeFailure),
}

/// The result of one run of `unopkg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnopkgOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Everything a job asks of the computer.
pub trait OfficeSystem: Send + Sync {
    /// `unopkg` (`unopkg.com` on Windows) of the installed LibreOffice, if any.
    fn find_unopkg(&self) -> Option<PathBuf>;
    /// Is a LibreOffice of this user running (`soffice.bin`; on Windows, in this
    /// session)?
    fn office_running(&self) -> bool;
    /// Runs `unopkg` with `args` (locale C, no stdin, at most [`UNOPKG_TIMEOUT`]).
    fn run_unopkg(&self, unopkg: &Path, args: &[String]) -> Result<UnopkgOutput, OfficeCause>;
    /// Writes the package where `unopkg` can read it.
    fn stage_package(&self, bytes: &[u8]) -> std::io::Result<PathBuf>;
    /// Deletes what [`OfficeSystem::stage_package`] wrote.
    fn unstage_package(&self, file: &Path);
    /// The program the module will start (`program.txt`).
    fn program(&self) -> PathBuf;
}

/// The reply of a job thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficeReply {
    /// What is now known, `None` when the job learnt nothing.
    pub status: Option<OfficeStatus>,
    pub notice: Option<OfficeNotice>,
}

/// What the Export page shows about the module (`AppState::office_module`).
pub struct OfficeModule {
    shown: bool,
    status: OfficeStatus,
    notice: Option<OfficeNotice>,
    running: Option<Running>,
    /// Revision of what the page shows, for the server stamp.
    revision: u64,
}

struct Running {
    job: OfficeJob,
    reply: Receiver<OfficeReply>,
}

impl Default for OfficeModule {
    fn default() -> Self {
        Self {
            shown: shown_on(std::env::consts::OS),
            status: OfficeStatus::Unknown,
            notice: None,
            running: None,
            revision: 0,
        }
    }
}

impl OfficeModule {
    /// Is the section drawn at all?
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// The job under way, if any.
    pub fn running(&self) -> Option<OfficeJob> {
        self.running.as_ref().map(|running| running.job)
    }

    /// What is known, from the last job that learnt something.
    pub fn status(&self) -> &OfficeStatus {
        &self.status
    }

    /// What the last job says besides the status.
    pub fn notice(&self) -> Option<&OfficeNotice> {
        self.notice.as_ref()
    }

    pub(super) fn stamp(&self) -> (bool, u64) {
        (self.running.is_some(), self.revision)
    }
}

impl AppState {
    /// The module section of Preferences ▸ Export.
    pub fn office_module(&self) -> &OfficeModule {
        &self.office_module
    }

    /// For the tests: pretends the system is (not) one that shows the section.
    #[doc(hidden)]
    pub fn set_office_module_shown_for_test(&mut self, shown: bool) {
        self.office_module.shown = shown;
    }

    /// Starts `job` on a thread; ignored while another one runs (a second click
    /// does nothing). The result comes back through [`AppState::poll_office_module`].
    pub fn start_office_job(&mut self, job: OfficeJob, system: Arc<dyn OfficeSystem>) {
        let module = &mut self.office_module;
        if !module.shown || module.running.is_some() {
            return;
        }
        let (reply_tx, reply) = mpsc::channel();
        let version = office_package::current_version();
        let spawned = std::thread::Builder::new()
            .name("stokesforge-app-office".to_owned())
            .spawn(move || {
                let _ = reply_tx.send(run_job(system.as_ref(), job, version));
            });
        match spawned {
            Ok(_) => {
                module.running = Some(Running { job, reply });
                module.notice = None;
            }
            Err(error) => {
                module.notice = Some(OfficeNotice::Failed(OfficeFailure {
                    job,
                    cause: OfficeCause::Io {
                        kind: error.kind(),
                        detail: error.to_string(),
                    },
                }));
            }
        }
        module.revision += 1;
    }

    /// Collects a finished job: one non-blocking look, cheap under the lock.
    pub fn poll_office_module(&mut self) {
        let module = &mut self.office_module;
        let Some(running) = &module.running else {
            return;
        };
        let reply = match running.reply.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return,
            // The thread died without a reply: say so, keep what was known.
            Err(mpsc::TryRecvError::Disconnected) => OfficeReply {
                status: None,
                notice: Some(OfficeNotice::Failed(OfficeFailure {
                    job: running.job,
                    cause: OfficeCause::Output("the job stopped".to_owned()),
                })),
            },
        };
        module.running = None;
        if let Some(status) = reply.status {
            module.status = status;
        }
        module.notice = reply.notice;
        module.revision += 1;
    }
}

/// One job, on its thread: the whole sequence, so that the page sees one answer.
pub fn run_job(system: &dyn OfficeSystem, job: OfficeJob, version: &str) -> OfficeReply {
    let failed = |job, cause| OfficeReply {
        status: None,
        notice: Some(OfficeNotice::Failed(OfficeFailure { job, cause })),
    };
    let Some(unopkg) = system.find_unopkg() else {
        return OfficeReply {
            status: Some(OfficeStatus::NoOffice),
            notice: None,
        };
    };
    if system.office_running() {
        return match job {
            OfficeJob::Look => OfficeReply {
                status: Some(OfficeStatus::OfficeOpen),
                notice: None,
            },
            _ => OfficeReply {
                status: None,
                notice: Some(OfficeNotice::Open),
            },
        };
    }
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        system.run_unopkg(&unopkg, &args)
    };
    match job {
        OfficeJob::Look => {}
        OfficeJob::Install => {
            let staged = office_package::build_oxt(version, &system.program())
                .and_then(|package| system.stage_package(&package));
            let file = match staged {
                Ok(file) => file,
                Err(error) => {
                    return failed(
                        job,
                        OfficeCause::Io {
                            kind: error.kind(),
                            detail: error.to_string(),
                        },
                    )
                }
            };
            let added = run(&["add", "--suppress-license", "-f", &file.to_string_lossy()]);
            system.unstage_package(&file);
            match added {
                Ok(output) if output.code == Some(0) => {}
                Ok(output) => return failed(job, OfficeCause::Output(unopkg_reason(&output))),
                Err(cause) => return failed(job, cause),
            }
        }
        OfficeJob::Remove => match run(&["remove", EXTENSION_ID]) {
            Ok(output) if output.code == Some(0) || says_not_deployed(&output) => {}
            Ok(output) => return failed(job, OfficeCause::Output(unopkg_reason(&output))),
            Err(cause) => return failed(job, cause),
        },
    }
    // After an add or a remove, as for a look: what is installed now.
    match run(&["list", EXTENSION_ID]) {
        Ok(output) => match parse_list(&output, version) {
            Some(status) => OfficeReply {
                status: Some(status),
                notice: None,
            },
            None => failed(OfficeJob::Look, OfficeCause::Output(unopkg_reason(&output))),
        },
        Err(cause) => failed(OfficeJob::Look, cause),
    }
}

fn says_not_deployed(output: &UnopkgOutput) -> bool {
    output.stdout.contains("no such extension") || output.stderr.contains("no such extension")
}

/// The status told by `unopkg list <id>`; `None` for an output that is neither
/// "deployed" nor "no such extension".
pub fn parse_list(output: &UnopkgOutput, version: &str) -> Option<OfficeStatus> {
    if output.code == Some(0) {
        let text = &output.stdout;
        let mut lines = text.lines().map(str::trim);
        lines.find(|line| line.strip_prefix("Identifier:").map(str::trim) == Some(EXTENSION_ID))?;
        let found = lines
            .find_map(|line| line.strip_prefix("Version:"))
            .map(str::trim)?;
        return Some(if found == version {
            OfficeStatus::Installed
        } else {
            OfficeStatus::OtherVersion(found.to_owned())
        });
    }
    (output.code == Some(1) && says_not_deployed(output)).then_some(OfficeStatus::NotInstalled)
}

/// The first useful line `unopkg` said, in its own English.
fn unopkg_reason(output: &UnopkgOutput) -> String {
    output
        .stderr
        .lines()
        .chain(output.stdout.lines())
        .map(str::trim)
        .map(|line| line.trim_start_matches("ERROR:").trim())
        .map(|line| line.trim_start_matches("Exception occurred:").trim())
        .find(|line| !line.is_empty() && *line != "unopkg failed.")
        .map_or_else(
            || {
                output.code.map_or("killed by a signal".to_owned(), |code| {
                    format!("exit {code}")
                })
            },
            str::to_owned,
        )
}

/// Does a process `soffice.bin` of user `uid` exist under `proc_root` (`/proc`)?
#[cfg(unix)]
pub fn office_process_in(proc_root: &Path, uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let numeric = entry
            .file_name()
            .to_str()
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()));
        numeric
            && entry.metadata().is_ok_and(|meta| meta.uid() == uid)
            && std::fs::read_to_string(entry.path().join("comm"))
                .is_ok_and(|comm| comm.trim() == "soffice.bin")
    })
}

/// The real computer.
pub struct RealOfficeSystem {
    timeout: Duration,
}

impl Default for RealOfficeSystem {
    fn default() -> Self {
        Self {
            timeout: UNOPKG_TIMEOUT,
        }
    }
}

impl RealOfficeSystem {
    /// With another timeout (the tests).
    pub fn with_timeout(timeout: Duration) -> Self {
        Self { timeout }
    }
}

impl OfficeSystem for RealOfficeSystem {
    #[cfg(windows)]
    fn find_unopkg(&self) -> Option<PathBuf> {
        crate::office_windows::find_unopkg()
    }

    #[cfg(not(windows))]
    fn find_unopkg(&self) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join("unopkg"))
            .find(|candidate| candidate.is_file())
    }

    #[cfg(unix)]
    fn office_running(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/proc/self").map(|meta| meta.uid());
        uid.is_ok_and(|uid| office_process_in(Path::new("/proc"), uid))
    }

    #[cfg(windows)]
    fn office_running(&self) -> bool {
        crate::office_windows::office_running()
    }

    #[cfg(not(any(unix, windows)))]
    fn office_running(&self) -> bool {
        false
    }

    fn run_unopkg(&self, unopkg: &Path, args: &[String]) -> Result<UnopkgOutput, OfficeCause> {
        let io = |error: std::io::Error| OfficeCause::Io {
            kind: error.kind(),
            detail: error.to_string(),
        };
        let mut command = std::process::Command::new(unopkg);
        command
            .args(args)
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        // Its own process group, so that a kill reaches `unopkg.bin` too.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        // No console window (not DETACHED_PROCESS: the pipes must keep working).
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let child = command.spawn().map_err(io)?;
        let pid = child.id();
        let (done, answer) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait_with_output());
        });
        match answer.recv_timeout(self.timeout) {
            Ok(Ok(output)) => Ok(UnopkgOutput {
                code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            }),
            Ok(Err(error)) => Err(io(error)),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                kill_group(pid);
                Err(OfficeCause::TimedOut)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(OfficeCause::Output("the job stopped".to_owned()))
            }
        }
    }

    fn stage_package(&self, bytes: &[u8]) -> std::io::Result<PathBuf> {
        // A private folder: `unopkg` copies the file, nothing else reads it.
        let folder =
            std::env::temp_dir().join(format!("stokesforge-office-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let file = folder.join("stokesforge.oxt");
        std::fs::write(&file, bytes)?;
        Ok(file)
    }

    fn unstage_package(&self, file: &Path) {
        let _ = std::fs::remove_file(file);
        if let Some(folder) = file.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }

    fn program(&self) -> PathBuf {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("stokesforge"));
        office_package::program_path(&exe)
    }
}

/// Kills the whole process group `pid` leads (`unopkg` is a script that starts
/// the real program).
#[cfg(unix)]
fn kill_group(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Kills the process tree `pid` roots (`unopkg.com` starts `unopkg.bin`).
#[cfg(windows)]
fn kill_group(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let _ = std::process::Command::new(Path::new(&root).join("System32").join("taskkill.exe"))
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(any(unix, windows)))]
fn kill_group(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(code: i32, stdout: &str, stderr: &str) -> UnopkgOutput {
        UnopkgOutput {
            code: Some(code),
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    const LISTED: &str = "Identifier: org.stokesforge.libreoffice\n  Version: 1.2.0\n  URL: vnd.sun.star.expand:$UNO_USER_PACKAGES_CACHE/uno_packages/x.tmp_/t.oxt\n  is registered: yes\n";

    /// The outputs measured on LibreOffice 26.8 (private profile).
    #[test]
    fn canned_unopkg_listings_give_each_status() {
        assert_eq!(
            parse_list(&out(0, LISTED, ""), "1.2.0"),
            Some(OfficeStatus::Installed)
        );
        assert_eq!(
            parse_list(&out(0, LISTED, ""), "1.3.0"),
            Some(OfficeStatus::OtherVersion("1.2.0".to_owned()))
        );
        let none = "ERROR: Exception occurred: There is no such extension deployed: org.stokesforge.libreoffice\n\nERROR: unopkg failed.\n";
        assert_eq!(
            parse_list(&out(1, "", none), "1.2.0"),
            Some(OfficeStatus::NotInstalled)
        );
        assert_eq!(
            parse_list(&out(1, none, ""), "1.2.0"),
            Some(OfficeStatus::NotInstalled)
        );
        // Another extension's listing, a crash and an empty answer say nothing.
        let other = "Identifier: org.example.other\n  Version: 1.2.0\n";
        assert_eq!(parse_list(&out(0, other, ""), "1.2.0"), None);
        assert_eq!(parse_list(&out(1, "", "ERROR: boom"), "1.2.0"), None);
        assert_eq!(parse_list(&out(0, "", ""), "1.2.0"), None);
        assert_eq!(
            parse_list(
                &UnopkgOutput {
                    code: None,
                    stdout: LISTED.to_owned(),
                    stderr: String::new()
                },
                "1.2.0"
            ),
            None,
            "killed by a signal"
        );
    }

    #[test]
    fn the_reason_of_a_refusal_is_the_first_useful_line() {
        let refused = out(
            1,
            "",
            "ERROR: Exception occurred: Error while adding: file:///x.oxt\n\nERROR: unopkg failed.\n",
        );
        assert_eq!(unopkg_reason(&refused), "Error while adding: file:///x.oxt");
        assert_eq!(unopkg_reason(&out(3, "", "")), "exit 3");
    }

    #[test]
    fn linux_and_windows_show_the_section() {
        assert!(shown_on("linux"));
        assert!(shown_on("windows"));
        assert!(!shown_on("macos"));
    }

    /// `unopkg.com` writes CRLF lines: the same answers as with LF.
    #[test]
    fn crlf_output_reads_like_lf_output() {
        let crlf = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(
            parse_list(&out(0, &crlf(LISTED), ""), "1.2.0"),
            Some(OfficeStatus::Installed)
        );
        assert_eq!(
            parse_list(&out(0, &crlf(LISTED), ""), "1.3.0"),
            Some(OfficeStatus::OtherVersion("1.2.0".to_owned()))
        );
        let none = crlf(
            "ERROR: Exception occurred: There is no such extension deployed: org.stokesforge.libreoffice\n\nERROR: unopkg failed.\n",
        );
        assert_eq!(
            parse_list(&out(1, "", &none), "1.2.0"),
            Some(OfficeStatus::NotInstalled)
        );
        let refused = out(
            1,
            "",
            &crlf("ERROR: Exception occurred: Error while adding: file:///x.oxt\n\nERROR: unopkg failed.\n"),
        );
        assert_eq!(unopkg_reason(&refused), "Error while adding: file:///x.oxt");
    }

    /// `soffice.bin` of this user only: the process name, not a lookalike, and
    /// not another user's.
    #[cfg(unix)]
    #[test]
    fn the_process_list_finds_soffice_bin_of_this_user_only() {
        use std::os::unix::fs::MetadataExt;
        let proc = tempfile::tempdir().unwrap();
        let uid = std::fs::metadata(proc.path()).unwrap().uid();
        let process = |pid: &str, comm: &str| {
            let dir = proc.path().join(pid);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
        };
        process("100", "bash");
        process("101", "soffice");
        process("self", "soffice.bin");
        assert!(!office_process_in(proc.path(), uid));
        process("102", "soffice.bin");
        assert!(office_process_in(proc.path(), uid));
        assert!(!office_process_in(proc.path(), uid + 1), "someone else's");
    }

    #[cfg(unix)]
    fn script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.join("fake-unopkg");
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// The real runner: locale C, no stdin, arguments passed, exit code and both
    /// outputs read; a run past the timeout is killed with its children.
    #[cfg(unix)]
    #[test]
    fn the_real_runner_reads_the_output_and_kills_a_hung_run() {
        let dir = tempfile::tempdir().unwrap();
        let system = RealOfficeSystem::with_timeout(Duration::from_millis(400));
        let echo = script(
            dir.path(),
            "echo \"$LC_ALL $1\"; cat; echo oops >&2; exit 4",
        );
        let output = system.run_unopkg(&echo, &["list".to_owned()]).unwrap();
        assert_eq!(output.code, Some(4));
        assert_eq!(output.stdout, "C list\n", "locale C, stdin already closed");
        assert_eq!(output.stderr, "oops\n");

        let marker = dir.path().join("child-survived");
        let hung = script(
            dir.path(),
            &format!("(sleep 2; touch {}) &\nsleep 30", marker.display()),
        );
        let started = std::time::Instant::now();
        let result = system.run_unopkg(&hung, &[]);
        assert_eq!(result, Err(OfficeCause::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(10));
        // The whole group was killed: the child of the script never writes.
        std::thread::sleep(Duration::from_millis(2500));
        assert!(!marker.exists(), "the process group survived the kill");
    }

    #[cfg(windows)]
    fn cmd_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let file = dir.join(name);
        std::fs::write(&file, body.replace('\n', "\r\n")).unwrap();
        file
    }

    /// Windows twin of the test above, with `.cmd` scripts: locale C, arguments
    /// passed, exit code and both outputs read; a run past the timeout is killed
    /// with its `start /b` child.
    #[cfg(windows)]
    #[test]
    fn the_real_runner_reads_the_output_and_kills_a_hung_run_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let system = RealOfficeSystem::with_timeout(Duration::from_millis(2000));
        let echo = cmd_script(
            dir.path(),
            "fake-unopkg.cmd",
            "@echo off\necho %LC_ALL% %1\necho oops>&2\nexit /b 4\n",
        );
        let output = system.run_unopkg(&echo, &["list".to_owned()]).unwrap();
        assert_eq!(output.code, Some(4));
        assert_eq!(output.stdout, "C list\r\n", "locale C, argument passed");
        assert_eq!(output.stderr, "oops\r\n");

        let marker = dir.path().join("child-survived");
        cmd_script(
            dir.path(),
            "child.cmd",
            "@echo off\nping -n 5 127.0.0.1 >nul\necho x>\"%~dp0child-survived\"\n",
        );
        let hung = cmd_script(
            dir.path(),
            "hung.cmd",
            "@echo off\nstart \"\" /b \"%~dp0child.cmd\"\nping -n 31 127.0.0.1 >nul\n",
        );
        let started = std::time::Instant::now();
        let result = system.run_unopkg(&hung, &[]);
        assert_eq!(result, Err(OfficeCause::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(10));
        // The whole tree was killed: the child of the script never writes.
        std::thread::sleep(Duration::from_millis(5000));
        assert!(!marker.exists(), "the process tree survived the kill");
    }
}
