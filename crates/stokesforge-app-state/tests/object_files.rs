//! #577: the file transport of the "edit this object" mode, with the caller
//! played by the test (it writes `done.txt`, `raise`, `gone`, `finish`).

use std::path::Path;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_app_state::object_files::{parse_answer, Answer, FileLink};
use stokesforge_app_state::state::{
    object_wire, CallerEvent, ObjectUpdate, ObjectWire, UpdateFailure,
};

const TIMEOUT: Duration = Duration::from_millis(600);

struct Bench {
    folder: tempfile::TempDir,
    link: Option<FileLink>,
    updates: mpsc::Sender<ObjectUpdate>,
    refusals: mpsc::Sender<String>,
    events: mpsc::Receiver<CallerEvent>,
    _wire: ObjectWire,
    woken: Arc<std::sync::atomic::AtomicUsize>,
}

fn envelope() -> Vec<u8> {
    let mut bytes = b"SFGP\x01\x00\x00\x00".to_vec();
    bytes.extend_from_slice(b"the rest of the payload");
    bytes
}

fn update(number: u32) -> ObjectUpdate {
    ObjectUpdate {
        number,
        envelope: envelope(),
        png: b"\x89PNG....".to_vec(),
        svg: b"<svg/>".to_vec(),
        size: (400, 300),
    }
}

/// A folder holding `object`, and the transport over it. The test plays the
/// application through the channels of the wire (which are the other ends).
fn bench(object: &[u8], bare: bool) -> Bench {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("object.bin"), object).unwrap();
    let (wire, ends) = object_wire();
    // The test holds the application's ends: it feeds `updates` itself and
    // reads `events` itself, so the ends of the wire are swapped here.
    let (event_sender, events) = mpsc::channel();
    let (updates, update_receiver) = mpsc::channel();
    let (refusals, refusal_receiver) = mpsc::channel();
    let ends = stokesforge_app_state::state::LinkEnds {
        events: event_sender,
        updates: update_receiver,
        refusals: refusal_receiver,
        accepted: Arc::clone(&ends.accepted),
    };
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = Arc::clone(&woken);
    let link = FileLink::start_with(
        folder.path().to_path_buf(),
        bare,
        ends,
        Arc::new(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
        TIMEOUT,
        Duration::from_millis(10),
    );
    Bench {
        folder,
        link: Some(link),
        updates,
        refusals,
        events,
        _wire: wire,
        woken,
    }
}

impl Bench {
    fn path(&self, name: &str) -> std::path::PathBuf {
        self.folder.path().join(name)
    }

    /// Writes an answer the way the module does: temporary file + rename.
    fn answer(&self, text: &str) {
        std::fs::write(self.path("done.txt.tmp"), text).unwrap();
        std::fs::rename(self.path("done.txt.tmp"), self.path("done.txt")).unwrap();
    }

    fn event(&self, within: Duration) -> Option<CallerEvent> {
        self.events.recv_timeout(within).ok()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if let Some(link) = self.link.take() {
            link.stop();
        }
    }
}

fn wait_for(condition: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn the_answers_are_read_in_their_three_forms() {
    assert_eq!(parse_answer("3 ok"), Some(Answer::Ok(3)));
    assert_eq!(parse_answer("3 wait\n"), Some(Answer::Wait(3)));
    assert_eq!(
        parse_answer("12 failed object gone"),
        Some(Answer::Failed(12, "object gone".into()))
    );
    assert_eq!(parse_answer("x ok"), None);
    assert_eq!(parse_answer("3 maybe"), None);
    assert_eq!(parse_answer(""), None);
}

#[test]
fn the_update_is_complete_before_update_txt_exists_and_the_input_is_never_rewritten() {
    let ole = stokesforge_persistence::ole_object::write(&envelope()).unwrap();
    let bench = bench(&ole, false);
    bench.updates.send(update(1)).unwrap();
    // The moment update.txt exists, everything it announces is there.
    assert!(wait_for(|| bench.path("update.txt").exists()));
    assert_eq!(
        std::fs::read_to_string(bench.path("update.txt")).unwrap(),
        "1"
    );
    let dir = bench.path("update-1");
    assert!(!bench.path("update-1.tmp").exists());
    for name in ["object.bin", "preview.svg", "preview.png", "size.txt"] {
        assert!(dir.join(name).is_file(), "{name}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("size.txt")).unwrap(),
        "400 300"
    );
    // An OLE object in, an OLE object out, carrying the same envelope.
    let sent = std::fs::read(dir.join("object.bin")).unwrap();
    assert_eq!(
        stokesforge_persistence::ole_object::read(&sent).unwrap(),
        Some(envelope())
    );
    assert_eq!(std::fs::read(bench.path("object.bin")).unwrap(), ole);
    assert!(bench.woken.load(std::sync::atomic::Ordering::SeqCst) == 0);
}

#[test]
fn a_bare_envelope_in_gives_a_bare_envelope_out() {
    let bench = bench(&envelope(), true);
    bench.updates.send(update(1)).unwrap();
    assert!(wait_for(|| bench.path("update.txt").exists()));
    assert_eq!(
        std::fs::read(bench.path("update-1").join("object.bin")).unwrap(),
        envelope()
    );
    assert_eq!(std::fs::read(bench.path("object.bin")).unwrap(), envelope());
}

#[test]
fn ok_and_failed_answers_come_back_and_the_application_is_woken() {
    let bench = bench(&envelope(), true);
    bench.updates.send(update(1)).unwrap();
    assert!(wait_for(|| bench.path("update.txt").exists()));
    bench.answer("1 ok");
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Delivered(1))
    );
    // The event is sent first and the wake follows on the actor thread: wait for it.
    assert!(wait_for(|| bench
        .woken
        .load(std::sync::atomic::Ordering::SeqCst)
        >= 1));
    assert!(
        !bench.path("update-1").exists(),
        "an answered update is cleaned"
    );
    bench.updates.send(update(2)).unwrap();
    assert!(wait_for(|| std::fs::read_to_string(
        bench.path("update.txt")
    )
    .is_ok_and(|n| n == "2")));
    bench.answer("2 failed the shape is gone");
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Failed(
            2,
            UpdateFailure::Refused("the shape is gone".into())
        ))
    );
}

