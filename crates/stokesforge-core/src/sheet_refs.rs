//! Reading other sheets and workbooks from a formula (#403): the tree side of
//! [`crate::formula::SheetDirectory`], the inputs of a formula with their
//! membership in the sheet they must be in, and the loop check.
//!
//! # Lookup
//!
//! `Sheet3!B` looks `Sheet3` up in the workbook of the formula's sheet;
//! `[Book2]Sheet5!B` looks `Book2` up in the **folder of the formula's
//! workbook first**, then in the whole project. Several candidates outside that
//! folder are refused ([`FormulaError::AmbiguousWorkbook`]): the user writes the
//! path from the project root, `[Mesures/Book2]Sheet5!B` (`[/Book2]` for a
//! workbook at the root). Case is ignored everywhere, in two tiers (#494): first
//! [`crate::name::same_name_ignoring_case_exact`]; only if nothing matches,
//! [`crate::name::same_name_folding_transpose_mark`], which also reads the
//! transpose mark `ᵀ` as an uppercase `T` (`Sheet1T!B` finds `Sheet1ᵀ`). Two
//! candidates within one tier (an older file) are refused as ambiguous
//! ([`FormulaError::AmbiguousName`]).
//!
//! # Inputs and membership
//!
//! A formula column reads the columns it names, each in a **sheet it must be
//! in**: its own, or the remote sheet of the side table. A column that is no
//! longer in that sheet (deleted, moved, sheet gone) is not **present**: the
//! formula shows `#REF` and computes to empty cells. [`Tree::formula_inputs`]
//! is the one function that says it, read by the recalculation, the loop
//! check, the messages and the column use.

use std::collections::{BTreeMap, HashSet};

use crate::compose::paired_x_columns;
use crate::formula::{
    ColumnFormula, Formula, FormulaError, FormulaPart, SheetAddress, SheetDirectory, SheetScope,
};
use crate::id::NodeId;
use crate::name::{same_name_folding_transpose_mark, same_name_ignoring_case_exact};
use crate::node::NodeKind;
use crate::tree::Tree;

/// A column read by a formula, and where it must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormulaInput {
    pub column: NodeId,
    /// The sheet the column must be in: the formula's own, or the remote one.
    pub sheet: NodeId,
    /// True if the column is in that sheet right now.
    pub present: bool,
}

/// The inputs of the formula of a column (#403).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormulaInputs {
    /// The columns the formula names (explicit X column included).
    pub named: Vec<FormulaInput>,
    /// The X paired with each present column whose X the formula reads (#402).
    pub paired_x: BTreeMap<NodeId, NodeId>,
}

impl FormulaInputs {
    /// The columns this formula depends on: the present ones it names, and the
    /// X paired with them. The edges of the dependency graph.
    pub fn dependencies(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.named
            .iter()
            .filter(|input| input.present)
            .map(|input| input.column)
            .chain(self.paired_x.values().copied())
    }

    /// True if every column named is where it must be.
    pub fn all_present(&self) -> bool {
        self.named.iter().all(|input| input.present)
    }
}

fn is_workbook(tree: &Tree, id: NodeId) -> bool {
    tree.node(id)
        .is_some_and(|node| matches!(node.kind(), NodeKind::Workbook { .. }))
}

/// The candidates whose name matches `name`: those of the exact tier if any,
/// else those of the tier that reads `ᵀ` as `T` (#494).
fn tiered<'a>(
    candidates: &[NodeId],
    name: &str,
    name_of: impl Fn(NodeId) -> Option<&'a str>,
) -> Vec<NodeId> {
    let pick = |same: fn(&str, &str) -> bool| -> Vec<NodeId> {
        candidates
            .iter()
            .copied()
            .filter(|id| name_of(*id).is_some_and(|n| same(n, name)))
            .collect()
    };
    let found = pick(same_name_ignoring_case_exact);
    if found.is_empty() {
        pick(same_name_folding_transpose_mark)
    } else {
        found
    }
}

