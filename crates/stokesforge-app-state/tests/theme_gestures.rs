//! #541: Copy Theme and Paste Theme, and the menu entries greyed with their
//! reason. (The windows are tested in `themes.rs`, #635.)

use std::path::Path;

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::theme_window::{paste_families, theme_menu, STYLE_PARTS};
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{PlotSpec, ThemeFamily};
use stokesforge_session::Session;

fn start(dir: &Path) -> (Session, AppState) {
    let mut project = Project::new("Themes").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("workbook");
    let session = Session::spawn(project, None).expect("session");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.join("preferences.json"),
        )),
    )
    .expect("state");
    state.use_user_themes_file(dir.join("themes.json"));
    (session, state)
}

/// A new graph with `background` and the lower bound `min` on its bottom axis.
fn graph(state: &mut AppState, background: &str, min: f64) -> NodeId {
    state.dispatch(Action::AddGraph);
    let graph = state.graphs().last().expect("a graph").0;
    let mut spec = state.plot_spec(graph).expect("spec");
    spec.background = background.into();
    for panel in spec.panels.iter_mut() {
        panel.bottom.range_min = Some(min);
    }
    state.dispatch(Action::SetPlotSpec { graph, spec });
    graph
}

fn spec_of(state: &AppState, graph: NodeId) -> PlotSpec {
    state.plot_spec(graph).expect("a graph")
}

fn bottom_min(spec: &PlotSpec) -> Option<f64> {
    spec.panels[0].bottom.range_min
}

#[test]
fn paste_theme_leaves_the_axis_ranges_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let source = graph(&mut state, "#aa0000", 5.0);
    let target = graph(&mut state, "#00aa00", 9.0);
    state.dispatch(Action::CopyTheme { graph: source });
    state.dispatch(Action::PasteTheme {
        graphs: vec![target],
    });
    let pasted = spec_of(&state, target);
    assert_eq!(pasted.background, "#aa0000", "the style came over");
    assert_eq!(bottom_min(&pasted), Some(9.0), "the range stayed");
    assert!(!paste_families().contains(ThemeFamily::AxisRanges));
    assert!(!paste_families().contains(ThemeFamily::Texts));
    assert!(STYLE_PARTS.iter().all(|p| paste_families().contains(*p)));
}

#[test]
fn paste_without_a_copied_theme_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let target = graph(&mut state, "#00aa00", 9.0);
    let undo = state.undo_label();
    state.dispatch(Action::PasteTheme {
        graphs: vec![target],
    });
    assert_eq!(state.undo_label(), undo);
    assert!(theme_menu(false, 1).paste.is_some());
    assert!(theme_menu(true, 1).paste.is_none());
}

#[test]
fn the_menu_greys_each_entry_with_its_reason() {
    assert!(theme_menu(true, 0).copy.is_some(), "no graph");
    assert!(theme_menu(true, 0).apply.is_some());
    assert!(theme_menu(true, 2).copy.is_some(), "Copy takes one graph");
    assert!(theme_menu(true, 2).save.is_some());
    assert!(theme_menu(true, 2).apply.is_none(), "Apply takes several");
    assert!(theme_menu(true, 2).paste.is_none(), "Paste takes several");
    assert!(theme_menu(false, 1).copy.is_none());
    assert!(theme_menu(false, 1).apply.is_none());
}
