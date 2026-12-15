//! The OLE object: `IOleObject`, `IDataObject`, `IPersistStorage`.
//!
//! A document (Word, PowerPoint, LibreOffice) holds the object as a storage
//! with two streams, `Native` (the envelope of the graph, opaque here) and
//! `Preview` (an enhanced metafile). A double-click starts the application on
//! the envelope (`link::Link`); every update it sends is put into the
//! document through `IOleClientSite::SaveObject`, the way a container expects
//! an embedded object to behave.
//!
//! Everything here runs on ONE thread, the main thread of the server (an STA).
//! Hence `Agile = false` on every `#[implement]`: an agile object (the default
//! of the macro: `IAgileObject` and a free-threaded marshaler are added) gets
//! its calls on a pool thread, away from the thread that owns the message
//! loop, and the window of the document freezes. Measured on Windows; Wine does
//! not show it. `tests/agile_guard.rs` reads the sources and fails if one
//! `#[implement(` lacks it.
//!
//! No `RefCell` borrow is held across a call that leaves the process or may
//! pump messages (`SaveObject`, `OnShowWindow`, `SendOnClose`...): handles are
//! cloned out first, then the borrow is dropped.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::{RegisterClipboardFormatW, METAFILEPICT};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::SHCreateStdEnumFmtEtc;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::extent::{same_width, Extent};
use crate::ids::{CLSID, USER_TYPE};
use crate::link::{
    close_verdict, document_file_name, sibling_app, update_verdict, CloseVerdict, Event, FileStamp,
    Link, Update, Verdict,
};
use crate::picture;
use crate::storage;
use crate::trace::{code, log, metafile_pict, MetafilePict};

const CF_METAFILEPICT: u16 = 3;
const CF_ENHMETAFILE: u16 = 14;

/// A busy container is asked again every 500 ms, for 60 s in all.
const RETRY_EVERY: Duration = Duration::from_millis(500);
const RETRY_FOR: Duration = Duration::from_secs(60);
/// The application is told « wait » again this often (it waits 15 s each time).
const RENEW_WAIT_EVERY: Duration = Duration::from_secs(10);
/// How long Close waits for the application to give its last update back.
const FINISH_WAIT: Duration = Duration::from_secs(20);
/// How long `IPersistStorage::Save` waits for the application to send its
/// unsent changes (#579). Past it, the last accepted state is stored.
const FLUSH_WAIT: Duration = Duration::from_secs(10);
/// How long an update that answered a `flush` of `IsDirty` or `GetData` waits
/// for the document's own save (or its `Close`) before it is put into the
/// document by `SaveObject`, the way an update of Ctrl+S is (#579: the user
/// may have answered « Cancel » to the question of Word).
const HOLD_FOR: Duration = Duration::from_secs(60);

/// How often a change stored by a closing document is checked against the
/// presentation file (#628). The table of running objects is a call to rpcss.
const CONFIRM_EVERY: Duration = Duration::from_secs(1);
/// How long a change stored by a closing document waits for its verdict before
/// the server gives up and answers `save-unconfirmed`: `None` = no limit, the
/// user may leave the question « Save changes? » open as long as they like
/// (#628, choice « unlimited wait »; set `Some(..)` to bound it).
const CONFIRM_LIMIT: Option<Duration> = None;

/// Objects alive, locks of the class factory, edit sessions not yet over.
static OBJECTS: AtomicI32 = AtomicI32::new(0);
static LOCKS: AtomicI32 = AtomicI32::new(0);
static SESSIONS: AtomicI32 = AtomicI32::new(0);
/// An object was created at least once (the idle watchdog looks at it).
pub(crate) static USED: AtomicBool = AtomicBool::new(false);

/// Id of the timer of the host window that ends the server, and its delay.
pub(crate) const QUIT_TIMER: usize = 78;
const QUIT_DELAY_MS: u32 = 300;
/// The hidden host window of the main thread (`server`), as an integer.
static HOST_WINDOW: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn set_host_window(hwnd: HWND) {
    HOST_WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
}

thread_local! {
    /// The object whose edit session is running. It keeps the object alive on
    /// purpose: the session goes on when the container let go of it, and is
    /// dropped when the application ends (`release_session`).
    static ACTIVE: RefCell<Option<ComObject<GraphObject>>> = const { RefCell::new(None) };
    /// Depth of `process` on the stack. The timer skips a pass while one runs
    /// (a `SaveObject` may pump messages and bring the timer back); `Close`
    /// may arrive INSIDE such a pass (the container calls it from its
    /// `OnSave`) and must keep polling, so it calls `process` anyway.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn lock_server(lock: bool) {
    if lock {
        LOCKS.fetch_add(1, Ordering::SeqCst);
    } else {
        LOCKS.fetch_sub(1, Ordering::SeqCst);
        maybe_quit();
    }
}

pub(crate) fn nothing_alive() -> bool {
    OBJECTS.load(Ordering::SeqCst) <= 0
        && LOCKS.load(Ordering::SeqCst) <= 0
        && SESSIONS.load(Ordering::SeqCst) <= 0
}

/// The server leaves when the last object is released, no lock remains and no
/// edit session is left.
///
/// Not at once: the reply of the call that released the last object is still
/// to be sent (seen on Wine: `Close` answered « call failed » when the process
/// went away first). A timer of the host window looks again in 300 ms, and the
/// server leaves then if nothing came back (`server::host_proc`).
fn maybe_quit() {
    if USED.load(Ordering::SeqCst) && nothing_alive() {
        log(|| "server: nothing left, leaving soon".into());
        let host = HWND(HOST_WINDOW.load(Ordering::SeqCst) as *mut c_void);
        unsafe {
            SetTimer(Some(host), QUIT_TIMER, QUIT_DELAY_MS, None);
        }
    }
}

fn fail(code: HRESULT) -> Error {
    Error::from_hresult(code)
}

/// A COM entry point: logs, and turns a panic into `E_UNEXPECTED` instead of
/// letting it cross the boundary.
fn guarded<T>(name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    log(|| format!("> {name}"));
    let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        log(|| format!("! panic in {name}"));
        Err(fail(E_UNEXPECTED))
    });
    log(|| format!("< {name} = {}", code(&result)));
    result
}

/// What a failed `SaveObject` tells: the container is busy now, ask again.
fn is_busy(e: &Error) -> bool {
    const RPC_E_CALL_REJECTED: i32 = 0x8001_0001_u32 as i32;
    const RPC_E_SERVERCALL_RETRYLATER: i32 = 0x8001_010A_u32 as i32;
    matches!(
        e.code().0,
        RPC_E_CALL_REJECTED | RPC_E_SERVERCALL_RETRYLATER
    )
}

/// What a failed `SaveObject` tells: the document is gone.
fn is_disconnected(e: &Error) -> bool {
    const RPC_E_DISCONNECTED: i32 = 0x8001_0108_u32 as i32;
    const RPC_E_SERVER_DIED: i32 = 0x8001_0007_u32 as i32;
    const RPC_E_SERVER_DIED_DNE: i32 = 0x8001_0012_u32 as i32;
    const RPC_S_SERVER_UNAVAILABLE: i32 = 0x8007_06BA_u32 as i32;
    matches!(
        e.code().0,
        RPC_E_DISCONNECTED | RPC_E_SERVER_DIED | RPC_E_SERVER_DIED_DNE | RPC_S_SERVER_UNAVAILABLE
    )
}

/// An update `SaveObject` kept refusing: asked again every 500 ms for 60 s.
struct Retry {
    n: u64,
    started: Instant,
    next: Instant,
    last_wait: Instant,
}

/// The edit session of an object: the application and the file transport.
struct Session {
    link: Link,
    exited: bool,
    /// `finished.txt`: the application cannot finish and keeps its window.
    refused: bool,
    /// The application was told the document is gone: no more updates.
    gone: bool,
    retry: Option<Retry>,
}

/// What the server can see of the document of the container (#628). Never
/// logged: the moniker, the path.
struct Probe {
    moniker: Option<IMoniker>,
    path: Option<PathBuf>,
    /// The file stamp when `Close` came. `None`: nothing detectable then (no
    /// moniker, not a local file, not in the table of running objects).
    at_close: Option<FileStamp>,
}

