//! Read-only projection of the active graph for Object Manager (#81–85).
//!
//! The panel owns neither contents nor selection: the spec comes from the
//! snapshot, the selection from GraphView. Parents control all their contents
//! in a single write of the spec; the axes and the layout stay in place. The
//! group controls only the series. A mixed parent reveals itself on click.
//! Addresses stay local to the spec: a move follows the content, a deletion
//! clears the selection rather than aiming at its neighbor.
//!
//! Axes (#111, #147, #171, #176): under each layer, an "Axes" group gathers
//! one row per plotted axis. It is hidden by default and listed by its own
//! "Show Axes" toggle (same pattern as the texts, `object_manager_show_scales`).
//! An axis's checkbox controls `AxisSpec::visible` (line, ticks and labels at
//! once); for the top and the right of an ordinary layer, these are **mirror
//! axes** (#176) and the checkbox controls `AxisSpec::mirror` — disabled when
//! an overlaid layer occupies that side. The group's checkbox
//! ([`VisibilityTarget::Axes`]) controls its axes. The graph's and the layer's
//! checkboxes count axes only when **listed** ("Show Axes" toggle,
//! [`Shown::scales`]); the plot group's checkbox has only its series.
//!
//! Default view (#102, #738): layers, plot groups and series, the free objects
//! (shapes, free texts) and the linked texts: one "Graph Title" row under the
//! graph, and under each layer a "Titles and Legend" category (layer title,
//! axis titles, legend, colour bar; [`linked_texts`]) with its own "Show Titles
//! and Legend" toggle. "Objects" holds free objects only. The state of a parent checkbox and its toggling count only
//! the children **shown** in the tree (#173,
//! [`VisibilityTarget::contents_shown`]).

use crate::cell_sides::{displayed_place, place_of, side_use, SideUse};
use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::{
    AnnotationRef, AxisSide, PanelSpec, PlotSpec, SeriesGroupRef, SeriesRef, SeriesSlot,
    SeriesSpec, ShapeKind, ShapeRef, TextTarget,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VisibilityTarget {
    Graph,
    Panel(usize),
    Group(usize),
    /// A series group (#197): a parent like the others, whose checkbox
    /// controls only its members.
    SeriesGroup(SeriesGroupRef),
    Series(SeriesRef),
    Text(TextTarget),
    Annotation(AnnotationRef),
    Shape(ShapeRef),
    /// A scale (axis line, ticks and labels): `AxisSpec::visible`.
    Axis(AxisRef),
    /// The group of a layer's four axes: it controls only those axes.
    Axes(usize),
    /// The "Titles and Legend" category of a layer (#738): its linked texts.
    Titles(usize),
}

/// The linked texts that exist in layer `panel`, in the Object Manager's list
/// order: layer title, axis titles ([`axis_sides`]), legend, colour bar. A
/// title exists when its text is not empty, the legend when the layer has a
/// series, the colour bar when it is set; hidden ones exist too.
pub fn linked_texts(spec: &PlotSpec, panel: usize) -> Vec<TextTarget> {
    let Some(layer) = spec.panels.get(panel) else {
        return Vec::new();
    };
    let mut texts = vec![TextTarget::PanelTitle { panel }];
    texts.extend(
        axis_sides(layer)
            .into_iter()
            .map(|side| TextTarget::AxisTitle { panel, side }),
    );
    texts.retain(|text| text.text(spec).is_some_and(|text| !text.is_empty()));
    // The legend row sits under the plot's ordinary layer (#775), also while
    // the figure's legend replaces it (greyed, with the reason).
    let listed = (0..spec.panels.len()).any(|index| {
        (spec.plot_base(index) == panel || spec.legend_of(index) == panel)
            && !spec.panels[index].series.is_empty()
    });
    if spec.plot_base(panel) == panel && listed {
        texts.push(TextTarget::Legend { panel });
    }
    if layer.color_bar.is_some() {
        texts.push(TextTarget::ColorBar { panel });
    }
    texts
}

/// The role of a linked text, the label of its row.
fn linked_label(spec: &PlotSpec, text: TextTarget) -> String {
    match text {
        TextTarget::Title => crate::tr!("object-manager-graph-title"),
        TextTarget::PanelTitle { .. } => crate::tr!("object-manager-layer-title"),
        TextTarget::AxisTitle { panel, side } => {
            let overlaid = spec.panels.get(panel).is_some_and(|p| p.overlay.is_some());
            crate::tr!("plot-target-axis-title", side = side_key(overlaid, side))
        }
        // No row lists them (#756); the axis title's name stands in.
        TextTarget::TickLabels { panel, side } => {
            linked_label(spec, TextTarget::AxisTitle { panel, side })
        }
        TextTarget::Legend { .. } => crate::tr!("plot-target-legend"),
        TextTarget::ColorBar { .. } => crate::tr!("plot-target-color-bar"),
    }
}

/// The message key of the side where an axis **is displayed**: the X axis of an
/// overlaid layer is at the top, its Y axis on the right (#171).
fn side_key(overlaid: bool, side: AxisSide) -> &'static str {
    let place = if overlaid {
        displayed_place(side)
    } else {
        side
    };
    match place {
        AxisSide::Bottom => "bottom",
        AxisSide::Left => "left",
        AxisSide::Right => "right",
        AxisSide::Top => "top",
    }
}

/// An axis of a layer, addressed by the layer's index in `PlotSpec::panels`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AxisRef {
    pub panel: usize,
    pub side: AxisSide,
}

impl AxisRef {
    fn get(self, spec: &PlotSpec) -> Option<&stokesforge_plot::AxisSpec> {
        spec.panels.get(self.panel).map(|p| p.axis(self.side))
    }
    /// The axis is a mirror (#176): the top of an ordinary layer, or its right
    /// when no series is attached to it. Its checkbox then controls
    /// `AxisSpec::mirror`, not `visible`.
    fn is_mirror(self, spec: &PlotSpec) -> bool {
        self.side_use(spec).mirror
    }
    /// What the side of the cell where this field is drawn means for its layer
    /// ([`crate::cell_sides`]): the address is a field, the rule works on sides.
    fn side_use(self, spec: &PlotSpec) -> SideUse {
        side_use(spec, self.panel, place_of(spec, self.panel, self.side))
    }
    /// A mirror that the figure ignores: an overlaid layer of the same cell
    /// already has its own axis on that side (#176). Its checkbox is disabled.
    /// The question "who holds this side of the cell" is answered by
    /// [`crate::cell_sides`], the same as for the tabs of Graph Properties.
    fn blocked(self, spec: &PlotSpec) -> bool {
        self.side_use(spec).held_by.is_some()
    }
    /// The checkbox value: the mirror or the axis's visibility.
    fn shown(self, spec: &PlotSpec) -> Option<bool> {
        let axis = self.get(spec)?;
        Some(if self.is_mirror(spec) {
            axis.mirror
        } else {
            axis.visible
        })
    }
    fn set_shown(self, spec: &mut PlotSpec, shown: bool) {
        let mirror = self.is_mirror(spec);
        if let Some(axis) = self.get_mut(spec) {
            if mirror {
                axis.mirror = shown;
            } else {
                axis.visible = shown;
            }
        }
    }
    fn get_mut(self, spec: &mut PlotSpec) -> Option<&mut stokesforge_plot::AxisSpec> {
        spec.panels
            .get_mut(self.panel)
            .map(|p| p.axis_mut(self.side))
    }
}

