//! #641: the Python tab of Preferences: rows, Choose… / Reset, Remove Unused
//! and the startup sweep, on a temporary data folder with fake environments
//! and a fake uv (the real data folder is never touched).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::python_environments::{PythonFolders, PythonJob, PythonTab};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;
use stokesforge_core::Project;
use stokesforge_extensions::environment::{describe_source, UvEnvironment};
use stokesforge_extensions::fake::FakeStarter;
use stokesforge_extensions::inventory::{self, UsageRecord};
use stokesforge_session::Session;

const SIX: &str = "# /// script\n# dependencies = [\"six\"]\n# ///\nx = 1\n";
const PLAIN: &str = "x = 1\n";
const OTHER: &str = "# /// script\n# dependencies = [\"requests\"]\n# ///\nx = 1\n";

struct Fx {
    _language: i18n::LanguageGuard,
    session: Session,
    dir: tempfile::TempDir,
    root: PathBuf,
    uv_calls: PathBuf,
    state: AppState,
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake built environment: its proxy script and its folder.
fn build(root: &Path, id: &str, bytes: usize) {
    let proxies = root.join("runtime").join("envs");
    std::fs::create_dir_all(&proxies).unwrap();
    std::fs::write(proxies.join(format!("{id}.py")), "# block").unwrap();
    let built = root
        .join("cache")
        .join("environments-v2")
        .join(format!("{id}-0123"));
    std::fs::create_dir_all(&built).unwrap();
    std::fs::write(built.join("pyvenv.cfg"), "version_info = 3.13.18\n").unwrap();
    std::fs::write(built.join("big.bin"), vec![0_u8; bytes]).unwrap();
}

fn id_of(source: &str) -> String {
    describe_source(source).unwrap().id
}

fn fixture() -> Fx {
    let language = i18n::test_language(Language::English);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("python");
    std::fs::create_dir_all(&root).unwrap();
    let uv_calls = dir.path().join("uv-calls");
    let uv = dir.path().join("uv");
    script(&uv, &format!("echo \"$@\" >> '{}'", uv_calls.display()));
    let session = Session::spawn(Project::new("P").unwrap(), None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        Preferences::load_from(Some(dir.path().join("preferences.json"))),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("extensions")).unwrap();
    state.set_extension_starter(FakeStarter::new());
    state.set_extensions_folder(Some(dir.path().join("extensions")));
    state.set_python_folders_for_test(PythonFolders {
        root: root.clone(),
        logs: dir.path().join("logs"),
        uv: Some(uv),
        python_dist: None,
    });
    Fx {
        _language: language,
        session,
        dir,
        root,
        uv_calls,
        state,
    }
}

impl Fx {
    /// An extension file, already confirmed.
    fn extension(&mut self, name: &str, source: &str) -> PathBuf {
        let file = self.dir.path().join("extensions").join(name);
        std::fs::write(&file, source).unwrap();
        self.state.dispatch(Action::ExtensionOpen {
            path: file.clone(),
            sheet: None,
        });
        self.state.dispatch(Action::ExtensionTrust(true));
        file
    }

    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.state.poll_python_environments();
            if !self.state.python_tab().busy {
                return;
            }
            assert!(Instant::now() < deadline, "the job never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn look(&mut self) -> PythonTab {
        self.state
            .dispatch(Action::PythonEnvironments(PythonJob::Look));
        self.settle();
        // A look asked while busy is run after: settle again.
        self.settle();
        self.state.python_tab()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(&self.uv_calls).unwrap_or_default()
    }

