//! The pure decisions of drag and drop for series, groups and free objects
//! (Object Manager, series window).
//!
//! Same gesture as the list of copy formats (`reorder_list.rs`): the row
//! grabbed by its handle **changes place immediately** when the pointer hovers
//! another, with no guide line; on release, the list is already in its new
//! order. This module only says *where* the dragged element goes according to
//! the hovered row — the interface passes it the element (`DragItem`) and the
//! hover (`DropOver`), it returns the new state.
//!
//! Rules, all in [`step`]:
//! - **a series over a series**: in the same container (the group, or the
//!   lone series), it takes the place of the hovered row; coming from another
//!   container, it is inserted before the row if the pointer is in its upper
//!   half, after otherwise. Hovering a member of a group thus makes the series
//!   **enter** it; hovering a lone series makes it lone (**exit**);
//! - **a series over a group header**: upper half, it is placed alone just
//!   before the group; lower half, it becomes its first member;
//! - **a series over the end zone**: alone, at the very bottom of the list
//!   (the only possible exit from a group that ends the list);
//! - **a group** (grabbed by its header): it takes the place of the hovered
//!   slot, as a block;
//! - **a free object** (text, shape): it takes the place of the hovered
//!   object **of its category**; a text never goes among the shapes;
//! - **a block** (#705): a selected row grabbed with the selected ones of its
//!   kind (series, groups, texts or shapes, [`Block`]) moves alone during the
//!   gesture (the others stay in the data but are not drawn, the grabbed row
//!   carries "+N"), then gathers them all at the release, in
//!   list order, at the place the grabbed one would take alone
//!   ([`step_block`]); the release is one [`Drop`] with the others in `also`,
//!   replayed by [`replay`] so every selected element is followed.
//!
//! A move between layers does not exist: it would change the axes the data is
//! attached to. Axes are not reordered.

use stokesforge_plot::{PanelSpec, PlotSpec, SeriesGroupRef, SeriesRef, SeriesSlot};

use crate::object_manager::VisibilityTarget;

/// What the handle has grabbed. `origin` is the address at the start of the
/// gesture (that of the real spec), `current` that of the element in the
/// preview: the list reorders during the drag, so the element changes rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragItem {
    Series {
        panel: usize,
        origin: usize,
        current: usize,
    },
    Group {
        panel: usize,
        group: u32,
    },
    Text {
        panel: usize,
        origin: usize,
        current: usize,
    },
    Shape {
        panel: usize,
        origin: usize,
        current: usize,
    },
}

impl DragItem {
    /// The layer the element does not leave.
    pub fn panel(self) -> usize {
        match self {
            Self::Series { panel, .. }
            | Self::Group { panel, .. }
            | Self::Text { panel, .. }
            | Self::Shape { panel, .. } => panel,
        }
    }

    /// The grabbed element, as the preview shows it: the target to keep
    /// selected during the gesture.
    pub fn target(self) -> VisibilityTarget {
        use stokesforge_plot::{AnnotationRef, ShapeRef};
        match self {
            Self::Series { panel, current, .. } => {
                VisibilityTarget::Series(SeriesRef::new(panel, current))
            }
            Self::Group { panel, group } => {
                VisibilityTarget::SeriesGroup(SeriesGroupRef::new(panel, group))
            }
            Self::Text { panel, current, .. } => VisibilityTarget::Annotation(AnnotationRef {
                panel,
                index: current,
            }),
            Self::Shape { panel, current, .. } => VisibilityTarget::Shape(ShapeRef {
                panel,
                index: current,
            }),
        }
    }
}

/// What the pointer hovers during the drag. `after`: the pointer is in the
/// lower half of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropOver {
    Series {
        panel: usize,
        index: usize,
        after: bool,
    },
    Header {
        panel: usize,
        group: u32,
        after: bool,
    },
    /// The empty zone under the layer's last series.
    End {
        panel: usize,
    },
    Text {
        panel: usize,
        index: usize,
    },
    Shape {
        panel: usize,
        index: usize,
    },
}

impl DropOver {
    fn panel(self) -> usize {
        match self {
            Self::Series { panel, .. }
            | Self::Header { panel, .. }
            | Self::End { panel }
            | Self::Text { panel, .. }
            | Self::Shape { panel, .. } => panel,
        }
    }
}

/// The rank, among `slots`, of the slot that contains series `index`.
fn slot_rank(slots: &[SeriesSlot], index: usize) -> Option<usize> {
    slots.iter().position(|slot| slot.contains(index))
}

/// The rank of slot `rank` once series `dragged` is removed: its slot
/// disappears if it was alone in it, and shifts what follows.
fn rank_without(slots: &[SeriesSlot], dragged: usize, rank: usize) -> usize {
    let vanishes = slots.iter().position(|slot| match slot {
        SeriesSlot::Single(i) => *i == dragged,
        SeriesSlot::Group { members, .. } => members.as_slice() == [dragged],
    });
    match vanishes {
        Some(gone) if gone < rank => rank - 1,
        _ => rank,
    }
}

/// Where series `dragged` goes when the pointer hovers `over`: the container
/// (`None`: alone) and the rank in that container, counted with the series
/// removed.
fn series_destination(
    panel: &PanelSpec,
    dragged: usize,
    over: DropOver,
) -> Option<(Option<u32>, usize)> {
    let own = panel.series.get(dragged)?.group;
    let slots = panel.slots();
    match over {
        DropOver::Series { index, after, .. } => {
            if index == dragged {
                return None;
            }
            match panel.series.get(index)?.group {
                None => {
                    let rank = slot_rank(&slots, index)?;
                    Some(if own.is_none() {
                        (None, rank)
                    } else {
                        (
                            None,
                            rank_without(&slots, dragged, rank) + usize::from(after),
                        )
                    })
                }
                Some(group) => {
                    let place = panel
                        .group_members(group)
                        .iter()
                        .position(|member| *member == index)?;
                    Some(if own == Some(group) {
                        (Some(group), place)
                    } else {
                        (Some(group), place + usize::from(after))
                    })
                }
            }
        }
        DropOver::Header { group, after, .. } => {
            let rank = slots
                .iter()
                .position(|slot| matches!(slot, SeriesSlot::Group { id, .. } if *id == group))?;
            if !after {
                return Some((None, rank_without(&slots, dragged, rank)));
            }
            (own != Some(group)).then_some((Some(group), 0))
        }
        DropOver::End { .. } => Some((None, usize::MAX)),
        DropOver::Text { .. } | DropOver::Shape { .. } => None,
    }
}

/// Where group `group` goes when the pointer hovers `over`: the rank among
/// the slots, with the group removed.
fn group_destination(panel: &PanelSpec, group: u32, over: DropOver) -> Option<usize> {
    let slots = panel.slots();
    let own = slots
        .iter()
        .position(|slot| matches!(slot, SeriesSlot::Group { id, .. } if *id == group))?;
    let rank = match over {
        DropOver::Series { index, .. } => slot_rank(&slots, index)?,
        DropOver::Header { group: other, .. } => slots
            .iter()
            .position(|slot| matches!(slot, SeriesSlot::Group { id, .. } if *id == other))?,
        DropOver::End { .. } => return Some(usize::MAX),
        DropOver::Text { .. } | DropOver::Shape { .. } => return None,
    };
    (rank != own).then_some(rank)
}

/// Moves element `from` to rank `to` of a list of free objects.
fn shift<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= list.len() || to >= list.len() || from == to {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

/// The series dragged along with the grabbed one (#705), in list order: their
/// ranks at the start of the gesture (`origin`, those of the real spec) and in
/// the preview (`current`), side by side. Empty for a gesture on one element.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    pub origin: Vec<usize>,
    pub current: Vec<usize>,
}

