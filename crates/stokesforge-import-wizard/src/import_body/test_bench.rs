//! Bench of the tests of the import body: a state with one file, the
//! configuration folder redirected, and the helpers that paint the body in a
//! fixed rectangle and read what it painted. The shell has its own bench for
//! the window (`stokesforge-app`, `app/import_wizard/test_bench.rs`): it paints
//! the modal around the body, this one paints the body alone.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use egui::{pos2, vec2, Rect};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::Project;
use stokesforge_session::Session;
use stokesforge_ui_testkit::{image, key, texts, Text};

use super::{apply_requests, escape_first, import_contents, ImportRequests};

/// Serializes the tests that open the import: the configuration folder is
/// *process* state, and `cargo test` runs the tests in parallel.
static CONFIG_ENV_LOCK: Mutex<()> = Mutex::new(());

/// Redirects the configuration folder (preferences, templates) to a temporary
/// folder as long as the value lives, so that no test depends on the
/// workstation or writes to it.
pub(super) struct IsolatedConfig {
    before: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _directory: tempfile::TempDir,
    _guard: MutexGuard<'static, ()>,
}

impl Drop for IsolatedConfig {
    fn drop(&mut self) {
        for (name, value) in self.before.iter_mut() {
            match value.take() {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

fn isolate_the_config() -> IsolatedConfig {
    let guard = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let names = [
        stokesforge_import::config_dir::CONFIG_DIR_VARIABLE,
        "XDG_CONFIG_HOME",
    ];
    let before: Vec<_> = names
        .iter()
        .map(|name| (*name, std::env::var_os(name)))
        .collect();
    for name in names {
        std::env::set_var(name, directory.path());
    }
    IsolatedConfig {
        before,
        _directory: directory,
        _guard: guard,
    }
}

/// A recognised JASCO V-770 file, two curves under an x' line-free header: no
/// doubt.
pub(super) const SURE: &str = "TITLE;S13\nORIGIN;JASCO\nSPECTROMETER/DATA SYSTEM;JASCO Corp., V-770, Rev. 1.00\nDATA TYPE;ULTRAVIOLET SPECTRUM\nXUNITS;NANOMETERS\nYUNITS;ABSORBANCE\nXYDATA\n800;1;2\n799;2;3\n798;3;4\n797;4;5\n";

/// A synthetic kinetic of the size of the real one: 630 lines, 241 columns (an
/// x column and 240 curves under a line of times).
pub(super) fn kinetic_630_by_241() -> String {
    let mut text = String::from(
        "TITLE;Kinetic\nORIGIN;JASCO\nSPECTROMETER/DATA SYSTEM;JASCO Corp., V-770, Rev. 1.00\nDATA TYPE;ULTRAVIOLET SPECTRUM\nXUNITS;NANOMETERS\nYUNITS;ABSORBANCE\nXYDATA\n",
    );
    text.push_str(&format!(
        ";{}\n",
        (0..240)
            .map(|k| (15 * k).to_string())
            .collect::<Vec<_>>()
            .join(";")
    ));
    for row in 0..(630 - 8) {
        text.push_str(&format!(
            "{};{}\n",
            900 - row,
            (0..240)
                .map(|k| format!("{:.4}", 0.1 + 0.001 * k as f32))
                .collect::<Vec<_>>()
                .join(";")
        ));
    }
    text
}

pub(super) struct Bench {
    pub(super) state: AppState,
    _session: Session,
    _directory: tempfile::TempDir,
    _config: IsolatedConfig,
}

/// The import open on one file with `content` (none when it is empty).
pub(super) fn bench(content: &str) -> Bench {
    let config = isolate_the_config();
    let session = Session::spawn(Project::new("Import").unwrap(), None).unwrap();
    let mut state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut files: Vec<PathBuf> = Vec::new();
    if !content.is_empty() {
        let file = directory.path().join("jasco.csv");
        std::fs::write(&file, content).unwrap();
        files.push(file);
    }
    state.open_import(None::<stokesforge_core::NodeId>);
    state.set_import_paths(files.clone());
    Bench {
        state,
        _session: session,
        _directory: directory,
        _config: config,
    }
}

/// The rectangle the body is painted in: the content area of the free
/// 1320 x 840 modal of the shell's `import_window` (`DialogNature::Draft`), that
/// is the window size less its frame, title and footer. These 1280 x 740 are an
/// estimate, not a measure: they prove the body at about the size of the real
/// window, and the shell's window tests are the proof for the whole window. The
/// shell's size is not shared, so nothing is made `pub` for a test.
fn body_rect(width: f32) -> Rect {
    Rect::from_min_size(pos2(10.0, 10.0), vec2(width, 740.0))
}

/// One frame of the body as the window calls it (Escape first, the body, the
/// requests applied), with `events`; `covered` says a template window is over it.
pub(super) fn paint_covered(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    events: Vec<egui::Event>,
    covered: bool,
) -> Vec<Text> {
    texts(&shapes_covered(
        ctx, state, actions, events, covered, 1280.0,
    ))
}

fn shapes_covered(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    events: Vec<egui::Event>,
    covered: bool,
    width: f32,
) -> Vec<egui::epaint::ClippedShape> {
    image(ctx, events, |ui| {
        escape_first(ui.ctx());
        let mut requests = ImportRequests::default();
        ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect(width)), |ui| {
            import_contents(ui, state, &mut requests, covered);
        });
        apply_requests(state, requests, None, actions);
    })
}

/// [`paint`], giving everything painted.
pub(super) fn shapes(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    shapes_covered(ctx, state, actions, events, false, 1280.0)
}

/// [`shapes`], the body `width` wide.
pub(super) fn shapes_wide(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    events: Vec<egui::Event>,
    width: f32,
) -> Vec<egui::epaint::ClippedShape> {
    shapes_covered(ctx, state, actions, events, false, width)
}

pub(super) fn paint(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
    events: Vec<egui::Event>,
) -> Vec<Text> {
    paint_covered(ctx, state, actions, events, false)
}

/// Paints until the layout settles (the guide is still open).
pub(super) fn settle(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
) -> Vec<Text> {
    for _ in 0..3 {
        paint(ctx, state, actions, Vec::new());
    }
    paint(ctx, state, actions, Vec::new())
}

pub(super) fn escape() -> egui::Event {
    key(egui::Key::Escape)
}
