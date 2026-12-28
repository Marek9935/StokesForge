//! Graph themes made of parts, seen from the state (#635): applying to several
//! graphs in one history step, the file copy, the link, the draft of Graph
//! Properties, save under an existing name, Default themes that never change, the default
//! theme of new graphs, the theme an older graph equals, the hand edits.

use std::path::Path;

use stokesforge_app_state::state::{Action, AppState, PlotSettingsTab};
use stokesforge_app_state::themes::{ThemeGroup, ThemeKey};
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{CurveColorSource, PlotSpec, ThemePart, ThemeParts};
use stokesforge_session::Session;

fn start(dir: &Path) -> (Session, AppState) {
    let mut project = Project::new("Themes").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("workbook");
    let session = Session::spawn(project, None).expect("session");
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.join("preferences.json"),
        )),
    )
    .expect("state");
    state.use_user_themes_file(dir.join("themes.json"));
    (session, state)
}

fn graph(state: &mut AppState, background: &str) -> NodeId {
    state.dispatch(Action::AddGraph);
    let graph = state.graphs().last().expect("a graph").0;
    // A new graph starts with Light and a copy of it in the file; these tests
    // start from a graph with no theme and a file with none.
    let mut spec = state.plot_spec(graph).expect("spec");
    spec.background = background.into();
    spec.theme = None;
    state.dispatch(Action::SetPlotSpec { graph, spec });
    for (_, id) in file_themes(state) {
        state.dispatch(Action::DeleteTheme {
            theme: ThemeKey::File(id),
        });
    }
    graph
}

const LIGHT: ThemeKey = ThemeKey::Software(0);
const DARK: ThemeKey = ThemeKey::Software(1);
const WORK: ThemeKey = ThemeKey::Software(5);

fn file_themes(state: &AppState) -> Vec<(String, NodeId)> {
    state
        .tree()
        .project_themes()
        .iter()
        .map(|theme| (theme.name.clone(), theme.id.expect("an id")))
        .collect()
}

fn undo(state: &mut AppState) {
    state.dispatch(Action::Undo);
}

/// Three graphs, one theme: one undo step, the theme copied into the file
/// once, each graph carries the link. Witness: one macro per graph (three
/// undos needed), or the copy repeated.
#[test]
fn apply_to_three_graphs_is_one_undo_step_and_one_file_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let graphs: Vec<NodeId> = (0..3).map(|_| graph(&mut state, "#aa0000")).collect();
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: graphs.clone(),
    });
    let themes = file_themes(&state);
    assert_eq!(themes.len(), 1, "the theme is copied once");
    assert_eq!(themes[0].0, "Dark");
    for g in &graphs {
        let spec = state.plot_spec(*g).unwrap();
        assert_eq!(spec.background, "#1e1e1e");
        assert_eq!(spec.theme, Some(themes[0].1));
        let link = state.graph_theme(*g).expect("a theme");
        assert!(link.explicit && link.key == ThemeKey::File(themes[0].1));
    }
    undo(&mut state);
    assert!(
        file_themes(&state).is_empty(),
        "one undo takes the copy back"
    );
    for g in &graphs {
        let spec = state.plot_spec(*g).unwrap();
        assert_eq!(spec.background, "#aa0000");
        assert_eq!(spec.theme, None);
    }
    state.dispatch(Action::Redo);
    assert_eq!(file_themes(&state), themes, "redo gives the same ids");
}

/// Applying again changes nothing and writes no history entry; a second theme
/// copies a second time.
#[test]
fn applying_the_same_theme_again_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let revision = state.revision();
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    assert_eq!(state.revision(), revision);
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: LIGHT,
        graphs: vec![g],
    });
    assert_eq!(file_themes(&state).len(), 2);
}

/// A theme without Curves keeps hand-picked curves and recolours the
/// automatic ones for the new background.
#[test]
fn a_theme_without_curves_recolours_automatic_curves_only() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#ffffff");
    let mut spec = state.plot_spec(g).unwrap();
    let panel = spec.panels.get_mut(0).unwrap();
    for (i, (color, source)) in [
        (
            stokesforge_plot::palette_color(0),
            CurveColorSource::Automatic,
        ),
        ("#123456", CurveColorSource::Picked),
    ]
    .into_iter()
    .enumerate()
    {
        let mut series = stokesforge_plot::SeriesSpec::new(NodeId::from_raw(1000 + i as u64));
        series.line.color = color.to_string();
        series.symbol.color = color.to_string();
        series.color_source = source;
        panel.series.push(series);
    }
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let series = state.plot_spec(g).unwrap().panels.as_slice()[0]
        .series
        .clone();
    assert_eq!(series[0].line.color, stokesforge_plot::DARK_PALETTE[0]);
    assert_eq!(series[1].line.color, "#123456");
}

