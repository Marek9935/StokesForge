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

use stokesforge_commands::{Command, CommandError, HistoryLabel, MacroKind};
use stokesforge_core::{NodeId, NodeKind};
use stokesforge_extensions::host::Wake;
use stokesforge_extensions::process::ProcessStarter;
use stokesforge_session::SessionError;

use super::transpose::{
    index_mode_sheets, row_columns, rows_by_sheet, transpose_command, x_prime_left_out,
    FollowRowsRetry,
};
use super::{history_text, series_legend_label, Action, AppState};
use crate::extensions::{
    confirmation_key, list_folder, Availability, Ctx, DataPreview, Effects, ExtensionId,
    ExtensionView, ExtensionsMenu, OverwriteQuestion, Place, Transposition, TrustQuestion,
};
use crate::{errors, tr};

/// The reading context taken from the fields of the state (a function, so that
/// the borrow stays on `snapshot` and the preferences only).
fn context<'a>(
    snapshot: &'a stokesforge_session::Snapshot,
    margins: stokesforge_render::AutoMargins,
) -> Ctx<'a> {
    Ctx {
        tree: &snapshot.tree,
        epoch: snapshot.epoch,
        revision: snapshot.revision,
        margins,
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
        );
        let log = self
            .extensions
            .file_of(id)
            .and_then(|file| self.extensions.starter.log_path(&file));
        self.extensions.view(id, &ctx, log)
    }

    /// Where the panel of `id` is, without building its view.
    #[must_use]
    pub fn extension_place(&self, id: ExtensionId) -> Option<Place> {
        self.extensions.place_of(id)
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

    fn selected_columns_of(&self, sheet: NodeId) -> Vec<NodeId> {
        self.selection
            .get(&sheet)
            .map(|selection| selection.columns(&self.snapshot.tree, sheet))
            .unwrap_or_default()
    }

    /// Transposes the rows an extension asked for (#767), with the command
    /// Analysis uses, and gives it the new columns as its Data: from there the
    /// extension works on columns. A refusal leaves nothing behind.
    fn transpose_for_extension(&mut self, request: Transposition) {
        match self.value_refusal(&request.rows) {
            // #784: asked first; the extension waits for the answer.
            Some(refusal) => {
                self.offer_follow_rows(refusal, FollowRowsRetry::Extension(request));
            }
            None => self.finish_extension_transposition(request, false),
        }
    }

    pub(super) fn refuse_extension_transposition(
        &mut self,
        request: &Transposition,
        reason: String,
    ) {
        self.extensions.refuse(request.id, reason.clone());
        self.fail(reason);
    }

    pub(super) fn finish_extension_transposition(
        &mut self,
        request: Transposition,
        follow_rows: bool,
    ) {
        match self.transpose_in_one_entry(&request.rows, request.graph, follow_rows) {
            Ok(columns) => {
                let margins = self.object_manager_preferences.auto_margins();
                let ctx = context(&self.snapshot, margins);
                self.extensions.set_data(request.id, &columns, &ctx);
            }
            Err(reason) => self.refuse_extension_transposition(&request, reason),
        }
    }

    /// The rows into the linked sheets "Sourceᵀ" (created or completed) and, in
    /// `graph`, their row curves into the curves of the new columns: one
    /// history entry. Returns the columns "Row N", in the order of `rows`.
    fn transpose_in_one_entry(
        &mut self,
        rows: &[(NodeId, usize)],
        graph: Option<NodeId>,
        follow_rows: bool,
    ) -> Result<Vec<NodeId>, String> {
        let text = |error: SessionError| errors::session::error_message(&error);
        // A dialog of this application holds its own group open (an extension
        // opened on rows may say hello while it is): never nest in it, its
        // Cancel would take the transposition back.
        if self.plot_macro_open || self.analysis_rows_macro {
            return Err(text(SessionError::Command(CommandError::ForeignMacro(
                "begin_macro",
            ))));
        }
        // The transposition reads the Y columns only: the curve would lose the
        // point of this one without a word.
        if let Some((letter, name)) = x_prime_left_out(&self.snapshot.tree, rows) {
            return Err(tr!(
                "extension-row-x-prime-not-y",
                letter = letter,
                name = name
            ));
        }
        self.handle
            .begin_macro(MacroKind::TransposeRows)
            .map_err(text)?;
        let columns = self.transpose_and_replot(rows, graph, follow_rows);
        let closed = match &columns {
            Ok(_) => self.handle.end_macro(),
            Err(_) => self.handle.abort_macro(),
        };
        self.refresh();
        let columns = columns?;
        closed.map_err(text)?;
        self.notice(history_text(&HistoryLabel::Macro(MacroKind::TransposeRows)));
        self.warn_numbered_rows(rows);
        Ok(columns)
    }

    fn transpose_and_replot(
        &mut self,
        rows: &[(NodeId, usize)],
        graph: Option<NodeId>,
        follow_rows: bool,
    ) -> Result<Vec<NodeId>, String> {
        let text = |error: SessionError| errors::session::error_message(&error);
        for (source, rows) in rows_by_sheet(rows) {
            let command = transpose_command(&self.snapshot.tree, source, rows, follow_rows);
            self.handle.execute(command).map_err(text)?;
        }
        let tree = self.handle.snapshot().map_err(text)?.tree;
        let made = row_columns(&tree, rows).ok_or_else(|| tr!("status-analysis-no-series"))?;
        if let Some(graph) = graph {
            if let Some(NodeKind::Graph { spec, .. }) = tree.node(graph).map(|n| n.kind()) {
                let mut edited = spec.clone();
                let texts: Vec<_> = (0..edited.panels.len())
                    .map(|index| edited.legend_text_of(index).clone())
                    .collect();
                for (panel, legend) in edited.panels.iter_mut().zip(&texts) {
                    for series in &mut panel.series {
                        let sheet = tree.parent(series.y).ok().flatten();
                        let Some((x, y)) = rows
                            .iter()
                            .zip(&made)
                            .find(|((s, row), _)| Some(*s) == sheet && series.row == Some(*row))
                            .map(|(_, columns)| *columns)
                        else {
                            continue;
                        };
                        // An unnamed curve takes its name from the row it drew:
                        // the legend keeps it.
                        if series.name.is_empty() {
                            series.name = series_legend_label(&tree, series, legend);
                        }
                        series.row = None;
                        series.x = Some(x);
                        series.y = y;
                        series.x_error = None;
                        series.y_error = None;
                    }
                }
                self.handle
                    .execute(Command::SetPlotSpec {
                        graph,
                        spec: edited,
                    })
                    .map_err(text)?;
            }
        }
        Ok(made.into_iter().map(|(_, column)| column).collect())
    }

    /// #493: says which source sheets had no x'.
    fn warn_numbered_rows(&mut self, rows: &[(NodeId, usize)]) {
        let names = index_mode_sheets(&self.snapshot.tree, rows);
        if !names.is_empty() {
            self.warn(tr!(
                "extension-rows-numbered",
                count = names.len(),
                sheets = names.join(", ")
            ));
        }
    }

    /// The whole rows selected in `sheet`, which go before its columns: a
    /// selection of rows touches every column (#767).
    fn selected_rows_of(&self, sheet: NodeId) -> Vec<(NodeId, usize)> {
        let Some(selection) = self.selection.get(&sheet) else {
            return Vec::new();
        };
        if !selection.is_full_rows() {
            return Vec::new();
        }
        let count = self.row_count(sheet);
        selection
            .full_row_indices()
            .into_iter()
            .filter(|row| *row < count)
            .map(|row| (sheet, row))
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
        for request in effects.transpose {
            self.transpose_for_extension(request);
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
                let ctx = context(&self.snapshot, margins);
                self.extensions.attach(id, graph, &ctx);
            }
            Action::ExtensionDetach(id) => self.extensions.detach(id),
            Action::ExtensionUseSelection { id, sheet } => {
                let rows = self.selected_rows_of(sheet);
                let columns = self.selected_columns_of(sheet);
                if !rows.is_empty() {
                    effects.merge(self.extensions.set_rows(id, rows));
                } else if columns.is_empty() {
                    effects.warn.push(tr!("extension-use-selection-none"));
                } else {
                    let ctx = context(&self.snapshot, margins);
                    self.extensions.set_data(id, &columns, &ctx);
                }
            }
            Action::ExtensionChooseCurve { id, curve } => {
                let ctx = context(&self.snapshot, margins);
                effects.merge(self.extensions.choose_curve(id, curve, &ctx));
            }
            Action::ExtensionDrag { id, widget, value } => {
                let ctx = context(&self.snapshot, margins);
                self.extensions.drag(id, &widget, &value, &ctx);
            }
            Action::ExtensionRelease(id) => {
                let ctx = context(&self.snapshot, margins);
                self.extensions.commit(id, None, None, &ctx);
            }
            Action::ExtensionSetValue { id, widget, value } => {
                let ctx = context(&self.snapshot, margins);
                self.extensions
                    .commit(id, Some((widget.as_str(), &value)), None, &ctx);
            }
            Action::ExtensionButton { id, widget } => {
                let ctx = context(&self.snapshot, margins);
                self.extensions
                    .commit(id, None, Some(widget.as_str()), &ctx);
            }
            Action::ExtensionCancelDrag(id) => self.extensions.cancel_drag(id),
            Action::ExtensionUpdate(id) => {
                let ctx = context(&self.snapshot, margins);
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
                let ctx = context(&self.snapshot, margins);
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
        let rows = sheet.map(|s| self.selected_rows_of(s)).unwrap_or_default();
        let columns = sheet
            .filter(|_| rows.is_empty())
            .map(|s| self.selected_columns_of(s))
            .unwrap_or_default();
        let wake = self.extension_wake();
        let margins = self.object_manager_preferences.auto_margins();
        let ctx = context(&self.snapshot, margins);
        let interpreter = self.extension_interpreter(&path);
        match self.extensions.open(
            &path,
            interpreter.as_deref(),
            &ctx,
            &self.handle,
            wake,
            &columns,
        ) {
            Ok(id) => {
                // The panel is not known yet: the rows wait for its hello, so
                // nothing comes back to apply now.
                let waiting = self.extensions.set_rows(id, rows);
                self.apply_extension_effects(waiting);
                self.extensions.bring_to_front(id);
            }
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
                let ctx = context(&state.snapshot, margins);
                state.extensions.drain(&ctx)
            };
            let refresh = effects.refresh;
            state.apply_extension_effects(effects);
            if refresh {
                state.refresh();
            }
            let effects = {
                let ctx = context(&state.snapshot, margins);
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
