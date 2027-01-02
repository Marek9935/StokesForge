//! Witness files of the `.stf` format (S4, #323).
//!
//! `witnesses/v1/project.stf` is what V1 writes for the project of
//! [`witness_project`], which exercises every node type, column type and
//! series type, with non-default values everywhere (a renamed field that falls
//! back to its default value makes the comparison fail). Two guards:
//!
//! - **read back**: the file reads back and gives the expected project, with
//!   its view tables and a clean report;
//! - **drift**: saving the project gives exactly the bytes of the file. A
//!   change to the written format therefore goes through a decision: the
//!   version number goes up (the old witness freezes in its `vN/` folder), or
//!   the change is additive and the witness is regenerated.
//!
//! Regenerate (explicit gesture):
//! `STOKESFORGE_REGENERATE_WITNESSES=1 cargo test -p stokesforge-persistence --test it -- witness_files::regenerate --ignored`

use crate::common;
use std::collections::HashMap;
use std::path::PathBuf;

use common::{fixture_project, non_trivial_spec};
use stokesforge_analysis::correct::CorrectOp;
use stokesforge_analysis::ops::{Operation, Warning};
use stokesforge_core::{
    AuxRef, CalculationDraft, Column, ColumnMeta, ColumnRole, MetaLine, NodeId, NoteValue,
    OutputDraft, Project, ResultValue, SeriesRef, SeriesResult,
};
use stokesforge_persistence::{
    load, load_with_report, save_with_geometries, ViewTables, WindowGeometry, WindowMode,
    WindowView,
};
use stokesforge_plot::{
    ColorUsage, CurveColorSource, GraphTheme, PanelSpec, PlotSpec, PlotType, SavedColors,
    SeriesSpec, ThemeOrigin, ThemePart, ThemeParts, THEMES,
};

fn witnesses_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/witnesses")
}

fn v1_file() -> PathBuf {
    witnesses_dir().join("v1/project.stf")
}

/// Format 2 (#784): only a file with a column that follows an X value.
fn v2_file() -> PathBuf {
    witnesses_dir().join("v2/project.stf")
}

/// [`witness_project`] and a transposed sheet that follows an X value: what
/// makes a file of format 2.
fn witness_v2_project() -> (Project, ViewTables) {
    let (mut project, views) = current_witness_project();
    let root = project.root();
    let book = project
        .add_workbook(root, Some("Cinétique"))
        .expect("workbook");
    let source = project.tree().children(book).expect("sheet")[0];
    let x = add_column(&mut project, source, "Onde", &[400.0, 450.0]);
    project
        .set_column_meta(
            x,
            ColumnMeta {
                role: ColumnRole::X,
                unit: "nm".into(),
                ..Default::default()
            },
        )
        .expect("role set");
    add_column(&mut project, source, "A", &[0.25, 0.5]);
    project.transpose_rows(source, &[1]).expect("transposed");
    (project, views)
}

fn add_column(project: &mut Project, sheet: NodeId, name: &str, values: &[f64]) -> NodeId {
    project
        .add_column(sheet, None, Some(name), Column::from_f64(values))
        .expect("column added")
}

fn versions(project: &Project, ids: &[NodeId]) -> Vec<(NodeId, u64)> {
    ids.iter()
        .map(|id| {
            let column = project.tree().get(*id).ok().and_then(|n| n.as_column());
            (*id, column.expect("column present").version())
        })
        .collect()
}

/// The formula columns of the sheet `Formules` of the witness: name and text in
/// letters. Mirrored, with the expected values, by
/// `stokesforge-session/tests/formula_witness.rs`.
const FORMULA_FAMILIES: [(&str, &str); 14] = [
    ("Operators", "B*2+C-A/2"),
    ("Power", "2^3^2+A^2"),
    (
        "Comparisons",
        "(B>2)+(C<=7)*10+(A==1)*100+(A!=1)*1000+(A>=2)*10000+(A<1)*100000",
    ),
    ("If", "if(A<B, A, B)+if(C>6, 100, 0)"),
    ("RowFunctions1", "sqrt(B*B)+abs(A-2)+sign(A-1)"),
    (
        "RowFunctions2",
        "floor(C/4)+ceil(C/4)+round(C/4, 0)+mod(C, 4)+pow(2, A)+min(A, 1)+max(B, 3)+exp(A*0)+ln(B/B)+cos(A*0)",
    ),
    ("At", "at(B, 1.5)"),
    ("MaxRange", "max(B, 0.5, 2.5)"),
    ("MinAll", "min(B)"),
    ("MeanRange", "mean(B, 0.5, 2.5)"),
    ("SumAll", "sum(C)"),
    ("StdRange", "std(C, -1, 2.5)"),
    ("IntegralAll", "integral(B)"),
    ("IntegralRange", "integral(B, 0.5, 2.5)"),
];

/// `spec` with the curves and the Y axis of its right axis layer put back in
/// the layer it covers.
fn unsplit(mut spec: PlotSpec) -> PlotSpec {
    let mut panels: Vec<PanelSpec> = spec.panels.iter().cloned().collect();
    let layer = panels.remove(1);
    let base = &mut panels[0];
    base.series = layer.series;
    base.right = layer.left;
    base.group_names = layer.group_names;
    base.group_gradients = layer.group_gradients;
    spec.panels = panels.into();
    spec
}

