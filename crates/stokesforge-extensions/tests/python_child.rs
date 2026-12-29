//! The pure-Python child (#638) against the real host.
//!
//! The 11 cases of the former embedded child's tests, plus the child-side
//! cases of `process.rs` replayed against Python.
//! The interpreter comes from `STOKESFORGE_EXTENSION_PYTHON`, else from
//! `STOKESFORGE_PYTHON_HOME` (set by `scripts/python-env.sh`): a prefix with
//! numpy. Without either the tests print that they are skipped, so a plain
//! `cargo test --workspace` stays green; `scripts/python-test.sh` runs them.
//!
//! Timeouts are generous and nothing waits on a fixed sleep.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::frame::write_message;
use stokesforge_extensions::handshake::{expect_child_hello, PROTOCOL};
use stokesforge_extensions::host::{ColumnData, Event, Host, Job, Status};
use stokesforge_extensions::launch::{self, log_path, Launcher};
use stokesforge_extensions::message::{HostMessage, Purpose};
use stokesforge_extensions::python::{install, PythonChild};
use stokesforge_id::NodeId;

const LONG: Duration = Duration::from_secs(120);

/// The interpreter of the tests, or `None` (the test is then skipped).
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

/// Skips the test when there is no interpreter.
macro_rules! python_or_skip {
    () => {
        match python() {
            Some(python) => python,
            None => return,
        }
    };
}

/// Kills a process that is still running after `seconds`, unless dropped
/// first. The tests that talk to the child over the raw channel block on a
/// pipe read; without this a broken child (a mutant: no watcher thread, no
/// descriptor shuffle...) would make the test hang instead of fail.
struct Watchdog {
    cancel: Option<std::sync::mpsc::Sender<()>>,
    fired: Arc<std::sync::atomic::AtomicBool>,
}

impl Watchdog {
    fn new(pid: u32, seconds: u64) -> Watchdog {
        let (cancel, cancelled) = std::sync::mpsc::channel::<()>();
        let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&fired);
        std::thread::spawn(move || {
            if cancelled
                .recv_timeout(Duration::from_secs(seconds))
                .is_err_and(|e| e == std::sync::mpsc::RecvTimeoutError::Timeout)
            {
                flag.store(true, Ordering::SeqCst);
                let pid = pid.to_string();
                let _ = if cfg!(windows) {
                    std::process::Command::new("taskkill")
                        .args(["/F", "/PID", &pid])
                        .output()
                } else {
                    std::process::Command::new("kill")
                        .args(["-9", &pid])
                        .output()
                };
            }
        });
        Watchdog {
            cancel: Some(cancel),
            fired,
        }
    }

    /// Panics if the watchdog had to kill the process.
    fn assert_quiet(&self, what: &str) {
        assert!(
            !self.fired.load(Ordering::SeqCst),
            "timed out: {what} (the child was killed by the watchdog)"
        );
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.cancel.take();
    }
}

/// How long a raw-channel step may take before the child is killed.
const RAW_LIMIT: u64 = 20;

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

    fn wait_for(&self, what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + LONG;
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
    host: Host,
    beacon: Arc<Beacon>,
    log: PathBuf,
    _dir: tempfile::TempDir,
    _child: PythonChild,
}

fn runtime_child(dir: &Path) -> PythonChild {
    install(&dir.join("runtime")).unwrap()
}

/// Starts the Python child on `source`.
fn start(python: &Path, source: &str) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ext.py");
    std::fs::write(&file, source).unwrap();
    let log = log_path(&dir.path().join("logs"), &file);
    let beacon = Beacon::new();
    let child = runtime_child(dir.path());
    let launcher = Launcher::python_child(python, &child, &file);
    let host = Host::start(&launcher, &log, beacon.wake()).unwrap();
    Setup {
        host,
        beacon,
        log,
        _dir: dir,
        _child: child,
    }
}

fn col(slot: u32, values: &[f64]) -> ColumnData {
    ColumnData {
        slot,
        source: NodeId::from_raw(u64::from(slot)),
        epoch: 1,
        version: 1,
        values: Arc::new(values.to_vec()),
    }
}

fn job(tool: &str, values: &[f64]) -> Job {
    Job {
        tool: tool.into(),
        settings: json!({}),
        columns: vec![col(0, values)],
        purpose: Purpose::Commit,
    }
}

