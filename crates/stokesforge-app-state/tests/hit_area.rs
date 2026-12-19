//! #646: a graph without a background colour carries an invisible hit
//! rectangle in what goes to Word and PowerPoint (Copy Graph, the embedded
//! object), and not, for now, in Export Graph to a file.

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, NodeId, Project};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_render_svg::{ExportFormat, HIT_AREA_ID};
use stokesforge_session::Session;

fn started() -> (Session, AppState, NodeId, PlotSpec) {
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(sheet, None, Some("T"), Column::from_f64(&[0.0, 1.0, 2.0]))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("S"), Column::from_f64(&[1.0, 4.0, 9.0]))
        .unwrap();
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    // No background colour: alpha 0.
    let mut spec = PlotSpec::empty("Spectrum").with_panels(panel);
    spec.background = "#ffffff00".to_owned();
    let graph = project
        .add_graph(root, Some("Graph1"), spec.clone())
        .unwrap();
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    (session, state, graph, spec)
}

fn has_marker(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains(HIT_AREA_ID)
}

#[test]
fn copy_graph_of_a_transparent_graph_carries_the_hit_rectangle_in_its_svg() {
    let (_session, mut state, _graph, spec) = started();
    state.dispatch(Action::CopyGraphFigure {
        spec: Box::new(spec),
    });
    let figures = state.take_figure_clipboard().expect("ready");
    let svg = figures
        .iter()
        .find(|f| matches!(f.format, ExportFormat::Svg { .. }))
        .expect("an SVG");
    assert!(has_marker(&svg.bytes), "no hit rectangle in the SVG");
}

#[test]
fn copy_graph_with_a_background_has_no_hit_rectangle() {
    let (_session, mut state, _graph, mut spec) = started();
    spec.background = "#ffffff".to_owned();
    state.dispatch(Action::CopyGraphFigure {
        spec: Box::new(spec),
    });
    let figures = state.take_figure_clipboard().expect("ready");
    assert!(figures.iter().all(|f| !has_marker(&f.bytes)));
}

#[test]
fn the_embedded_object_picture_is_an_emf_with_the_null_brush() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(true);
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec),
    });
    let figures = state.take_figure_clipboard().expect("ready");
    let emf = &figures[0].bytes;
    // EMR_SELECTOBJECT (37) of the stock NULL_BRUSH, somewhere in the records.
    let mut at = 0;
    let mut found = false;
    while at + 12 <= emf.len() {
        let kind = u32::from_le_bytes(emf[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(emf[at + 4..at + 8].try_into().unwrap()) as usize;
        if kind == 37 && emf[at + 8..at + 12] == 0x8000_0005u32.to_le_bytes() {
            found = true;
        }
        at += size.max(8);
    }
    assert!(found, "no null brush in the metafile");
}

/// Export Graph to an SVG file carries the rectangle too (form 646-1, E1):
/// an SVG file is inserted into Office as well.
#[test]
fn export_graph_to_an_svg_file_carries_the_hit_rectangle() {
    let (_session, mut state, _graph, spec) = started();
    let dir = tempfile::tempdir().expect("folder");
    let path = dir.path().join("transparent.svg");
    state.dispatch(Action::ExportGraph {
        path: path.clone(),
        spec: Box::new(spec),
        data: None,
    });
    let status = state.status().expect("a message");
    assert!(!status.is_error(), "{}", status.text);
    let bytes = std::fs::read(path).expect("file");
    assert!(String::from_utf8_lossy(&bytes).contains("<svg"));
    assert!(has_marker(&bytes), "no hit rectangle in the SVG file");
}

/// The rectangle goes in before the graph's data are embedded: both are in
/// the SVG of a copy with data.
#[test]
fn the_data_of_a_copy_still_embed_next_to_the_hit_rectangle() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(false);
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec),
    });
    let figures = state.take_figure_clipboard().expect("ready");
    let svg = &figures[0].bytes;
    assert!(has_marker(svg));
    assert!(stokesforge_persistence::graph_payload::extract(svg)
        .unwrap()
        .is_some());
}