/// A change stored into a document that is closing with a saving option, and
/// whose fate (« Save changes? ») is decided from the presentation file (#628).
struct Unconfirmed {
    n: u64,
    since: Instant,
    last_wait: Instant,
    last_probe: Instant,
    probe: Probe,
}

/// The state before an update, kept until `SaveObject` took it.
struct Previous {
    envelope: Vec<u8>,
    preview: Option<Vec<u8>>,
    extent: Extent,
    dirty: bool,
}

struct State {
    envelope: Vec<u8>,
    preview: Option<Vec<u8>>,
    extent: Extent,
    dirty: bool,
    /// How many times OUR `Save` really ran: a container that answers
    /// `SaveObject` with S_OK without calling it (LibreOffice) is caught by it.
    saves: u32,
    /// `Save` ran and `SaveCompleted` did not come yet (the OLE protocol).
    save_pending: bool,
    /// The update whose `SaveObject` is under way, and the value of `saves`
    /// when it started. A `Close` that arrives meanwhile (a container may
    /// close right after saving, before our call returns) can then tell the
    /// application the update is stored.
    in_flight: Option<(u64, u32)>,
    storage: Option<IStorage>,
    client: Option<IOleClientSite>,
    ole_holder: Option<IOleAdviseHolder>,
    data_holder: Option<IDataAdviseHolder>,
    host_document: String,
    session: Option<Session>,
    previous: Option<Previous>,
    shown: bool,
    locked: bool,
    closing: bool,
    /// Closing with `OLECLOSE_NOSAVE`: the document is past its saving, so no
    /// update is ever answered `ok` (`link::update_verdict`).
    closing_nosave: bool,
    /// The document was told the object is closed; nothing is sent to it any more.
    ended: bool,
    /// Inside `Save`, waiting for the application to send its changes (#579):
    /// an update then only installs, it never calls `SaveObject` (we are
    /// already inside the document's own save).
    flushing: bool,
    /// `flush` was written for the current `pending` and not served yet:
    /// `IsDirty` (asked several times by one save) writes it once.
    flush_asked: bool,
    /// `IsDirty` wrote a `flush` that the application has not served yet: the
    /// update that answers it is held like one taken inside `Save` (#579).
    flush_out: bool,
    /// The update that answered a `flush` (of `Save`, `IsDirty` or `GetData`),
    /// installed and not yet in the document, with the time of the last `wait`:
    /// answered `ok` by the `SaveCompleted` of a save in place, `failed
    /// document-closed` by a `Close(NOSAVE)` that comes first. Never put into
    /// the document by `SaveObject` before `HOLD_FOR`: the container may be
    /// asking « Save? » and the answer may be « Don't save » (Word, third trial).
    flush_taken: Option<(u64, Instant)>,
    /// When the update of `flush_taken` was installed.
    held_since: Option<Instant>,
    /// The last `Save` was in place (`fSameAsLoad`): its `SaveCompleted` stores
    /// the update held. A copy elsewhere (`fSameAsLoad` FALSE, no new storage)
    /// does not.
    save_in_place: bool,
    /// `OleSave` for a copy (Embed Source): never flushes, never answers `ok`.
    internal_save: bool,
    /// The probe taken at the start of a `Close` with a saving option, for an
    /// update that may arrive during it (#628).
    close_probe: Option<Probe>,
    /// An update stored by a closing document, not answered: `wait` meanwhile,
    /// the verdict from the presentation file (`confirm_due`). Distinct from
    /// `flush_taken`, which `hold_over`, `flush_wanted` and `SaveCompleted` read.
    unconfirmed: Option<Unconfirmed>,
}

#[implement(IOleObject, IDataObject, IPersistStorage, Agile = false)]
pub struct GraphObject {
    st: RefCell<State>,
}

type Me = ComObject<GraphObject>;

impl GraphObject {
    pub fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        USED.store(true, Ordering::SeqCst);
        GraphObject {
            st: RefCell::new(State {
                envelope: Vec::new(),
                preview: None,
                extent: Extent::DEFAULT,
                dirty: false,
                saves: 0,
                save_pending: false,
                in_flight: None,
                storage: None,
                client: None,
                ole_holder: None,
                data_holder: None,
                host_document: String::new(),
                session: None,
                previous: None,
                shown: false,
                locked: false,
                closing: false,
                closing_nosave: false,
                ended: false,
                flushing: false,
                flush_asked: false,
                flush_out: false,
                flush_taken: None,
                held_since: None,
                save_in_place: false,
                internal_save: false,
                close_probe: None,
                unconfirmed: None,
            }),
        }
    }
}

impl Default for GraphObject {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GraphObject {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
        log(|| "object released".into());
        maybe_quit();
    }
}

// ---------- timer ----------

/// Called every 100 ms on the main thread by the timer of the hidden window.
pub(crate) fn tick() {
    if DEPTH.with(|d| d.get()) > 0 {
        return;
    }
    if let Some(me) = ACTIVE.with(|a| a.borrow().clone()) {
        process(&me);
    }
}

struct DepthGuard;

impl DepthGuard {
    fn enter() -> DepthGuard {
        DEPTH.with(|d| d.set(d.get() + 1));
        DepthGuard
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get() - 1));
    }
}

fn with_session<R>(me: &Me, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    me.st.borrow_mut().session.as_mut().map(f)
}

/// One pass over the transport: events, answers, retries, the end.
fn process(me: &Me) {
    let _guard = DepthGuard::enter();
    // Looked at BEFORE the poll: the application writes its update, then
    // removes `flush`; gone already, the update that served it (if any) is in
    // this poll.
    let flush_file = with_session(me, |s| s.link.dir().join("flush").exists()).unwrap_or(false);
    let events = with_session(me, |s| s.link.poll()).unwrap_or_default();
    for event in events {
        match event {
            Event::Update(update) => on_update(me, update),
            Event::FinishRefused { cause } => {
                log(|| format!("finish refused: {cause}"));
                with_session(me, |s| s.refused = true);
            }
            Event::Exited { code } => {
                log(|| format!("application exited with {code}"));
                with_session(me, |s| s.exited = true);
            }
        }
    }
    if !flush_file {
        // Served with nothing to send, or by an update of this poll.
        me.st.borrow_mut().flush_out = false;
    }
    let flushing = me.st.borrow().flushing;
    if !flushing {
        retry_due(me);
        hold_over(me);
    }
    renew_flush_wait(me);
    confirm_due(me);
    let (exited, retrying, closing, ended) = {
        let st = me.st.borrow();
        match &st.session {
            Some(s) => (s.exited, s.retry.is_some(), st.closing, st.ended),
            None => return,
        }
    };
    // While `Save` waits for the application nothing is torn down: that waits
    // until `Save` returns.
    if exited && !retrying && !closing && !flushing {
        if !ended {
            end_after_exit(me);
        }
        release_session(me);
    }
}

/// Whether the edit session is over: the application ended and every update was treated.
fn session_over(me: &Me) -> bool {
    let st = me.st.borrow();
    st.session
        .as_ref()
        .is_none_or(|s| s.exited && s.retry.is_none())
}

/// Drops the session once the application has ended: removes its folder, lets
/// the server leave when nothing else is alive.
fn release_session(me: &Me) {
    me.st.borrow_mut().unconfirmed = None;
    let session = me.st.borrow_mut().session.take();
    if let Some(mut session) = session {
        session.link.cleanup();
        SESSIONS.fetch_sub(1, Ordering::SeqCst);
        log(|| "session released".into());
    }
    // One object per process (the class object is single use): the slot is ours.
    ACTIVE.with(|a| *a.borrow_mut() = None);
    maybe_quit();
}

/// The update taken by `Save` is answered by `SaveCompleted`; if that is late the
/// application is told to wait again, before its own 15 s are over.
fn renew_flush_wait(me: &Me) {
    let due = {
        let st = me.st.borrow();
        st.flush_taken
            .filter(|(_, last)| last.elapsed() >= RENEW_WAIT_EVERY)
            .map(|(n, _)| n)
    };
    if let Some(n) = due {
        with_session(me, |s| {
            let _ = s.link.wait(n);
        });
        me.st.borrow_mut().flush_taken = Some((n, Instant::now()));
    }
}