/// The witness project and its view tables. Any change to this function
/// changes the expected bytes: regenerate.
fn witness_project() -> (Project, ViewTables) {
    let mut project = fixture_project();
    let root = project.root();

    // A workbook of measurements: one role per column, a formula, an import
    // source, file metadata.
    let book = project
        .add_workbook(root, Some("Mesures"))
        .expect("workbook");
    let sheet = project.tree().children(book).expect("sheet")[0];
    let x = add_column(&mut project, sheet, "X", &[0.0, 1.0, 2.0]);
    let y1 = add_column(&mut project, sheet, "Y1", &[1.0, 2.0, 3.0]);
    let y2 = add_column(&mut project, sheet, "Y2", &[4.0, 5.0, 6.0]);
    let roles = [
        ColumnRole::X2,
        ColumnRole::Y2,
        ColumnRole::X3,
        ColumnRole::Y3,
        ColumnRole::X4,
        ColumnRole::Y4,
        ColumnRole::Z,
        ColumnRole::XError,
        ColumnRole::YError,
        ColumnRole::Label,
        ColumnRole::None,
    ];
    for (i, role) in roles.into_iter().enumerate() {
        let id = add_column(&mut project, sheet, &format!("R{i}"), &[i as f64]);
        project
            .set_column_meta(
                id,
                ColumnMeta {
                    role,
                    ..Default::default()
                },
            )
            .expect("role set");
    }
    let formula = project
        .tree()
        .formula_from_letters(y2, "A*2+B")
        .expect("formula entered");
    let calculated = add_column(&mut project, sheet, "Calculee", &[0.0, 0.0, 0.0]);
    project
        .set_column_meta(
            calculated,
            ColumnMeta {
                formula: Some(formula),
                unit: "u".into(),
                long_name: "Calculée".into(),
                comment: "par formule".into(),
                display_format: "0.00".into(),
                x_prime: Some(-1.5),
                extension_notes: [(
                    "Baseline".to_string(),
                    [
                        ("order".to_string(), NoteValue::Number(3.0)),
                        ("mode".to_string(), NoteValue::Text("asls".into())),
                    ]
                    .into_iter()
                    .collect(),
                )]
                .into_iter()
                .collect(),
                file_metadata: vec![
                    MetaLine {
                        key: "[Section]".into(),
                        value: String::new(),
                    },
                    MetaLine {
                        key: "XUNITS".into(),
                        value: "NANOMETERS".into(),
                    },
                    MetaLine {
                        key: String::new(),
                        value: "ligne libre".into(),
                    },
                ],
                original_header: vec![
                    MetaLine {
                        key: "Long Name".into(),
                        value: "Longueur d'onde".into(),
                    },
                    MetaLine {
                        key: "Units".into(),
                        value: "nm".into(),
                    },
                ],
                note: "Note libre é".into(),
                imported: true,
                ..Default::default()
            },
        )
        .expect("metadata set");

    // Graphs: the non-trivial spec, and a graph with each series type.
    // #657: Fig1's top axis shows a unit derived from the bottom one, so the
    // witness pins the additive key (the themes below keep their own copy).
    let mut fig1 = non_trivial_spec(x, y1, y2);
    for panel in fig1.panels.iter_mut().filter(|p| p.overlay.is_none()) {
        panel.top.derived = Some(stokesforge_plot::AxisDerivation::NmToWavenumber);
    }
    project.add_graph(root, Some("Fig1"), fig1).expect("graph");
    let series = [
        PlotType::Scatter,
        PlotType::Line,
        PlotType::LineScatter,
        PlotType::Bar,
        PlotType::Histogram,
        PlotType::ErrorBar,
    ]
    .into_iter()
    .map(|plot_type| SeriesSpec {
        plot_type,
        ..SeriesSpec::new_xy(x, y1)
    })
    .collect::<Vec<_>>();
    let mut all_types = PlotSpec::empty("Tous les types").with_panels(vec![PanelSpec {
        series,
        ..PanelSpec::at(0, 0)
    }]);
    // The base of the graph (#634): a value off the constants, so the witness
    // carries every number.
    all_types.base = Some(stokesforge_plot::GraphBase {
        title_size: 30.0,
        legend_swatch_length: 40.0,
        legend_margin: 12.0,
        family: "Fira Sans".into(),
        tick_length: 7.0,
        minor_tick_share: 0.6,
        tick_length_share: 0.08,
        tick_width: 1.5,
        color_bar_thickness: 20.0,
        ink: "#202020".into(),
        ink_background: "#FFFFFFFF".into(),
        ..stokesforge_plot::GraphBase::current()
    });
    project
        .add_graph(root, Some("Fig2"), all_types)
        .expect("graph");

    // An active calculation, then a correction that replaces its data with a
    // frozen reference (hidden workbook, trace, original).
    let calculation_book = project
        .add_workbook(root, Some("Calculs"))
        .expect("workbook");
    let calculation_sheet = project.tree().children(calculation_book).expect("sheet")[0];
    let cx = add_column(&mut project, calculation_sheet, "X", &[1.0, 2.0, 3.0]);
    let cy = add_column(&mut project, calculation_sheet, "Y", &[10.0, 20.0, 30.0]);
    let rx = add_column(&mut project, calculation_sheet, "RX", &[1.0, 2.0, 3.0]);
    let ry = add_column(&mut project, calculation_sheet, "RY", &[2.0, 2.0, 2.0]);
    project
        .add_calculation(CalculationDraft {
            destination: None,
            operation: Operation::Correct {
                op: CorrectOp::Subtract,
            },
            series: vec![SeriesRef {
                x: Some(cx),
                y: cy,
                sigma: None,
            }],
            aux: None,
            references: Vec::new(),
            outputs: vec![OutputDraft {
                series: 0,
                key: "corrected".into(),
                index: None,
                meta: ColumnMeta::default(),
                data: vec![9.0, 18.0, f64::NAN],
            }],
            results: vec![SeriesResult {
                values: vec![
                    ResultValue {
                        key: "count.outside".into(),
                        index: None,
                        value: 1.0,
                        error: None,
                    },
                    ResultValue {
                        key: "param.a".into(),
                        index: Some(2),
                        value: 0.25,
                        error: Some(0.5),
                    },
                ],
                skipped: 3,
                warnings: vec![Warning::NegativeClipped(4), Warning::IrfStepMismatch],
            }],
            auto_recalc: true,
            low_r2_dialog: false,
        })
        .expect("calculation");
    let replaced = versions(&project, &[rx, ry, cx, cy]);
    project
        .replace_analysis_data(
            CalculationDraft {
                destination: None,
                operation: Operation::Correct {
                    op: CorrectOp::Divide,
                },
                series: vec![SeriesRef {
                    x: Some(rx),
                    y: ry,
                    sigma: None,
                }],
                aux: Some(AuxRef { x: Some(cx), y: cy }),
                references: Vec::new(),
                outputs: vec![OutputDraft {
                    series: 0,
                    key: "corrected".into(),
                    index: None,
                    meta: ColumnMeta::default(),
                    data: vec![5.0, 10.0, 15.0],
                }],
                results: vec![SeriesResult::default()],
                auto_recalc: false,
                low_r2_dialog: true,
            },
            &replaced,
        )
        .expect("correction");

    // A linked transposed sheet.
    let source_book = project
        .add_workbook(root, Some("Spectres"))
        .expect("workbook");
    let source = project.tree().children(source_book).expect("sheet")[0];
    for i in 0..3 {
        let mut column = Column::from_f64(&[1.0 + f64::from(i), 5.0]);
        column.set_meta(ColumnMeta {
            x_prime: Some(f64::from(i) * 10.0),
            ..ColumnMeta::default()
        });
        project
            .add_column(source, None, Some(&format!("C{i}")), column)
            .expect("column");
    }
    project.transpose_rows(source, &[0, 1]).expect("transposed");

    // Formulas that read other sheets (#403): `Sheet2!X` in the same workbook,
    // `[Spectres]<sheet>!X` in another one (the additive remote side field), and one
    // of them read row by row (#556).
    let sheet_name =
        |project: &Project, id: NodeId| project.tree().get(id).expect("sheet").name().to_string();
    let remote_sheet = project
        .add_worksheet(book, Some("Distante"))
        .expect("sheet");
    add_column(&mut project, remote_sheet, "Lue", &[7.0, 8.0, 9.0]);
    let own = sheet_name(&project, sheet);
    let other = sheet_name(&project, source);
    for (name, text) in [
        ("DansClasseur", format!("A+max({own}!A)")),
        ("AutreClasseur", format!("max([Spectres]{other}!A)")),
        // Read row by row (#556): the column of another sheet as an own one.
        ("LigneParLigne", format!("{own}!A + 1")),
    ] {
        let id = add_column(&mut project, remote_sheet, name, &[0.0, 0.0, 0.0]);
        let formula = project
            .tree()
            .formula_from_letters(id, &text)
            .expect("remote formula entered");
        assert!(!formula.remote_refs().is_empty(), "{text}");
        project
            .set_column_meta(
                id,
                ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            )
            .expect("formula set");
    }

    // One formula column per family of the grammar, on a sheet of its own (not
    // transposed: #430): operators, `^`, comparisons, `if`, row-wise functions,
    // and the column functions with an X range. The data are chosen so that the
    // golden test of the session (`formula_witness.rs`) computes every result by
    // hand: A is the X of B.
    let formulas_sheet = project
        .add_worksheet(book, Some("Formules"))
        .expect("sheet");
    let fx = add_column(&mut project, formulas_sheet, "A", &[0.0, 1.0, 2.0, 3.0]);
    project
        .set_column_meta(
            fx,
            ColumnMeta {
                role: ColumnRole::X,
                ..Default::default()
            },
        )
        .expect("role set");
    add_column(&mut project, formulas_sheet, "B", &[1.0, 2.0, 4.0, 8.0]);
    add_column(&mut project, formulas_sheet, "C", &[3.0, 5.0, 7.0, 9.0]);
    for (name, text) in FORMULA_FAMILIES {
        let id = add_column(&mut project, formulas_sheet, name, &[0.0; 4]);
        let formula = project
            .tree()
            .formula_from_letters(id, text)
            .expect("family formula entered");
        project
            .set_column_meta(
                id,
                ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            )
            .expect("formula set");
    }

    project.set_saved_colors(
        SavedColors::default()
            .with_added(ColorUsage::Curves, "#ff0000")
            .with_added(ColorUsage::Text, "#20202080")
            .with_added(ColorUsage::Background, "#ffffff00")
            .with_gradient_added("Chaud", &["#000000".to_string(), "#ff0000".to_string()]),
    );

    // Graph themes saved in the project (#540): one captured from a graph, one
    // of colours only, in an order that is not the alphabetical one.
    // The theme keeps the axis digits of the graph it came from (#689): taken
    // from a spec at the default, so the digits stay out of the frozen bytes.
    // A theme has no right axis layer of its own here: it is the graph as a
    // theme captured before #769 holds it, one layer per cell (#769 never
    // splits a theme).
    let mut themed_spec = unsplit(non_trivial_spec(x, y1, y2));
    for panel in themed_spec.panels.iter_mut() {
        panel.left.tick_label_digits = 2;
        panel.top.tick_label_notation = stokesforge_plot::TickNotation::Automatic;
    }
    project
        .set_project_themes(vec![
            GraphTheme {
                origin: ThemeOrigin::Default,
                ..GraphTheme::capture_with_parts(
                    "Zeta thesis",
                    &common::as_read_back(themed_spec),
                    ThemeParts::of(&[ThemePart::Colours, ThemePart::Curves, ThemePart::Size]),
                )
            },
            GraphTheme {
                origin: ThemeOrigin::User,
                ..GraphTheme::from_colors("Dark copy", &THEMES[1])
            },
            // The same name as the first, from another origin (#649).
            GraphTheme {
                origin: ThemeOrigin::User,
                ..GraphTheme::from_colors("Zeta thesis", &THEMES[0])
            },
        ])
        .expect("project themes");

    // The graph Fig1 follows the first of them (#635): the link is the id the
    // project allocated to the theme.
    let zeta = project.tree().project_themes()[0].id.expect("theme id");
    let fig1 = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut followed = match project.tree().node(fig1).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    followed.theme = Some(zeta);
    project.set_plot_spec(fig1, followed).expect("link set");

    // Script Settings (#548): a raw TOML text kept as written, CRLF and
    // Unicode included.
    project
        .add_script_settings(
            root,
            Some("Settings1"),
            "# Réglages\r\n[fit]\r\nname = \"Lorentz é\"\r\n",
        )
        .expect("script settings");

    // A folder shown in manual order (#425), next to the automatic ones.
    let manual = project.add_folder(root, "Hand-ordered").expect("folder");
    project
        .set_folder_manual_order(manual, true)
        .expect("manual order");

    // A linear combination (#644), added last so that no identifier of the
    // calculations above moves: two references, each on its own X.
    let combination_book = project
        .add_workbook(root, Some("Combinaison"))
        .expect("workbook");
    let combination_sheet = project.tree().children(combination_book).expect("sheet")[0];
    let kx = add_column(
        &mut project,
        combination_sheet,
        "X",
        &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
    );
    let ky = add_column(
        &mut project,
        combination_sheet,
        "Y",
        &[1.3, 2.4, 3.9, 6.2, 9.3, 13.0],
    );
    let s1 = add_column(
        &mut project,
        combination_sheet,
        "S1",
        &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
    );
    let s2 = add_column(
        &mut project,
        combination_sheet,
        "S2",
        &[0.0, 1.0, 4.0, 9.0, 16.0, 25.0],
    );
    project
        .add_calculation(CalculationDraft {
            destination: None,
            operation: Operation::Combination {
                non_negative: true,
                range: Some((0.5, 4.5)),
                residuals: true,
            },
            series: vec![SeriesRef {
                x: Some(kx),
                y: ky,
                sigma: None,
            }],
            aux: None,
            references: vec![AuxRef { x: Some(kx), y: s1 }, AuxRef { x: None, y: s2 }],
            outputs: vec![OutputDraft {
                series: 0,
                key: "fit".into(),
                index: None,
                meta: ColumnMeta::default(),
                data: vec![f64::NAN, 2.5, 3.9, 6.1, 9.2, f64::NAN],
            }],
            results: vec![SeriesResult {
                values: vec![
                    ResultValue {
                        key: "param.w1".into(),
                        index: None,
                        value: 0.75,
                        error: Some(0.125),
                    },
                    ResultValue {
                        key: "param.w2".into(),
                        index: None,
                        value: 0.0,
                        error: None,
                    },
                ],
                skipped: 0,
                warnings: vec![],
            }],
            auto_recalc: true,
            low_r2_dialog: true,
        })
        .expect("combination");

    // View tables: more than two windows, so that the order matters.
    let mut window_geometries = HashMap::new();
    let mut column_widths = HashMap::new();
    for (rank, id) in project.tree().walk_all().into_iter().take(20).enumerate() {
        window_geometries.insert(
            id,
            WindowGeometry {
                x: rank as f64 * 3.5,
                y: rank as f64 + 0.25,
                width: 420.0,
                height: 310.5,
                view: Some(WindowView {
                    mode: [WindowMode::Open, WindowMode::Maximized, WindowMode::Closed][rank % 3],
                    collapsed: rank % 2 == 0,
                    stack: rank as u32,
                }),
            },
        );
        column_widths.insert(id, 40.0 + rank as f32 * 1.5);
    }
    (
        project,
        ViewTables {
            window_geometries,
            column_widths,
        },
    )
}

