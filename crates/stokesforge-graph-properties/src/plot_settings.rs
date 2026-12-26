//! Graph properties, the body of its window and of the column note window
//! (#670): the tab strip, the page of the chosen tab, the editors per family,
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
//! Moved out of `app.rs` (#119), then split by page (#124). The page
//! functions borrow only the draft they need and return the commit
//! request; the common body keeps the child Uis, their identifiers and
//! the order commit → saved colors → page/axis selection.

use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::{
    AxisDerivation, AxisScale, AxisSide, AxisSpec, LegendPosition, LineStyle, PanelSpec, PlotSpec,
    PlotType, SymbolShape, TickDirection,
};

use stokesforge_app_state::cell_sides::{self, PLACES};
use stokesforge_app_state::figure_texts::legend_text_from_label;
use stokesforge_app_state::frame_sizes::{
    free_fields, set_fixed_in_draft, set_free_field_in_draft, set_offset_in_draft,
    set_placement_in_draft, set_size_in_draft, set_total_in_draft, SizeLock, TotalFit,
};
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::{
    parse_x_prime, Action, AppState, PlotAxis, PlotSettings, PlotSettingsTab, SaveTarget,
};
use stokesforge_app_state::tr;
use stokesforge_core::compose::{FigureOffset, FrameAxis, FreeField};
use stokesforge_plot::{LayerPlacement, FALLBACK_FRAME};
use stokesforge_render::pipeline::SizeAxis;
use stokesforge_render_egui::FigureLayout;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv, SavedColorEdit};
use stokesforge_widgets::field_state::{self, FieldIssue};
use stokesforge_widgets::icons::{icon_button, Icon, IconRole, ICON_SIZE};
use stokesforge_widgets::number_field::{
    auto_number_field, auto_number_field_effective, format_value, number_field,
};
use stokesforge_widgets::target_page::{DraftFields, Pick, Plain, TargetPage};
use stokesforge_widgets::theme::FieldWidth;

use super::curve_settings::curve_settings_page;
use super::theme_manager::{theme_manager, ThemeTab};
use stokesforge_shared_pieces::legend_template::{formula_help, legend_template_field};
use stokesforge_shared_pieces::object_dnd::Live;
use stokesforge_shared_pieces::theme_picker::Drawings;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::form::{choice, form, ChoiceOption, Form};
use stokesforge_widgets::hover_help::help_text;
use stokesforge_widgets::tab_strip::{tab_strip, tab_strip_left_with_reasons, TabStripSide};

/// The entries of egui memory this page keeps (#715), each under its own private
/// key: the formula help preference as the body paints it, the two flags the
/// axis pages raise for the window, and the memo of the size layout.
struct FormulaHelpHiddenKey;
impl Key for FormulaHelpHiddenKey {
    type Value = bool;
}
struct RangeTouchedKey;
impl Key for RangeTouchedKey {
    type Value = bool;
}
struct AutoAskedKey;
impl Key for AutoAskedKey {
    type Value = bool;
}
/// What `dialog_layout` last measured: the draft, the revision and the language
/// it was measured for, and the layout.
type LayoutMemo = (
    PlotSpec,
    stokesforge_session::Revision,
    &'static str,
    FigureLayout,
);
struct LayoutMemoKey;
impl Key for LayoutMemoKey {
    type Value = LayoutMemo;
}

/// The Id of the formula help preference: written at the head of
/// [`plot_settings_contents`] from the value the window hands in, read by
/// [`formula_field`].
const FORMULA_HELP_HIDDEN_IN_BODY: &str = "stokesforge_formula_help_hidden_in_body";

/// The preference the body of the window handed in this frame.
fn formula_help_hidden_in_body(ctx: &egui::Context) -> bool {
    Slot::<FormulaHelpHiddenKey>::get(ctx, egui::Id::new(FORMULA_HELP_HIDDEN_IN_BODY))
        .unwrap_or(false)
}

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
    /// The layer and the field whose range was typed or asked for this frame.
    pub range_write: Option<(usize, AxisSide)>,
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
    pub right: Option<(f64, f64)>,
    /// The points each axis scale hides because they are outside its domain
    /// (#684): the note under the Type row of the properties window.
    pub hidden: stokesforge_render::HiddenPoints,
}

fn range_touched_id() -> egui::Id {
    egui::Id::new("stokesforge_axis_range_touched")
}

/// Did From, To or Auto of an axis page act since the last call?
fn take_range_touched(ctx: &egui::Context) -> bool {
    Slot::<RangeTouchedKey>::take(ctx, range_touched_id()).unwrap_or(false)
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
        if ui
            .small_button(tr!("workbook-metadata-copy"))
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
                    && ui
                        .small_button(format!(
                            "{} — {}",
                            tr!("workbook-metadata-use-as-x-prime"),
                            line.key
                        ))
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

/// Body of `plot_settings_window`: the tab strip, then the page of the
/// chosen tab. What the graph published (layout, `bounds` of its layers), the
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
    // The target picks of this pass (#706): a click is noted where it is
    // reported, a field of a target page that refuses its draft on leaving
    // marks it, and the pick is applied only if none did (#498).
    let pick = Pick::default();
    // A tab click is applied after the page it leaves is drawn (#498): the
    // draft in progress is validated on its own page first.
    let mut picked_tab = None;
    // Same strip as the sheet tabs (`tab_strip`, issue #19): it
    // scrolls instead of shrinking when the window is narrow.
    if settings.tab != PlotSettingsTab::Series {
        let tabs: Vec<(PlotSettingsTab, String)> = PlotSettingsTab::ALL
            .iter()
            .map(|tab| (*tab, tab.label()))
            .collect();
        // The strip draws its own rule under the tabs (#169): no
        // separator in addition, only the space it used to leave.
        tab_strip(
            ui,
            TabStripSide::Top,
            &tabs,
            settings.tab,
            |tab| {
                if tab != settings.tab {
                    pick.note();
                    picked_tab = Some(tab);
                }
            },
            None,
            || {},
        );
        ui.add_space(ui.spacing().item_spacing.y);
    }

    let mut commit = false;
    // The Legend page honoured the request to unfold the colour bar section.
    let mut unfolded = false;
    let unit = state.length_unit();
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
    let row_columns = legend_row_columns(state, settings.graph);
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
        if spec.panels.len() > 1 {
            // The "Graph" and "Theme" pages apply to the whole graph:
            // the layer choice stays displayed but grayed out, with its reason (#180).
            // Except the Graph page of a free graph, whose Size section edits
            // the layer chosen here (#398).
            let free = spec.layer_placement == LayerPlacement::Free;
            let per_layer = match chosen_tab {
                PlotSettingsTab::Graph => free,
                PlotSettingsTab::Theme => false,
                _ => true,
            };
            let layer_choice = ui.add_enabled_ui(per_layer, |ui| {
                egui::ComboBox::from_id_salt("plot_settings_layer")
                    .selected_text(tr!(
                        "object-manager-layer",
                        index = (edit.selected_panel + 1)
                    ))
                    .show_ui(ui, |ui| {
                        for index in 0..spec.panels.len() {
                            ui.selectable_value(
                                &mut edit.selected_panel,
                                index,
                                tr!("object-manager-layer", index = (index + 1)),
                            );
                        }
                    });
            });
            if !per_layer {
                layer_choice
                    .response
                    .on_hover_text(tr!("plot-layer-choice-disabled"));
            }
        }
        // The page takes the whole height of the window, even when its
        // content is shorter: without `auto_shrink(false)`, a resizable
        // `egui::Window` snaps to the height of its
        // content, and it could not be enlarged beyond. The same setting
        // makes it scroll when the window is smaller than the page.
        if chosen_tab == PlotSettingsTab::Series {
            // Two columns that each scroll: no common scrolling.
            if let Some(panel) = spec.panels.get_mut(edit.selected_panel) {
                commit |= curve_settings_page(
                    ui,
                    panel,
                    edit.selected_panel,
                    tree,
                    &mut edit.selected_series,
                    &mut edit.selected_group,
                    &mut edit.series_click,
                    &mut edit.group_click,
                    &mut env,
                    &pick,
                    drag,
                    &mut gradient_actions,
                );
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
                &mut chosen_axis,
                bounds
                    .iter()
                    .find(|bounds| bounds.index == edit.selected_panel)
                    .copied(),
                &mut env,
                &pick,
            );
            // A range typed or asked for removes the zoom of that axis (#583),
            // unless a field refused its draft this pass (#498).
            if take_range_touched(ui.ctx()) && !pick.refused() {
                if let Some(field) = range_field(spec, edit.selected_panel, chosen_axis) {
                    outcome.range_write = Some((edit.selected_panel, field));
                }
            }
            // The Auto button computes once and writes (#529).
            if take_auto_asked(ui.ctx()) {
                if let Some(before) = before {
                    commit = write_auto_range(
                        spec,
                        edit.selected_panel,
                        chosen_axis,
                        &before,
                        &bind_tree,
                        margins,
                    );
                }
            }
        } else {
            stokesforge_widgets::theme::page_scroll_area()
                .auto_shrink([false, false])
                .show(ui, |ui| match chosen_tab {
                    PlotSettingsTab::Graph => {
                        let layout = dialog_layout(
                            ui.ctx(),
                            settings.graph,
                            spec,
                            published,
                            (&bind_tree, revision),
                        );
                        commit |= graph_settings_page(
                            ui,
                            (&bind_tree, layout.as_ref()),
                            spec,
                            edit.selected_panel,
                            &mut size_lock,
                            &mut env,
                            unit,
                        );
                    }
                    PlotSettingsTab::PlotArea => {
                        let scale = TextBasis::of(spec);
                        let Some(panel) = spec.panels.get_mut(edit.selected_panel) else {
                            return;
                        };
                        commit |= plot_area_settings_page(ui, panel, scale);
                    }
                    // The axes have their own fixed strip: see above.
                    PlotSettingsTab::Axes => {}
                    // The series have their window: see above.
                    PlotSettingsTab::Series => {}
                    // The theme manager has its own layout: see above.
                    PlotSettingsTab::Theme => {}
                    PlotSettingsTab::Legend => {
                        let scale = TextBasis::of(spec);
                        let Some(panel) = spec.panels.get_mut(edit.selected_panel) else {
                            return;
                        };
                        commit |=
                            legend_editor(ui, &mut panel.legend, &row_columns, scale, &mut env);
                        commit |= super::color_bar_settings::color_bar_section(
                            ui,
                            panel,
                            tree,
                            &row_columns,
                            settings.color_bar_unfold,
                            scale,
                        );
                        unfolded = settings.color_bar_unfold;
                    }
                });
        }
    }
    if unfolded {
        state.spend_color_bar_unfold();
    }
    if commit {
        state.commit_plot_edit();
    }
    if let Some(tab) = picked_tab {
        if !pick.refused() {
            chosen_tab = tab;
            ui.ctx().request_repaint();
        }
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
    if size_lock != size_lock_before {
        state.set_size_lock(settings.graph, size_lock);
    }
    if let Some(current) = state.plot_settings_mut() {
        current.tab = chosen_tab;
        current.axis = chosen_axis;
    }
    outcome
}

fn auto_asked_id() -> egui::Id {
    egui::Id::new("stokesforge_axis_auto_asked")
}

/// Did the Auto button of an axis page get clicked since the last call? The
/// editor only says so; the page that owns the whole draft computes (#529).
fn take_auto_asked(ctx: &egui::Context) -> bool {
    Slot::<AutoAskedKey>::take(ctx, auto_asked_id()).unwrap_or(false)
}

/// The axis of the draft the page of `place` edits, with the rule of
/// [`axes_settings_page`] (an overlaid layer's top / right edits its own
/// bottom / left). `None` for a mirror side or one that is not available.
fn target_axis(spec: &mut PlotSpec, layer: usize, place: PlotAxis) -> Option<&mut AxisSpec> {
    let side = cell_sides::sides(spec, layer)
        .into_iter()
        .find(|side| side.place == place.side())
        .filter(|side| side.available() && !side.mirror)?;
    let field = side.field?;
    let panel = spec.panels.get_mut(layer)?;
    Some(if side.own_scale {
        if field == AxisSide::Bottom {
            &mut panel.bottom
        } else {
            &mut panel.left
        }
    } else {
        panel.axis_mut(field)
    })
}

/// The field of layer `layer` that the page of `place` writes, the one
/// [`target_axis`] edits: an overlaid layer's top / right page writes its own
/// bottom / left (`SideUse::field`, `cell_sides`). `None` for a mirror side or
/// one that is not available.
fn range_field(spec: &PlotSpec, layer: usize, place: PlotAxis) -> Option<AxisSide> {
    cell_sides::sides(spec, layer)
        .into_iter()
        .find(|side| side.place == place.side())
        .filter(|side| side.available() && !side.mirror)?
        .field
}

/// The Auto button (#529): the axis takes the range the automatic framing
/// computes now, with the user's margins, written as From / To; it does not
/// follow the data afterwards. An axis with no data stays on Auto. `true` when
/// the draft changed, so that an unchanged result is no history entry.
fn write_auto_range(
    spec: &mut PlotSpec,
    layer: usize,
    place: PlotAxis,
    before: &AxisSpec,
    tree: &Tree,
    margins: stokesforge_render::AutoMargins,
) -> bool {
    let mut probe = spec.clone();
    if let Some(axis) = target_axis(&mut probe, layer, place) {
        axis.auto_range = true;
    }
    stokesforge_app_state::frame_sizes::freeze_ranges(tree, &mut probe, margins);
    let computed = target_axis(&mut probe, layer, place).map(|axis| axis.clone());
    let Some(axis) = target_axis(spec, layer, place) else {
        return false;
    };
    if let Some(computed) = computed {
        *axis = computed;
    }
    *axis != *before
}

/// The layout the size fields read: the one the graph's view last published
/// when it describes the draft (same grid, same legacy or stored frames), else
/// one computed from the draft with the measurement of the exports, memoized
/// until the draft changes. The graph may not be on screen, or the draft may
/// have just fixed the frames of a legacy graph.
fn dialog_layout(
    ctx: &egui::Context,
    graph: NodeId,
    draft: &PlotSpec,
    published: Option<FigureLayout>,
    (tree, revision): (&stokesforge_core::Tree, stokesforge_session::Revision),
) -> Option<FigureLayout> {
    let stored = !draft.frame_widths.is_empty() || !draft.frame_heights.is_empty();
    // A free graph is always measured from the draft: the origin of the image
    // moves with every value typed, and the published layout may be one edit
    // behind (#398).
    let published = published.filter(|_| draft.layer_placement == LayerPlacement::Grid);
    if let Some(layout) = published.filter(|layout| {
        layout.placement == LayerPlacement::Grid
            && layout.frame_widths.len() == draft.columns()
            && layout.frame_heights.len() == draft.rows()
            && layout.is_explicit() == stored
    }) {
        return Some(layout);
    }
    let id = egui::Id::new(("graph_size_layout", graph));
    // The revision and the language are in the memo: a renamed column changes
    // the bound texts, and the language the text of a broken reference.
    let language = stokesforge_app_state::i18n::language().tag();
    if let Some((cached, at, tag, layout)) = Slot::<LayoutMemoKey>::get(ctx, id) {
        if cached == *draft && at == revision && tag == language {
            return Some(layout);
        }
    }
    let layout = stokesforge_app_state::frame_sizes::figure_layout_in(tree, draft)?;
    Slot::<LayoutMemoKey>::set(ctx, id, (draft.clone(), revision, language, layout.clone()));
    Some(layout)
}

/// The global colors of the General tab (#542, form 514-4 V5; they were on the
/// Theme tab): the color of all texts and the color of all axes. Since #550
/// each row reads and writes **only the graph-level field** (`text_color`,
/// `axes_color`): a part with its own color keeps it, the parts left on
/// automatic follow the global one. Painting writes nothing: a value is written
/// only when the user changed it. The background is the row above it.
fn global_color_rows(form: &mut Form<'_>, spec: &mut PlotSpec, env: &mut PickerEnv) -> bool {
    let mut commit = false;
    let mut text = spec.theme_text_color().to_string();
    let text_committed = form.color(
        &tr!("plot-general-text-color"),
        &mut text,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-contrast")),
        env,
    );
    if text != spec.theme_text_color() {
        spec.set_text_color(&text);
    }
    commit |= text_committed;
    own_colors_note(form, spec.parts_with_own_text_color());
    let mut axes = spec.theme_axes_color().to_string();
    let axes_committed = form.color(
        &tr!("plot-general-axes-color"),
        &mut axes,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-contrast")),
        env,
    );
    if axes != spec.theme_axes_color() {
        spec.set_axes_color(&axes);
    }
    commit |= axes_committed;
    own_colors_note(form, spec.parts_with_own_axes_color());
    commit
}