/// An update held for the document's save that waited `HOLD_FOR` in vain (no
/// save, no close: « Cancel » in the container): it goes by `SaveObject`.
fn hold_over(me: &Me) {
    let due = {
        let st = me.st.borrow();
        let idle = !st.flushing && !st.save_pending && !st.closing && !st.ended;
        st.flush_taken
            .filter(|_| idle && st.held_since.is_some_and(|t| t.elapsed() >= HOLD_FOR))
            .map(|(n, _)| n)
    };
    if let Some(n) = due {
        me.st.borrow_mut().flush_taken = None;
        log(|| format!("update {n} held in vain: SaveObject"));
        let now = Instant::now();
        try_save(me, n, now, now);
    }
}

// ---------- updates ----------

fn on_update(me: &Me, mut update: Update) {
    let n = update.n;
    let (gone, nosave) = {
        let st = me.st.borrow();
        (
            st.ended || st.session.as_ref().is_none_or(|s| s.gone),
            st.closing_nosave,
        )
    };
    if gone {
        let _ = with_session(me, |s| s.link.failed(n, "document-closed"));
        return;
    }
    if nosave {
        // The document closes without saving: nothing is put into it, not even
        // by `SaveObject` (a container would store it in a document it then
        // drops). The application keeps the work.
        finish_failed(me, n, "document-closed", false);
        return;
    }
    // Keep the previous state, install the new one.
    let new_preview = update.emf.take();
    let (hold, flushing) = {
        let mut st = me.st.borrow_mut();
        let old_extent = st.extent;
        let new_extent = same_width(old_extent, update.size);
        log(|| {
            format!(
                "update: same_width {}x{} -> {}x{}, EMF frame {:?}",
                old_extent.cx,
                old_extent.cy,
                new_extent.cx,
                new_extent.cy,
                new_preview.as_deref().and_then(picture::emf_frame)
            )
        });
        // The picture handed out says the same size as the extent reported.
        let new_preview = new_preview.map(|emf| picture::with_extent(&emf, new_extent));
        let flushing = st.flushing;
        // Inside a Close with a saving option nothing is held for « the document's
        // save » (it is under way): the update goes by `SaveObject` (#628).
        let saving_close = st.closing && !st.closing_nosave;
        let hold = flushing || (st.flush_out && !saving_close);
        let previous = Previous {
            envelope: std::mem::replace(&mut st.envelope, update.envelope),
            preview: std::mem::replace(&mut st.preview, new_preview),
            extent: std::mem::replace(&mut st.extent, new_extent),
            dirty: st.dirty,
        };
        st.previous = Some(previous);
        st.dirty = true;
        if hold {
            // It answers a `flush` of ours: held for the document's own save,
            // whose `SaveCompleted` answers (a `Save` stores it, an `IsDirty` or a
            // `GetData` waits for one).
            st.flush_taken = Some((n, Instant::now()));
            st.held_since = Some(Instant::now());
            st.flush_asked = false;
            st.flush_out = false;
        }
        (hold, flushing)
    };
    send_data_change(me);
    if flushing {
        // We are inside the document's own save: no layout request, no `SaveObject`.
        log(|| format!("update {n} installed for the save under way"));
        return;
    }
    // No `RequestNewObjectLayout` when the extent changes: PowerPoint resizes the
    // shape for it AND again for the new picture, so the change of height counts
    // twice (240 x 150 pt became 241.5 x 216.75 instead of 240 x 180, measured by
    // COM in PowerPoint 2024). Without it PowerPoint and Word both take the new
    // picture's size once (Word: same result either way).
    if hold {
        // No `SaveObject`: the container asked `IsDirty` or the picture, it is
        // saving or asking « Save? »; its answer decides.
        log(|| format!("update {n} held for the document's save"));
        return;
    }
    let now = Instant::now();
    try_save(me, n, now, now);
}

/// `SaveObject` for update `n`, then the answer to the application.
fn try_save(me: &Me, n: u64, started: Instant, last_wait: Instant) {
    let (site, saves_before) = {
        let st = me.st.borrow();
        (st.client.clone(), st.saves)
    };
    let Some(site) = site else {
        finish_failed(me, n, "no-document", true);
        return;
    };
    me.st.borrow_mut().in_flight = Some((n, saves_before));
    let result = unsafe { site.SaveObject() };
    log(|| format!("SaveObject = {}", code(&result)));
    let (saved, nosave) = {
        let mut st = me.st.borrow_mut();
        st.in_flight = None;
        (st.saves > saves_before, st.closing_nosave)
    };
    log(|| format!("our Save ran during SaveObject: {saved}"));
    // Closing without saving: the container may or may not have taken the
    // update, the answer is `failed document-closed` all the same, with no
    // retry. The state stays installed (the application keeps the work).
    if nosave {
        if let Verdict::Failed(cause) = update_verdict(true, saved) {
            finish_failed(me, n, cause, false);
        }
        return;
    }
    match result {
        Ok(()) if saved => {
            me.st.borrow_mut().previous = None;
            if !defer_to_verdict(me, n) {
                with_session(me, |s| {
                    s.retry = None;
                    let _ = s.link.ok(n);
                });
            }
            let holder = me.st.borrow().ole_holder.clone();
            if let Some(holder) = holder {
                let result = unsafe { holder.SendOnSave() };
                log(|| format!("SendOnSave = {}", code(&result)));
            }
        }
        // The container said yes and did not call our Save (LibreOffice does
        // this): nothing was stored. The state stays, dirty, so that the next
        // real save (or Close) stores it; the application keeps its work.
        Ok(()) => finish_failed(me, n, "not-saved", false),
        Err(e) if is_busy(&e) => {
            let now = Instant::now();
            if now.duration_since(started) >= RETRY_FOR {
                finish_failed(me, n, "container-busy", true);
                return;
            }
            // « wait » at once, then again before the application's 15 s are over.
            let first = last_wait == started;
            let mut wait_sent = last_wait;
            if first || now.duration_since(last_wait) >= RENEW_WAIT_EVERY {
                wait_sent = now;
                with_session(me, |s| {
                    let _ = s.link.wait(n);
                });
            }
            with_session(me, |s| {
                s.retry = Some(Retry {
                    n,
                    started,
                    next: now + RETRY_EVERY,
                    last_wait: wait_sent,
                })
            });
        }
        Err(e) if is_disconnected(&e) => {
            // The document is gone for good: tell the application, send nothing more.
            finish_failed(me, n, "document-closed", true);
            with_session(me, |s| {
                s.gone = true;
                let _ = s.link.gone();
            });
            let mut st = me.st.borrow_mut();
            st.ended = true;
            st.client = None;
            st.ole_holder = None;
            st.data_holder = None;
            st.shown = false;
            st.locked = false;
        }
        Err(_) => finish_failed(me, n, "save-refused", true),
    }
}

/// Answers `failed`, and puts the previous state back when `restore`.
fn finish_failed(me: &Me, n: u64, cause: &str, restore: bool) {
    log(|| format!("update {n} failed: {cause}"));
    let restored = {
        let mut st = me.st.borrow_mut();
        match (restore, st.previous.take()) {
            (true, Some(p)) => {
                st.envelope = p.envelope;
                st.preview = p.preview;
                st.extent = p.extent;
                st.dirty = p.dirty;
                true
            }
            _ => false,
        }
    };
    with_session(me, |s| {
        s.retry = None;
        let _ = s.link.failed(n, cause);
    });
    if restored {
        send_data_change(me);
    }
}

fn retry_due(me: &Me) {
    let due = {
        let st = me.st.borrow();
        st.session
            .as_ref()
            .and_then(|s| s.retry.as_ref())
            .filter(|r| Instant::now() >= r.next)
            .map(|r| (r.n, r.started, r.last_wait))
    };
    if let Some((n, started, last_wait)) = due {
        try_save(me, n, started, last_wait);
    }
}

fn send_data_change(me: &Me) {
    let holder = me.st.borrow().data_holder.clone();
    if let Some(holder) = holder {
        let data: IDataObject = me.to_interface();
        let result = unsafe { holder.SendOnDataChange(&data, None, 0) };
        log(|| format!("SendOnDataChange = {}", code(&result)));
    }
}

/// `SaveObject` and `OnSave` for a dirty object (the end of a session).
fn save_object(me: &Me) {
    let site = me.st.borrow().client.clone();
    if let Some(site) = site {
        let result = unsafe { site.SaveObject() };
        log(|| format!("SaveObject = {}", code(&result)));
    }
    let holder = me.st.borrow().ole_holder.clone();
    if let Some(holder) = holder {
        let _ = unsafe { holder.SendOnSave() };
    }
}

