//! The Python tab of Preferences (#641): one row per known extension (its
//! Python, its packages, the room its environment takes), Choose… / Reset for
//! an interpreter the user picked, Remove Unused, and the startup sweep that
//! forgets the environment of an extension file absent for 30 days.
//!
//! No egui. Nothing here runs on the interface thread or under the state lock
//! beyond a cheap look: a job is a thread whose single reply is collected by
//! [`AppState::poll_python_environments`] in the server tick. The folders the
//! jobs work in sit behind [`PythonFolders`], so that the tests never touch
//! the real data folder. The logic (sizes, unused set, 30-day rule, removal)
//! is `stokesforge_extensions::inventory`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use stokesforge_extensions::environment::{
    check_interpreter, find_python_dist, find_uv, Cancel, UvEnvironment, DEFAULT_REQUIRES_PYTHON,
};
use stokesforge_extensions::host::SetupFailure;
use stokesforge_extensions::inventory::{self, Removal, UsageRecord};

use super::{Action, AppState};
use crate::extensions::{confirmation_key, list_folder};
use crate::{errors, tr};

/// Where the jobs work.
#[derive(Debug, Clone)]
pub struct PythonFolders {
    /// The Python data folder (`config_dir::python_dir`).
    pub root: PathBuf,
    /// The log folder.
    pub logs: PathBuf,
    /// uv, if found.
    pub uv: Option<PathBuf>,
    /// The shipped Python and wheels, if any.
    pub python_dist: Option<PathBuf>,
}

impl PythonFolders {
    fn real() -> Option<Self> {
        Some(PythonFolders {
            root: stokesforge_import::config_dir::python_dir()?,
            logs: stokesforge_import::config_dir::log_dir()?,
            uv: find_uv(),
            python_dist: find_python_dist(),
        })
    }

    fn environment(&self) -> UvEnvironment {
        UvEnvironment::new(self.uv.clone().unwrap_or_default(), &self.root)
            .with_python_dist(self.python_dist.clone())
    }

    fn log(&self) -> PathBuf {
        self.logs.join("python-environments.log")
    }
}

/// What a job does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PythonJob {
    /// Looks at the disk again.
    Look,
    /// Removes the unused environments, then prunes uv's cache.
    RemoveUnused,
    /// Forgets the interpreter picked for this extension file.
    Reset(PathBuf),
}

/// An extension the tab knows.
#[derive(Debug, Clone)]
struct Known {
    path: PathBuf,
    interpreter: Option<PathBuf>,
    /// Only found in the extensions folder: listed if it has an environment.
    folder_only: bool,
}

#[derive(Debug, Clone)]
struct Input {
    folders: PythonFolders,
    known: Vec<Known>,
}

