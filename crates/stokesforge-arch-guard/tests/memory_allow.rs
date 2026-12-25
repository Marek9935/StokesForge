//! Where an `allow` of `clippy::disallowed_methods` may stand (#702).
//!
//! The workspace `clippy.toml` refuses egui's memory methods everywhere; the only
//! crate that may touch the `IdTypeMap` is `stokesforge-ui-memory`. An exception
//! is one of two kinds, each listed here with the issue that removes it:
//!
//! - a crate that has not been migrated yet carries `#![allow(clippy::disallowed_methods)]`
//!   at its root (`src/lib.rs`, `src/main.rs`), listed in `UNMIGRATED_MEMORY_CRATES`;
//! - a function of a migrated crate that still reaches the map carries
//!   `#[allow(clippy::disallowed_methods)]` on the function, listed in
//!   `ITEM_MEMORY_ALLOWS` as `(file, function, issue)`.
//!
//! The guard keeps the lists and the sources equal, on the code with comments and
//! strings masked:
//!
//! - any other `disallowed_methods` attribute (a module, a test file, an item that
//!   is not listed, `warn`, `expect`) fails; so do `allow(clippy::style)`,
//!   `allow(clippy::all)` and `allow(warnings)`, which contain the lint, and a
//!   crate or workspace manifest lint table that sets `disallowed_methods`,
//!   `style`, `all` or `warnings` to `allow`;
//! - a `clippy.toml` in a crate that names egui repeats the whole `disallowed-methods`
//!   list of the root file (clippy takes the nearest file and does not merge);
//! - a listed entry that no longer holds (no allow, or no access left under it)
//!   is stale: remove the allow and the entry;
//! - an entry cites an issue that is still open, never `#702` (closed by this
//!   work), and the allow's own line cites the same issue.
//!
//! A crate whose `Cargo.toml` does not name egui cannot reach its memory: it is not
//! read. The checks are pure functions over a map of files; the witnesses run them
//! on a fake tree. `stokesforge-arch-guard` itself is not read: it quotes the pattern.

use std::collections::BTreeMap;
use std::path::Path;

/// The crates that still reach egui memory directly, each with the issue that
/// migrates it. Remove the entry in the commit that migrates the crate.
const UNMIGRATED_MEMORY_CRATES: &[(&str, &str)] = &[
    ("stokesforge-app", "#719"),
    ("stokesforge-graph-properties", "#715"),
];

/// The functions of a migrated crate that still reach egui memory:
/// `(file, function, issue)`. Remove the entry in the commit that migrates it.
const ITEM_MEMORY_ALLOWS: &[(&str, &str, &str)] = &[
    (
        "stokesforge-widgets/src/inplace_edit.rs",
        "defer_end",
        "#708",
    ),
    (
        "stokesforge-widgets/src/inplace_edit.rs",
        "take_deferred",
        "#708",
    ),
];

/// The key of the workspace root `Cargo.toml` in the map of files.
const WORKSPACE_MANIFEST: &str = "workspace/Cargo.toml";
/// The key of the root `clippy.toml`, which holds the fence.
const WORKSPACE_CLIPPY: &str = "workspace/clippy.toml";

/// The shell crate, whose files are migrated one step at a time (package #712).
const SHELL_CRATE: &str = "stokesforge-app";

/// The files of the shell that still hold a direct access marker (test code
/// included), each removed by the step that migrates it; #719 deletes the list
/// together with the crate-root allow. A marker in an unlisted file fails (a
/// migrated file does not go back); a listed file without a marker fails as stale.
const SHELL_FILES_WITH_ACCESS: &[&str] = &[
    "src/app.rs",
    "src/app/analysis_dialog.rs",
    "src/app/analysis_handles.rs",
    "src/app/analysis_menu.rs",
    "src/app/apply_theme_window.rs",
    "src/app/dialogs.rs",
    "src/app/document_graphs.rs",
    "src/app/extension_panel.rs",
    "src/app/figure_copy.rs",
    "src/app/file_drop.rs",
    "src/app/graph_targets.rs",
    "src/app/graph_window.rs",
    "src/app/menus.rs",
    "src/app/object_manager_ui.rs",
    "src/app/page_layout.rs",
    "src/app/panel_tests.rs",
    "src/app/pick_mode.rs",
    "src/app/plot_settings.rs",
    "src/app/preferences_window.rs",
    "src/app/project_manager.rs",
    "src/app/results_pane.rs",
    "src/app/settings_contents.rs",
    "src/app/theme_menu.rs",
    "src/app/window_band.rs",
    "src/app/window_placement.rs",
    "src/app/workbook_grid_tests.rs",
];