/// [`witness_project`] with the keys newer than the frozen witnesses: Fig1's
/// legend lists the whole figure, and its free text and shape are fixed to the
/// plot frame (#775).
fn current_witness_project() -> (Project, ViewTables) {
    with_fig1(legend_witness_project(), |spec| {
        for panel in spec.panels.iter_mut() {
            for text in &mut panel.annotations {
                text.frame_corner = Some(stokesforge_plot::LegendPosition::BottomRight);
            }
            for shape in &mut panel.shapes {
                shape.frame_corner = Some(stokesforge_plot::LegendPosition::TopLeft);
            }
        }
    })
}

/// [`current_witness_project`] without the fixed objects.
fn legend_witness_project() -> (Project, ViewTables) {
    with_fig1(witness_project(), |spec| {
        spec.set_legend_whole_figure(0, true);
    })
}

fn with_fig1(
    (mut project, views): (Project, ViewTables),
    edit: impl FnOnce(&mut stokesforge_plot::PlotSpec),
) -> (Project, ViewTables) {
    let root = project.root();
    let graph = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut spec = match project.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    edit(&mut spec);
    project.set_plot_spec(graph, spec).expect("spec set");
    (project, views)
}

fn witness_project_bytes() -> Vec<u8> {
    bytes_of(current_witness_project())
}

