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
        assert_eq!(state.take_opened_figure_graphs(), vec![graph_of(&state)]);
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
    assert_eq!(state.take_object_raise(), None);
    state.object_raise(None);
    assert_eq!(state.take_object_raise(), Some(None));
    assert_eq!(state.take_object_raise(), None);
}

/// The activation token of the caller reaches the shell untouched and is read once.
/// Witness: the token dropped on the way (`Some(None)`) or kept after the read.
#[test]
fn raise_keeps_the_token_of_the_caller() {
    let (_session, mut state) = opened(&object());
    state.object_raise(Some("tok-1".to_owned()));
    assert_eq!(state.take_object_raise(), Some(Some("tok-1".to_owned())));
    assert_eq!(state.take_object_raise(), None);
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
    ends.events.send(CallerEvent::Raise(None)).unwrap();
    assert!(state.poll_object_link());
    assert_eq!(state.object_accepted(), 1);
    assert_eq!(ends.accepted.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(state.take_object_raise(), Some(None));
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

// ---- #577 review: the five defects of the close and of `finish` ----

/// The title of the graph an update carries.
fn title_in(update: &ObjectUpdate) -> String {
    let (project, _, graph) = decode_document(&update.envelope, std::path::Path::new("x")).unwrap();
    stokesforge_core::compose::current_plot_spec(project.tree(), graph.unwrap())
        .unwrap()
        .title
}

/// Defect 2: `finish` with the Properties dialog open cancels the preview that
/// was not validated with OK, as Cancel does; the rest goes. Witness: drop the
/// `cancel_plot_settings` of `object_finish`.
#[test]
fn finish_cancels_a_properties_preview_not_validated() {
    use stokesforge_app_state::state::PlotTarget;
    let (_session, mut state) = opened(&object());
    let graph = graph_of(&state);
    edit(&mut state);
    state.dispatch(PlotTarget::Title.open_settings(graph));
    state.plot_edit_mut().expect("draft").spec.title = "Preview".to_string();
    state.commit_plot_edit();
    assert_eq!(state.plot_spec(graph).unwrap().title, "Preview");
    state.object_finish();
    assert!(state.plot_settings().is_none(), "the dialog is cancelled");
    assert_ne!(state.plot_spec(graph).unwrap().title, "Preview");
    let update = state.take_object_update().expect("the rest is sent");
    assert_ne!(title_in(&update), "Preview", "the preview is not sent");
    assert_eq!(books(&update), 2, "the other change is");
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
}

/// Defect 3: a `finish` that cannot be carried out says why, in a neutral way
/// (a caller that is not a file reads it too), and the window stays. Witness:
/// drop the `refusal` of `object_refused`.
#[test]
fn a_finish_that_cannot_be_carried_out_says_why() {
    // The graph was deleted.
    let (_session, mut state) = opened(&object());
    let graph = graph_of(&state);
    state.dispatch(Action::DeleteObjects(vec![graph]));
    state.object_finish();
    assert_eq!(
        state.take_object_finish_refusal().as_deref(),
        Some(stokesforge_app_state::tr!("error-object-graph-deleted").as_str())
    );
    assert!(state.take_object_finish_refusal().is_none(), "taken once");
    assert!(!state.take_quit_ready(), "the window stays");
    // Over the cap.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.set_graph_data_limit(10);
    state.object_finish();
    assert!(state.take_object_finish_refusal().is_some());
    assert!(!state.take_quit_ready());
    // The caller refused the update.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.object_finish();
    let update = state.take_object_update().unwrap();
    assert!(state.take_object_finish_refusal().is_none(), "not yet");
    state.object_failed(update.number, UpdateFailure::Refused("no".into()));
    assert!(state.take_object_finish_refusal().is_some());
    assert!(!state.take_quit_ready());
    // A finish that works says nothing.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.object_finish();
    let update = state.take_object_update().unwrap();
    state.object_delivered(update.number);
    assert!(state.take_object_finish_refusal().is_none());
    assert!(state.take_quit_ready());
}

/// Defect 3, through the wire: the server tick hands the refusal to the
/// transport thread.
#[test]
fn the_wire_carries_the_refusal_of_a_finish() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    let graph = graph_of(&state);
    state.dispatch(Action::DeleteObjects(vec![graph]));
    ends.events.send(CallerEvent::Finish).unwrap();
    assert!(state.poll_object_link());
    let cause = ends.refusals.try_recv().expect("handed to the transport");
    assert_eq!(
        cause,
        stokesforge_app_state::tr!("error-object-graph-deleted")
    );
}

/// Defect 4: the late failure of an older update does not cancel the close that
/// waits for the next one. Witness: restore `object_refused` for any number.
#[test]
fn a_late_failure_of_an_older_update_does_not_cancel_the_close() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    let first = state.take_object_update().unwrap();
    state.object_failed(first.number, UpdateFailure::NoAnswer);
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    let second = state.take_object_update().expect("the close sends again");
    assert_ne!(second.number, first.number);
    state.object_failed(first.number, UpdateFailure::Refused("late".into()));
    assert!(
        !state.status().is_some_and(|status| status.is_error()),
        "no error for an old update"
    );
    state.object_delivered(second.number);
    assert!(state.take_quit_ready(), "the close went on");
    // A number nobody knows is dropped as silently.
    let (_session, mut state) = opened(&object());
    state.object_failed(9, UpdateFailure::NoAnswer);
    assert!(state.status().is_none() || !state.status().unwrap().is_error());
}

