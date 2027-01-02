//! Axis framing, tested on the cases that cause a division by zero.
//!
//! The pipeline is generic over the backend; this test uses it for what no
//! real backend conveniently allows — stress-testing the framing without
//! producing a single pixel. The mute backend below is also, incidentally,
//! the proof that the genericity is not decorative.

use std::cell::RefCell;
use std::rc::Rc;

use plotters_backend::{
    BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingBackend, DrawingErrorKind,
};
use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    AnnotationSpec, AxisScale, AxisSpec, LegendPosition, OverlaySpec, PanelSpec, Panels, PlotSpec,
    SeriesSpec, ShapeKind, ShapeSpec,
};
use stokesforge_render::text::{estimate, TextMeasurer};
use stokesforge_render::{pipeline, DrawnPlot, PanelTransform, PlotComponent};

/// A backend that discards everything — except the measurement, which stays
/// the project's.
///
/// Discarding the measurement too would make this a test of something else:
/// it is what determines the room left for the axes, hence the interval on
/// which the framing is projected.
struct Mute {
    size: (u32, u32),
    measurer: TextMeasurer,
    /// Every path drawn, in order, when a test asks for them (#665).
    strokes: Option<Rc<RefCell<Vec<Stroke>>>>,
    /// Every circle and rectangle drawn, when a test asks for them (#690).
    shapes: Option<Rc<RefCell<Vec<Shape>>>>,
}

/// A circle or a rectangle as the backend received it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// Centre, red-green-blue, filled.
    Circle((i32, i32), (u8, u8, u8), bool),
    /// Two opposite corners, red-green-blue, filled.
    Rect((i32, i32), (i32, i32), (u8, u8, u8), bool),
}

/// A path as the backend received it.
#[derive(Debug, Clone)]
struct Stroke {
    points: Vec<(i32, i32)>,
    /// Red, green, blue and alpha.
    color: (u8, u8, u8, f64),
    width: u32,
}

#[derive(Debug)]
enum Never {}

impl std::fmt::Display for Never {
    fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {}
    }
}

impl std::error::Error for Never {}

impl DrawingBackend for Mute {
    type ErrorType = Never;

    fn get_size(&self) -> (u32, u32) {
        self.size
    }

    fn ensure_prepared(&mut self) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }

    fn present(&mut self) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }

    // A mute backend must also discard paths: the default rasterizes the
    // marked width of sub-pixel paths as a real width.
    fn draw_path<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        path: I,
        style: &S,
    ) -> Result<(), DrawingErrorKind<Never>> {
        if let Some(strokes) = &self.strokes {
            let color = style.color();
            strokes.borrow_mut().push(Stroke {
                points: path.into_iter().collect(),
                color: (color.rgb.0, color.rgb.1, color.rgb.2, color.alpha),
                width: style.stroke_width(),
            });
        }
        Ok(())
    }

    fn draw_circle<S: BackendStyle>(
        &mut self,
        center: BackendCoord,
        _radius: u32,
        style: &S,
        fill: bool,
    ) -> Result<(), DrawingErrorKind<Never>> {
        if let Some(shapes) = &self.shapes {
            let c = style.color().rgb;
            shapes.borrow_mut().push(Shape::Circle(center, c, fill));
        }
        Ok(())
    }

    fn draw_rect<S: BackendStyle>(
        &mut self,
        upper_left: BackendCoord,
        bottom_right: BackendCoord,
        style: &S,
        fill: bool,
    ) -> Result<(), DrawingErrorKind<Never>> {
        if let Some(shapes) = &self.shapes {
            let c = style.color().rgb;
            shapes
                .borrow_mut()
                .push(Shape::Rect(upper_left, bottom_right, c, fill));
        }
        Ok(())
    }

    fn draw_pixel(
        &mut self,
        _point: BackendCoord,
        _color: BackendColor,
    ) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }

    /// **Indispensable, and this is not obvious.**
    ///
    /// With `plotters` at `default-features = false`, the default
    /// implementation of `draw_text` ends up calling `FontData::draw` — whose
    /// "naive" version is a `panic!("The font implementation is unable
    /// to draw text")` (`plotters/src/style/font/mod.rs`). In other words:
    /// **any backend that does not override `draw_text` crashes at the first
    /// tick**, and not with an error, with a panic. The two backends of the
    /// work package override it (egui directly, SVG by delegation to
    /// `SVGBackend`), but a third — or this mute backend — would fall into
    /// it. Discovered while writing this test, which is therefore also the
    /// place to note it.
    fn draw_text<S: BackendTextStyle>(
        &mut self,
        _text: &str,
        _style: &S,
        _pos: BackendCoord,
    ) -> Result<(), DrawingErrorKind<Never>> {
        Ok(())
    }

    fn estimate_text_size<S: BackendTextStyle>(
        &self,
        text: &str,
        style: &S,
    ) -> Result<(u32, u32), DrawingErrorKind<Never>> {
        Ok(estimate(&self.measurer, text, style))
    }
}

/// Draws a spec on a set of columns and returns the retained geometry.
fn geometry(columns: &[(&str, Vec<f64>)], build: impl Fn(&[NodeId]) -> PlotSpec) -> DrawnPlot {
    let columns: Vec<(&str, Column)> = columns
        .iter()
        .map(|(name, values)| {
            (
                *name,
                Column::from_block(
                    ColumnType::Numeric,
                    ValueBlock::Float(values.clone()),
                    ColumnMeta::default(),
                )
                .expect("column"),
            )
        })
        .collect();
    geometry_from_columns(&columns, build)
}

/// Like [`geometry`], but the columns are supplied as they are — the only
/// way to draw one that is not numeric.
fn geometry_from_columns(
    columns: &[(&str, Column)],
    build: impl Fn(&[NodeId]) -> PlotSpec,
) -> DrawnPlot {
    let mut project = Project::new("Geometry").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let ids: Vec<NodeId> = columns
        .iter()
        .map(|(name, column)| {
            project
                .add_column(sheet, None, Some(name), column.clone())
                .expect("added")
        })
        .collect();

    let spec = build(&ids);
    let plot = resolve_spec(project.tree(), &spec);
    let backend = Mute {
        size: (640, 480),
        measurer: TextMeasurer::default(),
        strokes: None,
        shapes: None,
    };
    pipeline::draw(backend, &plot).expect("drawing")
}

/// Draws a spec on columns and returns the geometry and every path drawn.
fn geometry_with_strokes(
    columns: &[(&str, Vec<f64>)],
    build: impl Fn(&[NodeId]) -> PlotSpec,
) -> (DrawnPlot, Vec<Stroke>) {
    let mut project = Project::new("Geometry").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let ids: Vec<NodeId> = columns
        .iter()
        .map(|(name, values)| {
            let column = Column::from_block(
                ColumnType::Numeric,
                ValueBlock::Float(values.clone()),
                ColumnMeta::default(),
            )
            .expect("column");
            project
                .add_column(sheet, None, Some(name), column)
                .expect("added")
        })
        .collect();
    let spec = build(&ids);
    let plot = resolve_spec(project.tree(), &spec);
    let strokes = Rc::new(RefCell::new(Vec::new()));
    let backend = Mute {
        size: (640, 480),
        measurer: TextMeasurer::default(),
        strokes: Some(Rc::clone(&strokes)),
        shapes: None,
    };
    let drawn = pipeline::draw(backend, &plot).expect("drawing");
    let all = strokes.borrow().clone();
    (drawn, all)
}

fn one_panel(series: SeriesSpec, axis: impl FnOnce(&mut PanelSpec)) -> PlotSpec {
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(series);
    axis(&mut panel);
    PlotSpec::empty("Test").with_panels(panel)
}

#[test]
fn the_framing_follows_the_data_with_a_margin() {
    let drawn = geometry(
        &[("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])],
        |ids| one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |_| {}),
    );
    // #529: X edge to edge, Y 1 % below and 5 % above.
    assert!(
        (drawn.x_range().0 - 0.0).abs() < 1e-9,
        "{:?}",
        drawn.x_range()
    );
    assert!(
        (drawn.x_range().1 - 2.0).abs() < 1e-9,
        "{:?}",
        drawn.x_range()
    );
    assert!(
        (drawn.y_range().0 - 9.8).abs() < 1e-9,
        "{:?}",
        drawn.y_range()
    );
    assert!(
        (drawn.y_range().1 - 31.0).abs() < 1e-9,
        "{:?}",
        drawn.y_range()
    );
    assert_eq!(drawn.drawn_series, 1);
}

/// #269, #529: the analysis preview frames linear data like the graph does.
#[test]
fn the_analysis_preview_frames_like_the_graph() {
    use stokesforge_plot::AxisSpec;
    use stokesforge_render::{axis_frame, AutoMargins, AxisRole};
    let xs = vec![0.0, 1.0, 2.0];
    let ys = vec![10.0, 20.0, 30.0];
    let drawn = geometry(&[("X", xs.clone()), ("Y", ys.clone())], |ids| {
        one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |_| {})
    });
    let axis = AxisSpec::default();
    let m = AutoMargins::default();
    let x = axis_frame(&xs, &axis, AxisRole::Horizontal, m);
    let y = axis_frame(&ys, &axis, AxisRole::Vertical, m);
    for (got, want) in [
        (drawn.x_range().0, x.0),
        (drawn.x_range().1, x.1),
        (drawn.y_range().0, y.0),
        (drawn.y_range().1, y.1),
    ] {
        assert!((got - want).abs() < 1e-9, "{got} vs {want}");
    }
}

#[test]
fn a_constant_series_does_not_give_an_empty_interval() {
    // Without spreading, `build_cartesian_2d` would receive `5.0..5.0` and
    // Plotters would divide by zero when projecting. A single point is the
    // same case.
    let drawn = geometry(
        &[("X", vec![1.0, 2.0, 3.0]), ("Y", vec![5.0, 5.0, 5.0])],
        |ids| one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |_| {}),
    );
    assert!(
        drawn.y_range().0 < drawn.y_range().1,
        "{:?}",
        drawn.y_range()
    );

    let zero = geometry(&[("Y", vec![0.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |_| {})
    });
    assert!(zero.y_range().0 < zero.y_range().1, "{:?}", zero.y_range());
    assert!(zero.x_range().0 < zero.x_range().1, "{:?}", zero.x_range());
}

#[test]
fn a_series_that_is_entirely_non_finite_does_not_make_the_drawing_fail() {
    // `NaN` is the core's missing value, and a column can be nothing but
    // that. The rendering must produce an empty figure, not an error.
    let drawn = geometry(
        &[("Y", vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY])],
        |ids| one_panel(SeriesSpec::new(ids[0]), |_| {}),
    );
    assert_eq!(drawn.drawn_series, 0);
    assert_eq!(drawn.y_range(), (0.0, 1.0));
}

/// A mixed-type column is drawn **exactly like** the numeric column obtained
/// by blanking its text and empty cells.
///
/// This is the property that says the feature entered no backend
/// (invariant 5): nothing here knows `ColumnType::Mixed`. The translation
/// happens once, in `stokesforge_core::Column::numeric_view`, and the
/// pipeline — hence both backends — learned nothing new: it already
/// discarded non-finite points.
#[test]
fn a_mixed_column_draws_only_its_numeric_cells() {
    use stokesforge_core::MixedCell;

    let mixed = Column::from_mixed(&[
        MixedCell::Number(10.0),
        MixedCell::Text("n/a".to_string()),
        MixedCell::Empty,
        MixedCell::Number(30.0),
    ]);
    let numeric_equivalent = Column::from_f64(&[10.0, f64::NAN, f64::NAN, 30.0]);

    let draw = |column: Column| {
        geometry_from_columns(&[("Y", column)], |ids| {
            one_panel(SeriesSpec::new(ids[0]), |_| {})
        })
    };
    let a = draw(mixed);
    let b = draw(numeric_equivalent);

    assert_eq!(a.drawn_series, 1, "the mixed series is indeed drawn");
    assert_eq!(a.y_range(), b.y_range(), "same vertical framing");
    assert_eq!(
        a.x_range(),
        b.x_range(),
        "same implicit abscissa: non-numeric rows still count \
         as rows, they do not shift the index of the following ones"
    );
    // And the framing comes only from the two numbers: neither "n/a" nor the
    // empty cell produced a point (1 % below and 5 % above
    // [10, 30], #529).
    assert!((a.y_range().0 - 9.8).abs() < 1e-9, "{:?}", a.y_range());
    assert!((a.y_range().1 - 31.0).abs() < 1e-9, "{:?}", a.y_range());
}

/// A mixed column with no numeric cell can be drawn while drawing nothing —
/// like an entirely `NaN` numeric column, and unlike a **text** column,
/// which is a broken reference.
#[test]
fn a_mixed_column_without_a_number_gives_an_empty_figure_not_an_error() {
    use stokesforge_core::MixedCell;

    let drawn = geometry_from_columns(
        &[(
            "Y",
            Column::from_mixed(&[MixedCell::Text("a".to_string()), MixedCell::Empty]),
        )],
        |ids| one_panel(SeriesSpec::new(ids[0]), |_| {}),
    );
    assert_eq!(drawn.drawn_series, 0);
    assert_eq!(drawn.y_range(), (0.0, 1.0));
}

#[test]
fn an_explicit_framing_takes_precedence_over_data() {
    let drawn = geometry(&[("X", vec![0.0, 1.0]), ("Y", vec![0.0, 1.0])], |ids| {
        one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
            panel.left = AxisSpec {
                auto_range: false,
                range_min: Some(-5.0),
                range_max: Some(5.0),
                ..AxisSpec::default()
            };
        })
    });
    assert_eq!(drawn.y_range(), (-5.0, 5.0));
}

#[test]
fn an_inconsistent_explicit_framing_falls_back_to_the_data() {
    // Nothing validates `range_min`/`range_max` in `stokesforge-plot` (they are
    // two free `Option<f64>`) and a file can carry anything: equal bounds,
    // `NaN`, reversed. The rendering must degrade, not panic.
    for (min, max) in [
        (Some(3.0), Some(3.0)),
        (Some(f64::NAN), Some(1.0)),
        (Some(1.0), Some(f64::INFINITY)),
    ] {
        let drawn = geometry(&[("Y", vec![0.0, 10.0])], |ids| {
            one_panel(SeriesSpec::new(ids[0]), |panel| {
                panel.left = AxisSpec {
                    auto_range: false,
                    range_min: min,
                    range_max: max,
                    ..AxisSpec::default()
                };
            })
        });
        assert!(
            drawn.y_range().0 < drawn.y_range().1,
            "framing {min:?}..{max:?} gave {:?}",
            drawn.y_range()
        );
    }

    // Reversed bounds: accepted, and the axis is drawn upside down ("from 9 to
    // -9") — a complete and consistent framing, not a faulty datum.
    let drawn = geometry(&[("Y", vec![0.0, 10.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left = AxisSpec {
                auto_range: false,
                range_min: Some(9.0),
                range_max: Some(-9.0),
                ..AxisSpec::default()
            };
        })
    });
    assert_eq!(drawn.y_range(), (9.0, -9.0));
}

#[test]
fn an_inverted_axis_returns_its_bounds_reversed() {
    let drawn = geometry(&[("Y", vec![0.0, 10.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left = AxisSpec {
                inverted: true,
                ..AxisSpec::default()
            };
        })
    });
    assert!(
        drawn.y_range().0 > drawn.y_range().1,
        "an inverted axis must return (max, min): {:?}",
        drawn.y_range()
    );
}

