//! The Python child is never found through `PATH`, and runs with a controlled
//! environment (#638). This file is its own test process: it changes `PATH` and
//! adds `PYTHON*` and `UV_*` variables, which would disturb other tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_extensions::host::{Host, Status};
use stokesforge_extensions::launch::{self, log_path, LaunchError, Launcher};
use stokesforge_extensions::python::install;

fn python() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_EXTENSION_PYTHON")
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("STOKESFORGE_PYTHON_HOME")?);
            Some(if cfg!(windows) {
                home.join("python.exe")
            } else {
                home.join("bin").join("python3")
            })
        })
        .filter(|path| path.is_file());
    if found.is_none() {
        eprintln!(
            "SKIPPED: no interpreter (set STOKESFORGE_EXTENSION_PYTHON or STOKESFORGE_PYTHON_HOME)"
        );
    }
    found
}

fn wait_ready(host: &Host) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while matches!(host.status(), Status::Starting) {
        assert!(Instant::now() < deadline, "the extension never answered");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_relative_interpreter_is_refused_before_anything_is_started() {
    let dir = tempfile::tempdir().unwrap();
    let child = install(dir.path()).unwrap();
    let launcher = Launcher::python_child("python3", &child, Path::new("/x/ext.py"));
    let err = launch::start(&launcher, &dir.path().join("l.log")).unwrap_err();
    assert!(matches!(err, LaunchError::Spawn { .. }), "{err}");
}

#[cfg(unix)]
#[test]
fn nothing_named_python_py_or_uv_on_the_path_is_ever_run() {
    use std::os::unix::fs::PermissionsExt;

    let Some(python) = python() else { return };
    let dir = tempfile::tempdir().unwrap();
    let fakes = dir.path().join("bin");
    std::fs::create_dir_all(&fakes).unwrap();
    let marker = dir.path().join("marker");
    for name in ["python", "python3", "py", "uv"] {
        let path = fakes.join(name);
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho {name} >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let old = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![fakes];
    paths.extend(std::env::split_paths(&old));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());

    let file = dir.path().join("ext.py");
    std::fs::write(
        &file,
        "from stokesforge_extension import tool\n@tool\ndef t(settings, a):\n    return a\n",
    )
    .unwrap();
    let child = install(&dir.path().join("runtime")).unwrap();
    let launcher = Launcher::python_child(&python, &child, &file);
    let host = Host::start(
        &launcher,
        &log_path(&dir.path().join("logs"), &file),
        Arc::new(|| {}),
    )
    .unwrap();
    wait_ready(&host);
    assert_eq!(host.status(), Status::Ready);
    assert!(
        !marker.exists(),
        "a program found through PATH was run: {}",
        std::fs::read_to_string(&marker).unwrap_or_default()
    );
}

/// uv is never looked up through `PATH` either: with no uv given and a fake
/// `uv` and `python` first on `PATH`, the start ends crashed, says that uv was
/// not found, and runs nothing.
#[cfg(unix)]
#[test]
fn a_uv_on_the_path_is_never_run_by_the_uv_starter() {
    use std::os::unix::fs::PermissionsExt;
    use stokesforge_extensions::process::{ProcessStarter, UvStarter};

    let dir = tempfile::tempdir().unwrap();
    let fakes = dir.path().join("bin2");
    std::fs::create_dir_all(&fakes).unwrap();
    let marker = dir.path().join("marker2");
    for name in ["python", "python3", "uv"] {
        let path = fakes.join(name);
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho {name} >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let old = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![fakes];
    paths.extend(std::env::split_paths(&old));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());

    let file = dir.path().join("ext.py");
    std::fs::write(&file, "x = 1\n").unwrap();
    let starter = UvStarter::new(None, dir.path().join("data"), dir.path().join("logs"));
    let process = starter.start(&file, Arc::new(|| {})).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while matches!(process.status(), Status::Preparing | Status::Starting) {
        assert!(Instant::now() < deadline, "the start never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(process.status(), Status::SetupFailed(_)));
    let log = std::fs::read_to_string(starter.log_path(&file).unwrap()).unwrap();
    assert!(log.contains("uv was not found"), "log: {log}");
    assert!(!marker.exists(), "a program found through PATH was run");
}

#[test]
fn the_child_sees_no_python_or_uv_variable() {
    let Some(python) = python() else { return };
    std::env::set_var("PYTHONSTARTUP", "/nonexistent/startup.py");
    std::env::set_var("PYTHONPATH", "/nonexistent");
    std::env::set_var("UV_PYTHON", "/nonexistent/python");
    std::env::set_var("UV_CACHE_DIR", "/nonexistent");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ext.py");
    std::fs::write(
        &file,
        "import os\n\
         from stokesforge_extension import tool\n\
         print('ENV:', sorted(k for k in os.environ if k.upper().startswith(('PYTHON', 'UV_'))))\n\
         @tool\n\
         def t(settings, a):\n    return a\n",
    )
    .unwrap();
    let child = install(&dir.path().join("runtime")).unwrap();
    let launcher = Launcher::python_child(&python, &child, &file);
    let log = log_path(&dir.path().join("logs"), &file);
    let host = Host::start(&launcher, &log, Arc::new(|| {})).unwrap();
    wait_ready(&host);
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("ENV: []"), "log: {text}");
}

/// The source guard: no crate of the workspace starts a program named
/// `python…`, `py` or `uv` by a bare name (that is a lookup through `PATH`).
#[test]
fn no_source_file_starts_python_or_uv_by_a_bare_name() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut offenders = Vec::new();
    let mut stack = vec![crates.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "target" && name != "node_modules" {
                    stack.push(path);
                }
            } else if name.ends_with(".rs") && name != "python_path.rs" {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for (number, line) in text.lines().enumerate() {
                    let compact: String = line.split_whitespace().collect();
                    let starts =
                        compact.contains("Command::new(\"") || compact.contains("Launcher::new(\"");
                    if starts
                        && ["python", "py\"", "py.exe", "uv\"", "uv.exe"]
                            .iter()
                            .any(|bare| compact.contains(&format!("new(\"{bare}")))
                    {
                        offenders.push(format!("{}:{}", path.display(), number + 1));
                    }
                }
            }
        }
    }
    assert!(offenders.is_empty(), "bare program names: {offenders:?}");
}
