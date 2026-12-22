//! Battery 13 — what a `PlotSpec` coming from disk can ask of the renderer.
//!
//! `stokesforge-plot` made "zero bins" inexpressible (`histogram_bins:
//! NonZeroU32`), and `stokesforge-persistence` rejects a zero from a file
//! (`ConvertError::ZeroHistogramBins`). The other end of the interval was for
//! a long time the only unbounded one — neither the type nor the conversion
//! bounded it. B4 (`guide-de-correction-robustesse.md` §F4) closed both:
//! `stokesforge_plot::BinCount` makes an excess inexpressible at the type
//! level (`b13_the_type_itself_bounds_the_number_of_bins`), and
//! `stokesforge_persistence::convert::record_to_series_spec` rejects on read a
//! raw value that exceeds the same bound
//! (`b13_histogram_bins_from_disk_is_bounded`) — needed separately, since a
//! hostile file written by another tool is not required to go through
//! `BinCount` to exist on disk.

use std::num::NonZeroU32;

use stokesforge_core::{Column, Project};
use stokesforge_plot::{BinCount, PanelSpec, Panels, PlotSpec, PlotType, SeriesSpec};
use tempfile::TempDir;

/// Order of magnitude beyond which a number of bins no longer describes a
/// histogram but a corrupted file. A screen is a few thousand pixels wide;
/// 65,536 bins are already ten times too many — this is also
/// [`stokesforge_plot::MAX_HISTOGRAM_BINS`], checked below.
const REASONABLE_CAP: u32 = 1 << 16;

// -- guards ---------------------------------------------------------------

#[test]
fn b13_an_ordinary_number_of_bins_crosses_the_disk_unchanged() {
    let bins = BinCount::new(40).expect("40 is within bounds");
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("histogram.stf");

    let mut project = Project::new("Demo").expect("valid project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("workbook");
    let sheet = project.resolve_path("[Book1]Sheet1").expect("worksheet");
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("column Y");
    let series = SeriesSpec {
        plot_type: PlotType::Histogram,
        histogram_bins: bins,
        ..SeriesSpec::new(y)
    };
    let panel = PanelSpec {
        series: vec![series],
        ..PanelSpec::default()
    };
    project
        .add_graph(
            root,
            Some("Fig1"),
            PlotSpec::default().with_panels(Panels::one(panel)),
        )
        .expect("graph");

    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    let fig = reloaded.resolve_path("[Fig1]").expect("graph present");
    let node = reloaded.tree().node(fig).expect("node present");
    let reloaded_bins = match node.kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.panels[0].series[0].histogram_bins,
        other => panic!("expected a graph, got {}", other.type_name()),
    };
    assert_eq!(reloaded_bins, bins);
}

#[test]
fn b13_an_ordinary_histogram_computes_without_incident() {
    let (edges, counts) = stokesforge_core::resolve::histogram(
        &[1.0, 2.0, 3.0, 4.0],
        NonZeroU32::new(4).expect("non-zero"),
    );
    assert_eq!(edges.len(), counts.len() + 1);
    assert_eq!(counts.iter().sum::<f64>(), 4.0);
}

#[test]
fn b13_the_type_cap_is_the_documented_one() {
    assert_eq!(stokesforge_plot::MAX_HISTOGRAM_BINS, REASONABLE_CAP);
}

// -- reproductions --------------------------------------------------------

#[test]
fn b13_the_type_itself_bounds_the_number_of_bins() {
    // B4 — `BinCount` (unlike the bare `NonZeroU32` from before this fix)
    // makes an excess inexpressible: the construction itself fails, there is no
    // absurd value left to inspect afterwards.
    let too_large = BinCount::new(u32::MAX);
    println!("BinCount::new(u32::MAX) = {too_large:?}");
    assert!(
        too_large.is_none(),
        "the type must refuse to represent {} bins, beyond the cap {}",
        u32::MAX,
        REASONABLE_CAP
    );
    let limit = BinCount::new(REASONABLE_CAP);
    assert!(limit.is_some(), "the cap itself must remain constructible");
    assert!(
        BinCount::new(REASONABLE_CAP + 1).is_none(),
        "one bin more than the cap must be rejected"
    );
}