/// Defect 5: while a long recalculation has not reached the snapshot, Save and
/// the close wait, then send ONE update with the up-to-date content, and the
/// close does not loop. Witness: drop the deferral of `object_save`.
#[test]
fn a_send_waits_for_the_snapshot_to_catch_up_and_goes_once() {
    for gesture in ["save", "close"] {
        let (_session, mut state) = opened(&object());
        edit(&mut state);
        state.pretend_recalculation(true);
        if gesture == "save" {
            state.dispatch(Action::Save);
        } else {
            state.dispatch(Action::Quit {
                pending_edits: false,
            });
        }
        assert!(state.take_object_update().is_none(), "{gesture}: deferred");
        assert!(!state.poll_object_link() || state.take_object_update().is_none());
        assert!(!state.take_quit_ready());
        state.pretend_recalculation(false);
        state.poll_object_link();
        let update = state.take_object_update().expect("sent once caught up");
        assert_eq!(books(&update), 2, "{gesture}: the content");
        state.poll_object_link();
        assert!(state.take_object_update().is_none(), "one update only");
        state.object_delivered(update.number);
        assert!(state.take_object_update().is_none(), "no second send");
        assert_eq!(state.take_quit_ready(), gesture == "close", "{gesture}");
    }
}

/// Defect 5, `finish`: it waits for the deferred send as a close does, and a
/// recalculation that ends some other way does not leave it stuck.
#[test]
fn finish_waits_for_the_snapshot_and_a_stopped_calculation_does_not_stick() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.pretend_recalculation(true);
    state.object_finish();
    assert!(state.take_object_update().is_none());
    assert!(!state.take_quit_ready());
    state.pretend_recalculation(false);
    state.poll_object_link();
    let update = state.take_object_update().expect("not stuck");
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
}

/// `finish` asks a window that has drawn to commit the typed text first, and
/// goes on by itself within the bound if the window never comes. Witness: drop
/// the expiry of `poll_object_link`.
#[test]
fn finish_waits_for_the_window_within_a_bound() {
    // A window that has drawn: asked, then goes on when it answers.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.note_object_window_pass();
    state.set_object_typing(true);
    state.object_finish();
    assert!(state.take_object_update().is_none(), "waits for the window");
    assert!(state.take_object_finish_request());
    assert!(!state.take_object_finish_request(), "asked once");
    state.object_finish_go();
    assert!(state.take_object_update().is_some());
    // A window that never comes back: the bound ends the wait.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.note_object_window_pass();
    state.set_object_typing(true);
    state.set_object_finish_wait(std::time::Duration::from_millis(20));
    state.object_finish();
    assert!(state.take_object_update().is_none());
    state.poll_object_link();
    assert!(state.take_object_update().is_none(), "within the bound");
    std::thread::sleep(std::time::Duration::from_millis(40));
    state.poll_object_link();
    let update = state.take_object_update().expect("sent after the bound");
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
    // No window ever drew: nothing can be typed, no wait.
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.object_finish();
    assert!(state.take_object_update().is_some(), "at once");
}