impl Tree {
    /// The directory scope of the formulas of the sheet of `column`; `None` if
    /// `column` has no parent.
    pub(crate) fn scope_of(&self, column: NodeId) -> Option<SheetScope<'_>> {
        let own_sheet = self.parent(column).ok().flatten()?;
        Some(SheetScope {
            own_sheet,
            directory: self,
        })
    }

    /// The children of `parent` whose name is `name` up to case and that
    /// satisfy `keep`: the first tier that matches (#494), see the module doc.
    fn named_children(
        &self,
        parent: NodeId,
        name: &str,
        keep: impl Fn(&Tree, NodeId) -> bool,
    ) -> Vec<NodeId> {
        let candidates: Vec<NodeId> = self
            .children(parent)
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|child| keep(self, *child))
            .collect();
        tiered(&candidates, name, |id| {
            self.node(id).map(|node| node.name())
        })
    }

    /// The single element of `found`, or the matching refusal.
    fn only(found: Vec<NodeId>, missing: FormulaError, name: &str) -> Result<NodeId, FormulaError> {
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(missing),
            _ => Err(FormulaError::AmbiguousName(name.to_string())),
        }
    }

    /// The workbook `spec` (the text between brackets) designates from the
    /// formula of `own_sheet`: a path from the project root if it holds a `/`,
    /// else a name looked up in the folder of the own workbook, then in the
    /// whole project.
    fn find_workbook(&self, own_sheet: NodeId, spec: &str) -> Result<NodeId, FormulaError> {
        let unknown = || FormulaError::UnknownWorkbook(spec.to_string());
        if spec.contains('/') {
            let mut segments: Vec<&str> = spec.trim_start_matches('/').split('/').collect();
            let Some(book) = segments.pop() else {
                return Err(unknown());
            };
            let mut folder = self.root();
            for segment in segments {
                let found = self.named_children(folder, segment, |tree, id| {
                    tree.node(id).is_some_and(|node| node.kind().is_folder())
                });
                folder = Self::only(found, unknown(), segment)?;
            }
            let found = self.named_children(folder, book, is_workbook);
            return Self::only(found, unknown(), book);
        }
        let own_folder = self
            .parent(own_sheet)
            .ok()
            .flatten()
            .and_then(|book| self.parent(book).ok().flatten());
        if let Some(folder) = own_folder {
            let found = self.named_children(folder, spec, is_workbook);
            if !found.is_empty() {
                return Self::only(found, unknown(), spec);
            }
        }
        let books: Vec<NodeId> = self
            .iter()
            .filter(|(id, _)| is_workbook(self, *id))
            .map(|(id, _)| id)
            .collect();
        let anywhere = tiered(&books, spec, |id| self.node(id).map(|node| node.name()));
        match anywhere.as_slice() {
            [one] => Ok(*one),
            [] => Err(unknown()),
            _ => Err(FormulaError::AmbiguousWorkbook(spec.to_string())),
        }
    }

    /// Reads a formula **typed in letters** for `column`: each letter
    /// becomes the identifier of the column it designates in the sheet of
    /// `column`, and a prefix (`Sheet3!B`, `[Book2]Sheet5!B`) the column of
    /// another sheet (see [`ColumnFormula::from_letters_in`] for the
    /// refusals). A loop is **not** checked here: [`Tree::formula_loop`] is.
    ///
    /// This is, with [`Tree::formula_letters`], the **only** letters ↔
    /// identifiers pass — shared by the application and by `pyst`. It is done
    /// *above* the commands: `Command::SetColumnMeta` never validates
    /// the references, and the gesture that changes another field keeps the
    /// stored formula as is (otherwise a `#REF` would block any
    /// change to the unit).
    pub fn formula_from_letters(
        &self,
        column: NodeId,
        text: &str,
    ) -> Result<ColumnFormula, FormulaError> {
        ColumnFormula::from_letters_in(
            text,
            self.sheet_columns_of(column),
            column,
            self.scope_of(column),
        )
    }

    /// True if the **stored** formula of `column` is part of a loop (#403): a
    /// file can hold one that input would have refused. Its cells stay empty
    /// ([`FormulaError::Cycle`] in the recalculation).
    pub fn formula_in_loop(&self, column: NodeId) -> bool {
        self.node(column)
            .and_then(crate::node::Node::as_column)
            .and_then(|node| node.meta().formula.as_ref())
            .is_some_and(|formula| self.formula_loop(column, formula))
    }

    /// [`Tree::formula_from_letters`] for a formula **being entered** (#403):
    /// a text that would make `column` read itself, in any sheet of the
    /// project, is refused with [`FormulaError::Cycle`], and so is a text that
    /// does not compile (`A +`, #433). The **strict** path: `pyst`, the
    /// Formulas paste; the loop check is not part of the plain reading, which
    /// tests use to build the loops of an older file on purpose. The field
    /// keeps what it cannot read: [`Tree::formula_keeping`].
    pub fn formula_for_entry(
        &self,
        column: NodeId,
        text: &str,
    ) -> Result<ColumnFormula, FormulaError> {
        let formula = self.formula_from_letters(column, text)?;
        formula.compile()?;
        if self.formula_loop(column, &formula) {
            return Err(FormulaError::Cycle);
        }
        if let Some(refusal) = self.formula_follow_error(column, Some(&formula)) {
            return Err(refusal);
        }
        Ok(formula)
    }

    /// The **keeping** reading of a formula typed in the field (#433): the
    /// formula holds what resolved as identifiers and the rest as typed (see
    /// [`ColumnFormula::from_letters_keeping`]), and the error says why it
    /// does not compute: the first reading error, else the compile error,
    /// else [`FormulaError::Cycle`]. Same reading as
    /// [`Tree::formula_for_entry`], which refuses instead of keeping.
    pub fn formula_keeping(
        &self,
        column: NodeId,
        text: &str,
    ) -> (ColumnFormula, Option<FormulaError>) {
        let (formula, error) = ColumnFormula::from_letters_keeping(
            text,
            self.sheet_columns_of(column),
            column,
            self.scope_of(column),
        );
        if error.is_some() {
            return (formula, error);
        }
        if self.formula_loop(column, &formula) {
            return (formula, Some(FormulaError::Cycle));
        }
        let follow = self.formula_follow_error(column, Some(&formula));
        (formula, follow)
    }

    /// The kept formulas that can **now** be read (#433, Q3): a formula the
    /// field kept because a column or a sheet it names did not exist, and that
    /// the tree can resolve today. Each is the column and the formula to store
    /// in its place, in **ascending identifier order** (never the order of
    /// [`Tree::iter`], which depends on the history: the oracle of `b22` must
    /// see the same bindings in both sessions).
    ///
    /// A column is a candidate if its formula does not compile and a text
    /// fragment holds a letter, a `[` or a quote (what a name looks like). It
    /// binds only if the strict reading of the text it **displays**
    /// ([`Tree::formula_for_entry`]: unknown name, loop, `#REF`, `A +` all
    /// refuse) succeeds as a whole and keeps every column the formula already
    /// held: all or nothing, so `#REF+Z` waits for `#REF` to be replaced, and a
    /// binding that would make a loop stays kept. Each candidate is judged on
    /// the tree as it is: the actor applies the first, then asks again, which is
    /// how a binding enters the loop check of the next.
    ///
    /// The binder reads letters and names; the calculation never does, and what
    /// the binder produces is the stored formula, already in the fingerprint
    /// (invariant 11).
    pub fn pending_bindings(&self) -> Vec<(NodeId, ColumnFormula)> {
        self.binding_candidates().collect()
    }

    /// The first of [`Tree::pending_bindings`], without judging the others.
    pub fn next_binding(&self) -> Option<(NodeId, ColumnFormula)> {
        self.binding_candidates().next()
    }

    fn binding_candidates(&self) -> impl Iterator<Item = (NodeId, ColumnFormula)> + '_ {
        let mut ids: Vec<NodeId> = self
            .iter()
            .filter(|(_, node)| {
                node.as_column()
                    .and_then(|column| column.meta().formula.as_ref())
                    .is_some_and(|formula| {
                        formula.parts().iter().any(|part| {
                            matches!(part, FormulaPart::Text(text)
                                if text.chars().any(|c| c.is_alphabetic() || c == '[' || c == '\''))
                        })
                    })
            })
            .map(|(id, _)| id)
            .collect();
        ids.sort_unstable();
        ids.into_iter().filter_map(move |id| {
            let old = self.node(id)?.as_column()?.meta().formula.as_ref()?;
            if old.compile().is_ok() {
                return None;
            }
            let text = self.formula_letters(id)?;
            let new = self.formula_for_entry(id, &text).ok()?;
            let held = new.columns();
            old.columns()
                .iter()
                .all(|column| held.contains(column))
                .then_some((id, new))
        })
    }

    /// The letter(s) `column` has in its sheet, `None` if it is not in one.
    /// Display only (#433: the sentence of a column that reads itself).
    pub fn column_letters(&self, column: NodeId) -> Option<String> {
        self.sheet_columns_of(column)
            .iter()
            .position(|id| *id == column)
            .map(crate::formula::index_to_letters)
    }

    /// Text to show for the formula of `column`: the **current** letters
    /// of its read columns, with the prefix of those of another sheet, `#REF`
    /// for a column that is no longer where it must be. `None` if `column` is
    /// not a column or has no formula. Display only: never read back to compute.
    pub fn formula_letters(&self, column: NodeId) -> Option<String> {
        let formula = self.node(column)?.as_column()?.meta().formula.as_ref()?;
        Some(formula.letters_in(self.sheet_columns_of(column), self.scope_of(column)))
    }

    /// True if the formula of `column` reads a column that is no longer where
    /// it must be (deleted, moved elsewhere, sheet gone): it is shown with
    /// [`REF_TOKEN`](crate::REF_TOKEN) and computes to
    /// [`FormulaError::DeletedColumn`].
    pub fn formula_has_deleted_reference(&self, column: NodeId) -> bool {
        self.node(column)
            .and_then(crate::node::Node::as_column)
            .and_then(|node| node.meta().formula.as_ref())
            .is_some_and(|formula| {
                formula
                    .has_deleted_reference_in(self.sheet_columns_of(column), self.scope_of(column))
            })
    }

    /// The columns the formula of `column` reads, each with the sheet it must
    /// be in and whether it is there, and the X paired with them (#403). The
    /// one answer to "what does this formula read": the recalculation (order,
    /// fingerprint, evaluation), the loop check, the messages and the column
    /// use all read it.
    pub fn formula_inputs(
        &self,
        column: NodeId,
        formula: &ColumnFormula,
        compiled: &Formula,
    ) -> FormulaInputs {
        let own_sheet = self.parent(column).ok().flatten();
        let remote = formula.remote_sheets();
        let named: Vec<FormulaInput> = compiled
            .referenced_columns()
            .into_iter()
            .filter_map(|id| {
                let sheet = remote.get(&id).copied().or(own_sheet)?;
                let present = self.parent(id).ok().flatten() == Some(sheet)
                    && self.node(id).is_some_and(|node| node.as_column().is_some());
                Some(FormulaInput {
                    column: id,
                    sheet,
                    present,
                })
            })
            .collect();
        let mut paired_x = paired_x_columns(self, compiled);
        paired_x.retain(|y, _| {
            named
                .iter()
                .any(|input| input.column == *y && input.present)
        });
        FormulaInputs { named, paired_x }
    }

    /// True if giving `candidate` as the formula of `column` would make it
    /// read itself, directly or through other formulas, in any sheet of the
    /// project (#403): a loop is refused at input. The columns it names and
    /// the X paired with them count as edges, like in the recalculation.
    /// `column` itself is judged with `candidate`, whatever it holds now. A loop
    /// that does not go through `column` (an older file's) is not reported.
    pub fn formula_loop(&self, column: NodeId, candidate: &ColumnFormula) -> bool {
        let dependencies_of = |id: NodeId, formula: &ColumnFormula| -> Vec<NodeId> {
            let Ok(compiled) = formula.compile() else {
                return Vec::new();
            };
            self.formula_inputs(id, formula, &compiled)
                .dependencies()
                .collect()
        };
        let mut stack = dependencies_of(column, candidate);
        let mut seen = HashSet::new();
        while let Some(id) = stack.pop() {
            if id == column {
                return true;
            }
            if !seen.insert(id) {
                continue;
            }
            if let Some(formula) = self
                .node(id)
                .and_then(crate::node::Node::as_column)
                .and_then(|node| node.meta().formula.as_ref())
            {
                stack.extend(dependencies_of(id, formula));
            }
        }
        false
    }
}

