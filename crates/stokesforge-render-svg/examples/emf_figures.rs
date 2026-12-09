//! The figures the Wine run of the EMF compares (#579, lot L2).
//!
//! ```sh
//! cargo run -p stokesforge-render-svg --release --example emf_figures -- <folder>
//! ```
//!
//! For each figure `<name>` the folder gets `<name>.emf` (the vector picture),
//! `<name>.png` (the PNG of the same figure, 2 pixels per point) and
//! `<name>.rgb` (`u32` width, `u32` height, then RGB bytes of that PNG over
//! white, little endian): what `stokesforge-ole/examples/emf_play.rs` plays the
//! EMF against, under Wine (`docs/tests.md`).

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{
    ColorBarSegment, ColorBarSpec, LegendPosition, LegendSpec, LineSpec, PanelSpec, Panels,
    PlotSpec, PlotType, SeriesSpec,
};
use stokesforge_render::{sample, FontChoice, TextMeasurer};
use stokesforge_render_svg::{export_bytes, ExportFormat};

struct Figure {
    name: &'static str,
    project: Project,
    spec: PlotSpec,
    size: (u32, u32),
}

fn numeric(
    project: &mut Project,
    sheet: NodeId,
    name: &str,
    values: &[f64],
    x_prime: Option<f64>,
) -> NodeId {
    let column = Column::from_block(
        ColumnType::Numeric,
        ValueBlock::Float(values.to_vec()),
        ColumnMeta {
            x_prime,
            ..ColumnMeta::default()
        },
    )
    .expect("column");
    project
        .add_column(sheet, None, Some(name), column)
        .expect("column")
}

fn sheet_of(project: &mut Project) -> NodeId {
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    project.add_worksheet(book, None).expect("worksheet")
}

fn simple_curve() -> Figure {
    let s = sample::minimal().expect("sample");
    Figure {
        name: "curve",
        project: s.project,
        spec: s.spec,
        size: (480, 320),
    }
}

/// Two curves, a legend and a Typst formula in the labels and the title.
fn legend_and_typst() -> Figure {
    let mut project = Project::new("Legend").expect("project");
    let sheet = sheet_of(&mut project);
    let xs: Vec<f64> = (0..80).map(|i| f64::from(i) * 0.1).collect();
    let a: Vec<f64> = xs
        .iter()
        .map(|x| (x * 1.3).sin() * (-x / 6.0).exp())
        .collect();
    let b: Vec<f64> = xs
        .iter()
        .map(|x| 0.6 * (x * 0.7).cos() * (-x / 9.0).exp())
        .collect();
    let x = numeric(&mut project, sheet, "X", &xs, None);
    let ya = numeric(&mut project, sheet, "A", &a, None);
    let yb = numeric(&mut project, sheet, "B", &b, None);
    let mut panel = PanelSpec::at(0, 0);
    panel.bottom.label = "$lambda$ (nm)".into();
    panel.left.label = "$integral_0^t f(s) d s$".into();
    panel.bottom.grid = true;
    panel.left.grid = true;
    panel.legend = LegendSpec {
        visible: true,
        position: LegendPosition::TopRight,
        ..LegendSpec::default()
    };
    for (name, y, color) in [("Sample $mu_1$", ya, "#e45756"), ("Control", yb, "#4c78a8")] {
        let mut series = SeriesSpec::new_xy(x, y);
        series.name = name.into();
        series.line = LineSpec {
            color: color.into(),
            width: 2.0,
            ..LineSpec::default()
        };
        panel.series.push(series);
    }
    let spec = PlotSpec {
        title: "Decay of $psi$".into(),
        background: "#ffffff".into(),
        ..PlotSpec::empty("")
    }
    .with_panels(Panels::new(vec![panel]));
    Figure {
        name: "legend_typst",
        project,
        spec,
        size: (480, 320),
    }
}

