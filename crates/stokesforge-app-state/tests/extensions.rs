//! #617, lot B: the extensions in the application state, without a window and
//! without a child binary (an in-memory process answers from a closure; the
//! session and its history are the real ones).
//!
//! The fixture is a sheet `Book1` with `X` and `Y` ("Real"), a graph that plots
//! `Y` against `X` with written axes, and a "gain" extension: one input `y`, a
//! slider `gain`, a button `fit` that rescales and a button `reset`; its tool
//! returns `y2 = y * gain`, replacing the curve `y`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;

use stokesforge_app_state::extensions::{
    confirmation_key, CurveRef, ExtensionId, ExtensionValue, OverwriteAnswer, Place, StatusTone,
    WidgetView,
};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::open_dialog::OpenDialog;
use stokesforge_app_state::state::{Action, AppState, StatusLevel, UnsavedChoice};
use stokesforge_commands::Command;
use stokesforge_core::resolve::{text_context, TextTarget};
use stokesforge_core::{
    Column, ColumnMeta, ColumnRole, ColumnType, ExtensionNoteEntry, MixedCell, NodeId, NodeKind,
    NoteValue, Project, Tree, ValueBlock,
};
use stokesforge_extensions::fake::{FakeProcess, FakeReply, FakeStarter};
use stokesforge_extensions::host::{Job, OutputData, SetupFailure, Status};
use stokesforge_extensions::message::Purpose;
use stokesforge_extensions::process::ExtensionProcess;
use stokesforge_extensions::ui::UiDescription;
use stokesforge_plot::{AxisSpec, PanelSpec, PlotSpec, PlotType, SeriesSpec};
use stokesforge_session::{Session, SessionHandle};

const Y: [f64; 4] = [1.0, 2.0, 3.0, 4.0];

fn gain_ui(title: &str) -> UiDescription {
    UiDescription::parse(&json!({
        "version": 1,
        "title": title,
        "inputs": [{ "id": "y", "label": "Curve" }],
        "widgets": [
            { "type": "slider", "id": "gain", "label": "Gain", "min": 0, "max": 100, "default": 1 },
            { "type": "button", "id": "fit", "label": "Fit", "rescale": true },
            { "type": "button", "id": "reset", "label": "Reset" }
        ]
    }))
    .expect("description")
}

/// `y2 = y * gain`, replacing the curve `y`.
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

fn written(low: f64, high: f64) -> AxisSpec {
    AxisSpec {
        auto_range: false,
        range_min: Some(low),
        range_max: Some(high),
        ..AxisSpec::default()
    }
}

struct Fx {
    _language: i18n::LanguageGuard,
    session: Session,
    dir: tempfile::TempDir,
    state: AppState,
    starter: Arc<FakeStarter>,
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
    graph: NodeId,
    file: PathBuf,
}

fn confirmed_preferences(dir: &Path, files: &[&Path]) -> Preferences {
    let mut preferences = Preferences::load_from(Some(dir.join("preferences.json")));
    for file in files {
        preferences
            .save_confirmed_extension(&confirmation_key(file))
            .expect("confirmation saved");
    }
    preferences
}

fn project() -> (Project, NodeId, NodeId, NodeId, NodeId) {
    let mut project = Project::new("P").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    let x = project
        .add_column(
            sheet,
            None,
            Some("X"),
            Column::from_f64(&[1.0, 2.0, 3.0, 4.0]),
        )
        .expect("x");
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&Y))
        .expect("y");
    project
        .set_column_meta(
            y,
            ColumnMeta {
                role: ColumnRole::Y,
                long_name: "Real".into(),
                ..ColumnMeta::default()
            },
        )
        .expect("meta");
    let mut series = SeriesSpec::new_xy(x, y);
    series.name = "Curve".into();
    series.line.color = "#aa0000".into();
    let mut panel = PanelSpec::default();
    panel.series.push(series);
    panel.bottom = written(0.0, 5.0);
    panel.left = written(0.0, 5.0);
    let graph = project
        .add_graph(
            root,
            Some("Graph1"),
            PlotSpec::default().with_panels(stokesforge_plot::Panels::one(panel)),
        )
        .expect("graph");
    (project, sheet, x, y, graph)
}

fn fixture() -> Fx {
    let language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().expect("dir");
    let (project, sheet, x, y, graph) = project();
    let session = Session::spawn(project, None).expect("session");
    let folder = dir.path().join("extensions");
    std::fs::create_dir_all(&folder).expect("folder");
    let file = folder.join("gain.py");
    std::fs::write(&file, "").expect("file");
    let preferences = confirmed_preferences(dir.path(), &[&file]);
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("p.stf").display().to_string(),
        preferences,
    )
    .expect("state");
    let starter = FakeStarter::new();
    starter.set_setup(|process| {
        process.set_ui(Some(Ok(gain_ui("Gain"))));
        process.set_compute(gain_tool);
    });
    state.set_extension_starter(starter.clone());
    state.set_extensions_folder(Some(folder));
    Fx {
        _language: language,
        session,
        dir,
        state,
        starter,
        sheet,
        x,
        y,
        graph,
        file,
    }
}

impl Fx {
    fn handle(&self) -> SessionHandle {
        self.session.handle()
    }

    /// Opens the gain extension with the selection `Y` as its Data.
    fn open(&mut self) -> ExtensionId {
        self.open_file(&self.file.clone())
    }

    fn open_file(&mut self, file: &Path) -> ExtensionId {
        self.state.select_column(self.sheet, self.y);
        let before = self.state.extension_ids();
        self.state.dispatch(Action::ExtensionOpen {
            path: file.to_path_buf(),
            sheet: Some(self.sheet),
        });
        self.state.poll_extensions();
        let ids = self.state.extension_ids();
        assert_eq!(ids.len(), before.len() + 1, "the extension is open");
        *ids.last().expect("an id")
    }

    fn process(&self) -> FakeProcess {
        self.starter.last().expect("a process")
    }

    fn drag(&mut self, id: ExtensionId, gain: f64) {
        self.state.dispatch(Action::ExtensionDrag {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(gain),
        });
    }

    /// The process answers what waits and the state follows, until nothing
    /// runs or waits.
    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let ran = self
                .starter_processes()
                .iter()
                .map(|p| p.run_pending())
                .sum::<usize>();
            // What the server thread does at each tick.
            self.state.poll_recalc();
            self.state.poll_extensions();
            if ran == 0 && !self.state.extensions_working() {
                return;
            }
            assert!(Instant::now() < deadline, "the extensions did not settle");
            std::thread::yield_now();
        }
    }

    fn starter_processes(&self) -> Vec<FakeProcess> {
        (0..self.starter.starts())
            .filter_map(|i| self.starter.process(i))
            .collect()
    }

    fn commit(&mut self, id: ExtensionId, gain: f64) {
        self.state.dispatch(Action::ExtensionSetValue {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(gain),
        });
        self.settle();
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

    /// The columns of the sheet named `y2`, in order.
    fn results(&self) -> Vec<NodeId> {
        let tree = &self.state.snapshot().tree;
        tree.children(self.sheet)
            .expect("children")
            .iter()
            .copied()
            .filter(|id| {
                tree.node(*id)
                    .and_then(|n| n.as_column())
                    .is_some_and(|c| c.meta().long_name == "y2")
            })
            .collect()
    }

    fn result(&self) -> NodeId {
        *self.results().last().expect("a result column")
    }

    fn spec(&self) -> PlotSpec {
        self.state.plot_spec(self.graph).expect("spec")
    }

    fn slider(&self, id: ExtensionId) -> f64 {
        let view = self.state.extension_view(id).expect("view");
        view.widgets
            .iter()
            .find_map(|w| match w {
                WidgetView::Range { id, value, .. } if id == "gain" => Some(*value),
                _ => None,
            })
            .expect("the gain slider")
    }

    fn undo(&mut self) {
        self.state.dispatch(Action::Undo);
        self.state.poll_extensions();
    }

    fn previewed(&self, column: NodeId) -> Option<Vec<f64>> {
        let preview = self.state.data_previews();
        let tree = preview.tree?;
        tree.node(column)
            .and_then(|n| n.as_column())
            .and_then(|c| c.numeric_view())
            .map(|v| v.to_vec())
    }

    fn edit_cells(&mut self, column: NodeId, values: &[f64]) {
        self.handle()
            .execute(Command::SetCells {
                column,
                start: 0,
                values: ValueBlock::Float(values.to_vec()),
                expected_version: None,
            })
            .expect("edit");
        self.state.refresh();
        self.state.poll_recalc();
        self.state.poll_extensions();
    }
}

fn scaled(factor: f64) -> Vec<f64> {
    Y.iter().map(|v| v * factor).collect()
}

fn graphs(state: &AppState) -> Vec<NodeId> {
    let tree = &state.snapshot().tree;
    tree.walk_all()
        .into_iter()
        .filter(|id| {
            matches!(
                tree.node(*id).map(|n| n.kind()),
                Some(NodeKind::Graph { .. })
            )
        })
        .collect()
}

// -- drag, release, Ctrl+Z ---------------------------------------------------

#[test]
fn a_hundred_drags_and_a_release_are_one_entry_and_ctrl_z_puts_data_and_slider_back() {
    let mut fx = fixture();
    let id = fx.open();
    // The panel is read at the first poll; the slider starts at its default.
    assert_eq!(fx.slider(id), 1.0);
    for i in 0..100 {
        fx.drag(id, 1.0 + f64::from(i) * 0.05);
    }
    // The process is free: a hundred previews are one run, the last settings.
    assert_eq!(fx.process().run_pending(), 1);
    let left = fx.process().left();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].settings["gain"], json!(5.95));
    // Nothing was written.
    assert!(!fx.state.snapshot().history.can_undo);
    assert!(fx.results().is_empty());
    fx.state.dispatch(Action::ExtensionRelease(id));
    fx.settle();
    assert_eq!(fx.values(fx.result()), scaled(5.95));
    assert_eq!(fx.slider(id), 5.95);
    // One release, one entry: a single Ctrl+Z takes everything back.
    fx.undo();
    assert!(!fx.state.snapshot().history.can_undo);
    assert!(fx.results().is_empty());
    assert_eq!(
        fx.slider(id),
        1.0,
        "the slider follows the notes of the Data"
    );
}

#[test]
fn ctrl_z_puts_the_slider_back_to_what_the_previous_write_had() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    fx.commit(id, 5.0);
    assert_eq!(fx.values(fx.result()), scaled(5.0));
    assert_eq!(fx.slider(id), 5.0);
    fx.undo();
    assert_eq!(fx.values(fx.result()), scaled(2.0));
    assert_eq!(fx.slider(id), 2.0, "read back from the notes (U9)");
    fx.state.dispatch(Action::Redo);
    fx.state.poll_extensions();
    assert_eq!(fx.slider(id), 5.0);
}

#[test]
fn a_drag_alone_writes_nothing_and_escape_puts_the_value_back() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    fx.drag(id, 9.0);
    fx.settle();
    assert_eq!(fx.slider(id), 9.0);
    assert!(fx.state.data_previews().tree.is_some());
    fx.state.dispatch(Action::ExtensionCancelDrag(id));
    assert_eq!(fx.slider(id), 2.0);
    assert!(fx.state.data_previews().tree.is_none());
    assert_eq!(fx.values(fx.result()), scaled(2.0));
}

// -- previews are for drawing only ----------------------------------------------

#[test]
fn a_preview_never_reaches_the_snapshot_nor_an_export() {
    let mut fx = fixture();
    let id = fx.open();
    let spec = fx.spec();
    let export = |fx: &mut Fx, name: &str| -> Vec<u8> {
        let path = fx.dir.path().join(name);
        fx.state.dispatch(Action::ExportGraph {
            path: path.clone(),
            spec: Box::new(spec.clone()),
            data: None,
        });
        std::fs::read(&path).expect("the export")
    };
    let before = export(&mut fx, "before.svg");
    fx.drag(id, 50.0);
    fx.settle();
    // The graph draws the preview…
    assert_eq!(fx.previewed(fx.y), Some(scaled(50.0)));
    // …nothing else sees it.
    assert_eq!(fx.values(fx.y), Y.to_vec(), "the snapshot is the model");
    let during = export(&mut fx, "during.svg");
    assert_eq!(before, during, "the export reads the model");
    let drawn = fx.state.data_previews().generation;
    fx.drag(id, 60.0);
    fx.settle();
    assert_ne!(
        fx.state.data_previews().generation,
        drawn,
        "the memo follows"
    );
}

