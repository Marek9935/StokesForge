//! The information window that opens after a deletion, with two answers:
//! `Close` does nothing, `Undo` undoes the gesture. One window, one slot, two
//! contents:
//! - "Column used by a calculation" (#306): columns (or a sheet, a workbook)
//!   that a calculation reads were deleted;
//! - "Transposed sheet affected" (#773): cells were deleted at or above a row
//!   that a followed transposed sheet reads. A sheet is a table: a row has no
//!   identity, only a number, and nothing tracks it.
//!
//! The gesture is never blocked nor confirmed beforehand: it stays undoable
//! (invariant 1), the list is computed on the tree from **before** (a deleted
//! column has no name any more) and the window opens afterwards, only if the
//! gesture succeeded. The texts are `tr!` here, never in the crates below.
//!
//! For the columns read: four kinds of readers, and a single exclusion:
//! - a **formula** column, of any sheet (#403), that reads a deleted column
//!   (#321: a formula keeps columns by identifier, the following letters no
//!   longer slide; the formula displays `#REF`);
//! - an **analysis calculation** one of whose series (X, Y, σ) is a deleted
//!   column. The hidden reference of a correction (`aux`) does not count: it
//!   is a copy. A calculation whose output column disappears with the
//!   gesture does not count either: it disappears with it.
//!
//! The stored text of a formula is never rewritten
//! (`docs/data-model.md`): the displayed letters follow the columns.

use std::collections::BTreeSet;

use stokesforge_analysis::ops::OperationKind;
use stokesforge_commands::HistoryLabel;
use stokesforge_core::{Column, ColumnRole, Node, NodeId, NodeKind, Tree};

use super::{AppState, RECALC_WAIT};
use crate::analysis::kind_title;
use crate::tr;

/// The answer to the Ctrl+Shift+C question about formula columns (#306).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullColumnsCopy {
    /// Copies the values; the Formula row stays empty.
    Values,
    /// Also copies the formulas.
    Formulas,
    /// Copies nothing.
    Cancel,
}

/// A reader of a deleted column, as data: the text is made at display time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ColumnUser {
    /// A formula column, named by its short name (same sheet as a deleted
    /// column) or by `[Workbook]Sheet!Column` (another sheet, #403).
    Formula { name: String },
    /// An analysis calculation: its family and its first output column,
    /// named `[Workbook]Sheet!Column` (or by its short name in the sheet of a
    /// deleted column).
    Calculation {
        kind: OperationKind,
        output: Option<String>,
    },
}

/// A followed transposed sheet whose rows now read other data (#773).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ShiftedSheet {
    /// `[Workbook]Sheet`.
    sheet: String,
    /// The names of its "Row N" columns touched, by row number.
    rows: Vec<String>,
}

/// What the window lists.
#[derive(Debug, Clone)]
enum NoticeBody {
    ColumnsRead(Vec<ColumnUser>),
    RowsShifted(Vec<ShiftedSheet>),
}

/// The open window: what it lists, and the undo label of **this** gesture,
/// so that `Undo` undoes nothing else.
#[derive(Debug, Clone)]
pub(super) struct ColumnUseNotice {
    body: NoticeBody,
    undo_label: Option<HistoryLabel>,
    /// The recalculation outlasted the command wait: the snapshot does not
    /// hold the label of this gesture yet, it is read when it catches up.
    label_pending: bool,
}

/// The columns (data sheets) under `ids`, `ids` included.
pub(super) fn columns_under(tree: &Tree, ids: &[NodeId]) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = ids.iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(node) = tree.node(id) else {
            continue;
        };
        if node.as_column().is_some() {
            out.push(id);
        }
        if let Ok(children) = tree.children(id) {
            stack.extend(children.iter().rev().copied());
        }
    }
    out
}

/// Who reads the `deleted` columns (to compute **before** the deletion).
pub(super) fn column_users(tree: &Tree, deleted: &[NodeId]) -> Vec<ColumnUser> {
    let gone: BTreeSet<NodeId> = deleted.iter().copied().collect();
    let mut users = Vec::new();
    // Formula columns, in every sheet of the project (#403: a formula reads
    // columns of other sheets too). Named by their short name in a sheet that
    // loses a column, by their full path elsewhere.
    let losing: BTreeSet<NodeId> = deleted
        .iter()
        .filter_map(|&c| tree.node(c).and_then(Node::parent))
        .collect();
    let mut sheets: Vec<NodeId> = tree
        .iter()
        .filter(|(_, node)| node.kind().is_worksheet())
        .map(|(id, _)| id)
        .collect();
    sheets.sort();
    for sheet in sheets {
        let Ok(columns) = tree.children(sheet) else {
            continue;
        };
        for &column in columns {
            if gone.contains(&column) {
                continue;
            }
            let Some(node) = tree.node(column) else {
                continue;
            };
            let Some(formula) = node.as_column().and_then(|c| c.meta().formula.as_ref()) else {
                continue;
            };
            if formula.columns().iter().any(|read| gone.contains(read)) {
                let name = if losing.contains(&sheet) {
                    node.name().to_string()
                } else {
                    column_path(tree, column).unwrap_or_else(|| node.name().to_string())
                };
                users.push(ColumnUser::Formula { name });
            }
        }
    }
    // Calculs d'analyse.
    for calculation in tree.calculations().values() {
        let reads = calculation.series.iter().any(|s| {
            s.x.iter()
                .chain(std::iter::once(&s.y))
                .chain(s.sigma.iter())
                .any(|c| gone.contains(c))
        });
        let output_gone = calculation
            .outputs
            .iter()
            .any(|o| o.column.is_some_and(|c| gone.contains(&c)));
        if !reads || output_gone {
            continue;
        }
        let output = calculation
            .outputs
            .iter()
            .find_map(|o| o.column)
            .and_then(|c| column_path(tree, c));
        users.push(ColumnUser::Calculation {
            kind: calculation.operation.kind(),
            output,
        });
    }
    users
}