/// The four axes of an ordinary layer, in the tree's display order.
pub const AXIS_SIDES: [AxisSide; 4] = [
    AxisSide::Bottom,
    AxisSide::Left,
    AxisSide::Right,
    AxisSide::Top,
];

/// The axes that a layer really displays, hence those the tree lists (#171).
/// An axis that the figure does not draw has no row: its checkbox would have
/// no effect.
///
/// An overlaid layer stores its X axis in `bottom` and its Y axis in
/// `left`, but displays them at the top and on the right, and only if it has
/// its own scale (`x_top` / `y_right`): its other rows would be dead.
pub fn axis_sides(panel: &stokesforge_plot::PanelSpec) -> Vec<AxisSide> {
    match panel.overlay {
        Some(overlay) => [
            (overlay.x_top, AxisSide::Bottom),
            (overlay.y_right, AxisSide::Left),
        ]
        .into_iter()
        .filter_map(|(shown, side)| shown.then_some(side))
        .collect(),
        // Top and right: a mirror axis of the bottom / left one (#176), or,
        // on the right, the real axis of the series attached to it.
        None => AXIS_SIDES.to_vec(),
    }
}
/// What the tree displays, hence what the parent checkboxes count (#173):
/// the "Axes" group, the linked texts and the free objects are each listed by
/// their toggle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shown {
    pub scales: bool,
    pub titles: bool,
    pub objects: bool,
}

impl Shown {
    /// Free objects listed, axes and linked texts not (leaves: the value does
    /// not matter).
    pub const BASE: Self = Self {
        scales: false,
        titles: false,
        objects: true,
    };
}

