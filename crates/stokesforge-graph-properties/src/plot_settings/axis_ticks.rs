//! The tick rows of an axis, derived units included.

use super::fields::{auto_value_row, formula_field};
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_plot::{AxisDerivation, AxisScale, AxisSpec, TickDirection};
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::{choice, ChoiceOption, Form};
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::target_page::TargetPage;

/// The options of the Unit list of the top axis (#657): "Same as bottom", then
/// the presets of [`AxisDerivation::ALL`].
fn top_unit_options() -> Vec<ChoiceOption<Option<AxisDerivation>>> {
    let mut options = vec![ChoiceOption::new(None, tr!("plot-axes-top-unit-same"))];
    for derivation in AxisDerivation::ALL {
        let (label, hint) = match derivation {
            AxisDerivation::NmToWavenumber => (
                tr!("plot-axes-top-unit-nm-to-wavenumber"),
                tr!("plot-axes-top-unit-nm-to-wavenumber", "hint"),
            ),
            AxisDerivation::NmToEv => (
                tr!("plot-axes-top-unit-nm-to-ev"),
                tr!("plot-axes-top-unit-nm-to-ev", "hint"),
            ),
            AxisDerivation::WavenumberToNm => (
                tr!("plot-axes-top-unit-wavenumber-to-nm"),
                tr!("plot-axes-top-unit-wavenumber-to-nm", "hint"),
            ),
            AxisDerivation::WavenumberToEv => (
                tr!("plot-axes-top-unit-wavenumber-to-ev"),
                tr!("plot-axes-top-unit-wavenumber-to-ev", "hint"),
            ),
            AxisDerivation::EvToNm => (
                tr!("plot-axes-top-unit-ev-to-nm"),
                tr!("plot-axes-top-unit-ev-to-nm", "hint"),
            ),
        };
        options.push(ChoiceOption::new(Some(derivation), label).hint(hint));
    }
    options
}

/// The Unit list and the title of the top axis of an ordinary layer (#657):
/// greyed, with its reason, while the mirror is off or the bottom scale is
/// neither Linear nor Log10. A unit left on the axis stays (kept, not read).
pub(super) fn derived_unit_rows(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    bottom_scale: AxisScale,
    enabled: bool,
    reason: String,
) -> bool {
    let scale_ok = bottom_scale.allows_derived_top();
    let enabled = enabled && scale_ok;
    let reason = if scale_ok {
        reason
    } else {
        tr!("disabled-top-unit-scale")
    };
    let options = top_unit_options();
    let mut commit = form.row(tr!("plot-axes-top-unit"), |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(ui, "plot_axis_top_unit", &mut axis.derived, &options)
        });
        shown.response.on_disabled_hover_text(&reason);
        shown.inner
    });
    // The title is only drawn with a unit: greyed, with its reason, until one
    // is chosen.
    if enabled && axis.derived.is_none() {
        let mut shown = axis.label.clone();
        form.row(tr!("plot-axes-top-title"), |ui| {
            // CARET-IN-VIEW(#681): disabled field, the caret never moves
            ui.add_enabled(false, egui::TextEdit::singleline(&mut shown))
                .on_disabled_hover_text(tr!("disabled-top-title-no-unit"));
            false
        });
    } else {
        commit |= form
            .enabled(enabled, |form| {
                formula_field(
                    form,
                    &tr!("plot-axes-top-title"),
                    &tr!("plot-axes-top-title", "hint"),
                    &mut axis.label,
                )
            })
            .inner;
    }
    commit
}

/// The minor tick settings (#344): the checkbox, then the rows of the scale
/// ([`scale_parameter_rows`]: on Linear, their count between two major ticks,
/// Auto by default; none on a logarithmic scale). `enabled` false (mirror off) grays out everything, with
/// `reason`.
pub(super) fn minor_ticks_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    let mut commit = form.field(|ui| {
        ui.add_enabled(
            enabled,
            egui::Checkbox::new(&mut axis.minor_ticks, tr!("plot-axes-show-minor-ticks")),
        )
        .on_disabled_hover_text(&reason)
        .changed()
    });
    // The mirror off wins over the minor ticks off, as on the direction row.
    let reason = if enabled {
        tr!("disabled-minor-ticks-off")
    } else {
        reason
    };
    commit |= scale_parameter_rows(form, page, axis, enabled && axis.minor_ticks, reason);
    commit
}