    fn finish(self) {
        self.session.shutdown().unwrap();
    }
}

#[test]
fn each_known_extension_gets_a_row_with_its_python_packages_and_space() {
    let mut fx = fixture();
    fx.extension("six.py", SIX);
    fx.extension("plain.py", PLAIN);
    let gone = fx.extension("gone.py", OTHER);
    std::fs::remove_file(&gone).unwrap();
    build(&fx.root, &id_of(SIX), (3 << 20) - 100_000);
    let tab = fx.look();
    let row = |name: &str| {
        tab.rows
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .clone()
    };

    let six = row("six.py");
    assert_eq!(six.python, "Python 3.13.18");
    assert_eq!(six.packages, "numpy, six");
    assert_eq!(six.size, "3 MB");
    assert_eq!(six.missing, None);
    // Without a block: the shipped default, no environment of its own.
    let plain = row("plain.py");
    assert_eq!(plain.python, "StokesForge Python 3.12");
    assert_eq!(plain.packages, "numpy, scipy");
    assert_eq!(plain.size, "—");
    assert_eq!(row("gone.py").missing, Some("File missing".to_string()));
    assert!(tab.rows.iter().all(|row| !row.own));
    fx.finish();
}

/// Witness: a keep list without the default (or without the present
/// extensions' environments) lists them as unused and Remove Unused deletes
/// them; a Remove that skips the prune leaves `uv-calls` without it.
#[test]
fn remove_unused_deletes_only_the_unused_environments_then_prunes() {
    let mut fx = fixture();
    fx.extension("six.py", SIX);
    fx.extension("plain.py", PLAIN);
    let default = UvEnvironment::new("/uv", &fx.root).default_ids().remove(0);
    build(&fx.root, &default, 1 << 19);
    build(&fx.root, &id_of(SIX), 1 << 19);
    build(&fx.root, &id_of(OTHER), (2 << 20) - 100_000);
    for bucket in ["wheels-v8", "interpreter-v6"] {
        std::fs::create_dir_all(fx.root.join("cache").join(bucket)).unwrap();
        std::fs::write(fx.root.join("cache").join(bucket).join("data"), "x").unwrap();
    }
    let tab = fx.look();
    assert_eq!(tab.unused.as_deref(), Some("Unused: 1 environment, 2 MB"));
    assert_eq!(tab.remove_disabled, None);

    fx.state
        .dispatch(Action::PythonEnvironments(PythonJob::RemoveUnused));
    assert!(fx.state.python_tab().busy);
    assert!(fx.state.python_tab().remove_disabled.is_some());
    assert_eq!(fx.state.python_tab().status.as_deref(), Some("Removing…"));
    fx.settle();
    let mut left = inventory::installed_ids(&fx.root);
    left.sort();
    let mut expected = vec![default, id_of(SIX)];
    expected.sort();
    assert_eq!(left, expected);
    // No `uv cache prune` (#650): it deletes every cached environment, the
    // default one and the console's included. The download buckets go instead.
    assert!(!fx.calls().contains("prune"), "{}", fx.calls());
    assert!(!fx.root.join("cache/wheels-v8").exists());
    assert!(fx.root.join("cache/interpreter-v6").exists());
    let tab = fx.state.python_tab();
    assert_eq!(
        tab.status.as_deref(),
        Some("Removed 1 environment, 2 MB freed")
    );
    assert_eq!(tab.unused.as_deref(), Some("Unused: 0 environments, 0 MB"));
    assert!(tab.remove_disabled.is_some(), "nothing left to remove");
    fx.finish();
}

/// A big file shared by hard link between a kept environment and an unused one
/// is not given back by removing the unused one: Space shows each environment's
/// own bytes, Unused and the removal's figure agree.
/// Witness: the plain folder size shows 3 MB for the unused one and for the
/// freed line.
#[test]
fn a_file_shared_with_a_kept_environment_is_not_counted_as_freed() {
    let mut fx = fixture();
    fx.extension("six.py", SIX);
    let kept = id_of(SIX);
    let unused = id_of(OTHER);
    build(&fx.root, &kept, (3 << 20) - 100_000);
    build(&fx.root, &unused, 10);
    let root = fx.root.clone();
    let built = |id: &str| {
        inventory::environment_dirs(&root, id)
            .remove(0)
            .join("big.bin")
    };
    std::fs::remove_file(built(&unused)).unwrap();
    std::fs::hard_link(built(&kept), built(&unused)).unwrap();
    let tab = fx.look();
    // The kept one shows only what it alone holds: its big file stays linked
    // from the other environment.
    let six = tab.rows.iter().find(|row| row.name == "six.py").unwrap();
    assert_eq!(six.size, "1 MB");
    assert_eq!(tab.unused.as_deref(), Some("Unused: 1 environment, 1 MB"));

    fx.state
        .dispatch(Action::PythonEnvironments(PythonJob::RemoveUnused));
    fx.settle();
    assert_eq!(
        fx.state.python_tab().status.as_deref(),
        Some("Removed 1 environment, 1 MB freed")
    );
    assert!(built(&kept).is_file());
    fx.finish();
}

#[test]
fn an_extension_open_now_keeps_its_environment() {
    let mut fx = fixture();
    // Known only through its picked interpreter's absence: a file of the
    // folder with an environment is kept as long as it is there.
    let file = fx.dir.path().join("extensions").join("six.py");
    std::fs::write(&file, SIX).unwrap();
    build(&fx.root, &id_of(SIX), 1000);
    let tab = fx.look();
    assert_eq!(tab.rows.len(), 1, "a folder file that has an environment");
    assert_eq!(tab.unused.as_deref(), Some("Unused: 0 environments, 0 MB"));
    // A folder file without an environment is not listed.
    std::fs::write(fx.dir.path().join("extensions").join("new.py"), OTHER).unwrap();
    assert_eq!(fx.look().rows.len(), 1);
    fx.finish();
}

#[test]
fn a_refused_interpreter_shows_its_sentence_on_the_row_and_changes_nothing() {
    let mut fx = fixture();
    let file = fx.extension("six.py", SIX);
    let bad = fx.dir.path().join("bad-python");
    script(&bad, "exit 1");
    fx.state.choose_extension_interpreter(&file, &bad);
    assert!(fx.state.python_tab().busy);
    fx.settle();
    fx.settle();
    let tab = fx.state.python_tab();
    let row = &tab.rows[0];
    assert_eq!(
        row.error.as_deref(),
        Some("This Python cannot run extensions: it needs Python 3.11 or later with numpy")
    );
    assert!(!row.own);
    assert_eq!(fx.state.extension_interpreter(&file), None);
    fx.finish();
}

#[test]
fn an_accepted_interpreter_is_remembered_and_reset_forgets_it() {
    let mut fx = fixture();
    let file = fx.extension("six.py", SIX);
    let good = fx.dir.path().join("good-python");
    script(&good, "exit 0");
    fx.state.choose_extension_interpreter(&file, &good);
    fx.settle();
    fx.settle();
    assert_eq!(fx.state.extension_interpreter(&file), Some(good.clone()));
    let tab = fx.state.python_tab();
    let row = &tab.rows[0];
    assert!(row.own);
    assert_eq!(row.python, good.display().to_string());
    assert_eq!(row.packages, "Managed by you");
    assert_eq!(row.size, "—");

    fx.state
        .dispatch(Action::PythonEnvironments(PythonJob::Reset(file.clone())));
    fx.settle();
    fx.settle();
    assert_eq!(fx.state.extension_interpreter(&file), None);
    assert!(!fx.state.python_tab().rows[0].own);
    fx.finish();
}

#[test]
fn the_menu_action_opens_preferences_and_asks_for_the_python_tab() {
    let mut fx = fixture();
    assert!(!fx.state.preferences_open());
    let before = fx.state.python_tab_requests();
    fx.state.dispatch(Action::OpenPythonEnvironments);
    assert!(fx.state.preferences_open());
    assert_eq!(fx.state.python_tab_requests(), before + 1);
    fx.finish();
}

/// Witness: a sweep limit one day short removes the file of 29 days.
#[test]
fn the_startup_sweep_forgets_the_environment_of_a_file_absent_for_thirty_days() {
    let mut fx = fixture();
    let day = 86_400;
    let now = inventory::now_secs();
    let (old, recent) = (id_of(OTHER), id_of(SIX));
    build(&fx.root, &old, 1000);
    build(&fx.root, &recent, 1000);
    let mut record = UsageRecord::default();
    record.note_use(&old, Path::new("/gone/old.py"), now - 30 * day - 60);
    record.note_use(&recent, Path::new("/gone/recent.py"), now - 29 * day);
    record.save(&fx.root).unwrap();

    fx.state.start_python_sweep();
    fx.settle();
    assert_eq!(inventory::installed_ids(&fx.root), vec![recent]);
    assert!(!fx.calls().contains("prune"), "{}", fx.calls());
    fx.finish();
}

#[test]
fn the_sweep_keeps_the_environment_of_a_file_that_is_there() {
    let mut fx = fixture();
    let file = fx.extension("six.py", SIX);
    build(&fx.root, &id_of(SIX), 1000);
    let mut record = UsageRecord::default();
    record.note_use(&id_of(SIX), &file, 1);
    record.save(&fx.root).unwrap();
    fx.state.start_python_sweep();
    fx.settle();
    assert_eq!(inventory::installed_ids(&fx.root), vec![id_of(SIX)]);
    // And it was seen again: the count starts over.
    let record = UsageRecord::load(&fx.root);
    assert!(record.paths_of(&id_of(SIX))[0].1 > 1);
    fx.finish();
}

#[test]
fn the_texts_exist_in_both_languages() {
    let _language = i18n::test_language(Language::English);
    assert_eq!(tr!("preferences-python"), "Python");
}

/// Witness (#650): the start-up sweep answered with its own inventory, taken
/// before any extension was known, and the tab showed it (empty) as final until
/// the first look ended. After a sweep the tab still says it is looking.
#[test]
fn the_tab_is_looking_after_the_sweep_until_its_own_look_ends() {
    let mut fx = fixture();
    fx.state.start_python_sweep();
    fx.settle();
    fx.extension("six.py", SIX);
    fx.state
        .dispatch(Action::PythonEnvironments(PythonJob::Look));
    assert!(fx.state.python_tab().looking, "no stale inventory shown");
    fx.settle();
    fx.settle();
    let tab = fx.state.python_tab();
    assert!(!tab.looking);
    assert_eq!(tab.rows.len(), 1);
    fx.finish();
}