/// « Reset Parts to Graph Settings » (#550, #545): one button for the colors,
/// fonts and sizes of the parts, under the Font and Text scale rows. Greyed
/// when no part has its own color, font or size. It never touches the graph
/// settings, the curves or the backgrounds.
fn reset_parts_button(form: &mut Form<'_>, spec: &mut PlotSpec) -> bool {
    let any_own = reset_parts_enabled(spec);
    let clicked = form.field(|ui| {
        ui.add_enabled(any_own, egui::Button::new(tr!("plot-general-reset-parts")))
            .on_hover_text(tr!("plot-general-reset-parts", "hint"))
            .on_disabled_hover_text(tr!("disabled-reset-parts"))
            .clicked()
    });
    if clicked {
        spec.reset_parts_to_graph();
    }
    clicked
}

/// The font field of a form row (#554): the typed field with a searchable
/// list, shared by the General tab and the legend; `font` is `""` for « Graph
/// font ». Returns whether a font was picked. No tooltip: the row has its label
/// (S-M2).
pub(super) fn font_row(ui: &mut egui::Ui, id_salt: &'static str, font: &mut String) -> bool {
    let field = stokesforge_widgets::font_list::font_field(
        ui,
        id_salt,
        stokesforge_widgets::theme::FIELD_WIDTH_MEDIUM,
        Some(font.as_str()),
        None,
    );
    match field.picked {
        Some(name) => {
            *font = name;
            true
        }
        None => false,
    }
}

/// The graph font and the text scale of the General tab (#545): the graph
/// default of every text left on Auto. Each is stored on the graph and read by
/// rendering; a text with its own font or size keeps it. Auto (the first font
/// entry, an emptied scale) clears the graph setting.
fn global_text_rows(form: &mut Form<'_>, spec: &mut PlotSpec) -> bool {
    let mut commit = form.row(tr!("format-font"), |ui| {
        font_row(ui, "plot_general_font", &mut spec.text_font)
    });
    commit |= form.row(tr!("plot-general-text-scale"), |ui| {
        let mut percent = spec.text_scale.map(|scale| (scale * 100.0).round());
        let field = auto_number_field_effective(
            ui,
            "plot_general_text_scale",
            &mut percent,
            &quantities::TEXT_SCALE_PERCENT,
            // The size Auto stands for stays readable: « Auto (100) ».
            &tr!("common-auto-value", value = "100"),
            Some(100.0),
        );
        field
            .response
            .on_hover_text(tr!("plot-general-text-scale", "hint"));
        let changed = field.changed;
        if changed {
            spec.text_scale = percent.map(|percent| percent / 100.0);
        }
        changed
    });
    commit
}

/// What an Auto text size starts from in the form (#634): the graph's base
/// sizes times the text scale, the same numbers rendering uses.
#[derive(Debug, Clone, Copy)]
pub(super) struct TextBasis {
    scale: f64,
    base: [f64; 4],
}

impl TextBasis {
    pub(super) fn of(spec: &PlotSpec) -> Self {
        use stokesforge_plot::TextRole::{AxisTitle, Label, PanelTitle, Title};
        let graph = spec.graph_text();
        Self {
            scale: graph.scale,
            base: [Title, PanelTitle, AxisTitle, Label].map(|role| graph.base_size(role)),
        }
    }

    /// The size an Auto text of `role` is drawn at.
    pub(super) fn auto_size(self, role: stokesforge_plot::TextRole) -> f64 {
        use stokesforge_plot::TextRole::{AxisTitle, Label, PanelTitle, Title};
        let index = match role {
            Title => 0,
            PanelTitle => 1,
            AxisTitle => 2,
            Label => 3,
        };
        stokesforge_plot::GraphText {
            family: None,
            scale: self.scale,
            base: None,
        }
        .size(None, self.base[index])
    }
}

/// A row of the size of a text, Auto-capable like the format toolbar's: Auto
/// reads « N (auto) » with the size drawn (the base size times the graph text
/// scale), a typed size is absolute (#545).
fn text_size_row(
    form: &mut Form<'_>,
    kit: &impl DraftFields,
    (label, hint): (String, String),
    (id, size): (&'static str, &mut Option<f64>),
    role: stokesforge_plot::TextRole,
    scale: TextBasis,
    enabled: bool,
) -> bool {
    let effective = scale.auto_size(role);
    let auto = tr!(
        "common-value-auto",
        value = stokesforge_widgets::number_field::format_value(
            effective,
            quantities::TEXT_FORMAT_SIZE.decimals
        )
    );
    form.row(label, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            let field = kit.auto_number_field_effective(
                ui,
                id,
                size,
                &quantities::TEXT_FORMAT_SIZE,
                &auto,
                Some(effective),
            );
            field.response.clone().on_hover_text(hint);
            field.changed
        })
        .inner
    })
}

/// Whether « Reset Parts to Graph Settings » has something to reset: a part
/// with its own color, font or size.
fn reset_parts_enabled(spec: &PlotSpec) -> bool {
    spec.parts_with_own_text_color()
        + spec.parts_with_own_axes_color()
        + spec.parts_with_own_font_or_size()
        > 0
}

/// The grey note under a global color row (#550): how many parts keep their
/// own color. Nothing when none does.
fn own_colors_note(form: &mut Form<'_>, count: usize) {
    if count > 0 {
        let count = count as i64;
        form.note(tr!("plot-general-own-colors-note", count = count));
    }
}

/// Graph page: title, colors and size, as a two-column form (#227).
fn graph_settings_page(
    ui: &mut egui::Ui,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    panel: usize,
    size_lock: &mut Option<SizeLock>,
    env: &mut PickerEnv,
    unit: LengthUnit,
) -> bool {
    form(ui, "plot_graph_page", |form| {
        let mut commit = false;
        commit |= formula_field(
            form,
            &tr!("plot-general-title"),
            &tr!("plot-general-title", "hint"),
            &mut spec.title,
        );
        commit |= form.color(
            &tr!("plot-title-color"),
            &mut spec.title_color,
            ColorUsage::Text,
            Some(&tr!("plot-color-auto-graph")),
            env,
        );
        let scale = TextBasis::of(spec);
        commit |= text_size_row(
            form,
            &Plain,
            (tr!("plot-title-size"), tr!("plot-title-size", "hint")),
            ("plot_title_size", &mut spec.title_font.size),
            stokesforge_plot::TextRole::Title,
            scale,
            true,
        );
        commit |= form.color(
            &tr!("plot-general-background"),
            &mut spec.background,
            ColorUsage::Background,
            Some(&tr!("plot-color-auto-white")),
            env,
        );
        commit |= global_color_rows(form, spec, env);
        commit |= global_text_rows(form, spec);
        commit |= reset_parts_button(form, spec);
        form.note(tr!("plot-general-dark-note"));
        commit |= form.checkbox(
            &mut spec.stale_warning,
            tr!("plot-stale-warning"),
            Some(tr!("plot-stale-warning", "hint")),
        );
        commit |= size_section(form, (tree, layout), spec, panel, size_lock, unit, env);
        // S-L8 (#405, #426): "When axes are added" has an Auto default ("Grows
        // with the axes"), almost never changed; the plot area rows are the
        // written exception of S-L8 (they have no Auto) and sit here too, so the
        // Figure size comes first in Size. Both live in the closed Advanced block.
        commit |= form
            .collapsible("plot_graph_advanced", tr!("common-advanced"), |form| {
                let mut commit = plot_area_rows(form, spec, panel, layout, unit);
                commit |= figure_size_row(form, spec, layout);
                commit
            })
            .unwrap_or(false);
        commit
    })
}

/// What a legacy draft is drawn with, to give it its frames when Fixed, Left or
/// Top is set on it (see [`set_size_in_draft`]).
fn drawn_frames(spec: &PlotSpec, layout: Option<&FigureLayout>) -> (Vec<f64>, Vec<f64>) {
    let pick = |stored: Option<Vec<f64>>, painted: Option<&Vec<f64>>, count, fallback| {
        stored.unwrap_or_else(|| {
            painted
                .filter(|sizes| sizes.len() == count)
                .cloned()
                .unwrap_or_else(|| vec![fallback; count])
        })
    };
    (
        pick(
            spec.sanitized_frame_widths(),
            layout.map(|layout| &layout.frame_widths),
            spec.columns(),
            FALLBACK_FRAME.0,
        ),
        pick(
            spec.sanitized_frame_heights(),
            layout.map(|layout| &layout.frame_heights),
            spec.rows(),
            FALLBACK_FRAME.1,
        ),
    )
}

/// General › Advanced › Figure size (#405): "Grows with the axes" (default) or
/// "Fixed" (room for four axes from the start). A legacy draft is given its
/// frames in the same edit.
fn figure_size_row(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    layout: Option<&FigureLayout>,
) -> bool {
    let options = [
        ChoiceOption::new(false, tr!("plot-figure-size-grows")),
        ChoiceOption::new(true, tr!("plot-figure-size-fixed")),
    ];
    let mut fixed = spec.fixed_figure;
    let changed = form.row(tr!("plot-figure-size"), |ui| {
        choice(ui, "plot_figure_size", &mut fixed, &options)
    });
    form.note(tr!("plot-figure-size", "hint"));
    if !changed {
        return false;
    }
    let (widths, heights) = drawn_frames(spec, layout);
    set_fixed_in_draft(spec, (&widths, &heights), fixed)
}

/// General › Size (#394): the width of the plot area (the frame) of each grid
/// column and its height for each grid row, in the unit of the Preferences, and
/// the size of the graph they add up to with the axes and the title (read-only).
/// Edits go into the draft like every other field of the window, in the one
/// undo step of the window; a graph from an old file is first given the frames
/// it is drawn with, so only the edited one changes.
fn size_section(
    form: &mut Form<'_>,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    panel: usize,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
    env: &mut PickerEnv,
) -> bool {
    if spec.layer_placement == LayerPlacement::Free {
        return free_size_section(form, (tree, layout), spec, panel, size_lock, unit, env);
    }
    let (drawn_widths, drawn_heights) = drawn_frames(spec, layout);
    if drawn_widths.len() != spec.columns() || drawn_heights.len() != spec.rows() {
        return false;
    }
    form.section(tr!("plot-size"));
    // The figure the frames make once the axes and the title are added around
    // them, as the last painted figure lays them out.
    let frames = (
        spec.sanitized_frame_widths().unwrap_or(drawn_widths),
        spec.sanitized_frame_heights().unwrap_or(drawn_heights),
    );
    let (total_width, total_height) = layout.map_or_else(
        || (frames.0.iter().sum(), frames.1.iter().sum()),
        |layout| layout.size_with_frames(&frames.0, &frames.1),
    );
    let mut commit = total_row(
        form,
        tree,
        spec,
        size_lock,
        (total_width, total_height),
        unit,
    );
    form.note_dimmed(tr!("plot-size-figure-note"));
    commit |= placement_row(form, tree, spec);
    form.note(tr!("plot-size-note"));
    commit
}

/// General › Advanced: the plot area rows (#426). Grid: the width of each
/// column, the height of each row, Left and Top. Free: Left, Top, Width and
/// Height of the layer chosen in the list. The stored model is the same as when
/// they sat in Size: only where the interface shows them moved.
fn plot_area_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    panel: usize,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
) -> bool {
    if spec.layer_placement == LayerPlacement::Free {
        return free_plot_area_rows(form, spec, panel, layout, unit);
    }
    let (drawn_widths, drawn_heights) = drawn_frames(spec, layout);
    if drawn_widths.len() != spec.columns() || drawn_heights.len() != spec.rows() {
        return false;
    }
    let symbol = unit.symbol();
    let mut commit = false;
    let quantity = quantities::frame_size(unit);
    for (axis, sizes) in [
        (FrameAxis::Column, &drawn_widths),
        (FrameAxis::Row, &drawn_heights),
    ] {
        for (index, &points) in sizes.iter().enumerate() {
            let number = index + 1;
            let label = match (axis, sizes.len() == 1) {
                (FrameAxis::Column, true) => tr!("plot-size-width", unit = symbol),
                (FrameAxis::Column, false) => {
                    tr!("plot-size-column-width", n = number, unit = symbol)
                }
                (FrameAxis::Row, true) => tr!("plot-size-height", unit = symbol),
                (FrameAxis::Row, false) => tr!("plot-size-row-height", n = number, unit = symbol),
            };
            let mut shown = unit.from_points(points);
            let id = ("graph_size", matches!(axis, FrameAxis::Row), index);
            let changed = form.row(label, |ui| {
                number_field(ui, id, &mut shown, &quantity).changed
            });
            if changed {
                commit |= set_size_in_draft(
                    spec,
                    (&drawn_widths, &drawn_heights),
                    axis,
                    index,
                    unit.to_points(shown),
                );
            }
        }
    }
    commit |= offset_rows(form, spec, layout, unit, (&drawn_widths, &drawn_heights));
    commit
}

/// General › Size › Figure size (#407, #426): the total width and height of the image,
/// two fields in the unit of the Preferences and the lock beside them. Typing
/// one resizes every plot area in proportion ([`set_total_in_draft`]) in the
/// draft, so the frame fields above follow live and the value is one step of
/// undo. A value outside what the axes allow is brought back to the nearest end,
/// orange, with a bubble that says why; with the lock closed the other field
/// follows at the ratio the image had when the lock was closed.
///
/// `image` is the size of the image as laid out now (points): it is where the
/// lock re-captures its ratio when anything else changed the image
/// ([`SizeLock::follow`]).
fn total_row(
    form: &mut Form<'_>,
    tree: &Tree,
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    image: (f64, f64),
    unit: LengthUnit,
) -> bool {
    if let Some(lock) = size_lock.as_mut() {
        lock.follow(image);
    }
    let quantity = quantities::figure_total(unit, 0.0, stokesforge_plot::MAX_FIGURE_EXTENT);
    form.row(tr!("plot-size-total", unit = unit.symbol()), |ui| {
        let mut commit = false;
        let fields = [(SizeAxis::Width, image.0), (SizeAxis::Height, image.1)];
        for (index, (axis, points)) in fields.into_iter().enumerate() {
            if index == 1 {
                ui.label(tr!("plot-size-total-by"));
            }
            let mut shown = round_to_unit(unit.from_points(points), unit);
            let response = number_field(ui, ("graph_total", index), &mut shown, &quantity);
            if response.changed {
                commit |= type_total(ui, tree, spec, size_lock, axis, unit.to_points(shown), unit);
                ui.ctx().request_repaint();
            }
        }
        let (icon, role, tooltip) = if size_lock.is_some() {
            (
                Icon::LockClosed,
                IconRole::Accent,
                tr!("plot-size-lock-closed"),
            )
        } else {
            (Icon::LockOpen, IconRole::Muted, tr!("plot-size-lock-open"))
        };
        if icon_button(ui, icon, role, tooltip).clicked() {
            *size_lock = match size_lock {
                Some(_) => None,
                None => SizeLock::close(image),
            };
        }
        commit
    })
}

