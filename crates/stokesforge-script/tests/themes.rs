//! `pyst.apply_theme` and `pyst.themes` (#546): a graph theme applied by name
//! from a script, in the script's undoable group.
use crate::common;
use std::path::Path;

use stokesforge_commands::{HistoryLabel, MacroKind};
use stokesforge_core::{Column, NodeId, NodeKind, Project};
use stokesforge_plot::{builtin_themes, GraphTheme, PlotSpec, ThemeFamilies, ThemeFamily};
use stokesforge_script::{ThemeLibrary, ThemeLibraryEntry, ThemeSource};
use stokesforge_session::{Session, SessionHandle};

struct Bench {
    engine: common::HostEngine,
    session: SessionHandle,
    _actor: Session,
}

/// A project with `[Book1]Sheet1` (X, Y) and the given project themes.
fn bench_with(_python: &Path, project_themes: Vec<GraphTheme>) -> Bench {
    let mut project = Project::new("Themes").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    project
        .add_column(sheet, None, Some("X"), Column::from_f64(&[1., 2., 3.]))
        .unwrap();
    project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&[2., 4., 8.]))
        .unwrap();
    project.set_project_themes(project_themes).unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let engine = common::host_engine(session.clone());
    Bench {
        engine,
        session,
        _actor: actor,
    }
}

fn bench(_python: &Path) -> Bench {
    bench_with(_python, Vec::new())
}

const HANDLES: &str = "x = pyst.resolve('[Book1]Sheet1!X')\ny = pyst.resolve('[Book1]Sheet1!Y')\n";

fn run(b: &Bench, source: &str) -> String {
    let out = b.engine.run(source).unwrap();
    assert!(out.error.is_none(), "{:?}", out.error);
    out.stdout
}

/// The script must raise `kind`; returns the message. `g` is the graph of
/// [`plot_graph`] (the namespace lives on from one run to the next).
fn refused(b: &Bench, kind: &str, source: &str) -> String {
    let body = source
        .lines()
        .map(|l| format!("    {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    let script = format!(
        "try:\n{body}\n    print('NOERROR')\nexcept pyst.{kind} as e:\n    print('REFUSED|' + str(e))\n"
    );
    let output = run(b, &script);
    output
        .lines()
        .find_map(|l| l.strip_prefix("REFUSED|"))
        .unwrap_or_else(|| panic!("expected {kind}, got {output:?}"))
        .to_owned()
}

/// Undoes the last run's group, between two applications.
fn undo(b: &Bench) {
    b.session.undo().unwrap();
}

fn graph_spec(b: &Bench) -> PlotSpec {
    let snap = b.session.snapshot().unwrap();
    let id = snap.tree.resolve("[Graph1]").unwrap();
    match snap.tree.node(id).unwrap().kind() {
        NodeKind::Graph { spec, .. } => spec.clone(),
        _ => panic!("graph expected"),
    }
}

fn builtin(key: &str) -> GraphTheme {
    builtin_themes::original(builtin_themes::index_of(key).unwrap()).unwrap()
}

/// The spec `themed_spec` gives `before` with `key`: what the application
/// would apply.
fn expected(
    b: &Bench,
    before: &PlotSpec,
    theme: &GraphTheme,
    families: impl Into<Option<ThemeFamilies>>,
    add: bool,
) -> PlotSpec {
    let snap = b.session.snapshot().unwrap();
    let texts = stokesforge_render_svg::FigureTexts::default();
    // No families: the theme's own parts (#635), like the Apply Theme window.
    let mut spec = match families.into() {
        Some(families) => {
            stokesforge_render_svg::themed_spec(&snap.tree, before, theme, families, add, &texts)
        }
        None => stokesforge_render_svg::themed_spec_parts(
            &snap.tree,
            before,
            theme,
            theme.parts,
            add,
            &texts,
        ),
    };
    // A graph edited by a script has its base kept in step (#634), and what
    // is still automatic is frozen as drawn (#529): the ranges, and the legend
    // place a theme released (trial of #649). The script's own door.
    stokesforge_render_svg::freeze_base(&mut spec);
    let _ = stokesforge_render_svg::freeze_auto_ranges(
        &snap.tree,
        &mut spec,
        stokesforge_render_svg::AutoMargins::default(),
        &stokesforge_render_svg::SvgTextMeasurer::default(),
        &stokesforge_render_svg::FontChoice::default(),
    );
    spec
}

/// What a call without `families=` applies: the theme's parts.
fn default_families() -> Option<ThemeFamilies> {
    None
}

/// A library like the application's: every built-in under its key, English
/// name and `french` names, then `users` (named by their own name).
fn library(french: &[(&str, &str)], users: Vec<GraphTheme>) -> ThemeLibrary {
    let mut entries = Vec::new();
    for (index, key) in builtin_themes::KEYS.iter().enumerate() {
        let theme = builtin_themes::original(index).unwrap();
        let mut names = vec![(*key).to_owned(), theme.name.clone()];
        names.extend(
            french
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, name)| (*name).to_owned()),
        );
        entries.push(ThemeLibraryEntry::new(
            ThemeSource::Builtin,
            format!("builtin:{key}"),
            theme.name.clone(),
            names,
            theme,
            false,
        ));
    }
    for (id, theme) in users.into_iter().enumerate() {
        entries.push(ThemeLibraryEntry::new(
            ThemeSource::User,
            format!("user:{}", id + 1),
            theme.name.clone(),
            vec![theme.name.clone()],
            theme,
            false,
        ));
    }
    ThemeLibrary::new(entries)
}

