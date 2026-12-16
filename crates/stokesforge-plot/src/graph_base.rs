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
#[derive(Debug, Clone, Copy, PartialEq)]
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
}

impl GraphBase {
    /// Today's constants: what the software writes at creation and what a
    /// base left alone by a newer version would hold. [`Self::update`] writes
    /// this again.
    pub const CURRENT: GraphBase = GraphBase {
        title_size: TextRole::Title.built_in(),
        panel_title_size: TextRole::PanelTitle.built_in(),
        axis_title_size: TextRole::AxisTitle.built_in(),
        label_size: TextRole::Label.built_in(),
        legend_frame_width: LegendSpec::DEFAULT_FRAME_WIDTH,
        legend_row_gap: LegendSpec::DEFAULT_ROW_GAP,
        legend_column_gap: LegendSpec::DEFAULT_COLUMN_GAP,
        legend_swatch_length: LegendSpec::DEFAULT_SWATCH_LENGTH,
    };

    /// Accepted text size, like [`crate::TextFont::SIZE_RANGE`].
    const SIZE_RANGE: (f64, f64) = (4.0, 200.0);

    /// The base size of a text role.
    pub fn text_size(&self, role: TextRole) -> f64 {
        match role {
            TextRole::Title => self.title_size,
            TextRole::PanelTitle => self.panel_title_size,
            TextRole::AxisTitle => self.axis_title_size,
            TextRole::Label => self.label_size,
        }
    }

    /// Replaces the base by today's constants ("Update base", #634).
    pub fn update(&mut self) {
        *self = Self::CURRENT;
    }

    /// The base made usable: a value that is not finite is today's constant,
    /// any other is clamped (a file can hold anything, invariant 10).
    pub fn sanitized(&self) -> GraphBase {
        let cur = Self::CURRENT;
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
        }
    }
}

impl Default for GraphBase {
    fn default() -> Self {
        Self::CURRENT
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
            ..GraphBase::CURRENT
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
        }
        .sanitized();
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
            ..GraphBase::CURRENT
        };
        base.update();
        assert_eq!(base, GraphBase::CURRENT);
    }
}
