//! Acceptance tests of the project model, written from the brief of the
//! slice "nodes, persistent tree, Project". They go only through the public
//! API of the crate.

use std::sync::Arc;

use stokesforge_core::{
    Cell, Column, ColumnMeta, ColumnRole, ColumnType, ColumnValues, CoreError, Node, NodeId,
    NodeKind, Project, Tree, ValueBlock, WindowMeta,
};

// -- helpers --

fn folder_kind() -> NodeKind {
    NodeKind::Folder {
        children: Vec::new(),
    }
}

fn workbook_kind() -> NodeKind {
    NodeKind::Workbook {
        sheets: Vec::new(),
        meta: WindowMeta::default(),
    }
}

fn column_kind() -> NodeKind {
    NodeKind::Column(Column::new(ColumnType::Numeric))
}

fn name_of(project: &Project, id: NodeId) -> String {
    project
        .tree()
        .get(id)
        .expect("node present")
        .name()
        .to_string()
}

fn child_names(project: &Project, parent: NodeId) -> Vec<String> {
    project
        .tree()
        .children(parent)
        .expect("parent present")
        .iter()
        .map(|id| name_of(project, *id))
        .collect()
}

fn floats(project: &Project, column: NodeId) -> Vec<f64> {
    project
        .tree()
        .get(column)
        .expect("column present")
        .as_column()
        .expect("column node")
        .float_values()
        .expect("numeric column")
        .as_ref()
        .clone()
}

/// Brief fixture: `Demo` → `Experiments` → `[Book1]Sheet1` with `Time` and `Signal`.
struct Demo {
    project: Project,
    root: NodeId,
    folder: NodeId,
    book: NodeId,
    sheet: NodeId,
    time: NodeId,
    signal: NodeId,
}

impl Demo {
    fn new() -> Self {
        let mut project = Project::new("Demo").expect("valid name");
        let root = project.root();
        let folder = project.add_folder(root, "Experiments").expect("folder");
        let book = project.add_workbook(folder, None).expect("workbook");
        let sheet = project.tree().children(book).expect("workbook")[0];
        let time = project
            .add_column(
                sheet,
                None,
                Some("Time"),
                Column::from_f64(&[0.0, 1.0, 2.0]),
            )
            .expect("Time column");
        let signal = project
            .add_column(sheet, None, Some("Signal"), Column::from_f64(&[3.0, 4.0]))
            .expect("Signal column");
        Self {
            project,
            root,
            folder,
            book,
            sheet,
            time,
            signal,
        }
    }
}

/// Empty sheet in a new workbook, for the data tests.
fn sheet_with(columns: &[(&str, &[f64])]) -> (Project, NodeId, Vec<NodeId>) {
    let mut project = Project::new("Data").expect("valid name");
    let root = project.root();
    let book = project.add_workbook(root, None).expect("workbook");
    let sheet = project.tree().children(book).expect("workbook")[0];
    let ids = columns
        .iter()
        .map(|(name, values)| {
            project
                .add_column(sheet, None, Some(name), Column::from_f64(values))
                .expect("column")
        })
        .collect();
    (project, sheet, ids)
}

// -- 1. construction --

#[test]
fn criterion_1_new_project() {
    let project = Project::new("Empty").expect("valid name");
    assert_eq!(project.name(), "Empty");
    assert_eq!(project.tree().len(), 1);
    let root = project.root();
    let root_node = project.tree().get(root).expect("root");
    assert!(root_node.kind().is_folder());
    assert!(root_node.children().is_empty());
    assert_eq!(project.path_of(root).expect("path"), "/");
    assert_eq!(project.next_id_hint(), 2);
}

#[test]
fn criterion_2_default_window_names() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();

    let book1 = project.add_workbook(root, None).expect("workbook");
    assert_eq!(name_of(&project, book1), "Book1");
    assert_eq!(child_names(&project, book1), vec!["Sheet1".to_string()]);

    let book2 = project.add_workbook(root, None).expect("workbook");
    assert_eq!(name_of(&project, book2), "Book2");

    let graph = project
        .add_graph(root, None, Default::default())
        .expect("graph");
    assert_eq!(name_of(&project, graph), "Graph1");

    let settings = project
        .add_script_settings(root, None, "")
        .expect("script settings");
    assert_eq!(name_of(&project, settings), "Settings1");

    let note = project.add_note(root, None, "hello").expect("note");
    assert_eq!(name_of(&project, note), "Note1");
    match project.tree().get(note).expect("note").kind() {
        NodeKind::Note { text, .. } => assert_eq!(text, "hello"),
        other => panic!("expected a note, got {other:?}"),
    }
}

// -- automatic window names vs sibling folders (#437) --

/// Creates one unnamed window of each kind under `parent`, by prefix.
fn add_unnamed(project: &mut Project, parent: NodeId, prefix: &str) -> Result<NodeId, CoreError> {
    match prefix {
        "Book" => project.add_workbook(parent, None),
        "Settings" => project.add_script_settings(parent, None, ""),
        "Note" => project.add_note(parent, None, ""),
        "Graph" => project.add_graph(parent, None, Default::default()),
        other => panic!("unknown prefix {other}"),
    }
}

const WINDOW_PREFIXES: [&str; 4] = ["Book", "Settings", "Note", "Graph"];

#[test]
fn generator_skips_a_sibling_folder() {
    for prefix in WINDOW_PREFIXES {
        let mut project = Project::new("Demo").expect("valid name");
        let root = project.root();
        project
            .add_folder(root, &format!("{prefix}1"))
            .expect("folder");
        let first = add_unnamed(&mut project, root, prefix).expect("first creation");
        assert_eq!(name_of(&project, first), format!("{prefix}2"));
        if prefix == "Book" {
            let second = add_unnamed(&mut project, root, prefix).expect("second creation");
            assert_eq!(name_of(&project, second), "Book3");
        }
    }
}

#[test]
fn generator_skips_a_sibling_folder_ignoring_case() {
    for (prefix, folder) in [("Book", "book1"), ("Graph", "GRAPH1")] {
        let mut project = Project::new("Demo").expect("valid name");
        let root = project.root();
        project.add_folder(root, folder).expect("folder");
        let id = add_unnamed(&mut project, root, prefix).expect("creation");
        assert_eq!(name_of(&project, id), format!("{prefix}2"));
    }
}

#[test]
fn generator_skips_a_window_and_a_sibling_folder_together() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    project
        .add_empty_workbook(root, Some("Book1"))
        .expect("window");
    project.add_folder(root, "Book2").expect("folder");
    let id = project.add_workbook(root, None).expect("creation");
    assert_eq!(name_of(&project, id), "Book3");
}

#[test]
fn generator_ignores_a_folder_of_another_parent() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let f = project.add_folder(root, "F").expect("folder");
    project.add_folder(f, "Book1").expect("folder");
    let id = project.add_workbook(root, None).expect("creation");
    assert_eq!(name_of(&project, id), "Book1");
}

#[test]
fn generator_is_scoped_to_the_target_parent() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let f = project.add_folder(root, "F").expect("folder");
    project.add_folder(root, "Book1").expect("folder");
    let inside = project.add_workbook(f, None).expect("creation in F");
    assert_eq!(name_of(&project, inside), "Book1");
    let at_root = project.add_workbook(root, None).expect("creation at root");
    assert_eq!(name_of(&project, at_root), "Book2");
}

#[test]
fn generator_skips_a_folder_in_the_target_parent_for_graphs() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let f = project.add_folder(root, "F").expect("folder");
    project.add_folder(f, "Graph1").expect("folder");
    let id = project
        .add_graph(f, None, Default::default())
        .expect("graph");
    assert_eq!(name_of(&project, id), "Graph2");
    assert_eq!(project.tree().parent(id).expect("parent"), Some(f));
}

#[test]
fn generator_still_skips_a_window_of_another_parent() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let f = project.add_folder(root, "F").expect("folder");
    project
        .add_empty_workbook(f, Some("Book2"))
        .expect("window");
    let id = project.add_workbook(root, None).expect("creation");
    assert_eq!(name_of(&project, id), "Book3");
}

#[test]
fn generator_with_a_removed_parent_fails_without_panicking() {
    for prefix in WINDOW_PREFIXES {
        let mut project = Project::new("Demo").expect("valid name");
        let root = project.root();
        let f = project.add_folder(root, "F").expect("folder");
        project.remove(f).expect("removal");
        let before = project.tree().clone();
        let result = add_unnamed(&mut project, f, prefix);
        assert!(
            matches!(result, Err(CoreError::UnknownNode(_))),
            "{prefix}: {result:?}"
        );
        assert_eq!(project.tree().len(), before.len());
    }
}

