//! The CALLER side of the « edit this object » file transport (contract of
//! #577, `docs/persistence.md` § OLE object). No COM here: plain files and one
//! process, so that everything is tested on Linux against a fake application.
//!
//! ```text
//! <folder>/object.bin          the bare envelope (SFGP), never rewritten
//! <folder>/update-N/           object.bin preview.svg preview.png size.txt  (the application)
//!                              preview.emf  (optional: the vector picture, #579 lot L2)
//! <folder>/update.txt          "N", written last by the application
//! <folder>/done.txt            "N ok" | "N failed <cause>" | "N wait"       (us)
//! <folder>/raise gone finish   empty files, created by us
//! <folder>/flush               empty, created by us: "send what you hold now, stay open"
//!                          (#579, inside `IPersistStorage::Save`); may be written again later
//! <folder>/pending             empty, kept by the application while it holds changes we have
//!                          not received (`IsDirty` answers from it)
//! <folder>/finished.txt        "refused <cause>": the application cannot finish (it)
//! ```
//!
//! One process per object, started as `stokesforge-app --edit-object
//! <folder>/object.bin [--document <name>]`. The folder is private, made and
//! removed here, never removed while the application runs.
//!
//! Nothing an application wrote is trusted: names are fixed, sizes are
//! bounded, a file that is not a regular file is refused (a link), a
//! malformed update is answered `failed` by [`Link::poll`] itself.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use crate::ids::ENVELOPE_MAGIC;

/// Largest envelope exchanged, either way.
pub const MAX_ENVELOPE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest picture (SVG or PNG) of an update.
pub const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest `size.txt` or `update.txt` or `finished.txt`.
const MAX_SMALL_FILE_BYTES: u64 = 4096;
/// How long a file operation is retried when Windows says « access denied » or
/// « sharing violation » (an antivirus holding the file).
const RETRY_FOR: Duration = Duration::from_secs(2);
const RETRY_STEP: Duration = Duration::from_millis(20);

/// File name of the application beside our own executable.
pub const APP_FILE: &str = if cfg!(windows) {
    "stokesforge-app.exe"
} else {
    "stokesforge-app"
};

/// The application next to the running executable (it need not exist).
pub fn sibling_app() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "executable without a folder"))?;
    Ok(dir.join(APP_FILE))
}

/// The process the application runs in; a trait so that tests play it.
pub trait AppProcess {
    /// Process identifier (0 when there is none).
    fn id(&self) -> u32;
    /// `Some(code)` once the process has ended (`-1` when it has no code).
    fn exit_code(&mut self) -> io::Result<Option<i32>>;
}

impl AppProcess for Child {
    fn id(&self) -> u32 {
        Child::id(self)
    }
    fn exit_code(&mut self) -> io::Result<Option<i32>> {
        Ok(self.try_wait()?.map(|status| status.code().unwrap_or(-1)))
    }
}

/// One update of the object, as the application made it.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub n: u64,
    /// The bare envelope (starts with `SFGP`).
    pub envelope: Vec<u8>,
    pub svg: Vec<u8>,
    pub png: Vec<u8>,
    /// The vector picture, the bytes of an enhanced metafile the application
    /// made (`stokesforge_render_svg::document_to_emf`): read from the optional
    /// `preview.emf`; absent, or not an EMF (checked by its header): `None`.
    pub emf: Option<Vec<u8>>,
    /// Width and height of the figure, in points.
    pub size: (f64, f64),
}

/// What [`Link::poll`] reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An update to put into the document; answer it with `ok`, `failed` or `wait`.
    Update(Update),
    /// The application cannot finish (`finished.txt`) and keeps its window.
    FinishRefused { cause: String },
    /// The process ended. Always the last event, after the last update.
    Exited { code: i32 },
}

/// One edit session: the folder, the process and what was already seen.
pub struct Link {
    dir: PathBuf,
    process: Box<dyn AppProcess>,
    exit: Option<i32>,
    exit_reported: bool,
    last_seen: u64,
    removed: bool,
}

impl Link {
    /// Starts the application beside our executable on `envelope`.
    pub fn start(app: &Path, envelope: &[u8], document: Option<&str>) -> io::Result<Link> {
        Link::start_in(&std::env::temp_dir(), app, envelope, document)
    }

