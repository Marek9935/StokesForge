//! The notes an extension keeps about a column (#616): saved in the additive
//! `extension_notes` side field, absent from a file that has none, carried by
//! the object transport and by a duplicated sheet.

use stokesforge_core::{Column, ColumnMeta, NodeCopy, NodeId, NoteValue, Project};
use stokesforge_persistence::clipboard::{decode_objects, encode_objects};
use stokesforge_persistence::{load, save};

fn notes() -> stokesforge_core::ExtensionNotes {
    [
        (
            "Baseline".to_string(),
            [
                ("order".to_string(), NoteValue::Number(3.0)),
                ("mode".to_string(), NoteValue::Text("asls".into())),
            ]
            .into_iter()
            .collect(),
        ),
        (
            "Smoothing".to_string(),
            [("window".to_string(), NoteValue::Number(-0.0))]
                .into_iter()
                .collect(),
        ),
    ]
    .into_iter()
    .collect()
}

/// A project with one annotated column: (project, book, sheet, column).
fn annotated() -> (Project, NodeId, NodeId, NodeId) {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheet")[0];
    let column = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0]))
        .expect("column");
    project
        .set_column_meta(
            column,
            ColumnMeta {
                extension_notes: notes(),
                ..Default::default()
            },
        )
        .expect("notes");
    (project, book, sheet, column)
}

fn notes_of(project: &Project, column: NodeId) -> stokesforge_core::ExtensionNotes {
    project
        .tree()
        .node(column)
        .and_then(|node| node.as_column())
        .expect("column")
        .meta()
        .extension_notes
        .clone()
}

/// Witness: a field dropped from the serialized record loses the notes.
#[test]
fn notes_survive_save_and_load() {
    let (project, _, _, column) = annotated();
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("notes.stf");
    save(&project, &path).expect("save");
    let loaded = load(&path).expect("load");
    assert_eq!(notes_of(&loaded, column), notes());
}

/// An ordinary column writes no `extension_notes` field: its bytes are those of
/// before the field existed.
#[test]
fn a_column_without_notes_writes_no_field() {
    let (mut project, _, _, column) = annotated();
    project
        .set_column_meta(column, ColumnMeta::default())
        .expect("cleared");
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("plain.stf");
    save(&project, &path).expect("save");
    let bytes = std::fs::read(&path).expect("read");
    let needle = b"extension_notes";
    assert!(!bytes.windows(needle.len()).any(|w| w == needle));
    let loaded = load(&path).expect("load");
    assert!(notes_of(&loaded, column).is_empty());
}

/// A number a hand-edited file carries is loaded as is, even a NaN: only the
/// request of an extension refuses a non-finite one (invariant 10).
#[test]
fn a_hostile_note_number_loads_as_it_is() {
    let (mut project, _, _, column) = annotated();
    project
        .set_column_meta(
            column,
            ColumnMeta {
                extension_notes: [(
                    "Bad".to_string(),
                    [("x".to_string(), NoteValue::Number(f64::NAN))]
                        .into_iter()
                        .collect(),
                )]
                .into_iter()
                .collect(),
                ..Default::default()
            },
        )
        .expect("notes");
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("nan.stf");
    save(&project, &path).expect("save");
    let loaded = load(&path).expect("load");
    assert!(matches!(
        notes_of(&loaded, column)["Bad"]["x"],
        NoteValue::Number(n) if n.is_nan()
    ));
}

/// The object transport (copy and paste between projects) carries the notes.
/// Witness: notes emptied in the conversion of the transport.
#[test]
fn notes_follow_the_object_transport() {
    let (project, book, _, column) = annotated();
    let copy = NodeCopy::capture(project.tree(), book).expect("capture");
    let encoded = encode_objects("source", &[copy]).expect("encode");
    let (_, copies) = decode_objects(&encoded).expect("decode");
    let mut destination = Project::new("Destination").expect("project");
    let root = destination.root();
    let pasted = destination
        .insert_copy(root, &copies[0], "Copy")
        .expect("paste");
    let sheet = destination.tree().children(pasted).expect("sheet")[0];
    let target = destination.tree().children(sheet).expect("columns")[0];
    assert_eq!(notes_of(&destination, target), notes_of(&project, column));
}

/// A duplicated sheet carries the notes of its columns.
#[test]
fn notes_follow_a_duplicated_sheet() {
    let (mut project, _, sheet, _) = annotated();
    let copy = project.duplicate_worksheet(sheet, "Copy").expect("copy");
    let target = project.tree().children(copy).expect("columns")[0];
    assert_eq!(notes_of(&project, target), notes());
}
