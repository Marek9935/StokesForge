//! Typst formula fields and the text size, automatic value and font rows shared by the pages.

use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_plot::PlotSpec;
use stokesforge_shared_pieces::legend_template::formula_help;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::field_state::{self, FieldIssue};
use stokesforge_widgets::form::Form;
use stokesforge_widgets::icons::ICON_SIZE;
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::theme::FieldWidth;

/// The entries of egui memory this page keeps (#715), each under its own private
/// key: the formula help preference as the body paints it, the two flags the
/// axis pages raise for the window, and the memo of the size layout.
pub(super) struct FormulaHelpHiddenKey;

impl Key for FormulaHelpHiddenKey {
    type Value = bool;
}

/// The Id of the formula help preference: written at the head of
/// [`plot_settings_contents`] from the value the window hands in, read by
/// [`formula_field`].
pub(super) const FORMULA_HELP_HIDDEN_IN_BODY: &str = "stokesforge_formula_help_hidden_in_body";

/// The preference the body of the window handed in this frame.
pub(super) fn formula_help_hidden_in_body(ctx: &egui::Context) -> bool {
    Slot::<FormulaHelpHiddenKey>::get(ctx, egui::Id::new(FORMULA_HELP_HIDDEN_IN_BODY))
        .unwrap_or(false)
}

/// The font field of a form row (#554): the typed field with a searchable
/// list, shared by the General tab and the legend; `font` is `""` for « Graph
/// font ». Returns whether a font was picked. No tooltip: the row has its label
/// (S-M2).
pub(crate) fn font_row(ui: &mut egui::Ui, id_salt: &'static str, font: &mut String) -> bool {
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

/// What an Auto text size starts from in the form (#634): the graph's base
/// sizes times the text scale, the same numbers rendering uses.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextBasis {
    scale: f64,
    base: [f64; 4],
}

impl TextBasis {
    pub(crate) fn of(spec: &PlotSpec) -> Self {
        use stokesforge_plot::TextRole::{AxisTitle, Label, PanelTitle, Title};
        let graph = spec.graph_text();
        Self {
            scale: graph.scale,
            base: [Title, PanelTitle, AxisTitle, Label].map(|role| graph.base_size(role)),
        }
    }

    /// The size an Auto text of `role` is drawn at.
    pub(crate) fn auto_size(self, role: stokesforge_plot::TextRole) -> f64 {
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
pub(super) fn text_size_row(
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

/// A form row whose text field accepts a formula (#197),
/// committed on focus loss; `hint` is its reminder, first line of
/// the help icon for the Typst syntax ([`formula_help`]) placed at the far right (S-T6
/// : the "?" icon alone). The field takes the full width (S-L2), minus the
/// icon's room. Returns `true` if the draft must be committed — see the
/// head doc of `plot_settings_window`.
pub(crate) fn formula_field(
    form: &mut Form<'_>,
    label: &str,
    hint: &str,
    value: &mut String,
) -> bool {
    salted_formula_field(form, None, label, hint, value)
}

/// [`formula_field`] with an id of its own, for a page that shows the same row
/// for several targets.
pub(super) fn salted_formula_field(
    form: &mut Form<'_>,
    id_salt: Option<egui::Id>,
    label: &str,
    hint: &str,
    value: &mut String,
) -> bool {
    form.row(label, |ui| {
        let width = FieldWidth::Full.points(ui) - ICON_SIZE - ui.spacing().item_spacing.x;
        // Each arm calls the helper itself: the #681 guard reads the enclosing call.
        let response = match id_salt {
            Some(salt) => stokesforge_widgets::text_in_view::add(
                ui,
                egui::TextEdit::singleline(value)
                    .id_salt(salt)
                    .desired_width(width),
            ),
            None => stokesforge_widgets::text_in_view::add(
                ui,
                egui::TextEdit::singleline(value).desired_width(width),
            ),
        };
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

/// A "number or Auto" row of the Advanced section (#344): `None` shows
/// "Auto" in gray, emptying the field makes it automatic. Grayed out with `reason`
/// when `enabled` is false (S-G4).
pub(super) fn auto_value_row(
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

#[cfg(test)]
mod tests {
    use super::super::tests::{click_event, is_painted};
    use super::formula_field;
    use stokesforge_app_state::tr;

    use stokesforge_ui_testkit::{image, key, text_exact, texts, Text};
    use stokesforge_widgets::form::form;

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
}
