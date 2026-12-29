//! The extensions of the application (#617): the actions, the polls and the
//! read accessors of the shell. The behaviour itself is in
//! [`crate::extensions`]; this module is the part that needs `AppState` (the
//! snapshot, the selection, the preferences, the status line).
//!
//! The shell draws what [`AppState::extension_view`] says and sends
//! `Action::Extension*`; it adds no decision. A dead or mute process is a
//! status of the panel, never an error of `dispatch` (invariant 10).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use stokesforge_core::NodeId;
use stokesforge_extensions::host::Wake;
use stokesforge_extensions::process::ProcessStarter;

use super::{Action, AppState};
use crate::extensions::{
    confirmation_key, list_folder, Availability, Ctx, CurveRef, DataPreview, Effects, ExtensionId,
    ExtensionView, ExtensionsMenu, OverwriteQuestion, RowCache, TrustQuestion,
};
use crate::{errors, tr};

/// The reading context taken from the fields of the state (a function, so that
/// the borrow stays on `snapshot` and the preferences only).
fn context<'a>(
    snapshot: &'a stokesforge_session::Snapshot,
    margins: stokesforge_render::AutoMargins,
    rows: Arc<RowCache>,
) -> Ctx<'a> {
    Ctx {
        tree: &snapshot.tree,
        epoch: snapshot.epoch,
        revision: snapshot.revision,
        margins,
        rows,
    }
}

impl AppState {
    // -- accessors for the shell --------------------------------------------

    /// The open extensions, in the order they were opened.
    #[must_use]
    pub fn extension_ids(&self) -> Vec<ExtensionId> {
        self.extensions.ids()
    }

    /// Everything the shell draws of the panel of `id`: title, place, Data
    /// text, widgets with their values, status, buttons with their reasons.
    #[must_use]
    pub fn extension_view(&self, id: ExtensionId) -> Option<ExtensionView> {
        let ctx = context(
            &self.snapshot,
            self.object_manager_preferences.auto_margins(),
            self.extensions.rows.clone(),
        );
        let log = self
            .extensions
            .file_of(id)
            .and_then(|file| self.extensions.starter.log_path(&file));
        self.extensions.view(id, &ctx, log)
    }

    /// Can the panel of `id` be attached to `active_graph` (the graph of the
    /// active window)? Disabled, with its reason, when there is none.
    #[must_use]
    pub fn extension_attach_availability(
        &self,
        id: ExtensionId,
        active_graph: Option<NodeId>,
    ) -> Availability {
        self.extensions.attach_availability(id, active_graph)
    }

    /// What a graph draws in place of the snapshot's tree while a preview is
    /// live. **Drawing only**: export, save, the grid, the axes and the
    /// freezing of ranges read the snapshot.
    #[must_use]
    pub fn data_previews(&self) -> DataPreview {
        self.extensions.data_previews(
            &self.snapshot.tree,
            self.snapshot.epoch,
            self.snapshot.revision,
        )
    }

    /// The first-time question of a file that was never opened, if one waits.
    #[must_use]
    pub fn extension_trust_question(&self) -> Option<TrustQuestion> {
        self.extensions.trust_question()
    }

    /// The question about a result column edited by hand, if one waits.
    #[must_use]
    pub fn extension_overwrite_question(&self) -> Option<OverwriteQuestion> {
        self.extensions.overwrite_question()
    }

    /// The window to bring to the front (an extension opened twice, or just
    /// opened), once.
    pub fn take_extension_to_front(&mut self) -> Option<ExtensionId> {
        self.extensions.take_to_front()
    }

    /// The Extensions menu, read now: the folder is listed each time the menu
    /// opens.
    #[must_use]
    pub fn extensions_menu(&self) -> ExtensionsMenu {
        let folder = self.extensions.folder.clone();
        let entries = folder.as_deref().map(list_folder).unwrap_or_default();
        let empty = entries.is_empty().then(|| {
            (
                tr!("extension-menu-empty"),
                tr!("extension-menu-empty-reason"),
            )
        });
        ExtensionsMenu {
            title: tr!("extension-menu-title"),
            entries,
            empty,
            open_file_label: tr!("extension-menu-open-file"),
            open_folder_label: tr!("extension-menu-open-folder"),
            folder,
        }
    }