#[test]
fn an_invisible_series_counts_neither_in_the_drawing_nor_in_the_framing() {
    let drawn = geometry(&[("Y", vec![0.0, 1.0]), ("Huge", vec![0.0, 1e9])], |ids| {
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new(ids[0]));
        let mut hidden = SeriesSpec::new(ids[1]);
        hidden.visible = false;
        panel.series.push(hidden);
        PlotSpec::empty("Test").with_panels(panel)
    });
    assert_eq!(drawn.drawn_series, 1);
    assert_eq!(drawn.panels[0].legend_entries, 1);
    assert_eq!(drawn.panels[0].series_geometry.len(), 1);
    assert!(
        drawn.y_range().1 < 2.0,
        "the hidden series widened the framing: {:?}",
        drawn.y_range()
    );
}

/// On a real drawing (title "Test", titled axes), the pixel picks the right
/// component: the geometry of [`stokesforge_render::hit`] is indeed the one
/// Plotters allocated, not a reconstruction.
#[test]
fn a_pixel_picks_the_graph_component_underneath() {
    use stokesforge_plot::{AxisSide as PlotAxisSide, TextTarget};
    use stokesforge_render::{component_at, AxisSide, PlotComponent};
    let drawn = geometry(
        &[("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])],
        |ids| {
            one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
                panel.bottom.label = "Time".to_string();
                panel.left.label = "Signal".to_string();
            })
        },
    );
    assert!(drawn.title_height > 0, "the title \"Test\" occupies a band");
    let panel = drawn.panel(0).expect("a panel");
    let (ox, oy) = (panel.pixel_origin.0 as f64, panel.pixel_origin.1 as f64);
    let (w, h) = (panel.pixel_size.0 as f64, panel.pixel_size.1 as f64);
    let bottom = panel.axis_areas.bottom.size as f64;
    let left = panel.axis_areas.left.size as f64;
    let cx = ox + w / 2.0;
    let cy = oy + h / 2.0;
    assert_eq!(component_at(&drawn, cx, 2.0), Some(PlotComponent::Title));
    assert_eq!(
        component_at(&drawn, cx, cy),
        Some(PlotComponent::PlotArea { panel: 0 })
    );
    // #385: the axis lines, inside the edge of the plot area.
    assert_eq!(
        component_at(&drawn, cx, oy + h - 1.0),
        Some(PlotComponent::Axis {
            panel: 0,
            side: AxisSide::Bottom
        })
    );
    assert_eq!(
        component_at(&drawn, ox + 1.0, cy),
        Some(PlotComponent::Axis {
            panel: 0,
            side: AxisSide::Left
        })
    );
    assert_eq!(
        component_at(&drawn, cx, oy + h - 10.0),
        Some(PlotComponent::PlotArea { panel: 0 }),
        "away from the edge"
    );
    assert_eq!(
        component_at(&drawn, cx, oy + h + 4.0),
        Some(PlotComponent::Axis {
            panel: 0,
            side: AxisSide::Bottom
        })
    );
    assert_eq!(
        component_at(&drawn, cx, oy + h + bottom - 2.0),
        Some(PlotComponent::Text(TextTarget::AxisTitle {
            panel: 0,
            side: PlotAxisSide::Bottom
        })),
        "the axis title text (issue #53) goes before its band"
    );
    // In the band but far from the text: the background (#746).
    assert_eq!(component_at(&drawn, ox + 2.0, oy + h + bottom - 2.0), None);
    assert_eq!(
        component_at(&drawn, ox - 4.0, cy),
        Some(PlotComponent::Axis {
            panel: 0,
            side: AxisSide::Left
        })
    );
    assert_eq!(
        component_at(&drawn, ox - left + 2.0, cy),
        Some(PlotComponent::Text(TextTarget::AxisTitle {
            panel: 0,
            side: PlotAxisSide::Left
        }))
    );
}

/// Issue #53: a moved title is drawn centered on its anchor, without changing
/// the layout — and, without an anchor, at its default place.
#[test]
fn a_moved_title_is_drawn_on_its_anchor_without_changing_the_layout() {
    use stokesforge_plot::{AxisSide as PlotAxisSide, TextAnchor, TextTarget};
    use stokesforge_render::PanelTransform;
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let build = |anchors: bool| {
        move |ids: &[NodeId]| {
            one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
                panel.title = "Panel".to_string();
                panel.bottom.label = "Time".to_string();
                panel.left.label = "Signal".to_string();
                if anchors {
                    panel.title_anchor = Some(TextAnchor::new(1.5, 25.0));
                    panel.bottom.title_anchor = Some(TextAnchor::new(0.5, 12.0));
                    panel.left.title_anchor = Some(TextAnchor::new(0.25, 20.0));
                    panel.legend.legacy_anchor = Some(TextAnchor::new(1.0, 15.0));
                }
            })
        }
    };
    let default = geometry(&columns, build(false));
    let moved = geometry(&columns, build(true));

    let panel = moved.panel(0).expect("a panel");
    let transform = PanelTransform::of(panel).expect("plot area");
    let expected = |x: f64, y: f64| transform.data_to_pixel(x, y).expect("projectable");
    let text = |target: TextTarget| {
        panel
            .texts
            .iter()
            .find(|t| t.target == target)
            .copied()
            .unwrap_or_else(|| panic!("{target:?} is not in {:?}", panel.texts))
    };
    for (target, (x, y)) in [
        (TextTarget::PanelTitle { panel: 0 }, (1.5, 25.0)),
        (
            TextTarget::AxisTitle {
                panel: 0,
                side: PlotAxisSide::Bottom,
            },
            (0.5, 12.0),
        ),
        (
            TextTarget::AxisTitle {
                panel: 0,
                side: PlotAxisSide::Left,
            },
            (0.25, 20.0),
        ),
        (TextTarget::Legend { panel: 0 }, (1.0, 15.0)),
    ] {
        let drawn = text(target);
        let (px, py) = expected(x, y);
        assert!(drawn.anchored, "{target:?} is set on its anchor");
        assert!(
            (drawn.center.0 - px).abs() <= 1.5 && (drawn.center.1 - py).abs() <= 1.5,
            "{target:?} centered at {:?}, expected {:?}",
            drawn.center,
            (px, py)
        );
    }
    // The layout does not depend on the title's place: the plot area is the
    // same as with the titles in their place (otherwise the title would jump
    // on release).
    assert_eq!(
        moved.panel(0).unwrap().pixel_size,
        default.panel(0).unwrap().pixel_size
    );
    assert_eq!(
        moved.panel(0).unwrap().pixel_origin,
        default.panel(0).unwrap().pixel_origin
    );
    // Without an anchor, the titles are at their default place, in their band.
    let by_default = default.panel(0).expect("a panel");
    assert!(by_default.texts.iter().all(|t| !t.anchored));
    assert_eq!(by_default.texts.len(), 4, "title, two axes, legend");
    // The legend rows point at the series.
    assert_eq!(by_default.legend_rows.len(), 1);
    assert_eq!(by_default.legend_rows[0].curve.index, 0);
}

/// Issue #53: the moved graph title keeps its (empty) band, and a
/// non-finite anchor leaves it in place.
#[test]
fn the_moved_graph_title_keeps_its_empty_band() {
    use stokesforge_plot::{TextAnchor, TextTarget};
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let with = |anchor: Option<TextAnchor>| {
        geometry(&columns, move |ids| {
            let mut spec = one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |_| {});
            spec.title_anchor = anchor;
            spec
        })
    };
    let default = with(None);
    assert!(default.title_height > 0);
    let title = default.title.expect("title drawn");
    assert_eq!(title.target, TextTarget::Title);
    assert!(!title.anchored);

    let moved = with(Some(TextAnchor::new(1.0, 30.0)));
    assert_eq!(moved.title_height, default.title_height, "band reserved");
    assert!(moved.title.expect("title drawn").anchored);

    let damaged = with(Some(TextAnchor::new(f64::NAN, 30.0)));
    assert_eq!(damaged.title_height, default.title_height, "anchor ignored");
    assert!(!damaged.title.expect("title drawn").anchored);
}

/// Issues #77 and #78: the font size set on a text box changes the size it
/// occupies — graph title, axis title, legend — and nothing else moves
/// (the plot area shrinks only by what the text takes).
#[test]
fn the_font_size_of_a_text_box_changes_its_size() {
    use stokesforge_plot::{AxisSide as PlotAxisSide, TextFont, TextTarget};
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let build = |big: bool| {
        move |ids: &[NodeId]| {
            let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
            series.name = "Curve".to_string();
            one_panel(series, |panel| {
                panel.bottom.label = "Time".to_string();
                if big {
                    let font = TextFont {
                        family: String::new(),
                        size: Some(32.0),
                        ..TextFont::default()
                    };
                    panel.bottom.title_font = font.clone();
                    panel.legend.font = font;
                }
            })
        }
    };
    let default = geometry(&columns, build(false));
    let big = geometry(&columns, build(true));
    let size = |g: &stokesforge_render::DrawnPlot, target: TextTarget| {
        g.panel(0)
            .unwrap()
            .texts
            .iter()
            .find(|t| t.target == target)
            .unwrap_or_else(|| panic!("{target:?} missing"))
            .size
    };
    for target in [
        TextTarget::AxisTitle {
            panel: 0,
            side: PlotAxisSide::Bottom,
        },
        TextTarget::Legend { panel: 0 },
    ] {
        let (small, large) = (size(&default, target), size(&big, target));
        assert!(
            large.1 > small.1,
            "{target:?}: size 32 ({large:?}) not taller than the default ({small:?})"
        );
    }
}

/// Selection handles (#98): a negative bar carries its own at the bottom,
/// on the value side, not on the baseline; a positive bar at the top.
#[test]
fn the_free_end_of_a_bar_is_on_the_side_of_its_value() {
    use stokesforge_plot::PlotType;
    let drawn = geometry(&[("X", vec![1.0, 2.0]), ("Y", vec![10.0, -10.0])], |ids| {
        let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
        series.plot_type = PlotType::Bar;
        one_panel(series, |_| {})
    });
    let bars = &drawn.panels[0].series_geometry[0];
    assert_eq!(bars.bars.len(), 2);
    assert_eq!(bars.bar_tips.len(), 2);
    let (positive, negative) = (bars.bars[0], bars.bars[1]);
    // Pixels: y grows downward.
    assert_eq!(bars.bar_tips[0].1, positive.0 .1, "{bars:?}");
    assert_eq!(bars.bar_tips[1].1, negative.1 .1, "{bars:?}");
    assert_eq!(bars.bar_tips[0].0, (positive.0 .0 + positive.1 .0) / 2);
}

/// The whiskers of an error-bar series can be picked, but do not form
/// a segment of the line: they carry no handle.
#[test]
fn whiskers_are_not_segments_of_the_line() {
    use stokesforge_plot::PlotType;
    let drawn = geometry(
        &[
            ("X", vec![1.0, 2.0, 3.0]),
            ("Y", vec![10.0, 20.0, 15.0]),
            ("E", vec![1.0, 2.0, 1.0]),
        ],
        |ids| {
            let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
            series.y_error = Some(ids[2]);
            series.plot_type = PlotType::ErrorBar;
            one_panel(series, |_| {})
        },
    );
    let series = &drawn.panels[0].series_geometry[0];
    assert_eq!(series.paths.len(), 1, "{series:?}");
    assert_eq!(series.paths[0].len(), 3);
    assert!(!series.whiskers.is_empty());
    let handles = series.handle_centers(|p| p);
    assert!(!handles.is_empty());
    // All the handles are on the line, none on a whisker.
    for handle in handles {
        let on_line = series.paths[0].windows(2).any(|s| {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let cross = dx * (handle.1 - a.1) - dy * (handle.0 - a.0);
            (cross / dx.hypot(dy)).abs() < 1e-6
                && handle.0 >= a.0.min(b.0) - 1e-6
                && handle.0 <= a.0.max(b.0) + 1e-6
        });
        assert!(on_line, "handle off the line: {handle:?}");
    }
}

/// #360: the error column, not the plot type, makes the whiskers appear:
/// a line, a scatter, a line with symbols and bars all carry them, and
/// the same series without an error column carries none.
#[test]
fn every_plot_type_draws_whiskers_as_soon_as_the_series_has_an_error_column() {
    use stokesforge_plot::PlotType;
    for plot_type in [
        PlotType::Line,
        PlotType::Scatter,
        PlotType::LineScatter,
        PlotType::Bar,
    ] {
        let columns = [
            ("X", vec![1.0, 2.0, 3.0]),
            ("Y", vec![10.0, 20.0, 15.0]),
            ("E", vec![1.0, 2.0, 1.0]),
        ];
        let with = |error: bool| {
            let plot_type = plot_type.clone();
            geometry(&columns, move |ids| {
                let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
                series.y_error = error.then_some(ids[2]);
                series.plot_type = plot_type.clone();
                one_panel(series, |_| {})
            })
        };
        assert_eq!(
            with(true).panels[0].series_geometry[0].whiskers.len(),
            3,
            "{plot_type:?}"
        );
        assert!(
            with(false).panels[0].series_geometry[0].whiskers.is_empty(),
            "{plot_type:?}"
        );
    }
}

/// The handle ink is the automatic ink of the figure's background:
/// dark on the default background (transparent, judged against white), white
/// on a dark background.
#[test]
fn the_handle_ink_follows_the_figure_background() {
    use stokesforge_render::color::{auto_ink, DARK_INK, LIGHT_INK};
    use stokesforge_render::pipeline::figure_ink;
    let mut spec = PlotSpec::empty("Ink");
    assert_eq!(figure_ink(&spec), DARK_INK);
    spec.background = "#101828".to_owned();
    assert_eq!(figure_ink(&spec), LIGHT_INK);
    assert_eq!(figure_ink(&spec), auto_ink((0x10, 0x18, 0x28)));
    spec.background = "#ffffff".to_owned();
    assert_eq!(figure_ink(&spec), DARK_INK);
}

/// #167: an overlaid layer shares the plot area of the covered layer
/// (linked dimension), keeps its own scale when its axis is shown, and
/// follows that of the covered layer otherwise.
#[test]
fn an_overlaid_layer_shares_the_plot_area_and_keeps_its_scale() {
    let columns = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("X2", vec![400.0, 500.0, 800.0]),
        ("Y2", vec![0.0, 1.0, 2.0]),
    ];
    let build = |overlay: OverlaySpec| {
        move |ids: &[NodeId]| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            let mut top = PanelSpec::overlay_on(&base, overlay);
            top.series.push(SeriesSpec::new_xy(ids[2], ids[3]));
            PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
        }
    };

    let drawn = geometry(&columns, build(OverlaySpec::new(true, true)));
    assert_eq!(drawn.panels.len(), 2);
    let (base, top) = (&drawn.panels[0], &drawn.panels[1]);
    assert_eq!((top.index, top.row, top.column), (1, 0, 0));
    assert_eq!(base.pixel_origin, top.pixel_origin, "same plot area");
    assert_eq!(base.pixel_size, top.pixel_size);
    assert!(top.axis_areas.top.size > 0 && top.axis_areas.right.size > 0);
    assert_eq!(
        (top.axis_areas.bottom.size, top.axis_areas.left.size),
        (0, 0)
    );
    assert!(base.axis_areas.top.size == 0, "the top axis is the layer's");
    assert!(top.x_range.0 > 300.0, "own X scale: {:?}", top.x_range);
    assert!(base.x_range.1 < 10.0, "{:?}", base.x_range);

    // Axes not shown: the scale is that of the covered layer.
    let linked = geometry(&columns, build(OverlaySpec::new(false, false)));
    assert_eq!(linked.panels[1].x_range, linked.panels[0].x_range);
    assert_eq!(linked.panels[1].y_range, linked.panels[0].y_range);
    assert_eq!(linked.panels[1].pixel_size, linked.panels[0].pixel_size);
    assert!(
        drawn.panels[0].pixel_size.0 < linked.panels[0].pixel_size.0,
        "the top and right axes reserve their room for all the layers of the cell"
    );
}

