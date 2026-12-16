//! #578: File ▸ Open (and a drop) of an Office document that holds StokesForge
//! graphs: no graph, one graph, a list of several. The documents are built
//! here, with the zip writer and the OLE object writer.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use stokesforge_app_state::state::{Action, AppState, UnsavedChoice, UnsavedGesture};
use stokesforge_app_state::tr;
use stokesforge_core::{Column, ColumnValues, NodeId, NodeKind, Project};
use stokesforge_persistence::graph_payload::build_graph;
use stokesforge_persistence::ole_object;
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// The envelope of a graph called `name` over a workbook.
fn envelope(name: &str) -> Vec<u8> {
    envelope_scaled(name, 1.0)
}

/// The same, whose Y values are `scale` times 1, 4, 9 (tells two rows apart).
fn envelope_scaled(name: &str, scale: f64) -> Vec<u8> {
    let mut project = Project::new("Source").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&[0.0, 1.0, 2.0]))
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Y"),
            Column::from_f64(&[scale, 4.0 * scale, 9.0 * scale]),
        )
        .unwrap();
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty(name).with_panels(panel);
    let graph = project.add_graph(root, Some(name), spec.clone()).unwrap();
    build_graph(project.tree(), graph, &spec, 64 << 20).unwrap()
}

fn object(name: &str) -> Vec<u8> {
    ole_object::write(&envelope(name)).unwrap()
}

fn object_scaled(name: &str, scale: f64) -> Vec<u8> {
    ole_object::write(&envelope_scaled(name, scale)).unwrap()
}

/// An object whose head is ours and whose data are cut: a damaged row.
fn damaged_object() -> Vec<u8> {
    let whole = envelope("Cut");
    ole_object::write(&whole[..whole.len() / 2]).unwrap()
}

