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
use stokesforge_plot::{AxisSide, PlotSpec};
use stokesforge_render_egui::FigureLayout;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::form::form_fixed;
use stokesforge_widgets::target_page::{Pick, TargetPage};
use stokesforge_widgets::theme;

/// The labels column, the same in every block so the fields never move.
const LABELS: f32 = 96.0;
/// Below this the From / To / Auto and figure size rows wrap: one column
/// until two of these fit.
const MIN_COLUMN: f32 = 350.0;
const MAX_COLUMN: f32 = 420.0;
const GUTTER: f32 = 2.0 * theme::SPACE_SECTION;

/// The detailed page a « More… » button asks for; `None` keeps the selected
/// layer or the current axis.
pub(super) struct More {
    pub(super) tab: PlotSettingsTab,
    pub(super) layer: Option<usize>,
    pub(super) axis: Option<PlotAxis>,
}

impl More {
    /// A page of the whole graph or of the selected layer.
    fn page(tab: PlotSettingsTab) -> Self {
        Self {
            tab,
            layer: None,
            axis: None,
        }
    }
}

/// The « More… » buttons of the last pass.
struct MoreButtonsKey;

impl Key for MoreButtonsKey {
    type Value = Vec<egui::Id>;
}

/// A framed, titled box with its « More… » button, which writes `more` in
/// `asked`.
fn block(
    ui: &mut egui::Ui,
    title: String,
    more: More,
    (asked, buttons): (&mut Option<More>, &mut Vec<egui::Id>),
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let commit = egui::Frame::group(ui.style())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::section_heading(title));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button = theme::small_button(ui, tr!("plot-essentials-more"));
                    buttons.push(button.id);
                    if button.clicked() {
                        *asked = Some(more);
                    }
                });
            });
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
    pub(super) asked: &'a mut Option<More>,
    pub(super) buttons: Vec<egui::Id>,
}

pub(super) fn essentials_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    mut inputs: Essentials<'_>,
) -> bool {
    // A « More… » click is noted before any field is drawn, so that a field
    // left by it with an unreadable text stays open (#498).
    let buttons_id = egui::Id::new("essentials_more_buttons");
    let clicked = Slot::<MoreButtonsKey>::get(ui.ctx(), buttons_id)
        .unwrap_or_default()
        .into_iter()
        .any(|id| ui.ctx().read_response(id).is_some_and(|r| r.clicked()));
    if clicked {
        inputs.pick.note();
    }
    let commit = theme::page_scroll_area()
        .id_salt("plot_essentials")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Room for the right edge of the frames.
            let width = ui.available_width() - theme::SPACE_ITEM;
            let mut commit = false;
            if width >= 2.0 * MIN_COLUMN + GUTTER {
                let column = ((width - GUTTER) / 2.0).min(MAX_COLUMN).floor();
                ui.horizontal_top(|ui| {
                    // The gutter is between the columns only.
                    let spacing = ui.spacing().item_spacing.x;
                    ui.spacing_mut().item_spacing.x = GUTTER;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        ui.set_width(column);
                        commit |= graph_block(ui, spec, &mut inputs);
                        commit |= legend_block(ui, spec, (inputs.asked, &mut inputs.buttons));
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        ui.set_width(column);
                        commit |= axis_blocks(ui, spec, &mut inputs);
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.set_max_width(width.min(MAX_COLUMN));
                    commit |= graph_block(ui, spec, &mut inputs);
                    commit |= axis_blocks(ui, spec, &mut inputs);
                    commit |= legend_block(ui, spec, (inputs.asked, &mut inputs.buttons));
                });
            }
            commit
        })
        .inner;
    Slot::<MoreButtonsKey>::set(ui.ctx(), buttons_id, inputs.buttons);
    commit
}

fn graph_block(ui: &mut egui::Ui, spec: &mut PlotSpec, inputs: &mut Essentials<'_>) -> bool {
    let more = More::page(PlotSettingsTab::Graph);
    let title = PlotSettingsTab::Graph.label();
    block(ui, title, more, (inputs.asked, &mut inputs.buttons), |ui| {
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

/// Whether `place` is an overlaid layer's own side that it does not draw
/// (`x_top` / `y_right` off).
fn side_is_off(spec: &PlotSpec, layer: usize, place: AxisSide) -> bool {
    let overlay = spec.panels.get(layer).and_then(|panel| panel.overlay);
    cell_sides::side_use(spec, layer, place).own_scale
        && overlay.is_some_and(|overlay| match place {
            AxisSide::Top => !overlay.x_top,
            _ => !overlay.y_right,
        })
}

/// One block per axis that has settings of its own: a mirror side and a side
/// an overlaid layer does not draw have none, a hidden axis keeps its own.
fn axis_blocks(ui: &mut egui::Ui, spec: &mut PlotSpec, inputs: &mut Essentials<'_>) -> bool {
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
            if !side_is_off(spec, layer, place) && target_axis(spec, layer, axis).is_some() {
                let title = tr!("plot-target-axis", side = axis.key());
                let more = More {
                    tab: PlotSettingsTab::Axes,
                    layer: Some(layer),
                    axis: Some(axis),
                };
                let (bounds, pick) = (inputs.bounds, inputs.pick);
                commit |= block(ui, title, more, (inputs.asked, &mut inputs.buttons), |ui| {
                    axis_block(ui, spec, (layer, axis), bounds, pick)
                });
            }
        }
    }
    commit
}

fn axis_block(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    (layer, place): (usize, PlotAxis),
    bounds: &[PanelBounds],
    pick: &Pick,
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
    let bounds = bounds.iter().find(|bounds| bounds.index == layer);
    let drawn = drawn_of(bounds.copied(), side.own_scale, field);
    let (own, axis) = if side.own_scale {
        own_scale_parts(panel, field)
    } else {
        (None, panel.axis_mut(field))
    };
    let page = TargetPage::new((layer, field), pick);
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

fn legend_block(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    (asked, buttons): (&mut Option<More>, &mut Vec<egui::Id>),
) -> bool {
    // One block per legend on screen (#775).
    let layers: Vec<usize> = (0..spec.panels.len())
        .filter(|&layer| spec.legend_of(layer) == layer)
        .collect();
    let more = More::page(PlotSettingsTab::Legend);
    block(
        ui,
        PlotSettingsTab::Legend.label(),
        more,
        (asked, buttons),
        |ui| {
            let mut commit = false;
            for &layer in &layers {
                if layers.len() > 1 {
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
                    let mut commit =
                        form.checkbox(&mut legend.visible, tr!("plot-legend-show"), None);
                    commit |=
                        legend_position_row(form, legend, ("essentials_legend_position", layer));
                    commit |= legend_frame_row(form, legend);
                    commit
                });
            }
            commit
        },
    )
}
