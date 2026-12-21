//! Battery 3: `.stf` files that are syntactically valid (well-formed
//! MessagePack, schema respected) but semantically hostile.
//!
//! The schema is private to `stokesforge-persistence`; it is redeclared here
//! identically. That is legitimate: the format is self-describing (named
//! maps), so two declarations that agree on the names produce the same bytes.

use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;
use stokesforge_persistence::load;
use tempfile::TempDir;

#[derive(Serialize)]
struct FileBody {
    root: u64,
    next_id_hint: u64,
    nodes: Vec<NodeRecord>,
}
#[derive(Serialize)]
struct NodeRecord {
    id: u64,
    name: String,
    parent: Option<u64>,
    kind: KindRecord,
}
#[derive(Serialize)]
enum KindRecord {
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
    Column {
        column_type: TypeRecord,
        role: RoleRecord,
        unit: String,
        long_name: String,
        comment: String,
        display_format: String,
        values: ValuesRecord,
        version: u64,
    },
    Graph {
        label: String,
        comment: String,
        spec: PlotSpecRecord,
    },
    #[allow(dead_code)]
    Matrix {
        label: String,
        comment: String,
    },
    #[allow(dead_code)]
    Note {
        label: String,
        comment: String,
        text: String,
    },
    ScriptSettings {
        label: String,
        comment: String,
        text: String,
    },
}
#[derive(Serialize)]
enum TypeRecord {
    Numeric,
    #[allow(dead_code)]
    DateTime,
}
#[derive(Serialize)]
enum RoleRecord {
    #[allow(dead_code)]
    X,
    Y,
}
#[derive(Serialize)]
enum ValuesRecord {
    Float(#[serde(with = "serde_bytes")] Vec<u8>),
    Mixed {
        #[serde(with = "serde_bytes")]
        tags: Vec<u8>,
        #[serde(with = "serde_bytes")]
        numbers: Vec<u8>,
        texts: Vec<String>,
    },
}
#[derive(Serialize, Default)]
struct PlotSpecRecord {
    title: String,
    panels: Vec<PanelSpecRecord>,
    background: String,
}
#[derive(Serialize, Default)]
struct PanelSpecRecord {
    title: String,
    series: Vec<SeriesSpecRecord>,
    bottom: AxisSpecRecord,
    left: AxisSpecRecord,
    right: AxisSpecRecord,
    top: AxisSpecRecord,
    legend: LegendSpecRecord,
    row: u64,
    column: u64,
}
// `Default` is derived: these records are used to build hostile files, not
// to replicate the defaults of `stokesforge-plot` (the hidden top axis, in
// particular, need not be hidden here).
#[derive(Serialize)]
struct AxisSpecRecord {
    label: String,
    unit: String,
    scale: AxisScaleRecord,
    auto_range: bool,
    range_min: Option<f64>,
    range_max: Option<f64>,
    grid: bool,
    visible: bool,
    inverted: bool,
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
enum AxisScaleRecord {
    Linear,
    #[allow(dead_code)]
    Log,
}
#[derive(Serialize)]
struct SeriesSpecRecord {
    y: u64,
    x: Option<u64>,
    x_error: Option<u64>,
    y_error: Option<u64>,
    plot_type: PlotTypeRecord,
    name: String,
    line: LineSpecRecord,
    symbol: SymbolSpecRecord,
    axis: SeriesAxisRecord,
    visible: bool,
    show_in_legend: bool,
    bar_width: Option<f64>,
    histogram_bins: u32,
}
impl Default for SeriesSpecRecord {
    fn default() -> Self {
        Self {
            y: 1,
            x: None,
            x_error: None,
            y_error: None,
            plot_type: PlotTypeRecord::Line,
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
enum PlotTypeRecord {
    #[allow(dead_code)]
    Scatter,
    Line,
    #[allow(dead_code)]
    Bar,
}
#[derive(Serialize)]
enum SeriesAxisRecord {
    Left,
    #[allow(dead_code)]
    Right,
}
#[derive(Serialize)]
struct LineSpecRecord {
    color: String,
    style: LineStyleRecord,
    width: f64,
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
enum LineStyleRecord {
    #[allow(dead_code)]
    None,
    Solid,
}
#[derive(Serialize)]
struct SymbolSpecRecord {
    shape: SymbolShapeRecord,
    size: f64,
    color: String,
    edge_color: String,
}
impl Default for SymbolSpecRecord {
    fn default() -> Self {
        Self {
            shape: SymbolShapeRecord::Circle,
            size: 5.0,
            color: String::new(),
            edge_color: String::new(),
        }
    }
}
#[derive(Serialize)]
enum SymbolShapeRecord {
    #[allow(dead_code)]
    None,
    Circle,
}
#[derive(Serialize)]
struct LegendSpecRecord {
    visible: bool,
    position: LegendPositionRecord,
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
enum LegendPositionRecord {
    #[allow(dead_code)]
    TopLeft,
    TopRight,
}

fn write_file(dir: &TempDir, name: &str, body: &FileBody) -> PathBuf {
    let payload = rmp_serde::to_vec_named(body).unwrap();
    let path = dir.path().join(name);
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(b"STKF").unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    f.write_all(&payload).unwrap();
    f.sync_all().unwrap();
    path
}

fn folder(id: u64, name: &str, parent: Option<u64>, children: Vec<u64>) -> NodeRecord {
    NodeRecord {
        id,
        name: name.into(),
        parent,
        kind: KindRecord::Folder { children },
    }
}
fn column(id: u64, name: &str, parent: u64, values: Vec<f64>) -> NodeRecord {
    let mut bytes = Vec::new();
    for v in &values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    NodeRecord {
        id,
        name: name.into(),
        parent: Some(parent),
        kind: KindRecord::Column {
            column_type: TypeRecord::Numeric,
            role: RoleRecord::Y,
            unit: String::new(),
            long_name: String::new(),
            comment: String::new(),
            display_format: String::new(),
            values: ValuesRecord::Float(bytes),
            version: 0,
        },
    }
}

#[test]
fn b3_parent_cycle_is_refused() {
    let dir = TempDir::new().unwrap();
    // root 1 -> 2, and 2 -> 3 -> 2 (cycle)
    let body = FileBody {
        root: 1,
        next_id_hint: 4,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            folder(2, "A", Some(3), vec![3]),
            folder(3, "B", Some(2), vec![2]),
        ],
    };
    let path = write_file(&dir, "cycle.stf", &body);
    let r = std::panic::catch_unwind(|| load(&path));
    assert!(r.is_ok(), "panic (or loop) on a parent cycle");
    let r = r.unwrap();
    assert!(r.is_err(), "a parent cycle was ACCEPTED");
    println!("cycle -> {}", r.unwrap_err());
}

#[test]
fn b3_self_parent_is_refused() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            folder(2, "A", Some(2), vec![2]),
        ],
    };
    let path = write_file(&dir, "self.stf", &body);
    let r = std::panic::catch_unwind(|| load(&path));
    assert!(
        r.is_ok(),
        "panic (or loop) on a node that is its own parent"
    );
    assert!(r.unwrap().is_err(), "self-parenting ACCEPTED");
}

#[test]
fn b3_id_zero_and_max() {
    let dir = TempDir::new().unwrap();
    // NodeId 0 is never assigned by the allocator; u64::MAX forces
    // `resume(hint, highest)` to saturate.
    let body = FileBody {
        root: 0,
        next_id_hint: 1,
        nodes: vec![
            folder(0, "R", None, vec![u64::MAX]),
            folder(u64::MAX, "A", Some(0), vec![]),
        ],
    };
    let path = write_file(&dir, "ids.stf", &body);
    let r = std::panic::catch_unwind(|| load(&path));
    assert!(r.is_ok(), "panic on extreme identifiers");
    match r.unwrap() {
        Ok(p) => {
            println!("ACCEPTED: next_id_hint = {}", p.next_id_hint());
            // The next identifier to be assigned must be free.
            assert!(
                !p.tree()
                    .contains(stokesforge_core::NodeId::from_raw(p.next_id_hint())),
                "the next identifier to be assigned ({}) is ALREADY taken: \
                 the next creation will overwrite an existing node",
                p.next_id_hint()
            );
        }
        Err(e) => println!("refused: {e}"),
    }
}

#[test]
fn b3_panel_at_extreme_position() {
    let dir = TempDir::new().unwrap();
    let panel = PanelSpecRecord {
        row: u64::MAX,
        column: u64::MAX,
        ..PanelSpecRecord::default()
    };
    let spec = PlotSpecRecord {
        title: "T".into(),
        panels: vec![panel],
        background: String::new(),
    };
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            NodeRecord {
                id: 2,
                name: "G1".into(),
                parent: Some(1),
                kind: KindRecord::Graph {
                    label: String::new(),
                    comment: String::new(),
                    spec,
                },
            },
        ],
    };
    let path = write_file(&dir, "grid.stf", &body);
    // B2 (`guide-de-correction-robustesse.md` §F3/F4), fixed: a panel at
    // (row, column) beyond `MAX_PANEL_POSITION` (10,000) is now refused ON
    // LOAD, before `PlotSpec::rows()`/`columns()` have any chance of
    // overflowing on the position it carried.
    let result = load(&path);
    println!("loading a panel at (u64::MAX, u64::MAX) → {result:?}");
    assert!(
        result.is_err(),
        "a panel at an extreme position must be refused on load, not left to \
         PlotSpec::rows()/columns(): {result:?}"
    );
}

#[test]
fn b3_series_referencing_a_missing_or_non_column_node() {
    let dir = TempDir::new().unwrap();
    // 999 names no node; 1 is the root, a folder and not a column.
    let dangling_series = SeriesSpecRecord {
        y: 999,
        ..SeriesSpecRecord::default()
    };
    let folder_series = SeriesSpecRecord {
        y: 1,
        ..SeriesSpecRecord::default()
    };
    let panel = PanelSpecRecord {
        series: vec![dangling_series, folder_series],
        ..PanelSpecRecord::default()
    };
    let spec = PlotSpecRecord {
        title: String::new(),
        panels: vec![panel],
        background: String::new(),
    };
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            NodeRecord {
                id: 2,
                name: "G1".into(),
                parent: Some(1),
                kind: KindRecord::Graph {
                    label: String::new(),
                    comment: String::new(),
                    spec,
                },
            },
        ],
    };
    let path = write_file(&dir, "broken.stf", &body);
    let project = load(&path).expect("dangling reference: accepted by contract");
    let tree = project.tree();
    let node = tree.node(stokesforge_core::NodeId::from_raw(2)).unwrap();
    let spec = match node.kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec,
        _ => panic!(),
    };
    let resolved = stokesforge_core::resolve_spec(tree, spec);
    assert_eq!(
        resolved.broken_series().count(),
        2,
        "both series must be marked broken"
    );
    assert_eq!(resolved.point_count(), 0);
}

