//! Which component of a graph is under a pixel — title, plot area, axis or
//! axis title.
//!
//! Used by the interface's right click ("properties of what I point at").
//! Lives here rather than in `stokesforge-render-egui` for the same reason as
//! [`crate::interact`]: it is pure geometry on a [`DrawnPlot`], independent of
//! the backend.
//!
//! # Where the geometry comes from
//!
//! Nothing is rebuilt next to the drawing: the plot area
//! ([`DrawnPanel::pixel_origin`]/[`DrawnPanel::pixel_size`]), the thickness
//! of the tick areas ([`DrawnPanel::axis_areas`]) and the title band
//! ([`DrawnPlot::title_height`]) are those that Plotters actually allocated,
//! copied over by [`crate::pipeline`].
//!
//! An axis is picked on its line, its tick marks and its numbers, plus a few
//! pixels (#746): [`AxisArea::reach`] says how far they go. The rest of its area
//! is the background, except the axis title, picked on its own text.

use crate::pipeline::{DrawnPanel, DrawnPlot};
use stokesforge_plot::{SeriesRef, TextTarget};

/// Width, **in points on screen**, of the strip inward from the edge of the
/// plot area that picks the axis line (#385, narrowed by #746). The caller
/// gives the figure pixels of one point, so that it stays the same on screen
/// whatever the display density or the enlargement of the figure.
pub const AXIS_LINE_TOLERANCE_POINTS: f64 = 2.0;

/// Margin, **in points on screen**, past the numbers (or the tick marks) of an
/// axis that still picks it (#746).
pub const AXIS_OUTER_MARGIN_POINTS: f64 = 4.0;

/// Fraction of the size of the plot area that the strip never exceeds, so
/// that a tiny plot keeps an interior.
const AXIS_LINE_MAX_FRACTION: f64 = 0.25;

/// An axis of a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisSide {
    /// Abscissas, below the plot area.
    Bottom,
    /// Main ordinate, on the left.
    Left,
    /// Secondary ordinate, on the right.
    Right,
    /// The top mirror axis of an ordinary layer (#396). An overlaid layer's
    /// X axis, drawn at the top, is still reported as `Bottom`.
    Top,
}

/// A component of a graph, picked by a pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlotComponent {
    /// The graph title, at the top of the figure.
    Title,
    /// The plot area of the panel with the given index (in
    /// [`DrawnPlot::panels`]).
    PlotArea { panel: usize },
    /// An axis: its line and its tick marks.
    Axis { panel: usize, side: AxisSide },
    /// The tick numbers of an axis (#756), `side` as for [`Self::Axis`]. A
    /// mirror writes with the settings of the axis it repeats
    /// (`PanelSpec::tick_label_source`).
    TickLabels { panel: usize, side: AxisSide },
    /// A free text (issue #35): `index` in `PanelSpec::annotations`.
    /// Takes priority over everything else — it is drawn on top.
    Annotation { panel: usize, index: usize },
    /// A graphic object (issue #76): `index` in `PanelSpec::shapes`.
    /// Picked on its stroke, or inside it if filled; takes priority over the
    /// plot area, below the free texts.
    Shape { panel: usize, index: usize },
    /// A title or a legend (issue #53): double-click to edit it,
    /// drag to move it. Drawn over the plot area like the free texts, hence
    /// it takes priority over it and over the axes.
    Text(TextTarget),
    /// A line of the legend of panel `panel` (in [`DrawnPlot::panels`]):
    /// `curve` is the series it shows, its layer by its index in the spec,
    /// which is an axis layer over that one for some lines (#771). Takes
    /// priority over [`Self::Text`] of the same legend.
    LegendEntry { panel: usize, curve: SeriesRef },
}

impl PlotComponent {
    /// The panel and side of an axis, picked on its line or on its numbers.
    pub fn axis(self) -> Option<(usize, AxisSide)> {
        match self {
            Self::Axis { panel, side } | Self::TickLabels { panel, side } => Some((panel, side)),
            _ => None,
        }
    }
}

/// The component under pixel `(x, y)` (backend coordinate space, that of
/// [`DrawnPanel::pixel_origin`]), or `None` if it only points at the
/// background (margins, space between panels).
pub fn component_at(plot: &DrawnPlot, x: f64, y: f64) -> Option<PlotComponent> {
    component_at_scaled(plot, x, y, 1.0)
}

