//! T12 of #616: the round trip of an extension tool through the real child
//! process, measured. Costly, so `#[ignore]`d: run it with
//! `scripts/extension-bench.sh` (release mode, with the vendored Python as the
//! interpreter of the pure-Python child, #638).
//!
//! What is timed: from `Host::post` to the moment the result is decoded and
//! handed back (the wake plus `drain_events`), for a phase-like tool on 64 k
//! points of two input columns (numpy). The columns cross the pipe once: every
//! run but the first reuses what the child already holds. The stop threshold
//! of #616 is p95 <= 10 ms on a quiet machine; the machine's load is part of
//! the result, so say it when quoting a number.
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_core::NodeId;
use stokesforge_extensions::host::{ColumnData, ColumnSource, Event, Host, Job, Status};
use stokesforge_extensions::launch::{log_path, Launcher};
use stokesforge_extensions::message::Purpose;
use stokesforge_extensions::python::install;

const POINTS: usize = 64 * 1024;
const WARM_UP: usize = 20;
const MEASURED: usize = 1000;
const P95_LIMIT: Duration = Duration::from_millis(10);
const LONG: Duration = Duration::from_secs(120);

const PHASE: &str = "import numpy as np\n\
    from stokesforge_extension import tool\n\
    @tool\n\
    def phase(settings, x, y):\n    \
        return np.unwrap(np.arctan2(y, x)) + settings['offset']\n";

struct Beacon {
    count: AtomicUsize,
    gate: Mutex<()>,
    cv: Condvar,
}

impl Beacon {
    fn wake(me: &Arc<Self>) -> Arc<dyn Fn() + Send + Sync> {
        let me = Arc::clone(me);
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
            // Short, so that a wake that came just before the check costs little.
            let _ = self
                .cv
                .wait_timeout(guard, Duration::from_millis(1))
                .unwrap();
        }
    }
}

/// The interpreter of the bench (a prefix with numpy: `STOKESFORGE_EXTENSION_PYTHON`,
/// else `STOKESFORGE_PYTHON_HOME`, set by `scripts/python-env.sh`), or `None`:
/// the test then prints that it is skipped. A fixed interpreter, so this bench
/// needs neither uv nor the network.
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

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[index]
}

#[test]
#[ignore = "T12 bench of #616: run it with scripts/extension-bench.sh"]
fn a_phase_like_tool_answers_a_64k_point_run_within_the_stop_threshold() {
    let Some(python) = python() else { return };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("phase.py");
    std::fs::write(&file, PHASE).unwrap();
    let log = log_path(&dir.path().join("logs"), &file);
    let beacon = Arc::new(Beacon {
        count: AtomicUsize::new(0),
        gate: Mutex::new(()),
        cv: Condvar::new(),
    });
    let child = install(&dir.path().join("runtime")).unwrap();
    let launcher = Launcher::python_child(&python, &child, &file);
    let host = Host::start(&launcher, &log, Beacon::wake(&beacon)).unwrap();

    let column = |slot: u32, phase: f64| ColumnData {
        slot,
        source: ColumnSource::Column(NodeId::from_raw(u64::from(slot))),
        epoch: 1,
        version: 1,
        values: Arc::new(
            (0..POINTS)
                .map(|i| ((i as f64) * 0.001 + phase).cos())
                .collect(),
        ),
    };
    let columns = vec![column(0, 0.0), column(1, 0.5)];
    // The same shared columns at every run: the host sends them once.
    let run = |offset: f64| -> Duration {
        let started = Instant::now();
        host.post(Job {
            tool: "phase".into(),
            settings: json!({ "offset": offset }),
            columns: columns.clone(),
            purpose: Purpose::Preview,
        })
        .unwrap();
        let mut finished = None;
        beacon.wait_for("a result", || {
            for event in host.drain_events() {
                finished = Some(event);
            }
            finished.is_some()
        });
        let elapsed = started.elapsed();
        match finished {
            Some(Event::Finished { outputs, .. }) => {
                assert_eq!(outputs[0].values.len(), POINTS, "the values are decoded");
            }
            other => panic!("expected a result, got {other:?}"),
        }
        elapsed
    };

    // The start (interpreter, numpy) is not what this measures.
    beacon.wait_for("the process to be ready", || host.status() == Status::Ready);
    let first_send = run(0.0);
    for i in 1..WARM_UP {
        run(i as f64);
    }
    let mut times: Vec<Duration> = (0..MEASURED).map(|i| run(i as f64 * 0.01)).collect();
    times.sort();
    let (p50, p95, p99) = (
        percentile(&times, 0.50),
        percentile(&times, 0.95),
        percentile(&times, 0.99),
    );
    println!(
        "T12 extension round trip, {POINTS} points x 2 columns, {MEASURED} runs after {WARM_UP} warm-up:\n  \
         first run (columns sent): {first_send:?}\n  p50 {p50:?}  p95 {p95:?}  p99 {p99:?}  max {:?}",
        times[times.len() - 1]
    );
    assert!(
        p95 <= P95_LIMIT,
        "p95 {p95:?} is above the stop threshold {P95_LIMIT:?}"
    );
}