/// A total typed along `axis`, in points: fits the draft, tells the lock, and
/// flags the field(s) the value was brought back in.
fn type_total(
    ui: &egui::Ui,
    tree: &Tree,
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    axis: SizeAxis,
    target: f64,
    unit: LengthUnit,
) -> bool {
    let before = spec.clone();
    let ratio = size_lock.map(|lock| lock.ratio);
    let Some(fit) = set_total_in_draft(tree, spec, axis, target, ratio) else {
        return false;
    };
    if let Some(lock) = size_lock.as_mut() {
        lock.adopt_next();
    }
    let typed = axis as usize;
    // A value brought back is brought back to the end **as the field shows
    // it** (the minimum rounded up, the maximum rounded down, in the unit's
    // decimals): the field then reads what the bubble says, and typing what it
    // shows is accepted.
    let shown_end = |range: (f64, f64), raised: bool| {
        unit.to_points(if raised {
            round_up_in_unit(range.0, unit)
        } else {
            round_down_in_unit(range.1, unit)
        })
    };
    flag_total(ui, typed, &fit, target, unit);
    if fit.raised {
        let raised = target < fit.range.0;
        set_total_in_draft(tree, spec, axis, shown_end(fit.range, raised), ratio);
    }
    if let Some(((low, high), true)) = fit.other {
        let other_axis = match axis {
            SizeAxis::Width => SizeAxis::Height,
            SizeAxis::Height => SizeAxis::Width,
        };
        let applied = stokesforge_app_state::frame_sizes::figure_extent(tree, spec).map(|extent| {
            match other_axis {
                SizeAxis::Width => extent.0,
                SizeAxis::Height => extent.1,
            }
        });
        let below = applied.is_some_and(|size| (size - low).abs() <= (size - high).abs());
        flag_total_bound(ui, 1 - typed, below, (low, high), unit);
        set_total_in_draft(tree, spec, other_axis, shown_end((low, high), below), None);
    }
    *spec != before
}

/// Flags the typed field when `fit` brought the value back.
fn flag_total(ui: &egui::Ui, field: usize, fit: &TotalFit, target: f64, unit: LengthUnit) {
    // A tolerance: the minimum shown rounded up in the unit must not turn
    // orange when it is typed back.
    const EPSILON: f64 = 1e-6;
    if !fit.raised {
        return;
    }
    if target < fit.range.0 - EPSILON {
        flag_total_bound(ui, field, true, fit.range, unit);
    } else if target > fit.range.1 + EPSILON {
        flag_total_bound(ui, field, false, fit.range, unit);
    }
}

fn flag_total_bound(
    ui: &egui::Ui,
    field: usize,
    raised: bool,
    range: (f64, f64),
    unit: LengthUnit,
) {
    let (id, symbol) = (
        field_state::field_id(ui, ("graph_total", field)),
        unit.symbol(),
    );
    let message = if raised {
        tr!(
            "plot-size-total-raised",
            minimum = format_value(round_up_in_unit(range.0, unit), unit.decimals()),
            unit = symbol
        )
    } else {
        tr!(
            "plot-size-total-lowered",
            maximum = format_value(round_down_in_unit(range.1, unit), unit.decimals()),
            unit = symbol
        )
    };
    let now = ui.ctx().input(|input| input.time);
    field_state::flag(
        ui.ctx(),
        id,
        FieldIssue::Clamped { message },
        now,
        field_state::CLAMPED_SECONDS,
    );
}

/// `value` rounded to the decimals the unit shows.
fn round_to_unit(value: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (value * scale).round() / scale
}

/// The smallest size, in the unit's decimals, that is not below `points`: the
/// minimum as shown, so that typing it back is not raised again.
fn round_up_in_unit(points: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (unit.from_points(points) * scale - 1e-9).ceil() / scale
}

/// The largest size, in the unit's decimals, that is not above `points`.
fn round_down_in_unit(points: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (unit.from_points(points) * scale + 1e-9).floor() / scale
}

/// General › Size › Layer placement (#398): Regular grid or Free. Switching
/// goes through the draft like every field of the window; going free leaves
/// every plot area where it is drawn, going back applies the grid rules of the
/// model.
fn placement_row(form: &mut Form<'_>, tree: &Tree, spec: &mut PlotSpec) -> bool {
    let options = [
        ChoiceOption::new(false, tr!("plot-size-placement-grid")),
        ChoiceOption::new(true, tr!("plot-size-placement-free")),
    ];
    let mut free = spec.layer_placement == LayerPlacement::Free;
    let changed = form.row(tr!("plot-size-placement"), |ui| {
        choice(ui, "plot_layer_placement", &mut free, &options)
    });
    changed && set_placement_in_draft(tree, spec, free)
}

/// General › Size of a free graph (#398, #426): the Figure size first, the
/// Layer Placement and the Layer Background of the layer chosen in the list. Its
/// plot area rows are in Advanced ([`free_plot_area_rows`]).
fn free_size_section(
    form: &mut Form<'_>,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    panel: usize,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
    env: &mut PickerEnv,
) -> bool {
    form.section(tr!("plot-size"));
    let Some(layout) = layout else {
        return placement_row(form, tree, spec);
    };
    // The extent as frames and bands add up, not the whole-point size: a total
    // typed and reached reads back as typed (#407).
    let (total_width, total_height) = stokesforge_render::pipeline::free_extent(spec, layout)
        .unwrap_or((f64::from(layout.size.0), f64::from(layout.size.1)));
    let mut commit = total_row(
        form,
        tree,
        spec,
        size_lock,
        (total_width, total_height),
        unit,
    );
    form.note_dimmed(tr!("plot-size-figure-note"));
    commit |= placement_row(form, tree, spec);
    if free_fields(spec, panel).is_none() {
        return commit;
    }
    // Background of the layer (#398): Auto paints only where the layer covers
    // another one.
    let stored = spec
        .cell_bases()
        .get(panel)
        .and_then(|&base| spec.panels.get(base))
        .map(|base| base.layer_background.clone())
        .unwrap_or_default();
    let mut background = stored.clone();
    // The picker edits the string while a gesture is under way and reports the
    // end of it: the draft follows every change, the commit flag only the end.
    let ended = form.color(
        &tr!("plot-size-layer-background"),
        &mut background,
        ColorUsage::Background,
        Some(&tr!("plot-size-layer-background-auto")),
        env,
    );
    if background != stored {
        stokesforge_core::compose::set_layer_background(spec, panel, &background);
    }
    commit |= ended;
    form.note(tr!("plot-size-free-note"));
    commit
}

/// General › Advanced, Free placement (#398, #426): Left, Top, Width and Height
/// of the plot area of the layer chosen in the list, in the unit of the
/// Preferences. Left and Top are distances from the edge of the image, which
/// surrounds the layers.
fn free_plot_area_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    panel: usize,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
) -> bool {
    let symbol = unit.symbol();
    let mut commit = false;
    if layout.is_none() {
        return commit;
    }
    let Some(fields) = free_fields(spec, panel) else {
        return commit;
    };
    let size = quantities::frame_size(unit);
    let rows = [
        (
            FreeField::Left,
            tr!("plot-size-position-left", unit = symbol),
            fields.left,
            quantities::free_position(unit),
        ),
        (
            FreeField::Top,
            tr!("plot-size-position-top", unit = symbol),
            fields.top,
            quantities::free_position(unit),
        ),
        (
            FreeField::Width,
            tr!("plot-size-width", unit = symbol),
            fields.width,
            size,
        ),
        (
            FreeField::Height,
            tr!("plot-size-height", unit = symbol),
            fields.height,
            size,
        ),
    ];
    for (field, label, points, quantity) in rows {
        let mut shown = unit.from_points(points);
        let id = ("graph_free", panel, field as u8);
        let changed = form.row(label, |ui| {
            number_field(ui, id, &mut shown, &quantity).changed
        });
        if changed {
            commit |= set_free_field_in_draft(spec, panel, field, unit.to_points(shown));
        }
    }
    commit
}

/// Left and Top (#405): the distance from the left and top edges of the image
/// to the first plot area, Auto when empty. A value smaller than the axes (and
/// the title, for Top) need is raised to that minimum, and the field says why.
/// The image grows past the reserve of a Fixed figure: the note below says so.
fn offset_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
    drawn: (&[f64], &[f64]),
) -> bool {
    let symbol = unit.symbol();
    let mut commit = false;
    for (which, label, minimum, stored) in [
        (
            FigureOffset::Left,
            tr!("plot-size-left", unit = symbol),
            layout.map_or(0.0, |layout| f64::from(layout.min_left)),
            spec.sanitized_figure_left(),
        ),
        (
            FigureOffset::Top,
            tr!("plot-size-top", unit = symbol),
            layout.map_or(0.0, |layout| f64::from(layout.min_top)),
            spec.sanitized_figure_top(),
        ),
    ] {
        let quantity = quantities::figure_offset(unit, minimum);
        let too_small = stored.is_some_and(|points| points < minimum);
        let mut shown = stored.map(|points| unit.from_points(points.max(minimum)));
        let changed = form.row(label, |ui| {
            let response = auto_number_field(
                ui,
                ("graph_offset", matches!(which, FigureOffset::Top)),
                &mut shown,
                &quantity,
                &tr!("common-auto"),
            );
            if too_small {
                let minimum_text = format_value(unit.from_points(minimum), unit.decimals());
                let why = match which {
                    FigureOffset::Left => {
                        tr!(
                            "plot-size-left-raised",
                            minimum = minimum_text,
                            unit = symbol
                        )
                    }
                    FigureOffset::Top => {
                        tr!(
                            "plot-size-top-raised",
                            minimum = minimum_text,
                            unit = symbol
                        )
                    }
                };
                response.response.clone().on_hover_text(why);
            }
            response.changed
        });
        if changed {
            commit |=
                set_offset_in_draft(spec, drawn, which, shown.map(|value| unit.to_points(value)));
        }
    }
    if layout.is_some_and(|layout| spec.fixed_figure && layout.fixed_overflow) {
        form.note_dimmed(tr!("status-figure-grew"));
    }
    commit
}

/// Layer page: title and gridlines.
fn plot_area_settings_page(ui: &mut egui::Ui, panel: &mut PanelSpec, scale: TextBasis) -> bool {
    form(ui, "plot_area_page", |form| {
        let mut commit = false;
        commit |= formula_field(
            form,
            &tr!("plot-area-layer-title"),
            &tr!("plot-area-layer-title", "hint"),
            &mut panel.title,
        );
        commit |= text_size_row(
            form,
            &Plain,
            (
                tr!("plot-layer-title-size"),
                tr!("plot-layer-title-size", "hint"),
            ),
            ("plot_layer_title_size", &mut panel.title_font.size),
            stokesforge_plot::TextRole::PanelTitle,
            scale,
            true,
        );
        form.section(tr!("plot-area-gridlines"));
        commit |= form.checkbox(
            &mut panel.bottom.grid,
            tr!("plot-area-gridlines-vertical"),
            None,
        );
        commit |= form.checkbox(
            &mut panel.left.grid,
            tr!("plot-area-gridlines-horizontal"),
            None,
        );
        commit
    })
}

/// Axes page: a vertical strip at the left chooses the side of the cell
/// (fixed), the shared editor is at its right and alone scrolls (S-L9, #393).
///
/// Always the four sides, Bottom, Left, Right, Top, on every layer (#396): an
/// axis is named where it is drawn, and a side that another layer holds is
/// greyed out with the reason in its own bubble. What each side edits is the
/// rule of [`cell_sides`] (the Object Manager asks it too). `chosen_axis` is
/// moved to a usable side when the chosen one is taken.
pub(super) fn axes_settings_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    panel_index: usize,
    chosen_axis: &mut PlotAxis,
    bounds: Option<PanelBounds>,
    env: &mut PickerEnv,
    pick: &Pick,
) -> bool {
    let sides = cell_sides::sides(spec, panel_index);
    *chosen_axis = PlotAxis::from_side(cell_sides::usable_place(
        spec,
        panel_index,
        chosen_axis.side(),
    ));
    // #169: the axes are a set of tabs (one page per axis), so the common
    // strip. #393 (S-L9): they are the secondary level under the Graph
    // Properties tabs, so a vertical strip at the left of the page; it stays
    // fixed and only the page of the axis scrolls.
    let tabs: Vec<(PlotAxis, String)> = PLACES
        .into_iter()
        .map(|place| {
            let axis = PlotAxis::from_side(place);
            (axis, axis.label())
        })
        .collect();
    let side_of = |axis: &PlotAxis| sides.iter().find(|side| side.place == axis.side()).copied();
    // The row takes the whole height left: `ui.horizontal` would hand the
    // scroll area about one row.
    let size = ui.available_size();
    let ui_ctx = &ui.ctx().clone();
    // A side click is applied after the page it leaves is drawn (#498).
    let mut picked = None;
    let commit = ui
        .allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
            tab_strip_left_with_reasons(
                ui,
                &tabs,
                *chosen_axis,
                &|axis| side_of(axis).and_then(|side| side.reason()),
                |axis| {
                    if axis != *chosen_axis {
                        pick.note();
                        picked = Some(axis);
                    }
                },
            );
            let Some(side) = side_of(chosen_axis).filter(|side| side.available()) else {
                return false;
            };
            let Some(field) = side.field else {
                return false;
            };
            ui.vertical(|ui| {
                let computed = bounds.and_then(|bounds| match field {
                    AxisSide::Bottom => bounds.bottom,
                    AxisSide::Left => bounds.left,
                    _ => bounds.right,
                });
                // The points this axis' scale hides, as the last draw counted
                // them (#684).
                let hidden = bounds.map_or((0, 0), |bounds| {
                    let h = bounds.hidden;
                    match (side.own_scale, field) {
                        // An overlaid layer's own axes are drawn at the top and
                        // on the right.
                        (true, AxisSide::Bottom) => (h.top, h.of_top),
                        (true, _) => (h.right, h.of_right),
                        (false, AxisSide::Bottom) => (h.bottom, h.of_bottom),
                        (false, AxisSide::Left) => (h.left, h.of_left),
                        (false, AxisSide::Top) => (h.top, h.of_top),
                        (false, AxisSide::Right) => (h.right, h.of_right),
                    }
                });
                let scale = TextBasis::of(spec);
                let Some(panel) = spec.panels.get_mut(panel_index) else {
                    return false;
                };
                // The unit of the top axis reads the bottom scale (#657).
                let bottom_scale = panel.bottom.scale;
                let decimal_comma = &mut spec.decimal_comma;
                stokesforge_widgets::theme::page_scroll_area()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let page = TargetPage::new((panel_index, field), pick);
                        form(ui, "plot_axis_page", |form| {
                            let mut commit = if side.mirror {
                                let unit = panel.top.derived;
                                let commit = mirror_axis_editor(
                                    form,
                                    &page,
                                    panel.axis_mut(field),
                                    env,
                                    (field == AxisSide::Top).then_some(bottom_scale),
                                );
                                // The unit goes through the one rule of
                                // the panel (#657), as in pyst.
                                if field == AxisSide::Top && panel.top.derived != unit {
                                    let chosen = std::mem::replace(&mut panel.top.derived, unit);
                                    panel.set_top_unit(chosen);
                                }
                                commit
                            } else if side.own_scale {
                                // An overlaid layer's top / right: the axis
                                // fields plus the "Own scale" of the layer.
                                let own = panel.overlay.as_mut().map(|overlay| {
                                    if field == AxisSide::Bottom {
                                        &mut overlay.x_top
                                    } else {
                                        &mut overlay.y_right
                                    }
                                });
                                let axis = if field == AxisSide::Bottom {
                                    &mut panel.bottom
                                } else {
                                    &mut panel.left
                                };
                                axis_editor(form, &page, axis, (computed, hidden), own, scale, env)
                            } else {
                                axis_editor(
                                    form,
                                    &page,
                                    panel.axis_mut(field),
                                    (computed, hidden),
                                    None,
                                    scale,
                                    env,
                                )
                            };
                            // Setting of the whole graph (#223), put under the
                            // axes display.
                            commit |= form.checkbox(
                                decimal_comma,
                                tr!("plot-axes-decimal-comma"),
                                Some(tr!("plot-axes-decimal-comma", "hint")),
                            );
                            commit
                        })
                    })
                    .inner
            })
            .inner
        })
        .inner;
    if let Some(axis) = picked {
        if !pick.refused() {
            *chosen_axis = axis;
            ui_ctx.request_repaint();
        }
    }
    commit
}