#[test]
fn a_graph_plotted_during_a_preview_freezes_its_ranges_from_the_model() {
    let mut fx = fixture();
    let id = fx.open();
    fx.drag(id, 100.0);
    fx.settle();
    assert_eq!(fx.previewed(fx.y), Some(scaled(100.0)));
    fx.state.dispatch(Action::PlotColumns {
        sheet: fx.sheet,
        columns: vec![fx.x, fx.y],
        plot_type: PlotType::Line,
    });
    let created: Vec<NodeId> = graphs(&fx.state)
        .into_iter()
        .filter(|g| *g != fx.graph)
        .collect();
    assert_eq!(created.len(), 1, "a graph was created");
    let spec = fx.state.plot_spec(created[0]).expect("spec");
    let top = spec.panels[0].left.range_max.expect("a written range");
    assert!(
        top < 10.0,
        "the range comes from the model (4), not the preview (400): {top}"
    );
}

// -- the first commit and the graph ---------------------------------------------

#[test]
fn the_first_commit_hides_the_source_plots_the_result_with_its_style_and_is_one_undo() {
    let mut fx = fixture();
    let id = fx.open();
    let original = fx.spec();
    fx.commit(id, 3.0);
    let result = fx.result();
    assert_eq!(fx.values(result), scaled(3.0));
    let spec = fx.spec();
    let series = &spec.panels[0].series;
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].y, fx.y);
    assert!(!series[0].visible, "the source is hidden");
    assert_eq!(series[1].y, result, "the copy comes right after it");
    assert!(series[1].visible);
    assert_eq!(series[1].x, series[0].x);
    assert_eq!(series[1].name, "Curve");
    assert_eq!(series[1].line.color, "#aa0000", "the same style");
    fx.undo();
    assert_eq!(fx.spec(), original, "the graph is back");
    assert!(fx.results().is_empty());
    assert!(!fx.state.snapshot().history.can_undo, "one entry, one undo");
}

#[test]
fn a_slider_never_rescales_and_a_button_that_rescales_is_the_same_single_undo() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 50.0);
    let left = fx.spec().panels[0].left.clone();
    assert!(!left.auto_range);
    assert_eq!(
        (left.range_min, left.range_max),
        (Some(0.0), Some(5.0)),
        "untouched by a slider"
    );
    let before_button = fx.spec();
    fx.state.dispatch(Action::ExtensionButton {
        id,
        widget: "fit".into(),
    });
    fx.settle();
    let left = fx.spec().panels[0].left.clone();
    assert!(
        left.range_max.expect("a range") > 100.0,
        "the button rescaled to the result (200): {left:?}"
    );
    fx.undo();
    assert_eq!(
        fx.spec(),
        before_button,
        "ranges and data come back in one undo"
    );
    assert_eq!(fx.values(fx.result()), scaled(50.0));
}

#[test]
fn a_button_without_rescale_leaves_the_ranges_alone() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 50.0);
    let before = fx.spec();
    fx.state.dispatch(Action::ExtensionButton {
        id,
        widget: "reset".into(),
    });
    fx.settle();
    assert_eq!(fx.spec(), before);
}

// -- the result column retouched by hand (T6b) ------------------------------------

#[test]
fn a_result_retouched_by_hand_asks_and_cancel_writes_nothing() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    let result = fx.result();
    fx.edit_cells(result, &[9.0, 9.0, 9.0, 9.0]);
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(3.0),
    });
    fx.settle();
    let question = fx.state.extension_overwrite_question().expect("a question");
    assert_eq!(question.id, id);
    assert!(question.message.contains("y2"), "{}", question.message);
    assert_eq!(fx.state.open_dialog(), Some(OpenDialog::Question));
    assert_eq!(fx.values(result), vec![9.0; 4], "nothing was written yet");
    fx.state
        .dispatch(Action::ExtensionAnswer(OverwriteAnswer::Cancel));
    fx.settle();
    assert!(fx.state.extension_overwrite_question().is_none());
    assert_eq!(fx.values(result), vec![9.0; 4], "cancel writes nothing");
    assert_eq!(
        fx.slider(id),
        2.0,
        "the slider is back to the last written value"
    );
    // Overwrite: the column takes the result.
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(3.0),
    });
    fx.settle();
    fx.state
        .dispatch(Action::ExtensionAnswer(OverwriteAnswer::Overwrite));
    fx.settle();
    assert_eq!(fx.values(result), scaled(3.0));
    // New Column: the retouched column is left alone.
    fx.edit_cells(result, &[7.0, 7.0, 7.0, 7.0]);
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(4.0),
    });
    fx.settle();
    fx.state
        .dispatch(Action::ExtensionAnswer(OverwriteAnswer::NewColumn));
    fx.settle();
    assert_eq!(fx.values(result), vec![7.0; 4]);
    assert_eq!(fx.results().len(), 2);
    assert_eq!(fx.values(fx.result()), scaled(4.0));
}

#[test]
fn an_undo_then_a_commit_asks_nothing() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    fx.commit(id, 5.0);
    fx.undo();
    fx.commit(id, 7.0);
    assert!(fx.state.extension_overwrite_question().is_none());
    assert_eq!(fx.values(fx.result()), scaled(7.0));
}

#[test]
fn a_result_column_removed_by_an_undo_is_created_again_and_plotted_again() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    fx.undo();
    assert!(fx.results().is_empty());
    assert!(fx.spec().panels[0].series[0].visible);
    fx.commit(id, 4.0);
    assert_eq!(fx.results().len(), 1);
    assert_eq!(fx.values(fx.result()), scaled(4.0));
    let series = fx.spec().panels[0].series.clone();
    assert_eq!(series.len(), 2);
    assert!(!series[0].visible);
    assert_eq!(series[1].y, fx.result());
    assert!(fx
        .state
        .status()
        .is_none_or(|s| s.level != StatusLevel::Error));
}

// -- Data changed (U10) --------------------------------------------------------------

#[test]
fn an_edited_source_says_data_changed_and_update_writes_once() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    let view = fx.state.extension_view(id).expect("view");
    assert_ne!(
        view.status.tone,
        StatusTone::Warning,
        "our own write is not a change"
    );
    assert!(!view.update.enabled);
    fx.edit_cells(fx.y, &[10.0, 20.0, 30.0, 40.0]);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.text, "Data changed");
    assert_eq!(view.status.tone, StatusTone::Warning);
    assert!(view.update.enabled);
    fx.state.dispatch(Action::ExtensionUpdate(id));
    fx.settle();
    assert_eq!(fx.values(fx.result()), vec![20.0, 40.0, 60.0, 80.0]);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.text, "Ready");
    // One entry: a single undo goes back to the previous result.
    fx.undo();
    assert_eq!(fx.values(fx.result()), scaled(2.0));
}

#[test]
fn our_own_write_is_not_a_change_of_the_data() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    fx.commit(id, 3.0);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.text, "Ready");
    assert_eq!(view.status.tone, StatusTone::Plain);
}

// -- a new project, a crash, Stop ------------------------------------------------------

fn second_project_file(dir: &Path) -> PathBuf {
    let mut project = Project::new("Other").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book9")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    // Enough columns for their identifiers to cover those of the first project.
    for name in ["Z1", "Z2", "Z3", "Z4", "Z5", "Z6"] {
        project
            .add_column(
                sheet,
                None,
                Some(name),
                Column::from_f64(&[5.0, 6.0, 7.0, 8.0]),
            )
            .expect("column");
    }
    let path = dir.join("other.stf");
    stokesforge_persistence::save(&project, &path).expect("save");
    path
}

fn load(fx: &mut Fx, path: &Path) {
    fx.state.dispatch(Action::OpenProject {
        path: path.display().to_string(),
        pending_edits: false,
    });
    if fx.state.unsaved_pending().is_some() {
        fx.state
            .dispatch(Action::ConfirmUnsaved(UnsavedChoice::Discard));
    }
    fx.state.poll_extensions();
}

#[test]
fn a_new_project_empties_the_data_keeps_the_process_and_drops_a_late_commit() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    // A commit is posted, the process has not answered yet.
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(8.0),
    });
    let other = second_project_file(fx.dir.path());
    load(&mut fx, &other);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "", "the Data is empty");
    assert_eq!(fx.starter.starts(), 1, "the process is kept");
    assert!(!matches!(
        fx.process().status(),
        Status::Crashed(_) | Status::Stopped
    ));
    assert_eq!(view.place, Place::Free);
    // The late answer reaches a project it knows nothing about.
    fx.settle();
    assert!(!fx.state.snapshot().history.can_undo, "nothing was written");
    assert!(fx
        .state
        .status()
        .is_none_or(|s| s.level != StatusLevel::Error));
}

#[test]
fn a_new_project_forgets_the_result_columns_of_the_old_one() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    let stale_result = fx.result();
    let other = second_project_file(fx.dir.path());
    load(&mut fx, &other);
    // The new project has a column with the identifier of the old result.
    let tree = fx.state.snapshot().tree.clone();
    let sheet = tree
        .walk_all()
        .into_iter()
        .find(|n| {
            matches!(
                tree.node(*n).map(|x| x.kind()),
                Some(NodeKind::Worksheet { .. })
            )
        })
        .expect("a sheet");
    let columns: Vec<NodeId> = tree.children(sheet).expect("columns").to_vec();
    assert!(columns.contains(&stale_result), "the identifiers collide");
    let untouched = fx.values(stale_result);
    fx.state.select_column(sheet, columns[0]);
    fx.state
        .dispatch(Action::ExtensionUseSelection { id, sheet });
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(3.0),
    });
    fx.settle();
    assert!(fx.state.extension_overwrite_question().is_none());
    assert_eq!(
        fx.values(stale_result),
        untouched,
        "a column of the new project is not ours"
    );
    let after = fx.state.snapshot().tree.clone();
    assert_eq!(
        after.children(sheet).expect("columns").len(),
        columns.len() + 1,
        "the result is a new column"
    );
}

#[test]
fn a_crash_clears_the_previews_and_restart_works() {
    let mut fx = fixture();
    let id = fx.open();
    fx.drag(id, 5.0);
    fx.settle();
    assert!(fx.state.data_previews().tree.is_some());
    fx.process().crash("the process ended");
    fx.state.poll_extensions();
    assert!(
        fx.state.data_previews().tree.is_none(),
        "no preview of a dead process"
    );
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.tone, StatusTone::Error);
    assert!(view.can_restart);
    // A drag while it is dead is a status, not an error.
    fx.drag(id, 6.0);
    fx.state.dispatch(Action::ExtensionRestart(id));
    assert_eq!(fx.starter.starts(), 2);
    fx.state.poll_extensions();
    assert!(!fx.state.extension_view(id).expect("view").can_restart);
    fx.drag(id, 7.0);
    fx.settle();
    assert_eq!(fx.previewed(fx.y), Some(scaled(7.0)));
}

#[test]
fn stop_with_a_commit_pending_writes_nothing() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 2.0);
    let slider_before = fx.slider(id);
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(9.0),
    });
    fx.state.dispatch(Action::ExtensionStop(id));
    assert_eq!(fx.process().run_pending(), 0, "the commit was dropped");
    fx.settle();
    assert_eq!(fx.values(fx.result()), scaled(2.0));
    assert_eq!(
        fx.slider(id),
        slider_before,
        "back to the last written value"
    );
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.text, "Stopped");
    assert!(view.can_restart);
}

