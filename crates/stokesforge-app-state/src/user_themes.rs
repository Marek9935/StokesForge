//! The user's graph themes: kept on this machine, offered in every project
//! (#539, package #514).
//!
//! The out-of-project counterpart of the themes stored in a project file
//! (#540). Like the user's colours ([`crate::user_colors`]) this is a user
//! preference: it belongs to no project, goes through no command and is **not
//! in the history**. A missing, unreadable, corrupt or oversized file is an
//! empty library, never a panic (invariant 10).
//!
//! # File
//!
//! `user_themes.json` in the configuration folder, next to `couleurs.json`:
//!
//! ```json
//! { "version": 2, "next_id": 4,
//!   "themes": [ { "id": 3, "data": "<hex>" } ],
//!   "uses":   { "builtin:dark": 2, "user:3": 5, "project:fig a": 1 } }
//! ```
//!
//! `data` is `stokesforge_persistence::encode_theme` (the `.stf` record of a
//! theme, MessagePack) written in hexadecimal: the codec stays the single
//! reader of theme bytes (invariant 3: no serde in the plot crate). The file
//! has its own `version`, independent of the `.stf` one.
//!
//! **A newer `version` is neither read nor overwritten**: the library is empty
//! and read-only for the session ([`UserThemes::read_only`] gives the reason
//! the interface shows), every write is refused with [`UserThemeError::ReadOnly`].
//! A corrupt file, on the other hand, reads as empty and is replaced by the
//! first write. Writes are atomic (temporary file, then rename).
//!
//! # Identity
//!
//! A theme is designated by a [`ThemeRef`]: a built-in (`builtin:light`,
//! `builtin:dark`), a user theme by its **stable id** (`user:<n>`, never
//! reused, survives renaming) or a project theme by **its name** (`project:<name>`,
//! trimmed and lowercased as [`same_theme_name`] compares). Names are unique in
//! a project, and a path would lose the counts when the file is moved or saved
//! under another name; the cost is that two projects' themes of the same name
//! share a count, which is what "Mine" means to the user anyway.
//!
//! # Built-ins
//!
//! The catalogue is [`crate::builtin_themes`]. **A built-in never changes**
//! (#649): saving "Light" makes the user's own "Light" in the library, next to
//! the built-in one, and a user theme may carry the name of a built-in.
//!
//! # Migration (#649)
//!
//! Versions 1 of the file stored an edited built-in as an **override** keyed
//! by its stable key (`"overrides": { "light": "<hex>" }`). Reading such a
//! file turns each override (the six built-ins removed by #649 included, by
//! their old keys) into a user theme of the same name (a taken name gets
//! "Name 2"), moves the use count of `builtin:<key>` to the new `user:<id>`,
//! and writes the file again at version 2 without overrides, so an older
//! build, which knows only version 1, reads it as read-only instead of erasing
//! the user's "Light" ([`UserThemes::migrated_override`] tells the application
//! which user theme replaces a built-in the user had chosen as default).
//!
//! # Use counts
//!
//! Counted on this machine, per [`ThemeRef`], including project themes; the
//! tile order is [`UserThemes::ranked`] (the first two built-ins first, then the others
//! most used first, ties keep the list order). A count is dropped with its user theme. Project counts are capped
//! ([`MAX_PROJECT_COUNTS`]): the least used are forgotten first.

use std::collections::BTreeMap;
use std::path::PathBuf;

use stokesforge_plot::{
    same_theme_name, GraphTheme, PlotSpec, ThemeOrigin, MAX_THEMES, MAX_THEME_NAME_CHARS,
};

use crate::builtin_themes;

/// Version of the file written by this build.
pub const FILE_VERSION: u32 = 2;

/// Largest file read (bytes); a bigger one reads as an empty library.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// The built-ins removed by #649 (key, English name): their overrides, which a
/// version 1 file may still hold, become user themes like any other (#649).
const REMOVED_BUILT_INS: [(&str, &str); 6] = [
    ("publication", "Publication"),
    ("publication-wide", "Publication Wide"),
    ("fit-residuals", "Fit + Residuals"),
    ("kinetics", "Kinetics"),
    ("side-by-side", "Side by Side"),
    ("color-map", "Color Map"),
];

/// Most project themes whose use count is kept.
pub const MAX_PROJECT_COUNTS: usize = 500;

/// Built-ins that always come first in the ranking, whatever their use:
/// the indexes `0` and `1` of the catalogue.
pub const PINNED_BUILTINS: usize = 2;

