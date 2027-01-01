//! Linked transposed sheets (#253): analyzing a **row** of a sheet
//! means analyzing a column of a transposed sheet.
//!
//! Analysis stays entirely in columns. A sheet "`<Source>ᵀ`" carries
//! an x' column (the x' of the source columns) then one column per requested
//! row. A row on which every Y column's X holds the same number keeps it
//! (#784): the column is named after it ("450 nm") and holds it as x'.
//! Otherwise (no X, text, empty or date-time cell) it is named after the row
//! number ("Row 10").
//!
//! A link follows either that **X value** or the **row number**
//! ([`FollowMode`], chosen in the banner of the sheet). By value, each read
//! looks it up again in the X column of every Y column: it must be found
//! exactly once in each, on the same row (exact `f64` equality). Otherwise the
//! whole sheet keeps its numbers, out of date
//! ([`TransposeLink::missing_value`]). The same rules refuse a transposition
//! whose clicked value is ambiguous. A column without a value follows its row
//! number in both modes.
//!
//! A source with no x' on any Y column is read in **index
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

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::column::{Column, ColumnMeta, ColumnRole, ColumnType, ColumnValues, MixedCell};
use crate::compose::x_for;
use crate::error::{CoreError, CoreResult};
use crate::id::NodeId;
use crate::name::{check_name, same_name_ignoring_case};
use crate::node::NodeKind;
use crate::number_format::format_exact;
use crate::project::{spreadsheet_name, Project};
use crate::tree::Tree;
use crate::XDisagreement;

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

/// The X column a source Y column is paired with, as the link read it (#784).
/// Kept apart from [`TransposeSourceColumn`] so that an older build, which
/// ignores it, does not see the sheet stale and rewrite it by row number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransposeXInput {
    /// The Y column.
    pub y: NodeId,
    /// Its X column, by the rule of the graphs ([`crate::compose::x_for`]).
    pub x: NodeId,
    /// The version of the X column as read.
    pub version: u64,
}

/// What the "row" columns of a transposed sheet follow in their source (#784).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowMode {
    /// The value of X of the row, wherever it moves.
    XValue,
    /// The row number (#253).
    RowNumber,
}

/// A "row" column of the transposed sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransposedRow {
    /// The row of the source, 0 = the first: where the value was last found
    /// for a column that follows one.
    pub row: usize,
    /// The column of the transposed sheet that carries it.
    pub column: NodeId,
    /// The fingerprint of its values at the last write by the link.
    pub stamp: u64,
    /// The X value it follows, in `f64` bits; `None`: it follows the row
    /// number. Always `None` in [`FollowMode::RowNumber`].
    pub value: Option<u64>,
}

impl TransposedRow {
    /// Whether this column is the one of a click on `row`, which stands for
    /// the value `clicked`.
    fn matches(&self, clicked: Option<f64>, row: usize) -> bool {
        match self.value {
            Some(bits) => clicked == Some(f64::from_bits(bits)),
            None => clicked.is_none() && self.row == row,
        }
    }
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
    /// The X columns of those Y columns (#784). `None`: a link written before
    /// they were read, which an edit of an X does not make stale.
    pub x_inputs: Option<Vec<TransposeXInput>>,
    /// What the "row" columns follow (#784). A link written before the choice
    /// existed, or whose source has no X column, follows the row number.
    pub follow: FollowMode,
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
    pub fn current_inputs(
        &self,
        tree: &Tree,
    ) -> (Vec<TransposeSourceColumn>, Vec<TransposeXInput>) {
        (
            read_inputs(tree, self.source),
            read_x_inputs(tree, self.source),
        )
    }

    /// The state of the link in `tree`.
    pub fn state(&self, tree: &Tree) -> TransposeState {
        let current = read_inputs(tree, self.source);
        let stale = current != self.inputs
            || self
                .x_inputs
                .as_ref()
                .is_some_and(|read| *read != read_x_inputs(tree, self.source));
        let changed = |column: NodeId, stamp: u64| {
            tree.node(column)
                .and_then(|n| n.as_column())
                .is_some_and(|c| content_stamp(c) != stamp)
        };
        let modified = changed(self.x_column, self.x_stamp)
            || self.rows.iter().any(|r| changed(r.column, r.stamp));
        TransposeState { stale, modified }
    }

