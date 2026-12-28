//! The page of the plot area of a layer.

use super::fields::{formula_field, text_size_row, TextBasis};
use stokesforge_app_state::tr;
use stokesforge_plot::PanelSpec;
use stokesforge_widgets::form::form;
use stokesforge_widgets::target_page::Plain;

/// Layer page: title and gridlines.
pub(super) fn plot_area_settings_page(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    scale: TextBasis,
) -> bool {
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
