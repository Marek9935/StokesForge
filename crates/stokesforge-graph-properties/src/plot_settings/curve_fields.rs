//! The fields of a curve and of a group, and the labels of their choices.

use super::fields::formula_field;
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_core::compose::{self, AxisTarget};
use stokesforge_core::NodeId;
use stokesforge_plot::{LegendPosition, LineStyle, PlotSpec, PlotType, SymbolShape};
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::{choice, form, ChoiceOption, Form};
use stokesforge_widgets::hover_help::help_text;
use stokesforge_widgets::target_page::DraftFields;
use stokesforge_widgets::target_page::TargetPage;

/// The Y side of a curve as the Y axis list shows it (#769).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum YSide {
    Left,
    /// A right axis layer; `None` = one created when chosen.
    Right(Option<usize>),
}

impl YSide {
    pub(crate) fn target(self) -> AxisTarget {
        match self {
            YSide::Left => AxisTarget::Left,
            YSide::Right(Some(layer)) => AxisTarget::Right(layer),
            YSide::Right(None) => AxisTarget::NewRight,
        }
    }
}

/// What the shown layer lets its curves do with their Y side (#769), read from
/// the whole spec before the page borrows the layer.
#[derive(Debug, Default)]
pub(crate) struct LayerSides {
    /// True on a layer with its own X axis: the field is greyed.
    locked: bool,
    /// The shown layer, when it draws its Y axis on the right.
    on_right: Option<usize>,
    /// The right axis layers of the cell; a greyed field on the right lists
    /// its own layer only, to have its value to show.
    right: Vec<usize>,
    /// The cell takes no more layer on top.
    full: bool,
}

impl LayerSides {
    pub(crate) fn of(spec: &PlotSpec, layer: usize) -> Self {
        let locked = !compose::can_change_y_side(spec, layer);
        let on_right = spec
            .panels
            .get(layer)
            .and_then(|panel| panel.overlay)
            .is_some_and(|overlay| overlay.y_right)
            .then_some(layer);
        let right = match on_right {
            Some(layer) if locked => vec![layer],
            _ => compose::right_axis_layers(spec, layer),
        };
        Self {
            locked,
            on_right,
            right,
            full: compose::overlays_full(spec, layer),
        }
    }

    /// The Y axis row of a curve of the layer.
    pub(crate) fn row(&self) -> YAxisRow<'_> {
        let side = match self.on_right {
            Some(layer) => YSide::Right(Some(layer)),
            None => YSide::Left,
        };
        YAxisRow { side, sides: self }
    }
}

/// The Y axis row: the chosen side.
pub(crate) struct YAxisRow<'a> {
    pub(crate) side: YSide,
    sides: &'a LayerSides,
}

impl YAxisRow<'_> {
    fn options(&self) -> Vec<ChoiceOption<YSide>> {
        let mut options = vec![ChoiceOption::new(YSide::Left, tr!("plot-axis-left"))];
        let right = &self.sides.right;
        if right.len() > 1 {
            options.extend(right.iter().map(|layer| {
                ChoiceOption::new(
                    YSide::Right(Some(*layer)),
                    tr!("plot-axis-right-layer", n = (layer + 1).to_string()),
                )
            }));
        } else {
            let layer = right.first().copied();
            let full = (layer.is_none() && self.sides.full && self.side == YSide::Left)
                .then(|| tr!("plot-series-axis-full"));
            options.push(
                ChoiceOption::new(YSide::Right(layer), tr!("plot-axis-right")).disabled(full),
            );
        }
        options
    }
}

