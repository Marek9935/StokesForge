//! Right axis layers: conversion at load (#769).
//!
//! An older graph drew a second Y scale inside an ordinary layer
//! ([`SeriesAxisRecord::Right`]). It is read as a right axis layer just after
//! that layer. The conversion is done on the records, before the model, so that
//! nothing after loading sees a right side. The `axis` fields stay in the
//! schema: version 1.2 still opens what is saved.
//!
//! Nothing in a file names a layer by its rank (anchors belong to their layer,
//! role layers are numbered apart), so inserting a layer remaps nothing.

use std::collections::BTreeSet;

use stokesforge_plot::{forward, inverse, AxisSpec, OverlaySpec, PanelSpec};

use crate::convert::{color_source_of_an_old_curve, panel_spec_to_record};
use crate::schema::{
    ColorBarRecord, PanelSpecRecord, PlotSpecRecord, SeriesAxisRecord, TextAnchorRecord,
};

/// The graph of `record` with every right side inside an ordinary layer turned
/// into a right axis layer, and every other right side read as left, where it
/// was drawn.
pub(crate) fn to_right_axis_layers(mut record: PlotSpecRecord) -> PlotSpecRecord {
    left_anchor(&mut record.title_anchor);
    for mut panel in std::mem::take(&mut record.panels) {
        let splits = panel.overlay.is_none()
            && panel
                .series
                .iter()
                .any(|series| series.axis == SeriesAxisRecord::Right);
        let mut layer = splits.then(|| split(&mut panel));
        for panel in std::iter::once(&mut panel).chain(layer.as_mut()) {
            all_left(panel);
        }
        record.panels.push(panel);
        record.panels.extend(layer);
    }
    record
}

/// A theme's graph: never split (a theme counts its layers), every side left.
pub(crate) fn all_sides_left(mut record: PlotSpecRecord) -> PlotSpecRecord {
    left_anchor(&mut record.title_anchor);
    record.panels.iter_mut().for_each(all_left);
    record
}

/// Takes out of `base` what its right scale held and returns the right axis
/// layer that holds it.
fn split(base: &mut PanelSpecRecord) -> PanelSpecRecord {
    // The source of the colour of a curve older than #635 is read from its
    // rank in its layer: settle it before the ranks change.
    for (rank, series) in base.series.iter_mut().enumerate() {
        series
            .color_source
            .get_or_insert_with(|| color_source_of_an_old_curve(&series.line.color, rank).code());
    }
    let mut layer = panel_spec_to_record(&PanelSpec::overlay_on(
        &PanelSpec::default(),
        OverlaySpec::new(false, true),
    ));
    (layer.row, layer.column) = (base.row, base.column);
    // The hidden legend of the layer still says what its curves are named.
    layer.legend.text_from.clone_from(&base.legend.text_from);
    layer
        .legend
        .text_template
        .clone_from(&base.legend.text_template);
    layer.legend.text_row_column = base.legend.text_row_column;

    layer.left = std::mem::replace(&mut base.right, (&AxisSpec::default()).into());
    layer.left.mirror = false;
    layer.left.grid = false;
    // A title of the right axis dragged by hand was stored against the left
    // scale: keep its height, or give up its place.
    if let Some(anchor) = layer.left.title_anchor {
        if anchor.axis == SeriesAxisRecord::Left {
            layer.left.title_anchor = same_height(
                anchor,
                &AxisSpec::from(base.left.clone()),
                &AxisSpec::from(layer.left.clone()),
            );
        }
    }

    (layer.series, base.series) = std::mem::take(&mut base.series)
        .into_iter()
        .partition(|series| series.axis == SeriesAxisRecord::Right);
    (layer.shapes, base.shapes) = std::mem::take(&mut base.shapes)
        .into_iter()
        .partition(|shape| shape.axis == SeriesAxisRecord::Right);
    (layer.annotations, base.annotations) = std::mem::take(&mut base.annotations)
        .into_iter()
        .partition(|text| text.axis == SeriesAxisRecord::Right);
    split_groups(base, &mut layer);
    layer
}