    /// [`Link::start`] with the private folder made under `base`.
    pub fn start_in(
        base: &Path,
        app: &Path,
        envelope: &[u8],
        document: Option<&str>,
    ) -> io::Result<Link> {
        Link::launch_in(base, envelope, |object| {
            let mut command = Command::new(app);
            command.arg("--edit-object").arg(object);
            if let Some(name) = document.filter(|n| !n.is_empty()) {
                command.arg("--document").arg(name);
            }
            Ok(Box::new(command.spawn()?) as Box<dyn AppProcess>)
        })
    }

    /// Makes the folder and `object.bin`, then lets `launch` start the process
    /// on that file (tests play the process). The folder is removed when
    /// `launch` fails.
    pub fn launch_in(
        base: &Path,
        envelope: &[u8],
        launch: impl FnOnce(&Path) -> io::Result<Box<dyn AppProcess>>,
    ) -> io::Result<Link> {
        if envelope.len() as u64 > MAX_ENVELOPE_BYTES || !envelope.starts_with(ENVELOPE_MAGIC) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a graph envelope",
            ));
        }
        let dir = private_folder(base)?;
        let object = dir.join("object.bin");
        let process = write_atomic(&dir, "object.bin", envelope).and_then(|()| launch(&object));
        match process {
            Ok(process) => Ok(Link {
                dir,
                process,
                exit: None,
                exit_reported: false,
                last_seen: 0,
                removed: false,
            }),
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    /// The private folder (tests play the application in it).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Process identifier of the application.
    pub fn pid(&self) -> u32 {
        self.process.id()
    }

    /// Whether the process has ended (as of the last [`Link::poll`] or [`Link::has_exited`]).
    pub fn has_exited(&mut self) -> bool {
        self.sample_exit();
        self.exit.is_some()
    }

    fn sample_exit(&mut self) {
        if self.exit.is_none() {
            if let Ok(Some(code)) = self.process.exit_code() {
                self.exit = Some(code);
            }
        }
    }

    /// Events since the last call; call it every 100 ms. The exit is sampled
    /// BEFORE the files are read, so that what the application wrote before
    /// ending is always seen: an `update.txt` left without an answer is an
    /// `Update`, given before `Exited`.
    pub fn poll(&mut self) -> Vec<Event> {
        self.sample_exit();
        let mut events = Vec::new();
        if let Some(n) = self.read_update_number() {
            if n > self.last_seen {
                self.last_seen = n;
                match self.read_update(n) {
                    Ok(update) => events.push(Event::Update(update)),
                    Err(cause) => {
                        let _ = self.answer(n, &format!("failed {cause}"));
                    }
                }
            }
        }
        if let Some(cause) = self.take_finish_refusal() {
            events.push(Event::FinishRefused { cause });
        }
        if let (Some(code), false) = (self.exit, self.exit_reported) {
            self.exit_reported = true;
            events.push(Event::Exited { code });
        }
        events
    }

    /// `N ok`. Always written: a late `ok` for an update the application
    /// withdrew is harmless.
    pub fn ok(&self, n: u64) -> io::Result<()> {
        self.answer(n, "ok")
    }

    /// `N failed <cause>` (the cause is cut to letters, digits and dashes).
    /// Nothing is written when the application withdrew update `n`
    /// (`update.txt` gone or changed): it does not wait for an answer.
    pub fn failed(&self, n: u64, cause: &str) -> io::Result<()> {
        if self.is_current(n) {
            self.answer(n, &format!("failed {}", clean_cause(cause)))
        } else {
            Ok(())
        }
    }

    /// `N wait`: the application waits another 15 s (a dialog is open in the
    /// document's application). Nothing when update `n` was withdrawn.
    pub fn wait(&self, n: u64) -> io::Result<()> {
        if self.is_current(n) {
            self.answer(n, "wait")
        } else {
            Ok(())
        }
    }

    /// Asks the application to come to the front.
    pub fn raise(&self) -> io::Result<()> {
        self.request("raise")
    }

    /// « Give back and close, without a question ». A refusal comes back as
    /// [`Event::FinishRefused`]; success is the end of the process.
    pub fn finish(&self) -> io::Result<()> {
        let _ = fs::remove_file(self.dir.join("finished.txt"));
        self.request("finish")
    }

    /// « Send what you hold now and stay open » (#579): the application sends
    /// one update if it has unsent changes. May be asked again later; the
    /// application removes the file once the update is announced or when there
    /// is nothing to send.
    pub fn flush(&self) -> io::Result<()> {
        self.request("flush")
    }

    /// Does the application hold changes we have not received (its `pending`
    /// file)? One look at the folder, no read: cheap enough for `IsDirty`.
    pub fn pending(&self) -> bool {
        fs::symlink_metadata(self.dir.join("pending")).is_ok_and(|meta| meta.is_file())
    }

    /// The document is closed or the caller can receive nothing any more: the
    /// window stays, no more updates.
    pub fn gone(&self) -> io::Result<()> {
        self.request("gone")
    }

    /// Removes the folder, only once the process has ended. `true` when the
    /// folder is gone.
    pub fn cleanup(&mut self) -> bool {
        if self.removed {
            return true;
        }
        if !self.has_exited() {
            return false;
        }
        match fs::remove_dir_all(&self.dir) {
            Ok(()) => self.removed = true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => self.removed = true,
            Err(_) => {}
        }
        self.removed
    }

    fn request(&self, name: &str) -> io::Result<()> {
        write_atomic(&self.dir, name, b"")
    }

    fn answer(&self, n: u64, text: &str) -> io::Result<()> {
        write_atomic(&self.dir, "done.txt", format!("{n} {text}\n").as_bytes())
    }

    /// Whether `update.txt` still says `n`.
    fn is_current(&self, n: u64) -> bool {
        self.read_update_number() == Some(n)
    }

    fn read_update_number(&self) -> Option<u64> {
        let text = read_bounded(&self.dir.join("update.txt"), MAX_SMALL_FILE_BYTES).ok()?;
        let text = std::str::from_utf8(&text).ok()?.trim();
        if text.is_empty() || text.len() > 19 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse().ok().filter(|n| *n > 0)
    }

    fn read_update(&self, n: u64) -> Result<Update, &'static str> {
        let dir = self.dir.join(format!("update-{n}"));
        let envelope = read_bounded(&dir.join("object.bin"), MAX_ENVELOPE_BYTES)
            .map_err(|e| e.cause("envelope"))?;
        if !envelope.starts_with(ENVELOPE_MAGIC) {
            return Err("bad-envelope");
        }
        let svg = read_bounded(&dir.join("preview.svg"), MAX_PICTURE_BYTES)
            .map_err(|e| e.cause("svg"))?;
        let png = read_bounded(&dir.join("preview.png"), MAX_PICTURE_BYTES)
            .map_err(|e| e.cause("png"))?;
        let size = read_bounded(&dir.join("size.txt"), MAX_SMALL_FILE_BYTES)
            .map_err(|e| e.cause("size"))?;
        let size = parse_size(&size).ok_or("bad-size")?;
        // Optional, with the bounds and the rules of the other pictures; what
        // is not an EMF is ignored, as if the application had sent none.
        let emf = match read_bounded(&dir.join("preview.emf"), MAX_PICTURE_BYTES) {
            Ok(bytes) => Some(bytes).filter(|b| crate::picture::emf_frame(b).is_some()),
            Err(ReadError::Missing) => None,
            Err(e) => return Err(e.cause("emf")),
        };
        Ok(Update {
            n,
            envelope,
            svg,
            png,
            emf,
            size,
        })
    }

    fn take_finish_refusal(&mut self) -> Option<String> {
        let path = self.dir.join("finished.txt");
        let text = match read_bounded(&path, MAX_SMALL_FILE_BYTES) {
            Ok(text) => text,
            Err(ReadError::Missing) => return None,
            Err(_) => {
                let _ = fs::remove_file(&path);
                return Some("unreadable".into());
            }
        };
        let _ = fs::remove_file(&path);
        let text = String::from_utf8_lossy(&text);
        let cause = text
            .trim()
            .strip_prefix("refused")
            .unwrap_or("unknown")
            .trim();
        Some(if cause.is_empty() {
            "unknown".to_string()
        } else {
            clean_text(cause)
        })
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // A running application keeps its folder: it reads `object.bin` and
        // the answers there.
        self.cleanup();
    }
}

