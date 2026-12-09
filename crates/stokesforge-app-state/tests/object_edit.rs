//! #577: the "edit this object" mode, on the neutral interface (no file, no
//! LibreOffice, no COM): what the caller takes, what it answers, what the
//! window does.

use stokesforge_app_state::state::{
    Action, AppState, CallerEvent, ObjectUpdate, UnsavedChoice, UpdateFailure,
};
use stokesforge_core::{Column, NodeId, Project};
use stokesforge_persistence::graph_payload::{build_graph, decode, decode_document};
use stokesforge_persistence::ole_object;
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;

/// The envelope of a graph named `Graph1` over a workbook `Book1`, and whether
/// to wrap it into an OLE object.
fn envelope() -> Vec<u8> {
    let mut project = Project::new("Source").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(
            sheet,
            None,
            Some("Time"),
            Column::from_f64(&[0.0, 1.0, 2.0]),
        )
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Signal"),
            Column::from_f64(&[1.0, 4.0, 9.0]),
        )
        .unwrap();
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty("Spectrum").with_panels(panel);
    let graph = project
        .add_graph(root, Some("Graph1"), spec.clone())
        .unwrap();
    build_graph(project.tree(), graph, &spec, 64 << 20).unwrap()
}

fn object() -> Vec<u8> {
    ole_object::write(&envelope()).unwrap()
}

fn opened(bytes: &[u8]) -> (Session, AppState) {
    let session = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    state
        .open_object(bytes, Some("Slides.odp".into()))
        .expect("readable");
    (session, state)
}

fn graph_of(state: &AppState) -> NodeId {
    state.object_graph().expect("the graph of the document")
}

/// A change of the project that is not a graph edit.
fn edit(state: &mut AppState) {
    state.dispatch(Action::AddWorkbook);
}

fn books(update: &ObjectUpdate) -> usize {
    let (project, _) = decode(&update.envelope).expect("decodes");
    let tree = project.tree();
    tree.walk_all()
        .into_iter()
        .filter(|id| {
            tree.node(*id).is_some_and(|n| {
                matches!(n.kind(), stokesforge_core::node::NodeKind::Workbook { .. })
            })
        })
        .count()
}

#[test]
fn it_opens_clean_on_its_graph_whatever_the_form() {
    for bytes in [object(), envelope()] {
        let (_session, mut state) = opened(&bytes);
        assert!(state.object_linked());
        assert_eq!(
            state.tree().node(graph_of(&state)).unwrap().name(),
            "Graph1"
        );
        assert_eq!(state.take_opened_figure_graph(), Some(graph_of(&state)));
        assert!(state.path().is_empty());
        assert_eq!(
            state.window_title(),
            stokesforge_app_state::tr!(
                "window-title-object",
                name = "Graph1",
                document = "Slides.odp"
            )
        );
    }
}

#[test]
fn a_foreign_or_damaged_object_is_refused_with_a_sentence() {
    let session = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    for bytes in [&b"hello"[..], &b""[..], &b"SFGP\x01\x00\x00\x00junk"[..]] {
        let message = state.open_object(bytes, None).expect_err("refused");
        assert!(!message.is_empty());
        assert!(!state.object_linked());
    }
}

#[test]
fn closing_untouched_sends_nothing() {
    let (_session, mut state) = opened(&object());
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.take_quit_ready());
    assert!(state.take_object_update().is_none());
    assert_eq!(state.object_accepted(), 0);
}

#[test]
fn save_sends_the_edit_and_the_project_is_clean_only_once_delivered() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    assert!(state.window_title().contains('•'));
    state.dispatch(Action::Save);
    let update = state.take_object_update().expect("an update");
    assert_eq!(update.number, 1);
    assert_eq!(books(&update), 2, "the edit is in the update");
    assert!(update.png.starts_with(b"\x89PNG"));
    assert!(update.svg.starts_with(b"<?xml") || update.svg.starts_with(b"<svg"));
    assert_eq!(
        stokesforge_persistence::graph_payload::extract(&update.svg).unwrap(),
        None,
        "a plain picture"
    );
    assert!(update.size.0 > 0 && update.size.1 > 0);
    assert!(state.take_object_update().is_none(), "taken once");
    assert!(
        state.window_title().contains('•'),
        "not clean before the answer"
    );
    state.object_delivered(1);
    assert!(!state.window_title().contains('•'));
    assert_eq!(state.object_accepted(), 1);
}