/// `anchor`, placed against `from`, at the same height against `to`; `None`
/// when an axis has no written range or the point has no value on it.
fn same_height(
    anchor: TextAnchorRecord,
    from: &AxisSpec,
    to: &AxisSpec,
) -> Option<TextAnchorRecord> {
    let (bottom, top) = ends(from)?;
    let fraction = (forward(from.transform(), anchor.y)? - bottom) / (top - bottom);
    let (bottom, top) = ends(to)?;
    let y = inverse(to.transform(), bottom + fraction * (top - bottom));
    forward(to.transform(), y).map(|_| TextAnchorRecord { y, ..anchor })
}

/// The bottom and top of an axis with a written range, in its transformed
/// space, as drawn (`Inverted`, or From above To, turns it over once).
fn ends(axis: &AxisSpec) -> Option<(f64, f64)> {
    if !axis.has_explicit_range() {
        return None;
    }
    let (min, max) = (axis.range_min?, axis.range_max?);
    let transform = axis.transform();
    if !transform.accepts_range((min, max)) {
        return None;
    }
    let low = forward(transform, min.min(max))?;
    let high = forward(transform, min.max(max))?;
    let reversed = axis.inverted || min > max;
    (low != high).then_some(if reversed { (high, low) } else { (low, high) })
}

/// Gives `layer` the name, gradient and colour bar segment of every group that
/// now has curves there; `base` keeps those of the groups that still have some.
fn split_groups(base: &mut PanelSpecRecord, layer: &mut PanelSpecRecord) {
    let groups = |panel: &PanelSpecRecord| -> BTreeSet<u32> {
        panel.series.iter().filter_map(|s| s.group).collect()
    };
    let (moved, kept) = (groups(layer), groups(base));
    let gone = |group: u32| moved.contains(&group) && !kept.contains(&group);

    layer.group_names = base.group_names.clone();
    layer.group_names.retain(|e| moved.contains(&e.group));
    base.group_names.retain(|e| !gone(e.group));
    layer.group_gradients = base.group_gradients.clone();
    layer.group_gradients.retain(|e| moved.contains(&e.group));
    base.group_gradients.retain(|e| !gone(e.group));

    let Some(bar) = &mut base.color_bar else {
        return;
    };
    let mut segments = bar.segments.clone();
    segments.retain(|s| moved.contains(&s.group));
    if segments.is_empty() {
        return;
    }
    let mut copy = ColorBarRecord {
        segments,
        ..bar.clone()
    };
    bar.segments.retain(|s| !gone(s.group));
    if bar.segments.is_empty() {
        base.color_bar = None;
    } else {
        // Two bars at one dragged place would be drawn one on the other.
        copy.anchor = None;
    }
    layer.color_bar = Some(copy);
}

fn left_anchor(anchor: &mut Option<TextAnchorRecord>) {
    if let Some(anchor) = anchor {
        anchor.axis = SeriesAxisRecord::Left;
    }
}

/// Every side of `panel` left: series, shapes, free texts and moved texts.
fn all_left(panel: &mut PanelSpecRecord) {
    for series in &mut panel.series {
        series.axis = SeriesAxisRecord::Left;
    }
    for shape in &mut panel.shapes {
        shape.axis = SeriesAxisRecord::Left;
    }
    for text in &mut panel.annotations {
        text.axis = SeriesAxisRecord::Left;
    }
    left_anchor(&mut panel.title_anchor);
    for axis in [
        &mut panel.bottom,
        &mut panel.left,
        &mut panel.right,
        &mut panel.top,
    ] {
        left_anchor(&mut axis.title_anchor);
    }
    left_anchor(&mut panel.legend.anchor);
    if let Some(bar) = &mut panel.color_bar {
        left_anchor(&mut bar.anchor);
    }
}