/// The fields of one curve (#510): name, plot type, bins or width, Y axis,
/// error columns, presence in the legend. Returns `true` if the draft must be
/// committed — see the head doc of `plot_settings_window`.
///
/// [`PlotType::Unknown`] (C5, `guide-de-correction-robustesse.md` §F3) is
/// **never** in the offered list: it is the plot type of a
/// newer version of StokesForge, and offering it would suggest one can
/// go back to it when nothing knows how to rebuild it. A series that
/// carries it is still shown, read-only for this one field — the
/// rest (name, visibility…) stays editable as usual.
///
/// Only the curve page shows them: what is common to a group (gradient, line,
/// symbol) is on the group page, see [`series_style_editor`]. The Y axis only
/// changes the side of `axis`: the page moves the curve (#769).
pub(crate) fn series_curve_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    auto_bar_width: f64,
    axis: &mut YAxisRow<'_>,
    error_columns: &[(NodeId, String)],
) -> bool {
    form(ui, "plot_series_editor", |form| {
        let mut commit = false;
        form.section(tr!("curve-section"));
        commit |= formula_field(
            form,
            &tr!("plot-series-name"),
            &tr!("plot-series-name", "hint"),
            &mut series.name,
        );
        // The plot type is set series by series (#213).
        commit |= form.row(tr!("plot-series-plot-type"), |ui| match &series.plot_type {
            PlotType::Unknown(_) => {
                ui.weak(tr!("plot-series-type-unknown"));
                false
            }
            _ => choice(
                ui,
                "plot_config_series_type",
                &mut series.plot_type,
                &[
                    PlotType::Scatter,
                    PlotType::Line,
                    PlotType::LineScatter,
                    PlotType::Bar,
                    PlotType::Histogram,
                    PlotType::ErrorBar,
                ]
                .map(|candidate| {
                    let label = plot_type_label(&candidate);
                    ChoiceOption::new(candidate, label)
                }),
            ),
        });
        // Bins and width (#359): only for the type they concern.
        match series.plot_type {
            PlotType::Histogram => commit |= bins_row(form, page, series),
            PlotType::Bar => commit |= width_row(form, page, series, auto_bar_width),
            _ => {}
        }
        commit |= axis_row(form, axis);
        // Error columns (#360): Y error and X error, "None" first. Per
        // series (the columns are data, not style). Not for a "row" series
        // (#166) nor a histogram, which has no point to put a whisker on.
        if series.row.is_none() && series.plot_type != PlotType::Histogram {
            commit |= error_row(
                form,
                (
                    tr!("plot-series-y-error"),
                    tr!("plot-series-y-error", "hint"),
                ),
                "plot_series_y_error",
                error_columns,
                &mut series.y_error,
            );
            commit |= error_row(
                form,
                (
                    tr!("plot-series-x-error"),
                    tr!("plot-series-x-error", "hint"),
                ),
                "plot_series_x_error",
                error_columns,
                &mut series.x_error,
            );
        }
        // "Show series" is the checkbox of the series list (curve_settings.rs).
        commit |= form.checkbox(
            &mut series.show_in_legend,
            tr!("plot-series-show-in-legend"),
            None,
        );
        commit
    })
}

/// The line and the symbol of a series (#510), the page of a curve (this curve
/// only) and the page of a group (the first member, copied to the others by
/// the page). `colors` is false on the group page: the gradient provides
/// them; `color_hint` is the hover of an editable color that overrides the
/// group's gradient (#510 D4); `symbols` shows the Symbol section (#547);
/// `color_reason` greys them out, with its sentence, when the color bar
/// of the layer provides them.
pub(crate) fn series_style_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    env: &mut PickerEnv,
    (color_reason, color_hint): (Option<String>, Option<String>),
    colors: bool,
    symbols: bool,
) -> bool {
    // A hand change of the line or marker style is a choice, like a colour
    // (#635): no theme gives that look back.
    let look = |series: &stokesforge_plot::SeriesSpec| {
        (
            series.line.style,
            series.line.width,
            series.symbol.shape,
            series.symbol.size,
            series.symbol.every,
        )
    };
    let before = look(series);
    let committed = form(ui, "plot_series_style", |form| {
        let mut commit = false;
        form.section(tr!("plot-series-line-section"));
        if colors {
            let out = form.enabled(color_reason.is_none(), |form| {
                let label = tr!("plot-series-line-color");
                form.row(&label, |ui| {
                    let changed = stokesforge_widgets::color_picker::color_button(
                        ui,
                        &label,
                        &mut series.line.color,
                        ColorUsage::Curves,
                        None,
                        env,
                    );
                    if changed {
                        // A colour chosen by hand: no theme recolours it (#635).
                        series.color_source = stokesforge_plot::CurveColorSource::Picked;
                    }
                    // A "?" beside the swatch: the swatch's own tooltip (its
                    // hex) would hide a bubble on the whole row (#510 D4).
                    if let Some(hint) = &color_hint {
                        stokesforge_widgets::hover_help::help_text(ui, hint.clone());
                    }
                    changed
                })
            });
            if let Some(reason) = &color_reason {
                out.response.on_disabled_hover_text(reason);
            }
            commit |= out.inner;
        }
        commit |= form.row(tr!("plot-series-line-style"), |ui| {
            choice(
                ui,
                "plot_config_line_style",
                &mut series.line.style,
                &[
                    LineStyle::None,
                    LineStyle::Solid,
                    LineStyle::Dash,
                    LineStyle::Dot,
                    LineStyle::DashDot,
                ]
                .map(|candidate| ChoiceOption::new(candidate, line_style_label(candidate))),
            )
        });
        commit |= form.row(tr!("plot-series-line-width"), |ui| {
            page.number_field(
                ui,
                "series_line_width",
                &mut series.line.width,
                &quantities::LINE_WIDTH,
            )
            .changed
        });

        // The section exists only for a plot type that draws symbols (#547);
        // the values of a hidden section are kept.
        if !symbols {
            return commit;
        }
        form.section(tr!("plot-series-symbol-section"));
        commit |= form.row(tr!("plot-series-symbol-shape"), |ui| {
            choice(
                ui,
                "plot_config_symbol_shape",
                &mut series.symbol.shape,
                &[
                    SymbolShape::None,
                    SymbolShape::Circle,
                    SymbolShape::Square,
                    SymbolShape::Triangle,
                    SymbolShape::Diamond,
                    SymbolShape::Plus,
                    SymbolShape::Cross,
                ]
                .map(|candidate| ChoiceOption::new(candidate, symbol_shape_label(candidate))),
            )
        });
        commit |= form.row(tr!("plot-series-symbol-size"), |ui| {
            page.number_field(
                ui,
                "series_symbol_size",
                &mut series.symbol.size,
                &quantities::SYMBOL_SIZE,
            )
            .changed
        });
        let has_shape = series.symbol.shape != SymbolShape::None;
        let every = form.enabled(has_shape, |form| {
            form.row(tr!("plot-series-symbol-every"), |ui| {
                let mut value = f64::from(series.symbol.every.get());
                let changed = page
                    .number_field(
                        ui,
                        "series_symbol_every",
                        &mut value,
                        &quantities::SYMBOL_EVERY,
                    )
                    .changed;
                if changed {
                    series.symbol.every = stokesforge_plot::SymbolEvery::from_stored(value as u32);
                }
                changed
            })
        });
        if !has_shape {
            every
                .response
                .on_disabled_hover_text(tr!("disabled-symbol-every-no-shape"));
        }
        commit |= every.inner;
        if colors {
            let out = form.enabled(color_reason.is_none(), |form| {
                form.color(
                    &tr!("plot-series-symbol-color"),
                    &mut series.symbol.color,
                    ColorUsage::Curves,
                    Some(&tr!("plot-color-same-as-line")),
                    env,
                )
            });
            if let Some(reason) = &color_reason {
                out.response.on_disabled_hover_text(reason);
            } else if let Some(hint) = &color_hint {
                out.response.on_hover_text(hint);
            }
            if out.inner {
                series.color_source = stokesforge_plot::CurveColorSource::Picked;
            }
            commit |= out.inner;
        }
        commit
    });
    if committed && look(series) != before {
        series.color_source = stokesforge_plot::CurveColorSource::Picked;
    }
    committed
}

