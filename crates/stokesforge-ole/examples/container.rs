//! A test container (it stands in for Word) for the COM server of #579, run
//! under Wine next to `stokesforge-ole.exe` and the fake application
//! (`fake_app.rs`, copied as `stokesforge-app.exe`). Windows only; elsewhere
//! the program says so and exits with 1.
//!
//! The class must be registered for the server (`LocalServer32`), the way the
//! installer will do it. The scenarios are those of the scope of the lot: a
//! double-click with one update and a close, two updates, a Close during an
//! edit (`finish`), an application that never answers `finish`, one that
//! refuses it, a container that answers `SaveObject` without saving, a
//! container that is busy, and a missing application. Scenario 10 (named
//! explicitly, never part of the default run) pastes what `offer_object.exe` of
//! `stokesforge-clipboard` left on the clipboard (#579, lot L4). Scenarios 11 and 12 are
//! `Close(NOSAVE)` (12, 14, 16: « Don't save » drops the change with the document, `ok`, the application ends, decision 628-3 T1); 13 to 15 are what Word does when the application holds a change not yet sent
//! (`IsDirty`, then `Save` that asks for it; "Don't save"; a copy meanwhile); 16 to 19 replay
//! the calls the third Windows trial logged in the real Word: the question then "Don't save"
//! (A3), the picture asked before `Save` (A4, A5), the question then "Save" (A2), the question
//! then "Cancel" (19, about 70 s, run only when named). 20 to 25 are PowerPoint's close (#628):
//! `Close(SAVEIFDIRTY)` with a change stored while the presentation is open, then "Save" (20), "Don't save" (21: `ok`),
//! "Cancel" then "Save" (22, run only when named), no moniker (23), the update inside Close (24),
//! an idle application (25); the container has a presentation file in the Running Object Table.