/// A form row whose text field accepts a formula (#197),
/// committed on focus loss; `hint` is its reminder, first line of
/// the help icon for the Typst syntax ([`formula_help`]) placed at the far right (S-T6
/// : the "?" icon alone). The field takes the full width (S-L2), minus the
/// icon's room. Returns `true` if the draft must be committed — see the
/// head doc of `plot_settings_window`.
pub(super) fn formula_field(
    form: &mut Form<'_>,
    label: &str,
    hint: &str,
    value: &mut String,
) -> bool {
    form.row(label, |ui| {
        let width = FieldWidth::Full.points(ui) - ICON_SIZE - ui.spacing().item_spacing.x;
        let response = stokesforge_widgets::text_in_view::add(
            ui,
            egui::TextEdit::singleline(value).desired_width(width),
        );
        // S-T3: once the text is committed (field left), the Typst error is painted
        // on the field; the graph, for its part, falls back to the raw text. No red
        // while typing, where the markup is necessarily unfinished.
        if !response.has_focus() {
            // The variables are defined first (#501): `#ln` is valid, `#nope` is not.
            if let Some(error) = stokesforge_render::variables::diagnose_text(value) {
                field_state::show_issue(ui, &response, &FieldIssue::refused(error));
            }
        }
        formula_help(ui, hint, formula_help_hidden_in_body(ui.ctx()));
        response.lost_focus()
    })
}

/// Edits a mirror axis (#176): it takes the scale of the opposite axis and has neither
/// its own title nor axis color; one chooses to show it, with or without
/// tick labels, and to set its ticks (like any axis,
/// each for itself).
///
/// On the top axis (`bottom_scale` is `Some`), the Advanced block also holds
/// the unit derived from the bottom axis and its title (#657).
fn mirror_axis_editor(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    env: &mut PickerEnv,
    bottom_scale: Option<AxisScale>,
) -> bool {
    form.section(tr!("plot-axes-display-section"));
    let mut commit = form.checkbox(&mut axis.mirror, tr!("plot-axes-show-mirror"), None);
    commit |= form.field(|ui| {
        ui.add_enabled(
            axis.mirror,
            egui::Checkbox::new(&mut axis.tick_labels, tr!("plot-axes-show-tick-labels")),
        )
        .on_disabled_hover_text(tr!("disabled-mirror-off"))
        .changed()
    });
    commit |= label_every_row(form, page, axis, axis.mirror);
    // A derived top axis writes its own numbers (#657), so its notation and
    // digits are its own too (#689); the bottom's factor never applies there.
    let derived = axis.mirror
        && axis.derived.is_some()
        && bottom_scale.is_some_and(|scale| scale.allows_derived_top());
    if derived {
        commit |= label_notation_row(form, axis, true);
        commit |= label_digits_row(form, page, axis, true);
    }
    form.note(tr!("plot-axes-mirror-note"));
    form.section(tr!("plot-axes-ticks-section"));
    commit |= form.field(|ui| {
        ui.add_enabled(
            axis.mirror,
            egui::Checkbox::new(&mut axis.ticks, tr!("plot-axes-show-ticks")),
        )
        .on_disabled_hover_text(tr!("disabled-mirror-off"))
        .changed()
    });
    commit |= tick_direction_row(form, axis, axis.mirror, tr!("disabled-mirror-off"));
    commit |= minor_ticks_rows(form, page, axis, axis.mirror, tr!("disabled-mirror-off"));
    commit |= advanced_ticks_block(
        form,
        page,
        axis,
        axis.mirror,
        tr!("disabled-mirror-off"),
        env,
        bottom_scale,
    );
    commit
}

/// The options of the Unit list of the top axis (#657): "Same as bottom", then
/// the presets of [`AxisDerivation::ALL`].
fn top_unit_options() -> Vec<ChoiceOption<Option<AxisDerivation>>> {
    let mut options = vec![ChoiceOption::new(None, tr!("plot-axes-top-unit-same"))];
    for derivation in AxisDerivation::ALL {
        let (label, hint) = match derivation {
            AxisDerivation::NmToWavenumber => (
                tr!("plot-axes-top-unit-nm-to-wavenumber"),
                tr!("plot-axes-top-unit-nm-to-wavenumber", "hint"),
            ),
            AxisDerivation::NmToEv => (
                tr!("plot-axes-top-unit-nm-to-ev"),
                tr!("plot-axes-top-unit-nm-to-ev", "hint"),
            ),
            AxisDerivation::WavenumberToNm => (
                tr!("plot-axes-top-unit-wavenumber-to-nm"),
                tr!("plot-axes-top-unit-wavenumber-to-nm", "hint"),
            ),
            AxisDerivation::WavenumberToEv => (
                tr!("plot-axes-top-unit-wavenumber-to-ev"),
                tr!("plot-axes-top-unit-wavenumber-to-ev", "hint"),
            ),
            AxisDerivation::EvToNm => (
                tr!("plot-axes-top-unit-ev-to-nm"),
                tr!("plot-axes-top-unit-ev-to-nm", "hint"),
            ),
        };
        options.push(ChoiceOption::new(Some(derivation), label).hint(hint));
    }
    options
}

/// The Unit list and the title of the top axis of an ordinary layer (#657):
/// greyed, with its reason, while the mirror is off or the bottom scale is
/// neither Linear nor Log10. A unit left on the axis stays (kept, not read).
fn derived_unit_rows(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    bottom_scale: AxisScale,
    enabled: bool,
    reason: String,
) -> bool {
    let scale_ok = bottom_scale.allows_derived_top();
    let enabled = enabled && scale_ok;
    let reason = if scale_ok {
        reason
    } else {
        tr!("disabled-top-unit-scale")
    };
    let options = top_unit_options();
    let mut commit = form.row(tr!("plot-axes-top-unit"), |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(ui, "plot_axis_top_unit", &mut axis.derived, &options)
        });
        shown.response.on_disabled_hover_text(&reason);
        shown.inner
    });
    // The title is only drawn with a unit: greyed, with its reason, until one
    // is chosen.
    if enabled && axis.derived.is_none() {
        let mut shown = axis.label.clone();
        form.row(tr!("plot-axes-top-title"), |ui| {
            // CARET-IN-VIEW(#681): disabled field, the caret never moves
            ui.add_enabled(false, egui::TextEdit::singleline(&mut shown))
                .on_disabled_hover_text(tr!("disabled-top-title-no-unit"));
            false
        });
    } else {
        commit |= form
            .enabled(enabled, |form| {
                formula_field(
                    form,
                    &tr!("plot-axes-top-title"),
                    &tr!("plot-axes-top-title", "hint"),
                    &mut axis.label,
                )
            })
            .inner;
    }
    commit
}

/// The minor tick settings (#344): the checkbox, then the rows of the scale
/// ([`scale_parameter_rows`]: on Linear, their count between two major ticks,
/// Auto by default; none on a logarithmic scale). `enabled` false (mirror off) grays out everything, with
/// `reason`.
fn minor_ticks_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    let mut commit = form.field(|ui| {
        ui.add_enabled(
            enabled,
            egui::Checkbox::new(&mut axis.minor_ticks, tr!("plot-axes-show-minor-ticks")),
        )
        .on_disabled_hover_text(&reason)
        .changed()
    });
    commit |= scale_parameter_rows(form, page, axis, enabled && axis.minor_ticks, reason);
    commit
}

/// The rows that belong to the scale of the axis alone (#656). A parameter of
/// one scale is **shown** only while that scale is selected, never greyed out
/// (S-G4): each scale draws its own rows in its own arm, so a scale added later
/// (an offset field, say) plugs in without touching the others. `enabled` and
/// `reason` carry the state of the Ticks block the rows sit in.
fn scale_parameter_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    use stokesforge_plot::AxisScale;
    match axis.scale {
        // Linear: the number of minor ticks between two major ones. The
        // logarithmic scales place theirs by themselves, so they have no row.
        AxisScale::Linear => form.row(tr!("plot-axes-minor-tick-count"), |ui| {
            let shown = ui.add_enabled_ui(enabled, |ui| {
                page.auto_number_field(
                    ui,
                    "axis_minor_tick_count",
                    &mut axis.minor_tick_count,
                    &quantities::MINOR_TICK_COUNT,
                    &tr!("plot-axes-minor-tick-count", "auto"),
                )
                .changed
            });
            shown.response.on_disabled_hover_text(reason);
            shown.inner
        }),
        // The offset has its own row under the Type list ([`scale_offset_row`]),
        // not here among the ticks.
        AxisScale::Log
        | AxisScale::Ln
        | AxisScale::Log2
        | AxisScale::Reciprocal
        | AxisScale::OffsetReciprocal
        | AxisScale::Probability
        | AxisScale::Probit
        | AxisScale::Logit => false,
    }
}

/// The sentence that refuses a bound or an offset: a range across the pole of
/// a reciprocal scale. `pole` is the value the axis cannot place (0, or minus
/// the offset).
fn pole_message(scale: stokesforge_plot::AxisScale, pole: f64) -> String {
    if scale == stokesforge_plot::AxisScale::OffsetReciprocal {
        tr!(
            "field-refused-range-offset-pole",
            pole = format_value(pole, 6)
        )
    } else {
        tr!("field-refused-range-pole")
    }
}

/// The bound `value` typed in one field of From / To, against the other
/// (`partner`): refused when the pair crosses the pole of a reciprocal scale
/// (#656), or when the value is the pole itself on an Offset Reciprocal axis.
/// `None` = accepted. Both numbers are **data values**; `shown` is what the
/// tick labels multiply them by (#676), the pole is told in those numbers, the
/// ones the window shows.
fn bound_check(
    transform: stokesforge_plot::AxisTransform,
    value: f64,
    partner: f64,
    shown: f64,
) -> Option<String> {
    let scale = transform.scale;
    if scale == stokesforge_plot::AxisScale::OffsetReciprocal && !transform.accepts(value) {
        return Some(tr!(
            "field-refused-offset-pole",
            pole = format_value(-transform.offset * shown, 6)
        ));
    }
    let pole = -transform.offset * f64::from(u8::from(scale.uses_offset()));
    (scale.is_one_sided()
        && transform.accepts(partner)
        && !transform.accepts_range((value, partner)))
    .then(|| pole_message(scale, pole * shown))
}

/// The pole `-offset` of an Offset Reciprocal axis as the window shows it
/// (#676): times what the tick labels are multiplied by.
fn offset_pole_shown(offset: f64, shown: f64) -> f64 {
    displayed(-offset, shown)
}

/// A data value as the window shows it with a factor on the tick labels
/// (#676): times `m`, cleaned of the noise of the product (0.3 x 100 reads 30).
fn displayed(value: f64, m: f64) -> f64 {
    if m == 1.0 {
        return value;
    }
    let product = value * m;
    format!("{product:.12e}").parse().unwrap_or(product)
}

/// The data value of a number typed in the window (#676): divided by `m`.
fn stored(shown: f64, m: f64) -> f64 {
    if m == 1.0 {
        shown
    } else {
        shown / m
    }
}

/// [`bound_check`] for a bound typed in displayed numbers (#676), against the
/// other bound given in data: the value is brought back to data first. On a
/// fraction scale with a factor the field takes any number (the displayed
/// domain is 0 to `m`) and the domain is checked here, on the data value.
fn displayed_bound_check(
    transform: stokesforge_plot::AxisTransform,
    typed: f64,
    partner: f64,
    m: f64,
) -> Option<String> {
    let value = stored(typed, m);
    if m != 1.0
        && transform.scale.domain() == stokesforge_plot::ScaleDomain::Fraction
        && !transform.accepts(value)
    {
        return Some(tr!(
            "field-refused-domain-fraction-scaled",
            top = format_value(m, 6)
        ));
    }
    bound_check(transform, value, partner, m)
}

/// The bound field of the From / To row: the quantity of the scale, except on
/// a fraction scale with a factor, where the domain moves to 0..m and
/// [`displayed_bound_check`] holds it (#676).
fn displayed_bound_quantity(
    scale: stokesforge_plot::AxisScale,
    m: f64,
) -> &'static quantities::Quantity {
    if m != 1.0 && scale.domain() == stokesforge_plot::ScaleDomain::Fraction {
        &quantities::AXIS_BOUND
    } else {
        quantities::axis_bound(scale)
    }
}

/// The Offset row of an Offset Reciprocal axis, under the Type list: shown
/// only while that scale is selected (#656). A value that would put a frozen
/// range across the new pole is refused.
fn scale_offset_row(form: &mut Form<'_>, page: &TargetPage<'_>, axis: &mut AxisSpec) -> bool {
    if axis.scale != stokesforge_plot::AxisScale::OffsetReciprocal {
        return false;
    }
    let frozen = (!axis.auto_range)
        .then(|| axis.range_min.zip(axis.range_max))
        .flatten();
    let scale = axis.scale;
    // The pole is told in the numbers From / To show (#676).
    let shown = axis.tick_label_multiplier();
    form.row(tr!("plot-axes-scale-offset"), |ui| {
        let response = page.number_field_checked(
            ui,
            "axis_scale_offset",
            &mut axis.scale_offset,
            &quantities::SCALE_OFFSET,
            &|offset| {
                let transform = stokesforge_plot::AxisTransform::new(scale, offset);
                frozen
                    .filter(|bounds| !transform.accepts_range(*bounds))
                    .map(|_| pole_message(scale, offset_pole_shown(offset, shown)))
            },
        );
        response
            .response
            .on_hover_text(tr!("plot-axes-scale-offset", "hint"));
        response.changed
    })
}

/// The reference lines of an axis (#665): a row per line (its value and a
/// Remove button) and an Add Line button that appends 0. A value the scale
/// cannot place (0 on a logarithmic axis) stays in the list, greyed, with the
/// reason on hover: it is not drawn, and it draws again under a scale that
/// holds it.
fn reference_lines_rows(form: &mut Form<'_>, page: &TargetPage<'_>, axis: &mut AxisSpec) -> bool {
    let transform = axis.transform();
    // The values are typed and shown in the numbers of the tick labels (#676);
    // the stored ones stay data values.
    let m = axis.tick_label_multiplier();
    let mut commit = false;
    let mut remove = None;
    for (index, line) in axis.reference_lines.iter_mut().enumerate() {
        let off_scale = !transform.accepts(line.value);
        let label = tr!("plot-axes-reference-line", number = (index + 1));
        let label: egui::WidgetText = if off_scale {
            stokesforge_widgets::theme::dimmed_text(label).into()
        } else {
            label.into()
        };
        form.row(label, |ui| {
            // The row wraps (#525): where the labels column leaves too little
            // room (a long translation), Remove goes under the field instead
            // of past the dialog edge.
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(ui.available_width() + 1.0);
                if off_scale {
                    let dim = ui.visuals().weak_text_color();
                    ui.visuals_mut().override_text_color = Some(dim);
                }
                let mut typed = displayed(line.value, m);
                let response = page.number_field(
                    ui,
                    ("axis_reference_line", index),
                    &mut typed,
                    &quantities::REFERENCE_LINE,
                );
                if response.changed {
                    line.value = stored(typed, m);
                    commit = true;
                }
                if off_scale {
                    response
                        .response
                        .on_hover_text(tr!("disabled-reference-line-off-scale"));
                }
                if ui
                    .button(tr!("plot-axes-reference-remove"))
                    .on_hover_text(tr!("plot-axes-reference-remove", "hint"))
                    .clicked()
                {
                    remove = Some(index);
                }
            });
        });
    }
    if let Some(index) = remove {
        axis.reference_lines.remove(index);
        commit = true;
    }
    let add = form.field(|ui| {
        ui.button(tr!("plot-axes-reference-add"))
            .on_hover_text(tr!("plot-axes-reference-add", "hint"))
            .clicked()
    });
    if add {
        axis.reference_lines
            .push(stokesforge_plot::ReferenceLine::new(0.0));
        commit = true;
    }
    commit
}

/// "Label every" (#344): grayed out when the labels are hidden.
fn label_every_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
) -> bool {
    form.row(tr!("plot-axes-label-every"), |ui| {
        let shown = ui.add_enabled_ui(enabled && axis.tick_labels, |ui| {
            page.number_field(
                ui,
                "axis_label_every",
                &mut axis.label_every,
                &quantities::LABEL_EVERY,
            )
            .changed
        });
        shown.inner
    })
}

/// The row that changes how the tick labels are written (#676), under "Label
/// every": "Multiply labels by" (the numbers shown are the data times this;
/// greyed on the scales that write powers or probits, with the tick labels off,
/// and while an overlaid layer has no scale of its own). It moves no data; the
/// From / To fields and the reference lines are typed in the same numbers.
fn label_factor_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    let takes = axis.scale.takes_label_factor();
    let labels = axis.tick_labels;
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !takes {
        tr!("disabled-label-factor-scale")
    } else {
        tr!("disabled-tick-labels-off")
    };
    form.row(tr!("plot-axes-label-factor"), |ui| {
        let enabled = scale_enabled && takes && labels;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            let response = page.number_field(
                ui,
                "axis_label_factor",
                &mut axis.tick_label_factor,
                &quantities::TICK_LABEL_FACTOR,
            );
            response.changed
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-factor", "hint"));
        shown.inner
    })
}