impl From<crate::preferences::ObjectManagerSettings> for Shown {
    fn from(settings: crate::preferences::ObjectManagerSettings) -> Self {
        Self {
            scales: settings.show_scales,
            titles: settings.show_titles,
            objects: settings.show_objects,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Visibility {
    pub checked: bool,
    pub mixed: bool,
    pub enabled: bool,
}

impl VisibilityTarget {
    /// Leaves concerned; an empty title does not make a parent indeterminate.
    pub fn contents(self, spec: &PlotSpec) -> Vec<Self> {
        self.contents_shown(spec, Shown::BASE)
    }
    /// Leaves that the tree **displays** under this parent (#173): the
    /// unlisted linked texts, axes and objects count neither in the checkbox's
    /// state nor in its toggling.
    pub fn contents_shown(self, spec: &PlotSpec, shown: Shown) -> Vec<Self> {
        if let Self::Axes(index) = self {
            let Some(panel) = spec.panels.get(index) else {
                return Vec::new();
            };
            return axis_sides(panel)
                .into_iter()
                .map(|side| Self::Axis(AxisRef { panel: index, side }))
                .collect();
        }
        if let Self::Titles(index) = self {
            return linked_texts(spec, index)
                .into_iter()
                .map(Self::Text)
                .collect();
        }
        if let Self::SeriesGroup(group) = self {
            return spec
                .panels
                .get(group.panel)
                .map(|panel| panel.group_members(group.group))
                .unwrap_or_default()
                .into_iter()
                .map(|rank| Self::Series(SeriesRef::new(group.panel, rank)))
                .collect();
        }
        if !matches!(self, Self::Graph | Self::Panel(_) | Self::Group(_)) {
            return vec![self];
        }
        let mut leaves = Vec::new();
        for (index, panel) in spec.panels.iter().enumerate() {
            if matches!(self, Self::Panel(i) | Self::Group(i) if i != index) {
                continue;
            }
            leaves.extend(
                panel
                    .series
                    .iter()
                    .enumerate()
                    .map(|(rank, _)| Self::Series(SeriesRef::new(index, rank))),
            );
            if matches!(self, Self::Group(_)) {
                continue;
            }
            if shown.scales {
                leaves.extend(Self::Axes(index).contents_shown(spec, shown));
            }
            if !shown.objects {
                continue;
            }
            leaves.extend(panel.annotations.iter().enumerate().map(|(rank, _)| {
                Self::Annotation(AnnotationRef {
                    panel: index,
                    index: rank,
                })
            }));
            leaves.extend(panel.shapes.iter().enumerate().map(|(rank, _)| {
                Self::Shape(ShapeRef {
                    panel: index,
                    index: rank,
                })
            }));
        }
        // The linked texts of the graph and of each layer concerned (#738).
        if shown.titles && !matches!(self, Self::Group(_)) {
            if self == Self::Graph && !spec.title.is_empty() {
                leaves.push(Self::Text(TextTarget::Title));
            }
            for index in 0..spec.panels.len() {
                if !matches!(self, Self::Panel(i) if i != index) {
                    leaves.extend(Self::Titles(index).contents_shown(spec, shown));
                }
            }
        }
        leaves
    }
    fn value(self, spec: &PlotSpec) -> Option<bool> {
        match self {
            Self::Series(t) => spec.series_at(t).map(|s| s.visible),
            Self::Text(t) => t.visible(spec),
            Self::Annotation(t) => t.get(spec).map(|a| a.visible),
            Self::Shape(t) => t.get(spec).map(|s| s.visible),
            Self::Axis(t) => t.shown(spec),
            Self::Graph
            | Self::Panel(_)
            | Self::Group(_)
            | Self::SeriesGroup(_)
            | Self::Axes(_)
            | Self::Titles(_) => None,
        }
    }
    /// Why an axis checkbox is disabled because another layer holds its side
    /// (#396): who holds it and what to do, from [`crate::cell_sides`].
    pub fn blocked_reason(self, spec: &PlotSpec) -> Option<String> {
        match self {
            Self::Axis(axis) => axis.side_use(spec).reason(),
            Self::Text(TextTarget::Legend { panel })
                if spec.figure_legend().is_some_and(|holder| holder != panel) =>
            {
                Some(crate::tr!("disabled-legend-in-figure-legend"))
            }
            _ => None,
        }
    }
    pub fn visibility(self, spec: &PlotSpec) -> Visibility {
        self.visibility_shown(spec, Shown::BASE)
    }
    /// State of the checkbox, from the displayed children only (#173).
    pub fn visibility_shown(self, spec: &PlotSpec, shown: Shown) -> Visibility {
        let values: Vec<bool> = self
            .contents_shown(spec, shown)
            .into_iter()
            .filter_map(|t| t.value(spec))
            .collect();
        let blocked = matches!(self, Self::Axis(axis) if axis.blocked(spec));
        Visibility {
            checked: !values.is_empty() && values.iter().all(|v| *v),
            mixed: values.iter().any(|v| *v) && values.iter().any(|v| !v),
            enabled: !values.is_empty() && !blocked,
        }
    }
    /// Stale target or identical value: no history entry.
    pub fn set(self, spec: &mut PlotSpec, visible: bool) -> bool {
        self.set_shown(spec, visible, Shown::BASE)
    }
    /// Like [`Self::set`], on the displayed children only (#173): a hidden
    /// text keeps its state.
    pub fn set_shown(self, spec: &mut PlotSpec, visible: bool, shown: Shown) -> bool {
        let mut changed = false;
        for leaf in self.contents_shown(spec, shown) {
            if leaf.value(spec).is_none_or(|value| value == visible) {
                continue;
            }
            changed = true;
            match leaf {
                Self::Series(t) => {
                    if let Some(s) = spec.series_at_mut(t) {
                        s.visible = visible;
                    }
                }
                Self::Text(t) => {
                    t.set_visible(spec, visible);
                }
                Self::Annotation(t) => {
                    if let Some(mut a) = t.get(spec).cloned() {
                        a.visible = visible;
                        t.set(spec, a);
                    }
                }
                Self::Shape(t) => {
                    if let Some(mut s) = t.get(spec).cloned() {
                        s.visible = visible;
                        t.set(spec, s);
                    }
                }
                Self::Axis(t) => t.set_shown(spec, visible),
                Self::Graph
                | Self::Panel(_)
                | Self::Group(_)
                | Self::SeriesGroup(_)
                | Self::Axes(_)
                | Self::Titles(_) => {}
            }
        }
        changed
    }
    pub fn exists(self, spec: &PlotSpec) -> bool {
        match self {
            Self::Graph => true,
            Self::Panel(i) | Self::Group(i) | Self::Axes(i) | Self::Titles(i) => {
                spec.panels.get(i).is_some()
            }
            Self::SeriesGroup(group) => spec
                .panels
                .get(group.panel)
                .is_some_and(|panel| !panel.group_members(group.group).is_empty()),
            _ => self.value(spec).is_some(),
        }
    }
    pub fn removable(self, spec: &PlotSpec) -> bool {
        if let Self::Panel(panel) = self {
            // A cell with its overlays, or an overlay alone (#357); never the last cell.
            return stokesforge_core::compose::can_remove_layer(spec, panel);
        }
        self.exists(spec)
            && matches!(
                self,
                Self::Series(_)
                    | Self::SeriesGroup(_)
                    | Self::Annotation(_)
                    | Self::Shape(_)
                    | Self::Text(
                        TextTarget::Title
                            | TextTarget::PanelTitle { .. }
                            | TextTarget::AxisTitle { .. }
                    )
            )
    }
}

impl VisibilityTarget {
    /// The same target after layers were deleted or came back (#357):
    /// `map[old]` is the new index of layer `old`. `None` if the target sat on
    /// a layer that is gone. The graph itself has no layer: unchanged.
    pub fn remap_panel(self, map: &[Option<usize>]) -> Option<Self> {
        use VisibilityTarget as T;
        let to = |panel: usize| map.get(panel).copied().flatten();
        Some(match self {
            T::Graph => T::Graph,
            T::Panel(p) => T::Panel(to(p)?),
            T::Group(p) => T::Group(to(p)?),
            T::Axes(p) => T::Axes(to(p)?),
            T::Titles(p) => T::Titles(to(p)?),
            T::SeriesGroup(g) => T::SeriesGroup(SeriesGroupRef {
                panel: to(g.panel)?,
                ..g
            }),
            T::Series(s) => T::Series(SeriesRef {
                panel: to(s.panel)?,
                ..s
            }),
            T::Annotation(a) => T::Annotation(AnnotationRef {
                panel: to(a.panel)?,
                ..a
            }),
            T::Shape(s) => T::Shape(ShapeRef {
                panel: to(s.panel)?,
                ..s
            }),
            T::Axis(a) => T::Axis(AxisRef {
                panel: to(a.panel)?,
                ..a
            }),
            T::Text(t) => T::Text(match t {
                TextTarget::Title => TextTarget::Title,
                TextTarget::PanelTitle { panel } => TextTarget::PanelTitle { panel: to(panel)? },
                TextTarget::AxisTitle { panel, side } => TextTarget::AxisTitle {
                    panel: to(panel)?,
                    side,
                },
                TextTarget::TickLabels { panel, side } => TextTarget::TickLabels {
                    panel: to(panel)?,
                    side,
                },
                TextTarget::Legend { panel } => TextTarget::Legend { panel: to(panel)? },
                TextTarget::ColorBar { panel } => TextTarget::ColorBar { panel: to(panel)? },
            }),
        })
    }
}

/// Rank addresses follow the content after a neighbor is deleted.
pub fn selection_after_remove(
    selected: Option<VisibilityTarget>,
    removed: VisibilityTarget,
) -> Option<VisibilityTarget> {
    use VisibilityTarget as T;
    let selected = selected?;
    if selected == removed {
        return None;
    }
    Some(match (selected, removed) {
        (T::Series(mut s), T::Series(r)) if s.panel == r.panel && s.index > r.index => {
            s.index -= 1;
            T::Series(s)
        }
        (T::Annotation(mut s), T::Annotation(r)) if s.panel == r.panel && s.index > r.index => {
            s.index -= 1;
            T::Annotation(s)
        }
        (T::Shape(mut s), T::Shape(r)) if s.panel == r.panel && s.index > r.index => {
            s.index -= 1;
            T::Shape(s)
        }
        _ => selected,
    })
}

/// Two series plot the same data: same columns and row, whatever their group
/// or colour (#705).
fn same_data(a: &stokesforge_plot::SeriesSpec, b: &stokesforge_plot::SeriesSpec) -> bool {
    (a.y, a.x, a.x_error, a.y_error, a.row) == (b.y, b.x, b.x_error, b.y_error, b.row)
}

/// Undo/redo can change ranks without going through the interface gesture.
/// Finding the exact content makes it possible to follow a permutation; a
/// style or text edit keeps the address when the number of contents stays the
/// same. With no match after a deletion, the selection is cleared.
pub fn selection_after_history(
    previous: &PlotSpec,
    next: &PlotSpec,
    selected: Option<VisibilityTarget>,
) -> Option<VisibilityTarget> {
    use VisibilityTarget as T;
    let selected = selected?;
    let remap = |old_index: usize,
                 old_len: usize,
                 same_at_index: bool,
                 matches: Vec<usize>,
                 by_data: Vec<usize>,
                 new_len: usize| {
        if same_at_index {
            Some(old_index)
        } else if matches.len() == 1 {
            matches.first().copied()
        } else if matches.is_empty() && by_data.len() == 1 {
            // The element itself changed (its group, its colour): its data
            // identity is what stays (#705).
            by_data.first().copied()
        } else if old_len == new_len && old_index < new_len {
            Some(old_index)
        } else {
            None
        }
    };
    match selected {
        T::Series(t) => {
            let old = previous.panels.get(t.panel)?;
            let new = next.panels.get(t.panel)?;
            let value = old.series.get(t.index)?;
            remap(
                t.index,
                old.series.len(),
                new.series.get(t.index) == Some(value),
                new.series
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| (s == value).then_some(i))
                    .collect(),
                new.series
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| same_data(s, value).then_some(i))
                    .collect(),
                new.series.len(),
            )
            .map(|index| T::Series(SeriesRef { index, ..t }))
        }
        T::Annotation(t) => {
            let old = previous.panels.get(t.panel)?;
            let new = next.panels.get(t.panel)?;
            let value = t.get(previous)?;
            remap(
                t.index,
                old.annotations.len(),
                new.annotations.get(t.index) == Some(value),
                new.annotations
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| (a == value).then_some(i))
                    .collect(),
                Vec::new(),
                new.annotations.len(),
            )
            .map(|index| T::Annotation(AnnotationRef { index, ..t }))
        }
        T::Shape(t) => {
            let old = previous.panels.get(t.panel)?;
            let new = next.panels.get(t.panel)?;
            let value = t.get(previous)?;
            remap(
                t.index,
                old.shapes.len(),
                new.shapes.get(t.index) == Some(value),
                new.shapes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| (a == value).then_some(i))
                    .collect(),
                Vec::new(),
                new.shapes.len(),
            )
            .map(|index| T::Shape(ShapeRef { index, ..t }))
        }
        _ => selected.exists(next).then_some(selected),
    }
}

