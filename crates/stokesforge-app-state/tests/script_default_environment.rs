//! The real path of the console (#639): no override, the application state
//! finds the vendored uv by itself, installs a Python and the base packages under
//! a scratch data folder, and a console command runs in it (numpy included).
//!
//! Needs the network and `vendor/uv/uv` (`scripts/uv-vendor.sh`), so it is
//! `#[ignore]`d: `cargo test -p stokesforge-app-state --test
//! script_default_environment -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::Project;
use stokesforge_session::Session;

#[test]
#[ignore = "needs the network and the vendored uv"]
fn a_console_command_runs_in_the_default_uv_environment_without_any_setting() {
    let scratch = tempfile::tempdir().unwrap();
    std::env::remove_var("STOKESFORGE_UV");
    std::env::remove_var("STOKESFORGE_SCRIPT_PYTHON");
    std::env::set_var("STOKESFORGE_CONFIG_DIR", scratch.path());
    let session = Session::spawn(Project::new("Demo").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        "script-test.stf".to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    state.set_script_source("import numpy as np\nprint(int(np.arange(4).sum()))".to_string());
    let started = Instant::now();
    state.dispatch(Action::RunScript);
    let deadline = started + Duration::from_secs(900);
    while state.script_running() {
        assert!(Instant::now() < deadline, "still preparing");
        std::thread::sleep(Duration::from_millis(50));
        state.poll_script();
    }
    let first = started.elapsed();
    let output = state.script_output().expect("an output");
    let log = std::fs::read_to_string(scratch.path().join("logs/script-environment.log"))
        .unwrap_or_default();
    assert!(output.error.is_none(), "{output:?}\nlog: {log}");
    assert_eq!(output.stdout.trim(), "6", "log: {log}");

    // The same environment, prepared: a second state pays no download.
    state.set_script_source("print('again')".to_string());
    let second_start = Instant::now();
    state.dispatch(Action::RunScript);
    while state.script_running() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
        state.poll_script();
    }
    println!(
        "first run (environment prepared): {first:?}; second run: {:?}\n{log}",
        second_start.elapsed()
    );
    assert!(state.script_output().unwrap().stdout.contains("again"));
}
