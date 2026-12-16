//! #611: the OnlyOffice module jobs of Preferences ▸ Export, on a fake system (nothing
//! real is read, written or registered).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use stokesforge_app_state::onlyoffice_package;
use stokesforge_app_state::state::office_module::{OfficeCause, OfficeJob};
use stokesforge_app_state::state::onlyoffice_module::{
    OnlyOfficeStatus, OnlyOfficeSystem, PluginFiles,
};
use stokesforge_app_state::state::AppState;
use stokesforge_session::Session;

type Held = Vec<(String, Vec<u8>)>;

const BRIDGE: &str = "C:/StokesForge/stokesforge-ole.exe";

/// A disk and a registry in memory.
struct Fake {
    plugins: Option<PathBuf>,
    bridge: Option<PathBuf>,
    /// The files in the plugin folder, `None` when the folder is not there.
    folder: Mutex<Option<Held>>,
    scheme: Mutex<Option<String>>,
    refuse_write: bool,
}

impl Fake {
    fn new() -> Arc<Fake> {
        Arc::new(Fake {
            plugins: Some(PathBuf::from("C:/Users/me/OnlyOffice/sdkjs-plugins")),
            bridge: Some(PathBuf::from(BRIDGE)),
            folder: Mutex::new(None),
            scheme: Mutex::new(None),
            refuse_write: false,
        })
    }
}

impl OnlyOfficeSystem for Fake {
    fn plugins_folder(&self) -> Option<PathBuf> {
        self.plugins.clone()
    }
    fn plugin_files(&self, _: &Path, files: &[(&str, &[u8])]) -> PluginFiles {
        match &*self.folder.lock().unwrap() {
            None => PluginFiles::Missing,
            Some(held) => {
                let same = files.iter().all(|(name, bytes)| {
                    held.iter()
                        .any(|(n, b)| n == name && b.as_slice() == *bytes)
                });
                if same {
                    PluginFiles::Same
                } else {
                    PluginFiles::Different
                }
            }
        }
    }
    fn write_plugin(&self, folder: &Path, files: &[(&str, &[u8])]) -> std::io::Result<()> {
        assert!(folder.ends_with(onlyoffice_package::FOLDER));
        if self.refuse_write {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "access denied",
            ));
        }
        *self.folder.lock().unwrap() = Some(
            files
                .iter()
                .map(|(n, b)| ((*n).to_owned(), b.to_vec()))
                .collect(),
        );
        Ok(())
    }
    fn remove_plugin(&self, _: &Path) -> std::io::Result<()> {
        *self.folder.lock().unwrap() = None;
        Ok(())
    }
    fn scheme_command(&self) -> Option<String> {
        self.scheme.lock().unwrap().clone()
    }
    fn set_scheme(&self, command: Option<&str>) -> std::io::Result<()> {
        *self.scheme.lock().unwrap() = command.map(str::to_owned);
        Ok(())
    }
    fn bridge_program(&self) -> Option<PathBuf> {
        self.bridge.clone()
    }
}

fn state() -> (Session, AppState) {
    let session = Session::spawn(stokesforge_core::Project::new("Test").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    state.set_onlyoffice_module_shown_for_test(true);
    (session, state)
}

fn run(state: &mut AppState, job: OfficeJob, system: &Arc<Fake>) {
    state.start_onlyoffice_job(job, system.clone());
    while state.onlyoffice_module().running().is_some() {
        state.poll_onlyoffice_module();
        std::thread::yield_now();
    }
}

#[test]
fn a_computer_where_onlyoffice_never_ran_says_so_and_installs_nothing() {
    let (_session, mut state) = state();
    let system = Arc::new(Fake {
        plugins: None,
        ..Arc::try_unwrap(Fake::new()).ok().unwrap()
    });
    run(&mut state, OfficeJob::Install, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::NoOnlyOffice
    );
    assert!(system.folder.lock().unwrap().is_none());
    assert!(system.scheme.lock().unwrap().is_none());
}

#[test]
fn install_writes_the_plugin_and_the_scheme_then_remove_takes_both_away() {
    let (_session, mut state) = state();
    let system = Fake::new();
    run(&mut state, OfficeJob::Look, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::NotInstalled
    );

    run(&mut state, OfficeJob::Install, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::Installed
    );
    assert!(state.onlyoffice_module().failure().is_none());
    let command = system.scheme.lock().unwrap().clone().unwrap();
    assert_eq!(command, format!("\"{BRIDGE}\" --onlyoffice \"%1\""));

    run(&mut state, OfficeJob::Remove, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::NotInstalled
    );
    assert!(system.scheme.lock().unwrap().is_none());
}

#[test]
fn a_plugin_of_another_version_or_a_scheme_of_another_program_is_outdated() {
    let (_session, mut state) = state();
    let system = Fake::new();
    run(&mut state, OfficeJob::Install, &system);
    system.folder.lock().unwrap().as_mut().unwrap()[0].1 = b"older".to_vec();
    run(&mut state, OfficeJob::Look, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::Outdated
    );
    run(&mut state, OfficeJob::Install, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::Installed
    );

    *system.scheme.lock().unwrap() =
        Some("\"D:/old/stokesforge-ole.exe\" --onlyoffice \"%1\"".to_owned());
    run(&mut state, OfficeJob::Look, &system);
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::Outdated
    );
}

