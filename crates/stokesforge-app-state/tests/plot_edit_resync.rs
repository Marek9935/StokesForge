//! #655: the draft of the graph properties keeps what was typed until the model
//! has really taken it. A typed bound left by Tab was lost when the command was
//! refused or the snapshot was behind: the draft then followed the (old) model.

use std::path::Path;

use stokesforge_app_state::state::AppState;
use stokesforge_core::{Column, NodeId, Project};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;

fn start(dir: &Path) -> (Session, AppState, NodeId) {
    let mut project = Project::new("Resync").expect("project");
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
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let graph = project
        .add_graph(root, None, PlotSpec::default().with_panels(panel))
        .expect("graph");
    let session = Session::spawn(project, None).expect("session");
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.join("preferences.json"),
        )),
    )
    .expect("state");
    (session, state, graph)
}

fn type_a_minimum(state: &mut AppState, graph: NodeId) {
    state.begin_plot_edit(graph);
    let axis = &mut state
        .plot_edit_mut()
        .expect("draft")
        .spec
        .panels
        .get_mut(0)
        .expect("panel")
        .bottom;
    axis.auto_range = false;
    axis.range_min = Some(0.1);
    axis.range_max = Some(20.0);
}

fn draft_minimum(state: &AppState) -> Option<f64> {
    state.plot_edit().expect("draft").spec.panels[0]
        .bottom
        .range_min
}

/// A typed range committed while another client owns a macro is refused: the
/// draft is not given back to the model on the next frame. Witness:
/// `base = edit.spec` unconditional in `commit_plot_edit_in_gesture`.
#[test]
fn a_refused_commit_keeps_the_typed_value_in_the_draft() {
    let dir = tempfile::tempdir().expect("dir");
    let (session, mut state, graph) = start(dir.path());
    let other = session.handle().with_new_identity();
    other
        .begin_macro(stokesforge_commands::MacroKind::GraphProperties)
        .expect("another client's macro");
    type_a_minimum(&mut state, graph);
    state.commit_plot_edit();
    assert_ne!(
        state.plot_spec(graph).expect("model").panels[0]
            .bottom
            .range_min,
        Some(0.1),
        "witness: the command was refused"
    );
    // The window repaints.
    state.begin_plot_edit(graph);
    state.begin_plot_edit(graph);
    assert_eq!(draft_minimum(&state), Some(0.1));
}

/// A snapshot that is behind the applied commands is not a reason to give the
/// draft back to it. Witness: no `applied_revision` test in `begin_plot_edit`.
#[test]
fn a_snapshot_behind_the_commands_does_not_overwrite_the_draft() {
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, graph) = start(dir.path());
    type_a_minimum(&mut state, graph);
    state.commit_plot_edit();
    assert_eq!(
        state.plot_spec(graph).expect("model").panels[0]
            .bottom
            .range_min,
        Some(0.1)
    );
    // The model is now behind what the draft says (a recalculation that the
    // window did not wait for): the old range is all it can offer.
    {
        let edit = state.plot_edit_mut().expect("draft");
        edit.spec.panels.get_mut(0).expect("panel").bottom.range_min = Some(0.2);
        edit.base = edit.spec.clone();
    }
    state.pretend_recalculation(true);
    state.begin_plot_edit(graph);
    assert_eq!(draft_minimum(&state), Some(0.2), "waits for the snapshot");
    // Once the snapshot is the truth again, the draft follows the model.
    state.pretend_recalculation(false);
    state.begin_plot_edit(graph);
    assert_eq!(draft_minimum(&state), Some(0.1), "follows the model again");
}