/// On-disk schema redeclared identically to forge a hostile file — see
/// `b3_hostile_files.rs`, which documents why this is legitimate
/// (self-describing format: two declarations that agree on the names produce
/// the same bytes). Reduced to the only fields that a one-histogram graph
/// needs.
mod hostile {
    use serde::Serialize;
    use std::io::Write;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[derive(Serialize)]
    pub(super) struct FileBody {
        pub root: u64,
        pub next_id_hint: u64,
        pub nodes: Vec<NodeRecord>,
    }
    #[derive(Serialize)]
    pub(super) struct NodeRecord {
        pub id: u64,
        pub name: String,
        pub parent: Option<u64>,
        pub kind: KindRecord,
    }
    #[derive(Serialize)]
    pub(super) enum KindRecord {
        Folder {
            children: Vec<u64>,
        },
        Workbook {
            sheets: Vec<u64>,
            label: String,
            comment: String,
        },
        Worksheet {
            columns: Vec<u64>,
        },
        Graph {
            label: String,
            comment: String,
            spec: PlotSpecRecord,
        },
    }
    #[derive(Serialize, Default)]
    pub(super) struct PlotSpecRecord {
        pub title: String,
        pub panels: Vec<PanelSpecRecord>,
        pub background: String,
    }
    #[derive(Serialize, Default)]
    pub(super) struct PanelSpecRecord {
        pub title: String,
        pub series: Vec<SeriesSpecRecord>,
        pub bottom: AxisSpecRecord,
        pub left: AxisSpecRecord,
        pub right: AxisSpecRecord,
        pub top: AxisSpecRecord,
        pub legend: LegendSpecRecord,
        pub row: u64,
        pub column: u64,
    }
    #[derive(Serialize)]
    pub(super) struct AxisSpecRecord {
        pub label: String,
        pub unit: String,
        pub scale: AxisScaleRecord,
        pub auto_range: bool,
        pub range_min: Option<f64>,
        pub range_max: Option<f64>,
        pub grid: bool,
        pub visible: bool,
        pub inverted: bool,
    }
    impl Default for AxisSpecRecord {
        fn default() -> Self {
            Self {
                label: String::new(),
                unit: String::new(),
                scale: AxisScaleRecord::Linear,
                auto_range: true,
                range_min: None,
                range_max: None,
                grid: false,
                visible: true,
                inverted: false,
            }
        }
    }
    #[derive(Serialize)]
    pub(super) enum AxisScaleRecord {
        Linear,
    }
    #[derive(Serialize)]
    pub(super) struct SeriesSpecRecord {
        pub y: u64,
        pub x: Option<u64>,
        pub x_error: Option<u64>,
        pub y_error: Option<u64>,
        pub plot_type: PlotTypeRecord,
        pub name: String,
        pub line: LineSpecRecord,
        pub symbol: SymbolSpecRecord,
        pub axis: SeriesAxisRecord,
        pub visible: bool,
        pub show_in_legend: bool,
        pub bar_width: Option<f64>,
        pub histogram_bins: u32,
    }
    impl Default for SeriesSpecRecord {
        fn default() -> Self {
            Self {
                y: 1,
                x: None,
                x_error: None,
                y_error: None,
                plot_type: PlotTypeRecord::Histogram,
                name: String::new(),
                line: LineSpecRecord::default(),
                symbol: SymbolSpecRecord::default(),
                axis: SeriesAxisRecord::Left,
                visible: true,
                show_in_legend: true,
                bar_width: None,
                histogram_bins: 10,
            }
        }
    }
    #[derive(Serialize)]
    pub(super) enum PlotTypeRecord {
        Histogram,
    }
    #[derive(Serialize)]
    pub(super) enum SeriesAxisRecord {
        Left,
    }
    #[derive(Serialize)]
    pub(super) struct LineSpecRecord {
        pub color: String,
        pub style: LineStyleRecord,
        pub width: f64,
    }
    impl Default for LineSpecRecord {
        fn default() -> Self {
            Self {
                color: String::new(),
                style: LineStyleRecord::Solid,
                width: 1.0,
            }
        }
    }
    #[derive(Serialize)]
    pub(super) enum LineStyleRecord {
        Solid,
    }
    #[derive(Serialize)]
    pub(super) struct SymbolSpecRecord {
        pub shape: SymbolShapeRecord,
        pub size: f64,
        pub color: String,
        pub edge_color: String,
        pub every: u32,
    }
    impl Default for SymbolSpecRecord {
        fn default() -> Self {
            Self {
                shape: SymbolShapeRecord::Circle,
                size: 5.0,
                color: String::new(),
                edge_color: String::new(),
                every: 1,
            }
        }
    }
    #[derive(Serialize)]
    pub(super) enum SymbolShapeRecord {
        Circle,
    }
    #[derive(Serialize)]
    pub(super) struct LegendSpecRecord {
        pub visible: bool,
        pub position: LegendPositionRecord,
    }
    impl Default for LegendSpecRecord {
        fn default() -> Self {
            Self {
                visible: true,
                position: LegendPositionRecord::TopRight,
            }
        }
    }
    #[derive(Serialize)]
    pub(super) enum LegendPositionRecord {
        TopRight,
    }

    pub(super) fn write_file(dir: &TempDir, name: &str, body: &FileBody) -> PathBuf {
        let payload = rmp_serde::to_vec_named(body).unwrap();
        let path = dir.path().join(name);
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"STKF").unwrap();
        f.write_all(&1u32.to_le_bytes()).unwrap();
        f.write_all(&payload).unwrap();
        f.sync_all().unwrap();
        path
    }

    /// A valid file holding a single graph, whose only series is a histogram
    /// with `bins` raw bins — no `BinCount` here, this module simulates a file
    /// written by a tool that never heard of it.
    pub(super) fn project_with_histogram_bins(dir: &TempDir, bins: u32) -> PathBuf {
        let series = SeriesSpecRecord {
            histogram_bins: bins,
            ..SeriesSpecRecord::default()
        };
        project_with_series(dir, series)
    }

    /// A valid file holding a single graph with this one raw series.
    pub(super) fn project_with_series(dir: &TempDir, series: SeriesSpecRecord) -> PathBuf {
        let panel = PanelSpecRecord {
            series: vec![series],
            ..PanelSpecRecord::default()
        };
        let spec = PlotSpecRecord {
            panels: vec![panel],
            ..PlotSpecRecord::default()
        };
        let body = FileBody {
            root: 1,
            next_id_hint: 5,
            nodes: vec![
                NodeRecord {
                    id: 1,
                    name: "R".to_string(),
                    parent: None,
                    kind: KindRecord::Folder {
                        children: vec![2, 4],
                    },
                },
                NodeRecord {
                    id: 2,
                    name: "Book1".to_string(),
                    parent: Some(1),
                    kind: KindRecord::Workbook {
                        sheets: vec![3],
                        label: String::new(),
                        comment: String::new(),
                    },
                },
                NodeRecord {
                    id: 3,
                    name: "Sheet1".to_string(),
                    parent: Some(2),
                    kind: KindRecord::Worksheet { columns: vec![] },
                },
                NodeRecord {
                    id: 4,
                    name: "Fig1".to_string(),
                    parent: Some(1),
                    kind: KindRecord::Graph {
                        label: String::new(),
                        comment: String::new(),
                        spec,
                    },
                },
            ],
        };
        write_file(dir, "hostile_histogram.stf", &body)
    }
}

