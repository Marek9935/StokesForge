//! Opening a graph from an Office document (#578): File ▸ Open, or a drop, of a
//! `.docx`, `.pptx`, `.odt` or `.odp` that holds StokesForge objects (#610) or
//! pictures with data (#576).
//!
//! The document is scanned once, by content
//! ([`stokesforge_persistence::office_document::scan`]), and each graph found is
//! decoded once: the row keeps the project, which opening takes as it is (a
//! payload can weigh tens of MiB). No graph is the "not opened" alert, before
//! anything about unsaved work is asked; a single graph opens directly; several
//! open the list window (`app/document_graphs.rs`), whose rows carry a
//! thumbnail drawn from their data. The document is never written: the graph
//! opens as a new untitled project and Save asks where.
//!
//! A zip with another extension (`.xlsx`, `.ods`, `.odg`) that holds graphs
//! opens the same way when dropped: the scan is by content, and nothing guards
//! it (not developed on purpose, "if it works fine"). Without graphs it stays
//! what it is: data to import. File ▸ Open does not offer those extensions.

use std::path::{Path, PathBuf};

use stokesforge_core::{NodeId, Project};
use stokesforge_persistence::graph_payload::decode_document;
use stokesforge_persistence::office_document::scan;
use stokesforge_persistence::LoadReport;

use super::{discarded_calculations_text, Alert, AlertKind, AppState, UnsavedGesture};
use crate::errors;
use crate::tr;

/// Thumbnail box of a row, in points; the PNG has twice the pixels.
const THUMB_WIDTH: u32 = 96;
const THUMB_HEIGHT: u32 = 64;

/// Is `path` a document opened by its extension?
pub fn is_document_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["docx", "pptx", "odt", "odp"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// What one row of the document holds.
enum Content {
    /// A graph that decoded.
    Readable {
        /// Taken by the opening; decoded once, at the scan.
        project: Project,
        report: LoadReport,
        /// The graph the payload marks (or the first), whose window shows.
        graph: Option<NodeId>,
        /// The name of that graph, or of the project when it holds none.
        name: String,
        /// PNG of the graph, computed when the list opens.
        thumbnail: Option<Vec<u8>>,
    },
    /// A graph of ours that cannot be read.
    Damaged {
        /// Why, in a sentence (the greying reason).
        reason: String,
        /// The same cause as the "not opened" alert names it.
        alert: String,
    },
}

struct DocumentRow {
    copies: usize,
    slide: Option<u32>,
    content: Content,
}

impl DocumentRow {
    fn readable(&self) -> bool {
        matches!(self.content, Content::Readable { .. })
    }
}

/// The scan of a document, decoded.
struct Rows {
    rows: Vec<DocumentRow>,
    /// How many parts of the document could not be read at all.
    unreadable: usize,
}

/// The graphs of an open document, shown or waiting for the answer to the
/// unsaved-work question.
struct DocumentGraphs {
    path: PathBuf,
    rows: Vec<DocumentRow>,
    selected: Option<usize>,
    /// `false` for a single graph, which opens without a window.
    visible: bool,
    /// Tells two openings of the same document apart (the thumbnails the
    /// application holds are keyed by it).
    serial: u64,
}

/// What the state holds about documents (one field of [`AppState`]).
#[derive(Default)]
pub(super) struct Documents {
    window: Option<DocumentGraphs>,
    /// The scan a drop made of a zip with another extension, kept for the
    /// opening that follows it at once.
    scanned: Option<(PathBuf, Rows)>,
    serial: u64,
}

/// One row, as the window paints it.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentRowView<'a> {
    /// The name of the graph (a fixed sentence for a damaged one).
    pub name: &'a str,
    /// The slide of a presentation.
    pub slide: Option<u32>,
    /// How many identical copies the document holds.
    pub copies: usize,
    /// PNG of the graph.
    pub thumbnail: Option<&'a [u8]>,
    /// Why the row cannot be chosen; `None` when it can.
    pub unreadable: Option<&'a str>,
}

/// What the list window paints.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentGraphsView<'a> {
    /// The document, as the user named it.
    pub file_name: String,
    /// Changes at each opening.
    pub serial: u64,
    pub selected: Option<usize>,
    pub rows: Vec<DocumentRowView<'a>>,
}

impl AppState {
    /// Is the list of the graphs of a document showing?
    pub fn document_graphs_open(&self) -> bool {
        self.documents
            .window
            .as_ref()
            .is_some_and(|window| window.visible)
    }

