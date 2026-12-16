//! The LibreOffice module as a package (#577): the `.oxt` extension StokesForge
//! installs with `unopkg` (Preferences ▸ Export ▸ Copy Graph), built in memory.
//!
//! An `.oxt` is a zip. The files of `integrations/libreoffice/` are embedded in
//! the program, so installing the module never needs a file beside it; the
//! package adds `program.txt` (the program the module starts at a double-click)
//! and the version of this build in `description.xml`. No compression and no
//! the entries are stored (method 0) with a fixed date: the package is
//! deterministic. Written, and read back in the tests, with the `zip` crate, the
//! workspace's one zip implementation (#625).

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// The identifier of the extension (`description.xml`), what `unopkg` lists and removes.
pub const EXTENSION_ID: &str = "org.stokesforge.libreoffice";

const MANIFEST: &[u8] = include_bytes!("../../../integrations/libreoffice/META-INF/manifest.xml");
const DESCRIPTION: &str = include_str!("../../../integrations/libreoffice/description.xml");
const JOBS: &[u8] = include_bytes!("../../../integrations/libreoffice/Jobs.xcu");
const MODULE: &[u8] = include_bytes!("../../../integrations/libreoffice/stokesforge_lo.py");

/// The placeholder `description.xml` carries in its `<version>`.
const VERSION_VALUE: &str = "value=\"@VERSION@\"";

/// The version of this build, the one the package declares.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The program a double-click starts, written in `program.txt`: the running
/// program, except that a path under a versioned folder
/// `…/stokesforge/<X.Y.Z>/…` whose parent holds a `current` link becomes the
/// path through that link, so an update of StokesForge does not break the module
/// (`scripts/install-linux.sh` keeps `current` on the newest version). On Windows
/// the installer keeps one unversioned folder, so the running path already
/// survives an update and is kept as is.
pub fn program_path(exe: &Path) -> PathBuf {
    let versioned = exe.parent().and_then(|version_dir| {
        let app_dir = version_dir.parent()?;
        let current = app_dir.join("current");
        std::fs::symlink_metadata(&current)
            .ok()
            .filter(|meta| meta.file_type().is_symlink())?;
        Some(current.join(exe.file_name()?))
    });
    versioned.unwrap_or_else(|| exe.to_path_buf())
}

/// The `.oxt` for `version` and `program`, as the bytes of a zip. The write is
/// into memory with fixed names, so an error is not expected; it is returned,
/// never a panic, and is shown as the other I/O failures of the install.
pub fn build_oxt(version: &str, program: &Path) -> std::io::Result<Vec<u8>> {
    let description = DESCRIPTION.replace(VERSION_VALUE, &format!("value=\"{version}\""));
    let program = format!("{}\n", program.display());
    write_zip(&[
        ("META-INF/manifest.xml", MANIFEST),
        ("description.xml", description.as_bytes()),
        ("Jobs.xcu", JOBS),
        ("stokesforge_lo.py", MODULE),
        ("program.txt", program.as_bytes()),
    ])
    .map_err(std::io::Error::from)
}

/// A zip with every file stored as is (method 0), date 1980-01-01, so the same
/// inputs give the same bytes.
fn write_zip(files: &[(&str, &[u8])]) -> zip::result::ZipResult<Vec<u8>> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default());
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        writer.start_file(*name, options)?;
        writer.write_all(data)?;
    }
    Ok(writer.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// The files of a package, read back with the `zip` crate (which checks each CRC-32).
    fn read_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        (0..archive.len())
            .map(|index| {
                let mut file = archive.by_index(index).unwrap();
                assert_eq!(file.compression(), CompressionMethod::Stored);
                let mut data = Vec::new();
                file.read_to_end(&mut data).unwrap();
                (file.name().unwrap().into_owned(), data)
            })
            .collect()
    }

    #[test]
    fn the_package_holds_the_module_its_version_and_the_program() {
        let zip = build_oxt(
            "9.8.7",
            Path::new("/opt/stokesforge/current/stokesforge-app"),
        )
        .unwrap();
        let files = read_zip(&zip);
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "META-INF/manifest.xml",
                "description.xml",
                "Jobs.xcu",
                "stokesforge_lo.py",
                "program.txt"
            ]
        );
        let text = |name: &str| {
            String::from_utf8(files.iter().find(|(n, _)| n == name).unwrap().1.clone()).unwrap()
        };
        assert!(text("description.xml").contains("<version value=\"9.8.7\"/>"));
        assert!(!text("description.xml").contains("value=\"@VERSION@\""));
        assert!(text("description.xml").contains(EXTENSION_ID));
        assert_eq!(
            text("program.txt"),
            "/opt/stokesforge/current/stokesforge-app\n"
        );
        assert_eq!(text("stokesforge_lo.py").as_bytes(), MODULE);
    }

    /// `program.txt` holds the exact UTF-8 bytes of a Windows path with an accent
    /// (the module reads the file as UTF-8).
    #[test]
    fn a_windows_path_with_an_accent_is_written_as_utf8() {
        let program = r"C:\Users\Zoé\AppData\Local\StokesForge\stokesforge-app.exe";
        let files = read_zip(&build_oxt("9.8.7", Path::new(program)).unwrap());
        let bytes = &files
            .iter()
            .find(|(name, _)| name == "program.txt")
            .unwrap()
            .1;
        assert_eq!(bytes.as_slice(), format!("{program}\n").as_bytes());
        assert!(
            bytes.windows(2).any(|pair| pair == [0xC3, 0xA9]),
            "é is C3 A9"
        );
    }

    /// Same inputs, same bytes: the entries carry a fixed date.
    #[test]
    fn the_package_is_deterministic() {
        let build = || build_oxt("9.8.7", Path::new("/opt/stokesforge/stokesforge-app")).unwrap();
        assert_eq!(build(), build());
    }

    #[cfg(unix)]
    #[test]
    fn a_versioned_path_becomes_the_current_link_only_when_the_link_exists() {
        let dir = tempfile::tempdir().unwrap();
        let app_dir = dir.path().join("stokesforge");
        let version = app_dir.join("1.2.0");
        std::fs::create_dir_all(&version).unwrap();
        let exe = version.join("stokesforge-app");
        assert_eq!(program_path(&exe), exe, "no `current` link: as is");
        std::os::unix::fs::symlink("1.2.0", app_dir.join("current")).unwrap();
        assert_eq!(
            program_path(&exe),
            app_dir.join("current").join("stokesforge-app")
        );
        let elsewhere = dir.path().join("build").join("stokesforge-app");
        assert_eq!(program_path(&elsewhere), elsewhere);
    }
}
