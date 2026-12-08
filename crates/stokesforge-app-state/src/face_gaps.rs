//! The faces a graph asks for and its fonts lack (#584).
//!
//! A title written `#strong[#emph[x]]` in a family without a Bold Italic face
//! is drawn in italic only. A click on Bold or Italic says so at the click;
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
/// in the order of the texts: titles, axis titles, legend entries, free texts.
/// A text with a hand-typed `#text(font: …)` is skipped (its family is not
/// the one of the area); a text with no `#strong` / `#emph` asks for nothing.
pub fn face_gaps(spec: &PlotSpec) -> Vec<FaceGapNote> {
    let graph = spec.graph_text();
    let mut notes: Vec<FaceGapNote> = Vec::new();
    let mut check = |text: &str, family: Option<&str>| {
        if local_text_overrides(text).font {
            return;
        }
        let family = family.unwrap_or(stokesforge_render::FontSet::default().sans_family_name());
        let length = text.chars().count();
        for (bold, italic) in styles_in(text, 0..length) {
            if let Some(note) = note_for(family, bold, italic) {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
    };
    check(&spec.title, spec.title_font.resolved_family(graph));
    for panel in spec.panels.iter() {
        check(&panel.title, panel.title_font.resolved_family(graph));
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
            );
        }
        let legend_family = panel.legend.font.resolved_family(graph);
        for series in &panel.series {
            check(&series.name, legend_family);
        }
        for annotation in panel
            .annotations
            .iter()
            .filter(|annotation| annotation.visible)
        {
            check(&annotation.text, annotation.resolved_family(graph));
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
