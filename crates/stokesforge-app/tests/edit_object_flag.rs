//! `stokesforge-app --edit-object <file>` (#577): the mode skips the startup
//! plan, so it writes no `demo.stf` and no first-run marker, and an object that
//! cannot be read ends with code 11.
#![cfg(target_os = "linux")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Runs the application with `args`, with no display (so that the window of
/// the message cannot open on a real screen), and waits for it.
fn run(args: &[&std::ffi::OsStr], config: &std::path::Path) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_stokesforge-app"))
        .args(args)
        .env("STOKESFORGE_CONFIG_DIR", config)
        .env("XDG_CONFIG_HOME", config)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            panic!("the application did not exit (a window opened?)");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
    (status.code(), stderr)
}

#[test]
fn an_unreadable_object_ends_with_code_11_and_writes_nothing() {
    let config = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let broken = work.path().join("object.bin");
    std::fs::write(&broken, b"this is not a StokesForge object").unwrap();
    let missing = work.path().join("absent.bin");
    for file in [&broken, &missing] {
        // The two flags in either order.
        for args in [
            vec![
                "--edit-object".as_ref(),
                file.as_os_str(),
                "--document".as_ref(),
                "Slides.odp".as_ref(),
            ],
            vec![
                "--document".as_ref(),
                "Slides.odp".as_ref(),
                "--edit-object".as_ref(),
                file.as_os_str(),
            ],
        ] {
            let (code, stderr) = run(&args, config.path());
            assert_eq!(code, Some(11), "{file:?}: {stderr}");
            assert_eq!(
                std::fs::read_dir(config.path()).unwrap().count(),
                0,
                "no demo.stf, no first-run marker"
            );
        }
    }
}
