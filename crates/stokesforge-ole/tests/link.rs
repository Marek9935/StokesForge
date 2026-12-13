//! The caller side of the file transport against a fake application: a few
//! functions that write the files the real application writes (contract of
//! #577) and a process that ends when the test says so.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use stokesforge_ole::link::{AppProcess, Event, Link, MAX_ENVELOPE_BYTES, MAX_PICTURE_BYTES};

const NOT_EXITED: i32 = i32::MIN;
const ENVELOPE: &[u8] = b"SFGP-original";

struct FakeProcess(Arc<AtomicI32>);

impl AppProcess for FakeProcess {
    fn id(&self) -> u32 {
        4242
    }
    fn exit_code(&mut self) -> io::Result<Option<i32>> {
        let code = self.0.load(Ordering::SeqCst);
        Ok((code != NOT_EXITED).then_some(code))
    }
}

/// The application side: writes into the folder of the link.
struct FakeApp {
    dir: PathBuf,
    exit: Arc<AtomicI32>,
}

impl FakeApp {
    fn new_link(base: &Path) -> (Link, FakeApp) {
        let exit = Arc::new(AtomicI32::new(NOT_EXITED));
        let process_exit = exit.clone();
        let link = Link::launch_in(base, ENVELOPE, |_object| {
            Ok(Box::new(FakeProcess(process_exit)))
        })
        .unwrap();
        let dir = link.dir().to_path_buf();
        (link, FakeApp { dir, exit })
    }

    /// `update-N.tmp/` renamed to `update-N/`, then `update.txt` last.
    fn write_update(&self, n: u64, envelope: &[u8]) {
        let tmp = self.dir.join(format!("update-{n}.tmp"));
        fs::create_dir(&tmp).unwrap();
        fs::write(tmp.join("object.bin"), envelope).unwrap();
        fs::write(tmp.join("preview.svg"), b"<svg/>").unwrap();
        fs::write(tmp.join("preview.png"), b"\x89PNG").unwrap();
        fs::write(tmp.join("size.txt"), b"300 200\n").unwrap();
        fs::rename(&tmp, self.dir.join(format!("update-{n}"))).unwrap();
        self.announce(n);
    }

    fn announce(&self, n: u64) {
        fs::write(self.dir.join("update.txt.tmp"), n.to_string()).unwrap();
        fs::rename(self.dir.join("update.txt.tmp"), self.dir.join("update.txt")).unwrap();
    }

    fn withdraw(&self) {
        fs::remove_file(self.dir.join("update.txt")).unwrap();
    }

    fn refuse_finish(&self, cause: &str) {
        fs::write(self.dir.join("finished.txt"), format!("refused {cause}\n")).unwrap();
    }

    fn exit(&self, code: i32) {
        self.exit.store(code, Ordering::SeqCst);
    }

    fn done(&self) -> Option<String> {
        fs::read_to_string(self.dir.join("done.txt")).ok()
    }

    fn has(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }
}

fn update_of(events: &[Event]) -> &stokesforge_ole::link::Update {
    match events {
        [Event::Update(u), ..] => u,
        other => panic!("expected an update first, got {other:?}"),
    }
}

#[test]
fn the_application_gets_the_envelope_in_a_private_folder() {
    let base = tempfile::tempdir().unwrap();
    let (link, app) = FakeApp::new_link(base.path());
    assert_eq!(fs::read(app.dir.join("object.bin")).unwrap(), ENVELOPE);
    assert!(link.dir().starts_with(base.path()));
    assert_eq!(link.pid(), 4242);
}

#[test]
fn an_update_is_given_then_answered_ok() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    assert!(link.poll().is_empty());
    app.write_update(1, b"SFGP-first");
    let events = link.poll();
    let u = update_of(&events);
    assert_eq!(
        (
            u.n,
            u.envelope.as_slice(),
            u.svg.as_slice(),
            u.png.as_slice(),
            u.size
        ),
        (
            1,
            &b"SFGP-first"[..],
            &b"<svg/>"[..],
            &b"\x89PNG"[..],
            (300.0, 200.0)
        )
    );
    assert_eq!(events.len(), 1);
    link.ok(1).unwrap();
    assert_eq!(app.done().as_deref(), Some("1 ok\n"));
    assert!(link.poll().is_empty(), "the same update is not given twice");
    app.write_update(2, b"SFGP-second");
    assert_eq!(update_of(&link.poll()).n, 2);
}