#[test]
fn criterion_3_spreadsheet_style_column_names() {
    let (mut project, sheet, _) = sheet_with(&[]);
    for expected in ["A", "B", "C"] {
        let id = project
            .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
            .expect("column");
        assert_eq!(name_of(&project, id), expected);
    }

    // 26 columns present → the next one is named AA.
    let (mut project, sheet, _) = sheet_with(&[]);
    for _ in 0..26 {
        project
            .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
            .expect("column");
    }
    assert_eq!(
        child_names(&project, sheet).last().map(String::as_str),
        Some("Z")
    );
    let id = project
        .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("column");
    assert_eq!(name_of(&project, id), "AA");

    // A name already taken is skipped — never reassigned, even if it occupies a
    // rank earlier than the number of columns already present. D1
    // (`guide-de-correction-robustesse.md` §F7) starts the search from the
    // NUMBER of columns already present rather than from "A": finding the
    // smallest free gap would mean rebuilding the list of taken names
    // for every column added, precisely the O(n³) cost that D1
    // removes. A single column exists ("B") when the first
    // automatic one is requested, so the first candidate tried is "B"
    // (already taken), then "C" (free) — not "A", which stays a valid name
    // but is no longer searched.
    let (mut project, sheet, _) = sheet_with(&[]);
    project
        .add_column(sheet, None, Some("B"), Column::new(ColumnType::Numeric))
        .expect("column B");
    let first = project
        .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("column");
    assert_eq!(name_of(&project, first), "C");
    let second = project
        .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("column");
    assert_eq!(name_of(&project, second), "D");
}

#[test]
fn criterion_4_default_sheet_name() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let book = project.add_workbook(root, None).expect("workbook");
    let sheet2 = project.add_worksheet(book, None).expect("sheet");
    assert_eq!(name_of(&project, sheet2), "Sheet2");
    assert_eq!(
        child_names(&project, book),
        vec!["Sheet1".to_string(), "Sheet2".to_string()]
    );
}

// -- 5-10. uniqueness, structure --

#[test]
fn criterion_5_name_uniqueness_rules() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let a = project.add_folder(root, "A").expect("folder A");
    let b = project.add_folder(root, "B").expect("folder B");

    // Two windows with the same name in distinct folders: accepted (#105).
    project
        .add_empty_workbook(a, Some("Book1"))
        .expect("workbook");
    project
        .add_empty_workbook(b, Some("Book1"))
        .expect("same name in another folder");
    assert!(project.resolve_path("[Book1]").is_err());
    assert_ne!(
        project.resolve_path("A/[Book1]").unwrap(),
        project.resolve_path("B/[Book1]").unwrap()
    );
    assert!(matches!(
        project.add_empty_workbook(a, Some("Book1")),
        Err(CoreError::DuplicateName(_))
    ));

    // Two sibling folders with the same name: refused.
    project.add_folder(a, "Day1").expect("folder");
    assert!(matches!(
        project.add_folder(a, "Day1"),
        Err(CoreError::DuplicateName(_))
    ));

    // Two folders with the same name in different parents: accepted.
    project
        .add_folder(b, "Day1")
        .expect("same-named folder elsewhere");

    // A folder and a sibling workbook with the same name: refused (A8,
    // `guide-de-correction-robustesse.md` §F9 — see
    // `criterion_5_bis_sibling_uniqueness_does_not_depend_on_order`).
    project
        .add_folder(root, "Measurements")
        .expect("Measurements folder");
    assert!(
        matches!(
            project.add_empty_workbook(root, Some("Measurements")),
            Err(CoreError::DuplicateName(_))
        ),
        "a workbook must no longer be able to take the name of a sibling folder"
    );
}

#[test]
fn criterion_5_bis_sibling_uniqueness_does_not_depend_on_order() {
    // A8 (`guide-de-correction-robustesse.md` §F9) — fixed: the Python
    // version (and the Rust core until this fix) let a folder be
    // unique among its siblings of all kinds, but a window
    // only among windows — an asymmetry that made a folder
    // with the same name as a window unfindable by its canonical path depending on
    // the creation order of the two
    // (`b11_path_of_always_resolves_back_to_the_same_node`). This
    // asymmetry is no longer "accepted": refuse more, never less (§6 of the
    // guide) — a folder and a sibling window never share a name,
    // whichever order each one took it in.
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    project
        .add_empty_workbook(root, Some("X"))
        .expect("workbook X");
    assert!(matches!(
        project.add_folder(root, "X"),
        Err(CoreError::DuplicateName(_))
    ));

    // And in the other direction now too.
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    project.add_folder(root, "Y").expect("folder Y");
    assert!(matches!(
        project.add_empty_workbook(root, Some("Y")),
        Err(CoreError::DuplicateName(_))
    ));
}

#[test]
fn criterion_6_rename() {
    let mut demo = Demo::new();
    let other = demo
        .project
        .add_empty_workbook(demo.folder, Some("Book2"))
        .expect("workbook");

    let before = demo.project.tree().clone();
    assert!(matches!(
        demo.project.rename(other, "Book1"),
        Err(CoreError::DuplicateName(_))
    ));
    assert_eq!(**demo.project.tree(), *before);
    assert!(Arc::ptr_eq(demo.project.tree(), &before));

    assert_eq!(demo.project.rename(other, "Book2").expect("no-op"), "Book2");

    assert_eq!(
        demo.project.rename(other, "Trials").expect("rename"),
        "Book2"
    );
    assert_eq!(name_of(&demo.project, other), "Trials");

    assert_eq!(demo.project.rename(demo.root, "X").expect("root"), "Demo");
    assert_eq!(demo.project.name(), "X");
}

#[test]
fn criterion_7_refused_kinds_and_indexes() {
    let mut demo = Demo::new();

    assert!(matches!(
        demo.project.insert_node(demo.sheet, 0, "X", folder_kind()),
        Err(CoreError::Structure(_))
    ));
    assert!(matches!(
        demo.project
            .add_column(demo.book, None, None, Column::new(ColumnType::Numeric)),
        Err(CoreError::Structure(_))
    ));
    assert!(matches!(
        demo.project
            .add_column(demo.sheet, Some(5), None, Column::new(ColumnType::Numeric)),
        Err(CoreError::IndexOutOfBounds(_))
    ));
    let last = demo
        .project
        .add_column(demo.sheet, Some(2), None, Column::new(ColumnType::Numeric))
        .expect("insertion at the end");
    assert_eq!(demo.project.tree().index_in_parent(last).expect("index"), 2);
}

#[test]
fn criterion_8_removal() {
    let mut demo = Demo::new();
    assert_eq!(demo.project.remove(demo.time).expect("removal"), 0);
    assert!(!demo.project.tree().contains(demo.time));
    assert_eq!(
        child_names(&demo.project, demo.sheet),
        vec!["Signal".to_string()]
    );

    let before = demo.project.tree().len();
    // Book1 + Sheet1 + Signal = 3 nodes.
    assert_eq!(demo.project.remove(demo.book).expect("removal"), 0);
    assert_eq!(demo.project.tree().len(), before - 3);
    assert!(!demo.project.tree().contains(demo.sheet));
    assert!(!demo.project.tree().contains(demo.signal));

    assert!(matches!(
        demo.project.remove(demo.root),
        Err(CoreError::Structure(_))
    ));
}

#[test]
fn criterion_9_accepted_moves() {
    let mut demo = Demo::new();
    let c = demo
        .project
        .add_column(
            demo.sheet,
            None,
            Some("Other"),
            Column::new(ColumnType::Numeric),
        )
        .expect("column");

    // Reorder: index 0 → 2 over three columns (Time, Signal, Other).
    assert_eq!(
        demo.project
            .move_node(demo.time, demo.sheet, 2)
            .expect("reordering"),
        (demo.sheet, 0)
    );
    assert_eq!(
        child_names(&demo.project, demo.sheet),
        vec![
            "Signal".to_string(),
            "Other".to_string(),
            "Time".to_string()
        ]
    );
    assert!(demo.project.tree().contains(c));

    // Move a sheet to another workbook.
    let book2 = demo
        .project
        .add_empty_workbook(demo.root, None)
        .expect("empty workbook");
    assert_eq!(
        demo.project
            .move_node(demo.sheet, book2, 0)
            .expect("sheet move"),
        (demo.book, 0)
    );
    assert_eq!(
        demo.project.path_of(demo.time).expect("path"),
        format!("/[{}]Sheet1!Time", name_of(&demo.project, book2))
    );

    // Move a workbook to another folder.
    let elsewhere = demo
        .project
        .add_folder(demo.root, "Elsewhere")
        .expect("folder");
    let (old_parent, old_index) = demo
        .project
        .move_node(book2, elsewhere, 0)
        .expect("workbook move");
    assert_eq!(old_parent, demo.root);
    assert_eq!(old_index, 1);
    assert_eq!(
        demo.project.path_of(demo.time).expect("path"),
        format!("/Elsewhere/[{}]Sheet1!Time", name_of(&demo.project, book2))
    );
    // The identifiers did not move.
    assert!(demo.project.tree().contains(demo.time));
    assert!(demo.project.tree().contains(demo.sheet));
}

