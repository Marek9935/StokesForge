//! Rules of the UI code that were held by prose only (#695, items 2 to 4), read
//! through the single list of sources (`support/sources.rs`): every UI crate,
//! production code only (comments and `#[cfg(test)]` items blanked).
//!
//! - the logo is never `include_bytes!`-ed and `assets/logo` is never named in
//!   code (`.claude/rules/app-ui.md`): it is read at run time from the installed
//!   icon, so a build without the folder stays the same code;
//! - no `parse::<f64>` / `parse::<f32>`: a number typed by the user goes through
//!   `stokesforge_core::number_format::parse_input` (decimal comma, #223). Not
//!   seen: `let v: f64 = t.parse()` without the turbofish, review holds it;
//! - never `.replace(MISSING_TEXT_DISPLAY, "")` (`.claude/rules/copy.md`): a
//!   missing cell is emptied before conversion to text (`cell_copy_text_in`),
//!   erasing afterwards would also erase typed non-breaking spaces. Matched
//!   with a path (`state::MISSING_TEXT_DISPLAY`), an `&`, and over several lines;
//! - coverage: every crate whose manifest depends on `egui` has files in
//!   `sources()`, or is in [`NOT_READ`] with its reason. A UI crate added
//!   without being added to `support/sources.rs` would escape every guard above.
//!
//! Each rule is a function over sources; its witness feeds it fake in-memory
//! sources. The mutation proof of each is in `docs/tests.md` § Guards not to
//! break.

// `labels.rs` mounts `support/sources.rs` once for the binary (mounting it twice
// is refused by clippy::duplicate_mod).
use crate::labels::sources;
use sources::{is_ident, line_of, SourceFile};
use std::path::Path;

/// The crates that depend on egui and are deliberately not read by
/// `support/sources.rs`, each with its reason.
const NOT_READ: &[(&str, &str)] = &[
    (
        "stokesforge-render-egui",
        "rendering backend: paints plotters output as egui shapes, holds no interface text and no widget",
    ),
];

/// The dependency keys that make a crate "depend on egui".
const EGUI_KEYS: &[&str] = &["egui", "eframe", "egui_extras"];

// ---------------------------------------------------------------------------
// Matching helpers (over the char views of a `Mask`)
// ---------------------------------------------------------------------------

/// Each token of `tokens` written in turn from `at`, whitespace (line breaks
/// included) allowed before each; the position after the last one.
fn seq_at(chars: &[char], at: usize, tokens: &[&str]) -> Option<usize> {
    let mut i = at;
    for token in tokens {
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        let n = token.chars().count();
        if !token
            .chars()
            .enumerate()
            .all(|(k, c)| chars.get(i + k) == Some(&c))
        {
            return None;
        }
        i += n;
    }
    Some(i)
}

fn positions_of_word(chars: &[char], word: &str) -> Vec<usize> {
    let n = word.chars().count();
    (0..chars.len())
        .filter(|&i| {
            sources::starts_with_at(chars, i, word)
                && (i == 0 || !is_ident(chars[i - 1]))
                && !chars.get(i + n).is_some_and(|c| is_ident(*c))
        })
        .collect()
}

fn skip_back_ws(chars: &[char], mut i: usize) -> usize {
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    i
}

// ---------------------------------------------------------------------------
// The rules
// ---------------------------------------------------------------------------