/// Whether the scale of the axis writes its labels in the chosen notation: the
/// Ln and Probit scales (powers of e, probits) have only their own (#689).
fn takes_label_notation(axis: &AxisSpec) -> bool {
    !matches!(
        axis.scale,
        stokesforge_plot::AxisScale::Ln | stokesforge_plot::AxisScale::Probit
    )
}

/// The options of the Notation list (#689), in the order of
/// [`stokesforge_plot::TickNotation`].
fn notation_options() -> Vec<ChoiceOption<stokesforge_plot::TickNotation>> {
    use stokesforge_plot::TickNotation;
    vec![
        ChoiceOption::new(TickNotation::Automatic, tr!("plot-axes-notation-automatic"))
            .hint(tr!("plot-axes-notation-automatic", "hint")),
        ChoiceOption::new(TickNotation::Decimal, tr!("plot-axes-notation-decimal"))
            .hint(tr!("plot-axes-notation-decimal", "hint")),
        ChoiceOption::new(
            TickNotation::Scientific,
            tr!("plot-axes-notation-scientific"),
        )
        .hint(tr!("plot-axes-notation-scientific", "hint")),
        ChoiceOption::new(
            TickNotation::Engineering,
            tr!("plot-axes-notation-engineering"),
        )
        .hint(tr!("plot-axes-notation-engineering", "hint")),
    ]
}

/// "Notation" (#689), under "Multiply labels by": how the tick labels are
/// written. Greyed with the tick labels off, while an overlaid layer has no
/// scale of its own, and on the Ln and Probit scales.
fn label_notation_row(form: &mut Form<'_>, axis: &mut AxisSpec, scale_enabled: bool) -> bool {
    let takes = takes_label_notation(axis);
    let labels = axis.tick_labels;
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !takes {
        tr!("disabled-label-notation-scale")
    } else {
        tr!("disabled-tick-labels-off")
    };
    let options = notation_options();
    form.row(tr!("plot-axes-label-notation"), |ui| {
        let enabled = scale_enabled && takes && labels;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(
                ui,
                "plot_axis_label_notation",
                &mut axis.tick_label_notation,
                &options,
            )
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-notation", "hint"));
        shown.inner
    })
}

/// "Significant digits" (#689), under "Notation": the digits of the tick labels
/// written in Scientific or Engineering notation. Greyed with the tick labels
/// off, while an overlaid layer has no scale of its own, on the scales with
/// no notation, and in the notations that do not read it (Automatic, Decimal).
fn label_digits_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    use stokesforge_plot::TickNotation;
    let labels = axis.tick_labels;
    let takes = takes_label_notation(axis);
    let reads = matches!(
        axis.tick_label_notation,
        TickNotation::Scientific | TickNotation::Engineering
    );
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !labels {
        tr!("disabled-tick-labels-off")
    } else if !takes {
        tr!("disabled-label-notation-scale")
    } else {
        tr!("disabled-label-digits-notation")
    };
    form.row(tr!("plot-axes-label-digits"), |ui| {
        let enabled = scale_enabled && labels && takes && reads;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            page.number_field(
                ui,
                "axis_label_digits",
                &mut axis.tick_label_digits,
                &quantities::TICK_LABEL_DIGITS,
            )
            .changed
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-digits", "hint"));
        shown.inner
    })
}

/// A "number or Auto" row of the Advanced section (#344): `None` shows
/// "Auto" in gray, emptying the field makes it automatic. Grayed out with `reason`
/// when `enabled` is false (S-G4).
fn auto_value_row(
    form: &mut Form<'_>,
    kit: &impl DraftFields,
    label: String,
    id_salt: &'static str,
    value: &mut Option<f64>,
    quantity: &quantities::Quantity,
    (enabled, reason): (bool, String),
) -> bool {
    form.row(label, |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            kit.auto_number_field(ui, id_salt, value, quantity, &tr!("common-auto"))
                .changed
        });
        shown.response.on_disabled_hover_text(reason);
        shown.inner
    })
}

/// The collapsible "Advanced" block of the ticks (#344), closed by default:
/// length of the major and minor tick marks, width and color, all
/// Auto as long as they are not touched. Per axis, never copied to the others.
/// `enabled` false (mirror off) grays out everything, with `reason`.
fn advanced_ticks_block(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
    env: &mut PickerEnv,
    bottom_scale: Option<AxisScale>,
) -> bool {
    let unit_reason = reason.clone();
    form.collapsible("plot_axis_advanced_ticks", tr!("common-advanced"), |form| {
        let major = enabled && axis.ticks;
        let minor = enabled && axis.minor_ticks;
        let major_reason = if enabled {
            tr!("disabled-ticks-off")
        } else {
            reason.clone()
        };
        let minor_reason = if enabled {
            tr!("disabled-minor-ticks-off")
        } else {
            reason.clone()
        };
        let mut commit = auto_value_row(
            form,
            page,
            tr!("plot-axes-tick-length"),
            "axis_tick_length",
            &mut axis.tick_length,
            &quantities::TICK_LENGTH,
            (major, major_reason.clone()),
        );
        commit |= auto_value_row(
            form,
            page,
            tr!("plot-axes-minor-tick-length"),
            "axis_minor_tick_length",
            &mut axis.minor_tick_length,
            &quantities::TICK_LENGTH,
            (minor, minor_reason),
        );
        let any = major || minor;
        let any_reason = if enabled {
            tr!("disabled-ticks-off")
        } else {
            reason
        };
        commit |= auto_value_row(
            form,
            page,
            tr!("plot-axes-tick-width"),
            "axis_tick_width",
            &mut axis.tick_width,
            &quantities::TICK_WIDTH,
            (any, any_reason),
        );
        commit |= form
            .enabled(any, |form| {
                form.color(
                    &tr!("plot-axes-tick-mark-color"),
                    &mut axis.tick_mark_color,
                    ColorUsage::Text,
                    Some(&tr!("plot-axes-tick-mark-color", "auto")),
                    env,
                )
            })
            .inner;
        if let Some(bottom_scale) = bottom_scale {
            commit |= derived_unit_rows(form, axis, bottom_scale, enabled, unit_reason);
        }
        commit
    })
    .unwrap_or(false)
}

/// The direction of the ticks (#344): outward, inward or on both
/// sides. `enabled` false (mirror off, ticks off) grays out the choice,
/// with `reason`.
fn tick_direction_row(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    let enabled = enabled && axis.ticks;
    let reason = if axis.ticks {
        reason
    } else {
        tr!("disabled-ticks-off")
    };
    let options = [
        ChoiceOption::new(TickDirection::Out, tr!("plot-axes-tick-out")),
        ChoiceOption::new(TickDirection::In, tr!("plot-axes-tick-in")),
        ChoiceOption::new(TickDirection::Both, tr!("plot-axes-tick-both")),
    ];
    form.row(tr!("plot-axes-tick-direction"), |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(
                ui,
                "plot_axis_tick_direction",
                &mut axis.tick_direction,
                &options,
            )
        });
        shown.response.on_disabled_hover_text(reason);
        shown.inner
    })
}

/// The options of the Scale list (S-C1, #656), in the order of
/// [`stokesforge_plot::AxisScale::ALL`].
fn scale_options() -> Vec<ChoiceOption<stokesforge_plot::AxisScale>> {
    use stokesforge_plot::AxisScale;
    AxisScale::ALL
        .into_iter()
        .map(|scale| {
            let (label, hint) = match scale {
                AxisScale::Linear => (tr!("plot-axes-scale-linear"), None),
                AxisScale::Log => (
                    tr!("plot-axes-scale-log10"),
                    Some(tr!("plot-axes-scale-log10", "hint")),
                ),
                AxisScale::Ln => (
                    tr!("plot-axes-scale-ln"),
                    Some(tr!("plot-axes-scale-ln", "hint")),
                ),
                AxisScale::Log2 => (
                    tr!("plot-axes-scale-log2"),
                    Some(tr!("plot-axes-scale-log2", "hint")),
                ),
                AxisScale::Reciprocal => (
                    tr!("plot-axes-scale-reciprocal"),
                    Some(tr!("plot-axes-scale-reciprocal", "hint")),
                ),
                AxisScale::OffsetReciprocal => (
                    tr!("plot-axes-scale-offset-reciprocal"),
                    Some(tr!("plot-axes-scale-offset-reciprocal", "hint")),
                ),
                AxisScale::Probability => (
                    tr!("plot-axes-scale-probability"),
                    Some(tr!("plot-axes-scale-probability", "hint")),
                ),
                AxisScale::Probit => (
                    tr!("plot-axes-scale-probit"),
                    Some(tr!("plot-axes-scale-probit", "hint")),
                ),
                AxisScale::Logit => (
                    tr!("plot-axes-scale-logit"),
                    Some(tr!("plot-axes-scale-logit", "hint")),
                ),
            };
            let option = ChoiceOption::new(scale, label);
            match hint {
                Some(hint) => option.hint(hint),
                None => option,
            }
        })
        .collect()
}

/// Puts `scale` on the axis, and the axis back on Auto (#684): a range framed
/// for the old scale means nothing on the new one (a frozen 0.01..0.99 left on
/// Linear, a bound outside the domain of a logarithm), so every pick in the Type
/// list reframes the axis on its data, in the same undo step as the scale (one
/// Ctrl+Z restores both, typed range included). #655 and #656 did it only when
/// the frozen range could not be drawn; a range typed by hand is lost on a Type
/// change. The direction of the axis is kept (`orient`).
fn set_scale(axis: &mut AxisSpec, scale: stokesforge_plot::AxisScale) {
    axis.scale = scale;
    axis.auto_range = true;
    *axis = axis.orient();
}

/// Edits an [`AxisSpec`], in four groups: the axis title (one free text and
/// its colour, #506), its scale (logarithmic, From/To bounds: the axis direction is read
/// from their order), its display (axis, numbers, grid, color) and its
/// ticks (tick marks, direction, minor ticks, "Advanced" block). Returns `true` if the draft must be committed — see the head doc
/// of `plot_settings_window`.
fn axis_editor(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    (computed, hidden): (Option<(f64, f64)>, (usize, usize)),
    own_scale: Option<&mut bool>,
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    let mut commit = false;
    // No section heading: it would read « Axis title » above « Axis title »
    // (#506); the group only holds the title and its colour.
    commit |= formula_field(
        form,
        &tr!("plot-axes-title"),
        &tr!("plot-axes-title", "hint"),
        &mut axis.label,
    );
    commit |= form.color(
        &tr!("plot-title-color"),
        &mut axis.title_color,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-graph")),
        env,
    );
    commit |= text_size_row(
        form,
        page,
        (
            tr!("plot-axes-title-size"),
            tr!("plot-axes-title-size", "hint"),
        ),
        ("plot_axis_title_size", &mut axis.title_font.size),
        stokesforge_plot::TextRole::AxisTitle,
        scale,
        true,
    );

    form.section(tr!("plot-axes-scale-section"));
    // An overlaid layer's top / right tab (#396): its scale is its own only
    // when ticked, otherwise it follows the layer it covers and the fields
    // below are dead.
    let mut scale_enabled = true;
    if let Some(own) = own_scale {
        commit |= form.checkbox(
            own,
            tr!("plot-axes-own-scale"),
            Some(tr!("plot-axes-own-scale", "hint")),
        );
        scale_enabled = *own;
    }
    let scale_rows = form.enabled(scale_enabled, |form| {
        let mut commit = false;
        let options = scale_options();
        let mut scale = axis.scale;
        if form.row(tr!("plot-axes-scale"), |ui| {
            choice(ui, "plot_axis_scale", &mut scale, &options)
        }) {
            set_scale(axis, scale);
            commit = true;
        }
        // Said under the Type row, and live: the dialog redraws the graph as
        // the Type is picked, and the count comes from that drawing (#684).
        if hidden.0 > 0 {
            form.note_dimmed(tr!(
                "plot-axes-hidden-points-note",
                count = hidden.0,
                of = hidden.1
            ));
        }
        commit |= scale_offset_row(form, page, axis);
        // From and To: always editable (#344). Under Auto, they show the computed
        // bounds, in display order; typing in one freezes both bounds
        // (the other is taken from the computation) and the direction follows the order: From > To = inverted
        // axis. The "Auto" button gives the bounds back to the data, direction kept.
        let auto = axis.auto_range;
        let (mut min, mut max) = if auto {
            computed
                .map(|(low, high)| {
                    if axis.inverted {
                        (high, low)
                    } else {
                        (low, high)
                    }
                })
                .or(axis.range_min.zip(axis.range_max))
                .unwrap_or((0.0, 0.0))
        } else {
            (axis.range_min.unwrap_or(0.0), axis.range_max.unwrap_or(0.0))
        };
        // From and To are shown and typed in the numbers of the tick labels
        // (#676); the stored range stays in data, and only a field the user
        // touched is written back.
        let m = axis.tick_label_multiplier();
        let bound_quantity = displayed_bound_quantity(axis.scale, m);
        let transform = axis.transform();
        let (partner_min, partner_max) = (min, max);
        let (mut shown_min, mut shown_max) = (displayed(min, m), displayed(max, m));
        let mut changed = false;
        let mut auto_asked = false;
        // "From … to …" on a single row; the order is free, unlike the
        // analysis ranges (S-N11). The row wraps (#525): where the labels
        // column leaves too little room, the Auto button goes under the
        // fields instead of past the dialog edge, where it was invisible and
        // widened the page, so the texts below it wrapped past the edge too.
        form.row(tr!("plot-axes-from"), |ui| {
            ui.horizontal_wrapped(|ui| {
                // English fits with a fraction of a point to spare or short:
                // a one point tolerance keeps Auto on the row there.
                ui.set_max_width(ui.available_width() + 1.0);
                // A bound that would put the range across the pole of a
                // reciprocal scale is refused on the field just left (#656).
                let first = page.number_field_checked(
                    ui,
                    "axis_min",
                    &mut shown_min,
                    bound_quantity,
                    &|value| displayed_bound_check(transform, value, partner_max, m),
                );
                ui.label(tr!("analysis-field-to"));
                let second = page.number_field_checked(
                    ui,
                    "axis_max",
                    &mut shown_max,
                    bound_quantity,
                    &|value| displayed_bound_check(transform, value, partner_min, m),
                );
                if first.changed {
                    min = stored(shown_min, m);
                }
                if second.changed {
                    max = stored(shown_max, m);
                }
                changed |= first.changed || second.changed;
                auto_asked |= first.auto || second.auto;
                if ui
                    .add(egui::Button::new(tr!("plot-axes-from-auto")))
                    .on_hover_text(tr!("plot-axes-from-auto", "hint"))
                    .clicked()
                {
                    auto_asked = true;
                    Slot::<AutoAskedKey>::set(ui.ctx(), auto_asked_id(), true);
                }
                if changed || auto_asked {
                    Slot::<RangeTouchedKey>::set(ui.ctx(), range_touched_id(), true);
                }
            });
        });
        if auto_asked {
            axis.auto_range = true;
            // The stored bounds take the axis direction again.
            *axis = axis.orient();
            commit = true;
        } else if changed {
            axis.auto_range = false;
            axis.range_min = Some(min);
            axis.range_max = Some(max);
            axis.inverted = min > max;
            commit = true;
        }
        commit
    });
    if !scale_enabled {
        scale_rows
            .response
            .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    }
    commit |= scale_rows.inner;

    form.section(tr!("plot-axes-display-section"));
    commit |= form.field(|ui| {
        ui.add_enabled(
            scale_enabled,
            egui::Checkbox::new(&mut axis.visible, tr!("plot-axes-show-axis")),
        )
        .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"))
        .changed()
    });
    commit |= form.checkbox(
        &mut axis.tick_labels,
        tr!("plot-axes-show-tick-labels"),
        None,
    );
    commit |= text_size_row(
        form,
        page,
        (
            tr!("plot-axes-tick-label-size"),
            tr!("plot-axes-tick-label-size", "hint"),
        ),
        ("plot_axis_tick_label_size", &mut axis.tick_label_size),
        stokesforge_plot::TextRole::Label,
        scale,
        axis.tick_labels,
    );
    commit |= label_every_row(form, page, axis, true);
    commit |= label_factor_rows(form, page, axis, scale_enabled);
    commit |= label_notation_row(form, axis, scale_enabled);
    commit |= label_digits_row(form, page, axis, scale_enabled);
    commit |= form.checkbox(&mut axis.grid, tr!("plot-axes-show-gridlines"), None);
    commit |= form.color(
        &tr!("plot-axes-color"),
        &mut axis.tick_color,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-graph")),
        env,
    );
    form.note(tr!("plot-axes-color-note"));

    // Reference lines (#665): lines at data values, drawn without the
    // gridlines. They live here, next to the grid, for now; as this tab grows
    // they may move to a Graph Properties tab of their own one day, with a
    // colour and a dash per line (#686, not planned). Never on a mirror axis
    // (`mirror_axis_editor`), which has none.
    form.section(tr!("plot-axes-reference-section"));
    let reference_rows = form.enabled(scale_enabled, |form| reference_lines_rows(form, page, axis));
    if !scale_enabled {
        reference_rows
            .response
            .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    }
    commit |= reference_rows.inner;

    form.section(tr!("plot-axes-ticks-section"));
    commit |= form.checkbox(&mut axis.ticks, tr!("plot-axes-show-ticks"), None);
    commit |= tick_direction_row(form, axis, true, String::new());
    commit |= minor_ticks_rows(form, page, axis, true, String::new());
    commit |= advanced_ticks_block(form, page, axis, true, String::new(), env, None);
    commit
}