    /// The list of the graphs of the document, while it shows.
    pub fn document_graphs(&self) -> Option<DocumentGraphsView<'_>> {
        let window = self.documents.window.as_ref().filter(|w| w.visible)?;
        let rows = window
            .rows
            .iter()
            .map(|row| match &row.content {
                Content::Readable {
                    name, thumbnail, ..
                } => DocumentRowView {
                    name,
                    slide: row.slide,
                    copies: row.copies,
                    thumbnail: thumbnail.as_deref(),
                    unreadable: None,
                },
                Content::Damaged { reason, .. } => DocumentRowView {
                    name: "",
                    slide: row.slide,
                    copies: row.copies,
                    thumbnail: None,
                    unreadable: Some(reason),
                },
            })
            .collect();
        Some(DocumentGraphsView {
            file_name: file_name(&window.path),
            serial: window.serial,
            selected: window.selected,
            rows,
        })
    }

    /// Is `path` opened as a document: by its extension, or a zip a drop just
    /// found graphs in?
    pub(super) fn is_document_file(&self, path: &Path) -> bool {
        is_document_path(path)
            || self
                .documents
                .scanned
                .as_ref()
                .is_some_and(|(scanned, _)| scanned == path)
    }

    /// File ▸ Open of a document: scans it, then says why nothing opens, opens
    /// its only graph (after the unsaved-work question), or shows the list. The
    /// project is not touched before the answer.
    pub(super) fn open_document_file(&mut self, path: &Path, pending_edits: bool) {
        self.documents.window = None;
        let Rows {
            mut rows,
            unreadable,
        } = match self.document_rows(path) {
            Ok(found) => found,
            Err(message) => {
                self.open_failed(message);
                return;
            }
        };
        match rows.len() {
            0 => {
                let mut message = tr!("error-document-no-graph", path = path.display().to_string());
                if unreadable > 0 {
                    message.push(' ');
                    message.push_str(&tr!(
                        "error-document-unreadable-parts",
                        count = i64::try_from(unreadable).unwrap_or(i64::MAX)
                    ));
                }
                self.open_failed(message);
            }
            1 => {
                if let Content::Damaged { alert, .. } = &rows[0].content {
                    let message = alert.clone();
                    self.open_failed(message);
                    return;
                }
                self.documents.window = Some(self.window_of(path, rows, false));
                self.request_unsaved(UnsavedGesture::OpenDocumentGraph, pending_edits);
            }
            _ => {
                for row in &mut rows {
                    self.draw_thumbnail(row);
                }
                self.documents.window = Some(self.window_of(path, rows, true));
            }
        }
    }

    fn window_of(&mut self, path: &Path, rows: Vec<DocumentRow>, visible: bool) -> DocumentGraphs {
        self.documents.serial += 1;
        DocumentGraphs {
            path: path.to_path_buf(),
            selected: rows.iter().position(DocumentRow::readable),
            rows,
            visible,
            serial: self.documents.serial,
        }
    }

    fn open_failed(&mut self, message: String) {
        self.alert = Some(Alert {
            kind: AlertKind::OpenFailed,
            message,
        });
    }

    /// The rows of `path`: those a drop already scanned, else scanned now.
    fn document_rows(&mut self, path: &Path) -> Result<Rows, String> {
        if let Some((scanned, rows)) = self.documents.scanned.take() {
            if scanned == path {
                return Ok(rows);
            }
        }
        let bytes = self.read_capped(path)?;
        self.scan_rows(&bytes, path)
    }

    /// Scans `bytes` and decodes each graph, once.
    fn scan_rows(&self, bytes: &[u8], path: &Path) -> Result<Rows, String> {
        let found =
            scan(bytes).map_err(|error| errors::graph_payload::open_message(&error, path))?;
        let rows = found
            .found
            .into_iter()
            .map(|entry| {
                let content = match &entry.payload {
                    Ok(payload) => match decode_document(payload, path) {
                        Ok((project, report, graph)) => {
                            let named = graph
                                .and_then(|id| project.tree().node(id))
                                .map_or_else(|| project.name(), |node| node.name())
                                .to_owned();
                            Content::Readable {
                                project,
                                report,
                                graph,
                                name: named,
                                thumbnail: None,
                            }
                        }
                        Err(error) => {
                            // The row says its own entry, the alert the document.
                            let alert = errors::graph_payload::open_message(&error, path);
                            let reason = decode_document(payload, Path::new(&entry.entry))
                                .err()
                                .unwrap_or(error);
                            Content::Damaged {
                                reason: errors::graph_payload::error_message(&reason),
                                alert,
                            }
                        }
                    },
                    Err(error) => Content::Damaged {
                        reason: errors::graph_payload::error_message(error),
                        alert: errors::graph_payload::open_message(error, path),
                    },
                };
                DocumentRow {
                    copies: entry.copies,
                    slide: entry.slide,
                    content,
                }
            })
            .collect();
        Ok(Rows {
            rows,
            unreadable: found.unreadable.len(),
        })
    }

    /// Draws the thumbnail of a readable row: the graph on its own data, at a
    /// small size (twice the pixels). A graph that cannot be drawn has none.
    fn draw_thumbnail(&self, row: &mut DocumentRow) {
        let Content::Readable {
            project,
            graph: Some(graph),
            thumbnail,
            ..
        } = &mut row.content
        else {
            return;
        };
        *thumbnail = self.thumbnail_png(project, *graph);
    }

    fn thumbnail_png(&self, project: &Project, graph: NodeId) -> Option<Vec<u8>> {
        use stokesforge_render_svg::{ExportFormat, FontChoice, SvgTextMeasurer};
        let tree = project.tree();
        let spec = stokesforge_core::compose::current_plot_spec(tree, graph)?;
        let texts = self.figure_texts();
        let spec = &*stokesforge_render::bind_spec(tree, &spec, &texts);
        let plot = stokesforge_core::resolve::resolve_spec(tree, spec);
        let measurer = SvgTextMeasurer::default();
        let choice = FontChoice::default();
        let (width, height) = stokesforge_render_svg::figure_size(spec, &measurer, &choice);
        let fit = |box_side: u32, side: u32| f64::from(2 * box_side) / f64::from(side.max(1));
        let scale = fit(THUMB_WIDTH, width).min(fit(THUMB_HEIGHT, height)) as f32;
        let formats = [ExportFormat::Png { scale }];
        stokesforge_render_svg::export_bytes_many_with_texts(
            &plot,
            (width, height),
            &measurer,
            &choice,
            &formats,
            &texts,
        )
        .ok()?
        .into_iter()
        .next()?
        .ok()
    }

    /// See [`super::Action::SelectDocumentGraph`]: a damaged row cannot be
    /// chosen.
    pub(super) fn select_document_graph(&mut self, index: usize) {
        if let Some(window) = &mut self.documents.window {
            if window.rows.get(index).is_some_and(DocumentRow::readable) {
                window.selected = Some(index);
            }
        }
    }

    /// See [`super::Action::OpenDocumentGraph`]: the same unsaved-work
    /// question as File ▸ Open.
    pub(super) fn request_open_document_graph(&mut self, index: usize) {
        self.select_document_graph(index);
        let chosen = self
            .documents
            .window
            .as_ref()
            .is_some_and(|window| window.selected == Some(index));
        if chosen {
            self.request_unsaved(UnsavedGesture::OpenDocumentGraph, false);
        }
    }

    /// See [`super::Action::CloseDocumentGraphs`].
    pub(super) fn close_document_graphs(&mut self) {
        self.documents.window = None;
    }

    /// The question about unsaved work was answered "Cancel": the list stays
    /// for another choice, a graph that waited without a window is forgotten.
    pub(super) fn document_open_cancelled(&mut self) {
        if self.documents.window.as_ref().is_some_and(|w| !w.visible) {
            self.documents.window = None;
        }
    }

    /// Opens the chosen graph as a new untitled project: Save asks where, and
    /// never writes over the document. A failure leaves the current project.
    pub(super) fn open_document_graph(&mut self) {
        let Some(window) = self.documents.window.take() else {
            return;
        };
        let DocumentGraphs {
            path,
            mut rows,
            selected,
            ..
        } = window;
        let Some(index) = selected.filter(|index| *index < rows.len()) else {
            return;
        };
        let row = rows.swap_remove(index);
        let Content::Readable {
            project,
            report,
            graph,
            name,
            ..
        } = row.content
        else {
            return;
        };
        match self
            .handle
            .load_decoded(project, Some(self.load_normaliser().0))
        {
            Ok(_) => {
                self.start_untitled_project();
                let path = path.display().to_string();
                self.notice(match row.slide {
                    Some(slide) => tr!(
                        "status-document-opened-slide",
                        name = name,
                        slide = i64::from(slide),
                        path = path
                    ),
                    None => tr!("status-document-opened", name = name, path = path),
                });
                if let Some(text) = discarded_calculations_text(&report) {
                    self.warn(text);
                }
                self.opened_figure_graph = graph;
            }
            Err(error) => self.open_failed(errors::session::error_message(&error)),
        }
    }

    /// Takes the documents out of a drop: a `.docx`, `.pptx`, `.odt` or
    /// `.odp`, or another zip that holds graphs. Such a document opens like
    /// File ▸ Open, so it must come alone and with nothing in the way; `false`
    /// when the drop is entirely dealt with here. A zip without graphs stays
    /// data to import.
    pub(super) fn drop_document(&mut self, paths: &[PathBuf]) -> bool {
        let Some(document) = paths.iter().find(|path| self.holds_graphs(path)) else {
            return true;
        };
        let document = document.clone();
        if paths.len() > 1 {
            self.documents.scanned = None;
            self.fail(tr!("error-document-drop-several"));
        } else if !self.can_new_project()
            || self.import_state.is_some()
            || self.origin_import_open()
            || self.analysis.is_some()
            || self.blocking_dialog()
            || self.documents.window.is_some()
        {
            self.documents.scanned = None;
            self.fail(tr!("error-document-drop-busy"));
        } else {
            self.figure_to_open = Some(document);
        }
        false
    }

    /// Does the dropped file open as a document? Its extension says so; a zip
    /// with another extension only when it holds graphs (scanned here, once,
    /// and kept for the opening).
    fn holds_graphs(&mut self, path: &Path) -> bool {
        if is_document_path(path) {
            return true;
        }
        let Ok(bytes) = self.read_capped(path) else {
            return false;
        };
        if !bytes.starts_with(b"PK\x03\x04") {
            return false;
        }
        match self.scan_rows(&bytes, path) {
            Ok(found) if !found.rows.is_empty() => {
                self.documents.scanned = Some((path.to_path_buf(), found));
                true
            }
            _ => false,
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