/// `path:line: what` for each place of the production code of `files` where
/// `find` (given the char views `mask`, `code`) returns a position.
fn scan(
    files: &[SourceFile],
    find: impl Fn(&[char], &[char]) -> Vec<(usize, &'static str)>,
) -> Vec<String> {
    let mut out = Vec::new();
    for file in files {
        let view = file.production();
        for (position, what) in find(&view.mask, &view.code) {
            out.push(format!(
                "{}:{}: {what}",
                file.path,
                line_of(&view.original, position)
            ));
        }
    }
    out
}

const LOGO_FOLDER: &str = concat!("assets", "/logo");
const LOGO_FOLDER_WINDOWS: &str = concat!("assets", "\\\\logo");

/// The logo is named nowhere in code, and no `include_bytes!` argument names it.
fn logo_violations(files: &[SourceFile]) -> Vec<String> {
    scan(files, |mask, code| {
        let mut found = Vec::new();
        for i in 0..code.len() {
            if sources::starts_with_at(code, i, LOGO_FOLDER)
                || sources::starts_with_at(code, i, LOGO_FOLDER_WINDOWS)
            {
                found.push((
                    i,
                    "names the logo folder (read it at run time, never at build time)",
                ));
            }
        }
        for i in 0..mask.len() {
            if !sources::starts_with_at(mask, i, "include_") || (i > 0 && is_ident(mask[i - 1])) {
                continue;
            }
            let name = sources::ident_at(mask, i);
            let Some(open) = seq_at(mask, i + name.chars().count(), &["!", "("]) else {
                continue;
            };
            let end = sources::closing(mask, open - 1).unwrap_or(open);
            let argument: String = code[open..end].iter().collect::<String>().to_lowercase();
            if argument.contains("logo") {
                found.push((i, "include_*! of the logo"));
            }
        }
        found
    })
}

/// `parse::<f64>` and `parse::<f32>` in production code.
fn parse_violations(files: &[SourceFile]) -> Vec<String> {
    scan(files, |mask, _| {
        let mut found = Vec::new();
        for i in positions_of_word(mask, "parse") {
            for float in ["f64", "f32"] {
                if seq_at(mask, i + "parse".len(), &["::", "<", float, ">"]).is_some() {
                    found.push((i, "parse::<float> (use number_format::parse_input)"));
                }
            }
        }
        found
    })
}

/// `.replace(MISSING_TEXT_DISPLAY, "")`, whatever the path in front of the
/// constant, with or without `&`, on one or several lines.
fn missing_text_violations(files: &[SourceFile]) -> Vec<String> {
    scan(files, |_, code| {
        let mut found = Vec::new();
        for i in positions_of_word(code, "MISSING_TEXT_DISPLAY") {
            // After: `, ""` then `)`.
            let n = "MISSING_TEXT_DISPLAY".chars().count();
            if seq_at(code, i + n, &[",", "\"\"", ")"]).is_none()
                && seq_at(code, i + n, &[",", "\"\"", ",", ")"]).is_none()
            {
                continue;
            }
            // Before: an optional `path::` chain, an optional `&`, `(`, `replace`, `.`.
            let mut j = skip_back_ws(code, i);
            while j >= 2 && code[j - 1] == ':' && code[j - 2] == ':' {
                j = skip_back_ws(code, j - 2);
                while j > 0 && is_ident(code[j - 1]) {
                    j -= 1;
                }
                j = skip_back_ws(code, j);
            }
            if j > 0 && code[j - 1] == '&' {
                j = skip_back_ws(code, j - 1);
            }
            if j == 0 || code[j - 1] != '(' {
                continue;
            }
            j = skip_back_ws(code, j - 1);
            let name = "replace";
            let len = name.len();
            if j < len || code[j - len..j].iter().collect::<String>() != name {
                continue;
            }
            j = skip_back_ws(code, j - len);
            if j > 0 && code[j - 1] == '.' {
                found.push((
                    i,
                    ".replace(MISSING_TEXT_DISPLAY, \"\") (empty the cell before converting)",
                ));
            }
        }
        found
    })
}

// ---------------------------------------------------------------------------
// Coverage of the sources
// ---------------------------------------------------------------------------

/// Whether a manifest has an egui crate among its dependencies: `egui = …`,
/// `egui.workspace = true`, or a `[dependencies.egui]` table (any dependency
/// section, target-specific ones included).
fn depends_on_egui(manifest: &str) -> bool {
    let mut in_dependencies = false;
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            let last = header.rsplit('.').next().unwrap_or("");
            if header.contains("dependencies.") && EGUI_KEYS.contains(&last) {
                return true;
            }
            in_dependencies = header.ends_with("dependencies");
        } else if in_dependencies {
            let key = line.split_once('=').map_or("", |(k, _)| k.trim());
            if EGUI_KEYS.contains(&key.split('.').next().unwrap_or("")) {
                return true;
            }
        }
    }
    false
}

/// Whether `paths` (those of `sources()`) hold files of `krate`: `stokesforge-X`
/// reads as `X/`, the shell (`stokesforge-app`) has no prefix.
fn has_sources(krate: &str, paths: &[String], all_crates: &[String]) -> bool {
    let short = |c: &str| c.trim_start_matches("stokesforge-").to_string();
    if krate == "stokesforge-app" {
        let prefixes: Vec<String> = all_crates
            .iter()
            .filter(|c| *c != "stokesforge-app")
            .map(|c| format!("{}/", short(c)))
            .collect();
        return paths
            .iter()
            .any(|p| !prefixes.iter().any(|prefix| p.starts_with(prefix)));
    }
    let prefix = format!("{}/", short(krate));
    paths.iter().any(|p| p.starts_with(&prefix))
}