/// Graph Properties: the theme applied into the draft brings its file copy
/// into the window's macro; Cancel gives back the graph AND the file. OK
/// keeps both. Witness: the copy made outside the macro stays after Cancel.
#[test]
fn the_draft_apply_joins_the_window_macro_and_cancel_takes_the_copy_back() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    for keep in [false, true] {
        state.dispatch(Action::OpenPlotSettings {
            graph: g,
            tab: PlotSettingsTab::Theme,
            axis: None,
            section: None,
        });
        state.begin_plot_edit(g);
        state.dispatch(Action::ApplyThemeIntoDraft {
            theme: DARK,
            graph: g,
        });
        assert_eq!(state.plot_edit().unwrap().spec.background, "#1e1e1e");
        assert_eq!(file_themes(&state).len(), 1, "the copy is made");
        if keep {
            state.close_plot_settings();
            assert_eq!(state.plot_spec(g).unwrap().background, "#1e1e1e");
            assert_eq!(file_themes(&state).len(), 1);
            assert!(state.plot_spec(g).unwrap().theme.is_some());
        } else {
            state.cancel_plot_settings();
            assert_eq!(state.plot_spec(g).unwrap().background, "#aa0000");
            assert!(file_themes(&state).is_empty(), "Cancel takes the copy back");
            assert_eq!(state.plot_spec(g).unwrap().theme, None);
        }
    }
}

/// A new graph with a default theme: the graph, the file copy and the link are
/// one history step. Witness: two commands outside one macro need two undos.
#[test]
fn a_new_graph_with_a_default_theme_is_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    state.dispatch(Action::SetDefaultThemeKey(Some(DARK)));
    assert_eq!(state.default_theme_key(), Some(DARK));
    let before = state.graphs().len();
    state.dispatch(Action::AddGraph);
    assert_eq!(state.graphs().len(), before + 1);
    let g = state.graphs().last().unwrap().0;
    let spec = state.plot_spec(g).unwrap();
    assert_eq!(spec.background, "#1e1e1e");
    assert_eq!(file_themes(&state).len(), 1);
    assert_eq!(spec.theme, Some(file_themes(&state)[0].1));
    undo(&mut state);
    assert_eq!(state.graphs().len(), before, "one undo takes the graph");
    assert!(file_themes(&state).is_empty(), "and the copy");
    // Without a chosen default the graph starts with Work (#649).
    state.dispatch(Action::SetDefaultThemeKey(None));
    assert_eq!(state.default_theme_key(), Some(WORK));
    state.dispatch(Action::AddGraph);
    let g = state.graphs().last().unwrap().0;
    let work = file_themes(&state)
        .into_iter()
        .find(|(name, _)| name == "Work")
        .expect("a copy of Work");
    assert_eq!(state.plot_spec(g).unwrap().theme, Some(work.1));
    assert_eq!(state.plot_spec(g).unwrap().background, "#ffffff");
    // Work is an open frame at 18 x 12 cm. Witness: the fallback still Light.
    let spec = state.plot_spec(g).unwrap();
    assert!(!spec.panels.as_slice()[0].frame_closed());
    assert_eq!(spec.frame_widths, vec![510.0]);
    assert_eq!(spec.frame_heights, vec![340.0]);
    // #649: Light, chosen as the default, is closed: a new graph is a closed
    // frame with plain mirrors. Witness: an open Light.
    state.dispatch(Action::SetDefaultThemeKey(Some(LIGHT)));
    state.dispatch(Action::AddGraph);
    let g = state.graphs().last().unwrap().0;
    let panel = state.plot_spec(g).unwrap().panels.as_slice()[0].clone();
    assert!(panel.frame_closed());
    assert!(!panel.top.tick_labels && !panel.top.ticks);
}

/// Save under a new name: a User theme, the graph follows it through a file
/// copy. Save under an existing name: only the ticked parts change. Witness:
/// every part replaced.
#[test]
fn save_as_a_new_theme_then_replace_only_the_ticked_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#336699");
    state.dispatch(Action::SaveGraphAsTheme {
        graph: g,
        name: "Mine".into(),
        parts: ThemeParts::of(&[ThemePart::Colours, ThemePart::Legend]),
    });
    let items = state.theme_items();
    let mine = items
        .iter()
        .find(|i| i.name == "Mine" && i.group == ThemeGroup::User)
        .expect("a theme");
    assert_eq!(
        mine.theme.parts,
        ThemeParts::of(&[ThemePart::Colours, ThemePart::Legend])
    );
    assert_eq!(mine.theme.style.background, "#336699");
    assert_eq!(
        file_themes(&state).len(),
        1,
        "the graph follows a file copy"
    );
    assert_eq!(
        state.graph_theme(g).map(|l| l.key),
        Some(ThemeKey::File(file_themes(&state)[0].1))
    );
    // Change the graph: another background and a legend look.
    let mut spec = state.plot_spec(g).unwrap();
    spec.background = "#995533".into();
    spec.panels.get_mut(0).unwrap().legend.columns = 4;
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    // Save only the Legend part under the same name.
    state.dispatch(Action::SaveGraphAsTheme {
        graph: g,
        name: "mine".into(),
        parts: ThemeParts::only(ThemePart::Legend),
    });
    let items = state.theme_items();
    let mine = items
        .iter()
        .find(|i| i.name == "Mine" && i.group == ThemeGroup::User)
        .expect("a theme");
    assert_eq!(mine.theme.style.background, "#336699", "Colours untouched");
    assert_eq!(mine.theme.style.panels.as_slice()[0].legend.columns, 4);
    assert_eq!(
        mine.theme.parts,
        ThemeParts::of(&[ThemePart::Colours, ThemePart::Legend])
    );
    assert_eq!(
        items
            .iter()
            .filter(|i| i.name.eq_ignore_ascii_case("mine"))
            .count(),
        2
    );
    // The file copy follows, id kept.
    assert_eq!(file_themes(&state).len(), 1);
    assert_eq!(state.tree().project_themes()[0].style.background, "#336699");
}