#[cfg(test)]
mod tests {
    use stokesforge_core::compose::{frame_closed, MAX_OVERLAYS};
    use stokesforge_core::NodeId;
    use stokesforge_plot::{
        AxisScale, ColorBarSegment, ColorBarSpec, LegendTextFrom, LineStyle, PanelSpec, Panels,
        PlotSpec, ReferenceLine, SeriesSpec, ShapeKind, ShapeSpec, TextAnchor,
    };

    use super::*;
    use crate::convert::{plot_spec_to_record, record_to_plot_spec};

    fn curve(name: &str) -> SeriesSpec {
        let mut series = SeriesSpec::from_palette(NodeId::from_raw(10), 0);
        series.name = name.to_owned();
        series
    }

    fn graph(panels: Vec<PanelSpec>) -> PlotSpec {
        PlotSpec::empty("T").with_panels(Panels::new(panels))
    }

    fn base(names: &[&str]) -> PanelSpec {
        let mut panel = PanelSpec::at(0, 0);
        panel.series = names.iter().map(|name| curve(name)).collect();
        panel
    }

    /// The record of `spec` as an older version wrote it, the curves named in
    /// `names` on the right scale of their layer.
    fn old(spec: &PlotSpec, names: &[&str]) -> PlotSpecRecord {
        let mut record = plot_spec_to_record(spec);
        for series in record.panels.iter_mut().flat_map(|p| &mut p.series) {
            if names.contains(&series.name.as_str()) {
                series.axis = SeriesAxisRecord::Right;
            }
        }
        record
    }

    fn read(record: PlotSpecRecord) -> PlotSpec {
        record_to_plot_spec(to_right_axis_layers(record)).expect("reads")
    }

    fn names(panel: &PanelSpec) -> Vec<&str> {
        panel.series.iter().map(|s| s.name.as_str()).collect()
    }

    fn no_right_left(spec: &PlotSpec) {
        let written = format!("{:?}", plot_spec_to_record(spec));
        assert!(!written.contains("axis: Right"), "{written}");
    }

    #[test]
    fn right_curves_move_to_a_layer_with_their_data_and_their_axis() {
        let mut panel = base(&["a", "b", "c", "d"]);
        let b = &mut panel.series[1];
        (b.y, b.x) = (NodeId::from_raw(2), Some(NodeId::from_raw(3)));
        b.y_error = Some(NodeId::from_raw(4));
        b.x_error = Some(NodeId::from_raw(5));
        b.line.style = LineStyle::Dot;
        b.visible = false;
        panel.right.label = "Absorbance".into();
        panel.right.scale = AxisScale::Log;
        panel.right.auto_range = false;
        (panel.right.range_min, panel.right.range_max) = (Some(0.5), Some(50.0));
        panel.right.inverted = true;
        panel.right.tick_color = "#ff0000".into();
        panel.right.grid = true;
        panel.right.mirror = true;
        panel.right.reference_lines = vec![ReferenceLine::new(7.0)];
        panel.right.title_anchor = Some(TextAnchor::new(1.0, 2.0));
        panel.legend.text.from = LegendTextFrom::Custom;
        panel.legend.text.template = "#ln".into();
        panel.legend.text.row_column = Some(NodeId::from_raw(8));
        let before = panel.clone();
        // Another cell and an overlay of the first one: they stay in order.
        let top = PanelSpec::overlay_on(&panel, OverlaySpec::TOP_X);
        let other = PanelSpec::at(0, 1);

        let spec = read(old(
            &graph(vec![panel, top.clone(), other.clone()]),
            &["b", "d"],
        ));

        assert_eq!(spec.panels.len(), 4);
        let (left, layer) = (&spec.panels[0], &spec.panels[1]);
        assert_eq!(spec.panels[2], top);
        assert_eq!(spec.panels[3], other);
        assert_eq!(names(left), ["a", "c"]);
        assert_eq!(names(layer), ["b", "d"]);
        assert_eq!(layer.series[0], before.series[1]);
        assert_eq!(layer.series[1], before.series[3]);
        assert_eq!(layer.overlay, Some(OverlaySpec::new(false, true)));
        let mut axis = before.right.clone();
        (axis.grid, axis.mirror) = (false, false);
        // Its moved title needs a written range on the left axis too.
        axis.title_anchor = None;
        assert_eq!(layer.left, axis);
        assert_eq!(layer.left.range_max, Some(50.0));
        assert!(!layer.bottom.visible && !layer.top.visible && !layer.right.visible);
        assert!(!layer.title_visible && !layer.legend.visible);
        assert_eq!(layer.legend.text, before.legend.text);
        assert_eq!(left.right, AxisSpec::default());
        assert_eq!(left.left, before.left);
        no_right_left(&spec);
    }

