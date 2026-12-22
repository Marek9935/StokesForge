//! #546: `themed_spec` (moved here from the application state) gives the spec
//! the application used to build: the pure copy of the families, with the
//! missing layers added on request.

use stokesforge_core::Project;
use stokesforge_plot::builtin_themes;
use stokesforge_plot::{PlotSpec, ThemeFamilies};
use stokesforge_render_svg::{themed_spec, FigureTexts};

fn article() -> stokesforge_plot::GraphTheme {
    builtin_themes::original(builtin_themes::index_of("article").expect("key")).expect("built-in")
}

#[test]
fn article_on_a_fresh_graph_is_the_pure_copy_of_every_family() {
    let project = Project::new("T").expect("project");
    let current = PlotSpec::empty("Graph1");
    let theme = article();
    let got = themed_spec(
        project.tree(),
        &current,
        &theme,
        ThemeFamilies::all(),
        true,
        &FigureTexts::default(),
    );
    let mut expected = current.clone();
    expected.apply_theme_families(&theme, ThemeFamilies::all());
    assert_eq!(got, expected);
    assert_ne!(got, current, "the theme changed something");
    assert_eq!(current, PlotSpec::empty("Graph1"), "the input is untouched");
}

#[test]
fn missing_layers_are_added_only_on_request() {
    let project = Project::new("T").expect("project");
    let current = PlotSpec::empty("Graph1");
    // No built-in has two layers (#649): a theme of two stacked layers.
    let mut style = PlotSpec::empty("Stacked");
    style.panels.push(stokesforge_plot::PanelSpec::at(1, 0));
    let theme = stokesforge_plot::GraphTheme::capture_with_parts(
        "Stacked",
        &style,
        stokesforge_plot::ThemeParts::ALL,
    );
    let run = |add| {
        themed_spec(
            project.tree(),
            &current,
            &theme,
            ThemeFamilies::all(),
            add,
            &FigureTexts::default(),
        )
    };
    assert_eq!(run(false).panels.len(), 1);
    let stacked = run(true);
    assert_eq!(stacked.panels.len(), 2);
    assert_eq!(stacked.panels.as_slice()[1].row, 1);
}

/// #689: the Axes family carries the digits and the notation of the tick
/// labels. Witness: a field left out of `apply_theme_families`.
#[test]
fn a_theme_copies_the_tick_label_digits_and_notation_with_the_axes() {
    let mut source = PlotSpec::empty("Source");
    source
        .panels
        .get_mut(0)
        .expect("panel")
        .left
        .tick_label_digits = 5;
    source
        .panels
        .get_mut(0)
        .expect("panel")
        .left
        .tick_label_notation = stokesforge_plot::TickNotation::Engineering;
    let theme = stokesforge_plot::GraphTheme::capture("Digits", &source);
    let mut target = PlotSpec::empty("Target");
    target.apply_theme_families(&theme, ThemeFamilies::all());
    assert_eq!(
        target.panels.first().expect("panel").left.tick_label_digits,
        5
    );
    assert_eq!(
        target
            .panels
            .first()
            .expect("panel")
            .left
            .tick_label_notation,
        stokesforge_plot::TickNotation::Engineering
    );
}
