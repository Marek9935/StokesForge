//! The table of computed values the application shows and copies (#564):
//! the live zone of the analysis window and the Results pane draw the same
//! [`ResultTable`] and offer the same copy gestures.
//!
//! The text of the table is built here, without egui: the cells hold the exact
//! numbers, [`ResultTable::tsv`] and [`ResultTable::html`] write them with a
//! dot and **no rounding**, the uncertainty in its own column. The app puts the
//! two texts on the clipboard together (`text/plain` and `text/html`), so that
//! a paste in Excel or Word is a real table (`app/result_table.rs`).

use stokesforge_analysis::ops::OperationKind;
use stokesforge_core::number_format::{format_exact, format_results, format_value_and_uncertainty};
use stokesforge_core::{SeriesRef, SeriesResult, Tree};

use crate::analysis::{series_label, value_label, value_unit, with_unit, AnalysisForm};
use crate::r_squared::{level_of_value, RSquaredLevel};
use crate::tr;

/// What a cell holds.
#[derive(Debug, Clone, PartialEq)]
pub enum CellKind {
    /// Nothing (a value the series does not have).
    Empty,
    /// A name or a label: copied as it is.
    Text(String),
    /// A number: `shown` is the rounded text on screen, `exact` the number the
    /// copy gestures give (`NaN`: an empty cell in the copied table).
    Number { shown: String, exact: f64 },
}

/// A cell and the R² level that tints it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub kind: CellKind,
    pub level: RSquaredLevel,
}

impl Cell {
    pub fn empty() -> Self {
        Self::of(CellKind::Empty)
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::of(CellKind::Text(text.into()))
    }

    pub fn number(shown: impl Into<String>, exact: f64) -> Self {
        Self::of(CellKind::Number {
            shown: shown.into(),
            exact,
        })
    }

    fn of(kind: CellKind) -> Self {
        Self {
            kind,
            level: RSquaredLevel::Good,
        }
    }

    /// The text of the cell in a copied table.
    pub fn copy_text(&self) -> String {
        match &self.kind {
            CellKind::Empty => String::new(),
            CellKind::Text(text) => text.clone(),
            CellKind::Number { exact, .. } => bare_number(*exact),
        }
    }

    /// The text on screen.
    pub fn shown(&self) -> &str {
        match &self.kind {
            CellKind::Empty => "",
            CellKind::Text(text) | CellKind::Number { shown: text, .. } => text,
        }
    }

    /// The bare exact number of a numeric cell (double-click, copy icon).
    pub fn exact(&self) -> Option<f64> {
        match self.kind {
            CellKind::Number { exact, .. } => Some(exact),
            _ => None,
        }
    }
}

/// The exact number, with a dot, without unit or uncertainty; empty when not
/// finite.
pub fn bare_number(value: f64) -> String {
    if value.is_nan() {
        String::new()
    } else {
        format_exact(value)
    }
}