    /// The source of the colour of a curve written before #635 is read from its
    /// rank, which the split changes.
    #[test]
    fn an_old_curve_keeps_the_colour_source_of_its_old_rank() {
        let mut panel = base(&["a", "b", "c"]);
        for (rank, series) in panel.series.iter_mut().enumerate() {
            series.line.color = stokesforge_plot::palette_color(rank).to_owned();
        }
        let mut record = old(&graph(vec![panel]), &["b"]);
        for series in &mut record.panels[0].series {
            series.color_source = None;
        }
        let spec = read(record);
        let sources: Vec<_> = spec
            .panels
            .iter()
            .flat_map(|p| p.series.iter().map(|s| s.color_source))
            .collect();
        assert_eq!(sources, [stokesforge_plot::CurveColorSource::Automatic; 3]);
    }

    #[test]
    fn a_group_on_both_sides_becomes_two_with_their_bar() {
        // Group 1 is mixed, group 2 wholly right, group 3 wholly left.
        let mut panel = base(&["a", "b", "c", "d"]);
        for (series, group) in panel.series.iter_mut().zip([1, 1, 2, 3]) {
            series.group = Some(group);
        }
        for group in 1..=3 {
            panel.group_names.insert(group, format!("G{group}"));
            panel
                .group_gradients
                .insert(group, vec![format!("#00000{group}")]);
        }
        let segment = |group| ColorBarSegment {
            group,
            from: Some(0.0),
            to: Some(f64::from(group)),
            label: format!("s{group}"),
        };
        panel.color_bar = Some(ColorBarSpec {
            segments: vec![segment(1), segment(2)],
            title: "Time".into(),
            anchor: Some(TextAnchor::new(1.0, 1.0)),
            ..ColorBarSpec::default()
        });
        let bar = panel.color_bar.clone().expect("bar");

        let spec = read(old(&graph(vec![panel.clone()]), &["b", "c"]));

        let (left, layer) = (&spec.panels[0], &spec.panels[1]);
        let keys =
            |p: &PanelSpec| -> Vec<u32> { p.group_names.keys().copied().collect::<Vec<_>>() };
        assert_eq!((keys(left), keys(layer)), (vec![1, 3], vec![1, 2]));
        assert_eq!(left.group_gradients.len(), 2);
        assert_eq!(layer.group_gradients[&1], ["#000001"]);
        assert_eq!(layer.group_members(1), [0]);
        assert_eq!(layer.group_members(2), [1]);
        let segments = |p: &PanelSpec| p.color_bar.as_ref().map(|b| b.segments.clone());
        assert_eq!(segments(left), Some(vec![segment(1)]));
        assert_eq!(segments(layer), Some(vec![segment(1), segment(2)]));
        let copy = layer.color_bar.as_ref().expect("copy");
        assert_eq!((&copy.title, copy.anchor), (&bar.title, None));
        let kept = left.color_bar.as_ref().expect("kept");
        assert_eq!(kept.anchor, bar.anchor);

        // Only the group that is wholly right is on the bar: the base bar goes.
        panel.color_bar.as_mut().expect("bar").segments.remove(0);
        let spec = read(old(&graph(vec![panel]), &["b", "c"]));
        assert_eq!(spec.panels[0].color_bar, None);
        assert_eq!(segments(&spec.panels[1]), Some(vec![segment(2)]));
        let moved = spec.panels[1].color_bar.as_ref().expect("moved");
        assert_eq!(moved.anchor, bar.anchor, "the only bar keeps its place");
    }