#[test]
fn stop_is_offered_only_after_the_delay() {
    let mut fx = fixture();
    let id = fx.open();
    fx.drag(id, 2.0);
    assert!(fx.process().take_next().is_some());
    assert!(!fx.state.extension_view(id).expect("view").can_stop);
    let long_ago = Instant::now()
        .checked_sub(Duration::from_secs(10))
        .expect("a past instant");
    fx.process().set_busy_since(long_ago);
    assert!(fx.state.extension_view(id).expect("view").can_stop);
}

#[test]
fn closing_during_a_commit_writes_nothing_and_says_so_in_orange() {
    let mut fx = fixture();
    let id = fx.open();
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(4.0),
    });
    fx.state.dispatch(Action::ExtensionClose(id));
    assert!(fx.state.extension_ids().is_empty());
    fx.state.poll_extensions();
    assert!(fx.results().is_empty());
    let message = fx.state.status().expect("a message");
    assert_eq!(message.level, StatusLevel::Warning);
}

// -- several instances, one column ----------------------------------------------------------

#[test]
fn two_extensions_on_one_column_draw_the_latest_gesture() {
    let mut fx = fixture();
    let other_file = fx.dir.path().join("extensions").join("gain2.py");
    std::fs::write(&other_file, "").expect("file");
    let a = fx.open();
    fx.state.select_column(fx.sheet, fx.y);
    fx.state.dispatch(Action::ExtensionOpen {
        path: other_file.clone(),
        sheet: Some(fx.sheet),
    });
    fx.state.dispatch(Action::ExtensionTrust(true));
    fx.state.poll_extensions();
    let ids = fx.state.extension_ids();
    assert_eq!(ids.len(), 2);
    let b = ids[1];
    fx.drag(a, 2.0);
    fx.settle();
    assert_eq!(fx.previewed(fx.y), Some(scaled(2.0)));
    fx.drag(b, 3.0);
    fx.settle();
    assert_eq!(
        fx.previewed(fx.y),
        Some(scaled(3.0)),
        "the later gesture wins"
    );
    // `a` starts a new gesture after `b`'s: it is the latest now.
    fx.state.dispatch(Action::ExtensionCancelDrag(a));
    fx.drag(a, 4.0);
    fx.settle();
    assert_eq!(
        fx.previewed(fx.y),
        Some(scaled(4.0)),
        "and the one after it"
    );
}

// -- opening ------------------------------------------------------------------------------------

#[test]
fn a_project_with_notes_opens_no_process() {
    let mut fx = fixture();
    let mut project = Project::new("Noted").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    let mut notes = ExtensionNoteEntry::new();
    notes.insert("gain".into(), NoteValue::Number(3.0));
    let mut meta = ColumnMeta::default();
    meta.extension_notes.insert("gain".into(), notes);
    let column = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&Y))
        .expect("y");
    project.set_column_meta(column, meta).expect("meta");
    let path = fx.dir.path().join("noted.stf");
    stokesforge_persistence::save(&project, &path).expect("save");
    load(&mut fx, &path);
    fx.state.poll_extensions();
    assert_eq!(fx.starter.starts(), 0, "no process was started");
    assert!(fx.state.extension_ids().is_empty());
}

#[test]
fn an_unconfirmed_file_asks_once_and_the_confirmation_is_remembered() {
    let language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().expect("dir");
    let (project, sheet, _, y, _) = project();
    let session = Session::spawn(project, None).expect("session");
    let file = dir.path().join("fresh.py");
    std::fs::write(&file, "").expect("file");
    let preferences_path = dir.path().join("preferences.json");
    let make = |session: &Session| {
        let mut state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            Preferences::load_from(Some(preferences_path.clone())),
        )
        .expect("state");
        let starter = FakeStarter::new();
        starter.set_setup(|p| p.set_ui(Some(Ok(gain_ui("Gain")))));
        state.set_extension_starter(starter.clone());
        (state, starter)
    };
    let (mut state, starter) = make(&session);
    state.select_column(sheet, y);
    state.dispatch(Action::ExtensionOpen {
        path: file.clone(),
        sheet: Some(sheet),
    });
    let question = state.extension_trust_question().expect("a question");
    assert_eq!(question.path, file);
    assert_eq!(starter.starts(), 0, "nothing runs before the answer");
    assert_eq!(state.open_dialog(), Some(OpenDialog::Question));
    state.dispatch(Action::ExtensionTrust(true));
    assert_eq!(starter.starts(), 1);
    assert!(state.extension_trust_question().is_none());
    assert!(Preferences::load_from(Some(preferences_path.clone()))
        .confirmed_extensions()
        .contains(&confirmation_key(&file)));
    // The same file, in another run of the application: no question.
    let (mut again, starter) = make(&session);
    again.dispatch(Action::ExtensionOpen {
        path: file.clone(),
        sheet: None,
    });
    assert!(again.extension_trust_question().is_none());
    assert_eq!(starter.starts(), 1);
    drop(language);
}

#[test]
fn a_refused_confirmation_starts_nothing_and_a_file_open_twice_comes_to_the_front() {
    let mut fx = fixture();
    let fresh = fx.dir.path().join("extensions").join("fresh.py");
    std::fs::write(&fresh, "").expect("file");
    fx.state.dispatch(Action::ExtensionOpen {
        path: fresh,
        sheet: None,
    });
    fx.state.dispatch(Action::ExtensionTrust(false));
    assert_eq!(fx.starter.starts(), 0);
    let id = fx.open();
    assert_eq!(fx.state.take_extension_to_front(), Some(id));
    assert_eq!(fx.state.take_extension_to_front(), None);
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: None,
    });
    assert_eq!(fx.starter.starts(), 1, "no second window of the same file");
    assert_eq!(fx.state.take_extension_to_front(), Some(id));
}

#[test]
fn a_process_that_cannot_start_is_a_message_not_an_error() {
    let mut fx = fixture();
    fx.starter.refuse_next("no interpreter");
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: None,
    });
    assert!(fx.state.extension_ids().is_empty());
    let message = fx.state.status().expect("a message");
    assert_eq!(message.level, StatusLevel::Error);
}

// -- the panel and the menu -------------------------------------------------------------------------

#[test]
fn the_panel_shows_the_data_the_widgets_and_the_status() {
    let mut fx = fixture();
    let id = fx.open();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.title, "Gain");
    assert_eq!(view.place, Place::Free);
    assert_eq!(view.inputs[0].label, "Curve");
    assert_eq!(view.inputs[0].text, "Book1 › Real");
    assert_eq!(view.status.text, "Ready");
    assert_eq!(view.widgets.len(), 3);
    assert!(matches!(
        &view.widgets[1],
        WidgetView::Button { id, availability, .. } if id == "fit" && availability.enabled
    ));
    // Busy: "Computing…".
    fx.drag(id, 3.0);
    assert!(fx.process().take_next().is_some());
    assert_eq!(
        fx.state.extension_view(id).expect("view").status.text,
        "Computing…"
    );
}

#[test]
fn without_data_the_buttons_say_why_they_are_disabled() {
    let mut fx = fixture();
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: None,
    });
    fx.state.poll_extensions();
    let id = fx.state.extension_ids()[0];
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "");
    assert_eq!(view.status.text, "Choose the data");
    match &view.widgets[1] {
        WidgetView::Button { availability, .. } => {
            assert!(!availability.enabled);
            assert_eq!(
                availability.reason.as_deref(),
                Some("Choose the data first")
            );
        }
        other => panic!("a button, got {other:?}"),
    }
    // A drag with no data is not a gesture: no job leaves.
    fx.drag(id, 3.0);
    assert_eq!(fx.process().run_pending(), 0);
    // Use Selection fills it.
    fx.state.select_column(fx.sheet, fx.y);
    fx.state.dispatch(Action::ExtensionUseSelection {
        id,
        sheet: fx.sheet,
    });
    assert_eq!(
        fx.state.extension_view(id).expect("view").inputs[0].text,
        "Book1 › Real"
    );
}

#[test]
fn an_attached_panel_chooses_among_the_curves_and_falls_back_to_a_window() {
    let mut fx = fixture();
    let id = fx.open();
    assert!(!fx.state.extension_attach_availability(id, None).enabled);
    assert!(
        fx.state
            .extension_attach_availability(id, Some(fx.graph))
            .enabled
    );
    fx.state.dispatch(Action::ExtensionAttach {
        id,
        graph: fx.graph,
    });
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.place, Place::Attached { graph: fx.graph });
    assert_eq!(view.curves.len(), 1);
    assert_eq!(view.curves[0].label, "Curve");
    assert!(view.curves[0].selected);
    fx.commit(id, 2.0);
    // The hidden source stays the choice; the result is not offered.
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.curves.len(), 1);
    assert_eq!(view.curves[0].curve, CurveRef::Column(fx.y));
    fx.state.dispatch(Action::ExtensionDetach(id));
    assert_eq!(
        fx.state.extension_view(id).expect("view").place,
        Place::Free
    );
    // A graph that disappears frees the panel.
    fx.state.dispatch(Action::ExtensionAttach {
        id,
        graph: fx.graph,
    });
    fx.state.dispatch(Action::DeleteObjects(vec![fx.graph]));
    fx.state.poll_extensions();
    assert_eq!(
        fx.state.extension_view(id).expect("view").place,
        Place::Free
    );
}

/// #766: the curve picker names a series as the legend renders it. Witness:
/// `series.name.clone()`.
#[test]
fn the_curve_picker_shows_the_value_of_a_typed_variable() {
    let mut fx = fixture();
    let id = fx.open();
    let mut spec = match fx.state.tree().node(fx.graph).expect("graph").kind() {
        NodeKind::Graph { spec, .. } => spec.clone(),
        _ => panic!("not a graph"),
    };
    spec.panels.get_mut(0).expect("layer").series[0].name = "#ln".into();
    fx.state.dispatch(Action::SetPlotSpec {
        graph: fx.graph,
        spec,
    });
    fx.state.dispatch(Action::ExtensionAttach {
        id,
        graph: fx.graph,
    });
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.curves[0].label, "Real");
}

/// #766: an unnamed curve of the picker reads like in the other lists, from
/// the « Text from » setting of its layer. Witness: take the label of the
/// column.
#[test]
fn the_curve_picker_names_an_unnamed_curve_like_the_other_lists() {
    let mut fx = fixture();
    let id = fx.open();
    let mut spec = match fx.state.tree().node(fx.graph).expect("graph").kind() {
        NodeKind::Graph { spec, .. } => spec.clone(),
        _ => panic!("not a graph"),
    };
    let layer = spec.panels.get_mut(0).expect("layer");
    layer.series[0].name.clear();
    layer.legend.text.from = stokesforge_plot::LegendTextFrom::ShortName;
    fx.state.dispatch(Action::SetPlotSpec {
        graph: fx.graph,
        spec,
    });
    fx.state.dispatch(Action::ExtensionAttach {
        id,
        graph: fx.graph,
    });
    let view = fx.state.extension_view(id).expect("view");
    // The long name of the column is "Real".
    assert_eq!(view.curves[0].label, "Y");
}

// -- "row" series (#767) ------------------------------------------------------

/// A series plotting row `row` of the fixture's sheet, anchored on `anchor`.
fn row_series(fx: &Fx, anchor: NodeId, row: usize) -> SeriesSpec {
    let mut series = SeriesSpec::new_xy(fx.x, anchor);
    series.name = format!("Row {}", row + 1);
    series.row = Some(row);
    series
}

/// Gives every column an x', which a "row" series needs to have points.
fn set_x_primes(fx: &mut Fx) {
    for (at, column) in [fx.x, fx.y].into_iter().enumerate() {
        let mut meta = fx.state.column_meta(column);
        meta.x_prime = Some(at as f64 + 1.0);
        fx.handle()
            .execute(Command::SetColumnMeta { column, meta })
            .expect("x prime");
    }
    fx.state.refresh();
}

/// Replaces the series of the single layer of the fixture's graph.
fn set_series(fx: &mut Fx, series: Vec<SeriesSpec>) {
    let mut spec = fx.spec();
    spec.panels.get_mut(0).expect("layer").series = series;
    fx.state.dispatch(Action::SetPlotSpec {
        graph: fx.graph,
        spec,
    });
}

