//! A stand-in for `stokesforge-app`, for the Wine run of the COM server (#579).
//!
//! The server starts it as `stokesforge-app --edit-object <folder>/object.bin
//! [--document <name>]` and talks to it through the files of the contract
//! (`stokesforge_ole::link`). This program plays the application side of a few
//! scenarios, named on the first line of `scenario.txt` beside the executable,
//! and writes what it saw into `result.txt` beside it, for the container to read.
//!
//! Scenarios: `edit-close` (one update, then wait for `finish`), `two-updates`,
//! `finish-sends` (an update only when `finish` comes), `finish-silent` (never
//! answers `finish`), `refuse` (answers `finish` with `finished.txt`), `idle`
//! (nothing pending: ends on `finish`), `finish-sends-refuse` (an update when
//! `finish` comes; if it is answered `ok` it ends, answered `failed` it refuses to finish and
//! keeps its folder until `gone`: what the application does with a document closed),
//! `sample-update` (one update with `sample.emf` and `sample-size.txt`, for a trial in a real
//! container), `flush-sends` (holds an unsent change: writes `pending`, sends its update, with a
//! `preview.emf`, about 0.3 s after
//! a `flush` (the file is removed once announced) or when `finish` comes, drops `pending` once
//! the update is answered `ok`; answered `failed`, refuses to finish and keeps its folder until
//! `gone`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

fn note(line: &str) {
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(exe_dir().join("result.txt"))
    {
        let _ = writeln!(file, "{line}");
    }
}

fn pause() {
    std::thread::sleep(Duration::from_millis(30));
}

/// A small enhanced metafile that GDI converts to a classic one
/// (`GetWinMetaFileBits`, which answers `CF_METAFILEPICT`): a header (frame 300 x
/// 200 pt in HIMETRIC), a rectangle, a line and the end record. A file with no
/// drawing at all is refused by GDI (`GetData cf=3` then fails, #628). `flush-sends`
/// sends it as `preview.emf`, so that the container can tell the new picture
/// from none.
fn tiny_emf() -> Vec<u8> {
    let mut v = Vec::new();
    let mut put = |x: u32| v.extend_from_slice(&x.to_le_bytes());
    put(1); // EMR_HEADER
    put(88); // size of the record
    for x in [0, 0, 399, 266] {
        put(x); // bounds, device pixels
    }
    for x in [0, 0, 10_583, 7_056] {
        put(x); // frame, HIMETRIC
    }
    put(0x464D_4520); // " EMF"
    put(0x0001_0000); // version
    put(88 + 24 + 16 + 20); // bytes of the whole file
    put(4); // records
    put(1); // handles (16 bits) and reserved (16 bits)
    put(0); // description length
    put(0); // description offset
    put(0); // palette entries
    put(1920); // device, pixels
    put(1080);
    put(508); // device, millimetres
    put(286);
    put(43); // EMR_RECTANGLE
    put(24);
    for x in [20, 20, 380, 246] {
        put(x); // box, logical units (device pixels by default)
    }
    put(54); // EMR_LINETO
    put(16);
    put(200); // end point
    put(130);
    put(14); // EMR_EOF
    put(20);
    put(0); // palette entries
    put(16); // palette offset
    put(20); // size of the last record
    v
}

/// `update-N.tmp/` renamed to `update-N/`, then `update.txt` last (temporary + rename).
fn send_update(folder: &Path, n: u64, envelope: &[u8]) {
    send_update_with(folder, n, envelope, false);
}

/// [`send_update`], with `preview.emf` when `emf`.
fn send_update_with(folder: &Path, n: u64, envelope: &[u8], emf: bool) {
    let tmp = folder.join(format!("update-{n}.tmp"));
    let _ = fs::create_dir(&tmp);
    let _ = fs::write(tmp.join("object.bin"), envelope);
    if emf {
        let _ = fs::write(tmp.join("preview.emf"), tiny_emf());
    }
    let _ = fs::write(
        tmp.join("preview.svg"),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"300\" height=\"200\"/>",
    );
    let _ = fs::write(tmp.join("preview.png"), b"\x89PNG\r\n\x1a\n");
    let _ = fs::write(tmp.join("size.txt"), b"300 200\n");
    let _ = fs::rename(&tmp, folder.join(format!("update-{n}")));
    let _ = fs::write(folder.join("update.txt.tmp"), n.to_string());
    let _ = fs::rename(folder.join("update.txt.tmp"), folder.join("update.txt"));
    note(&format!("update {n} sent"));
}

