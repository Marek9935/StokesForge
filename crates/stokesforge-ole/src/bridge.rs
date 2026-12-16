//! The local bridge between the OnlyOffice plugin and the application (#611).
//!
//! OnlyOffice reaches no program of the computer by itself (it never uses the OLE
//! registration, #611), but a plugin can talk HTTP to `127.0.0.1`. The plugin
//! of the user's OnlyOffice (`integrations/onlyoffice`) holds the data of a
//! graph in its own object and sends it here at a double-click; the bridge starts
//! `stokesforge-app --edit-object` on it (the file transport of [`crate::link`],
//! the one the LibreOffice module and the COM server use) and gives back each update
//! as a PNG that carries the data ([`crate::png_data`]), which the plugin puts
//! into the object.
//!
//! ```text
//! GET  /ping                       pong
//! POST /edit                       body: the base64 text of an envelope; answers {"id": N}
//! GET  /update?id=N                long poll (20 s): 200 + a PNG with its data and X-Update: M,
//!                                  204 nothing yet, 410 the application ended
//! ```
//!
//! Nothing here is trusted: the listener is on the loopback only, a request is
//! served only when its `Host` is the bridge's own and its `Origin` is the one of a
//! plugin page (`file://`, or `null`), which no web page can claim; bodies and
//! headers are bounded. One bridge runs per user (the port is taken once) and it
//! ends after ten idle minutes with no application window.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::link::{self, Event, Link, MAX_ENVELOPE_BYTES};
use crate::png_data;

/// The port of the bridge (the plugin has the same number).
pub const PORT: u16 = 36611;
/// How long `/update` waits for an update before answering 204.
const LONG_POLL: Duration = Duration::from_secs(20);
/// The bridge ends when it has no session for this long.
const IDLE_EXIT: Duration = Duration::from_secs(600);
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: u64 = MAX_ENVELOPE_BYTES / 3 * 4 + 16;
/// The name the application shows as « <graph> in <document> ».
const DOCUMENT_NAME: &str = "OnlyOffice";

/// Starts the application on an envelope (tests play the application).
pub type Launch = dyn Fn(&[u8]) -> io::Result<Link> + Send + Sync;

struct Session {
    link: Link,
    queue: VecDeque<Event>,
}

pub struct Bridge {
    port: u16,
    launch: Box<Launch>,
    sessions: Mutex<HashMap<u64, Arc<Mutex<Session>>>>,
    next: AtomicU64,
}

impl Bridge {
    pub fn new(port: u16, launch: Box<Launch>) -> Bridge {
        Bridge {
            port,
            launch,
            sessions: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        }
    }