    /// A shape, a free text and every moved text of `panel` on the right.
    fn with_right_objects(spec: &PlotSpec, curves: &[&str]) -> PlotSpecRecord {
        let mut record = old(spec, curves);
        let anchor = Some(TextAnchorRecord {
            x: 1.0,
            y: 2.0,
            axis: SeriesAxisRecord::Right,
        });
        record.title_anchor = anchor;
        let panel = &mut record.panels[0];
        panel.shapes[0].axis = SeriesAxisRecord::Right;
        panel.annotations[0].axis = SeriesAxisRecord::Right;
        panel.title_anchor = anchor;
        panel.bottom.title_anchor = anchor;
        panel.right.title_anchor = anchor;
        panel.legend.anchor = anchor;
        record
    }

    fn with_objects(mut panel: PanelSpec) -> PanelSpec {
        for x in [1.0, 2.0] {
            panel
                .shapes
                .push(ShapeSpec::new(ShapeKind::Line, x, 0.0, x, 1.0));
            panel
                .annotations
                .push(stokesforge_plot::AnnotationSpec::new(
                    format!("{x}"),
                    x,
                    0.0,
                ));
        }
        panel
    }

    #[test]
    fn right_shapes_and_texts_follow_the_right_curves() {
        let panel = with_objects(base(&["a", "b"]));
        let spec = read(with_right_objects(&graph(vec![panel.clone()]), &["b"]));
        let (left, layer) = (&spec.panels[0], &spec.panels[1]);
        assert_eq!(layer.shapes, panel.shapes[..1]);
        assert_eq!(left.shapes, panel.shapes[1..]);
        assert_eq!(layer.annotations, panel.annotations[..1]);
        assert_eq!(left.annotations, panel.annotations[1..]);
        assert_eq!(layer.left.title_anchor, Some(TextAnchor::new(1.0, 2.0)));
        assert_eq!(spec.title_anchor, Some(TextAnchor::new(1.0, 2.0)));
        no_right_left(&spec);
    }

    /// A moved title of the right axis was stored against the left scale: it
    /// keeps its height, and goes back to its place when that cannot be told.
    #[test]
    fn a_moved_right_title_keeps_its_height() {
        let axis = |scale, min, max, inverted| AxisSpec {
            scale,
            auto_range: false,
            range_min: Some(min),
            range_max: Some(max),
            inverted,
            ..AxisSpec::default()
        };
        let moved = |left: AxisSpec, mut right: AxisSpec, y: f64| {
            let mut panel = base(&["a", "b"]);
            right.title_anchor = Some(TextAnchor::new(1.0, y));
            (panel.left, panel.right) = (left, right);
            let spec = read(old(&graph(vec![panel]), &["b"]));
            spec.panels[1].left.title_anchor.map(|a| (a.x, a.y))
        };
        let linear = |min, max| axis(AxisScale::Linear, min, max, false);
        assert_eq!(
            moved(linear(0.0, 100.0), linear(0.0, 1.0), 25.0),
            Some((1.0, 0.25))
        );
        let log = axis(AxisScale::Log, 1.0, 100.0, false);
        assert_eq!(moved(linear(0.0, 10.0), log, 5.0), Some((1.0, 10.0)));
        let inverted = axis(AxisScale::Linear, 0.0, 10.0, true);
        assert_eq!(moved(inverted, linear(0.0, 100.0), 2.0), Some((1.0, 80.0)));
        let auto = AxisSpec::default();
        assert_eq!(moved(auto.clone(), linear(0.0, 1.0), 2.0), None);
        assert_eq!(moved(linear(0.0, 1.0), auto, 0.5), None);
        // 0 has no place on a log axis.
        let log = axis(AxisScale::Log, 1.0, 100.0, false);
        assert_eq!(moved(log, linear(0.0, 1.0), 0.0), None);
    }

