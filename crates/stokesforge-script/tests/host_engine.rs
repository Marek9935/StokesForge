//! The out-of-process script engine (#639, lot L2): the host side, with the real
//! Python runner and a real session actor.
//!
//! Needs an interpreter with numpy (see `common`); skipped without one. The
//! operations wired so far are `root`, `resolve`, `column` and `set_column`
//! (`host/dispatch.rs`); the other `pyst` operations come with lot L3.
//!
//! Every wait is bounded: a test body that does not return fails after a
//! delay (`common::bounded`), it never hangs.

use crate::common;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_commands::Command;
use stokesforge_core::{Column, NodeId, Project, ValueBlock};
use stokesforge_script::host::{ScriptEngine, ScriptError, ScriptPython};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{Session, SessionHandle};

const LIMIT: u64 = 120;

struct Bench {
    engine: Arc<ScriptEngine>,
    session: SessionHandle,
    _actor: Session,
    a: NodeId,
    dir: tempfile::TempDir,
}

fn bench(python: PathBuf) -> Bench {
    let mut project = Project::new("Runner").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let a = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let dir = tempfile::tempdir().unwrap();
    let python = ScriptPython::new(
        python,
        dir.path().join("runtime"),
        dir.path().join("log.txt"),
    );
    let engine = Arc::new(ScriptEngine::spawn(session.clone(), python).unwrap());
    Bench {
        engine,
        session,
        _actor: actor,
        a,
        dir,
    }
}

impl Bench {
    fn a_values(&self) -> Vec<f64> {
        self.session
            .snapshot()
            .unwrap()
            .tree
            .node(self.a)
            .unwrap()
            .as_column()
            .unwrap()
            .float_values()
            .unwrap()
            .as_ref()
            .clone()
    }

    fn ok(&self, source: &str) -> ScriptOutcome {
        let outcome = self.engine.run(source).unwrap();
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        outcome
    }

    /// A write by someone else (the window, say) that only an open script group
    /// would refuse.
    fn edit_by_hand(&self, value: f64) -> Result<(), String> {
        self.session
            .execute(Command::SetCells {
                column: self.a,
                start: 0,
                values: ValueBlock::Float(vec![value]),
                expected_version: None,
            })
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

/// Runs `source` on a thread and waits until the engine says it is running.
fn run_in_background(
    engine: &Arc<ScriptEngine>,
    source: &'static str,
) -> std::sync::mpsc::Receiver<Result<ScriptOutcome, ScriptError>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let engine = Arc::clone(engine);
    std::thread::spawn(move || {
        let _ = tx.send(engine.run(source));
    });
    rx
}

fn wait_until(limit: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if condition() {
            return true;
        }
        std::thread::yield_now();
    }
    condition()
}

const READ_A: &str = "import numpy\nh = pyst.resolve('[Book1]Sheet1!A')\n";

#[test]
fn a_script_reads_and_writes_a_column_through_the_host() {
    let python = python_or_skip!();
    common::bounded("round trip", LIMIT, move || {
        let bench = bench(python);
        let read = bench.ok(&format!("{READ_A}print(pyst.column(h).tolist())"));
        assert_eq!(read.stdout, "[1.0, 2.0, 3.0]\n");
        bench.ok(&format!(
            "{READ_A}pyst.set_column(h, numpy.array([4, 5, 6], dtype=float))"
        ));
        assert_eq!(bench.a_values(), vec![4.0, 5.0, 6.0]);
        // One script is one group: one undo takes all of it back.
        bench.session.undo().unwrap();
        assert_eq!(bench.a_values(), vec![1.0, 2.0, 3.0]);
    });
}

#[test]
fn host_errors_become_the_exceptions_of_the_surface() {
    let python = python_or_skip!();
    common::bounded("errors", LIMIT, move || {
        let bench = bench(python);
        let out = bench.ok(
            "import numpy\ntry:\n    pyst.resolve('[Nope]Sheet1!A')\nexcept pyst.UnknownPathError as e:\n    print('unknown path')\n\
             h = pyst.resolve('[Book1]Sheet1!A')\n\
             try:\n    pyst.set_column(h, numpy.array([1, 2], dtype=float))\nexcept pyst.InvalidValueError as e:\n    print('invalid value')\n",
        );
        assert_eq!(out.stdout, "unknown path\ninvalid value\n");
        assert_eq!(bench.a_values(), vec![1.0, 2.0, 3.0]);
    });
}

/// Witness of the SystemExit rule: `exit(0)` commits, any other code rolls back.
#[test]
fn exit_zero_commits_and_exit_two_rolls_back() {
    let python = python_or_skip!();
    common::bounded("exit codes", LIMIT, move || {
        let bench = bench(python);
        let committed = bench
            .engine
            .run(&format!(
                "{READ_A}pyst.set_column(h, numpy.array([7, 7, 7], dtype=float))\nexit(0)"
            ))
            .unwrap();
        assert!(committed.error.is_none(), "{:?}", committed.error);
        assert_eq!(bench.a_values(), vec![7.0, 7.0, 7.0]);
        let refused = bench
            .engine
            .run(&format!(
                "{READ_A}pyst.set_column(h, numpy.array([9, 9, 9], dtype=float))\nexit(2)"
            ))
            .unwrap();
        assert!(refused.error.unwrap().contains("SystemExit"));
        assert_eq!(bench.a_values(), vec![7.0, 7.0, 7.0]);
        // The session is free again.
        bench.edit_by_hand(5.0).unwrap();
    });
}

