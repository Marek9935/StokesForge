//! The panel of an open extension (#617): **one drawing of the content, two
//! places**.
//!
//! [`panel_contents`] draws the Data row(s), the controls the extension
//! declared and the footer. It reads an [`ExtensionView`] (what
//! `AppState::extension_view` says, nothing more) and pushes `Action::Extension*`;
//! it decides nothing. The two places only add their frame:
//!
//! - a **free window** in the main window ([`StokesForgeApp::show_extension_windows`]),
//!   painted through `show_floating_window` like the content windows, from a
//!   list of its own: it is **not** a [`Tab`](super::tab::Tab) (every `Tab` is a
//!   node window persisted in the `.stf`; an extension is a tool, never saved),
//!   and it stays out of `sync_floating_tabs_order_to_top_layer`;
//! - a **band** at the right of a graph ([`paint_bands`], called by
//!   `graph_view_contents`), so the floating, maximised and detached graphs all
//!   have it. Hidden in the Page Layout Mode. Several bands of one graph stack
//!   in the same strip.
//!
//! What a detached graph cannot reach (it serves itself from the shared
//! state) reaches it through the context: the root and each detached pass
//! [`publish`] the views and the preview tree, the band and the graph read
//! them with [`published`].

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui;

use stokesforge_app_state::extensions::{
    Availability, ExtensionId, ExtensionValue, ExtensionView, Place, StatusTone, WidgetView,
};
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;
use stokesforge_core::{NodeId, Tree};

use super::form::{choice, form, ChoiceOption};
use super::window_chrome::{
    floating_resize_handles, header_icon, show_floating_window, show_window_contents_bounded,
    window_header, HeaderPlacement, HEADER_ACTION_WIDTH, MIN_CONTENT_WINDOW_SIZE,
    WINDOW_CONTENT_MARGIN, WINDOW_HEADER_HEIGHT,
};
use super::StokesForgeApp;
use crate::icons::Icon;
use crate::slider_field::{number_events, slider_field, SliderEvent};
use crate::theme;

/// Width of a band, in points.
pub(super) const BAND_WIDTH: f32 = 300.0;

/// Width of a free window when it opens.
const WINDOW_WIDTH: f32 = 440.0;

/// Where the next free window opens, from the corner of the workspace, and
/// how far each one steps.
const CASCADE_START: f32 = 48.0;
const CASCADE_STEP: f32 = 28.0;

/// Length of the slider of a range, bounded so that the number field beside
/// it always fits.
const SLIDER_MIN: f32 = 80.0;
const SLIDER_MAX: f32 = 260.0;

// -- what the windows read -----------------------------------------------------

/// What every window reads of the extensions this pass: the views, and the
/// tree the graphs draw while a preview lives. Published in the egui context by
/// the root and by each detached pass, so a window that has no `AppState` of
/// its own paints the same.
#[derive(Clone, Default)]
pub(super) struct Published {
    /// One view per open extension, in the order they were opened.
    pub views: Arc<Vec<ExtensionView>>,
    /// Changes whenever the preview tree changes.
    pub generation: u64,
    /// The tree to draw in place of the snapshot's, if a preview lives.
    pub tree: Option<Arc<Tree>>,
}

fn published_id() -> egui::Id {
    egui::Id::new("stokesforge_extensions_published")
}

/// Publishes what the extensions show (once per pass, before any window
/// paints). Costs nothing while no extension is open.
pub(super) fn publish(ctx: &egui::Context, state: &AppState) {
    let ids = state.extension_ids();
    let published = if ids.is_empty() {
        Published::default()
    } else {
        let preview = state.data_previews();
        Published {
            views: Arc::new(
                ids.into_iter()
                    .filter_map(|id| state.extension_view(id))
                    .collect(),
            ),
            generation: preview.generation,
            tree: preview.tree,
        }
    };
    ctx.data_mut(|data| data.insert_temp(published_id(), published));
}

/// What [`publish`] published; nothing before the first pass of the root.
pub(super) fn published(ctx: &egui::Context) -> Published {
    ctx.data(|data| data.get_temp(published_id()))
        .unwrap_or_default()
}

