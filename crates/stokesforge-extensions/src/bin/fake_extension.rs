//! Fake extension process used by the tests (`CARGO_BIN_EXE_stokesforge-fake-extension`).
//!
//! `stokesforge-fake-extension <mode>`; the mode is the first argument:
//!
//! - `echo`: serves the tools below.
//! - `crash`: handshake, then exits hard on the first run.
//! - `hang`: handshake, then never reads again (the pipe fills up).
//! - `wrong-version`: announces protocol + 1 and waits.
//! - `oversized`: handshake, then writes a frame header over the cap.
//! - `describe <json>`: serves the tools below and announces the second
//!   argument as the panel of its hello (a broken one stays alive).
//!
//! Tools: `echo` (outputs = the columns, notes = the settings), `double`,
//! `sleep` (settings `{"ms": n}`), `print` (writes to stdout, fd 1 and
//! stderr), `fail`, `spin` (never returns), `panic`, `pid`, `replace` (output `y2`
//! = the first column doubled, replacing the input `y`; `rescale` when the
//! setting `rescale` is true).

use std::io::Write;
use std::time::Duration;

use stokesforge_extensions::child::{
    hard_exit, serve, serve_described, take_channel, Reply, RunRequest, ToolFailure,
};
use stokesforge_extensions::handshake::PROTOCOL;
use stokesforge_extensions::message::ChildMessage;

const TOOLS: [&str; 9] = [
    "echo", "double", "sleep", "print", "fail", "spin", "panic", "pid", "replace",
];

fn tools() -> Vec<String> {
    TOOLS.iter().map(|t| t.to_string()).collect()
}

#[cfg(unix)]
fn write_fd1(text: &str) {
    extern "C" {
        fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
    }
    // SAFETY: the buffer is valid for `len` bytes during the call.
    unsafe {
        write(1, text.as_ptr().cast(), text.len());
    }
}
#[cfg(not(unix))]
fn write_fd1(text: &str) {
    print!("{text}");
}

fn handle(request: RunRequest) -> Result<Reply, ToolFailure> {
    match request.tool.as_str() {
        "echo" => Ok(Reply {
            outputs: request
                .columns
                .iter()
                .enumerate()
                .map(|(i, c)| (format!("out{i}"), c.as_ref().clone()))
                .collect(),
            notes: request.settings.as_object().cloned(),
            ..Reply::default()
        }),
        "double" => Ok(Reply {
            outputs: request
                .columns
                .iter()
                .enumerate()
                .map(|(i, c)| (format!("out{i}"), c.iter().map(|v| v * 2.0).collect()))
                .collect(),
            ..Reply::default()
        }),
        "replace" => Ok(Reply {
            outputs: vec![(
                "y2".into(),
                request
                    .columns
                    .first()
                    .map(|c| c.iter().map(|v| v * 2.0).collect())
                    .unwrap_or_default(),
            )],
            replaces: vec![("y2".into(), "y".into())],
            rescale: request.settings["rescale"].as_bool().unwrap_or(false),
            ..Reply::default()
        }),
        "sleep" => {
            let ms = request.settings["ms"].as_u64().unwrap_or(0);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(Reply::default())
        }
        "print" => {
            println!("stdout-line-from-println");
            let _ = std::io::stdout().flush();
            write_fd1("stdout-text-from-fd1\n");
            eprintln!("stderr-line");
            Ok(Reply {
                outputs: vec![("ok".into(), vec![1.0])],
                ..Reply::default()
            })
        }
        "fail" => Err(ToolFailure {
            kind: "tool_error".into(),
            message: "failed on purpose".into(),
        }),
        "spin" => {
            eprintln!("spinning");
            loop {
                std::hint::spin_loop();
            }
        }
        "panic" => panic!("panic on purpose"),
        "pid" => Ok(Reply {
            outputs: vec![("pid".into(), vec![std::process::id() as f64])],
            ..Reply::default()
        }),
        other => Err(ToolFailure {
            kind: "unknown_tool".into(),
            message: format!("no tool {other}"),
        }),
    }
}

fn raw_hello(protocol: u32) -> Vec<u8> {
    let message = ChildMessage::Hello {
        protocol,
        tools: Some(tools()),
        ui: None,
    };
    let mut out = Vec::new();
    let _ = stokesforge_extensions::frame::write_message(&mut out, &message, &[]);
    out
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "echo".into());
    let Ok(channel) = take_channel() else {
        hard_exit(70)
    };
    match mode.as_str() {
        "echo" => {
            if serve(channel, tools(), handle).is_err() {
                hard_exit(1);
            }
        }
        "describe" => {
            let ui = std::env::args()
                .nth(2)
                .and_then(|text| serde_json::from_str(&text).ok());
            if serve_described(channel, tools(), ui, handle).is_err() {
                hard_exit(1);
            }
        }
        "crash" => {
            let _ = serve(channel, tools(), |_| hard_exit(3));
        }
        "hang" => {
            let mut output = channel.output;
            let _ = output.write_all(&raw_hello(PROTOCOL));
            std::thread::sleep(Duration::from_secs(3600));
        }
        "wrong-version" => {
            let mut output = channel.output;
            let _ = output.write_all(&raw_hello(PROTOCOL + 1));
            std::thread::sleep(Duration::from_secs(3600));
        }
        "oversized" => {
            let mut output = channel.output;
            let _ = output.write_all(&raw_hello(PROTOCOL));
            let mut prefix = Vec::new();
            prefix.extend_from_slice(&u32::MAX.to_le_bytes());
            prefix.extend_from_slice(&0u32.to_le_bytes());
            let _ = output.write_all(&prefix);
            std::thread::sleep(Duration::from_secs(3600));
        }
        _ => hard_exit(64),
    }
}