/// A theme designated independently of where it is stored (module
/// documentation, « Identity »).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ThemeRef {
    /// A built-in, by its index in the catalogue
    /// ([`crate::builtin_themes::KEYS`]).
    Builtin(usize),
    /// A theme of the user's library, by stable id.
    User(u64),
    /// A theme of the open project, by name (kept trimmed and lowercased).
    Project(String),
}

impl ThemeRef {
    /// A project theme designated by `name`.
    pub fn project(name: &str) -> Self {
        ThemeRef::Project(name.trim().to_lowercase())
    }

    /// The stable text form (file keys, preferences).
    pub fn key(&self) -> String {
        match self {
            ThemeRef::Builtin(index) => {
                format!(
                    "builtin:{}",
                    builtin_themes::KEYS.get(*index).unwrap_or(&"?")
                )
            }
            ThemeRef::User(id) => format!("user:{id}"),
            ThemeRef::Project(name) => format!("project:{name}"),
        }
    }

    /// The reference of a [`ThemeRef::key`]; `None` if unreadable.
    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(id) = key.strip_prefix("builtin:") {
            return builtin_themes::index_of(id).map(ThemeRef::Builtin);
        }
        if let Some(id) = key.strip_prefix("user:") {
            return id.parse().ok().map(ThemeRef::User);
        }
        key.strip_prefix("project:")
            .filter(|name| !name.is_empty())
            .map(|name| ThemeRef::Project(name.to_string()))
    }
}

/// Why the library cannot be written for this session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOnlyReason {
    /// The file was written by a newer StokesForge (its `version`).
    NewerVersion(u32),
}

/// Why a change of the library was refused.
#[derive(Debug)]
pub enum UserThemeError {
    /// The library is read-only for this session ([`UserThemes::read_only`]).
    ReadOnly,
    /// The name is empty once trimmed.
    EmptyName,
    /// Another theme of the library already has this name.
    DuplicateName,
    /// The library holds [`MAX_THEMES`] themes already.
    Full,
    /// No such theme.
    Unknown,
    /// A software theme keeps its name, and a file theme cannot be the
    /// default of new graphs (#635).
    Software,
    /// The change holds for this session but could not be written.
    Io(std::io::Error),
}

impl std::fmt::Display for UserThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadOnly => write!(f, "the user themes file is read-only"),
            Self::EmptyName => write!(f, "empty theme name"),
            Self::DuplicateName => write!(f, "a theme with this name exists"),
            Self::Full => write!(f, "too many themes"),
            Self::Unknown => write!(f, "no such theme"),
            Self::Software => write!(f, "a software theme keeps its name"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for UserThemeError {}

/// A theme of the library as the interface lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeEntry {
    /// How to designate it.
    pub reference: ThemeRef,
    /// The theme.
    pub theme: GraphTheme,
    /// Times it was applied on this machine.
    pub uses: u64,
}

/// The user's themes and the file where they live.
#[derive(Debug, Clone, Default)]
pub struct UserThemes {
    themes: Vec<(u64, GraphTheme)>,
    /// The user theme that replaced the override of each built-in, read from a
    /// version 1 file (#649); empty once the file is rewritten.
    migrated: [Option<u64>; builtin_themes::COUNT],
    /// True when a removed built-in's override was migrated too.
    migrated_removed: bool,
    uses: BTreeMap<String, u64>,
    next_id: u64,
    read_only: Option<ReadOnlyReason>,
    path: Option<PathBuf>,
    /// Moves at every change of the library (#635): what the cached links of
    /// the graphs to the themes depend on, with the project's tree.
    generation: u64,
}

impl UserThemes {
    /// Loads from the configuration folder. See [`UserThemes::load_from`].
    pub fn load() -> Self {
        Self::load_from(stokesforge_import::config_dir::config_dir().map(|dir| dir.join(FILE_NAME)))
    }

    /// Loads from `path` (`None`: nothing to load, nothing will be written).
    /// Missing, oversized, unreadable or corrupt: empty. Newer version: empty
    /// and read-only.
    pub fn load_from(path: Option<PathBuf>) -> Self {
        let mut library = Self {
            path: path.clone(),
            ..Self::default()
        };
        let Some(path) = path else {
            return library;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            return library;
        };
        if meta.len() > MAX_FILE_BYTES {
            return library;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            return library;
        };
        let Ok(serde_json::Value::Object(root)) = serde_json::from_str(&text) else {
            return library;
        };
        let Some(version) = root.get("version").and_then(serde_json::Value::as_u64) else {
            return library;
        };
        if version > u64::from(FILE_VERSION) {
            library.read_only = Some(ReadOnlyReason::NewerVersion(
                u32::try_from(version).unwrap_or(u32::MAX),
            ));
            return library;
        }
        library.read_content(&root);
        if library.migrated.iter().any(Option::is_some) || library.migrated_removed {
            // Best effort: the library holds the themes whatever happens; the
            // next write retries.
            let _ = library.write();
        }
        library
    }