/// The views attached to `graph`, in the order they were opened.
pub(super) fn bands_of(published: &Published, graph: NodeId) -> Vec<ExtensionView> {
    published
        .views
        .iter()
        .filter(|view| view.place == Place::Attached { graph })
        .cloned()
        .collect()
}

// -- the content ----------------------------------------------------------------

/// What the place around the panel knows and the panel does not.
pub(super) struct PanelEnv<'a> {
    /// The graph "Attach to Graph" would target (the active one), and whether
    /// that is possible.
    pub attach: &'a Availability,
    /// The graph of the active window, the target of Attach.
    pub graph: Option<NodeId>,
    /// The worksheet whose selection "Use Selection" reads.
    pub sheet: Option<NodeId>,
}

/// The widgets of a window or a band with no Attach target: an attached
/// panel never shows Attach.
const NO_ATTACH: Availability = Availability {
    enabled: false,
    reason: None,
};

/// The whole content of a panel: Data, the controls, the footer. The same code
/// for a free window and for a band.
pub(super) fn panel_contents(
    ui: &mut egui::Ui,
    view: &ExtensionView,
    env: &PanelEnv<'_>,
    actions: &mut Vec<Action>,
) {
    let attached = matches!(view.place, Place::Attached { .. });
    form(ui, ("stokesforge_extension_form", view.id.0), |form| {
        data_rows(form, view, env, attached, actions);
        for widget in &view.widgets {
            widget_row(form, view.id, widget, actions);
        }
    });
    footer(ui, view, env, attached, actions);
}

/// The Data row(s): the columns as text and "Use Selection" for a free panel;
/// the curves of the graph as a list for an attached one that has several.
fn data_rows(
    form: &mut super::form::Form<'_>,
    view: &ExtensionView,
    env: &PanelEnv<'_>,
    attached: bool,
    actions: &mut Vec<Action>,
) {
    if attached && view.curves.len() > 1 {
        let mut picked = view
            .curves
            .iter()
            .find(|curve| curve.selected)
            .map(|curve| curve.column);
        let options: Vec<ChoiceOption<Option<NodeId>>> = view
            .curves
            .iter()
            .map(|curve| ChoiceOption::new(Some(curve.column), curve.label.as_str()))
            .collect();
        let changed = form.row(view.data_label.as_str(), |ui| {
            choice(
                ui,
                ("stokesforge_extension_curves", view.id.0),
                &mut picked,
                &options,
            )
        });
        if let (true, Some(column)) = (changed, picked) {
            actions.push(Action::ExtensionChooseCurve {
                id: view.id,
                column,
            });
        }
        return;
    }
    for (row, input) in view.inputs.iter().enumerate() {
        let label = if input.label.is_empty() {
            view.data_label.as_str()
        } else {
            input.label.as_str()
        };
        form.row(label, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !attached && row == 0 {
                    let button = ui
                        .add_enabled(
                            env.sheet.is_some(),
                            egui::Button::new(view.use_selection_label.as_str()),
                        )
                        .on_hover_text(tr!("extension-use-selection", "hint"))
                        .on_disabled_hover_text(tr!("extension-use-selection-none"));
                    if let (true, Some(sheet)) = (button.clicked(), env.sheet) {
                        actions.push(Action::ExtensionUseSelection { id: view.id, sheet });
                    }
                }
                // Read only: the text is what the extension was given.
                let mut shown = input.text.as_str();
                ui.add(egui::TextEdit::singleline(&mut shown).desired_width(ui.available_width()));
            });
        });
    }
}

