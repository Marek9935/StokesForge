//! The OnlyOffice module, installed and removed from Preferences (#611).
//!
//! StokesForge's module for OnlyOffice is a plugin (`integrations/onlyoffice`) and a URL
//! scheme. Installing copies the plugin's files into OnlyOffice's plugin folder of the user
//! and registers the scheme (`HKCU`), which starts the local bridge (`stokesforge-ole
//! --onlyoffice`, `stokesforge_ole::bridge`) when the plugin asks for it. Nothing needs
//! administrator rights, and OnlyOffice reads its plugins when it starts.
//!
//! The same shape as the LibreOffice module ([`super::office_module`], whose job, failure
//! and cause types it shares): a job is a thread whose single reply is collected by
//! [`AppState::poll_onlyoffice_module`] in the server tick, and the system sits behind
//! [`OnlyOfficeSystem`] so that the tests never touch the registry.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use super::office_module::{OfficeCause, OfficeFailure, OfficeJob};
use super::AppState;
use crate::onlyoffice_package;

/// Is the section shown on this system? Windows only: the scheme is registered in `HKCU`.
pub fn shown_on(os: &str) -> bool {
    os == "windows"
}

/// What is known of the module on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlyOfficeStatus {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// OnlyOffice has never run for this user: no plugin folder.
    NoOnlyOffice,
    NotInstalled,
    /// Installed, the same files and the scheme of this StokesForge.
    Installed,
    /// Something is there, but not what this StokesForge installs (an older version, a
    /// scheme that runs another program, one half missing).
    Outdated,
}

/// How the plugin folder stands against the files this build installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginFiles {
    Missing,
    Same,
    Different,
}

/// Everything a job asks of the computer.
pub trait OnlyOfficeSystem: Send + Sync {
    /// OnlyOffice's plugin folder of the user, `None` when OnlyOffice never ran.
    fn plugins_folder(&self) -> Option<PathBuf>;
    /// The plugin folder `folder` against `files`.
    fn plugin_files(&self, folder: &Path, files: &[(&str, &[u8])]) -> PluginFiles;
    fn write_plugin(&self, folder: &Path, files: &[(&str, &[u8])]) -> std::io::Result<()>;
    fn remove_plugin(&self, folder: &Path) -> std::io::Result<()>;
    /// What the scheme runs now, `None` when it is not registered.
    fn scheme_command(&self) -> Option<String>;
    /// Registers the scheme to run `command`, or removes it with `None`.
    fn set_scheme(&self, command: Option<&str>) -> std::io::Result<()>;
    /// The bridge program (`stokesforge-ole`) of this installation, if it has one.
    fn bridge_program(&self) -> Option<PathBuf>;
}

/// The reply of a job thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlyOfficeReply {
    pub status: Option<OnlyOfficeStatus>,
    pub failure: Option<OfficeFailure>,
}

struct Running {
    job: OfficeJob,
    reply: Receiver<OnlyOfficeReply>,
}

/// What the Export page shows about the module (`AppState::onlyoffice_module`).
pub struct OnlyOfficeModule {
    shown: bool,
    status: OnlyOfficeStatus,
    failure: Option<OfficeFailure>,
    running: Option<Running>,
    revision: u64,
}

impl Default for OnlyOfficeModule {
    fn default() -> Self {
        Self {
            shown: shown_on(std::env::consts::OS),
            status: OnlyOfficeStatus::Unknown,
            failure: None,
            running: None,
            revision: 0,
        }
    }
}

impl OnlyOfficeModule {
    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn running(&self) -> Option<OfficeJob> {
        self.running.as_ref().map(|running| running.job)
    }

    pub fn status(&self) -> OnlyOfficeStatus {
        self.status
    }

    /// Why the last job failed.
    pub fn failure(&self) -> Option<&OfficeFailure> {
        self.failure.as_ref()
    }

    pub(super) fn stamp(&self) -> (bool, u64) {
        (self.running.is_some(), self.revision)
    }
}

impl AppState {
    /// The OnlyOffice row of Preferences ▸ Export.
    pub fn onlyoffice_module(&self) -> &OnlyOfficeModule {
        &self.onlyoffice_module
    }

    /// For the tests: pretends the system is (not) one that shows the section.
    #[doc(hidden)]
    pub fn set_onlyoffice_module_shown_for_test(&mut self, shown: bool) {
        self.onlyoffice_module.shown = shown;
    }

    /// Starts `job` on a thread; ignored while another one runs. The result comes back
    /// through [`AppState::poll_onlyoffice_module`].
    pub fn start_onlyoffice_job(&mut self, job: OfficeJob, system: Arc<dyn OnlyOfficeSystem>) {
        let module = &mut self.onlyoffice_module;
        if !module.shown || module.running.is_some() {
            return;
        }
        let (reply_tx, reply) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("stokesforge-app-onlyoffice".to_owned())
            .spawn(move || {
                let _ = reply_tx.send(run_job(system.as_ref(), job));
            });
        match spawned {
            Ok(_) => {
                module.running = Some(Running { job, reply });
                module.failure = None;
            }
            Err(error) => module.failure = Some(failure(job, &error)),
        }
        module.revision += 1;
    }