fn answer(setup: &Setup, job: Job) -> Event {
    setup.host.post(job).unwrap();
    let mut events = Vec::new();
    setup.beacon.wait_for("an answer", || {
        events.extend(setup.host.drain_events());
        !events.is_empty()
    });
    events.remove(0)
}

fn ready(setup: &Setup) {
    setup.beacon.wait_for("the hello", || {
        matches!(setup.host.status(), Status::Ready | Status::Busy { .. })
    });
}

fn log_text(log: &Path) -> String {
    // Lossy: the log holds raw bytes of the noise tests.
    String::from_utf8_lossy(&std::fs::read(log).unwrap_or_default()).into_owned()
}

fn crash_text(setup: &Setup) -> String {
    setup.beacon.wait_for("a crash", || {
        matches!(setup.host.status(), Status::Crashed(_))
    });
    match setup.host.status() {
        Status::Crashed(text) => text,
        other => panic!("expected a crash, got {other:?}"),
    }
}

const TWICE: &str = "from stokesforge_extension import tool\n\
    @tool\n\
    def twice(settings, a):\n    return a * 2\n";

#[test]
fn a_tool_doubles_a_column() {
    let python = python_or_skip!();
    let setup = start(&python, TWICE);
    match answer(&setup, job("twice", &[1.0, 2.5, f64::NAN])) {
        Event::Finished { outputs, .. } => {
            assert_eq!(outputs.len(), 1);
            assert_eq!(outputs[0].name, "result");
            assert_eq!(outputs[0].values[..2], [2.0, 5.0]);
            assert!(outputs[0].values[2].is_nan());
        }
        other => panic!("expected a result, got {other:?}"),
    }
    assert_eq!(setup.host.tools(), vec!["twice".to_string()]);
}

const PANEL: &str = "from stokesforge_extension import tool, ui, slider, choice, button, text, Result\n\
    ui(title='Scale', inputs=[('y', 'Curve')],\n\
       widgets=[slider('k', 'Factor', min=0, max=4, step=0.5, default=2),\n\
                choice('mode', 'Mode', ['a', 'b'], default='b'),\n\
                text('Scales the curve.'),\n\
                button('go', 'Apply', rescale=True)], keep_results=False,\n\
       transpose_rows=True)\n\
    @tool\n\
    def scale(settings, y):\n    \
        return Result({'y2': y * settings['k']}, notes=settings, replaces={'y2': 'y'}, rescale=True)\n";

#[test]
fn a_declared_panel_reaches_the_host_and_a_result_carries_replaces_and_rescale() {
    let python = python_or_skip!();
    let setup = start(&python, PANEL);
    ready(&setup);
    let description = setup.host.ui().expect("declared").expect("valid");
    assert_eq!(description.title, "Scale");
    assert_eq!(description.inputs[0].id, "y");
    assert_eq!(description.widgets.len(), 4);
    assert!(!description.keep_results, "the keyword of `ui` travels");
    assert!(description.transpose_rows, "this one too");
    let mut run = job("scale", &[1.0, 2.0]);
    run.settings = description.default_settings().into();
    match answer(&setup, run) {
        Event::Finished {
            outputs,
            notes,
            rescale,
            ..
        } => {
            assert_eq!(outputs[0].values, vec![2.0, 4.0]);
            assert_eq!(outputs[0].replaces.as_deref(), Some("y"));
            assert!(rescale);
            assert_eq!(notes.expect("notes")["mode"], json!("b"));
        }
        other => panic!("expected a result, got {other:?}"),
    }
}

#[test]
fn a_broken_panel_is_a_typed_error_and_the_process_lives() {
    let python = python_or_skip!();
    let setup = start(
        &python,
        "from stokesforge_extension import tool, ui, slider\n\
         ui(widgets=[slider('k', 'K', min=3, max=1, default=2)])\n\
         @tool\n\
         def twice(settings, a):\n    return a * 2\n",
    );
    ready(&setup);
    assert!(matches!(
        setup.host.ui(),
        Some(Err(
            stokesforge_extensions::ui::DescribeError::Invalid { .. }
        ))
    ));
    match answer(&setup, job("twice", &[1.0])) {
        Event::Finished { outputs, .. } => assert_eq!(outputs[0].values, vec![2.0]),
        other => panic!("expected a result, got {other:?}"),
    }
    assert_eq!(setup.host.status(), Status::Ready);
}