fn check_raise(folder: &Path) {
    if folder.join("raise").exists() {
        let _ = fs::remove_file(folder.join("raise"));
        note("raise seen");
    }
}

/// Waits for the final answer to update `n` (`ok` or `failed ...`), noting each
/// different answer on the way (`wait` keeps it open).
fn wait_answer(folder: &Path, n: u64, limit: Duration) -> bool {
    let start = Instant::now();
    let mut last = String::new();
    // The real application fails an update that gets no answer for 15 s (`wait`
    // rewrites the file and restarts the delay): note it, #628 scenarios 20 to 22.
    let mut changed = Instant::now();
    let mut stamp = None;
    let mut told = false;
    while start.elapsed() < limit {
        check_raise(folder);
        let now = fs::metadata(folder.join("done.txt"))
            .and_then(|m| m.modified())
            .ok();
        if now != stamp {
            stamp = now;
            changed = Instant::now();
            told = false;
        }
        if !told && changed.elapsed() >= Duration::from_secs(15) {
            note("no answer in 15 s");
            told = true;
        }
        if let Ok(text) = fs::read_to_string(folder.join("done.txt")) {
            let text = text.trim().to_string();
            if text != last && text.starts_with(&format!("{n} ")) {
                note(&format!("answer {text}"));
                last = text.clone();
            }
            if text.starts_with(&format!("{n} ok")) || text.starts_with(&format!("{n} failed")) {
                return true;
            }
        }
        pause();
    }
    note(&format!("no final answer to update {n}"));
    false
}

