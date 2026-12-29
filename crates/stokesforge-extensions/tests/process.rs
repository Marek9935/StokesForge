//! The host against a real process: the fake extension of this crate.
//!
//! Timeouts are generous and nothing waits on a fixed sleep: the machine runs
//! other builds, and a test must fail only when the behaviour is wrong.
#![cfg(unix)]

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::frame::{read_frame, write_message};
use stokesforge_extensions::handshake::PROTOCOL;
use stokesforge_extensions::host::{ColumnData, ColumnSource, Event, Host, Job, Status};
use stokesforge_extensions::launch::{self, LaunchError, Launcher};
use stokesforge_extensions::message::{HostMessage, Purpose};
use stokesforge_extensions::ui::DescribeError;
use stokesforge_id::NodeId;

const LONG: Duration = Duration::from_secs(60);

fn fake(mode: &str) -> Launcher {
    Launcher::new(env!("CARGO_BIN_EXE_stokesforge-fake-extension")).arg(mode)
}

/// A wake that counts and lets a test wait for a condition without sleeping blind.
struct Beacon {
    count: AtomicUsize,
    gate: Mutex<()>,
    cv: Condvar,
}
impl Beacon {
    fn new() -> Arc<Self> {
        Arc::new(Beacon {
            count: AtomicUsize::new(0),
            gate: Mutex::new(()),
            cv: Condvar::new(),
        })
    }
    fn wake(self: &Arc<Self>) -> Arc<dyn Fn() + Send + Sync> {
        let me = Arc::clone(self);
        Arc::new(move || {
            me.count.fetch_add(1, Ordering::SeqCst);
            let _g = me.gate.lock().unwrap();
            me.cv.notify_all();
        })
    }
    fn wait_for(&self, what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + limit;
        // The condition is checked without holding the gate: a wake from a host
        // thread must never wait for a test that is itself asking the host.
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            let guard = self.gate.lock().unwrap();
            let _ = self
                .cv
                .wait_timeout(guard, Duration::from_millis(20))
                .unwrap();
        }
    }
}

struct Setup {
    host: Arc<Host>,
    beacon: Arc<Beacon>,
    log: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn start(mode: &str) -> Setup {
    start_with(fake(mode))
}

fn start_with(launcher: Launcher) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("logs").join("ext.log");
    let beacon = Beacon::new();
    let host = Arc::new(Host::start(&launcher, &log, beacon.wake()).unwrap());
    Setup {
        host,
        beacon,
        log,
        _dir: dir,
    }
}

impl Setup {
    fn ready(&self) {
        self.beacon.wait_for("Ready", LONG, || {
            matches!(self.host.status(), Status::Ready | Status::Busy { .. })
        });
    }
    fn events(&self, n: usize) -> Vec<Event> {
        let mut all = Vec::new();
        self.beacon.wait_for("events", LONG, || {
            all.extend(self.host.drain_events());
            all.len() >= n
        });
        all
    }
    fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn job(tool: &str, settings: serde_json::Value, columns: Vec<ColumnData>, p: Purpose) -> Job {
    Job {
        tool: tool.into(),
        settings,
        columns,
        purpose: p,
    }
}

fn col(slot: u32, version: u64, values: Vec<f64>) -> ColumnData {
    ColumnData {
        slot,
        source: ColumnSource::Column(NodeId::from_raw(u64::from(slot))),
        epoch: 1,
        version,
        values: Arc::new(values),
    }
}

/// True if the process is gone (or only a zombie waiting to be reaped).
fn process_gone(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat
            .rsplit(')')
            .next()
            .map(|rest| rest.trim_start().starts_with('Z'))
            .unwrap_or(false),
    }
}

fn wait_gone(beacon: &Beacon, pid: u32, limit: Duration) {
    beacon.wait_for("the process to be gone", limit, || process_gone(pid));
}

#[test]
fn the_echo_tool_returns_the_columns_bit_for_bit() {
    let s = start("echo");
    s.ready();
    assert!(s.host.tools().contains(&"echo".to_string()));
    let tricky = vec![
        f64::NAN,
        -0.0,
        f64::from_bits(0x0A0D_1A00_0A0D_1A00), // bytes 0x1A and 0x0D 0x0A
        f64::INFINITY,
        1.5,
    ];
    let id = s
        .host
        .post(job(
            "echo",
            json!({"width": 3}),
            vec![col(1, 1, tricky.clone()), col(2, 1, vec![7.0])],
            Purpose::Commit,
        ))
        .unwrap();
    let events = s.events(1);
    let Event::Finished {
        request_id,
        purpose,
        outputs,
        notes,
        ..
    } = &events[0]
    else {
        panic!("{events:?}")
    };
    assert_eq!((*request_id, *purpose), (id, Purpose::Commit));
    assert_eq!(outputs.len(), 2);
    for (a, b) in outputs[0].values.iter().zip(&tricky) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
    assert_eq!(outputs[1].values, vec![7.0]);
    assert_eq!(notes.as_ref().unwrap()["width"], json!(3));
    assert_eq!(s.host.status(), Status::Ready);
}