/// #579: the vector picture goes with each update when it is asked for (on
/// Windows by default), is a real enhanced metafile, and is left out otherwise.
#[test]
fn the_update_carries_the_vector_picture_only_when_asked() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    assert_eq!(
        update.emf.is_some(),
        cfg!(windows),
        "on by default on Windows"
    );
    state.object_delivered(update.number);
    state.set_object_emf(true);
    edit(&mut state);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    let emf = update.emf.expect("asked for");
    // The header record of an enhanced metafile, its signature ` EMF`.
    assert_eq!(&emf[0..4], &1u32.to_le_bytes());
    assert_eq!(&emf[40..44], b" EMF");
    assert!(update.png.starts_with(b"\x89PNG") && !update.svg.is_empty());
    state.object_delivered(update.number);
    state.set_object_emf(false);
    edit(&mut state);
    state.dispatch(Action::Save);
    assert!(state.take_object_update().unwrap().emf.is_none());
}

/// #579: every cause word of the COM server has a sentence of its own; the
/// work stays unsaved and the window stays; a word nobody knows is shown as it
/// came (the LibreOffice module speaks its own words).
#[test]
fn the_causes_of_the_com_server_are_told_in_a_sentence_and_the_work_stays() {
    for (word, sentence) in [
        (
            "not-saved",
            stokesforge_app_state::tr!("error-object-not-saved"),
        ),
        (
            "save-refused",
            stokesforge_app_state::tr!("error-object-save-refused"),
        ),
        (
            "container-busy",
            stokesforge_app_state::tr!("error-object-container-busy"),
        ),
        (
            "document-closed",
            stokesforge_app_state::tr!("error-object-document-closed"),
        ),
        (
            "no-document",
            stokesforge_app_state::tr!("error-object-no-document"),
        ),
    ] {
        let (_session, mut state) = opened(&object());
        edit(&mut state);
        state.dispatch(Action::Quit {
            pending_edits: false,
        });
        let update = state.take_object_update().unwrap();
        state.object_failed(update.number, UpdateFailure::Refused(word.into()));
        let message = state.status().unwrap();
        assert!(message.is_error(), "{word}");
        assert_eq!(message.text, sentence, "{word}");
        assert!(!message.text.contains(word), "the raw word is not shown");
        assert!(state.window_title().contains('•'), "{word}: still unsaved");
        assert!(!state.take_quit_ready(), "{word}: the window stays");
        assert!(state.object_linked(), "{word}");
    }
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    state.object_failed(update.number, UpdateFailure::Refused("shape-gone".into()));
    assert!(state.status().unwrap().text.contains("shape-gone"));
}

/// With a window that has drawn but nothing being typed, `finish` has nothing to wait for:
/// no delay (a covered window gets no pass to answer). Witness: drop `typing` from the
/// condition of `object_finish`: the update waits two seconds.
#[test]
fn finish_does_not_wait_when_nothing_is_typed() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.note_object_window_pass();
    state.set_object_typing(false);
    state.object_finish();
    assert!(state.take_object_update().is_some(), "at once");
    assert!(!state.take_object_finish_request(), "nothing to commit");
}

/// The quit after a `finish` is ready for the server thread alone, only once the update was
/// answered, and only after a `finish`. Witness: a plain close taken by it, or taken before
/// the answer.
#[test]
fn the_server_thread_can_take_the_quit_that_follows_a_finish() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    assert!(!state.take_finish_quit_ready(), "no finish asked");
    state.object_finish();
    assert!(
        !state.take_finish_quit_ready(),
        "the update is not answered"
    );
    let update = state.take_object_update().expect("sent");
    state.object_delivered(update.number);
    assert!(state.take_finish_quit_ready());
    assert!(!state.take_finish_quit_ready(), "once");
}

/// What `Flush` leaves for the transport: the end the test holds, and whether the
/// transport was told that no update is coming.
fn flush_over(ends: &stokesforge_app_state::state::LinkEnds) -> bool {
    ends.flush_over.try_recv().is_ok()
}

/// #579: the flag the caller reads (`pending`) is up while the application
/// holds changes the caller has not received, or a text is being typed, and down
/// once the update is delivered. Witness: never cleared after `delivered`.
#[test]
fn the_pending_flag_follows_the_unsent_work() {
    use std::sync::atomic::Ordering;
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    state.poll_object_link();
    assert!(!ends.pending.load(Ordering::SeqCst), "nothing changed");
    edit(&mut state);
    state.poll_object_link();
    assert!(ends.pending.load(Ordering::SeqCst), "a change is held");
    state.dispatch(Action::Save);
    state.poll_object_link();
    let update = ends.updates.try_recv().expect("handed over");
    assert!(ends.pending.load(Ordering::SeqCst), "not delivered yet");
    ends.events
        .send(CallerEvent::Delivered(update.number))
        .unwrap();
    state.poll_object_link();
    assert!(!ends.pending.load(Ordering::SeqCst), "delivered");
    state.set_object_typing(true);
    state.poll_object_link();
    assert!(ends.pending.load(Ordering::SeqCst), "a text is being typed");
    ends.events.send(CallerEvent::Gone).unwrap();
    state.poll_object_link();
    assert!(!ends.pending.load(Ordering::SeqCst), "nobody to tell");
}