#[test]
fn b13_histogram_bins_from_disk_is_bounded() {
    let dir = TempDir::new().expect("temporary directory");
    // `BinCount` now prevents writing this scenario through the public API
    // (see `b13_the_type_itself_bounds_the_number_of_bins`): a hostile file
    // written by a third-party tool is not required to go through `BinCount`
    // to exist — hence the hostile file forged here.
    let path = hostile::project_with_histogram_bins(&dir, u32::MAX);
    let result = stokesforge_persistence::load(&path);
    println!(
        "loading a file with histogram_bins = {} → {result:?}",
        u32::MAX
    );
    assert!(
        result.is_err(),
        "a histogram_bins of {} (far beyond the cap {REASONABLE_CAP}) must be \
         rejected at load time rather than letting the renderer ask for the \
         allocation that would abort() the process (`cargo run --bin \
         stokesforge-alloc-probe -- histogram_bins 4294967295`)",
        u32::MAX
    );
}

/// #547: a hostile symbol density of 0 (a zero step would divide by zero in
/// the thinning) reads back as 1, a huge one is kept, nothing panics.
#[test]
fn b13_a_hostile_symbol_density_of_zero_reads_as_one() {
    let dir = TempDir::new().expect("temporary directory");
    for (stored, expected) in [(0u32, 1u32), (7, 7), (u32::MAX, u32::MAX)] {
        let series = hostile::SeriesSpecRecord {
            symbol: hostile::SymbolSpecRecord {
                every: stored,
                ..hostile::SymbolSpecRecord::default()
            },
            ..hostile::SeriesSpecRecord::default()
        };
        let path = hostile::project_with_series(&dir, series);
        let project = stokesforge_persistence::load(&path).expect("loads");
        let graph = project
            .tree()
            .node(stokesforge_core::NodeId::from_raw(4))
            .expect("the graph");
        match graph.kind() {
            stokesforge_core::NodeKind::Graph { spec, .. } => {
                assert_eq!(spec.panels[0].series[0].symbol.every.get(), expected);
            }
            other => panic!("expected a graph, got {other:?}"),
        }
    }
}

// -- frame sizes (#394) ------------------------------------------------------

/// A hostile file can store anything as the width of a column or the height of
/// a row: NaN, negative, absurdly large, far more entries than the grid has
/// cells. The record crosses the disk as written, and the spec reads it back
/// within bounds (the drawing of such a figure is `render/tests/figure_layout.rs`):
/// no frame below the minimum or above the maximum, and a figure that cannot ask
/// for the moon (a PNG ×4 of it would not fit anywhere).
#[test]
fn b13_hostile_frame_sizes_cross_the_disk_and_read_back_bounded() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("hostile.stf");
    let mut project = Project::new("Hostile").expect("valid project");
    let panels: Vec<PanelSpec> = (0..16)
        .flat_map(|r| (0..16).map(move |c| PanelSpec::at(r, c)))
        .collect();
    let hostile: Vec<f64> = [f64::NAN, 1e300, -3.0, f64::INFINITY]
        .into_iter()
        .cycle()
        .take(1000)
        .collect();
    let spec = PlotSpec {
        frame_widths: hostile.clone(),
        frame_heights: vec![2000.0; 16],
        ..PlotSpec::empty("T").with_panels(Panels::new(panels))
    };
    let root = project.root();
    let graph = project.add_graph(root, Some("Fig1"), spec).expect("graph");

    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    let stokesforge_core::NodeKind::Graph { spec, .. } =
        reloaded.tree().node(graph).expect("graph").kind()
    else {
        panic!("a graph expected");
    };
    assert_eq!(spec.frame_widths.len(), 1000, "kept as written");
    let widths = spec.sanitized_frame_widths().expect("stored");
    let heights = spec.sanitized_frame_heights().expect("stored");
    assert_eq!((widths.len(), heights.len()), (16, 16));
    let extent = stokesforge_plot::MAX_FIGURE_EXTENT;
    assert!(widths.iter().sum::<f64>() <= extent + 1e-6);
    assert!(heights.iter().sum::<f64>() <= extent + 1e-6);
    assert!(widths.iter().all(|w| w.is_finite() && *w > 0.0));
}

/// #405: a hostile Left or Top (NaN, negative, infinite, absurdly large) crosses
/// the disk as written, reads back within bounds (Auto or clamped), and the
/// figure of a Fixed 16 x 16 grid stays within `MAX_FIGURE_EXTENT` plus the
/// bounded bands.
#[test]
fn b13_hostile_left_and_top_cross_the_disk_and_read_back_bounded() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("hostile-offsets.stf");
    let mut project = Project::new("Hostile").expect("valid project");
    let root = project.root();
    let mut graphs = Vec::new();
    for (index, value) in [f64::NAN, f64::INFINITY, -3.0, 1e300]
        .into_iter()
        .enumerate()
    {
        let panels: Vec<PanelSpec> = (0..16)
            .flat_map(|r| (0..16).map(move |c| PanelSpec::at(r, c)))
            .collect();
        let spec = PlotSpec {
            frame_widths: vec![100.0; 16],
            frame_heights: vec![100.0; 16],
            fixed_figure: true,
            figure_left: Some(value),
            figure_top: Some(value),
            ..PlotSpec::empty("T").with_panels(Panels::new(panels))
        };
        graphs.push(
            project
                .add_graph(root, Some(&format!("Fig{index}")), spec)
                .expect("graph"),
        );
    }
    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    for graph in graphs {
        let stokesforge_core::NodeKind::Graph { spec, .. } =
            reloaded.tree().node(graph).expect("graph").kind()
        else {
            panic!("a graph expected");
        };
        assert!(spec.fixed_figure, "kept as written");
        for read in [spec.sanitized_figure_left(), spec.sanitized_figure_top()] {
            assert!(read.is_none_or(
                |v| v.is_finite() && (0.0..=stokesforge_plot::MAX_FRAME_SIZE).contains(&v)
            ));
        }
    }
}