/// Filled shapes: a bar chart and a histogram, side by side.
fn filled() -> Figure {
    let mut project = Project::new("Filled").expect("project");
    let sheet = sheet_of(&mut project);
    let xs: Vec<f64> = (1..=12).map(f64::from).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| (x * 0.5).sin().abs() * 8.0 + 1.0)
        .collect();
    let samples: Vec<f64> = (0..300)
        .map(|i| {
            let t = f64::from(i);
            ((t * 0.37).sin() + (t * 0.11).cos() + (t * 0.071).sin()) * 3.0
        })
        .collect();
    let x = numeric(&mut project, sheet, "X", &xs, None);
    let y = numeric(&mut project, sheet, "Y", &ys, None);
    let h = numeric(&mut project, sheet, "H", &samples, None);
    let mut bars = PanelSpec::at(0, 0);
    bars.title = "Bars".into();
    let mut series = SeriesSpec::new_xy(x, y);
    series.plot_type = PlotType::Bar;
    series.line.color = "#54a24b".into();
    bars.series.push(series);
    let mut hist = PanelSpec::at(0, 1);
    hist.title = "Histogram".into();
    let mut series = SeriesSpec::new_xy(h, h);
    series.plot_type = PlotType::Histogram;
    series.line.color = "#f58518".into();
    hist.series.push(series);
    let spec = PlotSpec {
        background: "#ffffff".into(),
        ..PlotSpec::empty("")
    }
    .with_panels(Panels::new(vec![bars, hist]));
    Figure {
        name: "filled",
        project,
        spec,
        size: (640, 320),
    }
}

/// Curves coloured by value, with a colour bar (many small cells).
fn color_bar() -> Figure {
    let mut project = Project::new("Bar").expect("project");
    let sheet = sheet_of(&mut project);
    let xs: Vec<f64> = (0..50).map(|i| f64::from(i) * 0.2).collect();
    let x = numeric(&mut project, sheet, "X", &xs, None);
    let mut panel = PanelSpec::at(0, 0);
    for i in 0..24 {
        let ys: Vec<f64> = xs
            .iter()
            .map(|v| (v + f64::from(i) * 0.4).sin() + f64::from(i) * 0.15)
            .collect();
        let y = numeric(
            &mut project,
            sheet,
            &format!("S{i}"),
            &ys,
            Some(f64::from(i) * 2.0),
        );
        let mut series = SeriesSpec::new_xy(x, y);
        series.group = Some(1);
        panel.series.push(series);
    }
    panel.group_gradients.insert(
        1,
        vec!["#2c7bb6".into(), "#ffffbf".into(), "#d7191c".into()],
    );
    panel.color_bar = Some(ColorBarSpec {
        segments: vec![ColorBarSegment::new(1)],
        ..ColorBarSpec::default()
    });
    let spec = PlotSpec {
        background: "#ffffff".into(),
        ..PlotSpec::empty("")
    }
    .with_panels(Panels::new(vec![panel]));
    Figure {
        name: "color_bar",
        project,
        spec,
        size: (520, 340),
    }
}

/// A curve that leaves the axes: what is outside the plot area is clipped.
fn clipped() -> Figure {
    let mut figure = simple_curve();
    figure.name = "clipped";
    let mut panel = figure.spec.panels[0].clone();
    panel.left.auto_range = false;
    panel.left.range_min = Some(0.3);
    panel.left.range_max = Some(0.7);
    panel.bottom.auto_range = false;
    panel.bottom.range_min = Some(460.0);
    panel.bottom.range_max = Some(580.0);
    figure.spec = figure.spec.with_panels(Panels::new(vec![panel]));
    figure
}

fn realistic() -> Figure {
    let s = sample::realistic().expect("sample");
    Figure {
        name: "realistic",
        project: s.project,
        spec: s.spec,
        size: (1280, 860),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: emf_figures <folder>")?,
    );
    std::fs::create_dir_all(&folder)?;
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    for figure in [
        simple_curve(),
        legend_and_typst(),
        filled(),
        color_bar(),
        clipped(),
        realistic(),
    ] {
        let plot = resolve_spec(figure.project.tree(), &figure.spec);
        let emf = export_bytes(&plot, figure.size, &measurer, &choice, ExportFormat::Emf)?;
        let png = export_bytes(
            &plot,
            figure.size,
            &measurer,
            &choice,
            ExportFormat::Png { scale: 2.0 },
        )?;
        let pixmap = resvg::tiny_skia::Pixmap::decode_png(&png)?;
        let mut rgb = Vec::new();
        rgb.extend_from_slice(&pixmap.width().to_le_bytes());
        rgb.extend_from_slice(&pixmap.height().to_le_bytes());
        for p in pixmap.pixels() {
            // Premultiplied colours over white.
            let behind = 255 - p.alpha();
            rgb.extend([p.red() + behind, p.green() + behind, p.blue() + behind]);
        }
        let stem = folder.join(figure.name);
        std::fs::write(stem.with_extension("emf"), &emf)?;
        std::fs::write(stem.with_extension("png"), &png)?;
        std::fs::write(stem.with_extension("rgb"), &rgb)?;
        println!(
            "{}: {} bytes of EMF, {} of PNG, {}x{} px",
            figure.name,
            emf.len(),
            png.len(),
            pixmap.width(),
            pixmap.height()
        );
    }
    Ok(())
}
