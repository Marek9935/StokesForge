//! The Python an extension runs in, prepared by `uv` (#638, a trial).
//!
//! An extension runs **only** in a Python that StokesForge's own `uv` installed
//! and manages: never a system Python, never a program found through `PATH`,
//! never an interpreter the user picked. This module has no UI and no process
//! of its own beyond uv's; it answers three questions.
//!
//! 1. **Where is uv?** [`find_uv`]: the variable `STOKESFORGE_UV` (an absolute
//!    path: development and tests), then `uv[.exe]` next to the executable
//!    (the future packages), then, in a build made from the repository, the
//!    file the script `scripts/uv-vendor.sh` vendored under `vendor/uv/`.
//! 2. **What does the extension need?** [`merged_block`] reads the PEP 723
//!    `# /// script` block of the file (`requires-python`, `dependencies`).
//!    No block: `>=3.12` with numpy and scipy. A block always gets numpy (the
//!    child imports it).
//! 3. **How is it built?** [`UvEnvironment::prepare`] writes a **proxy
//!    script** holding only the merged block under the runtime folder (its name
//!    is a hash of the block, so environments are keyed by dependency set and
//!    nothing is ever written next to the extension), then runs two uv
//!    commands: `uv sync --script <proxy>` (builds or reuses the environment,
//!    downloads Python and packages on first use) and `uv python find --script
//!    <proxy>` (prints the environment's interpreter). The caller then starts
//!    that interpreter itself ([`crate::launch::Launcher::python_child`]),
//!    because `uv run` would keep Python as a child of uv: the death with the
//!    host would not reach it, and uv's output would share its channel.
//!
//! 4. **Offline first (#641).** The packages carry a *python-dist* folder
//!    ([`find_python_dist`]): the default Python (a python-build-standalone
//!    archive) and the numpy and scipy wheels. A build first tries to be
//!    satisfied by it alone: `uv python install` reads the archive through a
//!    `file://` mirror, then `uv sync --offline --no-index --find-links
//!    <dist>/wheels` never touches the network. A block whose needs the
//!    shipped set does not meet (another package, a newer Python) makes that
//!    attempt fail, and the build starts again as before, with the network.
//!
//!    **The default block pins what ships (#641).** With a python-dist folder,
//!    the default block (console, CLI, block-less extensions) is
//!    `requires-python = "==<python-version>"` plus `numpy==` and `scipy==` the
//!    versions of the shipped wheels, so an environment an online run built
//!    earlier (a newer Python or numpy) is never reused: the pinned block has
//!    its own proxy hash and is built offline from the shipped set. Without a
//!    python-dist folder the default stays unpinned. A block of an extension
//!    is never pinned.
//!
//! uv is started tied to the host ([`crate::launch::spawn_tied`]) and polled:
//! a [`Cancel`] (raised when the panel of the extension is closed) kills it.
//!
//! uv runs with `--no-config`, `--managed-python`, its cache, its Pythons and
//! no executable shims under the folder the caller gives (`<data>/python/`),
//! (its `XDG_DATA_HOME` too: it writes a lock file there) and every other
//! `UV_*` and `PYTHON*` variable removed. Its output goes to
//! the log file of the extension.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// `requires-python` of an extension without a block.
pub const DEFAULT_REQUIRES_PYTHON: &str = ">=3.12";

/// Dependencies of an extension without a block.
pub const BASE_DEPENDENCIES: [&str; 2] = ["numpy", "scipy"];

/// Variable that gives the absolute path of uv (development and tests).
pub const UV_VARIABLE: &str = "STOKESFORGE_UV";

/// Variable that gives the absolute path of the python-dist folder
/// (development and tests).
pub const PYTHON_DIST_VARIABLE: &str = "STOKESFORGE_PYTHON_DIST";

/// A flag raised to end a preparation: uv is killed. Cheap to clone; the
/// clones share the flag.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A flag nobody raises.
    pub fn never() -> Self {
        Cancel::default()
    }

    /// Raises the flag.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether the flag was raised.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Why the `# /// script` block of a file cannot be used. Raw English (it goes
/// to the log of the extension, never to a dialog).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BlockError {
    /// Two `# /// script` blocks.
    #[error("the file holds two `# /// script` blocks")]
    Two,
    /// The block has no closing `# ///`.
    #[error("the `# /// script` block is not closed by a `# ///` line")]
    Unclosed,
    /// The content is not TOML.
    #[error("the `# /// script` block is not valid TOML: {0}")]
    Toml(String),
    /// A field has the wrong type.
    #[error("`{field}` of the `# /// script` block must be {expected}")]
    Field {
        /// The key.
        field: &'static str,
        /// What it must be.
        expected: &'static str,
    },
}

/// A comment line of a block: `#` alone, or `# ` and text.
fn is_block_line(line: &str) -> bool {
    line == "#" || line.starts_with("# ")
}

