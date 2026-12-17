//! #617, lot D: the stop threshold of the work package, measured on the real
//! application. From the slider's input event to the frame that shows its
//! preview, with a curve of 64 k points: p95 <= 33 ms (two frames at 60 Hz).
//!
//! Two tests:
//!
//! - `the_latency_stats_make_one_sample_per_painted_request` runs everywhere,
//!   in the normal suite, with the in-memory process: it checks the plumbing of
//!   `STOKESFORGE_EXTENSION_STATS` (a request that was painted gives one sample
//!   with its split, a request replaced in the mailbox gives none, a result not
//!   drawn yet waits for the frame that draws it).
//! - `a_slider_drag_of_a_64k_curve_shows_within_two_frames` is the bench, manual
//!   (`#[ignore]`): the real application (`examples/extension_bench.rs`) and the
//!   real Python child, under a headless mutter, in release. Run it with
//!   `scripts/extension-bench.sh --drag`. Same environment as `server_bench.rs`
//!   (`mutter`, `dbus-run-session`, GL backend).
//!
//! What the bench measures (`stokesforge_app_state::extension_stats`): the
//! **event** is the application of the slider's action (`ExtensionDrag`,
//! driven at 60 Hz in the paint pass, a repaint requested as a pointer move
//! does); **painted** is the end of the pass in which a graph drew the preview.
//! The GPU submit and the compositor come after and are not in the number.
//! Only requests that were painted are samples; the bench prints how many of
//! the posted ones that is.

use serde_json::json;
use std::path::Path;
use stokesforge_app_state::extension_stats;
use stokesforge_app_state::extensions::{confirmation_key, ExtensionValue};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, Project};
use stokesforge_extensions::fake::{FakeReply, FakeStarter};
use stokesforge_extensions::host::{Job, OutputData};
use stokesforge_extensions::ui::UiDescription;
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;

#[cfg_attr(not(all(target_os = "linux", feature = "python")), allow(dead_code))]
fn percentile(sorted: &[u64], p: f64) -> u64 {
    let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[index]
}

/// The file written by `extension_stats::flush`: `(samples, drags)`.
fn read_stats(path: &Path) -> (Vec<[u64; 5]>, u64) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut samples = Vec::new();
    let mut drags = 0;
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["sample", rest @ ..] if rest.len() == 5 => {
                let mut row = [0u64; 5];
                for (slot, field) in row.iter_mut().zip(rest) {
                    *slot = field.parse().expect("a number");
                }
                samples.push(row);
            }
            ["drags", n] => drags = n.parse().expect("a number"),
            _ => {}
        }
    }
    (samples, drags)
}

// -- the twin: the plumbing, in the normal suite -----------------------------------

fn gain_tool(job: &Job) -> FakeReply {
    let gain = job.settings["gain"].as_f64().unwrap_or(1.0);
    FakeReply::Outputs {
        outputs: vec![OutputData {
            name: "y2".into(),
            values: job.columns[0].values.iter().map(|v| v * gain).collect(),
            replaces: Some("y".into()),
        }],
        notes: None,
        rescale: false,
    }
}