// ---------- change stored by a closing document (#628) ----------

/// One call to the table of running objects: is the moniker registered?
/// `None` when the table cannot be asked.
fn in_running_table(moniker: &IMoniker) -> Option<bool> {
    unsafe {
        let table = GetRunningObjectTable(0).ok()?;
        let result = (Interface::vtable(&table).IsRunning)(
            Interface::as_raw(&table),
            Interface::as_raw(moniker),
        );
        // `IsRunning` answers S_FALSE for « not there », which a `Result` hides.
        if result == S_OK {
            Some(true)
        } else if result == S_FALSE {
            Some(false)
        } else {
            None
        }
    }
}

/// The display name of a moniker (for a file moniker, the path).
fn moniker_path(moniker: &IMoniker) -> Option<PathBuf> {
    unsafe {
        let context = CreateBindCtx(0).ok()?;
        let name = moniker.GetDisplayName(&context, None::<&IMoniker>).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const c_void));
        text.filter(|t| !t.is_empty()).map(PathBuf::from)
    }
}

/// Looks at the document of the container: its moniker (only if it has one:
/// never `OLEGETMONIKER_FORCEASSIGN`, which would change the document), the
/// file behind it, whether it is in the table of running objects. Logs return
/// codes and booleans only, never the path or the name.
fn probe_container(site: Option<IOleClientSite>, when: &str) -> Probe {
    let got = site
        .map(|site| unsafe { site.GetMoniker(OLEGETMONIKER_ONLYIFTHERE, OLEWHICHMK_CONTAINER) });
    if let Some(result) = &got {
        log(|| format!("probe {when}: GetMoniker = {}", code(result)));
    }
    let moniker = got.and_then(|r| r.ok());
    let path = moniker.as_ref().and_then(moniker_path);
    let stamp = path.as_deref().and_then(FileStamp::of);
    let in_table = moniker.as_ref().and_then(in_running_table);
    log(|| {
        format!(
            "probe {when}: moniker {}, local file {}, in the running table {:?}",
            moniker.is_some(),
            stamp.is_some(),
            in_table
        )
    });
    Probe {
        moniker,
        path,
        at_close: if in_table == Some(true) { stamp } else { None },
    }
}

/// The update `n`, stored by a document closing with a saving option, is not
/// answered `ok` (the container may ask « Save changes? » only after `Close`
/// returns, and the answer « Don't save » drops it): the application is told
/// `wait` at once and `confirm_due` decides from the presentation file.
/// False when this is not such a close (answer `ok` as ever).
fn defer_to_verdict(me: &Me, n: u64) -> bool {
    let probe = {
        let mut st = me.st.borrow_mut();
        if !st.closing || st.closing_nosave {
            return false;
        }
        match st.close_probe.take() {
            Some(probe) => probe,
            None => return false,
        }
    };
    with_session(me, |s| {
        s.retry = None;
        let _ = s.link.wait(n);
    });
    let now = Instant::now();
    me.st.borrow_mut().unconfirmed = Some(Unconfirmed {
        n,
        since: now,
        last_wait: now,
        last_probe: now,
        probe,
    });
    log(|| format!("update {n} stored, answered wait: the verdict comes from the file"));
    true
}

/// After the `Close` returned: looks at the presentation file about once a
/// second and gives the verdict (`link::close_verdict`), renewing `wait` every
/// 10 s meanwhile. Never inside `Close` itself.
fn confirm_due(me: &Me) {
    let due = {
        let st = me.st.borrow();
        if !st.ended || st.closing {
            return;
        }
        let running = st.session.as_ref().is_some_and(|s| !s.exited && !s.gone);
        match &st.unconfirmed {
            Some(u) if running && u.last_probe.elapsed() >= CONFIRM_EVERY => Some((
                u.n,
                u.since,
                u.last_wait,
                u.probe.moniker.clone(),
                u.probe.path.clone(),
                u.probe.at_close,
            )),
            _ => None,
        }
    };
    let Some((n, since, last_wait, moniker, path, at_close)) = due else {
        return;
    };
    // The table first, the file after: a save that ends with the document
    // leaving the table is seen in the file.
    let in_table = moniker.as_ref().and_then(in_running_table);
    let now = path.as_deref().and_then(FileStamp::of);
    let mut verdict = close_verdict(at_close, now, in_table);
    if verdict == CloseVerdict::Wait && CONFIRM_LIMIT.is_some_and(|limit| since.elapsed() >= limit)
    {
        verdict = CloseVerdict::Failed(crate::link::SAVE_UNCONFIRMED);
    }
    log(|| {
        format!(
            "verdict for update {n}: {verdict:?} (table {in_table:?}, file {}, changed {})",
            now.is_some(),
            now != at_close
        )
    });
    match verdict {
        CloseVerdict::Wait => {
            let renew = last_wait.elapsed() >= RENEW_WAIT_EVERY;
            if renew {
                with_session(me, |s| {
                    let _ = s.link.wait(n);
                });
            }
            let mut st = me.st.borrow_mut();
            if let Some(u) = st.unconfirmed.as_mut() {
                u.last_probe = Instant::now();
                if renew {
                    u.last_wait = u.last_probe;
                }
            }
        }
        CloseVerdict::Stored => {
            me.st.borrow_mut().unconfirmed = None;
            with_session(me, |s| {
                let _ = s.link.ok(n);
            });
        }
        CloseVerdict::Failed(cause) => {
            me.st.borrow_mut().unconfirmed = None;
            // Like Word's « Don't save »: the application keeps its window and
            // its work, and says why.
            finish_failed(me, n, cause, false);
            with_session(me, |s| {
                s.gone = true;
                let _ = s.link.gone();
            });
        }
    }
}

// ---------- end of a session ----------

/// OnShowWindow(FALSE), unlock, SendOnClose, disconnect. The session stays
/// when the application still runs (it keeps its window; its folder is
/// removed when it ends).
fn teardown(me: &Me) {
    let (site, holder, shown, locked) = {
        let mut st = me.st.borrow_mut();
        let taken = (st.client.take(), st.ole_holder.take(), st.shown, st.locked);
        st.data_holder = None;
        st.shown = false;
        st.locked = false;
        st.ended = true;
        taken
    };
    let unknown: IUnknown = me.to_interface();
    unsafe {
        if let (Some(site), true) = (&site, shown) {
            let result = site.OnShowWindow(false);
            log(|| format!("OnShowWindow(FALSE) = {}", code(&result)));
        }
        if locked {
            let result = CoLockObjectExternal(&unknown, false, true);
            log(|| format!("CoLockObjectExternal(FALSE) = {}", code(&result)));
        }
        if let Some(holder) = &holder {
            let result = holder.SendOnClose();
            log(|| format!("SendOnClose = {}", code(&result)));
        }
        let result = CoDisconnectObject(&unknown, None);
        log(|| format!("CoDisconnectObject = {}", code(&result)));
    }
}

/// The application ended by itself: its last update was treated, now the
/// same end as Close, without waiting.
fn end_after_exit(me: &Me) {
    me.st.borrow_mut().closing = true;
    let dirty = me.st.borrow().dirty;
    if dirty {
        save_object(me);
    }
    teardown(me);
    me.st.borrow_mut().closing = false;
}

/// Pumps messages (incoming COM calls included) until `done`, or `limit`.
fn pump_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    let mut last_poll = Instant::now() - Duration::from_secs(1);
    unsafe {
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    // Leave the quit for the main loop.
                    PostQuitMessage(msg.wParam.0 as i32);
                    return done();
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if last_poll.elapsed() >= Duration::from_millis(100) {
                last_poll = Instant::now();
                if let Some(me) = ACTIVE.with(|a| a.borrow().clone()) {
                    process(&me);
                }
            }
            if done() {
                return true;
            }
            if start.elapsed() >= limit {
                return false;
            }
            let _ = MsgWaitForMultipleObjects(None, false, 25, QS_ALLINPUT);
        }
    }
}

