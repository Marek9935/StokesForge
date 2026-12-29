//! The Python child dies with its host, and survives the thread that started
//! it (#638, Linux). Skipped without an interpreter (see `python_child.rs`).
//!
//! The death test re-runs this very test binary as a helper process: the helper
//! starts a `Host` whose tool loops **in C code holding the interpreter lock**
//! (a catastrophic regular expression), so no thread of the child can react;
//! the test then kills the helper with `SIGKILL` and the child must be gone.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::host::{ColumnData, ColumnSource, Event, Host, Job, Status};
use stokesforge_extensions::launch::{log_path, Launcher};
use stokesforge_extensions::message::Purpose;
use stokesforge_extensions::python::install;
use stokesforge_id::NodeId;

const HELPER_VARIABLE: &str = "SF_LIFETIME_HELPER";

fn python() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_EXTENSION_PYTHON")
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("STOKESFORGE_PYTHON_HOME")?);
            Some(home.join("bin").join("python3"))
        })
        .filter(|path| path.is_file());
    if found.is_none() {
        eprintln!(
            "SKIPPED: no interpreter (set STOKESFORGE_EXTENSION_PYTHON or STOKESFORGE_PYTHON_HOME)"
        );
    }
    found
}

fn process_gone(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat
            .rsplit(')')
            .next()
            .is_some_and(|rest| rest.trim_start().starts_with('Z')),
    }
}

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

const SPIN_IN_C: &str = "import re\n\
    from stokesforge_extension import tool\n\
    @tool\n\
    def spin(settings, a):\n    \
        print('spinning', flush=True)\n    \
        re.match('(a*)*b', 'a' * 60)\n    \
        return [1.0]\n";

fn job(tool: &str) -> Job {
    Job {
        tool: tool.into(),
        settings: json!({}),
        columns: vec![ColumnData {
            slot: 0,
            source: ColumnSource::Column(NodeId::from_raw(0)),
            epoch: 1,
            version: 1,
            values: Arc::new(vec![1.0]),
        }],
        purpose: Purpose::Commit,
    }
}

/// Not a test of its own: the body of the helper process. Does nothing unless
/// the parent test started this binary with the variable set.
#[test]
fn helper_host_that_spins_in_c() {
    let Some(settings) = std::env::var_os(HELPER_VARIABLE) else {
        return;
    };
    let settings = settings.to_string_lossy().into_owned();
    let mut parts = settings.split('\u{1f}');
    let (python, folder) = (parts.next().unwrap(), PathBuf::from(parts.next().unwrap()));
    let child = install(&folder.join("runtime")).unwrap();
    let file = folder.join("spin.py");
    let log = log_path(&folder.join("logs"), &file);
    let launcher = Launcher::python_child(python, &child, &file);
    let host = Host::start(&launcher, &log, Arc::new(|| {})).unwrap();
    std::fs::write(folder.join("pid"), host.pid().to_string()).unwrap();
    while !matches!(host.status(), Status::Ready | Status::Busy { .. }) {
        std::thread::sleep(Duration::from_millis(20));
    }
    host.post(job("spin")).unwrap();
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[test]
fn a_child_stuck_in_c_code_dies_when_its_host_is_killed() {
    let Some(python) = python() else { return };
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("spin.py"), SPIN_IN_C).unwrap();
    let mut helper = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "helper_host_that_spins_in_c",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(
            HELPER_VARIABLE,
            format!("{}\u{1f}{}", python.display(), folder.path().display()),
        )
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let log = log_path(&folder.path().join("logs"), &folder.path().join("spin.py"));
    wait_until("the tool to spin", Duration::from_secs(60), || {
        std::fs::read_to_string(&log).is_ok_and(|text| text.contains("spinning"))
    });
    let pid: u32 = std::fs::read_to_string(folder.path().join("pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        !process_gone(pid),
        "the child must be alive before the kill"
    );
    helper.kill().unwrap(); // SIGKILL: no destructor of the host runs.
    helper.wait().unwrap();
    wait_until("the child to be gone", Duration::from_secs(5), || {
        process_gone(pid)
    });
}

#[test]
fn a_host_started_from_a_thread_that_exits_at_once_keeps_its_child() {
    let Some(python) = python() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("ext.py");
    std::fs::write(
        &file,
        "from stokesforge_extension import tool\n\
         @tool\n\
         def twice(settings, a):\n    return a * 2\n",
    )
    .unwrap();
    let child = install(&folder.path().join("runtime")).unwrap();
    let launcher = Launcher::python_child(&python, &child, &file);
    let log = log_path(&folder.path().join("logs"), &file);
    let host = std::thread::spawn(move || Host::start(&launcher, &log, Arc::new(|| {})).unwrap())
        .join()
        .unwrap();
    // The spawning thread is gone. A child tied to it would be dead by now.
    wait_until("the hello", Duration::from_secs(60), || {
        !matches!(host.status(), Status::Starting)
    });
    assert_eq!(host.status(), Status::Ready);
    host.post(job("twice")).unwrap();
    let mut events = Vec::new();
    wait_until("the answer", Duration::from_secs(60), || {
        events.extend(host.drain_events());
        !events.is_empty()
    });
    assert!(
        matches!(&events[0], Event::Finished { outputs, .. } if outputs[0].values == vec![2.0]),
        "{events:?}"
    );
}
