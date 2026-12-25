//! The objects a multi-selection can gather (#705), seen from the figure and
//! from the Object Manager alike: one address enum over the plot refs, and
//! the ONE rule that decides which of them can be selected together. It lives
//! here, with the set it serves, not in the graph description: which objects
//! go together is interface policy.

use stokesforge_plot::{AnnotationRef, PlotSpec, SeriesGroupRef, SeriesRef, ShapeRef};

/// An object of a graph that can be part of a selection: a curve, a free
/// text, a shape or a series group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectRef {
    Series(SeriesRef),
    Annotation(AnnotationRef),
    Shape(ShapeRef),
    Group(SeriesGroupRef),
}

/// The kinds of object a selection can gather (C1: one kind, one layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    Curve,
    /// Free texts and shapes together: a text and a shape of a layer can be
    /// selected together.
    FreeObject,
    SeriesGroup,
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
        }
    }

    /// The layer (index in [`PlotSpec::panels`]) the object lives in.
    pub fn panel(self) -> usize {
        match self {
            Self::Series(s) => s.panel,
            Self::Annotation(a) => a.panel,
            Self::Shape(s) => s.panel,
            Self::Group(g) => g.panel,
        }
    }

    /// Reading order of a set: by layer, then curves, texts, shapes, groups,
    /// then rank.
    pub fn sort_key(self) -> (usize, u8, u64) {
        match self {
            Self::Series(s) => (s.panel, 0, s.index as u64),
            Self::Annotation(a) => (a.panel, 1, a.index as u64),
            Self::Shape(s) => (s.panel, 2, s.index as u64),
            Self::Group(g) => (g.panel, 3, u64::from(g.group)),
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
        }
    }
}

/// True if `a` and `b` can sit in one selection: same kind, same layer.
pub fn same_selection(a: ObjectRef, b: ObjectRef) -> bool {
    a.kind() == b.kind() && a.panel() == b.panel()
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
    }
}
