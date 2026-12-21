//! The environments uv built for extensions, what they take and which can go
//! (#641). No UI; the Python tab of Preferences and the startup sweep use it.
//!
//! On disk, under the Python data folder `root` (see [`crate::environment`]):
//! the proxy script of an environment is `<root>/runtime/envs/<id>.py` and uv
//! builds the environment itself in `<root>/cache/environments-v2/<id>-<digest>`
//! (uv names it after the stem of the script and a digest of its path), so an
//! id finds its folder by prefix, without running uv. Only an id of the exact
//! shape `env-<16 hex digits>` is ever turned into a path.
//!
//! Which extension uses which environment is kept in a small record,
//! [`RECORD_FILE`], in the same folder: for each id the extension files that
//! used it and the last time each was seen present. An extension file absent
//! for [`FORGET_AFTER_DAYS`] days in a row loses the environment only it used
//! ([`sweep`]). The record never holds anything the project or the
//! preferences hold.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::environment::UvEnvironment;

/// Days an extension file may be absent before the environment only it used is
/// removed at the next startup.
pub const FORGET_AFTER_DAYS: u64 = 30;

const DAY_SECS: u64 = 86_400;

/// The record file, in the Python data folder.
pub const RECORD_FILE: &str = "environments.json";

/// Seconds since the Unix epoch, now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Is `text` an environment id: `env-` and sixteen lowercase hex digits?
pub fn is_environment_id(text: &str) -> bool {
    text.strip_prefix("env-").is_some_and(|hex| {
        hex.len() == 16
            && hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn proxies_dir(root: &Path) -> PathBuf {
    root.join("runtime").join("envs")
}

fn built_dir(root: &Path) -> PathBuf {
    root.join("cache").join("environments-v2")
}

/// The ids of the environments that have a proxy script, sorted.
pub fn installed_ids(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(proxies_dir(root)) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".py")?;
            is_environment_id(stem).then(|| stem.to_string())
        })
        .collect();
    ids.sort();
    ids
}

/// The folders uv built for `id` (normally one); none for an id of the wrong
/// shape.
pub fn environment_dirs(root: &Path, id: &str) -> Vec<PathBuf> {
    if !is_environment_id(id) {
        return Vec::new();
    }
    let prefix = format!("{id}-");
    let Ok(entries) = std::fs::read_dir(built_dir(root)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_name().to_string_lossy().starts_with(&prefix)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
        .map(|entry| entry.path())
        .collect()
}

/// Bytes under `path`, links not followed; what cannot be read counts for 0.
/// A file hard linked twice under `path` counts twice: this is the plain
/// size, not what deleting `path` would give back (see [`space_report`]).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| dir_size(&entry.path()))
        .sum()
}

/// Who a file is on its volume, whatever its path: two hard links of the same
/// file have the same identity. Unix: device and inode; Windows: volume serial
/// number and file index; any other platform: a hash of the path (every path
/// then counts as its own file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIdentity {
    volume: u64,
    index: u64,
}

/// A file's identity and the number of hard links the file system says it has
/// (all the paths that lead to it, inside or outside the Python data folder).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileLinks {
    pub identity: FileIdentity,
    pub links: u64,
}

/// The identity and link count of the file at `path`, a link itself and not
/// what it points to; `None` when it cannot be read.
pub fn file_links(path: &Path) -> Option<FileLinks> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    links_of(path, &meta)
}

#[cfg(unix)]
fn links_of(_path: &Path, meta: &std::fs::Metadata) -> Option<FileLinks> {
    use std::os::unix::fs::MetadataExt;
    Some(FileLinks {
        identity: FileIdentity {
            volume: meta.dev(),
            index: meta.ino(),
        },
        links: meta.nlink(),
    })
}

/// Windows: `GetFileInformationByHandle` (std's `file_index` and
/// `number_of_links` are still unstable), on a handle opened without any
/// access, sharing everything, on the link itself. Written from the
/// documentation and checked by `cargo clippy --target x86_64-pc-windows-gnu`;
/// proved by `test-windows` (the hard link tests run there).
#[cfg(windows)]
fn links_of(path: &Path, _meta: &std::fs::Metadata) -> Option<FileLinks> {
    use std::ffi::c_void;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const SHARE_ALL: u32 = 0x7;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct ByHandleInformation {
        attributes: u32,
        creation: FileTime,
        access: FileTime,
        write: FileTime,
        volume_serial: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(file: *mut c_void, info: *mut ByHandleInformation) -> i32;
    }

    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(SHARE_ALL)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    // SAFETY: the handle is valid for the life of `file`; the structure is
    // `repr(C)`, zeroed, and filled by the call.
    let info = unsafe {
        let mut info: ByHandleInformation = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) == 0 {
            return None;
        }
        info
    };
    Some(FileLinks {
        identity: FileIdentity {
            volume: u64::from(info.volume_serial),
            index: (u64::from(info.index_high) << 32) | u64::from(info.index_low),
        },
        links: u64::from(info.links),
    })
}

#[cfg(not(any(unix, windows)))]
fn links_of(path: &Path, _meta: &std::fs::Metadata) -> Option<FileLinks> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    Some(FileLinks {
        identity: FileIdentity {
            volume: 0,
            index: hasher.finish(),
        },
        links: 1,
    })
}

/// What a walk saw of one file.
#[derive(Debug, Clone)]
struct Seen {
    bytes: u64,
    /// Hard links the file system counts.
    links: u64,
    /// Of them, the ones the walks found.
    found: u64,
    /// Where they were found (only kept when the footprint re-checks).
    paths: Vec<PathBuf>,
}