/// Headers and rows of cells.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResultTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl ResultTable {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn text_rows(&self) -> Vec<Vec<String>> {
        let mut out = vec![self.headers.clone()];
        out.extend(
            self.rows
                .iter()
                .map(|row| row.iter().map(Cell::copy_text).collect()),
        );
        out
    }

    /// Headers then values, tab-separated (the clipboard format of the grid:
    /// `stokesforge_core::tsv`), exact numbers with a dot.
    pub fn tsv(&self) -> String {
        stokesforge_core::tsv::encode(&self.text_rows())
    }

    /// The same cells as an HTML `<table>` (text escaped), which Excel and
    /// Word paste as a real table.
    pub fn html(&self) -> String {
        let rows = self.text_rows();
        let mut out = String::from("<table>\n");
        for (index, row) in rows.iter().enumerate() {
            let tag = if index == 0 { "th" } else { "td" };
            out.push_str("<tr>");
            for cell in row {
                out.push_str(&format!("<{tag}>{}</{tag}>", escape_html(cell)));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
        out
    }
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// What the zone knows of one series while the values are computed in the
/// background (#564).
#[derive(Debug, Clone, Copy)]
pub enum SeriesValues<'a> {
    Ready(&'a SeriesResult),
    /// Not computed yet: "Calculating…" in place of its values.
    Calculating,
    /// The series could not be computed: empty cells.
    Failed,
}

/// The values of the series, one row per value (name), then for each series its
/// value and, when any value of that series has one, its uncertainty in its own
/// column. The value column is titled "Value" for a single series, else with
/// the series label.
pub fn values_table(tree: &Tree, series: &[SeriesRef], values: &[SeriesValues<'_>]) -> ResultTable {
    let ready = |rank: usize| match values.get(rank) {
        Some(SeriesValues::Ready(result)) => Some(*result),
        _ => None,
    };
    let mut keys: Vec<(String, Option<usize>)> = Vec::new();
    for result in (0..values.len()).filter_map(ready) {
        for v in &result.values {
            let key = (v.key.clone(), v.index);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    // R² first: it stays visible for a fit.
    keys.sort_by_key(|(key, _)| key != crate::r_squared::R_SQUARED_KEY);
    let mut headers = vec![tr!("results-header-name")];
    let mut columns: Vec<(usize, bool)> = Vec::new();
    for rank in 0..values.len() {
        let with_error = ready(rank).is_some_and(|r| {
            r.values
                .iter()
                .any(|v| v.error.is_some_and(|e| e.is_finite() && e > 0.0))
        });
        headers.push(if series.len() == 1 {
            tr!("results-header-value")
        } else {
            series
                .get(rank)
                .map_or_else(String::new, |s| series_label(tree, s))
        });
        if with_error {
            headers.push(tr!("results-header-uncertainty"));
        }
        columns.push((rank, with_error));
    }
    let blank = |row: &mut Vec<Cell>, rank: usize, with_error: bool| {
        row.push(match values.get(rank) {
            Some(SeriesValues::Calculating) => Cell::text(tr!("analysis-calculating")),
            _ => Cell::empty(),
        });
        if with_error {
            row.push(Cell::empty());
        }
    };
    let mut rows = Vec::new();
    for (key, index) in &keys {
        let mut row = vec![Cell::text(value_label(key, *index))];
        for &(rank, with_error) in &columns {
            let found = ready(rank)
                .and_then(|r| r.values.iter().find(|v| &v.key == key && v.index == *index));
            match found {
                Some(v) => {
                    let (shown, error) = format_value_and_uncertainty(v.value, v.error);
                    let unit = series
                        .get(rank)
                        .map_or_else(String::new, |s| value_unit(tree, s, key));
                    let mut cell = Cell::number(with_unit(shown, &unit), v.value);
                    cell.level = level_of_value(key, v.value);
                    row.push(cell);
                    if with_error {
                        row.push(match (error, v.error) {
                            (Some(text), Some(e)) => Cell::number(text, e.abs()),
                            _ => Cell::empty(),
                        });
                    }
                }
                None => blank(&mut row, rank, with_error),
            }
        }
        rows.push(row);
    }
    // No series ready yet: one row that says so.
    if rows.is_empty()
        && values
            .iter()
            .any(|v| matches!(v, SeriesValues::Calculating))
    {
        let mut row = vec![Cell::empty()];
        for &(rank, with_error) in &columns {
            blank(&mut row, rank, with_error);
        }
        rows.push(row);
    }
    ResultTable { headers, rows }
}

/// The table of a calculation: one row per series, one column per value
/// (`R²` first), each followed by its uncertainty column when a series has one.
pub fn series_table(tree: &Tree, series: &[SeriesRef], results: &[SeriesResult]) -> ResultTable {
    let mut keys: Vec<(String, Option<usize>)> = Vec::new();
    for result in results {
        for v in &result.values {
            let key = (v.key.clone(), v.index);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys.sort_by_key(|(key, _)| key != crate::r_squared::R_SQUARED_KEY);
    let find = |rank: usize, key: &str, index: Option<usize>| {
        results
            .get(rank)
            .and_then(|r| r.values.iter().find(|v| v.key == key && v.index == index))
    };
    let mut headers = vec![String::new()];
    let mut with_error = Vec::new();
    for (key, index) in &keys {
        let has = (0..series.len()).any(|rank| {
            find(rank, key, *index)
                .is_some_and(|v| v.error.is_some_and(|e| e.is_finite() && e > 0.0))
        });
        let label = value_label(key, *index);
        headers.push(label.clone());
        if has {
            headers.push(tr!("results-header-uncertainty-of", name = label.as_str()));
        }
        with_error.push(has);
    }
    let mut rows = Vec::new();
    for (rank, s) in series.iter().enumerate() {
        let mut row = vec![Cell::text(series_label(tree, s))];
        for ((key, index), has) in keys.iter().zip(&with_error) {
            match find(rank, key, *index) {
                Some(v) => {
                    let (shown, error) = format_value_and_uncertainty(v.value, v.error);
                    let unit = value_unit(tree, s, key);
                    let mut cell = Cell::number(with_unit(shown, &unit), v.value);
                    cell.level = level_of_value(key, v.value);
                    row.push(cell);
                    if *has {
                        row.push(match (error, v.error) {
                            (Some(text), Some(e)) => Cell::number(text, e.abs()),
                            _ => Cell::empty(),
                        });
                    }
                }
                None => {
                    row.push(Cell::empty());
                    if *has {
                        row.push(Cell::empty());
                    }
                }
            }
        }
        rows.push(row);
    }
    ResultTable { headers, rows }
}

/// Does the window of this family show a live results zone? Corrections,
/// baselines and smoothing produce columns, not values.
pub fn shows_values(kind: OperationKind) -> bool {
    !matches!(
        kind,
        OperationKind::Baseline | OperationKind::Correct | OperationKind::Smooth
    )
}

/// One calculation of a column in the column-results window (#564): its
/// title, its inputs and its table, `None` when the calculation holds no
/// values yet (a file saved by an older version: Recalculate fills it).
#[derive(Debug, Clone, PartialEq)]
pub struct ResultBlock {
    pub calculation: stokesforge_core::NodeId,
    pub title: String,
    pub inputs: Vec<String>,
    pub table: Option<ResultTable>,
}

/// The blocks with a table as one TSV text: per block its title, then the
/// table with its headers, a blank line between blocks.
pub fn blocks_tsv(blocks: &[ResultBlock]) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for block in blocks {
        let Some(table) = &block.table else {
            continue;
        };
        if !rows.is_empty() {
            rows.push(Vec::new());
        }
        rows.push(vec![block.title.clone()]);
        rows.extend(table.text_rows());
    }
    stokesforge_core::tsv::encode(&rows)
}

/// The same blocks as HTML: a heading per block, then its `<table>`.
pub fn blocks_html(blocks: &[ResultBlock]) -> String {
    let mut out = String::new();
    for block in blocks {
        let Some(table) = &block.table else {
            continue;
        };
        out.push_str(&format!("<p>{}</p>\n", escape_html(&block.title)));
        out.push_str(&table.html());
    }
    out
}

/// The inputs the calculation reads, as copyable text lines: the series, the
/// reference column or instrument response, the ranges.
pub fn input_lines(form: &AnalysisForm, tree: &Tree) -> Vec<String> {
    operation_input_lines(
        tree,
        &form.series,
        form.aux.as_ref(),
        form.operation().as_ref(),
    )
}

/// [`input_lines`] for what a kept calculation stores (the column-results
/// window, #564).
pub fn operation_input_lines(
    tree: &Tree,
    series: &[SeriesRef],
    aux: Option<&stokesforge_core::AuxRef>,
    operation: Option<&stokesforge_analysis::ops::Operation>,
) -> Vec<String> {
    use stokesforge_analysis::ops::Operation;
    let mut lines: Vec<String> = series
        .iter()
        .map(|s| {
            let name = series_label(tree, s);
            tr!("analysis-input-series", name = name.as_str())
        })
        .collect();
    if let Some(aux) = aux {
        let reference = crate::analysis::reference_label(tree, aux);
        lines.push(tr!(
            "analysis-reference-line",
            reference = reference.as_str()
        ));
    }
    let range = |(from, to): (f64, f64)| {
        let (from, to) = (format_results(from), format_results(to));
        tr!(
            "analysis-input-range",
            from = from.as_str(),
            to = to.as_str()
        )
    };
    match operation {
        Some(Operation::Fit { range: Some(r), .. } | Operation::Peaks { range: Some(r), .. }) => {
            lines.push(range(*r));
        }
        Some(Operation::Reconvolution { spec, .. }) => {
            if let Some(window) = spec.window {
                lines.push(range(window));
            }
        }
        Some(Operation::Integrate { spec }) => {
            lines.extend(spec.ranges.iter().copied().map(range));
        }
        _ => {}
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ResultTable {
        ResultTable {
            headers: vec!["Name".into(), "Value".into(), "±".into()],
            rows: vec![
                vec![
                    Cell::text("a<b & \"c\""),
                    Cell::number("0.300", 0.1 + 0.2),
                    Cell::number("0.012", f64::NAN),
                ],
                vec![Cell::text("tab\there"), Cell::empty(), Cell::empty()],
            ],
        }
    }

    /// The TSV carries the exact numbers with a dot, an empty cell for a NaN,
    /// and quotes a cell with a tab.
    #[test]
    fn the_tsv_holds_the_exact_numbers_and_an_empty_cell_for_nan() {
        let tsv = sample().tsv();
        let lines: Vec<&str> = tsv.lines().collect();
        assert_eq!(lines[0], "Name\tValue\t±");
        assert_eq!(lines[1], "\"a<b & \"\"c\"\"\"\t0.30000000000000004\t");
        assert_eq!(lines[2], "\"tab\there\"\t\t");
    }

    /// The HTML has the same cells, with `<`, `&` and quotes escaped.
    #[test]
    fn the_html_has_the_same_cells_escaped() {
        let html = sample().html();
        assert!(html.starts_with("<table>"), "{html}");
        assert!(html.contains("<th>Name</th><th>Value</th><th>±</th>"));
        assert!(html
            .contains("<td>a&lt;b &amp; &quot;c&quot;</td><td>0.30000000000000004</td><td></td>"));
        assert!(!html.contains("a<b"), "escaped");
    }

    /// The bare number of a cell: exact, no rounding, nothing for NaN.
    #[test]
    fn the_bare_number_is_exact() {
        assert_eq!(bare_number(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(bare_number(f64::NAN), "");
        assert_eq!(Cell::number("0.300", 0.1 + 0.2).exact(), Some(0.1 + 0.2));
        assert_eq!(Cell::text("x").exact(), None);
    }
}
