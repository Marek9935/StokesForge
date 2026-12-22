//! The script runner child (#639, lot L1) against a **fake host**: the test
//! itself speaks the host's side of the protocol (`stokesforge_script::wire`)
//! and the real Python child answers.
//!
//! Needs an interpreter with numpy (see `common`); skipped without one.
//! Every wait is bounded: a watchdog kills the child, and the reads then fail.

use crate::common;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::time::{Duration, Instant};

use serde_json::json;
use stokesforge_extensions::frame::{read_message, write_message};
use stokesforge_extensions::launch::{self, Launcher};
use stokesforge_script::runtime;
use stokesforge_script::wire::{
    pack_bytes, split_done, ChildMessage, DoneText, HostMessage, Source, PROTOCOL,
};

use common::Watchdog;

/// How long the whole child may live in one test.
const LIFETIME: u64 = 60;

struct FakeHost {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    dog: Watchdog,
    generation: u64,
    log: PathBuf,
    dir: tempfile::TempDir,
}

/// What a finished run said.
struct Done {
    text: DoneText,
    interrupted: bool,
}

/// How the fake host answers one call.
type Answerer<'a> = &'a mut dyn FnMut(&str, &serde_json::Value, &[f64]) -> (HostMessage, Vec<f64>);

impl FakeHost {
    fn start(python: &Path) -> FakeHost {
        FakeHost::start_limited(python, LIFETIME)
    }

    /// A host whose child is killed after `seconds`: a test that waits on a
    /// mutant child fails fast.
    fn start_limited(python: &Path, seconds: u64) -> FakeHost {
        let dir = tempfile::tempdir().unwrap();
        let runner = runtime::install(&dir.path().join("runtime")).unwrap();
        let log = dir.path().join("runner.log");
        let launcher = Launcher::python_runner(python, runner.script());
        let channel = launch::start(&launcher, &log).unwrap();
        let dog = Watchdog::new(channel.child.id(), seconds);
        let mut host = FakeHost {
            child: channel.child,
            stdin: Some(channel.stdin),
            stdout: channel.stdout,
            dog,
            generation: 0,
            log,
            dir,
        };
        let (hello, _) = host.next();
        assert!(
            matches!(hello, ChildMessage::Hello { protocol } if protocol == PROTOCOL),
            "{hello:?}"
        );
        host.send(&HostMessage::Hello { protocol: PROTOCOL }, &[]);
        host
    }

    fn send(&mut self, message: &HostMessage, block: &[f64]) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        write_message(stdin, message, block).unwrap();
    }

    fn next(&mut self) -> (ChildMessage, Vec<f64>) {
        match read_message::<_, ChildMessage>(&mut self.stdout) {
            Ok(frame) => frame,
            Err(error) => {
                self.dog.assert_quiet("reading the child");
                let log = std::fs::read_to_string(&self.log).unwrap_or_default();
                panic!("the channel broke: {error}\nchild log:\n{log}");
            }
        }
    }

    /// Sends a run and returns its generation.
    fn start_run(&mut self, source: Source, path: Option<&Path>, bytes: &[u8]) -> u64 {
        self.generation += 1;
        let message = HostMessage::Run {
            generation: self.generation,
            source,
            path: path.map(|path| path.to_string_lossy().into_owned()),
            len: bytes.len(),
        };
        self.send(&message, &pack_bytes(bytes));
        self.generation
    }

    /// Reads until `done`, answering calls with `answer`.
    fn finish(&mut self, answer: Answerer<'_>) -> Done {
        loop {
            match self.next() {
                (ChildMessage::Started { .. }, _) => {}
                (ChildMessage::Call { id, op, args, .. }, block) => {
                    let (mut reply, values) = answer(&op, &args, &block);
                    if let HostMessage::Reply { id: slot, len, .. } = &mut reply {
                        *slot = id;
                        *len = values.len();
                    }
                    self.send(&reply, &values);
                }
                (
                    ChildMessage::Done {
                        stdout_len,
                        stderr_len,
                        has_error,
                        error_len,
                        interrupted,
                        ..
                    },
                    block,
                ) => {
                    return Done {
                        text: split_done(&block, stdout_len, stderr_len, has_error, error_len),
                        interrupted,
                    }
                }
                (other, _) => panic!("unexpected message {other:?}"),
            }
        }
    }

    /// Runs text with no call answered (a call would be a test bug).
    fn run(&mut self, text: &str) -> Done {
        self.start_run(Source::Text, None, text.as_bytes());
        self.finish(&mut |op, _, _| panic!("unexpected call {op}"))
    }

    fn run_with(&mut self, text: &str, answer: Answerer<'_>) -> Done {
        self.start_run(Source::Text, None, text.as_bytes());
        self.finish(answer)
    }
}