/// A zip of `(path, bytes)` entries.
fn zip_of(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Gives entry `name` a compression method nobody reads: its part cannot be
/// read at all.
fn make_unreadable(document: &mut [u8], name: &str) {
    let mut hits = 0;
    for at in 0..document.len().saturating_sub(46) {
        let (name_at, method_at) = match &document[at..at + 4] {
            b"PK\x03\x04" => (at + 30, at + 8),
            b"PK\x01\x02" => (at + 46, at + 10),
            _ => continue,
        };
        if document.get(name_at..name_at + name.len()) == Some(name.as_bytes()) {
            document[method_at..method_at + 2].copy_from_slice(&99u16.to_le_bytes());
            hits += 1;
        }
    }
    assert_eq!(hits, 2, "both headers of {name}");
}

fn write(dir: &Path, name: &str, bytes: Vec<u8>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn start() -> (Session, AppState) {
    let session = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    (session, state)
}

/// A state with work to lose.
fn dirty() -> (Session, AppState) {
    let (session, mut state) = start();
    state.dispatch(Action::AddFolder {
        parent: state.tree().root(),
    });
    (session, state)
}

fn open(state: &mut AppState, path: &Path) {
    state.dispatch(Action::OpenProject {
        path: path.display().to_string(),
        pending_edits: false,
    });
}

fn drop_files(state: &mut AppState, paths: Vec<PathBuf>) {
    state.dispatch(Action::DropFiles {
        paths,
        target_book: None,
    });
}

/// The names of the graphs of the project.
fn graph_names(state: &AppState) -> Vec<String> {
    state.graphs().into_iter().map(|(_, name)| name).collect()
}

/// A document of three rows: a damaged one, then Beta and Gamma.
fn three_graphs(dir: &Path) -> PathBuf {
    write(
        dir,
        "three.docx",
        zip_of(&[
            ("word/embeddings/oleObject1.bin", damaged_object()),
            ("word/embeddings/oleObject2.bin", object("Beta")),
            ("word/embeddings/oleObject3.bin", object("Gamma")),
        ]),
    )
}

/// A document of two rows that each hold a `Graph1` over a `Book1`, the
/// second with Y values ten times larger.
fn two_clashing(dir: &Path) -> PathBuf {
    write(
        dir,
        "clash.docx",
        zip_of(&[
            (
                "word/embeddings/oleObject1.bin",
                object_scaled("Graph1", 1.0),
            ),
            (
                "word/embeddings/oleObject2.bin",
                object_scaled("Graph1", 10.0),
            ),
        ]),
    )
}

/// Which rows of the list are ticked.
fn ticks(state: &AppState) -> Vec<bool> {
    state
        .document_graphs()
        .expect("the list")
        .rows
        .iter()
        .map(|row| row.ticked)
        .collect()
}

/// The Y values the graph `graph` plots, read from the column it references.
fn plotted(state: &AppState, graph: NodeId) -> Vec<f64> {
    let tree = state.tree();
    let NodeKind::Graph { spec, .. } = tree.node(graph).expect("graph").kind() else {
        panic!("not a graph");
    };
    let y = spec.panels[0].series[0].y;
    match tree
        .node(y)
        .and_then(|n| n.as_column())
        .expect("column")
        .values()
    {
        ColumnValues::Float(values) => values.to_vec(),
        ColumnValues::Mixed(_) => panic!("mixed"),
    }
}

/// The names of the children of the root, in order.
fn root_names(state: &AppState) -> Vec<String> {
    let tree = state.tree();
    tree.children(tree.root())
        .unwrap()
        .iter()
        .map(|id| tree.node(*id).unwrap().name().to_owned())
        .collect()
}

/// A document with no graph says so before anything about unsaved work, and
/// counts the parts it could not read. Witness: ask the unsaved question
/// before scanning.
#[test]
fn a_document_without_graph_says_so_before_the_unsaved_question() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    let revision = state.snapshot().revision;
    let plain = write(
        dir.path(),
        "plain.docx",
        zip_of(&[("word/document.xml", b"<w:document/>".to_vec())]),
    );
    open(&mut state, &plain);
    assert!(state.unsaved_pending().is_none(), "nothing to ask");
    let alert = state.alert().expect("the not opened alert").message.clone();
    assert_eq!(
        alert,
        tr!(
            "error-document-no-graph",
            path = plain.display().to_string()
        )
    );
    assert_eq!(state.snapshot().revision, revision, "the project is intact");
    assert!(!state.document_graphs_open());
    state.dispatch(Action::DismissAlert);

    let mut bytes = zip_of(&[
        ("word/document.xml", b"<w:document/>".to_vec()),
        ("word/media/data.bin", vec![7; 64]),
    ]);
    make_unreadable(&mut bytes, "word/media/data.bin");
    let unreadable = write(dir.path(), "unreadable.docx", bytes);
    open(&mut state, &unreadable);
    let alert = state.alert().expect("alert").message.clone();
    assert!(
        alert.contains(&tr!("error-document-unreadable-parts", count = 1)),
        "{alert}"
    );
    assert!(state.unsaved_pending().is_none());
}

/// A document that is not a zip is refused like a damaged file.
#[test]
fn a_document_that_is_not_a_zip_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let path = write(
        dir.path(),
        "old.docx",
        b"\xD0\xCF\x11\xE0 an old .doc".to_vec(),
    );
    open(&mut state, &path);
    let alert = state.alert().expect("alert").message.clone();
    assert!(alert.contains(&path.display().to_string()), "{alert}");
}

/// One graph opens directly as a new untitled project, with the document and
/// the slide in the message; no list. Witness: always show the list, or keep
/// the document as the path of the project.
#[test]
fn a_single_graph_opens_directly_as_an_untitled_project() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let word = write(
        dir.path(),
        "one.docx",
        zip_of(&[("word/embeddings/oleObject1.bin", object("Alpha"))]),
    );
    open(&mut state, &word);
    assert!(!state.document_graphs_open(), "no list for one graph");
    assert!(state.alert().is_none());
    assert!(
        state.path().is_empty(),
        "untitled: the document is not the path"
    );
    assert_eq!(graph_names(&state), ["Alpha"]);
    assert!(state.take_opened_figure_graphs().len() == 1);
    assert_eq!(
        state.status().expect("message").text,
        tr!(
            "status-document-opened",
            name = "Alpha",
            path = word.display().to_string()
        )
    );

    // A presentation says the slide.
    let rels = r#"<Relationships><Relationship Id="rId0" Type="t" Target="../embeddings/oleObject1.bin"/></Relationships>"#;
    let slides = write(
        dir.path(),
        "one.pptx",
        zip_of(&[
            ("ppt/slides/_rels/slide3.xml.rels", rels.as_bytes().to_vec()),
            ("ppt/embeddings/oleObject1.bin", object("Delta")),
        ]),
    );
    open(&mut state, &slides);
    assert_eq!(graph_names(&state), ["Delta"]);
    assert_eq!(
        state.status().expect("message").text,
        tr!(
            "status-document-opened-slide",
            name = "Delta",
            slide = 3,
            path = slides.display().to_string()
        )
    );
}

