//! Guards of the always-loaded rules and of the path-scoped rule files (#516).
//!
//! `.claude/rules/*.md` are loaded by Claude Code only when a file matching
//! their `paths:` frontmatter is read, edited or written. A rule file whose
//! frontmatter is broken is loaded at every start (bad YAML) or never (a glob
//! that matches nothing), silently. This guard checks that each file has a valid
//! `paths:` list (one glob per line, a plain YAML list, no braces) and that each
//! glob matches at least one file of the repository.
//!
//! Second part: the size budget. `CLAUDE.md` is read at every start by every
//! agent: it stays under 200 lines and within 10 % of the size it landed with,
//! and the whole of `.claude/rules/` within 10 % of its landed size. A rule
//! added is a rule removed or turned into a script, test or setting; raise a
//! constant below only together with that review.
//!
//! Third part: the "Rules file" column of the Routing table of `.claude/rules.md`
//! (#695). For each row, the `stokesforge-…` names of its "Load" cell are
//! resolved to files (`stokesforge-core` is the whole crate, `stokesforge-x/src/a.rs`
//! a file or folder, `stokesforge-core::resolve` the module `resolve`; `{a,b}` is
//! expanded). A rule file is **required** when its `paths:` cover every file under
//! a named item, **allowed** when they cover at least one; the column must hold
//! every required file and nothing but allowed ones. A name that resolves to no
//! file is an error. For a crate named whole, "required" is judged over its `src/`
//! files (a rule scoped to `crates/<crate>/src/**` is required). A `-` cell is an
//! empty list: nothing may be required. Rows whose Load names no
//! `stokesforge-…` item (the Behaviour row names modules of `src/app/` only) are
//! not checked.
//!
//! The routing check is proven by mutation: `formulas.md` removed from the
//! "Undo/redo" row fails it (`docs/tests.md` § Guards not to break).
//!
//! The checks take a root and return their errors; the witnesses (fake trees in
//! the temp directory) prove that they ring.

use std::fs;
use std::path::{Path, PathBuf};

/// Size of `CLAUDE.md` (bytes) when #699 slimmed it (14,336 before: its
/// duplicates removed, procedures moved to skills, always-true rules turned
/// into `scripts/hooks/bash-guard.py` and permissions).
const LANDED_CLAUDE_BYTES: usize = 5_500;
/// Size of `.claude/rules/` (bytes) when #516 landed, raised to 72,000 by #695
/// lot 4: splitting `app.md` by audience adds the file headers (frontmatter and
/// heading) of three files, which carry no rule; the load of one path is held by
/// `MAX_RULE_LOAD_BYTES` below, not by this total.
const LANDED_RULES_BYTES: usize = 72_000;
/// Most rule bytes any file of the repository may load (#695 lot 4): the sum of
/// the sizes of the rule files whose `paths:` match it. Measured after the split
/// of `app.md` (about 43,700 for `analysis-forms`), rounded up to the next 500.
const MAX_RULE_LOAD_BYTES: usize = 44_000;
const MAX_CLAUDE_LINES: usize = 200;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file under `dir`, as `/`-separated paths relative to `root`;
/// `target` and `.git` are skipped.
fn all_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("entry").path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "target" && name != ".git" {
                all_files(root, &path, out);
            }
        } else {
            let rel = path.strip_prefix(root).unwrap().to_string_lossy();
            out.push(rel.replace('\\', "/"));
        }
    }
}

/// `*` matches any run of characters inside one path segment.
fn segment_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    fn go(p: &[char], t: &[char]) -> bool {
        match p.split_first() {
            None => t.is_empty(),
            Some(('*', rest)) => (0..=t.len()).any(|i| go(rest, &t[i..])),
            Some((c, rest)) => t.first() == Some(c) && go(rest, &t[1..]),
        }
    }
    go(&p, &t)
}