/// Should `Save` ask the application for its changes? The document saves in
/// place (`fSameAsLoad`), the application holds changes, and nothing else of
/// ours is under way: no update in `SaveObject`, no copy, no close, none taken yet.
fn flush_wanted(me: &Me, same_as_load: bool) -> bool {
    let possible = {
        let st = me.st.borrow();
        same_as_load
            && !st.internal_save
            && !st.closing
            && !st.ended
            && !st.flushing
            && st.in_flight.is_none()
            && st.flush_taken.is_none()
            // An update installed and not yet answered: the application's
            // `pending` waits for that answer, there is nothing more to ask
            // (PowerPoint asks the picture inside our `SendOnDataChange`).
            && st.previous.is_none()
            && st.session.as_ref().is_some_and(|s| !s.exited && !s.gone)
    };
    possible && with_session(me, |s| s.link.pending()).unwrap_or(false)
}

/// Asks the application for its unsent changes and waits (pumping messages)
/// until the update was taken, there is nothing to send, the application ended,
/// or 10 s. Returns the number of the update taken, `None` when none came.
fn flush_and_wait(me: &Me) -> Option<u64> {
    me.st.borrow_mut().flushing = true;
    let written = with_session(me, |s| {
        // Not again while a request of ours is still there.
        s.link.dir().join("flush").exists() || s.link.flush().is_ok()
    })
    .unwrap_or(false);
    log(|| format!("flush asked (written: {written})"));
    if written {
        pump_until(FLUSH_WAIT, || {
            if me.st.borrow().flush_taken.is_some() {
                return true;
            }
            let state = with_session(me, |s| {
                (
                    s.exited || s.gone,
                    s.link.dir().join("flush").exists(),
                    s.link.pending(),
                )
            });
            let Some((over, flush_there, pending)) = state else {
                return true;
            };
            if over || !pending {
                return true;
            }
            if !flush_there {
                // The application served it: the update (if any) is announced
                // before the file goes. One more look, then it is over.
                process(me);
                return true;
            }
            false
        });
    }
    let mut st = me.st.borrow_mut();
    st.flushing = false;
    st.flush_taken.map(|(n, _)| n)
}

impl GraphObject_Impl {
    fn close(&self, option: i32) -> Result<()> {
        let me = self.to_object();
        {
            let mut st = me.st.borrow_mut();
            if st.closing || st.ended {
                return Ok(());
            }
            st.closing = true;
            st.closing_nosave = option == OLECLOSE_NOSAVE.0;
        }
        let save = option != OLECLOSE_NOSAVE.0;
        // A saving Close: look at the document of the container BEFORE storing
        // anything, to tell later whether it kept a change stored by this Close
        // (#628). Choice « every container »: no test of the host name, this is the
        // one branch to narrow. Nothing is deferred unless an update is stored.
        if save {
            let site = me.st.borrow().client.clone();
            let probe = probe_container(site, "at close");
            me.st.borrow_mut().close_probe = Some(probe);
        }
        // An update taken by a `Save` whose `SaveCompleted` never came, and the
        // document is dropped without saving: it is stored nowhere.
        let taken = if save {
            None
        } else {
            me.st.borrow_mut().flush_taken.take()
        };
        if let Some((n, _)) = taken {
            if let Verdict::Failed(cause) = update_verdict(true, false) {
                finish_failed(&me, n, cause, false);
            }
        }
        // Closing with a save while an update is held for it: stored now, so
        // that the application has its `ok` before it is asked to finish.
        if save && me.st.borrow().flush_taken.is_some() {
            save_object(&me);
            let left = me.st.borrow_mut().flush_taken.take();
            if let Some((n, _)) = left {
                // The container did not call our `Save`: stored nowhere.
                finish_failed(&me, n, "not-saved", false);
            }
        }
        let running = {
            let st = me.st.borrow();
            st.session.as_ref().is_some_and(|s| !s.exited && !s.gone)
        };
        if running {
            let mut handed_back = false;
            // An update whose SaveObject is still under way, and already stored: say so now.
            let stored = {
                let st = me.st.borrow();
                st.in_flight
                    .filter(|(_, before)| st.saves > *before)
                    .map(|(n, _)| n)
            };
            if let Some(n) = stored {
                with_session(&me, |s| {
                    let _ = s.link.ok(n);
                });
            }
            // Every option asks the application to finish, NOSAVE included: an
            // application with nothing pending just exits, one with an update
            // pending gets `failed document-closed`, refuses to finish and
            // keeps its window with the work (`update_verdict`).
            {
                let sent = with_session(&me, |s| s.link.finish().is_ok()).unwrap_or(false);
                if sent {
                    // The last update, or the end of the application, or a refusal.
                    pump_until(FINISH_WAIT, || {
                        let st = me.st.borrow();
                        st.unconfirmed.is_some()
                            || st
                                .session
                                .as_ref()
                                .is_none_or(|s| s.refused || (s.exited && s.retry.is_none()))
                    });
                    handed_back =
                        with_session(&me, |s| s.exited && s.retry.is_none() && !s.refused)
                            .unwrap_or(true);
                }
            }
            // An update stored and awaiting its verdict: the application waits for
            // its `ok` and is never told `gone` (it would drop it).
            let awaiting = me.st.borrow().unconfirmed.is_some();
            if !handed_back && !awaiting {
                // Refused, too late or unwritable: the application keeps the work.
                with_session(&me, |s| {
                    s.gone = true;
                    let _ = s.link.gone();
                });
            }
        }
        let dirty = me.st.borrow().dirty;
        if save && dirty {
            save_object(&me);
        }
        teardown(&me);
        {
            let mut st = me.st.borrow_mut();
            st.closing = false;
            st.closing_nosave = false;
            st.close_probe = None;
        }
        if session_over(&me) {
            release_session(&me);
        }
        Ok(())
    }
}

// ---------- helpers for the data object ----------

unsafe fn hglobal_from(bytes: &[u8]) -> Result<HGLOBAL> {
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
    let at = GlobalLock(handle);
    if at.is_null() {
        return Err(fail(E_OUTOFMEMORY));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
    let _ = GlobalUnlock(handle);
    Ok(handle)
}

fn medium(tymed: TYMED) -> STGMEDIUM {
    STGMEDIUM {
        tymed: tymed.0 as u32,
        u: STGMEDIUM_0 {
            hGlobal: HGLOBAL::default(),
        },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    }
}

fn format(cf: u16, tymed: TYMED) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: tymed.0 as u32,
    }
}

struct Formats {
    embed_source: u16,
    object_descriptor: u16,
}

fn formats() -> &'static Formats {
    static FORMATS: std::sync::OnceLock<Formats> = std::sync::OnceLock::new();
    FORMATS.get_or_init(|| {
        let register = |name: &str| {
            let name = storage::wide(name);
            unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) as u16 }
        };
        Formats {
            embed_source: register("Embed Source"),
            object_descriptor: register("Object Descriptor"),
        }
    })
}

/// The `Object Descriptor` clipboard format: class, size, user type, source.
fn object_descriptor(extent: Extent) -> Vec<u8> {
    let user_type: Vec<u8> = storage::wide(USER_TYPE)
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let source: Vec<u8> = storage::wide("StokesForge")
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let head = std::mem::size_of::<OBJECTDESCRIPTOR>();
    let descriptor = OBJECTDESCRIPTOR {
        cbSize: (head + user_type.len() + source.len()) as u32,
        clsid: GUID::from_u128(CLSID),
        dwDrawAspect: DVASPECT_CONTENT.0,
        sizel: SIZE {
            cx: extent.cx,
            cy: extent.cy,
        },
        pointl: POINTL { x: 0, y: 0 },
        // OLEMISC_CANTLINKINSIDE | OLEMISC_RENDERINGISDEVICEINDEPENDENT
        dwStatus: 0x210,
        dwFullUserTypeName: head as u32,
        dwSrcOfCopy: (head + user_type.len()) as u32,
    };
    let mut bytes = vec![0u8; head];
    unsafe {
        std::ptr::copy_nonoverlapping(
            &descriptor as *const _ as *const u8,
            bytes.as_mut_ptr(),
            head,
        )
    };
    bytes.extend_from_slice(&user_type);
    bytes.extend_from_slice(&source);
    bytes
}

