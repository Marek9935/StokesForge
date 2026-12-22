//! #618: the two example extensions (`tests/fixtures/extensions/phase.py` and
//! `normalize.py`, test benches that are not shipped) run end to end: the real
//! `AppState`, the real session and history, and the real Python child
//! process of each extension (`PythonStarter`: the pure-Python child on the
//! vendored interpreter, #638; no uv, no network).
//!
//! Run through `scripts/python-test.sh` (the vendored interpreter). Nothing
//! here waits on a fixed sleep: each step waits for a condition, woken by the
//! state's waker, and fails only when the behaviour is wrong.
//!
//! - P1: phase on Real and Imaginary, `phase0 = 90`: the result is `-Imaginary`,
//!   the Real curve is hidden, the result is plotted, one history entry.
//! - P2: normalize through its button: the result peaks at 1, the ranges are
//!   frozen again around it, one Ctrl+Z gives the data and the ranges back.
//! - P3: a crash of one extension leaves the preview and the commit of another.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use stokesforge_app_state::extensions::{
    confirmation_key, ExtensionId, ExtensionValue, StatusTone, WidgetView,
};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, ColumnMeta, ColumnRole, NodeId, Project};
use stokesforge_extensions::process::PythonStarter;
use stokesforge_plot::{AxisSpec, PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;

const LONG: Duration = Duration::from_secs(120);
const POINTS: usize = 1024;

/// A wake that counts and lets a test wait for a condition.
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

    fn pause(&self) {
        let guard = self.gate.lock().unwrap();
        let _ = self
            .cv
            .wait_timeout(guard, Duration::from_millis(10))
            .unwrap();
    }
}

/// The interpreter of the tests (a prefix with numpy: `STOKESFORGE_EXTENSION_PYTHON`,
/// else `STOKESFORGE_PYTHON_HOME`, set by `scripts/python-env.sh`), or `None`:
/// the test then prints that it is skipped. Extensions run on it through a
/// `PythonStarter`, so these tests need neither uv nor the network.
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

macro_rules! python_or_skip {
    () => {
        match python() {
            Some(python) => python,
            None => return,
        }
    };
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extensions")
        .join(name)
}

fn written(low: f64, high: f64) -> AxisSpec {
    AxisSpec {
        auto_range: false,
        range_min: Some(low),
        range_max: Some(high),
        ..AxisSpec::default()
    }
}

struct World {
    _language: i18n::LanguageGuard,
    session: Session,
    dir: tempfile::TempDir,
    beacon: Arc<Beacon>,
    state: AppState,
    sheet: NodeId,
    columns: Vec<NodeId>,
    graph: NodeId,
}

/// A sheet with the columns `names` (the first is X, the others Y), a graph
/// that plots the second against the first with written ranges `x` and `y`.
fn world(
    python: PathBuf,
    columns: &[(&str, Vec<f64>)],
    x: (f64, f64),
    y: (f64, f64),
    extra: &[&Path],
) -> World {
    let language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().expect("scratch folder");
    let mut project = Project::new("Examples").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    let mut ids = Vec::new();
    for (name, values) in columns {
        let id = project
            .add_column(sheet, None, Some(name), Column::from_f64(values))
            .expect("column");
        if !ids.is_empty() {
            project
                .set_column_meta(
                    id,
                    ColumnMeta {
                        role: ColumnRole::Y,
                        long_name: (*name).to_string(),
                        ..ColumnMeta::default()
                    },
                )
                .expect("meta");
        }
        ids.push(id);
    }
    let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
    series.name = "Curve".into();
    let mut panel = PanelSpec::default();
    panel.series.push(series);
    panel.bottom = written(x.0, x.1);
    panel.left = written(y.0, y.1);
    let graph = project
        .add_graph(
            root,
            Some("Graph1"),
            PlotSpec::default().with_panels(stokesforge_plot::Panels::one(panel)),
        )
        .expect("graph");
    let session = Session::spawn(project, None).expect("session");
    let mut preferences = Preferences::load_from(Some(dir.path().join("preferences.json")));
    for file in extra {
        preferences
            .save_confirmed_extension(&confirmation_key(file))
            .expect("confirmed");
    }
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("p.stf").display().to_string(),
        preferences,
    )
    .expect("state");
    let beacon = Arc::new(Beacon {
        count: AtomicUsize::new(0),
        gate: Mutex::new(()),
        cv: Condvar::new(),
    });
    state.set_waker(Beacon::wake(&beacon));
    state.set_extension_starter(Arc::new(
        PythonStarter::new(python, &dir.path().join("runtime"), dir.path().join("logs"))
            .expect("the Python child is written"),
    ));
    World {
        _language: language,
        session,
        dir,
        beacon,
        state,
        sheet,
        columns: ids,
        graph,
    }
}