#[test]
fn a_file_without_a_panel_declares_none() {
    let python = python_or_skip!();
    let setup = start(&python, TWICE);
    ready(&setup);
    assert!(setup.host.ui().is_none());
}

#[test]
fn print_and_a_raw_write_to_descriptor_one_go_to_the_log_not_to_the_channel() {
    let python = python_or_skip!();
    let setup = start(
        &python,
        "import os\n\
         from stokesforge_extension import tool\n\
         @tool\n\
         def noisy(settings, a):\n    \
             print('hello from print')\n    \
             os.write(1, b'hello from fd 1\\n')\n    \
             return a\n",
    );
    match answer(&setup, job("noisy", &[1.0])) {
        Event::Finished { outputs, .. } => assert_eq!(outputs[0].values, vec![1.0]),
        other => panic!("expected a result, got {other:?}"),
    }
    let log = log_text(&setup.log);
    assert!(log.contains("hello from print"), "log: {log}");
    assert!(log.contains("hello from fd 1"), "log: {log}");
}

/// A top-level `print` and a raw write that looks like a frame prefix, both
/// **before** the hello: the fd shuffle must already be done.
#[test]
fn noise_at_the_top_of_the_file_cannot_corrupt_the_hello() {
    let python = python_or_skip!();
    let setup = start(
        &python,
        "import os\n\
         print('top-level print')\n\
         os.write(1, b'\\0\\0\\0\\xff top-level raw write\\n')\n\
         from stokesforge_extension import tool\n\
         @tool\n\
         def twice(settings, a):\n    return a * 2\n",
    );
    ready(&setup);
    match answer(&setup, job("twice", &[4.0])) {
        Event::Finished { outputs, .. } => assert_eq!(outputs[0].values, vec![8.0]),
        other => panic!("expected a result, got {other:?}"),
    }
    let log = log_text(&setup.log);
    assert!(log.contains("top-level print"), "log: {log}");
    assert!(log.contains("top-level raw write"), "log: {log}");
}

