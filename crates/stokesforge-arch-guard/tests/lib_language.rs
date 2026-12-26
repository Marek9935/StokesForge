//! No unit (lib) test switches the process-wide interface language (#729): the
//! lib tests of a crate share one process, so a switch to French is seen by every
//! other lib test that reads translated text. The rules and their witnesses live in
//! `stokesforge_arch_guard::lib_language_switch_errors`; this guard runs them on the
//! real `crates/*/src/`. A test that needs another language goes to a `tests/` binary
//! of its own (`stokesforge-app-state/tests/language.rs`) or a child process.

use std::path::Path;

#[test]
fn no_lib_test_switches_the_process_language() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let errors = stokesforge_arch_guard::workspace_lib_language_errors(&workspace);
    assert!(
        errors.is_empty(),
        "lib tests switching the language:\n{}",
        errors.join("\n")
    );
}