    /// The `Action` that opens the folder of the extensions in the file manager
    /// (the shell creates the folder if it is missing).
    #[must_use]
    pub fn open_extensions_folder_action(&self) -> Option<Action> {
        self.extensions.folder.clone().map(Action::OpenFolder)
    }

    /// Replaces what starts the processes (the tests give an in-memory one).
    pub fn set_extension_starter(&mut self, starter: Arc<dyn ProcessStarter>) {
        self.extensions.starter = starter;
    }

    /// Replaces the folder the menu lists (the tests give a temporary one).
    pub fn set_extensions_folder(&mut self, folder: Option<PathBuf>) {
        self.extensions.folder = folder;
    }

    /// Does an extension run or wait for something (the server thread looks
    /// again soon)?
    #[must_use]
    pub fn extensions_working(&self) -> bool {
        self.extensions.working()
    }

    // -- the actions ---------------------------------------------------------

    pub(super) fn extension_wake(&self) -> Wake {
        let waker = self.waker.clone();
        Arc::new(move || {
            if let Some(waker) = &waker {
                waker();
            }
        })
    }

    /// What a selection of `sheet` puts in the Data rows, in order: its whole
    /// rows if it holds some (#767), else its columns.
    fn selected_curves_of(&self, sheet: NodeId) -> Vec<CurveRef> {
        let Some(selection) = self.selection.get(&sheet) else {
            return Vec::new();
        };
        if selection.is_full_rows() {
            let count = self.row_count(sheet);
            return selection
                .full_row_indices()
                .into_iter()
                .filter(|row| *row < count)
                .map(|row| CurveRef::Row { sheet, row })
                .collect();
        }
        selection
            .columns(&self.snapshot.tree, sheet)
            .into_iter()
            .map(CurveRef::Column)
            .collect()
    }

    fn apply_extension_effects(&mut self, effects: Effects) {
        for text in effects.fail {
            self.fail(text);
        }
        for text in effects.warn {
            self.warn(text);
        }
        for text in effects.notice {
            self.notice(text);
        }
    }

