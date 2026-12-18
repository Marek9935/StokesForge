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
//! uv runs with `--no-config`, `--managed-python`, its cache, its Pythons and
//! no executable shims under the folder the caller gives (`<data>/python/`),
//! (its `XDG_DATA_HOME` too: it writes a lock file there) and every other
//! `UV_*` and `PYTHON*` variable removed. Its output goes to
//! the log file of the extension.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `requires-python` of an extension without a block.
pub const DEFAULT_REQUIRES_PYTHON: &str = ">=3.12";

/// Dependencies of an extension without a block.
pub const BASE_DEPENDENCIES: [&str; 2] = ["numpy", "scipy"];

/// Variable that gives the absolute path of uv (development and tests).
pub const UV_VARIABLE: &str = "STOKESFORGE_UV";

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

/// uv and the folders it works in.
#[derive(Debug, Clone)]
pub struct UvEnvironment {
    uv: PathBuf,
    root: PathBuf,
}

impl UvEnvironment {
    /// uv at `uv` (absolute), everything it writes under `root`
    /// (`<root>/cache`, `<root>/install`; the runtime files in
    /// `<root>/runtime`).
    pub fn new(uv: impl Into<PathBuf>, root: impl Into<PathBuf>) -> Self {
        UvEnvironment {
            uv: uv.into(),
            root: root.into(),
        }
    }

    /// Where the embedded Python package and the proxy scripts are written.
    pub fn runtime_dir(&self) -> PathBuf {
        self.root.join("runtime")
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
    /// May take minutes on first use: it downloads Python and the packages.
    pub fn prepare(&self, extension: &Path, log: &Path) -> Result<PathBuf, String> {
        let source = std::fs::read_to_string(extension)
            .map_err(|err| format!("cannot read {}: {err}", extension.display()))?;
        let block = merged_block(&source).map_err(|err| err.to_string())?;
        self.prepare_block(&block, log)
    }

    /// The environment of the **default block** (numpy and scipy, no
    /// `requires-python` beyond [`DEFAULT_REQUIRES_PYTHON`]): the very one an
    /// extension with no PEP 723 block gets, because the proxy script is named
    /// after the block. The script console, `stokesforge-cli run` and the
    /// block-less extensions therefore share **one** environment (#639).
    pub fn prepare_default(&self, log: &Path) -> Result<PathBuf, String> {
        let block = merged_block("").map_err(|err| err.to_string())?;
        self.prepare_block(&block, log)
    }

    /// Builds (or reuses) the environment of a merged block.
    fn prepare_block(&self, block: &str, log: &Path) -> Result<PathBuf, String> {
        let proxy = self.proxy_path(block);
        let folder = proxy.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&folder)
            .map_err(|err| format!("cannot create {}: {err}", folder.display()))?;
        if std::fs::read_to_string(&proxy).ok().as_deref() != Some(block) {
            std::fs::write(&proxy, block)
                .map_err(|err| format!("cannot write {}: {err}", proxy.display()))?;
        }
        let append = || {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log)
                .map_err(|err| format!("cannot open the log {}: {err}", log.display()))
        };
        let mut note = append()?;
        let _ = writeln!(
            note,
            "[stokesforge] preparing the Python environment with {}\n{block}",
            self.uv.display()
        );
        drop(note);

        let synced = self
            .command()
            .args(["sync", "--managed-python", "--script"])
            .arg(&proxy)
            .stdout(append()?)
            .stderr(append()?)
            .status()
            .map_err(|err| format!("cannot start uv ({}): {err}", self.uv.display()))?;
        if !synced.success() {
            return Err(format!("uv could not build the environment ({synced})"));
        }
        let found = self
            .command()
            .args(["python", "find", "--managed-python", "--script"])
            .arg(&proxy)
            .stderr(append()?)
            .output()
            .map_err(|err| format!("cannot start uv ({}): {err}", self.uv.display()))?;
        if !found.status.success() {
            return Err(format!(
                "uv could not find the interpreter ({})",
                found.status
            ));
        }
        let printed = String::from_utf8_lossy(&found.stdout);
        let interpreter = PathBuf::from(printed.trim());
        if !interpreter.is_absolute() || !interpreter.is_file() {
            return Err(format!(
                "uv printed no usable interpreter: {:?}",
                printed.trim()
            ));
        }
        Ok(interpreter)
    }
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
}