#[test]
fn b3_float_values_length_not_a_multiple_of_eight() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 5,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            NodeRecord {
                id: 2,
                name: "Book1".into(),
                parent: Some(1),
                kind: KindRecord::Workbook {
                    sheets: vec![3],
                    label: String::new(),
                    comment: String::new(),
                },
            },
            NodeRecord {
                id: 3,
                name: "S1".into(),
                parent: Some(2),
                kind: KindRecord::Worksheet { columns: vec![4] },
            },
            NodeRecord {
                id: 4,
                name: "A".into(),
                parent: Some(3),
                kind: KindRecord::Column {
                    column_type: TypeRecord::Numeric,
                    role: RoleRecord::Y,
                    unit: String::new(),
                    long_name: String::new(),
                    comment: String::new(),
                    display_format: String::new(),
                    values: ValuesRecord::Float(vec![0u8; 13]), // 13 = not a multiple of 8
                    version: 0,
                },
            },
        ],
    };
    let path = write_file(&dir, "wrong_size.stf", &body);
    let r = load(&path);
    assert!(r.is_err(), "a 13-byte buffer was accepted as f64 values");
    println!("13 bytes -> {}", r.unwrap_err());
}

#[test]
fn b3_column_type_inconsistent_with_its_values() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 5,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            NodeRecord {
                id: 2,
                name: "Book1".into(),
                parent: Some(1),
                kind: KindRecord::Workbook {
                    sheets: vec![3],
                    label: String::new(),
                    comment: String::new(),
                },
            },
            NodeRecord {
                id: 3,
                name: "S1".into(),
                parent: Some(2),
                kind: KindRecord::Worksheet { columns: vec![4] },
            },
            NodeRecord {
                id: 4,
                name: "A".into(),
                parent: Some(3),
                kind: KindRecord::Column {
                    column_type: TypeRecord::Numeric, // declared numeric
                    role: RoleRecord::Y,
                    unit: String::new(),
                    long_name: String::new(),
                    comment: String::new(),
                    display_format: String::new(),
                    values: ValuesRecord::Mixed {
                        tags: vec![2],
                        numbers: Vec::new(),
                        texts: vec!["x".into()],
                    }, // but text
                    version: 0,
                },
            },
        ],
    };
    let path = write_file(&dir, "inconsistent.stf", &body);
    let r = load(&path);
    assert!(r.is_err(), "a numeric column containing text was accepted");
    println!("inconsistent type -> {}", r.unwrap_err());
}

