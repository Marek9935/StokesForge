//! File › Preferences (#148): the application preferences window.
//!
//! Layout (#393, which replaces the decision of 2026-10-29; rule S-L9): the
//! **rubrics are horizontal tabs on top** ([`TabStripSide::Top`]) — General,
//! Display, Export, Folders — and a rubric with many settings has **vertical
//! sub-tabs at the left** of its content (Display: Interface · Object Manager ·
//! New). Pages are short, without scrolling where possible. **General** holds the language, the file caps, autosave and the
//! analysis defaults; **Display** the formula help icon, the Object Manager
//! lists and the settings of *new* workbooks and graphs; **Export** the text of
//! SVG exports, the PNG resolution and the Copy Graph formats (the order is
//! changed by dragging, `reorder_list.rs`, each format is ticked); **Folders**
//! shows where StokesForge keeps its own files (configuration folder, with Open
//! Folder and its content; recovery copies) and sets the default folders of the
//! file dialogs: Open and Save, Import, Export (`default_folders.rs` in
//! `stokesforge-app-state` holds the rule). The menus keep
//! their own entries, which set the same preferences.
//!
//! The settings apply **right away** (like the Language menu): the
//! window has nothing to validate or cancel and goes through `modal_live_settings`
//! (Close only, S-F2; interactive, so focus on the first field and size
//! per class, S-F9, S-F11). It touches neither the project nor
//! the history; the open/closed state is an interface decision of
//! `AppState`, applying the language stays with `StokesForgeApp`.

use eframe::egui;

use super::dialogs::{modal_live_settings, DialogOutcome, InteractiveSize, SizeClass};
use super::object_manager_ui::object_manager_group_label;
use stokesforge_app_state::default_folders::FolderKind;
use stokesforge_app_state::figure_texts::legend_text_from_label;
use stokesforge_app_state::file_picker::PickRequest;
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::preferences::{CopyFormat, CopyFormatEntry, ObjectManagerGroup};
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::office_module::{
    OfficeJob, OfficeModule, OfficeNotice, OfficeStatus,
};
use stokesforge_app_state::state::python_environments::PythonJob;
use stokesforge_app_state::state::{Action, AppState, PNG_EXPORT_SCALES};
use stokesforge_app_state::tr;
use stokesforge_plot::LegendTextFrom;
use stokesforge_render_svg::SvgTextMode;
use stokesforge_shared_pieces::legend_template::legend_template_field;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::form::{choice, form, ChoiceOption, Form};
use stokesforge_widgets::hover_help::help_beside;
use stokesforge_widgets::number_field::number_field;
use stokesforge_widgets::reorder_list::{move_before, reorder_move, reorder_row};
use stokesforge_widgets::tab_strip::{tab_strip, TabStripSide};
use stokesforge_widgets::theme;

/// Key of the open rubric (#724): the keys of this module are private to it.
struct PageKey;
impl Key for PageKey {
    type Value = Page;
}

/// Key of the open sub-tab of the Display rubric.
struct DisplayTabKey;
impl Key for DisplayTabKey {
    type Value = DisplayTab;
}

/// Key of the count of Python-tab requests already seen.
struct PythonRequests;
impl Key for PythonRequests {
    type Value = u64;
}

/// Key of the pass in which a page was last painted ([`page_newly_shown`]).
struct PageLastPass;
impl Key for PageLastPass {
    type Value = u64;
}

/// Key of the look at a default folder ([`folder_exists`]).
struct ProbeKey;
impl Key for ProbeKey {
    type Value = FolderProbe;
}

/// Key of the cached file names of the configuration folder.
struct ConfigFilesKey;
impl Key for ConfigFilesKey {
    type Value = (std::time::Instant, Vec<String>);
}

/// Key of the text being typed in a default folder field.
struct FolderBuffer;
impl Key for FolderBuffer {
    type Value = String;
}

/// The rubrics, in the order of #148, already delivered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    General,
    Display,
    Export,
    Folders,
    Python,
}

/// The sub-tabs of the Display rubric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum DisplayTab {
    #[default]
    Interface,
    ObjectManager,
    New,
    Graphs,
}

/// Paints the window while it is open. Returns the chosen language, if
/// any; the caller applies it and saves it.
pub(super) fn preferences_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) -> Option<Language> {
    if !state.preferences_open() {
        return None;
    }
    let mut chosen = None;
    // The open rubric and sub-tab are only a convenience of the window: neither
    // `AppState` nor the preferences file.
    let page_id = egui::Id::new("stokesforge_preferences_page");
    let display_id = egui::Id::new("stokesforge_preferences_display_tab");
    let mut page: Page = Slot::<PageKey>::get(ctx, page_id).unwrap_or_default();
    // Extensions ▸ Python Environments… opens the window on the Python tab.
    let requests_id = egui::Id::new("stokesforge_preferences_python_requests");
    let requests = state.python_tab_requests();
    let seen = Slot::<PythonRequests>::get(ctx, requests_id);
    if seen != Some(requests) {
        if seen.is_some() || requests > 0 {
            page = Page::Python;
        }
        Slot::<PythonRequests>::set(ctx, requests_id, requests);
    }
    let mut display_tab: DisplayTab =
        Slot::<DisplayTabKey>::get(ctx, display_id).unwrap_or_default();
    let outcome = modal_live_settings(
        ctx,
        // A new identifier since the rubrics moved to the left (#148, kept
        // when they moved back on top, #393): a size remembered (S-F8) for an
        // older layout must not pin this one.
        egui::Id::new("stokesforge_preferences_rubrics"),
        &tr!("preferences-title"),
        InteractiveSize::Class(SizeClass::Large),
        |ui| {
            let tabs = [
                (Page::General, tr!("preferences-general")),
                (Page::Display, tr!("preferences-display")),
                (Page::Export, tr!("preferences-export")),
                (Page::Folders, tr!("preferences-folders")),
                (Page::Python, tr!("preferences-python")),
            ];
            tab_strip(
                ui,
                TabStripSide::Top,
                &tabs,
                page,
                |picked| page = picked,
                None,
                || {},
            );
            ui.add_space(theme::SPACE_ITEM);
            match page {
                Page::General => chosen = general_page(ui, state, actions),
                Page::Display => display_page(ui, state, actions, &mut display_tab),
                Page::Export => export_page(ui, state, actions),
                Page::Folders => folders_page(ui, state, actions),
                Page::Python => python_page(ui, state, actions),
            }
        },
    );
    Slot::<PageKey>::set(ctx, page_id, page);
    Slot::<DisplayTabKey>::set(ctx, display_id, display_tab);
    if outcome != DialogOutcome::Open {
        actions.push(Action::ClosePreferences);
    }
    chosen
}

/// The abbreviation of a format, through the catalog like any interface text.
fn format_name(format: CopyFormat) -> String {
    match format {
        CopyFormat::Svg => tr!("preferences-copy-svg"),
        CopyFormat::Png => tr!("preferences-copy-png"),
        CopyFormat::Pdf => tr!("preferences-copy-pdf"),
        CopyFormat::Object => tr!("preferences-copy-object"),
    }
}

fn general_page(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
) -> Option<Language> {
    let mut chosen = None;
    let mut low_r2 = state.analysis_low_r2_dialog();
    let before = low_r2;
    let mut length_unit = state.length_unit();
    let length_unit_before = length_unit;
    let mut max_file_mb = state.max_file_mb();
    let max_file_before = max_file_mb;
    let mut max_cells_m = state.max_cells_m();
    let max_cells_before = max_cells_m;
    let mut autosave = state.autosave_enabled();
    let autosave_before = autosave;
    let mut autosave_minutes = state.autosave_minutes();
    let autosave_minutes_before = autosave_minutes;
    form(ui, "preferences", |rows| {
        // No section title: the rubric already says "General", and a second label
        // with the same text would make the rubric ambiguous (kittest, screen readers).
        rows.row(tr!("menu-language"), |ui| {
            let mut language = i18n::language();
            let options = [Language::English, Language::French]
                .map(|language| ChoiceOption::new(language, language.native_name()));
            if choice(ui, "preferences_language", &mut language, &options) {
                chosen = Some(language);
            }
        });
        // The unit of the size of a graph (#394); the file keeps points.
        rows.row(tr!("preferences-length-unit"), |ui| {
            choice(
                ui,
                "preferences_length_unit",
                &mut length_unit,
                &[
                    ChoiceOption::new(LengthUnit::Cm, tr!("preferences-length-unit-cm")),
                    ChoiceOption::new(LengthUnit::Mm, tr!("preferences-length-unit-mm")),
                    ChoiceOption::new(LengthUnit::Pt, tr!("preferences-length-unit-pt")),
                    ChoiceOption::new(LengthUnit::In, tr!("preferences-length-unit-in")),
                ],
            );
        });
        rows.note(tr!("preferences-length-unit-note"));
        // Cap on the size of a file at opening (A2, #316).
        rows.section(tr!("preferences-files"));
        rows.row(tr!("preferences-max-file-size"), |ui| {
            number_field(
                ui,
                "preferences_max_file_mb",
                &mut max_file_mb,
                &quantities::MAX_FILE_MB,
            );
        });
        rows.note(tr!("preferences-max-file-size-note"));
        rows.row(tr!("preferences-max-cells"), |ui| {
            number_field(
                ui,
                "preferences_max_cells_m",
                &mut max_cells_m,
                &quantities::MAX_CELLS_M,
            );
        });
        rows.note(tr!("preferences-max-cells-note"));
        // Autosave (#317): the period is greyed out if it is switched off.
        rows.checkbox(
            &mut autosave,
            tr!("preferences-autosave"),
            Some(tr!("preferences-autosave", "hint")),
        );
        rows.row(tr!("preferences-autosave-minutes"), |ui| {
            ui.add_enabled_ui(autosave, |ui| {
                number_field(
                    ui,
                    "preferences_autosave_minutes",
                    &mut autosave_minutes,
                    &quantities::AUTOSAVE_MINUTES,
                );
            })
            .response
            .on_disabled_hover_text(tr!("disabled-autosave-off"));
        });
        rows.note(tr!("preferences-autosave-note"));
        // Application preferences (#288, M5); each computation has its own.
        rows.section(tr!("preferences-analysis"));
        rows.checkbox(
            &mut low_r2,
            tr!("preferences-low-r2-dialog"),
            Some(tr!("preferences-low-r2-dialog", "hint")),
        );
    });
    if low_r2 != before {
        actions.push(Action::SetAnalysisLowR2Dialog(low_r2));
    }
    if length_unit != length_unit_before {
        actions.push(Action::SetLengthUnit(length_unit));
    }
    if max_file_mb != max_file_before {
        actions.push(Action::SetMaxFileMb(max_file_mb));
    }
    if max_cells_m != max_cells_before {
        actions.push(Action::SetMaxCellsM(max_cells_m));
    }
    if autosave != autosave_before {
        actions.push(Action::SetAutosave(autosave));
    }
    if autosave_minutes != autosave_minutes_before {
        actions.push(Action::SetAutosaveMinutes(autosave_minutes));
    }
    chosen
}