    /// For each of `rows` of the source, the column of the transposed sheet
    /// that stands for it, by the value of its X (#784) or by its number.
    pub fn row_columns(&self, tree: &Tree, rows: &[usize]) -> Vec<Option<NodeId>> {
        let grids = (self.follow == FollowMode::XValue)
            .then(|| XGrids::new(tree, &read_inputs(tree, self.source)));
        rows.iter()
            .map(|&row| {
                let clicked = grids
                    .as_ref()
                    .and_then(|grids| grids.clicked(tree, row).unwrap_or(None));
                self.rows
                    .iter()
                    .find(|r| r.matches(clicked, row))
                    .map(|r| r.column)
            })
            .collect()
    }

    /// Why a followed X value cannot be read any more (#784), for the first
    /// column still there: the sheet then keeps all its numbers. `None` if
    /// every value is found.
    pub fn missing_value(&self, tree: &Tree) -> Option<CoreError> {
        let mut followed = self
            .rows
            .iter()
            .filter(|r| r.value.is_some())
            .filter(|r| tree.node(r.column).is_some_and(|n| n.as_column().is_some()))
            .peekable();
        followed.peek()?;
        let grids = XGrids::new(tree, &read_inputs(tree, self.source));
        followed.find_map(|r| grids.row_of(tree, r).err())
    }