/// Same as [`component_at`], with the size of one screen point in **figure
/// pixels** (#385): the caller passes `1 / display_scale`, and the tolerances
/// around an axis keep their size on screen. A negative or non-finite value
/// means no tolerance.
pub fn component_at_scaled(plot: &DrawnPlot, x: f64, y: f64, point: f64) -> Option<PlotComponent> {
    let point = if point.is_finite() {
        point.max(0.0)
    } else {
        0.0
    };
    let line_tolerance = AXIS_LINE_TOLERANCE_POINTS * point;
    let margin = AXIS_OUTER_MARGIN_POINTS * point;
    // The last drawn is on top: search from the last to the first. In free
    // placement (#398) that is front to back by cell rank, and what lies under
    // the outer rectangle of a cell drawn after its own is hidden. On the grid
    // every rank is 0: nothing is hidden and the order is the spec's.
    let on_top = front_to_back(plot, x, y, true);
    let by_index = front_to_back(plot, x, y, false);
    // The legend of the whole figure is painted after every cell (#775), so no
    // cell hides it, unlike the legend of a plot below.
    for (panel, drawn) in plot.panels.iter().enumerate() {
        if drawn.figure_legend {
            if let Some(hit) = legend_at(panel, drawn, x, y) {
                return Some(hit);
            }
        }
    }
    // A legend painted over the objects of its plot (#775) is in front of them.
    for &panel in &on_top {
        let drawn = &plot.panels[panel];
        if drawn.legend_above_objects {
            if let Some(hit) = legend_at(panel, drawn, x, y) {
                return Some(hit);
            }
        }
    }
    for &panel in &on_top {
        let drawn = &plot.panels[panel];
        if let Some(annotation) = drawn.annotations.iter().rev().find(|a| a.contains(x, y)) {
            return Some(PlotComponent::Annotation {
                panel,
                index: annotation.index,
            });
        }
    }
    // The graphic objects (issue #76): the topmost first, and only within
    // the plot area where they are clipped, unless fixed to the frame (#775).
    for &panel in &on_top {
        let drawn = &plot.panels[panel];
        let (left, top) = (drawn.pixel_origin.0 as f64, drawn.pixel_origin.1 as f64);
        let inside = x >= left
            && x <= left + drawn.pixel_size.0 as f64
            && y >= top
            && y <= top + drawn.pixel_size.1 as f64;
        if let Some(shape) = drawn
            .shapes
            .iter()
            .rev()
            .find(|s| (s.fixed || inside) && s.contains(x, y))
        {
            return Some(PlotComponent::Shape {
                panel,
                index: shape.index,
            });
        }
    }
    // The titles and legends (issue #53), from the last panel to the first;
    // the legend first by its rows, then by its frame.
    for &panel in &on_top {
        let drawn = &plot.panels[panel];
        if let Some(hit) = legend_at(panel, drawn, x, y) {
            return Some(hit);
        }
        if let Some(text) = drawn.texts.iter().rev().find(|text| text.contains(x, y)) {
            return Some(PlotComponent::Text(text.target));
        }
    }
    if let Some(title) = plot.title.filter(|title| title.contains(x, y)) {
        return Some(PlotComponent::Text(title.target));
    }
    if y >= 0.0 && y < plot.title_height as f64 {
        return Some(PlotComponent::Title);
    }
    // The tick areas first, all layers together: overlaid layers (#167)
    // share the plot area, but each has its own axes.
    by_index
        .iter()
        .find_map(|&index| axis_component_at(index, &plot.panels[index], x, y, margin))
        .or_else(|| {
            // Then the axis lines: a strip inside the plot area (#385).
            by_index
                .iter()
                .find_map(|&index| axis_line_at(index, &plot.panels[index], x, y, line_tolerance))
        })
        .or_else(|| {
            by_index.iter().find_map(|&index| {
                let panel = &plot.panels[index];
                let left = panel.pixel_origin.0 as f64;
                let top = panel.pixel_origin.1 as f64;
                let inside = (left..=left + panel.pixel_size.0 as f64).contains(&x)
                    && (top..=top + panel.pixel_size.1 as f64).contains(&y);
                inside.then_some(PlotComponent::PlotArea { panel: index })
            })
        })
}

/// The legend of layer `panel` (position in `DrawnPlot::panels`) under
/// `(x, y)`: a row of it, else its frame.
fn legend_at(panel: usize, drawn: &DrawnPanel, x: f64, y: f64) -> Option<PlotComponent> {
    let on_legend = drawn
        .texts
        .iter()
        .any(|text| matches!(text.target, TextTarget::Legend { .. }) && text.contains(x, y));
    if !on_legend {
        return None;
    }
    let row = drawn.legend_rows.iter().find(|row| {
        (y - row.center_y).abs() <= row.height / 2.0 && (x - row.center_x).abs() <= row.width / 2.0
    });
    Some(match row {
        Some(row) => PlotComponent::LegendEntry {
            panel,
            curve: row.curve,
        },
        None => PlotComponent::Text(TextTarget::Legend { panel: drawn.index }),
    })
}