/// The crate that is the door itself.
const DOOR_CRATE: &str = "stokesforge-ui-memory";

const ROOT_ALLOW: &str = "#![allow(clippy::disallowed_methods)]";
const ITEM_ALLOW: &str = "#[allow(clippy::disallowed_methods)]";

/// What an access to the `IdTypeMap` looks like in masked code: closures over
/// `Context::data`/`data_mut`, the `memory.data` field, the map's own methods.
const ACCESS_MARKERS: &[&str] = &[
    ".data(|",
    ".data_mut(|",
    "memory.data.",
    ".insert_temp(",
    ".insert_persisted(",
    ".get_temp(",
    ".get_temp::<",
    ".get_temp_raw(",
    ".get_temp_raw_mut(",
    ".get_persisted(",
    ".get_persisted::<",
    ".get_temp_mut_or(",
    ".get_temp_mut_or_default(",
    ".get_temp_mut_or_insert_with(",
    ".get_persisted_mut_or(",
    ".get_persisted_mut_or_default(",
    ".get_persisted_mut_or_insert_with(",
    ".remove_temp::<",
    ".remove_temp(",
    ".remove_temp_raw(",
    ".remove_by_type::<",
];

/// The text with comments and string or character literals blanked (one space per
/// character, newlines kept): what is left is code.
fn mask(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let blank = |ch: char| if ch == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < c.len() {
        let rest = &c[i..];
        if rest.starts_with(&['/', '/']) {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if rest.starts_with(&['/', '*']) {
            let mut depth = 0;
            while i < c.len() {
                if c[i..].starts_with(&['/', '*']) {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if c[i..].starts_with(&['*', '/']) {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(c[i]));
                    i += 1;
                }
            }
        } else if c[i] == 'r' && matches!(c.get(i + 1), Some('"' | '#')) && {
            let hashes = c[i + 1..].iter().take_while(|x| **x == '#').count();
            c.get(i + 1 + hashes) == Some(&'"')
        } {
            let hashes = c[i + 1..].iter().take_while(|x| **x == '#').count();
            let close: Vec<char> = std::iter::once('"')
                .chain(std::iter::repeat_n('#', hashes))
                .collect();
            let mut j = i + 2 + hashes;
            while j < c.len() && !c[j..].starts_with(&close) {
                j += 1;
            }
            let end = (j + close.len()).min(c.len());
            out.extend(c[i..end].iter().map(|x| blank(*x)));
            i = end;
        } else if c[i] == '"' {
            out.push(' ');
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    out.push(' ');
                    i += 1;
                }
                out.push(blank(c[i]));
                i += 1;
            }
            out.push(' ');
            i += 1;
        } else if c[i] == '\'' && (c.get(i + 1) == Some(&'\\') || c.get(i + 2) == Some(&'\'')) {
            let mut j = i + 1;
            if c[j] == '\\' {
                j += 1;
            }
            while j < c.len() && c[j] != '\'' {
                j += 1;
            }
            let end = (j + 1).min(c.len());
            out.extend(std::iter::repeat_n(' ', end - i));
            i = end;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn has_access(masked: &str) -> bool {
    ACCESS_MARKERS.iter().any(|marker| masked.contains(marker))
}

/// The attributes of masked code as `(line, text without whitespace, end offset)`.
fn attributes(masked: &str) -> Vec<(usize, String, usize)> {
    let bytes = masked.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'#' && (bytes[i + 1] == b'[' || bytes[i + 1] == b'!') {
            let Some(open) = masked[i..].find('[').map(|k| i + k) else {
                break;
            };
            let mut depth = 0;
            let mut end = open;
            for (k, ch) in masked[open..].char_indices() {
                match ch {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            end = open + k + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let line = masked[..i].matches('\n').count();
            let text: String = masked[i..end]
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            out.push((line, text, end));
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// A lint attribute this guard refuses wherever it is not one of the two listed forms.
fn is_memory_lint_attribute(attribute: &str) -> bool {
    attribute.contains("disallowed_methods")
        || ((attribute.contains("allow(") || attribute.contains("expect("))
            && (attribute.contains("clippy::style")
                || attribute.contains("clippy::all")
                || attribute.contains("warnings")))
}

/// The function an attribute ending at `after` is placed on, with its body.
fn function_after(masked: &str, after: usize) -> Option<(&str, &str)> {
    let rest = &masked[after..];
    let at = rest.find("fn ")?;
    if rest[..at].contains(['{', '}', ';']) {
        return None;
    }
    let tail = &rest[at + 3..];
    let name_len = tail
        .trim_start()
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    let name = tail.trim_start().get(..name_len)?;
    let open = tail.find('{')?;
    let mut depth = 0;
    for (k, ch) in tail[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((name, &tail[open..open + k + 1]));
                }
            }
            _ => {}
        }
    }
    Some((name, &tail[open..]))
}

/// Manifest lines that put `disallowed_methods`, `style`, `all` or `warnings` to
/// `allow` (a crate's `[lints.clippy]`, the workspace's `[workspace.lints.clippy]`
/// and `[workspace.lints.rust]`).
fn manifest_errors(path: &str, manifest: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for line in manifest.lines() {
        let code = line.split('#').next().unwrap_or("");
        let Some((key, value)) = code.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let name = key
            .rsplit(['.', ':'])
            .next()
            .unwrap_or(key)
            .trim_matches('"');
        if matches!(name, "disallowed_methods" | "style" | "all" | "warnings")
            && value.contains("allow")
        {
            errors.push(format!(
                "{path}: `{}`: a manifest lint level must not allow `disallowed_methods` \
                 (nor `style`, `all` or `warnings`, which contain it)",
                code.trim()
            ));
        }
    }
    errors
}

/// Errors of a map from `<crate>/<path under the crate>` to the file's text.
fn memory_allow_errors(
    files: &BTreeMap<String, String>,
    listed: &[&str],
    item_allows: &[(&str, &str, &str)],
) -> Vec<String> {
    let mut errors = Vec::new();
    let egui_crates: Vec<&str> = files
        .iter()
        .filter(|(path, text)| {
            path.as_str() == WORKSPACE_MANIFEST
                || (path.ends_with("/Cargo.toml") && text.contains("egui"))
        })
        .filter_map(|(path, _)| path.split_once('/').map(|(krate, _)| krate))
        .collect();
    let mut crates_with_root_allow: BTreeMap<&str, bool> = BTreeMap::new();
    let mut crates_with_access: BTreeMap<&str, bool> = BTreeMap::new();
    let mut item_allows_seen: Vec<(String, String)> = Vec::new();
    let mut item_allows_with_access: Vec<(String, String)> = Vec::new();
    for (path, text) in files {
        let Some((krate, inside)) = path.split_once('/') else {
            continue;
        };
        if !egui_crates.contains(&krate) {
            continue;
        }
        if inside == "Cargo.toml" {
            errors.extend(manifest_errors(path, text));
            continue;
        }
        if !inside.ends_with(".rs") {
            continue;
        }
        let masked = mask(text);
        let raw_lines: Vec<&str> = text.lines().collect();
        let is_root = inside == "src/lib.rs" || inside == "src/main.rs";
        let may_carry = krate == DOOR_CRATE || listed.contains(&krate);
        for (line, attribute, end) in attributes(&masked) {
            if !is_memory_lint_attribute(&attribute) {
                continue;
            }
            if attribute == ROOT_ALLOW && is_root && may_carry {
                crates_with_root_allow.insert(krate, true);
                continue;
            }
            let listed_item = if attribute == ITEM_ALLOW {
                function_after(&masked, end).and_then(|(name, body)| {
                    item_allows
                        .iter()
                        .find(|(file, function, _)| *file == path.as_str() && *function == name)
                        .map(|(_, _, issue)| (name, body, *issue))
                })
            } else {
                None
            };
            if let Some((name, body, issue)) = listed_item {
                let raw = raw_lines.get(line).copied().unwrap_or("");
                if !raw.contains(issue) {
                    errors.push(format!(
                        "{path}:{}: the allow on `fn {name}` must cite its issue `{issue}` in a \
                         comment on the same line",
                        line + 1
                    ));
                }
                item_allows_seen.push((path.clone(), name.to_owned()));
                if has_access(body) {
                    item_allows_with_access.push((path.clone(), name.to_owned()));
                }
                continue;
            }
            errors.push(format!(
                "{path}:{}: `{attribute}`: `disallowed_methods` is allowed only at the crate root \
                 of a listed unmigrated crate or of {DOOR_CRATE} (UNMIGRATED_MEMORY_CRATES), or on a \
                 listed function (ITEM_MEMORY_ALLOWS); `allow(clippy::style)` and \
                 `allow(clippy::all)` are refused too",
                line + 1
            ));
        }
        if has_access(&masked) {
            crates_with_access.insert(krate, true);
        }
    }
    for krate in listed {
        if !crates_with_root_allow.contains_key(krate) {
            errors.push(format!(
                "{krate}: listed as unmigrated but carries no crate-root `{ROOT_ALLOW}`: \
                 remove it from UNMIGRATED_MEMORY_CRATES"
            ));
        } else if !crates_with_access.contains_key(krate) {
            errors.push(format!(
                "{krate}: stale entry, no access to egui memory is left: remove its allow and \
                 its entry in UNMIGRATED_MEMORY_CRATES"
            ));
        }
    }
    for (file, function, _) in item_allows {
        let key = ((*file).to_owned(), (*function).to_owned());
        if !item_allows_seen.contains(&key) {
            errors.push(format!(
                "{file}: `fn {function}` is listed in ITEM_MEMORY_ALLOWS but carries no \
                 `{ITEM_ALLOW}`: remove the entry"
            ));
        } else if !item_allows_with_access.contains(&key) {
            errors.push(format!(
                "{file}: stale entry, `fn {function}` has no access to egui memory left: remove \
                 its allow and its entry in ITEM_MEMORY_ALLOWS"
            ));
        }
    }
    errors.extend(clippy_toml_errors(files, &egui_crates));
    errors
}

/// The `path = "…"` entries of a `clippy.toml`.
fn clippy_paths(text: &str) -> Vec<String> {
    text.split("path")
        .skip(1)
        .filter_map(|rest| {
            let rest = rest.trim_start().strip_prefix('=')?.trim_start();
            let rest = rest.strip_prefix('"')?;
            rest.split('"').next().map(str::to_owned)
        })
        .collect()
}

/// Clippy reads the nearest `clippy.toml` and does not merge it with the root one:
/// a `clippy.toml` in a crate that names egui must repeat the whole fence of the
/// root file, else it silently drops it for that crate.
fn clippy_toml_errors(files: &BTreeMap<String, String>, egui_crates: &[&str]) -> Vec<String> {
    let Some(root) = files.get(WORKSPACE_CLIPPY) else {
        return Vec::new();
    };
    let required = clippy_paths(root);
    let mut errors = Vec::new();
    for krate in egui_crates {
        let Some(text) = files.get(&format!("{krate}/clippy.toml")) else {
            continue;
        };
        let have = clippy_paths(text);
        let missing: Vec<&String> = required.iter().filter(|p| !have.contains(p)).collect();
        if !missing.is_empty() {
            errors.push(format!(
                "{krate}/clippy.toml: clippy does not merge it with the root `clippy.toml`, so this \
                 file drops the egui-memory fence (#702) for the crate; repeat every \
                 `disallowed-methods` path of the root file, missing: {missing:?}"
            ));
        }
    }
    errors
}

/// Every `.rs` file of `src`, `tests`, `examples` and `benches` of each crate
/// except this one, keyed `<crate>/<path>`.
fn read_crates(crates_dir: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, key: &str, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let key = format!("{key}/{name}");
            if path.is_dir() {
                walk(&path, &key, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.insert(
                    key,
                    std::fs::read_to_string(&path).expect("readable source"),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    let root = crates_dir.join("..");
    for (key, name) in [
        (WORKSPACE_MANIFEST, "Cargo.toml"),
        (WORKSPACE_CLIPPY, "clippy.toml"),
    ] {
        if let Ok(text) = std::fs::read_to_string(root.join(name)) {
            out.insert(key.to_owned(), text);
        }
    }
    for entry in std::fs::read_dir(crates_dir).expect("crates directory") {
        let dir = entry.expect("entry").path();
        let krate = dir
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        if krate == "stokesforge-arch-guard" || !dir.join("Cargo.toml").is_file() {
            continue;
        }
        if let Ok(manifest) = std::fs::read_to_string(dir.join("Cargo.toml")) {
            out.insert(format!("{krate}/Cargo.toml"), manifest);
        }
        if let Ok(config) = std::fs::read_to_string(dir.join("clippy.toml")) {
            out.insert(format!("{krate}/clippy.toml"), config);
        }
        for part in ["src", "tests", "examples", "benches"] {
            walk(&dir.join(part), &format!("{krate}/{part}"), &mut out);
        }
    }
    out
}

/// Errors of the list of shell files that still hold an access marker, over a map
/// from `<crate>/<path under the crate>` to the file's text (masked before the read).
fn shell_access_errors(
    files: &BTreeMap<String, String>,
    shell: &str,
    listed_files: &[&str],
) -> Vec<String> {
    let mut errors = Vec::new();
    let prefix = format!("{shell}/");
    for (path, text) in files {
        let Some(inside) = path.strip_prefix(&prefix) else {
            continue;
        };
        if !inside.ends_with(".rs") {
            continue;
        }
        let holds = has_access(&mask(text));
        let is_listed = listed_files.contains(&inside);
        if holds && !is_listed {
            errors.push(format!(
                "{path}: holds a direct access to egui memory but is not in \
                 SHELL_FILES_WITH_ACCESS: go through stokesforge-ui-memory"
            ));
        }
        if !holds && is_listed {
            errors.push(format!(
                "{path}: stale entry in SHELL_FILES_WITH_ACCESS, no access is left: remove it"
            ));
        }
    }
    for listed in listed_files {
        if !files.contains_key(&format!("{prefix}{listed}")) {
            errors.push(format!(
                "{shell}/{listed}: listed in SHELL_FILES_WITH_ACCESS but the file does not exist: \
                 remove the entry"
            ));
        }
    }
    errors
}

fn listed() -> Vec<&'static str> {
    UNMIGRATED_MEMORY_CRATES
        .iter()
        .map(|(name, _)| *name)
        .collect()
}

#[test]
fn the_memory_allow_stands_only_where_it_is_listed() {
    let files = read_crates(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
    let errors = memory_allow_errors(&files, &listed(), ITEM_MEMORY_ALLOWS);
    assert!(
        errors.is_empty(),
        "memory allow errors:\n{}",
        errors.join("\n")
    );
}

#[test]
fn the_shell_files_with_a_direct_access_are_the_listed_ones() {
    let files = read_crates(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
    let errors = shell_access_errors(&files, SHELL_CRATE, SHELL_FILES_WITH_ACCESS);
    assert!(
        errors.is_empty(),
        "shell access list errors:\n{}",
        errors.join("\n")
    );
}

/// An exception is removed by an issue that is still open: `#702` is closed by the
/// work that wrote this guard, so no entry may cite it.
#[test]
fn no_entry_cites_the_issue_that_wrote_the_guard() {
    let issues = UNMIGRATED_MEMORY_CRATES
        .iter()
        .map(|(_, issue)| *issue)
        .chain(ITEM_MEMORY_ALLOWS.iter().map(|(_, _, issue)| *issue));
    for issue in issues {
        assert_ne!(
            issue, "#702",
            "an entry must cite the issue that removes it"
        );
        assert!(
            issue
                .strip_prefix('#')
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())),
            "`{issue}` is not an issue number"
        );
    }
}

/// A fake tree; every crate named in it depends on egui.
fn tree(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut files: BTreeMap<String, String> = entries
        .iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect();
    let crates: Vec<String> = files
        .keys()
        .filter_map(|path| path.split_once('/').map(|(krate, _)| krate.to_owned()))
        .collect();
    for krate in crates {
        files
            .entry(format!("{krate}/Cargo.toml"))
            .or_insert_with(|| "egui = \"0.36\"".to_owned());
    }
    files
}

fn errors_of(files: &BTreeMap<String, String>, listed: &[&str]) -> Vec<String> {
    memory_allow_errors(files, listed, &[])
}

const ROOT_WITH_ALLOW: &str = "#![allow(clippy::disallowed_methods)] // #1\npub mod a;\n";
const READS: &str = "fn f(ctx: &egui::Context) { ctx.data(|d| d.get_temp::<u8>(id)); }\n";
const ITEM_ENTRY: &[(&str, &str, &str)] = &[("a/src/m.rs", "f", "#9")];
const ITEM_WITH_ACCESS: &str =
    "#[allow(clippy::disallowed_methods)] // #9\nfn f(ctx: &egui::Context) { ctx.data(|d| d.get_temp::<u8>(id)); }\n";

#[test]
fn witness_a_listed_crate_with_root_allow_and_an_access_is_clean() {
    let files = tree(&[
        ("a/src/lib.rs", ROOT_WITH_ALLOW),
        ("a/src/m.rs", READS),
        ("stokesforge-ui-memory/src/lib.rs", ROOT_WITH_ALLOW),
    ]);
    assert_eq!(errors_of(&files, &["a"]), Vec::<String>::new());
}

#[test]
fn witness_the_allow_on_an_unlisted_item_is_refused() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        ("a/src/m.rs", ITEM_WITH_ACCESS),
    ]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("a/src/m.rs"));
}

#[test]
fn witness_a_listed_item_allow_is_clean() {
    let files = tree(&[("a/src/m.rs", ITEM_WITH_ACCESS)]);
    assert_eq!(
        memory_allow_errors(&files, &[], ITEM_ENTRY),
        Vec::<String>::new()
    );
}

#[test]
fn witness_a_listed_item_allow_without_its_issue_on_the_line_is_refused() {
    let files = tree(&[(
        "a/src/m.rs",
        "#[allow(clippy::disallowed_methods)]\nfn f(ctx: &egui::Context) { ctx.data(|d| d.get_temp::<u8>(id)); }\n",
    )]);
    let errors = memory_allow_errors(&files, &[], ITEM_ENTRY);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("cite its issue"));
}

#[test]
fn witness_a_listed_item_without_its_allow_or_without_access_is_stale() {
    let no_allow = tree(&[("a/src/m.rs", "fn f() {}\n")]);
    let errors = memory_allow_errors(&no_allow, &[], ITEM_ENTRY);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("carries no"));
    let no_access = tree(&[(
        "a/src/m.rs",
        "#[allow(clippy::disallowed_methods)] // #9\nfn f() { let x = 1; }\n",
    )]);
    let errors = memory_allow_errors(&no_access, &[], ITEM_ENTRY);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_the_allow_of_another_function_of_a_listed_file_is_refused() {
    let files = tree(&[(
        "a/src/m.rs",
        "#[allow(clippy::disallowed_methods)] // #9\nfn g(ctx: &egui::Context) { ctx.data(|d| d.get_temp::<u8>(id)); }\n",
    )]);
    let errors = memory_allow_errors(&files, &[], ITEM_ENTRY);
    assert!(
        errors.iter().any(|e| e.starts_with("a/src/m.rs:1")),
        "{errors:#?}"
    );
}

#[test]
fn witness_the_inner_allow_of_a_module_file_is_refused() {
    let files = tree(&[
        (
            "a/src/lib.rs",
            "#![allow(clippy::disallowed_methods)]\nfn f() { x.get_temp::<u8>(id); }\n",
        ),
        ("a/src/m.rs", "#![allow(clippy::disallowed_methods)]\n"),
    ]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
}

#[test]
fn witness_the_root_allow_of_an_unlisted_crate_is_refused() {
    let files = tree(&[("b/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n")]);
    let errors = errors_of(&files, &["a"]);
    assert!(
        errors.iter().any(|e| e.starts_with("b/src/lib.rs")),
        "{errors:#?}"
    );
}

#[test]
fn witness_a_wider_allow_is_refused_at_the_root_and_on_an_item() {
    for attribute in [
        "#![allow(clippy::style)]",
        "#![allow(clippy::all)]",
        "#[allow(clippy::all)]",
        "#[allow(clippy::style, dead_code)]",
        "#![expect(clippy::all)]",
        "#![allow(\n    clippy::all\n)]",
    ] {
        let files = tree(&[("b/src/lib.rs", &format!("{attribute}\nfn f() {{}}\n"))]);
        let errors = errors_of(&files, &[]);
        assert_eq!(errors.len(), 1, "{attribute}: {errors:#?}");
    }
}

#[test]
fn witness_a_warn_or_deny_of_the_style_group_is_not_an_allow() {
    let files = tree(&[(
        "b/src/lib.rs",
        "#![warn(clippy::all)]\n#![deny(clippy::style)]\n",
    )]);
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_manifest_that_allows_the_lint_is_refused() {
    for line in [
        "disallowed_methods = \"allow\"",
        "style = \"allow\"",
        "all = { level = \"allow\", priority = -1 }",
        "clippy.all = \"allow\"",
    ] {
        let mut files = tree(&[("b/src/lib.rs", "pub fn f() {}\n")]);
        files.insert(
            "b/Cargo.toml".to_owned(),
            format!("egui = \"0.36\"\n[lints.clippy]\n{line}\n"),
        );
        let errors = errors_of(&files, &[]);
        assert_eq!(errors.len(), 1, "{line}: {errors:#?}");
        assert!(errors[0].starts_with("b/Cargo.toml"));
    }
    let mut files = tree(&[("b/src/lib.rs", "pub fn f() {}\n")]);
    files.insert(
        "b/Cargo.toml".to_owned(),
        "egui = \"0.36\"\n[lints]\nworkspace = true\n".to_owned(),
    );
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_listed_crate_with_no_access_left_is_stale() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        ("a/src/m.rs", "fn f() {}\n"),
    ]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_an_unrelated_data_field_is_not_an_access() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        (
            "a/src/m.rs",
            "fn f(t: &T) -> usize { t.data.len() + t.data(3) + t.items.get_temp_size() }\n",
        ),
    ]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_a_listed_crate_without_the_allow_is_reported() {
    let files = tree(&[("a/src/lib.rs", "pub mod m;\n")]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("no crate-root"));
}

#[test]
fn witness_a_comment_or_string_is_not_an_access_nor_an_allow() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        (
            "a/src/m.rs",
            "// ctx.data(|d| d.get_temp()) and disallowed_methods\n\
             /* ctx.data(|d| 1) /* nested */ */\n\
             const S: &str = \"ctx.data(|d| d.get_temp())\";\n\
             const R: &str = r#\"ctx.data(|d| 1) \" #[allow(clippy::all)]\"#;\n\
             fn f<'a>(c: char) -> &'a str { if c == '\"' { \"\" } else { \"\" } }\n",
        ),
    ]);
    let errors = errors_of(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_the_door_crate_needs_no_list_entry() {
    let files = tree(&[(
        "stokesforge-ui-memory/src/lib.rs",
        "#![allow(clippy::disallowed_methods)]\n",
    )]);
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_crate_without_egui_is_not_read() {
    let mut files = tree(&[("c/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n")]);
    files.insert(
        "c/Cargo.toml".to_owned(),
        "[dependencies]\nserde = \"1\"".to_owned(),
    );
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_allow_warnings_is_refused_at_the_root_and_on_an_item() {
    for attribute in [
        "#![allow(warnings)]",
        "#[allow(warnings)]",
        "#![expect(warnings)]",
        "#![allow(unused, warnings)]",
    ] {
        let files = tree(&[("b/src/lib.rs", &format!("{attribute}\nfn f() {{}}\n"))]);
        let errors = errors_of(&files, &[]);
        assert_eq!(errors.len(), 1, "{attribute}: {errors:#?}");
    }
    let files = tree(&[("b/src/lib.rs", "#![warn(warnings)]\n#![allow(unused)]\n")]);
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_workspace_lint_table_that_allows_the_lint_is_refused() {
    for line in [
        "all = \"allow\"",
        "style = { level = \"allow\", priority = -1 }",
        "disallowed_methods = \"allow\"",
        "warnings = \"allow\"",
    ] {
        let mut files = tree(&[("b/src/lib.rs", "pub fn f() {}\n")]);
        files.insert(
            WORKSPACE_MANIFEST.to_owned(),
            format!("[workspace.lints.clippy]\n{line}\n"),
        );
        let errors = errors_of(&files, &[]);
        assert_eq!(errors.len(), 1, "{line}: {errors:#?}");
        assert!(errors[0].starts_with(WORKSPACE_MANIFEST));
    }
    let mut files = tree(&[("b/src/lib.rs", "pub fn f() {}\n")]);
    files.insert(
        WORKSPACE_MANIFEST.to_owned(),
        "[workspace.lints.clippy]\nall = { level = \"warn\", priority = -1 }\n".to_owned(),
    );
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

const FENCE: &str = "disallowed-methods = [\n    { path = \"egui::Context::data\", reason = \"x\" },\n    { path = \"egui::Context::data_mut\", reason = \"x\" },\n]\n";

#[test]
fn witness_a_crate_clippy_toml_must_repeat_the_whole_fence() {
    let mut files = tree(&[("b/src/lib.rs", "pub fn f() {}\n")]);
    files.insert(WORKSPACE_CLIPPY.to_owned(), FENCE.to_owned());
    // No file in the crate: the root file applies.
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
    // A file that drops the fence, or only half of it.
    for text in [
        "too-many-arguments-threshold = 9\n",
        "disallowed-methods = [{ path = \"egui::Context::data\" }]\n",
    ] {
        files.insert("b/clippy.toml".to_owned(), text.to_owned());
        let errors = errors_of(&files, &[]);
        assert_eq!(errors.len(), 1, "{text}: {errors:#?}");
        assert!(errors[0].starts_with("b/clippy.toml"));
    }
    // A file that carries the whole fence is fine.
    files.insert(
        "b/clippy.toml".to_owned(),
        format!("{FENCE}msrv = \"1.80\"\n"),
    );
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_clippy_toml_of_a_crate_without_egui_is_not_read() {
    let mut files = tree(&[]);
    files.insert("c/src/lib.rs".to_owned(), "pub fn f() {}\n".to_owned());
    files.insert("c/Cargo.toml".to_owned(), "serde = \"1\"".to_owned());
    files.insert("c/clippy.toml".to_owned(), "msrv = \"1.80\"\n".to_owned());
    files.insert(WORKSPACE_CLIPPY.to_owned(), FENCE.to_owned());
    assert_eq!(errors_of(&files, &[]), Vec::<String>::new());
}

/// #721: the list of shell files with a direct access. Witness: drop the
/// unlisted-file check (a migrated file could go back to the map) or the stale
/// check (a file migrated without leaving the list), the matching case below passes.
#[test]
fn witness_the_shell_list_refuses_an_unlisted_marker_and_a_stale_entry() {
    let files = tree(&[
        ("a/src/old.rs", READS),
        ("a/src/clean.rs", "fn f() {}\n"),
        (
            "a/src/commented.rs",
            "// ctx.data(|d| d.get_temp::<u8>(id))\n",
        ),
        ("b/src/other.rs", READS),
    ]);
    // Listed file with a marker, clean file unlisted, a comment, another crate: clean.
    assert_eq!(
        shell_access_errors(&files, "a", &["src/old.rs"]),
        Vec::<String>::new()
    );
    // A marker in an unlisted file fails.
    let errors = shell_access_errors(&files, "a", &[]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("a/src/old.rs") && errors[0].contains("not in"));
    // A listed file without a marker is stale; so is a listed file that is gone.
    let errors = shell_access_errors(&files, "a", &["src/old.rs", "src/clean.rs"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("a/src/clean.rs") && errors[0].contains("stale"));
    let errors = shell_access_errors(&files, "a", &["src/old.rs", "src/gone.rs"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("does not exist"));
}
