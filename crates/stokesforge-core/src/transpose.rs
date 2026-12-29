//! Linked transposed sheets (#253): analyzing a **row** of a sheet
//! means analyzing a column of a transposed sheet.
//!
//! Analysis stays entirely in columns. A sheet "`<Source>ᵀ`" carries
//! an x' column (the x' of the source columns) then one column per requested
//! row ("Row 10"). A source with no x' on any Y column is read in **index
//! mode** (#493): the x' column holds the rank 1, 2, 3... of the Y columns,
//! only in the transposed sheet (the link keeps `NaN` bits; the source is never
//! written). The link is a **recomputable snapshot**: it remembers what
//! it read ([`TransposeSourceColumn`]) and the sheet is called *stale* when the
//! source no longer matches it, *modified* when a value of a column created by
//! the link has been edited. Neither state is stored: they are derived from
//! the tree (like the staleness of a calculation). A link over a formula
//! column stays up to date as long as the recalculation pass finds the same
//! type and the same values there: the pass then writes nothing and the column
//! keeps its version (#439).
//!
//! With the **Recalculate automatically** box checked (#463,
//! [`TransposeLink::auto_recalc`], the default of a new link) the sheet follows
//! its source: the recalculation pass of the session calls
//! [`Project::follow_transpose`] outside the history, like an analysis pass.
//! Following rewrites only what differs (a column recomputed to the same
//! numbers keeps its version), never a modified sheet, never a deleted column.
//! Unchecked, the sheet is the snapshot described above.
//!
//! The link is carried by the tree ([`Tree::transposes`]), like calculations:
//! it travels with the history snapshots and the file.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::column::{Column, ColumnMeta, ColumnRole, ColumnType, ColumnValues, MixedCell};
use crate::error::{CoreError, CoreResult};
use crate::id::NodeId;
use crate::name::same_name_ignoring_case;
use crate::node::NodeKind;
use crate::project::{spreadsheet_name, Project};
use crate::tree::Tree;

/// The suffix of the name of a transposed sheet.
pub const TRANSPOSE_MARK: char = '\u{1D40}';

/// Name of the x' column in the transposed sheet.
pub const TRANSPOSE_X_NAME: &str = "x'";

/// What a source column had when the link read it: its
/// identifier, its version (type and values) and its x' (as bits, `NaN` if
/// absent). A version does not cover the metadata: the x' is therefore
/// kept separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransposeSourceColumn {
    /// The source column.
    pub column: NodeId,
    /// Its version as read.
    pub version: u64,
    /// Its x' as read, in `f64` bits (`NaN`: none).
    pub x_prime_bits: u64,
}

/// A "row" column of the transposed sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransposedRow {
    /// The row of the source, 0 = the first.
    pub row: usize,
    /// The column of the transposed sheet that carries it.
    pub column: NodeId,
    /// The fingerprint of its values at the last write by the link.
    pub stamp: u64,
}

/// The link of a transposed sheet with its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransposeLink {
    /// The source sheet.
    pub source: NodeId,
    /// The x' column in the transposed sheet.
    pub x_column: NodeId,
    /// The fingerprint of its values at the last write by the link.
    pub x_stamp: u64,
    /// The requested rows, in the order they were requested.
    pub rows: Vec<TransposedRow>,
    /// The source columns as the link read them, in the order
    /// of the sheet.
    pub inputs: Vec<TransposeSourceColumn>,
    /// The "Recalculate automatically" box (#463): the sheet follows its
    /// source by itself. A new link is checked; a file written before the box
    /// existed opens unchecked.
    pub auto_recalc: bool,
}

/// The derived state of a transposed sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TransposeState {
    /// What the source contains no longer matches what the link read.
    pub stale: bool,
    /// A value of a column created by the link has been edited.
    pub modified: bool,
}