/// A second graph plotting `series`, with written ranges.
fn add_graph(fx: &mut Fx, series: Vec<SeriesSpec>) -> NodeId {
    let mut panel = PanelSpec {
        bottom: written(0.0, 5.0),
        left: written(0.0, 5.0),
        ..PanelSpec::default()
    };
    panel.series = series;
    let parent = fx.state.snapshot().tree.root();
    fx.handle()
        .execute(Command::AddGraph {
            parent,
            name: Some("Rows".into()),
            spec: PlotSpec::default().with_panels(stokesforge_plot::Panels::one(panel)),
        })
        .expect("graph");
    fx.state.refresh();
    graphs(&fx.state)
        .into_iter()
        .find(|graph| *graph != fx.graph)
        .expect("the second graph")
}

/// Opens the gain extension with `column` as its Data.
fn open_on_column(fx: &mut Fx, column: NodeId) -> ExtensionId {
    fx.state.select_column(fx.sheet, column);
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: Some(fx.sheet),
    });
    fx.state.poll_extensions();
    *fx.state.extension_ids().last().expect("an id")
}

fn attach(fx: &mut Fx, id: ExtensionId) {
    fx.state.dispatch(Action::ExtensionAttach {
        id,
        graph: fx.graph,
    });
}

/// The fixture of the rows: an x' on X and Y, X apart from Y, so that row 3
/// reads `[30, 3]`; the graph plots the curves of `rows` alone.
fn row_fixture(rows: &[usize]) -> Fx {
    let mut fx = fixture();
    set_x_primes(&mut fx);
    fx.edit_cells(fx.x, &[10.0, 20.0, 30.0, 40.0]);
    let series = rows.iter().map(|row| row_series(&fx, fx.y, *row)).collect();
    set_series(&mut fx, series);
    fx
}

fn row_curve(fx: &Fx, row: usize) -> CurveRef {
    CurveRef::Row {
        sheet: fx.sheet,
        row,
    }
}

/// Opens the panel on a free Data, attaches it and picks row `row`.
fn open_on_row(fx: &mut Fx, row: usize) -> ExtensionId {
    let id = fx.open();
    attach(fx, id);
    let curve = row_curve(fx, row);
    fx.state
        .dispatch(Action::ExtensionChooseCurve { id, curve });
    id
}

/// The columns of the sheet linked to the fixture's, as (name, values).
fn linked(fx: &Fx) -> Vec<(String, Vec<f64>)> {
    linked_ids(fx)
        .into_iter()
        .map(|(name, id)| (name, fx.values(id)))
        .collect()
}

fn linked_ids(fx: &Fx) -> Vec<(String, NodeId)> {
    let tree = &fx.state.snapshot().tree;
    let Some((sheet, _)) = tree.transposed_from(fx.sheet) else {
        return Vec::new();
    };
    tree.children(sheet)
        .expect("columns")
        .iter()
        .map(|id| (tree.node(*id).expect("column").name().to_string(), *id))
        .collect()
}

/// What each series of the graph draws in `tree`, as (x, y).
fn drawn(tree: &Tree, graph: NodeId) -> Vec<(Vec<f64>, Vec<f64>)> {
    let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) else {
        panic!("a graph");
    };
    stokesforge_core::resolve::resolve_spec(tree, spec).panels[0]
        .series
        .iter()
        .map(|series| {
            (
                series.x.as_ref().expect("x").as_slice().to_vec(),
                series.y.as_ref().expect("y").as_slice().to_vec(),
            )
        })
        .collect()
}

fn status(fx: &Fx, id: ExtensionId) -> (String, StatusTone) {
    let status = fx.state.extension_view(id).expect("view").status;
    (status.text, status.tone)
}

/// #767: a row curve gives the extension the cells of its row, and the result
/// lands in the linked sheet. Witness: send the anchor column.
#[test]
fn a_write_on_a_row_curve_reads_the_row_and_lands_in_its_linked_sheet() {
    let mut fx = row_fixture(&[2]);
    let id = fx.open();
    attach(&mut fx, id);
    fx.commit(id, 2.0);
    let jobs = fx.process().left();
    assert_eq!(*jobs.last().expect("a job").columns[0].values, [30.0, 3.0]);
    let columns = linked(&fx);
    assert_eq!(columns.len(), 3, "{columns:?}");
    assert_eq!(columns[1], ("Row 3".to_string(), vec![30.0, 3.0]));
    assert_eq!(columns[2].1, [60.0, 6.0]);
    assert!(fx.results().is_empty(), "nothing in the source sheet");
}

/// #767: every plotted row is listed, before the column curves, by its name.
/// Witness: leave the row series out of the list; keep the list in graph order.
#[test]
fn the_picker_lists_each_row_curve_before_the_column_curves() {
    let mut fx = row_fixture(&[0, 1, 2]);
    let mut series = fx.spec().panels[0].series.clone();
    let mut ordinary = SeriesSpec::new_xy(fx.x, fx.y);
    ordinary.name = "Curve".into();
    series.insert(0, ordinary);
    set_series(&mut fx, series);
    let id = open_on_row(&mut fx, 2);
    assert_eq!(listed(&fx, id), ["Row 1", "Row 2", "Row 3", "Curve"]);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 3");
    assert!(view.curves[2].selected);
}

/// #767: attaching, picking and closing write nothing. Witness: transpose at
/// the pick.
#[test]
fn picking_a_row_writes_nothing() {
    let mut fx = row_fixture(&[0, 2]);
    let before = fx.state.snapshot().history.undo_label.clone();
    let id = open_on_row(&mut fx, 2);
    fx.settle();
    fx.state.dispatch(Action::ExtensionClose(id));
    fx.settle();
    assert_eq!(fx.state.snapshot().history.undo_label, before);
    assert!(linked(&fx).is_empty());
}

/// #767: the first write on a row, sheet included, is one entry. Witness:
/// transpose when the row is picked.
#[test]
fn one_undo_takes_back_a_first_write_on_a_row() {
    let mut fx = row_fixture(&[2]);
    let (spec, label) = (fx.spec(), fx.state.snapshot().history.undo_label.clone());
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    let written = fx.spec();
    fx.undo();
    assert_eq!(fx.spec(), spec);
    assert!(linked(&fx).is_empty());
    assert_eq!(fx.state.snapshot().history.undo_label, label);
    assert_eq!(fx.slider(id), 1.0);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 3");
    fx.state.dispatch(Action::Redo);
    fx.state.poll_extensions();
    assert_eq!(fx.spec(), written);
    assert_eq!(linked(&fx)[2].1, [60.0, 6.0]);
}

/// #767: a drag moves the curve of the row alone, on screen only. Witness:
/// preview on the anchor column.
#[test]
fn a_drag_on_a_row_moves_that_curve_alone() {
    let mut fx = row_fixture(&[0, 2]);
    let id = open_on_row(&mut fx, 2);
    let before = drawn(&fx.state.snapshot().tree, fx.graph);
    fx.drag(id, 5.0);
    fx.settle();
    let shown = fx.state.data_previews().tree.expect("a preview");
    let after = drawn(&shown, fx.graph);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1], (vec![1.0, 2.0], vec![150.0, 15.0]));
    assert_eq!(drawn(&fx.state.snapshot().tree, fx.graph), before);
    assert!(linked(&fx).is_empty());
}

/// #767: the written row curve gives its place to an ordinary curve of the
/// linked sheet that keeps its look; the other rows stay. Witness: keep `row`
/// on the copy.
#[test]
fn a_write_replaces_the_row_curve_by_a_curve_of_the_linked_sheet() {
    let mut fx = row_fixture(&[2, 3]);
    let mut series = fx.spec().panels[0].series.clone();
    for series in &mut series {
        series.group = Some(1);
        series.x_error = Some(fx.x);
        series.y_error = Some(fx.y);
    }
    series[0].line.color = "#00bb00".into();
    set_series(&mut fx, series);
    let before = fx.spec().panels[0].series.clone();
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    let after = fx.spec().panels[0].series.clone();
    let columns = linked_ids(&fx);
    assert_eq!(after.len(), 3);
    assert!(!after[0].visible);
    assert_eq!(after[2], before[1], "row 4 is left alone");
    let mut wanted = before[0].clone();
    wanted.row = None;
    wanted.x = Some(columns[0].1);
    wanted.y = columns[2].1;
    wanted.x_error = None;
    wanted.y_error = None;
    assert_eq!(after[1], wanted);
}

/// #767: the sheet an analysis made is reused, and the preview stays on the
/// curve on screen, the row's. Witness: preview on the "Row 3" column.
#[test]
fn a_row_already_transposed_is_read_from_its_column_and_previewed_on_its_curve() {
    let mut fx = row_fixture(&[2]);
    fx.handle()
        .execute(Command::TransposeRows {
            source: fx.sheet,
            rows: vec![2],
        })
        .expect("analysis");
    fx.state.refresh();
    let id = open_on_row(&mut fx, 2);
    fx.drag(id, 5.0);
    fx.settle();
    let shown = fx.state.data_previews().tree.expect("a preview");
    assert_eq!(drawn(&shown, fx.graph)[0].1, [150.0, 15.0]);
    fx.commit(id, 2.0);
    let columns = linked(&fx);
    assert_eq!(columns.len(), 3, "one Row 3 column: {columns:?}");
    assert_eq!(columns[2].1, [60.0, 6.0]);
    assert_eq!(status(&fx, id).0, "Ready");
}

/// #767: a row is compared by its values. Witness: compare versions.
#[test]
fn only_a_change_of_the_row_read_is_data_changed() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    assert_eq!(status(&fx, id).0, "Ready", "its own write changes nothing");
    fx.edit_cells(fx.x, &[10.0, 20.0, 30.0, 99.0]);
    assert_eq!(status(&fx, id).0, "Ready", "another row");
    fx.edit_cells(fx.x, &[10.0, 20.0, 31.0, 99.0]);
    assert_eq!(
        status(&fx, id),
        ("Data changed".into(), StatusTone::Warning)
    );
}

/// #767: the panel keeps the row number; rows inserted above make its data
/// change, and nothing is written before Update. Witness: compare versions of
/// the panel's own column only.
#[test]
fn a_row_inserted_above_is_data_changed_and_waits_for_update() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    let result = linked_ids(&fx)[2].1;
    fx.handle()
        .execute(Command::InsertRows {
            sheet: fx.sheet,
            at: 0,
            count: 1,
        })
        .expect("insert");
    fx.state.refresh();
    fx.settle();
    let label = fx.state.snapshot().history.undo_label.clone();
    assert_eq!(
        status(&fx, id),
        ("Data changed".into(), StatusTone::Warning)
    );
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 3");
    assert_eq!(fx.values(result), [60.0, 6.0]);
    assert_eq!(fx.state.snapshot().history.undo_label, label);
    fx.state.dispatch(Action::ExtensionUpdate(id));
    fx.settle();
    assert_eq!(fx.values(result), [40.0, 4.0], "what row 3 holds now");
}

/// #767: a row that cannot be transposed says why, sends nothing, and another
/// curve can be picked at once. Witness: ignore the refusal.
#[test]
fn a_row_with_text_is_refused_with_its_column_and_blocks_nothing() {
    let mut fx = row_fixture(&[2]);
    let mut series = fx.spec().panels[0].series.clone();
    let mut ordinary = SeriesSpec::new_xy(fx.x, fx.x);
    ordinary.name = "Curve".into();
    series.push(ordinary);
    set_series(&mut fx, series);
    fx.handle()
        .execute(Command::SetColumnType {
            column: fx.y,
            column_type: ColumnType::Mixed,
        })
        .expect("mixed");
    fx.handle()
        .execute(Command::SetCells {
            column: fx.y,
            start: 0,
            values: ValueBlock::Mixed(vec![MixedCell::Text("n/a".into())]),
            expected_version: None,
        })
        .expect("text");
    fx.state.refresh();
    let id = open_on_row(&mut fx, 2);
    let (text, tone) = status(&fx, id);
    assert_eq!(tone, StatusTone::Error);
    assert!(text.starts_with("Column B (Y) contains text"), "{text}");
    fx.commit(id, 2.0);
    assert!(fx.process().left().is_empty());
    assert!(linked(&fx).is_empty());
    let curve = CurveRef::Column(fx.x);
    fx.state
        .dispatch(Action::ExtensionChooseCurve { id, curve });
    assert_eq!(status(&fx, id).0, "Ready");
    fx.commit(id, 2.0);
    assert_eq!(fx.values(fx.result()), [20.0, 40.0, 60.0, 80.0]);
}