#[test]
fn a_failure_is_answered_with_its_cause() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-x");
    link.poll();
    link.failed(1, "not saved").unwrap();
    assert_eq!(app.done().as_deref(), Some("1 failed not-saved\n"));
}

#[test]
fn wait_keeps_the_update_open_until_the_final_answer() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-x");
    link.poll();
    link.wait(1).unwrap();
    assert_eq!(app.done().as_deref(), Some("1 wait\n"));
    assert!(link.poll().is_empty());
    link.wait(1).unwrap();
    link.ok(1).unwrap();
    assert_eq!(app.done().as_deref(), Some("1 ok\n"));
}

#[test]
fn a_withdrawn_update_is_answered_with_nothing() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-x");
    link.poll();
    app.withdraw();
    link.failed(1, "not-saved").unwrap();
    link.wait(1).unwrap();
    assert_eq!(
        app.done(),
        None,
        "the application does not wait for an answer any more"
    );
    // A late `ok` is allowed.
    link.ok(1).unwrap();
    assert_eq!(app.done().as_deref(), Some("1 ok\n"));
    // And an answer for an older number is silent once a newer update stands.
    fs::remove_file(app.dir.join("done.txt")).unwrap();
    app.write_update(2, b"SFGP-y");
    link.poll();
    link.failed(1, "late").unwrap();
    assert_eq!(app.done(), None);
}

#[test]
fn an_update_left_at_exit_is_given_before_the_exit() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-last");
    app.exit(0);
    let events = link.poll();
    assert!(
        matches!(events.as_slice(), [Event::Update(u), Event::Exited { code: 0 }] if u.n == 1),
        "{events:?}"
    );
    assert!(link.poll().is_empty());
}

#[test]
fn an_update_already_given_is_not_given_again_at_exit() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-x");
    link.poll();
    link.ok(1).unwrap();
    app.exit(10);
    assert_eq!(link.poll(), vec![Event::Exited { code: 10 }]);
}

#[test]
fn an_exit_without_an_update_is_just_the_exit() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.exit(11);
    assert_eq!(link.poll(), vec![Event::Exited { code: 11 }]);
}

#[test]
fn a_refused_finish_is_reported_once() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.refuse_finish("too-large");
    assert_eq!(
        link.poll(),
        vec![Event::FinishRefused {
            cause: "too-large".into()
        }]
    );
    assert!(link.poll().is_empty());
}

#[test]
fn requests_are_empty_files_and_a_new_finish_forgets_an_old_refusal() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    for name in ["raise", "finish", "gone"] {
        assert!(!app.has(name));
    }
    link.raise().unwrap();
    link.gone().unwrap();
    app.refuse_finish("old");
    link.finish().unwrap();
    for name in ["raise", "finish", "gone"] {
        assert_eq!(fs::read(app.dir.join(name)).unwrap(), b"", "{name}");
    }
    assert!(
        link.poll().is_empty(),
        "finished.txt of an earlier finish is dropped"
    );
}

/// #579: `pending` is the application's file: absent, the caller holds nothing
/// to wait for; present (empty), it holds changes. A folder is not a file.
/// Witness: `pending()` always false.
#[test]
fn pending_follows_the_file_of_the_application() {
    let base = tempfile::tempdir().unwrap();
    let (link, app) = FakeApp::new_link(base.path());
    assert!(!link.pending());
    fs::write(app.dir.join("pending"), b"").unwrap();
    assert!(link.pending());
    fs::remove_file(app.dir.join("pending")).unwrap();
    assert!(!link.pending());
    fs::create_dir(app.dir.join("pending")).unwrap();
    assert!(!link.pending(), "only a regular file counts");
}

/// #579: a flush can be asked again once the application removed the file.
/// Witness: a single-shot flush (nothing written the second time).
#[test]
fn flush_can_be_asked_again_after_the_application_removed_it() {
    let base = tempfile::tempdir().unwrap();
    let (link, app) = FakeApp::new_link(base.path());
    for _ in 0..2 {
        assert!(!app.has("flush"));
        link.flush().unwrap();
        assert_eq!(fs::read(app.dir.join("flush")).unwrap(), b"");
        fs::remove_file(app.dir.join("flush")).unwrap();
    }
    link.flush().unwrap();
    link.flush().unwrap();
    assert!(app.has("flush"), "asked twice in a row: still one file");
}