/// A user or project theme named `name`: the style of a graph with a thicker
/// curve, so that it differs from every built-in.
fn named(name: &str, width: f64) -> GraphTheme {
    let mut spec = PlotSpec::empty("Graph1");
    spec.panels.get_mut(0).unwrap().series.push({
        let mut series =
            stokesforge_plot::SeriesSpec::new_xy(NodeId::from_raw(1), NodeId::from_raw(2));
        series.line.width = width;
        series
    });
    GraphTheme::capture_with_parts(name, &spec, stokesforge_plot::ThemeParts::ALL)
}

fn plot_graph(b: &Bench) -> PlotSpec {
    run(b, &format!("{HANDLES}g = pyst.plot(y, x, name='Graph1')"));
    graph_spec(b)
}

// --- Resolution by name --------------------------------------------------------------

#[test]
fn a_built_in_is_applied_by_its_key() {
    let python = python_or_skip!();
    let b = bench(&python);
    let before = plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'presentation-dark')");
    let want = expected(
        &b,
        &before,
        &builtin("presentation-dark"),
        default_families(),
        false,
    );
    assert_eq!(graph_spec(&b), want);
    assert_ne!(want, before, "the theme changed something");
}

/// #635 (P1): without `families=` a theme applies the parts it sets. Dark sets
/// no Curves: the automatic curve follows the dark palette, the curve the
/// script coloured stays. Witness: the fixed default families recolour nothing
/// (the background alone changes).
#[test]
fn without_families_a_theme_applies_its_parts_and_leaves_picked_curves() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(
        &b,
        &format!(
            "{HANDLES}g = pyst.plot([y, y], x, name='Graph1')\npyst.set_graph(g, title='Mine')"
        ),
    );
    // The second curve was coloured by hand.
    let mut spec = graph_spec(&b);
    {
        let series = &mut spec.panels.get_mut(0).unwrap().series;
        series[1].line.color = "#123456".into();
        series[1].symbol.color = "#123456".into();
        series[1].color_source = stokesforge_plot::CurveColorSource::Picked;
    }
    let snap = b.session.snapshot().unwrap();
    let graph = snap.tree.resolve("[Graph1]").unwrap();
    b.session
        .execute(stokesforge_commands::Command::SetPlotSpec { graph, spec })
        .unwrap();
    run(&b, "pyst.apply_theme(g, 'dark')");
    let after = graph_spec(&b);
    assert_eq!(after.background, "#1e1e1e");
    assert_eq!(after.title, "Mine", "a theme never sets texts");
    let series = &after.panels[0].series;
    assert_eq!(series[0].line.color, stokesforge_plot::DARK_PALETTE[0]);
    assert_eq!(series[1].line.color, "#123456");
    // Named families are copied as asked, nothing more: no recolouring.
    undo(&b);
    run(&b, "pyst.apply_theme(g, 'dark', families=['background'])");
    let series = &graph_spec(&b).panels[0].series;
    assert_eq!(series[0].line.color, stokesforge_plot::DEFAULT_PALETTE[0]);
}

