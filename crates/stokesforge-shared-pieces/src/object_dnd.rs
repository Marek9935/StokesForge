//! Drag and drop of series, groups and free objects, on the interface side:
//! the state of the gesture in progress, shared by the Object Manager and the
//! series window (`curve_settings.rs`).
//!
//! The decision — where the item goes according to the hovered row — is pure
//! and lives in `stokesforge_app_state::object_drag`. Here: remember what is
//! grabbed, read where the pointer is, and, for the Object Manager, hold the
//! **preview**.
//!
//! The Object Manager reads the snapshot's spec, which only a command can
//! change; but the gesture reorders the list on every hovered row. It
//! therefore paints a preview spec (`Live::preview`), cloned from the real spec
//! at the first move, and asks for **one** action only on release (one history
//! entry per gesture), computed by `object_drag::finish`. The series window
//! works on a draft: it edits it directly.
//!
//! Only one drag at a time: a single slot, owned by the shell and lent to the
//! Object Manager and to the series window as a parameter (no egui memory).
//! The state is read only while a drag payload exists, and the shell empties
//! the slot at the start of each root pass when none exists
//! ([`forget_abandoned`], #701): Escape or a release outside the window leave
//! nothing for a later row drag elsewhere to pick up. After the release the
//! shell follows every selected item through the replayed drop
//! (`object_drag::Replay::map`) and selects the moved item at its new place
//! (#705). A selected row grabbed with others of its kind takes them along
//! (`Live::block`): curves, series groups, texts or shapes, one category at a
//! time. One preview, one action with the other ranks (or group numbers) in
//! `also`: `PlaceSeries`, `PlaceSeriesGroup` or `ReorderObject`.

use std::cell::RefCell;

use stokesforge_core::NodeId;
use stokesforge_plot::{PanelSpec, PlotSpec};

use stokesforge_app_state::object_drag::{self, Block, DragItem, Drop, DropOver};
use stokesforge_app_state::state::Action;
use stokesforge_widgets::reorder_list::dragging;

/// The drag in progress.
#[derive(Clone)]
pub struct Live {
    /// The Object Manager's graph; `None` for the series window.
    pub graph: Option<NodeId>,
    /// The grabbed item, at its current place.
    pub item: DragItem,
    /// The selected elements of the same kind dragged along with the grabbed
    /// one (#705): series ranks, group numbers, text ranks or shape ranks;
    /// empty for a gesture on one element.
    pub block: Block,
    /// The spec as the gesture left it (Object Manager), absent until
    /// something has moved.
    pub preview: Option<PlotSpec>,
    /// The series window's draft as it was when the row was grabbed with a
    /// block: the block gathers from it at the release, in the list order of
    /// the start of the gesture (#705). `None` for the Object Manager.
    pub base: Option<PanelSpec>,
    /// The drag was given up (Escape, a release outside the window) with a
    /// draft to put back: the series window does it, then empties the slot.
    pub given_up: bool,
}

/// The handle has just been grabbed.
pub fn begin(slot: &mut Option<Live>, graph: Option<NodeId>, item: DragItem) {
    begin_block(slot, graph, item, Block::default());
}

/// A series has just been grabbed that takes `block`, the other selected
/// series of its layer, along (#705).
pub fn begin_block(slot: &mut Option<Live>, graph: Option<NodeId>, item: DragItem, block: Block) {
    *slot = Some(Live {
        graph,
        item,
        block,
        preview: None,
        base: None,
        given_up: false,
    });
}

/// [`begin_block`] in the series window: `base` is the draft as it is grabbed.
pub fn begin_block_in_draft(
    slot: &mut Option<Live>,
    item: DragItem,
    block: Block,
    base: &PanelSpec,
) {
    begin_block(slot, None, item, block);
    if let Some(live) = slot.as_mut() {
        live.base = Some(base.clone());
    }
}

/// The drag in progress, if any.
pub fn live(ctx: &egui::Context, slot: &Option<Live>) -> Option<Live> {
    if !dragging(ctx) {
        return None;
    }
    slot.clone()
}

/// Empties the slot when no row drag payload exists any more (Escape, a
/// release outside the window): called by the shell once per root pass.
///
/// The series window edits its draft during a block drag: such a drag given up
/// is kept one pass more, marked `given_up`, so that the window puts its draft
/// back from `base` (it empties the slot itself, #705); the slot is emptied at
/// the next pass whatever happens. A release the window handled left no `base`.
pub fn forget_abandoned(ctx: &egui::Context, slot: &mut Option<Live>) {
    if dragging(ctx) {
        return;
    }
    match slot {
        Some(live)
            if !live.given_up
                && live.graph.is_none()
                && !live.block.is_empty()
                && live.base.is_some() =>
        {
            live.given_up = true;
            ctx.request_repaint();
        }
        _ => *slot = None,
    }
}

/// The dragged item changes place (series window).
pub fn set_item(ctx: &egui::Context, slot: &mut Option<Live>, item: DragItem) {
    if let Some(live) = live(ctx, slot) {
        *slot = Some(Live { item, ..live });
    }
}

