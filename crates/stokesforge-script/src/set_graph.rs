//! `pyst.set_graph`: set an existing graph (#331, batch 2, S4).
//!
//! The keys are those of the Graph Properties window, named like the `plot`
//! options when they exist there too (`title`, `x_title`, `x_scale`,
//! `x_from`/`x_to`...). No new rule: the [`PlotSpec`] is edited then written
//! through `SetPlotSpec`, hence **a single history entry** whatever the number
//! of keys, in the script's undoable group. All keys are read and validated
//! before the first write: an unknown key or a refused value leaves nothing
//! behind. A call that changes nothing writes nothing.

#[cfg(feature = "python")]
use pyo3::prelude::*;
#[cfg(feature = "python")]
use pyo3::types::PyDict;
use stokesforge_core::compose::{self, FigureOffset, FrameAxis, FreeField};
use stokesforge_core::NodeId;
use stokesforge_plot::{
    AxisScale, AxisSpec, LayerPlacement, LegendPosition, LengthUnit, PlotSpec, SeriesAxis,
};
#[cfg(feature = "python")]
use stokesforge_plot::{MAX_FIGURE_EXTENT, MAX_FRAME_SIZE, MIN_FRAME_SIZE};
use stokesforge_render_svg::SizeAxis;
use stokesforge_session::Snapshot;

use crate::bridge::{self, HostError};
use crate::context::ScriptContext;
#[cfg(feature = "python")]
use crate::engine;
#[cfg(feature = "python")]
use crate::graph::invalid;
use crate::graph::{axis_range, update_axis};
#[cfg(feature = "python")]
use crate::graph_size::parse_unit;
#[cfg(feature = "python")]
use crate::surface::{to_py_error, Handle};

/// The keys `set_graph` accepts, in one place: option parsing, the
/// documentation and the surface test all start from this list.
pub(crate) const SET_GRAPH_OPTIONS: &[&str] = &[
    // The graph.
    "title",
    "title_visible",
    "title_color",
    "text_color",
    "axes_color",
    "background",
    "stale_warning",
    "decimal_comma",
    // The graph font and text scale (#545): the default of every text left on Auto.
    "text_font",
    "text_scale",
    // The targeted panel.
    "panel_title",
    // The X axis (bottom) and the Y axis (left or right depending on `axis`).
    "x_title",
    "y_title",
    "x_scale",
    "y_scale",
    "x_from",
    "x_to",
    "y_from",
    "y_to",
    "x_auto_range",
    "y_auto_range",
    "x_inverted",
    "y_inverted",
    "x_grid",
    "y_grid",
    "x_visible",
    "y_visible",
    // The targeted panel's legend.
    "legend_visible",
    "legend_position",
    // Which header row gives the legend entries (#499), and its template.
    "legend_text_from",
    "legend_template",
    // The legend's box (#507), lengths in points.
    "legend_frame",
    "legend_frame_color",
    "legend_frame_width",
    "legend_background",
    "legend_columns",
    "legend_row_gap",
    "legend_column_gap",
    "legend_swatch_length",
    // The size (#399): plot area of the panel's column / row, Left / Top of the
    // first plot area (None = Auto), Figure size = Fixed. In `unit`.
    "plot_width",
    "plot_height",
    "plot_left",
    "plot_top",
    "fixed_size",
    // The total size of the image (#407), in `unit`: the frames follow.
    "figure_width",
    "figure_height",
    // Free layer placement (#411): the placement, and the position of the
    // layer of `panel` in page coordinates (Free only).
    "layer_placement",
    "layer_left",
    "layer_top",
];

/// A length in `unit` at most as precise as this once in points: the
/// comparison against the bounds tolerates the rounding of the conversion.
pub(crate) const LENGTH_TOLERANCE: f64 = 1e-9;

/// `value` rounded up to two decimals (the least a user can type and be
/// accepted at the bottom of a range).
pub(crate) fn ceil_2(value: f64) -> f64 {
    (value * 100.0 - 1e-6).ceil() / 100.0
}

/// `value` rounded down to two decimals.
pub(crate) fn floor_2(value: f64) -> f64 {
    (value * 100.0 + 1e-6).floor() / 100.0
}

