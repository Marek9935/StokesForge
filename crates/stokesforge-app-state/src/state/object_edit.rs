//! The "edit this object" mode (#577, shared with #579): the application was
//! started on the graph of a document of another program (an OLE object, or
//! the bare envelope of a graph payload), the user edits it, and the new data
//! and picture go back to that program.
//!
//! This module is **neutral**: it knows no file, no LibreOffice, no COM. The
//! caller side is a small interface:
//!
//! - [`AppState::open_object`]: the bytes of the object and the name of the
//!   document, once, at start;
//! - [`AppState::take_object_update`]: the next update to hand over (its
//!   number, the envelope, the picture as PNG and SVG, the size in points),
//!   taken once;
//! - [`AppState::object_delivered`] / [`AppState::object_failed`]: the
//!   answer. The project counts as saved only when the caller accepted; a
//!   late `delivered` counts;
//! - [`AppState::object_caller_gone`]: the document is closed or the caller
//!   died: the window stays, Save As keeps the work, no more update;
//! - [`AppState::object_finish`]: "send and close yourself", no question;
//! - [`AppState::object_raise`]: "come to the front".
//!
//! A transport that lives on its own thread (the files of the LibreOffice
//! module) uses the [`ObjectWire`] channels instead of calling these: the
//! server tick pumps them (`poll_object_link`). A transport that lives on the
//! interface thread (the COM server of #579) calls the methods.
//!
//! What the user does: Ctrl+S, File ▸ Save and the Save button update the
//! document at once, with no confirmation; closing the window sends the
//! changes not yet sent and closes once the caller accepted. A failed send
//! keeps the window, tells why, and the NEXT close asks the usual question.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use stokesforge_core::node::NodeKind;
use stokesforge_core::NodeId;
use stokesforge_persistence::graph_payload::{build_project, decode_document, GraphPayloadError};
use stokesforge_persistence::ole_object;

use super::{AppState, UnsavedGesture};
use crate::errors;
use crate::tr;

/// The resolution of the picture sent back, in pixels per point of the
/// figure (about 300 dots per inch).
const PNG_SCALE: f32 = 300.0 / 72.0;

/// What the caller receives for one update.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectUpdate {
    /// 1, 2, ... in the order of the updates.
    pub number: u32,
    /// The envelope of the whole project (`graph_payload`).
    pub envelope: Vec<u8>,
    /// The picture, PNG at about 300 dpi.
    pub png: Vec<u8>,
    /// The same picture as a plain SVG, no data inside.
    pub svg: Vec<u8>,
    /// The size of the figure in points.
    pub size: (u32, u32),
    /// The same picture as an enhanced metafile (vector, for Word and
    /// PowerPoint on Windows, #579): `None` when it is not asked for (not on
    /// Windows) or could not be made, which never refuses the update.
    pub emf: Option<Vec<u8>>,
}

/// Why the caller did not accept an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateFailure {
    /// No answer in time.
    NoAnswer,
    /// The caller said no, with its own words.
    Refused(String),
}

/// What the caller side tells the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallerEvent {
    /// The update `n` was taken into the document.
    Delivered(u32),
    /// The update `n` was not.
    Failed(u32, UpdateFailure),
    /// The document is closed.
    Gone,
    /// Send what is not sent and close.
    Finish,
    /// Send what is not sent now and stay open (#579: the COM server asks it
    /// inside `IPersistStorage::Save`). It can repeat.
    Flush,
    /// Come to the front. The token is an opaque activation token the caller got from
    /// its own window system (Wayland: xdg-activation); `None` when it has none.
    Raise(Option<String>),
}

/// The application's end of the channels of a transport thread.
pub struct ObjectWire {
    events: mpsc::Receiver<CallerEvent>,
    updates: mpsc::Sender<ObjectUpdate>,
    refusals: mpsc::Sender<String>,
    accepted: Arc<AtomicU32>,
    pending: Arc<AtomicBool>,
    flush_over: mpsc::Sender<()>,
    /// The number of an update the user stopped waiting for (Stop).
    withdrawals: mpsc::Sender<u32>,
}

/// The transport thread's end.
pub struct LinkEnds {
    /// To send what the caller says.
    pub events: mpsc::Sender<CallerEvent>,
    /// The updates to hand over.
    pub updates: mpsc::Receiver<ObjectUpdate>,
    /// The cause of a `finish` that could not be carried out: the transport
    /// tells the caller, who then stops waiting.
    pub refusals: mpsc::Receiver<String>,
    /// How many updates were accepted so far (read at the end for the exit
    /// code).
    pub accepted: Arc<AtomicU32>,
    /// Does the application hold changes the caller has not received? Published
    /// by the server tick; the transport shows it to the caller (`pending`).
    pub pending: Arc<AtomicBool>,
    /// A `flush` was served without a new update (nothing to send, a refusal,
    /// an update already on its way): the caller stops waiting for one.
    pub flush_over: mpsc::Receiver<()>,
    /// The user stopped waiting for update `n` (Stop): withdraw it the way a
    /// timeout does. A late answer still counts.
    pub withdrawals: mpsc::Receiver<u32>,
}

