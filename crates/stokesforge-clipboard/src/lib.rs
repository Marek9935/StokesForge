//! Offer **the same figure in several forms** to the system clipboard
//! (issue #149): SVG preferably, then PNG, then PDF.
//!
//! # Why a separate crate
//!
//! egui only writes text (`Context::copy_text`) and `arboard`, which the tree
//! already contains, can only write text, HTML or a bitmap image:
//! neither offers `image/svg+xml` or `application/pdf`, nor several
//! types at once. A multi-format offer is **platform-specific** code,
//! with FFI: it lives here, with no dependency on the rest of the
//! workspace, rather than in the interface shell. This crate knows nothing
//! about StokesForge — it receives bytes labeled with a MIME type, in
//! the caller's order of preference.
//!
//! # An offer, not a choice
//!
//! [`offer`] publishes all the [`Representation`]s; it is **the receiving
//! application** that chooses among them, and some ignore the proposed
//! order (a word processor often takes the PNG before the SVG). The order
//! given is the order of intent — SVG, PNG, PDF — with no promise about the
//! receiver's choice.
//!
//! # Platforms
//!
//! | Display | Mechanism | Verified |
//! |---|---|---|
//! | Wayland | `Clipboard::store_formats` of the `vendor/smithay-clipboard` patch: the worker shared with egui-winit offers one `wl_data_source` per MIME type | by hand (see `docs/application/graph.md`) |
//! | X11 | an owner of the `CLIPBOARD` selection ([`x11`]), `TARGETS` then one type per representation | real test, `--ignored` |
//! | Windows | one registered format per representation (`PNG`, `image/svg+xml`, `application/pdf`); an offer that holds an [`mime::OLE_OBJECT`] goes through OLE instead ([`ole`](crate), the object, its picture and the LibreOffice formats) | Wine only (#579) |
//! | macOS | `NSPasteboard`, one UTI type per representation | compiles only |
//!
//! # Accepted limits
//!
//! - Wayland: the compositor accepts the selection only from the window that
//!   has keyboard focus and has just received an input (the "serial");
//!   otherwise the offer is **lost without an error** — this is also the
//!   behavior of egui-winit's text, and it is why the call starts from the Ctrl+C gesture.
//! - X11: no `INCR` protocol; a representation larger than an
//!   X request (256 KiB without the BIG-REQUESTS extension, about 16 MiB
//!   with it) is not offered. It is skipped, the others stay offered.
//! - The content disappears with the process (no clipboard manager
//!   supported on the X11 side).

use std::sync::Arc;

use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

#[cfg(all(unix, not(target_os = "macos")))]
mod wayland;
#[cfg(all(unix, not(target_os = "macos")))]
pub mod x11;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
mod object_data;
#[cfg(windows)]
mod ole;
#[cfg(windows)]
mod windows;

/// MIME types of a figure's representations, in StokesForge's order of
/// preference.
pub mod mime {
    /// Vector image.
    pub const SVG: &str = "image/svg+xml";
    /// Raster image.
    pub const PNG: &str = "image/png";
    /// PDF document.
    pub const PDF: &str = "application/pdf";
    /// LibreOffice drawing (#576), under the spelling LibreOffice matches,
    /// parameter included: the clipboards take it as an opaque name.
    pub const DRAWING: &str =
        r#"application/x-openoffice-drawing;windows_formatname="Drawing Format""#;
    /// An OLE object (#579): a compound file (`.bin`) that Word, PowerPoint,
    /// Excel and LibreOffice paste as an embedded object. Only Windows offers
    /// it, through OLE, together with [`EMF`]; see [`Representation::with_preview_stream`].
    pub const OLE_OBJECT: &str = "application/x-ole-storage";
    /// Enhanced metafile: the vector picture of an [`OLE_OBJECT`] on Windows.
    pub const EMF: &str = "image/emf";
    /// Plain text, UTF-8 (#564): a table copied as tab-separated text.
    pub const TEXT_PLAIN: &str = "text/plain;charset=utf-8";
    /// An HTML fragment (#564): a table that Excel and Word paste as a table.
    pub const TEXT_HTML: &str = "text/html";
}