/// A number with at most two decimals, no trailing zero: `1.27`, `70.56`, `36`.
pub(crate) fn short_number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What is asked to change on an axis; `None` = leave it alone.
#[derive(Default)]
pub(crate) struct AxisChange {
    pub(crate) title: Option<String>,
    pub(crate) scale: Option<AxisScale>,
    pub(crate) bounds: (Option<f64>, Option<f64>),
    pub(crate) auto_range: Option<bool>,
    pub(crate) inverted: Option<bool>,
    pub(crate) grid: Option<bool>,
    pub(crate) visible: Option<bool>,
}

impl AxisChange {
    fn apply(&self, name: &str, axis: &mut AxisSpec) -> Result<(), HostError> {
        let range = axis_range(name, self.bounds)?;
        if range.is_some() && self.auto_range == Some(true) {
            return Err(HostError::InvalidValue(format!(
                "{name}_auto_range=True contradicts {name}_from and {name}_to"
            )));
        }
        if let Some(auto) = self.auto_range {
            axis.auto_range = auto;
        }
        if let Some(inverted) = self.inverted {
            axis.inverted = inverted;
        }
        if let Some(grid) = self.grid {
            axis.grid = grid;
        }
        if let Some(visible) = self.visible {
            axis.visible = visible;
        }
        // Title, scale and bounds: the same gesture as `plot`, with its refusal
        // of a non-positive bound on a logarithmic scale.
        update_axis(axis, &self.title, self.scale, range)
    }
}

/// The requested changes: Rust data only, they cross `Python::detach`.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) title: Option<String>,
    pub(crate) title_visible: Option<bool>,
    pub(crate) title_color: Option<String>,
    pub(crate) text_color: Option<String>,
    pub(crate) axes_color: Option<String>,
    pub(crate) background: Option<String>,
    pub(crate) stale_warning: Option<bool>,
    pub(crate) decimal_comma: Option<bool>,
    pub(crate) text_font: Option<String>,
    /// Percent, `Some(None)` = Auto (100 %).
    pub(crate) text_scale: Option<Option<f64>>,
    pub(crate) panel_title: Option<String>,
    pub(crate) x: AxisChange,
    pub(crate) y: AxisChange,
    pub(crate) legend_visible: Option<bool>,
    pub(crate) legend_position: Option<LegendPosition>,
    pub(crate) legend_text_from: Option<stokesforge_plot::LegendTextFrom>,
    pub(crate) legend_template: Option<String>,
    pub(crate) legend_frame: Option<bool>,
    pub(crate) legend_frame_color: Option<String>,
    pub(crate) legend_frame_width: Option<f64>,
    pub(crate) legend_background: Option<String>,
    pub(crate) legend_columns: Option<u32>,
    pub(crate) legend_row_gap: Option<f64>,
    pub(crate) legend_column_gap: Option<f64>,
    pub(crate) legend_swatch_length: Option<f64>,
    /// Sizes in points (already converted and checked). Left / Top: the inner
    /// `None` is Auto.
    pub(crate) plot_width: Option<f64>,
    pub(crate) plot_height: Option<f64>,
    pub(crate) plot_left: Option<Option<f64>>,
    pub(crate) plot_top: Option<Option<f64>>,
    pub(crate) fixed_size: Option<bool>,
    /// The total size of the image in points (#407); checked against the
    /// range the graph allows when applied.
    pub(crate) figure_width: Option<f64>,
    pub(crate) figure_height: Option<f64>,
    /// The unit the call was given in, for the messages.
    pub(crate) unit: LengthUnit,
    /// `true` = free placement, `false` = regular grid (#411).
    pub(crate) free_placement: Option<bool>,
    /// Page coordinates of the layer of `panel` in free placement, in points.
    pub(crate) layer_left: Option<f64>,
    pub(crate) layer_top: Option<f64>,
}

