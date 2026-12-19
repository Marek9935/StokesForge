//! Line endings of the repository (#647).
//!
//! A Windows checkout with `core.autocrlf=true` turned every text file into CRLF
//! and broke the tests that read repository files. `.gitattributes` now starts
//! with `* text=auto eol=lf`: every checkout is LF on every platform. The files
//! stored with CRLF on purpose (instrument fixtures, vendored notices, NIST
//! files) are listed there with `-text`. This guard keeps both true.
//!
//! The checks are pure functions over a text; the witnesses prove that they ring.

use std::path::{Path, PathBuf};
use std::process::Command;

const RULE: &str = "* text=auto eol=lf";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Errors of the first rule of a `.gitattributes` text.
fn first_rule_errors(attributes: &str) -> Vec<String> {
    let first = attributes
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    if first == Some(RULE) {
        Vec::new()
    } else {
        vec![format!(
            ".gitattributes must start (after comments) with `{RULE}`, found {first:?}"
        )]
    }
}

/// Errors of a `git ls-files --eol -z` listing: records `i/<x> w/<y> attr/<attrs>\t<path>`.
fn crlf_errors(listing: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for record in listing.split('\0').filter(|r| !r.is_empty()) {
        let Some((info, path)) = record.split_once('\t') else {
            continue;
        };
        let mut parts = info.split_whitespace();
        let index = parts.next().unwrap_or("");
        let attrs: Vec<&str> = parts.filter(|p| p.starts_with("attr/")).collect();
        let crlf = index == "i/crlf" || index == "i/mixed";
        if crlf && !attrs.iter().any(|a| a.contains("-text")) {
            errors.push(format!(
                "{path}: stored with CRLF; add a `-text` pattern to .gitattributes or store it LF"
            ));
        }
    }
    errors
}

#[test]
fn the_checkout_is_lf_on_every_platform() {
    let text = std::fs::read_to_string(root().join(".gitattributes")).expect(".gitattributes");
    let errors = first_rule_errors(&text);
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn no_text_file_is_stored_with_crlf() {
    let root = root();
    if !root.join(".git").exists() {
        println!("SKIPPED: not a git checkout");
        return;
    }
    let out = Command::new("git")
        .args(["ls-files", "--eol", "-z"])
        .current_dir(&root)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let errors = crlf_errors(&String::from_utf8_lossy(&out.stdout));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn witness_first_rule_rings() {
    assert!(first_rule_errors("# c\n\n* text=auto eol=lf\nvendor/** -text\n").is_empty());
    assert_eq!(
        first_rule_errors("*.stf binary\n* text=auto eol=lf\n").len(),
        1
    );
    assert_eq!(first_rule_errors("# only a comment\n").len(), 1);
    assert_eq!(first_rule_errors("* text=auto\n").len(), 1);
}

#[test]
fn witness_crlf_listing_rings() {
    let bad = "i/crlf  w/crlf  attr/text eol=lf       \ta/bad.txt\0";
    let mixed = "i/mixed w/mixed attr/                   \ta/mixed.txt\0";
    let kept = "i/crlf  w/crlf  attr/-text              \ttest/import/a.csv\0";
    let lf = "i/lf    w/lf    attr/text eol=lf        \tb.rs\0";
    let none = "i/none  w/none  attr/-text              \timg.png\0";
    assert_eq!(
        crlf_errors(&format!("{lf}{kept}{none}")),
        Vec::<String>::new()
    );
    let errors = crlf_errors(&format!("{lf}{bad}{kept}{mixed}"));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].starts_with("a/bad.txt"));
    assert!(errors[1].starts_with("a/mixed.txt"));
}
