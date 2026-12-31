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
//! A sheet follows the X value of its rows (#784). A transposition the X
//! values refuse (grids that disagree, value present twice) is asked first:
//! "Follow row numbers instead", or nothing.
//!
//! The same module carries the update of a transposed sheet
//! (`Command::RecalculateTranspose`): without confirmation when it is only
//! out of date, with confirmation when a value of a column created by the
//! link has been edited (the edited values would be overwritten).

use std::collections::HashMap;

use stokesforge_commands::{Command, HistoryLabel, MacroKind};
use stokesforge_core::{
    spreadsheet_name, transpose_value_refusal, ColumnRole, CoreError, FollowMode, NodeId,
    SeriesRef, TransposeLink, Tree,
};

use super::{history_text, AppState};
use crate::analysis::{AnalysisForm, Preset};
use crate::errors;
use crate::extensions::Transposition;
use crate::tr;

/// A transposition refused by the X values (#784), waiting for the answer.
pub(super) struct FollowRowsOffer {
    /// The refusal, in words.
    message: String,
    /// What to run again, by row number.
    retry: FollowRowsRetry,
    /// What following row numbers does.
    hint: String,
    /// Whether an existing transposed sheet would switch.
    switches_existing: bool,
}

pub(super) enum FollowRowsRetry {
    Analysis {
        preset: Preset,
        rows: Vec<(NodeId, usize)>,
    },
    Extension(Transposition),
}

/// The command that transposes `rows` of `source`: by row number only if the
/// X values refuse them (#784), so that another sheet keeps its mode.
pub(super) fn transpose_command(
    tree: &Tree,
    source: NodeId,
    rows: Vec<usize>,
    follow_rows: bool,
) -> Command {
    if follow_rows && transpose_value_refusal(tree, source, &rows).is_some() {
        Command::TransposeRowsByNumber { source, rows }
    } else {
        Command::TransposeRows { source, rows }
    }
}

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
    /// What the columns follow (#784).
    pub follow: FollowMode,
    /// Why a followed X value cannot be read any more, whether the box is
    /// checked or not (#784). The sheet is then out of date.
    pub missing: Option<String>,
    /// Why the sheet cannot follow X values at all (#784): the choice is
    /// greyed. `None` if it can.
    pub value_blocked: Option<String>,
}

/// What the X columns say of the transposed sheets (#784), for one snapshot:
/// the banner asks several times per frame and each answer indexes them.
pub(super) struct TransposeXMemo {
    revision: stokesforge_session::Revision,
    epoch: u64,
    sheets: HashMap<NodeId, TransposeXFacts>,
}