    /// The `Action::Extension*` of the shell. Never an error: a refusal is a
    /// status of the panel or a message of the status bar.
    pub(super) fn extension_action(&mut self, action: Action) {
        let margins = self.object_manager_preferences.auto_margins();
        let mut effects = Effects::default();
        match action {
            Action::ExtensionOpen { path, sheet } => self.extension_open(path, sheet),
            Action::ExtensionTrust(open) => {
                let Some((path, sheet)) = self.extensions.pending_trust.take() else {
                    return;
                };
                if open {
                    if let Err(error) = self
                        .object_manager_preferences
                        .save_confirmed_extension(&confirmation_key(&path))
                    {
                        self.fail(tr!(
                            "error-preferences-not-saved",
                            cause = errors::io::error_message(&error)
                        ));
                    }
                    self.extension_start(path, sheet);
                }
            }
            Action::ExtensionClose(id) => effects.merge(self.extensions.close(id)),
            Action::ExtensionAttach { id, graph } => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions.attach(id, graph, &ctx);
            }
            Action::ExtensionDetach(id) => self.extensions.detach(id),
            Action::ExtensionUseSelection { id, sheet } => {
                let curves = self.selected_curves_of(sheet);
                if curves.is_empty() {
                    effects.warn.push(tr!("extension-use-selection-none"));
                } else {
                    let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                    self.extensions.set_data(id, &curves, &ctx);
                }
            }
            Action::ExtensionChooseCurve { id, curve } => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions.choose_curve(id, curve, &ctx);
            }
            Action::ExtensionDrag { id, widget, value } => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions.drag(id, &widget, &value, &ctx);
            }
            Action::ExtensionRelease(id) => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions.commit(id, None, None, &ctx);
            }
            Action::ExtensionSetValue { id, widget, value } => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions
                    .commit(id, Some((widget.as_str(), &value)), None, &ctx);
            }
            Action::ExtensionButton { id, widget } => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions
                    .commit(id, None, Some(widget.as_str()), &ctx);
            }
            Action::ExtensionCancelDrag(id) => self.extensions.cancel_drag(id),
            Action::ExtensionUpdate(id) => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                self.extensions.update(id, &ctx);
            }
            Action::ExtensionStop(id) => self.extensions.stop(id),
            Action::ExtensionRestart(id) => {
                let wake = self.extension_wake();
                let interpreter = self
                    .extensions
                    .file_of(id)
                    .and_then(|file| self.extension_interpreter(&file));
                effects.merge(self.extensions.restart(id, interpreter.as_deref(), wake));
            }
            Action::ExtensionAnswer(answer) => {
                let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
                effects.merge(self.extensions.answer(answer, &ctx));
            }
            _ => {}
        }
        self.apply_extension_effects(effects);
    }

    fn extension_open(&mut self, path: PathBuf, sheet: Option<NodeId>) {
        if let Some(id) = self.extensions.find_file(&path) {
            self.extensions.bring_to_front(id);
            return;
        }
        let known = self
            .object_manager_preferences
            .confirmed_extensions()
            .contains(&confirmation_key(&path));
        if known {
            self.extension_start(path, sheet);
        } else {
            self.extensions.pending_trust = Some((path, sheet));
        }
    }

    /// The interpreter the user picked for the extension file `path` (#641),
    /// an absolute path; `None`: the default environment.
    #[must_use]
    pub fn extension_interpreter(&self, path: &Path) -> Option<PathBuf> {
        self.object_manager_preferences
            .extension_interpreter(&confirmation_key(path))
            .map(Path::to_path_buf)
    }

    /// Picks `interpreter` (an absolute path) for the extension file `path`:
    /// its next start uses it instead of uv. Nothing changes for a relative
    /// path. The packages are the user's (#641).
    pub fn set_extension_interpreter(
        &mut self,
        path: &Path,
        interpreter: &Path,
    ) -> std::io::Result<()> {
        self.object_manager_preferences
            .set_extension_interpreter(&confirmation_key(path), interpreter)
    }

    /// Forgets the interpreter picked for `path`: the default environment
    /// again, at its next start.
    pub fn reset_extension_interpreter(&mut self, path: &Path) -> std::io::Result<()> {
        self.object_manager_preferences
            .reset_extension_interpreter(&confirmation_key(path))
    }

    fn extension_start(&mut self, path: PathBuf, sheet: Option<NodeId>) {
        let curves = sheet
            .map(|s| self.selected_curves_of(s))
            .unwrap_or_default();
        let wake = self.extension_wake();
        let margins = self.object_manager_preferences.auto_margins();
        let ctx = context(&self.snapshot, margins, self.extensions.rows.clone());
        let interpreter = self.extension_interpreter(&path);
        match self.extensions.open(
            &path,
            interpreter.as_deref(),
            &ctx,
            &self.handle,
            wake,
            &curves,
        ) {
            Ok(id) => self.extensions.bring_to_front(id),
            Err(text) => self.fail(text),
        }
    }

    // -- the poll --------------------------------------------------------------

    /// To call where the other background polls are (the server thread, and
    /// the paint pass when no thread runs): collects what the processes and
    /// the write clients report, applies what waits, never blocks. Previews
    /// never enter the snapshot.
    pub fn poll_extensions(&mut self) {
        if self.extensions.ids().is_empty() && !self.extensions.has_question() {
            return;
        }
        self.background(|state| {
            let margins = state.object_manager_preferences.auto_margins();
            let effects = {
                let ctx = context(&state.snapshot, margins, state.extensions.rows.clone());
                state.extensions.drain(&ctx)
            };
            let refresh = effects.refresh;
            state.apply_extension_effects(effects);
            if refresh {
                state.refresh();
            }
            let effects = {
                let ctx = context(&state.snapshot, margins, state.extensions.rows.clone());
                state.extensions.advance(&ctx)
            };
            state.apply_extension_effects(effects);
        });
    }

    /// A number that changes whenever what the windows show of the extensions
    /// may have changed (part of the server thread's stamp).
    pub(super) fn extensions_stamp(&self) -> u64 {
        self.extensions.stamp()
    }
}