/// Glob over `/`-separated paths: `**` matches any number of segments
/// (including none), `*` any run inside a segment.
fn glob_match(pattern: &str, path: &str) -> bool {
    fn go(p: &[&str], s: &[&str]) -> bool {
        match p.split_first() {
            None => s.is_empty(),
            Some((&"**", rest)) => (0..=s.len()).any(|i| go(rest, &s[i..])),
            Some((seg, rest)) => {
                s.first().is_some_and(|x| segment_match(seg, x)) && go(rest, &s[1..])
            }
        }
    }
    let p: Vec<&str> = pattern.split('/').collect();
    let s: Vec<&str> = path.split('/').collect();
    go(&p, &s)
}

/// The globs of a rule file's frontmatter, or why it is invalid.
fn parse_paths(text: &str) -> Result<Vec<String>, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Err("no frontmatter (the file would load at every start)".into());
    }
    let front: Vec<&str> = lines
        .by_ref()
        .take_while(|l| l.trim_end() != "---")
        .collect();
    if front.first().map(|l| l.trim_end()) != Some("paths:") {
        return Err("frontmatter must start with `paths:`".into());
    }
    let mut globs = Vec::new();
    for line in &front[1..] {
        let Some(item) = line.strip_prefix("  - ") else {
            return Err(format!("not a plain list item `  - glob`: {line:?}"));
        };
        let glob = item.trim().trim_matches('"').to_string();
        if glob.is_empty() || glob.contains('{') || glob.contains('}') {
            return Err(format!("empty glob or braces (not portable): {item:?}"));
        }
        globs.push(glob);
    }
    if globs.is_empty() {
        return Err("`paths:` lists no glob".into());
    }
    Ok(globs)
}

/// Errors of the `.claude/rules/*.md` frontmatters and of their globs.
fn path_errors(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    all_files(root, root, &mut files);
    let mut errors = Vec::new();
    let Ok(entries) = fs::read_dir(root.join(".claude/rules")) else {
        return vec![".claude/rules: directory missing".into()];
    };
    let mut rules: Vec<PathBuf> = entries
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    rules.sort();
    if rules.is_empty() {
        errors.push(".claude/rules: no rule file".into());
    }
    for rule in rules {
        let name = rule.file_name().unwrap().to_string_lossy().to_string();
        let text = fs::read_to_string(&rule).expect("rule file");
        match parse_paths(&text) {
            Err(e) => errors.push(format!("{name}: {e}")),
            Ok(globs) => {
                for glob in globs {
                    if !files.iter().any(|f| glob_match(&glob, f)) {
                        errors.push(format!("{name}: glob matches no file: {glob}"));
                    }
                }
            }
        }
    }
    errors
}

/// Errors of the budgets: `CLAUDE.md` lines and bytes, `.claude/rules/` bytes.
fn budget_errors(root: &Path, claude_bytes_max: usize, rules_bytes_max: usize) -> Vec<String> {
    let mut errors = Vec::new();
    let claude = fs::read_to_string(root.join("CLAUDE.md")).expect("CLAUDE.md");
    if claude.lines().count() > MAX_CLAUDE_LINES {
        errors.push(format!(
            "CLAUDE.md has {} lines, the limit is {MAX_CLAUDE_LINES}",
            claude.lines().count()
        ));
    }
    let claude_bytes = claude.len();
    if claude_bytes > claude_bytes_max {
        errors.push(format!(
            "CLAUDE.md is {claude_bytes} bytes, the budget is {claude_bytes_max}"
        ));
    }
    let rules: usize = fs::read_dir(root.join(".claude/rules"))
        .map(|d| {
            d.map(|e| e.expect("entry").path())
                .filter_map(|p| fs::read(p).ok())
                .map(|bytes| bytes.len())
                .sum()
        })
        .unwrap_or(0);
    if rules > rules_bytes_max {
        errors.push(format!(
            ".claude/rules/ is {rules} bytes, the budget is {rules_bytes_max}"
        ));
    }
    errors
}

