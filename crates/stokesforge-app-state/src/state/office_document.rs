//! Opening a graph from an Office document (#578): File ▸ Open, or a drop, of a
//! `.docx`, `.pptx`, `.odt` or `.odp` that holds StokesForge objects (#610) or
//! pictures with data (#576).
//!
//! The document is scanned once, by content
//! ([`stokesforge_persistence::office_document::scan`]), and each graph found is
//! decoded once: the row keeps the project, which adding takes as it is (a
//! payload can weigh tens of MiB). No graph is the "not opened" alert; a single
//! graph is added directly; several open the list window
//! (`app/document_graphs.rs`), whose rows carry a thumbnail drawn from their
//! data. The document is never written.
//!
//! The chosen graphs are **added to the current project** (#623), never a new
//! project, so nothing is asked about unsaved work and the project is not
//! replaced. The whole gesture is one undo step, the group
//! `MacroKind::AddDocumentGraphs`: one `Command::InsertCopies` per chosen row
//! (the identifiers of two decoded projects collide, so rows cannot share a
//! call), then `SetProjectThemes` and `SetSavedColors` when the rows bring
//! something new. Each row keeps its own books and graphs, and each graph keeps
//! plotting its own book. A name already taken in the project, or by an earlier
//! row (case ignored), gets the copy suffix (`Graph1 copy 1`). The project
//! themes and saved colours of the rows are merged into the project's: on a
//! name clash the entry the project already has, else the first row's, wins and
//! the later duplicate is dropped without a word. Correction traces are not
//! carried.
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

use stokesforge_commands::{Command, MacroKind};

