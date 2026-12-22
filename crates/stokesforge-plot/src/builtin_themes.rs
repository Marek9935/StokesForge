//! The built-in graph themes (#544, S7 of #514; reworked by #649): the
//! catalogue the library of the application offers before the user's own. It
//! lives in this crate, not in `stokesforge-app-state`, so that scripts
//! (`stokesforge-script`, #546) read the same catalogue; the application keeps
//! only the displayed names.
//!
//! The catalogue, in its fixed order (the index is `ThemeRef::Builtin`'s, and
//! the order of the Default group of the interface):
//!
//! | index | key | look |
//! |---|---|---|
//! | 0 | `light` | closed frame (top and right are plain lines: no ticks, no numbers, no title), plot area 8.5 x 6.4 cm; software theme plus Size |
//! | 1 | `dark` | the same on the dark background |
//! | 2 | `article` | Light closed in black and white, plot area 8.5 x 6.4 cm, texts at 60 %, nine curves (solid, dash, dot, colour shifted each block of three); sets every part |
//! | 3 | `presentation` | the interface calls it Slides: open frame, large texts, thick tick marks, plot area 24 x 16 cm (3:2); software theme plus Size |
//! | 4 | `presentation-dark` | Slides Dark: the dark twin of Slides |
//! | 5 | `work` | Work (#649): Slides' look in the light colours (open frame, texts at 150 %, thick tick marks, no grid), plot area 18 x 12 cm (3:2); software theme plus Size; no dark version. The theme of new graphs unless the user chose another |
//!
//! The index is the identity inside a run; the **order of the Default group**
//! is [`DISPLAY_ORDER`] (Work first, then the catalogue order), so Light and
//! Dark keep the indices `0` and `1` of the predefined colours ([`THEMES`]).
//!
//! The six built-ins of #514 (Publication, Publication Wide, Fit + Residuals,
//! Kinetics, Side by Side, Color Map) were removed by #649: a script naming
//! one gets the unknown-theme error, and a `themes.json` that mentions one
//! drops that entry and keeps the others.
//!
//! **No built-in has a grid** (decision of form 544-1). Every built-in is a
//! **complete** theme (#635): a [`PlotSpec`] built with the ordinary
//! constructors on a placeholder column, then passed through
//! [`GraphTheme::capture_with_parts`], so a built-in holds exactly what a theme
//! captured from a graph holds, and never a data reference. Light, Dark,
//! Slides and Slides Dark set [`SIZED_PARTS`]: [`ThemeParts::SOFTWARE`]
//! (Colours, Fonts, Axes, Legend: never Curves, so the curves keep their own
//! and the automatic ones follow the background's palette) plus Size (trial
//! of #649: the default look has a set size, the one of Article); Article sets
//! every part.
//!
//! The key is the stable identity (file keys `builtin:<key>`, override keys);
//! the name stored in the theme is the English one, which is also the name a
//! file keeps; the interface shows `display_name` of the application
//! (`plot-theme-<key>` of the catalog).

use crate::{
    AxisSide, GraphTheme, LengthUnit, LineStyle, PanelSpec, Panels, PlotSpec, SeriesSpec,
    SymbolShape, Theme, ThemePart, ThemeParts, THEMES,
};

/// Number of built-in themes.
pub const COUNT: usize = 6;

/// Stable keys, by catalogue index. Light and Dark keep the keys of the
/// predefined colours ([`THEMES`]), which the files of #539 already carry;
/// `presentation` is Slides, whose key stayed.
pub const KEYS: [&str; COUNT] = [
    "light",
    "dark",
    "article",
    "presentation",
    "presentation-dark",
    "work",
];

/// English names, by index: what a built-in theme stores, the name a file
/// keeps for it, and what a user theme may not be called.
pub const NAMES: [&str; COUNT] = ["Light", "Dark", "Article", "Slides", "Slides Dark", "Work"];

/// The index of Work, the theme new graphs start with unless the user chose
/// another (#649).
pub const WORK: usize = 5;

/// The built-ins in the order the Default group, the Preferences list and the
/// script listing show them: Work first, then the catalogue order.
pub const DISPLAY_ORDER: [usize; COUNT] = [WORK, 0, 1, 2, 3, 4];

