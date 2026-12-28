//! Test helpers of `src/app/` that need the shell (#128, #669): the benches
//! (`bench`) mount a `StokesForgeApp`, `script_python` and `caret_row` read its
//! state. The generic helpers (`context`, `frame_of`, `image`, `texts`…) live in
//! `stokesforge-ui-testkit`, shared with the widget kit.

use eframe::egui;

/// A root and one detached graph window driven the way eframe drives them:
/// root passes through [`eframe::App::ui`], window passes through the callback
/// the root published. A pass is fed its own focus, size and events, which is
/// what the rules about dialogs, bands and keys depend on (#472).
pub(super) mod bench {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;

    use eframe::egui;
    use eframe::App as _;
    use stokesforge_app_state::state::{Action, AppState, PlotSettingsTab};
    use stokesforge_core::NodeId;
    use stokesforge_session::Session;

    use super::super::graph_window::tests::plotted_graph;
    use super::super::server::AppSlot;
    use super::super::tab::Tab;
    use super::super::StokesForgeApp;

    type Callback = Arc<dyn Fn(&mut egui::Ui) + Sync + Send>;

    /// What one pass is fed with.
    #[derive(Clone)]
    pub(in crate::app) struct Pass {
        pub(in crate::app) events: Vec<egui::Event>,
        pub(in crate::app) focused: bool,
        pub(in crate::app) dt: f64,
        pub(in crate::app) size: egui::Vec2,
        /// What the OS says about the window (rectangles, monitor, maximised);
        /// the parent and the focus are the bench's.
        pub(in crate::app) info: egui::ViewportInfo,
        /// Files dropped on the window during this pass.
        pub(in crate::app) dropped: Vec<Arc<dyn egui::DroppedFile + Send + Sync>>,
        /// Files hovering the window during this pass.
        hovered: Vec<egui::HoveredFile>,
    }

    impl Pass {
        /// A root pass: not focused (a detached window is), 50 ms later.
        pub(in crate::app) fn root() -> Self {
            Self {
                events: Vec::new(),
                focused: false,
                dt: 0.05,
                size: egui::vec2(1400.0, 900.0),
                info: egui::ViewportInfo::default(),
                dropped: Vec::new(),
                hovered: Vec::new(),
            }
        }

        /// A window pass: focused.
        pub(in crate::app) fn child() -> Self {
            Self {
                focused: true,
                ..Self::root()
            }
        }

        pub(in crate::app) fn events(mut self, events: Vec<egui::Event>) -> Self {
            self.events = events;
            self
        }

        pub(in crate::app) fn focused(mut self, focused: bool) -> Self {
            self.focused = focused;
            self
        }

        pub(in crate::app) fn size(mut self, width: f32, height: f32) -> Self {
            self.size = egui::vec2(width, height);
            self
        }

        /// Files dropped on the window during this pass.
        pub(in crate::app) fn dropped(
            mut self,
            files: Vec<Arc<dyn egui::DroppedFile + Send + Sync>>,
        ) -> Self {
            self.dropped = files;
            self
        }

        /// The window's OS-reported state for this pass.
        pub(in crate::app) fn info(mut self, info: egui::ViewportInfo) -> Self {
            self.info = info;
            self
        }

        /// Files hovering the window during this pass.
        pub(in crate::app) fn hovering(mut self, files: usize) -> Self {
            self.hovered = vec![egui::HoveredFile::default(); files];
            self
        }

        pub(in crate::app) fn dt(mut self, dt: f64) -> Self {
            self.dt = dt;
            self
        }
    }

    pub(in crate::app) struct Bench {
        pub(in crate::app) session: Session,
        /// The application behind its lock, as the binary runs it: the passes of
        /// the windows lock it themselves (#475).
        pub(in crate::app) app: AppSlot,
        pub(in crate::app) ctx: egui::Context,
        frame: eframe::Frame,
        callbacks: HashMap<egui::ViewportId, Callback>,
        time: f64,
        /// The window that has the keyboard, as the root sees it.
        focused_child: Option<egui::ViewportId>,
        /// Ids of removed windows that the root's input still lists, as an
        /// empty entry (the late echo measured by the probe of #475).
        pub(in crate::app) stale: Vec<egui::ViewportId>,
        pub(in crate::app) graph: NodeId,
        pub(in crate::app) tab: Tab,
        /// The folder of the project file of [`Bench::with_every_window`].
        pub(in crate::app) dir: Option<tempfile::TempDir>,
    }

