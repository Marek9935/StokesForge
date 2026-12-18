//! The Rust half of the extension process (the child).
//!
//! The fake child of the tests (`stokesforge-fake-extension`) is its only user
//! since the extension child became pure Python (#638); the handler of [`serve`]
//! is what a child supplies.
//! It uses no Python and starts no session or actor.
//!
//! # Order of start (matters)
//!
//! 1. [`take_channel`], as the very first thing, on the main thread, **before
//!    any other thread or library can print**: the channel (stdin, stdout) is
//!    copied to private descriptors that are not inherited by grandchildren,
//!    stdin is pointed at the null device and stdout at stderr (the log file).
//!    From then on a `print`, a C library `printf` or an `os.write(1, ...)` of
//!    the extension lands in the log and cannot corrupt a frame.
//! 2. [`serve`] runs the handshake and the frame loop.
//!
//! # Stdin watcher
//!
//! A thread of [`serve`] owns the channel input and reads the frames. When the
//! host goes away (the pipe closes) it ends the process with [`hard_exit`] right
//! away: the main thread may be inside a tool that never returns (a `while
//! True: pass` holding the Python lock), and a graceful exit would wait for it.
//! The hard exit is `_exit` (Unix) or `TerminateProcess` (Windows): no
//! destructor, no interpreter shutdown.
//!
//! Processes the extension starts itself may outlive it: this is documented,
//! not prevented.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use crate::frame::{read_message, write_message, FrameError};
use crate::handshake::{check_protocol, PROTOCOL};
use crate::message::{ChildMessage, HostMessage, OutputHeader, Purpose};

/// The private copy of the protocol pipes.
#[derive(Debug)]
pub struct Channel {
    /// Frames from the host.
    pub input: File,
    /// Frames to the host.
    pub output: File,
}

/// Ends the process immediately, running no destructor and waiting for no
/// thread.
pub fn hard_exit(code: i32) -> ! {
    sys::hard_exit(code)
}

/// Moves the channel away from the standard descriptors (see the module
/// documentation). Call it once, first.
pub fn take_channel() -> std::io::Result<Channel> {
    sys::take_channel()
}

#[cfg(unix)]
mod sys {
    use super::Channel;
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd};

    extern "C" {
        fn dup2(old: i32, new: i32) -> i32;
        fn _exit(code: i32) -> !;
    }

    pub fn hard_exit(code: i32) -> ! {
        // SAFETY: `_exit` takes no pointer and never returns.
        unsafe { _exit(code) }
    }

    pub fn take_channel() -> io::Result<Channel> {
        // `try_clone_to_owned` duplicates with close-on-exec: a grandchild does
        // not inherit the channel.
        let input = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let output = File::from(io::stdout().as_fd().try_clone_to_owned()?);
        let null = File::open("/dev/null")?;
        // SAFETY: `dup2` on descriptors that are open (`null`, fd 2) and on the
        // standard descriptors 0 and 1, which it is meant to replace.
        unsafe {
            if dup2(null.as_raw_fd(), 0) < 0 || dup2(2, 1) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Channel { input, output })
    }
}

#[cfg(windows)]
mod sys {
    use super::Channel;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::io::{AsHandle, IntoRawHandle};

    type Handle = *mut c_void;
    const STD_INPUT_HANDLE: u32 = 0u32.wrapping_sub(10);
    const STD_OUTPUT_HANDLE: u32 = 0u32.wrapping_sub(11);
    const STD_ERROR_HANDLE: u32 = 0u32.wrapping_sub(12);
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(std_handle: u32) -> Handle;
        fn SetStdHandle(std_handle: u32, handle: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn TerminateProcess(process: Handle, exit_code: u32) -> i32;
    }
    extern "C" {
        fn _dup2(from: i32, to: i32) -> i32;
    }

    pub fn hard_exit(code: i32) -> ! {
        // SAFETY: terminates the current process; the pseudo-handle needs no close.
        unsafe {
            TerminateProcess(GetCurrentProcess(), code as u32);
        }
        loop {
            std::thread::park();
        }
    }

