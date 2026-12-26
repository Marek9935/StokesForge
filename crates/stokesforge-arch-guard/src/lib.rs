//! **Shared** reading of manifests for the dependency guards
//! (`tests/no_ui_dependency.rs` of the foundation crates, of `stokesforge-import`…,
//! `tests/dependencies.rs` of `stokesforge-widgets`).
//! Each crate keeps its own allowlist — that is a per-crate decision —
//! but the way to read a `Cargo.toml` is written here once, so as not to
//! repeat the same blind spot six times (issue #24).
//!
//! # Policy
//!
//! - **Count**: `[dependencies]`, `[build-dependencies]` and their conditional
//!   variants `[target.'cfg(…)'.dependencies]` /
//!   `[target.….build-dependencies]` — a conditional dependency is a
//!   dependency; optional dependencies (features) count too.
//! - **Do not count**: `[dev-dependencies]` (test tooling, never
//!   shipped) — conditional ones included.
//! - **Real name**: a renamed dependency (`alias = { package = "real" }`)
//!   is judged on its **real** package, not on its local key; the alias grants
//!   no right.

use toml::Value;

/// The dependency sections that count, with their readable path.
fn dependency_tables(manifest: &Value) -> Vec<(String, &toml::map::Map<String, Value>)> {
    let mut tables = Vec::new();
    for kind in ["dependencies", "build-dependencies"] {
        if let Some(table) = manifest.get(kind).and_then(Value::as_table) {
            tables.push((kind.to_string(), table));
        }
    }
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        for (target, content) in targets {
            for kind in ["dependencies", "build-dependencies"] {
                if let Some(table) = content.get(kind).and_then(Value::as_table) {
                    tables.push((format!("target.{target}.{kind}"), table));
                }
            }
        }
    }
    tables
}

/// Name of the real package behind a dependency entry.
fn real_package_name<'a>(key: &'a str, spec: &'a Value) -> &'a str {
    spec.get("package").and_then(Value::as_str).unwrap_or(key)
}

/// The dependencies of `manifest` (TOML text) that are not in
/// `allowed`, as `section: key` (or `section: key (real package)`
/// for an alias). Empty list: the manifest respects the allowlist.
pub fn undeclared_dependencies(manifest: &str, allowed: &[&str]) -> Vec<String> {
    let parsed: Value = manifest.parse().expect("valid Cargo.toml");
    let mut found = Vec::new();
    for (section, table) in dependency_tables(&parsed) {
        for (key, spec) in table {
            let package = real_package_name(key, spec);
            if !allowed.contains(&package) {
                found.push(if package == key {
                    format!("{section}: {key}")
                } else {
                    format!("{section}: {key} (real package: {package})")
                });
            }
        }
    }
    found
}

/// Checks the `Cargo.toml` of the crate located in `manifest_dir` (pass
/// `env!("CARGO_MANIFEST_DIR")`): panics, with the list of dependencies
/// outside the allowlist, if any of them is not in `allowed`.
pub fn assert_only_allowed_dependencies(manifest_dir: &str, allowed: &[&str]) {
    let path = std::path::Path::new(manifest_dir).join("Cargo.toml");
    let manifest = std::fs::read_to_string(&path).expect("readable Cargo.toml");
    let offending = undeclared_dependencies(&manifest, allowed);
    assert!(
        offending.is_empty(),
        "dependencies not listed in ALLOWED_DEPENDENCIES of {}: {offending:?}. \
         An addition is a conscious decision: add it to the crate's allowlist, \
         never widen the list just to make the test pass.",
        path.display()
    );
}

// ---------------------------------------------------------------------------
// Integration test layout (#683)
// ---------------------------------------------------------------------------

/// Tokens that must never appear in a file merged into a crate's `it` test
/// binary: every test of `it` runs as a thread of one process, so a global
/// mutation (environment, working directory, allocator, process-wide
/// language switch) would leak into the other tests. `test_language(` is
/// checked separately ([`language_switch_in`]): it only pins English under a
/// lock when its argument is `Language::English`, otherwise it switches. A test
/// that needs one of them is a standalone `[[test]]` of its own.
pub const FORBIDDEN_IN_IT: &[&str] = &[
    "set_var(",
    "remove_var(",
    "set_current_dir(",
    "#[global_allocator]",
    "set_language(",
];