/// One control of the extension, as a row of the form. Buttons are not rows:
/// they go to the footer.
fn widget_row(
    form: &mut super::form::Form<'_>,
    id: ExtensionId,
    widget: &WidgetView,
    actions: &mut Vec<Action>,
) {
    match widget {
        WidgetView::Button { .. } => {}
        WidgetView::Text { text } => {
            form.field(|ui| {
                ui.label(theme::secondary_text(text.as_str()));
            });
        }
        WidgetView::Range {
            id: widget_id,
            label,
            min,
            max,
            step,
            value,
        } => {
            let quantity = quantities::extension(*min, *max, *step);
            let events = form.row(label.as_str(), |ui| {
                let room =
                    ui.available_width() - theme::FIELD_WIDTH_VALUE - ui.spacing().item_spacing.x;
                ui.spacing_mut().slider_width = room.clamp(SLIDER_MIN, SLIDER_MAX);
                slider_field(ui, (id.0, widget_id.as_str()), *value, &quantity).events
            });
            push_events(id, widget_id, events, actions);
        }
        WidgetView::Number {
            id: widget_id,
            label,
            min,
            max,
            value,
        } => {
            let quantity = quantities::extension(
                min.unwrap_or(f64::NEG_INFINITY),
                max.unwrap_or(f64::INFINITY),
                None,
            );
            let events = form.row(label.as_str(), |ui| {
                number_events(ui, (id.0, widget_id.as_str()), *value, &quantity).0
            });
            push_events(id, widget_id, events, actions);
        }
        WidgetView::List {
            id: widget_id,
            label,
            options,
            value,
        } => {
            let mut chosen = value.clone();
            let choices: Vec<ChoiceOption<String>> = options
                .iter()
                .map(|option| ChoiceOption::new(option.clone(), option.as_str()))
                .collect();
            let changed = form.row(label.as_str(), |ui| {
                choice(ui, (id.0, widget_id.as_str()), &mut chosen, &choices)
            });
            if changed {
                actions.push(Action::ExtensionSetValue {
                    id,
                    widget: widget_id.clone(),
                    value: ExtensionValue::Text(chosen),
                });
            }
        }
    }
}

/// What a gesture on a range or a number says, as the actions of the state.
fn push_events(id: ExtensionId, widget: &str, events: Vec<SliderEvent>, actions: &mut Vec<Action>) {
    for event in events {
        actions.push(match event {
            SliderEvent::Drag(value) => Action::ExtensionDrag {
                id,
                widget: widget.to_owned(),
                value: ExtensionValue::Number(value),
            },
            SliderEvent::Release => Action::ExtensionRelease(id),
            SliderEvent::SetValue(value) => Action::ExtensionSetValue {
                id,
                widget: widget.to_owned(),
                value: ExtensionValue::Number(value),
            },
            SliderEvent::CancelDrag => Action::ExtensionCancelDrag(id),
        });
    }
}

/// The footer: the extension's own buttons on the left, its status on the
/// right; below, what belongs to the panel itself (Update, Stop, Restart, Open
/// Log, Attach to Graph or Detach).
fn footer(
    ui: &mut egui::Ui,
    view: &ExtensionView,
    env: &PanelEnv<'_>,
    attached: bool,
    actions: &mut Vec<Action>,
) {
    ui.add_space(theme::SPACE_SECTION);
    ui.separator();
    ui.horizontal(|ui| {
        for widget in &view.widgets {
            let WidgetView::Button {
                id: widget_id,
                label,
                availability,
            } = widget
            else {
                continue;
            };
            let button = ui
                .add_enabled(availability.enabled, egui::Button::new(label.as_str()))
                .on_disabled_hover_text(availability.reason.clone().unwrap_or_default());
            if button.clicked() {
                actions.push(Action::ExtensionButton {
                    id: view.id,
                    widget: widget_id.clone(),
                });
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let status = egui::RichText::new(view.status.text.as_str());
            ui.label(match view.status.tone {
                StatusTone::Plain => status,
                StatusTone::Warning => status.color(theme::warning_color(ui.visuals().dark_mode)),
                StatusTone::Error => status.color(ui.visuals().error_fg_color),
            });
        });
    });
    ui.horizontal(|ui| {
        if view.update.enabled || view.status.tone == StatusTone::Warning {
            let button = ui
                .add_enabled(
                    view.update.enabled,
                    egui::Button::new(view.update_label.as_str()),
                )
                .on_hover_text(tr!("extension-update", "hint"))
                .on_disabled_hover_text(view.update.reason.clone().unwrap_or_default());
            if button.clicked() {
                actions.push(Action::ExtensionUpdate(view.id));
            }
        }
        if view.can_stop
            && ui
                .button(view.stop_label.as_str())
                .on_hover_text(tr!("extension-stop", "hint"))
                .clicked()
        {
            actions.push(Action::ExtensionStop(view.id));
        }
        if view.can_restart
            && ui
                .button(view.restart_label.as_str())
                .on_hover_text(tr!("extension-restart", "hint"))
                .clicked()
        {
            actions.push(Action::ExtensionRestart(view.id));
        }
        if let (StatusTone::Error, Some(log)) = (view.status.tone, view.log_path.as_ref()) {
            if ui
                .button(view.open_log_label.as_str())
                .on_hover_text(tr!("extension-open-log", "hint"))
                .clicked()
            {
                actions.push(Action::OpenFolder(log.clone()));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if attached {
                if ui
                    .button(view.detach_label.as_str())
                    .on_hover_text(tr!("extension-detach", "hint"))
                    .clicked()
                {
                    actions.push(Action::ExtensionDetach(view.id));
                }
            } else {
                let button = ui
                    .add_enabled(
                        env.attach.enabled,
                        egui::Button::new(view.attach_label.as_str()),
                    )
                    .on_hover_text(tr!("extension-attach", "hint"))
                    .on_disabled_hover_text(env.attach.reason.clone().unwrap_or_default());
                if let (true, Some(graph)) = (button.clicked(), env.graph) {
                    actions.push(Action::ExtensionAttach { id: view.id, graph });
                }
            }
        });
    });
}

