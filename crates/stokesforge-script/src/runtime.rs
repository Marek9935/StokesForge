//! The Python side of the script runner (#639): the package `pyst`, embedded in
//! the binary and written under a runtime folder.
//!
//! The files of `python/pyst/` (`__init__.py` is what a script imports,
//! `_client.py` the channel to the host, `_files.py` the file environment of a
//! script-file run, `_runner.py` the process the host starts) are embedded with
//! `include_str!`, together with `_protocol.py` of `stokesforge-extensions`
//! (the frames of protocol 1, one source for both sides). [`install`] writes
//! them under a folder the caller chooses and returns where the runner is.
//!
//! The folder is named `script-python-<hash of the contents>`, **distinct from
//! the extension one** (`extension-python-<hash>`): an extension runs with no
//! `pyst` on its path and must keep failing `import pyst`. Files are written
//! into a temporary folder and **renamed** into place, so two starts at once
//! never see a half-written package.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PACKAGE: &str = "pyst";

/// The embedded files: name inside the package, contents.
const FILES: [(&str, &str); 9] = [
    ("__init__.py", include_str!("../python/pyst/__init__.py")),
    ("_client.py", include_str!("../python/pyst/_client.py")),
    ("analysis.py", include_str!("../python/pyst/analysis.py")),
    ("_files.py", include_str!("../python/pyst/_files.py")),
    ("_graphs.py", include_str!("../python/pyst/_graphs.py")),
    (
        "_protocol.py",
        include_str!("../../stokesforge-extensions/python/stokesforge_extension/_protocol.py"),
    ),
    ("_runner.py", include_str!("../python/pyst/_runner.py")),
    ("_surface.py", include_str!("../python/pyst/_surface.py")),
    ("_values.py", include_str!("../python/pyst/_values.py")),
];

/// The runner script written on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerScript {
    script: PathBuf,
}

impl RunnerScript {
    /// Absolute path of `_runner.py` (when the folder given to [`install`] was
    /// absolute).
    #[must_use]
    pub fn script(&self) -> &Path {
        &self.script
    }

    /// Folder to put on `sys.path` so that `import pyst` works.
    #[must_use]
    pub fn package_parent(&self) -> PathBuf {
        self.script
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }
}

/// FNV-1a over names and contents: stable across builds and platforms.
fn content_hash() -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, text) in FILES {
        for byte in name.bytes().chain([0]).chain(text.bytes()).chain([0]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes the package under `runtime` (created if needed) unless this build's
/// copy is already there, and returns the runner script. Safe to call from
/// several threads or processes at once.
///
/// # Errors
///
/// The folder or a file could not be written.
pub fn install(runtime: &Path) -> io::Result<RunnerScript> {
    let name = format!("script-python-{:016x}", content_hash());
    let target = runtime.join(&name);
    let script = target.join(PACKAGE).join("_runner.py");
    if script.is_file() {
        return Ok(RunnerScript { script });
    }
    std::fs::create_dir_all(runtime)?;
    let temporary = runtime.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let written = write_package(&temporary);
    let renamed = written.and_then(|()| std::fs::rename(&temporary, &target));
    if let Err(err) = renamed {
        let _ = std::fs::remove_dir_all(&temporary);
        // Another start won the race: the folder is complete (the rename is
        // atomic), which is all that matters.
        if !script.is_file() {
            return Err(err);
        }
    }
    Ok(RunnerScript { script })
}

fn write_package(folder: &Path) -> io::Result<()> {
    let package = folder.join(PACKAGE);
    std::fs::create_dir_all(&package)?;
    for (name, text) in FILES {
        std::fs::write(package.join(name), text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_is_written_once_and_found_again() {
        let dir = tempfile::tempdir().unwrap();
        let first = install(dir.path()).unwrap();
        for (name, _) in FILES {
            assert!(first.script().with_file_name(name).is_file(), "{name}");
        }
        let marker = first.script().with_file_name("marker");
        std::fs::write(&marker, "x").unwrap();
        assert_eq!(first, install(dir.path()).unwrap());
        assert!(marker.is_file(), "the second call must not rewrite");
        assert_eq!(
            first.package_parent(),
            dir.path()
                .join(format!("script-python-{:016x}", content_hash()))
        );
    }

    /// An extension runs in `extension-python-<hash>`: a different folder, with no
    /// `pyst` in it, so that `import pyst` keeps failing there.
    #[test]
    fn the_script_folder_is_not_the_extension_folder() {
        let dir = tempfile::tempdir().unwrap();
        let script = install(dir.path()).unwrap();
        let extension = stokesforge_extensions::python::install(dir.path()).unwrap();
        assert_ne!(
            script.package_parent(),
            extension.script().parent().unwrap().parent().unwrap()
        );
        assert!(!extension
            .script()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("pyst")
            .exists());
    }
}