    // Written from the documentation, to be proved on a real Windows (lot 2b).
    pub fn take_channel() -> io::Result<Channel> {
        // Non-inheritable duplicates (that is what `try_clone_to_owned` makes).
        let input = File::from(io::stdin().as_handle().try_clone_to_owned()?);
        let output = File::from(io::stdout().as_handle().try_clone_to_owned()?);
        let nul = File::options().read(true).write(true).open("NUL")?;
        // SAFETY: Win32 and CRT calls on handles this function owns or on the
        // process standard handles; `nul` is leaked on purpose (it becomes stdin).
        unsafe {
            let old_in = GetStdHandle(STD_INPUT_HANDLE);
            if SetStdHandle(STD_INPUT_HANDLE, nul.into_raw_handle() as Handle) == 0 {
                return Err(io::Error::last_os_error());
            }
            if !old_in.is_null() && old_in != INVALID_HANDLE_VALUE {
                CloseHandle(old_in);
            }
            let err = GetStdHandle(STD_ERROR_HANDLE);
            if SetStdHandle(STD_OUTPUT_HANDLE, err) == 0 {
                return Err(io::Error::last_os_error());
            }
            // The C runtime keeps its own table: the descriptor 1 follows too.
            // (This also closes the original stdout handle.)
            _dup2(2, 1);
        }
        Ok(Channel { input, output })
    }
}

/// The extension cannot start (its file does not import, Python is missing):
/// tells the host with an `error` without request, then ends the process. Call
/// it **instead of** [`serve`], before the handshake.
pub fn fail_startup(channel: Channel, kind: &str, message: &str) -> ! {
    let mut output = channel.output;
    let _ = send(
        &mut output,
        &ChildMessage::Error {
            request_id: None,
            kind: kind.to_owned(),
            message: message.to_owned(),
        },
        &[],
    );
    hard_exit(1)
}

/// A run requested by the host.
#[derive(Debug)]
pub struct RunRequest {
    /// Request identifier.
    pub request_id: u64,
    /// Tool to run.
    pub tool: String,
    /// Settings.
    pub settings: serde_json::Value,
    /// Column arguments in order (shared with the cache of the child).
    pub columns: Vec<Arc<Vec<f64>>>,
    /// Preview or commit.
    pub purpose: Purpose,
}

/// What a tool returns.
#[derive(Debug, Default)]
pub struct Reply {
    /// Named outputs, in order.
    pub outputs: Vec<(String, Vec<f64>)>,
    /// Settings recorded as notes.
    pub notes: Option<serde_json::Map<String, serde_json::Value>>,
    /// Output name to the `inputs` id of the declared UI it replaces.
    pub replaces: Vec<(String, String)>,
    /// Ask the host to rescale the axes.
    pub rescale: bool,
}

/// A tool failure, sent back as an `error` message (the process goes on).
#[derive(Debug)]
pub struct ToolFailure {
    /// Machine-readable kind.
    pub kind: String,
    /// Detail, such as a traceback.
    pub message: String,
}

/// Why [`serve`] stopped abnormally.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// The channel failed or the host spoke wrongly.
    #[error("{0}")]
    Frame(#[from] FrameError),
}

type Incoming = (HostMessage, Vec<f64>);

/// The stdin watcher: reads the host's frames and forwards them; ends the
/// process by [`hard_exit`] when the host goes away or sends garbage.
fn spawn_watcher(mut input: File) -> Receiver<Incoming> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || loop {
        match read_message::<_, HostMessage>(&mut input) {
            Ok((message, block)) => {
                let last = matches!(message, HostMessage::Shutdown);
                if tx.send((message, block)).is_err() || last {
                    return;
                }
            }
            Err(FrameError::Eof) | Err(FrameError::Io(_)) => hard_exit(0),
            Err(_) => hard_exit(2),
        }
    });
    rx
}

fn send(out: &mut File, message: &ChildMessage, block: &[f64]) -> Result<(), FrameError> {
    write_message(out, message, block)?;
    out.flush()?;
    Ok(())
}

/// Like [`serve_described`], for an extension that declares no panel.
pub fn serve<H>(channel: Channel, tools: Vec<String>, handler: H) -> Result<(), ServeError>
where
    H: FnMut(RunRequest) -> Result<Reply, ToolFailure>,
{
    serve_described(channel, tools, None, handler)
}