#[test]
fn criterion_10_refused_moves_leave_the_tree_intact() {
    let mut demo = Demo::new();
    let f1 = demo.project.add_folder(demo.root, "F1").expect("folder");
    let f2 = demo.project.add_folder(demo.root, "F2").expect("folder");
    let x1 = demo.project.add_folder(f1, "X").expect("folder X in F1");
    demo.project.add_folder(f2, "X").expect("folder X in F2");
    let inner = demo.project.add_folder(f1, "Inner").expect("folder");

    let before = demo.project.tree().clone();

    // A column does not go into a workbook.
    assert!(matches!(
        demo.project.move_node(demo.time, demo.book, 0),
        Err(CoreError::Structure(_))
    ));
    // A folder does not go into its own descendant.
    match demo.project.move_node(f1, inner, 0) {
        Err(CoreError::Structure(message)) => {
            assert!(message.contains("circular"), "{message}")
        }
        other => panic!("expected circular Structure, got {other:?}"),
    }
    // Name already taken in the target.
    assert!(matches!(
        demo.project.move_node(x1, f2, 0),
        Err(CoreError::DuplicateName(_))
    ));
    // Index too large (name free in the target: it really is the index that blocks).
    assert!(matches!(
        demo.project.move_node(inner, f2, 9),
        Err(CoreError::IndexOutOfBounds(_))
    ));
    // The root does not move.
    assert!(matches!(
        demo.project.move_node(demo.root, f1, 0),
        Err(CoreError::Structure(_))
    ));

    assert!(Arc::ptr_eq(demo.project.tree(), &before));
    assert_eq!(**demo.project.tree(), *before);
}

// -- 11-13. paths --

#[test]
fn criterion_11_path_resolution() {
    let demo = Demo::new();
    let p = &demo.project;
    assert_eq!(p.resolve_path("/").expect("root"), demo.root);
    assert_eq!(p.resolve_path("/Experiments").expect("folder"), demo.folder);
    assert_eq!(p.resolve_path("[Book1]").expect("workbook"), demo.book);
    assert_eq!(p.resolve_path("[Book1]Sheet1").expect("sheet"), demo.sheet);
    assert_eq!(
        p.resolve_path("[Book1]Sheet1!Time").expect("column"),
        demo.time
    );
    assert_eq!(
        p.resolve_path("/Experiments/[Book1]Sheet1!Time")
            .expect("prefixed column"),
        demo.time
    );
    match p.resolve_path("/Elsewhere/[Book1]Sheet1!Time") {
        Err(CoreError::Path(message)) => {
            assert!(message.contains("folder not found"), "{message}")
        }
        other => panic!("expected Path, got {other:?}"),
    }
}

#[test]
fn criterion_12_unresolvable_paths() {
    let mut demo = Demo::new();
    demo.project
        .add_graph(demo.root, Some("Fig1"), Default::default())
        .expect("graph");
    let p = &demo.project;
    for text in [
        "[Missing]",
        "[Book1]SheetX",
        "[Book1]Sheet1!Missing",
        "/Unknown",
        "/Experiments/Unknown",
        "/Experiments/Book1/Unknown",
    ] {
        assert!(
            matches!(p.resolve_path(text), Err(CoreError::Path(_))),
            "expected Path for {text:?}, got {:?}",
            p.resolve_path(text)
        );
    }
    match p.resolve_path("[Fig1]Sheet1") {
        Err(CoreError::Path(message)) => {
            assert!(message.contains("is not a workbook"), "{message}")
        }
        other => panic!("expected Path, got {other:?}"),
    }
}

#[test]
fn criterion_13_path_of_and_resolve_are_inverse() {
    let mut demo = Demo::new();
    // An empty sheet and an empty column, plus a window outside any folder.
    let empty = demo
        .project
        .add_empty_workbook(demo.root, Some("Empty"))
        .expect("empty workbook");
    let empty_sheet = demo
        .project
        .add_worksheet(empty, None)
        .expect("empty sheet");
    demo.project
        .add_column(empty_sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("empty column");
    demo.project
        .add_graph(demo.root, None, Default::default())
        .expect("graph");
    demo.project.add_note(demo.folder, None, "").expect("note");

    for id in demo.project.tree().walk_all() {
        let path = demo.project.path_of(id).expect("path");
        assert_eq!(
            demo.project.resolve_path(&path).expect(&path),
            id,
            "round trip for {path}"
        );
    }

    assert!(matches!(
        demo.project.path_of(NodeId::from_raw(9999)),
        Err(CoreError::UnknownNode(_))
    ));
}

// -- 14-17. data and rows --

#[test]
fn criterion_14_writing_values() {
    let (mut project, sheet, ids) = sheet_with(&[("A", &[1.0, 2.0, 3.0])]);
    let column = ids[0];
    let delta = project
        .set_values(column, 1, ValueBlock::Float(vec![20.0, 30.0]))
        .expect("write");
    assert_eq!(floats(&project, column), vec![1.0, 20.0, 30.0]);
    assert_eq!(delta.start, 1);
    assert_eq!(delta.previous, ValueBlock::Float(vec![2.0, 3.0]));
    assert_eq!(delta.previous_length, 3);

    assert!(matches!(
        project.set_values(sheet, 0, ValueBlock::Float(vec![1.0])),
        Err(CoreError::Structure(_))
    ));
}

#[test]
fn criterion_15_rows_only_the_long_enough_columns() {
    let (mut project, sheet, ids) =
        sheet_with(&[("long", &[1.0, 2.0, 3.0, 4.0, 5.0]), ("short", &[1.0, 2.0])]);
    let (long, short) = (ids[0], ids[1]);

    let lengthened = project.insert_rows(sheet, 3, 2).expect("insertion");
    assert_eq!(lengthened, vec![long]);
    assert_eq!(floats(&project, long).len(), 7);
    assert_eq!(floats(&project, short), vec![1.0, 2.0]);

    let removed = project.delete_rows(sheet, 3, 2).expect("removal");
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].0, long);
    match &removed[0].1 {
        ValueBlock::Float(values) => {
            assert_eq!(values.len(), 2);
            assert!(values.iter().all(|v| v.is_nan()), "{values:?}");
        }
        other => panic!("expected a Float block, got {other:?}"),
    }
    assert_eq!(floats(&project, long), vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(floats(&project, short), vec![1.0, 2.0]);

    // Beyond all the columns: no-op.
    let before = project.tree().clone();
    let lengthened = project.insert_rows(sheet, 10, 3).expect("no-op");
    assert_eq!(lengthened, Vec::<NodeId>::new());
    assert_eq!(**project.tree(), *before);

    let (mut project, sheet, ids) = sheet_with(&[("A", &[1.0, 2.0, 3.0]), ("B", &[1.0])]);
    let removed = project.delete_rows(sheet, 2, 1).expect("removal");
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].0, ids[0]);
    assert_eq!(floats(&project, ids[0]), vec![1.0, 2.0]);
    assert_eq!(floats(&project, ids[1]), vec![1.0]);
}

proptest::proptest! {
    /// Criterion 16: on a sheet of columns of arbitrary lengths,
    /// `insert_rows` then `delete_rows` at the same coordinates give back
    /// exactly the initial tree.
    #[test]
    fn criterion_16_row_insertion_then_removal_is_the_identity(
        lengths in proptest::collection::vec(0usize..20, 1..5),
        at in 0usize..25,
        count in 0usize..10,
    ) {
        let specs: Vec<(String, Vec<f64>)> = lengths
            .iter()
            .enumerate()
            .map(|(i, len)| {
                (format!("C{i}"), (0..*len).map(|row| row as f64).collect())
            })
            .collect();
        let borrowed: Vec<(&str, &[f64])> = specs
            .iter()
            .map(|(name, values)| (name.as_str(), values.as_slice()))
            .collect();
        let (mut project, sheet, _) = sheet_with(&borrowed);

        let before = project.tree().clone();
        project.insert_rows(sheet, at, count).expect("insertion");
        project.delete_rows(sheet, at, count).expect("removal");
        proptest::prop_assert_eq!(&**project.tree(), &*before);
    }
}