/// `[Workbook]Sheet!Column`, `None` if the column has no sheet.
fn column_path(tree: &Tree, column: NodeId) -> Option<String> {
    let node = tree.node(column)?;
    let sheet = sheet_path(tree, node.parent()?)?;
    Some(format!("{sheet}!{}", node.name()))
}

/// `[Workbook]Sheet`, `None` if `sheet` is not a sheet of a workbook.
fn sheet_path(tree: &Tree, sheet: NodeId) -> Option<String> {
    let node = tree.node(sheet)?;
    let book = tree.node(node.parent()?)?;
    (matches!(node.kind(), NodeKind::Worksheet { .. }))
        .then(|| format!("[{}]{}", book.name(), node.name()))
}

/// The columns of `source` whose cells end up in a transposed row: the Y
/// columns without formula, and what the Y formula columns read, step by
/// step, **inside that sheet** (a chain through another sheet is a documented
/// limit). A formula column is never one of them: its cells are computed.
fn row_feeders(tree: &Tree, source: NodeId) -> BTreeSet<NodeId> {
    let mut stack: Vec<NodeId> = tree
        .children(source)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|&id| {
            tree.node(id)
                .and_then(Node::as_column)
                .is_some_and(|c| c.meta().role == ColumnRole::Y)
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut feeders = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) || tree.parent(id).ok().flatten() != Some(source) {
            continue;
        }
        let Some(column) = tree.node(id).and_then(Node::as_column) else {
            continue;
        };
        match column.meta().formula.as_ref() {
            None => {
                feeders.insert(id);
            }
            Some(formula) => {
                if let Ok(compiled) = formula.compile() {
                    stack.extend(tree.formula_inputs(id, formula, &compiled).dependencies());
                }
            }
        }
    }
    feeders
}

/// The followed transposed sheets whose data change when the cells of
/// `columns` from row `at` on move up (#773), to compute **before** the
/// deletion. No value is compared: the recalculation may not have run.
pub(super) fn shifted_rows(
    tree: &Tree,
    source: NodeId,
    columns: &[NodeId],
    at: usize,
) -> Vec<ShiftedSheet> {
    let feeders = row_feeders(tree, source);
    // The longest deleted column that feeds the rows: a row beyond its end
    // has no cell to lose.
    let reach = columns
        .iter()
        .filter(|id| feeders.contains(id))
        .filter_map(|&id| tree.node(id).and_then(Node::as_column))
        .map(Column::len)
        .max()
        .unwrap_or(0);
    tree.transposes()
        .iter()
        .filter(|(_, link)| link.source == source && link.auto_recalc && !link.state(tree).modified)
        .filter_map(|(&sheet, link)| {
            let mut rows: Vec<(usize, String)> = link
                .rows
                .iter()
                // A column that follows an X value reads it wherever it went
                // (#784): only a row number is shifted.
                .filter(|r| r.value.is_none() && at <= r.row && r.row < reach)
                .filter_map(|r| {
                    let node = tree.node(r.column)?;
                    node.as_column()?;
                    Some((r.row, node.name().to_string()))
                })
                .collect();
            rows.sort();
            if rows.is_empty() {
                return None;
            }
            Some(ShiftedSheet {
                sheet: sheet_path(tree, sheet)?,
                rows: rows.into_iter().map(|(_, name)| name).collect(),
            })
        })
        .collect()
}

impl AppState {
    /// The columns read, computed before the gesture: `ids` are the deleted
    /// nodes (columns, sheets, workbooks).
    pub(super) fn column_users_before(&self, ids: &[NodeId]) -> Vec<ColumnUser> {
        let tree = &self.snapshot.tree;
        column_users(tree, &columns_under(tree, ids))
    }

    /// Opens the window after a successful gesture that orphaned `users`.
    /// Nothing if the list is empty or if the gesture failed.
    pub(super) fn open_column_use(&mut self, users: Vec<ColumnUser>) {
        if !users.is_empty() {
            self.open_notice(NoticeBody::ColumnsRead(users));
        }
    }