/// The TOML text inside the `# /// script` block of `source`, as PEP 723's
/// reference reads it: every line is anchored (the opening is a whole line
/// `# /// script`, the lines of the block start with `#`, the **last** `# ///`
/// of that run of comment lines closes it), so the text of a string literal or
/// an indented comment never opens a block. `None` without a block.
fn block_text(source: &str) -> Result<Option<String>, BlockError> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found: Option<String> = None;
    let mut index = 0;
    while index < lines.len() {
        if lines[index] != "# /// script" {
            index += 1;
            continue;
        }
        let mut end = index + 1;
        let mut close = None;
        while end < lines.len() && is_block_line(lines[end]) {
            if lines[end] == "# ///" {
                close = Some(end);
            }
            end += 1;
        }
        let Some(close) = close else {
            return Err(BlockError::Unclosed);
        };
        if found.is_some() {
            return Err(BlockError::Two);
        }
        let content: Vec<&str> = lines[index + 1..close]
            .iter()
            .map(|line| line.strip_prefix("# ").unwrap_or(""))
            .collect();
        found = Some(content.join("\n"));
        index = close + 1;
    }
    Ok(found)
}

/// The name of a requirement, normalised (PEP 503) and cut before its extras,
/// version or marker.
fn requirement_name(requirement: &str) -> String {
    requirement
        .trim()
        .chars()
        .take_while(|c| !" ;[<>=!~@(".contains(*c))
        .map(|c| match c {
            '_' | '.' => '-',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}

/// The merged block of `source`: its `requires-python` and dependencies, with
/// numpy added when absent, or the defaults without a block. The text is a
/// complete `# /// script` block ending with a newline: the content of the
/// proxy script, and what names the environment.
pub fn merged_block(source: &str) -> Result<String, BlockError> {
    let (requires, mut dependencies) = match block_text(source)? {
        None => (
            DEFAULT_REQUIRES_PYTHON.to_string(),
            BASE_DEPENDENCIES.map(String::from).to_vec(),
        ),
        Some(text) => {
            let table: toml::Table = text
                .parse()
                .map_err(|err: toml::de::Error| BlockError::Toml(err.message().to_string()))?;
            let requires = match table.get("requires-python") {
                None => DEFAULT_REQUIRES_PYTHON.to_string(),
                Some(toml::Value::String(text)) => text.clone(),
                Some(_) => {
                    return Err(BlockError::Field {
                        field: "requires-python",
                        expected: "a string",
                    })
                }
            };
            let dependencies = match table.get("dependencies") {
                None => Vec::new(),
                Some(toml::Value::Array(items)) => items
                    .iter()
                    .map(|item| item.as_str().map(String::from))
                    .collect::<Option<Vec<_>>>()
                    .ok_or(BlockError::Field {
                        field: "dependencies",
                        expected: "a list of strings",
                    })?,
                Some(_) => {
                    return Err(BlockError::Field {
                        field: "dependencies",
                        expected: "a list of strings",
                    })
                }
            };
            (requires, dependencies)
        }
    };
    if !dependencies
        .iter()
        .any(|requirement| requirement_name(requirement) == "numpy")
    {
        dependencies.insert(0, "numpy".to_string());
    }
    Ok(render_block(&requires, &dependencies))
}

/// The dependencies the PEP 723 block of `source` declares, as written, in
/// order (#641: the confirmation before a first open lists them). Empty
/// without a block, without dependencies, or when the block is invalid (the
/// failure then shows when the environment is built). Nothing is added: numpy,
/// which the merged block always gets, is listed only if the file writes it.
pub fn declared_dependencies(source: &str) -> Vec<String> {
    let Ok(Some(text)) = block_text(source) else {
        return Vec::new();
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    if !matches!(
        table.get("requires-python"),
        None | Some(toml::Value::String(_))
    ) {
        return Vec::new();
    }
    match table.get("dependencies") {
        Some(toml::Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(String::from))
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// What an extension file asks of its environment (#641): the proxy name, the
/// Python it needs and its packages, as the merged block says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    /// The environment's id, `env-<16 hex digits>`: the stem of its proxy
    /// script and the start of its folder name in uv's cache.
    pub id: String,
    /// `requires-python` of the merged block.
    pub requires_python: String,
    /// The dependencies of the merged block (numpy always included).
    pub dependencies: Vec<String>,
    /// Does the file carry a PEP 723 block at all?
    pub has_block: bool,
}

/// The id of the environment of a merged `block`.
fn block_id(block: &str) -> String {
    format!("env-{:016x}", hash(block))
}

/// Describes the environment of the extension whose text is `source`. A block
/// that cannot be read is an error (the text says why, in English).
pub fn describe_source(source: &str) -> Result<Described, String> {
    let has_block = matches!(block_text(source), Ok(Some(_)));
    let block = merged_block(source).map_err(|err| err.to_string())?;
    let table = block
        .parse::<toml::Table>()
        .map_err(|err| err.to_string())?;
    let requires_python = table
        .get("requires-python")
        .and_then(toml::Value::as_str)
        .unwrap_or(DEFAULT_REQUIRES_PYTHON)
        .to_string();
    Ok(Described {
        id: block_id(&block),
        requires_python,
        dependencies: declared_dependencies(&block),
        has_block,
    })
}

/// A TOML basic string (JSON escapes are valid TOML ones).
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn render_block(requires: &str, dependencies: &[String]) -> String {
    let mut text = String::from("# /// script\n");
    text.push_str(&format!("# requires-python = {}\n", quoted(requires)));
    text.push_str("# dependencies = [\n");
    for dependency in dependencies {
        text.push_str(&format!("#   {},\n", quoted(dependency)));
    }
    text.push_str("# ]\n# ///\n");
    text
}

/// FNV-1a: stable across builds and platforms.
fn hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Where uv is, never through `PATH`: `variable` (the value of
/// [`UV_VARIABLE`]) if it is an absolute path to a file, else `uv[.exe]` in
/// `exe_dir`, else `vendored` if it is a file.
pub fn find_uv_from(
    variable: Option<OsString>,
    exe_dir: Option<&Path>,
    vendored: &Path,
) -> Option<PathBuf> {
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    let from_variable = variable
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file());
    from_variable
        .or_else(|| {
            exe_dir
                .map(|dir| dir.join(name))
                .filter(|path| path.is_file())
        })
        .or_else(|| vendored.is_file().then(|| vendored.to_path_buf()))
}

/// [`find_uv_from`] for this process: its environment, its executable and the
/// `vendor/uv/` of the repository this binary was built from (the path is
/// fixed at compile time and used only if the file exists).
pub fn find_uv() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    let vendored = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/uv")
        .join(name);
    find_uv_from(std::env::var_os(UV_VARIABLE), exe_dir.as_deref(), &vendored)
}

/// A python-dist folder: the file `python-version` (the exact version of the
/// archive under `python/`) and the `wheels/` folder.
fn is_python_dist(folder: &Path) -> bool {
    folder.join("python-version").is_file() && folder.join("wheels").is_dir()
}

/// Where the python-dist folder is, never through `PATH`: `variable` (the value
/// of [`PYTHON_DIST_VARIABLE`], an absolute path), else `python-dist/` in
/// `exe_dir`, else `vendored`; the first that is a python-dist folder.
pub fn find_python_dist_from(
    variable: Option<OsString>,
    exe_dir: Option<&Path>,
    vendored: &Path,
) -> Option<PathBuf> {
    let from_variable = variable
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && is_python_dist(path));
    from_variable
        .or_else(|| {
            exe_dir
                .map(|dir| dir.join("python-dist"))
                .filter(|path| is_python_dist(path))
        })
        .or_else(|| is_python_dist(vendored).then(|| vendored.to_path_buf()))
}

/// [`find_python_dist_from`] for this process, like [`find_uv`]: the folder
/// `scripts/python-dist-vendor.sh` fetched under `vendor/uv/python-dist/`.
pub fn find_python_dist() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let vendored = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/uv/python-dist");
    find_python_dist_from(
        std::env::var_os(PYTHON_DIST_VARIABLE),
        exe_dir.as_deref(),
        &vendored,
    )
}

/// What a python-dist folder ships, as the pins of the default block: the
/// `requires-python` (`==<python-version>`) and `numpy==<v>`, `scipy==<v>` read
/// from the wheel file names under `wheels/` (one source of truth with the
/// wheels themselves, which `scripts/python-dist-vendor.sh` checks against
/// `vendor/uv/test-requirements.txt`). `None` if one is missing.
fn shipped_pins(dist: &Path) -> Option<(String, Vec<String>)> {
    let version = std::fs::read_to_string(dist.join("python-version")).ok()?;
    let version = version.trim();
    if version.is_empty() {
        return None;
    }
    let mut found: [Option<String>; 2] = [None, None];
    for entry in std::fs::read_dir(dist.join("wheels")).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut parts = name.split('-');
        if let (Some(package), Some(wheel_version)) = (parts.next(), parts.next()) {
            if let Some(index) = BASE_DEPENDENCIES.iter().position(|d| *d == package) {
                found[index] = Some(wheel_version.to_string());
            }
        }
    }
    let [Some(numpy), Some(scipy)] = found else {
        return None;
    };
    Some((
        format!("=={version}"),
        vec![format!("numpy=={numpy}"), format!("scipy=={scipy}")],
    ))
}