fn bytes_of((project, views): (Project, ViewTables)) -> Vec<u8> {
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("project.stf");
    save_with_geometries(&project, &views, &path).expect("save");
    std::fs::read(&path).expect("read")
}

/// `path` reads back clean as [`witness_project`].
fn assert_reads_as_the_witness_project(path: &std::path::Path) {
    assert_reads_as(path, witness_project());
}

fn assert_reads_as(path: &std::path::Path, (mut expected, expected_views): (Project, ViewTables)) {
    // The axis unit of the fixture reads back folded into its title (#506); the
    // file itself keeps writing it (the next test).
    let root = expected.root();
    let graph = expected
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let spec = match expected.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    expected
        .set_plot_spec(graph, common::as_read_back(spec))
        .expect("spec set");
    let (read_back, views, report) = load_with_report(path).expect("the witness reads back");
    assert!(report.is_clean(), "{report:?}");
    assert!(
        *read_back.tree() == *expected.tree(),
        "the tree read back differs from the expected project"
    );
    assert_eq!(read_back.next_id_hint(), expected.next_id_hint());
    assert_eq!(views.window_geometries, expected_views.window_geometries);
    assert_eq!(views.column_widths, expected_views.column_widths);
}

#[test]
fn the_v2_witness_reads_back_and_is_what_is_written() {
    assert_reads_as(&v2_file(), witness_v2_project());
    let file = std::fs::read(v2_file()).expect("witness present");
    assert_eq!(file[4..8], 2u32.to_le_bytes());
    assert!(
        bytes_of(witness_v2_project()) == file,
        "format 2 drifted, see docs/persistence.md, « Version rule »"
    );
}

#[test]
fn the_v1_witness_reads_back_and_gives_the_expected_project() {
    assert_reads_as(&v1_file(), current_witness_project());
}

/// The V1 witness as it was before right axis layers (#769): Fig1 holds a
/// curve, a free text and a shape on the right scale of an ordinary layer, its
/// title is anchored on it, and its group has a colour bar segment there. It
/// reads back as the current project, which draws them in a right axis layer.
#[test]
fn a_file_with_a_right_axis_inside_a_layer_reads_back_as_a_right_axis_layer() {
    assert_reads_as_the_witness_project(
        &witnesses_dir()
            .join("v1-before-right-axis-layers")
            .join("project.stf"),
    );
}

/// The V1 witness as it was before the project themes (#540): an additive
/// field is absent from it, and it reads back with no theme and a clean report.
#[test]
fn a_file_written_before_the_project_themes_reads_back_without_any() {
    let path = witnesses_dir().join("v1-before-themes").join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    assert!(read_back.tree().project_themes().is_empty());
    // The current witness carries them, in order.
    let (current, _, _) = load_with_report(&v1_file()).expect("current witness");
    let names: Vec<&str> = current
        .tree()
        .project_themes()
        .iter()
        .map(|theme| theme.name.as_str())
        .collect();
    assert_eq!(names, ["Zeta thesis", "Dark copy", "Zeta thesis"]);
}

/// The V1 witness as it was before the theme parts (#635): its themes carry no
/// parts and no id, its graphs no theme link and its series no colour source.
/// It reads back clean with the legacy rules: a captured theme sets everything
/// but the curves, a colours-only one sets Colours, every theme gets an id
/// (distinct), no graph follows a theme, and a curve is Automatic exactly when
/// its colour is the palette colour of its rank.
#[test]
fn a_file_written_before_the_theme_parts_reads_back_with_the_legacy_rules() {
    let path = witnesses_dir()
        .join("v1-before-theme-parts")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let themes = read_back.tree().project_themes();
    assert_eq!(themes[0].name, "Zeta thesis");
    assert_eq!(themes[0].parts, ThemeParts::LEGACY_FULL);
    assert_eq!(themes[1].parts, ThemeParts::only(ThemePart::Colours));
    let ids: Vec<_> = themes.iter().map(|theme| theme.id).collect();
    assert!(
        ids.iter().all(Option::is_some) && ids[0] != ids[1],
        "{ids:?}"
    );
    // The allocator resumes beyond them (invariant 7).
    let highest = ids.iter().flatten().map(|id| id.raw()).max().expect("ids");
    assert!(read_back.next_id_hint() > highest);
    let mut series_seen = 0;
    for (_, node) in read_back.tree().iter() {
        if let stokesforge_core::NodeKind::Graph { spec, .. } = node.kind() {
            assert_eq!(spec.theme, None);
            for panel in spec.panels.iter() {
                for (rank, series) in panel.series.iter().enumerate() {
                    series_seen += 1;
                    let automatic = series
                        .line
                        .color
                        .eq_ignore_ascii_case(stokesforge_plot::palette_color(rank));
                    let expected = if automatic {
                        CurveColorSource::Automatic
                    } else {
                        CurveColorSource::Picked
                    };
                    assert_eq!(series.color_source, expected, "rank {rank}");
                }
            }
        }
    }
    assert!(series_seen > 0);
}

