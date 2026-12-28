//! #684: a gesture that raises the number of points an axis scale hides says
//! it once, in orange; a gesture that keeps or lowers it says nothing.

use std::path::Path;

use stokesforge_app_state::state::{Action, AppState, StatusLevel};
use stokesforge_core::{Column, ColumnRole, NodeId, Project};
use stokesforge_plot::{AxisScale, PlotSpec, PlotType};
use stokesforge_session::Session;

struct Bench {
    _session: Session,
    state: AppState,
    graph: NodeId,
    x: NodeId,
}

fn start(dir: &Path) -> Bench {
    let mut project = Project::new("Hidden").expect("project");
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
    let x = add("X", &[0.5, 2.0, 20.0]);
    let y = add("Y", &[1.0, 2.0, 3.0]);
    let session = Session::spawn(project, None).expect("session");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.join("preferences.json"),
        )),
    )
    .expect("state");
    state.dispatch(Action::SetColumnRole {
        column: x,
        role: ColumnRole::X,
    });
    let root = state.tree().root();
    state.dispatch(Action::PlotColumns {
        sheet,
        columns: vec![x, y],
        plot_type: PlotType::Line,
    });
    let graph = state
        .tree()
        .node(root)
        .and_then(|node| node.children().last().copied())
        .expect("graph");
    Bench {
        _session: session,
        state,
        graph,
        x,
    }
}

fn set_x_scale(bench: &mut Bench, scale: AxisScale) {
    let mut spec: PlotSpec = bench.state.plot_spec(bench.graph).expect("spec");
    spec.panels.get_mut(0).expect("layer").bottom.scale = scale;
    spec.panels.get_mut(0).expect("layer").bottom.auto_range = true;
    bench.state.dispatch(Action::SetPlotSpec {
        graph: bench.graph,
        spec,
    });
}

fn mark(bench: &Bench) -> u64 {
    bench.state.recorded_count()
}

/// The lines about hidden points said since `mark`.
fn hidden_lines(bench: &Bench, mark: u64) -> Vec<(StatusLevel, String)> {
    bench
        .state
        .messages_since(mark)
        .filter(|message| message.text.contains("hidden"))
        .map(|message| (message.level, message.text.clone()))
        .collect()
}

/// Probit on x = 0.5, 2, 20: two points leave the domain, one orange line says
/// so. Witness: no hook (no message), or a message for Linear.
#[test]
fn a_scale_change_that_hides_points_says_it_once() {
    let dir = tempfile::tempdir().expect("dir");
    let mut bench = start(dir.path());
    let since = mark(&bench);
    set_x_scale(&mut bench, AxisScale::Linear);
    assert!(
        hidden_lines(&bench, since).is_empty(),
        "Linear hides nothing"
    );

    let since = mark(&bench);
    set_x_scale(&mut bench, AxisScale::Probit);
    let lines = hidden_lines(&bench, since);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (level, text) = &lines[0];
    assert_eq!(*level, StatusLevel::Warning);
    assert!(
        text.contains("2 points are hidden") && text.contains("Probit") && text.contains("X axis"),
        "{text}"
    );

    let said = mark(&bench);
    // Another gesture on the graph, no new hidden point: silence.
    let mut spec = bench.state.plot_spec(bench.graph).expect("spec");
    spec.panels.get_mut(0).expect("layer").title = "Renamed".into();
    bench.state.dispatch(Action::SetPlotSpec {
        graph: bench.graph,
        spec,
    });
    assert!(
        hidden_lines(&bench, said).is_empty(),
        "the count did not rise: no new line"
    );
}

/// A value typed in a sheet the graph plots raises the count. Witness: a hook
/// that only looks at graph commands.
#[test]
fn a_value_typed_in_the_sheet_that_leaves_the_domain_says_it() {
    let dir = tempfile::tempdir().expect("dir");
    let mut bench = start(dir.path());
    set_x_scale(&mut bench, AxisScale::Log);
    let x = bench.x;
    let since = mark(&bench);
    bench.state.dispatch(Action::CommitCell {
        column: x,
        row: 0,
        text: "-4".into(),
    });
    let lines = hidden_lines(&bench, since);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].1.contains("1 point is hidden") && lines[0].1.contains("Log10"),
        "{}",
        lines[0].1
    );
    // Typing another acceptable value lowers or keeps it: silence.
    let said = mark(&bench);
    bench.state.dispatch(Action::CommitCell {
        column: x,
        row: 0,
        text: "3".into(),
    });
    assert!(hidden_lines(&bench, said).is_empty());
}

/// #684 (form 684-1, R1): the orange line is still there once the Graph
/// Properties window is closed with OK, whose own notice ("Edit Graph
/// Properties") would otherwise replace it. Witness: dropping the re-emit at the
/// end of the window's macro leaves the plain line. Cancel leaves no such line:
/// the graph is back as it was.
#[test]
fn the_orange_line_survives_ok_in_graph_properties_and_cancel_leaves_none() {
    use stokesforge_app_state::state::PlotSettingsTab;
    let dir = tempfile::tempdir().expect("dir");
    let mut bench = start(dir.path());
    let graph = bench.graph;
    let open = |bench: &mut Bench| {
        bench.state.dispatch(Action::OpenPlotSettings {
            graph,
            tab: PlotSettingsTab::Axes,
            axis: None,
            section: None,
        });
        let draft = bench.state.plot_edit_mut().expect("draft");
        let layer = draft.spec.panels.get_mut(0).expect("layer");
        layer.bottom.scale = AxisScale::Probit;
        layer.bottom.auto_range = true;
        bench.state.commit_plot_edit();
    };

    open(&mut bench);
    bench.state.close_plot_settings();
    let status = bench.state.status().expect("a message");
    assert_eq!(status.level, StatusLevel::Warning);
    assert!(
        status.text.contains("2 points are hidden"),
        "{}",
        status.text
    );

    // Back to Linear, then a window that picks Probit and is cancelled.
    set_x_scale(&mut bench, AxisScale::Linear);
    let since = mark(&bench);
    open(&mut bench);
    bench.state.cancel_plot_settings();
    let spec = bench.state.plot_spec(graph).expect("spec");
    assert_eq!(spec.panels[0].bottom.scale, AxisScale::Linear);
    let after_cancel: Vec<_> = bench
        .state
        .messages_since(since)
        .filter(|m| m.text.contains("hidden"))
        .collect();
    let status = bench.state.status().expect("a message");
    assert_ne!(status.level, StatusLevel::Warning, "{}", status.text);
    // Said live while the window was open, never again after the cancel.
    assert_eq!(after_cancel.len(), 1, "{after_cancel:?}");
}