#[test]
fn b3_duplicate_window_names_are_refused() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 4,
        nodes: vec![
            folder(1, "R", None, vec![2, 3]),
            NodeRecord {
                id: 2,
                name: "Book1".into(),
                parent: Some(1),
                kind: KindRecord::Workbook {
                    sheets: vec![],
                    label: String::new(),
                    comment: String::new(),
                },
            },
            NodeRecord {
                id: 3,
                name: "Book1".into(),
                parent: Some(1),
                kind: KindRecord::Workbook {
                    sheets: vec![],
                    label: String::new(),
                    comment: String::new(),
                },
            },
        ],
    };
    let path = write_file(&dir, "duplicate.stf", &body);
    let r = load(&path);
    assert!(
        r.is_err(),
        "two windows with the same name accepted: [Book1] becomes ambiguous"
    );
    println!("same-name windows -> {}", r.unwrap_err());
}

#[test]
fn b3_child_declared_twice_is_refused() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes: vec![
            folder(1, "R", None, vec![2, 2]),
            folder(2, "A", Some(1), vec![]),
        ],
    };
    let path = write_file(&dir, "twice.stf", &body);
    let r = load(&path);
    assert!(r.is_err(), "a child listed twice was accepted");
    println!("doubled child -> {}", r.unwrap_err());
}

