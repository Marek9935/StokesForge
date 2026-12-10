//! #577: the mark of the graph a document of another program shows
//! (`FileBody::document_graph`), written only by a graph payload.

use std::path::Path;

use stokesforge_core::{Column, NodeId, Project};
use stokesforge_persistence::graph_payload::{build_graph, build_project, decode_document};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};

/// A project with a workbook and two graphs, `First` then `Second`.
fn sample() -> (Project, NodeId, NodeId, NodeId) {
    let mut project = Project::new("P").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&[0.0, 1.0]))
        .unwrap();
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0, 2.0]))
        .unwrap();
    let spec = |title: &str| {
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        PlotSpec::empty(title).with_panels(panel)
    };
    let first = project.add_graph(root, Some("First"), spec("One")).unwrap();
    let second = project
        .add_graph(root, Some("Second"), spec("Two"))
        .unwrap();
    (project, book, first, second)
}

fn name_of(project: &Project, id: NodeId) -> String {
    project.tree().node(id).unwrap().name().to_string()
}

/// An ordinary save never carries the field: its bytes stay what they were.
#[test]
fn an_ordinary_save_does_not_write_the_mark() {
    let (project, ..) = sample();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.stf");
    stokesforge_persistence::save(&project, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(
        !bytes.windows(14).any(|w| w == b"document_graph"),
        "an ordinary .stf has no document_graph"
    );
    // Saving again over it changes only what it always changed (the counter).
    stokesforge_persistence::save(&project, &path).unwrap();
    let again = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), again.len());
    assert!(bytes.iter().zip(&again).filter(|(a, b)| a != b).count() <= 1);
}

/// The whole project sent back by the edit mode names the graph of the
/// document; reading it gives that graph, not the first in project order.
#[test]
fn a_marked_payload_reads_back_its_graph_and_not_the_first_one() {
    let (project, _, first, second) = sample();
    let payload = build_project(project.tree(), second, 64 << 20).unwrap();
    assert!(payload.windows(14).any(|w| w == b"document_graph"));
    let (read, _, graph) = decode_document(&payload, Path::new("x")).unwrap();
    assert_eq!(name_of(&read, graph.unwrap()), "Second");
    let _ = first;
}

/// Copy Graph with Data and Include data write the mark too.
#[test]
fn a_copied_graph_marks_itself() {
    let (project, _, _, second) = sample();
    let spec = stokesforge_core::compose::current_plot_spec(project.tree(), second).unwrap();
    let payload = build_graph(project.tree(), second, &spec, 64 << 20).unwrap();
    assert!(payload.windows(14).any(|w| w == b"document_graph"));
    let (read, _, graph) = decode_document(&payload, Path::new("x")).unwrap();
    assert_eq!(name_of(&read, graph.unwrap()), "Second");
}

/// A mark that names no graph, and the absence of a mark, fall back to the
/// first graph in project order.
#[test]
fn without_a_usable_mark_the_first_graph_is_read() {
    let (project, book, ..) = sample();
    // The mark names a workbook.
    let payload = build_project(project.tree(), book, 64 << 20).unwrap();
    let (read, _, graph) = decode_document(&payload, Path::new("x")).unwrap();
    assert_eq!(name_of(&read, graph.unwrap()), "First");
    // No mark at all: a payload that selects nodes, with no figure.
    let (project, _, first, second) = sample();
    let payload =
        stokesforge_persistence::graph_payload::build(&project, &[second, first]).unwrap();
    assert!(!payload.windows(14).any(|w| w == b"document_graph"));
    let (read, _, graph) = decode_document(&payload, Path::new("x")).unwrap();
    assert_eq!(
        name_of(&read, graph.unwrap()),
        "Second",
        "the first carried"
    );
}