#[test]
fn a_failed_update_keeps_the_work_unsaved_and_a_late_ok_still_counts() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    state.take_object_update().unwrap();
    state.object_failed(1, UpdateFailure::NoAnswer);
    assert!(state.window_title().contains('•'));
    assert_eq!(state.object_accepted(), 0);
    state.object_delivered(1);
    assert!(!state.window_title().contains('•'), "late, but delivered");
    assert_eq!(state.object_accepted(), 1);
    // A number nobody knows changes nothing.
    state.object_delivered(7);
    assert_eq!(state.object_accepted(), 1);
}

#[test]
fn numbers_follow_each_other() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    assert_eq!(state.take_object_update().unwrap().number, 1);
    state.object_delivered(1);
    edit(&mut state);
    state.dispatch(Action::Save);
    assert_eq!(state.take_object_update().unwrap().number, 2);
}

#[test]
fn an_update_over_the_cap_is_refused_and_nothing_is_prepared() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.set_graph_data_limit(10);
    state.dispatch(Action::Save);
    assert!(state.take_object_update().is_none());
    assert!(state.status().unwrap().is_error());
    assert!(state.window_title().contains('•'));
    state.set_graph_data_limit(64 << 20);
    state.dispatch(Action::Save);
    assert!(
        state.take_object_update().is_some(),
        "works again under the cap"
    );
}

#[test]
fn a_deleted_graph_refuses_the_update_until_the_deletion_is_undone() {
    let (_session, mut state) = opened(&object());
    let graph = graph_of(&state);
    state.dispatch(Action::DeleteObjects(vec![graph]));
    assert!(state.tree().node(graph).is_none(), "deleted");
    state.dispatch(Action::Save);
    assert!(state.take_object_update().is_none());
    let message = state.status().unwrap();
    assert!(message.is_error());
    assert_eq!(
        message.text,
        stokesforge_app_state::tr!("error-object-graph-deleted")
    );
    state.dispatch(Action::Undo);
    state.dispatch(Action::Save);
    assert!(state.take_object_update().is_some());
}

#[test]
fn closing_with_changes_sends_them_without_a_question_then_quits_when_accepted() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.unsaved_pending().is_none(), "no question");
    assert!(!state.take_quit_ready(), "waits for the caller");
    let update = state.take_object_update().expect("sent");
    assert_eq!(books(&update), 2);
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
}

#[test]
fn a_failed_close_stays_and_the_next_one_asks_the_usual_question() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    let update = state.take_object_update().unwrap();
    state.object_failed(update.number, UpdateFailure::Refused("busy".into()));
    assert!(!state.take_quit_ready(), "the window stays");
    assert!(state.status().unwrap().is_error());
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.unsaved_pending().is_some(), "the usual question");
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Discard));
    assert!(state.take_quit_ready());
}

#[test]
fn finish_sends_and_closes_like_the_window_does() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.object_finish();
    let update = state.take_object_update().expect("sent");
    assert!(!state.take_quit_ready());
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
    // Untouched: it just closes.
    let (_session, mut state) = opened(&object());
    state.object_finish();
    assert!(state.take_object_update().is_none());
    assert!(state.take_quit_ready());
}

#[test]
fn a_gone_caller_leaves_the_window_and_save_becomes_save_as() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.object_caller_gone();
    assert!(!state.object_linked());
    assert!(state.object_save_label().is_none());
    assert!(state.replace_project_blocked().is_none());
    // Save: with no path the window layer asks where; the state writes a file.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.stf").display().to_string();
    state.dispatch(Action::SaveAs { path: path.clone() });
    assert!(std::path::Path::new(&path).is_file());
    assert_eq!(state.path(), path);
    assert!(state.take_object_update().is_none());
}

#[test]
fn the_whole_project_comes_back_and_the_original_graph_is_the_shown_one() {
    let (_session, mut state) = opened(&object());
    state.dispatch(Action::AddGraph);
    state.dispatch(Action::AddWorkbook);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    let (project, _, graph) = decode_document(&update.envelope, std::path::Path::new("x")).unwrap();
    let tree = project.tree();
    let graphs: Vec<_> = tree
        .walk_all()
        .into_iter()
        .filter(|id| {
            tree.node(*id)
                .is_some_and(|n| matches!(n.kind(), stokesforge_core::node::NodeKind::Graph { .. }))
        })
        .collect();
    assert_eq!(graphs.len(), 2, "the added graph is there");
    assert_eq!(books(&update), 2, "the added workbook is there");
    assert!(graph.is_some());
}