/// The release happens on this frame.
pub fn released(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.pointer.any_released())
}

/// The pointer is in the lower half of `rect`.
pub fn pointer_after(ui: &egui::Ui, rect: egui::Rect) -> bool {
    ui.input(|input| input.pointer.interact_pos())
        .is_some_and(|pos| pos.y > rect.center().y)
}

/// The first row hovered in the frame: the one that decides the move, as in
/// the copy formats list.
#[derive(Default)]
pub struct Hover(RefCell<Option<DropOver>>);

impl Hover {
    pub fn offer(&self, over: DropOver) {
        let mut slot = self.0.borrow_mut();
        if slot.is_none() {
            *slot = Some(over);
        }
    }

    pub fn take(&self) -> Option<DropOver> {
        self.0.borrow_mut().take()
    }
}

/// End of the Object Manager's frame: applies the hover to the preview, and on
/// release returns the gesture's single action. `base` is the real spec.
pub fn end_of_frame(
    ctx: &egui::Context,
    slot: &mut Option<Live>,
    graph: NodeId,
    base: &PlotSpec,
    hover: Option<DropOver>,
    actions: &mut Vec<Action>,
) {
    let Some(mut live) = live(ctx, slot).filter(|live| live.graph == Some(graph)) else {
        return;
    };
    if released(ctx) {
        let drop = live
            .preview
            .as_ref()
            .and_then(|preview| object_drag::finish_block(base, preview, live.item, &live.block));
        if let Some(drop) = drop {
            actions.push(action_of(graph, drop));
        }
        *slot = None;
        return;
    }
    let Some(over) = hover else {
        return;
    };
    let mut working = live.preview.clone().unwrap_or_else(|| base.clone());
    let stepped = if live.block.is_empty() {
        object_drag::step(&mut working, live.item, over).map(|item| (item, live.block.clone()))
    } else {
        object_drag::step_block(&mut working, live.item, &live.block, over)
    };
    if let Some((item, block)) = stepped {
        live.item = item;
        live.block = block;
        live.preview = Some(working);
        *slot = Some(live);
        ctx.request_repaint();
    }
}

/// The model action for a destination.
fn action_of(graph: NodeId, drop: Drop) -> Action {
    match drop {
        Drop::Series {
            source,
            also,
            group,
            position,
        } => Action::PlaceSeries {
            graph,
            source,
            also,
            group,
            position,
        },
        Drop::Group {
            group,
            also,
            position,
        } => Action::PlaceSeriesGroup {
            graph,
            group,
            also,
            position,
        },
        Drop::Object {
            target,
            also,
            index,
        } => Action::ReorderObject {
            graph,
            target,
            also,
            index,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::PanelSpec;

    /// The slot is read only while a row drag payload exists: a state left
    /// behind with no drag in progress is not a live drag.
    #[test]
    fn a_filled_slot_is_not_live_without_a_drag_payload() {
        let ctx = egui::Context::default();
        let mut slot = None;
        begin(
            &mut slot,
            None,
            DragItem::Series {
                panel: 0,
                origin: 0,
                current: 0,
            },
        );
        assert!(slot.is_some());
        assert!(live(&ctx, &slot).is_none());
    }

    /// A slot left behind by an abandoned drag is emptied.
    #[test]
    fn an_abandoned_slot_is_forgotten() {
        let ctx = egui::Context::default();
        let mut slot = None;
        begin(
            &mut slot,
            None,
            DragItem::Series {
                panel: 0,
                origin: 0,
                current: 0,
            },
        );
        forget_abandoned(&ctx, &mut slot);
        assert!(slot.is_none());
    }

    /// The two-pass rule: a block drag of the series window given up with a
    /// draft to put back is kept one pass (`given_up`), then emptied; any
    /// other slot is emptied at once. Witness: `!live.given_up` dropped from
    /// the guard: the slot is never emptied (#701 broken).
    #[test]
    fn a_given_up_block_drag_is_kept_one_pass_then_forgotten() {
        let ctx = egui::Context::default();
        let item = DragItem::Series {
            panel: 0,
            origin: 0,
            current: 0,
        };
        let mut slot = None;
        begin_block_in_draft(&mut slot, item, Block::new(vec![1]), &PanelSpec::default());
        forget_abandoned(&ctx, &mut slot);
        assert!(slot.as_ref().is_some_and(|live| live.given_up));
        forget_abandoned(&ctx, &mut slot);
        assert!(slot.is_none());

        // The Object Manager's slot (a graph) and a slot without `base`.
        let mut slot = None;
        begin_block(
            &mut slot,
            Some(NodeId::from_raw(1)),
            item,
            Block::new(vec![1]),
        );
        forget_abandoned(&ctx, &mut slot);
        assert!(slot.is_none());
        begin_block(&mut slot, None, item, Block::new(vec![1]));
        forget_abandoned(&ctx, &mut slot);
        assert!(slot.is_none());
    }
}