/// The files under some folders, each counted once by identity, with how many
/// of its links were found. A file is given back to the disk when every one of
/// its links is among those found and then deleted.
#[derive(Debug, Default)]
struct Footprint {
    files: BTreeMap<FileIdentity, Seen>,
    keep_paths: bool,
}

impl Footprint {
    fn new(keep_paths: bool) -> Self {
        Self {
            files: BTreeMap::new(),
            keep_paths,
        }
    }

    /// Adds every file under `path` (links not followed; what cannot be read
    /// is left out, so it counts for 0).
    fn add_tree(&mut self, path: &Path) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        if meta.is_dir() {
            if let Ok(entries) = std::fs::read_dir(path) {
                for entry in entries.filter_map(Result::ok) {
                    self.add_tree(&entry.path());
                }
            }
            return;
        }
        let Some(file) = links_of(path, &meta) else {
            return;
        };
        let seen = self.files.entry(file.identity).or_insert_with(|| Seen {
            bytes: meta.len(),
            links: file.links,
            found: 0,
            paths: Vec::new(),
        });
        seen.found += 1;
        if self.keep_paths {
            seen.paths.push(path.to_path_buf());
        }
    }

    /// Bytes of the files all of whose links were found and are gone once the
    /// deletion is done: a file with a path still on disk (an
    /// archive left because uv holds the cache, a locked file on Windows, a
    /// folder that would not go) is not freed.
    fn freed_after_deletion(&self) -> u64 {
        self.files
            .values()
            .filter(|seen| seen.found >= seen.links)
            .filter(|seen| {
                seen.paths.iter().all(|path| {
                    matches!(
                        std::fs::symlink_metadata(path),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound
                    )
                })
            })
            .map(|seen| seen.bytes)
            .sum()
    }
}

/// What the Python tab shows as the space of each environment and of the unused
/// ones.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SpaceReport {
    /// Per environment id: what removing **that one alone** would free.
    pub per_environment: BTreeMap<String, u64>,
    /// What Remove Unused would free: the same count as [`Removal::freed`].
    pub unused: u64,
}

/// The space the disk gets back, by identity of file, never by path.
///
/// A file is freed when its **last link** disappears. The links that count as
/// going are those in the environment folders removed and in the download
/// buckets of uv's cache ([`prune_download_cache`] empties them whenever an
/// environment goes, so a link into `archive-*` or `wheels-*` counts as going
/// too). A file also linked from another environment (kept, or only listed
/// next to this one), or from anywhere else, stays and counts for 0; a file
/// linked twice from the same environment counts once.
///
/// - `per_environment[id]` (`ids`): the environment `id` removed **alone**
///   (its folder and the buckets emptied): the files it does not share with
///   another environment. An environment that shares most of its files with
///   another shows few bytes: the other one holds them.
/// - `unused`: the `unused` ids removed **together**, plus the buckets: two
///   unused environments sharing a file free it, and the files left in the
///   buckets alone count too. 0 when `unused` is empty (nothing is removed and
///   the cache is left alone).
///
/// Nothing is sampled or capped: every file under the environments and the
/// buckets is looked at, so the time follows the size of the cache. A file
/// that cannot be read counts for 0.
pub fn space_report(root: &Path, ids: &[String], unused: &[String]) -> SpaceReport {
    let mut buckets = Footprint::new(false);
    for dir in download_roots(&root.join("cache")) {
        buckets.add_tree(&dir);
    }
    let mut footprints: BTreeMap<&str, Footprint> = BTreeMap::new();
    for id in ids.iter().chain(unused) {
        footprints.entry(id).or_insert_with(|| {
            let mut footprint = Footprint::new(false);
            for dir in environment_dirs(root, id) {
                footprint.add_tree(&dir);
            }
            footprint
        });
    }
    let in_buckets = |identity: &FileIdentity| buckets.files.get(identity).map_or(0, |s| s.found);
    let mut report = SpaceReport::default();
    for id in ids {
        let own = &footprints[id.as_str()];
        let bytes = own
            .files
            .iter()
            .filter(|(identity, seen)| seen.found + in_buckets(identity) >= seen.links)
            .map(|(_, seen)| seen.bytes)
            .sum();
        report.per_environment.insert(id.clone(), bytes);
    }
    if !unused.is_empty() {
        let mut together: BTreeMap<FileIdentity, Seen> = BTreeMap::new();
        for id in unused.iter().collect::<BTreeSet<_>>() {
            for (identity, seen) in &footprints[id.as_str()].files {
                together
                    .entry(*identity)
                    .or_insert_with(|| Seen {
                        found: 0,
                        paths: Vec::new(),
                        ..seen.clone()
                    })
                    .found += seen.found;
            }
        }
        report.unused = together
            .iter()
            .filter(|(identity, seen)| seen.found + in_buckets(identity) >= seen.links)
            .map(|(_, seen)| seen.bytes)
            .sum::<u64>()
            + buckets
                .files
                .iter()
                .filter(|(identity, seen)| {
                    !together.contains_key(identity) && seen.found >= seen.links
                })
                .map(|(_, seen)| seen.bytes)
                .sum::<u64>();
    }
    report
}

/// The Python version (`3.13.18`) the built environment of `id` runs, read
/// from its `pyvenv.cfg`; `None` when not built or unreadable.
pub fn python_version(root: &Path, id: &str) -> Option<String> {
    environment_dirs(root, id).iter().find_map(|dir| {
        let text = std::fs::read_to_string(dir.join("pyvenv.cfg")).ok()?;
        text.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "version_info" || key.trim() == "version")
                .then(|| value.trim().to_string())
        })
    })
}