#[test]
fn b3_column_outside_a_sheet_is_refused() {
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            column(2, "A", 1, vec![1.0]), // a column directly under a folder
        ],
    };
    let path = write_file(&dir, "misplaced.stf", &body);
    let r = load(&path);
    assert!(r.is_err(), "a column stored under a folder was accepted");
    println!("misplaced column -> {}", r.unwrap_err());
}

#[test]
fn b3_invalid_name_is_refused() {
    let dir = TempDir::new().unwrap();
    for bad in ["", " A", "A ", "A!B", "[A]", "a/b"] {
        let body = FileBody {
            root: 1,
            next_id_hint: 3,
            nodes: vec![
                folder(1, "R", None, vec![2]),
                folder(2, bad, Some(1), vec![]),
            ],
        };
        let path = write_file(&dir, "name.stf", &body);
        let r = load(&path);
        assert!(r.is_err(), "the name {bad:?} was accepted on load");
    }
}

/// A2 (#316): a file bigger than the cap is refused before being read (the
/// file size is its decompressed size: the `.stf` is not compressed), without
/// even checking whether it is well formed.
#[test]
fn b3_file_bigger_than_the_cap_is_refused_before_reading() {
    use stokesforge_persistence::{load_with_limit, PersistenceError};
    let dir = TempDir::new().unwrap();
    let body = FileBody {
        root: 1,
        next_id_hint: 2,
        nodes: vec![folder(1, "R", None, vec![])],
    };
    let path = write_file(&dir, "limit.stf", &body);
    let size = std::fs::metadata(&path).unwrap().len();
    assert!(load_with_limit(&path, size).is_ok());
    assert!(
        matches!(
            load_with_limit(&path, size - 1),
            Err(PersistenceError::TooLarge { .. })
        ),
        "a file above the cap must be refused"
    );
    // Noise bigger than the cap: refused for its size, not decoded.
    let noise = dir.path().join("noise.stf");
    std::fs::write(&noise, vec![0xC1u8; 4096]).unwrap();
    assert!(matches!(
        load_with_limit(&noise, 1024),
        Err(PersistenceError::TooLarge { size: 4096, .. })
    ));
}

/// #325: the column-width block of a hostile file: NaN, infinity, zero,
/// negative, orphan key, out-of-range identifier. An unreadable entry is
/// dropped alone (invariant 10), never the file; an out-of-range identifier
/// is refused as for geometries.
#[test]
fn b3_hostile_column_widths() {
    use std::collections::BTreeMap;
    use stokesforge_core::NodeId;
    use stokesforge_persistence::load_with_report;

    #[derive(Serialize)]
    struct FileBodyWidths {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        column_widths: BTreeMap<u64, f32>,
    }
    let write_widths = |dir: &TempDir, name: &str, widths: &[(u64, f32)]| {
        let body = FileBodyWidths {
            root: 1,
            next_id_hint: 3,
            nodes: vec![
                folder(1, "R", None, vec![2]),
                folder(2, "A", Some(1), vec![]),
            ],
            column_widths: widths.iter().copied().collect(),
        };
        let payload = rmp_serde::to_vec_named(&body).unwrap();
        let path = dir.path().join(name);
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"STKF").unwrap();
        f.write_all(&1u32.to_le_bytes()).unwrap();
        f.write_all(&payload).unwrap();
        path
    };
    let dir = TempDir::new().unwrap();
    let path = write_widths(
        &dir,
        "mixed.stf",
        &[
            (1, f32::NAN),
            (2, 48.5),
            (3, 60.0), // no node
            (4, f32::INFINITY),
            (5, 0.0),
            (6, -12.0),
        ],
    );
    let r = std::panic::catch_unwind(|| load_with_report(&path));
    assert!(r.is_ok(), "panic on hostile widths");
    let (_, view, _) = r
        .unwrap()
        .expect("hostile widths do not make the file fail");
    assert_eq!(
        view.column_widths,
        [(NodeId::from_raw(2), 48.5)].into_iter().collect(),
        "only the sound entry next to hostile entries must remain"
    );
    let out_of_range = write_widths(&dir, "out_of_range.stf", &[(u64::MAX, 50.0)]);
    assert!(load_with_report(&out_of_range).is_err());
}

