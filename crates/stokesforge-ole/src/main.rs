#![cfg_attr(windows, windows_subsystem = "windows")]
//! `stokesforge-ole`: the COM local server of the StokesForge graph (#579).
//! Started by Windows with `-Embedding`; it has no other use.

#[cfg(windows)]
fn main() {
    std::process::exit(stokesforge_ole::server::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("stokesforge-ole: the COM server of the StokesForge graph exists on Windows only");
    std::process::exit(1);
}