/// Whether a cell with a rank above `rank` covers `(x, y)` (figure pixels,
/// outer rectangle of the cell): what is drawn there by a cell of `rank` is
/// hidden by a layer in front of it (#398). Always `false` on the regular
/// grid, where every cell has the same rank.
pub fn hidden_by_front(plot: &DrawnPlot, rank: usize, x: f64, y: f64) -> bool {
    plot.panels.iter().any(|front| {
        front.cell_rank > rank
            && x >= front.cell_origin.0 as f64
            && x < front.cell_origin.0 as f64 + front.cell_size.0 as f64
            && y >= front.cell_origin.1 as f64
            && y < front.cell_origin.1 as f64 + front.cell_size.1 as f64
    })
}

/// Positions in `plot.panels` of the layers that can be hit at `(x, y)`, front
/// cell first (#398). Layers of one cell stay together: with `top_first`, the
/// last layer first (the one drawn on top of its cell); without, spec order
/// (the base first, which owns the plot area and the axes shared with its
/// overlays). A layer whose cell lies under the outer rectangle of a cell with
/// a higher rank at `(x, y)` is left out: that cell hides it.
fn front_to_back(plot: &DrawnPlot, x: f64, y: f64, top_first: bool) -> Vec<usize> {
    let hides = |rank: usize| hidden_by_front(plot, rank, x, y);
    let mut order: Vec<usize> = (0..plot.panels.len())
        .filter(|&position| !hides(plot.panels[position].cell_rank))
        .collect();
    order.sort_by_key(|&position| {
        let rank = std::cmp::Reverse(plot.panels[position].cell_rank);
        let within = if top_first {
            std::cmp::Reverse(position)
        } else {
            std::cmp::Reverse(usize::MAX - position)
        };
        (rank, within)
    });
    order
}

/// The rectangles, in figure coordinates `[left, top, right, bottom]`, of the
/// tick numbers each axis of `panel` writes (#756), end numbers in full, with
/// the side as [`PlotComponent::TickLabels`] reports it.
pub fn tick_label_boxes(panel: &DrawnPanel) -> Vec<(AxisSide, [f64; 4])> {
    let left = panel.pixel_origin.0 as f64;
    let top = panel.pixel_origin.1 as f64;
    let right = left + panel.pixel_size.0 as f64;
    let bottom = top + panel.pixel_size.1 as f64;
    let areas = &panel.axis_areas;
    let (top_side, right_side) = overlay_sides(panel);
    [
        (AxisSide::Bottom, areas.bottom),
        (top_side, areas.top),
        (AxisSide::Left, areas.left),
        (right_side, areas.right),
    ]
    .into_iter()
    .enumerate()
    .filter(|(_, (_, area))| area.labels_from > 0 && area.reach > area.labels_from)
    .map(|(place, (side, area))| {
        let near = f64::from(area.offset + area.labels_from);
        let far = f64::from(area.offset + area.reach);
        let (before, after) = (f64::from(area.overhang.0), f64::from(area.overhang.1));
        let rectangle = match place {
            0 => [left - before, bottom + near, right + after, bottom + far],
            1 => [left - before, top - far, right + after, top - near],
            2 => [left - far, top - before, left - near, bottom + after],
            _ => [right + near, top - before, right + far, bottom + after],
        };
        (side, rectangle)
    })
    .collect()
}

/// The sides the axes drawn above and right of `panel` stand for: its own, or
/// for an overlaid layer its X and Y axes.
fn overlay_sides(panel: &DrawnPanel) -> (AxisSide, AxisSide) {
    if panel.overlay.is_some() {
        (AxisSide::Bottom, AxisSide::Left)
    } else {
        (AxisSide::Top, AxisSide::Right)
    }
}

