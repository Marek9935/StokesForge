//! Latency bench of an extension preview (#617, lot D): the real application
//! (`StokesForgeApp` behind `ServedApp`, the server thread, the actor, the
//! real child process of the extension) on a project built here, with a drag
//! driven at a fixed rate and no person.
//!
//! Run by `tests/extension_bench.rs` under a headless compositor; read its doc
//! for what is measured and the threshold. Environment:
//!
//! - `BENCH_DIR`: scratch folder (preferences, logs).
//! - `BENCH_EXTENSION`: the Python file of the extension (a slider `gain`).
//! - `BENCH_PYTHON`: the interpreter of the pure-Python child (#638).
//! - `BENCH_POINTS` (65536), `BENCH_STEPS` (300), `BENCH_HZ` (60),
//!   `BENCH_WARMUP` (30 steps, forgotten).
//! - `STOKESFORGE_EXTENSION_STATS`: where the samples go.
//!
//! The drag is the `Action::ExtensionDrag` the slider pushes, applied at the end
//! of a paint pass (where the application applies the actions of a frame), then
//! a repaint is requested, as a pointer move would. Only the passes the
//! application asks for are painted: nothing repaints continuously.
//!
//! Every line the bench itself prints starts with `bench: `.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use parking_lot::Mutex;
use stokesforge_app::app::{PassHook, ServedApp};
use stokesforge_app_state::extension_stats;
use stokesforge_app_state::extensions::ExtensionValue;
use stokesforge_app_state::preferences::Preferences;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, NodeId, Project};
use stokesforge_extensions::process::PythonStarter;
use stokesforge_session::Session;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn env_num<T: std::str::FromStr>(name: &str, default: T) -> T {
    env(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// A workbook with `X` and `Y` of `points` rows and a graph that plots them.
fn build_project(points: usize) -> (Project, NodeId, NodeId, NodeId) {
    let mut project = Project::new("ExtensionBench").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .expect("read")
        .expect("Sheet1");
    let x: Vec<f64> = (0..points).map(|r| r as f64).collect();
    let y: Vec<f64> = (0..points)
        .map(|r| (r as f64 * 0.001).sin() * 100.0)
        .collect();
    let x_column = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&x))
        .expect("X");
    let y_column = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&y))
        .expect("Y");
    let mut panel = stokesforge_plot::PanelSpec::at(0, 0);
    panel
        .series
        .push(stokesforge_plot::SeriesSpec::new_xy(x_column, y_column));
    let graph = project
        .add_graph(
            root,
            None,
            stokesforge_plot::PlotSpec::empty("Figure").with_panels(panel),
        )
        .expect("graph");
    (project, sheet, y_column, graph)
}

/// The root, around the application: counts its passes.
struct Bench {
    inner: ServedApp,
    passes: Arc<AtomicU64>,
    /// Set by the hook while the drag is measured.
    measuring: Arc<AtomicBool>,
    /// The duration of each measured pass (`ServedApp::ui`), microseconds.
    pass_us: Arc<Mutex<Vec<u64>>>,
}

impl eframe::App for Bench {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.inner.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.passes.fetch_add(1, Relaxed);
        let started = Instant::now();
        self.inner.ui(ui, frame);
        if self.measuring.load(Relaxed) {
            self.pass_us
                .lock()
                .push(started.elapsed().as_micros() as u64);
        }
    }

    fn on_exit(&mut self) {
        self.inner.on_exit();
    }
}

enum Stage {
    /// Until the window has settled.
    Boot(Instant),
    /// The extension is asked for; waiting for its panel.
    Opening(Instant),
    /// The panel is there: a pause, then the warm-up.
    Warmup {
        id: stokesforge_app_state::extensions::ExtensionId,
        from: Instant,
        sent: usize,
    },
    Measure {
        id: stokesforge_app_state::extensions::ExtensionId,
        from: Instant,
        sent: usize,
    },
    Drain(Instant),
    Closed,
}

struct Plan {
    sheet: NodeId,
    y: NodeId,
    file: PathBuf,
    steps: usize,
    warmup: usize,
    period: Duration,
}