/// What the link of a transposed sheet contains, to write it into a
/// file (persistence does not touch the link fields one by one).
impl TransposeLink {
    /// The source columns as the link would read them in `tree` now.
    pub fn current_inputs(&self, tree: &Tree) -> Vec<TransposeSourceColumn> {
        read_inputs(tree, self.source)
    }

    /// The state of the link in `tree`.
    pub fn state(&self, tree: &Tree) -> TransposeState {
        let current = read_inputs(tree, self.source);
        let stale = current != self.inputs;
        let changed = |column: NodeId, stamp: u64| {
            tree.node(column)
                .and_then(|n| n.as_column())
                .is_some_and(|c| content_stamp(c) != stamp)
        };
        let modified = changed(self.x_column, self.x_stamp)
            || self.rows.iter().any(|r| changed(r.column, r.stamp));
        TransposeState { stale, modified }
    }

    /// The link read no x' at all (#493): its x' column holds the rank
    /// 1, 2, 3... of the Y columns, not x' values of the source.
    pub fn is_index_mode(&self) -> bool {
        is_index_mode(&self.inputs)
    }

    /// The link read real x' and the source now has none on any Y column
    /// (#493, A5): a followed sheet keeps its numbers and reads Out of date;
    /// only an explicit recalculation switches it to 1, 2, 3...
    pub fn lost_x_prime(&self, tree: &Tree) -> bool {
        !self.inputs.is_empty()
            && !self.is_index_mode()
            && is_index_mode(&read_inputs(tree, self.source))
    }
}

/// The fingerprint of the **numeric content** of a column (FNV-1a 64 bits, stable
/// from one Rust version to another: it is written to the file). A
/// type change that keeps the same numbers does not change it; an empty
/// cell counts as `NaN`, a text is hashed with a mark.
pub fn content_stamp(column: &Column) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    fn feed(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(PRIME);
        }
    }
    let canonical = |v: f64| {
        if v.is_nan() {
            f64::NAN.to_bits()
        } else {
            v.to_bits()
        }
    };
    let mut hash = OFFSET;
    match column.values() {
        ColumnValues::Float(values) => {
            for v in values.iter() {
                feed(&mut hash, &canonical(*v).to_le_bytes());
            }
        }
        ColumnValues::Mixed(cells) => {
            for cell in cells.iter() {
                match cell {
                    MixedCell::Empty => feed(&mut hash, &f64::NAN.to_bits().to_le_bytes()),
                    MixedCell::Number(v) => feed(&mut hash, &canonical(*v).to_le_bytes()),
                    MixedCell::Text(text) => {
                        feed(&mut hash, &[0xFF]);
                        feed(&mut hash, text.as_bytes());
                    }
                }
            }
        }
    }
    hash
}

/// The refusal that names the first Y column of `source` a link cannot read:
/// text in it, or an x' missing while others have one. `None` if every Y
/// column can be transposed. A source where **no** Y column has an x' is
/// readable: the link numbers its columns 1, 2, 3... (index mode, #493). This is
/// what keeps an automatic sheet from following (#463, banner "Out of date").
pub fn unfollowable_column(tree: &Tree, source: NodeId) -> Option<CoreError> {
    let node = tree.node(source)?;
    let has_finite_x_prime = |id: &NodeId| {
        tree.node(*id)
            .and_then(|n| n.as_column())
            .is_some_and(|c| c.meta().role == ColumnRole::Y && has_x_prime(c))
    };
    let any_x_prime = node.children().iter().any(has_finite_x_prime);
    for (position, id) in node.children().iter().enumerate() {
        let Some(child) = tree.node(*id) else {
            continue;
        };
        let Some(column) = child.as_column() else {
            continue;
        };
        if column.meta().role != ColumnRole::Y {
            continue;
        }
        let letter = spreadsheet_name(position);
        let name = child.name().to_string();
        if !is_numeric(column) {
            return Some(CoreError::TransposeNotNumeric { letter, name });
        }
        if any_x_prime && !has_x_prime(column) {
            return Some(CoreError::TransposeNoXPrime { letter, name });
        }
    }
    None
}