/// #579: a `flush` with unsent work sends ONE update, keeps the window (no quit,
/// even once the update is accepted) and says nothing about being over.
/// Witness: `Flush` mapped onto `object_finish` (the quit becomes ready).
#[test]
fn a_flush_sends_the_unsent_work_and_keeps_the_window() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    edit(&mut state);
    ends.events.send(CallerEvent::Flush).unwrap();
    state.poll_object_link();
    let update = ends.updates.try_recv().expect("the change goes now");
    assert_eq!(update.number, 1);
    assert_eq!(books(&update), 2);
    assert!(
        !flush_over(&ends),
        "an update is coming, the flush is not over"
    );
    assert!(!state.take_quit_ready(), "not closing");
    ends.events
        .send(CallerEvent::Delivered(update.number))
        .unwrap();
    state.poll_object_link();
    assert!(!state.take_quit_ready(), "still not closing once accepted");
    assert!(!state.take_finish_quit_ready());
    assert!(state.object_linked(), "the window stays linked");
    assert!(!state.window_title().contains('•'), "and clean");
}

/// #579: nothing changed, nothing is sent, and the transport is told it can stop
/// waiting. Witness: a flush that always sends.
#[test]
fn a_flush_with_nothing_changed_sends_nothing_and_is_over() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    ends.events.send(CallerEvent::Flush).unwrap();
    state.poll_object_link();
    assert!(ends.updates.try_recv().is_err(), "nothing to send");
    assert!(flush_over(&ends));
    assert!(!state.take_quit_ready());
    // It can repeat.
    edit(&mut state);
    ends.events.send(CallerEvent::Flush).unwrap();
    state.poll_object_link();
    assert!(ends.updates.try_recv().is_ok());
}

/// #579: a graph text being typed is committed first: the flush waits for the
/// window, then for the bound if no window comes. Witness: no wait (the update
/// goes before the window committed).
#[test]
fn a_flush_waits_for_the_typed_text_within_a_bound() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.note_object_window_pass();
    state.set_object_typing(true);
    state.object_flush();
    assert!(state.take_object_update().is_none(), "waits for the window");
    assert!(state.take_object_finish_request());
    state.object_finish_go();
    assert!(state.take_object_update().is_some());
    assert!(!state.take_quit_ready(), "a flush never closes");
    // A window that never comes back: the bound ends the wait.
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    edit(&mut state);
    state.note_object_window_pass();
    state.set_object_typing(true);
    state.set_object_finish_wait(std::time::Duration::from_millis(20));
    state.object_flush();
    assert!(ends.updates.try_recv().is_err());
    std::thread::sleep(std::time::Duration::from_millis(60));
    state.poll_object_link();
    assert!(ends.updates.try_recv().is_ok(), "sent after the bound");
}

/// #579: a Properties dialog not validated with OK is NOT cancelled by a flush
/// (unlike `finish`). Witness: `cancel_plot_settings` in `object_flush`.
#[test]
fn a_flush_does_not_cancel_a_properties_dialog() {
    use stokesforge_app_state::state::PlotTarget;
    let (_session, mut state) = opened(&object());
    let graph = graph_of(&state);
    state.dispatch(PlotTarget::Title.open_settings(graph));
    state.object_flush();
    assert!(state.plot_settings().is_some(), "the dialog stays open");
}

/// #579: a flush that cannot be served (graph deleted, over the cap) says the
/// usual message, is over, and writes NO refusal for `finished.txt`. Witness:
/// the refusal of a flush handed to `refusals` like a finish's.
#[test]
fn a_refused_flush_says_why_and_is_not_a_refused_finish() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    let graph = graph_of(&state);
    state.dispatch(Action::DeleteObjects(vec![graph]));
    ends.events.send(CallerEvent::Flush).unwrap();
    state.poll_object_link();
    let message = state.status().expect("a message");
    assert!(message.is_error());
    assert_eq!(
        message.text,
        stokesforge_app_state::tr!("error-object-graph-deleted")
    );
    assert!(flush_over(&ends), "the flush is over");
    assert!(ends.refusals.try_recv().is_err(), "no finished.txt");
    assert!(ends.updates.try_recv().is_err());
    assert!(!state.take_quit_ready());
}