/// The axis of a panel whose tick area contains `(x, y)`. The reported side
/// is that of the axis **in the spec**: an overlaid layer shows its X axis
/// at the top and its Y axis on the right, but they are still `Bottom` and
/// `Left`.
fn axis_component_at(
    index: usize,
    panel: &DrawnPanel,
    x: f64,
    y: f64,
    margin: f64,
) -> Option<PlotComponent> {
    let left = panel.pixel_origin.0 as f64;
    let top = panel.pixel_origin.1 as f64;
    let right = left + panel.pixel_size.0 as f64;
    let bottom = top + panel.pixel_size.1 as f64;
    let areas = &panel.axis_areas;
    let (top_side, right_side) = overlay_sides(panel);
    // Distance to the edge of the plot area, outward, in each candidate
    // area.
    let candidates = [
        (AxisSide::Bottom, x, left, right, y - bottom, areas.bottom),
        (top_side, x, left, right, top - y, areas.top),
        (AxisSide::Left, y, top, bottom, left - x, areas.left),
        (right_side, y, top, bottom, x - right, areas.right),
    ];
    candidates
        .into_iter()
        .find_map(|(side, along, start, end, depth, area)| {
            let offset = area.offset as f64;
            let reach = (f64::from(area.reach) + margin).min(f64::from(area.size));
            let numbers = area.labels_from > 0 && depth > offset + f64::from(area.labels_from);
            // Among the numbers, the end ones stick out of the plot area.
            let (before, after) = if numbers { area.overhang } else { (0, 0) };
            let aligned = (start - f64::from(before)..=end + f64::from(after)).contains(&along);
            let component = if numbers {
                PlotComponent::TickLabels { panel: index, side }
            } else {
                PlotComponent::Axis { panel: index, side }
            };
            (aligned && depth > offset && depth <= offset + reach).then_some(component)
        })
}