    /// The windows a [`Bench::with_every_window`] detaches (#459).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in crate::app) enum Window {
        Graph,
        Book,
        ProjectManager,
        ObjectManager,
        Console,
    }

    impl Window {
        pub(in crate::app) const ALL: [Window; 5] = [
            Window::Graph,
            Window::Book,
            Window::ProjectManager,
            Window::ObjectManager,
            Window::Console,
        ];
    }

    impl Bench {
        /// A project with one graph, detached and not yet painted.
        pub(in crate::app) fn new() -> Self {
            Self::with_graph(true)
        }

        /// The same project with the graph still a floating window of the root,
        /// to be detached by the test.
        pub(in crate::app) fn floating_graph() -> Self {
            Self::with_graph(false)
        }

        fn with_graph(detached: bool) -> Self {
            let (session, graph) = plotted_graph();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            let tab = Tab::Graph(graph);
            if detached {
                app.detach_tab(tab);
            }
            Self::from_app(session, app, graph)
        }

        /// A bench on `app`, whose "main" graph is `graph` (the one
        /// [`Self::child`] and [`Self::tab`] stand for). Nothing is detached or
        /// painted yet.
        pub(in crate::app) fn from_app(
            session: Session,
            app: StokesForgeApp,
            graph: NodeId,
        ) -> Self {
            let tab = Tab::Graph(graph);
            let app = AppSlot::new(app);
            let ctx = egui::Context::default();
            ctx.set_embed_viewports(false);
            ctx.set_fonts(stokesforge_render_egui::font_definitions());
            stokesforge_widgets::theme::install(&ctx);
            egui_extras::install_image_loaders(&ctx);
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            Self {
                session,
                app,
                ctx,
                frame: eframe::Frame::_new_kittest(),
                callbacks: HashMap::new(),
                time: 0.0,
                focused_child: None,
                stale: Vec::new(),
                graph,
                tab,
                dir: None,
            }
        }

        /// The project with the first workbook detached into its own window
        /// (the graph stays a floating window), not yet painted (#475, L2).
        pub(in crate::app) fn with_detached_book() -> Self {
            let (session, graph) = plotted_graph();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let mut app = StokesForgeApp::new(state);
            let book = Tab::Book(app.state.books()[0].0);
            app.open_tab(book);
            app.detach_tab(book);
            Self::from_app(session, app, graph)
        }

        /// The viewport of the detached workbook of [`Self::with_detached_book`]
        /// and [`Self::with_every_window`].
        pub(in crate::app) fn book_id(&self) -> egui::ViewportId {
            egui::ViewportId::from_hash_of(Tab::Book(self.book()))
        }

        /// [`Self::start`] for the detached workbook.
        pub(in crate::app) fn start_book(&mut self) {
            self.root(Pass::root());
            let id = self.book_id();
            for _ in 0..3 {
                self.child_in(id, Pass::child());
            }
        }

        /// The same project, saved in a file of its own, with the workbook, the
        /// three panels and the graph all detached (#459).
        pub(in crate::app) fn with_every_window() -> Self {
            let mut bench = Self::new();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("keys.stf").to_string_lossy().into_owned();
            let state = AppState::new(bench.session.handle(), path).unwrap();
            let graph = bench.graph;
            let mut app = StokesForgeApp::new(state);
            let book = app.state.books()[0].0;
            for tab in [Tab::Graph(graph), Tab::Book(book)] {
                if !app.floating_tabs.contains(&tab) {
                    app.floating_tabs.push(tab);
                }
                app.detach_tab(tab);
            }
            app.detach_project_manager();
            app.state.set_object_manager_open_for_test(true);
            app.om_detached = true;
            app.detach_script_console();
            bench.app = AppSlot::new(app);
            bench.dir = Some(dir);
            bench
        }

        /// The same saved project as [`Self::with_every_window`], but the
        /// workbook stays docked in the root (a floating window of the main
        /// window) and nothing is detached (#518): the twin to play the same
        /// keys docked and detached.
        pub(in crate::app) fn with_docked_workbook() -> Self {
            let mut bench = Self::new();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("keys.stf").to_string_lossy().into_owned();
            let state = AppState::new(bench.session.handle(), path).unwrap();
            let mut app = StokesForgeApp::new(state);
            let book = app.state.books()[0].0;
            app.open_tab(Tab::Book(book));
            bench.app = AppSlot::new(app);
            bench.dir = Some(dir);
            bench
        }

        /// A few root passes: the workbook is painted docked.
        pub(in crate::app) fn start_docked(&mut self) {
            for _ in 0..4 {
                self.root(Pass::root().focused(true));
            }
        }

        pub(in crate::app) fn path(&self) -> std::path::PathBuf {
            self.dir.as_ref().unwrap().path().join("keys.stf")
        }

        pub(in crate::app) fn book(&self) -> NodeId {
            self.app.state.books()[0].0
        }

        pub(in crate::app) fn id_of(&self, window: Window) -> egui::ViewportId {
            match window {
                Window::Graph => egui::ViewportId::from_hash_of(self.tab),
                Window::Book => egui::ViewportId::from_hash_of(Tab::Book(self.book())),
                Window::ProjectManager => {
                    egui::ViewportId::from_hash_of("stokesforge_project_manager_window")
                }
                Window::ObjectManager => {
                    egui::ViewportId::from_hash_of("stokesforge_object_manager_window")
                }
                Window::Console => egui::ViewportId::from_hash_of("stokesforge_script_window"),
            }
        }

        pub(in crate::app) fn child_id(&self) -> egui::ViewportId {
            egui::ViewportId::from_hash_of(self.tab)
        }

        fn raw(&mut self, pass: Pass, id: egui::ViewportId) -> egui::RawInput {
            self.time += pass.dt;
            let info = pass.info.clone();
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, pass.size)),
                time: Some(self.time),
                events: pass.events,
                dropped_files: pass.dropped,
                hovered_files: pass.hovered,
                focused: pass.focused,
                viewport_id: id,
                ..Default::default()
            };
            if id != egui::ViewportId::ROOT {
                raw.viewports.insert(
                    id,
                    egui::ViewportInfo {
                        parent: Some(egui::ViewportId::ROOT),
                        focused: Some(pass.focused),
                        ..info
                    },
                );
            } else {
                // The root sees the focus of the windows, as eframe reports it.
                for window in self.callbacks.keys().chain(&self.stale) {
                    raw.viewports.insert(
                        *window,
                        egui::ViewportInfo {
                            parent: Some(egui::ViewportId::ROOT),
                            focused: Some(self.focused_child == Some(*window)),
                            ..Default::default()
                        },
                    );
                }
            }
            raw
        }

        /// One pass of the root.
        pub(in crate::app) fn root(&mut self, pass: Pass) -> egui::FullOutput {
            let raw = self.raw(pass, egui::ViewportId::ROOT);
            let Self {
                app, frame, ctx, ..
            } = self;
            // As `ServedApp::ui`: the windows are published after `ui`, with the
            // lock released, and the pass takes it again for the test.
            app.defer_viewport_publication();
            let mut output = ctx.run_ui(raw, |ui| {
                app.ui(ui, frame);
                let pending = app.take_pending_viewports();
                app.release();
                super::super::window_detach::publish_viewports(ui.ctx(), pending);
                app.acquire();
            });
            output.textures_delta.clear();
            for (id, viewport) in &output.viewport_output {
                if let Some(callback) = &viewport.viewport_ui_cb {
                    self.callbacks.insert(*id, callback.clone());
                }
            }
            output
        }

        /// One pass of the detached graph window.
        pub(in crate::app) fn child(&mut self, pass: Pass) -> egui::FullOutput {
            self.child_in(self.child_id(), pass)
        }

        /// One pass of the detached window `id`.
        pub(in crate::app) fn child_in(
            &mut self,
            id: egui::ViewportId,
            pass: Pass,
        ) -> egui::FullOutput {
            self.child_with(id, pass, |_| {})
        }

        /// [`Self::child_in`], with `inside` run first, inside that window's pass
        /// (a request made from the window to the context).
        pub(in crate::app) fn child_with(
            &mut self,
            id: egui::ViewportId,
            pass: Pass,
            inside: impl FnOnce(&egui::Context),
        ) -> egui::FullOutput {
            self.focused_child = pass.focused.then_some(id);
            let raw = self.raw(pass, id);
            let callback = self
                .callbacks
                .get(&id)
                .expect("the root published it")
                .clone();
            // The window locks the application itself: the test lets go of it
            // for the pass, as the root does between its own.
            self.app.release();
            let mut inside = Some(inside);
            let mut output = self.ctx.run_ui(raw, |ui| {
                if let Some(inside) = inside.take() {
                    inside(ui.ctx());
                }
                callback(ui)
            });
            self.app.acquire();
            output.textures_delta.clear();
            // What the window registered again in its pass is what egui keeps; a
            // window that stopped registering is gone from the output.
            match output.viewport_output.get(&id) {
                Some(viewport) => {
                    if let Some(callback) = &viewport.viewport_ui_cb {
                        self.callbacks.insert(id, callback.clone());
                    }
                }
                None => {
                    self.callbacks.remove(&id);
                }
            }
            output
        }

        /// The first passes: the root publishes the window, the window paints.
        pub(in crate::app) fn start(&mut self) {
            self.root(Pass::root());
            for _ in 0..3 {
                self.child(Pass::child());
            }
        }

        /// [`Self::start`] for every window of [`Self::with_every_window`].
        pub(in crate::app) fn start_every_window(&mut self) {
            self.root(Pass::root());
            for _ in 0..4 {
                for window in Window::ALL {
                    self.child_in(self.id_of(window), Pass::child());
                }
                self.root(Pass::root());
            }
        }

        /// Has the root published a window `id` that still registers itself?
        pub(in crate::app) fn has_window(&self, id: egui::ViewportId) -> bool {
            self.callbacks.contains_key(&id)
        }

        /// [`Self::act_in_window`] for the window `id`.
        pub(in crate::app) fn act_in(&mut self, id: egui::ViewportId, action: Action) {
            let ctx = self.ctx.clone();
            self.app
                .apply_pass_actions(&ctx, id, Vec::new(), vec![action], false);
        }

        /// The detached graph window produces `action` this pass: applied at once
        /// by the same function as its pass (`apply_pass_actions`), without
        /// painting a gesture.
        pub(in crate::app) fn act_in_window(&mut self, action: Action) {
            let id = self.child_id();
            let ctx = self.ctx.clone();
            self.app
                .apply_pass_actions(&ctx, id, Vec::new(), vec![action], false);
        }

        pub(in crate::app) fn open_plot_settings(&self) -> Action {
            Action::OpenPlotSettings {
                graph: self.graph,
                tab: PlotSettingsTab::Graph,
                axis: None,
                section: None,
            }
        }

        pub(in crate::app) fn finish(self) {
            drop(self.app);
            drop(self.dir);
            self.session.shutdown().unwrap();
        }
    }

    /// The repaint delay a pass asked for one viewport.
    pub(in crate::app) fn delay(output: &egui::FullOutput, id: egui::ViewportId) -> Duration {
        output.viewport_output[&id].repaint_delay
    }
}