/// #398: hostile free frames (NaN, infinite, absurd positions and sizes, a
/// missing frame) cross the disk as written, and the figure laid out from them
/// is bounded: no panic, an image within the clamped positions and sizes plus
/// the bounded bands. Witness: without the clamp of `FreeFrame::sanitized` the
/// image takes the absurd extent.
#[test]
fn b13_hostile_free_frames_cross_the_disk_and_lay_out_bounded() {
    use stokesforge_plot::{FreeFrame, LayerPlacement, MAX_FIGURE_EXTENT, MAX_FRAME_SIZE};
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("hostile-free.stf");
    let mut project = Project::new("Hostile").expect("valid project");
    let root = project.root();
    let hostile = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1e300,
        1e300,
        -3.0,
        0.0,
    ];
    let mut panels: Vec<PanelSpec> = Vec::new();
    for (i, &left) in hostile.iter().enumerate() {
        for (j, &size) in hostile.iter().enumerate() {
            panels.push(PanelSpec {
                free_frame: Some(FreeFrame {
                    left,
                    top: hostile[(i + j) % hostile.len()],
                    width: size,
                    height: hostile[(i + 2 * j) % hostile.len()],
                    stack: 0,
                }),
                ..PanelSpec::at(i, j)
            });
        }
    }
    // A cell with no frame at all, and an identity far beyond any grid (the reader accepts up to 10 000).
    panels.push(PanelSpec::at(100, 100));
    panels.push(PanelSpec::at(9_999, 9_999));
    // #426: a page with a NaN extent reads as no page.
    let spec = PlotSpec {
        layer_placement: LayerPlacement::Free,
        free_page: Some(stokesforge_plot::FreePage {
            left: 0.0,
            top: 0.0,
            width: f64::NAN,
            height: 300.0,
        }),
        ..PlotSpec::empty("T").with_panels(Panels::new(panels))
    };
    let graph = project.add_graph(root, Some("Fig"), spec).expect("graph");
    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    let stokesforge_core::NodeKind::Graph { spec, .. } =
        reloaded.tree().node(graph).expect("graph").kind()
    else {
        panic!("a graph expected");
    };
    assert_eq!(spec.layer_placement, LayerPlacement::Free);
    let nan_frame = spec.panels[0].free_frame.expect("kept as written");
    assert!(nan_frame.left.is_nan(), "written unsanitized");
    let measurer = stokesforge_render::TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout = stokesforge_render_svg::figure_layout(spec, &measurer, &choice).expect("a layout");
    let bound = (MAX_FIGURE_EXTENT + MAX_FRAME_SIZE + 1000.0) as u32;
    assert!(
        layout.size.0 <= bound && layout.size.1 <= bound,
        "bounded image, got {:?}",
        layout.size
    );
    assert!(layout.size.0 > 0 && layout.size.1 > 0);
    // #426: the NaN page crossed the disk as written, reads None, and the
    // layout is the one of the same graph without a page. Witness:
    // `sanitized_free_page` removed (the NaN reaches the layout).
    assert!(spec.free_page.is_some_and(|page| page.width.is_nan()));
    assert_eq!(spec.sanitized_free_page(), None);
    let without = PlotSpec {
        free_page: None,
        ..spec.clone()
    };
    let plain =
        stokesforge_render_svg::figure_layout(&without, &measurer, &choice).expect("a layout");
    assert_eq!(layout.size, plain.size);
}

/// #407: a hostile target size (NaN, infinite, negative, absurd) given to the
/// figure fit never panics and never writes a damaged frame: it comes back
/// `None`, or a range with every frame finite and within bounds. The spec is
/// never touched by the fit itself. Witness: without the `is_finite` filter a
/// NaN scale damages every frame.
#[test]
fn b13_a_hostile_total_size_is_refused_or_bounded() {
    use stokesforge_plot::{FreeFrame, LayerPlacement, MAX_FRAME_SIZE, MIN_FRAME_SIZE};
    use stokesforge_render::pipeline::{FittedFrames, SizeAxis};
    let grid = PlotSpec {
        frame_widths: vec![300.0, 100.0],
        frame_heights: vec![200.0],
        ..PlotSpec::empty("T")
            .with_panels(Panels::new(vec![PanelSpec::at(0, 0), PanelSpec::at(0, 1)]))
    };
    let frame = |left: f64| PanelSpec {
        free_frame: Some(FreeFrame {
            left,
            top: 40.0,
            width: 200.0,
            height: 150.0,
            stack: 0,
        }),
        ..PanelSpec::at(0, if left > 0.0 { 1 } else { 0 })
    };
    let free = PlotSpec {
        layer_placement: LayerPlacement::Free,
        ..PlotSpec::empty("T").with_panels(Panels::new(vec![frame(0.0), frame(300.0)]))
    };
    let measurer = stokesforge_render::TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    for spec in [grid, free] {
        let before = spec.clone();
        for target in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e300] {
            for axis in [SizeAxis::Width, SizeAxis::Height] {
                let fitted = stokesforge_render_svg::fit_figure_size(
                    &spec, &measurer, &choice, axis, target,
                )
                .expect("measured");
                assert_eq!(spec, before, "the fit does not write");
                let Some(fitted) = fitted else {
                    assert!(!target.is_finite(), "{target} should fit");
                    continue;
                };
                assert!(fitted.range.0.is_finite() && fitted.range.0 <= fitted.range.1);
                assert!(fitted.raised, "{target} is outside the range");
                let frames: Vec<f64> = match &fitted.frames {
                    FittedFrames::Grid { widths, heights } => {
                        widths.iter().chain(heights).copied().collect()
                    }
                    FittedFrames::Free(cells) => cells
                        .iter()
                        .flat_map(|(_, f)| [f.left, f.top, f.width, f.height])
                        .collect(),
                };
                assert!(frames.iter().all(|v| v.is_finite()), "{target}: {frames:?}");
                let mut applied = spec.clone();
                fitted.apply_to(&mut applied);
                let layout = stokesforge_render_svg::figure_layout(&applied, &measurer, &choice)
                    .expect("a layout");
                assert!(layout.size.0 > 0 && layout.size.1 > 0);
                if let FittedFrames::Grid { widths, .. } = &fitted.frames {
                    assert!(widths
                        .iter()
                        .all(|w| (MIN_FRAME_SIZE..=MAX_FRAME_SIZE).contains(w)));
                }
            }
        }
    }
}

