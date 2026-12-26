//! `docs/tests.md` § "Guards not to break" names tests, constants and functions.
//! A rename in the code left stale names there, found (or lost) only at a merge
//! (#734). This guard reads that section only and checks two things: every
//! long or SCREAMING_CASE backticked identifier still exists as a word in
//! `crates/`, `scripts/`, `.github/` or `python/`; and the layout stays
//! one clause per line (no table, no line over 300 characters, no
//! continuation line that renders as a block).
//!
//! It does not see a stale description whose names still exist, nor a name
//! shorter than 12 characters without capitals, nor the contents of lists.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_LINE: usize = 300;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The section as `(line number in the file, line)` pairs: from `## Guards not
/// to break` to the next `##` or `###` heading (not `####`, not `#702`).
fn section(doc: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut inside = false;
    for (i, line) in doc.lines().enumerate() {
        if inside && is_end(line) {
            break;
        }
        if line == "## Guards not to break" {
            inside = true;
        }
        if inside {
            out.push((i + 1, line));
        }
    }
    out
}

fn is_end(line: &str) -> bool {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    (2..=3).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ')
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Every identifier of `text`, as whole words.
fn words(text: &str, into: &mut HashSet<String>) {
    let mut start = None;
    for (i, b) in text.bytes().chain(std::iter::once(b' ')).enumerate() {
        match (is_ident_byte(b), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                into.insert(text[s..i].to_string());
                start = None;
            }
            _ => {}
        }
    }
}

/// The names to check in a line: backticked, `_` inside, and SCREAMING_CASE or
/// 12+ characters. One trailing `(` or `()` is dropped.
fn checked_names(line: &str) -> Vec<&str> {
    line.split('`')
        .skip(1)
        .step_by(2)
        .map(|s| {
            s.strip_suffix("()")
                .or_else(|| s.strip_suffix('('))
                .unwrap_or(s)
        })
        .filter(|s| {
            let plain = s.bytes().next().is_some_and(|b| !b.is_ascii_digit())
                && s.bytes().all(is_ident_byte);
            let screaming = s
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
            plain && s.contains('_') && (screaming || s.len() >= 12)
        })
        .collect()
}

fn name_errors(section: &[(usize, &str)], known: &HashSet<String>) -> Vec<String> {
    let mut errors = Vec::new();
    for (n, line) in section {
        for name in checked_names(line) {
            if !known.contains(name) {
                errors.push(format!(
                    "docs/tests.md:{n}: `{name}` appears nowhere in crates/, scripts/, .github/ or python/; \
                     rename it to the current test or remove it"
                ));
            }
        }
    }
    errors
}

fn layout_errors(section: &[(usize, &str)]) -> Vec<String> {
    let mut errors = Vec::new();
    for (n, line) in section {
        if line.starts_with('|') {
            errors.push(format!(
                "docs/tests.md:{n}: table line; write a list entry with one clause per line"
            ));
        }
        if line.chars().count() > MAX_LINE {
            errors.push(format!(
                "docs/tests.md:{n}: line over {MAX_LINE} characters; break the line after a clause"
            ));
        }
        if line.starts_with("  ") && starts_a_block(line.trim()) {
            errors.push(format!(
                "docs/tests.md:{n}: continuation line starting like a list, heading or block; \
                 reword it so it does not start with `{}`",
                line.trim().chars().take(3).collect::<String>()
            ));
        }
    }
    errors
}

/// Sort key of an entry line: its first backticked span, lowercased, `/` as
/// `\0` so that `crate/x` sorts before `crate-other/y`; a bare crate name gets
/// a `\0` too. Tiebreak: the whole line.
fn entry_key(line: &str) -> (String, String) {
    let span = line.split('`').nth(1).unwrap_or(line);
    let mut k = span.to_lowercase().replace('/', "\0");
    if !span.contains('/') {
        k.push('\0');
    }
    (k, line.to_lowercase().replace('/', "\0"))
}

fn order_errors(section: &[(usize, &str)]) -> Vec<String> {
    let entries: Vec<(usize, &str)> = section
        .iter()
        .copied()
        .filter(|(_, l)| l.starts_with("- "))
        .collect();
    entries
        .windows(2)
        .filter(|w| entry_key(w[0].1) > entry_key(w[1].1))
        .map(|w| {
            format!(
                "docs/tests.md:{}: entry out of order, it sorts before the entry of line {}; \
                 move it up (entries are sorted by the first path of their first line)",
                w[1].0, w[0].0
            )
        })
        .collect()
}

fn starts_a_block(t: &str) -> bool {
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "));
    numbered
        || ["- ", "* ", "+ ", "#", ">", "|", "```", "<", "---", "==="]
            .iter()
            .any(|p| t.starts_with(p))
}

/// Words of the UTF-8 files of a `git ls-files -z` listing (paths relative to
/// `root`); an untracked file is not in the listing, so it hides nothing.
fn word_set(root: &Path, listing: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for rel in listing.split('\0').filter(|r| !r.is_empty()) {
        if let Ok(text) = fs::read_to_string(root.join(rel)) {
            words(&text, &mut set);
        }
    }
    set
}