/// The ink the graph leaves automatic is written as colours in a saved theme.
#[test]
fn a_saved_theme_holds_forced_colours() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#1e1e1e");
    state.dispatch(Action::SaveGraphAsTheme {
        graph: g,
        name: "Night".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let theme = state
        .theme_items()
        .into_iter()
        .find(|item| item.name == "Night")
        .expect("saved");
    assert_eq!(theme.theme.style.axes_color, "#ffffff");
    assert_eq!(theme.theme.style.text_color, "#ffffff");
}

/// Default themes never change (#649). Saving "Light" with no user "Light"
/// makes the user's own "Light" in User, the Default Light is the original, the
/// graph that follows the Default copy keeps its copy, and the saved graph
/// follows a copy of the user's theme. Witness: `set_software` back (the
/// software theme edited in place) fails the original check.
#[test]
fn saving_light_makes_the_users_own_light_and_the_default_never_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let h = graph(&mut state, "#00aa00");
    let g1 = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: LIGHT,
        graphs: vec![g1],
    });
    let default_copy = file_themes(&state)[0].1;
    let original = state.theme_by_key(LIGHT).unwrap();
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    assert_eq!(state.theme_by_key(LIGHT).unwrap(), original);
    let items = state.theme_items();
    let default = items.iter().find(|item| item.key == LIGHT).unwrap();
    assert_eq!(default.group, ThemeGroup::Default);
    let user = items
        .iter()
        .find(|item| item.name == "Light" && item.group == ThemeGroup::User)
        .expect("the user's own Light");
    assert_eq!(user.theme.style.background, "#00aa00");
    assert_eq!(
        user.theme.parts,
        ThemeParts::only(ThemePart::Colours),
        "only the ticked parts: nothing of the Default's"
    );
    // g1 keeps the Default copy, untouched; the graph saved follows a User copy.
    let held = state.tree().project_themes().to_vec();
    assert_eq!(held.len(), 2, "two copies named Light, two origins");
    let of = |origin| held.iter().find(|t| t.origin == origin).unwrap().clone();
    assert_eq!(
        of(stokesforge_plot::ThemeOrigin::Default).id,
        Some(default_copy)
    );
    assert_eq!(
        of(stokesforge_plot::ThemeOrigin::Default).style,
        original.style
    );
    assert_eq!(
        of(stokesforge_plot::ThemeOrigin::User).style.background,
        "#00aa00"
    );
    assert_eq!(state.plot_spec(g1).unwrap().theme, Some(default_copy));
    assert_eq!(
        state.plot_spec(h).unwrap().theme,
        of(stokesforge_plot::ThemeOrigin::User).id
    );
    // The two copies of one name say where they come from.
    let origins: Vec<_> = state
        .theme_items()
        .into_iter()
        .filter(|item| item.group == ThemeGroup::File)
        .map(|item| item.origin)
        .collect();
    assert_eq!(
        origins,
        [
            Some(stokesforge_plot::ThemeOrigin::Default),
            Some(stokesforge_plot::ThemeOrigin::User)
        ]
    );
}

/// Saving "Light" again while the user's "Light" exists replaces it (only the
/// ticked parts), with a summary of that replacement; the Default Light and its
/// file copy do not move. Witness: a summary or a replacement taken from the
/// Default theme (name match over every group).
#[test]
fn saving_light_again_replaces_only_the_users_light() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let h = graph(&mut state, "#00aa00");
    let g1 = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: LIGHT,
        graphs: vec![g1],
    });
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let default_copy = state
        .tree()
        .project_themes()
        .iter()
        .find(|t| t.origin == stokesforge_plot::ThemeOrigin::Default)
        .unwrap()
        .clone();
    let mut spec = state.plot_spec(h).unwrap();
    spec.background = "#112233".into();
    state.dispatch(Action::SetPlotSpec { graph: h, spec });
    let window = stokesforge_app_state::themes::SaveThemeWindow {
        graph: h,
        name: "light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
        preset_for: String::new(),
    };
    let summary = state.save_summary(&window).expect("a replacement");
    assert!(summary.default_stays, "the Default of that name stays");
    assert!(summary.in_file, "its copy in the file is replaced too");
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let users: Vec<_> = state
        .theme_items()
        .into_iter()
        .filter(|item| item.group == ThemeGroup::User && item.name == "Light")
        .collect();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].theme.style.background, "#112233");
    let after = state.tree().project_themes().to_vec();
    assert_eq!(after.len(), 2);
    assert_eq!(
        after
            .iter()
            .find(|t| t.origin == stokesforge_plot::ThemeOrigin::Default)
            .unwrap(),
        &default_copy,
        "the Default copy did not move"
    );
    assert_eq!(
        after
            .iter()
            .find(|t| t.origin == stokesforge_plot::ThemeOrigin::User)
            .unwrap()
            .style
            .background,
        "#112233"
    );
}