#[test]
fn a_built_in_is_found_by_its_name_whatever_the_case_and_spaces() {
    let python = python_or_skip!();
    let b = bench(&python);
    b.engine.set_theme_library(Some(library(
        &[("presentation-dark", "Diapositives sombres")],
        vec![],
    )));
    let before = plot_graph(&b);
    let want = expected(
        &b,
        &before,
        &builtin("presentation-dark"),
        default_families(),
        false,
    );
    run(&b, "pyst.apply_theme(g, 'presentation-dark')");
    for name in [
        "Slides Dark",
        " slides DARK ",
        "Slides   Dark",
        "Diapositives sombres",
    ] {
        undo(&b);
        run(&b, &format!("pyst.apply_theme(g, {name:?})"));
        assert_eq!(graph_spec(&b), want, "{name}");
    }
}

#[test]
fn a_name_in_another_language_is_found_only_when_the_host_injected_it() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    let message = refused(
        &b,
        "UnknownThemeError",
        "pyst.apply_theme(g, 'Diapositives sombres')",
    );
    assert!(message.contains("Diapositives sombres"), "{message}");
}

#[test]
fn a_project_theme_is_found_without_any_injection() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![named("Fig A", 5.0)]);
    let before = plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'fig a')");
    let want = expected(&b, &before, &named("Fig A", 5.0), default_families(), false);
    assert_eq!(graph_spec(&b), want);
    assert_ne!(want, before);
}

#[test]
fn an_injected_user_theme_is_applied_and_unknown_headless_with_a_clear_message() {
    let python = python_or_skip!();
    let b = bench(&python);
    let before = plot_graph(&b);
    let poster = named("Poster", 6.0);
    // Headless: a user theme does not exist, and the message says why.
    let message = refused(&b, "UnknownThemeError", "pyst.apply_theme(g, 'Poster')");
    assert!(message.contains("application"), "{message}");
    b.engine
        .set_theme_library(Some(library(&[], vec![poster.clone()])));
    run(&b, "pyst.apply_theme(g, ' poster ')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &poster, default_families(), false)
    );
}

#[test]
fn a_missing_name_raises_and_changes_neither_graph_nor_history() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    let before = b.session.snapshot().unwrap();
    let message = refused(
        &b,
        "UnknownThemeError",
        "pyst.apply_theme(g, 'No such theme')",
    );
    assert!(message.contains("No such theme"), "{message}");
    let after = b.session.snapshot().unwrap();
    assert_eq!(*after.tree, *before.tree);
    assert_eq!(after.history, before.history);
    // A kind of InvalidValueError, as documented.
    let kind = run(
        &b,
        "print(issubclass(pyst.UnknownThemeError, pyst.InvalidValueError))",
    );
    assert_eq!(kind.trim(), "True");
}

#[test]
fn a_prefix_restricts_the_source() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![named("Article", 5.0)]);
    b.engine
        .set_theme_library(Some(library(&[], vec![named("Poster", 6.0)])));
    let before = plot_graph(&b);
    // `builtin:` skips the project theme that shares the name of a built-in.
    run(&b, "pyst.apply_theme(g, 'builtin:Article')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &builtin("article"), default_families(), false)
    );
    undo(&b);
    run(&b, "pyst.apply_theme(g, 'project:article')");
    assert_eq!(
        graph_spec(&b),
        expected(
            &b,
            &before,
            &named("Article", 5.0),
            default_families(),
            false
        )
    );
    undo(&b);
    run(&b, "pyst.apply_theme(g, 'user:Poster')");
    assert_eq!(
        graph_spec(&b),
        expected(
            &b,
            &before,
            &named("Poster", 6.0),
            default_families(),
            false
        )
    );
    // The wrong source does not find it.
    refused(
        &b,
        "UnknownThemeError",
        "pyst.apply_theme(g, 'project:Poster')",
    );
    // The key `themes()` returns is accepted.
    undo(&b);
    run(&b, "pyst.apply_theme(g, 'builtin:presentation')");
    assert_eq!(
        graph_spec(&b),
        expected(
            &b,
            &before,
            &builtin("presentation"),
            default_families(),
            false
        )
    );
}