/// The preview as a classic metafile (for containers that ask `CF_METAFILEPICT`).
/// `MetafilePict::Ours`: window extent the extent at 96 dpi (`wmf::classic_metafile`),
/// so that a reader taking the units for 96-dpi pixels gets the right size.
/// `Screen`: the earlier path.
unsafe fn metafile_picture(preview: &[u8], extent: Extent) -> Result<STGMEDIUM> {
    let bits = if metafile_pict() == MetafilePict::Screen {
        crate::wmf::screen_metafile(preview)
    } else {
        crate::wmf::classic_metafile(preview, extent)
    };
    let classic = SetMetaFileBitsEx(&bits.ok_or_else(|| fail(E_FAIL))?);
    if classic.is_invalid() {
        return Err(fail(E_FAIL));
    }
    log(|| {
        let size = GetMetaFileBitsEx(classic, 0, None);
        let mut bits = vec![0u8; size as usize];
        let got = GetMetaFileBitsEx(classic, size, Some(bits.as_mut_ptr().cast()));
        format!(
            "  cf=3 {:?}: window extent read back {:?} ({} bytes), xExt={} yExt={}",
            metafile_pict(),
            picture::wmf_window_ext(&bits[..got as usize]),
            got,
            extent.cx,
            extent.cy
        )
    });
    let handle = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<METAFILEPICT>())?;
    let at = GlobalLock(handle) as *mut METAFILEPICT;
    if at.is_null() {
        let _ = DeleteMetaFile(classic);
        return Err(fail(E_OUTOFMEMORY));
    }
    *at = METAFILEPICT {
        mm: MM_ANISOTROPIC.0,
        xExt: extent.cx,
        yExt: extent.cy,
        hMF: classic,
    };
    let _ = GlobalUnlock(handle);
    let mut out = medium(TYMED_MFPICT);
    out.u.hMetaFilePict = handle.0;
    Ok(out)
}

/// Logs the header of the EMF handed out (frame, bounds, device, millimetres).
fn log_emf(bytes: &[u8]) {
    log(|| match picture::emf_header(bytes) {
        Some(h) => format!(
            "  emf frame {:?} bounds {:?} device {:?} mm {:?}",
            h.frame, h.bounds, h.device, h.millimeters
        ),
        None => "  emf header unreadable".into(),
    });
}

impl GraphObject_Impl {
    fn get_data(&self, wanted: &FORMATETC) -> Result<STGMEDIUM> {
        unsafe {
            let me = self.to_object();
            let known = formats();
            let cf = wanted.cfFormat;
            let accepts = |t: TYMED| wanted.tymed & (t.0 as u32) != 0;
            if wanted.dwAspect != DVASPECT_CONTENT.0 {
                return Err(fail(DV_E_DVASPECT));
            }
            // The picture is asked while the application holds changes: they
            // come first (#579). Word asks it at the start of its own save,
            // before `IsDirty` and `Save` (third trial, A4 and A5: the file
            // kept the old picture with the new data); PowerPoint just before
            // `Close`. The update is held for that save like one `Save` takes.
            if matches!(cf, CF_ENHMETAFILE | CF_METAFILEPICT) && flush_wanted(&me, true) {
                let taken = flush_and_wait(&me);
                log(|| format!("picture asked with changes held: update {taken:?}"));
            }
            let (preview, extent) = {
                let st = self.st.borrow();
                (st.preview.clone(), st.extent)
            };
            match cf {
                CF_ENHMETAFILE => {
                    let bytes = preview.ok_or_else(|| fail(DV_E_FORMATETC))?;
                    if !accepts(TYMED_ENHMF) {
                        return Err(fail(DV_E_TYMED));
                    }
                    log_emf(&bytes);
                    let handle = SetEnhMetaFileBits(&bytes);
                    if handle.is_invalid() {
                        return Err(fail(E_FAIL));
                    }
                    let mut out = medium(TYMED_ENHMF);
                    out.u.hEnhMetaFile = handle;
                    Ok(out)
                }
                CF_METAFILEPICT if metafile_pict() != MetafilePict::None => {
                    let bytes = preview.ok_or_else(|| fail(DV_E_FORMATETC))?;
                    if !accepts(TYMED_MFPICT) {
                        return Err(fail(DV_E_TYMED));
                    }
                    log_emf(&bytes);
                    metafile_picture(&bytes, extent)
                }
                _ if cf == known.embed_source => {
                    if !accepts(TYMED_ISTORAGE) {
                        return Err(fail(DV_E_TYMED));
                    }
                    let storage = StgCreateDocfile(
                        PCWSTR::null(),
                        STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE,
                        None,
                    )?;
                    let persist: IPersistStorage = me.to_interface();
                    // A copy, not a save of the document: never a flush, never an `ok`.
                    me.st.borrow_mut().internal_save = true;
                    let saved = OleSave(&persist, &storage, false)
                        .and_then(|()| persist.SaveCompleted(None));
                    me.st.borrow_mut().internal_save = false;
                    saved?;
                    let mut out = medium(TYMED_ISTORAGE);
                    out.u.pstg = std::mem::ManuallyDrop::new(Some(storage));
                    Ok(out)
                }
                _ if cf == known.object_descriptor => {
                    if !accepts(TYMED_HGLOBAL) {
                        return Err(fail(DV_E_TYMED));
                    }
                    let mut out = medium(TYMED_HGLOBAL);
                    out.u.hGlobal = hglobal_from(&object_descriptor(extent))?;
                    Ok(out)
                }
                _ => Err(fail(DV_E_FORMATETC)),
            }
        }
    }

    fn format_list(&self) -> Vec<FORMATETC> {
        let known = formats();
        let mut list = vec![
            format(known.embed_source, TYMED_ISTORAGE),
            format(known.object_descriptor, TYMED_HGLOBAL),
        ];
        if self.st.borrow().preview.is_some() {
            list.push(format(CF_ENHMETAFILE, TYMED_ENHMF));
            if metafile_pict() != MetafilePict::None {
                list.push(format(CF_METAFILEPICT, TYMED_MFPICT));
            }
        }
        list
    }

    fn data_holder(&self) -> Result<IDataAdviseHolder> {
        if let Some(holder) = self.st.borrow().data_holder.clone() {
            return Ok(holder);
        }
        let holder = unsafe { CreateDataAdviseHolder()? };
        self.st.borrow_mut().data_holder = Some(holder.clone());
        Ok(holder)
    }

    fn ole_holder(&self) -> Result<IOleAdviseHolder> {
        if let Some(holder) = self.st.borrow().ole_holder.clone() {
            return Ok(holder);
        }
        let holder = unsafe { CreateOleAdviseHolder()? };
        self.st.borrow_mut().ole_holder = Some(holder.clone());
        Ok(holder)
    }
}

// ---------- IPersist / IPersistStorage ----------

impl IPersist_Impl for GraphObject_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(GUID::from_u128(CLSID))
    }
}

impl IPersistStorage_Impl for GraphObject_Impl {
    fn IsDirty(&self) -> HRESULT {
        let me = self.to_object();
        let (mut dirty, live) = {
            let st = me.st.borrow();
            let live = !st.ended && st.session.as_ref().is_some_and(|s| !s.exited && !s.gone);
            (st.dirty, live)
        };
        // The application holds changes we have not received: say dirty, so that
        // the document saves the object (and our `Save` asks for them). One look
        // at the folder: Word asks this several times during one save.
        let mut asked = false;
        if !dirty && live {
            let mut st = me.st.borrow_mut();
            let first = !st.flush_asked;
            let held = st.session.as_ref().is_some_and(|s| s.link.pending());
            if held {
                dirty = true;
                if first {
                    asked = st.session.as_ref().is_some_and(|s| s.link.flush().is_ok());
                    st.flush_out |= asked;
                }
            }
            st.flush_asked = held;
        }
        log(|| format!("IPersistStorage::IsDirty = {dirty} (flush written: {asked})"));
        if dirty {
            S_OK
        } else {
            S_FALSE
        }
    }

    /// A new, empty object: nothing to edit yet (the application is started on
    /// an object that carries a graph).
    fn InitNew(&self, pstg: Ref<IStorage>) -> Result<()> {
        guarded("IPersistStorage::InitNew", || {
            let storage = pstg.ok()?.clone();
            self.st.borrow_mut().storage = Some(storage);
            Ok(())
        })
    }

