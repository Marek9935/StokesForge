//! The pick mode (#630): the analysis window steps aside, the person browses
//! the project and clicks a column of any workbook, and the window comes back
//! with the column filled.
//!
//! The mode is generic on purpose: [`PickMode`] carries a [`PickPurpose`], and
//! only "an auxiliary column of the analysis" exists today. A later purpose
//! (pick a workbook, a sheet) adds a variant and a verdict, nothing else.
//!
//! While the mode is on, navigation works (the sheet tabs, and in the shell the
//! Project Manager, the window tabs, scrolling, moving and resizing windows) and
//! nothing edits the project: [`pick_allows`] is the whitelist, every other
//! action is refused here, in [`AppState::dispatch`], whatever window it came
//! from, and counted in [`AppState::pick_refusal_count`] so that each window
//! can flash its frame. The mode takes a snapshot of what navigation can move in
//! this state (the sheet shown by each workbook); the shell takes its own of
//! the windows. Both are given back when the mode ends.

use std::collections::HashMap;

use stokesforge_core::NodeId;

use super::{Action, AppState};
use crate::analysis::{aux_for, aux_pick_verdict, reference_label, AuxRefusal};
use crate::tr;

/// What the picked node is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickPurpose {
    /// The reference column of a correction or the instrument response of a
    /// deconvolution: the auxiliary column of the analysis form.
    AuxColumn,
}

/// The mode, while it is on.
#[derive(Debug, Clone)]
pub struct PickMode {
    purpose: PickPurpose,
    selected: Option<NodeId>,
    /// The sheet each workbook showed when the mode started.
    sheets: HashMap<NodeId, NodeId>,
}

impl PickMode {
    /// What the pick is for.
    #[must_use]
    pub fn purpose(&self) -> PickPurpose {
        self.purpose
    }

    /// The node selected so far (not yet confirmed).
    #[must_use]
    pub fn selected(&self) -> Option<NodeId> {
        self.selected
    }
}

/// Does the pick mode let `action` through? Navigation and the pick itself;
/// what the application remembers about its own windows (never the project).
#[must_use]
pub fn pick_allows(action: &Action) -> bool {
    matches!(
        action,
        Action::StartAuxPick
            | Action::SelectPickColumn(_)
            | Action::ConfirmPick
            | Action::PickColumnNow(_)
            | Action::CancelPick
            | Action::SelectSheet(_)
            | Action::RememberPanelLayout(_)
            | Action::RememberMainWindow(_)
            | Action::RememberDialogGeometry { .. }
            | Action::DismissAlert
            | Action::Quit { .. }
    )
}

impl AppState {
    /// The pick mode, if it is on.
    #[must_use]
    pub fn pick_mode(&self) -> Option<&PickMode> {
        self.pick.as_ref()
    }

    /// Is the pick mode on?
    #[must_use]
    pub fn picking(&self) -> bool {
        self.pick.is_some()
    }

    /// How many gestures the mode has refused so far: a window flashes its
    /// frame when this moves.
    #[must_use]
    pub fn pick_refusal_count(&self) -> u64 {
        self.pick_refusals
    }

    /// The shell refused a gesture no action carries (a window's Close or
    /// Reattach, the cross of an OS window) while the mode is on: counted like
    /// a refused action, so every window flashes its frame.
    pub fn note_pick_refusal(&mut self) {
        if self.pick.is_some() {
            self.pick_refusals += 1;
        }
    }

    /// May `node` be picked? `Ok` or the reason it is refused (its tooltip).
    /// Without the mode, nothing is acceptable.
    pub fn pick_verdict(&self, node: NodeId) -> Result<(), AuxRefusal> {
        let (Some(pick), Some(form)) = (&self.pick, &self.analysis) else {
            return Err(AuxRefusal::NotAColumn);
        };
        match pick.purpose {
            PickPurpose::AuxColumn => {
                aux_pick_verdict(&self.snapshot.tree, &form.series, form.editing, node).map(|_| ())
            }
        }
    }

    /// The sentence of the hint: what is picked and where.
    #[must_use]
    pub fn pick_prompt(&self) -> String {
        match self.analysis.as_ref().map(|form| form.kind) {
            Some(stokesforge_analysis::ops::OperationKind::Correct) => {
                tr!("analysis-pick-prompt-reference")
            }
            _ => tr!("analysis-pick-prompt-response"),
        }
    }

    /// The label of the selected node, as the field will show it.
    #[must_use]
    pub fn pick_selected_text(&self) -> Option<String> {
        let selected = self.pick.as_ref()?.selected?;
        let form = self.analysis.as_ref()?;
        let tree = &self.snapshot.tree;
        Some(reference_label(
            tree,
            &aux_for(tree, selected),
            &form.series,
        ))
    }

    /// Starts the mode from the analysis window. Nothing happens without a
    /// form that takes an auxiliary column.
    pub(super) fn start_aux_pick(&mut self) {
        if self.pick.is_some() || !self.analysis.as_ref().is_some_and(|f| f.needs_aux()) {
            return;
        }
        self.pick = Some(PickMode {
            purpose: PickPurpose::AuxColumn,
            selected: None,
            sheets: self.selected_sheets.clone(),
        });
    }

    /// A click on a column: it becomes the selection if it is acceptable.
    pub(super) fn select_pick_column(&mut self, node: NodeId) {
        if self.pick_verdict(node).is_err() {
            return;
        }
        if let Some(pick) = self.pick.as_mut() {
            pick.selected = Some(node);
        }
    }

    /// "Use This Column": the selection goes into the form, the mode ends.
    pub(super) fn confirm_pick(&mut self) {
        let Some(node) = self.pick.as_ref().and_then(|pick| pick.selected) else {
            return;
        };
        self.use_picked(node);
    }

    /// A double click on a column letter: that column, at once.
    pub(super) fn pick_column_now(&mut self, node: NodeId) {
        if self.pick.is_some() && self.pick_verdict(node).is_ok() {
            self.use_picked(node);
        }
    }

    fn use_picked(&mut self, node: NodeId) {
        let tree = self.snapshot.tree.clone();
        if let Some(form) = self.analysis.as_mut() {
            form.aux = Some(aux_for(&tree, node));
        }
        self.end_pick();
    }

    /// Esc: the mode ends and the form comes back as it was.
    pub(super) fn cancel_pick(&mut self) {
        self.end_pick();
    }

    /// Ends the mode and gives back the sheet each workbook showed.
    pub(super) fn end_pick(&mut self) {
        if let Some(pick) = self.pick.take() {
            self.selected_sheets = pick.sheets;
        }
    }
}
