//! The Scale block of an axis: type, offset, range.

use super::axes_page::{auto_asked_id, range_touched_id, AutoAskedKey, RangeTouchedKey};
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_plot::AxisSpec;
use stokesforge_ui_memory::Slot;
use stokesforge_widgets::form::{choice, ChoiceOption, Form};
use stokesforge_widgets::number_field::format_value;
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::target_page::TargetPage;

/// The sentence that refuses a bound or an offset: a range across the pole of
/// a reciprocal scale. `pole` is the value the axis cannot place (0, or minus
/// the offset).
fn pole_message(scale: stokesforge_plot::AxisScale, pole: f64) -> String {
    if scale == stokesforge_plot::AxisScale::OffsetReciprocal {
        tr!(
            "field-refused-range-offset-pole",
            pole = format_value(pole, 6)
        )
    } else {
        tr!("field-refused-range-pole")
    }
}

/// The bound `value` typed in one field of From / To, against the other
/// (`partner`): refused when the pair crosses the pole of a reciprocal scale
/// (#656), or when the value is the pole itself on an Offset Reciprocal axis.
/// `None` = accepted. Both numbers are **data values**; `shown` is what the
/// tick labels multiply them by (#676), the pole is told in those numbers, the
/// ones the window shows.
fn bound_check(
    transform: stokesforge_plot::AxisTransform,
    value: f64,
    partner: f64,
    shown: f64,
) -> Option<String> {
    let scale = transform.scale;
    if scale == stokesforge_plot::AxisScale::OffsetReciprocal && !transform.accepts(value) {
        return Some(tr!(
            "field-refused-offset-pole",
            pole = format_value(-transform.offset * shown, 6)
        ));
    }
    let pole = -transform.offset * f64::from(u8::from(scale.uses_offset()));
    (scale.is_one_sided()
        && transform.accepts(partner)
        && !transform.accepts_range((value, partner)))
    .then(|| pole_message(scale, pole * shown))
}

/// The pole `-offset` of an Offset Reciprocal axis as the window shows it
/// (#676): times what the tick labels are multiplied by.
fn offset_pole_shown(offset: f64, shown: f64) -> f64 {
    displayed(-offset, shown)
}

/// A data value as the window shows it with a factor on the tick labels
/// (#676): times `m`, cleaned of the noise of the product (0.3 x 100 reads 30).
pub(super) fn displayed(value: f64, m: f64) -> f64 {
    if m == 1.0 {
        return value;
    }
    let product = value * m;
    format!("{product:.12e}").parse().unwrap_or(product)
}

/// The data value of a number typed in the window (#676): divided by `m`.
pub(super) fn stored(shown: f64, m: f64) -> f64 {
    if m == 1.0 {
        shown
    } else {
        shown / m
    }
}

/// [`bound_check`] for a bound typed in displayed numbers (#676), against the
/// other bound given in data: the value is brought back to data first. On a
/// fraction scale with a factor the field takes any number (the displayed
/// domain is 0 to `m`) and the domain is checked here, on the data value.
fn displayed_bound_check(
    transform: stokesforge_plot::AxisTransform,
    typed: f64,
    partner: f64,
    m: f64,
) -> Option<String> {
    let value = stored(typed, m);
    if m != 1.0
        && transform.scale.domain() == stokesforge_plot::ScaleDomain::Fraction
        && !transform.accepts(value)
    {
        return Some(tr!(
            "field-refused-domain-fraction-scaled",
            top = format_value(m, 6)
        ));
    }
    bound_check(transform, value, partner, m)
}

/// The bound field of the From / To row: the quantity of the scale, except on
/// a fraction scale with a factor, where the domain moves to 0..m and
/// [`displayed_bound_check`] holds it (#676).
fn displayed_bound_quantity(
    scale: stokesforge_plot::AxisScale,
    m: f64,
) -> &'static quantities::Quantity {
    if m != 1.0 && scale.domain() == stokesforge_plot::ScaleDomain::Fraction {
        &quantities::AXIS_BOUND
    } else {
        quantities::axis_bound(scale)
    }
}

