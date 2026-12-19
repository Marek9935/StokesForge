//! The **Apply Theme** window (#635): the themes of the three groups on the
//! left, a before/after preview of the first ticked graph in the centre, the
//! graphs of the file with their tick boxes on the right, and at the bottom the
//! Apply button. A standard Draft dialog, free size, never under 760 x 520.
//!
//! Nothing is applied until the button: a click only selects a theme and shows
//! it in the preview.

use eframe::egui;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::themes::{part_name, parts_list, ThemeItem, ThemeKey, ThemeWindow};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_plot::{ThemePart, ThemeParts};

use super::theme_picker::{
    curve_swatches, theme_picker, DrawKey, Drawings, PickerData, ThemePicker,
};
use crate::theme;

const COL_MAX: f32 = 300.0;
const LEFT_MIN: f32 = 190.0;
const RIGHT_MIN: f32 = 200.0;
const CENTRE_MIN: f32 = 240.0;
const PREVIEW_MAX_SCALE: f32 = 4.0;

/// Paints the window while it is open.
pub(super) fn apply_theme_window(
    ctx: &egui::Context,
    state: &mut AppState,
    drawings: &mut Option<Drawings>,
    actions: &mut Vec<Action>,
) {
    let Some(window) = state.theme_window().cloned() else {
        if let Some(set) = drawings {
            set.retain(|key| !matches!(key, DrawKey::Preview(_)));
        }
        return;
    };
    let drawings = drawings.get_or_insert_with(Drawings::new);
    let first = window.ticked.first().copied();
    let data = PickerData::read(state, first);
    let selected = if data.items.iter().any(|item| item.key == window.selected) {
        window.selected
    } else {
        ThemeKey::Software(0)
    };
    // A large window on a large screen, the whole window on a small one.
    let screen = ctx.content_rect().size();
    let size = egui::vec2(
        (screen.x * 0.8).clamp(760.0, 1500.0),
        (screen.y * 0.78).clamp(520.0, 900.0),
    );
    let n = window.ticked.len();
    let verb = tr!("themes-apply-verb", count = (n as i64));
    let hint = tr!("themes-apply-verb", "hint");
    let reason = tr!("themes-apply-verb", "disabled");
    let outcome = super::dialogs::modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_apply_theme"),
        &tr!("theme-apply-title"),
        // FREE-SIZE(#300): three proportional columns (themes, preview, graphs)
        // need the room: 80 % of the screen, never under 760 x 520 (#635).
        super::dialogs::DialogNature::Draft(super::dialogs::InteractiveSize::Free(size)),
        super::dialogs::DialogFooter::gated(&verb, &hint, n > 0, &reason),
        |_| {},
        |ui| {
            contents(ui, state, drawings, &data, &window, selected, actions);
        },
    );
    match outcome {
        super::dialogs::DialogOutcome::Open => {}
        super::dialogs::DialogOutcome::Accept => actions.push(Action::ConfirmApplyTheme),
        super::dialogs::DialogOutcome::Cancel => actions.push(Action::CloseApplyTheme),
    }
}

fn contents(
    ui: &mut egui::Ui,
    state: &AppState,
    drawings: &mut Drawings,
    data: &PickerData,
    window: &ThemeWindow,
    selected: ThemeKey,
    actions: &mut Vec<Action>,
) {
    let height = ui.available_height().max(200.0);
    let graphs = state.graphs();
    let gap = ui.spacing().item_spacing.x;
    let total = ui.available_width();
    // The columns share the width in proportion, each with its minimum.
    let left_w = (total * 0.26).clamp(LEFT_MIN, COL_MAX);
    let right_w = (total * 0.27).clamp(RIGHT_MIN, COL_MAX);
    let centre_w = (total - left_w - right_w - 2.0 * gap).max(CENTRE_MIN);
    let Some(item) = data.items.iter().find(|item| item.key == selected) else {
        return;
    };
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| left(ui, drawings, data, selected, actions),
        );
        ui.allocate_ui_with_layout(
            egui::vec2(centre_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| middle(ui, state, drawings, item, window, &graphs, actions),
        );
        ui.allocate_ui_with_layout(
            egui::vec2(right_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| right(ui, state, item, window, &graphs, actions),
        );
    });
}