impl Block {
    /// The companions of a grab: `origin` is also their current place.
    pub fn new(origin: Vec<usize>) -> Self {
        Self {
            current: origin.clone(),
            origin,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.origin.is_empty()
    }
}

/// [`step`] for a grabbed element that takes `block` along (#705): only the
/// grabbed element moves, the rows of the block stay at their own place (they
/// are not drawn until the release, and the grabbed row carries a "+N" badge).
/// The block is gathered at the release only ([`finish_block`], [`gather_block_panel`]).
/// Returns the grabbed element and the companions at their ranks in the
/// preview. The block holds series ranks, group numbers, text ranks or shape
/// ranks, following the grabbed element; a row of the block hovered does
/// nothing.
pub fn step_block(
    spec: &mut PlotSpec,
    item: DragItem,
    block: &Block,
    over: DropOver,
) -> Option<(DragItem, Block)> {
    if item.panel() != over.panel() {
        return None;
    }
    let panel = spec.panels.get_mut(item.panel())?;
    step_block_panel(panel, item, block, over)
}

/// True if the hovered row is one of the block: it stays where it is.
fn hovers_the_block(panel: &PanelSpec, item: DragItem, block: &Block, over: DropOver) -> bool {
    match (item, over) {
        (DragItem::Series { .. }, DropOver::Series { index, .. })
        | (DragItem::Text { .. }, DropOver::Text { index, .. })
        | (DragItem::Shape { .. }, DropOver::Shape { index, .. }) => block.current.contains(&index),
        (DragItem::Group { .. }, DropOver::Header { group, .. }) => {
            block.current.contains(&(group as usize))
        }
        (DragItem::Group { .. }, DropOver::Series { index, .. }) => panel
            .series
            .get(index)
            .and_then(|series| series.group)
            .is_some_and(|group| block.current.contains(&(group as usize))),
        _ => false,
    }
}

/// The new rank of the element at `rank` once the element at `from` was
/// moved to `to` ([`shift`]).
fn shifted_rank(from: usize, to: usize, rank: usize) -> usize {
    if rank == from {
        to
    } else if from < to && rank > from && rank <= to {
        rank - 1
    } else if to < from && rank >= to && rank < from {
        rank + 1
    } else {
        rank
    }
}

/// [`step_block`] on a single layer (the series window's draft), without a
/// layer check (#705).
pub fn step_block_panel(
    panel: &mut PanelSpec,
    item: DragItem,
    block: &Block,
    over: DropOver,
) -> Option<(DragItem, Block)> {
    if hovers_the_block(panel, item, block, over) {
        return None;
    }
    let (next, order) = step_panel(panel, item, over)?;
    let current = match (item, next) {
        (DragItem::Series { .. }, _) => block
            .current
            .iter()
            .map(|old| order.iter().position(|o| o == old))
            .collect::<Option<Vec<_>>>()?,
        (DragItem::Text { current: from, .. }, DragItem::Text { current: to, .. })
        | (DragItem::Shape { current: from, .. }, DragItem::Shape { current: to, .. }) => block
            .current
            .iter()
            .map(|rank| shifted_rank(from, to, *rank))
            .collect(),
        // A group keeps its number whatever its rank.
        _ => block.current.clone(),
    };
    Some((
        next,
        Block {
            origin: block.origin.clone(),
            current,
        },
    ))
}

/// The grabbed element and its block as they were when the row was grabbed
/// (#705): every row at its rank of the start, for a drag given up or a
/// release that gathers nothing.
pub fn at_origin(item: DragItem, block: &Block) -> (DragItem, Block) {
    let item = match item {
        DragItem::Series { panel, origin, .. } => DragItem::Series {
            panel,
            origin,
            current: origin,
        },
        DragItem::Text { panel, origin, .. } => DragItem::Text {
            panel,
            origin,
            current: origin,
        },
        DragItem::Shape { panel, origin, .. } => DragItem::Shape {
            panel,
            origin,
            current: origin,
        },
        group @ DragItem::Group { .. } => group,
    };
    (item, Block::new(block.origin.clone()))
}

/// The rows of the block, at their place in the preview: what the lists do not
/// draw during the gesture (#705).
pub fn block_targets(item: DragItem, block: &Block) -> Vec<VisibilityTarget> {
    use stokesforge_plot::{AnnotationRef, ShapeRef};
    let panel = item.panel();
    block
        .current
        .iter()
        .map(|rank| match item {
            DragItem::Series { .. } => VisibilityTarget::Series(SeriesRef::new(panel, *rank)),
            DragItem::Group { .. } => {
                VisibilityTarget::SeriesGroup(SeriesGroupRef::new(panel, *rank as u32))
            }
            DragItem::Text { .. } => VisibilityTarget::Annotation(AnnotationRef {
                panel,
                index: *rank,
            }),
            DragItem::Shape { .. } => VisibilityTarget::Shape(ShapeRef {
                panel,
                index: *rank,
            }),
        })
        .collect()
}

/// Where the block lands once released: the place of the grabbed element among
/// the rows that are not in the block, counted with the whole block removed.
enum Landing {
    Series { group: Option<u32>, position: usize },
    Groups { position: usize },
    Objects { index: usize },
}

fn landing(panel: &PanelSpec, item: DragItem, block: &Block) -> Option<Landing> {
    match item {
        DragItem::Series { current, .. } => {
            let moved: Vec<usize> = block.current.iter().copied().chain([current]).collect();
            let gone = |slot: &SeriesSlot| match slot {
                SeriesSlot::Single(i) => moved.contains(i),
                SeriesSlot::Group { members, .. } => members.iter().all(|m| moved.contains(m)),
            };
            let (group, rank) = panel.series_position(current)?;
            let position = match group {
                None => panel.slots()[..rank].iter().filter(|s| !gone(s)).count(),
                Some(id) => panel.group_members(id)[..rank]
                    .iter()
                    .filter(|m| !moved.contains(m))
                    .count(),
            };
            Some(Landing::Series { group, position })
        }
        DragItem::Group { group, .. } => {
            let slots = panel.slots();
            let own = slots
                .iter()
                .position(|slot| matches!(slot, SeriesSlot::Group { id, .. } if *id == group))?;
            let position = slots[..own]
                .iter()
                .filter(|slot| {
                    !matches!(slot, SeriesSlot::Group { id, .. }
                        if block.current.contains(&(*id as usize)))
                })
                .count();
            Some(Landing::Groups { position })
        }
        DragItem::Text { current, .. } | DragItem::Shape { current, .. } => {
            Some(Landing::Objects {
                index: (0..current)
                    .filter(|rank| !block.current.contains(rank))
                    .count(),
            })
        }
    }
}

/// The release of a block in the series window, whose draft the gesture edits
/// directly (#705): the block is gathered at the grabbed element's place
/// (`panel` holds the grabbed element alone at its final place), in the list
/// order of the start of the gesture (`base`, the draft as it was grabbed).
/// `panel` becomes the gathered draft. Returns the grabbed element and the
/// block at their new ranks, and the series order obtained from `base`
/// (`order[new rank] = old rank`). `None` if nothing moves.
pub fn gather_block_panel(
    panel: &mut PanelSpec,
    base: &PanelSpec,
    item: DragItem,
    block: &Block,
) -> Option<(DragItem, Block, Vec<usize>)> {
    match (item, landing(panel, item, block)?) {
        (
            DragItem::Series {
                panel: layer,
                origin,
                ..
            },
            Landing::Series { group, position },
        ) => {
            let mut all = block.origin.clone();
            all.push(origin);
            let mut gathered = base.clone();
            let order = gathered.place_series_block(&all, group, position)?;
            let rank = |old: usize| order.iter().position(|o| *o == old);
            let next = Block {
                origin: block.origin.clone(),
                current: block
                    .origin
                    .iter()
                    .map(|old| rank(*old))
                    .collect::<Option<Vec<_>>>()?,
            };
            *panel = gathered;
            Some((
                DragItem::Series {
                    panel: layer,
                    origin,
                    current: rank(origin)?,
                },
                next,
                order,
            ))
        }
        (DragItem::Group { group, .. }, Landing::Groups { position }) => {
            let mut all: Vec<u32> = block.current.iter().map(|id| *id as u32).collect();
            all.push(group);
            let mut gathered = base.clone();
            let order = gathered.place_groups_block(&all, position)?;
            *panel = gathered;
            Some((item, block.clone(), order))
        }
        _ => None,
    }
}

/// The order (`order[new rank] = old rank`) of a list of `len` elements once
/// the ranks `moved` (sorted) are gathered, in list order, at `position`,
/// counted with all of them removed.
fn gather_order(len: usize, moved: &[usize], position: usize) -> Vec<usize> {
    let mut rest: Vec<usize> = (0..len).filter(|rank| !moved.contains(rank)).collect();
    let at = position.min(rest.len());
    rest.splice(at..at, moved.iter().copied());
    rest
}

/// True if the groups `ids` of `panel` can all move one step (Move Up / Move
/// Down, Ctrl+Up / Ctrl+Down): nothing moves if one cannot. Shared by the
/// Object Manager (on the model) and the series window (on its draft).
pub fn groups_can_move(panel: &PanelSpec, ids: &[u32], up: bool) -> bool {
    panel.clone().move_groups_block(ids, up)
}

/// The groups of `panel` in the order their headers are listed (the order a
/// Shift range runs through), shared by the Object Manager and the series
/// window.
pub fn group_order(panel: &PanelSpec) -> Vec<u32> {
    panel
        .slots()
        .into_iter()
        .filter_map(|slot| match slot {
            SeriesSlot::Group { id, .. } => Some(id),
            SeriesSlot::Single(_) => None,
        })
        .collect()
}

/// Moves the series `sources` one step up or down together (#705): the series
/// move one by one in the order that keeps them from jumping over one another,
/// each as [`PanelSpec::move_series`] would. Nothing moves, and `None` is
/// returned, if one of them cannot. Returns the order obtained
/// (`order[new rank] = old rank`).
pub fn move_block(panel: &mut PanelSpec, sources: &[usize], up: bool) -> Option<Vec<usize>> {
    let mut sources = sources.to_vec();
    sources.sort_unstable();
    sources.dedup();
    if !up {
        sources.reverse();
    }
    if sources.is_empty() {
        return None;
    }
    let mut work = panel.clone();
    let mut order: Vec<usize> = (0..work.series.len()).collect();
    for source in sources {
        let from = order.iter().position(|old| *old == source)?;
        let to = work.move_series(from, up)?;
        let id = order.remove(from);
        order.insert(to, id);
    }
    *panel = work;
    Some(order)
}

/// Applies to `spec` what the hover `over` asks of the dragged element
/// `item`. Returns the element at its new place, `None` if nothing changes
/// (other layer, wrong category, element already there).
pub fn step(spec: &mut PlotSpec, item: DragItem, over: DropOver) -> Option<DragItem> {
    if item.panel() != over.panel() {
        return None;
    }
    let panel = spec.panels.get_mut(item.panel())?;
    step_panel(panel, item, over).map(|(item, _)| item)
}

/// [`step`] on a single layer (the series window's draft), without a layer
/// check. Also returns the resulting series order (`order[new rank] = old
/// rank`, empty for a free object), which makes it possible to follow a
/// selected series.
pub fn step_panel(
    panel: &mut PanelSpec,
    item: DragItem,
    over: DropOver,
) -> Option<(DragItem, Vec<usize>)> {
    match item {
        DragItem::Series {
            panel: p,
            origin,
            current,
        } => {
            let (group, position) = series_destination(panel, current, over)?;
            let order = panel.place_series(current, group, position)?;
            let current = order.iter().position(|old| *old == current)?;
            Some((
                DragItem::Series {
                    panel: p,
                    origin,
                    current,
                },
                order,
            ))
        }
        DragItem::Group { panel: p, group } => {
            let position = group_destination(panel, group, over)?;
            let order = panel.place_group(group, position)?;
            Some((DragItem::Group { panel: p, group }, order))
        }
        DragItem::Text {
            panel: p,
            origin,
            current,
        } => {
            let DropOver::Text { index, .. } = over else {
                return None;
            };
            shift(&mut panel.annotations, current, index).then_some((
                DragItem::Text {
                    panel: p,
                    origin,
                    current: index,
                },
                Vec::new(),
            ))
        }
        DragItem::Shape {
            panel: p,
            origin,
            current,
        } => {
            let DropOver::Shape { index, .. } = over else {
                return None;
            };
            shift(&mut panel.shapes, current, index).then_some((
                DragItem::Shape {
                    panel: p,
                    origin,
                    current: index,
                },
                Vec::new(),
            ))
        }
    }
}

/// Places the free object `target` (text or shape) at rank `index` of its
/// category, in its layer. False if the target is not a free object, does not
/// exist or does not move.
pub fn reorder_object(spec: &mut PlotSpec, target: VisibilityTarget, index: usize) -> bool {
    reorder_objects(spec, target, &[], index)
}

/// [`reorder_object`] for a block (#705): `also` are the other texts (or
/// shapes) of the layer, gathered with `target` in list order at rank `index`,
/// counted with all of them removed.
pub fn reorder_objects(
    spec: &mut PlotSpec,
    target: VisibilityTarget,
    also: &[usize],
    index: usize,
) -> bool {
    fn gather<T: Clone>(list: &mut Vec<T>, from: usize, also: &[usize], index: usize) -> bool {
        if also.is_empty() {
            return shift(list, from, index);
        }
        let mut all = also.to_vec();
        all.push(from);
        all.sort_unstable();
        all.dedup();
        if all.iter().any(|rank| *rank >= list.len()) {
            return false;
        }
        let order = gather_order(list.len(), &all, index);
        if order.iter().enumerate().all(|(new, old)| new == *old) {
            return false;
        }
        *list = order.iter().map(|old| list[*old].clone()).collect();
        true
    }
    match target {
        VisibilityTarget::Annotation(t) => spec
            .panels
            .get_mut(t.panel)
            .is_some_and(|panel| gather(&mut panel.annotations, t.index, also, index)),
        VisibilityTarget::Shape(t) => spec
            .panels
            .get_mut(t.panel)
            .is_some_and(|panel| gather(&mut panel.shapes, t.index, also, index)),
        _ => false,
    }
}

/// What the release asks of the model, deduced from the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drop {
    /// `source` is the grabbed series, `also` the others of the block in
    /// list order (#705); `position` is counted without any of them.
    Series {
        source: SeriesRef,
        also: Vec<usize>,
        group: Option<u32>,
        position: usize,
    },
    /// `group` is the grabbed group, `also` the other groups of the block
    /// (#705); `position` is the slot rank of the first of the block, counted
    /// without any of them.
    Group {
        group: SeriesGroupRef,
        also: Vec<u32>,
        position: usize,
    },
    /// `target` is the grabbed text or shape, `also` the others of the block
    /// in the same category (#705). `index` is the final rank of `target`
    /// alone, or the rank of the first of the block when there is one.
    Object {
        target: VisibilityTarget,
        also: Vec<usize>,
        index: usize,
    },
}

