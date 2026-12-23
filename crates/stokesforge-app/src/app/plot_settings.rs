//! Graph properties window: tabs (theme, axes, series, legend),
//! editors per family, the Typst formula reminder, the labels of the choices, and the
//! window for a column's metadata (same dialog family).
//! Entry points for `app.rs`: [`plot_settings_window`] and
//! [`column_metadata_window`].
//!
//! Moved out of `app.rs` (#119), then split by page (#124). The page
//! functions borrow only the draft they need and return the commit
//! request; the common body keeps the child Uis, their identifiers and
//! the order commit → saved colors → page/axis selection.

use eframe::egui;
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
    number_field_checked,
};
use stokesforge_widgets::theme::{table_header, FieldWidth};

use super::curve_settings::curve_settings_page;
use super::dialogs::{
    modal_dialog, modal_live_settings, DialogOutcome, InteractiveSize, SizeClass,
};
use super::theme_manager::{theme_manager, ThemeTab};
use super::theme_picker::Drawings;
use stokesforge_widgets::form::{choice, form, ChoiceOption, Form};
use stokesforge_widgets::hover_help::{help_text, hover_help};
use stokesforge_widgets::tab_strip::{tab_strip, tab_strip_left_with_reasons, TabStripSide};

/// Key, in the egui context, of "the formula help icon is hidden" (#148), kept
/// by the window: the Preferences read it (`formula_help_hidden`).
const FORMULA_HELP_HIDDEN: &str = "stokesforge_formula_help_hidden";

/// Key, in the egui context, of the same preference as the panel body paints
/// it: written at the head of [`plot_settings_contents`] from the value the
/// window hands in, read by [`formula_field`].
const FORMULA_HELP_HIDDEN_IN_BODY: &str = "stokesforge_formula_help_hidden_in_body";

/// The preference the body of the window handed in this frame.
fn formula_help_hidden_in_body(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(egui::Id::new(FORMULA_HELP_HIDDEN_IN_BODY)))
        .unwrap_or(false)
}

/// Is the formula help icon hidden, as Graph Properties last left it? The
/// Preferences hand it to the legend Template field (#148).
pub(super) fn formula_help_hidden(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(egui::Id::new(FORMULA_HELP_HIDDEN)))
        .unwrap_or(false)
}

/// The row of the Series list, as a selection of its graph (#510).
type ListSelection = (
    NodeId,
    stokesforge_app_state::object_manager::VisibilityTarget,
);

/// What the window hands back to the app each frame (#670).
#[derive(Default)]
pub(super) struct WindowOutcome {
    /// The row the Series list chose, once per change, to select on its graph (#510).
    pub(super) list_selection: Option<ListSelection>,
    /// The range written in the Axes page this frame (#583).
    pub(super) range_write: Option<RangeWrite>,
}

/// What the window reads and hands to its body (#670): the layout and the
/// axis bounds the graph last published, and the formula help preference.
struct Published<'a> {
    layout: Option<FigureLayout>,
    bounds: &'a [PanelBounds],
    formula_help_hidden: bool,
}

/// What the body hands back to the window each frame.
#[derive(Default)]
pub(super) struct BodyOutcome {
    /// The target of the row the Series list shows, while that page is drawn.
    pub(super) list_target: Option<stokesforge_app_state::object_manager::VisibilityTarget>,
    /// The layer and the field whose range was typed or asked for this frame.
    pub(super) range_write: Option<(usize, AxisSide)>,
}

/// Lets the row chosen in the Series list through once per change, so the
/// graph selects it as the Object Manager does (#510). `None` (window
/// closed) forgets it: reopening selects the row again.
fn dedup_list_selection(
    ctx: &egui::Context,
    selection: Option<ListSelection>,
) -> Option<ListSelection> {
    let last = egui::Id::new("series_list_selection_last");
    if ctx
        .data(|d| d.get_temp::<Option<ListSelection>>(last))
        .flatten()
        == selection
    {
        return None;
    }
    ctx.data_mut(|d| d.insert_temp(last, selection));
    selection
}

/// A range written in the Axes page: the graph, the layer and the field of
/// that layer whose zoom the app removes (#583).
pub(super) type RangeWrite = (NodeId, usize, AxisSide);

/// The bounds that the last draw kept for the axes of a layer, in
/// data values and in ascending order (#221). Computed by
/// `stokesforge-render` (`DrawnPanel`), never redone here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PanelBounds {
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
    ctx.data_mut(|data| data.remove_temp::<bool>(range_touched_id()))
        .unwrap_or(false)
}

/// Properties window of a graph: a floating dialog (same family
/// as `import_window`), opened by the right-click on a component of the
/// graph or by the "Graph" menu, and organized into thematic tabs
/// ([`PlotSettingsTab`]). It replaces the former fixed panel on the right of
/// the workspace, which took up room permanently as soon as a
/// graph was active.
///
/// Edits the [`stokesforge_plot::PlotSpec`] through a transient draft
/// ([`stokesforge_app_state::state::PlotEdit`]), never directly.
///
/// **History anti-inflation strategy**: each widget updates the
/// draft live (immediate visual feedback), and `commit` — a simple
/// local boolean, set to `true` by any widget that has just finished
/// an interaction — triggers [`AppState::commit_plot_edit`] only
/// once, at the end of the function. Three families of widgets, three
/// ways to finish an interaction:
/// - **text** (titles, labels): `lost_focus()`,
///   like `note_contents`/`cell_widget` — never on each keystroke;
/// - **number** (line width, marker size, axis bounds, building block
///   [`stokesforge_widgets::number_field`]): `NumberResponse::changed` — Enter, leaving the
///   field, arrow, wheel notch or choice in the list;
/// - **checkbox / dropdown menu**: a single discrete event per
///   click, committed right away.
///
/// Closing the window commits whatever still differs from the model
/// ([`AppState::close_plot_settings`]).
///
/// **A single panel, no multi-panel**: only `PlotSpec::panels[0]`
/// is editable here. Editing the first panel amounts, for now, to
/// editing *the* graph.
///
/// Returns what the app acts on: the row chosen in the Series list and the
/// range written in the Axes page (#670).
pub(super) fn plot_settings_window(
    ctx: &egui::Context,
    state: &mut AppState,
    drawings: &mut Option<Drawings>,
) -> WindowOutcome {
    let Some(settings) = state.plot_settings() else {
        dedup_list_selection(ctx, None);
        return WindowOutcome::default();
    };
    // The preference of the formula help icon, kept for the Preferences
    // (`formula_help_hidden`) and handed to the body below.
    ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::new(FORMULA_HELP_HIDDEN),
            !state.show_formula_help(),
        );
    });
    // Cloned before borrowing `state` mutably for the draft: a cloned
    // `Arc<Tree>` is a reference counter, not a copy.
    let tree = state.tree().clone();
    let Some(node) = tree.node(settings.graph) else {
        state.cancel_plot_settings();
        return WindowOutcome::default();
    };
    // The series have their own window (#179): same draft, other title,
    // other size, other identity (hence its own place on screen).
    let curves = settings.tab == PlotSettingsTab::Series;
    let (title, id, size) = if curves {
        (
            tr!("curve-window-title", name = node.name()),
            "stokesforge_curve_settings",
            // The series (#179): a list and an editor side by side.
            InteractiveSize::Class(SizeClass::Large),
        )
    } else {
        (
            tr!("plot-window-title", name = node.name()),
            "stokesforge_plot_settings",
            // The window is then freely resizable, including taller
            // than its content (see [`plot_settings_contents`]).
            InteractiveSize::Class(SizeClass::Medium),
        )
    };
    state.begin_plot_edit(settings.graph);
    // The window opens on the active layer of the graph (#398).
    state.init_plot_edit_panel(
        settings.graph,
        super::graph_window::published_active_panel(ctx, settings.graph),
    );
    // What the graph published, read here and handed to the body.
    let published_layout = super::graph_window::published_figure_layout(ctx, settings.graph);
    let bounds = super::graph_window::published_all_axis_bounds(ctx, settings.graph);
    let help_hidden = !state.show_formula_help();
    let graph = settings.graph;
    let mut body = BodyOutcome::default();
    let outcome = modal_dialog(ctx, egui::Id::new(id), &title, size, |ui| {
        body = plot_settings_contents(
            ui,
            state,
            &tree,
            settings,
            drawings,
            Published {
                layout: published_layout,
                bounds: &bounds,
                formula_help_hidden: help_hidden,
            },
        );
    });
    match outcome {
        DialogOutcome::Open => {}
        DialogOutcome::Accept => state.close_plot_settings(),
        DialogOutcome::Cancel => state.cancel_plot_settings(),
    }
    // The row of the Series list is handed back once per change.
    let list_selection = match body.list_target {
        Some(target) => dedup_list_selection(ctx, Some((graph, target))),
        None => None,
    };
    WindowOutcome {
        list_selection,
        range_write: body.range_write.map(|(layer, field)| (graph, layer, field)),
    }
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

/// The "Note" window of a column (#565, formerly the read-only metadata
/// window of issue #5): the metadata (the original header lines, then the
/// metadata of the original file; key / value rows, sections included), which
/// is never editable but can be selected and copied, then the free note, which
/// is always editable. A window with a field applied live (`LiveSettings`):
/// the note is written, as one undoable entry, when the field loses the focus.
/// The "Use as x'" button of a numeric value still writes it into the x' row
/// of the column (#164).
pub(super) fn column_metadata_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    let Some(column) = state.column_metadata_view() else {
        return;
    };
    let meta = state.column_meta(column);
    let title = if meta.long_name.is_empty() {
        tr!("workbook-metadata-title")
    } else {
        tr!(
            "workbook-metadata-title-named",
            name = meta.long_name.as_str()
        )
    };
    // The note being typed lives in the egui memory, kept here (not by the
    // body), until the field loses the focus.
    let draft_id = egui::Id::new(("stokesforge_column_note_draft", column.raw()));
    let mut draft: Option<String> = ctx.data(|data| data.get_temp::<String>(draft_id));
    let outcome = modal_live_settings(
        ctx,
        egui::Id::new("stokesforge_column_metadata"),
        &title,
        InteractiveSize::Class(SizeClass::Medium),
        |ui| column_metadata_contents(ui, state, column, &mut draft, actions),
    );
    ctx.data_mut(|data| {
        if let Some(text) = &draft {
            data.insert_temp(draft_id, text.clone());
        } else {
            data.remove_temp::<String>(draft_id);
        }
    });
    if outcome != DialogOutcome::Open {
        // A note still being typed is written when the window closes.
        if let Some(draft) = draft.take() {
            ctx.data_mut(|data| data.remove_temp::<String>(draft_id));
            actions.push(Action::SetColumnNote {
                column,
                note: draft,
            });
        }
        actions.push(Action::CloseColumnMetadata);
    }
}

/// Body of [`column_metadata_window`]: the metadata, then the note. `draft` is
/// the note being typed (`None`: the field shows the stored note); it is
/// written as an action when the field loses the focus.
fn column_metadata_contents(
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

/// Body of [`plot_settings_window`]: the tab strip, then the page of the
/// chosen tab. What the graph published (`published` layout, `bounds` of its
/// layers) and the formula help preference come in as arguments; the Series
/// list row and the written range go out in the returned [`BodyOutcome`].
fn plot_settings_contents(
    ui: &mut egui::Ui,
    state: &mut AppState,
    tree: &Tree,
    settings: PlotSettings,
    drawings: &mut Option<Drawings>,
    Published {
        layout: published,
        bounds,
        formula_help_hidden,
    }: Published<'_>,
) -> BodyOutcome {
    // The preference of the formula help icon, read by `formula_field` (the
    // fields are painted far from this function's arguments).
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::new(FORMULA_HELP_HIDDEN_IN_BODY),
            formula_help_hidden,
        );
    });
    let mut outcome = BodyOutcome::default();
    let mut chosen_tab = settings.tab;
    let mut chosen_axis = settings.axis;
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
        let ui_ctx = &ui.ctx().clone();
        tab_strip(
            ui,
            TabStripSide::Top,
            &tabs,
            settings.tab,
            |tab| {
                if tab != settings.tab {
                    stokesforge_widgets::field_state::pick_pending(ui_ctx);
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
                    &mut env,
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
            );
            // A range typed or asked for removes the zoom of that axis (#583),
            // unless a field refused its draft this pass (#498).
            if take_range_touched(ui.ctx())
                && stokesforge_widgets::field_state::pick_allowed(ui.ctx())
            {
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
        if stokesforge_widgets::field_state::pick_allowed(ui.ctx()) {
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
    ctx.data_mut(|data| data.remove_temp::<bool>(auto_asked_id()))
        .unwrap_or(false)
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
    type Memo = (
        PlotSpec,
        stokesforge_session::Revision,
        &'static str,
        FigureLayout,
    );
    if let Some((cached, at, tag, layout)) = ctx.data(|data| data.get_temp::<Memo>(id)) {
        if cached == *draft && at == revision && tag == language {
            return Some(layout);
        }
    }
    let layout = stokesforge_app_state::frame_sizes::figure_layout_in(tree, draft)?;
    ctx.data_mut(|data| {
        data.insert_temp::<Memo>(id, (draft.clone(), revision, language, layout.clone()))
    });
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
    (label, hint): (String, String),
    id: &'static str,
    size: &mut Option<f64>,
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
            let field = auto_number_field_effective(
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
            (tr!("plot-title-size"), tr!("plot-title-size", "hint")),
            "plot_title_size",
            &mut spec.title_font.size,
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
            (
                tr!("plot-layer-title-size"),
                tr!("plot-layer-title-size", "hint"),
            ),
            "plot_layer_title_size",
            &mut panel.title_font.size,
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
                        stokesforge_widgets::field_state::pick_pending(ui_ctx);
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
                        stokesforge_widgets::field_state::for_target(
                            ui,
                            (panel_index, field),
                            |ui| {
                                form(ui, "plot_axis_page", |form| {
                                    let mut commit = if side.mirror {
                                        let unit = panel.top.derived;
                                        let commit = mirror_axis_editor(
                                            form,
                                            panel.axis_mut(field),
                                            env,
                                            (field == AxisSide::Top).then_some(bottom_scale),
                                        );
                                        // The unit goes through the one rule of
                                        // the panel (#657), as in pyst.
                                        if field == AxisSide::Top && panel.top.derived != unit {
                                            let chosen =
                                                std::mem::replace(&mut panel.top.derived, unit);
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
                                        axis_editor(form, axis, computed, hidden, own, scale, env)
                                    } else {
                                        axis_editor(
                                            form,
                                            panel.axis_mut(field),
                                            computed,
                                            hidden,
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
                            },
                        )
                    })
                    .inner
            })
            .inner
        })
        .inner;
    if let Some(axis) = picked {
        if stokesforge_widgets::field_state::pick_allowed(ui_ctx) {
            *chosen_axis = axis;
            ui_ctx.request_repaint();
        }
    }
    commit
}

/// The syntax reminder for the graph texts (issues #33, #197), as a hover
/// bubble on the help icon placed to the right of the field.
///
/// These texts are composed by Typst and read as **markup** (issue
/// #32): a chemist coming from Origin does not know its syntax, and a lone `_`
/// or `$` changes the rendering without warning. The reminder names Typst and
/// gives the reference page. An icon at the end of the field rather than a
/// collapsible memo below: the link with the field is visible, and the help no longer takes
/// height in the window (see [`stokesforge_widgets::hover_help`]).
///
/// The Preferences can hide it (Display › Interface, #148): `hidden` says so.
/// Hidden, the icon disappears; if it also carried the field's own `hint`, that
/// hint stays reachable as a plain "?".
fn formula_help(ui: &mut egui::Ui, hint: &str, hidden: bool) {
    if hidden {
        if !hint.is_empty() {
            help_text(ui, hint);
        }
        return;
    }
    hover_help(ui, |ui| {
        if !hint.is_empty() {
            ui.label(hint);
        }
        ui.label(table_header(tr!("plot-math-memo-header")));
        egui::Grid::new("plot_formula_help")
            .num_columns(2)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for (source, effect) in formula_memo_rows() {
                    ui.monospace(source);
                    ui.weak(effect);
                    ui.end_row();
                }
            });
        ui.weak(tr!(
            "plot-math-footer",
            url = "typst.app/docs/reference/math"
        ));
        // The variables of the graph texts (#501), built from the one table.
        ui.add_space(stokesforge_widgets::theme::SPACE_ITEM);
        ui.label(table_header(tr!("plot-variables-memo-header")));
        egui::Grid::new("plot_variable_help")
            .num_columns(2)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for (names, gives) in stokesforge_app_state::figure_texts::variable_help_rows() {
                    ui.monospace(names);
                    ui.weak(gives);
                    ui.end_row();
                }
            });
        ui.weak(tr!("plot-variables-note"));
    });
}