/// Reads the files of `tests/` of the crate in `manifest_dir` (keys are
/// crate-relative paths with `/`) and returns the errors of
/// [`test_binary_errors`] for its `Cargo.toml`.
pub fn crate_test_binary_errors(manifest_dir: &std::path::Path) -> Vec<String> {
    fn walk(
        dir: &std::path::Path,
        base: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, String>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path
                    .strip_prefix(base)
                    .expect("under the crate")
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&path).expect("readable test file");
                out.insert(rel, text);
            }
        }
    }
    let manifest =
        std::fs::read_to_string(manifest_dir.join("Cargo.toml")).expect("readable Cargo.toml");
    let mut files = std::collections::BTreeMap::new();
    walk(&manifest_dir.join("tests"), manifest_dir, &mut files);
    test_binary_errors(&manifest, &files)
}

/// The text of a line without its `//` comment.
/// A `//` inside a string literal (`"https://…"`) does not start a comment.
fn without_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Whether the call whose text follows `test_language(` (`after`) passes
/// something other than `Language::English` (a trailing comma is ignored).
/// The one argument check, shared by [`language_switch_in`] and
/// [`lib_language_switch_errors`].
fn switches_language(after: &str) -> bool {
    let argument = after
        .split(')')
        .next()
        .unwrap_or(after)
        .trim()
        .trim_end_matches(',')
        .trim();
    !argument.ends_with("Language::English")
}

/// Whether `code` calls `test_language(` with something other than
/// `Language::English` (which only pins the default under a lock).
fn language_switch_in(code: &str) -> bool {
    let mut rest = code;
    while let Some(at) = rest.find("test_language(") {
        let after = &rest[at + "test_language(".len()..];
        if switches_language(after) {
            return true;
        }
        rest = after;
    }
    false
}

/// Files allowed to call `set_language(` in `crates/*/src/`, with the exact
/// number of calls (the definition counts as one). Everything else in `src/`
/// is a unit (lib) test or product code that must not switch the language.
pub const SET_LANGUAGE_ALLOWED: &[(&str, usize)] = &[
    // The definition, `LanguageGuard::drop` and `test_language`.
    ("crates/stokesforge-app-state/src/i18n.rs", 3),
    // The language picked in File > Language or the Preferences combo.
    ("crates/stokesforge-app/src/app.rs", 1),
];

/// Errors of the lib-test language rule (#729): a unit test (`#[cfg(test)]` in
/// `src/`) runs as a thread of the lib test binary, so a process-wide language
/// switch would be seen by every other lib test reading translated text.
/// `files` maps workspace-relative paths (`crates/x/src/a.rs`, `/`) to their
/// text; only `crates/*/src/**/*.rs` is read, the arch-guard crate (whose own
/// strings name the tokens) excepted. Refused: `test_language(` with an
/// argument other than `Language::English` (a lock only, no switch), and
/// `set_language(` in code outside [`SET_LANGUAGE_ALLOWED`] (comments ignored;
/// an allowed file must have exactly its count).
pub fn lib_language_switch_errors(
    files: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for (file, text) in files {
        let in_src = file
            .strip_prefix("crates/")
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(krate, rest)| {
                krate != "stokesforge-arch-guard"
                    && rest.starts_with("src/")
                    && rest.ends_with(".rs")
            });
        if !in_src {
            continue;
        }
        let code: String = text
            .lines()
            .map(|line| format!("{}\n", without_line_comment(line)))
            .collect();
        let line_of = |at: usize| code[..at].matches('\n').count() + 1;
        let mut from = 0;
        while let Some(found) = code[from..].find("test_language(") {
            let at = from + found;
            from = at + "test_language(".len();
            if code[..at].trim_end().ends_with("fn") {
                continue;
            }
            if switches_language(&code[from..]) {
                errors.push(format!(
                    "{file}:{}: `test_language(` with an argument other than `Language::English` in a crate's `src/`: a lib test must not switch the process-wide language (it races the other lib tests); put the test in a `tests/` binary of its own (the `language` binary of stokesforge-app-state), or read the catalog through a loader",
                    line_of(at)
                ));
            }
        }
        let calls: Vec<usize> = code
            .match_indices("set_language(")
            .map(|(at, _)| at)
            .collect();
        let allowed = SET_LANGUAGE_ALLOWED
            .iter()
            .find(|(path, _)| path == file)
            .map(|(_, count)| *count);
        match allowed {
            Some(count) if calls.len() == count => {}
            Some(count) => errors.push(format!(
                "{file}: {} `set_language(` call(s), the allow list says {count}: a new call needs a decision (docs/tests.md § Guards not to break)",
                calls.len()
            )),
            None => errors.extend(calls.iter().map(|&at| {
                format!(
                    "{file}:{}: `set_language(` in a crate's `src/`: it switches the process-wide language and races the other lib tests; use a `tests/` binary of its own or a loader",
                    line_of(at)
                )
            })),
        }
    }
    errors
}