    /// Why this sheet cannot follow X values at all (#784): none of its
    /// columns holds one or has one on its row (no X column, only text, empty
    /// or date-time cells). `None` if at least one could.
    pub fn value_follow_refusal(&self, tree: &Tree) -> Option<CoreError> {
        if self.rows.iter().any(|r| r.value.is_some()) {
            return None;
        }
        let mut live = self
            .rows
            .iter()
            .filter_map(|r| Some((r, tree.node(r.column)?.as_column()?)))
            .peekable();
        let usable = if live.peek().is_none() {
            !read_x_inputs(tree, self.source).is_empty()
        } else {
            let grids = XGrids::new(tree, &read_inputs(tree, self.source));
            let stale = self.state(tree).stale;
            // Grids that disagree have values: the choice says why it refuses.
            live.any(|(r, column)| {
                (stale && held_value(column.meta()).is_some())
                    || !matches!(grids.row_x(tree, r.row), Ok(None))
            })
        };
        (!usable).then(|| CoreError::TransposeNoXValue {
            source_sheet: tree
                .node(self.source)
                .map(|n| n.name().to_string())
                .unwrap_or_default(),
        })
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
fn read_inputs(tree: &Tree, source: NodeId) -> Vec<TransposeSourceColumn> {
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

/// The X column of each Y column of `source` that has one, in sheet order.
fn read_x_inputs(tree: &Tree, source: NodeId) -> Vec<TransposeXInput> {
    read_inputs(tree, source)
        .into_iter()
        .filter_map(|input| {
            let x = x_for(tree, input.column)?;
            let version = tree.node(x)?.as_column()?.version();
            Some(TransposeXInput {
                y: input.column,
                x,
                version,
            })
        })
        .collect()
}

/// What a link keeps of the X columns: `None` without any, so that the file of
/// such a sheet stays as it was.
fn tracked_x_inputs(tree: &Tree, source: NodeId) -> Option<Vec<TransposeXInput>> {
    Some(read_x_inputs(tree, source)).filter(|read| !read.is_empty())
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

/// The value of X the Y columns have in common on a row, with its unit.
struct RowX {
    value: f64,
    unit: String,
}

/// Position letters and name of a column.
fn letter_and_name(tree: &Tree, column: NodeId) -> (String, String) {
    (
        tree.column_letters(column).unwrap_or_default(),
        tree.node(column)
            .map(|n| n.name().to_string())
            .unwrap_or_default(),
    )
}

fn unit_of(tree: &Tree, column: NodeId) -> String {
    tree.node(column)
        .and_then(|n| n.as_column())
        .map(|c| c.meta().unit.clone())
        .unwrap_or_default()
}

/// The refusal of two X columns that do not hold the same value on row `row`.
fn x_disagrees(tree: &Tree, row: usize, x: NodeId, other: NodeId) -> CoreError {
    let cell = |column: NodeId| {
        let value = tree
            .node(column)
            .and_then(|n| n.as_column())
            .and_then(Column::numeric_view)
            .and_then(|values| values.get(row).copied())
            .unwrap_or(f64::NAN);
        value_label(value, &unit_of(tree, column))
    };
    let (letter, name) = letter_and_name(tree, x);
    let (other_letter, other_name) = letter_and_name(tree, other);
    CoreError::TransposeXDisagrees(Box::new(XDisagreement {
        row: row.saturating_add(1),
        letter,
        name,
        value: cell(x),
        other_letter,
        other_name,
        other_value: cell(other),
    }))
}

/// The X column of one or several Y columns, its values indexed.
struct Grid {
    column: NodeId,
    unit: String,
    date_time: bool,
    values: Arc<Vec<f64>>,
    /// Value to the first row that holds it, and whether another one does.
    rows: HashMap<u64, (usize, bool)>,
}

/// The key of a value in [`Grid::rows`]: exact equality, `-0` being `0`.
fn value_key(value: f64) -> u64 {
    (value + 0.0).to_bits()
}

/// The X columns of the Y columns of a source (#784), read once per operation:
/// a sheet may transpose every row of its source, and searching the X column
/// again for each would grow with the square of the number of rows.
struct XGrids {
    grids: Vec<Grid>,
    /// Each Y column with the grid that is its X.
    inputs: Vec<(NodeId, Option<usize>)>,
}

impl XGrids {
    fn new(tree: &Tree, inputs: &[TransposeSourceColumn]) -> Self {
        let mut grids: Vec<Grid> = Vec::new();
        let inputs = inputs
            .iter()
            .map(|input| {
                let x =
                    x_for(tree, input.column).and_then(|x| Some((x, tree.node(x)?.as_column()?)));
                let grid = x.map(|(x, column)| {
                    if let Some(at) = grids.iter().position(|g| g.column == x) {
                        return at;
                    }
                    let values = column.numeric_view().unwrap_or_default();
                    let mut rows = HashMap::with_capacity(values.len());
                    for (row, value) in values.iter().enumerate() {
                        if value.is_finite() {
                            rows.entry(value_key(*value))
                                .and_modify(|found: &mut (usize, bool)| found.1 = true)
                                .or_insert((row, false));
                        }
                    }
                    grids.push(Grid {
                        column: x,
                        unit: column.meta().unit.clone(),
                        date_time: column.column_type() == ColumnType::DateTime,
                        values,
                        rows,
                    });
                    grids.len() - 1
                });
                (input.column, grid)
            })
            .collect();
        Self { grids, inputs }
    }

    /// The one value every Y column has as X on row `row`. `None` if one of
    /// them has none: no X, a text or empty cell, or a date-time column (its
    /// number is a timestamp nobody reads in a column name). An error if two
    /// of them differ.
    fn row_x(&self, tree: &Tree, row: usize) -> CoreResult<Option<RowX>> {
        let mut first: Option<(NodeId, f64)> = None;
        let mut unit: Option<&str> = None;
        let mut every = true;
        for (_, grid) in &self.inputs {
            let cell = grid
                .map(|at| &self.grids[at])
                .filter(|grid| !grid.date_time)
                .and_then(|grid| Some((grid, *grid.values.get(row)?)))
                .filter(|(_, value)| value.is_finite());
            let Some((grid, value)) = cell else {
                every = false;
                continue;
            };
            match first {
                None => first = Some((grid.column, value)),
                Some((other, seen)) if seen != value => {
                    return Err(x_disagrees(tree, row, other, grid.column));
                }
                Some(_) => {}
            }
            unit = Some(match unit {
                Some(unit) if unit != grid.unit => "",
                _ => &grid.unit,
            });
        }
        Ok(first.filter(|_| every).map(|(_, value)| RowX {
            value,
            unit: unit.unwrap_or_default().to_string(),
        }))
    }

    /// The value a click on `row` makes the column follow: that of
    /// [`XGrids::row_x`], refused if an X column holds it more than once.
    fn clicked(&self, tree: &Tree, row: usize) -> CoreResult<Option<f64>> {
        let Some(x) = self.row_x(tree, row)? else {
            return Ok(None);
        };
        self.find(tree, x.value)?;
        Ok(Some(x.value))
    }

    /// The row that holds `value` now: found once in the X of every Y column,
    /// and on the same row in all.
    fn find(&self, tree: &Tree, value: f64) -> CoreResult<usize> {
        let mut found: Option<(NodeId, usize)> = None;
        for (y, grid) in &self.inputs {
            let Some(grid) = grid.map(|at| &self.grids[at]) else {
                let (letter, name) = letter_and_name(tree, *y);
                return Err(CoreError::TransposeNoXColumn {
                    value: format_exact(value),
                    letter,
                    name,
                });
            };
            let label = || value_label(value, &grid.unit);
            let Some(&(row, again)) = grid.rows.get(&value_key(value)) else {
                let (letter, name) = letter_and_name(tree, grid.column);
                return Err(CoreError::TransposeValueNotFound {
                    value: label(),
                    letter,
                    name,
                });
            };
            if again {
                let (letter, name) = letter_and_name(tree, grid.column);
                return Err(CoreError::TransposeValueDuplicated {
                    value: label(),
                    letter,
                    name,
                });
            }
            match found {
                None => found = Some((grid.column, row)),
                Some((other, at)) if at != row => {
                    return Err(x_disagrees(tree, at, other, grid.column));
                }
                Some(_) => {}
            }
        }
        Ok(found.map_or(0, |(_, row)| row))
    }

    /// The row of the source that `entry` reads now.
    fn row_of(&self, tree: &Tree, entry: &TransposedRow) -> CoreResult<usize> {
        match entry.value {
            None => Ok(entry.row),
            Some(bits) => self.find(tree, f64::from_bits(bits)),
        }
    }
}

/// Whether `name` and `long_name` are still the ones written for the X value
/// `value` (#784): the name "450 nm", "450 nm (2)" or "450", the long name
/// "450 nm" or "450".
fn carries_value_label(name: &str, long_name: &str, value: f64) -> bool {
    let number = format_exact(value);
    // A second column of one value is numbered: "450 nm (2)".
    let base = match name.rfind(" (") {
        Some(at) if name.ends_with(')') => &name[..at],
        _ => name,
    };
    if base == number {
        // The unit a name cannot hold is in the long name only.
        long_name
            .strip_prefix(&number)
            .is_some_and(|unit| unit.is_empty() || unit.starts_with(' '))
    } else {
        base.strip_prefix(&number)
            .is_some_and(|unit| unit.starts_with(' '))
            && long_name == base
    }
}

/// The X value the data of a column were read at, when its x' is the one the
/// link wrote: the long name states it (#784).
fn held_value(meta: &ColumnMeta) -> Option<f64> {
    let value = meta.x_prime?;
    let rest = meta.long_name.strip_prefix(&format_exact(value))?;
    (rest.is_empty() || rest.starts_with(' ')).then_some(value)
}

/// Whether `name` and `long_name` are still those of a column named after its
/// row number: "Row 2" or "Row 2 2", "Row 2 of Sheet1".
fn carries_row_label(name: &str, long_name: &str) -> bool {
    let Some(rest) = name.strip_prefix("Row ") else {
        return false;
    };
    let number = rest.split(' ').next().unwrap_or_default();
    number.parse::<usize>().is_ok() && long_name.starts_with(&format!("Row {number} of "))
}

/// The refusal a transposition of `rows` of `source` would meet because of the
/// X values (#784): grids that disagree, or a value present twice. `None` when
/// the sheet follows, or would follow, the row number. The interface offers
/// that mode next to it.
pub fn transpose_value_refusal(tree: &Tree, source: NodeId, rows: &[usize]) -> Option<CoreError> {
    let follow = tree
        .transposed_from(source)
        .map_or(FollowMode::XValue, |(_, link)| link.follow);
    if follow == FollowMode::RowNumber {
        return None;
    }
    let grids = XGrids::new(tree, &read_inputs(tree, source));
    rows.iter().find_map(|row| grids.clicked(tree, *row).err())
}

/// The first column of `source` that a row curve draws and a transposition
/// leaves out: it has an x' but not the role Y (#767). Returns its letter and
/// its name. The application and the scripts refuse on it rather than lose the
/// point without a word.
pub fn x_prime_left_out(tree: &Tree, source: NodeId) -> Option<(String, String)> {
    let columns = tree.children(source).ok()?;
    columns.iter().enumerate().find_map(|(position, id)| {
        let node = tree.node(*id)?;
        let meta = node.as_column()?.meta();
        (meta.role != ColumnRole::Y && meta.x_prime.is_some_and(f64::is_finite))
            .then(|| (spreadsheet_name(position), node.name().to_string()))
    })
}

/// "450 nm", or "450" without a unit: the shortest exact number.
fn value_label(value: f64, unit: &str) -> String {
    let number = format_exact(value);
    if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    }
}

impl Project {
    /// Creates or completes the transposed sheet of `source` with the rows
    /// `rows` (0 = the first) and returns that sheet. Atomic.
    ///
    /// - The sheet is named "`<Source>ᵀ`"; if that name is taken by a
    ///   sheet not linked to `source`, "`<Source>ᵀ 2`", etc. Only
    ///   a sheet already linked to `source` is reused.
    /// - A row already present reuses its column; otherwise a column named
    ///   after its X value, or "Row N" without one (module doc, #784), is added
    ///   at the end of the sheet.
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
    ///
    /// A sheet that follows the X value (#784) also refuses a clicked row
    /// whose value is ambiguous ([`transpose_value_refusal`]).
    pub fn transpose_rows(&mut self, source: NodeId, rows: &[usize]) -> CoreResult<NodeId> {
        self.transpose_rows_atomic(source, rows, false)
    }

    /// Like [`Project::transpose_rows`], but the sheet follows the row number
    /// (#784): a new sheet starts so, an existing one switches to it.
    pub fn transpose_rows_by_number(
        &mut self,
        source: NodeId,
        rows: &[usize],
    ) -> CoreResult<NodeId> {
        self.transpose_rows_atomic(source, rows, true)
    }

    fn transpose_rows_atomic(
        &mut self,
        source: NodeId,
        rows: &[usize],
        by_number: bool,
    ) -> CoreResult<NodeId> {
        let before = self.tree().clone();
        let result = self.transpose_rows_inner(source, rows, by_number);
        if result.is_err() {
            self.replace_tree(before);
        }
        result
    }

    fn transpose_rows_inner(
        &mut self,
        source: NodeId,
        rows: &[usize],
        by_number: bool,
    ) -> CoreResult<NodeId> {
        if rows.is_empty() {
            return Err(CoreError::Structure("no row to transpose".to_string()));
        }
        let inputs = self.checked_transpose_inputs(source)?;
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
                    x_inputs: None,
                    follow: if read_x_inputs(self.tree(), source).is_empty() {
                        FollowMode::RowNumber
                    } else {
                        FollowMode::XValue
                    },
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
        if by_number {
            follow_row_numbers(&mut link);
        }
        // A stale, untouched sheet is refreshed first: it would otherwise be
        // inconsistent (new columns longer than the old ones). Not when a
        // followed value is gone (#784): the sheet keeps its numbers.
        let refresh = fresh_sheet
            || (state.stale && !state.modified && link.missing_value(self.tree()).is_none());
        let mut seen = Vec::new();
        for row in rows {
            if !seen.contains(row) {
                seen.push(*row);
            }
        }
        let grids = XGrids::new(self.tree(), &inputs);
        for row in &seen {
            let clicked = match link.follow {
                FollowMode::XValue => grids.clicked(self.tree(), *row)?,
                FollowMode::RowNumber => None,
            };
            if !link.rows.iter().any(|r| {
                r.matches(clicked, *row)
                    && self
                        .tree()
                        .node(r.column)
                        .is_some_and(|n| n.as_column().is_some())
            }) {
                link.rows.retain(|r| !r.matches(clicked, *row));
                let placeholder = TransposedRow {
                    row: *row,
                    column: sheet,
                    stamp: 0,
                    value: clicked.map(f64::to_bits),
                };
                link.rows.push(placeholder);
            }
        }
        self.write_transpose(sheet, &mut link, &inputs, refresh)?;
        if refresh {
            link.inputs = inputs;
            link.x_inputs = tracked_x_inputs(self.tree(), source);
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
        let inputs = self.checked_transpose_inputs(link.source)?;
        if let Some(refusal) = self.tree().transpose_loop_refusal(sheet) {
            return Err(refusal);
        }
        if let Some(refusal) = link.missing_value(self.tree()) {
            return Err(refusal);
        }
        self.write_transpose(sheet, &mut link, &inputs, true)?;
        link.inputs = inputs;
        link.x_inputs = tracked_x_inputs(self.tree(), link.source);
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
        let inputs = self.checked_transpose_inputs(link.source)?;
        // A value that is gone refuses the whole follow, before any write
        // (#784).
        if let Some(refusal) = link.missing_value(self.tree()) {
            return Err(refusal);
        }
        let x_values = x_prime_values(&inputs);
        let index_mode = is_index_mode(&inputs);
        let source_name = self.tree().get(link.source)?.name().to_string();
        let columns: Vec<Arc<Vec<f64>>> = inputs
            .iter()
            .map(|i| {
                self.tree()
                    .node(i.column)
                    .and_then(|n| n.as_column())
                    .and_then(Column::numeric_view)
                    .unwrap_or_default()
            })
            .collect();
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
        let grids = XGrids::new(self.tree(), &inputs);
        written |= self.relabel_rows(sheet, &link, &source_name, &grids)?;
        for index in 0..link.rows.len() {
            let entry = link.rows[index];
            let column = entry.column;
            if !is_column(self, column) {
                continue;
            }
            let row = grids.row_of(self.tree(), &entry)?;
            link.rows[index].row = row;
            let data: Vec<f64> = columns
                .iter()
                .map(|values| values.get(row).copied().unwrap_or(f64::NAN))
                .collect();
            written |= self.overwrite_if_changed(column, data)?;
            link.rows[index].stamp = self.stamp_of(column)?;
        }
        link.inputs = inputs;
        link.x_inputs = tracked_x_inputs(self.tree(), link.source);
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

    /// Chooses what the "row" columns of the transposed sheet `sheet` follow
    /// (#784). To the X value: each column takes the value of its row, or, on a
    /// stale sheet, the value its data were read at (its x'); a column named after its row number
    /// takes the name and x' of that value. Refused like a transposition if a
    /// value is ambiguous, and if no column has one
    /// ([`TransposeLink::value_follow_refusal`]). Atomic. The values are not
    /// touched here: the session pass follows right after the command.
    pub fn set_transpose_follow(&mut self, sheet: NodeId, follow: FollowMode) -> CoreResult<()> {
        let before = self.tree().clone();
        let result = self.set_transpose_follow_inner(sheet, follow);
        if result.is_err() {
            self.replace_tree(before);
        }
        result
    }

    fn set_transpose_follow_inner(&mut self, sheet: NodeId, follow: FollowMode) -> CoreResult<()> {
        let mut link =
            self.tree().transpose_link(sheet).cloned().ok_or_else(|| {
                CoreError::Structure(format!("{sheet} is not a transposed sheet"))
            })?;
        match follow {
            FollowMode::RowNumber => follow_row_numbers(&mut link),
            FollowMode::XValue if link.follow == FollowMode::XValue => {}
            FollowMode::XValue => {
                if let Some(refusal) = link.value_follow_refusal(self.tree()) {
                    return Err(refusal);
                }
                let grids = XGrids::new(self.tree(), &read_inputs(self.tree(), link.source));
                let stale = link.state(self.tree()).stale;
                let mut unnamed = Vec::new();
                for entry in &mut link.rows {
                    let Some(node) = self.tree().node(entry.column) else {
                        continue;
                    };
                    let Some(meta) = node.as_column().map(Column::meta) else {
                        continue;
                    };
                    // A stale sheet holds the data of an earlier read: its
                    // x', not what its row holds now. Up to date, the data
                    // are those of the row, whatever x' a rename left there.
                    let value = match held_value(meta).filter(|_| stale) {
                        Some(held) => {
                            entry.row = grids.find(self.tree(), held)?;
                            Some(held)
                        }
                        None => grids.clicked(self.tree(), entry.row)?,
                    };
                    entry.value = value.map(f64::to_bits);
                    if value.is_some()
                        && meta.x_prime.is_none()
                        && carries_row_label(node.name(), &meta.long_name)
                    {
                        unnamed.push((entry.column, meta.clone(), entry.row));
                    }
                }
                let source_name = self.tree().get(link.source)?.name().to_string();
                self.rename_row_columns(sheet, &source_name, &grids, unnamed)?;
                if link.x_inputs.is_none() {
                    link.x_inputs = tracked_x_inputs(self.tree(), link.source);
                }
                link.follow = FollowMode::XValue;
            }
        }
        Arc::make_mut(self.tree_arc_mut())
            .transposes_mut()
            .insert(sheet, Arc::new(link));
        Ok(())
    }

    /// Reads the columns of `source` and refuses the first one that is not
    /// transposable.
    fn checked_transpose_inputs(&self, source: NodeId) -> CoreResult<Vec<TransposeSourceColumn>> {
        let node = self.tree().get(source)?;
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
        if let Some(refusal) = unfollowable_column(self.tree(), source) {
            return Err(refusal);
        }
        let inputs = read_inputs(self.tree(), source);
        if inputs.is_empty() {
            return Err(CoreError::Structure(
                "the worksheet has no Y column to transpose".to_string(),
            ));
        }
        Ok(inputs)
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
        self.first_free_name(parent, |n| match n {
            1 => base.to_string(),
            n => format!("{base} {n}"),
        })
    }

    /// The first of `candidate(1)`, `candidate(2)`… no child of `parent` has.
    fn first_free_name(
        &self,
        parent: NodeId,
        candidate: impl Fn(u32) -> String,
    ) -> CoreResult<String> {
        let taken = |name: &str| {
            self.tree().children(parent).is_ok_and(|kids| {
                kids.iter()
                    .filter_map(|k| self.tree().node(*k))
                    .any(|n| same_name_ignoring_case(n.name(), name))
            })
        };
        let mut n = 1u32;
        while taken(&candidate(n)) {
            n += 1;
        }
        Ok(candidate(n))
    }

    /// Writes the columns of the link. `refresh`: all of them (x' and rows already there),
    /// otherwise only the new ones (their `column` is still the sheet).
    /// Missing columns are created. Updates the fingerprints written.
    fn write_transpose(
        &mut self,
        sheet: NodeId,
        link: &mut TransposeLink,
        inputs: &[TransposeSourceColumn],
        refresh: bool,
    ) -> CoreResult<()> {
        let source_name = self.tree().get(link.source)?.name().to_string();
        let x_values = x_prime_values(inputs);
        let index_mode = is_index_mode(inputs);
        let columns: Vec<Arc<Vec<f64>>> = inputs
            .iter()
            .map(|i| {
                self.tree()
                    .node(i.column)
                    .and_then(|n| n.as_column())
                    .and_then(Column::numeric_view)
                    .unwrap_or_default()
            })
            .collect();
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
        let grids = XGrids::new(self.tree(), inputs);
        if refresh {
            // Before the new columns take their names.
            self.relabel_rows(sheet, link, &source_name, &grids)?;
        }
        for index in 0..link.rows.len() {
            let entry = link.rows[index];
            let column = entry.column;
            let fresh = column == sheet;
            if !fresh && !refresh {
                continue;
            }
            let present = !fresh
                && self
                    .tree()
                    .node(column)
                    .is_some_and(|n| n.as_column().is_some());
            let row = match grids.row_of(self.tree(), &entry) {
                Ok(row) => row,
                // A deleted column whose value is gone too stays deleted.
                Err(_) if !fresh && !present => continue,
                Err(refusal) => return Err(refusal),
            };
            link.rows[index].row = row;
            let data: Vec<f64> = columns
                .iter()
                .map(|values| values.get(row).copied().unwrap_or(f64::NAN))
                .collect();
            if !present {
                let (name, long_name, x_prime) =
                    self.row_column_names(sheet, &source_name, &grids, row)?;
                let mut created = Column::from_f64(&data);
                created.set_meta(ColumnMeta {
                    role: ColumnRole::Y,
                    unit: unit.clone(),
                    long_name,
                    x_prime,
                    ..ColumnMeta::default()
                });
                let id = self.add_column(sheet, None, Some(&name), created)?;
                link.rows[index].column = id;
                link.rows[index].stamp = self.stamp_of(id)?;
            } else {
                self.overwrite(column, data)?;
                link.rows[index].stamp = self.stamp_of(column)?;
            }
        }
        Ok(())
    }

    /// Rewrites name, long name and x' of the columns whose row now holds
    /// another X (#784): a column named "450 nm" must not show what was
    /// measured at 400. A column renamed by the user, whose x' was changed, or
    /// named after its row number is left alone. Returns whether one changed.
    fn relabel_rows(
        &mut self,
        sheet: NodeId,
        link: &TransposeLink,
        source_name: &str,
        grids: &XGrids,
    ) -> CoreResult<bool> {
        let mut moved = Vec::new();
        for entry in &link.rows {
            let Some(node) = self.tree().node(entry.column) else {
                continue;
            };
            let Some(meta) = node.as_column().map(Column::meta) else {
                continue;
            };
            let Some(old) = meta.x_prime else {
                continue;
            };
            let Ok(row) = grids.row_of(self.tree(), entry) else {
                continue;
            };
            let now = grids.row_x(self.tree(), row).unwrap_or(None);
            if now.is_some_and(|x| x.value == old)
                || !carries_value_label(node.name(), &meta.long_name, old)
            {
                continue;
            }
            moved.push((entry.column, meta.clone(), row));
        }
        self.rename_row_columns(sheet, source_name, grids, moved)
    }

    /// Gives each column the name, long name and x' of the row it now reads.
    /// Returns whether there was one.
    fn rename_row_columns(
        &mut self,
        sheet: NodeId,
        source_name: &str,
        grids: &XGrids,
        moved: Vec<(NodeId, ColumnMeta, usize)>,
    ) -> CoreResult<bool> {
        // All old names are freed first: a column often takes the value its
        // neighbour had, and must not be numbered "(2)" for it.
        for (column, ..) in &moved {
            let parked = self.free_child_name(sheet, &format!("relabel {column}"))?;
            self.rename_without_follow(*column, &parked)?;
        }
        let changed = !moved.is_empty();
        for (column, mut meta, row) in moved {
            let (name, long_name, x_prime) =
                self.row_column_names(sheet, source_name, grids, row)?;
            self.rename_without_follow(column, &name)?;
            meta.long_name = long_name;
            meta.x_prime = x_prime;
            self.set_column_meta(column, meta)?;
        }
        Ok(changed)
    }

    /// Name, long name and x' of a "row" column (#784).
    fn row_column_names(
        &self,
        sheet: NodeId,
        source_name: &str,
        grids: &XGrids,
        row: usize,
    ) -> CoreResult<(String, String, Option<f64>)> {
        // Grids that disagree have no one value: the row number (reachable
        // by a sheet that follows row numbers only).
        let Some(x) = grids.row_x(self.tree(), row).unwrap_or(None) else {
            let number = row.saturating_add(1);
            let name = self.free_child_name(sheet, &format!("Row {number}"))?;
            return Ok((name, format!("Row {number} of {source_name}"), None));
        };
        let label = value_label(x.value, &x.unit);
        // A unit such as "1/cm" cannot be part of a name: the number alone.
        let base = if check_name(&format!("{label} (99)")).is_ok() {
            label.clone()
        } else {
            format_exact(x.value)
        };
        let numbered = |base: &str, n: u32| match n {
            1 => base.to_string(),
            n => format!("{base} ({n})"),
        };
        let name = self.first_free_name(sheet, |n| numbered(&base, n))?;
        // The long name is the value alone, with the unit a name cannot hold.
        Ok((name, label, Some(x.value)))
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

/// Makes every column of `link` follow its row number.
fn follow_row_numbers(link: &mut TransposeLink) {
    link.follow = FollowMode::RowNumber;
    for entry in &mut link.rows {
        entry.value = None;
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
