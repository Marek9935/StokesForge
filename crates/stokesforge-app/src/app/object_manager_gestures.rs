//! The Object Manager under the gesture table of the multi-selection lists
//! (#705): the real panel body (`object_manager_body`) in a live shell, its
//! requests and actions run the way the shell runs them. The Series list of
//! Graph Properties runs the same table
//! (`stokesforge_ui_testkit::list_gestures`).

use eframe::egui;
use egui_kittest::kittest::Queryable;
use stokesforge_app_state::object_drag::group_order;
use stokesforge_app_state::object_manager::group_title;
use stokesforge_app_state::state::AppState;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_render_egui::ObjectRef;
use stokesforge_ui_testkit::list_gestures::{self, Gesture, Kind, ListSurface, ROWS};

use super::tab::Tab;
use super::StokesForgeApp;

/// The shell and its graph, painted as the Object Manager.
struct Shell {
    app: StokesForgeApp,
    graph: NodeId,
}

/// A list of `ROWS` single curves "S0".. or `ROWS` groups "G0.." of two curves.
fn project_of(kind: Kind) -> (Project, NodeId) {
    let mut project = Project::new("Objects").unwrap();
    let root = project.root();
    let mut panel = PanelSpec::default();
    let series = |name: String, group: Option<u32>| {
        let mut series = SeriesSpec::new(NodeId::from_raw(900));
        series.name = name;
        series.group = group;
        series
    };
    match kind {
        Kind::Curve => {
            for row in 0..ROWS {
                panel.series.push(series(format!("S{row}"), None));
            }
        }
        Kind::Group => {
            for row in 0..ROWS {
                for member in ["a", "b"] {
                    panel
                        .series
                        .push(series(format!("s{row}{member}"), Some(row as u32 + 1)));
                }
            }
            for row in 0..ROWS {
                assert!(panel.rename_group(row as u32 + 1, &format!("G{row}")));
            }
        }
    }
    let graph = project
        .add_graph(root, None, PlotSpec::default().with_panels(panel))
        .unwrap();
    (project, graph)
}

struct ObjectManagerSurface {
    kind: Kind,
    session: Option<stokesforge_session::Session>,
    harness: Option<egui_kittest::Harness<'static, Shell>>,
    /// Where the pointer is held by a [`Gesture::Hold`], until the release.
    holding: Option<egui::Pos2>,
}

impl ObjectManagerSurface {
    fn new() -> Self {
        Self {
            kind: Kind::Curve,
            session: None,
            harness: None,
            holding: None,
        }
    }

    /// The row labelled `from` grabbed and taken onto the top of the label
    /// `onto`; the pointer's place is returned.
    fn grab_and_hover(&mut self, from: &str, onto: &str) -> egui::Pos2 {
        let harness = self.harness();
        let start = harness.get_by_label(from).rect().center();
        harness.hover_at(start);
        harness.step();
        harness.drag_at(start);
        harness.step();
        harness.hover_at(start + egui::vec2(14.0, 0.0));
        harness.step();
        harness.hover_at(start + egui::vec2(20.0, 0.0));
        harness.step();
        // The target is read once: the list reorders under the pointer.
        let rect = harness.get_by_label(onto).rect();
        let to = egui::pos2(rect.center().x, rect.top() + 1.0);
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        to
    }

    fn harness(&mut self) -> &mut egui_kittest::Harness<'static, Shell> {
        self.harness.as_mut().expect("opened")
    }

    fn label(&self, row: usize) -> String {
        match self.kind {
            Kind::Curve => format!("S{row}"),
            Kind::Group => format!("G{row}"),
        }
    }

    /// Frames that let egui forget the last click: two clicks in a row on one
    /// spot would be a double-click.
    fn settle(&mut self) {
        for _ in 0..40 {
            self.harness().step();
        }
    }

    fn spec(&mut self) -> PlotSpec {
        let shell = self.harness().state();
        stokesforge_core::compose::current_plot_spec(shell.app.state.tree(), shell.graph).unwrap()
    }

    /// The number of a row, from its name ("S3", "G3").
    fn row_of(name: &str) -> usize {
        name[1..].parse().expect("a row name")
    }
}