fn has_x_prime(column: &Column) -> bool {
    column.meta().x_prime.is_some_and(f64::is_finite)
}

/// Whether the inputs of a link carry no x' at all (index mode, #493): the
/// transposed sheet then numbers the Y columns 1, 2, 3... by rank.
fn is_index_mode(inputs: &[TransposeSourceColumn]) -> bool {
    !inputs.is_empty()
        && inputs
            .iter()
            .all(|i| !f64::from_bits(i.x_prime_bits).is_finite())
}

/// The values of the x' column of a transposed sheet: the x' of each input, or
/// in index mode its rank (base 1). A pure function of the inputs.
fn x_prime_values(inputs: &[TransposeSourceColumn]) -> Vec<f64> {
    if is_index_mode(inputs) {
        (1..=inputs.len()).map(|n| n as f64).collect()
    } else {
        inputs
            .iter()
            .map(|i| f64::from_bits(i.x_prime_bits))
            .collect()
    }
}

/// The generated long name of the x' column of a transposed sheet.
const INDEX_LONG_NAME: &str = "Column number";

fn x_long_name(source_name: &str, index_mode: bool) -> String {
    if index_mode {
        INDEX_LONG_NAME.to_string()
    } else {
        format!("x' of {source_name}")
    }
}

/// The columns of `source` as a link would read them now.
pub(crate) fn read_inputs(tree: &Tree, source: NodeId) -> Vec<TransposeSourceColumn> {
    let Ok(children) = tree.children(source) else {
        return Vec::new();
    };
    children
        .iter()
        .filter_map(|id| {
            let column = tree.node(*id)?.as_column()?;
            // Only Y columns are transposed (#253): an X, an error
            // bar or a label is not a curve of the row.
            if column.meta().role != ColumnRole::Y {
                return None;
            }
            Some(TransposeSourceColumn {
                column: *id,
                version: column.version(),
                x_prime_bits: column
                    .meta()
                    .x_prime
                    .map_or(f64::NAN.to_bits(), |v| v.to_bits()),
            })
        })
        .collect()
}

/// Reads the columns of `source` and refuses the first one that is not
/// transposable.
fn checked_inputs(tree: &Tree, source: NodeId) -> CoreResult<Vec<TransposeSourceColumn>> {
    let node = tree.get(source)?;
    if !node.kind().is_worksheet() {
        return Err(CoreError::Structure(format!(
            "{source} is not a worksheet but {}",
            node.kind().with_article()
        )));
    }
    if node.children().is_empty() {
        return Err(CoreError::Structure(
            "the worksheet has no column to transpose".to_string(),
        ));
    }
    if let Some(refusal) = unfollowable_column(tree, source) {
        return Err(refusal);
    }
    let inputs = read_inputs(tree, source);
    if inputs.is_empty() {
        return Err(CoreError::Structure(
            "the worksheet has no Y column to transpose".to_string(),
        ));
    }
    Ok(inputs)
}

/// The numbers of the source columns, read once for all the rows wanted.
struct SourceCells(Vec<Arc<Vec<f64>>>);

impl SourceCells {
    fn read(tree: &Tree, inputs: &[TransposeSourceColumn]) -> Self {
        Self(
            inputs
                .iter()
                .map(|i| {
                    tree.node(i.column)
                        .and_then(|n| n.as_column())
                        .and_then(Column::numeric_view)
                        .unwrap_or_default()
                })
                .collect(),
        )
    }

    /// The cells of `row` across the columns: `NaN` where a column is empty
    /// there or shorter.
    fn row(&self, row: usize) -> Vec<f64> {
        self.0
            .iter()
            .map(|values| values.get(row).copied().unwrap_or(f64::NAN))
            .collect()
    }
}