#[test]
fn criterion_17_row_count() {
    let (project, sheet, _) = sheet_with(&[]);
    assert_eq!(project.tree().row_count(sheet).expect("empty sheet"), 0);

    let (project, sheet, _) = sheet_with(&[("A", &[1.0, 2.0]), ("B", &[1.0, 2.0, 3.0, 4.0])]);
    assert_eq!(project.tree().row_count(sheet).expect("sheet"), 4);
}

#[test]
fn column_and_window_metadata_return_the_previous_ones() {
    let mut demo = Demo::new();
    let meta = ColumnMeta {
        role: ColumnRole::X,
        unit: "s".to_string(),
        ..Default::default()
    };
    let previous = demo
        .project
        .set_column_meta(demo.time, meta.clone())
        .expect("metadata");
    assert_eq!(previous, ColumnMeta::default());
    assert_eq!(
        demo.project
            .tree()
            .get(demo.time)
            .expect("column")
            .as_column()
            .expect("column")
            .meta(),
        &meta
    );

    let window_meta = WindowMeta {
        label: "Experiment 3".to_string(),
        comment: "trial".to_string(),
        ..Default::default()
    };
    assert_eq!(
        demo.project
            .set_window_meta(demo.book, window_meta)
            .expect("window metadata"),
        WindowMeta::default()
    );
    assert!(matches!(
        demo.project
            .set_window_meta(demo.sheet, WindowMeta::default()),
        Err(CoreError::Structure(_))
    ));

    let note = demo.project.add_note(demo.root, None, "one").expect("note");
    assert_eq!(
        demo.project.set_note_text(note, "two").expect("text"),
        "one"
    );
    assert!(matches!(
        demo.project.set_note_text(demo.book, "x"),
        Err(CoreError::Structure(_))
    ));

    let graph = demo
        .project
        .add_graph(demo.root, None, stokesforge_plot::PlotSpec::default())
        .expect("graph");
    let spec = stokesforge_plot::PlotSpec {
        title: "Figure".to_string(),
        ..Default::default()
    };
    assert_eq!(
        demo.project
            .set_plot_spec(graph, spec.clone())
            .expect("spec"),
        stokesforge_plot::PlotSpec::default()
    );
    assert_eq!(
        demo.project
            .tree()
            .get(graph)
            .expect("graph")
            .kind()
            .clone(),
        stokesforge_core::NodeKind::Graph {
            meta: WindowMeta::default(),
            spec: spec.clone(),
        }
    );
    assert!(matches!(
        demo.project.set_plot_spec(demo.book, spec),
        Err(CoreError::Structure(_))
    ));
}

#[test]
fn column_type_change_and_restoration() {
    let (mut project, _, ids) = sheet_with(&[("A", &[1.0, 2.0])]);
    let column = ids[0];
    let (old_type, old_values) = project
        .set_column_type(column, ColumnType::Mixed)
        .expect("type change");
    assert_eq!(old_type, ColumnType::Numeric);
    assert_eq!(
        project
            .tree()
            .get(column)
            .expect("column")
            .as_column()
            .expect("column")
            .get(0),
        // `Numeric → Mixed` is lossless (`Column::set_column_type`):
        // `1.0` becomes `MixedCell::Number(1.0)`, read through `Cell::Float`
        // — not reformatted as text, unlike the old conversion
        // to `Text`.
        Cell::Float(1.0)
    );
    project
        .restore_column(column, old_type, old_values)
        .expect("restoration");
    assert_eq!(floats(&project, column), vec![1.0, 2.0]);

    let delta = project.set_length(column, 4).expect("length");
    assert_eq!(delta.previous_length, 2);
    assert_eq!(floats(&project, column).len(), 4);
}

// -- 18-21. structural sharing, identity --

#[test]
fn criterion_18_structural_sharing_after_rename() {
    let demo = Demo::new();
    let mut project = demo.project;
    let before = project.tree().clone();

    project.rename(demo.time, "Z").expect("rename");

    assert_eq!(before.get(demo.time).expect("column").name(), "Time");
    assert_eq!(name_of(&project, demo.time), "Z");

    for id in before.walk_all() {
        let old = before.node_arc(id).expect("node");
        let new = project.tree().node_arc(id).expect("node");
        if id == demo.time {
            assert!(!Arc::ptr_eq(old, new), "the renamed column must be cloned");
        } else {
            assert!(Arc::ptr_eq(old, new), "{id} must stay shared");
        }
    }
}

#[test]
fn criterion_18_bis_structural_sharing_after_write() {
    let demo = Demo::new();
    let mut project = demo.project;
    let before = project.tree().clone();

    project
        .set_values(demo.time, 0, ValueBlock::Float(vec![9.0]))
        .expect("write");

    for id in before.walk_all() {
        let old = before.node_arc(id).expect("node");
        let new = project.tree().node_arc(id).expect("node");
        if id == demo.time {
            assert!(!Arc::ptr_eq(old, new));
        } else {
            assert!(Arc::ptr_eq(old, new), "{id} must stay shared");
        }
    }

    // The buffers of the other columns are physically shared.
    let old_signal = before
        .get(demo.signal)
        .expect("column")
        .as_column()
        .expect("column")
        .float_values()
        .expect("numeric");
    let new_signal = project
        .tree()
        .get(demo.signal)
        .expect("column")
        .as_column()
        .expect("column")
        .float_values()
        .expect("numeric");
    assert!(Arc::ptr_eq(old_signal, new_signal));
}

#[test]
fn criterion_19_copy_on_write_under_snapshot() {
    let demo = Demo::new();
    let mut project = demo.project;

    let before = project.tree().clone();
    project
        .set_values(demo.time, 0, ValueBlock::Float(vec![9.0]))
        .expect("write");
    let old = before
        .get(demo.time)
        .expect("column")
        .as_column()
        .expect("column");
    assert_eq!(old.get(0), Cell::Float(0.0));
    assert_eq!(floats(&project, demo.time), vec![9.0, 1.0, 2.0]);
    drop(before);

    // Without a live snapshot, the write happens in place: same buffer.
    let ptr_before = buffer_ptr(&project, demo.time);
    project
        .set_values(demo.time, 0, ValueBlock::Float(vec![7.0]))
        .expect("write");
    assert_eq!(ptr_before, buffer_ptr(&project, demo.time));
}

fn buffer_ptr(project: &Project, column: NodeId) -> *const Vec<f64> {
    Arc::as_ptr(
        project
            .tree()
            .get(column)
            .expect("column")
            .as_column()
            .expect("column")
            .float_values()
            .expect("numeric"),
    )
}

#[test]
fn criterion_20_identifiers_are_never_reused() {
    let (mut project, sheet, _) = sheet_with(&[]);
    let x = project
        .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("column A");

    let snapshot = project.tree().clone();
    project.remove(x).expect("removal");
    assert!(!project.tree().contains(x));

    project.replace_tree(snapshot);
    assert!(project.tree().contains(x));
    assert_eq!(name_of(&project, x), "A");

    let next = project
        .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
        .expect("column");
    assert!(next.raw() > x.raw(), "{next} must exceed {x}");
    for (id, _) in project.tree().iter() {
        assert!(id == next || id.raw() < next.raw());
    }

    // Without restoration, the freed identifier is not recycled either.
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let y = project.add_folder(root, "Y").expect("folder");
    project.remove(y).expect("removal");
    let z = project.add_folder(root, "Z").expect("folder");
    assert_ne!(z, y);
    assert!(z.raw() > y.raw());
}

