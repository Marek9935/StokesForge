//! The matrix object is gone (#785): a file of an earlier version that holds
//! one still opens, without it, and the next save writes nothing of it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use stokesforge_core::{Column, NodeCopy, NodeId, NodeKind, Project};
use stokesforge_persistence::clipboard::{decode_objects, encode_objects};
use stokesforge_persistence::{
    load, load_with_report, save, save_with_geometries, PersistenceError, ViewTables,
    WindowGeometry,
};
use stokesforge_plot::{PanelSpec, Panels, PlotSpec, RawVariant, SeriesSpec};

use crate::common::{add_old_matrix, field, records, OLD_MATRIX};

/// `{hidden: true, label: "Map", comment: "kept"}`.
const HIDDEN_MATRIX: [u8; 32] = *b"\x83\xa6hidden\xc3\xa5label\xa3Map\xa7comment\xa4kept";

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("read")
}

/// Every witness file of format 1 was written by a version that had the matrix
/// object and holds `MBook1`: each opens, clean, with every other node of the file under
/// its identifier, name and parent, and without the matrix.
#[test]
fn every_witness_file_opens_without_its_matrix() {
    let witnesses = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/witnesses");
    let mut seen = 0;
    for entry in std::fs::read_dir(&witnesses).expect("witnesses") {
        let entry = entry.expect("entry");
        let path = entry.path().join("project.stf");
        // The current witnesses (`v1`, `v2`), and the one frozen before fixed
        // objects (#775), were written by a version that writes no matrix.
        let without = ["v1", "v2", "v1-before-fixed-objects"];
        if !path.exists() || without.iter().any(|v| entry.file_name() == *v) {
            continue;
        }
        let body: rmpv::Value = rmp_serde::from_slice(&read(&path)[8..]).expect("body");
        let mut in_the_file: Vec<(u64, String, Option<u64>)> = records(&body)
            .iter()
            .map(|record| {
                (
                    field(record, "id").as_u64().expect("id"),
                    field(record, "name").as_str().expect("name").to_string(),
                    field(record, "parent").as_u64(),
                )
            })
            .collect();
        let before = in_the_file.len();
        in_the_file.retain(|(_, name, _)| name != "MBook1");
        assert_eq!(before - in_the_file.len(), 1, "{path:?} holds one matrix");

        let (project, _, report) = load_with_report(&path).expect("witness reads back");
        assert!(report.is_clean(), "{path:?}: {report:?}");
        let mut loaded: Vec<(u64, String, Option<u64>)> = project
            .tree()
            .iter()
            .map(|(id, node)| {
                (
                    id.raw(),
                    node.name().to_string(),
                    node.parent().map(NodeId::raw),
                )
            })
            .collect();
        in_the_file.sort();
        loaded.sort();
        assert_eq!(loaded, in_the_file, "{path:?}");
        seen += 1;
    }
    assert!(seen >= 21, "{seen} witness files read");
}

/// A folder in manual order holding two notes around a node added by
/// `middle`, with a geometry and a column width for the middle and the first
/// note.
fn old_project(middle: impl FnOnce(&mut Project, NodeId) -> NodeId) -> (Project, ViewTables) {
    let mut project = Project::new("Old").expect("project");
    let folder = project
        .add_folder(project.root(), "Folder")
        .expect("folder");
    let first = project.add_note(folder, Some("First"), "a").expect("note");
    let middle = middle(&mut project, folder);
    project.add_note(folder, Some("Last"), "b").expect("note");
    project
        .set_folder_manual_order(folder, true)
        .expect("manual order");
    let geometry = WindowGeometry {
        x: 10.0,
        y: 20.0,
        width: 300.0,
        height: 200.0,
        view: None,
    };
    let view = ViewTables {
        window_geometries: HashMap::from([(first, geometry), (middle, geometry)]),
        column_widths: HashMap::from([(middle, 80.0)]),
    };
    (project, view)
}

/// What is left of the old file is, byte for byte, what a project that never
/// held the matrix writes.
#[test]
fn a_hidden_matrix_is_dropped_with_its_view_data_and_leaves_no_trace() {
    let dir = tempfile::tempdir().expect("folder");
    let (old_path, saved, twin_path) = (
        dir.path().join("old.stf"),
        dir.path().join("saved.stf"),
        dir.path().join("twin.stf"),
    );
    let (old, old_view) =
        old_project(|project, folder| add_old_matrix(project, folder, "MBook1", &HIDDEN_MATRIX));
    save_with_geometries(&old, &old_view, &old_path).expect("old file");

    let (project, view, report) = load_with_report(&old_path).expect("reads back");
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(view.window_geometries.len(), 1);
    assert!(view.column_widths.is_empty());
    save_with_geometries(&project, &view, &saved).expect("saved");

    // The twin: the matrix removed before anything is written.
    let mut gone = None;
    let (mut twin, mut twin_view) = old_project(|project, folder| {
        let id = add_old_matrix(project, folder, "MBook1", &HIDDEN_MATRIX);
        gone = Some(id);
        id
    });
    let gone = gone.expect("added");
    twin.remove(gone).expect("removed");
    twin_view.window_geometries.remove(&gone);
    twin_view.column_widths.remove(&gone);
    save_with_geometries(&twin, &twin_view, &twin_path).expect("twin");
    assert_eq!(read(&saved), read(&twin_path));
}