/// The Offset row of an Offset Reciprocal axis, under the Type list: shown
/// only while that scale is selected (#656). A value that would put a frozen
/// range across the new pole is refused.
fn scale_offset_row(form: &mut Form<'_>, page: &TargetPage<'_>, axis: &mut AxisSpec) -> bool {
    if axis.scale != stokesforge_plot::AxisScale::OffsetReciprocal {
        return false;
    }
    let frozen = (!axis.auto_range)
        .then(|| axis.range_min.zip(axis.range_max))
        .flatten();
    let scale = axis.scale;
    // The pole is told in the numbers From / To show (#676).
    let shown = axis.tick_label_multiplier();
    form.row(tr!("plot-axes-scale-offset"), |ui| {
        let response = page.number_field_checked(
            ui,
            "axis_scale_offset",
            &mut axis.scale_offset,
            &quantities::SCALE_OFFSET,
            &|offset| {
                let transform = stokesforge_plot::AxisTransform::new(scale, offset);
                frozen
                    .filter(|bounds| !transform.accepts_range(*bounds))
                    .map(|_| pole_message(scale, offset_pole_shown(offset, shown)))
            },
        );
        response
            .response
            .on_hover_text(tr!("plot-axes-scale-offset", "hint"));
        response.changed
    })
}

/// The options of the Scale list (S-C1, #656), in the order of
/// [`stokesforge_plot::AxisScale::ALL`].
pub(super) fn scale_options() -> Vec<ChoiceOption<stokesforge_plot::AxisScale>> {
    use stokesforge_plot::AxisScale;
    AxisScale::ALL
        .into_iter()
        .map(|scale| {
            let (label, hint) = match scale {
                AxisScale::Linear => (tr!("plot-axes-scale-linear"), None),
                AxisScale::Log => (
                    tr!("plot-axes-scale-log10"),
                    Some(tr!("plot-axes-scale-log10", "hint")),
                ),
                AxisScale::Ln => (
                    tr!("plot-axes-scale-ln"),
                    Some(tr!("plot-axes-scale-ln", "hint")),
                ),
                AxisScale::Log2 => (
                    tr!("plot-axes-scale-log2"),
                    Some(tr!("plot-axes-scale-log2", "hint")),
                ),
                AxisScale::Reciprocal => (
                    tr!("plot-axes-scale-reciprocal"),
                    Some(tr!("plot-axes-scale-reciprocal", "hint")),
                ),
                AxisScale::OffsetReciprocal => (
                    tr!("plot-axes-scale-offset-reciprocal"),
                    Some(tr!("plot-axes-scale-offset-reciprocal", "hint")),
                ),
                AxisScale::Probability => (
                    tr!("plot-axes-scale-probability"),
                    Some(tr!("plot-axes-scale-probability", "hint")),
                ),
                AxisScale::Probit => (
                    tr!("plot-axes-scale-probit"),
                    Some(tr!("plot-axes-scale-probit", "hint")),
                ),
                AxisScale::Logit => (
                    tr!("plot-axes-scale-logit"),
                    Some(tr!("plot-axes-scale-logit", "hint")),
                ),
            };
            let option = ChoiceOption::new(scale, label);
            match hint {
                Some(hint) => option.hint(hint),
                None => option,
            }
        })
        .collect()
}

/// Puts `scale` on the axis, and the axis back on Auto (#684): a range framed
/// for the old scale means nothing on the new one (a frozen 0.01..0.99 left on
/// Linear, a bound outside the domain of a logarithm), so every pick in the Type
/// list reframes the axis on its data, in the same undo step as the scale (one
/// Ctrl+Z restores both, typed range included). #655 and #656 did it only when
/// the frozen range could not be drawn; a range typed by hand is lost on a Type
/// change. The direction of the axis is kept (`orient`).
fn set_scale(axis: &mut AxisSpec, scale: stokesforge_plot::AxisScale) {
    axis.scale = scale;
    axis.auto_range = true;
    *axis = axis.orient();
}

