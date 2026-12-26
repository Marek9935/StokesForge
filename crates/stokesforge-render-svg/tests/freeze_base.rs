//! #634: the base stored with a graph (every default the software takes from a
//! constant) and the colour-bar ends written by `freeze_auto_ranges`.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    ColorBarSegment, ColorBarSpec, GraphBase, PanelSpec, Panels, PlotSpec, SeriesSpec,
};
use stokesforge_render::{AutoMargins, FontChoice, TextMeasurer};
use stokesforge_render_svg::{freeze_auto_ranges, render_to_string};

fn spec_edited(
    project: &mut Project,
    bar: Option<ColorBarSpec>,
    x_primes: &[f64],
    edit: impl FnOnce(&mut PanelSpec),
) -> PlotSpec {
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add = |name: &str, x_prime: Option<f64>| -> NodeId {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![0.0, 1.0, 2.0]),
            ColumnMeta {
                x_prime,
                ..ColumnMeta::default()
            },
        )
        .expect("column");
        project
            .add_column(sheet, None, Some(name), column)
            .expect("column")
    };
    let x = add("X", None);
    let mut panel = PanelSpec::at(0, 0);
    for (name, x_prime) in ["A", "B"].into_iter().zip(x_primes.iter().copied()) {
        let y = add(name, Some(x_prime));
        let mut series = SeriesSpec::new_xy(x, y);
        series.group = Some(1);
        panel.series.push(series);
    }
    panel.color_bar = bar;
    panel.left.label = "Left".into();
    edit(&mut panel);
    PlotSpec::empty("Title").with_panels(Panels::new(vec![panel]))
}

fn spec_with(project: &mut Project, bar: Option<ColorBarSpec>, x_primes: &[f64]) -> PlotSpec {
    spec_edited(project, bar, x_primes, |_| {})
}

fn bar() -> ColorBarSpec {
    ColorBarSpec {
        segments: vec![ColorBarSegment::new(1)],
        ..ColorBarSpec::default()
    }
}

fn export(spec: &PlotSpec, project: &Project) -> String {
    let plot = resolve_spec(project.tree(), spec);
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(spec, &measurer, &FontChoice::default());
    render_to_string(&plot, size, &measurer).expect("export")
}

fn freeze(project: &Project, spec: &mut PlotSpec) -> bool {
    freeze_auto_ranges(
        project.tree(),
        spec,
        AutoMargins::default(),
        &TextMeasurer::default(),
        &FontChoice::default(),
    )
    .expect("freeze")
}

/// A file without a base reads as today's constants, and a base holding the
/// constants draws the very same figure (old files do not move by a pixel).
/// Witness: an absent base read as another constant (e.g. 25 for the title).
#[test]
fn a_graph_without_base_draws_like_one_holding_the_constants() {
    let mut project = Project::new("Base").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    let legacy = export(&spec, &project);
    // The embedded default family reads as no family (#740), so the ticks stay
    // on the ordinary path: ticks, sizes, metrics equal.
    spec.base = Some(GraphBase::current());
    assert_eq!(export(&spec, &project), legacy);
}

/// The stored base decides the built-in size: a constant that changed after
/// the file was written does not change the reopened file, and a base that
/// differs from the constants is what is drawn. Witness: the renderer reading
/// the constant (the two figures would be equal).
#[test]
fn the_stored_base_is_what_the_graph_is_drawn_with() {
    let mut project = Project::new("Base").expect("project");
    let mut spec = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
        panel.title = "Layer".into();
    });
    let constants = export(&spec, &project);
    // Each role reads its own field: changing one alone moves the figure.
    let roles: [(&str, GraphBase); 4] = [
        (
            "title",
            GraphBase {
                title_size: 40.0,
                ..GraphBase::current()
            },
        ),
        (
            "layer title",
            GraphBase {
                panel_title_size: 40.0,
                ..GraphBase::current()
            },
        ),
        (
            "axis title",
            GraphBase {
                axis_title_size: 30.0,
                ..GraphBase::current()
            },
        ),
        (
            "label",
            GraphBase {
                label_size: 20.0,
                ..GraphBase::current()
            },
        ),
    ];
    for (role, base) in roles {
        spec.base = Some(base);
        assert_ne!(export(&spec, &project), constants, "{role}");
    }
    // A hand-set size is untouched by the base: the same sizes typed by hand
    // draw the same with or without it.
    let hand = |panel: &mut PanelSpec| {
        for axis in [&mut panel.left, &mut panel.bottom] {
            axis.title_font.size = Some(16.0);
            axis.tick_label_size = Some(14.0);
        }
        panel.legend.font.size = Some(14.0);
    };
    let mut project = Project::new("Hand").expect("project");
    let mut by_hand = spec_edited(&mut project, None, &[0.0, 5.0], hand);
    by_hand.title_font.size = Some(24.0);
    let without = export(&by_hand, &project);
    by_hand.base = Some(GraphBase {
        title_size: 40.0,
        axis_title_size: 30.0,
        label_size: 20.0,
        ..GraphBase::current()
    });
    assert_eq!(export(&by_hand, &project), without);
}