/// The two ends of the channels between the application and a transport.
pub fn object_wire() -> (ObjectWire, LinkEnds) {
    let (event_sender, events) = mpsc::channel();
    let (updates_sender, updates) = mpsc::channel();
    let (refusals_sender, refusals) = mpsc::channel();
    let (flush_over_sender, flush_over) = mpsc::channel();
    let (withdrawals_sender, withdrawals) = mpsc::channel();
    let accepted = Arc::new(AtomicU32::new(0));
    let pending = Arc::new(AtomicBool::new(false));
    (
        ObjectWire {
            events,
            updates: updates_sender,
            refusals: refusals_sender,
            accepted: Arc::clone(&accepted),
            pending: Arc::clone(&pending),
            flush_over: flush_over_sender,
            withdrawals: withdrawals_sender,
        },
        LinkEnds {
            events: event_sender,
            updates,
            refusals,
            accepted,
            pending,
            flush_over,
            withdrawals,
        },
    )
}

/// The plain SVG, the PNG, the size in points and the EMF (when asked for and
/// made) of a figure.
type Picture = (Vec<u8>, Vec<u8>, (u32, u32), Option<Vec<u8>>);

/// The state of the mode, in [`AppState`].
pub(super) struct ObjectEdit {
    document: Option<String>,
    /// The graph the document shows; its picture is the one sent back.
    graph: NodeId,
    next_number: u32,
    /// The original graph as the window shows it (zoom, pan), published by the
    /// application each frame.
    framing: Option<stokesforge_render::view::ViewState>,
    /// Prepared, not yet taken.
    outgoing: Option<ObjectUpdate>,
    /// Sent, not answered: number and the revision it covers.
    in_flight: Option<(u32, (u64, u64))>,
    /// Since when an update is being sent (deferred, prepared or in flight);
    /// `None` when none is.
    busy_since: Option<Instant>,
    /// Updates that failed, kept so that a late `delivered` counts.
    unanswered: Vec<(u32, (u64, u64))>,
    accepted: u32,
    gone: bool,
    /// A close could not send: the next one asks the usual question.
    close_failed: bool,
    /// Set by a raise of the caller; the inner value is its activation token, if any.
    raise: Option<Option<String>>,
    /// Save asked while a long recalculation had not reached the snapshot: the
    /// update goes by itself once it has (one update only).
    send_deferred: bool,
    /// A pass of a window happened: it can commit what is typed on the graph.
    window_passed: bool,
    /// A graph text is being typed in a window (published at each pass of a window): only
    /// then does `finish` wait for the window to commit it.
    typing: bool,
    /// How long `finish` waits for the window to commit the typed text.
    finish_wait: Duration,
    /// `finish` (or a `flush`) was asked and is not over.
    finish: Option<FinishAsked>,
    /// A `flush` ended without a new update, not yet told to the transport.
    flush_over: bool,
    /// Why the last `finish` could not be carried out, not yet taken.
    refusal: Option<String>,
    /// The message of the last event, for the windows.
    wire: Option<ObjectWire>,
    /// Is the vector picture (EMF) sent with each update? On Windows only.
    send_emf: bool,
}

/// What the caller asked to be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AskKind {
    /// Send and close.
    Finish,
    /// Send and stay open (#579).
    Flush,
}

/// A `finish` or a `flush` asked by the caller.
struct FinishAsked {
    kind: AskKind,
    since: Instant,
    /// The window has not yet committed the text typed on the graph.
    window_to_commit: bool,
}

/// An update being sent, as the status bar shows it (S-P1/S-P2, #628).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectSendWork {
    /// How long the update has been waiting for the document.
    pub elapsed: Duration,
    /// The user asked to close: the window closes once the document has taken it.
    pub closing: bool,
}

/// The default wait of `finish` for the window (a hidden window may get no pass).
const FINISH_WINDOW_WAIT: Duration = Duration::from_secs(2);

/// The sentence for the cause a caller gave for not taking an update. The
/// words of the COM server of #579 (`stokesforge-ole`) have a sentence of
/// their own; any other cause (the LibreOffice module speaks its own words)
/// is shown as it came.
fn refusal_message(cause: &str) -> String {
    match cause.trim() {
        "not-saved" => tr!("error-object-not-saved"),
        "save-refused" => tr!("error-object-save-refused"),
        "container-busy" => tr!("error-object-container-busy"),
        "document-closed" => tr!("error-object-document-closed"),
        "no-document" => tr!("error-object-no-document"),
        other => tr!("error-object-refused", cause = other),
    }
}