#[derive(Debug, Clone)]
pub struct SeriesRow {
    pub target: SeriesRef,
    pub label: String,
    /// `label` is the grey fallback of an empty « Text from » row (#499).
    pub label_fallback: bool,
    pub spec: SeriesSpec,
    pub selected: bool,
    /// A column of the series comes from an out-of-date calculation and the
    /// graph wants the warning (#198).
    pub stale: bool,
}
#[derive(Debug, Clone, Copy)]
pub enum ObjectKind {
    Text,
    Shape(ShapeKind),
    Axis,
    /// A title, the legend or the colour bar (#738).
    Linked,
}
#[derive(Debug, Clone)]
pub struct ObjectRow {
    pub target: VisibilityTarget,
    pub label: String,
    pub kind: ObjectKind,
    pub selected: bool,
}
/// A series group listed under a layer (#197).
#[derive(Debug, Clone)]
pub struct GroupRow {
    pub target: SeriesGroupRef,
    /// The displayed name: the one given, otherwise "Group n".
    pub name: String,
    /// Ranks of the members in [`LayerRow::series`].
    pub members: Vec<usize>,
    pub selected: bool,
}
/// A slot of a layer's series list: the projection shared by the Object
/// Manager and the series window (#197).
#[derive(Debug, Clone)]
pub enum LayerSlot {
    /// Rank of a series outside any group in [`LayerRow::series`].
    Single(usize),
    Group(GroupRow),
}
#[derive(Debug, Clone)]
pub struct LayerRow {
    pub index: usize,
    /// The layer header is the chosen node (#737).
    pub selected: bool,
    /// The "Series" header is the chosen node (#737).
    pub series_selected: bool,
    /// The "Axes" header is the chosen node (#737).
    pub axes_selected: bool,
    pub series: Vec<SeriesRow>,
    /// The series arranged in slots: a lone series or a group and all its
    /// members (`PanelSpec::slots`).
    pub slots: Vec<LayerSlot>,
    /// The rows of the "Axes" group (#111); empty without the toggle.
    pub axes: Vec<ObjectRow>,
    /// The "Titles and Legend" category (#738); empty without the toggle.
    pub titles: Vec<ObjectRow>,
    /// A title, the legend or the colour bar of the layer is selected, listed
    /// or not: with the category unlisted the layer row lights up (#737).
    pub title_selected: bool,
    pub objects: Vec<ObjectRow>,
}
#[derive(Debug, Clone)]
pub struct ObjectTree {
    pub graph: NodeId,
    /// The "Graph Title" row, first row of the tree; `None` without a
    /// title or without the toggle.
    pub graph_title: Option<ObjectRow>,
    /// The linked text the tree was built with as selected, listed or not: the
    /// Delete key acts on it with its category collapsed or unlisted (#738).
    pub linked_selection: Option<VisibilityTarget>,
    pub layers: Vec<LayerRow>,
    /// Every selected target, the lead included (#705): filled by
    /// [`ObjectTree::mark`], empty for a selection of one. One kind and one
    /// layer at a time.
    pub set: Vec<VisibilityTarget>,
    /// The lead of that set: the target the single-target readers act on.
    pub lead: Option<VisibilityTarget>,
}

impl ObjectTree {
    /// Marks the targets of `set` as selected rows (the lead is already) and
    /// remembers the set and its lead, whatever their kind (#705).
    pub fn mark(&mut self, lead: VisibilityTarget, set: &[VisibilityTarget]) {
        self.lead = Some(lead);
        self.linked_selection = matches!(lead, VisibilityTarget::Text(_)).then_some(lead);
        if let Some(row) = &mut self.graph_title {
            row.selected |= set.contains(&row.target);
        }
        for layer in &mut self.layers {
            for row in &mut layer.series {
                row.selected |= set.contains(&VisibilityTarget::Series(row.target));
            }
            for row in layer.titles.iter_mut().chain(&mut layer.objects) {
                row.selected |= set.contains(&row.target);
            }
            for slot in &mut layer.slots {
                if let LayerSlot::Group(group) = slot {
                    group.selected |= set.contains(&VisibilityTarget::SeriesGroup(group.target));
                }
            }
        }
        self.set = set.to_vec();
    }