fn rejected(setup: impl FnOnce(&FakeApp)) -> String {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    setup(&app);
    let events = link.poll();
    assert!(events.is_empty(), "a bad update is not given: {events:?}");
    let done = app.done().expect("answered by the link itself");
    // The next, good, update still goes through.
    app.write_update(2, b"SFGP-good");
    assert_eq!(update_of(&link.poll()).n, 2);
    done
}

fn update_dir(app: &FakeApp, n: u64) -> PathBuf {
    app.write_update(n, b"SFGP-x");
    app.dir.join(format!("update-{n}"))
}

#[test]
fn an_oversized_envelope_is_refused() {
    let done = rejected(|app| {
        let dir = update_dir(app, 1);
        let file = fs::OpenOptions::new()
            .write(true)
            .open(dir.join("object.bin"))
            .unwrap();
        file.set_len(MAX_ENVELOPE_BYTES + 1).unwrap();
    });
    assert_eq!(done, "1 failed too-large\n");
}

#[test]
fn an_envelope_exactly_at_the_bound_is_accepted() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    let dir = update_dir(&app, 1);
    let mut head = b"SFGP".to_vec();
    head.resize(MAX_ENVELOPE_BYTES as usize, 0);
    fs::write(dir.join("object.bin"), head).unwrap();
    assert_eq!(
        update_of(&link.poll()).envelope.len() as u64,
        MAX_ENVELOPE_BYTES
    );
}

#[test]
fn a_malformed_size_is_refused() {
    for (text, cause) in [
        ("abc", "bad-size"),
        ("0 0", "bad-size"),
        ("10", "bad-size"),
        ("1 2 3", "bad-size"),
    ] {
        let done = rejected(|app| {
            let dir = update_dir(app, 1);
            fs::write(dir.join("size.txt"), text).unwrap();
        });
        assert_eq!(done, format!("1 failed {cause}\n"), "{text:?}");
    }
}

#[test]
fn a_missing_file_is_refused() {
    for (file, cause) in [
        ("object.bin", "missing-envelope"),
        ("preview.svg", "missing-svg"),
        ("preview.png", "missing-png"),
        ("size.txt", "missing-size"),
    ] {
        let done = rejected(|app| {
            let dir = update_dir(app, 1);
            fs::remove_file(dir.join(file)).unwrap();
        });
        assert_eq!(done, format!("1 failed {cause}\n"), "{file}");
    }
}

#[test]
fn a_foreign_envelope_is_refused() {
    let done = rejected(|app| {
        app.write_update(1, b"PK\x03\x04 not ours");
    });
    assert_eq!(done, "1 failed bad-envelope\n");
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_file_is_refused() {
    let done = rejected(|app| {
        let dir = update_dir(app, 1);
        fs::remove_file(dir.join("preview.svg")).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", dir.join("preview.svg")).unwrap();
    });
    assert_eq!(done, "1 failed not-a-file\n");
}

#[test]
fn garbage_in_update_txt_is_ignored() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    for junk in [
        "",
        "abc",
        "-1",
        "0",
        "1 2",
        "../etc",
        "99999999999999999999999",
    ] {
        fs::write(app.dir.join("update.txt"), junk).unwrap();
        assert!(link.poll().is_empty(), "{junk:?}");
    }
    assert_eq!(app.done(), None);
}

#[test]
fn the_folder_goes_only_after_the_exit() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    assert!(!link.cleanup(), "the application still runs");
    assert!(app.dir.exists());
    app.exit(0);
    assert!(link.cleanup());
    assert!(!app.dir.exists());
    assert!(link.cleanup(), "idempotent");
}

#[test]
fn dropping_a_link_keeps_the_folder_of_a_running_application() {
    let base = tempfile::tempdir().unwrap();
    let (link, app) = FakeApp::new_link(base.path());
    drop(link);
    assert!(app.dir.exists());
    let (link, app) = FakeApp::new_link(base.path());
    app.exit(0);
    drop(link);
    assert!(!app.dir.exists());
}

#[cfg(unix)]
#[test]
fn the_application_is_started_on_object_bin_with_the_document_name() {
    use std::os::unix::fs::PermissionsExt;
    let base = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let args = bin.path().join("args.txt");
    let script = bin.path().join("app.sh");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > '{}'\n",
            args.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let mut link = Link::start_in(base.path(), &script, ENVELOPE, Some("Report.docx")).unwrap();
    while !link.has_exited() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let lines: Vec<String> = fs::read_to_string(&args)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    assert_eq!(lines[0], "--edit-object");
    assert_eq!(Path::new(&lines[1]), link.dir().join("object.bin"));
    assert_eq!(&lines[2..], ["--document", "Report.docx"]);
    assert!(matches!(
        link.poll().as_slice(),
        [Event::Exited { code: 0 }]
    ));
    assert!(link.cleanup());
}

