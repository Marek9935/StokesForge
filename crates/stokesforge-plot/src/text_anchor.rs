//! The movable texts of a graph — title, panel titles, axis titles,
//! legend (issue #53).
//!
//! A title without a [`TextAnchor`] is **where rendering puts it**: Plotters
//! reserves its place (title band, tick area, corner of the plot
//! area for the legend). With an anchor, it is **anchored to the data** like
//! a free text ([`crate::AnnotationSpec`]): its center follows the zoom and
//! pan of the view, and the position holds on export (rendering, hence both
//! backends, reads it). Resetting means removing the anchor.
//!
//! The anchor is expressed in the data frame of the text's **panel** —
//! the first panel for the graph title, which belongs to no
//! panel. A title generally lives **outside** the plot area: the anchor
//! is therefore not bounded to the visible framing — no more than a free text
//! (#163): both stay plotted in the margins.

use crate::axis::AxisSide;
use crate::spec::PlotSpec;

/// Where a moved text is placed: its **center**, in data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextAnchor {
    /// Abscissa of the center, in data.
    pub x: f64,
    /// Ordinate of the center, in data of the Y axis of its layer.
    pub y: f64,
}

impl TextAnchor {
    /// An anchor at the point `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// True if the anchor is usable: finite coordinates. An anchor coming
    /// from a damaged file is ignored at rendering (the text gets its default
    /// place back) rather than projecting a `NaN`.
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// A movable text, designated in a [`PlotSpec`]. Layers are
/// addressed by their index, like [`crate::AnnotationRef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextTarget {
    /// The graph title.
    Title,
    /// The title of a panel.
    PanelTitle {
        /// Index of the layer in [`PlotSpec::panels`].
        panel: usize,
    },
    /// The title of an axis of a panel.
    AxisTitle {
        /// Index of the layer in [`PlotSpec::panels`].
        panel: usize,
        /// The side of the axis.
        side: AxisSide,
    },
    /// The tick numbers of an axis of a panel (#756), `side` being the axis
    /// whose settings draw them ([`crate::PanelSpec::tick_label_source`]). It
    /// has no text, no place of its own, and hiding it hides the numbers of
    /// the mirror that writes them too.
    TickLabels {
        /// Index of the layer in [`PlotSpec::panels`].
        panel: usize,
        /// The source side.
        side: AxisSide,
    },
    /// The legend of a panel (the whole frame).
    Legend {
        /// Index of the layer in [`PlotSpec::panels`].
        panel: usize,
    },
    /// The colour bar of a panel (the whole bar with its ticks and labels,
    /// #499).
    ColorBar {
        /// Index of the layer in [`PlotSpec::panels`].
        panel: usize,
    },
}

impl TextTarget {
    /// The index of the text's layer; `None` for the graph title.
    pub fn panel_index_of(&self) -> Option<usize> {
        match *self {
            Self::Title => None,
            Self::PanelTitle { panel }
            | Self::AxisTitle { panel, .. }
            | Self::TickLabels { panel, .. }
            | Self::Legend { panel }
            | Self::ColorBar { panel } => Some(panel),
        }
    }

    fn panel_index(&self, spec: &PlotSpec) -> Option<usize> {
        self.panel_index_of()
            .filter(|panel| *panel < spec.panels.len())
    }

    /// Remembered visibility of the text, without erasing its content or its anchor.
    pub fn visible(&self, spec: &PlotSpec) -> Option<bool> {
        Some(match *self {
            Self::Title => spec.title_visible,
            Self::PanelTitle { .. } => spec.panels.get(self.panel_index(spec)?)?.title_visible,
            Self::AxisTitle { side, .. } => {
                spec.panels
                    .get(self.panel_index(spec)?)?
                    .axis(side)
                    .title_visible
            }
            Self::TickLabels { side, .. } => {
                let panel = spec.panels.get(self.panel_index(spec)?)?;
                written_sides(panel, side).any(|side| panel.axis(side).tick_labels)
            }
            Self::Legend { .. } => {
                let index = self.panel_index(spec)?;
                // An axis layer has none, and a plot's is not drawn while the
                // figure's lists the whole figure (#775).
                if spec.legend_of(index) != index {
                    return None;
                }
                spec.panels.get(index)?.legend.visible
            }
            Self::ColorBar { .. } => {
                spec.panels
                    .get(self.panel_index(spec)?)?
                    .color_bar
                    .as_ref()?
                    .visible
            }
        })
    }