/// Waits for one of the request files; returns its name.
fn wait_request(folder: &Path, names: &[&str], limit: Duration) -> Option<String> {
    let start = Instant::now();
    while start.elapsed() < limit {
        check_raise(folder);
        for name in names {
            if folder.join(name).exists() {
                return Some((*name).to_string());
            }
        }
        pause();
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let object = args
        .iter()
        .position(|a| a == "--edit-object")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let document = args
        .iter()
        .position(|a| a == "--document")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let Some(object) = object else {
        note("no --edit-object");
        std::process::exit(2);
    };
    let folder = object.parent().map(Path::to_path_buf).unwrap_or_default();
    let envelope = fs::read(&object).unwrap_or_default();
    note(&format!(
        "started, envelope {} bytes, starts with {:?}, document {}",
        envelope.len(),
        String::from_utf8_lossy(&envelope[..envelope.len().min(4)]),
        document.as_deref().unwrap_or("-")
    ));
    let scenario = fs::read_to_string(exe_dir().join("scenario.txt")).unwrap_or_default();
    let scenario = scenario.lines().next().unwrap_or("").trim().to_string();
    let started = Instant::now();
    let version = |n: u64| [envelope.as_slice(), format!("-v{n}").as_bytes()].concat();
    // Over the 60 s an update waits for the document's save in the server (scenario 19).
    let long = Duration::from_secs(120);
    match scenario.as_str() {
        "edit-close" | "two-updates" => {
            let count = if scenario == "two-updates" { 2 } else { 1 };
            for n in 1..=count {
                send_update(&folder, n, &version(n));
                wait_answer(&folder, n, long);
            }
            match wait_request(&folder, &["finish", "gone"], long) {
                Some(name) => note(&format!("{name} seen")),
                None => note("no request"),
            }
        }
        "finish-sends" => match wait_request(&folder, &["finish", "gone"], long) {
            Some(name) if name == "finish" => {
                note("finish seen");
                send_update(&folder, 1, &version(1));
                wait_answer(&folder, 1, long);
            }
            Some(name) => note(&format!("{name} seen")),
            None => note("no request"),
        },
        "finish-silent" => {
            if wait_request(&folder, &["finish"], long).is_some() {
                note("finish seen, ignored");
            }
            let at = Instant::now();
            match wait_request(&folder, &["gone"], long) {
                Some(_) => note(&format!(
                    "gone seen {:.0} s after finish",
                    at.elapsed().as_secs_f64()
                )),
                None => note("no gone"),
            }
        }
        "idle" => match wait_request(&folder, &["finish", "gone"], long) {
            Some(name) => note(&format!("{name} seen")),
            None => note("no request"),
        },
        "finish-sends-refuse" => match wait_request(&folder, &["finish", "gone"], long) {
            Some(name) if name == "finish" => {
                note("finish seen");
                send_update(&folder, 1, &version(1));
                wait_answer(&folder, 1, long);
                let ok = fs::read_to_string(folder.join("done.txt"))
                    .is_ok_and(|text| text.trim().starts_with("1 ok"));
                if !ok {
                    let _ = fs::write(folder.join("finished.txt.tmp"), "refused document-closed\n");
                    let _ =
                        fs::rename(folder.join("finished.txt.tmp"), folder.join("finished.txt"));
                    match wait_request(&folder, &["gone"], long) {
                        Some(_) => note(&format!(
                            "gone seen, folder kept {}",
                            folder.join("object.bin").exists()
                        )),
                        None => note("no gone"),
                    }
                }
            }
            Some(name) => note(&format!("{name} seen")),
            None => note("no request"),
        },
        "flush-sends" => {
            let _ = fs::write(folder.join("pending"), b"");
            note("pending written");
            let mut sent = 0;
            let mut pending = true;
            loop {
                let Some(name) = wait_request(&folder, &["gone", "flush", "finish"], long) else {
                    note("no request");
                    break;
                };
                if name == "gone" {
                    note("gone seen");
                    break;
                }
                note(&format!("{name} seen"));
                if name == "flush" {
                    // The file is ours to remove once the update is announced, or at once
                    // when there is nothing to send.
                    if pending {
                        std::thread::sleep(Duration::from_millis(300));
                        sent += 1;
                        send_update_with(&folder, sent, &version(sent), true);
                    }
                    let _ = fs::remove_file(folder.join("flush"));
                } else if pending {
                    sent += 1;
                    send_update_with(&folder, sent, &version(sent), true);
                } else {
                    break;
                }
                if pending {
                    let answered = wait_answer(&folder, sent, long);
                    let ok = fs::read_to_string(folder.join("done.txt"))
                        .is_ok_and(|text| text.trim().starts_with(&format!("{sent} ok")));
                    if answered && ok {
                        pending = false;
                        let _ = fs::remove_file(folder.join("pending"));
                        note("pending dropped");
                    } else {
                        let _ =
                            fs::write(folder.join("finished.txt.tmp"), "refused document-closed\n");
                        let _ = fs::rename(
                            folder.join("finished.txt.tmp"),
                            folder.join("finished.txt"),
                        );
                        match wait_request(&folder, &["gone"], long) {
                            Some(_) => note(&format!(
                                "gone seen, folder kept {}",
                                folder.join("object.bin").exists()
                            )),
                            None => note("no gone"),
                        }
                        break;
                    }
                }
                if name == "finish" {
                    break;
                }
            }
        }
        "sample-update" => {
            // For a trial in a real container (#579): one update 2 s after the start, the
            // envelope unchanged, the picture `sample.emf` and the size `sample-size.txt`
            // (points) beside the executable, as the application sends them; then `finish`.
            std::thread::sleep(Duration::from_secs(2));
            let tmp = folder.join("update-1.tmp");
            let _ = fs::create_dir(&tmp);
            let _ = fs::write(tmp.join("object.bin"), &envelope);
            let _ = fs::write(
                tmp.join("preview.svg"),
                b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"300\" height=\"200\"/>",
            );
            let _ = fs::write(tmp.join("preview.png"), b"\x89PNG\r\n\x1a\n");
            let size = fs::read_to_string(exe_dir().join("sample-size.txt")).unwrap_or_default();
            let _ = fs::write(tmp.join("size.txt"), size);
            if let Ok(emf) = fs::read(exe_dir().join("sample.emf")) {
                let _ = fs::write(tmp.join("preview.emf"), emf);
            }
            let _ = fs::rename(&tmp, folder.join("update-1"));
            let _ = fs::write(folder.join("update.txt.tmp"), "1");
            let _ = fs::rename(folder.join("update.txt.tmp"), folder.join("update.txt"));
            note("update 1 sent");
            wait_answer(&folder, 1, long);
            match wait_request(&folder, &["finish", "gone"], long) {
                Some(name) => note(&format!("{name} seen")),
                None => note("no request"),
            }
        }
        "refuse" => {
            if wait_request(&folder, &["finish"], long).is_some() {
                note("finish seen, refused");
                let _ = fs::write(folder.join("finished.txt.tmp"), "refused too-large\n");
                let _ = fs::rename(folder.join("finished.txt.tmp"), folder.join("finished.txt"));
            }
            match wait_request(&folder, &["gone"], long) {
                Some(_) => note("gone seen"),
                None => note("no gone"),
            }
        }
        other => note(&format!("unknown scenario {other:?}")),
    }
    note(&format!(
        "exit after {:.1} s",
        started.elapsed().as_secs_f64()
    ));
}
