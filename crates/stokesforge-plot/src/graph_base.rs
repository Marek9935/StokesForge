//! The **base** of a graph (#634): every default the software takes from a
//! constant, written in the file.
//!
//! Three levels decide what is drawn: a value set by hand, then the graph-level
//! setting ([`crate::GraphText`]: family, scale, colours), then this base. A
//! text left on Auto keeps following the graph scale; only the built-in
//! constant it used to start from is replaced by the stored base value, so a
//! later version of the software that changes a constant cannot change the
//! look of an old project. A graph with no base (`PlotSpec::base` is `None`,
//! what an old file reads as) is drawn with today's constants, then fixed at
//! opening like the automatic ranges (#529). Plain data (invariant 3).

use crate::legend::LegendSpec;

/// The role of a text, i.e. which built-in size it starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    /// The graph title.
    Title,
    /// The title of a layer (panel).
    PanelTitle,
    /// An axis title, a free text that follows the graph, a colour-bar title.
    AxisTitle,
    /// Tick numbers, legend entries, colour-bar numbers.
    Label,
}

impl TextRole {
    /// The built-in size of the role: the constant a graph with no base starts
    /// from, and the one the layout measures its bands against.
    pub const fn built_in(self) -> f64 {
        match self {
            TextRole::Title => 24.0,
            TextRole::PanelTitle => 16.0,
            TextRole::AxisTitle => 16.0,
            TextRole::Label => 14.0,
        }
    }
}

/// The values a graph's Auto fields start from, stored with the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphBase {
    /// Size of the graph title.
    pub title_size: f64,
    /// Size of a layer title.
    pub panel_title_size: f64,
    /// Size of the axis titles and of the texts that follow them.
    pub axis_title_size: f64,
    /// Size of the tick numbers, the legend and the colour-bar numbers.
    pub label_size: f64,
    /// Legend frame thickness, in points.
    pub legend_frame_width: f64,
    /// Legend gap between two rows, in points.
    pub legend_row_gap: f64,
    /// Legend gap between two columns, in points.
    pub legend_column_gap: f64,
    /// Legend thumbnail length, in points.
    pub legend_swatch_length: f64,
    /// Distance between the automatic legend and the edges of the plot area
    /// (the legend's corner), in pixels (#663).
    pub legend_margin: f64,
    /// Font family of every text left on Auto (the embedded default's name
    /// today). Empty = none: the embedded default, as before the base held one.
    pub family: String,
    /// The rule of the major tick length, as the software defines it: a
    /// **share** of the smaller side of the plot area (0.05), capped at
    /// [`Self::tick_length`] pixels. Resizing a graph keeps rescaling the
    /// marks until the cap.
    pub tick_length_share: f64,
    /// Cap of the major tick length, in pixels.
    pub tick_length: f64,
    /// Length of the minor tick marks as a share of the major ones, rounded
    /// up (0.5 = half).
    pub minor_tick_share: f64,
    /// Thickness of the tick marks, in points.
    pub tick_width: f64,
    /// Thickness of a colour-bar strip, in points.
    pub color_bar_thickness: f64,
    /// The automatic ink (`#RRGGBB`) of the graph, as computed when the base
    /// was written, with the background it was computed for. Empty = not
    /// written yet (the live rule applies).
    pub ink: String,
    /// The background (`#RRGGBBAA`) [`Self::ink`] was computed for. The stored
    /// ink is used only while the graph still has this background.
    pub ink_background: String,
}

impl GraphBase {
    /// The default family name stored in a new base: the embedded default.
    /// A base family equal to it (after trim) reads as no family through
    /// [`Self::chosen_family`]: the ordinary text path, so writing the base
    /// never changes the drawing (#740).
    pub const DEFAULT_FAMILY: &'static str = "Noto Sans";

    /// Today's rules, as values: what the software writes at creation and
    /// what [`Self::update`] writes again. The ink is left empty: the renderer
    /// computes it for the background (`pipeline::freeze_base`).
    pub fn current() -> GraphBase {
        GraphBase {
            title_size: TextRole::Title.built_in(),
            panel_title_size: TextRole::PanelTitle.built_in(),
            axis_title_size: TextRole::AxisTitle.built_in(),
            label_size: TextRole::Label.built_in(),
            legend_frame_width: LegendSpec::DEFAULT_FRAME_WIDTH,
            legend_row_gap: LegendSpec::DEFAULT_ROW_GAP,
            legend_column_gap: LegendSpec::DEFAULT_COLUMN_GAP,
            legend_swatch_length: LegendSpec::DEFAULT_SWATCH_LENGTH,
            legend_margin: LegendSpec::DEFAULT_MARGIN,
            family: Self::DEFAULT_FAMILY.to_string(),
            tick_length_share: 0.05,
            tick_length: 5.0,
            minor_tick_share: 0.5,
            tick_width: 1.0,
            color_bar_thickness: 12.0,
            ink: String::new(),
            ink_background: String::new(),
        }
    }