/// Legend metrics on Auto start from the base as well.
/// Witness: `with_base` ignored by the pipeline.
#[test]
fn the_legend_metrics_start_from_the_base() {
    let mut project = Project::new("Base").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    let constants = export(&spec, &project);
    spec.base = Some(GraphBase {
        legend_swatch_length: 60.0,
        ..GraphBase::current()
    });
    assert_ne!(export(&spec, &project), constants);
}

/// The ends of a colour-bar segment left on Auto are written as drawn, and the
/// figure does not move. Witness: no write (the ends stay `None`).
#[test]
fn the_colour_bar_ends_are_written_when_there_is_data() {
    let mut project = Project::new("Bar").expect("project");
    let mut spec = spec_with(&mut project, Some(bar()), &[3.0, 57.0]);
    let before = export(&spec, &project);
    assert!(freeze(&project, &mut spec));
    let segment = &spec.panels[0].color_bar.as_ref().expect("bar").segments[0];
    assert_eq!((segment.from, segment.to), (Some(3.0), Some(57.0)));
    assert_eq!(export(&spec, &project), before);
    // Written once: nothing left to freeze on the bar.
    assert!(!freeze(&project, &mut spec));
}

/// A typed end is kept; an end with no data behind it stays Auto.
/// Witness: the typed end overwritten.
#[test]
fn a_typed_end_is_kept_and_no_data_writes_nothing() {
    let mut project = Project::new("Bar").expect("project");
    let mut typed = bar();
    typed.segments[0].from = Some(-1.0);
    let mut spec = spec_with(&mut project, Some(typed), &[3.0, 57.0]);
    freeze(&project, &mut spec);
    let segment = &spec.panels[0].color_bar.as_ref().expect("bar").segments[0];
    assert_eq!((segment.from, segment.to), (Some(-1.0), Some(57.0)));

    let mut empty_project = Project::new("Empty").expect("project");
    let mut none = spec_with(&mut empty_project, Some(bar()), &[]);
    freeze(&empty_project, &mut none);
    let segment = &none.panels[0].color_bar.as_ref().expect("bar").segments[0];
    assert_eq!((segment.from, segment.to), (None, None));
}

/// The family stored in the base is the graph's default family (#634, lot 2):
/// a text with its own family or a graph family keeps winning.
/// Witness: the base family ignored (the figures would be equal).
#[test]
fn the_base_family_is_the_default_family() {
    let mut project = Project::new("Family").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    spec.base = Some(GraphBase::current());
    let plain = export(&spec, &project);
    spec.base = Some(GraphBase {
        family: "Fira Sans".into(),
        ..GraphBase::current()
    });
    let fira = export(&spec, &project);
    assert_ne!(fira, plain);
    // The graph-level family wins over the base's.
    spec.text_font = "Libertinus Sans".into();
    let graph_level = export(&spec, &project);
    spec.base = Some(GraphBase::current());
    assert_eq!(export(&spec, &project), graph_level);
}

