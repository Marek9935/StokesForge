//! The legend template field and the Typst formula help (#670): drawn by the
//! Legend tab of Graph Properties and by the Preferences (#502), and the help icon
//! by every formula field of Graph Properties.
//!
//! Neither reads any egui memory: the preference "show the formula help" comes in
//! as a parameter, read by the window that owns the preference.

use stokesforge_app_state::tr;
use stokesforge_widgets::field_state::{self, FieldIssue};
use stokesforge_widgets::form::Form;
use stokesforge_widgets::hover_help::{help_text, hover_help};
use stokesforge_widgets::icons::ICON_SIZE;
use stokesforge_widgets::theme::{table_header, FieldWidth};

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
pub fn formula_help(ui: &mut egui::Ui, hint: &str, hidden: bool) {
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

/// The one validation of a custom legend template (S-T3), shared by the
/// Legend tab of Graph Properties and the Preferences (#502): a later fix
/// applies to both. The template reads variables, so it is checked with them
/// defined; an empty template is reported (the entries have no text) but is
/// allowed.
fn legend_template_issue(template: &str) -> Option<String> {
    if template.is_empty() {
        return Some(tr!("plot-legend-template-empty"));
    }
    stokesforge_render::variables::diagnose_text(template)
}

/// The « Template » row of a custom legend, with its help icon and the shared
/// validation ([`legend_template_issue`]): the one field of the Legend tab and
/// of the Preferences (#502). It is the standard text field
/// ([`field_state::edit_text`]): a draft while focused, committed on leave or
/// Enter (which is consumed, S-N3), given back on Escape (S-F7). A template is
/// never refused; once the field is left, its issue is painted on it (S-T3).
/// Returns the template committed this frame.
pub fn legend_template_field(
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

#[cfg(test)]
mod tests {
    use super::{formula_help, formula_memo_rows, legend_template_issue};
    use stokesforge_app_state::tr;
    use stokesforge_render_egui::formula;
    use stokesforge_ui_testkit::{distinct, image, texts, Text};

    fn is_painted(texts: &[Text], wanted: &str) -> bool {
        texts.iter().any(|t| t.text == wanted)
    }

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

    /// #502, S-T3: the one validation of a legend template. An empty template
    /// is reported (the entries have no text), a broken one says why, a
    /// readable one that reads the variables is fine.
    #[test]
    fn the_template_validation_reads_the_variables() {
        assert_eq!(
            legend_template_issue(""),
            Some(tr!("plot-legend-template-empty"))
        );
        assert_eq!(
            legend_template_issue("#("),
            stokesforge_render::variables::diagnose_text("#(")
        );
        assert!(
            legend_template_issue("#(").is_some(),
            "witness: it is broken"
        );
        assert_eq!(legend_template_issue("*#ln*"), None);
    }
}