/// #767: the rows share one linked sheet, yet the result of one is never taken
/// for another's, after a reopening either. Witness: count every same-named
/// result of the sheet as an earlier one.
#[test]
fn a_write_on_row_4_after_reopening_leaves_the_result_of_row_3() {
    let mut fx = row_fixture(&[2, 3]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    let curve = row_curve(&fx, 3);
    fx.state
        .dispatch(Action::ExtensionChooseCurve { id, curve });
    fx.commit(id, 3.0);
    let row_3 = linked_ids(&fx)[2].1;
    let shown = fx.spec().panels[0].series[1].clone();
    assert_eq!(shown.y, row_3);
    save_and_reopen(&mut fx);
    fx.state.dispatch(Action::ExtensionClose(id));
    let again = open_on_row(&mut fx, 3);
    fx.commit(again, 4.0);
    let series = fx.spec().panels[0].series.clone();
    assert_eq!(series[1], shown, "the result of row 3 is still shown");
    assert_eq!(fx.values(row_3), [60.0, 6.0]);
    assert_eq!(series.len(), 5, "row 4 has a new result in its old place");
    assert!(!series[3].visible && series[4].visible);
}

/// The panel closed and opened again, with `column` selected if any.
fn reopen(fx: &mut Fx, id: ExtensionId, column: Option<NodeId>) -> ExtensionId {
    fx.state.dispatch(Action::ExtensionClose(id));
    match column {
        Some(column) => open_on_column(fx, column),
        None => {
            fx.state.dispatch(Action::ExtensionOpen {
                path: fx.file.clone(),
                sheet: None,
            });
            fx.state.poll_extensions();
            *fx.state.extension_ids().last().expect("an id")
        }
    }
}

/// What the last commit of the open process read.
fn job_values(fx: &Fx) -> Vec<f64> {
    fx.process().left().last().expect("a job").columns[0]
        .values
        .to_vec()
}

/// #767: after a reopening, Attach takes the source of the extension's own
/// result, even hidden, and lists each curve once, whether nothing or the
/// result itself was chosen. Witness: know the results of the open instance
/// only.
#[test]
fn attaching_after_a_reopening_takes_the_source_of_the_result_row() {
    for pick_the_result in [false, true] {
        let mut fx = row_fixture(&[2, 3]);
        let id = open_on_row(&mut fx, 2);
        fx.commit(id, 2.0);
        fx.commit(id, 1.3);
        let result = linked_ids(&fx)[2].1;
        save_and_reopen(&mut fx);
        let again = reopen(&mut fx, id, pick_the_result.then_some(result));
        attach(&mut fx, again);
        fx.state.poll_extensions();
        assert_eq!(listed(&fx, again), ["Row 3", "Row 4"], "{pick_the_result}");
        let view = fx.state.extension_view(again).expect("view");
        assert_eq!(view.inputs[0].text, "Book1 › Row 3");
        assert_eq!(fx.slider(again), 1.3, "from the notes of the row");
        fx.commit(again, 3.3);
        assert_eq!(job_values(&fx), [30.0, 3.0]);
    }
}

/// #767: the same for an ordinary column.
#[test]
fn attaching_after_a_reopening_takes_the_source_of_the_result_column() {
    for pick_the_result in [false, true] {
        let mut fx = fixture();
        let id = fx.open();
        fx.commit(id, 1.3);
        let result = fx.result();
        save_and_reopen(&mut fx);
        let again = reopen(&mut fx, id, pick_the_result.then_some(result));
        attach(&mut fx, again);
        let view = fx.state.extension_view(again).expect("view");
        assert_eq!(view.inputs[0].text, "Book1 › Real", "{pick_the_result}");
        assert!(view.curves.len() <= 1, "{:?}", view.curves);
        fx.commit(again, 3.3);
        assert_eq!(job_values(&fx), Y);
        assert_eq!(fx.values(fx.result()), scaled(3.3));
    }
}

/// #767: a result of a row is an ordinary curve for the next extension.
/// Witness: keep `row` on the copy.
#[test]
fn a_second_extension_on_the_result_of_a_row_takes_the_ordinary_path() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    fx.state.dispatch(Action::ExtensionClose(id));
    let other = fx.file.with_file_name("other.py");
    std::fs::write(&other, "").expect("file");
    fx.state.dispatch(Action::ExtensionOpen {
        path: other,
        sheet: None,
    });
    fx.state.dispatch(Action::ExtensionTrust(true));
    fx.state.poll_extensions();
    let second = fx.state.extension_ids()[0];
    attach(&mut fx, second);
    fx.commit(second, 10.0);
    let columns = linked(&fx);
    assert_eq!(columns.len(), 4, "{columns:?}");
    assert_eq!(columns[3].1, [600.0, 60.0]);
}

/// #767: attaching to a graph of row curves takes the first of them. Witness:
/// keep the Data when only rows are plotted.
#[test]
fn attaching_to_a_graph_of_row_curves_takes_the_first_row() {
    let mut fx = row_fixture(&[1, 2]);
    let x = fx.x;
    let id = open_on_column(&mut fx, x);
    attach(&mut fx, id);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 2");
    assert_eq!(listed(&fx, id), ["Row 2", "Row 3"]);
}

/// #767: a row curve anchored on the current Data is not that Data. Witness:
/// count a row series as a curve of its anchor column.
#[test]
fn attaching_takes_the_first_curve_when_the_data_is_only_a_row_anchor() {
    let mut fx = fixture();
    let id = fx.open();
    let row = row_series(&fx, fx.y, 0);
    let other = SeriesSpec::new_xy(fx.x, fx.x);
    set_series(&mut fx, vec![row, other]);
    attach(&mut fx, id);
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 1");
}

/// #767: a column that no curve plots cannot be picked, even when a row curve
/// is anchored on it. Witness: list a row series as its anchor column.
#[test]
fn choosing_the_anchor_of_a_row_curve_changes_nothing() {
    let mut fx = row_fixture(&[0]);
    let x = fx.x;
    let id = open_on_column(&mut fx, x);
    attach(&mut fx, id);
    let curve = CurveRef::Column(fx.y);
    fx.state
        .dispatch(Action::ExtensionChooseCurve { id, curve });
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs[0].text, "Book1 › Row 1");
}

/// #767: the write leaves the row curves of the source alone. Witness: replace
/// a row series like a column series.
#[test]
fn a_commit_leaves_the_row_curves_anchored_on_the_source_alone() {
    let mut fx = fixture();
    set_x_primes(&mut fx);
    let rows = vec![row_series(&fx, fx.y, 0), row_series(&fx, fx.y, 1)];
    let second = add_graph(&mut fx, rows);
    let rows_before = fx.state.plot_spec(second).expect("spec");
    let id = fx.open();
    let original = fx.spec();
    fx.commit(id, 3.0);
    assert_eq!(fx.state.plot_spec(second).expect("spec"), rows_before);
    let series = fx.spec().panels[0].series.clone();
    assert_eq!(series.len(), 2, "the ordinary curve is still replaced");
    assert!(!series[0].visible);
    assert_eq!(series[1].y, fx.result());
    fx.undo();
    assert_eq!(fx.spec(), original);
    assert_eq!(fx.state.plot_spec(second).expect("spec"), rows_before);
    assert!(fx.results().is_empty());
}

/// #767: a visible row curve does not count as "the source is shown", so a
/// reopened project still replaces its earlier result. Witness: count the row
/// series among the visible sources.
#[test]
fn a_row_curve_of_the_source_does_not_keep_the_earlier_result_shown() {
    let mut fx = fixture();
    set_x_primes(&mut fx);
    let id = fx.open();
    fx.commit(id, 3.0);
    let mut series = fx.spec().panels[0].series.clone();
    let row = row_series(&fx, fx.y, 0);
    series.push(row.clone());
    set_series(&mut fx, series);
    save_and_reopen(&mut fx);
    fx.state.dispatch(Action::ExtensionClose(id));
    let again = fx.open();
    fx.commit(again, 5.0);
    let new = fx.results()[1];
    let series = fx.spec().panels[0].series.clone();
    let columns: Vec<NodeId> = series
        .iter()
        .filter(|s| s.visible && s.row.is_none())
        .map(|s| s.y)
        .collect();
    assert_eq!(columns, vec![new], "the earlier result gave up its place");
    let rows: Vec<&SeriesSpec> = series.iter().filter(|s| s.row.is_some()).collect();
    assert_eq!(rows, vec![&row]);
}

/// #767: a row curve anchored on the result column does not plot the result, so
/// a rescaling button leaves its graph alone. Witness: count the row series
/// among the plotted results.
#[test]
fn a_rescaling_button_leaves_a_graph_of_row_curves_alone() {
    let mut fx = fixture();
    set_x_primes(&mut fx);
    let id = fx.open();
    fx.commit(id, 50.0);
    let row = row_series(&fx, fx.result(), 0);
    let second = add_graph(&mut fx, vec![row]);
    let before = fx.state.plot_spec(second).expect("spec");
    fx.state.dispatch(Action::ExtensionButton {
        id,
        widget: "fit".into(),
    });
    fx.settle();
    assert_eq!(fx.state.plot_spec(second).expect("spec"), before);
}

/// #767: a panel already attached when the curves of its graph become rows
/// keeps its Data and its place, lists the rows, and its write leaves them
/// alone. Witness: switch the Data by itself; replace a row series like a
/// column series.
#[test]
fn an_attached_panel_keeps_its_data_when_its_graph_turns_into_row_curves() {
    let mut fx = fixture();
    set_x_primes(&mut fx);
    let id = fx.open();
    attach(&mut fx, id);
    let row = row_series(&fx, fx.y, 0);
    set_series(&mut fx, vec![row]);
    let before = fx.spec();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(listed(&fx, id), ["Row 1"]);
    assert_eq!(view.inputs[0].text, "Book1 › Real");
    assert_eq!(view.place, Place::Attached { graph: fx.graph });
    fx.commit(id, 2.0);
    assert_eq!(fx.values(fx.result()), scaled(2.0));
    assert_eq!(fx.spec(), before);
}

// -- one result per curve (#767) -------------------------------------------------

/// Opens the panel, attached, on a graph of the curves Y ("Curve") and X, with
/// `keep_results` as given.
fn two_curves(keep_results: bool) -> (Fx, ExtensionId) {
    let mut fx = fixture();
    fx.starter.set_setup(move |process| {
        let mut ui = gain_ui("Gain");
        ui.keep_results = keep_results;
        process.set_ui(Some(Ok(ui)));
        process.set_compute(gain_tool);
    });
    let mut first = SeriesSpec::new_xy(fx.x, fx.y);
    first.name = "Curve".into();
    let mut second = SeriesSpec::new_xy(fx.x, fx.x);
    second.name = "Other".into();
    set_series(&mut fx, vec![first, second]);
    let id = fx.open();
    attach(&mut fx, id);
    (fx, id)
}

fn choose(fx: &mut Fx, id: ExtensionId, column: NodeId) {
    fx.state.dispatch(Action::ExtensionChooseCurve {
        id,
        curve: CurveRef::Column(column),
    });
}

fn listed(fx: &Fx, id: ExtensionId) -> Vec<String> {
    let view = fx.state.extension_view(id).expect("view");
    view.curves.iter().map(|c| c.label.clone()).collect()
}

