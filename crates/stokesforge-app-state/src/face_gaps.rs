//! The faces a graph asks for and its fonts lack (#584).
//!
//! A title written `#strong[#emph[x]]`, or a bold italic legend, in a family
//! without a Bold Italic face is drawn in italic only. A click on Bold or Italic says so at the click;
//! this module is what says it after a gesture that changes a **font** under
//! text that already carries the tags (the Font list of the format bar, the
//! font of the whole graph, a theme). Pure: a [`PlotSpec`] in, a list out.

use stokesforge_plot::{AxisSide, PlotSpec};
use stokesforge_render::formula::{face_gap, local_text_overrides};

use crate::text_format::styles_in;
use crate::tr;

/// One text of a graph that asks for a face its family does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceGapNote {
    /// The family the text is drawn in.
    pub family: String,
    /// The face asked for is bold.
    pub bold: bool,
    /// The face asked for is italic.
    pub italic: bool,
    /// The face drawn instead is bold.
    pub shown_bold: bool,
    /// The face drawn instead is italic.
    pub shown_italic: bool,
}

impl FaceGapNote {
    /// The orange status line (`status-font-face-missing`).
    pub fn message(&self) -> String {
        let face = match (self.bold, self.italic) {
            (true, true) => "bold-italic",
            (true, false) => "bold",
            _ => "italic",
        };
        let shown = match (self.shown_bold, self.shown_italic) {
            (_, true) => "italic",
            (true, false) => "bold",
            (false, false) => "regular",
        };
        tr!(
            "status-font-face-missing",
            family = self.family.as_str(),
            face = face,
            shown = shown
        )
    }
}

/// The note for `family` asked `bold` / `italic`, if the family lacks it.
pub fn note_for(family: &str, bold: bool, italic: bool) -> Option<FaceGapNote> {
    face_gap(family, bold, italic).map(|gap| FaceGapNote {
        family: family.to_owned(),
        bold,
        italic,
        shown_bold: gap.shown_bold,
        shown_italic: gap.shown_italic,
    })
}