    fn Load(&self, pstg: Ref<IStorage>) -> Result<()> {
        guarded("IPersistStorage::Load", || unsafe {
            let storage = pstg.ok()?.clone();
            let stored = storage::load(&storage)?;
            let extent = stored
                .preview
                .as_deref()
                .and_then(picture::emf_frame)
                .unwrap_or(Extent::DEFAULT);
            let mut st = self.st.borrow_mut();
            st.envelope = stored.envelope;
            st.preview = stored.preview.filter(|p| picture::emf_frame(p).is_some());
            st.extent = extent;
            st.storage = Some(storage);
            st.dirty = false;
            st.save_pending = false;
            Ok(())
        })
    }

    fn Save(&self, pstgsave: Ref<IStorage>, fsameasload: BOOL) -> Result<()> {
        guarded("IPersistStorage::Save", || unsafe {
            let me = self.to_object();
            let started = Instant::now();
            if self.st.borrow().save_pending {
                return Err(fail(E_UNEXPECTED));
            }
            // The document saves us while the application holds changes: ask
            // for them now and store them (#579). Never inside the save of an
            // update of ours, a copy, or a close.
            let flushed = if flush_wanted(&me, fsameasload.as_bool()) {
                flush_and_wait(&me)
            } else {
                None
            };
            let (envelope, preview) = {
                let st = self.st.borrow();
                (st.envelope.clone(), st.preview.clone())
            };
            log(|| {
                format!(
                    "Save: fSameAsLoad {}, new storage {}, flushed {:?}, {} ms",
                    fsameasload.as_bool(),
                    pstgsave.as_ref().is_some(),
                    flushed,
                    started.elapsed().as_millis()
                )
            });
            let target = match pstgsave.as_ref() {
                Some(s) => s.clone(),
                None => self
                    .st
                    .borrow()
                    .storage
                    .clone()
                    .ok_or_else(|| fail(E_POINTER))?,
            };
            if let Err(e) = storage::save(&target, &envelope, preview.as_deref()) {
                if let Some(n) = flushed {
                    // Installed and not stored: the application keeps the work.
                    me.st.borrow_mut().flush_taken = None;
                    finish_failed(&me, n, "save-refused", true);
                }
                return Err(e);
            }
            let mut st = self.st.borrow_mut();
            st.save_pending = true;
            st.saves += 1;
            st.save_in_place = fsameasload.as_bool();
            if fsameasload.as_bool() {
                st.dirty = false;
            }
            Ok(())
        })
    }

    fn SaveCompleted(&self, pstgnew: Ref<IStorage>) -> Result<()> {
        guarded("IPersistStorage::SaveCompleted", || {
            let me = self.to_object();
            let taken = {
                let mut st = me.st.borrow_mut();
                if let Some(new) = pstgnew.as_ref() {
                    st.storage = Some(new.clone());
                    st.dirty = false;
                }
                st.save_pending = false;
                // A copy (Embed Source, or any save elsewhere that keeps the
                // storage) answers nothing.
                let stored = st.save_in_place || pstgnew.as_ref().is_some();
                if st.internal_save || !stored {
                    None
                } else {
                    st.flush_taken.take()
                }
            };
            // The update taken inside `Save` is stored in the document now.
            if let Some((n, _)) = taken {
                me.st.borrow_mut().previous = None;
                if defer_to_verdict(&me, n) {
                    log(|| format!("update {n} stored by the save: wait for the verdict"));
                } else {
                    with_session(&me, |s| {
                        let _ = s.link.ok(n);
                    });
                    log(|| format!("update {n} stored by the save: ok"));
                }
                let holder = me.st.borrow().ole_holder.clone();
                if let Some(holder) = holder {
                    let result = unsafe { holder.SendOnSave() };
                    log(|| format!("SendOnSave = {}", code(&result)));
                }
            }
            Ok(())
        })
    }

    fn HandsOffStorage(&self) -> Result<()> {
        guarded("IPersistStorage::HandsOffStorage", || {
            let mut st = self.st.borrow_mut();
            st.storage = None;
            st.save_pending = true;
            Ok(())
        })
    }
}

// ---------- IDataObject ----------

impl IDataObject_Impl for GraphObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> Result<STGMEDIUM> {
        let wanted = unsafe { *pformatetcin };
        guarded(
            &format!("IDataObject::GetData cf={}", wanted.cfFormat),
            || self.get_data(&wanted),
        )
    }

    fn GetDataHere(&self, pformatetc: *const FORMATETC, pmedium: *mut STGMEDIUM) -> Result<()> {
        let wanted = unsafe { *pformatetc };
        guarded("IDataObject::GetDataHere", || unsafe {
            if wanted.cfFormat != formats().embed_source
                || wanted.tymed & (TYMED_ISTORAGE.0 as u32) == 0
            {
                return Err(fail(DV_E_FORMATETC));
            }
            let target = (*pmedium)
                .u
                .pstg
                .as_ref()
                .ok_or_else(|| fail(E_POINTER))?
                .clone();
            let (envelope, preview) = {
                let st = self.st.borrow();
                (st.envelope.clone(), st.preview.clone())
            };
            storage::save(&target, &envelope, preview.as_deref())
        })
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        let wanted = unsafe { *pformatetc };
        if wanted.dwAspect != DVASPECT_CONTENT.0 {
            return DV_E_DVASPECT;
        }
        match self
            .format_list()
            .iter()
            .find(|f| f.cfFormat == wanted.cfFormat)
        {
            None => DV_E_FORMATETC,
            Some(f) if f.tymed & wanted.tymed == 0 => DV_E_TYMED,
            Some(_) => S_OK,
        }
    }

    fn GetCanonicalFormatEtc(
        &self,
        pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> HRESULT {
        unsafe {
            if !pformatetcout.is_null() && !pformatectin.is_null() {
                *pformatetcout = *pformatectin;
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> Result<()> {
        Err(fail(E_NOTIMPL))
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> Result<IEnumFORMATETC> {
        guarded("IDataObject::EnumFormatEtc", || {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(fail(E_NOTIMPL));
            }
            unsafe { SHCreateStdEnumFmtEtc(&self.format_list()) }
        })
    }

    fn DAdvise(
        &self,
        pformatetc: *const FORMATETC,
        advf: u32,
        padvsink: Ref<IAdviseSink>,
    ) -> Result<u32> {
        guarded("IDataObject::DAdvise", || unsafe {
            let holder = self.data_holder()?;
            let data: IDataObject = self.to_interface();
            holder.Advise(&data, pformatetc, advf, padvsink.ok()?)
        })
    }

    fn DUnadvise(&self, dwconnection: u32) -> Result<()> {
        guarded("IDataObject::DUnadvise", || unsafe {
            self.data_holder()?.Unadvise(dwconnection)
        })
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        guarded("IDataObject::EnumDAdvise", || unsafe {
            self.data_holder()?.EnumAdvise()
        })
    }
}

// ---------- IOleObject ----------

/// A message the user reads when the application cannot be started.
fn tell_user(text: &str) {
    let text = storage::wide(text);
    let title = storage::wide("StokesForge");
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

fn hresult_of(e: &std::io::Error) -> HRESULT {
    match e.raw_os_error() {
        Some(code) if code > 0 => HRESULT::from_win32(code as u32),
        _ => E_FAIL,
    }
}

/// Brings the main window of process `pid` to the front, restored if minimised.
fn bring_forward(pid: u32) {
    struct Search {
        pid: u32,
        found: HWND,
    }
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
        let search = &mut *(param.0 as *mut Search);
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner == search.pid
            && IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).is_err()
        {
            search.found = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        pid,
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize));
        if !search.found.is_invalid() {
            if IsIconic(search.found).as_bool() {
                let _ = ShowWindow(search.found, SW_RESTORE);
            }
            let _ = SetForegroundWindow(search.found);
        }
    }
}

impl GraphObject_Impl {
    /// Starts the application on the object, or brings it forward.
    fn open(&self, site: Option<IOleClientSite>) -> Result<()> {
        let me = self.to_object();
        {
            let st = me.st.borrow();
            if st.closing || st.ended {
                return Ok(());
            }
        }
        let running = me
            .st
            .borrow()
            .session
            .as_ref()
            .filter(|s| !s.exited && !s.gone)
            .map(|s| s.link.pid());
        if let Some(pid) = running {
            with_session(&me, |s| {
                let _ = s.link.raise();
            });
            bring_forward(pid);
            return Ok(());
        }
        if me.st.borrow().client.is_none() {
            me.st.borrow_mut().client = site;
        }
        let (envelope, document) = {
            let st = me.st.borrow();
            (st.envelope.clone(), st.host_document.clone())
        };
        if envelope.is_empty() {
            tell_user("This StokesForge graph holds no data to edit.");
            return Err(fail(E_FAIL));
        }
        let app = sibling_app().map_err(|e| fail(hresult_of(&e)))?;
        if !app.exists() {
            tell_user("StokesForge cannot be started: the program file stokesforge-app.exe is missing next to the OLE server. Reinstall StokesForge.");
            return Err(fail(HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)));
        }
        let link = Link::start(&app, &envelope, Some(&document)).map_err(|e| {
            log(|| format!("start failed: {:?}", e.kind()));
            tell_user("StokesForge could not be started to edit this graph.");
            fail(hresult_of(&e))
        })?;
        let pid = link.pid();
        log(|| "application started".into());
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
        SESSIONS.fetch_add(1, Ordering::SeqCst);
        me.st.borrow_mut().session = Some(Session {
            link,
            exited: false,
            refused: false,
            gone: false,
            retry: None,
        });
        ACTIVE.with(|a| *a.borrow_mut() = Some(me.clone()));
        let client = me.st.borrow().client.clone();
        if let Some(client) = client {
            let result = unsafe { client.OnShowWindow(true) };
            log(|| format!("OnShowWindow(TRUE) = {}", code(&result)));
            me.st.borrow_mut().shown = true;
        }
        let unknown: IUnknown = me.to_interface();
        let result = unsafe { CoLockObjectExternal(&unknown, true, true) };
        log(|| format!("CoLockObjectExternal(TRUE) = {}", code(&result)));
        me.st.borrow_mut().locked = result.is_ok();
        Ok(())
    }
}

