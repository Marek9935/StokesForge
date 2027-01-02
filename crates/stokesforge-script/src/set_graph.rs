//! `pyst.set_graph`: set an existing graph (#331, batch 2, S4).
//!
//! The keys are those of the Graph Properties window, named like the `plot`
//! options when they exist there too (`title`, `x_title`, `x_scale`,
//! `x_from`/`x_to`...). No new rule: the [`PlotSpec`] is edited then written
//! through `SetPlotSpec`, hence **a single history entry** whatever the number
//! of keys, in the script's undoable group. All keys are read and validated
//! before the first write: an unknown key or a refused value leaves nothing
//! behind. A call that changes nothing writes nothing.

use stokesforge_core::compose::{self, FigureOffset, FrameAxis, FreeField};
use stokesforge_core::NodeId;
use stokesforge_plot::{
    AxisScale, AxisSpec, LayerPlacement, LegendPosition, LengthUnit, PlotSpec, ReferenceLine,
};
use stokesforge_render_svg::SizeAxis;
use stokesforge_session::Snapshot;

use crate::bridge::{self, HostError, Side};
use crate::context::ScriptContext;
use crate::graph::{axis_range, update_axis};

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
    "x_scale_offset",
    "y_scale_offset",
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
    // Reference lines (#665): a list of data values per axis, replacing the list.
    "x_reference_lines",
    "y_reference_lines",
    // The tick labels of an axis (#676): what they are multiplied by (data
    // values stay as they are).
    "x_tick_label_factor",
    "y_tick_label_factor",
    // Significant digits of the scientific and engineering tick labels (#689).
    "x_tick_label_digits",
    "y_tick_label_digits",
    // How the tick labels are written (#689).
    "x_tick_label_notation",
    "y_tick_label_notation",
    // The top axis of an ordinary layer in a unit derived from the bottom
    // one (#657): the preset, and its title.
    "x_top_unit",
    "x_top_title",
    "x_visible",
    "y_visible",
    // The legend that lists the targeted panel's curves (#775), and which
    // curves it lists.
    "legend_curves",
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
#[derive(Default, PartialEq)]
pub(crate) struct AxisChange {
    pub(crate) title: Option<String>,
    pub(crate) scale: Option<AxisScale>,
    /// The offset of an Offset Reciprocal axis (`x_scale_offset`).
    pub(crate) offset: Option<f64>,
    pub(crate) bounds: (Option<f64>, Option<f64>),
    pub(crate) auto_range: Option<bool>,
    pub(crate) inverted: Option<bool>,
    pub(crate) grid: Option<bool>,
    /// The reference lines (#665), with their colour and dash (#686); replaces
    /// the whole list, an empty one clears it.
    pub(crate) reference_lines: Option<Vec<ReferenceLine>>,
    /// What the tick labels are multiplied by (#676): finite and above 0.
    pub(crate) tick_label_factor: Option<f64>,
    /// Significant digits of the scientific and engineering tick labels (#689): 1 to 10.
    pub(crate) tick_label_digits: Option<u8>,
    /// Notation of the tick labels (#689).
    pub(crate) tick_label_notation: Option<stokesforge_plot::TickNotation>,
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
        if let Some(lines) = &self.reference_lines {
            axis.reference_lines = lines.clone();
        }
        if let Some(factor) = self.tick_label_factor {
            axis.tick_label_factor = factor;
        }
        if let Some(digits) = self.tick_label_digits {
            axis.tick_label_digits = digits;
        }
        if let Some(notation) = self.tick_label_notation {
            axis.tick_label_notation = notation;
        }
        if let Some(visible) = self.visible {
            axis.visible = visible;
        }
        // Title, scale and bounds: the same gesture as `plot`, with its refusal
        // of a non-positive bound on a logarithmic scale.
        update_axis(axis, &self.title, self.scale, self.offset, range)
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
    /// The unit of the top axis (`x_top_unit`): `Some(None)` = same as the
    /// bottom axis (#657).
    pub(crate) top_unit: Option<Option<stokesforge_plot::AxisDerivation>>,
    pub(crate) top_title: Option<String>,
    /// `legend_curves`: `true` = the whole figure, `false` = the plot.
    pub(crate) legend_whole_figure: Option<bool>,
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
        side: Side,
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
        // The Y keys of `axis="right"` go to the right Y axis layer of the
        // cell, created if missing (#769); without a Y key, nothing is made.
        let y_layer = match side {
            Side::Left => Some(layer),
            Side::Right if self.y == AxisChange::default() => None,
            Side::Right => Some(bridge::layer_or_new(spec, cell, side)?),
        };
        // The top of the cell is taken by an overlay axis: a mirror, and so a
        // derived unit, never shares a side with it (#396, #657).
        let top_taken = spec.panels.get(layer).is_some_and(|own| {
            spec.panels.iter().any(|other| {
                (other.row, other.column) == (own.row, own.column)
                    && other.overlay.is_some_and(|o| o.x_top)
                    && other.bottom.visible
            })
        });
        let no_such_panel = || HostError::InvalidValue("the graph has no such panel".to_owned());
        if let Some(y_layer) = y_layer {
            let target = spec.panels.get_mut(y_layer).ok_or_else(no_such_panel)?;
            self.y.apply("y", &mut target.left)?;
        }
        let panel = spec.panels.get_mut(layer).ok_or_else(no_such_panel)?;
        if let Some(title) = &self.panel_title {
            panel.title.clone_from(title);
        }
        self.x.apply("x", &mut panel.bottom)?;
        if let Some(unit) = self.top_unit {
            if unit.is_some() {
                if panel.overlay.is_some() {
                    return Err(HostError::InvalidValue(
                        "x_top_unit needs an ordinary layer: an overlaid layer has its own top axis"
                            .to_owned(),
                    ));
                }
                if top_taken {
                    return Err(HostError::InvalidValue(
                        "x_top_unit is refused: an overlaid layer of this cell holds the top side"
                            .to_owned(),
                    ));
                }
                if !panel.bottom.scale.allows_derived_top() {
                    return Err(HostError::InvalidValue(
                        "x_top_unit needs a linear or log bottom axis (x_scale)".to_owned(),
                    ));
                }
                // A unit shows on the top mirror: asking for one turns it on.
                panel.top.mirror = true;
            }
            panel.set_top_unit(unit);
        }
        if let Some(title) = &self.top_title {
            panel.top.label.clone_from(title);
        }
        // The legend keys go to the legend that lists the panel's curves
        // (#775): that of its plot, whatever layer of it is targeted, or the
        // figure's.
        if let Some(whole) = self.legend_whole_figure {
            let from = if whole { layer } else { spec.legend_of(layer) };
            spec.set_legend_whole_figure(from, whole);
        }
        let holder = spec.legend_of(layer);
        let panel = spec.panels.get_mut(holder).ok_or_else(no_such_panel)?;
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
    side: Side,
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
        if let Some(warning) = bridge::set_graph_spec(session, graph, spec)? {
            context.warn(warning);
        }
    }
    Ok(())
}