fn ok_reply(result: serde_json::Value) -> HostMessage {
    HostMessage::Reply {
        id: 0,
        ok: true,
        result: Some(result),
        kind: None,
        message: None,
        warnings: Vec::new(),
        len: 0,
        more: false,
    }
}

fn refusal(kind: &str, message: &str) -> HostMessage {
    HostMessage::Reply {
        id: 0,
        ok: false,
        result: None,
        kind: Some(kind.to_owned()),
        message: Some(message.to_owned()),
        warnings: Vec::new(),
        len: 0,
        more: false,
    }
}

#[test]
fn the_console_keeps_its_namespace_from_one_run_to_the_next() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let first = host.run("x = 1");
    assert!(first.text.error.is_none(), "{:?}", first.text.error);
    let second = host.run("print(x)");
    assert!(second.text.error.is_none(), "{:?}", second.text.error);
    assert_eq!(second.text.stdout, "1\n");
}

#[test]
fn output_is_captured_per_run_and_split_between_the_two_streams() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let done = host.run(
        "import sys, os\nprint('out é')\nsys.stderr.write('err\\n')\nos.write(1, b'raw to the log\\n')",
    );
    assert_eq!(done.text.stdout, "out é\n");
    assert_eq!(done.text.stderr, "err\n");
    // The next run starts from empty buffers, and the channel is intact.
    let next = host.run("print('again')");
    assert_eq!(next.text.stdout, "again\n");
    assert_eq!(next.text.stderr, "");
    let log = std::fs::read_to_string(&host.log).unwrap();
    assert!(log.contains("raw to the log"), "{log}");
}

#[test]
fn a_clean_exit_is_a_success_and_any_other_exit_is_an_error() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    for clean in [
        "exit(0)",
        "exit()",
        "import sys; sys.exit(None)",
        "raise SystemExit(0)",
    ] {
        let done = host.run(clean);
        assert!(done.text.error.is_none(), "{clean}: {:?}", done.text.error);
    }
    for failing in [
        "exit(2)",
        "import sys; sys.exit('bye')",
        "raise SystemExit(1)",
    ] {
        let done = host.run(failing);
        let error = done
            .text
            .error
            .unwrap_or_else(|| panic!("{failing} is an error"));
        assert!(error.contains("SystemExit"), "{failing}: {error}");
    }
}

#[test]
fn an_exception_comes_back_with_the_scripts_own_traceback() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let done = host.run("def f():\n    return 1 / 0\nf()");
    let error = done.text.error.unwrap();
    assert!(error.contains("ZeroDivisionError"), "{error}");
    assert!(error.contains("line 2, in f"), "{error}");
    assert!(
        !error.contains("_runner.py"),
        "the runner's own frame leaks into the traceback: {error}"
    );
    let syntax = host.run("def (:").unwrap_error();
    assert!(syntax.contains("SyntaxError"), "{syntax}");
}

trait UnwrapError {
    fn unwrap_error(self) -> String;
}

impl UnwrapError for Done {
    fn unwrap_error(self) -> String {
        self.text.error.expect("the run must fail")
    }
}

/// Witness of the interruption: a loop that never calls `pyst` is stopped by
/// the runner's own half, within two seconds.
#[test]
fn a_pure_python_loop_is_interrupted_within_two_seconds() {
    let python = python_or_skip!();
    let mut host = FakeHost::start_limited(&python, 20);
    let generation = host.start_run(Source::Text, None, b"while True:\n    pass");
    let (started, _) = host.next();
    assert!(
        matches!(started, ChildMessage::Started { .. }),
        "{started:?}"
    );
    let asked = Instant::now();
    host.send(&HostMessage::Interrupt { generation }, &[]);
    let done = host.finish(&mut |op, _, _| panic!("unexpected call {op}"));
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "{:?}",
        asked.elapsed()
    );
    assert!(done.interrupted);
    assert!(done.text.error.unwrap().contains("KeyboardInterrupt"));
    // The process is still the same and still serves.
    assert_eq!(host.run("print(1 + 1)").text.stdout, "2\n");
}

