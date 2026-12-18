//! The real path of an extension (#638): `DefaultStarter` finds the vendored uv
//! by itself (no `STOKESFORGE_UV`), installs a Python and the base packages
//! under a scratch data folder, and the child says hello.
//!
//! Needs the network and `vendor/uv/uv` (`scripts/uv-vendor.sh`), so it is
//! `#[ignore]`d: `cargo test -p stokesforge-app-state --test
//! extension_default_starter -- --ignored --nocapture`.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_app_state::extensions::DefaultStarter;
use stokesforge_extensions::host::Status;
use stokesforge_extensions::process::ProcessStarter;

#[test]
#[ignore = "needs the network and the vendored uv"]
fn the_default_starter_runs_an_example_extension_without_any_setting() {
    // The scratch profile: logs and the Python folder go under it. Nothing
    // else is set: uv must be found by the starter alone.
    let scratch = tempfile::tempdir().unwrap();
    std::env::remove_var("STOKESFORGE_UV");
    std::env::set_var("STOKESFORGE_CONFIG_DIR", scratch.path());
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../stokesforge-app/tests/fixtures/extensions/normalize.py");
    let process = DefaultStarter.start(&file, Arc::new(|| {})).unwrap();
    assert_eq!(process.status(), Status::Preparing);
    let started = Instant::now();
    let deadline = started + Duration::from_secs(900);
    while matches!(process.status(), Status::Preparing | Status::Starting) {
        assert!(Instant::now() < deadline, "still starting");
        std::thread::sleep(Duration::from_millis(50));
    }
    let log = std::fs::read_to_string(DefaultStarter.log_path(&file).unwrap()).unwrap_or_default();
    assert_eq!(process.status(), Status::Ready, "log: {log}");
    println!(
        "ready after {:?}; tools {:?}\n{log}",
        started.elapsed(),
        process.tools()
    );
    assert!(!process.tools().is_empty());
    process.stop();
}