#[test]
fn a_column_sent_once_serves_the_next_run() {
    let s = start("echo");
    s.ready();
    let data = col(1, 1, vec![1.0, 2.0]);
    s.host
        .post(job(
            "double",
            json!({}),
            vec![data.clone()],
            Purpose::Commit,
        ))
        .unwrap();
    s.events(1);
    s.host
        .post(job("double", json!({}), vec![data], Purpose::Commit))
        .unwrap();
    let events = s.events(1);
    assert!(
        matches!(&events[0], Event::Finished { outputs, .. } if outputs[0].values == vec![2.0, 4.0])
    );
}

#[test]
fn a_tool_error_is_an_event_and_the_process_lives() {
    let s = start("echo");
    s.ready();
    s.host
        .post(job("fail", json!({}), vec![], Purpose::Commit))
        .unwrap();
    s.host
        .post(job("echo", json!({}), vec![], Purpose::Commit))
        .unwrap();
    let events = s.events(2);
    assert!(matches!(&events[0], Event::Failed { kind, .. } if kind == "tool_error"));
    assert!(matches!(&events[1], Event::Finished { .. }));
    s.host
        .post(job("nothing", json!({}), vec![], Purpose::Commit))
        .unwrap();
    assert!(matches!(&s.events(1)[0], Event::Failed { kind, .. } if kind == "unknown_tool"));
    s.host
        .post(job("panic", json!({}), vec![], Purpose::Commit))
        .unwrap();
    assert!(matches!(&s.events(1)[0], Event::Failed { kind, .. } if kind == "panic"));
    assert_eq!(s.host.status(), Status::Ready);
}

#[test]
fn what_the_child_prints_goes_to_the_log_and_the_channel_stays_intact() {
    let s = start("echo");
    s.ready();
    s.host
        .post(job("print", json!({}), vec![], Purpose::Commit))
        .unwrap();
    let events = s.events(1);
    assert!(
        matches!(&events[0], Event::Finished { outputs, .. } if outputs[0].values == vec![1.0])
    );
    s.beacon.wait_for("the log text", LONG, || {
        let text = s.log_text();
        text.contains("stdout-line-from-println") && text.contains("stdout-text-from-fd1")
    });
    assert!(s.log_text().contains("stderr-line"));
    // And the channel still works afterwards.
    s.host
        .post(job("echo", json!({}), vec![], Purpose::Commit))
        .unwrap();
    assert!(matches!(&s.events(1)[0], Event::Finished { .. }));
}

#[test]
fn a_crash_is_reported_within_two_seconds_and_wakes_the_ui() {
    let s = start("crash");
    s.ready();
    let before = s.beacon.count.load(Ordering::SeqCst);
    s.host
        .post(job("echo", json!({}), vec![], Purpose::Commit))
        .unwrap();
    let t = Instant::now();
    s.beacon.wait_for("Crashed", LONG, || {
        matches!(s.host.status(), Status::Crashed(_))
    });
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "took {:?}",
        t.elapsed()
    );
    assert!(s.beacon.count.load(Ordering::SeqCst) > before);
    assert!(s.host.has_exited());
    // The host is alive: it refuses new work cleanly and `stop` is harmless.
    assert!(s
        .host
        .post(job("echo", json!({}), vec![], Purpose::Commit))
        .is_err());
    s.host.stop();
    assert!(matches!(s.host.status(), Status::Crashed(_)));
}

#[test]
fn a_crash_clears_the_pending_jobs() {
    let s = start("crash");
    s.ready();
    for _ in 0..3 {
        let _ = s.host.post(job("echo", json!({}), vec![], Purpose::Commit));
    }
    s.beacon.wait_for("Crashed", LONG, || {
        matches!(s.host.status(), Status::Crashed(_))
    });
    assert_eq!(s.host.pending(), 0);
}