/// Width and height from « W H » (points): two finite positive numbers.
fn parse_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut parts = text.split_whitespace();
    let w: f64 = parts.next()?.parse().ok()?;
    let h: f64 = parts.next()?.parse().ok()?;
    (parts.next().is_none() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0)
        .then_some((w, h))
}

/// Letters, digits and dashes only, at most 60 bytes: the answer stays one token.
fn clean_cause(cause: &str) -> String {
    let cleaned: String = cause
        .chars()
        .take(60)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "failed".into()
    } else {
        cleaned
    }
}

/// A cause read from a file: printable, one line, at most 200 bytes.
fn clean_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if out.len() + c.len_utf8() > 200 {
            break;
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

enum ReadError {
    Missing,
    NotRegular,
    TooLarge,
    Io,
}

impl ReadError {
    fn cause(&self, what: &'static str) -> &'static str {
        match (self, what) {
            (ReadError::TooLarge, _) => "too-large",
            (ReadError::Missing, "envelope") => "missing-envelope",
            (ReadError::Missing, "svg") => "missing-svg",
            (ReadError::Missing, "png") => "missing-png",
            (ReadError::Missing, _) => "missing-size",
            (ReadError::NotRegular, _) => "not-a-file",
            (ReadError::Io, _) => "unreadable",
        }
    }
}

/// A regular file of at most `limit` bytes. A link, a folder, a device or a
/// file that grows past the limit while it is read are refused.
fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            ReadError::Missing
        } else {
            ReadError::Io
        }
    })?;
    if !meta.is_file() {
        return Err(ReadError::NotRegular);
    }
    if meta.len() > limit {
        return Err(ReadError::TooLarge);
    }
    let file = retry(|| fs::File::open(path)).map_err(|_| ReadError::Io)?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::Io)?;
    if bytes.len() as u64 > limit {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

/// Writes `dir/name` through a temporary file and a rename, so that the
/// reader sees all of it or nothing. Retried for 2 s on Windows when the file
/// is held by someone else.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join(format!(".{name}.tmp"));
    let target = dir.join(name);
    retry(|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all().ok();
        drop(file);
        fs::rename(&tmp, &target)
    })
}

