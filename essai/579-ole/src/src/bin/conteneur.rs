//! Automated test container (stands in for Word) for the StokesForge OLE trial, issue #579.
//! Usage: conteneur.exe [kit.bin] [--big] [--spawn <stokesforge-ole-essai.exe>]
//! Without --spawn, run `stokesforge-ole-essai.exe --install` then `--copy` (or `--copy-big` with --big) first.
use sfole::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[implement(IOleClientSite, IAdviseSink)]
struct Site {
    saves: Cell<u32>,
    view: Cell<u32>,
    data: Cell<u32>,
    closed: Cell<u32>,
    shown: Cell<u32>,
    layout: Cell<u32>,
    obj: RefCell<Option<IOleObject>>,
    stg: RefCell<Option<IStorage>>,
    t_show: Cell<Option<Instant>>,
    t_save: Cell<Option<Instant>>,
    t_closed: Cell<Option<Instant>>,
}

impl IOleClientSite_Impl for Site_Impl {
    fn SaveObject(&self) -> Result<()> {
        self.saves.set(self.saves.get() + 1);
        self.t_save.set(Some(Instant::now()));
        let obj = self.obj.borrow().clone();
        let stg = self.stg.borrow().clone();
        let (Some(obj), Some(stg)) = (obj, stg) else { return Err(Error::from_hresult(E_FAIL)) };
        let ps: IPersistStorage = obj.cast()?;
        unsafe {
            OleSave(&ps, &stg, true)?;
            ps.SaveCompleted(None)?;
            stg.Commit(STGC_DEFAULT.0 as u32)?;
        }
        Ok(())
    }
    fn GetMoniker(&self, _a: &OLEGETMONIKER, _w: &OLEWHICHMK) -> Result<IMoniker> {
        Err(Error::from_hresult(E_NOTIMPL))
    }
    fn GetContainer(&self) -> Result<IOleContainer> {
        Err(Error::from_hresult(E_NOINTERFACE))
    }
    fn ShowObject(&self) -> Result<()> {
        Ok(())
    }
    fn OnShowWindow(&self, fshow: BOOL) -> Result<()> {
        if fshow.as_bool() && self.shown.get() == 0 {
            self.t_show.set(Some(Instant::now()));
        }
        if fshow.as_bool() {
            self.shown.set(self.shown.get() + 1);
        }
        Ok(())
    }
    fn RequestNewObjectLayout(&self) -> Result<()> {
        self.layout.set(self.layout.get() + 1);
        Ok(())
    }
}

impl IAdviseSink_Impl for Site_Impl {
    fn OnDataChange(&self, _f: *const FORMATETC, _m: *const STGMEDIUM) {
        self.data.set(self.data.get() + 1);
    }
    fn OnViewChange(&self, _a: u32, _l: i32) {
        self.view.set(self.view.get() + 1);
    }
    fn OnRename(&self, _m: Ref<IMoniker>) {}
    fn OnSave(&self) {}
    fn OnClose(&self) {
        self.closed.set(self.closed.get() + 1);
        self.t_closed.set(Some(Instant::now()));
    }
}

fn new_site() -> ComObject<Site> {
    ComObject::new(Site {
        saves: Cell::new(0),
        view: Cell::new(0),
        data: Cell::new(0),
        closed: Cell::new(0),
        shown: Cell::new(0),
        layout: Cell::new(0),
        obj: RefCell::new(None),
        stg: RefCell::new(None),
        t_show: Cell::new(None),
        t_save: Cell::new(None),
        t_closed: Cell::new(None),
    })
}