/// The Bins row of a Histogram series (#359).
fn bins_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
) -> bool {
    form.row(tr!("plot-series-bins"), |ui| {
        let mut bins = series.histogram_bins.get();
        let changed = page
            .number_field(
                ui,
                "series_histogram_bins",
                &mut bins,
                &quantities::HISTOGRAM_BINS,
            )
            .changed;
        match stokesforge_plot::BinCount::new(bins) {
            Some(count) if changed => {
                series.histogram_bins = count;
                true
            }
            _ => false,
        }
    })
}

/// The Width row of a Bar series (#359).
fn width_row(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    auto_bar_width: f64,
) -> bool {
    let hint = tr!(
        "common-value-auto",
        value = stokesforge_widgets::number_field::format_value(
            auto_bar_width,
            quantities::BAR_WIDTH.decimals
        )
    );
    // A width the software wrote (#634) is shown as Auto; typing one, even
    // equal to it, makes it a hand value for good (the flag, never a number
    // comparison).
    let mut shown = if series.bar_width_auto {
        None
    } else {
        series.bar_width
    };
    let changed = form.row(tr!("plot-series-bar-width"), |ui| {
        page.auto_number_field_effective(
            ui,
            "series_bar_width",
            &mut shown,
            &quantities::BAR_WIDTH,
            &hint,
            Some(auto_bar_width),
        )
        .changed
    });
    if changed {
        series.bar_width = shown;
        series.bar_width_auto = false;
    }
    changed
}

/// The Y axis row (#358): Left, or a right axis. Only the row's side changes;
/// the page moves the curve (#769).
fn axis_row(form: &mut Form<'_>, axis: &mut YAxisRow<'_>) -> bool {
    let options = axis.options();
    let locked = axis.sides.locked;
    form.row(tr!("plot-series-axis"), |ui| {
        let shown = ui.add_enabled_ui(!locked, |ui| {
            choice(ui, "plot_config_series_axis", &mut axis.side, &options)
        });
        if locked {
            shown
                .response
                .on_disabled_hover_text(tr!("plot-series-axis", "disabled"));
        } else {
            shown
                .response
                .on_hover_text(tr!("plot-series-axis", "hint"));
        }
        shown.inner
    })
}

