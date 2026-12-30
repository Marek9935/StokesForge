//! The rows of the Axis sub-tab: the axis, its colour and its title.

use super::fields::{formula_field, text_size_row, TextBasis};
use stokesforge_app_state::tr;
use stokesforge_plot::AxisSpec;
use stokesforge_widgets::color_picker::color_button;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::Form;
use stokesforge_widgets::hover_help::help_beside;
use stokesforge_widgets::target_page::TargetPage;

/// Show axis, the axis colour, then the title with its colour and size.
/// `scale_enabled` is false on an overlaid layer's top / right without its own
/// scale.
pub(super) fn axis_title_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale: TextBasis,
    scale_enabled: bool,
    env: &mut PickerEnv,
) -> bool {
    let mut commit = false;
    commit |= form.field(|ui| {
        ui.add_enabled(
            scale_enabled,
            egui::Checkbox::new(&mut axis.visible, tr!("plot-axes-show-axis")),
        )
        .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"))
        .changed()
    });
    let label = tr!("plot-axes-color");
    commit |= form.row(&label, |ui| {
        help_beside(ui, tr!("plot-axes-color", "hint"), |ui| {
            color_button(
                ui,
                &label,
                &mut axis.tick_color,
                ColorUsage::Text,
                Some(&tr!("plot-color-auto-graph")),
                env,
            )
        })
    });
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
    commit
}