/// #505: the empty space around a grid crosses the disk as written, however
/// hostile (NaN, negative, 1e12, infinite), and the figure stays bounded: no
/// panic, an image within the same bound as the frames. Witness:
/// `sanitized_grid_slack` removed (1e12 reaches the layout and the image).
#[test]
fn b13_a_hostile_grid_slack_is_sanitized_and_the_figure_stays_bounded() {
    use stokesforge_plot::{GridSlack, MAX_FIGURE_EXTENT, MAX_FRAME_SIZE};
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("hostile-slack.stf");
    let mut project = Project::new("HostileSlack").expect("valid project");
    let root = project.root();
    let hostile = [f64::NAN, f64::INFINITY, -5.0, 1e12, 0.0, 250.0];
    let measurer = stokesforge_render::TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let bound = (MAX_FIGURE_EXTENT + 2.0 * MAX_FRAME_SIZE + 1000.0) as u32;
    let mut graphs = Vec::new();
    for (index, &value) in hostile.iter().enumerate() {
        let spec = PlotSpec {
            frame_widths: vec![300.0],
            frame_heights: vec![200.0],
            grid_slack: Some(GridSlack {
                left: value,
                top: hostile[(index + 1) % hostile.len()],
                right: value,
                bottom: hostile[(index + 2) % hostile.len()],
            }),
            ..PlotSpec::empty("T")
        };
        let graph = project
            .add_graph(root, Some(&format!("G{index}")), spec)
            .expect("graph");
        graphs.push(graph);
    }
    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    for graph in graphs {
        let stokesforge_core::NodeKind::Graph { spec, .. } =
            reloaded.tree().node(graph).expect("graph").kind()
        else {
            panic!("a graph expected");
        };
        assert!(spec.grid_slack.is_some(), "kept as written");
        let usable = spec.sanitized_grid_slack().unwrap_or_default();
        for side in [usable.left, usable.top, usable.right, usable.bottom] {
            assert!(side.is_finite() && (0.0..=MAX_FRAME_SIZE).contains(&side));
        }
        assert!(usable.left + usable.right <= MAX_FRAME_SIZE + 1e-6);
        let layout =
            stokesforge_render_svg::figure_layout(spec, &measurer, &choice).expect("a layout");
        assert!(
            layout.size.0 <= bound && layout.size.1 <= bound && layout.size.0 > 0,
            "bounded image, got {:?}",
            layout.size
        );
    }
}