impl Changes {
    /// True if a key needs the plot areas to be stored: a graph from an old
    /// file is given the ones it is drawn with first.
    pub(crate) fn sets_size(&self) -> bool {
        self.plot_width.is_some()
            || self.plot_height.is_some()
            || self.plot_left.is_some()
            || self.plot_top.is_some()
            || self.fixed_size.is_some()
            || self.figure_width.is_some()
            || self.figure_height.is_some()
    }

    /// The placement the graph has once the call is applied.
    pub(crate) fn target_free(&self, before: &PlotSpec) -> bool {
        self.free_placement
            .unwrap_or(before.layer_placement == LayerPlacement::Free)
    }

    #[cfg(feature = "python")]
    fn parse(options: &Bound<'_, PyDict>, unit: LengthUnit) -> PyResult<Self> {
        let mut changes = Self {
            unit,
            ..Self::default()
        };
        for (key, value) in options.iter() {
            let key: String = key.extract()?;
            let string = || {
                value
                    .extract::<String>()
                    .map_err(|_| invalid(format!("{key} must be a string")))
            };
            let boolean = || {
                value
                    .extract::<bool>()
                    .map_err(|_| invalid(format!("{key} must be True or False")))
            };
            // Empty = automatic, otherwise `#RRGGBB` or `#RRGGBBAA`.
            let color = || {
                let text = string()?;
                if !text.is_empty() && stokesforge_plot::parse_hex(&text).is_none() {
                    return Err(invalid(format!(
                        "{key} must be a hexadecimal RGB or RGBA color, or an empty string"
                    )));
                }
                Ok(text)
            };
            let scale = || match string()?.as_str() {
                "linear" => Ok(AxisScale::Linear),
                "log" => Ok(AxisScale::Log),
                _ => Err(invalid("unknown axis scale: use linear or log")),
            };
            let bound = || {
                value
                    .extract::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))
            };
            // A length in `unit`, refused (never brought back) outside
            // `[low, high]` points; the message gives the range in `unit`.
            let length = |low: f64, high: f64| {
                let number = value
                    .extract::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))?;
                let points = unit.to_points(number);
                if points < low - LENGTH_TOLERANCE || points > high + LENGTH_TOLERANCE {
                    return Err(invalid(format!(
                        "{key} must be between {} and {} {}",
                        short_number(unit.from_points(low)),
                        short_number(unit.from_points(high)),
                        unit.symbol()
                    )));
                }
                Ok(points.clamp(low, high))
            };
            // A legend length in points (D4: never `unit`), refused outside
            // `[low, high]`.
            let points = |low: f64, high: f64| {
                let number = value
                    .extract::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| invalid(format!("{key} must be a finite number")))?;
                if number < low || number > high {
                    return Err(invalid(format!(
                        "{key} must be between {} and {} pt",
                        short_number(low),
                        short_number(high)
                    )));
                }
                Ok(number)
            };
            // Left / Top: a length from the image edge, or `None` = Auto.
            let offset = || {
                if value.is_none() {
                    Ok(None)
                } else {
                    length(0.0, MAX_FRAME_SIZE).map(Some)
                }
            };
            // A page coordinate: may be negative, refused beyond the bound
            // the stored position is brought into.
            let position = || length(-MAX_FIGURE_EXTENT / 2.0, MAX_FIGURE_EXTENT / 2.0);
            match key.as_str() {
                "layer_placement" => {
                    changes.free_placement = Some(match string()?.as_str() {
                        "grid" => false,
                        "free" => true,
                        _ => return Err(invalid("unknown layer placement: use grid or free")),
                    })
                }
                "layer_left" => changes.layer_left = Some(position()?),
                "layer_top" => changes.layer_top = Some(position()?),
                "plot_width" => changes.plot_width = Some(length(MIN_FRAME_SIZE, MAX_FRAME_SIZE)?),
                "plot_height" => {
                    changes.plot_height = Some(length(MIN_FRAME_SIZE, MAX_FRAME_SIZE)?)
                }
                "figure_width" => changes.figure_width = Some(unit.to_points(bound()?)),
                "figure_height" => changes.figure_height = Some(unit.to_points(bound()?)),
                "plot_left" => changes.plot_left = Some(offset()?),
                "plot_top" => changes.plot_top = Some(offset()?),
                "fixed_size" => changes.fixed_size = Some(boolean()?),
                "title" => changes.title = Some(string()?),
                "title_visible" => changes.title_visible = Some(boolean()?),
                "title_color" => changes.title_color = Some(color()?),
                "text_color" => changes.text_color = Some(color()?),
                "axes_color" => changes.axes_color = Some(color()?),
                "background" => changes.background = Some(color()?),
                "stale_warning" => changes.stale_warning = Some(boolean()?),
                "decimal_comma" => changes.decimal_comma = Some(boolean()?),
                "text_font" => changes.text_font = Some(string()?.trim().to_owned()),
                "text_scale" => {
                    // A percentage (25 to 400), or `None` = Auto (100 %).
                    changes.text_scale = Some(if value.is_none() {
                        None
                    } else {
                        let (low, high) = (
                            stokesforge_plot::GraphText::SCALE_RANGE.0 * 100.0,
                            stokesforge_plot::GraphText::SCALE_RANGE.1 * 100.0,
                        );
                        let percent = value
                            .extract::<f64>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| invalid("text_scale must be a finite number"))?;
                        if percent < low || percent > high {
                            return Err(invalid(format!(
                                "text_scale must be between {} and {} %",
                                short_number(low),
                                short_number(high)
                            )));
                        }
                        Some(percent)
                    })
                }
                "panel_title" => changes.panel_title = Some(string()?),
                "x_title" => changes.x.title = Some(string()?),
                "y_title" => changes.y.title = Some(string()?),
                "x_scale" => changes.x.scale = Some(scale()?),
                "y_scale" => changes.y.scale = Some(scale()?),
                "x_from" => changes.x.bounds.0 = Some(bound()?),
                "x_to" => changes.x.bounds.1 = Some(bound()?),
                "y_from" => changes.y.bounds.0 = Some(bound()?),
                "y_to" => changes.y.bounds.1 = Some(bound()?),
                "x_auto_range" => changes.x.auto_range = Some(boolean()?),
                "y_auto_range" => changes.y.auto_range = Some(boolean()?),
                "x_inverted" => changes.x.inverted = Some(boolean()?),
                "y_inverted" => changes.y.inverted = Some(boolean()?),
                "x_grid" => changes.x.grid = Some(boolean()?),
                "y_grid" => changes.y.grid = Some(boolean()?),
                "x_visible" => changes.x.visible = Some(boolean()?),
                "y_visible" => changes.y.visible = Some(boolean()?),
                "legend_visible" => changes.legend_visible = Some(boolean()?),
                "legend_position" => {
                    changes.legend_position = Some(match string()?.as_str() {
                        "top_left" => LegendPosition::TopLeft,
                        "top_right" => LegendPosition::TopRight,
                        "bottom_left" => LegendPosition::BottomLeft,
                        "bottom_right" => LegendPosition::BottomRight,
                        _ => {
                            return Err(invalid(
                                "unknown legend position: use top_left, top_right, bottom_left or bottom_right",
                            ))
                        }
                    })
                }
                "legend_text_from" => {
                    let text = string()?;
                    let from = stokesforge_plot::LegendTextFrom::from_key(&text);
                    if matches!(from, stokesforge_plot::LegendTextFrom::Unknown(_)) {
                        return Err(invalid(
                            "unknown legend text source: use long_name, comments, x_prime, units, short_name, long_name_units, long_name_comments or custom",
                        ));
                    }
                    changes.legend_text_from = Some(from);
                }
                "legend_template" => changes.legend_template = Some(string()?),
                "legend_frame" => changes.legend_frame = Some(boolean()?),
                "legend_frame_color" => changes.legend_frame_color = Some(color()?),
                "legend_frame_width" => {
                    changes.legend_frame_width =
                        Some(points(0.25, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
                }
                "legend_background" => changes.legend_background = Some(color()?),
                "legend_columns" => {
                    changes.legend_columns = Some(
                        value
                            .extract::<u32>()
                            .ok()
                            .filter(|n| (1..=1000).contains(n))
                            .ok_or_else(|| {
                                invalid(format!("{key} must be an integer between 1 and 1000"))
                            })?,
                    )
                }
                "legend_row_gap" => {
                    changes.legend_row_gap =
                        Some(points(0.0, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
                }
                "legend_column_gap" => {
                    changes.legend_column_gap =
                        Some(points(0.0, stokesforge_plot::LegendSpec::MAX_LENGTH)?)
                }
                "legend_swatch_length" => {
                    changes.legend_swatch_length = Some(points(
                        stokesforge_plot::LegendSpec::MIN_SWATCH_LENGTH,
                        stokesforge_plot::LegendSpec::MAX_LENGTH,
                    )?)
                }
                _ => {
                    return Err(invalid(format!(
                        "unknown graph option: {key} (accepted: {})",
                        SET_GRAPH_OPTIONS.join(", ")
                    )))
                }
            }
        }
        if (changes.figure_width.is_some() || changes.figure_height.is_some())
            && (changes.plot_width.is_some() || changes.plot_height.is_some())
        {
            return Err(invalid(
                "figure_width and figure_height cannot be combined with plot_width or plot_height: give the size of the image or the size of the plot area",
            ));
        }
        Ok(changes)
    }

    /// Fits the total size of the image along `axis`, measured on the text as
    /// drawn (#501), the frames written into the stored `spec` only, the frames following in
    /// proportion (#407). A value out of the range the graph allows is refused
    /// with that range, never brought back.
    fn fit_figure(
        &self,
        tree: &stokesforge_core::Tree,
        spec: &mut PlotSpec,
        key: &str,
        axis: SizeAxis,
        points: f64,
    ) -> Result<(), HostError> {
        let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
        let choice = stokesforge_render_svg::FontChoice::default();
        let fitted = stokesforge_render_svg::fit_figure_size(
            &bound(tree, spec),
            &measurer,
            &choice,
            axis,
            points,
        )
        .ok()
        .flatten()
        .ok_or_else(|| {
            HostError::InvalidValue(format!(
                "{key} cannot be set: the graph has no plot area to scale"
            ))
        })?;
        let (low, high) = fitted.range;
        if points < low - LENGTH_TOLERANCE || points > high + LENGTH_TOLERANCE {
            return Err(HostError::InvalidValue(format!(
                "{key} must be between {} and {} {}",
                short_number(ceil_2(self.unit.from_points(low))),
                short_number(floor_2(self.unit.from_points(high))),
                self.unit.symbol()
            )));
        }
        fitted.apply_to(spec);
        Ok(())
    }

    /// Applies the changes to the spec; `layer` is the rank of the targeted
    /// panel, `cell` its `(row, column)`.
    fn apply(
        &self,
        tree: &stokesforge_core::Tree,
        spec: &mut PlotSpec,
        layer: usize,
        cell: (usize, usize),
        side: SeriesAxis,
    ) -> Result<(), HostError> {
        // The placement first (#411): the other keys act on the result. `layer`
        // stays the rank of the panel; its grid identity is read again.
        let free = self.target_free(spec);
        if free != (spec.layer_placement == LayerPlacement::Free) {
            let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
            let choice = stokesforge_render_svg::FontChoice::default();
            if !stokesforge_render_svg::set_layer_placement(
                spec,
                free,
                &measurer,
                &choice,
                &|spec| bound(tree, spec),
            ) {
                return Err(HostError::InvalidValue(
                    "the layer placement cannot be switched: the layers do not fit a grid"
                        .to_owned(),
                ));
            }
        }
        let cell = spec
            .panels
            .get(layer)
            .map_or(cell, |panel| (panel.row, panel.column));
        if free && (self.plot_left.is_some() || self.plot_top.is_some()) {
            return Err(HostError::InvalidValue(
                "plot_left and plot_top do not apply to free layer placement: use layer_left and layer_top"
                    .to_owned(),
            ));
        }
        if !free && (self.layer_left.is_some() || self.layer_top.is_some()) {
            return Err(HostError::InvalidValue(
                "layer_left and layer_top need free layer placement: the graph uses the regular grid"
                    .to_owned(),
            ));
        }
        if let Some(title) = &self.title {
            spec.title.clone_from(title);
        }
        if let Some(visible) = self.title_visible {
            spec.title_visible = visible;
        }
        if let Some(color) = &self.title_color {
            spec.title_color.clone_from(color);
        }
        // The graph-level colours (#550): only these fields, a part with its
        // own colour keeps it.
        if let Some(color) = &self.text_color {
            spec.set_text_color(color);
        }
        if let Some(color) = &self.axes_color {
            spec.set_axes_color(color);
        }
        if let Some(background) = &self.background {
            spec.background.clone_from(background);
        }
        if let Some(stale) = self.stale_warning {
            spec.stale_warning = stale;
        }
        if let Some(comma) = self.decimal_comma {
            spec.decimal_comma = comma;
        }
        if let Some(font) = &self.text_font {
            spec.text_font.clone_from(font);
        }
        if let Some(percent) = self.text_scale {
            spec.text_scale = percent.map(|percent| percent / 100.0);
        }
        let panel = spec
            .panels
            .get_mut(layer)
            .ok_or_else(|| HostError::InvalidValue("the graph has no such panel".to_owned()))?;
        if let Some(title) = &self.panel_title {
            panel.title.clone_from(title);
        }
        self.x.apply("x", &mut panel.bottom)?;
        self.y.apply("y", panel.axis_mut(side.side()))?;
        if let Some(visible) = self.legend_visible {
            panel.legend.visible = visible;
        }
        if let Some(position) = self.legend_position {
            panel.legend.position = position;
        }
        if let Some(from) = &self.legend_text_from {
            panel.legend.text.from = from.clone();
        }
        if let Some(template) = &self.legend_template {
            panel.legend.text.template.clone_from(template);
        }
        let legend = &mut panel.legend;
        if let Some(frame) = self.legend_frame {
            legend.frame = frame;
        }
        if let Some(color) = &self.legend_frame_color {
            legend.frame_color.clone_from(color);
        }
        if let Some(width) = self.legend_frame_width {
            legend.frame_width = Some(width);
        }
        if let Some(background) = &self.legend_background {
            legend.background.clone_from(background);
        }
        if let Some(columns) = self.legend_columns {
            legend.columns = columns;
        }
        if let Some(gap) = self.legend_row_gap {
            legend.row_gap = Some(gap);
        }
        if let Some(gap) = self.legend_column_gap {
            legend.column_gap = Some(gap);
        }
        if let Some(length) = self.legend_swatch_length {
            legend.swatch_length = Some(length);
        }
        // The size, through the setters of the interface (#399). They only
        // refuse a graph that stores no plot area and could not be given any
        // (more cells than the layout stores): never a silent no-op.
        let stored = |done: bool| {
            if done {
                Ok(())
            } else {
                Err(HostError::InvalidValue(
                    "the plot areas of this graph cannot be set: it has too many cells".to_owned(),
                ))
            }
        };
        if free {
            for (field, value) in [
                (FreeField::Width, self.plot_width),
                (FreeField::Height, self.plot_height),
                (FreeField::Left, self.layer_left),
                (FreeField::Top, self.layer_top),
            ] {
                if let Some(value) = value {
                    stored(compose::set_free_frame(spec, layer, field, value))?;
                }
            }
        } else if let Some(width) = self.plot_width {
            stored(compose::set_frame_size(
                spec,
                FrameAxis::Column,
                cell.1,
                width,
            ))?;
        }
        if let (false, Some(height)) = (free, self.plot_height) {
            stored(compose::set_frame_size(
                spec,
                FrameAxis::Row,
                cell.0,
                height,
            ))?;
        }
        if let Some(left) = self.plot_left {
            stored(compose::set_figure_offset(spec, FigureOffset::Left, left))?;
        }
        if let Some(top) = self.plot_top {
            stored(compose::set_figure_offset(spec, FigureOffset::Top, top))?;
        }
        if let Some(fixed) = self.fixed_size {
            if free {
                // A free graph stores no grid frame to test: the flag alone.
                spec.fixed_figure = fixed;
            } else {
                stored(compose::set_fixed_figure(spec, fixed))?;
            }
        }
        // The total size last (#407): the bands it keeps depend on the title,
        // the axes, Fixed, Left / Top and the placement set above. Width
        // first: the height is measured at the new width.
        if let Some(width) = self.figure_width {
            self.fit_figure(tree, spec, "figure_width", SizeAxis::Width, width)?;
        }
        if let Some(height) = self.figure_height {
            self.fit_figure(tree, spec, "figure_height", SizeAxis::Height, height)?;
        }
        Ok(())
    }
}

