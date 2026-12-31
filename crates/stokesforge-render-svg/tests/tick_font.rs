//! #756: the font, face and colour of the tick numbers, in the export.

use stokesforge_core::column::{Column, ColumnMeta, ColumnType, ValueBlock};
use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::{NodeId, Project};
use stokesforge_plot::{AxisSpec, PanelSpec, Panels, PlotSpec, SeriesSpec};
use stokesforge_render::TextMeasurer;
use stokesforge_render_svg::{FontChoice, SvgTextMode};

/// One layer, X and Y 0 to 8, `rule` applied to it.
fn draw(rule: impl FnOnce(&mut PanelSpec)) -> (String, (u32, u32)) {
    let mut project = Project::new("Ticks").expect("project");
    let root = project.root();
    let book = project.add_empty_workbook(root, None).expect("workbook");
    let sheet = project.add_worksheet(book, None).expect("worksheet");
    let mut add = |name: &str| -> NodeId {
        let column = Column::from_block(
            ColumnType::Numeric,
            ValueBlock::Float(vec![0.0, 4.0, 8.0]),
            ColumnMeta::default(),
        )
        .expect("column");
        project
            .add_column(sheet, None, Some(name), column)
            .expect("column")
    };
    let (x, y) = (add("X"), add("Y"));
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    rule(&mut panel);
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![panel]));
    spec.frame_widths = vec![500.0];
    spec.frame_heights = vec![300.0];
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    let size = stokesforge_render_svg::figure_size(&spec, &measurer, &choice);
    let plot = resolve_spec(project.tree(), &spec);
    let document = stokesforge_render_svg::render_to_string_with_typst(
        &plot,
        size,
        &measurer,
        &choice,
        SvgTextMode::Text,
    )
    .expect("export");
    (document, size)
}

/// The attributes of the `<text>` elements writing `content`.
fn texts<'a>(svg: &'a str, content: &str) -> Vec<&'a str> {
    let found: Vec<&str> = svg
        .split("<text")
        .filter_map(|tag| {
            let (attributes, rest) = tag.split_once('>')?;
            let written = rest.split("</text>").next()?.trim();
            (written == content).then_some(attributes)
        })
        .collect();
    assert!(!found.is_empty(), "no text {content} in {svg}");
    found
}

fn both(panel: &mut PanelSpec, rule: impl Fn(&mut AxisSpec)) {
    rule(&mut panel.bottom);
    rule(&mut panel.left);
}

/// Witness: a flag or the family left out of the tick style.
#[test]
fn bold_italic_and_family_reach_the_tick_numbers() {
    let (svg, _) = draw(|panel| {
        both(panel, |axis| {
            axis.tick_label_bold = true;
            axis.tick_label_italic = true;
            axis.tick_label_family = "Libertinus Serif".into();
        });
    });
    for tag in texts(&svg, "8") {
        assert!(tag.contains("font-weight=\"700\""), "{tag}");
        assert!(tag.contains("font-style=\"italic\""), "{tag}");
        assert!(tag.contains("Libertinus Serif"), "{tag}");
    }
}

/// The numbers take their own colour, the line keeps the axis colour, and a
/// mirror writes like the axis it repeats. Witnesses: the colour given to the
/// line, ignored, or the mirror's own read.
#[test]
fn the_numbers_have_their_own_colour_and_the_line_keeps_its_own() {
    let (svg, _) = draw(|panel| {
        panel.top.mirror = true;
        panel.top.tick_labels = true;
        panel.top.tick_label_color = "#00ff00".into();
        both(panel, |axis| {
            axis.tick_color = "#ff0000".into();
            axis.tick_label_color = "#0000ff".into();
        });
    });
    for tag in texts(&svg, "8") {
        assert!(
            tag.to_ascii_lowercase().contains("fill=\"#0000ff\""),
            "{tag}"
        );
    }
    let lines = svg.to_ascii_lowercase();
    assert!(lines.contains("stroke=\"#ff0000\""), "{lines}");
    assert!(
        !lines.contains("#00ff00"),
        "a mirror has no style of its own"
    );
}

/// A styled tick font that takes more room widens the figure by the Y band;
/// the frame keeps its size, and an unstyled axis keeps the figure. Witness:
/// the room measured with the graph font, or no room at all.
#[test]
fn a_wider_tick_font_widens_the_y_band() {
    let width = |bold: bool| {
        draw(|panel| {
            // Noto Sans digits keep their width in bold; Fira Sans ones grow.
            panel.left.tick_label_family = if bold {
                "Fira Sans".into()
            } else {
                String::new()
            };
            panel.left.tick_label_bold = bold;
            panel.left.tick_label_size = Some(40.0);
        })
        .1
         .0
    };
    let (plain, bold) = (width(false), width(true));
    assert!(bold > plain, "bold {bold}, regular {plain}");
}

/// Numbers written by the right mirror alone still get the room of their left
/// axis's font. Witness: the room gated on the source writing numbers.
#[test]
fn a_styled_font_has_room_when_only_the_mirror_writes_the_numbers() {
    let width = |styled: bool| {
        draw(|panel| {
            panel.right.mirror = true;
            panel.right.tick_labels = true;
            panel.left.tick_labels = false;
            panel.left.tick_label_size = Some(40.0);
            if styled {
                panel.left.tick_label_family = "Fira Sans".into();
                panel.left.tick_label_bold = true;
            }
        })
        .1
         .0
    };
    let (plain, bold) = (width(false), width(true));
    assert!(bold > plain, "bold {bold}, regular {plain}");
}
