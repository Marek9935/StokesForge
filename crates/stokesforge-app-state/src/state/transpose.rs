//! Analyze rows (#253): a row is transposed into a linked sheet, then its
//! column is analyzed with the column tools.
//!
//! The gesture (right-click of a "row" curve, Object Manager, Graph ›
//! Selection, workbook Analysis menu on whole rows) opens an undoable
//! `AnalyzeRows` group, creates or completes the transposed sheet
//! (`Command::TransposeRows`), then opens the analysis window on its
//! columns. The group stays open as long as the window is (it is modal):
//! Apply closes it with the calculation, Cancel aborts it and the sheet
//! never existed. The analysis itself has no rule of its own: the result
//! follows exactly the behavior of a column.
//!
//! The same module carries the update of a transposed sheet
//! (`Command::RecalculateTranspose`): without confirmation when it is only
//! out of date, with confirmation when a value of a column created by the
//! link has been edited (the edited values would be overwritten).

use stokesforge_commands::{Command, HistoryLabel, MacroKind};
use stokesforge_core::{spreadsheet_name, ColumnRole, CoreError, NodeId, SeriesRef, Tree};

use super::{history_text, AppState};
use crate::analysis::{AnalysisForm, Preset};
use crate::errors;
use crate::tr;

/// What the interface knows about a linked transposed sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransposeInfo {
    /// The source sheet.
    pub source: NodeId,
    /// Its name, as the transposed sheet cites it.
    pub source_name: String,
    /// The source is no longer worth what the link read.
    pub stale: bool,
    /// A value of a column created by the link has been edited.
    pub modified: bool,
    /// The box "Recalculate automatically" is checked (#463).
    pub auto: bool,
    /// Why the box cannot be checked now (the source calculates from this
    /// sheet): the sentence of its hover (S-G1). `None` if it can.
    pub auto_blocked: Option<String>,
    /// Why a followed sheet is out of date and cannot catch up (a source
    /// column has text or no x'): the sentence that names the column.
    pub stuck: Option<String>,
}

/// The rows of each source sheet, one `TransposeRows` each, in the order the
/// sheets first appear.
pub(super) fn rows_by_sheet(rows: &[(NodeId, usize)]) -> Vec<(NodeId, Vec<usize>)> {
    let mut sheets: Vec<(NodeId, Vec<usize>)> = Vec::new();
    for (sheet, row) in rows {
        match sheets.iter_mut().find(|(s, _)| s == sheet) {
            Some((_, wanted)) => wanted.push(*row),
            None => sheets.push((*sheet, vec![*row])),
        }
    }
    sheets
}

/// Once transposed: (x' column, "Row N" column) of each row, in order; `None`
/// if one is missing.
pub(super) fn row_columns(tree: &Tree, rows: &[(NodeId, usize)]) -> Option<Vec<(NodeId, NodeId)>> {
    rows.iter()
        .map(|(sheet, row)| {
            let (_, link) = tree.transposed_from(*sheet)?;
            let column = link.rows.iter().find(|r| r.row == *row)?.column;
            Some((link.x_column, column))
        })
        .collect()
}

/// The first column of the source sheets that a row curve draws and the
/// transposition leaves out: it has an x' but not the role Y (#767). Returns
/// its letter and its name.
pub(super) fn x_prime_left_out(tree: &Tree, rows: &[(NodeId, usize)]) -> Option<(String, String)> {
    rows_by_sheet(rows).into_iter().find_map(|(sheet, _)| {
        let columns = tree.children(sheet).ok()?;
        columns.iter().enumerate().find_map(|(position, id)| {
            let node = tree.node(*id)?;
            let meta = node.as_column()?.meta();
            (meta.role != ColumnRole::Y && meta.x_prime.is_some_and(f64::is_finite))
                .then(|| (spreadsheet_name(position), node.name().to_string()))
        })
    })
}