    fn read_content(&mut self, root: &serde_json::Map<String, serde_json::Value>) {
        if let Some(items) = root.get("themes").and_then(serde_json::Value::as_array) {
            for item in items {
                if self.themes.len() >= MAX_THEMES {
                    break;
                }
                let id = item.get("id").and_then(serde_json::Value::as_u64);
                let theme = item
                    .get("data")
                    .and_then(serde_json::Value::as_str)
                    .and_then(from_hex)
                    .and_then(|bytes| stokesforge_persistence::decode_theme(&bytes).ok());
                let (Some(id), Some(mut theme)) = (id, theme) else {
                    continue;
                };
                theme.origin = ThemeOrigin::File;
                let taken = self
                    .themes
                    .iter()
                    .any(|(other, kept)| *other == id || same_theme_name(&kept.name, &theme.name));
                if !taken {
                    self.themes.push((id, theme));
                }
            }
        }
        let highest = self
            .themes
            .iter()
            .map(|(id, _)| *id)
            .max()
            .map_or(0, |id| id + 1);
        let stored = root
            .get("next_id")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        self.next_id = stored.max(highest);
        let mut moved: BTreeMap<String, u64> = BTreeMap::new();
        if let Some(map) = root.get("overrides").and_then(serde_json::Value::as_object) {
            self.migrate_overrides(map, &mut moved);
        }
        if let Some(map) = root.get("uses").and_then(serde_json::Value::as_object) {
            for (key, count) in map.iter().take(MAX_THEMES + MAX_PROJECT_COUNTS + 2) {
                let Some(count) = count.as_u64().filter(|count| *count > 0) else {
                    continue;
                };
                // The count of an edited built-in follows its edit (#649).
                if let Some(user) = moved.get(key) {
                    *self.uses.entry(ThemeRef::User(*user).key()).or_insert(0) += count;
                } else if let Some(reference) = ThemeRef::from_key(key) {
                    self.uses.insert(reference.key(), count);
                }
            }
        }
    }

    /// Turns every override of a version 1 file into a user theme (#649).
    /// `moved` receives, by `builtin:<key>`, the id of the theme made.
    fn migrate_overrides(
        &mut self,
        map: &serde_json::Map<String, serde_json::Value>,
        moved: &mut BTreeMap<String, u64>,
    ) {
        let current = builtin_themes::KEYS
            .iter()
            .zip(builtin_themes::NAMES)
            .enumerate()
            .map(|(index, (key, name))| (*key, name, Some(index)));
        let removed = REMOVED_BUILT_INS
            .iter()
            .map(|(key, name)| (*key, *name, None));
        for (key, name, index) in current.chain(removed) {
            let Some(mut theme) = map
                .get(key)
                .and_then(serde_json::Value::as_str)
                .and_then(from_hex)
                .and_then(|bytes| stokesforge_persistence::decode_theme(&bytes).ok())
            else {
                continue;
            };
            if self.themes.len() >= MAX_THEMES {
                break;
            }
            theme.name = self.free_name(name);
            theme.id = None;
            theme.origin = ThemeOrigin::File;
            let id = self.next_id;
            self.next_id += 1;
            self.themes.push((id, theme));
            moved.insert(format!("builtin:{key}"), id);
            match index {
                Some(index) => self.migrated[index] = Some(id),
                None => self.migrated_removed = true,
            }
        }
    }

    /// `name`, or "name 2", "name 3"... when the library holds it already.
    fn free_name(&self, name: &str) -> String {
        let taken = |candidate: &str| {
            self.themes
                .iter()
                .any(|(_, kept)| same_theme_name(&kept.name, candidate))
        };
        if !taken(name) {
            return name.to_string();
        }
        (2..=MAX_THEMES + 2)
            .map(|n| format!("{name} {n}"))
            .find(|candidate| !taken(candidate))
            .unwrap_or_else(|| name.to_string())
    }

    /// The file the library is written to, if there is one.
    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// `Some(reason)` when no change can be written this session.
    pub fn read_only(&self) -> Option<&ReadOnlyReason> {
        self.read_only.as_ref()
    }