/// Handshake, then the frame loop, until `shutdown`. `tools` and `ui` (the
/// description of the panel, plain JSON the host validates) are announced in
/// the child's `hello`. `handler` runs one tool at a time, on this thread; a
/// panic of the handler becomes an `error` of kind `panic`.
pub fn serve_described<H>(
    channel: Channel,
    tools: Vec<String>,
    ui: Option<serde_json::Value>,
    mut handler: H,
) -> Result<(), ServeError>
where
    H: FnMut(RunRequest) -> Result<Reply, ToolFailure>,
{
    let Channel { input, mut output } = channel;
    let incoming = spawn_watcher(input);
    send(
        &mut output,
        &ChildMessage::Hello {
            protocol: PROTOCOL,
            tools: Some(tools),
            ui,
        },
        &[],
    )?;
    match incoming.recv() {
        Ok((HostMessage::Hello { protocol }, _)) => {
            if let Err(err) = check_protocol(protocol) {
                let _ = send(
                    &mut output,
                    &ChildMessage::Error {
                        request_id: None,
                        kind: "protocol_mismatch".into(),
                        message: err.to_string(),
                    },
                    &[],
                );
                return Err(err.into());
            }
        }
        Ok((other, _)) => {
            return Err(FrameError::Malformed(format!("expected hello, got {other:?}")).into())
        }
        Err(_) => return Ok(()),
    }
    let mut columns: HashMap<u32, Arc<Vec<f64>>> = HashMap::new();
    while let Ok((message, block)) = incoming.recv() {
        match message {
            HostMessage::Hello { .. } => {
                return Err(FrameError::Malformed("second hello".into()).into())
            }
            HostMessage::Shutdown => return Ok(()),
            HostMessage::Columns { slot, .. } => {
                columns.insert(slot, Arc::new(block));
            }
            HostMessage::Run {
                request_id,
                tool,
                settings,
                slots,
                purpose,
            } => {
                let answer = run_one(
                    &mut handler,
                    &columns,
                    RunHeader {
                        request_id,
                        tool,
                        settings,
                        slots,
                        purpose,
                    },
                );
                match answer {
                    Ok((message, block)) => send(&mut output, &message, &block)?,
                    Err(failure) => send(
                        &mut output,
                        &ChildMessage::Error {
                            request_id: Some(request_id),
                            kind: failure.kind,
                            message: failure.message,
                        },
                        &[],
                    )?,
                }
            }
        }
    }
    Ok(())
}

struct RunHeader {
    request_id: u64,
    tool: String,
    settings: serde_json::Value,
    slots: Vec<u32>,
    purpose: Purpose,
}

fn run_one<H>(
    handler: &mut H,
    columns: &HashMap<u32, Arc<Vec<f64>>>,
    run: RunHeader,
) -> Result<(ChildMessage, Vec<f64>), ToolFailure>
where
    H: FnMut(RunRequest) -> Result<Reply, ToolFailure>,
{
    let mut args = Vec::with_capacity(run.slots.len());
    for slot in &run.slots {
        match columns.get(slot) {
            Some(values) => args.push(Arc::clone(values)),
            None => {
                return Err(ToolFailure {
                    kind: "unknown_slot".into(),
                    message: format!("slot {slot} was never received"),
                })
            }
        }
    }
    let request = RunRequest {
        request_id: run.request_id,
        tool: run.tool,
        settings: run.settings,
        columns: args,
        purpose: run.purpose,
    };
    let reply = match catch_unwind(AssertUnwindSafe(|| handler(request))) {
        Ok(result) => result?,
        Err(_) => {
            return Err(ToolFailure {
                kind: "panic".into(),
                message: "the tool panicked".into(),
            })
        }
    };
    let headers = reply
        .outputs
        .iter()
        .map(|(name, values)| OutputHeader {
            name: name.clone(),
            len: values.len(),
            replaces: reply
                .replaces
                .iter()
                .find(|(output, _)| output == name)
                .map(|(_, input)| input.clone()),
        })
        .collect();
    let block: Vec<f64> = reply.outputs.into_iter().flat_map(|(_, v)| v).collect();
    Ok((
        ChildMessage::Result {
            request_id: run.request_id,
            outputs: headers,
            notes: reply.notes,
            rescale: reply.rescale,
        },
        block,
    ))
}
