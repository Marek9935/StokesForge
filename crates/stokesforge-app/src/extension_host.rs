//! `stokesforge-app --extension-host <file>` (#616): the application as the
//! process of one extension.
//!
//! Nothing else of the application runs in this mode: no window, no session, no
//! actor, no preferences, no recovery scan. The process takes the protocol
//! channel away from the standard descriptors **first** (on the main thread,
//! before Python starts or anything can print), runs the extension file, and
//! serves the host's requests until it leaves. The exit is always a hard one
//! (`_exit` / `TerminateProcess`): no destructor, no interpreter shutdown.
//!
//! Without the `python` feature the process answers the handshake and replies
//! `unsupported` to every run: an application built without Python says so
//! instead of hanging.

use std::path::PathBuf;

use stokesforge_extensions::child::{fail_startup, hard_exit, take_channel, Channel};

/// Runs the mode until the host leaves; never returns. `file` is the argument
/// that followed the flag.
pub fn run(file: Option<PathBuf>) -> ! {
    // First thing, whatever else: see `stokesforge_extensions::child`.
    let channel = match take_channel() {
        Ok(channel) => channel,
        Err(err) => {
            eprintln!("cannot take the extension channel: {err}");
            hard_exit(70)
        }
    };
    let Some(file) = file else {
        fail_startup(
            channel,
            "usage",
            "--extension-host needs the path of the extension file",
        )
    };
    serve_file(channel, &file)
}

#[cfg(feature = "python")]
fn serve_file(channel: Channel, file: &std::path::Path) -> ! {
    use stokesforge_extensions::child::{serve_described, Reply, ToolFailure};
    use stokesforge_python::extension;

    let loaded = match extension::load(file) {
        Ok(loaded) => loaded,
        Err(failure) => {
            // The log file is stderr: the traceback belongs there.
            eprintln!("{}", failure.message);
            fail_startup(channel, &failure.kind, &failure.message)
        }
    };
    let ui = loaded
        .ui_json
        .and_then(|text| serde_json::from_str(&text).ok());
    let served = serve_described(channel, loaded.tools, ui, |request| {
        let settings = request.settings.to_string();
        match extension::run(&request.tool, &settings, &request.columns) {
            Ok(output) => Ok(Reply {
                outputs: output.outputs,
                notes: output
                    .notes_json
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .and_then(|value: serde_json::Value| match value {
                        serde_json::Value::Object(map) => Some(map),
                        _ => None,
                    }),
                replaces: output.replaces,
                rescale: output.rescale,
            }),
            Err(failure) => {
                eprintln!("{}", failure.message);
                Err(ToolFailure {
                    kind: failure.kind,
                    message: failure.message,
                })
            }
        }
    });
    hard_exit(i32::from(served.is_err()))
}

#[cfg(not(feature = "python"))]
fn serve_file(channel: Channel, _file: &std::path::Path) -> ! {
    use stokesforge_extensions::child::{serve, ToolFailure};

    let served = serve(channel, Vec::new(), |_| {
        Err(ToolFailure {
            kind: "unsupported".to_owned(),
            message: "this build of StokesForge has no Python: extensions are unavailable"
                .to_owned(),
        })
    });
    hard_exit(i32::from(served.is_err()))
}