// -- the band ----------------------------------------------------------------------

/// Paints the bands of one graph in `strip`, stacked in a single column: a
/// title row with the cross, then the panel. A band acts through `actions`
/// like any other part of the graph window (a detached graph applies them in
/// its own pass).
pub(super) fn paint_bands(
    ui: &mut egui::Ui,
    strip: egui::Rect,
    views: &[ExtensionView],
    actions: &mut Vec<Action>,
) {
    let mut band_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    band_ui.set_clip_rect(ui.clip_rect().intersect(strip));
    band_ui
        .painter()
        .rect_filled(strip, 0.0, band_ui.visuals().panel_fill);
    band_ui.painter().vline(
        strip.left(),
        strip.y_range(),
        band_ui.visuals().widgets.noninteractive.bg_stroke,
    );
    let inner = strip.shrink2(egui::vec2(
        f32::from(WINDOW_CONTENT_MARGIN.left),
        theme::SPACE_ITEM,
    ));
    let mut content = band_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    content.set_clip_rect(band_ui.clip_rect().intersect(strip));
    theme::page_scroll_area()
        .id_salt("stokesforge_extension_band")
        .show(&mut content, |ui| {
            for view in views {
                band_contents(ui, view, actions);
            }
        });
}

/// One band: its title and cross, then [`panel_contents`].
fn band_contents(ui: &mut egui::Ui, view: &ExtensionView, actions: &mut Vec<Action>) {
    let base = egui::Id::new(("stokesforge_extension_band_header", view.id.0));
    ui.horizontal(|ui| {
        ui.label(theme::bold(view.title.as_str()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(HEADER_ACTION_WIDTH, WINDOW_HEADER_HEIGHT * 0.75),
                egui::Sense::hover(),
            );
            if header_icon(
                ui,
                base,
                "close",
                rect,
                Icon::Close,
                &tr!("window-header-close"),
            ) {
                actions.push(Action::ExtensionClose(view.id));
            }
        });
    });
    panel_contents(
        ui,
        view,
        &PanelEnv {
            attach: &NO_ATTACH,
            graph: None,
            sheet: None,
        },
        actions,
    );
    ui.add_space(theme::SPACE_SECTION);
}

// -- the free windows ---------------------------------------------------------------

/// Where each free window is: the list of the main window, apart from the tabs.
#[derive(Default)]
pub(super) struct Windows {
    geometry: HashMap<ExtensionId, Geometry>,
}

/// The rectangle of a window, in screen coordinates, and the height its
/// content measured last frame.
struct Geometry {
    position: egui::Pos2,
    size: egui::Vec2,
    content_height: f32,
}

/// Identifier of the window layer of an extension.
fn window_id(id: ExtensionId) -> egui::Id {
    egui::Id::new(("stokesforge_extension_window", id.0))
}

