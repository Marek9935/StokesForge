//! The base set works with **no network** (#641): the default environment is
//! built from the python-dist folder alone (the Python archive through a
//! `file://` mirror, the wheels through `--find-links`).
//!
//! Needs `STOKESFORGE_UV` and `STOKESFORGE_PYTHON_DIST` (`scripts/python-env.sh`
//! sets both); skipped with a message without them, a failure with
//! `STOKESFORGE_REQUIRE_PYTHON=1`. The network is cut by pointing every proxy
//! variable of this test process at a closed port: any request fails at once,
//! so a green result proves nothing was downloaded. One test: the data folder
//! (and the Python installed in it) is shared by the steps.

use std::path::{Path, PathBuf};
use std::process::Command;

use stokesforge_extensions::environment::{Cancel, UvEnvironment};

fn variable_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.exists())
}

fn log_of(log: &Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default()
}

fn imports(python: &Path, log: &Path) -> String {
    let out = Command::new(python)
        .args([
            "-I",
            "-c",
            "import sys, numpy, scipy; print(sys.version_info[:3], numpy.__version__, scipy.__version__)",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\nlog: {}",
        String::from_utf8_lossy(&out.stderr),
        log_of(log)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn the_default_environment_is_built_offline_from_the_shipped_base_set() {
    let (Some(uv), Some(dist)) = (
        variable_path("STOKESFORGE_UV"),
        variable_path("STOKESFORGE_PYTHON_DIST"),
    ) else {
        assert!(
            std::env::var_os("STOKESFORGE_REQUIRE_PYTHON").is_none_or(|value| value != "1"),
            "STOKESFORGE_REQUIRE_PYTHON=1 forbids skipping (source scripts/python-env.sh)"
        );
        eprintln!("SKIPPED: STOKESFORGE_UV or STOKESFORGE_PYTHON_DIST is not set");
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    // No network at all, and nothing of uv in the real home folder.
    let dead = "http://127.0.0.1:9";
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        std::env::set_var(name, dead);
    }
    std::env::remove_var("NO_PROXY");
    std::env::remove_var("no_proxy");
    let home = scratch.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CACHE_HOME", home.join(".cache"));
    std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
    std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));

    // 1. With the base set: ready, numpy and scipy import, the shipped versions.
    let log = scratch.path().join("default.log");
    let environment =
        UvEnvironment::new(&uv, scratch.path().join("data")).with_python_dist(Some(dist.clone()));
    let python = environment
        .prepare_default(&log)
        .unwrap_or_else(|err| panic!("{err}\nlog: {}", log_of(&log)));
    let shipped = std::fs::read_to_string(dist.join("python-version")).unwrap();
    let shipped = shipped.trim();
    let printed = imports(&python, &log);
    let numbered: Vec<&str> = shipped.split('.').collect();
    assert!(
        printed.starts_with(&format!(
            "({}, {}, {})",
            numbered[0], numbered[1], numbered[2]
        )),
        "{printed} is not the shipped Python {shipped}"
    );
    assert!(
        !log_of(&log).contains("using the network"),
        "log: {}",
        log_of(&log)
    );

    // The default pins the shipped numpy and scipy: an unpinned default would
    // resolve any newer cached version.
    assert!(
        printed.ends_with("2.5.3 1.18.1"),
        "{printed} is not the shipped numpy and scipy"
    );

    // A block-less extension shares that very environment (pinned, offline):
    // the unpinned default could pick another managed Python and the network.
    let plain = scratch.path().join("plain.py");
    std::fs::write(&plain, "import numpy\n").unwrap();
    let log_plain = scratch.path().join("plain.log");
    let plain_python = environment
        .prepare(&plain, &log_plain)
        .unwrap_or_else(|err| panic!("{err}\nlog: {}", log_of(&log_plain)));
    assert_eq!(plain_python, python);
    assert!(!log_of(&log_plain).contains("using the network"));

    // 2. Witness: the same folder without its wheels (what dropping
    //    `--find-links` amounts to) cannot build the environment, and the
    //    network fallback, cut, fails too.
    let no_wheels = scratch.path().join("no-wheels");
    std::fs::create_dir_all(no_wheels.join("wheels")).unwrap();
    std::fs::write(no_wheels.join("python-version"), shipped).unwrap();
    copy_dir(&dist.join("python"), &no_wheels.join("python"));
    let log = scratch.path().join("no-wheels.log");
    let failing = UvEnvironment::new(&uv, scratch.path().join("data-no-wheels"))
        .with_python_dist(Some(no_wheels));
    assert!(failing.prepare_default(&log).is_err());
    assert!(
        log_of(&log).contains("using the network"),
        "log: {}",
        log_of(&log)
    );

    // 3. A block the base set cannot satisfy goes to the network, which fails
    //    here: the attempt is made (log) and the error is uv's.
    let extension = scratch.path().join("needs_six.py");
    std::fs::write(
        &extension,
        "# /// script\n# dependencies = [\"six\"]\n# ///\nimport six\n",
    )
    .unwrap();
    let log = scratch.path().join("six.log");
    assert!(environment.prepare(&extension, &log).is_err());
    assert!(
        log_of(&log).contains("using the network"),
        "log: {}",
        log_of(&log)
    );

    // 4. A block the base set satisfies is built offline too.
    let extension = scratch.path().join("numpy_only.py");
    std::fs::write(
        &extension,
        "# /// script\n# dependencies = [\"numpy>=2\"]\n# ///\nimport numpy\n",
    )
    .unwrap();
    let log = scratch.path().join("numpy.log");
    let python = environment
        .prepare_cancellable(&extension, &log, &Cancel::never())
        .unwrap_or_else(|err| panic!("{err}\nlog: {}", log_of(&log)));
    let numpy = Command::new(&python)
        .args(["-I", "-c", "import numpy; print(numpy.__version__)"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&numpy.stdout).trim(), "2.5.3");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