/// Why the mode could not start.
fn unreadable(error: &GraphPayloadError) -> String {
    errors::graph_payload::error_message(error)
}

impl AppState {
    /// Starts the mode on `bytes` (an OLE object, or a bare envelope, told by
    /// the content) shown in `document`. The project of the window is the one
    /// the object holds, untitled and clean. The sentence says why not.
    pub fn open_object(&mut self, bytes: &[u8], document: Option<String>) -> Result<(), String> {
        let payload = match ole_object::read(bytes) {
            Ok(Some(payload)) => payload,
            Ok(None) if bytes.starts_with(b"SFGP") => bytes.to_vec(),
            Ok(None) => return Err(tr!("error-object-not-ours")),
            Err(error) => return Err(unreadable(&error)),
        };
        let (project, report, graph) =
            decode_document(&payload, Path::new("object")).map_err(|error| unreadable(&error))?;
        let graph = graph.ok_or_else(|| tr!("error-object-no-graph-inside"))?;
        self.handle
            .load_decoded(project, Some(self.load_normaliser().0))
            .map_err(|error| errors::session::error_message(&error))?;
        self.start_untitled_project();
        self.opened_figure_graphs = vec![graph];
        self.object_edit = Some(ObjectEdit {
            document,
            graph,
            next_number: 1,
            framing: None,
            outgoing: None,
            in_flight: None,
            busy_since: None,
            unanswered: Vec::new(),
            accepted: 0,
            gone: false,
            close_failed: false,
            raise: None,
            send_deferred: false,
            window_passed: false,
            typing: false,
            finish_wait: FINISH_WINDOW_WAIT,
            finish: None,
            flush_over: false,
            refusal: None,
            wire: None,
            send_emf: cfg!(windows),
        });
        if let Some(text) = super::discarded_calculations_text(&report) {
            self.warn(text);
        }
        Ok(())
    }

    /// Sends the vector picture (EMF) with each update, or not. On at start on
    /// Windows only; tests turn it on elsewhere.
    pub fn set_object_emf(&mut self, on: bool) {
        if let Some(edit) = &mut self.object_edit {
            edit.send_emf = on;
        }
    }

    /// Hands the channels of a transport thread to the mode.
    pub fn attach_object_wire(&mut self, wire: ObjectWire) {
        if let Some(edit) = &mut self.object_edit {
            edit.wire = Some(wire);
        }
    }

    /// Is the window the editor of an object of a document that still listens?
    /// New Project and Open are then greyed, Save updates the document.
    pub fn object_linked(&self) -> bool {
        self.object_edit.as_ref().is_some_and(|edit| !edit.gone)
    }

    /// The graph the document shows.
    pub fn object_graph(&self) -> Option<NodeId> {
        self.object_edit.as_ref().map(|edit| edit.graph)
    }

    /// The name of the document, when the caller gave one.
    pub fn object_document(&self) -> Option<&str> {
        self.object_edit.as_ref()?.document.as_deref()
    }

    /// The text of the Save entry while the document listens.
    pub fn object_save_label(&self) -> Option<String> {
        let edit = self.object_edit.as_ref().filter(|edit| !edit.gone)?;
        Some(match &edit.document {
            Some(name) => tr!("action-update-object", document = name.as_str()),
            None => tr!("action-update-object-nameless"),
        })
    }

    /// The zoom of the window on the original graph, to frame the picture sent
    /// back. Published by the application at each frame. Only the zoom: the
    /// graph itself is read from the model when the picture is made, so a title
    /// committed just before a send is in the picture (#628: a whole graph
    /// published here was the one of the previous frame, before the commit).
    pub fn set_object_framing(&mut self, view: Option<stokesforge_render::view::ViewState>) {
        if let Some(edit) = &mut self.object_edit {
            edit.framing = view;
        }
    }

    /// Once: the caller asked to come to the front; the value is its activation token,
    /// if it gave one (opaque here).
    pub fn take_object_raise(&mut self) -> Option<Option<String>> {
        self.object_edit.as_mut()?.raise.take()
    }

    /// Does the server thread have to keep an eye on the transport?
    pub(super) fn object_wire_attached(&self) -> bool {
        self.object_edit
            .as_ref()
            .is_some_and(|edit| edit.wire.is_some())
    }

    /// A number that moves when the link did something the windows show.
    pub(super) fn object_link_stamp(&self) -> u64 {
        self.object_edit.as_ref().map_or(0, |edit| {
            u64::from(edit.accepted) * 16
                + u64::from(edit.finish.is_some()) * 8
                + u64::from(edit.send_deferred) * 4
                + u64::from(edit.gone) * 2
                + u64::from(edit.in_flight.is_some())
        })
    }

    /// How many updates the caller accepted.
    pub fn object_accepted(&self) -> u32 {
        self.object_edit.as_ref().map_or(0, |edit| edit.accepted)
    }