/// #529 (form 529-5, which replaced the #174 alignment): an overlaid layer's
/// own axis takes its own tight automatic range, never the covered layer's
/// ticks. Data 0..1 over a base 4..6 with the default margins (1 % below,
/// 5 % above) frames -0.01..1.05.
#[test]
fn an_overlaid_layers_own_axis_takes_its_own_tight_range() {
    let columns = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![4.0, 5.0, 6.0]),
        ("Y2", vec![0.0, 0.5, 1.0]),
    ];
    let drawn = geometry(&columns, |ids: &[NodeId]| {
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        top.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
    });
    let own = drawn.panels[1].y_range;
    assert!((own.0 + 0.01).abs() < 1e-9, "{own:?}");
    assert!((own.1 - 1.05).abs() < 1e-9, "{own:?}");
}

/// The ticks of an overlaid layer's own axis are the ones of its own range,
/// not those of the covered layer's: bases 0..800 and 0..120 do not share
/// their tick fractions.
#[test]
fn the_ticks_of_an_overlaid_layers_own_axes_are_its_own() {
    let columns = [
        ("X", vec![0.0, 400.0, 800.0]),
        ("Y", vec![0.0, 5.0, 10.0]),
        ("X2", vec![0.0, 60.0, 120.0]),
        ("Y2", vec![0.0, 0.4, 0.9]),
    ];
    let drawn = geometry(&columns, |ids: &[NodeId]| {
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        top.series.push(SeriesSpec::new_xy(ids[2], ids[3]));
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
    });
    let (base, top) = (&drawn.panels[0], &drawn.panels[1]);
    // Own extent plus the default margins only.
    assert!(
        top.x_range.0 >= -1.3 && top.x_range.1 <= 126.1,
        "{:?}",
        top.x_range
    );
    assert!(
        top.y_range.0 >= -0.02 && top.y_range.1 <= 0.96,
        "{:?}",
        top.y_range
    );
    assert_ne!(top.x_range, base.x_range);
    assert_ne!(top.y_range, base.y_range);
}

/// #172, #775: the legend of the ordinary layer also lists the curves of the
/// overlaid layers, and an overlaid layer never draws a legend of its own,
/// whatever its stored settings say. Witness: the `overlay.is_some()` branch
/// of `draw_panel` removed.
#[test]
fn the_ordinary_layer_legend_lists_the_curves_of_the_overlaid_layers() {
    let columns = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("Y2", vec![0.0, 1.0, 2.0]),
    ];
    let build = |top_legend: bool| {
        move |ids: &[NodeId]| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
            top.legend.visible = top_legend;
            top.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
            PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
        }
    };
    for stored in [false, true] {
        let drawn = geometry(&columns, build(stored));
        assert_eq!(drawn.panels[0].legend_entries, 2, "all the layers");
        assert_eq!(drawn.panels[1].legend_entries, 0, "no second legend");
    }
}

/// Two plots side by side, the first with a right axis layer; the legend of
/// the second lists the whole figure. `edit` changes the spec.
fn whole_figure_of(edit: impl Fn(&mut PlotSpec, &[NodeId])) -> DrawnPlot {
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    geometry(&columns, |ids: &[NodeId]| {
        let series = |name: &str| {
            let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
            series.name = name.to_owned();
            series
        };
        let mut first = PanelSpec::at(0, 0);
        first.series = vec![series("one"), series("two")];
        let mut second = PanelSpec::at(0, 1);
        second.series = vec![series("three")];
        let mut axis = PanelSpec::overlay_on(&first, OverlaySpec::new(false, true));
        axis.series = vec![series("four")];
        let mut spec = PlotSpec::empty("Test").with_panels(Panels::new(vec![first, second, axis]));
        spec.set_legend_whole_figure(1, true);
        edit(&mut spec, ids);
        spec
    })
}

/// The curves of each legend line of layer `holder`, as `(layer, rank)`.
fn lines_of(drawn: &DrawnPlot, holder: usize) -> Vec<Vec<(usize, usize)>> {
    drawn
        .panels
        .iter()
        .find(|panel| panel.index == holder)
        .expect("drawn")
        .legend_rows
        .iter()
        .map(|row| row.curves().map(|c| (c.panel, c.index)).collect())
        .collect()
}

/// #775: « Whole figure » lists every plot in the order of the layers and the
/// other legends are not drawn, their own setting untouched. Hidden, it leaves
/// the figure without a legend. Witnesses: no sort by layer; the other pending
/// legends painted too.
#[test]
fn a_whole_figure_legend_is_the_only_one_and_follows_the_layers() {
    let drawn = whole_figure_of(|_, _| {});
    assert_eq!(
        lines_of(&drawn, 1),
        [vec![(0, 0)], vec![(0, 1)], vec![(1, 0)], vec![(2, 0)]]
    );
    assert!(lines_of(&drawn, 0).is_empty() && lines_of(&drawn, 2).is_empty());
    let hidden = whole_figure_of(|spec, _| spec.panels.get_mut(1).unwrap().legend.visible = false);
    assert!(hidden
        .panels
        .iter()
        .all(|panel| panel.legend_rows.is_empty()));
}

/// #775: the plot whose legend lists the figure may have no curve of its own
/// (an empty ordinary layer, drawn): the lines of the other plots are still
/// listed. Witness: a legend without entries not handed over to be merged.
#[test]
fn a_whole_figure_legend_of_a_plot_without_curves_lists_the_others() {
    let drawn = whole_figure_of(|spec, _| {
        spec.panels.get_mut(1).unwrap().series.clear();
    });
    assert_eq!(
        lines_of(&drawn, 1),
        [vec![(0, 0)], vec![(0, 1)], vec![(2, 0)]]
    );
}

/// #775: curves of different plots with the same text and the same line sample
/// share a line; another colour, or the same plot, does not. Witnesses: the
/// look left out of the comparison; the « not the same plot » test removed.
#[test]
fn a_whole_figure_legend_merges_equal_lines_of_different_plots_only() {
    let same = |spec: &mut PlotSpec| {
        for (layer, rank) in [(0, 0), (0, 1), (1, 0), (2, 0)] {
            spec.panels.get_mut(layer).unwrap().series[rank].name = "same".to_owned();
        }
    };
    // The axis layer (2) belongs to the first plot: it never joins its lines.
    let drawn = whole_figure_of(|spec, _| same(spec));
    assert_eq!(
        lines_of(&drawn, 1),
        [vec![(0, 0), (1, 0)], vec![(0, 1)], vec![(2, 0)]]
    );
    let coloured = whole_figure_of(|spec, _| {
        same(spec);
        spec.panels.get_mut(1).unwrap().series[0].line.color = "#123456".to_owned();
    });
    assert_eq!(lines_of(&coloured, 1).len(), 4);
    // One plot per legend: nothing is merged.
    let apart = whole_figure_of(|spec, _| {
        same(spec);
        spec.set_legend_whole_figure(1, false);
    });
    assert_eq!(lines_of(&apart, 0).len(), 3);
    assert_eq!(lines_of(&apart, 1).len(), 1);
}

/// The `(layer, rank)` of each line of the legend of the first layer.
fn legend_addresses(drawn: &DrawnPlot) -> Vec<(usize, usize)> {
    drawn.panels[0]
        .legend_rows
        .iter()
        .map(|row| (row.curve.panel, row.curve.index))
        .collect()
}

/// #771: each line carries the layer that holds its curve and the curve's rank
/// in it, whatever is left out before it. Witnesses: the legend's layer used;
/// the rank taken after the `visible` filter; the addresses filtered apart from
/// the entries.
#[test]
fn a_legend_line_carries_its_curves_own_layer_and_rank() {
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let drawn = geometry(&columns, |ids: &[NodeId]| {
        let series = || SeriesSpec::new_xy(ids[0], ids[1]);
        let mut base = PanelSpec::at(0, 0);
        base.series = vec![series(), series()];
        base.series[1].show_in_legend = false;
        let mut first = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        first.series = vec![series(), series()];
        first.series[0].visible = false;
        let mut second = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        second.series = vec![series(), series()];
        second.series[0].show_in_legend = false;
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, first, second]))
    });
    assert_eq!(legend_addresses(&drawn), [(0, 0), (1, 1), (2, 1)]);
}

/// #771: a legend cut by « … and N more » has as many addresses as lines, the
/// first ones. Witness: the axis layer's curves listed first.
#[test]
fn a_cut_legend_keeps_the_addresses_of_its_first_lines() {
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let drawn = geometry(&columns, |ids: &[NodeId]| {
        let series = || SeriesSpec::new_xy(ids[0], ids[1]);
        let mut base = PanelSpec::at(0, 0);
        base.series = vec![series(), series()];
        let mut right = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        right.series = (0..40).map(|_| series()).collect();
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, right]))
    });
    let lines = legend_addresses(&drawn);
    assert!((3..42).contains(&lines.len()), "cut: {} lines", lines.len());
    let listed = [(0, 0), (0, 1)].into_iter().chain((0..40).map(|r| (1, r)));
    assert_eq!(lines, listed.take(lines.len()).collect::<Vec<_>>());
}

/// #763: the reach of an overlaid axis covers its marks and numbers, like that
/// of an ordinary axis writing the same numbers.
#[test]
fn an_overlaid_axis_reaches_as_far_as_an_ordinary_one() {
    use stokesforge_plot::{OverlaySpec, Panels};
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let drawn = geometry(&columns, |ids: &[NodeId]| {
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        top.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
    });
    let (base, top) = (&drawn.panels[0], &drawn.panels[1]);
    assert_eq!(top.axis_areas.right.reach, base.axis_areas.left.reach);
    assert_eq!(top.axis_areas.top.reach, base.axis_areas.bottom.reach);
}

/// #168: the axes of several overlaid layers stack outward, in layer order,
/// on a common plot area; a layer with no axis shown leaves no empty band.
#[test]
fn the_axes_of_several_overlaid_layers_stack_outward() {
    let columns = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("Y", vec![10.0, 20.0, 30.0]),
        ("X2", vec![400.0, 500.0, 800.0]),
        ("Y2", vec![0.0, 1.0, 2.0]),
        ("X3", vec![5.0, 6.0, 7.0]),
        ("Y3", vec![1.0, 2.0, 3.0]),
        ("X4", vec![50.0, 60.0, 70.0]),
        ("Y4", vec![1.0, 2.0, 3.0]),
    ];
    let build = |axes: Vec<OverlaySpec>| {
        move |ids: &[NodeId]| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            let mut panels = vec![base.clone()];
            for (rank, axes) in axes.iter().copied().enumerate() {
                let mut layer = PanelSpec::overlay_on(&base, axes);
                layer
                    .series
                    .push(SeriesSpec::new_xy(ids[2 + 2 * rank], ids[3 + 2 * rank]));
                panels.push(layer);
            }
            PlotSpec::empty("Test").with_panels(Panels::new(panels))
        }
    };

    let three = geometry(&columns, build(vec![OverlaySpec::SECOND_AXES; 3]));
    assert_eq!(three.panels.len(), 4);
    for layer in &three.panels[1..] {
        assert_eq!(layer.pixel_origin, three.panels[0].pixel_origin);
        assert_eq!(layer.pixel_size, three.panels[0].pixel_size);
    }
    let top: Vec<_> = three.panels[1..]
        .iter()
        .map(|p| (p.axis_areas.top.offset, p.axis_areas.top.size))
        .collect();
    let right: Vec<_> = three.panels[1..]
        .iter()
        .map(|p| (p.axis_areas.right.offset, p.axis_areas.right.size))
        .collect();
    let band = top[0].1;
    assert!(band > 0);
    assert_eq!(top, vec![(0, band), (band, band), (2 * band, band)]);
    assert_eq!(right[1].0, right[0].1, "{right:?}");
    assert!(right[2].0 > right[1].0, "{right:?}");

    // A single overlaid layer: the plot area is taller than under three
    // stories of axes.
    let one = geometry(&columns[..4], build(vec![OverlaySpec::SECOND_AXES]));
    assert!(three.panels[0].pixel_size.1 < one.panels[0].pixel_size.1);

    // The second layer with no axis shown: the third comes against the area.
    let without = geometry(
        &columns,
        build(vec![
            OverlaySpec::SECOND_AXES,
            OverlaySpec::new(false, false),
            OverlaySpec::SECOND_AXES,
        ]),
    );
    assert_eq!(without.panels[1].axis_areas.top.offset, 0);
    assert_eq!(
        without.panels[3].axis_areas.top.offset,
        without.panels[3].axis_areas.top.size
    );
}

/// `AxisSpec::orient` does not change the figure: the drawn framing of an axis
/// is that of its oriented equivalent, whatever the auto, direction and order
/// of the bounds (#344). Witness: the cases are not all at the same framing.
#[test]
fn an_oriented_axis_is_drawn_like_the_original_axis() {
    let bounds = [
        (None, None),
        (Some(1.0), Some(5.0)),
        (Some(5.0), Some(1.0)),
        (Some(3.0), Some(3.0)),
        (Some(2.0), None),
    ];
    let mut framings = Vec::new();
    for auto_range in [true, false] {
        for inverted in [false, true] {
            for (range_min, range_max) in bounds {
                let axis = AxisSpec {
                    auto_range,
                    inverted,
                    range_min,
                    range_max,
                    ..AxisSpec::default()
                };
                let drawn_for = |axis: AxisSpec| {
                    let d = geometry(&[("Y", vec![0.0, 10.0])], |ids| {
                        one_panel(SeriesSpec::new(ids[0]), |p| p.left = axis.clone())
                    });
                    d.y_range()
                };
                let before = drawn_for(axis.clone());
                let after = drawn_for(axis.orient());
                assert_eq!(before, after, "{axis:?}");
                framings.push(format!("{before:?}"));
            }
        }
    }
    framings.sort();
    framings.dedup();
    assert!(framings.len() >= 4, "the witness covers several framings");
}

