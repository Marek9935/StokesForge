//! #634 (lots 3): the state of the Auto fields the interface shows, and « Update Base ». A new graph writes the base of its Auto fields (today's constants) in
//! the very command that creates it: one history entry, nothing left purely
//! automatic. The twin of `frozen_ranges.rs`.

use std::path::Path;

use stokesforge_app_state::frame_sizes;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_commands::{HistoryLabel, PlotEditKind};
use stokesforge_core::{Column, ColumnRole, NodeId, Project};
use stokesforge_plot::{GraphBase, PlotType, TextTarget};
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

/// The legend's place is never written (#663): a new graph has no legend
/// offset, dragging sets one (one undoable entry, from the frame, not from
/// data), « Reset Position » and « Reset all » give it back, and choosing a
/// corner clears it. Witness: `reset_text_anchors` forgetting the offset, or
/// the freeze writing a place again.
#[test]
fn no_legend_place_is_written_until_dragged() {
    use stokesforge_plot::{LegendOffset, LegendPosition};
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, sheet, [x, y, ..]) = start(dir.path(), TOP_10);
    let graph = plot(&mut state, sheet, &[x, y]);
    let target = TextTarget::Legend { panel: 0 };
    let spec = state.plot_spec(graph).expect("spec");
    assert!(!spec.panels[0].legend.is_dragged());
    assert!(!spec.has_text_anchors(), "nothing is moved at creation");

    let offset = LegendOffset {
        corner: LegendPosition::BottomRight,
        x: 12.0,
        y: 30.0,
    };
    let before = state.snapshot().revision;
    state.dispatch(Action::SetLegendOffset {
        graph,
        panel: 0,
        offset,
    });
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(spec.panels[0].legend.offset, Some(offset));
    assert!(target.is_moved(&spec));
    assert_ne!(state.snapshot().revision, before);
    // The same place again stacks nothing.
    let after = state.snapshot().revision;
    state.dispatch(Action::SetLegendOffset {
        graph,
        panel: 0,
        offset,
    });
    assert_eq!(state.snapshot().revision, after);

    // Reset Position: one entry, undone by one Undo.
    state.dispatch(Action::SetTextAnchor {
        graph,
        target,
        anchor: None,
    });
    let spec = state.plot_spec(graph).expect("spec");
    assert!(!spec.panels[0].legend.is_dragged(), "back at its corner");
    state.dispatch(Action::Undo);
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(spec.panels[0].legend.offset, Some(offset));

    // Reset all texts' positions covers the legend.
    state.dispatch(Action::ResetTextAnchors { graph });
    let spec = state.plot_spec(graph).expect("spec");
    assert!(!spec.panels[0].legend.is_dragged());
    state.dispatch(Action::Undo);
    let spec = state.plot_spec(graph).expect("spec");
    assert_eq!(spec.panels[0].legend.offset, Some(offset));
}

/// A bar width the software wrote is flagged Auto; a typed width, even the
/// same number, is not (the flag, never a comparison). Witness: the flag
/// not written.
#[test]
fn a_written_bar_width_is_flagged_auto() {
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, sheet, [x, y, ..]) = start(dir.path(), TOP_10);
    let root = state.tree().root();
    state.dispatch(Action::PlotColumns {
        sheet,
        columns: vec![x, y],
        plot_type: PlotType::Bar,
    });
    let graph = state
        .tree()
        .node(root)
        .and_then(|node| node.children().last().copied())
        .expect("graph");
    let mut spec = state.plot_spec(graph).expect("spec");
    let series = &spec.panels[0].series[0];
    assert!(series.bar_width.is_some() && series.bar_width_auto);
    // Typing the very same number makes it a hand value.
    let typed = series.bar_width;
    spec.panels.get_mut(0).unwrap().series[0].bar_width_auto = false;
    state.dispatch(Action::SetPlotSpec {
        graph,
        spec: spec.clone(),
    });
    let kept = state.plot_spec(graph).expect("spec");
    assert!(!kept.panels[0].series[0].bar_width_auto);
    assert_eq!(kept.panels[0].series[0].bar_width, typed);
}

/// « Update Base »: enabled only when the base is not current, one undoable
/// step with its own label, nothing stacked when already current. Witness:
/// `base_is_current` true for a changed base, or a second run stacking a step.
#[test]
fn update_base_is_one_undoable_step_and_only_when_needed() {
    let dir = tempfile::tempdir().expect("dir");
    let (_session, mut state, sheet, [x, y, ..]) = start(dir.path(), TOP_10);
    let graph = plot(&mut state, sheet, &[x, y]);
    let spec = state.plot_spec(graph).expect("spec");
    assert!(
        frame_sizes::base_is_current(&spec),
        "a new graph is current"
    );
    let revision = state.snapshot().revision;
    state.dispatch(Action::UpdateBase { graph });
    assert_eq!(state.snapshot().revision, revision, "nothing to update");

    let mut old = spec.clone();
    old.base = Some(GraphBase {
        title_size: 30.0,
        tick_length: 9.0,
        ..old.base.clone().expect("base")
    });
    state.dispatch(Action::SetPlotSpec { graph, spec: old });
    let spec = state.plot_spec(graph).expect("spec");
    assert!(!frame_sizes::base_is_current(&spec));
    state.dispatch(Action::UpdateBase { graph });
    let spec = state.plot_spec(graph).expect("spec");
    assert!(frame_sizes::base_is_current(&spec));
    assert_eq!(spec.base.as_ref().unwrap().title_size, 24.0);
    assert_eq!(
        state.snapshot().history.undo_label,
        Some(HistoryLabel::EditPlotSpec(PlotEditKind::UpdateBase))
    );
    state.dispatch(Action::Undo);
    let spec = state.plot_spec(graph).expect("spec");
    assert!(!frame_sizes::base_is_current(&spec));
    assert_eq!(spec.base.as_ref().unwrap().title_size, 30.0);
}