/// The crates `(name, manifest text)` that depend on egui, are not in
/// `not_read` and have no file in `paths`.
fn uncovered(
    manifests: &[(String, String)],
    paths: &[String],
    not_read: &[(&str, &str)],
) -> Vec<String> {
    let names: Vec<String> = manifests.iter().map(|(n, _)| n.clone()).collect();
    manifests
        .iter()
        .filter(|(name, toml)| {
            depends_on_egui(toml)
                && !not_read.iter().any(|(n, _)| n == name)
                && !has_sources(name, paths, &names)
        })
        .map(|(name, _)| {
            format!(
                "{name} depends on egui but support/sources.rs does not read it: add it there, \
                 or to NOT_READ with its reason"
            )
        })
        .collect()
}

fn real_manifests() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(crates).expect("crates dir").flatten() {
        let manifest = entry.path().join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&manifest) {
            out.push((entry.file_name().to_string_lossy().into_owned(), text));
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------
// Real tree
// ---------------------------------------------------------------------------

fn report(rule: &str, violations: Vec<String>) {
    assert!(violations.is_empty(), "{rule}\n{}", violations.join("\n"));
}

#[test]
fn the_logo_is_never_embedded_nor_named_in_code() {
    let files = sources::sources();
    assert!(files.len() > 100, "too few sources read: {}", files.len());
    report(
        "the logo is read at run time from the installed icon (.claude/rules/app-ui.md, Window identity)",
        logo_violations(&files),
    );
}

#[test]
fn no_float_parse_in_production_code() {
    report(
        "a typed number goes through stokesforge_core::number_format::parse_input (.claude/rules/app-ui.md)",
        parse_violations(&sources::sources()),
    );
}

#[test]
fn a_missing_cell_is_never_erased_by_replacing_the_display_constant() {
    report(
        "empty the missing cell before conversion to text, cell_copy_text_in (.claude/rules/copy.md)",
        missing_text_violations(&sources::sources()),
    );
}

#[test]
fn every_crate_depending_on_egui_is_read_by_the_sources_list() {
    let paths: Vec<String> = sources::sources().into_iter().map(|f| f.path).collect();
    let manifests = real_manifests();
    assert!(
        manifests.len() > 20,
        "too few manifests: {}",
        manifests.len()
    );
    report(
        "egui crates not read:",
        uncovered(&manifests, &paths, NOT_READ),
    );
    for (name, reason) in NOT_READ {
        assert!(
            manifests
                .iter()
                .any(|(n, t)| n == name && depends_on_egui(t)),
            "{name} is in NOT_READ ({reason}) but no longer depends on egui: remove it"
        );
        assert!(!reason.is_empty(), "{name} in NOT_READ needs its reason");
    }
}

// ---------------------------------------------------------------------------
// Witnesses (fake in-memory sources)
// ---------------------------------------------------------------------------

fn fake(path: &str, text: &str) -> Vec<SourceFile> {
    vec![SourceFile {
        path: path.to_string(),
        text: text.to_string(),
        is_test: false,
    }]
}

#[test]
fn witness_the_logo_is_reported_but_a_comment_naming_it_is_not() {
    let planted =
        format!("const L: &[u8] = include_bytes!(\"../../../{LOGO_FOLDER}/00-final/logo.png\");\n");
    let v = logo_violations(&fake("grid/x.rs", &planted));
    assert!(
        v.iter().any(|m| m.contains("include_*! of the logo")),
        "{v:?}"
    );
    assert!(v.iter().any(|m| m.starts_with("grid/x.rs:1")), "{v:?}");
    // Built piece by piece, the argument still names the logo.
    let split = "const L: &[u8] = include_bytes!(concat!(\"../\", \"logo/a.png\"));\n";
    assert!(!logo_violations(&fake("grid/x.rs", split)).is_empty());
    // Any include_*! macro counts.
    let other = "const S: &str = include_str!(\"../../../logo/a.svg\");\nstatic D: Dir = include_dir!(\"$CARGO_MANIFEST_DIR/logo\");\n";
    assert_eq!(logo_violations(&fake("grid/x.rs", other)).len(), 2);
    // The comment of about_window.rs and an icon are fine.
    let ok = format!(
        "    /// Without a logo (build without `{LOGO_FOLDER}/`), no image is painted.\n\
         const I: &[u8] = include_bytes!(\"../assets/icons/x.svg\");\n"
    );
    assert!(logo_violations(&fake("grid/x.rs", &ok)).is_empty());
}

#[test]
fn witness_float_parse_is_reported_in_production_not_in_tests() {
    let planted = "fn f(t: &str) -> Option<f64> { t.trim().parse::<f64>().ok() }\n\
                   fn g(t: &str) { let _ = t.parse :: < f32 >(); }\n";
    let v = parse_violations(&fake("widgets/x.rs", planted));
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v[0].starts_with("widgets/x.rs:1") && v[1].starts_with("widgets/x.rs:2"));
    let in_test = "#[cfg(test)]\nmod tests {\n    fn f(t: &str) { let _ = t.parse::<f64>(); }\n}\n";
    assert!(parse_violations(&fake("widgets/x.rs", in_test)).is_empty());
    let other = "fn f(t: &str) { let _ = t.parse::<usize>(); let _ = \"parse::<f64>\"; }\n// t.parse::<f64>()\n";
    assert!(parse_violations(&fake("widgets/x.rs", other)).is_empty());
}