/// #499 step C: the members of a group on a colour bar leave the ordinary
/// legend, and the rows that remain still designate their own series (the
/// rank list and the drawn entries use one predicate). A member with no value
/// stays listed. Witness: the same figure without the bar lists all four.
#[test]
fn a_colour_bar_replaces_its_groups_entries_and_keeps_the_ranks_of_the_others() {
    use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
    let with_x_prime = |x_prime: Option<f64>| {
        Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![1.0, 2.0, 3.0]),
            ColumnMeta {
                x_prime,
                ..ColumnMeta::default()
            },
        )
        .expect("column")
    };
    let columns = [
        ("X", with_x_prime(None)),
        ("A", with_x_prime(Some(0.0))),
        ("B", with_x_prime(Some(57.0))),
        // In the group, but with no x': no value, so no replacement.
        ("C", with_x_prime(None)),
        // Not in the group.
        ("D", with_x_prime(Some(5.0))),
    ];
    let draw = |bar: bool| {
        geometry_from_columns(&columns, move |ids| {
            let mut panel = PanelSpec::at(0, 0);
            for (index, group) in [Some(1), Some(1), Some(1), None].into_iter().enumerate() {
                let mut series = SeriesSpec::new_xy(ids[0], ids[index + 1]);
                series.group = group;
                panel.series.push(series);
            }
            if bar {
                panel.color_bar = Some(ColorBarSpec {
                    segments: vec![ColorBarSegment::new(1)],
                    ..ColorBarSpec::default()
                });
            }
            PlotSpec::empty("Test").with_panels(panel)
        })
    };
    let without = draw(false);
    assert_eq!(without.panel(0).unwrap().legend_rows.len(), 4);

    let with = draw(true);
    let panel = with.panel(0).unwrap();
    let ranks: Vec<usize> = panel
        .legend_rows
        .iter()
        .map(|row| row.curve.index)
        .collect();
    assert_eq!(
        ranks,
        [2, 3],
        "C (no value) and D remain, with their own rank"
    );
    assert_eq!(panel.legend_entries, 2);
}

// ---- Legend box (#507) -------------------------------------------------

/// A graph of `n` curves, the legend adjusted by `adjust`; returns the frame
/// `(width, height)` and the cells of the entries.
fn legend_box(
    n: usize,
    adjust: impl Fn(&mut stokesforge_plot::LegendSpec) + 'static,
) -> ((u32, u32), Vec<stokesforge_render::DrawnLegendRow>) {
    let mut columns = vec![("X", vec![0.0, 1.0, 2.0])];
    let names = ["A", "B", "C", "D", "E", "F"];
    for name in names.iter().take(n) {
        columns.push((name, vec![10.0, 20.0, 30.0]));
    }
    let drawn = geometry(&columns, move |ids| {
        let mut panel = PanelSpec::at(0, 0);
        for index in 0..n {
            panel
                .series
                .push(SeriesSpec::new_xy(ids[0], ids[index + 1]));
        }
        adjust(&mut panel.legend);
        PlotSpec::empty("Test").with_panels(panel)
    });
    let panel = drawn.panel(0).expect("panel");
    let frame = panel
        .texts
        .iter()
        .find(|text| matches!(text.target, stokesforge_plot::TextTarget::Legend { .. }))
        .expect("legend");
    (frame.size, panel.legend_rows.clone())
}

/// The default legend keeps today's formula: padding 6 around, a row per
/// entry, 4 between rows, a thumbnail of 26 and a gap of 6 before the text.
/// Witness: any default constant that moves changes the height or the width
/// gap with the swatch.
#[test]
fn the_default_legend_box_keeps_todays_formula() {
    let (size, rows) = legend_box(3, |_| {});
    let height = rows[0].height as u32;
    assert_eq!(size.1, 6 * 2 + 3 * height + 2 * 4);
    // A lone column: each cell spans the whole frame.
    assert!(rows.iter().all(|row| row.width == size.0 as f64));
    // Row pitch = row height + the default gap.
    assert_eq!(rows[1].center_y - rows[0].center_y, (height + 4) as f64);
    // The text is placed after the 26 + 6 of the thumbnail: widening the
    // swatch by 24 widens the frame by 24 (a swatch of 50, test below).
    let (wide, _) = legend_box(3, |legend| legend.swatch_length = Some(50.0));
    assert_eq!(wide.0, size.0 + 24);
    assert_eq!(wide.1, size.1);
}

/// 3 entries on 2 columns fill down first (D2): A, B in the first column, C
/// alone in the second, at the height of A. The cells cut the frame in two.
/// Witness: a row-major fill puts B beside A.
#[test]
fn three_entries_on_two_columns_fill_down_first() {
    let (size, rows) = legend_box(3, |legend| legend.columns = 2);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].center_x, rows[1].center_x, "A and B share a column");
    assert!(rows[2].center_x > rows[0].center_x, "C is on the right");
    assert_eq!(rows[2].center_y, rows[0].center_y, "C starts the column");
    assert!(rows[1].center_y > rows[0].center_y);
    assert_eq!(rows[0].width + rows[2].width, size.0 as f64);
    // Two rows, not three.
    let height = rows[0].height as u32;
    assert_eq!(size.1, 6 * 2 + 2 * height + 4);
    // More columns than entries are capped.
    let (_, capped) = legend_box(3, |legend| legend.columns = 9);
    assert_eq!(capped[2].center_y, capped[0].center_y);
    assert_eq!(capped[1].center_y, capped[0].center_y);
}

/// The gaps and the thumbnail move the frame by exactly their share.
/// Witness: a gap not read leaves the size unchanged.
#[test]
fn the_row_and_column_gaps_size_the_frame() {
    let (base, rows) = legend_box(4, |legend| legend.columns = 2);
    let (rowy, _) = legend_box(4, |legend| {
        legend.columns = 2;
        legend.row_gap = Some(10.0);
    });
    assert_eq!(rowy.1, base.1 + 6, "one gap per column of two rows: +6");
    assert_eq!(rowy.0, base.0);
    let (colx, _) = legend_box(4, |legend| {
        legend.columns = 2;
        legend.column_gap = Some(30.0);
    });
    assert_eq!(colx.0, base.0 + 18, "the default column gap is 12");
    assert_eq!(colx.1, base.1);
    assert_eq!(rows.len(), 4);
}

/// A corner legend on several columns grows away from its corner and stays
/// inside the plot area (#507): top right grows left and down.
/// Witness: anchoring the frame by its left edge in the right corners pushes
/// the second column out through the right side.
#[test]
fn a_corner_legend_with_two_columns_stays_inside_the_plot_area() {
    use stokesforge_plot::LegendPosition;
    for position in [
        LegendPosition::TopLeft,
        LegendPosition::TopRight,
        LegendPosition::BottomLeft,
        LegendPosition::BottomRight,
    ] {
        let mut columns = vec![("X", vec![0.0, 1.0, 2.0])];
        let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
        for name in names {
            columns.push((name, vec![10.0, 20.0, 30.0]));
        }
        let drawn = geometry(&columns, move |ids| {
            let mut panel = PanelSpec::at(0, 0);
            for index in 0..8 {
                panel
                    .series
                    .push(SeriesSpec::new_xy(ids[0], ids[index + 1]));
            }
            panel.legend.columns = 2;
            panel.legend.position = position;
            PlotSpec::empty("Test").with_panels(panel)
        });
        let panel = drawn.panel(0).expect("panel");
        let frame = panel
            .texts
            .iter()
            .find(|text| matches!(text.target, stokesforge_plot::TextTarget::Legend { .. }))
            .expect("legend");
        let (ox, oy) = (panel.pixel_origin.0 as f64, panel.pixel_origin.1 as f64);
        let (w, h) = (panel.pixel_size.0 as f64, panel.pixel_size.1 as f64);
        // The cells of the entries are the drawn frame's own measure.
        let rows = &panel.legend_rows;
        let left = rows
            .iter()
            .map(|r| r.center_x - r.width / 2.0)
            .fold(f64::MAX, f64::min);
        let right = rows
            .iter()
            .map(|r| r.center_x + r.width / 2.0)
            .fold(f64::MIN, f64::max);
        assert!(left >= ox, "{position:?}: left edge {left} < {ox}");
        assert!(
            right <= ox + w,
            "{position:?}: right edge {right} > {}",
            ox + w
        );
        let top = rows
            .iter()
            .map(|r| r.center_y - r.height / 2.0)
            .fold(f64::MAX, f64::min);
        let bottom = rows
            .iter()
            .map(|r| r.center_y + r.height / 2.0)
            .fold(f64::MIN, f64::max);
        assert!(top >= oy && bottom <= oy + h, "{position:?}: vertical");
        let _ = frame;
    }
}

/// A graph of `n` curves named by `name(i)`, the legend adjusted by `adjust`;
/// returns the legend frame as (left, top, right, bottom), the plot area the
/// same way, and the drawn panel.
type Box4 = (i32, i32, i32, i32);

fn legend_in_area(
    n: usize,
    name: impl Fn(usize) -> String + 'static,
    adjust: impl Fn(&mut stokesforge_plot::LegendSpec) + 'static,
) -> (Box4, Box4, stokesforge_render::DrawnPanel) {
    let mut columns = vec![("X".to_string(), vec![0.0, 1.0, 2.0])];
    for index in 0..n {
        columns.push((format!("Y{index}"), vec![10.0, 20.0, 30.0]));
    }
    let borrowed: Vec<(&str, Vec<f64>)> = columns
        .iter()
        .map(|(name, values)| (name.as_str(), values.clone()))
        .collect();
    let drawn = geometry(&borrowed, move |ids| {
        let mut panel = PanelSpec::at(0, 0);
        for index in 0..n {
            let mut series = SeriesSpec::new_xy(ids[0], ids[index + 1]);
            series.name = name(index);
            panel.series.push(series);
        }
        adjust(&mut panel.legend);
        PlotSpec::empty("Test").with_panels(panel)
    });
    let panel = drawn.panel(0).expect("panel").clone();
    let text = panel
        .texts
        .iter()
        .find(|text| matches!(text.target, stokesforge_plot::TextTarget::Legend { .. }))
        .expect("legend");
    let left = (text.center.0 - f64::from(text.size.0) / 2.0).round() as i32;
    let top = (text.center.1 - f64::from(text.size.1) / 2.0).round() as i32;
    let frame = (
        left,
        top,
        left + text.size.0 as i32,
        top + text.size.1 as i32,
    );
    let area = (
        panel.pixel_origin.0,
        panel.pixel_origin.1,
        panel.pixel_origin.0 + panel.pixel_size.0 as i32,
        panel.pixel_origin.1 + panel.pixel_size.1 as i32,
    );
    (frame, area, panel)
}

/// #663 (C1): a box wider than the plot area keeps its margin from the area's
/// left edge and leaves through the right one, whatever the corner.
/// Witness: `.max(0)` instead of `.max(margin)` in `legend::draw` (the box
/// then starts at the area's edge).
#[test]
fn a_legend_wider_than_the_plot_area_keeps_its_left_margin_and_overflows_right() {
    use stokesforge_plot::LegendPosition;
    for position in [LegendPosition::TopRight, LegendPosition::BottomRight] {
        let (frame, area, _) = legend_in_area(
            1,
            |_| "W".repeat(120),
            move |legend| legend.position = position,
        );
        assert!(frame.2 - frame.0 > area.2 - area.0, "wider than the area");
        assert_eq!(frame.0, area.0 + 8, "{position:?}: left margin kept");
        assert!(frame.2 > area.2, "{position:?}: overflows on the right");
    }
}

/// #663 (C2): a box taller than the plot area lists only the rows that fit,
/// then the « … and N more » line, and stays inside the area. Witness: no
/// height cap in `legend::draw` (all 24 rows are listed, the frame leaves).
#[test]
fn a_legend_taller_than_the_plot_area_lists_what_fits_then_the_more_line() {
    let (frame, area, panel) = legend_in_area(30, |i| format!("Curve {i}"), |_| {});
    let shown = panel.legend_rows.len();
    assert!((1..24).contains(&shown), "cut: {shown} rows");
    assert_eq!(panel.legend_entries, shown);
    assert!(
        frame.1 >= area.1 + 8 && frame.3 <= area.3 - 8,
        "{frame:?} inside {area:?}"
    );
    // The cut keeps the more line: the frame is one row taller than the rows.
    let row = panel.legend_rows[0].height as i32;
    assert_eq!(
        frame.3 - frame.1,
        12 + (shown as i32 + 1) * row + shown as i32 * 4
    );
    // And one more row would not have fitted.
    assert!(frame.3 - frame.1 + row + 4 > area.3 - area.1 - 16);
}

/// #663 (C2): more columns bring the entries back: the rows that fit are
/// counted per column. Witness: `per_column` taken from `div_ceil` alone (the
/// two columns then list the same rows as before the cut, overflowing).
#[test]
fn more_columns_list_more_entries_in_a_short_area() {
    // A large row gap leaves room for a few rows only.
    let tall = |l: &mut stokesforge_plot::LegendSpec| l.row_gap = Some(30.0);
    let (_, _, one) = legend_in_area(20, |i| format!("C{i}"), tall);
    let (frame, area, two) = legend_in_area(
        20,
        |i| format!("C{i}"),
        move |l| {
            tall(l);
            l.columns = 2;
        },
    );
    let rows_one = one.legend_rows.len();
    assert!(rows_one < 20);
    assert_eq!(
        two.legend_rows.len(),
        rows_one * 2,
        "two columns of the same height"
    );
    assert!(frame.3 <= area.3 - 8);
}

/// #663 (C2): an area shorter than one row (a huge font) still draws one entry
/// and the more line, at the margin. Witness: allowing zero entries (the rows are empty).
#[test]
fn a_very_short_area_still_shows_one_entry_and_the_more_line() {
    let columns = [
        ("X", vec![0.0, 1.0, 2.0]),
        ("A", vec![1.0, 2.0, 3.0]),
        ("B", vec![1.0, 2.0, 3.0]),
    ];
    let build = |ids: &[NodeId]| {
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        panel.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
        // One row is taller than the whole plot area.
        panel.legend.font.size = Some(300.0);
        PlotSpec::empty("Test").with_panels(panel)
    };
    let drawn = geometry(&columns, build);
    let panel = drawn.panel(0).expect("panel");
    assert_eq!(panel.legend_rows.len(), 1);
    let text = panel
        .texts
        .iter()
        .find(|t| matches!(t.target, stokesforge_plot::TextTarget::Legend { .. }))
        .expect("legend");
    let top = (text.center.1 - f64::from(text.size.1) / 2.0).round() as i32;
    assert_eq!(top, panel.pixel_origin.1 + 8, "at the margin");
}

/// #663 (D1): a dragged legend sits from its corner of the frame, positive
/// inward, grows away from the corner, and can be dropped outside the frame.
/// Witness: the offset read from the wrong corner, or passed through the
/// data projection.
#[test]
fn a_dragged_legend_is_placed_from_its_corner_and_grows_away_from_it() {
    use stokesforge_plot::{LegendOffset, LegendPosition};
    for (corner, dx, dy) in [
        (LegendPosition::TopRight, 10.0, 20.0),
        (LegendPosition::TopLeft, 10.0, 20.0),
        (LegendPosition::BottomRight, 10.0, 20.0),
        (LegendPosition::BottomLeft, 10.0, 20.0),
        (LegendPosition::TopRight, -30.0, -15.0),
    ] {
        let place = move |l: &mut stokesforge_plot::LegendSpec| {
            l.offset = Some(LegendOffset {
                corner,
                x: dx,
                y: dy,
            });
        };
        let (frame, area, _) = legend_in_area(2, |i| format!("Curve {i}"), place);
        let (dx, dy) = (dx as i32, dy as i32);
        match corner {
            LegendPosition::TopLeft | LegendPosition::BottomLeft => {
                assert_eq!(frame.0, area.0 + dx, "{corner:?}")
            }
            _ => assert_eq!(frame.2, area.2 - dx, "{corner:?}"),
        }
        match corner {
            LegendPosition::TopLeft | LegendPosition::TopRight => {
                assert_eq!(frame.1, area.1 + dy, "{corner:?}")
            }
            _ => assert_eq!(frame.3, area.3 - dy, "{corner:?}"),
        }
        // A longer name moves only the edge away from the corner.
        let (longer, _, _) = legend_in_area(2, |i| format!("Curve with a long name {i}"), place);
        match corner {
            LegendPosition::TopLeft | LegendPosition::BottomLeft => {
                assert_eq!((longer.0, longer.2 > frame.2), (frame.0, true))
            }
            _ => assert_eq!((longer.2, longer.0 < frame.0), (frame.2, true)),
        }
    }
}