/// What an extension runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PythonUse {
    Own(PathBuf),
    Default(String),
    Built(String),
    Pending(String),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Packages {
    Default,
    Own,
    List(Vec<String>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    path: PathBuf,
    missing: bool,
    python: PythonUse,
    packages: Packages,
    /// `None`: no environment of its own ("—").
    bytes: Option<u64>,
    own: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Inventory {
    rows: Vec<Row>,
    unused_count: usize,
    unused_bytes: u64,
}

enum Done {
    Look,
    Chose {
        extension: PathBuf,
        python: PathBuf,
        result: Result<(), String>,
    },
    Removed(Removal),
    Swept,
}

struct Reply {
    done: Done,
    inventory: Option<Inventory>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunKind {
    Look,
    Choose,
    Remove,
    Sweep,
}

struct Running {
    kind: RunKind,
    checking: Option<PathBuf>,
    reply: Receiver<Reply>,
}

enum Notice {
    Removed { count: usize, bytes: u64 },
    Failed,
}

/// What the Python tab keeps.
#[derive(Default)]
pub struct PythonEnvironments {
    folders: Option<PythonFolders>,
    inventory: Option<Inventory>,
    running: Option<Running>,
    pending_look: bool,
    errors: BTreeMap<PathBuf, String>,
    notice: Option<Notice>,
    revision: u64,
    tab_requests: u64,
}

impl PythonEnvironments {
    pub(super) fn stamp(&self) -> (bool, u64) {
        (self.running.is_some(), self.revision)
    }

    pub(super) fn busy(&self) -> bool {
        self.running.is_some()
    }
}

/// One row, as the tab draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonRowView {
    /// The extension file (tooltip: the full path).
    pub path: PathBuf,
    /// Its file name.
    pub name: String,
    /// The Python it uses.
    pub python: String,
    /// Its packages.
    pub packages: String,
    /// The room its environment takes, "—" for none.
    pub size: String,
    /// "File missing".
    pub missing: Option<String>,
    /// The sentence of a refused interpreter.
    pub error: Option<String>,
    /// "Checking…" while the picked interpreter is tried.
    pub checking: bool,
    /// Is an interpreter picked (Reset is offered)?
    pub own: bool,
}

/// The whole tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonTab {
    /// Not looked at yet.
    pub looking: bool,
    pub rows: Vec<PythonRowView>,
    /// "Unused: N environments, X MB".
    pub unused: Option<String>,
    /// What the last removal did, or the work under way.
    pub status: Option<String>,
    /// Is a job running (every button is greyed)?
    pub busy: bool,
    /// Remove Unused: `Some(reason)` when greyed.
    pub remove_disabled: Option<String>,
}

fn megabytes(bytes: u64) -> i64 {
    if bytes == 0 {
        0
    } else {
        i64::try_from(bytes.div_ceil(1 << 20)).unwrap_or(i64::MAX)
    }
}

fn minor(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

impl AppState {
    /// The Python tab, read now.
    #[must_use]
    pub fn python_tab(&self) -> PythonTab {
        let state = &self.python_environments;
        let running = state.running.as_ref();
        let rows = state
            .inventory
            .as_ref()
            .map(|inventory| {
                inventory
                    .rows
                    .iter()
                    .map(|row| PythonRowView {
                        path: row.path.clone(),
                        name: file_name(&row.path),
                        python: match &row.python {
                            PythonUse::Own(path) => path.display().to_string(),
                            PythonUse::Default(version) => {
                                tr!("python-env-python-default", version = version.as_str())
                            }
                            PythonUse::Built(version) => {
                                tr!("python-env-python-built", version = version.as_str())
                            }
                            PythonUse::Pending(requires) => {
                                tr!("python-env-python-pending", requires = requires.as_str())
                            }
                            PythonUse::Unknown => "—".to_string(),
                        },
                        packages: match &row.packages {
                            Packages::Default => "numpy, scipy".to_string(),
                            Packages::Own => tr!("python-env-packages-own"),
                            Packages::List(list) => list.join(", "),
                            Packages::Unknown => "—".to_string(),
                        },
                        size: row.bytes.map_or_else(
                            || "—".to_string(),
                            |bytes| tr!("python-env-size", size = megabytes(bytes)),
                        ),
                        missing: row.missing.then(|| tr!("python-env-missing")),
                        error: state.errors.get(&row.path).cloned(),
                        checking: running
                            .is_some_and(|run| run.checking.as_deref() == Some(row.path.as_path())),
                        own: row.own,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let unused_count = state.inventory.as_ref().map_or(0, |i| i.unused_count);
        let unused = state.inventory.as_ref().map(|inventory| {
            tr!(
                "python-env-unused",
                count = i64::try_from(inventory.unused_count).unwrap_or(i64::MAX),
                size = megabytes(inventory.unused_bytes)
            )
        });
        let status = match (running.map(|run| run.kind), &state.notice) {
            (Some(RunKind::Remove), _) => Some(tr!("python-env-removing")),
            (Some(RunKind::Sweep), _) => Some(tr!("python-env-sweeping")),
            (_, Some(Notice::Removed { count, bytes })) => Some(tr!(
                "python-env-removed",
                count = i64::try_from(*count).unwrap_or(i64::MAX),
                size = megabytes(*bytes)
            )),
            (_, Some(Notice::Failed)) => Some(tr!("error-python-env-remove")),
            _ => None,
        };
        let remove_disabled = if running.is_some() {
            Some(tr!("disabled-python-env-busy"))
        } else if unused_count == 0 {
            Some(tr!("disabled-python-env-nothing-unused"))
        } else {
            None
        };
        PythonTab {
            looking: state.inventory.is_none(),
            rows,
            unused,
            status,
            busy: running.is_some(),
            remove_disabled,
        }
    }

    /// How many times Extensions ▸ Python Environments… was chosen: the
    /// Preferences window opens its Python tab when this moves.
    #[must_use]
    pub fn python_tab_requests(&self) -> u64 {
        self.python_environments.tab_requests
    }

    pub(super) fn python_environments_action(&mut self, action: Action) {
        match action {
            Action::OpenPythonEnvironments => {
                self.preferences_open = true;
                self.python_environments.tab_requests += 1;
            }
            Action::PythonEnvironments(PythonJob::Look) => self.start_python_look(),
            Action::PythonEnvironments(PythonJob::RemoveUnused) => {
                self.start_python_job(RunKind::Remove, None);
            }
            Action::PythonEnvironments(PythonJob::Reset(path)) => {
                let _ = self.reset_extension_interpreter(&path);
                self.python_environments
                    .errors
                    .remove(&confirmation_key(&path));
                self.python_environments.errors.remove(&path);
                self.start_python_look();
            }
            _ => {}
        }
    }

    /// For the tests: the folders the jobs work in (never the real ones).
    #[doc(hidden)]
    pub fn set_python_folders_for_test(&mut self, folders: PythonFolders) {
        self.python_environments.folders = Some(folders);
    }

    fn python_folders(&self) -> Option<PythonFolders> {
        self.python_environments
            .folders
            .clone()
            .or_else(PythonFolders::real)
    }

    fn known_extensions(&self) -> Vec<Known> {
        let preferences = &self.object_manager_preferences;
        let interpreters = preferences.extension_interpreters();
        let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
        let mut known = Vec::new();
        let mut add = |path: PathBuf, folder_only: bool| {
            let key = confirmation_key(&path);
            if seen.insert(key.clone()) {
                known.push(Known {
                    interpreter: interpreters.get(&key).cloned(),
                    path: key,
                    folder_only,
                });
            }
        };
        for path in preferences.confirmed_extensions() {
            add(path.clone(), false);
        }
        for path in interpreters.keys() {
            add(path.clone(), false);
        }
        for file in self.extensions.open_files() {
            add(file, false);
        }
        if let Some(folder) = &self.extensions.folder {
            for entry in list_folder(folder) {
                add(entry.path, true);
            }
        }
        known.sort_by(|a, b| {
            file_name(&a.path)
                .to_lowercase()
                .cmp(&file_name(&b.path).to_lowercase())
        });
        known
    }

    fn start_python_look(&mut self) {
        if self.python_environments.running.is_some() {
            self.python_environments.pending_look = true;
        } else {
            self.start_python_job(RunKind::Look, None);
        }
    }

    /// Starts the startup sweep (#641): in the background, an extension file
    /// absent for 30 days in a row loses the environment only it used.
    pub fn start_python_sweep(&mut self) {
        self.start_python_job(RunKind::Sweep, None);
    }

    /// Tries the interpreter `python` for the extension file `path` and, if it
    /// can run extensions, remembers it. A refusal shows on the row.
    pub fn choose_extension_interpreter(&mut self, path: &Path, python: &Path) {
        self.start_python_job(
            RunKind::Choose,
            Some((confirmation_key(path), python.to_path_buf())),
        );
    }

    fn start_python_job(&mut self, kind: RunKind, choose: Option<(PathBuf, PathBuf)>) {
        if self.python_environments.running.is_some() {
            if kind == RunKind::Look {
                self.python_environments.pending_look = true;
            }
            return;
        }
        let Some(folders) = self.python_folders() else {
            return;
        };
        let input = Input {
            folders,
            known: self.known_extensions(),
        };
        let wake = self.extension_wake();
        let (tx, reply) = mpsc::channel();
        let checking = choose.as_ref().map(|(path, _)| path.clone());
        let spawned = std::thread::Builder::new()
            .name("stokesforge-app-python".to_owned())
            .spawn(move || {
                let _ = tx.send(run(kind, &input, choose));
                wake();
            });
        if spawned.is_ok() {
            if let Some(path) = &checking {
                self.python_environments.errors.remove(path);
            }
            self.python_environments.notice = None;
            self.python_environments.running = Some(Running {
                kind,
                checking,
                reply,
            });
        }
        self.python_environments.revision += 1;
    }

    /// Collects a finished job: one non-blocking look.
    pub fn poll_python_environments(&mut self) {
        let Some(running) = &self.python_environments.running else {
            return;
        };
        let reply = match running.reply.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.python_environments.running = None;
        self.python_environments.revision += 1;
        let mut look_again = std::mem::take(&mut self.python_environments.pending_look);
        if let Some(reply) = reply {
            if let Some(inventory) = reply.inventory {
                self.python_environments.inventory = Some(inventory);
            }
            match reply.done {
                Done::Look | Done::Swept => {}
                Done::Chose {
                    extension,
                    python,
                    result,
                } => {
                    match result {
                        Ok(()) => {
                            if let Err(error) = self.set_extension_interpreter(&extension, &python)
                            {
                                self.python_environments.errors.insert(
                                    extension,
                                    tr!(
                                        "error-preferences-not-saved",
                                        cause = errors::io::error_message(&error)
                                    ),
                                );
                            }
                        }
                        Err(reason) => {
                            let failure = SetupFailure::Interpreter(reason);
                            self.python_environments.errors.insert(
                                extension,
                                errors::extension::setup_failure_message(&failure),
                            );
                        }
                    }
                    look_again = true;
                }
                Done::Removed(removal) => {
                    self.python_environments.notice = Some(if removal.failure.is_some() {
                        Notice::Failed
                    } else {
                        Notice::Removed {
                            count: removal.removed.len(),
                            bytes: removal.freed,
                        }
                    });
                }
            }
        }
        if look_again {
            self.start_python_job(RunKind::Look, None);
        }
    }
}

fn run(kind: RunKind, input: &Input, choose: Option<(PathBuf, PathBuf)>) -> Reply {
    match kind {
        RunKind::Look => Reply {
            done: Done::Look,
            inventory: Some(scan(input)),
        },
        RunKind::Choose => {
            let (extension, python) = choose.unwrap_or_default();
            let log = stokesforge_extensions::launch::log_path(&input.folders.logs, &extension);
            if let Some(parent) = log.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let result = check_interpreter(&python, &log, &Cancel::never());
            Reply {
                done: Done::Chose {
                    extension,
                    python,
                    result,
                },
                inventory: None,
            }
        }
        RunKind::Remove => {
            let env = input.folders.environment();
            let ids = unused_now(input);
            let log = input.folders.log();
            if let Some(parent) = log.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let removal = inventory::remove_and_prune(&env, &ids, &log);
            if let Some(reason) = &removal.failure {
                stokesforge_extensions::launch::note_in_log(
                    &log,
                    &format!("[stokesforge] {reason}"),
                );
            }
            Reply {
                done: Done::Removed(removal),
                inventory: Some(scan(input)),
            }
        }
        RunKind::Sweep => {
            let env = input.folders.environment();
            let installed = inventory::installed_ids(&input.folders.root);
            let record = UsageRecord::load(&input.folders.root);
            let entries = entries(input, &installed, &record);
            let mut keep: BTreeSet<String> = env.default_ids().into_iter().collect();
            let present: Vec<(PathBuf, String)> = entries
                .iter()
                .filter(|entry| entry.present && entry.known.interpreter.is_none())
                .filter_map(|entry| {
                    Some((
                        entry.known.path.clone(),
                        entry.described.as_ref()?.id.clone(),
                    ))
                })
                .collect();
            keep.extend(present.iter().map(|(_, id)| id.clone()));
            let log = input.folders.log();
            if let Some(parent) = log.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let removal = inventory::sweep(
                &env,
                inventory::now_secs(),
                &present,
                &keep,
                &|path| path.is_file(),
                &log,
            );
            if let Some(reason) = &removal.failure {
                stokesforge_extensions::launch::note_in_log(
                    &log,
                    &format!("[stokesforge] {reason}"),
                );
            }
            // No inventory: it would be the one of the start-up, shown by the
            // tab as the final answer (empty) until its own look ends (#650).
            Reply {
                done: Done::Swept,
                inventory: None,
            }
        }
    }
}

struct Entry {
    known: Known,
    present: bool,
    described: Option<stokesforge_extensions::environment::Described>,
    /// For a missing file, the environment the record remembers for it.
    recorded: Option<String>,
}

fn entries(input: &Input, installed: &[String], record: &UsageRecord) -> Vec<Entry> {
    let mut list = Vec::new();
    for known in &input.known {
        let present = known.path.is_file();
        let described = if known.interpreter.is_none() && present {
            std::fs::read_to_string(&known.path)
                .ok()
                .and_then(|source| input.folders.environment().describe(&source).ok())
        } else {
            None
        };
        if known.folder_only
            && known.interpreter.is_none()
            && !described
                .as_ref()
                .is_some_and(|d| installed.contains(&d.id))
        {
            continue;
        }
        let recorded = (!present && known.interpreter.is_none())
            .then(|| record.environment_of(&known.path).map(str::to_string))
            .flatten();
        list.push(Entry {
            known: known.clone(),
            present,
            described,
            recorded,
        });
    }
    list
}

/// The ids to keep: the defaults and the environments of known present files.
fn keep_set(env: &UvEnvironment, entries: &[Entry]) -> BTreeSet<String> {
    let mut keep: BTreeSet<String> = env.default_ids().into_iter().collect();
    keep.extend(
        entries
            .iter()
            .filter(|entry| entry.present && entry.known.interpreter.is_none())
            .filter_map(|entry| entry.described.as_ref().map(|d| d.id.clone())),
    );
    keep
}

fn unused_now(input: &Input) -> Vec<String> {
    let env = input.folders.environment();
    let installed = inventory::installed_ids(&input.folders.root);
    let record = UsageRecord::load(&input.folders.root);
    let entries = entries(input, &installed, &record);
    inventory::unused_ids(&installed, &keep_set(&env, &entries))
}

fn scan(input: &Input) -> Inventory {
    let root = &input.folders.root;
    let env = input.folders.environment();
    let installed = inventory::installed_ids(root);
    let record = UsageRecord::load(root);
    let entries = entries(input, &installed, &record);
    let defaults = env.default_ids();
    let default_version = defaults
        .iter()
        .find_map(|id| inventory::python_version(root, id))
        .map_or_else(
            || {
                DEFAULT_REQUIRES_PYTHON
                    .trim_start_matches(|c: char| !c.is_ascii_digit())
                    .to_string()
            },
            |version| minor(&version),
        );
    let unused = inventory::unused_ids(&installed, &keep_set(&env, &entries));
    // The environments with a Space figure: the ones the rows show.
    let shown: Vec<String> = entries
        .iter()
        .filter(|entry| entry.known.interpreter.is_none())
        .filter_map(|entry| {
            entry
                .described
                .as_ref()
                .map(|d| d.id.clone())
                .or_else(|| entry.recorded.clone())
        })
        .filter(|id| !defaults.contains(id))
        .collect();
    let space = inventory::space_report(root, &shown, &unused);
    let rows = entries
        .iter()
        .map(|entry| {
            let path = entry.known.path.clone();
            if let Some(python) = &entry.known.interpreter {
                return Row {
                    path,
                    missing: !entry.present,
                    python: PythonUse::Own(python.clone()),
                    packages: Packages::Own,
                    bytes: None,
                    own: true,
                };
            }
            let id = entry
                .described
                .as_ref()
                .map(|d| d.id.clone())
                .or_else(|| entry.recorded.clone());
            let Some(id) = id else {
                return Row {
                    path,
                    missing: !entry.present,
                    python: PythonUse::Unknown,
                    packages: Packages::Unknown,
                    bytes: None,
                    own: false,
                };
            };
            if defaults.contains(&id) {
                return Row {
                    path,
                    missing: !entry.present,
                    python: PythonUse::Default(default_version.clone()),
                    packages: Packages::Default,
                    bytes: None,
                    own: false,
                };
            }
            let python = match (inventory::python_version(root, &id), &entry.described) {
                (Some(version), _) => PythonUse::Built(version),
                (None, Some(d)) => PythonUse::Pending(d.requires_python.clone()),
                (None, None) => PythonUse::Unknown,
            };
            Row {
                path,
                missing: !entry.present,
                python,
                packages: entry.described.as_ref().map_or(Packages::Unknown, |d| {
                    Packages::List(d.dependencies.clone())
                }),
                bytes: Some(space.per_environment.get(&id).copied().unwrap_or(0)),
                own: false,
            }
        })
        .collect();
    Inventory {
        unused_bytes: space.unused,
        unused_count: unused.len(),
        rows,
    }
}
