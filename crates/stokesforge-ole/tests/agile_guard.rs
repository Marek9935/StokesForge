//! Every `#[implement(...)]` of this crate (library, binary, examples) must say
//! `Agile = false`.
//!
//! Measured on Windows (#579): an agile COM object (the default of
//! `#[implement]`: it adds `IAgileObject` and a free-threaded marshaler) gets
//! its calls on a pool thread, the edit session then lives on the wrong thread
//! and the window of the document freezes. Wine does NOT show it, so no test on
//! Wine can protect this; only this reading of the sources does.

use std::fs;
use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The attributes `#[implement(...)]` of a source text, parentheses balanced.
/// Comment lines are dropped first: a doc comment that quotes the attribute
/// must not swallow the real ones that follow it.
fn implement_attributes(source: &str) -> Vec<String> {
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut found = Vec::new();
    let mut rest = code.as_str();
    while let Some(at) = rest.find("#[implement(") {
        let body = &rest[at + "#[implement(".len()..];
        let mut depth = 1;
        let mut end = body.len();
        for (i, c) in body.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        found.push(body[..end].to_string());
        rest = &body[end..];
    }
    found
}

fn is_agile_false(attribute: &str) -> bool {
    let flat: String = attribute.split_whitespace().collect();
    flat.contains("Agile=false")
}

#[test]
fn every_implement_says_agile_false() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["src", "examples"] {
        rust_files(&root.join(dir), &mut files);
    }
    let mut count = 0;
    let mut bad = Vec::new();
    for file in &files {
        if file.file_name().is_some_and(|n| n == "agile_guard.rs") {
            continue;
        }
        let text = fs::read_to_string(file).unwrap();
        for attribute in implement_attributes(&text) {
            count += 1;
            if !is_agile_false(&attribute) {
                bad.push(format!("{}: #[implement({attribute})]", file.display()));
            }
        }
    }
    assert!(
        count >= 2,
        "the guard found {count} #[implement] in the sources: it reads the wrong place"
    );
    assert!(
        bad.is_empty(),
        "COM objects that are agile (calls on a pool thread, frozen window): {bad:#?}"
    );
}

#[test]
fn the_reader_tells_agile_false_from_the_rest() {
    let sources = "
        // A comment that quotes #[implement( without closing it.
        #[implement(IOleObject, IDataObject, Agile = false)]
        struct A;
        #[implement(IClassFactory)]
        struct B;
        #[implement(IUnknown, Agile = true)]
        struct C;
        #[implement(
            IOleClientSite,
            Agile = false,
        )]
        struct D;
    ";
    let found: Vec<bool> = implement_attributes(sources)
        .iter()
        .map(|a| is_agile_false(a))
        .collect();
    assert_eq!(found, [true, false, false, true]);
}