// --- Families and layers -------------------------------------------------------------

#[test]
fn the_default_families_keep_the_titles_and_the_axis_ranges() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    run(
        &b,
        "pyst.set_graph(g, title='Mine', x_title='Time', x_from=0.5, x_to=3.5)",
    );
    let before = graph_spec(&b);
    run(&b, "pyst.apply_theme(g, 'article')");
    let after = graph_spec(&b);
    assert_eq!(after.title, "Mine");
    assert_eq!(after.panels[0].bottom.label, "Time");
    assert_eq!(after.panels[0].bottom.range_min, Some(0.5));
    assert_eq!(after.panels[0].bottom.range_max, Some(3.5));
    assert_ne!(after, before, "and the theme did apply");
}

#[test]
fn naming_the_families_applies_only_those() {
    let python = python_or_skip!();
    let b = bench(&python);
    let before = plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'article', families=['curves'])");
    let want = expected(
        &b,
        &before,
        &builtin("article"),
        ThemeFamilies::only(ThemeFamily::Curves),
        false,
    );
    let got = graph_spec(&b);
    assert_eq!(got, want);
    assert_ne!(got, before);
    // Only the curves changed: the page and the axes are as they were.
    assert_eq!(got.panels[0].bottom, before.panels[0].bottom);
    assert_eq!(got.frame_widths, before.frame_widths);
    // Another way to write the same family: the underscore and a name.
    undo(&b);
    run(
        &b,
        "pyst.apply_theme(g, 'article', families=['Size and page', 'axes'])",
    );
    let got = graph_spec(&b);
    assert_eq!(got.panels[0].series, before.panels[0].series);
    undo(&b);
    run(
        &b,
        "pyst.apply_theme(g, 'article', families=('title_fonts',))",
    );
}

#[test]
fn bad_families_are_refused_and_nothing_is_written() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    let before = b.session.snapshot().unwrap();
    let message = refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families=[])",
    );
    assert!(message.contains("empty"), "{message}");
    let message = refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families=['colors'])",
    );
    assert!(
        message.contains("colors") && message.contains("title-fonts"),
        "{message}"
    );
    refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families='curves')",
    );
    refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families=[3])",
    );
    let after = b.session.snapshot().unwrap();
    assert_eq!(*after.tree, *before.tree);
    assert_eq!(after.history, before.history);
}

/// A project theme of two stacked layers: no built-in has more than one.
fn stacked(name: &str) -> GraphTheme {
    let mut spec = PlotSpec::empty("Graph1");
    spec.panels.push(stokesforge_plot::PanelSpec::at(1, 0));
    GraphTheme::capture_with_parts(name, &spec, stokesforge_plot::ThemeParts::ALL)
}

#[test]
fn missing_layers_are_added_only_on_request() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![stacked("Stacked")]);
    plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'Stacked')");
    assert_eq!(graph_spec(&b).panels.len(), 1);
    run(
        &b,
        "pyst.apply_theme(g, 'Stacked', add_missing_layers=True)",
    );
    assert_eq!(graph_spec(&b).panels.len(), 2);
}

