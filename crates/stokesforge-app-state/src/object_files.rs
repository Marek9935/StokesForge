//! The transport of the "edit this object" mode over a private folder of files
//! (#577): the LibreOffice module's side of the contract, and what #579 may use
//! too. Everything here runs on its own thread, never under the application's
//! lock and never on the interface thread; the state only sees the channels of
//! [`ObjectWire`](crate::state::ObjectWire).
//!
//! ```text
//! <folder>/object.bin      the object that was opened; never rewritten
//! <folder>/update-N/       object.bin, preview.svg, preview.png, size.txt ("W H" in points),
//!                          preview.emf (optional: the vector picture, Windows, #579)
//! <folder>/update.txt      "N", written LAST (temporary file + rename)
//! <folder>/done.txt        the caller's answer: "N ok", "N failed <cause>", "N wait"
//! <folder>/gone|finish         empty files made by the caller
//! <folder>/flush               made by the caller: "send what you hold now, stay open" (#579).
//!                          It can come again: each file is one request. We remove it once the
//!                          next update is announced, or when the state says no update is coming
//!                          (nothing to send, a refusal)
//! <folder>/pending             made by us while the application holds changes the caller has not
//!                          received (empty; removed when it holds none). The COM server answers
//!                          `IsDirty` from it, so that Word saves the object with the document
//! <folder>/raise               made by the caller; may hold an activation token
//! <folder>/finished.txt    "refused <cause>": the application could not carry out `finish`
//!                          (temporary file + rename); it keeps its window, the caller stops waiting
//! ```
//!
//! An update is prepared as `update-N.tmp/`, renamed `update-N/`, and only then
//! announced by `update.txt`, so the caller never sees half of it. No answer in
//! 15 s withdraws `update.txt` and the update fails, but a late `N ok` still
//! counts; `N wait` starts the 15 s again. Stop (the user stops waiting, #628)
//! withdraws `update.txt` the same way, without telling a failure.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::state::{CallerEvent, LinkEnds, ObjectUpdate, UpdateFailure, Wake};

/// How long the caller has to answer an update.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(15);
/// How often the folder is looked at: what the caller does is seen within it.
pub const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How long a rename is retried when Windows says the file is held by someone
/// else (an antivirus looking at it).
pub const HELD_RETRY_FOR: Duration = Duration::from_secs(2);
/// The pause between two tries.
pub const HELD_RETRY_PAUSE: Duration = Duration::from_millis(20);

/// « Access denied » (5) and « sharing violation » (32), on Windows only: the
/// file is held for a moment, not refused. Any other error, and any error
/// elsewhere, is final.
pub fn is_held(error: &std::io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32))
}

/// Runs `operation` again while `held` says its error is a passing one and
/// `elapsed` is under `limit`; `pause` waits between two tries. A pure function
/// of its arguments, so that the loop is tested without a clock (#579).
pub fn retry_while_held<T>(
    mut operation: impl FnMut() -> std::io::Result<T>,
    held: impl Fn(&std::io::Error) -> bool,
    mut elapsed: impl FnMut() -> Duration,
    mut pause: impl FnMut(),
    limit: Duration,
) -> std::io::Result<T> {
    loop {
        match operation() {
            Err(error) if held(&error) && elapsed() < limit => pause(),
            other => return other,
        }
    }
}

/// [`retry_while_held`] with the real clock, for the renames of this module.
fn retried<T>(operation: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let start = Instant::now();
    retry_while_held(
        operation,
        is_held,
        || start.elapsed(),
        || std::thread::sleep(HELD_RETRY_PAUSE),
        HELD_RETRY_FOR,
    )
}

/// Is `object` the bare envelope of a graph payload rather than an OLE object?
/// The updates go back in the same form.
pub fn is_bare_envelope(object: &[u8]) -> bool {
    object.starts_with(b"SFGP")
}

/// The bytes of the object file, refused over `limit` bytes; the sentence says
/// why not.
pub fn read_object_file(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    use stokesforge_persistence::PersistenceError;
    let io = |source| {
        crate::errors::file::error_message(&PersistenceError::Io {
            path: path.to_path_buf(),
            source,
        })
    };
    let size = std::fs::metadata(path).map_err(io)?.len();
    if size > limit {
        return Err(crate::errors::file::error_message(
            &PersistenceError::TooLarge {
                path: path.to_path_buf(),
                size,
                limit,
            },
        ));
    }
    std::fs::read(path).map_err(io)
}

/// What the caller answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// `N ok`.
    Ok(u32),
    /// `N failed <cause>`.
    Failed(u32, String),
    /// `N wait`.
    Wait(u32),
}

