//! Invariant 1 guard: no model mutation outside a command (#695).
//!
//! `stokesforge-core` is the model. A `pub fn …(&mut self …)` added there opens
//! a write path that is not undoable unless a command of `stokesforge-commands`
//! wraps it. This guard lists every `pub fn` of `crates/stokesforge-core/src`
//! whose first parameter is `&mut self` (one-line and split-line signatures) and
//! compares the list with [`FROZEN`], **exact both ways**: a new mutator fails
//! until it is reviewed (its command exists, or it is not a model write) and
//! added here; a removed one fails until it is deleted from the list.
//!
//! Obvious limits, all stated:
//! - only `&mut self` receivers are listed (also `&'a mut self`, `self: &mut Self`,
//!   and the `const` / `unsafe` / `async` qualifiers of `pub fn`): a free function taking
//!   `&mut Tree` (`pub fn f(tree: &mut Tree)`) is not seen, nor is `pub(crate) fn`
//!   or a trait method (no `pub`);
//! - an entry is `<file under src>::<impl type>::<method>`; the impl type is read
//!   from the closest `impl` line at column 0 above;
//! - `//` comments are skipped, `#[cfg(test)]` modules are not (none holds a
//!   `pub fn` with `&mut self` today).
//!
//! Witnesses: fake in-memory sources (a new mutator in one-line and split-line
//! form is reported, `pub(crate)` and `&self` are not, a removed entry is
//! reported). Mutation proof: see `docs/tests.md` § Guards not to break.

use std::fs;
use std::path::{Path, PathBuf};

/// Every `pub fn` with a `&mut self` receiver of `stokesforge-core/src`,
/// reviewed (#695). Adding one: write its command first
/// (`.claude/skills/stokesforge-command/SKILL.md`), then list it here.
const FROZEN: &[&str] = &[
    "calc.rs::CalculationDraft::complete_for_replacement",
    "calc.rs::Project::add_calculation",
    "calc.rs::Project::refresh_calculation",
    "calc.rs::Project::refresh_calculation_from",
    "calc.rs::Project::remove_calculation",
    "calc.rs::Project::replace_analysis_data",
    "calc.rs::Project::restore_calculation",
    "calc.rs::Project::restore_original_data",
    "calc.rs::Project::set_calculation_stale",
    "calc.rs::Project::update_calculation",
    "column.rs::Column::delete_rows",
    "column.rs::Column::insert_rows",
    "column.rs::Column::restore",
    "column.rs::Column::set_column_type",
    "column.rs::Column::set_length",
    "column.rs::Column::set_meta",
    "column.rs::Column::set_values",
    "id.rs::IdAllocator::next",
    "preview.rs::PreviewSet::clear",
    "preview.rs::PreviewSet::insert",
    "preview.rs::PreviewSet::remove_stamp",
    "project.rs::Project::add_column",
    "project.rs::Project::add_empty_workbook",
    "project.rs::Project::add_folder",
    "project.rs::Project::add_graph",
    "project.rs::Project::add_matrix",
    "project.rs::Project::add_note",
    "project.rs::Project::add_script_settings",
    "project.rs::Project::add_workbook",
    "project.rs::Project::add_worksheet",
    "project.rs::Project::delete_column_rows",
    "project.rs::Project::delete_rows",
    "project.rs::Project::duplicate_worksheet",
    "project.rs::Project::ensure_project_theme",
    "project.rs::Project::insert_column_rows",
    "project.rs::Project::insert_copies",
    "project.rs::Project::insert_copy",
    "project.rs::Project::insert_node",
    "project.rs::Project::insert_rows",
    "project.rs::Project::move_node",
    "project.rs::Project::next_column_version",
    "project.rs::Project::remove",
    "project.rs::Project::rename",
    "project.rs::Project::replace_tree",
    "project.rs::Project::restamp_column_version",
    "project.rs::Project::restore_column",
    "project.rs::Project::set_column_meta",
    "project.rs::Project::set_column_type",
    "project.rs::Project::set_folder_manual_order",
    "project.rs::Project::set_length",
    "project.rs::Project::set_note_text",
    "project.rs::Project::set_plot_spec",
    "project.rs::Project::set_project_themes",
    "project.rs::Project::set_raw_mark",
    "project.rs::Project::set_saved_colors",
    "project.rs::Project::set_script_settings_text",
    "project.rs::Project::set_values",
    "project.rs::Project::set_window_meta",
    "transpose.rs::Project::follow_transpose",
    "transpose.rs::Project::recalculate_transpose",
    "transpose.rs::Project::set_transpose_auto",
    "transpose.rs::Project::set_transpose_follow",
    "transpose.rs::Project::transpose_rows_by_number",
    "transpose.rs::Project::transpose_rows",
];