/// #649: the six older built-ins are gone; a script naming one gets the
/// unknown-theme error, and the new ones are found by key and by name.
#[test]
fn a_removed_built_in_is_an_unknown_theme_and_the_new_ones_are_found() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    for name in [
        "publication",
        "Publication Wide",
        "fit-residuals",
        "kinetics",
        "Side by Side",
        "color-map",
    ] {
        let message = refused(
            &b,
            "UnknownThemeError",
            &format!("pyst.apply_theme(g, {name:?})"),
        );
        assert!(message.contains(name), "{message}");
    }
    let before = graph_spec(&b);
    for name in ["article", "Slides", "slides dark", "presentation-dark"] {
        undo_if_changed(&b, &before);
        run(&b, &format!("pyst.apply_theme(g, {name:?})"));
        assert_ne!(graph_spec(&b), before, "{name}");
    }
}

/// Puts the graph back to `before` when a previous application changed it.
fn undo_if_changed(b: &Bench, before: &PlotSpec) {
    if graph_spec(b) != *before {
        undo(b);
    }
}

// --- History -------------------------------------------------------------------------

#[test]
fn plot_then_apply_is_one_history_entry_and_one_undo_removes_all() {
    let python = python_or_skip!();
    let b = bench(&python);
    let start = b.session.snapshot().unwrap();
    run(
        &b,
        &format!("{HANDLES}g = pyst.plot(y, x, name='Graph1')\npyst.apply_theme(g, 'article')"),
    );
    let after = b.session.snapshot().unwrap();
    assert_eq!(
        after.history.undo_label,
        Some(HistoryLabel::Macro(MacroKind::Script))
    );
    b.session.undo().unwrap();
    let undone = b.session.snapshot().unwrap();
    assert_eq!(*undone.tree, *start.tree, "plot and theme gone together");
    assert!(!undone.history.can_undo);
}

#[test]
fn the_same_theme_twice_writes_nothing_the_second_time() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'article')");
    let first = b.session.snapshot().unwrap();
    // A run whose first write is the theme opens the script's group itself.
    assert_eq!(
        first.history.undo_label,
        Some(HistoryLabel::Macro(MacroKind::Script))
    );
    run(&b, "pyst.apply_theme(g, 'article')");
    let second = b.session.snapshot().unwrap();
    assert_eq!(second.revision, first.revision);
    assert_eq!(second.history, first.history);
}

// --- Refusals ------------------------------------------------------------------------

#[test]
fn a_stale_handle_a_non_graph_and_hostile_names_are_refused() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    let before = b.session.snapshot().unwrap();
    let message = refused(&b, "InvalidValueError", "pyst.apply_theme(x, 'article')");
    assert!(message.contains("graph"), "{message}");
    refused(&b, "InvalidValueError", "pyst.apply_theme(g, 'a' * 10000)");
    refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'pub\\x00lication')",
    );
    refused(&b, "UnknownThemeError", "pyst.apply_theme(g, '')");
    refused(&b, "UnknownThemeError", "pyst.apply_theme(g, 'builtin:')");
    refused(
        &b,
        "BrokenReferenceError",
        "pyst.remove(g)\npyst.apply_theme(g, 'article')",
    );
    let _ = before;
}

// --- The list ------------------------------------------------------------------------

#[test]
fn themes_lists_built_ins_then_user_then_project_with_their_keys() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![named("Fig A", 5.0)]);
    let headless = run(
        &b,
        "print([(t['key'], t['source'], t['modified']) for t in pyst.themes()])\nprint(sorted(pyst.themes()[0].keys()))",
    );
    let lines: Vec<&str> = headless.lines().collect();
    // The built-ins come in the order of the Default group, Work first (#649).
    let mut keys: Vec<String> = builtin_themes::DISPLAY_ORDER
        .iter()
        .map(|index| builtin_themes::KEYS[*index])
        .map(|k| format!("('builtin:{k}', 'builtin', False)"))
        .collect();
    keys.push("('project:fig a', 'project', False)".to_owned());
    assert_eq!(
        lines[0],
        format!("[{}]", keys.join(", ")),
        "headless: no user theme"
    );
    assert_eq!(lines[1], "['key', 'modified', 'name', 'source']");
    // With the application's library: the user's theme sits between.
    b.engine
        .set_theme_library(Some(library(&[], vec![named("Poster", 6.0)])));
    let injected = run(
        &b,
        "print([t['source'] for t in pyst.themes()])\nprint([t['name'] for t in pyst.themes()][-2:])",
    );
    let lines: Vec<&str> = injected.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "[{}'user', 'project']",
            "'builtin', ".repeat(builtin_themes::COUNT)
        )
    );
    assert_eq!(lines[1], "['Poster', 'Fig A']");
}