/// What a column reads, for the question "does the source of a followed sheet
/// read that sheet" (#463).
impl Tree {
    /// The columns a column depends on, across the three kinds of edge: the
    /// columns its formula names (and the X paired with them), the input
    /// columns of the calculation that produced it, and, for a column that a
    /// followed transposed sheet keeps up to date, the Y columns of its source
    /// (the link). `over` replaces the formula of one column (a candidate being
    /// entered); `assume` counts that transposed sheet as followed even if its
    /// box is unchecked (rule 3: "could I check it?").
    fn column_dependencies(
        &self,
        id: NodeId,
        over: Option<(NodeId, &ColumnFormula)>,
        assume: Option<NodeId>,
    ) -> Vec<NodeId> {
        let mut out = Vec::new();
        let Some(column) = self.node(id).and_then(crate::node::Node::as_column) else {
            return out;
        };
        let formula = match over {
            Some((target, candidate)) if target == id => Some(candidate),
            _ => column.meta().formula.as_ref(),
        };
        if let Some(formula) = formula {
            if let Ok(compiled) = formula.compile() {
                out.extend(self.formula_inputs(id, formula, &compiled).dependencies());
            }
        } else if let Some(calc) = self
            .calculation_of_column(id)
            .and_then(|(calc, _)| self.calculation(calc))
        {
            out.extend(calc.input_columns());
        }
        for (sheet, link) in self.transposes() {
            let followed = link.auto_recalc || assume == Some(*sheet);
            if followed && (link.x_column == id || link.rows.iter().any(|r| r.column == id)) {
                if let Ok(children) = self.children(link.source) {
                    for y in children.iter().copied().filter(|c| {
                        self.node(*c)
                            .and_then(crate::node::Node::as_column)
                            .is_some_and(|c| c.meta().role == crate::column::ColumnRole::Y)
                    }) {
                        out.push(y);
                        // #784: the link reads the X of each Y too.
                        out.extend(crate::compose::x_for(self, y));
                    }
                }
            }
        }
        out
    }

    /// The columns of the source of each followed transposed sheet that
    /// calculate, in whatever way, from that sheet (E1 of #463), each with the
    /// transposed sheet it reads. Directly, through another sheet, whatever the
    /// role of the column, or as the output of an analysis fed by the sheet.
    /// Another sheet reading the followed sheet is not a reader as long as
    /// nothing comes back into the source. Empty (and free) when no sheet is
    /// followed.
    pub fn columns_reading_followed_sheet(&self) -> BTreeMap<NodeId, NodeId> {
        self.readers_of_followed(None, None)
    }

    fn readers_of_followed(
        &self,
        over: Option<(NodeId, &ColumnFormula)>,
        assume: Option<NodeId>,
    ) -> BTreeMap<NodeId, NodeId> {
        let mut readers = BTreeMap::new();
        for (sheet, link) in self.transposes() {
            if !(link.auto_recalc || assume == Some(*sheet)) {
                continue;
            }
            let Ok(columns) = self.children(link.source) else {
                continue;
            };
            for &start in columns {
                let mut stack = self.column_dependencies(start, over, assume);
                let mut seen = HashSet::new();
                while let Some(id) = stack.pop() {
                    if self.parent(id).ok().flatten() == Some(*sheet) {
                        readers.insert(start, *sheet);
                        break;
                    }
                    if seen.insert(id) {
                        stack.extend(self.column_dependencies(id, over, assume));
                    }
                }
            }
        }
        readers
    }

    /// Rule 3 of #463: the refusal to check the box of `sheet`, naming the
    /// first column of its source that calculates from it; `None` if the box
    /// can be checked.
    pub fn transpose_check_refusal(&self, sheet: NodeId) -> Option<crate::error::CoreError> {
        let link = self.transpose_link(sheet)?;
        let reader = *self
            .readers_of_followed(None, Some(sheet))
            .iter()
            .find(|(_, t)| **t == sheet)?
            .0;
        Some(crate::error::CoreError::TransposeSourceReadsIt {
            letter: self.column_letters(reader).unwrap_or_default(),
            source_sheet: self.node(link.source)?.name().to_string(),
            transposed: self.node(sheet)?.name().to_string(),
        })
    }

    /// #484: the refusal of an explicit Recalculate, Relink or Analyze Rows on
    /// `sheet`: `None` unless its box is checked, otherwise
    /// [`Self::transpose_check_refusal`]. Same predicate as the follow pass
    /// uses to skip a checked sheet; an unchecked sheet with such a reader
    /// stays legal.
    pub fn transpose_loop_refusal(&self, sheet: NodeId) -> Option<crate::error::CoreError> {
        if !self.transpose_link(sheet)?.auto_recalc {
            return None;
        }
        self.transpose_check_refusal(sheet)
    }

    /// Rule 2 of #463 for one column: the error to show when the stored
    /// formula of `column` (or `candidate`, a formula being entered) makes the
    /// source of a followed sheet calculate from that sheet. A candidate is
    /// refused when it adds a reader or makes `column` one.
    pub fn formula_follow_error(
        &self,
        column: NodeId,
        candidate: Option<&ColumnFormula>,
    ) -> Option<FormulaError> {
        let current = self.readers_of_followed(None, None);
        let hit = match candidate {
            None => current.get(&column).copied(),
            Some(formula) => {
                let after = self.readers_of_followed(Some((column, formula)), None);
                after
                    .iter()
                    .find(|(reader, _)| **reader == column || !current.contains_key(reader))
                    .map(|(_, sheet)| *sheet)
            }
        }?;
        let source = self.transpose_link(hit)?.source;
        Some(FormulaError::ReadsFollowingSheet {
            transposed: self.node(hit)?.name().to_string(),
            source: self.node(source)?.name().to_string(),
        })
    }
}