    /// The update waiting to be handed over; taken once.
    pub fn take_object_update(&mut self) -> Option<ObjectUpdate> {
        self.object_edit.as_mut()?.outgoing.take()
    }

    /// The caller took update `number` into the document. The project counts as
    /// saved up to the revision that update held, then the close that waited
    /// for it goes on.
    pub fn object_delivered(&mut self, number: u32) {
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        let covered = if edit.in_flight.is_some_and(|(n, _)| n == number) {
            edit.busy_since = None;
            edit.in_flight.take().map(|(_, revision)| revision)
        } else {
            edit.unanswered
                .iter()
                .position(|(n, _)| *n == number)
                .map(|at| edit.unanswered.remove(at).1)
        };
        let Some(revision) = covered else {
            return;
        };
        edit.accepted += 1;
        edit.close_failed = false;
        if let Some(wire) = &edit.wire {
            wire.accepted.fetch_add(1, Ordering::SeqCst);
        }
        let text = match &edit.document {
            Some(name) => tr!("status-object-updated", document = name.as_str()),
            None => tr!("status-object-updated-nameless"),
        };
        if self.saved_revision.is_none_or(|saved| saved <= revision) {
            self.saved_revision = Some(revision);
        }
        if !self.has_unsaved_work(false) {
            self.autosave_remove_slot();
            self.autosave_mark_clean();
        }
        self.notice(text);
        if let Some(gesture) = self.after_save.take() {
            // The close that waited: once more if the user typed meanwhile.
            if self.has_unsaved_work(false) && matches!(gesture, UnsavedGesture::Quit) {
                self.after_save = Some(gesture);
                self.object_save();
            } else {
                self.perform_unsaved(gesture);
            }
        }
    }

    /// The caller did not take update `number`: nothing is lost, the work stays
    /// unsaved, and the cause is told. Only the update in flight can refuse a
    /// close that waits for it: the late failure of an older one (it timed out,
    /// then the caller said no) is dropped, so that it cannot cancel the close
    /// that waits for the next update.
    pub fn object_failed(&mut self, number: u32, failure: UpdateFailure) {
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        match edit.in_flight {
            Some((n, revision)) if n == number => {
                edit.in_flight = None;
                edit.busy_since = None;
                edit.unanswered.push((n, revision));
                edit.unanswered
                    .drain(..edit.unanswered.len().saturating_sub(8));
            }
            _ => {
                edit.unanswered.retain(|(n, _)| *n != number);
                return;
            }
        }
        let message = match failure {
            UpdateFailure::NoAnswer => tr!("error-object-no-answer"),
            UpdateFailure::Refused(cause) => refusal_message(&cause),
        };
        self.object_refused(message);
    }

    /// The document is closed or the caller is gone: the window stays, Save As
    /// keeps the work, nothing else is sent.
    pub fn object_caller_gone(&mut self) {
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        if edit.gone {
            return;
        }
        edit.gone = true;
        edit.outgoing = None;
        edit.in_flight = None;
        edit.busy_since = None;
        edit.unanswered.clear();
        edit.close_failed = false;
        edit.send_deferred = false;
        edit.finish = None;
        edit.flush_over = true;
        self.after_save = None;
        self.warn(tr!("status-object-gone"));
    }

    /// "Send and close", asked by the caller: the same as closing the window,
    /// with no question. A Properties preview not validated with OK is cancelled
    /// first, as by Cancel. What is typed on the graph lives in the window: once
    /// a window has drawn, it is asked to commit it on its next pass
    /// ([`AppState::take_object_finish_request`]), and the close goes on at the
    /// latest after the wait of the mode (about 2 s), because a hidden window
    /// may get no pass. If the document cannot be updated the window stays and
    /// [`AppState::take_object_finish_refusal`] says why.
    pub fn object_finish(&mut self) {
        if !self.object_linked() {
            self.quit_ready = true;
            return;
        }
        if self.plot_macro_open {
            self.cancel_plot_settings();
        }
        self.unsaved_pending = None;
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        let wait = edit.window_passed && edit.typing && !edit.finish_wait.is_zero();
        edit.finish = Some(FinishAsked {
            kind: AskKind::Finish,
            since: Instant::now(),
            window_to_commit: wait,
        });
        if wait {
            self.wake_server();
        } else {
            self.object_finish_go();
        }
    }