/// The Scale section. Returns the commit and whether the scale of the tab is its
/// own, which the rows below read.
pub(super) fn axis_scale_rows(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    (computed, hidden): (Option<(f64, f64)>, (usize, usize)),
    own_scale: Option<&mut bool>,
) -> (bool, bool) {
    let mut commit = false;
    form.section(tr!("plot-axes-scale-section"));
    // An overlaid layer's top / right tab (#396): its scale is its own only
    // when ticked, otherwise it follows the layer it covers and the fields
    // below are dead.
    let mut scale_enabled = true;
    if let Some(own) = own_scale {
        commit |= form.checkbox(
            own,
            tr!("plot-axes-own-scale"),
            Some(tr!("plot-axes-own-scale", "hint")),
        );
        scale_enabled = *own;
    }
    let scale_rows = form.enabled(scale_enabled, |form| {
        let mut commit = false;
        let options = scale_options();
        let mut scale = axis.scale;
        if form.row(tr!("plot-axes-scale"), |ui| {
            choice(ui, "plot_axis_scale", &mut scale, &options)
        }) {
            set_scale(axis, scale);
            commit = true;
        }
        // Said under the Type row, and live: the dialog redraws the graph as
        // the Type is picked, and the count comes from that drawing (#684).
        if hidden.0 > 0 {
            form.note_dimmed(tr!(
                "plot-axes-hidden-points-note",
                count = hidden.0,
                of = hidden.1
            ));
        }
        commit |= scale_offset_row(form, page, axis);
        // From and To: always editable (#344). Under Auto, they show the computed
        // bounds, in display order; typing in one freezes both bounds
        // (the other is taken from the computation) and the direction follows the order: From > To = inverted
        // axis. The "Auto" button gives the bounds back to the data, direction kept.
        let auto = axis.auto_range;
        let (mut min, mut max) = if auto {
            computed
                .map(|(low, high)| {
                    if axis.inverted {
                        (high, low)
                    } else {
                        (low, high)
                    }
                })
                .or(axis.range_min.zip(axis.range_max))
                .unwrap_or((0.0, 0.0))
        } else {
            (axis.range_min.unwrap_or(0.0), axis.range_max.unwrap_or(0.0))
        };
        // From and To are shown and typed in the numbers of the tick labels
        // (#676); the stored range stays in data, and only a field the user
        // touched is written back.
        let m = axis.tick_label_multiplier();
        let bound_quantity = displayed_bound_quantity(axis.scale, m);
        let transform = axis.transform();
        let (partner_min, partner_max) = (min, max);
        let (mut shown_min, mut shown_max) = (displayed(min, m), displayed(max, m));
        let mut changed = false;
        let mut auto_asked = false;
        // "From … to …" on a single row; the order is free, unlike the
        // analysis ranges (S-N11). The row wraps (#525): where the labels
        // column leaves too little room, the Auto button goes under the
        // fields instead of past the dialog edge, where it was invisible and
        // widened the page, so the texts below it wrapped past the edge too.
        form.row(tr!("plot-axes-from"), |ui| {
            ui.horizontal_wrapped(|ui| {
                // English fits with a fraction of a point to spare or short:
                // a one point tolerance keeps Auto on the row there.
                ui.set_max_width(ui.available_width() + 1.0);
                // A bound that would put the range across the pole of a
                // reciprocal scale is refused on the field just left (#656).
                let first = page.number_field_checked(
                    ui,
                    "axis_min",
                    &mut shown_min,
                    bound_quantity,
                    &|value| displayed_bound_check(transform, value, partner_max, m),
                );
                ui.label(tr!("analysis-field-to"));
                let second = page.number_field_checked(
                    ui,
                    "axis_max",
                    &mut shown_max,
                    bound_quantity,
                    &|value| displayed_bound_check(transform, value, partner_min, m),
                );
                if first.changed {
                    min = stored(shown_min, m);
                }
                if second.changed {
                    max = stored(shown_max, m);
                }
                changed |= first.changed || second.changed;
                auto_asked |= first.auto || second.auto;
                if ui
                    .add(egui::Button::new(tr!("plot-axes-from-auto")))
                    .on_hover_text(tr!("plot-axes-from-auto", "hint"))
                    .clicked()
                {
                    auto_asked = true;
                    Slot::<AutoAskedKey>::set(ui.ctx(), auto_asked_id(), true);
                }
                if changed || auto_asked {
                    Slot::<RangeTouchedKey>::set(ui.ctx(), range_touched_id(), true);
                }
            });
        });
        if auto_asked {
            axis.auto_range = true;
            // The stored bounds take the axis direction again.
            *axis = axis.orient();
            commit = true;
        } else if changed {
            axis.auto_range = false;
            axis.range_min = Some(min);
            axis.range_max = Some(max);
            axis.inverted = min > max;
            commit = true;
        }
        commit
    });
    if !scale_enabled {
        scale_rows
            .response
            .on_disabled_hover_text(tr!("disabled-axis-own-scale-off"));
    }
    commit |= scale_rows.inner;
    (commit, scale_enabled)
}