fn pass_hook(plan: Plan, passes: Arc<AtomicU64>, measuring: Arc<AtomicBool>) -> PassHook {
    let mut stage = Stage::Boot(Instant::now() + Duration::from_secs(2));
    let mut passes_at_start = 0;
    let mut asked = false;
    // A whole number, a multiple of the slider's step: any other value is
    // snapped by the slider widget, which answers with a drag and a release of
    // its own (a write per pass) that no person's drag would make.
    let drag = |state: &mut AppState, id, step: usize| {
        let wave = step % 198;
        let value = 1 + if wave < 99 { wave } else { 198 - wave };
        let value = value as f64;
        state.dispatch(Action::ExtensionDrag {
            id,
            widget: "gain".into(),
            value: ExtensionValue::Number(value),
        });
    };
    Box::new(move |state: &mut AppState, ctx: &egui::Context| {
        let now = Instant::now();
        match &mut stage {
            Stage::Boot(until) => {
                if now >= *until {
                    state.select_column(plan.sheet, plan.y);
                    state.dispatch(Action::ExtensionOpen {
                        path: plan.file.clone(),
                        sheet: Some(plan.sheet),
                    });
                    stage = Stage::Opening(now + Duration::from_secs(120));
                }
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Stage::Opening(deadline) => {
                if state.extension_trust_question().is_some() && !asked {
                    asked = true;
                    state.dispatch(Action::ExtensionTrust(true));
                }
                let ready = state.extension_ids().first().copied().filter(|id| {
                    state
                        .extension_view(*id)
                        .is_some_and(|view| !view.widgets.is_empty())
                });
                if let Some(id) = ready {
                    println!("bench: panel_ready");
                    stage = Stage::Warmup {
                        id,
                        from: now + Duration::from_secs(1),
                        sent: 0,
                    };
                } else if now > *deadline {
                    println!("bench: FAILED the panel never came");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    stage = Stage::Closed;
                }
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Stage::Warmup { id, from, sent } => {
                let due = *from + plan.period * (*sent as u32);
                if now >= due {
                    drag(state, *id, *sent);
                    *sent += 1;
                    ctx.request_repaint();
                }
                if *sent >= plan.warmup {
                    // Let the last answers land, then forget the warm-up.
                    stage = Stage::Measure {
                        id: *id,
                        from: now + Duration::from_secs(1),
                        sent: 0,
                    };
                    extension_stats::reset();
                    measuring.store(true, Relaxed);
                    passes_at_start = passes.load(Relaxed);
                    println!("bench: warmup_done");
                } else {
                    ctx.request_repaint_after(plan.period);
                }
            }
            Stage::Measure { id, from, sent } => {
                let due = *from + plan.period * (*sent as u32);
                if now >= due {
                    drag(state, *id, *sent);
                    *sent += 1;
                    ctx.request_repaint();
                }
                if *sent >= plan.steps {
                    let secs = now.saturating_duration_since(*from).as_secs_f64();
                    println!(
                        "bench: measured steps {} secs {secs:.3} passes {}",
                        plan.steps,
                        passes.load(Relaxed) - passes_at_start
                    );
                    measuring.store(false, Relaxed);
                    stage = Stage::Drain(now + Duration::from_secs(2));
                } else {
                    ctx.request_repaint_after(plan.period);
                }
            }
            Stage::Drain(until) => {
                if now >= *until {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    stage = Stage::Closed;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            Stage::Closed => {}
        }
    })
}

fn main() -> eframe::Result {
    let dir = PathBuf::from(env("BENCH_DIR").expect("BENCH_DIR"));
    let file = PathBuf::from(env("BENCH_EXTENSION").expect("BENCH_EXTENSION"));
    let python = PathBuf::from(env("BENCH_PYTHON").expect("BENCH_PYTHON"));
    let points: usize = env_num("BENCH_POINTS", 65_536);
    let hz: f64 = env_num("BENCH_HZ", 60.0);
    let (project, sheet, y, graph) = build_project(points);
    let plan = Plan {
        sheet,
        y,
        file,
        steps: env_num("BENCH_STEPS", 300),
        warmup: env_num("BENCH_WARMUP", 30),
        period: Duration::from_secs_f64(1.0 / hz),
    };
    println!(
        "bench: project points={points} hz={hz} steps={}",
        plan.steps
    );
    let session = Session::spawn(project, None).expect("session");
    let prefs_file = dir.join("preferences.json");
    std::fs::write(&prefs_file, "{}").expect("preferences");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        Preferences::load_from(Some(prefs_file)),
    )
    .expect("state");
    state.set_recovery_dir(Some(dir.join("recovery")));
    state.set_quit_without_prompt(true);
    state.set_extension_starter(Arc::new(
        PythonStarter::new(python, &dir.join("runtime"), dir.join("logs"))
            .expect("the Python child is written"),
    ));
    let passes = Arc::new(AtomicU64::new(0));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("extension bench")
            .with_inner_size([1100.0, 700.0]),
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration::default()
            .with_surface_config(eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY),
        ..Default::default()
    };
    let passes_for_app = Arc::clone(&passes);
    let measuring = Arc::new(AtomicBool::new(false));
    let pass_us = Arc::new(Mutex::new(Vec::new()));
    let (measuring_for_app, pass_us_for_app) = (Arc::clone(&measuring), Arc::clone(&pass_us));
    let outcome = eframe::run_native(
        "stokesforge-extension-bench",
        options,
        Box::new(move |cc| {
            cc.egui_ctx
                .set_fonts(stokesforge_render_egui::font_definitions());
            stokesforge_widgets::theme::install(&cc.egui_ctx);
            let mut app = stokesforge_app::app::StokesForgeApp::new(state);
            app.bench_open_graph(graph);
            let mut served = ServedApp::new(app, cc.egui_ctx.clone());
            served.set_pass_hook(pass_hook(
                plan,
                Arc::clone(&passes_for_app),
                Arc::clone(&measuring_for_app),
            ));
            Ok(Box::new(Bench {
                inner: served,
                passes: passes_for_app,
                measuring: measuring_for_app,
                pass_us: pass_us_for_app,
            }))
        }),
    );
    println!("bench: root_passes_total {}", passes.load(Relaxed));
    let mut pass_us = pass_us.lock().clone();
    pass_us.sort_unstable();
    if !pass_us.is_empty() {
        let at = |p: f64| {
            pass_us[((pass_us.len() as f64 * p).ceil() as usize).clamp(1, pass_us.len()) - 1]
        };
        println!(
            "bench: measured_pass_us n {} p50 {} p95 {} max {}",
            pass_us.len(),
            at(0.5),
            at(0.95),
            pass_us[pass_us.len() - 1]
        );
    }
    let _ = session.shutdown();
    outcome
}