/// Tick marks stored as the software's rule (a share of the plot area, capped): a base length different from what the plot
/// area gave is drawn; a hand-set length wins. Witness: the base length
/// ignored (equal figures) or preferred to the axis's own value.
#[test]
fn the_base_tick_marks_are_pixels_and_a_hand_set_value_wins() {
    let mut project = Project::new("Ticks").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    spec.base = Some(GraphBase::current());
    let constants = export(&spec, &project);
    spec.base = Some(GraphBase {
        tick_length: 9.0,
        ..GraphBase::current()
    });
    assert_ne!(export(&spec, &project), constants);
    spec.base = Some(GraphBase {
        tick_width: 3.0,
        ..GraphBase::current()
    });
    assert_ne!(export(&spec, &project), constants);
    // A base value draws exactly like the same value typed on every axis
    // (both take the custom path): the base is read, in pixels.
    for (length, width) in [(Some(9.0), None), (None, Some(3.0))] {
        let mut project = Project::new("Same").expect("project");
        let mut typed = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
            for axis in [&mut panel.left, &mut panel.bottom] {
                axis.tick_length = length;
                axis.tick_width = width;
                // The minor marks of the base keep their own length.
                axis.minor_tick_length = Some(if length.is_some() { 5.0 } else { 3.0 });
            }
        });
        typed.base = Some(GraphBase::current());
        let mut based = spec_edited(&mut project, None, &[0.0, 5.0], |_| {});
        based.base = Some(GraphBase {
            tick_length: length.unwrap_or(5.0),
            tick_width: width.unwrap_or(1.0),
            ..GraphBase::current()
        });
        assert_eq!(export(&based, &project), export(&typed, &project));
    }
    // Hand-set length 5 and width 1 on every axis: the base is out of it.
    let mut project = Project::new("Hand").expect("project");
    let hand = |panel: &mut PanelSpec| {
        for axis in [&mut panel.left, &mut panel.bottom] {
            axis.tick_length = Some(5.0);
            axis.tick_width = Some(1.0);
            axis.minor_tick_length = Some(3.0);
        }
    };
    let mut by_hand = spec_edited(&mut project, None, &[0.0, 5.0], hand);
    by_hand.base = Some(GraphBase {
        tick_length: 9.0,
        minor_tick_share: 1.0,
        tick_width: 3.0,
        ..GraphBase::current()
    });
    let mut other = by_hand.clone();
    other.base = Some(GraphBase::current());
    assert_eq!(export(&by_hand, &project), export(&other, &project));
}

/// The automatic ink is stored with the background it was computed for: it is
/// used while the background is the same, and the live rule applies (and
/// `freeze_base` rewrites it) once the background changes. Witness: the
/// stored ink used whatever the background.
#[test]
fn the_stored_ink_follows_its_background_only() {
    let mut project = Project::new("Ink").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    assert!(stokesforge_render::pipeline::freeze_base(&mut spec));
    assert!(
        !stokesforge_render::pipeline::freeze_base(&mut spec),
        "idempotent"
    );
    let live = export(&spec, &project);
    // An evolution of the software's rule does not change an old file.
    spec.base.as_mut().expect("base").ink = "#123456".into();
    let stored = export(&spec, &project);
    assert!(stored.contains("#123456") && !live.contains("#123456"));
    // Dark background: the stored ink no longer applies, the base is rewritten.
    spec.background = "#000000".into();
    assert!(!export(&spec, &project).contains("#123456"));
    assert!(stokesforge_render::pipeline::freeze_base(&mut spec));
    let base = spec.base.as_ref().expect("base");
    assert_ne!(base.ink, "#123456");
    assert_eq!(base.ink_background, "#000000FF");
}

/// The colour-bar strip thickness starts from the base. Witness: ignored.
#[test]
fn the_base_colour_bar_thickness_is_drawn() {
    let mut project = Project::new("Bar").expect("project");
    let mut spec = spec_with(&mut project, Some(bar()), &[3.0, 57.0]);
    spec.base = Some(GraphBase::current());
    let constants = export(&spec, &project);
    spec.base = Some(GraphBase {
        color_bar_thickness: 30.0,
        ..GraphBase::current()
    });
    assert_ne!(export(&spec, &project), constants);
}

/// The legend frame as drawn, in figure pixels (left, top, right, bottom),
/// with the plot area (left, top, right, bottom).
/// A rectangle as (left, top, right, bottom) in figure pixels.
type Rect = (i32, i32, i32, i32);

