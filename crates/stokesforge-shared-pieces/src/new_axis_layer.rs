//! The New Axis Layer submenu (#662): in the Graph menu, the graph's right
//! click and the tree of Graph Properties (#686).

use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;
use stokesforge_core::compose::overlays_full;
use stokesforge_core::NodeId;
use stokesforge_plot::PlotSpec;

/// The menu button `title` and its three kinds of layer, over the layer
/// `panel` of `graph`.
pub fn new_axis_layer_menu(
    ui: &mut egui::Ui,
    title: String,
    graph: NodeId,
    spec: Option<&PlotSpec>,
    panel: usize,
    actions: &mut Vec<Action>,
) -> egui::Response {
    ui.menu_button(title, |ui| {
        for (label, hint, x_top, y_right) in [
            (
                tr!("action-new-layer-top-x"),
                tr!("action-new-layer-top-x", "hint"),
                true,
                false,
            ),
            (
                tr!("action-new-layer-right-y"),
                tr!("action-new-layer-right-y", "hint"),
                false,
                true,
            ),
            (
                tr!("action-new-layer-top-x-right-y"),
                tr!("action-new-layer-top-x-right-y", "hint"),
                true,
                true,
            ),
        ] {
            // At most three overlaid layers per box (#168).
            let full = spec.is_some_and(|spec| overlays_full(spec, panel));
            if ui
                .add_enabled(!full, egui::Button::new(label))
                .on_hover_text(hint)
                .on_disabled_hover_text(tr!("menu-new-layer", "disabled"))
                .clicked()
            {
                actions.push(Action::AddLayer {
                    graph,
                    panel,
                    x_top,
                    y_right,
                });
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(tr!("menu-new-layer", "hint"))
}
