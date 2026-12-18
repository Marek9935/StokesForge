//! What an extension shows while its Python is prepared, and why a start that
//! never got a process is not a crash (#641). A fake `uv` (a shell script)
//! stands for the real one: slow, failing, or only recording that it ran; the
//! interpreter that answers the hello is the test Python of
//! `scripts/python-env.sh` (skipped without it).

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_extensions::host::{SetupFailure, Status};
use stokesforge_extensions::process::{ExtensionProcess, ProcessStarter, UvStarter};

fn python() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_EXTENSION_PYTHON")
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    if found.is_none() {
        eprintln!("SKIPPED: STOKESFORGE_EXTENSION_PYTHON names no interpreter");
    }
    found
}

fn executable(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A uv that records every run in `marker`, takes `delay` seconds to "sync",
/// fails the sync when `fails`, and prints `python` for `python find`.
fn fake_uv(dir: &Path, python: &Path, delay: u32, fails: bool) -> PathBuf {
    let uv = dir.join("uv");
    let marker = dir.join("uv-ran");
    executable(
        &uv,
        &format!(
            "#!/bin/sh\necho \"$@\" >> '{marker}'\nfor a in \"$@\"; do\n  case \"$a\" in\n    sync) sleep {delay}; {sync} ;;\n    find) echo '{python}'; exit 0 ;;\n  esac\ndone\nexit 0\n",
            marker = marker.display(),
            sync = if fails { "echo 'no such package' >&2; exit 1" } else { "exit 0" },
            python = python.display(),
        ),
    );
    uv
}

const TOOL: &str =
    "from stokesforge_extension import tool\n@tool\ndef t(settings, a):\n    return a\n";

fn wait_over_setup(process: &dyn ExtensionProcess, seen: &mut Vec<Status>) -> Status {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let status = process.status();
        if seen.last() != Some(&status) {
            seen.push(status.clone());
        }
        if !matches!(status, Status::Preparing | Status::Starting) {
            return status;
        }
        assert!(Instant::now() < deadline, "still preparing: {seen:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn setup(dir: &Path, source: &str) -> (PathBuf, PathBuf) {
    let file = dir.join("ext.py");
    std::fs::write(&file, source).unwrap();
    (file, dir.join("logs"))
}

#[test]
fn the_status_is_preparing_while_uv_works_then_ready() {
    let Some(python) = python() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (file, logs) = setup(dir.path(), TOOL);
    let uv = fake_uv(dir.path(), &python, 1, false);
    let starter = UvStarter::new(Some(uv), dir.path().join("data"), logs);
    let process = starter.start(&file, Arc::new(|| {})).unwrap();
    assert_eq!(process.status(), Status::Preparing);
    let mut seen = Vec::new();
    wait_over_setup(&*process, &mut seen);
    // Ready is reached after the hello of the child.
    let deadline = Instant::now() + Duration::from_secs(60);
    while process.status() != Status::Ready {
        assert!(
            Instant::now() < deadline,
            "never ready: {:?}",
            process.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(seen.first(), Some(&Status::Preparing), "{seen:?}");
    process.stop();
}

#[test]
fn a_failed_preparation_is_a_setup_failure_and_a_dead_child_is_a_crash() {
    let Some(python) = python() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (file, logs) = setup(dir.path(), TOOL);

    // uv fails: no process ever ran.
    let failing = fake_uv(dir.path(), &python, 0, true);
    let starter = UvStarter::new(Some(failing), dir.path().join("data"), logs.clone());
    let process = starter.start(&file, Arc::new(|| {})).unwrap();
    let status = wait_over_setup(&*process, &mut Vec::new());
    assert!(
        matches!(status, Status::SetupFailed(SetupFailure::Packages(_))),
        "{status:?}"
    );
    let log = std::fs::read_to_string(starter.log_path(&file).unwrap()).unwrap();
    assert!(log.contains("no such package"), "log: {log}");

    // uv works, the child dies: a crash, not a setup failure.
    let (dying, _) = setup(dir.path(), "import sys\nsys.exit(3)\n");
    let working = fake_uv(dir.path(), &python, 0, false);
    let starter = UvStarter::new(Some(working), dir.path().join("data2"), logs);
    let process = starter.start(&dying, Arc::new(|| {})).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let status = process.status();
        if status.is_over() {
            assert!(matches!(status, Status::Crashed(_)), "{status:?}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the child never ended: {status:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_picked_interpreter_is_used_and_uv_never_runs() {
    let Some(python) = python() else { return };
    let dir = tempfile::tempdir().unwrap();
    // A block that uv would have to honour: the user's Python ignores it.
    let (file, logs) = setup(
        dir.path(),
        &format!("# /// script\n# dependencies = [\"six\"]\n# ///\n{TOOL}"),
    );
    let uv = fake_uv(dir.path(), &python, 0, false);
    let starter = UvStarter::new(Some(uv), dir.path().join("data"), logs);
    let process = starter
        .start_with_interpreter(&file, &python, Arc::new(|| {}))
        .unwrap();
    assert_eq!(process.status(), Status::Preparing);
    let mut seen = Vec::new();
    wait_over_setup(&*process, &mut seen);
    let deadline = Instant::now() + Duration::from_secs(60);
    while process.status() != Status::Ready {
        assert!(
            Instant::now() < deadline,
            "never ready: {:?}",
            process.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!process.tools().is_empty(), "the child announced its tools");
    assert!(!dir.path().join("uv-ran").exists(), "uv was run");
    process.stop();
}

#[test]
fn an_interpreter_that_cannot_run_extensions_is_a_typed_failure_with_the_detail_in_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let (file, logs) = setup(dir.path(), TOOL);
    // Stands for a Python without numpy (or older than 3.11): the probe fails.
    let broken = dir.path().join("python-no-numpy");
    executable(
        &broken,
        "#!/bin/sh\necho 'ModuleNotFoundError: numpy' >&2\nexit 1\n",
    );
    let starter = UvStarter::new(None, dir.path().join("data"), logs);
    let process = starter
        .start_with_interpreter(&file, &broken, Arc::new(|| {}))
        .unwrap();
    let status = wait_over_setup(&*process, &mut Vec::new());
    assert!(
        matches!(status, Status::SetupFailed(SetupFailure::Interpreter(_))),
        "{status:?}"
    );
    let log = std::fs::read_to_string(starter.log_path(&file).unwrap()).unwrap();
    assert!(log.contains("ModuleNotFoundError"), "log: {log}");
    assert!(
        log.contains("needs Python 3.11 or later with numpy"),
        "log: {log}"
    );
}

#[test]
fn a_relative_interpreter_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (file, logs) = setup(dir.path(), TOOL);
    // A program that would answer if it were looked up through PATH or the
    // current folder: it must never run.
    let marker = dir.path().join("ran");
    executable(
        &dir.path().join("python3"),
        &format!("#!/bin/sh\necho x >> '{}'\nexit 0\n", marker.display()),
    );
    let starter = UvStarter::new(None, dir.path().join("data"), logs);
    let process = starter
        .start_with_interpreter(&file, Path::new("python3"), Arc::new(|| {}))
        .unwrap();
    let status = wait_over_setup(&*process, &mut Vec::new());
    assert!(
        matches!(status, Status::SetupFailed(SetupFailure::Interpreter(_))),
        "{status:?}"
    );
    assert!(!marker.exists(), "a relative interpreter was run");
}