/// The file keeps a copy of a user theme the library no longer holds (deleted,
/// or a file from another machine): saving "Light" makes the user's own "Light"
/// in User again, it does not edit that copy alone. Witness: a fallback that
/// also takes the copies of origin User replaces the file copy and leaves the
/// library without a "Light".
#[test]
fn saving_light_with_only_an_orphan_user_copy_makes_a_user_light() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let h = graph(&mut state, "#00aa00");
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let user = state
        .theme_items()
        .into_iter()
        .find(|i| i.name == "Light" && i.group == ThemeGroup::User)
        .expect("saved in User");
    state.dispatch(Action::DeleteTheme { theme: user.key });
    state.dispatch(Action::ConfirmDeleteTheme);
    assert!(state
        .theme_items()
        .iter()
        .all(|i| !(i.name == "Light" && i.group == ThemeGroup::User)));
    assert_eq!(state.tree().project_themes().len(), 1, "the orphan copy");
    let window = stokesforge_app_state::themes::SaveThemeWindow {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
        preset_for: String::new(),
    };
    assert!(
        state.save_summary(&window).is_none(),
        "a new theme, not a replacement"
    );
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    assert!(state
        .theme_items()
        .iter()
        .any(|i| i.name == "Light" && i.group == ThemeGroup::User));
}

/// g1 follows the Default Light; the user's Light is applied to g2: the file
/// holds two copies and g1's is unchanged, no graph is counted for the user's
/// theme and the green mark is not on it. Witness: a file lookup by name only.
#[test]
fn a_default_copy_and_a_user_copy_of_one_name_coexist() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let h = graph(&mut state, "#00aa00");
    let g1 = graph(&mut state, "#aa0000");
    let g2 = graph(&mut state, "#0000aa");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: LIGHT,
        graphs: vec![g1],
    });
    let default_copy = state.tree().project_themes()[0].clone();
    // The user's Light, from h; then drop the copy the save made in the file
    // so that applying it below is what makes the second copy.
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let user = state
        .theme_items()
        .into_iter()
        .find(|item| item.group == ThemeGroup::User && item.name == "Light")
        .unwrap();
    assert_eq!(state.theme_graph_count(user.key), 1, "only h follows it");
    assert!(!state.is_graph_theme(g1, user.key));
    assert!(state.is_graph_theme(g1, LIGHT));
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: user.key,
        graphs: vec![g2],
    });
    let held = state.tree().project_themes().to_vec();
    assert_eq!(held.len(), 2);
    assert_eq!(held[0], default_copy, "g1's copy is unchanged");
    assert_eq!(state.plot_spec(g1).unwrap().theme, default_copy.id);
    assert_eq!(state.theme_graph_count(user.key), 2);
    assert_eq!(state.theme_graph_count(LIGHT), 1);
}

/// The origin label shows only while two copies of the file bear one name.
/// Witness: always shown.
#[test]
fn the_origin_label_shows_only_when_two_copies_share_a_name() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let h = graph(&mut state, "#00aa00");
    let g1 = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: LIGHT,
        graphs: vec![g1],
    });
    let file_items = |state: &AppState| -> Vec<_> {
        state
            .theme_items()
            .into_iter()
            .filter(|item| matches!(item.key, ThemeKey::File(_)))
            .collect()
    };
    assert!(file_items(&state).iter().all(|item| item.origin.is_none()));
    state.dispatch(Action::SaveGraphAsTheme {
        graph: h,
        name: "Light".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    assert!(file_items(&state).iter().all(|item| item.origin.is_some()));
    // The Default group and the User group never carry one.
    assert!(state
        .theme_items()
        .iter()
        .filter(|item| item.group != ThemeGroup::File)
        .all(|item| item.origin.is_none()));
}

/// An older graph equals a theme: derived, never stored. The hidden built-ins
/// are not candidates. Hand edits are the parts that differ from the theme.
#[test]
fn an_unlinked_graph_reads_the_theme_it_equals_and_hand_edits_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    assert!(state.graph_theme(g).is_none());
    // Make the graph exactly Dark by applying it, then drop the link.
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let mut spec = state.plot_spec(g).unwrap();
    spec.theme = None;
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    state.refresh_theme_links();
    let link = state.graph_theme(g).expect("equals Dark");
    assert!(!link.explicit);
    assert_eq!(
        link.key,
        ThemeKey::File(file_themes(&state)[0].1),
        "the file's copy first"
    );
    assert_eq!(state.plot_spec(g).unwrap().theme, None, "never stored");
    // Relink and edit by hand.
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    assert!(state.graph_hand_edits(g).is_empty());
    let mut spec = state.plot_spec(g).unwrap();
    spec.background = "#445566".into();
    spec.panels.get_mut(0).unwrap().legend.columns = 7;
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    assert_eq!(
        state.graph_hand_edits(g),
        ThemeParts::only(ThemePart::Colours).with(ThemePart::Legend)
    );
}

