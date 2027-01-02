//! Graph properties, the body of its window and of the column note window
//! (#670): the tree of pages (#686), the page of the chosen tab, the editors per family,
//! the Typst formula fields and the labels of the choices.
//!
//! The window around it (the modal dialog, its footer, the memory of the Series
//! list row) is the shell's: `plot_settings_window` and `column_metadata_window`
//! in `stokesforge-app`. What the shell reads (the layout and the axis bounds
//! the graph published, the formula help preference) and the two slots it
//! keeps for the body (the drawings, the Series list drag) come in as one
//! record ([`BodyInputs`]); what the shell acts on (the row of the Series list, the range
//! written) goes out in the returned [`BodyOutcome`].
//!
//! Moved out of `app.rs` (#119), then split by page (#124), one module per
//! page or block under `plot_settings/` (#686). The page
//! functions borrow only the draft they need and return the commit
//! request; the common body keeps the child Uis, their identifiers and
//! the order commit → saved colors → page/axis selection.

use super::curve_settings::{curve_settings_page, SideState};
use super::theme_manager::{theme_manager, ThemeTab};
use axes_page::{
    axes_settings_page, range_field, take_auto_asked, take_range_touched, target_axis,
    write_auto_range,
};
use essentials::{essentials_page, Essentials};
use fields::{FormulaHelpHiddenKey, FORMULA_HELP_HIDDEN_IN_BODY};
use graph_page::graph_settings_page;
use legend_page::{legend_editor, legend_row_columns, RowColumnsOf};
use plot_area_page::plot_area_settings_page;
use reference_lines::reference_lines_page;
use size_page::{dialog_layout, size_page};
use stokesforge_app_state::cell_sides;
use stokesforge_app_state::state::{
    parse_x_prime, Action, AppState, PlotAxis, PlotSettings, PlotSettingsTab, SaveTarget,
};
use stokesforge_app_state::tr;
use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::AxisSide;
use stokesforge_render_egui::FigureLayout;
use stokesforge_shared_pieces::object_dnd::Live;
use stokesforge_shared_pieces::theme_picker::Drawings;
use stokesforge_ui_memory::Slot;
use stokesforge_widgets::color_picker::{PickerEnv, SavedColorEdit};
use stokesforge_widgets::target_page::Pick;
use tree::{settings_tree, tree_focus_id, tree_width, SettingsNode};

mod axes_page;
mod axis_labels;
mod axis_scale;
mod axis_ticks;
mod axis_title;
mod curve_fields;
mod essentials;
mod fields;
mod graph_page;
mod legend_page;
mod plot_area_page;
mod reference_lines;
mod size_page;
mod tree;

pub(crate) use curve_fields::{
    series_curve_editor, series_group_editor, series_style_editor, LayerSides,
};
pub(crate) use fields::{font_row, formula_field, TextBasis};

/// The width of the labels column of the pages (#686): it does not move from a
/// page or a value to the next.
pub(super) const LABEL_WIDTH: f32 = 130.0;

/// What the window hands to its body (#670, #703): the layout and the axis
/// bounds the graph last published, the formula help preference, and the two
/// slots the shell keeps alive between frames (the drawings of the theme
/// pages, the live drag of the Series list).
pub struct BodyInputs<'a> {
    pub layout: Option<FigureLayout>,
    pub bounds: &'a [PanelBounds],
    pub formula_help_hidden: bool,
    pub drawings: &'a mut Option<Drawings>,
    pub drag: &'a mut Option<Live>,
}

/// What the body hands back to the window each frame.
#[derive(Default)]
pub struct BodyOutcome {
    /// The target of the row the Series list shows, while that page is drawn.
    pub list_target: Option<stokesforge_app_state::object_manager::VisibilityTarget>,
    /// The other rows selected with the lead `list_target` (#705), curves or
    /// group headers, in the order of addition; empty on a single selection.
    pub list_others: Vec<stokesforge_app_state::object_manager::VisibilityTarget>,
    /// The start of the next Shift range in the list (#705).
    pub list_anchor: Option<stokesforge_app_state::object_manager::VisibilityTarget>,
    /// The layers and fields whose range was typed or asked for this frame.
    pub range_write: Vec<(usize, AxisSide)>,
}

/// The bounds that the last draw kept for the axes of a layer, in
/// data values and in ascending order (#221). Computed by
/// `stokesforge-render` (`DrawnPanel`), never redone here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelBounds {
    /// Index of the layer in `PlotSpec::panels`.
    pub index: usize,
    pub bottom: Option<(f64, f64)>,
    pub left: Option<(f64, f64)>,
    /// The points each axis scale hides because they are outside its domain
    /// (#684): the note under the Type row of the properties window.
    pub hidden: stokesforge_render::HiddenPoints,
}

/// The label of an original header line in the interface language: the
/// stored label is the English name of the role(s) (`Long Name/Units`,
/// `Column names`, `x'`); an unknown label stays as stored.
fn original_header_label(stored: &str) -> String {
    stored
        .split('/')
        .map(|part| match part {
            "Column names" => tr!("workbook-original-column-names"),
            "Long Name" => tr!("column-long-name"),
            "Units" => tr!("column-units"),
            "Comments" => tr!("column-comments"),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Body of `column_metadata_window`: the metadata, then the note. `draft` is
/// the note being typed (`None`: the field shows the stored note); it is
/// written as an action when the field loses the focus.
pub fn column_metadata_contents(
    ui: &mut egui::Ui,
    state: &AppState,
    column: NodeId,
    draft: &mut Option<String>,
    actions: &mut Vec<Action>,
) {
    let meta = state.column_meta(column);
    let lines: Vec<stokesforge_core::MetaLine> = meta
        .original_header
        .iter()
        .chain(&meta.file_metadata)
        .cloned()
        .collect();
    // The original header lines carry their English label as data; it is
    // shown in the interface language, the file's own lines stay as read.
    let line_is_original: Vec<bool> = (0..lines.len())
        .map(|index| index < meta.original_header.len())
        .collect();
    ui.horizontal(|ui| {
        ui.add(
            egui::Label::new(stokesforge_widgets::theme::table_header(tr!(
                "common-metadata"
            )))
            .selectable(false),
        );
        if stokesforge_widgets::theme::small_button(ui, tr!("workbook-metadata-copy"))
            .on_hover_text(tr!("workbook-metadata-copy", "hint"))
            .clicked()
        {
            ui.ctx().copy_text(metadata_text(&lines));
        }
    });
    if lines.is_empty() {
        ui.weak(tr!("workbook-metadata-none"));
    }
    // One read-only text field instead of a grid of labels: egui drops
    // a label selection as soon as one of its ends scrolls out of
    // view, so a long drag selection could not keep going (#565).
    let shown: Vec<stokesforge_core::MetaLine> = lines
        .iter()
        .zip(&line_is_original)
        .map(|(line, original)| {
            let mut line = line.clone();
            if *original && !line.is_section() {
                line.key = original_header_label(&line.key);
            }
            line
        })
        .collect();
    let mut text: &str = &aligned_metadata_text(&shown);
    stokesforge_widgets::theme::page_scroll_area()
        .max_height(ui.available_height() * 0.6)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            scroll_while_selecting(ui);
            // SCROLL-BAR-EDIT(#675): read-only metadata text, there is no edit to keep.
            ui.add(
                // CARET-IN-VIEW(#681): read-only field, the caret never moves
                egui::TextEdit::multiline(&mut text)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 2))),
            );
            // Mini import picker (#164): a numeric value from the
            // file can feed the x' row.
            for line in &lines {
                if !line.key.is_empty()
                    && matches!(parse_x_prime(&line.value), Ok(Some(_)))
                    && stokesforge_widgets::theme::small_button(
                        ui,
                        format!("{} — {}", tr!("workbook-metadata-use-as-x-prime"), line.key),
                    )
                    .on_hover_text(tr!("workbook-metadata-use-as-x-prime", "hint"))
                    .clicked()
                {
                    actions.push(Action::SetColumnXPrime {
                        column,
                        text: line.value.clone(),
                    });
                }
            }
        });
    ui.add_space(ui.spacing().item_spacing.y);
    ui.add(
        egui::Label::new(stokesforge_widgets::theme::table_header(tr!(
            "workbook-note-label"
        )))
        .selectable(false),
    );
    // The text being typed lives in `draft` (kept by the window) until the field
    // loses the focus; only then is it written (one history entry).
    let mut text_draft: String = draft.clone().unwrap_or_else(|| meta.note.clone());
    // SCROLL-BAR-EDIT(#675): fixed 80 pt field with no scroll area of its own;
    // a press on the page bar applies it like any form field (S-N3).
    let response = ui.add_sized(
        [ui.available_width(), 80.0],
        // CARET-IN-VIEW(#681): no scrolling parent: a fixed 80 pt field in a dialog that does not scroll
        egui::TextEdit::multiline(&mut text_draft),
    );
    if response.changed() {
        *draft = Some(text_draft.clone());
    }
    if response.lost_focus() {
        actions.push(Action::SetColumnNote {
            column,
            note: text_draft.clone(),
        });
        *draft = None;
    }
}

