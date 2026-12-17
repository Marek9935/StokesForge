//! Windows: one registered clipboard format per representation.
//!
//! The Windows clipboard holds several formats of the same content; the
//! applications enumerate and take the richest one they understand.
//! `PNG` is the registered format that Office, browsers and GIMP read;
//! SVG and PDF keep their MIME type as name (Inkscape's convention
//! for SVG). Verified against the real clipboard by `tests/windows.rs` (#332, `--ignored`); also compiled by
//! `cargo check --target x86_64-pc-windows-gnu`.

use clipboard_win::{raw, Clipboard};

use crate::{windows_format_name, ClipboardError, Representation};

/// Replaces the clipboard with `representations`, one format each.
pub(crate) fn offer(representations: &[Representation]) -> Result<(), ClipboardError> {
    // An OLE object travels through OLE, with its picture, and nothing else:
    // the formats of the other representations cannot join an OLE offer.
    if let Some(object) = representations
        .iter()
        .find(|rep| rep.mime == crate::mime::OLE_OBJECT)
    {
        return crate::ole::offer(object, representations);
    }
    // The clipboard is briefly open in another process:
    // a few attempts before giving up.
    let _clipboard = Clipboard::new_attempts(10)
        .map_err(|err| ClipboardError::Backend(format!("could not open the clipboard: {err}")))?;
    raw::empty()
        .map_err(|err| ClipboardError::Backend(format!("could not empty the clipboard: {err}")))?;
    let mut offered = 0;
    let mut last_error = None;
    for rep in representations {
        let name = windows_format_name(rep.mime);
        // Text is `CF_UNICODETEXT`; HTML is `HTML Format` with its header (#564).
        let (format, bytes) = match rep.mime {
            crate::mime::TEXT_PLAIN => (
                std::num::NonZeroU32::new(13), // CF_UNICODETEXT
                crate::utf16_nul(&String::from_utf8_lossy(&rep.bytes)),
            ),
            crate::mime::TEXT_HTML => (
                raw::register_format(name),
                crate::cf_html(&String::from_utf8_lossy(&rep.bytes)),
            ),
            _ => (raw::register_format(name), rep.bytes.to_vec()),
        };
        let Some(format) = format else {
            last_error = Some(format!("could not register the {name} format"));
            continue;
        };
        match raw::set_without_clear(format.get(), &bytes) {
            Ok(()) => offered += 1,
            Err(err) => last_error = Some(format!("could not set {name}: {err}")),
        }
    }
    if offered > 0 {
        Ok(())
    } else {
        Err(ClipboardError::Backend(
            last_error.unwrap_or_else(|| "nothing was offered".to_owned()),
        ))
    }
}