/// The cache follows the project and the library: undo changes the answer.
#[test]
fn the_inferred_link_follows_the_tree_and_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    state.refresh_theme_links();
    assert!(state.graph_theme(g).is_none());
    let mut spec: PlotSpec = state.plot_spec(g).unwrap();
    let light = state.theme_by_key(LIGHT).unwrap();
    spec.apply_theme_parts(&light, light.parts);
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    state.refresh_theme_links();
    assert_eq!(state.graph_theme(g).map(|l| l.key), Some(LIGHT));
    undo(&mut state);
    state.refresh_theme_links();
    assert!(state.graph_theme(g).is_none());
}

/// Rename keeps the id (links stay); delete leaves « No theme » on the
/// graphs; a software theme keeps its name and cannot be deleted.
#[test]
fn rename_and_delete_a_file_theme_and_refuse_on_a_software_one() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let id = file_themes(&state)[0].1;
    state.dispatch(Action::RenameThemeKey {
        theme: ThemeKey::File(id),
        name: "Night".into(),
    });
    assert_eq!(file_themes(&state), vec![("Night".to_string(), id)]);
    assert_eq!(
        state.graph_theme(g).map(|l| l.key),
        Some(ThemeKey::File(id))
    );
    state.dispatch(Action::RenameThemeKey {
        theme: DARK,
        name: "X".into(),
    });
    assert!(state.theme_items().iter().all(|i| i.name != "X"));
    state.dispatch(Action::DeleteThemeKey { theme: DARK });
    assert!(state.theme_by_key(DARK).is_some());
    state.dispatch(Action::DeleteThemeKey {
        theme: ThemeKey::File(id),
    });
    assert!(file_themes(&state).is_empty());
    // The dangling link names nothing; the graph still equals Dark, which is
    // derived, not linked.
    assert!(state.graph_theme(g).is_none_or(|link| !link.explicit));
}

/// A user theme can be the default, a file theme cannot.
#[test]
fn the_default_theme_is_a_user_or_software_theme() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let id = file_themes(&state)[0].1;
    // The copy of Dark in the file equals the software Dark: that is the default.
    state.dispatch(Action::SetDefaultThemeKey(Some(ThemeKey::File(id))));
    assert_eq!(state.default_theme_key(), Some(DARK));
    // A theme of the file that only the file knows is copied into User, once.
    state.dispatch(Action::SaveGraphAsTheme {
        graph: g,
        name: "Filed".into(),
        parts: ThemeParts::only(ThemePart::Fonts),
    });
    let filed = file_themes(&state)
        .into_iter()
        .find(|(name, _)| name == "Filed")
        .expect("in the file")
        .1;
    // Drop the User copy the save made, keeping the file's.
    let user = state
        .theme_items()
        .into_iter()
        .find(|i| i.name == "Filed" && i.group == ThemeGroup::User)
        .expect("saved in User");
    state.dispatch(Action::ConfirmDeleteTheme);
    state.dispatch(Action::DeleteTheme { theme: user.key });
    state.dispatch(Action::ConfirmDeleteTheme);
    assert!(state
        .theme_items()
        .iter()
        .all(|i| !(i.name == "Filed" && i.group == ThemeGroup::User)));
    state.dispatch(Action::SetDefaultThemeKey(Some(ThemeKey::File(filed))));
    let default = state.default_theme_key().expect("a default");
    assert!(matches!(default, ThemeKey::User(_)), "{default:?}");
    assert_eq!(state.theme_by_key(default).unwrap().name, "Filed");
    // Again: the copy is reused, nothing is added.
    let users = |state: &AppState| {
        state
            .theme_items()
            .iter()
            .filter(|i| i.group == ThemeGroup::User)
            .count()
    };
    let count = users(&state);
    state.dispatch(Action::SetDefaultThemeKey(Some(ThemeKey::File(filed))));
    assert_eq!(users(&state), count);
    state.dispatch(Action::SaveGraphAsTheme {
        graph: g,
        name: "Mine".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    let mine = state
        .theme_items()
        .into_iter()
        .find(|i| i.name == "Mine" && i.group == ThemeGroup::User)
        .unwrap();
    state.dispatch(Action::SetDefaultThemeKey(Some(mine.key)));
    assert_eq!(state.default_theme_key(), Some(mine.key));
    assert!(state
        .theme_items()
        .iter()
        .any(|i| i.is_default && i.key == mine.key));
}

/// The three groups, in order. The Default group is the whole catalogue (#649):
/// Work first, then Light, Dark, Article, Slides, Slides Dark; the six built-ins
/// of #514 are nowhere. Witness: Work last (catalogue order) or the old list.
#[test]
fn the_default_group_lists_the_six_software_themes_work_first() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, state) = start(dir.path());
    let items = state.theme_items();
    let default: Vec<&str> = items
        .iter()
        .filter(|i| i.group == ThemeGroup::Default)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(
        default,
        ["Work", "Light", "Dark", "Article", "Slides", "Slides Dark"]
    );
    assert_eq!(items.len(), 6);
    let choices: Vec<String> = state
        .default_theme_choices()
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    assert_eq!(choices[0], "Work", "the Preferences list starts with Work");
}