/// The fields of one curve (#510): name, plot type, bins or width, Y axis,
/// error columns, presence in the legend. Returns `true` if the draft must be
/// committed — see the head doc of `plot_settings_window`.
///
/// [`PlotType::Unknown`] (C5, `guide-de-correction-robustesse.md` §F3) is
/// **never** in the offered list: it is the plot type of a
/// newer version of StokesForge, and offering it would suggest one can
/// go back to it when nothing knows how to rebuild it. A series that
/// carries it is still shown, read-only for this one field — the
/// rest (name, visibility…) stays editable as usual.
///
/// Only the curve page shows them: what is common to a group (gradient, line,
/// symbol) is on the group page, see [`series_style_editor`]. The Y axis is
/// written into the series only: the page applies it through
/// `PanelSpec::set_series_axis`.
pub(super) fn series_curve_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    auto_bar_width: f64,
    overlay: bool,
    error_columns: &[(NodeId, String)],
) -> bool {
    form(ui, "plot_series_editor", |form| {
        let mut commit = false;
        form.section(tr!("curve-section"));
        commit |= formula_field(
            form,
            &tr!("plot-series-name"),
            &tr!("plot-series-name", "hint"),
            &mut series.name,
        );
        // The plot type is set series by series (#213).
        commit |= form.row(tr!("plot-series-plot-type"), |ui| match &series.plot_type {
            PlotType::Unknown(_) => {
                ui.weak(tr!("plot-series-type-unknown"));
                false
            }
            _ => choice(
                ui,
                "plot_config_series_type",
                &mut series.plot_type,
                &[
                    PlotType::Scatter,
                    PlotType::Line,
                    PlotType::LineScatter,
                    PlotType::Bar,
                    PlotType::Histogram,
                    PlotType::ErrorBar,
                ]
                .map(|candidate| {
                    let label = plot_type_label(&candidate);
                    ChoiceOption::new(candidate, label)
                }),
            ),
        });
        // Bins and width (#359): only for the type they concern.
        match series.plot_type {
            PlotType::Histogram => commit |= bins_row(form, page, series),
            PlotType::Bar => commit |= width_row(form, page, series, auto_bar_width),
            _ => {}
        }
        commit |= axis_row(form, series, overlay);
        // Error columns (#360): Y error and X error, "None" first. Per
        // series (the columns are data, not style). Not for a "row" series
        // (#166) nor a histogram, which has no point to put a whisker on.
        if series.row.is_none() && series.plot_type != PlotType::Histogram {
            commit |= error_row(
                form,
                (
                    tr!("plot-series-y-error"),
                    tr!("plot-series-y-error", "hint"),
                ),
                "plot_series_y_error",
                error_columns,
                &mut series.y_error,
            );
            commit |= error_row(
                form,
                (
                    tr!("plot-series-x-error"),
                    tr!("plot-series-x-error", "hint"),
                ),
                "plot_series_x_error",
                error_columns,
                &mut series.x_error,
            );
        }
        // "Show series" is the checkbox of the series list (curve_settings.rs).
        commit |= form.checkbox(
            &mut series.show_in_legend,
            tr!("plot-series-show-in-legend"),
            None,
        );
        commit
    })
}

/// The line and the symbol of a series (#510), the page of a curve (this curve
/// only) and the page of a group (the first member, copied to the others by
/// the page). `colors` is false on the group page: the gradient provides
/// them; `color_hint` is the hover of an editable color that overrides the
/// group's gradient (#510 D4); `symbols` shows the Symbol section (#547);
/// `color_reason` greys them out, with its sentence, when the color bar
/// of the layer provides them.
pub(super) fn series_style_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    env: &mut PickerEnv,
    (color_reason, color_hint): (Option<String>, Option<String>),
    colors: bool,
    symbols: bool,
) -> bool {
    // A hand change of the line or marker style is a choice, like a colour
    // (#635): no theme gives that look back.
    let look = |series: &stokesforge_plot::SeriesSpec| {
        (
            series.line.style,
            series.line.width,
            series.symbol.shape,
            series.symbol.size,
            series.symbol.every,
        )
    };
    let before = look(series);
    let committed = form(ui, "plot_series_style", |form| {
        let mut commit = false;
        form.section(tr!("plot-series-line-section"));
        if colors {
            let out = form.enabled(color_reason.is_none(), |form| {
                let label = tr!("plot-series-line-color");
                form.row(&label, |ui| {
                    let changed = stokesforge_widgets::color_picker::color_button(
                        ui,
                        &label,
                        &mut series.line.color,
                        ColorUsage::Curves,
                        None,
                        env,
                    );
                    if changed {
                        // A colour chosen by hand: no theme recolours it (#635).
                        series.color_source = stokesforge_plot::CurveColorSource::Picked;
                    }
                    // A "?" beside the swatch: the swatch's own tooltip (its
                    // hex) would hide a bubble on the whole row (#510 D4).
                    if let Some(hint) = &color_hint {
                        stokesforge_widgets::hover_help::help_text(ui, hint.clone());
                    }
                    changed
                })
            });
            if let Some(reason) = &color_reason {
                out.response.on_disabled_hover_text(reason);
            }
            commit |= out.inner;
        }
        commit |= form.row(tr!("plot-series-line-style"), |ui| {
            choice(
                ui,
                "plot_config_line_style",
                &mut series.line.style,
                &[
                    LineStyle::None,
                    LineStyle::Solid,
                    LineStyle::Dash,
                    LineStyle::Dot,
                    LineStyle::DashDot,
                ]
                .map(|candidate| ChoiceOption::new(candidate, line_style_label(candidate))),
            )
        });
        commit |= form.row(tr!("plot-series-line-width"), |ui| {
            page.number_field(
                ui,
                "series_line_width",
                &mut series.line.width,
                &quantities::LINE_WIDTH,
            )
            .changed
        });

        // The section exists only for a plot type that draws symbols (#547);
        // the values of a hidden section are kept.
        if !symbols {
            return commit;
        }
        form.section(tr!("plot-series-symbol-section"));
        commit |= form.row(tr!("plot-series-symbol-shape"), |ui| {
            choice(
                ui,
                "plot_config_symbol_shape",
                &mut series.symbol.shape,
                &[
                    SymbolShape::None,
                    SymbolShape::Circle,
                    SymbolShape::Square,
                    SymbolShape::Triangle,
                    SymbolShape::Diamond,
                    SymbolShape::Plus,
                    SymbolShape::Cross,
                ]
                .map(|candidate| ChoiceOption::new(candidate, symbol_shape_label(candidate))),
            )
        });
        commit |= form.row(tr!("plot-series-symbol-size"), |ui| {
            page.number_field(
                ui,
                "series_symbol_size",
                &mut series.symbol.size,
                &quantities::SYMBOL_SIZE,
            )
            .changed
        });
        let has_shape = series.symbol.shape != SymbolShape::None;
        let every = form.enabled(has_shape, |form| {
            form.row(tr!("plot-series-symbol-every"), |ui| {
                let mut value = f64::from(series.symbol.every.get());
                let changed = page
                    .number_field(
                        ui,
                        "series_symbol_every",
                        &mut value,
                        &quantities::SYMBOL_EVERY,
                    )
                    .changed;
                if changed {
                    series.symbol.every = stokesforge_plot::SymbolEvery::from_stored(value as u32);
                }
                changed
            })
        });
        if !has_shape {
            every
                .response
                .on_disabled_hover_text(tr!("disabled-symbol-every-no-shape"));
        }
        commit |= every.inner;
        if colors {
            let out = form.enabled(color_reason.is_none(), |form| {
                form.color(
                    &tr!("plot-series-symbol-color"),
                    &mut series.symbol.color,
                    ColorUsage::Curves,
                    Some(&tr!("plot-color-same-as-line")),
                    env,
                )
            });
            if let Some(reason) = &color_reason {
                out.response.on_disabled_hover_text(reason);
            } else if let Some(hint) = &color_hint {
                out.response.on_hover_text(hint);
            }
            if out.inner {
                series.color_source = stokesforge_plot::CurveColorSource::Picked;
            }
            commit |= out.inner;
        }
        commit
    });
    if committed && look(series) != before {
        series.color_source = stokesforge_plot::CurveColorSource::Picked;
    }
    committed
}

/// The Bins row of a Histogram series (#359).
fn bins_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
) -> bool {
    form.row(tr!("plot-series-bins"), |ui| {
        let mut bins = series.histogram_bins.get();
        let changed = page
            .number_field(
                ui,
                "series_histogram_bins",
                &mut bins,
                &quantities::HISTOGRAM_BINS,
            )
            .changed;
        match stokesforge_plot::BinCount::new(bins) {
            Some(count) if changed => {
                series.histogram_bins = count;
                true
            }
            _ => false,
        }
    })
}

/// The Width row of a Bar series (#359).
fn width_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    auto_bar_width: f64,
) -> bool {
    let hint = tr!(
        "common-value-auto",
        value = stokesforge_widgets::number_field::format_value(
            auto_bar_width,
            quantities::BAR_WIDTH.decimals
        )
    );
    // A width the software wrote (#634) is shown as Auto; typing one, even
    // equal to it, makes it a hand value for good (the flag, never a number
    // comparison).
    let mut shown = if series.bar_width_auto {
        None
    } else {
        series.bar_width
    };
    let changed = form.row(tr!("plot-series-bar-width"), |ui| {
        page.auto_number_field_effective(
            ui,
            "series_bar_width",
            &mut shown,
            &quantities::BAR_WIDTH,
            &hint,
            Some(auto_bar_width),
        )
        .changed
    });
    if changed {
        series.bar_width = shown;
        series.bar_width_auto = false;
    }
    changed
}

/// The Y axis row (#358): Left or Right. Only the series field changes; the
/// page applies it through `PanelSpec::set_series_axis`.
fn axis_row(form: &mut Form<'_>, series: &mut stokesforge_plot::SeriesSpec, overlay: bool) -> bool {
    // Y axis (#358): Left or Right. Here only the series field changes;
    // `curve_page` applies it through `PanelSpec::set_series_axis` (the
    // right axis becomes visible). Grayed out
    // on an overlaid layer: the rendering ignores Right there.
    form.row(tr!("plot-series-axis"), |ui| {
        let shown = ui.add_enabled_ui(!overlay, |ui| {
            choice(
                ui,
                "plot_config_series_axis",
                &mut series.axis,
                &[
                    ChoiceOption::new(stokesforge_plot::SeriesAxis::Left, tr!("plot-axis-left")),
                    ChoiceOption::new(stokesforge_plot::SeriesAxis::Right, tr!("plot-axis-right")),
                ],
            )
        });
        if overlay {
            shown
                .response
                .on_disabled_hover_text(tr!("plot-series-axis", "disabled"));
        } else {
            shown
                .response
                .on_hover_text(tr!("plot-series-axis", "hint"));
        }
        shown.inner
    })
}

/// What the group page shares between its curves (#510 D1, D2): the Y axis,
/// and Bins or Width when `bins` / `width` say every curve of the group has
/// that type. The first member is edited; the page copies what changed.
pub(super) fn series_group_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    (bins, width): (bool, bool),
    auto_bar_width: f64,
    overlay: bool,
) -> bool {
    form(ui, "plot_group_editor", |form| {
        let mut commit = false;
        form.section(tr!("curve-group-curves-section"));
        if bins {
            commit |= bins_row(form, page, series);
        }
        if width {
            commit |= width_row(form, page, series, auto_bar_width);
        }
        commit |= axis_row(form, series, overlay);
        commit
    })
}

/// A "Y error" / "X error" row (#360): None, then the candidate columns.
fn error_row(
    form: &mut Form<'_>,
    (label, hint): (String, String),
    id_salt: &str,
    columns: &[(NodeId, String)],
    value: &mut Option<NodeId>,
) -> bool {
    form.row(label, |ui| {
        let mut options = vec![ChoiceOption::new(None, tr!("plot-series-error-none"))];
        options.extend(
            columns
                .iter()
                .map(|(id, name)| ChoiceOption::new(Some(*id), name.clone())),
        );
        let changed = choice(ui, id_salt, value, &options);
        help_text(ui, hint);
        changed
    })
}

/// Edits a [`stokesforge_plot::LegendSpec`]: visibility, place, text, font,
/// frame, background and layout (#507). Returns `true` if the draft must be
/// committed — see the head doc of `plot_settings_window`.
///
/// `row_columns` lists the columns a row series of the panel can read
/// (#499); empty when the panel has no row series.
///
/// The controls mirror what the application already has: the font, size and
/// text color of the format toolbar, the width and the Auto color of the axis
/// ticks, the Auto background of a layer (#398).
fn legend_editor(
    ui: &mut egui::Ui,
    legend: &mut stokesforge_plot::LegendSpec,
    row_columns: &[(NodeId, String)],
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    form(ui, "plot_legend_page", |form| {
        let mut commit = form.checkbox(&mut legend.visible, tr!("plot-legend-show"), None);
        commit |= legend_position_row(form, legend);
        commit |= legend_text_editor(form, &mut legend.text, row_columns);
        commit |= legend_font_section(form, legend, scale, env);
        commit |= legend_frame_section(form, legend, env);
        commit |= legend_layout_section(form, legend);
        commit
    })
}

/// Position: a dragged legend (its offset wins over the corner) shows
/// « Dragged »; choosing any corner, even the one it names, drops the offset.
fn legend_position_row(form: &mut Form<'_>, legend: &mut stokesforge_plot::LegendSpec) -> bool {
    let dragged = legend.is_dragged();
    let mut shown = (!dragged).then_some(legend.position);
    let mut options: Vec<ChoiceOption<Option<LegendPosition>>> = [
        LegendPosition::TopLeft,
        LegendPosition::TopRight,
        LegendPosition::BottomLeft,
        LegendPosition::BottomRight,
    ]
    .map(|place| ChoiceOption::new(Some(place), legend_position_label(place)))
    .into();
    if dragged {
        options.insert(
            0,
            ChoiceOption::new(None, tr!("plot-legend-position-dragged")),
        );
    }
    let picked = form.row(tr!("plot-legend-position"), |ui| {
        choice(ui, "plot_config_legend_position", &mut shown, &options)
    });
    if let (true, Some(place)) = (picked, shown) {
        legend.set_position(place);
        return true;
    }
    false
}

