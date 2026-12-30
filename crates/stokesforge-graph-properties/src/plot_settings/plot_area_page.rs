//! The page of the plot area of a layer.

use super::fields::{formula_field, text_size_row, TextBasis};
use super::size_page::free_layer_rows;
use super::LABEL_WIDTH;
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::tr;
use stokesforge_plot::{LayerPlacement, OverlaySpec, PlotSpec};
use stokesforge_render_egui::FigureLayout;
use stokesforge_widgets::color_picker::PickerEnv;
use stokesforge_widgets::form::form_fixed;
use stokesforge_widgets::target_page::Plain;

/// Layer page: title, its place on a free graph, and gridlines.
pub(super) fn plot_area_settings_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    layer: usize,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
    env: &mut PickerEnv,
) -> bool {
    let scale = TextBasis::of(spec);
    form_fixed(ui, LABEL_WIDTH, |form| {
        let mut commit = false;
        let Some(panel) = spec.panels.get_mut(layer) else {
            return commit;
        };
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
        if spec.layer_placement == LayerPlacement::Free {
            commit |= free_layer_rows(form, spec, layer, layout, unit, env);
        }
        let Some(panel) = spec.panels.get_mut(layer) else {
            return commit;
        };
        form.section(tr!("plot-area-gridlines"));
        // An overlaid layer draws no grid along an axis it does not own (#782).
        let own = |own: fn(&OverlaySpec) -> bool| panel.overlay.as_ref().is_none_or(own);
        let (own_x, own_y) = (own(|o| o.x_top), own(|o| o.y_right));
        for (enabled, value, label) in [
            (
                own_x,
                &mut panel.bottom.grid,
                tr!("plot-area-gridlines-vertical"),
            ),
            (
                own_y,
                &mut panel.left.grid,
                tr!("plot-area-gridlines-horizontal"),
            ),
        ] {
            let row = form.enabled(enabled, |form| form.checkbox(value, label, None));
            row.response
                .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
            commit |= row.inner;
        }
        commit
    })
}
