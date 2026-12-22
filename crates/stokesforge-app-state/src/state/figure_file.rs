//! Figures that carry their data (#576), as files: the export with `Include
//! data` (SVG only since #688), and the opening of such an SVG, or of a PNG
//! written by an older version, as a new untitled project, by File ▸ Open or
//! by a drop.

use std::path::{Path, PathBuf};

use stokesforge_core::{NodeId, Project};
use stokesforge_persistence::graph_payload::{decode_document, extract, GraphPayloadError};
use stokesforge_persistence::{LoadReport, PersistenceError};

use super::{discarded_calculations_text, Alert, AlertKind, AppState};
use crate::errors;
use crate::export_window::ExportGraphWindow;
use crate::tr;

/// Is `path` an image that can carry data? Everything else is opened as a
/// project.
pub fn is_figure_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("svg") || extension.eq_ignore_ascii_case("png")
        })
}

/// What an image opens as: the project, its load report, its graph, and
/// whether the file is a PNG (old version, #688).
type FigureRead = (Project, LoadReport, Option<NodeId>, bool);

impl AppState {
    /// The **Export Graph** window, while it is open.
    pub fn export_graph_window(&self) -> Option<&ExportGraphWindow> {
        self.export_graph_window.as_ref()
    }

    /// The draft of the open window, for its fields.
    pub fn export_graph_window_mut(&mut self) -> Option<&mut ExportGraphWindow> {
        self.export_graph_window.as_mut()
    }

    /// The image a drop asks to open: the window layer sends it back as
    /// [`super::Action::OpenProject`], which protects unsaved work. Read once.
    pub fn take_figure_to_open(&mut self) -> Option<PathBuf> {
        self.figure_to_open.take()
    }

    /// The graphs of the image or document just opened, whose windows to show,
    /// in order. Read once.
    pub fn take_opened_figure_graphs(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.opened_figure_graphs)
    }

    /// The bytes of the file `path`. A file over the opening cap is refused
    /// like a project.
    pub(super) fn read_capped(&self, path: &Path) -> Result<Vec<u8>, String> {
        let io = |source| {
            errors::file::error_message(&PersistenceError::Io {
                path: path.to_path_buf(),
                source,
            })
        };
        let limit = self.object_manager_preferences.max_file_bytes();
        let size = std::fs::metadata(path).map_err(io)?.len();
        if size > limit {
            return Err(errors::file::error_message(&PersistenceError::TooLarge {
                path: path.to_path_buf(),
                size,
                limit,
            }));
        }
        std::fs::read(path).map_err(io)
    }

    /// The data bytes of the image `path`, `None` when it carries none, and
    /// whether the file is a PNG.
    fn figure_payload(&self, path: &Path) -> Result<(Option<Vec<u8>>, bool), String> {
        let bytes = self.read_capped(path)?;
        let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
        extract(&bytes)
            .map(|payload| (payload, is_png))
            .map_err(|error| errors::graph_payload::open_message(&error, path))
    }

    /// The project carried by the image `path`, or the sentence that says why
    /// there is none.
    fn figure_project(&self, path: &Path) -> Result<FigureRead, String> {
        let (payload, is_png) = self.figure_payload(path)?;
        let payload = payload
            .ok_or_else(|| tr!("error-figure-no-data", path = path.display().to_string()))?;
        let (project, report, graph) =
            decode_document(&payload, path).map_err(|error: GraphPayloadError| {
                errors::graph_payload::open_message(&error, path)
            })?;
        Ok((project, report, graph, is_png))
    }

    /// Can `path` be opened? An image that cannot says so in the "not opened"
    /// dialog, before anything about unsaved work is asked.
    pub(super) fn check_figure(&mut self, path: &Path) -> bool {
        match self.figure_project(path) {
            Ok(_) => true,
            Err(message) => {
                self.alert = Some(Alert {
                    kind: AlertKind::OpenFailed,
                    message,
                });
                false
            }
        }
    }

    /// Opens the data of the image `path` as a new untitled project: Save asks
    /// where, and never writes over the image. A failure leaves the current
    /// project.
    pub(super) fn open_figure(&mut self, path: &Path) {
        let (project, report, graph, is_png) = match self.figure_project(path) {
            Ok(read) => read,
            Err(message) => {
                self.alert = Some(Alert {
                    kind: AlertKind::OpenFailed,
                    message,
                });
                return;
            }
        };
        match self
            .handle
            .load_decoded(project, Some(self.load_normaliser().0))
        {
            Ok(_) => {
                self.start_untitled_project();
                self.notice(tr!(
                    "status-figure-opened",
                    path = path.display().to_string()
                ));
                if is_png {
                    // No writer since #688; StokesForge 2 drops the reading.
                    self.notice(tr!(
                        "status-figure-old-png",
                        path = path.display().to_string()
                    ));
                }
                if let Some(text) = discarded_calculations_text(&report) {
                    self.warn(text);
                }
                self.opened_figure_graphs = graph.into_iter().collect();
            }
            Err(error) => {
                self.alert = Some(Alert {
                    kind: AlertKind::OpenFailed,
                    message: errors::session::error_message(&error),
                });
            }
        }
    }

    /// Takes the images that carry data (or damaged data) out of a drop. Such
    /// an image opens a project, so it must come alone and with nothing in the
    /// way; `false` when the drop is entirely dealt with here. An image
    /// without data stays data to import.
    pub(super) fn drop_figure(&mut self, paths: &[PathBuf]) -> bool {
        let Some(figure) = paths.iter().find(|path| self.holds_data(path)) else {
            return true;
        };
        if paths.len() > 1 {
            self.fail(tr!("error-figure-drop-several"));
        } else if !self.can_new_project()
            || self.import_state.is_some()
            || self.origin_import_open()
            || self.analysis.is_some()
            || self.blocking_dialog()
        {
            self.fail(tr!("error-figure-drop-busy"));
        } else {
            self.figure_to_open = Some(figure.clone());
        }
        false
    }

    /// Does the dropped file carry data, readable or not? A damaged block
    /// counts: opening it says what is wrong.
    fn holds_data(&self, path: &Path) -> bool {
        is_figure_path(path)
            && std::fs::metadata(path)
                .is_ok_and(|file| file.len() <= self.object_manager_preferences.max_file_bytes())
            && std::fs::read(path).is_ok_and(|bytes| !matches!(extract(&bytes), Ok(None)))
    }
}