/// #425: hostile keys in the list of manual-order folders: a column, a missing
/// node and a huge key. Non-folders and missing nodes are dropped one by one,
/// an out-of-range key refuses the file like the other raw identifier tables.
#[test]
fn b3_hostile_manual_order_folders() {
    use stokesforge_core::NodeId;
    use stokesforge_persistence::load_with_report;

    #[derive(Serialize)]
    struct FileBodyOrder {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        manual_order_folders: Vec<u64>,
    }
    let write_order = |dir: &TempDir, name: &str, keys: &[u64]| {
        let body = FileBodyOrder {
            root: 1,
            next_id_hint: 4,
            nodes: vec![
                folder(1, "R", None, vec![2, 3]),
                folder(2, "A", Some(1), vec![]),
                folder(3, "B", Some(1), vec![]),
            ],
            manual_order_folders: keys.to_vec(),
        };
        let payload = rmp_serde::to_vec_named(&body).unwrap();
        let path = dir.path().join(name);
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"STKF").unwrap();
        f.write_all(&1u32.to_le_bytes()).unwrap();
        f.write_all(&payload).unwrap();
        path
    };
    let dir = TempDir::new().unwrap();
    let path = write_order(&dir, "mixed.stf", &[2, 99, 2]);
    let (project, _, _) = load_with_report(&path).expect("hostile keys do not make the file fail");
    let manual: Vec<_> = project
        .tree()
        .manual_order_folders()
        .iter()
        .copied()
        .collect();
    assert_eq!(manual, vec![NodeId::from_raw(2)]);
    let out_of_range = write_order(&dir, "out_of_range.stf", &[u64::MAX]);
    assert!(load_with_report(&out_of_range).is_err());
}

/// B1 (#316): a file whose columns declare more cells than the global budget
/// is refused before any column allocation. The forged columns are each under
/// `MAX_COLUMN_ROWS`: only the total stops them.
#[test]
fn b3_global_cell_budget_refuses_the_total() {
    use stokesforge_core::{Column, Project};
    use stokesforge_persistence::{load_with_limits, save, LoadLimits, PersistenceError};
    let dir = TempDir::new().unwrap();
    let mut project = Project::new("P").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("B")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    for name in ["A", "B", "C"] {
        project
            .add_column(sheet, None, Some(name), Column::from_f64(&[0.0; 1000]))
            .unwrap();
    }
    let path = dir.path().join("total.stf");
    save(&project, &path).unwrap();
    let with_max_cells = |max_cells| LoadLimits {
        max_cells,
        ..LoadLimits::default()
    };
    assert!(load_with_limits(&path, with_max_cells(3000)).is_ok());
    assert!(matches!(
        load_with_limits(&path, with_max_cells(2999)),
        Err(PersistenceError::TooManyCells { .. })
    ));
}

/// #253: the linked transposed sheets block of a hostile file: link to a
/// missing sheet, to a workbook, to itself, out-of-range identifier, missing
/// column. An unreadable link is dropped alone (invariant 10): never the file,
/// and the sheet stays, ordinary; the sound neighboring link lives.
#[test]
fn b3_hostile_transposed_sheets() {
    use stokesforge_core::NodeId;

    #[derive(Serialize)]
    struct LinkRow {
        row: u64,
        column: u64,
        stamp: u64,
    }
    #[derive(Serialize)]
    struct Link {
        sheet: u64,
        source: u64,
        x_column: u64,
        x_stamp: u64,
        rows: Vec<LinkRow>,
        inputs: Vec<u8>,
    }
    #[derive(Serialize)]
    struct FileBodyLinks {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        transposes: Vec<Link>,
    }
    let link = |sheet: u64, source: u64, column: u64| Link {
        sheet,
        source,
        x_column: column,
        x_stamp: 7,
        rows: vec![LinkRow {
            row: 0,
            column,
            stamp: 9,
        }],
        inputs: Vec::new(),
    };
    let dir = TempDir::new().unwrap();
    let body = FileBodyLinks {
        root: 1,
        next_id_hint: 5,
        nodes: vec![
            folder(1, "R", None, vec![2]),
            NodeRecord {
                id: 2,
                name: "Book1".into(),
                parent: Some(1),
                kind: KindRecord::Workbook {
                    sheets: vec![3, 4],
                    label: String::new(),
                    comment: String::new(),
                },
            },
            NodeRecord {
                id: 3,
                name: "S1".into(),
                parent: Some(2),
                kind: KindRecord::Worksheet { columns: vec![] },
            },
            NodeRecord {
                id: 4,
                name: "S1T".into(),
                parent: Some(2),
                kind: KindRecord::Worksheet { columns: vec![] },
            },
        ],
        transposes: vec![
            link(999, 3, 50),         // missing sheet
            link(2, 3, 50),           // "sheet" that is a workbook
            link(3, 3, 50),           // a sheet linked to itself
            link(4, 3, u64::MAX / 2), // out-of-range column identifier
            link(4, 3, 50),           // sound, missing column tolerated
        ],
    };
    let payload = rmp_serde::to_vec_named(&body).unwrap();
    let path = dir.path().join("links.stf");
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(b"STKF").unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    f.write_all(&payload).unwrap();
    drop(f);
    let r = std::panic::catch_unwind(|| load(&path));
    assert!(r.is_ok(), "panic on hostile links");
    let project = r.unwrap().expect("hostile links do not make the file fail");
    let links = project.tree().transposes();
    assert_eq!(
        links.keys().copied().collect::<Vec<_>>(),
        vec![NodeId::from_raw(4)],
        "only the sound link survives"
    );
    assert!(
        project.tree().node(NodeId::from_raw(4)).is_some(),
        "the sheet of a dropped link stays"
    );
}