    /// "Send what is not sent now, and stay open", asked by the caller (#579:
    /// Word saves the document and the COM server needs the application's
    /// changes inside `IPersistStorage::Save`). Like `finish` it commits a graph
    /// text being typed (waiting for the window up to the same delay), then
    /// sends one update if there is unsent work; unlike it, the window stays,
    /// nothing is closed, a Properties dialog not validated with OK is not
    /// cancelled, and a refusal says its usual message with no `finished.txt`.
    /// It can repeat. Whatever the outcome, the transport is told when no new
    /// update is coming ([`LinkEnds::flush_over`]).
    pub fn object_flush(&mut self) {
        if !self.object_linked() {
            self.note_flush_over();
            return;
        }
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        if edit
            .finish
            .as_ref()
            .is_some_and(|ask| ask.kind == AskKind::Finish)
        {
            // A `finish` is already sending everything.
            return;
        }
        let wait = edit.window_passed && edit.typing && !edit.finish_wait.is_zero();
        edit.finish = Some(FinishAsked {
            kind: AskKind::Flush,
            since: Instant::now(),
            window_to_commit: wait,
        });
        if wait {
            self.wake_server();
        } else {
            self.object_finish_go();
        }
    }

    fn note_flush_over(&mut self) {
        if let Some(edit) = &mut self.object_edit {
            edit.flush_over = true;
        }
    }

    /// The work of a `flush` once the typed text is committed.
    fn object_flush_go(&mut self) {
        self.refresh();
        self.commit_open_entries();
        let busy = self.object_edit.as_ref().is_some_and(|edit| {
            edit.in_flight.is_some() || edit.outgoing.is_some() || edit.send_deferred
        });
        if !busy && self.has_unsaved_work(false) {
            // A refusal ends the flush inside `object_refused`.
            self.object_save();
        }
        let sending = self
            .object_edit
            .as_ref()
            .is_some_and(|edit| edit.outgoing.is_some() || edit.send_deferred);
        if let Some(edit) = &mut self.object_edit {
            if edit
                .finish
                .as_ref()
                .is_some_and(|ask| ask.kind == AskKind::Flush)
            {
                edit.finish = None;
            }
            if !sending {
                // Nothing new is coming: an update already on its way, nothing to
                // send, or a refusal.
                edit.flush_over = true;
            }
        }
    }

    /// True once: a `finish` waits for the window to commit what is typed on
    /// the graph. The window commits it, then calls
    /// [`AppState::object_finish_go`].
    pub fn take_object_finish_request(&mut self) -> bool {
        self.object_edit
            .as_mut()
            .and_then(|edit| edit.finish.as_mut())
            .is_some_and(|finish| std::mem::take(&mut finish.window_to_commit))
    }

    /// The typed text is committed (or there is none): the `finish` goes on,
    /// the changes are sent and the window closes once the caller accepted.
    pub fn object_finish_go(&mut self) {
        if let Some(finish) = self
            .object_edit
            .as_mut()
            .and_then(|edit| edit.finish.as_mut())
        {
            finish.window_to_commit = false;
        }
        let flush = self
            .object_edit
            .as_ref()
            .and_then(|edit| edit.finish.as_ref())
            .is_some_and(|ask| ask.kind == AskKind::Flush);
        if flush {
            self.object_flush_go();
        } else {
            self.object_close(false);
        }
    }

    /// Published by a window at each pass: is a graph text being typed? With nothing typed,
    /// `finish` has nothing to wait for and goes on at once (a covered window gets no pass).
    pub fn set_object_typing(&mut self, typing: bool) {
        if let Some(edit) = &mut self.object_edit {
            edit.typing = typing;
        }
    }

    /// The quit that follows a `finish` of the caller is ready (same conditions as
    /// [`AppState::take_quit_ready`]): the server thread ends the process by itself, because a
    /// window covered by the caller's gets no pass to do it.
    pub fn take_finish_quit_ready(&mut self) -> bool {
        let finishing = self.object_edit.as_ref().is_some_and(|edit| {
            edit.finish
                .as_ref()
                .is_some_and(|ask| ask.kind == AskKind::Finish)
        });
        finishing && self.take_quit_ready()
    }

    /// A window drew a frame: the typed text on its graph can be committed.
    pub fn note_object_window_pass(&mut self) {
        if let Some(edit) = &mut self.object_edit {
            edit.window_passed = true;
        }
    }

    /// The wait of `finish` for the window (tests).
    pub fn set_object_finish_wait(&mut self, wait: Duration) {
        if let Some(edit) = &mut self.object_edit {
            edit.finish_wait = wait;
        }
    }

    /// Does a `finish` wait for the window? The server keeps looking.
    pub(super) fn object_finish_waiting(&self) -> bool {
        self.object_edit
            .as_ref()
            .and_then(|edit| edit.finish.as_ref())
            .is_some_and(|finish| finish.window_to_commit)
    }

    /// Why the `finish` of the caller was not carried out (the graph was deleted,
    /// the update is over the cap or has no picture, the caller refused it):
    /// taken once. The window stays open; the caller should stop waiting. A
    /// transport on the [`ObjectWire`] channels gets it from the server tick.
    pub fn take_object_finish_refusal(&mut self) -> Option<String> {
        self.object_edit.as_mut()?.refusal.take()
    }