/// The rows of the [`formula_help`] reminder: what is typed (Typst
/// syntax, never translated), what is obtained (translated).
fn formula_memo_rows() -> [(&'static str, String); 7] {
    [
        ("$lambda$  $Delta$", tr!("plot-math-greek")),
        ("$x_2$  $\"Ru(bpy)\"_3$", tr!("plot-math-subscript")),
        ("$x^2$  $\"cm\"^(-1)$", tr!("plot-math-superscript")),
        ("$Delta H = sum_i n_i$", tr!("plot-math-full")),
        ("$\"L mol\"^(-1)$", tr!("plot-math-upright")),
        ("*bold*  _italic_", tr!("plot-math-format")),
        ("\\$  \\_  \\*  \\#", tr!("plot-math-escape")),
    ]
}

/// A form row whose text field accepts a formula (#197),
/// committed on focus loss; `hint` is its reminder, first line of
/// the help icon for the Typst syntax ([`formula_help`]) placed at the far right (S-T6
/// : the "?" icon alone). The field takes the full width (S-L2), minus the
/// icon's room. Returns `true` if the draft must be committed — see the
/// head doc of [`plot_settings_window`].
pub(super) fn formula_field(
    form: &mut Form<'_>,
    label: &str,
    hint: &str,
    value: &mut String,
) -> bool {
    form.row(label, |ui| {
        let width = FieldWidth::Full.points(ui) - ICON_SIZE - ui.spacing().item_spacing.x;
        let response = ui.add(egui::TextEdit::singleline(value).desired_width(width));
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

/// The one validation of a custom legend template (S-T3), shared by the
/// Legend tab of Graph Properties and the Preferences (#502): a later fix
/// applies to both. The template reads variables, so it is checked with them
/// defined; an empty template is reported (the entries have no text) but is
/// allowed.
pub(crate) fn legend_template_issue(template: &str) -> Option<String> {
    if template.is_empty() {
        return Some(tr!("plot-legend-template-empty"));
    }
    stokesforge_render::variables::diagnose_text(template)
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
    commit |= label_every_row(form, axis, axis.mirror);
    // A derived top axis writes its own numbers (#657), so its notation and
    // digits are its own too (#689); the bottom's factor never applies there.
    let derived = axis.mirror
        && axis.derived.is_some()
        && bottom_scale.is_some_and(|scale| scale.allows_derived_top());
    if derived {
        commit |= label_notation_row(form, axis, true);
        commit |= label_digits_row(form, axis, true);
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
    commit |= minor_ticks_rows(form, axis, axis.mirror, tr!("disabled-mirror-off"));
    commit |= advanced_ticks_block(
        form,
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
    commit |= scale_parameter_rows(form, axis, enabled && axis.minor_ticks, reason);
    commit
}

/// The rows that belong to the scale of the axis alone (#656). A parameter of
/// one scale is **shown** only while that scale is selected, never greyed out
/// (S-G4): each scale draws its own rows in its own arm, so a scale added later
/// (an offset field, say) plugs in without touching the others. `enabled` and
/// `reason` carry the state of the Ticks block the rows sit in.
fn scale_parameter_rows(
    form: &mut Form<'_>,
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
                auto_number_field(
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
fn scale_offset_row(form: &mut Form<'_>, axis: &mut AxisSpec) -> bool {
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
        let response = number_field_checked(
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
fn reference_lines_rows(form: &mut Form<'_>, axis: &mut AxisSpec) -> bool {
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
                let response = number_field(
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
fn label_every_row(form: &mut Form<'_>, axis: &mut AxisSpec, enabled: bool) -> bool {
    form.row(tr!("plot-axes-label-every"), |ui| {
        let shown = ui.add_enabled_ui(enabled && axis.tick_labels, |ui| {
            number_field(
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
fn label_factor_rows(form: &mut Form<'_>, axis: &mut AxisSpec, scale_enabled: bool) -> bool {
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
            let response = number_field(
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
fn label_digits_row(form: &mut Form<'_>, axis: &mut AxisSpec, scale_enabled: bool) -> bool {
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
            number_field(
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
    label: String,
    id_salt: &'static str,
    value: &mut Option<f64>,
    quantity: &quantities::Quantity,
    enabled: bool,
    reason: String,
) -> bool {
    form.row(label, |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            auto_number_field(ui, id_salt, value, quantity, &tr!("common-auto")).changed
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
            tr!("plot-axes-tick-length"),
            "axis_tick_length",
            &mut axis.tick_length,
            &quantities::TICK_LENGTH,
            major,
            major_reason.clone(),
        );
        commit |= auto_value_row(
            form,
            tr!("plot-axes-minor-tick-length"),
            "axis_minor_tick_length",
            &mut axis.minor_tick_length,
            &quantities::TICK_LENGTH,
            minor,
            minor_reason,
        );
        let any = major || minor;
        let any_reason = if enabled {
            tr!("disabled-ticks-off")
        } else {
            reason
        };
        commit |= auto_value_row(
            form,
            tr!("plot-axes-tick-width"),
            "axis_tick_width",
            &mut axis.tick_width,
            &quantities::TICK_WIDTH,
            any,
            any_reason,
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
/// of [`plot_settings_window`].
fn axis_editor(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    computed: Option<(f64, f64)>,
    hidden: (usize, usize),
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
        (
            tr!("plot-axes-title-size"),
            tr!("plot-axes-title-size", "hint"),
        ),
        "plot_axis_title_size",
        &mut axis.title_font.size,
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
        commit |= scale_offset_row(form, axis);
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
                let first = number_field_checked(
                    ui,
                    "axis_min",
                    &mut shown_min,
                    bound_quantity,
                    &|value| displayed_bound_check(transform, value, partner_max, m),
                );
                ui.label(tr!("analysis-field-to"));
                let second = number_field_checked(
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
                    ui.data_mut(|data| data.insert_temp(auto_asked_id(), true));
                }
                if changed || auto_asked {
                    ui.data_mut(|data| data.insert_temp(range_touched_id(), true));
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
        (
            tr!("plot-axes-tick-label-size"),
            tr!("plot-axes-tick-label-size", "hint"),
        ),
        "plot_axis_tick_label_size",
        &mut axis.tick_label_size,
        stokesforge_plot::TextRole::Label,
        scale,
        axis.tick_labels,
    );
    commit |= label_every_row(form, axis, true);
    commit |= label_factor_rows(form, axis, scale_enabled);
    commit |= label_notation_row(form, axis, scale_enabled);
    commit |= label_digits_row(form, axis, scale_enabled);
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
    let reference_rows = form.enabled(scale_enabled, |form| reference_lines_rows(form, axis));
    if !scale_enabled {
        reference_rows
            .response
            .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    }
    commit |= reference_rows.inner;

    form.section(tr!("plot-axes-ticks-section"));
    commit |= form.checkbox(&mut axis.ticks, tr!("plot-axes-show-ticks"), None);
    commit |= tick_direction_row(form, axis, true, String::new());
    commit |= minor_ticks_rows(form, axis, true, String::new());
    commit |= advanced_ticks_block(form, axis, true, String::new(), env, None);
    commit
}

/// The fields of one curve (#510): name, plot type, bins or width, Y axis,
/// error columns, presence in the legend. Returns `true` if the draft must be
/// committed — see the head doc of [`plot_settings_window`].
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
            PlotType::Histogram => commit |= bins_row(form, series),
            PlotType::Bar => commit |= width_row(form, series, auto_bar_width),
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
            number_field(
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
            number_field(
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
                let changed = number_field(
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
fn bins_row(form: &mut Form<'_>, series: &mut stokesforge_plot::SeriesSpec) -> bool {
    form.row(tr!("plot-series-bins"), |ui| {
        let mut bins = series.histogram_bins.get();
        let changed = number_field(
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
        auto_number_field_effective(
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
    series: &mut stokesforge_plot::SeriesSpec,
    (bins, width): (bool, bool),
    auto_bar_width: f64,
    overlay: bool,
) -> bool {
    form(ui, "plot_group_editor", |form| {
        let mut commit = false;
        form.section(tr!("curve-group-curves-section"));
        if bins {
            commit |= bins_row(form, series);
        }
        if width {
            commit |= width_row(form, series, auto_bar_width);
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
/// committed — see the head doc of [`plot_settings_window`].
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
        tr!("plot-legend-frame-width"),
        "plot_legend_frame_width",
        &mut legend.frame_width,
        &quantities::LEGEND_FRAME_WIDTH,
        shown,
        tr!("disabled-legend-frame-off"),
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

/// The « Template » row of a custom legend, with its help icon and the shared
/// validation ([`legend_template_issue`]): the one field of the Legend tab and
/// of the Preferences (#502). It is the standard text field
/// ([`field_state::edit_text`]): a draft while focused, committed on leave or
/// Enter (which is consumed, S-N3), given back on Escape (S-F7). A template is
/// never refused; once the field is left, its issue is painted on it (S-T3).
/// Returns the template committed this frame.
pub(super) fn legend_template_field(
    form: &mut Form<'_>,
    id_salt: &str,
    current: &str,
    help_hidden: bool,
) -> Option<String> {
    form.row(tr!("plot-legend-template"), |ui| {
        let width = FieldWidth::Full.points(ui) - ICON_SIZE - ui.spacing().item_spacing.x;
        let edited = field_state::edit_text(ui, id_salt, width, current, |text| {
            field_state::Verdict::Valid(text.to_owned())
        });
        if !edited.response.has_focus() {
            let shown = edited.value.as_deref().unwrap_or(current);
            if let Some(error) = legend_template_issue(shown) {
                field_state::show_issue(ui, &edited.response, &FieldIssue::refused(error));
            }
        }
        formula_help(ui, &tr!("plot-legend-template", "hint"), help_hidden);
        edited.value
    })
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
    use eframe::egui;
    use stokesforge_core::{Column, ColumnMeta, MetaLine, NodeId, Project};
    use stokesforge_plot::{
        LegendPosition, LineStyle, PanelSpec, PlotSpec, PlotType, RawVariant, SeriesAxis,
        SeriesSpec, SymbolShape,
    };
    use stokesforge_render_egui::formula;
    use stokesforge_session::Session;

    use super::{
        column_metadata_window, form, format_value, formula_field, formula_help, formula_memo_rows,
        global_color_rows, legend_position_label, line_style_label, plot_settings_window,
        plot_type_label, symbol_shape_label, Drawings, TickDirection, FORMULA_HELP_HIDDEN,
    };
    use stokesforge_app_state::i18n::{self, pseudo, Language, LANGUAGE_VARIABLE};
    use stokesforge_app_state::state::{
        series_list_label, Action, AppState, PlotAxis, PlotSettingsTab,
    };
    use stokesforge_app_state::tr;
    use stokesforge_widgets::color_picker::PickerEnv;

    use stokesforge_ui_testkit::{
        click, distinct, image, key, text_exact, texts, xy_columns, Text,
    };

    // -- Tooling ----------------------------------------------------------

    /// What the window handed back since the test last took it (#670): the
    /// frames of a test run in one thread, so the sink is per test.
    #[derive(Default)]
    struct Seen {
        range_writes: Vec<super::RangeWrite>,
        list_selection: Option<super::ListSelection>,
    }

    thread_local! {
        static SEEN: std::cell::RefCell<Seen> = std::cell::RefCell::default();
    }

    /// One frame of the window; its returned outcome goes to the sink.
    fn run_window(ctx: &egui::Context, state: &mut AppState, drawings: &mut Option<Drawings>) {
        let outcome = plot_settings_window(ctx, state, drawings);
        SEEN.with(|seen| {
            let mut seen = seen.borrow_mut();
            if let Some(write) = outcome.range_write {
                if !seen.range_writes.contains(&write) {
                    seen.range_writes.push(write);
                }
            }
            if outcome.list_selection.is_some() {
                seen.list_selection = outcome.list_selection;
            }
        });
    }

    /// The ranges the window returned since the last call.
    fn take_range_writes() -> Vec<super::RangeWrite> {
        SEEN.with(|seen| std::mem::take(&mut seen.borrow_mut().range_writes))
    }

    /// The Series list row the window returned since the last call.
    fn take_list_selection() -> Option<super::ListSelection> {
        SEEN.with(|seen| seen.borrow_mut().list_selection.take())
    }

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

    /// A one-series graph (B as a function of A) in a session, with the
    /// properties window closed. `adjust` tunes the graph before the
    /// session takes it; the fields keep alive what the state depends on.
    struct Harness {
        state: AppState,
        graph: NodeId,
        _session: Session,
    }

    fn harness(adjust: impl FnOnce(&mut PlotSpec)) -> Harness {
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

    impl Harness {
        /// Opens the properties window on `tab` (and `axis`), like the
        /// right-click or the "Graph" menu.
        fn open(&mut self, tab: PlotSettingsTab, axis: Option<PlotAxis>) {
            self.state.dispatch(Action::OpenPlotSettings {
                graph: self.graph,
                tab,
                axis,
            });
            assert_eq!(self.state.plot_settings().map(|s| s.tab), Some(tab));
        }

        /// The graph as the model holds it (not the draft).
        fn model(&self) -> PlotSpec {
            self.state.plot_spec(self.graph).unwrap()
        }

        /// The window's draft.
        fn draft(&self) -> PlotSpec {
            self.state.plot_edit().unwrap().spec.clone()
        }
    }

    /// Paints the properties window three times (layout settled,
    /// dialog centered) then a fourth with `events`; returns the texts of
    /// the last frame.
    fn paint_window(
        context: &egui::Context,
        state: &mut AppState,
        events: Vec<egui::Event>,
    ) -> Vec<Text> {
        for _ in 0..3 {
            image(context, Vec::new(), |ui| {
                run_window(ui.ctx(), state, &mut None)
            });
        }
        texts(&image(context, events, |ui| {
            run_window(ui.ctx(), state, &mut None)
        }))
    }

    /// Clicks on the text `label` of the window (a single occurrence),
    /// then returns the texts of the next frame.
    fn click_label(context: &egui::Context, state: &mut AppState, label: &str) -> Vec<Text> {
        let painted = paint_window(context, state, Vec::new());
        let pos = text_exact(&painted, label).center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        paint_window(context, state, Vec::new())
    }

    /// Scrolls the axes page to the bottom (the wheel over the text
    /// `hover`, painted before the scroll); the offset is kept by egui
    /// for the next frames.
    fn scroll_down(context: &egui::Context, state: &mut AppState, hover: &str) -> Vec<Text> {
        let painted = paint_window(context, state, Vec::new());
        // The text itself when it is in view; a point of the page under the tab
        // strip when the page has grown past the window (it is painted, clipped,
        // out of the scroll area, where the wheel does nothing).
        let anchor =
            text_exact(&painted, &tr!("plot-tab-general")).center + egui::vec2(260.0, 160.0);
        let page_bottom = text_exact(&painted, &tr!("dialog-ok")).center.y - 30.0;
        // A row clipped below the window is not painted at all (the page grew,
        // #689): the wheel goes over a point of the page then.
        let pos = match painted.iter().find(|t| t.text == hover) {
            Some(at) if at.center.y < page_bottom => at.center,
            _ => anchor,
        };
        paint_window(
            context,
            state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, -1000.0),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        paint_window(context, state, Vec::new())
    }

    /// The text `wanted` painted on the same row as `row` (within a few
    /// points of height): "Auto" appears there several times.
    fn in_the_row<'a>(texts: &'a [Text], row: &str, wanted: &str) -> &'a Text {
        let y = text_exact(texts, row).center.y;
        texts
            .iter()
            .find(|t| t.text == wanted && (t.center.y - y).abs() < 4.0)
            .unwrap_or_else(|| panic!("{wanted:?} absent from row {row:?}: {texts:?}"))
    }

    // -- The Theme tab (#635) -------------------------------------------------

    /// A click on a tile shows the theme on the draft at once, with its copy
    /// in the file; Cancel gives the graph and the copy back. Witness: the
    /// click only selecting the tile leaves the draft as it was.
    #[test]
    fn a_click_on_a_theme_tile_shows_it_on_the_draft_and_cancel_gives_it_back() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Theme, None);
        let context = stokesforge_ui_testkit::context();
        let before = harness.model();
        click_label(&context, &mut harness.state, &tr!("plot-theme-dark"));
        assert_eq!(harness.draft().background, "#1e1e1e");
        assert!(harness.draft().theme.is_some(), "the draft follows Dark");
        assert!(harness
            .state
            .tree()
            .project_themes()
            .iter()
            .any(|theme| theme.name == "Dark"));
        harness.state.cancel_plot_settings();
        assert_eq!(harness.model(), before);
        assert!(harness.state.tree().project_themes().is_empty());
    }

    // -- Each tab, in each language -----------------------------------------

    /// A label specific to each tab: painted on its page, absent from the
    /// others. Chosen not to coincide with any other text of the six pages
    /// ("Axes" is both the tab and a theme color, "Line" is both
    /// a section and a plot type).
    fn own_labels() -> [(PlotSettingsTab, String); 6] {
        [
            (PlotSettingsTab::Graph, tr!("plot-general-dark-note")),
            (
                PlotSettingsTab::PlotArea,
                tr!("plot-area-gridlines-vertical"),
            ),
            (PlotSettingsTab::Axes, tr!("plot-axes-scale-section")),
            (PlotSettingsTab::Series, tr!("plot-series-line-width")),
            (PlotSettingsTab::Legend, tr!("plot-legend-show")),
            (PlotSettingsTab::Theme, tr!("themes-manage")),
        ]
    }

    /// Issue #119 (before/after screenshots): each tab draws without
    /// panicking, shows the common strip of the six tabs, **its own** content
    /// and not that of the others, and changes nothing — neither the model,
    /// nor the draft, nor the history, nor the chosen tab. In the pseudo-locale
    /// (`STOKESFORGE_LANG=en-XA`), every painted text that is not data goes
    /// through the catalog: it is framed by `[[ ]]` (a missing `]]` would
    /// mean a text truncated by the layout).
    ///
    /// The language is the process's: it is
    /// [`each_tab_draws_in_english_and_in_the_pseudo_locale`] that reruns it
    /// in a subprocess with `en` then `en-XA` (the language is a global state:
    /// changing it here would disturb the neighboring tests). It reads the line
    /// "tabs painted in …" to know that the checks ran in the right language.
    #[test]
    #[ignore = "run in a subprocess by each_tab_draws_in_english_and_in_the_pseudo_locale"]
    fn each_tab_draws_without_changing_anything_in_the_process_language() {
        let language = i18n::language();
        let mut checked = 0;
        for tab in PlotSettingsTab::ALL {
            // A Y axis title colored differently from the graph title:
            // the "Theme" tab must not merge them into a single color
            // just by being drawn.
            let mut harness = harness(|spec| {
                spec.set_text_color("#336699");
                first_panel(spec).left.title_color = "#aa0000".into();
                first_panel(spec).left.tick_color = "#00aa00".into();
            });
            let history = harness.state.undo_label();
            harness.open(tab, None);
            let original = harness.model();
            let context = stokesforge_ui_testkit::context();
            let painted = paint_window(&context, &mut harness.state, Vec::new());

            // The strip scrolls when it does not fit (#19): in English, the
            // six tabs fit; in the pseudo-locale, 30 % longer, only the
            // chosen tab is sure to be visible.
            assert!(
                is_painted(&painted, &tab.label()),
                "{tab:?}: the chosen tab is not visible in the strip"
            );
            if language == Language::English {
                for other in PlotSettingsTab::ALL {
                    assert!(
                        is_painted(&painted, &other.label()),
                        "{tab:?}: tab {other:?} missing from the strip"
                    );
                }
            }
            for (owner, label) in own_labels() {
                assert_eq!(
                    is_painted(&painted, &label),
                    owner == tab,
                    "{tab:?}: {label:?} belongs to {owner:?}"
                );
            }
            assert_eq!(harness.model(), original, "{tab:?}: the model changed");
            assert_eq!(harness.draft(), original, "{tab:?}: the draft changed");
            assert_eq!(harness.state.undo_label(), history, "{tab:?}: history");
            let settings = harness.state.plot_settings().expect("window stayed open");
            assert_eq!(settings.tab, tab);

            // Data does not go through the catalog: the series label taken
            // from its columns, numeric values, empty input fields (titles
            // not filled in).
            let tree = harness.state.tree().clone();
            let series = series_list_label(
                &tree,
                &original.panels[0].series[0],
                &original.panels[0].legend.text,
            );
            let is_data =
                |text: &str| text.is_empty() || text == series || text.parse::<f64>().is_ok();
            for item in &painted {
                if language == Language::PseudoEnglish && !is_data(&item.text) {
                    assert!(
                        item.text.starts_with(pseudo::OPEN) && item.text.ends_with(pseudo::CLOSE),
                        "{tab:?}: {:?} did not go through the catalog (or is truncated)",
                        item.text
                    );
                } else {
                    assert!(
                        !item.text.contains(pseudo::OPEN),
                        "{tab:?}: {:?} in the pseudo-locale outside en-XA",
                        item.text
                    );
                }
                checked += 1;
            }
        }
        println!("tabs painted in {}: {checked} texts", language.tag());
    }

    /// Reruns [`each_tab_draws_without_changing_anything_in_the_process_language`]
    /// in a child process per language, with `STOKESFORGE_LANG` set: English,
    /// then the pseudo-locale. The child must succeed **and** say that it
    /// painted in the requested language (witness: a child that ran nothing,
    /// or in another language, would not write it).
    #[test]
    fn each_tab_draws_in_english_and_in_the_pseudo_locale() {
        let executable = std::env::current_exe().unwrap();
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name =
            format!("{module}::each_tab_draws_without_changing_anything_in_the_process_language");
        for language in [Language::English, Language::PseudoEnglish] {
            let output = std::process::Command::new(&executable)
                .args([
                    name.as_str(),
                    "--exact",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(LANGUAGE_VARIABLE, language.tag())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "{}:\n{stdout}\n{stderr}",
                language.tag()
            );
            assert!(
                stdout.contains(&format!("tabs painted in {}: ", language.tag())),
                "{}: the child did not paint in this language:\n{stdout}",
                language.tag()
            );
        }
    }

    // -- The tab strip and the axes tab -------------------------------------

    /// #19: the properties tabs are the common strip (`tab_strip`);
    /// a click on one of them changes the page (witness: as long as one does not click,
    /// the page stays the same, frame after frame).
    #[test]
    fn a_click_on_a_properties_tab_changes_the_page() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Graph, None);
        let context = stokesforge_ui_testkit::context();
        let axes = tr!("plot-axes-scale-section");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &axes));
        assert_eq!(
            harness.state.plot_settings().unwrap().tab,
            PlotSettingsTab::Graph
        );

        let painted = click_label(&context, &mut harness.state, &PlotSettingsTab::Axes.label());
        assert_eq!(
            harness.state.plot_settings().unwrap().tab,
            PlotSettingsTab::Axes
        );
        assert!(is_painted(&painted, &axes), "the axes page is painted");
    }

    /// The "Axes" tab offers X, Y and the two mirror axes (#176); an
    /// overlaid layer has no mirror. A click on an axis chooses it, without
    /// changing anything.
    #[test]
    fn the_axes_tab_chooses_the_axis_and_offers_the_mirrors() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &PlotAxis::Bottom.label()));
        assert!(is_painted(&painted, &PlotAxis::Left.label()));
        assert!(is_painted(&painted, &PlotAxis::Right.label()));
        assert!(is_painted(&painted, &PlotAxis::Top.label()));
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Bottom
        );

        let original = harness.model();
        click_label(&context, &mut harness.state, &PlotAxis::Left.label());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Left);
        assert_eq!(harness.model(), original);

        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Right));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &PlotAxis::Right.label()));
    }

    /// S-L9 (#393): the axes are the secondary tabs, a column at the left of
    /// the page (below the Graph Properties tabs), in the order Bottom, Left,
    /// Right, Top.
    #[test]
    fn the_axis_tabs_are_a_column_at_the_left_of_the_page() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let at = |axis: PlotAxis| text_exact(&painted, &axis.label()).center;
        let (bottom, left, right, top) = (
            at(PlotAxis::Bottom),
            at(PlotAxis::Left),
            at(PlotAxis::Right),
            at(PlotAxis::Top),
        );
        assert!(left.y > bottom.y + 10.0, "stacked");
        assert!(right.y > left.y + 10.0, "stacked");
        assert!(top.y > right.y + 10.0, "stacked");
        let tabs_right = [bottom, left, right, top]
            .iter()
            .map(|c| c.x)
            .fold(0.0, f32::max);
        let graph = text_exact(&painted, &PlotSettingsTab::Graph.label()).center;
        assert!(graph.y < bottom.y, "the axes are under the main tabs");
        let scale = text_exact(&painted, &tr!("plot-axes-scale-section")).center;
        assert!(scale.x > tabs_right, "page on the right of the tabs");
    }

    /// A graph with the ordinary layer 1 and an overlaid layer 2 (#396) whose
    /// axes are `overlay`; the properties show layer `selected`.
    fn open_with_overlay(
        overlay: stokesforge_plot::OverlaySpec,
        selected: usize,
        axis: Option<PlotAxis>,
        adjust: impl FnOnce(&mut PlotSpec),
    ) -> Harness {
        let mut harness = harness(|spec| {
            let base = spec.panels.first().unwrap().clone();
            spec.panels.push(PanelSpec::overlay_on(&base, overlay));
            adjust(spec);
        });
        harness.open(PlotSettingsTab::Axes, axis);
        harness.state.plot_edit_mut().unwrap().selected_panel = selected;
        harness
    }

    /// Hovers the text `label` of the window and returns the texts painted
    /// with the bubble.
    fn hover_label(context: &egui::Context, state: &mut AppState, label: &str) -> Vec<Text> {
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let painted = paint_window(context, state, Vec::new());
        let pos = text_exact(&painted, label).center;
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)]);
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)])
    }

    /// #396: an overlaid layer shows the four tabs; Bottom and Left belong to
    /// the layer it covers, so they are greyed out, say why in their bubble,
    /// and a click on them does not leave the chosen side.
    #[test]
    fn the_tabs_of_an_overlaid_layer_are_four_and_the_covered_sides_are_greyed() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Right), |_| {});
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for axis in [
            PlotAxis::Bottom,
            PlotAxis::Left,
            PlotAxis::Right,
            PlotAxis::Top,
        ] {
            assert!(is_painted(&painted, &axis.label()), "{axis:?}");
        }
        let reason = tr!(
            "disabled-axis-side-base-x",
            layer = 1,
            tab = PlotAxis::Top.label()
        );
        assert!(!is_painted(&painted, &reason), "witness: no bubble yet");
        let hovered = hover_label(&context, &mut harness.state, &PlotAxis::Bottom.label());
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        click_label(&context, &mut harness.state, &PlotAxis::Bottom.label());
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Right,
            "a greyed tab does not select"
        );
        click_label(&context, &mut harness.state, &PlotAxis::Top.label());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #396: the Bottom tab being greyed on an overlaid layer, the page opens
    /// on the other side of the same axis, the Top tab.
    #[test]
    fn a_greyed_chosen_tab_falls_back_to_the_other_side_of_the_axis() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Left), |_| {});
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Right);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #396: the Top tab of an overlaid layer edits its X axis (the `bottom`
    /// field), never the `top` one; "Show axis" hides it and the layer keeps
    /// its own scale, hence its curves.
    #[test]
    fn the_top_tab_of_an_overlaid_layer_edits_its_x_axis() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        let context = stokesforge_ui_testkit::context();
        let before = harness.draft();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        let after = harness.draft();
        let layer = after.panels.get(1).unwrap();
        assert!(!layer.bottom.visible, "the X axis is hidden");
        assert_eq!(layer.top, before.panels.get(1).unwrap().top);
        assert_eq!(layer.overlay, Some(overlay), "its scale is kept");
        assert_eq!(harness.model(), after, "committed");
    }

    /// #396: "Own scale" is the layer's `x_top`; unticked, the scale fields and
    /// "Show axis" are greyed with the way out in their bubble.
    #[test]
    fn own_scale_unticked_greys_the_scale_fields_and_says_how_to_tick_it() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axes-own-scale"));
        let layer = harness.draft().panels.get(1).unwrap().clone();
        assert_eq!(layer.overlay.map(|o| o.x_top), Some(false));
        assert_eq!(harness.model().panels.get(1), Some(&layer), "committed");
        let reason = tr!("disabled-axis-own-scale-off");
        let hovered = hover_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        // Greyed: a click on Show axis changes nothing.
        let before = harness.draft();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert_eq!(harness.draft(), before);
    }

    /// #396: the Top of the ordinary layer is greyed while an overlaid layer
    /// draws its X axis there; hiding that axis gives the tab back.
    #[test]
    fn the_top_of_the_covered_layer_is_greyed_while_an_overlay_draws_there() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, false);
        let mut harness = open_with_overlay(overlay, 0, Some(PlotAxis::Top), |_| {});
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Bottom,
            "Top is taken: the other side of the axis"
        );
        let reason = tr!(
            "disabled-axis-side-overlay-x",
            layer = 2,
            tab = PlotAxis::Top.label()
        );
        let hovered = hover_label(&context, &mut harness.state, &PlotAxis::Top.label());
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        // The overlay hides its axis: the Top tab is selectable again.
        harness
            .state
            .plot_edit_mut()
            .unwrap()
            .spec
            .panels
            .get_mut(1)
            .unwrap()
            .bottom
            .visible = false;
        click_label(&context, &mut harness.state, &PlotAxis::Top.label());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #665: an active axis lists its reference lines; a mirror axis has no
    /// list. Witness: the section drawn by `mirror_axis_editor`, or missing
    /// from `axis_editor`.
    #[test]
    fn reference_lines_are_on_the_active_axes_and_never_on_a_mirror() {
        let section = tr!("plot-axes-reference-section");
        let add = tr!("plot-axes-reference-add");
        for (axis, listed) in [
            (PlotAxis::Bottom, true),
            (PlotAxis::Left, true),
            (PlotAxis::Top, false),
            (PlotAxis::Right, false),
        ] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(axis));
            let context = stokesforge_ui_testkit::context();
            let painted = scroll_down(
                &context,
                &mut harness.state,
                &if listed {
                    tr!("plot-axes-show-gridlines")
                } else {
                    tr!("plot-axes-show-ticks")
                },
            );
            assert_eq!(is_painted(&painted, &section), listed, "{axis:?}");
            assert_eq!(is_painted(&painted, &add), listed, "{axis:?}: Add Line");
        }
    }

    /// #665: "Add Line" appends a line at 0 and commits it; Remove takes it
    /// out; both are undoable. Witness: the added value not 0.
    #[test]
    fn add_line_appends_zero_and_remove_takes_it_out() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        let context = stokesforge_ui_testkit::context();
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-add"),
        );
        let lines = |spec: &PlotSpec| {
            spec.panels
                .first()
                .unwrap()
                .left
                .reference_lines
                .iter()
                .map(|line| line.value)
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&harness.draft()), vec![0.0]);
        assert_eq!(lines(&harness.model()), vec![0.0], "committed");
        assert!(harness
            .model()
            .panels
            .first()
            .unwrap()
            .bottom
            .reference_lines
            .is_empty());
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-remove"),
        );
        assert!(lines(&harness.draft()).is_empty());
        assert!(lines(&harness.model()).is_empty());
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-add"),
        );
        harness.state.close_plot_settings();
        assert_eq!(lines(&harness.model()), vec![0.0]);
        harness.state.dispatch(Action::Undo);
        assert!(lines(&harness.model()).is_empty(), "Ctrl+Z restores");
    }

    /// #665: a value the scale cannot place stays in the list, greyed, with
    /// the reason on hover; a value it holds is not. Witness: the greying
    /// dropped, or the row removed with the scale.
    #[test]
    fn a_line_off_the_scale_stays_listed_greyed_with_its_reason() {
        let mut harness = harness(|spec| {
            let bottom = &mut first_panel(spec).bottom;
            bottom.scale = stokesforge_plot::AxisScale::Log;
            bottom.auto_range = false;
            bottom.range_min = Some(1.0);
            bottom.range_max = Some(1000.0);
            bottom.reference_lines = vec![
                stokesforge_plot::ReferenceLine::new(10.0),
                stokesforge_plot::ReferenceLine::new(0.0),
            ];
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let on = text_exact(&painted, &tr!("plot-axes-reference-line", number = 1));
        let off = text_exact(&painted, &tr!("plot-axes-reference-line", number = 2));
        assert_ne!(on.color, off.color, "the off-scale row is greyed");
        let reason = tr!("disabled-reference-line-off-scale");
        let hovered = hover_label(&context, &mut harness.state, "0");
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        let hovered = hover_label(&context, &mut harness.state, "10");
        assert!(!is_painted(&hovered, &reason), "10 is on the scale");
        assert_eq!(
            harness
                .draft()
                .panels
                .first()
                .unwrap()
                .bottom
                .reference_lines
                .len(),
            2,
            "still listed"
        );
    }

    /// S-L9 (#393): the axis strip stays fixed, only the page scrolls.
    #[test]
    fn the_axis_strip_does_not_scroll_with_the_page() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let before = paint_window(&context, &mut harness.state, Vec::new());
        let tab = text_exact(&before, &PlotAxis::Bottom.label()).center;
        let first_row = tr!("plot-axes-scale-section");
        assert!(is_painted(&before, &first_row));
        let after = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        assert_eq!(text_exact(&after, &PlotAxis::Bottom.label()).center, tab);
        assert!(!is_painted(&after, &first_row), "the page moved");
    }

    /// The axes page fills the height of the window: its scroll area is not
    /// squeezed to one row by the row that holds the strip.
    #[test]
    fn the_axes_page_fills_the_height_of_the_window() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let scale = text_exact(&painted, &tr!("plot-axes-scale-section"))
            .center
            .y;
        let row = text_exact(&painted, &tr!("plot-axes-label-notation"))
            .center
            .y;
        assert!(row > scale + 80.0, "several rows are laid out");
    }

    /// #545: every text size of a graph is set in Graph Properties, in the tab
    /// where its text is: the graph title size on General, the layer title size
    /// on Plot Area, the axis title and tick label sizes on each Axes side
    /// (none for a mirror, which follows the opposite axis). Each reads
    /// « Auto (N) » with the size drawn, scale included. Witness: a row
    /// missing from its tab, or the hint ignoring the scale.
    #[test]
    fn every_text_size_has_its_row_in_its_tab_and_auto_shows_the_drawn_size() {
        let mut harness = harness(|spec| spec.text_scale = Some(1.5));
        let context = stokesforge_ui_testkit::context();
        let rows = [
            (
                PlotSettingsTab::Graph,
                None,
                tr!("plot-title-size"),
                "36 (auto)",
            ),
            (
                PlotSettingsTab::PlotArea,
                None,
                tr!("plot-layer-title-size"),
                "24 (auto)",
            ),
            (
                PlotSettingsTab::Axes,
                Some(PlotAxis::Left),
                tr!("plot-axes-title-size"),
                "24 (auto)",
            ),
            (
                PlotSettingsTab::Axes,
                Some(PlotAxis::Left),
                tr!("plot-axes-tick-label-size"),
                "21 (auto)",
            ),
            (
                PlotSettingsTab::Legend,
                None,
                tr!("plot-text-size"),
                "21 (auto)",
            ),
        ];
        for (tab, axis, label, hint) in rows {
            harness.open(tab, axis);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, &label), "{tab:?}: row {label:?}");
            let field = in_the_row(&painted, &label, hint);
            assert!(!field.text.is_empty());
        }
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("plot-axes-tick-label-size")));
    }

    /// #545: a size typed in a field is drawn at exactly that size, even under
    /// a 150 % scale, and the field then shows what was typed.
    #[test]
    fn a_typed_axis_title_size_is_kept_under_a_scale_and_shown_as_typed() {
        let mut harness = harness(|spec| spec.text_scale = Some(1.5));
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        let context = stokesforge_ui_testkit::context();
        type_into(&context, &mut harness, "24 (auto)", "10");
        let model = harness.model();
        let axis = &model.panels[0].left;
        assert_eq!(axis.title_font.size, Some(10.0));
        // Drawn at 10, not 15.
        assert_eq!(
            axis.title_font
                .resolved_size(model.graph_text(), stokesforge_render_egui::AXIS_DESC_SIZE),
            10.0
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let label = tr!("plot-axes-title-size");
        let field = in_the_row(&painted, &label, "10");
        assert_eq!(field.text, "10");
        assert!(!is_painted(&painted, "24 (auto)"));
        assert!(!is_painted(&painted, "15"));
    }

    /// #176: the tab of a mirror axis offers neither title nor color, only
    /// to show it and to keep or not the tick labels.
    #[test]
    fn the_tab_of_a_mirror_axis_offers_only_display() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-show-mirror")));
        assert!(is_painted(&painted, &tr!("plot-axes-show-tick-labels")));
        assert!(!is_painted(&painted, &tr!("plot-axes-title")));
        assert!(!is_painted(&painted, &tr!("plot-axes-color")));

        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-title")));
        assert!(!is_painted(&painted, &tr!("plot-axes-show-mirror")));
    }

    /// #689: a derived top axis offers Notation and Significant digits (its
    /// numbers are its own); a plain top mirror, which repeats the bottom,
    /// does not. Witness: the rows drawn for every top mirror, or left out of
    /// `mirror_axis_editor`.
    #[test]
    fn a_derived_top_axis_offers_its_own_notation_and_digits() {
        let context = stokesforge_ui_testkit::context();
        let rows = |derived: Option<stokesforge_plot::AxisDerivation>| {
            let mut harness = harness(|spec| {
                let top = &mut first_panel(spec).top;
                top.mirror = true;
                top.derived = derived;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            (
                is_painted(&painted, &tr!("plot-axes-label-notation")),
                is_painted(&painted, &tr!("plot-axes-label-digits")),
            )
        };
        assert_eq!(
            rows(Some(stokesforge_plot::AxisDerivation::NmToWavenumber)),
            (true, true)
        );
        assert_eq!(rows(None), (false, false));
    }

    /// #657: the Unit list and the title of the derived top axis sit in the
    /// Advanced block of the Top tab of an ordinary layer (closed by default),
    /// the list commits the preset, and an overlaid layer's own Top tab has
    /// neither. Witness: the rows drawn for every axis, or left out of
    /// `mirror_axis_editor`.
    #[test]
    fn the_top_axis_of_an_ordinary_layer_offers_a_derived_unit() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| first_panel(spec).top.mirror = true);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(!is_painted(&painted, &tr!("plot-axes-top-unit")), "closed");
        let pos = text_exact(&painted, &tr!("common-advanced")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(is_painted(&painted, &tr!("plot-axes-top-unit")));
        assert!(is_painted(&painted, &tr!("plot-axes-top-title")));
        // The list opens on its current entry, then the preset is picked.
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-same"),
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-nm-to-wavenumber"),
        );
        assert_eq!(
            harness.model().panels[0].top.derived,
            Some(stokesforge_plot::AxisDerivation::NmToWavenumber)
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-nm-to-wavenumber"),
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-same"),
        );
        assert_eq!(harness.model().panels[0].top.derived, None);

        // An overlaid layer's own Top tab: an axis of its own, no derived unit.
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-scale"));
        assert!(!is_painted(&painted, &tr!("plot-axes-top-unit")));
        assert!(!is_painted(&painted, &tr!("plot-axes-top-title")));
    }

    /// #657: the top axis title is greyed while no unit is chosen (it is only
    /// drawn with one), and editable once a unit is set. Witness: the field
    /// enabled whatever the unit.
    #[test]
    fn the_top_axis_title_is_greyed_until_a_unit_is_chosen() {
        let run = |derived: Option<stokesforge_plot::AxisDerivation>| {
            let context = stokesforge_ui_testkit::context();
            let mut harness = harness(move |spec| {
                let top = &mut first_panel(spec).top;
                top.mirror = true;
                top.label = "WN".into();
                top.derived = derived;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
            let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
            let pos = text_exact(&painted, &tr!("common-advanced")).center;
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
            type_into(&context, &mut harness, "WN", "X");
            harness.model().panels[0].top.label.clone()
        };
        assert_eq!(run(None), "WN", "greyed: nothing typed");
        assert_eq!(run(Some(stokesforge_plot::AxisDerivation::NmToEv)), "WXN");
    }

    /// #344: the page of an axis no longer has "Reverse axis" or "Auto range"
    /// (the direction is read from the From / To order, the Auto button gives back to the data),
    /// nor "Closed Frame"; it has a "Ticks" section whose
    /// "Advanced" block is closed, then opened on click (and closed again).
    #[test]
    fn an_axis_page_has_its_ticks_and_a_folded_advanced_block() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-from")));
        assert!(is_painted(&painted, &tr!("plot-axes-from-auto")));
        for removed in ["Reverse axis", "Auto range", "Closed Frame"] {
            assert!(
                !is_painted(&painted, removed),
                "{removed:?} no longer exists"
            );
        }
        let painted = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        assert!(is_painted(&painted, &tr!("plot-axes-ticks-section")));
        assert!(is_painted(&painted, &tr!("plot-axes-show-minor-ticks")));
        assert!(is_painted(&painted, &tr!("common-advanced")));
        let advanced_labels = [
            tr!("plot-axes-tick-length"),
            tr!("plot-axes-minor-tick-length"),
            tr!("plot-axes-tick-width"),
            tr!("plot-axes-tick-mark-color"),
        ];
        for label in &advanced_labels {
            assert!(!is_painted(&painted, label), "{label:?}: closed by default");
        }
        let click_advanced = |harness: &mut Harness| {
            let pos = text_exact(
                &scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks")),
                &tr!("common-advanced"),
            )
            .center;
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"))
        };
        let painted = click_advanced(&mut harness);
        for label in &advanced_labels {
            assert!(is_painted(&painted, label), "{label:?}: opened on click");
        }
        assert_eq!(harness.model(), harness.draft(), "opening changes nothing");
        let painted = click_advanced(&mut harness);
        assert!(
            !is_painted(&painted, &advanced_labels[0]),
            "second click: closed again"
        );
    }

    /// #344: the "Advanced" block opens exactly once on a click on the
    /// arrow or in the space between the arrow and the title (a single
    /// clickable area: an arrow that toggled by itself, in addition to the title,
    /// would open it then close it in the same pass).
    #[test]
    fn a_click_on_the_advanced_block_arrow_opens_it_once() {
        for offset in [10.0, 2.0] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            let context = stokesforge_ui_testkit::context();
            let title = text_exact(
                &scroll_down(
                    &context,
                    &mut harness.state,
                    &tr!("plot-axes-show-gridlines"),
                ),
                &tr!("common-advanced"),
            )
            .center;
            let width = context.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        tr!("common-advanced"),
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            });
            // Left of the title's edge: the arrow, then the space that separates them.
            let point = egui::pos2(title.x - width / 2.0 - offset, title.y);
            click(&context, point, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            let painted = scroll_down(
                &context,
                &mut harness.state,
                &tr!("plot-axes-show-gridlines"),
            );
            assert!(
                is_painted(&painted, &tr!("plot-axes-tick-length")),
                "opened at {offset} px from the title"
            );
        }
    }

    /// Publishes the bounds that the draw would have kept for the bottom axis.
    fn publish_bottom_bounds(context: &egui::Context, harness: &Harness, bounds: (f64, f64)) {
        super::super::graph_window::set_published_axis_bounds(
            context,
            harness.graph,
            vec![super::PanelBounds {
                index: 0,
                bottom: Some(bounds),
                ..Default::default()
            }],
        );
    }

    /// Types `typed` into the numeric field that displays `value`, commits on
    /// Enter.
    fn type_into(context: &egui::Context, harness: &mut Harness, value: &str, typed: &str) {
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// How a typed field is left without Enter.
    #[derive(Clone, Copy, Debug)]
    enum Leave {
        Tab,
        EmptyArea,
    }

    /// Types `typed` into the numeric field that displays `value`, then leaves
    /// it as `leave` says (#655), and lets two more frames pass. With
    /// `redo`, the frame that leaves is drawn twice (egui's `request_discard`:
    /// a form whose labels column changes width, the first focus walk of a
    /// dialog), as the real window often does.
    fn type_and_leave(
        context: &egui::Context,
        harness: &mut Harness,
        value: &str,
        typed: &str,
        leave: Leave,
        redo: bool,
    ) {
        let draw = |ui: &mut egui::Ui, state: &mut AppState| {
            run_window(ui.ctx(), state, &mut None);
            if redo && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("test: a second pass");
            }
        };
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        match leave {
            Leave::Tab => {
                image(context, vec![key(egui::Key::Tab)], |ui| {
                    draw(ui, &mut harness.state)
                });
            }
            Leave::EmptyArea => {
                let painted = paint_window(context, &mut harness.state, Vec::new());
                // Under the From row, in the labels column: holds no field.
                let at =
                    text_exact(&painted, &tr!("plot-axes-from")).center + egui::vec2(-20.0, 60.0);
                click(context, at, egui::PointerButton::Primary, |ui| {
                    draw(ui, &mut harness.state)
                });
            }
        }
        one_frame(context, &mut harness.state, Vec::new());
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// #426: the plot area rows moved into the Advanced block of
    /// General (closed by default): opens it with a click on its title.
    fn open_advanced(context: &egui::Context, harness: &mut Harness) {
        scroll_page(context, harness, -1000.0);
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let pos = text_exact(&painted, &tr!("common-advanced")).center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        scroll_page(context, harness, -1000.0);
    }

    /// Scrolls the General page back to its top (the Size section).
    fn scroll_to_top(context: &egui::Context, harness: &mut Harness) {
        scroll_page(context, harness, 1000.0);
    }

    /// The wheel over the page of General (below its tab strip: the bottom
    /// row of the window holds OK and Cancel).
    fn scroll_page(context: &egui::Context, harness: &mut Harness, delta: f32) {
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let pos = text_exact(&painted, &tr!("plot-tab-general")).center + egui::vec2(0.0, 80.0);
        paint_window(
            context,
            &mut harness.state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, delta),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }

    /// #426: General › Size shows the Figure size first, then the Layer
    /// placement; the plot area rows are absent until the Advanced block opens,
    /// and "When axes are added" sits below them. Witness: the rows back in Size.
    #[test]
    fn the_figure_size_comes_first_and_the_plot_area_waits_in_advanced() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Graph, None);
        // The General page is longer than the window since #545 (Font and Text
        // scale): scroll to the bottom, where the Size section is.
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-size"));
        let width = tr!("plot-size-width", unit = "cm");
        let height = tr!("plot-size-height", unit = "cm");
        assert!(
            !is_painted(&painted, &width),
            "plot area width before Advanced"
        );
        assert!(
            !is_painted(&painted, &height),
            "plot area height before Advanced"
        );
        assert!(!is_painted(&painted, &tr!("plot-figure-size")));
        let y = |painted: &[Text], label: String| text_exact(painted, &label).center.y;
        let (section, total) = (
            y(&painted, tr!("plot-size")),
            y(&painted, tr!("plot-size-total", unit = "cm")),
        );
        let placement = y(&painted, tr!("plot-size-placement"));
        let advanced = y(&painted, tr!("common-advanced"));
        assert!(
            section < total && total < placement && placement < advanced,
            "order: {section} {total} {placement} {advanced}"
        );
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let (width_y, height_y, when_y) = (
            y(&painted, width),
            y(&painted, height),
            y(&painted, tr!("plot-figure-size")),
        );
        assert!(
            width_y < height_y && height_y < when_y,
            "Advanced order: {width_y} {height_y} {when_y}"
        );
    }

    /// #394: General › Size shows the plot area width, its height and the size
    /// of the graph in the unit of the Preferences (centimetres: a 392 x 284 pt
    /// plot area is 13.83 x 10.02, the 480 x 360 pt graph it makes with its two
    /// axes 16.93 x 12.7), and typing a width stores points and leaves the height alone, in
    /// the one step of the window.
    #[test]
    fn the_size_fields_show_the_unit_and_store_points() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Graph, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size"),
            tr!("plot-size-total", unit = "cm"),
            "16.93".to_owned(),
            "12.7".to_owned(),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        // #426: the plot area fields live in Advanced.
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-width", unit = "cm"),
            tr!("plot-size-height", unit = "cm"),
            "13.8289".to_owned(),
            "10.0189".to_owned(),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        let history = harness.state.undo_label();

        type_into(&context, &mut harness, "13.8289", "10");
        let model = harness.model();
        assert!(
            (model.frame_widths[0] - 283.464_566_9).abs() < 1e-6,
            "{model:?}"
        );
        assert_eq!(model.frame_heights, [284.0]);
        // The window is one history entry, closed with it.
        harness.state.close_plot_settings();
        assert_ne!(harness.state.undo_label(), history, "an undoable entry");
    }

    /// #394: editing one size of a graph from an old file (no stored frame)
    /// first gives it the frames it is drawn with, so the other axis keeps its
    /// size.
    #[test]
    fn editing_a_size_of_a_legacy_graph_keeps_the_other_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Graph, None);
        assert!(harness.model().frame_widths.is_empty());
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "10.0189", "5");
        let model = harness.model();
        assert_eq!(model.frame_widths, [392.0], "drawn width stored as it was");
        assert!(
            (model.frame_heights[0] - 141.732_283).abs() < 1e-5,
            "{model:?}"
        );
    }

    // -- The font list (#554) ------------------------------------------------

    /// The first font shipped with the application: always listed, first of
    /// its group, whatever the machine.
    fn first_embedded_font() -> String {
        stokesforge_render_egui::available_families()
            .iter()
            .find(|family| family.embedded)
            .map(|family| family.name.clone())
            .expect("an embedded font")
    }

    type FontReader = fn(&PlotSpec) -> String;

    /// The two Properties pages that carry a font list, each with the way to
    /// read the font from the draft.
    fn font_pages() -> [(PlotSettingsTab, FontReader); 2] {
        [
            (PlotSettingsTab::Graph, |spec| spec.text_font.clone()),
            (PlotSettingsTab::Legend, |spec| {
                spec.panels[0].legend.font.family.clone()
            }),
        ]
    }

    /// #554: typing a name and Enter picks it; neither the Enter nor the
    /// Escape of the list closes Graph Properties, in General and in Legend.
    /// Witness: an Enter or an Escape left unconsumed closes the window.
    #[test]
    fn the_font_list_keeps_graph_properties_open_on_enter_and_escape() {
        let wanted = first_embedded_font();
        for (tab, read) in font_pages() {
            let mut harness = harness(|_| {});
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            let default = tr!("format-font-default");
            focus_field(&context, &mut harness.state, &default);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            // Escape: the list closes, the old name is back, the window stays.
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
            one_frame(&context, &mut harness.state, Vec::new());
            assert!(harness.state.plot_settings().is_some(), "{tab:?}: Esc");
            assert_eq!(read(&harness.draft()), "", "{tab:?}: nothing picked");
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, &default), "{tab:?}: old name back");

            // Enter picks the first match; the window stays open.
            focus_field(&context, &mut harness.state, &default);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            one_frame(&context, &mut harness.state, Vec::new());
            assert!(harness.state.plot_settings().is_some(), "{tab:?}: Enter");
            assert_eq!(read(&harness.draft()), wanted, "{tab:?}: picked");
        }
    }

    /// #554: a font pick is one history entry, in General and in Legend
    /// (the window is one entry, closed with it).
    #[test]
    fn a_font_pick_is_one_history_entry() {
        let wanted = first_embedded_font();
        for (tab, read) in font_pages() {
            let mut harness = harness(|_| {});
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            focus_field(&context, &mut harness.state, &tr!("format-font-default"));
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            one_frame(&context, &mut harness.state, Vec::new());
            harness.state.close_plot_settings();
            assert_eq!(read(&harness.model()), wanted, "{tab:?}");
            harness.state.dispatch(Action::Undo);
            assert_eq!(read(&harness.model()), "", "{tab:?}: one Undo");
            assert!(harness.state.undo_label().is_none(), "{tab:?}: one entry");
        }
    }

    // -- Graph size: the total width and height (#407) ---------------------

    /// The size of the image of `spec` as the Graph size fields read it.
    fn image_size(spec: &PlotSpec) -> (f64, f64) {
        let size = stokesforge_app_state::frame_sizes::figure_layout(spec)
            .expect("layout")
            .size;
        (f64::from(size.0), f64::from(size.1))
    }

    /// What a Graph size field shows for `points`, in centimetres.
    fn total_text(points: f64) -> String {
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        format_value(
            super::round_to_unit(unit.from_points(points), unit),
            unit.decimals(),
        )
    }

    /// A graph with one 392 x 284 pt plot area: a 480 x 360 pt image.
    fn sized_harness() -> Harness {
        harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        })
    }

    /// The smallest width the axes allow, from the fit itself.
    fn minimum_width(spec: &PlotSpec) -> f64 {
        let mut probe = spec.clone();
        stokesforge_app_state::frame_sizes::set_total_in_draft(
            stokesforge_core::Project::new("t").unwrap().tree(),
            &mut probe,
            super::SizeAxis::Width,
            1.0,
            None,
        )
        .expect("a fit")
        .range
        .0
    }

    /// Clicks the lock beside the Graph size fields (the icon on their row).
    fn click_lock(context: &egui::Context, harness: &mut Harness) {
        egui_extras::install_image_loaders(context);
        let width = total_text(480.0);
        for _ in 0..8 {
            paint_window(context, &mut harness.state, Vec::new());
        }
        let row = text_exact(
            &paint_window(context, &mut harness.state, Vec::new()),
            &width,
        )
        .center
        .y;
        let output = image(context, Vec::new(), |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let lock = super::super::window_chrome::tests::find_icon_centers(&output)
            .into_iter()
            .rfind(|center| (center.y - row).abs() < 8.0)
            .expect("the lock icon on the Graph size row");
        // The test window is narrow: the icon is half clipped, press its visible part.
        let lock = egui::pos2(lock.x - 4.0, lock.y);
        click(context, lock, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        paint_window(context, &mut harness.state, Vec::new());
    }

    /// #407: a width typed in Graph size resizes the plot areas in the same
    /// draft (the frame field follows) and is one step of undo. Witness: two
    /// commits per typed value (a second Ctrl+Z needed), or a frame field that
    /// keeps its old value.
    #[test]
    fn typing_a_graph_width_resizes_the_plot_areas_in_one_undo_step() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Graph, None);
        let original = harness.model();
        type_into(&context, &mut harness, &total_text(480.0), "20");
        let model = harness.model();
        let (width, height) = image_size(&model);
        assert!((width - 566.929).abs() <= 1.0, "20 cm, got {width}");
        assert_eq!(height, 360.0, "the height is not linked");
        assert!(model.frame_widths[0] > 392.0);
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &cm(model.frame_widths[0])),
            "the plot area field follows"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #545: « Reset Parts to Graph Settings » puts a hand-set tick label size,
    /// axis title size, legend font and free text size back to Auto, keeps the
    /// graph Font, Text scale and the series colours, and is one undo step.
    /// Witness: a field the reset forgets, a graph setting it clears, a button
    /// greyed when only a size is set, or a second Ctrl+Z needed.
    #[test]
    fn the_reset_button_puts_sizes_and_fonts_back_to_auto_in_one_undo_step() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.text_font = "Fira Sans".into();
            spec.text_scale = Some(1.5);
            let panel = first_panel(spec);
            panel.left.title_font.size = Some(22.0);
            panel.bottom.tick_label_size = Some(9.0);
            panel.legend.font.family = "Libertinus Serif".into();
            panel
                .annotations
                .push(stokesforge_plot::AnnotationSpec::new("t", 0.0, 0.0));
            panel.annotations[0].size = 40.0;
            panel.annotations[0].follows_graph_size = false;
        });
        let original = harness.model();
        assert_eq!(original.parts_with_own_text_color(), 0, "sizes only");
        harness.open(PlotSettingsTab::Graph, None);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-general-reset-parts"),
        );
        harness.state.close_plot_settings();
        let model = harness.model();
        let panel = &model.panels.as_slice()[0];
        assert_eq!(panel.left.title_font.size, None);
        assert_eq!(panel.bottom.tick_label_size, None);
        assert_eq!(panel.legend.font.family, "");
        assert!(panel.annotations[0].follows_graph_size);
        assert_eq!(model.text_font, "Fira Sans");
        assert_eq!(model.text_scale, Some(1.5));
        assert_eq!(
            panel.series[0].line.color,
            original.panels.as_slice()[0].series[0].line.color
        );
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #407: a width below what the axes need is brought back to that minimum
    /// and the field says why; the minimum, shown rounded up, typed back is
    /// accepted without a bubble. Witness: the plain `field-clamped-min`
    /// bubble, or a minimum rounded down (orange on its own value).
    #[test]
    fn a_graph_width_below_the_minimum_is_raised_with_its_reason() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Graph, None);
        let minimum = minimum_width(&harness.model());
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        let shown_minimum = format_value(super::round_up_in_unit(minimum, unit), unit.decimals());
        let reason = tr!(
            "plot-size-total-raised",
            minimum = shown_minimum.clone(),
            unit = "cm"
        );
        type_into(&context, &mut harness, &total_text(480.0), "0.5");
        let raised = image_size(&harness.model()).0;
        assert!((raised - minimum).abs() <= 1.5, "{raised} vs {minimum}");
        // The field reads the minimum the bubble names, not the nearer rounding.
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &shown_minimum),
            "field shows {shown_minimum}: {painted:?}"
        );
        let hovered = hover_label(&context, &mut harness.state, &shown_minimum);
        assert!(
            is_painted(&hovered, &reason),
            "{reason:?} not in {hovered:?}"
        );

        // The minimum as displayed, typed from a wider graph: no bubble.
        let mut again = sized_harness();
        again.open(PlotSettingsTab::Graph, None);
        type_into(&context, &mut again, &total_text(480.0), &shown_minimum);
        let hovered = hover_label(&context, &mut again.state, &shown_minimum);
        assert!(!is_painted(&hovered, &reason), "typed back: no bubble");
    }

    /// #407: a size typed and reached reads back as typed (the field shows the
    /// extent frames and bands add up to, not the whole-point size), with the
    /// lock open or closed and in a free graph. Witness: showing the rounded
    /// `size` (10 cm reads 9.98).
    #[test]
    fn a_total_typed_and_reached_reads_back_as_typed() {
        let context = stokesforge_ui_testkit::context();
        for locked in [false, true] {
            let mut harness = sized_harness();
            harness.open(PlotSettingsTab::Graph, None);
            if locked {
                click_lock(&context, &mut harness);
            }
            type_into(&context, &mut harness, &total_text(480.0), "10");
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, "10"), "locked={locked}: {painted:?}");
        }
        let mut free = harness(|spec| two_layers(spec, true));
        free.open(PlotSettingsTab::Graph, None);
        let (width, _) = image_size(&free.model());
        type_into(&context, &mut free, &total_text(width), "25");
        let painted = paint_window(&context, &mut free.state, Vec::new());
        assert!(is_painted(&painted, "25"), "free: {painted:?}");
        free.state.close_plot_settings();
    }

    /// #407, #426: the lock is session state of the graph, not of the window:
    /// closing it changes no spec, it survives closing and reopening the
    /// window (the strip of the Page Layout Mode shares it) and a second click
    /// opens it. Witness: the lock stored in the spec or kept in the draft.
    #[test]
    fn the_lock_changes_no_spec_and_belongs_to_the_graph() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        let graph = harness.graph;
        harness.open(PlotSettingsTab::Graph, None);
        let original = harness.model();
        assert!(harness.state.size_lock(graph).is_none());
        click_lock(&context, &mut harness);
        let lock = harness.state.size_lock(graph);
        assert!(
            lock.is_some_and(|lock| (lock.ratio - 0.75).abs() < 1e-9),
            "{lock:?}"
        );
        assert_eq!(harness.draft(), original);
        assert_eq!(harness.model(), original);
        harness.state.close_plot_settings();
        harness.open(PlotSettingsTab::Graph, None);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.size_lock(graph), lock, "the graph keeps it");
        click_lock(&context, &mut harness);
        assert!(harness.state.size_lock(graph).is_none(), "open again");
        assert_eq!(harness.model(), original);
    }

    /// #407: with the lock closed, a width typed gives the height the ratio the
    /// image had when the lock was closed. Witness: the ratio ignored (the
    /// height stays 360).
    #[test]
    fn with_the_lock_closed_the_height_follows_the_width() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Graph, None);
        click_lock(&context, &mut harness);
        type_into(&context, &mut harness, &total_text(480.0), "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!((height - width * 0.75).abs() <= 1.0, "{width} x {height}");
    }

    /// #407: a frame field changed while the lock is closed takes the ratio
    /// again from the image. Witness: the ratio not re-captured (the height
    /// follows the old 0.75).
    #[test]
    fn a_frame_field_changed_under_the_lock_takes_the_ratio_again() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Graph, None);
        click_lock(&context, &mut harness);
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "10.0189", "5");
        scroll_to_top(&context, &mut harness);
        let (w0, h0) = image_size(&harness.model());
        let ratio = h0 / w0;
        assert!(
            (ratio - 0.75).abs() > 0.1,
            "the frame field changed the image"
        );
        type_into(&context, &mut harness, &total_text(w0), "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!(
            (height - width * ratio).abs() <= 1.5,
            "{width} x {height}, new ratio {ratio}"
        );
    }

    /// #407: a raise under the lock does not move the ratio: the next value
    /// typed keeps the captured one. Witness: the ratio taken at each typing
    /// (the height follows the raised image's ratio).
    #[test]
    fn a_raise_under_the_lock_does_not_make_the_ratio_drift() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Graph, None);
        click_lock(&context, &mut harness);
        type_into(&context, &mut harness, &total_text(480.0), "0.5");
        let (w1, h1) = image_size(&harness.model());
        assert!(
            (h1 / w1 - 0.75).abs() > 0.02,
            "the raise must bend the ratio for this test to prove anything: {w1} x {h1}"
        );
        let shown = total_text(
            stokesforge_app_state::frame_sizes::figure_extent(
                stokesforge_core::Project::new("t").unwrap().tree(),
                &harness.model(),
            )
            .unwrap()
            .0,
        );
        type_into(&context, &mut harness, &shown, "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!((height - width * 0.75).abs() <= 1.5, "{width} x {height}");
    }

    /// #407: in a free graph the plot areas and their positions scale together
    /// about the corner of the layers. Witness: the sizes scaled but not the
    /// positions (the gap between the layers unchanged).
    #[test]
    fn typing_a_graph_width_scales_a_free_graph() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, true));
        harness.open(PlotSettingsTab::Graph, None);
        let before = harness.model();
        let frame = |spec: &PlotSpec, index: usize| spec.panels[index].free_frame.unwrap();
        let (width, _) = image_size(&before);
        type_into(&context, &mut harness, &total_text(width), "30");
        let after = harness.model();
        let (new_width, _) = image_size(&after);
        assert!((new_width - 850.394).abs() <= 1.0, "30 cm, got {new_width}");
        let scale = frame(&after, 0).width / frame(&before, 0).width;
        assert!(scale > 1.0);
        let second = frame(&after, 1).width / frame(&before, 1).width;
        assert!((scale - second).abs() < 1e-6, "same scale for each layer");
        let gap = |spec: &PlotSpec| frame(spec, 1).left - frame(spec, 0).left;
        assert!(
            (gap(&after) / gap(&before) - scale).abs() < 1e-6,
            "positions scale"
        );
        assert_eq!(frame(&after, 0).height, frame(&before, 0).height);
        harness.state.close_plot_settings();
    }

    /// #405: the figure size lives in the Advanced block of General, closed by
    /// default (S-L8); opening it changes nothing, and choosing Fixed commits
    /// the draft in one entry, a graph from an old file being given its frames
    /// in the same edit.
    #[test]
    fn the_figure_size_choice_is_in_a_folded_advanced_block_and_commits_the_draft() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Graph, None);
        assert!(harness.model().frame_widths.is_empty(), "an old graph");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("common-advanced")));
        for hidden in [
            tr!("plot-figure-size"),
            tr!("plot-figure-size-grows"),
            tr!("plot-figure-size-fixed"),
        ] {
            assert!(!is_painted(&painted, &hidden), "{hidden:?}: closed");
        }
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-size"));
        let pos = text_exact(&painted, &tr!("common-advanced")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        // The page is taller than the window: "Size" is already scrolled out.
        scroll_page(&context, &mut harness, -1000.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-figure-size")));
        assert!(is_painted(&painted, &tr!("plot-figure-size-grows")));
        assert_eq!(harness.model(), harness.draft(), "opening changes nothing");
        assert!(!harness.model().fixed_figure);

        let history = harness.state.undo_label();
        let pos = text_exact(&painted, &tr!("plot-figure-size-fixed")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        assert!(model.fixed_figure, "committed with the click");
        assert_eq!(model.frame_widths, [392.0], "the old graph's frames fixed");
        harness.state.close_plot_settings();
        assert_ne!(harness.state.undo_label(), history, "an undoable entry");
    }

    /// #405: General › Size has Left and Top next to the plot area size; they
    /// store points, a value below what the axes need is raised to it, and Auto
    /// is what the field shows when empty.
    #[test]
    fn left_and_top_store_points_and_are_raised_to_the_minimum() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
            spec.figure_top = Some(200.0);
        });
        harness.open(PlotSettingsTab::Graph, None);
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-left", unit = "cm"),
            tr!("plot-size-top", unit = "cm"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        assert_eq!(harness.model().figure_left, None, "Auto by default");

        // 5 cm = 141.7 pt, above the 76 pt of the left axis.
        type_into(&context, &mut harness, &tr!("common-auto"), "5");
        let model = harness.model();
        let left = model.figure_left.expect("stored");
        assert!((left - 141.732_283).abs() < 1e-5, "{model:?}");
        // 1 cm = 28 pt is below the 76 pt the axis needs: raised to it.
        type_into(&context, &mut harness, "5", "1");
        let left = harness.model().figure_left.expect("stored");
        assert!((left - 76.0).abs() < 0.01, "{left}");
    }

    /// #398: the window opens on the active layer of the graph, on every tab,
    /// and keeps the user's choice afterwards.
    #[test]
    fn the_window_opens_on_the_active_layer() {
        let context = stokesforge_ui_testkit::context();
        for tab in [PlotSettingsTab::Graph, PlotSettingsTab::Legend] {
            let mut harness = harness(|spec| {
                let first = first_panel(spec).clone();
                *spec = spec.clone().with_panels(stokesforge_plot::Panels::new([
                    first,
                    PanelSpec::at(0, 1),
                    PanelSpec::at(0, 2),
                ]));
            });
            let graph = harness.graph;
            context.data_mut(|data| {
                data.insert_temp(super::super::graph_window::active_panel_id(graph), 2usize)
            });
            harness.open(tab, None);
            paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 2);
            harness.state.plot_edit_mut().unwrap().selected_panel = 1;
            paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 1);
        }
    }

    /// A graph of two layers side by side: 300 x 250 pt and 220 x 250 pt plot
    /// areas on the grid, or in free placement shifted far from the stored
    /// origin (so a raw stored coordinate and a distance from the image edge
    /// differ).
    fn two_layers(spec: &mut PlotSpec, free: bool) {
        let first = first_panel(spec).clone();
        *spec = spec
            .clone()
            .with_panels(stokesforge_plot::Panels::new([first, PanelSpec::at(0, 1)]));
        spec.frame_widths = vec![300.0, 220.0];
        spec.frame_heights = vec![250.0];
        if free {
            assert!(stokesforge_app_state::frame_sizes::set_placement_in_draft(
                stokesforge_core::Project::new("t").unwrap().tree(),
                spec,
                true
            ));
            for index in 0..2 {
                let panel = spec.panels.get_mut(index).unwrap();
                let frame = panel.free_frame.as_mut().unwrap();
                frame.left += 1000.0;
                frame.top += 700.0;
            }
        }
    }

    /// A length in points as a number field of the window shows it in
    /// centimetres: six significant digits, trailing zeros dropped.
    fn cm(points: f64) -> String {
        let value = stokesforge_plot::LengthUnit::Cm.from_points(points);
        let decimals = if value.abs() < 1.0 {
            6
        } else {
            (5 - value.abs().log10().floor() as i32).max(0) as usize
        };
        let text = format!("{value:.decimals$}");
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        }
    }

    /// #398: switching General > Size to Free moves nothing (every plot area and
    /// the image keep their place and size), switching back applies the grid
    /// rules.
    #[test]
    fn the_placement_choice_switches_without_moving_anything_and_back_to_the_grid() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, false));
        harness.open(PlotSettingsTab::Graph, None);
        let grid =
            stokesforge_app_state::frame_sizes::figure_layout(&harness.model()).expect("layout");
        // The General page opens with the colors rows (#542): the Size section
        // starts below the first screen.
        scroll_page(&context, &mut harness, -110.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-placement"),
            tr!("plot-size-placement-grid"),
            tr!("plot-size-placement-free"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-size-placement-free"),
        );
        let free = harness.model();
        assert_eq!(free.layer_placement, stokesforge_plot::LayerPlacement::Free);
        let layout = stokesforge_app_state::frame_sizes::figure_layout(&free).expect("layout");
        assert_eq!(layout.size, grid.size, "the image does not change");
        for cell in &layout.free_cells {
            assert_eq!(
                Some(cell.frame),
                grid.frame_rect(cell.row, cell.column),
                "plot area of ({}, {})",
                cell.row,
                cell.column
            );
        }

        // The four fields show (in Advanced), the grid ones are gone.
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-position-left", unit = "cm"),
            tr!("plot-size-position-top", unit = "cm"),
            tr!("plot-size-width", unit = "cm"),
            tr!("plot-size-height", unit = "cm"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        assert!(
            !is_painted(&painted, &tr!("plot-size-column-width", n = 1, unit = "cm")),
            "no grid field in Free"
        );

        scroll_to_top(&context, &mut harness);
        scroll_page(&context, &mut harness, -110.0);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-size-placement-grid"),
        );
        let back = harness.model();
        assert_eq!(back.layer_placement, stokesforge_plot::LayerPlacement::Grid);
        assert_eq!(back.frame_widths, [300.0, 220.0]);
        assert_eq!(back.frame_heights, [250.0]);
        assert_eq!((back.panels[1].row, back.panels[1].column), (0, 1));
        harness.state.close_plot_settings();
    }

    /// #398: the four fields belong to the layer chosen in the list and store
    /// points from the unit of the Preferences. Left is the stored page
    /// coordinate, read back as typed, and the other layer keeps its numbers.
    #[test]
    fn the_free_fields_are_those_of_the_selected_layer_in_the_unit_of_the_preferences() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, true));
        harness.open(PlotSettingsTab::Graph, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        open_advanced(&context, &mut harness);
        let draft = harness.draft();
        let raw = draft.panels[1].free_frame.unwrap().left;
        assert!(raw > 1000.0, "the layer sits far from the origin");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &cm(220.0)), "width of layer 2");
        assert!(
            !is_painted(&painted, &cm(300.0)),
            "not the width of layer 1"
        );
        assert!(
            is_painted(&painted, &cm(raw)),
            "Left is the stored position"
        );

        // 5 cm typed in Width, 25 cm in Left: stored in points on layer 2 only.
        type_into(&context, &mut harness, &cm(220.0), "5");
        type_into(&context, &mut harness, &cm(raw), "25");
        let model = harness.model();
        let frame = |index: usize| model.panels[index].free_frame.unwrap();
        assert!((frame(1).width - 141.732_283).abs() < 1e-5);
        assert!(
            (frame(1).left - 708.661_417).abs() < 1e-5,
            "{}",
            frame(1).left
        );
        assert_eq!(
            frame(0),
            draft.panels[0].free_frame.unwrap(),
            "layer 1 untouched"
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "25"), "read back as typed");
        harness.state.close_plot_settings();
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

    /// #344: under Auto, From and To show the computed bounds; typing in one
    /// freezes both (the other is taken from the computation), in **one** history
    /// entry, and the direction follows the order: From > To inverts the axis.
    #[test]
    fn typing_a_bound_under_auto_freezes_both_and_the_direction_follows_the_order() {
        let context = stokesforge_ui_testkit::context();
        for (value, typed, bounds, inverted) in [
            ("5", "3", (3.0, 20.0), false),
            ("20", "1", (5.0, 1.0), true),
            ("5", "30", (30.0, 20.0), true),
        ] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (5.0, 20.0));
            let original = harness.model();
            assert!(original.panels[0].bottom.auto_range);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(
                is_painted(&painted, "5") && is_painted(&painted, "20"),
                "{painted:?}"
            );

            type_into(&context, &mut harness, value, typed);
            let axis = harness.model().panels[0].bottom.clone();
            assert!(!axis.auto_range, "{value}->{typed}: the input freezes");
            assert_eq!(
                (axis.range_min, axis.range_max),
                (Some(bounds.0), Some(bounds.1)),
                "{value}->{typed}"
            );
            assert_eq!(axis.inverted, inverted, "{value}->{typed}: direction");
            harness.state.close_plot_settings();
            harness.state.dispatch(Action::Undo);
            assert_eq!(harness.model(), original, "a single history entry");
        }
    }

    /// #655: on a log axis a bound at or under 0 is refused (nothing is
    /// committed, the field keeps the typed text); on a linear axis it is kept.
    #[test]
    fn a_log_axis_refuses_a_bound_under_zero_and_a_linear_one_keeps_it() {
        let context = stokesforge_ui_testkit::context();
        for (scale, typed) in [
            (stokesforge_plot::AxisScale::Log, "-5"),
            (stokesforge_plot::AxisScale::Log, "0"),
            (stokesforge_plot::AxisScale::Ln, "0"),
            (stokesforge_plot::AxisScale::Log2, "-5"),
            (stokesforge_plot::AxisScale::Linear, "-5"),
        ] {
            let log = scale != stokesforge_plot::AxisScale::Linear;
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.scale = scale;
                axis.auto_range = false;
                axis.range_min = Some(5.0);
                axis.range_max = Some(20.0);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (5.0, 20.0));
            type_and_leave(&context, &mut harness, "5", typed, Leave::Tab, false);
            let case = format!("{scale:?} typed={typed}");
            let axis = harness.model().panels[0].bottom.clone();
            if log {
                assert_eq!(axis.range_min, Some(5.0), "{case}: model unchanged");
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(5.0),
                    "{case}: draft unchanged"
                );
                // Enter keeps the refused text in the field, as any refusal.
                harness.state.close_plot_settings();
                let context = stokesforge_ui_testkit::context();
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (5.0, 20.0));
                type_into(&context, &mut harness, "5", typed);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(5.0),
                    "{case}: Enter commits nothing"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, typed), "{case}: the typed text stays");
            } else {
                assert_eq!(axis.range_min, Some(-5.0), "{case}: committed");
            }
            harness.state.close_plot_settings();
        }
    }

    /// Opens the Scale list of the Axes page and picks the option `label`.
    fn pick_scale(context: &egui::Context, harness: &mut Harness, current: &str, label: &str) {
        click_label(context, &mut harness.state, current);
        click_label(context, &mut harness.state, label);
    }

    /// #656: the Scale row is a list of nine options (S-C1), in this order.
    #[test]
    fn the_scale_list_offers_the_nine_scales_of_origin() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        click_label(&context, &mut harness.state, &tr!("plot-axes-scale-linear"));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-axes-scale-log10"),
            tr!("plot-axes-scale-ln"),
            tr!("plot-axes-scale-log2"),
            tr!("plot-axes-scale-reciprocal"),
            tr!("plot-axes-scale-offset-reciprocal"),
            tr!("plot-axes-scale-probability"),
            tr!("plot-axes-scale-probit"),
            tr!("plot-axes-scale-logit"),
        ] {
            assert!(is_painted(&painted, &label), "{label} is offered");
        }
        let options = super::scale_options();
        // Nine options: a list from four on (S-C1, tested in `stokesforge-widgets`).
        assert_eq!(options.len(), 9);
        harness.state.close_plot_settings();
    }

    /// #656: the Offset row belongs to Offset Reciprocal alone: shown there,
    /// absent (not greyed) on every other scale.
    /// Witness: the row drawn whatever the scale.
    #[test]
    fn the_offset_row_is_shown_only_on_offset_reciprocal() {
        let context = stokesforge_ui_testkit::context();
        for scale in stokesforge_plot::AxisScale::ALL {
            let mut harness = harness(|spec| first_panel(spec).bottom.scale = scale);
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(
                is_painted(&painted, &tr!("plot-axes-scale-offset")),
                scale == stokesforge_plot::AxisScale::OffsetReciprocal,
                "{scale:?}"
            );
            harness.state.close_plot_settings();
        }
    }

    /// #656: on a Reciprocal axis a range From -1 To 5 crosses 0: the field
    /// just left is refused (nothing committed, the typed text stays), while a
    /// bound on the same side of 0 is kept.
    /// Witness: the bound check removed from the From / To fields.
    /// (The range starts at 3: the digits row shows a 2 of its own, #689.)
    #[test]
    fn a_range_across_zero_on_a_reciprocal_axis_refuses_the_field_just_left() {
        let context = stokesforge_ui_testkit::context();
        for (typed, committed) in [("-1", false), ("1", true)] {
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.scale = stokesforge_plot::AxisScale::Reciprocal;
                axis.auto_range = false;
                axis.range_min = Some(3.0);
                axis.range_max = Some(5.0);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (3.0, 5.0));
            type_and_leave(&context, &mut harness, "3", typed, Leave::Tab, false);
            let axis = harness.model().panels[0].bottom.clone();
            let case = format!("typed {typed}");
            if committed {
                assert_eq!(axis.range_min, Some(1.0), "{case}");
            } else {
                assert_eq!(axis.range_min, Some(3.0), "{case}: model unchanged");
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(3.0),
                    "{case}: draft unchanged"
                );
                // Enter keeps the refused text in the field, as any refusal.
                harness.state.close_plot_settings();
                let context = stokesforge_ui_testkit::context();
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (3.0, 5.0));
                type_into(&context, &mut harness, "3", typed);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(3.0),
                    "{case}: Enter commits nothing"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, typed), "{case}: the typed text stays");
            }
            harness.state.close_plot_settings();
        }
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

    /// #676 (F2): with a factor on the tick labels, From and To show the data
    /// times the factor and a typed number is divided back; only the touched
    /// field is written. Witness: the field showing or storing data values.
    #[test]
    fn from_and_to_are_shown_and_typed_in_displayed_numbers() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.range_min = Some(0.2);
            axis.range_max = Some(0.8);
            axis.tick_label_factor = 100.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "20") && is_painted(&painted, "80"));
        type_into(&context, &mut harness, "20", "50");
        let axis = harness.model().panels[0].bottom.clone();
        assert_eq!(axis.range_min, Some(0.5));
        assert_eq!(axis.range_max, Some(0.8), "the other bound is left alone");
        assert_eq!(axis.tick_label_factor, 100.0);
    }

    /// #676: changing the factor never rewrites the stored range; 0 and the
    /// negatives are refused. Witness: the factor field committing 0.
    #[test]
    fn the_factor_row_keeps_the_range_and_refuses_zero() {
        let spec_of = |spec: &mut PlotSpec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.range_min = Some(0.2);
            axis.range_max = Some(0.8);
            axis.tick_label_factor = 100.0;
        };
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(spec_of);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        type_into(&context, &mut harness, "100", "10");
        let axis = harness.model().panels[0].bottom.clone();
        assert_eq!(axis.tick_label_factor, 10.0);
        assert_eq!((axis.range_min, axis.range_max), (Some(0.2), Some(0.8)));
        // A fresh window: the refused text of a field stays in its memory.
        let context = stokesforge_ui_testkit::context();
        let mut harness = self::harness(spec_of);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        type_into(&context, &mut harness, "100", "0");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 100.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("field-refused-above-zero")));
    }

    /// #676 (F5): the factor row is greyed on a scale that writes powers or
    /// probits: nothing typed there changes it. Witness: the row enabled.
    #[test]
    fn the_factor_row_is_greyed_on_a_logarithmic_scale() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.scale = stokesforge_plot::AxisScale::Log;
            axis.tick_label_factor = 100.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (1.0, 1000.0));
        type_into(&context, &mut harness, "100", "5");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 100.0);
        // The same field is live on Linear.
        let context = stokesforge_ui_testkit::context();
        let mut harness = self::harness(|spec| {
            first_panel(spec).bottom.tick_label_factor = 40.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.0, 2.0));
        type_into(&context, &mut harness, "40", "5");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 5.0);
    }

    /// #689: the "Significant digits" row writes the axis field when the
    /// notation reads it, and is greyed in Automatic and with the tick labels
    /// off. Witness: the row enabled in Automatic.
    #[test]
    fn the_digits_row_writes_the_axis_and_is_greyed_without_a_notation() {
        use stokesforge_plot::TickNotation;
        let typed = |notation: TickNotation, labels: bool| {
            let context = stokesforge_ui_testkit::context();
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.tick_label_digits = 5;
                axis.tick_label_notation = notation;
                axis.tick_labels = labels;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (0.0, 2.0));
            scroll_down(&context, &mut harness.state, &tr!("plot-axes-label-digits"));
            type_into(&context, &mut harness, "5", "7");
            harness.model().panels[0].bottom.tick_label_digits
        };
        assert_eq!(typed(TickNotation::Scientific, true), 7);
        assert_eq!(typed(TickNotation::Engineering, true), 7);
        assert_eq!(typed(TickNotation::Automatic, true), 5);
        assert_eq!(typed(TickNotation::Decimal, true), 5);
        assert_eq!(typed(TickNotation::Scientific, false), 5);
    }

    /// #689: the Notation list offers the four notations in the order of the
    /// model and writes the axis field. Witness: the list writing another field.
    #[test]
    fn the_notation_list_offers_four_notations_and_writes_the_axis() {
        use stokesforge_plot::TickNotation;
        let options = super::notation_options();
        assert_eq!(options.len(), 4);
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.0, 2.0));
        // A list of four: the current option opens it, then the pick.
        let opened = click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-notation-automatic"),
        );
        assert!(
            is_painted(&opened, &tr!("plot-axes-notation-engineering")),
            "the four notations are offered"
        );
        // Each label, picked in turn from the one before, writes its own
        // notation: this checks the order and the values of the list.
        let picks = [
            (
                tr!("plot-axes-notation-automatic"),
                tr!("plot-axes-notation-decimal"),
                TickNotation::Decimal,
            ),
            (
                tr!("plot-axes-notation-decimal"),
                tr!("plot-axes-notation-scientific"),
                TickNotation::Scientific,
            ),
            (
                tr!("plot-axes-notation-scientific"),
                tr!("plot-axes-notation-engineering"),
                TickNotation::Engineering,
            ),
            (
                tr!("plot-axes-notation-engineering"),
                tr!("plot-axes-notation-automatic"),
                TickNotation::Automatic,
            ),
        ];
        for (index, (current, label, expected)) in picks.iter().enumerate() {
            if index > 0 {
                click_label(&context, &mut harness.state, current);
            }
            click_label(&context, &mut harness.state, label);
            assert_eq!(
                harness.model().panels[0].bottom.tick_label_notation,
                *expected,
                "picking {label}"
            );
        }
    }

    /// #676: a reference line is shown and typed in displayed numbers; the file
    /// keeps the data value.
    #[test]
    fn a_reference_line_is_shown_and_typed_in_displayed_numbers() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).left;
            axis.tick_label_factor = 100.0;
            axis.reference_lines = vec![stokesforge_plot::ReferenceLine::new(0.5)];
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "50"), "shown times the factor");
        type_into(&context, &mut harness, "50", "25");
        let lines = harness.model().panels[0].left.reference_lines.clone();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].value, 0.25);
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

    /// #684 (generalising #655 and #656): every pick in the Type list puts the
    /// axis back on Auto, whether the typed range could be drawn on the new
    /// scale or not; one Ctrl+Z restores the scale and the typed range.
    /// Witness: `set_scale` keeping a range its domain can show.
    #[test]
    fn picking_any_scale_puts_the_axis_back_to_auto() {
        use stokesforge_plot::AxisScale;
        let context = stokesforge_ui_testkit::context();
        let cases: [(AxisScale, (f64, f64), bool); 8] = [
            (AxisScale::Reciprocal, (-1.0, 5.0), true),
            (AxisScale::Reciprocal, (1.0, 5.0), true),
            (AxisScale::OffsetReciprocal, (-300.0, 100.0), true),
            (AxisScale::OffsetReciprocal, (-100.0, 100.0), true),
            (AxisScale::Probability, (-1.0, 5.0), true),
            (AxisScale::Probit, (0.1, 1.0), true),
            (AxisScale::Logit, (0.0, 0.5), true),
            (AxisScale::Logit, (0.1, 0.9), true),
        ];
        for (scale, (low, high), back_to_auto) in cases {
            let label = match scale {
                AxisScale::Reciprocal => tr!("plot-axes-scale-reciprocal"),
                AxisScale::OffsetReciprocal => tr!("plot-axes-scale-offset-reciprocal"),
                AxisScale::Probability => tr!("plot-axes-scale-probability"),
                AxisScale::Probit => tr!("plot-axes-scale-probit"),
                AxisScale::Logit => tr!("plot-axes-scale-logit"),
                other => panic!("not a case of this test: {other:?}"),
            };
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.auto_range = false;
                axis.range_min = Some(low);
                axis.range_max = Some(high);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (0.2, 0.8));
            pick_scale(
                &context,
                &mut harness,
                &tr!("plot-axes-scale-linear"),
                &label,
            );
            let axis = harness.draft().panels[0].bottom.clone();
            let case = format!("{scale:?} {low}..{high}");
            assert_eq!(axis.scale, scale, "{case}");
            if back_to_auto {
                // Back to Auto, then frozen with the computed range as the Auto
                // button does (#529): never the typed one.
                assert!(
                    axis.auto_range || (axis.range_min, axis.range_max) != (Some(low), Some(high)),
                    "{case}: back to Auto"
                );
            } else {
                assert_eq!(
                    (axis.range_min, axis.range_max),
                    (Some(low), Some(high)),
                    "{case}"
                );
            }
            harness.state.close_plot_settings();
            harness.state.dispatch(Action::Undo);
            let undone = harness.model().panels[0].bottom.clone();
            assert_eq!(undone.scale, AxisScale::Linear, "{case}: one entry");
            assert_eq!(undone.range_min, Some(low), "{case}: one entry");
        }
    }

    /// #655, #656, #684: picking a logarithmic scale puts the axis back on
    /// Auto, a range above 0 included. The same for Log10, Ln and Log2.
    /// Witness: `set_scale` testing the domain of `Log` alone.
    #[test]
    fn picking_a_log_scale_puts_the_axis_back_to_auto() {
        let context = stokesforge_ui_testkit::context();
        for scale in [
            stokesforge_plot::AxisScale::Log,
            stokesforge_plot::AxisScale::Ln,
            stokesforge_plot::AxisScale::Log2,
        ] {
            let label = match scale {
                stokesforge_plot::AxisScale::Log => tr!("plot-axes-scale-log10"),
                stokesforge_plot::AxisScale::Ln => tr!("plot-axes-scale-ln"),
                _ => tr!("plot-axes-scale-log2"),
            };
            for (low, high, back_to_auto) in
                [(-10.0, 100.0, true), (0.0, 100.0, true), (2.0, 50.0, true)]
            {
                let mut harness = harness(|spec| {
                    let axis = &mut first_panel(spec).bottom;
                    axis.auto_range = false;
                    axis.range_min = Some(low);
                    axis.range_max = Some(high);
                });
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                // The data bounds the Auto range shows once the scale is picked.
                publish_bottom_bounds(&context, &harness, (1.0, 100.0));
                pick_scale(
                    &context,
                    &mut harness,
                    &tr!("plot-axes-scale-linear"),
                    &label,
                );
                let axis = harness.draft().panels[0].bottom.clone();
                let case = format!("{scale:?} {low}..{high}");
                assert_eq!(axis.scale, scale, "{case}");
                // Back to Auto, the range is the computed one, frozen as the Auto
                // button does (#529): above 0. Kept, it is the typed one.
                if back_to_auto {
                    assert!(
                        axis.range_min.is_some_and(|bound| bound > 0.0),
                        "{case}: computed bounds, got {:?}",
                        axis.range_min
                    );
                } else {
                    assert_eq!(
                        (axis.range_min, axis.range_max),
                        (Some(low), Some(high)),
                        "{case}: kept"
                    );
                }
                harness.state.close_plot_settings();
                harness.state.dispatch(Action::Undo);
                let undone = harness.model().panels[0].bottom.clone();
                assert_eq!(
                    undone.scale,
                    stokesforge_plot::AxisScale::Linear,
                    "{case}: one entry"
                );
                assert_eq!(undone.range_min, Some(low), "{case}: one entry");
            }
        }
    }

    /// #684: Probit then back to Linear on x = 0.5, 2, 20 frames the data again
    /// (the Linear frame holds 2 and 20), not the 0.01..0.99 that Probit froze;
    /// one Ctrl+Z undoes the pick. Witness: `set_scale` keeping a frozen range
    /// that is valid on the new scale.
    #[test]
    fn probit_then_linear_frames_the_data_again() {
        use stokesforge_plot::AxisScale;
        let context = stokesforge_ui_testkit::context();
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let x = project
            .add_column(sheet, None, None, Column::from_f64(&[0.5, 2.0, 20.0]))
            .unwrap();
        let y = project
            .add_column(sheet, None, None, Column::from_f64(&[1.0, 2.0, 3.0]))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let graph = project
            .add_graph(root, None, PlotSpec::default().with_panels(panel))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut harness = Harness {
            state,
            graph,
            _session: session,
        };
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        pick_scale(
            &context,
            &mut harness,
            &tr!("plot-axes-scale-linear"),
            &tr!("plot-axes-scale-probit"),
        );
        let probit = harness.model().panels[0].bottom.clone();
        assert_eq!(probit.scale, AxisScale::Probit);
        assert!(
            probit.range_max.is_some_and(|high| high < 1.0),
            "{probit:?}"
        );
        pick_scale(
            &context,
            &mut harness,
            &tr!("plot-axes-scale-probit"),
            &tr!("plot-axes-scale-linear"),
        );
        harness.state.close_plot_settings();
        let linear = harness.model().panels[0].bottom.clone();
        assert_eq!(linear.scale, AxisScale::Linear);
        let (low, high) = (
            linear.range_min.expect("framed"),
            linear.range_max.expect("framed"),
        );
        assert!(low <= 2.0 && high >= 20.0, "{low}..{high}");
        harness.state.dispatch(Action::Undo);
        assert_eq!(
            harness.model().panels[0].bottom.scale,
            AxisScale::Linear,
            "one entry for the whole window"
        );
    }

    /// #529: the Auto button computes the range of the data once, with the
    /// user's margins, and writes it as From / To (it no longer switches the
    /// tracking back on); it **keeps the direction**, in one history entry, and
    /// a second click that computes the same range adds none.
    #[test]
    fn the_auto_button_writes_the_computed_range_once_keeping_the_direction() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.inverted = true;
            axis.range_min = Some(20.0);
            axis.range_max = Some(5.0);
        });
        let original = harness.model();
        // The preference reaches the computation: 10 % on the left.
        harness
            .state
            .dispatch(Action::SetAutoMargins(stokesforge_render::AutoMargins {
                left: 10.0,
                right: 0.0,
                bottom: 1.0,
                top: 5.0,
            }));
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let button = |harness: &mut Harness| {
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            in_the_row(
                &painted,
                &tr!("plot-axes-from"),
                &tr!("plot-axes-from-auto"),
            )
            .center
        };
        let at = button(&mut harness);
        click(&context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let axis = harness.model().panels[0].bottom.clone();
        assert!(!axis.auto_range, "written, not tracking");
        assert!(axis.inverted, "the direction is kept");
        // Data 0..1, inverted axis: the stored bounds follow the direction and
        // `Left` (10 %) is the left edge of the frame, here the high bound.
        let (from, to) = (axis.range_min.unwrap(), axis.range_max.unwrap());
        assert!(from > to, "display order: {from} {to}");
        assert!((from - 1.1).abs() < 1e-9 && to.abs() < 1e-9, "{from} {to}");
        // Same range computed again: no new entry.
        let at = button(&mut harness);
        click(&context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single history entry");
    }

    /// Clicks the Auto button of the From / To row of the open page.
    fn click_auto(context: &egui::Context, harness: &mut Harness) {
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let at = in_the_row(
            &painted,
            &tr!("plot-axes-from"),
            &tr!("plot-axes-from-auto"),
        )
        .center;
        click(context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
    }

    /// #583: a typed From / To is published as a range written on that field
    /// of that layer, for the app to drop its zoom.
    #[test]
    fn a_typed_bound_publishes_a_range_write_on_its_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (5.0, 20.0));
        paint_window(&context, &mut harness.state, Vec::new());
        assert!(take_range_writes().is_empty(), "nothing typed yet");
        type_into(&context, &mut harness, "5", "3");
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 0, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #655: leaving a typed From / To field (Tab, click on an empty area) keeps
    /// the value exactly as Enter and OK do, on a log axis under Auto and on a
    /// linear frozen one; the field still shows it afterwards.
    /// Witness: the draft resync of `begin_plot_edit` (`state.rs`).
    #[test]
    fn leaving_a_typed_bound_keeps_it() {
        let context = stokesforge_ui_testkit::context();
        for (leave, redo) in [
            (Leave::Tab, false),
            (Leave::EmptyArea, false),
            (Leave::Tab, true),
            (Leave::EmptyArea, true),
        ] {
            for (log, frozen) in [(true, false), (false, false), (false, true), (true, true)] {
                let mut harness = harness(|spec| {
                    let axis = &mut first_panel(spec).bottom;
                    axis.scale = if log {
                        stokesforge_plot::AxisScale::Log
                    } else {
                        stokesforge_plot::AxisScale::Linear
                    };
                    if frozen {
                        axis.auto_range = false;
                        axis.range_min = Some(5.0);
                        axis.range_max = Some(20.0);
                    }
                });
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (5.0, 20.0));
                let case = format!("{leave:?} redo={redo} log={log} frozen={frozen}");
                type_and_leave(&context, &mut harness, "5", "0.1", leave, redo);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(0.1),
                    "{case}: model"
                );
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(0.1),
                    "{case}: draft"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, "0.1"), "{case}: field shows 0.1");
                harness.state.close_plot_settings();
            }
        }
    }

    /// #583: the Auto button publishes too, even when the range it writes is
    /// the one already stored (no history entry, but the zoom goes).
    #[test]
    fn the_auto_button_publishes_even_when_nothing_changes() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        click_auto(&context, &mut harness);
        assert_eq!(take_range_writes().len(), 1, "first click");
        let before = harness.model();
        click_auto(&context, &mut harness);
        assert_eq!(harness.model(), before, "witness: nothing changed");
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 0, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #583: any other setting of the page keeps the zoom.
    #[test]
    fn another_axis_setting_publishes_no_range_write() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let before = harness.model();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert_ne!(harness.model(), before, "witness: the setting committed");
        assert!(take_range_writes().is_empty());
        harness.state.close_plot_settings();
    }

    /// #583: on the Top page of an overlaid layer with its own scale, the range
    /// is that layer's bottom one, whose zoom is the one to drop.
    #[test]
    fn the_range_of_an_overlaid_layers_top_page_is_its_own_bottom() {
        let context = stokesforge_ui_testkit::context();
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        click_auto(&context, &mut harness);
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 1, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #344: the "Advanced" settings (length of tick marks, width) are written
    /// into the axis; emptying a field makes it Auto; they are specific to the
    /// chosen axis.
    #[test]
    fn advanced_tick_settings_are_written_per_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let open = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let pos = text_exact(&open, &tr!("common-advanced")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let painted = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let field = in_the_row(&painted, &tr!("plot-axes-tick-length"), &tr!("common-auto")).center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("9".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        let first_panel = &harness.model().panels[0];
        assert_eq!(first_panel.bottom.tick_length, Some(9.0));
        assert_eq!(
            first_panel.left.tick_length, None,
            "specific to the bottom axis"
        );
        assert_eq!(first_panel.bottom.minor_tick_length, None);
        assert_eq!(first_panel.bottom.tick_width, None);
    }

    /// #344: ticks and their direction are set per axis, mirrors included;
    /// a mirror turned off or ticks turned off gray out the direction choice.
    #[test]
    fn ticks_and_their_direction_are_set_per_axis() {
        let context = stokesforge_ui_testkit::context();
        // The full editor (bottom, left, real right axis).
        let mut axis = stokesforge_plot::AxisSpec::default();
        let (_, painted) = paint_axis(&context, &mut axis, None);
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-tick-direction")));

        // The top mirror, short page: all the controls are painted.
        let mut harness = harness(|spec| first_panel(spec).top.mirror = true);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-tick-direction")));
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::In
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-both"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::Both
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(!harness.model().panels[0].top.ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::Both,
            "ticks off: the direction choice is grayed out"
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(harness.model().panels[0].top.ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::In
        );

        // Minor ticks: on by default, independent of the major tick marks.
        assert!(is_painted(&painted, &tr!("plot-axes-show-minor-ticks")));
        assert!(harness.model().panels[0].top.minor_ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(!harness.model().panels[0].top.minor_ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(harness.model().panels[0].top.minor_ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(!harness.model().panels[0].top.ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(
            !harness.model().panels[0].top.minor_ticks,
            "without major tick marks, the minor ticks can still be set"
        );
    }

    /// #124: the page picks the draft's layer; the first layer
    /// serves as a witness that must stay unchanged after the click on the grid.
    #[test]
    fn the_layer_page_commits_only_the_chosen_layer() {
        let mut harness = harness(|spec| {
            first_panel(spec).bottom.grid = false;
            let mut second = PanelSpec::at(0, 1);
            second.title = "Chosen layer".into();
            second.bottom.grid = false;
            spec.panels.push(second);
        });
        harness.open(PlotSettingsTab::PlotArea, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = usize::MAX;
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "Chosen layer"));
        assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 1);
        assert_eq!(
            harness.model(),
            original,
            "the choice alone commits nothing"
        );

        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-area-gridlines-vertical"),
        );
        let after = harness.model();
        // The edit freezes the Auto axes that have data (#529): the ranges
        // are the only thing layer 1 gains.
        let mut expected = original.panels[0].clone();
        expected.bottom = after.panels[0].bottom.clone();
        expected.left = after.panels[0].left.clone();
        // ... and the bars' width (#634).
        for (e, a) in expected.series.iter_mut().zip(&after.panels[0].series) {
            e.bar_width = a.bar_width;
            e.bar_width_auto = a.bar_width_auto;
        }
        assert!(!expected.bottom.auto_range && !expected.left.auto_range);
        assert_eq!(after.panels[0], expected);
        assert!(
            after.panels[1].bottom.grid,
            "the click committed the chosen layer"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "the commit stays undoable");
    }

    /// #169: the chosen axis is the active tab of a `tab_strip` (bold
    /// and accent), the chosen series a bold list row, and the
    /// "Line" / "Symbol" sections bold titles — no longer selectable
    /// buttons nor ordinary labels preceded by a rule.
    /// Witnesses: the unchosen axis and series stay in normal weight.
    #[test]
    fn the_chosen_axis_is_a_tab_and_the_chosen_series_a_list_row() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.series[0].name = "First".into();
            // The Symbol section exists only for a type that draws symbols.
            panel.series[0].plot_type = PlotType::LineScatter;
            let mut second = panel.series[0].clone();
            second.name = "Second".into();
            panel.series.push(second);
        });
        let context = stokesforge_ui_testkit::context();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let left = text_exact(&painted, &PlotAxis::Left.label());
        assert!(left.bold, "the chosen axis is bold");
        assert_eq!(
            left.color,
            stokesforge_widgets::theme::accent(),
            "and in the accent"
        );
        let bottom = text_exact(&painted, &PlotAxis::Bottom.label());
        assert!(!bottom.bold, "witness: the unchosen axis");
        assert_ne!(bottom.color, stokesforge_widgets::theme::accent());

        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_series = 1;
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let spec = harness.draft();
        let tree = harness.state.tree();
        let label = |index: usize| {
            series_list_label(
                tree,
                &spec.panels[0].series[index],
                &spec.panels[0].legend.text,
            )
        };
        let rows = |index: usize| -> Vec<&Text> {
            painted.iter().filter(|t| t.text == label(index)).collect()
        };
        assert!(
            rows(1).iter().any(|t| t.bold),
            "the chosen series is a bold row: {:?}",
            rows(1)
        );
        assert!(
            rows(0).iter().all(|t| !t.bold),
            "witness: the unchosen series"
        );
        for section in [
            tr!("plot-series-line-section"),
            tr!("plot-series-symbol-section"),
        ] {
            assert!(
                painted.iter().any(|t| t.text == section && t.bold),
                "{section}: a bold section title"
            );
        }
    }

    /// #124: the early return on an empty list must leave the
    /// dialog open; a non-empty list bounds the selection without writing
    /// the graph, then its editor changes only the chosen series.
    #[test]
    fn the_series_page_bounds_the_selection_and_keeps_the_empty_case() {
        let mut empty = harness(|spec| first_panel(spec).series.clear());
        empty.open(PlotSettingsTab::Series, None);
        empty.state.plot_edit_mut().unwrap().selected_series = usize::MAX;
        let original = empty.model();
        let painted = paint_window(
            &stokesforge_ui_testkit::context(),
            &mut empty.state,
            Vec::new(),
        );
        assert!(is_painted(&painted, &tr!("plot-series-empty")));
        assert!(!is_painted(&painted, &tr!("plot-series-show")));
        assert_eq!(empty.model(), original);
        assert!(empty.state.plot_settings().is_some());
        assert_eq!(empty.state.plot_edit().unwrap().selected_series, usize::MAX);

        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.series[0].name = "First".into();
            let mut second = panel.series[0].clone();
            second.name = "Second".into();
            panel.series.push(second);
        });
        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_series = usize::MAX;
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_edit().unwrap().selected_series, 1);
        assert_eq!(harness.model(), original);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-series-show-in-legend"),
        );
        let after = harness.model();
        assert_eq!(after.panels[0].series[0], original.panels[0].series[0]);
        assert!(!after.panels[0].series[1].show_in_legend);
        assert_eq!(after.panels[0].series[1].name, "Second");
    }

    /// #510: the page chosen in the Series list is handed to the app once per
    /// change, as the graph selection (the group, then a curve), and closing
    /// the window forgets it so that reopening selects again. Witness: drop
    /// the `publish_list_selection` call after `curve_settings_page`.
    #[test]
    fn the_series_list_choice_becomes_the_selection_of_the_graph() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model]);
        });
        let context = stokesforge_ui_testkit::context();
        let graph = harness.graph;
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let group = stokesforge_plot::SeriesGroupRef { panel: 0, group: 1 };
        assert_eq!(take_list_selection(), Some((graph, T::SeriesGroup(group))));
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(take_list_selection(), None, "once per change");
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 1;
            edit.selected_group = None;
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let curve = stokesforge_plot::SeriesRef { panel: 0, index: 1 };
        assert_eq!(take_list_selection(), Some((graph, T::Series(curve))));
        harness.state.close_plot_settings();
        paint_window(&context, &mut harness.state, Vec::new());
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 1;
            edit.selected_group = None;
        }
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            take_list_selection(),
            Some((graph, T::Series(curve))),
            "reopening selects the row again"
        );
    }

    /// #177–#179: the series have their window — the graph's strip no longer
    /// offers them — whose group page (#510) shows the group of the chosen
    /// header; choosing a color gradient spreads it at once over its own
    /// series only (no "Apply" button, #213), down to the model. A curve page
    /// has no gradient.
    #[test]
    fn the_series_window_sets_a_group_and_applies_a_color_gradient_to_it() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone()]);
            panel.push_series_batch(vec![model]);
        });
        let context = stokesforge_ui_testkit::context();

        harness.open(PlotSettingsTab::Graph, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &PlotSettingsTab::Series.label()));

        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &PlotSettingsTab::Graph.label()));
        assert!(is_painted(&painted, &tr!("curve-group-name-field")));
        assert!(
            !is_painted(&painted, &tr!("plot-series-plot-type")),
            "the type is a curve's: not on the group page"
        );
        let original = harness.model();

        // #213: a new group has no color gradient — the list is empty (no
        // gradient name painted), nothing is colored — and, since the group is
        // set as a whole, the individual color is not offered.
        assert!(harness.model().panels[0].group_gradients.is_empty());
        assert!(!is_painted(&painted, &tr!("curve-gradient-blue-red")));
        assert!(!is_painted(&painted, &tr!("plot-series-line-color")));
        assert!(!is_painted(&painted, &tr!("plot-series-symbol-color")));

        // The list has no text to click while it is empty: click it
        // to the left of the Delete button that follows it.
        let open = |context: &egui::Context, state: &mut AppState| {
            let painted = paint_window(context, state, Vec::new());
            let pos = text_exact(&painted, &tr!("curve-gradient-delete")).center;
            click(
                context,
                pos - egui::vec2(70.0, 0.0),
                egui::PointerButton::Primary,
                |ui| run_window(ui.ctx(), state, &mut None),
            );
        };
        open(&context, &mut harness.state);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &tr!("curve-gradient-blue-red")),
            "the list opens on its color gradients"
        );
        assert_eq!(harness.model(), original, "opening the list colors nothing");
        click_label(
            &context,
            &mut harness.state,
            &tr!("curve-gradient-black-red"),
        );
        let after = harness.model();
        let colors: Vec<&str> = after.panels[0]
            .series
            .iter()
            .map(|s| s.line.color.as_str())
            .collect();
        assert_eq!(colors[..2], ["#000000", "#ff0000"]);
        assert_eq!(
            after.panels[0].series[2], original.panels[0].series[2],
            "the series of another group is untouched"
        );
        assert_eq!(
            after.panels[0].group_gradient(1).map(<[String]>::len),
            Some(2),
            "the group keeps its color gradient"
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &tr!("curve-gradient-black-red")),
            "the list shows the group's color gradient"
        );

        // #213: the color swatch of an entry is clicked like its name.
        open(&context, &mut harness.state);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let name = text_exact(&painted, &tr!("curve-gradient-black-blue")).center;
        click(
            &context,
            name - egui::vec2(80.0, 0.0),
            egui::PointerButton::Primary,
            |ui| run_window(ui.ctx(), &mut harness.state, &mut None),
        );
        let colors: Vec<String> = harness.model().panels[0]
            .series
            .iter()
            .map(|s| s.line.color.clone())
            .collect();
        assert_eq!(colors[..2], ["#000000", "#0000ff"], "click on the swatch");

        // The page of a member: the individual color comes back, no gradient.
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_group = None;
            edit.selected_series = 1;
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-line-color")));
        assert!(!is_painted(&painted, &tr!("curve-colors-section")));

        // A series outside any group has no gradient to set, but its color.
        harness.state.plot_edit_mut().unwrap().selected_series = 2;
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("curve-colors-section")));
        assert!(is_painted(&painted, &tr!("plot-series-line-color")));
    }

    /// #124: checks the return of the graph page up to the common
    /// commit, in addition to the local test of `formula_field`. A keystroke must
    /// only change the draft, then a click elsewhere in the page
    /// must reach the model without closing the dialog.
    #[test]
    fn the_graph_title_commits_after_focus_loss() {
        let mut harness = harness(|spec| spec.title = "Initial title".into());
        harness.open(PlotSettingsTab::Graph, None);
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, "Initial title");
        image(&context, vec![egui::Event::Text("Z".into())], |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None);
        });
        let typed = harness.draft().title;
        assert!(typed.contains('Z'), "the keystroke reached the draft");
        assert_eq!(harness.model(), original, "no commit while typing");
        click_label(&context, &mut harness.state, &tr!("plot-general-dark-note"));
        assert_eq!(harness.model().title, typed);
        assert!(
            harness.state.plot_settings().is_some(),
            "the commit comes from the open page"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original);
    }

    // -- When the draft is committed ----------------------------------------

    /// Clicks in the numeric field that displays `value` (focus, whole text
    /// selected), then returns the field's center for the rest of the gesture.
    fn focus_field(context: &egui::Context, state: &mut AppState, value: &str) -> egui::Pos2 {
        let painted = paint_window(context, state, Vec::new());
        let center = text_exact(&painted, value).center;
        click(context, center, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        center
    }

    fn one_frame(context: &egui::Context, state: &mut AppState, events: Vec<egui::Event>) {
        image(context, events, |ui| run_window(ui.ctx(), state, &mut None));
    }

    /// A typed number commits the draft only on Enter (S-N3) — as long as the
    /// field is open, neither the draft nor the model moves; on Enter,
    /// the model takes the draft. Line width (series) and minimum
    /// bound (axis).
    #[test]
    fn a_typed_number_is_committed_only_on_enter() {
        struct Case {
            tab: PlotSettingsTab,
            axis: Option<PlotAxis>,
            value: &'static str,
            typed: &'static str,
            expected: f64,
            read: fn(&PlotSpec) -> f64,
        }
        let cases = [
            Case {
                tab: PlotSettingsTab::Series,
                axis: None,
                value: "2.5",
                typed: "3.5",
                expected: 3.5,
                read: |s| s.panels[0].series[0].line.width,
            },
            Case {
                tab: PlotSettingsTab::Axes,
                axis: Some(PlotAxis::Left),
                value: "-3.5",
                typed: "-1",
                expected: -1.0,
                read: |s| s.panels[0].left.range_min.unwrap(),
            },
        ];
        for Case {
            tab,
            axis,
            value,
            typed,
            expected,
            read,
        } in cases
        {
            let mut harness = harness(|spec| {
                first_panel(spec).series[0].line.width = 2.5;
                let left = &mut first_panel(spec).left;
                left.auto_range = false;
                left.range_min = Some(-3.5);
                left.range_max = Some(12.5);
            });
            harness.open(tab, axis);
            let before = read(&harness.model());
            assert_eq!(Ok(before), value.parse(), "{tab:?}: the displayed value");
            let context = stokesforge_ui_testkit::context();
            focus_field(&context, &mut harness.state, value);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(typed.into())],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            assert_eq!(
                read(&harness.draft()),
                before,
                "{tab:?}: committed on keystroke"
            );
            assert_eq!(read(&harness.model()), before, "{tab:?}: model touched");

            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            assert_eq!(read(&harness.draft()), expected, "{tab:?}: Enter");
            assert_eq!(read(&harness.model()), expected, "{tab:?}: model");
        }
    }

    /// Wheel over the list field: one notch = the neighboring proposed value
    /// (2.5 → 3 → 4, then 4 at the ends); three notches in a row make
    /// **one** history entry, a single Undo gives back the previous value.
    #[test]
    fn wheel_notches_make_only_one_history_entry() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "2.5");
        let notch = || {
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        for _ in 0..3 {
            one_frame(&context, &mut harness.state, notch());
        }
        one_frame(&context, &mut harness.state, Vec::new());
        let width = |spec: &PlotSpec| spec.panels[0].series[0].line.width;
        assert_eq!(width(&harness.draft()), 4.0);
        harness.state.close_plot_settings();
        assert_eq!(width(&harness.model()), 4.0);
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    // -- A draft belongs to the target it was typed for (#498) --------------

    /// A graph whose Bottom and Left axes are fixed, with distinct bounds.
    fn two_fixed_axes() -> Harness {
        harness(|spec| {
            let panel = first_panel(spec);
            panel.bottom.auto_range = false;
            panel.bottom.range_min = Some(-3.5);
            panel.bottom.range_max = Some(12.5);
            panel.left.auto_range = false;
            panel.left.range_min = Some(7.25);
            panel.left.range_max = Some(20.5);
        })
    }

    /// Bottom From typed without Enter, then a click on the Left tab: the
    /// number is applied to Bottom (one undo step), Left is untouched and is
    /// the page that opens. Witness: `*chosen_axis = axis` before the page.
    #[test]
    fn a_number_typed_on_one_axis_is_applied_there_when_another_axis_is_clicked() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("550".into())],
        );
        click_label(&context, &mut harness.state, &PlotAxis::Left.label());
        let panel = |spec: &PlotSpec| spec.panels[0].clone();
        let after = panel(&harness.model());
        assert_eq!(
            after.bottom.range_min,
            Some(550.0),
            "Bottom took the number"
        );
        assert_eq!(after.left, panel(&original).left, "Left is untouched");
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Left);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(
            harness.model().panels[0].bottom,
            panel(&original).bottom,
            "one undo step gives Bottom back"
        );
    }

    /// An unreadable draft and a click on another axis: the switch is
    /// cancelled, the field stays open with its text and the red rule.
    /// Witness: drop the cancel (`pick_allowed`).
    #[test]
    fn an_unreadable_draft_blocks_the_switch_to_another_axis() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("abc".into())],
        );
        click_label(&context, &mut harness.state, &PlotAxis::Left.label());
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Bottom,
            "still on Bottom"
        );
        assert_eq!(harness.model(), original, "nothing changed");
        assert!(
            is_painted(&painted, "abc"),
            "the draft is still shown: {painted:?}"
        );
        assert!(
            context.memory(|memory| memory.focused()).is_some(),
            "the field has the focus back"
        );
    }

    /// The same for the main tabs: Bottom From typed, a click on Legend.
    /// Witness: `chosen_tab` applied before the page.
    #[test]
    fn a_number_typed_on_the_axes_page_is_applied_when_another_main_tab_is_clicked() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("550".into())],
        );
        click_label(
            &context,
            &mut harness.state,
            &PlotSettingsTab::Legend.label(),
        );
        assert_eq!(harness.model().panels[0].bottom.range_min, Some(550.0));
        assert_eq!(
            harness.state.plot_settings().unwrap().tab,
            PlotSettingsTab::Legend
        );
    }

    /// The layer combo is a target pick outside any `for_target` scope (#521):
    /// a number typed in the Legend page of layer 1 (no Enter), then layer 2
    /// picked in the combo. Layer 2 must stay untouched; the typed number is
    /// committed into layer 1 (opening the combo takes the focus away from the
    /// field), never lost silently or written into layer 2. No gap found.
    #[test]
    fn a_number_typed_for_one_layer_never_reaches_another_when_the_layer_is_picked() {
        let mut harness = harness(|spec| {
            two_layers(spec, false);
            first_panel(spec).legend.frame_width = Some(1.75);
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "1.75");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("12".into())],
        );
        let layer_1 = tr!("object-manager-layer", index = 1);
        let layer_2 = tr!("object-manager-layer", index = 2);
        click_label(&context, &mut harness.state, &layer_1);
        click_label(&context, &mut harness.state, &layer_2);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_edit().unwrap().selected_panel,
            1,
            "the combo switched to layer 2"
        );
        let model = harness.model();
        assert_eq!(model.panels[1], original.panels[1], "layer 2 is untouched");
        let draft = harness.draft();
        assert_eq!(draft.panels[1], original.panels[1], "layer 2 draft");
        assert_eq!(
            draft.panels[0].legend.frame_width,
            Some(12.0),
            "the combo click commits the typed number into layer 1"
        );
        assert_eq!(model.panels[0].legend.frame_width, Some(12.0));
    }

    // -- Bins and bar width (#359) -----------------------------------------

    /// The graph of the tests below: one series of type `plot_type`.
    fn typed_harness(plot_type: PlotType) -> Harness {
        let mut harness = harness(|spec| first_panel(spec).series[0].plot_type = plot_type);
        harness.open(PlotSettingsTab::Series, None);
        harness
    }

    /// The "Auto (...)" text of the bar width, if painted.
    fn auto_width_text(painted: &[Text]) -> Option<&Text> {
        painted.iter().find(|t| t.text.ends_with(" (auto)"))
    }

    /// Types `typed` in the field showing `value`, then Enter.
    fn type_in(harness: &mut Harness, context: &egui::Context, value: &str, typed: &str) {
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// The Symbol section (#547) is painted exactly when the type draws
    /// symbols, and its "Symbol every" row is greyed with Shape None.
    #[test]
    fn the_symbol_section_follows_the_plot_type() {
        let context = stokesforge_ui_testkit::context();
        let section = tr!("plot-series-symbol-section");
        let every = tr!("plot-series-symbol-every");
        for plot_type in [
            PlotType::Line,
            PlotType::Scatter,
            PlotType::LineScatter,
            PlotType::Bar,
            PlotType::Histogram,
            PlotType::ErrorBar,
        ] {
            let mut harness = typed_harness(plot_type.clone());
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            let shown = plot_type.draws_symbols();
            assert_eq!(is_painted(&painted, &section), shown, "{plot_type:?}");
            assert_eq!(is_painted(&painted, &every), shown, "{plot_type:?}: every");
        }
    }

    /// Bins (Histogram only) and Width (Bar only): a Line series has neither.
    #[test]
    fn bins_and_width_follow_the_plot_type() {
        let context = stokesforge_ui_testkit::context();
        let bins = tr!("plot-series-bins");
        let width = tr!("plot-series-bar-width");
        for (plot_type, has_bins, has_width) in [
            (PlotType::Line, false, false),
            (PlotType::Bar, false, true),
            (PlotType::Histogram, true, false),
        ] {
            let mut harness = typed_harness(plot_type.clone());
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(is_painted(&painted, &bins), has_bins, "{plot_type:?}: Bins");
            assert_eq!(
                is_painted(&painted, &width),
                has_width,
                "{plot_type:?}: Width"
            );
        }
    }

    /// Drawing the series page of a Bar or Histogram series writes nothing:
    /// neither Width (still Auto, `None`) nor Bins, in the draft, the model or
    /// the history. (The "Series" tab is not in `PlotSettingsTab::ALL`: the
    /// test of the tabs does not draw it.)
    #[test]
    fn the_bins_and_width_fields_write_nothing_when_only_drawn() {
        for plot_type in [PlotType::Bar, PlotType::Histogram] {
            let mut harness = typed_harness(plot_type.clone());
            let history = harness.state.undo_label();
            let original = harness.model();
            let context = stokesforge_ui_testkit::context();
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            if plot_type == PlotType::Bar {
                assert!(auto_width_text(&painted).is_some(), "Auto (...) painted");
            }
            assert_eq!(harness.draft(), original, "{plot_type:?}: draft");
            assert_eq!(harness.model(), original, "{plot_type:?}: model");
            assert_eq!(
                harness.state.undo_label(),
                history,
                "{plot_type:?}: history"
            );
        }
    }

    /// Typing 25 + Enter sets the bins in the draft and the model, in a single
    /// history entry.
    #[test]
    fn typed_bins_reach_the_model_in_one_history_entry() {
        let mut harness = typed_harness(PlotType::Histogram);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        let default = original.panels[0].series[0]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut harness, &context, &default, "25");
        let bins = |spec: &PlotSpec| spec.panels[0].series[0].histogram_bins.get();
        assert_eq!(bins(&harness.draft()), 25);
        assert_eq!(bins(&harness.model()), 25);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    /// 2.5 is refused (red frame, nothing written); 0 and 65537 are clamped
    /// to the bounds (orange frame).
    #[test]
    fn bins_refuse_a_fraction_and_clamp_to_the_bounds() {
        let frames = |context: &egui::Context, harness: &mut Harness, color| {
            let shapes = image(context, Vec::new(), |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            shapes
                .iter()
                .filter(|p| matches!(&p.shape, egui::Shape::Rect(r) if r.stroke.color == color))
                .count()
        };
        // A fresh context per case: the field keeps its text in it.
        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        let original = harness.model();
        let default = original.panels[0].series[0]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut harness, &context, &default, "2.5");
        assert_eq!(harness.model(), original, "2.5 writes nothing");
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            1
        );

        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        type_in(&mut harness, &context, &default, "0");
        let bins = |harness: &Harness| harness.model().panels[0].series[0].histogram_bins.get();
        assert_eq!(bins(&harness), 1);
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            0,
            "a clamp is not a refusal (its orange frame is tested in `field_state`)"
        );

        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        type_in(&mut harness, &context, &default, "65537");
        assert_eq!(bins(&harness), stokesforge_plot::MAX_HISTOGRAM_BINS);
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            0,
            "a clamp is not a refusal (its orange frame is tested in `field_state`)"
        );
    }

    /// Width: starts Auto (`None`, gray "Auto (...)"), a typed value fixes it,
    /// `auto` and an emptied field give it back; one history entry each.
    #[test]
    fn the_bar_width_goes_from_auto_to_a_value_and_back() {
        let mut harness = typed_harness(PlotType::Bar);
        let context = stokesforge_ui_testkit::context();
        let width = |spec: &PlotSpec| spec.panels[0].series[0].bar_width;
        assert_eq!(width(&harness.model()), None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let auto = auto_width_text(&painted).expect("Auto (...) painted");

        // Auto -> 0.5.
        focus_field(&context, &mut harness.state, &auto.text);
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("0.5".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        assert_eq!(width(&harness.draft()), Some(0.5));
        assert_eq!(width(&harness.model()), Some(0.5));

        // The word `auto` -> Auto.
        type_in(&mut harness, &context, "0.5", "auto");
        // Auto is written back as the derived width at once (#634): never 0.5.
        assert!(width(&harness.model()).is_some_and(|w| w != 0.5), "`auto`");

        // Two commits (Auto is written back as the derived width, so no
        // « Auto (...) » is left to type over, #634): two Undo give the start
        // back.
        harness.state.close_plot_settings();
        for _ in 0..2 {
            harness.state.dispatch(Action::Undo);
        }
        assert_eq!(width(&harness.model()), None);
        assert!(harness.state.undo_label().is_none(), "history exhausted");
    }

    /// #510 D2: on the group page Bins reach every member (all Histogram) and
    /// Width every member (all Bar); a mixed group shows neither row there.
    /// Witness: « any member » instead of « all members » shows the row of a
    /// mixed group.
    #[test]
    fn bins_and_width_are_copied_to_the_members_of_a_uniform_group() {
        let make = |kind: PlotType, mixed: bool| {
            harness(move |spec| {
                let panel = first_panel(spec);
                let mut model = panel.series[0].clone();
                panel.series.clear();
                let mut series = Vec::new();
                for _ in 0..3 {
                    model.plot_type = kind.clone();
                    series.push(model.clone());
                }
                if mixed {
                    series[2].plot_type = PlotType::Line;
                }
                panel.push_series_batch(series);
            })
        };
        let group_page = |harness: &mut Harness| {
            harness.open(PlotSettingsTab::Series, None);
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        };
        let context = stokesforge_ui_testkit::context();

        let mut histogram = make(PlotType::Histogram, false);
        group_page(&mut histogram);
        let default = histogram.model().panels[0].series[1]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut histogram, &context, &default, "25");
        let after = histogram.model();
        for member in &after.panels[0].series {
            assert_eq!(member.histogram_bins.get(), 25);
        }

        let mut bar = make(PlotType::Bar, false);
        group_page(&mut bar);
        let painted = paint_window(&context, &mut bar.state, Vec::new());
        let auto = auto_width_text(&painted).expect("Auto (...)").text.clone();
        type_in(&mut bar, &context, &auto, "0.5");
        for member in &bar.model().panels[0].series {
            assert_eq!(member.bar_width, Some(0.5));
        }

        for kind in [PlotType::Histogram, PlotType::Bar] {
            let mut mixed = make(kind, true);
            group_page(&mut mixed);
            let painted = paint_window(&context, &mut mixed.state, Vec::new());
            assert!(!is_painted(&painted, &tr!("plot-series-bins")));
            assert!(!is_painted(&painted, &tr!("plot-series-bar-width")));
            assert!(is_painted(&painted, &tr!("plot-series-axis")), "axis stays");
        }
    }

    // -- Y axis of a series (#358) ----------------------------------------

    /// A graph whose right axis is hidden (a new panel shows it as a mirror).
    fn hidden_right(spec: &mut PlotSpec) {
        first_panel(spec).right.visible = false;
    }

    fn right_visible(spec: &PlotSpec) -> bool {
        spec.panels[0].right.visible
    }

    /// Clicking "Right" attaches the series to the right axis and shows it, in
    /// one history entry: a single Undo gives back the left axis **and** the
    /// hidden right axis.
    #[test]
    fn choosing_the_right_axis_shows_it_in_one_history_entry() {
        let mut harness = harness(hidden_right);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        assert!(!right_visible(&original));
        assert_eq!(original.panels[0].series[0].axis, SeriesAxis::Left);
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        let after = harness.model();
        assert_eq!(after.panels[0].series[0].axis, SeriesAxis::Right);
        assert!(right_visible(&after), "the right axis is shown");
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
        assert!(!right_visible(&harness.model()));
    }

    /// Going back to "Left" hides nothing.
    #[test]
    fn going_back_to_left_keeps_the_right_axis_shown() {
        let mut harness = harness(|spec| {
            hidden_right(spec);
            first_panel(spec).set_series_axis(0, SeriesAxis::Right);
        });
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axis-left"));
        let after = harness.model();
        assert_eq!(after.panels[0].series[0].axis, SeriesAxis::Left);
        assert!(right_visible(&after));
    }

    /// An overlaid layer: the field is painted, grayed out, with its reason;
    /// a click on "Right" changes nothing.
    #[test]
    fn the_axis_field_is_disabled_with_its_reason_on_an_overlaid_layer() {
        let mut harness = harness(|spec| {
            let base = first_panel(spec).clone();
            let mut layer =
                PanelSpec::overlay_on(&base, stokesforge_plot::OverlaySpec::new(true, true));
            layer.series.push(base.series[0].clone());
            spec.panels = stokesforge_plot::Panels::new(vec![base, layer]);
        });
        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        let context = stokesforge_ui_testkit::context();
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let original = harness.model();
        let reason = tr!("plot-series-axis", "disabled");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-axis")));
        assert!(
            !is_painted(&painted, &reason),
            "witness: without hovering, no explanation"
        );
        let pos = text_exact(&painted, &tr!("plot-axis-right")).center;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen = texts(&image(
                &context,
                vec![egui::Event::PointerMoved(pos)],
                |ui| run_window(ui.ctx(), &mut harness.state, &mut None),
            ));
        }
        assert!(is_painted(&seen, &reason), "hovering says why");
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        assert_eq!(harness.model(), original, "nothing changes");
    }

    /// #510 D1: on the group page the axis is copied to every member of the
    /// group (through `set_series_axis`), and the right axis is shown.
    /// Witness: the axis applied to the first member only.
    #[test]
    fn the_axis_is_copied_to_the_whole_group() {
        let mut harness = harness(|spec| {
            hidden_right(spec);
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone(), model]);
        });
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        let after = harness.model();
        assert!(after.panels[0]
            .series
            .iter()
            .all(|s| s.axis == SeriesAxis::Right));
        assert!(right_visible(&after));
    }

    /// S-F7: the first Escape gives the field its value back (the dialog stays open),
    /// the next one is the dialog's Cancel.
    #[test]
    fn escape_gives_back_the_value_then_cancels_the_dialog() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "2.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("9".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(
            harness.state.plot_settings().is_some(),
            "first Escape: the dialog stays"
        );
        assert_eq!(harness.draft().panels[0].series[0].line.width, 2.5);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, "2.5"),
            "the value is given back to the field"
        );

        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        assert!(
            harness.state.plot_settings().is_none(),
            "second Escape: Cancel"
        );
    }

    /// A graph whose legend text is a custom template `#ln`, on its Legend tab.
    fn custom_template_harness() -> Harness {
        let mut harness = harness(|spec| {
            let text = &mut first_panel(spec).legend.text;
            text.from = stokesforge_plot::LegendTextFrom::Custom;
            text.template = "#ln".to_owned();
        });
        harness.open(PlotSettingsTab::Legend, None);
        harness
    }

    /// #502, S-F7: Escape in the Legend tab's template field gives the old
    /// template back and the dialog stays open. Witness: a field that keeps
    /// what was typed (plain text edit) leaves `zzz` in the draft.
    #[test]
    fn escape_gives_back_the_legend_template() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("zzz".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(harness.state.plot_settings().is_some(), "dialog stays open");
        assert_eq!(harness.draft().panels[0].legend.text.template, "#ln");
    }

    /// #502, S-N3: Enter in the template field commits it and does not close
    /// Graph Properties. Witness: an Enter that is not consumed closes it.
    #[test]
    fn enter_in_the_legend_template_commits_and_keeps_the_window_open() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("zzz".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(harness.state.plot_settings().is_some(), "dialog stays open");
        assert!(harness.draft().panels[0]
            .legend
            .text
            .template
            .contains("zzz"));
    }

    /// #502, S-T3: a template that cannot be read says why once the field is
    /// left, not while typing. Witness: dropping the issue on the field.
    #[test]
    fn a_broken_legend_template_is_red_once_left() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        let center = focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("#(".into())],
        );
        let message = super::legend_template_issue("#(").expect("the template is broken");
        let hovered = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        assert!(
            hovered.iter().all(|t| !t.text.contains(&message)),
            "no red bubble from the draft while typing"
        );
        click_label(&context, &mut harness.state, &tr!("plot-legend-text-from"));
        paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        let painted = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        assert!(
            painted.iter().any(|t| t.text.contains(&message)),
            "the bubble says why: {message}"
        );
        assert!(harness.draft().panels[0]
            .legend
            .text
            .template
            .contains("#("));
    }

    /// Enter in a Graph Properties number field (S-N3): commits the field into
    /// the model, the window stays open; a second Enter with no field focused
    /// is the dialog's OK and keeps the change.
    #[test]
    fn enter_in_a_number_field_commits_and_keeps_the_window_open() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Graph, None);
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "13.8289", "10");
        assert!(harness.state.plot_settings().is_some(), "(b) window open");
        assert!(
            (harness.model().frame_widths[0] - 283.46).abs() < 0.01,
            "(a, c)"
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        // Pre-existing (dialogs.rs, not touched by #398): Enter with no field
        // focused is the dialog's OK; the change is kept, not lost.
        assert!(harness.state.plot_settings().is_none());
        assert!((harness.model().frame_widths[0] - 283.46).abs() < 0.01);
    }

    /// Hovering is enough (#235): without focus, a notch on the list field goes to
    /// the next proposed value.
    #[test]
    fn the_wheel_on_hover_without_focus_follows_the_list() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let center = text_exact(&painted, "2.5").center;
        one_frame(
            &context,
            &mut harness.state,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, 1.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        one_frame(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.draft().panels[0].series[0].line.width, 3.0);
    }

    /// Doc of [`plot_settings_window`]: a checkbox commits right
    /// away, on click.
    #[test]
    fn a_checkbox_commits_on_click() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let before = harness.model().panels[0].legend.visible;
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.model().panels[0].legend.visible, before);
        click_label(&context, &mut harness.state, &tr!("plot-legend-show"));
        assert_eq!(harness.model().panels[0].legend.visible, !before);
    }

    /// A graph whose first layer has `groups` series groups of two series
    /// each (the columns have no x', no comment).
    fn grouped(groups: u32) -> Harness {
        harness(|spec| {
            let panel = first_panel(spec);
            let template = panel.series[0].clone();
            panel.series.clear();
            for group in 1..=groups {
                for _ in 0..2 {
                    let mut series = template.clone();
                    series.group = Some(group);
                    panel.series.push(series);
                }
            }
        })
    }

    /// A layer of `grouped(2)` whose bar carries the groups `on_bar`.
    fn with_bar(on_bar: &[u32]) -> Harness {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let mut harness = grouped(2);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            visible: true,
            segments: on_bar.iter().map(|g| ColorBarSegment::new(*g)).collect(),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness
    }

    /// Room taken by the bar's Font and Font size rows (#614), which pushed
    /// the section up: every scroll that looks at the Groups block adds it.
    const BAR_TEXT_ROWS: f32 = 70.0;

    /// The texts of the Legend tab scrolled `up` points above its bottom, on
    /// a layer of `grouped(2)` with `on_bar` ticked. The window is short: at
    /// the bottom the Look block is in view, 100 points up the Groups table
    /// (the Look block then leaves).
    fn bar_page(on_bar: &[u32], up: f32) -> (egui::Context, Harness, Vec<Text>) {
        let context = stokesforge_ui_testkit::context();
        let mut harness = with_bar(on_bar);
        harness.open(PlotSettingsTab::Legend, None);
        scroll_page(&context, &mut harness, -1000.0);
        if up > 0.0 {
            scroll_page(&context, &mut harness, up + BAR_TEXT_ROWS);
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        (context, harness, painted)
    }

    /// #510: a layer of two groups whose bar carries `ranges` (group, from,
    /// to), drawn or not, chained or not; the Legend tab scrolled to the bar.
    fn preview_page(shown: bool, chain: bool, ranges: &[(u32, f64, f64)]) -> Vec<Text> {
        preview_page_ticks(
            shown,
            chain,
            stokesforge_plot::ColorBarTicks::default(),
            ranges,
        )
    }

    /// [`preview_page`] with the bar's « Ticks » setting.
    fn preview_page_ticks(
        shown: bool,
        chain: bool,
        ticks: stokesforge_plot::ColorBarTicks,
        ranges: &[(u32, f64, f64)],
    ) -> Vec<Text> {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let context = stokesforge_ui_testkit::context();
        let mut harness = grouped(2);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            visible: shown,
            chain,
            ticks,
            segments: ranges
                .iter()
                .map(|&(group, from, to)| ColorBarSegment {
                    from: Some(from),
                    to: Some(to),
                    ..ColorBarSegment::new(group)
                })
                .collect(),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        scroll_page(&context, &mut harness, -1000.0);
        scroll_page(&context, &mut harness, 100.0 + BAR_TEXT_ROWS);
        paint_window(&context, &mut harness.state, Vec::new())
    }

    /// The topmost text `wanted` (the preview sits above the range fields,
    /// which show the same numbers).
    fn topmost(texts: &[Text], wanted: &str) -> Option<egui::Pos2> {
        texts
            .iter()
            .filter(|t| t.text == wanted)
            .map(|t| t.center)
            .min_by(|a, b| a.y.total_cmp(&b.y))
    }

    /// #510: the preview of the bar sits under « Show color bar », only with
    /// a shown bar and a group on it. Witness: drawn anyway (the end values
    /// are painted by the preview alone when the fields are greyed or absent).
    #[test]
    fn the_color_bar_preview_needs_a_shown_bar_with_a_group() {
        let ranges = [(1, 10.0, 40.0), (2, 50.0, 60.0)];
        let painted = preview_page(true, false, &ranges);
        // Preview value labels sit above the group table's first row.
        let groups_title = text_exact(&painted, &tr!("plot-color-bar-groups-section")).center;
        assert!(topmost(&painted, "40").is_some_and(|p| p.y < groups_title.y));
        let painted = preview_page(false, false, &ranges);
        assert!(topmost(&painted, "40").is_none());
        let painted = preview_page(true, false, &[]);
        assert!(topmost(&painted, "40").is_none());
    }

    /// #510: two groups on the bar, unchained: two segments, the first three
    /// times wider, the labels 10, 40, 50, 60. Witness: equal widths put 40
    /// at the middle of the strip.
    #[test]
    fn the_color_bar_preview_sizes_segments_by_their_ranges() {
        let painted = preview_page(true, false, &[(1, 10.0, 40.0), (2, 50.0, 60.0)]);
        let at = |text: &str| topmost(&painted, text).unwrap().x;
        let (first, second) = (at("40") - at("10"), at("60") - at("50"));
        assert!(first > 2.0 * second, "{first} against {second}");
        assert!(at("40") < at("50"));
    }

    /// #510: chained, the segments follow each other on one scale: 10-40
    /// then 50-100 is drawn 10-40 then 40-90, the break carrying one label
    /// and the end 90, a number no field holds. Witness: chain ignored
    /// paints 50 and 100 instead of 90.
    #[test]
    fn the_color_bar_preview_follows_the_chain() {
        let ranges = [(1, 10.0, 40.0), (2, 50.0, 100.0)];
        let chained = preview_page(true, true, &ranges);
        assert!(topmost(&chained, "90").is_some());
        let unchained = preview_page(true, false, &ranges);
        assert!(topmost(&unchained, "90").is_none());
        assert!(topmost(&unchained, "100").is_some());
    }

    /// #510 trial (510-9): the preview draws the ticks the bar draws, so with
    /// « Automatic » it shows the intermediate graduations of 0-100, and with
    /// « Ends and breaks » only 0 and 100. Witness: the preview forcing the
    /// ends and breaks whatever the setting.
    #[test]
    fn the_color_bar_preview_draws_the_ticks_of_the_bar() {
        use stokesforge_plot::ColorBarTicks;
        let inner = |painted: &[Text]| {
            ["20", "25", "40", "50", "60", "75", "80"]
                .iter()
                .any(|value| topmost(painted, value).is_some())
        };
        let auto = preview_page_ticks(true, false, ColorBarTicks::Auto, &[(1, 0.0, 100.0)]);
        assert!(inner(&auto), "automatic ticks are previewed");
        let ends = preview_page_ticks(true, false, ColorBarTicks::Breaks, &[(1, 0.0, 100.0)]);
        assert!(!inner(&ends), "ends and breaks only");
    }

    /// The segments of the draft bar, as group numbers.
    fn draft_bar_groups(harness: &Harness) -> Vec<u32> {
        let mut spec = harness.draft();
        first_panel(&mut spec)
            .color_bar
            .as_ref()
            .map(|bar| bar.segments.iter().map(|s| s.group).collect())
            .unwrap_or_default()
    }

    /// Types `text` into the field under `pos`, then leaves it: Enter for a
    /// number field, a click on `elsewhere` for a text field (whose Enter is
    /// also the dialog's OK).
    fn type_at(
        context: &egui::Context,
        harness: &mut Harness,
        pos: egui::Pos2,
        text: &str,
        elsewhere: Option<egui::Pos2>,
    ) {
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(text.into())],
        );
        match elsewhere {
            None => one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]),
            Some(away) => click(context, away, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            }),
        }
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// The « Auto » hints of the range fields of the Groups table (the ones
    /// on the row of a group), top to bottom then left to right.
    fn range_hints(painted: &[Text]) -> Vec<egui::Pos2> {
        let auto = tr!("common-auto");
        let mut hints: Vec<egui::Pos2> = painted
            .iter()
            .filter(|t| t.text == auto)
            .map(|t| t.center)
            .filter(|at| {
                painted
                    .iter()
                    .any(|t| t.text.starts_with("Group ") && (t.center.y - at.y).abs() < 6.0)
            })
            .collect();
        hints.sort_by(|a, b| {
            (a.y.round() as i32, a.x.round() as i32).cmp(&(b.y.round() as i32, b.x.round() as i32))
        });
        hints
    }

    /// #510: the Groups table ticks a group onto the bar (the group gets a
    /// gradient in the same edit) and off again. Witness: a tick handler that
    /// skips `put_group_on_bar` leaves no segment, no gradient.
    #[test]
    fn ticking_a_group_in_the_table_puts_it_on_the_bar_and_takes_it_off() {
        let (context, mut harness, _) = bar_page(&[], 100.0);
        assert!(draft_bar_groups(&harness).is_empty());
        click_label(&context, &mut harness.state, "Group 1");
        assert_eq!(draft_bar_groups(&harness), [1]);
        let mut spec = harness.draft();
        assert!(
            first_panel(&mut spec).group_gradient(1).is_some(),
            "a gradient is given in the same edit"
        );
        click_label(&context, &mut harness.state, "Group 1");
        assert!(draft_bar_groups(&harness).is_empty());
    }

    /// #510: a From typed on a ticked row reaches its segment; the range of
    /// an unticked row is disabled (a click there takes no typing). Witness:
    /// the range enabled on unticked rows paints the typed text.
    #[test]
    fn the_range_of_a_ticked_row_is_typed_and_that_of_an_unticked_row_is_disabled() {
        let (context, mut harness, painted) = bar_page(&[1], 100.0);
        let hints = range_hints(&painted);
        assert_eq!(hints.len(), 4, "From and to of two rows");
        // Row 2 is not on the bar: typing there goes nowhere.
        click(&context, hints[2], egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("7".into())],
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, "7"), "disabled: no typing");
        // Row 1 is: the value reaches the segment of group 1.
        type_at(&context, &mut harness, hints[0], "3", None);
        let mut spec = harness.draft();
        let bar = first_panel(&mut spec).color_bar.clone().unwrap();
        assert_eq!(bar.segments.len(), 1);
        assert_eq!(bar.segments[0].from, Some(3.0));
        assert_eq!(bar.segments[0].to, None);
    }

    /// #510: the Breaks block exists with two groups on the bar or more:
    /// one row named by its two neighbours, its label kept by the left
    /// group, and the chain box inside it. Absent with 0 or 1 group.
    /// Witnesses: the block shown with one group, or the label written to
    /// the right group, fails.
    #[test]
    fn the_breaks_block_is_for_two_groups_on_the_bar() {
        let heading = tr!("plot-color-bar-breaks-section");
        let named = tr!(
            "plot-color-bar-break-between",
            left = "Group 1",
            right = "Group 2"
        );
        for on_bar in [&[][..], &[1][..]] {
            let (_, _, painted) = bar_page(on_bar, 100.0);
            assert!(!is_painted(&painted, &heading), "{on_bar:?}");
            assert!(!is_painted(&painted, &tr!("plot-color-bar-chain")));
            assert!(!is_painted(&painted, &tr!("plot-color-bar-group-break")));
        }
        let (context, mut harness, painted) = bar_page(&[1, 2], 100.0);
        assert!(is_painted(&painted, &heading));
        assert!(is_painted(&painted, &named), "named by its neighbours");
        assert!(is_painted(&painted, &tr!("plot-color-bar-chain")));
        let label = text_exact(&painted, &tr!("plot-color-bar-group-break")).center;
        let away = text_exact(&painted, &tr!("plot-color-bar-breaks-section")).center;
        type_at(
            &context,
            &mut harness,
            label + egui::vec2(60.0, 0.0),
            "k",
            Some(away),
        );
        let mut spec = harness.draft();
        let bar = first_panel(&mut spec).color_bar.clone().unwrap();
        assert_eq!(bar.segments[0].label, "k", "kept by the left group");
        assert_eq!(bar.segments[1].label, "");
    }

    /// #510: the four blocks follow one another: Groups, Breaks (when
    /// shown), Value, Look. Witness: two blocks swapped fails.
    #[test]
    fn the_sub_headings_of_the_color_bar_follow_one_another() {
        let order = |painted: &[Text], keys: &[&String]| {
            let ys: Vec<f32> = keys
                .iter()
                .map(|key| text_exact(painted, key).center.y)
                .collect();
            assert!(
                ys.windows(2).all(|pair| pair[0] < pair[1]),
                "{keys:?} {ys:?}"
            );
        };
        let groups = &tr!("plot-color-bar-groups-section");
        let breaks = &tr!("plot-color-bar-breaks-section");
        let value = &tr!("plot-color-bar-value-section");
        let look = &tr!("plot-color-bar-look-section");
        let (_, _, painted) = bar_page(&[1, 2], 100.0);
        order(&painted, &[groups, breaks, value]);
        // At the bottom the Font and Size rows push Breaks out of view.
        let (_, _, painted) = bar_page(&[1, 2], 0.0);
        order(&painted, &[value, look]);
        // Without a second group the block is gone, the others keep order.
        let (_, _, painted) = bar_page(&[1], 100.0);
        order(&painted, &[groups, value]);
        let (_, _, painted) = bar_page(&[1], 0.0);
        order(&painted, &[value, look]);
    }

    /// #614: a size typed in the Color bar section is the bar's own, the
    /// legend keeps its size, and the empty field reads the legend's size.
    /// Witness: a row writing the legend font changes the legend's 18.
    #[test]
    fn a_typed_color_bar_size_writes_the_bar_font_only() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.legend.font.size = Some(18.0);
            panel.color_bar = Some(stokesforge_plot::ColorBarSpec {
                visible: true,
                segments: vec![stokesforge_plot::ColorBarSegment::new(1)],
                ..Default::default()
            });
        });
        harness.open(PlotSettingsTab::Legend, None);
        scroll_page(&context, &mut harness, -1000.0);
        type_into(&context, &mut harness, "18 (auto)", "30");
        let model = harness.model();
        let panel = &model.panels[0];
        assert_eq!(panel.color_bar.as_ref().unwrap().font.size, Some(30.0));
        assert_eq!(panel.legend.font.size, Some(18.0));
    }

    /// #510: no group in the layer: one dimmed line says so.
    #[test]
    fn a_layer_without_groups_says_so_in_the_color_bar_section() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness_without_groups_on_a_bar();
        harness.open(PlotSettingsTab::Legend, None);
        scroll_page(&context, &mut harness, -1000.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(
            &painted,
            &tr!("plot-color-bar-no-series-groups")
        ));
        assert!(!is_painted(&painted, &tr!("plot-color-bar-breaks-section")));
    }

    /// A layer with a visible bar and no series group.
    fn harness_without_groups_on_a_bar() -> Harness {
        let mut harness = harness(|spec| {
            first_panel(spec).color_bar = Some(stokesforge_plot::ColorBarSpec {
                visible: true,
                ..Default::default()
            });
        });
        harness.open(PlotSettingsTab::Legend, None);
        harness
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

    /// #499: the section opens by itself when the layer's bar is shown, and
    /// the bar's double-click opens the Legend tab with it unfolded. Witness:
    /// a section folded over a shown bar, or a request that opens another tab
    /// or stays pending, fails.
    #[test]
    fn the_color_bar_section_opens_when_the_bar_is_shown() {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let context = stokesforge_ui_testkit::context();
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            segments: vec![ColorBarSegment::new(1)],
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        scroll_page(&context, &mut harness, -1000.0);
        scroll_page(&context, &mut harness, BAR_TEXT_ROWS);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-color-bar-show")));
        assert_eq!(PlotSettingsTab::ALL.len(), 5);
    }

    /// #499: the curves left without a value are reported, in the plural the
    /// language asks for. Witness: counting nothing hides the line.
    #[test]
    fn the_color_bar_tab_counts_the_curves_without_a_value() {
        let context = stokesforge_ui_testkit::context();
        let line = tr!("plot-color-bar-no-value", count = 2);
        for (on_bar, reported) in [(true, true), (false, false)] {
            let mut harness = grouped(1);
            let mut spec = harness.model();
            first_panel(&mut spec).color_bar = Some(stokesforge_plot::ColorBarSpec {
                segments: if on_bar {
                    vec![stokesforge_plot::ColorBarSegment::new(1)]
                } else {
                    Vec::new()
                },
                ..Default::default()
            });
            harness.state.dispatch(Action::SetPlotSpec {
                graph: harness.graph,
                spec,
            });
            harness.open(PlotSettingsTab::Legend, None);
            scroll_page(&context, &mut harness, -1000.0);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(is_painted(&painted, &line), reported, "{line}");
        }
        assert_ne!(
            tr!("plot-color-bar-no-value", count = 1),
            line,
            "the singular reads differently"
        );
    }

    /// #499: below the frame the bar is horizontal and the Orientation choice
    /// is greyed; in a corner it is free. Witness: a choice that stays enabled
    /// below lets the click through.
    #[test]
    fn the_color_bar_orientation_is_greyed_when_the_place_forces_it() {
        use stokesforge_plot::{ColorBarOrientation, ColorBarPosition, ColorBarSpec};
        let forced = |position, anchor| {
            super::super::color_bar_settings::forced_orientation(&ColorBarSpec {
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

        let context = stokesforge_ui_testkit::context();
        for (position, free) in [
            (ColorBarPosition::Below, false),
            (ColorBarPosition::TopLeft, true),
        ] {
            let mut harness = grouped(1);
            let mut spec = harness.model();
            first_panel(&mut spec).color_bar = Some(ColorBarSpec {
                // No group block: the Orientation row stays in the window.
                segments: Vec::new(),
                position: position.clone(),
                ..ColorBarSpec::default()
            });
            harness.state.dispatch(Action::SetPlotSpec {
                graph: harness.graph,
                spec,
            });
            harness.open(PlotSettingsTab::Legend, None);
            scroll_page(&context, &mut harness, -1000.0);
            click_label(
                &context,
                &mut harness.state,
                &tr!("plot-color-bar-orientation-vertical"),
            );
            let orientation = harness.model().panels[0]
                .color_bar
                .as_ref()
                .unwrap()
                .orientation
                .clone();
            assert_eq!(
                orientation == ColorBarOrientation::Vertical,
                free,
                "{position:?}"
            );
        }
    }

    /// #499: choosing a Position after the bar was dragged takes effect (the
    /// dragged anchor is dropped). Witness: keeping the anchor leaves the bar
    /// where it was dragged.
    #[test]
    fn choosing_a_color_bar_position_drops_the_dragged_anchor() {
        use stokesforge_plot::{ColorBarPosition, ColorBarSpec, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            segments: Vec::new(),
            position: ColorBarPosition::Below,
            anchor: Some(TextAnchor::new(1.0, 2.0)),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        scroll_page(&context, &mut harness, -1000.0);
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-color-bar-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-legend-top-left")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        let bar = model.panels[0].color_bar.as_ref().unwrap();
        assert_eq!(bar.position, ColorBarPosition::TopLeft);
        assert!(bar.anchor.is_none());
    }

    /// #507: choosing a Position after the legend was dragged takes effect
    /// (the list shows « Dragged », and the anchor is dropped). Witness: a tab
    /// that sets the corner without `set_position` leaves the anchor, which
    /// wins, so the legend stays where it was dragged.
    #[test]
    fn choosing_a_legend_position_drops_the_dragged_anchor() {
        use stokesforge_plot::{LegendOffset, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).legend.legacy_anchor = Some(TextAnchor::new(0.3, 0.4));
        first_panel(&mut spec).legend.offset = Some(LegendOffset {
            corner: LegendPosition::TopRight,
            x: 5.0,
            y: 6.0,
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-legend-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-legend-bottom-left")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let legend = harness.model().panels[0].legend.clone();
        assert_eq!(legend.position, LegendPosition::BottomLeft);
        // The dragged place is gone, both kinds (#663).
        assert_eq!(legend.legacy_anchor, None);
        assert_eq!(legend.offset, None);
    }

    /// #507: the « Show frame » box of the Legend tab reaches the spec.
    /// Witness: a box bound to nothing leaves the frame on.
    #[test]
    fn unticking_show_frame_hides_the_legend_frame() {
        let mut harness = grouped(1);
        assert!(harness.model().panels[0].legend.frame);
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let painted = click_label(&context, &mut harness.state, &tr!("plot-legend-frame-show"));
        assert!(is_painted(&painted, &tr!("plot-legend-frame-width")));
        harness.state.close_plot_settings();
        assert!(!harness.model().panels[0].legend.frame);
    }

    /// #499: a dragged bar shows « Dragged » in Position, and choosing the
    /// place it already names (Below the frame) brings it back. Witness: the
    /// list showed « Below the frame » and picking it changed nothing.
    #[test]
    fn choosing_the_same_color_bar_position_after_a_drag_brings_it_back() {
        use stokesforge_plot::{ColorBarPosition, ColorBarSpec, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            segments: Vec::new(),
            position: ColorBarPosition::Below,
            anchor: Some(TextAnchor::new(1.0, 2.0)),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        scroll_page(&context, &mut harness, -1000.0);
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-color-bar-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-color-bar-position-below")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        let bar = model.panels[0].color_bar.as_ref().unwrap();
        assert_eq!(bar.position, ColorBarPosition::Below);
        assert!(bar.anchor.is_none());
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

    // -- The series tab -------------------------------------------------------

    /// Opens the dropdown list whose displayed text is `displayed`, in
    /// the open tab; returns the texts painted with the list open and the position
    /// of the closed button.
    fn open_list(
        context: &egui::Context,
        state: &mut AppState,
        displayed: &str,
    ) -> (Vec<Text>, egui::Pos2) {
        let painted = paint_window(context, state, Vec::new());
        let button = text_exact(&painted, displayed).center;
        click(context, button, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        (paint_window(context, state, Vec::new()), button)
    }

    /// Each dropdown list of the properties offers **all** its
    /// known variants (the unknown type never, see [`series_curve_editor`]), and
    /// a choice in it is committed right away.
    #[test]
    fn each_dropdown_list_offers_all_its_variants() {
        type Reader = fn(&PlotSpec) -> String;
        let cases: [(PlotSettingsTab, String, Vec<String>, String, Reader); 4] = [
            (
                PlotSettingsTab::Series,
                plot_type_label(&PlotType::Scatter),
                known_types().iter().map(plot_type_label).collect(),
                plot_type_label(&PlotType::Bar),
                |s| format!("{:?}", s.panels[0].series[0].plot_type),
            ),
            (
                PlotSettingsTab::Series,
                line_style_label(LineStyle::Solid),
                styles().into_iter().map(line_style_label).collect(),
                line_style_label(LineStyle::Dash),
                |s| format!("{:?}", s.panels[0].series[0].line.style),
            ),
            (
                PlotSettingsTab::Series,
                symbol_shape_label(SymbolShape::Circle),
                symbol_shapes()
                    .into_iter()
                    .map(symbol_shape_label)
                    .collect(),
                symbol_shape_label(SymbolShape::Diamond),
                |s| format!("{:?}", s.panels[0].series[0].symbol.shape),
            ),
            (
                PlotSettingsTab::Legend,
                legend_position_label(LegendPosition::TopRight),
                positions().into_iter().map(legend_position_label).collect(),
                legend_position_label(LegendPosition::BottomLeft),
                |s| format!("{:?}", s.panels[0].legend.position),
            ),
        ];
        let expected_values = ["Bar", "Dash", "Diamond", "BottomLeft"];
        for ((tab, displayed, offered, choice, read), expected) in
            cases.into_iter().zip(expected_values)
        {
            let mut harness = harness(|spec| {
                let panel = first_panel(spec);
                panel.series[0].plot_type = PlotType::Scatter;
                panel.series[0].line.style = LineStyle::Solid;
                panel.series[0].symbol.shape = SymbolShape::Circle;
                panel.legend.position = LegendPosition::TopRight;
            });
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            let (painted, button) = open_list(&context, &mut harness.state, &displayed);
            for offer in &offered {
                assert!(
                    painted
                        .iter()
                        .any(|t| &t.text == offer && t.center != button),
                    "{displayed:?}: {offer:?} absent from the open list"
                );
            }
            assert!(!is_painted(&painted, &plot_type_label(&unknown())));
            assert_ne!(read(&harness.model()), expected, "witness: not chosen yet");
            let pos = text_exact(&painted, &choice).center;
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            assert_eq!(
                read(&harness.model()),
                expected,
                "{displayed:?}: choice committed"
            );
        }
    }

    /// C5 (`guide-de-correction-robustesse.md` §F3): a series of an unknown
    /// type (newer version) shows it read-only, without a dropdown
    /// list — nothing knows how to rebuild it —, and the rest of the series
    /// stays editable.
    #[test]
    fn an_unknown_plot_type_is_shown_read_only() {
        let mut harness = harness(|spec| first_panel(spec).series[0].plot_type = unknown());
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-type-unknown")));
        assert!(!is_painted(&painted, &plot_type_label(&unknown())));
        // No type list: no known type label is painted
        // (except "Line", which is also the title of the line section).
        let section = tr!("plot-series-line-section");
        for known in known_types() {
            let label = plot_type_label(&known);
            if label != section {
                assert!(!is_painted(&painted, &label), "{known:?}");
            }
        }
        assert!(is_painted(&painted, &tr!("plot-series-show-in-legend")));
        let painted = click_label(
            &context,
            &mut harness.state,
            &tr!("plot-series-show-in-legend"),
        );
        assert!(
            !harness.model().panels[0].series[0].show_in_legend,
            "still editable"
        );
        assert_eq!(harness.model().panels[0].series[0].plot_type, unknown());
        assert!(is_painted(&painted, &tr!("plot-series-type-unknown")));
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
                    axis,
                    computed,
                    hidden,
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

    // -- The formula reminder -------------------------------------------------

    /// Each example of the syntax reminder really compiles in Typst: a reminder
    /// that showed a wrong syntax would teach an error. The effects
    /// described are all distinct.
    #[test]
    fn each_reminder_example_compiles() {
        let fonts =
            formula::resolve_fonts(&stokesforge_render_egui::FontChoice::default()).expect("fonts");
        let rows = formula_memo_rows();
        for (source, _) in &rows {
            for example in source.split("  ") {
                let (sans, math) = fonts.clone();
                formula::compile(example, 14.0, [0, 0, 0, 255], sans, math)
                    .unwrap_or_else(|error| panic!("{example:?} does not compile: {error}"));
            }
        }
        distinct(&rows, |(_, effect)| effect.clone());
        distinct(&rows, |(source, _)| source.to_string());
    }

    /// #33, #197: the syntax reminder is not painted at rest — only the icon
    /// is, at the far right of the field — and hovering the icon shows
    /// all its rows (what is typed, what is obtained) and a footer
    /// that names Typst.
    #[test]
    fn the_formula_reminder_shows_on_icon_hover() {
        let context = stokesforge_ui_testkit::context();
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let icon = std::cell::Cell::new(egui::Rect::NOTHING);
        let field = std::cell::Cell::new(egui::Rect::NOTHING);
        let mut text = String::new();
        let mut paint = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                field.set(ui.text_edit_singleline(&mut text).rect);
                icon.set(hover_help_for_test(ui));
            });
        };
        let painted = texts(&image(&context, Vec::new(), &mut paint));
        let footer = tr!("plot-math-footer", url = "typst.app/docs/reference/math");
        for (source, effect) in formula_memo_rows() {
            assert!(!is_painted(&painted, source), "at rest: {source:?} painted");
            assert!(!is_painted(&painted, &effect));
        }
        assert!(!is_painted(&painted, &footer));
        assert!(
            icon.get().left() >= field.get().right(),
            "the icon is to the right of the field: {:?} vs {:?}",
            icon.get(),
            field.get()
        );

        let hover = vec![egui::Event::PointerMoved(icon.get().center())];
        let mut painted = Vec::new();
        for _ in 0..4 {
            painted = texts(&image(&context, hover.clone(), &mut paint));
        }
        for (source, effect) in formula_memo_rows() {
            assert!(is_painted(&painted, source), "hovered: {source:?} absent");
            assert!(is_painted(&painted, &effect), "hovered: {effect:?} absent");
        }
        assert!(is_painted(&painted, &footer));
        assert!(footer.contains("Typst"), "the reminder names Typst");
        // #501: the variables, one line each, built from the one table.
        for (names, gives) in stokesforge_app_state::figure_texts::variable_help_rows() {
            assert!(is_painted(&painted, &names), "variables: {names:?} absent");
            assert!(is_painted(&painted, &gives), "variables: {gives:?} absent");
        }
    }

    /// Paints the formula help icon and returns its rectangle.
    fn hover_help_for_test(ui: &mut egui::Ui) -> egui::Rect {
        let before = ui.cursor().min;
        formula_help(ui, "", false);
        egui::Rect::from_min_max(before, ui.min_rect().max)
    }

    /// W6 (#148): width taken by the formula help next to a field, in a given
    /// state of the preference and with a given `hint` of the field.
    fn formula_help_width(hidden: bool, hint: &str) -> f32 {
        let context = stokesforge_ui_testkit::context();
        let mut width = 0.0;
        image(&context, Vec::new(), |ui| {
            ui.horizontal(|ui| {
                let before = ui.cursor().min.x;
                formula_help(ui, hint, hidden);
                width = ui.cursor().min.x - before;
            });
        });
        width
    }

    /// W6: hidden, the formula syntax icon disappears; if it also carried the
    /// field's own hint, a plain "?" keeps it reachable.
    #[test]
    fn the_formula_help_icon_disappears_when_the_preference_is_off() {
        assert!(formula_help_width(false, "") > 0.0, "shown: the icon");
        assert_eq!(formula_help_width(true, ""), 0.0, "hidden: nothing");
        assert!(
            formula_help_width(true, "Hint of the field") > 0.0,
            "hidden but the field has a hint: a plain \"?\""
        );
    }

    /// The window hands the preference to the fields it paints.
    #[test]
    fn the_window_publishes_the_formula_help_preference() {
        let context = stokesforge_ui_testkit::context();
        let mut h = harness(|_| {});
        h.open(PlotSettingsTab::Graph, None);
        let hidden = |context: &egui::Context| {
            context.data(|data| data.get_temp::<bool>(egui::Id::new(FORMULA_HELP_HIDDEN)))
        };
        paint_window(&context, &mut h.state, Vec::new());
        assert_eq!(hidden(&context), Some(false));
        h.state.dispatch(Action::SetShowFormulaHelp(false));
        paint_window(&context, &mut h.state, Vec::new());
        assert_eq!(hidden(&context), Some(true));
    }

    // -- The choice labels ----------------------------------------------------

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

    // -- The metadata of a column -------------------------------------------

    /// A column with file metadata: a section, two key / value
    /// rows, a row without a key.
    fn harness_with_metadata(long_name: &str) -> (Session, AppState, NodeId) {
        let mut project = Project::new("Metadata").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let column = project
            .add_column(sheet, None, None, Column::from_f64(&[1.0]))
            .unwrap();
        let line = |key: &str, value: &str| MetaLine {
            key: key.into(),
            value: value.into(),
        };
        project
            .set_column_meta(
                column,
                ColumnMeta {
                    long_name: long_name.into(),
                    original_header: vec![line("Original units", "nm")],
                    note: "my free note".into(),
                    file_metadata: vec![
                        line("[Measurement]", ""),
                        line("XUNITS", "NANOMETERS"),
                        line("", "free text line"),
                        line("NPOINTS", "3"),
                    ],
                    ..Default::default()
                },
            )
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        (session, state, column)
    }

    fn paint_metadata(
        context: &egui::Context,
        state: &AppState,
        actions: &mut Vec<Action>,
        events: Vec<egui::Event>,
    ) -> Vec<Text> {
        for _ in 0..3 {
            image(context, Vec::new(), |ui| {
                column_metadata_window(ui.ctx(), state, actions)
            });
        }
        texts(&image(context, events, |ui| {
            column_metadata_window(ui.ctx(), state, actions)
        }))
    }

    /// Issue #5, #565: the Note window shows the key / value rows, the
    /// section in bold and the row without a key, under a title that names
    /// the column, then the Note field. Open, it asks for nothing; Escape
    /// closes it, without anything else (Enter belongs to the multi-line note,
    /// so it does not close). Closed, it paints nothing.
    #[test]
    fn the_metadata_window_shows_the_rows_and_closes() {
        let context = stokesforge_ui_testkit::context();
        for end_key in [egui::Key::Escape] {
            let (_session, mut state, column) = harness_with_metadata("Absorbance");
            let mut actions = Vec::new();
            let painted = paint_metadata(&context, &state, &mut actions, Vec::new());
            assert!(
                !is_painted(&painted, "XUNITS"),
                "closed, nothing is painted"
            );

            state.dispatch(Action::ViewColumnMetadata { column });
            let painted = paint_metadata(&context, &state, &mut actions, Vec::new());
            let title = tr!("workbook-metadata-title-named", name = "Absorbance");
            assert!(is_painted(&painted, &title), "title absent");
            // The metadata is one selectable text block (#565): its rows
            // are checked inside that block, the note is its own field.
            let block = painted
                .iter()
                .find(|t| t.text.contains("XUNITS"))
                .expect("the metadata block")
                .text
                .clone();
            for text in [
                "Original units  nm",
                "[Measurement]",
                "XUNITS",
                "NANOMETERS",
                "free text line",
                "NPOINTS",
            ] {
                assert!(block.contains(text), "{text:?} absent from {block:?}");
            }
            text_exact(&painted, "my free note");
            assert!(actions.is_empty(), "open, it asks for nothing");
            // #164: only a keyed numeric value (NPOINTS) offers the
            // "Use as x'" button; the NANOMETERS text does not.
            assert_eq!(
                painted
                    .iter()
                    .filter(|t| t.text.starts_with(&tr!("workbook-metadata-use-as-x-prime")))
                    .count(),
                1,
                "a single button: the numeric value"
            );

            // The first Escape leaves the focused Note field (its text is
            // handed over, unchanged here); the second closes the window.
            paint_metadata(&context, &state, &mut actions, vec![key(end_key)]);
            actions.clear();
            paint_metadata(&context, &state, &mut actions, vec![key(end_key)]);
            assert_eq!(
                actions.last(),
                Some(&Action::CloseColumnMetadata),
                "{end_key:?}"
            );
            // Whatever else the frame hands over is the unchanged note.
            assert!(
                actions[..actions.len() - 1].iter().all(|action| matches!(
                    action,
                    Action::SetColumnNote { note, .. } if note == "my free note"
                )),
                "{actions:?}"
            );
        }

        // Without a long name, the generic title.
        let (_session, mut state, column) = harness_with_metadata("");
        state.dispatch(Action::ViewColumnMetadata { column });
        let painted = paint_metadata(
            &stokesforge_ui_testkit::context(),
            &state,
            &mut Vec::new(),
            Vec::new(),
        );
        assert!(is_painted(&painted, &tr!("workbook-metadata-title")));
    }

    /// #670: a note still being typed when the window closes is written, then
    /// the window closes; the window keeps nothing of it afterwards. The
    /// draft sits in the window's own memory, lent to the body.
    #[test]
    fn closing_the_note_window_writes_the_note_being_typed() {
        let context = stokesforge_ui_testkit::context();
        let (_session, mut state, column) = harness_with_metadata("Absorbance");
        let mut actions = Vec::new();
        state.dispatch(Action::ViewColumnMetadata { column });
        paint_metadata(&context, &state, &mut actions, Vec::new());
        // The first Escape leaves the focused Note field.
        paint_metadata(&context, &state, &mut actions, vec![key(egui::Key::Escape)]);
        let draft_id = egui::Id::new(("stokesforge_column_note_draft", column.raw()));
        context.data_mut(|data| data.insert_temp(draft_id, "typed note".to_string()));
        actions.clear();
        paint_metadata(&context, &state, &mut actions, vec![key(egui::Key::Escape)]);
        assert_eq!(
            actions,
            vec![
                Action::SetColumnNote {
                    column,
                    note: "typed note".into()
                },
                Action::CloseColumnMetadata
            ]
        );
        assert_eq!(
            context.data(|data| data.get_temp::<String>(draft_id)),
            None,
            "nothing left in memory"
        );
    }

    // -- Error columns of a series (#360) ----------------------------------

    /// Like [`harness`], with a third column "C" in the sheet of the series;
    /// `adjust` receives the series and that column.
    fn error_harness(adjust: impl FnOnce(&mut SeriesSpec, NodeId)) -> (Harness, NodeId) {
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let sheet = project.tree().node(y).and_then(|n| n.parent()).unwrap();
        let extra = project
            .add_column(sheet, None, Some("C"), Column::from_f64(&[0.5, 0.5]))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        let mut series = SeriesSpec::new_xy(x, y);
        adjust(&mut series, extra);
        panel.series.push(series);
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut harness = Harness {
            state,
            graph,
            _session: session,
        };
        harness.open(PlotSettingsTab::Series, None);
        (harness, extra)
    }

    /// Clicks the painted text `label` just below the row `row` (the "Y error"
    /// row comes before the "X error" row, both offer the same columns, and
    /// "None" also names the group and the line style).
    fn click_below(context: &egui::Context, state: &mut AppState, row: &str, label: &str) {
        // A first click on the row label takes the focus away from the name
        // field (its `lost_focus` would commit the draft by itself and hide a
        // missing commit of the field under test).
        let painted = paint_window(context, state, Vec::new());
        click(
            context,
            text_exact(&painted, row).center,
            egui::PointerButton::Primary,
            |ui| run_window(ui.ctx(), state, &mut None),
        );
        let painted = paint_window(context, state, Vec::new());
        let top = text_exact(&painted, row).center.y;
        let pos = painted
            .iter()
            .filter(|t| t.text == label && t.center.y >= top - 1.0)
            .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
            .unwrap_or_else(|| panic!("{label} not painted below {row}"))
            .center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        paint_window(context, state, Vec::new());
    }

    /// Choosing a column in "Y error" sets it, in one history entry.
    #[test]
    fn choosing_a_y_error_column_sets_it_in_one_history_entry() {
        let (mut harness, extra) = error_harness(|_, _| {});
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        assert_eq!(original.panels[0].series[0].y_error, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-y-error")));
        assert!(is_painted(&painted, &tr!("plot-series-x-error")));
        click_below(
            &context,
            &mut harness.state,
            &tr!("plot-series-y-error"),
            "C",
        );
        let after = harness.model();
        assert_eq!(after.panels[0].series[0].y_error, Some(extra));
        assert_eq!(after.panels[0].series[0].x_error, None);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    /// "None" removes the error column.
    #[test]
    fn choosing_none_removes_the_y_error_column() {
        let (mut harness, _) = error_harness(|series, extra| series.y_error = Some(extra));
        let context = stokesforge_ui_testkit::context();
        assert!(harness.model().panels[0].series[0].y_error.is_some());
        click_below(
            &context,
            &mut harness.state,
            &tr!("plot-series-y-error"),
            &tr!("plot-series-error-none"),
        );
        assert_eq!(harness.model().panels[0].series[0].y_error, None);
    }

    /// A "row" series (#166) has no error column: the rows are not painted.
    #[test]
    fn a_row_series_has_no_error_fields() {
        let (mut harness, _) = error_harness(|series, _| series.row = Some(0));
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("plot-series-y-error")));
        assert!(!is_painted(&painted, &tr!("plot-series-x-error")));
    }
}