/// #545: a graph font and a text scale read from a file are data like any
/// other (invariant 10). NaN, infinity, negative, enormous scales and an
/// unknown or hostile family cross the disk as written, read back clamped
/// (`graph_text`), and the figure stays bounded and drawable without panic.
#[test]
fn b13_a_hostile_graph_text_setting_is_clamped_and_the_figure_stays_bounded() {
    use stokesforge_plot::{GraphText, MAX_FIGURE_EXTENT, MAX_FRAME_SIZE};
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("hostile-text.stf");
    let mut project = Project::new("HostileText").expect("valid project");
    let root = project.root();
    let scales = [
        Some(f64::NAN),
        Some(f64::INFINITY),
        Some(f64::NEG_INFINITY),
        Some(-3.0),
        Some(0.0),
        Some(1e300),
        Some(1e-300),
        None,
    ];
    let families = ["", "No Such Font 9000", "a\"b'c<d>&", "   ", "\u{0}"];
    let measurer = stokesforge_render::TextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let bound = (MAX_FIGURE_EXTENT + 2.0 * MAX_FRAME_SIZE + 1000.0) as u32 * 4;
    let mut graphs = Vec::new();
    for (index, &scale) in scales.iter().enumerate() {
        let mut spec = PlotSpec {
            frame_widths: vec![300.0],
            frame_heights: vec![200.0],
            text_scale: scale,
            text_font: families[index % families.len()].to_string(),
            ..PlotSpec::empty("T")
        };
        // #545: a hostile tick label size on every axis (NaN counts as Auto,
        // the others are clamped to 4..=200 when read).
        let mut panel = PanelSpec::at(0, 0);
        let hostile_size = scales[(index + 3) % scales.len()];
        for side in [
            &mut panel.bottom,
            &mut panel.left,
            &mut panel.right,
            &mut panel.top,
        ] {
            side.tick_label_size = hostile_size;
        }
        spec = spec.with_panels(Panels::new(vec![panel]));
        let graph = project
            .add_graph(root, Some(&format!("G{index}")), spec)
            .expect("graph");
        graphs.push(graph);
    }
    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    for (index, graph) in graphs.into_iter().enumerate() {
        let stokesforge_core::NodeKind::Graph { spec, .. } =
            reloaded.tree().node(graph).expect("graph").kind()
        else {
            panic!("a graph expected");
        };
        let text = spec.graph_text();
        assert!(text.scale.is_finite());
        assert!((GraphText::SCALE_RANGE.0..=GraphText::SCALE_RANGE.1).contains(&text.scale));
        let size = text.size(None, 24.0);
        assert!((4.0..=200.0).contains(&size), "size {size} at {index}");
        for axis in [&spec.panels[0].bottom, &spec.panels[0].left] {
            let size = text.size(axis.tick_label_size, 14.0);
            assert!((4.0..=200.0).contains(&size), "tick size {size} at {index}");
        }
        let layout =
            stokesforge_render_svg::figure_layout(spec, &measurer, &choice).expect("a layout");
        assert!(
            layout.size.0 > 0 && layout.size.0 <= bound && layout.size.1 <= bound,
            "bounded image, got {:?}",
            layout.size
        );
        // Drawing it (unknown family: the embedded one) must not panic either.
        let plot = stokesforge_core::resolve::resolve_spec(reloaded.tree(), spec);
        stokesforge_render_svg::render_to_string(&plot, (480, 360), &measurer).expect("an export");
    }
}

/// #656: the new scales and a hostile offset or range (NaN, infinite, the pole
/// itself, huge, across the pole, outside (0, 1)) draw without panic, with an
/// image of bounded size (invariant 10).
#[test]
fn b13_hostile_scales_offsets_and_ranges_draw_without_panic() {
    use stokesforge_plot::{AxisScale, PanelSpec, Panels, PlotSpec};
    let measurer = stokesforge_render::TextMeasurer::default();
    let hostile = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        1.0,
        -273.15,
        273.15,
        1e300,
        -1e300,
        1e-300,
    ];
    for scale in [
        AxisScale::Reciprocal,
        AxisScale::OffsetReciprocal,
        AxisScale::Probability,
        AxisScale::Probit,
        AxisScale::Logit,
    ] {
        for &offset in &hostile {
            for &(min, max) in &[
                (hostile[3], hostile[4]),
                (-1.0, 5.0),
                (1e-300, 1e300),
                (0.2, 0.8),
            ] {
                let mut panel = PanelSpec::at(0, 0);
                for axis in [&mut panel.bottom, &mut panel.left] {
                    axis.scale = scale;
                    axis.scale_offset = offset;
                    axis.auto_range = false;
                    axis.range_min = Some(min);
                    axis.range_max = Some(max);
                    axis.grid = true;
                }
                let spec = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
                let plot = stokesforge_core::resolve::resolve_spec(
                    stokesforge_core::Project::new("P").expect("project").tree(),
                    &spec,
                );
                stokesforge_render_svg::render_to_string(&plot, (480, 360), &measurer)
                    .unwrap_or_else(|e| panic!("{scale:?} {offset} {min}..{max}: {e:?}"));
            }
        }
    }
}

/// #676: a factor of a file or a script is data: any factor (zero, negative,
/// NaN, infinite, huge, tiny) draws on every scale without panicking.
#[test]
fn b13_a_hostile_tick_label_factor_draws_without_panic() {
    use stokesforge_plot::{AxisScale, PanelSpec, PlotSpec};
    let measurer = stokesforge_render::TextMeasurer::default();
    let hostile = [
        0.0,
        -1.0,
        f64::NAN,
        f64::INFINITY,
        1e300,
        1e-300,
        5e-324,
        2.54,
        100.0,
    ];
    for scale in AxisScale::ALL {
        for &factor in &hostile {
            let mut panel = PanelSpec::at(0, 0);
            for axis in [&mut panel.bottom, &mut panel.left] {
                axis.scale = scale;
                axis.tick_label_factor = factor;
                axis.minor_ticks = true;
                axis.grid = true;
                axis.auto_range = false;
                axis.range_min = Some(0.2);
                axis.range_max = Some(0.8);
            }
            let spec = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
            let plot = stokesforge_core::resolve::resolve_spec(
                stokesforge_core::Project::new("P").expect("project").tree(),
                &spec,
            );
            stokesforge_render_svg::render_to_string(&plot, (480, 360), &measurer)
                .unwrap_or_else(|e| panic!("{scale:?} {factor}: {e:?}"));
        }
    }
}

/// #689: the scientific notation of the ticks reads the factor and a range of
/// any size: wide ranges with a huge or tiny factor draw without panicking.
#[test]
fn b13_scientific_tick_labels_draw_without_panic() {
    use stokesforge_plot::{AxisScale, PanelSpec, PlotSpec};
    let measurer = stokesforge_render::TextMeasurer::default();
    for scale in AxisScale::ALL {
        for factor in [1e300, 1e-300, 1e9, 1e-9] {
            for (low, high) in [(0.0, 2e6), (-1e12, 1e12), (1.0, 1.0 + 1e-3)] {
                let mut panel = PanelSpec::at(0, 0);
                for axis in [&mut panel.bottom, &mut panel.left] {
                    axis.scale = scale;
                    axis.tick_label_factor = factor;
                    axis.auto_range = false;
                    axis.range_min = Some(low);
                    axis.range_max = Some(high);
                }
                let spec = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
                let plot = stokesforge_core::resolve::resolve_spec(
                    stokesforge_core::Project::new("P").expect("project").tree(),
                    &spec,
                );
                stokesforge_render_svg::render_to_string(&plot, (480, 360), &measurer)
                    .unwrap_or_else(|e| panic!("{scale:?} {factor} {low}..{high}: {e:?}"));
            }
        }
    }
}