impl SheetDirectory for Tree {
    fn find_sheet(
        &self,
        own_sheet: NodeId,
        workbook: Option<&str>,
        sheet: &str,
    ) -> Result<NodeId, FormulaError> {
        let book = match workbook {
            Some(spec) => self.find_workbook(own_sheet, spec)?,
            None => self
                .parent(own_sheet)
                .ok()
                .flatten()
                .ok_or_else(|| FormulaError::UnknownSheet(sheet.to_string()))?,
        };
        let found = self.named_children(book, sheet, |tree, id| {
            tree.node(id).is_some_and(|node| node.kind().is_worksheet())
        });
        Self::only(found, FormulaError::UnknownSheet(sheet.to_string()), sheet)
    }

    fn columns_of(&self, sheet: NodeId) -> Option<&[NodeId]> {
        let node = self.node(sheet)?;
        node.kind().is_worksheet().then(|| node.children())
    }

    fn address_of(&self, own_sheet: NodeId, target: NodeId) -> Option<SheetAddress> {
        let node = self.node(target)?;
        if !node.kind().is_worksheet() {
            return None;
        }
        let book = node.parent()?;
        let own_book = self.parent(own_sheet).ok().flatten();
        let workbook = if own_book == Some(book) {
            None
        } else {
            let book_node = self.node(book)?;
            let short = book_node.name();
            if self.find_workbook(own_sheet, short) == Ok(book) {
                Some(short.to_string())
            } else {
                let mut path = self.folder_names_above(book).ok()?;
                // A workbook at the root needs the leading `/`, or the path
                // would read as a plain name.
                let rooted = path.is_empty();
                path.push(short.to_string());
                let joined = path.join("/");
                Some(if rooted { format!("/{joined}") } else { joined })
            }
        };
        Some(SheetAddress {
            workbook,
            sheet: node.name().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::column::{Column, ColumnMeta};
    use crate::error::CoreError;
    use crate::formula::FormulaPart;
    use crate::node::{Node, WindowMeta};
    use crate::project::Project;

    /// Book1 holds Sheet1 (A, B, C) and Sheet3 (A, B, C, D); Book2 holds
    /// Sheet5 (A, B).
    struct Fx {
        project: Project,
        book1: NodeId,
        book2: NodeId,
        sheet1: NodeId,
        sheet3: NodeId,
        sheet5: NodeId,
        s1: Vec<NodeId>,
        s3: Vec<NodeId>,
    }

    fn columns(project: &mut Project, sheet: NodeId, count: usize) -> Vec<NodeId> {
        (0..count)
            .map(|k| {
                project
                    .add_column(sheet, None, None, Column::from_f64(&[k as f64 + 1.0]))
                    .expect("column")
            })
            .collect()
    }

    impl Fx {
        fn new() -> Self {
            let mut project = Project::new("Demo").expect("project");
            let root = project.root();
            let book1 = project.add_empty_workbook(root, Some("Book1")).unwrap();
            let sheet1 = project.add_worksheet(book1, Some("Sheet1")).unwrap();
            let sheet3 = project.add_worksheet(book1, Some("Sheet3")).unwrap();
            let book2 = project.add_empty_workbook(root, Some("Book2")).unwrap();
            let sheet5 = project.add_worksheet(book2, Some("Sheet5")).unwrap();
            let s1 = columns(&mut project, sheet1, 3);
            let s3 = columns(&mut project, sheet3, 4);
            columns(&mut project, sheet5, 2);
            Self {
                project,
                book1,
                book2,
                sheet1,
                sheet3,
                sheet5,
                s1,
                s3,
            }
        }

        fn tree(&self) -> &Tree {
            self.project.tree()
        }

        /// Reads `text` for the column `at` and stores it.
        fn set(&mut self, at: NodeId, text: &str) -> Result<(), FormulaError> {
            let formula = self.tree().formula_from_letters(at, text)?;
            let mut meta: ColumnMeta = self
                .tree()
                .node(at)
                .and_then(Node::as_column)
                .unwrap()
                .meta()
                .clone();
            meta.formula = Some(formula);
            self.project.set_column_meta(at, meta).unwrap();
            Ok(())
        }

        fn shown(&self, at: NodeId) -> String {
            self.tree().formula_letters(at).unwrap()
        }

        fn rename(&mut self, id: NodeId, name: &str) {
            self.project.rename(id, name).unwrap();
        }
    }

    /// The keeping reading (#433): what resolves is an identifier, the rest
    /// stays as typed. `A+Z` is `[Column(A), "+Z"]`, so A follows a move and Z
    /// stays the letter that was typed. Witness: a reading that stores the whole
    /// text drops the identifier, and the display after the move is `A+Z`.
    #[test]
    fn a_kept_reading_keeps_what_resolves_as_identifiers() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        let (formula, error) = fx.tree().formula_keeping(at, "A+Z");
        assert_eq!(
            formula.parts(),
            [
                FormulaPart::Column(fx.s1[0]),
                FormulaPart::Text("+Z".to_string())
            ]
        );
        assert!(matches!(error, Some(FormulaError::UnknownColumn(letter)) if letter == "Z"));
        let mut meta = fx
            .tree()
            .node(at)
            .and_then(Node::as_column)
            .unwrap()
            .meta()
            .clone();
        meta.formula = Some(formula);
        fx.project.set_column_meta(at, meta).unwrap();
        assert_eq!(fx.shown(at), "A+Z");
        // A moves to the end of the sheet: it is now C, and C reads `C+Z`.
        fx.project.move_node(fx.s1[0], fx.sheet1, 2).unwrap();
        assert_eq!(fx.shown(at), "C+Z");
    }

    /// A number that would compute although it is out of range (the lenient rule
    /// for old files, #429) is split in two fragments, so the kept formula does
    /// not compute. Witness: without the split the formula compiles.
    #[test]
    fn a_kept_number_out_of_range_does_not_compile() {
        let fx = Fx::new();
        let at = fx.s1[2];
        let (formula, error) = fx.tree().formula_keeping(at, "A*1e400");
        assert!(matches!(
            error,
            Some(FormulaError::NumberOutOfRange {
                too_large: true,
                ..
            })
        ));
        assert!(formula.compile().is_err(), "must not compute `inf`");
        assert_eq!(
            formula.letters(fx.tree().sheet_columns_of(at)),
            "A*1e400",
            "display unchanged"
        );
    }

    /// The strict entry refuses a text that does not compile. Witness: dropping
    /// the `compile()?` of `formula_for_entry` accepts `A +`.
    #[test]
    fn the_strict_entry_refuses_a_syntax_error_the_keeping_one_keeps() {
        let fx = Fx::new();
        let at = fx.s1[2];
        assert!(fx.tree().formula_for_entry(at, "A +").is_err());
        let (formula, error) = fx.tree().formula_keeping(at, "A +");
        assert!(matches!(error, Some(FormulaError::Parse(_))));
        assert_eq!(formula.columns(), BTreeSet::from([fx.s1[0]]));
        // A loop is the third kind of error, after reading and compiling.
        let own = fx.s1[2];
        let (_, error) = fx.tree().formula_keeping(own, "C+1");
        assert!(matches!(error, Some(FormulaError::SelfReference(_))));
    }

    #[test]
    fn a_kept_reading_keeps_the_own_column_and_broken_text() {
        let fx = Fx::new();
        let at = fx.s1[2];
        let (formula, _) = fx.tree().formula_keeping(at, "C+1");
        assert_eq!(
            formula.columns(),
            BTreeSet::from([at]),
            "a loop keeps its ids"
        );
        for text in ["#REF+1", "frob(A)", "max('Sheet3!B)", "A+[Book9"] {
            let (formula, error) = fx.tree().formula_keeping(at, text);
            assert!(error.is_some(), "`{text}`");
            assert!(
                formula
                    .letters(fx.tree().sheet_columns_of(at))
                    .ends_with(&text[text.len() - 2..]),
                "`{text}` keeps its text"
            );
        }
    }

    /// The kept formulas that can now be read come back in **ascending
    /// identifier order**, whatever the order of the tree's table: twelve kept
    /// formulas wait for column N and all bind when it appears. A formula that
    /// still names something missing, and one that compiles, are not listed.
    /// Witness: the order of `Tree::iter` is a hash order, so without the sort
    /// the list is not ascending.
    #[test]
    fn pending_bindings_come_in_identifier_order() {
        let mut fx = Fx::new();
        // Sheet1 holds A, B, C; add up to M (13 columns), then keep.
        let mut ids = fx.s1.clone();
        ids.extend(columns(&mut fx.project, fx.sheet1, 10));
        for id in ids.clone().into_iter().skip(1) {
            let (formula, _) = fx.tree().formula_keeping(id, "A+N");
            let mut meta = fx
                .tree()
                .node(id)
                .and_then(Node::as_column)
                .unwrap()
                .meta()
                .clone();
            meta.formula = Some(formula);
            fx.project.set_column_meta(id, meta).unwrap();
        }
        // One that waits for something else, one that compiles.
        let (waiting, _) = fx.tree().formula_keeping(ids[0], "A+Q");
        let mut meta = fx
            .tree()
            .node(ids[0])
            .and_then(Node::as_column)
            .unwrap()
            .meta()
            .clone();
        meta.formula = Some(waiting);
        fx.project.set_column_meta(ids[0], meta).unwrap();
        assert!(fx.tree().pending_bindings().is_empty(), "N does not exist");

        columns(&mut fx.project, fx.sheet1, 1);
        let pending = fx.tree().pending_bindings();
        let listed: Vec<NodeId> = pending.iter().map(|(id, _)| *id).collect();
        let mut expected: Vec<NodeId> = ids.into_iter().skip(1).collect();
        expected.sort_unstable();
        assert_eq!(listed, expected, "ascending, the waiting one left out");
        assert_eq!(
            fx.tree().next_binding().map(|(id, _)| id),
            expected.first().copied()
        );
        // A bound formula reads N by identifier: the display follows.
        let (id, formula) = &pending[0];
        assert!(formula.compile().is_ok());
        assert_eq!(formula.columns().len(), 2, "A and N by identifier: {id:?}");
    }

    #[test]
    fn a_prefixed_reference_reads_the_other_sheet() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "at(Sheet3!B, 340)").unwrap();
        let formula = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap();
        // Sheet3's B, not the B of the sheet that holds the formula.
        assert_eq!(formula.columns(), BTreeSet::from([fx.s3[1]]));
        assert_eq!(
            formula.remote_sheets(),
            BTreeMap::from([(fx.s3[1], fx.sheet3)])
        );
        assert_eq!(fx.shown(at), "at(Sheet3!B, 340)");
        // A column of the own sheet beside it stays local.
        fx.set(at, "B / max(Sheet3!B)").unwrap();
        let formula = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap();
        assert_eq!(formula.columns(), BTreeSet::from([fx.s1[1], fx.s3[1]]));
        assert_eq!(fx.shown(at), "B / max(Sheet3!B)");
    }