/// One form of the offered content: its bytes under a MIME type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Representation {
    /// MIME type (see [`mime`]).
    pub mime: &'static str,
    /// The content; shared, it is never copied by the offer.
    pub bytes: Arc<[u8]>,
    /// For [`mime::OLE_OBJECT`] only: the name of the stream of its storage
    /// that receives the picture ([`mime::EMF`]). The crate knows nothing of
    /// the object, so the caller says it.
    pub preview_stream: Option<&'static str>,
}

impl Representation {
    /// A representation of `bytes` under `mime`.
    pub fn new(mime: &'static str, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self {
            mime,
            bytes: bytes.into(),
            preview_stream: None,
        }
    }

    /// Names the stream of an [`mime::OLE_OBJECT`] that holds its picture.
    #[must_use]
    pub fn with_preview_stream(mut self, name: &'static str) -> Self {
        self.preview_stream = Some(name);
        self
    }
}

/// What can prevent offering the content. The text is raw English,
/// like that of the other crates below: the interface puts it into a sentence.
#[derive(Debug, thiserror::Error)]
pub enum ClipboardError {
    /// No representation was given.
    #[error("no representation to offer")]
    Empty,
    /// This kind of display cannot receive the offer.
    #[error("the clipboard offer is not supported on this display ({0})")]
    Unsupported(&'static str),
    /// The system refused or failed the offer.
    #[error("could not offer the clipboard content: {0}")]
    Backend(String),
}

/// Offers `representations` as the current content of the system clipboard,
/// replacing the previous one.
///
/// `display` is the display of the window that received the copy gesture
/// (`eframe::Frame` is one): it chooses the mechanism, and its lifetime
/// guarantees that a Wayland pointer stays valid during the call.
///
/// `Ok` means "offer sent", not "offer accepted": under Wayland the
/// compositor may discard it without answering (see *Accepted limits*).
///
/// # Errors
///
/// [`ClipboardError::Empty`] without a representation; [`ClipboardError::Unsupported`]
/// for a display without a backend; [`ClipboardError::Backend`] if the system
/// refuses.
pub fn offer(
    display: &impl HasDisplayHandle,
    representations: &[Representation],
) -> Result<(), ClipboardError> {
    if representations.is_empty() {
        return Err(ClipboardError::Empty);
    }
    Offerer::capture(display)?.offer(representations)
}

/// What offers content to the system clipboard, captured **once** from a
/// display and usable afterwards without it, from any thread (the application
/// captures it at the root and offers from the pass of a detached window, which
/// has no window handle of its own, #475).
///
/// On Wayland it holds the shared worker of the display: drop it before the
/// display goes away. The other platforms hold nothing.
pub struct Offerer {
    kind: Kind,
}

enum Kind {
    #[cfg(all(unix, not(target_os = "macos")))]
    Wayland(smithay_clipboard::Clipboard),
    #[cfg(all(unix, not(target_os = "macos")))]
    X11,
    #[cfg(windows)]
    Windows,
    #[cfg(target_os = "macos")]
    AppKit,
    /// A display without a backend: the offer says so.
    Unsupported(&'static str),
}

impl Offerer {
    /// Captures what is needed from `display`.
    ///
    /// # Errors
    ///
    /// [`ClipboardError::Backend`] if the display handle is unavailable.
    pub fn capture(display: &impl HasDisplayHandle) -> Result<Self, ClipboardError> {
        let handle = display
            .display_handle()
            .map_err(|err| ClipboardError::Backend(err.to_string()))?;
        let kind = match handle.as_raw() {
            #[cfg(all(unix, not(target_os = "macos")))]
            RawDisplayHandle::Wayland(wayland) => Kind::Wayland(wayland::open(wayland.display)),
            #[cfg(all(unix, not(target_os = "macos")))]
            RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_) => Kind::X11,
            #[cfg(windows)]
            RawDisplayHandle::Windows(_) => Kind::Windows,
            #[cfg(target_os = "macos")]
            RawDisplayHandle::AppKit(_) => Kind::AppKit,
            other => Kind::Unsupported(display_name(&other)),
        };
        Ok(Self { kind })
    }

