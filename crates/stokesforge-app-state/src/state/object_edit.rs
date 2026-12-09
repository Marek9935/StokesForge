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
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

use stokesforge_core::node::NodeKind;
use stokesforge_core::NodeId;
use stokesforge_persistence::graph_payload::{build_project, decode_document, GraphPayloadError};
use stokesforge_persistence::ole_object;
use stokesforge_plot::PlotSpec;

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
    /// Come to the front.
    Raise,
}

/// The application's end of the channels of a transport thread.
pub struct ObjectWire {
    events: mpsc::Receiver<CallerEvent>,
    updates: mpsc::Sender<ObjectUpdate>,
    accepted: Arc<AtomicU32>,
}

/// The transport thread's end.
pub struct LinkEnds {
    /// To send what the caller says.
    pub events: mpsc::Sender<CallerEvent>,
    /// The updates to hand over.
    pub updates: mpsc::Receiver<ObjectUpdate>,
    /// How many updates were accepted so far (read at the end for the exit
    /// code).
    pub accepted: Arc<AtomicU32>,
}

/// The two ends of the channels between the application and a transport.
pub fn object_wire() -> (ObjectWire, LinkEnds) {
    let (event_sender, events) = mpsc::channel();
    let (updates_sender, updates) = mpsc::channel();
    let accepted = Arc::new(AtomicU32::new(0));
    (
        ObjectWire {
            events,
            updates: updates_sender,
            accepted: Arc::clone(&accepted),
        },
        LinkEnds {
            events: event_sender,
            updates,
            accepted,
        },
    )
}

/// The plain SVG, the PNG and the size in points of a figure.
type Picture = (Vec<u8>, Vec<u8>, (u32, u32));

/// The state of the mode, in [`AppState`].
pub(super) struct ObjectEdit {
    document: Option<String>,
    /// The graph the document shows; its picture is the one sent back.
    graph: NodeId,
    next_number: u32,
    /// The original graph as the window shows it (zoom, pan), published by the
    /// application each frame.
    framing: Option<PlotSpec>,
    /// Prepared, not yet taken.
    outgoing: Option<ObjectUpdate>,
    /// Sent, not answered: number and the revision it covers.
    in_flight: Option<(u32, (u64, u64))>,
    /// Updates that failed, kept so that a late `delivered` counts.
    unanswered: Vec<(u32, (u64, u64))>,
    accepted: u32,
    gone: bool,
    /// A close could not send: the next one asks the usual question.
    close_failed: bool,
    raise: bool,
    /// The message of the last event, for the windows.
    wire: Option<ObjectWire>,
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
        self.opened_figure_graph = Some(graph);
        self.object_edit = Some(ObjectEdit {
            document,
            graph,
            next_number: 1,
            framing: None,
            outgoing: None,
            in_flight: None,
            unanswered: Vec::new(),
            accepted: 0,
            gone: false,
            close_failed: false,
            raise: false,
            wire: None,
        });
        if let Some(text) = super::discarded_calculations_text(&report) {
            self.warn(text);
        }
        Ok(())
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

    /// The original graph as the window shows it, to frame the picture sent
    /// back. Published by the application at each frame.
    pub fn set_object_framing(&mut self, spec: Option<PlotSpec>) {
        if let Some(edit) = &mut self.object_edit {
            edit.framing = spec;
        }
    }

    /// True once: the caller asked to come to the front.
    pub fn take_object_raise(&mut self) -> bool {
        self.object_edit
            .as_mut()
            .is_some_and(|edit| std::mem::take(&mut edit.raise))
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
            u64::from(edit.accepted) * 4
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
    /// unsaved, and the cause is told.
    pub fn object_failed(&mut self, number: u32, failure: UpdateFailure) {
        let Some(edit) = &mut self.object_edit else {
            return;
        };
        if let Some((n, revision)) = edit.in_flight {
            if n == number {
                edit.in_flight = None;
                edit.unanswered.push((n, revision));
                edit.unanswered
                    .drain(..edit.unanswered.len().saturating_sub(8));
            }
        }
        let message = match failure {
            UpdateFailure::NoAnswer => tr!("error-object-no-answer"),
            UpdateFailure::Refused(cause) => tr!("error-object-refused", cause = cause),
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
        edit.unanswered.clear();
        edit.close_failed = false;
        self.after_save = None;
        self.warn(tr!("status-object-gone"));
    }

    /// "Send and close", asked by the caller: the same as closing the window.
    pub fn object_finish(&mut self) {
        if self.object_linked() {
            self.object_close(false);
        } else {
            self.quit_ready = true;
        }
    }

    /// "Come to the front", asked by the caller.
    pub fn object_raise(&mut self) {
        if let Some(edit) = &mut self.object_edit {
            edit.raise = true;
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
                CallerEvent::Raise => self.object_raise(),
            }
        }
        let wired = self
            .object_edit
            .as_ref()
            .is_some_and(|edit| edit.wire.is_some());
        if wired {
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
        let (svg, png, size) = match self.object_picture(&tree, graph) {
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
        edit.outgoing = Some(ObjectUpdate {
            number,
            envelope,
            png,
            svg,
            size,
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
        let framing = self
            .object_edit
            .as_ref()
            .and_then(|edit| edit.framing.clone());
        let spec = framing
            .or_else(|| stokesforge_core::compose::current_plot_spec(tree, graph))
            .ok_or_else(|| tr!("error-object-graph-deleted"))?;
        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(tree, &spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(tree, spec);
        let measurer = SvgTextMeasurer::default();
        let choice = FontChoice::default();
        let size = stokesforge_render_svg::figure_size(spec, &measurer, &choice);
        let formats = [
            ExportFormat::Svg {
                text: SvgTextMode::Text,
            },
            ExportFormat::Png { scale: PNG_SCALE },
        ];
        let results = stokesforge_render_svg::export_bytes_many_with_texts(
            &plot, size, &measurer, &choice, &formats, &texts,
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
        Ok((svg, png, size))
    }

    /// An update, or a close, that cannot go: the window stays, the cause is
    /// told, and the next close asks the usual question.
    fn object_refused(&mut self, message: String) {
        if self.after_save.take().is_some() {
            if let Some(edit) = &mut self.object_edit {
                edit.close_failed = true;
            }
        }
        self.fail(message);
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
            .is_some_and(|edit| edit.in_flight.is_some());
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
