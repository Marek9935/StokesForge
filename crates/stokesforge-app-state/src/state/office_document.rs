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
//! Several rows can be ticked and opened together into **one** project
//! (#623): each ticked row keeps its own books and graphs; a name already
//! taken by an earlier row gets the copy suffix (`Graph1 copy 1`) and each
//! graph keeps plotting its own book. A row is copied with one
//! `insert_copies` call of its own, because the identifiers of two decoded
//! projects collide. The project themes and saved colours of the ticked rows
//! are merged: on a name clash the first row's entry wins and the later
//! duplicate is dropped without a word. Correction traces are not carried.
//!
//! A zip with another extension (`.xlsx`, `.ods`, `.odg`) that holds graphs
//! opens the same way when dropped: the scan is by content, and nothing guards
//! it (not developed on purpose, "if it works fine"). Without graphs it stays
//! what it is: data to import. File ▸ Open does not offer those extensions.

use std::path::{Path, PathBuf};

use stokesforge_core::{
    same_name_ignoring_case, CopyInsertion, NodeCopy, NodeId, NodeKind, Project,
};
use stokesforge_persistence::graph_payload::decode_document;
use stokesforge_persistence::office_document::scan;
use stokesforge_persistence::LoadReport;

use super::{
    copy_name_template, discarded_calculations_text, unique_copy_name, Alert, AlertKind, AppState,
    UnsavedGesture,
};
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
    /// The rows that are ticked (one flag per row; a damaged row never is).
    ticked: Vec<bool>,
    /// The row the keyboard acts on (Space), moved by ↑ and ↓.
    focus: Option<usize>,
    /// The end of a Shift range that stays put.
    anchor: Option<usize>,
    /// The rows the opening waits for the answer about unsaved work to take.
    pending: Vec<usize>,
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
    /// Is the row ticked?
    pub ticked: bool,
}

