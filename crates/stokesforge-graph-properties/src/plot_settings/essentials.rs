//! The Essentials page (#686): the settings changed most, in framed blocks for
//! the graph, each axis with a scale of its own and the legend. Every row is
//! the one of the detailed page.

use super::axes_page::{drawn_of, own_scale_parts, target_axis};
use super::axis_scale::axis_scale_rows;
use super::fields::salted_formula_field;
use super::graph_page::global_text_rows;
use super::legend_page::{legend_frame_row, legend_position_row};
use super::size_page::figure_total_row;
use super::PanelBounds;
use stokesforge_app_state::cell_sides::{self, PLACES};
use stokesforge_app_state::frame_sizes::SizeLock;
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::state::{PlotAxis, PlotSettingsTab};
use stokesforge_app_state::tr;
use stokesforge_core::Tree;
use stokesforge_plot::PlotSpec;
use stokesforge_render_egui::FigureLayout;
use stokesforge_widgets::form::form_fixed;
use stokesforge_widgets::target_page::{Pick, TargetPage};
use stokesforge_widgets::theme;

/// The labels column, the same in every block so the fields never move.
const LABELS: f32 = 96.0;
/// A column narrower than this wraps its rows: one column below twice this.
const MIN_COLUMN: f32 = 280.0;
const MAX_COLUMN: f32 = 420.0;
const GUTTER: f32 = 2.0 * theme::SPACE_SECTION;

/// A framed, titled box.
fn block(ui: &mut egui::Ui, title: String, add: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let commit = egui::Frame::group(ui.style())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::section_heading(title));
            add(ui)
        })
        .inner;
    ui.add_space(theme::SPACE_SECTION);
    commit
}

/// What the blocks read besides the draft.
pub(super) struct Essentials<'a> {
    pub(super) tree: &'a Tree,
    pub(super) layout: Option<&'a FigureLayout>,
    pub(super) size_lock: &'a mut Option<SizeLock>,
    pub(super) unit: LengthUnit,
    pub(super) bounds: &'a [PanelBounds],
    pub(super) pick: &'a Pick,
}

pub(super) fn essentials_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    mut inputs: Essentials<'_>,
) -> bool {
    theme::page_scroll_area()
        .id_salt("plot_essentials")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Room for the right edge of the frames.
            let width = ui.available_width() - theme::SPACE_ITEM;
            let mut commit = false;
            if width >= 2.0 * MIN_COLUMN + GUTTER {
                let column = ((width - GUTTER) / 2.0).min(MAX_COLUMN).floor();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GUTTER;
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        commit |= graph_block(ui, spec, &mut inputs);
                        commit |= legend_block(ui, spec);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        commit |= axis_blocks(ui, spec, &inputs);
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.set_max_width(width.min(MAX_COLUMN));
                    commit |= graph_block(ui, spec, &mut inputs);
                    commit |= axis_blocks(ui, spec, &inputs);
                    commit |= legend_block(ui, spec);
                });
            }
            commit
        })
        .inner
}

fn graph_block(ui: &mut egui::Ui, spec: &mut PlotSpec, inputs: &mut Essentials<'_>) -> bool {
    block(ui, PlotSettingsTab::Graph.label(), |ui| {
        form_fixed(ui, LABELS, |form| {
            let mut commit = salted_formula_field(
                form,
                Some(egui::Id::new("essentials_graph_title")),
                &tr!("plot-general-title"),
                &tr!("plot-general-title", "hint"),
                &mut spec.title,
            );
            commit |= figure_total_row(
                form,
                (inputs.tree, inputs.layout),
                spec,
                inputs.size_lock,
                inputs.unit,
            );
            commit |= global_text_rows(form, spec);
            commit
        })
    })
}

/// One block per axis that has settings of its own: a mirror side has none, a
/// hidden axis keeps its own.
fn axis_blocks(ui: &mut egui::Ui, spec: &mut PlotSpec, inputs: &Essentials<'_>) -> bool {
    let mut commit = false;
    let layers = spec.panels.len();
    for layer in 0..layers {
        if layers > 1 {
            ui.label(theme::section_heading(tr!(
                "object-manager-layer",
                index = (layer + 1)
            )));
        }
        for place in PLACES {
            let axis = PlotAxis::from_side(place);
            if target_axis(spec, layer, axis).is_some() {
                let title = tr!("plot-target-axis", side = axis.key());
                commit |= block(ui, title, |ui| axis_block(ui, spec, (layer, axis), inputs));
            }
        }
    }
    commit
}

fn axis_block(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    (layer, place): (usize, PlotAxis),
    inputs: &Essentials<'_>,
) -> bool {
    let Some(side) = cell_sides::sides(spec, layer)
        .into_iter()
        .find(|side| side.place == place.side())
    else {
        return false;
    };
    let (Some(field), Some(panel)) = (side.field, spec.panels.get_mut(layer)) else {
        return false;
    };
    let bounds = inputs.bounds.iter().find(|bounds| bounds.index == layer);
    let drawn = drawn_of(bounds.copied(), side.own_scale, field);
    let (own, axis) = if side.own_scale {
        own_scale_parts(panel, field)
    } else {
        (None, panel.axis_mut(field))
    };
    let page = TargetPage::new((layer, field), inputs.pick);
    form_fixed(ui, LABELS, |form| {
        let mut commit = salted_formula_field(
            form,
            Some(egui::Id::new(("essentials_axis_title", layer, field))),
            &tr!("plot-axes-title"),
            &tr!("plot-axes-title", "hint"),
            &mut axis.label,
        );
        commit |= axis_scale_rows(form, &page, axis, drawn, own, (layer, place));
        commit
    })
}

fn legend_block(ui: &mut egui::Ui, spec: &mut PlotSpec) -> bool {
    let layers = spec.panels.len();
    block(ui, PlotSettingsTab::Legend.label(), |ui| {
        let mut commit = false;
        for layer in 0..layers {
            if layers > 1 {
                ui.label(theme::section_heading(tr!(
                    "object-manager-layer",
                    index = (layer + 1)
                )));
            }
            let Some(panel) = spec.panels.get_mut(layer) else {
                continue;
            };
            commit |= form_fixed(ui, LABELS, |form| {
                let legend = &mut panel.legend;
                let mut commit = form.checkbox(&mut legend.visible, tr!("plot-legend-show"), None);
                commit |= legend_position_row(form, legend, ("essentials_legend_position", layer));
                commit |= legend_frame_row(form, legend);
                commit
            });
        }
        commit
    })
}