    /// "Come to the front", asked by the caller.
    pub fn object_raise(&mut self, token: Option<String>) {
        if let Some(edit) = &mut self.object_edit {
            edit.raise = Some(token);
        }
    }

    /// The channels of a transport thread, drained, and the update waiting
    /// handed over. Cheap; called by the server tick. True if something moved.
    pub fn poll_object_link(&mut self) -> bool {
        let mut moved = false;
        loop {
            let event = match self
                .object_edit
                .as_ref()
                .and_then(|edit| edit.wire.as_ref())
            {
                Some(wire) => wire.events.try_recv().ok(),
                None => None,
            };
            let Some(event) = event else { break };
            moved = true;
            match event {
                CallerEvent::Delivered(n) => self.object_delivered(n),
                CallerEvent::Failed(n, failure) => self.object_failed(n, failure),
                CallerEvent::Gone => self.object_caller_gone(),
                CallerEvent::Finish => self.object_finish(),
                CallerEvent::Flush => self.object_flush(),
                CallerEvent::Raise(token) => self.object_raise(token),
            }
        }
        // A `finish` whose window did not come in time goes on with what is known.
        let expired = self
            .object_edit
            .as_ref()
            .and_then(|edit| edit.finish.as_ref().map(|finish| (edit, finish)))
            .is_some_and(|(edit, finish)| {
                finish.window_to_commit && finish.since.elapsed() >= edit.finish_wait
            });
        if expired {
            moved = true;
            self.object_finish_go();
        }
        self.release_deferred_send();
        let wired = self
            .object_edit
            .as_ref()
            .is_some_and(|edit| edit.wire.is_some());
        if wired {
            let refusal = self.take_object_finish_refusal();
            if let (Some(cause), Some(wire)) = (
                refusal,
                self.object_edit
                    .as_ref()
                    .and_then(|edit| edit.wire.as_ref()),
            ) {
                moved = true;
                let _ = wire.refusals.send(cause);
            }
            let over = self
                .object_edit
                .as_mut()
                .is_some_and(|edit| std::mem::take(&mut edit.flush_over));
            if over {
                moved = true;
                if let Some(wire) = self
                    .object_edit
                    .as_ref()
                    .and_then(|edit| edit.wire.as_ref())
                {
                    let _ = wire.flush_over.send(());
                }
            }
            let unsent = self.object_linked() && self.has_unsaved_work(false);
            if let Some(edit) = &self.object_edit {
                let typing = edit.typing;
                if let Some(wire) = &edit.wire {
                    wire.pending
                        .store(self.object_linked() && (unsent || typing), Ordering::SeqCst);
                }
            }
            if let Some(update) = self.take_object_update() {
                moved = true;
                let sent = self
                    .object_edit
                    .as_ref()
                    .and_then(|edit| edit.wire.as_ref())
                    .is_some_and(|wire| wire.updates.send(update).is_ok());
                if !sent {
                    // The transport thread is gone: nobody will answer.
                    self.object_caller_gone();
                }
            }
        }
        moved
    }

    /// Save, while the document listens: updates it at once, with no
    /// question. `true` when the update was prepared (the answer comes later).
    pub(super) fn object_save(&mut self) -> bool {
        self.refresh();
        let Some(edit) = &self.object_edit else {
            return false;
        };
        if edit.in_flight.is_some() || edit.outgoing.is_some() {
            // One at a time: the answer to the one in flight comes first.
            self.notice(tr!("status-object-sending"));
            return true;
        }
        if self.object_snapshot_behind() {
            // A long recalculation has not reached the snapshot: it would send an
            // old state. It goes by itself when the snapshot has caught up.
            if let Some(edit) = &mut self.object_edit {
                edit.send_deferred = true;
                edit.busy_since.get_or_insert_with(Instant::now);
            }
            self.notice(tr!("status-object-sending"));
            return true;
        }
        let graph = edit.graph;
        let tree = Arc::clone(&self.snapshot.tree);
        if !tree
            .node(graph)
            .is_some_and(|node| matches!(node.kind(), NodeKind::Graph { .. }))
        {
            self.object_refused(tr!("error-object-graph-deleted"));
            return false;
        }
        let envelope = match build_project(&tree, graph, self.graph_data_limit) {
            Ok(envelope) => envelope,
            Err(error) => {
                self.object_refused(errors::graph_payload::error_message(&error));
                return false;
            }
        };
        let (svg, png, size, emf) = match self.object_picture(&tree, graph) {
            Ok(picture) => picture,
            Err(message) => {
                self.object_refused(message);
                return false;
            }
        };
        let revision = (self.snapshot.revision, self.snapshot.geometry_revision);
        let Some(edit) = &mut self.object_edit else {
            return false;
        };
        let number = edit.next_number;
        edit.next_number += 1;
        edit.in_flight = Some((number, revision));
        edit.busy_since.get_or_insert_with(Instant::now);
        edit.outgoing = Some(ObjectUpdate {
            number,
            envelope,
            png,
            svg,
            size,
            emf,
        });
        self.notice(tr!("status-object-sending"));
        self.wake_server();
        true
    }