/// The single action of the release: `preview` is the spec as the gesture left
/// it, `item` the element at its final place. `None` if the preview changed
/// nothing compared with `base`.
pub fn finish(base: &PlotSpec, preview: &PlotSpec, item: DragItem) -> Option<Drop> {
    finish_alone(base, preview, item)
}

fn finish_alone(base: &PlotSpec, preview: &PlotSpec, item: DragItem) -> Option<Drop> {
    if preview == base {
        return None;
    }
    match item {
        DragItem::Series {
            panel,
            origin,
            current,
        } => {
            let (group, position) = preview.panels.get(panel)?.series_position(current)?;
            Some(Drop::Series {
                source: SeriesRef::new(panel, origin),
                also: Vec::new(),
                group,
                position,
            })
        }
        DragItem::Group { panel, group } => {
            let slots = preview.panels.get(panel)?.slots();
            let position = slots
                .iter()
                .position(|slot| matches!(slot, SeriesSlot::Group { id, .. } if *id == group))?;
            Some(Drop::Group {
                group: SeriesGroupRef::new(panel, group),
                also: Vec::new(),
                position,
            })
        }
        DragItem::Text {
            panel,
            origin,
            current,
        } => Some(Drop::Object {
            target: VisibilityTarget::Annotation(stokesforge_plot::AnnotationRef {
                panel,
                index: origin,
            }),
            also: Vec::new(),
            index: current,
        }),
        DragItem::Shape {
            panel,
            origin,
            current,
        } => Some(Drop::Object {
            target: VisibilityTarget::Shape(stokesforge_plot::ShapeRef {
                panel,
                index: origin,
            }),
            also: Vec::new(),
            index: current,
        }),
    }
}