/// #663 (invariant 10): a non-finite offset in a file is drawn at the corner.
/// Witness: no `is_finite` check (the box lands on a nonsense pixel).
#[test]
fn a_non_finite_legend_offset_is_drawn_at_the_corner() {
    use stokesforge_plot::{LegendOffset, LegendPosition};
    let (plain, _, _) = legend_in_area(2, |i| format!("Curve {i}"), |_| {});
    let (broken, _, _) = legend_in_area(
        2,
        |i| format!("Curve {i}"),
        |l| {
            l.offset = Some(LegendOffset {
                corner: LegendPosition::BottomLeft,
                x: f64::NAN,
                y: 3.0,
            })
        },
    );
    assert_eq!(plain, broken);
}

/// The drawn geometry of a LineScatter series of `ys` with symbol density
/// `every` (#547); the abscissa is the row index.
fn thinned_series(ys: Vec<f64>, every: u32) -> stokesforge_render::series_selection::DrawnSeries {
    use stokesforge_plot::{PlotType, SymbolEvery};
    let xs: Vec<f64> = (0..ys.len()).map(|i| i as f64).collect();
    let drawn = geometry(&[("X", xs), ("Y", ys)], |ids| {
        let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
        series.plot_type = PlotType::LineScatter;
        series.symbol.every = SymbolEvery::new(every).expect("non-zero");
        one_panel(series, |_| {})
    });
    drawn.panels[0].series_geometry[0].clone()
}

#[test]
fn a_symbol_density_thins_the_symbols_and_not_the_line() {
    let ys: Vec<f64> = (0..10).map(|i| f64::from(i * i)).collect();
    let all = thinned_series(ys.clone(), 1);
    let thin = thinned_series(ys, 3);
    assert_eq!(all.points.len(), 10, "density 1: every point");
    assert_eq!(thin.points.len(), 4, "rows 0, 3, 6, 9");
    let expected: Vec<_> = [0, 3, 6, 9].iter().map(|&i| all.points[i]).collect();
    assert_eq!(thin.points, expected, "the same pixels as density 1");
    assert_eq!(thin.paths, all.paths, "the line goes through every point");
}

#[test]
fn a_density_larger_than_the_rows_draws_only_the_first_symbol() {
    let thin = thinned_series(vec![1.0, 2.0, 3.0], 50);
    let all = thinned_series(vec![1.0, 2.0, 3.0], 1);
    assert_eq!(thin.points, vec![all.points[0]]);
}

#[test]
fn an_empty_row_counts_and_does_not_shift_the_later_symbols() {
    let ys = vec![1.0, f64::NAN, 3.0, 4.0, 5.0, 6.0];
    let thin = thinned_series(ys.clone(), 2);
    let all = thinned_series(ys, 1);
    assert_eq!(all.points.len(), 5);
    // Rows 0, 2, 4 carry a symbol: points 0, 1, 3 of the plotted ones.
    let expected = vec![all.points[0], all.points[1], all.points[3]];
    assert_eq!(thin.points, expected);
}

// -- the scales with a pole or a fraction domain (#656) ----------------------

/// A reciprocal axis frames one side of 0: the positive one when the data
/// reaches it. The data across the pole is hidden (invariant 10), it does not
/// stretch the axis through infinity.
#[test]
fn a_reciprocal_axis_frames_the_positive_side_only() {
    use stokesforge_plot::AxisScale;
    let ys = vec![-5.0, -2.0, 0.5, 2.0, 10.0];
    let drawn = geometry(&[("Y", ys.clone())], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left.scale = AxisScale::Reciprocal;
        })
    });
    let (low, high) = drawn.y_range();
    assert!(low > 0.0 && high > low, "{low}..{high}");
    assert!(low <= 0.5 && high >= 10.0, "the positive data is framed");
    // The analysis preview frames the same way.
    let axis = AxisSpec {
        scale: AxisScale::Reciprocal,
        ..AxisSpec::default()
    };
    let preview = stokesforge_render::axis_frame(
        &ys,
        &axis,
        stokesforge_render::AxisRole::Vertical,
        stokesforge_render::AutoMargins::default(),
    );
    assert!(
        (preview.0 - low).abs() < 1e-9 * low.abs().max(1.0),
        "{preview:?}"
    );
    assert!(
        (preview.1 - high).abs() < 1e-9 * high.abs().max(1.0),
        "{preview:?}"
    );
}

/// With data only on the negative side, that side is the one framed.
#[test]
fn a_reciprocal_axis_with_negative_data_frames_the_negative_side() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(&[("Y", vec![-8.0, -2.0, -0.5])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left.scale = AxisScale::Reciprocal;
        })
    });
    let (low, high) = drawn.y_range();
    assert!(high < 0.0 && low < high, "{low}..{high}");
}

/// A typed range across 0 cannot be drawn: it gives way to the data (as an
/// impossible range on a log axis does).
#[test]
fn a_range_across_the_pole_falls_back_to_the_data() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(&[("Y", vec![0.5, 2.0, 10.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left = AxisSpec {
                scale: AxisScale::Reciprocal,
                auto_range: false,
                range_min: Some(-1.0),
                range_max: Some(5.0),
                ..AxisSpec::default()
            };
        })
    });
    let (low, high) = drawn.y_range();
    assert!(low > 0.0 && high > low, "{low}..{high}");
}

/// An Offset Reciprocal axis keeps the side where x + offset is positive.
#[test]
fn an_offset_reciprocal_axis_keeps_the_side_above_minus_the_offset() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(&[("Y", vec![-300.0, -100.0, 0.0, 100.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left.scale = AxisScale::OffsetReciprocal;
            panel.left.scale_offset = 273.15;
        })
    });
    let (low, high) = drawn.y_range();
    assert!(low > -273.15, "{low}");
    assert!(high >= 100.0 && low <= -100.0, "{low}..{high}");
}

/// A fraction axis never frames 0 or 1, whatever the data and the margins.
#[test]
fn a_fraction_axis_never_frames_0_or_1() {
    use stokesforge_plot::AxisScale;
    for scale in [AxisScale::Probability, AxisScale::Probit, AxisScale::Logit] {
        for ys in [
            vec![0.001, 0.5, 0.999],
            vec![0.9999999, 0.99999999],
            vec![0.3],
            vec![1e-12, 0.2],
        ] {
            let drawn = geometry(&[("Y", ys.clone())], |ids| {
                one_panel(SeriesSpec::new(ids[0]), |panel| {
                    panel.left.scale = scale;
                })
            });
            let (low, high) = drawn.y_range();
            assert!(
                low > 0.0 && high < 1.0 && low < high,
                "{scale:?} {ys:?}: {low}..{high}"
            );
        }
    }
}

/// What is outside the open interval (0, 1) is left out of the framing.
#[test]
fn values_outside_the_fraction_domain_do_not_frame_the_axis() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(&[("Y", vec![-3.0, 0.0, 0.2, 0.4, 1.0, 7.0])], |ids| {
        one_panel(SeriesSpec::new(ids[0]), |panel| {
            panel.left.scale = AxisScale::Probability;
        })
    });
    let (low, high) = drawn.y_range();
    assert!(
        low > 0.0 && low <= 0.2 && (0.4..1.0).contains(&high),
        "{low}..{high}"
    );
}

// -- reference lines (#665) ---------------------------------------------------

/// The reference lines among the strokes: two points, one coordinate shared
/// (horizontal or vertical), the half-faded ink of the scale. The series is a
/// longer polyline and the mesh and ticks are opaque or much fainter.
fn reference_strokes(strokes: &[Stroke]) -> Vec<(usize, Stroke)> {
    strokes
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, s)| (s.color.3 - 0.5).abs() < 1e-9 && s.points.len() == 2 && s.width == 1)
        .collect()
}

/// A Y-axis figure: three points so the data frames -0.x..x, with `axis`
/// applied to the left axis and the lines set on it.
fn with_left_lines(ys: Vec<f64>, edit: impl Fn(&mut AxisSpec)) -> (DrawnPlot, Vec<Stroke>) {
    geometry_with_strokes(&[("X", vec![0.0, 1.0, 2.0]), ("Y", ys)], move |ids| {
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        edit(&mut panel.left);
        PlotSpec::empty("Test").with_panels(panel)
    })
}

fn lines(values: &[f64]) -> Vec<stokesforge_plot::ReferenceLine> {
    values
        .iter()
        .map(|&v| stokesforge_plot::ReferenceLine::new(v))
        .collect()
}

/// Y -1..1 and a line at 0: one horizontal stroke across the frame, at the
/// pixel of 0. Witness: the draw skipped.
#[test]
fn a_reference_line_at_zero_crosses_the_plot_area_at_its_pixel() {
    let (drawn, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |axis| {
        axis.auto_range = false;
        axis.range_min = Some(-1.0);
        axis.range_max = Some(1.0);
        axis.reference_lines = lines(&[0.0]);
    });
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1, "{strokes:#?}");
    let stroke = &found[0].1;
    let (x0, y0) = drawn.panels[0].pixel_origin;
    let (w, h) = drawn.panels[0].pixel_size;
    assert_eq!(stroke.points[0].1, stroke.points[1].1, "horizontal");
    assert_eq!(stroke.points[0].0, x0);
    assert_eq!(stroke.points[1].0, x0 + w as i32);
    let middle = y0 + h as i32 / 2;
    assert!(
        (stroke.points[0].1 - middle).abs() <= 1,
        "{stroke:?} {middle}"
    );
}

/// #686: each line takes its own colour and dash. The first is out of range,
/// so only the red dashes of the second are drawn, as picked (not faded).
/// Witness: the styles paired with the positions by index.
#[test]
fn a_picked_colour_and_dash_belong_to_their_own_line() {
    let (_, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |axis| {
        axis.auto_range = false;
        axis.range_min = Some(-1.0);
        axis.range_max = Some(1.0);
        axis.reference_lines = lines(&[5.0, 0.0]);
        axis.reference_lines[1].color = "#ff0000".to_string();
        axis.reference_lines[1].style = stokesforge_plot::LineStyle::Dash;
    });
    let red: Vec<&Stroke> = strokes
        .iter()
        .filter(|s| s.color == (255, 0, 0, 1.0))
        .collect();
    assert!(red.len() > 1, "dashes: {strokes:#?}");
    assert!(red.iter().all(|s| s.points[0].1 == red[0].points[0].1));
    assert!(reference_strokes(&strokes).is_empty(), "nothing faded");
}

/// #686: an automatic line is the one stroke it was, in the faded ink of the
/// axis.
#[test]
fn an_automatic_reference_line_is_one_faded_stroke() {
    let (_, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |axis| {
        axis.tick_color = "#336699".to_string();
        axis.reference_lines = lines(&[0.0]);
    });
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1, "{strokes:#?}");
    assert_eq!(found[0].1.color, (0x33, 0x66, 0x99, 0.5));
}

/// #686: a dashed line with no picked colour: several strokes, all in the faded
/// ink of the axis. Witness: the fade applied in the solid branch only.
#[test]
fn an_automatic_dashed_reference_line_is_faded_on_every_dash() {
    let draw = |style| {
        with_left_lines(vec![-1.0, 0.0, 1.0], move |axis| {
            axis.auto_range = false;
            axis.range_min = Some(-1.0);
            axis.range_max = Some(1.0);
            axis.tick_color = "#336699".to_string();
            axis.reference_lines = lines(&[0.0]);
            axis.reference_lines[0].style = style;
        })
    };
    let y = reference_strokes(&draw(stokesforge_plot::LineStyle::Solid).1)[0]
        .1
        .points[0]
        .1;
    let (drawn, strokes) = draw(stokesforge_plot::LineStyle::Dash);
    let x0 = drawn.panels[0].pixel_origin.0;
    // Everything in the axis ink along the line, ticks (outside the frame) apart.
    let dashes: Vec<&Stroke> = strokes
        .iter()
        .filter(|s| (s.color.0, s.color.1, s.color.2) == (0x33, 0x66, 0x99))
        .filter(|s| s.points.iter().all(|p| p.1 == y && p.0 >= x0))
        .collect();
    assert!(dashes.len() > 1, "dashes: {strokes:#?}");
    assert!(dashes.iter().all(|s| s.color.3 == 0.5), "{dashes:#?}");
}

/// A non-zero value works: 2.5 on 0..10 sits a quarter of the way up.
/// Witness: the value ignored (always 0).
#[test]
fn a_reference_line_at_a_value_sits_at_that_value() {
    let (drawn, strokes) = with_left_lines(vec![0.0, 5.0, 10.0], |axis| {
        axis.auto_range = false;
        axis.range_min = Some(0.0);
        axis.range_max = Some(10.0);
        axis.reference_lines = lines(&[2.5]);
    });
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1);
    let (_, y0) = drawn.panels[0].pixel_origin;
    let h = drawn.panels[0].pixel_size.1 as f64;
    let expected = y0 as f64 + h * 0.75;
    assert!((found[0].1.points[0].1 as f64 - expected).abs() <= 1.0);
}

/// A line outside the visible range, or on its edge, is not drawn. Witness:
/// the in-range check dropped.
#[test]
fn a_reference_line_outside_the_visible_range_is_not_drawn() {
    for value in [0.0, 5.0, 1.0] {
        let (_, strokes) = with_left_lines(vec![1.0, 3.0, 5.0], |axis| {
            axis.auto_range = false;
            axis.range_min = Some(1.0);
            axis.range_max = Some(5.0);
            axis.reference_lines = lines(&[value]);
        });
        assert!(reference_strokes(&strokes).is_empty(), "{value}");
    }
    // Zero never stretches the automatic framing.
    let (drawn, strokes) = with_left_lines(vec![1.0, 3.0, 5.0], |axis| {
        axis.reference_lines = lines(&[0.0]);
    });
    assert!(drawn.y_range().0 > 0.0, "{:?}", drawn.y_range());
    assert!(reference_strokes(&strokes).is_empty());
}