/// Display: Interface · Object Manager · New, as vertical sub-tabs at the left
/// of their content (S-L9, #393).
fn display_page(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    tab: &mut DisplayTab,
) {
    let tabs = [
        (DisplayTab::Interface, tr!("preferences-display-interface")),
        (
            DisplayTab::ObjectManager,
            tr!("preferences-display-object-manager"),
        ),
        (DisplayTab::New, tr!("preferences-display-new")),
        (DisplayTab::Graphs, tr!("preferences-display-graphs")),
    ];
    let current = *tab;
    // The row takes the whole height left (`ui.horizontal` would give about one).
    let size = ui.available_size();
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
        tab_strip(
            ui,
            TabStripSide::Left,
            &tabs,
            current,
            |picked| *tab = picked,
            None,
            || {},
        );
        ui.vertical(|ui| match current {
            DisplayTab::Interface => interface_tab(ui, state, actions),
            DisplayTab::ObjectManager => object_manager_tab(ui, state, actions),
            DisplayTab::New => new_tab(ui, state, actions),
            DisplayTab::Graphs => graphs_tab(ui, state, actions),
        });
    });
}

/// Display › Interface: the general box of the help icons (#697), then the two
/// it governs: the formula syntax help icon of the text fields, and the "?" of
/// the `F(x)=` cell (#404). Unticked, the general box greys the two boxes,
/// their tick kept (S-G4).
fn interface_tab(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let mut icons = state.show_help_icons();
    let icons_before = icons;
    let mut help = state.formula_help_ticked();
    let before = help;
    let mut column_help = state.column_formula_help_ticked();
    let column_before = column_help;
    form(ui, "preferences_display_interface", |rows| {
        rows.checkbox(
            &mut icons,
            tr!("preferences-show-help-icons"),
            Some(tr!("preferences-show-help-icons", "hint")),
        );
        governed_checkbox(
            rows,
            icons,
            &mut help,
            tr!("preferences-show-formula-help"),
            tr!("preferences-show-formula-help", "hint"),
        );
        governed_checkbox(
            rows,
            icons,
            &mut column_help,
            tr!("preferences-show-column-formula-help"),
            tr!("preferences-show-column-formula-help", "hint"),
        );
    });
    if icons != icons_before {
        actions.push(Action::SetShowHelpIcons(icons));
    }
    if help != before {
        actions.push(Action::SetShowFormulaHelp(help));
    }
    if column_help != column_before {
        actions.push(Action::SetShowColumnFormulaHelp(column_help));
    }
}

/// A box under the general box of the help icons, indented, greyed with its
/// reason while that box is unticked (S-G1, S-G2: the reason on the box
/// itself).
fn governed_checkbox(
    rows: &mut Form<'_>,
    enabled: bool,
    value: &mut bool,
    label: String,
    hint: String,
) {
    rows.field(|ui| {
        // The field row is horizontal: the indent is a space, egui's own width.
        ui.add_space(ui.spacing().indent);
        ui.add_enabled_ui(enabled, |ui| {
            help_beside(ui, hint, |ui| ui.checkbox(value, label))
        })
        .inner
        .on_disabled_hover_text(tr!("disabled-help-icons-off"));
    });
}

/// Display › Object Manager: what the panel lists and which groups start
/// expanded (#139). The same settings as View › Panels › Object Manager and the
/// right-click on the panel background, so the same actions.
fn object_manager_tab(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let settings = state.object_manager_settings();
    form(ui, "preferences_display_object_manager", |rows| {
        rows.section(tr!("preferences-om-listed"));
        let mut show = settings.show_scales;
        if rows.checkbox(
            &mut show,
            tr!("object-manager-show-axes"),
            Some(tr!("object-manager-show-axes", "hint")),
        ) {
            actions.push(Action::SetObjectManagerShowScales(show));
        }
        let mut show = settings.show_titles;
        if rows.checkbox(
            &mut show,
            tr!("object-manager-show-titles"),
            Some(tr!("object-manager-show-titles", "hint")),
        ) {
            actions.push(Action::SetObjectManagerShowTitles(show));
        }
        let mut show = settings.show_objects;
        if rows.checkbox(
            &mut show,
            tr!("object-manager-show-objects"),
            Some(tr!("object-manager-show-objects", "hint")),
        ) {
            actions.push(Action::SetObjectManagerShowObjects(show));
        }
        rows.section(tr!("object-manager-default-expansion"));
        rows.note(tr!("object-manager-default-expansion", "hint"));
        for group in ObjectManagerGroup::ALL {
            let mut open = settings.group_open(group);
            if rows.checkbox(&mut open, object_manager_group_label(group), None) {
                actions.push(Action::SetObjectManagerGroupOpen { group, open });
            }
        }
        rows.field(|ui| {
            if ui
                .button(tr!("object-manager-reset"))
                .on_hover_text(tr!("object-manager-reset", "hint"))
                .clicked()
            {
                actions.push(Action::ResetObjectManagerSettings);
            }
        });
    });
}

/// Display › New: the header rows of **new** workbooks (open workbooks keep
/// their own setting: Workbook menu, # checkbox) and the decimal separator of
/// **new** graphs (each graph keeps its own, in Graph Properties).
fn new_tab(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let (mut metadata, mut x_prime) = state.workbook_header_defaults();
    let before = (metadata, x_prime);
    let mut results = state.workbook_results_row_default();
    let results_before = results;
    let mut comma = state.new_graph_decimal_comma();
    let comma_before = comma;
    let legend_text = state.new_graph_legend_text();
    let theme_choices = state.default_theme_choices();
    let default_theme = state.default_theme_key();
    let mut picked_theme = default_theme;
    let mut picked_from = legend_text.from.clone();
    let mut template_commit: Option<String> = None;
    form(ui, "preferences_display_new", |rows| {
        rows.section(tr!("preferences-new-workbooks"));
        rows.note(tr!("preferences-new-workbooks-note"));
        rows.field(|ui| {
            ui.checkbox(&mut metadata, tr!("preferences-show-metadata-row"));
        });
        rows.field(|ui| {
            ui.checkbox(&mut results, tr!("preferences-show-results-row"));
        });
        rows.field(|ui| {
            ui.checkbox(&mut x_prime, tr!("preferences-show-x-prime-row"));
        });
        rows.section(tr!("preferences-new-graphs"));
        rows.note(tr!("preferences-new-graphs-note"));
        rows.checkbox(
            &mut comma,
            tr!("preferences-new-graph-decimal-comma"),
            Some(tr!("preferences-new-graph-decimal-comma", "hint")),
        );
        rows.row(tr!("preferences-new-graph-theme"), |ui| {
            let options = theme_choices
                .iter()
                .map(|(key, name)| ChoiceOption::new(Some(*key), name.as_str()))
                .collect::<Vec<_>>();
            choice(
                ui,
                "preferences_new_graph_theme",
                &mut picked_theme,
                &options,
            );
        });
        rows.note(tr!("preferences-new-graph-theme", "hint"));
        rows.row(tr!("preferences-new-graph-legend-text"), |ui| {
            let options = LegendTextFrom::CHOICES
                .iter()
                .map(|from| ChoiceOption::new(from.clone(), legend_text_from_label(from)))
                .collect::<Vec<_>>();
            choice(
                ui,
                "preferences_new_graph_legend_text",
                &mut picked_from,
                &options,
            );
        });
        if legend_text.from == LegendTextFrom::Custom {
            // The formula help preference of Display › Interface (#697).
            let help_hidden = !state.show_formula_help();
            template_commit = legend_template_field(
                rows,
                "preferences_legend_template",
                &legend_text.template,
                help_hidden,
            );
        }
        rows.note(tr!("preferences-new-graph-legend-text", "hint"));
    });
    if (metadata, x_prime) != before {
        actions.push(Action::SetWorkbookHeaderDefaults { metadata, x_prime });
    }
    if results != results_before {
        actions.push(Action::SetWorkbookResultsRowDefault(results));
    }
    if comma != comma_before {
        actions.push(Action::SetNewGraphDecimalComma(comma));
    }
    if picked_theme != default_theme {
        actions.push(Action::SetDefaultThemeKey(picked_theme));
    }
    // One action for the pick and the template, so a pick that blurs the
    // template field cannot undo the commit of that field.
    let mut next = legend_text.clone();
    if let Some(template) = template_commit {
        next.template = template;
    }
    if picked_from != legend_text.from {
        if picked_from == LegendTextFrom::Custom {
            // Custom starts from the previous choice's template, never over
            // what was typed (as in the Legend tab).
            next.choose_custom();
        } else {
            next.from = picked_from;
        }
    }
    if next != legend_text {
        actions.push(Action::SetNewGraphLegendText(next));
    }
}

/// Display › Graphs: the margins of the automatic axis framing (#529), in % of
/// the data extent. A user preference, not part of any project.
fn graphs_tab(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let before = state.auto_margins();
    let mut margins = before;
    form(ui, "preferences_display_graphs", |rows| {
        rows.section(tr!("preferences-graphs-auto-range"));
        rows.note(tr!("preferences-graphs-auto-range-note"));
        rows.row(tr!("preferences-graphs-margin-left"), |ui| {
            help_beside(ui, tr!("preferences-graphs-margin-left", "hint"), |ui| {
                number_field(
                    ui,
                    "preferences_auto_margin_left",
                    &mut margins.left,
                    &quantities::AUTO_MARGIN_PERCENT,
                );
            });
        });
        rows.row(tr!("preferences-graphs-margin-right"), |ui| {
            help_beside(ui, tr!("preferences-graphs-margin-right", "hint"), |ui| {
                number_field(
                    ui,
                    "preferences_auto_margin_right",
                    &mut margins.right,
                    &quantities::AUTO_MARGIN_PERCENT,
                );
            });
        });
        rows.row(tr!("preferences-graphs-margin-bottom"), |ui| {
            help_beside(ui, tr!("preferences-graphs-margin-bottom", "hint"), |ui| {
                number_field(
                    ui,
                    "preferences_auto_margin_bottom",
                    &mut margins.bottom,
                    &quantities::AUTO_MARGIN_PERCENT,
                );
            });
        });
        rows.row(tr!("preferences-graphs-margin-top"), |ui| {
            help_beside(ui, tr!("preferences-graphs-margin-top", "hint"), |ui| {
                number_field(
                    ui,
                    "preferences_auto_margin_top",
                    &mut margins.top,
                    &quantities::AUTO_MARGIN_PERCENT,
                );
            });
        });
    });
    if margins != before {
        actions.push(Action::SetAutoMargins(margins));
    }
}