#[test]
fn a_stale_calculation_asks_nothing() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    assert!(state.take_object_update().is_some());
    assert!(!state.blocking_dialog());
}

#[test]
fn new_project_and_open_are_refused_while_the_document_listens() {
    let (_session, mut state) = opened(&object());
    assert!(!state.can_new_project());
    assert!(state.replace_project_blocked().is_some());
    let before = state.tree().len();
    state.dispatch(Action::NewProject {
        pending_edits: false,
    });
    // A real file with other content: opening it would replace the project.
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("other.stf");
    let mut project = Project::new("Other").unwrap();
    for name in ["A", "B", "C"] {
        let root = project.root();
        project.add_workbook(root, Some(name)).unwrap();
    }
    let writer = Session::spawn(project, None).unwrap();
    writer.handle().save(&other).unwrap();
    state.dispatch(Action::OpenProject {
        path: other.display().to_string(),
        pending_edits: false,
    });
    assert!(state.unsaved_pending().is_none());
    assert_eq!(state.tree().len(), before);
    assert!(state.object_linked());
}

#[test]
fn save_as_writes_a_copy_and_keeps_the_link_and_the_unsent_changes() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.stf").display().to_string();
    state.dispatch(Action::SaveAs { path: path.clone() });
    assert!(std::path::Path::new(&path).is_file());
    assert!(
        state.path().is_empty(),
        "the copy is not the project's path"
    );
    assert!(state.object_linked());
    assert!(state.window_title().contains('•'), "still unsent");
    state.dispatch(Action::Save);
    assert!(state.take_object_update().is_some());
}

#[test]
fn raise_is_read_once() {
    let (_session, mut state) = opened(&object());
    assert!(!state.take_object_raise());
    state.object_raise();
    assert!(state.take_object_raise());
    assert!(!state.take_object_raise());
}

#[test]
fn the_wire_hands_updates_over_and_takes_the_answers() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    edit(&mut state);
    state.dispatch(Action::Save);
    assert!(state.poll_object_link());
    let update = ends.updates.try_recv().expect("handed over");
    assert_eq!(update.number, 1);
    ends.events.send(CallerEvent::Delivered(1)).unwrap();
    ends.events.send(CallerEvent::Raise).unwrap();
    assert!(state.poll_object_link());
    assert_eq!(state.object_accepted(), 1);
    assert_eq!(ends.accepted.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(state.take_object_raise());
    ends.events.send(CallerEvent::Gone).unwrap();
    state.poll_object_link();
    assert!(!state.object_linked());
}

/// An object holding two graphs shows the one its mark names, and an update
/// that came back with a third graph reopens on the same one.
#[test]
fn the_marked_graph_is_the_shown_one_even_when_it_is_not_the_first() {
    let mut project = Project::new("Source").unwrap();
    let root = project.root();
    let spec = PlotSpec::empty("T");
    project
        .add_graph(root, Some("First"), spec.clone())
        .unwrap();
    let second = project.add_graph(root, Some("Second"), spec).unwrap();
    let payload =
        stokesforge_persistence::graph_payload::build_project(project.tree(), second, 64 << 20)
            .unwrap();
    let (_session, mut state) = opened(&payload);
    assert_eq!(
        state.tree().node(graph_of(&state)).unwrap().name(),
        "Second"
    );
    state.dispatch(Action::AddGraph);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    let (_session, reopened) = opened(&update.envelope);
    assert_eq!(
        reopened.tree().node(graph_of(&reopened)).unwrap().name(),
        "Second"
    );
    let graphs = reopened.graphs().len();
    assert_eq!(graphs, 3, "the whole project came back");
}

/// A window that is shown or moved is a change of the layout, not of what goes
/// back into the document: closing then sends nothing and the title shows no
/// mark.
#[test]
fn a_window_that_moves_is_not_a_change_to_send() {
    let (session, mut state) = opened(&object());
    let graph = graph_of(&state);
    session
        .handle()
        .set_window_geometry(
            graph,
            stokesforge_session::WindowGeometry {
                x: 10.0,
                y: 20.0,
                width: 400.0,
                height: 300.0,
                view: None,
            },
        )
        .unwrap();
    state.refresh();
    assert!(!state.window_title().contains('•'));
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.take_quit_ready(), "closes at once");
    assert!(state.take_object_update().is_none(), "nothing sent");
}