/// Non-finite values never panic and are not drawn.
#[test]
fn a_non_finite_reference_line_is_not_drawn() {
    let (_, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |axis| {
        axis.reference_lines = lines(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
    });
    assert!(reference_strokes(&strokes).is_empty());
}

/// A value off the scale is not drawn; Offset Reciprocal places 0 (0 degrees C
/// on a 1/(T + 273.15) axis). Witness: the domain ignored.
#[test]
fn a_reference_line_follows_the_domain_of_the_scale() {
    use stokesforge_plot::AxisScale;
    for scale in [
        AxisScale::Log,
        AxisScale::Ln,
        AxisScale::Log2,
        AxisScale::Reciprocal,
        AxisScale::Probability,
        AxisScale::Probit,
        AxisScale::Logit,
    ] {
        let (_, strokes) = with_left_lines(vec![0.2, 0.5, 0.8], |axis| {
            axis.scale = scale;
            axis.reference_lines = lines(&[0.0]);
        });
        assert!(reference_strokes(&strokes).is_empty(), "{scale:?}");
    }
    let (_, strokes) = with_left_lines(vec![-20.0, 25.0, 100.0], |axis| {
        axis.scale = AxisScale::OffsetReciprocal;
        axis.scale_offset = 273.15;
        axis.reference_lines = lines(&[0.0]);
    });
    assert_eq!(reference_strokes(&strokes).len(), 1);
    // A value the scale accepts is drawn on a log axis.
    let (_, strokes) = with_left_lines(vec![1.0, 10.0, 100.0], |axis| {
        axis.scale = AxisScale::Log;
        axis.reference_lines = lines(&[10.0]);
    });
    assert_eq!(reference_strokes(&strokes).len(), 1);
}

/// An inverted axis still draws the line. Witness: the bounds used unordered.
#[test]
fn a_reference_line_on_an_inverted_axis_is_drawn() {
    let (_, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |axis| {
        axis.auto_range = false;
        axis.range_min = Some(1.0);
        axis.range_max = Some(-1.0);
        axis.reference_lines = lines(&[0.0]);
    });
    assert_eq!(reference_strokes(&strokes).len(), 1, "{strokes:#?}");
}

/// The bottom axis draws a vertical line.
#[test]
fn a_bottom_reference_line_is_vertical() {
    let (drawn, strokes) = geometry_with_strokes(
        &[("X", vec![0.0, 5.0, 10.0]), ("Y", vec![0.0, 1.0, 2.0])],
        |ids| {
            let mut panel = PanelSpec::at(0, 0);
            panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            panel.bottom.auto_range = false;
            panel.bottom.range_min = Some(0.0);
            panel.bottom.range_max = Some(10.0);
            panel.bottom.reference_lines = lines(&[5.0]);
            PlotSpec::empty("Test").with_panels(panel)
        },
    );
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1);
    let s = &found[0].1;
    assert_eq!(s.points[0].0, s.points[1].0);
    let (x0, _) = drawn.panels[0].pixel_origin;
    let w = drawn.panels[0].pixel_size.0 as i32;
    assert!((s.points[0].0 - (x0 + w / 2)).abs() <= 1);
}

/// A right axis layer maps its reference lines through its own range, not the
/// range of the layer it covers. Witness: the base range used.
#[test]
fn a_right_reference_line_uses_the_right_range() {
    let (drawn, strokes) = geometry_with_strokes(
        &[
            ("X", vec![0.0, 1.0, 2.0]),
            ("Y", vec![0.0, 5.0, 10.0]),
            ("Y2", vec![-100.0, 0.0, 300.0]),
        ],
        |ids| {
            let mut panel = PanelSpec::at(0, 0);
            panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            panel.left.auto_range = false;
            panel.left.range_min = Some(0.0);
            panel.left.range_max = Some(10.0);
            let mut right = PanelSpec::overlay_on(&panel, OverlaySpec::new(false, true));
            right.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
            right.left.auto_range = false;
            right.left.range_min = Some(-100.0);
            right.left.range_max = Some(300.0);
            right.left.reference_lines = lines(&[0.0]);
            PlotSpec::empty("Test").with_panels(Panels::new(vec![panel, right]))
        },
    );
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1, "{strokes:#?}");
    let (_, y0) = drawn.panels[0].pixel_origin;
    let h = drawn.panels[0].pixel_size.1 as f64;
    // 0 is a quarter of the way up the right range -100..300.
    let expected = y0 as f64 + h * 0.75;
    assert!((found[0].1.points[0].1 as f64 - expected).abs() <= 1.0);
}

/// Mirror axes have no list and draw nothing.
#[test]
fn a_mirror_or_an_inactive_axis_draws_no_reference_line() {
    let (_, strokes) = with_left_lines(vec![-1.0, 0.0, 1.0], |_| {});
    assert!(reference_strokes(&strokes).is_empty());
    let (_, strokes) = geometry_with_strokes(
        &[("X", vec![0.0, 1.0, 2.0]), ("Y", vec![-1.0, 0.0, 1.0])],
        |ids| {
            let mut panel = PanelSpec::at(0, 0);
            panel.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            panel.top.reference_lines = lines(&[0.0]);
            panel.right.reference_lines = lines(&[0.0]);
            PlotSpec::empty("Test").with_panels(panel)
        },
    );
    assert!(reference_strokes(&strokes).is_empty());
}

/// An added layer with its own axes draws its lines at its own ranges.
#[test]
fn an_overlaid_layers_own_axes_draw_their_reference_lines() {
    let (drawn, strokes) = geometry_with_strokes(
        &[
            ("X", vec![0.0, 1.0, 2.0]),
            ("Y", vec![4.0, 5.0, 6.0]),
            ("Y2", vec![0.0, 0.5, 1.0]),
        ],
        |ids| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
            top.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
            top.left.auto_range = false;
            top.left.range_min = Some(-1.0);
            top.left.range_max = Some(1.0);
            top.left.reference_lines = lines(&[0.0]);
            PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
        },
    );
    let found = reference_strokes(&strokes);
    assert_eq!(found.len(), 1, "{strokes:#?}");
    let (_, y0) = drawn.panels[0].pixel_origin;
    let h = drawn.panels[0].pixel_size.1 as i32;
    assert!((found[0].1.points[0].1 - (y0 + h / 2)).abs() <= 1);
}

/// The line is drawn before the series (under the curves).
/// Witness: the draw moved after the series.
#[test]
fn a_reference_line_is_drawn_before_the_series() {
    let (_, strokes) = with_left_lines(vec![-1.0, 1.0, -1.0], |axis| {
        axis.reference_lines = lines(&[0.0]);
    });
    let line = reference_strokes(&strokes);
    assert_eq!(line.len(), 1);
    let series = strokes
        .iter()
        .position(|s| s.points.len() >= 3 && s.color.3 > 0.9 && s.color.3 <= 1.0)
        .expect("the series polyline");
    assert!(line[0].0 < series, "{} vs {series}", line[0].0);
}

/// #684: a finite value the scale cannot place is counted as hidden, per
/// panel and in the total. Witness: counting the accepted values instead, or
/// the `NaN` too.
#[test]
fn the_points_a_scale_refuses_are_counted() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(
        &[("X", vec![0.5, 2.0, 20.0]), ("Y", vec![1.0, 2.0, 3.0])],
        |ids| {
            one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
                panel.bottom.scale = AxisScale::Probit;
            })
        },
    );
    let hidden = drawn.panels[0].hidden_points;
    assert_eq!(hidden.total, 2);
    assert_eq!((hidden.bottom, hidden.left), (2, 0));
    assert_eq!(drawn.hidden_points, 2);
    // The "of M": every point had a finite value to place on each axis.
    assert_eq!((hidden.of_bottom, hidden.of_left), (3, 3));
}

/// Witness: counting a `NaN` as hidden (the point is no value, not out of the
/// domain).
#[test]
fn a_missing_value_is_not_a_hidden_point() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(
        &[("X", vec![f64::NAN, 0.5]), ("Y", vec![1.0, 2.0])],
        |ids| {
            one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
                panel.bottom.scale = AxisScale::Probit;
            })
        },
    );
    assert_eq!(drawn.hidden_points, 0);
    assert_eq!(drawn.panels[0].hidden_points.total, 0);
}

/// A point refused by both axes is one hidden point, and each axis sees it.
/// Witness: adding the X and Y counts into the total.
#[test]
fn a_point_hidden_by_both_axes_counts_once() {
    use stokesforge_plot::AxisScale;
    let drawn = geometry(
        &[("X", vec![-1.0, 1.0, 2.0]), ("Y", vec![-1.0, 1.0, 2.0])],
        |ids| {
            one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
                panel.bottom.scale = AxisScale::Log;
                panel.left.scale = AxisScale::Log;
            })
        },
    );
    let hidden = drawn.panels[0].hidden_points;
    assert_eq!(hidden.total, 1);
    assert_eq!((hidden.bottom, hidden.left), (1, 1));
}

/// A superimposed layer whose X axis is linked to the covered layer's is
/// counted on the covered layer's scale. Witness: preparing it on the base's
/// own scale (here linear: nothing hidden).
#[test]
fn an_overlaid_layer_is_counted_on_the_scale_it_is_drawn_on() {
    use stokesforge_plot::{AxisScale, OverlaySpec, Panels};
    let drawn = geometry(
        &[
            ("X", vec![0.2, 0.5]),
            ("Y", vec![1.0, 2.0]),
            ("X2", vec![0.3, 5.0, 9.0]),
            ("Y2", vec![1.0, 2.0, 3.0]),
        ],
        |ids| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            base.bottom.scale = AxisScale::Probit;
            // Neither axis of the layer is its own: it follows the base.
            let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(false, false));
            top.series.push(SeriesSpec::new_xy(ids[2], ids[3]));
            top.bottom.scale = AxisScale::Linear;
            PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
        },
    );
    assert_eq!(drawn.panels[0].hidden_points.total, 0);
    assert_eq!(drawn.panels[1].hidden_points.total, 2);
    assert_eq!(drawn.hidden_points, 2);
}

/// A histogram counts its values, not its bins. Witness: counting the bins
/// dropped.
#[test]
fn a_histogram_counts_the_values_a_log_axis_refuses() {
    use stokesforge_plot::{AxisScale, PlotType};
    let drawn = geometry(&[("Y", vec![-2.0, -1.0, 0.0, 1.0, 10.0, 100.0])], |ids| {
        let mut series = SeriesSpec::new(ids[0]);
        series.plot_type = PlotType::Histogram;
        one_panel(series, |panel| {
            panel.bottom.scale = AxisScale::Log;
        })
    });
    assert_eq!(drawn.panels[0].hidden_points.total, 3);
    assert_eq!(drawn.panels[0].hidden_points.bottom, 3);
}

/// #684: on a reciprocal axis the side of the pole that is not shown is hidden
/// too, whether the range is Auto, frozen or typed (a range lies on one side of
/// the pole); a point beyond a typed range on the shown side is not. Witness:
/// not counting the far side (0 instead of 2), counting the point beyond the
/// typed range (3 instead of 2), or reading the side from the data when the
/// range is typed.
#[test]
fn the_far_side_of_a_reciprocal_pole_is_counted_whatever_the_range() {
    use stokesforge_plot::AxisScale;
    let columns = [
        ("X", vec![-5.0, -1.0, 1.0, 5.0, 50.0]),
        ("Y", vec![1.0, 2.0, 3.0, 4.0, 5.0]),
    ];
    let auto = geometry(&columns, |ids| {
        one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
            panel.bottom.scale = AxisScale::Reciprocal;
        })
    });
    let hidden = auto.panels[0].hidden_points;
    assert_eq!((hidden.total, hidden.bottom, hidden.left), (2, 2, 0));

    // Typed on the positive side, with 50 beyond it: only the pole counts.
    let typed = geometry(&columns, |ids| {
        one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
            panel.bottom.scale = AxisScale::Reciprocal;
            panel.bottom.auto_range = false;
            panel.bottom.range_min = Some(0.5);
            panel.bottom.range_max = Some(10.0);
        })
    });
    assert_eq!(typed.hidden_points, 2);

    // Typed on the negative side: the positive points are across the pole.
    let negative = geometry(&columns, |ids| {
        one_panel(SeriesSpec::new_xy(ids[0], ids[1]), |panel| {
            panel.bottom.scale = AxisScale::Reciprocal;
            panel.bottom.auto_range = false;
            panel.bottom.range_min = Some(-10.0);
            panel.bottom.range_max = Some(-0.5);
        })
    });
    assert_eq!(negative.hidden_points, 3);
}

// ---------------------------------------------------------------------------
// #690: what lies outside the plot area is left out, whatever the scale.
// ---------------------------------------------------------------------------

/// The default series color, as the backend receives it.
const SERIES_RGB: (u8, u8, u8) = (0x4c, 0x78, 0xa8);

/// What a drawing sent to the backend, for a one-panel figure.
struct Painted {
    drawn: DrawnPlot,
    strokes: Vec<Stroke>,
    shapes: Vec<Shape>,
}

impl Painted {
    /// Centres of the filled series-colored circles.
    fn circles(&self) -> Vec<(i32, i32)> {
        self.shapes
            .iter()
            .filter_map(|s| match *s {
                Shape::Circle(c, rgb, true) if rgb == SERIES_RGB => Some(c),
                _ => None,
            })
            .collect()
    }

    /// Filled series-colored rectangles.
    fn rects(&self) -> Vec<((i32, i32), (i32, i32))> {
        self.shapes
            .iter()
            .filter_map(|s| match *s {
                Shape::Rect(a, b, rgb, true) if rgb == SERIES_RGB => Some((a, b)),
                _ => None,
            })
            .collect()
    }

    /// The series-colored paths (line, whiskers, caps).
    fn series_strokes(&self) -> Vec<&Stroke> {
        self.strokes
            .iter()
            .filter(|s| (s.color.0, s.color.1, s.color.2) == SERIES_RGB)
            .collect()
    }

    /// Top-left and bottom-right of the first panel's plot area.
    fn area(&self) -> ((i32, i32), (i32, i32)) {
        let p = &self.drawn.panels[0];
        (
            p.pixel_origin,
            (
                p.pixel_origin.0 + p.pixel_size.0 as i32,
                p.pixel_origin.1 + p.pixel_size.1 as i32,
            ),
        )
    }
}

/// Draws a spec on columns, recording the paths, circles and rectangles.
fn painted(columns: &[(&str, Vec<f64>)], build: impl Fn(&[NodeId]) -> PlotSpec) -> Painted {
    let mut project = Project::new("Geometry").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let ids: Vec<NodeId> = columns
        .iter()
        .map(|(name, values)| {
            let column = Column::from_block(
                ColumnType::Numeric,
                ValueBlock::Float(values.clone()),
                ColumnMeta::default(),
            )
            .expect("column");
            project
                .add_column(sheet, None, Some(name), column)
                .expect("added")
        })
        .collect();
    let spec = build(&ids);
    let plot = resolve_spec(project.tree(), &spec);
    let strokes = Rc::new(RefCell::new(Vec::new()));
    let shapes = Rc::new(RefCell::new(Vec::new()));
    let backend = Mute {
        size: (640, 480),
        measurer: TextMeasurer::default(),
        strokes: Some(Rc::clone(&strokes)),
        shapes: Some(Rc::clone(&shapes)),
    };
    let drawn = pipeline::draw(backend, &plot).expect("drawing");
    let strokes = strokes.borrow().clone();
    let shapes = shapes.borrow().clone();
    Painted {
        drawn,
        strokes,
        shapes,
    }
}

/// A series without a legend entry (the thumbnail would add a circle).
fn bare_series(x: NodeId, y: NodeId) -> SeriesSpec {
    let mut series = SeriesSpec::new_xy(x, y);
    series.show_in_legend = false;
    series
}

fn fix_range(axis: &mut AxisSpec, from: f64, to: f64) {
    axis.auto_range = false;
    axis.range_min = Some(from);
    axis.range_max = Some(to);
}