/// [`finish`] for a gesture that took `block` along (#705): the preview holds
/// the grabbed element alone at its final place and the block at its own, so
/// the destination is the place of the grabbed element among the rows that are
/// not in the block. `None` if the gathering changes nothing.
pub fn finish_block(
    base: &PlotSpec,
    preview: &PlotSpec,
    item: DragItem,
    block: &Block,
) -> Option<Drop> {
    if block.is_empty() {
        return finish_alone(base, preview, item);
    }
    let landing = landing(preview.panels.get(item.panel())?, item, block)?;
    let drop = match (item, landing) {
        (DragItem::Series { panel, origin, .. }, Landing::Series { group, position }) => {
            Drop::Series {
                source: SeriesRef::new(panel, origin),
                also: block.origin.clone(),
                group,
                position,
            }
        }
        (DragItem::Group { panel, group }, Landing::Groups { position }) => Drop::Group {
            group: SeriesGroupRef::new(panel, group),
            also: block.origin.iter().map(|id| *id as u32).collect(),
            position,
        },
        (DragItem::Text { panel, origin, .. }, Landing::Objects { index }) => Drop::Object {
            target: VisibilityTarget::Annotation(stokesforge_plot::AnnotationRef {
                panel,
                index: origin,
            }),
            also: block.origin.clone(),
            index,
        },
        (DragItem::Shape { panel, origin, .. }, Landing::Objects { index }) => Drop::Object {
            target: VisibilityTarget::Shape(stokesforge_plot::ShapeRef {
                panel,
                index: origin,
            }),
            also: block.origin.clone(),
            index,
        },
        _ => return None,
    };
    replay(base, drop.clone()).map(|_| drop)
}

