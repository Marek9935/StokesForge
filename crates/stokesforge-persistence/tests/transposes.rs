//! Linked transposed sheets (#253) go through the `.stf` file: the link,
//! its fingerprints, and the derived states (stale, modified) are the same
//! after a round trip.

use stokesforge_core::{Column, ColumnMeta, ColumnRole, FollowMode, NodeId, Project, ValueBlock};
use stokesforge_persistence::{load, save};

fn project() -> (Project, NodeId, NodeId) {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let source = project.tree().children(book).unwrap()[0];
    for i in 0..3 {
        let mut column = Column::from_f64(&[1.0 + f64::from(i), 5.0]);
        column.set_meta(ColumnMeta {
            x_prime: Some(f64::from(i) * 10.0),
            ..ColumnMeta::default()
        });
        project
            .add_column(source, None, Some(&format!("C{i}")), column)
            .unwrap();
    }
    let sheet = project.transpose_rows(source, &[0, 1]).unwrap();
    (project, source, sheet)
}

fn state(project: &Project, sheet: NodeId) -> (bool, bool) {
    let s = project
        .tree()
        .transpose_link(sheet)
        .unwrap()
        .state(project.tree());
    (s.stale, s.modified)
}

#[test]
fn the_link_and_its_derived_states_survive_a_round_trip() {
    let (mut project, source, sheet) = project();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.stf");
    save(&project, &path).unwrap();
    let back = load(&path).unwrap();
    assert_eq!(back.tree().transposes(), project.tree().transposes());
    assert_eq!(state(&back, sheet), (false, false));

    // Stale and modified: the state is found again, nothing is stored as is.
    let first = project.tree().children(source).unwrap()[0];
    project
        .set_values(first, 0, ValueBlock::Float(vec![99.0]))
        .unwrap();
    let row = project.tree().children(sheet).unwrap()[1];
    project
        .set_values(row, 0, ValueBlock::Float(vec![-3.0]))
        .unwrap();
    assert_eq!(state(&project, sheet), (true, true));
    save(&project, &path).unwrap();
    let back = load(&path).unwrap();
    assert_eq!(state(&back, sheet), (true, true));
    assert_eq!(
        back.tree().transposed_from(source).map(|(s, _)| s),
        Some(sheet)
    );
}

#[test]
fn two_saves_of_the_same_project_have_the_same_links() {
    let (project, _, _) = project();
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.stf"), dir.path().join("b.stf"));
    save(&project, &a).unwrap();
    save(&project, &b).unwrap();
    assert_eq!(
        load(&a).unwrap().tree().transposes(),
        load(&b).unwrap().tree().transposes()
    );
}

/// (#463) The box travels with the file, checked or not.
#[test]
fn the_automatic_box_survives_a_round_trip_in_both_states() {
    let (mut project, _source, sheet) = project();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.stf");
    assert!(project.tree().transpose_link(sheet).unwrap().auto_recalc);
    save(&project, &path).unwrap();
    let back = load(&path).unwrap();
    assert!(back.tree().transpose_link(sheet).unwrap().auto_recalc);
    project.set_transpose_auto(sheet, false).unwrap();
    save(&project, &path).unwrap();
    let back = load(&path).unwrap();
    assert!(!back.tree().transpose_link(sheet).unwrap().auto_recalc);
    assert_eq!(back.tree().transposes(), project.tree().transposes());
}

/// (#493) A link in index mode keeps its `NaN` x' bits through the file: not
/// stale after loading, and the x' column still holds 1, 2, 3.
#[test]
fn an_index_mode_link_survives_a_round_trip() {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let source = project.tree().children(book).unwrap()[0];
    for i in 0..3 {
        let column = Column::from_f64(&[1.0 + f64::from(i), 5.0]);
        project
            .add_column(source, None, Some(&format!("C{i}")), column)
            .unwrap();
    }
    let sheet = project.transpose_rows(source, &[0]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.stf");
    save(&project, &path).unwrap();
    let back = load(&path).unwrap();
    assert_eq!(state(&back, sheet), (false, false));
    let link = back.tree().transpose_link(sheet).unwrap();
    assert!(link.is_index_mode());
    let x = back
        .tree()
        .node(link.x_column)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap();
    assert_eq!(x.to_vec(), vec![1.0, 2.0, 3.0]);
}

/// The version number in the header of a `.stf`.
fn header_version(path: &std::path::Path) -> u32 {
    let bytes = std::fs::read(path).unwrap();
    u32::from_le_bytes(bytes[4..8].try_into().unwrap())
}

/// (#784) A sheet that follows X values comes back so, in a file of format 2;
/// by row number the file stays in format 1, which older versions open.
/// Witness: every file in one format.
#[test]
fn only_a_file_that_follows_an_x_value_is_of_format_2() {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let source = project.tree().children(book).unwrap()[0];
    let mut x = Column::from_f64(&[400.0, 450.0]);
    x.set_meta(ColumnMeta {
        role: ColumnRole::X,
        ..ColumnMeta::default()
    });
    project.add_column(source, None, Some("W"), x).unwrap();
    project
        .add_column(source, None, Some("S"), Column::from_f64(&[1.0, 2.0]))
        .unwrap();
    let sheet = project.transpose_rows(source, &[1]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.stf");
    save(&project, &path).unwrap();
    assert_eq!(header_version(&path), 2);
    let back = load(&path).unwrap();
    assert_eq!(back.tree().transposes(), project.tree().transposes());
    let link = back.tree().transpose_link(sheet).unwrap();
    assert_eq!(link.follow, FollowMode::XValue);

    project
        .set_transpose_follow(sheet, FollowMode::RowNumber)
        .unwrap();
    let path = dir.path().join("u.stf");
    save(&project, &path).unwrap();
    assert_eq!(header_version(&path), 1);
    let link_back = load(&path).unwrap();
    assert_eq!(
        link_back.tree().transpose_link(sheet).unwrap().follow,
        FollowMode::RowNumber
    );
}