#[test]
fn a_tool_that_never_returns_dies_with_its_host() {
    let python = python_or_skip!();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("spin.py");
    std::fs::write(
        &file,
        "from stokesforge_extension import tool\n\
         @tool\n\
         def spin(settings):\n    print('spinning', flush=True)\n    while True:\n        pass\n",
    )
    .unwrap();
    let log = log_path(&dir.path().join("logs"), &file);
    let child = runtime_child(dir.path());
    let launcher = Launcher::python_child(&python, &child, &file);
    let mut channel = launch::start(&launcher, &log).unwrap();
    let watchdog = Watchdog::new(channel.child.id(), RAW_LIMIT);
    let hello = expect_child_hello(&mut channel.stdout);
    watchdog.assert_quiet("the hello of the child");
    hello.unwrap();
    write_message(
        &mut channel.stdin,
        &HostMessage::Hello { protocol: PROTOCOL },
        &[],
    )
    .unwrap();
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
    let deadline = Instant::now() + LONG;
    while !log_text(&log).contains("spinning") {
        assert!(Instant::now() < deadline, "the tool never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let launch::Channel {
        mut child,
        stdin,
        stdout,
    } = channel;
    drop(stdin);
    drop(stdout);
    drop(watchdog);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the extension process outlived its host");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_file_that_fails_to_import_is_a_typed_error_with_its_traceback_in_the_log() {
    let python = python_or_skip!();
    let setup = start(&python, "raise RuntimeError('broken at import')\n");
    let text = crash_text(&setup);
    assert!(text.contains("import_error"), "status: {text}");
    let log = log_text(&setup.log);
    assert!(log.contains("Traceback"), "log: {log}");
    assert!(log.contains("broken at import"), "log: {log}");
}

#[test]
fn importing_pyst_is_refused() {
    let python = python_or_skip!();
    let setup = start(&python, "import pyst\n");
    let text = crash_text(&setup);
    assert!(text.contains("ModuleNotFoundError"), "status: {text}");
}

#[test]
fn a_column_is_read_only() {
    let python = python_or_skip!();
    let setup = start(
        &python,
        "from stokesforge_extension import tool\n\
         @tool\n\
         def poke(settings, a):\n    a[0] = 1.0\n    return a\n",
    );
    match answer(&setup, job("poke", &[5.0, 6.0])) {
        Event::Failed { kind, message, .. } => {
            assert_eq!(kind, "tool_error");
            assert!(message.contains("ValueError"), "message: {message}");
        }
        other => panic!("expected a tool error, got {other:?}"),
    }
    assert_eq!(setup.host.status(), Status::Ready);
}

#[test]
fn named_outputs_and_notes_come_back() {
    let python = python_or_skip!();
    let setup = start(
        &python,
        "from stokesforge_extension import tool, Result\n\
         @tool\n\
         def split(settings, a):\n    \
             return Result({'low': a - 1, 'high': a + 1}, notes={'k': settings['k']})\n",
    );
    let mut request = job("split", &[10.0]);
    request.settings = json!({"k": 3});
    match answer(&setup, request) {
        Event::Finished { outputs, notes, .. } => {
            let names: Vec<_> = outputs.iter().map(|o| o.name.as_str()).collect();
            assert_eq!(names, ["low", "high"]);
            assert_eq!(outputs[1].values, vec![11.0]);
            assert_eq!(notes.unwrap()["k"], json!(3));
        }
        other => panic!("expected a result, got {other:?}"),
    }
}

// The child-side cases of `process.rs`, against Python.

const ECHO: &str = "from stokesforge_extension import tool\n\
    @tool\n\
    def echo(settings, a, b):\n    return {'out0': a, 'out1': b}\n\
    @tool\n\
    def double(settings, a):\n    return a * 2\n\
    @tool\n\
    def fail(settings, a):\n    raise RuntimeError('failed on purpose')\n";

#[test]
fn the_echo_tool_returns_the_columns_bit_for_bit() {
    let python = python_or_skip!();
    let setup = start(&python, ECHO);
    ready(&setup);
    let tricky = vec![
        f64::NAN,
        -0.0,
        f64::from_bits(0x0A0D_1A00_0A0D_1A00), // bytes 0x1A and 0x0D 0x0A
        f64::INFINITY,
        1.5,
        f64::from_bits(0x7FF8_0000_0000_0001), // a NaN with a payload
    ];
    let request = Job {
        tool: "echo".into(),
        settings: json!({}),
        columns: vec![col(1, &tricky), col(2, &[7.0])],
        purpose: Purpose::Commit,
    };
    match answer(&setup, request) {
        Event::Finished { outputs, .. } => {
            assert_eq!(outputs.len(), 2);
            for (a, b) in outputs[0].values.iter().zip(&tricky) {
                assert_eq!(a.to_bits(), b.to_bits());
            }
            assert_eq!(outputs[1].values, vec![7.0]);
        }
        other => panic!("expected a result, got {other:?}"),
    }
}

#[test]
fn a_column_sent_once_serves_the_next_run() {
    let python = python_or_skip!();
    let setup = start(&python, ECHO);
    ready(&setup);
    for _ in 0..2 {
        match answer(&setup, job("double", &[1.0, 2.0])) {
            Event::Finished { outputs, .. } => assert_eq!(outputs[0].values, vec![2.0, 4.0]),
            other => panic!("expected a result, got {other:?}"),
        }
    }
}

#[test]
fn a_tool_error_and_an_unknown_tool_are_events_and_the_process_lives() {
    let python = python_or_skip!();
    let setup = start(&python, ECHO);
    ready(&setup);
    match answer(&setup, job("fail", &[1.0])) {
        Event::Failed { kind, message, .. } => {
            assert_eq!(kind, "tool_error");
            assert!(message.contains("failed on purpose"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        answer(&setup, job("nothing", &[1.0])),
        Event::Failed { kind, .. } if kind == "tool_error"
    ));
    assert!(matches!(
        answer(&setup, job("double", &[1.0])),
        Event::Finished { .. }
    ));
    assert_eq!(setup.host.status(), Status::Ready);
}

/// A script that speaks the protocol by hand through `_protocol.py`, run by
/// the same interpreter, to test how the host treats a misbehaving child.
fn rogue(python: &Path, body: &str) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let child = runtime_child(dir.path());
    let package_parent = child
        .script()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf();
    let script = dir.path().join("rogue.py");
    std::fs::write(
        &script,
        format!(
            "import struct, sys, time\n\
             sys.path.insert(0, {package_parent:?})\n\
             from stokesforge_extension import _protocol as p\n\
             out = sys.stdout.buffer\n\
             {body}\n"
        ),
    )
    .unwrap();
    let log = dir.path().join("logs").join("rogue.log");
    let beacon = Beacon::new();
    let launcher = Launcher::new(python)
        .arg("-I")
        .arg("-B")
        .arg(script.as_os_str());
    let host = Host::start(&launcher, &log, beacon.wake()).unwrap();
    Setup {
        host,
        beacon,
        log,
        _dir: dir,
        _child: child,
    }
}

#[test]
fn a_child_that_writes_an_oversized_frame_is_killed_with_a_protocol_error() {
    let python = python_or_skip!();
    let setup = rogue(
        &python,
        "p.write_frame(out, p.child_hello(['x']))\n\
         out.write(struct.pack('<II', 0xFFFFFFFF, 0)); out.flush()\n\
         time.sleep(3600)",
    );
    let text = crash_text(&setup);
    assert!(text.contains("protocol error"), "{text}");
    assert!(setup.host.has_exited());
}

#[test]
fn a_child_of_another_protocol_is_refused() {
    let python = python_or_skip!();
    let setup = rogue(
        &python,
        "p.write_frame(out, {'type': 'hello', 'protocol': 2, 'tools': []})\n\
         time.sleep(3600)",
    );
    let text = crash_text(&setup);
    assert!(text.contains("protocol version"), "{text}");
    assert!(setup.host.has_exited());
}

/// The other direction: the host speaks wrongly, the Python child must leave.
fn child_exit_after(python: &Path, raw: &[u8]) -> i32 {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ext.py");
    std::fs::write(&file, TWICE).unwrap();
    let child = runtime_child(dir.path());
    let launcher = Launcher::python_child(python, &child, &file);
    let mut channel = launch::start(&launcher, &dir.path().join("l.log")).unwrap();
    let watchdog = Watchdog::new(channel.child.id(), RAW_LIMIT);
    let hello = expect_child_hello(&mut channel.stdout);
    watchdog.assert_quiet("the hello of the child");
    hello.unwrap();
    write_message(
        &mut channel.stdin,
        &HostMessage::Hello { protocol: PROTOCOL },
        &[],
    )
    .unwrap();
    channel.stdin.write_all(raw).unwrap();
    channel.stdin.flush().unwrap();
    let status = channel.child.wait().unwrap();
    watchdog.assert_quiet("the child never left after a malformed frame");
    status.code().unwrap_or(-1)
}

fn raw_frame(header: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(header.as_bytes());
    bytes
}

#[test]
fn a_header_with_a_non_finite_number_ends_the_child() {
    let python = python_or_skip!();
    let frame = raw_frame(
        r#"{"type":"run","request_id":1,"tool":"twice","settings":{"a":NaN},"slots":[],"purpose":"commit"}"#,
    );
    assert_eq!(child_exit_after(&python, &frame), 2);
}

#[test]
fn an_oversized_host_frame_ends_the_child() {
    let python = python_or_skip!();
    let mut prefix = Vec::new();
    prefix.extend_from_slice(&u32::MAX.to_le_bytes());
    prefix.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(child_exit_after(&python, &prefix), 2);
}

#[test]
fn a_host_of_another_protocol_is_refused_by_the_child() {
    let python = python_or_skip!();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ext.py");
    std::fs::write(&file, TWICE).unwrap();
    let child = runtime_child(dir.path());
    let launcher = Launcher::python_child(&python, &child, &file);
    let mut channel = launch::start(&launcher, &dir.path().join("l.log")).unwrap();
    let watchdog = Watchdog::new(channel.child.id(), RAW_LIMIT);
    let hello = expect_child_hello(&mut channel.stdout);
    watchdog.assert_quiet("the hello of the child");
    hello.unwrap();
    write_message(
        &mut channel.stdin,
        &HostMessage::Hello {
            protocol: PROTOCOL + 1,
        },
        &[],
    )
    .unwrap();
    let err = expect_child_hello(&mut channel.stdout);
    watchdog.assert_quiet("the refusal of the child");
    let err = err.unwrap_err();
    assert!(err.to_string().contains("protocol_mismatch"), "{err}");
    assert_eq!(channel.child.wait().unwrap().code(), Some(1));
}

#[test]
fn a_file_that_exits_at_import_is_an_import_error() {
    let python = python_or_skip!();
    let setup = start(&python, "raise SystemExit(3)\n");
    let text = crash_text(&setup);
    assert!(text.contains("import_error"), "status: {text}");
}
