//! Where the crate-root `#![allow(clippy::disallowed_methods)]` may stand (#702).
//!
//! The workspace `clippy.toml` refuses egui's memory methods everywhere; the only
//! crate that may touch the `IdTypeMap` is `stokesforge-ui-memory`. A crate that
//! has not been migrated to it yet carries the allow at its crate root, with the
//! issue of its migration, and is listed in `UNMIGRATED_MEMORY_CRATES`. This guard
//! keeps the list and the sources equal:
//!
//! - the allow stands at the root (`src/lib.rs`, `src/main.rs`) of a listed crate
//!   or of `stokesforge-ui-memory`, nowhere else: never on an item, a module or a
//!   test file;
//! - a listed crate that carries it has an access left, otherwise the entry is
//!   stale (the migration is done: remove the allow and the entry).
//!
//! A crate whose `Cargo.toml` does not name egui cannot reach its memory: it is not
//! read (a `disallowed_methods` allow there is about another method).
//!
//! The checks are pure functions over a map of files; the witnesses run them on a
//! fake tree. `stokesforge-arch-guard` itself is not read: it quotes the pattern.

use std::collections::BTreeMap;
use std::path::Path;

/// The crates that still reach egui memory directly, each with the issue that
/// migrates it. Remove the entry in the commit that migrates the crate.
const UNMIGRATED_MEMORY_CRATES: &[(&str, &str)] = &[
    ("stokesforge-app", "#719"),
    ("stokesforge-grid", "#713"),
    ("stokesforge-analysis-forms", "#714"),
    ("stokesforge-graph-properties", "#715"),
    ("stokesforge-import-wizard", "#716"),
    ("stokesforge-shared-pieces", "#717"),
    ("stokesforge-render-egui", "#718"),
    // The kit keeps two accesses, `inplace_edit::Deferred` (#708) and `keys::Held` (#709); whichever lands last removes this entry.
    ("stokesforge-widgets", "#702"),
];

/// The crate that is the door itself.
const DOOR_CRATE: &str = "stokesforge-ui-memory";

const ALLOW: &str = "#![allow(clippy::disallowed_methods)]";

/// What an access to the `IdTypeMap` looks like in the text of a crate.
const ACCESS_MARKERS: &[&str] = &[
    ".data(",
    ".data_mut(",
    ".data.",
    "insert_temp",
    "insert_persisted",
    "get_temp",
    "get_persisted",
    "remove_temp",
];

/// The code lines of a source: comments (`//…`) dropped.
fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"))
}

fn has_access(text: &str) -> bool {
    code_lines(text).any(|line| ACCESS_MARKERS.iter().any(|marker| line.contains(marker)))
}

