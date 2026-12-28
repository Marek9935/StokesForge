//! The reference lines of an axis.

use super::axis_scale::{displayed, stored};
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_plot::AxisSpec;
use stokesforge_widgets::form::Form;
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::target_page::TargetPage;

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

/// The reference lines section.
pub(super) fn axis_reference_section(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    let mut commit = false;
    // Reference lines (#665): lines at data values, drawn without the
    // gridlines. They live here, next to the grid, for now; as this tab grows
    // they may move to a Graph Properties tab of their own one day, with a
    // colour and a dash per line (#686, not planned). Never on a mirror axis
    // (`mirror_axis_editor`), which has none.
    form.section(tr!("plot-axes-reference-section"));
    let reference_rows = form.enabled(scale_enabled, |form| reference_lines_rows(form, page, axis));
    if !scale_enabled {
        reference_rows
            .response
            .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    }
    commit |= reference_rows.inner;
    commit
}