fn legend_frame(project: &Project, spec: &PlotSpec) -> (Rect, Rect) {
    let measurer = TextMeasurer::default();
    let size = stokesforge_render_svg::figure_size(spec, &measurer, &FontChoice::default());
    let plot = resolve_spec(project.tree(), spec);
    let (_, geometry) = stokesforge_render_svg::render_to_string_with_geometry_and_texts(
        &plot,
        size,
        &measurer,
        &stokesforge_render::FigureTexts::default(),
    )
    .expect("draw");
    let panel = &geometry.panels[0];
    let text = panel
        .texts
        .iter()
        .find(|t| t.target == stokesforge_plot::TextTarget::Legend { panel: 0 })
        .expect("legend");
    let left = (text.center.0 - f64::from(text.size.0) / 2.0).round() as i32;
    let top = (text.center.1 - f64::from(text.size.1) / 2.0).round() as i32;
    let area = (
        panel.pixel_origin.0,
        panel.pixel_origin.1,
        panel.pixel_origin.0 + panel.pixel_size.0 as i32,
        panel.pixel_origin.1 + panel.pixel_size.1 as i32,
    );
    (
        (
            left,
            top,
            left + text.size.0 as i32,
            top + text.size.1 as i32,
        ),
        area,
    )
}

/// The width of the bars is written as drawn, and no legend place is (#663).
/// Witness: no bar width written (stays `None`), or an anchor written again.
#[test]
fn the_bar_width_is_written_and_the_legend_place_is_not() {
    let mut project = Project::new("Layout").expect("project");
    let mut spec = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
        panel.series[0].plot_type = stokesforge_plot::PlotType::Bar;
    });
    assert!(freeze(&project, &mut spec));
    let panel = &spec.panels[0];
    assert!(panel.legend.legacy_anchor.is_none() && panel.legend.offset.is_none());
    assert!(panel.series[0].bar_width.is_some());
}

fn close_frames(a: Rect, b: Rect) -> bool {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
        .iter()
        .all(|(x, y)| (x - y).abs() <= 1)
}

/// #663 (D1): a legend still anchored in data (file from before #663) is
/// converted when the graph is frozen: the offset is counted from the nearest
/// corner of the plot area (right corner, possibly negative when the box is
/// outside), the look stays within a pixel, and a second run writes nothing.
/// Witness: corner always TopRight, a sign inverted, or `legacy_anchor` kept.
#[test]
fn a_legacy_legend_anchor_becomes_an_offset_from_the_nearest_corner() {
    use stokesforge_plot::{LegendPosition, TextAnchor};
    let cases = [
        ((0.1, 1.9), LegendPosition::TopLeft),
        ((1.9, 1.9), LegendPosition::TopRight),
        ((0.1, 0.1), LegendPosition::BottomLeft),
        ((1.9, 0.1), LegendPosition::BottomRight),
        // Outside the frame, to the right: the offset is negative.
        ((2.6, 1.9), LegendPosition::TopRight),
    ];
    for ((x, y), corner) in cases {
        let mut project = Project::new("Legacy").expect("project");
        let mut spec = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
            panel.legend.legacy_anchor = Some(TextAnchor::new(x, y));
        });
        // Frozen ranges first, so that the anchor lands where the file drew it.
        let mut ranged = spec.clone();
        ranged.panels.get_mut(0).unwrap().legend.legacy_anchor = None;
        assert!(freeze(&project, &mut ranged));
        spec.panels.get_mut(0).unwrap().bottom = ranged.panels[0].bottom.clone();
        spec.panels.get_mut(0).unwrap().left = ranged.panels[0].left.clone();
        spec.base = ranged.base.clone();
        let before = legend_frame(&project, &spec);
        assert!(freeze(&project, &mut spec), "{corner:?}");
        let legend = &spec.panels[0].legend;
        assert!(legend.legacy_anchor.is_none(), "{corner:?}: converted");
        let offset = legend.offset.expect("offset written");
        assert_eq!(offset.corner, corner, "({x}, {y})");
        if x > 2.0 {
            assert!(offset.x < 0.0, "outside: negative, {offset:?}");
        }
        let after = legend_frame(&project, &spec);
        assert!(
            close_frames(before.0, after.0),
            "{corner:?}: {:?} vs {:?}",
            before.0,
            after.0
        );
        assert!(!freeze(&project, &mut spec), "a second run writes nothing");
    }
}