/// What the group page shares between its curves (#510 D1, D2): the Y axis,
/// and Bins or Width when `bins` / `width` say every curve of the group has
/// that type. The first member is edited; the page copies what changed.
pub(crate) fn series_group_editor(
    ui: &mut egui::Ui,
    page: &TargetPage<'_>,
    series: &mut stokesforge_plot::SeriesSpec,
    (bins, width): (bool, bool),
    auto_bar_width: f64,
    axis: &mut YAxisRow<'_>,
) -> bool {
    form(ui, "plot_group_editor", |form| {
        let mut commit = false;
        form.section(tr!("curve-group-curves-section"));
        if bins {
            commit |= bins_row(form, page, series);
        }
        if width {
            commit |= width_row(form, page, series, auto_bar_width);
        }
        commit |= axis_row(form, axis);
        commit
    })
}

/// A "Y error" / "X error" row (#360): None, then the candidate columns.
fn error_row(
    form: &mut Form<'_>,
    (label, hint): (String, String),
    id_salt: &str,
    columns: &[(NodeId, String)],
    value: &mut Option<NodeId>,
) -> bool {
    form.row(label, |ui| {
        let mut options = vec![ChoiceOption::new(None, tr!("plot-series-error-none"))];
        options.extend(
            columns
                .iter()
                .map(|(id, name)| ChoiceOption::new(Some(*id), name.clone())),
        );
        let changed = choice(ui, id_salt, value, &options);
        help_text(ui, hint);
        changed
    })
}

/// Label of a [`PlotType`], including [`PlotType::Unknown`] (out of
/// caution: this arm exists so that the function stays total, but
/// `series_curve_editor` never shows it — an unknown type does not go through the
/// dropdown menu that calls this function).
pub(super) fn plot_type_label(plot_type: &PlotType) -> String {
    match plot_type {
        PlotType::Scatter => tr!("plot-type-scatter"),
        PlotType::Line => tr!("plot-type-line"),
        PlotType::LineScatter => tr!("plot-type-line-symbol"),
        PlotType::Bar => tr!("plot-type-bar"),
        PlotType::Histogram => tr!("plot-type-histogram"),
        PlotType::ErrorBar => tr!("plot-type-error-bars"),
        PlotType::Unknown(_) => tr!("plot-type-unknown"),
    }
}

/// Label of a [`LineStyle`].
pub(super) fn line_style_label(style: LineStyle) -> String {
    match style {
        LineStyle::None => tr!("plot-line-style-none"),
        LineStyle::Solid => tr!("plot-line-style-solid"),
        LineStyle::Dash => tr!("plot-line-style-dashed"),
        LineStyle::Dot => tr!("plot-line-style-dotted"),
        LineStyle::DashDot => tr!("plot-line-style-dash-dot"),
    }
}

/// Label of a [`SymbolShape`].
pub(super) fn symbol_shape_label(shape: SymbolShape) -> String {
    match shape {
        SymbolShape::None => tr!("plot-symbol-none"),
        SymbolShape::Circle => tr!("plot-symbol-circle"),
        SymbolShape::Square => tr!("plot-symbol-square"),
        SymbolShape::Triangle => tr!("plot-symbol-triangle"),
        SymbolShape::Diamond => tr!("plot-symbol-diamond"),
        SymbolShape::Plus => tr!("plot-symbol-plus"),
        SymbolShape::Cross => tr!("plot-symbol-cross"),
    }
}

/// Label of a [`LegendPosition`].
pub(super) fn legend_position_label(position: LegendPosition) -> String {
    match position {
        LegendPosition::TopLeft => tr!("plot-legend-top-left"),
        LegendPosition::TopRight => tr!("plot-legend-top-right"),
        LegendPosition::BottomLeft => tr!("plot-legend-bottom-left"),
        LegendPosition::BottomRight => tr!("plot-legend-bottom-right"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::{OverlaySpec, PanelSpec};

    /// #769: the greyed field of an overlay with its own X axis shows the side
    /// its Y axis is drawn on, other right axis layers of the cell or not.
    /// Witness: `on_right` from `is_right_axis_layer` shows Left.
    #[test]
    fn a_greyed_y_axis_field_shows_the_side_of_the_layer() {
        let mut spec = PlotSpec::empty("t").with_panels(PanelSpec::at(0, 0));
        for (x_top, y_right) in [(true, true), (true, false), (false, true), (false, true)] {
            let mut panel = PanelSpec::at(0, 0);
            panel.overlay = Some(OverlaySpec::new(x_top, y_right));
            spec.panels.push(panel);
        }
        for (layer, expected) in [(1, YSide::Right(Some(1))), (2, YSide::Left)] {
            let sides = LayerSides::of(&spec, layer);
            let row = sides.row();
            assert!(sides.locked, "layer {layer}");
            assert_eq!(row.side, expected, "layer {layer}");
            if let YSide::Right(shown) = row.side {
                // The choices are built from this list.
                assert_eq!(sides.right, Vec::from_iter(shown), "layer {layer}");
            }
        }
    }
}
