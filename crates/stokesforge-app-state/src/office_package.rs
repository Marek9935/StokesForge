//! The LibreOffice module as a package (#577): the `.oxt` extension StokesForge
//! installs with `unopkg` (Preferences ▸ Export ▸ Copy Graph), built in memory.
//!
//! An `.oxt` is a zip. The files of `integrations/libreoffice/` are embedded in
//! the program, so installing the module never needs a file beside it; the
//! package adds `program.txt` (the program the module starts at a double-click)
//! and the version of this build in `description.xml`. No compression and no
//! dependency: a small writer of a "stored" zip, with the CRC-32 of the
//! persistence crate.

use std::path::{Path, PathBuf};

use stokesforge_persistence::graph_payload::crc32;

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

/// The `.oxt` for `version` and `program`, as the bytes of a zip.
pub fn build_oxt(version: &str, program: &Path) -> Vec<u8> {
    let description = DESCRIPTION.replace(VERSION_VALUE, &format!("value=\"{version}\""));
    let program = format!("{}\n", program.display());
    write_stored_zip(&[
        ("META-INF/manifest.xml", MANIFEST),
        ("description.xml", description.as_bytes()),
        ("Jobs.xcu", JOBS),
        ("stokesforge_lo.py", MODULE),
        ("program.txt", program.as_bytes()),
    ])
}

/// A zip with every file stored as is (method 0), date 1980-01-01.
fn write_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    const DOS_DATE: u16 = 0x0021;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let (size, name_len) = (data.len() as u32, name.len() as u16);
        // Local header, then the central directory entry that repeats its fields.
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&10u16.to_le_bytes()); // version needed
        out.extend_from_slice(&[0, 0, 0, 0]); // flags, method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&10u16.to_le_bytes()); // made by
        central.extend_from_slice(&10u16.to_le_bytes()); // needed
        central.extend_from_slice(&[0, 0, 0, 0]);
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&[0; 12]); // extra, comment, disk, attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]); // disk numbers
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of a stored zip, read back from its central directory.
    fn read_zip(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        let u16_at = |at: usize| u16::from_le_bytes([zip[at], zip[at + 1]]) as usize;
        let u32_at = |at: usize| u32::from_le_bytes(zip[at..at + 4].try_into().unwrap()) as usize;
        let end = zip.len() - 22;
        assert_eq!(u32_at(end), 0x0605_4b50);
        let count = u16_at(end + 10);
        let mut at = u32_at(end + 16);
        let mut files = Vec::new();
        for _ in 0..count {
            assert_eq!(u32_at(at), 0x0201_4b50);
            let (crc, size) = (u32_at(at + 16), u32_at(at + 24));
            let (name_len, offset) = (u16_at(at + 28), u32_at(at + 42));
            let name = String::from_utf8(zip[at + 46..at + 46 + name_len].to_vec()).unwrap();
            let data_at = offset + 30 + u16_at(offset + 26) + u16_at(offset + 28);
            let data = zip[data_at..data_at + size].to_vec();
            assert_eq!(crc32(&data) as usize, crc, "{name}");
            files.push((name, data));
            at += 46 + name_len;
        }
        files
    }

    #[test]
    fn the_package_holds_the_module_its_version_and_the_program() {
        let zip = build_oxt(
            "9.8.7",
            Path::new("/opt/stokesforge/current/stokesforge-app"),
        );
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
        let files = read_zip(&build_oxt("9.8.7", Path::new(program)));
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