/// What Light, Dark, Slides, Slides Dark and Work set: the software parts and the
/// size (never Curves).
pub const SIZED_PARTS: ThemeParts = ThemeParts::SOFTWARE.with(ThemePart::Size);

/// The index of the built-in with the stable `key`.
pub fn index_of(key: &str) -> Option<usize> {
    KEYS.iter().position(|k| *k == key)
}

/// The original of the built-in `index` (no override). `None` past the
/// catalogue.
pub fn original(index: usize) -> Option<GraphTheme> {
    let name = *NAMES.get(index)?;
    Some(match index {
        0 | 1 => software_colours(name, &THEMES[index]),
        2 => article(name),
        3 => slides(name, &THEMES[0], 24.0, 16.0),
        4 => slides(name, &THEMES[1], 24.0, 16.0),
        _ => work(name),
    })
}

/// A placeholder column: capture replaces every column of a series.
fn column() -> stokesforge_id::NodeId {
    stokesforge_id::NodeId::from_raw(1)
}

/// A length in centimetres, as **whole points**: the figure is laid out in
/// whole pixels, and a fractional frame (8.5 cm is 240.94 pt) leaves a pixel
/// of slack that Fit Layout to Page then tries to fill (trial of #649).
fn cm(value: f64) -> f64 {
    LengthUnit::Cm.to_points(value).round()
}

/// The ink of every text and scale of `panel`, and the grid off on the four
/// axes. `color` empty is the automatic ink (it follows the background).
fn ink(panel: &mut PanelSpec, color: &str) {
    panel.title_color = color.to_string();
    for side in [
        AxisSide::Bottom,
        AxisSide::Left,
        AxisSide::Right,
        AxisSide::Top,
    ] {
        let axis = panel.axis_mut(side);
        axis.grid = false;
        axis.title_color = color.to_string();
        axis.tick_color = color.to_string();
        axis.tick_mark_color = color.to_string();
    }
}

fn spec_of(panel: PanelSpec, colours: &Theme) -> PlotSpec {
    let mut spec = PlotSpec::empty("");
    spec.panels = Panels::from(vec![panel]);
    spec.apply_theme(colours);
    spec.title_visible = false;
    spec
}

/// A closed frame (#649): the top and right axes are plain continuous lines,
/// with no tick marks (major or minor), no numbers and no title.
fn closed(panel: &mut PanelSpec) {
    panel.set_frame_closed(true);
    for side in [AxisSide::Top, AxisSide::Right] {
        let axis = panel.axis_mut(side);
        axis.ticks = false;
        axis.minor_ticks = false;
    }
}

/// Light and Dark: the software's own values on one layer: the predefined
/// colours (automatic ink), the current base, a closed frame, no legend frame,
/// the plot area of a journal column (8.5 x 6.4 cm, like Article). Sets
/// [`SIZED_PARTS`].
fn software_colours(name: &str, colours: &Theme) -> GraphTheme {
    GraphTheme::capture_with_parts(name, &closed_spec(colours), SIZED_PARTS)
}

/// The graph Light and Dark are captured from, and Article starts from.
fn closed_spec(colours: &Theme) -> PlotSpec {
    let mut spec = PlotSpec::empty("").with_panels(PanelSpec::at(0, 0));
    spec.base = Some(crate::GraphBase::current());
    spec.apply_theme(colours);
    for panel in spec.panels.iter_mut() {
        panel.legend.frame = false;
        closed(panel);
    }
    spec.frame_widths = vec![cm(8.5)];
    spec.frame_heights = vec![cm(6.4)];
    spec
}

/// A line with no marker.
fn plain_line(index: usize, color: &str, style: LineStyle, width: f64) -> SeriesSpec {
    let mut series = SeriesSpec::from_palette(column(), index);
    series.line.color = color.to_string();
    series.line.style = style;
    series.line.width = width;
    series.symbol.shape = SymbolShape::None;
    series
}

/// Black, dark grey and light grey: the inks of Article.
const BLACK: &str = "#000000";
const DARK_GREY: &str = "#555555";
const LIGHT_GREY: &str = "#999999";