/// What a release did to the order of a list, replayed on a clone of the
/// spec before the drop (#705): `order[new rank] = old rank`, for the series
/// of a layer, its texts or its shapes. Every selected target is mapped through
/// it ([`Replay::map`]), the moved one and the others alike.
pub struct Replay {
    panel: usize,
    list: ReplayList,
    order: Vec<usize>,
    /// What the release moved, at its new place.
    pub moved: VisibilityTarget,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplayList {
    Series,
    Annotations,
    Shapes,
}

impl Replay {
    /// Where `target` is after the drop; `None` if it is not in the replayed
    /// list (it is then unchanged) or no longer exists.
    pub fn map(&self, target: VisibilityTarget) -> Option<VisibilityTarget> {
        let new_rank = |old: usize| self.order.iter().position(|o| *o == old);
        match target {
            VisibilityTarget::Series(t)
                if self.list == ReplayList::Series && t.panel == self.panel =>
            {
                Some(VisibilityTarget::Series(SeriesRef::new(
                    t.panel,
                    new_rank(t.index)?,
                )))
            }
            VisibilityTarget::Annotation(t)
                if self.list == ReplayList::Annotations && t.panel == self.panel =>
            {
                Some(VisibilityTarget::Annotation(
                    stokesforge_plot::AnnotationRef {
                        index: new_rank(t.index)?,
                        ..t
                    },
                ))
            }
            VisibilityTarget::Shape(t)
                if self.list == ReplayList::Shapes && t.panel == self.panel =>
            {
                Some(VisibilityTarget::Shape(stokesforge_plot::ShapeRef {
                    index: new_rank(t.index)?,
                    ..t
                }))
            }
            other => Some(other),
        }
    }
}

/// Replays `drop` on a clone of `previous`: the order it gives and the moved
/// element at its new place. `None` if the drop changes nothing.
pub fn replay(previous: &PlotSpec, drop: Drop) -> Option<Replay> {
    match drop {
        Drop::Series {
            source,
            also,
            group,
            position,
        } => {
            let mut panel = previous.panels.get(source.panel)?.clone();
            let order = if also.is_empty() {
                panel.place_series(source.index, group, position)?
            } else {
                let mut all = also.clone();
                all.push(source.index);
                panel.place_series_block(&all, group, position)?
            };
            let index = order.iter().position(|old| *old == source.index)?;
            Some(Replay {
                panel: source.panel,
                list: ReplayList::Series,
                order,
                moved: VisibilityTarget::Series(SeriesRef::new(source.panel, index)),
            })
        }
        Drop::Group {
            group,
            also,
            position,
        } => {
            let mut panel = previous.panels.get(group.panel)?.clone();
            let order = if also.is_empty() {
                panel.place_group(group.group, position)?
            } else {
                let mut all = also.clone();
                all.push(group.group);
                panel.place_groups_block(&all, position)?
            };
            Some(Replay {
                panel: group.panel,
                list: ReplayList::Series,
                order,
                moved: VisibilityTarget::SeriesGroup(group),
            })
        }
        Drop::Object {
            target,
            also,
            index,
        } => {
            let (panel, list, len, from) = match target {
                VisibilityTarget::Annotation(t) => (
                    t.panel,
                    ReplayList::Annotations,
                    previous.panels.get(t.panel)?.annotations.len(),
                    t.index,
                ),
                VisibilityTarget::Shape(t) => (
                    t.panel,
                    ReplayList::Shapes,
                    previous.panels.get(t.panel)?.shapes.len(),
                    t.index,
                ),
                _ => return None,
            };
            let mut order: Vec<usize> = (0..len).collect();
            let rank = if also.is_empty() {
                shift(&mut order, from, index).then_some(())?;
                index
            } else {
                let mut all = also.clone();
                all.push(from);
                all.sort_unstable();
                all.dedup();
                order = gather_order(len, &all, index);
                (order != (0..len).collect::<Vec<_>>()).then_some(())?;
                order.iter().position(|old| *old == from)?
            };
            let moved = match target {
                VisibilityTarget::Annotation(t) => {
                    VisibilityTarget::Annotation(stokesforge_plot::AnnotationRef {
                        index: rank,
                        ..t
                    })
                }
                VisibilityTarget::Shape(t) => {
                    VisibilityTarget::Shape(stokesforge_plot::ShapeRef { index: rank, ..t })
                }
                other => other,
            };
            Some(Replay {
                panel,
                list,
                order,
                moved,
            })
        }
    }
}

/// The element a release moved, at its new place: what the selection must
/// designate after the drop (#705). `None` if the drop changes nothing.
pub fn moved_target(previous: &PlotSpec, drop: Drop) -> Option<VisibilityTarget> {
    replay(previous, drop).map(|replay| replay.moved)
}

/// What a one-step move of the series `sources` (`up`) does to the order of
/// the layer's series, the first of them being the lead (#705): the exact
/// final ranks, since two identical series cannot be told apart by content.
/// `None` if one of them cannot move.
pub fn replay_step(
    previous: &PlotSpec,
    panel: usize,
    lead: usize,
    sources: &[usize],
    up: bool,
) -> Option<Replay> {
    let mut layer = previous.panels.get(panel)?.clone();
    let mut all = sources.to_vec();
    all.push(lead);
    let order = move_block(&mut layer, &all, up)?;
    let index = order.iter().position(|old| *old == lead)?;
    Some(Replay {
        panel,
        list: ReplayList::Series,
        order,
        moved: VisibilityTarget::Series(SeriesRef::new(panel, index)),
    })
}

/// What bringing the shapes `lead` and `also` of a layer to the front (or the
/// back) does to the order of its shapes (#705): the exact new ranks, the
/// relative order kept. `None` if they are already there.
pub fn replay_shapes_stack(
    previous: &PlotSpec,
    panel: usize,
    lead: usize,
    also: &[usize],
    front: bool,
) -> Option<Replay> {
    let len = previous.panels.get(panel)?.shapes.len();
    let mut all = also.to_vec();
    all.push(lead);
    all.sort_unstable();
    all.dedup();
    let order = gather_order(len, &all, if front { usize::MAX } else { 0 });
    if order.iter().enumerate().all(|(new, old)| new == *old) {
        return None;
    }
    let index = order.iter().position(|old| *old == lead)?;
    Some(Replay {
        panel,
        list: ReplayList::Shapes,
        order,
        moved: VisibilityTarget::Shape(stokesforge_plot::ShapeRef { panel, index }),
    })
}

/// The order (`order[new rank] = old rank`) a move of series groups gave,
/// read from the layer before and after: a group keeps its members, the lone
/// series keep their relative order.
fn slots_order(before: &PanelSpec, after: &PanelSpec) -> Option<Vec<usize>> {
    let old = before.slots();
    let mut singles = old.iter().filter_map(|slot| match slot {
        SeriesSlot::Single(i) => Some(*i),
        _ => None,
    });
    let mut order = Vec::with_capacity(before.series.len());
    for slot in after.slots() {
        match slot {
            SeriesSlot::Single(_) => order.push(singles.next()?),
            SeriesSlot::Group { id, .. } => {
                order.extend(old.iter().find_map(|slot| match slot {
                    SeriesSlot::Group { id: other, members } if *other == id => {
                        Some(members.clone())
                    }
                    _ => None,
                })?);
            }
        }
    }
    (order.len() == before.series.len()).then_some(order)
}

/// What a one-step move of the series groups `groups` (`up`) does to the order
/// of the layer's series, `lead` being the one the selection leads with
/// (#705): the exact final ranks. `None` if one of them cannot move.
pub fn replay_groups_step(
    previous: &PlotSpec,
    panel: usize,
    lead: u32,
    groups: &[u32],
    up: bool,
) -> Option<Replay> {
    let before = previous.panels.get(panel)?;
    let mut layer = before.clone();
    let mut all = groups.to_vec();
    all.push(lead);
    if !layer.move_groups_block(&all, up) {
        return None;
    }
    Some(Replay {
        panel,
        list: ReplayList::Series,
        order: slots_order(before, &layer)?,
        moved: VisibilityTarget::SeriesGroup(SeriesGroupRef::new(panel, lead)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::NodeId;
    use stokesforge_plot::{AnnotationSpec, Panels, SeriesSpec};

    /// A, [B C], D, [E F] — columns 1 to 6.
    fn spec() -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(1))]);
        panel.push_series_batch(vec![
            SeriesSpec::new(NodeId::from_raw(2)),
            SeriesSpec::new(NodeId::from_raw(3)),
        ]);
        panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(4))]);
        panel.push_series_batch(vec![
            SeriesSpec::new(NodeId::from_raw(5)),
            SeriesSpec::new(NodeId::from_raw(6)),
        ]);
        PlotSpec::empty("Test").with_panels(Panels::new(vec![panel]))
    }

    fn columns(spec: &PlotSpec) -> Vec<u64> {
        spec.panels[0].series.iter().map(|s| s.y.raw()).collect()
    }

    fn series_item(index: usize) -> DragItem {
        DragItem::Series {
            panel: 0,
            origin: index,
            current: index,
        }
    }

    fn over_series(index: usize, after: bool) -> DropOver {
        DropOver::Series {
            panel: 0,
            index,
            after,
        }
    }

    #[test]
    fn two_lone_series_swap_when_they_touch() {
        let mut spec = spec();
        // A hovers D: A takes D's rank among the slots.
        let item = step(&mut spec, series_item(0), over_series(3, false)).unwrap();
        assert_eq!(columns(&spec), [2, 3, 4, 1, 5, 6]);
        assert_eq!(
            item,
            DragItem::Series {
                panel: 0,
                origin: 0,
                current: 3
            }
        );
        // Then it moves back up by hovering D (now above).
        let item = step(&mut spec, item, over_series(2, false)).unwrap();
        assert_eq!(columns(&spec), [2, 3, 1, 4, 5, 6]);
        assert_eq!(
            item.target(),
            VisibilityTarget::Series(SeriesRef::new(0, 2))
        );
    }

    #[test]
    fn hovering_a_member_enters_the_group_depending_on_the_half() {
        // D over B, upper half: D enters before B.
        let mut upper = spec();
        step(&mut upper, series_item(3), over_series(1, false)).unwrap();
        assert_eq!(columns(&upper), [1, 4, 2, 3, 5, 6]);
        assert_eq!(upper.panels[0].series[1].group, Some(1));
        // D over C, lower half: D enters after C.
        let mut lower = spec();
        step(&mut lower, series_item(3), over_series(2, true)).unwrap();
        assert_eq!(columns(&lower), [1, 2, 3, 4, 5, 6]);
        assert_eq!(lower.panels[0].series[3].group, Some(1));
    }

    #[test]
    fn hovering_a_lone_series_leaves_the_group() {
        let mut spec = spec();
        // B (group 1) over A, upper half: B moves to the head alone.
        step(&mut spec, series_item(1), over_series(0, false)).unwrap();
        assert_eq!(columns(&spec), [2, 1, 3, 4, 5, 6]);
        assert_eq!(spec.panels[0].series[0].group, None);
        assert_eq!(spec.panels[0].group_members(1), [2]);
    }

    #[test]
    fn a_group_header_splits_into_two_halves() {
        let header_over = |after| DropOver::Header {
            panel: 0,
            group: 2,
            after,
        };
        // Upper half: D is placed alone just before group 2 (it is already there).
        assert!(step(&mut spec(), series_item(3), header_over(false)).is_none());
        // A, upper half: A moves just before group 2.
        let mut spec = spec();
        step(&mut spec, series_item(0), header_over(false)).unwrap();
        assert_eq!(columns(&spec), [2, 3, 4, 1, 5, 6]);
        assert_eq!(spec.panels[0].series[3].group, None);
        // Lower half: A becomes the first member.
        let mut spec = self::spec();
        step(&mut spec, series_item(0), header_over(true)).unwrap();
        assert_eq!(columns(&spec), [2, 3, 4, 1, 5, 6]);
        assert_eq!(spec.panels[0].group_members(2), [3, 4, 5]);
    }

    #[test]
    fn the_end_zone_is_the_exit_of_a_group_that_ends_the_list() {
        let mut spec = spec();
        // F leaves group 2, which ends the list.
        let item = step(&mut spec, series_item(5), DropOver::End { panel: 0 }).unwrap();
        assert_eq!(columns(&spec), [1, 2, 3, 4, 5, 6]);
        assert_eq!(spec.panels[0].series[5].group, None);
        assert_eq!(
            item,
            DragItem::Series {
                panel: 0,
                origin: 5,
                current: 5
            }
        );
        // Already alone at the end of the list: nothing moves.
        assert!(step(&mut spec, item, DropOver::End { panel: 0 }).is_none());
    }

    #[test]
    fn a_group_moves_as_a_block_onto_the_hovered_slot() {
        let mut spec = spec();
        let group = DragItem::Group { panel: 0, group: 2 };
        step(&mut spec, group, over_series(0, false)).unwrap();
        assert_eq!(columns(&spec), [5, 6, 1, 2, 3, 4]);
        // Hovering one of its own members does nothing.
        assert!(step(&mut spec, group, over_series(0, true)).is_none());
        // The end zone sends it back to the bottom.
        step(&mut spec, group, DropOver::End { panel: 0 }).unwrap();
        assert_eq!(columns(&spec), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn never_from_one_layer_to_another_nor_from_one_category_to_another() {
        let mut spec = spec();
        let elsewhere = DropOver::Series {
            panel: 1,
            index: 0,
            after: false,
        };
        assert!(step(&mut spec, series_item(0), elsewhere).is_none());
        assert!(step(
            &mut spec,
            series_item(0),
            DropOver::Text { panel: 0, index: 0 }
        )
        .is_none());
        let text = DragItem::Text {
            panel: 0,
            origin: 0,
            current: 0,
        };
        assert!(step(&mut spec, text, DropOver::Shape { panel: 0, index: 0 }).is_none());
        assert!(step(&mut spec, text, over_series(1, false)).is_none());
    }

    #[test]
    fn free_objects_keep_their_category() {
        use stokesforge_plot::{AnnotationSpec, ShapeKind, ShapeSpec};
        let mut spec = spec();
        let panel = spec.panels.get_mut(0).unwrap();
        for label in ["a", "b", "c"] {
            panel.annotations.push(AnnotationSpec::new(label, 0.0, 0.0));
        }
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Line, 0.0, 0.0, 1.0, 1.0));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Arrow, 0.0, 0.0, 1.0, 1.0));
        let text = DragItem::Text {
            panel: 0,
            origin: 0,
            current: 0,
        };
        let item = step(&mut spec, text, DropOver::Text { panel: 0, index: 2 }).unwrap();
        let order: Vec<_> = spec.panels[0]
            .annotations
            .iter()
            .map(|a| a.text.as_str())
            .collect();
        assert_eq!(order, ["b", "c", "a"]);
        assert_eq!(spec.panels[0].shapes.len(), 2, "the shapes did not move");
        let drop = finish(&self::spec_with(&spec), &spec, item);
        assert!(
            matches!(drop, Some(Drop::Object { index: 2, .. })),
            "{drop:?}"
        );
    }

    /// The spec from before the gesture: the free objects of `spec` in their
    /// original order (a, b, c).
    fn spec_with(after: &PlotSpec) -> PlotSpec {
        let mut before = after.clone();
        before
            .panels
            .get_mut(0)
            .unwrap()
            .annotations
            .rotate_right(1);
        before
    }

    #[test]
    fn the_release_boils_down_to_one_destination() {
        let base = spec();
        let mut preview = base.clone();
        let item = step(&mut preview, series_item(3), over_series(1, false)).unwrap();
        let drop = finish(&base, &preview, item).unwrap();
        assert_eq!(
            drop,
            Drop::Series {
                source: SeriesRef::new(0, 3),
                also: Vec::new(),
                group: Some(1),
                position: 0
            }
        );
        // Replayed on the real spec, the destination gives the preview back.
        let mut replayed = base.clone();
        let (group, position) = match drop {
            Drop::Series {
                group, position, ..
            } => (group, position),
            _ => unreachable!(),
        };
        replayed
            .panels
            .get_mut(0)
            .unwrap()
            .place_series(3, group, position)
            .unwrap();
        assert_eq!(replayed, preview);
        // With no change, nothing to ask.
        assert!(finish(&base, &base, item).is_none());
    }

    #[test]
    fn reorder_object_rejects_what_is_not_a_free_object() {
        let mut spec = spec();
        assert!(!reorder_object(
            &mut spec,
            VisibilityTarget::Series(SeriesRef::new(0, 0)),
            1
        ));
        assert!(!reorder_object(&mut spec, VisibilityTarget::Panel(0), 0));
    }

    /// A gradient group [A B C] (columns 11-13): placing B last recolours it
    /// and changes its group rank; the selection lands on the exact rank.
    #[test]
    fn a_series_placed_in_a_gradient_group_is_found_at_its_new_rank() {
        let mut panel = PanelSpec::at(0, 0);
        panel.push_series_batch(
            (11..=13)
                .map(|n| SeriesSpec::new(NodeId::from_raw(n)))
                .collect(),
        );
        let group = panel.series[0].group.unwrap();
        assert!(panel.set_group_gradient(group, &["#ff0000", "#0000ff"]));
        let before = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
        let target = moved_target(
            &before,
            Drop::Series {
                source: SeriesRef::new(0, 1),
                also: Vec::new(),
                group: Some(group),
                position: 2,
            },
        );
        assert_eq!(target, Some(VisibilityTarget::Series(SeriesRef::new(0, 2))));
    }

    /// A single series dropped into a group: found at its rank in the group.
    #[test]
    fn a_single_series_dropped_into_a_group_is_found_at_its_new_rank() {
        let before = spec();
        let group = before.panels[0].series[1].group.unwrap();
        let drop = Drop::Series {
            source: SeriesRef::new(0, 0),
            also: Vec::new(),
            group: Some(group),
            position: 1,
        };
        let mut after = before.clone();
        after
            .panels
            .get_mut(0)
            .unwrap()
            .place_series(0, Some(group), 1)
            .unwrap();
        let Some(VisibilityTarget::Series(found)) = moved_target(&before, drop) else {
            panic!("a series target");
        };
        assert_eq!(after.panels[0].series[found.index].y.raw(), 1);
    }

    #[test]
    fn a_placed_group_keeps_its_reference() {
        let before = spec();
        let group = SeriesGroupRef::new(0, before.panels[0].series[1].group.unwrap());
        let target = moved_target(
            &before,
            Drop::Group {
                group,
                also: Vec::new(),
                position: 3,
            },
        );
        assert_eq!(target, Some(VisibilityTarget::SeriesGroup(group)));
    }

    /// Two identical texts: only the replayed move says which one moved.
    #[test]
    fn two_identical_texts_reordered_give_the_new_index() {
        let mut panel = PanelSpec::at(0, 0);
        for _ in 0..2 {
            panel
                .annotations
                .push(AnnotationSpec::new("same", 0.0, 0.0));
        }
        let before = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
        let t = stokesforge_plot::AnnotationRef { panel: 0, index: 0 };
        let target = moved_target(
            &before,
            Drop::Object {
                target: VisibilityTarget::Annotation(t),
                also: Vec::new(),
                index: 1,
            },
        );
        assert_eq!(
            target,
            Some(VisibilityTarget::Annotation(
                stokesforge_plot::AnnotationRef { panel: 0, index: 1 }
            ))
        );
    }

    /// Two identical series: a one-step move gives the exact final rank.
    #[test]
    fn a_step_move_of_two_identical_series_gives_the_exact_rank() {
        let mut panel = PanelSpec::at(0, 0);
        for _ in 0..2 {
            panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(7))]);
        }
        let before = PlotSpec::empty("T").with_panels(Panels::new(vec![panel]));
        let replay = replay_step(&before, 0, 0, &[], false).unwrap();
        assert_eq!(replay.moved, VisibilityTarget::Series(SeriesRef::new(0, 1)));
    }

    /// Five lone series 0..4 (columns 20..24), one layer.
    fn lone_series(count: usize) -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        for n in 0..count {
            panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(20 + n as u64))]);
        }
        PlotSpec::empty("T").with_panels(Panels::new(vec![panel]))
    }

    fn y_order(spec: &PlotSpec) -> Vec<u64> {
        spec.panels[0].series.iter().map(|s| s.y.raw()).collect()
    }

    // Witness: `step_panel` replaced by a gathering placement of the block:
    // the companion leaves the top during the drag.
    #[test]
    fn a_block_step_moves_only_the_grabbed_series() {
        let base = lone_series(5);
        let mut preview = base.clone();
        let block = Block::new(vec![0]);
        let (item, block) =
            step_block(&mut preview, series_item(4), &block, over_series(3, false)).unwrap();
        // 4 lands before the hovered series 3; 0 stays at the top.
        assert_eq!(y_order(&preview), vec![20, 21, 22, 24, 23]);
        assert_eq!(
            item,
            DragItem::Series {
                panel: 0,
                origin: 4,
                current: 3
            }
        );
        assert_eq!(block.current, vec![0]);
        assert_eq!(block.origin, vec![0]);
        // The companions are followed through the shifts of the grabbed one.
        let mut preview = base.clone();
        let (_, block) = step_block(
            &mut preview,
            series_item(0),
            &Block::new(vec![2]),
            over_series(4, true),
        )
        .unwrap();
        assert_eq!(y_order(&preview), vec![21, 22, 23, 24, 20]);
        assert_eq!(block.current, vec![1], "series 2 is now at rank 1");
    }

    // Witness: `block_targets` built from `block.origin`: the dimmed rows are
    // the ranks of the start, not those of the preview.
    #[test]
    fn the_rows_of_the_block_are_listed_at_their_preview_ranks() {
        let mut preview = lone_series(5);
        let (item, block) = step_block(
            &mut preview,
            series_item(0),
            &Block::new(vec![2, 3]),
            over_series(4, true),
        )
        .unwrap();
        assert_eq!(block.origin, vec![2, 3]);
        assert_eq!(
            block_targets(item, &block),
            vec![
                VisibilityTarget::Series(SeriesRef::new(0, 1)),
                VisibilityTarget::Series(SeriesRef::new(0, 2)),
            ]
        );
    }

    // Witness: `landing` counting the block's own rows before the grabbed
    // series: the block is gathered one rank too far.
    #[test]
    fn the_release_gathers_the_block_at_the_place_of_the_grabbed_series() {
        let base = lone_series(5);
        let mut preview = base.clone();
        let (item, block) = step_block(
            &mut preview,
            series_item(1),
            &Block::new(vec![3]),
            over_series(0, false),
        )
        .unwrap();
        assert_eq!(y_order(&preview), vec![21, 20, 22, 23, 24]);
        let drop = finish_block(&base, &preview, item, &block).unwrap();
        let replay = replay(&base, drop).unwrap();
        let at = |index| VisibilityTarget::Series(SeriesRef::new(0, index));
        // Order after the gathering: 1, 3, 0, 2, 4.
        assert_eq!(replay.map(at(1)), Some(at(0)));
        assert_eq!(replay.map(at(3)), Some(at(1)));
        assert_eq!(replay.map(at(0)), Some(at(2)));
        // The same gathering applied to the draft of the series window.
        let mut draft = preview.panels[0].clone();
        let (item, block, order) =
            gather_block_panel(&mut draft, &base.panels[0], item, &block).unwrap();
        assert_eq!(order, vec![1, 3, 0, 2, 4]);
        assert_eq!(
            draft.series.iter().map(|s| s.y.raw()).collect::<Vec<_>>(),
            vec![21, 23, 20, 22, 24]
        );
        assert_eq!(
            item,
            DragItem::Series {
                panel: 0,
                origin: 1,
                current: 0
            }
        );
        assert_eq!(block.current, vec![1]);
    }

    // Witness: `gather_block_panel` gathering from the draft instead of `base`:
    // the block comes out in the order the grabbed series left it in (C, A),
    // not the order it had at the start (A, C).
    #[test]
    fn the_release_keeps_the_order_the_block_had_at_the_start() {
        let base = lone_series(5);
        let mut preview = base.clone();
        let (item, block) = step_block(
            &mut preview,
            series_item(0),
            &Block::new(vec![2]),
            over_series(4, false),
        )
        .unwrap();
        let mut draft = preview.panels[0].clone();
        gather_block_panel(&mut draft, &base.panels[0], item, &block).unwrap();
        // A (0) and C (2) land at the place of A (after B, D, E), A first.
        assert_eq!(
            draft.series.iter().map(|s| s.y.raw()).collect::<Vec<_>>(),
            vec![21, 23, 24, 20, 22]
        );
    }

    // Witness: `gather_block_panel` gathering from `panel` and `block.current` instead
    // of `base` and `block.origin`: the order the series window computes no longer matches the one
    // the Object Manager replays. Curves 1, 2, 4, 6 (ranks 0, 1, 3, 5)
    // selected, the grabbed one (rank 0, 1 or 3) dropped on the end of the
    // list: the block comes out in list order whichever row was grabbed (#705).
    #[test]
    fn a_block_dropped_on_the_end_keeps_its_list_order_whichever_row_is_grabbed() {
        for grabbed in [0, 1, 3] {
            let base = lone_series(6);
            let block_of =
                |all: &[usize]| Block::new(all.iter().copied().filter(|r| *r != grabbed).collect());
            let mut preview = base.clone();
            let (item, block) = step_block(
                &mut preview,
                series_item(grabbed),
                &block_of(&[0, 1, 3, 5]),
                DropOver::End { panel: 0 },
            )
            .unwrap();
            let want = vec![2, 4, 0, 1, 3, 5];
            let drop = finish_block(&base, &preview, item, &block).unwrap();
            let mut replayed = base.panels[0].clone();
            let Drop::Series {
                source,
                also,
                group,
                position,
            } = drop
            else {
                panic!("a series drop");
            };
            let mut all = also.clone();
            all.push(source.index);
            let order = replayed.place_series_block(&all, group, position).unwrap();
            assert_eq!(order, want, "the Object Manager gathers, grabbed {grabbed}");
            let mut draft = preview.panels[0].clone();
            let (_, _, order) =
                gather_block_panel(&mut draft, &base.panels[0], item, &block).unwrap();
            assert_eq!(order, want, "the series window gathers, grabbed {grabbed}");
        }
    }

    // Witness: `finish_block` giving `block.current` instead of `block.origin`
    // as `also` of the series drop: after a drag that crossed other rows, with
    // and without series groups, the replayed block no longer comes out in
    // list order (#705).
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn a_block_dragged_across_rows_gathers_in_list_order() {
        let patterns: [&[std::ops::Range<usize>]; 5] =
            [&[], &[0..6], &[0..3], &[0..3, 3..6], &[1..3, 4..6]];
        for grouped in patterns {
            let mut layer = lone_series(6).panels[0].clone();
            let groups: Vec<u32> = grouped
                .iter()
                .map(|range| {
                    layer
                        .group_series(&range.clone().collect::<Vec<_>>())
                        .unwrap()
                })
                .collect();
            let base = PlotSpec::empty("T").with_panels(Panels::new(vec![layer]));
            let mut overs: Vec<DropOver> = (0..6)
                .flat_map(|i| [over_series(i, false), over_series(i, true)])
                .chain([DropOver::End { panel: 0 }])
                .collect();
            for group in groups {
                overs.extend([false, true].map(|after| DropOver::Header {
                    panel: 0,
                    group,
                    after,
                }));
            }
            for grabbed in [0, 1, 3] {
                // Every path of two hovers: a pointer that stays still over a
                // list that reorders under it hovers other rows.
                let count = overs.len();
                for path in 0..count.pow(2) {
                    let hovers = (0..2).map(|k| overs[path / count.pow(k) % count]);
                    let all = [0, 1, 3, 5];
                    let mut preview = base.clone();
                    let mut item = series_item(grabbed);
                    let mut block =
                        Block::new(all.iter().copied().filter(|r| *r != grabbed).collect());
                    for over in hovers.clone() {
                        if let Some((i, b)) = step_block(&mut preview, item, &block, over) {
                            (item, block) = (i, b);
                        }
                    }
                    let Some(Drop::Series {
                        source,
                        also,
                        group,
                        position,
                    }) = finish_block(&base, &preview, item, &block)
                    else {
                        continue;
                    };
                    let mut placed = base.panels[0].clone();
                    let mut moved = also.clone();
                    moved.push(source.index);
                    let order = placed.place_series_block(&moved, group, position).unwrap();
                    let selected: Vec<usize> = order
                        .iter()
                        .copied()
                        .filter(|old| all.contains(old))
                        .collect();
                    assert_eq!(
                        selected,
                        all,
                        "{grouped:?} grouped, grabbed {grabbed}, over {:?}: {order:?}",
                        hovers.collect::<Vec<_>>()
                    );
                }
            }
        }
    }

    // Witness: the `replay` check of `finish_block` removed: a drop that
    // changes nothing is asked of the model.
    #[test]
    fn a_block_dropped_where_it_gathers_nothing_asks_for_nothing() {
        let base = lone_series(5);
        let item = series_item(1);
        let block = Block::new(vec![2]);
        assert!(finish_block(&base, &base, item, &block).is_none());
    }

    // Witness: the hovered series looked up among the slots **before** the
    // block is removed: the block jumps over itself.
    #[test]
    fn hovering_a_series_of_the_block_does_nothing() {
        let mut preview = lone_series(5);
        let block = Block::new(vec![1]);
        assert!(step_block(&mut preview, series_item(0), &block, over_series(1, false)).is_none());
    }

    // Witness: `block.current.iter().copied().fold(current, usize::min)`
    // replaced by `current`: the destination is read from the lead, one rank
    // too far, and the replay no longer gives the preview.
    #[test]
    fn the_release_of_a_block_is_one_destination_that_replays_to_the_preview() {
        let base = lone_series(5);
        let mut preview = base.clone();
        let block = Block::new(vec![0]);
        let (item, block) =
            step_block(&mut preview, series_item(4), &block, over_series(1, false)).unwrap();
        let drop = finish_block(&base, &preview, item, &block).unwrap();
        let Drop::Series {
            also,
            group,
            position,
            ..
        } = drop.clone()
        else {
            panic!("a series drop");
        };
        assert_eq!(also, vec![0]);
        let mut replayed = base.clone();
        replayed
            .panels
            .get_mut(0)
            .unwrap()
            .place_series_block(&[0, 4], group, position)
            .unwrap();
        assert_eq!(replayed, preview);
        // Every selected series is followed through the replay.
        let replay = replay(&base, drop).unwrap();
        assert_eq!(
            replay.map(VisibilityTarget::Series(SeriesRef::new(3, 0))),
            Some(VisibilityTarget::Series(SeriesRef::new(3, 0))),
            "another layer is left alone"
        );
        let at = |index| VisibilityTarget::Series(SeriesRef::new(0, index));
        assert_eq!(replay.map(at(0)), Some(at(0)));
        assert_eq!(replay.map(at(4)), Some(at(1)));
        assert_eq!(replay.map(at(2)), Some(at(3)));
    }

    // Witness: the ascending order used for a downward move: the first series
    // jumps over the second and the two swap.
    #[test]
    fn a_block_moves_one_step_without_its_members_jumping_over_each_other() {
        let mut panel = lone_series(5).panels[0].clone();
        let order = move_block(&mut panel, &[1, 2], true).unwrap();
        assert_eq!(order, vec![1, 2, 0, 3, 4]);
        let order = move_block(&mut panel, &[0, 1], false).unwrap();
        assert_eq!(order, vec![2, 0, 1, 3, 4]);
    }

    // Witness: the all-or-nothing check removed: the series that can move
    // does, and the block is torn.
    #[test]
    fn a_block_that_touches_the_boundary_does_not_move() {
        let mut panel = lone_series(4).panels[0].clone();
        let before = panel.clone();
        assert!(move_block(&mut panel, &[0, 2], true).is_none());
        assert_eq!(panel, before);
        assert!(move_block(&mut panel, &[1, 3], false).is_none());
    }

    /// Three texts [t0 t1 t2] with a block: the grabbed t2 and its companion
    /// t0 land before the hovered t1, in list order.
    fn three_texts() -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        for name in ["t0", "t1", "t2"] {
            panel.annotations.push(AnnotationSpec::new(name, 0.0, 0.0));
        }
        PlotSpec::empty("T").with_panels(Panels::new(vec![panel]))
    }

    fn text_ref(index: usize) -> VisibilityTarget {
        VisibilityTarget::Annotation(stokesforge_plot::AnnotationRef { panel: 0, index })
    }

    // Witness: `also` dropped in the `Drop::Object` of `finish_block`: the
    // replay moves t2 alone and `map(0)` is 1 instead of 0.
    #[test]
    fn a_block_of_texts_is_gathered_and_every_member_is_followed() {
        let base = three_texts();
        let mut preview = base.clone();
        let item = DragItem::Text {
            panel: 0,
            origin: 2,
            current: 2,
        };
        let (item, block) = step_block(
            &mut preview,
            item,
            &Block::new(vec![0]),
            DropOver::Text { panel: 0, index: 1 },
        )
        .unwrap();
        let names: Vec<_> = preview.panels[0]
            .annotations
            .iter()
            .map(|a| a.text.as_str())
            .collect();
        assert_eq!(names, ["t0", "t2", "t1"]);
        assert_eq!(
            item,
            DragItem::Text {
                panel: 0,
                origin: 2,
                current: 1
            }
        );
        assert_eq!(block.current, vec![0]);
        let drop = finish_block(&base, &preview, item, &block).unwrap();
        assert_eq!(
            drop,
            Drop::Object {
                target: text_ref(2),
                also: vec![0],
                index: 0
            }
        );
        let replay = replay(&base, drop.clone()).unwrap();
        assert_eq!(replay.moved, text_ref(1));
        assert_eq!(replay.map(text_ref(0)), Some(text_ref(0)));
        assert_eq!(replay.map(text_ref(2)), Some(text_ref(1)));
        assert_eq!(replay.map(text_ref(1)), Some(text_ref(2)));
        // The one action gives the preview.
        let mut done = base.clone();
        let Drop::Object {
            target,
            also,
            index,
        } = drop
        else {
            unreachable!()
        };
        assert!(reorder_objects(&mut done, target, &also, index));
        assert_eq!(done, preview);
    }

    /// Hovering a text of the block moves nothing.
    #[test]
    fn hovering_a_text_of_the_block_does_nothing() {
        let mut preview = three_texts();
        let item = DragItem::Text {
            panel: 0,
            origin: 2,
            current: 2,
        };
        assert!(step_block(
            &mut preview,
            item,
            &Block::new(vec![0]),
            DropOver::Text { panel: 0, index: 0 },
        )
        .is_none());
    }

    /// G1 [1 2], A 3, G2 [4 5], B 6, G3 [7 8]: columns 1 to 8.
    fn three_groups() -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        let column = |n: u64| SeriesSpec::new(NodeId::from_raw(n));
        panel.push_series_batch(vec![column(1), column(2)]);
        panel.push_series_batch(vec![column(3)]);
        panel.push_series_batch(vec![column(4), column(5)]);
        panel.push_series_batch(vec![column(6)]);
        panel.push_series_batch(vec![column(7), column(8)]);
        PlotSpec::empty("T").with_panels(Panels::new(vec![panel]))
    }

    fn group_ids(spec: &PlotSpec) -> Vec<u32> {
        spec.panels[0]
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                SeriesSlot::Group { id, .. } => Some(*id),
                _ => None,
            })
            .collect()
    }

    // Witness: the Group arm of `step_block_panel` removed (or left in
    // `step_block` only): the draft of the series window gets `None`, and the
    // panel is not reordered.
    #[test]
    fn step_block_panel_places_a_block_of_groups_like_step_block() {
        let base = three_groups();
        let ids = group_ids(&base);
        let (g1, g3) = (ids[0], ids[2]);
        let item = DragItem::Group {
            panel: 0,
            group: g1,
        };
        let block = Block::new(vec![g3 as usize]);
        let over = DropOver::End { panel: 0 };
        let mut spec = base.clone();
        let through_spec = step_block(&mut spec, item, &block, over);
        let mut panel = base.panels[0].clone();
        let through_panel = step_block_panel(&mut panel, item, &block, over);
        assert!(through_panel.is_some());
        assert_eq!(through_panel, through_spec);
        assert_eq!(panel, spec.panels[0]);
        // Only the grabbed group moved; the other waits for the release.
        assert_eq!(group_order(&panel), vec![ids[1], g3, g1]);
    }

    // Witness: `move_groups_block` replaced by `true`: the first group "can"
    // go up and the last one down.
    #[test]
    fn groups_can_move_refuses_a_step_that_one_group_cannot_take() {
        let base = three_groups();
        let ids = group_ids(&base);
        let panel = &base.panels[0];
        assert_eq!(group_order(panel), ids);
        assert!(!groups_can_move(panel, &[ids[0]], true));
        assert!(!groups_can_move(panel, &[ids[0], ids[1]], true));
        assert!(groups_can_move(panel, &[ids[0], ids[1]], false));
        assert!(!groups_can_move(panel, &[ids[1], ids[2]], false));
        assert!(groups_can_move(panel, &[ids[1], ids[2]], true));
    }

    // Witness: `also` dropped in the `Drop::Group` of `finish_block`: only
    // the grabbed group is replayed, the companion stays where it was.
    #[test]
    fn a_block_of_groups_dropped_at_the_end_is_one_replayable_destination() {
        let base = three_groups();
        let ids = group_ids(&base);
        let (g1, g3) = (ids[0], ids[2]);
        let mut preview = base.clone();
        let item = DragItem::Group {
            panel: 0,
            group: g1,
        };
        let (item, block) = step_block(
            &mut preview,
            item,
            &Block::new(vec![g3 as usize]),
            DropOver::End { panel: 0 },
        )
        .unwrap();
        // During the gesture only G1 moved: G3 stays where it was.
        assert_eq!(group_ids(&preview), vec![ids[1], g3, g1]);
        let drop = finish_block(&base, &preview, item, &block).unwrap();
        let Drop::Group { also, .. } = &drop else {
            panic!("a group drop");
        };
        assert_eq!(also, &vec![g3]);
        let mut replayed = base.clone();
        let Drop::Group {
            group,
            also,
            position,
        } = drop.clone()
        else {
            unreachable!()
        };
        let mut all = also;
        all.push(group.group);
        replayed
            .panels
            .get_mut(0)
            .unwrap()
            .place_groups_block(&all, position)
            .unwrap();
        // The release gathers G3 with G1: G2 and the lone series come first.
        assert_eq!(group_ids(&replayed), vec![ids[1], g1, g3]);
        // The series of both groups follow, the others are shifted.
        let replay = replay(&base, drop).unwrap();
        let at = |index| VisibilityTarget::Series(SeriesRef::new(0, index));
        assert_eq!(replay.map(at(0)), Some(at(4)), "G1's first series");
        assert_eq!(replay.map(at(6)), Some(at(6)), "G3's first series");
        assert_eq!(replay.map(at(3)), Some(at(1)), "G2 moves up");
        assert_eq!(replay.map(at(2)), Some(at(0)), "the lone series A");
    }

    /// Two groups move one step down together, and the replay gives the exact
    /// new rank of the lead.
    #[test]
    fn a_step_of_a_block_of_groups_gives_the_exact_ranks() {
        let base = three_groups();
        let ids = group_ids(&base);
        let replay = replay_groups_step(&base, 0, ids[0], &[ids[2]], true);
        assert!(replay.is_none(), "G1 is at the top: nothing moves");
        let replay = replay_groups_step(&base, 0, ids[1], &[ids[2]], true).unwrap();
        // G2 swaps with A, G3 with B: G2's first series is now rank 2.
        let at = |index| VisibilityTarget::Series(SeriesRef::new(0, index));
        assert_eq!(replay.map(at(3)), Some(at(2)));
        assert_eq!(replay.map(at(6)), Some(at(5)));
        assert_eq!(replay.map(at(2)), Some(at(4)), "the lone series A");
        assert_eq!(
            replay.moved,
            VisibilityTarget::SeriesGroup(SeriesGroupRef::new(0, ids[1]))
        );
    }
}