/// What the list window paints.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentGraphsView<'a> {
    /// The document, as the user named it.
    pub file_name: String,
    /// Changes at each opening.
    pub serial: u64,
    /// The row the keyboard acts on.
    pub focus: Option<usize>,
    /// How many rows are ticked (what Open opens).
    pub ticked: usize,
    /// Is there a row that can be ticked at all?
    pub any_readable: bool,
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
            .enumerate()
            .map(|(index, row)| match &row.content {
                Content::Readable {
                    name, thumbnail, ..
                } => DocumentRowView {
                    name,
                    slide: row.slide,
                    copies: row.copies,
                    thumbnail: thumbnail.as_deref(),
                    unreadable: None,
                    ticked: window.ticked[index],
                },
                Content::Damaged { reason, .. } => DocumentRowView {
                    name: "",
                    slide: row.slide,
                    copies: row.copies,
                    thumbnail: None,
                    unreadable: Some(reason),
                    ticked: window.ticked[index],
                },
            })
            .collect();
        Some(DocumentGraphsView {
            file_name: file_name(&window.path),
            serial: window.serial,
            focus: window.focus,
            ticked: window.ticked.iter().filter(|ticked| **ticked).count(),
            any_readable: window.rows.iter().any(DocumentRow::readable),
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
            ticked: vec![false; rows.len()],
            focus: rows.iter().position(DocumentRow::readable),
            anchor: None,
            pending: if visible { Vec::new() } else { vec![0] },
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

    /// See [`super::Action::SelectDocumentGraph`]: a plain click ticks that
    /// row alone. A damaged row cannot be chosen.
    pub(super) fn select_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.ticked.fill(false);
            window.ticked[index] = true;
            window.focus = Some(index);
            window.anchor = Some(index);
        }
    }

    /// See [`super::Action::ToggleDocumentGraph`]: Ctrl+click, the box, Space.
    pub(super) fn toggle_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.ticked[index] = !window.ticked[index];
            window.focus = Some(index);
            window.anchor = Some(index);
        }
    }

    /// See [`super::Action::SelectDocumentGraphRange`]: Shift+click ticks the
    /// readable rows between the anchor and `index`, and only those.
    pub(super) fn select_document_graph_range(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            let anchor = window.anchor.unwrap_or(index);
            let (low, high) = (anchor.min(index), anchor.max(index));
            for (at, ticked) in window.ticked.iter_mut().enumerate() {
                *ticked = (low..=high).contains(&at) && window.rows[at].readable();
            }
            window.focus = Some(index);
            window.anchor = Some(anchor);
        }
    }

    /// See [`super::Action::FocusDocumentGraph`]: ↑ and ↓ move the focus and
    /// tick nothing.
    pub(super) fn focus_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.focus = Some(index);
        }
    }

    /// See [`super::Action::CheckAllDocumentGraphs`]: every readable row, or
    /// none.
    pub(super) fn check_all_document_graphs(&mut self, ticked: bool) {
        if let Some(window) = &mut self.documents.window {
            for (at, flag) in window.ticked.iter_mut().enumerate() {
                *flag = ticked && window.rows[at].readable();
            }
        }
    }

    /// The window, when its row `index` exists and can be read.
    fn readable_window(&mut self, index: usize) -> Option<&mut DocumentGraphs> {
        self.documents
            .window
            .as_mut()
            .filter(|window| window.rows.get(index).is_some_and(DocumentRow::readable))
    }

    /// See [`super::Action::OpenDocumentGraphs`]: opens the ticked rows, behind
    /// the same unsaved-work question as File ▸ Open. Nothing ticked, nothing
    /// asked.
    pub(super) fn request_open_document_graphs(&mut self) {
        let Some(window) = &mut self.documents.window else {
            return;
        };
        window.pending = window
            .ticked
            .iter()
            .enumerate()
            .filter_map(|(index, ticked)| ticked.then_some(index))
            .collect();
        if !window.pending.is_empty() {
            self.request_unsaved(UnsavedGesture::OpenDocumentGraph, false);
        }
    }

    /// See [`super::Action::OpenDocumentGraph`]: that row alone, whatever the
    /// ticks (they stay as they are).
    pub(super) fn request_open_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.pending = vec![index];
            self.request_unsaved(UnsavedGesture::OpenDocumentGraph, false);
        }
    }

    /// See [`super::Action::CloseDocumentGraphs`].
    pub(super) fn close_document_graphs(&mut self) {
        self.documents.window = None;
    }

    /// The question about unsaved work was answered "Cancel": the list stays
    /// (ticks included) for another choice, a graph that waited without a
    /// window is forgotten.
    pub(super) fn document_open_cancelled(&mut self) {
        if self.documents.window.as_ref().is_some_and(|w| !w.visible) {
            self.documents.window = None;
        }
    }

    /// Opens the rows the gesture asked for as a new untitled project: Save
    /// asks where, and never writes over the document. One row opens as it is;
    /// several are merged into one project, in row order. A failure leaves the
    /// current project.
    pub(super) fn open_document_graph(&mut self) {
        let Some(window) = self.documents.window.take() else {
            return;
        };
        let DocumentGraphs {
            path,
            rows,
            pending,
            ..
        } = window;
        let mut rows: Vec<Option<DocumentRow>> = rows.into_iter().map(Some).collect();
        let mut chosen: Vec<Chosen> = pending
            .iter()
            .filter_map(|index| rows.get_mut(*index)?.take())
            .filter_map(|row| match row.content {
                Content::Readable {
                    project,
                    report,
                    graph,
                    name,
                    ..
                } => Some(Chosen {
                    project,
                    report,
                    graph,
                    name,
                    slide: row.slide,
                }),
                Content::Damaged { .. } => None,
            })
            .collect();
        let path = path.display().to_string();
        let (project, graphs, notice) = match chosen.len() {
            0 => return,
            1 => {
                let one = chosen.remove(0);
                let notice = match one.slide {
                    Some(slide) => tr!(
                        "status-document-opened-slide",
                        name = one.name,
                        slide = i64::from(slide),
                        path = path
                    ),
                    None => tr!("status-document-opened", name = one.name, path = path),
                };
                let graphs = one.graph.into_iter().collect();
                let warnings = vec![one.report];
                (Ok((one.project, warnings)), graphs, notice)
            }
            count => {
                let notice = tr!(
                    "status-document-opened-several",
                    count = i64::try_from(count).unwrap_or(i64::MAX),
                    path = path
                );
                match merge_rows(chosen) {
                    Ok((project, graphs, reports)) => (Ok((project, reports)), graphs, notice),
                    Err(message) => (Err(message), Vec::new(), notice),
                }
            }
        };
        let (project, reports) = match project {
            Ok(merged) => merged,
            Err(message) => return self.open_failed(message),
        };
        match self
            .handle
            .load_decoded(project, Some(self.load_normaliser().0))
        {
            Ok(_) => {
                self.start_untitled_project();
                self.notice(notice);
                for report in &reports {
                    if let Some(text) = discarded_calculations_text(report) {
                        self.warn(text);
                    }
                }
                self.opened_figure_graphs = graphs;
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

/// A ticked row, taken out of the list for the opening.
struct Chosen {
    project: Project,
    report: LoadReport,
    graph: Option<NodeId>,
    name: String,
    slide: Option<u32>,
}

/// Merges the projects of the ticked rows into one, in row order. Each row
/// goes in with one `insert_copies` call (the identifiers of two decoded
/// projects collide, so rows cannot share a call); a root that clashes with a
/// name already taken gets the copy suffix. Returns the project, the graph
/// each row marks (new identifiers) and the load reports.
fn merge_rows(chosen: Vec<Chosen>) -> Result<(Project, Vec<NodeId>, Vec<LoadReport>), String> {
    let model = |error: stokesforge_core::CoreError| errors::model::error_message(&error);
    let mut merged = Project::new(chosen[0].project.name()).map_err(model)?;
    let mut graphs = Vec::new();
    let mut reports = Vec::new();
    let mut themes: Vec<stokesforge_plot::GraphTheme> = Vec::new();
    let mut colors = stokesforge_plot::SavedColors::default();
    for row in chosen {
        let source = row.project.tree();
        let roots = source.children(source.root()).map_err(model)?.to_vec();
        let copies = NodeCopy::capture_all(source, &roots).map_err(model)?;
        let originals: Vec<String> = roots
            .iter()
            .map(|id| {
                source
                    .node(*id)
                    .map_or_else(String::new, |n| n.name().to_owned())
            })
            .collect();
        let mut taken: Vec<String> = merged
            .tree()
            .children(merged.root())
            .map_err(model)?
            .iter()
            .filter_map(|id| merged.tree().node(*id).map(|n| n.name().to_owned()))
            .collect();
        let mut items = Vec::new();
        for (at, copy) in copies.iter().enumerate() {
            let later = originals.iter().skip(at + 1);
            let name = unique_copy_name(&originals[at], &copy_name_template, |candidate| {
                !taken
                    .iter()
                    .map(String::as_str)
                    .chain(later.clone().map(String::as_str))
                    .any(|other| same_name_ignoring_case(other, candidate))
            });
            taken.push(name.clone());
            items.push(CopyInsertion {
                parent: merged.root(),
                copy: copy.clone(),
                name,
            });
        }
        let new_roots = merged.insert_copies(&items).map_err(model)?;
        // The copy is in prefix order, like the walk of the new root: the
        // rank of a node is the same on both sides.
        if let Some(graph) = row.graph {
            for (copy, new_root) in copies.iter().zip(&new_roots) {
                let Some(rank) = copy.nodes().iter().position(|node| node.id() == graph) else {
                    continue;
                };
                let walk = merged.tree().walk(*new_root).map_err(model)?;
                if let Some(new) = walk.get(rank).filter(|id| {
                    merged
                        .tree()
                        .node(**id)
                        .is_some_and(|n| matches!(n.kind(), NodeKind::Graph { .. }))
                }) {
                    graphs.push(*new);
                }
            }
        }
        for theme in row.project.tree().project_themes() {
            if !themes
                .iter()
                .any(|kept| same_name_ignoring_case(&kept.name, &theme.name))
            {
                themes.push(theme.clone());
            }
        }
        let saved = row.project.tree().saved_colors();
        for (kept, added) in [
            (&mut colors.curves, &saved.curves),
            (&mut colors.text, &saved.text),
            (&mut colors.backgrounds, &saved.backgrounds),
        ] {
            for color in added {
                if !kept.iter().any(|known| known.eq_ignore_ascii_case(color)) {
                    kept.push(color.clone());
                }
            }
        }
        for gradient in &saved.gradients {
            if !colors.gradients.contains(gradient) {
                colors.gradients.push(gradient.clone());
            }
        }
        reports.push(row.report);
    }
    merged
        .set_project_themes(stokesforge_plot::bounded_themes(themes))
        .map_err(model)?;
    merged.set_saved_colors(colors);
    Ok((merged, graphs, reports))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    //! The merge of several rows (#623) that needs no session.

    use super::*;
    use stokesforge_persistence::DiscardedCalculation;

    fn chosen(names: &[&str], report: LoadReport) -> Chosen {
        let mut project = Project::new("Source").unwrap();
        let root = project.root();
        for name in names {
            project.add_workbook(root, Some(name)).unwrap();
        }
        Chosen {
            project,
            report,
            graph: None,
            name: names.first().copied().unwrap_or_default().to_owned(),
            slide: None,
        }
    }

    fn root_names(project: &Project) -> Vec<String> {
        let tree = project.tree();
        tree.children(tree.root())
            .unwrap()
            .iter()
            .map(|id| tree.node(*id).unwrap().name().to_owned())
            .collect()
    }

    fn report(id: u64) -> LoadReport {
        LoadReport {
            discarded_calculations: vec![DiscardedCalculation { id, kind: None }],
            ..LoadReport::default()
        }
    }

    /// A name taken by an earlier row, or by a later sibling of the same row,
    /// is never given twice, the case is ignored, and the report of every row
    /// is handed back in order. Witness: leave the later siblings out of the
    /// reserved names, or return only the first report.
    #[test]
    fn clashing_names_get_a_suffix_and_every_report_is_kept() {
        let (merged, graphs, reports) = merge_rows(vec![
            chosen(&["A"], report(1)),
            chosen(&["a", "A copy 1", "B"], report(2)),
            chosen(&["B"], report(3)),
        ])
        .unwrap();
        assert_eq!(
            root_names(&merged),
            ["A", "a copy 2", "A copy 1", "B", "B copy 1"]
        );
        assert!(graphs.is_empty());
        let ids: Vec<u64> = reports
            .iter()
            .map(|r| r.discarded_calculations[0].id)
            .collect();
        assert_eq!(ids, [1, 2, 3]);
    }

    /// The project themes and saved colours of the rows are merged; on a name
    /// clash (case ignored) the first is kept. Witness: keep the last, or
    /// take only the first row's.
    #[test]
    fn themes_and_colors_are_merged_first_one_kept() {
        let theme = |name: &str, background: &'static str| {
            let mut colors = stokesforge_plot::THEMES[0];
            colors.background = background;
            stokesforge_plot::GraphTheme::from_colors(name, &colors)
        };
        let mut first = chosen(&["A"], LoadReport::default());
        first
            .project
            .set_project_themes(vec![theme("Mine", "#111111")])
            .unwrap();
        first
            .project
            .set_saved_colors(stokesforge_plot::SavedColors {
                curves: vec!["#FF0000".into()],
                ..Default::default()
            });
        let mut second = chosen(&["B"], LoadReport::default());
        second
            .project
            .set_project_themes(vec![theme("MINE", "#222222"), theme("Other", "#333333")])
            .unwrap();
        second
            .project
            .set_saved_colors(stokesforge_plot::SavedColors {
                curves: vec!["#ff0000".into(), "#00FF00".into()],
                ..Default::default()
            });
        let (merged, _, _) = merge_rows(vec![first, second]).unwrap();
        let themes = merged.tree().project_themes();
        let names: Vec<_> = themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Other"]);
        assert_eq!(themes[0], theme("Mine", "#111111"));
        assert_eq!(merged.tree().saved_colors().curves, ["#FF0000", "#00FF00"]);
    }

    /// A row whose graph sits in a folder, after its book: the graph of each row is found
    /// again by its rank in the copy, and plots its own book. Witness: take
    /// the first node of the copy for the graph.
    #[test]
    fn each_graph_is_found_again_and_plots_its_own_book() {
        let row = |name: &str, scale: f64| {
            let mut project = Project::new("Source").unwrap();
            let root = project.root();
            let folder = project.add_folder(root, "Folder").unwrap();
            let book = project.add_workbook(folder, Some("Book1")).unwrap();
            let sheet = project
                .tree()
                .child_by_name(book, "Sheet1")
                .unwrap()
                .unwrap();
            let x = project
                .add_column(
                    sheet,
                    None,
                    Some("X"),
                    stokesforge_core::Column::from_f64(&[0.0, 1.0]),
                )
                .unwrap();
            let y = project
                .add_column(
                    sheet,
                    None,
                    Some("Y"),
                    stokesforge_core::Column::from_f64(&[scale, 2.0 * scale]),
                )
                .unwrap();
            let mut panel = stokesforge_plot::PanelSpec::at(0, 0);
            panel
                .series
                .push(stokesforge_plot::SeriesSpec::new_xy(x, y));
            let spec = stokesforge_plot::PlotSpec::empty(name).with_panels(panel);
            let graph = project.add_graph(folder, Some(name), spec).unwrap();
            let mut chosen = chosen(&[], LoadReport::default());
            chosen.project = project;
            chosen.graph = Some(graph);
            chosen
        };
        let (merged, graphs, _) = merge_rows(vec![row("G", 1.0), row("G", 10.0)]).unwrap();
        let tree = merged.tree();
        let seen: Vec<(String, f64)> = graphs
            .iter()
            .map(|graph| {
                let node = tree.node(*graph).unwrap();
                let NodeKind::Graph { spec, .. } = node.kind() else {
                    panic!("not a graph: {}", node.name());
                };
                let column = tree.node(spec.panels[0].series[0].y).unwrap();
                let stokesforge_core::ColumnValues::Float(values) =
                    column.as_column().unwrap().values()
                else {
                    panic!("not numeric");
                };
                (node.name().to_owned(), values[0])
            })
            .collect();
        assert_eq!(seen, [("G".to_owned(), 1.0), ("G".to_owned(), 10.0)]);
    }
}