pub(crate) fn set_graph_native(
    context: &ScriptContext,
    graph: NodeId,
    epoch: u64,
    panel: (usize, usize),
    side: SeriesAxis,
    changes: &Changes,
) -> Result<(), HostError> {
    let prepare = |snapshot: &Snapshot| {
        let before = bridge::graph_spec(snapshot, graph, epoch)?;
        let layer = bridge::base_layer_at(&before, panel.0, panel.1).ok_or_else(|| {
            HostError::InvalidValue(format!(
                "the graph has no panel at row {}, column {}",
                panel.0, panel.1
            ))
        })?;
        let mut spec = before.clone();
        let switching =
            changes.target_free(&before) != (before.layer_placement == LayerPlacement::Free);
        // A size key on a graph from an old file: it is given the plot areas
        // it is drawn with first (G7), and a call that then changes nothing
        // writes nothing, the graph staying as it was. A switch to free fixes
        // them itself; a free graph is never legacy.
        if changes.sets_size() && !switching && before.layer_placement == LayerPlacement::Grid {
            bridge::fix_frames(&snapshot.tree, Some(&before), &mut spec);
        }
        let reference = if switching {
            before.clone()
        } else {
            spec.clone()
        };
        changes.apply(&snapshot.tree, &mut spec, layer, panel, side)?;
        let changed = spec != reference;
        Ok::<_, HostError>((spec, changed))
    };
    let session = context.session();
    let snapshot = session.snapshot().map_err(HostError::from_session)?;
    let (mut spec, mut changed) = prepare(&snapshot)?;
    if !changed {
        return Ok(());
    }
    if context.begin_write()? {
        // Same validation under the script group's exclusive reservation.
        let snapshot = session.snapshot().map_err(HostError::from_session)?;
        (spec, changed) = prepare(&snapshot)?;
    }
    if changed {
        bridge::set_graph_spec(session, graph, spec)?;
    }
    Ok(())
}

