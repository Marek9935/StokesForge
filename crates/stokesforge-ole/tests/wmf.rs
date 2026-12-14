//! The classic metafile handed out for `CF_METAFILEPICT` (#579, defect 4 of
//! the third Windows trial: PowerPoint got `E_FAIL` at every request and kept
//! its old picture). Windows only: it runs GDI.
#![cfg(windows)]

use std::ffi::c_void;

use stokesforge_ole::extent::Extent;
use stokesforge_ole::{picture, wmf};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;

/// An EMF drawn the way the application's is: a black rectangle over the
/// whole frame, filled through a path, with a Bézier edge.
fn path_emf(extent: Extent) -> Vec<u8> {
    unsafe {
        let frame = RECT {
            left: 0,
            top: 0,
            right: extent.cx,
            bottom: extent.cy,
        };
        let dc = CreateEnhMetaFileW(None, PCWSTR::null(), Some(&frame), PCWSTR::null());
        assert!(!dc.is_invalid());
        // The device units of the EMF DC: the pixels of its reference.
        let px = |himetric: i32, pixels, mm| {
            himetric * GetDeviceCaps(Some(dc), pixels) / GetDeviceCaps(Some(dc), mm) / 100
        };
        let (w, h) = (
            px(extent.cx, HORZRES, HORZSIZE),
            px(extent.cy, VERTRES, VERTSIZE),
        );
        let brush = CreateSolidBrush(COLORREF(0));
        let old = SelectObject(dc, brush.into());
        assert!(BeginPath(dc).as_bool());
        let _ = MoveToEx(dc, 0, 0, None);
        let _ = LineTo(dc, w, 0);
        let curve = [
            POINT { x: w, y: h / 3 },
            POINT { x: w, y: 2 * h / 3 },
            POINT { x: w, y: h },
        ];
        let _ = PolyBezierTo(dc, &curve);
        let _ = LineTo(dc, 0, h);
        let _ = CloseFigure(dc);
        assert!(EndPath(dc).as_bool());
        assert!(FillPath(dc).as_bool());
        SelectObject(dc, old);
        let _ = DeleteObject(brush.into());
        let emf = CloseEnhMetaFile(dc);
        let size = GetEnhMetaFileBits(emf, None);
        let mut bytes = vec![0u8; size as usize];
        GetEnhMetaFileBits(emf, Some(&mut bytes));
        let _ = DeleteEnhMetaFile(Some(emf));
        bytes
    }
}

/// Plays the classic metafile into a white bitmap of the window extent, the
/// way a container draws it into the object's frame; returns the share of
/// black pixels and whether the four corner areas are black.
fn play(bits: &[u8], (w, h): (i32, i32)) -> (f64, bool) {
    unsafe {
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
        let mut raw: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut raw, None, 0).unwrap();
        let old = SelectObject(dc, dib.into());
        let pixels = std::slice::from_raw_parts_mut(raw as *mut u32, (w * h) as usize);
        pixels.fill(0x00FF_FFFF);
        SetMapMode(dc, MM_ANISOTROPIC);
        let _ = SetViewportExtEx(dc, w, h, None);
        let metafile = SetMetaFileBitsEx(bits);
        assert!(!metafile.is_invalid());
        assert!(PlayMetaFile(dc, metafile).as_bool());
        let _ = DeleteMetaFile(metafile);
        let black = |x: i32, y: i32| pixels[(y * w + x) as usize] & 0x00FF_FFFF == 0;
        let share =
            pixels.iter().filter(|p| **p & 0x00FF_FFFF == 0).count() as f64 / pixels.len() as f64;
        // Near the edges: a drawing 3.6 % short (the window extent of a 92.5-dpi
        // screen) leaves the right and bottom ones white.
        let (mx, my) = ((w / 100).max(2), (h / 100).max(2));
        let corners = black(mx, my)
            && black(w - 1 - mx, my)
            && black(mx, h - 1 - my)
            && black(w - 1 - mx, h - 1 - my);
        SelectObject(dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        (share, corners)
    }
}

/// Witness: the former path (the EMF played into a metafile DC) drops the
/// path records and returns nothing (`E_FAIL` at each request of PowerPoint).
#[test]
fn a_path_drawn_emf_gives_a_classic_metafile_that_fills_the_extent_at_96_dpi() {
    for extent in [
        Extent {
            cx: 16_933,
            cy: 12_700,
        },
        Extent {
            cx: 8_467,
            cy: 6_350,
        },
        Extent {
            cx: 3_000,
            cy: 9_000,
        },
    ] {
        let emf = path_emf(extent);
        assert_eq!(picture::emf_frame(&emf), Some(extent));
        let bits = wmf::classic_metafile(&emf, extent).expect("a classic metafile");
        let target = picture::window_ext_96(extent);
        assert_eq!(picture::wmf_window_ext(&bits), Some(target), "{extent:?}");
        let (share, corners) = play(&bits, target);
        assert!(
            share > 0.9 && corners,
            "{extent:?}: {:.1} % black, corners {corners}",
            share * 100.0
        );
    }
}

/// The A/B path still answers (its window extent is the screen's business).
#[test]
fn the_screen_path_answers_too() {
    let extent = Extent {
        cx: 8_467,
        cy: 6_350,
    };
    let bits = wmf::screen_metafile(&path_emf(extent)).expect("a classic metafile");
    assert!(picture::wmf_window_ext(&bits).is_some());
}