/// Errors of a map from `<crate>/<path under the crate>` to the file's text.
fn memory_allow_errors(files: &BTreeMap<String, String>, listed: &[&str]) -> Vec<String> {
    let mut errors = Vec::new();
    let egui_crates: Vec<&str> = files
        .iter()
        .filter(|(path, text)| path.ends_with("/Cargo.toml") && text.contains("egui"))
        .filter_map(|(path, _)| path.split_once('/').map(|(krate, _)| krate))
        .collect();
    let mut crates_with_root_allow: BTreeMap<&str, bool> = BTreeMap::new();
    let mut crates_with_access: BTreeMap<&str, bool> = BTreeMap::new();
    for (path, text) in files {
        let Some((krate, inside)) = path.split_once('/') else {
            continue;
        };
        if !egui_crates.contains(&krate) {
            continue;
        }
        let is_root = inside == "src/lib.rs" || inside == "src/main.rs";
        let may_carry = krate == DOOR_CRATE || listed.contains(&krate);
        for line in code_lines(text) {
            if !line.contains("disallowed_methods") {
                continue;
            }
            let attribute = line.split("//").next().unwrap_or("").trim();
            if attribute == ALLOW && is_root && may_carry {
                crates_with_root_allow.insert(krate, true);
            } else {
                errors.push(format!(
                    "{path}: `{line}`: the allow of `disallowed_methods` stands at the \
                     crate root of a listed unmigrated crate or of {DOOR_CRATE}, never on an item, \
                     a module or another file"
                ));
            }
        }
        if has_access(text) {
            crates_with_access.insert(krate, true);
        }
    }
    for krate in listed {
        if !crates_with_root_allow.contains_key(krate) {
            errors.push(format!(
                "{krate}: listed as unmigrated but carries no crate-root `{ALLOW}`: \
                 remove it from UNMIGRATED_MEMORY_CRATES"
            ));
        } else if !crates_with_access.contains_key(krate) {
            errors.push(format!(
                "{krate}: stale entry, no access to egui memory is left: remove its allow and \
                 its entry in UNMIGRATED_MEMORY_CRATES"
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
        for part in ["src", "tests", "examples", "benches"] {
            walk(&dir.join(part), &format!("{krate}/{part}"), &mut out);
        }
    }
    out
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
    let errors = memory_allow_errors(&files, &listed());
    assert!(
        errors.is_empty(),
        "memory allow errors:\n{}",
        errors.join("\n")
    );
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
        files.insert(format!("{krate}/Cargo.toml"), "egui = \"0.36\"".to_owned());
    }
    files
}

const ROOT_WITH_ALLOW: &str = "#![allow(clippy::disallowed_methods)] // #1\npub mod a;\n";
const READS: &str = "fn f(ctx: &egui::Context) { ctx.data(|d| d.get_temp::<u8>(id)); }\n";

#[test]
fn witness_a_listed_crate_with_root_allow_and_an_access_is_clean() {
    let files = tree(&[
        ("a/src/lib.rs", ROOT_WITH_ALLOW),
        ("a/src/m.rs", READS),
        ("stokesforge-ui-memory/src/lib.rs", ROOT_WITH_ALLOW),
    ]);
    assert_eq!(memory_allow_errors(&files, &["a"]), Vec::<String>::new());
}

#[test]
fn witness_the_allow_on_an_item_is_refused() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        (
            "a/src/m.rs",
            "#[allow(clippy::disallowed_methods)]\nfn f() { x.get_temp(); }\n",
        ),
    ]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("a/src/m.rs"));
}

#[test]
fn witness_the_inner_allow_of_a_module_file_is_refused() {
    let files = tree(&[
        (
            "a/src/lib.rs",
            "#![allow(clippy::disallowed_methods)]\nfn f() { x.get_temp(); }\n",
        ),
        ("a/src/m.rs", "#![allow(clippy::disallowed_methods)]\n"),
    ]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
}

#[test]
fn witness_the_root_allow_of_an_unlisted_crate_is_refused() {
    let files = tree(&[("b/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n")]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert!(
        errors.iter().any(|e| e.starts_with("b/src/lib.rs")),
        "{errors:#?}"
    );
}

#[test]
fn witness_a_listed_crate_with_no_access_left_is_stale() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        ("a/src/m.rs", "fn f() {}\n"),
    ]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_a_listed_crate_without_the_allow_is_reported() {
    let files = tree(&[("a/src/lib.rs", "pub mod m;\n")]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("no crate-root"));
}

#[test]
fn witness_a_comment_is_not_an_access_nor_an_allow() {
    let files = tree(&[
        ("a/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n"),
        (
            "a/src/m.rs",
            "// ctx.data(|d| d.get_temp()) and disallowed_methods\n",
        ),
    ]);
    let errors = memory_allow_errors(&files, &["a"]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale"));
}

#[test]
fn witness_the_door_crate_needs_no_list_entry() {
    let files = tree(&[(
        "stokesforge-ui-memory/src/lib.rs",
        "#![allow(clippy::disallowed_methods)]\n",
    )]);
    assert_eq!(memory_allow_errors(&files, &[]), Vec::<String>::new());
}

#[test]
fn witness_a_crate_without_egui_is_not_read() {
    let mut files = tree(&[("c/src/lib.rs", "#![allow(clippy::disallowed_methods)]\n")]);
    files.insert(
        "c/Cargo.toml".to_owned(),
        "[dependencies]\nserde = \"1\"".to_owned(),
    );
    assert_eq!(memory_allow_errors(&files, &[]), Vec::<String>::new());
}