    #[test]
    fn case_is_ignored_and_the_display_restores_the_name() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "max(sheet3!b)").unwrap();
        assert_eq!(fx.shown(at), "max(Sheet3!B)");
        fx.set(at, "max([BOOK2]SHEET5!a)").unwrap();
        assert_eq!(fx.shown(at), "max([Book2]Sheet5!A)");
    }

    #[test]
    fn a_name_that_is_not_letters_and_digits_is_quoted() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "max(Sheet3!B)").unwrap();
        for (name, shown) in [
            ("Blanc 2", "max('Blanc 2'!B)"),
            ("it's", "max('it''s'!B)"),
            ("my_sheet", "max('my_sheet'!B)"),
            ("Sheet1ᵀ", "max(Sheet1ᵀ!B)"),
            ("Sheet1ᵀ 2", "max('Sheet1ᵀ 2'!B)"),
            ("2nd", "max('2nd'!B)"),
            ("Été", "max('Été'!B)"),
            ("Plain9", "max(Plain9!B)"),
        ] {
            fx.rename(fx.sheet3, name);
            assert_eq!(fx.shown(at), shown, "{name}");
            // What is displayed reads back to the same column.
            let text = fx.shown(at);
            let again = fx.tree().formula_from_letters(at, &text).unwrap();
            assert_eq!(again.columns(), BTreeSet::from([fx.s3[1]]), "{name}");
        }
    }

    #[test]
    fn moving_the_sheet_to_another_workbook_changes_the_prefix_not_the_values() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "B / at(Sheet3!B, 340)").unwrap();
        let before = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone();
        fx.project.move_node(fx.sheet3, fx.book2, 0).unwrap();
        assert_eq!(fx.shown(at), "B / at([Book2]Sheet3!B, 340)");
        assert!(!fx.tree().formula_has_deleted_reference(at));
        let after = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone();
        assert_eq!(before, after, "the stored formula does not change");
    }

    #[test]
    fn a_workbook_is_looked_up_in_the_own_folder_then_in_the_project() {
        let mut fx = Fx::new();
        let root = fx.project.root();
        let folder = fx.project.add_folder(root, "Mesures").unwrap();
        let other = fx
            .project
            .add_empty_workbook(folder, Some("Book2"))
            .unwrap();
        let other_sheet = fx.project.add_worksheet(other, Some("SheetM")).unwrap();
        columns(&mut fx.project, other_sheet, 1);
        let at = fx.s1[2];
        // Book1 is at the root, where a Book2 is: it wins over the one in Mesures.
        fx.set(at, "max([Book2]Sheet5!A)").unwrap();
        assert_eq!(fx.shown(at), "max([Book2]Sheet5!A)");
        // The one in Mesures is reached by its path, and shown with it.
        fx.set(at, "max([Mesures/Book2]SheetM!A)").unwrap();
        assert_eq!(fx.shown(at), "max([Mesures/Book2]SheetM!A)");
        // A workbook that only exists elsewhere is found by its short name.
        fx.rename(other, "Book3");
        assert_eq!(fx.shown(at), "max([Book3]SheetM!A)");
        fx.set(at, "max([Book3]SheetM!A)").unwrap();
    }

    #[test]
    fn several_workbooks_of_a_name_outside_the_own_folder_ask_for_the_path() {
        let mut fx = Fx::new();
        let root = fx.project.root();
        // Book1 moves into a folder; two Book2 stay outside it.
        let own = fx.project.add_folder(root, "Own").unwrap();
        fx.project.move_node(fx.book1, own, 0).unwrap();
        let mesures = fx.project.add_folder(root, "Mesures").unwrap();
        let twin = fx
            .project
            .add_empty_workbook(mesures, Some("Book2"))
            .unwrap();
        let twin_sheet = fx.project.add_worksheet(twin, Some("Sheet5")).unwrap();
        columns(&mut fx.project, twin_sheet, 1);
        let at = fx.s1[2];
        let error = fx.set(at, "max([Book2]Sheet5!A)").unwrap_err();
        assert_eq!(error, FormulaError::AmbiguousWorkbook("Book2".to_string()));
        fx.set(at, "max([Mesures/Book2]Sheet5!A)").unwrap();
        assert_eq!(fx.shown(at), "max([Mesures/Book2]Sheet5!A)");
        fx.set(at, "max([/Book2]Sheet5!A)").unwrap();
        // The root one is shown with its rooted path while the name is ambiguous.
        assert_eq!(fx.shown(at), "max([/Book2]Sheet5!A)");
        let _ = fx.sheet5;
    }

    #[test]
    fn a_workbook_without_its_sheet_is_refused() {
        let mut fx = Fx::new();
        // Book2 has a single sheet: still refused.
        for text in ["max([Book2]B)", "max([Book2])"] {
            assert_eq!(
                fx.set(fx.s1[2], text).unwrap_err(),
                FormulaError::WorkbookWithoutSheet("Book2".to_string()),
                "{text}"
            );
        }
    }

    #[test]
    fn a_remote_column_is_read_row_by_row_or_by_a_column_function() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        // Row-wise forms (#556): accepted, and displayed as typed.
        for text in [
            "Sheet3!B + 1",
            "Sheet3!B",
            "max(Sheet3!B, A)",
            "sqrt(Sheet3!B)",
            "[Book2]Sheet5!B / 2",
            "-Sheet3!B",
            "if(Sheet3!B > 1, Sheet3!B, A)",
        ] {
            fx.set(at, text).unwrap();
            assert_eq!(fx.shown(at), text);
        }
        assert_eq!(
            fx.set(at, "at(B, 1, Sheet3!D)").unwrap_err(),
            FormulaError::RemoteXColumn
        );
        assert_eq!(
            fx.set(at, "at(Sheet3!B, 1, Sheet3!D)").unwrap_err(),
            FormulaError::RemoteXColumn
        );
        // Allowed: the forms with a range, `at` with an explicit X.
        fx.set(at, "integral(Sheet3!B, 10, 100)").unwrap();
        fx.set(at, "max([Book2]Sheet5!B, 330, 350)").unwrap();
        fx.set(at, "mean(Sheet3!B)").unwrap();
    }

    #[test]
    fn the_x_of_a_remote_at_is_read_in_the_remote_sheet() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        // `x` is the local A; `D` exists only in Sheet3.
        fx.set(at, "at(Sheet3!B, A, D)").unwrap();
        let formula = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap();
        assert_eq!(
            formula.columns(),
            BTreeSet::from([fx.s3[1], fx.s1[0], fx.s3[3]])
        );
        assert_eq!(
            formula.remote_sheets(),
            BTreeMap::from([(fx.s3[1], fx.sheet3), (fx.s3[3], fx.sheet3)])
        );
        assert_eq!(fx.shown(at), "at(Sheet3!B, A, D)");
        // Sheet3 has no column E+; Sheet1 has no D: the contexts are not swapped.
        assert!(matches!(
            fx.set(at, "at(Sheet3!B, D, A)").unwrap_err(),
            FormulaError::UnknownColumn(_)
        ));
        // A local `at` reads its D in the own sheet, which has none.
        assert!(matches!(
            fx.set(at, "at(B, A, D)").unwrap_err(),
            FormulaError::UnknownColumn(_)
        ));
    }

    #[test]
    fn a_prefix_naming_the_own_sheet_is_a_local_reference() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "max(Sheet1!B)").unwrap();
        let formula = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap();
        assert!(formula.remote_refs().is_empty());
        assert_eq!(fx.shown(at), "max(B)");
        // Its own column is still a self-reference, with or without the prefix.
        assert_eq!(
            fx.set(at, "max(Sheet1!C)").unwrap_err(),
            FormulaError::SelfReference("C".to_string())
        );
        assert_eq!(
            fx.set(at, "max(C)").unwrap_err(),
            FormulaError::SelfReference("C".to_string())
        );
    }

    #[test]
    fn unknown_sheets_workbooks_and_columns_are_refused() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        assert_eq!(
            fx.set(at, "max(Nope!B)").unwrap_err(),
            FormulaError::UnknownSheet("Nope".to_string())
        );
        assert_eq!(
            fx.set(at, "max([Nope]Sheet5!B)").unwrap_err(),
            FormulaError::UnknownWorkbook("Nope".to_string())
        );
        assert_eq!(
            fx.set(at, "max(Sheet3!Z)").unwrap_err(),
            FormulaError::UnknownColumnIn {
                sheet: "Sheet3".to_string(),
                column: "Z".to_string()
            }
        );
        // `!=` is still a comparison.
        fx.set(at, "if(A!=B, 1, 0)").unwrap();
        fx.set(at, "if(A != B, 1, 0)").unwrap();
    }

    #[test]
    fn a_deleted_sheet_or_a_moved_column_shows_ref() {
        let mut fx = Fx::new();
        let at = fx.s1[2];
        fx.set(at, "at(Sheet3!B, 340)").unwrap();
        // The column leaves the sheet it must be in.
        let empty = fx.project.add_worksheet(fx.book1, Some("Sheet6")).unwrap();
        fx.project.move_node(fx.s3[1], empty, 0).unwrap();
        assert_eq!(fx.shown(at), "at(#REF, 340)");
        assert!(fx.tree().formula_has_deleted_reference(at));
        let compiled = fx
            .tree()
            .node(at)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap();
        let inputs = fx
            .tree()
            .formula_inputs(at, &compiled, &compiled.compile().unwrap());
        assert!(!inputs.all_present());
        // Back in place: the formula is whole again.
        fx.project.move_node(fx.s3[1], fx.sheet3, 1).unwrap();
        assert_eq!(fx.shown(at), "at(Sheet3!B, 340)");
        // The sheet is deleted.
        fx.project.remove(fx.sheet3).unwrap();
        assert_eq!(fx.shown(at), "at(#REF, 340)");
        assert!(fx.tree().formula_has_deleted_reference(at));
    }

    #[test]
    fn loops_are_found_project_wide() {
        let mut fx = Fx::new();
        // Sheet1!C reads Sheet3!B; Sheet3!B = mean(Sheet1!C) would close a loop.
        fx.set(fx.s1[2], "max(Sheet3!B)").unwrap();
        let candidate = fx
            .tree()
            .formula_from_letters(fx.s3[1], "mean(Sheet1!C)")
            .unwrap();
        assert!(fx.tree().formula_loop(fx.s3[1], &candidate));
        // Through a third sheet of another workbook.
        fx.set(fx.s3[1], "max([Book2]Sheet5!A)").unwrap();
        let sheet5_a = fx.tree().children(fx.sheet5).unwrap()[0];
        let back = fx
            .tree()
            .formula_from_letters(sheet5_a, "max([Book1]Sheet1!C)")
            .unwrap();
        assert!(fx.tree().formula_loop(sheet5_a, &back));
        // Reading a column that reads nothing is no loop.
        let fine = fx
            .tree()
            .formula_from_letters(sheet5_a, "max([Book1]Sheet3!A)")
            .unwrap();
        assert!(!fx.tree().formula_loop(sheet5_a, &fine));
        // A local loop is refused too.
        fx.set(fx.s1[0], "B*2").unwrap();
        let local = fx.tree().formula_from_letters(fx.s1[1], "A+1").unwrap();
        assert!(fx.tree().formula_loop(fx.s1[1], &local));
    }

    #[test]
    fn a_loop_through_a_paired_x_is_found() {
        let mut fx = Fx::new();
        // Sheet3: A is an X column, B its Y.
        let mut meta = fx
            .tree()
            .node(fx.s3[0])
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .clone();
        meta.role = crate::column::ColumnRole::X;
        fx.project.set_column_meta(fx.s3[0], meta).unwrap();
        // Sheet3!A reads Sheet1!C; Sheet1!C = integral(Sheet3!B) reads B and the
        // X paired with it, Sheet3!A: a loop that names only B.
        fx.set(fx.s3[0], "max(Sheet1!C)").unwrap();
        let candidate = fx
            .tree()
            .formula_from_letters(fx.s1[2], "integral(Sheet3!B)")
            .unwrap();
        assert!(fx.tree().formula_loop(fx.s1[2], &candidate));
        // Without a range or an `at`, no X is read: no loop.
        let candidate = fx
            .tree()
            .formula_from_letters(fx.s1[2], "max(Sheet3!B)")
            .unwrap();
        assert!(!fx.tree().formula_loop(fx.s1[2], &candidate));
    }

    #[test]
    fn a_column_that_left_its_sheet_makes_no_edge() {
        let mut fx = Fx::new();
        // Sheet3!B reads Sheet1!C; Sheet1!C = max(Sheet3!B) is a loop...
        fx.set(fx.s3[1], "max(Sheet1!C)").unwrap();
        let candidate = fx
            .tree()
            .formula_from_letters(fx.s1[2], "max(Sheet3!B)")
            .unwrap();
        assert!(fx.tree().formula_loop(fx.s1[2], &candidate));
        // ...until Sheet3!B leaves Sheet3: the candidate reads nothing there.
        let empty = fx.project.add_worksheet(fx.book1, Some("Sheet6")).unwrap();
        fx.project.move_node(fx.s3[1], empty, 0).unwrap();
        assert!(!fx.tree().formula_loop(fx.s1[2], &candidate));
    }

    #[test]
    fn siblings_may_not_differ_only_by_case() {
        let mut fx = Fx::new();
        let root = fx.project.root();
        // A sheet, a workbook, a folder and a graph.
        assert!(matches!(
            fx.project.add_worksheet(fx.book1, Some("SHEET3")),
            Err(CoreError::DuplicateName(_))
        ));
        assert!(matches!(
            fx.project.add_empty_workbook(root, Some("book1")),
            Err(CoreError::DuplicateName(_))
        ));
        fx.project.add_folder(root, "Mesures").unwrap();
        assert!(matches!(
            fx.project.add_folder(root, "MESURES"),
            Err(CoreError::DuplicateName(_))
        ));
        fx.project
            .add_graph(root, Some("Fig"), Default::default())
            .unwrap();
        assert!(matches!(
            fx.project.add_graph(root, Some("fig"), Default::default()),
            Err(CoreError::DuplicateName(_))
        ));
        // A workbook takes the name of a sibling folder up to case, too.
        assert!(matches!(
            fx.project.rename(fx.book2, "mesures"),
            Err(CoreError::DuplicateName(_))
        ));
        // Renaming a node to its own name in another case is accepted.
        fx.rename(fx.sheet3, "sheet3");
        fx.rename(fx.sheet3, "Sheet3");
        // Columns are written by letter: `a` beside `A` stays allowed.
        fx.project
            .add_column(fx.sheet1, None, Some("a"), Column::from_f64(&[1.0]))
            .unwrap();
        fx.project
            .add_column(fx.sheet1, None, Some("A2"), Column::from_f64(&[1.0]))
            .unwrap();
        fx.project
            .add_column(fx.sheet1, None, Some("a2"), Column::from_f64(&[1.0]))
            .unwrap();
        // A move into a folder holding such a name is refused as well.
        let folder = fx.project.add_folder(root, "Archive").unwrap();
        fx.project
            .add_empty_workbook(folder, Some("BOOK2"))
            .unwrap();
        assert!(matches!(
            fx.project.move_node(fx.book2, folder, 0),
            Err(CoreError::DuplicateName(_))
        ));
    }

    #[test]
    fn automatic_names_skip_a_name_taken_up_to_case() {
        let mut fx = Fx::new();
        let root = fx.project.root();
        fx.project.add_empty_workbook(root, Some("BOOK3")).unwrap();
        // Three windows exist, the generator starts from the count + 1 = Book4...
        let free = fx.project.next_window_name(root, "Book");
        assert!(!free.eq_ignore_ascii_case("book1") && !free.eq_ignore_ascii_case("book2"));
        assert!(!free.eq_ignore_ascii_case("book3"), "{free}");
        // ... and a sheet name is skipped too.
        let book = fx.project.add_empty_workbook(root, Some("Calc")).unwrap();
        fx.project.add_worksheet(book, Some("SHEET3")).unwrap();
        fx.project.add_worksheet(book, Some("x")).unwrap();
        let sheet = fx.project.add_worksheet(book, None).unwrap();
        let name = fx.tree().node(sheet).unwrap().name().to_string();
        assert_eq!(name, "Sheet4", "SHEET3 is taken up to case");
    }

    /// An older file may hold `Blanc` and `blanc`: it loads, and a formula that
    /// names them is refused as ambiguous.
    #[test]
    fn twins_from_an_older_file_load_and_are_ambiguous_to_a_formula() {
        let id = NodeId::from_raw;
        let node = |raw: u64, name: &str, parent: Option<u64>, kind: NodeKind| {
            Node::with_parent(id(raw), name, parent.map(id), kind).unwrap()
        };
        let nodes = vec![
            node(
                1,
                "Project",
                None,
                NodeKind::Folder {
                    children: vec![id(2)],
                },
            ),
            node(
                2,
                "Book1",
                Some(1),
                NodeKind::Workbook {
                    sheets: vec![id(3), id(4), id(5)],
                    meta: WindowMeta::default(),
                },
            ),
            node(
                3,
                "Blanc",
                Some(2),
                NodeKind::Worksheet {
                    columns: vec![id(6)],
                    raw: None,
                },
            ),
            node(
                4,
                "blanc",
                Some(2),
                NodeKind::Worksheet {
                    columns: vec![id(7)],
                    raw: None,
                },
            ),
            node(
                5,
                "Own",
                Some(2),
                NodeKind::Worksheet {
                    columns: vec![id(8)],
                    raw: None,
                },
            ),
            node(6, "A", Some(3), NodeKind::Column(Column::from_f64(&[1.0]))),
            node(7, "A", Some(4), NodeKind::Column(Column::from_f64(&[1.0]))),
            node(8, "A", Some(5), NodeKind::Column(Column::from_f64(&[1.0]))),
        ];
        let tree = Tree::from_nodes(id(1), nodes).expect("an older file with twins loads");
        assert_eq!(
            tree.formula_from_letters(id(8), "max(Blanc!A)")
                .unwrap_err(),
            FormulaError::AmbiguousName("Blanc".to_string())
        );
        assert_eq!(
            tree.formula_from_letters(id(8), "max(BLANC!A)")
                .unwrap_err(),
            FormulaError::AmbiguousName("BLANC".to_string())
        );
    }

    /// A transposed sheet `Sheet1ᵀ` is called with a plain uppercase `T`
    /// (#494), and displayed with its real name, without quotes. Witness: a
    /// bare-name reader that stops at `ᵀ`, or a display that quotes it.
    #[test]
    fn a_plain_t_calls_a_transposed_sheet() {
        let mut fx = Fx::new();
        let t = fx.project.add_worksheet(fx.book1, Some("Sheet1ᵀ")).unwrap();
        let tc = columns(&mut fx.project, t, 2);
        let t2 = fx
            .project
            .add_worksheet(fx.book1, Some("Sheet1ᵀ 2"))
            .unwrap();
        let t2c = columns(&mut fx.project, t2, 2);
        let at = fx.s3[3];
        for (typed, shown) in [
            ("max(Sheet1T!B)", "max(Sheet1ᵀ!B)"),
            ("max(sheet1T!b)", "max(Sheet1ᵀ!B)"),
            ("max(Sheet1ᵀ!B)", "max(Sheet1ᵀ!B)"),
        ] {
            fx.set(at, typed).unwrap();
            let formula = fx.tree().formula_from_letters(at, typed).unwrap();
            assert_eq!(formula.columns(), BTreeSet::from([tc[1]]), "{typed}");
            assert_eq!(fx.shown(at), shown, "{typed}");
        }
        // A lowercase t does not read as the mark.
        assert!(matches!(
            fx.set(at, "max(Sheet1t!B)"),
            Err(FormulaError::UnknownSheet(_))
        ));
        // A name with a space needs its quotes.
        let formula = fx
            .tree()
            .formula_from_letters(at, "max('Sheet1T 2'!B)")
            .unwrap();
        assert_eq!(formula.columns(), BTreeSet::from([t2c[1]]));
        // Same for a workbook of another book.
        let t5 = fx.project.add_worksheet(fx.book2, Some("Sheet5ᵀ")).unwrap();
        let t5c = columns(&mut fx.project, t5, 2);
        let formula = fx
            .tree()
            .formula_from_letters(at, "max([Book2]Sheet5T!B)")
            .unwrap();
        assert_eq!(formula.columns(), BTreeSet::from([t5c[1]]));
    }

    /// The workbook name folds too: `[Book1ᵀ]` is called `[Book1T]`.
    #[test]
    fn a_plain_t_calls_a_workbook_with_the_mark() {
        let mut fx = Fx::new();
        let root = fx.project.root();
        let book = fx.project.add_empty_workbook(root, Some("Calcᵀ")).unwrap();
        let sheet = fx.project.add_worksheet(book, Some("Sheet1")).unwrap();
        let cols = columns(&mut fx.project, sheet, 2);
        let formula = fx
            .tree()
            .formula_from_letters(fx.s1[2], "max([CalcT]Sheet1!B)")
            .unwrap();
        assert_eq!(formula.columns(), BTreeSet::from([cols[1]]));
    }

    /// An older file holds `Sheet1T` and `Sheet1ᵀ`: the exact tier wins, so
    /// each formula keeps its meaning, and the displayed text reads back to the
    /// same ids (invariant 11). Witness: one folded tier gives `AmbiguousName`.
    #[test]
    fn the_exact_name_wins_over_the_folded_one() {
        let id = NodeId::from_raw;
        let node = |raw: u64, name: &str, parent: Option<u64>, kind: NodeKind| {
            Node::with_parent(id(raw), name, parent.map(id), kind).unwrap()
        };
        let sheet = |raw: u64, name: &str, col: u64| {
            node(
                raw,
                name,
                Some(2),
                NodeKind::Worksheet {
                    columns: vec![id(col)],
                    raw: None,
                },
            )
        };
        let nodes = vec![
            node(
                1,
                "Project",
                None,
                NodeKind::Folder {
                    children: vec![id(2)],
                },
            ),
            node(
                2,
                "Book1",
                Some(1),
                NodeKind::Workbook {
                    sheets: vec![id(3), id(4), id(5)],
                    meta: WindowMeta::default(),
                },
            ),
            sheet(3, "Sheet1T", 6),
            sheet(4, "Sheet1ᵀ", 7),
            sheet(5, "Own", 8),
            node(6, "A", Some(3), NodeKind::Column(Column::from_f64(&[1.0]))),
            node(7, "A", Some(4), NodeKind::Column(Column::from_f64(&[1.0]))),
            node(8, "A", Some(5), NodeKind::Column(Column::from_f64(&[1.0]))),
        ];
        let tree = Tree::from_nodes(id(1), nodes).expect("both names load");
        let user = tree.formula_from_letters(id(8), "max(Sheet1T!A)").unwrap();
        assert_eq!(user.columns(), BTreeSet::from([id(6)]));
        let mark = tree.formula_from_letters(id(8), "max(Sheet1ᵀ!A)").unwrap();
        assert_eq!(mark.columns(), BTreeSet::from([id(7)]));
        // Round trip: the displayed text reads back to the same ids.
        let mut meta = tree
            .node(id(8))
            .and_then(Node::as_column)
            .unwrap()
            .meta()
            .clone();
        for formula in [user, mark] {
            let ids = formula.columns();
            meta.formula = Some(formula);
            let mut tree = tree.clone();
            tree.column_mut(id(8)).unwrap().set_meta(meta.clone());
            let shown = tree.formula_letters(id(8)).unwrap();
            let again = tree.formula_for_entry(id(8), &shown).unwrap();
            assert_eq!(again.columns(), ids, "{shown}");
        }
    }

    /// A name that differs from `Sheet1ᵀ` only by the mark read as `T`, in any
    /// case, is refused as a sibling, both ways; the generator skips it.
    #[test]
    fn siblings_may_not_differ_only_by_the_transpose_mark() {
        let mut fx = Fx::new();
        fx.project.add_worksheet(fx.book1, Some("Sheet1ᵀ")).unwrap();
        for name in ["Sheet1T", "Sheet1t", "SHEET1T"] {
            assert!(
                matches!(
                    fx.project.add_worksheet(fx.book1, Some(name)),
                    Err(CoreError::DuplicateName(_))
                ),
                "{name}"
            );
        }
        fx.project.add_worksheet(fx.book2, Some("Sheet1ᵀ")).unwrap();
        assert!(matches!(
            fx.project.add_worksheet(fx.book2, Some("Sheet1T")),
            Err(CoreError::DuplicateName(_))
        ));
        let other = fx.project.add_worksheet(fx.book1, Some("Other")).unwrap();
        assert!(matches!(
            fx.project.rename(other, "sheet1ᵀ"),
            Err(CoreError::DuplicateName(_))
        ));
    }
}