/// Windows error codes of a file held by another process: access denied, sharing violation.
fn is_transient_code(code: Option<i32>) -> bool {
    matches!(code, Some(5) | Some(32))
}

fn is_transient(e: &io::Error) -> bool {
    cfg!(windows)
        && (is_transient_code(e.raw_os_error()) || e.kind() == io::ErrorKind::PermissionDenied)
}

fn retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        match op() {
            Err(e) if is_transient(&e) && start.elapsed() < RETRY_FOR => {
                std::thread::sleep(RETRY_STEP)
            }
            other => return other,
        }
    }
}

/// A new private folder under `base` (owner only on Unix).
fn private_folder(base: &Path) -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    for _ in 0..100 {
        let name = format!(
            "stokesforge-ole-{}-{nanos:08x}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let dir = base.join(name);
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free folder name",
    ))
}

/// What to tell the application about an update the document had to store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Stored: answer `ok`.
    Stored,
    /// Not stored: answer `failed` with this cause.
    Failed(&'static str),
}

/// The answer to an update. `closing_without_saving`: the document is being
/// closed with `OLECLOSE_NOSAVE`, so it is past its saving and whatever the
/// container says, a « yes » would make the application drop work that is
/// stored nowhere: always `document-closed` (the application then refuses to
/// finish and keeps its window with the work). Otherwise `stored` says whether
/// OUR `Save` really ran during `SaveObject` (a container may answer S_OK
/// without calling it).
pub fn update_verdict(closing_without_saving: bool, stored: bool) -> Verdict {
    if closing_without_saving {
        Verdict::Failed("document-closed")
    } else if stored {
        Verdict::Stored
    } else {
        Verdict::Failed("not-saved")
    }
}