#[test]
fn wait_restarts_the_delay_then_no_answer_withdraws_and_a_late_ok_still_counts() {
    let bench = bench(&envelope(), true);
    bench.updates.send(update(1)).unwrap();
    assert!(wait_for(|| bench.path("update.txt").exists()));
    // Wait again and again past the delay: no failure while the caller asks.
    let start = Instant::now();
    while start.elapsed() < TIMEOUT * 2 {
        bench.answer("1 wait");
        assert_eq!(bench.event(Duration::from_millis(200)), None);
        assert!(bench.path("update.txt").exists());
    }
    // Then silence: the update fails and update.txt is withdrawn.
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Failed(1, UpdateFailure::NoAnswer))
    );
    assert!(!bench.path("update.txt").exists());
    // A late ok counts.
    bench.answer("1 ok");
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Delivered(1))
    );
}

#[test]
fn raise_gone_and_finish_are_seen_quickly() {
    let bench = bench(&envelope(), true);
    for (name, expected) in [
        ("raise", CallerEvent::Raise(None)),
        ("finish", CallerEvent::Finish),
        ("gone", CallerEvent::Gone),
    ] {
        std::fs::File::create(bench.path(name)).unwrap();
        let start = Instant::now();
        assert_eq!(
            bench.event(Duration::from_secs(5)),
            Some(expected),
            "{name}"
        );
        assert!(start.elapsed() < Duration::from_millis(500), "{name}");
    }
    assert!(!bench.path("raise").exists(), "raise is consumed");
    // A second raise comes again.
    std::fs::File::create(bench.path("raise")).unwrap();
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Raise(None))
    );
}

/// A `raise` that holds a token hands it over, once; a file with garbage or an absurd
/// length is a plain raise. Witness: the token ignored, or garbage passed to the window.
#[test]
fn raise_hands_the_token_over() {
    let bench = bench(&envelope(), true);
    std::fs::write(bench.path("raise"), "abc123-token\n").unwrap();
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Raise(Some("abc123-token".to_owned())))
    );
    std::fs::write(bench.path("raise"), "two words").unwrap();
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Raise(None))
    );
    std::fs::write(bench.path("raise"), "x".repeat(600)).unwrap();
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Raise(None))
    );
}

/// The caller writes `raise.tmp` then renames: the temp file is never taken for a raise.
/// Witness: the transport reading any file starting with `raise`.
#[test]
fn a_temp_raise_file_is_not_a_raise() {
    let bench = bench(&envelope(), true);
    std::fs::write(bench.path("raise.tmp"), "half-writ").unwrap();
    assert_eq!(bench.event(Duration::from_millis(800)), None);
    std::fs::rename(bench.path("raise.tmp"), bench.path("raise")).unwrap();
    assert_eq!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Raise(Some("half-writ".to_owned())))
    );
}

#[test]
fn a_folder_that_is_gone_fails_the_update_and_creates_nothing() {
    let bench = bench(&envelope(), true);
    let folder = bench.folder.path().to_path_buf();
    let moved = folder.with_extension("moved");
    std::fs::rename(&folder, &moved).unwrap();
    bench.updates.send(update(1)).unwrap();
    assert!(matches!(
        bench.event(Duration::from_secs(5)),
        Some(CallerEvent::Failed(1, UpdateFailure::Refused(_)))
    ));
    assert!(
        !Path::new(&folder).exists(),
        "nothing was created in its place"
    );
    std::fs::rename(&moved, &folder).unwrap();
}

/// A `finish` the application could not carry out is written as `finished.txt`
/// ("refused <cause>", one line, by temporary file + rename), so that the
/// caller stops waiting. Witness: drop the `refusals` loop of the thread.
#[test]
fn a_refused_finish_is_written_for_the_caller() {
    let bench = bench(&envelope(), true);
    assert!(!bench.path("finished.txt").exists(), "nothing before");
    bench
        .refusals
        .send("The graph was deleted.\nAnd more".into())
        .unwrap();
    assert!(wait_for(|| bench.path("finished.txt").exists()));
    assert_eq!(
        std::fs::read_to_string(bench.path("finished.txt")).unwrap(),
        "refused The graph was deleted. And more"
    );
    assert!(!bench.path("finished.txt.tmp").exists());
}