#[test]
fn a_thread_playing_the_application_gets_its_answers() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    let dir = app.dir.clone();
    let exit = app.exit.clone();
    let player = std::thread::spawn(move || {
        let app = FakeApp { dir, exit };
        app.write_update(1, b"SFGP-from-thread");
        let start = std::time::Instant::now();
        while app.done().as_deref() != Some("1 ok\n") {
            assert!(start.elapsed().as_secs() < 10, "no answer");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.exit(0);
    });
    let mut seen = Vec::new();
    let start = std::time::Instant::now();
    while !seen.iter().any(|e| matches!(e, Event::Exited { .. })) {
        assert!(start.elapsed().as_secs() < 10, "no exit");
        for e in link.poll() {
            if let Event::Update(u) = &e {
                link.ok(u.n).unwrap();
            }
            seen.push(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    player.join().unwrap();
    assert!(
        matches!(seen.as_slice(), [Event::Update(u), Event::Exited { code: 0 }] if u.envelope == b"SFGP-from-thread")
    );
}

/// The header of an enhanced metafile: record 1, the " EMF" signature and a frame.
fn emf_header(frame_w: i32, frame_h: i32) -> Vec<u8> {
    let mut v = vec![0u8; 108];
    v[0..4].copy_from_slice(&1u32.to_le_bytes());
    v[4..8].copy_from_slice(&108u32.to_le_bytes());
    v[32..36].copy_from_slice(&frame_w.to_le_bytes());
    v[36..40].copy_from_slice(&frame_h.to_le_bytes());
    v[40..44].copy_from_slice(&0x464D_4520u32.to_le_bytes());
    v
}

#[test]
fn the_vector_picture_is_given_with_the_update() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    let dir = update_dir(&app, 1);
    let emf = emf_header(8467, 5292);
    fs::write(dir.join("preview.emf"), &emf).unwrap();
    assert_eq!(update_of(&link.poll()).emf.as_deref(), Some(emf.as_slice()));
}

#[test]
fn an_update_without_a_vector_picture_has_none() {
    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    app.write_update(1, b"SFGP-x");
    assert_eq!(update_of(&link.poll()).emf, None);
}

#[test]
fn a_vector_picture_that_is_not_an_emf_is_ignored() {
    for bytes in [
        b"".to_vec(),
        b"<svg/>".to_vec(),
        vec![0u8; 108],
        emf_header(0, 100),
    ] {
        let base = tempfile::tempdir().unwrap();
        let (mut link, app) = FakeApp::new_link(base.path());
        let dir = update_dir(&app, 1);
        fs::write(dir.join("preview.emf"), &bytes).unwrap();
        let events = link.poll();
        assert_eq!(update_of(&events).emf, None, "{bytes:?}");
        assert_eq!(update_of(&events).n, 1);
    }
}

#[test]
fn an_oversized_vector_picture_is_refused_and_one_at_the_bound_is_not() {
    let done = rejected(|app| {
        let dir = update_dir(app, 1);
        let file = fs::File::create(dir.join("preview.emf")).unwrap();
        file.set_len(MAX_PICTURE_BYTES + 1).unwrap();
    });
    assert_eq!(done, "1 failed too-large\n");

    let base = tempfile::tempdir().unwrap();
    let (mut link, app) = FakeApp::new_link(base.path());
    let dir = update_dir(&app, 1);
    let mut bytes = emf_header(100, 100);
    bytes.resize(MAX_PICTURE_BYTES as usize, 0);
    fs::write(dir.join("preview.emf"), bytes).unwrap();
    let events = link.poll();
    assert_eq!(
        update_of(&events).emf.as_ref().map(Vec::len),
        Some(MAX_PICTURE_BYTES as usize)
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_vector_picture_is_refused() {
    let done = rejected(|app| {
        let dir = update_dir(app, 1);
        std::os::unix::fs::symlink("/etc/hostname", dir.join("preview.emf")).unwrap();
    });
    assert_eq!(done, "1 failed not-a-file\n");
}