/// Witness of the generation: a Stop for the run that ended never hits the
/// next one.
#[test]
fn a_stop_after_the_end_does_not_hit_the_next_run() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let first = host.start_run(Source::Text, None, b"x = 1");
    host.finish(&mut |op, _, _| panic!("unexpected call {op}"));
    // The next run is slow enough for the stale stop to arrive inside it.
    host.start_run(
        Source::Text,
        None,
        b"import time\nfor _ in range(30):\n    time.sleep(0.01)\nprint('survived')",
    );
    let (started, _) = host.next();
    assert!(
        matches!(started, ChildMessage::Started { .. }),
        "{started:?}"
    );
    host.send(&HostMessage::Interrupt { generation: first }, &[]);
    let done = host.finish(&mut |op, _, _| panic!("unexpected call {op}"));
    assert!(!done.interrupted);
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert_eq!(done.text.stdout, "survived\n");
}

#[test]
fn a_stop_while_nothing_runs_is_ignored() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    host.send(&HostMessage::Interrupt { generation: 1 }, &[]);
    host.send(&HostMessage::Interrupt { generation: 0 }, &[]);
    let done = host.run("print('fine')");
    assert!(!done.interrupted);
    assert_eq!(done.text.stdout, "fine\n");
}

#[test]
fn a_call_goes_to_the_host_and_its_answer_comes_back() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let mut seen = Vec::new();
    let done = host.run_with(
        "import pyst\nh = pyst.root()\nprint(h)\ntry:\n    pyst.resolve('nope')\nexcept pyst.UnknownPathError as e:\n    print('refused:', e)",
        &mut |op, args, _| {
            seen.push((op.to_owned(), args.clone()));
            match op {
                "root" => (ok_reply(json!({"id": 7, "epoch": 3})), Vec::new()),
                _ => (refusal("unknown_path", "no such path"), Vec::new()),
            }
        },
    );
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert_eq!(done.text.stdout, "Handle(node 7)\nrefused: no such path\n");
    assert_eq!(seen[0].0, "root");
    assert_eq!(seen[1], ("resolve".to_owned(), json!({"path": "nope"})));
}

#[test]
fn a_column_comes_back_bit_identical_and_read_only() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let values = vec![1.5, f64::NAN, -0.0, f64::INFINITY, f64::MIN_POSITIVE];
    let sent = values.clone();
    let done = host.run_with(
        "import pyst, numpy as np\na = pyst.column(pyst.resolve('c'))\nprint(a.dtype, a.shape, a.flags.writeable)\nprint(np.signbit(a[2]), np.isnan(a[1]), a[3])\ntry:\n    a[0] = 1\nexcept ValueError:\n    print('read-only')",
        &mut |op, _, _| match op {
            "resolve" => (ok_reply(json!({"id": 1, "epoch": 1})), Vec::new()),
            _ => (ok_reply(json!({"version": 4})), sent.clone()),
        },
    );
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert_eq!(
        done.text.stdout,
        "float64 (5,) False\nTrue True inf\nread-only\n"
    );
}

#[test]
fn a_call_from_another_thread_is_refused() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let done = host.run(
        "import pyst, threading\nout = []\ndef work():\n    try:\n        pyst.root()\n    except RuntimeError as e:\n        out.append(str(e))\nt = threading.Thread(target=work)\nt.start()\nt.join()\nprint(out)",
    );
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert!(
        done.text
            .stdout
            .contains("the pyst surface can only be used from the StokesForge script thread"),
        "{}",
        done.text.stdout
    );
}

#[test]
fn a_file_runs_like_python_file_py_in_a_fresh_namespace() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    host.run("console_var = 5");
    let scripts = host.dir.path().join("scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("helper.py"), "VALUE = 41\n").unwrap();
    // A byte order mark, CRLF line ends and an encoding declaration.
    let mut source =
        b"\xef\xbb\xbf# -*- coding: utf-8 -*-\r\nimport sys, os\r\nimport helper\r\n".to_vec();
    source.extend_from_slice(
        "print(__name__, os.path.basename(__file__), len(sys.argv), helper.VALUE + 1, 'é')\r\ntry:\r\n    console_var\r\nexcept NameError:\r\n    print('fresh namespace')\r\n".as_bytes(),
    );
    let path = scripts.join("main.py");
    std::fs::write(&path, &source).unwrap();
    host.start_run(Source::File, Some(&path), &source);
    let done = host.finish(&mut |op, _, _| panic!("unexpected call {op}"));
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert_eq!(
        done.text.stdout,
        "__main__ main.py 1 42 é\nfresh namespace\n"
    );
    // Nothing is left behind: no bytecode next to the file, the console's
    // variable is intact, the helper is forgotten, `sys.path` is back.
    assert!(!scripts.join("__pycache__").exists());
    let after = host.run(
        "import sys\nprint(console_var, 'helper' in sys.modules, any(p.endswith('scripts') for p in sys.path))",
    );
    assert_eq!(after.text.stdout, "5 False False\n");
}