/// The `file://` URL of a folder (uv's mirror syntax): `/` separators, every
/// byte outside the unreserved set and `/` percent-encoded, a Windows drive
/// letter kept (`file:///C:/Program%20Files/...`).
pub fn file_url(folder: &Path) -> String {
    let text = folder.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    if !text.starts_with('/') {
        url.push('/');
    }
    for (index, byte) in text.bytes().enumerate() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/')
            || (byte == b':' && index == 1);
        if keep {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// uv and the folders it works in.
#[derive(Debug, Clone)]
pub struct UvEnvironment {
    uv: PathBuf,
    root: PathBuf,
    python_dist: Option<PathBuf>,
}

impl UvEnvironment {
    /// uv at `uv` (absolute), everything it writes under `root`
    /// (`<root>/cache`, `<root>/install`; the runtime files in
    /// `<root>/runtime`).
    pub fn new(uv: impl Into<PathBuf>, root: impl Into<PathBuf>) -> Self {
        UvEnvironment {
            uv: uv.into(),
            root: root.into(),
            python_dist: None,
        }
    }

    /// The same, with the python-dist folder to try before the network.
    #[must_use]
    pub fn with_python_dist(mut self, python_dist: Option<PathBuf>) -> Self {
        self.python_dist = python_dist;
        self
    }

    /// Where the embedded Python package and the proxy scripts are written.
    pub fn runtime_dir(&self) -> PathBuf {
        self.root.join("runtime")
    }

    /// The folder everything uv and StokesForge write for Python lives in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The id ([`Described::id`]) of the **default** environment: the one the
    /// console, the CLI and every extension with no block use
    /// ([`Self::prepare_default`]). One id, pinned when a base set ships.
    /// Never removed. A list, so the callers keep one shape.
    pub fn default_ids(&self) -> Vec<String> {
        self.default_block()
            .map(|block| vec![block_id(&block)])
            .unwrap_or_default()
    }

    /// [`describe_source`], with the environment this one really gives a file
    /// with no block: the default block (pinned with a shipped base set).
    pub fn describe(&self, source: &str) -> Result<Described, String> {
        let mut described = describe_source(source)?;
        if !described.has_block {
            let block = self.default_block()?;
            described.id = block_id(&block);
            if let Some(table) = block_text(&block)
                .ok()
                .flatten()
                .and_then(|text| text.parse::<toml::Table>().ok())
            {
                if let Some(requires) = table.get("requires-python").and_then(toml::Value::as_str) {
                    described.requires_python = requires.to_string();
                }
            }
            described.dependencies = declared_dependencies(&block);
        }
        Ok(described)
    }

    /// `uv cache prune`: drops what uv's cache holds that nothing refers to
    /// any more (#641). uv's output is appended to `log`.
    pub fn prune_cache(&self, log: &Path) -> Result<(), String> {
        std::fs::create_dir_all(self.runtime_dir())
            .map_err(|err| format!("cannot create {}: {err}", self.runtime_dir().display()))?;
        let (status, _) = self.run(
            self.command().args(["cache", "prune"]),
            log,
            &Cancel::never(),
        )?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("uv could not prune its cache ({status})"))
        }
    }

    /// The proxy script of a merged block.
    fn proxy_path(&self, block: &str) -> PathBuf {
        self.runtime_dir()
            .join("envs")
            .join(format!("env-{:016x}.py", hash(block)))
    }

    /// uv with the controlled environment (see the module documentation).
    fn command(&self) -> Command {
        let mut command = Command::new(&self.uv);
        for (name, _) in std::env::vars_os() {
            let upper = name.to_string_lossy().to_ascii_uppercase();
            if upper.starts_with("PYTHON") || upper.starts_with("UV_") {
                command.env_remove(&name);
            }
        }
        command
            .env("UV_CACHE_DIR", self.root.join("cache"))
            .env("UV_PYTHON_INSTALL_DIR", self.root.join("install"))
            .env("UV_PYTHON_INSTALL_BIN", "0")
            .env("UV_PYTHON_DOWNLOADS", "automatic")
            // uv keeps a credential-store lock under `$XDG_DATA_HOME/uv`: keep it ours.
            .env("XDG_DATA_HOME", self.root.join("xdg-data"))
            .current_dir(self.runtime_dir())
            .stdin(Stdio::null())
            .arg("--no-config")
            .args(["--color", "never", "--no-progress"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    }

    /// Builds (or reuses) the environment of `extension` and returns its
    /// interpreter, an absolute path. uv's output is **appended** to `log`.
    /// May take minutes on first use when the network is needed.
    pub fn prepare(&self, extension: &Path, log: &Path) -> Result<PathBuf, String> {
        self.prepare_cancellable(extension, log, &Cancel::never())
    }

    /// [`Self::prepare`], ended (uv killed) when `cancel` is raised.
    pub fn prepare_cancellable(
        &self,
        extension: &Path,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<PathBuf, String> {
        let source = std::fs::read_to_string(extension)
            .map_err(|err| format!("cannot read {}: {err}", extension.display()))?;
        // No block: exactly the console's default (same proxy, same pins).
        let block = if matches!(block_text(&source), Ok(None)) {
            self.default_block()?
        } else {
            merged_block(&source).map_err(|err| err.to_string())?
        };
        self.prepare_block(&block, log, cancel)
    }

    /// The environment of the **default block** (numpy and scipy, no
    /// `requires-python` beyond [`DEFAULT_REQUIRES_PYTHON`]): the very one an
    /// extension with no PEP 723 block gets, because the proxy script is named
    /// after the block. The script console, `stokesforge-cli run` and the
    /// block-less extensions therefore share **one** environment (#639).
    pub fn prepare_default(&self, log: &Path) -> Result<PathBuf, String> {
        self.prepare_block(&self.default_block()?, log, &Cancel::never())
    }

    /// The default block: with a shipped base set, exactly what ships (Python
    /// and numpy and scipy pinned, see [`shipped_pins`]), else the unpinned
    /// [`merged_block`] of no block.
    fn default_block(&self) -> Result<String, String> {
        if let Some((requires, dependencies)) = self.python_dist.as_deref().and_then(shipped_pins) {
            return Ok(render_block(&requires, &dependencies));
        }
        merged_block("").map_err(|err| err.to_string())
    }

    /// Builds (or reuses) the environment of a merged block.
    fn prepare_block(&self, block: &str, log: &Path, cancel: &Cancel) -> Result<PathBuf, String> {
        let proxy = self.proxy_path(block);
        let folder = proxy.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&folder)
            .map_err(|err| format!("cannot create {}: {err}", folder.display()))?;
        if std::fs::read_to_string(&proxy).ok().as_deref() != Some(block) {
            std::fs::write(&proxy, block)
                .map_err(|err| format!("cannot write {}: {err}", proxy.display()))?;
        }
        let mut note = append_to(log)?;
        let _ = writeln!(
            note,
            "[stokesforge] preparing the Python environment with {}\n{block}",
            self.uv.display()
        );
        drop(note);

        if let Some(dist) = &self.python_dist {
            match self.build_offline(dist, &proxy, log, cancel) {
                Ok(interpreter) => return Ok(interpreter),
                Err(_) if cancel.is_cancelled() => return Err(CANCELLED.into()),
                Err(reason) => {
                    let mut note = append_to(log)?;
                    let _ = writeln!(
                        note,
                        "[stokesforge] the shipped Python and packages are not enough ({reason}); using the network"
                    );
                }
            }
        }
        let synced = self.run(
            self.command()
                .args(["sync", "--managed-python", "--script"])
                .arg(&proxy),
            log,
            cancel,
        )?;
        if !synced.0.success() {
            return Err(format!("uv could not build the environment ({})", synced.0));
        }
        self.find_interpreter(&proxy, log, cancel)
    }

    /// The build that needs no network: the shipped Python archive through a
    /// `file://` mirror, the shipped wheels as the only package source.
    fn build_offline(
        &self,
        dist: &Path,
        proxy: &Path,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<PathBuf, String> {
        let version = std::fs::read_to_string(dist.join("python-version"))
            .map_err(|err| format!("cannot read python-version: {err}"))?;
        let version = version.trim();
        let installed = self.run(
            self.command()
                .env("UV_PYTHON_INSTALL_MIRROR", file_url(&dist.join("python")))
                .args(["python", "install", "--managed-python", version]),
            log,
            cancel,
        )?;
        if !installed.0.success() {
            return Err(format!(
                "uv could not install Python {version} ({})",
                installed.0
            ));
        }
        let synced = self.run(
            self.command()
                .args(["sync", "--offline", "--no-index", "--find-links"])
                .arg(dist.join("wheels"))
                .args(["--managed-python", "--script"])
                .arg(proxy),
            log,
            cancel,
        )?;
        if !synced.0.success() {
            return Err(format!("uv could not build the environment ({})", synced.0));
        }
        self.find_interpreter(proxy, log, cancel)
    }

    fn find_interpreter(
        &self,
        proxy: &Path,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<PathBuf, String> {
        let (status, printed) = self.run_capturing(
            self.command()
                .args(["python", "find", "--managed-python", "--script"])
                .arg(proxy),
            log,
            cancel,
        )?;
        if !status.success() {
            return Err(format!("uv could not find the interpreter ({status})"));
        }
        let printed = String::from_utf8_lossy(&printed);
        let interpreter = PathBuf::from(printed.trim());
        if !interpreter.is_absolute() || !interpreter.is_file() {
            return Err(format!(
                "uv printed no usable interpreter: {:?}",
                printed.trim()
            ));
        }
        Ok(interpreter)
    }

    /// Runs uv with its output appended to `log`.
    fn run(
        &self,
        command: &mut Command,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<(ExitStatus, Vec<u8>), String> {
        command.stdout(append_to(log)?).stderr(append_to(log)?);
        self.wait(command, cancel)
    }

    /// Runs uv with its standard output captured (stderr in `log`).
    fn run_capturing(
        &self,
        command: &mut Command,
        log: &Path,
        cancel: &Cancel,
    ) -> Result<(ExitStatus, Vec<u8>), String> {
        command.stdout(Stdio::piped()).stderr(append_to(log)?);
        self.wait(command, cancel)
    }

    /// Starts uv tied to this process and waits for it, killing it when
    /// `cancel` is raised.
    fn wait(
        &self,
        command: &mut Command,
        cancel: &Cancel,
    ) -> Result<(ExitStatus, Vec<u8>), String> {
        if cancel.is_cancelled() {
            return Err(CANCELLED.into());
        }
        // `Command` is not `Clone`: take its description, leave an empty one.
        let command = std::mem::replace(command, Command::new(&self.uv));
        let mut child = crate::launch::spawn_tied(command)
            .map_err(|err| format!("cannot start uv ({}): {err}", self.uv.display()))?;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut out = Vec::new();
                    if let Some(mut stdout) = child.stdout.take() {
                        let _ = stdout.read_to_end(&mut out);
                    }
                    return Ok((status, out));
                }
                Ok(None) => {}
                Err(err) => return Err(format!("cannot wait for uv: {err}")),
            }
            if cancel.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CANCELLED.into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// The oldest Python an extension runs in (the child and the protocol need it).
pub const MIN_PYTHON: (u32, u32) = (3, 11);

/// Checks that `python`, an interpreter the user picked (#641), can run an
/// extension: an absolute path, Python 3.11 or later, numpy importable. It is
/// run once (`-I`, a few lines of Python), its output **appended** to `log`.
/// The error is raw English; the application phrases the kind.
pub fn check_interpreter(python: &Path, log: &Path, cancel: &Cancel) -> Result<(), String> {
    if !python.is_absolute() {
        return Err(format!(
            "the interpreter {} is not an absolute path",
            python.display()
        ));
    }
    if cancel.is_cancelled() {
        return Err(CANCELLED.into());
    }
    let mut note = append_to(log)?;
    let _ = writeln!(
        note,
        "[stokesforge] checking the interpreter {}",
        python.display()
    );
    drop(note);
    let probe = format!(
        "import sys\nif sys.version_info < ({}, {}):\n    sys.exit('Python ' + sys.version.split()[0] + ' is too old')\nimport numpy\n",
        MIN_PYTHON.0, MIN_PYTHON.1
    );
    let mut command = Command::new(python);
    command
        .args(["-I", "-B", "-c", &probe])
        .stdin(Stdio::null())
        .stdout(append_to(log)?)
        .stderr(append_to(log)?);
    let mut child = crate::launch::spawn_tied(command)
        .map_err(|err| format!("cannot start {}: {err}", python.display()))?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!(
                "{} cannot run extensions ({status}): it needs Python {}.{} or later with numpy",
                python.display(),
                MIN_PYTHON.0,
                MIN_PYTHON.1
            ))
            }
            Ok(None) => {}
            Err(err) => return Err(format!("cannot wait for {}: {err}", python.display())),
        }
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// The reason of a preparation ended by [`Cancel`].
const CANCELLED: &str = "the preparation was cancelled";

fn append_to(log: &Path) -> Result<std::fs::File, String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|err| format!("cannot open the log {}: {err}", log.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = "# /// script\n# requires-python = \">=3.11\"\n# dependencies = [\"scipy>=1.10\", \"Requests\"]\n# ///\nimport x\n";

    fn deps(text: &str) -> Vec<String> {
        let block = block_text(text).unwrap().unwrap();
        let table: toml::Table = block.parse().unwrap();
        table["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn no_block_gives_the_base_set() {
        let merged = merged_block("import os\n").unwrap();
        assert_eq!(deps(&merged), ["numpy", "scipy"]);
        assert!(merged.contains("requires-python = \">=3.12\""));
    }

    /// The console and the CLI (#639) share the environment of an extension with no
    /// block: both name the proxy script after the same merged block.
    #[test]
    fn the_default_block_is_the_one_of_a_file_without_a_block() {
        assert_eq!(
            merged_block("").unwrap(),
            merged_block("import os\nprint(1)\n").unwrap()
        );
        let environment = UvEnvironment::new("/uv", "/root");
        assert_eq!(
            environment.proxy_path(&merged_block("").unwrap()),
            environment.proxy_path(&merged_block("x = 1\n").unwrap())
        );
    }

    fn fake_dist(python: &str, wheels: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("wheels")).unwrap();
        std::fs::write(dir.path().join("python-version"), format!("{python}\n")).unwrap();
        for wheel in wheels {
            std::fs::write(dir.path().join("wheels").join(wheel), "").unwrap();
        }
        dir
    }

    const WHEELS: [&str; 2] = [
        "numpy-2.5.3-cp312-cp312-manylinux_2_27_x86_64.whl",
        "scipy-1.18.1-cp312-cp312-manylinux_2_27_x86_64.whl",
    ];

    #[test]
    fn the_default_block_pins_the_shipped_set() {
        let dist = fake_dist("3.12.16", &WHEELS);
        let environment =
            UvEnvironment::new("/uv", "/root").with_python_dist(Some(dist.path().to_path_buf()));
        let block = environment.default_block().unwrap();
        assert!(block.contains("requires-python = \"==3.12.16\""), "{block}");
        assert_eq!(deps(&block), ["numpy==2.5.3", "scipy==1.18.1"]);
        assert_ne!(
            environment.proxy_path(&block),
            environment.proxy_path(&merged_block("").unwrap())
        );
    }

    /// Witness: with a shipped set a block-less extension gets the console's
    /// pinned default (same proxy, same id), not the unpinned merged block.
    #[test]
    fn a_blockless_extension_uses_the_console_default_with_a_shipped_set() {
        let dist = fake_dist("3.12.16", &WHEELS);
        let environment =
            UvEnvironment::new("/uv", "/root").with_python_dist(Some(dist.path().to_path_buf()));
        let described = environment.describe("import os\n").unwrap();
        let default = environment.default_block().unwrap();
        assert_eq!(described.id, block_id(&default));
        assert_eq!(environment.default_ids(), vec![described.id.clone()]);
        assert_eq!(described.requires_python, "==3.12.16");
        assert_eq!(described.dependencies, ["numpy==2.5.3", "scipy==1.18.1"]);
        // A block keeps its own (merged, unpinned) environment.
        let own = environment.describe(BLOCK).unwrap();
        assert_eq!(own.id, describe_source(BLOCK).unwrap().id);
        assert_ne!(own.id, described.id);
    }

    #[test]
    fn the_default_block_is_unpinned_without_a_shipped_set() {
        let none = UvEnvironment::new("/uv", "/root");
        assert_eq!(none.default_block().unwrap(), merged_block("").unwrap());
        let incomplete = fake_dist("3.12.16", &WHEELS[..1]);
        let partial = UvEnvironment::new("/uv", "/root")
            .with_python_dist(Some(incomplete.path().to_path_buf()));
        assert_eq!(partial.default_block().unwrap(), merged_block("").unwrap());
    }

    #[test]
    fn a_block_without_numpy_gets_numpy_and_keeps_the_rest() {
        let merged = merged_block(BLOCK).unwrap();
        assert_eq!(deps(&merged), ["numpy", "scipy>=1.10", "Requests"]);
        assert!(merged.contains("requires-python = \">=3.11\""));
    }

    #[test]
    fn numpy_already_there_is_not_added_twice() {
        for requirement in ["numpy>=2", "NumPy", "numpy[extra] ; python_version>'3'"] {
            let source = format!("# /// script\n# dependencies = [\"{requirement}\"]\n# ///\n");
            assert_eq!(
                deps(&merged_block(&source).unwrap()).len(),
                1,
                "{requirement}"
            );
        }
        let near = "# /// script\n# dependencies = [\"numpy-financial\"]\n# ///\n";
        assert_eq!(deps(&merged_block(near).unwrap()).len(), 2);
    }

    #[test]
    fn the_declared_dependencies_are_listed_as_written() {
        assert_eq!(
            declared_dependencies(BLOCK),
            vec!["scipy>=1.10".to_string(), "Requests".to_string()]
        );
        assert!(declared_dependencies("import x\n").is_empty());
        assert!(declared_dependencies("# /// script\n# dependencies = [\n# ///\n").is_empty());
        assert!(declared_dependencies("# /// script\n# dependencies = [1]\n# ///\n").is_empty());
    }

    #[test]
    fn an_empty_list_is_numpy_alone() {
        let source = "# /// script\n# dependencies = []\n# ///\n";
        assert_eq!(deps(&merged_block(source).unwrap()), ["numpy"]);
    }

    #[test]
    fn two_blocks_are_an_error() {
        let source = format!("{BLOCK}\n{BLOCK}");
        assert_eq!(merged_block(&source), Err(BlockError::Two));
    }

    #[test]
    fn an_unclosed_block_is_an_error() {
        let source = "# /// script\n# dependencies = []\nimport x\n";
        assert_eq!(merged_block(source), Err(BlockError::Unclosed));
    }

    #[test]
    fn the_opening_is_anchored_to_a_whole_line() {
        // A string literal, an indented comment and a trailing comment are not
        // an opening: the file has no block, so it gets the base set.
        let source = "x = \"# /// script\"\n    # /// script\n# dependencies = [\"left-pad\"]\ny = 1  # /// script\n# ///\n";
        assert_eq!(deps(&merged_block(source).unwrap()), ["numpy", "scipy"]);
        // Same for the lines inside: an indented line ends the block.
        let source = "# /// script\n# dependencies = [\"a\"]\n  # ///\n";
        assert_eq!(merged_block(source), Err(BlockError::Unclosed));
    }

    #[test]
    fn crlf_files_are_read() {
        let source = BLOCK.replace('\n', "\r\n");
        assert_eq!(merged_block(&source), merged_block(BLOCK));
    }

    #[test]
    fn the_last_closing_line_of_the_run_closes_the_block() {
        let source = "# /// script\n# dependencies = [\"a\"]\n# ///\n# some comment\n# ///\n";
        // PEP 723: the closing is the last `# ///` of the run, so the comment
        // between is part of the content and is not valid TOML.
        assert!(matches!(merged_block(source), Err(BlockError::Toml(_))));
    }

    #[test]
    fn wrong_types_are_errors() {
        let bad = "# /// script\n# dependencies = \"numpy\"\n# ///\n";
        assert!(matches!(merged_block(bad), Err(BlockError::Field { .. })));
        let bad = "# /// script\n# requires-python = 3\n# ///\n";
        assert!(matches!(merged_block(bad), Err(BlockError::Field { .. })));
        let bad = "# /// script\n# dependencies = [1]\n# ///\n";
        assert!(matches!(merged_block(bad), Err(BlockError::Field { .. })));
        let bad = "# /// script\n# dependencies = [\n# ///\n";
        assert!(matches!(merged_block(bad), Err(BlockError::Toml(_))));
    }

    #[test]
    fn the_same_dependency_set_names_the_same_proxy() {
        let uv = UvEnvironment::new("/x/uv", "/data");
        let a = uv.proxy_path(&merged_block(BLOCK).unwrap());
        let b = uv.proxy_path(&merged_block(&format!("{BLOCK}more()\n")).unwrap());
        let c = uv.proxy_path(&merged_block("import os\n").unwrap());
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("/data/runtime/envs"));
    }

    #[test]
    fn uv_is_found_by_variable_then_next_to_the_exe_then_vendored() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "uv.exe" } else { "uv" };
        let make = |sub: &str| {
            let folder = dir.path().join(sub);
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join(name);
            std::fs::write(&file, "").unwrap();
            file
        };
        let (var, beside, vendored) = (make("var"), make("exe"), make("vendor"));
        let exe_dir = beside.parent().unwrap();
        let found = |v: Option<&Path>, e: Option<&Path>, vendor: &Path| {
            find_uv_from(v.map(|p| p.as_os_str().to_owned()), e, vendor)
        };
        assert_eq!(
            found(Some(&var), Some(exe_dir), &vendored),
            Some(var.clone())
        );
        assert_eq!(found(None, Some(exe_dir), &vendored), Some(beside));
        assert_eq!(found(None, None, &vendored), Some(vendored.clone()));
        // A relative or missing path in the variable is ignored.
        assert_eq!(
            found(Some(Path::new("uv")), None, &vendored),
            Some(vendored.clone())
        );
        assert_eq!(found(None, None, &dir.path().join("none")), None);
    }

    #[test]
    fn the_python_dist_is_found_by_variable_then_next_to_the_exe_then_vendored() {
        let dir = tempfile::tempdir().unwrap();
        let make = |sub: &str| {
            let folder = dir.path().join(sub);
            std::fs::create_dir_all(folder.join("wheels")).unwrap();
            std::fs::write(folder.join("python-version"), "3.12.0\n").unwrap();
            folder
        };
        let (var, vendored) = (make("var"), make("vendor"));
        let exe_dir = make("exe");
        let beside = exe_dir.join("python-dist");
        std::fs::rename(&exe_dir, dir.path().join("exe-tmp")).unwrap();
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::rename(dir.path().join("exe-tmp"), &beside).unwrap();
        let found = |v: Option<&Path>, e: Option<&Path>, vendor: &Path| {
            find_python_dist_from(v.map(|p| p.as_os_str().to_owned()), e, vendor)
        };
        assert_eq!(
            found(Some(&var), Some(&exe_dir), &vendored),
            Some(var.clone())
        );
        assert_eq!(found(None, Some(&exe_dir), &vendored), Some(beside));
        assert_eq!(found(None, None, &vendored), Some(vendored.clone()));
        // A folder without `python-version` or `wheels` is not a python-dist.
        std::fs::remove_file(vendored.join("python-version")).unwrap();
        assert_eq!(found(None, None, &vendored), None);
        assert_eq!(
            found(Some(Path::new("relative")), None, &dir.path().join("none")),
            None
        );
    }

    #[test]
    fn a_folder_becomes_a_file_url() {
        assert_eq!(
            file_url(Path::new("/opt/sf/python-dist/python")),
            "file:///opt/sf/python-dist/python"
        );
        assert_eq!(file_url(Path::new("/a b/é")), "file:///a%20b/%C3%A9");
        assert_eq!(
            file_url(Path::new("C:\\Program Files\\StokesForge")),
            "file:///C:/Program%20Files/StokesForge"
        );
    }
}