    /// Serves `listener` until the bridge has been idle for `idle`.
    pub fn serve(self: &Arc<Self>, listener: &TcpListener, idle: Duration) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        let mut quiet_since = Instant::now();
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let bridge = Arc::clone(self);
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = bridge.handle(stream);
                    });
                    quiet_since = Instant::now();
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if !self.sessions.lock().unwrap().is_empty() {
                        quiet_since = Instant::now();
                    } else if quiet_since.elapsed() >= idle {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn handle(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let Some(request) = read_request(&mut stream)? else {
            return respond(&mut stream, 400, None, &[], "");
        };
        let origin = request.origin.as_deref();
        let own = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !own.contains(&request.host) || !matches!(origin, Some("file://" | "null")) {
            return respond(&mut stream, 403, None, &[], "");
        }
        let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        match (request.method.as_str(), path) {
            ("OPTIONS", _) => respond(&mut stream, 204, origin, &[], ""),
            ("GET", "/ping") => respond(&mut stream, 200, origin, b"pong", ""),
            ("POST", "/edit") => {
                let (code, body) = self.edit(&request.body);
                respond(&mut stream, code, origin, body.as_bytes(), "")
            }
            ("GET", "/update") => {
                let id = query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("id="))
                    .and_then(|id| id.parse().ok());
                let (code, body, number) = id.map_or((404, Vec::new(), 0), |id| self.update(id));
                let number = number.to_string();
                let extra = if code == 200 {
                    format!("X-Update: {number}\r\nContent-Type: image/png\r\n")
                } else {
                    String::new()
                };
                respond(&mut stream, code, origin, &body, &extra)
            }
            _ => respond(&mut stream, 404, origin, &[], ""),
        }
    }

    fn edit(&self, body: &[u8]) -> (u16, String) {
        let Some(envelope) = png_data::base64_decode(body) else {
            return (422, String::new());
        };
        match (self.launch)(&envelope) {
            Ok(link) => {
                let id = self.next.fetch_add(1, Ordering::SeqCst);
                let session = Session {
                    link,
                    queue: VecDeque::new(),
                };
                self.sessions
                    .lock()
                    .unwrap()
                    .insert(id, Arc::new(Mutex::new(session)));
                (200, format!("{{\"id\":{id}}}"))
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => (422, String::new()),
            Err(_) => (500, String::new()),
        }
    }

    /// `(status, body, update number)`.
    fn update(&self, id: u64) -> (u16, Vec<u8>, u64) {
        let Some(session) = self.sessions.lock().unwrap().get(&id).cloned() else {
            return (404, Vec::new(), 0);
        };
        let mut session = session.lock().unwrap();
        let deadline = Instant::now() + LONG_POLL;
        loop {
            if session.queue.is_empty() {
                let events = session.link.poll();
                session.queue.extend(events);
            }
            match session.queue.pop_front() {
                Some(Event::Update(update)) => {
                    return match png_data::embed_png(&update.png, &update.envelope) {
                        Some(png) => {
                            let _ = session.link.ok(update.n);
                            (200, png, update.n)
                        }
                        None => {
                            let _ = session.link.failed(update.n, "no-picture");
                            (500, Vec::new(), 0)
                        }
                    };
                }
                Some(Event::Exited { .. }) => {
                    session.link.cleanup();
                    drop(session);
                    self.sessions.lock().unwrap().remove(&id);
                    return (410, Vec::new(), 0);
                }
                Some(Event::FinishRefused { .. }) => continue,
                None if Instant::now() >= deadline => return (204, Vec::new(), 0),
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: Option<String>,
    body: Vec<u8>,
}

/// One request, or `None` when it is not a well-formed one within the bounds.
fn read_request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_HEADER_BYTES || stream.read(&mut byte)? == 0 {
            return Ok(None);
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let mut start = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(path)) = (start.next(), start.next()) else {
        return Ok(None);
    };
    let (mut host, mut origin, mut length) = (String::new(), None, 0u64);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => host = value.to_owned(),
            "origin" => origin = Some(value.to_owned()),
            "content-length" => length = value.parse().unwrap_or(u64::MAX),
            _ => {}
        }
    }
    if length > MAX_BODY_BYTES {
        return Ok(None);
    }
    let mut body = vec![0u8; length as usize];
    stream.read_exact(&mut body)?;
    Ok(Some(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        host,
        origin,
        body,
    }))
}

fn respond(
    stream: &mut TcpStream,
    code: u16,
    origin: Option<&str>,
    body: &[u8],
    extra: &str,
) -> io::Result<()> {
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        410 => "Gone",
        422 => "Unprocessable Content",
        _ => "Error",
    };
    let cors = origin.map_or(String::new(), |origin| {
        format!(
            "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Expose-Headers: X-Update\r\n"
        )
    });
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\n{cors}{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// The bridge of the user's session: takes the port (another bridge running is
/// the same job done, so that is not an error) and serves until idle.
pub fn run() -> io::Result<()> {
    let app: PathBuf = link::sibling_app()?;
    let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
        Ok(listener) => listener,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => return Ok(()),
        Err(e) => return Err(e),
    };
    let bridge = Arc::new(Bridge::new(
        PORT,
        Box::new(move |envelope| Link::start(&app, envelope, Some(DOCUMENT_NAME))),
    ));
    bridge.serve(&listener, IDLE_EXIT)
}