fn pump_until(limit: Duration, cond: impl Fn() -> bool) -> bool {
    let t0 = Instant::now();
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
            if t0.elapsed() > limit {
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

fn hx<T>(r: &Result<T>) -> String {
    res(r)
}

struct Flow {
    site: ComObject<Site>,
    stg: IStorage,
    obj: IOleObject,
    path: PathBuf,
}

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

unsafe fn wire(site: &ComObject<Site>, obj: &IOleObject, stg: &IStorage) {
    *site.obj.borrow_mut() = Some(obj.clone());
    *site.stg.borrow_mut() = Some(stg.clone());
    let _ = OleSetContainedObject(obj, true);
    let app = wide("Conteneur d'essai");
    let doc = wide("document.stg");
    let _ = obj.SetHostNames(PCWSTR(app.as_ptr()), PCWSTR(doc.as_ptr()));
    let sink: IAdviseSink = site.to_interface();
    let _ = obj.Advise(&sink);
    if let Ok(v) = obj.cast::<IViewObject>() {
        let _ = v.SetAdvise(DVASPECT_CONTENT, 0, &sink);
    }
    // Word and PowerPoint ask the handler to keep the metafile; Wine's OleCreateFromData does not by itself.
    if let Ok(c) = obj.cast::<IOleCache>() {
        let f = FORMATETC { cfFormat: 14, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ENHMF.0 as u32 };
        let cr = c.Cache(&f, 0);
        let m = FORMATETC { cfFormat: 3, tymed: TYMED_MFPICT.0 as u32, ..f };
        let mr = c.Cache(&m, 0);
        println!("INFO : IOleCache::Cache emf {} mfpict {}", hx(&cr), hx(&mr));
    }
    if let Ok(d) = obj.cast::<IDataObject>() {
        let f = FORMATETC { cfFormat: 14, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ENHMF.0 as u32 };
        let _ = d.DAdvise(&f, 0, &sink);
    }
}

fn read_native(stg: &IStorage) -> Result<Vec<u8>> {
    read_named(stg, STREAM)
}

fn read_named(stg: &IStorage, name: &str) -> Result<Vec<u8>> {
    unsafe {
        let n = wide(name);
        let s = stg.OpenStream(PCWSTR(n.as_ptr()), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0)?;
        let mut st = STATSTG::default();
        s.Stat(&mut st, STATFLAG_NONAME)?;
        let mut v = vec![0u8; st.cbSize as usize];
        let mut off = 0;
        while off < v.len() {
            let mut n = 0u32;
            s.Read(v.as_mut_ptr().add(off) as *mut c_void, (v.len() - off) as u32, Some(&mut n)).ok()?;
            if n == 0 {
                break;
            }
            off += n as usize;
        }
        v.truncate(off);
        Ok(v)
    }
}

/// (red, blue) pixel counts of the object drawn by OleDraw into a 320x200 DIB.
fn draw_counts(obj: &IOleObject) -> Result<(u32, u32)> {
    count_drawn(|dc, rc| unsafe { OleDraw(obj, DVASPECT_CONTENT.0, dc, rc) })
}

fn count_drawn(draw: impl FnOnce(HDC, &RECT) -> Result<()>) -> Result<(u32, u32)> {
    unsafe {
        let (w, h) = (320i32, 200i32);
        let bmi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let dc = CreateCompatibleDC(None);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old = SelectObject(dc, bmp.into());
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        px.fill(0xFF);
        let rc = RECT { left: 0, top: 0, right: w, bottom: h };
        let r = draw(dc, &rc);
        let (mut red, mut blue) = (0u32, 0u32);
        for p in px.chunks_exact(4) {
            let (b, g, r_) = (p[0], p[1], p[2]);
            if r_ > 200 && g < 60 && b < 60 {
                red += 1;
            }
            if b > 200 && r_ < 60 && g < 60 {
                blue += 1;
            }
        }
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        r?;
        Ok((red, blue))
    }
}

fn server_handle() -> Option<HANDLE> {
    let pid = reg_get_dword("ServerPid")?;
    unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok() }
}

fn wait_exit(h: HANDLE, limit: Duration) -> bool {
    pump_until(limit, || unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0)
}

fn secs(a: Option<Instant>, b: Option<Instant>) -> String {
    match (a, b) {
        (Some(a), Some(b)) => format!("{:.2} s", b.saturating_duration_since(a).as_secs_f64()),
        _ => "n/a".into(),
    }
}

/// (red, blue) pixels of the enhanced metafile the clipboard gives, played alone.
fn emf_counts(data: &IDataObject) -> Result<(u32, u32)> {
    unsafe {
        let f = FORMATETC { cfFormat: 14, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ENHMF.0 as u32 };
        let m = data.GetData(&f)?;
        let emf = m.u.hEnhMetaFile;
        count_drawn(|dc, rc| {
            let _ = PlayEnhMetaFile(dc, emf, rc);
            Ok(())
        })
    }
}

/// Scenarios 1 to 4 (and 6) on the object that is on the clipboard.
fn clipboard_scenarios(r: &mut Report, label: &str, big: bool, limit: Duration) {
    unsafe {
        let n = |i: u32| if label.is_empty() { format!("{i}") } else { format!("{label}.{i}") };
        let path = tmp(if big { "sf-conteneur-big.stg" } else { "sf-conteneur.stg" });
        let _ = std::fs::remove_file(&path);
        set_auto(Some(Color::Blue));
        // 1. paste
        let data = match OleGetClipboard() {
            Ok(d) => d,
            Err(e) => {
                r.check(&n(1), false, &format!("OleGetClipboard = 0x{:08X} (run --copy first)", e.code().0 as u32));
                return;
            }
        };
        println!("INFO : clipboard EMF alone (red, blue) = {:?}", emf_counts(&data).map_err(|e| e.code()));
        let p = wide(&path.to_string_lossy());
        let stg = match StgCreateDocfile(PCWSTR(p.as_ptr()), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None) {
            Ok(s) => s,
            Err(e) => {
                r.check(&n(1), false, &format!("StgCreateDocfile = 0x{:08X}", e.code().0 as u32));
                return;
            }
        };
        let site = new_site();
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        let t0 = Instant::now();
        let cr = OleCreateFromData(&data, &IOleObject::IID, OLERENDER_DRAW, std::ptr::null(), &site_if, &stg, &mut raw);
        let paste = t0.elapsed();
        if cr.is_err() || raw.is_null() {
            r.check(&n(1), false, &format!("OleCreateFromData = {}", hx(&cr)));
            return;
        }
        let obj = IOleObject::from_raw(raw);
        let cls = obj.GetUserClassID();
        let cls_stg = ReadClassStg(&stg);
        r.check(
            &n(1),
            matches!(&cls, Ok(c) if *c == CLSID) && matches!(&cls_stg, Ok(c) if *c == CLSID),
            &format!("OleCreateFromData = {} in {:.2} s; GetUserClassID = {}; ReadClassStg = {}", hx(&cr), paste.as_secs_f64(), hx(&cls), hx(&cls_stg)),
        );
        wire(&site, &obj, &stg);
        let flow = Flow { site, stg, obj, path };
        // 2. double-click, automatic blue, update and close
        let t1 = Instant::now();
        let dv = flow.obj.DoVerb(0, std::ptr::null(), &site_if, 0, HWND::default(), std::ptr::null());
        let handle = server_handle();
        let shown = pump_until(limit, || flow.site.shown.get() > 0);
        let to_window = flow.site.t_show.get().map(|t| t.saturating_duration_since(t1));
        let closed = pump_until(limit, || flow.site.closed.get() > 0);
        let native = read_native(&flow.stg);
        let blue_prefix = native.as_ref().map(|v| v.starts_with(&[MARK, b"COLOR=blue;"].concat())).unwrap_or(false);
        let size_ok = native.as_ref().map(|v| v.len() >= if big { BIG } else { SMALL }).unwrap_or(false);
        r.check(
            &n(2),
            dv.is_ok() && shown && closed && flow.site.saves.get() > 0 && (flow.site.view.get() > 0 || flow.site.data.get() > 0) && blue_prefix && size_ok,
            &format!(
                "DoVerb = {}; OnShowWindow(TRUE) {}; SaveObject x{}; OnClose x{}; OnViewChange x{}; OnDataChange x{}; Native {} bytes, COLOR=blue {}",
                hx(&dv),
                shown,
                flow.site.saves.get(),
                flow.site.closed.get(),
                flow.site.view.get(),
                flow.site.data.get(),
                native.as_ref().map(|v| v.len()).unwrap_or(0),
                blue_prefix
            ),
        );
        println!(
            "TIME {label}: paste {:.2} s; double-click to window {}; update (SaveObject to OnClose) {}; total verb {:.2} s",
            paste.as_secs_f64(),
            to_window.map(|d| format!("{:.2} s", d.as_secs_f64())).unwrap_or("n/a".into()),
            secs(flow.site.t_save.get(), flow.site.t_closed.get()),
            t1.elapsed().as_secs_f64()
        );
        // 3. draw
        let dr = draw_counts(&flow.obj);
        let (red, blue) = dr.as_ref().copied().unwrap_or((0, 0));
        r.check(&n(3), dr.is_ok() && blue > 0 && red == 0, &format!("OleDraw = {}; blue pixels {blue}, red pixels {red}", hx(&dr)));
        // 4. release everything, reopen from the file
        *flow.site.obj.borrow_mut() = None;
        *flow.site.stg.borrow_mut() = None;
        let path = flow.path.clone();
        drop(flow);
        drop(data);
        let exited = match handle {
            Some(h) => wait_exit(h, Duration::from_secs(10)),
            None => false,
        };
        r.check(&if label.is_empty() { "6".to_string() } else { format!("{label}.6") }, exited, "server process ended by itself within 10 s of the last release");
        let p = wide(&path.to_string_lossy());
        let stg2 = StgOpenStorage(PCWSTR(p.as_ptr()), None, STGM_READ | STGM_SHARE_EXCLUSIVE, None, 0);
        match stg2 {
            Err(e) => r.check(&n(4), false, &format!("StgOpenStorage = 0x{:08X}", e.code().0 as u32)),
            Ok(stg2) => {
                let site2 = new_site();
                let s2: IOleClientSite = site2.to_interface();
                let mut raw: *mut c_void = std::ptr::null_mut();
                let lr = OleLoad(&stg2, &IOleObject::IID, &s2, &mut raw);
                if lr.is_err() || raw.is_null() {
                    r.check(&n(4), false, &format!("OleLoad = {}", hx(&lr)));
                } else {
                    let o2 = IOleObject::from_raw(raw);
                    let dr = draw_counts(&o2);
                    let (red, blue) = dr.as_ref().copied().unwrap_or((0, 0));
                    let still = reg_get_dword("ServerPid").is_none();
                    r.check(&n(4), dr.is_ok() && blue > 0 && red == 0 && still, &format!("OleLoad = {}; OleDraw = {}; blue {blue}, red {red}; no server running {still}", hx(&lr), hx(&dr)));
                }
            }
        }
    }
}

/// Scenarios 8, 9 (real #610 objects, byte for byte) and 10 (CLSID of the storage).
fn object_scenario(r: &mut Report, label: u32, file: &str, limit: Duration) {
    unsafe {
        let (n, n10) = (label.to_string(), format!("10/{label}"));
        let path = tmp(&format!("sf-conteneur-obj{label}.stg"));
        if let Err(e) = std::fs::copy(file, &path) {
            r.check(&n, false, &format!("copy {file}: {e}"));
            return;
        }
        set_auto(Some(Color::Blue));
        let p = wide(&path.to_string_lossy());
        let stg = match StgOpenStorage(PCWSTR(p.as_ptr()), None, STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None, 0) {
            Ok(s) => s,
            Err(e) => {
                r.check(&n, false, &format!("StgOpenStorage = 0x{:08X}", e.code().0 as u32));
                return;
            }
        };
        let cls = ReadClassStg(&stg);
        r.check(&n10, matches!(&cls, Ok(c) if *c == CLSID), &format!("ReadClassStg = {}", hx(&cls)));
        let orig = read_native(&stg).unwrap_or_default();
        let site = new_site();
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        let t0 = Instant::now();
        let lr = OleLoad(&stg, &IOleObject::IID, &site_if, &mut raw);
        let load = t0.elapsed();
        if lr.is_err() || raw.is_null() {
            r.check(&n, false, &format!("OleLoad = {}", hx(&lr)));
            return;
        }
        let obj = IOleObject::from_raw(raw);
        wire(&site, &obj, &stg);
        let t1 = Instant::now();
        let dv = obj.DoVerb(0, std::ptr::null(), &site_if, 0, HWND::default(), std::ptr::null());
        let closed = pump_until(limit, || site.closed.get() > 0);
        let after = read_native(&stg).unwrap_or_default();
        let color = read_named(&stg, EXTRA_STREAM).map(|v| String::from_utf8_lossy(&v).to_string()).unwrap_or_default();
        let dr = draw_counts(&obj);
        let (red, blue) = dr.as_ref().copied().unwrap_or((0, 0));
        let same = !orig.is_empty() && after == orig;
        r.check(
            &n,
            dv.is_ok() && closed && same && color == "blue" && blue > 0 && red == 0,
            &format!("OleLoad = {} in {:.2} s; DoVerb = {}; OnClose {closed}; Native {} bytes identical {same}; EssaiCouleur {color:?}; blue {blue}, red {red}", hx(&lr), load.as_secs_f64(), hx(&dv), after.len()),
        );
        println!(
            "TIME {label}: double-click to window {}; update (SaveObject to OnClose) {}; total verb {:.2} s",
            site.t_show.get().map(|t| format!("{:.2} s", t.saturating_duration_since(t1).as_secs_f64())).unwrap_or("n/a".into()),
            secs(site.t_save.get(), site.t_closed.get()),
            t1.elapsed().as_secs_f64()
        );
    }
}

/// Scenario 13: after "Plus haut" and the update, GetExtent (handler) and the cached metafile give the 1.5x ratio.
fn tall_scenario(r: &mut Report, limit: Duration) {
    unsafe {
        let path = tmp("sf-conteneur-tall.stg");
        let _ = std::fs::remove_file(&path);
        set_auto(Some(Color::Blue));
        set_switch("AutoNoClose", None);
        set_switch("KeepOpen", Some("0"));
        set_switch("AutoTall", Some("1"));
        let data = match OleGetClipboard() {
            Ok(d) => d,
            Err(e) => {
                r.check("13", false, &format!("OleGetClipboard = 0x{:08X}", e.code().0 as u32));
                return;
            }
        };
        let p = wide(&path.to_string_lossy());
        let Ok(stg) = StgCreateDocfile(PCWSTR(p.as_ptr()), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None) else {
            r.check("13", false, "StgCreateDocfile failed");
            return;
        };
        let site = new_site();
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        let cr = OleCreateFromData(&data, &IOleObject::IID, OLERENDER_DRAW, std::ptr::null(), &site_if, &stg, &mut raw);
        if cr.is_err() || raw.is_null() {
            r.check("13", false, &format!("OleCreateFromData = {}", hx(&cr)));
            return;
        }
        let obj = IOleObject::from_raw(raw);
        wire(&site, &obj, &stg);
        let dv = obj.DoVerb(0, std::ptr::null(), &site_if, 0, HWND::default(), std::ptr::null());
        let closed = pump_until(limit, || site.closed.get() > 0);
        let ext = obj.GetExtent(DVASPECT_CONTENT);
        let ratio_ext = ext.as_ref().map(|s| s.cy as f64 / s.cx.max(1) as f64).unwrap_or(0.0);
        let mut ratio_emf = 0.0;
        if let Ok(d) = obj.cast::<IDataObject>() {
            let f = FORMATETC { cfFormat: 14, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ENHMF.0 as u32 };
            if let Ok(m) = d.GetData(&f) {
                let mut hd = ENHMETAHEADER::default();
                let hemf = m.u.hEnhMetaFile;
                if GetEnhMetaFileHeader(hemf, std::mem::size_of::<ENHMETAHEADER>() as u32, Some(&mut hd)) != 0 {
                    ratio_emf = (hd.rclFrame.bottom - hd.rclFrame.top) as f64 / (hd.rclFrame.right - hd.rclFrame.left).max(1) as f64;
                }
                let _ = DeleteEnhMetaFile(Some(hemf));
            }
        }
        let want = EXTENT_H_TALL as f64 / EXTENT_W as f64;
        let near = |x: f64| (x - want).abs() < 0.02;
        let native = read_native(&stg).unwrap_or_default();
        let marked = native.starts_with(&[MARK, b"COLOR=blue;TALL;"].concat());
        r.check(
            "13",
            dv.is_ok() && closed && near(ratio_ext) && near(ratio_emf) && marked,
            &format!("DoVerb = {}; OnClose {closed}; RequestNewObjectLayout x{}; GetExtent ratio {ratio_ext:.4}; cached metafile frame ratio {ratio_emf:.4}; expected {want:.4}; TALL stored {marked}", hx(&dv), site.layout.get()),
        );
        set_switch("AutoTall", None);
        *site.obj.borrow_mut() = None;
        *site.stg.borrow_mut() = None;
    }
}

/// Scenarios 11 (checkbox checked: Close leaves the window open) and 12 (unchecked: Close saves and closes).
fn close_scenario(r: &mut Report, keep: bool, limit: Duration) {
    unsafe {
        let n = if keep { "11" } else { "12" };
        let path = tmp(if keep { "sf-conteneur-close-keep.stg" } else { "sf-conteneur-close-save.stg" });
        let _ = std::fs::remove_file(&path);
        set_auto(Some(Color::Blue));
        set_switch("AutoNoClose", Some("1"));
        set_switch("KeepOpen", Some(if keep { "1" } else { "0" }));
        let data = match OleGetClipboard() {
            Ok(d) => d,
            Err(e) => {
                r.check(n, false, &format!("OleGetClipboard = 0x{:08X}", e.code().0 as u32));
                return;
            }
        };
        let p = wide(&path.to_string_lossy());
        let Ok(stg) = StgCreateDocfile(PCWSTR(p.as_ptr()), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None) else {
            r.check(n, false, "StgCreateDocfile failed");
            return;
        };
        let site = new_site();
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        let cr = OleCreateFromData(&data, &IOleObject::IID, OLERENDER_DRAW, std::ptr::null(), &site_if, &stg, &mut raw);
        if cr.is_err() || raw.is_null() {
            r.check(n, false, &format!("OleCreateFromData = {}", hx(&cr)));
            return;
        }
        let obj = IOleObject::from_raw(raw);
        wire(&site, &obj, &stg);
        let before = read_native(&stg).unwrap_or_default();
        let dv = obj.DoVerb(0, std::ptr::null(), &site_if, 0, HWND::default(), std::ptr::null());
        let pid = reg_get_dword("ServerPid");
        let shown = pump_until(limit, || site.shown.get() > 0);
        let t0 = Instant::now();
        let cl = obj.Close(OLECLOSE_SAVEIFDIRTY);
        let took = t0.elapsed();
        let after = read_native(&stg).unwrap_or_default();
        let proc_h = pid.and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, p).ok());
        let alive = proc_h.map(|h| WaitForSingleObject(h, 0) != WAIT_OBJECT_0).unwrap_or(false);
        let common = format!("DoVerb = {}; shown {shown}; Close = {} in {} ms; SaveObject x{}; server alive {alive}", hx(&dv), hx(&cl), took.as_millis(), site.saves.get());
        if keep {
            let ok = dv.is_ok() && cl.is_ok() && took < Duration::from_secs(1) && site.saves.get() == 0 && after == before && alive;
            r.check(n, ok, &format!("{common}; Native unchanged {}", after == before));
            if let Some(h) = proc_h {
                let _ = TerminateProcess(h, 0);
                wait_exit(h, Duration::from_secs(5));
            }
            reg_del_value("ServerPid");
        } else {
            let blue = after.starts_with(&[MARK, b"COLOR=blue;"].concat());
            let gone = proc_h.map(|h| wait_exit(h, Duration::from_secs(10))).unwrap_or(false);
            r.check(n, dv.is_ok() && cl.is_ok() && site.saves.get() > 0 && blue && gone, &format!("{common}; blue in storage {blue}; server ended {gone}"));
        }
        *site.obj.borrow_mut() = None;
        *site.stg.borrow_mut() = None;
    }
}