/// A single graph goes through the usual unsaved-work question, which can be
/// answered Cancel (nothing is kept).
#[test]
fn a_single_graph_asks_about_unsaved_work_first() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    let word = write(
        dir.path(),
        "one.docx",
        zip_of(&[("word/embeddings/oleObject1.bin", object("Alpha"))]),
    );
    open(&mut state, &word);
    assert_eq!(
        state.unsaved_pending(),
        Some(&UnsavedGesture::OpenDocumentGraph)
    );
    assert!(graph_names(&state).is_empty(), "nothing replaced yet");
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Cancel));
    assert!(graph_names(&state).is_empty());
    open(&mut state, &word);
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Discard));
    assert_eq!(graph_names(&state), ["Alpha"]);
}

/// Several rows: the list opens with the first readable one selected, a
/// damaged row cannot be chosen, and Open on a row opens that graph. Witness:
/// open row 0 whatever the choice, or allow a damaged row.
#[test]
fn several_graphs_open_a_list_and_open_the_chosen_row() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let document = three_graphs(dir.path());
    open(&mut state, &document);
    assert!(state.document_graphs_open());
    let view = state.document_graphs().expect("the list");
    assert_eq!(view.rows.len(), 3);
    assert_eq!(view.file_name, "three.docx");
    let reason = view.rows[0].unreadable.expect("the cut one is greyed");
    assert!(reason.contains("oleObject1.bin"), "{reason}");
    assert!(
        !reason.contains("three.docx"),
        "the list is the document: {reason}"
    );
    assert_eq!(view.rows[1].name, "Beta");
    assert_eq!(view.rows[2].name, "Gamma");
    assert!(
        view.rows[1]
            .thumbnail
            .is_some_and(|png| png.starts_with(b"\x89PNG")),
        "a thumbnail drawn from the data"
    );
    assert_eq!(ticks(&state), [false; 3], "nothing is ticked at first");
    assert_eq!(view.ticked, 0);
    assert_eq!(
        view.focus,
        Some(1),
        "the focus starts on the first readable row"
    );
    assert_eq!(
        state.open_dialog(),
        Some(stokesforge_app_state::state::open_dialog::OpenDialog::DocumentGraphs)
    );

    state.dispatch(Action::SelectDocumentGraph(0));
    assert_eq!(ticks(&state), [false; 3], "a damaged row cannot be ticked");
    state.dispatch(Action::SelectDocumentGraph(2));
    assert_eq!(ticks(&state), [false, false, true]);
    state.dispatch(Action::OpenDocumentGraph(0));
    assert!(state.document_graphs_open(), "a damaged row does not open");
    assert!(graph_names(&state).is_empty());

    // Decoded once, at the scan: the document is not read again to open.
    std::fs::remove_file(&document).unwrap();
    state.dispatch(Action::OpenDocumentGraph(2));
    assert!(!state.document_graphs_open());
    assert_eq!(graph_names(&state), ["Gamma"]);
    assert!(state.path().is_empty());
    assert!(state.take_opened_figure_graphs().len() == 1);
}

/// Cancel closes the list and changes nothing.
#[test]
fn cancel_closes_the_list_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    let revision = state.snapshot().revision;
    open(&mut state, &three_graphs(dir.path()));
    assert!(state.document_graphs_open());
    state.dispatch(Action::CloseDocumentGraphs);
    assert!(!state.document_graphs_open());
    assert_eq!(state.snapshot().revision, revision);
}