/// The spec as drawn (#501): variables bound, for measuring only. Never stored.
fn bound<'a>(tree: &stokesforge_core::Tree, spec: &'a PlotSpec) -> std::borrow::Cow<'a, PlotSpec> {
    stokesforge_render_svg::bind_spec(tree, spec, &stokesforge_render_svg::FigureTexts::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::{AxisDerivation, OverlaySpec, PanelSpec, Panels};

    fn unit_change() -> Changes {
        Changes {
            top_unit: Some(Some(AxisDerivation::NmToWavenumber)),
            ..Changes::default()
        }
    }

    /// #657: a unit is refused on an overlaid layer (it has its own top axis),
    /// with nothing written. Witness: the overlay check removed.
    #[test]
    fn a_derived_unit_is_refused_on_an_overlaid_layer() {
        let base = PanelSpec::at(0, 0);
        let overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        let mut spec = PlotSpec::empty("T").with_panels(Panels::new(vec![base, overlay]));
        let tree = stokesforge_core::Project::new("P").unwrap();
        let outcome = unit_change().apply(tree.tree(), &mut spec, 1, (0, 0), Side::Left);
        assert!(matches!(outcome, Err(HostError::InvalidValue(_))));
        assert_eq!(spec.panels[1].top.derived, None);
    }

    /// #657: `x_top_unit` goes through the panel's one rule: from no unit to a
    /// unit the top's tick labels come on, nothing else of the axis changes on
    /// an open frame. Witness: `panel.top.derived = unit` written directly.
    #[test]
    fn a_unit_turns_the_top_labels_on_and_nothing_else() {
        let mut panel = PanelSpec::at(0, 0);
        panel.top.mirror = true;
        panel.top.tick_labels = false;
        panel.top.minor_ticks = true;
        panel.top.minor_tick_count = Some(4);
        let mut spec = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
        let tree = stokesforge_core::Project::new("P").unwrap();
        unit_change()
            .apply(tree.tree(), &mut spec, 0, (0, 0), Side::Left)
            .expect("applied");
        let top = &spec.panels[0].top;
        assert!(top.tick_labels);
        assert_eq!(top.derived, Some(AxisDerivation::NmToWavenumber));
        assert!(top.minor_ticks);
        assert_eq!(top.minor_tick_count, Some(4));
    }
}
