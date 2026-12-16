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
    render_to_string(&plot, (480, 360), &TextMeasurer::default()).expect("export")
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
    spec.base = Some(GraphBase::CURRENT);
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
                ..GraphBase::CURRENT
            },
        ),
        (
            "layer title",
            GraphBase {
                panel_title_size: 40.0,
                ..GraphBase::CURRENT
            },
        ),
        (
            "axis title",
            GraphBase {
                axis_title_size: 30.0,
                ..GraphBase::CURRENT
            },
        ),
        (
            "label",
            GraphBase {
                label_size: 20.0,
                ..GraphBase::CURRENT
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
        ..GraphBase::CURRENT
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
        ..GraphBase::CURRENT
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