use super::{
    copy_name_template, discarded_calculations_text, unique_copy_name, Alert, AlertKind, AppState,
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
    /// Read from a PNG picture only (#688).
    old_png: bool,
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

/// The graphs of an open document, shown or being added.
struct DocumentGraphs {
    path: PathBuf,
    rows: Vec<DocumentRow>,
    /// The rows that are selected (one flag per row; a damaged row never is).
    selected: Vec<bool>,
    /// The row the keyboard acts on (Space), the last one clicked or reached
    /// by ↑ and ↓.
    focus: Option<usize>,
    /// The end of a Shift range that stays put.
    anchor: Option<usize>,
    /// `false` for a single graph, which is added without a window.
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
    /// Is the row selected?
    pub selected: bool,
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
    /// How many rows are selected (what Open adds).
    pub selected: usize,
    /// Is there a row that can be selected at all?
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
                    selected: window.selected[index],
                },
                Content::Damaged { reason, .. } => DocumentRowView {
                    name: "",
                    slide: row.slide,
                    copies: row.copies,
                    thumbnail: None,
                    unreadable: Some(reason),
                    selected: window.selected[index],
                },
            })
            .collect();
        Some(DocumentGraphsView {
            file_name: file_name(&window.path),
            serial: window.serial,
            focus: window.focus,
            selected: window.selected.iter().filter(|selected| **selected).count(),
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

    /// File ▸ Open of a document: scans it, then says why nothing opens, adds
    /// its only graph to the project, or shows the list. The project is not
    /// touched before a graph is chosen.
    pub(super) fn open_document_file(&mut self, path: &Path) {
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
                self.add_document_rows(&[0]);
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
            selected: vec![false; rows.len()],
            focus: rows.iter().position(DocumentRow::readable),
            anchor: None,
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
                    old_png: entry.old_png,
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

    /// See [`super::Action::SelectDocumentGraph`]: a plain click, ↑ or ↓
    /// selects that row alone. A damaged row cannot be chosen.
    pub(super) fn select_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.selected.fill(false);
            window.selected[index] = true;
            window.focus = Some(index);
            window.anchor = Some(index);
        }
    }

    /// See [`super::Action::ToggleDocumentGraph`]: Ctrl+click, Space.
    pub(super) fn toggle_document_graph(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            window.selected[index] = !window.selected[index];
            window.focus = Some(index);
            window.anchor = Some(index);
        }
    }

    /// See [`super::Action::SelectDocumentGraphRange`]: Shift+click selects the
    /// readable rows between the anchor and `index`, and only those.
    pub(super) fn select_document_graph_range(&mut self, index: usize) {
        if let Some(window) = self.readable_window(index) {
            let anchor = window.anchor.unwrap_or(index);
            let (low, high) = (anchor.min(index), anchor.max(index));
            for (at, selected) in window.selected.iter_mut().enumerate() {
                *selected = (low..=high).contains(&at) && window.rows[at].readable();
            }
            window.focus = Some(index);
            window.anchor = Some(anchor);
        }
    }

    /// See [`super::Action::SelectAllDocumentGraphs`]: every readable row, or
    /// none.
    pub(super) fn select_all_document_graphs(&mut self, selected: bool) {
        if let Some(window) = &mut self.documents.window {
            for (at, flag) in window.selected.iter_mut().enumerate() {
                *flag = selected && window.rows[at].readable();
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

    /// See [`super::Action::OpenDocumentGraphs`]: adds the selected rows to the
    /// project. Nothing selected, nothing done.
    pub(super) fn add_selected_document_graphs(&mut self) {
        let Some(window) = &self.documents.window else {
            return;
        };
        let rows: Vec<usize> = window
            .selected
            .iter()
            .enumerate()
            .filter_map(|(index, selected)| selected.then_some(index))
            .collect();
        self.add_document_rows(&rows);
    }

    /// See [`super::Action::OpenDocumentGraph`]: that row alone, whatever the
    /// selection (it stays as it is if the add fails).
    pub(super) fn add_document_graph(&mut self, index: usize) {
        if self.readable_window(index).is_some() {
            self.add_document_rows(&[index]);
        }
    }

    /// See [`super::Action::CloseDocumentGraphs`].
    pub(super) fn close_document_graphs(&mut self) {
        self.documents.window = None;
    }

    /// Adds the rows `indices` (readable, in row order) to the current project
    /// in one undo step, then opens a window for each graph they mark. The
    /// document is never written, and nothing about unsaved work is asked: the
    /// project is not replaced. A failure leaves the project as it was.
    fn add_document_rows(&mut self, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let Some(window) = self.documents.window.take() else {
            return;
        };
        let DocumentGraphs { path, rows, .. } = window;
        let mut rows: Vec<Option<DocumentRow>> = rows.into_iter().map(Some).collect();
        let mut chosen: Vec<Chosen> = indices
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
                    slide: row.slide,
                    name,
                    old_png: row.old_png,
                }),
                Content::Damaged { .. } => None,
            })
            .collect();
        let path = path.display().to_string();
        let old_png_notice = chosen
            .iter()
            .any(|row| row.old_png)
            .then(|| tr!("status-document-old-png", path = path.clone()));
        let notice = match chosen.as_slice() {
            [] => return,
            [one] => match one.slide {
                Some(slide) => tr!(
                    "status-document-opened-slide",
                    name = one.name.as_str(),
                    slide = i64::from(slide),
                    path = path
                ),
                None => tr!(
                    "status-document-opened",
                    name = one.name.as_str(),
                    path = path
                ),
            },
            many => tr!(
                "status-document-opened-several",
                count = i64::try_from(many.len()).unwrap_or(i64::MAX),
                path = path
            ),
        };
        // The axes left on Auto get their ranges, like a project at loading
        // (#529): the rows are not installed yet and nobody holds a copy.
        let margins = self.auto_margins();
        for row in &mut chosen {
            crate::frame_sizes::freeze_loaded_graphs(&mut row.project, margins);
        }
        match self.insert_document_rows(&chosen) {
            Ok(graphs) => {
                self.notice(notice);
                if let Some(text) = old_png_notice {
                    // No PNG writer since #688; StokesForge 2 drops the reading.
                    self.notice(text);
                }
                for row in &chosen {
                    if let Some(text) = discarded_calculations_text(&row.report) {
                        self.warn(text);
                    }
                }
                self.opened_figure_graphs = graphs;
            }
            Err(message) => self.open_failed(message),
        }
    }

    /// Puts the roots of each chosen row into the project's root, in one
    /// `AddDocumentGraphs` group, and returns the graph each row marks (the
    /// identifiers they have in the project).
    fn insert_document_rows(&mut self, chosen: &[Chosen]) -> Result<Vec<NodeId>, String> {
        let model = |error: stokesforge_core::CoreError| errors::model::error_message(&error);
        let session =
            |error: stokesforge_session::SessionError| errors::session::error_message(&error);
        let root = self.tree().root();
        let mut taken: Vec<String> = self
            .tree()
            .children(root)
            .map_err(model)?
            .iter()
            .filter_map(|id| self.tree().node(*id).map(|n| n.name().to_owned()))
            .collect();
        // Per row: the insertions, and for each root its new name and the rank
        // of the marked graph in the copy.
        let mut plans: Vec<RowPlan> = Vec::new();
        for row in chosen {
            let source = row.project.tree();
            let roots = source.children(source.root()).map_err(model)?.to_vec();
            let copies: Vec<NodeCopy> = NodeCopy::capture_all(source, &roots)
                .map_err(model)?
                .into_iter()
                .map(NodeCopy::into_external)
                .collect();
            let originals: Vec<String> = copies
                .iter()
                .map(|copy| copy.root().name().to_owned())
                .collect();
            let names = row_names(&mut taken, &originals);
            let mut items = Vec::new();
            let mut marks = Vec::new();
            let mut relinks = Vec::new();
            for (copy, name) in copies.into_iter().zip(names) {
                // The graphs that follow a theme of the document (#635): the
                // copy drops the link (ids of another project), it is made
                // again below by the theme's name.
                for (rank, node) in copy.nodes().iter().enumerate() {
                    let NodeKind::Graph { spec, .. } = node.kind() else {
                        continue;
                    };
                    let followed = spec.theme.and_then(|id| {
                        source
                            .project_themes()
                            .iter()
                            .find(|theme| theme.id == Some(id))
                    });
                    if let Some(theme) = followed {
                        relinks.push((name.clone(), rank, theme.name.clone(), theme.origin));
                    }
                }
                if let Some(rank) = row
                    .graph
                    .and_then(|graph| copy.nodes().iter().position(|node| node.id() == graph))
                {
                    marks.push((name.clone(), rank));
                }
                items.push(CopyInsertion {
                    parent: root,
                    copy,
                    name,
                });
            }
            plans.push(RowPlan {
                items,
                marks,
                relinks,
            });
        }
        let themes = merged_themes(
            self.tree().project_themes(),
            chosen.iter().map(|row| row.project.tree().project_themes()),
        );
        let colors = merged_colors(
            self.tree().saved_colors(),
            chosen.iter().map(|row| row.project.tree().saved_colors()),
        );
        self.handle
            .begin_macro(MacroKind::AddDocumentGraphs)
            .map_err(session)?;
        let marks: Vec<(String, usize)> =
            plans.iter().flat_map(|plan| plan.marks.clone()).collect();
        let relinks: Vec<(String, usize, String, stokesforge_plot::ThemeOrigin)> =
            plans.iter().flat_map(|plan| plan.relinks.clone()).collect();
        let mut commands: Vec<Command> = plans
            .into_iter()
            .map(|plan| Command::InsertCopies { items: plan.items })
            .collect();
        if themes.as_slice() != self.tree().project_themes() {
            commands.push(Command::SetProjectThemes { themes });
        }
        if &colors != self.tree().saved_colors() {
            commands.push(Command::SetSavedColors { colors });
        }
        for command in commands {
            if let Err(error) = self.handle.execute(command) {
                let _ = self.handle.abort_macro();
                self.refresh();
                return Err(session(error));
            }
        }
        if !relinks.is_empty() {
            self.refresh();
            if let Err(error) = self.relink_document_graphs(&relinks) {
                let _ = self.handle.abort_macro();
                self.refresh();
                return Err(session(error));
            }
        }
        if let Err(error) = self.handle.end_macro() {
            self.refresh();
            return Err(session(error));
        }
        self.refresh();
        // The new roots carry names no sibling shares, the copy is in prefix
        // order: the rank of a node is the same on both sides.
        let tree = self.tree();
        let mut graphs = Vec::new();
        for (name, rank) in marks {
            let Some(new_root) = tree
                .children(root)
                .ok()
                .and_then(|ids| {
                    ids.iter()
                        .find(|id| tree.node(**id).is_some_and(|n| n.name() == name))
                })
                .copied()
            else {
                continue;
            };
            let walk = tree.walk(new_root).map_err(model)?;
            if let Some(new) = walk.get(rank).filter(|id| {
                tree.node(**id)
                    .is_some_and(|n| matches!(n.kind(), NodeKind::Graph { .. }))
            }) {
                graphs.push(*new);
            }
        }
        Ok(graphs)
    }

    /// Makes the graphs of a document follow again the project theme of the
    /// same name as the one they followed in the document (#635). `relinks`
    /// is, per graph, the name of the new root, the rank of the graph in its
    /// copy and the name of its theme. A theme the project does not hold is
    /// skipped (the graph reads « No theme »).
    fn relink_document_graphs(
        &mut self,
        relinks: &[(String, usize, String, stokesforge_plot::ThemeOrigin)],
    ) -> Result<(), stokesforge_session::SessionError> {
        let root = self.tree().root();
        let mut commands = Vec::new();
        {
            let tree = self.tree();
            for (name, rank, theme_name, origin) in relinks {
                let Some(theme) = tree
                    .project_themes()
                    .iter()
                    .find(|theme| {
                        theme.origin == *origin
                            && stokesforge_plot::same_theme_name(&theme.name, theme_name)
                    })
                    .and_then(|theme| theme.id)
                else {
                    continue;
                };
                let graph = tree
                    .children(root)
                    .ok()
                    .and_then(|ids| {
                        ids.iter()
                            .find(|id| tree.node(**id).is_some_and(|n| n.name() == name))
                            .copied()
                    })
                    .and_then(|new_root| tree.walk(new_root).ok())
                    .and_then(|walk| walk.get(*rank).copied());
                let Some(graph) = graph else { continue };
                if let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) {
                    let mut spec = spec.clone();
                    spec.theme = Some(theme);
                    commands.push(Command::SetPlotSpec { graph, spec });
                }
            }
        }
        for command in commands {
            self.handle.execute(command)?;
        }
        Ok(())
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

