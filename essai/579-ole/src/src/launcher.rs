//! Launcher window: install, copy the trial graph (small or 20 MiB), uninstall.
use crate::reg;
use crate::server::{GraphObject, Kind};
use sfole::*;
use std::cell::RefCell;
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_INSTALL: usize = 201;
const ID_COPY: usize = 202;
const ID_COPY_BIG: usize = 203;
const ID_UNINSTALL: usize = 204;

thread_local! {
    static CLIP: RefCell<Option<ComObject<GraphObject>>> = const { RefCell::new(None) };
    static STATUS: RefCell<HWND> = const { RefCell::new(HWND(std::ptr::null_mut())) };
}

fn set_status(s: &str) {
    log(&format!("status: {s}"));
    let h = STATUS.with(|c| *c.borrow());
    if h.0 as usize != 0 {
        let w = wide(s);
        unsafe {
            let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        }
    }
}

fn copy(big: bool) {
    let payload = if big { default_payload(BIG, Color::Red, true) } else { default_payload(SMALL, Color::Red, false) };
    let n = payload.len();
    let obj = ComObject::new(GraphObject::new(Kind::Clipboard, payload));
    let d: IDataObject = obj.to_interface();
    let r = unsafe { OleSetClipboard(&d) };
    log(&format!("OleSetClipboard = {}", res(&r)));
    match r {
        Ok(()) => {
            CLIP.with(|c| *c.borrow_mut() = Some(obj));
            set_status(&format!("Graphe copié ({n} octets). Collez-le dans Word ou PowerPoint."));
        }
        Err(e) => set_status(&format!("Échec de la copie : 0x{:08X}", e.code().0 as u32)),
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = std::panic::catch_unwind(|| match msg {
        WM_COMMAND => {
            match wp.0 & 0xFFFF {
                ID_INSTALL => set_status(&match reg::install() {
                    Ok(s) => s,
                    Err(e) => e,
                }),
                ID_COPY => copy(false),
                ID_COPY_BIG => copy(true),
                ID_UNINSTALL => set_status(&match reg::uninstall() {
                    Ok(s) => s,
                    Err(e) => e,
                }),
                _ => {}
            }
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            if CLIP.with(|c| c.borrow().is_some()) {
                let r = unsafe { OleFlushClipboard() };
                log(&format!("OleFlushClipboard = {}", res(&r)));
            }
            unsafe { PostQuitMessage(0) };
            Some(LRESULT(0))
        }
        _ => None,
    });
    match r {
        Ok(Some(l)) => l,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run(auto_copy: Option<bool>) {
    unsafe {
        let _ = OleInitialize(None);
        let hinst: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let cls = wide("StokesForgeLauncher");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc_),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rc = RECT { left: 0, top: 0, right: 560, bottom: 400 };
        let _ = AdjustWindowRect(&mut rc, style, false);
        let title = wide("StokesForge - essai OLE (#579)");
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(cls.as_ptr()), PCWSTR(title.as_ptr()), style, 150, 100, rc.right - rc.left, rc.bottom - rc.top, None, None, Some(hinst), None) else {
            log("launcher window creation failed");
            return;
        };
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let mk = |class: PCWSTR, text: &str, id: usize, y: i32, h: i32, st: u32| -> HWND {
            let t = wide(text);
            let w = CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(t.as_ptr()), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(st), 20, y, 520, h, Some(hwnd), Some(HMENU(id as *mut c_void)), Some(hinst), None).unwrap_or_default();
            SendMessageW(w, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            w
        };
        let b = BS_PUSHBUTTON as u32 | WS_TABSTOP.0;
        mk(w!("BUTTON"), "1. Installer", ID_INSTALL, 20, 56, b);
        mk(w!("BUTTON"), "2. Copier le graphe d'essai", ID_COPY, 86, 56, b);
        mk(w!("BUTTON"), "Copier un gros graphe d'essai (20 Mo)", ID_COPY_BIG, 152, 56, b);
        mk(w!("BUTTON"), "3. Désinstaller", ID_UNINSTALL, 218, 56, b);
        let status = mk(w!("STATIC"), "Prêt.", 300, 292, 40, 0);
        STATUS.with(|c| *c.borrow_mut() = status);
        mk(w!("STATIC"), &format!("Journal : {}", log_path().display()), 301, 350, 40, 0);
        let _ = ShowWindow(hwnd, SW_SHOW);
        match auto_copy {
            Some(big) => copy(big),
            None => set_status("Prêt."),
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        OleUninitialize();
    }
}