    /// Only changes the visibility; an absent target has no effect.
    pub fn set_visible(&self, spec: &mut PlotSpec, visible: bool) -> bool {
        if self.visible(spec).is_none_or(|value| value == visible) {
            return false;
        }
        if *self == Self::Title {
            spec.title_visible = visible;
            return true;
        }
        let Some(index) = self.panel_index(spec) else {
            return false;
        };
        let Some(panel) = spec.panels.get_mut(index) else {
            return false;
        };
        match *self {
            Self::Title => unreachable!(),
            Self::PanelTitle { .. } => panel.title_visible = visible,
            Self::AxisTitle { side, .. } => panel.axis_mut(side).title_visible = visible,
            // Hidden: the source and every mirror writing its numbers; shown:
            // the source alone.
            Self::TickLabels { side, .. } if visible => panel.axis_mut(side).tick_labels = true,
            Self::TickLabels { side, .. } => {
                let sides: Vec<AxisSide> = written_sides(panel, side).collect();
                for side in sides {
                    panel.axis_mut(side).tick_labels = false;
                }
            }
            Self::Legend { .. } => panel.legend.visible = visible,
            Self::ColorBar { .. } => {
                if let Some(bar) = panel.color_bar.as_mut() {
                    bar.visible = visible;
                }
            }
        }
        true
    }

    /// The anchor of the text, if it was moved.
    pub fn anchor(&self, spec: &PlotSpec) -> Option<TextAnchor> {
        match *self {
            Self::Title => spec.title_anchor,
            Self::PanelTitle { .. } => spec.panels.get(self.panel_index(spec)?)?.title_anchor,
            Self::AxisTitle { side, .. } => {
                spec.panels
                    .get(self.panel_index(spec)?)?
                    .axis(side)
                    .title_anchor
            }
            Self::TickLabels { .. } => None,
            // A dragged legend hangs on the frame, not on data (#663): see
            // `is_moved` and `LegendSpec::offset`.
            Self::Legend { .. } => None,
            Self::ColorBar { .. } => {
                spec.panels
                    .get(self.panel_index(spec)?)?
                    .color_bar
                    .as_ref()?
                    .anchor
            }
        }
    }

    /// True when the text was moved from its default place: a data anchor, or
    /// for the legend a dragged offset (#663).
    pub fn is_moved(&self, spec: &PlotSpec) -> bool {
        match *self {
            Self::Legend { .. } => self
                .panel_index(spec)
                .and_then(|index| spec.panels.get(index))
                .is_some_and(|panel| panel.legend.is_dragged()),
            _ => self.anchor(spec).is_some(),
        }
    }

    /// Puts the text back at its default place (Reset Position); true if it
    /// was moved.
    pub fn reset_place(&self, spec: &mut PlotSpec) -> bool {
        match *self {
            Self::Legend { .. } => self
                .panel_index(spec)
                .and_then(|index| spec.panels.get_mut(index))
                .is_some_and(|panel| panel.legend.reset_place()),
            _ => self.anchor(spec).is_some() && self.set_anchor(spec, None),
        }
    }

    /// Sets (or, with `None`, removes) the anchor of the text. Returns `false` without
    /// changing anything if the panel does not exist.
    pub fn set_anchor(&self, spec: &mut PlotSpec, anchor: Option<TextAnchor>) -> bool {
        match *self {
            Self::Title => {
                spec.title_anchor = anchor;
                true
            }
            Self::PanelTitle { .. } => {
                let Some(panel) = self
                    .panel_index(spec)
                    .and_then(|index| spec.panels.get_mut(index))
                else {
                    return false;
                };
                panel.title_anchor = anchor;
                true
            }
            Self::AxisTitle { side, .. } => {
                let Some(panel) = self
                    .panel_index(spec)
                    .and_then(|index| spec.panels.get_mut(index))
                else {
                    return false;
                };
                panel.axis_mut(side).title_anchor = anchor;
                true
            }
            Self::Legend { .. } | Self::TickLabels { .. } => false,
            Self::ColorBar { .. } => {
                let Some(bar) = self
                    .panel_index(spec)
                    .and_then(|index| spec.panels.get_mut(index))
                    .and_then(|panel| panel.color_bar.as_mut())
                else {
                    return false;
                };
                bar.anchor = anchor;
                true
            }
        }
    }