    // -- Reading -------------------------------------------------------------

    /// The built-in theme `index` of the catalogue: always the original, a
    /// built-in never changes (#649). `None` past the catalogue.
    pub fn builtin(&self, index: usize) -> Option<GraphTheme> {
        builtin_themes::original(index)
    }

    /// The user theme that took the place of the edit the user had made to the
    /// built-in `index` in a version 1 file (#649), for this session: the
    /// application points a preference that named the built-in at it.
    pub fn migrated_override(&self, index: usize) -> Option<u64> {
        self.migrated.get(index).copied().flatten()
    }

    /// The theme designated by `reference`, for a built-in or a user theme.
    /// A project theme is not stored here: `None`.
    pub fn get(&self, reference: &ThemeRef) -> Option<GraphTheme> {
        match reference {
            ThemeRef::Builtin(index) => self.builtin(*index),
            ThemeRef::User(id) => self
                .themes
                .iter()
                .find(|(other, _)| other == id)
                .map(|(_, theme)| theme.clone()),
            ThemeRef::Project(_) => None,
        }
    }

    /// Built-ins first (the catalogue order), then the user themes in creation
    /// order.
    pub fn entries(&self) -> Vec<ThemeEntry> {
        let builtins = (0..builtin_themes::COUNT).filter_map(|index| {
            Some(ThemeEntry {
                reference: ThemeRef::Builtin(index),
                theme: self.builtin(index)?,
                uses: self.uses_of(&ThemeRef::Builtin(index)),
            })
        });
        let users = self.themes.iter().map(|(id, theme)| ThemeEntry {
            reference: ThemeRef::User(*id),
            theme: theme.clone(),
            uses: self.uses_of(&ThemeRef::User(*id)),
        });
        builtins.chain(users).collect()
    }

    /// The tile order: Light and Dark **always first** (fixed, whatever their
    /// use), then every other theme, [`UserThemes::entries`] plus the themes of
    /// the open project (`project`, as [`ThemeRef::Project`]), most used first;
    /// equal counts keep the order built-ins (catalogue order), user themes
    /// (creation order), project themes.
    pub fn ranked(&self, project: &[GraphTheme]) -> Vec<ThemeEntry> {
        let mut all = self.entries();
        all.extend(project.iter().map(|theme| ThemeEntry {
            reference: ThemeRef::project(&theme.name),
            theme: theme.clone(),
            uses: self.uses_of(&ThemeRef::project(&theme.name)),
        }));
        let rest = all.split_off(PINNED_BUILTINS);
        let mut rest = rest;
        rest.sort_by_key(|entry| std::cmp::Reverse(entry.uses));
        all.extend(rest);
        all
    }

    /// Times `reference` was applied on this machine.
    pub fn uses_of(&self, reference: &ThemeRef) -> u64 {
        self.uses.get(&reference.key()).copied().unwrap_or(0)
    }

    /// Moves each time the library changes (a theme added, edited, renamed,
    /// deleted): a cache built from the
    /// library is valid while it holds.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The complete software theme `index` (#635): the original of the
    /// catalogue, never edited (#649).
    pub fn software(&self, index: usize) -> Option<GraphTheme> {
        builtin_themes::original(index)
    }

    // -- Writing -------------------------------------------------------------