fn kit_scenario(r: &mut Report, kit: &str, limit: Duration) {
    unsafe {
        let path = tmp("sf-conteneur-kit.stg");
        if let Err(e) = std::fs::copy(kit, &path) {
            r.check("5", false, &format!("copy {kit}: {e}"));
            return;
        }
        set_auto(Some(Color::Blue));
        let p = wide(&path.to_string_lossy());
        let stg = match StgOpenStorage(PCWSTR(p.as_ptr()), None, STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None, 0) {
            Ok(s) => s,
            Err(e) => {
                r.check("5", false, &format!("StgOpenStorage = 0x{:08X}", e.code().0 as u32));
                return;
            }
        };
        let orig = read_native(&stg).unwrap_or_default();
        let site = new_site();
        let site_if: IOleClientSite = site.to_interface();
        let mut raw: *mut c_void = std::ptr::null_mut();
        let lr = OleLoad(&stg, &IOleObject::IID, &site_if, &mut raw);
        if lr.is_err() || raw.is_null() {
            r.check("5", false, &format!("OleLoad = {}", hx(&lr)));
            return;
        }
        let obj = IOleObject::from_raw(raw);
        wire(&site, &obj, &stg);
        let dv = obj.DoVerb(0, std::ptr::null(), &site_if, 0, HWND::default(), std::ptr::null());
        let closed = pump_until(limit, || site.closed.get() > 0);
        let after = read_native(&stg).unwrap_or_default();
        let head = [MARK, b"COLOR=blue;"].concat();
        let tail = &orig[MARK.len().min(orig.len())..];
        let ok = closed && after.starts_with(&head) && after.ends_with(tail) && after.len() == orig.len() + 11;
        r.check("5", dv.is_ok() && ok, &format!("DoVerb = {}; OnClose {closed}; Native {} -> {} bytes; COLOR=blue in front, tail unchanged {}", hx(&dv), orig.len(), after.len(), ok));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let big = args.iter().any(|a| a == "--big");
    let spawn = args.iter().position(|a| a == "--spawn").and_then(|i| args.get(i + 1)).cloned();
    let kit = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || (args[*i - 1] != "--spawn" && args[*i - 1] != "--objet"))).map(|(_, a)| a.clone());
    let objets: Vec<String> = args.windows(2).filter(|w| w[0] == "--objet").map(|w| w[1].clone()).collect();
    let mut child = None;
    unsafe {
        let _ = OleInitialize(None);
    }
    if let Some(exe) = &spawn {
        let _ = std::process::Command::new(exe).arg("--install").status();
        child = std::process::Command::new(exe).arg(if big { "--copy-big" } else { "--copy" }).spawn().ok();
        pump_until(Duration::from_secs(if big { 6 } else { 2 }), || false);
    }
    let mut r = Report { failed: 0 };
    let started = Instant::now();
    let limit = Duration::from_secs(if big { 90 } else { 20 });
    // the whole run is bounded: each wait has its own timeout
    if big {
        clipboard_scenarios(&mut r, "7", true, limit);
    } else {
        clipboard_scenarios(&mut r, "", false, limit);
        match &kit {
            Some(k) => kit_scenario(&mut r, k, limit),
            None => println!("SKIP 5: no kit file given"),
        }
    }
    if !big {
        tall_scenario(&mut r, limit);
        close_scenario(&mut r, false, limit);
    }
    set_switch("AutoNoClose", None);
    set_switch("KeepOpen", None);
    set_switch("AutoTall", None);
    for (i, o) in objets.iter().enumerate() {
        object_scenario(&mut r, 8 + i as u32, o, limit);
    }
    if !big {
        // Last: it kills the server, and Wine then keeps a dead class object.
        close_scenario(&mut r, true, limit);
    }
    set_auto(None);
    if let Some(mut c) = child {
        let _ = c.kill();
    }
    println!("{} failure(s) in {:.1} s", r.failed, started.elapsed().as_secs_f64());
    unsafe { OleUninitialize() };
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}