#[test]
fn criterion_21_from_tree_resumes_the_counter() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    // Identifiers 1..=7: root + 6 folders.
    for n in 0..6 {
        project.add_folder(root, &format!("D{n}")).expect("folder");
    }
    assert_eq!(project.next_id_hint(), 8);

    let reloaded = Project::from_tree(project.tree().clone(), 3);
    assert_eq!(reloaded.next_id_hint(), 8);

    // `next_id_hint` IS already the next identifier to assign, not the
    // largest identifier already assigned: with a hint of 20, nothing in
    // the tree (largest id: 7) contradicts it, so the counter restarts
    // directly at 20. The old value expected here (21) came from
    // treating `hint` as "the largest identifier already assigned" and
    // adding 1 to it after the `max` — a confusion fixed in
    // `IdAllocator::resume`.
    let reloaded = Project::from_tree(project.tree().clone(), 20);
    assert_eq!(reloaded.next_id_hint(), 20);
}

#[test]
fn criterion_21_bis_round_trip_without_disk_preserves_next_id_hint() {
    // A natural criterion that a disk round trip must respect, checked here
    // without even going through stokesforge-persistence: rebuilding a `Project`
    // from its own tree and its own `next_id_hint` must neither
    // make it drift, nor waste an identifier.
    let mut project = Project::new("X").expect("valid name");
    let root = project.root();

    let book1 = project
        .add_empty_workbook(root, Some("Book1"))
        .expect("workbook");
    let sheet1 = project.add_worksheet(book1, Some("Sheet1")).expect("sheet");
    project
        .add_column(sheet1, None, Some("A"), Column::from_f64(&[1.0, 2.0]))
        .expect("column");

    let book2 = project
        .add_empty_workbook(root, Some("Book2"))
        .expect("workbook");
    let sheet2 = project.add_worksheet(book2, Some("Sheet2")).expect("sheet");
    project
        .add_column(sheet2, None, Some("B"), Column::from_f64(&[3.0]))
        .expect("column");

    let expected = project.next_id_hint();
    let mut reloaded = Project::from_tree(project.tree().clone(), expected);
    assert_eq!(reloaded.next_id_hint(), expected);

    // A node added after resumption receives exactly the identifier announced
    // by `next_id_hint()`, not one more.
    let new_id = reloaded
        .add_column(sheet2, None, Some("C"), Column::new(ColumnType::Numeric))
        .expect("column added after resumption");
    assert_eq!(new_id.raw(), expected);
}

// -- 22-23. from_nodes --

#[test]
fn criterion_22_from_nodes_rebuilds_the_fixture() {
    let demo = Demo::new();
    let nodes: Vec<Node> = demo
        .project
        .tree()
        .iter()
        .map(|(_, node)| node.clone())
        .collect();
    let rebuilt = Tree::from_nodes(demo.root, nodes).expect("valid tree");
    assert_eq!(rebuilt, **demo.project.tree());
}

#[test]
fn criterion_23_from_nodes_refuses_inconsistent_trees() {
    let root_id = NodeId::from_raw(1);
    let a = NodeId::from_raw(2);
    let b = NodeId::from_raw(3);

    let root_with = |children: Vec<NodeId>| {
        Node::new(root_id, "Project", NodeKind::Folder { children }).expect("root")
    };
    let child = |id: NodeId, name: &str, parent: NodeId, kind: NodeKind| {
        Node::with_parent(id, name, Some(parent), kind).expect("node")
    };

    let cases: Vec<(&str, NodeId, Vec<Node>)> = vec![
        (
            "duplicate identifier",
            root_id,
            vec![root_with(vec![]), root_with(vec![])],
        ),
        ("missing root", root_id, vec![]),
        (
            "non-folder root",
            root_id,
            vec![Node::new(root_id, "Book1", workbook_kind()).expect("node")],
        ),
        (
            "root with a parent",
            root_id,
            vec![Node::with_parent(root_id, "Project", Some(a), folder_kind()).expect("node")],
        ),
        (
            "missing parent",
            root_id,
            vec![
                root_with(vec![]),
                child(a, "A", NodeId::from_raw(42), folder_kind()),
            ],
        ),
        (
            "missing from the child list of its parent",
            root_id,
            vec![root_with(vec![]), child(a, "A", root_id, folder_kind())],
        ),
        (
            "child whose parent is another node",
            root_id,
            vec![
                root_with(vec![a, b]),
                Node::with_parent(
                    a,
                    "A",
                    Some(root_id),
                    NodeKind::Folder { children: vec![b] },
                )
                .expect("node"),
                child(b, "B", root_id, folder_kind()),
            ],
        ),
        (
            "unreachable node (two roots)",
            root_id,
            vec![
                root_with(vec![]),
                Node::new(a, "Other", folder_kind()).expect("node"),
            ],
        ),
        (
            "column under a folder",
            root_id,
            vec![root_with(vec![a]), child(a, "A", root_id, column_kind())],
        ),
        (
            "two windows with the same name",
            root_id,
            vec![
                root_with(vec![a, b]),
                child(a, "Book1", root_id, workbook_kind()),
                child(b, "Book1", root_id, workbook_kind()),
            ],
        ),
    ];

    for (label, root, nodes) in cases {
        let outcome = Tree::from_nodes(root, nodes);
        assert!(
            matches!(outcome, Err(CoreError::Structure(_))),
            "expected Structure for \"{label}\", got {outcome:?}"
        );
    }
}

#[test]
fn from_nodes_refuses_a_folder_and_a_window_with_the_same_name() {
    // A8 (`guide-de-correction-robustesse.md` §F9) — this test used to claim
    // that "what `insert` can produce, `from_nodes` must be able
    // to read back", by building precisely the case that A8 fixes:
    // a folder and a workbook that are siblings with the same name. `insert` (via
    // `check_name_available`) now refuses this pair itself — the
    // premise of the test no longer holds, but the spirit remains: what
    // the mutation API refuses to produce, `from_nodes` must also
    // refuse when reading it back (that direction is covered by `criterion_23_from_nodes_refuses_inconsistent_trees`); this test checks the
    // first link, that the pair can no longer be produced at all.
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    project.add_folder(root, "X").expect("folder");
    assert!(matches!(
        project.add_empty_workbook(root, Some("X")),
        Err(CoreError::DuplicateName(_))
    ));
}

#[test]
fn typed_values_survive_a_from_nodes_round_trip() {
    let demo = Demo::new();
    let nodes: Vec<Node> = demo.project.tree().iter().map(|(_, n)| n.clone()).collect();
    let rebuilt = Tree::from_nodes(demo.root, nodes).expect("valid tree");
    let column = rebuilt
        .get(demo.signal)
        .expect("column")
        .as_column()
        .expect("column");
    assert!(matches!(column.values(), ColumnValues::Float(_)));
    assert_eq!(column.len(), 2);
}

// -- 24-26. per-column primitives, atomicity --

#[test]
fn criterion_24_per_column_primitives_undo_delete_rows() {
    let (mut project, sheet, ids) = sheet_with(&[("A", &[1.0, 2.0])]);
    let column = ids[0];

    let removed = project.delete_rows(sheet, 1, 5).expect("removal");
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].0, column);
    assert_eq!(removed[0].1, ValueBlock::Float(vec![2.0]));
    assert_eq!(floats(&project, column), vec![1.0]);

    // Undo recipe: reinsert then rewrite, column by column.
    for (id, block) in removed {
        let len = block.len();
        project
            .insert_column_rows(id, 1, len)
            .expect("per-column insertion");
        project.set_values(id, 1, block).expect("rewrite");
    }
    assert_eq!(floats(&project, column), vec![1.0, 2.0]);
}

#[test]
fn criterion_25_per_column_primitives_validate_their_bounds() {
    let (mut project, sheet, ids) = sheet_with(&[("A", &[1.0, 2.0])]);
    let column = ids[0];

    // The target must be a column, not the sheet.
    assert!(matches!(
        project.insert_column_rows(sheet, 0, 1),
        Err(CoreError::Structure(_))
    ));

    // Position beyond `len + 1` refused.
    assert!(matches!(
        project.insert_column_rows(column, 3, 1),
        Err(CoreError::IndexOutOfBounds(_))
    ));

    // Removal of zero rows: no-op, empty block returned.
    let block = project
        .delete_column_rows(column, 0, 0)
        .expect("removal of zero rows");
    assert!(block.is_empty());
    assert_eq!(floats(&project, column), vec![1.0, 2.0]);
}

#[test]
fn criterion_26_add_workbook_adds_exactly_two_nodes() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let before = project.tree().len();

    project.add_workbook(root, None).expect("workbook");

    assert_eq!(project.tree().len(), before + 2);
}