/// The names of the source sheets read without any x' (#493).
pub(super) fn index_mode_sheets(tree: &Tree, rows: &[(NodeId, usize)]) -> Vec<String> {
    rows_by_sheet(rows)
        .into_iter()
        .filter(|(sheet, _)| {
            tree.transposed_from(*sheet)
                .is_some_and(|(_, link)| link.is_index_mode())
        })
        .filter_map(|(sheet, _)| tree.node(sheet).map(|n| n.name().to_string()))
        .collect()
}

impl AppState {
    /// The state of the link of `sheet`, if it is a linked transposed sheet.
    pub fn transpose_info(&self, sheet: NodeId) -> Option<TransposeInfo> {
        let tree = &self.snapshot.tree;
        let link = tree.transpose_link(sheet)?;
        let state = link.state(tree);
        let auto_blocked = (!link.auto_recalc)
            .then(|| tree.transpose_check_refusal(sheet))
            .flatten()
            .and_then(|refusal| match refusal {
                CoreError::TransposeSourceReadsIt {
                    letter,
                    source_sheet,
                    transposed,
                } => Some(tr!(
                    "transpose-auto",
                    "disabled",
                    letter = letter.as_str(),
                    source = source_sheet.as_str(),
                    sheet = transposed.as_str()
                )),
                _ => None,
            });
        // Why a followed sheet cannot catch up (#463, T7): a source column it
        // cannot read (text, no x'), or a source column whose formula reads the
        // sheet (the follow pass skips a loop: the refused formula stays and its
        // column has no values).
        let stuck = (link.auto_recalc && state.stale && !state.modified)
            .then(|| {
                stokesforge_core::unfollowable_column(tree, link.source)
                    .map(|error| errors::model::error_message(&error))
                    .or_else(|| {
                        // #493, A5: the x' are gone; a followed sheet keeps its
                        // numbers until an explicit Recalculate.
                        link.lost_x_prime(tree).then(|| {
                            tr!(
                                "transpose-stuck-lost-x-prime",
                                source =
                                    tree.node(link.source).map(|n| n.name()).unwrap_or_default()
                            )
                        })
                    })
                    .or_else(|| {
                        tree.transpose_check_refusal(sheet)
                            .map(|error| errors::model::error_message(&error))
                    })
            })
            .flatten();
        Some(TransposeInfo {
            source: link.source,
            source_name: tree.node(link.source)?.name().to_string(),
            stale: state.stale,
            modified: state.modified,
            auto: link.auto_recalc,
            auto_blocked,
            stuck,
        })
    }

    /// The sheet whose update is waiting for confirmation to overwrite edited
    /// values.
    pub fn pending_transpose_relink(&self) -> Option<NodeId> {
        self.pending_transpose_relink
    }

    /// Opens the analysis on rows `(sheet, row)`: creates or completes the
    /// transposed sheet of each sheet (a single undoable group), then opens
    /// the window on the columns of the transposed one. A refusal (column
    /// without x', text column) is said in the status bar and leaves nothing
    /// behind.
    pub(super) fn open_row_analysis(&mut self, preset: &Preset, rows: &[(NodeId, usize)]) {
        self.abort_row_macro();
        if rows.is_empty() {
            self.fail(tr!("status-analysis-no-series"));
            return;
        }
        if self.handle.begin_macro(MacroKind::AnalyzeRows).is_err() {
            return;
        }
        for (source, rows) in rows_by_sheet(rows) {
            self.execute(Command::TransposeRows { source, rows });
            if self.gesture_failed() {
                let _ = self.handle.abort_macro();
                self.refresh();
                return;
            }
        }
        self.refresh();
        let tree = &self.snapshot.tree;
        // #493: the sheets read without any x' warn once, after the success.
        let index_sheets = index_mode_sheets(tree, rows);
        let series: Option<Vec<SeriesRef>> = row_columns(tree, rows).map(|columns| {
            columns
                .into_iter()
                .map(|(x, y)| SeriesRef {
                    x: Some(x),
                    y,
                    sigma: None,
                })
                .collect()
        });
        let Some(series) = series else {
            let _ = self.handle.abort_macro();
            self.refresh();
            self.fail(tr!("status-analysis-no-series"));
            return;
        };
        self.analysis = Some(AnalysisForm::new(preset, series));
        self.analysis_rows_macro = true;
        if !index_sheets.is_empty() {
            self.raise_no_x_prime(tr!(
                "alert-no-x-prime",
                count = index_sheets.len(),
                sheets = index_sheets.join(", ")
            ));
        }
    }