// --- Same-name conflicts (#546 T7): fixed order and a warning ----------------------
// Project, then user, then built-in; the script is never stopped.

fn stderr_of(b: &Bench, source: &str) -> String {
    let out = b.engine.run(source).unwrap();
    assert!(out.error.is_none(), "{:?}", out.error);
    out.stderr
}

#[test]
fn conflict_policy_the_project_theme_wins_over_the_user_one_with_one_warning() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![named("Fig A", 5.0)]);
    b.engine
        .set_theme_library(Some(library(&[], vec![named("Fig A", 6.0)])));
    let before = plot_graph(&b);
    let stderr = stderr_of(&b, "pyst.apply_theme(g, 'fig a')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &named("Fig A", 5.0), default_families(), false)
    );
    assert_eq!(stderr.matches("ignored").count(), 1, "{stderr}");
    assert!(
        stderr.contains("Theme 'fig a': project:Fig A applied, user:Fig A ignored"),
        "{stderr}"
    );
    // It shows again from the same line of a loop.
    let again = stderr_of(&b, "for _ in range(2):\n    pyst.apply_theme(g, 'Fig A')");
    assert_eq!(again.matches("ignored").count(), 2, "{again}");
}

#[test]
fn conflict_policy_a_user_theme_wins_over_a_built_in_in_any_language() {
    let python = python_or_skip!();
    let b = bench(&python);
    b.engine.set_theme_library(Some(library(
        &[("light", "Clair")],
        vec![named("Clair", 6.0)],
    )));
    let before = plot_graph(&b);
    let stderr = stderr_of(&b, "pyst.apply_theme(g, 'Clair')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &named("Clair", 6.0), default_families(), false)
    );
    assert!(
        stderr.contains("user:Clair applied, builtin:light ignored"),
        "{stderr}"
    );
}