impl IOleObject_Impl for GraphObject_Impl {
    fn SetClientSite(&self, pclientsite: Ref<IOleClientSite>) -> Result<()> {
        guarded("IOleObject::SetClientSite", || {
            self.st.borrow_mut().client = pclientsite.cloned();
            Ok(())
        })
    }

    fn GetClientSite(&self) -> Result<IOleClientSite> {
        guarded("IOleObject::GetClientSite", || {
            self.st.borrow().client.clone().ok_or_else(|| fail(E_FAIL))
        })
    }

    fn SetHostNames(&self, szcontainerapp: &PCWSTR, szcontainerobj: &PCWSTR) -> Result<()> {
        guarded("IOleObject::SetHostNames", || {
            // The container application (Word, PowerPoint...) may be logged;
            // the document name never is.
            log(|| {
                format!(
                    "  container application {:?}",
                    unsafe { szcontainerapp.to_string() }.unwrap_or_default()
                )
            });
            // The name of the document (its file name, not the path Word gives),
            // only to hand it to the application. Never logged.
            let text = unsafe { szcontainerobj.to_string() }.unwrap_or_default();
            self.st.borrow_mut().host_document = document_file_name(&text);
            Ok(())
        })
    }

    fn Close(&self, dwsaveoption: &OLECLOSE) -> Result<()> {
        let option = dwsaveoption.0;
        guarded(&format!("IOleObject::Close({option})"), || {
            self.close(option)
        })
    }

    fn SetMoniker(&self, _w: &OLEWHICHMK, _pmk: Ref<IMoniker>) -> Result<()> {
        Err(fail(E_NOTIMPL))
    }

    fn GetMoniker(
        &self,
        dwassign: &OLEGETMONIKER,
        dwwhichmoniker: &OLEWHICHMK,
    ) -> Result<IMoniker> {
        guarded("IOleObject::GetMoniker", || {
            let site = self
                .st
                .borrow()
                .client
                .clone()
                .ok_or_else(|| fail(E_FAIL))?;
            unsafe { site.GetMoniker(*dwassign, *dwwhichmoniker) }
        })
    }

    fn InitFromData(&self, _d: Ref<IDataObject>, _f: BOOL, _r: u32) -> Result<()> {
        Err(fail(E_NOTIMPL))
    }

    fn GetClipboardData(&self, _r: u32) -> Result<IDataObject> {
        Err(fail(E_NOTIMPL))
    }

    fn DoVerb(
        &self,
        iverb: i32,
        _lpmsg: *const MSG,
        pactivesite: Ref<IOleClientSite>,
        _lindex: i32,
        _hwndparent: HWND,
        _rc: *const RECT,
    ) -> Result<()> {
        guarded(&format!("IOleObject::DoVerb({iverb})"), || match iverb {
            // OLEIVERB_PRIMARY, OLEIVERB_SHOW, OLEIVERB_OPEN
            -2..=0 => {
                // What the server will be able to see of the document later (#628).
                let site = pactivesite.cloned();
                probe_container(site.clone(), "at open");
                self.open(site)
            }
            // OLEIVERB_HIDE: the application window is not ours to hide.
            -3 => Ok(()),
            // OLEIVERB_INPLACEACTIVATE, OLEIVERB_UIACTIVATE: no in-place editing.
            -4 | -5 => Err(fail(E_NOTIMPL)),
            _ => Err(fail(OLEOBJ_S_INVALIDVERB)),
        })
    }

    fn EnumVerbs(&self) -> Result<IEnumOLEVERB> {
        Err(fail(OLE_S_USEREG))
    }

    fn Update(&self) -> Result<()> {
        Ok(())
    }

    fn IsUpToDate(&self) -> Result<()> {
        Ok(())
    }

    fn GetUserClassID(&self) -> Result<GUID> {
        Ok(GUID::from_u128(CLSID))
    }

    fn GetUserType(&self, _f: &USERCLASSTYPE) -> Result<PWSTR> {
        Err(fail(OLE_S_USEREG))
    }

    /// The container sized the object: that width is the one kept by « same width ».
    fn SetExtent(&self, a: DVASPECT, s: *const SIZE) -> Result<()> {
        guarded("IOleObject::SetExtent", || {
            if a != DVASPECT_CONTENT || s.is_null() {
                return Ok(());
            }
            let size = unsafe { *s };
            log(|| format!("SetExtent cx={} cy={}", size.cx, size.cy));
            if size.cx > 0 && size.cy > 0 {
                self.st.borrow_mut().extent = Extent {
                    cx: size.cx,
                    cy: size.cy,
                };
            }
            Ok(())
        })
    }

    fn GetExtent(&self, dwdrawaspect: DVASPECT) -> Result<SIZE> {
        guarded("IOleObject::GetExtent", || {
            if dwdrawaspect != DVASPECT_CONTENT {
                return Err(fail(DV_E_DVASPECT));
            }
            let extent = self.st.borrow().extent;
            log(|| format!("GetExtent cx={} cy={}", extent.cx, extent.cy));
            Ok(SIZE {
                cx: extent.cx,
                cy: extent.cy,
            })
        })
    }

    fn Advise(&self, padvsink: Ref<IAdviseSink>) -> Result<u32> {
        guarded("IOleObject::Advise", || unsafe {
            self.ole_holder()?.Advise(padvsink.ok()?)
        })
    }

    fn Unadvise(&self, dwconnection: u32) -> Result<()> {
        guarded("IOleObject::Unadvise", || unsafe {
            self.ole_holder()?.Unadvise(dwconnection)
        })
    }

    fn EnumAdvise(&self) -> Result<IEnumSTATDATA> {
        guarded("IOleObject::EnumAdvise", || unsafe {
            self.ole_holder()?.EnumAdvise()
        })
    }

    fn GetMiscStatus(&self, _a: DVASPECT) -> Result<OLEMISC> {
        Err(fail(OLE_S_USEREG))
    }

    fn SetColorScheme(&self, _p: *const LOGPALETTE) -> Result<()> {
        Err(fail(E_NOTIMPL))
    }
}

// ---------- class factory ----------

#[implement(IClassFactory, Agile = false)]
pub struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        guarded("IClassFactory::CreateInstance", || unsafe {
            if !punkouter.is_null() {
                return Err(fail(CLASS_E_NOAGGREGATION));
            }
            let object = ComObject::new(GraphObject::new());
            let unknown: IUnknown = object.to_interface();
            unknown.query(riid, ppvobject).ok()
        })
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        guarded("IClassFactory::LockServer", || {
            lock_server(flock.as_bool());
            Ok(())
        })
    }
}