    /// Opens the "No x' Values" box (#493), twin of the low R² one. It takes
    /// the single alert slot unless a failure waits there (a low R² box is
    /// replaced: its badge in the status bar keeps saying it).
    fn raise_no_x_prime(&mut self, message: String) {
        if self
            .alert
            .as_ref()
            .is_some_and(|alert| alert.kind != super::AlertKind::LowRSquared)
        {
            return;
        }
        self.alert = Some(super::Alert {
            kind: super::AlertKind::NoXPrime,
            message,
        });
    }

    /// Can the "No x' Values" box cancel the analysis? Only while the window of
    /// a row analysis is open (`analysis_rows_macro`).
    pub fn row_analysis_cancellable(&self) -> bool {
        self.analysis_rows_macro
    }

    /// Runs `RecalculateTranspose`; when it switches a sheet that read real x'
    /// to the column numbers (#493, A5), says so.
    fn run_recalculate_transpose(&mut self, sheet: NodeId) {
        let lost = self
            .snapshot
            .tree
            .transpose_link(sheet)
            .is_some_and(|link| link.lost_x_prime(&self.snapshot.tree));
        let names = lost.then(|| {
            let tree = &self.snapshot.tree;
            let source = tree
                .transpose_link(sheet)
                .and_then(|link| tree.node(link.source))
                .map(|n| n.name().to_string())
                .unwrap_or_default();
            let transposed = tree
                .node(sheet)
                .map(|n| n.name().to_string())
                .unwrap_or_default();
            (source, transposed)
        });
        self.execute(Command::RecalculateTranspose { sheet });
        if let Some((source, transposed)) = names {
            if !self.gesture_failed() {
                self.raise_no_x_prime(tr!(
                    "alert-no-x-prime-recalculated",
                    source = source,
                    transposed = transposed
                ));
            }
        }
    }

    /// Closes the `AnalyzeRows` group: the analysis has just been validated.
    pub(super) fn end_row_macro(&mut self) {
        if !std::mem::take(&mut self.analysis_rows_macro) {
            return;
        }
        match self.handle.end_macro() {
            Ok(_) => self.notice(history_text(&HistoryLabel::Macro(MacroKind::AnalyzeRows))),
            Err(err) => self.fail(errors::session::error_message(&err)),
        }
        self.refresh();
    }

    /// Aborts the `AnalyzeRows` group: the window is closed without analysis,
    /// the transposed sheet created for it disappears.
    pub(super) fn abort_row_macro(&mut self) {
        if !std::mem::take(&mut self.analysis_rows_macro) {
            return;
        }
        let _ = self.handle.abort_macro();
        self.refresh();
    }

    /// "Recalculate" of a transposed sheet: right away if it is only out of
    /// date, after confirmation if edited values would be overwritten.
    pub(super) fn recalculate_transpose(&mut self, sheet: NodeId) {
        let Some(info) = self.transpose_info(sheet) else {
            self.fail(tr!("status-transpose-not-linked"));
            return;
        };
        if info.modified {
            // #484: refuse before asking to overwrite what the refusal would
            // keep anyway.
            if let Some(refusal) = self.snapshot.tree.transpose_loop_refusal(sheet) {
                self.fail(errors::model::error_message(&refusal));
                return;
            }
            self.pending_transpose_relink = Some(sheet);
            return;
        }
        self.run_recalculate_transpose(sheet);
    }

    /// Answer to the confirmation of the update.
    pub(super) fn confirm_transpose_relink(&mut self, accept: bool) {
        let Some(sheet) = self.pending_transpose_relink.take() else {
            return;
        };
        if accept {
            self.run_recalculate_transpose(sheet);
        }
    }
}
