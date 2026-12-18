//! The pure-Python child of an extension (#638).
//!
//! The files of the package `stokesforge_extension` (`python/stokesforge_extension/`:
//! `__init__.py` is what an extension author imports, `_protocol.py` holds the
//! frames and the hello, `_child.py` is the script the host runs) are embedded
//! in the binary with `include_str!`. [`install`] writes them under a runtime
//! folder the caller chooses (the application: a folder of its data area; a
//! test: a temporary one) and returns where the script is.
//!
//! The folder is named by a hash of the contents (`extension-python-<hash>`):
//! a new build never reuses stale files and an old build keeps its own. The
//! files are written into a temporary folder, then **renamed** into place, so
//! that two extensions starting at once (or two applications) never see a
//! half-written package; the loser of the race finds the folder complete and
//! removes its own copy.
//!
//! The command line, the environment and the death with the host are
//! [`crate::launch::Launcher::python_child`].

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PACKAGE: &str = "stokesforge_extension";

/// The embedded files: name inside the package, contents.
const FILES: [(&str, &str); 3] = [
    (
        "__init__.py",
        include_str!("../python/stokesforge_extension/__init__.py"),
    ),
    (
        "_protocol.py",
        include_str!("../python/stokesforge_extension/_protocol.py"),
    ),
    (
        "_child.py",
        include_str!("../python/stokesforge_extension/_child.py"),
    ),
];

/// The child script written on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonChild {
    script: PathBuf,
}

impl PythonChild {
    /// Absolute path of `_child.py` (when the runtime folder given to
    /// [`install`] was absolute).
    pub fn script(&self) -> &Path {
        &self.script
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
/// copy is already there, and returns the child script. Safe to call from
/// several threads or processes at once.
pub fn install(runtime: &Path) -> io::Result<PythonChild> {
    let name = format!("extension-python-{:016x}", content_hash());
    let target = runtime.join(&name);
    let script = target.join(PACKAGE).join("_child.py");
    if script.is_file() {
        return Ok(PythonChild { script });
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
    Ok(PythonChild { script })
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
        assert!(first.script().is_file());
        let marker = first.script().with_file_name("marker");
        std::fs::write(&marker, "x").unwrap();
        let second = install(dir.path()).unwrap();
        assert_eq!(first, second);
        assert!(marker.is_file(), "the second call must not rewrite");
        for (name, _) in FILES {
            assert!(first.script().with_file_name(name).is_file(), "{name}");
        }
    }

    #[test]
    fn concurrent_installs_all_end_with_a_complete_package() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || install(&path).unwrap())
            })
            .collect();
        for thread in threads {
            let child = thread.join().unwrap();
            for (name, text) in FILES {
                let written = std::fs::read_to_string(child.script().with_file_name(name)).unwrap();
                assert_eq!(written, text);
            }
        }
        let leftovers: Vec<_> = std::fs::read_dir(&path)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temporary folders left: {leftovers:?}"
        );
    }
}
