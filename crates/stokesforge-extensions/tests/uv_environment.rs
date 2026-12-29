//! The uv-managed Python of an extension (#638), end to end, **with the
//! network**: uv installs a Python and the packages the extension declares.
//!
//! Skipped (with a printed message) unless `STOKESFORGE_UV` names a uv binary;
//! `scripts/python-test.sh` sets it when `scripts/uv-vendor.sh` has been run.
//! Everything uv writes goes under a temporary data folder, and `HOME` and the
//! XDG folders of this test process point at a scratch folder that must stay
//! empty. One test, one data folder: Python is downloaded once for all steps.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::host::{ColumnData, ColumnSource, Event, Job, SetupFailure, Status};
use stokesforge_extensions::message::Purpose;
use stokesforge_extensions::process::{ExtensionProcess, ProcessStarter, UvStarter};
use stokesforge_id::NodeId;

fn uv() -> Option<PathBuf> {
    let found = std::env::var_os("STOKESFORGE_UV")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file());
    if found.is_none() {
        eprintln!("SKIPPED: STOKESFORGE_UV does not name a uv binary (scripts/uv-vendor.sh)");
    }
    found
}

fn wait_while_starting(process: &dyn ExtensionProcess, limit: Duration, what: &str) -> Status {
    let deadline = Instant::now() + limit;
    loop {
        let status = process.status();
        if !matches!(status, Status::Preparing | Status::Starting) {
            return status;
        }
        assert!(Instant::now() < deadline, "still starting after {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn log_of(starter: &UvStarter, file: &Path) -> String {
    std::fs::read_to_string(starter.log_path(file).unwrap()).unwrap_or_default()
}

/// A file whose tool needs numpy and `six` (declared) and doubles a column.
const NEEDS_SIX: &str = "# /// script\n\
    # dependencies = [\"six\"]\n\
    # ///\n\
    import numpy as np\n\
    import six\n\
    from stokesforge_extension import tool\n\
    @tool\n\
    def twice(settings, a):\n    return np.asarray(a) * 2 + six.MAXSIZE * 0\n";

/// No block at all, only numpy: `dependencies = []` must still get numpy.
const EMPTY_BLOCK: &str = "# /// script\n\
    # dependencies = []\n\
    # ///\n\
    import numpy as np\n\
    from stokesforge_extension import tool\n\
    @tool\n\
    def twice(settings, a):\n    return np.asarray(a) * 2\n";

const UNKNOWN_PACKAGE: &str = "# /// script\n\
    # dependencies = [\"stokesforge-no-such-package-638\"]\n\
    # ///\n\
    from stokesforge_extension import tool\n\
    @tool\n\
    def twice(settings, a):\n    return a\n";

const TWO_BLOCKS: &str = "# /// script\n# dependencies = []\n# ///\nx = 1\n\
    # /// script\n# dependencies = []\n# ///\n";

fn list_all(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().filter_map(Result::ok) {
        found.push(entry.path());
        if entry.path().is_dir() {
            list_all(&entry.path(), found);
        }
    }
}

fn run_twice(process: &dyn ExtensionProcess) -> Vec<f64> {
    process
        .post(Job {
            tool: "twice".into(),
            settings: json!({}),
            columns: vec![ColumnData {
                slot: 0,
                source: ColumnSource::Column(NodeId::from_raw(0)),
                epoch: 1,
                version: 1,
                values: Arc::new(vec![1.0, 2.0, 3.0]),
            }],
            purpose: Purpose::Commit,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(event) = process.drain_events().into_iter().next() {
            return match event {
                Event::Finished { outputs, .. } => outputs[0].values.clone(),
                other => panic!("expected a result, got {other:?}"),
            };
        }
        assert!(Instant::now() < deadline, "no answer to the run");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_extension_runs_in_a_uv_python_with_its_declared_packages() {
    let Some(uv) = uv() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    // A test process of its own: nothing uv does may reach the real home.
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CACHE_HOME", home.join(".cache"));
    std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
    std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));

    let data = scratch.path().join("data");
    let logs = scratch.path().join("logs");
    let extension_folder = scratch.path().join("extensions");
    std::fs::create_dir_all(&extension_folder).unwrap();
    let starter = UvStarter::new(Some(uv), &data, &logs);
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

    // 1. First use: the environment is built, the declared package is there.
    let file = extension_folder.join("six_user.py");
    std::fs::write(&file, NEEDS_SIX).unwrap();
    let started = Instant::now();
    let process = starter.start(&file, Arc::clone(&wake)).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "start must return at once, not wait for uv"
    );
    assert_eq!(process.status(), Status::Preparing);
    let status = wait_while_starting(&*process, Duration::from_secs(900), "the first build");
    let log = log_of(&starter, &file);
    assert_eq!(status, Status::Ready, "log: {log}");
    assert!(log.contains("Creating script environment"), "log: {log}");
    assert_eq!(run_twice(&*process), vec![2.0, 4.0, 6.0]);
    process.stop();

    // 2. Second open of the same extension: nothing is rebuilt.
    let process = starter.start(&file, Arc::clone(&wake)).unwrap();
    let status = wait_while_starting(&*process, Duration::from_secs(120), "the second open");
    let log = log_of(&starter, &file);
    assert_eq!(status, Status::Ready, "log: {log}");
    assert!(log.contains("Using script environment"), "log: {log}");
    assert!(!log.contains("Creating script environment"), "log: {log}");
    assert!(!log.contains("Downloading"), "log: {log}");
    process.stop();

    // 3. `dependencies = []`: numpy is added anyway.
    let empty = extension_folder.join("empty_block.py");
    std::fs::write(&empty, EMPTY_BLOCK).unwrap();
    let process = starter.start(&empty, Arc::clone(&wake)).unwrap();
    let status = wait_while_starting(&*process, Duration::from_secs(600), "the numpy build");
    assert_eq!(status, Status::Ready, "log: {}", log_of(&starter, &empty));
    assert_eq!(run_twice(&*process), vec![2.0, 4.0, 6.0]);
    process.stop();

    // 4. An unknown package ends crashed, with uv's own message in the log.
    let unknown = extension_folder.join("unknown.py");
    std::fs::write(&unknown, UNKNOWN_PACKAGE).unwrap();
    let process = starter.start(&unknown, Arc::clone(&wake)).unwrap();
    let status = wait_while_starting(&*process, Duration::from_secs(300), "the failing build");
    let log = log_of(&starter, &unknown);
    assert!(
        matches!(status, Status::SetupFailed(SetupFailure::Packages(_))),
        "{status:?}\nlog: {log}"
    );
    assert!(
        log.contains("stokesforge-no-such-package-638"),
        "log: {log}"
    );
    assert!(
        process
            .post(Job {
                tool: "twice".into(),
                settings: json!({}),
                columns: vec![],
                purpose: Purpose::Preview,
            })
            .is_err(),
        "a crashed process takes no job"
    );

    // 5. A broken block never reaches uv.
    let two = extension_folder.join("two_blocks.py");
    std::fs::write(&two, TWO_BLOCKS).unwrap();
    let process = starter.start(&two, Arc::clone(&wake)).unwrap();
    let status = wait_while_starting(&*process, Duration::from_secs(60), "a broken block");
    assert!(
        matches!(status, Status::SetupFailed(SetupFailure::Packages(_))),
        "{status:?}"
    );
    assert!(
        log_of(&starter, &two).contains("two `# /// script` blocks"),
        "log: {}",
        log_of(&starter, &two)
    );

    // 6. Nothing next to the extensions, nothing in the home folder.
    let mut beside: Vec<String> = std::fs::read_dir(&extension_folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    beside.sort();
    assert_eq!(
        beside,
        [
            "empty_block.py",
            "six_user.py",
            "two_blocks.py",
            "unknown.py"
        ],
        "something was written next to the extension files"
    );
    let mut in_home = Vec::new();
    list_all(&home, &mut in_home);
    assert!(
        in_home.is_empty(),
        "something was written in HOME: {in_home:?}"
    );
    assert!(data.join("cache").is_dir() && data.join("install").is_dir());
}