/// Open in the list passes through the unsaved-work question; Cancel there
/// leaves the list and the project. Witness: skip the question.
#[test]
fn opening_from_the_list_asks_about_unsaved_work() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    let revision = state.snapshot().revision;
    open(&mut state, &three_graphs(dir.path()));
    assert!(state.unsaved_pending().is_none(), "the list comes first");
    state.dispatch(Action::OpenDocumentGraph(1));
    assert_eq!(
        state.unsaved_pending(),
        Some(&UnsavedGesture::OpenDocumentGraph)
    );
    assert_eq!(state.snapshot().revision, revision, "nothing replaced yet");
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Cancel));
    assert!(state.document_graphs_open(), "the list stays");
    assert_eq!(state.snapshot().revision, revision);
    assert!(graph_names(&state).is_empty());

    state.dispatch(Action::OpenDocumentGraph(1));
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Discard));
    assert!(!state.document_graphs_open());
    assert_eq!(graph_names(&state), ["Beta"]);
}

/// The gestures of the list: a plain click ticks one row alone, Ctrl+click
/// toggles, Shift+click ticks the readable rows of a range, Check All and
/// Check None, the focus moves without ticking. Witness: let a plain click
/// keep the other ticks, or let Check All tick the damaged row.
#[test]
fn the_ticks_follow_click_toggle_range_and_check_all() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    open(&mut state, &three_graphs(dir.path()));
    state.dispatch(Action::ToggleDocumentGraph(1));
    state.dispatch(Action::ToggleDocumentGraph(2));
    assert_eq!(ticks(&state), [false, true, true]);
    state.dispatch(Action::ToggleDocumentGraph(1));
    assert_eq!(ticks(&state), [false, false, true]);
    state.dispatch(Action::SelectDocumentGraph(1));
    assert_eq!(
        ticks(&state),
        [false, true, false],
        "a plain click: that row alone"
    );
    state.dispatch(Action::SelectDocumentGraphRange(2));
    assert_eq!(ticks(&state), [false, true, true]);
    state.dispatch(Action::SelectDocumentGraph(2));
    state.dispatch(Action::SelectDocumentGraphRange(1));
    assert_eq!(
        ticks(&state),
        [false, true, true],
        "the range from the anchor"
    );
    state.dispatch(Action::SelectDocumentGraphRange(0));
    assert_eq!(
        ticks(&state),
        [false, true, true],
        "a damaged row answers no range"
    );
    state.dispatch(Action::CheckAllDocumentGraphs(false));
    assert_eq!(ticks(&state), [false; 3]);
    state.dispatch(Action::CheckAllDocumentGraphs(true));
    assert_eq!(
        ticks(&state),
        [false, true, true],
        "Check All skips the damaged row"
    );
    state.dispatch(Action::FocusDocumentGraph(1));
    assert_eq!(state.document_graphs().unwrap().focus, Some(1));
    assert_eq!(
        ticks(&state),
        [false, true, true],
        "the focus ticks nothing"
    );
    state.dispatch(Action::FocusDocumentGraph(0));
    assert_eq!(
        state.document_graphs().unwrap().focus,
        Some(1),
        "not a damaged row"
    );
}

/// Open with nothing ticked asks nothing and opens nothing.
#[test]
fn open_with_nothing_ticked_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    open(&mut state, &three_graphs(dir.path()));
    state.dispatch(Action::OpenDocumentGraphs);
    assert!(state.unsaved_pending().is_none());
    assert!(state.document_graphs_open());
    assert!(graph_names(&state).is_empty());
}