    /// The selected curves of the set, in the set's order (#705).
    pub fn series_set(&self) -> Vec<SeriesRef> {
        self.set
            .iter()
            .filter_map(|target| match target {
                VisibilityTarget::Series(series) => Some(*series),
                _ => None,
            })
            .collect()
    }
}

/// The history entry of the removal of `targets`: that of their common kind,
/// "Delete Object" when they differ (#705).
pub fn removal_kind(targets: &[VisibilityTarget]) -> stokesforge_commands::PlotEditKind {
    use stokesforge_commands::PlotEditKind as K;
    let kind = |target: &VisibilityTarget| match target {
        VisibilityTarget::Series(_) => K::RemoveSeries,
        VisibilityTarget::SeriesGroup(_) => K::RemoveGroup,
        VisibilityTarget::Annotation(_) => K::RemoveText,
        _ => K::RemoveObject,
    };
    match targets.split_first() {
        Some((first, rest)) if rest.iter().all(|t| kind(t) == kind(first)) => kind(first),
        _ => K::RemoveObject,
    }
}

/// Removes the contents `targets` from `spec` (#705): texts and shapes from the
/// highest index of their list down, series likewise, then the series groups
/// by id (a number never shifts). Layers, axes and the other targets are left
/// alone. False if nothing was removed.
pub fn remove_targets(spec: &mut PlotSpec, targets: &[VisibilityTarget]) -> bool {
    let mut changed = false;
    let mut annotations: Vec<AnnotationRef> = Vec::new();
    let mut shapes: Vec<ShapeRef> = Vec::new();
    let mut series: Vec<SeriesRef> = Vec::new();
    let mut groups: Vec<SeriesGroupRef> = Vec::new();
    for target in targets {
        match target {
            VisibilityTarget::Annotation(a) => annotations.push(*a),
            VisibilityTarget::Shape(s) => shapes.push(*s),
            VisibilityTarget::Series(s) => series.push(*s),
            VisibilityTarget::SeriesGroup(g) => groups.push(*g),
            _ => {}
        }
    }
    annotations.sort_by_key(|a| (a.panel, a.index));
    annotations.dedup();
    for target in annotations.iter().rev() {
        changed |= target.remove(spec);
    }
    shapes.sort_by_key(|s| (s.panel, s.index));
    shapes.dedup();
    for target in shapes.iter().rev() {
        changed |= target.remove(spec);
    }
    series.sort_by_key(|s| (s.panel, s.index));
    series.dedup();
    for target in series.iter().rev() {
        changed |= spec
            .panels
            .get_mut(target.panel)
            .is_some_and(|panel| panel.remove_series(target.index));
    }
    for target in &groups {
        changed |= spec
            .panels
            .get_mut(target.panel)
            .is_some_and(|panel| panel.remove_group(target.group));
    }
    changed
}

/// The name of an axis, by the side where it is displayed ([`side_key`]).
fn axis_label(panel: &stokesforge_plot::PanelSpec, side: AxisSide) -> String {
    crate::tr!(
        "plot-target-axis",
        side = side_key(panel.overlay.is_some(), side)
    )
}

/// The displayed name of a series group (#197): the one given to it, otherwise
/// "Group n". Everywhere a group carries a name (series list, Object Manager,
/// membership choice), it comes from here.
pub fn group_title(panel: &PanelSpec, group: u32) -> String {
    panel.group_label(group).map_or_else(
        || crate::tr!("curve-group-name", number = group),
        str::to_string,
    )
}

pub fn object_tree(tree: &Tree, graph: NodeId, selected: Option<SeriesRef>) -> Option<ObjectTree> {
    object_tree_with_selection(
        tree,
        graph,
        selected.map(VisibilityTarget::Series),
        Shown::BASE,
    )
}
/// `shown` says what the settings list: the linked texts (the graph title and
/// each layer's "Titles and Legend" category), the free objects ("Objects":
/// free texts and shapes) and the "Axes" group, one row per axis (all four,
/// including those hidden by default) (#111).
pub fn object_tree_with_selection(
    tree: &Tree,
    graph: NodeId,
    selected: Option<VisibilityTarget>,
    shown: Shown,
) -> Option<ObjectTree> {
    let spec = stokesforge_core::compose::current_plot_spec(tree, graph)?;
    Some(object_tree_of_spec(tree, graph, &spec, selected, shown))
}

