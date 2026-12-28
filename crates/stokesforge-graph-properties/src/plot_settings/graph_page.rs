//! The graph-wide page: global colors, font, text scale.

use super::fields::{font_row, formula_field, text_size_row, TextBasis};
use super::size_page::{figure_size_row, plot_area_rows, size_section};
use stokesforge_app_state::frame_sizes::SizeLock;
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_core::Tree;
use stokesforge_plot::PlotSpec;
use stokesforge_render_egui::FigureLayout;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::{form, Form};
use stokesforge_widgets::number_field::auto_number_field_effective;
use stokesforge_widgets::target_page::Plain;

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
pub(super) fn graph_settings_page(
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

#[cfg(test)]
mod tests {
    use super::super::tests::{first_panel, is_painted};
    use super::global_color_rows;
    use stokesforge_app_state::tr;
    use stokesforge_plot::{PanelSpec, PlotSpec};
    use stokesforge_ui_testkit::{image, texts};
    use stokesforge_widgets::color_picker::PickerEnv;
    use stokesforge_widgets::form::form;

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
}