    #[test]
    fn without_a_right_curve_the_right_objects_are_read_as_left_and_the_axis_stays() {
        let mut panel = with_objects(base(&["a"]));
        panel.right.label = "Kept".into();
        panel.right.mirror = true;
        let spec = read(with_right_objects(&graph(vec![panel.clone()]), &[]));
        assert_eq!(spec.panels.len(), 1);
        let read = &spec.panels[0];
        assert_eq!(read.shapes, panel.shapes);
        assert_eq!(read.annotations, panel.annotations);
        assert_eq!(read.right.label, "Kept");
        assert!(read.right.mirror);
        no_right_left(&spec);
    }

    #[test]
    fn an_overlay_is_never_split_and_reads_all_left() {
        let first = base(&[]);
        let mut top = with_objects(PanelSpec::overlay_on(&first, OverlaySpec::TOP_X));
        top.series = vec![curve("b")];
        let mut record = old(&graph(vec![first, top.clone()]), &["b"]);
        record.panels[1].shapes[0].axis = SeriesAxisRecord::Right;
        record.panels[1].annotations[0].axis = SeriesAxisRecord::Right;
        let spec = read(record);
        assert_eq!(spec.panels.len(), 2);
        assert_eq!(spec.panels[1], top);
        no_right_left(&spec);
    }

    #[test]
    fn a_hidden_right_axis_gives_a_hidden_axis() {
        let mut panel = base(&["a"]);
        panel.right.visible = false;
        let spec = read(old(&graph(vec![panel]), &["a"]));
        assert!(!spec.panels[1].left.visible);
        assert_eq!(names(&spec.panels[1]), ["a"]);
    }

    #[test]
    fn the_closed_frame_reads_the_same() {
        for (top, right, closed) in [
            (true, true, true),
            (true, false, true),
            (false, true, false),
        ] {
            let mut panel = base(&["a", "b"]);
            (panel.top.mirror, panel.right.mirror) = (top, right);
            let spec = read(old(&graph(vec![panel]), &["b"]));
            assert_eq!(frame_closed(&spec, 0), closed, "{top} {right}");
        }
    }

    #[test]
    fn a_cell_past_the_limit_of_layers_is_converted_all_the_same() {
        let first = base(&["a"]);
        let mut panels = vec![first.clone()];
        panels.extend((0..MAX_OVERLAYS).map(|_| PanelSpec::overlay_on(&first, OverlaySpec::TOP_X)));
        let spec = read(old(&graph(panels), &["a"]));
        assert_eq!(spec.panels.len(), MAX_OVERLAYS + 2);
        assert_eq!(names(&spec.panels[1]), ["a"]);
    }

    #[test]
    fn converting_twice_changes_nothing_and_hostile_records_do_not_panic() {
        let panel = with_objects(base(&["a", "b"]));
        let once = to_right_axis_layers(with_right_objects(&graph(vec![panel]), &["b"]));
        assert_eq!(to_right_axis_layers(once.clone()), once);

        let mut empty = plot_spec_to_record(&graph(vec![base(&["a"])]));
        empty.panels.clear();
        assert_eq!(read(empty).panels.len(), 1);

        let mut absurd = old(&graph(vec![base(&["a"])]), &["a"]);
        (absurd.panels[0].row, absurd.panels[0].column) = (u64::MAX, u64::MAX);
        assert!(record_to_plot_spec(to_right_axis_layers(absurd)).is_err());
    }
}
