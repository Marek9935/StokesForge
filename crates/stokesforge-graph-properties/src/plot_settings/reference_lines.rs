//! The reference lines of an axis.

use super::axes_page::target_axis;
use super::axis_scale::{displayed, stored};
use super::LABEL_WIDTH;
use stokesforge_app_state::cell_sides;
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::PlotAxis;
use stokesforge_app_state::tr;
use stokesforge_plot::{AxisSide, AxisSpec, PlotSpec};
use stokesforge_widgets::form::{form_fixed, Form};
use stokesforge_widgets::target_page::{DraftFields, Pick, TargetPage};

/// The reference lines of an axis (#665): a row per line (its value and a
/// Remove button) and an Add Line button that appends 0. A value the scale
/// cannot place (0 on a logarithmic axis) stays in the list, greyed, with the
/// reason on hover: it is not drawn, and it draws again under a scale that
/// holds it.
fn reference_lines_rows(form: &mut Form<'_>, page: &TargetPage<'_>, axis: &mut AxisSpec) -> bool {
    let transform = axis.transform();
    // The values are typed and shown in the numbers of the tick labels (#676);
    // the stored ones stay data values.
    let m = axis.tick_label_multiplier();
    let mut commit = false;
    let mut remove = None;
    for (index, line) in axis.reference_lines.iter_mut().enumerate() {
        let off_scale = !transform.accepts(line.value);
        let label = tr!("plot-axes-reference-line", number = (index + 1));
        let label: egui::WidgetText = if off_scale {
            stokesforge_widgets::theme::dimmed_text(label).into()
        } else {
            label.into()
        };
        form.row(label, |ui| {
            // The row wraps (#525): where the labels column leaves too little
            // room (a long translation), Remove goes under the field instead
            // of past the dialog edge.
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(ui.available_width() + 1.0);
                if off_scale {
                    let dim = ui.visuals().weak_text_color();
                    ui.visuals_mut().override_text_color = Some(dim);
                }
                let mut typed = displayed(line.value, m);
                let response = page.number_field(
                    ui,
                    ("axis_reference_line", index),
                    &mut typed,
                    &quantities::REFERENCE_LINE,
                );
                if response.changed {
                    line.value = stored(typed, m);
                    commit = true;
                }
                if off_scale {
                    response
                        .response
                        .on_hover_text(tr!("disabled-reference-line-off-scale"));
                }
                if ui
                    .button(tr!("plot-axes-reference-remove"))
                    .on_hover_text(tr!("plot-axes-reference-remove", "hint"))
                    .clicked()
                {
                    remove = Some(index);
                }
            });
        });
    }
    if let Some(index) = remove {
        axis.reference_lines.remove(index);
        commit = true;
    }
    let add = form.field(|ui| {
        ui.button(tr!("plot-axes-reference-add"))
            .on_hover_text(tr!("plot-axes-reference-add", "hint"))
            .clicked()
    });
    if add {
        axis.reference_lines
            .push(stokesforge_plot::ReferenceLine::new(0.0));
        commit = true;
    }
    commit
}

/// The page of the reference lines of a layer: a block per axis that has its
/// own settings (never a mirror side, which has none). An overlaid layer's top
/// or right is greyed while it has no scale of its own.
pub(super) fn reference_lines_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    layer: usize,
    pick: &Pick,
) -> bool {
    let sides = cell_sides::sides(spec, layer);
    form_fixed(ui, LABEL_WIDTH, |form| {
        let mut commit = false;
        for side in sides {
            let Some(field) = side.field.filter(|_| side.available() && !side.mirror) else {
                continue;
            };
            let enabled = !side.own_scale
                || spec
                    .panels
                    .get(layer)
                    .and_then(|panel| panel.overlay.as_ref())
                    .is_none_or(|overlay| {
                        if field == AxisSide::Bottom {
                            overlay.x_top
                        } else {
                            overlay.y_right
                        }
                    });
            let place = PlotAxis::from_side(side.place);
            let Some(axis) = target_axis(spec, layer, place) else {
                continue;
            };
            form.section(tr!("plot-target-axis", side = place.key()));
            let page = TargetPage::new((layer, field), pick);
            let rows = form.enabled(enabled, |form| reference_lines_rows(form, &page, axis));
            if !enabled {
                rows.response
                    .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
            }
            commit |= rows.inner;
        }
        commit
    })
}