/// Two rows that each hold a `Graph1` over a `Book1` open into one project:
/// the second row's names get the copy suffix, and each graph plots its own
/// book; a window opens for each graph, the history is empty. Witness: skip
/// the renaming (the insertion fails), or resolve a graph to the first book.
#[test]
fn two_ticked_rows_open_into_one_project_with_their_own_books() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let document = two_clashing(dir.path());
    open(&mut state, &document);
    state.dispatch(Action::SelectDocumentGraph(0));
    state.dispatch(Action::ToggleDocumentGraph(1));
    assert_eq!(ticks(&state), [true, true]);
    // Decoded once, at the scan: the document is not read again to open.
    std::fs::remove_file(&document).unwrap();
    state.dispatch(Action::OpenDocumentGraphs);
    assert!(!state.document_graphs_open());
    assert!(state.path().is_empty(), "untitled");
    assert!(!state.can_undo(), "the history is empty after the open");
    assert_eq!(
        root_names(&state),
        ["Graph1", "Book1", "Graph1 copy 1", "Book1 copy 1"]
    );
    assert_eq!(
        state.status().expect("message").text,
        tr!(
            "status-document-opened-several",
            count = 2,
            path = document.display().to_string()
        )
    );
    let windows = state.take_opened_figure_graphs();
    assert_eq!(windows.len(), 2, "a window for each graph");
    assert_eq!(plotted(&state, windows[0]), [1.0, 4.0, 9.0]);
    assert_eq!(plotted(&state, windows[1]), [10.0, 40.0, 90.0]);
    let names: Vec<_> = windows
        .iter()
        .map(|id| state.tree().node(*id).unwrap().name().to_owned())
        .collect();
    assert_eq!(names, ["Graph1", "Graph1 copy 1"]);
}

/// The order of the project is the order of the rows, not of the ticks, and
/// a clash is judged without the case. Witness: open in tick order, or compare
/// names with the case.
#[test]
fn the_rows_are_merged_in_row_order_and_clashes_ignore_the_case() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let document = write(
        dir.path(),
        "case.docx",
        zip_of(&[
            (
                "word/embeddings/oleObject1.bin",
                object_scaled("Alpha", 1.0),
            ),
            (
                "word/embeddings/oleObject2.bin",
                object_scaled("ALPHA", 10.0),
            ),
            (
                "word/embeddings/oleObject3.bin",
                object_scaled("Gamma", 100.0),
            ),
        ]),
    );
    open(&mut state, &document);
    state.dispatch(Action::ToggleDocumentGraph(2));
    state.dispatch(Action::ToggleDocumentGraph(1));
    state.dispatch(Action::ToggleDocumentGraph(0));
    state.dispatch(Action::OpenDocumentGraphs);
    assert_eq!(
        graph_names(&state),
        ["Alpha", "ALPHA copy 1", "Gamma"],
        "row order; the second Alpha is a clash whatever its case"
    );
    let windows = state.take_opened_figure_graphs();
    let plots: Vec<_> = windows.iter().map(|id| plotted(&state, *id)[0]).collect();
    assert_eq!(plots, [1.0, 10.0, 100.0]);
}

/// A double-click opens that row alone, whatever the ticks; Open then opens
/// the ticked rows, and Cancel at the unsaved-work question keeps the ticks.
/// Witness: let the double-click open the ticked rows, or clear the ticks on
/// Cancel.
#[test]
fn a_double_click_opens_one_row_and_cancel_keeps_the_ticks() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = dirty();
    open(&mut state, &two_clashing(dir.path()));
    state.dispatch(Action::CheckAllDocumentGraphs(true));
    state.dispatch(Action::OpenDocumentGraphs);
    assert_eq!(
        state.unsaved_pending(),
        Some(&UnsavedGesture::OpenDocumentGraph)
    );
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Cancel));
    assert!(state.document_graphs_open());
    assert_eq!(
        ticks(&state),
        [true, true],
        "Cancel keeps the list and the ticks"
    );
    assert!(graph_names(&state).is_empty());

    state.dispatch(Action::OpenDocumentGraph(1));
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Discard));
    assert_eq!(graph_names(&state), ["Graph1"], "that row alone");
    let windows = state.take_opened_figure_graphs();
    assert_eq!(windows.len(), 1);
    assert_eq!(plotted(&state, windows[0]), [10.0, 40.0, 90.0]);
}