#[test]
fn worksheet_duplication_is_atomic_even_if_identifiers_are_exhausted() {
    let demo = Demo::new();
    let mut project = Project::from_tree(demo.project.tree().clone(), u64::MAX - 1);
    let before = project.tree().clone();
    assert!(project.duplicate_worksheet(demo.sheet, "Copy").is_err());
    assert_eq!(project.tree(), &before);
}

// -- copy of a folder (#391): what is inside the copy reads the copy --

mod folder_copy {
    use super::*;
    use stokesforge_core::{
        CalculationDraft, ColumnMeta, NodeCopy, OutputDraft, SeriesRef, SeriesResult,
    };
    use stokesforge_plot::{PanelSpec, Panels, PlotSpec, SeriesSpec};

    fn graph_spec(columns: &[NodeId]) -> PlotSpec {
        let mut panel = PanelSpec::default();
        for column in columns {
            panel.series.push(SeriesSpec::new(*column));
        }
        PlotSpec::default().with_panels(Panels::one(panel))
    }

    fn graph_columns(project: &Project, graph: NodeId) -> Vec<NodeId> {
        let NodeKind::Graph { spec, .. } = project.tree().node(graph).unwrap().kind() else {
            panic!("graph");
        };
        spec.panels
            .iter()
            .flat_map(|p| &p.series)
            .map(|s| s.y)
            .collect()
    }

    fn sheet_of(project: &Project, book: NodeId) -> NodeId {
        project.tree().children(book).unwrap()[0]
    }

    fn child(project: &Project, parent: NodeId, name: &str) -> NodeId {
        *project
            .tree()
            .children(parent)
            .unwrap()
            .iter()
            .find(|id| name_of(project, **id) == name)
            .unwrap_or_else(|| panic!("no child {name}"))
    }

    fn column_of(project: &Project, book: NodeId, name: &str) -> NodeId {
        child(project, sheet_of(project, book), name)
    }

    fn copy_folder(project: &mut Project, folder: NodeId, name: &str) -> NodeId {
        let copy = NodeCopy::capture(project.tree(), folder).unwrap();
        let parent = project.root();
        project.insert_copy(parent, &copy, name).unwrap()
    }

    fn set_formula(project: &mut Project, column: NodeId, text: &str) {
        let formula = project.tree().formula_from_letters(column, text).unwrap();
        let mut meta: ColumnMeta = project
            .tree()
            .node(column)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .clone();
        meta.formula = Some(formula);
        project.set_column_meta(column, meta).unwrap();
    }

    fn book_with(project: &mut Project, parent: NodeId, name: &str, columns: &[&str]) -> NodeId {
        let book = project.add_workbook(parent, Some(name)).unwrap();
        let sheet = sheet_of(project, book);
        for column in columns {
            project
                .add_column(
                    sheet,
                    None,
                    Some(column),
                    Column::from_f64(&[1.0, 2.0, 3.0]),
                )
                .unwrap();
        }
        book
    }