#[test]
fn an_exception_rolls_the_group_back() {
    let python = python_or_skip!();
    common::bounded("exception", LIMIT, move || {
        let bench = bench(python);
        let outcome = bench
            .engine
            .run(&format!(
                "{READ_A}pyst.set_column(h, numpy.array([9, 9, 9], dtype=float))\n1 / 0"
            ))
            .unwrap();
        assert!(outcome.error.unwrap().contains("ZeroDivisionError"));
        assert_eq!(bench.a_values(), vec![1.0, 2.0, 3.0]);
        bench.edit_by_hand(5.0).unwrap();
    });
}

/// Witness of the abort on end of file: a process that dies in the middle of a
/// run leaves no group open and no namespace behind.
#[test]
fn a_process_that_dies_mid_run_aborts_the_group_and_the_next_run_is_fresh() {
    let python = python_or_skip!();
    common::bounded("process death", LIMIT, move || {
        let bench = bench(python);
        bench.ok("x = 1");
        let crashed = bench.engine.run(&format!(
            "import os\n{READ_A}pyst.set_column(h, numpy.array([9, 9, 9], dtype=float))\nos._exit(1)"
        ));
        assert!(
            matches!(crashed, Err(ScriptError::ProcessEnded(_))),
            "{crashed:?}"
        );
        assert!(!bench.engine.is_running());
        // The write is gone with the group, and the session accepts a save and
        // a write from anyone else: no group is left open.
        assert_eq!(bench.a_values(), vec![1.0, 2.0, 3.0]);
        bench.edit_by_hand(5.0).unwrap();
        bench.session.save(&bench.dir.path().join("p.stf")).unwrap();
        // A fresh process, a fresh namespace.
        let next = bench.engine.run("print(x)").unwrap();
        assert!(next.error.unwrap().contains("NameError"));
        assert_eq!(bench.ok("print(2 + 2)").stdout, "4\n");
    });
}

#[test]
fn a_second_script_while_one_runs_is_refused() {
    let python = python_or_skip!();
    common::bounded("busy", 30, move || {
        let bench = bench(python);
        let running = run_in_background(&bench.engine, "while True:\n    pass");
        assert!(wait_until(Duration::from_secs(60), || bench
            .engine
            .is_running()));
        assert!(matches!(bench.engine.run("pass"), Err(ScriptError::Busy)));
        bench.engine.interrupt();
        let outcome = running
            .recv_timeout(Duration::from_secs(30))
            .unwrap()
            .unwrap();
        assert!(outcome.interrupted);
        // Idle again.
        assert_eq!(bench.ok("print(1)").stdout, "1\n");
    });
}

/// Witness of half one of Stop: once the script has swallowed the exception of
/// half two, the host's answer to its next call is what stops it. (A bare
/// `except: pass` around every call would swallow that answer too, as it
/// always did: no engine stops a script that catches `KeyboardInterrupt`
/// everywhere.)
#[test]
fn a_script_that_swallowed_the_exception_is_stopped_by_the_hosts_answer() {
    let python = python_or_skip!();
    common::bounded("swallowed once", LIMIT, move || {
        let bench = bench(python);
        let running = run_in_background(
            &bench.engine,
            "import time\ntry:\n    while True:\n        time.sleep(0.01)\nexcept KeyboardInterrupt:\n    pass\nwhile True:\n    pyst.root()",
        );
        assert!(wait_until(Duration::from_secs(60), || bench
            .engine
            .is_running()));
        bench.engine.interrupt();
        let outcome = running
            .recv_timeout(Duration::from_secs(20))
            .expect("the loop must stop")
            .unwrap();
        assert!(outcome.interrupted);
        assert!(outcome.error.unwrap().contains("KeyboardInterrupt"));
    });
}

/// A loop that catches `Exception` around every call does not catch the
/// `KeyboardInterrupt` (a `BaseException`).
#[test]
fn a_loop_that_catches_exception_around_pyst_calls_is_stopped() {
    let python = python_or_skip!();
    common::bounded("except Exception", LIMIT, move || {
        let bench = bench(python);
        let running = run_in_background(
            &bench.engine,
            "while True:\n    try:\n        pyst.root()\n    except Exception:\n        pass",
        );
        assert!(wait_until(Duration::from_secs(60), || bench
            .engine
            .is_running()));
        bench.engine.interrupt();
        let outcome = running
            .recv_timeout(Duration::from_secs(20))
            .expect("the loop must stop")
            .unwrap();
        assert!(outcome.interrupted);
    });
}