fn core_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../stokesforge-core/src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("core src") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The text with `//` comments blanked (a `//` after a quote is kept: no
/// signature has one).
fn strip_line_comments(text: &str) -> String {
    text.lines()
        .map(|line| match line.find("//") {
            Some(i) if !line[..i].contains('"') => &line[..i],
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The type an `impl` header line implements: `impl<T> Tree`, `impl Trait for
/// Tree` -> `Tree`.
fn impl_type(line: &str) -> String {
    let mut rest = line.trim_start().trim_start_matches("impl").trim_start();
    if rest.starts_with('<') {
        let mut depth = 0;
        for (i, c) in rest.char_indices() {
            match c {
                '<' => depth += 1,
                '>' => {
                    depth -= 1;
                    if depth == 0 {
                        rest = rest[i + 1..].trim_start();
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(i) = rest.find(" for ") {
        rest = rest[i + 5..].trim_start();
    }
    rest.chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// The `file::Type::method` entries of the `pub fn` with a `&mut self`
/// receiver among `sources` (path relative to `src/`, text), sorted.
fn mutators(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in sources {
        let text = strip_line_comments(text);
        let mut current = String::new();
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            if line.starts_with("impl") {
                current = impl_type(line);
            }
            let trimmed = line.trim_start();
            if let Some(after) = pub_fn_name_start(trimmed) {
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                let from = offset + (line.len() - after.len()) + name.len();
                if receiver_is_mut_self(&text[from..]) {
                    found.push(format!("{path}::{current}::{name}"));
                }
            }
            offset += line.len();
        }
    }
    found.sort();
    found
}

/// For a line starting `pub [const] [unsafe] [async] fn `, the text from the
/// function name on.
fn pub_fn_name_start(trimmed: &str) -> Option<&str> {
    let mut rest = trimmed.strip_prefix("pub ")?;
    loop {
        if let Some(r) = rest.strip_prefix("fn ") {
            return Some(r);
        }
        rest = ["const ", "unsafe ", "async "]
            .iter()
            .find_map(|q| rest.strip_prefix(q))?;
    }
}

/// Whether the text, which starts right after a function name, opens with
/// optional generics then `(` then `&mut self`.
fn receiver_is_mut_self(after_name: &str) -> bool {
    let mut rest = after_name.trim_start();
    if rest.starts_with('<') {
        let chars: Vec<char> = rest.chars().collect();
        let mut depth = 0;
        let mut end = None;
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '-' if chars.get(i + 1) == Some(&'>') => i += 1,
                '<' => depth += 1,
                '>' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        let Some(end) = end else { return false };
        let byte: usize = chars[..=end].iter().map(|c| c.len_utf8()).sum();
        rest = rest[byte..].trim_start();
    }
    let Some(rest) = rest.strip_prefix('(') else {
        return false;
    };
    let rest = rest.trim_start();
    if rest.starts_with("&mut self") || rest.starts_with("self: &mut ") {
        return true;
    }
    // `&'a mut self`
    rest.strip_prefix("&'")
        .and_then(|r| r.split_once(' '))
        .is_some_and(|(lifetime, after)| {
            lifetime.chars().all(|c| c.is_alphanumeric() || c == '_')
                && after.starts_with("mut self")
        })
}

/// The differences between the mutators found and the frozen list.
fn differences(found: &[String], frozen: &[&str]) -> Vec<String> {
    let mut remaining: Vec<String> = frozen.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    for entry in found {
        match remaining.iter().position(|f| f == entry) {
            Some(i) => {
                remaining.remove(i);
            }
            None => out.push(format!("new mutator, not in the allowlist: {entry}")),
        }
    }
    for entry in remaining {
        out.push(format!("listed but no longer in the sources: {entry}"));
    }
    out
}

fn real_sources() -> Vec<(String, String)> {
    let src = core_src();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files
        .iter()
        .map(|p| {
            let rel = p
                .strip_prefix(&src)
                .expect("under src")
                .to_string_lossy()
                .replace('\\', "/");
            (rel, fs::read_to_string(p).expect("readable source"))
        })
        .collect()
}

#[test]
fn every_mutating_pub_fn_of_core_is_in_the_reviewed_list() {
    let sources = real_sources();
    assert!(
        sources.len() > 15,
        "too few core sources: {}",
        sources.len()
    );
    let found = mutators(&sources);
    let diff = differences(&found, FROZEN);
    assert!(
        diff.is_empty(),
        "invariant 1 (docs/invariants.md § 1): a `pub fn …(&mut self` of stokesforge-core opens a \
         write path outside a command. New one: give it a command \
         (skill stokesforge-command) then list it in FROZEN; removed one: delete its entry.\n{}",
        diff.join("\n")
    );
}

// ---- Witnesses ----

fn fake(text: &str) -> Vec<(String, String)> {
    vec![("column.rs".to_string(), text.to_string())]
}

#[test]
fn witness_a_new_one_line_mutator_is_reported() {
    let sources = fake("impl Column {\n    pub fn rename(&mut self, name: String) {}\n}\n");
    let found = mutators(&sources);
    assert_eq!(found, ["column.rs::Column::rename"]);
    let diff = differences(&found, &[]);
    assert!(diff
        .iter()
        .any(|d| d.contains("new mutator") && d.contains("Column::rename")));
}

#[test]
fn witness_a_split_line_and_generic_mutator_is_reported() {
    let sources = fake(
        "impl Tree {\n    pub fn move_to<F: Fn(&A) -> B>(\n        &mut self,\n        id: Id,\n    ) {}\n    pub fn put(\n        &mut self) {}\n}\n",
    );
    assert_eq!(
        mutators(&sources),
        ["column.rs::Tree::move_to", "column.rs::Tree::put"]
    );
}

#[test]
fn witness_other_receivers_and_visibilities_are_not_reported() {
    let sources = fake(
        "impl Column {\n    pub(crate) fn a(&mut self) {}\n    pub fn b(&self) {}\n    pub fn c(tree: &mut Tree) {}\n    // pub fn d(&mut self) {}\n    fn e(&mut self) {}\n}\n",
    );
    assert!(mutators(&sources).is_empty(), "{:?}", mutators(&sources));
}

#[test]
fn witness_an_entry_removed_from_the_sources_is_reported() {
    let sources = fake("impl Column {\n    pub fn rename(&mut self) {}\n}\n");
    let found = mutators(&sources);
    let diff = differences(
        &found,
        &["column.rs::Column::rename", "column.rs::Column::gone"],
    );
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert!(diff[0].contains("no longer") && diff[0].contains("gone"));
    assert!(differences(&found, &["column.rs::Column::rename"]).is_empty());
}

#[test]
fn witness_impl_type_is_read_from_trait_impls_and_generics() {
    assert_eq!(impl_type("impl<T: Clone> Store<T> {"), "Store");
    assert_eq!(impl_type("impl Default for Tree {"), "Tree");
}

#[test]
fn witness_qualified_and_spelled_out_receivers_are_reported() {
    let sources = fake(
        "impl Column {\n    pub const fn a(&mut self) {}\n    pub unsafe fn b(&mut self) {}\n    pub const unsafe fn c(&mut self) {}\n    pub fn d<'a>(&'a mut self) {}\n    pub fn e(self: &mut Self) {}\n    pub fn f(&'a self) {}\n    pub fn g(self: &Self) {}\n}\n",
    );
    assert_eq!(
        mutators(&sources),
        [
            "column.rs::Column::a",
            "column.rs::Column::b",
            "column.rs::Column::c",
            "column.rs::Column::d",
            "column.rs::Column::e",
        ]
    );
}
