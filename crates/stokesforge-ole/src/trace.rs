//! A log in `%TEMP%\stokesforge-ole.log`, only when `STOKESFORGE_OLE_LOG` is
//! set. It records calls and results (codes), never the bytes of the graph nor
//! the name of a document.

use std::io::Write;
use std::sync::OnceLock;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("STOKESFORGE_OLE_LOG").is_some())
}

/// Appends one line; the text is built only when the log is on.
pub fn log(line: impl FnOnce() -> String) {
    if !enabled() {
        return;
    }
    let text = line();
    let path = std::env::temp_dir().join("stokesforge-ole.log");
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