/// #663: a hidden legend with a data anchor is left alone at freeze and
/// converted by the freeze that follows its showing. Witness: converted blind
/// (the offset exists while hidden).
#[test]
fn a_hidden_legacy_legend_is_converted_when_it_is_shown() {
    use stokesforge_plot::TextAnchor;
    let mut project = Project::new("Hidden").expect("project");
    let mut spec = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
        panel.legend.visible = false;
        panel.legend.legacy_anchor = Some(TextAnchor::new(1.9, 1.9));
    });
    freeze(&project, &mut spec);
    let legend = &spec.panels[0].legend;
    assert!(legend.legacy_anchor.is_some() && legend.offset.is_none());
    spec.panels.get_mut(0).unwrap().legend.visible = true;
    assert!(freeze(&project, &mut spec));
    let legend = &spec.panels[0].legend;
    assert!(legend.legacy_anchor.is_none() && legend.offset.is_some());
}

/// #663 (D1): a dragged legend is attached to the frame: a zoom and typed
/// From/To do not move it. Witness: the offset projected through the data
/// ranges (the frame follows the range).
#[test]
fn a_dragged_legend_does_not_follow_zoom_or_typed_ranges() {
    use stokesforge_plot::{LegendOffset, LegendPosition};
    let mut project = Project::new("Dragged").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    assert!(freeze(&project, &mut spec));
    spec.panels.get_mut(0).unwrap().legend.offset = Some(LegendOffset {
        corner: LegendPosition::TopRight,
        x: 10.0,
        y: 20.0,
    });
    let (frame, area) = legend_frame(&project, &spec);
    assert_eq!((area.2 - frame.2, frame.1 - area.1), (10, 20));
    let mut view = stokesforge_render::view::ViewState::new();
    view.set_framing(
        0,
        stokesforge_render::view::Framing::xy((0.5, 1.0), (0.2, 0.9)),
    );
    let mut zoomed = spec.clone();
    view.apply(&mut zoomed);
    assert_ne!(zoomed.panels[0].bottom, spec.panels[0].bottom, "zoomed");
    assert_eq!(legend_frame(&project, &zoomed), (frame, area));
    let mut typed = spec.clone();
    let panel = typed.panels.get_mut(0).unwrap();
    panel.bottom.range_min = Some(-10.0);
    panel.bottom.range_max = Some(40.0);
    assert_eq!(legend_frame(&project, &typed), (frame, area));
}

/// A frozen graph keeps its legend inside the plot area when a name gets
/// longer: the box grows inward from its corner, its right edge staying one
/// margin from the plot area. Witness: put the write of the legend anchor
/// (centre in data) back in `freeze_auto_ranges`.
#[test]
fn a_longer_name_grows_the_frozen_legend_inward() {
    let mut project = Project::new("Grow").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    assert!(freeze(&project, &mut spec));
    let (frame, area) = legend_frame(&project, &spec);
    assert_eq!(frame.2, area.2 - 8);
    spec.panels.get_mut(0).unwrap().series[0].name =
        "A much longer curve name, Sample mu 1".to_string();
    let (longer, area) = legend_frame(&project, &spec);
    assert_eq!(longer.2, area.2 - 8, "right edge stays one margin inside");
    assert_eq!(longer.1, frame.1);
    assert!(longer.0 < frame.0, "it grew to the left");
}

/// After the freeze, a zoom and a typed From/To do not move the legend.
/// Witness: the legend anchor still written, in data.
#[test]
fn a_zoom_or_a_typed_range_does_not_move_the_frozen_legend() {
    let mut project = Project::new("Zoom").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    assert!(freeze(&project, &mut spec));
    let before = legend_frame(&project, &spec);
    let mut view = stokesforge_render::view::ViewState::new();
    view.set_framing(
        0,
        stokesforge_render::view::Framing::xy((0.5, 1.0), (0.2, 0.9)),
    );
    let mut zoomed = spec.clone();
    view.apply(&mut zoomed);
    assert_ne!(zoomed.panels[0].bottom, spec.panels[0].bottom, "zoomed");
    assert_eq!(legend_frame(&project, &zoomed), before);
    let mut typed = spec.clone();
    let panel = typed.panels.get_mut(0).unwrap();
    panel.bottom.range_min = Some(-10.0);
    panel.bottom.range_max = Some(40.0);
    panel.left.range_min = Some(-3.0);
    assert_eq!(legend_frame(&project, &typed), before);
}