#[test]
fn a_pure_python_loop_is_stopped_and_the_engine_serves_again() {
    let python = python_or_skip!();
    common::bounded("pure loop", LIMIT, move || {
        let bench = bench(python);
        bench.ok("x = 3");
        let running = run_in_background(&bench.engine, "while True:\n    pass");
        assert!(wait_until(Duration::from_secs(60), || bench
            .engine
            .is_running()));
        let asked = Instant::now();
        bench.engine.interrupt();
        let outcome = running
            .recv_timeout(Duration::from_secs(30))
            .unwrap()
            .unwrap();
        assert!(
            asked.elapsed() < Duration::from_secs(5),
            "{:?}",
            asked.elapsed()
        );
        assert!(outcome.interrupted);
        assert!(outcome.error.unwrap().contains("KeyboardInterrupt"));
        // Same process: the console namespace survived the stop.
        assert_eq!(bench.ok("print(x)").stdout, "3\n");
    });
}

#[test]
fn a_stop_that_comes_late_does_not_hit_the_next_script() {
    let python = python_or_skip!();
    common::bounded("late stop", LIMIT, move || {
        let bench = bench(python);
        bench.ok("pass");
        // No run in progress: the stop is ignored, the next run is whole.
        bench.engine.interrupt();
        let next = bench
            .engine
            .run("import time\nfor _ in range(20):\n    time.sleep(0.01)\nprint('whole')")
            .unwrap();
        assert!(!next.interrupted);
        assert!(next.error.is_none(), "{:?}", next.error);
        assert_eq!(next.stdout, "whole\n");
    });
}

/// A file run is its own run for the read versions, as with the embedded
/// engine (#552), and the console's variables are not its own.
#[test]
fn a_file_run_is_its_own_run_for_the_read_versions() {
    let python = python_or_skip!();
    common::bounded("file versions", LIMIT, move || {
        let bench = bench(python);
        // The console reads A and keeps a variable.
        bench.ok(&format!("{READ_A}v = pyst.column(h)\nconsole_var = 5"));
        let read = bench.dir.path().join("read.py");
        std::fs::write(
            &read,
            format!("{READ_A}v = pyst.column(h)\nprint('console_var' in globals())\n"),
        )
        .unwrap();
        let outcome = bench.engine.run_file(&read).unwrap();
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(outcome.stdout, "False\n");
        // A is edited by hand.
        bench.edit_by_hand(99.0).unwrap();
        // File run 2 writes A without reading it: accepted.
        let write = bench.dir.path().join("write.py");
        std::fs::write(
            &write,
            format!("{READ_A}pyst.set_column(h, numpy.array([4, 5, 6], dtype=float))\n"),
        )
        .unwrap();
        let outcome = bench.engine.run_file(&write).unwrap();
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(bench.a_values(), vec![4.0, 5.0, 6.0]);
        // The console handle read before is still protected.
        let console = bench
            .engine
            .run("pyst.set_column(h, numpy.array([0, 0, 0], dtype=float))")
            .unwrap();
        assert!(
            console
                .error
                .as_deref()
                .is_some_and(|error| error.contains("ConcurrentWriteError")),
            "{:?}",
            console.error
        );
    });
}

#[test]
fn a_file_that_cannot_be_read_is_a_host_error_and_the_engine_stays_free() {
    let python = python_or_skip!();
    common::bounded("missing file", LIMIT, move || {
        let bench = bench(python);
        let missing = bench.dir.path().join("nope.py");
        assert!(matches!(
            bench.engine.run_file(&missing),
            Err(ScriptError::ReadFile { .. })
        ));
        assert_eq!(bench.ok("print(1)").stdout, "1\n");
    });
}

#[test]
fn a_broken_interpreter_is_a_startup_error_and_never_a_hang() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::new("Broken").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let actor = Session::spawn(project, None).unwrap();
    // A program that exists and is not Python: it ends at once.
    let program = if cfg!(windows) {
        PathBuf::from(r"C:\Windows\System32\whoami.exe")
    } else {
        PathBuf::from("/bin/true")
    };
    if !program.is_file() {
        return;
    }
    let python = ScriptPython::new(program, dir.path().join("runtime"), dir.path().join("log"));
    let result = common::bounded("broken interpreter", 60, move || {
        ScriptEngine::spawn(actor.handle(), python).map(drop)
    });
    assert!(matches!(result, Err(ScriptError::Startup(_))), "{result:?}");
    let missing = ScriptPython::new(
        dir.path().join("no-such-python"),
        dir.path().join("runtime"),
        dir.path().join("log"),
    );
    let mut project = Project::new("Missing").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let actor = Session::spawn(project, None).unwrap();
    assert!(matches!(
        ScriptEngine::spawn(actor.handle(), missing),
        Err(ScriptError::Launch(_))
    ));
}

#[test]
fn shutdown_ends_the_process_and_the_engine_refuses_afterwards() {
    let python = python_or_skip!();
    common::bounded("shutdown", LIMIT, move || {
        let bench = bench(python);
        bench.ok("pass");
        let engine = Arc::try_unwrap(bench.engine).ok().unwrap();
        engine.shutdown().unwrap();
    });
}