#[test]
fn stop_kills_a_child_that_does_not_answer_within_a_second() {
    let s = start("hang");
    s.ready();
    s.host
        .post(job("echo", json!({}), vec![], Purpose::Commit))
        .unwrap();
    let t = Instant::now();
    s.host.stop();
    assert!(
        t.elapsed() < Duration::from_secs(1),
        "took {:?}",
        t.elapsed()
    );
    assert!(s.host.has_exited());
    assert_eq!(s.host.status(), Status::Stopped);
    assert!(process_gone(s.host.pid()));
}

#[test]
fn stop_drops_a_pending_commit() {
    let s = start("hang");
    s.ready();
    for _ in 0..3 {
        s.host
            .post(job("echo", json!({}), vec![], Purpose::Commit))
            .unwrap();
    }
    s.host.stop();
    assert_eq!(s.host.pending(), 0);
    assert!(s.host.drain_events().is_empty());
}

#[test]
fn post_never_blocks_on_a_full_pipe() {
    let s = start("hang");
    s.ready();
    // 4 MiB per job: far more than a pipe holds, the writer thread blocks.
    let big = Arc::new(vec![0.5; 512 * 1024]);
    let (tx, rx) = std::sync::mpsc::channel();
    // Posting happens on its own thread: if `post` ever blocks, the test fails
    // on the timeout below instead of hanging.
    let poster = std::thread::spawn({
        let host = Arc::clone(&s.host);
        let beacon = Arc::clone(&s.beacon);
        move || {
            for version in 0..60u64 {
                let data = ColumnData {
                    slot: 1,
                    source: ColumnSource::Column(NodeId::from_raw(1)),
                    epoch: 1,
                    version,
                    values: Arc::clone(&big),
                };
                let t = Instant::now();
                let posted = host.post(job("echo", json!({}), vec![data], Purpose::Commit));
                let _ = tx.send((posted.is_ok(), t.elapsed()));
                if version == 0 {
                    // The writer has taken the first job and is stuck writing it.
                    beacon.wait_for("Busy", LONG, || {
                        matches!(host.status(), Status::Busy { .. })
                    });
                }
                std::thread::yield_now();
            }
        }
    });
    let mut slowest = Duration::ZERO;
    for _ in 0..60 {
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok((ok, took)) => {
                assert!(ok);
                slowest = slowest.max(took);
            }
            // No `stop` here: if `post` blocked, the host is stuck too.
            Err(_) => panic!("`post` blocked"),
        }
    }
    s.host.stop();
    poster.join().unwrap();
    assert!(
        slowest < Duration::from_millis(10),
        "slowest post {slowest:?}"
    );
}

