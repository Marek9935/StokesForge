//! #577: the LibreOffice module jobs of Preferences ▸ Export, on a fake system
//! (no real `unopkg` is ever run).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use stokesforge_app_state::office_package::current_version;
use stokesforge_app_state::state::office_module::{
    OfficeCause, OfficeFailure, OfficeJob, OfficeNotice, OfficeStatus, OfficeSystem, UnopkgOutput,
};
use stokesforge_app_state::state::AppState;
use stokesforge_session::Session;

const NO_SUCH: &str = "ERROR: Exception occurred: There is no such extension deployed: org.stokesforge.libreoffice\n\nERROR: unopkg failed.\n";

fn listed(version: &str) -> String {
    format!("Identifier: org.stokesforge.libreoffice\n  Version: {version}\n")
}

fn ok(stdout: &str) -> Result<UnopkgOutput, OfficeCause> {
    Ok(UnopkgOutput {
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
    })
}

/// A system that answers from a script and writes down what it was asked.
struct Fake {
    unopkg: Option<PathBuf>,
    running: bool,
    /// Answers to `run_unopkg`, in order.
    answers: Mutex<Vec<Result<UnopkgOutput, OfficeCause>>>,
    /// What was asked: the first argument of every `run_unopkg`, `stage`, `unstage`.
    calls: Mutex<Vec<String>>,
    /// When set, `run_unopkg` waits for it before answering.
    gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Fake {
    fn new(answers: Vec<Result<UnopkgOutput, OfficeCause>>) -> Arc<Fake> {
        Arc::new(Fake {
            unopkg: Some(PathBuf::from("/usr/bin/unopkg")),
            running: false,
            answers: Mutex::new(answers),
            calls: Mutex::new(Vec::new()),
            gate: Mutex::new(None),
        })
    }

    fn with(
        unopkg: Option<&str>,
        running: bool,
        answers: Vec<Result<UnopkgOutput, OfficeCause>>,
    ) -> Arc<Fake> {
        Arc::new(Fake {
            unopkg: unopkg.map(PathBuf::from),
            running,
            answers: Mutex::new(answers),
            calls: Mutex::new(Vec::new()),
            gate: Mutex::new(None),
        })
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl OfficeSystem for Fake {
    fn find_unopkg(&self) -> Option<PathBuf> {
        self.calls.lock().unwrap().push("find".to_owned());
        self.unopkg.clone()
    }
    fn office_running(&self) -> bool {
        self.running
    }
    fn run_unopkg(&self, _: &Path, args: &[String]) -> Result<UnopkgOutput, OfficeCause> {
        self.calls.lock().unwrap().push(args[0].clone());
        if let Some(gate) = self.gate.lock().unwrap().take() {
            let _ = gate.recv();
        }
        self.answers.lock().unwrap().remove(0)
    }
    fn stage_package(&self, bytes: &[u8]) -> std::io::Result<PathBuf> {
        assert!(bytes.starts_with(b"PK"), "a zip");
        self.calls.lock().unwrap().push("stage".to_owned());
        Ok(PathBuf::from("/tmp/stokesforge.oxt"))
    }
    fn unstage_package(&self, _: &Path) {
        self.calls.lock().unwrap().push("unstage".to_owned());
    }
    fn program(&self) -> PathBuf {
        PathBuf::from("/opt/stokesforge/current/stokesforge-app")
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
    state.set_office_module_shown_for_test(true);
    (session, state)
}

/// Starts `job` and waits for its reply, as the server tick would collect it.
fn run(state: &mut AppState, job: OfficeJob, system: &Arc<Fake>) {
    state.start_office_job(job, system.clone());
    while state.office_module().running().is_some() {
        state.poll_office_module();
        std::thread::yield_now();
    }
}

#[test]
fn a_look_gives_each_status() {
    let version = current_version();
    let cases: Vec<(Vec<Result<UnopkgOutput, OfficeCause>>, OfficeStatus)> = vec![
        (vec![ok(&listed(version))], OfficeStatus::Installed),
        (
            vec![ok(&listed("0.0.1"))],
            OfficeStatus::OtherVersion("0.0.1".to_owned()),
        ),
        (
            vec![Ok(UnopkgOutput {
                code: Some(1),
                stdout: String::new(),
                stderr: NO_SUCH.to_owned(),
            })],
            OfficeStatus::NotInstalled,
        ),
    ];
    for (answers, expected) in cases {
        let (_session, mut state) = state();
        run(&mut state, OfficeJob::Look, &Fake::new(answers));
        assert_eq!(state.office_module().status(), &expected);
        assert_eq!(state.office_module().notice(), None);
    }
}

#[test]
fn no_unopkg_means_no_libreoffice_and_no_run() {
    let (_session, mut state) = state();
    let system = Fake::with(None, false, vec![]);
    run(&mut state, OfficeJob::Look, &system);
    assert_eq!(state.office_module().status(), &OfficeStatus::NoOffice);
    assert_eq!(system.calls(), ["find"]);
}

/// Witness: removing the `office_running` test sends `unopkg` into a hang.
#[test]
fn an_open_libreoffice_runs_no_unopkg() {
    for job in [OfficeJob::Look, OfficeJob::Install, OfficeJob::Remove] {
        let (_session, mut state) = state();
        let system = Fake::with(Some("/usr/bin/unopkg"), true, vec![]);
        run(&mut state, job, &system);
        let calls = system.calls();
        assert!(
            calls.iter().all(|call| call == "find"),
            "{job:?} ran something: {calls:?}"
        );
        if job == OfficeJob::Look {
            assert_eq!(state.office_module().status(), &OfficeStatus::OfficeOpen);
            assert_eq!(state.office_module().notice(), None);
        } else {
            assert_eq!(state.office_module().status(), &OfficeStatus::Unknown);
            assert_eq!(state.office_module().notice(), Some(&OfficeNotice::Open));
        }
    }
}

/// After an add the module is looked at again: the status is what the second
/// look says, and the staged package is deleted.
#[test]
fn an_install_adds_then_looks_again() {
    let (_session, mut state) = state();
    let system = Fake::new(vec![ok(""), ok(&listed(current_version()))]);
    run(&mut state, OfficeJob::Install, &system);
    assert_eq!(system.calls(), ["find", "stage", "add", "unstage", "list"]);
    assert_eq!(state.office_module().status(), &OfficeStatus::Installed);

    let system = Fake::new(vec![
        ok(""),
        Ok(UnopkgOutput {
            code: Some(1),
            stdout: NO_SUCH.to_owned(),
            stderr: String::new(),
        }),
    ]);
    run(&mut state, OfficeJob::Remove, &system);
    assert_eq!(system.calls(), ["find", "remove", "list"]);
    assert_eq!(state.office_module().status(), &OfficeStatus::NotInstalled);
}

/// A second click while a job runs does nothing: one job, one set of calls.
/// Witness: dropping the `running` test starts a second thread that eats the
/// next answer.
#[test]
fn a_second_click_while_a_job_runs_is_ignored() {
    let (_session, mut state) = state();
    let system = Fake::new(vec![ok(&listed(current_version()))]);
    let (release, gate) = mpsc::channel();
    *system.gate.lock().unwrap() = Some(gate);
    state.start_office_job(OfficeJob::Look, system.clone());
    assert_eq!(state.office_module().running(), Some(OfficeJob::Look));
    state.start_office_job(OfficeJob::Remove, system.clone());
    state.start_office_job(OfficeJob::Install, system.clone());
    assert_eq!(state.office_module().running(), Some(OfficeJob::Look));
    release.send(()).unwrap();
    while state.office_module().running().is_some() {
        state.poll_office_module();
        std::thread::yield_now();
    }
    assert_eq!(system.calls(), ["find", "list"]);
    assert_eq!(state.office_module().status(), &OfficeStatus::Installed);
}

/// A failure and a timeout say why and leave the known status (so the buttons
/// stay as they were); the next job clears the notice.
#[test]
fn a_failure_or_a_timeout_keeps_the_status_and_says_why() {
    let (_session, mut state) = state();
    run(
        &mut state,
        OfficeJob::Look,
        &Fake::new(vec![ok(&listed(current_version()))]),
    );
    let refused = Ok(UnopkgOutput {
        code: Some(1),
        stdout: String::new(),
        stderr: "ERROR: Exception occurred: Error while adding: file:///x.oxt\n".to_owned(),
    });
    let system = Fake::new(vec![refused]);
    run(&mut state, OfficeJob::Install, &system);
    assert_eq!(state.office_module().status(), &OfficeStatus::Installed);
    assert_eq!(
        state.office_module().notice(),
        Some(&OfficeNotice::Failed(OfficeFailure {
            job: OfficeJob::Install,
            cause: OfficeCause::Output("Error while adding: file:///x.oxt".to_owned()),
        }))
    );
    assert_eq!(
        system.calls(),
        ["find", "stage", "add", "unstage"],
        "no look after a failure"
    );

    run(
        &mut state,
        OfficeJob::Remove,
        &Fake::new(vec![Err(OfficeCause::TimedOut)]),
    );
    assert_eq!(state.office_module().status(), &OfficeStatus::Installed);
    assert_eq!(
        state.office_module().notice(),
        Some(&OfficeNotice::Failed(OfficeFailure {
            job: OfficeJob::Remove,
            cause: OfficeCause::TimedOut,
        }))
    );

    run(
        &mut state,
        OfficeJob::Look,
        &Fake::new(vec![ok(&listed(current_version()))]),
    );
    assert_eq!(state.office_module().notice(), None);
}

#[test]
fn nothing_runs_where_the_section_is_not_shown() {
    let (_session, mut state) = state();
    state.set_office_module_shown_for_test(false);
    let system = Fake::new(vec![]);
    state.start_office_job(OfficeJob::Look, system.clone());
    assert_eq!(state.office_module().running(), None);
    assert!(system.calls().is_empty());
}
