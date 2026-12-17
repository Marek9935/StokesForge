//! Constructions shared by the integration tests of `stokesforge-persistence`.

#![allow(dead_code)]

use stokesforge_core::{
    Column, ColumnMeta, ColumnRole, ColumnType, MixedCell, Project, ValueBlock, WindowMeta,
};
use stokesforge_plot::{
    AxisScale, AxisSpec, LegendPosition, LegendSpec, LineSpec, LineStyle, PanelSpec, PlotSpec,
    PlotType, SeriesAxis, SeriesSpec, SymbolShape, SymbolSpec,
};

/// Builds the fixture project described by criterion 1: nested folders,
/// workbooks, sheets, columns of all types with edge cases, non-trivial
/// windows.
pub fn fixture_project() -> Project {
    let mut project = Project::new("Demo").expect("valid project");
    let root = project.root();

    let manips = project.add_folder(root, "Manips").expect("folder created");
    project
        .add_folder(manips, "Sous-dossier")
        .expect("subfolder created");

    let book_in_manips = project
        .add_empty_workbook(manips, Some("BookManips"))
        .expect("workbook created");
    let book_at_root = project
        .add_empty_workbook(root, Some("BookRacine"))
        .expect("workbook created");

    project
        .set_window_meta(
            book_in_manips,
            WindowMeta {
                // lang: fr
                label: "Étiquette du classeur".to_string(),
                comment: "Commentaire du classeur".to_string(),
                ..Default::default()
            },
        )
        .expect("valid window metadata");

    for book in [book_in_manips, book_at_root] {
        let sheet1 = project
            .add_worksheet(book, Some("Sheet1"))
            .expect("sheet created");
        project
            .add_worksheet(book, Some("Sheet2"))
            .expect("sheet created");

        let numeric = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![1.0, f64::NAN, 3.0, 4.0, f64::NAN]),
            ColumnMeta {
                role: ColumnRole::X,
                unit: "s".to_string(),
                long_name: "Temps".to_string(),
                comment: "colonne de temps".to_string(),
                x_prime: Some(12.5),
                display_format: "0.000".to_string(),
                formula: None,
                file_metadata: Vec::new(),
                original_header: Vec::new(),
                note: String::new(),
                import_source: None,
                extension_notes: [(
                    "Smoothing".to_string(),
                    [
                        (
                            "window".to_string(),
                            stokesforge_core::NoteValue::Number(5.0),
                        ),
                        (
                            "kernel".to_string(),
                            stokesforge_core::NoteValue::Text("gauss".to_string()),
                        ),
                    ]
                    .into_iter()
                    .collect(),
                )]
                .into_iter()
                .collect(),
            },
        )
        .expect("valid numeric column");
        project
            .add_column(sheet1, None, Some("A"), numeric)
            .expect("column added");

        let datetime = Column::from_block(
            ColumnType::DateTime,
            ValueBlock::Float(vec![0.0, 86_400.0]),
            ColumnMeta::default(),
        )
        .expect("valid date-time column");
        project
            .add_column(sheet1, None, Some("B"), datetime)
            .expect("column added");

        let text = Column::from_block(
            ColumnType::Mixed,
            ValueBlock::Mixed(vec![
                MixedCell::Text(String::new()),
                MixedCell::Empty,
                MixedCell::Text("é ü 日本".to_string()),
            ]),
            ColumnMeta::default(),
        )
        .expect("valid text column");
        project
            .add_column(sheet1, None, Some("C"), text)
            .expect("column added");

        let empty = Column::new(ColumnType::Numeric);
        project
            .add_column(sheet1, None, Some("D"), empty)
            .expect("empty column added");

        // Mixed-type column: the three cell variants, plus the three
        // "missing" ones that must stay distinct on disk
        // (`Empty`, `Number(NaN)`, `Text("")`), plus a `-0.0` — whose
        // bit pattern only survives a raw encoding.
        let mixed = Column::from_block(
            ColumnType::Mixed,
            ValueBlock::Mixed(vec![
                MixedCell::Number(1.5),
                MixedCell::Text("n/a".to_string()),
                MixedCell::Empty,
                MixedCell::Number(f64::NAN),
                MixedCell::Text(String::new()),
                MixedCell::Number(-0.0),
                MixedCell::Text("é ü 日本".to_string()),
            ]),
            ColumnMeta {
                role: ColumnRole::Y,
                unit: "V".to_string(),
                long_name: "Tension mesurée".to_string(),
                // lang: fr
                comment: "avec des n/a".to_string(),
                x_prime: None,
                display_format: String::new(),
                formula: None,
                file_metadata: Vec::new(),
                original_header: Vec::new(),
                note: String::new(),
                import_source: None,
                extension_notes: Default::default(),
            },
        )
        .expect("valid mixed column");
        project
            .add_column(sheet1, None, Some("E"), mixed)
            .expect("mixed column added");

        // `Sheet2` stays an empty sheet (no column).
        let _ = sheet1;
    }

    let graph = project
        .add_graph(root, Some("Graph1"), Default::default())
        .expect("graph created");
    project
        .set_window_meta(
            graph,
            WindowMeta {
                label: "Mon graphe".to_string(),
                comment: String::new(),
                ..Default::default()
            },
        )
        .expect("valid window metadata");

    project
        .add_matrix(root, Some("MBook1"))
        .expect("matrix created");

    project
        // lang: fr
        .add_note(root, Some("Note1"), "Texte de la note, avec accents éàü.")
        .expect("note created");

    project
}