/// One row of a worksheet, as its transposed sheet would hold it: what
/// [`read_row`] returns.
#[derive(Debug, Clone)]
pub struct RowRead {
    /// The x' column of the transposed sheet.
    pub x: Vec<f64>,
    /// The column "Row N" of the transposed sheet.
    pub y: Vec<f64>,
    /// No Y column has an x' (#493): `x` numbers them 1, 2, 3...
    pub index_mode: bool,
    /// The source columns as read, the base a row preview is valid for.
    pub inputs: Vec<TransposeSourceColumn>,
}

impl RowRead {
    /// Whether `values` are the numbers of the row, a missing cell matching a
    /// missing cell.
    pub fn same_values(&self, values: &[f64]) -> bool {
        same_cells(&self.y, values)
    }
}

/// Whether two runs of cells hold the same numbers, a missing cell (`NaN`)
/// matching a missing cell.
pub fn same_cells(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()))
}

/// Reads the row `row` (0 = the first) of the worksheet `source` without
/// writing anything: the numbers and the refusals are those of
/// [`Project::transpose_rows`] on the source as it is now.
///
/// The refusals scan the mixed columns for text: cache the result by snapshot
/// revision, never call this every frame. A row past the end of the columns
/// gives all `NaN`, so the caller checks that the row exists.
pub fn read_row(tree: &Tree, source: NodeId, row: usize) -> CoreResult<RowRead> {
    let inputs = checked_inputs(tree, source)?;
    if let Some((sheet, _)) = tree.transposed_from(source) {
        if let Some(refusal) = tree.transpose_loop_refusal(sheet) {
            return Err(refusal);
        }
    }
    let y = inputs
        .iter()
        .map(|i| {
            tree.node(i.column)
                .and_then(|n| n.as_column())
                .map_or(f64::NAN, |c| c.values().number_at(row))
        })
        .collect();
    Ok(RowRead {
        x: x_prime_values(&inputs),
        y,
        index_mode: is_index_mode(&inputs),
        inputs,
    })
}

fn is_numeric(column: &Column) -> bool {
    match column.values() {
        ColumnValues::Float(_) => true,
        ColumnValues::Mixed(cells) => !cells.iter().any(|c| matches!(c, MixedCell::Text(_))),
    }
}

/// The name of the transposed sheet of the sheet named `source_name`.
pub fn transposed_name(source_name: &str) -> String {
    format!("{source_name}{TRANSPOSE_MARK}")
}

impl Project {
    /// Creates or completes the transposed sheet of `source` with the rows
    /// `rows` (0 = the first) and returns that sheet. Atomic.
    ///
    /// - The sheet is named "`<Source>ᵀ`"; if that name is taken by a
    ///   sheet not linked to `source`, "`<Source>ᵀ 2`", etc. Only
    ///   a sheet already linked to `source` is reused.
    /// - A row already present reuses its column; otherwise a column
    ///   "Row N" is added at the end of the sheet.
    /// - Only columns with the Y role are transposed (the others are skipped).
    /// - Every Y column of `source` must be numeric, and carry an x' if any
    ///   other does: otherwise the refusal names the column
    ///   (`CoreError::TransposeNotNumeric`, `TransposeNoXPrime`). If **no** Y
    ///   column has an x', the x' column holds their rank 1, 2, 3... (index
    ///   mode, #493; long name "Column number"). A column shorter than the
    ///   row gives `NaN`.
    /// - If the sheet is stale but not modified, its linked columns are
    ///   refreshed first. Modified, it is not overwritten: the new
    ///   columns are read from the current state of the source, and the link
    ///   keeps its reading (it stays stale).
    /// - A checked sheet whose source has a column calculating from it is
    ///   refused (`CoreError::TransposeSourceReadsIt`, #484), before any write.
    pub fn transpose_rows(&mut self, source: NodeId, rows: &[usize]) -> CoreResult<NodeId> {
        let before = self.tree().clone();
        let result = self.transpose_rows_inner(source, rows);
        if result.is_err() {
            self.replace_tree(before);
        }
        result
    }

