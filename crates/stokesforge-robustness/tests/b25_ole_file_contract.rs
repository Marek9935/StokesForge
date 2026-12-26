//! b25 (#579): the two sides of the file contract of the "edit this object"
//! mode agree. The CALLER side is `stokesforge_ole::link::Link` (what the COM
//! server of Word and PowerPoint, and any other caller, uses); the APPLICATION
//! side is `stokesforge_app_state::object_files::FileLink` with a real
//! `AppState`. One process, one temporary folder, no COM and no real
//! application: each side was tested alone against a fake of the other, this
//! battery runs them against each other, so that a file name, a format or an
//! order changed on one side only turns it red.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use stokesforge_app_state::object_files::{read_object_file, FileLink};
use stokesforge_app_state::state::{object_wire, Action, AppState};
use stokesforge_core::node::NodeKind;
use stokesforge_core::{Column, Project};
use stokesforge_ole::link::{AppProcess, Event, Link, Update};
use stokesforge_persistence::graph_payload::{build_graph, decode_document};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_session::Session;

const RUNNING: i32 = i32::MIN;
/// The application's wait for an answer: short, so that « wait » is measurable.
const ANSWER_WITHIN: Duration = Duration::from_millis(500);
/// How long `Pair::pump` waits for the other side, counting only its sleeps.
const WAIT_FOR_OTHER_SIDE: Duration = Duration::from_secs(10);
/// Wall-clock limit of `Pair::pump`, so a runaway application cannot hang the gate.
const WALL_CLOCK_BACKSTOP: Duration = Duration::from_secs(120);

/// The process of the application, played by a number the test sets.
struct Process(Arc<AtomicI32>);

impl AppProcess for Process {
    fn id(&self) -> u32 {
        0
    }
    fn exit_code(&mut self) -> std::io::Result<Option<i32>> {
        let code = self.0.load(Ordering::SeqCst);
        Ok((code != RUNNING).then_some(code))
    }
}

fn envelope() -> Vec<u8> {
    let mut project = Project::new("Source").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(
            sheet,
            None,
            Some("Time"),
            Column::from_f64(&[0.0, 1.0, 2.0]),
        )
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Signal"),
            Column::from_f64(&[1.0, 4.0, 9.0]),
        )
        .unwrap();
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty("Spectrum").with_panels(panel);
    let graph = project
        .add_graph(root, Some("Graph1"), spec.clone())
        .unwrap();
    build_graph(project.tree(), graph, &spec, 64 << 20).unwrap()
}

/// Both sides, started the way the real ones start: the caller makes the
/// folder and `object.bin`, the application reads that file.
struct Pair {
    _base: tempfile::TempDir,
    _session: Session,
    exit: Arc<AtomicI32>,
    link: Link,
    state: AppState,
    transport: Option<FileLink>,
}

impl Pair {
    fn open() -> Pair {
        let base = tempfile::tempdir().unwrap();
        let exit = Arc::new(AtomicI32::new(RUNNING));
        let process = Arc::clone(&exit);
        let link = Link::launch_in(base.path(), &envelope(), |_| {
            Ok(Box::new(Process(process)) as Box<dyn AppProcess>)
        })
        .unwrap();
        let session = Session::spawn(Project::new("Empty").unwrap(), None).unwrap();
        let mut state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            stokesforge_app_state::preferences::Preferences::load_from(None),
        )
        .unwrap();
        let object = read_object_file(&link.dir().join("object.bin"), 64 << 20).unwrap();
        state
            .open_object(&object, Some("Slides.odp".into()))
            .unwrap();
        // The vector picture is what the Windows build sends; here it is turned on.
        state.set_object_emf(true);
        let (wire, ends) = object_wire();
        state.attach_object_wire(wire);
        let transport = FileLink::start_with(
            link.dir().to_path_buf(),
            stokesforge_app_state::object_files::is_bare_envelope(&object),
            ends,
            Arc::new(|| {}),
            ANSWER_WITHIN,
            Duration::from_millis(10),
        );
        Pair {
            _base: base,
            _session: session,
            exit,
            link,
            state,
            transport: Some(transport),
        }
    }

    /// Lets both sides work until `done` says so.
    ///
    /// The 10 s ([`WAIT_FOR_OTHER_SIDE`]) are time spent waiting for the other
    /// side, not wall-clock time: only the measured `sleep` between two looks
    /// counts. The application's own work in `poll_object_link`, `poll` and
    /// `done` does not (#730: in `finish_with_changes_…` it renders the
    /// update's picture inside the poll, which is slow in debug and under
    /// load). A wall-clock backstop ([`WALL_CLOCK_BACKSTOP`]) still stops a
    /// runaway application.
    fn pump<T>(&mut self, mut done: impl FnMut(&mut Pair, Vec<Event>) -> Option<T>) -> T {
        let start = Instant::now();
        let mut waited = Duration::ZERO;
        while waited < WAIT_FOR_OTHER_SIDE {
            if start.elapsed() >= WALL_CLOCK_BACKSTOP {
                panic!("the application's own work ran for 120 s without the two sides agreeing");
            }
            self.state.poll_object_link();
            let events = self.link.poll();
            if let Some(found) = done(self, events) {
                return found;
            }
            let slept = Instant::now();
            std::thread::sleep(Duration::from_millis(5));
            waited += slept.elapsed();
        }
        panic!("the two sides did not agree within 10 s");
    }

    /// The next update the caller sees.
    fn update(&mut self) -> Update {
        self.pump(|_, events| {
            events.into_iter().find_map(|event| match event {
                Event::Update(update) => Some(update),
                _ => None,
            })
        })
    }

    fn edit_and_save(&mut self) {
        self.state.dispatch(Action::AddWorkbook);
        self.state.dispatch(Action::Save);
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        if let Some(transport) = self.transport.take() {
            transport.stop();
        }
        self.exit.store(0, Ordering::SeqCst);
    }
}