/// The axis whose **line** (edge of the plot area) is within `tolerance`
/// figure pixels inward of `(x, y)` (#385). No strip for an edge without an
/// axis area (`size == 0`) nor for a stacked band (`offset > 0`, #168). In a
/// corner the nearest edge wins, a tie going to the first candidate.
fn axis_line_at(
    index: usize,
    panel: &DrawnPanel,
    x: f64,
    y: f64,
    tolerance: f64,
) -> Option<PlotComponent> {
    let left = panel.pixel_origin.0 as f64;
    let top = panel.pixel_origin.1 as f64;
    let width = panel.pixel_size.0 as f64;
    let height = panel.pixel_size.1 as f64;
    let (right, bottom) = (left + width, top + height);
    let within_x = (left..=right).contains(&x);
    let within_y = (top..=bottom).contains(&y);
    let areas = &panel.axis_areas;
    let (top_side, right_side) = if panel.overlay.is_some() {
        (AxisSide::Bottom, AxisSide::Left)
    } else {
        (AxisSide::Top, AxisSide::Right)
    };
    let horizontal = tolerance.min(height * AXIS_LINE_MAX_FRACTION);
    let vertical = tolerance.min(width * AXIS_LINE_MAX_FRACTION);
    // Distance to the edge, inward, and the strip width of that edge.
    let candidates = [
        (
            AxisSide::Bottom,
            within_x,
            bottom - y,
            horizontal,
            areas.bottom,
        ),
        (top_side, within_x, y - top, horizontal, areas.top),
        (AxisSide::Left, within_y, x - left, vertical, areas.left),
        (right_side, within_y, right - x, vertical, areas.right),
    ];
    candidates
        .into_iter()
        .filter(|(_, aligned, inward, strip, area)| {
            *aligned && area.size > 0 && area.offset == 0 && (0.0..=*strip).contains(inward)
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(side, ..)| PlotComponent::Axis { panel: index, side })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{AxisArea, AxisAreas};
    use stokesforge_plot::AxisScale;

    /// A 480×360 figure: 40 px title, plot area from (80, 60) to
    /// (440, 280), 52 px bottom area, 64 px left area, no secondary
    /// axis.
    fn figure() -> DrawnPlot {
        let area = |size| AxisArea {
            size,
            reach: 28,
            labels_from: 0,
            overhang: (0, 0),
            offset: 0,
        };
        DrawnPlot {
            panels: vec![DrawnPanel {
                has_data: Default::default(),
                index: 0,
                overlay: None,
                row: 0,
                column: 0,
                x_range: (0.0, 1.0),
                y_range: (0.0, 1.0),
                pixel_origin: (80, 60),
                pixel_size: (360, 220),
                cell_rank: 0,
                cell_origin: (0, 40),
                cell_size: (480, 320),
                x_scale: AxisScale::Linear.into(),
                y_scale: AxisScale::Linear.into(),
                drawn_series: 0,
                broken_series: 0,
                unknown_series: 0,
                legend_entries: 0,
                decimated_points: 0,
                hidden_points: crate::HiddenPoints::default(),
                axis_areas: AxisAreas {
                    bottom: area(52),
                    left: area(64),
                    right: AxisArea::default(),
                    top: AxisArea::default(),
                },
                annotations: Vec::new(),
                shapes: Vec::new(),
                legend_above_objects: false,
                figure_legend: false,
                series_geometry: Vec::new(),
                texts: Vec::new(),
                legend_rows: Vec::new(),
            }],
            omitted_panels: 0,
            drawn_series: 0,
            broken_series: 0,
            unknown_series: 0,
            decimated_points: 0,
            hidden_points: 0,
            title_height: 40,
            title: None,
        }
    }

    #[test]
    fn each_zone_picks_its_component() {
        let plot = figure();
        let panel = 0;
        assert_eq!(component_at(&plot, 240.0, 20.0), Some(PlotComponent::Title));
        assert_eq!(
            component_at(&plot, 240.0, 150.0),
            Some(PlotComponent::PlotArea { panel })
        );
        // Just below the plot area: the ticks of the bottom axis.
        assert_eq!(
            component_at(&plot, 240.0, 290.0),
            Some(PlotComponent::Axis {
                panel,
                side: AxisSide::Bottom
            })
        );
        // Past its numbers (28 px) and the margin (4 px): the background.
        assert_eq!(component_at(&plot, 240.0, 312.0), axis(0, AxisSide::Bottom));
        assert_eq!(component_at(&plot, 240.0, 313.0), None);
        assert_eq!(component_at(&plot, 240.0, 328.0), None);
        assert_eq!(
            component_at(&plot, 70.0, 150.0),
            Some(PlotComponent::Axis {
                panel,
                side: AxisSide::Left
            })
        );
        assert_eq!(component_at(&plot, 48.0, 150.0), axis(0, AxisSide::Left));
        assert_eq!(component_at(&plot, 47.0, 150.0), None);
        // Margin on the right, no secondary axis: nothing.
        assert_eq!(component_at(&plot, 460.0, 150.0), None);
        // Bottom-left corner, outside both areas: nothing.
        assert_eq!(component_at(&plot, 40.0, 320.0), None);
    }

    /// #168: the axis of an overlaid layer stacked in a second band is only
    /// reached in that band, not in that of the older layer.
    #[test]
    fn an_offset_band_picks_only_its_layer() {
        let mut plot = figure();
        let mut second = plot.panels[0].clone();
        second.index = 1;
        second.overlay = Some(stokesforge_plot::OverlaySpec::SECOND_AXES);
        plot.panels[0].axis_areas.top = AxisArea {
            size: 8,
            reach: 8,
            labels_from: 0,
            overhang: (0, 0),
            offset: 0,
        };
        second.axis_areas.top = AxisArea {
            size: 8,
            reach: 8,
            labels_from: 0,
            overhang: (0, 0),
            offset: 8,
        };
        plot.panels.push(second);
        // The plot area starts at y = 60: 0-8 px above for the
        // first layer, 8-16 px for the second.
        let axis = |panel, side| Some(PlotComponent::Axis { panel, side });
        // The ordinary layer reports its top mirror as `Top` (#396); the
        // overlaid one reports the field it draws there, `Bottom`.
        assert_eq!(component_at(&plot, 240.0, 56.0), axis(0, AxisSide::Top));
        assert_eq!(component_at(&plot, 240.0, 48.0), axis(1, AxisSide::Bottom));
    }

    /// Issue #35: a rotated text is picked on its **rotated** rectangle,
    /// not on its bounding box, and goes in front of the plot area and of the
    /// axis title that it covers.
    #[test]
    fn a_rotated_text_is_picked_on_its_rotated_rectangle() {
        use crate::pipeline::DrawnAnnotation;
        let mut plot = figure();
        // 100 × 20 px, rotated by a quarter turn: vertical, centered at
        // (240, 150).
        plot.panels[0].annotations.push(DrawnAnnotation {
            index: 3,
            center: (240.0, 150.0),
            size: (100, 20),
            rotation: 90.0,
        });
        let annotation = Some(PlotComponent::Annotation { panel: 0, index: 3 });
        assert_eq!(
            component_at(&plot, 240.0, 105.0),
            annotation,
            "top of the text"
        );
        assert_eq!(component_at(&plot, 245.0, 190.0), annotation);
        // Inside the box of the **upright** text, but outside the rotated text.
        assert_eq!(
            component_at(&plot, 280.0, 150.0),
            Some(PlotComponent::PlotArea { panel: 0 })
        );
        // At 45°, a corner of the bounding box is not the text.
        plot.panels[0].annotations[0].rotation = 45.0;
        assert_eq!(component_at(&plot, 240.0, 150.0), annotation, "center");
        assert_ne!(
            component_at(&plot, 280.0, 185.0),
            annotation,
            "empty corner"
        );
        assert_eq!(
            component_at(&plot, 270.0, 120.0),
            annotation,
            "along the text"
        );
    }

    /// #499 step C: a colour bar below the frame, outside the plot area, is
    /// picked on its box; next to it nothing is. Witness: dropping the generic
    /// text search gives the background there.
    #[test]
    fn a_colour_bar_outside_the_frame_is_picked_on_its_box() {
        use crate::pipeline::DrawnText;
        let mut plot = figure();
        let bar = TextTarget::ColorBar { panel: 0 };
        // The frame ends at y = 280; the bar sits under it.
        plot.panels[0].texts = vec![DrawnText {
            target: bar,
            center: (260.0, 335.0),
            size: (360, 60),
            rotation: 0.0,
            anchored: false,
        }];
        assert_eq!(
            component_at(&plot, 260.0, 335.0),
            Some(PlotComponent::Text(bar))
        );
        assert_ne!(
            component_at(&plot, 260.0, 400.0),
            Some(PlotComponent::Text(bar))
        );
        assert_ne!(
            component_at(&plot, 50.0, 335.0),
            Some(PlotComponent::Text(bar))
        );
    }

    /// #507: in a legend with two columns a click picks the entry of the cell
    /// under it, not the first row at that height. Witness: a pick that ignores
    /// x returns series 0 on the right column.
    #[test]
    fn the_second_legend_column_picks_its_own_series() {
        use crate::pipeline::{DrawnLegendRow, DrawnText};
        let mut plot = figure();
        plot.panels[0].texts = vec![DrawnText {
            target: TextTarget::Legend { panel: 0 },
            center: (380.0, 100.0),
            size: (200, 60),
            rotation: 0.0,
            anchored: false,
        }];
        let cell = |series, center_x, center_y| DrawnLegendRow {
            also: Vec::new(),
            curve: SeriesRef::new(0, series),
            center_x,
            width: 100.0,
            center_y,
            height: 20.0,
        };
        plot.panels[0].legend_rows = vec![
            cell(0, 330.0, 90.0),
            cell(1, 330.0, 110.0),
            cell(2, 430.0, 90.0),
        ];
        let at = |x, y| component_at(&plot, x, y);
        assert_eq!(
            at(330.0, 90.0),
            Some(PlotComponent::LegendEntry {
                panel: 0,
                curve: SeriesRef::new(0, 0)
            })
        );
        assert_eq!(
            at(430.0, 90.0),
            Some(PlotComponent::LegendEntry {
                panel: 0,
                curve: SeriesRef::new(0, 2)
            })
        );
        assert_eq!(
            at(430.0, 112.0),
            Some(PlotComponent::Text(TextTarget::Legend { panel: 0 })),
            "the empty cell under the second column is the frame"
        );
    }

    /// Issue #53: a title, a rotated axis title or a legend are picked
    /// on their (rotated) rectangle, before the plot area that they cover,
    /// and a legend row before the whole frame.
    #[test]
    fn a_title_or_a_legend_is_picked_before_the_plot_area() {
        use crate::pipeline::{DrawnLegendRow, DrawnText};
        use stokesforge_plot::AxisSide as Side;
        let mut plot = figure();
        let left = TextTarget::AxisTitle {
            panel: 0,
            side: Side::Left,
        };
        plot.panels[0].texts = vec![
            // Vertical axis title, moved right into the plot area.
            DrawnText {
                target: left,
                center: (200.0, 150.0),
                size: (120, 20),
                rotation: 90.0,
                anchored: true,
            },
            DrawnText {
                target: TextTarget::Legend { panel: 0 },
                center: (380.0, 100.0),
                size: (100, 60),
                rotation: 0.0,
                anchored: false,
            },
        ];
        plot.panels[0].legend_rows = vec![
            DrawnLegendRow {
                also: Vec::new(),
                curve: SeriesRef::new(0, 0),
                center_x: 380.0,
                width: 100.0,
                center_y: 85.0,
                height: 20.0,
            },
            // The line of a curve of an axis layer (#771): its own layer,
            // in the legend of layer 0.
            DrawnLegendRow {
                also: Vec::new(),
                curve: SeriesRef::new(1, 3),
                center_x: 380.0,
                width: 100.0,
                center_y: 110.0,
                height: 20.0,
            },
        ];
        assert_eq!(
            component_at(&plot, 200.0, 100.0),
            Some(PlotComponent::Text(left)),
            "top of the vertical title"
        );
        assert_eq!(
            component_at(&plot, 230.0, 150.0),
            Some(PlotComponent::PlotArea { panel: 0 }),
            "next to the rotated title: the plot area"
        );
        assert_eq!(
            component_at(&plot, 380.0, 112.0),
            Some(PlotComponent::LegendEntry {
                panel: 0,
                curve: SeriesRef::new(1, 3)
            })
        );
        assert_eq!(
            component_at(&plot, 380.0, 72.0),
            Some(PlotComponent::Text(TextTarget::Legend { panel: 0 })),
            "the frame, outside the rows"
        );
        plot.title = Some(DrawnText {
            target: TextTarget::Title,
            center: (240.0, 20.0),
            size: (100, 24),
            rotation: 0.0,
            anchored: false,
        });
        assert_eq!(
            component_at(&plot, 240.0, 20.0),
            Some(PlotComponent::Text(TextTarget::Title))
        );
        assert_eq!(
            component_at(&plot, 40.0, 20.0),
            Some(PlotComponent::Title),
            "the title band, outside the text, keeps its properties"
        );
    }

    #[test]
    fn without_a_title_the_top_of_the_figure_is_not_the_title() {
        let mut plot = figure();
        plot.title_height = 0;
        assert_eq!(component_at(&plot, 240.0, 20.0), None);
    }

    fn axis(panel: usize, side: AxisSide) -> Option<PlotComponent> {
        Some(PlotComponent::Axis { panel, side })
    }

    /// #385: the line of an axis (edge of the plot area) picks the axis,
    /// within a strip inward from the edge.
    #[test]
    fn the_axis_line_is_a_strip_inward_from_the_edge() {
        let plot = figure();
        let area = Some(PlotComponent::PlotArea { panel: 0 });
        assert_eq!(
            component_at(&plot, 240.0, 280.0),
            axis(0, AxisSide::Bottom),
            "the edge pixel"
        );
        assert_eq!(component_at(&plot, 82.0, 150.0), axis(0, AxisSide::Left));
        assert_eq!(component_at(&plot, 80.0, 150.0), axis(0, AxisSide::Left));
        assert_eq!(component_at(&plot, 240.0, 278.0), axis(0, AxisSide::Bottom));
        assert_eq!(component_at(&plot, 240.0, 277.5), area, "beyond the strip");
        assert_eq!(component_at(&plot, 240.0, 276.0), area);
        assert_eq!(component_at(&plot, 83.0, 150.0), area);
    }

    /// #385: no strip for an edge without an axis area, nor for a hidden axis.
    #[test]
    fn no_strip_without_an_axis_area() {
        let mut plot = figure();
        let area = Some(PlotComponent::PlotArea { panel: 0 });
        // No top / right axis in the fixture.
        assert_eq!(component_at(&plot, 240.0, 62.0), area);
        assert_eq!(component_at(&plot, 438.0, 150.0), area);
        // Hidden bottom axis: its area has no size.
        plot.panels[0].axis_areas.bottom = AxisArea::default();
        assert_eq!(component_at(&plot, 240.0, 279.0), area);
    }

    /// #385: in a corner, the nearest edge wins.
    #[test]
    fn the_nearest_edge_wins_in_a_corner() {
        let plot = figure();
        assert_eq!(component_at(&plot, 81.0, 278.0), axis(0, AxisSide::Left));
        assert_eq!(component_at(&plot, 82.0, 279.0), axis(0, AxisSide::Bottom));
        // Equidistant: the first candidate (bottom).
        assert_eq!(component_at(&plot, 82.0, 278.0), axis(0, AxisSide::Bottom));
        // Corner outside the plot area: nothing.
        assert_eq!(component_at(&plot, 79.0, 281.0), None);
    }

    /// #385: the overlaid layer keeps its spec sides on its own edges.
    #[test]
    fn an_overlay_strip_maps_to_its_spec_sides() {
        let mut plot = figure();
        let mut second = plot.panels[0].clone();
        second.index = 1;
        second.overlay = Some(stokesforge_plot::OverlaySpec::SECOND_AXES);
        let shown = AxisArea {
            size: 30,
            reach: 30,
            labels_from: 0,
            overhang: (0, 0),
            offset: 0,
        };
        second.axis_areas = AxisAreas {
            bottom: AxisArea::default(),
            left: AxisArea::default(),
            top: shown,
            right: shown,
        };
        plot.panels.push(second);
        assert_eq!(component_at(&plot, 240.0, 62.0), axis(1, AxisSide::Bottom));
        assert_eq!(component_at(&plot, 438.0, 150.0), axis(1, AxisSide::Left));
        // The first layer keeps its own edges.
        assert_eq!(component_at(&plot, 240.0, 278.0), axis(0, AxisSide::Bottom));
    }

    /// #385 / #168: a stacked band (offset > 0) has no strip, and the strip
    /// of the nearest layer never goes to the stacked one.
    #[test]
    fn a_stacked_band_has_no_strip() {
        let mut plot = figure();
        let mut second = plot.panels[0].clone();
        second.index = 1;
        second.overlay = Some(stokesforge_plot::OverlaySpec::SECOND_AXES);
        plot.panels[0].axis_areas.top = AxisArea {
            size: 8,
            reach: 8,
            labels_from: 0,
            overhang: (0, 0),
            offset: 0,
        };
        second.axis_areas.top = AxisArea {
            size: 8,
            reach: 8,
            labels_from: 0,
            overhang: (0, 0),
            offset: 8,
        };
        second.axis_areas.bottom = AxisArea::default();
        second.axis_areas.left = AxisArea::default();
        plot.panels.push(second);
        assert_eq!(component_at(&plot, 240.0, 62.0), axis(0, AxisSide::Top));
        // Only the stacked layer has a top axis: no strip at all.
        plot.panels[0].axis_areas.top = AxisArea::default();
        assert_eq!(
            component_at(&plot, 240.0, 62.0),
            Some(PlotComponent::PlotArea { panel: 0 })
        );
    }

    /// #385: the strip never eats a tiny plot, and a degenerate one does not
    /// panic (invariant 10).
    #[test]
    fn a_tiny_plot_keeps_an_interior() {
        let mut plot = figure();
        plot.panels[0].pixel_size = (4, 4);
        plot.panels[0].axis_areas.top = AxisArea {
            size: 10,
            reach: 10,
            labels_from: 0,
            overhang: (0, 0),
            offset: 0,
        };
        // Clamped to 1 px: the centre (2 px from every edge) stays interior.
        assert_eq!(
            component_at(&plot, 82.0, 62.0),
            Some(PlotComponent::PlotArea { panel: 0 })
        );
        assert_eq!(component_at(&plot, 82.0, 63.0), axis(0, AxisSide::Bottom));
        plot.panels[0].pixel_size = (0, 0);
        let _ = component_at(&plot, 80.0, 60.0);
        let _ = component_at_scaled(&plot, 80.0, 60.0, f64::NAN);
    }

    /// #385, #746: the caller gives the size of a screen point: a figure shown
    /// at 2x gets half the figure pixels, on both sides of the axis.
    #[test]
    fn the_tolerances_keep_their_size_on_screen() {
        let plot = figure();
        let area = Some(PlotComponent::PlotArea { panel: 0 });
        let bottom = axis(0, AxisSide::Bottom);
        let at = |y, point| component_at_scaled(&plot, 240.0, y, point);
        assert_eq!(at(278.0, 1.0), bottom);
        assert_eq!(at(278.0, 0.5), area);
        assert_eq!(at(279.0, 0.5), bottom);
        assert_eq!(at(276.0, 2.0), bottom);
        assert_eq!(at(280.0, 0.0), bottom, "edge pixel");
        assert_eq!(at(279.0, 0.0), area);
        // Outward: the numbers end 28 px below the frame, at 308.
        assert_eq!(at(312.0, 1.0), bottom);
        assert_eq!(at(312.0, 0.5), None);
        assert_eq!(at(316.0, 2.0), bottom);
        assert_eq!(at(308.0, 0.0), bottom);
    }

    /// A cell hides what a lower-ranked cell draws under its outer rectangle,
    /// and nothing else (#398). Witness: `>=` on the rank hides the front cell
    /// from itself; dropping the rank test hides the grid.
    #[test]
    fn a_front_cell_hides_only_the_lower_ranks_under_its_rectangle() {
        let mut plot = figure();
        let mut front = plot.panels[0].clone();
        front.cell_rank = 1;
        front.cell_origin = (100, 100);
        front.cell_size = (50, 50);
        plot.panels.push(front);
        assert!(hidden_by_front(&plot, 0, 120.0, 120.0), "under the front");
        assert!(!hidden_by_front(&plot, 0, 20.0, 120.0), "outside it");
        assert!(!hidden_by_front(&plot, 1, 120.0, 120.0), "the front itself");
        plot.panels[1].cell_rank = 0;
        assert!(!hidden_by_front(&plot, 0, 120.0, 120.0), "same rank: grid");
    }
}