    /// Accepted text size, like [`crate::TextFont::SIZE_RANGE`].
    const SIZE_RANGE: (f64, f64) = (4.0, 200.0);

    /// The base size of a text role.
    pub fn text_size(&self, role: TextRole) -> f64 {
        self.sanitized_size(
            match role {
                TextRole::Title => self.title_size,
                TextRole::PanelTitle => self.panel_title_size,
                TextRole::AxisTitle => self.axis_title_size,
                TextRole::Label => self.label_size,
            },
            role.built_in(),
        )
    }

    fn sanitized_size(&self, value: f64, default: f64) -> f64 {
        if value.is_finite() {
            value.clamp(Self::SIZE_RANGE.0, Self::SIZE_RANGE.1)
        } else {
            default
        }
    }

    fn pixels(value: f64, default: f64) -> f64 {
        if value.is_finite() {
            value.clamp(0.0, 50.0)
        } else {
            default
        }
    }

    /// Major tick length in pixels for a plot area whose smaller side is
    /// `side` pixels: the share of it, rounded, capped (bounded like a
    /// hand-set length). With the software's rule this is Plotters' own length.
    pub fn major_tick_px(&self, side: u32) -> i32 {
        let share = if self.tick_length_share.is_finite() {
            self.tick_length_share.clamp(0.0, 1.0)
        } else {
            0.05
        };
        ((f64::from(side) * share).round() as i32)
            .min(Self::pixels(self.tick_length, 5.0).round() as i32)
    }

    /// Minor tick length in pixels for a major one of `major` pixels.
    pub fn minor_tick_px(&self, major: i32) -> i32 {
        let share = if self.minor_tick_share.is_finite() {
            self.minor_tick_share.clamp(0.0, 1.0)
        } else {
            0.5
        };
        (f64::from(major) * share).ceil() as i32
    }

    /// Tick thickness in points, bounded.
    pub fn tick_width_pt(&self) -> f64 {
        if self.tick_width.is_finite() {
            self.tick_width.clamp(0.25, 20.0)
        } else {
            1.0
        }
    }

    /// Colour-bar strip thickness in points, bounded.
    pub fn color_bar_thickness_pt(&self) -> f64 {
        if self.color_bar_thickness.is_finite() {
            self.color_bar_thickness.clamp(4.0, 400.0)
        } else {
            12.0
        }
    }

    /// The family as stored, or `None` when blank (raw reader; see
    /// [`Self::chosen_family`] for the one the drawing uses).
    pub fn family_name(&self) -> Option<&str> {
        let family = self.family.trim();
        (!family.is_empty()).then_some(family)
    }

    /// The family the base asks for: [`Self::family_name`], except that the
    /// embedded default ([`Self::DEFAULT_FAMILY`], exact match after trim)
    /// reads as none, so a base of [`Self::current`] draws like no base (#740).
    pub fn chosen_family(&self) -> Option<&str> {
        self.family_name()
            .filter(|family| *family != Self::DEFAULT_FAMILY)
    }

    /// Replaces the base by today's constants ("Update base", #634).
    pub fn update(&mut self) {
        *self = Self::current();
    }