/// [`object_tree_with_selection`] for a given spec: the preview of a drag and
/// drop in progress is painted without the model having changed.
pub fn object_tree_of_spec(
    tree: &Tree,
    graph: NodeId,
    spec: &PlotSpec,
    selected: Option<VisibilityTarget>,
    shown: Shown,
) -> ObjectTree {
    let linked_row = |text: TextTarget| {
        let target = VisibilityTarget::Text(text);
        ObjectRow {
            target,
            label: linked_label(spec, text),
            kind: ObjectKind::Linked,
            selected: selected == Some(target),
        }
    };
    ObjectTree {
        graph,
        set: Vec::new(),
        lead: None,
        linked_selection: selected.filter(|t| matches!(t, VisibilityTarget::Text(_))),
        graph_title: (shown.titles && !spec.title.is_empty())
            .then(|| linked_row(TextTarget::Title)),
        layers: spec
            .panels
            .iter()
            .enumerate()
            .map(|(index, panel)| {
                let mut objects: Vec<ObjectRow> = Vec::new();
                let axes: Vec<ObjectRow> = if !shown.scales {
                    Vec::new()
                } else {
                    axis_sides(panel)
                        .into_iter()
                        .map(|side| {
                            let target = VisibilityTarget::Axis(AxisRef { panel: index, side });
                            ObjectRow {
                                target,
                                label: axis_label(panel, side),
                                kind: ObjectKind::Axis,
                                selected: selected == Some(target),
                            }
                        })
                        .collect()
                };
                let free = if shown.objects {
                    panel.annotations.len()
                } else {
                    0
                };
                objects.extend(
                    panel
                        .annotations
                        .iter()
                        .take(free)
                        .enumerate()
                        .map(|(rank, a)| {
                            let target = VisibilityTarget::Annotation(AnnotationRef {
                                panel: index,
                                index: rank,
                            });
                            ObjectRow {
                                target,
                                label: a.text.clone(),
                                kind: ObjectKind::Text,
                                selected: selected == Some(target),
                            }
                        }),
                );
                let free = if shown.objects { panel.shapes.len() } else { 0 };
                objects.extend(panel.shapes.iter().take(free).enumerate().map(|(rank, s)| {
                    let target = VisibilityTarget::Shape(ShapeRef {
                        panel: index,
                        index: rank,
                    });
                    let label = match s.kind {
                        ShapeKind::Rectangle => crate::tr!("tool-rectangle"),
                        ShapeKind::Ellipse => crate::tr!("tool-ellipse"),
                        ShapeKind::Line => crate::tr!("tool-line"),
                        ShapeKind::Arrow => crate::tr!("tool-arrow"),
                    };
                    ObjectRow {
                        target,
                        label,
                        kind: ObjectKind::Shape(s.kind),
                        selected: selected == Some(target),
                    }
                }));
                LayerRow {
                    titles: if shown.titles {
                        linked_texts(spec, index)
                            .into_iter()
                            .map(linked_row)
                            .collect()
                    } else {
                        Vec::new()
                    },
                    title_selected: matches!(selected, Some(VisibilityTarget::Text(text))
                        if linked_texts(spec, index).contains(&text)),
                    index,
                    selected: selected == Some(VisibilityTarget::Panel(index)),
                    series_selected: selected == Some(VisibilityTarget::Group(index)),
                    axes_selected: selected == Some(VisibilityTarget::Axes(index)),
                    axes,
                    objects,
                    slots: panel
                        .slots()
                        .into_iter()
                        .map(|slot| match slot {
                            SeriesSlot::Single(rank) => LayerSlot::Single(rank),
                            SeriesSlot::Group { id, members } => {
                                let target = SeriesGroupRef::new(index, id);
                                LayerSlot::Group(GroupRow {
                                    target,
                                    name: group_title(panel, id),
                                    members,
                                    selected: selected
                                        == Some(VisibilityTarget::SeriesGroup(target)),
                                })
                            }
                        })
                        .collect(),
                    series: panel
                        .series
                        .iter()
                        .enumerate()
                        .map(|(rank, s)| {
                            let target = SeriesRef::new(index, rank);
                            let (label, label_fallback) = crate::state::series_list_entry(
                                tree,
                                s,
                                spec.legend_text_of(index),
                            );
                            SeriesRow {
                                target,
                                label,
                                label_fallback,
                                spec: s.clone(),
                                selected: selected == Some(VisibilityTarget::Series(target)),
                                stale: spec.stale_warning
                                    && stokesforge_core::resolve_series(tree, s).stale,
                            }
                        })
                        .collect(),
                }
            })
            .collect(),
    }
}

/// The pure decisions of the projection, without a window (came from `app.rs`
/// with #121; the end-to-end contract, undoable and persistent, is in
/// `tests/shell.rs`).
#[cfg(test)]
mod tests {
    use stokesforge_core::NodeId;
    use stokesforge_plot::{PlotSpec, SeriesRef, SeriesSpec};

    /// #357: a layer node is removable when another cell remains, or when it is
    /// an overlay; the last cell is not. Targets follow the layers that move.
    #[test]
    fn a_layer_is_removable_unless_it_is_the_last_cell_and_targets_follow_a_removal() {
        use crate::object_manager::VisibilityTarget as T;
        use stokesforge_plot::{OverlaySpec, PanelSpec, Panels};
        let one = PlotSpec::default();
        assert!(!T::Panel(0).removable(&one), "the last cell");
        assert!(!T::Panel(5).removable(&one), "no such layer");

        let base = PanelSpec::at(0, 0);
        let with_overlay = PlotSpec {
            panels: Panels::new(vec![
                base.clone(),
                PanelSpec::overlay_on(&base, OverlaySpec::TOP_X),
            ]),
            ..PlotSpec::default()
        };
        assert!(!T::Panel(0).removable(&with_overlay), "still one cell");
        assert!(T::Panel(1).removable(&with_overlay), "an overlay");

        let two = PlotSpec {
            panels: Panels::new(vec![PanelSpec::at(0, 0), PanelSpec::at(0, 1)]),
            ..PlotSpec::default()
        };
        assert!(T::Panel(0).removable(&two));
        assert!(T::Panel(1).removable(&two));

        // Layer 0 and its overlay (1) are removed from [0, 1, 2]: layer 2 becomes 0.
        let map = [None, None, Some(0)];
        let series = SeriesRef::new(2, 3);
        assert_eq!(
            T::Series(series).remap_panel(&map),
            Some(T::Series(SeriesRef::new(0, 3)))
        );
        assert_eq!(T::Series(SeriesRef::new(1, 0)).remap_panel(&map), None);
        assert_eq!(T::Graph.remap_panel(&map), Some(T::Graph));
    }