/// Chooses the interpreter of the tests that run a script (#639): the console
/// runs in an out-of-process Python, here the fixed one of
/// `STOKESFORGE_SCRIPT_PYTHON` (no uv, no network), its runtime files and logs
/// under a scratch profile. `false`: there is none, the test returns, unless
/// `STOKESFORGE_REQUIRE_PYTHON=1` (CI), where it fails.
pub(super) fn script_python() -> bool {
    use std::sync::OnceLock;
    static PROFILE: OnceLock<tempfile::TempDir> = OnceLock::new();
    let found = std::env::var_os("STOKESFORGE_SCRIPT_PYTHON")
        .map(std::path::PathBuf::from)
        .is_some_and(|path| path.is_absolute() && path.is_file());
    if !found {
        assert!(
            std::env::var_os("STOKESFORGE_REQUIRE_PYTHON").is_none_or(|value| value != "1"),
            "no interpreter, and STOKESFORGE_REQUIRE_PYTHON=1 forbids skipping \
             (set STOKESFORGE_SCRIPT_PYTHON to an absolute path)"
        );
        eprintln!("SKIPPED: no interpreter (set STOKESFORGE_SCRIPT_PYTHON)");
        return false;
    }
    PROFILE.get_or_init(|| {
        let dir = tempfile::tempdir().expect("scratch profile");
        std::env::set_var("STOKESFORGE_CONFIG_DIR", dir.path());
        dir
    });
    true
}

/// The painted row holding the char `typed` (a marker the test typed at the
/// caret), as (top, bottom) on the screen: where the caret is, to tell whether
/// a scroll area brought it into view with the smallest scroll (#675).
pub(super) fn caret_row(output: &egui::FullOutput, typed: char) -> (f32, f32) {
    output
        .shapes
        .iter()
        .find_map(|painted| match &painted.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains(typed) => {
                shape.galley.rows.iter().find_map(|row| {
                    let text: String = row.glyphs.iter().map(|glyph| glyph.chr).collect();
                    text.contains(typed).then(|| {
                        (
                            shape.pos.y + row.rect().min.y,
                            shape.pos.y + row.rect().max.y,
                        )
                    })
                })
            }
            _ => None,
        })
        .expect("the typed row is painted")
}