#[test]
fn previews_pending_while_busy_leave_as_one_with_the_last_settings() {
    let s = start("echo");
    s.ready();
    s.host
        .post(job("sleep", json!({"ms": 300}), vec![], Purpose::Commit))
        .unwrap();
    s.beacon.wait_for("Busy", LONG, || {
        matches!(s.host.status(), Status::Busy { .. })
    });
    assert!(s.host.busy_since().is_some());
    for i in 0..100 {
        s.host
            .post(job("echo", json!({"i": i}), vec![], Purpose::Preview))
            .unwrap();
    }
    s.host
        .post(job("echo", json!({"i": "commit"}), vec![], Purpose::Commit))
        .unwrap();
    // sleep, then the commit, then the one surviving preview.
    let events = s.events(3);
    let notes: Vec<_> = events
        .iter()
        .map(|e| match e {
            Event::Finished { notes, .. } => notes.as_ref().and_then(|n| n.get("i").cloned()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(notes, vec![None, Some(json!("commit")), Some(json!(99))]);
    assert!(s.host.drain_events().is_empty());
}

#[test]
fn a_missing_program_is_a_typed_error() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("a.log");
    let err = Host::start(
        &Launcher::new(dir.path().join("does-not-exist")),
        &log,
        Arc::new(|| {}),
    )
    .unwrap_err();
    assert!(matches!(err, LaunchError::Spawn { .. }));
    assert!(err.to_string().contains("does-not-exist"));
}

#[test]
fn a_child_that_writes_an_oversized_frame_is_killed_with_a_protocol_error() {
    let s = start("oversized");
    s.beacon.wait_for("Crashed", LONG, || {
        matches!(s.host.status(), Status::Crashed(_))
    });
    let Status::Crashed(reason) = s.host.status() else {
        unreachable!()
    };
    assert!(reason.contains("protocol error"), "{reason}");
    assert!(s.host.has_exited());
}

#[test]
fn a_child_of_another_protocol_is_refused() {
    let s = start("wrong-version");
    s.beacon.wait_for("Crashed", LONG, || {
        matches!(s.host.status(), Status::Crashed(_))
    });
    let Status::Crashed(reason) = s.host.status() else {
        unreachable!()
    };
    assert!(reason.contains("protocol version"), "{reason}");
    assert!(s.host.has_exited());
}

#[test]
fn the_log_is_emptied_at_each_start() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("x").join("e.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "old text").unwrap();
    let host = Host::start(&fake("echo"), &log, Arc::new(|| {})).unwrap();
    assert!(!std::fs::read_to_string(&log).unwrap().contains("old text"));
    drop(host);
}

/// Starts the child without a host and speaks the protocol by hand, to test
/// what happens when the *host* disappears.
fn raw_child(mode: &str) -> (launch::Channel, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("raw.log");
    let mut channel = launch::start(&fake(mode), &log).unwrap();
    write_message(
        &mut channel.stdin,
        &HostMessage::Hello { protocol: PROTOCOL },
        &[],
    )
    .unwrap();
    // The child's hello.
    read_frame(&mut channel.stdout).unwrap();
    // Keep the log directory alive for the process lifetime (leak on purpose).
    std::mem::forget(dir);
    (channel, log)
}

#[test]
fn a_child_stuck_in_a_loop_exits_when_the_host_vanishes() {
    let beacon = Beacon::new();
    let (mut channel, log) = raw_child("echo");
    let pid = channel.child.id();
    write_message(
        &mut channel.stdin,
        &HostMessage::Run {
            request_id: 1,
            tool: "spin".into(),
            settings: json!({}),
            slots: vec![],
            purpose: Purpose::Commit,
        },
        &[],
    )
    .unwrap();
    channel.stdin.flush().unwrap();
    // Wait until the child is inside the tool (it says so in its log), then
    // vanish without a word: the host closes its end, as when it dies.
    beacon.wait_for("the tool to spin", LONG, || {
        std::fs::read_to_string(&log).is_ok_and(|t| t.contains("spinning"))
    });
    let launch::Channel {
        mut child,
        stdin,
        stdout,
    } = channel;
    drop(stdin);
    wait_gone(&beacon, pid, Duration::from_secs(10));
    let status = child.wait().unwrap();
    assert!(status.success(), "{status:?}");
    drop(stdout);
}

#[test]
fn a_declared_description_reaches_the_host_parsed() {
    let ui = json!({"version": 1, "title": "Scale",
        "inputs": [{"id": "y", "label": "Curve"}],
        "widgets": [{"type": "slider", "id": "k", "label": "K", "min": 0, "max": 2, "default": 1}]});
    let s = start_with(fake("describe").arg(ui.to_string()));
    s.ready();
    let description = s.host.ui().expect("declared").expect("valid");
    assert_eq!(description.title, "Scale");
    assert_eq!(description.inputs[0].id, "y");
    assert_eq!(description.widgets.len(), 1);
}

#[test]
fn an_extension_without_a_panel_has_no_description() {
    let s = start("echo");
    s.ready();
    assert!(s.host.ui().is_none());
}

#[test]
fn a_broken_description_is_a_typed_error_and_the_process_lives() {
    let ui = json!({"version": 1, "widgets": [{"type": "knob"}]});
    let s = start_with(fake("describe").arg(ui.to_string()));
    s.ready();
    assert_eq!(
        s.host.ui(),
        Some(Err(DescribeError::UnknownWidget {
            kind: "knob".into(),
            index: 0
        }))
    );
    // Still serving.
    s.host
        .post(job(
            "double",
            json!({}),
            vec![col(1, 1, vec![1.0])],
            Purpose::Commit,
        ))
        .unwrap();
    assert!(matches!(&s.events(1)[0], Event::Finished { .. }));
    assert_eq!(s.host.status(), Status::Ready);
}

#[test]
fn replaces_and_rescale_of_a_result_reach_the_host() {
    let s = start("echo");
    s.ready();
    s.host
        .post(job(
            "replace",
            json!({"rescale": true}),
            vec![col(1, 1, vec![1.0, 2.0])],
            Purpose::Commit,
        ))
        .unwrap();
    s.host
        .post(job(
            "replace",
            json!({}),
            vec![col(1, 1, vec![1.0, 2.0])],
            Purpose::Commit,
        ))
        .unwrap();
    let events = s.events(2);
    let Event::Finished {
        outputs, rescale, ..
    } = &events[0]
    else {
        panic!("{events:?}")
    };
    assert_eq!(outputs[0].name, "y2");
    assert_eq!(outputs[0].replaces.as_deref(), Some("y"));
    assert!(*rescale);
    assert!(matches!(&events[1], Event::Finished { rescale: false, .. }));
}
