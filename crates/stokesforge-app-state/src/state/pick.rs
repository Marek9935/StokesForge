//! The pick mode (#630): the analysis window steps aside, the person browses
//! the project and clicks a column of any workbook, and the window comes back
//! with the column filled.
//!
//! The mode is generic on purpose: [`PickMode`] carries a [`PickPurpose`]: "an
//! auxiliary column of the analysis" or "the reference of a row of a linear
//! combination" (#644). A later purpose (pick a workbook, a sheet) adds a
//! variant and a verdict, nothing else.
//!
//! While the mode is on, navigation works (the sheet tabs, and in the shell the
//! Project Manager, the window tabs, scrolling, moving and resizing windows) and
//! nothing edits the project: [`pick_allows`] is the whitelist, every other
//! action is refused here, in [`AppState::dispatch`], whatever window it came
//! from, and counted in [`AppState::pick_refusal_count`] so that each window
//! can flash its frame. Nothing is given back when the mode ends: the windows,
//! the sheets and the scroll stay where the person left them.

use stokesforge_core::NodeId;

use super::{Action, AppState};
use crate::analysis::{aux_for, aux_pick_verdict, reference_label, AuxRefusal};
use crate::tr;
use stokesforge_analysis::ops::MAX_REFERENCES;

/// What the picked node is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickPurpose {
    /// The reference column of a correction or the instrument response of a
    /// deconvolution: the auxiliary column of the analysis form.
    AuxColumn,
    /// A reference of a linear combination (#644): the column goes into this
    /// row of the form. Ctrl+click adds rows instead and keeps picking.
    Reference { row: usize },
}

/// The mode, while it is on.
#[derive(Debug, Clone)]
pub struct PickMode {
    purpose: PickPurpose,
    /// The selected columns, in column order: one after a click, several after a
    /// Shift+click or a drag across the letters while picking references.
    columns: Vec<NodeId>,
    /// The column last selected by a plain click: where a Shift+click starts.
    anchor: Option<NodeId>,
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
        self.columns.last().copied()
    }

    /// Every selected column, in column order.
    #[must_use]
    pub fn columns(&self) -> &[NodeId] {
        &self.columns
    }

    /// The column last selected by a plain click.
    #[must_use]
    pub fn anchor(&self) -> Option<NodeId> {
        self.anchor
    }
}