/// #767: each curve keeps its result, and the one worked on stays listed.
/// Witness: key the results by output alone; drop `worked_on`.
#[test]
fn another_curve_gets_its_own_result_and_both_stay_listed() {
    let (mut fx, id) = two_curves(true);
    fx.commit(id, 2.0);
    let first = fx.result();
    let x = fx.x;
    choose(&mut fx, id, x);
    fx.commit(id, 3.0);
    assert_eq!(fx.results().len(), 2);
    assert_eq!(fx.values(first), scaled(2.0));
    assert_eq!(listed(&fx, id), ["Curve", "Other"]);
    let y = fx.y;
    choose(&mut fx, id, y);
    fx.commit(id, 4.0);
    assert_eq!(fx.results().len(), 2, "its own result again, no third one");
    assert_eq!(fx.values(first), scaled(4.0));
    assert!(fx.state.extension_overwrite_question().is_none());
}

/// #767: with `keep_results` off the panel has one result, which the next
/// curve replaces. Witness: ignore the key.
#[test]
fn without_keep_results_the_next_curve_replaces_the_result() {
    let (mut fx, id) = two_curves(false);
    fx.commit(id, 2.0);
    let first = fx.result();
    let x = fx.x;
    choose(&mut fx, id, x);
    fx.commit(id, 3.0);
    assert_eq!(fx.results(), [first]);
    assert_eq!(fx.values(first), scaled(3.0));
    assert_eq!(listed(&fx, id), ["Curve", "Other"]);
}

/// #767: a commit that waits for the pipeline is replaced by a newer one of
/// its own curve only. Witness: keep one queued commit for all curves.
#[test]
fn a_queued_result_survives_a_commit_on_another_curve() {
    let (mut fx, id) = two_curves(true);
    let gain = |fx: &mut Fx, gain: f64| {
        fx.state.dispatch(Action::ExtensionSetValue {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(gain),
        });
    };
    let (x, y) = (fx.x, fx.y);
    // In flight: submitted by the poll, its report not read yet.
    gain(&mut fx, 2.0);
    fx.process().run_pending();
    fx.state.poll_extensions();
    // Both finish before the state reads either of them.
    choose(&mut fx, id, x);
    gain(&mut fx, 3.0);
    fx.process().run_pending();
    choose(&mut fx, id, y);
    gain(&mut fx, 4.0);
    fx.process().run_pending();
    fx.settle();
    let written: Vec<Vec<f64>> = fx.results().iter().map(|r| fx.values(*r)).collect();
    assert_eq!(written, [scaled(4.0), scaled(3.0)]);
}

/// #767: another curve picked while a write is on its way: the result goes to
/// the first curve and the report says nothing of the second, which reads
/// "Ready", whether the write is applied or refused. Witness: take the report
/// for the Data shown.
#[test]
fn a_report_that_arrives_after_another_pick_leaves_the_new_data_alone() {
    for refused in [false, true] {
        let mut fx = row_fixture(&[2, 3]);
        let id = open_on_row(&mut fx, 2);
        fx.state.dispatch(Action::ExtensionSetValue {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(2.0),
        });
        if refused {
            // The row changes during the computation: the write is refused.
            fx.edit_cells(fx.x, &[10.0, 20.0, 31.0, 40.0]);
        }
        fx.process().run_pending();
        fx.state.poll_extensions();
        let curve = row_curve(&fx, 3);
        fx.state
            .dispatch(Action::ExtensionChooseCurve { id, curve });
        fx.settle();
        assert_eq!(
            status(&fx, id),
            ("Ready".into(), StatusTone::Plain),
            "refused: {refused}"
        );
        assert_eq!(fx.slider(id), 1.0);
        let columns = linked(&fx);
        if refused {
            assert!(columns.is_empty(), "{columns:?}");
        } else {
            assert_eq!(columns[1].1, [30.0, 3.0]);
            assert_eq!(columns[2].1, [60.0, 6.0]);
        }
    }
}

/// The visible curves of the graph, in order.
fn visible(fx: &Fx) -> Vec<(NodeId, Option<usize>)> {
    fx.spec().panels[0]
        .series
        .iter()
        .filter(|s| s.visible)
        .map(|s| (s.y, s.row))
        .collect()
}

/// #767: a single result that moves to another curve gives the previous one
/// back its curve and takes the place of the new one, in one entry; after an
/// undo as well. Witness: leave the follow-up to the new columns.
#[test]
fn a_single_result_that_moves_shows_the_previous_curve_again() {
    let (mut fx, id) = two_curves(false);
    let (x, y) = (fx.x, fx.y);
    fx.commit(id, 2.0);
    let result = fx.result();
    assert_eq!(visible(&fx), [(result, None), (x, None)]);
    let first = fx.spec();
    choose(&mut fx, id, x);
    fx.commit(id, 3.0);
    assert_eq!(visible(&fx), [(y, None), (result, None)]);
    assert_eq!(fx.spec().panels[0].series.len(), 3);
    assert_eq!(listed(&fx, id), ["Curve", "Other"]);
    fx.undo();
    assert_eq!(fx.spec(), first);
    fx.commit(id, 4.0);
    assert_eq!(visible(&fx), [(y, None), (result, None)]);
}

/// A column of another workbook, holding `values`.
fn other_sheet_column(fx: &mut Fx, values: &[f64]) -> (NodeId, NodeId) {
    let parent = fx.state.snapshot().tree.root();
    fx.handle()
        .execute(Command::AddWorkbook {
            parent,
            name: Some("Book2".into()),
        })
        .expect("book");
    fx.state.refresh();
    let tree = fx.state.snapshot().tree.clone();
    let book = *tree
        .children(tree.root())
        .expect("children")
        .iter()
        .find(|id| tree.node(**id).is_some_and(|n| n.name() == "Book2"))
        .expect("Book2");
    let sheet = tree.children(book).expect("sheets")[0];
    fx.handle()
        .execute(Command::AddColumn {
            sheet,
            index: None,
            name: Some("V".into()),
            column: Column::from_f64(values),
        })
        .expect("column");
    fx.state.refresh();
    let tree = &fx.state.snapshot().tree;
    let column = *tree.children(sheet).expect("columns").last().expect("V");
    (sheet, column)
}

/// #767: the single result is a new column when the next curve's results go
/// to another sheet, from a column to a row and back. Witness: reuse the
/// column whatever its sheet.
#[test]
fn a_single_result_takes_a_new_column_in_another_sheet() {
    for row_first in [false, true] {
        let mut fx = row_fixture(&[2]);
        fx.starter.set_setup(|process| {
            let mut ui = gain_ui("Gain");
            ui.keep_results = false;
            process.set_ui(Some(Ok(ui)));
            process.set_compute(gain_tool);
        });
        let (other, v) = other_sheet_column(&mut fx, &Y);
        let mut series = fx.spec().panels[0].series.clone();
        series.push(SeriesSpec::new_xy(fx.x, v));
        set_series(&mut fx, series);
        let id = fx.open();
        attach(&mut fx, id);
        let (row, column) = (row_curve(&fx, 2), CurveRef::Column(v));
        let (first, second) = if row_first {
            (row, column)
        } else {
            (column, row)
        };
        for (curve, gain) in [(first, 2.0), (second, 3.0)] {
            fx.state
                .dispatch(Action::ExtensionChooseCurve { id, curve });
            fx.commit(id, gain);
            assert_eq!(status(&fx, id).0, "Ready", "row first: {row_first}");
        }
        assert!(fx.state.extension_overwrite_question().is_none());
        let shown = drawn_visible(&fx);
        assert_eq!(shown.len(), 2, "{shown:?}");
        if row_first {
            let tree = &fx.state.snapshot().tree;
            let result = *tree.children(other).expect("columns").last().expect("y2");
            assert_eq!(fx.values(result), scaled(3.0));
            assert_eq!(shown[0], (vec![1.0, 2.0], vec![30.0, 3.0]), "the row");
            assert_eq!(shown[1].1, scaled(3.0));
        } else {
            assert_eq!(shown[0], (vec![1.0, 2.0], vec![90.0, 9.0]));
            assert_eq!(shown[1].1, Y);
        }
    }
}

/// What the visible curves of the graph draw.
fn drawn_visible(fx: &Fx) -> Vec<(Vec<f64>, Vec<f64>)> {
    let tree = &fx.state.snapshot().tree;
    drawn(tree, fx.graph)
        .into_iter()
        .zip(fx.spec().panels[0].series.iter())
        .filter(|(_, series)| series.visible)
        .map(|(drawn, _)| drawn)
        .collect()
}

/// Types a text in the cell `row` of the column Y, which no row can then be
/// read across.
fn type_text(fx: &mut Fx, row: usize) {
    fx.handle()
        .execute(Command::SetColumnType {
            column: fx.y,
            column_type: ColumnType::Mixed,
        })
        .expect("mixed");
    fx.handle()
        .execute(Command::SetCells {
            column: fx.y,
            start: row,
            values: ValueBlock::Mixed(vec![MixedCell::Text("n/a".into())]),
            expected_version: None,
        })
        .expect("text");
    fx.state.refresh();
    fx.settle();
}

/// #767: a release on a refused row closes the gesture of the drag: the
/// sliders go back to what was written and follow again. Witness: return
/// without closing it.
#[test]
fn a_release_on_a_refused_row_closes_the_gesture() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    type_text(&mut fx, 2);
    fx.drag(id, 7.0);
    fx.state.dispatch(Action::ExtensionRelease(id));
    fx.settle();
    assert_eq!(fx.slider(id), 2.0);
    fx.undo();
    fx.undo();
    fx.edit_cells(fx.x, &[10.0, 20.0, 31.0, 40.0]);
    assert_eq!(status(&fx, id).0, "Data changed");
}

/// #767: a text typed in another row refuses the row read; once undone, its
/// values are the ones the panel saw. Witness: judge the Data while refused.
#[test]
fn a_refusal_that_is_undone_is_not_data_changed() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    type_text(&mut fx, 0);
    assert_eq!(status(&fx, id).1, StatusTone::Error);
    fx.undo();
    fx.undo();
    fx.settle();
    assert_eq!(status(&fx, id), ("Ready".into(), StatusTone::Plain));
}

/// #767, not fixed: in a layer where a row curve comes before the column
/// curve, the copy of the row becomes the first ordinary series, and an
/// automatic axis title (which reads that one) moves to the result.
#[test]
#[ignore = "the copy of a row curve becomes the column an automatic axis title reads"]
fn a_write_on_a_row_leaves_the_automatic_axis_titles_alone() {
    let mut fx = row_fixture(&[2]);
    let mut spec = fx.spec();
    let layer = spec.panels.get_mut(0).expect("layer");
    layer.series.push(SeriesSpec::new_xy(fx.x, fx.x));
    layer.bottom.label = stokesforge_plot::AXIS_TITLE_TEMPLATE.to_owned();
    layer.left.label = stokesforge_plot::AXIS_TITLE_TEMPLATE.to_owned();
    fx.state.dispatch(Action::SetPlotSpec {
        graph: fx.graph,
        spec,
    });
    let read = |fx: &Fx| {
        let spec = fx.spec();
        let tree = &fx.state.snapshot().tree;
        [TextTarget::BottomAxis(0), TextTarget::LeftAxis(0)]
            .map(|target| text_context(tree, &spec, target))
    };
    let before = read(&fx);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    assert_eq!(read(&fx), before);
}

/// #767: a "Row N" column edited by hand is what is read, not the source row.
/// Witness: always read the source.
#[test]
fn a_row_column_edited_by_hand_is_what_the_job_reads() {
    let mut fx = row_fixture(&[2]);
    let id = open_on_row(&mut fx, 2);
    fx.commit(id, 2.0);
    let columns = linked_ids(&fx);
    fx.edit_cells(columns[1].1, &[7.0, 8.0]);
    assert_eq!(status(&fx, id).0, "Data changed");
    fx.commit(id, 3.0);
    assert_eq!(job_values(&fx), [7.0, 8.0]);
    assert_eq!(linked(&fx)[2].1, [21.0, 24.0]);
}