impl StokesForgeApp {
    /// Paints the free windows over the workspace and queues what they say.
    /// `viewport` is the rectangle the workspace occupies; `graph` the graph
    /// of the active window (Attach targets it), `sheet` the worksheet whose
    /// selection Use Selection reads.
    pub(super) fn show_extension_windows(
        &mut self,
        ctx: &egui::Context,
        viewport: egui::Rect,
        graph: Option<NodeId>,
        sheet: Option<NodeId>,
        actions: &mut Vec<Action>,
    ) {
        let ids = self.state.extension_ids();
        self.extension_windows
            .geometry
            .retain(|id, _| ids.contains(id));
        let front = self.state.take_extension_to_front();
        for id in ids {
            let Some(view) = self.state.extension_view(id) else {
                continue;
            };
            if view.place != Place::Free {
                continue;
            }
            let attach = self.state.extension_attach_availability(id, graph);
            let windows = &mut self.extension_windows.geometry;
            let rank = windows.len();
            let geometry = windows.entry(id).or_insert_with(|| {
                let step = CASCADE_STEP * (rank % 8) as f32;
                Geometry {
                    position: viewport.min + egui::vec2(CASCADE_START + step, CASCADE_START + step),
                    size: egui::vec2(WINDOW_WIDTH, 220.0),
                    content_height: 0.0,
                }
            });
            if front == Some(id) {
                ctx.move_to_top(egui::LayerId::new(
                    super::window_chrome::FLOATING_WINDOW_ORDER,
                    window_id(id),
                ));
            }
            let env = PanelEnv {
                attach: &attach,
                graph,
                sheet,
            };
            show_window(ctx, viewport, &view, &env, geometry, actions);
        }
    }
}

