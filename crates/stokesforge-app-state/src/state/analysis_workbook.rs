//! The "New workbook" destination of an analysis (#631): the columns the
//! calculation creates go into a new workbook (one sheet) made in the folder of
//! the source workbook, with the X column and, on request, copies of the input
//! columns. The copies are **formula columns** that read their source, so they
//! follow it; the output columns are the calculation's own, linked as ever.
//!
//! Everything is one history entry, `MacroKind::AnalysisToWorkbook`: the
//! workbook, its copies and the calculation. A failure at any step aborts the
//! group, leaving no workbook behind (invariant 8).

use std::collections::BTreeMap;

use stokesforge_commands::{Command, MacroKind};
use stokesforge_core::{
    same_name_ignoring_case, CalculationDraft, Column, ColumnFormula, ColumnMeta, ColumnType,
    FormulaPart, Node, NodeId, RemoteRef,
};

use super::{history_text, AppState};
use crate::analysis::{kind_title, AnalysisForm};
use crate::errors;
use crate::tr;
use stokesforge_commands::HistoryLabel;

/// Where the output columns of a calculation went (#631).
pub(super) struct WorkbookTarget {
    /// The new sheet.
    pub sheet: NodeId,
    /// For each series, the copy of its X column in the new sheet, if it has one:
    /// "Add to graph" plots the results against it.
    pub x_of_series: Vec<Option<NodeId>>,
    /// The copy made of each source column.
    copy_of: BTreeMap<NodeId, NodeId>,
}

impl AppState {
    /// Executes the calculation `command` of `form`. With the "New workbook"
    /// destination, first creates the workbook and its copies, in one group
    /// with the calculation. Returns where the outputs went, `None` when they
    /// went after the source Y or when it failed (see `gesture_failed`).
    pub(super) fn execute_analysis_command(
        &mut self,
        command: Command,
        form: &AnalysisForm,
    ) -> Option<WorkbookTarget> {
        let Command::AddCalculation { mut draft } = command else {
            self.execute(command);
            return None;
        };
        if !form.wants_new_workbook() || draft.outputs.is_empty() {
            self.execute(Command::AddCalculation { draft });
            return None;
        }
        if let Err(err) = self.handle.begin_macro(MacroKind::AnalysisToWorkbook) {
            self.fail(errors::session::error_message(&err));
            return None;
        }
        let Some(target) = self.create_analysis_workbook(form, &draft) else {
            let _ = self.handle.abort_macro();
            self.refresh();
            return None;
        };
        draft.destination = Some(target.sheet);
        self.execute(Command::AddCalculation {
            draft: draft.clone(),
        });
        if self.gesture_failed() || !self.arrange_workbook_columns(form, &draft, &target) {
            let _ = self.handle.abort_macro();
            self.refresh();
            return None;
        }
        match self.handle.end_macro() {
            Ok(_) => {
                self.notice(history_text(&HistoryLabel::Macro(
                    MacroKind::AnalysisToWorkbook,
                )));
                self.refresh();
                // The new workbook opens as a window, like the ones an import creates.
                if let Some(book) = self.snapshot.tree.node(target.sheet).and_then(Node::parent) {
                    self.books_to_open.push(book);
                }
                Some(target)
            }
            Err(err) => {
                self.fail(errors::session::error_message(&err));
                self.refresh();
                None
            }
        }
    }

    /// Creates the workbook, in the folder of the source workbook, and the
    /// copies of the X and of the inputs ticked. Fails with the message of the
    /// first command that fails.
    fn create_analysis_workbook(
        &mut self,
        form: &AnalysisForm,
        draft: &CalculationDraft,
    ) -> Option<WorkbookTarget> {
        let tree = &self.snapshot.tree;
        let first = draft.series.first()?;
        let source_book = tree
            .node(first.y)
            .and_then(Node::parent)
            .and_then(|sheet| tree.node(sheet))
            .and_then(Node::parent);
        let (Some(source_book), Some(folder)) = (
            source_book,
            source_book
                .and_then(|book| tree.node(book))
                .and_then(Node::parent),
        ) else {
            self.fail(tr!("error-workbook-no-folder"));
            return None;
        };
        let base = format!(
            "{} – {}",
            tree.node(source_book).map(Node::name).unwrap_or_default(),
            kind_title(draft.operation.kind())
        );
        let name = self.free_workbook_name(folder, &base);
        let previous = tree.node(folder).and_then(|n| n.children().last().copied());
        self.execute(Command::AddWorkbook {
            parent: folder,
            name: Some(name),
        });
        if self.gesture_failed() {
            return None;
        }
        let tree = &self.snapshot.tree;
        let book = tree
            .node(folder)
            .and_then(|n| n.children().last().copied())
            .filter(|book| Some(*book) != previous)?;
        let sheet = tree
            .node(book)
            .and_then(|n| n.children().first().copied())?;
        let mut copy_of: BTreeMap<NodeId, NodeId> = BTreeMap::new();
        for source in form.workbook_copies() {
            let copy = self.add_input_copy(sheet, source)?;
            copy_of.insert(source, copy);
        }
        let x_of_series = draft
            .series
            .iter()
            .map(|s| s.x.and_then(|x| copy_of.get(&x).copied()))
            .collect();
        Some(WorkbookTarget {
            sheet,
            x_of_series,
            copy_of,
        })
    }