/// #463: a file whose checked transposed sheet is read by its own source (a
/// direct formula, then a chain through another sheet): the loop cannot be
/// entered any more, but a file can hold it. Opening it, then editing the
/// source, neither hangs nor panics nor writes into the transposed sheet; the
/// column that reads it is empty. Witness: the guard of the follow step.
#[test]
fn b3_a_followed_sheet_read_by_its_own_source_does_not_loop() {
    use stokesforge_commands::Command;
    use stokesforge_core::{Column, ColumnMeta, Project, ValueBlock};
    use stokesforge_session::{FormulaRecalc, Session};

    for chain in [false, true] {
        let mut p = Project::new("P").unwrap();
        let book = p.add_workbook(p.root(), Some("Book1")).unwrap();
        let source = p.tree().children(book).unwrap()[0];
        for (i, name) in ["B", "C"].iter().enumerate() {
            let mut column = Column::from_f64(&[1.0 + i as f64, 5.0]);
            column.set_meta(ColumnMeta {
                x_prime: Some(i as f64),
                ..ColumnMeta::default()
            });
            p.add_column(source, None, Some(name), column).unwrap();
        }
        let sheet = p.transpose_rows(source, &[0, 1]).unwrap();
        assert!(p.tree().transpose_link(sheet).unwrap().auto_recalc);
        let tname = p.tree().node(sheet).unwrap().name().to_string();
        let reader = p
            .add_column(source, None, Some("L"), Column::from_f64(&[0.0, 0.0]))
            .unwrap();
        let set = |p: &mut Project, column, text: &str| {
            let formula = p.tree().formula_from_letters(column, text).unwrap();
            p.set_column_meta(
                column,
                ColumnMeta {
                    formula: Some(formula),
                    ..ColumnMeta::default()
                },
            )
            .unwrap();
        };
        if chain {
            let sheet2 = p.add_worksheet(book, Some("Sheet2")).unwrap();
            let hop = p
                .add_column(sheet2, None, Some("H"), Column::from_f64(&[0.0]))
                .unwrap();
            set(&mut p, hop, &format!("max('{tname}'!B)"));
            set(&mut p, reader, "max(Sheet2!A)");
        } else {
            set(&mut p, reader, &format!("max('{tname}'!B)"));
        }
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("loop.stf");
        stokesforge_persistence::save(&p, &path).unwrap();
        let project = load(&path).expect("the file loads");

        let session = Session::spawn_with_recalc(project, None, FormulaRecalc::Targeted).unwrap();
        let handle = session.handle();
        let before = handle.snapshot().unwrap().tree;
        let rows = before.children(sheet).unwrap().to_vec();
        let first = before.children(source).unwrap()[0];
        handle
            .execute(Command::SetCells {
                column: first,
                start: 0,
                values: ValueBlock::Float(vec![42.0]),
                expected_version: None,
            })
            .unwrap();
        assert!(handle.actor_alive(), "chain: {chain}");
        let after = handle.snapshot().unwrap().tree;
        for row in rows {
            assert_eq!(
                before.node(row).unwrap().as_column().unwrap().values(),
                after.node(row).unwrap().as_column().unwrap().values(),
                "chain: {chain}: nothing written into the followed sheet"
            );
        }
        let reads = after.node(reader).unwrap().as_column().unwrap();
        assert!(
            (0..reads.len()).all(
                |r| matches!(reads.get(r), stokesforge_core::Cell::Float(v) if v.is_nan())
                    || matches!(reads.get(r), stokesforge_core::Cell::Text(None))
            ),
            "chain: {chain}: the reader is empty"
        );
    }
}