/// Errors of the load cap: a file of the repository that matches rule files
/// totalling more than `cap` bytes. One error per file, naming the path, the
/// total and the rule files.
fn load_errors(root: &Path, cap: usize) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.join(".claude/rules")) else {
        return vec![".claude/rules: directory missing".into()];
    };
    let mut rules: Vec<(String, usize, Vec<String>)> = Vec::new();
    for path in entries.map(|e| e.expect("entry").path()) {
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).expect("rule file");
        // A broken frontmatter is reported by `path_errors`.
        if let Ok(globs) = parse_paths(&text) {
            rules.push((name, text.len(), globs));
        }
    }
    rules.sort();
    let mut files = Vec::new();
    all_files(root, root, &mut files);
    files.sort();
    let mut errors = Vec::new();
    for file in &files {
        let hit: Vec<&(String, usize, Vec<String>)> = rules
            .iter()
            .filter(|(_, _, globs)| globs.iter().any(|g| glob_match(g, file)))
            .collect();
        let total: usize = hit.iter().map(|(_, size, _)| size).sum();
        if total > cap {
            let names: Vec<String> = hit.iter().map(|(n, s, _)| format!("{n} ({s})")).collect();
            errors.push(format!(
                "{file}: loads {total} rule bytes, the cap is {cap}: {}",
                names.join(", ")
            ));
        }
    }
    errors
}

/// The backticked tokens of a table cell.
fn backticked(cell: &str) -> Vec<String> {
    cell.split('`')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, t)| t.to_string())
        .collect()
}

/// Expands one `{a,b}` group of a token into the paths it stands for.
fn expand_braces(token: &str) -> Vec<String> {
    match (token.find('{'), token.find('}')) {
        (Some(open), Some(close)) if open < close => token[open + 1..close]
            .split(',')
            .map(|alt| format!("{}{}{}", &token[..open], alt, &token[close + 1..]))
            .collect(),
        _ => vec![token.to_string()],
    }
}

/// The files (among `files`) that a `stokesforge-…` token of a Load cell names:
/// the crate, a file or folder under it, or a module (`crate::module`).
/// Second value: the files that decide "required": for a crate named whole, its
/// `src/` files (a rule scoped to `crates/<crate>/src/**` is then required), else
/// the same files.
fn named_files(token: &str, files: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !token.starts_with("stokesforge-") {
        return None;
    }
    let (krate, rest) = match token.split_once("::") {
        Some((k, module)) => (k, Some(format!("src/{}", module.replace("::", "/")))),
        None => match token.split_once('/') {
            Some((k, path)) => (k, Some(path.trim_end_matches('/').to_string())),
            None => (token, None),
        },
    };
    let base = format!("crates/{krate}");
    let matches = |f: &String| match &rest {
        None => f.starts_with(&format!("{base}/")),
        Some(path) => {
            let full = format!("{base}/{path}");
            f == &full || f == &format!("{full}.rs") || f.starts_with(&format!("{full}/"))
        }
    };
    let all: Vec<String> = files.iter().filter(|f| matches(f)).cloned().collect();
    let mut scope = all.clone();
    if rest.is_none() {
        let src = format!("{base}/src/");
        let in_src: Vec<String> = all
            .iter()
            .filter(|f| f.starts_with(&src))
            .cloned()
            .collect();
        if !in_src.is_empty() {
            scope = in_src;
        }
    }
    Some((all, scope))
}