    fn transpose_rows_inner(&mut self, source: NodeId, rows: &[usize]) -> CoreResult<NodeId> {
        if rows.is_empty() {
            return Err(CoreError::Structure("no row to transpose".to_string()));
        }
        let inputs = checked_inputs(self.tree(), source)?;
        let existing = self
            .tree()
            .transposed_from(source)
            .map(|(sheet, link)| (sheet, link.clone()));
        let (sheet, mut link, fresh_sheet) = match existing {
            Some((sheet, link)) => (sheet, link, false),
            None => {
                let sheet = self.create_transposed_sheet(source)?;
                let link = TransposeLink {
                    source,
                    x_column: sheet,
                    x_stamp: 0,
                    rows: Vec::new(),
                    inputs: Vec::new(),
                    auto_recalc: true,
                };
                (sheet, link, true)
            }
        };
        let state = if fresh_sheet {
            TransposeState::default()
        } else {
            link.state(self.tree())
        };
        // #484: a checked sheet whose source has a column calculating from it
        // is refused in every state, even when nothing would be read from the
        // source. A fresh sheet has no loop.
        if !fresh_sheet {
            if let Some(refusal) = self.tree().transpose_loop_refusal(sheet) {
                return Err(refusal);
            }
        }
        // A stale, untouched sheet is refreshed first: it would otherwise be
        // inconsistent (new columns longer than the old ones).
        let refresh = fresh_sheet || (state.stale && !state.modified);
        let mut seen = Vec::new();
        for row in rows {
            if !seen.contains(row) {
                seen.push(*row);
            }
        }
        for row in &seen {
            if !link.rows.iter().any(|r| {
                r.row == *row
                    && self
                        .tree()
                        .node(r.column)
                        .is_some_and(|n| n.as_column().is_some())
            }) {
                link.rows.retain(|r| r.row != *row);
                let placeholder = TransposedRow {
                    row: *row,
                    column: sheet,
                    stamp: 0,
                };
                link.rows.push(placeholder);
            }
        }
        self.write_transpose(sheet, &mut link, &inputs, refresh, &seen)?;
        if refresh {
            link.inputs = inputs;
        }
        Arc::make_mut(self.tree_arc_mut())
            .transposes_mut()
            .insert(sheet, Arc::new(link));
        Ok(sheet)
    }

    /// Refreshes the transposed sheet `sheet` from its source: rewrites
    /// the values of all its linked columns (those the user edited
    /// lose their changes), recreates those that disappeared and
    /// re-reads the source. Atomic. Refused with
    /// `CoreError::TransposeSourceReadsIt` (#484) while the box is checked
    /// and a column of the source calculates from the sheet.
    pub fn recalculate_transpose(&mut self, sheet: NodeId) -> CoreResult<()> {
        let before = self.tree().clone();
        let result = self.recalculate_transpose_inner(sheet);
        if result.is_err() {
            self.replace_tree(before);
        }
        result
    }

    fn recalculate_transpose_inner(&mut self, sheet: NodeId) -> CoreResult<()> {
        let mut link =
            self.tree().transpose_link(sheet).cloned().ok_or_else(|| {
                CoreError::Structure(format!("{sheet} is not a transposed sheet"))
            })?;
        let inputs = checked_inputs(self.tree(), link.source)?;
        if let Some(refusal) = self.tree().transpose_loop_refusal(sheet) {
            return Err(refusal);
        }
        let rows: Vec<usize> = link.rows.iter().map(|r| r.row).collect();
        self.write_transpose(sheet, &mut link, &inputs, true, &rows)?;
        link.inputs = inputs;
        Arc::make_mut(self.tree_arc_mut())
            .transposes_mut()
            .insert(sheet, Arc::new(link));
        Ok(())
    }