#[derive(Clone)]
struct TransposeXFacts {
    missing: Option<CoreError>,
    value_blocked: Option<CoreError>,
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
    let mut found = HashMap::new();
    for (sheet, wanted) in rows_by_sheet(rows) {
        let (_, link) = tree.transposed_from(sheet)?;
        for (&row, column) in wanted.iter().zip(link.row_columns(tree, &wanted)) {
            found.insert((sheet, row), (link.x_column, column?));
        }
    }
    rows.iter().map(|key| found.get(key).copied()).collect()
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
        let facts = self.transpose_x_facts(sheet, link, state.stale);
        Some(TransposeInfo {
            source: link.source,
            source_name: tree.node(link.source)?.name().to_string(),
            stale: state.stale,
            modified: state.modified,
            auto: link.auto_recalc,
            auto_blocked,
            stuck,
            follow: link.follow,
            missing: facts
                .missing
                .map(|error| errors::model::error_message(&error)),
            value_blocked: facts
                .value_blocked
                .map(|error| errors::model::error_message(&error)),
        })
    }

    fn transpose_x_facts(
        &self,
        sheet: NodeId,
        link: &TransposeLink,
        stale: bool,
    ) -> TransposeXFacts {
        let (revision, epoch) = (self.snapshot.revision, self.snapshot.epoch);
        let mut memo = self.transpose_x_memo.borrow_mut();
        if !memo
            .as_ref()
            .is_some_and(|memo| memo.revision == revision && memo.epoch == epoch)
        {
            *memo = None;
        }
        let memo = memo.get_or_insert_with(|| TransposeXMemo {
            revision,
            epoch,
            sheets: HashMap::new(),
        });
        let tree = &self.snapshot.tree;
        memo.sheets
            .entry(sheet)
            .or_insert_with(|| TransposeXFacts {
                missing: stale.then(|| link.missing_value(tree)).flatten(),
                value_blocked: link.value_follow_refusal(tree),
            })
            .clone()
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
        if let Some(refusal) = self.value_refusal(rows) {
            self.offer_follow_rows(
                refusal,
                FollowRowsRetry::Analysis {
                    preset: preset.clone(),
                    rows: rows.to_vec(),
                },
            );
            return;
        }
        self.analyze_rows(preset, rows, false);
    }

    /// The refusal of the first sheet whose X values refuse `rows` (#784).
    pub(super) fn value_refusal(&self, rows: &[(NodeId, usize)]) -> Option<String> {
        rows_by_sheet(rows)
            .into_iter()
            .find_map(|(source, rows)| transpose_value_refusal(&self.snapshot.tree, source, &rows))
            .map(|error| errors::model::error_message(&error))
    }

    /// The sentence of the refusal that waits for "Follow row numbers
    /// instead" (#784).
    pub fn follow_rows_offer(&self) -> Option<&str> {
        self.pending_follow_rows
            .as_ref()
            .map(|offer| offer.message.as_str())
    }

    /// What "Follow row numbers instead" does: a transposed sheet that exists
    /// switches as a whole (#784).
    pub fn follow_rows_hint(&self) -> &str {
        self.pending_follow_rows
            .as_ref()
            .map_or("", |offer| offer.hint.as_str())
    }

    /// [`Self::follow_rows_hint`] when an existing sheet switches: the dialog
    /// then says it in its body too.
    pub fn follow_rows_switch(&self) -> Option<&str> {
        self.pending_follow_rows
            .as_ref()
            .filter(|offer| offer.switches_existing)
            .map(|offer| offer.hint.as_str())
    }

    /// The hint of an offer, and whether an existing sheet switches.
    fn describe_follow_rows(&self, retry: &FollowRowsRetry) -> (String, bool) {
        let rows = match retry {
            FollowRowsRetry::Analysis { rows, .. } => rows.as_slice(),
            FollowRowsRetry::Extension(request) => request.rows.as_slice(),
        };
        let tree = &self.snapshot.tree;
        let switched: Vec<String> = rows_by_sheet(rows)
            .into_iter()
            .filter(|(source, rows)| transpose_value_refusal(tree, *source, rows).is_some())
            .filter_map(|(source, _)| {
                let (sheet, _) = tree.transposed_from(source)?;
                Some(tree.node(sheet)?.name().to_string())
            })
            .collect();
        if switched.is_empty() {
            (tr!("transpose-follow-rows", "hint"), false)
        } else {
            let hint = tr!(
                "transpose-follow-rows",
                "hint-existing",
                count = switched.len(),
                sheet = switched.join(", ")
            );
            (hint, true)
        }
    }

    /// Drops the offer of a project that was replaced: it names its sheets.
    pub(super) fn drop_follow_rows_offer(&mut self) {
        let Some(offer) = self.pending_follow_rows.take() else {
            return;
        };
        if let FollowRowsRetry::Extension(request) = offer.retry {
            self.extensions.refuse(request.id, offer.message);
        }
    }

    pub(super) fn offer_follow_rows(&mut self, message: String, retry: FollowRowsRetry) {
        // One question at a time: an extension still waiting is told no.
        self.confirm_follow_rows(false);
        let (hint, switches_existing) = self.describe_follow_rows(&retry);
        self.pending_follow_rows = Some(FollowRowsOffer {
            message,
            retry,
            hint,
            switches_existing,
        });
    }

    /// Answer to "Follow row numbers instead".
    pub(super) fn confirm_follow_rows(&mut self, accept: bool) {
        let Some(offer) = self.pending_follow_rows.take() else {
            return;
        };
        match offer.retry {
            FollowRowsRetry::Analysis { preset, rows } if accept => {
                self.analyze_rows(&preset, &rows, true);
            }
            FollowRowsRetry::Analysis { .. } => {}
            FollowRowsRetry::Extension(request) if accept => {
                self.finish_extension_transposition(request, true);
            }
            FollowRowsRetry::Extension(request) => {
                self.refuse_extension_transposition(&request, offer.message);
            }
        }
    }

    fn analyze_rows(&mut self, preset: &Preset, rows: &[(NodeId, usize)], follow_rows: bool) {
        if self.handle.begin_macro(MacroKind::AnalyzeRows).is_err() {
            return;
        }
        for (source, rows) in rows_by_sheet(rows) {
            let command = transpose_command(&self.snapshot.tree, source, rows, follow_rows);
            self.execute(command);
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
            // #484, #784: refuse before asking to overwrite what the refusal
            // would keep anyway.
            let tree = &self.snapshot.tree;
            let refusal = tree.transpose_loop_refusal(sheet).or_else(|| {
                tree.transpose_link(sheet)
                    .and_then(|link| link.missing_value(tree))
            });
            if let Some(refusal) = refusal {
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