fn tracked_listing(root: &Path) -> String {
    let out = std::process::Command::new("git")
        .args([
            "ls-files", "-z", "--", "crates", "scripts", ".github", "python",
        ])
        .current_dir(root)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn real_doc() -> String {
    let path = root().join("docs/tests.md");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

#[test]
fn the_names_of_the_guards_section_exist_in_the_code() {
    let doc = real_doc();
    let sec = section(&doc);
    assert!(sec.len() > 10, "section `## Guards not to break` not found");
    let listing = tracked_listing(&root());
    assert!(
        listing.len() > 1000,
        "no tracked file listed by git ls-files"
    );
    let known = word_set(&root(), &listing);
    let errors = name_errors(&sec, &known);
    assert!(errors.is_empty(), "stale names:\n{}", errors.join("\n"));
}

#[test]
fn the_guards_section_keeps_its_layout() {
    let doc = real_doc();
    let sec = section(&doc);
    assert!(sec.len() > 10, "section `## Guards not to break` not found");
    let mut errors = layout_errors(&sec);
    errors.extend(order_errors(&sec));
    assert!(errors.is_empty(), "layout:\n{}", errors.join("\n"));
}

fn lines(text: &str) -> Vec<(usize, &str)> {
    text.lines().enumerate().map(|(i, l)| (i + 1, l)).collect()
}

#[test]
fn name_check_witness() {
    let mut known = HashSet::new();
    words("fn present_function_name() { MY_CONST }", &mut known);
    let doc = "- `no_such_function_anywhere`:\n  `present_function_name` `MY_CONST()` `a/b_c_d_e_f.rs` `ab_c`";
    let errors = name_errors(&lines(doc), &known);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("tests.md:1") && errors[0].contains("no_such_function_anywhere"));
    assert!(errors[0].contains("rename it"));
    let doc = "- `MY_CONST()` `MISSING_CONST(`";
    let errors = name_errors(&lines(doc), &known);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("`MISSING_CONST`"));
}

#[test]
fn layout_check_witness() {
    let ok = format!("- `x`:\n  {}", "a".repeat(MAX_LINE - 2));
    assert!(layout_errors(&lines(&ok)).is_empty());
    let long = format!("- `x`:\n  {}", "a".repeat(MAX_LINE - 1));
    assert_eq!(layout_errors(&lines(&long)).len(), 1);
    let table = "- `x`:\n| a | b |";
    assert_eq!(layout_errors(&lines(table)).len(), 1);
    for bad in [
        "  #702 was",
        "  - item",
        "  2. item",
        "  > quote",
        "  ```",
        "  <b>",
    ] {
        let doc = format!("- `x`:\n{bad}");
        let errors = layout_errors(&lines(&doc));
        assert_eq!(errors.len(), 1, "{bad}: {errors:?}");
        assert!(errors[0].contains("tests.md:2"));
    }
    assert!(layout_errors(&lines("- `x`:\n  fine #702 here")).is_empty());
}

#[test]
fn section_bounds_witness() {
    let doc = "## Before\nx\n## Guards not to break\na\n#### deep\n#702 text\nb\n### Next\nc\n";
    let sec: Vec<&str> = section(doc).iter().map(|(_, l)| *l).collect();
    assert_eq!(
        sec,
        ["## Guards not to break", "a", "#### deep", "#702 text", "b"]
    );
    assert_eq!(section(doc)[0].0, 3);
}

#[test]
fn word_set_witness() {
    let dir = std::env::temp_dir().join(format!("guard_doc_names_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("crates/a")).unwrap();
    fs::write(dir.join("crates/a/lib.rs"), "fn tracked_name_here() {}").unwrap();
    fs::write(
        dir.join("crates/a/scratch.rs"),
        "fn untracked_name_here() {}",
    )
    .unwrap();
    fs::write(dir.join("crates/a/bin.dat"), [0xff, 0xfe, 0x00]).unwrap();
    let set = word_set(
        &dir,
        "crates/a/lib.rs\0crates/a/bin.dat\0crates/a/gone.rs\0",
    );
    let _ = fs::remove_dir_all(&dir);
    assert!(set.contains("tracked_name_here"));
    assert!(!set.contains("untracked_name_here"));
}

#[test]
fn order_check_witness() {
    let out_of_order = "- `stokesforge-b/x.rs`:\n  clause\n- `stokesforge-a/y.rs`:";
    let errors = order_errors(&lines(out_of_order));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("tests.md:3") && errors[0].contains("line 1"));
    let crates_together =
        "- `stokesforge-app` bare:\n- `stokesforge-app/x.rs`:\n- `stokesforge-app-state/y.rs`:";
    assert!(order_errors(&lines(crates_together)).is_empty());
    let render = "- `stokesforge-render/src/a.rs`:\n- `stokesforge-render-egui/b.rs`:";
    assert!(order_errors(&lines(render)).is_empty());
}