/// Reads the text of `done.txt`.
pub fn parse_answer(text: &str) -> Option<Answer> {
    let text = text.trim();
    let (number, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let number: u32 = number.parse().ok()?;
    let rest = rest.trim();
    match rest.split_once(char::is_whitespace).unwrap_or((rest, "")) {
        ("ok", _) => Some(Answer::Ok(number)),
        ("wait", _) => Some(Answer::Wait(number)),
        ("failed", cause) => Some(Answer::Failed(number, cause.trim().to_owned())),
        _ => None,
    }
}

/// Writes `update` into `folder`: `update-N.tmp/`, renamed `update-N/`, then
/// `update.txt`. `bare` is the form of the object that was opened.
pub fn write_update(folder: &Path, update: &ObjectUpdate, bare: bool) -> std::io::Result<()> {
    let number = update.number;
    let temporary = folder.join(format!("update-{number}.tmp"));
    let final_dir = folder.join(format!("update-{number}"));
    let _ = std::fs::remove_dir_all(&temporary);
    let _ = std::fs::remove_dir_all(&final_dir);
    std::fs::create_dir(&temporary)?;
    let object = if bare {
        update.envelope.clone()
    } else {
        stokesforge_persistence::ole_object::write(&update.envelope)
            .map_err(|error| std::io::Error::other(error.to_string()))?
    };
    std::fs::write(temporary.join("object.bin"), object)?;
    std::fs::write(temporary.join("preview.svg"), &update.svg)?;
    std::fs::write(temporary.join("preview.png"), &update.png)?;
    if let Some(emf) = &update.emf {
        std::fs::write(temporary.join("preview.emf"), emf)?;
    }
    std::fs::write(
        temporary.join("size.txt"),
        format!("{} {}", update.size.0, update.size.1),
    )?;
    retried(|| std::fs::rename(&temporary, &final_dir))?;
    announce(folder, number)
}

/// Writes `finished.txt` = `refused <cause>` (one line) by temporary file + rename.
pub fn write_finished(folder: &Path, cause: &str) -> std::io::Result<()> {
    let line: String = cause
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let temporary = folder.join("finished.txt.tmp");
    std::fs::write(&temporary, format!("refused {}", line.trim()))?;
    retried(|| std::fs::rename(&temporary, folder.join("finished.txt")))
}

fn announce(folder: &Path, number: u32) -> std::io::Result<()> {
    let temporary = folder.join("update.txt.tmp");
    retried(|| std::fs::write(&temporary, number.to_string()))?;
    retried(|| std::fs::rename(&temporary, folder.join("update.txt")))
}

/// What identifies one write of `done.txt`, so that the same text written
/// again (a second `wait`) is a new answer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    text: String,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    inode: u64,
}

fn read_done(folder: &Path) -> Option<(Seen, Answer)> {
    let path = folder.join("done.txt");
    let meta = std::fs::metadata(&path).ok()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let answer = parse_answer(&text)?;
    #[cfg(unix)]
    let inode = std::os::unix::fs::MetadataExt::ino(&meta);
    Some((
        Seen {
            text,
            modified: meta.modified().ok(),
            #[cfg(unix)]
            inode,
        },
        answer,
    ))
}

/// A running transport.
pub struct FileLink {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FileLink {
    /// Starts the transport over `folder`, whose `object.bin` was `bare` or an
    /// OLE object. `wake` is called after each event sent to the application.
    pub fn start(folder: PathBuf, bare: bool, ends: LinkEnds, wake: Wake) -> Self {
        Self::start_with(folder, bare, ends, wake, ANSWER_TIMEOUT, LOOK_EVERY)
    }

    /// [`FileLink::start`] with the delays (tests).
    pub fn start_with(
        folder: PathBuf,
        bare: bool,
        ends: LinkEnds,
        wake: Wake,
        timeout: Duration,
        look: Duration,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("object-files".into())
            .spawn(move || run(&folder, bare, &ends, &wake, timeout, look, &flag))
            .ok();
        Self { stop, thread }
    }