/// A colour written by hand (the format toolbar, the colour of an object) is a
/// picked colour: no theme recolours it. Witness: the source left Automatic.
#[test]
fn a_hand_colour_makes_the_curve_picked() {
    use stokesforge_app_state::object_format::ObjectFormat;
    let mut series = stokesforge_plot::SeriesSpec::new(NodeId::from_raw(5));
    assert_eq!(series.color_source, CurveColorSource::Automatic);
    assert!(ObjectFormat::LineColor("#102030".into()).apply_series(&mut series));
    assert_eq!(series.line.color, "#102030");
    assert_eq!(series.color_source, CurveColorSource::Picked);
    // So is a line width set by hand (the style of a curve is a choice too).
    let mut other = stokesforge_plot::SeriesSpec::new(NodeId::from_raw(6));
    assert!(ObjectFormat::LineWidth(3.0).apply_series(&mut other));
    assert_eq!(other.color_source, CurveColorSource::Picked);
}

/// A graph of an older file has no stored frames; they are written when the
/// graph is next written. A theme saved from it keeps those frames, so the graph
/// that follows it has no phantom Size edit. Witness: the theme captured before
/// the frames are fixed.
#[test]
fn a_graph_saved_as_a_theme_has_no_phantom_size_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::new("Legacy").unwrap();
    let root = project.root();
    let graph = project
        .add_graph(root, Some("Old"), PlotSpec::default())
        .unwrap();
    let session = Session::spawn(project, None).unwrap();
    let mut state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.path().join("preferences.json"),
        )),
    )
    .unwrap();
    state.use_user_themes_file(dir.path().join("themes.json"));
    assert!(state.plot_spec(graph).unwrap().frame_widths.is_empty());
    state.dispatch(Action::SaveGraphAsTheme {
        graph,
        name: "Kept".into(),
        parts: ThemeParts::of(&[ThemePart::Colours, ThemePart::Size]),
    });
    assert!(!state.plot_spec(graph).unwrap().frame_widths.is_empty());
    assert_eq!(state.graph_hand_edits(graph), ThemeParts::NONE);
}

/// Closing Apply Theme closes the windows it opened over itself; Apply too.
/// Witness: the close leaving the Save window open (an orphan).
#[test]
fn closing_apply_theme_closes_its_children() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    for close in [Action::CloseApplyTheme, Action::ConfirmApplyTheme] {
        state.dispatch(Action::OpenApplyTheme { graphs: vec![g] });
        state.dispatch(Action::OpenSaveTheme {
            graph: g,
            theme: Some(LIGHT),
        });
        state.dispatch(Action::OpenRenameTheme {
            theme: ThemeKey::User(1),
        });
        assert!(state.theme_window().is_some() && state.save_theme_window().is_some());
        state.dispatch(close);
        assert!(state.theme_window().is_none());
        assert!(state.save_theme_window().is_none(), "no orphan Save window");
        assert!(state.rename_theme_window().is_none());
    }
}

/// The copy of the default theme in the file carries the star too, and its
/// Set as Default is then already done.
#[test]
fn the_file_copy_of_the_default_theme_is_the_default_too() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#aa0000");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    state.dispatch(Action::SetDefaultThemeKey(Some(DARK)));
    let starred: Vec<ThemeGroup> = state
        .theme_items()
        .into_iter()
        .filter(|item| item.is_default)
        .map(|item| item.group)
        .collect();
    assert_eq!(starred, [ThemeGroup::File, ThemeGroup::Default]);
}

