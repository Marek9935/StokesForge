//! #634: a new graph writes the base of its Auto fields (today's constants) in
//! the very command that creates it: one history entry, nothing left purely
//! automatic. The twin of `frozen_ranges.rs`.

use std::path::Path;

use stokesforge_app_state::frame_sizes;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, ColumnRole, NodeId, Project};
use stokesforge_plot::{GraphBase, PlotSpec, PlotType, TextRole};
use stokesforge_render::AutoMargins;
use stokesforge_session::Session;

const TOP_10: AutoMargins = AutoMargins {
    left: 0.0,
    right: 0.0,
    bottom: 1.0,
    top: 10.0,
};

/// A sheet with X = 1..3 and Y = 4..6, a state on a throwaway preferences
/// file whose margins are `margins`.
fn start(dir: &Path, margins: AutoMargins) -> (Session, AppState, NodeId, [NodeId; 4]) {
    let mut project = Project::new("Ranges").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .expect("read")
        .expect("sheet");
    let mut add = |name: &str, values: &[f64]| {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(values))
            .expect("column")
    };
    let x = add("X", &[1.0, 2.0, 3.0]);
    let y = add("Y", &[4.0, 5.0, 6.0]);
    let x2 = add("X2", &[100.0, 200.0, 300.0]);
    let y2 = add("Y2", &[0.0, 0.5, 1.0]);
    let session = Session::spawn(project, None).expect("session");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.join("preferences.json"),
        )),
    )
    .expect("state");
    state.dispatch(Action::SetAutoMargins(margins));
    state.dispatch(Action::SetColumnRole {
        column: x,
        role: ColumnRole::X,
    });
    (session, state, sheet, [x, y, x2, y2])
}

fn plot(state: &mut AppState, sheet: NodeId, columns: &[NodeId]) -> NodeId {
    let root = state.tree().root();
    state.dispatch(Action::PlotColumns {
        sheet,
        columns: columns.to_vec(),
        plot_type: PlotType::Line,
    });
    state
        .tree()
        .node(root)
        .and_then(|node| node.children().last().copied())
        .expect("graph created")
}

/// Plotting columns writes the base in the creation step itself. Witness: the
/// call dropped from `with_fixed_frames` (the base stays `None`).
#[test]
fn a_new_graph_holds_its_base_from_the_creation_step() {
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, sheet, [x, y, ..]) = start(dir.path(), TOP_10);
    let graph = plot(&mut state, sheet, &[x, y]);
    let spec: PlotSpec = state.plot_spec(graph).expect("spec");
    let base = spec.base.clone().expect("base");
    assert_eq!(
        GraphBase {
            ink: String::new(),
            ink_background: String::new(),
            ..base.clone()
        },
        GraphBase::current()
    );
    // The ink is the one computed for the background the graph has.
    assert!(!base.ink.is_empty() && !base.ink_background.is_empty());
    // One history entry: a single Undo removes the graph.
    state.dispatch(Action::Undo);
    assert!(state.plot_spec(graph).is_none());
}

/// The base is what the interface will show greyed for an Auto size, and
/// "Update base" puts today's constants back, undoably.
#[test]
fn the_auto_size_reads_the_base_and_update_base_is_undoable() {
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, sheet, [x, y, ..]) = start(dir.path(), TOP_10);
    let graph = plot(&mut state, sheet, &[x, y]);
    let mut spec = state.plot_spec(graph).expect("spec");
    assert_eq!(frame_sizes::auto_text_size(&spec, TextRole::Title), 24.0);
    spec.base = Some(GraphBase {
        title_size: 30.0,
        ..GraphBase::current()
    });
    state.dispatch(Action::SetPlotSpec {
        graph,
        spec: spec.clone(),
    });
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(frame_sizes::auto_text_size(&spec, TextRole::Title), 30.0);
    let mut updated = spec.clone();
    assert!(frame_sizes::update_base(&mut updated));
    assert!(!frame_sizes::update_base(&mut updated.clone()));
    state.dispatch(Action::SetPlotSpec {
        graph,
        spec: updated,
    });
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(frame_sizes::auto_text_size(&spec, TextRole::Title), 24.0);
    state.dispatch(Action::Undo);
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(frame_sizes::auto_text_size(&spec, TextRole::Title), 30.0);
}