/// Deletes the environment of `id`: its built folder and its proxy script.
/// Returns the bytes freed: the files whose last link was in this folder (a
/// file also linked from another environment or from the cache stays and does
/// not count). An id of the wrong shape is refused.
pub fn remove_environment(root: &Path, id: &str) -> std::io::Result<u64> {
    let mut footprint = Footprint::new(true);
    for dir in environment_dirs(root, id) {
        footprint.add_tree(&dir);
    }
    delete_environment(root, id)?;
    Ok(footprint.freed_after_deletion())
}

fn delete_environment(root: &Path, id: &str) -> std::io::Result<()> {
    if !is_environment_id(id) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not an environment id",
        ));
    }
    for dir in environment_dirs(root, id) {
        remove_tolerant(std::fs::remove_dir_all(&dir))?;
    }
    remove_tolerant(std::fs::remove_file(
        proxies_dir(root).join(format!("{id}.py")),
    ))
}

fn remove_tolerant(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The ids of `installed` that are not in `keep`: the unused ones. `keep` is
/// the default environments and the environments of every extension file that
/// is known and present.
pub fn unused_ids(installed: &[String], keep: &BTreeSet<String>) -> Vec<String> {
    installed
        .iter()
        .filter(|id| !keep.contains(*id))
        .cloned()
        .collect()
}

/// Which extension files used which environment, and when each was last seen
/// present (seconds since the epoch). Saved as [`RECORD_FILE`].
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRecord {
    #[serde(default)]
    environments: BTreeMap<String, BTreeMap<String, u64>>,
}

/// Serialises the read-modify-write of the record file inside the process.
static RECORD_LOCK: Mutex<()> = Mutex::new(());

impl UsageRecord {
    /// The record of `root`; unreadable or missing: an empty one.
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(root.join(RECORD_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the record (through a temporary file, so a crash never leaves a
    /// half-written one).
    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(root)?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        let temporary = root.join(format!("{RECORD_FILE}.tmp"));
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, root.join(RECORD_FILE))
    }

    /// `path` used `id` at `now`. A path uses one environment at a time: an
    /// older entry of the same path under another id is dropped.
    pub fn note_use(&mut self, id: &str, path: &Path, now: u64) {
        let Some(key) = path.to_str() else {
            return;
        };
        for (other, paths) in &mut self.environments {
            if other != id {
                paths.remove(key);
            }
        }
        self.environments.retain(|_, paths| !paths.is_empty());
        self.environments
            .entry(id.to_string())
            .or_default()
            .insert(key.to_string(), now);
    }

    /// Every path that `exists` is seen at `now`.
    pub fn observe(&mut self, now: u64, exists: &dyn Fn(&Path) -> bool) {
        for paths in self.environments.values_mut() {
            for (path, seen) in paths.iter_mut() {
                if exists(Path::new(path)) {
                    *seen = now;
                }
            }
        }
    }

    /// The environments to lose at `now`: not in `keep`, with at least one
    /// recorded path, every one of them last seen [`FORGET_AFTER_DAYS`] days
    /// ago or more.
    pub fn forgotten(&self, now: u64, keep: &BTreeSet<String>) -> Vec<String> {
        let limit = FORGET_AFTER_DAYS * DAY_SECS;
        self.environments
            .iter()
            .filter(|(id, paths)| {
                !keep.contains(*id)
                    && !paths.is_empty()
                    && paths
                        .values()
                        .all(|seen| now.saturating_sub(*seen) >= limit)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Forgets `id` and its paths.
    pub fn forget(&mut self, id: &str) {
        self.environments.remove(id);
    }

    /// The environment recorded for `path`, if any.
    pub fn environment_of(&self, path: &Path) -> Option<&str> {
        let key = path.to_str()?;
        self.environments
            .iter()
            .find(|(_, paths)| paths.contains_key(key))
            .map(|(id, _)| id.as_str())
    }

    /// The recorded paths of `id` with the time each was last seen.
    pub fn paths_of(&self, id: &str) -> Vec<(PathBuf, u64)> {
        self.environments
            .get(id)
            .map(|paths| {
                paths
                    .iter()
                    .map(|(path, seen)| (PathBuf::from(path), *seen))
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn locked<T>(action: impl FnOnce() -> T) -> T {
    let _guard = RECORD_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    action()
}

/// The extension `file` is starting at `now`: records which environment it
/// uses. Best effort: nothing is reported when the record cannot be written
/// (the environment is then simply never forgotten by the 30-day rule).
pub fn note_start(environment: &crate::environment::UvEnvironment, file: &Path, now: u64) {
    let root = environment.root();
    let Ok(source) = std::fs::read_to_string(file) else {
        return;
    };
    let Ok(described) = environment.describe(&source) else {
        return;
    };
    locked(|| {
        let mut record = UsageRecord::load(root);
        record.note_use(&described.id, file, now);
        let _ = record.save(root);
    });
}

/// What a removal did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Removal {
    /// The environments deleted.
    pub removed: Vec<String>,
    /// Bytes the disk got back through the removal: every file whose last link
    /// went, in the environment folders and in the download buckets emptied,
    /// each counted once (see [`space_report`]). A file still linked from a
    /// kept environment or left in the cache is not in it.
    pub freed: u64,
    /// Why an environment could not be deleted (raw English, for the
    /// application to phrase). What the download cache clean-up leaves behind
    /// is only noted in the log, never a failure.
    pub failure: Option<String>,
}

/// Deletes the environments `ids`, forgets them in the record and, if any was
/// deleted, empties the download buckets of uv's cache ([`prune_download_cache`]),
/// noting in `log` what it could not remove.
pub fn remove_and_prune(env: &UvEnvironment, ids: &[String], log: &Path) -> Removal {
    let root = env.root();
    let mut removal = Removal::default();
    // Measured before anything goes, checked again once the prune is done.
    let mut footprint = Footprint::new(true);
    for id in ids {
        for dir in environment_dirs(root, id) {
            footprint.add_tree(&dir);
        }
    }
    if !ids.is_empty() {
        for dir in download_roots(&root.join("cache")) {
            footprint.add_tree(&dir);
        }
    }
    locked(|| {
        let mut record = UsageRecord::load(root);
        for id in ids {
            match delete_environment(root, id) {
                Ok(()) => {
                    removal.removed.push(id.clone());
                    record.forget(id);
                }
                Err(error) => {
                    removal
                        .failure
                        .get_or_insert(format!("cannot remove {id}: {error}"));
                }
            }
        }
        if !removal.removed.is_empty() {
            let _ = record.save(root);
        }
    });
    if !removal.removed.is_empty() {
        prune_download_cache(root, log);
    }
    removal.freed = footprint.freed_after_deletion();
    removal
}

/// The buckets of uv's cache that hold downloads and builds, by name prefix
/// (uv versions the suffix: `wheels-v8`, `sdists-v11`...). Pointers first, the
/// unpacked archives they point to last: an archive half deleted because a file
/// is open (Windows) is then an orphan nothing refers to, never a wheel that
/// looks cached and is broken. Taken from uv 0.13.17 (`UV_VERSION` of
/// `vendor/uv/lock.env`); **check again at every uv update**.
const DOWNLOAD_BUCKETS: [&str; 6] = [
    "wheels-",
    "sdists-",
    "built-wheels-",
    "builds-",
    "git-",
    "python-",
];
const ARCHIVE_BUCKET: &str = "archive-";

/// Frees the download cache of uv in `<root>/cache` and nothing else (#650).
///
/// This replaces `uv cache prune`, which also deletes **every cached
/// environment** (`environments-*`): the default one, the console's and those of
/// the open extensions, which on Windows a running `python.exe` holds open, so
/// the prune stopped halfway and left a hollow default environment. The built
/// environments (`environments-*`), the interpreter probes (`interpreter-*`),
/// the package indexes (`simple-*`, `flat-index-*`) and uv's own files are never
/// touched. The files of an environment are hard links to `archive-*`, so
/// removing an archive does not break an environment.
///
/// Best effort: it takes uv's own lock on the cache without waiting (a uv busy
/// building an environment makes it skip), carries on after an error, and notes
/// in `log` what it skipped or could not remove.
pub fn prune_download_cache(root: &Path, log: &Path) {
    let cache = root.join("cache");
    if !cache.is_dir() {
        return;
    }
    let mut notes = Vec::new();
    match std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(cache.join(".lock"))
    {
        Ok(lock) => match lock.try_lock() {
            Ok(()) => {
                remove_buckets(&cache, &mut notes);
                let _ = lock.unlock();
            }
            Err(_) => notes.push("the cache is in use by uv: download cache not cleaned".into()),
        },
        Err(error) => notes.push(format!("cannot lock the cache: {error}")),
    }
    if notes.is_empty() {
        return;
    }
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        for note in notes {
            let _ = writeln!(file, "[stokesforge] {note}");
        }
    }
}

/// What [`prune_download_cache`] empties, as folders to walk: the download
/// buckets whole and the archives of `archive-*` (one by one).
fn download_roots(cache: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if DOWNLOAD_BUCKETS
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            roots.push(entry.path());
        } else if name.starts_with(ARCHIVE_BUCKET) {
            if let Ok(archives) = std::fs::read_dir(entry.path()) {
                roots.extend(archives.filter_map(Result::ok).map(|a| a.path()));
            }
        }
    }
    roots
}

fn remove_buckets(cache: &Path, notes: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let with_prefix = |prefix: &'static str| {
        names
            .iter()
            .filter(move |name| name.starts_with(prefix))
            .cloned()
            .collect::<Vec<_>>()
    };
    for prefix in DOWNLOAD_BUCKETS {
        for name in with_prefix(prefix) {
            remove_entry(&cache.join(&name), notes);
        }
    }
    for name in with_prefix(ARCHIVE_BUCKET) {
        // One archive at a time: a locked one stays, the others go.
        let bucket = cache.join(&name);
        let Ok(archives) = std::fs::read_dir(&bucket) else {
            continue;
        };
        for archive in archives.filter_map(Result::ok) {
            remove_entry(&archive.path(), notes);
        }
    }
}

fn remove_entry(path: &Path, notes: &mut Vec<String>) {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    if let Err(error) = result {
        if error.kind() != std::io::ErrorKind::NotFound {
            notes.push(format!("cannot remove {}: {error}", path.display()));
        }
    }
}

/// The startup sweep (#641): `present` are the known extension files that
/// exist now with the id of their environment. They are recorded as seen at
/// `now`, then the environments whose every recorded file has been absent for
/// [`FORGET_AFTER_DAYS`] days or more are removed, except `keep` (the defaults
/// and every environment `present` uses). `exists` says whether a recorded
/// path is there now.
pub fn sweep(
    env: &UvEnvironment,
    now: u64,
    present: &[(PathBuf, String)],
    keep: &BTreeSet<String>,
    exists: &dyn Fn(&Path) -> bool,
    log: &Path,
) -> Removal {
    let root = env.root();
    let expired = locked(|| {
        let mut record = UsageRecord::load(root);
        for (path, id) in present {
            record.note_use(id, path, now);
        }
        record.observe(now, exists);
        let expired = record.forgotten(now, keep);
        let _ = record.save(root);
        expired
    });
    remove_and_prune(env, &expired, log)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = DAY_SECS;

    fn id(n: u64) -> String {
        format!("env-{n:016x}")
    }

    /// A fake data folder: a proxy script and a built folder per id.
    fn fake_root(ids: &[String]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(proxies_dir(root.path())).unwrap();
        for (n, id) in ids.iter().enumerate() {
            std::fs::write(proxies_dir(root.path()).join(format!("{id}.py")), "# block").unwrap();
            let built = built_dir(root.path()).join(format!("{id}-{n:016x}"));
            std::fs::create_dir_all(built.join("lib")).unwrap();
            std::fs::write(built.join("lib").join("big.bin"), vec![0_u8; 1000 + n]).unwrap();
            std::fs::write(
                built.join("pyvenv.cfg"),
                "home = /x\nversion_info = 3.13.18\n",
            )
            .unwrap();
        }
        root
    }

    #[test]
    fn only_the_exact_shape_is_an_environment_id() {
        assert!(is_environment_id("env-0123456789abcdef"));
        for bad in [
            "env-0123456789ABCDEF",
            "env-0123456789abcde",
            "env-0123456789abcdefa",
            "0123456789abcdef",
            "env-../../etc/passw",
            "",
        ] {
            assert!(!is_environment_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_inventory_lists_sizes_and_python_of_each_environment() {
        let ids = [id(1), id(2)];
        let root = fake_root(&ids);
        assert_eq!(installed_ids(root.path()), ids);
        let report = space_report(root.path(), &ids, &[]);
        assert!(report.per_environment[&ids[0]] >= 1000);
        assert!(report.per_environment[&ids[1]] > report.per_environment[&ids[0]]);
        assert_eq!(report.unused, 0, "nothing unused, nothing to free");
        assert_eq!(
            python_version(root.path(), &ids[0]).as_deref(),
            Some("3.13.18")
        );
        assert_eq!(
            space_report(root.path(), &[id(9)], &[]).per_environment[&id(9)],
            0
        );
        assert_eq!(python_version(root.path(), &id(9)), None);
    }

    /// Witness: an unused set that forgets the keep list (`keep` ignored)
    /// returns every environment, the default and the present extensions'
    /// included.
    #[test]
    fn the_unused_set_excludes_the_default_and_the_environments_of_present_files() {
        let installed = vec![id(1), id(2), id(3), id(4)];
        let keep: BTreeSet<String> = [id(1), id(3)].into_iter().collect();
        assert_eq!(unused_ids(&installed, &keep), vec![id(2), id(4)]);
        assert_eq!(
            unused_ids(&installed, &installed.iter().cloned().collect()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn removing_an_environment_deletes_its_folder_and_proxy_only() {
        let ids = [id(1), id(2)];
        let root = fake_root(&ids);
        let freed = remove_environment(root.path(), &ids[0]).unwrap();
        assert!(freed >= 1000);
        assert_eq!(installed_ids(root.path()), vec![ids[1].clone()]);
        assert!(environment_dirs(root.path(), &ids[0]).is_empty());
        assert_eq!(environment_dirs(root.path(), &ids[1]).len(), 1);
        // Gone already: not an error.
        assert_eq!(remove_environment(root.path(), &ids[0]).unwrap(), 0);
        // Never a path built from a bad id.
        assert!(remove_environment(root.path(), "../runtime").is_err());
    }

    /// Witness: `>=` turned into `>` in `forgotten` keeps the file at exactly
    /// 30 days; `>=` turned into a 29-day limit removes it at 29.
    #[test]
    fn a_file_absent_for_thirty_days_loses_its_environment_at_thirty_not_at_twenty_nine() {
        let mut record = UsageRecord::default();
        record.note_use(&id(1), Path::new("/ext/a.py"), 1_000_000);
        let keep = BTreeSet::new();
        assert!(record
            .forgotten(1_000_000 + 29 * DAY + DAY - 1, &keep)
            .is_empty());
        assert_eq!(record.forgotten(1_000_000 + 30 * DAY, &keep), vec![id(1)]);
        assert_eq!(record.forgotten(1_000_000 + 31 * DAY, &keep), vec![id(1)]);
    }

    /// Witness: `observe` that does not reset the time keeps the old count and
    /// the environment goes although the file came back.
    #[test]
    fn a_file_seen_again_starts_the_count_over() {
        let mut record = UsageRecord::default();
        record.note_use(&id(1), Path::new("/ext/a.py"), 0);
        let day29 = 29 * DAY;
        record.observe(day29, &|_| true);
        let keep = BTreeSet::new();
        assert!(record.forgotten(day29 + 29 * DAY, &keep).is_empty());
        assert_eq!(record.forgotten(day29 + 30 * DAY, &keep), vec![id(1)]);
        // Absent at the scan: the time stays.
        let mut absent = UsageRecord::default();
        absent.note_use(&id(1), Path::new("/ext/a.py"), 0);
        absent.observe(day29, &|_| false);
        assert_eq!(absent.forgotten(30 * DAY, &keep), vec![id(1)]);
    }

    #[test]
    fn an_environment_shared_with_a_present_file_is_kept() {
        let mut record = UsageRecord::default();
        record.note_use(&id(1), Path::new("/ext/gone.py"), 0);
        record.note_use(&id(1), Path::new("/ext/here.py"), 100 * DAY);
        let keep = BTreeSet::new();
        assert!(record.forgotten(100 * DAY, &keep).is_empty());
        let keep: BTreeSet<String> = [id(1)].into_iter().collect();
        let mut old = UsageRecord::default();
        old.note_use(&id(1), Path::new("/ext/gone.py"), 0);
        assert!(old.forgotten(100 * DAY, &keep).is_empty());
    }

    #[test]
    fn a_file_that_changed_its_packages_moves_to_its_new_environment() {
        let mut record = UsageRecord::default();
        record.note_use(&id(1), Path::new("/ext/a.py"), 0);
        record.note_use(&id(2), Path::new("/ext/a.py"), 5);
        assert_eq!(record.environment_of(Path::new("/ext/a.py")), Some(&*id(2)));
        assert!(record.paths_of(&id(1)).is_empty());
    }

    #[test]
    fn the_record_round_trips_and_an_unreadable_one_is_empty() {
        let root = tempfile::tempdir().unwrap();
        let mut record = UsageRecord::default();
        record.note_use(&id(1), Path::new("/ext/a.py"), 7);
        record.save(root.path()).unwrap();
        assert_eq!(UsageRecord::load(root.path()), record);
        std::fs::write(root.path().join(RECORD_FILE), "{not json").unwrap();
        assert_eq!(UsageRecord::load(root.path()), UsageRecord::default());
    }

    #[test]
    fn starting_an_extension_records_its_environment() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("a.py");
        std::fs::write(&file, "# /// script\n# dependencies = [\"six\"]\n# ///\n").unwrap();
        let environment = crate::environment::UvEnvironment::new("/uv", root.path());
        note_start(&environment, &file, 42);
        let record = UsageRecord::load(root.path());
        let expected = environment
            .describe(&std::fs::read_to_string(&file).unwrap())
            .unwrap()
            .id;
        assert_eq!(record.environment_of(&file), Some(expected.as_str()));
        assert_eq!(record.paths_of(&expected), vec![(file, 42)]);
    }

    /// A uv that only writes its arguments in `calls`.
    #[cfg(unix)]
    fn fake_uv(dir: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let calls = dir.join("uv-calls");
        let uv = dir.join("uv");
        std::fs::write(
            &uv,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\n", calls.display()),
        )
        .unwrap();
        std::fs::set_permissions(&uv, std::fs::Permissions::from_mode(0o755)).unwrap();
        (uv, calls)
    }

    /// The download buckets of uv's cache and the files uv keeps, next to the
    /// built environments of `fake_root`.
    fn fake_cache(root: &Path) {
        let cache = root.join("cache");
        for bucket in [
            "wheels-v8/pypi/numpy",
            "sdists-v11/pypi/x",
            "archive-v0/aaaa",
            "archive-v0/bbbb",
            "interpreter-v6",
            "simple-v28/pypi",
        ] {
            std::fs::create_dir_all(cache.join(bucket)).unwrap();
            std::fs::write(cache.join(bucket).join("data"), "x").unwrap();
        }
        std::fs::write(
            cache.join("CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55",
        )
        .unwrap();
    }

    /// Witness (#650): `uv cache prune` deleted every environment of the cache,
    /// the default one included, and on Windows stopped halfway on a Python in
    /// use. The clean-up must leave the kept environment whole, empty the
    /// download buckets and keep what uv keeps. Without uv at all: it runs none.
    /// Putting `environments-` in the list of removed buckets, or going back to
    /// `uv cache prune`, fails it.
    #[test]
    fn removing_deletes_the_given_environments_only_and_empties_the_download_buckets() {
        let ids = [id(1), id(2), id(3)];
        let root = fake_root(&ids);
        fake_cache(root.path());
        let tools = tempfile::tempdir().unwrap();
        let env = UvEnvironment::new("/no-uv", root.path());
        let mut record = UsageRecord::default();
        record.note_use(&ids[0], Path::new("/ext/a.py"), 1);
        record.note_use(&ids[1], Path::new("/ext/b.py"), 1);
        record.save(root.path()).unwrap();

        let log = tools.path().join("log");
        let removal = remove_and_prune(&env, &[ids[0].clone(), ids[2].clone()], &log);
        assert_eq!(removal.removed, vec![ids[0].clone(), ids[2].clone()]);
        assert_eq!(removal.failure, None);
        assert!(removal.freed >= 2000);
        assert_eq!(installed_ids(root.path()), vec![ids[1].clone()]);
        let kept = environment_dirs(root.path(), &ids[1]);
        assert_eq!(kept.len(), 1);
        assert!(
            kept[0].join("lib").join("big.bin").is_file(),
            "the kept environment is whole"
        );
        let cache = root.path().join("cache");
        for gone in [
            "wheels-v8/pypi",
            "sdists-v11/pypi",
            "archive-v0/aaaa",
            "archive-v0/bbbb",
        ] {
            assert!(!cache.join(gone).exists(), "{gone} should be removed");
        }
        for kept in ["interpreter-v6", "simple-v28", "CACHEDIR.TAG"] {
            assert!(cache.join(kept).exists(), "{kept} must stay");
        }
        assert!(!log.exists(), "nothing to note");
        let record = UsageRecord::load(root.path());
        assert!(record.paths_of(&ids[0]).is_empty());
        assert_eq!(record.paths_of(&ids[1]).len(), 1);
    }

    #[test]
    fn nothing_removed_means_the_cache_is_left_alone() {
        let root = fake_root(&[id(1)]);
        fake_cache(root.path());
        let tools = tempfile::tempdir().unwrap();
        let env = UvEnvironment::new("/no-uv", root.path());
        let removal = remove_and_prune(&env, &[], &tools.path().join("log"));
        assert!(removal.removed.is_empty());
        assert!(root
            .path()
            .join("cache/wheels-v8/pypi/numpy/data")
            .is_file());
        assert!(root.path().join("cache/archive-v0/aaaa/data").is_file());
    }

    /// uv holds the lock of its cache while it builds: nothing is cleaned then,
    /// the environments are still removed and the skip is noted in the log.
    /// Without the lock, the buckets would be deleted under a running uv.
    #[test]
    fn a_cache_in_use_by_uv_is_not_cleaned() {
        let ids = [id(1), id(2)];
        let root = fake_root(&ids);
        fake_cache(root.path());
        let tools = tempfile::tempdir().unwrap();
        let env = UvEnvironment::new("/no-uv", root.path());
        let held = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(root.path().join("cache/.lock"))
            .unwrap();
        held.lock().unwrap();

        let log = tools.path().join("log");
        let removal = remove_and_prune(&env, &[ids[0].clone()], &log);
        assert_eq!(removal.removed, vec![ids[0].clone()]);
        assert_eq!(removal.failure, None);
        assert!(root
            .path()
            .join("cache/wheels-v8/pypi/numpy/data")
            .is_file());
        assert!(root.path().join("cache/archive-v0/aaaa/data").is_file());
        assert!(std::fs::read_to_string(&log)
            .unwrap()
            .contains("in use by uv"));
        drop(held);
    }

    /// On Windows a file of an archive that a running Python has open cannot be
    /// deleted: the other archives and the pointers still go, the leftover is
    /// noted in the log, the environment stays whole and nothing fails.
    #[cfg(windows)]
    #[test]
    fn a_locked_archive_file_stays_and_is_noted() {
        use std::os::windows::fs::OpenOptionsExt;
        let ids = [id(1), id(2)];
        let root = fake_root(&ids);
        fake_cache(root.path());
        let tools = tempfile::tempdir().unwrap();
        let env = UvEnvironment::new("/no-uv", root.path());
        let open = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.path().join("cache/archive-v0/aaaa/data"))
            .unwrap();

        let log = tools.path().join("log");
        let removal = remove_and_prune(&env, &[ids[0].clone()], &log);
        assert_eq!(removal.failure, None);
        let cache = root.path().join("cache");
        assert!(!cache.join("wheels-v8/pypi").exists());
        assert!(!cache.join("archive-v0/bbbb").exists());
        assert!(cache.join("archive-v0/aaaa/data").is_file());
        assert!(std::fs::read_to_string(&log)
            .unwrap()
            .contains("cannot remove"));
        let kept = environment_dirs(root.path(), &ids[1]);
        assert!(kept[0].join("lib").join("big.bin").is_file());
        drop(open);
    }

    /// An environment folder of `n` with an empty `lib`.
    fn bare_env(root: &Path, n: u64) -> PathBuf {
        let dir = built_dir(root).join(format!("{}-{n:016x}", id(n)));
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        dir
    }

    fn put(path: &Path, len: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![0_u8; len]).unwrap();
    }

    fn link(from: &Path, to: &Path) {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::hard_link(from, to).unwrap();
    }

    fn remove_ids(root: &Path, ids: &[String]) -> Removal {
        let tools = tempfile::tempdir().unwrap();
        let env = UvEnvironment::new("/no-uv", root);
        remove_and_prune(&env, ids, &tools.path().join("log"))
    }

    /// Two environments share `f` (1000 bytes) by hard link and `A` owns `g`
    /// (500): removing A frees `g` only, `f` stays through B's link.
    /// Witness: the plain `dir_size` (500 + 1000) or a count without the link
    /// count gives 1500.
    #[test]
    fn a_file_still_linked_from_a_kept_environment_is_not_freed() {
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        let b = bare_env(root.path(), 2);
        put(&a.join("lib/f"), 1000);
        link(&a.join("lib/f"), &b.join("lib/f"));
        put(&a.join("lib/g"), 500);
        assert_eq!(dir_size(&a), 1500);
        let removal = remove_ids(root.path(), &[id(1)]);
        assert_eq!(removal.freed, 500);
        assert_eq!(removal.failure, None);
        assert!(b.join("lib/f").is_file());
        assert_eq!(remove_environment(root.path(), &id(2)).unwrap(), 1000);
    }

    /// Both environments that share `f` go: it is freed once.
    /// Witness: no deduplication by identity gives 2000.
    #[test]
    fn a_file_shared_by_two_removed_environments_counts_once() {
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        let c = bare_env(root.path(), 3);
        put(&a.join("lib/f"), 1000);
        link(&a.join("lib/f"), &c.join("lib/f"));
        assert_eq!(remove_ids(root.path(), &[id(1), id(3)]).freed, 1000);
    }

    /// `f` is also linked from an archive of the cache, which the prune empties:
    /// the last link goes, `f` counts, and so does the bucket-only file.
    /// Witness: the archive left out of the files looked at gives 0 for `f`.
    #[test]
    fn a_link_into_the_download_cache_that_is_emptied_counts_as_freed() {
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        put(&a.join("lib/f"), 1000);
        let archive = root.path().join("cache/archive-v0/x/f");
        link(&a.join("lib/f"), &archive);
        put(&root.path().join("cache/wheels-v8/pypi/w"), 300);
        let removal = remove_ids(root.path(), &[id(1)]);
        assert_eq!(removal.freed, 1300);
        assert!(!archive.exists());
    }

    /// uv holds the lock of its cache: the prune skips, the archive keeps its
    /// link to `f`, nothing is freed for `f`.
    /// Witness: counting the archive link whatever the lock (no re-check after
    /// the prune) gives 1000.
    #[test]
    fn a_file_whose_archive_stays_because_uv_holds_the_cache_is_not_freed() {
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        put(&a.join("lib/f"), 1000);
        let archive = root.path().join("cache/archive-v0/x/f");
        link(&a.join("lib/f"), &archive);
        let held = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(root.path().join("cache/.lock"))
            .unwrap();
        held.lock().unwrap();
        let removal = remove_ids(root.path(), &[id(1)]);
        assert_eq!(removal.removed, vec![id(1)]);
        assert_eq!(removal.freed, 0);
        assert!(archive.is_file());
        drop(held);
    }

    /// On Windows an archive file that is open cannot be deleted: it stays and
    /// `f` is not freed. Witness: no re-check after the prune gives 1000.
    #[cfg(windows)]
    #[test]
    fn a_locked_archive_link_keeps_its_file_out_of_the_freed_bytes() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        put(&a.join("lib/f"), 1000);
        let archive = root.path().join("cache/archive-v0/x/f");
        link(&a.join("lib/f"), &archive);
        let open = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&archive)
            .unwrap();
        let removal = remove_ids(root.path(), &[id(1)]);
        assert_eq!(removal.freed, 0);
        assert!(archive.is_file());
        drop(open);
    }

    /// Witness: an identity made of the path (or of the size) tells two links
    /// apart, or two files of the same size together.
    #[test]
    fn two_links_of_one_file_share_an_identity_and_two_files_do_not() {
        let dir = tempfile::tempdir().unwrap();
        put(&dir.path().join("one"), 10);
        put(&dir.path().join("two"), 10);
        link(&dir.path().join("one"), &dir.path().join("sub/one-again"));
        let one = file_links(&dir.path().join("one")).unwrap();
        let again = file_links(&dir.path().join("sub/one-again")).unwrap();
        let two = file_links(&dir.path().join("two")).unwrap();
        assert_eq!(one.identity, again.identity);
        assert_eq!(one.links, 2);
        assert_eq!(again.links, 2);
        assert_ne!(one.identity, two.identity);
        assert_eq!(two.links, 1);
        assert!(file_links(&dir.path().join("missing")).is_none());
    }

    /// Space is what removing the environment alone frees, Unused is what Remove
    /// Unused frees, and the click gives the same figure when nothing changed.
    /// Witness: Space from the plain `dir_size` shows 1500 for A; an Unused that
    /// is not the Removal's figure (sum of the Spaces, no bucket-only files)
    /// differs from `freed`.
    #[test]
    fn space_unused_and_the_removal_agree() {
        let root = tempfile::tempdir().unwrap();
        let a = bare_env(root.path(), 1);
        let b = bare_env(root.path(), 2);
        put(&a.join("lib/f"), 1000);
        link(&a.join("lib/f"), &b.join("lib/f"));
        put(&a.join("lib/g"), 500);
        put(&a.join("lib/k"), 200);
        link(&a.join("lib/k"), &root.path().join("cache/archive-v0/x/k"));
        put(&b.join("lib/h"), 300);
        put(&root.path().join("cache/wheels-v8/pypi/w"), 100);
        let ids = [id(1), id(2)];
        let report = space_report(root.path(), &ids, &[id(1)]);
        // A: g and k (k's archive link goes with the cache); f stays through B.
        assert_eq!(report.per_environment[&ids[0]], 700);
        // B: h only; f stays through A.
        assert_eq!(report.per_environment[&ids[1]], 300);
        assert_eq!(report.unused, 800);
        assert_eq!(space_report(root.path(), &ids, &[]).unused, 0);
        let removal = remove_ids(root.path(), &[id(1)]);
        assert_eq!(removal.freed, report.unused);
        // A gone: B now holds f alone.
        assert_eq!(
            space_report(root.path(), &[id(2)], &[id(2)]).per_environment[&id(2)],
            1300
        );
    }

    /// The sweep: an absent file at 30 days loses its environment, at 29 it
    /// does not, a present file's is kept and the default is never touched.
    #[cfg(unix)]
    #[test]
    fn the_sweep_removes_the_environment_of_a_file_absent_for_thirty_days() {
        let ids = [id(1), id(2), id(3)];
        let root = fake_root(&ids);
        let tools = tempfile::tempdir().unwrap();
        let (uv, _calls) = fake_uv(tools.path());
        let env = UvEnvironment::new(uv, root.path());
        let log = tools.path().join("log");
        let mut record = UsageRecord::default();
        record.note_use(&ids[0], Path::new("/ext/gone.py"), 0);
        record.note_use(&ids[1], Path::new("/ext/recent.py"), 2 * DAY);
        record.save(root.path()).unwrap();
        let default: BTreeSet<String> = [ids[2].clone()].into_iter().collect();

        let removal = sweep(&env, 31 * DAY, &[], &default, &|_| false, &log);
        assert_eq!(removal.removed, vec![ids[0].clone()]);
        assert_eq!(
            installed_ids(root.path()),
            vec![ids[1].clone(), ids[2].clone()]
        );

        // The recent file is 29 days absent on day 31: kept; on day 32: gone.
        let removal = sweep(&env, 31 * DAY, &[], &default, &|_| false, &log);
        assert!(removal.removed.is_empty());
        let removal = sweep(&env, 32 * DAY, &[], &default, &|_| false, &log);
        assert_eq!(removal.removed, vec![ids[1].clone()]);
        assert_eq!(installed_ids(root.path()), vec![ids[2].clone()]);
    }

    #[cfg(unix)]
    #[test]
    fn the_sweep_records_the_present_files_and_keeps_their_environments() {
        let ids = [id(1)];
        let root = fake_root(&ids);
        let tools = tempfile::tempdir().unwrap();
        let (uv, _calls) = fake_uv(tools.path());
        let env = UvEnvironment::new(uv, root.path());
        let present = vec![(PathBuf::from("/ext/a.py"), ids[0].clone())];
        let keep: BTreeSet<String> = ids.iter().cloned().collect();
        let removal = sweep(
            &env,
            100 * DAY,
            &present,
            &keep,
            &|_| true,
            &tools.path().join("log"),
        );
        assert!(removal.removed.is_empty());
        let record = UsageRecord::load(root.path());
        assert_eq!(
            record.paths_of(&ids[0]),
            vec![(PathBuf::from("/ext/a.py"), 100 * DAY)]
        );
    }
}