/// Errors of the Routing table of `.claude/rules.md` against the `paths:` of
/// `.claude/rules/*.md` (see the module documentation).
fn routing_errors(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    all_files(root, root, &mut files);
    let Ok(table) = fs::read_to_string(root.join(".claude/rules.md")) else {
        return vec![".claude/rules.md: missing".into()];
    };
    let mut rules: Vec<(String, Vec<String>)> = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join(".claude/rules")) {
        for entry in entries {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|e| e == "md") {
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if let Ok(globs) = parse_paths(&fs::read_to_string(&path).expect("rule")) {
                    rules.push((name, globs));
                }
            }
        }
    }
    rules.sort();
    let covers = |globs: &[String], f: &String| globs.iter().any(|g| glob_match(g, f));
    let mut errors = Vec::new();
    let mut in_routing = false;
    for line in table.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            in_routing = heading.trim() == "Routing";
            continue;
        }
        if !in_routing || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() != 5 || cells[0] == "Task" || cells[0].starts_with("---") {
            continue;
        }
        let (task, load, column) = (cells[0], cells[2], cells[4]);
        let mut required: Vec<&str> = Vec::new();
        let mut allowed: Vec<&str> = Vec::new();
        let mut resolved = false;
        for token in backticked(load).iter().flat_map(|t| expand_braces(t)) {
            let Some((named, scope)) = named_files(&token, &files) else {
                continue;
            };
            resolved = true;
            if named.is_empty() {
                errors.push(format!(
                    "{task}: Load names `{token}`, which matches no file"
                ));
                continue;
            }
            for (name, globs) in &rules {
                if scope.iter().all(|f| covers(globs, f)) {
                    required.push(name);
                }
                if named.iter().any(|f| covers(globs, f)) {
                    allowed.push(name);
                }
            }
        }
        if !resolved {
            continue;
        }
        let listed: Vec<String> = backticked(column)
            .into_iter()
            .filter(|t| t.ends_with(".md") && !t.contains('/'))
            .collect();
        for name in &required {
            if !listed.iter().any(|l| l == name) {
                errors.push(format!(
                    "{task}: Rules file lacks `{name}` (its paths cover a whole crate or file of Load)"
                ));
            }
        }
        for name in &listed {
            if !rules.iter().any(|(r, _)| r == name) {
                errors.push(format!(
                    "{task}: Rules file names `{name}`, which is not in .claude/rules/"
                ));
            } else if !allowed.iter().any(|a| a == name) {
                errors.push(format!(
                    "{task}: Rules file names `{name}`, which matches nothing named in Load"
                ));
            }
        }
    }
    errors
}

#[test]
fn routing_rules_column_matches_the_rule_paths() {
    let errors = routing_errors(&root());
    assert!(
        errors.is_empty(),
        "`.claude/rules.md` Routing, column \"Rules file\" (computed from the `paths:` of \
         `.claude/rules/*.md` and the Load cell):\n{}",
        errors.join("\n")
    );
}

#[test]
fn rule_files_have_valid_paths_that_match_files() {
    let errors = path_errors(&root());
    assert!(errors.is_empty(), "rule files:\n{}", errors.join("\n"));
}

#[test]
fn no_path_loads_more_rule_bytes_than_the_cap() {
    let errors = load_errors(&root(), MAX_RULE_LOAD_BYTES);
    assert!(
        errors.is_empty(),
        "a file loads too many rule bytes (split the rule file by audience, or move a rule \
         to a script, test or setting; do not raise the cap):\n{}",
        errors.join("\n")
    );
}

#[test]
fn always_loaded_rules_stay_within_their_budget() {
    let errors = budget_errors(
        &root(),
        LANDED_CLAUDE_BYTES * 11 / 10,
        LANDED_RULES_BYTES * 11 / 10,
    );
    assert!(
        errors.is_empty(),
        "budget (one rule added = one rule removed or turned into a script, test or setting):\n{}",
        errors.join("\n")
    );
}

// ---- Witnesses ----

struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "stokesforge-rulepaths-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("tree");
        Tree(dir)
    }

    fn write(&self, path: &str, content: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const GOOD: &str = "---\npaths:\n  - \"crates/a/**\"\n---\n\n## A\n";

#[test]
fn witness_matcher_handles_star_and_double_star() {
    assert!(glob_match("crates/a/**", "crates/a/src/x.rs"));
    assert!(glob_match("crates/a/**", "crates/a/x.rs"));
    assert!(!glob_match("crates/a/**", "crates/b/x.rs"));
    assert!(glob_match(
        "crates/*/src/error.rs",
        "crates/core/src/error.rs"
    ));
    assert!(!glob_match(
        "crates/*/src/error.rs",
        "crates/core/x/src/error.rs"
    ));
    assert!(glob_match("a/src/analysis*.rs", "a/src/analysis_recent.rs"));
    assert!(glob_match("**/x.rs", "x.rs"));
}

#[test]
fn witness_correct_tree_has_no_error() {
    let a = Tree::new("good");
    a.write("crates/a/src/x.rs", "");
    a.write(".claude/rules/a.md", GOOD);
    assert!(path_errors(&a.0).is_empty(), "{:?}", path_errors(&a.0));
}

#[test]
fn witness_missing_frontmatter_is_reported() {
    let a = Tree::new("nofront");
    a.write("crates/a/src/x.rs", "");
    a.write(".claude/rules/a.md", "## A\n");
    assert!(path_errors(&a.0)
        .iter()
        .any(|e| e.contains("no frontmatter")));
}

#[test]
fn witness_glob_matching_nothing_is_reported() {
    let a = Tree::new("nope");
    a.write("crates/a/src/x.rs", "");
    a.write(
        ".claude/rules/a.md",
        "---\npaths:\n  - \"crates/nope/**\"\n---\n",
    );
    assert!(path_errors(&a.0)
        .iter()
        .any(|e| e.contains("matches no file: crates/nope/**")));
}

#[test]
fn witness_braces_and_empty_list_are_reported() {
    let a = Tree::new("braces");
    a.write("crates/a/src/x.rs", "");
    a.write(
        ".claude/rules/a.md",
        "---\npaths:\n  - \"crates/{a,b}/**\"\n---\n",
    );
    a.write(".claude/rules/b.md", "---\npaths:\n---\n");
    let errors = path_errors(&a.0);
    assert!(errors
        .iter()
        .any(|e| e.starts_with("a.md") && e.contains("braces")));
    assert!(errors
        .iter()
        .any(|e| e.starts_with("b.md") && e.contains("no glob")));
}

#[test]
fn witness_budget_refuses_a_201_line_claude_md() {
    let a = Tree::new("long");
    a.write(".claude/rules/a.md", GOOD);
    a.write("CLAUDE.md", &"x\n".repeat(201));
    assert!(budget_errors(&a.0, 100_000, 100_000)
        .iter()
        .any(|e| e.contains("201 lines")));
    a.write("CLAUDE.md", &"x\n".repeat(200));
    assert!(budget_errors(&a.0, 100_000, 100_000).is_empty());
    assert!(budget_errors(&a.0, 100, 100_000)
        .iter()
        .any(|e| e.contains("budget")));
    assert!(budget_errors(&a.0, 100_000, 10)
        .iter()
        .any(|e| e.contains(".claude/rules/")));
}

#[test]
fn witness_load_cap_names_the_path_and_the_rule_files() {
    let a = Tree::new("load");
    a.write(
        ".claude/rules/one.md",
        "---\npaths:\n  - \"crates/a/**\"\n---\n\n## One\n",
    );
    a.write(
        ".claude/rules/two.md",
        "---\npaths:\n  - \"crates/a/src/**\"\n---\n\n## Two\n",
    );
    a.write("crates/a/src/x.rs", "");
    a.write("crates/a/Cargo.toml", "");
    a.write("crates/b/y.rs", "");
    let one = fs::read(a.0.join(".claude/rules/one.md")).unwrap().len();
    let two = fs::read(a.0.join(".claude/rules/two.md")).unwrap().len();
    // Over the cap: only the file matched by both rule files is reported.
    let errors = load_errors(&a.0, one + two - 1);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("crates/a/src/x.rs:"), "{errors:?}");
    assert!(errors[0].contains(&format!("loads {} rule bytes", one + two)));
    assert!(errors[0].contains("one.md") && errors[0].contains("two.md"));
    // Under the cap: nothing. A file matched by no rule never counts.
    assert!(load_errors(&a.0, one + two).is_empty());
    assert!(load_errors(&a.0, one.max(two) - 1)
        .iter()
        .all(|e| !e.starts_with("crates/b/")));
}

const ROUTING_HEAD: &str =
    "## Routing\n\n| Task | Read first | Load | Do not open | Rules file |\n|---|---|---|---|---|\n";