/// #628 (Windows trial, step 8): a title committed just before a send is in the
/// PICTURE too, not only in the data. The window publishes its zoom at each
/// frame; the picture reads the graph from the model at the send. Witness: make
/// `object_picture` draw a graph published before the commit (the former
/// `set_object_framing` took the window's whole graph of the previous frame).
#[test]
fn a_title_committed_before_a_send_is_in_the_picture() {
    use stokesforge_app_state::state::PlotTarget;
    let (_session, mut state) = opened(&object());
    let graph = graph_of(&state);
    // The window's frame, published before anything changes: its zoom only.
    state.set_object_framing(Some(stokesforge_render::view::ViewState::default()));
    edit(&mut state);
    state.dispatch(Action::Save);
    let before = state.take_object_update().expect("first update");
    state.object_delivered(before.number);
    state.dispatch(PlotTarget::Title.open_settings(graph));
    state.plot_edit_mut().expect("draft").spec.title = "Typed title".to_string();
    state.close_plot_settings();
    state.dispatch(Action::Save);
    let after = state.take_object_update().expect("second update");
    assert_eq!(title_in(&after), "Typed title", "the data");
    assert_ne!(after.svg, before.svg, "the picture keeps the old title");
    assert_ne!(after.png, before.png, "the picture keeps the old title");
}

/// The status bar shows the work while an update is sent and not answered, and
/// not after its answer (#628).
#[test]
fn the_work_is_reported_while_an_update_is_in_flight_and_not_after_its_answer() {
    let (_session, mut state) = opened(&object());
    assert!(state.object_send_work().is_none(), "nothing sent");
    edit(&mut state);
    state.dispatch(Action::Save);
    // Prepared but not yet taken by the transport.
    assert!(state.object_send_work().is_some());
    let update = state.take_object_update().expect("sent");
    // Handed over, not answered: only `in_flight` remains.
    let work = state.object_send_work().expect("in flight");
    assert!(!work.closing);
    state.object_delivered(update.number);
    assert!(state.object_send_work().is_none(), "answered");
}

/// A close request while the send is in flight changes the text (#628).
#[test]
fn after_a_close_request_the_work_says_the_window_closes_once_the_document_took_it() {
    let (_session, mut state) = opened(&object());
    edit(&mut state);
    state.dispatch(Action::Save);
    let update = state.take_object_update().unwrap();
    assert!(!state.object_send_work().unwrap().closing);
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.object_send_work().unwrap().closing);
    state.object_delivered(update.number);
    assert!(state.take_quit_ready());
}

/// Stop: the update is withdrawn, the window stays, the close that waited is
/// cancelled, the next close asks the usual question, a late `ok` still counts.
#[test]
fn stop_withdraws_the_update_keeps_the_window_and_cancels_the_close() {
    let (wire, ends) = stokesforge_app_state::state::object_wire();
    let (_session, mut state) = opened(&object());
    state.attach_object_wire(wire);
    edit(&mut state);
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    state.poll_object_link();
    let update = ends.updates.try_recv().expect("handed over");
    assert!(state.object_send_work().unwrap().closing);

    state.dispatch(Action::StopObjectSend);
    assert_eq!(ends.withdrawals.try_recv().ok(), Some(update.number));
    assert!(state.object_send_work().is_none());
    assert!(!state.take_quit_ready(), "the window stays");
    assert!(
        state.status().unwrap().text.contains("Sending stopped"),
        "a plain sentence says so"
    );
    assert!(!state.status().unwrap().is_error());
    assert!(state.window_title().contains('•'), "the work stays unsaved");

    // The close that waited is cancelled: the next one asks the usual question.
    state.dispatch(Action::Quit {
        pending_edits: false,
    });
    assert!(state.unsaved_pending().is_some(), "the usual question");
    state.dispatch(Action::ConfirmUnsaved(UnsavedChoice::Cancel));

    // A late `ok` still counts.
    state.object_delivered(update.number);
    assert_eq!(state.object_accepted(), 1);
    assert!(!state.window_title().contains('•'));
}