/// Font, size and color of the entries: the values of the format toolbar,
/// with its labels and its list (graph font, then embedded, then installed).
fn legend_font_section(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    form.section(tr!("plot-legend-text-section"));
    let mut commit = form.row(tr!("format-font"), |ui| {
        font_row(ui, "plot_legend_font", &mut legend.font.family)
    });
    let auto_size = scale.auto_size(stokesforge_plot::TextRole::Label);
    commit |= form.row(tr!("plot-text-size"), |ui| {
        auto_number_field_effective(
            ui,
            "plot_legend_font_size",
            &mut legend.font.size,
            &quantities::TEXT_FORMAT_SIZE,
            &tr!(
                "common-value-auto",
                value = format_value(auto_size, quantities::TEXT_FORMAT_SIZE.decimals)
            ),
            Some(auto_size),
        )
        .changed
    });
    commit |= form.color(
        &tr!("format-color"),
        &mut legend.color,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-graph")),
        env,
    );
    commit
}

/// Frame (shown, color, thickness) and background of the legend.
fn legend_frame_section(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
    env: &mut PickerEnv,
) -> bool {
    form.section(tr!("plot-legend-frame-section"));
    let mut commit = form.checkbox(&mut legend.frame, tr!("plot-legend-frame-show"), None);
    let shown = legend.frame;
    commit |= form
        .enabled(shown, |form| {
            form.color(
                &tr!("plot-legend-frame-color"),
                &mut legend.frame_color,
                ColorUsage::Text,
                Some(&tr!("plot-legend-frame-color", "auto")),
                env,
            )
        })
        .inner;
    commit |= auto_value_row(
        form,
        &Plain,
        tr!("plot-legend-frame-width"),
        "plot_legend_frame_width",
        &mut legend.frame_width,
        &quantities::LEGEND_FRAME_WIDTH,
        (shown, tr!("disabled-legend-frame-off")),
    );
    commit |= form.color(
        &tr!("plot-general-background"),
        &mut legend.background,
        ColorUsage::Background,
        Some(&tr!("plot-legend-background-auto")),
        env,
    );
    commit
}

/// Columns, gaps and length of the line sample.
fn legend_layout_section(form: &mut Form<'_>, legend: &mut stokesforge_plot::LegendSpec) -> bool {
    form.section(tr!("plot-legend-layout-section"));
    let mut commit = form.row(tr!("plot-legend-columns"), |ui| {
        number_field(
            ui,
            "plot_legend_columns",
            &mut legend.columns,
            &quantities::LEGEND_COLUMNS,
        )
        .changed
    });
    for (label, id_salt, value) in [
        (
            tr!("plot-legend-row-gap"),
            "plot_legend_row_gap",
            &mut legend.row_gap,
        ),
        (
            tr!("plot-legend-column-gap"),
            "plot_legend_column_gap",
            &mut legend.column_gap,
        ),
    ] {
        commit |= form.row(label, |ui| {
            auto_number_field(
                ui,
                id_salt,
                value,
                &quantities::LEGEND_GAP,
                &tr!("common-auto"),
            )
            .changed
        });
    }
    commit |= form.row(tr!("plot-legend-swatch-length"), |ui| {
        auto_number_field(
            ui,
            "plot_legend_swatch_length",
            &mut legend.swatch_length,
            &quantities::LEGEND_SWATCH_LENGTH,
            &tr!("common-auto"),
        )
        .changed
    });
    commit
}

/// The columns a row series (#166) of the selected layer can read for its
/// legend entry (#499): those of the sheet of its anchor column. Empty if the
/// layer has no row series.
pub(super) fn legend_row_columns(state: &AppState, graph: NodeId) -> Vec<(NodeId, String)> {
    let Some(edit) = state.plot_edit().filter(|edit| edit.graph == graph) else {
        return Vec::new();
    };
    let tree = state.tree();
    let Some(anchor) = edit
        .spec
        .panels
        .get(edit.selected_panel)
        .and_then(|panel| panel.series.iter().find(|series| series.row.is_some()))
        .map(|series| series.y)
    else {
        return Vec::new();
    };
    let Some(sheet) = tree.parent(anchor).ok().flatten() else {
        return Vec::new();
    };
    tree.node(sheet)
        .map(|node| node.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            tree.node(id)?.as_column()?;
            Some((
                id,
                stokesforge_app_state::state::column_letter_name(tree, id),
            ))
        })
        .collect()
}

/// The « Text from » setting of a legend (#499): the header row, the custom
/// template and, for a row series, the column read on that row.
fn legend_text_editor(
    form: &mut Form<'_>,
    text: &mut stokesforge_plot::LegendText,
    row_columns: &[(NodeId, String)],
) -> bool {
    use stokesforge_plot::LegendTextFrom;
    let mut options: Vec<ChoiceOption<LegendTextFrom>> = LegendTextFrom::CHOICES
        .iter()
        .map(|from| ChoiceOption::new(from.clone(), legend_text_from_label(from)))
        .collect();
    // A choice written by a newer version stays visible, and selected.
    if let LegendTextFrom::Unknown(_) = text.from {
        options.push(ChoiceOption::new(
            text.from.clone(),
            legend_text_from_label(&text.from),
        ));
    }
    let previous = text.from.clone();
    let mut commit = form.row(tr!("plot-legend-text-from"), |ui| {
        choice(ui, "plot_legend_text_from", &mut text.from, &options)
    });
    if commit && text.from == LegendTextFrom::Custom && previous != LegendTextFrom::Custom {
        // « Custom… » starts from the Typst equivalent of the previous choice
        // (never over what was typed).
        text.from = previous;
        text.choose_custom();
    }
    if text.from == LegendTextFrom::Custom {
        let help_hidden = formula_help_hidden_in_body(form.ui().ctx());
        if let Some(template) =
            legend_template_field(form, "plot_legend_template", &text.template, help_hidden)
        {
            text.template = template;
            commit = true;
        }
    }
    if !row_columns.is_empty() {
        #[derive(Clone, Copy, PartialEq)]
        enum RowText {
            Number,
            Column,
        }
        let mut mode = if text.row_column.is_some() {
            RowText::Column
        } else {
            RowText::Number
        };
        let changed = form.row(tr!("plot-legend-row-text"), |ui| {
            choice(
                ui,
                "plot_legend_row_text",
                &mut mode,
                &[
                    ChoiceOption::new(RowText::Number, tr!("plot-legend-row-number")),
                    ChoiceOption::new(RowText::Column, tr!("plot-legend-row-column-value")),
                ],
            )
        });
        if changed {
            text.row_column = match mode {
                RowText::Number => None,
                RowText::Column => text.row_column.or(row_columns.first().map(|(id, _)| *id)),
            };
            commit = true;
        }
        if let Some(chosen) = text.row_column.as_mut() {
            let selected = row_columns
                .iter()
                .find(|(id, _)| id == chosen)
                .map_or_else(String::new, |(_, name)| name.clone());
            commit |= form.row(tr!("plot-legend-row-column"), |ui| {
                let mut picked = false;
                egui::ComboBox::from_id_salt("plot_legend_row_column")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (id, name) in row_columns {
                            picked |= ui.selectable_value(chosen, *id, name).clicked();
                        }
                    });
                picked
            });
        }
    }
    commit
}

/// Label of a [`PlotType`], including [`PlotType::Unknown`] (out of
/// caution: this arm exists so that the function stays total, but
/// `series_curve_editor` never shows it — an unknown type does not go through the
/// dropdown menu that calls this function).
fn plot_type_label(plot_type: &PlotType) -> String {
    match plot_type {
        PlotType::Scatter => tr!("plot-type-scatter"),
        PlotType::Line => tr!("plot-type-line"),
        PlotType::LineScatter => tr!("plot-type-line-symbol"),
        PlotType::Bar => tr!("plot-type-bar"),
        PlotType::Histogram => tr!("plot-type-histogram"),
        PlotType::ErrorBar => tr!("plot-type-error-bars"),
        PlotType::Unknown(_) => tr!("plot-type-unknown"),
    }
}

/// Label of a [`LineStyle`].
pub(super) fn line_style_label(style: LineStyle) -> String {
    match style {
        LineStyle::None => tr!("plot-line-style-none"),
        LineStyle::Solid => tr!("plot-line-style-solid"),
        LineStyle::Dash => tr!("plot-line-style-dashed"),
        LineStyle::Dot => tr!("plot-line-style-dotted"),
        LineStyle::DashDot => tr!("plot-line-style-dash-dot"),
    }
}

/// Label of a [`SymbolShape`].
pub(super) fn symbol_shape_label(shape: SymbolShape) -> String {
    match shape {
        SymbolShape::None => tr!("plot-symbol-none"),
        SymbolShape::Circle => tr!("plot-symbol-circle"),
        SymbolShape::Square => tr!("plot-symbol-square"),
        SymbolShape::Triangle => tr!("plot-symbol-triangle"),
        SymbolShape::Diamond => tr!("plot-symbol-diamond"),
        SymbolShape::Plus => tr!("plot-symbol-plus"),
        SymbolShape::Cross => tr!("plot-symbol-cross"),
    }
}