impl World {
    /// Polls like the server thread until `done` holds.
    fn wait(&mut self, what: &str, mut done: impl FnMut(&AppState) -> bool) {
        let deadline = Instant::now() + LONG;
        loop {
            self.state.poll_recalc();
            self.state.poll_extensions();
            if done(&self.state) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}: {:?}",
                self.state
                    .extension_ids()
                    .last()
                    .and_then(|id| self.state.extension_view(*id))
                    .map(|v| (v.status, v.inputs))
            );
            self.beacon.pause();
        }
    }

    fn settle(&mut self) {
        self.wait("the extensions to settle", |state| {
            !state.extensions_working()
        });
    }

    /// Selects `columns` (Ctrl+click in sheet order) and opens `file` on them,
    /// then waits for its panel: "Ready" comes only once the panel the hello
    /// declared is read, so its title and inputs are the extension's (#691).
    fn open(&mut self, file: &Path, columns: &[NodeId]) -> ExtensionId {
        self.state.select_column(self.sheet, columns[0]);
        for column in &columns[1..] {
            self.state.toggle_column_selection(self.sheet, *column);
        }
        let before = self.state.extension_ids().len();
        self.state.dispatch(Action::ExtensionOpen {
            path: file.to_path_buf(),
            sheet: Some(self.sheet),
        });
        let id = *self.state.extension_ids().last().expect("an extension");
        assert_eq!(self.state.extension_ids().len(), before + 1);
        let at = columns.len();
        let view = self.state.extension_view(id).expect("view");
        assert!(
            view.inputs
                .iter()
                .take(at)
                .all(|input| !input.text.is_empty()),
            "every Data row is filled by the selection: {:?}",
            view.inputs
        );
        self.wait("the panel", |state| {
            state
                .extension_view(id)
                .is_some_and(|view| view.status.text == "Ready")
        });
        id
    }

    fn values(&self, column: NodeId) -> Vec<f64> {
        self.state
            .snapshot()
            .tree
            .node(column)
            .and_then(|n| n.as_column())
            .and_then(|c| c.numeric_view())
            .map(|v| v.to_vec())
            .unwrap_or_default()
    }

    /// The columns of the sheet whose long name is `name`.
    fn named(&self, name: &str) -> Vec<NodeId> {
        let tree = &self.state.snapshot().tree;
        tree.children(self.sheet)
            .expect("children")
            .iter()
            .copied()
            .filter(|id| {
                tree.node(*id)
                    .and_then(|n| n.as_column())
                    .is_some_and(|c| c.meta().long_name == name)
            })
            .collect()
    }

    fn spec(&self) -> PlotSpec {
        self.state.plot_spec(self.graph).expect("spec")
    }

    fn previewed(&self, column: NodeId) -> Option<Vec<f64>> {
        let tree = self.state.data_previews().tree?;
        tree.node(column)
            .and_then(|n| n.as_column())
            .and_then(|c| c.numeric_view())
            .map(|v| v.to_vec())
    }

    fn drag(&mut self, id: ExtensionId, widget: &str, value: f64) {
        self.state.dispatch(Action::ExtensionDrag {
            id,
            widget: widget.into(),
            value: ExtensionValue::Number(value),
        });
    }

    fn undo(&mut self) {
        self.state.dispatch(Action::Undo);
        self.state.poll_extensions();
    }

    fn slider(&self, id: ExtensionId, widget: &str) -> f64 {
        self.state
            .extension_view(id)
            .expect("view")
            .widgets
            .iter()
            .find_map(|w| match w {
                WidgetView::Range { id, value, .. } if id == widget => Some(*value),
                _ => None,
            })
            .expect("the slider")
    }

    fn finish(self) {
        let _ = self.session.shutdown();
        drop(self.dir);
    }
}