/// #540: the themes saved in a file are data anyone can forge. A theme that
/// cannot be decoded (an out-of-range layer, a field of another type, a
/// variant this reader does not know) is dropped alone; a nameless one too; a
/// name taken twice keeps the first; a huge name is cut. The file still opens.
#[test]
fn b3_hostile_project_themes() {
    use stokesforge_persistence::load_with_report;

    #[derive(Serialize)]
    struct ThemeRec {
        name: String,
        colors_only: bool,
        style: PlotSpecRecord,
    }
    #[derive(Serialize)]
    struct FileBodyThemes {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        project_themes: Vec<rmpv::Value>,
    }
    let record = |name: &str, row: u64| {
        let style = PlotSpecRecord {
            panels: vec![PanelSpecRecord {
                row,
                ..Default::default()
            }],
            ..Default::default()
        };
        let rec = ThemeRec {
            name: name.into(),
            colors_only: false,
            style,
        };
        // Through named MessagePack: `to_value` would write structs as arrays.
        rmp_serde::from_slice::<rmpv::Value>(&rmp_serde::to_vec_named(&rec).unwrap()).unwrap()
    };
    let mut themes = vec![
        record("Good", 0),
        record("Far layer", u64::MAX),
        record("  ", 0),
        record("good", 0),
        record(&"é".repeat(5_000), 0),
        // Wrong types and unknown shapes.
        rmpv::Value::from("not a record"),
        rmpv::Value::Nil,
        rmp_serde::from_slice::<rmpv::Value>(&rmp_serde::to_vec_named(&wrong_style()).unwrap())
            .unwrap(),
    ];
    for i in 0..400 {
        themes.push(record(&format!("t{i}"), 0));
    }
    let body = FileBodyThemes {
        root: 1,
        next_id_hint: 2,
        nodes: vec![folder(1, "R", None, vec![])],
        project_themes: themes,
    };
    let dir = TempDir::new().unwrap();
    let payload = rmp_serde::to_vec_named(&body).unwrap();
    let path = dir.path().join("themes.stf");
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(b"STKF").unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    f.write_all(&payload).unwrap();
    drop(f);
    let (project, _, _) = load_with_report(&path).expect("hostile themes do not fail the file");
    let names: Vec<&str> = project
        .tree()
        .project_themes()
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names[0], "Good");
    assert!(!names.contains(&"Far layer") && !names.contains(&"good"));
    assert_eq!(
        names[1].chars().count(),
        stokesforge_plot::MAX_THEME_NAME_CHARS
    );
    assert_eq!(names.len(), stokesforge_plot::MAX_THEMES);
}

/// #635: the parts, the id and the link of a theme are data anyone can forge.
/// Unknown or oversized parts bits are masked, a repeated or zero id is given
/// a fresh one, a graph link to a theme the file does not hold opens as no
/// theme, and the file opens. Witness: the bits read unmasked, or the repeated
/// id kept, shows in the asserts.
#[test]
fn b3_hostile_theme_parts_ids_and_links() {
    use stokesforge_persistence::load_with_report;

    #[derive(Serialize)]
    struct ThemeRec {
        name: String,
        colors_only: bool,
        parts: u64,
        id: u64,
        style: PlotSpecRecord,
    }
    #[derive(Serialize)]
    struct FileBodyThemes {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        project_themes: Vec<rmpv::Value>,
    }
    let record = |name: &str, parts: u64, id: u64| {
        let rec = ThemeRec {
            name: name.into(),
            colors_only: false,
            parts,
            id,
            style: PlotSpecRecord {
                panels: vec![PanelSpecRecord::default()],
                ..Default::default()
            },
        };
        rmp_serde::from_slice::<rmpv::Value>(&rmp_serde::to_vec_named(&rec).unwrap()).unwrap()
    };
    let body = FileBodyThemes {
        root: 1,
        next_id_hint: 2,
        nodes: vec![folder(1, "R", None, vec![])],
        project_themes: vec![
            record("Huge bits", u64::MAX, 7),
            record("Same id", 2, 7),
            record("Zero id", 0x100, 0),
            record("Big id", 63, u64::MAX - 100),
        ],
    };
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("hostile-themes.stf");
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(b"STKF").unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    f.write_all(&rmp_serde::to_vec_named(&body).unwrap())
        .unwrap();
    drop(f);
    let (project, _, _) = load_with_report(&path).expect("hostile parts do not fail the file");
    let themes = project.tree().project_themes();
    assert_eq!(themes.len(), 4);
    assert_eq!(themes[0].parts, stokesforge_plot::ThemeParts::ALL);
    assert_eq!(
        themes[1].parts,
        stokesforge_plot::ThemeParts::only(stokesforge_plot::ThemePart::Fonts)
    );
    assert_eq!(themes[2].parts, stokesforge_plot::ThemeParts::NONE);
    let ids: Vec<u64> = themes.iter().map(|t| t.id.expect("an id").raw()).collect();
    assert_eq!(ids[0], 7, "the first carrier keeps its id");
    assert!(ids[1] != 7 && ids[2] != 0);
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(ids.iter().filter(|other| *other == id).count(), 1, "{i}");
    }
}