    /// Collects a finished job: one non-blocking look, cheap under the lock.
    pub fn poll_onlyoffice_module(&mut self) {
        let module = &mut self.onlyoffice_module;
        let Some(running) = &module.running else {
            return;
        };
        let reply = match running.reply.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => OnlyOfficeReply {
                status: None,
                failure: Some(OfficeFailure {
                    job: running.job,
                    cause: OfficeCause::Output("the job stopped".to_owned()),
                }),
            },
        };
        module.running = None;
        if let Some(status) = reply.status {
            module.status = status;
        }
        module.failure = reply.failure;
        module.revision += 1;
    }
}

fn failure(job: OfficeJob, error: &std::io::Error) -> OfficeFailure {
    OfficeFailure {
        job,
        cause: OfficeCause::Io {
            kind: error.kind(),
            detail: error.to_string(),
        },
    }
}

/// One job, on its thread: the whole sequence, so that the page sees one answer.
pub fn run_job(system: &dyn OnlyOfficeSystem, job: OfficeJob) -> OnlyOfficeReply {
    let failed = |error: &std::io::Error| OnlyOfficeReply {
        status: None,
        failure: Some(failure(job, error)),
    };
    let Some(plugins) = system.plugins_folder() else {
        return OnlyOfficeReply {
            status: Some(OnlyOfficeStatus::NoOnlyOffice),
            failure: None,
        };
    };
    let folder = plugins.join(onlyoffice_package::FOLDER);
    let files = onlyoffice_package::files();
    let wanted = system
        .bridge_program()
        .map(|program| onlyoffice_package::scheme_command(&program));
    let done = match job {
        OfficeJob::Look => Ok(()),
        OfficeJob::Install => match &wanted {
            None => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "stokesforge-ole.exe was not found beside the application",
            )),
            Some(command) => system
                .write_plugin(&folder, &files)
                .and_then(|()| system.set_scheme(Some(command))),
        },
        OfficeJob::Remove => system
            .remove_plugin(&folder)
            .and_then(|()| system.set_scheme(None)),
    };
    if let Err(error) = done {
        return failed(&error);
    }
    let scheme = system.scheme_command();
    let status = match (system.plugin_files(&folder, &files), &scheme) {
        (PluginFiles::Missing, None) => OnlyOfficeStatus::NotInstalled,
        (PluginFiles::Same, Some(_)) if scheme == wanted => OnlyOfficeStatus::Installed,
        _ => OnlyOfficeStatus::Outdated,
    };
    OnlyOfficeReply {
        status: Some(status),
        failure: None,
    }
}

/// The real computer.
#[derive(Default)]
pub struct RealOnlyOfficeSystem;

#[cfg(windows)]
fn reg(args: &[&str]) -> std::io::Result<bool> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::process::Command::new(Path::new(&root).join("System32").join("reg.exe"))
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|status| status.success())
}

impl OnlyOfficeSystem for RealOnlyOfficeSystem {
    fn plugins_folder(&self) -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        let folder = Path::new(&base)
            .join("ONLYOFFICE")
            .join("DesktopEditors")
            .join("data")
            .join("sdkjs-plugins");
        folder.is_dir().then_some(folder)
    }

    fn plugin_files(&self, folder: &Path, files: &[(&str, &[u8])]) -> PluginFiles {
        let found: Vec<bool> = files
            .iter()
            .map(|(name, bytes)| std::fs::read(folder.join(name)).is_ok_and(|read| read == *bytes))
            .collect();
        if found.iter().all(|same| *same) {
            PluginFiles::Same
        } else if !folder.exists() {
            PluginFiles::Missing
        } else {
            PluginFiles::Different
        }
    }

    fn write_plugin(&self, folder: &Path, files: &[(&str, &[u8])]) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        for (name, bytes) in files {
            std::fs::write(folder.join(name), bytes)?;
        }
        Ok(())
    }

    fn remove_plugin(&self, folder: &Path) -> std::io::Result<()> {
        match std::fs::remove_dir_all(folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    #[cfg(windows)]
    fn scheme_command(&self) -> Option<String> {
        let key = format!(
            r"Software\Classes\{}\shell\open\command",
            onlyoffice_package::SCHEME
        );
        crate::office_windows::current_user_default(&key)
    }

    #[cfg(not(windows))]
    fn scheme_command(&self) -> Option<String> {
        None
    }

    #[cfg(windows)]
    fn set_scheme(&self, command: Option<&str>) -> std::io::Result<()> {
        let key = format!(r"HKCU\Software\Classes\{}", onlyoffice_package::SCHEME);
        let refused = |what: &str| std::io::Error::other(format!("reg.exe could not {what}"));
        match command {
            None => {
                // Absent is fine: an exit code of 1 for a key that is not there.
                reg(&["delete", &key, "/f"]).map(|_| ())
            }
            Some(command) => {
                let open = format!(r"{key}\shell\open\command");
                let steps: [&[&str]; 3] = [
                    &["add", &key, "/ve", "/d", "URL:StokesForge OnlyOffice", "/f"],
                    &["add", &key, "/v", "URL Protocol", "/d", "", "/f"],
                    &["add", &open, "/ve", "/d", command, "/f"],
                ];
                for step in steps {
                    if !reg(step)? {
                        return Err(refused("write the URL scheme"));
                    }
                }
                Ok(())
            }
        }
    }

    #[cfg(not(windows))]
    fn set_scheme(&self, _command: Option<&str>) -> std::io::Result<()> {
        Ok(())
    }

    fn bridge_program(&self) -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let program = exe.parent()?.join(if cfg!(windows) {
            "stokesforge-ole.exe"
        } else {
            "stokesforge-ole"
        });
        program.is_file().then_some(program)
    }
}