    /// The picture of `graph` as the window shows it: plain SVG, PNG at about
    /// 300 dpi, and the size in points.
    fn object_picture(
        &self,
        tree: &Arc<stokesforge_core::Tree>,
        graph: NodeId,
    ) -> Result<Picture, String> {
        use stokesforge_render_svg::{ExportFormat, FontChoice, SvgTextMeasurer, SvgTextMode};
        let mut spec = stokesforge_core::compose::current_plot_spec(tree, graph)
            .ok_or_else(|| tr!("error-object-graph-deleted"))?;
        if let Some(view) = self
            .object_edit
            .as_ref()
            .and_then(|edit| edit.framing.as_ref())
        {
            view.apply(&mut spec);
        }
        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(tree, &spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(tree, spec);
        let measurer = SvgTextMeasurer::default();
        let choice = FontChoice::default();
        let size = stokesforge_render_svg::figure_size(spec, &measurer, &choice);
        let with_emf = self.object_edit.as_ref().is_some_and(|edit| edit.send_emf);
        let mut formats = vec![
            ExportFormat::Svg {
                text: SvgTextMode::Text,
            },
            ExportFormat::Png { scale: PNG_SCALE },
        ];
        if with_emf {
            formats.push(ExportFormat::Emf);
        }
        let results = stokesforge_render_svg::export_bytes_many_with_options(
            &plot,
            size,
            &measurer,
            &choice,
            &formats,
            &texts,
            super::OFFICE_EXPORT,
        )
        .map_err(|error| errors::export::error_message(&error))?;
        let mut results = results.into_iter();
        let mut next = || {
            results
                .next()
                .ok_or_else(|| tr!("error-object-no-picture"))?
                .map_err(|error| errors::export::error_message(&error))
        };
        let svg = next()?;
        let png = next()?;
        // The vector picture is a plus: one that cannot be made (too big) is
        // left out and the update goes with the SVG and the PNG.
        let emf = if with_emf {
            results.next().and_then(Result::ok)
        } else {
            None
        };
        Ok((svg, png, size, emf))
    }

    /// An update, or a close, that cannot go: the window stays, the cause is
    /// told, and the next close asks the usual question.
    fn object_refused(&mut self, message: String) {
        if let Some(edit) = &mut self.object_edit {
            edit.busy_since = None;
        }
        self.end_pending_asks(&message);
        self.fail(message);
    }

    /// The close that waited and the `finish` or `flush` of the caller end
    /// without an update: the window stays, the next close asks the usual
    /// question, and the caller is told not to wait.
    fn end_pending_asks(&mut self, message: &str) {
        if self.after_save.take().is_some() {
            if let Some(edit) = &mut self.object_edit {
                edit.close_failed = true;
            }
        }
        if let Some(edit) = &mut self.object_edit {
            match edit.finish.take().map(|ask| ask.kind) {
                // The caller asked to finish and cannot be served: it must not wait.
                Some(AskKind::Finish) => edit.refusal = Some(message.to_owned()),
                // A flush refused: over, the usual message, no `finished.txt`.
                Some(AskKind::Flush) => edit.flush_over = true,
                None => {}
            }
        }
    }

    /// An update is being sent: prepared, in flight, or deferred until a long
    /// recalculation ends (#628). The status bar shows it as work in progress,
    /// with the second text once the user asked to close.
    pub fn object_send_work(&self) -> Option<ObjectSendWork> {
        let edit = self.object_edit.as_ref()?;
        if edit.in_flight.is_none() && edit.outgoing.is_none() && !edit.send_deferred {
            return None;
        }
        Some(ObjectSendWork {
            elapsed: edit
                .busy_since
                .map_or(Duration::ZERO, |since| since.elapsed()),
            closing: self.after_save.is_some(),
        })
    }

    /// Makes the update being sent `by` older, so a test sees the work that
    /// shows after 0.5 s without waiting for it.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn age_object_send_for_tests(&mut self, by: Duration) {
        if let Some(edit) = &mut self.object_edit {
            edit.busy_since = edit.busy_since.and_then(|since| since.checked_sub(by));
        }
    }