/// Label of a [`LegendPosition`].
fn legend_position_label(position: LegendPosition) -> String {
    match position {
        LegendPosition::TopLeft => tr!("plot-legend-top-left"),
        LegendPosition::TopRight => tr!("plot-legend-top-right"),
        LegendPosition::BottomLeft => tr!("plot-legend-bottom-left"),
        LegendPosition::BottomRight => tr!("plot-legend-bottom-right"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::{NodeId, Project};
    use stokesforge_plot::{PanelSpec, RawVariant, SeriesSpec};
    use stokesforge_session::Session;
    use stokesforge_ui_testkit::{distinct, image, key, text_exact, texts, xy_columns, Text};

    // -- Tooling ----------------------------------------------------------

    fn is_painted(texts: &[Text], wanted: &str) -> bool {
        texts.iter().any(|t| t.text == wanted)
    }

    fn click_event(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// The first panel, mutable (`Panels` can only be indexed for reading).
    fn first_panel(spec: &mut PlotSpec) -> &mut PanelSpec {
        spec.panels.get_mut(0).unwrap()
    }

    fn unknown() -> PlotType {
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

    /// #684: the note under the Type row says how many points the scale hides,
    /// and nothing when none. Witness: a note painted at 0, or never painted.
    #[test]
    fn the_type_row_is_followed_by_a_note_when_the_scale_hides_points() {
        let context = egui::Context::default();
        let mut axis = stokesforge_plot::AxisSpec::default();
        let (_, quiet) = paint_axis_hiding(&context, &mut axis, None, (0, 3));
        assert!(!is_painted(
            &quiet,
            &tr!("plot-axes-hidden-points-note", count = 2, of = 3)
        ));
        // "2 of 3": the hidden count and the points that had a value to place.
        let (_, noted) = paint_axis_hiding(&context, &mut axis, None, (2, 3));
        assert!(is_painted(
            &noted,
            "2 of 3 points are outside this scale: hidden"
        ));
        let (_, wrong) = paint_axis_hiding(&context, &mut axis, None, (2, 5));
        assert!(!is_painted(
            &wrong,
            "2 of 3 points are outside this scale: hidden"
        ));
        let (_, one) = paint_axis_hiding(&context, &mut axis, None, (1, 4));
        assert!(is_painted(
            &one,
            "1 of 4 points is outside this scale: hidden"
        ));
    }

    /// #656: the message of a range across the pole says so.
    #[test]
    fn the_pole_messages_are_phrased_per_scale() {
        use stokesforge_plot::{AxisScale, AxisTransform};
        let reciprocal = AxisTransform::from(AxisScale::Reciprocal);
        assert_eq!(
            super::bound_check(reciprocal, -1.0, 5.0, 1.0),
            Some(tr!("field-refused-range-pole"))
        );
        assert_eq!(super::bound_check(reciprocal, 1.0, 5.0, 1.0), None);
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert!(super::bound_check(offset, -300.0, 100.0, 1.0)
            .is_some_and(|text| text.contains("-273.15")));
        assert!(super::bound_check(offset, -273.15, 100.0, 1.0).is_some());
        assert_eq!(super::bound_check(offset, -100.0, 100.0, 1.0), None);
        let linear = AxisTransform::from(AxisScale::Linear);
        assert_eq!(super::bound_check(linear, -1.0, 5.0, 1.0), None);
    }

    /// #676: the displayed bound of a fraction axis is checked on its data value
    /// (0..m excluded), and the pole message of a reciprocal axis is told in
    /// displayed numbers.
    #[test]
    fn the_bound_checks_work_on_data_values_and_tell_displayed_numbers() {
        use stokesforge_plot::{AxisScale, AxisTransform};
        let probability = AxisTransform::from(AxisScale::Probability);
        assert!(super::displayed_bound_check(probability, 150.0, 0.5, 100.0).is_some());
        assert!(super::displayed_bound_check(probability, 0.0, 0.5, 100.0).is_some());
        assert_eq!(
            super::displayed_bound_check(probability, 50.0, 0.9, 100.0),
            None
        );
        assert!(
            super::displayed_bound_quantity(AxisScale::Probability, 100.0).domain
                == stokesforge_plot::ScaleDomain::All
        );
        assert!(
            super::displayed_bound_quantity(AxisScale::Probability, 1.0).domain
                == stokesforge_plot::ScaleDomain::Fraction
        );
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert!(super::bound_check(offset, -300.0, 100.0, 2.0)
            .is_some_and(|text| text.contains("-546.3")));
        // The Offset row's refusal tells the pole in displayed numbers too.
        assert_eq!(super::offset_pole_shown(273.15, 2.0), -546.3);
        assert_eq!(super::offset_pole_shown(273.15, 1.0), -273.15);
        assert_eq!(super::displayed(0.3, 100.0), 30.0);
        assert_eq!(super::stored(30.0, 100.0), 0.3);
    }

    /// #715: a color bar made visible while the Legend tab is up opens its
    /// section on the next pass, though the header was already drawn closed.
    /// Witness: the write of "was shown" removed in `color_bar_section` leaves
    /// the section closed.
    #[test]
    fn the_color_bar_section_opens_when_the_bar_becomes_visible() {
        use super::super::color_bar_settings::color_bar_section;
        use stokesforge_plot::ColorBarSpec;
        let context = stokesforge_ui_testkit::context();
        let project = Project::new("Bar").unwrap();
        let mut panel = PanelSpec::at(0, 0);
        panel.color_bar = Some(ColorBarSpec {
            visible: false,
            ..ColorBarSpec::default()
        });
        let basis = TextBasis::of(&PlotSpec::default());
        let pass = |panel: &mut PanelSpec| {
            texts(&image(&context, Vec::new(), |ui| {
                color_bar_section(ui, panel, project.tree(), &[], false, basis);
            }))
        };
        let shown = tr!("plot-color-bar-show");
        pass(&mut panel);
        assert!(!is_painted(&pass(&mut panel), &shown), "hidden: closed");
        if let Some(bar) = panel.color_bar.as_mut() {
            bar.visible = true;
        }
        pass(&mut panel);
        assert!(
            is_painted(&pass(&mut panel), &shown),
            "visible: the section opened by itself"
        );
    }

    /// #499: the break label sits between two ticked groups only (none after
    /// the last). Witness: a break on every group fails.
    #[test]
    fn breaks_sit_between_ticked_groups() {
        use super::super::color_bar_settings::groups_with_a_break;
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

    /// The result of each frame of [`formula_field`] on `value`, and its
    /// texts painted in the last one.
    fn field(
        context: &egui::Context,
        value: &mut String,
        frames: Vec<Vec<egui::Event>>,
    ) -> (Vec<bool>, Vec<Text>) {
        let mut results = Vec::new();
        let mut painted = Vec::new();
        for events in frames {
            // A frame can take two passes (the form grid is
            // measured on the first): its result is that of its passes.
            let mut result = false;
            painted = texts(&image(context, events, |ui| {
                result |= form(ui, "trial", |form| {
                    formula_field(form, "Quantity", "Help", value)
                });
            }));
            results.push(result);
        }
        (results, painted)
    }

    /// Number of red frames ("refused") painted in `shapes`.
    fn red_frames(shapes: &[egui::epaint::ClippedShape]) -> usize {
        let red = stokesforge_widgets::theme::field_refused_color();
        shapes
            .iter()
            .filter(|painted| match &painted.shape {
                egui::Shape::Rect(rect) => rect.stroke.color == red,
                _ => false,
            })
            .count()
    }

    /// S-T3: a Typst text that does not compile, once the field is left, is
    /// flagged by the red frame of a refusal; a valid text is not.
    #[test]
    fn a_typst_error_paints_the_fields_red_frame() {
        let context = stokesforge_ui_testkit::context();
        let paint = |value: &mut String| {
            image(&context, vec![], |ui| {
                form(ui, "trial", |form| {
                    formula_field(form, "Quantity", "Help", value)
                });
            })
        };
        let mut valid = String::from("$lambda$ (nm)");
        let mut faulty = String::from("$ (unclosed");
        // Two frames: the form grid is measured on the first.
        paint(&mut valid);
        paint(&mut faulty);
        assert_eq!(red_frames(&paint(&mut valid)), 0);
        assert_eq!(red_frames(&paint(&mut faulty)), 1);
    }

    /// #501: a field of a graph text defines the variables before it
    /// diagnoses: `#ln` is valid (no red frame), `#nope` is not, in an axis
    /// title field as in the others. Witness: the plain Typst diagnosis of the
    /// text finds no `ln` and turns the valid variable red.
    #[test]
    fn a_variable_is_valid_in_a_text_field_and_an_unknown_name_is_red() {
        let context = stokesforge_ui_testkit::context();
        let paint = |value: &mut String| {
            image(&context, vec![], |ui| {
                form(ui, "trial", |form| {
                    formula_field(
                        form,
                        &tr!("plot-axes-title"),
                        &tr!("plot-axes-title", "hint"),
                        value,
                    )
                });
            })
        };
        let mut known = String::from("#ln (#u)");
        let mut unknown = String::from("#nope");
        paint(&mut known);
        paint(&mut unknown);
        assert_eq!(red_frames(&paint(&mut known)), 0);
        assert_eq!(red_frames(&paint(&mut unknown)), 1);
    }

    /// S-T3 in context: a faulty markup is typed, Enter leaves the field, the
    /// red frame appears.
    #[test]
    fn a_typed_then_committed_typst_error_turns_red() {
        let context = stokesforge_ui_testkit::context();
        let mut value = String::from("abc");
        let paint = |value: &mut String, events: Vec<egui::Event>| {
            image(&context, events, |ui| {
                form(ui, "trial", |form| {
                    formula_field(form, "Quantity", "Help", value)
                });
            })
        };
        paint(&mut value, vec![]);
        let frame_shapes = paint(&mut value, vec![]);
        let inside = text_exact(&texts(&frame_shapes), "abc").center;
        paint(&mut value, vec![egui::Event::PointerMoved(inside)]);
        paint(&mut value, vec![click_event(inside, true)]);
        paint(&mut value, vec![click_event(inside, false)]);
        paint(&mut value, vec![egui::Event::Text("$x".into())]);
        assert!(value.contains("$x"), "{value:?}");
        assert_eq!(red_frames(&paint(&mut value, vec![])), 0, "while typing");
        paint(&mut value, vec![key(egui::Key::Enter)]);
        paint(&mut value, vec![]);
        assert_eq!(red_frames(&paint(&mut value, vec![])), 1);
    }

    /// [`formula_field`] commits only on focus loss — Enter or a click
    /// elsewhere —, never on each keystroke: the input reaches the value
    /// (preview) without asking for a commit.
    #[test]
    fn a_text_field_commits_only_on_focus_loss() {
        let context = stokesforge_ui_testkit::context();
        let mut value = String::from("abc");
        let (results, painted) = field(&context, &mut value, vec![vec![], vec![]]);
        assert_eq!(results, [false, false]);
        assert!(is_painted(&painted, "Quantity"), "the label is painted");
        let inside = text_exact(&painted, "abc").center;
        let outside = egui::pos2(1000.0, 800.0);
        let focus_field = vec![
            vec![egui::Event::PointerMoved(inside)],
            vec![click_event(inside, true)],
            vec![click_event(inside, false)],
        ];

        // Enter.
        let (results, _) = field(&context, &mut value, focus_field.clone());
        assert_eq!(results, [false; 3], "taking focus does not commit");
        let (results, _) = field(
            &context,
            &mut value,
            vec![vec![egui::Event::Text("Z".into())], vec![]],
        );
        assert_eq!(results, [false, false], "a keystroke does not commit");
        assert!(
            value.contains('Z'),
            "the keystroke reaches the value: {value:?}"
        );
        // egui 0.36 reports focus loss over two frames (`lost_focus`:
        // focus at the start of this frame *or* the previous one); committing twice
        // has no effect (`AppState::commit_plot_edit` commits only a
        // draft that differs from the model).
        let (results, _) = field(
            &context,
            &mut value,
            vec![vec![key(egui::Key::Enter)], vec![], vec![]],
        );
        assert!(results[0], "Enter commits right away: {results:?}");
        assert!(!results[2], "then nothing more: {results:?}");

        // Click elsewhere.
        let (results, _) = field(&context, &mut value, focus_field);
        assert_eq!(results, [false; 3]);
        let (results, _) = field(
            &context,
            &mut value,
            vec![vec![egui::Event::Text("Y".into())]],
        );
        assert_eq!(results, [false]);
        let (results, _) = field(
            &context,
            &mut value,
            vec![
                vec![egui::Event::PointerMoved(outside)],
                vec![click_event(outside, true)],
                vec![click_event(outside, false)],
                vec![],
                vec![],
            ],
        );
        assert!(
            results.contains(&true),
            "the click elsewhere commits: {results:?}"
        );
        assert_eq!(
            results.last(),
            Some(&false),
            "then nothing more: {results:?}"
        );
        assert!(value.contains('Y'));
    }

    fn paint_axis(
        context: &egui::Context,
        axis: &mut stokesforge_plot::AxisSpec,
        computed: Option<(f64, f64)>,
    ) -> (bool, Vec<Text>) {
        paint_axis_hiding(context, axis, computed, (0, 0))
    }

    fn paint_axis_hiding(
        context: &egui::Context,
        axis: &mut stokesforge_plot::AxisSpec,
        computed: Option<(f64, f64)>,
        hidden: (usize, usize),
    ) -> (bool, Vec<Text>) {
        let mut env = PickerEnv {
            project: Default::default(),
            user: Default::default(),
            requests: Vec::new(),
        };
        let mut commit = true;
        let painted = texts(&image(context, Vec::new(), |ui| {
            commit = form(ui, "trial", |form| {
                super::axis_editor(
                    form,
                    &TargetPage::keyed("trial"),
                    axis,
                    (computed, hidden),
                    None,
                    super::TextBasis::of(&PlotSpec::empty("")),
                    &mut env,
                )
            });
        }));
        (commit, painted)
    }

    /// #221, #344: under Auto, From and To show the computed bounds, in
    /// display order (an inverted axis shows the upper bound first),
    /// without writing them into the spec. Witness: outside Auto, they show the typed
    /// bounds and not the computed ones.
    #[test]
    fn under_auto_from_and_to_show_the_computed_bounds_in_display_order() {
        let context = stokesforge_ui_testkit::context();
        let mut axis = stokesforge_plot::AxisSpec::default();
        assert!(axis.auto_range);
        let (commit, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(!commit, "painting commits nothing");
        assert!(is_painted(&painted, &tr!("plot-axes-from")));
        assert!(is_painted(&painted, "4000"), "{painted:?}");
        assert!(text_exact(&painted, "7").center.x < text_exact(&painted, "4000").center.x);
        assert_eq!((axis.range_min, axis.range_max), (None, None));

        axis.inverted = true;
        let (commit, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(!commit);
        assert!(
            text_exact(&painted, "4000").center.x < text_exact(&painted, "7").center.x,
            "inverted axis: the upper bound first"
        );
        assert_eq!((axis.range_min, axis.range_max), (None, None));

        axis.inverted = false;
        axis.auto_range = false;
        axis.range_min = Some(-5.0);
        axis.range_max = Some(8.0);
        let (_, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(is_painted(&painted, "8"), "{painted:?}");
        assert!(!is_painted(&painted, "4000"), "{painted:?}");
    }

    /// #11, #542: the General tab shows the global colors (all texts, all
    /// axes) without changing anything as long as nothing is done, even when
    /// the local colors differ from those it shows (the title of one axis, the
    /// scale of another). Since #550 what the rows write is the graph-level
    /// field only. Witness: a global color written by the row reaches a local
    /// field.
    #[test]
    fn the_general_tab_draws_the_global_colors_without_changing_anything() {
        let mut spec = PlotSpec::empty("Figure").with_panels(PanelSpec::at(0, 0));
        spec.set_text_color("#336699");
        first_panel(&mut spec).left.title_color = "#aa0000".into();
        first_panel(&mut spec).left.tick_color = "#00aa00".into();
        let before = spec.clone();
        let context = stokesforge_ui_testkit::context();
        let mut env = PickerEnv {
            project: Default::default(),
            user: Default::default(),
            requests: Vec::new(),
        };
        let mut commit = true;
        let painted = texts(&image(&context, Vec::new(), |ui| {
            commit = form(ui, "trial", |form| {
                global_color_rows(form, &mut spec, &mut env)
            });
        }));
        assert!(!commit, "painting commits nothing");
        assert_eq!(spec, before, "painting writes nothing");
        for label in [
            tr!("plot-general-text-color"),
            tr!("plot-general-axes-color"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} missing");
        }
        // #550 (G4, G3): the notes count the parts with their own color, and
        // the reset button is available because some part has one.
        assert!(super::reset_parts_enabled(&spec));
        for count in [1_i64, 1] {
            let note = tr!("plot-general-own-colors-note", count = count);
            assert!(is_painted(&painted, &note), "{note:?} missing");
        }
        let painted = texts(&image(&context, Vec::new(), |ui| {
            form(ui, "trial", |form| {
                super::reset_parts_button(form, &mut spec)
            });
        }));
        assert!(is_painted(&painted, &tr!("plot-general-reset-parts")));
        let mut plain = PlotSpec::empty("Figure").with_panels(PanelSpec::at(0, 0));
        assert!(!super::reset_parts_enabled(&plain), "nothing to reset");
        plain.set_text_color("#336699");
        assert!(
            !super::reset_parts_enabled(&plain),
            "a graph color is not a part's"
        );
        // A hand-set size alone, with no own color, enables the button (#545).
        first_panel(&mut plain).left.tick_label_size = Some(9.0);
        assert!(super::reset_parts_enabled(&plain));
        first_panel(&mut plain).left.tick_label_size = None;
        assert!(!super::reset_parts_enabled(&plain));
        first_panel(&mut plain)
            .annotations
            .push(stokesforge_plot::AnnotationSpec::new("t", 0.0, 0.0));
        first_panel(&mut plain).annotations[0].color = "#aa0000".into();
        assert!(super::reset_parts_enabled(&plain));
        // What the rows write (#550): the graph-level fields only.
        spec.set_text_color("#112233");
        spec.set_axes_color("#445566");
        assert_eq!(
            (spec.text_color.as_str(), spec.axes_color.as_str()),
            ("#112233", "#445566")
        );
        assert_eq!(first_panel(&mut spec).left.title_color, "#aa0000");
        assert_eq!(first_panel(&mut spec).left.tick_color, "#00aa00");
        assert_eq!(spec.title_color, "");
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

    // -- The body alone, from literal inputs (#670) -----------------------------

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
        });
        let mut painted = Vec::new();
        for _ in 0..4 {
            painted = texts(&paint_body(&context, &mut harness, &[], hidden).1);
        }
        let at = text_exact(&painted, row).center;
        let memo = tr!("plot-math-memo-header");
        for step in 0..120 {
            let pointer = egui::pos2(at.x + 20.0 * step as f32, at.y);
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

    /// #715: the size layout is measured again when the draft moves, and when
    /// the model's revision moves under the same draft; a call that changes
    /// nothing hands back the memo. Witness: the `cached == *draft` test dropped
    /// from the memo check leaves the first layout for the second draft; the
    /// `at == revision` test dropped leaves revision 1 in the memo.
    #[test]
    fn the_size_layout_is_measured_again_when_the_draft_or_the_revision_moves() {
        use stokesforge_core::compose::FreeField;
        let context = egui::Context::default();
        let project = Project::new("Layout").unwrap();
        let graph = project.root();
        let tree = project.tree();
        let mut draft = PlotSpec::default().with_panels(PanelSpec::at(0, 0));
        draft.layer_placement = LayerPlacement::Free;
        let memo = |context: &egui::Context| {
            Slot::<LayoutMemoKey>::get(context, egui::Id::new(("graph_size_layout", graph)))
                .expect("the memo")
        };

        let first = dialog_layout(&context, graph, &draft, None, (tree, 1)).expect("a layout");
        assert_eq!(memo(&context).3, first);
        let mut wider = draft.clone();
        assert!(stokesforge_app_state::frame_sizes::set_free_field_in_draft(
            &mut wider,
            0,
            FreeField::Width,
            300.0
        ));
        let second = dialog_layout(&context, graph, &wider, None, (tree, 1)).expect("a layout");
        assert_ne!(second, first, "another draft, another layout");
        assert_eq!(memo(&context).0, wider, "the memo follows the draft");

        dialog_layout(&context, graph, &wider, None, (tree, 2)).expect("a layout");
        assert_eq!(memo(&context).1, 2, "another revision measures again");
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
            (PlotSettingsTab::Graph, tr!("plot-general-dark-note")),
            (PlotSettingsTab::Axes, tr!("plot-axes-scale-section")),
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
                outcome.range_write.is_none(),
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

    /// #170, point 1 (#344): under Auto, the bound fields show the bounds the
    /// graph published — for a logarithmic axis from 1 to 1000, the values and
    /// not their logarithms — and the Auto button, already active, is grayed
    /// out: hovering it says why. The shell half asserts what the graph
    /// publishes (`graph_window`).
    #[test]
    fn bound_fields_show_the_bounds_and_the_grayed_auto_button_says_why() {
        let context = stokesforge_ui_testkit::context();
        stokesforge_widgets::theme::install(&context);
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let bounds = PanelBounds {
            index: 0,
            bottom: Some((1.0, 1000.0)),
            ..Default::default()
        };
        let mut panel = PanelSpec::at(0, 0);
        panel.bottom.scale = stokesforge_plot::AxisScale::Log;
        assert!(panel.bottom.auto_range, "precondition: automatic scale");
        let mut env = PickerEnv {
            project: Default::default(),
            user: Default::default(),
            requests: Vec::new(),
        };
        let mut paint = |panel: &mut PanelSpec, pointer: Option<egui::Pos2>| {
            let mut axis = PlotAxis::Bottom;
            let mut spec = PlotSpec::empty("Figure")
                .with_panels(stokesforge_plot::Panels::new(vec![panel.clone()]));
            let events = pointer.map(egui::Event::PointerMoved).into_iter().collect();
            let shapes = image(&context, events, |ui| {
                axes_settings_page(
                    ui,
                    &mut spec,
                    0,
                    &mut axis,
                    Some(bounds),
                    &mut env,
                    &Pick::default(),
                );
            });
            if let Some(edited) = spec.panels.first() {
                *panel = edited.clone();
            }
            texts(&shapes)
        };
        // The form grid is measured on the first frame.
        paint(&mut panel, None);
        let painted = paint(&mut panel, None);
        assert!(
            painted.iter().any(|t| t.text == "1000"),
            "the published upper bound is displayed: {:?}",
            painted.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
        // The Auto button stays enabled (#529) and hovering says what it does.
        let reason = tr!("plot-axes-from-auto", "hint");
        assert!(
            !painted.iter().any(|t| t.text == reason),
            "witness: without hovering, no explanation"
        );
        let button = text_exact(&painted, &tr!("plot-axes-from-auto")).center;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen = paint(&mut panel, Some(button));
        }
        assert!(
            seen.iter().any(|t| t.text == reason),
            "hovering the Auto button says what it does: {:?}",
            seen.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
        assert_eq!(
            panel.bottom.range_max, None,
            "nothing is written without a gesture"
        );
    }

    /// The axis editor paints the tick rows and the direction choice (the
    /// first half of the shell's window test of the same name).
    #[test]
    fn the_full_axis_editor_paints_its_ticks_and_their_direction() {
        let context = stokesforge_ui_testkit::context();
        let mut axis = stokesforge_plot::AxisSpec::default();
        let (_, painted) = paint_axis(&context, &mut axis, None);
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-tick-direction")));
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
}
