//! The Python of the scripts is prepared at the first run, and a failed
//! preparation is told in one sentence and retried by the next run (#639).
//!
//! Alone in its binary: it changes `STOKESFORGE_SCRIPT_PYTHON` while it runs.

mod script_support;

use std::thread;
use std::time::{Duration, Instant};

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::Project;
use stokesforge_session::Session;

fn wait(state: &mut AppState) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.script_running() {
        assert!(Instant::now() <= deadline, "the run did not end");
        thread::sleep(Duration::from_millis(1));
        state.poll_script();
    }
}

#[test]
fn an_environment_that_cannot_be_prepared_is_one_sentence_and_the_next_run_retries() {
    let Some(python) = script_support::python() else {
        return;
    };
    let session = Session::spawn(Project::new("Demo").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        "script-test.stf".to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();

    // An interpreter that is not there: the environment cannot be prepared.
    std::env::set_var("STOKESFORGE_SCRIPT_PYTHON", "/nonexistent/python3");
    state.set_script_source("print('x')".to_string());
    state.dispatch(Action::RunScript);
    // The first run prepares Python: the status bar says so (#641).
    assert_eq!(
        state.status().expect("a message").text,
        stokesforge_app_state::tr!("status-script-preparing")
    );
    wait(&mut state);
    let status = state.status().expect("a message");
    assert!(status.is_error(), "{status:?}");
    let log = stokesforge_import::config_dir::log_dir()
        .unwrap()
        .join("script-environment.log");
    assert_eq!(
        status.text,
        stokesforge_app_state::tr!("error-script-no-python", log = log.display().to_string())
    );
    assert!(
        !status.text.contains("STOKESFORGE_PYTHON_HOME"),
        "the old hint is gone: {}",
        status.text
    );
    let written = std::fs::read_to_string(&log).unwrap();
    assert!(written.contains("/nonexistent/python3"), "{written}");

    // The next run prepares again, and works.
    std::env::set_var("STOKESFORGE_SCRIPT_PYTHON", python);
    state.dispatch(Action::RunScript);
    wait(&mut state);
    let output = state.script_output().expect("an output");
    assert!(output.error.is_none(), "{output:?}");
    assert!(output.stdout.contains('x'), "{:?}", output.stdout);

    // The engine exists now: nothing is prepared, the next run says "Running".
    state.dispatch(Action::RunScript);
    assert_eq!(
        state.status().expect("a message").text,
        stokesforge_app_state::tr!("status-script-running")
    );
    wait(&mut state);
}