    /// Stop (S-P2, #628): the user stops waiting for the update in flight. The
    /// transport withdraws it as a timeout does (a late `ok` still counts), the
    /// close that waited is cancelled, the work stays unsaved and the window
    /// stays; the next close asks the usual question.
    pub fn stop_object_send(&mut self) {
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        if edit.in_flight.is_none() && edit.outgoing.is_none() && !edit.send_deferred {
            return;
        }
        edit.outgoing = None;
        edit.send_deferred = false;
        edit.busy_since = None;
        if let Some((number, revision)) = edit.in_flight.take() {
            edit.unanswered.push((number, revision));
            edit.unanswered
                .drain(..edit.unanswered.len().saturating_sub(8));
            if let Some(wire) = &edit.wire {
                let _ = wire.withdrawals.send(number);
            }
        }
        // The close that waited is cancelled like a refused one: the next close
        // asks the usual question; a `finish` of the caller must not wait either.
        let message = tr!("status-object-send-stopped");
        self.end_pending_asks(&message);
        self.notice(message);
        self.wake_server();
    }

    /// The snapshot is behind the commands applied: a recalculation that the
    /// interface did not wait for still runs. Once it ended (done, stopped or
    /// failed) the snapshot is what it is: nothing is deferred any more.
    fn object_snapshot_behind(&self) -> bool {
        self.recalc_since.is_some() && self.snapshot.revision < self.applied_revision
    }

    /// Sends the update Save asked for while the snapshot was behind, once it has
    /// caught up (or the recalculation ended some other way). One update only.
    pub(super) fn release_deferred_send(&mut self) {
        let ready = self.object_edit.as_ref().is_some_and(|edit| {
            edit.send_deferred && edit.in_flight.is_none() && edit.outgoing.is_none()
        });
        if !ready {
            return;
        }
        self.refresh();
        if self.object_snapshot_behind() {
            return;
        }
        if let Some(edit) = &mut self.object_edit {
            edit.send_deferred = false;
        }
        self.object_save();
    }

    /// Closing the window while the document listens (cross, Ctrl+Q, Quit): what
    /// is not sent is sent, with no question, and the window closes once the
    /// caller accepted. Nothing changed: nothing sent.
    pub(super) fn object_close(&mut self, pending_edits: bool) {
        self.refresh();
        self.commit_open_entries();
        let waiting = self
            .object_edit
            .as_ref()
            .is_some_and(|edit| edit.in_flight.is_some() || edit.send_deferred);
        if waiting {
            self.after_save = Some(UnsavedGesture::Quit);
        } else if self.has_unsaved_work(pending_edits) {
            self.after_save = Some(UnsavedGesture::Quit);
            self.object_save();
        } else {
            self.perform_unsaved(UnsavedGesture::Quit);
        }
    }

    /// Does a close go through [`AppState::object_close`]? Not after a failed
    /// send: that close asks the usual question.
    pub(super) fn object_close_applies(&self) -> bool {
        self.object_edit
            .as_ref()
            .is_some_and(|edit| !edit.gone && !edit.close_failed)
    }

    /// Save As while the document listens: a `.stf` copy; the link stays, the
    /// copy does not become the path of the project and what was not sent stays
    /// unsent.
    pub(super) fn object_save_copy(&mut self, path: &str) {
        self.commit_open_entries();
        match self.handle.save(Path::new(path)) {
            Ok(()) => self.notice(tr!("status-saved", path = path)),
            Err(error) => {
                self.alert = Some(super::Alert {
                    kind: super::AlertKind::SaveFailed,
                    message: errors::session::error_message(&error),
                });
            }
        }
    }

    /// The reason New Project and Open are greyed, `None` when they are not.
    pub fn replace_project_blocked(&self) -> Option<String> {
        self.object_linked()
            .then(|| tr!("disabled-object-edit-replace"))
    }

    /// The title of the window while the document listens: the graph in the
    /// document, with the mark of unsaved work.
    pub(super) fn object_window_title(&self) -> Option<String> {
        let edit = self.object_edit.as_ref().filter(|edit| !edit.gone)?;
        let name = self
            .snapshot
            .tree
            .node(edit.graph)
            .map_or_else(String::new, |node| node.name().to_string());
        let unsaved = self.has_unsaved_work(false);
        Some(match (&edit.document, unsaved) {
            (Some(document), false) => tr!(
                "window-title-object",
                name = name,
                document = document.as_str()
            ),
            (Some(document), true) => tr!(
                "window-title-object-unsaved",
                name = name,
                document = document.as_str()
            ),
            (None, false) => tr!("window-title-object-nameless", name = name),
            (None, true) => tr!("window-title-object-nameless-unsaved", name = name),
        })
    }
}

/// The envelope of `graph` of `tree`, as Copy Graph with Data would carry it:
/// what an "edit this object" window opens, for the tests of the application.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn object_for_tests(tree: &Arc<stokesforge_core::Tree>, graph: NodeId) -> Vec<u8> {
    let spec = stokesforge_core::compose::current_plot_spec(tree, graph).unwrap_or_default();
    stokesforge_persistence::graph_payload::build_graph(tree, graph, &spec, 1 << 26)
        .unwrap_or_default()
}