/// The nine curves of Article: the style cycles solid, dash, dot; the colour
/// shifts by one each block of three, so nine curves are distinct before the
/// list repeats.
const ARTICLE_CURVES: [(&str, LineStyle); 9] = [
    (BLACK, LineStyle::Solid),
    (DARK_GREY, LineStyle::Dash),
    (LIGHT_GREY, LineStyle::Dot),
    (LIGHT_GREY, LineStyle::Solid),
    (BLACK, LineStyle::Dash),
    (DARK_GREY, LineStyle::Dot),
    (DARK_GREY, LineStyle::Solid),
    (LIGHT_GREY, LineStyle::Dash),
    (BLACK, LineStyle::Dot),
];

/// Article (#649): Light closed, black ink, a plot area 8.5 x 6.4 cm (a
/// journal column), texts at 60 %, the nine curves of [`ARTICLE_CURVES`].
/// Sets every part.
fn article(name: &str) -> GraphTheme {
    let mut spec = closed_spec(&THEMES[0]);
    for panel in spec.panels.iter_mut() {
        ink(panel, BLACK);
        panel.legend.color = BLACK.to_string();
        panel.series = ARTICLE_CURVES
            .iter()
            .enumerate()
            .map(|(index, (color, style))| plain_line(index, color, *style, 1.0))
            .collect();
    }
    spec.text_scale = Some(0.6);
    spec.frame_widths = vec![cm(8.5)];
    spec.frame_heights = vec![cm(6.4)];
    GraphTheme::capture_with_parts(name, &spec, ThemeParts::ALL)
}

/// Slides, Slides Dark and Work (#649): an open frame, large texts (text scale
/// 150 %), thick tick marks, a plot area of `width` x `height` cm (3:2: 24 x 16
/// for Slides, 18 x 12 for Work), in the colours of `colours`. Sets [`SIZED_PARTS`]: the curves of the theme
/// (3 pt) are kept in the style but never applied, since Curves is not set.
fn slides(name: &str, colours: &Theme, width: f64, height: f64) -> GraphTheme {
    let mut panel = PanelSpec::at(0, 0);
    ink(&mut panel, colours.text);
    for side in [AxisSide::Bottom, AxisSide::Left] {
        let axis = panel.axis_mut(side);
        axis.tick_length = Some(8.0);
        axis.tick_width = Some(2.0);
    }
    panel.series = (0..3)
        .map(|i| {
            let mut series = SeriesSpec::from_palette(column(), i);
            series.line.width = 3.0;
            series.symbol.shape = SymbolShape::None;
            series
        })
        .collect();
    let mut spec = spec_of(panel, colours);
    spec.text_scale = Some(1.5);
    spec.frame_widths = vec![cm(width)];
    spec.frame_heights = vec![cm(height)];
    GraphTheme::capture_with_parts(name, &spec, SIZED_PARTS)
}