/// The margin is the base's: 20 puts the box 20 px from the corner; with no
/// base it is 8, like every graph before. Witness: the `MARGIN` constant used
/// again, the base ignored.
#[test]
fn the_legend_margin_comes_from_the_base() {
    let mut project = Project::new("Margin").expect("project");
    let mut spec = spec_with(&mut project, None, &[0.0, 5.0]);
    let (frame, area) = legend_frame(&project, &spec);
    assert_eq!((frame.2, frame.1), (area.2 - 8, area.1 + 8), "no base");
    spec.base = Some(GraphBase {
        legend_margin: 20.0,
        ..GraphBase::current()
    });
    let (frame, area) = legend_frame(&project, &spec);
    assert_eq!((frame.2, frame.1), (area.2 - 20, area.1 + 20));
    spec.base = Some(GraphBase::current());
    assert_eq!(legend_frame(&project, &spec).0 .2, area.2 - 8);
}

/// The tick rule is stored as a rule, not a number of pixels: a small plot
/// area still gets shorter marks, like before the base existed, and a larger
/// share is drawn. Witness: the length frozen in pixels (the small graph would
/// draw the cap, 5 px, instead of its 3).
#[test]
fn the_base_tick_rule_keeps_rescaling_with_the_plot_area() {
    let mut project = Project::new("Small").expect("project");
    let mut small = spec_with(&mut project, None, &[0.0, 5.0]);
    small.frame_widths = vec![60.0];
    small.frame_heights = vec![60.0];
    let legacy = export(&small, &project);
    small.base = Some(GraphBase::current());
    assert_eq!(export(&small, &project), legacy);
    small.base = Some(GraphBase {
        tick_length_share: 0.2,
        ..GraphBase::current()
    });
    assert_ne!(export(&small, &project), legacy);
}

/// #684: `hidden_points` counts even when every axis has a frozen range
/// (`freeze_auto_ranges` returns early then). Witness: calling it through the
/// freeze path, which would give nothing here.
#[test]
fn hidden_points_counts_with_every_range_frozen() {
    use stokesforge_plot::AxisScale;
    let mut project = Project::new("Hidden").expect("project");
    let spec = spec_edited(&mut project, None, &[0.0], |panel| {
        panel.series.truncate(1);
        panel.bottom.scale = AxisScale::Log;
        panel.bottom.auto_range = false;
        panel.bottom.range_min = Some(0.5);
        panel.bottom.range_max = Some(3.0);
        panel.left.auto_range = false;
        panel.left.range_min = Some(0.0);
        panel.left.range_max = Some(3.0);
        panel.legend.visible = false;
    });
    let counts = stokesforge_render_svg::hidden_points(
        project.tree(),
        &spec,
        AutoMargins::default(),
        &TextMeasurer::default(),
        &FontChoice::default(),
    )
    .expect("count");
    // X = 0, 1, 2: the 0 is out of a logarithm's domain.
    assert_eq!(counts.total, 1);
    assert_eq!(counts.panels.len(), 1);
    assert_eq!(counts.panels[0].bottom, 1);
}

/// Writing the base never changes the Typst export either (#740): the family
/// of `GraphBase::current()` is the embedded default, which reads as none, so
/// the ticks stay on the ordinary path, on a regular axis and on one whose
/// ticks are tight on a ~104 px frame. Witness: `graph_text` reading the raw
/// family (the ticks go through Typst and one figure differs).
#[test]
fn a_base_of_the_constants_draws_the_same_through_typst() {
    use stokesforge_render_svg::{render_to_string_with_typst, SvgTextMode};
    let mut project = Project::new("Base").expect("project");
    let plain = spec_edited(&mut project, None, &[0.0, 5.0], |panel| {
        panel.left.auto_range = false;
        panel.left.range_min = Some(0.0);
        panel.left.range_max = Some(99.0);
    });
    let mut based = plain.clone();
    based.base = Some(GraphBase::current());
    let draw = |spec: &PlotSpec| {
        let plot = resolve_spec(project.tree(), spec);
        render_to_string_with_typst(
            &plot,
            (480, 140),
            &TextMeasurer::default(),
            &FontChoice::default(),
            SvgTextMode::Text,
        )
        .expect("export")
    };
    assert_eq!(draw(&plain), draw(&based));
}