#[test]
fn the_menu_lists_the_folder_and_says_why_it_is_empty() {
    let mut fx = fixture();
    let menu = fx.state.extensions_menu();
    assert_eq!(menu.title, "Extensions");
    assert_eq!(menu.entries.len(), 1);
    assert_eq!(menu.entries[0].name, "gain");
    assert_eq!(menu.entries[0].path, fx.file);
    assert!(menu.empty.is_none());
    assert_eq!(menu.open_file_label, "Open File…");
    assert_eq!(menu.open_folder_label, "Open Extensions Folder");
    let empty = fx.dir.path().join("nothing");
    fx.state.set_extensions_folder(Some(empty.clone()));
    let menu = fx.state.extensions_menu();
    assert!(menu.entries.is_empty());
    let (line, reason) = menu.empty.expect("an empty line");
    assert_eq!(line, "No extensions");
    assert!(!reason.is_empty());
    assert_eq!(
        fx.state.open_extensions_folder_action(),
        Some(Action::OpenFolder(empty))
    );
}

/// #691: the hello reaches the process between two polls. Until a poll reads
/// the panel it declared, the view still has the file's name and the default
/// Data row, so it must not say "Ready" yet.
#[test]
fn a_hello_not_yet_polled_is_still_starting_with_the_file_name() {
    let mut fx = fixture();
    fx.starter.set_setup(|process| {
        process.set_ui(Some(Ok(gain_ui("Gain"))));
        process.set_starting();
    });
    let id = fx.open();
    fx.process().hello();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.title, "gain", "the panel is not read yet");
    assert_eq!(view.status.text, "Starting…");
    fx.state.poll_extensions();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.title, "Gain");
    assert_eq!(view.status.text, "Ready");
}

#[test]
fn a_broken_panel_is_a_message_in_the_window_and_the_process_stays() {
    let mut fx = fixture();
    fx.starter.set_setup(|process| {
        process.set_ui(Some(UiDescription::parse(&json!({
            "version": 1,
            "widgets": [{ "type": "knob", "id": "k", "label": "K" }]
        }))));
    });
    let id = fx.open();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.tone, StatusTone::Error);
    assert!(view.status.text.contains("knob"), "{}", view.status.text);
    assert!(view.widgets.is_empty());
    assert!(!matches!(fx.process().status(), Status::Crashed(_)));
}

#[test]
fn a_tool_error_is_a_red_status_with_the_log() {
    let mut fx = fixture();
    let id = fx.open();
    fx.process().set_compute(|_| FakeReply::Failure {
        kind: "tool_error".into(),
        message: "Traceback…".into(),
    });
    fx.state.dispatch(Action::ExtensionSetValue {
        id,
        widget: "gain".into(),
        value: ExtensionValue::Number(3.0),
    });
    fx.settle();
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.status.tone, StatusTone::Error);
    assert!(view.log_path.is_some());
    assert!(fx.results().is_empty());
    assert!(!matches!(fx.process().status(), Status::Crashed(_)));
}

#[test]
fn a_commit_is_one_job_and_a_drag_is_previews_only() {
    let mut fx = fixture();
    let id = fx.open();
    fx.drag(id, 2.0);
    fx.settle();
    fx.state.dispatch(Action::ExtensionRelease(id));
    fx.settle();
    let purposes = fx.process().left_purposes();
    assert_eq!(purposes, vec![Purpose::Preview, Purpose::Commit]);
}

// -- several instances (#618) -------------------------------------------------------------------
//
// Two extensions open at once, over one history and one model. The second file
// is `gain2.py`, with the same panel and the same tool as the first: what
// differs is the instance, never the arithmetic.

/// Opens `<name>.py` (confirmed through the first-time question) on `column`.
fn open_on(fx: &mut Fx, name: &str, column: NodeId) -> ExtensionId {
    let file = fx.dir.path().join("extensions").join(format!("{name}.py"));
    std::fs::write(&file, "").expect("file");
    fx.state.select_column(fx.sheet, column);
    fx.state.dispatch(Action::ExtensionOpen {
        path: file,
        sheet: Some(fx.sheet),
    });
    fx.state.dispatch(Action::ExtensionTrust(true));
    fx.state.poll_extensions();
    *fx.state.extension_ids().last().expect("an id")
}

/// Opens `gain2.py` on `Y`, beside the first extension.
fn open_second(fx: &mut Fx) -> ExtensionId {
    let y = fx.y;
    open_on(fx, "gain2", y)
}

/// How many entries the history holds, by undoing them all (the state is left
/// at the start of the history).
fn undo_all(fx: &mut Fx) -> usize {
    let mut entries = 0;
    while fx.state.snapshot().history.can_undo {
        fx.undo();
        fx.settle();
        entries += 1;
        assert!(entries < 50, "the history does not end");
    }
    entries
}

fn set_gain(fx: &mut Fx, id: ExtensionId, gain: f64) {
    fx.commit(id, gain);
}

#[test]
fn a_crash_of_one_instance_leaves_the_preview_and_the_commit_of_the_other() {
    let mut fx = fixture();
    let a = fx.open();
    let b = open_second(&mut fx);
    let process_a = fx.starter.process(0).expect("the first process");
    fx.drag(a, 2.0);
    fx.settle();
    fx.drag(b, 3.0);
    fx.settle();
    assert_eq!(fx.previewed(fx.y), Some(scaled(3.0)));
    process_a.crash("the process ended");
    fx.state.poll_extensions();
    assert_eq!(
        fx.previewed(fx.y),
        Some(scaled(3.0)),
        "the preview of B stays when A ends"
    );
    let view = fx.state.extension_view(a).expect("view");
    assert_eq!(view.status.tone, StatusTone::Error);
    assert!(view.can_restart);
    assert!(!fx.state.extension_view(b).expect("view").can_restart);
    fx.state.dispatch(Action::ExtensionRelease(b));
    fx.settle();
    assert_eq!(fx.values(fx.result()), scaled(3.0));
    assert_eq!(undo_all(&mut fx), 1, "the commit of B is one entry");
}

#[test]
fn two_writers_share_one_history_and_each_ctrl_z_undoes_its_own_write() {
    let mut fx = fixture();
    let a = fx.open();
    let b = open_second(&mut fx);
    set_gain(&mut fx, a, 2.0);
    let result_a = fx.result();
    fx.edit_cells(fx.y, &[10.0, 20.0, 30.0, 40.0]);
    set_gain(&mut fx, b, 3.0);
    let results = fx.results();
    assert_eq!(results.len(), 2);
    let result_b = results[1];
    assert_eq!(fx.values(result_b), vec![30.0, 60.0, 90.0, 120.0]);
    assert_eq!(fx.slider(a), 2.0);
    assert_eq!(fx.slider(b), 3.0);
    // The latest entry is B's gain: only its column and its slider go.
    fx.undo();
    assert_eq!(
        fx.results(),
        vec![result_a],
        "B's column is gone, A's stays"
    );
    assert_eq!(fx.values(result_a), scaled(2.0));
    assert_eq!(fx.values(fx.y), vec![10.0, 20.0, 30.0, 40.0]);
    assert_eq!(fx.slider(b), 1.0, "B's slider is back to its default");
    assert_eq!(fx.slider(a), 2.0, "A's slider is untouched");
    // Then the cell.
    fx.undo();
    assert_eq!(fx.values(fx.y), Y.to_vec(), "the cell is back");
    assert_eq!(fx.results(), vec![result_a]);
    assert_eq!(fx.slider(a), 2.0);
    // Then A's gain.
    fx.undo();
    assert!(fx.results().is_empty());
    assert_eq!(fx.slider(a), 1.0);
    assert!(!fx.state.snapshot().history.can_undo, "three entries");
}

#[test]
fn two_extensions_writing_twice_on_one_column_make_two_result_columns_and_no_question() {
    let mut fx = fixture();
    let a = fx.open();
    let b = open_second(&mut fx);
    let before = fx.values(fx.y);
    set_gain(&mut fx, a, 2.0);
    set_gain(&mut fx, b, 3.0);
    set_gain(&mut fx, a, 4.0);
    set_gain(&mut fx, b, 5.0);
    assert!(fx.state.extension_overwrite_question().is_none());
    assert_eq!(fx.values(fx.y), before, "the source is untouched");
    let results = fx.results();
    assert_eq!(results.len(), 2, "one result column each");
    assert_eq!(fx.values(results[0]), scaled(4.0), "A's");
    assert_eq!(fx.values(results[1]), scaled(5.0), "B's");
}

#[test]
fn a_write_by_another_extension_marks_the_data_changed_and_update_catches_up() {
    let mut fx = fixture();
    let a = fx.open();
    set_gain(&mut fx, a, 2.0);
    let result_a = fx.result();
    // B reads A's result.
    let b = open_on(&mut fx, "gain2", result_a);
    set_gain(&mut fx, b, 3.0);
    let result_b = *fx.results().last().expect("B's result");
    assert_ne!(result_b, result_a);
    assert_eq!(fx.values(result_b), scaled(6.0));
    assert_eq!(
        fx.state.extension_view(b).expect("view").status.text,
        "Ready"
    );
    // A writes its own result again.
    set_gain(&mut fx, a, 4.0);
    assert_eq!(fx.values(result_a), scaled(4.0));
    let view = fx.state.extension_view(b).expect("view");
    assert_eq!(view.status.text, "Data changed");
    assert_eq!(view.status.tone, StatusTone::Warning);
    assert_eq!(
        fx.values(result_b),
        scaled(6.0),
        "B's result waits for Update"
    );
    fx.state.dispatch(Action::ExtensionUpdate(b));
    fx.settle();
    assert_eq!(fx.values(result_b), scaled(12.0));
}

#[test]
fn two_questions_at_once_are_asked_one_at_a_time_first_come_first_asked() {
    let mut fx = fixture();
    let a = fx.open();
    let b = open_second(&mut fx);
    set_gain(&mut fx, a, 2.0);
    set_gain(&mut fx, b, 3.0);
    let results = fx.results();
    let (result_a, result_b) = (results[0], results[1]);
    fx.edit_cells(result_a, &[9.0; 4]);
    fx.edit_cells(result_b, &[8.0; 4]);
    // Both releases wait for the answer.
    for (id, gain) in [(a, 4.0), (b, 5.0)] {
        fx.state.dispatch(Action::ExtensionSetValue {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(gain),
        });
        fx.settle();
    }
    let first = fx.state.extension_overwrite_question().expect("a question");
    assert_eq!(first.id, a, "A asked first");
    assert_eq!(fx.values(result_a), vec![9.0; 4]);
    assert_eq!(fx.values(result_b), vec![8.0; 4]);
    fx.state
        .dispatch(Action::ExtensionAnswer(OverwriteAnswer::Cancel));
    fx.settle();
    assert_eq!(fx.values(result_a), vec![9.0; 4], "cancel writes nothing");
    assert_eq!(fx.slider(a), 2.0, "A's slider is back");
    let second = fx
        .state
        .extension_overwrite_question()
        .expect("then the question of B");
    assert_eq!(second.id, b);
    assert_eq!(fx.state.open_dialog(), Some(OpenDialog::Question));
    fx.state
        .dispatch(Action::ExtensionAnswer(OverwriteAnswer::Overwrite));
    fx.settle();
    assert_eq!(fx.values(result_b), scaled(5.0));
    assert!(fx.state.extension_overwrite_question().is_none());
    assert_eq!(fx.state.open_dialog(), None);
}

/// Saves the project of the fixture and opens the file again.
fn save_and_reopen(fx: &mut Fx) {
    fx.state.dispatch(Action::Save);
    fx.state.poll_extensions();
    let path = fx.dir.path().join("p.stf");
    assert!(path.exists(), "the project was saved");
    load(fx, &path);
}

#[test]
fn the_settings_come_back_when_the_extension_is_opened_again_on_a_saved_project() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 3.0);
    save_and_reopen(&mut fx);
    fx.state.dispatch(Action::ExtensionClose(id));
    let again = fx.open();
    assert_eq!(
        fx.slider(again),
        3.0,
        "read back from the notes of the Data"
    );
    assert_eq!(fx.starter.starts(), 2, "a process was started for it");
}