/// A non-trivial `PlotSpec`: two panels, several series, styles that are
/// **not** the default ones — so that the equality of task 3.5 cannot
/// pass by accident on fields left at their default value on both sides
/// of the disk.
pub fn non_trivial_spec(
    x: stokesforge_core::NodeId,
    y1: stokesforge_core::NodeId,
    y2: stokesforge_core::NodeId,
) -> PlotSpec {
    let scatter = SeriesSpec {
        name: "Brute".to_string(),
        plot_type: PlotType::Scatter,
        line: LineSpec {
            color: "#112233".to_string(),
            style: LineStyle::Dash,
            width: 3.5,
        },
        symbol: SymbolSpec {
            shape: SymbolShape::Diamond,
            size: 9.0,
            color: "#445566".to_string(),
            edge_color: "#000000".to_string(),
            every: stokesforge_plot::SymbolEvery::new(3).unwrap(),
        },
        axis: SeriesAxis::Right,
        visible: false,
        show_in_legend: false,
        bar_width: Some(0.42),
        // "Line" series (#166): row 4 of the sheet of `y1`.
        row: Some(4),
        // Curve group (#177).
        group: Some(3),
        ..SeriesSpec::new_xy(x, y1)
    };
    let histogram = SeriesSpec {
        name: String::new(),
        plot_type: PlotType::Histogram,
        histogram_bins: stokesforge_plot::BinCount::new(17).expect("17 is within the bounds"),
        ..SeriesSpec::new(y2)
    };

    let panel_a = PanelSpec {
        title: "Signal".to_string(),
        series: vec![scatter],
        bottom: AxisSpec {
            label: "Temps".to_string(),
            unit: "s".to_string(),
            scale: AxisScale::Log,
            auto_range: false,
            range_min: Some(-1.0),
            range_max: Some(10.0),
            grid: true,
            visible: true,
            inverted: true,
            title_color: "#aa3311".to_string(),
            // Issue #53: moved texts, one anchor per kind of text.
            title_visible: true,
            title_anchor: Some(stokesforge_plot::TextAnchor::new(3.5, -0.75)),
            // Issues #77 and #78: font and size, one set per kind of text.
            title_font: stokesforge_plot::TextFont {
                family: "Fira Sans".to_string(),
                size: Some(18.0),
                width: Some(0.4),
                align: stokesforge_plot::TextAlign::Right,
            },
            tick_color: "#fefefe".to_string(),
            // #176: mirror axis, without tick labels.
            mirror: true,
            tick_labels: false,
            // #344: ticks off, direction inward (non-default).
            ticks: false,
            tick_direction: stokesforge_plot::TickDirection::In,
            // #344: minor ticks on (non-default).
            minor_ticks: true,
            minor_tick_count: Some(3),
            label_every: 2,
            // #344 "Advanced": ticks set by hand (non-default).
            tick_length: Some(8.0),
            minor_tick_length: Some(3.5),
            tick_width: Some(2.0),
            tick_mark_color: "#cc3300".to_string(),
            // #545: tick numbers set by hand.
            tick_label_size: Some(9.5),
        },
        title_visible: true,
        title_anchor: Some(stokesforge_plot::TextAnchor {
            axis: SeriesAxis::Right,
            ..stokesforge_plot::TextAnchor::new(0.5, 4.25)
        }),
        legend: LegendSpec {
            visible: true,
            position: LegendPosition::BottomLeft,
            anchor: Some(stokesforge_plot::TextAnchor::new(-2.0, 8.0)),
            anchor_auto: true,
            font: stokesforge_plot::TextFont {
                family: "Libertinus Sans".to_string(),
                size: Some(11.0),
                ..Default::default()
            },
            color: "#118899".to_string(),
            // #499: a custom template and a column for the row series.
            text: stokesforge_plot::LegendText {
                from: stokesforge_plot::LegendTextFrom::Custom,
                template: "%(LL) (%(LU))".to_string(),
                row_column: Some(y1),
            },
            // #507: every box setting non-default.
            frame: false,
            frame_color: "#cc2244".to_string(),
            frame_width: Some(2.5),
            background: "#ffee0080".to_string(),
            columns: 3,
            row_gap: Some(7.0),
            column_gap: Some(20.5),
            swatch_length: Some(41.0),
        },
        title_color: "#aa8811".to_string(),
        // Issue #35: free texts, all fields non-default.
        annotations: vec![
            // #545: this one follows the graph size, the next one has its own.
            stokesforge_plot::AnnotationSpec::new("Pic $lambda_\"max\"$", 1.5, 2.5),
            stokesforge_plot::AnnotationSpec {
                follows_graph_size: false,
                axis: SeriesAxis::Right,
                color: "#11223344".to_string(),
                size: 22.0,
                rotation: -30.0,
                font: "Fira Sans".to_string(),
                visible: false,
                width: Some(0.3),
                align: stokesforge_plot::TextAlign::Right,
                ..stokesforge_plot::AnnotationSpec::new("*seuil*", -0.25, 1e-3)
            },
        ],
        // Issue #76: graphic objects, one of each kind, in order.
        shapes: vec![
            stokesforge_plot::ShapeSpec {
                visible: false,
                axis: SeriesAxis::Right,
                line_color: "#aa221188".to_string(),
                line_width: 3.0,
                fill_color: "#33669955".to_string(),
                ..stokesforge_plot::ShapeSpec::new(
                    stokesforge_plot::ShapeKind::Rectangle,
                    0.5,
                    1.0,
                    2.5,
                    3.0,
                )
            },
            stokesforge_plot::ShapeSpec::new(
                stokesforge_plot::ShapeKind::Ellipse,
                -1.0,
                -2.0,
                4.0,
                6.0,
            ),
            stokesforge_plot::ShapeSpec::new(stokesforge_plot::ShapeKind::Line, 0.0, 0.0, 1.0, 1.0),
            stokesforge_plot::ShapeSpec::new(
                stokesforge_plot::ShapeKind::Arrow,
                2.0,
                2.0,
                1.0,
                0.5,
            ),
        ],
        // Name of group 3 (#197).
        // lang: fr
        group_names: [(3, "Séries d'été".to_string())].into(),
        // Color gradient kept by group 3 (#213).
        group_gradients: [(3, vec!["#0000ff".to_string(), "#ff0000".to_string()])].into(),
        // #499: a colour bar, two segments in a chain, a break label, a
        // choice that only a newer version knows.
        color_bar: Some(stokesforge_plot::ColorBarSpec {
            segments: vec![
                stokesforge_plot::ColorBarSegment {
                    group: 3,
                    from: Some(0.0),
                    to: Some(57.0),
                    label: "57 min".to_string(),
                },
                stokesforge_plot::ColorBarSegment::new(4),
            ],
            chain: true,
            value: stokesforge_plot::ColorBarValue::Comments,
            row_column: None,
            scale: stokesforge_plot::ColorBarScale::Log,
            orientation: stokesforge_plot::ColorBarOrientation::Horizontal,
            position: stokesforge_plot::ColorBarPosition::Below,
            anchor: None,
            ticks: stokesforge_plot::ColorBarTicks::Auto,
            title: "Time".to_string(),
            // Default on purpose (#614): the witness stays byte-identical.
            font: stokesforge_plot::TextFont::default(),
            length: Some(180.0),
            thickness: Some(10.0),
            visible: true,
        }),
        // #398: a free frame, negative left.
        free_frame: Some(stokesforge_plot::FreeFrame {
            left: -120.5,
            top: 33.25,
            width: 301.5,
            height: 222.75,
            stack: 0,
        }),
        ..PanelSpec::at(0, 0)
    };
    let panel_b = PanelSpec {
        title: "Répartition".to_string(),
        series: vec![histogram],
        legend: LegendSpec {
            visible: false,
            position: LegendPosition::TopLeft,
            anchor: None,
            font: stokesforge_plot::TextFont::default(),
            // Issue #90: color of the legend and of the title of the panel.
            color: "#228833".to_string(),
            // #499: a list choice.
            text: stokesforge_plot::LegendText {
                from: stokesforge_plot::LegendTextFrom::LongNameComments,
                ..Default::default()
            },
            // #507: the default box (frame shown) next to the custom one.
            ..LegendSpec::default()
        },
        title_font: stokesforge_plot::TextFont {
            family: "Noto Sans".to_string(),
            size: None,
            ..Default::default()
        },
        title_color: "#8833aa".to_string(),
        free_frame: Some(stokesforge_plot::FreeFrame {
            left: 210.0,
            top: 310.5,
            width: 250.0,
            height: 111.0,
            stack: -3,
        }),
        layer_background: "#aabbcc80".to_string(),
        ..PanelSpec::at(1, 0)
    };

    PlotSpec {
        background: "#0a0a0a".to_string(),
        title_color: "#ffcc00".to_string(),
        // #550: the graph-level text and axes colours.
        text_color: "#203040".to_string(),
        axes_color: "#405060".to_string(),
        title_visible: true,
        title_anchor: Some(stokesforge_plot::TextAnchor::new(1.0, 9.5)),
        title_font: stokesforge_plot::TextFont {
            family: "Libertinus Sans".to_string(),
            size: Some(30.0),
            ..Default::default()
        },
        // #394: frame sizes in points, none of them a default.
        frame_widths: vec![431.5],
        frame_heights: vec![260.25, 140.0],
        // #405: fixed figure and frame position, none of them a default.
        fixed_figure: true,
        figure_left: Some(133.5),
        figure_top: Some(97.25),
        // #398: free placement.
        layer_placement: stokesforge_plot::LayerPlacement::Free,
        // #426: a stored page, none of its numbers a default.
        free_page: Some(stokesforge_plot::FreePage {
            left: -12.5,
            top: 4.25,
            width: 612.0,
            height: 391.5,
        }),
        // #545: the graph font and text scale, neither a default.
        text_font: "Fira Sans".to_string(),
        text_scale: Some(1.25),
        ..PlotSpec::empty("Mesure du 11/09").with_panels(vec![panel_a, panel_b])
    }
}