#[test]
fn witness_replacing_the_display_constant_is_reported_in_every_form() {
    let planted = "fn a(s: String) -> String { s.replace(MISSING_TEXT_DISPLAY, \"\") }\n\
                   fn b(s: String) -> String { s.replace(crate::state::MISSING_TEXT_DISPLAY, \"\") }\n\
                   fn c(s: String) -> String {\n    s.replace(\n        &MISSING_TEXT_DISPLAY,\n        \"\",\n    )\n}\n";
    let v = missing_text_violations(&fake("app-state/x.rs", planted));
    assert_eq!(v.len(), 3, "{v:?}");
    let fine = "fn a(s: String) -> String { s.replace(MISSING_TEXT_DISPLAY, \" \") }\n\
                fn b() -> bool { MISSING_TEXT_DISPLAY == \"\" }\n\
                fn c(s: String) -> String { s.replace('a', \"\") }\n\
                // s.replace(MISSING_TEXT_DISPLAY, \"\")\n\
                #[cfg(test)]\nmod t { fn d(s: String) -> String { s.replace(MISSING_TEXT_DISPLAY, \"\") } }\n";
    assert!(missing_text_violations(&fake("app-state/x.rs", fine)).is_empty());
}

#[test]
fn witness_every_way_to_depend_on_egui_is_seen() {
    assert!(depends_on_egui("[dependencies]\negui = \"0.36\"\n"));
    assert!(depends_on_egui("[dependencies]\negui.workspace = true\n"));
    assert!(depends_on_egui(
        "[dependencies]\neframe = { version = \"1\" }\n"
    ));
    assert!(depends_on_egui("[dependencies.egui]\nversion = \"0.36\"\n"));
    assert!(depends_on_egui(
        "[target.'cfg(unix)'.dev-dependencies.egui_extras]\nversion = \"1\"\n"
    ));
    assert!(!depends_on_egui("[package]\ndescription = \"egui backend\"\n[dependencies]\negui_plotter_x = \"1\"\n# egui = 1\n"));
    assert!(!depends_on_egui(
        "[features]\negui = []\n[dependencies.serde]\nversion = \"1\"\n"
    ));
}

#[test]
fn witness_an_egui_crate_without_sources_is_reported() {
    let manifests = vec![
        (
            "stokesforge-app".to_string(),
            "[dependencies]\neframe = \"0.36\"\n".to_string(),
        ),
        (
            "stokesforge-newui".to_string(),
            "[dependencies]\negui = \"0.36.2\"\n".to_string(),
        ),
        (
            "stokesforge-core".to_string(),
            "[dependencies]\n# egui is not here\nserde = \"1\"\n".to_string(),
        ),
        (
            "stokesforge-backend".to_string(),
            "[dependencies]\negui = \"0.36.2\"\n".to_string(),
        ),
    ];
    let paths = vec!["app.rs".to_string(), "app/menus.rs".to_string()];
    let v = uncovered(&manifests, &paths, &[("stokesforge-backend", "a backend")]);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].starts_with("stokesforge-newui"));
    let covered = vec!["newui/x.rs".to_string(), "app.rs".to_string()];
    assert!(uncovered(
        &manifests,
        &covered,
        &[("stokesforge-backend", "a backend")]
    )
    .is_empty());
    // The shell is not covered by the prefixed files of the others alone.
    let only_prefixed = vec!["newui/x.rs".to_string()];
    assert!(
        uncovered(&manifests, &only_prefixed, &[("stokesforge-backend", "b")])
            .iter()
            .any(|m| m.starts_with("stokesforge-app "))
    );
}
