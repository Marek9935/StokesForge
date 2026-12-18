//! The interpreter of the script batteries `b7` and `b9` (#639): scripts run in
//! the Python process of `stokesforge-script`, not in the test process.
//!
//! `STOKESFORGE_SCRIPT_PYTHON` names a Python with numpy and scipy. Without one
//! the tests print `SKIPPED` and pass, so a plain `cargo test --workspace` stays
//! green on a machine with no interpreter, unless `STOKESFORGE_REQUIRE_PYTHON=1`
//! (CI, `scripts/test-all.sh`): then a missing interpreter is a failure.
#![allow(dead_code)]

use std::path::PathBuf;

use stokesforge_script::host::ScriptPython;

/// The interpreter of the tests, or `None` (the test is then skipped).
pub fn interpreter() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_SCRIPT_PYTHON")
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    if found.is_none() {
        assert!(
            std::env::var_os("STOKESFORGE_REQUIRE_PYTHON").is_none_or(|value| value != "1"),
            "no interpreter, and STOKESFORGE_REQUIRE_PYTHON=1 forbids skipping \
             (set STOKESFORGE_SCRIPT_PYTHON)"
        );
        eprintln!("SKIPPED: no interpreter (set STOKESFORGE_SCRIPT_PYTHON)");
    }
    found
}

/// Returns from the test when there is no interpreter, then holds [`serial`] until
/// the end of the test.
macro_rules! skip_without_python {
    () => {
        if $crate::script_bench::interpreter().is_none() {
            return;
        }
        let _serial = $crate::script_bench::serial();
    };
}

/// One test of the battery at a time. The tests share one session, hence one
/// history: `pyst.undo()` and `Session::undo` undo the *last* command, whoever
/// ran it, and the engine now answers through a process, so the window in which a
/// neighbour's command slips in between a test's write and its undo is wide.
pub fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A launch description on a private runtime folder. The folder is leaked on
/// purpose: the engine of a battery lives as long as the test process.
pub fn launch() -> ScriptPython {
    let python = interpreter().expect("an interpreter (see `interpreter`)");
    let dir = std::env::temp_dir().join(format!("stokesforge-robustness-{}", std::process::id()));
    ScriptPython::new(python, dir.join("runtime"), dir.join("log.txt"))
}