    /// #171: an overlaid layer lists only the axes it displays, named where
    /// they are displayed; the checkbox of its "Axes" group controls only
    /// those.
    /// #396: an overlay's hidden axis row is greyed, with the reason, while the
    /// ordinary layer displays its mirror on that side; the other way round the
    /// mirror row is greyed while the overlay draws its axis. Hiding the one
    /// that is displayed frees the other.
    #[test]
    fn a_displayed_mirror_and_an_overlay_axis_grey_each_other() {
        use crate::object_manager::{AxisRef, VisibilityTarget as T};
        use stokesforge_plot::{AxisSide, OverlaySpec, PanelSpec, Panels};
        let mut base = PanelSpec::at(0, 0);
        base.top.mirror = true;
        let mut overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(true, false));
        overlay.bottom.visible = false;
        let mut spec = PlotSpec {
            panels: Panels::new(vec![base, overlay]),
            ..PlotSpec::default()
        };
        let overlay_x = T::Axis(AxisRef {
            panel: 1,
            side: AxisSide::Bottom,
        });
        let mirror = T::Axis(AxisRef {
            panel: 0,
            side: AxisSide::Top,
        });
        assert!(!overlay_x.visibility(&spec).enabled, "mirror displayed");
        assert!(overlay_x.blocked_reason(&spec).is_some());
        assert!(mirror.visibility(&spec).enabled);
        // The overlay axis is drawn: the mirror row is the greyed one.
        spec.panels.get_mut(1).unwrap().bottom.visible = true;
        assert!(overlay_x.visibility(&spec).enabled);
        assert!(!mirror.visibility(&spec).enabled);
        assert!(mirror.blocked_reason(&spec).is_some());
        // Mirror off and axis hidden: both free.
        spec.panels.get_mut(1).unwrap().bottom.visible = false;
        spec.panels.get_mut(0).unwrap().top.mirror = false;
        assert!(overlay_x.visibility(&spec).enabled && mirror.visibility(&spec).enabled);
    }

    #[test]
    fn an_overlaid_layer_lists_its_axes_where_they_are_displayed() {
        use crate::object_manager::{axis_label, axis_sides, VisibilityTarget as T};
        use stokesforge_plot::{AxisSide, OverlaySpec, PanelSpec, Panels};
        let base = PanelSpec::at(0, 0);
        let both = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        let only_y = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        let linked = PanelSpec::overlay_on(&base, OverlaySpec::default());
        assert_eq!(axis_sides(&base), crate::object_manager::AXIS_SIDES);
        assert_eq!(axis_sides(&both), [AxisSide::Bottom, AxisSide::Left]);
        assert_eq!(axis_sides(&only_y), [AxisSide::Left]);
        assert!(axis_sides(&linked).is_empty());
        let (x, y) = (
            axis_label(&both, AxisSide::Bottom),
            axis_label(&both, AxisSide::Left),
        );
        assert_ne!(x, axis_label(&base, AxisSide::Bottom));
        assert_ne!(x, y);
        let spec = PlotSpec::empty("Test").with_panels(Panels::new(vec![base, both]));
        for (side, displayed) in [(AxisSide::Bottom, "top"), (AxisSide::Left, "right")] {
            assert_eq!(
                crate::object_manager::linked_label(
                    &spec,
                    stokesforge_plot::TextTarget::AxisTitle { panel: 1, side }
                ),
                crate::tr!("plot-target-axis-title", side = displayed)
            );
        }
        assert_eq!(T::Axes(0).contents(&spec).len(), 4);
        assert_eq!(T::Axes(1).contents(&spec).len(), 2);
    }
    /// #176: the top and right rows of an ordinary layer control the mirror;
    /// an overlaid layer that occupies the side disables the checkbox.
    #[test]
    fn the_top_and_right_checkboxes_control_the_mirrors() {
        use crate::object_manager::{AxisRef, VisibilityTarget as T};
        use stokesforge_plot::{AxisSide, OverlaySpec, PanelSpec, Panels};
        let base = PanelSpec::at(0, 0);
        let top = T::Axis(AxisRef {
            panel: 0,
            side: AxisSide::Top,
        });
        let right = T::Axis(AxisRef {
            panel: 0,
            side: AxisSide::Right,
        });
        let mut spec = PlotSpec::empty("Test").with_panels(Panels::new(vec![base.clone()]));
        assert!(!top.visibility(&spec).checked && top.visibility(&spec).enabled);
        assert!(top.set(&mut spec, true) && right.set(&mut spec, true));
        let panel = &spec.panels[0];
        assert!(panel.top.mirror && panel.right.mirror);
        assert!(!panel.top.visible, "the axis's visibility is not touched");
        assert!(panel.mirrors_top() && panel.mirrors_right());
        assert!(top.visibility(&spec).checked);
        // An overlaid layer with its own axes takes precedence: checkboxes disabled.
        let upper = PanelSpec::overlay_on(&base, OverlaySpec::new(true, false));
        spec.panels = Panels::new(vec![spec.panels[0].clone(), upper]);
        assert!(!top.visibility(&spec).enabled);
        assert!(right.visibility(&spec).enabled);
    }

    /// Listed axes ("Show Axes"): the layer's and the graph's checkboxes count
    /// and control them, like any displayed child; the plot group, for its
    /// part, has only its series.
    #[test]
    fn listed_axes_count_for_the_layer_and_the_graph() {
        use crate::object_manager::{Shown, VisibilityTarget as T};
        use stokesforge_plot::{PanelSpec, Panels};
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new(NodeId::from_raw(900)));
        let mut spec = PlotSpec::empty("T").with_panels(Panels::new(vec![base]));
        let axes = Shown {
            scales: true,
            ..Shown::BASE
        };
        // Series unchecked, axes checked: the layer and the graph are mixed.
        assert!(T::Group(0).set_shown(&mut spec, false, axes));
        assert!(T::Group(0).visibility_shown(&spec, axes).enabled);
        for parent in [T::Panel(0), T::Graph] {
            assert!(parent.visibility_shown(&spec, axes).mixed, "{parent:?}");
            assert!(!parent.visibility_shown(&spec, Shown::BASE).mixed);
        }
        // A click on the layer does not leave the axes alone checked.
        assert!(T::Panel(0).set_shown(&mut spec, false, axes));
        assert!(!spec.panels[0].bottom.visible && !spec.panels[0].left.visible);
        assert!(!T::Panel(0).visibility_shown(&spec, axes).mixed);
    }

    /// #173: a linked text is not listed without its toggle (#738); it does not
    /// make its parent
    /// indeterminate and a click on that parent does not toggle it.
    #[test]
    fn a_parent_only_accounts_for_displayed_children() {
        use crate::object_manager::{Shown, VisibilityTarget as T};
        use stokesforge_plot::{PanelSpec, Panels, TextTarget};
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new(NodeId::from_raw(900)));
        base.legend.visible = false;
        let mut spec = PlotSpec::empty("Test").with_panels(Panels::new(vec![base]));
        spec.title = String::new();
        let legend = T::Text(TextTarget::Legend { panel: 0 });
        assert_eq!(legend.value(&spec), Some(false));
        for parent in [T::Graph, T::Panel(0)] {
            let shown = parent.visibility_shown(&spec, Shown::BASE);
            assert!(shown.checked && !shown.mixed, "{parent:?}");
        }
        // Unchecking then rechecking the parent leaves the text in its state.
        assert!(T::Panel(0).set_shown(&mut spec, false, Shown::BASE));
        assert_eq!(legend.value(&spec), Some(false));
        assert!(T::Panel(0).set_shown(&mut spec, true, Shown::BASE));
        assert_eq!(legend.value(&spec), Some(false));
    }

    /// A layer with a title, a left axis title and a series, the bottom title
    /// left empty; the graph has a title.
    fn titled() -> (stokesforge_core::Project, NodeId, PlotSpec) {
        use stokesforge_plot::{PanelSpec, Panels};
        let mut layer = PanelSpec::at(0, 0);
        layer.title = "Layer".into();
        layer.bottom.label = String::new();
        layer.left.label = "Signal".into();
        layer.series.push(SeriesSpec::new(NodeId::from_raw(900)));
        let mut spec = PlotSpec::empty("T").with_panels(Panels::new(vec![layer]));
        spec.title = "Headline".into();
        let mut project = stokesforge_core::Project::new("Titles").unwrap();
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        (project, graph, spec)
    }

    /// #738: the graph title is a row under the graph; a layer lists its
    /// title, its non-empty axis titles and its legend, in that order. A hidden
    /// one is listed, unticked. Without the toggle, none is listed.
    #[test]
    fn linked_texts_are_listed_in_order_only_with_their_toggle() {
        use crate::object_manager::{object_tree_with_selection, Shown, VisibilityTarget as T};
        use stokesforge_plot::{AxisSide, TextTarget};
        let (mut project, graph, mut spec) = titled();
        let titles = Shown {
            titles: true,
            ..Shown::BASE
        };
        let targets = |project: &stokesforge_core::Project, shown| {
            let tree = object_tree_with_selection(project.tree(), graph, None, shown).unwrap();
            let graph_title = tree.graph_title.map(|row| row.target);
            let rows: Vec<_> = tree.layers[0].titles.iter().map(|row| row.target).collect();
            (graph_title, rows)
        };
        let expected = vec![
            T::Text(TextTarget::PanelTitle { panel: 0 }),
            T::Text(TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Left,
            }),
            T::Text(TextTarget::Legend { panel: 0 }),
        ];
        assert_eq!(
            targets(&project, titles),
            (Some(T::Text(TextTarget::Title)), expected.clone())
        );
        assert_eq!(targets(&project, Shown::BASE), (None, Vec::new()));
        spec.panels.get_mut(0).unwrap().legend.visible = false;
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let tree = object_tree_with_selection(project.tree(), graph, None, titles).unwrap();
        let legend = tree.layers[0].titles[2].target;
        assert_eq!(legend, expected[2]);
        assert!(!legend.visibility(&spec).checked);
        spec.panels.get_mut(0).unwrap().color_bar = Some(Default::default());
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let tree = object_tree_with_selection(project.tree(), graph, None, titles).unwrap();
        let rows: Vec<_> = tree.layers[0].titles.iter().map(|row| row.target).collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3], T::Text(TextTarget::ColorBar { panel: 0 }));
    }

    /// #738: a title row is marked by the selection it is built from and by
    /// [`ObjectTree::mark`].
    #[test]
    fn a_selected_linked_text_marks_its_row() {
        use crate::object_manager::{object_tree_with_selection, Shown, VisibilityTarget as T};
        use stokesforge_plot::TextTarget;
        let (project, graph, _) = titled();
        let shown = Shown {
            titles: true,
            ..Shown::BASE
        };
        let marked_rows = |tree: &crate::object_manager::ObjectTree| -> Vec<T> {
            tree.graph_title
                .iter()
                .chain(tree.layers.iter().flat_map(|layer| &layer.titles))
                .filter(|row| row.selected)
                .map(|row| row.target)
                .collect()
        };
        for text in [TextTarget::Title, TextTarget::Legend { panel: 0 }] {
            let target = T::Text(text);
            let built =
                object_tree_with_selection(project.tree(), graph, Some(target), shown).unwrap();
            assert_eq!(built.linked_selection, Some(target));
            assert_eq!(marked_rows(&built), [target]);
            let mut marked =
                object_tree_with_selection(project.tree(), graph, None, shown).unwrap();
            assert_eq!(marked_rows(&marked), []);
            marked.mark(target, &[target]);
            assert_eq!(marked_rows(&marked), [target]);
        }
    }

    #[test]
    fn deleting_a_neighbor_does_not_select_the_next_one() {
        use crate::object_manager::{selection_after_remove, VisibilityTarget as T};
        use stokesforge_plot::{AnnotationRef, ShapeRef};
        let a = AnnotationRef { panel: 1, index: 3 };
        let s = ShapeRef { panel: 1, index: 3 };
        for (selected, removed, expected) in [
            (
                T::Series(SeriesRef::new(1, 3)),
                T::Series(SeriesRef::new(1, 0)),
                Some(T::Series(SeriesRef::new(1, 2))),
            ),
            (
                T::Annotation(a),
                T::Annotation(AnnotationRef { index: 0, ..a }),
                Some(T::Annotation(AnnotationRef { index: 2, ..a })),
            ),
            (
                T::Shape(s),
                T::Shape(ShapeRef { index: 0, ..s }),
                Some(T::Shape(ShapeRef { index: 2, ..s })),
            ),
        ] {
            assert_eq!(selection_after_remove(Some(selected), removed), expected);
            assert_eq!(selection_after_remove(Some(selected), selected), None);
        }
    }

    #[test]
    fn undo_redo_follows_the_reordered_series_and_keeps_a_style_edit() {
        use crate::object_manager::{selection_after_history, VisibilityTarget as T};
        let mut before = PlotSpec::default();
        for name in ["A", "B", "C"] {
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = name.into();
            before.panels.get_mut(0).unwrap().series.push(series);
        }
        let mut after = before.clone();
        assert!(after
            .panels
            .get_mut(0)
            .unwrap()
            .place_series(0, None, 2)
            .is_some());
        assert_eq!(
            selection_after_history(&after, &before, Some(T::Series(SeriesRef::new(0, 2)))),
            Some(T::Series(SeriesRef::new(0, 0)))
        );
        assert_eq!(
            selection_after_history(&before, &after, Some(T::Series(SeriesRef::new(0, 0)))),
            Some(T::Series(SeriesRef::new(0, 2)))
        );
        let mut formatted = after.clone();
        formatted.panels.get_mut(0).unwrap().series[2].line.width = 4.0;
        assert_eq!(
            selection_after_history(&formatted, &after, Some(T::Series(SeriesRef::new(0, 2)))),
            Some(T::Series(SeriesRef::new(0, 2)))
        );
    }

    /// Undo of a drop that changed the series' group and colour: no exact
    /// match, so the data identity finds it (#705). Witness: remove the
    /// `by_data` branch, the selection lands on index 2.
    #[test]
    fn undo_finds_a_series_whose_group_and_colour_changed() {
        use crate::object_manager::{selection_after_history, VisibilityTarget as T};
        let mut before = PlotSpec::default();
        for n in [901, 902, 903] {
            before
                .panels
                .get_mut(0)
                .unwrap()
                .series
                .push(SeriesSpec::new(NodeId::from_raw(n)));
        }
        let mut moved = before.clone();
        let m = moved.panels.get_mut(0).unwrap();
        m.place_series(0, None, 2).unwrap();
        m.series[2].line.color = "#123456".into();
        m.series[2].group = Some(5);
        assert_eq!(
            selection_after_history(&moved, &before, Some(T::Series(SeriesRef::new(0, 2)))),
            Some(T::Series(SeriesRef::new(0, 0)))
        );
    }
}
