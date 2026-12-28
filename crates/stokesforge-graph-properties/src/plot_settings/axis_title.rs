//! The title rows of an axis.

use super::fields::{formula_field, text_size_row, TextBasis};
use stokesforge_app_state::tr;
use stokesforge_plot::AxisSpec;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::Form;
use stokesforge_widgets::target_page::TargetPage;

/// The title of an axis, its colour and its size.
pub(super) fn axis_title_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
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
    commit
}