/// What a theme gesture writes is a change of the project: the title shows it
/// unsaved, Save writes it, and the reopened file holds the graph's values, its
/// link and the copy of the theme. The three routes: Apply Theme, the Theme tab
/// of Graph Properties (OK), Save as Theme.
#[test]
fn theme_gestures_mark_the_project_modified_and_survive_save_and_reopen() {
    use stokesforge_core::NodeKind;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.stf");
    let mut project = Project::new("Persist").unwrap();
    let root = project.root();
    for name in ["A", "B", "C"] {
        project
            .add_graph(root, Some(name), PlotSpec::default())
            .unwrap();
    }
    stokesforge_persistence::save(&project, &path).unwrap();

    let open = |dir: &Path| {
        let project = stokesforge_persistence::load(&dir.join("p.stf")).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new_with_preferences(
            session.handle(),
            dir.join("p.stf").display().to_string(),
            stokesforge_app_state::preferences::Preferences::load_from(Some(
                dir.join("preferences.json"),
            )),
        )
        .unwrap();
        state.use_user_themes_file(dir.join("themes.json"));
        // Opened: nothing to save (the application marks a loaded file saved).
        state.dispatch(Action::Save);
        (session, state)
    };
    let reopened = |dir: &Path, name: &str| {
        let project = stokesforge_persistence::load(&dir.join("p.stf")).unwrap();
        let tree = project.tree().clone();
        let id = tree.child_by_name(tree.root(), name).unwrap().unwrap();
        let spec = match tree.node(id).unwrap().kind() {
            NodeKind::Graph { spec, .. } => spec.clone(),
            _ => panic!("a graph"),
        };
        let theme = spec
            .theme
            .and_then(|id| tree.project_themes().iter().find(|t| t.id == Some(id)))
            .map(|t| t.name.clone());
        (spec.background, theme)
    };
    let find = |state: &AppState, name: &str| {
        state
            .graphs()
            .into_iter()
            .find(|(_, n)| n == name)
            .unwrap()
            .0
    };

    // 1. Apply Theme.
    let (session, mut state) = open(dir.path());
    assert!(
        !state.window_title().contains('•'),
        "{}",
        state.window_title()
    );
    let a = find(&state, "A");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![a],
    });
    assert!(
        state.window_title().contains('•'),
        "{}",
        state.window_title()
    );
    state.dispatch(Action::Save);
    assert!(!state.window_title().contains('•'));
    drop((state, session));
    assert_eq!(
        reopened(dir.path(), "A"),
        ("#1e1e1e".to_string(), Some("Dark".to_string()))
    );

    // 2. The Theme tab: click, OK, Save.
    let (session, mut state) = open(dir.path());
    let b = find(&state, "B");
    state.dispatch(Action::OpenPlotSettings {
        graph: b,
        tab: PlotSettingsTab::Theme,
        axis: None,
        section: None,
    });
    state.begin_plot_edit(b);
    state.dispatch(Action::ApplyThemeIntoDraft {
        theme: DARK,
        graph: b,
    });
    state.close_plot_settings();
    assert!(
        state.window_title().contains('•'),
        "{}",
        state.window_title()
    );
    state.dispatch(Action::Save);
    drop((state, session));
    assert_eq!(
        reopened(dir.path(), "B"),
        ("#1e1e1e".to_string(), Some("Dark".to_string()))
    );

    // 3. Save as Theme.
    let (session, mut state) = open(dir.path());
    let c = find(&state, "C");
    state.dispatch(Action::SaveGraphAsTheme {
        graph: c,
        name: "Cream".into(),
        parts: ThemeParts::only(ThemePart::Colours),
    });
    assert!(
        state.window_title().contains('•'),
        "{}",
        state.window_title()
    );
    state.dispatch(Action::Save);
    drop((state, session));
    assert_eq!(reopened(dir.path(), "C").1, Some("Cream".to_string()));
}

