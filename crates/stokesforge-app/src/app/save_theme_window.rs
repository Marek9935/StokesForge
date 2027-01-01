//! **Save <Graph> as Theme** (#635): the theme name (an existing one is
//! replaced, a new one is saved in User), the parts to keep, the yellow summary
//! of what a replacement changes, Replace or Save. The only window that writes a
//! style from a graph. A child modal of Apply Theme and of the Theme tab.

use eframe::egui;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::themes::{
    default_save_parts, part_hint, part_name, parts_list, replace_question,
};
use stokesforge_app_state::tr;
use stokesforge_plot::ThemePart;

use super::dialogs::{
    modal_dialog_with, DialogFooter, DialogNature, DialogOutcome, InteractiveSize, SizeClass,
};
use stokesforge_widgets::theme;

/// Paints the window while it is open.
pub(super) fn save_theme_window(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
) {
    let Some(opened) = state.save_theme_window().cloned() else {
        return;
    };
    let mut window = opened.clone();
    // A name that exists presets the parts to that theme's; leaving it for a
    // new name puts the default back.
    let norm = |s: &str| s.trim().to_lowercase();
    if norm(&window.name) != norm(&window.preset_for) {
        match state.theme_parts_named(&window.name) {
            Some(parts) => window.parts = parts,
            None => {
                if state.theme_parts_named(&window.preset_for).is_some() {
                    window.parts = default_save_parts();
                }
            }
        }
        window.preset_for = window.name.clone();
    }
    let summary = state.save_summary(&window);
    let mut names: Vec<String> = Vec::new();
    for item in state.theme_items() {
        if !names.contains(&item.name) {
            names.push(item.name);
        }
    }
    let usable = !window.name.trim().is_empty() && !window.parts.is_empty();
    let reason = if window.name.trim().is_empty() {
        tr!("themes-save-reason-name")
    } else {
        tr!("themes-save-reason-parts")
    };
    let (verb, hint) = if summary.is_some() {
        (
            tr!("themes-replace-verb"),
            tr!("themes-replace-verb", "hint"),
        )
    } else {
        (tr!("themes-save-verb"), tr!("themes-save-verb", "hint"))
    };
    let graph_name = state.graph_name(window.graph);
    let title = tr!("themes-save-title", graph = graph_name.as_str());
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_save_theme"),
        &title,
        DialogNature::Draft(InteractiveSize::Class(SizeClass::Large)),
        DialogFooter::gated(&verb, &hint, usable, &reason),
        |_| {},
        |ui| {
            ui.horizontal(|ui| {
                ui.label(tr!("themes-save-field"));
                ui.add(
                    // CARET-IN-VIEW(#681): small dialog that does not scroll
                    egui::TextEdit::singleline(&mut window.name)
                        .hint_text(tr!("themes-save-field-hint"))
                        .desired_width(theme::FieldWidth::Medium.points(ui)),
                );
                stokesforge_widgets::form::drop_list(
                    ui,
                    egui::ComboBox::from_id_salt("save_theme_names")
                        .selected_text(tr!("themes-save-existing")),
                    |ui| {
                        for name in &names {
                            if ui
                                .add(stokesforge_widgets::menu_sections::MenuEntry::new(name))
                                .clicked()
                            {
                                window.name = name.clone();
                            }
                        }
                    },
                );
            });
            ui.add_space(theme::SPACE_SECTION);
            ui.label(theme::section_heading(tr!("themes-save-parts")));
            for part in ThemePart::ALL {
                let mut on = window.parts.contains(part);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, part_name(part)).changed() {
                        window.parts = window.parts.set(part, on);
                    }
                    let hint = part_hint(part);
                    ui.add(egui::Label::new(theme::secondary_text(hint.as_str())).truncate())
                        .on_hover_text(hint);
                });
            }
            ui.add_space(theme::SPACE_SECTION);
            let dark = ui.visuals().dark_mode;
            egui::Frame::new()
                .fill(theme::import_warning_fill(dark))
                .stroke(egui::Stroke::new(1.0, theme::warning_color(dark)))
                .corner_radius(4.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match &summary {
                        Some(boxed) => {
                            ui.label(theme::bold(replace_question(&boxed.name, window.parts)));
                            if boxed.changes.is_empty() {
                                ui.label(format!("• {}", tr!("themes-nothing-differs")));
                            }
                            for line in &boxed.changes {
                                ui.label(format!("• {line}"));
                            }
                            if !boxed.untouched.is_empty() {
                                ui.label(theme::secondary_text(tr!(
                                    "themes-untouched",
                                    parts = parts_list(boxed.untouched)
                                )));
                            }
                            if boxed.default_stays {
                                ui.label(theme::secondary_text(tr!(
                                    "themes-save-default-stays",
                                    name = boxed.name.clone()
                                )));
                            }
                            if boxed.in_file {
                                ui.label(theme::secondary_text(tr!("themes-save-file-note")));
                            }
                        }
                        None => {
                            ui.label(theme::bold(tr!(
                                "themes-save-new",
                                parts = parts_list(window.parts)
                            )));
                            // A name only a Default theme bears (#649).
                            if state.names_a_default_theme(&window.name) {
                                ui.label(theme::secondary_text(tr!(
                                    "themes-save-default-note",
                                    name = window.name.trim().to_string()
                                )));
                            }
                        }
                    }
                });
        },
    );
    if window != opened {
        if let Some(stored) = state.save_theme_window_mut() {
            *stored = window.clone();
        }
    }
    match outcome {
        DialogOutcome::Open => {}
        DialogOutcome::Accept => actions.push(Action::SaveGraphAsTheme {
            graph: window.graph,
            name: window.name.clone(),
            parts: window.parts,
        }),
        DialogOutcome::Cancel => actions.push(Action::CloseSaveTheme),
    }
}