/// The matrix was the last node created, and the identifier counter of the file
/// lies below it: the name is free again, the identifier is not.
#[test]
fn the_name_of_a_dropped_matrix_is_free_and_its_identifier_is_not() {
    let dir = tempfile::tempdir().expect("folder");
    let path = dir.path().join("old.stf");
    let mut project = Project::new("Old").expect("project");
    let root = project.root();
    let matrix = add_old_matrix(&mut project, root, "MBook1", &OLD_MATRIX);
    save(&project, &path).expect("old file");

    let file = read(&path);
    let mut body: rmpv::Value = rmp_serde::from_slice(&file[8..]).expect("body");
    let rmpv::Value::Map(entries) = &mut body else {
        panic!("a map")
    };
    for (key, value) in entries {
        if key.as_str() == Some("next_id_hint") {
            *value = rmpv::Value::from(1_u64);
        }
    }
    let mut bytes = file[..8].to_vec();
    bytes.extend(rmp_serde::to_vec_named(&body).expect("encoded"));
    let lowered = dir.path().join("lowered.stf");
    std::fs::write(&lowered, bytes).expect("write");

    let mut loaded = load(&lowered).expect("reads back");
    let root = loaded.root();
    let book = loaded
        .add_workbook(root, Some("MBook1"))
        .expect("the name is free");
    assert!(book.raw() > matrix.raw(), "{book} after {matrix}");
}

/// A damaged file where the matrix carries the identifier of a note: refused
/// as a duplicate, never opened with one of the two missing.
#[test]
fn a_matrix_sharing_an_identifier_is_refused() {
    /// Gives the matrix the note's identifier and takes it out of the lists.
    fn damage(value: &mut rmpv::Value, matrix: u64, note: u64) {
        match value {
            rmpv::Value::Array(items) => {
                items.retain(|item| item.as_u64() != Some(matrix));
                for item in items {
                    damage(item, matrix, note);
                }
            }
            rmpv::Value::Map(entries) => {
                for (key, value) in entries {
                    if key.as_str() == Some("id") && value.as_u64() == Some(matrix) {
                        *value = rmpv::Value::from(note);
                    }
                    damage(value, matrix, note);
                }
            }
            _ => {}
        }
    }

    let dir = tempfile::tempdir().expect("folder");
    let path = dir.path().join("damaged.stf");
    let mut project = Project::new("Old").expect("project");
    let root = project.root();
    let note = project.add_note(root, Some("Note1"), "a").expect("note");
    let matrix = add_old_matrix(&mut project, root, "MBook1", &OLD_MATRIX);
    save(&project, &path).expect("old file");

    let file = read(&path);
    let mut body: rmpv::Value = rmp_serde::from_slice(&file[8..]).expect("body");
    damage(&mut body, matrix.raw(), note.raw());
    let mut bytes = file[..8].to_vec();
    bytes.extend(rmp_serde::to_vec_named(&body).expect("encoded"));
    std::fs::write(&path, bytes).expect("write");

    let result = load(&path);
    assert!(
        matches!(result, Err(PersistenceError::InvalidModel { .. })),
        "{result:?}"
    );
}

/// Only the matrix is retired: a kind of a newer version stays.
#[test]
fn another_unknown_kind_is_still_kept() {
    let dir = tempfile::tempdir().expect("folder");
    let (path, again) = (dir.path().join("new.stf"), dir.path().join("again.stf"));
    let newer = NodeKind::Unknown(RawVariant {
        name: "Image".to_string(),
        payload: OLD_MATRIX.to_vec(),
    });
    let mut project = Project::new("Newer").expect("project");
    let root = project.root();
    let image = project
        .insert_node(root, 0, "Image1", newer.clone())
        .expect("image");
    save(&project, &path).expect("saved");

    let loaded = load(&path).expect("reads back");
    assert_eq!(loaded.tree().get(image).expect("kept").kind(), &newer);
    save(&loaded, &again).expect("saved again");
    assert_eq!(read(&path), read(&again));
}

/// An earlier version running beside this one copies a matrix: pasting drops
/// it, alone or inside a folder, and the graph copied after it keeps its data.
#[test]
fn a_copied_matrix_is_not_pasted() {
    let mut project = Project::new("Old").expect("project");
    let root = project.root();
    let matrix = add_old_matrix(&mut project, root, "MBook1", &OLD_MATRIX);
    let folder = project.add_folder(root, "Folder").expect("folder");
    let note = project.add_note(folder, Some("Note1"), "a").expect("note");
    add_old_matrix(&mut project, folder, "MBook2", &OLD_MATRIX);
    let book = project.add_workbook(root, Some("Book1")).expect("book");
    let sheet = project.tree().children(book).expect("sheets")[0];
    let y = project
        .add_column(sheet, None, Some("B"), Column::from_f64(&[1.0, 2.0]))
        .expect("column");
    let mut panel = PanelSpec::default();
    panel.series.push(SeriesSpec::new(y));
    let graph = project
        .add_graph(
            root,
            Some("Graph1"),
            PlotSpec::default().with_panels(Panels::one(panel)),
        )
        .expect("graph");

    let copies = NodeCopy::capture_all(project.tree(), &[matrix, folder, graph]).expect("captured");
    let (_, pasted) =
        decode_objects(&encode_objects("old", &copies).expect("encoded")).expect("decoded");
    let roots: Vec<NodeId> = pasted.iter().map(|copy| copy.root().id()).collect();
    assert_eq!(roots, [folder, graph]);
    let inside: Vec<NodeId> = pasted[0].nodes().iter().map(|node| node.id()).collect();
    assert_eq!(inside, [folder, note]);
    assert_eq!(pasted[1].graph_data().len(), 1);

    let alone = NodeCopy::capture_all(project.tree(), &[matrix]).expect("captured");
    let (_, pasted) =
        decode_objects(&encode_objects("old", &alone).expect("encoded")).expect("decoded");
    assert!(pasted.is_empty());
}