/// Does the pick mode let `action` through? Navigation and the pick itself;
/// what the application remembers about its own windows (never the project).
#[must_use]
pub fn pick_allows(action: &Action) -> bool {
    matches!(
        action,
        Action::StartAuxPick
            | Action::StartReferencePick(_)
            | Action::PickColumnAdd(_)
            | Action::SelectPickColumn(_)
            | Action::SelectPickRange { .. }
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

    /// Is `column` the column selected by the pick mode? The grid then paints it
    /// like a column selected by a click on its letter (#630): the same fill, the
    /// same header, no colour of its own.
    #[must_use]
    pub fn pick_selects(&self, column: NodeId) -> bool {
        self.pick
            .as_ref()
            .is_some_and(|pick| pick.columns.contains(&column))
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
            PickPurpose::Reference { row } => {
                aux_pick_verdict(&self.snapshot.tree, &form.series, form.editing, node)?;
                if form.reference_in_use(node, Some(row)) {
                    return Err(AuxRefusal::ReferenceUsed);
                }
                Ok(())
            }
        }
    }

    /// May `node` be added as a new reference by a Ctrl+click? As
    /// [`Self::pick_verdict`], and a row must be left: the target row when it is
    /// still empty, otherwise room under the cap.
    pub fn pick_add_verdict(&self, node: NodeId) -> Result<(), AuxRefusal> {
        let (Some(pick), Some(form)) = (&self.pick, &self.analysis) else {
            return Err(AuxRefusal::NotAColumn);
        };
        let PickPurpose::Reference { row } = pick.purpose else {
            return self.pick_verdict(node);
        };
        // A column already in the target row is refused like in any other row:
        // the target is not "except" here, this click adds, it does not replace.
        aux_pick_verdict(&self.snapshot.tree, &form.series, form.editing, node)?;
        if form.reference_in_use(node, None) {
            return Err(AuxRefusal::ReferenceUsed);
        }
        let target_empty = form.references.get(row).is_some_and(Option::is_none);
        if !target_empty && form.references.len() >= MAX_REFERENCES {
            return Err(AuxRefusal::ReferenceLimit);
        }
        Ok(())
    }

    /// Is the mode picking the references of a linear combination?
    #[must_use]
    pub fn picking_references(&self) -> bool {
        self.pick
            .as_ref()
            .is_some_and(|pick| matches!(pick.purpose, PickPurpose::Reference { .. }))
    }

    /// The row the pick fills, while the mode picks a reference.
    #[must_use]
    pub fn pick_reference_row(&self) -> Option<usize> {
        match self.pick.as_ref()?.purpose {
            PickPurpose::Reference { row } => Some(row),
            PickPurpose::AuxColumn => None,
        }
    }

    /// The sentence of the hint under the prompt: how the mode ends.
    #[must_use]
    pub fn pick_escape_text(&self) -> String {
        if self.picking_references() {
            tr!("analysis-pick-escape-done")
        } else {
            tr!("analysis-pick-escape")
        }
    }

    /// The column a Shift+click starts from: the one last selected by a plain
    /// click.
    #[must_use]
    pub fn pick_anchor(&self) -> Option<NodeId> {
        self.pick.as_ref()?.anchor
    }

    /// Is more than one column selected? The hint then says "Use These Columns".
    #[must_use]
    pub fn pick_selects_many(&self) -> bool {
        self.pick
            .as_ref()
            .is_some_and(|pick| pick.columns.len() > 1)
    }

    /// The sentence of the hint: what is picked and where.
    #[must_use]
    pub fn pick_prompt(&self) -> String {
        if let Some(row) = self.pick_reference_row() {
            return tr!(
                "analysis-pick-prompt-references",
                index = i64::try_from(row + 1).unwrap_or(i64::MAX)
            );
        }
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
        let pick = self.pick.as_ref()?;
        let selected = pick.selected()?;
        if pick.columns.len() > 1 {
            return Some(tr!(
                "analysis-pick-selected-count",
                count = i64::try_from(pick.columns.len()).unwrap_or(i64::MAX)
            ));
        }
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
            columns: Vec::new(),
            anchor: None,
        });
    }

    /// "Pick in Workbook" on a row of a linear combination: the mode starts,
    /// filling that row.
    pub(super) fn start_reference_pick(&mut self, row: usize) {
        let Some(form) = self.analysis.as_ref() else {
            return;
        };
        if self.pick.is_some() || !form.needs_references() || row >= form.references.len() {
            return;
        }
        self.pick = Some(PickMode {
            purpose: PickPurpose::Reference { row },
            columns: Vec::new(),
            anchor: None,
        });
    }

    /// A Ctrl+click on a column while picking references: one more reference,
    /// and the mode goes on. The target row takes the first column while it is
    /// empty; every other one adds a row, which becomes the target. Without
    /// reference rows to fill (the pick of an auxiliary column) it is a plain
    /// click.
    pub(super) fn pick_column_add(&mut self, node: NodeId) {
        let Some(PickPurpose::Reference { row }) = self.pick.as_ref().map(|pick| pick.purpose)
        else {
            self.select_pick_column(node);
            return;
        };
        if self.pick_add_verdict(node).is_err() {
            return;
        }
        let aux = aux_for(&self.snapshot.tree, node);
        let Some(form) = self.analysis.as_mut() else {
            return;
        };
        let target = if form.references.get(row).is_some_and(Option::is_none) {
            row
        } else {
            match form.add_reference_row() {
                Some(added) => added,
                None => return,
            }
        };
        form.references[target] = Some(aux);
        if let Some(pick) = self.pick.as_mut() {
            pick.purpose = PickPurpose::Reference { row: target };
            pick.columns.clear();
            pick.anchor = None;
        }
    }

    /// A click on a column: it becomes the selection if it is acceptable.
    pub(super) fn select_pick_column(&mut self, node: NodeId) {
        if self.pick_verdict(node).is_err() {
            return;
        }
        if let Some(pick) = self.pick.as_mut() {
            pick.columns = vec![node];
            pick.anchor = Some(node);
        }
    }

    /// A Shift+click or a drag across the letters (#644): the columns from
    /// `from` to `to` of the sheet of `to`, in column order, become the
    /// selection when the mode picks references; the acceptable ones only, the
    /// others are left out silently. The anchor stays. For any other purpose it
    /// is a plain click on `to`.
    pub(super) fn select_pick_range(&mut self, from: NodeId, to: NodeId) {
        if !self.picking_references() {
            self.select_pick_column(to);
            return;
        }
        let tree = &self.snapshot.tree;
        let Some(sheet) = tree.parent(to).ok().flatten() else {
            return;
        };
        let all = self.sheet_column_ids(sheet);
        let (Some(a), Some(b)) = (
            all.iter().position(|c| *c == from),
            all.iter().position(|c| *c == to),
        ) else {
            // The start is in another sheet: only the clicked column.
            self.select_pick_column(to);
            return;
        };
        let range: Vec<NodeId> = all[a.min(b)..=a.max(b)]
            .iter()
            .copied()
            .filter(|column| self.pick_verdict(*column).is_ok())
            .collect();
        if let Some(pick) = self.pick.as_mut() {
            pick.columns = range;
        }
    }

    /// "Use This Column" / "Use These Columns": the selection goes into the
    /// form, the mode ends. A range of references goes in one row per usable
    /// column, in column order (see [`Self::use_range`]).
    pub(super) fn confirm_pick(&mut self) {
        let Some(pick) = self.pick.as_ref() else {
            return;
        };
        match (pick.columns.as_slice(), pick.purpose) {
            ([], _) => {}
            ([node], _) | ([.., node], PickPurpose::AuxColumn) => {
                let node = *node;
                self.use_picked(node);
            }
            (columns, PickPurpose::Reference { .. }) => {
                let columns = columns.to_vec();
                self.use_range(&columns);
            }
        }
    }

    /// Several references at once: the first usable column fills the target row,
    /// the next ones are appended as new rows, like Ctrl+click. A refused column
    /// is skipped. Past [`MAX_REFERENCES`] rows the rest is not added and the
    /// refusal is counted (the windows flash): the mode then goes on, empty, so
    /// that the flash and the reason are seen.
    fn use_range(&mut self, columns: &[NodeId]) {
        let Some(PickPurpose::Reference { row }) = self.pick.as_ref().map(|pick| pick.purpose)
        else {
            return;
        };
        let mut filled = false;
        let mut capped = false;
        for node in columns {
            if !filled {
                if self.pick_verdict(*node).is_err() {
                    continue;
                }
                let aux = aux_for(&self.snapshot.tree, *node);
                if let Some(slot) = self
                    .analysis
                    .as_mut()
                    .and_then(|form| form.references.get_mut(row))
                {
                    *slot = Some(aux);
                    filled = true;
                }
                continue;
            }
            match self.pick_add_verdict(*node) {
                Ok(()) => self.pick_column_add(*node),
                Err(AuxRefusal::ReferenceLimit) => {
                    capped = true;
                    break;
                }
                Err(_) => {}
            }
        }
        if capped {
            self.pick_refusals += 1;
            if let Some(pick) = self.pick.as_mut() {
                pick.columns.clear();
                pick.anchor = None;
            }
        } else {
            self.end_pick();
        }
    }

    /// A double click on a column letter: that column, at once.
    pub(super) fn pick_column_now(&mut self, node: NodeId) {
        if self.pick.is_some() && self.pick_verdict(node).is_ok() {
            self.use_picked(node);
        }
    }

    fn use_picked(&mut self, node: NodeId) {
        let tree = self.snapshot.tree.clone();
        let purpose = self.pick.as_ref().map(|pick| pick.purpose);
        if let Some(form) = self.analysis.as_mut() {
            match purpose {
                Some(PickPurpose::Reference { row }) => {
                    if let Some(slot) = form.references.get_mut(row) {
                        *slot = Some(aux_for(&tree, node));
                    }
                }
                _ => form.aux = Some(aux_for(&tree, node)),
            }
        }
        self.end_pick();
    }

    /// Esc: the mode ends and the form comes back as it was.
    pub(super) fn cancel_pick(&mut self) {
        self.end_pick();
    }

    /// Ends the mode; what navigation moved stays as it is.
    pub(super) fn end_pick(&mut self) {
        self.pick = None;
    }
}