    /// Adds `theme` (parts included) under its name, as a new user theme, and
    /// returns its id. The name is checked like every user theme's.
    pub fn add_theme(&mut self, mut theme: GraphTheme) -> Result<u64, UserThemeError> {
        self.writable()?;
        theme.name = self.checked_name(&theme.name, None)?;
        theme.id = None;
        theme.origin = ThemeOrigin::File;
        if self.themes.len() >= MAX_THEMES {
            return Err(UserThemeError::Full);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.themes.push((id, theme));
        self.write().map(|()| id)
    }

    /// Replaces the user theme `id` with `theme`, keeping its name, id and
    /// count.
    pub fn replace_theme(&mut self, id: u64, mut theme: GraphTheme) -> Result<(), UserThemeError> {
        self.writable()?;
        let entry = self
            .themes
            .iter_mut()
            .find(|(other, _)| *other == id)
            .ok_or(UserThemeError::Unknown)?;
        theme.name = entry.1.name.clone();
        theme.id = None;
        theme.origin = ThemeOrigin::File;
        entry.1 = theme;
        self.write()
    }

    fn writable(&self) -> Result<(), UserThemeError> {
        match self.read_only {
            Some(_) => Err(UserThemeError::ReadOnly),
            None => Ok(()),
        }
    }

    /// The name cut and checked against the library (`except`: the theme being
    /// renamed or overwritten).
    fn checked_name(&self, name: &str, except: Option<u64>) -> Result<String, UserThemeError> {
        let name: String = name.trim().chars().take(MAX_THEME_NAME_CHARS).collect();
        if name.is_empty() {
            return Err(UserThemeError::EmptyName);
        }
        let taken = self
            .themes
            .iter()
            .any(|(id, kept)| Some(*id) != except && same_theme_name(&kept.name, &name));
        if taken {
            return Err(UserThemeError::DuplicateName);
        }
        Ok(name)
    }

    /// Adds the style of `spec` as a new theme (data stripped by
    /// [`GraphTheme::capture`]) and returns its id.
    pub fn add_from_graph(&mut self, name: &str, spec: &PlotSpec) -> Result<u64, UserThemeError> {
        self.writable()?;
        let name = self.checked_name(name, None)?;
        if self.themes.len() >= MAX_THEMES {
            return Err(UserThemeError::Full);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.themes.push((id, GraphTheme::capture(name, spec)));
        self.write().map(|()| id)
    }

    /// Renames a user theme (its id and its use count stay).
    pub fn rename(&mut self, id: u64, name: &str) -> Result<(), UserThemeError> {
        self.writable()?;
        let name = self.checked_name(name, Some(id))?;
        let entry = self
            .themes
            .iter_mut()
            .find(|(other, _)| *other == id)
            .ok_or(UserThemeError::Unknown)?;
        entry.1.name = name;
        self.write()
    }

    /// Deletes a user theme and its use count.
    pub fn delete(&mut self, id: u64) -> Result<(), UserThemeError> {
        self.writable()?;
        let before = self.themes.len();
        self.themes.retain(|(other, _)| *other != id);
        if self.themes.len() == before {
            return Err(UserThemeError::Unknown);
        }
        self.uses.remove(&ThemeRef::User(id).key());
        self.write()
    }

    /// Replaces the style of a user theme with that of `spec`, keeping its
    /// name, id and count.
    pub fn overwrite_from_graph(&mut self, id: u64, spec: &PlotSpec) -> Result<(), UserThemeError> {
        self.writable()?;
        let entry = self
            .themes
            .iter_mut()
            .find(|(other, _)| *other == id)
            .ok_or(UserThemeError::Unknown)?;
        entry.1 = GraphTheme::capture(entry.1.name.clone(), spec);
        self.write()
    }

    /// Counts one application of `reference` (a project theme included).
    pub fn record_use(&mut self, reference: &ThemeRef) -> Result<(), UserThemeError> {
        self.writable()?;
        *self.uses.entry(reference.key()).or_insert(0) += 1;
        self.prune_project_counts();
        self.write()
    }

    /// Moves the use count of `from` to `to` (a renamed project theme keeps
    /// its rank). Nothing to move: nothing written.
    pub fn move_use(&mut self, from: &ThemeRef, to: &ThemeRef) -> Result<(), UserThemeError> {
        self.writable()?;
        let Some(count) = self.uses.remove(&from.key()) else {
            return Ok(());
        };
        *self.uses.entry(to.key()).or_insert(0) += count;
        self.write()
    }

    fn prune_project_counts(&mut self) {
        let mut projects: Vec<(String, u64)> = self
            .uses
            .iter()
            .filter(|(key, _)| key.starts_with("project:"))
            .map(|(key, count)| (key.clone(), *count))
            .collect();
        if projects.len() <= MAX_PROJECT_COUNTS {
            return;
        }
        projects.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        for (key, _) in projects.into_iter().skip(MAX_PROJECT_COUNTS) {
            self.uses.remove(&key);
        }
    }

    fn write(&mut self) -> Result<(), UserThemeError> {
        self.generation += 1;
        let Some(path) = &self.path else {
            return Ok(());
        };
        self.write_to(path).map_err(UserThemeError::Io)
    }

    fn write_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        let encode = |theme: &GraphTheme| {
            stokesforge_persistence::encode_theme(theme)
                .map(|bytes| to_hex(&bytes))
                .map_err(std::io::Error::other)
        };
        let mut themes = Vec::new();
        for (id, theme) in &self.themes {
            themes.push(serde_json::json!({ "id": id, "data": encode(theme)? }));
        }
        let document = serde_json::json!({
            "version": FILE_VERSION,
            "next_id": self.next_id,
            "themes": themes,
            "uses": self.uses,
        });
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_string(&document).map_err(std::io::Error::other)?;
        // Atomic: a reader never sees a truncated file.
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
    }
}

/// The file name in the configuration folder.
pub const FILE_NAME: &str = "user_themes.json";

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::PlotSpec;