/// Reads `crates/*/src/**/*.rs` below `workspace` and returns
/// [`lib_language_switch_errors`] for them.
pub fn workspace_lib_language_errors(workspace: &std::path::Path) -> Vec<String> {
    fn walk(
        dir: &std::path::Path,
        base: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, String>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path
                    .strip_prefix(base)
                    .expect("under the workspace")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(
                    rel,
                    std::fs::read_to_string(&path).expect("readable source"),
                );
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(workspace.join("crates")) {
        for entry in entries.flatten() {
            walk(&entry.path().join("src"), workspace, &mut files);
        }
    }
    lib_language_switch_errors(&files)
}

/// `name` of a `mod name;` declaration on this line (any visibility), if any.
fn declared_module(line: &str) -> Option<&str> {
    let code = without_line_comment(line).trim();
    let code = match code.strip_prefix("pub") {
        Some(rest) if rest.starts_with('(') => rest.split_once(')')?.1.trim_start(),
        Some(rest) => rest.trim_start(),
        None => code,
    };
    let name = code.strip_prefix("mod ")?.trim().strip_suffix(';')?.trim();
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')).then_some(name)
}

/// The file a `mod name;` of `parent` designates, with the directory its
/// own modules live in.
fn resolve_module(
    parent: &str,
    parent_is_root: bool,
    name: &str,
    path_attribute: Option<&str>,
    files: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    let (parent_dir, parent_stem) = parent.rsplit_once('/').unwrap_or(("", parent));
    let parent_stem = parent_stem.trim_end_matches(".rs");
    if let Some(explicit) = path_attribute {
        let joined = if parent_dir.is_empty() {
            explicit.to_string()
        } else {
            format!("{parent_dir}/{explicit}")
        };
        return files.contains_key(&joined).then_some(joined);
    }
    let dir = if parent_is_root || parent_stem == "mod" {
        parent_dir.to_string()
    } else {
        format!("{parent_dir}/{parent_stem}")
    };
    let flat = format!("{dir}/{name}.rs");
    if files.contains_key(&flat) {
        return Some(flat);
    }
    let nested = format!("{dir}/{name}/mod.rs");
    files.contains_key(&nested).then_some(nested)
}

/// Every file reached from `root` through `mod x;` declarations
/// (`root` itself excluded).
fn reached_files(root: &str, files: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    let mut reached: Vec<String> = Vec::new();
    let mut pending = vec![(root.to_string(), true)];
    while let Some((file, is_root)) = pending.pop() {
        let Some(text) = files.get(&file) else {
            continue;
        };
        let mut path_attribute: Option<String> = None;
        for line in text.lines() {
            let code = without_line_comment(line).trim();
            if let Some(rest) = code.strip_prefix("#[path") {
                path_attribute = rest.split('"').nth(1).map(str::to_string);
            }
            let after_attributes = code.rsplit_once(']').map_or(code, |(_, after)| after);
            if let Some(name) = declared_module(after_attributes) {
                if let Some(found) =
                    resolve_module(&file, is_root, name, path_attribute.as_deref(), files)
                {
                    if !reached.contains(&found) {
                        reached.push(found.clone());
                        pending.push((found, false));
                    }
                }
            }
            if !after_attributes.trim().is_empty() {
                path_attribute = None;
            }
        }
    }
    reached
}

/// Errors of the integration test layout of one crate (#683): `manifest` is
/// its `Cargo.toml`, `files` the `.rs` files under its `tests/` (crate
/// relative path with `/`, then text).
///
/// A crate with `autotests = false` has one `it` test binary (a root that
/// declares `mod <file>;` for every merged file) plus a few standalone
/// `[[test]]` binaries. Refused: a `tests/*.rs` that is neither a target
/// nor a module of exactly one root; a file that is both; a standalone
/// target whose name is not its file stem; a global mutation in a file
/// reached from `it`. A crate with a single test file and no `autotests = false`
/// is not checked; with two or more it is refused.
pub fn test_binary_errors(
    manifest: &str,
    files: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let parsed: Value = manifest.parse().expect("valid Cargo.toml");
    let autotests = parsed
        .get("package")
        .and_then(|p| p.get("autotests"))
        .and_then(Value::as_bool);
    if autotests != Some(false) {
        let top_level = files
            .keys()
            .filter(|f| f.strip_prefix("tests/").is_some_and(|r| !r.contains('/')))
            .count();
        return if top_level >= 2 {
            vec![format!(
                "Cargo.toml has {top_level} files in tests/ but no `autotests = false` in [package]: each file would be its own test binary. Add `autotests = false`, `[[test]] name = \"it\" path = \"tests/it.rs\"` and a `mod` line per file (docs/tests.md, Integration test layout)"
            )]
        } else {
            Vec::new()
        };
    }
    let mut errors = Vec::new();
    let mut targets: Vec<(String, String)> = Vec::new();
    for target in parsed
        .get("test")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = target
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let path = target
            .get("path")
            .and_then(Value::as_str)
            .map_or_else(|| format!("tests/{name}.rs"), str::to_string);
        let stem = path
            .strip_prefix("tests/")
            .and_then(|f| f.strip_suffix(".rs"));
        if let Some(stem) = stem {
            if !stem.contains('/') && stem != name {
                errors.push(format!(
                    "[[test]] name = \"{name}\" points at {path}: a test target is named after its file stem, \
                     use name = \"{stem}\" (the name is what `cargo test --test` takes)"
                ));
            }
        }
        targets.push((name, path));
    }
    let roots: Vec<&(String, String)> = targets.iter().collect();
    let reached: Vec<(&(String, String), Vec<String>)> = roots
        .iter()
        .map(|target| (*target, reached_files(&target.1, files)))
        .collect();
    for file in files.keys() {
        let top_level = file
            .strip_prefix("tests/")
            .is_some_and(|rest| !rest.contains('/'));
        if !top_level {
            continue;
        }
        let is_target = targets.iter().any(|(_, path)| path == file);
        let owners: Vec<&str> = reached
            .iter()
            .filter(|(_, list)| list.contains(file))
            .map(|(target, _)| target.0.as_str())
            .collect();
        if is_target && !owners.is_empty() {
            errors.push(format!(
                "{file} is both a [[test]] target and a `mod` of {owners:?}: keep one. Delete its `mod` line to keep it standalone, or delete its [[test]] entry to merge it"
            ));
        } else if !is_target && owners.is_empty() {
            errors.push(format!(
                "{file} is not run by any test binary (autotests = false): add `mod {};` to tests/it.rs, or a [[test]] entry (name = \"{}\", path = \"{file}\") with the reason it needs its own process",
                file_stem(file),
                file_stem(file)
            ));
        } else if owners.len() > 1 {
            errors.push(format!("{file} is a `mod` of several test binaries {owners:?}: it would run twice; keep one"));
        }
    }
    for (target, list) in &reached {
        if target.0 != "it" {
            continue;
        }
        for file in std::iter::once(&target.1).chain(list.iter()) {
            let Some(text) = files.get(file) else {
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                let code = without_line_comment(line);
                if language_switch_in(code) {
                    errors.push(format!(
                        "{file}:{}: `test_language(` with an argument other than `Language::English` in a file merged into the `it` test binary: it switches the process-wide language; move this file into the standalone `language` binary or its own [[test]] target",
                        number + 1
                    ));
                }
                for token in FORBIDDEN_IN_IT {
                    if code.contains(token) {
                        errors.push(format!(
                            "{file}:{}: `{token}` in a file merged into the `it` test binary, where every test is a thread of one process: \
                             move this file out of tests/it.rs into its own [[test]] target (standalone process), or remove the global mutation",
                            number + 1
                        ));
                    }
                }
            }
        }
    }
    errors
}