#[test]
fn a_failed_write_is_reported_and_keeps_the_status_known() {
    let (_session, mut state) = state();
    let system = Arc::new(Fake {
        refuse_write: true,
        ..Arc::try_unwrap(Fake::new()).ok().unwrap()
    });
    run(&mut state, OfficeJob::Look, &system);
    run(&mut state, OfficeJob::Install, &system);
    let failure = state.onlyoffice_module().failure().expect("a failure");
    assert_eq!(failure.job, OfficeJob::Install);
    assert!(matches!(
        failure.cause,
        OfficeCause::Io {
            kind: std::io::ErrorKind::PermissionDenied,
            ..
        }
    ));
    assert_eq!(
        state.onlyoffice_module().status(),
        OnlyOfficeStatus::NotInstalled
    );
}

#[test]
fn a_build_without_the_bridge_cannot_install() {
    let (_session, mut state) = state();
    let system = Arc::new(Fake {
        bridge: None,
        ..Arc::try_unwrap(Fake::new()).ok().unwrap()
    });
    run(&mut state, OfficeJob::Install, &system);
    assert!(matches!(
        state.onlyoffice_module().failure().map(|f| &f.cause),
        Some(OfficeCause::Io {
            kind: std::io::ErrorKind::NotFound,
            ..
        })
    ));
    assert!(system.folder.lock().unwrap().is_none());
}

#[test]
fn the_section_is_not_shown_off_windows_and_a_job_there_does_nothing() {
    let (_session, mut state) = state();
    state.set_onlyoffice_module_shown_for_test(false);
    let system = Fake::new();
    state.start_onlyoffice_job(OfficeJob::Install, system.clone());
    assert!(state.onlyoffice_module().running().is_none());
    assert!(system.folder.lock().unwrap().is_none());
}

#[test]
fn the_embedded_plugin_names_the_folder_and_the_scheme_the_program_uses() {
    let config = String::from_utf8(onlyoffice_package::files()[0].1.to_vec()).unwrap();
    assert!(config.contains(&format!("\"guid\": \"asc.{}\"", onlyoffice_package::FOLDER)));
    let script = String::from_utf8(onlyoffice_package::files()[2].1.to_vec()).unwrap();
    assert!(script.contains(&format!("\"{}://start\"", onlyoffice_package::SCHEME)));
    assert!(script.contains(&format!("\"asc.{}\"", onlyoffice_package::FOLDER)));
    assert!(script.contains(&format!("127.0.0.1:{}", stokesforge_ole_port())));
}

/// The bridge's port lives in `stokesforge-ole`, which the application does not link;
/// the number is read from its source, so that the two cannot drift apart.
fn stokesforge_ole_port() -> u16 {
    let source = include_str!("../../stokesforge-ole/src/bridge.rs");
    let line = source
        .lines()
        .find(|l| l.starts_with("pub const PORT"))
        .unwrap();
    line.split('=')
        .nth(1)
        .unwrap()
        .trim()
        .trim_end_matches(';')
        .parse()
        .unwrap()
}