#[test]
fn conflict_policy_a_prefix_settles_it_without_a_warning() {
    let python = python_or_skip!();
    let b = bench_with(&python, vec![named("Fig A", 5.0)]);
    b.engine
        .set_theme_library(Some(library(&[], vec![named("Fig A", 6.0)])));
    let before = plot_graph(&b);
    let stderr = stderr_of(&b, "pyst.apply_theme(g, 'user:Fig A')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &named("Fig A", 6.0), default_families(), false)
    );
    assert!(stderr.is_empty(), "{stderr}");
    let stderr = stderr_of(&b, "pyst.apply_theme(g, 'project:fig a')");
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn conflict_policy_two_themes_of_one_source_take_the_first_and_warn() {
    let python = python_or_skip!();
    let b = bench(&python);
    b.engine.set_theme_library(Some(library(
        &[],
        vec![named("Twin", 5.0), named("twin", 6.0)],
    )));
    let before = plot_graph(&b);
    let stderr = stderr_of(&b, "pyst.apply_theme(g, 'user:Twin')");
    assert_eq!(
        graph_spec(&b),
        expected(&b, &before, &named("Twin", 5.0), default_families(), false)
    );
    assert!(stderr.contains("ignored"), "{stderr}");
}

// --- Family names in every language (#551) -------------------------------------------

/// A library that also names two families in French, like the application's.
fn french_family_library() -> ThemeLibrary {
    library(&[], Vec::new()).with_family_names(
        vec![
            (ThemeFamily::Curves, "Courbes".to_owned()),
            (ThemeFamily::SizeAndPage, "Taille".to_owned()),
            (ThemeFamily::TitleFonts, "Polices des titres".to_owned()),
            (ThemeFamily::Legend, "Légende".to_owned()),
        ],
        vec!["Style".to_owned()],
    )
}

#[test]
fn an_injected_family_name_is_found_and_normalised() {
    let python = python_or_skip!();
    for (families, only) in [
        ("['courbes']", ThemeFamily::Curves),
        ("['  POLICES  des titres ']", ThemeFamily::TitleFonts),
        ("['Taille']", ThemeFamily::SizeAndPage),
    ] {
        let b = bench(&python);
        b.engine.set_theme_library(Some(french_family_library()));
        let before = plot_graph(&b);
        run(
            &b,
            &format!("pyst.apply_theme(g, 'article', families={families})"),
        );
        let want = expected(
            &b,
            &before,
            &builtin("article"),
            ThemeFamilies::only(only),
            false,
        );
        assert_eq!(graph_spec(&b), want, "{families}");
    }
}

#[test]
fn an_injected_library_still_accepts_keys_and_english_names() {
    let python = python_or_skip!();
    let b = bench(&python);
    b.engine.set_theme_library(Some(french_family_library()));
    let before = plot_graph(&b);
    for families in ["['size_and_page']", "['Size and page']", "['Size']"] {
        run(
            &b,
            &format!("pyst.apply_theme(g, 'article', families={families})"),
        );
        let want = expected(
            &b,
            &before,
            &builtin("article"),
            ThemeFamilies::only(ThemeFamily::SizeAndPage),
            false,
        );
        assert_eq!(graph_spec(&b), want, "{families}");
        undo(&b);
    }
    run(&b, "pyst.apply_theme(g, 'article', families=['axes'])");
}

#[test]
fn accents_are_not_folded() {
    let python = python_or_skip!();
    let b = bench(&python);
    b.engine.set_theme_library(Some(french_family_library()));
    plot_graph(&b);
    let message = refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families=['Legende'])",
    );
    assert!(message.contains("Legende"), "{message}");
    run(&b, "pyst.apply_theme(g, 'article', families=['légende'])");
}

#[test]
fn headless_french_names_are_refused_and_the_error_lists_style() {
    let python = python_or_skip!();
    let b = bench(&python);
    plot_graph(&b);
    let message = refused(
        &b,
        "InvalidValueError",
        "pyst.apply_theme(g, 'article', families=['Courbes'])",
    );
    assert!(
        message.contains("Courbes") && message.contains("title-fonts") && message.contains("style"),
        "{message}"
    );
}

#[test]
fn headless_english_labels_and_style_work() {
    let python = python_or_skip!();
    let size = ThemeFamilies::only(ThemeFamily::SizeAndPage);
    let style_parts = stokesforge_plot::STYLE_PARTS
        .iter()
        .fold(ThemeFamilies::none(), |set, part| set.with(*part));
    for (families, want_set) in [
        ("['Size']", size),
        ("['style']", style_parts),
        (
            "['Style', 'size']",
            style_parts.with(ThemeFamily::SizeAndPage),
        ),
        (
            "['Title fonts']",
            ThemeFamilies::only(ThemeFamily::TitleFonts),
        ),
        ("['style', 'Curves']", style_parts),
    ] {
        let b = bench(&python);
        let before = plot_graph(&b);
        run(
            &b,
            &format!("pyst.apply_theme(g, 'article', families={families})"),
        );
        let want = expected(&b, &before, &builtin("article"), want_set, false);
        assert_eq!(graph_spec(&b), want, "{families}");
    }
}

#[test]
fn an_injected_style_name_means_the_six_parts() {
    let python = python_or_skip!();
    let b = bench(&python);
    let library = library(&[], Vec::new()).with_family_names(Vec::new(), vec!["Stil".to_owned()]);
    b.engine.set_theme_library(Some(library));
    let before = plot_graph(&b);
    run(&b, "pyst.apply_theme(g, 'article', families=['stil'])");
    let parts = stokesforge_plot::STYLE_PARTS
        .iter()
        .fold(ThemeFamilies::none(), |set, part| set.with(*part));
    let want = expected(&b, &before, &builtin("article"), parts, false);
    assert_eq!(graph_spec(&b), want);
}