/// Export: how a graph file is written (SVG text, PNG resolution — the same
/// settings as Graph › Export) then Copy Graph: the formats offered together,
/// in the order in which applications see them. A setting changes right away
/// (`Action::SetCopyFormats`).
fn export_page(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let ctx = ui.ctx().clone();
    let mut entries: Vec<CopyFormatEntry> = state.copy_formats().to_vec();
    let before = entries.clone();
    // Only the images count as "a format offered": the OLE object never does.
    let offered = entries
        .iter()
        .filter(|entry| entry.on && entry.format.is_image())
        .count();
    let mut svg_mode = state.svg_text_mode();
    let svg_before = svg_mode;
    let mut scale = state.png_export_scale();
    let scale_before = scale;
    form(ui, "preferences_export", |rows| {
        rows.section(tr!("preferences-export-graph"));
        rows.row(tr!("menu-graph-svg-text"), |ui| {
            choice(
                ui,
                "preferences_svg_text",
                &mut svg_mode,
                &[
                    ChoiceOption::new(SvgTextMode::Text, tr!("menu-graph-svg-text-text"))
                        .hint(tr!("menu-graph-svg-text-text", "hint")),
                    ChoiceOption::new(SvgTextMode::Outlines, tr!("menu-graph-svg-text-outlines"))
                        .hint(tr!("menu-graph-svg-text-outlines", "hint")),
                ],
            );
        });
        rows.row(tr!("menu-graph-png-resolution"), |ui| {
            let options = PNG_EXPORT_SCALES.map(|option| {
                ChoiceOption::new(
                    option,
                    tr!("preferences-png-scale-option", scale = (option as u32)),
                )
            });
            choice(ui, "preferences_png_scale", &mut scale, &options);
        });
        rows.note(tr!("preferences-export-graph-note"));
        rows.section(tr!("preferences-copy-graph"));
        rows.note(tr!("preferences-copy-graph-note"));
        // Only the images are rows of the list; the object checkbox stays under
        // it (the entries are normalized with it last).
        let images = entries.iter().filter(|e| e.format.is_image()).count();
        let ids: Vec<egui::Id> = entries[..images]
            .iter()
            .map(|entry| egui::Id::new(("preferences_copy_format", entry.format)))
            .collect();
        let mut over = None;
        for (index, id) in ids.iter().enumerate() {
            let entry = &mut entries[index];
            let name = format_name(entry.format);
            // The last offered image cannot be unticked: one must be offered.
            let last_offered = entry.on && entry.format.is_image() && offered == 1;
            rows.field(|ui| {
                let hovered = reorder_row(
                    ui,
                    *id,
                    tr!("preferences-copy-move", format = name.as_str()),
                    &tr!("preferences-copy-drag"),
                    |ui| {
                        ui.set_min_width(220.0);
                        ui.weak(format!("{}.", index + 1));
                        ui.add_enabled(
                            !last_offered,
                            egui::Checkbox::new(&mut entry.on, name.as_str()),
                        )
                        .on_disabled_hover_text(tr!("disabled-copy-last-format"));
                    },
                );
                if hovered {
                    over = Some(index);
                }
            });
        }
        if let Some((from, to)) = reorder_move(&ctx, &ids, over) {
            move_before(&mut entries, from, to);
        }
        if let Some(object) = entries.get_mut(images) {
            rows.field(|ui| {
                help_beside(ui, tr!("preferences-copy-object", "hint"), |ui| {
                    ui.checkbox(&mut object.on, format_name(CopyFormat::Object));
                });
            });
            // In plain sight, not behind the "?" (#788): ticked by default, it
            // takes the images away, but only where the object is copied alone
            // (Windows); elsewhere there is nothing to say.
            if state.copy_object_only() {
                rows.note(tr!("preferences-copy-object-note"));
            }
        }
        let module = state.office_module();
        if module.shown() {
            // Looked at once when the page is opened, never on a timer: `unopkg`
            // is slow and hangs while LibreOffice runs.
            if page_newly_shown(&ctx, egui::Id::new("preferences_office_module_seen")) {
                actions.push(Action::OfficeModule(OfficeJob::Look));
            }
            rows.row(tr!("preferences-office-module"), |ui| {
                office_module_row(ui, module, actions);
            });
            rows.note(tr!("preferences-office-module-note"));
        }
    });
    if svg_mode != svg_before {
        actions.push(Action::SetSvgTextMode(svg_mode));
    }
    if scale != scale_before {
        actions.push(Action::SetPngExportScale(scale));
    }
    if entries != before {
        actions.push(Action::SetCopyFormats(entries));
    }
}

/// Python (#641): one row per known extension with its Python, its packages
/// and the room its environment takes, Choose… / Reset, then Remove Unused.
/// Looked at once when the page is opened, like the LibreOffice module row of
/// the Export page, whose status line and busy greying it imitates.
fn python_page(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let ctx = ui.ctx().clone();
    if page_newly_shown(&ctx, egui::Id::new("preferences_python_seen")) {
        actions.push(Action::PythonEnvironments(PythonJob::Look));
    }
    let tab = state.python_tab();
    ui.label(tr!("preferences-python-note"));
    ui.add_space(theme::SPACE_ITEM);
    if tab.looking {
        ui.weak(tr!("python-env-looking"));
    } else if tab.rows.is_empty() {
        ui.weak(tr!("python-env-empty"));
    }
    // The cells share the width: a long text wraps in its cell instead of
    // pushing the buttons out of the window (the pseudo-language is 30 % longer).
    let room = (ui.max_rect().width() - 6.0 * theme::SPACE_ITEM - 24.0).max(300.0);
    let widths = [
        0.17 * room,
        0.19 * room,
        0.25 * room,
        0.09 * room,
        0.2 * room,
    ];
    theme::page_scroll_area()
        .max_height((ui.available_height() - 60.0).max(80.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Grid::new("preferences_python_rows")
                .num_columns(5)
                .spacing([theme::SPACE_ITEM, theme::SPACE_ITEM])
                .show(ui, |ui| {
                    if !tab.rows.is_empty() {
                        for head in [
                            tr!("python-env-column-extension"),
                            tr!("python-env-column-python"),
                            tr!("python-env-column-packages"),
                            tr!("python-env-column-size"),
                        ] {
                            ui.label(theme::bold(head));
                        }
                        ui.label("");
                        ui.end_row();
                    }
                    for row in &tab.rows {
                        python_row(ui, row, tab.busy, widths, actions);
                    }
                });
        });
    ui.add_space(theme::SPACE_ITEM);
    ui.horizontal(|ui| {
        if let Some(unused) = &tab.unused {
            ui.label(unused);
        }
        let button = ui
            .add_enabled(
                tab.remove_disabled.is_none(),
                egui::Button::new(tr!("python-env-remove-unused")),
            )
            .on_hover_text(tr!("python-env-remove-unused", "hint"))
            .on_disabled_hover_text(
                tab.remove_disabled
                    .clone()
                    .unwrap_or_else(|| tr!("disabled-python-env-busy")),
            );
        if button.clicked() {
            actions.push(Action::PythonEnvironments(PythonJob::RemoveUnused));
        }
        if let Some(status) = &tab.status {
            ui.label(status);
        }
    });
}