/// #689: any digits value (0, 11, 255) draws without panicking, whatever the
/// range and the scale.
#[test]
fn b13_a_hostile_tick_label_digits_draws_without_panic() {
    use stokesforge_plot::{AxisScale, PanelSpec, PlotSpec};
    let measurer = stokesforge_render::TextMeasurer::default();
    for scale in AxisScale::ALL {
        for digits in [0u8, 1, 11, 255] {
            let mut panel = PanelSpec::at(0, 0);
            for axis in [&mut panel.bottom, &mut panel.left] {
                axis.scale = scale;
                axis.tick_label_digits = digits;
                axis.auto_range = false;
                axis.range_min = Some(0.2);
                axis.range_max = Some(2e6);
            }
            let spec = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
            let plot = stokesforge_core::resolve::resolve_spec(
                stokesforge_core::Project::new("P").expect("project").tree(),
                &spec,
            );
            stokesforge_render_svg::render_to_string(&plot, (480, 360), &measurer)
                .unwrap_or_else(|e| panic!("{scale:?} {digits}: {e:?}"));
        }
    }
}

/// #538: a theme is data a user can store and share, so a hostile one (NaN and
/// infinite sizes, free frames out of range, layers without curves) must apply
/// to a grid graph and a free graph without panicking, and leave sizes the
/// renderer reads back within bounds (invariant 10).
#[test]
fn b13_a_hostile_theme_applies_without_panic_and_stays_bounded() {
    use stokesforge_plot::{
        FreeFrame, FreePage, GraphTheme, LayerPlacement, ThemeFamilies, MAX_FRAME_SIZE,
    };
    let hostile = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 0.0, 1e300];
    for placement in [LayerPlacement::Grid, LayerPlacement::Free] {
        let mut spec = PlotSpec::empty("hostile");
        spec.layer_placement = placement;
        spec.frame_widths = hostile.to_vec();
        spec.frame_heights = hostile.to_vec();
        spec.figure_left = Some(f64::NAN);
        spec.free_page = Some(FreePage {
            left: f64::NAN,
            top: f64::INFINITY,
            width: -1.0,
            height: 1e300,
        });
        let mut panels = Panels::new([]);
        for value in hostile {
            panels.push(PanelSpec {
                free_frame: Some(FreeFrame {
                    left: value,
                    top: value,
                    width: value,
                    height: value,
                    stack: i32::MAX,
                }),
                ..PanelSpec::at(0, 0)
            });
        }
        spec.panels = panels;
        let theme = GraphTheme::capture("hostile", &spec);
        for target_placement in [LayerPlacement::Grid, LayerPlacement::Free] {
            let mut target = PlotSpec {
                layer_placement: target_placement,
                ..PlotSpec::default()
            };
            target.panels.push(PanelSpec::at(0, 1));
            target.apply_theme_families(&theme, ThemeFamilies::all());
            for width in target.sanitized_frame_widths().into_iter().flatten() {
                assert!(width.is_finite() && (36.0..=MAX_FRAME_SIZE).contains(&width));
            }
            for panel in target.panels.iter() {
                let frame = panel.sanitized_free_frame();
                assert!(frame.left.is_finite() && frame.width.is_finite());
            }
            // An empty-handed theme copies nothing and never panics.
            let empty = GraphTheme::capture("empty", &PlotSpec::default());
            target.apply_theme_families(&empty, ThemeFamilies::all());
        }
    }
}

/// #540: the themes of a project are bounded however they arrive. A command
/// refuses an over-long list, a huge name and a duplicate; the codec of a
/// store cuts a longer list and a longer name instead of failing.
#[test]
fn b13_project_themes_are_bounded() {
    use stokesforge_commands::{Command, History};
    use stokesforge_plot::{GraphTheme, MAX_THEMES, MAX_THEME_NAME_CHARS};
    let theme = |name: String| GraphTheme::capture(name, &PlotSpec::empty("t"));

    let mut project = Project::new("P").unwrap();
    let mut history = History::new();
    let exact: Vec<_> = (0..MAX_THEMES).map(|i| theme(format!("t{i}"))).collect();
    history
        .execute(&mut project, Command::SetProjectThemes { themes: exact })
        .expect("exactly the cap is fine");
    let mut over: Vec<_> = (0..=MAX_THEMES).map(|i| theme(format!("t{i}"))).collect();
    assert!(history
        .execute(
            &mut project,
            Command::SetProjectThemes {
                themes: over.clone()
            }
        )
        .is_err());
    over.truncate(1);
    over[0].name = "n".repeat(MAX_THEME_NAME_CHARS + 1);
    assert!(history
        .execute(&mut project, Command::SetProjectThemes { themes: over })
        .is_err());
    assert_eq!(project.tree().project_themes().len(), MAX_THEMES);

    // The codec of a store cuts instead of failing.
    let many: Vec<_> = (0..MAX_THEMES * 3)
        .map(|i| theme(format!("{}{i}", "n".repeat(500))))
        .collect();
    let back = stokesforge_persistence::decode_themes(
        &stokesforge_persistence::encode_themes(&many).unwrap(),
    )
    .unwrap();
    assert_eq!(back.len(), 1, "names cut to the same text collide");
    assert_eq!(back[0].name.chars().count(), MAX_THEME_NAME_CHARS);
}

