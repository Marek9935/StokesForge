//! The COM local server: the main loop and the class factory.
//!
//! Started by Windows with `-Embedding` when a container activates the class.
//! The class object is registered `REGCLS_SINGLEUSE`: one process per object,
//! which avoids the race seen in the trial (an activation reaching a server
//! that is about to quit). The process leaves when the object is released, no
//! lock remains and no edit session is left, or after 30 s when nobody ever
//! used it. Nothing registers the class here: the installer does.

use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoRegisterClassObject, CoRevokeClassObject, CLSCTX_LOCAL_SERVER, REGCLS_SINGLEUSE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::ids::CLSID;
use crate::object::{self, Factory};
use crate::trace::{code, log};

const POLL_TIMER: usize = 1;
const POLL_EVERY_MS: u32 = 100;
const WATCHDOG_TIMER: usize = 77;
const WATCHDOG_MS: u32 = 30_000;

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TIMER {
        match wparam.0 {
            // No panic crosses a window procedure either.
            POLL_TIMER => {
                let _ = std::panic::catch_unwind(object::tick);
            }
            // The last object left, or nobody ever used the server: leave if still so.
            WATCHDOG_TIMER | object::QUIT_TIMER => {
                if object::nothing_alive() {
                    log(|| format!("server: leaving (timer {})", wparam.0));
                    PostQuitMessage(0);
                } else if wparam.0 == object::QUIT_TIMER {
                    // Something came back (a new lock, an object): stay.
                    let _ = KillTimer(Some(hwnd), object::QUIT_TIMER);
                }
            }
            _ => {}
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The hidden window whose timer drives the transport, on the main thread.
unsafe fn make_host_window() -> Option<HWND> {
    let hinstance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
    let class = w!("StokesForgeOleHost");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(host_proc),
        hInstance: hinstance,
        lpszClassName: class,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR::null(),
        WINDOW_STYLE(0),
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        Some(hinstance),
        None,
    )
    .ok()?;
    object::set_host_window(hwnd);
    let polling = SetTimer(Some(hwnd), POLL_TIMER, POLL_EVERY_MS, None) != 0;
    // A server nobody used does not stay for ever.
    let watching = SetTimer(Some(hwnd), WATCHDOG_TIMER, WATCHDOG_MS, None) != 0;
    (polling && watching).then_some(hwnd)
}

/// Runs the server; the exit code of the process.
pub fn run() -> i32 {
    let embedding = std::env::args()
        .skip(1)
        .any(|a| a.eq_ignore_ascii_case("-embedding") || a.eq_ignore_ascii_case("/embedding"));
    if !embedding {
        unsafe {
            let _ = MessageBoxW(None, w!("This program is started by Word or PowerPoint when a StokesForge graph is opened. It has nothing to show on its own."), w!("StokesForge"), MB_OK | MB_ICONINFORMATION);
        }
        return 2;
    }
    unsafe {
        if let Err(e) = OleInitialize(None) {
            log(|| format!("OleInitialize failed: 0x{:08X}", e.code().0 as u32));
            return 1;
        }
        let Some(host) = make_host_window() else {
            log(|| "no host window".into());
            OleUninitialize();
            return 1;
        };
        let factory: windows::Win32::System::Com::IClassFactory = Factory.into();
        let registered = CoRegisterClassObject(
            &GUID::from_u128(CLSID),
            &factory,
            CLSCTX_LOCAL_SERVER,
            REGCLS_SINGLEUSE,
        );
        log(|| format!("CoRegisterClassObject = {}", code(&registered)));
        let mut status = 1;
        if let Ok(cookie) = registered {
            status = 0;
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = CoRevokeClassObject(cookie);
        }
        let _ = DestroyWindow(host);
        OleUninitialize();
        log(|| "server: exit".into());
        status
    }
}