    fn temp() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temporary folder");
        let path = dir.path().join("config").join(FILE_NAME);
        (dir, path)
    }

    fn styled(background: &str) -> PlotSpec {
        let mut spec = PlotSpec::empty("g");
        spec.background = background.into();
        spec
    }

    #[test]
    fn the_library_survives_a_restart() {
        let (_dir, path) = temp();
        let mut library = UserThemes::load_from(Some(path.clone()));
        let id = library
            .add_from_graph("Poster", &styled("#102030"))
            .expect("add");
        library.record_use(&ThemeRef::User(id)).expect("use");
        library
            .record_use(&ThemeRef::project("Fig A"))
            .expect("use");
        let reread = UserThemes::load_from(Some(path));
        let theme = reread.get(&ThemeRef::User(id)).expect("kept");
        assert_eq!(theme.name, "Poster");
        assert_eq!(theme.style.background, "#102030");
        assert_eq!(reread.uses_of(&ThemeRef::User(id)), 1);
        assert_eq!(reread.uses_of(&ThemeRef::project(" fig a ")), 1);
    }

    #[test]
    fn a_corrupt_or_hostile_file_gives_an_empty_library() {
        for content in [
            "{ not json".to_string(),
            "[1,2]".to_string(),
            r#"{"themes":[]}"#.to_string(),
            r#"{"version":1,"themes":[{"id":1,"data":"zz"},{"id":"x"},7],"overrides":{"light":"00"},"uses":{"user:q":3,"":1}}"#.to_string(),
        ] {
            let (_dir, path) = temp();
            std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            std::fs::write(&path, content).expect("write");
            let library = UserThemes::load_from(Some(path));
            assert!(library.read_only().is_none());
            assert_eq!(
                library.entries().len(),
                builtin_themes::COUNT,
                "built-ins only"
            );
        }
    }

    #[test]
    fn a_newer_version_is_neither_read_nor_overwritten() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        let newer = r#"{"version":99,"themes":[],"future":true}"#;
        std::fs::write(&path, newer).expect("write");
        let mut library = UserThemes::load_from(Some(path.clone()));
        assert_eq!(library.read_only(), Some(&ReadOnlyReason::NewerVersion(99)));
        assert!(matches!(
            library.add_from_graph("A", &styled("#111111")),
            Err(UserThemeError::ReadOnly)
        ));
        assert!(matches!(
            library.record_use(&ThemeRef::Builtin(0)),
            Err(UserThemeError::ReadOnly)
        ));
        assert_eq!(std::fs::read_to_string(&path).expect("read"), newer);
    }

    #[test]
    fn the_ranking_follows_the_use_counts() {
        let mut library = UserThemes::load_from(None);
        let a = library.add_from_graph("A", &styled("#111111")).expect("a");
        let b = library.add_from_graph("B", &styled("#222222")).expect("b");
        let project = [GraphTheme::capture("Mine", &styled("#333333"))];
        let order = |library: &UserThemes| -> Vec<String> {
            library
                .ranked(&project)
                .iter()
                .map(|entry| entry.theme.name.clone())
                .collect()
        };
        let tail = |library: &UserThemes| order(library)[builtin_themes::COUNT..].to_vec();
        assert_eq!(order(&library)[..2], ["Light", "Dark"]);
        assert_eq!(
            order(&library)[2..builtin_themes::COUNT],
            builtin_themes::NAMES[2..],
            "ties keep the catalogue order"
        );
        assert_eq!(tail(&library), ["A", "B", "Mine"]);
        library.record_use(&ThemeRef::User(b)).expect("use");
        library.record_use(&ThemeRef::project("mine")).expect("use");
        library.record_use(&ThemeRef::project("mine")).expect("use");
        library
            .record_use(&ThemeRef::Builtin(4))
            .expect("use a new built-in");
        let ranked = order(&library);
        assert_eq!(ranked[..5], ["Light", "Dark", "Mine", "Slides Dark", "B"]);
        assert_eq!(
            ranked[5], "Article",
            "a tie keeps built-ins before user themes"
        );
        library.delete(b).expect("delete");
        assert_eq!(library.uses_of(&ThemeRef::User(b)), 0);
        let _ = a;
    }

    #[test]
    fn names_are_unique_ignoring_case_and_ids_are_not_reused() {
        let mut library = UserThemes::load_from(None);
        let a = library
            .add_from_graph("Poster", &styled("#111111"))
            .expect("a");
        assert!(matches!(
            library.add_from_graph(" poster ", &styled("#222222")),
            Err(UserThemeError::DuplicateName)
        ));
        // The name of a built-in is free (#649): the user's own "light".
        library
            .add_from_graph("light", &styled("#222222"))
            .expect("a built-in's name is allowed");
        assert!(matches!(
            library.add_from_graph("  ", &styled("#222222")),
            Err(UserThemeError::EmptyName)
        ));
        library
            .rename(a, "Poster")
            .expect("same name is the theme's own");
        library.delete(a).expect("delete");
        let b = library
            .add_from_graph("Next", &styled("#333333"))
            .expect("b");
        assert_ne!(a, b);
    }

    #[test]
    fn a_library_without_a_file_keeps_changes_in_memory() {
        let mut library = UserThemes::load_from(None);
        let id = library
            .add_from_graph("A", &styled("#111111"))
            .expect("add");
        assert!(library.get(&ThemeRef::User(id)).is_some());
    }

    #[test]
    fn theme_keys_round_trip() {
        for reference in [
            ThemeRef::Builtin(1),
            ThemeRef::Builtin(4),
            ThemeRef::User(12),
            ThemeRef::project("Fig A"),
        ] {
            assert_eq!(ThemeRef::from_key(&reference.key()), Some(reference));
        }
        assert_eq!(ThemeRef::from_key("builtin:nope"), None);
        assert_eq!(ThemeRef::from_key("user:x"), None);
    }

    #[test]
    fn light_and_dark_stay_first_with_no_use_while_another_theme_has_many() {
        let mut library = UserThemes::load_from(None);
        let mine = library
            .add_from_graph("Mine", &styled("#111111"))
            .expect("add");
        for _ in 0..50 {
            library.record_use(&ThemeRef::User(mine)).expect("use");
            library.record_use(&ThemeRef::Builtin(4)).expect("use");
        }
        library.record_use(&ThemeRef::User(mine)).expect("use");
        let ranked = library.ranked(&[]);
        assert_eq!(ranked[0].reference, ThemeRef::Builtin(0));
        assert_eq!(ranked[1].reference, ThemeRef::Builtin(1));
        assert_eq!(ranked[0].uses + ranked[1].uses, 0);
        assert_eq!(
            ranked[2].reference,
            ThemeRef::User(mine),
            "most used of the rest"
        );
        assert_eq!(ranked[3].reference, ThemeRef::Builtin(4));
    }

    /// A file as version 1 wrote it: user themes plus overrides keyed by the
    /// built-in's stable key, each a theme with the given background.
    fn v1_file(path: &std::path::Path, overrides: &[(&str, &str)], uses: &[(&str, u64)]) {
        let hex = |name: &str, background: &str| {
            to_hex(
                &stokesforge_persistence::encode_theme(&GraphTheme::capture(
                    name,
                    &styled(background),
                ))
                .expect("encode"),
            )
        };
        let mut over = serde_json::Map::new();
        for (key, background) in overrides {
            over.insert((*key).to_string(), hex(key, background).into());
        }
        let mut used = serde_json::Map::new();
        for (key, count) in uses {
            used.insert((*key).to_string(), (*count).into());
        }
        let document = serde_json::json!({
            "version": 1,
            "next_id": 4,
            "themes": [ { "id": 3, "data": hex("Poster", "#010101") } ],
            "overrides": over,
            "uses": used,
        });
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, document.to_string()).expect("write");
    }

    /// #649: a version 1 file whose overrides edited Light and Dark opens with
    /// the originals back in the catalogue and the edits as user themes named
    /// Light and Dark (nothing lost), the use count follows the edit, and the
    /// file is rewritten at version 2 with no overrides (an older build then
    /// reads it read-only). Witness: dropping the overrides at read loses the
    /// user themes; leaving the file at version 1 fails the version assertion.
    #[test]
    fn a_version_1_override_becomes_a_user_theme_and_the_file_is_rewritten() {
        let (_dir, path) = temp();
        v1_file(
            &path,
            &[("light", "#eeeeee"), ("dark", "#222222")],
            &[("builtin:dark", 4), ("builtin:article", 2), ("user:3", 1)],
        );
        let library = UserThemes::load_from(Some(path.clone()));
        assert_eq!(
            library.builtin(0).expect("light"),
            builtin_themes::original(0).expect("light"),
            "the original is back"
        );
        let light = library.migrated_override(0).expect("light migrated");
        let dark = library.migrated_override(1).expect("dark migrated");
        assert_eq!(library.migrated_override(2), None);
        let theme = library.get(&ThemeRef::User(light)).expect("user Light");
        assert_eq!(theme.name, "Light");
        assert_eq!(theme.style.background, "#eeeeee");
        assert_eq!(
            library
                .get(&ThemeRef::User(dark))
                .expect("Dark")
                .style
                .background,
            "#222222"
        );
        assert_eq!(library.uses_of(&ThemeRef::User(dark)), 4, "the count moved");
        assert_eq!(library.uses_of(&ThemeRef::Builtin(1)), 0);
        assert_eq!(library.uses_of(&ThemeRef::Builtin(2)), 2, "unedited: stays");
        assert!(library.get(&ThemeRef::User(3)).is_some(), "Poster stays");
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("file")).expect("json");
        assert_eq!(json["version"], 2);
        assert!(json.get("overrides").is_none());
        // Read again: the same two user themes, nothing migrated twice.
        let again = UserThemes::load_from(Some(path));
        assert_eq!(again.migrated_override(0), None);
        assert_eq!(
            again.get(&ThemeRef::User(light)).expect("kept").name,
            "Light"
        );
        assert_eq!(again.entries().len(), builtin_themes::COUNT + 3);
    }

    /// #649: the overrides of the six removed built-ins are kept as user
    /// themes under their old English names, and a taken name gets a number.
    /// Witness: skipping the removed keys loses them; no numbering fails on
    /// the second "Light".
    #[test]
    fn the_overrides_of_the_removed_built_ins_become_user_themes_too() {
        let (_dir, path) = temp();
        v1_file(
            &path,
            &[
                ("light", "#eeeeee"),
                ("publication", "#aa0000"),
                ("kinetics", "#00aa00"),
            ],
            &[("builtin:publication", 7), ("builtin:fit-residuals", 3)],
        );
        // A user theme already named "Light": the migrated one is "Light 2".
        let text = std::fs::read_to_string(&path).expect("file");
        let mut json: serde_json::Value = serde_json::from_str(&text).expect("json");
        let hex = to_hex(
            &stokesforge_persistence::encode_theme(&GraphTheme::capture(
                "light",
                &styled("#123456"),
            ))
            .expect("encode"),
        );
        json["themes"]
            .as_array_mut()
            .expect("themes")
            .push(serde_json::json!({ "id": 9, "data": hex }));
        std::fs::write(&path, json.to_string()).expect("write");
        let library = UserThemes::load_from(Some(path));
        let names: Vec<String> = library
            .entries()
            .into_iter()
            .filter(|entry| matches!(entry.reference, ThemeRef::User(_)))
            .map(|entry| entry.theme.name)
            .collect();
        assert_eq!(
            names,
            ["Poster", "light", "Light 2", "Publication", "Kinetics"]
        );
        let publication = library
            .entries()
            .into_iter()
            .find(|entry| entry.theme.name == "Publication")
            .expect("Publication");
        assert_eq!(publication.uses, 7, "its count followed");
        assert!(ThemeRef::from_key("builtin:publication").is_none());
        assert!(!library.ranked(&[]).iter().any(|entry| matches!(
            &entry.reference,
            ThemeRef::Builtin(_)
        ) && entry
            .theme
            .name
            .contains("Publication")));
    }

    /// #649: a user theme may carry the name of a built-in, on the library and
    /// when a file is read (it used to be refused and dropped). Witness: the
    /// old name check in `checked_name` or at read fails.
    #[test]
    fn a_user_theme_may_carry_the_name_of_a_built_in() {
        let (_dir, path) = temp();
        let mut library = UserThemes::load_from(Some(path.clone()));
        for name in builtin_themes::NAMES {
            library
                .add_from_graph(name, &styled("#111111"))
                .unwrap_or_else(|err| panic!("{name}: {err}"));
        }
        let reread = UserThemes::load_from(Some(path));
        assert_eq!(
            reread.entries().len(),
            builtin_themes::COUNT * 2,
            "every one was kept at read"
        );
        assert!(matches!(
            library.add_from_graph("ARTICLE", &styled("#111111")),
            Err(UserThemeError::DuplicateName)
        ));
    }
}