    /// Offers `representations` as the current content of the system
    /// clipboard, replacing the previous one. See [`offer`].
    ///
    /// # Errors
    ///
    /// As [`offer`].
    pub fn offer(&self, representations: &[Representation]) -> Result<(), ClipboardError> {
        if representations.is_empty() {
            return Err(ClipboardError::Empty);
        }
        match &self.kind {
            #[cfg(all(unix, not(target_os = "macos")))]
            Kind::Wayland(clipboard) => wayland::offer(clipboard, representations),
            #[cfg(all(unix, not(target_os = "macos")))]
            Kind::X11 => x11::offer(representations),
            #[cfg(windows)]
            Kind::Windows => windows::offer(representations),
            #[cfg(target_os = "macos")]
            Kind::AppKit => macos::offer(representations),
            Kind::Unsupported(name) => Err(ClipboardError::Unsupported(name)),
        }
    }
}

/// The name of a display, for [`ClipboardError::Unsupported`].
fn display_name(display: &RawDisplayHandle) -> &'static str {
    match display {
        RawDisplayHandle::Wayland(_) => "Wayland",
        RawDisplayHandle::Xlib(_) => "Xlib",
        RawDisplayHandle::Xcb(_) => "XCB",
        RawDisplayHandle::Windows(_) => "Windows",
        RawDisplayHandle::AppKit(_) => "AppKit",
        _ => "other",
    }
}

/// The Windows clipboard format name for a MIME type: the format
/// registered by applications is `PNG` (Office, browsers, GIMP); LibreOffice
/// names its drawing `Drawing Format`; the others keep their MIME type as
/// name, Inkscape's convention for SVG.
#[cfg(any(windows, test))]
fn windows_format_name(mime: &str) -> &str {
    match mime {
        mime::PNG => "PNG",
        mime::DRAWING => "Drawing Format",
        mime::TEXT_HTML => "HTML Format",
        other => other,
    }
}

/// The text of the Windows `HTML Format` clipboard format (#564): a header
/// of byte offsets, then the fragment between its two markers. Office reads
/// the table between `StartFragment` and `EndFragment`.
#[cfg(any(windows, test))]
fn cf_html(fragment: &str) -> Vec<u8> {
    const PREFIX: &str = "<html><body>\r\n<!--StartFragment-->";
    const SUFFIX: &str = "<!--EndFragment-->\r\n</body></html>";
    let header = |start_html: usize,
                  end_html: usize,
                  start_fragment: usize,
                  end_fragment: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
        )
    };
    // The header has a fixed length: the offsets are known before writing it.
    let header_len = header(0, 0, 0, 0).len();
    let start_fragment = header_len + PREFIX.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + SUFFIX.len();
    let mut out = header(header_len, end_html, start_fragment, end_fragment).into_bytes();
    out.extend_from_slice(PREFIX.as_bytes());
    out.extend_from_slice(fragment.as_bytes());
    out.extend_from_slice(SUFFIX.as_bytes());
    out
}