    /// The font and size of the text (issue #78), `None` if the panel
    /// does not exist.
    pub fn font(&self, spec: &PlotSpec) -> Option<crate::TextFont> {
        Some(match *self {
            Self::Title => spec.title_font.clone(),
            Self::PanelTitle { .. } => spec.panels.get(self.panel_index(spec)?)?.title_font.clone(),
            Self::AxisTitle { side, .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .axis(side)
                .title_font
                .clone(),
            Self::TickLabels { side, .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .axis(side)
                .tick_font(),
            Self::Legend { .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .legend
                .font
                .clone(),
            // The bar's own font (#614), empty fields follow the legend's.
            Self::ColorBar { .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .color_bar
                .as_ref()?
                .font
                .clone(),
        })
    }

    /// The font the text is **shown** with: [`Self::font`], except for the
    /// colour bar whose empty fields follow the legend's (#614,
    /// [`crate::ColorBarSpec::shown_font`]).
    pub fn shown_font(&self, spec: &PlotSpec) -> Option<crate::TextFont> {
        let own = self.font(spec)?;
        match *self {
            Self::ColorBar { .. } => {
                let panel = spec.panels.get(self.panel_index(spec)?)?;
                Some(panel.color_bar.as_ref()?.shown_font(&panel.legend.font))
            }
            _ => Some(own),
        }
    }

    /// Sets the font and size of the text. Returns `false` without changing anything if
    /// the panel does not exist.
    ///
    /// Bold and italic (#756): `Some(false)` is kept only where it overrides
    /// something, that is on a colour bar whose legend is bold (italic); it
    /// is stored as `None` everywhere else, so that a flag switched off writes
    /// nothing and the bar follows the legend again. A gesture that changes
    /// both sets the legend first.
    pub fn set_font(&self, spec: &mut PlotSpec, mut font: crate::TextFont) -> bool {
        let legend = match *self {
            Self::ColorBar { .. } => self
                .panel_index(spec)
                .and_then(|index| spec.panels.get(index))
                .map(|panel| (panel.legend.font.is_bold(), panel.legend.font.is_italic())),
            _ => None,
        };
        let (bold_above, italic_above) = legend.unwrap_or_default();
        font.bold = font.bold.filter(|bold| *bold || bold_above);
        font.italic = font.italic.filter(|italic| *italic || italic_above);
        if let Self::Title = self {
            spec.title_font = font;
            return true;
        }
        let Some(index) = self.panel_index(spec) else {
            return false;
        };
        let Some(panel) = spec.panels.get_mut(index) else {
            return false;
        };
        match *self {
            Self::Title => unreachable!(),
            Self::PanelTitle { .. } => panel.title_font = font,
            Self::AxisTitle { side, .. } => panel.axis_mut(side).title_font = font,
            Self::TickLabels { side, .. } => panel.axis_mut(side).set_tick_font(&font),
            Self::Legend { .. } => panel.legend.font = font,
            Self::ColorBar { .. } => {
                let Some(bar) = panel.color_bar.as_mut() else {
                    return false;
                };
                bar.font = font;
            }
        }
        true
    }

    /// The color of the whole area (issue #90), empty = automatic; `None`
    /// if the panel does not exist.
    pub fn color(&self, spec: &PlotSpec) -> Option<String> {
        Some(match *self {
            Self::Title => spec.title_color.clone(),
            Self::PanelTitle { .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .title_color
                .clone(),
            Self::AxisTitle { side, .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .axis(side)
                .title_color
                .clone(),
            Self::TickLabels { side, .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .axis(side)
                .tick_label_color
                .clone(),
            Self::Legend { .. } => spec
                .panels
                .get(self.panel_index(spec)?)?
                .legend
                .color
                .clone(),
            Self::ColorBar { .. } => {
                spec.panels.get(self.panel_index(spec)?)?;
                String::new()
            }
        })
    }

    /// Sets the color of the whole area. Returns `false` without changing anything if the
    /// panel does not exist.
    pub fn set_color(&self, spec: &mut PlotSpec, color: String) -> bool {
        if let Self::Title = self {
            spec.title_color = color;
            return true;
        }
        let Some(index) = self.panel_index(spec) else {
            return false;
        };
        let Some(panel) = spec.panels.get_mut(index) else {
            return false;
        };
        match *self {
            Self::Title => unreachable!(),
            Self::PanelTitle { .. } => panel.title_color = color,
            Self::AxisTitle { side, .. } => panel.axis_mut(side).title_color = color,
            Self::TickLabels { side, .. } => panel.axis_mut(side).tick_label_color = color,
            Self::Legend { .. } => panel.legend.color = color,
            Self::ColorBar { .. } => return false,
        }
        true
    }

    /// The title text as displayed — `None` for the legend (its
    /// texts are the series names), the tick numbers or if the panel does not exist. For an
    /// axis title, the whole label
    /// ([`crate::AxisSpec::display_label`], which joins a legacy unit).
    pub fn text(&self, spec: &PlotSpec) -> Option<String> {
        match *self {
            Self::Title => Some(spec.title.clone()),
            Self::PanelTitle { .. } => {
                Some(spec.panels.get(self.panel_index(spec)?)?.title.clone())
            }
            Self::AxisTitle { side, .. } => Some(
                spec.panels
                    .get(self.panel_index(spec)?)?
                    .axis(side)
                    .display_label(),
            ),
            Self::Legend { .. } | Self::ColorBar { .. } | Self::TickLabels { .. } => None,
        }
    }

    /// Replaces the title text. Returns `false` without changing anything for the
    /// legend or an absent panel. An axis title is one free text (#506): `text`
    /// becomes the whole label, nothing is split off.
    pub fn set_text(&self, spec: &mut PlotSpec, text: String) -> bool {
        match *self {
            Self::Title => {
                spec.title = text;
                true
            }
            Self::PanelTitle { .. } => {
                let Some(panel) = self
                    .panel_index(spec)
                    .and_then(|index| spec.panels.get_mut(index))
                else {
                    return false;
                };
                panel.title = text;
                true
            }
            Self::AxisTitle { side, .. } => {
                let Some(panel) = self
                    .panel_index(spec)
                    .and_then(|index| spec.panels.get_mut(index))
                else {
                    return false;
                };
                let axis = panel.axis_mut(side);
                axis.label = text;
                // A legacy unit was part of the displayed text: it is in `text`.
                axis.unit.clear();
                true
            }
            Self::Legend { .. } | Self::ColorBar { .. } | Self::TickLabels { .. } => false,
        }
    }
}

/// The sides that write their numbers with the settings of `source`: itself and
/// the mirror repeating it.
fn written_sides(
    panel: &crate::PanelSpec,
    source: AxisSide,
) -> impl Iterator<Item = AxisSide> + '_ {
    [
        AxisSide::Bottom,
        AxisSide::Left,
        AxisSide::Right,
        AxisSide::Top,
    ]
    .into_iter()
    .filter(move |&side| panel.tick_label_source(side) == source)
}

impl PlotSpec {
    /// Removes all the anchors: each title and each legend gets its default
    /// place back. Returns the number of anchors removed.
    pub fn reset_text_anchors(&mut self) -> usize {
        let mut removed = usize::from(self.title_anchor.take().is_some());
        for panel in self.panels.iter_mut() {
            removed += usize::from(panel.title_anchor.take().is_some());
            removed += usize::from(panel.legend.reset_place());
            for side in [
                AxisSide::Bottom,
                AxisSide::Left,
                AxisSide::Right,
                AxisSide::Top,
            ] {
                removed += usize::from(panel.axis_mut(side).title_anchor.take().is_some());
            }
        }
        removed
    }

    /// True if at least one text was moved.
    pub fn has_text_anchors(&self) -> bool {
        self.title_anchor.is_some()
            || self.panels.iter().any(|panel| {
                panel.title_anchor.is_some()
                    || panel.legend.is_dragged()
                    || [
                        AxisSide::Bottom,
                        AxisSide::Left,
                        AxisSide::Right,
                        AxisSide::Top,
                    ]
                    .into_iter()
                    .any(|side| panel.axis(side).title_anchor.is_some())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_anchor_is_set_read_and_removed_for_each_text() {
        let mut spec = PlotSpec::empty("Title");
        let targets = [
            TextTarget::Title,
            TextTarget::PanelTitle { panel: 0 },
            TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Left,
            },
        ];
        for target in targets {
            assert_eq!(target.anchor(&spec), None);
            assert!(target.set_anchor(&mut spec, Some(TextAnchor::new(1.0, 2.0))));
            assert_eq!(target.anchor(&spec), Some(TextAnchor::new(1.0, 2.0)));
        }
        assert!(spec.has_text_anchors());
        assert_eq!(spec.reset_text_anchors(), 3);
        assert!(!spec.has_text_anchors());
        assert_eq!(spec.reset_text_anchors(), 0);
    }

    /// #663: a legend is moved by an offset from the frame, never by a data
    /// anchor; `is_moved` / `reset_place` / the reset of every anchor cover it.
    /// Witness: `reset_text_anchors` forgetting the offset.
    #[test]
    fn a_dragged_legend_is_moved_and_reset_like_an_anchor() {
        let mut spec = PlotSpec::empty("Title");
        let legend = TextTarget::Legend { panel: 0 };
        assert!(!legend.is_moved(&spec));
        assert!(!legend.set_anchor(&mut spec, Some(TextAnchor::new(1.0, 2.0))));
        assert_eq!(legend.anchor(&spec), None);
        spec.panels.get_mut(0).unwrap().legend.offset = Some(crate::LegendOffset {
            corner: crate::LegendPosition::TopRight,
            x: 5.0,
            y: 6.0,
        });
        assert!(legend.is_moved(&spec) && spec.has_text_anchors());
        assert_eq!(spec.reset_text_anchors(), 1);
        assert!(!legend.is_moved(&spec) && !spec.has_text_anchors());
        spec.panels.get_mut(0).unwrap().legend.legacy_anchor = Some(TextAnchor::new(1.0, 2.0));
        assert!(legend.is_moved(&spec) && spec.has_text_anchors());
        assert!(legend.reset_place(&mut spec));
        assert!(!legend.is_moved(&spec));
        assert!(!legend.reset_place(&mut spec));
    }

    /// #756: the tick numbers of a side are read and written on its axis;
    /// hiding them hides the mirror that writes them, and nothing moves them.
    /// Witness: the mirror left out of `set_visible`.
    #[test]
    fn tick_numbers_are_hidden_with_their_mirror_and_have_no_place() {
        let mut spec = PlotSpec::empty("T");
        let panel = spec.panels.get_mut(0).expect("panel");
        panel.top.mirror = true;
        panel.top.tick_labels = true;
        let ticks = TextTarget::TickLabels {
            panel: 0,
            side: AxisSide::Bottom,
        };
        assert_eq!(ticks.visible(&spec), Some(true));
        assert!(!ticks.set_anchor(&mut spec, Some(TextAnchor::new(1.0, 2.0))));
        assert!(!ticks.is_moved(&spec) && !ticks.reset_place(&mut spec));
        assert!(ticks.set_color(&mut spec, "#ff0000".into()));
        assert_eq!(spec.panels[0].bottom.tick_label_color, "#ff0000");
        assert_eq!(spec.panels[0].bottom.tick_color, "");
        assert!(ticks.set_visible(&mut spec, false));
        assert!(!spec.panels[0].bottom.tick_labels && !spec.panels[0].top.tick_labels);
        assert!(spec.panels[0].left.tick_labels);
        assert_eq!(ticks.visible(&spec), Some(false));
    }

    /// #614: the bar has a font of its own, empty fields follow the legend's;
    /// without a bar there is nothing to set. Witness: the bar writing the
    /// legend's font (the legend assertion fails).
    /// #756: a flag switched off is not stored, except where it overrides the
    /// legend (colour bar), and the bar's shown font merges the two. Witness:
    /// `Some(false)` stored on the legend, or dropped on an overriding bar.
    #[test]
    fn a_flag_switched_off_is_kept_only_where_it_overrides() {
        let mut spec = crate::PlotSpec::empty("g");
        let mut panel = crate::PanelSpec::at(0, 0);
        panel.color_bar = Some(crate::ColorBarSpec::default());
        spec.panels = vec![panel].into();
        let legend = TextTarget::Legend { panel: 0 };
        let bar = TextTarget::ColorBar { panel: 0 };
        let flag = |bold| crate::TextFont {
            bold,
            ..Default::default()
        };
        legend.set_font(&mut spec, flag(Some(false)));
        bar.set_font(&mut spec, flag(Some(false)));
        assert_eq!(legend.font(&spec).unwrap().bold, None);
        assert_eq!(bar.font(&spec).unwrap().bold, None);

        legend.set_font(&mut spec, flag(Some(true)));
        assert!(bar.shown_font(&spec).unwrap().is_bold(), "follows");
        bar.set_font(&mut spec, flag(Some(false)));
        assert_eq!(bar.font(&spec).unwrap().bold, Some(false));
        assert_eq!(bar.shown_font(&spec).unwrap().bold, None, "overrides");
    }

    #[test]
    fn the_color_bar_font_is_set_and_read() {
        let mut spec = PlotSpec::empty("T");
        let bar = TextTarget::ColorBar { panel: 0 };
        let font = crate::TextFont {
            size: Some(14.0),
            ..Default::default()
        };
        assert!(!bar.set_font(&mut spec, font.clone()));
        spec.panels.get_mut(0).expect("panel").color_bar = Some(crate::ColorBarSpec::default());
        assert_eq!(bar.font(&spec), Some(crate::TextFont::default()));
        assert!(bar.set_font(&mut spec, font.clone()));
        assert_eq!(bar.font(&spec), Some(font.clone()));
        assert_eq!(
            spec.panels[0].legend.font,
            crate::TextFont::default(),
            "the legend keeps its own font"
        );
        // The legend's font reaches the bar only through the merge.
        let legend = TextTarget::Legend { panel: 0 };
        let other = crate::TextFont {
            family: "Legend Sans".into(),
            size: Some(9.0),
            ..Default::default()
        };
        assert!(legend.set_font(&mut spec, other.clone()));
        assert_eq!(bar.font(&spec), Some(font));
        let shown = bar.shown_font(&spec).expect("shown");
        assert_eq!(
            (shown.family.as_str(), shown.size),
            ("Legend Sans", Some(14.0))
        );
    }

    #[test]
    fn an_absent_panel_changes_nothing() {
        let mut spec = PlotSpec::empty("T");
        let far = TextTarget::Legend { panel: 3 };
        assert!(!far.set_anchor(&mut spec, Some(TextAnchor::new(0.0, 0.0))));
        assert_eq!(far.anchor(&spec), None);
        assert!(!spec.has_text_anchors());
    }

    #[test]
    fn the_text_of_a_title_is_read_and_replaced() {
        let mut spec = PlotSpec::empty("A");
        let axis = TextTarget::AxisTitle {
            panel: 0,
            side: AxisSide::Bottom,
        };
        assert_eq!(TextTarget::Title.text(&spec).as_deref(), Some("A"));
        assert!(TextTarget::Title.set_text(&mut spec, "B".into()));
        assert!(axis.set_text(&mut spec, "t".into()));
        assert_eq!(spec.title, "B");
        assert_eq!(spec.panels[0].bottom.label, "t");
        // One free text (#506): the whole edited text is the label.
        assert!(axis.set_text(&mut spec, "duration (s)".into()));
        assert_eq!(spec.panels[0].bottom.label, "duration (s)");
        assert_eq!(axis.text(&spec).as_deref(), Some("duration (s)"));
        assert!(axis.set_text(&mut spec, "duration".into()));
        assert_eq!(spec.panels[0].bottom.label, "duration");
        assert_eq!(spec.panels[0].bottom.unit, "");
        let legend = TextTarget::Legend { panel: 0 };
        assert_eq!(legend.text(&spec), None);
        assert!(!legend.set_text(&mut spec, "x".into()));
    }

    #[test]
    fn a_non_finite_anchor_is_not_usable() {
        assert!(TextAnchor::new(1.0, 2.0).is_finite());
        assert!(!TextAnchor::new(f64::NAN, 2.0).is_finite());
    }
}