/// One extension of the Python tab: the five cells of the grid.
fn python_row(
    ui: &mut egui::Ui,
    row: &stokesforge_app_state::state::python_environments::PythonRowView,
    busy: bool,
    widths: [f32; 5],
    actions: &mut Vec<Action>,
) {
    ui.vertical(|ui| {
        ui.set_max_width(widths[0]);
        ui.label(row.name.as_str())
            .on_hover_text(row.path.display().to_string());
        if let Some(missing) = &row.missing {
            ui.weak(missing.as_str());
        }
        if let Some(error) = &row.error {
            ui.colored_label(theme::field_refused_color(), error.as_str());
        }
    });
    for (text, width) in [
        (row.python.as_str(), widths[1]),
        (row.packages.as_str(), widths[2]),
        (row.size.as_str(), widths[3]),
    ] {
        ui.scope(|ui| {
            ui.set_max_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.label(text);
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(widths[4]);
        if row.checking {
            ui.label(tr!("python-env-checking"));
        }
        if ui
            .add_enabled(!busy, egui::Button::new(tr!("python-env-choose")))
            .on_hover_text(tr!("python-env-choose", "hint"))
            .on_disabled_hover_text(tr!("disabled-python-env-busy"))
            .clicked()
        {
            actions.push(Action::PickFile(PickRequest::ChoosePythonInterpreter {
                extension: row.path.clone(),
            }));
        }
        if row.own
            && ui
                .add_enabled(!busy, egui::Button::new(tr!("python-env-reset")))
                .on_hover_text(tr!("python-env-reset", "hint"))
                .on_disabled_hover_text(tr!("disabled-python-env-busy"))
                .clicked()
        {
            actions.push(Action::PythonEnvironments(PythonJob::Reset(
                row.path.clone(),
            )));
        }
    });
    ui.end_row();
}

/// Is this the first pass in which the page is painted since it was last away?
/// The passes numbered one after another are one continuous stay on the page.
fn page_newly_shown(ctx: &egui::Context, id: egui::Id) -> bool {
    let now = ctx.cumulative_pass_nr();
    let last = Slot::<PageLastPass>::get(ctx, id);
    Slot::<PageLastPass>::set(ctx, id, now);
    last.is_none_or(|last| now > last + 1)
}

/// The status of the LibreOffice module and the buttons its status allows (#577).
/// While a job runs the buttons stay but are greyed; a failure shows its reason
/// in place of the status and leaves the buttons the status had.
fn office_module_row(ui: &mut egui::Ui, module: &OfficeModule, actions: &mut Vec<Action>) {
    let running = module.running();
    let status = module.status();
    let text = match (running, module.notice(), status) {
        (Some(OfficeJob::Install), ..) => tr!("office-module-installing"),
        (Some(OfficeJob::Remove), ..) => tr!("office-module-removing"),
        (Some(OfficeJob::Look), ..) | (None, None, OfficeStatus::Unknown) => {
            tr!("office-module-checking")
        }
        (None, Some(OfficeNotice::Open), _) => tr!("office-module-close-office"),
        (None, Some(OfficeNotice::Failed(failure)), _) => {
            stokesforge_app_state::errors::office::error_message(failure)
        }
        (None, None, OfficeStatus::NoOffice) => tr!("office-module-no-office"),
        (None, None, OfficeStatus::NotInstalled) => tr!("office-module-not-installed"),
        (None, None, OfficeStatus::Installed) => tr!("office-module-installed"),
        (None, None, OfficeStatus::OtherVersion(version)) => {
            tr!("office-module-other-version", version = version.as_str())
        }
        (None, None, OfficeStatus::OfficeOpen) => tr!("office-module-unknown-open"),
    };
    let busy = running.is_some();
    let (install, remove) = match status {
        OfficeStatus::Installed => (None, true),
        OfficeStatus::OtherVersion(_) => (Some(tr!("office-module-update")), true),
        OfficeStatus::OfficeOpen => (Some(tr!("office-module-install")), true),
        OfficeStatus::Unknown | OfficeStatus::NotInstalled | OfficeStatus::NoOffice => {
            (Some(tr!("office-module-install")), false)
        }
    };
    ui.horizontal(|ui| {
        ui.label(text);
        if let Some(label) = install {
            if *status == OfficeStatus::NoOffice {
                ui.add_enabled(false, egui::Button::new(label))
                    .on_disabled_hover_text(tr!("disabled-office-module-no-office"));
            } else if ui
                .add_enabled(!busy, egui::Button::new(label))
                .on_disabled_hover_text(tr!("disabled-office-module-busy"))
                .clicked()
            {
                actions.push(Action::OfficeModule(OfficeJob::Install));
            }
        }
        if remove
            && ui
                .add_enabled(!busy, egui::Button::new(tr!("office-module-remove")))
                .on_disabled_hover_text(tr!("disabled-office-module-busy"))
                .clicked()
        {
            actions.push(Action::OfficeModule(OfficeJob::Remove));
        }
    });
}

/// How often what the page shows about the disk is looked at again.
const FOLDERS_REFRESH: std::time::Duration = std::time::Duration::from_secs(3);

/// What the last look at a folder said, for the text it was about.
#[derive(Clone)]
struct FolderProbe {
    text: String,
    /// Written by the probing thread.
    answer: std::sync::Arc<std::sync::Mutex<Option<bool>>>,
    /// The last answer received: kept while the next look is under way, so the
    /// note does not flicker.
    shown: Option<bool>,
    at: std::time::Instant,
}

/// Does the folder `text` exist? `None` while the first look is under way, and
/// for an empty text. The disk is looked at on a **thread**, never on the
/// interface thread: the folder may sit on a network drive that does not answer.
fn folder_exists(ctx: &egui::Context, id: egui::Id, text: &str) -> Option<bool> {
    if text.is_empty() {
        return None;
    }
    let mut probe: Option<FolderProbe> = Slot::<ProbeKey>::get(ctx, id);
    if let Some(probe) = probe.as_mut() {
        if let Some(answer) = *probe.answer.lock().unwrap_or_else(|err| err.into_inner()) {
            probe.shown = Some(answer);
        }
    }
    let stale = probe
        .as_ref()
        .is_none_or(|probe| probe.text != text || probe.at.elapsed() >= FOLDERS_REFRESH);
    if stale {
        let shown = probe
            .as_ref()
            .filter(|probe| probe.text == text)
            .and_then(|probe| probe.shown);
        let answer = std::sync::Arc::new(std::sync::Mutex::new(None));
        let (worker, folder, wake) = (answer.clone(), text.to_owned(), ctx.clone());
        std::thread::spawn(move || {
            let exists = std::path::Path::new(&folder).is_dir();
            *worker.lock().unwrap_or_else(|err| err.into_inner()) = Some(exists);
            wake.request_repaint();
        });
        probe = Some(FolderProbe {
            text: text.to_owned(),
            answer,
            shown,
            at: std::time::Instant::now(),
        });
    }
    let probe = probe?;
    let shown = probe.shown;
    Slot::<ProbeKey>::set(ctx, id, probe);
    ctx.request_repaint_after(FOLDERS_REFRESH);
    shown
}

/// The names of the files of the configuration folder, sorted, looked at again
/// every few seconds (a local folder of a few small files).
fn config_files(ctx: &egui::Context, folder: &std::path::Path) -> Vec<String> {
    let id = egui::Id::new(("preferences_config_files", folder));
    let cached = Slot::<ConfigFilesKey>::get(ctx, id);
    if let Some((at, names)) = cached {
        if at.elapsed() < FOLDERS_REFRESH {
            return names;
        }
    }
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    Slot::<ConfigFilesKey>::set(ctx, id, (std::time::Instant::now(), names.clone()));
    ctx.request_repaint_after(FOLDERS_REFRESH);
    names
}

/// What a known file of the configuration folder holds.
fn config_file_description(name: &str) -> Option<String> {
    Some(match name {
        "preferences.json" => tr!("preferences-folders-file-preferences"),
        "couleurs.json" => tr!("preferences-folders-file-colors"),
        "import_recipes.json" => tr!("preferences-folders-file-templates"),
        "import_recent.json" => tr!("preferences-folders-file-recent"),
        "demo.stf" => tr!("preferences-folders-file-demo"),
        _ => return None,
    })
}

/// Folders: where StokesForge keeps its own files, and the default folders of the
/// file dialogs (#148). A default is typed (written on Enter or when the field
/// loses the focus) or picked with Browse…; empty means "the last folder used".
fn folders_page(ui: &mut egui::Ui, state: &AppState, actions: &mut Vec<Action>) {
    let ctx = ui.ctx().clone();
    form(ui, "preferences_folders", |rows| {
        rows.section(tr!("preferences-folders-config"));
        rows.note(tr!("preferences-folders-config-note"));
        let config = state.config_folder();
        rows.row(tr!("preferences-folders-location"), |ui| match &config {
            Some(folder) => {
                ui.add(egui::Label::new(folder.display().to_string()).selectable(true));
            }
            None => {
                ui.weak(tr!("preferences-folders-unavailable"));
            }
        });
        if let Some(folder) = &config {
            rows.field(|ui| {
                if ui
                    .button(tr!("preferences-folders-open"))
                    .on_hover_text(tr!("preferences-folders-open", "hint"))
                    .clicked()
                {
                    actions.push(Action::OpenFolder(folder.clone()));
                }
            });
            let names = config_files(&ctx, folder);
            rows.row(tr!("preferences-folders-files"), |ui| {
                ui.vertical(|ui| {
                    if names.is_empty() {
                        ui.weak(tr!("preferences-folders-empty"));
                    }
                    for name in &names {
                        match config_file_description(name) {
                            Some(what) => ui.label(format!("{name} · {what}")),
                            None => ui.label(name),
                        };
                    }
                });
            });
        }
        rows.row(tr!("preferences-folders-recovery"), |ui| {
            match state.recovery_folder() {
                Some(folder) => {
                    ui.add(egui::Label::new(folder.display().to_string()).selectable(true));
                }
                None => {
                    ui.weak(tr!("preferences-folders-unavailable"));
                }
            }
        });
        rows.note(tr!("preferences-folders-recovery-note"));

        rows.section(tr!("preferences-folders-default"));
        rows.note(tr!("preferences-folders-default-note"));
        for (kind, label) in [
            (FolderKind::Projects, tr!("preferences-folders-projects")),
            (FolderKind::Import, tr!("preferences-folders-import")),
            (FolderKind::Export, tr!("preferences-folders-export")),
        ] {
            let saved = state.default_folder(kind).unwrap_or("").to_owned();
            let mut missing = false;
            rows.row(label, |ui| {
                missing = default_folder_field(ui, &ctx, kind, &saved, actions);
            });
            if missing {
                rows.note(tr!("preferences-folders-not-found"));
            }
        }
    });
}

/// The field and Browse… of one default folder; returns `true` if the folder
/// written in it is known not to exist.
fn default_folder_field(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    kind: FolderKind,
    saved: &str,
    actions: &mut Vec<Action>,
) -> bool {
    let buffer_id = egui::Id::new(("preferences_folder_buffer", kind));
    let mut text: String =
        Slot::<FolderBuffer>::get(ctx, buffer_id).unwrap_or_else(|| saved.to_owned());
    let response = stokesforge_widgets::text_in_view::add(
        ui,
        egui::TextEdit::singleline(&mut text)
            .id_salt(("preferences_folder_field", kind))
            .desired_width(220.0),
    );
    if response.has_focus() {
        Slot::<FolderBuffer>::set(ctx, buffer_id, text.clone());
    } else {
        Slot::<FolderBuffer>::remove(ctx, buffer_id);
        if response.lost_focus() && text != saved {
            actions.push(Action::SetDefaultFolder {
                kind,
                folder: text.clone(),
            });
        }
    }
    if ui
        .button(tr!("preferences-folders-browse"))
        .on_hover_text(tr!("preferences-folders-browse", "hint"))
        .clicked()
    {
        actions.push(Action::PickFile(PickRequest::ChooseDefaultFolder { kind }));
    }
    folder_exists(ctx, buffer_id.with("probe"), saved) == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    /// A frame of the window, open or not; returns the painted texts.
    fn painted_texts(open: bool) -> Vec<String> {
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Prefs").unwrap(),
            None,
        )
        .unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        if open {
            state.dispatch(Action::OpenPreferences);
        }
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                ..Default::default()
            },
            |_| {
                preferences_window(&ctx, &state, &mut actions);
            },
        );
        output.textures_delta.clear();
        session.shutdown().unwrap();
        output
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) => Some(shape.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Closed, the window paints nothing; open, it shows its title, its
    /// section and the language.
    #[test]
    fn the_window_shows_the_language_when_it_is_open() {
        assert!(painted_texts(false).is_empty());
        let texts = painted_texts(true);
        assert!(texts.contains(&tr!("preferences-title")), "{texts:?}");
        assert!(texts.contains(&tr!("preferences-general")), "{texts:?}");
        assert!(texts.contains(&tr!("menu-language")), "{texts:?}");
    }

    /// The bench of the real window: an application state without a preferences
    /// file, the actions replayed on every frame.
    struct Bench {
        _session: stokesforge_session::Session,
        state: AppState,
        /// Every action the window pushed, in order.
        seen: Vec<Action>,
        /// What the LibreOffice module jobs run on (#577): never the real one.
        office: std::sync::Arc<dyn stokesforge_app_state::state::office_module::OfficeSystem>,
    }

    fn bench() -> egui_kittest::Harness<'static, Bench> {
        bench_with(stokesforge_app_state::preferences::Preferences::load_from(
            None,
        ))
    }

    fn bench_with(
        preferences: stokesforge_app_state::preferences::Preferences,
    ) -> egui_kittest::Harness<'static, Bench> {
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Prefs").unwrap(),
            None,
        )
        .unwrap();
        let mut state =
            AppState::new_with_preferences(session.handle(), "test.stf".to_string(), preferences)
                .unwrap();
        state.dispatch(Action::OpenPreferences);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(760.0, 600.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    let mut actions = Vec::new();
                    bench.state.poll_office_module();
                    bench.state.poll_python_environments();
                    preferences_window(ui.ctx(), &bench.state, &mut actions);
                    for action in actions {
                        bench.seen.push(action.clone());
                        if let Action::OfficeModule(job) = action {
                            bench.state.start_office_job(job, bench.office.clone());
                        } else {
                            bench.state.dispatch(action);
                        }
                    }
                },
                Bench {
                    _session: session,
                    state,
                    seen: Vec::new(),
                    office: std::sync::Arc::new(office_tests::Scripted::absent()),
                },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        harness
    }

    /// #641: Extensions ▸ Python Environments… opens the window on the Python
    /// tab, which lists the known extension (file name, packages, "—" space)
    /// and its Choose… asks for a Python; Remove Unused is greyed with its
    /// reason while nothing is unused. Witness: the page not switched by the
    /// request, or Choose… sending another action.
    #[test]
    fn the_python_tab_opens_on_request_lists_the_extensions_and_asks_for_a_python() {
        use stokesforge_app_state::extensions::confirmation_key;
        use stokesforge_app_state::state::python_environments::PythonFolders;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tool.py");
        std::fs::write(&file, "x = 1\n").unwrap();
        let mut preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.path().join("preferences.json"),
        ));
        preferences
            .save_confirmed_extension(&confirmation_key(&file))
            .unwrap();
        let mut harness = bench_with(preferences);
        harness
            .state_mut()
            .state
            .set_python_folders_for_test(PythonFolders {
                root: dir.path().join("python"),
                logs: dir.path().join("logs"),
                uv: None,
                python_dist: None,
            });
        // On the General page until the menu entry is chosen.
        assert!(harness
            .query_by_label(&tr!("python-env-remove-unused"))
            .is_none());
        harness
            .state_mut()
            .state
            .dispatch(Action::OpenPythonEnvironments);
        let mut waited = 0;
        while harness.query_by_label("tool.py").is_none() {
            harness.run();
            std::thread::sleep(std::time::Duration::from_millis(10));
            waited += 1;
            assert!(waited < 500, "the row never came");
        }
        assert!(harness
            .query_by_label(&tr!("python-env-column-packages"))
            .is_some());
        assert!(harness.query_by_label("numpy, scipy").is_some());
        assert!(harness
            .query_by_label(&tr!("python-env-remove-unused"))
            .is_some());
        harness.get_by_label(&tr!("python-env-choose")).click();
        harness.run();
        assert!(
            harness.state().seen.iter().any(|action| matches!(
                action,
                Action::PickFile(
                    stokesforge_app_state::file_picker::PickRequest::ChoosePythonInterpreter { .. }
                )
            )),
            "{:?}",
            harness.state().seen
        );
    }

    fn order(harness: &egui_kittest::Harness<'static, Bench>) -> Vec<(CopyFormat, bool)> {
        harness
            .state()
            .state
            .copy_formats()
            .iter()
            .map(|entry| (entry.format, entry.on))
            .collect()
    }

    /// A bench on the Export page with LibreOffice scripted by `office`.
    fn office_bench(
        office: std::sync::Arc<office_tests::Scripted>,
    ) -> egui_kittest::Harness<'static, Bench> {
        let mut harness = bench();
        harness.state_mut().office = office;
        harness
            .state_mut()
            .state
            .set_office_module_shown_for_test(true);
        go_to_export(&mut harness);
        office_tests::settle(&mut harness);
        harness
    }

    fn go_to_export(harness: &mut egui_kittest::Harness<'static, Bench>) {
        harness.get_by_label(&tr!("preferences-export")).click();
        harness.run();
    }

    /// Unticking a format removes it from the offer; the last image offered
    /// stays ticked, whatever the OLE object says (#661).
    #[test]
    fn unticking_a_format_removes_it_and_the_last_image_stays() {
        let mut harness = bench();
        go_to_export(&mut harness);
        harness.get_by_label("PNG").click();
        harness.run();
        harness.get_by_label("PDF").click();
        harness.run();
        assert_eq!(
            order(&harness),
            [
                (CopyFormat::Svg, true),
                (CopyFormat::Png, false),
                (CopyFormat::Pdf, false),
                (CopyFormat::Object, true)
            ]
        );
        harness.get_by_label("SVG").click();
        harness.run();
        let list = order(&harness);
        assert!(
            list.contains(&(CopyFormat::Svg, true)),
            "last image: {list:?}"
        );
        assert!(list.contains(&(CopyFormat::Object, true)), "{list:?}");
    }

    /// The Windows note is written right under the object checkbox where the
    /// object is copied alone, and nowhere else (#788; witness: paint it always).
    #[test]
    fn the_object_note_shows_only_where_the_object_is_copied_alone() {
        for alone in [true, false] {
            let mut harness = bench();
            harness.state_mut().state.set_copy_object_only(alone);
            go_to_export(&mut harness);
            let checkbox = harness.get_by_label(&tr!("preferences-copy-object")).rect();
            let note = harness
                .query_by_label(&tr!("preferences-copy-object-note"))
                .map(|note| note.rect());
            assert_eq!(note.is_some(), alone);
            if let Some(note) = note {
                assert!(note.top() >= checkbox.center().y, "{note:?} {checkbox:?}");
            }
        }
    }

    /// The object checkbox sits under the list: ticked by default (#788),
    /// tickable and untickable, never locked (even with one image left), and
    /// the list above stays the three images (witness: lock it like the images).
    #[test]
    fn the_object_checkbox_ticks_and_never_locks() {
        let mut harness = bench();
        go_to_export(&mut harness);
        assert_eq!(order(&harness)[3], (CopyFormat::Object, true));
        let object = tr!("preferences-copy-object");
        harness.get_by_label(&object).click();
        harness.run();
        assert_eq!(order(&harness)[3], (CopyFormat::Object, false));
        // Leave one image: the object stays tickable all the same.
        harness.get_by_label("PNG").click();
        harness.run();
        harness.get_by_label("PDF").click();
        harness.run();
        harness.get_by_label(&object).click();
        harness.run();
        assert_eq!(order(&harness)[3], (CopyFormat::Object, true));
    }

    /// Drags the row named `from` onto the top of the row named `onto`.
    fn drag_row(harness: &mut egui_kittest::Harness<'static, Bench>, from: &str, onto: &str) {
        let from = harness
            .get_by_label(&tr!("preferences-copy-move", format = from))
            .rect()
            .center();
        let target = harness
            .get_by_label(&tr!("preferences-copy-move", format = onto))
            .rect();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from - egui::vec2(0.0, 12.0));
        harness.step();
        harness.hover_at(egui::pos2(target.center().x, target.top() + 2.0));
        harness.step();
        harness.step();
        harness.drop_at(egui::pos2(target.center().x, target.top() + 2.0));
        harness.run();
    }

    /// Dragging "3. PDF" above "1. SVG": the offered order changes.
    #[test]
    fn dragging_a_row_changes_the_offered_order() {
        let mut harness = bench();
        go_to_export(&mut harness);
        drag_row(&mut harness, "PDF", "SVG");
        let formats: Vec<CopyFormat> = order(&harness).into_iter().map(|(f, _)| f).collect();
        assert_eq!(
            formats,
            [
                CopyFormat::Pdf,
                CopyFormat::Svg,
                CopyFormat::Png,
                CopyFormat::Object
            ]
        );
    }

    /// The object has no row to drag: it stays last when the images move.
    #[test]
    fn the_object_stays_last_when_the_images_are_dragged() {
        let mut harness = bench();
        go_to_export(&mut harness);
        drag_row(&mut harness, "SVG", "PDF");
        assert_eq!(
            order(&harness),
            [
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
                (CopyFormat::Svg, true),
                (CopyFormat::Object, true)
            ]
        );
    }

    /// Autosave (#317): the checkbox (ticked by default) and the period field
    /// are painted in General; unticking the box switches it off and
    /// greys out the field, ticking it again restores it.
    #[test]
    fn the_general_section_paints_the_autosave() {
        let mut harness = bench();
        harness.get_by_label(&tr!("preferences-autosave"));
        harness.get_by_label(&tr!("preferences-autosave-minutes"));
        let active_fields = |h: &egui_kittest::Harness<'static, Bench>| {
            use egui::accesskit::Role;
            use egui_kittest::kittest::NodeT;
            [Role::TextInput, Role::SpinButton]
                .into_iter()
                .flat_map(|role| h.query_all_by_role(role))
                .filter(|node| !node.accesskit_node().is_disabled())
                .count()
        };
        let active = active_fields(&harness);
        assert!(harness.state().state.autosave_enabled());
        harness.get_by_label(&tr!("preferences-autosave")).click();
        harness.run();
        assert!(!harness.state().state.autosave_enabled());
        assert_eq!(
            active_fields(&harness),
            active - 1,
            "the period field is greyed out"
        );
        harness.get_by_label(&tr!("preferences-autosave")).click();
        harness.run();
        assert!(harness.state().state.autosave_enabled());
        assert_eq!(active_fields(&harness), active);
    }

    /// Display section: Metadata and x' are both unticked by default (#565);
    /// ticking x' then Metadata sets the new workbooks.
    #[test]
    fn the_display_section_sets_the_rows_of_new_workbooks() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-new"));
        assert_eq!(
            harness.state().state.workbook_header_defaults(),
            (false, false)
        );
        harness
            .get_by_label(&tr!("preferences-show-x-prime-row"))
            .click();
        harness.run();
        harness
            .get_by_label(&tr!("preferences-show-metadata-row"))
            .click();
        harness.run();
        assert_eq!(
            harness.state().state.workbook_header_defaults(),
            (true, true)
        );
    }

    fn go_to_display(harness: &mut egui_kittest::Harness<'static, Bench>, sub_tab: &str) {
        harness.get_by_label(&tr!("preferences-display")).click();
        harness.run();
        harness.get_by_label(sub_tab).click();
        harness.run();
    }

    /// The rubrics are a horizontal strip above the content (S-L9, #393): the
    /// labels share one row, and the content starts below them.
    #[test]
    fn the_rubrics_are_a_strip_above_the_content() {
        let harness = bench();
        let general = harness.get_by_label(&tr!("preferences-general")).rect();
        let display = harness.get_by_label(&tr!("preferences-display")).rect();
        let export = harness.get_by_label(&tr!("preferences-export")).rect();
        assert!((general.top() - display.top()).abs() < 1.0, "one row");
        assert!((general.top() - export.top()).abs() < 1.0, "one row");
        assert!(display.left() >= general.right(), "side by side");
        let language = harness.get_by_label(&tr!("menu-language")).rect();
        assert!(language.top() >= general.bottom(), "content below");
    }

    /// The Display sub-tabs are the secondary level (S-L9, #393): a column at
    /// the left of their content, under the rubrics strip.
    #[test]
    fn the_display_sub_tabs_are_a_column_at_the_left_of_their_content() {
        let mut harness = bench();
        harness.get_by_label(&tr!("preferences-display")).click();
        harness.run();
        let rubric = harness.get_by_label(&tr!("preferences-display")).rect();
        let interface = harness
            .get_by_label(&tr!("preferences-display-interface"))
            .rect();
        let manager = harness
            .get_by_label(&tr!("preferences-display-object-manager"))
            .rect();
        let new = harness.get_by_label(&tr!("preferences-display-new")).rect();
        assert!(manager.top() >= interface.bottom(), "stacked");
        assert!(new.top() >= manager.bottom(), "stacked");
        assert!(
            (interface.left() - manager.left()).abs() < 1.0,
            "one column"
        );
        assert!((interface.left() - new.left()).abs() < 1.0, "one column");
        assert!(interface.top() >= rubric.bottom(), "under the rubrics");
        let help = harness
            .get_by_label(&tr!("preferences-show-formula-help"))
            .rect();
        assert!(help.left() >= interface.right(), "content on the right");
    }

    /// Display › Object Manager: the lists and the expansion defaults are the
    /// ones of the panel's own menu (same state), and Reset restores them.
    #[test]
    fn the_object_manager_sub_tab_sets_the_lists_and_resets() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-object-manager"));
        let initial = harness.state().state.object_manager_settings();
        assert!(!initial.show_scales);
        assert!(initial.show_titles);
        harness
            .get_by_label(&tr!("object-manager-show-titles"))
            .click();
        harness.run();
        assert!(!harness.state().state.object_manager_settings().show_titles);
        harness
            .get_by_label(&tr!("object-manager-show-axes"))
            .click();
        harness.run();
        harness
            .get_by_label(&tr!("object-manager-expand-layers"))
            .click();
        harness.run();
        let changed = harness.state().state.object_manager_settings();
        assert!(changed.show_scales, "Show Axes ticked");
        assert!(!changed.layers_open, "Layers no longer expanded by default");
        harness.get_by_label(&tr!("object-manager-reset")).click();
        harness.run();
        assert_eq!(harness.state().state.object_manager_settings(), initial);
    }

    /// #529: Display › Graphs holds the four margins of the automatic framing
    /// with their defaults; a typed value is written to the preference, a refused
    /// one is not.
    #[test]
    fn the_graphs_sub_tab_sets_the_auto_margins() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-graphs"));
        harness.get_by_label(&tr!("preferences-graphs-auto-range"));
        for label in [
            tr!("preferences-graphs-margin-left"),
            tr!("preferences-graphs-margin-right"),
            tr!("preferences-graphs-margin-bottom"),
            tr!("preferences-graphs-margin-top"),
        ] {
            harness.get_by_label(&label);
        }
        let defaults = stokesforge_render::AutoMargins::default();
        assert_eq!(harness.state().state.auto_margins(), defaults);
        let top = harness.get_all_by_value("5").next().expect("Top field");
        top.click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        harness
            .get_all_by_value("5")
            .next()
            .expect("Top field")
            .type_text("7.5");
        harness.key_press(egui::Key::Enter);
        harness.run();
        let margins = harness.state().state.auto_margins();
        assert_eq!(margins.top, 7.5);
        assert_eq!(margins.left, defaults.left, "the others are untouched");
        assert_eq!(margins.bottom, defaults.bottom);
    }

    /// The sub-tab is remembered when the rubric is left and reopened.
    #[test]
    fn the_display_sub_tab_is_remembered() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-new"));
        harness.get_by_label(&tr!("preferences-export")).click();
        harness.run();
        harness.get_by_label(&tr!("preferences-display")).click();
        harness.run();
        harness.get_by_label(&tr!("preferences-show-x-prime-row"));
    }

    /// Export: the SVG text mode and the PNG resolution are choices of this rubric.
    #[test]
    fn the_export_rubric_sets_the_svg_text_and_the_png_resolution() {
        let mut harness = bench();
        go_to_export(&mut harness);
        assert_eq!(harness.state().state.png_export_scale(), 4.0);
        harness.get_by_label("×2").click();
        harness.run();
        assert_eq!(harness.state().state.png_export_scale(), 2.0);
        harness
            .get_by_label(&tr!("menu-graph-svg-text-outlines"))
            .click();
        harness.run();
        assert_eq!(
            harness.state().state.svg_text_mode(),
            stokesforge_render_svg::SvgTextMode::Outlines
        );
    }

    /// General: the length unit of the size of graphs (#394) is centimetres, and
    /// a click chooses another one.
    #[test]
    fn the_general_rubric_sets_the_length_unit() {
        use stokesforge_app_state::length_unit::LengthUnit;
        let mut harness = bench();
        assert_eq!(harness.state().state.length_unit(), LengthUnit::Cm);
        harness.get_by_label(&tr!("preferences-length-unit-note"));
        // Four options: a drop-down list, opened on the current one.
        harness
            .get_by_value(&tr!("preferences-length-unit-cm"))
            .click();
        harness.run();
        harness
            .get_by_label(&tr!("preferences-length-unit-mm"))
            .click();
        harness.run();
        assert_eq!(harness.state().state.length_unit(), LengthUnit::Mm);
    }

    /// #697: the general box greys the two help boxes, which keep their tick,
    /// and hides both icons. Witness: boxes left enabled under an unticked
    /// general box fail the first check.
    #[test]
    fn the_general_help_box_greys_the_two_help_boxes() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-interface"));
        let formula = tr!("preferences-show-formula-help");
        let column = tr!("preferences-show-column-formula-help");
        let greyed = |harness: &egui_kittest::Harness<'static, Bench>, label: &str| {
            use egui_kittest::kittest::NodeT as _;
            harness.get_by_label(label).accesskit_node().is_disabled()
        };
        assert!(!greyed(&harness, &formula));
        harness
            .get_by_label(&tr!("preferences-show-help-icons"))
            .click();
        harness.run();
        harness.run();
        assert!(!harness.state().state.show_help_icons());
        assert!(greyed(&harness, &formula));
        assert!(greyed(&harness, &column));
        assert!(!harness.state().state.show_formula_help(), "hidden");
        assert!(
            harness.state().state.formula_help_ticked(),
            "its tick is kept"
        );
        harness
            .get_by_label(&tr!("preferences-show-help-icons"))
            .click();
        harness.run();
        harness.run();
        assert!(!greyed(&harness, &column));
        assert!(harness.state().state.show_column_formula_help(), "back");
    }

    /// In Display, the formula help and the decimal comma of new graphs.
    #[test]
    fn the_formula_help_and_the_new_graph_comma_are_settable() {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-interface"));
        assert!(harness.state().state.show_formula_help());
        harness
            .get_by_label(&tr!("preferences-show-formula-help"))
            .click();
        harness.run();
        assert!(!harness.state().state.show_formula_help());
        // The "?" of the F(x)= cell (#404) has its own box, on by default.
        assert!(harness.state().state.show_column_formula_help());
        harness
            .get_by_label(&tr!("preferences-show-column-formula-help"))
            .click();
        harness.run();
        assert!(!harness.state().state.show_column_formula_help());
        assert!(
            !harness.state().state.show_formula_help(),
            "the other preference is untouched"
        );

        go_to_display(&mut harness, &tr!("preferences-display-new"));
        assert!(!harness.state().state.new_graph_decimal_comma());
        harness
            .get_by_label(&tr!("preferences-new-graph-decimal-comma"))
            .click();
        harness.run();
        assert!(harness.state().state.new_graph_decimal_comma());
    }

    // -- Legend template default (#502) --

    fn legend_actions(
        harness: &egui_kittest::Harness<'static, Bench>,
    ) -> Vec<stokesforge_plot::LegendText> {
        harness
            .state()
            .seen
            .iter()
            .filter_map(|action| match action {
                Action::SetNewGraphLegendText(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Opens Display > New and picks `to` in the « Legend text from » list.
    fn pick_legend_choice(
        harness: &mut egui_kittest::Harness<'static, Bench>,
        _from: &LegendTextFrom,
        to: &LegendTextFrom,
    ) {
        // The legend list is the second of the page (the default theme is first).
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .last()
            .expect("the legend list")
            .click();
        harness.run();
        harness.get_by_label(&legend_text_from_label(to)).click();
        harness.run();
    }

    fn template_field<'a>(
        harness: &'a egui_kittest::Harness<'static, Bench>,
    ) -> egui_kittest::Node<'a> {
        use egui::accesskit::Role;
        harness
            .query_all_by_role(Role::TextInput)
            .next()
            .expect("the template field")
    }

    /// Display > New with Custom chosen: the field is prefilled from the
    /// previous choice, hidden for any other choice.
    fn custom_bench() -> egui_kittest::Harness<'static, Bench> {
        let mut harness = bench();
        go_to_display(&mut harness, &tr!("preferences-display-new"));
        assert!(
            harness
                .query_by_label(&tr!("plot-legend-template"))
                .is_none(),
            "no Template row outside Custom"
        );
        pick_legend_choice(
            &mut harness,
            &LegendTextFrom::LongName,
            &LegendTextFrom::Units,
        );
        pick_legend_choice(
            &mut harness,
            &LegendTextFrom::Units,
            &LegendTextFrom::Custom,
        );
        harness
    }

    /// Custom starts from the previous choice's template; the field is the
    /// Legend tab's one, with its label. Witness: no `choose_custom` leaves the
    /// field empty.
    #[test]
    fn choosing_custom_prefills_the_template_from_the_previous_choice() {
        let harness = custom_bench();
        let last = legend_actions(&harness).pop().expect("an action");
        assert_eq!(last.from, LegendTextFrom::Custom);
        assert_eq!(last.template, LegendTextFrom::Units.template().unwrap());
        assert!(harness
            .query_by_label(&tr!("plot-legend-template"))
            .is_some());
        assert_eq!(
            template_field(&harness).value().as_deref(),
            Some(LegendTextFrom::Units.template().unwrap())
        );
    }

    /// Is the formula reminder in the bubble of the "?" right of the Template
    /// field? The pointer is moved along the row until a bubble opens.
    fn memo_beside_the_template_field(harness: &mut egui_kittest::Harness<'static, Bench>) -> bool {
        let field = template_field(harness).rect();
        for step in 0..12 {
            let at = egui::pos2(field.right() + 4.0 + 6.0 * step as f32, field.center().y);
            harness.hover_at(at);
            harness.run();
            harness.run();
            if harness
                .query_by_label(&tr!("plot-math-memo-header"))
                .is_some()
            {
                return true;
            }
        }
        false
    }

    /// The "?" of the Template row follows the formula help preference
    /// (#697), whatever Graph Properties did: shown by default, its reminder
    /// gone once the preference is off. Witness: the Preferences handing a
    /// constant `false` keep the reminder after the preference is off.
    #[test]
    fn the_template_row_follows_the_formula_help_preference() {
        let mut harness = custom_bench();
        harness
            .ctx
            .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        assert!(
            memo_beside_the_template_field(&mut harness),
            "the preference is on: the reminder"
        );
        harness
            .state_mut()
            .state
            .dispatch(Action::SetShowFormulaHelp(false));
        harness.run();
        harness.hover_at(egui::pos2(0.0, 0.0));
        harness.run();
        assert!(
            !memo_beside_the_template_field(&mut harness),
            "the preference is off: no reminder"
        );
    }

    /// Typing pushes nothing; leaving the field pushes exactly one action.
    /// Witness: committing on change pushes one action per keystroke.
    #[test]
    fn the_template_is_committed_once_when_the_field_is_left() {
        let mut harness = custom_bench();
        let before = legend_actions(&harness).len();
        template_field(&harness).focus();
        harness.run();
        template_field(&harness).type_text("*#ln*");
        harness.run();
        assert_eq!(legend_actions(&harness).len(), before, "not while typing");
        harness.key_press(egui::Key::Enter);
        harness.run();
        harness.run();
        let all = legend_actions(&harness);
        assert_eq!(all.len(), before + 1, "exactly one action");
        assert!(
            harness.state().state.preferences_open(),
            "Enter ended the field, not the window"
        );
        let saved = harness.state().state.new_graph_legend_text();
        assert_eq!(saved.from, LegendTextFrom::Custom);
        assert!(saved.template.ends_with("*#ln*"), "{}", saved.template);
    }

    /// The text of the red bubble, found by hovering the field once left.
    fn bubble_after_leaving(typed: &str) -> (bool, egui_kittest::Harness<'static, Bench>) {
        let mut harness = custom_bench();
        template_field(&harness).focus();
        harness.run();
        // Replace the prefilled text.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        if typed.is_empty() {
            harness.key_press(egui::Key::Backspace);
        } else {
            template_field(&harness).type_text(typed);
        }
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        harness.run();
        template_field(&harness).hover();
        harness.run();
        harness.run();
        // The bubble of the red frame says the issue of the shared validation.
        let shown = |message: Option<String>| {
            message.is_some_and(|message| harness.query_by_label(&message).is_some())
        };
        // The shared validation: an empty template is reported, else Typst's diagnosis.
        let issue = if typed.is_empty() {
            Some(stokesforge_app_state::tr!("plot-legend-template-empty"))
        } else {
            stokesforge_render::variables::diagnose_text(typed)
        };
        let red = shown(issue);
        // What the field would say if it forgot the variables.
        let without_preamble = stokesforge_render_egui::formula::diagnose(typed);
        let wrong_red = shown(without_preamble.clone().filter(|_| typed.contains("#ln")));
        assert!(
            !wrong_red,
            "diagnosed without the variables: {without_preamble:?}"
        );
        (red, harness)
    }

    /// S-T3 with the Legend tab's own code: a template that reads the variables
    /// is fine once left. Witness: diagnosing without the variable preamble
    /// flags `#ln`.
    #[test]
    fn a_valid_template_is_not_red_after_leaving_the_field() {
        let (red, harness) = bubble_after_leaving("*#ln*");
        assert!(!red);
        assert_eq!(
            harness.state().state.new_graph_legend_text().template,
            "*#ln*"
        );
    }

    /// An invalid template is red but saved anyway (invariant 10).
    #[test]
    fn an_invalid_template_is_red_and_saved() {
        let (red, harness) = bubble_after_leaving("#(");
        assert!(red);
        assert_eq!(harness.state().state.new_graph_legend_text().template, "#(");
    }

    /// An empty template is red (« empty ») but is saved: the user may want
    /// entries without text.
    #[test]
    fn an_empty_template_is_red_and_still_saved() {
        let (red, harness) = bubble_after_leaving("");
        assert!(red);
        let saved = harness.state().state.new_graph_legend_text();
        assert_eq!(saved.from, LegendTextFrom::Custom);
        assert_eq!(saved.template, "");
    }

    /// S-F7: Escape gives the saved template back and saves nothing. Witness:
    /// committing on any loss of focus saves the typed text.
    #[test]
    fn escape_gives_the_saved_template_back() {
        let mut harness = custom_bench();
        let before = legend_actions(&harness).len();
        template_field(&harness).focus();
        harness.run();
        template_field(&harness).type_text("zzz");
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        harness.run();
        assert_eq!(legend_actions(&harness).len(), before, "no action");
        assert_eq!(
            template_field(&harness).value().as_deref(),
            Some(LegendTextFrom::Units.template().unwrap())
        );
    }

    /// Switching to another choice keeps the stored template; Custom finds it
    /// again, without being overwritten by a prefill.
    #[test]
    fn another_choice_keeps_the_template_and_custom_finds_it_again() {
        let mut harness = custom_bench();
        template_field(&harness).focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        template_field(&harness).type_text("*#ln*");
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        harness.run();
        pick_legend_choice(
            &mut harness,
            &LegendTextFrom::Custom,
            &LegendTextFrom::Comments,
        );
        let saved = harness.state().state.new_graph_legend_text();
        assert_eq!(saved.from, LegendTextFrom::Comments);
        assert_eq!(saved.template, "*#ln*");
        pick_legend_choice(
            &mut harness,
            &LegendTextFrom::Comments,
            &LegendTextFrom::Custom,
        );
        let saved = harness.state().state.new_graph_legend_text();
        assert_eq!(saved.from, LegendTextFrom::Custom);
        assert_eq!(saved.template, "*#ln*");
    }

    // -- Folders rubric (#148, lot C) --

    /// A bench whose preferences file lives in a fresh folder holding two of the
    /// application's files.
    fn folders_bench() -> (tempfile::TempDir, egui_kittest::Harness<'static, Bench>) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferences.json");
        std::fs::write(&file, "{}").unwrap();
        std::fs::write(dir.path().join("couleurs.json"), "{}").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        let harness = bench_with(stokesforge_app_state::preferences::Preferences::load_from(
            Some(file),
        ));
        (dir, harness)
    }

    fn go_to_folders(harness: &mut egui_kittest::Harness<'static, Bench>) {
        harness.get_by_label(&tr!("preferences-folders")).click();
        harness.run();
    }

    /// The rubric shows the configuration folder (the one of the preferences file),
    /// its files with what they hold, the recovery row and the three default
    /// folders.
    #[test]
    fn the_folders_rubric_shows_the_configuration_folder_its_files_and_the_three_rows() {
        let (dir, mut harness) = folders_bench();
        go_to_folders(&mut harness);
        harness.get_by_label(&dir.path().display().to_string());
        harness.get_by_label(&tr!("preferences-folders-open"));
        harness.get_by_label(&format!(
            "preferences.json · {}",
            tr!("preferences-folders-file-preferences")
        ));
        harness.get_by_label(&format!(
            "couleurs.json · {}",
            tr!("preferences-folders-file-colors")
        ));
        harness.get_by_label("notes.txt");
        harness.get_by_label(&tr!("preferences-folders-recovery"));
        harness.get_by_label(&tr!("preferences-folders-projects"));
        harness.get_by_label(&tr!("preferences-folders-import"));
        harness.get_by_label(&tr!("preferences-folders-export"));
        assert_eq!(
            harness
                .query_all_by_label(&tr!("preferences-folders-browse"))
                .count(),
            3,
            "one Browse… per default folder"
        );
    }

    /// Open Folder asks the shell to open the configuration folder.
    #[test]
    fn open_folder_asks_for_the_configuration_folder() {
        let (dir, mut harness) = folders_bench();
        go_to_folders(&mut harness);
        harness
            .get_by_label(&tr!("preferences-folders-open"))
            .click();
        harness.run();
        assert!(harness
            .state()
            .seen
            .contains(&Action::OpenFolder(dir.path().to_path_buf())));
    }

    /// Browse… asks for a folder picker of its own kind.
    #[test]
    fn browse_asks_for_a_folder_of_its_kind() {
        let (_dir, mut harness) = folders_bench();
        go_to_folders(&mut harness);
        let label = tr!("preferences-folders-browse");
        let browse: Vec<_> = harness.query_all_by_label(&label).collect();
        browse[1].click();
        harness.run();
        assert!(harness.state().seen.contains(&Action::PickFile(
            PickRequest::ChooseDefaultFolder {
                kind: FolderKind::Import
            }
        )));
    }

    /// Typing in a field writes the default when the field loses the focus (Enter).
    #[test]
    fn a_typed_default_folder_is_written_on_enter() {
        use egui::accesskit::Role;
        let (_dir, mut harness) = folders_bench();
        go_to_folders(&mut harness);
        let fields: Vec<_> = harness.query_all_by_role(Role::TextInput).collect();
        assert_eq!(fields.len(), 3);
        fields[2].focus();
        harness.run();
        harness
            .query_all_by_role(Role::TextInput)
            .nth(2)
            .unwrap()
            .type_text("/figures");
        harness.run();
        assert_eq!(
            harness.state().state.default_folder(FolderKind::Export),
            None,
            "not written while typing"
        );
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().state.default_folder(FolderKind::Export),
            Some("/figures")
        );
        assert_eq!(
            harness.state().state.default_folder(FolderKind::Projects),
            None
        );
    }

    /// What to read when the note of the missing Import folder never shows up.
    fn missing_note_report(
        harness: &egui_kittest::Harness<'_, Bench>,
        note: &str,
        elapsed: std::time::Duration,
        frames: u32,
    ) -> String {
        let id = egui::Id::new(("preferences_folder_buffer", FolderKind::Import)).with("probe");
        let probe: Option<FolderProbe> = Slot::<ProbeKey>::get(&harness.ctx, id);
        let probe = match probe {
            Some(probe) => format!(
                "text={:?} shown={:?} answer={:?} age={:?}",
                probe.text,
                probe.shown,
                *probe.answer.lock().unwrap_or_else(|err| err.into_inner()),
                probe.at.elapsed()
            ),
            None => "no probe exists".to_owned(),
        };
        format!(
            "the note never appeared: searched {note:?}; elapsed {elapsed:?} over {frames} frames; \
             folders page on screen: {}; Import default: {:?}; Import probe: {probe}",
            harness
                .query_by_label(&tr!("preferences-folders-default"))
                .is_some(),
            harness.state().state.default_folder(FolderKind::Import),
        )
    }

    /// A default that is not a folder gets the note "Folder not found"; one that is
    /// does not. The disk is looked at on a thread: the frames are repeated until
    /// it has answered, within a real-time deadline. The failure message reports
    /// the probe state, because this test failed once on CI with no known cause
    /// (#447; see "Intermittent tests" in `docs/tests.md`).
    #[test]
    fn a_missing_default_folder_gets_a_note_and_an_existing_one_does_not() {
        let (dir, mut harness) = folders_bench();
        go_to_folders(&mut harness);
        let note = tr!("preferences-folders-not-found");
        harness
            .state_mut()
            .state
            .dispatch(Action::SetDefaultFolder {
                kind: FolderKind::Import,
                folder: dir.path().join("absent").display().to_string(),
            });
        harness
            .state_mut()
            .state
            .dispatch(Action::SetDefaultFolder {
                kind: FolderKind::Export,
                folder: dir.path().display().to_string(),
            });
        let started = std::time::Instant::now();
        let deadline = std::time::Duration::from_secs(30);
        let mut frames = 0_u32;
        while harness.query_by_label(&note).is_none() {
            assert!(
                started.elapsed() < deadline,
                "{}",
                missing_note_report(&harness, &note, started.elapsed(), frames)
            );
            harness.run();
            frames += 1;
            if harness.query_by_label(&note).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            harness.query_all_by_label(&note).count(),
            1,
            "witness: only the missing folder has it"
        );
    }

    // -- The shell side: answers of the pickers, Open Folder --

    fn app_on_file(
        file: &std::path::Path,
    ) -> (stokesforge_session::Session, crate::app::StokesForgeApp) {
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Folders").unwrap(),
            None,
        )
        .unwrap();
        let state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            stokesforge_app_state::preferences::Preferences::load_from(Some(file.to_path_buf())),
        )
        .unwrap();
        (session, crate::app::StokesForgeApp::new(state))
    }

    /// Polls the (fake) picker until it has answered.
    fn answer(
        app: &mut crate::app::StokesForgeApp,
        request: PickRequest,
        picked: Option<Vec<std::path::PathBuf>>,
    ) {
        app.file_picker.start_fake(request, picked);
        let ctx = egui::Context::default();
        for _ in 0..500 {
            let mut actions = Vec::new();
            app.poll_file_picker(&ctx, &mut actions);
            if !app.file_picker.is_open() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the fake picker never answered");
    }

    /// A chosen file feeds the memory of its kind; a cancelled dialog changes
    /// nothing; choosing a default folder sets it (and feeds nothing).
    #[test]
    fn the_answers_of_the_pickers_feed_the_memory_cancel_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (session, mut app) = app_on_file(&dir.path().join("preferences.json"));
        let open_candidates = |app: &crate::app::StokesForgeApp| {
            app.state.folder_candidates(&PickRequest::OpenProject)
        };
        answer(&mut app, PickRequest::OpenProject, None);
        assert_eq!(open_candidates(&app).session_last, None, "cancelled");
        answer(
            &mut app,
            PickRequest::OpenProject,
            Some(vec![std::path::PathBuf::from("/work/a.stf")]),
        );
        assert_eq!(
            open_candidates(&app).session_last,
            Some(std::path::PathBuf::from("/work"))
        );
        answer(&mut app, PickRequest::OpenProject, None);
        assert_eq!(
            open_candidates(&app).session_last,
            Some(std::path::PathBuf::from("/work")),
            "a later cancel keeps it"
        );
        answer(
            &mut app,
            PickRequest::ChooseDefaultFolder {
                kind: FolderKind::Export,
            },
            Some(vec![std::path::PathBuf::from("/figs")]),
        );
        assert_eq!(app.state.default_folder(FolderKind::Export), Some("/figs"));
        assert_eq!(open_candidates(&app).session_last, Some("/work".into()));
        session.shutdown().unwrap();
    }

    thread_local! {
        static OPENED: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn record_open(folder: &std::path::Path) -> std::io::Result<()> {
        OPENED.with(|opened| opened.borrow_mut().push(folder.to_path_buf()));
        Ok(())
    }

    fn refuse_open(_: &std::path::Path) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "no",
        ))
    }

    /// `Action::OpenFolder` goes to the shell's opener; its failure is told in the
    /// status bar.
    #[test]
    fn open_folder_goes_to_the_opener_and_a_failure_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let (session, mut app) = app_on_file(&dir.path().join("preferences.json"));
        let ctx = egui::Context::default();
        app.folder_opener = record_open;
        app.dispatch_actions(&ctx, vec![Action::OpenFolder(dir.path().to_path_buf())]);
        OPENED.with(|opened| assert_eq!(*opened.borrow(), [dir.path().to_path_buf()]));
        assert!(app.state.status().is_none_or(|status| !status.is_error()));
        app.folder_opener = refuse_open;
        app.dispatch_actions(&ctx, vec![Action::OpenFolder(dir.path().to_path_buf())]);
        let status = app.state.status().expect("a message");
        assert!(status.is_error());
        assert!(status
            .text
            .contains(&stokesforge_app_state::errors::io::error_message(
                &std::io::Error::new(std::io::ErrorKind::PermissionDenied, "no")
            )));
        session.shutdown().unwrap();
    }

    /// The real opener creates a missing folder first (no program is started
    /// when the folder cannot be created).
    #[test]
    fn the_real_opener_creates_the_folder_and_fails_cleanly_when_it_cannot() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("file");
        std::fs::write(&blocked, "x").unwrap();
        assert!(crate::app::open_folder_in_file_manager(&blocked.join("inside")).is_err());
    }

    /// Display > New has a « Default theme » row (#542): it shows the setting
    /// that « Use for new graphs » of Graph Properties writes, and choosing in
    /// it writes the same setting.
    #[test]
    fn the_default_theme_row_shows_and_sets_the_use_for_new_graphs_setting() {
        let mut harness = bench();
        harness
            .state_mut()
            .state
            .dispatch(Action::SetDefaultThemeKey(Some(
                stokesforge_app_state::themes::ThemeKey::Software(1),
            )));
        go_to_display(&mut harness, &tr!("preferences-display-new"));
        harness.get_by_label(&tr!("preferences-new-graph-theme"));
        // Five themes: the choice is a dropdown list; open it, every theme is listed.
        harness
            .query_all_by_role(egui::accesskit::Role::ComboBox)
            .next()
            .expect("the default theme list")
            .click();
        harness.run();
        harness.get_by_label(&tr!("plot-theme-article"));
        harness
            .get_by_label(&tr!("plot-theme-presentation"))
            .click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .state
                .new_graph_theme()
                .map(|(reference, _)| reference),
            Some(stokesforge_app_state::user_themes::ThemeRef::Builtin(3)),
            "the same setting as Use for new graphs"
        );
        assert!(harness.state().seen.iter().any(|action| matches!(
            action,
            Action::SetDefaultThemeKey(Some(stokesforge_app_state::themes::ThemeKey::Software(3)))
        )));
    }

    /// The LibreOffice module section (#577), on a scripted LibreOffice.
    mod office_tests {
        use super::*;
        use egui_kittest::kittest::NodeT as _;
        use std::path::{Path, PathBuf};
        use std::sync::{mpsc, Mutex};
        use stokesforge_app_state::office_package::current_version;
        use stokesforge_app_state::state::office_module::{
            OfficeCause, OfficeJob, OfficeSystem, UnopkgOutput,
        };

        /// A LibreOffice that keeps what is "installed" in memory.
        pub(super) struct Scripted {
            unopkg: bool,
            running: bool,
            pub installed: Mutex<Option<String>>,
            pub add_fails: Mutex<Option<OfficeCause>>,
            pub calls: Mutex<Vec<String>>,
            pub gate: Mutex<Option<mpsc::Receiver<()>>>,
        }

        impl Scripted {
            pub fn absent() -> Self {
                Self::with(false, false, None)
            }
            pub fn with(unopkg: bool, running: bool, installed: Option<&str>) -> Self {
                Self {
                    unopkg,
                    running,
                    installed: Mutex::new(installed.map(str::to_owned)),
                    add_fails: Mutex::new(None),
                    calls: Mutex::new(Vec::new()),
                    gate: Mutex::new(None),
                }
            }
            pub fn runs(&self, what: &str) -> usize {
                self.calls
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|c| *c == what)
                    .count()
            }
        }

        impl OfficeSystem for Scripted {
            fn find_unopkg(&self) -> Option<PathBuf> {
                self.unopkg.then(|| PathBuf::from("/usr/bin/unopkg"))
            }
            fn office_running(&self) -> bool {
                self.running
            }
            fn run_unopkg(&self, _: &Path, args: &[String]) -> Result<UnopkgOutput, OfficeCause> {
                self.calls.lock().unwrap().push(args[0].clone());
                if let Some(gate) = self.gate.lock().unwrap().take() {
                    let _ = gate.recv();
                }
                let done = |code, stdout: String, stderr: &str| {
                    Ok(UnopkgOutput {
                        code: Some(code),
                        stdout,
                        stderr: stderr.to_owned(),
                    })
                };
                match args[0].as_str() {
                    "list" => match self.installed.lock().unwrap().clone() {
                        Some(version) => done(
                            0,
                            format!(
                                "Identifier: org.stokesforge.libreoffice\n  Version: {version}\n"
                            ),
                            "",
                        ),
                        None => done(1, String::new(), "There is no such extension deployed\n"),
                    },
                    "add" => match self.add_fails.lock().unwrap().clone() {
                        Some(cause) => Err(cause),
                        None => {
                            *self.installed.lock().unwrap() = Some(current_version().to_owned());
                            done(0, String::new(), "")
                        }
                    },
                    _ => {
                        *self.installed.lock().unwrap() = None;
                        done(0, String::new(), "")
                    }
                }
            }
            fn stage_package(&self, _: &[u8]) -> std::io::Result<PathBuf> {
                Ok(PathBuf::from("/tmp/stokesforge.oxt"))
            }
            fn unstage_package(&self, _: &Path) {}
            fn program(&self) -> PathBuf {
                PathBuf::from("/opt/stokesforge/current/stokesforge-app")
            }
        }

        /// Runs frames until no job is under way (the reply comes from a thread).
        pub(super) fn settle(harness: &mut egui_kittest::Harness<'static, Bench>) {
            for _ in 0..5000 {
                harness.step();
                if harness.state().state.office_module().running().is_none() {
                    break;
                }
                std::thread::yield_now();
            }
            harness.run();
        }

        fn present(harness: &egui_kittest::Harness<'static, Bench>, key: &str) -> bool {
            harness.query_by_label(&tr_key(key)).is_some()
        }

        fn tr_key(key: &str) -> String {
            match key {
                "install" => tr!("office-module-install"),
                "update" => tr!("office-module-update"),
                "remove" => tr!("office-module-remove"),
                _ => unreachable!(),
            }
        }

        fn enabled(harness: &egui_kittest::Harness<'static, Bench>, label: &str) -> bool {
            !harness.get_by_label(label).accesskit_node().is_disabled()
        }

        /// Each status paints its own set of buttons, and only those.
        /// Witness: painting Remove for every status fails the first two cases.
        #[test]
        fn each_status_paints_its_own_buttons() {
            // (scripted LibreOffice, status text, install?, update?, remove?)
            let version = current_version();
            let cases = [
                (
                    Scripted::with(true, false, None),
                    tr!("office-module-not-installed"),
                    true,
                    false,
                    false,
                ),
                (
                    Scripted::with(true, false, Some(version)),
                    tr!("office-module-installed"),
                    false,
                    false,
                    true,
                ),
                (
                    Scripted::with(true, false, Some("0.0.1")),
                    tr!("office-module-other-version", version = "0.0.1"),
                    false,
                    true,
                    true,
                ),
                (
                    Scripted::with(false, false, None),
                    tr!("office-module-no-office"),
                    true,
                    false,
                    false,
                ),
                (
                    Scripted::with(true, true, None),
                    tr!("office-module-unknown-open"),
                    true,
                    false,
                    true,
                ),
            ];
            for (office, status, install, update, remove) in cases {
                let harness = office_bench(std::sync::Arc::new(office));
                harness.get_by_label(&status);
                assert_eq!(present(&harness, "install"), install, "{status}");
                assert_eq!(present(&harness, "update"), update, "{status}");
                assert_eq!(present(&harness, "remove"), remove, "{status}");
            }
        }

        /// No LibreOffice: Install is greyed, with its reason as tooltip text.
        #[test]
        fn without_libreoffice_install_is_greyed() {
            let harness = office_bench(std::sync::Arc::new(Scripted::absent()));
            assert!(!enabled(&harness, &tr!("office-module-install")));
        }

        /// Install then Remove from the buttons: after each job the status is
        /// read again, and the buttons follow.
        #[test]
        fn install_and_remove_read_the_status_again() {
            let office = std::sync::Arc::new(Scripted::with(true, false, None));
            let mut harness = office_bench(office.clone());
            assert_eq!(office.runs("list"), 1, "one look when the page opens");
            harness.get_by_label(&tr!("office-module-install")).click();
            settle(&mut harness);
            assert_eq!(office.runs("add"), 1);
            assert_eq!(office.runs("list"), 2, "looked at again after the add");
            harness.get_by_label(&tr!("office-module-installed"));
            assert!(!present(&harness, "install") && present(&harness, "remove"));
            harness.get_by_label(&tr!("office-module-remove")).click();
            settle(&mut harness);
            assert_eq!(office.runs("remove"), 1, "Remove asks nothing");
            assert_eq!(office.runs("list"), 3);
            harness.get_by_label(&tr!("office-module-not-installed"));
        }

        /// While a job runs the buttons are greyed and the status says what is done;
        /// a second click does nothing.
        #[test]
        fn a_running_job_greys_the_buttons() {
            let office = std::sync::Arc::new(Scripted::with(true, false, Some("0.0.1")));
            let mut harness = office_bench(office.clone());
            let (release, gate) = mpsc::channel();
            *office.gate.lock().unwrap() = Some(gate);
            harness.get_by_label(&tr!("office-module-remove")).click();
            for _ in 0..20 {
                harness.step();
            }
            harness.get_by_label(&tr!("office-module-removing"));
            assert!(!enabled(&harness, &tr!("office-module-remove")));
            assert!(!enabled(&harness, &tr!("office-module-update")));
            release.send(()).unwrap();
            settle(&mut harness);
            assert_eq!(office.runs("remove"), 1);
            harness.get_by_label(&tr!("office-module-not-installed"));
        }

        /// A failure puts its reason in the status and brings the buttons back.
        #[test]
        fn a_failure_shows_its_reason_and_keeps_the_buttons() {
            let office = std::sync::Arc::new(Scripted::with(true, false, None));
            let mut harness = office_bench(office.clone());
            *office.add_fails.lock().unwrap() = Some(OfficeCause::TimedOut);
            harness.get_by_label(&tr!("office-module-install")).click();
            settle(&mut harness);
            harness.get_by_label(&tr!(
                "error-office-install",
                cause = tr!("error-office-timed-out")
            ));
            assert!(enabled(&harness, &tr!("office-module-install")));
            assert!(!present(&harness, "remove"));
        }

        /// LibreOffice open: nothing is run, the page asks to close it.
        #[test]
        fn an_open_libreoffice_asks_to_close_it() {
            let office = std::sync::Arc::new(Scripted::with(true, true, None));
            let mut harness = office_bench(office.clone());
            harness.get_by_label(&tr!("office-module-install")).click();
            settle(&mut harness);
            harness.get_by_label(&tr!("office-module-close-office"));
            assert_eq!(office.runs("add") + office.runs("list"), 0);
        }

        /// One look per visit of the page, never on a timer.
        #[test]
        fn the_page_looks_once_per_visit() {
            let office = std::sync::Arc::new(Scripted::with(true, false, None));
            let mut harness = office_bench(office.clone());
            for _ in 0..30 {
                harness.step();
            }
            assert_eq!(office.runs("list"), 1);
            harness.get_by_label(&tr!("preferences-general")).click();
            harness.run();
            go_to_export(&mut harness);
            settle(&mut harness);
            assert_eq!(office.runs("list"), 2);
            assert_eq!(
                harness
                    .state()
                    .seen
                    .iter()
                    .filter(|a| **a == Action::OfficeModule(OfficeJob::Look))
                    .count(),
                2
            );
        }

        /// The shell runs a job on its own `office_system`, never anywhere else.
        #[test]
        fn the_shell_starts_the_job_on_its_system() {
            let dir = tempfile::tempdir().unwrap();
            let (session, mut app) = app_on_file(&dir.path().join("preferences.json"));
            let office = std::sync::Arc::new(Scripted::with(true, false, None));
            app.office_system = office.clone();
            app.state.set_office_module_shown_for_test(true);
            let ctx = egui::Context::default();
            app.dispatch_actions(&ctx, vec![Action::OfficeModule(OfficeJob::Look)]);
            while app.state.office_module().running().is_some() {
                app.state.poll_office_module();
                std::thread::yield_now();
            }
            assert_eq!(office.runs("list"), 1);
            session.shutdown().unwrap();
        }

        /// Where the section is off (macOS) it is not there at all.
        #[test]
        fn nothing_is_shown_where_the_section_is_off() {
            let mut harness = bench();
            harness
                .state_mut()
                .state
                .set_office_module_shown_for_test(false);
            go_to_export(&mut harness);
            assert!(harness
                .query_by_label(&tr!("preferences-office-module"))
                .is_none());
            assert!(harness.state().seen.is_empty());
            harness
                .state_mut()
                .state
                .set_office_module_shown_for_test(true);
            harness.run();
            harness.get_by_label(&tr!("preferences-office-module"));
        }
    }
}
