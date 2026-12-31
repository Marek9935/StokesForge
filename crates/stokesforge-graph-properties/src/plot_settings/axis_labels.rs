//! The tick label rows of an axis.

use super::fields::{text_size_row, TextBasis};
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_plot::AxisSpec;
use stokesforge_widgets::color_picker::{color_button, ColorUsage, PickerEnv};
use stokesforge_widgets::form::{choice, ChoiceOption, Form};
use stokesforge_widgets::hover_help::{help_beside, help_text};
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::target_page::TargetPage;

/// "Label every" (#344): grayed out when the labels are hidden. `enabled`
/// false (mirror off) grays it out too, with `reason`, which wins.
pub(super) fn label_every_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    let reason = if enabled {
        tr!("disabled-tick-labels-off")
    } else {
        reason
    };
    form.row(tr!("plot-axes-label-every"), |ui| {
        let shown = ui.add_enabled_ui(enabled && axis.tick_labels, |ui| {
            page.number_field(
                ui,
                "axis_label_every",
                &mut axis.label_every,
                &quantities::LABEL_EVERY,
            )
            .changed
        });
        shown.response.on_disabled_hover_text(reason);
        shown.inner
    })
}

/// The row that changes how the tick labels are written (#676), under "Label
/// every": "Multiply labels by" (the numbers shown are the data times this;
/// greyed on the scales that write powers or probits, with the tick labels off,
/// and while an overlaid layer has no scale of its own). It moves no data; the
/// From / To fields and the reference lines are typed in the same numbers.
fn label_factor_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    let takes = axis.scale.takes_label_factor();
    let labels = axis.tick_labels;
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !takes {
        tr!("disabled-label-factor-scale")
    } else {
        tr!("disabled-tick-labels-off")
    };
    form.row(tr!("plot-axes-label-factor"), |ui| {
        let enabled = scale_enabled && takes && labels;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            let response = page.number_field(
                ui,
                "axis_label_factor",
                &mut axis.tick_label_factor,
                &quantities::TICK_LABEL_FACTOR,
            );
            response.changed
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-factor", "hint"));
        shown.inner
    })
}

/// Whether the scale of the axis writes its labels in the chosen notation: the
/// Ln and Probit scales (powers of e, probits) have only their own (#689).
fn takes_label_notation(axis: &AxisSpec) -> bool {
    !matches!(
        axis.scale,
        stokesforge_plot::AxisScale::Ln | stokesforge_plot::AxisScale::Probit
    )
}

/// The options of the Notation list (#689), in the order of
/// [`stokesforge_plot::TickNotation`].
pub(super) fn notation_options() -> Vec<ChoiceOption<stokesforge_plot::TickNotation>> {
    use stokesforge_plot::TickNotation;
    vec![
        ChoiceOption::new(TickNotation::Automatic, tr!("plot-axes-notation-automatic"))
            .hint(tr!("plot-axes-notation-automatic", "hint")),
        ChoiceOption::new(TickNotation::Decimal, tr!("plot-axes-notation-decimal"))
            .hint(tr!("plot-axes-notation-decimal", "hint")),
        ChoiceOption::new(
            TickNotation::Scientific,
            tr!("plot-axes-notation-scientific"),
        )
        .hint(tr!("plot-axes-notation-scientific", "hint")),
        ChoiceOption::new(
            TickNotation::Engineering,
            tr!("plot-axes-notation-engineering"),
        )
        .hint(tr!("plot-axes-notation-engineering", "hint")),
    ]
}

/// "Notation" (#689), under "Multiply labels by": how the tick labels are
/// written. Greyed with the tick labels off, while an overlaid layer has no
/// scale of its own, and on the Ln and Probit scales.
pub(super) fn label_notation_row(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    let takes = takes_label_notation(axis);
    let labels = axis.tick_labels;
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !takes {
        tr!("disabled-label-notation-scale")
    } else {
        tr!("disabled-tick-labels-off")
    };
    let options = notation_options();
    form.row(tr!("plot-axes-label-notation"), |ui| {
        let enabled = scale_enabled && takes && labels;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(
                ui,
                "plot_axis_label_notation",
                &mut axis.tick_label_notation,
                &options,
            )
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-notation", "hint"));
        shown.inner
    })
}

/// "Significant digits" (#689), under "Notation": the digits of the tick labels
/// written in Scientific or Engineering notation. Greyed with the tick labels
/// off, while an overlaid layer has no scale of its own, on the scales with
/// no notation, and in the notations that do not read it (Automatic, Decimal).
pub(super) fn label_digits_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
) -> bool {
    use stokesforge_plot::TickNotation;
    let labels = axis.tick_labels;
    let takes = takes_label_notation(axis);
    let reads = matches!(
        axis.tick_label_notation,
        TickNotation::Scientific | TickNotation::Engineering
    );
    let reason = if !scale_enabled {
        tr!("disabled-axis-own-scale-off")
    } else if !labels {
        tr!("disabled-tick-labels-off")
    } else if !takes {
        tr!("disabled-label-notation-scale")
    } else {
        tr!("disabled-label-digits-notation")
    };
    form.row(tr!("plot-axes-label-digits"), |ui| {
        let enabled = scale_enabled && labels && takes && reads;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            page.number_field(
                ui,
                "axis_label_digits",
                &mut axis.tick_label_digits,
                &quantities::TICK_LABEL_DIGITS,
            )
            .changed
        });
        if !enabled {
            shown.response.on_disabled_hover_text(&reason);
        }
        help_text(ui, tr!("plot-axes-label-digits", "hint"));
        shown.inner
    })
}

/// "Tick label color" (#756): the numbers alone, the line and the tick marks
/// keep the axis color. Greyed with the tick labels off.
fn label_color_row(form: &mut Form<'_>, axis: &mut AxisSpec, env: &mut PickerEnv) -> bool {
    let label = tr!("plot-axes-tick-label-color");
    form.row(&label, |ui| {
        let enabled = axis.tick_labels;
        let shown = ui.add_enabled_ui(enabled, |ui| {
            help_beside(ui, tr!("plot-axes-tick-label-color", "hint"), |ui| {
                color_button(
                    ui,
                    &label,
                    &mut axis.tick_label_color,
                    ColorUsage::Text,
                    Some(&tr!("plot-color-auto-axis")),
                    env,
                )
            })
        });
        if !enabled {
            shown
                .response
                .on_disabled_hover_text(tr!("disabled-tick-labels-off"));
        }
        shown.inner
    })
}

/// The rows of the Labels sub-tab: the numbers of the ticks.
pub(super) fn axis_display_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale: TextBasis,
    scale_enabled: bool,
    env: &mut PickerEnv,
) -> bool {
    let mut commit = false;
    commit |= form.checkbox(
        &mut axis.tick_labels,
        tr!("plot-axes-show-tick-labels"),
        None,
    );
    commit |= text_size_row(
        form,
        page,
        (
            tr!("plot-axes-tick-label-size"),
            tr!("plot-axes-tick-label-size", "hint"),
        ),
        ("plot_axis_tick_label_size", &mut axis.tick_label_size),
        stokesforge_plot::TextRole::Label,
        scale,
        axis.tick_labels,
    );
    commit |= label_color_row(form, axis, env);
    commit |= label_every_row(form, page, axis, true, String::new());
    commit |= label_factor_rows(form, page, axis, scale_enabled);
    commit |= label_notation_row(form, axis, scale_enabled);
    commit |= label_digits_row(form, page, axis, scale_enabled);
    commit
}