#[test]
fn a_file_that_raises_reports_its_traceback_and_still_restores_the_environment() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let path = host.dir.path().join("boom.py");
    let source = b"import sys\nraise ValueError('boom')\n";
    std::fs::write(&path, source).unwrap();
    host.start_run(Source::File, Some(&path), source);
    let done = host.finish(&mut |op, _, _| panic!("unexpected call {op}"));
    let error = done.text.error.unwrap();
    assert!(error.contains("ValueError: boom"), "{error}");
    assert!(error.contains("boom.py"), "{error}");
    let after = host.run("import sys\nprint(sys.argv[:1] != [], sys.modules['__main__'].__name__)");
    assert!(after.text.error.is_none(), "{:?}", after.text.error);
}

#[test]
fn the_runner_ends_when_the_host_goes_away() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    // A run is in progress and loops: only the reader thread can end the process.
    host.start_run(Source::Text, None, b"while True:\n    pass");
    let (started, _) = host.next();
    assert!(matches!(started, ChildMessage::Started { .. }));
    host.stdin = None;
    let status = host.child.wait().unwrap();
    host.dog
        .assert_quiet("the child must leave when its input closes");
    assert_eq!(status.code(), Some(0), "{status:?}");
}

#[test]
fn a_host_of_another_protocol_is_refused() {
    let python = python_or_skip!();
    let dir = tempfile::tempdir().unwrap();
    let runner = runtime::install(dir.path()).unwrap();
    let log = dir.path().join("log");
    let channel = launch::start(&Launcher::python_runner(&python, runner.script()), &log).unwrap();
    let mut child = channel.child;
    let mut stdin = channel.stdin;
    let mut stdout = channel.stdout;
    let _dog = Watchdog::new(child.id(), LIFETIME);
    let (hello, _) = read_message::<_, ChildMessage>(&mut stdout).unwrap();
    assert!(matches!(hello, ChildMessage::Hello { .. }));
    write_message(
        &mut stdin,
        &HostMessage::Hello {
            protocol: PROTOCOL + 1,
        },
        &[],
    )
    .unwrap();
    let (error, _) = read_message::<_, ChildMessage>(&mut stdout).unwrap();
    assert!(
        matches!(&error, ChildMessage::Error { kind, .. } if kind == "protocol_mismatch"),
        "{error:?}"
    );
    assert!(!child.wait().unwrap().success());
}

#[test]
fn an_extension_cannot_import_pyst() {
    // The runner's folder and the extension's folder are different, and only
    // the first holds `pyst`.
    let python = python_or_skip!();
    let dir = tempfile::tempdir().unwrap();
    let extension = stokesforge_extensions::python::install(dir.path()).unwrap();
    let package_parent = extension.script().parent().unwrap().parent().unwrap();
    let output = std::process::Command::new(&python)
        .args([
            "-I",
            "-B",
            "-c",
            "import sys; sys.path.insert(0, sys.argv[1]); import pyst",
        ])
        .arg(package_parent)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("No module named 'pyst'"));
}

/// A refusal of kind `type` is a `TypeError`, like the PyO3 extraction of a wrong
/// argument type was (#639, parity). Witness: drop the mapping in `_client.py`.
#[test]
fn a_refusal_of_kind_type_is_a_type_error() {
    let python = python_or_skip!();
    let mut host = FakeHost::start(&python);
    let done = host.run_with(
        "import pyst\ntry:\n    pyst.root()\nexcept TypeError as e:\n    print('type error:', e)",
        &mut |_, _, _| (refusal("type", "argument 'x': wrong"), Vec::new()),
    );
    assert!(done.text.error.is_none(), "{:?}", done.text.error);
    assert_eq!(done.text.stdout, "type error: argument 'x': wrong\n");
}