/// A scatter on a left axis of the given scale whose range ends below the
/// data: no symbol is painted on or above the top edge, and exactly the
/// points inside are painted. Witness: painting `mapped` unfiltered
/// (`pipeline::paint_series`) piles the others up on the edge.
#[test]
fn symbols_beyond_the_range_are_left_out_on_every_scale() {
    use stokesforge_plot::{AxisScale, PlotType};
    // (scale, offset, ys, from, to, points inside)
    let cases: [(AxisScale, f64, Vec<f64>, f64, f64, usize); 9] = [
        (
            AxisScale::Linear,
            0.0,
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            0.0,
            5.5,
            5,
        ),
        (
            AxisScale::Probability,
            0.0,
            vec![0.1, 0.3, 0.5, 0.7, 0.9, 0.95],
            0.05,
            0.8,
            4,
        ),
        (
            AxisScale::Probit,
            0.0,
            vec![0.1, 0.3, 0.5, 0.7, 0.9, 0.95],
            0.05,
            0.8,
            4,
        ),
        (
            AxisScale::Logit,
            0.0,
            vec![0.1, 0.3, 0.5, 0.7, 0.9, 0.95],
            0.05,
            0.8,
            4,
        ),
        (
            AxisScale::Log,
            0.0,
            vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0],
            0.5,
            10.0,
            4,
        ),
        (
            AxisScale::Ln,
            0.0,
            vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0],
            0.5,
            10.0,
            4,
        ),
        (
            AxisScale::Log2,
            0.0,
            vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0],
            0.5,
            10.0,
            4,
        ),
        (
            AxisScale::Reciprocal,
            0.0,
            vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0],
            0.5,
            10.0,
            4,
        ),
        (
            AxisScale::OffsetReciprocal,
            273.15,
            vec![0.0, 10.0, 20.0, 30.0, 40.0, 50.0],
            -10.0,
            25.0,
            3,
        ),
    ];
    for (scale, offset, ys, from, to, inside) in cases {
        let xs: Vec<f64> = (0..ys.len()).map(|i| i as f64).collect();
        let out = painted(&[("X", xs), ("Y", ys)], |ids| {
            let mut series = bare_series(ids[0], ids[1]);
            series.plot_type = PlotType::Scatter;
            one_panel(series, |panel| {
                panel.left.scale = scale;
                panel.left.scale_offset = offset;
                fix_range(&mut panel.left, from, to);
            })
        });
        let (top_left, bottom_right) = out.area();
        let circles = out.circles();
        assert_eq!(circles.len(), inside, "{scale:?}: {circles:?}");
        for (x, y) in circles {
            assert!(
                y > top_left.1 && y <= bottom_right.1 && x >= top_left.0 && x <= bottom_right.0,
                "{scale:?}: a symbol on or outside the plot area at ({x}, {y})"
            );
        }
        let selectable = out.drawn.panels[0].series_geometry[0].points.len();
        assert_eq!(selectable, inside, "{scale:?}: painted = selectable");
    }
}

/// A series of a right axis layer is judged against the range of that layer.
/// Witness: same as above.
#[test]
fn a_right_axis_series_beyond_its_own_range_is_left_out() {
    use stokesforge_plot::PlotType;
    let out = painted(
        &[
            ("X", vec![0.0, 1.0, 2.0, 3.0]),
            ("Y", vec![1.0, 2.0, 3.0, 4.0]),
            ("Y2", vec![10.0, 20.0, 30.0, 40.0]),
        ],
        |ids| {
            let mut panel = PanelSpec::at(0, 0);
            let mut left = bare_series(ids[0], ids[1]);
            left.plot_type = PlotType::Scatter;
            let mut second = bare_series(ids[0], ids[2]);
            second.plot_type = PlotType::Scatter;
            panel.series.push(left);
            fix_range(&mut panel.left, 0.0, 5.0);
            let mut right = PanelSpec::overlay_on(&panel, OverlaySpec::new(false, true));
            right.series.push(second);
            fix_range(&mut right.left, 0.0, 25.0);
            PlotSpec::empty("Test").with_panels(Panels::new(vec![panel, right]))
        },
    );
    // Left: 4 inside; right: only 10 and 20 are.
    assert_eq!(out.circles().len(), 6, "{:?}", out.circles());
    assert_eq!(out.drawn.panels[1].series_geometry[0].points.len(), 2);
}

/// A point exactly at the end of the range is drawn. Witness: a strict
/// comparison in the pixel filter.
#[test]
fn a_symbol_exactly_at_the_range_end_is_drawn() {
    use stokesforge_plot::PlotType;
    let out = painted(
        &[("X", vec![0.0, 1.0, 2.0]), ("Y", vec![1.0, 5.0, 9.0])],
        |ids| {
            let mut series = bare_series(ids[0], ids[1]);
            series.plot_type = PlotType::Scatter;
            one_panel(series, |panel| fix_range(&mut panel.left, 0.0, 5.0))
        },
    );
    assert_eq!(out.circles().len(), 2, "{:?}", out.circles());
}

/// The line of a LineScatter still runs to the edge when the symbols
/// beyond it are left out, and no point is counted as hidden (invariant 10).
/// Witness: keeping only the in-range `drawn_points` in data space
/// (`pipeline::paint_series`, before the line): the line then stops short of
/// the edge.
#[test]
fn a_line_scatter_keeps_its_line_to_the_edge_without_the_outside_symbols() {
    use stokesforge_plot::PlotType;
    let out = painted(
        &[
            ("X", vec![0.0, 1.0, 2.0, 3.0]),
            ("Y", vec![1.0, 3.0, 8.0, 9.0]),
        ],
        |ids| {
            let mut series = bare_series(ids[0], ids[1]);
            series.plot_type = PlotType::LineScatter;
            one_panel(series, |panel| fix_range(&mut panel.left, 0.0, 5.0))
        },
    );
    assert_eq!(out.circles().len(), 2);
    assert_eq!(out.drawn.hidden_points, 0);
    let (top_left, _) = out.area();
    let path = &out.drawn.panels[0].series_geometry[0].paths;
    let top = path
        .iter()
        .flatten()
        .map(|p| p.1)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (top - top_left.1 as f64).abs() < 0.6,
        "the line stops at {top}, the edge is {}",
        top_left.1
    );
}

/// A whisker crossing the edge is cut there, with no cap at the cut end;
/// one entirely outside is not drawn. Witness: `paint::whiskers` fed the
/// unclipped segments.
#[test]
fn whiskers_are_cut_at_the_edge_without_a_cap_there() {
    use stokesforge_plot::PlotType;
    let columns = [("X", vec![1.0]), ("Y", vec![12.0]), ("E", vec![4.0])];
    let build = |ids: &[NodeId]| {
        let mut series = bare_series(ids[0], ids[1]);
        series.y_error = Some(ids[2]);
        series.plot_type = PlotType::ErrorBar;
        one_panel(series, |panel| {
            fix_range(&mut panel.left, 0.0, 10.0);
            fix_range(&mut panel.bottom, 0.0, 2.0);
        })
    };
    // 8..16 crosses the top edge (10).
    let out = painted(&columns, build);
    let (top_left, _) = out.area();
    let strokes = out.series_strokes();
    assert!(!strokes.is_empty());
    for stroke in &strokes {
        for &(_, y) in &stroke.points {
            assert!(y >= top_left.1, "a vertex above the plot area: {stroke:?}");
        }
    }
    let caps: Vec<_> = strokes
        .iter()
        .filter(|s| s.points.len() == 2 && s.points[0].1 == s.points[1].1)
        .collect();
    assert_eq!(caps.len(), 1, "only the end at 8 keeps its cap: {caps:?}");
    assert!(caps[0].points[0].1 > top_left.1);
    assert!(out.circles().is_empty(), "the centre is outside");
    // The pickable whisker is the same clipped segment.
    assert_eq!(out.drawn.panels[0].series_geometry[0].whiskers.len(), 1);

    // 14..16 is entirely outside.
    let columns = [("X", vec![1.0]), ("Y", vec![15.0]), ("E", vec![1.0])];
    let out = painted(&columns, build);
    assert!(out.series_strokes().is_empty(), "{:?}", out.strokes);
    assert!(out.drawn.panels[0].series_geometry[0].whiskers.is_empty());
}

/// A bar entirely beyond the range is not painted. Witness: dropping the
/// outside test on the bar rectangles.
#[test]
fn a_bar_entirely_beyond_the_range_is_not_painted() {
    use stokesforge_plot::PlotType;
    let out = painted(
        &[("X", vec![1.0, 2.0, 3.0]), ("Y", vec![5.0, 5.0, 5.0])],
        |ids| {
            let mut series = bare_series(ids[0], ids[1]);
            series.plot_type = PlotType::Bar;
            one_panel(series, |panel| {
                fix_range(&mut panel.bottom, 0.0, 1.4);
                fix_range(&mut panel.left, 0.0, 10.0);
            })
        },
    );
    // Bar 1 (0.5..1.5) shows; bars 2 and 3 lie beyond 1.4.
    assert_eq!(out.rects().len(), 1, "{:?}", out.rects());
}

/// Left data 0..10, and a right axis layer with data 0..5000, a reference
/// line, a shape and a free text.
fn right_layer_scene(tune: impl Fn(&mut PanelSpec, &mut PanelSpec)) -> (DrawnPlot, Vec<Stroke>) {
    use stokesforge_plot::{AnnotationSpec, ShapeKind, ShapeSpec};
    geometry_with_strokes(
        &[
            ("X", vec![0.0, 1.0, 2.0]),
            ("Y", vec![0.0, 5.0, 10.0]),
            ("Y2", vec![0.0, 4000.0, 5000.0]),
        ],
        |ids| {
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
            let mut layer = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
            layer.series.push(SeriesSpec::new_xy(ids[0], ids[2]));
            layer.left.label = "Signal".into();
            layer.left.reference_lines = lines(&[1000.0]);
            let shape = ShapeSpec::new(ShapeKind::Rectangle, 0.5, 1500.0, 1.5, 3000.0);
            layer.shapes.push(shape);
            layer
                .annotations
                .push(AnnotationSpec::new("peak", 1.0, 2000.0));
            tune(&mut base, &mut layer);
            PlotSpec::empty("Test").with_panels(Panels::new(vec![base, layer]))
        },
    )
}

/// A pixel ordinate as a fraction of the height of the first plot area.
fn height_fraction(drawn: &DrawnPlot, y: f64) -> f64 {
    let panel = &drawn.panels[0];
    (y - f64::from(panel.pixel_origin.1)) / f64::from(panel.pixel_size.1)
}

/// The heights of the reference line, the shape and the free text of the
/// right axis layer.
fn object_heights(drawn: &DrawnPlot, strokes: &[Stroke]) -> [f64; 3] {
    let line = reference_strokes(strokes);
    assert_eq!(line.len(), 1, "{line:?}");
    [
        f64::from(line[0].1.points[0].1),
        drawn.panels[1].shapes[0].p1.1,
        drawn.panels[1].annotations[0].center.1,
    ]
    .map(|y| height_fraction(drawn, y))
}

fn same_heights(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
}

/// #754, #769: hiding the axis of a right axis layer leaves its curve and its
/// objects on its scale. Witness: the layer drawn on the scales of its base
/// when its left axis is hidden.
#[test]
fn a_hidden_right_layer_axis_keeps_the_scale_and_the_places() {
    let (shown, shown_strokes) = right_layer_scene(|_, _| {});
    let (hidden, hidden_strokes) = right_layer_scene(|_, layer| layer.left.visible = false);
    assert_eq!(hidden.panels[1].y_range, shown.panels[1].y_range);
    assert_eq!(hidden.panels[0].y_range, shown.panels[0].y_range);
    let curve = |drawn: &DrawnPlot| -> Vec<f64> {
        drawn.panels[1].series_geometry[0].paths[0]
            .iter()
            .map(|p| height_fraction(drawn, p.1))
            .collect()
    };
    let (a, b) = (curve(&shown), curve(&hidden));
    assert!(same_heights(&a, &b), "curve {a:?} {b:?}");
    let a = object_heights(&shown, &shown_strokes);
    let b = object_heights(&hidden, &hidden_strokes);
    assert!(same_heights(&a, &b), "objects {a:?} {b:?}");
}

/// #754, #769: the hidden axis takes no room and has no title to draw or
/// pick, moved by hand or not. Witness: the visibility filter of the layer's
/// title anchor removed, or its band reserved whatever `left.visible`.
#[test]
fn a_hidden_right_layer_axis_has_no_band_and_no_title() {
    use stokesforge_plot::{AxisSide as PlotAxisSide, TextAnchor, TextTarget};
    let title = |drawn: &DrawnPlot| {
        drawn.panels[1].texts.iter().any(|t| {
            matches!(
                t.target,
                TextTarget::AxisTitle {
                    side: PlotAxisSide::Left,
                    ..
                }
            )
        })
    };
    let moved = |layer: &mut PanelSpec| {
        layer.left.title_anchor = Some(TextAnchor::new(1.0, 2500.0));
    };
    let (shown, _) = right_layer_scene(|_, _| {});
    let (shown_moved, _) = right_layer_scene(|_, layer| moved(layer));
    assert!(title(&shown) && title(&shown_moved));
    assert!(shown.panels[1].axis_areas.right.size > 0);
    for hidden in [
        right_layer_scene(|_, layer| layer.left.visible = false).0,
        right_layer_scene(|_, layer| {
            layer.left.visible = false;
            moved(layer);
        })
        .0,
    ] {
        assert_eq!(hidden.panels[1].axis_areas.right.size, 0);
        assert!(!title(&hidden));
    }
}

/// #754, #769: a pan and a zoom move the scale of a hidden right axis with
/// the curves on it. Witness: hidden layers skipped by
/// `ViewState::commit_gesture`.
#[test]
fn a_pan_and_a_zoom_also_move_the_scale_of_a_hidden_right_layer_axis() {
    use stokesforge_render::view::ViewState;
    use stokesforge_render::Gesture;
    let (hidden, _) = right_layer_scene(|_, layer| layer.left.visible = false);
    let panel = &hidden.panels[1];
    let centre = (
        f64::from(panel.pixel_origin.0) + f64::from(panel.pixel_size.0) / 2.0,
        f64::from(panel.pixel_origin.1) + f64::from(panel.pixel_size.1) / 2.0,
    );
    for gesture in [
        Gesture::Pan { dx: 0.0, dy: 20.0 },
        Gesture::Zoom {
            anchor: centre,
            factor: 0.5,
        },
    ] {
        let mut view = ViewState::new();
        view.commit_gesture(&hidden.panels, 0, gesture);
        let framing = view.framing(1).expect("framing");
        let y = framing.y.expect("the right scale is framed");
        assert_ne!(y, hidden.panels[1].y_range, "{gesture:?}");
    }
}

/// #768, #769: with the only curve of a right axis layer hidden, its reference
/// line, shape and free text stay on its scale. Witness: a layer without a
/// visible curve drawing them on the scales of its base.
#[test]
fn a_right_layer_without_a_visible_curve_keeps_its_objects_in_place() {
    let fixed = |layer: &mut PanelSpec| fix_range(&mut layer.left, 0.0, 6000.0);
    let (shown, shown_strokes) = right_layer_scene(|_, layer| fixed(layer));
    let (hidden, hidden_strokes) = right_layer_scene(|_, layer| {
        fixed(layer);
        layer.series[0].visible = false;
    });
    assert!(hidden.panels[1].series_geometry.is_empty());
    assert_eq!(hidden.panels[1].y_range, shown.panels[1].y_range);
    assert!(hidden.panels[1].axis_areas.right.size > 0, "stays drawn");
    let a = object_heights(&shown, &shown_strokes);
    let b = object_heights(&hidden, &hidden_strokes);
    assert!(same_heights(&a, &b), "objects {a:?} {b:?}");
}