#[cfg(test)]
mod tests {

    use stokesforge_app_state::tr;

    /// #656: the message of a range across the pole says so.
    #[test]
    fn the_pole_messages_are_phrased_per_scale() {
        use stokesforge_plot::{AxisScale, AxisTransform};
        let reciprocal = AxisTransform::from(AxisScale::Reciprocal);
        assert_eq!(
            super::bound_check(reciprocal, -1.0, 5.0, 1.0),
            Some(tr!("field-refused-range-pole"))
        );
        assert_eq!(super::bound_check(reciprocal, 1.0, 5.0, 1.0), None);
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert!(super::bound_check(offset, -300.0, 100.0, 1.0)
            .is_some_and(|text| text.contains("-273.15")));
        assert!(super::bound_check(offset, -273.15, 100.0, 1.0).is_some());
        assert_eq!(super::bound_check(offset, -100.0, 100.0, 1.0), None);
        let linear = AxisTransform::from(AxisScale::Linear);
        assert_eq!(super::bound_check(linear, -1.0, 5.0, 1.0), None);
    }

    /// #676: the displayed bound of a fraction axis is checked on its data value
    /// (0..m excluded), and the pole message of a reciprocal axis is told in
    /// displayed numbers.
    #[test]
    fn the_bound_checks_work_on_data_values_and_tell_displayed_numbers() {
        use stokesforge_plot::{AxisScale, AxisTransform};
        let probability = AxisTransform::from(AxisScale::Probability);
        assert!(super::displayed_bound_check(probability, 150.0, 0.5, 100.0).is_some());
        assert!(super::displayed_bound_check(probability, 0.0, 0.5, 100.0).is_some());
        assert_eq!(
            super::displayed_bound_check(probability, 50.0, 0.9, 100.0),
            None
        );
        assert!(
            super::displayed_bound_quantity(AxisScale::Probability, 100.0).domain
                == stokesforge_plot::ScaleDomain::All
        );
        assert!(
            super::displayed_bound_quantity(AxisScale::Probability, 1.0).domain
                == stokesforge_plot::ScaleDomain::Fraction
        );
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert!(super::bound_check(offset, -300.0, 100.0, 2.0)
            .is_some_and(|text| text.contains("-546.3")));
        // The Offset row's refusal tells the pole in displayed numbers too.
        assert_eq!(super::offset_pole_shown(273.15, 2.0), -546.3);
        assert_eq!(super::offset_pole_shown(273.15, 1.0), -273.15);
        assert_eq!(super::displayed(0.3, 100.0), 30.0);
        assert_eq!(super::stored(30.0, 100.0), 0.3);
    }
}