fn left(
    ui: &mut egui::Ui,
    drawings: &mut Drawings,
    data: &PickerData,
    selected: ThemeKey,
    actions: &mut Vec<Action>,
) {
    let scroll = ui.available_height().max(80.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), scroll),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            theme::page_scroll_area()
                .id_salt("apply_theme_left")
                .max_height(scroll)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let view = ThemePicker {
                        items: &data.items,
                        counts: &data.counts,
                        own: &data.own,
                        selected,
                    };
                    let clicks = theme_picker(ui, "apply", drawings, &view);
                    if let Some(theme) = clicks.clicked {
                        actions.push(Action::SelectTheme { theme });
                    }
                });
        },
    );
}

/// The selected theme: name, what it sets, one row of buttons.
fn theme_block(
    ui: &mut egui::Ui,
    state: &AppState,
    item: &ThemeItem,
    graph: Option<(NodeId, String)>,
    actions: &mut Vec<Action>,
) {
    ui.add_space(theme::SPACE_SECTION);
    ui.add(egui::Label::new(theme::bold(item.name.as_str())).truncate());
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(tr!("themes-sets", parts = parts_list(item.theme.parts))).wrap());
        if item.theme.parts.contains(ThemePart::Curves) {
            curve_swatches(ui, &item.theme, 4);
        }
    });
    let left_alone = ThemeParts::ALL.minus(item.theme.parts);
    if !left_alone.is_empty() {
        ui.add(egui::Label::new(tr!("themes-leaves", parts = parts_list(left_alone))).wrap());
    }
    ui.add_space(theme::SPACE_ITEM);
    let (rename_off, delete_off, restore_off) = state.theme_button_reasons(item.key);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !item.is_default,
                egui::Button::new(tr!("themes-set-default")),
            )
            .on_hover_text(tr!("themes-set-default", "hint"))
            .on_disabled_hover_text(tr!("themes-set-default", "disabled"))
            .clicked()
        {
            actions.push(Action::SetDefaultThemeKey(Some(item.key)));
        }
        let label = match &graph {
            Some((_, name)) => tr!("themes-save-graph-as", graph = name.as_str()),
            None => tr!("themes-save-graph-generic"),
        };
        if ui
            .add_enabled(
                graph.is_some(),
                egui::Button::new(label.as_str()).truncate(),
            )
            .on_hover_text(tr!("themes-save-graph-as", "hint"))
            .on_disabled_hover_text(tr!("themes-save-graph-as", "disabled"))
            .clicked()
        {
            if let Some((graph, _)) = &graph {
                actions.push(Action::OpenSaveTheme {
                    graph: *graph,
                    theme: Some(item.key),
                });
            }
        }
        if ui
            .add_enabled(
                rename_off.is_none(),
                egui::Button::new(tr!("theme-mgr-rename")),
            )
            .on_disabled_hover_text(rename_off.clone().unwrap_or_default())
            .clicked()
        {
            actions.push(Action::OpenRenameTheme { theme: item.key });
        }
        let delete_hint = match item.key {
            ThemeKey::File(_) => tr!("themes-delete-file"),
            ThemeKey::User(_) => tr!("themes-delete-user"),
            ThemeKey::Software(_) => tr!("themes-delete-software"),
            ThemeKey::Variant(_) => tr!("themes-delete-variant"),
        };
        let red = ui.visuals().error_fg_color;
        if ui
            .add_enabled(
                delete_off.is_none(),
                egui::Button::new(egui::RichText::new(tr!("theme-mgr-delete")).color(red)),
            )
            .on_hover_text(delete_hint)
            .on_disabled_hover_text(delete_off.clone().unwrap_or_default())
            .clicked()
        {
            actions.push(Action::DeleteTheme { theme: item.key });
        }
        if let ThemeKey::Software(index) = item.key {
            if ui
                .add_enabled(
                    restore_off.is_none(),
                    egui::Button::new(tr!("themes-restore")),
                )
                .on_hover_text(tr!("themes-restore", "hint"))
                .on_disabled_hover_text(restore_off.clone().unwrap_or_default())
                .clicked()
            {
                actions.push(Action::RestoreSoftwareTheme { index });
            }
        }
    });
}