    /// **Outside history**, called by the session's recalculation pass (#463):
    /// makes the checked transposed sheet `sheet` follow its source. Does
    /// nothing (`Ok(false)`) unless the box is checked, the source changed
    /// and no value of the sheet was typed by hand. Rewrites only the linked
    /// columns whose numbers differ (an identical column keeps its version,
    /// #439), never recreates a deleted column (E8), then re-reads the
    /// source. A source that cannot be followed (text, partial x') leaves the sheet
    /// as it is and returns the refusal that names the column. Returns whether
    /// a column was really written.
    pub fn follow_transpose(&mut self, sheet: NodeId) -> CoreResult<bool> {
        let Some(link) = self.tree().transpose_link(sheet).cloned() else {
            return Ok(false);
        };
        if !link.auto_recalc {
            return Ok(false);
        }
        let state = link.state(self.tree());
        if !state.stale || state.modified {
            return Ok(false);
        }
        // #493, A5: never switch to increments by itself.
        if link.lost_x_prime(self.tree()) {
            return Ok(false);
        }
        let before = self.tree().clone();
        let result = self.follow_transpose_inner(sheet, link);
        if result.is_err() {
            self.replace_tree(before);
        }
        result
    }

    fn follow_transpose_inner(
        &mut self,
        sheet: NodeId,
        mut link: TransposeLink,
    ) -> CoreResult<bool> {
        let inputs = checked_inputs(self.tree(), link.source)?;
        let x_values = x_prime_values(&inputs);
        let index_mode = is_index_mode(&inputs);
        let source_name = self.tree().get(link.source)?.name().to_string();
        let cells = SourceCells::read(self.tree(), &inputs);
        let mut written = false;
        let is_column = |project: &Self, id: NodeId| {
            id != sheet
                && project
                    .tree()
                    .node(id)
                    .is_some_and(|n| n.as_column().is_some())
        };
        if is_column(self, link.x_column) {
            written |= self.overwrite_if_changed(link.x_column, x_values)?;
            self.refresh_x_long_name(link.x_column, &source_name, index_mode)?;
            link.x_stamp = self.stamp_of(link.x_column)?;
        }
        for index in 0..link.rows.len() {
            let TransposedRow { row, column, .. } = link.rows[index];
            if !is_column(self, column) {
                continue;
            }
            written |= self.overwrite_if_changed(column, cells.row(row))?;
            link.rows[index].stamp = self.stamp_of(column)?;
        }
        link.inputs = inputs;
        Arc::make_mut(self.tree_arc_mut())
            .transposes_mut()
            .insert(sheet, Arc::new(link));
        Ok(written)
    }

    /// Like [`Project::overwrite`], but leaves the column (and its version)
    /// alone when it is numeric and already holds these very numbers.
    fn overwrite_if_changed(&mut self, column: NodeId, data: Vec<f64>) -> CoreResult<bool> {
        let new = ColumnValues::Float(Arc::new(data));
        let same = self
            .tree()
            .node(column)
            .and_then(|n| n.as_column())
            .is_some_and(|c| c.column_type() == ColumnType::Numeric && *c.values() == new);
        if same {
            return Ok(false);
        }
        self.restore_column(column, ColumnType::Numeric, new)?;
        Ok(true)
    }

    /// Checks or unchecks the "Recalculate automatically" box of the
    /// transposed sheet `sheet` (#463). Checking is refused while its source
    /// calculates from it, directly or through another sheet (rule 3): the
    /// refusal names the column. Atomic. The values are not touched here: the
    /// session pass follows right after the command.
    pub fn set_transpose_auto(&mut self, sheet: NodeId, auto: bool) -> CoreResult<()> {
        let mut link =
            self.tree().transpose_link(sheet).cloned().ok_or_else(|| {
                CoreError::Structure(format!("{sheet} is not a transposed sheet"))
            })?;
        if auto && !link.auto_recalc {
            if let Some(refusal) = self.tree().transpose_check_refusal(sheet) {
                return Err(refusal);
            }
        }
        link.auto_recalc = auto;
        Arc::make_mut(self.tree_arc_mut())
            .transposes_mut()
            .insert(sheet, Arc::new(link));
        Ok(())
    }