/// Every (family, face) of `spec` whose face is missing, without duplicates,
/// in the order of the texts: titles, axis titles, legend entries, free texts,
/// tick numbers, colour bars. A text with a hand-typed `#text(font: …)` is skipped (its
/// family is not the one of the area); a text with no `#strong` / `#emph` asks
/// for nothing, unless its legend or colour bar is bold or italic as a whole.
pub fn face_gaps(spec: &PlotSpec) -> Vec<FaceGapNote> {
    let graph = spec.graph_text();
    let mut notes: Vec<FaceGapNote> = Vec::new();
    let mut ask = |family: Option<&str>, bold: bool, italic: bool| {
        let family = family.unwrap_or(stokesforge_render::FontSet::default().sans_family_name());
        if let Some(note) = note_for(family, bold, italic) {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    };
    // `whole`: bold and italic of the area, added to those of the markup.
    let mut check = |text: &str, family: Option<&str>, whole: (bool, bool)| {
        if local_text_overrides(text).font {
            return;
        }
        let length = text.chars().count();
        for (bold, italic) in styles_in(text, 0..length) {
            ask(family, bold || whole.0, italic || whole.1);
        }
    };
    const REGULAR: (bool, bool) = (false, false);
    check(&spec.title, spec.title_font.resolved_family(graph), REGULAR);
    for (index, panel) in spec.panels.iter().enumerate() {
        check(
            &panel.title,
            panel.title_font.resolved_family(graph),
            REGULAR,
        );
        for side in [
            AxisSide::Bottom,
            AxisSide::Left,
            AxisSide::Right,
            AxisSide::Top,
        ] {
            let axis = panel.axis(side);
            check(
                &axis.display_label(),
                axis.title_font.resolved_family(graph),
                REGULAR,
            );
        }
        // The names are drawn by the legend that lists the layer (#775).
        let holder = &spec.panels[spec.legend_of(index)].legend;
        let legend = &holder.font;
        let legend_family = legend.resolved_family(graph);
        // A hidden legend draws nothing: its flags ask for nothing.
        let shown = holder.visible;
        let legend_style = (shown && legend.is_bold(), shown && legend.is_italic());
        for series in &panel.series {
            check(&series.name, legend_family, legend_style);
        }
        for annotation in panel
            .annotations
            .iter()
            .filter(|annotation| annotation.visible)
        {
            check(&annotation.text, annotation.resolved_family(graph), REGULAR);
        }
    }
    // Tick numbers carry no markup: their axis's flags ask (#756).
    for panel in spec.panels.iter() {
        for side in [
            AxisSide::Bottom,
            AxisSide::Left,
            AxisSide::Right,
            AxisSide::Top,
        ] {
            if panel.writes_tick_numbers(side) {
                let font = panel.axis(panel.tick_label_source(side)).tick_font();
                ask(
                    font.resolved_family(graph),
                    font.is_bold(),
                    font.is_italic(),
                );
            }
        }
    }
    // The flags of a whole legend or colour bar, drawn even where no name is
    // typed. Asked after the markup: `check` holds `ask` until here.
    for (index, panel) in spec.panels.iter().enumerate() {
        let legend = &panel.legend.font;
        // Only a plot's legend lists anything (#775).
        let lists = spec
            .listed_layers(index)
            .into_iter()
            .any(|layer| !spec.panels[layer].series.is_empty());
        if panel.legend.visible && lists {
            ask(
                legend.resolved_family(graph),
                legend.is_bold(),
                legend.is_italic(),
            );
        }
        if let Some(bar) = panel.color_bar.as_ref().filter(|bar| bar.visible) {
            let shown = bar.shown_font(legend);
            ask(
                shown.resolved_family(graph),
                shown.is_bold(),
                shown.is_italic(),
            );
        }
    }
    notes
}

/// The first gap of `after` that `before` did not have: what a font gesture
/// newly caused (S-R18: one gesture, one line).
pub fn first_new_gap(before: &[FaceGapNote], after: &[FaceGapNote]) -> Option<FaceGapNote> {
    after.iter().find(|note| !before.contains(note)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::NodeId;

    fn spec_with_title(title: &str, family: &str) -> PlotSpec {
        let mut spec = PlotSpec::empty(title);
        spec.title_font.family = family.into();
        spec
    }

    /// A bold italic title in a family without that face is one gap, in a
    /// family with it none. Witness: ignoring the styles (always empty) or
    /// asking only `styles_at` fails the first case.
    #[test]
    fn a_bold_italic_title_gaps_only_in_a_family_without_the_face() {
        let title = "#strong[#emph[x]]";
        let gaps = face_gaps(&spec_with_title(title, "Libertinus Sans"));
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert_eq!(gaps[0].family, "Libertinus Sans");
        assert!(gaps[0].bold && gaps[0].italic);
        assert!(face_gaps(&spec_with_title(title, "Fira Sans")).is_empty());
        assert!(face_gaps(&spec_with_title("plain", "Libertinus Sans")).is_empty());
    }

    /// A hand-typed `#text(font: …)` has a family the area does not decide:
    /// nothing is said. Witness: removing the skip reports Libertinus Sans.
    #[test]
    fn a_hand_typed_font_is_skipped() {
        let title = "#text(font: \"Fira Sans\")[#strong[#emph[x]]]";
        assert!(face_gaps(&spec_with_title(title, "Libertinus Sans")).is_empty());
    }

    /// The font of the whole graph reaches a title that sets none, and a
    /// gap present before is not new after.
    #[test]
    fn the_graph_font_reaches_the_texts_and_a_known_gap_is_not_new() {
        let mut spec = PlotSpec::empty("#strong[#emph[x]]");
        let before = face_gaps(&spec);
        spec.text_font = "Libertinus Sans".into();
        let after = face_gaps(&spec);
        assert_eq!(
            first_new_gap(&before, &after).map(|n| n.family),
            Some("Libertinus Sans".into())
        );
        assert_eq!(first_new_gap(&after, &after), None);
    }

    /// #756: a bold italic legend, or a colour bar that follows it, asks for
    /// the face with no markup at all; a bar with its italic switched off asks
    /// for bold only. Witness: the flags ignored (no gap).
    #[test]
    fn the_flags_of_a_legend_and_a_colour_bar_ask_for_the_face() {
        let mut spec = PlotSpec::empty("plain");
        spec.text_font = "Libertinus Sans".into();
        let panel = spec.panels.get_mut(0).unwrap();
        panel
            .series
            .push(stokesforge_plot::SeriesSpec::new(NodeId::from_raw(1)));
        panel.legend.font.bold = Some(true);
        panel.legend.font.italic = Some(true);
        let gaps = face_gaps(&spec);
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert!(gaps[0].bold && gaps[0].italic);

        // The bar alone (legend hidden) still follows the legend's flags.
        let panel = spec.panels.get_mut(0).unwrap();
        panel.legend.visible = false;
        assert!(face_gaps(&spec).is_empty());
        let panel = spec.panels.get_mut(0).unwrap();
        panel.color_bar = Some(stokesforge_plot::ColorBarSpec::default());
        assert_eq!(face_gaps(&spec).len(), 1);
        let panel = spec.panels.get_mut(0).unwrap();
        if let Some(bar) = panel.color_bar.as_mut() {
            bar.font.italic = Some(false);
        }
        assert!(face_gaps(&spec).is_empty(), "Libertinus Sans has a Bold");
    }

    /// #756: bold italic tick numbers ask for the face, written by their axis
    /// or by its mirror alone; unwritten ones ask for nothing. Witnesses: the
    /// numbers not scanned; only the source axis read.
    #[test]
    fn bold_italic_tick_numbers_ask_for_the_face() {
        let mut spec = PlotSpec::empty("plain");
        spec.text_font = "Libertinus Sans".into();
        let panel = spec.panels.get_mut(0).unwrap();
        panel.bottom.tick_label_bold = true;
        panel.bottom.tick_label_italic = true;
        let gaps = face_gaps(&spec);
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert!(gaps[0].bold && gaps[0].italic);

        let panel = spec.panels.get_mut(0).unwrap();
        panel.bottom.tick_labels = false;
        assert!(face_gaps(&spec).is_empty());
        let panel = spec.panels.get_mut(0).unwrap();
        panel.top.mirror = true;
        panel.top.tick_labels = true;
        assert_eq!(face_gaps(&spec).len(), 1);
    }

    /// #587: the missing-face message reads the markup like the buttons do,
    /// so a hand-typed bold italic (`*_x_*`, `#text(weight: …, style: …)`)
    /// asks for the bold italic face as `#strong[#emph[x]]` does, and a math
    /// `_` or an escaped `\*` asks for nothing.
    #[test]
    fn hand_typed_bold_italic_asks_for_the_face_like_the_tags() {
        for title in [
            "*_x_*",
            "_*x*_",
            "#strong[_x_]",
            "#text(weight: \"bold\", style: \"italic\")[x]",
            "#text(weight: 700)[#emph[x]]",
        ] {
            let gaps = face_gaps(&spec_with_title(title, "Libertinus Sans"));
            assert_eq!(gaps.len(), 1, "{title}: {gaps:?}");
            assert!(gaps[0].bold && gaps[0].italic, "{title}");
        }
        for title in ["$a_b$", "\\*_x_\\*", "a_b_c", "`*_x_*`"] {
            assert!(
                face_gaps(&spec_with_title(title, "Libertinus Sans")).is_empty(),
                "{title}"
            );
        }
    }
}