/// A recipe in which every field differs from its default value: a field
/// forgotten by the file mirror would come back to its default value and
/// make the equality fail (S2, #323).
pub fn recipe_non_default() -> stokesforge_import::recipe::ImportRecipe {
    use stokesforge_import::recipe::*;
    ImportRecipe {
        name: "Spectro".into(),
        separator: Separator::FixedWidth(vec![4, 9, 15]),
        decimal: DecimalStyle::Comma,
        header: HeaderSkip::UntilMarker("[DATA]".into()),
        footer_skip_lines: 3,
        has_column_header_row: false,
        name_source: NameSource::HeaderKey("TITLE".into()),
        header_layout: HeaderLayout {
            main_header_lines: 2,
            subheader_lines: 4,
            auto_detect: true,
        },
        subheader_roles: SubheaderRoles {
            long_name: Some(SubheaderLineRange { from: 1, to: 2 }),
            unit: Some(SubheaderLineRange::single(3)),
            comment: Some(SubheaderLineRange { from: 4, to: 5 }),
            x_prime: Some(SubheaderLineRange::single(6)),
            same_line_name_unit: true,
            join_lines: true,
        },
        skip_chars: 5,
        preview_lines: 33,
        data_end: DataEnd::Marker("END".into()),
        keep_header_metadata: false,
        keep_footer_metadata: true,
        excluded_metadata: vec!["SERIAL".into(), "DATE".into()],
        column_roles: vec![ColumnRoleChoice::X, ColumnRoleChoice::YError],
        thousands: Some('\''),
        date_order: DateOrder::MonthFirst,
        missing_tokens: vec!["n/a".into()],
        comment_prefix: "#".into(),
        skip_data_rows: 7,
        encoding: Encoding::Utf16Be,
        auto_match: AutoMatch {
            extensions: vec!["asc".into()],
            name_contains: "sp".into(),
            content_contains: "JASCO".into(),
        },
        column_kinds: vec![ColumnKind::Text, ColumnKind::DateTime],
        import_mode: ImportMode::AddRows,
        files_layout: FilesLayout::SharedX,
        block_split: BlockSplit::BeforeLine("XYDATA".into()),
        main_until_marker: Some("XYDATA".into()),
        header_props: vec![
            HeaderProp {
                key: "XUNITS".into(),
                field: PropField::Units,
                target: PropTarget::X,
                short_unit: true,
            },
            HeaderProp {
                key: "TITLE".into(),
                field: PropField::LongName,
                target: PropTarget::All,
                short_unit: false,
            },
        ],
        skip_text_rows: true,
        format: FileFormat::Jcamp,
        name_unit_slash: true,
        strip_unit_brackets: true,
        sheet_name_from_file: true,
    }
}

/// `spec` as a load gives it back (#506): every axis title that carried a
/// legacy unit reads as one text, the unit empty. The fixtures keep a unit on
/// purpose, so the bytes they write stay those of the V1 witness.
pub fn as_read_back(mut spec: PlotSpec) -> PlotSpec {
    for panel in spec.panels.iter_mut() {
        for axis in [
            &mut panel.bottom,
            &mut panel.left,
            &mut panel.right,
            &mut panel.top,
        ] {
            axis.label = axis.display_label();
            axis.unit.clear();
        }
    }
    spec
}