/// #635: the ids of the project themes are unique however a list arrives: a
/// command that repeats an id is refused with no history entry and no id
/// consumed, an id the project never issued (huge, zero) is replaced, and a
/// stored id is never given to another theme. Witness: the duplicate check
/// dropped lets two themes share the id a graph link names.
#[test]
fn b13_project_theme_ids_are_unique_and_never_reissued() {
    use stokesforge_commands::{Command, History};
    use stokesforge_core::NodeId;
    use stokesforge_plot::GraphTheme;
    let theme = |name: &str| GraphTheme::capture(name, &PlotSpec::empty("t"));

    let mut project = Project::new("P").unwrap();
    let mut history = History::new();
    history
        .execute(
            &mut project,
            Command::SetProjectThemes {
                themes: vec![theme("A")],
            },
        )
        .expect("stored");
    let a = project.tree().project_themes()[0].id.expect("id");
    let stored = project.tree().project_themes().to_vec();

    // The same id twice: refused, nothing written.
    let mut twice = vec![stored[0].clone(), theme("B")];
    twice[1].id = Some(a);
    assert!(history
        .execute(&mut project, Command::SetProjectThemes { themes: twice })
        .is_err());
    assert_eq!(project.tree().project_themes(), stored.as_slice());

    // Hostile ids on new themes are replaced.
    let mut hostile = vec![stored[0].clone(), theme("Max"), theme("Zero")];
    hostile[1].id = Some(NodeId::from_raw(u64::MAX));
    hostile[2].id = Some(NodeId::from_raw(0));
    history
        .execute(&mut project, Command::SetProjectThemes { themes: hostile })
        .expect("stored");
    let ids: Vec<_> = project
        .tree()
        .project_themes()
        .iter()
        .map(|t| t.id.expect("id").raw())
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|id| *id != 0 && *id != u64::MAX));
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
}

/// #649: two themes of one name and different origins are stored side by side
/// through the command; the same origin twice is refused and nothing is
/// written. Witness: the duplicate check on the name alone refuses the first.
#[test]
fn b13_project_themes_of_one_name_coexist_across_origins() {
    use stokesforge_commands::{Command, History};
    use stokesforge_plot::{GraphTheme, ThemeOrigin};
    let theme = |origin| GraphTheme {
        origin,
        ..GraphTheme::capture("Light", &PlotSpec::empty("t"))
    };
    let mut project = Project::new("P").unwrap();
    let mut history = History::new();
    history
        .execute(
            &mut project,
            Command::SetProjectThemes {
                themes: vec![theme(ThemeOrigin::Default), theme(ThemeOrigin::User)],
            },
        )
        .expect("two origins are accepted");
    assert_eq!(project.tree().project_themes().len(), 2);
    let stored = project.tree().project_themes().to_vec();
    assert!(history
        .execute(
            &mut project,
            Command::SetProjectThemes {
                themes: vec![theme(ThemeOrigin::User), theme(ThemeOrigin::User)],
            },
        )
        .is_err());
    assert_eq!(project.tree().project_themes(), stored.as_slice());
}

// -- the base of a graph (#634) ----------------------------------------------

/// A graph whose stored base holds hostile numbers (NaN, 1e30, negative)
/// crosses the disk, is bounded when read, and draws without incident.
/// Witness: removing `GraphBase::sanitized` from the read gives 1e30 back.
#[test]
fn b13_a_hostile_graph_base_is_bounded_and_draws() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("base.stf");
    let mut project = Project::new("Demo").expect("valid project");
    let root = project.root();
    let spec = PlotSpec {
        base: Some(stokesforge_plot::GraphBase {
            title_size: f64::NAN,
            panel_title_size: 1e30,
            axis_title_size: -7.0,
            label_size: f64::INFINITY,
            legend_frame_width: 1e30,
            legend_row_gap: f64::NAN,
            legend_column_gap: -1e30,
            legend_swatch_length: 0.0,
            tick_length: 1e30,
            tick_width: f64::NAN,
            ink: "zzz".into(),
            ..stokesforge_plot::GraphBase::current()
        }),
        title: "T".into(),
        ..PlotSpec::default()
    };
    project.add_graph(root, Some("Fig1"), spec).expect("graph");
    stokesforge_persistence::save(&project, &path).expect("save");
    let reloaded = stokesforge_persistence::load(&path).expect("reload");
    let fig = reloaded.resolve_path("[Fig1]").expect("graph present");
    let stokesforge_core::NodeKind::Graph { spec, .. } =
        reloaded.tree().node(fig).expect("node").kind()
    else {
        panic!("expected a graph");
    };
    let base = spec.base.clone().expect("base");
    assert_eq!(base.title_size, 24.0);
    assert_eq!(base.panel_title_size, 200.0);
    assert_eq!(base.axis_title_size, 4.0);
    assert_eq!(base.label_size, 14.0);
    assert_eq!(
        base.legend_frame_width,
        stokesforge_plot::LegendSpec::MAX_LENGTH
    );
    assert_eq!(base.legend_row_gap, 4.0);
    assert_eq!(base.legend_column_gap, 0.0);
    assert_eq!(base.tick_length, 50.0);
    assert_eq!(base.tick_width, 1.0);
    assert!(base.ink.is_empty());
    let plot = stokesforge_core::resolve::resolve_spec(reloaded.tree(), spec);
    stokesforge_render_svg::render_to_string(
        &plot,
        (480, 360),
        &stokesforge_render::TextMeasurer::default(),
    )
    .expect("a bounded base draws");
}