/// A signal and its quadrature, such that a phase of 90 degrees turns one into
/// minus the other.
fn real_and_imaginary() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let x: Vec<f64> = (0..POINTS).map(|i| i as f64).collect();
    let re: Vec<f64> = x.iter().map(|t| (t * 0.05).cos() * 3.0 + 1.0).collect();
    let im: Vec<f64> = x.iter().map(|t| (t * 0.031).sin() * 2.0 - 0.5).collect();
    (x, re, im)
}

fn max_abs_difference(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f64::max)
}

#[test]
fn p1_phase_of_ninety_degrees_turns_the_real_part_into_minus_the_imaginary_part() {
    let phase = fixture("phase.py");
    let (x, re, im) = real_and_imaginary();
    let python = python_or_skip!();
    let mut w = world(
        python,
        &[("X", x), ("Real", re), ("Imaginary", im.clone())],
        (0.0, 1100.0),
        (-5.0, 5.0),
        &[&phase],
    );
    let (real, imaginary) = (w.columns[1], w.columns[2]);
    let id = w.open(&phase, &[real, imaginary]);
    let view = w.state.extension_view(id).expect("view");
    assert_eq!(view.title, "Phase");
    assert_eq!(view.inputs.len(), 2);
    assert!(view.inputs[0].text.ends_with("Real"), "{:?}", view.inputs);
    assert!(view.inputs[1].text.ends_with("Imaginary"));
    // The drag shows the preview on the Real curve and writes nothing.
    w.drag(id, "phase0", 90.0);
    w.wait("the preview", |state| {
        state
            .data_previews()
            .tree
            .is_some_and(|tree| tree.node(real).is_some())
    });
    let shown = w.previewed(real).expect("the preview");
    let minus_im: Vec<f64> = im.iter().map(|v| -v).collect();
    assert!(max_abs_difference(&shown, &minus_im) < 1e-9);
    assert!(w.named("real_phased").is_empty(), "nothing written yet");
    assert!(!w.state.snapshot().history.can_undo);
    // The release is one write.
    w.state.dispatch(Action::ExtensionRelease(id));
    w.settle();
    let results = w.named("real_phased");
    assert_eq!(results.len(), 1);
    assert!(max_abs_difference(&w.values(results[0]), &minus_im) < 1e-9);
    let series = w.spec().panels[0].series.clone();
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].y, real);
    assert!(!series[0].visible, "the Real curve is hidden");
    assert_eq!(series[1].y, results[0]);
    assert!(series[1].visible, "the result is plotted");
    assert_eq!(w.slider(id, "phase0"), 90.0);
    // One entry: a single Ctrl+Z puts everything back.
    w.undo();
    assert!(w.named("real_phased").is_empty());
    assert!(w.spec().panels[0].series[0].visible);
    assert!(!w.state.snapshot().history.can_undo, "one entry");
    assert_eq!(w.slider(id, "phase0"), 0.0, "the slider follows the notes");
    w.finish();
}

