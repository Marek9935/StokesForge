//! The interpreter of the script tests of the application state (#639).
//!
//! The console and the script files run in an out-of-process Python. The tests
//! use a fixed interpreter, `STOKESFORGE_SCRIPT_PYTHON` (an absolute path, one
//! with numpy and scipy), in place of uv's environment: no network, no
//! download. Its runtime files and logs go under a scratch profile
//! (`STOKESFORGE_CONFIG_DIR`), never the user's.
//!
//! Without the variable a test prints `SKIPPED` and passes, unless
//! `STOKESFORGE_REQUIRE_PYTHON=1` (CI, `scripts/test-all.sh`): then it fails.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

static PROFILE: OnceLock<tempfile::TempDir> = OnceLock::new();

/// Points the profile at a scratch folder and returns the interpreter, or
/// `None` (the test returns) when there is none.
pub fn python() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_SCRIPT_PYTHON")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file());
    if found.is_none() {
        assert!(
            std::env::var_os("STOKESFORGE_REQUIRE_PYTHON").is_none_or(|value| value != "1"),
            "no interpreter, and STOKESFORGE_REQUIRE_PYTHON=1 forbids skipping \
             (set STOKESFORGE_SCRIPT_PYTHON to an absolute path)"
        );
        eprintln!("SKIPPED: no interpreter (set STOKESFORGE_SCRIPT_PYTHON)");
        return None;
    }
    PROFILE.get_or_init(|| {
        let dir = tempfile::tempdir().expect("scratch profile");
        std::env::set_var("STOKESFORGE_CONFIG_DIR", dir.path());
        dir
    });
    found
}
