//! The Theme tab of Graph Properties (#635): the theme the graph follows and
//! its hand edits, the three groups of tiles, what the selected theme sets, and
//! two buttons: Save <Graph> as Theme… and Manage themes….
//!
//! The tab keeps Graph Properties' normal size. **A click on a tile shows the
//! theme on the graph at once**, in the draft of the window: OK keeps it,
//! Cancel gives the graph (and the copy of the theme made in the file) back.

use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::themes::{part_name, parts_list, ThemeKey};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_plot::{ThemePart, ThemeParts};

use stokesforge_shared_pieces::theme_picker::{
    curve_swatches, theme_picker, Drawings, PickerData, ThemePicker,
};
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::cursors;
use stokesforge_widgets::theme;

/// The height the controls under the picker took last pass (#715).
struct ControlsHeightKey;
impl Key for ControlsHeightKey {
    type Value = f32;
}

/// What the page needs from the state, read before the draft is borrowed.
pub(super) struct ThemeTab {
    graph: NodeId,
    graph_name: String,
    data: PickerData,
    selected: ThemeKey,
    /// The name and key of the theme the graph follows, and its hand edits.
    status: Option<(ThemeKey, String)>,
    edits: ThemeParts,
}

impl ThemeTab {
    /// Reads the state for the Theme tab of `graph`.
    pub(super) fn read(state: &AppState, graph: NodeId) -> Self {
        let data = PickerData::read(state, Some(graph));
        let link = state.graph_theme(graph);
        let status = link.and_then(|link| {
            state
                .theme_by_key(link.key)
                .map(|theme| (link.key, theme.name))
        });
        let own_item = data.own.iter().position(|own| *own);
        let selected = state
            .theme_selection()
            .filter(|key| data.items.iter().any(|item| item.key == *key))
            .or_else(|| own_item.map(|i| data.items[i].key))
            .or_else(|| data.items.first().map(|item| item.key))
            .unwrap_or(ThemeKey::Software(
                stokesforge_app_state::builtin_themes::WORK,
            ));
        Self {
            graph,
            graph_name: state.graph_name(graph),
            edits: state.graph_hand_edits(graph),
            data,
            selected,
            status,
        }
    }
}

/// Two short lines: what the theme sets and what it leaves alone, with the
/// curve swatches when it sets Curves.
fn details(ui: &mut egui::Ui, tab: &ThemeTab) {
    let Some(item) = tab.data.items.iter().find(|item| item.key == tab.selected) else {
        return;
    };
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
}

/// Paints the page; clicks go to `actions`.
pub(super) fn theme_manager(
    ui: &mut egui::Ui,
    drawings: &mut Drawings,
    tab: &mut ThemeTab,
    actions: &mut Vec<Action>,
) {
    // Status line.
    ui.horizontal_wrapped(|ui| match &tab.status {
        Some((key, name)) => {
            ui.label(theme::bold(tr!("themes-tab-theme", name = name.as_str())));
            if !tab.edits.is_empty() {
                let names: Vec<String> = tab.edits.iter().map(part_name).collect();
                ui.label(tr!(
                    "themes-tab-edits",
                    count = (names.len() as i64),
                    parts = names.join(", ")
                ));
                if cursors::clickable(ui.button(tr!("themes-tab-revert", name = name.as_str())))
                    .on_hover_text(tr!("themes-tab-revert", "hint"))
                    .clicked()
                {
                    actions.push(Action::ApplyThemeIntoDraft {
                        theme: *key,
                        graph: tab.graph,
                    });
                }
            }
        }
        None => {
            ui.label(theme::bold(tr!("themes-tab-none")));
            ui.label(theme::secondary_text(tr!("themes-tab-none-hint")));
        }
    });
    ui.add_space(theme::SPACE_ITEM);
    let height_id = ui.id().with("theme_controls_height");
    let controls_height: f32 = Slot::<ControlsHeightKey>::get(ui.ctx(), height_id).unwrap_or(70.0);
    let gaps = theme::SPACE_ITEM + 3.0 * ui.spacing().item_spacing.y;
    let picker_height = (ui.available_height() - controls_height - gaps).max(80.0);
    let before = tab.selected;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), picker_height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            theme::page_scroll_area()
                .id_salt("theme_tab_picker")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let view = ThemePicker {
                        items: &tab.data.items,
                        counts: &tab.data.counts,
                        own: &tab.data.own,
                        selected: tab.selected,
                    };
                    let clicks = theme_picker(ui, "tab", drawings, &view);
                    // One click chooses the theme and shows it on the graph.
                    if let Some(key) = clicks.clicked {
                        tab.selected = key;
                        actions.push(Action::ApplyThemeIntoDraft {
                            theme: key,
                            graph: tab.graph,
                        });
                    }
                });
        },
    );
    ui.add_space(theme::SPACE_ITEM);
    let controls = ui
        .scope(|ui| {
            details(ui, tab);
            ui.horizontal_wrapped(|ui| {
                let label = tr!("themes-save-graph-as", graph = tab.graph_name.as_str());
                if cursors::clickable(ui.button(label))
                    .on_hover_text(tr!("themes-save-graph-as", "hint"))
                    .clicked()
                {
                    actions.push(Action::OpenSaveTheme {
                        graph: tab.graph,
                        theme: Some(tab.selected),
                    });
                }
                if cursors::clickable(ui.button(tr!("themes-manage")))
                    .on_hover_text(tr!("themes-manage", "hint"))
                    .clicked()
                {
                    actions.push(Action::OpenApplyTheme {
                        graphs: vec![tab.graph],
                    });
                }
            });
        })
        .response
        .rect;
    if (controls.height() - controls_height).abs() > 0.5 {
        Slot::<ControlsHeightKey>::set(ui.ctx(), height_id, controls.height());
        ui.ctx().request_repaint();
    }
    if tab.selected != before {
        ui.ctx().request_repaint();
    }
}