fn file_stem(file: &str) -> &str {
    file.rsplit('/')
        .next()
        .unwrap_or(file)
        .trim_end_matches(".rs")
}

#[cfg(test)]
mod tests {
    use super::undeclared_dependencies;

    const ALLOWED: &[&str] = &["thiserror", "stokesforge-id"];

    fn offending(manifest: &str) -> Vec<String> {
        undeclared_dependencies(manifest, ALLOWED)
    }

    /// Witness: a conforming manifest reports nothing.
    #[test]
    fn a_conforming_manifest_passes() {
        let manifest = r#"
            [dependencies]
            thiserror = "2"
            stokesforge-id = { path = "../stokesforge-id" }
            [dev-dependencies]
            proptest = "1"
        "#;
        assert!(offending(manifest).is_empty());
    }

    /// Negative witness 1: the normal section.
    #[test]
    fn a_normal_forbidden_dependency_is_caught() {
        let manifest = "[dependencies]\neframe = \"0.36\"\n";
        assert_eq!(offending(manifest), vec!["dependencies: eframe"]);
    }

    /// Negative witness 2: the `target` section (the audit's blind spot).
    #[test]
    fn a_target_specific_dependency_is_caught() {
        let manifest = r#"
            [target.'cfg(target_os = "linux")'.dependencies]
            eframe = "0.36"
        "#;
        let found = offending(manifest);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("eframe"));
    }

    /// Negative witness 3: an alias on an allowed key does not hide the
    /// real package.
    #[test]
    fn a_renamed_package_is_judged_by_its_real_name() {
        let manifest = r#"
            [dependencies]
            thiserror = { package = "eframe", version = "0.36" }
        "#;
        let found = offending(manifest);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("real package: eframe"));
    }

    /// An alias whose real package is allowed is accepted.
    #[test]
    fn an_alias_of_an_allowed_package_passes() {
        let manifest = "[dependencies]\nerrors = { package = \"thiserror\", version = \"2\" }\n";
        assert!(offending(manifest).is_empty());
    }

    /// Negative witness 4: an optional dependency (feature) counts.
    #[test]
    fn an_optional_dependency_is_caught() {
        let manifest = "[dependencies]\neframe = { version = \"0.36\", optional = true }\n";
        assert_eq!(offending(manifest), vec!["dependencies: eframe"]);
    }

    /// Build dependencies count; test dependencies do not.
    #[test]
    fn build_dependencies_count_and_dev_dependencies_do_not() {
        let manifest = r#"
            [build-dependencies]
            cc = "1"
            [dev-dependencies]
            eframe = "0.36"
            [target.'cfg(unix)'.dev-dependencies]
            egui = "0.36"
        "#;
        assert_eq!(offending(manifest), vec!["build-dependencies: cc"]);
    }

    // ---- integration test layout (#683) ----

    use super::test_binary_errors;
    use std::collections::BTreeMap;

    const IT_MANIFEST: &str = "[package]\nname = \"x\"\nautotests = false\n[[test]]\nname = \"it\"\npath = \"tests/it.rs\"\n";

    fn layout(manifest: &str, files: &[(&str, &str)]) -> Vec<String> {
        let map: BTreeMap<String, String> = files
            .iter()
            .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
            .collect();
        test_binary_errors(manifest, &map)
    }

    #[test]
    fn a_conforming_layout_passes() {
        let manifest =
            format!("{IT_MANIFEST}[[test]]\nname = \"solo\"\npath = \"tests/solo.rs\"\n");
        let errors = layout(
            &manifest,
            &[
                ("tests/it.rs", "mod common;\nmod a;\n"),
                ("tests/common/mod.rs", ""),
                ("tests/a.rs", "use crate::common;\n"),
                (
                    "tests/solo.rs",
                    "mod common;\nfn f() { std::env::set_var(\"A\", \"1\"); }\n",
                ),
            ],
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn an_orphan_file_is_refused_by_name() {
        let errors = layout(IT_MANIFEST, &[("tests/it.rs", ""), ("tests/a.rs", "")]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("tests/a.rs") && errors[0].contains("mod a;"));
    }

    #[test]
    fn a_file_both_target_and_module_is_refused() {
        let manifest = format!("{IT_MANIFEST}[[test]]\nname = \"a\"\npath = \"tests/a.rs\"\n");
        let errors = layout(
            &manifest,
            &[("tests/it.rs", "mod a;\n"), ("tests/a.rs", "")],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("both"));
    }

    #[test]
    fn a_module_of_two_roots_is_refused() {
        let manifest =
            format!("{IT_MANIFEST}[[test]]\nname = \"other\"\npath = \"tests/other.rs\"\n");
        let errors = layout(
            &manifest,
            &[
                ("tests/it.rs", "mod a;\n"),
                ("tests/other.rs", "mod a;\n"),
                ("tests/a.rs", ""),
            ],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("several"));
    }

    #[test]
    fn attributes_before_a_mod_line_still_count() {
        let errors = layout(
            IT_MANIFEST,
            &[
                (
                    "tests/it.rs",
                    "#[cfg(unix)]\nmod a;\n#[macro_use]\nmod b;\n#[cfg(unix)] mod c;\n",
                ),
                ("tests/a.rs", ""),
                ("tests/b.rs", ""),
                ("tests/c.rs", ""),
            ],
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_global_mutation_in_a_merged_module_is_refused() {
        let errors = layout(
            IT_MANIFEST,
            &[
                ("tests/it.rs", "mod a;\n"),
                (
                    "tests/a.rs",
                    "fn f() { std::env::set_var(\"A\", \"1\"); }\n",
                ),
            ],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("tests/a.rs:1"));
    }

    #[test]
    fn the_same_text_in_a_comment_is_accepted() {
        let errors = layout(
            IT_MANIFEST,
            &[
                ("tests/it.rs", "mod a;\n"),
                (
                    "tests/a.rs",
                    "// never call set_var( here\nfn f() {} // set_language(\n",
                ),
            ],
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn every_forbidden_token_is_refused_in_a_support_module() {
        for token in super::FORBIDDEN_IN_IT {
            let body = format!("{token}\n");
            let errors = layout(
                IT_MANIFEST,
                &[
                    ("tests/it.rs", "mod common;\n"),
                    ("tests/common/mod.rs", &body),
                ],
            );
            assert_eq!(errors.len(), 1, "{token}: {errors:?}");
        }
    }

    #[test]
    fn a_target_not_named_after_its_file_is_refused() {
        let manifest =
            "[package]\nautotests = false\n[[test]]\nname = \"x\"\npath = \"tests/y.rs\"\n";
        let errors = layout(manifest, &[("tests/y.rs", "")]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("name = \"y\""));
    }

    #[test]
    fn a_crate_with_a_single_test_file_and_no_autotests_false_is_not_checked() {
        let errors = layout(
            "[package]\nname = \"x\"\n",
            &[("tests/a.rs", "fn f() { set_var(); }")],
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_support_file_reached_through_a_path_attribute_is_scanned() {
        let errors = layout(
            IT_MANIFEST,
            &[
                ("tests/it.rs", "mod a;\n"),
                ("tests/a.rs", "#[path = \"support/x.rs\"]\nmod x;\n"),
                (
                    "tests/support/x.rs",
                    "fn f() { std::env::set_var(\"A\", \"1\"); }\n",
                ),
            ],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("tests/support/x.rs"), "{errors:?}");
    }

    #[test]
    fn test_language_is_accepted_for_english_only() {
        let english = "let _l = i18n::test_language(i18n::Language::English);\n";
        let ok = layout(
            IT_MANIFEST,
            &[("tests/it.rs", "mod a;\n"), ("tests/a.rs", english)],
        );
        assert!(ok.is_empty(), "{ok:?}");
        let french = "let _l = i18n::test_language(Language::French);\n";
        let errors = layout(
            IT_MANIFEST,
            &[("tests/it.rs", "mod a;\n"), ("tests/a.rs", french)],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    fn lib_errors(files: &[(&str, &str)]) -> Vec<String> {
        let map = files
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        super::lib_language_switch_errors(&map)
    }

    #[test]
    fn a_lib_test_switching_the_language_is_refused() {
        let f = "crates/x/src/a.rs";
        let cases = [
            "#[cfg(test)]\nmod t { fn f() { i18n::set_language(Language::French); } }\n",
            "let _l = i18n::test_language(Language::French);\n",
            "let _l = i18n::test_language(language);\n",
            "let _l = i18n::test_language(\n    Language::French,\n);\n",
        ];
        for body in cases {
            let errors = lib_errors(&[(f, body)]);
            assert_eq!(errors.len(), 1, "{body}: {errors:?}");
            assert!(errors[0].starts_with("crates/x/src/a.rs:"), "{errors:?}");
        }
    }

    #[test]
    fn english_comments_and_the_definition_are_accepted_in_src() {
        let f = "crates/x/src/a.rs";
        let cases = [
            "let _l = i18n::test_language(Language::English);\n",
            "let _l = i18n::test_language(\n    Language::English,\n);\n",
            "// set_language(Language::French)\n/// test_language(language)\n",
            "pub fn test_language(language: Language) -> LanguageGuard {}\n",
        ];
        for body in cases {
            let errors = lib_errors(&[(f, body)]);
            assert!(errors.is_empty(), "{body}: {errors:?}");
        }
    }

    #[test]
    fn only_crate_sources_are_scanned_and_the_line_is_reported() {
        let bad = "fn f() {}\nset_language(Language::French);\n";
        assert!(lib_errors(&[("crates/x/tests/a.rs", bad)]).is_empty());
        assert!(lib_errors(&[("crates/stokesforge-arch-guard/src/lib.rs", bad)]).is_empty());
        let errors = lib_errors(&[("crates/x/src/a.rs", bad)]);
        assert!(errors[0].starts_with("crates/x/src/a.rs:2:"), "{errors:?}");
    }

    #[test]
    fn an_allow_listed_file_needs_its_exact_count() {
        let file = "crates/stokesforge-app/src/app.rs";
        let one = "i18n::set_language(language);\n";
        assert!(lib_errors(&[(file, one)]).is_empty());
        let two = "i18n::set_language(language);\nset_language(Language::French);\n";
        assert_eq!(lib_errors(&[(file, two)]).len(), 1);
        assert_eq!(lib_errors(&[(file, "")]).len(), 1);
    }

    #[test]
    fn a_double_slash_in_a_string_does_not_hide_a_later_token() {
        let body = "let u = \"https://a\"; std::env::set_var(\"A\", \"1\");\n";
        let errors = layout(
            IT_MANIFEST,
            &[("tests/it.rs", "mod a;\n"), ("tests/a.rs", body)],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn a_crate_with_two_test_files_needs_autotests_false() {
        let errors = layout(
            "[package]\nname = \"x\"\n",
            &[("tests/a.rs", ""), ("tests/b.rs", "")],
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("autotests = false"), "{errors:?}");
    }

    #[test]
    fn a_path_attribute_on_an_inline_module_does_not_leak() {
        // `#[path]` belongs to the inline `mod x { }`: `mod y;` is tests/y.rs,
        // so tests/support/z.rs (with a forbidden token) is never reached.
        let errors = layout(
            IT_MANIFEST,
            &[
                (
                    "tests/it.rs",
                    "#[path = \"support/z.rs\"]\nmod x {\n}\nmod y;\n",
                ),
                ("tests/y.rs", "fn clean() {}\n"),
                ("tests/support/z.rs", "set_var("),
            ],
        );
        assert!(errors.is_empty(), "{errors:?}");
        // And `y.rs` is really reached: a token there is seen.
        let errors = layout(
            IT_MANIFEST,
            &[
                ("tests/it.rs", "#[path = \"a.rs\"] mod x { }\nmod y;\n"),
                (
                    "tests/y.rs",
                    "fn f() { std::env::set_var(\"A\", \"1\"); }\n",
                ),
                ("tests/a.rs", ""),
            ],
        );
        assert!(
            errors.iter().any(|e| e.contains("tests/y.rs")),
            "{errors:?}"
        );
    }
}
