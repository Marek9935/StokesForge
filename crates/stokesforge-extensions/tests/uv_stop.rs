//! uv stops when the panel of the extension closes during the first build, and
//! when the application quits (#641, Linux: a fake `uv` script that sleeps).
//!
//! The fake uv records its pid and never ends by itself. Closing the panel is
//! `Host::stop` (what the application calls), quitting is dropping the host.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_extensions::environment::{Cancel, UvEnvironment};
use stokesforge_extensions::host::Status;
use stokesforge_extensions::process::{ProcessStarter, UvStarter};

fn fake_uv(folder: &Path, pids: &Path) -> PathBuf {
    let uv = folder.join("uv");
    std::fs::write(
        &uv,
        format!(
            "#!/bin/sh\necho $$ >> '{}'\nexec sleep 600\n",
            pids.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&uv, std::fs::Permissions::from_mode(0o755)).unwrap();
    uv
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

fn first_pid(pids: &Path) -> Option<u32> {
    std::fs::read_to_string(pids).ok().and_then(|text| {
        text.lines()
            .next()
            .and_then(|line| line.trim().parse().ok())
    })
}

#[test]
fn uv_is_killed_when_the_panel_closes_or_the_host_is_dropped() {
    let scratch = tempfile::tempdir().unwrap();
    let pids = scratch.path().join("pids");
    let uv = fake_uv(scratch.path(), &pids);
    let extension = scratch.path().join("tool.py");
    std::fs::write(&extension, "x = 1\n").unwrap();
    let starter = UvStarter::new(
        Some(uv.clone()),
        scratch.path().join("data"),
        scratch.path().join("logs"),
    );
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

    // Closing the panel during the build: uv dies, the host is not "crashed".
    let process = starter.start(&extension, Arc::clone(&wake)).unwrap();
    wait_until("uv to start", Duration::from_secs(20), || {
        first_pid(&pids).is_some()
    });
    let pid = first_pid(&pids).unwrap();
    assert!(!process_gone(pid));
    let closed = Instant::now();
    process.stop();
    wait_until("uv to be killed", Duration::from_secs(5), || {
        process_gone(pid)
    });
    assert!(closed.elapsed() < Duration::from_secs(5));
    assert_eq!(process.status(), Status::Stopped);

    // Quitting the application drops the host: same result.
    std::fs::remove_file(&pids).unwrap();
    let process = starter.start(&extension, Arc::clone(&wake)).unwrap();
    wait_until("uv to start again", Duration::from_secs(20), || {
        first_pid(&pids).is_some()
    });
    let pid = first_pid(&pids).unwrap();
    drop(process);
    wait_until("uv to be killed on drop", Duration::from_secs(5), || {
        process_gone(pid)
    });
}

#[test]
fn a_cancelled_preparation_returns_and_leaves_no_uv() {
    let scratch = tempfile::tempdir().unwrap();
    let pids = scratch.path().join("pids");
    let uv = fake_uv(scratch.path(), &pids);
    let extension = scratch.path().join("tool.py");
    std::fs::write(&extension, "x = 1\n").unwrap();
    let log = scratch.path().join("log");
    let cancel = Cancel::default();
    let environment = UvEnvironment::new(uv, scratch.path().join("data"));
    let worker = {
        let cancel = cancel.clone();
        let (extension, log) = (extension.clone(), log.clone());
        std::thread::spawn(move || environment.prepare_cancellable(&extension, &log, &cancel))
    };
    wait_until("uv to start", Duration::from_secs(20), || {
        first_pid(&pids).is_some()
    });
    let pid = first_pid(&pids).unwrap();
    cancel.cancel();
    let result = worker.join().unwrap();
    assert!(result.is_err());
    wait_until("uv to be gone", Duration::from_secs(5), || {
        process_gone(pid)
    });
}