/// A document of damaged graphs only: one row is an alert naming it, several
/// give a list whose Open cannot be pressed.
#[test]
fn damaged_graphs_only_cannot_be_opened() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let one = write(
        dir.path(),
        "cut.docx",
        zip_of(&[("word/embeddings/oleObject1.bin", damaged_object())]),
    );
    open(&mut state, &one);
    let alert = state.alert().expect("alert").message.clone();
    assert!(alert.contains(&one.display().to_string()), "{alert}");
    state.dispatch(Action::DismissAlert);

    let two = write(
        dir.path(),
        "cuts.docx",
        zip_of(&[
            ("word/embeddings/oleObject1.bin", damaged_object()),
            ("word/embeddings/oleObject2.bin", {
                let mut other = envelope("Other");
                other.truncate(other.len() / 3);
                ole_object::write(&other).unwrap()
            }),
        ]),
    );
    open(&mut state, &two);
    let view = state.document_graphs().expect("the list");
    assert!(!view.any_readable, "nothing can be chosen");
    state.dispatch(Action::ToggleDocumentGraph(0));
    state.dispatch(Action::CheckAllDocumentGraphs(true));
    assert_eq!(ticks(&state), [false, false]);
    state.dispatch(Action::OpenDocumentGraphs);
    assert!(state.unsaved_pending().is_none() && graph_names(&state).is_empty());
    state.dispatch(Action::OpenDocumentGraph(0));
    assert!(state.unsaved_pending().is_none() && graph_names(&state).is_empty());
}

/// The linked object mode refuses to replace its project, from the list as
/// well, ticked rows included. Witness: leave `OpenDocumentGraph` or
/// `OpenDocumentGraphs` out of the refusal.
#[test]
fn a_linked_object_refuses_to_open_a_document_graph() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let document = three_graphs(dir.path());
    open(&mut state, &document);
    assert!(state.document_graphs_open());
    state
        .open_object(&object("Linked"), Some("Slides.odp".into()))
        .expect("readable");
    assert!(state.object_linked());
    state.dispatch(Action::OpenDocumentGraph(1));
    assert_eq!(graph_names(&state), ["Linked"]);
    assert!(state.unsaved_pending().is_none());
    state.dispatch(Action::CheckAllDocumentGraphs(true));
    state.dispatch(Action::OpenDocumentGraphs);
    assert_eq!(graph_names(&state), ["Linked"]);
    assert!(state.unsaved_pending().is_none());
    // File ▸ Open is refused as well.
    open(&mut state, &document);
    assert_eq!(graph_names(&state), ["Linked"]);
}

/// A dropped document acts like File ▸ Open: it is handed back to open, never
/// imported; without a graph it says so; with other files it is refused; while
/// something is open it is refused as well. Witness: let the drop fall through
/// to the import.
#[test]
fn a_dropped_document_opens_like_file_open_and_is_never_imported() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start();
    let plain = write(
        dir.path(),
        "plain.docx",
        zip_of(&[("word/document.xml", b"<w:document/>".to_vec())]),
    );
    drop_files(&mut state, vec![plain.clone()]);
    assert!(state.import_state().is_none(), "not imported");
    assert_eq!(state.take_figure_to_open(), Some(plain.clone()));
    open(&mut state, &plain);
    assert!(state.alert().is_some(), "the no-graph message");
    state.dispatch(Action::DismissAlert);

    let document = three_graphs(dir.path());
    let csv = write(dir.path(), "data.csv", b"a,b\n1,2\n".to_vec());
    drop_files(&mut state, vec![document.clone(), csv]);
    assert_eq!(state.take_figure_to_open(), None);
    assert!(state.import_state().is_none(), "nothing done");
    assert_eq!(
        state.status().expect("message").text,
        tr!("error-document-drop-several")
    );

    drop_files(&mut state, vec![document.clone()]);
    assert_eq!(state.take_figure_to_open(), Some(document.clone()));
    open(&mut state, &document);
    assert!(state.document_graphs_open());
    // The list is open: another drop is refused.
    drop_files(&mut state, vec![document.clone()]);
    assert_eq!(state.take_figure_to_open(), None);
    assert_eq!(
        state.status().expect("message").text,
        tr!("error-document-drop-busy")
    );
}