impl ListSurface for ObjectManagerSurface {
    fn name(&self) -> &'static str {
        "Object Manager"
    }

    fn open(&mut self, kind: Kind) {
        self.kind = kind;
        self.holding = None;
        if let Some(session) = self.session.take() {
            self.harness = None;
            session.shutdown().unwrap();
        }
        let (project, graph) = project_of(kind);
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let app = StokesForgeApp::new(state);
        let mut harness = egui_kittest::Harness::builder()
            .with_step_dt(0.25)
            .with_size(egui::vec2(420.0, 900.0))
            .build_ui_state(
                |ui, shell: &mut Shell| {
                    let ctx = ui.ctx().clone();
                    let mut actions = Vec::new();
                    shell.app.object_manager_body(
                        ui,
                        &ctx,
                        Some(Tab::Graph(shell.graph)),
                        &mut actions,
                        None,
                    );
                    for action in actions {
                        shell.app.dispatch_action(&ctx, action);
                    }
                },
                Shell { app, graph },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        self.session = Some(session);
        self.harness = Some(harness);
    }

    fn act(&mut self, gesture: Gesture) {
        match gesture {
            Gesture::Click { row, shift, ctrl } => {
                let modifiers = egui::Modifiers {
                    shift,
                    command: ctrl,
                    ctrl,
                    ..egui::Modifiers::NONE
                };
                let label = self.label(row);
                self.harness()
                    .get_by_label(&label)
                    .click_modifiers(modifiers);
                self.harness().run();
            }
            Gesture::Drag { row, onto } | Gesture::Hold { row, onto } => {
                let (from, onto) = (self.label(row), self.label(onto));
                let to = self.grab_and_hover(&from, &onto);
                if matches!(gesture, Gesture::Hold { .. }) {
                    self.holding = Some(to);
                    return;
                }
                self.harness().drop_at(to);
                self.harness().run();
            }
            Gesture::DragToEnd { row } => {
                // The pointer goes down the list, over every row still drawn,
                // as a hand does, before it reaches the end.
                let from = self.label(row);
                let end = stokesforge_app_state::tr!("object-drag-end");
                self.grab_and_hover(&from, &from);
                for next in 0..ROWS {
                    let label = self.label(next);
                    let harness = self.harness();
                    let Some(node) = harness.query_by_label(&label) else {
                        continue;
                    };
                    let rect = node.rect();
                    harness.hover_at(egui::pos2(rect.center().x, rect.top() + 1.0));
                    harness.step();
                }
                let rect = self.harness().get_by_label(&end).rect();
                let to = egui::pos2(rect.center().x, rect.top() + 1.0);
                for _ in 0..3 {
                    self.harness().hover_at(to);
                    self.harness().step();
                }
                self.harness().drop_at(to);
                self.harness().run();
            }
            Gesture::HoverOn { onto } => {
                let onto = self.label(onto);
                let harness = self.harness();
                let rect = harness.get_by_label(&onto).rect();
                let to = egui::pos2(rect.center().x, rect.top() + 1.0);
                for _ in 0..3 {
                    harness.hover_at(to);
                    harness.step();
                }
                self.holding = Some(to);
                return;
            }
            Gesture::Cancel => {
                let to = self.holding.take().expect("a held pointer");
                self.harness().key_press(egui::Key::Escape);
                self.harness().step();
                self.harness().drop_at(to);
                self.harness().run();
            }
            Gesture::Release => {
                let to = self.holding.take().expect("a held pointer");
                self.harness().drop_at(to);
                self.harness().run();
            }
            Gesture::MoveUp | Gesture::MoveDown => {
                let key = if gesture == Gesture::MoveUp {
                    egui::Key::ArrowUp
                } else {
                    egui::Key::ArrowDown
                };
                self.harness()
                    .key_press_modifiers(egui::Modifiers::CTRL, key);
                self.harness().run();
            }
        }
        self.settle();
    }

    fn selection(&mut self) -> Vec<usize> {
        let spec = self.spec();
        let shell = self.harness().state();
        let set = shell
            .app
            .read_graph_view(shell.graph, |view| view.selected_object_set())
            .unwrap();
        let mut rows: Vec<usize> = set
            .into_iter()
            .filter_map(|object| match object {
                ObjectRef::Series(series) => spec.series_at(series).map(|s| &s.name).cloned(),
                ObjectRef::Group(group) => Some(group_title(&spec.panels[0], group.group)),
                _ => None,
            })
            .map(|name| Self::row_of(&name))
            .collect();
        rows.sort_unstable();
        rows
    }

    fn order(&mut self) -> Vec<usize> {
        if self.holding.is_some() {
            // In the middle of a drag the model has not changed: the order is
            // the one the rows are painted in, the floating row included and
            // the rows grabbed along left out.
            let mut rows: Vec<(f32, usize)> = (0..ROWS)
                .filter_map(|row| {
                    let label = self.label(row);
                    let y = self.harness().query_by_label(&label)?.rect().center().y;
                    Some((y, row))
                })
                .collect();
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            return rows.into_iter().map(|(_, row)| row).collect();
        }
        let spec = self.spec();
        let panel = &spec.panels[0];
        match self.kind {
            Kind::Curve => panel
                .series
                .iter()
                .map(|series| Self::row_of(&series.name))
                .collect(),
            Kind::Group => group_order(panel)
                .into_iter()
                .map(|id| Self::row_of(&group_title(panel, id)))
                .collect(),
        }
    }

    fn badge(&mut self) -> Option<String> {
        use egui_kittest::kittest::Queryable;
        (1..ROWS)
            .map(|count| stokesforge_app_state::tr!("object-drag-badge", count = count))
            .find(|text| self.harness().query_by_label(text).is_some())
    }
}

/// The whole table on the Object Manager. Witness: the click rule of the
/// Object Manager changed (Shift read as a plain click): the Shift rows fail
/// here and, the rule being shared, on the Series list too.
#[test]
fn the_object_manager_answers_the_gesture_table() {
    let mut surface = ObjectManagerSurface::new();
    list_gestures::run_table(&mut surface);
    if let Some(session) = surface.session.take() {
        surface.harness = None;
        session.shutdown().unwrap();
    }
}