/// Scrolls the area while a text selection is dragged past its top or
/// bottom edge (egui does not do it for a read-only field): only when the
/// press started inside the area.
fn scroll_while_selecting(ui: &egui::Ui) {
    let area = ui.clip_rect();
    let (down, origin, pos) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
        )
    });
    let (true, Some(origin), Some(pos)) = (down, origin, pos) else {
        return;
    };
    if !area.contains(origin) {
        return;
    }
    let overshoot = if pos.y > area.bottom() {
        pos.y - area.bottom()
    } else if pos.y < area.top() {
        pos.y - area.top()
    } else {
        return;
    };
    ui.scroll_with_delta(egui::vec2(0.0, -overshoot.clamp(-60.0, 60.0) * 0.5));
    ui.ctx().request_repaint();
}

/// The metadata as columns of text for the read-only field: section titles
/// alone, `key` padded to the widest key (capped), then the value.
fn aligned_metadata_text(lines: &[stokesforge_core::MetaLine]) -> String {
    let width = lines
        .iter()
        .filter(|line| !line.is_section())
        .map(|line| line.key.chars().count())
        .max()
        .unwrap_or(0)
        .min(28);
    lines
        .iter()
        .map(|line| {
            if line.is_section() {
                line.key.clone()
            } else {
                format!("{:<width$}  {}", line.key, line.value, width = width)
                    .trim_end()
                    .to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The metadata of a column as text for the clipboard: one line per key,
/// `key<TAB>value`, a section title alone.
fn metadata_text(lines: &[stokesforge_core::MetaLine]) -> String {
    lines
        .iter()
        .map(|line| {
            if line.is_section() || line.value.is_empty() {
                line.key.clone()
            } else if line.key.is_empty() {
                line.value.clone()
            } else {
                format!("{}\t{}", line.key, line.value)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Body of `plot_settings_window`: the tree at the left, the page of the
/// chosen node beside it. What the graph published (layout, `bounds` of its layers), the
/// formula help preference and the shell's slots come in as one
/// [`BodyInputs`]; the Series list row and the written range go out in the
/// returned [`BodyOutcome`].
pub fn plot_settings_contents(
    ui: &mut egui::Ui,
    state: &mut AppState,
    tree: &Tree,
    settings: PlotSettings,
    BodyInputs {
        layout: published,
        bounds,
        formula_help_hidden,
        drawings,
        drag,
    }: BodyInputs<'_>,
) -> BodyOutcome {
    // The preference of the formula help icon, read by `formula_field` (the
    // fields are painted far from this function's arguments).
    Slot::<FormulaHelpHiddenKey>::set(
        ui.ctx(),
        egui::Id::new(FORMULA_HELP_HIDDEN_IN_BODY),
        formula_help_hidden,
    );
    let mut outcome = BodyOutcome::default();
    let mut chosen_tab = settings.tab;
    let mut chosen_axis = settings.axis;
    let mut chosen_section = settings.section;
    // The target picks of this pass (#706): a click is noted where it is
    // reported, a field of a target page that refuses its draft on leaving
    // marks it, and the pick is applied only if none did (#498).
    let pick = Pick::default();
    let mut commit = false;
    let unit = state.length_unit();
    // Read before the draft is borrowed; written back when an axis page was
    // drawn (#686).
    let last_section = state.axis_section();
    let mut drawn_section = None;
    let margins = state.auto_margins();
    // The ratio lock is session state of the graph, shared with the strip of
    // the Page Layout Mode (#426): the page edits a copy and hands it back.
    let mut size_lock = state.size_lock(settings.graph);
    let size_lock_before = size_lock;
    // #501: the draft's size is measured on the texts as drawn, variables bound.
    let (bind_tree, revision) = (state.tree().clone(), state.revision());
    let mut gradient_actions: Vec<Action> = Vec::new();
    // The Theme tab reads the library and the project before the draft is
    // borrowed (#542); its clicks come back as actions.
    let mut theme_tab =
        (chosen_tab == PlotSettingsTab::Theme).then(|| ThemeTab::read(state, settings.graph));
    let mut theme_actions: Vec<Action> = Vec::new();
    let legend_columns = legend_row_columns(state, settings.graph, RowColumnsOf::Legend);
    let bar_columns = legend_row_columns(state, settings.graph, RowColumnsOf::Layer);
    // Saved colors, read before borrowing the draft; the
    // picker requests (save, remove) are translated into actions
    // afterwards.
    let mut env = PickerEnv {
        project: state.saved_colors(SaveTarget::Project),
        user: state.saved_colors(SaveTarget::User),
        requests: Vec::new(),
    };
    if let Some(edit) = state
        .plot_edit_mut()
        .filter(|edit| edit.graph == settings.graph)
    {
        let spec = &mut edit.spec;
        edit.selected_panel = edit.selected_panel.min(spec.panels.len() - 1);
        // The Legend page edits the legend that lists the layer (#775).
        if chosen_tab == PlotSettingsTab::Legend {
            edit.selected_panel = spec.legend_of(edit.selected_panel);
        }
        // The tree at the left chooses the page; the Series window has none.
        // What it asks for is applied after the page it leaves is drawn (#498).
        let mut picked = None;
        let mut page_ui;
        let ui: &mut egui::Ui = if chosen_tab == PlotSettingsTab::Series {
            ui
        } else {
            let area = ui.available_rect_before_wrap();
            ui.allocate_rect(area, egui::Sense::hover());
            let split = area.left() + tree_width(area.width());
            let gap = ui.spacing().item_spacing.x;
            let mut tree_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("plot_settings_tree_column")
                    .max_rect(egui::Rect::from_min_max(
                        area.min,
                        egui::pos2(split, area.bottom()),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            tree_ui.shrink_clip_rect(tree_ui.max_rect());
            let current = SettingsNode {
                tab: chosen_tab,
                layer: edit.selected_panel,
                axis: PlotAxis::from_side(cell_sides::usable_place(
                    spec,
                    edit.selected_panel,
                    chosen_axis.side(),
                )),
            };
            picked = settings_tree(&mut tree_ui, spec, current, &pick);
            let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter().vline(split + gap, area.y_range(), stroke);
            page_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("plot_settings_page_column")
                    .max_rect(egui::Rect::from_min_max(
                        egui::pos2(split + 2.0 * gap, area.top()),
                        area.max,
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            &mut page_ui
        };
        // The page takes the whole height of the window, even when its
        // content is shorter: without `auto_shrink(false)`, a resizable
        // `egui::Window` snaps to the height of its
        // content, and it could not be enlarged beyond. The same setting
        // makes it scroll when the window is smaller than the page.
        if chosen_tab == PlotSettingsTab::Series {
            // Two columns that each scroll: no common scrolling.
            let mut side = SideState::of(spec, edit.selected_panel);
            let text = spec.legend_text_of(edit.selected_panel).clone();
            if let Some(panel) = spec.panels.get_mut(edit.selected_panel) {
                commit |= curve_settings_page(
                    ui,
                    panel,
                    edit.selected_panel,
                    &text,
                    tree,
                    &mut edit.selected_series,
                    &mut edit.selected_group,
                    &mut edit.series_click,
                    &mut edit.group_click,
                    &mut env,
                    &pick,
                    drag,
                    &mut gradient_actions,
                    &mut side,
                );
            }
            if let Some((layer, lead, group)) = side.apply(spec, &mut edit.side_moves) {
                edit.selected_panel = layer;
                edit.selected_series = lead;
                edit.selected_group = group;
                edit.series_click = Default::default();
                edit.group_click = Default::default();
                edit.side_moved = true;
            }
            // The page chosen in the list is also the selection of the graph,
            // as a click in the Object Manager (#510).
            use stokesforge_app_state::object_manager::VisibilityTarget as T;
            let target = match edit.selected_group {
                Some(group) => T::SeriesGroup(stokesforge_plot::SeriesGroupRef {
                    panel: edit.selected_panel,
                    group,
                }),
                None => T::Series(stokesforge_plot::SeriesRef {
                    panel: edit.selected_panel,
                    index: edit.selected_series,
                }),
            };
            outcome.list_target = Some(target);
            let layer = edit.selected_panel;
            let as_group = |group: u32| {
                T::SeriesGroup(stokesforge_plot::SeriesGroupRef {
                    panel: layer,
                    group,
                })
            };
            let as_curve = |index: usize| {
                T::Series(stokesforge_plot::SeriesRef {
                    panel: layer,
                    index,
                })
            };
            if let Some(lead) = edit.selected_group {
                // In the order of addition, as for curves.
                let added = &edit.group_click.added;
                let mut others: Vec<u32> = edit
                    .group_click
                    .selection
                    .iter()
                    .copied()
                    .filter(|group| *group != lead)
                    .collect();
                others.sort_by_key(|group| {
                    added.iter().position(|a| a == group).unwrap_or(usize::MAX)
                });
                outcome.list_others = others.into_iter().map(as_group).collect();
                outcome.list_anchor = edit.group_click.anchor.map(as_group);
            } else {
                outcome.list_others = super::curve_settings::selected_set(
                    &edit.series_click,
                    edit.selected_series,
                    edit.selected_group,
                )
                .into_iter()
                .filter(|rank| *rank != edit.selected_series)
                .map(as_curve)
                .collect();
                // In the order of addition (not list order), so that the figure
                // keeps "the curve added last before the lead" (#705).
                let added = &edit.series_click.added;
                outcome.list_others.sort_by_key(|target| match target {
                    T::Series(series) => added
                        .iter()
                        .position(|a| *a == series.index)
                        .unwrap_or(usize::MAX),
                    _ => usize::MAX,
                });
                outcome.list_anchor = edit.series_click.anchor.map(as_curve);
            }
        } else if chosen_tab == PlotSettingsTab::Essentials {
            let layout = dialog_layout(
                ui.ctx(),
                settings.graph,
                spec,
                published.clone(),
                (&bind_tree, revision),
            );
            let mut asked = None;
            commit |= essentials_page(
                ui,
                spec,
                Essentials {
                    tree: &bind_tree,
                    layout: layout.as_ref(),
                    size_lock: &mut size_lock,
                    unit,
                    bounds,
                    pick: &pick,
                    asked: &mut asked,
                    buttons: Vec::new(),
                },
            );
            // « More… » is a pick like a row of the tree (#498).
            if let Some(more) = asked {
                picked = Some(SettingsNode {
                    tab: more.tab,
                    layer: more.layer.unwrap_or(edit.selected_panel),
                    axis: more.axis.unwrap_or(chosen_axis),
                });
            }
            for (layer, place) in take_range_touched(ui.ctx()) {
                if !pick.refused() {
                    if let Some(field) = range_field(spec, layer, place) {
                        outcome.range_write.push((layer, field));
                    }
                }
            }
            // Each Auto computes from the draft the typed bounds are in.
            for (layer, place) in take_auto_asked(ui.ctx()) {
                if let Some(before) = target_axis(spec, layer, place).map(|axis| axis.clone()) {
                    commit |= write_auto_range(spec, layer, place, &before, &bind_tree, margins);
                }
            }
        } else if chosen_tab == PlotSettingsTab::Theme {
            // The picker scrolls and the controls stay in view at the foot of
            // the page (#542): no common scrolling.
            if let Some(tab) = theme_tab.as_mut() {
                theme_manager(
                    ui,
                    drawings.get_or_insert_with(Drawings::new),
                    tab,
                    &mut theme_actions,
                );
            }
        } else if chosen_tab == PlotSettingsTab::Axes {
            // Two levels (S-L9, #393): the vertical axis strip stays fixed and
            // only the page of the axis scrolls, so no common scrolling.
            let before = target_axis(spec, edit.selected_panel, chosen_axis).cloned();
            commit |= axes_settings_page(
                ui,
                spec,
                edit.selected_panel,
                (&mut chosen_axis, &mut chosen_section),
                bounds
                    .iter()
                    .find(|bounds| bounds.index == edit.selected_panel)
                    .copied(),
                &mut env,
                &pick,
            );
            drawn_section = Some(chosen_section);
            // A range typed or asked for removes the zoom of that axis (#583),
            // unless a field refused its draft this pass (#498).
            for (layer, place) in take_range_touched(ui.ctx()) {
                if !pick.refused() {
                    if let Some(field) = range_field(spec, layer, place) {
                        outcome.range_write.push((layer, field));
                    }
                }
            }
            // The Auto button computes once and writes (#529).
            for (layer, place) in take_auto_asked(ui.ctx()) {
                if let Some(before) = &before {
                    commit = write_auto_range(spec, layer, place, before, &bind_tree, margins);
                }
            }
        } else {
            stokesforge_widgets::theme::page_scroll_area()
                .auto_shrink([false, false])
                .id_salt(("plot_page", chosen_tab, edit.selected_panel))
                .show(ui, |ui| {
                    // The size of the draft as drawn, for the pages that show it.
                    let layout = || {
                        dialog_layout(
                            ui.ctx(),
                            settings.graph,
                            spec,
                            published.clone(),
                            (&bind_tree, revision),
                        )
                    };
                    match chosen_tab {
                        PlotSettingsTab::Graph => {
                            commit |= graph_settings_page(ui, spec, &mut env);
                        }
                        PlotSettingsTab::Size => {
                            let layout = layout();
                            commit |= size_page(
                                ui,
                                (&bind_tree, layout.as_ref()),
                                spec,
                                &mut size_lock,
                                unit,
                            );
                        }
                        PlotSettingsTab::PlotArea => {
                            let layout = layout();
                            commit |= plot_area_settings_page(
                                ui,
                                spec,
                                edit.selected_panel,
                                layout.as_ref(),
                                unit,
                                &mut env,
                            );
                        }
                        PlotSettingsTab::ReferenceLines => {
                            commit |= reference_lines_page(
                                ui,
                                spec,
                                edit.selected_panel,
                                &pick,
                                &mut env,
                            );
                        }
                        PlotSettingsTab::Legend => {
                            let scale = TextBasis::of(spec);
                            let holder = edit.selected_panel;
                            let plots = (0..spec.panels.len())
                                .filter(|&index| spec.plot_base(index) == index)
                                .count();
                            let mut whole = spec.figure_legend() == Some(holder);
                            let offered = plots > 1 || whole;
                            if let Some(panel) = spec.panels.get_mut(holder) {
                                commit |= legend_editor(
                                    ui,
                                    &mut panel.legend,
                                    offered.then_some(&mut whole),
                                    &legend_columns,
                                    scale,
                                    &mut env,
                                );
                            }
                            spec.set_legend_whole_figure(holder, whole);
                        }
                        PlotSettingsTab::ColorBar => {
                            let scale = TextBasis::of(spec);
                            if let Some(panel) = spec.panels.get_mut(edit.selected_panel) {
                                commit |= super::color_bar_settings::color_bar_editor(
                                    ui,
                                    panel,
                                    tree,
                                    &bar_columns,
                                    scale,
                                );
                            }
                        }
                        // These have their own layout: see above.
                        PlotSettingsTab::Axes
                        | PlotSettingsTab::Series
                        | PlotSettingsTab::Essentials
                        | PlotSettingsTab::Theme => {}
                    }
                });
        }
        if let Some(node) = picked.filter(|_| !pick.refused()) {
            // An axis reached from another page opens on the sub-tab last drawn.
            if node.tab == PlotSettingsTab::Axes && chosen_tab != PlotSettingsTab::Axes {
                chosen_section = last_section;
            }
            chosen_tab = node.tab;
            edit.selected_panel = node.layer;
            chosen_axis = node.axis;
            // Only now: a field that refused its draft keeps the focus.
            ui.memory_mut(|memory| memory.request_focus(tree_focus_id()));
            ui.ctx().request_repaint();
        }
    }
    if commit {
        state.commit_plot_edit();
    }
    for action in gradient_actions {
        state.dispatch(action);
    }
    for action in theme_actions {
        state.dispatch(action);
    }
    for request in env.requests {
        state.dispatch(match request.edit {
            SavedColorEdit::Save => Action::SaveColor {
                usage: request.usage,
                color: request.color,
                target: request.target,
            },
            SavedColorEdit::Remove => Action::RemoveSavedColor {
                usage: request.usage,
                color: request.color,
                target: request.target,
            },
        });
    }
    if let Some(section) = drawn_section {
        state.set_axis_section(section);
    }
    if size_lock != size_lock_before {
        state.set_size_lock(settings.graph, size_lock);
    }
    if let Some(current) = state.plot_settings_mut() {
        current.tab = chosen_tab;
        current.axis = chosen_axis;
        current.section = chosen_section;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::axis_labels::notation_options;
    use super::axis_scale::scale_options;
    use super::curve_fields::{
        legend_position_label, line_style_label, plot_type_label, symbol_shape_label,
    };
    use super::{plot_settings_contents, BodyInputs, BodyOutcome, PanelBounds};
    use stokesforge_app_state::state::{Action, AppState, AxisSection, PlotSettingsTab};
    use stokesforge_app_state::tr;
    use stokesforge_core::{NodeId, Project};
    use stokesforge_plot::{LegendPosition, LineStyle, PanelSpec, PlotSpec, PlotType, SymbolShape};
    use stokesforge_plot::{RawVariant, SeriesSpec};
    use stokesforge_session::Session;
    use stokesforge_shared_pieces::object_dnd::Live;
    use stokesforge_shared_pieces::theme_picker::Drawings;
    use stokesforge_ui_testkit::{distinct, image, text_exact, texts, xy_columns, Text};

    pub(super) fn is_painted(texts: &[Text], wanted: &str) -> bool {
        texts.iter().any(|t| t.text == wanted)
    }

    pub(super) fn click_event(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// The first panel, mutable (`Panels` can only be indexed for reading).
    pub(super) fn first_panel(spec: &mut PlotSpec) -> &mut PanelSpec {
        spec.panels.get_mut(0).unwrap()
    }

    pub(super) fn unknown() -> PlotType {
        PlotType::Unknown(RawVariant {
            name: "Violin".into(),
            payload: Vec::new(),
        })
    }

    /// The plot types offered by the list: all, except the unknown. The
    /// `match` without `_` forces coming back here when a variant is added.
    fn known_types() -> Vec<PlotType> {
        let all = [
            PlotType::Scatter,
            PlotType::Line,
            PlotType::LineScatter,
            PlotType::Bar,
            PlotType::Histogram,
            PlotType::ErrorBar,
        ];
        for plot_type in all.iter().cloned().chain([unknown()]) {
            match plot_type {
                PlotType::Scatter
                | PlotType::Line
                | PlotType::LineScatter
                | PlotType::Bar
                | PlotType::Histogram
                | PlotType::ErrorBar
                | PlotType::Unknown(_) => {}
            }
        }
        all.to_vec()
    }

    fn styles() -> [LineStyle; 5] {
        let all = [
            LineStyle::None,
            LineStyle::Solid,
            LineStyle::Dash,
            LineStyle::Dot,
            LineStyle::DashDot,
        ];
        for style in all {
            match style {
                LineStyle::None
                | LineStyle::Solid
                | LineStyle::Dash
                | LineStyle::Dot
                | LineStyle::DashDot => {}
            }
        }
        all
    }

    fn symbol_shapes() -> [SymbolShape; 7] {
        let all = [
            SymbolShape::None,
            SymbolShape::Circle,
            SymbolShape::Square,
            SymbolShape::Triangle,
            SymbolShape::Diamond,
            SymbolShape::Plus,
            SymbolShape::Cross,
        ];
        for shape in all {
            match shape {
                SymbolShape::None
                | SymbolShape::Circle
                | SymbolShape::Square
                | SymbolShape::Triangle
                | SymbolShape::Diamond
                | SymbolShape::Plus
                | SymbolShape::Cross => {}
            }
        }
        all
    }

    fn positions() -> [LegendPosition; 4] {
        let all = [
            LegendPosition::TopLeft,
            LegendPosition::TopRight,
            LegendPosition::BottomLeft,
            LegendPosition::BottomRight,
        ];
        for position in all {
            match position {
                LegendPosition::TopLeft
                | LegendPosition::TopRight
                | LegendPosition::BottomLeft
                | LegendPosition::BottomRight => {}
            }
        }
        all
    }

    /// #499: the break label sits between two ticked groups only (none after
    /// the last). Witness: a break on every group fails.
    #[test]
    fn breaks_sit_between_ticked_groups() {
        use crate::color_bar_settings::groups_with_a_break;
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let bar = |groups: &[u32]| ColorBarSpec {
            segments: groups.iter().map(|g| ColorBarSegment::new(*g)).collect(),
            ..ColorBarSpec::default()
        };
        assert_eq!(
            groups_with_a_break(&bar(&[]), &[1, 2, 3]),
            Vec::<u32>::new()
        );
        assert_eq!(
            groups_with_a_break(&bar(&[2]), &[1, 2, 3]),
            Vec::<u32>::new()
        );
        // A free group in the middle does not break the chain of two.
        assert_eq!(groups_with_a_break(&bar(&[3, 1]), &[1, 2, 3]), [1]);
        assert_eq!(groups_with_a_break(&bar(&[1, 2, 3]), &[1, 2, 3]), [1, 2]);
    }

    /// Each dropdown list of the properties shows choices that can be
    /// told apart, over all variants; the unknown type has its own
    /// label, distinct from the known types.
    #[test]
    fn the_choices_of_one_list_have_distinct_labels() {
        let mut types = known_types();
        types.push(unknown());
        distinct(&types, plot_type_label);
        distinct(&styles(), |style| line_style_label(*style));
        distinct(&symbol_shapes(), |shape| symbol_shape_label(*shape));
        distinct(&positions(), |position| legend_position_label(*position));
        // The label follows the variant, not its content.
        let other = PlotType::Unknown(RawVariant {
            name: "Polar".into(),
            payload: vec![1],
        });
        assert_eq!(plot_type_label(&other), plot_type_label(&unknown()));
    }

    /// A one-series graph (B as a function of A) in a session: the state the
    /// body is painted from. The field keeps alive what the state depends on.
    struct Harness {
        state: AppState,
        graph: NodeId,
        _session: Session,
    }

    fn harness() -> Harness {
        harness_with(|_| {})
    }

    fn harness_with(adjust: impl FnOnce(&mut PlotSpec)) -> Harness {
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let mut spec = PlotSpec::default().with_panels(panel);
        adjust(&mut spec);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        Harness {
            state,
            graph,
            _session: session,
        }
    }

    /// The record the shell would fill: nothing published, the slots handed in.
    fn inputs<'a>(
        bounds: &'a [PanelBounds],
        formula_help_hidden: bool,
        drawings: &'a mut Option<Drawings>,
        drag: &'a mut Option<Live>,
    ) -> BodyInputs<'a> {
        BodyInputs {
            layout: None,
            bounds,
            formula_help_hidden,
            drawings,
            drag,
        }
    }

    /// One frame of the body in a bare frame (no dialog around it), from what
    /// the shell would have read: no published layout, `bounds` for the graph.
    fn paint_body(
        context: &egui::Context,
        harness: &mut Harness,
        bounds: &[PanelBounds],
        formula_help_hidden: bool,
    ) -> (BodyOutcome, Vec<egui::epaint::ClippedShape>) {
        let settings = harness.state.plot_settings().expect("the window is open");
        harness.state.begin_plot_edit(settings.graph);
        harness.state.init_plot_edit_panel(settings.graph, 0);
        let tree = harness.state.tree().clone();
        let (mut drawings, mut drag) = (None, None);
        let mut outcome = BodyOutcome::default();
        let shapes = image(context, Vec::new(), |ui| {
            outcome = plot_settings_contents(
                ui,
                &mut harness.state,
                &tree,
                settings,
                inputs(bounds, formula_help_hidden, &mut drawings, &mut drag),
            );
        });
        (outcome, shapes)
    }

    /// Does the bubble of the "?" icon on the row labelled `row` of `tab` carry
    /// the formula syntax reminder, with the preference `hidden` handed to the
    /// body? The pointer is moved along the row until a bubble opens.
    fn memo_on_row(tab: PlotSettingsTab, row: &str, hidden: bool) -> bool {
        let context = stokesforge_ui_testkit::context();
        egui_extras::install_image_loaders(&context);
        stokesforge_widgets::theme::install(&context);
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let mut harness = harness_with(|spec| {
            let text = &mut spec.panels.get_mut(0).unwrap().legend.text;
            text.from = stokesforge_plot::LegendTextFrom::Custom;
            text.template = "#ln".to_owned();
        });
        harness.state.dispatch(Action::OpenPlotSettings {
            graph: harness.graph,
            tab,
            axis: None,
            section: Some(AxisSection::Axis),
        });
        let mut painted = Vec::new();
        for _ in 0..4 {
            painted = texts(&paint_body(&context, &mut harness, &[], hidden).1);
        }
        let at = text_exact(&painted, row).center;
        let memo = tr!("plot-math-memo-header");
        for step in 0..300 {
            let pointer = egui::pos2(at.x + 8.0 * step as f32, at.y);
            paint_body_with(&context, &mut harness, hidden, pointer);
            if is_painted(
                &paint_body_with(&context, &mut harness, hidden, pointer),
                &memo,
            ) {
                return true;
            }
        }
        false
    }

    /// One frame of the body with the pointer at `pointer`; the texts painted.
    fn paint_body_with(
        context: &egui::Context,
        harness: &mut Harness,
        hidden: bool,
        pointer: egui::Pos2,
    ) -> Vec<Text> {
        let settings = harness.state.plot_settings().expect("the window is open");
        harness.state.begin_plot_edit(settings.graph);
        let tree = harness.state.tree().clone();
        let (mut drawings, mut drag) = (None, None);
        texts(&image(
            context,
            vec![egui::Event::PointerMoved(pointer)],
            |ui| {
                plot_settings_contents(
                    ui,
                    &mut harness.state,
                    &tree,
                    settings,
                    inputs(&[], hidden, &mut drawings, &mut drag),
                );
            },
        ))
    }

    /// The body and the slots the shell keeps between its frames.
    struct Frames {
        harness: Harness,
        drawings: Option<Drawings>,
        drag: Option<Live>,
    }

    /// The draft order of the series of the first layer.
    fn draft_order(frames: &mut Frames) -> Vec<String> {
        let graph = frames.harness.graph;
        let edit = frames
            .harness
            .state
            .plot_edit_mut()
            .filter(|e| e.graph == graph);
        edit.expect("a draft is open").spec.panels[0]
            .series
            .iter()
            .map(|series| series.name.clone())
            .collect()
    }

    /// #703: the drag slot handed in the record lives across the frames of one
    /// gesture, so a row of the Series list dragged onto another reorders the
    /// draft. Witness: the body handing `&mut None` to the Series page instead
    /// of the record's `drag` leaves the order as it was.
    #[test]
    fn the_drag_slot_of_the_record_carries_a_series_row_drag_across_frames() {
        use egui_kittest::kittest::{NodeT, Queryable};
        let mut harness = harness_with(|spec| {
            let panel = first_panel(spec);
            let mut second = panel.series[0].clone();
            panel.series[0].name = "A".into();
            second.name = "B".into();
            panel.series.push(second);
        });
        harness.state.dispatch(Action::OpenPlotSettings {
            graph: harness.graph,
            tab: PlotSettingsTab::Series,
            axis: None,
            section: None,
        });
        let mut kit = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui, frames: &mut Frames| {
                    let settings = frames.harness.state.plot_settings().expect("open");
                    frames.harness.state.begin_plot_edit(settings.graph);
                    let tree = frames.harness.state.tree().clone();
                    let Frames {
                        harness,
                        drawings,
                        drag,
                    } = frames;
                    plot_settings_contents(
                        ui,
                        &mut harness.state,
                        &tree,
                        settings,
                        inputs(&[], false, drawings, drag),
                    );
                },
                Frames {
                    harness,
                    drawings: None,
                    drag: None,
                },
            );
        kit.ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&kit.ctx);
        kit.run();
        // The handle of a row of the Series list: the button of its name.
        fn row(kit: &egui_kittest::Harness<'_, Frames>, name: &str) -> egui::Rect {
            kit.query_all_by_label(name)
                .find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button)
                .expect("the row is in the list")
                .rect()
        }
        assert_eq!(draft_order(kit.state_mut()), ["A", "B"]);
        let from = row(&kit, "A").center();
        let target = row(&kit, "B");
        let to = egui::pos2(target.center().x, target.top() + 1.0);
        kit.hover_at(from);
        kit.step();
        kit.drag_at(from);
        kit.step();
        kit.hover_at(from + egui::vec2(14.0, 0.0));
        kit.step();
        kit.hover_at(from + egui::vec2(20.0, 0.0));
        kit.step();
        for _ in 0..3 {
            kit.hover_at(to);
            kit.step();
        }
        kit.drop_at(to);
        kit.run();
        assert_eq!(draft_order(kit.state_mut()), ["B", "A"]);
    }

    /// W6 (#148): the preference the shell hands in reaches the formula fields
    /// (an axis title) and the legend Template row: shown, the bubble of the
    /// "?" holds the syntax reminder; hidden, the icon stays as a plain "?"
    /// with the field's own hint and no reminder. Witness: dropping the write
    /// of the preference at the head of the body, or either read, leaves the
    /// reminder in the hidden case.
    #[test]
    fn the_formula_help_preference_handed_in_reaches_every_formula_field() {
        for (tab, row) in [
            (PlotSettingsTab::Axes, tr!("plot-axes-title")),
            (PlotSettingsTab::Legend, tr!("plot-legend-template")),
        ] {
            assert!(
                memo_on_row(tab, &row, false),
                "{tab:?}: shown, the reminder"
            );
            assert!(
                !memo_on_row(tab, &row, true),
                "{tab:?}: hidden, no reminder"
            );
        }
    }

    /// #715: the Theme tab asks for one more pass while the height of its
    /// controls row is not the remembered one, and no more once it is. Witness:
    /// the write of the height at the end of the page removed asks for a repaint
    /// on every pass.
    #[test]
    fn the_theme_tab_asks_for_no_repaint_once_its_controls_height_is_stable() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness();
        harness.state.dispatch(Action::OpenPlotSettings {
            graph: harness.graph,
            tab: PlotSettingsTab::Theme,
            axis: None,
            section: None,
        });
        for _ in 0..4 {
            paint_body(&context, &mut harness, &[], false);
        }
        paint_body(&context, &mut harness, &[], false);
        assert!(
            !context.has_requested_repaint(),
            "stable: no repaint asked on the following pass"
        );
    }

    /// The body draws each tab from literal inputs, with the shell nowhere in
    /// reach: the page of the chosen tab is painted, and nothing is committed,
    /// no row of the Series list is chosen outside its page and no range is
    /// written by a frame that only draws. Witness: a body that reads another
    /// tab's page, or that returns a write for a frame with no gesture.
    #[test]
    fn the_body_draws_each_tab_from_its_arguments_and_returns_nothing_to_act_on() {
        let context = stokesforge_ui_testkit::context();
        let cases = [
            (PlotSettingsTab::Graph, tr!("plot-stale-warning")),
            (PlotSettingsTab::Axes, tr!("plot-axes-scale")),
            (PlotSettingsTab::Series, tr!("plot-series-line-width")),
            (PlotSettingsTab::Legend, tr!("plot-legend-show")),
            (PlotSettingsTab::Theme, tr!("themes-manage")),
        ];
        for (tab, own) in cases {
            let mut harness = harness();
            harness.state.dispatch(Action::OpenPlotSettings {
                graph: harness.graph,
                tab,
                axis: None,
                section: None,
            });
            let bounds = [PanelBounds {
                index: 0,
                bottom: Some((0.0, 2.0)),
                ..Default::default()
            }];
            paint_body(&context, &mut harness, &bounds, false);
            let (outcome, shapes) = paint_body(&context, &mut harness, &bounds, false);
            let painted = texts(&shapes);
            assert!(is_painted(&painted, &own), "{tab:?}: {own:?} not painted");
            assert!(
                outcome.range_write.is_empty(),
                "{tab:?}: no gesture, no write"
            );
            assert_eq!(
                outcome.list_target.is_some(),
                tab == PlotSettingsTab::Series,
                "{tab:?}: the list row is returned while the Series page is drawn"
            );
        }
    }

    /// #689: the Notation list holds the four notations and the Scale list the
    /// nine scales of origin (S-C1), in the order the model gives. The shell
    /// window test paints them and picks.
    #[test]
    fn the_scale_list_has_nine_options_and_the_notation_list_four() {
        assert_eq!(scale_options().len(), 9);
        assert_eq!(notation_options().len(), 4);
    }

    /// #499: below the frame the bar is horizontal, on the right it is
    /// vertical, in a corner it is free, and a dragged bar has its own place
    /// (the shell's window test clicks the Orientation choice).
    #[test]
    fn a_color_bar_place_forces_its_orientation_only_when_it_has_one() {
        use crate::color_bar_settings::forced_orientation;
        use stokesforge_plot::{ColorBarOrientation, ColorBarPosition, ColorBarSpec};
        let forced = |position, anchor| {
            forced_orientation(&ColorBarSpec {
                position,
                anchor,
                ..ColorBarSpec::default()
            })
        };
        assert_eq!(
            forced(ColorBarPosition::Below, None),
            Some(ColorBarOrientation::Horizontal)
        );
        assert_eq!(
            forced(ColorBarPosition::Right, None),
            Some(ColorBarOrientation::Vertical)
        );
        assert_eq!(forced(ColorBarPosition::TopLeft, None), None);
        assert_eq!(
            forced(
                ColorBarPosition::Below,
                Some(stokesforge_plot::TextAnchor::new(0.5, 0.5))
            ),
            None,
            "a dragged bar has its own place"
        );
    }

    /// The Essentials page (#686), driven through the body. `width` bounds it,
    /// the testkit screen being wide enough for two columns.
    struct Essentials {
        context: egui::Context,
        harness: Harness,
        width: f32,
        /// The range writes of every frame so far.
        writes: Vec<(usize, stokesforge_plot::AxisSide)>,
    }

    impl Essentials {
        fn new() -> Self {
            let mut harness = harness();
            harness.state.dispatch(Action::OpenPlotSettings {
                graph: harness.graph,
                tab: PlotSettingsTab::Essentials,
                axis: None,
                section: None,
            });
            Self {
                context: stokesforge_ui_testkit::context(),
                harness,
                width: 1400.0,
                writes: Vec::new(),
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Text> {
            let settings = self.harness.state.plot_settings().expect("open");
            self.harness.state.begin_plot_edit(settings.graph);
            self.harness.state.init_plot_edit_panel(settings.graph, 0);
            let tree = self.harness.state.tree().clone();
            let bounds = [PanelBounds {
                index: 0,
                bottom: Some((5.0, 20.0)),
                left: Some((7.0, 30.0)),
                ..Default::default()
            }];
            let (mut drawings, mut drag) = (None, None);
            let mut outcome = BodyOutcome::default();
            let width = self.width;
            let shapes = image(&self.context, events, |ui| {
                ui.allocate_ui(egui::vec2(width, ui.available_height()), |ui| {
                    outcome = plot_settings_contents(
                        ui,
                        &mut self.harness.state,
                        &tree,
                        settings,
                        inputs(&bounds, false, &mut drawings, &mut drag),
                    );
                });
            });
            self.writes.extend(outcome.range_write);
            texts(&shapes)
        }

        fn settled(&mut self) -> Vec<Text> {
            for _ in 0..3 {
                self.frame(Vec::new());
            }
            self.frame(Vec::new())
        }

        /// The occurrences of `label` right of the tree, top to bottom.
        fn on_page(&mut self, label: &str) -> Vec<egui::Pos2> {
            let painted = self.settled();
            // Past the centre of every row of the tree.
            let edge = 140.0;
            let mut found: Vec<egui::Pos2> = painted
                .iter()
                .filter(|t| t.text == label && t.center.x > edge)
                .map(|t| t.center)
                .collect();
            found.sort_by(|a, b| a.y.total_cmp(&b.y));
            found
        }

        fn click_at(&mut self, pos: egui::Pos2) {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![click_event(pos, true)]);
            self.frame(vec![click_event(pos, false)]);
            self.frame(Vec::new());
        }

        /// Replaces the content of the field showing `shown`, without leaving it.
        fn overtype(&mut self, shown: &str, typed: &str) {
            let pos = self.on_page(shown)[0];
            self.click_at(pos);
            let all = egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            };
            self.frame(vec![all]);
            self.frame(vec![egui::Event::Text(typed.into())]);
        }

        fn draft(&self) -> PlotSpec {
            self.harness.state.plot_edit().unwrap().spec.clone()
        }

        fn tab(&self) -> PlotSettingsTab {
            self.harness.state.plot_settings().unwrap().tab
        }
    }

    fn axis_title(side: &str) -> String {
        tr!("plot-target-axis", side = side)
    }

    /// #686: hovering or pressing a « More… » moves nothing on the page.
    /// Witness: `ui.small_button` in the block.
    #[test]
    fn essentials_stays_still_under_the_pointer_on_more() {
        let mut page = Essentials::new();
        let placed = |page: &mut Essentials| -> Vec<(String, egui::Pos2)> {
            let texts = page.settled();
            texts.iter().map(|t| (t.text.clone(), t.center)).collect()
        };
        let rest = placed(&mut page);
        for more in page.on_page(&tr!("plot-essentials-more")) {
            page.frame(vec![egui::Event::PointerMoved(more)]);
            assert_eq!(placed(&mut page), rest, "hovered at {more:?}");
            page.frame(vec![click_event(more, true)]);
            assert_eq!(placed(&mut page), rest, "pressed at {more:?}");
            // Released away, so that nothing is clicked.
            page.frame(vec![egui::Event::PointerMoved(egui::Pos2::ZERO)]);
            page.frame(vec![click_event(egui::Pos2::ZERO, false)]);
        }
    }

    /// #686: a bound typed in an axis block writes that axis only. Witness:
    /// an axis block that writes the other axis of the layer.
    #[test]
    fn essentials_writes_a_typed_bound_on_its_axis_only() {
        let mut page = Essentials::new();
        page.settled();
        let before = page.draft();
        page.overtype("5", "3");
        page.frame(vec![stokesforge_ui_testkit::key(egui::Key::Enter)]);
        let after = page.draft();
        assert_eq!(after.panels[0].bottom.range_min, Some(3.0));
        assert_eq!(after.panels[0].left, before.panels[0].left);
        assert_eq!(page.writes, vec![(0, stokesforge_plot::AxisSide::Bottom)]);
    }

    /// #686: typing on one axis then Auto on another writes both, in the pass
    /// that does both, as one undo step. Witness: a one-value slot instead of
    /// the list.
    #[test]
    fn essentials_keeps_both_writes_of_a_typed_bound_and_an_auto() {
        let mut page = Essentials::new();
        let graph = page.harness.graph;
        // A range Auto has to replace, in the draft.
        page.settled();
        let settings = page.harness.state.plot_settings().unwrap();
        page.harness.state.begin_plot_edit(settings.graph);
        let edit = page.harness.state.plot_edit_mut().unwrap();
        let left = &mut edit.spec.panels.get_mut(0).unwrap().left;
        (left.auto_range, left.range_min, left.range_max) = (false, Some(100.0), Some(200.0));
        let auto = page.on_page(&tr!("plot-axes-from-auto"));
        let before = page.harness.state.plot_spec(graph).unwrap();
        page.overtype("5", "3");
        page.click_at(auto[1]);
        assert!(page
            .writes
            .contains(&(0, stokesforge_plot::AxisSide::Bottom)));
        assert!(page.writes.contains(&(0, stokesforge_plot::AxisSide::Left)));
        let after = page.harness.state.plot_spec(graph).unwrap();
        assert_eq!(after.panels[0].bottom.range_min, Some(3.0));
        assert_ne!(after.panels[0].left.range_min, Some(100.0));
        page.harness.state.close_plot_settings();
        page.harness.state.dispatch(Action::Undo);
        assert_eq!(page.harness.state.plot_spec(graph).unwrap(), before);
    }

    /// Opens `tab` anew, with the sub-tab left as it is.
    fn reopen(page: &mut Essentials, tab: PlotSettingsTab) {
        page.harness.state.close_plot_settings();
        page.harness.state.dispatch(Action::OpenPlotSettings {
            graph: page.harness.graph,
            tab,
            axis: None,
            section: None,
        });
    }

    /// The « More… » on the line of the last heading `title`.
    fn more_of(page: &mut Essentials, title: &str) -> egui::Pos2 {
        let title = *page.on_page(title).last().expect("block");
        page.on_page(&tr!("plot-essentials-more"))
            .into_iter()
            .filter(|more| more.x > title.x)
            .min_by(|a, b| {
                let off = |p: &egui::Pos2| (p.y - title.y).abs() * 1000.0 + p.x;
                off(a).total_cmp(&off(b))
            })
            .expect("More")
    }

    /// Draws the Labels sub-tab once, then comes back to Essentials with a
    /// second layer in its own cell.
    fn after_the_labels_sub_tab() -> Essentials {
        let mut page = Essentials::new();
        page.harness.state.dispatch(Action::AddCell {
            graph: page.harness.graph,
            panel: 0,
            side: stokesforge_core::compose::CellSide::Right,
            columns: Vec::new(),
        });
        page.harness.state.dispatch(Action::OpenPlotSettings {
            graph: page.harness.graph,
            tab: PlotSettingsTab::Axes,
            axis: None,
            section: Some(AxisSection::Labels),
        });
        page.settled();
        reopen(&mut page, PlotSettingsTab::Essentials);
        page
    }

    fn assert_labels_of_the_second_left_axis(page: &Essentials) {
        let settings = page.harness.state.plot_settings().unwrap();
        assert_eq!(settings.tab, PlotSettingsTab::Axes);
        assert_eq!(settings.axis, stokesforge_app_state::state::PlotAxis::Left);
        assert_eq!(page.harness.state.plot_edit().unwrap().selected_panel, 1);
        assert_eq!(settings.section, AxisSection::Labels);
    }

    /// #686: « More… » of an axis leads to the sub-tab last drawn, even after
    /// the window was closed. Witness: the default sub-tab instead.
    #[test]
    fn essentials_more_reopens_the_last_axis_sub_tab() {
        let mut page = after_the_labels_sub_tab();
        let more = more_of(&mut page, &axis_title("left"));
        page.click_at(more);
        page.settled();
        assert_labels_of_the_second_left_axis(&page);
    }

    /// #686: a tree row of an axis, clicked from another page, does the same.
    /// Witness: the sub-tab of the freshly opened window, Scale.
    #[test]
    fn a_tree_pick_of_an_axis_reopens_the_last_sub_tab() {
        let mut page = after_the_labels_sub_tab();
        let row = page
            .settled()
            .iter()
            .filter(|t| t.text == axis_title("left") && t.center.x < 140.0)
            .map(|t| t.center)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .expect("row");
        page.click_at(row);
        page.settled();
        assert_labels_of_the_second_left_axis(&page);
    }

    /// #686, #498: a bound that cannot be read keeps the page. Witness: a
    /// pick applied without reading the refusal.
    #[test]
    fn essentials_more_waits_for_an_unreadable_bound() {
        let mut page = Essentials::new();
        let more = page.on_page(&tr!("plot-essentials-more"));
        page.overtype("5", "3");
        page.click_at(more[0]);
        assert_ne!(
            page.tab(),
            PlotSettingsTab::Essentials,
            "control: a readable draft leaves"
        );
        let mut page = Essentials::new();
        page.overtype("5", "abc");
        page.click_at(more[0]);
        assert_eq!(page.tab(), PlotSettingsTab::Essentials);
        assert!(!page.on_page("abc").is_empty(), "the draft stays");
    }

    /// #686: the « More… » of the Graph and Legend blocks lead to their pages,
    /// and each layer has its heading once there are two. Witness: the two
    /// blocks asking for the same page.
    #[test]
    fn essentials_graph_and_legend_blocks_lead_to_their_pages() {
        for tab in [PlotSettingsTab::Graph, PlotSettingsTab::Legend] {
            let title = tab.label();
            let mut page = Essentials::new();
            let more = more_of(&mut page, &title);
            page.click_at(more);
            assert_eq!(page.tab(), tab);
        }
        let layer = |index: usize| tr!("object-manager-layer", index = index);
        let mut page = Essentials::new();
        assert!(page.on_page(&layer(1)).is_empty(), "one layer, no heading");
        page.harness.state.close_plot_settings();
        page.harness.state.dispatch(Action::AddCell {
            graph: page.harness.graph,
            panel: 0,
            side: stokesforge_core::compose::CellSide::Right,
            columns: Vec::new(),
        });
        reopen(&mut page, PlotSettingsTab::Essentials);
        // Over its axes and over its legend.
        assert_eq!(page.on_page(&layer(1)).len(), 2);
        assert_eq!(page.on_page(&layer(2)).len(), 2);
    }

    /// #686: one column at the default width, two when both fit unwrapped, and
    /// the rows keep their places. Witness: a minimum column of 280 wraps the
    /// From row; a gutter left as the spacing of the columns moves « to ».
    #[test]
    fn essentials_takes_two_columns_only_when_they_fit() {
        let mut page = Essentials::new();
        page.settled();
        let settings = page.harness.state.plot_settings().unwrap();
        page.harness.state.begin_plot_edit(settings.graph);
        page.harness
            .state
            .plot_edit_mut()
            .unwrap()
            .spec
            .panels
            .get_mut(0)
            .unwrap()
            .bottom
            .scale = stokesforge_plot::AxisScale::OffsetReciprocal;
        // The places of the rows relative to their block, and the columns.
        let mut measure = |width: f32| {
            page.width = width;
            let graph = page.on_page(&tr!("plot-tab-general"))[0];
            let bottom = page.on_page(&axis_title("bottom"))[0];
            let left = page.on_page(&axis_title("left"))[0];
            let legend = page.on_page(&PlotSettingsTab::Legend.label())[0];
            let from = page.on_page(&tr!("plot-axes-from"))[0];
            let to = page.on_page(&tr!("analysis-field-to"))[0];
            let auto = page.on_page(&tr!("plot-axes-from-auto"))[0];
            assert!(
                (auto.y - to.y).abs() < 4.0 && (from.y - to.y).abs() < 4.0,
                "{width}: a wrapped From row: {from:?} {to:?} {auto:?}"
            );
            let two = bottom.x > graph.x + 200.0;
            let graph_height = if two { legend.y } else { bottom.y } - graph.y;
            (
                two,
                [
                    graph_height,
                    left.y - bottom.y,
                    to.x - from.x,
                    auto.x - from.x,
                ],
            )
        };
        // Wide enough for one column not to wrap (at 480 it does, by design).
        let (two, one_column) = measure(700.0);
        assert!(!two);
        let mut seen = [false; 2];
        for width in (860..=1060).step_by(10).chain([1400]) {
            let (two, rows) = measure(width as f32);
            seen[usize::from(two)] = true;
            for (row, reference) in rows.iter().zip(one_column) {
                assert!((row - reference).abs() < 1.0, "{width}: {rows:?}");
            }
        }
        assert_eq!(seen, [true; 2], "the widths straddle the threshold");
    }

    /// #686: a mirror side has no block; an overlaid layer's own top and right
    /// have theirs, not the side it does not draw. Witness: a block for every
    /// side.
    #[test]
    fn essentials_shows_the_axes_with_settings_of_their_own() {
        for x_top in [true, false] {
            let mut page = Essentials::new();
            assert!(page.on_page(&axis_title("top")).is_empty());
            assert!(page.on_page(&axis_title("right")).is_empty());
            page.harness.state.close_plot_settings();
            page.harness.state.dispatch(Action::AddLayer {
                graph: page.harness.graph,
                panel: 0,
                x_top,
                y_right: true,
            });
            reopen(&mut page, PlotSettingsTab::Essentials);
            assert_eq!(page.on_page(&axis_title("top")).len(), usize::from(x_top));
            assert_eq!(page.on_page(&axis_title("right")).len(), 1);
        }
    }
}