/// UTF-16 little-endian text ended by a NUL: `CF_UNICODETEXT`.
#[cfg(any(windows, test))]
fn utf16_nul(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The X11 targets under which a type is served: plain text also answers
/// `UTF8_STRING`, the name most applications ask for.
#[cfg(all(unix, not(target_os = "macos")))]
fn x11_target_names(mime: &str) -> Vec<&str> {
    match mime {
        mime::TEXT_PLAIN => vec![mime::TEXT_PLAIN, "UTF8_STRING"],
        other => vec![other],
    }
}

/// The macOS uniform type identifier (UTI) of a MIME type, `None` with no
/// known equivalent.
#[cfg(any(target_os = "macos", test))]
fn macos_uti(mime: &str) -> Option<&'static str> {
    match mime {
        mime::PNG => Some("public.png"),
        mime::SVG => Some("public.svg-image"),
        mime::PDF => Some("com.adobe.pdf"),
        mime::TEXT_PLAIN => Some("public.utf8-plain-text"),
        mime::TEXT_HTML => Some("public.html"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Without;
    impl HasDisplayHandle for Without {
        fn display_handle(
            &self,
        ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
            Err(raw_window_handle::HandleError::Unavailable)
        }
    }

    #[test]
    fn without_a_representation_the_offer_is_refused_before_any_display() {
        // Witness: even with a valid display, having nothing to offer is a
        // caller error, not an empty success.
        assert!(matches!(offer(&Without, &[]), Err(ClipboardError::Empty)));
    }

    #[test]
    fn an_unavailable_display_is_an_error_not_a_panic() {
        let one = [Representation::new(mime::PNG, vec![1, 2, 3])];
        assert!(matches!(
            offer(&Without, &one),
            Err(ClipboardError::Backend(_))
        ));
    }

    #[test]
    fn windows_formats_and_macos_utis_cover_the_three_types() {
        assert_eq!(windows_format_name(mime::PNG), "PNG");
        assert_eq!(windows_format_name(mime::SVG), "image/svg+xml");
        assert_eq!(windows_format_name(mime::PDF), "application/pdf");
        assert_eq!(windows_format_name(mime::DRAWING), "Drawing Format");
        assert_eq!(macos_uti(mime::PNG), Some("public.png"));
        assert_eq!(macos_uti(mime::SVG), Some("public.svg-image"));
        assert_eq!(macos_uti(mime::PDF), Some("com.adobe.pdf"));
        // An unknown type is not invented.
        assert_eq!(macos_uti("application/unknown"), None);
    }

    /// #564: a table is offered as text and as HTML on every platform.
    #[test]
    fn text_and_html_have_their_platform_names() {
        assert_eq!(windows_format_name(mime::TEXT_HTML), "HTML Format");
        assert_eq!(macos_uti(mime::TEXT_PLAIN), Some("public.utf8-plain-text"));
        assert_eq!(macos_uti(mime::TEXT_HTML), Some("public.html"));
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            assert_eq!(
                x11_target_names(mime::TEXT_PLAIN),
                [mime::TEXT_PLAIN, "UTF8_STRING"]
            );
            assert_eq!(x11_target_names(mime::TEXT_HTML), [mime::TEXT_HTML]);
        }
        assert_eq!(utf16_nul("a€"), [0x61, 0, 0xAC, 0x20, 0, 0]);
    }

    /// The offsets of the Windows HTML format point at the fragment.
    #[test]
    fn the_windows_html_header_points_at_the_fragment() {
        let bytes = cf_html("<table></table>");
        let text = String::from_utf8(bytes).unwrap();
        let read = |name: &str| -> usize {
            let at = text.find(name).unwrap() + name.len();
            text[at..at + 10].parse().unwrap()
        };
        assert_eq!(
            &text[read("StartFragment:")..read("EndFragment:")],
            "<table></table>"
        );
        assert_eq!(read("EndHTML:"), text.len());
        assert!(text[read("StartHTML:")..].starts_with("<html>"));
    }

    #[test]
    fn a_representation_shares_its_bytes() {
        let bytes: Arc<[u8]> = Arc::from(vec![9u8; 4]);
        let a = Representation::new(mime::SVG, bytes.clone());
        let b = a.clone();
        assert!(Arc::ptr_eq(&a.bytes, &b.bytes));
        assert_eq!(Arc::strong_count(&bytes), 3);
    }
}