/// What a file looked like at one moment: size and modification time. Never the
/// creation time: NTFS « tunnelling » keeps it across the rename-over save of
/// Office, so it would say « unchanged » after a save (#628).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    len: u64,
    modified: std::time::SystemTime,
}

impl FileStamp {
    /// The stamp of the file at `path`; `None` when it is not a readable file.
    pub fn of(path: &Path) -> Option<FileStamp> {
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        Some(FileStamp {
            len: meta.len(),
            modified: meta.modified().ok()?,
        })
    }
}

/// The word of a `failed` the application tells in a sentence when the server
/// could not tell whether the document kept the change (#628).
pub const SAVE_UNCONFIRMED: &str = "save-unconfirmed";

/// What to do with a change stored into a document that is closing with a saving
/// option and whose decision (« Save changes? ») is not known yet (#628).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseVerdict {
    /// Not decided: keep the application waiting, look again later.
    Wait,
    /// The presentation file changed: the document kept the change, answer `ok`.
    Stored,
    /// Answer `failed` with this cause.
    Failed(&'static str),
}

/// The verdict from the presentation file. `stamp_at_close`: its stamp when
/// `Close` came (`None`: nothing detectable then: no container moniker, not a
/// local file, not in the Running Object Table). `stamp_now`: its stamp now
/// (`None`: the file is missing, which happens for an instant while Office
/// saves by renaming a new file over the old one: keep waiting while the
/// document is still in the table). `in_rot`: whether the document is still
/// registered in the Running Object Table (`None`: the call failed, so keep
/// waiting). Changed file: the user saved. Unchanged and gone from the table:
/// « Don't save ». Unchanged and still there: « Cancel », or not decided yet.
pub fn close_verdict(
    stamp_at_close: Option<FileStamp>,
    stamp_now: Option<FileStamp>,
    in_rot: Option<bool>,
) -> CloseVerdict {
    let Some(at_close) = stamp_at_close else {
        return CloseVerdict::Failed(SAVE_UNCONFIRMED);
    };
    let Some(now) = stamp_now else {
        return match in_rot {
            Some(false) => CloseVerdict::Failed(SAVE_UNCONFIRMED),
            Some(true) | None => CloseVerdict::Wait,
        };
    };
    if now != at_close {
        return CloseVerdict::Stored;
    }
    match in_rot {
        Some(false) => CloseVerdict::Failed("document-closed"),
        Some(true) | None => CloseVerdict::Wait,
    }
}