/// One free window, through `show_floating_window` (never a raw
/// `egui::Window`).
fn show_window(
    ctx: &egui::Context,
    viewport: egui::Rect,
    view: &ExtensionView,
    env: &PanelEnv<'_>,
    geometry: &mut Geometry,
    actions: &mut Vec<Action>,
) {
    let id = window_id(view.id);
    // The height follows the content (measured last frame), within the view.
    let frame = super::window_chrome::floating_window_frame(&ctx.global_style());
    let chrome = WINDOW_HEADER_HEIGHT + frame.inner_margin.sum().y + 3.0 * theme::SPACE_SECTION;
    if geometry.content_height > 0.0 {
        geometry.size.y = (geometry.content_height + chrome).clamp(
            MIN_CONTENT_WINDOW_SIZE.y,
            viewport.height().max(MIN_CONTENT_WINDOW_SIZE.y),
        );
    }
    geometry.size.x = geometry.size.x.max(MIN_CONTENT_WINDOW_SIZE.x);
    // Never lost: at least the title bar stays inside the workspace.
    geometry.position.x = geometry.position.x.clamp(
        viewport.left() - geometry.size.x + HEADER_ACTION_WIDTH * 3.0,
        viewport.right() - HEADER_ACTION_WIDTH * 3.0,
    );
    geometry.position.y = geometry
        .position
        .y
        .clamp(viewport.top(), viewport.bottom() - WINDOW_HEADER_HEIGHT);
    let window_rect = egui::Rect::from_min_size(geometry.position, geometry.size);
    let is_active = ctx.top_layer_id().is_some_and(|top| top.id == id);

    let mut header = super::window_chrome::WindowHeaderActions::default();
    let mut measured = geometry.content_height;
    let mut position = geometry.position;
    let mut size = geometry.size;
    let shown = show_floating_window(
        ctx,
        id,
        window_rect,
        viewport,
        is_active,
        |ui| {
            header = window_header(ui, id, &view.title, None, false, HeaderPlacement::Floating);
            show_window_contents_bounded(ui, |ui| {
                theme::page_scroll_area()
                    .id_salt(("stokesforge_extension_scroll", view.id.0))
                    .show(ui, |ui| {
                        panel_contents(ui, view, env, actions);
                        measured = ui.min_rect().height();
                    });
            });
        },
        |ui, rect| {
            floating_resize_handles(ui, id, rect, &mut position, &mut size);
        },
    );
    if shown.is_none() {
        return;
    }
    geometry.position = position;
    // Only the width is the user's: the height follows the content.
    geometry.size.x = size.x;
    if (measured - geometry.content_height).abs() > 0.5 {
        geometry.content_height = measured;
        ctx.request_repaint();
    }
    if header.drag_delta != egui::Vec2::ZERO {
        geometry.position += header.drag_delta;
    }
    if header.close {
        actions.push(Action::ExtensionClose(view.id));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;
    use stokesforge_extensions::fake::{FakeReply, FakeStarter};
    use stokesforge_extensions::host::{Job, OutputData};
    use stokesforge_extensions::message::Purpose;
    use stokesforge_extensions::ui::UiDescription;

    use super::super::graph_window::tests::plotted_graph;
    use super::super::test_support::bench::{delay, Bench, Pass};
    use super::super::test_support::{context, frame_of};
    use super::*;

    /// A "gain" extension: a slider, a button, `y2 = y * gain` replacing `y`.
    fn gain_ui() -> UiDescription {
        UiDescription::parse(&json!({
            "version": 1,
            "title": "Gain tool",
            "inputs": [{ "id": "y", "label": "Curve" }],
            "widgets": [
                { "type": "slider", "id": "gain", "label": "Gain", "min": 0, "max": 100, "default": 1 },
                { "type": "button", "id": "reset", "label": "Reset" }
            ]
        }))
        .expect("description")
    }

    fn gain_tool(job: &Job) -> FakeReply {
        let gain = job.settings["gain"].as_f64().unwrap_or(1.0);
        FakeReply::Outputs {
            outputs: vec![OutputData {
                name: "y2".into(),
                values: job.columns[0].values.iter().map(|v| v * gain).collect(),
                replaces: Some("y".into()),
            }],
            notes: None,
            rescale: false,
        }
    }

    /// The state of `bench` with the gain extension open on the plotted curve.
    fn open_gain(state: &mut AppState, graph: NodeId) -> (ExtensionId, Arc<FakeStarter>) {
        let starter = FakeStarter::new();
        starter.set_setup(|process| {
            process.set_ui(Some(Ok(gain_ui())));
            process.set_compute(gain_tool);
        });
        state.set_extension_starter(starter.clone());
        let book = state.books()[0].0;
        let sheet = state.selected_sheet_in(book).expect("a sheet");
        let spec = state.plot_spec(graph).expect("spec");
        let y = spec.panels.first().expect("a panel").series[0].y;
        state.select_column(sheet, y);
        let file = std::env::temp_dir().join("stokesforge-extension-panel-test.py");
        state.dispatch(Action::ExtensionOpen {
            path: file,
            sheet: Some(sheet),
        });
        state.dispatch(Action::ExtensionTrust(true));
        state.poll_extensions();
        let id = *state.extension_ids().last().expect("open");
        (id, starter)
    }

    /// The texts a frame painted, sorted.
    fn texts(shapes: &[egui::epaint::ClippedShape]) -> BTreeSet<String> {
        fn visit(shape: &egui::Shape, out: &mut BTreeSet<String>) {
            match shape {
                egui::Shape::Text(text) => {
                    out.insert(text.galley.job.text.clone());
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| visit(shape, out)),
                _ => {}
            }
        }
        let mut out = BTreeSet::new();
        for painted in shapes {
            visit(&painted.shape, &mut out);
        }
        out
    }

    fn painted(context: &egui::Context, content: impl FnMut(&mut egui::Ui)) -> BTreeSet<String> {
        let mut content = content;
        let mut last = BTreeSet::new();
        for _ in 0..3 {
            let output = frame_of(context, egui::vec2(900.0, 700.0), Vec::new(), &mut content);
            last = texts(&output.shapes);
        }
        last
    }

    /// The band and the free window draw the content through the one function:
    /// what a band paints is the content plus its title, what a free window
    /// paints is the content plus its title. Witness: a second drawing in the
    /// band (an extra label, a control only the band has).
    #[test]
    fn the_band_and_the_free_window_paint_the_same_content() {
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        let (id, _starter) = open_gain(&mut state, graph);
        let free = state.extension_view(id).unwrap();
        state.dispatch(Action::ExtensionAttach { id, graph });
        let attached = state.extension_view(id).unwrap();
        assert_eq!(attached.place, Place::Attached { graph });
        let context = context();
        let mut actions = Vec::new();
        let attach = Availability {
            enabled: true,
            reason: None,
        };
        let env = PanelEnv {
            attach: &attach,
            graph: Some(graph),
            sheet: None,
        };

        // The content of the attached panel, alone and in a band.
        let content = painted(&context, |ui| {
            panel_contents(ui, &attached, &env, &mut actions);
        });
        let strip = egui::Rect::from_min_size(egui::pos2(500.0, 0.0), egui::vec2(300.0, 600.0));
        let band = painted(&context, |ui| {
            paint_bands(ui, strip, std::slice::from_ref(&attached), &mut actions);
        });
        let extra: Vec<_> = band.difference(&content).cloned().collect();
        assert_eq!(
            extra,
            vec!["Gain tool".to_string()],
            "only the title is the band's"
        );
        assert!(
            content.is_subset(&band),
            "the band paints all of the content"
        );
        assert!(content.contains("Detach") && content.contains("Reset"));

        // The same content in a free window.
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
        let mut geometry = Geometry {
            position: egui::pos2(20.0, 20.0),
            size: egui::vec2(WINDOW_WIDTH, 300.0),
            content_height: 0.0,
        };
        let window = painted(&context, |ui| {
            show_window(ui.ctx(), viewport, &free, &env, &mut geometry, &mut actions);
        });
        let free_content = painted(&context, |ui| {
            panel_contents(ui, &free, &env, &mut actions);
        });
        let extra: Vec<_> = window.difference(&free_content).cloned().collect();
        assert_eq!(
            extra,
            vec!["Gain tool".to_string()],
            "only the title is the window's"
        );
        assert!(free_content.is_subset(&window));
        assert!(free_content.contains("Attach to Graph") && free_content.contains("Use Selection"));
        session.shutdown().unwrap();
    }

    /// The center of the slider the pass painted, from the accessibility tree.
    fn slider_center(output: &egui::FullOutput) -> Option<egui::Pos2> {
        let nodes = output
            .platform_output
            .accesskit_update
            .as_ref()?
            .nodes
            .iter();
        nodes
            .filter(|(_, node)| node.role() == egui::accesskit::Role::Slider)
            .find_map(|(_, node)| {
                let bounds = node.bounds()?;
                Some(egui::pos2(
                    ((bounds.x0 + bounds.x1) / 2.0) as f32,
                    ((bounds.y0 + bounds.y1) / 2.0) as f32,
                ))
            })
    }

    /// A graph detached into its own window with the gain panel attached: a drag
    /// in that window previews in its own pass, the release is queued to the
    /// process in the same pass and wakes the root. Witness: the band's actions
    /// pushed into a list nobody reads.
    #[test]
    fn a_release_in_a_detached_graph_is_applied_in_its_own_pass_and_wakes_the_root() {
        let mut bench = Bench::new();
        bench.ctx.enable_accesskit();
        let graph = bench.graph;
        let (id, starter) = open_gain(&mut bench.app.state, graph);
        bench
            .app
            .state
            .dispatch(Action::ExtensionAttach { id, graph });
        bench.start();
        let mut output = bench.child(Pass::child());
        let mut center = slider_center(&output);
        for _ in 0..3 {
            if center.is_some() {
                break;
            }
            output = bench.child(Pass::child());
            center = slider_center(&output);
        }
        let center = center.expect("the band paints a slider");
        let move_to = |pos| egui::Event::PointerMoved(pos);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        bench.child(Pass::child().events(vec![move_to(center)]));
        bench.child(Pass::child().events(vec![press(center, true)]));
        for step in 1..=4 {
            let pos = center + egui::vec2(8.0 * step as f32, 0.0);
            bench.child(Pass::child().events(vec![move_to(pos)]));
        }
        let process = starter.last().unwrap();
        assert_eq!(
            process.run_pending(),
            1,
            "the drag previewed in the window's own pass, one run for the steps"
        );
        assert!(
            !process.left_purposes().contains(&Purpose::Commit),
            "nothing is written while the pointer is down"
        );
        let release = center + egui::vec2(32.0, 0.0);
        let output = bench.child(Pass::child().events(vec![press(release, false)]));
        process.run_pending();
        assert!(
            process.left_purposes().contains(&Purpose::Commit),
            "the release reached the process in the same pass"
        );
        assert_eq!(
            delay(&output, egui::ViewportId::ROOT),
            std::time::Duration::ZERO,
            "the root is woken"
        );
        bench.finish();
    }
}