    /// Creates the transposed sheet of `source`, empty, right after it.
    fn create_transposed_sheet(&mut self, source: NodeId) -> CoreResult<NodeId> {
        let book = self
            .tree()
            .parent(source)?
            .ok_or_else(|| CoreError::Structure("the worksheet has no workbook".to_string()))?;
        let base = transposed_name(self.tree().get(source)?.name());
        let name = self.free_child_name(book, &base)?;
        let index = self
            .tree()
            .children(book)?
            .iter()
            .position(|c| *c == source)
            .map_or(usize::MAX, |i| i + 1);
        let index = index.min(self.tree().children(book)?.len());
        self.insert_node(
            book,
            index,
            &name,
            NodeKind::Worksheet {
                columns: Vec::new(),
                raw: None,
            },
        )
    }

    /// `base`, or "`base` 2", "`base` 3"…: the first free name.
    fn free_child_name(&self, parent: NodeId, base: &str) -> CoreResult<String> {
        let taken = |name: &str| {
            self.tree().children(parent).is_ok_and(|kids| {
                kids.iter()
                    .filter_map(|k| self.tree().node(*k))
                    .any(|n| same_name_ignoring_case(n.name(), name))
            })
        };
        let mut candidate = base.to_string();
        let mut n = 2u32;
        while taken(&candidate) {
            candidate = format!("{base} {n}");
            n += 1;
        }
        Ok(candidate)
    }

    /// Writes the columns of the link. `refresh`: all of them (x' and rows already there),
    /// otherwise only those of `fresh_rows` that have no column yet.
    /// Missing columns are created. Updates the fingerprints written.
    fn write_transpose(
        &mut self,
        sheet: NodeId,
        link: &mut TransposeLink,
        inputs: &[TransposeSourceColumn],
        refresh: bool,
        fresh_rows: &[usize],
    ) -> CoreResult<()> {
        let source_name = self.tree().get(link.source)?.name().to_string();
        let x_values = x_prime_values(inputs);
        let index_mode = is_index_mode(inputs);
        let cells = SourceCells::read(self.tree(), inputs);
        let unit = common_unit(self.tree(), inputs);

        // The x' column.
        let x_exists = link.x_column != sheet
            && self
                .tree()
                .node(link.x_column)
                .is_some_and(|n| n.as_column().is_some());
        if !x_exists {
            let mut column = Column::from_f64(&x_values);
            column.set_meta(ColumnMeta {
                role: ColumnRole::X,
                long_name: x_long_name(&source_name, index_mode),
                ..ColumnMeta::default()
            });
            let name = self.free_child_name(sheet, TRANSPOSE_X_NAME)?;
            link.x_column = self.add_column(sheet, Some(0), Some(&name), column)?;
            link.x_stamp = self.stamp_of(link.x_column)?;
        } else if refresh {
            self.overwrite(link.x_column, x_values)?;
            self.refresh_x_long_name(link.x_column, &source_name, index_mode)?;
            link.x_stamp = self.stamp_of(link.x_column)?;
        }

        // The rows.
        for index in 0..link.rows.len() {
            let TransposedRow { row, column, .. } = link.rows[index];
            let present = column != sheet
                && self
                    .tree()
                    .node(column)
                    .is_some_and(|n| n.as_column().is_some());
            let data = cells.row(row);
            if !present {
                if !fresh_rows.contains(&row) && !refresh {
                    continue;
                }
                let mut created = Column::from_f64(&data);
                created.set_meta(ColumnMeta {
                    role: ColumnRole::Y,
                    unit: unit.clone(),
                    long_name: format!("Row {} of {source_name}", row.saturating_add(1)),
                    ..ColumnMeta::default()
                });
                let name =
                    self.free_child_name(sheet, &format!("Row {}", row.saturating_add(1)))?;
                let id = self.add_column(sheet, None, Some(&name), created)?;
                link.rows[index].column = id;
                link.rows[index].stamp = self.stamp_of(id)?;
            } else if refresh {
                self.overwrite(column, data)?;
                link.rows[index].stamp = self.stamp_of(column)?;
            }
        }
        Ok(())
    }