/// A chosen row, taken out of the list for the adding.
struct Chosen {
    project: Project,
    report: LoadReport,
    graph: Option<NodeId>,
    name: String,
    slide: Option<u32>,
    old_png: bool,
}

/// What one chosen row adds: the insertions, and for each root its new name and
/// the rank of the marked graph in its copy.
struct RowPlan {
    items: Vec<CopyInsertion>,
    marks: Vec<(String, usize)>,
    /// Graph (new root name, rank in the copy) the name and the origin of the theme it followed.
    relinks: Vec<(String, usize, String, stokesforge_plot::ThemeOrigin)>,
}

/// The names the roots `originals` of a row get among `taken` (the siblings
/// already in the project and the roots of the earlier rows), which grows by
/// them. A name taken (case ignored), or held by a later root of the same row,
/// gets the copy suffix.
fn row_names(taken: &mut Vec<String>, originals: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for (at, original) in originals.iter().enumerate() {
        let later = &originals[at + 1..];
        let name = unique_copy_name(original, &copy_name_template, |candidate| {
            !taken
                .iter()
                .chain(later)
                .any(|other| same_name_ignoring_case(other, candidate))
        });
        taken.push(name.clone());
        names.push(name);
    }
    names
}

/// The project themes after the rows are added: the project's own first, then
/// those of the rows in order; a name already kept (case ignored) is dropped.
fn merged_themes<'a>(
    own: &[stokesforge_plot::GraphTheme],
    rows: impl Iterator<Item = &'a [stokesforge_plot::GraphTheme]>,
) -> Vec<stokesforge_plot::GraphTheme> {
    let mut all = own.to_vec();
    for themes in rows {
        // The ids are those of the document's project: the project gives the
        // added themes their own (#635).
        all.extend(themes.iter().cloned().map(|mut theme| {
            theme.id = None;
            theme
        }));
    }
    stokesforge_plot::bounded_themes(all)
}

