//! `stokesforge-app --extension-host <file>` (#616) against a real process.
//!
//! The host side is `stokesforge_extensions::host::Host`; the child is this
//! crate's own binary. Without the `python` feature the child must say it is
//! unsupported; with it, extensions really run in an embedded interpreter
//! (run these through `scripts/python-test.sh`).
//!
//! Timeouts are generous and nothing waits on a fixed sleep: the machine runs
//! other builds, and a test must fail only when the behaviour is wrong.
#![cfg(unix)]
// The helpers below serve the `python` tests only.
#![cfg_attr(not(feature = "python"), allow(dead_code, unused_imports))]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::host::{ColumnData, Event, Host, Job, Status};
use stokesforge_extensions::launch::{log_path, Launcher};
use stokesforge_extensions::message::Purpose;

const LONG: Duration = Duration::from_secs(120);

/// A wake that counts and lets a test wait for a condition.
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
}

/// Starts the application in extension-host mode on `source`.
fn start(source: &str) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ext.py");
    std::fs::write(&file, source).unwrap();
    let log = log_path(&dir.path().join("logs"), &file);
    let beacon = Beacon::new();
    let launcher = Launcher::extension_host(env!("CARGO_BIN_EXE_stokesforge-app"), &file);
    let host = Host::start(&launcher, &log, beacon.wake()).unwrap();
    Setup {
        host,
        beacon,
        log,
        _dir: dir,
    }
}

fn job(tool: &str, values: &[f64]) -> Job {
    Job {
        tool: tool.into(),
        settings: json!({}),
        columns: vec![ColumnData {
            slot: 0,
            epoch: 1,
            version: 1,
            values: Arc::new(values.to_vec()),
        }],
        purpose: Purpose::Commit,
    }
}

/// Posts a job and waits for its answer.
fn answer(setup: &Setup, job: Job) -> Event {
    setup.host.post(job).unwrap();
    let mut events = Vec::new();
    setup.beacon.wait_for("an answer", || {
        events.extend(setup.host.drain_events());
        !events.is_empty()
    });
    events.remove(0)
}

fn log_text(log: &Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default()
}

#[cfg(not(feature = "python"))]
#[test]
fn a_build_without_python_answers_unsupported_and_does_not_hang() {
    let setup = start("print('never run')\n");
    match answer(&setup, job("anything", &[1.0])) {
        Event::Failed { kind, .. } => assert_eq!(kind, "unsupported"),
        other => panic!("expected unsupported, got {other:?}"),
    }
}

#[cfg(feature = "python")]
mod with_python {
    use super::*;
    use stokesforge_extensions::frame::write_message;
    use stokesforge_extensions::handshake::{expect_child_hello, PROTOCOL};
    use stokesforge_extensions::launch;
    use stokesforge_extensions::message::HostMessage;

    const TWICE: &str = "from stokesforge_extension import tool\n\
        @tool\n\
        def twice(settings, a):\n    return a * 2\n";

    #[test]
    fn a_tool_doubles_a_column() {
        let setup = start(TWICE);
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
                    button('go', 'Apply', rescale=True)])\n\
        @tool\n\
        def scale(settings, y):\n    \
            return Result({'y2': y * settings['k']}, notes=settings, replaces={'y2': 'y'}, rescale=True)\n";

    fn ready(setup: &Setup) {
        setup.beacon.wait_for("the hello", || {
            matches!(setup.host.status(), Status::Ready | Status::Busy { .. })
        });
    }

    #[test]
    fn a_declared_panel_reaches_the_host_and_a_result_carries_replaces_and_rescale() {
        let setup = start(PANEL);
        ready(&setup);
        let description = setup.host.ui().expect("declared").expect("valid");
        assert_eq!(description.title, "Scale");
        assert_eq!(description.inputs[0].id, "y");
        assert_eq!(description.widgets.len(), 4);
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
        let setup = start(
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
        let setup = start(TWICE);
        ready(&setup);
        assert!(setup.host.ui().is_none());
    }

    #[test]
    fn print_and_a_raw_write_to_descriptor_one_go_to_the_log_not_to_the_channel() {
        let setup = start(
            "import os\n\
             from stokesforge_extension import tool\n\
             @tool\n\
             def noisy(settings, a):\n    \
                 print('hello from print')\n    \
                 os.write(1, b'hello from fd 1\\n')\n    \
                 return a\n",
        );
        // The channel still works after the noise.
        match answer(&setup, job("noisy", &[1.0])) {
            Event::Finished { outputs, .. } => assert_eq!(outputs[0].values, vec![1.0]),
            other => panic!("expected a result, got {other:?}"),
        }
        let log = log_text(&setup.log);
        assert!(log.contains("hello from print"), "log: {log}");
        assert!(log.contains("hello from fd 1"), "log: {log}");
    }

    #[test]
    fn a_tool_that_never_returns_dies_with_its_host() {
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
        let launcher = Launcher::extension_host(env!("CARGO_BIN_EXE_stokesforge-app"), &file);
        let mut channel = launch::start(&launcher, &log).unwrap();
        expect_child_hello(&mut channel.stdout).unwrap();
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
        // The host goes away; the tool holds the interpreter lock for ever.
        let launch::Channel {
            mut child,
            stdin,
            stdout,
        } = channel;
        drop(stdin);
        drop(stdout);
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

    /// Waits for the process to be reported crashed and returns the sentence.
    fn crash_text(setup: &Setup) -> String {
        setup.beacon.wait_for("a crash", || {
            matches!(setup.host.status(), Status::Crashed(_))
        });
        match setup.host.status() {
            Status::Crashed(text) => text,
            other => panic!("expected a crash, got {other:?}"),
        }
    }

    #[test]
    fn a_file_that_fails_to_import_is_a_typed_error_with_its_traceback_in_the_log() {
        let setup = start("raise RuntimeError('broken at import')\n");
        let text = crash_text(&setup);
        assert!(text.contains("import_error"), "status: {text}");
        let log = log_text(&setup.log);
        assert!(log.contains("Traceback"), "log: {log}");
        assert!(log.contains("broken at import"), "log: {log}");
    }

    #[test]
    fn importing_pyst_is_refused() {
        let setup = start("import pyst\n");
        let text = crash_text(&setup);
        assert!(text.contains("ModuleNotFoundError"), "status: {text}");
    }

    #[test]
    fn a_column_is_read_only() {
        let setup = start(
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
        // The process lives on: a failing tool is not a crash.
        assert_eq!(setup.host.status(), Status::Ready);
    }

    #[test]
    fn named_outputs_and_notes_come_back() {
        let setup = start(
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
}