#[cfg(not(windows))]
fn main() {
    eprintln!("container: Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    imp::main();
}

#[cfg(windows)]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use stokesforge_ole::ids::{CLSID, NATIVE_STREAM};
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Com::StructuredStorage::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Ole::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const ORIGINAL: &[u8] = b"SFGP-wine-original";
    const RPC_E_SERVERCALL_RETRYLATER: HRESULT = HRESULT(0x8001_010A_u32 as i32);

    #[derive(Clone, Copy, PartialEq)]
    enum Mode {
        /// `SaveObject` saves, as a container does.
        Saves,
        /// `SaveObject` answers S_OK and does not call `Save` (LibreOffice).
        AnswersWithoutSaving,
        /// `SaveObject` is refused with RETRYLATER this many times first.
        Busy(u32),
    }

    #[implement(IOleClientSite, IAdviseSink, Agile = false)]
    struct Site {
        mode: Cell<Mode>,
        calls: Cell<u32>,
        saves: Cell<u32>,
        on_save: Cell<u32>,
        closed: Cell<u32>,
        shown: Cell<u32>,
        hidden: Cell<u32>,
        data_changes: Cell<u32>,
        layouts: Cell<u32>,
        obj: RefCell<Option<IOleObject>>,
        stg: RefCell<Option<IStorage>>,
        /// The file moniker of the presentation file (#628); none: `GetMoniker`
        /// answers E_NOTIMPL, as a container without one does.
        moniker: RefCell<Option<IMoniker>>,
        /// The cookie of the Running Object Table entry (0: none).
        rot_cookie: Cell<u32>,
        deck: RefCell<Option<PathBuf>>,
    }

    impl IOleClientSite_Impl for Site_Impl {
        fn SaveObject(&self) -> Result<()> {
            self.calls.set(self.calls.get() + 1);
            match self.mode.get() {
                Mode::AnswersWithoutSaving => return Ok(()),
                Mode::Busy(times) if self.calls.get() <= times => {
                    return Err(Error::from_hresult(RPC_E_SERVERCALL_RETRYLATER))
                }
                _ => {}
            }
            let obj = self.obj.borrow().clone();
            let stg = self.stg.borrow().clone();
            let (Some(obj), Some(stg)) = (obj, stg) else {
                return Err(Error::from_hresult(E_FAIL));
            };
            let persist: IPersistStorage = obj.cast()?;
            unsafe {
                OleSave(&persist, &stg, true)?;
                persist.SaveCompleted(None)?;
                stg.Commit(STGC_DEFAULT.0 as u32)?;
            }
            self.saves.set(self.saves.get() + 1);
            Ok(())
        }
        fn GetMoniker(&self, _a: &OLEGETMONIKER, _w: &OLEWHICHMK) -> Result<IMoniker> {
            self.moniker
                .borrow()
                .clone()
                .ok_or_else(|| Error::from_hresult(E_NOTIMPL))
        }
        fn GetContainer(&self) -> Result<IOleContainer> {
            Err(Error::from_hresult(E_NOINTERFACE))
        }
        fn ShowObject(&self) -> Result<()> {
            Ok(())
        }
        fn OnShowWindow(&self, fshow: BOOL) -> Result<()> {
            let counter = if fshow.as_bool() {
                &self.shown
            } else {
                &self.hidden
            };
            counter.set(counter.get() + 1);
            Ok(())
        }
        fn RequestNewObjectLayout(&self) -> Result<()> {
            self.layouts.set(self.layouts.get() + 1);
            Ok(())
        }
    }

    impl IAdviseSink_Impl for Site_Impl {
        fn OnDataChange(&self, _f: *const FORMATETC, _m: *const STGMEDIUM) {
            self.data_changes.set(self.data_changes.get() + 1);
        }
        fn OnViewChange(&self, _a: u32, _l: i32) {}
        fn OnRename(&self, _m: Ref<IMoniker>) {}
        fn OnSave(&self) {
            self.on_save.set(self.on_save.get() + 1);
        }
        fn OnClose(&self) {
            self.closed.set(self.closed.get() + 1);
        }
    }

    fn new_site(mode: Mode) -> ComObject<Site> {
        ComObject::new(Site {
            mode: Cell::new(mode),
            calls: Cell::new(0),
            saves: Cell::new(0),
            on_save: Cell::new(0),
            closed: Cell::new(0),
            shown: Cell::new(0),
            hidden: Cell::new(0),
            data_changes: Cell::new(0),
            layouts: Cell::new(0),
            obj: RefCell::new(None),
            stg: RefCell::new(None),
            moniker: RefCell::new(None),
            rot_cookie: Cell::new(0),
            deck: RefCell::new(None),
        })
    }

    /// A presentation file on its own (not the `.stg` that `OleSave` touches during
    /// Close), with its file moniker in the Running Object Table: what PowerPoint
    /// has while the presentation is open (#628).
    unsafe fn register_deck(site: &ComObject<Site>, name: &str) -> Result<()> {
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, b"deck-v0").map_err(|_| Error::from_hresult(E_FAIL))?;
        let wide_path = wide(&path.to_string_lossy());
        let moniker = CreateFileMoniker(PCWSTR(wide_path.as_ptr()))?;
        let table = GetRunningObjectTable(0)?;
        let unknown: IUnknown = site.to_interface();
        let cookie = table.Register(ROTFLAGS_REGISTRATIONKEEPSALIVE, &unknown, &moniker)?;
        site.rot_cookie.set(cookie);
        *site.moniker.borrow_mut() = Some(moniker);
        *site.deck.borrow_mut() = Some(path);
        Ok(())
    }

    /// « Save »: the presentation file is rewritten with another size.
    fn deck_save(site: &Site) {
        if let Some(path) = site.deck.borrow().as_ref() {
            let _ = std::fs::write(path, vec![b'x'; 4096]);
        }
    }

    /// The presentation leaves the Running Object Table (closed).
    unsafe fn deck_revoke(site: &Site) {
        let cookie = site.rot_cookie.replace(0);
        if cookie != 0 {
            if let Ok(table) = GetRunningObjectTable(0) {
                let _ = table.Revoke(cookie);
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn hex<T>(r: &Result<T>) -> String {
        match r {
            Ok(_) => "OK".into(),
            Err(e) => format!("0x{:08X}", e.code().0 as u32),
        }
    }

    fn pump_until(limit: Duration, cond: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        unsafe {
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if cond() {
                    return true;
                }
                if start.elapsed() > limit {
                    return false;
                }
                MsgWaitForMultipleObjects(None, false, 25, QS_ALLINPUT);
            }
        }
    }

    struct Report {
        failed: u32,
    }

    impl Report {
        fn check(&mut self, name: &str, ok: bool, detail: &str) {
            if !ok {
                self.failed += 1;
            }
            println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
        }
    }

    fn here() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    }

    /// What the fake application noted since the scenario started.
    fn app_notes() -> String {
        std::fs::read_to_string(here().join("result.txt")).unwrap_or_default()
    }

    fn start_scenario(name: &str) {
        let _ = std::fs::remove_file(here().join("result.txt"));
        let _ = std::fs::write(here().join("scenario.txt"), name);
    }

    /// Process ids of the running COM servers.
    fn server_pids() -> Vec<u32> {
        let mut pids = Vec::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return pids;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    if String::from_utf16_lossy(&entry.szExeFile[..len])
                        .eq_ignore_ascii_case("stokesforge-ole.exe")
                    {
                        pids.push(entry.th32ProcessID);
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
        pids
    }

    fn wait_no_server(limit: Duration) -> bool {
        pump_until(limit, || server_pids().is_empty())
    }

    /// A storage on a file, with the envelope in `Native` and the class of the object,
    /// as a document keeps it.
    unsafe fn make_storage(name: &str) -> Result<(IStorage, PathBuf)> {
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&path);
        let wide_path = wide(&path.to_string_lossy());
        let stg = StgCreateDocfile(
            PCWSTR(wide_path.as_ptr()),
            STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE,
            None,
        )?;
        write_native(&stg, ORIGINAL)?;
        WriteClassStg(&stg, &GUID::from_u128(CLSID))?;
        stg.Commit(STGC_DEFAULT.0 as u32)?;
        Ok((stg, path))
    }

    unsafe fn write_native(stg: &IStorage, data: &[u8]) -> Result<()> {
        let name = wide(NATIVE_STREAM);
        let stream = stg.CreateStream(
            PCWSTR(name.as_ptr()),
            STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE,
            0,
            0,
        )?;
        let mut written = 0u32;
        stream
            .Write(
                data.as_ptr() as *const c_void,
                data.len() as u32,
                Some(&mut written),
            )
            .ok()?;
        Ok(())
    }

    fn read_native(stg: &IStorage) -> Vec<u8> {
        read_stream(stg, NATIVE_STREAM)
    }

    fn read_stream(stg: &IStorage, stream: &str) -> Vec<u8> {
        unsafe {
            let name = wide(stream);
            let Ok(stream) = stg.OpenStream(
                PCWSTR(name.as_ptr()),
                None,
                STGM_READ | STGM_SHARE_EXCLUSIVE,
                0,
            ) else {
                return Vec::new();
            };
            let mut stat = STATSTG::default();
            if stream.Stat(&mut stat, STATFLAG_NONAME).is_err() {
                return Vec::new();
            }
            let mut bytes = vec![0u8; stat.cbSize as usize];
            let mut got = 0u32;
            let _ = stream.Read(
                bytes.as_mut_ptr() as *mut c_void,
                bytes.len() as u32,
                Some(&mut got),
            );
            bytes.truncate(got as usize);
            bytes
        }
    }

    struct Opened {
        site: ComObject<Site>,
        stg: IStorage,
        obj: IOleObject,
        site_if: IOleClientSite,
    }

    /// `OleLoad` of the document's storage: Windows starts the server, as for Word.
    unsafe fn open_object(name: &str, mode: Mode) -> Result<Opened> {
        let (stg, _path) = make_storage(name)?;
        let site = new_site(mode);
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        OleLoad(&stg, &IOleObject::IID, &site_if, &mut raw)?;
        let obj = IOleObject::from_raw(raw);
        *site.obj.borrow_mut() = Some(obj.clone());
        *site.stg.borrow_mut() = Some(stg.clone());
        let _ = OleSetContainedObject(&obj, true);
        let app = wide("Test container");
        let doc = wide("C:\\Users\\someone\\Documents\\Report.docx");
        let _ = obj.SetHostNames(PCWSTR(app.as_ptr()), PCWSTR(doc.as_ptr()));
        let sink: IAdviseSink = site.to_interface();
        let _ = obj.Advise(&sink);
        if let Ok(data) = obj.cast::<IDataObject>() {
            let format = FORMATETC {
                cfFormat: 14,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_ENHMF.0 as u32,
            };
            let _ = data.DAdvise(&format, 0, &sink);
        }
        Ok(Opened {
            site,
            stg,
            obj,
            site_if,
        })
    }

    impl Opened {
        unsafe fn double_click(&self) -> Result<()> {
            self.obj.DoVerb(
                0,
                std::ptr::null(),
                &self.site_if,
                0,
                HWND::default(),
                std::ptr::null(),
            )
        }

        fn release(self) {
            *self.site.obj.borrow_mut() = None;
            *self.site.stg.borrow_mut() = None;
        }
    }

    fn v(n: u32) -> Vec<u8> {
        [ORIGINAL, format!("-v{n}").as_bytes()].concat()
    }

    /// Double-click, `updates` updates (answered by `SaveObject`), then Close. The
    /// application ends by itself on `finish`, and the server leaves.
    fn scenario_edit(r: &mut Report, label: &str, scenario: &str, updates: u32) {
        unsafe {
            start_scenario(scenario);
            let o = match open_object(&format!("sf-{label}.stg"), Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        label,
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let shown = o.site.shown.get();
            let saved = pump_until(Duration::from_secs(30), || o.site.saves.get() >= updates);
            let native_before_close = read_native(&o.stg);
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            let ok = click.is_ok()
                && shown == 1
                && saved
                && native_before_close == v(updates)
                && close.is_ok()
                && took < Duration::from_secs(10)
                && native == v(updates)
                && o.site.closed.get() == 1
                && o.site.hidden.get() == 1
                && o.site.on_save.get() >= updates
                && (1..=updates).all(|n| notes.contains(&format!("answer {n} ok")))
                && notes.contains("finish seen")
                // The size changes (300 x 200 pt against the default): no layout
                // request, PowerPoint would count the change twice.
                && o.site.layouts.get() == 0
                && gone;
            r.check(
                label,
                ok,
                &format!(
                    "DoVerb {}; OnShowWindow(TRUE) x{shown}; SaveObject saved x{} (wanted {updates}); Native {} bytes before Close (expected v{updates} {}); Close {} in {} ms; OnClose x{}; OnShowWindow(FALSE) x{}; OnSave x{}; RequestNewObjectLayout x{}; application: [{}]; server ended {gone}",
                    hex(&click),
                    o.site.saves.get(),
                    native_before_close.len(),
                    native_before_close == v(updates),
                    hex(&close),
                    took.as_millis(),
                    o.site.closed.get(),
                    o.site.hidden.get(),
                    o.site.on_save.get(),
                    o.site.layouts.get(),
                    notes.replace('\n', " | ")
                ),
            );
            o.release();
        }
    }

    /// Close while the application still holds a change: `finish`, the update comes during Close.
    fn scenario_close_during_edit(r: &mut Report) {
        unsafe {
            start_scenario("finish-sends");
            let o = match open_object("sf-close-edit.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "3",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "3",
                click.is_ok() && close.is_ok() && took < Duration::from_secs(10) && native == v(1) && o.site.saves.get() == 1 && o.site.closed.get() == 1 && notes.contains("answer 1 ok") && gone,
                &format!("DoVerb {}; Close {} in {} ms; Native updated during Close {}; SaveObject saved x{}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&close), took.as_millis(), native == v(1), o.site.saves.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The application never answers `finish`: Close returns by itself after about 20 s and says `gone`.
    fn scenario_silent_application(r: &mut Report) {
        unsafe {
            start_scenario("finish-silent");
            let o = match open_object("sf-silent.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "4",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let saw_gone = pump_until(Duration::from_secs(10), || {
                app_notes().contains("gone seen")
            });
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            let secs = took.as_secs_f64();
            r.check(
                "4",
                click.is_ok() && close.is_ok() && (19.0..=30.0).contains(&secs) && native == ORIGINAL && o.site.closed.get() == 1 && saw_gone && gone,
                &format!("DoVerb {}; Close {} after {secs:.1} s (expected 19 to 30); document unchanged {}; OnClose x{}; application: [{}]; server ended {gone} (it waits for the application)", hex(&click), hex(&close), native == ORIGINAL, o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The application refuses `finish`: Close does not wait, says `gone`, and keeps the old document.
    fn scenario_refusal(r: &mut Report) {
        unsafe {
            start_scenario("refuse");
            let o = match open_object("sf-refuse.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "5",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let saw_gone = pump_until(Duration::from_secs(10), || {
                app_notes().contains("gone seen")
            });
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "5",
                click.is_ok() && close.is_ok() && took < Duration::from_secs(10) && native == ORIGINAL && o.site.closed.get() == 1 && saw_gone && gone,
                &format!("DoVerb {}; Close {} in {} ms; document unchanged {}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&close), took.as_millis(), native == ORIGINAL, o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// A container whose `SaveObject` says yes and does not save: the update is answered `failed not-saved`.
    fn scenario_no_save(r: &mut Report) {
        unsafe {
            start_scenario("edit-close");
            let o = match open_object("sf-nosave.stg", Mode::AnswersWithoutSaving) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "6",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let answered = pump_until(Duration::from_secs(30), || {
                app_notes().contains("answer 1 failed")
            });
            let notes = app_notes();
            let native = read_native(&o.stg);
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "6",
                click.is_ok() && answered && notes.contains("answer 1 failed not-saved") && !notes.contains("answer 1 ok") && native == ORIGINAL && close.is_ok() && gone,
                &format!("DoVerb {}; SaveObject called x{}, Save never; document unchanged {}; Close(NOSAVE) {}; application: [{}]; server ended {gone}", hex(&click), o.site.calls.get(), native == ORIGINAL, hex(&close), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// A busy container (RETRYLATER twice): the application is told `wait`, then gets `ok`.
    fn scenario_busy(r: &mut Report) {
        unsafe {
            start_scenario("edit-close");
            let o = match open_object("sf-busy.stg", Mode::Busy(2)) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "7",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let saved = pump_until(Duration::from_secs(30), || o.site.saves.get() >= 1);
            let acked = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let notes = app_notes();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let gone = wait_no_server(Duration::from_secs(15));
            let native = read_native(&o.stg);
            let wait_then_ok = match (notes.find("answer 1 wait"), notes.find("answer 1 ok")) {
                (Some(w), Some(k)) => w < k,
                _ => false,
            };
            r.check(
                "7",
                click.is_ok() && saved && acked && wait_then_ok && native == v(1) && close.is_ok() && gone,
                &format!("DoVerb {}; SaveObject x{} (2 refused); wait then ok {wait_then_ok}; Native v1 {}; Close {}; application: [{}]; server ended {gone}", hex(&click), o.site.calls.get(), native == v(1), hex(&close), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// A second double-click brings the running application forward (`raise`).
    fn scenario_second_double_click(r: &mut Report) {
        unsafe {
            start_scenario("edit-close");
            let o = match open_object("sf-raise.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "9",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let first = o.double_click();
            let saved = pump_until(Duration::from_secs(30), || o.site.saves.get() >= 1);
            let second = o.double_click();
            let raised = pump_until(Duration::from_secs(10), || {
                app_notes().contains("raise seen")
            });
            let notes = app_notes();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "9",
                first.is_ok() && saved && second.is_ok() && raised && o.site.shown.get() == 1 && close.is_ok() && gone,
                &format!("DoVerb {} then {}; OnShowWindow(TRUE) x{} (not again); raise seen {raised}; Close {}; application: [{}]; server ended {gone}", hex(&first), hex(&second), o.site.shown.get(), hex(&close), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The test closes the message box the server shows when the application is missing.
    fn close_message_boxes(limit: Duration) -> std::thread::JoinHandle<u32> {
        std::thread::spawn(move || unsafe {
            let start = Instant::now();
            let mut closed = 0;
            while start.elapsed() < limit && closed == 0 {
                let title = wide("StokesForge");
                if let Ok(hwnd) = FindWindowW(w!("#32770"), PCWSTR(title.as_ptr())) {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    closed += 1;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            closed
        })
    }

    /// No application next to the server: an error code, a message, nothing started.
    fn scenario_missing_application(r: &mut Report) {
        unsafe {
            start_scenario("edit-close");
            let app = here().join("stokesforge-app.exe");
            let hidden = here().join("stokesforge-app.exe.off");
            let _ = std::fs::rename(&app, &hidden);
            let boxes = close_message_boxes(Duration::from_secs(60));
            let outcome = match open_object("sf-missing.stg", Mode::Saves) {
                Ok(o) => {
                    let click = o.double_click();
                    let notes = app_notes();
                    let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
                    let gone = wait_no_server(Duration::from_secs(15));
                    let message = boxes.join().unwrap_or(0);
                    let code = click.as_ref().err().map(|e| e.code().0 as u32);
                    let ok = code == Some(0x8007_0002)
                        && notes.is_empty()
                        && message == 1
                        && close.is_ok()
                        && gone;
                    o.release();
                    (ok, format!("DoVerb = {}; message box closed x{message}; application started: {}; Close {}; server ended {gone}", hex(&click), !notes.is_empty(), hex(&close)))
                }
                Err(e) => (false, format!("OleLoad = 0x{:08X}", e.code().0 as u32)),
            };
            let _ = std::fs::rename(&hidden, &app);
            r.check("8", outcome.0, &outcome.1);
        }
    }

    /// The bytes of one stream of a compound file kept in memory.
    unsafe fn memory_stream(file: &[u8], stream: &str) -> Option<Vec<u8>> {
        let handle = GlobalAlloc(GMEM_MOVEABLE, file.len().max(1)).ok()?;
        let at = GlobalLock(handle);
        std::ptr::copy_nonoverlapping(file.as_ptr(), at as *mut u8, file.len());
        let _ = GlobalUnlock(handle);
        let lock_bytes = CreateILockBytesOnHGlobal(Some(handle), true).ok()?;
        let storage = StgOpenStorageOnILockBytes(
            &lock_bytes,
            None,
            STGM_READ | STGM_SHARE_EXCLUSIVE,
            None,
            None,
        )
        .ok()?;
        let bytes = read_stream(&storage, stream);
        (!bytes.is_empty()).then_some(bytes)
    }

    /// Bytes of an `HGLOBAL` medium, released.
    unsafe fn take_hglobal(medium: &mut STGMEDIUM) -> Vec<u8> {
        let handle = medium.u.hGlobal;
        let size = GlobalSize(handle);
        let at = GlobalLock(handle);
        let bytes = std::slice::from_raw_parts(at as *const u8, size).to_vec();
        let _ = GlobalUnlock(handle);
        ReleaseStgMedium(medium);
        bytes
    }

    /// Plays the enhanced metafile of the clipboard into a white bitmap and counts the pixels that are not white.
    unsafe fn ink_of(emf: HENHMETAFILE, w: i32, h: i32) -> usize {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return 0;
        };
        SelectObject(dc, dib.into());
        std::ptr::write_bytes(bits as *mut u8, 0xFF, (w * h * 4) as usize);
        let rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        let _ = PlayEnhMetaFile(dc, emf, &rect);
        let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let ink = pixels
            .chunks(4)
            .filter(|p| p[0] != 0xFF || p[1] != 0xFF || p[2] != 0xFF)
            .count();
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        ink
    }

    /// What `offer_object.exe` left on the clipboard (a process that ended
    /// before this one started): the six formats, the picture, the object that
    /// `OleCreateFromData` makes from it, then the double-click on that object.
    /// Needs `object.bin` and `picture.emf` beside the executable.
    fn scenario_paste(r: &mut Report) {
        unsafe {
            let object_file = here().join("object.bin");
            let Ok(picture) = std::fs::read(here().join("picture.emf")) else {
                return r.check("10", false, "picture.emf is missing beside the executable");
            };
            let wide_path = wide(&object_file.to_string_lossy());
            let Ok(offered) = StgOpenStorage(
                PCWSTR(wide_path.as_ptr()),
                None,
                STGM_READ | STGM_SHARE_DENY_WRITE,
                None,
                0,
            ) else {
                return r.check("10", false, "object.bin is missing or not a compound file");
            };
            let expected = read_native(&offered);
            let data = match OleGetClipboard() {
                Ok(data) => data,
                Err(e) => {
                    return r.check(
                        "10",
                        false,
                        &format!("OleGetClipboard = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let register = |name: &str| {
                let name = wide(name);
                RegisterClipboardFormatW(PCWSTR(name.as_ptr())) as u16
            };
            let embed = register("Embed Source");
            let descriptor = register("Object Descriptor");
            let star_embed = register("Star Embed Source (XML)");
            let star_descriptor = register("Star Object Descriptor (XML)");
            let query = |cf: u16, tymed: TYMED| {
                let wanted = FORMATETC {
                    cfFormat: cf,
                    ptd: std::ptr::null_mut(),
                    dwAspect: DVASPECT_CONTENT.0,
                    lindex: -1,
                    tymed: tymed.0 as u32,
                };
                (wanted, data.QueryGetData(&wanted) == S_OK)
            };
            let present: Vec<(u16, bool)> = [
                (embed, TYMED_ISTORAGE),
                (descriptor, TYMED_HGLOBAL),
                (14, TYMED_ENHMF),
                (3, TYMED_MFPICT),
                (star_embed, TYMED_HGLOBAL),
                (star_descriptor, TYMED_HGLOBAL),
            ]
            .into_iter()
            .map(|(cf, tymed)| (cf, query(cf, tymed).1))
            .collect();
            let formats_ok = present.iter().all(|(_, here)| *here);

            // The picture, played: not blank.
            let (emf_wanted, _) = query(14, TYMED_ENHMF);
            let ink = match data.GetData(&emf_wanted) {
                Ok(mut medium) => {
                    let ink = ink_of(medium.u.hEnhMetaFile, 240, 150);
                    ReleaseStgMedium(&mut medium);
                    ink
                }
                Err(_) => 0,
            };

            // LibreOffice's two formats.
            let star_file = data
                .GetData(&query(star_embed, TYMED_HGLOBAL).0)
                .map(|mut medium| take_hglobal(&mut medium))
                .unwrap_or_default();
            let star_native = memory_stream(&star_file, NATIVE_STREAM);
            let star_preview = memory_stream(&star_file, "Preview");
            let description = data
                .GetData(&query(star_descriptor, TYMED_HGLOBAL).0)
                .map(|mut medium| take_hglobal(&mut medium))
                .unwrap_or_default();
            let word = |at: usize| {
                description
                    .get(at..at + 4)
                    .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
            };
            let clsid = GUID::from_u128(CLSID);
            let mut clsid_bytes = Vec::new();
            clsid_bytes.extend_from_slice(&clsid.data1.to_le_bytes());
            clsid_bytes.extend_from_slice(&clsid.data2.to_le_bytes());
            clsid_bytes.extend_from_slice(&clsid.data3.to_le_bytes());
            clsid_bytes.extend_from_slice(&clsid.data4);
            let frame = |at: usize| i32::from_le_bytes(picture[at..at + 4].try_into().unwrap());
            let (frame_w, frame_h) = (frame(32) - frame(24), frame(36) - frame(28));
            let star_ok = star_native.as_deref() == Some(expected.as_slice())
                && star_preview.as_deref() == Some(picture.as_slice())
                && word(0) == Some(description.len() as i32)
                && description.get(4..20) == Some(clsid_bytes.as_slice())
                && word(24) == Some(frame_w)
                && word(28) == Some(frame_h);

            // The object a container makes of it.
            let site = new_site(Mode::Saves);
            let site_if: IOleClientSite = site.to_interface();
            // A storage that is not the document's of the container: the paste fills it.
            let wide_path = wide(&std::env::temp_dir().join("sf-pasted.stg").to_string_lossy());
            let target = match StgCreateDocfile(
                PCWSTR(wide_path.as_ptr()),
                STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE,
                None,
            ) {
                Ok(target) => target,
                Err(e) => {
                    return r.check(
                        "10",
                        false,
                        &format!("target storage = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let mut raw: *mut c_void = std::ptr::null_mut();
            let created = OleCreateFromData(
                &data,
                &IOleObject::IID,
                OLERENDER_NONE,
                std::ptr::null(),
                &site_if,
                &target,
                &mut raw,
            );
            if created.is_err() {
                return r.check(
                    "10",
                    false,
                    &format!(
                        "formats {present:?}; ink {ink}; OleCreateFromData = {}",
                        hex(&created)
                    ),
                );
            }
            let obj = IOleObject::from_raw(raw);
            *site.obj.borrow_mut() = Some(obj.clone());
            *site.stg.borrow_mut() = Some(target.clone());
            let _ = OleSetContainedObject(&obj, true);
            let class = ReadClassStg(&target).ok();
            let pasted_native = read_native(&target);
            let pasted_preview = read_stream(&target, "Preview");
            let o = Opened {
                site,
                stg: target,
                obj,
                site_if,
            };
            // The double-click on the pasted object: one update, then Close.
            start_scenario("edit-close");
            let click = o.double_click();
            let saved = pump_until(Duration::from_secs(30), || o.site.saves.get() >= 1);
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let after = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            let edited = [expected.as_slice(), b"-v1"].concat();
            let ok = formats_ok
                && ink > 100
                && star_ok
                && class == Some(clsid)
                && pasted_native == expected
                && pasted_preview == picture
                && click.is_ok()
                && saved
                && close.is_ok()
                && after == edited
                && gone;
            r.check(
                "10",
                ok,
                &format!(
                    "formats present {present:?}; picture played, {ink} pixels not white; Star Embed Source holds Native {} and Preview {}, Star Object Descriptor {} bytes, size {:?}x{:?} (frame {frame_w}x{frame_h}); pasted class {}; Native identical {}; Preview identical {}; DoVerb {}; update saved {saved}; Close {}; Native after the update is the envelope plus the edit {}; server ended {gone}",
                    star_native.as_deref() == Some(expected.as_slice()),
                    star_preview.as_deref() == Some(picture.as_slice()),
                    description.len(),
                    word(24),
                    word(28),
                    class == Some(clsid),
                    pasted_native == expected,
                    pasted_preview == picture,
                    hex(&click),
                    hex(&close),
                    after == edited,
                ),
            );
            o.release();
        }
    }

    /// Close(NOSAVE) with nothing pending: the application is asked to finish and ends.
    fn scenario_nosave_idle(r: &mut Report) {
        unsafe {
            start_scenario("idle");
            let o = match open_object("sf-nosave-idle.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "11",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let started_app =
                pump_until(Duration::from_secs(30), || app_notes().contains("started"));
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let took = started.elapsed();
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "11",
                click.is_ok() && started_app && close.is_ok() && took < Duration::from_secs(10) && notes.contains("finish seen") && !notes.contains("gone seen") && notes.contains("document Report.docx") && native == ORIGINAL && o.site.closed.get() == 1 && o.site.calls.get() == 0 && gone,
                &format!("DoVerb {}; Close(NOSAVE) {} in {} ms; document unchanged {}; SaveObject x{}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&close), took.as_millis(), native == ORIGINAL, o.site.calls.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// Close(NOSAVE) while the application holds a change: the update that comes is answered
    /// `ok` without being put into the document (decision 628-3 T1: « Don't save » drops the
    /// change with the document), the application ends, the document is unchanged and no
    /// `gone` is ever sent.
    fn scenario_nosave_pending(r: &mut Report) {
        unsafe {
            start_scenario("finish-sends-refuse");
            let o = match open_object("sf-nosave-pending.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "12",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let took = started.elapsed();
            let answered = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "12",
                click.is_ok() && close.is_ok() && took < Duration::from_secs(10) && answered && notes.contains("answer 1 ok") && !notes.contains("answer 1 failed") && !notes.contains("gone seen") && native == ORIGINAL && o.site.calls.get() == 0 && o.site.closed.get() == 1 && gone,
                &format!("DoVerb {}; Close(NOSAVE) {} in {} ms; ok answered {answered}; document unchanged {}; SaveObject x{}; OnSave x{}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&close), took.as_millis(), native == ORIGINAL, o.site.calls.get(), o.site.on_save.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// What Word does when a document with a change not yet sent is closed (#579): `IsDirty` is
    /// S_OK because the application holds a change, `Save(fSameAsLoad)` asks the application for
    /// it and stores it, `SaveCompleted` answers `ok`, then `Close(NOSAVE)`: the application
    /// ends. `SaveObject` is never called (we are inside the document's own save).
    fn scenario_word_close_with_change(r: &mut Report) {
        unsafe {
            start_scenario("flush-sends");
            let o = match open_object("sf-word-close.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "13",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let held = pump_until(Duration::from_secs(30), || {
                app_notes().contains("pending written")
            });
            // The server sees the `pending` file within its own look.
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = pump_until(Duration::from_secs(5), || persist.IsDirty() == S_OK);
            let started = Instant::now();
            let saved = OleSave(&persist, &o.stg, true).and_then(|()| persist.SaveCompleted(None));
            let committed = o.stg.Commit(STGC_DEFAULT.0 as u32);
            let took = started.elapsed();
            let stored = read_native(&o.stg);
            let answered = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let notes = app_notes();
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "13",
                click.is_ok() && held && dirty && saved.is_ok() && committed.is_ok() && took < Duration::from_secs(10) && stored == v(1) && answered && close.is_ok() && notes.contains("flush seen") && notes.contains("finish seen") && !notes.contains("answer 1 failed") && o.site.calls.get() == 0 && o.site.on_save.get() >= 1 && o.site.closed.get() == 1 && gone,
                &format!("DoVerb {}; IsDirty S_OK {dirty}; Save {} in {} ms; Native after the save is v1 {}; ok answered {answered}; Close(NOSAVE) {}; SaveObject x{}; OnSave x{}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&saved), took.as_millis(), stored == v(1), hex(&close), o.site.calls.get(), o.site.on_save.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// "Don't save" in Word: `IsDirty` is S_OK, then `Close(NOSAVE)` with no `Save`. The update that
    /// comes meanwhile is answered `ok` without being put into the document (decision 628-3 T1),
    /// the application finishes and ends; it never sees `gone`.
    fn scenario_word_dont_save(r: &mut Report) {
        unsafe {
            start_scenario("flush-sends");
            let o = match open_object("sf-word-dont-save.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "14",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let held = pump_until(Duration::from_secs(30), || {
                app_notes().contains("pending written")
            });
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = pump_until(Duration::from_secs(5), || persist.IsDirty() == S_OK);
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let finished = pump_until(Duration::from_secs(10), || {
                app_notes().contains("finish seen")
            });
            let notes = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "14",
                click.is_ok() && held && dirty && close.is_ok() && notes.contains("answer 1 ok") && !notes.contains("answer 1 failed") && finished && !notes.contains("gone seen") && o.site.calls.get() == 0 && native == ORIGINAL && o.site.closed.get() == 1 && gone,
                &format!("DoVerb {}; IsDirty S_OK {dirty}; Close(NOSAVE) {}; document unchanged {}; OnClose x{}; application: [{}]; server ended {gone}", hex(&click), hex(&close), native == ORIGINAL, o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// A copy while the application holds a change (`GetData` Embed Source, an internal `OleSave`
    /// with fSameAsLoad FALSE): no `flush` is ever asked and no `ok` is answered before the close; « Don't save » then drops
    /// the change with the document (`ok`, document unchanged).
    fn scenario_copy_while_pending(r: &mut Report) {
        unsafe {
            start_scenario("flush-sends");
            let o = match open_object("sf-copy-pending.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "15",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let click = o.double_click();
            let held = pump_until(Duration::from_secs(30), || {
                app_notes().contains("pending written")
            });
            let data: IDataObject = o.obj.cast().unwrap();
            let name = wide("Embed Source");
            let embed = RegisterClipboardFormatW(PCWSTR(name.as_ptr())) as u16;
            let format = FORMATETC {
                cfFormat: embed,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_ISTORAGE.0 as u32,
            };
            // Let the server look at the `pending` file first, then copy.
            pump_until(Duration::from_secs(1), || false);
            let copy = data.GetData(&format);
            // Time for a `flush` to show up, if one were (wrongly) written.
            pump_until(Duration::from_secs(2), || false);
            let notes = app_notes();
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            pump_until(Duration::from_secs(5), || {
                app_notes().contains("finish seen")
            });
            let after = app_notes();
            let native = read_native(&o.stg);
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "15",
                click.is_ok() && held && copy.is_ok() && !notes.contains("flush seen") && !notes.contains("answer 1 ok") && after.contains("answer 1 ok") && native == ORIGINAL && close.is_ok() && gone,
                &format!("DoVerb {}; GetData(Embed Source) {}; application before Close: [{}]; Close(NOSAVE) {}; application after: [{}]; server ended {gone}", hex(&click), hex(&copy), notes.replace('\n', " | "), hex(&close), after.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// Opens `name` on the `flush-sends` application and waits until it holds a change.
    unsafe fn open_holding(
        r: &mut Report,
        label: &str,
        name: &str,
    ) -> Option<(Opened, bool, bool)> {
        start_scenario("flush-sends");
        let o = match open_object(name, Mode::Saves) {
            Ok(o) => o,
            Err(e) => {
                r.check(
                    label,
                    false,
                    &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                );
                return None;
            }
        };
        let click = o.double_click().is_ok();
        let held = pump_until(Duration::from_secs(30), || {
            app_notes().contains("pending written")
        });
        Some((o, click, held))
    }

    /// The question of Word, then « Don't save », as the third Windows trial logged it (A3):
    /// `IsDirty` S_OK, the update comes while the question is on screen, then `Close(NOSAVE)`
    /// seconds later with no `Save`. The update is held (no `SaveObject`, nothing written
    /// into the document), then answered `ok` by the `Close(NOSAVE)` without being stored
    /// (decision 628-3 T1: the change goes with the document and StokesForge closes). Before
    /// #628 it went by `SaveObject` at once and the document took it.
    fn scenario_question_dont_save(r: &mut Report) {
        unsafe {
            let Some((o, click, held)) = open_holding(r, "16", "sf-question-dont-save.stg") else {
                return;
            };
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = pump_until(Duration::from_secs(5), || persist.IsDirty() == S_OK);
            let sent = pump_until(Duration::from_secs(10), || {
                app_notes().contains("update 1 sent")
            });
            // The question stays on screen a moment: the server sees the update meanwhile.
            pump_until(Duration::from_millis(1500), || false);
            let calls_before = o.site.calls.get();
            let unchanged_before = read_native(&o.stg) == ORIGINAL;
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let finished = pump_until(Duration::from_secs(10), || {
                app_notes().contains("finish seen")
            });
            let notes = app_notes();
            let unchanged = read_native(&o.stg) == ORIGINAL;
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "16",
                click && held && dirty && sent && calls_before == 0 && unchanged_before && close.is_ok() && notes.contains("answer 1 ok") && !notes.contains("answer 1 failed") && finished && !notes.contains("gone seen") && o.site.calls.get() == 0 && unchanged && o.site.closed.get() == 1 && gone,
                &format!("IsDirty S_OK {dirty}; update sent {sent}; before the answer: SaveObject x{calls_before}, document unchanged {unchanged_before}, OnDataChange x{}; Close(NOSAVE) {}; document unchanged {unchanged}; OnClose x{}; application: [{}]; server ended {gone}", o.site.data_changes.get(), hex(&close), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The save of Word as the third trial logged it (A4 Ctrl+S, A5 « Save » of a new
    /// document): the picture (`GetData` cf=14) is asked FIRST, then `IsDirty`, then `Save`.
    /// The picture must be the one of the change held: `GetData` asks for it and waits. Then
    /// the save in place stores it and `SaveCompleted` answers `ok`, with no `SaveObject`.
    /// Before the fix `GetData` answered the old picture (here: none, `DV_E_FORMATETC`) and
    /// the file kept it beside the new data.
    fn scenario_picture_first(r: &mut Report) {
        unsafe {
            let Some((o, click, held)) = open_holding(r, "17", "sf-picture-first.stg") else {
                return;
            };
            // The server looks at the `pending` file at the request itself.
            pump_until(Duration::from_millis(500), || false);
            let data: IDataObject = o.obj.cast().unwrap();
            let format = FORMATETC {
                cfFormat: 14,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_ENHMF.0 as u32,
            };
            let started = Instant::now();
            let picture = data.GetData(&format);
            let took = started.elapsed();
            let picture_ok = picture.is_ok();
            if let Ok(mut medium) = picture {
                ReleaseStgMedium(&mut medium);
            }
            let notes_after_picture = app_notes();
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = persist.IsDirty() == S_OK;
            let saved = OleSave(&persist, &o.stg, true).and_then(|()| persist.SaveCompleted(None));
            let committed = o.stg.Commit(STGC_DEFAULT.0 as u32);
            let stored = read_native(&o.stg) == v(1);
            let answered = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let notes = app_notes();
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "17",
                click && held && picture_ok && took < Duration::from_secs(10) && notes_after_picture.contains("flush seen") && notes_after_picture.contains("update 1 sent") && dirty && saved.is_ok() && committed.is_ok() && stored && answered && close.is_ok() && !notes.contains("answer 1 failed") && o.site.calls.get() == 0 && o.site.closed.get() == 1 && gone,
                &format!("GetData(cf=14) first: {} in {} ms; IsDirty S_OK {dirty}; Save {}; Native after the save is v1 {stored}; ok answered {answered}; Close(NOSAVE) {}; SaveObject x{}; OnClose x{}; application: [{}]; server ended {gone}", if picture_ok { "OK".to_string() } else { "failed".to_string() }, took.as_millis(), hex(&saved), hex(&close), o.site.calls.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The question of Word, then « Save » (A2): `IsDirty` S_OK, the update comes and is
    /// held, then Word saves: `IsDirty` S_OK again, the save in place stores it and
    /// `SaveCompleted` answers `ok`. `SaveObject` is never called.
    fn scenario_question_save(r: &mut Report) {
        unsafe {
            let Some((o, click, held)) = open_holding(r, "18", "sf-question-save.stg") else {
                return;
            };
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = pump_until(Duration::from_secs(5), || persist.IsDirty() == S_OK);
            let sent = pump_until(Duration::from_secs(10), || {
                app_notes().contains("update 1 sent")
            });
            pump_until(Duration::from_millis(1500), || false);
            let calls_before = o.site.calls.get();
            let unchanged_before = read_native(&o.stg) == ORIGINAL;
            let dirty_again = persist.IsDirty() == S_OK;
            let saved = OleSave(&persist, &o.stg, true).and_then(|()| persist.SaveCompleted(None));
            let committed = o.stg.Commit(STGC_DEFAULT.0 as u32);
            let stored = read_native(&o.stg) == v(1);
            let answered = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let close = o.obj.Close(OLECLOSE_NOSAVE);
            let notes = app_notes();
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "18",
                click && held && dirty && sent && calls_before == 0 && unchanged_before && dirty_again && saved.is_ok() && committed.is_ok() && stored && answered && close.is_ok() && notes.contains("finish seen") && !notes.contains("answer 1 failed") && o.site.calls.get() == 0 && o.site.closed.get() == 1 && gone,
                &format!("IsDirty S_OK {dirty}; update sent {sent}; before Save: SaveObject x{calls_before}, document unchanged {unchanged_before}; IsDirty S_OK {dirty_again}; Save {}; Native after the save is v1 {stored}; ok answered {answered}; Close(NOSAVE) {}; SaveObject x{}; OnClose x{}; application: [{}]; server ended {gone}", hex(&saved), hex(&close), o.site.calls.get(), o.site.closed.get(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// The question of Word, then « Cancel »: `IsDirty` S_OK, the update comes and is held,
    /// and nothing follows. After 60 s it goes by `SaveObject` like an update of Ctrl+S and is
    /// answered `ok`. About 70 s: run only when named (`container.exe 19`).
    fn scenario_question_cancel(r: &mut Report) {
        unsafe {
            let Some((o, click, held)) = open_holding(r, "19", "sf-question-cancel.stg") else {
                return;
            };
            let persist: IPersistStorage = o.obj.cast().unwrap();
            let dirty = pump_until(Duration::from_secs(5), || persist.IsDirty() == S_OK);
            let sent = pump_until(Duration::from_secs(10), || {
                app_notes().contains("update 1 sent")
            });
            pump_until(Duration::from_secs(30), || false);
            let calls_at_30s = o.site.calls.get();
            let answered = pump_until(Duration::from_secs(50), || {
                app_notes().contains("answer 1 ok")
            });
            let stored = read_native(&o.stg) == v(1);
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let notes = app_notes();
            let gone = wait_no_server(Duration::from_secs(15));
            r.check(
                "19",
                click && held && dirty && sent && calls_at_30s == 0 && answered && stored && o.site.calls.get() == 1 && close.is_ok() && !notes.contains("answer 1 failed") && !notes.contains("no final answer") && gone,
                &format!("IsDirty S_OK {dirty}; update sent {sent}; SaveObject x{calls_at_30s} after 30 s; ok answered {answered}; Native v1 {stored}; SaveObject x{}; Close {}; application: [{}]; server ended {gone}", o.site.calls.get(), hex(&close), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// What the scenarios 20 to 25 share (#628): the application holds a change
    /// (`flush-sends`), the container asks the picture the way PowerPoint does
    /// (`GetData` cf=3 until the update came), then `Close(SAVEIFDIRTY)`, which must return
    /// promptly with the change stored in the document and `wait` as the only answer.
    /// `moniker`: the container has a presentation file in the Running Object Table.
    struct Closed {
        o: Opened,
        ok: bool,
        detail: String,
    }

    unsafe fn close_holding(r: &mut Report, label: &str, moniker: bool) -> Option<Closed> {
        let (o, click, held) = open_holding(r, label, &format!("sf-{label}.stg"))?;
        let registered = !moniker || register_deck(&o.site, &format!("sf-{label}.pptx")).is_ok();
        let data: IDataObject = o.obj.cast().unwrap();
        let format = FORMATETC {
            cfFormat: 3,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_MFPICT.0 as u32,
        };
        pump_until(Duration::from_millis(500), || false);
        let mut picture = false;
        for _ in 0..3 {
            if let Ok(mut medium) = data.GetData(&format) {
                ReleaseStgMedium(&mut medium);
                picture = true;
            }
            if app_notes().contains("update 1 sent") {
                break;
            }
        }
        let calls_before = o.site.calls.get();
        let started = Instant::now();
        let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
        let took = started.elapsed();
        let native = read_native(&o.stg);
        let waited = pump_until(Duration::from_secs(5), || {
            app_notes().contains("answer 1 wait")
        });
        let notes = app_notes();
        let ok = click
            && held
            && registered
            && picture
            && calls_before == 0
            && close.is_ok()
            && took < Duration::from_secs(5)
            && native == v(1)
            && waited
            && !notes.contains("answer 1 ok");
        let detail = format!(
            "picture (cf=3) {picture}; deck registered {registered}; Close {} in {} ms; Native v1 {}; SaveObject x{}; wait answered {waited}",
            hex(&close),
            took.as_millis(),
            native == v(1),
            o.site.calls.get()
        );
        Some(Closed { o, ok, detail })
    }

    /// 20: the presentation is saved after the Close (« Save »): the file changes and the
    /// presentation leaves the table; `ok`, the application ends (it had `finish`), never `gone`.
    fn scenario_deck_save(r: &mut Report) {
        unsafe {
            let Some(c) = close_holding(r, "20", true) else {
                return;
            };
            deck_save(&c.o.site);
            deck_revoke(&c.o.site);
            let answered = pump_until(Duration::from_secs(15), || {
                app_notes().contains("answer 1 ok")
            });
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            r.check(
                "20",
                c.ok && answered
                    && notes.contains("finish seen")
                    && !notes.contains("gone seen")
                    && !notes.contains("no answer in 15 s")
                    && c.o.site.closed.get() == 1
                    && gone,
                &format!(
                    "{}; ok answered {answered}; server ended {gone}; application: [{}]",
                    c.detail,
                    notes.replace('\n', " | ")
                ),
            );
            c.o.release();
        }
    }

    /// 21: « Don't save »: the presentation leaves the table with the file unchanged: the
    /// change is dropped with it, so `ok` (decision of #628): the application ends, never `gone`.
    fn scenario_deck_dont_save(r: &mut Report) {
        unsafe {
            let Some(c) = close_holding(r, "21", true) else {
                return;
            };
            deck_revoke(&c.o.site);
            let answered = pump_until(Duration::from_secs(15), || {
                app_notes().contains("answer 1 ok")
            });
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            r.check(
                "21",
                c.ok && answered
                    && notes.contains("finish seen")
                    && !notes.contains("gone seen")
                    && !notes.contains("answer 1 failed")
                    && gone,
                &format!(
                    "{}; ok answered {answered}; server ended {gone}; application: [{}]",
                    c.detail,
                    notes.replace('\n', " | ")
                ),
            );
            c.o.release();
        }
    }

    /// 22: « Cancel »: the presentation stays open, so the server keeps waiting (25 s here, with
    /// no time limit) and renews `wait` before the application's 15 s; then « Save »: `ok`.
    /// Run only when named (about 40 s).
    fn scenario_deck_cancel(r: &mut Report) {
        unsafe {
            let Some(c) = close_holding(r, "22", true) else {
                return;
            };
            let early = pump_until(Duration::from_secs(25), || {
                let notes = app_notes();
                notes.contains("answer 1 ok") || notes.contains("answer 1 failed")
            });
            deck_save(&c.o.site);
            deck_revoke(&c.o.site);
            let answered = pump_until(Duration::from_secs(15), || {
                app_notes().contains("answer 1 ok")
            });
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            r.check(
                "22",
                c.ok && !early && answered && !notes.contains("no answer in 15 s") && !notes.contains("answer 1 failed") && !notes.contains("gone seen") && gone,
                &format!("{}; answered during the 25 s {early}; ok answered {answered}; server ended {gone}; application: [{}]", c.detail, notes.replace('\n', " | ")),
            );
            c.o.release();
        }
    }

    /// 23: no container moniker (`GetMoniker` E_NOTIMPL): nothing detectable, so `ok` at once,
    /// as before #628: no `wait`.
    fn scenario_deck_unconfirmed(r: &mut Report) {
        unsafe {
            let Some((o, click, held)) = open_holding(r, "23", "sf-23.stg") else {
                return;
            };
            let data: IDataObject = o.obj.cast().unwrap();
            let format = FORMATETC {
                cfFormat: 3,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_MFPICT.0 as u32,
            };
            pump_until(Duration::from_millis(500), || false);
            for _ in 0..3 {
                if let Ok(mut medium) = data.GetData(&format) {
                    ReleaseStgMedium(&mut medium);
                }
                if app_notes().contains("update 1 sent") {
                    break;
                }
            }
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let native = read_native(&o.stg);
            let answered = pump_until(Duration::from_secs(10), || {
                app_notes().contains("answer 1 ok")
            });
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            r.check(
                "23",
                click && held && close.is_ok() && native == v(1) && answered && !notes.contains("answer 1 wait") && !notes.contains("gone seen") && gone,
                &format!("Close {}; Native v1 {}; ok answered {answered}; server ended {gone}; application: [{}]", hex(&close), native == v(1), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// 24: the application sends its update only after `finish`, inside Close (scenario 3), with
    /// a moniker; then « Don't save »: `ok` (the change goes with the presentation).
    fn scenario_deck_finish_sends(r: &mut Report) {
        unsafe {
            start_scenario("finish-sends");
            let o = match open_object("sf-24.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "24",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let registered = register_deck(&o.site, "sf-24.pptx").is_ok();
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let waited = pump_until(Duration::from_secs(5), || {
                app_notes().contains("answer 1 wait")
            });
            let early = app_notes().contains("answer 1 ok");
            deck_revoke(&o.site);
            let answered = pump_until(Duration::from_secs(15), || {
                app_notes().contains("answer 1 ok")
            });
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            r.check(
                "24",
                click.is_ok() && registered && close.is_ok() && took < Duration::from_secs(5) && waited && !early && answered && !notes.contains("gone seen") && !notes.contains("answer 1 failed") && gone,
                &format!("Close {} in {} ms; wait answered {waited}; ok at once {early}; ok answered {answered}; server ended {gone}; application: [{}]", hex(&close), took.as_millis(), notes.replace('\n', " | ")),
            );
            o.release();
        }
    }

    /// 25: an idle application and a moniker: `Close(SAVEIFDIRTY)` ends the application as ever,
    /// no `wait` (nothing stored, nothing to confirm).
    fn scenario_deck_idle(r: &mut Report) {
        unsafe {
            start_scenario("idle");
            let o = match open_object("sf-25.stg", Mode::Saves) {
                Ok(o) => o,
                Err(e) => {
                    return r.check(
                        "25",
                        false,
                        &format!("OleLoad = 0x{:08X}", e.code().0 as u32),
                    )
                }
            };
            let registered = register_deck(&o.site, "sf-25.pptx").is_ok();
            let click = o.double_click();
            let started = Instant::now();
            let close = o.obj.Close(OLECLOSE_SAVEIFDIRTY);
            let took = started.elapsed();
            let gone = wait_no_server(Duration::from_secs(15));
            let notes = app_notes();
            deck_revoke(&o.site);
            r.check(
                "25",
                click.is_ok()
                    && registered
                    && close.is_ok()
                    && took < Duration::from_secs(10)
                    && notes.contains("finish seen")
                    && !notes.contains("answer")
                    && o.site.closed.get() == 1
                    && gone,
                &format!(
                    "Close {} in {} ms; OnClose x{}; application: [{}]; server ended {gone}",
                    hex(&close),
                    took.as_millis(),
                    o.site.closed.get(),
                    notes.replace('\n', " | ")
                ),
            );
            o.release();
        }
    }

    pub fn main() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let mut r = Report { failed: 0 };
        let started = Instant::now();
        let selected: Vec<String> = std::env::args().skip(1).collect();
        let wants = |n: &str| selected.is_empty() || selected.iter().any(|s| s == n);
        if wants("1") {
            scenario_edit(&mut r, "1", "edit-close", 1);
        }
        if wants("2") {
            scenario_edit(&mut r, "2", "two-updates", 2);
        }
        if wants("3") {
            scenario_close_during_edit(&mut r);
        }
        if wants("4") {
            scenario_silent_application(&mut r);
        }
        if wants("5") {
            scenario_refusal(&mut r);
        }
        if wants("6") {
            scenario_no_save(&mut r);
        }
        if wants("7") {
            scenario_busy(&mut r);
        }
        if wants("8") {
            scenario_missing_application(&mut r);
        }
        if wants("9") {
            scenario_second_double_click(&mut r);
        }
        if wants("11") {
            scenario_nosave_idle(&mut r);
        }
        if wants("12") {
            scenario_nosave_pending(&mut r);
        }
        if wants("13") {
            scenario_word_close_with_change(&mut r);
        }
        if wants("14") {
            scenario_word_dont_save(&mut r);
        }
        if wants("15") {
            scenario_copy_while_pending(&mut r);
        }
        if wants("16") {
            scenario_question_dont_save(&mut r);
        }
        if wants("17") {
            scenario_picture_first(&mut r);
        }
        if wants("18") {
            scenario_question_save(&mut r);
        }
        if wants("19") && !selected.is_empty() {
            scenario_question_cancel(&mut r);
        }
        if wants("20") {
            scenario_deck_save(&mut r);
        }
        if wants("21") {
            scenario_deck_dont_save(&mut r);
        }
        if wants("22") && !selected.is_empty() {
            scenario_deck_cancel(&mut r);
        }
        if wants("23") {
            scenario_deck_unconfirmed(&mut r);
        }
        if wants("24") {
            scenario_deck_finish_sends(&mut r);
        }
        if wants("25") {
            scenario_deck_idle(&mut r);
        }
        if wants("10") && !selected.is_empty() {
            scenario_paste(&mut r);
        }
        println!(
            "{} failure(s) in {:.1} s",
            r.failed,
            started.elapsed().as_secs_f64()
        );
        unsafe { OleUninitialize() };
        std::process::exit(if r.failed == 0 { 0 } else { 1 });
    }
}