/// The saved colours after the rows are added: the project's own first, then
/// those of the rows; a colour already kept is not repeated.
fn merged_colors<'a>(
    own: &stokesforge_plot::SavedColors,
    rows: impl Iterator<Item = &'a stokesforge_plot::SavedColors>,
) -> stokesforge_plot::SavedColors {
    let mut colors = own.clone();
    for saved in rows {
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
    }
    colors
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    //! The names and the merges of the adding (#623) that need no session.

    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// A name taken by the project, by an earlier row or by a later root of the
    /// same row is never given twice, the case is ignored, and `taken` grows
    /// by what was given. Witness: leave the later roots out of the reserved
    /// names, forget the project's own names, or compare with the case.
    #[test]
    fn clashing_names_get_a_suffix_against_the_project_and_the_rows() {
        let mut taken = names(&["A", "Mine"]);
        assert_eq!(
            row_names(&mut taken, &names(&["a", "A copy 1", "B"])),
            ["a copy 2", "A copy 1", "B"]
        );
        assert_eq!(
            row_names(&mut taken, &names(&["B", "mine"])),
            ["B copy 1", "mine copy 1"]
        );
        assert_eq!(
            taken,
            [
                "A",
                "Mine",
                "a copy 2",
                "A copy 1",
                "B",
                "B copy 1",
                "mine copy 1"
            ]
        );
    }

    fn theme(name: &str, background: &'static str) -> stokesforge_plot::GraphTheme {
        let mut colors = stokesforge_plot::THEMES[0];
        colors.background = background;
        stokesforge_plot::GraphTheme::from_colors(name, &colors)
    }

    /// The project's own themes win a clash (case ignored), then the first row
    /// that brings the name. Witness: keep the last, or put the rows first.
    #[test]
    fn themes_are_merged_the_project_then_the_first_row_kept() {
        let own = [theme("Mine", "#111111")];
        let first = [theme("MINE", "#222222"), theme("Other", "#333333")];
        let second = [theme("other", "#444444"), theme("Third", "#555555")];
        let merged = merged_themes(&own, [&first[..], &second[..]].into_iter());
        let kept: Vec<_> = merged.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(kept, ["Mine", "Other", "Third"]);
        assert_eq!(merged[0], theme("Mine", "#111111"));
        assert_eq!(merged[1], theme("Other", "#333333"));
    }

    /// The saved colours are merged without repeating a colour (case
    /// ignored), the project's first. Witness: append without the test.
    #[test]
    fn colors_are_merged_without_repeats() {
        let own = stokesforge_plot::SavedColors {
            curves: vec!["#FF0000".into()],
            ..Default::default()
        };
        let row = stokesforge_plot::SavedColors {
            curves: vec!["#ff0000".into(), "#00FF00".into()],
            ..Default::default()
        };
        let merged = merged_colors(&own, [&row].into_iter());
        assert_eq!(merged.curves, ["#FF0000", "#00FF00"]);
    }
}