#[test]
fn the_latency_stats_make_one_sample_per_painted_request() {
    let _language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().expect("dir");
    let stats_file = dir.path().join("stats.tsv");
    assert!(
        extension_stats::enable_for_test(stats_file.to_str().expect("utf-8")),
        "no other test of this binary measures"
    );
    assert!(extension_stats::enabled());

    let mut project = Project::new("P").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("x");
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("y");
    let mut panel = PanelSpec::default();
    panel.series.push(SeriesSpec::new_xy(x, y));
    project
        .add_graph(
            root,
            Some("Graph1"),
            PlotSpec::default().with_panels(stokesforge_plot::Panels::one(panel)),
        )
        .expect("graph");
    let session = Session::spawn(project, None).expect("session");
    let folder = dir.path().join("extensions");
    std::fs::create_dir_all(&folder).expect("folder");
    let file = folder.join("gain.py");
    std::fs::write(&file, "").expect("file");
    let mut preferences = Preferences::load_from(Some(dir.path().join("preferences.json")));
    preferences
        .save_confirmed_extension(&confirmation_key(&file))
        .expect("confirmation");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("p.stf").display().to_string(),
        preferences,
    )
    .expect("state");
    let starter = FakeStarter::new();
    starter.set_setup(|process| {
        process.set_ui(Some(Ok(UiDescription::parse(&json!({
            "version": 1,
            "title": "Gain",
            "inputs": [{ "id": "y", "label": "Curve" }],
            "widgets": [
                { "type": "slider", "id": "gain", "label": "Gain", "min": 0, "max": 100, "default": 1 }
            ]
        }))
        .expect("description"))));
        process.set_compute(gain_tool);
    });
    state.set_extension_starter(starter.clone());
    state.set_extensions_folder(Some(folder));
    state.select_column(sheet, y);
    state.dispatch(Action::ExtensionOpen {
        path: file,
        sheet: Some(sheet),
    });
    state.poll_extensions();
    let id = *state.extension_ids().last().expect("an open extension");
    let process = starter.last().expect("a process");
    let drag = |state: &mut AppState, gain: f64| {
        state.dispatch(Action::ExtensionDrag {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(gain),
        });
    };
    // What the shell does in a pass: read the preview, draw it, end the pass.
    let frame = |state: &AppState, draws: bool| {
        let preview = state.data_previews();
        if draws && preview.tree.is_some() {
            extension_stats::drawn(preview.generation);
        }
        extension_stats::end_of_frame();
    };

    // 1. A drag, answered, drawn: one sample, its split adds up.
    drag(&mut state, 2.0);
    assert!(process.step(), "the process computes the job");
    state.poll_extensions();
    frame(&state, true);
    let samples = extension_stats::samples();
    assert_eq!(samples.len(), 1);
    let first = samples[0];
    assert_eq!(
        first.total,
        first.to_posted + first.to_result + first.to_painted,
        "the three parts make the whole: {first:?}"
    );

    // 2. While the process computes B, C then D are posted: D replaces C in the
    // single slot, C is never computed and gives no sample.
    drag(&mut state, 3.0);
    assert!(process.take_next().is_some(), "B is in the process");
    drag(&mut state, 4.0);
    drag(&mut state, 5.0);
    assert!(process.answer(), "B answers");
    state.poll_extensions();
    // The result arrived but no graph draws it: no sample yet.
    frame(&state, false);
    assert_eq!(extension_stats::samples().len(), 1);
    frame(&state, true);
    assert_eq!(extension_stats::samples().len(), 2);
    assert_eq!(process.run_pending(), 1, "D alone is left: C was replaced");
    state.poll_extensions();
    frame(&state, true);
    let samples = extension_stats::samples();
    assert_eq!(samples.len(), 3, "B and D painted, C never computed");
    // A frame with nothing new adds nothing.
    frame(&state, true);
    assert_eq!(extension_stats::samples().len(), 3);

    extension_stats::flush();
    let (rows, drags) = read_stats(&stats_file);
    assert_eq!(rows.len(), 3);
    assert_eq!(drags, 4, "A, B, C and D were posted");
    for row in rows {
        assert_eq!(row[0], row[1] + row[2] + row[3]);
    }
    session.shutdown().expect("shutdown");
}

// -- the bench: manual ---------------------------------------------------------------

#[cfg(all(target_os = "linux", feature = "python"))]
#[path = "support/compositor.rs"]
mod compositor;

#[cfg(all(target_os = "linux", feature = "python"))]
mod real {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::{percentile, read_stats};

    use super::compositor::Compositor;

    const P95_LIMIT_US: u64 = 33_000;

    fn release_build() -> bool {
        !cfg!(debug_assertions)
    }

    /// The example sits next to the application binary: `<target>/<profile>/examples/`.
    fn exe_path() -> std::path::PathBuf {
        let app = std::path::Path::new(env!("CARGO_BIN_EXE_stokesforge-app"));
        app.parent()
            .expect("the folder of the binary")
            .join("examples/extension_bench")
    }

