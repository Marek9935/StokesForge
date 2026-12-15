//! Offers an OLE object and its picture to the Windows clipboard, then ENDS
//! (#579, lot L4): the copy must outlive the process. Run under Wine next to
//! the container example of `stokesforge-ole`, which pastes it.
//!
//! `offer_object <object.bin> <picture.emf> [preview-stream]`: the compound file
//! of the object, the enhanced metafile, and the name of the stream that
//! receives the picture (default `Preview`). Exit status 0 when the offer was
//! accepted, 1 when the system refused it, 2 for a wrong call. Windows only.

#[cfg(not(windows))]
fn main() {
    eprintln!("offer_object: Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, RawDisplayHandle, WindowsDisplayHandle,
    };
    use stokesforge_clipboard::{mime, offer, Representation};

    struct Windows;
    impl HasDisplayHandle for Windows {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            let raw = RawDisplayHandle::Windows(WindowsDisplayHandle::new());
            // SAFETY: the Windows handle carries no pointer.
            Ok(unsafe { DisplayHandle::borrow_raw(raw) })
        }
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(object), Some(picture)) = (args.first(), args.get(1)) else {
        eprintln!("usage: offer_object <object.bin> <picture.emf> [preview-stream]");
        std::process::exit(2);
    };
    let read = |path: &String| {
        std::fs::read(path).unwrap_or_else(|error| {
            eprintln!("offer_object: {path}: {error}");
            std::process::exit(2);
        })
    };
    // The stream name must live for the whole program: the offer asks for 'static.
    let stream: &'static str = Box::leak(
        args.get(2)
            .cloned()
            .unwrap_or_else(|| "Preview".to_owned())
            .into_boxed_str(),
    );
    let representations = [
        Representation::new(mime::OLE_OBJECT, read(object)).with_preview_stream(stream),
        Representation::new(mime::EMF, read(picture)),
    ];
    match offer(&Windows, &representations) {
        Ok(()) => println!("offered"),
        Err(error) => {
            println!("refused: {error}");
            std::process::exit(1);
        }
    }
}