/// One figure in `rect`, scaled whole; a note when the rendering refuses it.
fn figure(
    ui: &mut egui::Ui,
    state: &AppState,
    drawings: &mut Drawings,
    rect: egui::Rect,
    key: DrawKey,
    spec: &stokesforge_plot::PlotSpec,
) {
    let ctx = ui.ctx().clone();
    let drawn = drawings.draw_scaled(
        &ctx,
        &ui.painter_at(rect),
        rect,
        PREVIEW_MAX_SCALE,
        key,
        state.tree(),
        spec,
        &state.figure_texts(),
    );
    if drawn.is_none() {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tr!("themes-preview-unavailable"),
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
    }
}

fn preview(
    ui: &mut egui::Ui,
    state: &AppState,
    drawings: &mut Drawings,
    item: &ThemeItem,
    graph: Option<(NodeId, String)>,
    region: f32,
) {
    let Some((graph, name)) = graph else {
        ui.label(theme::secondary_text(tr!("themes-preview-tick")));
        return;
    };
    let Some((before, after)) = state.theme_preview(graph, item.key) else {
        return;
    };
    ui.add(
        egui::Label::new(theme::secondary_text(tr!(
            "themes-preview-on",
            graph = name.as_str()
        )))
        .truncate(),
    );
    let region = (region - 20.0).max(60.0);
    if before == after {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), region),
            egui::Sense::hover(),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tr!("themes-preview-no-change", graph = name.as_str()),
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
        return;
    }
    // Always stacked, Before over After, each as large as the room allows.
    let gap = ui.spacing().item_spacing.y;
    let width = ui.available_width();
    let caption = 16.0;
    let height = ((region - 2.0 * caption - gap) / 2.0).max(50.0);
    for (title, spec, flag) in [
        (tr!("theme-preview-before"), &before, false),
        (tr!("theme-preview-after"), &after, true),
    ] {
        ui.label(theme::secondary_text(title));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        figure(ui, state, drawings, rect, DrawKey::Preview(flag), spec);
    }
}

fn middle(
    ui: &mut egui::Ui,
    state: &AppState,
    drawings: &mut Drawings,
    item: &ThemeItem,
    window: &ThemeWindow,
    graphs: &[(NodeId, String)],
    actions: &mut Vec<Action>,
) {
    let first = window.ticked.first().and_then(|g| {
        graphs
            .iter()
            .find(|(id, _)| id == g)
            .map(|(id, n)| (*id, n.clone()))
    });
    // The block under the preview keeps its place: its height of the previous
    // frame is taken off the room of the preview.
    let id = ui.id().with("theme_block_height");
    let block: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(120.0);
    let region = (ui.available_height() - block - theme::SPACE_SECTION).max(60.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), region),
        egui::Layout::top_down(egui::Align::Min),
        |ui| preview(ui, state, drawings, item, first.clone(), region),
    );
    let used = ui
        .scope(|ui| theme_block(ui, state, item, first, actions))
        .response
        .rect
        .height();
    if (used - block).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, used));
        ui.ctx().request_repaint();
    }
}