/// Sets an existing graph through the keys of the Graph Properties window; a
/// single history entry (`pyst.undo()` undoes it). Keys not given change
/// nothing.
///
/// The graph: `title`, `title_visible`, `title_color` (`'#RRGGBB'`, `''` =
/// automatic), `text_color` and `axes_color` (`'#RRGGBB'`, `''` = automatic: the
/// graph-level colours, which only the parts left on automatic follow, as the
/// General tab does), `background` (`'#RRGGBB[AA]'`, `''` = white), `stale_warning`,
/// `decimal_comma` (booleans), `text_font` (a family name, `''` = the embedded
/// default) and `text_scale` (percent, 25 to 400, `None` = 100 %): the font and
/// the scale of every text left on Auto (titles, ticks, legend, colour bar, new
/// free texts); a text with its own font or size keeps it. The panel `panel=(row, column)`: `panel_title`,
/// `legend_visible`, `legend_position` (`'top_left'`, `'top_right'`,
/// `'bottom_left'`, `'bottom_right'`), `legend_text_from` (`'long_name'`,
/// `'comments'`, `'x_prime'`, `'units'`, `'short_name'`, `'long_name_units'`,
/// `'long_name_comments'`, `'custom'`) and `legend_template` (Typst markup of
/// `'custom'`, which reads the string variables `long-name`/`ln`,
/// `short-name`/`sn`, `units`/`u`, `comments`/`c`, `x-prime`/`xp`: for example
/// `'*#ln* #if u != "" [(#u)]'`). The legend box, lengths in points (never
/// `unit`): `legend_frame` (boolean), `legend_frame_color` (`'#RRGGBB'`, `''` =
/// automatic), `legend_frame_width` (0.25 to 400), `legend_background`
/// (`'#RRGGBB[AA]'`, `''` = automatic), `legend_columns` (1 to 1000, entries
/// fill down first), `legend_row_gap` and `legend_column_gap` (0 to 400) and
/// `legend_swatch_length` (4 to 400). The X axis (bottom) and the Y axis
/// (`axis='left'` or `'right'`): `x_title`/`y_title`,
/// `x_scale`/`y_scale` (`'linear'`, `'log'`), `x_from` and `x_to` (given
/// together and different; `from > to` draws the axis reversed) and
/// `y_from`/`y_to`, `x_auto_range`/`y_auto_range` (turns view framing back to
/// automatic), `x_inverted`/`y_inverted`, `x_grid`/`y_grid`,
/// `x_visible`/`y_visible`. Titles: Typst markup, as in `plot`.
///
/// The size, in `unit` (`'cm'` by default, `'mm'`, `'pt'` or `'in'`; never the
/// unit of the Preferences): `plot_width` (plot area of the column of `panel`)
/// and `plot_height` (of its row), each between 1.27 cm and 70.56 cm (36 to
/// 2000 pt), `plot_left` and `plot_top` (distance from the image edge to the
/// first plot area, `None` = Auto, 0 to 70.56 cm; a value below what the axes
/// need is kept and drawn raised to it) and `fixed_size` (Figure size =
/// Fixed). The total size of the image is set with `figure_width` and
/// `figure_height` (#407): the frames follow in proportion, axes, margins and
/// titles keeping their size (in free placement, positions and frames scale
/// about the top-left layer). They are applied last, after everything else in
/// the call, and cannot be combined with `plot_width` / `plot_height`. The
/// range depends on the graph (smallest frame 1.27 cm, largest 70.56 cm, the
/// bands around them); a value out of it is refused with the range. The image
/// is whole points, so the size lands within half a point (read it with
/// `pyst.graph_size`). A value out of range is refused, never brought back. A
/// graph from an old file is given the plot areas it is drawn with in the same
/// history entry.
///
/// Layer placement (#411): `layer_placement='grid'` or `'free'` switches the
/// graph like Graph Properties does, first in the call (switching to free moves
/// nothing; back to the grid, layers are put in rows then columns and each
/// column and row takes its largest frame). `panel=(row, column)` is read in the
/// placement the graph has when the call starts. In free placement
/// `plot_width` and `plot_height` set the frame of `panel` alone, `layer_left`
/// and `layer_top` its position in stable page coordinates (in `unit`, may be
/// negative, at most 352.78 cm either side of the origin), and `plot_left` /
/// `plot_top` are refused; on the regular grid `layer_left` / `layer_top` are
/// refused.
///
/// An unknown key or unit, a value of the wrong type or refused bounds raise
/// `InvalidValueError` without writing anything; `BrokenReferenceError` for a
/// stale handle.
#[cfg(feature = "python")]
#[pyfunction]
#[pyo3(signature = (graph, *, panel=(0, 0), axis="left", unit="cm", **options))]
pub(crate) fn set_graph(
    py: Python<'_>,
    graph: &Handle,
    panel: (usize, usize),
    axis: &str,
    unit: &str,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let context = engine::current_context()?;
    context.check_interrupt()?;
    let side = match axis {
        "left" => SeriesAxis::Left,
        "right" => SeriesAxis::Right,
        _ => return Err(invalid("unknown axis: use left or right")),
    };
    let unit = parse_unit(unit)?;
    let changes = match options {
        Some(options) => Changes::parse(options, unit)?,
        None => Changes::default(),
    };
    let (id, epoch) = (graph.id, graph.epoch);
    py.detach(|| set_graph_native(&context, id, epoch, panel, side, &changes))
        .map_err(to_py_error)
}

/// The spec as drawn (#501): variables bound, for measuring only. Never stored.
fn bound<'a>(tree: &stokesforge_core::Tree, spec: &'a PlotSpec) -> std::borrow::Cow<'a, PlotSpec> {
    stokesforge_render_svg::bind_spec(tree, spec, &stokesforge_render_svg::FigureTexts::default())
}
