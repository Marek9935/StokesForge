#![windows_subsystem = "windows"]
//! StokesForge OLE trial (issue #579): launcher window, or COM local server with `-Embedding`.
mod launcher;
mod reg;
mod server;

fn main() {
    let first = std::env::args().nth(1).map(|s| s.to_ascii_lowercase());
    sfole::log(&format!("start args={:?}", std::env::args().skip(1).collect::<Vec<_>>()));
    match first.as_deref() {
        Some("-embedding") | Some("/embedding") => server::run_server(),
        Some("--install") => {
            let r = reg::install();
            sfole::log(&format!("--install: {r:?}"));
            std::process::exit(if r.is_ok() { 0 } else { 1 });
        }
        Some("--uninstall") => {
            let r = reg::uninstall();
            sfole::log(&format!("--uninstall: {r:?}"));
            std::process::exit(if r.is_ok() { 0 } else { 1 });
        }
        Some("--copy") => launcher::run(Some(false)),
        Some("--copy-big") => launcher::run(Some(true)),
        _ => launcher::run(None),
    }
}