    #[test]
    fn a_copied_graph_plots_the_copied_workbook() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder").unwrap();
        let book = book_with(&mut project, folder, "Book1", &["A", "B"]);
        let b = column_of(&project, book, "B");
        let graph = project
            .add_graph(folder, Some("Graph1"), graph_spec(&[b]))
            .unwrap();
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        let copied_book = child(&project, copied, "Book1");
        let copied_graph = child(&project, copied, "Graph1");
        let copied_b = column_of(&project, copied_book, "B");
        assert_eq!(graph_columns(&project, copied_graph), vec![copied_b]);
        assert_ne!(copied_b, b);
        // The original keeps reading the original.
        assert_eq!(graph_columns(&project, graph), vec![b]);
    }

    #[test]
    fn a_graph_placed_before_its_workbook_is_remapped_too() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder").unwrap();
        let book = book_with(&mut project, folder, "Book1", &["A"]);
        let a = column_of(&project, book, "A");
        let graph = project
            .add_graph(folder, Some("Graph1"), graph_spec(&[a]))
            .unwrap();
        // Graph first, workbook second.
        project.move_node(graph, folder, 0).unwrap();
        assert_eq!(project.tree().children(folder).unwrap()[0], graph);
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        let copied_a = column_of(&project, child(&project, copied, "Book1"), "A");
        assert_eq!(
            graph_columns(&project, child(&project, copied, "Graph1")),
            vec![copied_a]
        );
    }

    #[test]
    fn a_graph_reading_a_workbook_outside_the_folder_keeps_the_original() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let outside = book_with(&mut project, root, "Outside", &["A"]);
        let a = column_of(&project, outside, "A");
        let folder = project.add_folder(root, "Folder").unwrap();
        project
            .add_graph(folder, Some("Graph1"), graph_spec(&[a]))
            .unwrap();
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        assert_eq!(
            graph_columns(&project, child(&project, copied, "Graph1")),
            vec![a]
        );
    }

    #[test]
    fn formulas_read_the_copied_book_inside_and_the_original_outside() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder").unwrap();
        let book1 = book_with(&mut project, folder, "Book1", &["A", "C", "D"]);
        let book2 = book_with(&mut project, folder, "Book2", &["A"]);
        let book3 = book_with(&mut project, root, "Book3", &["A"]);
        let c = column_of(&project, book1, "C");
        let d = column_of(&project, book1, "D");
        set_formula(&mut project, c, "max([Book2]Sheet1!A)");
        set_formula(&mut project, d, "max([Book3]Sheet1!A)");
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        let copied_book1 = child(&project, copied, "Book1");
        let copied_book2 = child(&project, copied, "Book2");
        let remote = |column: NodeId| {
            project
                .tree()
                .node(column)
                .unwrap()
                .as_column()
                .unwrap()
                .meta()
                .formula
                .clone()
                .unwrap()
                .remote_sheets()
        };
        let read_by_c = remote(column_of(&project, copied_book1, "C"));
        assert_eq!(
            read_by_c.values().copied().collect::<Vec<_>>(),
            vec![sheet_of(&project, copied_book2)]
        );
        let read_by_d = remote(column_of(&project, copied_book1, "D"));
        assert_eq!(
            read_by_d.values().copied().collect::<Vec<_>>(),
            vec![sheet_of(&project, book3)]
        );
        // The original keeps its own.
        let original_c = remote(c);
        assert_eq!(
            original_c.values().copied().collect::<Vec<_>>(),
            vec![sheet_of(&project, book2)]
        );
    }

    fn calculation_in(project: &mut Project, x: NodeId, y: NodeId) -> NodeId {
        project
            .add_calculation(CalculationDraft {
                destination: None,
                operation: stokesforge_analysis::ops::Operation::Correct {
                    op: stokesforge_analysis::correct::CorrectOp::Divide,
                },
                series: vec![SeriesRef {
                    x: Some(x),
                    y,
                    sigma: None,
                }],
                aux: None,
                references: Vec::new(),
                outputs: vec![OutputDraft {
                    series: 0,
                    key: "corrected".into(),
                    index: None,
                    meta: ColumnMeta::default(),
                    data: vec![1.0, 2.0, 3.0],
                }],
                results: vec![SeriesResult::default()],
                auto_recalc: true,
                low_r2_dialog: true,
            })
            .unwrap()
    }

    #[test]
    fn a_calculation_inside_the_folder_gets_a_new_identity_and_the_copied_columns() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder").unwrap();
        let book = book_with(&mut project, folder, "Book1", &["X", "Y"]);
        let x = column_of(&project, book, "X");
        let y = column_of(&project, book, "Y");
        let original = calculation_in(&mut project, x, y);
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        let copied_sheet = sheet_of(&project, child(&project, copied, "Book1"));
        let copied_x = child(&project, copied_sheet, "X");
        let copied_y = child(&project, copied_sheet, "Y");
        let calculations = project.tree().calculations();
        assert_eq!(calculations.len(), 2);
        let (new_id, calc) = calculations
            .iter()
            .find(|(id, _)| **id != original)
            .unwrap();
        assert!(new_id.raw() > original.raw());
        assert_eq!(calc.series[0].x, Some(copied_x));
        assert_eq!(calc.series[0].y, copied_y);
        let output = calc.outputs[0].column.unwrap();
        assert_eq!(project.tree().parent(output).unwrap(), Some(copied_sheet));
        // The original calculation is untouched.
        let first = &calculations[&original];
        assert_eq!(first.series[0].y, y);
    }

    #[test]
    fn a_transposed_sheet_and_its_source_inside_the_folder_stay_linked_together() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder").unwrap();
        let book = project.add_workbook(folder, Some("Book1")).unwrap();
        let source = sheet_of(&project, book);
        for (i, data) in [[1.0, 2.0], [3.0, 4.0]].iter().enumerate() {
            let mut column = Column::from_f64(data);
            column.set_meta(ColumnMeta {
                x_prime: Some(i as f64),
                ..ColumnMeta::default()
            });
            project
                .add_column(source, None, Some(&format!("S{i}")), column)
                .unwrap();
        }
        let transposed = project.transpose_rows(source, &[0]).unwrap();
        let copied = copy_folder(&mut project, folder, "Folder copy 1");
        let copied_source = sheet_of(&project, child(&project, copied, "Book1"));
        assert_ne!(copied_source, source);
        let (copied_sheet, link) = project.tree().transposed_from(copied_source).unwrap();
        assert_ne!(copied_sheet, transposed);
        assert_eq!(link.source, copied_source);
        assert_eq!(
            project.tree().parent(copied_sheet).unwrap(),
            project.tree().parent(copied_source).unwrap()
        );
        assert!(project.tree().contains(link.x_column));
        assert_eq!(
            project.tree().parent(link.x_column).unwrap(),
            Some(copied_sheet)
        );
        assert!(link
            .inputs
            .iter()
            .all(|i| project.tree().parent(i.column).unwrap() == Some(copied_source)));
        // The original link is untouched.
        assert_eq!(
            project.tree().transposed_from(source).unwrap().0,
            transposed
        );
        assert!(
            !project
                .tree()
                .transpose_link(copied_sheet)
                .unwrap()
                .state(project.tree())
                .stale
        );
    }
    // -- one gesture, several roots (#391, S1) --

    fn copy_roots(project: &mut Project, roots: &[NodeId], suffix: &str) -> Vec<NodeId> {
        let copies = NodeCopy::capture_all(project.tree(), roots).unwrap();
        let parent = project.root();
        let items: Vec<_> = copies
            .into_iter()
            .map(|copy| {
                let name = format!("{}{suffix}", copy.root().name());
                stokesforge_core::CopyInsertion { parent, copy, name }
            })
            .collect();
        project.insert_copies(&items).unwrap()
    }

    fn remote_sheets(project: &Project, column: NodeId) -> Vec<NodeId> {
        project
            .tree()
            .node(column)
            .unwrap()
            .as_column()
            .unwrap()
            .meta()
            .formula
            .clone()
            .unwrap()
            .remote_sheets()
            .values()
            .copied()
            .collect()
    }

    #[test]
    fn a_graph_copied_with_its_workbook_plots_the_copied_workbook() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let book = book_with(&mut project, root, "Book1", &["A", "B"]);
        let b = column_of(&project, book, "B");
        let graph = project
            .add_graph(root, Some("Graph1"), graph_spec(&[b]))
            .unwrap();
        let copies = copy_roots(&mut project, &[book, graph], " copy");
        let copied_b = column_of(&project, copies[0], "B");
        assert_ne!(copied_b, b);
        assert_eq!(graph_columns(&project, copies[1]), vec![copied_b]);
        assert_eq!(graph_columns(&project, graph), vec![b]);
    }

    #[test]
    fn a_graph_listed_before_its_workbook_in_the_gesture_is_remapped_too() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let book = book_with(&mut project, root, "Book1", &["B"]);
        let b = column_of(&project, book, "B");
        let graph = project
            .add_graph(root, Some("Graph1"), graph_spec(&[b]))
            .unwrap();
        let copies = copy_roots(&mut project, &[graph, book], " copy");
        let copied_b = column_of(&project, copies[1], "B");
        assert_eq!(graph_columns(&project, copies[0]), vec![copied_b]);
    }

    #[test]
    fn a_graph_copied_without_its_workbook_still_reads_the_original() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let book = book_with(&mut project, root, "Book1", &["B"]);
        let other = book_with(&mut project, root, "Other", &["B"]);
        let b = column_of(&project, book, "B");
        let graph = project
            .add_graph(root, Some("Graph1"), graph_spec(&[b]))
            .unwrap();
        let copies = copy_roots(&mut project, &[graph, other], " copy");
        assert_eq!(graph_columns(&project, copies[0]), vec![b]);
    }

    #[test]
    fn a_formula_reads_the_copied_book_of_the_gesture_and_the_original_outside() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let book1 = book_with(&mut project, root, "Book1", &["A", "C", "D"]);
        let book2 = book_with(&mut project, root, "Book2", &["A"]);
        let book3 = book_with(&mut project, root, "Book3", &["A"]);
        let c = column_of(&project, book1, "C");
        let d = column_of(&project, book1, "D");
        set_formula(&mut project, c, "max([Book2]Sheet1!A)");
        set_formula(&mut project, d, "max([Book3]Sheet1!A)");
        let copies = copy_roots(&mut project, &[book1, book2], " copy");
        let read_by_c = remote_sheets(&project, column_of(&project, copies[0], "C"));
        assert_eq!(read_by_c, vec![sheet_of(&project, copies[1])]);
        let read_by_d = remote_sheets(&project, column_of(&project, copies[0], "D"));
        assert_eq!(read_by_d, vec![sheet_of(&project, book3)]);
        assert_eq!(remote_sheets(&project, c), vec![sheet_of(&project, book2)]);
    }

    #[test]
    fn a_calculation_between_two_roots_of_the_gesture_links_the_copies() {
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let book1 = book_with(&mut project, root, "Book1", &["X", "Y"]);
        let book2 = book_with(&mut project, root, "Book2", &["Z"]);
        let x = column_of(&project, book1, "X");
        let y = column_of(&project, book1, "Y");
        let original = calculation_in(&mut project, x, y);
        // The output column lives in Book2.
        let output = project.tree().calculations()[&original].outputs[0]
            .column
            .unwrap();
        let sheet2 = sheet_of(&project, book2);
        project.move_node(output, sheet2, 0).unwrap();
        let copies = copy_roots(&mut project, &[book1, book2], " copy");
        let (_, calc) = project
            .tree()
            .calculations()
            .iter()
            .find(|(id, _)| **id != original)
            .expect("the calculation travels with the gesture");
        assert_eq!(calc.series[0].y, column_of(&project, copies[0], "Y"));
        let copied_output = calc.outputs[0].column.unwrap();
        assert_eq!(
            project.tree().parent(copied_output).unwrap(),
            Some(sheet_of(&project, copies[1]))
        );
        // Copying only Book1 leaves the calculation with the original.
        let before = project.tree().calculations().len();
        copy_roots(&mut project, &[book1], " again");
        assert_eq!(project.tree().calculations().len(), before);
    }
}

// -- displayed order (#425) --

#[test]
fn displayed_children_sorts_folders_first_then_naturally_unless_manual() {
    let mut p = Project::new("P").unwrap();
    let root = p.root();
    let g10 = p.add_workbook(root, Some("Graph10")).unwrap();
    let b = p.add_folder(root, "B").unwrap();
    let book2 = p.add_workbook(root, Some("Book2")).unwrap();
    let g2 = p.add_workbook(root, Some("Graph2")).unwrap();
    let a = p.add_folder(root, "A").unwrap();
    assert_eq!(
        p.tree().displayed_children(root).unwrap(),
        vec![a, b, book2, g2, g10]
    );
    assert!(!p.set_folder_manual_order(root, true).unwrap());
    assert_eq!(
        p.tree().displayed_children(root).unwrap(),
        vec![g10, b, book2, g2, a]
    );
    assert!(p.set_folder_manual_order(root, false).unwrap());
    assert!(!p.tree().is_manual_order(root));
    // A non-folder is refused.
    assert!(p.set_folder_manual_order(g2, true).is_err());
}

// -- automatic graph names (#434) --

mod graph_names {
    use super::*;
    use stokesforge_plot::{PanelSpec, Panels, PlotSpec, SeriesSpec};

    fn spec_of(columns: &[NodeId]) -> PlotSpec {
        let mut panel = PanelSpec::default();
        for column in columns {
            panel.series.push(SeriesSpec::new(*column));
        }
        PlotSpec::default().with_panels(Panels::one(panel))
    }

    fn book_with_column(project: &mut Project, name: &str) -> NodeId {
        let root = project.root();
        let book = project.add_workbook(root, Some(name)).expect("workbook");
        let sheet = project.add_worksheet(book, None).expect("sheet");
        project
            .add_column(sheet, None, None, Column::new(ColumnType::Numeric))
            .expect("column")
    }

    fn graph_name(project: &mut Project, parent: NodeId, spec: PlotSpec) -> String {
        let id = project.add_graph(parent, None, spec).expect("graph");
        name_of(project, id)
    }