    /// Puts the columns of the new sheet in their reading order (#631): the X
    /// columns, then for each series its input copies followed by its results,
    /// side by side, and the reference pair (its X, then itself) last. The
    /// calculation appended its results after the copies; each is moved next to
    /// its series. Returns `false` when a move fails.
    fn arrange_workbook_columns(
        &mut self,
        form: &AnalysisForm,
        draft: &CalculationDraft,
        target: &WorkbookTarget,
    ) -> bool {
        let sheet = target.sheet;
        let Some(children) = self
            .snapshot
            .tree
            .children(sheet)
            .ok()
            .map(<[NodeId]>::to_vec)
        else {
            return false;
        };
        let copies: Vec<NodeId> = form
            .workbook_copies()
            .iter()
            .filter_map(|source| target.copy_of.get(source).copied())
            .collect();
        let results = children.get(copies.len()..).unwrap_or_default();
        let copy = |source: Option<NodeId>| source.and_then(|s| target.copy_of.get(&s).copied());
        let mut desired: Vec<NodeId> = Vec::new();
        let push = |id: Option<NodeId>, desired: &mut Vec<NodeId>| {
            if let Some(id) = id.filter(|id| !desired.contains(id)) {
                desired.push(id);
            }
        };
        for series in &draft.series {
            push(copy(series.x), &mut desired);
        }
        for (rank, series) in draft.series.iter().enumerate() {
            push(copy(Some(series.y)), &mut desired);
            push(copy(series.sigma), &mut desired);
            for (out, column) in draft.outputs.iter().zip(results) {
                if out.series == rank {
                    push(Some(*column), &mut desired);
                }
            }
        }
        if let Some(aux) = draft.aux.as_ref() {
            push(copy(aux.x), &mut desired);
            push(copy(Some(aux.y)), &mut desired);
        }
        for column in &children {
            push(Some(*column), &mut desired);
        }
        for (index, column) in desired.into_iter().enumerate() {
            let at = self
                .snapshot
                .tree
                .children(sheet)
                .ok()
                .and_then(|c| c.get(index).copied());
            if at == Some(column) {
                continue;
            }
            self.execute(Command::Move {
                id: column,
                new_parent: sheet,
                index,
            });
            if self.gesture_failed() {
                return false;
            }
        }
        true
    }

    /// Appends to `sheet` a formula column that reads `source` (#403): its
    /// values follow the source, and it keeps its role, unit and names.
    fn add_input_copy(&mut self, sheet: NodeId, source: NodeId) -> Option<NodeId> {
        let tree = &self.snapshot.tree;
        let source_sheet = tree.node(source).and_then(Node::parent)?;
        let mut meta = tree
            .node(source)
            .and_then(Node::as_column)
            .map(|c| ColumnMeta {
                role: c.meta().role,
                unit: c.meta().unit.clone(),
                long_name: c.meta().long_name.clone(),
                comment: c.meta().comment.clone(),
                display_format: c.meta().display_format.clone(),
                ..ColumnMeta::default()
            })?;
        meta.formula = Some(ColumnFormula::from_parts_with_remote(
            vec![FormulaPart::Column(source)],
            BTreeMap::from([(
                0,
                RemoteRef {
                    sheet: source_sheet,
                    prefixed: true,
                },
            )]),
        ));
        self.execute(Command::AddColumn {
            sheet,
            index: None,
            name: None,
            column: Column::new(ColumnType::Numeric),
        });
        if self.gesture_failed() {
            return None;
        }
        let column = self
            .snapshot
            .tree
            .node(sheet)
            .and_then(|n| n.children().last().copied())?;
        self.execute(Command::SetColumnMeta { column, meta });
        (!self.gesture_failed()).then_some(column)
    }

    /// `base`, or `base 2`, `base 3`… the first name no sibling of `folder`
    /// holds (the comparison ignores case, like the tree's).
    fn free_workbook_name(&self, folder: NodeId, base: &str) -> String {
        let tree = &self.snapshot.tree;
        let taken = |name: &str| {
            tree.node(folder).is_some_and(|f| {
                f.children().iter().any(|c| {
                    tree.node(*c)
                        .is_some_and(|n| same_name_ignoring_case(n.name(), name))
                })
            })
        };
        if !taken(base) {
            return base.to_string();
        }
        (2u64..)
            .map(|n| format!("{base} {n}"))
            .find(|name| !taken(name))
            .unwrap_or_else(|| base.to_string())
    }
}