/// The V1 witness as it was before the theme origin (#649): its themes carry no
/// origin, so every one reads back as File, and the file stays clean.
#[test]
fn a_file_written_before_the_theme_origin_reads_back_as_file_copies() {
    let path = witnesses_dir()
        .join("v1-before-theme-origin")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let themes = read_back.tree().project_themes();
    assert_eq!(themes.len(), 2);
    assert!(themes.iter().all(|theme| theme.origin == ThemeOrigin::File));
}

/// The current witness carries the new fields: parts, ids, the link of the
/// graph Fig1 to the first theme, and a colour source of each kind.
#[test]
fn the_current_witness_carries_the_theme_parts_the_link_and_the_colour_sources() {
    let (current, _, _) = load_with_report(&v1_file()).expect("current witness");
    let themes = current.tree().project_themes();
    assert_eq!(
        themes[0].parts,
        ThemeParts::of(&[ThemePart::Colours, ThemePart::Curves, ThemePart::Size])
    );
    assert_eq!(themes[1].parts, ThemeParts::only(ThemePart::Colours));
    // Origins (#649): two copies share the name "Zeta thesis".
    let origins: Vec<(&str, ThemeOrigin)> = themes
        .iter()
        .map(|theme| (theme.name.as_str(), theme.origin))
        .collect();
    assert_eq!(
        origins,
        [
            ("Zeta thesis", ThemeOrigin::Default),
            ("Dark copy", ThemeOrigin::User),
            ("Zeta thesis", ThemeOrigin::User),
        ]
    );
    let root = current.root();
    let fig1 = current
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let spec = match current.tree().node(fig1).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    assert_eq!(spec.theme, themes[0].id);
    assert!(spec.theme.is_some());
    let sources: Vec<CurveColorSource> = spec
        .panels
        .iter()
        .flat_map(|panel| panel.series.iter().map(|series| series.color_source))
        .collect();
    assert!(sources.contains(&CurveColorSource::Picked));
    assert!(sources.contains(&CurveColorSource::FromTheme));
}

/// The V1 witness as it was before the column source was removed (#633): its
/// sourced column still carries `import_source`, which is read and ignored. It
/// loads clean, the sourced column reads as imported and no other does.
#[test]
fn a_file_written_with_a_column_source_reads_back_as_imported() {
    let path = witnesses_dir()
        .join("v1-before-source-removal")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let imported: Vec<String> = read_back
        .tree()
        .iter()
        .filter_map(|(_, node)| node.as_column())
        .filter(|column| column.meta().imported)
        .map(|column| column.meta().note.clone())
        .collect();
    assert_eq!(imported, ["Note libre é"]);
}

/// The V1 witness as it was before the notes of extensions (#616): the
/// additive column field is absent from it, and it reads back clean with
/// empty notes everywhere.
#[test]
fn a_file_written_before_the_extension_notes_reads_back_without_any() {
    let path = witnesses_dir()
        .join("v1-before-extension-notes")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let any_notes = |project: &stokesforge_core::Project| {
        project.tree().walk_all().into_iter().any(|id| {
            project
                .tree()
                .node(id)
                .and_then(|node| node.as_column())
                .is_some_and(|column| !column.meta().extension_notes.is_empty())
        })
    };
    assert!(!any_notes(&read_back));
    // The current witness carries two entries on one column.
    let (current, _, _) = load_with_report(&v1_file()).expect("current witness");
    assert!(any_notes(&current));
}

/// The V1 witness as it was before the original header and the free note of a
/// column (#565): the additive column fields are absent from it, and it reads
/// back clean with both empty everywhere.
#[test]
fn a_file_written_before_the_column_notes_reads_back_without_any() {
    let path = witnesses_dir()
        .join("v1-before-column-notes")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let any = |project: &stokesforge_core::Project| {
        project.tree().walk_all().into_iter().any(|id| {
            project
                .tree()
                .node(id)
                .and_then(|node| node.as_column())
                .is_some_and(|column| {
                    !column.meta().note.is_empty() || !column.meta().original_header.is_empty()
                })
        })
    };
    assert!(!any(&read_back));
    // The current witness carries both on one column.
    let (current, _, _) = load_with_report(&v1_file()).expect("current witness");
    assert!(any(&current));
}

/// The V1 witness as it was before Script Settings (#548): the kind is
/// absent from it, and it reads back clean with none.
#[test]
fn a_file_written_before_script_settings_reads_back_without_any() {
    let path = witnesses_dir()
        .join("v1-before-script-settings")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    assert!(read_back.resolve_path("[Settings1]").is_err());
    // The current witness carries one, text intact.
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    let id = current.resolve_path("[Settings1]").expect("settings");
    match current.tree().get(id).expect("node").kind() {
        stokesforge_core::NodeKind::ScriptSettings { text, .. } => {
            assert_eq!(text, "# Réglages\r\n[fit]\r\nname = \"Lorentz é\"\r\n");
        }
        other => panic!("expected script settings, got {other:?}"),
    }
}

/// The V1 witness as it was before the graph font and text scale (#545): the
/// fields are absent from it, so it reads back with the default font, 100 %,
/// and free texts that keep their stored size (they do not follow the graph).
#[test]
fn a_file_written_before_the_graph_text_settings_reads_back_unchanged() {
    let path = witnesses_dir()
        .join("v1-before-text-settings")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let mut graphs = 0;
    for (_, node) in read_back.tree().iter() {
        let stokesforge_core::NodeKind::Graph { spec, .. } = node.kind() else {
            continue;
        };
        graphs += 1;
        assert!(spec.text_font.is_empty());
        assert_eq!(spec.text_scale, None);
        assert_eq!(spec.graph_text(), stokesforge_plot::GraphText::NEUTRAL);
        for panel in spec.panels.iter() {
            assert!(panel.annotations.iter().all(|a| !a.follows_graph_size));
        }
    }
    assert!(graphs > 0);
}

#[test]
fn the_written_format_does_not_drift_without_a_version_change() {
    let file = std::fs::read(v1_file()).expect("witness present");
    assert!(
        witness_project_bytes() == file,
        "the written format changed: if intended, bump the version number \
         (removal, rename, change of meaning) or regenerate the witness \
         (addition), see docs/persistence.md, « Version rule »"
    );
}

