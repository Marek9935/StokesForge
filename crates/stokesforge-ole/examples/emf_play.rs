//! Plays the enhanced metafiles of the figures into a bitmap in memory and
//! compares them with the PNG of the same figure (#579, lot L2). Windows only;
//! elsewhere the program says so and exits with 1. Run under Wine (no display
//! driver: everything is drawn into a DIB section).
//!
//! ```text
//! emf_play.exe <folder> [name...]
//! ```
//!
//! The folder holds what `stokesforge-render-svg/examples/emf_figures.rs`
//! wrote: `<name>.emf` and `<name>.rgb` (width, height, RGB bytes of the PNG
//! over white). For each figure it writes `<name>.played.bmp` (the EMF played
//! at the PNG's size) and `<name>.wmf.bmp` (the classic metafile
//! `GetWinMetaFileBits` makes of it, which Word asks for, played the same way),
//! and prints the header of the file, the mean difference with the PNG per
//! colour channel (0 to 255), the share of pixels that differ by more than 96
//! on some channel, and how much of each picture is not white.

#[cfg(not(windows))]
fn main() {
    eprintln!("emf_play: Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    imp::main();
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;

    struct Canvas {
        dc: HDC,
        dib: HBITMAP,
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    impl Canvas {
        unsafe fn new(w: i32, h: i32) -> Canvas {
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
            let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .expect("CreateDIBSection");
            SelectObject(dc, dib.into());
            std::ptr::write_bytes(bits as *mut u8, 0xFF, (w * h * 4) as usize);
            Canvas {
                dc,
                dib,
                bits: bits as *mut u8,
                w,
                h,
            }
        }

        fn pixels(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) }
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.dc);
                let _ = DeleteObject(self.dib.into());
            }
        }
    }

    fn write_bmp(path: &Path, canvas: &Canvas) {
        let size = canvas.pixels().len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(54 + size).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&canvas.w.to_le_bytes());
        out.extend_from_slice(&(-canvas.h).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&[0; 16]);
        out.extend_from_slice(canvas.pixels());
        std::fs::write(path, out).expect("write bmp");
    }

    /// (mean abs difference per channel, share of strongly different pixels,
    /// ink of the played picture, ink of the PNG), the ink being the share of
    /// pixels that are not white.
    fn compare(canvas: &Canvas, png_rgb: &[u8]) -> (f64, f64, f64, f64) {
        let n = (canvas.w * canvas.h) as usize;
        let (mut sum, mut strong, mut ink_a, mut ink_b) = (0u64, 0usize, 0usize, 0usize);
        for (i, px) in canvas.pixels().as_chunks::<4>().0.iter().enumerate() {
            let a = [px[2], px[1], px[0]];
            let b = &png_rgb[i * 3..i * 3 + 3];
            let mut worst = 0u8;
            for c in 0..3 {
                let d = a[c].abs_diff(b[c]);
                sum += u64::from(d);
                worst = worst.max(d);
            }
            if worst > 96 {
                strong += 1;
            }
            if a != [255, 255, 255] {
                ink_a += 1;
            }
            if b != [255, 255, 255] {
                ink_b += 1;
            }
        }
        (
            sum as f64 / (3 * n) as f64,
            100.0 * strong as f64 / n as f64,
            100.0 * ink_a as f64 / n as f64,
            100.0 * ink_b as f64 / n as f64,
        )
    }

    unsafe fn play(dir: &Path, name: &str) -> bool {
        let emf = std::fs::read(dir.join(format!("{name}.emf"))).expect("emf");
        let rgb = std::fs::read(dir.join(format!("{name}.rgb"))).expect("rgb");
        let w = u32::from_le_bytes(rgb[0..4].try_into().unwrap()) as i32;
        let h = u32::from_le_bytes(rgb[4..8].try_into().unwrap()) as i32;
        let png = &rgb[8..];
        let hemf = SetEnhMetaFileBits(&emf);
        if hemf.is_invalid() {
            println!("{name}: SetEnhMetaFileBits refused the file");
            return false;
        }
        let mut header = ENHMETAHEADER::default();
        let got = GetEnhMetaFileHeader(
            hemf,
            std::mem::size_of::<ENHMETAHEADER>() as u32,
            Some(&mut header),
        );
        println!(
            "{name}: header read {got} bytes, frame {:?}, bounds {:?}, device {}x{} px = {}x{} mm, {} records, {} handles, {} bytes",
            (
                header.rclFrame.left,
                header.rclFrame.top,
                header.rclFrame.right,
                header.rclFrame.bottom
            ),
            (
                header.rclBounds.left,
                header.rclBounds.top,
                header.rclBounds.right,
                header.rclBounds.bottom
            ),
            header.szlDevice.cx,
            header.szlDevice.cy,
            header.szlMillimeters.cx,
            header.szlMillimeters.cy,
            header.nRecords,
            header.nHandles,
            header.nBytes
        );

        // The EMF into a bitmap the size of the PNG.
        let canvas = Canvas::new(w, h);
        let rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        let played = PlayEnhMetaFile(canvas.dc, hemf, &rect);
        let (diff, strong, ink_a, ink_b) = compare(&canvas, png);
        println!(
            "{name}: PlayEnhMetaFile {} | mean difference {diff:.2}/255 | {strong:.2} % of pixels differ by more than 96 | ink {ink_a:.2} % (png {ink_b:.2} %)",
            if played.as_bool() { "ok" } else { "FAILED" }
        );
        write_bmp(&dir.join(format!("{name}.played.bmp")), &canvas);

        // The classic metafile Word asks for, played the way a container
        // plays a METAFILEPICT: anisotropic, the frame as the window.
        let reference = GetDC(None);
        let size = GetWinMetaFileBits(hemf, None, MM_ANISOTROPIC.0, reference);
        let mut bits = vec![0u8; size as usize];
        let written = if size > 0 {
            GetWinMetaFileBits(hemf, Some(&mut bits), MM_ANISOTROPIC.0, reference)
        } else {
            0
        };
        ReleaseDC(None, reference);
        let _ = DeleteEnhMetaFile(Some(hemf));
        if written == 0 {
            println!("{name}: GetWinMetaFileBits gave nothing");
            return played.as_bool();
        }
        let classic = SetMetaFileBitsEx(&bits);
        let wmf = Canvas::new(w, h);
        SetMapMode(wmf.dc, MM_ANISOTROPIC);
        let _ = SetWindowExtEx(
            wmf.dc,
            header.rclFrame.right - header.rclFrame.left,
            header.rclFrame.bottom - header.rclFrame.top,
            None,
        );
        let _ = SetViewportExtEx(wmf.dc, w, h, None);
        let ok = PlayMetaFile(wmf.dc, classic);
        let (diff, strong, ink_a, _) = compare(&wmf, png);
        println!(
            "{name}: classic metafile {size} bytes, PlayMetaFile {} | mean difference {diff:.2}/255 | {strong:.2} % differ by more than 96 | ink {ink_a:.2} %",
            if ok.as_bool() { "ok" } else { "FAILED" }
        );
        write_bmp(&dir.join(format!("{name}.wmf.bmp")), &wmf);
        let _ = DeleteMetaFile(classic);
        played.as_bool()
    }

    pub fn main() {
        let mut args = std::env::args().skip(1);
        let dir = PathBuf::from(args.next().expect("usage: emf_play <folder> [name...]"));
        let mut names: Vec<String> = args.collect();
        if names.is_empty() {
            for entry in std::fs::read_dir(&dir).expect("folder").flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "emf") {
                    names.push(path.file_stem().unwrap().to_string_lossy().into_owned());
                }
            }
            names.sort();
        }
        let mut failed = false;
        for name in &names {
            failed |= !unsafe { play(&dir, name) };
        }
        std::process::exit(i32::from(failed));
    }
}
