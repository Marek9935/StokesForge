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
        self.execute(Command::AddCalculation { draft });
        if self.gesture_failed() {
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
        Some(WorkbookTarget { sheet, x_of_series })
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