fn right(
    ui: &mut egui::Ui,
    state: &AppState,
    item: &ThemeItem,
    window: &ThemeWindow,
    graphs: &[(NodeId, String)],
    actions: &mut Vec<Action>,
) {
    ui.label(theme::section_heading(tr!("themes-graphs")));
    ui.horizontal(|ui| {
        if ui
            .small_button(tr!("themes-tick-none"))
            .on_hover_text(tr!("themes-tick-none-hint"))
            .clicked()
        {
            actions.push(Action::TickThemeGraphs { graphs: Vec::new() });
        }
        let width = ui.available_width();
        ui.scope(|ui| {
            ui.set_max_width(width);
            if ui
                .add(
                    egui::Button::new(tr!("themes-tick-using", name = item.name.as_str()))
                        .truncate(),
                )
                .on_hover_text(tr!("themes-tick-using", "hint", name = item.name.as_str()))
                .clicked()
            {
                let following = graphs
                    .iter()
                    .filter(|(id, _)| state.is_graph_theme(*id, item.key))
                    .map(|(id, _)| *id)
                    .collect();
                actions.push(Action::TickThemeGraphs { graphs: following });
            }
        });
    });
    theme::page_scroll_area()
        .id_salt("apply_theme_graphs")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (id, name) in graphs {
                let link = state.graph_theme(*id);
                let theme_name = link
                    .and_then(|link| state.theme_by_key(link.key))
                    .map(|theme| theme.name);
                let mut text = match &theme_name {
                    Some(theme_name) => tr!(
                        "themes-graph-line",
                        graph = name.as_str(),
                        theme = theme_name.as_str()
                    ),
                    None => tr!(
                        "themes-graph-line",
                        graph = name.as_str(),
                        theme = tr!("themes-no-theme")
                    ),
                };
                let edits = state.graph_hand_edits(*id);
                let count = edits.iter().count();
                if theme_name.is_some() && count > 0 {
                    text.push_str(&format!(
                        " · {}",
                        tr!("themes-edits", count = (count as i64))
                    ));
                }
                let mut on = window.ticked.contains(id);
                let mut changed = false;
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut on, "").changed();
                    let label = ui.add(
                        egui::Label::new(text.as_str())
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    let label = label.on_hover_text(text.as_str());
                    if label.clicked() {
                        on = !on;
                        changed = true;
                    }
                });
                if changed {
                    actions.push(Action::TickThemeGraph { graph: *id, on });
                }
                let lost = state.replaced_edits(*id, item.key);
                if on && !lost.is_empty() {
                    let names: Vec<String> = lost.iter().map(part_name).collect();
                    ui.horizontal(|ui| {
                        ui.add_space(theme::SPACE_SECTION * 2.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tr!(
                                    "themes-edits-replaced",
                                    count = (names.len() as i64),
                                    parts = names.join(", ")
                                ))
                                .small()
                                .color(theme::warning_color(ui.visuals().dark_mode)),
                            )
                            .wrap(),
                        );
                    });
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::{NodeT as _, Queryable};
    use stokesforge_core::Project;
    use stokesforge_plot::PlotSpec;
    use stokesforge_session::Session;

    struct Bench {
        state: AppState,
        drawings: Option<Drawings>,
        seen: Vec<Action>,
    }

    fn bench() -> (egui_kittest::Harness<'static, Bench>, Session, [NodeId; 2]) {
        let mut project = Project::new("Themes").unwrap();
        let root = project.root();
        let one = project
            .add_graph(root, Some("One"), PlotSpec::default())
            .unwrap();
        let two = project
            .add_graph(root, Some("Two"), PlotSpec::default())
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        state.dispatch(Action::OpenApplyTheme {
            graphs: vec![one, two],
        });
        let harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    let mut actions = Vec::new();
                    apply_theme_window(
                        ui.ctx(),
                        &mut bench.state,
                        &mut bench.drawings,
                        &mut actions,
                    );
                    for action in actions {
                        bench.seen.push(action.clone());
                        bench.state.dispatch(action);
                    }
                },
                Bench {
                    state,
                    drawings: None,
                    seen: Vec::new(),
                },
            );
        (harness, session, [one, two])
    }

    /// The window lists the three groups, ticks every graph it was opened on,
    /// says what the Apply button does, and nothing is written until it is
    /// pressed: a click on a tile only selects it. Witness: Apply writing at
    /// the click.
    #[test]
    fn a_click_selects_and_only_the_button_applies() {
        let (mut harness, _session, [one, two]) = bench();
        harness.run();
        for group in stokesforge_app_state::themes::ThemeGroup::ALL {
            harness.get_by_label(&group.name());
        }
        let verb = tr!("themes-apply-verb", count = 2_i64);
        harness.get_by_label(&verb);
        harness.get_by_label(&tr!("plot-theme-dark")).click();
        harness.run();
        assert!(harness
            .state()
            .seen
            .iter()
            .any(|action| matches!(action, Action::SelectTheme { theme } if *theme == ThemeKey::Software(1))));
        assert!(harness.state().state.tree().project_themes().is_empty());
        harness.get_by_label(&verb).click();
        harness.run();
        let state = &harness.state().state;
        assert!(state.theme_window().is_none(), "the window closed");
        for graph in [one, two] {
            assert_eq!(state.plot_spec(graph).unwrap().background, "#1e1e1e");
        }
        assert_eq!(state.tree().project_themes().len(), 1);
    }

    /// Unticking every graph greys the button with its reason. Witness: the
    /// gate removed.
    #[test]
    fn no_ticked_graph_greys_apply() {
        let (mut harness, _session, _) = bench();
        harness
            .state_mut()
            .state
            .dispatch(Action::TickThemeGraphs { graphs: Vec::new() });
        harness.run();
        let verb = tr!("themes-apply-verb", count = 0_i64);
        let button = harness.get_by_label(&verb);
        assert!(button.accesskit_node().is_disabled());
    }
}