#[test]
fn p2_normalize_peaks_at_one_freezes_the_ranges_again_and_is_one_undo() {
    let normalize = fixture("normalize.py");
    let x: Vec<f64> = (0..POINTS).map(|i| i as f64).collect();
    let y: Vec<f64> = x.iter().map(|t| (t * 0.02).sin() * 40.0 + 10.0).collect();
    let peak = y.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let python = python_or_skip!();
    let mut w = world(
        python,
        &[("X", x), ("Curve", y.clone())],
        (0.0, 1100.0),
        (-60.0, 60.0),
        &[&normalize],
    );
    let curve = w.columns[1];
    let original = w.spec();
    let id = w.open(&normalize, &[curve]);
    w.state.dispatch(Action::ExtensionButton {
        id,
        widget: "normalize".into(),
    });
    w.settle();
    let results = w.named("y_normalized");
    assert_eq!(results.len(), 1);
    let normalized = w.values(results[0]);
    let top = normalized.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    assert!((top - 1.0).abs() < 1e-12, "peak {top}");
    let expected: Vec<f64> = y.iter().map(|v| v / peak).collect();
    assert!(max_abs_difference(&normalized, &expected) < 1e-12);
    let after = w.spec();
    let left = &after.panels[0].left;
    assert!(!left.auto_range, "the ranges are frozen again");
    let (low, high) = (left.range_min.expect("min"), left.range_max.expect("max"));
    assert!(
        low > -2.0 && (1.0..2.0).contains(&high),
        "the range is around the result, not around the old curve: {low}..{high}"
    );
    assert_ne!(after.panels[0].left, original.panels[0].left);
    // One Ctrl+Z: the data and the ranges together.
    w.undo();
    assert!(w.named("y_normalized").is_empty());
    assert_eq!(w.spec(), original, "series and ranges are back");
    assert!(!w.state.snapshot().history.can_undo, "one entry");
    w.finish();
}

#[test]
fn p3_one_extension_crashing_leaves_the_preview_and_the_commit_of_another() {
    let phase = fixture("phase.py");
    let (x, re, im) = real_and_imaginary();
    let python = python_or_skip!();
    let mut w = world(
        python,
        &[("X", x), ("Real", re), ("Imaginary", im.clone())],
        (0.0, 1100.0),
        (-5.0, 5.0),
        &[&phase],
    );
    // An extension whose only tool ends the process.
    let crash = w.dir.path().join("crash.py");
    std::fs::write(
        &crash,
        "import os\nfrom stokesforge_extension import tool\n\n@tool\ndef boom(settings, y):\n    os._exit(3)\n",
    )
    .expect("file");
    w.state.dispatch(Action::ExtensionOpen {
        path: crash.clone(),
        sheet: None,
    });
    w.state.dispatch(Action::ExtensionTrust(true));
    let (real, imaginary) = (w.columns[1], w.columns[2]);
    let phase_id = w.open(&phase, &[real, imaginary]);
    let crash_id = w.state.extension_ids()[0];
    w.state.dispatch(Action::ExtensionUseSelection {
        id: crash_id,
        sheet: w.sheet,
    });
    w.wait("the crash extension to be ready", |state| {
        state
            .extension_view(crash_id)
            .is_some_and(|view| view.status.text == "Ready")
    });
    w.drag(phase_id, "phase0", 90.0);
    w.wait("the preview of phase", |state| {
        state.data_previews().tree.is_some()
    });
    // The crash extension runs its tool and the process ends.
    w.state.dispatch(Action::ExtensionRelease(crash_id));
    w.wait("the crash", |state| {
        state
            .extension_view(crash_id)
            .is_some_and(|view| view.status.tone == StatusTone::Error)
    });
    assert!(
        w.state.extension_view(crash_id).expect("view").can_restart,
        "the crashed one offers Restart"
    );
    assert!(
        w.previewed(real).is_some(),
        "the preview of phase stays when the other process ends"
    );
    w.state.dispatch(Action::ExtensionRelease(phase_id));
    w.settle();
    let results = w.named("real_phased");
    assert_eq!(results.len(), 1, "phase still writes after the crash");
    let minus_im: Vec<f64> = im.iter().map(|v| -v).collect();
    assert!(max_abs_difference(&w.values(results[0]), &minus_im) < 1e-9);
    w.finish();
}