    #[test]
    fn numbers_after_the_workbook_name() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        let names: Vec<_> = (0..3)
            .map(|_| graph_name(&mut project, root, spec_of(&[col])))
            .collect();
        assert_eq!(names, ["Book1 plot", "Book1 plot 2", "Book1 plot 3"]);
    }

    #[test]
    fn empty_spec_keeps_graph_n() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        book_with_column(&mut project, "Book1");
        assert_eq!(
            graph_name(&mut project, root, PlotSpec::default()),
            "Graph1"
        );
    }

    #[test]
    fn first_series_decides() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let c1 = book_with_column(&mut project, "Book1");
        let c2 = book_with_column(&mut project, "Book2");
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[c2, c1])),
            "Book2 plot"
        );
    }

    #[test]
    fn taken_names_are_project_wide_and_case_insensitive() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        let folder = project.add_folder(root, "F").expect("folder");
        project
            .add_graph(folder, Some("book1 PLOT"), PlotSpec::default())
            .expect("graph");
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot 2"
        );
    }

    #[test]
    fn a_sibling_folder_counts_as_taken() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project.add_folder(root, "Book1 plot").expect("folder");
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot 2"
        );
    }

    #[test]
    fn too_long_names_fall_back_to_graph_n() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, &"b".repeat(251));
        assert_eq!(graph_name(&mut project, root, spec_of(&[col])), "Graph1");

        let col = book_with_column(&mut project, &"a".repeat(250));
        let first = graph_name(&mut project, root, spec_of(&[col]));
        assert_eq!(first, format!("{} plot", "a".repeat(250)));
        // The "... plot" candidate exceeds 255 chars: 250 + 5 = 255 fits,
        // but the numbered one (" 2") does not and falls back.
        assert_eq!(graph_name(&mut project, root, spec_of(&[col])), "Graph2");
    }

    fn plots(project: &mut Project, col: NodeId, n: usize) -> Vec<NodeId> {
        let root = project.root();
        (0..n)
            .map(|_| project.add_graph(root, None, spec_of(&[col])).unwrap())
            .collect()
    }

    #[test]
    fn numbering_continues_after_the_highest_never_filling_a_gap() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        let graphs = plots(&mut project, col, 3);
        project.remove(graphs[1]).unwrap();
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot 4"
        );
    }

    #[test]
    fn only_the_highest_left_gives_the_next_number() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        let graphs = plots(&mut project, col, 3);
        project.remove(graphs[0]).unwrap();
        project.remove(graphs[1]).unwrap();
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot 4"
        );
    }

    #[test]
    fn a_number_glued_to_plot_in_another_case_counts() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project
            .add_graph(root, Some("book1 PLOT7"), PlotSpec::default())
            .unwrap();
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot 8"
        );
    }

    #[test]
    fn other_suffixes_are_ignored() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project
            .add_graph(root, Some("Book1 plot old"), PlotSpec::default())
            .unwrap();
        project
            .add_graph(root, Some("Book1 plotter"), PlotSpec::default())
            .unwrap();
        assert_eq!(
            graph_name(&mut project, root, spec_of(&[col])),
            "Book1 plot"
        );
    }

    #[test]
    fn an_overflowing_number_falls_back_to_graph_n() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project
            .add_graph(
                root,
                Some("Book1 plot 18446744073709551615"),
                PlotSpec::default(),
            )
            .unwrap();
        assert_eq!(graph_name(&mut project, root, spec_of(&[col])), "Graph1");
    }

    #[test]
    fn a_number_too_big_to_parse_falls_back_to_graph_n() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project
            .add_graph(
                root,
                Some("Book1 plot 99999999999999999999999"),
                PlotSpec::default(),
            )
            .unwrap();
        assert_eq!(graph_name(&mut project, root, spec_of(&[col])), "Graph1");
    }

    #[test]
    fn explicit_name_wins() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        let id = project
            .add_graph(root, Some("Fig"), spec_of(&[col]))
            .expect("graph");
        assert_eq!(name_of(&project, id), "Fig");
    }

    #[test]
    fn a_removed_column_falls_back_without_panic() {
        let mut project = Project::new("t").unwrap();
        let root = project.root();
        let col = book_with_column(&mut project, "Book1");
        project.remove(col).expect("remove");
        assert_eq!(graph_name(&mut project, root, spec_of(&[col])), "Graph1");
    }
}

// -- sheet mark of an untouched import (#488) --

mod raw_sheet_mark {
    use super::*;
    use stokesforge_core::{NodeCopy, RawSheetMark};

    fn mark() -> Option<RawSheetMark> {
        Some(RawSheetMark {
            modified_base: "Sheet".into(),
        })
    }

    #[test]
    fn rename_clears_the_mark() {
        let mut demo = Demo::new();
        demo.project.rename(demo.sheet, "Raw Data").unwrap();
        demo.project.set_raw_mark(demo.sheet, mark()).unwrap();
        assert_eq!(demo.project.raw_mark(demo.sheet), mark().as_ref());
        demo.project.rename(demo.sheet, "Mine").unwrap();
        assert_eq!(demo.project.raw_mark(demo.sheet), None);
    }

    #[test]
    fn set_raw_mark_refuses_a_column_and_returns_the_previous_mark() {
        let mut demo = Demo::new();
        assert!(demo.project.set_raw_mark(demo.time, mark()).is_err());
        assert_eq!(demo.project.set_raw_mark(demo.sheet, mark()).unwrap(), None);
        assert_eq!(demo.project.set_raw_mark(demo.sheet, None).unwrap(), mark());
    }

    #[test]
    fn first_free_name_starts_at_one_whatever_the_sheet_count() {
        let mut demo = Demo::new();
        demo.project.rename(demo.sheet, "Data").unwrap();
        demo.project
            .add_worksheet(demo.book, Some("Other"))
            .unwrap();
        demo.project
            .add_worksheet(demo.book, Some("Third"))
            .unwrap();
        assert_eq!(
            demo.project
                .first_free_sheet_name(demo.book, "Sheet")
                .unwrap(),
            "Sheet1"
        );
        demo.project
            .add_worksheet(demo.book, Some("sheet1"))
            .unwrap();
        assert_eq!(
            demo.project
                .first_free_sheet_name(demo.book, "Sheet")
                .unwrap(),
            "Sheet2"
        );
    }

    #[test]
    fn a_duplicated_sheet_loses_the_mark_a_copied_book_keeps_it() {
        let mut demo = Demo::new();
        demo.project.set_raw_mark(demo.sheet, mark()).unwrap();
        let copy = demo
            .project
            .duplicate_worksheet(demo.sheet, "Copy")
            .unwrap();
        assert_eq!(demo.project.raw_mark(copy), None);
        assert_eq!(demo.project.raw_mark(demo.sheet), mark().as_ref());

        let book_copy = NodeCopy::capture(demo.project.tree(), demo.book).unwrap();
        let pasted = demo
            .project
            .insert_copy(demo.folder, &book_copy, "Pasted")
            .unwrap();
        let sheets = demo.project.tree().children(pasted).unwrap().to_vec();
        assert_eq!(demo.project.raw_mark(sheets[0]), mark().as_ref());
        assert_eq!(demo.project.raw_mark(sheets[1]), None);
    }
}

#[test]
fn script_settings_gets_a_name_a_path_and_refuses_a_duplicate() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let first = project
        .add_script_settings(root, None, "")
        .expect("script settings");
    assert_eq!(name_of(&project, first), "Settings1");
    assert_eq!(project.resolve_path("[Settings1]"), Ok(first));
    let second = project
        .add_script_settings(root, None, "")
        .expect("second script settings");
    assert_eq!(name_of(&project, second), "Settings2");
    assert!(matches!(
        project.add_script_settings(root, Some("Settings1"), ""),
        Err(CoreError::DuplicateName(_))
    ));
}

#[test]
fn set_script_settings_text_refuses_a_note() {
    let mut project = Project::new("Demo").expect("valid name");
    let root = project.root();
    let note = project.add_note(root, None, "n").expect("note");
    assert!(matches!(
        project.set_script_settings_text(note, "x = 1"),
        Err(CoreError::Structure(_))
    ));
    let settings = project
        .add_script_settings(root, None, "a = 1")
        .expect("settings");
    assert_eq!(
        project
            .set_script_settings_text(settings, "b = 2")
            .expect("text"),
        "a = 1"
    );
}