/// A graph whose look differs from its theme has that look listed in the file
/// as « <Theme> 2 », preselected, so that Apply with nothing touched changes
/// nothing; the same look on two graphs is one variant; applied to another
/// graph it becomes a theme of the file; a graph with no theme gets « <Graph>
/// look »; Revert makes it go away.
#[test]
fn a_hand_made_look_is_a_numbered_variant_that_becomes_a_theme_when_used() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let iso25 = graph(&mut state, "#ffffff");
    let iso40 = graph(&mut state, "#ffffff");
    let kin = graph(&mut state, "#abcdef");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![iso25, iso40],
    });
    for g in [iso25, iso40] {
        let mut spec = state.plot_spec(g).unwrap();
        spec.background = "#102a54".into();
        state.dispatch(Action::SetPlotSpec { graph: g, spec });
    }
    let variants = |state: &AppState| {
        state
            .theme_items()
            .into_iter()
            .filter(|i| matches!(i.key, ThemeKey::Variant(_)))
            .collect::<Vec<_>>()
    };
    state.sync_variants();
    // One shared variant named Dark 2, in the file, for the two graphs.
    let listed = variants(&state);
    assert_eq!(listed.len(), 2, "Dark 2 and the look of the plain graph");
    let dark2 = listed.iter().find(|i| i.name == "Dark 2").expect("Dark 2");
    assert_eq!(dark2.group, ThemeGroup::File);
    assert_eq!(state.theme_graph_count(dark2.key), 2);
    assert_eq!(state.graph_variant(iso25), Some(dark2.key));
    assert_eq!(state.graph_variant(iso40), Some(dark2.key));
    assert!(state.is_graph_theme(iso25, dark2.key));
    assert!(!state.is_graph_theme(iso25, state.graph_theme(iso25).unwrap().key));
    // The plain graph (no theme) has « <Graph> look ».
    let kin_name = state.graph_name(kin);
    assert!(listed.iter().any(|i| i.name == format!("{kin_name} look")));
    // Apply opens on the variant; applying it to its own graphs does nothing.
    state.dispatch(Action::OpenApplyTheme {
        graphs: vec![iso25],
    });
    assert_eq!(state.theme_window().unwrap().selected, dark2.key);
    let revision = state.revision();
    state.dispatch(Action::ConfirmApplyTheme);
    assert_eq!(state.revision(), revision, "No change on Iso25");
    assert_eq!(file_themes(&state).len(), 1, "nothing was written");
    assert_eq!(state.plot_spec(iso25).unwrap().background, "#102a54");
    // Applied to another graph: one step, a theme of the file, graphs relinked.
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: dark2.key,
        graphs: vec![kin],
    });
    let names: Vec<String> = file_themes(&state).into_iter().map(|(n, _)| n).collect();
    assert!(names.contains(&"Dark 2".to_string()), "{names:?}");
    let id = file_themes(&state)
        .into_iter()
        .find(|(n, _)| n == "Dark 2")
        .unwrap()
        .1;
    for g in [iso25, iso40, kin] {
        assert_eq!(state.plot_spec(g).unwrap().theme, Some(id));
        assert_eq!(state.plot_spec(g).unwrap().background, "#102a54");
    }
    state.sync_variants();
    assert!(
        variants(&state).is_empty(),
        "no graph differs from its theme now"
    );
    undo(&mut state);
    state.sync_variants();
    assert!(!file_themes(&state).iter().any(|(n, _)| n == "Dark 2"));
    assert_eq!(state.plot_spec(kin).unwrap().theme, None);
    // Revert to Dark: the variant goes away when no graph has the look.
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![iso25, iso40],
    });
    state.sync_variants();
    assert!(!variants(&state).iter().any(|i| i.name == "Dark 2"));
}

/// Renaming a variant makes it a theme of the file under the new name.
#[test]
fn renaming_a_variant_makes_it_a_theme_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (_session, mut state) = start(dir.path());
    let g = graph(&mut state, "#ffffff");
    state.dispatch(Action::ApplyThemeToGraphs {
        theme: DARK,
        graphs: vec![g],
    });
    let mut spec = state.plot_spec(g).unwrap();
    spec.background = "#102a54".into();
    state.dispatch(Action::SetPlotSpec { graph: g, spec });
    state.sync_variants();
    let variant = state.graph_variant(g).expect("a variant");
    state.dispatch(Action::RenameThemeKey {
        theme: variant,
        name: "Navy".into(),
    });
    assert!(file_themes(&state).iter().any(|(n, _)| n == "Navy"));
    state.sync_variants();
    assert_eq!(state.graph_variant(g), None);
    assert_eq!(state.graph_theme(g).map(|l| l.explicit), Some(true));
}

/// #649: a user who had edited Light (a version 1 themes file) and chosen it as
/// the default for new graphs keeps both: the edit is now their own "Light" in
/// User and the default theme follows it, the Default Light is the original.
/// The file is rewritten at version 2. Witness: no remap of the preference
/// leaves the default on the Default Light.
#[test]
fn a_default_theme_that_named_an_edited_built_in_follows_the_migrated_user_theme() {
    let dir = tempfile::tempdir().unwrap();
    let mut edited = PlotSpec::empty("g");
    edited.background = "#abcdef".into();
    let bytes = stokesforge_persistence::encode_theme(&stokesforge_plot::GraphTheme::capture(
        "Light", &edited,
    ))
    .unwrap();
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let themes = serde_json::json!({
        "version": 1, "next_id": 1, "themes": [],
        "overrides": { "light": hex }, "uses": {}
    });
    std::fs::write(dir.path().join("user_themes.json"), themes.to_string()).unwrap();
    std::fs::write(
        dir.path().join("preferences.json"),
        r#"{"new_graph_theme":"builtin:light"}"#,
    )
    .unwrap();
    let mut project = Project::new("Themes").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("workbook");
    let session = Session::spawn(project, None).expect("session");
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.path().join("projet.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.path().join("preferences.json"),
        )),
    )
    .expect("state");
    let key = state.default_theme_key().expect("a default");
    let ThemeKey::User(id) = key else {
        panic!("the default is the migrated user theme, not {key:?}");
    };
    let theme = state.theme_by_key(key).unwrap();
    assert_eq!(
        (theme.name.as_str(), theme.style.background.as_str()),
        ("Light", "#abcdef")
    );
    assert_eq!(
        state.theme_by_key(LIGHT).unwrap(),
        stokesforge_app_state::builtin_themes::original(0).unwrap(),
        "the Default Light is the original"
    );
    assert_eq!(state.user_themes().migrated_override(0), Some(id));
    let rewritten: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("user_themes.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(rewritten["version"], 2);
    assert!(rewritten.get("overrides").is_none());
}