fn books(update: &Update) -> usize {
    let (project, _, _) =
        decode_document(&update.envelope, std::path::Path::new("object")).unwrap();
    let tree = project.tree();
    tree.walk_all()
        .into_iter()
        .filter(|id| {
            tree.node(*id)
                .is_some_and(|n| matches!(n.kind(), NodeKind::Workbook { .. }))
        })
        .count()
}

#[test]
fn an_update_goes_across_and_ok_saves_failed_does_not() {
    let mut pair = Pair::open();
    pair.edit_and_save();
    let update = pair.update();
    assert_eq!(update.n, 1);
    // What the caller received is what the application meant.
    assert_eq!(books(&update), 2, "the edit is in the envelope");
    let (_, _, graph) = decode_document(&update.envelope, std::path::Path::new("object")).unwrap();
    assert!(
        graph.is_some(),
        "the original graph is still the marked one"
    );
    assert!(update.png.starts_with(b"\x89PNG") && !update.svg.is_empty());
    assert!(
        update.emf.is_some(),
        "the caller accepted the application's EMF"
    );
    assert!(update.size.0 > 0.0 && update.size.1 > 0.0);
    assert!(
        pair.state.window_title().contains('•'),
        "not saved before ok"
    );
    // ok -> saved.
    pair.link.ok(update.n).unwrap();
    pair.pump(|p, _| (p.state.object_accepted() == 1).then_some(()));
    assert!(!pair.state.window_title().contains('•'));
    // failed -> unsaved, with the sentence of the cause, and the window stays.
    pair.edit_and_save();
    let update = pair.update();
    assert_eq!(update.n, 2);
    pair.link.failed(update.n, "not-saved").unwrap();
    pair.pump(|p, _| p.state.status().is_some_and(|s| s.is_error()).then_some(()));
    assert!(pair.state.window_title().contains('•'));
    assert_eq!(pair.state.object_accepted(), 1);
    assert!(pair.state.object_linked());
    let text = pair.state.status().unwrap().text.clone();
    assert!(
        !text.contains("not-saved"),
        "a sentence, not the word: {text}"
    );
}

#[test]
fn wait_keeps_an_update_open_beyond_the_delay_then_ok_saves_it() {
    let mut pair = Pair::open();
    pair.edit_and_save();
    let update = pair.update();
    // Three times the application's delay, with « wait » every third of it.
    let start = Instant::now();
    let mut last_wait = Instant::now();
    pair.link.wait(update.n).unwrap();
    while start.elapsed() < ANSWER_WITHIN * 3 {
        if last_wait.elapsed() > ANSWER_WITHIN / 3 {
            pair.link.wait(update.n).unwrap();
            last_wait = Instant::now();
        }
        pair.state.poll_object_link();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !pair.state.status().is_some_and(|s| s.is_error()),
        "the update did not time out while the caller waited"
    );
    pair.link.ok(update.n).unwrap();
    pair.pump(|p, _| (p.state.object_accepted() == 1).then_some(()));
    assert!(!pair.state.window_title().contains('•'));
}

#[test]
fn without_wait_the_application_gives_up_and_a_late_ok_still_counts() {
    let mut pair = Pair::open();
    pair.edit_and_save();
    let update = pair.update();
    pair.pump(|p, _| p.state.status().is_some_and(|s| s.is_error()).then_some(()));
    assert!(pair.state.window_title().contains('•'));
    // The caller's `failed` and `wait` say nothing about a withdrawn update.
    pair.link.failed(update.n, "late").unwrap();
    pair.link.ok(update.n).unwrap();
    pair.pump(|p, _| (p.state.object_accepted() == 1).then_some(()));
    assert!(!pair.state.window_title().contains('•'));
}

#[test]
fn finish_with_changes_gives_the_update_then_the_application_exits() {
    let mut pair = Pair::open();
    pair.state.dispatch(Action::AddWorkbook);
    pair.link.finish().unwrap();
    let update = pair.update();
    assert_eq!(books(&update), 2);
    pair.link.ok(update.n).unwrap();
    pair.pump(|p, _| p.state.take_quit_ready().then_some(()));
    // The application ends: the caller sees the exit, after the update.
    pair.exit.store(0, Ordering::SeqCst);
    let events = pair.pump(|_, events| (!events.is_empty()).then_some(events));
    assert!(matches!(events.last(), Some(Event::Exited { code: 0 })));
}

#[test]
fn a_finish_the_application_cannot_carry_out_comes_back_refused() {
    let mut pair = Pair::open();
    let graph = pair.state.object_graph().unwrap();
    pair.state.dispatch(Action::DeleteObjects(vec![graph]));
    pair.link.finish().unwrap();
    let cause = pair.pump(|_, events| {
        events.into_iter().find_map(|event| match event {
            Event::FinishRefused { cause } => Some(cause),
            _ => None,
        })
    });
    assert!(!cause.is_empty() && cause != "unknown", "{cause}");
    assert!(!pair.state.take_quit_ready(), "the window stays");
}

#[test]
fn gone_leaves_the_window_open_and_says_nothing_more() {
    let mut pair = Pair::open();
    pair.link.raise().unwrap();
    pair.pump(|p, _| p.state.take_object_raise().map(|_| ()));
    pair.link.gone().unwrap();
    pair.pump(|p, _| (!p.state.object_linked()).then_some(()));
    pair.state.dispatch(Action::AddWorkbook);
    pair.state.dispatch(Action::Save);
    assert!(pair.state.take_object_update().is_none(), "no more update");
}