fn routing_tree(name: &str, row: &str) -> Tree {
    let a = Tree::new(name);
    a.write("crates/stokesforge-a/src/x.rs", "");
    a.write("crates/stokesforge-b/src/y.rs", "");
    a.write("crates/stokesforge-b/src/z.rs", "");
    a.write(
        ".claude/rules/a.md",
        "---\npaths:\n  - \"crates/stokesforge-a/**\"\n---\n",
    );
    a.write(
        ".claude/rules/b.md",
        "---\npaths:\n  - \"crates/stokesforge-b/src/y.rs\"\n---\n",
    );
    a.write(".claude/rules.md", &format!("{ROUTING_HEAD}{row}\n"));
    a
}

#[test]
fn witness_routing_correct_row_has_no_error() {
    // `stokesforge-a` is covered whole by a.md; `stokesforge-b/src/y.rs` only by b.md (the file is named).
    let a = routing_tree(
        "route-good",
        "| T | `d.md` | `stokesforge-a`, `stokesforge-b/src/y.rs` | - | `a.md`, `b.md` |",
    );
    assert!(
        routing_errors(&a.0).is_empty(),
        "{:?}",
        routing_errors(&a.0)
    );
}

#[test]
fn witness_routing_row_missing_a_required_rule_is_reported() {
    let a = routing_tree(
        "route-missing",
        "| T | `d.md` | `stokesforge-a`, `stokesforge-b/src/y.rs` | - | `a.md` |",
    );
    let errors = routing_errors(&a.0);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("lacks `b.md`"), "{errors:?}");
}

#[test]
fn witness_routing_row_naming_a_rule_that_matches_nothing_in_load_is_reported() {
    // b.md matches `crates/stokesforge-b/src/y.rs`, which Load does not name.
    let a = routing_tree(
        "route-extra",
        "| T | `d.md` | `stokesforge-a` | - | `a.md`, `b.md` |",
    );
    let errors = routing_errors(&a.0);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("`b.md`") && errors[0].contains("matches nothing"));
    let ghost = routing_tree(
        "route-ghost",
        "| T | `d.md` | `stokesforge-a` | - | `a.md`, `c.md` |",
    );
    assert!(routing_errors(&ghost.0)
        .iter()
        .any(|e| e.contains("`c.md`") && e.contains("not in .claude/rules/")));
}

#[test]
fn witness_routing_dash_row_naming_a_covered_crate_is_reported() {
    let a = routing_tree("route-dash", "| T | `d.md` | `stokesforge-a` | - | - |");
    let errors = routing_errors(&a.0);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("lacks `a.md`"), "{errors:?}");
}

#[test]
fn witness_routing_src_scoped_rule_is_required_for_a_crate_named_whole() {
    let a = routing_tree("route-src", "| T | `d.md` | `stokesforge-b` | - | - |");
    // A file outside `src/`: the old "all files of the crate" rule would not require c.md.
    a.write("crates/stokesforge-b/Cargo.toml", "");
    a.write(
        ".claude/rules/c.md",
        "---\npaths:\n  - \"crates/stokesforge-b/src/**\"\n---\n",
    );
    let errors = routing_errors(&a.0);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("lacks `c.md`"), "{errors:?}");
    a.write(
        ".claude/rules.md",
        &format!("{ROUTING_HEAD}| T | `d.md` | `stokesforge-b` | - | `c.md` |\n"),
    );
    assert!(
        routing_errors(&a.0).is_empty(),
        "{:?}",
        routing_errors(&a.0)
    );
}

#[test]
fn witness_routing_skips_uncovered_dash_rows_and_unresolved_loads_and_flags_stale_names() {
    let a = routing_tree(
        "route-skip",
        "| T | `d.md` | `stokesforge-b/src/z.rs` | - | - |\n| U | `d.md` | the modules of `src/app/` | - | `a.md` |",
    );
    assert!(
        routing_errors(&a.0).is_empty(),
        "{:?}",
        routing_errors(&a.0)
    );
    let stale = routing_tree(
        "route-stale",
        "| T | `d.md` | `stokesforge-gone`, `stokesforge-b/src/{y,z}.rs` | - | `b.md` |",
    );
    let errors = routing_errors(&stale.0);
    assert!(errors
        .iter()
        .any(|e| e.contains("`stokesforge-gone`") && e.contains("no file")));
    assert!(!errors.is_empty());
}