/// The name of the document to show: a container hands over a full path (Word)
/// or a plain name. The text after the last `\` or `/`, trimmed; the whole
/// text (trimmed) when that is empty.
pub fn document_file_name(text: &str) -> String {
    let tail = text.rsplit(['\\', '/']).next().unwrap_or(text).trim();
    if tail.is_empty() {
        text.trim().to_string()
    } else {
        tail.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_of_a_document_closed_without_saving_is_never_stored() {
        assert_eq!(
            update_verdict(true, true),
            Verdict::Failed("document-closed")
        );
        assert_eq!(
            update_verdict(true, false),
            Verdict::Failed("document-closed")
        );
        assert_eq!(update_verdict(false, true), Verdict::Stored);
        assert_eq!(update_verdict(false, false), Verdict::Failed("not-saved"));
    }

    fn stamp(len: u64, secs: u64) -> Option<FileStamp> {
        Some(FileStamp {
            len,
            modified: std::time::UNIX_EPOCH + Duration::from_secs(secs),
        })
    }

    /// #628. Witness: swap `Wait` and `document-closed`.
    #[test]
    fn the_presentation_file_and_the_table_decide_a_close() {
        let unconfirmed = CloseVerdict::Failed(SAVE_UNCONFIRMED);
        // Saved: the file changed, whatever the table says.
        for rot in [Some(true), Some(false), None] {
            assert_eq!(
                close_verdict(stamp(10, 1), stamp(11, 2), rot),
                CloseVerdict::Stored
            );
        }
        // Same size, later time: changed too.
        assert_eq!(
            close_verdict(stamp(10, 1), stamp(10, 2), Some(true)),
            CloseVerdict::Stored
        );
        // Unchanged: left the table = « Don't save », still there = « Cancel ».
        assert_eq!(
            close_verdict(stamp(10, 1), stamp(10, 1), Some(false)),
            CloseVerdict::Failed("document-closed")
        );
        assert_eq!(
            close_verdict(stamp(10, 1), stamp(10, 1), Some(true)),
            CloseVerdict::Wait
        );
        // The table cannot be asked: keep waiting.
        assert_eq!(
            close_verdict(stamp(10, 1), stamp(10, 1), None),
            CloseVerdict::Wait
        );
        // Nothing detectable at Close, or the file gone with the document.
        assert_eq!(close_verdict(None, stamp(10, 1), Some(true)), unconfirmed);
        assert_eq!(close_verdict(None, None, None), unconfirmed);
        assert_eq!(close_verdict(stamp(10, 1), None, Some(false)), unconfirmed);
        // Missing for an instant while Office renames its new file over the old
        // one: the document is still open, so wait.
        assert_eq!(
            close_verdict(stamp(10, 1), None, Some(true)),
            CloseVerdict::Wait
        );
        assert_eq!(close_verdict(stamp(10, 1), None, None), CloseVerdict::Wait);
    }

    #[test]
    fn rewriting_a_file_changes_its_stamp_and_a_missing_one_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("deck.pptx");
        assert_eq!(FileStamp::of(&file), None);
        fs::write(&file, b"one").unwrap();
        let first = FileStamp::of(&file).unwrap();
        assert_eq!(FileStamp::of(&file), Some(first));
        fs::write(&file, b"longer text").unwrap();
        assert_ne!(FileStamp::of(&file), Some(first));
        assert_eq!(FileStamp::of(dir.path()), None, "a folder is no file");
    }

    #[test]
    fn the_document_is_shown_by_its_file_name() {
        assert_eq!(document_file_name(r"C:\Users\a\Doc 1.docx"), "Doc 1.docx");
        assert_eq!(document_file_name("/home/a/report.odt"), "report.odt");
        assert_eq!(
            document_file_name("https://host/dir/My%20File.docx"),
            "My%20File.docx"
        );
        assert_eq!(document_file_name("  plain.docx "), "plain.docx");
        assert_eq!(document_file_name(r"C:\dir\"), r"C:\dir\");
        assert_eq!(document_file_name("/"), "/");
        assert_eq!(document_file_name(""), "");
    }

    #[test]
    fn size_is_two_positive_finite_numbers() {
        assert_eq!(parse_size(b"300 200\n"), Some((300.0, 200.0)));
        assert_eq!(parse_size(b"300.5 200.25"), Some((300.5, 200.25)));
        for bad in [
            "",
            "300",
            "300 200 100",
            "0 10",
            "10 -1",
            "nan 4",
            "inf 4",
            "a b",
            "1e400 5",
        ] {
            assert_eq!(parse_size(bad.as_bytes()), None, "{bad:?}");
        }
        assert_eq!(parse_size(&[0xFF, 0xFE]), None);
    }

    #[test]
    fn a_cause_stays_one_token() {
        assert_eq!(clean_cause("not saved: ok?"), "not-saved--ok-");
        assert_eq!(clean_cause(""), "failed");
        assert_eq!(clean_cause(&"x".repeat(100)).len(), 60);
    }

    #[test]
    fn a_text_read_from_a_file_is_one_short_line() {
        assert_eq!(clean_text("a\nb\tc"), "a b c");
        assert!(clean_text(&"é".repeat(500)).len() <= 200);
    }

    #[test]
    fn only_the_windows_codes_of_a_held_file_are_retried() {
        assert!(is_transient_code(Some(5)));
        assert!(is_transient_code(Some(32)));
        assert!(!is_transient_code(Some(2)));
        assert!(!is_transient_code(None));
    }

    #[test]
    fn a_failing_launch_leaves_no_folder() {
        let base = tempfile::tempdir().unwrap();
        let r = Link::launch_in(base.path(), b"SFGP-envelope", |_| {
            Err(io::Error::other("no app"))
        });
        assert!(r.is_err());
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_foreign_envelope_is_refused_before_anything_is_made() {
        let base = tempfile::tempdir().unwrap();
        let r = Link::launch_in(base.path(), b"NOPE", |_| unreachable!());
        assert!(r.is_err());
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    }
}