    /// The base made usable: a value that is not finite is today's constant,
    /// any other is clamped (a file can hold anything, invariant 10).
    pub fn sanitized(&self) -> GraphBase {
        let cur = Self::current();
        let size = |v: f64, d: f64| {
            if v.is_finite() {
                v.clamp(Self::SIZE_RANGE.0, Self::SIZE_RANGE.1)
            } else {
                d
            }
        };
        let length = |v: f64, d: f64, floor: f64| {
            if v.is_finite() {
                v.clamp(floor, LegendSpec::MAX_LENGTH)
            } else {
                d
            }
        };
        GraphBase {
            title_size: size(self.title_size, cur.title_size),
            panel_title_size: size(self.panel_title_size, cur.panel_title_size),
            axis_title_size: size(self.axis_title_size, cur.axis_title_size),
            label_size: size(self.label_size, cur.label_size),
            legend_frame_width: length(self.legend_frame_width, cur.legend_frame_width, 0.25),
            legend_row_gap: length(self.legend_row_gap, cur.legend_row_gap, 0.0),
            legend_column_gap: length(self.legend_column_gap, cur.legend_column_gap, 0.0),
            legend_swatch_length: length(
                self.legend_swatch_length,
                cur.legend_swatch_length,
                LegendSpec::MIN_SWATCH_LENGTH,
            ),
            legend_margin: length(self.legend_margin, cur.legend_margin, 0.0),
            family: self.family.trim().chars().take(120).collect(),
            tick_length_share: if self.tick_length_share.is_finite() {
                self.tick_length_share.clamp(0.0, 1.0)
            } else {
                cur.tick_length_share
            },
            tick_length: Self::pixels(self.tick_length, cur.tick_length),
            minor_tick_share: if self.minor_tick_share.is_finite() {
                self.minor_tick_share.clamp(0.0, 1.0)
            } else {
                cur.minor_tick_share
            },
            tick_width: self.tick_width_pt(),
            color_bar_thickness: self.color_bar_thickness_pt(),
            ink: hex_or_empty(&self.ink),
            ink_background: hex_or_empty(&self.ink_background),
        }
    }
}

/// A colour that parses, else empty (a hostile text is dropped).
fn hex_or_empty(value: &str) -> String {
    if crate::parse_hex(value).is_some() {
        value.to_string()
    } else {
        String::new()
    }
}

impl Default for GraphBase {
    fn default() -> Self {
        Self::current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #634. Witness: a role mapped to another field.
    #[test]
    fn each_role_reads_its_own_field() {
        let base = GraphBase {
            title_size: 30.0,
            panel_title_size: 20.0,
            axis_title_size: 18.0,
            label_size: 12.0,
            ..GraphBase::current()
        };
        assert_eq!(base.text_size(TextRole::Title), 30.0);
        assert_eq!(base.text_size(TextRole::PanelTitle), 20.0);
        assert_eq!(base.text_size(TextRole::AxisTitle), 18.0);
        assert_eq!(base.text_size(TextRole::Label), 12.0);
    }

    /// Witness: no clamp, or NaN kept.
    #[test]
    fn hostile_values_are_bounded() {
        let hostile = GraphBase {
            title_size: f64::NAN,
            panel_title_size: 1e30,
            axis_title_size: -5.0,
            label_size: f64::INFINITY,
            legend_frame_width: 1e30,
            legend_row_gap: -1.0,
            legend_column_gap: f64::NAN,
            legend_swatch_length: 0.0,
            tick_length: 1e30,
            tick_width: f64::NAN,
            ink: "not a colour".into(),
            ..GraphBase::current()
        }
        .sanitized();
        assert_eq!(hostile.tick_length, 50.0);
        assert_eq!(hostile.tick_width, 1.0);
        assert!(hostile.ink.is_empty());
        assert_eq!(hostile.title_size, 24.0);
        assert_eq!(hostile.panel_title_size, 200.0);
        assert_eq!(hostile.axis_title_size, 4.0);
        assert_eq!(hostile.label_size, 14.0);
        assert_eq!(hostile.legend_frame_width, LegendSpec::MAX_LENGTH);
        assert_eq!(hostile.legend_row_gap, 0.0);
        assert_eq!(hostile.legend_column_gap, 12.0);
        assert_eq!(hostile.legend_swatch_length, LegendSpec::MIN_SWATCH_LENGTH);
    }

    #[test]
    fn update_writes_the_constants_again() {
        let mut base = GraphBase {
            title_size: 40.0,
            ..GraphBase::current()
        };
        base.update();
        assert_eq!(base, GraphBase::current());
    }
}

#[cfg(test)]
mod rule_tests {
    use super::*;

    /// The rule of the software, as stored: 5 % of the smaller side, capped
    /// at 5 px, minor marks half of the major ones rounded up. Witness: the
    /// result frozen in pixels (a 60 px side would give 5, not 3).
    #[test]
    fn the_stored_tick_rule_is_the_one_plotters_uses() {
        let base = GraphBase::current();
        assert_eq!(base.major_tick_px(60), 3);
        assert_eq!(base.major_tick_px(248), 5);
        assert_eq!(base.minor_tick_px(5), 3);
        assert_eq!(base.minor_tick_px(3), 2);
    }
}