    /// Stops the thread and waits for it.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Open {
    deadline: Instant,
    /// Still announced by `update.txt`.
    announced: bool,
}

/// The activation token held by a `raise` file: its first line, trimmed; `None` when
/// empty, unreadable or not plain text. The caller writes the file whole (temp file, then
/// rename), so what is read is never half a token.
fn read_token(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let token = text.lines().next()?.trim();
    (!token.is_empty() && token.len() <= 512 && token.chars().all(|c| c.is_ascii_graphic()))
        .then(|| token.to_owned())
}

fn run(
    folder: &Path,
    bare: bool,
    ends: &LinkEnds,
    wake: &Wake,
    timeout: Duration,
    look: Duration,
    stop: &AtomicBool,
) {
    let mut open: HashMap<u32, Open> = HashMap::new();
    let mut seen_answer: Option<Seen> = None;
    let (mut told_gone, mut told_finish) = (false, false);
    let (mut flush_seen, mut pending_shown) = (false, false);
    let send = |event: CallerEvent| -> bool {
        let sent = ends.events.send(event).is_ok();
        wake();
        sent
    };
    while !stop.load(Ordering::SeqCst) {
        // What the caller asks.
        if folder.join("raise").exists() {
            let token = read_token(&folder.join("raise"));
            let _ = std::fs::remove_file(folder.join("raise"));
            if !send(CallerEvent::Raise(token)) {
                return;
            }
        }
        if !told_finish && folder.join("finish").exists() {
            told_finish = true;
            if !send(CallerEvent::Finish) {
                return;
            }
        }
        // Each `flush` file is one request; ours to remove (see the head).
        let flush_here = folder.join("flush").exists();
        if flush_here && !flush_seen {
            flush_seen = true;
            if !send(CallerEvent::Flush) {
                return;
            }
        } else if !flush_here {
            flush_seen = false;
        }
        while ends.flush_over.try_recv().is_ok() {
            let _ = std::fs::remove_file(folder.join("flush"));
            flush_seen = false;
        }
        // What the application holds, for the caller.
        let pending = ends.pending.load(Ordering::SeqCst);
        if pending != pending_shown {
            if pending {
                let _ = std::fs::write(folder.join("pending"), b"");
            } else {
                let _ = std::fs::remove_file(folder.join("pending"));
            }
            pending_shown = pending;
        }
        if !told_gone && folder.join("gone").exists() {
            told_gone = true;
            if !send(CallerEvent::Gone) {
                return;
            }
        }
        // An update to hand over.
        while let Ok(update) = ends.updates.try_recv() {
            let number = update.number;
            let written = write_update(folder, &update, bare);
            // The flush is served by this update, or by its failure.
            let _ = std::fs::remove_file(folder.join("flush"));
            flush_seen = false;
            match written {
                Ok(()) => {
                    open.insert(
                        number,
                        Open {
                            deadline: Instant::now() + timeout,
                            announced: true,
                        },
                    );
                }
                Err(error) => {
                    let cause = error.to_string();
                    if !send(CallerEvent::Failed(number, UpdateFailure::Refused(cause))) {
                        return;
                    }
                }
            }
        }
        // A `finish` that could not be carried out: the caller is told.
        while let Ok(cause) = ends.refusals.try_recv() {
            let _ = write_finished(folder, &cause);
        }
        // Stop: the user stopped waiting for an update, withdrawn like a timeout
        // does, with no failure told (the state has already given it up).
        while let Ok(number) = ends.withdrawals.try_recv() {
            if let Some(entry) = open.get_mut(&number) {
                entry.announced = false;
            }
            withdraw_announcement(folder, number);
        }
        // The caller's answer.
        if let Some((seen, answer)) = read_done(folder) {
            if seen_answer.as_ref() != Some(&seen) {
                seen_answer = Some(seen);
                let event = match answer {
                    Answer::Ok(n) => {
                        finish_update(folder, &mut open, n);
                        Some(CallerEvent::Delivered(n))
                    }
                    Answer::Failed(n, cause) => {
                        finish_update(folder, &mut open, n);
                        Some(CallerEvent::Failed(n, UpdateFailure::Refused(cause)))
                    }
                    Answer::Wait(n) => {
                        if let Some(entry) = open.get_mut(&n) {
                            entry.deadline = Instant::now() + timeout;
                        }
                        None
                    }
                };
                if let Some(event) = event {
                    if !send(event) {
                        return;
                    }
                }
            }
        }
        // No answer in time: the update is withdrawn and fails.
        let now = Instant::now();
        let late: Vec<u32> = open
            .iter()
            .filter(|(_, entry)| entry.announced && entry.deadline <= now)
            .map(|(number, _)| *number)
            .collect();
        for number in late {
            if let Some(entry) = open.get_mut(&number) {
                entry.announced = false;
            }
            let _ = std::fs::remove_file(folder.join("update.txt"));
            if !send(CallerEvent::Failed(number, UpdateFailure::NoAnswer)) {
                return;
            }
        }
        std::thread::sleep(look);
    }
}

/// Removes `update.txt` if it still announces update `number` (a newer update
/// may have replaced it).
fn withdraw_announcement(folder: &Path, number: u32) {
    let path = folder.join("update.txt");
    if std::fs::read_to_string(&path).is_ok_and(|text| text.trim() == number.to_string()) {
        let _ = std::fs::remove_file(path);
    }
}

/// An answered update's directory is not needed any more.
fn finish_update(folder: &Path, open: &mut HashMap<u32, Open>, number: u32) {
    open.remove(&number);
    let _ = std::fs::remove_dir_all(folder.join(format!("update-{number}")));
}