#[test]
fn the_first_commit_after_reopening_takes_the_place_of_the_old_result_curve() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 3.0);
    let old = fx.result();
    let style = fx.spec().panels[0].series[1].line.color.clone();
    save_and_reopen(&mut fx);
    let before = fx.spec();
    assert!(!before.panels[0].series[0].visible);
    assert_eq!(before.panels[0].series[1].y, old);
    fx.state.dispatch(Action::ExtensionClose(id));
    let again = fx.open();
    fx.commit(again, 5.0);
    let results = fx.results();
    assert_eq!(results.len(), 2, "the old result column stays");
    let new = results[1];
    assert_eq!(fx.values(old), scaled(3.0));
    assert_eq!(fx.values(new), scaled(5.0));
    let series = fx.spec().panels[0].series.clone();
    let visible: Vec<NodeId> = series.iter().filter(|s| s.visible).map(|s| s.y).collect();
    assert_eq!(visible, vec![new], "one curve: the new result");
    let plotted = series.iter().find(|s| s.y == new).expect("the new series");
    assert_eq!(plotted.line.color, style, "with the style of the old one");
    assert_eq!(plotted.name, "Curve");
    // One Ctrl+Z puts both back: the old result shown, the new column gone.
    fx.undo();
    assert_eq!(fx.spec(), before);
    assert_eq!(fx.results(), vec![old]);
}

#[test]
fn an_extension_with_two_data_rows_opened_on_two_columns_gets_both() {
    let mut fx = fixture();
    fx.starter.set_setup(|process| {
        process.set_ui(Some(Ok(UiDescription::parse(&json!({
            "version": 1,
            "title": "Pair",
            "inputs": [{ "id": "a", "label": "First" }, { "id": "b", "label": "Second" }],
            "widgets": []
        }))
        .expect("description"))));
    });
    fx.state.select_column(fx.sheet, fx.x);
    fx.state.toggle_column_selection(fx.sheet, fx.y);
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: Some(fx.sheet),
    });
    fx.state.poll_extensions();
    let id = *fx.state.extension_ids().last().expect("an id");
    let view = fx.state.extension_view(id).expect("view");
    assert_eq!(view.inputs.len(), 2);
    assert_eq!(view.inputs[0].text, "Book1 › X");
    assert_eq!(
        view.inputs[1].text, "Book1 › Real",
        "the second row is filled"
    );
}

/// #767: whole rows selected fill the Data rows in order, when the extension is
/// opened and with Use Selection; an extra row is left out. Witness: take the
/// columns of the selection.
#[test]
fn whole_rows_selected_fill_the_data_rows_in_order() {
    let mut fx = row_fixture(&[]);
    fx.starter.set_setup(|process| {
        process.set_ui(Some(Ok(UiDescription::parse(&json!({
            "version": 1,
            "title": "Pair",
            "inputs": [{ "id": "a", "label": "First" }, { "id": "b", "label": "Second" }],
            "widgets": []
        }))
        .expect("description"))));
    });
    let texts = |fx: &Fx, id| {
        let view = fx.state.extension_view(id).expect("view");
        let inputs = view.inputs.iter().map(|i| i.text.clone());
        inputs.collect::<Vec<_>>()
    };
    fx.state.select_row(fx.sheet, 2);
    fx.state.toggle_row_selection(fx.sheet, 3);
    fx.state.toggle_row_selection(fx.sheet, 1);
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: Some(fx.sheet),
    });
    fx.state.dispatch(Action::ExtensionTrust(true));
    fx.state.poll_extensions();
    let id = *fx.state.extension_ids().last().expect("an id");
    assert_eq!(texts(&fx, id), ["Book1 › Row 2", "Book1 › Row 3"]);
    fx.state.select_row(fx.sheet, 3);
    fx.state.toggle_row_selection(fx.sheet, 0);
    fx.state.dispatch(Action::ExtensionUseSelection {
        id,
        sheet: fx.sheet,
    });
    assert_eq!(texts(&fx, id), ["Book1 › Row 1", "Book1 › Row 4"]);
}

#[test]
fn the_first_drag_after_opening_shows_a_preview_on_the_replaced_source_column() {
    let mut fx = fixture();
    fx.starter.set_setup(|process| {
        process.set_ui(Some(Ok(UiDescription::parse(&json!({
            "version": 1,
            "title": "Phase",
            "inputs": [{ "id": "im", "label": "Imaginary" }, { "id": "re", "label": "Real" }],
            "widgets": [
                { "type": "slider", "id": "gain", "label": "Gain", "min": 0, "max": 100, "default": 1 }
            ]
        }))
        .expect("description"))));
        process.set_compute(|job| {
            let gain = job.settings["gain"].as_f64().unwrap_or(1.0);
            FakeReply::Outputs {
                outputs: vec![OutputData {
                    name: "re_phased".into(),
                    values: job.columns[1].values.iter().map(|v| v * gain).collect(),
                    replaces: Some("re".into()),
                }],
                notes: None,
                rescale: false,
            }
        });
    });
    fx.state.select_column(fx.sheet, fx.x);
    fx.state.toggle_column_selection(fx.sheet, fx.y);
    fx.state.dispatch(Action::ExtensionOpen {
        path: fx.file.clone(),
        sheet: Some(fx.sheet),
    });
    fx.state.poll_extensions();
    let id = *fx.state.extension_ids().last().expect("an id");
    // The very first gesture, before any commit.
    fx.drag(id, 3.0);
    fx.settle();
    assert_eq!(
        fx.previewed(fx.y),
        Some(scaled(3.0)),
        "the preview takes the place of the source curve"
    );
}

#[test]
fn the_first_drag_of_a_reopened_extension_previews_on_the_curve_on_screen() {
    let mut fx = fixture();
    let id = fx.open();
    fx.commit(id, 3.0);
    let old = fx.result();
    // The result is drawn, the source is hidden.
    let visible = |fx: &Fx| -> Vec<NodeId> {
        fx.spec().panels[0]
            .series
            .iter()
            .filter(|s| s.visible)
            .map(|s| s.y)
            .collect()
    };
    assert_eq!(visible(&fx), vec![old]);
    fx.state.dispatch(Action::ExtensionClose(id));
    let again = fx.open();
    // The first gesture, before any commit of this instance.
    fx.drag(again, 7.0);
    fx.settle();
    let shown = visible(&fx);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        fx.previewed(shown[0]),
        Some(scaled(7.0)),
        "the preview takes the place of the curve that is on screen"
    );
}

// -- #641: what the panel says while Python is prepared, and when it fails ----

fn status_of(fx: &mut Fx, id: ExtensionId) -> (String, StatusTone) {
    fx.state.poll_extensions();
    let view = fx.state.extension_view(id).expect("view");
    (view.status.text, view.status.tone)
}

#[test]
fn the_panel_says_preparing_python_then_the_usual_statuses() {
    let mut fx = fixture();
    let id = fx.open();
    fx.process().set_status(Status::Preparing);
    assert_eq!(
        status_of(&mut fx, id),
        ("Preparing Python…".to_string(), StatusTone::Plain)
    );
    fx.process().set_status(Status::Starting);
    assert_eq!(status_of(&mut fx, id).0, "Starting…");
    fx.process().set_status(Status::Ready);
    assert_eq!(status_of(&mut fx, id).0, "Ready");
}

#[test]
fn a_failed_preparation_says_the_packages_could_not_be_installed() {
    let mut fx = fixture();
    let id = fx.open();
    fx.process()
        .set_status(Status::SetupFailed(SetupFailure::Packages("uv".into())));
    assert_eq!(
        status_of(&mut fx, id),
        (
            "The Python packages could not be installed".to_string(),
            StatusTone::Error
        )
    );
    // The log stays reachable from the panel.
    assert!(fx
        .state
        .extension_view(id)
        .expect("view")
        .log_path
        .is_some());
}

#[test]
fn a_crash_keeps_its_own_sentence() {
    let mut fx = fixture();
    let id = fx.open();
    fx.process().crash("the child died");
    assert_eq!(
        status_of(&mut fx, id),
        ("The extension stopped".to_string(), StatusTone::Error)
    );
}

#[test]
fn an_interpreter_that_cannot_run_extensions_has_its_own_sentence() {
    let mut fx = fixture();
    let id = fx.open();
    fx.process()
        .set_status(Status::SetupFailed(SetupFailure::Interpreter("old".into())));
    assert_eq!(
        status_of(&mut fx, id),
        (
            "This Python cannot run extensions: it needs Python 3.11 or later with numpy"
                .to_string(),
            StatusTone::Error
        )
    );
}

fn trust_question_of(source: &str) -> Option<String> {
    let _language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().expect("dir");
    let (project, sheet, _, _, _) = project();
    let session = Session::spawn(project, None).expect("session");
    let file = dir.path().join("fresh.py");
    std::fs::write(&file, source).expect("file");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        Preferences::load_from(Some(dir.path().join("preferences.json"))),
    )
    .expect("state");
    state.set_extension_starter(FakeStarter::new());
    state.dispatch(Action::ExtensionOpen {
        path: file,
        sheet: Some(sheet),
    });
    state
        .extension_trust_question()
        .expect("a question")
        .installs
}

#[test]
fn the_first_open_question_lists_what_the_file_installs() {
    assert_eq!(
        trust_question_of(
            "# /// script\n# dependencies = [\"scipy>=1.10\", \"Requests\"]\n# ///\nx = 1\n"
        ),
        Some("It installs: scipy>=1.10, Requests".to_string())
    );
    // No block, an empty list, an invalid block: the plain question.
    assert_eq!(trust_question_of("x = 1\n"), None);
    assert_eq!(
        trust_question_of("# /// script\n# dependencies = []\n# ///\n"),
        None
    );
    assert_eq!(
        trust_question_of("# /// script\n# dependencies = [oops\n# ///\n"),
        None
    );
}

#[test]
fn a_picked_interpreter_is_remembered_per_file_and_used_by_the_next_start() {
    let mut fx = fixture();
    // Absolute on every platform: `/opt/...` has no drive, so Windows calls it
    // relative (#652).
    let python = fx.dir.path().join("py").join("bin").join("python3");
    let python = python.as_path();
    // Absolute path only.
    let refused = fx
        .state
        .set_extension_interpreter(&fx.file.clone(), Path::new("python3"));
    assert!(refused.is_err());
    assert_eq!(fx.state.extension_interpreter(&fx.file), None);

    fx.state
        .set_extension_interpreter(&fx.file.clone(), python)
        .expect("saved");
    assert_eq!(
        fx.state.extension_interpreter(&fx.file),
        Some(python.to_path_buf())
    );
    // Written under the canonical path, like the confirmations, and read back.
    let again = Preferences::load_from(Some(fx.dir.path().join("preferences.json")));
    assert_eq!(
        again.extension_interpreter(&confirmation_key(&fx.file)),
        Some(python)
    );
    // Another file keeps the default.
    let other = fx.dir.path().join("extensions").join("other.py");
    assert_eq!(fx.state.extension_interpreter(&other), None);

    let id = fx.open();
    assert_eq!(fx.starter.starts(), 1);
    assert_eq!(
        fx.starter.interpreters(),
        vec![(fx.file.clone(), python.to_path_buf())]
    );
    // A restart uses it too.
    fx.process().crash("gone");
    fx.state.poll_extensions();
    fx.state.dispatch(Action::ExtensionRestart(id));
    assert_eq!(fx.starter.interpreters().len(), 2);

    // Reset: the default environment again.
    fx.state
        .reset_extension_interpreter(&fx.file.clone())
        .expect("reset");
    assert_eq!(fx.state.extension_interpreter(&fx.file), None);
    fx.state.dispatch(Action::ExtensionStop(id));
    fx.state.dispatch(Action::ExtensionClose(id));
    fx.open();
    assert_eq!(fx.starter.interpreters().len(), 2, "no interpreter given");
    assert_eq!(fx.starter.starts(), 3);
}