    /// Gives the x' column the long name of the mode it is in (#493), unless
    /// the user renamed it.
    fn refresh_x_long_name(
        &mut self,
        column: NodeId,
        source_name: &str,
        index_mode: bool,
    ) -> CoreResult<()> {
        let Some(mut meta) = self
            .tree()
            .node(column)
            .and_then(|n| n.as_column())
            .map(|c| c.meta().clone())
        else {
            return Ok(());
        };
        if meta.long_name != INDEX_LONG_NAME && !meta.long_name.starts_with("x' of ") {
            return Ok(());
        }
        let wanted = x_long_name(source_name, index_mode);
        if meta.long_name != wanted {
            meta.long_name = wanted;
            self.set_column_meta(column, meta)?;
        }
        Ok(())
    }

    /// Replaces type and values of `column` with these numbers (new version).
    fn overwrite(&mut self, column: NodeId, data: Vec<f64>) -> CoreResult<()> {
        self.restore_column(
            column,
            ColumnType::Numeric,
            ColumnValues::Float(Arc::new(data)),
        )
    }

    fn stamp_of(&self, column: NodeId) -> CoreResult<u64> {
        self.tree()
            .node(column)
            .and_then(|n| n.as_column())
            .map(content_stamp)
            .ok_or(CoreError::UnknownNode(column))
    }

    /// Makes the name of the transposed sheets follow a renamed sheet:
    /// "Newᵀ" for the sheet that carried "Oldᵀ" (or "Oldᵀ 2").
    /// A sheet the user renamed in their own way keeps its name. A
    /// name that is not free or not valid leaves the sheet as it is.
    pub(crate) fn follow_source_rename(&mut self, source: NodeId, old_name: &str) {
        let Some((sheet, _)) = self.tree().transposed_from(source) else {
            return;
        };
        let Some(current) = self.tree().node(sheet).map(|n| n.name().to_string()) else {
            return;
        };
        let old_base = transposed_name(old_name);
        let Some(suffix) = current.strip_prefix(&old_base) else {
            return;
        };
        let Some(new_name) = self.tree().node(source).map(|n| n.name().to_string()) else {
            return;
        };
        let wanted = format!("{}{suffix}", transposed_name(&new_name));
        let Ok(Some(book)) = self.tree().parent(sheet) else {
            return;
        };
        let free = self.tree().children(book).is_ok_and(|kids| {
            !kids
                .iter()
                .filter(|k| **k != sheet)
                .filter_map(|k| self.tree().node(*k))
                .any(|n| same_name_ignoring_case(n.name(), &wanted))
        });
        if free {
            let _ = self.rename_without_follow(sheet, &wanted);
        }
    }

    /// Removes the links whose source or transposed sheet no longer exists:
    /// the remaining sheet becomes ordinary, nothing is lost.
    pub(crate) fn prune_transposes(&mut self) {
        let dead: Vec<NodeId> = self
            .tree()
            .transposes()
            .iter()
            .filter(|(sheet, link)| {
                self.tree().node(**sheet).is_none() || self.tree().node(link.source).is_none()
            })
            .map(|(sheet, _)| *sheet)
            .collect();
        if dead.is_empty() {
            return;
        }
        let tree = Arc::make_mut(self.tree_arc_mut());
        for sheet in dead {
            tree.transposes_mut().remove(&sheet);
        }
    }
}

/// The common unit of the source columns, empty if they differ.
fn common_unit(tree: &Tree, inputs: &[TransposeSourceColumn]) -> String {
    let mut units = inputs.iter().filter_map(|i| {
        tree.node(i.column)?
            .as_column()
            .map(|c| c.meta().unit.clone())
    });
    let Some(first) = units.next() else {
        return String::new();
    };
    if units.all(|u| u == first) {
        first
    } else {
        String::new()
    }
}

/// The links, as the tree carries them.
pub type TransposeLinks = BTreeMap<NodeId, Arc<TransposeLink>>;