/// The V1 witness as it was before the base of the graphs (#634): the field is
/// absent from it, so every graph reads back with none (today's constants,
/// fixed at opening by the application), and the current witness carries one.
#[test]
fn a_file_written_before_the_graph_base_reads_back_without_one() {
    let path = witnesses_dir()
        .join("v1-before-graph-base")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let bases = |project: &Project| -> Vec<Option<stokesforge_plot::GraphBase>> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => Some(spec.base.clone()),
                _ => None,
            })
            .collect()
    };
    let old = bases(&read_back);
    assert!(!old.is_empty() && old.iter().all(Option::is_none));
    let (current, _, _) = load_with_report(&v1_file()).expect("current witness");
    let base = bases(&current)
        .into_iter()
        .flatten()
        .next()
        .expect("a base in the current witness");
    assert_eq!(base.title_size, 30.0);
    assert_eq!(base.legend_swatch_length, 40.0);
    assert_eq!(base.legend_margin, 12.0);
    assert_eq!(base.family, "Fira Sans");
    assert_eq!(base.tick_length, 7.0);
    assert_eq!(base.ink_background, "#FFFFFFFF");
}

/// The V1 witness as it was before the Ln and Log2 axis scales (#656): it has
/// no `scale_kind` key and only Linear and Log axes, and reads back clean; the
/// current witness carries an Ln axis, written as `Log` for an older reader.
#[test]
fn a_file_written_before_the_axis_scales_reads_back_unchanged() {
    use stokesforge_plot::AxisScale;
    let path = witnesses_dir()
        .join("v1-before-axis-scales")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let scales = |project: &Project| -> Vec<AxisScale> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [panel.bottom.scale, panel.left.scale, panel.right.scale]
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    let old = scales(&read_back);
    assert!(old.contains(&AxisScale::Log));
    assert!(old
        .iter()
        .all(|scale| matches!(scale, AxisScale::Linear | AxisScale::Log)));
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    assert!(scales(&current).contains(&AxisScale::Ln));
}

/// The V1 witness as it was with only the Ln and Log2 scales (#656, first lot):
/// `scale_kind` is there, `scale_offset` is not. It reads back clean, and the
/// current witness carries an Offset Reciprocal axis with its offset and a
/// Probability axis, both written as `Linear` for an older reader.
#[test]
fn a_file_written_before_the_offset_scales_reads_back_unchanged() {
    use stokesforge_plot::AxisScale;
    let path = witnesses_dir()
        .join("v1-before-more-axis-scales")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let axes = |project: &Project| -> Vec<(AxisScale, f64)> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [&panel.bottom, &panel.left, &panel.right, &panel.top]
                            .map(|axis| (axis.scale, axis.scale_offset))
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    let old = axes(&read_back);
    assert!(old.iter().any(|(scale, _)| *scale == AxisScale::Ln));
    assert!(old.iter().all(|(scale, offset)| {
        matches!(
            scale,
            AxisScale::Linear | AxisScale::Log | AxisScale::Ln | AxisScale::Log2
        ) && *offset == stokesforge_plot::DEFAULT_SCALE_OFFSET
    }));
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    let now = axes(&current);
    assert!(now.contains(&(AxisScale::OffsetReciprocal, 273.15)));
    assert!(now
        .iter()
        .any(|(scale, _)| *scale == AxisScale::Probability));
}

/// The V1 witness as it was before the legend margin (#663): its base has no
/// `legend_margin` (read as 8, the constant it was drawn with) and its legend
/// holds a place the software wrote (`anchor_auto`), which reads as no anchor.
/// Saving what was read writes neither again.
#[test]
fn a_file_written_before_the_legend_margin_reads_back_at_8_with_no_automatic_place() {
    let path = witnesses_dir()
        .join("v1-before-legend-margin")
        .join("project.stf");
    let (read_back, views, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let legends = |project: &Project| -> Vec<Option<stokesforge_plot::TextAnchor>> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().map(|panel| panel.legend.legacy_anchor))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(
        !legends(&read_back).is_empty() && legends(&read_back).iter().all(Option::is_none),
        "the automatic place of the old file is not kept"
    );
    let margins: Vec<f64> = read_back
        .tree()
        .iter()
        .filter_map(|(_, node)| match node.kind() {
            stokesforge_core::NodeKind::Graph { spec, .. } => spec.base.as_ref(),
            _ => None,
        })
        .map(|base| base.legend_margin)
        .collect();
    assert!(!margins.is_empty() && margins.iter().all(|m| *m == 8.0));
    let dir = tempfile::tempdir().expect("temporary directory");
    let again = dir.path().join("again.stf");
    save_with_geometries(&read_back, &views, &again).expect("re-save");
    let (reloaded, _, report) = load_with_report(&again).expect("reload");
    assert!(report.is_clean(), "{report:?}");
    assert!(legends(&reloaded).iter().all(Option::is_none));
}

/// The V1 witness as it was before the legend offset (#663): no legend holds
/// an offset, the old data anchor of panel A is read as `legacy_anchor`, and
/// saving what was read keeps it so (the record writes no `offset` key,
/// see `convert::tests`). The current witness carries
/// one offset (panel B).
#[test]
fn a_file_written_before_the_legend_offset_reads_back_with_none() {
    let path = witnesses_dir()
        .join("v1-before-legend-offset")
        .join("project.stf");
    let (read_back, views, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    // The tree is walked in no fixed order: compare the legends as a sorted list.
    let legends = |project: &Project| -> Vec<stokesforge_plot::LegendSpec> {
        let mut found: Vec<stokesforge_plot::LegendSpec> = project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().map(|panel| panel.legend.clone()))
                }
                _ => None,
            })
            .flatten()
            .collect();
        found.sort_by_key(|legend| format!("{legend:?}"));
        found
    };
    let old = legends(&read_back);
    assert!(!old.is_empty() && old.iter().all(|l| l.offset.is_none()));
    assert!(old.iter().any(|l| l.legacy_anchor.is_some()));
    let (current, _, _) = load_with_report(&v1_file()).expect("the current witness");
    assert!(legends(&current).iter().any(|l| l.offset.is_some()));
    let dir = tempfile::tempdir().expect("temporary directory");
    let again = dir.path().join("again.stf");
    save_with_geometries(&read_back, &views, &again).expect("re-save");
    let (reloaded, _, _) = load_with_report(&again).expect("reload");
    assert_eq!(legends(&reloaded), old);
}