/// A zip with another extension opens when it holds graphs; without any it is
/// left to the import, as before. File ▸ Open does not offer such files.
#[test]
fn a_dropped_zip_with_another_extension_opens_only_when_it_holds_graphs() {
    let dir = tempfile::tempdir().unwrap();
    // A fake .xlsx would reach the import, which reads the user's templates.
    std::env::set_var(
        stokesforge_import::config_dir::CONFIG_DIR_VARIABLE,
        dir.path(),
    );
    let (_session, mut state) = start();
    let sheet = write(
        dir.path(),
        "book.xlsx",
        zip_of(&[("xl/embeddings/oleObject1.bin", object("FromExcel"))]),
    );
    drop_files(&mut state, vec![sheet.clone()]);
    assert_eq!(state.take_figure_to_open(), Some(sheet.clone()));
    assert!(state.import_state().is_none());
    open(&mut state, &sheet);
    assert_eq!(graph_names(&state), ["FromExcel"]);

    let empty = write(
        dir.path(),
        "empty.xlsx",
        zip_of(&[("xl/workbook.xml", b"<workbook/>".to_vec())]),
    );
    drop_files(&mut state, vec![empty]);
    assert_eq!(state.take_figure_to_open(), None, "left to the import");
    assert!(state.alert().is_none());
}

/// Not a test of the behaviour: writes the documents of the trial of the
/// window (a presentation of three graphs with a slide and a copy, a text of one
/// graph) into the folder named by `STOKESFORGE_TRIAL_DOCS`, for `run-stokesforge`.
/// Run: `STOKESFORGE_TRIAL_DOCS=<dir> cargo test -p stokesforge-app-state --test
/// office_document_open -- --ignored write_the_trial_documents`.
#[test]
#[ignore = "writes files for a manual trial"]
fn write_the_trial_documents() {
    let Some(dir) = std::env::var_os("STOKESFORGE_TRIAL_DOCS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let rels = |target: &str| {
        format!(
            r#"<Relationships><Relationship Id="rId0" Type="t" Target="{target}"/></Relationships>"#
        )
        .into_bytes()
    };
    write(
        &dir,
        "trial-three.pptx",
        zip_of(&[
            ("ppt/embeddings/oleObject1.bin", damaged_object()),
            (
                "ppt/embeddings/oleObject2.bin",
                object("Absorbance spectrum"),
            ),
            ("ppt/embeddings/oleObject3.bin", object("Calibration curve")),
            ("ppt/embeddings/oleObject4.bin", object("Calibration curve")),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                rels("../embeddings/oleObject2.bin"),
            ),
            (
                "ppt/slides/_rels/slide5.xml.rels",
                rels("../embeddings/oleObject3.bin"),
            ),
        ]),
    );
    write(
        &dir,
        "trial-clash.docx",
        zip_of(&[
            ("word/embeddings/oleObject1.bin", damaged_object()),
            (
                "word/embeddings/oleObject2.bin",
                object_scaled("Graph1", 1.0),
            ),
            (
                "word/embeddings/oleObject3.bin",
                object_scaled("Graph1", 10.0),
            ),
            ("word/embeddings/oleObject4.bin", object("Beta")),
        ]),
    );
    write(
        &dir,
        "trial-one.docx",
        zip_of(&[("word/embeddings/oleObject1.bin", object("Only graph"))]),
    );
}

/// Time from Open to the list (or the project) for a big document, `#[ignore]`d:
/// `STOKESFORGE_BIG_DOC=<path> cargo test -p stokesforge-app-state --test
/// office_document_open --release -- --ignored --nocapture time_a_big_document`.
#[test]
#[ignore = "measures a document outside the repository"]
fn time_a_big_document() {
    let Some(path) = std::env::var_os("STOKESFORGE_BIG_DOC").map(PathBuf::from) else {
        return;
    };
    let (_session, mut state) = start();
    let started = std::time::Instant::now();
    open(&mut state, &path);
    let elapsed = started.elapsed();
    eprintln!(
        "open of {}: {elapsed:?} (list shown: {}, graphs: {:?}, alert: {:?})",
        path.display(),
        state.document_graphs_open(),
        graph_names(&state),
        state.alert().map(|alert| &alert.message),
    );
    for row in state
        .document_graphs()
        .map(|view| view.rows)
        .unwrap_or_default()
    {
        eprintln!(
            "  row {:?}: slide {:?}, copies {}, thumbnail {}, unreadable {:?}",
            row.name,
            row.slide,
            row.copies,
            row.thumbnail.is_some(),
            row.unreadable,
        );
    }
}