/// #649: an origin number this reader does not know reads as File and the file
/// opens; two copies of one name with different origins are both kept, a
/// repeat of the same origin and name is dropped. Witness: the origin ignored
/// at read drops the second "Light" copy; an unknown code failing the record
/// drops the theme.
#[test]
fn b3_hostile_theme_origin_codes_read_as_file() {
    use stokesforge_persistence::load_with_report;
    use stokesforge_plot::ThemeOrigin;

    #[derive(Serialize)]
    struct ThemeRec {
        name: String,
        parts: u64,
        origin: u8,
        style: PlotSpecRecord,
    }
    #[derive(Serialize)]
    struct FileBodyThemes {
        root: u64,
        next_id_hint: u64,
        nodes: Vec<NodeRecord>,
        project_themes: Vec<rmpv::Value>,
    }
    let record = |name: &str, origin: u8| {
        let rec = ThemeRec {
            name: name.into(),
            parts: 63,
            origin,
            style: PlotSpecRecord {
                panels: vec![PanelSpecRecord::default()],
                ..Default::default()
            },
        };
        rmp_serde::from_slice::<rmpv::Value>(&rmp_serde::to_vec_named(&rec).unwrap()).unwrap()
    };
    let body = FileBodyThemes {
        root: 1,
        next_id_hint: 2,
        nodes: vec![folder(1, "R", None, vec![])],
        project_themes: vec![
            record("Light", 99),
            record("Light", 1),
            record("Light", 2),
            record("light", 2),
        ],
    };
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("hostile-origin.stf");
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(b"STKF").unwrap();
    f.write_all(&1u32.to_le_bytes()).unwrap();
    f.write_all(&rmp_serde::to_vec_named(&body).unwrap())
        .unwrap();
    drop(f);
    let (project, _, _) = load_with_report(&path).expect("an unknown origin does not fail");
    let origins: Vec<ThemeOrigin> = project
        .tree()
        .project_themes()
        .iter()
        .map(|t| t.origin)
        .collect();
    assert_eq!(
        origins,
        [ThemeOrigin::File, ThemeOrigin::Default, ThemeOrigin::User]
    );
}

/// #635: a graph whose link names a theme the project does not hold opens, and
/// the link reads as no theme (nothing carries the id).
#[test]
fn b3_a_dangling_theme_link_opens_as_no_theme() {
    let mut project = stokesforge_core::Project::new("P").unwrap();
    let root = project.root();
    let mut spec = stokesforge_plot::PlotSpec::empty("G");
    spec.theme = Some(stokesforge_core::NodeId::from_raw(987_654));
    let graph = project.add_graph(root, Some("G"), spec).unwrap();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("dangling.stf");
    stokesforge_persistence::save(&project, &path).unwrap();
    let loaded = stokesforge_persistence::load(&path).expect("a dangling link does not fail");
    let link = match loaded.tree().node(graph).unwrap().kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.theme,
        other => panic!("expected a graph, got {other:?}"),
    };
    let held = |id| {
        loaded
            .tree()
            .project_themes()
            .iter()
            .any(|theme| theme.id == Some(id))
    };
    assert!(link.is_some_and(|id| !held(id)), "no theme carries the id");
}

fn wrong_style() -> std::collections::BTreeMap<&'static str, rmpv::Value> {
    [
        ("name", rmpv::Value::from("Wrong style")),
        ("colors_only", rmpv::Value::from(false)),
        ("style", rmpv::Value::from(12)),
    ]
    .into_iter()
    .collect()
}

/// #548: the text of a Script Settings object is opaque to the model, so a
/// hostile one (huge, control characters, NUL, CRLF and lone CR, Unicode,
/// unpaired-looking marks) reads back byte for byte, not parsed or cut.
#[test]
fn b3_hostile_script_settings_text_is_kept_as_written() {
    let mut text = String::new();
    text.push_str("\u{0}\u{1}\u{7}\u{1b}[31m\r\n\r\r\n\n");
    text.push_str("é\u{301}😀\u{202e}\u{feff}\u{2028}[[a]]\n= = =\n");
    text.push_str(&"x = \"y\" # c\r\n".repeat(60_000));
    let nodes = vec![
        folder(1, "R", None, vec![2]),
        NodeRecord {
            id: 2,
            name: "Settings1".into(),
            parent: Some(1),
            kind: KindRecord::ScriptSettings {
                label: String::new(),
                comment: String::new(),
                text: text.clone(),
            },
        },
    ];
    let body = FileBody {
        root: 1,
        next_id_hint: 3,
        nodes,
    };
    let dir = TempDir::new().unwrap();
    let path = write_file(&dir, "settings.stf", &body);
    let project = stokesforge_persistence::load(&path).expect("hostile text does not fail");
    let id = project.resolve_path("[Settings1]").expect("settings");
    match project.tree().node(id).unwrap().kind() {
        stokesforge_core::NodeKind::ScriptSettings { text: read, .. } => assert!(*read == text),
        other => panic!("expected script settings, got {other:?}"),
    }
}
