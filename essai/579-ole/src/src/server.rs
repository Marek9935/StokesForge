//! The OLE object (IOleObject, IDataObject, IPersistStorage), its edit window and the COM local server.
use sfole::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::{RegisterClipboardFormatW, METAFILEPICT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::SHCreateStdEnumFmtEtc;
use windows::Win32::UI::WindowsAndMessaging::*;

static OBJS: AtomicI32 = AtomicI32::new(0);
static LOCKS: AtomicI32 = AtomicI32::new(0);
static MAIN_TID: AtomicU32 = AtomicU32::new(0);
static SERVER_MODE: AtomicBool = AtomicBool::new(false);

const CF_MFPICT: u16 = 3;
const CF_EMF: u16 = 14;
const ID_RED: usize = 101;
const ID_BLUE: usize = 102;
const ID_GREEN: usize = 103;
const ID_OK: usize = 104;
const ID_CANCEL: usize = 105;
const ID_KEEP: usize = 106;
const ID_TALL: usize = 107;
const GRAPH: (i32, i32, i32, i32) = (20, 70, 360, 225);

fn maybe_quit() {
    if SERVER_MODE.load(Ordering::SeqCst) && OBJS.load(Ordering::SeqCst) <= 0 && LOCKS.load(Ordering::SeqCst) <= 0 {
        log("server: no object and no lock left, quitting");
        unsafe {
            let _ = PostThreadMessageW(MAIN_TID.load(Ordering::SeqCst), WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

struct Fmts {
    embed: u16,
    objdesc: u16,
    svg: u16,
    png: u16,
    own: u16,
}

fn fmts() -> &'static Fmts {
    static F: OnceLock<Fmts> = OnceLock::new();
    F.get_or_init(|| unsafe {
        let r = |s: &str| {
            let w = wide(s);
            RegisterClipboardFormatW(PCWSTR(w.as_ptr())) as u16
        };
        Fmts { embed: r("Embed Source"), objdesc: r("Object Descriptor"), svg: r("image/svg+xml"), png: r("PNG"), own: r(PROGID) }
    })
}

fn fe(cf: u16, tymed: TYMED) -> FORMATETC {
    FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: tymed.0 as u32 }
}

fn herr(h: HRESULT) -> Error {
    Error::from_hresult(h)
}

/// Logs entry and result of a COM entry point; a panic becomes E_UNEXPECTED instead of crossing the boundary.
fn g<T>(name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    log(&format!("> {name}"));
    let r = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(herr(E_UNEXPECTED)));
    log(&format!("< {name} = {}", res(&r)));
    r
}

#[derive(PartialEq, Clone, Copy)]
pub enum Kind {
    Server,
    Clipboard,
}

struct State {
    payload: Arc<Vec<u8>>,
    orig_color: Option<Color>,
    received: (usize, u8),
    sfgp: bool,
    color: Color,
    tall: bool,
    orig_tall: bool,
    detached: bool,
    keep_hwnd: HWND,
    dirty: bool,
    nosave: bool,
    storage: Option<IStorage>,
    client: Option<IOleClientSite>,
    oleh: Option<IOleAdviseHolder>,
    datah: Option<IDataAdviseHolder>,
    hwnd: HWND,
    app: String,
    doc: String,
    closing: bool,
}

#[implement(IOleObject, IDataObject, IPersistStorage)]
pub struct GraphObject {
    kind: Kind,
    st: RefCell<State>,
}

type Me = ComObject<GraphObject>;

impl GraphObject {
    pub fn new(kind: Kind, payload: Vec<u8>) -> Self {
        if kind == Kind::Server {
            OBJS.fetch_add(1, Ordering::SeqCst);
        }
        GraphObject {
            kind,
            st: RefCell::new(State {
                payload: Arc::new(payload),
                orig_color: None,
                received: (0, 0),
                sfgp: false,
                color: Color::Red,
                tall: false,
                orig_tall: false,
                detached: false,
                keep_hwnd: HWND::default(),
                dirty: false,
                nosave: false,
                storage: None,
                client: None,
                oleh: None,
                datah: None,
                hwnd: HWND::default(),
                app: String::new(),
                doc: String::new(),
                closing: false,
            }),
        }
    }
    fn color(&self) -> Color {
        cur_color(&self.st.borrow())
    }
}

fn cur_color(st: &State) -> Color {
    if st.sfgp {
        st.color
    } else {
        payload_info(&st.payload).1.unwrap_or(Color::Red)
    }
}

impl Drop for GraphObject {
    fn drop(&mut self) {
        if self.kind == Kind::Server {
            OBJS.fetch_sub(1, Ordering::SeqCst);
            log("object released");
            maybe_quit();
        }
    }
}

// ---------- helpers ----------

unsafe fn hglobal_from(bytes: &[u8]) -> Result<HGLOBAL> {
    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
    let p = GlobalLock(h);
    if p.is_null() {
        return Err(herr(E_OUTOFMEMORY));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
    let _ = GlobalUnlock(h);
    Ok(h)
}

fn medium_hglobal(h: HGLOBAL) -> STGMEDIUM {
    STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: std::mem::ManuallyDrop::new(None) }
}

fn objdesc_bytes(tall: bool) -> Vec<u8> {
    let name: Vec<u8> = wide(USER_TYPE).iter().flat_map(|c| c.to_le_bytes()).collect();
    let src: Vec<u8> = wide("StokesForge (essai OLE)").iter().flat_map(|c| c.to_le_bytes()).collect();
    let head = std::mem::size_of::<OBJECTDESCRIPTOR>();
    let total = head + name.len() + src.len();
    let od = OBJECTDESCRIPTOR {
        cbSize: total as u32,
        clsid: CLSID,
        dwDrawAspect: DVASPECT_CONTENT.0,
        sizel: SIZE { cx: EXTENT_W, cy: extent_h(tall) },
        pointl: POINTL { x: 0, y: 0 },
        dwStatus: 528,
        dwFullUserTypeName: head as u32,
        dwSrcOfCopy: (head + name.len()) as u32,
    };
    let mut v = vec![0u8; head];
    unsafe { std::ptr::copy_nonoverlapping(&od as *const _ as *const u8, v.as_mut_ptr(), head) };
    v.extend_from_slice(&name);
    v.extend_from_slice(&src);
    v
}

fn svg_text(c: Color) -> String {
    let (r, g, b) = c.rgb();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"200\" viewBox=\"0 0 320 200\"><rect width=\"320\" height=\"200\" fill=\"white\" stroke=\"black\" stroke-width=\"3\"/><path d=\"M30 170V35M30 170H290\" stroke=\"black\" stroke-width=\"2\" fill=\"none\"/><polyline points=\"30,150 80,70 130,120 180,60 230,110 290,50\" fill=\"none\" stroke=\"rgb({r},{g},{b})\" stroke-width=\"5\"/><text x=\"110\" y=\"25\" font-family=\"Arial\" font-weight=\"bold\" font-size=\"20\">StokesForge</text></svg>"
    )
}

unsafe fn write_stream(stg: &IStorage, name: &str, data: &[u8]) -> Result<()> {
    let n = wide(name);
    let s = stg.CreateStream(PCWSTR(n.as_ptr()), STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE, 0, 0)?;
    let mut off = 0usize;
    while off < data.len() {
        let chunk = (data.len() - off).min(1 << 30);
        let mut w = 0u32;
        s.Write(data.as_ptr().add(off) as *const c_void, chunk as u32, Some(&mut w)).ok()?;
        if w == 0 {
            return Err(herr(STG_E_WRITEFAULT));
        }
        off += w as usize;
    }
    Ok(())
}

/// Native stream + class + format/user type: the whole persistent state of the object.
unsafe fn write_to_storage(stg: &IStorage, payload: &[u8], extra: Option<(Color, bool)>) -> Result<()> {
    write_stream(stg, STREAM, payload)?;
    if let Some((c, tall)) = extra {
        write_stream(stg, EXTRA_STREAM, format!("{}{}", c.name(), if tall { ";tall" } else { "" }).as_bytes())?;
    }
    WriteClassStg(stg, &CLSID)?;
    let t = wide(USER_TYPE);
    WriteFmtUserTypeStg(stg, fmts().own, PCWSTR(t.as_ptr()))?;
    Ok(())
}

unsafe fn read_stream(s: &IStream) -> Result<Vec<u8>> {
    let mut st = STATSTG::default();
    s.Stat(&mut st, STATFLAG_NONAME)?;
    let size = st.cbSize as usize;
    let mut v = vec![0u8; size];
    let mut off = 0usize;
    while off < size {
        let mut n = 0u32;
        s.Read(v.as_mut_ptr().add(off) as *mut c_void, (size - off).min(1 << 30) as u32, Some(&mut n)).ok()?;
        if n == 0 {
            break;
        }
        off += n as usize;
    }
    v.truncate(off);
    Ok(v)
}

/// `Native`, else any root stream that starts with MARK.
unsafe fn read_color(stg: &IStorage) -> (Color, bool) {
    let n = wide(EXTRA_STREAM);
    let s = stg
        .OpenStream(PCWSTR(n.as_ptr()), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0)
        .and_then(|s| read_stream(&s))
        .map(|v| String::from_utf8_lossy(&v).to_string())
        .unwrap_or_default();
    let mut it = s.split(';');
    (it.next().and_then(Color::parse).unwrap_or(Color::Red), it.next() == Some("tall"))
}

unsafe fn read_native(stg: &IStorage) -> Result<Vec<u8>> {
    let n = wide(STREAM);
    if let Ok(s) = stg.OpenStream(PCWSTR(n.as_ptr()), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0) {
        return read_stream(&s);
    }
    log("Native missing, looking for a root stream starting with MARK");
    let en = stg.EnumElements(None, None, None)?;
    loop {
        let mut st = [STATSTG::default()];
        let mut fetched = 0u32;
        if en.Next(&mut st, Some(&mut fetched)).is_err() || fetched == 0 {
            break;
        }
        let name = st[0].pwcsName;
        let is_stream = st[0].r#type == STGTY_STREAM.0 as u32;
        if is_stream && !name.is_null() {
            if let Ok(s) = stg.OpenStream(PCWSTR(name.0), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0) {
                let mut head = vec![0u8; MARK.len()];
                let mut got = 0u32;
                let _ = s.Read(head.as_mut_ptr() as *mut c_void, head.len() as u32, Some(&mut got));
                if got as usize == MARK.len() && (head == MARK || is_sfgp(&head)) {
                    CoTaskMemFree(Some(name.0 as *const c_void));
                    let _ = s.Seek(0, STREAM_SEEK_SET, None);
                    return read_stream(&s);
                }
            }
        }
        if !name.is_null() {
            CoTaskMemFree(Some(name.0 as *const c_void));
        }
    }
    Err(herr(STG_E_FILENOTFOUND))
}

fn unk(me: &Me) -> IUnknown {
    me.to_interface::<IUnknown>()
}

fn send_data_change(me: &Me) {
    let h = me.st.borrow().datah.clone();
    if let Some(h) = h {
        let d: IDataObject = me.to_interface();
        let r = unsafe { h.SendOnDataChange(&d, None, 0) };
        log(&format!("SendOnDataChange = {}", res(&r)));
    }
}

fn set_color(me: &Me, c: Color) {
    {
        let mut st = me.st.borrow_mut();
        if st.sfgp {
            st.color = c;
        } else {
            let tall = st.tall;
            apply_color(Arc::make_mut(&mut st.payload), Some(c), tall);
        }
        st.dirty = true;
    }
    log(&format!("colour set to {}", c.name()));
    let h = me.st.borrow().hwnd;
    if h.0 as usize != 0 {
        unsafe {
            let _ = InvalidateRect(Some(h), None, true);
        }
    }
    send_data_change(me);
}

/// Toggles the height (x1.5, same width), then tells everyone: data change, new layout request.
fn toggle_tall(me: &Me) {
    {
        let mut st = me.st.borrow_mut();
        st.tall = !st.tall;
        if !st.sfgp {
            let (c, tall) = (payload_info(&st.payload).1.unwrap_or(Color::Red), st.tall);
            apply_color(Arc::make_mut(&mut st.payload), Some(c), tall);
        }
        st.dirty = true;
    }
    log(&format!("height toggled, tall={}", me.st.borrow().tall));
    let h = me.st.borrow().hwnd;
    if h.0 as usize != 0 {
        unsafe {
            let _ = InvalidateRect(Some(h), None, true);
        }
    }
    send_data_change(me);
    let site = me.st.borrow().client.clone();
    if let Some(s) = site {
        log(&format!("RequestNewObjectLayout = {}", res(&unsafe { s.RequestNewObjectLayout() })));
    }
}

fn window_title(st: &State) -> String {
    format!("{} - {} - {}", USER_TYPE, st.doc, st.app)
}

fn open_window(me: &Me) -> Result<()> {
    unsafe {
        let existing = me.st.borrow().hwnd;
        if existing.0 as usize != 0 {
            let _ = ShowWindow(existing, SW_SHOW);
            let _ = SetForegroundWindow(existing);
            return Ok(());
        }
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        static REG: OnceLock<()> = OnceLock::new();
        REG.get_or_init(|| {
            let cls = wide("StokesForgeEdit");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(edit_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void),
                lpszClassName: PCWSTR(Box::leak(cls.into_boxed_slice()).as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });
        let (title, info) = {
            let mut st = me.st.borrow_mut();
            let (ok, c) = payload_info(&st.payload);
            let kind = if st.sfgp { 2 } else { ok as u8 };
            st.orig_color = if st.sfgp { Some(st.color) } else { c };
            st.orig_tall = st.tall;
            st.received = (st.payload.len(), kind);
            st.closing = false;
            (window_title(&st), ())
        };
        let _ = info;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut rc = RECT { left: 0, top: 0, right: 700, bottom: 400 };
        let _ = AdjustWindowRect(&mut rc, style, false);
        let t = wide(&title);
        let cls = wide("StokesForgeEdit");
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(cls.as_ptr()), PCWSTR(t.as_ptr()), style, 200, 120, rc.right - rc.left, rc.bottom - rc.top, None, None, Some(hinst), None)?;
        let ctx = Box::into_raw(Box::new(me.clone()));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx as isize);
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let mk = |text: &str, id: usize, x: i32, y: i32, w: i32, h: i32| {
            let tx = wide(text);
            if let Ok(b) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("BUTTON"), PCWSTR(tx.as_ptr()), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32), x, y, w, h, Some(hwnd), Some(HMENU(id as *mut c_void)), Some(hinst), None) {
                SendMessageW(b, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
        };
        mk("Courbe rouge", ID_RED, 410, 70, 250, 40);
        mk("Courbe bleue", ID_BLUE, 410, 120, 250, 40);
        mk("Courbe verte", ID_GREEN, 410, 170, 250, 40);
        mk("Plus haut (même largeur)", ID_TALL, 410, 220, 250, 40);
        mk("Mettre à jour et fermer", ID_OK, 20, 330, 320, 46);
        mk("Fermer sans changer", ID_CANCEL, 360, 330, 320, 46);
        let tx = wide("Si le document se ferme : rester ouvert, ne rien rendre");
        let keep = CreateWindowExW(WINDOW_EX_STYLE(0), w!("BUTTON"), PCWSTR(tx.as_ptr()), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32), 20, 298, 660, 24, Some(hwnd), Some(HMENU(ID_KEEP as *mut c_void)), Some(hinst), None).unwrap_or_default();
        SendMessageW(keep, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        let checked = reg_get_str("KeepOpen").map(|s| s == "1").unwrap_or(false);
        SendMessageW(keep, BM_SETCHECK, Some(WPARAM(checked as usize)), Some(LPARAM(0)));
        {
            let mut st = me.st.borrow_mut();
            st.hwnd = hwnd;
            st.keep_hwnd = keep;
            st.detached = false;
        }
        let u = unk(me);
        let r = CoLockObjectExternal(&u, true, true);
        log(&format!("CoLockObjectExternal(TRUE) = {}", res(&r)));
        let site = me.st.borrow().client.clone();
        if let Some(site) = site {
            log(&format!("OnShowWindow(TRUE) = {}", res(&site.OnShowWindow(true))));
            log(&format!("ShowObject = {}", res(&site.ShowObject())));
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if let Some(c) = auto_color() {
            log(&format!("automatic mode: {}", c.name()));
            set_color(me, c);
            if reg_get_str("AutoTall").is_some() {
                toggle_tall(me);
            }
            if reg_get_str("AutoNoClose").is_none() {
                SetTimer(Some(hwnd), 1, 500, None);
            }
        }
    }
    Ok(())
}

/// Update (SaveObject + OnSave) or discard (restore the payload read at opening), then close.
fn close_edit(me: &Me, update: bool) {
    {
        let mut st = me.st.borrow_mut();
        if st.closing {
            return;
        }
        st.closing = true;
    }
    if update {
        let site = me.st.borrow().client.clone();
        if let Some(site) = site {
            log(&format!("SaveObject = {}", res(&unsafe { site.SaveObject() })));
        }
        let h = me.st.borrow().oleh.clone();
        if let Some(h) = h {
            log(&format!("SendOnSave = {}", res(&unsafe { h.SendOnSave() })));
        }
    } else {
        {
            let mut st = me.st.borrow_mut();
            let oc = st.orig_color;
            st.tall = st.orig_tall;
            if st.sfgp {
                st.color = oc.unwrap_or(Color::Red);
            } else {
                let tall = st.tall;
                apply_color(Arc::make_mut(&mut st.payload), oc, tall);
            }
            st.dirty = false;
        }
        send_data_change(me);
    }
    finish_close(me);
}

fn finish_close(me: &Me) {
    unsafe {
        let (hwnd, site, oleh, detached) = {
            let mut st = me.st.borrow_mut();
            let h = st.hwnd;
            st.hwnd = HWND::default();
            (h, st.client.clone(), st.oleh.clone(), st.detached)
        };
        if detached {
            log("closing the detached window: no COM call to the container");
            let _ = DestroyWindow(hwnd);
            me.st.borrow_mut().closing = false;
            return;
        }
        if let Some(site) = &site {
            if hwnd.0 as usize != 0 {
                log(&format!("OnShowWindow(FALSE) = {}", res(&site.OnShowWindow(false))));
            }
        }
        let u = unk(me);
        if hwnd.0 as usize != 0 {
            log(&format!("CoLockObjectExternal(FALSE) = {}", res(&CoLockObjectExternal(&u, false, true))));
            let _ = DestroyWindow(hwnd);
        }
        if let Some(h) = &oleh {
            log(&format!("SendOnClose = {}", res(&h.SendOnClose())));
        }
        log(&format!("CoDisconnectObject = {}", res(&CoDisconnectObject(&u, None))));
        let mut st = me.st.borrow_mut();
        st.client = None;
        st.oleh = None;
        st.datah = None;
        st.closing = false;
    }
}

/// The document is gone but the edit window stays: tell the container everything once, then never call it again.
fn detach(me: &Me) {
    unsafe {
        let (site, oleh, datah, hwnd) = {
            let st = me.st.borrow();
            (st.client.clone(), st.oleh.clone(), st.datah.clone(), st.hwnd)
        };
        let _ = datah;
        if let Some(h) = &oleh {
            log(&format!("SendOnClose = {}", res(&h.SendOnClose())));
        }
        if let Some(s) = &site {
            log(&format!("OnShowWindow(FALSE) = {}", res(&s.OnShowWindow(false))));
        }
        let u = unk(me);
        log(&format!("CoLockObjectExternal(FALSE) = {}", res(&CoLockObjectExternal(&u, false, true))));
        log(&format!("CoDisconnectObject = {}", res(&CoDisconnectObject(&u, None))));
        {
            let mut st = me.st.borrow_mut();
            st.client = None;
            st.oleh = None;
            st.datah = None;
            st.detached = true;
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

// ---------- window ----------

unsafe fn ctx_of(hwnd: HWND) -> Option<Me> {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Me;
    if p.is_null() {
        None
    } else {
        Some((*p).clone())
    }
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = catch_unwind(AssertUnwindSafe(|| edit_proc_inner(hwnd, msg, wp, lp)));
    r.unwrap_or_else(|_| {
        log("panic caught in the edit window procedure");
        LRESULT(0)
    })
}

unsafe fn edit_proc_inner(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(me) = ctx_of(hwnd) {
                let (color, recv, doc) = {
                    let st = me.st.borrow();
                    (cur_color(&st), st.received, st.doc.clone())
                };
                SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT));
                SetBkMode(hdc, TRANSPARENT);
                let l1: Vec<u16> = format!("Document : {}", if doc.is_empty() { "(sans nom)" } else { &doc }).encode_utf16().collect();
                let l2: Vec<u16> = match recv.1 {
                    2 => format!("Données reçues : {} octets, données StokesForge reconnues", recv.0),
                    k => format!("Données reçues : {} octets, marqueur {}", recv.0, if k == 1 { "OK" } else { "ABSENT" }),
                }.encode_utf16().collect();
                let _ = TextOutW(hdc, 20, 14, &l1);
                let _ = TextOutW(hdc, 20, 38, &l2);
                if me.st.borrow().detached {
                    let l3: Vec<u16> = "Document fermé : la fenêtre reste ouverte".encode_utf16().collect();
                    let _ = TextOutW(hdc, 20, 52, &l3);
                }
                let tall = me.st.borrow().tall;
                let w = if tall { (GRAPH.3 as i64 * EXTENT_W as i64 / EXTENT_H_TALL as i64) as i32 } else { GRAPH.2 };
                draw_graph(hdc, GRAPH.0, GRAPH.1, w, GRAPH.3, color);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            if let Some(me) = ctx_of(hwnd) {
                match wp.0 & 0xFFFF {
                    ID_RED => set_color(&me, Color::Red),
                    ID_BLUE => set_color(&me, Color::Blue),
                    ID_GREEN => set_color(&me, Color::Green),
                    ID_OK => close_edit(&me, true),
                    ID_CANCEL => close_edit(&me, false),
                    ID_TALL => toggle_tall(&me),
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = KillTimer(Some(hwnd), 1);
            if let Some(me) = ctx_of(hwnd) {
                log("automatic mode: update and close");
                close_edit(&me, true);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(me) = ctx_of(hwnd) {
                close_edit(&me, true);
            } else {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut Me;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---------- IPersist / IPersistStorage ----------

impl IPersist_Impl for GraphObject_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(CLSID)
    }
}

impl IPersistStorage_Impl for GraphObject_Impl {
    fn IsDirty(&self) -> HRESULT {
        let d = self.st.borrow().dirty;
        log(&format!("IPersistStorage::IsDirty = {}", if d { "S_OK" } else { "S_FALSE" }));
        if d {
            S_OK
        } else {
            S_FALSE
        }
    }
    fn InitNew(&self, pstg: Ref<IStorage>) -> Result<()> {
        g("IPersistStorage::InitNew", || unsafe {
            let stg = pstg.ok()?.clone();
            let payload = Arc::new(default_payload(SMALL, Color::Red, false));
            write_to_storage(&stg, &payload, None)?;
            let mut st = self.st.borrow_mut();
            st.sfgp = false;
            st.tall = false;
            st.payload = payload;
            st.storage = Some(stg);
            st.dirty = true;
            st.nosave = false;
            Ok(())
        })
    }
    fn Load(&self, pstg: Ref<IStorage>) -> Result<()> {
        g("IPersistStorage::Load", || unsafe {
            let stg = pstg.ok()?.clone();
            let data = read_native(&stg)?;
            let sfgp = is_sfgp(&data);
            let (color, tall) = if sfgp { read_color(&stg) } else { (Color::Red, payload_tall(&data)) };
            log(&format!("Load: {} bytes read, sfgp {sfgp}, colour {}", data.len(), color.name()));
            let mut st = self.st.borrow_mut();
            st.sfgp = sfgp;
            st.color = color;
            st.tall = tall;
            st.payload = Arc::new(data);
            st.storage = Some(stg);
            st.dirty = false;
            st.nosave = false;
            Ok(())
        })
    }
    fn Save(&self, pstgsave: Ref<IStorage>, fsameasload: BOOL) -> Result<()> {
        g("IPersistStorage::Save", || unsafe {
            let same = fsameasload.as_bool();
            let (payload, nosave, extra) = {
                let st = self.st.borrow();
                (st.payload.clone(), st.nosave, st.sfgp.then_some((st.color, st.tall)))
            };
            if nosave {
                return Err(herr(E_UNEXPECTED));
            }
            let stg = match pstgsave.as_ref() {
                Some(s) => s.clone(),
                None => self.st.borrow().storage.clone().ok_or_else(|| herr(E_POINTER))?,
            };
            write_to_storage(&stg, &payload, extra)?;
            let mut st = self.st.borrow_mut();
            st.nosave = true;
            if same {
                st.dirty = false;
            }
            Ok(())
        })
    }
    fn SaveCompleted(&self, pstgnew: Ref<IStorage>) -> Result<()> {
        g("IPersistStorage::SaveCompleted", || {
            let mut st = self.st.borrow_mut();
            if let Some(n) = pstgnew.as_ref() {
                st.storage = Some(n.clone());
                st.dirty = false;
            }
            st.nosave = false;
            Ok(())
        })
    }
    fn HandsOffStorage(&self) -> Result<()> {
        g("IPersistStorage::HandsOffStorage", || {
            let mut st = self.st.borrow_mut();
            st.storage = None;
            st.nosave = true;
            Ok(())
        })
    }
}

// ---------- IDataObject ----------

impl GraphObject_Impl {
    fn get_data(&self, f: &FORMATETC) -> Result<STGMEDIUM> {
        unsafe {
            let me = self.to_object();
            let fm = fmts();
            let cf = f.cfFormat;
            let want = |t: TYMED| f.tymed & (t.0 as u32) != 0;
            if f.dwAspect != DVASPECT_CONTENT.0 {
                return Err(herr(DV_E_DVASPECT));
            }
            let color = self.color();
            let tall = self.st.borrow().tall;
            if cf == CF_EMF {
                if !want(TYMED_ENHMF) {
                    return Err(herr(DV_E_TYMED));
                }
                let emf = make_emf(color, tall);
                return Ok(STGMEDIUM { tymed: TYMED_ENHMF.0 as u32, u: STGMEDIUM_0 { hEnhMetaFile: emf }, pUnkForRelease: std::mem::ManuallyDrop::new(None) });
            }
            if cf == CF_MFPICT {
                if !want(TYMED_MFPICT) {
                    return Err(herr(DV_E_TYMED));
                }
                let dc = CreateMetaFileW(PCWSTR::null());
                SetMapMode(dc, MM_ANISOTROPIC);
                let (w, h) = (2000, (2000 * extent_h(tall) as i64 / EXTENT_W as i64) as i32);
                let _ = SetWindowOrgEx(dc, 0, 0, None);
                let _ = SetWindowExtEx(dc, w, h, None);
                draw_graph(dc, 0, 0, w, h, color);
                let hmf = CloseMetaFile(dc);
                let h = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<METAFILEPICT>())?;
                let p = GlobalLock(h) as *mut METAFILEPICT;
                if p.is_null() {
                    return Err(herr(E_OUTOFMEMORY));
                }
                *p = METAFILEPICT { mm: MM_ANISOTROPIC.0 as i32, xExt: EXTENT_W, yExt: extent_h(tall), hMF: hmf };
                let _ = GlobalUnlock(h);
                return Ok(STGMEDIUM { tymed: TYMED_MFPICT.0 as u32, u: STGMEDIUM_0 { hMetaFilePict: h.0 }, pUnkForRelease: std::mem::ManuallyDrop::new(None) });
            }
            if cf == fm.embed {
                if !want(TYMED_ISTORAGE) {
                    return Err(herr(DV_E_TYMED));
                }
                let stg = StgCreateDocfile(PCWSTR::null(), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE, None)?;
                let ps: IPersistStorage = me.to_interface();
                OleSave(&ps, &stg, false)?;
                ps.SaveCompleted(None)?;
                return Ok(STGMEDIUM { tymed: TYMED_ISTORAGE.0 as u32, u: STGMEDIUM_0 { pstg: std::mem::ManuallyDrop::new(Some(stg)) }, pUnkForRelease: std::mem::ManuallyDrop::new(None) });
            }
            if cf == fm.objdesc || (self.kind == Kind::Clipboard && (cf == fm.svg || cf == fm.png)) {
                if !want(TYMED_HGLOBAL) {
                    return Err(herr(DV_E_TYMED));
                }
                let bytes: Vec<u8> = if cf == fm.objdesc {
                    objdesc_bytes(tall)
                } else if cf == fm.svg {
                    svg_text(color).into_bytes()
                } else {
                    include_bytes!("../preview.png").to_vec()
                };
                return Ok(medium_hglobal(hglobal_from(&bytes)?));
            }
            Err(herr(DV_E_FORMATETC))
        }
    }

    fn format_list(&self) -> Vec<FORMATETC> {
        let fm = fmts();
        let mut v = vec![fe(fm.embed, TYMED_ISTORAGE), fe(fm.objdesc, TYMED_HGLOBAL), fe(CF_EMF, TYMED_ENHMF), fe(CF_MFPICT, TYMED_MFPICT)];
        if self.kind == Kind::Clipboard {
            v.push(fe(fm.svg, TYMED_HGLOBAL));
            v.push(fe(fm.png, TYMED_HGLOBAL));
        }
        v
    }

    fn data_holder(&self) -> Result<IDataAdviseHolder> {
        if let Some(h) = self.st.borrow().datah.clone() {
            return Ok(h);
        }
        let h = unsafe { CreateDataAdviseHolder()? };
        self.st.borrow_mut().datah = Some(h.clone());
        Ok(h)
    }

    fn ole_holder(&self) -> Result<IOleAdviseHolder> {
        if let Some(h) = self.st.borrow().oleh.clone() {
            return Ok(h);
        }
        let h = unsafe { CreateOleAdviseHolder()? };
        self.st.borrow_mut().oleh = Some(h.clone());
        Ok(h)
    }
}

impl IDataObject_Impl for GraphObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> Result<STGMEDIUM> {
        let f = unsafe { *pformatetcin };
        g(&format!("IDataObject::GetData cf={} tymed={}", f.cfFormat, f.tymed), || self.get_data(&f))
    }
    fn GetDataHere(&self, pformatetc: *const FORMATETC, pmedium: *mut STGMEDIUM) -> Result<()> {
        let f = unsafe { *pformatetc };
        g(&format!("IDataObject::GetDataHere cf={}", f.cfFormat), || unsafe {
            if f.cfFormat != fmts().embed || f.tymed & (TYMED_ISTORAGE.0 as u32) == 0 {
                return Err(herr(DV_E_FORMATETC));
            }
            let stg = (*pmedium).u.pstg.as_ref().ok_or_else(|| herr(E_POINTER))?.clone();
            let (payload, extra) = {
                let st = self.st.borrow();
                (st.payload.clone(), st.sfgp.then_some((st.color, st.tall)))
            };
            write_to_storage(&stg, &payload, extra)
        })
    }
    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        let f = unsafe { *pformatetc };
        let h = if f.dwAspect != DVASPECT_CONTENT.0 {
            DV_E_DVASPECT
        } else {
            match self.format_list().iter().find(|x| x.cfFormat == f.cfFormat) {
                None => DV_E_FORMATETC,
                Some(x) if x.tymed & f.tymed == 0 => DV_E_TYMED,
                Some(_) => S_OK,
            }
        };
        log(&format!("IDataObject::QueryGetData cf={} = 0x{:08X}", f.cfFormat, h.0 as u32));
        h
    }
    fn GetCanonicalFormatEtc(&self, pformatectin: *const FORMATETC, pformatetcout: *mut FORMATETC) -> HRESULT {
        unsafe {
            if !pformatetcout.is_null() && !pformatectin.is_null() {
                *pformatetcout = *pformatectin;
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }
    fn SetData(&self, _pformatetc: *const FORMATETC, _pmedium: *const STGMEDIUM, _frelease: BOOL) -> Result<()> {
        g("IDataObject::SetData", || Err(herr(E_NOTIMPL)))
    }
    fn EnumFormatEtc(&self, dwdirection: u32) -> Result<IEnumFORMATETC> {
        g("IDataObject::EnumFormatEtc", || {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(herr(E_NOTIMPL));
            }
            unsafe { SHCreateStdEnumFmtEtc(&self.format_list()) }
        })
    }
    fn DAdvise(&self, pformatetc: *const FORMATETC, advf: u32, padvsink: Ref<IAdviseSink>) -> Result<u32> {
        g("IDataObject::DAdvise", || unsafe {
            let h = self.data_holder()?;
            let d: IDataObject = self.to_interface();
            h.Advise(&d, pformatetc, advf, padvsink.ok()?)
        })
    }
    fn DUnadvise(&self, dwconnection: u32) -> Result<()> {
        g("IDataObject::DUnadvise", || unsafe { self.data_holder()?.Unadvise(dwconnection) })
    }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        g("IDataObject::EnumDAdvise", || unsafe { self.data_holder()?.EnumAdvise() })
    }
}

// ---------- IOleObject ----------

impl IOleObject_Impl for GraphObject_Impl {
    fn SetClientSite(&self, pclientsite: Ref<IOleClientSite>) -> Result<()> {
        g("IOleObject::SetClientSite", || {
            self.st.borrow_mut().client = pclientsite.cloned();
            Ok(())
        })
    }
    fn GetClientSite(&self) -> Result<IOleClientSite> {
        g("IOleObject::GetClientSite", || self.st.borrow().client.clone().ok_or_else(|| herr(E_FAIL)))
    }
    fn SetHostNames(&self, szcontainerapp: &PCWSTR, szcontainerobj: &PCWSTR) -> Result<()> {
        g("IOleObject::SetHostNames", || unsafe {
            let (a, d) = (szcontainerapp.to_string().unwrap_or_default(), szcontainerobj.to_string().unwrap_or_default());
            log(&format!("host names: app={a:?} doc={d:?}"));
            let hwnd = {
                let mut st = self.st.borrow_mut();
                st.app = a;
                st.doc = d;
                if st.hwnd.0 as usize != 0 {
                    Some((st.hwnd, window_title(&st)))
                } else {
                    None
                }
            };
            if let Some((h, t)) = hwnd {
                let w = wide(&t);
                let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
            }
            Ok(())
        })
    }
    fn Close(&self, dwsaveoption: &OLECLOSE) -> Result<()> {
        g(&format!("IOleObject::Close({})", dwsaveoption.0), || {
            let me = self.to_object();
            let mode = dwsaveoption.0;
            let t0 = std::time::Instant::now();
            let (kh, win) = {
                let st = me.st.borrow();
                (st.keep_hwnd, st.hwnd)
            };
            {
                let mut st = me.st.borrow_mut();
                if st.closing || st.detached {
                    drop(st);
                    log("Close ignored: already closing or detached (S_OK at once)");
                    return Ok(());
                }
                st.closing = true;
            }
            let keep = win.0 as usize != 0 && unsafe { SendMessageW(kh, BM_GETCHECK, None, None) }.0 == 1;
            log(&format!("Close entered: dwSaveOption={mode}, window open={}, keep open={keep}", win.0 as usize != 0));
            if keep {
                me.st.borrow_mut().closing = false;
                detach(&me);
                log(&format!("Close spent {} ms (detached, nothing rendered)", t0.elapsed().as_millis()));
                return Ok(());
            }
            let dirty = me.st.borrow().dirty;
            if mode != OLECLOSE_NOSAVE.0 && dirty {
                let site = me.st.borrow().client.clone();
                if let Some(site) = site {
                    log(&format!("SaveObject = {}", res(&unsafe { site.SaveObject() })));
                }
                let h = me.st.borrow().oleh.clone();
                if let Some(h) = h {
                    let _ = unsafe { h.SendOnSave() };
                }
            }
            finish_close(&me);
            log(&format!("Close spent {} ms", t0.elapsed().as_millis()));
            Ok(())
        })
    }
    fn SetMoniker(&self, _w: &OLEWHICHMK, _pmk: Ref<IMoniker>) -> Result<()> {
        g("IOleObject::SetMoniker", || Err(herr(E_NOTIMPL)))
    }
    fn GetMoniker(&self, dwassign: &OLEGETMONIKER, dwwhichmoniker: &OLEWHICHMK) -> Result<IMoniker> {
        g("IOleObject::GetMoniker", || {
            let site = self.st.borrow().client.clone().ok_or_else(|| herr(E_FAIL))?;
            unsafe { site.GetMoniker(*dwassign, *dwwhichmoniker) }
        })
    }
    fn InitFromData(&self, _d: Ref<IDataObject>, _f: BOOL, _r: u32) -> Result<()> {
        g("IOleObject::InitFromData", || Err(herr(E_NOTIMPL)))
    }
    fn GetClipboardData(&self, _r: u32) -> Result<IDataObject> {
        g("IOleObject::GetClipboardData", || Err(herr(E_NOTIMPL)))
    }
    fn DoVerb(&self, iverb: i32, _lpmsg: *const MSG, pactivesite: Ref<IOleClientSite>, _lindex: i32, _hwndparent: HWND, _rc: *const RECT) -> Result<()> {
        g(&format!("IOleObject::DoVerb({iverb})"), || {
            let me = self.to_object();
            if me.st.borrow().client.is_none() {
                me.st.borrow_mut().client = pactivesite.cloned();
            }
            match iverb {
                0 | -1 | -2 => open_window(&me),
                -3 => {
                    let (h, site) = {
                        let st = me.st.borrow();
                        (st.hwnd, st.client.clone())
                    };
                    if h.0 as usize != 0 {
                        unsafe {
                            let _ = ShowWindow(h, SW_HIDE);
                        }
                        if let Some(s) = site {
                            let _ = unsafe { s.OnShowWindow(false) };
                        }
                    }
                    Ok(())
                }
                -4 | -5 => Err(herr(E_NOTIMPL)),
                _ => Err(herr(OLEOBJ_S_INVALIDVERB)),
            }
        })
    }
    fn EnumVerbs(&self) -> Result<IEnumOLEVERB> {
        g("IOleObject::EnumVerbs", || Err(herr(OLE_S_USEREG)))
    }
    fn Update(&self) -> Result<()> {
        g("IOleObject::Update", || Ok(()))
    }
    fn IsUpToDate(&self) -> Result<()> {
        g("IOleObject::IsUpToDate", || Ok(()))
    }
    fn GetUserClassID(&self) -> Result<GUID> {
        g("IOleObject::GetUserClassID", || Ok(CLSID))
    }
    fn GetUserType(&self, _f: &USERCLASSTYPE) -> Result<PWSTR> {
        g("IOleObject::GetUserType", || Err(herr(OLE_S_USEREG)))
    }
    fn SetExtent(&self, a: DVASPECT, s: *const SIZE) -> Result<()> {
        let (cx, cy) = if s.is_null() { (0, 0) } else { unsafe { ((*s).cx, (*s).cy) } };
        g(&format!("IOleObject::SetExtent aspect={} size={cx}x{cy}", a.0), || Ok(()))
    }
    fn GetExtent(&self, dwdrawaspect: DVASPECT) -> Result<SIZE> {
        g("IOleObject::GetExtent", || {
            if dwdrawaspect != DVASPECT_CONTENT {
                return Err(herr(DV_E_DVASPECT));
            }
            Ok(SIZE { cx: EXTENT_W, cy: extent_h(self.st.borrow().tall) })
        })
    }
    fn Advise(&self, padvsink: Ref<IAdviseSink>) -> Result<u32> {
        g("IOleObject::Advise", || unsafe { self.ole_holder()?.Advise(padvsink.ok()?) })
    }
    fn Unadvise(&self, dwconnection: u32) -> Result<()> {
        g("IOleObject::Unadvise", || unsafe { self.ole_holder()?.Unadvise(dwconnection) })
    }
    fn EnumAdvise(&self) -> Result<IEnumSTATDATA> {
        g("IOleObject::EnumAdvise", || unsafe { self.ole_holder()?.EnumAdvise() })
    }
    fn GetMiscStatus(&self, _a: DVASPECT) -> Result<OLEMISC> {
        g("IOleObject::GetMiscStatus", || Err(herr(OLE_S_USEREG)))
    }
    fn SetColorScheme(&self, _p: *const LOGPALETTE) -> Result<()> {
        g("IOleObject::SetColorScheme", || Err(herr(E_NOTIMPL)))
    }
}

// ---------- class factory and server loop ----------

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, punkouter: Ref<IUnknown>, riid: *const GUID, ppvobject: *mut *mut c_void) -> Result<()> {
        g("IClassFactory::CreateInstance", || unsafe {
            if !punkouter.is_null() {
                return Err(herr(CLASS_E_NOAGGREGATION));
            }
            let obj = ComObject::new(GraphObject::new(Kind::Server, default_payload(SMALL, Color::Red, false)));
            let u: IUnknown = obj.to_interface();
            u.query(riid, ppvobject).ok()
        })
    }
    fn LockServer(&self, flock: BOOL) -> Result<()> {
        g("IClassFactory::LockServer", || {
            if flock.as_bool() {
                LOCKS.fetch_add(1, Ordering::SeqCst);
            } else {
                LOCKS.fetch_sub(1, Ordering::SeqCst);
                maybe_quit();
            }
            Ok(())
        })
    }
}

pub fn run_server() {
    unsafe {
        let _ = OleInitialize(None);
        SERVER_MODE.store(true, Ordering::SeqCst);
        MAIN_TID.store(GetCurrentThreadId(), Ordering::SeqCst);
        reg_set_dword("ServerPid", std::process::id());
        let f: IClassFactory = Factory.into();
        let cookie = CoRegisterClassObject(&CLSID, &f, CLSCTX_LOCAL_SERVER, REGCLS_SINGLEUSE);
        log(&format!("CoRegisterClassObject = {}", res(&cookie)));
        if let Ok(cookie) = cookie {
            // Watchdog: a server nobody ever used does not stay for ever.
            SetTimer(None, 77, 30_000, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_TIMER && msg.hwnd.0 as usize == 0 && msg.wParam.0 == 77 && OBJS.load(Ordering::SeqCst) <= 0 && LOCKS.load(Ordering::SeqCst) <= 0 {
                    log("server: idle watchdog");
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = CoRevokeClassObject(cookie);
        }
        reg_del_value("ServerPid");
        OleUninitialize();
        log("server: exit");
    }
}
