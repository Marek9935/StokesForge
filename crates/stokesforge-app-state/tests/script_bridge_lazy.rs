//! Criterion 3/8: no Python process exists before the first script, never
//! earlier — not at the construction of `AppState`, not when the interface
//! asks anything else of the state.
//!
//! # Why this test lives alone in its own file
//!
//! The proof counts the **child processes of the test process**. Cargo runs the
//! tests of one binary in parallel threads of the same process: any other test
//! of the binary that runs a script would have a child before this one looks, in
//! an unguaranteed order. A file under `tests/` is its own binary, hence its own
//! process: this one holds a single test. The other script criteria (execution,
//! output, refresh, undo, exception, Stop) are in `tests/script_panel.rs`.
//!
//! The count reads `/proc`, so the test is Linux only.
#![cfg(target_os = "linux")]

mod script_support;

use std::thread;
use std::time::{Duration, Instant};

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, Project};
use stokesforge_session::Session;

/// The number of child processes of this process, from `/proc`.
fn children() -> usize {
    let tasks = std::fs::read_dir("/proc/self/task").expect("/proc/self/task");
    tasks
        .filter_map(Result::ok)
        .filter_map(|task| std::fs::read_to_string(task.path().join("children")).ok())
        .map(|list| list.split_whitespace().count())
        .sum()
}

#[test]
fn the_python_process_starts_only_at_the_first_script() {
    if script_support::python().is_none() {
        return;
    }
    let mut project = Project::new("Demo").expect("demo project");
    let root = project.root();
    let book = project
        .add_workbook(root, Some("Book1"))
        .expect("workbook Book1");
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .expect("Book1 readable")
        .expect("Sheet1 created with the workbook");
    project
        .add_column(sheet, None, Some("Time"), Column::from_f64(&[1.0]))
        .expect("Time column");

    let session = Session::spawn(project, None).expect("session thread");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        "script-test.stf".to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .expect("initial application state");

    // Building the state, and the gestures that are not a run, start nothing:
    // this is the heart of "the window and the sheet open without Python".
    assert_eq!(children(), 0, "AppState::new starts no process");
    state.set_script_source("print('hello')".to_string());
    assert_eq!(children(), 0, "typing a script starts no process");

    state.dispatch(Action::RunScript);
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.script_running() {
        assert!(
            Instant::now() <= deadline,
            "the script did not finish within 60 s"
        );
        thread::sleep(Duration::from_millis(1));
        state.poll_script();
    }

    assert_eq!(children(), 1, "the first script started the Python process");
    let output = state.script_output().expect("a recorded output");
    assert!(output.error.is_none(), "script failed: {:?}", output.error);
    assert!(
        output.stdout.contains("hello"),
        "output: {:?}",
        output.stdout
    );
}