/// Work (#649): Slides' look in the light colours at 18 x 12 cm, with no frame
/// around the legend (a graph made by the application has none, D6 of #507:
/// Work is what new graphs start with).
fn work(name: &str) -> GraphTheme {
    let mut theme = slides(name, &THEMES[0], 18.0, 12.0);
    for panel in theme.style.panels.iter_mut() {
        panel.legend.frame = false;
    }
    theme
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LayerPlacement;

    const LIGHT: usize = 0;
    const DARK: usize = 1;
    const ARTICLE: usize = 2;
    const SLIDES: usize = 3;
    const SLIDES_DARK: usize = 4;
    const WORK_INDEX: usize = super::WORK;

    fn panel_of(index: usize) -> PanelSpec {
        original(index).expect("theme").style.panels[0].clone()
    }

    #[test]
    fn the_catalogue_is_complete_and_keys_are_unique() {
        assert_eq!(KEYS.len(), NAMES.len());
        for (index, key) in KEYS.iter().enumerate() {
            assert_eq!(index_of(key), Some(index));
            assert_eq!(original(index).expect("theme").name, NAMES[index]);
        }
        assert_eq!(KEYS[LIGHT], THEMES[0].id);
        assert_eq!(KEYS[DARK], THEMES[1].id);
        assert!(original(COUNT).is_none());
        // The six built-ins of #514 are gone (#649).
        for key in [
            "publication",
            "publication-wide",
            "fit-residuals",
            "kinetics",
            "side-by-side",
            "color-map",
        ] {
            assert_eq!(index_of(key), None, "{key}");
        }
    }

    /// #649: Light, Dark, Slides and Slides Dark set the software parts plus
    /// Size, never Curves; Article sets every part.
    #[test]
    fn the_parts_each_built_in_sets() {
        let parts = |index| original(index).expect("theme").parts;
        assert_eq!(parts(LIGHT), SIZED_PARTS);
        assert_eq!(parts(DARK), SIZED_PARTS);
        assert_eq!(parts(ARTICLE), ThemeParts::ALL);
        for index in [SLIDES, SLIDES_DARK] {
            assert!(parts(index).contains(ThemePart::Size), "{index}");
            assert!(!parts(index).contains(ThemePart::Curves), "{index}");
            assert_eq!(parts(index), SIZED_PARTS);
        }
        assert!(!ThemeParts::SOFTWARE.contains(ThemePart::Curves));
        assert!(!ThemeParts::SOFTWARE.contains(ThemePart::Size));
    }

    /// #657: a closed built-in theme has no derived unit and leaves the one of
    /// the graph it is applied to, with its numbers, major and minor ticks (the
    /// frame stays closed), while a top without a unit keeps the plain closed
    /// look. Witness: `apply_axis` copying the field unconditionally, or no
    /// `give_top_axis_its_numbers` call in `apply_theme_families`.
    #[test]
    fn applying_a_closed_theme_keeps_the_derived_top_unit() {
        use crate::{AxisDerivation, ThemeFamilies};
        for index in [LIGHT, DARK] {
            let theme = original(index).expect("theme");
            let mut graph = theme.style.clone();
            graph.panels.get_mut(0).unwrap().top.derived = Some(AxisDerivation::NmToWavenumber);
            graph.apply_theme_families(&theme, ThemeFamilies::all());
            assert_eq!(
                graph.panels[0].top.derived,
                Some(AxisDerivation::NmToWavenumber),
                "{index}"
            );
            let top = &graph.panels[0].top;
            assert!(graph.panels[0].frame_closed(), "{index}");
            assert!(top.tick_labels && top.ticks, "{index}: numbers and marks");
            assert_eq!(top.minor_ticks, graph.panels[0].bottom.minor_ticks);
            // Without a unit the closed look is the plain one.
            let mut plain = theme.style.clone();
            plain.apply_theme_families(&theme, ThemeFamilies::all());
            let top = &plain.panels[0].top;
            assert!(
                !top.tick_labels && !top.ticks && !top.minor_ticks,
                "{index}"
            );
        }
    }

    /// Light and Dark are complete themes at the predefined colours, with a
    /// closed frame whose mirrors are plain lines. Witness: no
    /// `set_frame_closed` call, or the mirrors' ticks left on, fails.
    #[test]
    fn light_and_dark_are_closed_with_plain_mirrors_at_the_predefined_colours() {
        for (index, colours) in THEMES.iter().enumerate() {
            let theme = original(index).expect("theme");
            assert_eq!(theme.style.background, colours.background);
            assert_eq!(theme.style.panels.len(), 1);
            assert!(theme.style.base.is_some());
            assert_eq!(theme.style.frame_widths, vec![cm(8.5)], "{index}");
            assert_eq!(theme.style.frame_heights, vec![cm(6.4)], "{index}");
            let panel = &theme.style.panels[0];
            assert!(!panel.legend.frame);
            assert!(panel.frame_closed(), "{index}");
            for side in [AxisSide::Top, AxisSide::Right] {
                let mirror = panel.axis(side);
                assert!(mirror.mirror, "{index} {side:?}");
                assert!(!mirror.tick_labels, "{index} {side:?} has numbers");
                assert!(!mirror.ticks, "{index} {side:?} has ticks");
                assert!(!mirror.minor_ticks, "{index} {side:?} has minor ticks");
            }
        }
    }

    /// Dark is Light in the dark colours: nothing else differs.
    #[test]
    fn dark_differs_from_light_only_in_its_colours() {
        let light = original(LIGHT).expect("light");
        let dark = original(DARK).expect("dark");
        assert_ne!(light.style.background, dark.style.background);
        let mut style = dark.style.clone();
        style.background = light.style.background.clone();
        assert_eq!(style, light.style);
    }

    #[test]
    fn no_built_in_has_a_grid_on_any_axis() {
        for (index, name) in NAMES.iter().enumerate() {
            let theme = original(index).expect("theme");
            for panel in theme.style.panels.iter() {
                for side in [
                    AxisSide::Bottom,
                    AxisSide::Left,
                    AxisSide::Right,
                    AxisSide::Top,
                ] {
                    assert!(!panel.axis(side).grid, "{name} has a grid on {side:?}");
                }
            }
        }
    }

    /// #665: Work and the other built-ins carry no reference line. Witness: one
    /// added to `work()`.
    #[test]
    fn no_built_in_has_a_reference_line() {
        for (index, name) in NAMES.iter().enumerate() {
            let theme = original(index).expect("theme");
            for panel in theme.style.panels.iter() {
                for side in [
                    AxisSide::Bottom,
                    AxisSide::Left,
                    AxisSide::Right,
                    AxisSide::Top,
                ] {
                    assert!(
                        panel.axis(side).reference_lines.is_empty(),
                        "{name} has a reference line on {side:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_built_in_holds_no_data_and_no_free_placement() {
        for (index, name) in NAMES.iter().enumerate() {
            let theme = original(index).expect("theme");
            assert_eq!(theme.style.layer_placement, LayerPlacement::Grid);
            assert_eq!(
                theme,
                GraphTheme::capture_with_parts(*name, &theme.style, theme.parts),
                "{name} is its own capture"
            );
        }
    }

    /// Slides stay open and are 24 x 16 cm (3:2); the dark twin has the same.
    /// Witness: Size dropped from the parts, or `set_frame_closed` on Slides.
    #[test]
    fn slides_are_open_3_2_and_set_the_size() {
        for index in [SLIDES, SLIDES_DARK] {
            let theme = original(index).expect("theme");
            assert!(!theme.style.panels[0].frame_closed(), "{index}");
            assert!(theme.parts.contains(ThemePart::Size));
            assert!(!theme.parts.contains(ThemePart::Curves));
            let widths = theme.style.sanitized_frame_widths().expect("stored");
            let heights = theme.style.sanitized_frame_heights().expect("stored");
            assert!((widths[0] - cm(24.0)).abs() < 1e-9, "{index}");
            assert!((heights[0] - cm(16.0)).abs() < 1e-9, "{index}");
            assert_eq!(theme.style.text_scale, Some(1.5));
            let panel = &theme.style.panels[0];
            assert_eq!(panel.title_font.size, None);
            assert_eq!(panel.legend.font.size, None);
            assert_eq!(panel.axis(AxisSide::Bottom).title_font.size, None);
        }
    }

    /// Work (#649): Slides' look in the light colours at 18 x 12 cm, open, no
    /// grid, sets the sized software parts, and it comes first in the display
    /// order. Witness: a closed frame, a 24 x 16 size, a grid or Work last in
    /// `DISPLAY_ORDER` fails.
    #[test]
    fn work_is_an_open_18_by_12_light_theme_first_in_the_default_group() {
        assert_eq!(DISPLAY_ORDER[0], WORK_INDEX);
        assert_eq!(NAMES[WORK_INDEX], "Work");
        assert_eq!(KEYS[WORK_INDEX], "work");
        let mut sorted = DISPLAY_ORDER;
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4, 5], "every built-in once");
        let theme = original(WORK_INDEX).expect("work");
        assert_eq!(theme.parts, SIZED_PARTS);
        let panel = &theme.style.panels[0];
        assert!(!panel.frame_closed());
        assert_eq!(theme.style.text_scale, Some(1.5));
        assert_eq!(theme.style.background, THEMES[0].background);
        let widths = theme.style.sanitized_frame_widths().expect("stored");
        let heights = theme.style.sanitized_frame_heights().expect("stored");
        assert!((widths[0] - cm(18.0)).abs() < 1e-9);
        assert!((heights[0] - cm(12.0)).abs() < 1e-9);
        assert_eq!(panel.axis(AxisSide::Bottom).tick_width, Some(2.0));
        for side in [
            AxisSide::Bottom,
            AxisSide::Left,
            AxisSide::Right,
            AxisSide::Top,
        ] {
            assert!(!panel.axis(side).grid);
        }
        // Slides, Slides Dark and Work are the same look in three sizes and
        // colours: nothing else differs between Slides and Work.
        let slides = original(SLIDES).expect("slides");
        let mut as_slides = theme.style.clone();
        as_slides.frame_widths = slides.style.frame_widths.clone();
        as_slides.frame_heights = slides.style.frame_heights.clone();
        for panel in as_slides.panels.iter_mut() {
            panel.legend.frame = true;
        }
        assert_eq!(
            as_slides, slides.style,
            "only the size and the legend frame"
        );
        assert!(
            !panel.legend.frame,
            "a new graph has no legend frame (#507)"
        );
    }

    /// Slides Dark is Slides with the dark colours: applying everything but
    /// the colours of one onto the other changes nothing. Witness: the twin
    /// built without the thick lines or the sizes fails.
    #[test]
    fn slides_dark_differs_from_slides_only_in_its_colours() {
        let slides = original(SLIDES).expect("slides");
        let dark = original(SLIDES_DARK).expect("slides dark");
        assert_ne!(slides.style.background, dark.style.background);
        let not_colours = SIZED_PARTS.without(ThemePart::Colours);
        let mut onto_dark = dark.style.clone();
        onto_dark.copy_theme_parts(&slides, not_colours);
        assert_eq!(onto_dark, dark.style, "Slides onto Slides Dark");
        let mut onto_slides = slides.style.clone();
        onto_slides.copy_theme_parts(&dark, not_colours);
        assert_eq!(onto_slides, slides.style, "Slides Dark onto Slides");
        assert_eq!(panel_of(SLIDES).series, panel_of(SLIDES_DARK).series);
    }

    /// Article (#649): closed, a 8.5 x 6.4 cm plot area, texts at 60 %, black
    /// ink, and the nine curves in the exact order of the form 649-2.
    /// Witness: two curves swapped fails.
    #[test]
    fn article_is_a_closed_journal_column_in_black_and_white() {
        let theme = original(ARTICLE).expect("article");
        let panel = &theme.style.panels[0];
        assert!(panel.frame_closed());
        assert!(!panel.top.ticks && !panel.right.ticks);
        assert_eq!(theme.style.text_scale, Some(0.6));
        let widths = theme.style.sanitized_frame_widths().expect("stored");
        let heights = theme.style.sanitized_frame_heights().expect("stored");
        assert!((widths[0] - cm(8.5)).abs() < 1e-9);
        assert!((heights[0] - cm(6.4)).abs() < 1e-9);
        assert_eq!(panel.title_color, "#000000");
        assert_eq!(panel.axis(AxisSide::Bottom).tick_color, "#000000");
        let curves: Vec<(&str, LineStyle)> = panel
            .series
            .iter()
            .map(|s| (s.line.color.as_str(), s.line.style))
            .collect();
        assert_eq!(
            curves,
            vec![
                ("#000000", LineStyle::Solid),
                ("#555555", LineStyle::Dash),
                ("#999999", LineStyle::Dot),
                ("#999999", LineStyle::Solid),
                ("#000000", LineStyle::Dash),
                ("#555555", LineStyle::Dot),
                ("#555555", LineStyle::Solid),
                ("#999999", LineStyle::Dash),
                ("#000000", LineStyle::Dot),
            ]
        );
        assert!(panel
            .series
            .iter()
            .all(|s| s.symbol.shape == SymbolShape::None));
    }

    /// Nine curves of Article stay nine distinct looks on a graph with nine
    /// series (the apply cycles `theme.series[j % len]`).
    #[test]
    fn nine_series_take_nine_distinct_article_looks() {
        let theme = original(ARTICLE).expect("article");
        let mut spec = PlotSpec::empty("").with_panels(PanelSpec::at(0, 0));
        spec.panels.get_mut(0).expect("panel").series = (0..9)
            .map(|i| SeriesSpec::from_palette(column(), i))
            .collect();
        spec.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Curves));
        let looks: Vec<(String, LineStyle)> = spec.panels.as_slice()[0]
            .series
            .iter()
            .map(|s| (s.line.color.clone(), s.line.style))
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
