//! The objects a multi-selection can gather (#705), seen from the figure and
//! from the Object Manager alike: one address enum over the plot refs, and
//! the ONE rule that decides which of them can be selected together. It lives
//! here, with the set it serves, not in the graph description: which objects
//! go together is interface policy.

use stokesforge_plot::{
    AnnotationRef, AxisSide, PlotSpec, SeriesGroupRef, SeriesRef, ShapeRef, TextTarget,
};

/// An object of a graph that can be part of a selection: a curve, a free
/// text, a shape, a series group or a linked text (graph, layer or axis title,
/// legend, colour bar, #732; tick numbers of an axis, #756).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectRef {
    Series(SeriesRef),
    Annotation(AnnotationRef),
    Shape(ShapeRef),
    Group(SeriesGroupRef),
    Text(TextTarget),
}

/// The kinds of object a selection can gather (one kind, one layer, except
/// the linked texts which gather across layers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    Curve,
    /// Free texts and shapes together: a text and a shape of a layer can be
    /// selected together.
    FreeObject,
    SeriesGroup,
    /// Titles, axis titles, legends and colour bars (#732), of any layers.
    LinkedText,
}

impl ObjectRef {
    /// The kind of selection this object belongs to. The ONE place that
    /// decides it: switching texts and shapes to two kinds is a one-line
    /// change here (give `Shape` its own variant of [`SelectionKind`]).
    pub fn kind(self) -> SelectionKind {
        match self {
            Self::Series(_) => SelectionKind::Curve,
            Self::Annotation(_) | Self::Shape(_) => SelectionKind::FreeObject,
            Self::Group(_) => SelectionKind::SeriesGroup,
            Self::Text(_) => SelectionKind::LinkedText,
        }
    }

    /// The layer (index in [`PlotSpec::panels`]) the object lives in; `None`
    /// for the graph title.
    pub fn panel(self) -> Option<usize> {
        match self {
            Self::Series(s) => Some(s.panel),
            Self::Annotation(a) => Some(a.panel),
            Self::Shape(s) => Some(s.panel),
            Self::Group(g) => Some(g.panel),
            Self::Text(t) => t.panel_index_of(),
        }
    }

    /// Reading order of a set: by layer, then curves, texts, shapes, groups,
    /// then rank. Linked texts: the graph title first, then by layer the layer
    /// title, the axis titles, the legend and the colour bar.
    pub fn sort_key(self) -> (usize, u8, u64) {
        match self {
            Self::Series(s) => (s.panel, 0, s.index as u64),
            Self::Annotation(a) => (a.panel, 1, a.index as u64),
            Self::Shape(s) => (s.panel, 2, s.index as u64),
            Self::Group(g) => (g.panel, 3, u64::from(g.group)),
            Self::Text(t) => {
                let rank = match t {
                    TextTarget::Title | TextTarget::PanelTitle { .. } => 0,
                    TextTarget::AxisTitle { side, .. } => {
                        1 + match side {
                            AxisSide::Bottom => 0,
                            AxisSide::Left => 1,
                            AxisSide::Right => 2,
                            AxisSide::Top => 3,
                        }
                    }
                    TextTarget::TickLabels { side, .. } => {
                        5 + match side {
                            AxisSide::Bottom => 0,
                            AxisSide::Left => 1,
                            AxisSide::Right => 2,
                            AxisSide::Top => 3,
                        }
                    }
                    TextTarget::Legend { .. } => 10,
                    TextTarget::ColorBar { .. } => 11,
                };
                match t.panel_index_of() {
                    None => (0, 0, 0),
                    Some(panel) => (panel, 4, rank),
                }
            }
        }
    }

    /// True if the object still exists in `spec`.
    pub fn exists(self, spec: &PlotSpec) -> bool {
        match self {
            Self::Series(s) => spec.series_at(s).is_some(),
            Self::Annotation(a) => a.get(spec).is_some(),
            Self::Shape(s) => s.get(spec).is_some(),
            Self::Group(g) => spec
                .panels
                .get(g.panel)
                .is_some_and(|panel| !panel.group_members(g.group).is_empty()),
            // A hidden title stays selectable from the Object Manager.
            Self::Text(t) => t.visible(spec).is_some(),
        }
    }
}

/// True if `a` and `b` can sit in one selection: same kind, and same layer
/// except for linked texts, which gather across layers (#732).
pub fn same_selection(a: ObjectRef, b: ObjectRef) -> bool {
    a.kind() == b.kind() && (a.kind() == SelectionKind::LinkedText || a.panel() == b.panel())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text and a shape of a layer are one kind; a curve, another layer or
    /// a group are not. Witness: `Shape` given its own kind: the first
    /// assertion fails.
    #[test]
    fn a_text_and_a_shape_can_be_selected_together_but_not_a_curve() {
        let text = ObjectRef::Annotation(AnnotationRef { panel: 0, index: 1 });
        let shape = ObjectRef::Shape(ShapeRef { panel: 0, index: 0 });
        let other_layer = ObjectRef::Shape(ShapeRef { panel: 1, index: 0 });
        let curve = ObjectRef::Series(SeriesRef::new(0, 0));
        let group = ObjectRef::Group(SeriesGroupRef::new(0, 1));
        assert!(same_selection(text, shape));
        assert!(!same_selection(text, other_layer));
        assert!(!same_selection(text, curve));
        assert!(!same_selection(curve, group));
        let other_curve = ObjectRef::Series(SeriesRef::new(1, 0));
        assert!(!same_selection(curve, other_curve));
        let title = ObjectRef::Text(TextTarget::Title);
        let legend = ObjectRef::Text(TextTarget::Legend { panel: 1 });
        assert!(same_selection(title, legend));
        assert!(!same_selection(title, text));
    }
}