    fn build_example() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut cmd = Command::new(cargo);
        cmd.args([
            "build",
            "-p",
            "stokesforge-app",
            "--features",
            "python",
            "--example",
            "extension_bench",
        ]);
        if release_build() {
            cmd.arg("--release");
        }
        assert!(
            cmd.status().expect("cargo runs").success(),
            "the bench builds"
        );
    }

    /// The interpreter of the pure-Python child (#638): a prefix with numpy.
    fn interpreter() -> Option<std::path::PathBuf> {
        let home = std::path::PathBuf::from(std::env::var_os("STOKESFORGE_PYTHON_HOME")?);
        Some(home.join("bin").join("python3")).filter(|path| path.is_file())
    }

    fn load() -> String {
        std::fs::read_to_string("/proc/loadavg").unwrap_or_default()
    }

    fn ms(us: u64) -> f64 {
        us as f64 / 1000.0
    }

    #[test]
    #[ignore = "manual"]
    fn a_slider_drag_of_a_64k_curve_shows_within_two_frames() {
        assert!(
            release_build(),
            "the bench is for --release: run scripts/extension-bench.sh --drag"
        );
        let Some(compositor) = Compositor::start() else {
            println!("extension-bench: NOT RUN (no headless compositor)");
            return;
        };
        let Some(python) = interpreter() else {
            println!("extension-bench: NOT RUN (no interpreter: STOKESFORGE_PYTHON_HOME)");
            return;
        };
        build_example();
        let dir = tempfile::tempdir().expect("scratch folder");
        let stats = dir.path().join("stats.tsv");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/bench_extension.py");
        let load_before = load();
        let mut cmd = Command::new(exe_path());
        cmd.env_remove("DISPLAY")
            .env_remove("STOKESFORGE_X11")
            .env("WAYLAND_DISPLAY", &compositor.socket)
            .env("WGPU_BACKEND", "gl")
            .env("BENCH_DIR", dir.path())
            .env("BENCH_EXTENSION", &fixture)
            .env("BENCH_PYTHON", &python)
            .env("STOKESFORGE_EXTENSION_STATS", &stats)
            // The scratch configuration: never the user's.
            .env("STOKESFORGE_CONFIG_DIR", dir.path().join("config"))
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .stdout(Stdio::piped())
            .stderr(if std::env::var_os("PROBE_STDERR").is_some() {
                Stdio::inherit()
            } else {
                Stdio::null()
            });
        std::fs::create_dir_all(dir.path().join("config")).expect("config");
        let mut child = cmd.spawn().expect("the bench starts");
        let mut pipe = child.stdout.take().expect("stdout");
        let reader = std::thread::spawn(move || {
            let mut out = String::new();
            std::io::Read::read_to_string(&mut pipe, &mut out).ok();
            out
        });
        let deadline = Instant::now() + Duration::from_secs(180);
        let finished = loop {
            if child.try_wait().expect("wait").is_some() {
                break true;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let out = reader.join().unwrap_or_default();
        let load_after = load();
        println!("{out}");
        assert!(finished, "the bench ended by itself");
        if let Some(keep) = std::env::var_os("EXTENSION_BENCH_KEEP") {
            let _ = std::fs::copy(&stats, keep);
        }
        let (rows, drags) = read_stats(&stats);
        assert!(
            rows.len() >= 30,
            "the preview was painted for enough requests ({} samples of {drags} drags)",
            rows.len()
        );
        assert_eq!(
            drags, 300,
            "one preview per drag step: a slider that answers by itself would add some"
        );
        let column = |index: usize| {
            let mut v: Vec<u64> = rows.iter().map(|r| r[index]).collect();
            v.sort_unstable();
            v
        };
        let names = [
            "event->painted",
            "event->posted",
            "posted->result",
            "result->painted",
        ];
        for (index, name) in names.iter().enumerate() {
            let v = column(index);
            println!(
                "extension-bench: {name:<16} p50 {:.2} ms  p95 {:.2} ms  p99 {:.2} ms  max {:.2} ms",
                ms(percentile(&v, 0.50)),
                ms(percentile(&v, 0.95)),
                ms(percentile(&v, 0.99)),
                ms(*v.last().expect("a sample")),
            );
        }
        println!(
            "extension-bench: {} samples painted of {drags} previews posted; loadavg before {} after {}",
            rows.len(),
            load_before.trim(),
            load_after.trim()
        );
        let p95 = percentile(&column(0), 0.95);
        println!(
            "extension-bench: p95 {:.2} ms (limit {:.0} ms) {}",
            ms(p95),
            ms(P95_LIMIT_US),
            if p95 <= P95_LIMIT_US { "PASS" } else { "FAIL" }
        );
        assert!(
            p95 <= P95_LIMIT_US,
            "p95 of event->painted is {:.2} ms, the stop threshold is 33 ms",
            ms(p95)
        );
    }
}
