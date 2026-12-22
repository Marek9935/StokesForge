//! Integration test layout of the whole workspace (#683): every crate with
//! `autotests = false` has one `it` test binary plus a few standalone ones.
//! The rules and their witnesses live in `stokesforge_arch_guard::test_binary_errors`;
//! this guard runs them on the real tree. Layout and how to add a test:
//! `docs/tests.md` § Integration test layout.

use std::path::Path;

#[test]
fn every_integration_test_file_is_run_by_exactly_one_binary() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut errors = Vec::new();
    let mut checked = 0;
    for entry in std::fs::read_dir(&crates).expect("crates directory") {
        let dir = entry.expect("entry").path();
        if !dir.join("Cargo.toml").is_file() {
            continue;
        }
        let found = stokesforge_arch_guard::crate_test_binary_errors(&dir);
        if std::fs::read_to_string(dir.join("Cargo.toml"))
            .expect("manifest")
            .contains("autotests = false")
        {
            checked += 1;
        }
        let name = dir
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        errors.extend(found.into_iter().map(|e| format!("{name}: {e}")));
    }
    assert!(
        errors.is_empty(),
        "test layout errors:\n{}",
        errors.join("\n")
    );
    assert!(
        checked >= 1 || !errors.is_empty(),
        "no crate with autotests = false found"
    );
}