/// #757: a curve with `show_in_legend` off stays drawn and loses its line: the
/// other rows keep their ranks, a legend with no line left is not drawn, and
/// an axis-layer curve leaves the legend of the ordinary layer. Witness:
/// `show_in_legend` dropped from `in_legend`.
#[test]
fn a_curve_left_out_of_the_legend_has_no_line_there() {
    use stokesforge_plot::{OverlaySpec, Panels, TextTarget};
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    let build = |hidden: &'static [usize]| {
        move |ids: &[NodeId]| {
            let mut panel = PanelSpec::at(0, 0);
            for rank in 0..3 {
                let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
                series.show_in_legend = !hidden.contains(&rank);
                panel.series.push(series);
            }
            PlotSpec::empty("Test").with_panels(panel)
        }
    };
    let drawn = geometry(&columns, build(&[1]));
    let ranks: Vec<usize> = drawn.panels[0]
        .legend_rows
        .iter()
        .map(|row| row.curve.index)
        .collect();
    assert_eq!(ranks, [0, 2]);
    assert_eq!(drawn.drawn_series, 3);

    let drawn = geometry(&columns, build(&[0, 1, 2]));
    assert_eq!(drawn.drawn_series, 3);
    assert_eq!(drawn.panels[0].legend_entries, 0);
    assert!(drawn.panels[0]
        .texts
        .iter()
        .all(|text| !matches!(text.target, TextTarget::Legend { .. })));

    let drawn = geometry(&columns, |ids| {
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(ids[0], ids[1]));
        let mut top = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        top.legend.visible = false;
        top.series.push(bare_series(ids[0], ids[1]));
        PlotSpec::empty("Test").with_panels(Panels::new(vec![base, top]))
    });
    assert_eq!(drawn.panels[0].legend_entries, 1);
}

// --- Free texts and shapes fixed to the plot frame (#775) ----------------

/// A layer with its ranges written, a curve, a free text and a shape.
fn objects_spec(ids: &[NodeId], x: (f64, f64), y: (f64, f64)) -> PlotSpec {
    let mut panel = PanelSpec::at(0, 0);
    panel.series = vec![SeriesSpec::new_xy(ids[0], ids[1])];
    for (axis, (low, high)) in [(&mut panel.bottom, x), (&mut panel.left, y)] {
        axis.auto_range = false;
        axis.range_min = Some(low);
        axis.range_max = Some(high);
    }
    PlotSpec::empty("Test").with_panels(Panels::new(vec![panel]))
}

fn objects_columns() -> [(&'static str, Vec<f64>); 2] {
    [("X", vec![1.0, 2.0, 3.0]), ("Y", vec![1.0, 2.0, 3.0])]
}

/// The drawn points of the first shape and the centre of the first text,
/// counted from the plot area.
fn object_places(drawn: &DrawnPlot) -> [(f64, f64); 3] {
    let panel = &drawn.panels[0];
    let from = |(x, y): (f64, f64)| {
        (
            x - f64::from(panel.pixel_origin.0),
            y - f64::from(panel.pixel_origin.1),
        )
    };
    let shape = panel.shapes[0];
    [
        from(shape.p1),
        from(shape.p2),
        from(panel.annotations[0].center),
    ]
}

/// A fixed text and a fixed shape keep their distance to their corner whatever
/// the ranges (zoom, typed range) and the frame size. Witness: `frame_corner`
/// ignored by the pipeline (the coordinates read as data).
#[test]
fn a_fixed_object_stays_at_its_corner_through_ranges_and_frame_size() {
    let draw = |x: (f64, f64), y: (f64, f64), frame: (f64, f64)| {
        geometry(&objects_columns(), |ids| {
            let mut spec = objects_spec(ids, x, y);
            spec.frame_widths = vec![frame.0];
            spec.frame_heights = vec![frame.1];
            let panel = spec.panels.get_mut(0).unwrap();
            let mut shape = ShapeSpec::new(ShapeKind::Line, 30.0, 20.0, 70.0, 40.0);
            shape.frame_corner = Some(LegendPosition::BottomRight);
            panel.shapes = vec![shape];
            let mut text = AnnotationSpec::new("note", 50.0, 60.0);
            text.frame_corner = Some(LegendPosition::BottomRight);
            panel.annotations = vec![text];
            spec
        })
    };
    let from_corner = |drawn: &DrawnPlot| {
        let (w, h) = drawn.panels[0].pixel_size;
        object_places(drawn).map(|(x, y)| (f64::from(w) - x, f64::from(h) - y))
    };
    let expected = [(30.0, 20.0), (70.0, 40.0), (50.0, 60.0)];
    for (x, y, frame) in [
        ((0.0, 10.0), (0.0, 10.0), (300.0, 200.0)),
        ((2.0, 3.0), (-5.0, 500.0), (300.0, 200.0)),
        ((0.0, 10.0), (0.0, 10.0), (420.0, 310.0)),
    ] {
        assert_eq!(from_corner(&draw(x, y, frame)), expected, "{x:?} {frame:?}");
    }
}

/// Ticking "Move with Data" off and on again leaves a text and a shape at the
/// same pixels, on linear, logarithmic and reversed axes. Witnesses: the drawn
/// pixel replaced by the exact one in `drawn_pixel`; the corner arithmetic
/// mirrored.
#[test]
fn toggling_move_with_data_moves_nothing_on_screen() {
    for (scale, inverted) in [
        (AxisScale::Linear, false),
        (AxisScale::Log, false),
        (AxisScale::Linear, true),
        (AxisScale::Log, true),
    ] {
        let data = |ids: &[NodeId]| {
            let mut spec = objects_spec(ids, (1.0, 100.0), (1.0, 100.0));
            let panel = spec.panels.get_mut(0).unwrap();
            for axis in [&mut panel.bottom, &mut panel.left] {
                axis.scale = scale;
                axis.inverted = inverted;
            }
            panel.shapes = vec![ShapeSpec::new(ShapeKind::Arrow, 1.7, 53.0, 7.3, 2.9)];
            panel.annotations = vec![AnnotationSpec::new("note", 31.7, 4.1)];
            spec
        };
        let before = geometry(&objects_columns(), data);
        let transform = PanelTransform::of(&before.panels[0]).unwrap();
        let converted = |ids: &[NodeId], move_with_data: bool| {
            // Off first; `true` converts the fixed result back.
            let mut spec = data(ids);
            let panel = spec.panels.get_mut(0).unwrap();
            let shape = &panel.shapes[0];
            let points = [(shape.x1, shape.y1), (shape.x2, shape.y2)];
            let (mut corner, mut points) = transform
                .with_move_with_data(None, points, false)
                .expect("to the frame");
            let text = [(panel.annotations[0].x, panel.annotations[0].y); 2];
            let (mut text_corner, mut text) = transform
                .with_move_with_data(None, text, false)
                .expect("to the frame");
            if move_with_data {
                (corner, points) = transform
                    .with_move_with_data(corner, points, true)
                    .expect("to the data");
                (text_corner, text) = transform
                    .with_move_with_data(text_corner, text, true)
                    .expect("to the data");
            }
            assert_eq!(corner.is_none(), move_with_data);
            let shape = &mut panel.shapes[0];
            shape.frame_corner = corner;
            [(shape.x1, shape.y1), (shape.x2, shape.y2)] = points;
            let note = &mut panel.annotations[0];
            note.frame_corner = text_corner;
            (note.x, note.y) = text[0];
            spec
        };
        let expected = object_places(&before);
        for move_with_data in [false, true] {
            let drawn = geometry(&objects_columns(), |ids| converted(ids, move_with_data));
            assert_eq!(
                object_places(&drawn),
                expected,
                "{scale:?} inverted {inverted} back {move_with_data}"
            );
        }
    }
}

/// A fixed value that no data stands for is refused, and a value a logarithmic
/// axis cannot show too.
#[test]
fn an_object_with_no_place_in_the_other_system_is_refused() {
    let transform = PanelTransform::new(
        (0.0, 0.0),
        (100.0, 100.0),
        (1.0, 10.0),
        (1.0, 10.0),
        AxisScale::Log,
        AxisScale::Log,
    )
    .unwrap();
    assert_eq!(
        transform.with_move_with_data(None, [(-1.0, 2.0); 2], false),
        None
    );
}

/// The shape of a plot's ordinary layer is painted over the curves of its axis
/// layer and under the legend, and is picked in that order. Witness: objects
/// painted in their own layer's turn; the legend not picked first.
#[test]
fn objects_are_painted_over_every_curve_of_their_plot_and_under_its_legend() {
    let red = "#ff0000";
    let blue = "#0000ff";
    let columns = objects_columns();
    let build = |ids: &[NodeId]| {
        let mut spec = objects_spec(ids, (0.0, 4.0), (0.0, 4.0));
        let base = spec.panels.get_mut(0).unwrap();
        base.series.clear();
        let mut shape = ShapeSpec::new(ShapeKind::Line, 0.0, 0.0, 4.0, 4.0);
        shape.line_color = red.to_owned();
        base.shapes = vec![shape];
        let mut text = AnnotationSpec::new("covered", 10.0, 10.0);
        text.frame_corner = Some(LegendPosition::TopRight);
        base.annotations = vec![text];
        let mut layer = PanelSpec::overlay_on(base, OverlaySpec::new(false, true));
        let mut series = SeriesSpec::new_xy(ids[0], ids[1]);
        series.line.color = blue.to_owned();
        series.name = "a long curve name".to_owned();
        layer.series = vec![series];
        layer.left = spec.panels[0].left.clone();
        layer.bottom = spec.panels[0].bottom.clone();
        let mut panels = vec![spec.panels[0].clone(), layer];
        panels[0].legend.position = LegendPosition::TopRight;
        spec.with_panels(Panels::new(std::mem::take(&mut panels)))
    };
    let (drawn, strokes) = geometry_with_strokes(&columns, build);
    let at = |color: (u8, u8, u8)| {
        strokes
            .iter()
            .rposition(|s| (s.color.0, s.color.1, s.color.2) == color)
            .expect("drawn")
    };
    // The legend sample is the last blue path: the curve itself is the first.
    let curve = strokes
        .iter()
        .position(|s| (s.color.0, s.color.1, s.color.2) == (0, 0, 255))
        .expect("curve");
    let shape = at((255, 0, 0));
    assert!(curve < shape, "curve {curve} then shape {shape}");
    assert!(at((0, 0, 255)) > shape, "then the legend sample");
    // The text lies under the legend box: the legend is picked.
    let (x, y) = drawn.panels[0].annotations[0].center;
    assert!(
        matches!(
            stokesforge_render::component_at(&drawn, x, y),
            Some(PlotComponent::LegendEntry { .. } | PlotComponent::Text(_))
        ),
        "{:?}",
        stokesforge_render::component_at(&drawn, x, y)
    );
}

/// A lone layer draws as before: its texts over its legend, and picked first.
/// Witness: `legend_above_objects` set for a legend painted in its turn.
#[test]
fn a_lone_layer_keeps_its_texts_over_its_legend() {
    let drawn = geometry(&objects_columns(), |ids| {
        let mut spec = objects_spec(ids, (0.0, 4.0), (0.0, 4.0));
        let panel = spec.panels.get_mut(0).unwrap();
        panel.legend.position = LegendPosition::TopRight;
        let mut text = AnnotationSpec::new("on top", 10.0, 10.0);
        text.frame_corner = Some(LegendPosition::TopRight);
        panel.annotations = vec![text];
        spec
    });
    assert!(!drawn.panels[0].legend_above_objects);
    let (x, y) = drawn.panels[0].annotations[0].center;
    assert!(matches!(
        stokesforge_render::component_at(&drawn, x, y),
        Some(PlotComponent::Annotation { .. })
    ));
}

/// A fixed shape outside the plot area is drawn there in full and picked; one
/// that moves with the data is clipped by the frame and picked inside only.
/// Witness: fixed shapes clipped like the others.
#[test]
fn a_fixed_shape_may_lie_outside_the_plot_area() {
    let (drawn, strokes) = geometry_with_strokes(&objects_columns(), |ids| {
        let mut spec = objects_spec(ids, (0.0, 4.0), (0.0, 4.0));
        let panel = spec.panels.get_mut(0).unwrap();
        let mut shape = ShapeSpec::new(ShapeKind::Line, -30.0, 10.0, -30.0, 50.0);
        shape.frame_corner = Some(LegendPosition::TopLeft);
        shape.line_color = "#ff0000".to_owned();
        panel.shapes = vec![shape];
        spec
    });
    let (x, y) = drawn.panels[0].shapes[0].p1;
    assert!(x < f64::from(drawn.panels[0].pixel_origin.0));
    assert!(
        strokes
            .iter()
            .any(|s| (s.color.0, s.color.1, s.color.2) == (255, 0, 0)),
        "the fixed shape is painted outside the plot area"
    );
    assert_eq!(
        stokesforge_render::component_at(&drawn, x, y + 20.0),
        Some(PlotComponent::Shape { panel: 0, index: 0 })
    );
}

/// Two free cells, the second in front of the top right corner of the first,
/// where the first draws its legend; `whole_figure` makes it the figure's.
fn legend_under_a_front_cell(whole_figure: bool) -> DrawnPlot {
    let columns = [("X", vec![0.0, 1.0, 2.0]), ("Y", vec![10.0, 20.0, 30.0])];
    geometry(&columns, |ids: &[NodeId]| {
        let cell = |column, left, top, width, height, stack| PanelSpec {
            free_frame: Some(stokesforge_plot::FreeFrame {
                left,
                top,
                width,
                height,
                stack,
            }),
            ..PanelSpec::at(0, column)
        };
        let mut below = cell(0, 100.0, 50.0, 300.0, 200.0, 0);
        below.series = vec![SeriesSpec::new_xy(ids[0], ids[1])];
        let front = cell(1, 250.0, 40.0, 200.0, 150.0, 1);
        let mut spec = PlotSpec::empty("Test").with_panels(Panels::new(vec![below, front]));
        spec.layer_placement = stokesforge_plot::LayerPlacement::Free;
        spec.set_legend_whole_figure(0, whole_figure);
        spec
    })
}

/// #775: the legend of the whole figure is painted after every cell, so it is
/// picked over one in front of its own; the legend of a plot stays hidden
/// behind it. Witnesses: the whole-figure pass of the hit test removed; that
/// pass open to every legend painted above objects.
#[test]
fn the_legend_of_the_whole_figure_is_picked_over_a_front_cell() {
    for whole_figure in [true, false] {
        let drawn = legend_under_a_front_cell(whole_figure);
        let row = &drawn.panels[0].legend_rows[0];
        let front = &drawn.panels[1];
        assert!(
            row.center_x >= f64::from(front.cell_origin.0)
                && row.center_y >= f64::from(front.cell_origin.1)
                && row.center_y < f64::from(front.cell_origin.1 + front.cell_size.1 as i32),
            "witness: the front cell lies over the line"
        );
        let hit = stokesforge_render::component_at(&drawn, row.center_x, row.center_y);
        let picked = matches!(hit, Some(PlotComponent::LegendEntry { panel: 0, .. }));
        assert_eq!(picked, whole_figure, "{hit:?}");
    }
}