/// The rows that belong to the scale of the axis alone (#656). A parameter of
/// one scale is **shown** only while that scale is selected, never greyed out
/// (S-G4): each scale draws its own rows in its own arm, so a scale added later
/// (an offset field, say) plugs in without touching the others. `enabled` and
/// `reason` carry the state of the Ticks block the rows sit in.
fn scale_parameter_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    use stokesforge_plot::AxisScale;
    match axis.scale {
        // Linear: the number of minor ticks between two major ones. The
        // logarithmic scales place theirs by themselves, so they have no row.
        AxisScale::Linear => form.row(tr!("plot-axes-minor-tick-count"), |ui| {
            let shown = ui.add_enabled_ui(enabled, |ui| {
                page.auto_number_field(
                    ui,
                    "axis_minor_tick_count",
                    &mut axis.minor_tick_count,
                    &quantities::MINOR_TICK_COUNT,
                    &tr!("plot-axes-minor-tick-count", "auto"),
                )
                .changed
            });
            shown.response.on_disabled_hover_text(reason);
            shown.inner
        }),
        // The offset has its own row under the Type list ([`scale_offset_row`]),
        // not here among the ticks.
        AxisScale::Log
        | AxisScale::Ln
        | AxisScale::Log2
        | AxisScale::Reciprocal
        | AxisScale::OffsetReciprocal
        | AxisScale::Probability
        | AxisScale::Probit
        | AxisScale::Logit => false,
    }
}

/// The collapsible "Advanced" block of the ticks (#344), closed by default:
/// length of the major and minor tick marks, width and color, all
/// Auto as long as they are not touched. Per axis, never copied to the others.
/// `enabled` false (mirror off) grays out everything, with `reason`.
pub(super) fn advanced_ticks_block(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
    env: &mut PickerEnv,
) -> bool {
    form.collapsible("plot_axis_advanced_ticks", tr!("common-advanced"), |form| {
        let major = enabled && axis.ticks;
        let minor = enabled && axis.minor_ticks;
        let major_reason = if enabled {
            tr!("disabled-ticks-off")
        } else {
            reason.clone()
        };
        let minor_reason = if enabled {
            tr!("disabled-minor-ticks-off")
        } else {
            reason.clone()
        };
        let mut commit = auto_value_row(
            form,
            page,
            tr!("plot-axes-tick-length"),
            "axis_tick_length",
            &mut axis.tick_length,
            &quantities::TICK_LENGTH,
            (major, major_reason.clone()),
        );
        commit |= auto_value_row(
            form,
            page,
            tr!("plot-axes-minor-tick-length"),
            "axis_minor_tick_length",
            &mut axis.minor_tick_length,
            &quantities::TICK_LENGTH,
            (minor, minor_reason),
        );
        let any = major || minor;
        let any_reason = if enabled {
            tr!("disabled-ticks-off")
        } else {
            reason
        };
        let colour_reason = any_reason.clone();
        commit |= auto_value_row(
            form,
            page,
            tr!("plot-axes-tick-width"),
            "axis_tick_width",
            &mut axis.tick_width,
            &quantities::TICK_WIDTH,
            (any, any_reason),
        );
        let colour = form.enabled(any, |form| {
            form.color(
                &tr!("plot-axes-tick-mark-color"),
                &mut axis.tick_mark_color,
                ColorUsage::Text,
                Some(&tr!("plot-axes-tick-mark-color", "auto")),
                env,
            )
        });
        colour.response.on_disabled_hover_text(colour_reason);
        commit |= colour.inner;
        commit
    })
    .unwrap_or(false)
}

/// The direction of the ticks (#344): outward, inward or on both
/// sides. `enabled` false (mirror off, ticks off) grays out the choice,
/// with `reason`.
pub(super) fn tick_direction_row(
    form: &mut Form<'_>,
    axis: &mut AxisSpec,
    enabled: bool,
    reason: String,
) -> bool {
    // The mirror off wins over the ticks off: it is what to fix first.
    let reason = if enabled {
        tr!("disabled-ticks-off")
    } else {
        reason
    };
    let enabled = enabled && axis.ticks;
    let options = [
        ChoiceOption::new(TickDirection::Out, tr!("plot-axes-tick-out")),
        ChoiceOption::new(TickDirection::In, tr!("plot-axes-tick-in")),
        ChoiceOption::new(TickDirection::Both, tr!("plot-axes-tick-both")),
    ];
    form.row(tr!("plot-axes-tick-direction"), |ui| {
        let shown = ui.add_enabled_ui(enabled, |ui| {
            choice(
                ui,
                "plot_axis_tick_direction",
                &mut axis.tick_direction,
                &options,
            )
        });
        shown.response.on_disabled_hover_text(reason);
        shown.inner
    })
}

/// The rows of the Ticks sub-tab: tick marks and gridlines.
pub(super) fn axis_ticks_section(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    scale_enabled: bool,
    env: &mut PickerEnv,
) -> bool {
    let mut commit = false;
    commit |= form.checkbox(&mut axis.ticks, tr!("plot-axes-show-ticks"), None);
    commit |= tick_direction_row(form, axis, true, String::new());
    commit |= minor_ticks_rows(form, page, axis, true, String::new());
    // An overlaid layer draws the grid of its own axes only (#772, #782).
    let grid = form.enabled(scale_enabled, |form| {
        form.checkbox(&mut axis.grid, tr!("plot-axes-show-gridlines"), None)
    });
    grid.response
        .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    commit |= grid.inner;
    commit |= advanced_ticks_block(form, page, axis, true, String::new(), env);
    commit
}
