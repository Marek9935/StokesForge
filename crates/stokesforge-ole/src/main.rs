#![cfg_attr(windows, windows_subsystem = "windows")]
//! `stokesforge-ole`: the COM local server of the StokesForge graph (#579).
//! Started by Windows with `-Embedding`; or with `--onlyoffice`, the local bridge of the
//! OnlyOffice plugin (#611).

#[cfg(windows)]
fn main() {
    // `--onlyoffice`: the bridge of the OnlyOffice plugin (#611), started by its URL scheme.
    if std::env::args().nth(1).as_deref() == Some("--onlyoffice") {
        std::process::exit(i32::from(stokesforge_ole::bridge::run().is_err()));
    }
    std::process::exit(stokesforge_ole::server::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("stokesforge-ole: the COM server of the StokesForge graph exists on Windows only");
    std::process::exit(1);
}
