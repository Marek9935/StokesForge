//! Project themes and their ids (#635): the project allocates the id a
//! graph's theme link names (invariant 7).

use std::sync::Arc;

use stokesforge_core::{CoreError, NodeId, Project};
use stokesforge_plot::{GraphTheme, PlotSpec};

fn theme(name: &str) -> GraphTheme {
    GraphTheme::capture(name, &PlotSpec::empty("t"))
}

fn ids(themes: &[GraphTheme]) -> Vec<NodeId> {
    themes.iter().map(|t| t.id.expect("an id")).collect()
}

/// Every theme without an id gets a fresh one, in order, and the stored list
/// is returned next to the previous one, so a history entry can replay it.
#[test]
fn storing_themes_allocates_fresh_ids_and_returns_the_stored_list() {
    let mut project = Project::new("P").unwrap();
    let (before, after) = project
        .set_project_themes(vec![theme("A"), theme("B")])
        .expect("stored");
    assert!(before.is_empty());
    let [a, b] = ids(&after)[..] else {
        panic!("two ids")
    };
    assert!(a != b && a.raw() > 0);
    assert_eq!(project.tree().project_themes(), after.as_slice());

    // Renaming keeps the id; a new theme takes a new one, never a used one.
    let mut renamed = after.clone();
    renamed[0].name = "A2".into();
    renamed.push(theme("C"));
    let (_, again) = project.set_project_themes(renamed).expect("stored");
    assert_eq!(&ids(&again)[..2], &[a, b]);
    let c = ids(&again)[2];
    assert!(c != a && c != b);

    // Deleting a theme never frees its id for the next one.
    let (_, fewer) = project
        .set_project_themes(vec![again[0].clone()])
        .expect("stored");
    assert_eq!(ids(&fewer), [a]);
    let (_, last) = project
        .set_project_themes(vec![fewer[0].clone(), theme("D")])
        .expect("stored");
    let d = ids(&last)[1];
    assert!(d != a && d != b && d != c);
}

/// An id used twice is refused with nothing written and no id consumed; an id
/// the project never issued is replaced by a fresh one.
#[test]
fn a_duplicate_id_is_refused_and_a_foreign_id_is_replaced() {
    let mut project = Project::new("P").unwrap();
    let (_, stored) = project
        .set_project_themes(vec![theme("A")])
        .expect("stored");
    let a = ids(&stored)[0];

    let mut twice = vec![stored[0].clone(), theme("B")];
    twice[1].id = Some(a);
    let err = project.set_project_themes(twice).expect_err("duplicate id");
    assert!(matches!(err, CoreError::Structure(_)), "{err:?}");
    assert_eq!(project.tree().project_themes(), stored.as_slice());

    let mut foreign = theme("B");
    foreign.id = Some(NodeId::from_raw(1_000_000));
    let (_, after) = project
        .set_project_themes(vec![stored[0].clone(), foreign])
        .expect("stored");
    let b = ids(&after)[1];
    assert!(b != a && b.raw() < 1_000_000, "the foreign id is replaced");
    let next = project
        .set_project_themes(vec![after[0].clone(), after[1].clone(), theme("C")])
        .expect("stored")
        .1;
    assert!(ids(&next)[2].raw() > b.raw());
}

/// Themes read from a file written before ids existed (none), or a hostile one
/// (repeated, zero), get distinct fresh ids at load, and the allocator resumes
/// beyond the ids the file carries.
#[test]
fn loaded_themes_without_a_usable_id_get_one() {
    let project = Project::new("P").unwrap();
    let mut themes = vec![theme("None"), theme("Kept"), theme("Again"), theme("Zero")];
    themes[1].id = Some(NodeId::from_raw(40));
    themes[2].id = Some(NodeId::from_raw(40));
    themes[3].id = Some(NodeId::from_raw(0));
    let tree = (**project.tree()).clone().with_project_themes(themes);
    let mut loaded = Project::from_tree(Arc::new(tree), 2);
    let stored = loaded.tree().project_themes().to_vec();
    let found = ids(&stored);
    assert_eq!(found[1], NodeId::from_raw(40), "the first carrier keeps it");
    for (i, id) in found.iter().enumerate() {
        assert!(id.raw() != 0, "{i}");
        assert!(
            found.iter().filter(|other| *other == id).count() == 1,
            "{i}"
        );
    }
    // The allocator is beyond every id the file carries.
    let (_, after) = loaded
        .set_project_themes(vec![stored[0].clone(), theme("New")])
        .expect("stored");
    assert!(ids(&after)[1].raw() > 40);
}

/// A graph pasted from another project drops its theme link (the id would name
/// another theme there); pasted inside the same project it keeps it. Witness:
/// the link kept on an external copy.
#[test]
fn a_graph_pasted_into_another_project_drops_its_theme_link() {
    use stokesforge_core::NodeCopy;
    let mut source = Project::new("S").unwrap();
    let root = source.root();
    let (_, stored) = source.set_project_themes(vec![theme("A")]).expect("stored");
    let mut spec = PlotSpec::empty("g");
    spec.theme = stored[0].id;
    let graph = source.add_graph(root, Some("G"), spec).unwrap();
    let copy = NodeCopy::capture(source.tree(), graph).unwrap();

    let same = source.insert_copy(root, &copy, "G2").unwrap();
    let linked = |project: &Project, id| match project.tree().node(id).unwrap().kind() {
        stokesforge_core::NodeKind::Graph { spec, .. } => spec.theme,
        other => panic!("expected a graph, got {other:?}"),
    };
    assert_eq!(linked(&source, same), stored[0].id, "same project: kept");

    let mut other = Project::new("T").unwrap();
    let other_root = other.root();
    let pasted = other
        .insert_copy(other_root, &copy.into_external(), "G")
        .unwrap();
    assert_eq!(linked(&other, pasted), None, "another project: dropped");
}

/// #649: two copies named "Light" of different origins are kept side by side
/// (each keeps its own id), the same origin twice is refused, and
/// `ensure_project_theme` reaches the copy of its own origin only. Witness:
/// comparing the name alone in `check_theme_list` or `ensure_project_theme`
/// fails one of the assertions.
#[test]
fn two_copies_of_one_name_coexist_when_their_origins_differ() {
    use stokesforge_plot::ThemeOrigin;
    let of = |origin| GraphTheme {
        origin,
        ..theme("Light")
    };
    let mut project = Project::new("P").unwrap();
    let (_, stored) = project
        .set_project_themes(vec![of(ThemeOrigin::Default), of(ThemeOrigin::User)])
        .expect("two origins, one name");
    assert_eq!(stored.len(), 2);

    let err = project
        .set_project_themes(vec![of(ThemeOrigin::User), of(ThemeOrigin::User)])
        .expect_err("same origin twice");
    assert!(matches!(err, CoreError::DuplicateName(_)));

    let user_id = project
        .ensure_project_theme(of(ThemeOrigin::User))
        .expect("ensure");
    let default_id = project
        .ensure_project_theme(of(ThemeOrigin::Default))
        .expect("ensure");
    assert_eq!(Some(user_id), stored[1].id);
    assert_eq!(Some(default_id), stored[0].id);
    assert_eq!(project.tree().project_themes().len(), 2);
}