/// The V1 witness as it was before the colour and the dash of a reference line
/// (#686): both keys are absent, so its line reads back automatic; the current
/// witness carries a red dashed one.
#[test]
fn a_file_written_before_the_reference_line_styles_reads_back_automatic() {
    let styles = |path: PathBuf| {
        let (project, _, report) = load_with_report(&path).expect("the witness reads back");
        assert!(report.is_clean(), "{report:?}");
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => Some(
                    spec.panels
                        .iter()
                        .flat_map(|panel| panel.left.reference_lines.clone())
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .flatten()
            .map(|line| (line.value, line.color, line.style))
            .collect::<Vec<_>>()
    };
    let old = witnesses_dir()
        .join("v1-before-reference-line-styles")
        .join("project.stf");
    assert_eq!(
        styles(old),
        vec![(100.0, String::new(), stokesforge_plot::LineStyle::Solid)]
    );
    assert_eq!(
        styles(v1_file()),
        vec![(
            100.0,
            "#cc0000".to_string(),
            stokesforge_plot::LineStyle::Dash
        )]
    );
}

/// The V1 witness as it was before the reference lines (#665): the key is
/// absent from it, it reads back clean with empty lists, and saving what was
/// read gives its bytes again. The current witness carries one line.
#[test]
fn a_file_written_before_the_reference_lines_reads_back_without_any() {
    let path = witnesses_dir()
        .join("v1-before-reference-lines")
        .join("project.stf");
    let (read_back, views, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let lines = |project: &Project| -> Vec<f64> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [&panel.bottom, &panel.left, &panel.right, &panel.top]
                            .into_iter()
                            .flat_map(|axis| axis.reference_lines.iter().map(|line| line.value))
                            .collect::<Vec<_>>()
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(lines(&read_back).is_empty());
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(lines(&current), vec![100.0]);
    // The key is additive: the current witness project without its line reads
    // back without one, and what was read from the frozen file writes no line
    // either.
    let (mut project, project_views) = witness_project();
    let root = project.root();
    let graph = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut spec = match project.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    for panel in spec.panels.iter_mut() {
        panel.left.reference_lines.clear();
        // The factor of #676 came after the lines.
        panel.bottom.tick_label_factor = 1.0;
    }
    project.set_plot_spec(graph, spec).expect("spec set");
    let dir = tempfile::tempdir().expect("temporary directory");
    let without = dir.path().join("without.stf");
    save_with_geometries(&project, &project_views, &without).expect("save");
    // The bytes of the frozen file cannot be compared since #663: the base now
    // writes `legend_margin`. The key stays additive: a project without a line
    // reads back without one.
    let (without_back, _, report) = load_with_report(&without).expect("reload");
    assert!(report.is_clean(), "{report:?}");
    assert!(lines(&without_back).is_empty());
    let again = dir.path().join("again.stf");
    save_with_geometries(&read_back, &views, &again).expect("re-save");
    let (reloaded, _, report) = load_with_report(&again).expect("reload");
    assert!(report.is_clean(), "{report:?}");
    assert!(lines(&reloaded).is_empty());
}

/// The V1 witness as it was before the tick label factor (#676):
/// the key is absent, it reads back clean with a factor of 1, and the current
/// witness carries 100. The key is additive: the current project without it
/// does not write it and reads as the frozen file.
#[test]
fn a_file_written_before_the_tick_label_factor_reads_back_with_a_factor_of_one() {
    let path = witnesses_dir()
        .join("v1-before-tick-label-factor")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let axes = |project: &Project| -> Vec<f64> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [&panel.bottom, &panel.left, &panel.right, &panel.top]
                            .map(|axis| axis.tick_label_factor)
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(axes(&read_back).iter().all(|factor| *factor == 1.0));
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    assert!(axes(&current).contains(&100.0));
    let (mut project, project_views) = witness_project();
    let root = project.root();
    let graph = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut spec = match project.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    for panel in spec.panels.iter_mut() {
        panel.bottom.tick_label_factor = 1.0;
        // The digits and the notation of #689 came after the factor.
        panel.left.tick_label_digits = 2;
        panel.top.tick_label_notation = stokesforge_plot::TickNotation::Automatic;
        // The derived unit of #657 came after the factor.
        panel.top.derived = None;
        // The colour and the dash of #686 came after all of these.
        for line in &mut panel.left.reference_lines {
            *line = stokesforge_plot::ReferenceLine::new(line.value);
        }
    }
    project.set_plot_spec(graph, spec).expect("spec set");
    let dir = tempfile::tempdir().expect("temporary directory");
    let without = dir.path().join("without.stf");
    save_with_geometries(&project, &project_views, &without).expect("save");
    assert_reads_the_same_without_new_keys(&without, &path, &["tick_label_factor"]);
}

/// The V1 witness as it was before the derived top axis unit (#657): the key
/// is absent, it reads back clean with no derived unit, and the current
/// witness carries one. The key is additive: the current project without it
/// does not write it and reads as the frozen file.
#[test]
fn a_file_written_before_the_derived_unit_reads_back_without_one() {
    let path = witnesses_dir()
        .join("v1-before-derived-unit")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let units = |project: &Project| -> Vec<Option<stokesforge_plot::AxisDerivation>> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().map(|panel| panel.top.derived))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(units(&read_back).iter().all(Option::is_none));
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    assert!(units(&current).contains(&Some(stokesforge_plot::AxisDerivation::NmToWavenumber)));
    let (mut project, project_views) = witness_project();
    let root = project.root();
    let graph = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut spec = match project.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    for panel in spec.panels.iter_mut() {
        panel.left.tick_label_digits = 2;
        panel.top.tick_label_notation = stokesforge_plot::TickNotation::Automatic;
        panel.top.derived = None;
        // The colour and the dash of #686 came after all of these.
        for line in &mut panel.left.reference_lines {
            *line = stokesforge_plot::ReferenceLine::new(line.value);
        }
    }
    project.set_plot_spec(graph, spec).expect("spec set");
    let dir = tempfile::tempdir().expect("temporary directory");
    let without = dir.path().join("without.stf");
    save_with_geometries(&project, &project_views, &without).expect("save");
    assert_reads_the_same_without_new_keys(&without, &path, &["derived"]);
}

/// The V1 witness as it was before the tick label digits and notation (#689):
/// the keys are absent, it reads back clean with the default 2 digits and the
/// Automatic notation, and the current witness carries 4 digits and a
/// Scientific axis. The keys are additive: the current project at the defaults
/// does not write them and reads as the frozen file. Witness: a key written at
/// its default.
#[test]
fn a_file_written_before_the_tick_label_digits_reads_back_with_two_digits() {
    let path = witnesses_dir()
        .join("v1-before-tick-label-digits")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let axes = |project: &Project| -> Vec<usize> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [&panel.bottom, &panel.left, &panel.right, &panel.top]
                            .map(|axis| axis.tick_label_digits())
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(axes(&read_back).iter().all(|digits| *digits == 2));
    let notations = |project: &Project| -> Vec<stokesforge_plot::TickNotation> {
        project
            .tree()
            .iter()
            .filter_map(|(_, node)| match node.kind() {
                stokesforge_core::NodeKind::Graph { spec, .. } => {
                    Some(spec.panels.iter().flat_map(|panel| {
                        [&panel.bottom, &panel.left, &panel.right, &panel.top]
                            .map(|axis| axis.tick_label_notation)
                    }))
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(notations(&read_back)
        .iter()
        .all(|notation| *notation == stokesforge_plot::TickNotation::Automatic));
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    assert!(axes(&current).contains(&4));
    assert!(notations(&current).contains(&stokesforge_plot::TickNotation::Scientific));
    let (mut project, project_views) = witness_project();
    let graphs: Vec<_> = project
        .tree()
        .iter()
        .filter(|(_, node)| matches!(node.kind(), stokesforge_core::NodeKind::Graph { .. }))
        .map(|(id, _)| id)
        .collect();
    for graph in graphs {
        let mut spec = match project.tree().node(graph).expect("node").kind() {
            stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
            other => panic!("expected a graph, got {other:?}"),
        };
        for panel in spec.panels.iter_mut() {
            panel.left.tick_label_digits = 2;
            panel.top.tick_label_notation = stokesforge_plot::TickNotation::Automatic;
            panel.top.derived = None;
            // The colour and the dash of #686 came after all of these.
            for line in &mut panel.left.reference_lines {
                *line = stokesforge_plot::ReferenceLine::new(line.value);
            }
        }
        project.set_plot_spec(graph, spec).expect("spec set");
    }
    let dir = tempfile::tempdir().expect("temporary directory");
    let without = dir.path().join("without.stf");
    save_with_geometries(&project, &project_views, &without).expect("save");
    assert_reads_the_same_without_new_keys(
        &without,
        &path,
        &["tick_label_digits", "tick_label_notation"],
    );
}

/// `without` (the current project with a feature left at its default) writes
/// none of the keys of that feature and reads back as the frozen file
/// `frozen`. Not a byte comparison: the frozen files hold a right axis inside a
/// layer, which this version no longer writes (#769).
fn assert_reads_the_same_without_new_keys(
    without: &std::path::Path,
    frozen: &std::path::Path,
    keys: &[&str],
) {
    let bytes = std::fs::read(without).expect("bytes");
    for key in keys {
        assert!(
            !bytes.windows(key.len()).any(|w| w == key.as_bytes()),
            "{key} is written at its default"
        );
    }
    let tree = |path| load(path).expect("reads").tree().clone();
    assert!(
        tree(without) == tree(frozen),
        "{without:?} and {frozen:?} read differently"
    );
}

#[test]
#[ignore = "explicit gesture: regenerates the witness of the current format"]
fn regenerate() {
    assert!(
        std::env::var_os("STOKESFORGE_REGENERATE_WITNESSES").is_some(),
        "set STOKESFORGE_REGENERATE_WITNESSES=1"
    );
    for (path, bytes) in [
        (v1_file(), witness_project_bytes()),
        (v2_file(), bytes_of(witness_v2_project())),
    ] {
        std::fs::create_dir_all(path.parent().expect("folder")).expect("creation");
        std::fs::write(&path, bytes).expect("write");
    }
}

/// The V1 witness as it was before the linear combination (#644): the
/// `references` field is absent from it, and it reads back clean with the
/// same calculations as the current witness, minus the combination.
#[test]
fn a_file_written_before_the_linear_combination_reads_back_without_one() {
    let path = witnesses_dir()
        .join("v1-before-combination")
        .join("project.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let (current, _, report) = load_with_report(&v1_file()).expect("current witness");
    assert!(report.is_clean(), "{report:?}");
    let combinations = |project: &Project| {
        project
            .tree()
            .calculations()
            .values()
            .filter(|c| !c.references.is_empty())
            .count()
    };
    assert_eq!(combinations(&read_back), 0);
    assert_eq!(combinations(&current), 1);
    // The calculations of the old file are the others, untouched: same
    // identifiers, same content, so the bytes of their records did not move.
    for (id, old) in read_back.tree().calculations() {
        assert_eq!(current.tree().calculation(*id), Some(old), "{id:?}");
    }
    assert_eq!(
        current.tree().calculations().len(),
        read_back.tree().calculations().len() + 1
    );
}

/// A file written when axis layers had legends of their own (#775): its plot's
/// legend is hidden and that of the right axis layer is shown, bottom left on
/// two columns. It reads back with that legend moved to the plot, the same
/// lines listed and the axis legend hidden.
#[test]
fn a_file_with_only_an_axis_legend_shown_reads_back_with_it_on_the_plot() {
    let path = witnesses_dir()
        .join("v1-before-plot-legend")
        .join("axis-legend.stf");
    let (read_back, _, report) = load_with_report(&path).expect("the old witness reads back");
    assert!(report.is_clean(), "{report:?}");
    let spec = read_back
        .tree()
        .iter()
        .find_map(|(_, node)| match node.kind() {
            stokesforge_core::NodeKind::Graph { spec, .. } => Some(spec),
            _ => None,
        })
        .expect("one graph");
    let (base, layer) = (&spec.panels[0], &spec.panels[1]);
    assert!(base.legend.visible && !layer.legend.visible);
    assert_eq!(
        (base.legend.position, base.legend.columns),
        (stokesforge_plot::LegendPosition::BottomLeft, 2)
    );
    assert!(!base.series[0].show_in_legend);
    assert!(layer.series[0].show_in_legend);
    assert!(spec.figure_legend().is_none());
}

/// The V1 witness as it was before one legend per plot (#775): no legend lists
/// the whole figure, and its right axis layer still stored the text setting of
/// the legend it never showed. It reads back with both, unread.
#[test]
fn a_file_written_before_one_legend_per_plot_reads_back() {
    let (mut project, views) = witness_project();
    let root = project.root();
    let graph = project
        .tree()
        .child_by_name(root, "Fig1")
        .expect("read")
        .expect("Fig1");
    let mut spec = match project.tree().node(graph).expect("node").kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("expected a graph, got {other:?}"),
    };
    let text = spec.panels[0].legend.text.clone();
    spec.panels.get_mut(1).expect("the axis layer").legend.text = text;
    project.set_plot_spec(graph, spec).expect("spec set");
    assert_reads_as(
        &witnesses_dir()
            .join("v1-before-plot-legend")
            .join("project.stf"),
        (project, views),
    );
}

/// The V1 witness as it was before free texts and shapes could be fixed to the
/// plot frame (#775): it reads back with every object moving with the data.
#[test]
fn a_file_written_before_the_fixed_objects_reads_back_with_them_on_the_data() {
    assert_reads_as(
        &witnesses_dir()
            .join("v1-before-fixed-objects")
            .join("project.stf"),
        legend_witness_project(),
    );
}
