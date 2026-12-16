//! The OnlyOffice bridge (#611) over a real loopback socket, against a fake application.

use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use stokesforge_ole::bridge::Bridge;
use stokesforge_ole::link::{AppProcess, Link};
use stokesforge_ole::png_data::base64_encode;
use stokesforge_persistence::graph_payload;

const FIGURE: &[u8] =
    include_bytes!("../../stokesforge-persistence/tests/witnesses/graph-payload-v1/figure.png");
const NOT_EXITED: i32 = i32::MIN;

struct Process(Arc<AtomicI32>);
impl AppProcess for Process {
    fn id(&self) -> u32 {
        1
    }
    fn exit_code(&mut self) -> io::Result<Option<i32>> {
        let code = self.0.load(Ordering::SeqCst);
        Ok((code != NOT_EXITED).then_some(code))
    }
}

/// The application side of the session the bridge started.
struct App {
    dir: PathBuf,
    exit: Arc<AtomicI32>,
}

impl App {
    fn update(&self, n: u64, envelope: &[u8], png: &[u8]) {
        let tmp = self.dir.join(format!("update-{n}.tmp"));
        fs::create_dir(&tmp).unwrap();
        fs::write(tmp.join("object.bin"), envelope).unwrap();
        fs::write(tmp.join("preview.svg"), b"<svg/>").unwrap();
        fs::write(tmp.join("preview.png"), png).unwrap();
        fs::write(tmp.join("size.txt"), b"300 200\n").unwrap();
        fs::rename(&tmp, self.dir.join(format!("update-{n}"))).unwrap();
        fs::write(self.dir.join("update.txt"), n.to_string()).unwrap();
    }
}

struct Fixture {
    port: u16,
    apps: mpsc::Receiver<App>,
    _base: tempfile::TempDir,
}

fn start() -> Fixture {
    let base = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, apps) = mpsc::channel();
    let base_path = base.path().to_path_buf();
    let tx = Mutex::new(tx);
    let bridge = Arc::new(Bridge::new(
        port,
        Box::new(move |envelope| {
            let exit = Arc::new(AtomicI32::new(NOT_EXITED));
            let process_exit = exit.clone();
            let link = Link::launch_in(&base_path, envelope, |_| {
                Ok(Box::new(Process(process_exit)))
            })?;
            tx.lock()
                .unwrap()
                .send(App {
                    dir: link.dir().to_path_buf(),
                    exit,
                })
                .unwrap();
            Ok(link)
        }),
    ));
    std::thread::spawn(move || bridge.serve(&listener, Duration::from_secs(3600)));
    Fixture {
        port,
        apps,
        _base: base,
    }
}

/// `(status, headers, body)` of one request with the origin of a plugin page.
fn ask(
    port: u16,
    method: &str,
    path: &str,
    body: &[u8],
    origin: Option<&str>,
    host: Option<&str>,
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let host = host.map_or(format!("127.0.0.1:{port}"), str::to_owned);
    let origin = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let code = head.split(' ').nth(1).unwrap().parse().unwrap();
    (code, head, raw[split..].to_vec())
}

fn plugin(port: u16, method: &str, path: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
    ask(port, method, path, body, Some("file://"), None)
}

fn envelope() -> Vec<u8> {
    graph_payload::extract(FIGURE).unwrap().unwrap()
}

#[test]
fn only_a_plugin_page_on_the_loopback_is_served() {
    let f = start();
    assert_eq!(plugin(f.port, "GET", "/ping", b"").0, 200);
    assert_eq!(ask(f.port, "GET", "/ping", b"", Some("null"), None).0, 200);
    assert_eq!(ask(f.port, "GET", "/ping", b"", None, None).0, 403);
    assert_eq!(
        ask(
            f.port,
            "GET",
            "/ping",
            b"",
            Some("https://evil.example"),
            None
        )
        .0,
        403
    );
    assert_eq!(
        ask(
            f.port,
            "GET",
            "/ping",
            b"",
            Some("file://"),
            Some("evil.example")
        )
        .0,
        403
    );
    assert_eq!(plugin(f.port, "GET", "/nothing", b"").0, 404);
    let (code, head, _) = plugin(f.port, "OPTIONS", "/edit", b"");
    assert_eq!(code, 204);
    assert!(head.contains("Access-Control-Allow-Origin: file://"));
}

#[test]
fn an_envelope_starts_a_session_and_its_update_comes_back_as_a_png_with_data() {
    let f = start();
    let sent = base64_encode(&envelope());
    let (code, _, body) = plugin(f.port, "POST", "/edit", sent.as_bytes());
    assert_eq!(code, 200);
    assert_eq!(body, b"{\"id\":1}");
    let app = f.apps.recv().unwrap();
    assert_eq!(fs::read(app.dir.join("object.bin")).unwrap(), envelope());
    let changed = b"SFGP\x01\x00\x00\x00 changed".to_vec();
    app.update(1, &changed, FIGURE);
    let (code, head, png) = plugin(f.port, "GET", "/update?id=1", b"");
    assert_eq!(code, 200);
    assert!(head.contains("X-Update: 1"));
    assert_eq!(graph_payload::extract(&png).unwrap(), Some(changed));
    assert_eq!(
        fs::read_to_string(app.dir.join("done.txt")).unwrap().trim(),
        "1 ok"
    );
}

#[test]
fn the_end_of_the_application_is_told_once_after_its_last_update() {
    let f = start();
    plugin(
        f.port,
        "POST",
        "/edit",
        base64_encode(&envelope()).as_bytes(),
    );
    let app = f.apps.recv().unwrap();
    app.update(1, &envelope(), FIGURE);
    app.exit.store(0, Ordering::SeqCst);
    assert_eq!(plugin(f.port, "GET", "/update?id=1", b"").0, 200);
    assert_eq!(plugin(f.port, "GET", "/update?id=1", b"").0, 410);
    assert_eq!(plugin(f.port, "GET", "/update?id=1", b"").0, 404);
}

#[test]
fn what_is_not_a_graph_is_refused_and_starts_nothing() {
    let f = start();
    assert_eq!(plugin(f.port, "POST", "/edit", b"not base64!").0, 422);
    assert_eq!(
        plugin(f.port, "POST", "/edit", base64_encode(b"hello").as_bytes()).0,
        422
    );
    assert!(f.apps.try_recv().is_err());
    assert_eq!(plugin(f.port, "GET", "/update?id=7", b"").0, 404);
    assert_eq!(plugin(f.port, "GET", "/update", b"").0, 404);
}

#[test]
fn an_update_whose_picture_is_not_a_png_is_answered_failed() {
    let f = start();
    plugin(
        f.port,
        "POST",
        "/edit",
        base64_encode(&envelope()).as_bytes(),
    );
    let app = f.apps.recv().unwrap();
    app.update(1, &envelope(), b"not a png");
    assert_eq!(plugin(f.port, "GET", "/update?id=1", b"").0, 500);
    assert!(fs::read_to_string(app.dir.join("done.txt"))
        .unwrap()
        .starts_with("1 failed"));
}