    /// Opens the window after a successful deletion of cells that moved the
    /// data read by `sheets` (#773).
    pub(super) fn open_row_shift(&mut self, sheets: Vec<ShiftedSheet>) {
        if !sheets.is_empty() {
            self.open_notice(NoticeBody::RowsShifted(sheets));
        }
    }

    fn open_notice(&mut self, body: NoticeBody) {
        if self.gesture_failed() {
            return;
        }
        self.column_use = Some(ColumnUseNotice {
            body,
            undo_label: self.snapshot.history.undo_label.clone(),
            label_pending: self.recalc_since.is_some(),
        });
    }

    /// The recalculation of a gesture is over: reads its undo label if the
    /// window was waiting for it. A stopped recalculation has undone the
    /// gesture, so there is nothing left to say.
    pub(super) fn column_use_caught_up(&mut self, stopped: bool) {
        let Some(notice) = self.column_use.as_mut().filter(|n| n.label_pending) else {
            return;
        };
        if stopped {
            self.column_use = None;
        } else {
            notice.undo_label = self.snapshot.history.undo_label.clone();
            notice.label_pending = false;
        }
    }

    /// The lines of the window after a deletion, open or not.
    pub fn column_use_lines(&self) -> Option<Vec<String>> {
        let notice = self.column_use.as_ref()?;
        Some(match &notice.body {
            NoticeBody::ColumnsRead(users) => users
                .iter()
                .map(|user| match user {
                    ColumnUser::Formula { name } => {
                        tr!("column-use-formula", name = name.as_str())
                    }
                    ColumnUser::Calculation {
                        kind,
                        output: Some(output),
                    } => tr!(
                        "column-use-calculation",
                        kind = kind_title(*kind),
                        output = output.as_str()
                    ),
                    ColumnUser::Calculation { kind, output: None } => {
                        tr!("column-use-calculation-bare", kind = kind_title(*kind))
                    }
                })
                .collect(),
            NoticeBody::RowsShifted(sheets) => sheets
                .iter()
                .map(|shifted| {
                    let rows = shifted.rows.join(", ");
                    tr!(
                        "row-shift-line",
                        sheet = shifted.sheet.as_str(),
                        rows = rows.as_str()
                    )
                })
                .collect(),
        })
    }

    /// The title of that window.
    pub fn column_use_title(&self) -> Option<String> {
        Some(match self.column_use.as_ref()?.body {
            NoticeBody::ColumnsRead(_) => tr!("column-use-title"),
            NoticeBody::RowsShifted(_) => tr!("row-shift-title"),
        })
    }

    /// The sentence above its list.
    pub fn column_use_message(&self) -> Option<String> {
        Some(match &self.column_use.as_ref()?.body {
            NoticeBody::ColumnsRead(users) => tr!(
                "column-use-message",
                count = i64::try_from(users.len()).unwrap_or(i64::MAX)
            ),
            NoticeBody::RowsShifted(_) => tr!("row-shift-message"),
        })
    }

    /// The explanation below its list, if it has one.
    pub fn column_use_note(&self) -> Option<String> {
        self.column_use_is_alert().then(|| tr!("row-shift-note"))
    }

    /// Whether its sentence is painted in the error colour: data were moved
    /// under an analysis (#773).
    pub fn column_use_is_alert(&self) -> bool {
        matches!(
            self.column_use,
            Some(ColumnUseNotice {
                body: NoticeBody::RowsShifted(_),
                ..
            })
        )
    }

    /// `Close`: does nothing.
    pub(super) fn close_column_use(&mut self) {
        self.column_use = None;
    }

    /// `Undo`: undoes the gesture, and only it; if the stack no longer has its
    /// label on top, close without undoing anything.
    pub(super) fn undo_column_use(&mut self) {
        // Answered before the end of the recalculation: it is stopped, which
        // undoes the gesture and closes the window, so that the interface does
        // not freeze until its end. If it ends before the stop takes, its label
        // becomes readable and the gesture is undone below.
        if self.column_use.as_ref().is_some_and(|n| n.label_pending) {
            self.stop_recalc();
            while !self.handle.wait_recalc(RECALC_WAIT) {}
            self.finish_recalc();
        }
        let Some(notice) = self.column_use.take() else {
            return;
        };
        if self.snapshot.history.undo_label == notice.undo_label {
            self.undo();
        }
    }

    /// Answer to the Ctrl+Shift+C question: the copy is done now, and its text
    /// goes to the system clipboard through the objects path.
    pub(super) fn confirm_full_columns_copy(&mut self, choice: FullColumnsCopy) {
        let Some(sheet) = self.pending_full_copy.take() else {
            return;
        };
        let keep_formula = match choice {
            FullColumnsCopy::Values => false,
            FullColumnsCopy::Formulas => true,
            FullColumnsCopy::Cancel => return,
        };
        if let Some(text) = self.copy_full_columns_with(sheet, keep_formula) {
            self.object_clipboard_output = Some(text);
        }
    }
}
