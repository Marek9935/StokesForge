//! A log, only when asked for. It records calls and results (codes, sizes),
//! never the bytes of the graph nor the name of a document.
//!
//! Two switches: the registry value `HKCU\Software\StokesForge`, `OleLog`
//! (REG_SZ) holds the full path of the log file (a server started by COM does
//! not see the environment of the user's shell, so this one is the way to ask
//! for a log there); it wins over the environment variable
//! `STOKESFORGE_OLE_LOG`, which writes `%TEMP%\stokesforge-ole.log`.
//!
//! A third value, `OleMetafilePict`, is for trials: which classic metafile
//! (`CF_METAFILEPICT`) is handed out, see [`MetafilePict`].

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

/// The string value `name` of `HKCU\Software\StokesForge`, trimmed, when set and not empty.
fn registry_string(name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\StokesForge"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.0 != 0 {
        return None;
    }
    let units = (bytes as usize / 2).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..units]);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The path in `HKCU\Software\StokesForge\OleLog`, when it is set and not empty.
fn registry_path() -> Option<PathBuf> {
    registry_string(w!("OleLog")).map(PathBuf::from)
}

/// What the object hands out for `CF_METAFILEPICT` (the registry value
/// `OleMetafilePict`, read once per process; for trials only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetafilePict {
    /// Default: drawn without any screen, window extent = the extent at 96 dpi.
    Ours,
    /// The earlier path: `GetWinMetaFileBits` with the screen as reference.
    Screen,
    /// No classic metafile at all: not listed, not answered.
    None,
}

/// The mode of the classic metafile; an unknown value means `Ours`.
pub fn metafile_pict() -> MetafilePict {
    static MODE: OnceLock<MetafilePict> = OnceLock::new();
    *MODE.get_or_init(|| {
        match registry_string(w!("OleMetafilePict"))
            .map(|v| v.to_ascii_lowercase())
            .as_deref()
        {
            Some("screen") => MetafilePict::Screen,
            Some("none") => MetafilePict::None,
            _ => MetafilePict::Ours,
        }
    })
}

/// Where the log goes, `None` when it is off. Decided once.
fn target() -> Option<&'static PathBuf> {
    static TARGET: OnceLock<Option<PathBuf>> = OnceLock::new();
    TARGET
        .get_or_init(|| {
            registry_path().or_else(|| {
                std::env::var_os("STOKESFORGE_OLE_LOG")
                    .map(|_| std::env::temp_dir().join("stokesforge-ole.log"))
            })
        })
        .as_ref()
}

/// Appends one line; the text is built only when the log is on.
pub fn log(line: impl FnOnce() -> String) {
    let Some(path) = target() else {
        return;
    };
    let text = line();
    let _ = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = since.as_secs() % 86_400;
        writeln!(
            file,
            "[{:02}:{:02}:{:02}.{:03} pid {}] {}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60,
            since.subsec_millis(),
            std::process::id(),
            text
        )
    })();
}

/// `OK` or `0x8007000E` for a COM result.
pub fn code<T>(result: &windows::core::Result<T>) -> String {
    match result {
        Ok(_) => "OK".into(),
        Err(e) => format!("0x{:08X}", e.code().0 as u32),
    }
}
