//! Placement of floating windows: default sizes, cascade, the extent of the
//! workspace (`workspace_extent`: the visible area and the open windows, no
//! fixed size), clamping of a logical rectangle (`clamp_to_workspace`), the
//! bounds of a drag and of a resize (`bound_drag`, `bound_resize`), logical →
//! screen conversion and scrolling to reveal a window.
//!
//! Moved as is from `app.rs` (#101), with no change of behavior. Positions
//! and sizes are in **logical** workspace coordinates; the conversion to
//! screen coordinates happens only at paint time (`workspace_to_screen`).

use std::collections::HashMap;

use eframe::egui;
use stokesforge_core::NodeId;
use stokesforge_session::WindowGeometry;
use stokesforge_ui_memory::{Key, Slot};

use super::window_chrome::{
    floating_resize_handles, WindowHeaderActions, MIN_CONTENT_WINDOW_SIZE, WINDOW_HEADER_HEIGHT,
};

/// Default size of floating windows that do not show a graph — see the
/// module's top doc, § Confined floating windows. Trimmed to the available
/// work area if that is smaller.
pub(super) const FLOATING_WINDOW_SIZE: egui::Vec2 = egui::vec2(560.0, 420.0);

/// Key of the point a title drag holds (#724): private to this module.
struct GrabKey;
impl Key for GrabKey {
    type Value = egui::Vec2;
}

/// Default size of a graph window: the reference figure (`480×360`), its
/// return to the initial framing, the header and the margins all fit in it
/// from the opening.
pub(super) const GRAPH_WINDOW_SIZE: egui::Vec2 = egui::vec2(560.0, 460.0);

/// Default width of a [`Tab::Book`](crate::app::tab::Tab::Book) floating window — a third
/// less than [`FLOATING_WINDOW_SIZE`]: a grid does not need to be as wide
/// as a graph to stay readable, an explicit request.
pub(super) const BOOK_WINDOW_WIDTH: f32 = FLOATING_WINDOW_SIZE.x * 2.0 / 3.0;

/// Offset, in points, between two floating windows opened one after the
/// other (cascade) — see [`StokesForgeApp::next_cascade`](crate::app::StokesForgeApp::next_cascade).
pub(super) const CASCADE_STEP: f32 = 24.0;

/// Number of cascade steps before wrapping back to zero, so that a
/// succession of windows never drifts out of the work area.
pub(super) const CASCADE_WRAP: u32 = 8;

/// Floating rectangle of a persisted geometry.
pub(super) fn geometry_rect(geometry: &WindowGeometry) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(geometry.x as f32, geometry.y as f32),
        egui::vec2(geometry.width as f32, geometry.height as f32),
    )
}

/// Size to paint for a floating window this frame. The logical size (`current_size`) as is, except while
/// collapsed (B3, `retours-2026-09-23-bugs.md`): the content
/// is then no longer painted (only [`window_header`](crate::app::window_chrome::window_header) is), and forcing the
/// expanded size would paint a frame — and a highlight outline —
/// around an empty area.
///
/// Reused as is by [`StokesForgeApp::show_detached_books`](crate::app::StokesForgeApp::show_detached_books) (B9) to
/// compute the size to send to the OS viewport through
/// `ViewportCommand::InnerSize`: same header band, same collapsed
/// height — only what carries this size changes (the frame painted by
/// [`show_floating_window`](crate::app::window_chrome::show_floating_window) on the floating side, a real OS viewport on the detached side).
pub(super) fn floating_window_display_size(
    current_size: egui::Vec2,
    was_collapsed: bool,
    header_height: f32,
    window_margin: egui::Vec2,
) -> egui::Vec2 {
    if was_collapsed {
        egui::vec2(current_size.x, header_height + window_margin.y)
    } else {
        current_size
    }
}

/// Rectangle to keep in `window_geometries` (persisted in `.stf`) from the
/// rectangle actually painted this frame. The position comes from that
/// rectangle, but the size must stay the window's **logical** size: during
/// a collapse (B3), the rectangle actually painted is reduced to
/// [`floating_window_display_size`], and persisting it as is would make the
/// window reappear collapsed — even once expanded again — the next time
/// the project is opened.
///
/// Reused as is by [`StokesForgeApp::show_detached_books`](crate::app::StokesForgeApp::show_detached_books) (B9,
/// `retours-2026-09-23-bugs.md`) with
/// `DetachedBook::expanded_size` as the logical size: the
/// rectangle reported by the OS viewport during a collapse is, there too,
/// the reduced rectangle that the `InnerSize` sent on the switch produced,
/// not the size to persist.
pub(super) fn floating_window_geometry_to_persist(
    painted_rect: egui::Rect,
    current_size: egui::Vec2,
) -> egui::Rect {
    egui::Rect::from_min_size(painted_rect.min, current_size)
}

/// Extent of the workspace (the MDI area that carries the floating windows),
/// in logical coordinates with the origin at (0, 0) (#582): the union of the
/// visible area (`visible`, what the fixed panels leave) and the rectangles of
/// the open windows. It has no fixed size: on a big screen the whole screen is
/// workspace, and with no window past the visible edge there is nothing to
/// scroll. Computed each frame from the positions of the previous one, so a
/// window dragged or loaded past the edge makes the canvas (and its scroll
/// bars) grow, and closing or moving it back makes them shrink.
///
/// A gesture must never be bounded by this extent: it contains the very window
/// being moved, so the bound would follow it and never bite (the canvas would
/// grow forever). Gestures are bounded by the visible area ([`bound_drag`],
/// [`bound_resize`]).
pub(super) fn workspace_extent(
    visible: egui::Vec2,
    windows: impl IntoIterator<Item = egui::Rect>,
) -> egui::Vec2 {
    windows.into_iter().fold(visible, |extent, rect| {
        extent.max(rect.max.to_vec2().max(egui::Vec2::ZERO))
    })
}

/// Maximum scroll (per axis) for a visible area of size `viewport_size` to
/// stay entirely inside a workspace of size `extent` — zero on an axis where
/// the whole workspace already fits, nothing scrolls there then.
pub(super) fn workspace_max_scroll(extent: egui::Vec2, viewport_size: egui::Vec2) -> egui::Vec2 {
    (extent - viewport_size).max(egui::Vec2::ZERO)
}

/// Screen position of a workspace point (logical coordinates, independent
/// of scrolling) — the origin of the visible area minus the current
/// scroll.
pub(super) fn workspace_to_screen(
    pos: egui::Pos2,
    viewport_min: egui::Pos2,
    scroll: egui::Vec2,
) -> egui::Pos2 {
    viewport_min + (pos.to_vec2() - scroll)
}

/// Minimal scroll to apply to `scroll` for `target` (a rectangle in the
/// workspace) to become entirely visible again in an area of size
/// `viewport_size` — unchanged if `target` already is. The scroll never goes
/// past the extent of the workspace as it is with `target` in it, so a window
/// that just closed or moved back leaves no blank scroll behind. Used to bring back
/// on screen a window that is already open but currently scrolled out of
/// view (click in the Project Manager): unlike
/// [`Response::scroll_to_me`](egui::Response::scroll_to_me) on the grid/sheet tabs side, the workspace
/// is not a classic `egui::ScrollArea` (the windows it carries paint on
/// their own layer, independent of any ambient scroll area), so there is
/// no native mechanism to reuse here.
pub(super) fn workspace_scroll_to_reveal(
    scroll: egui::Vec2,
    viewport_size: egui::Vec2,
    target: egui::Rect,
) -> egui::Vec2 {
    // The extent is at least what is on screen now plus the target.
    let shown = egui::Rect::from_min_size(scroll.to_pos2(), viewport_size);
    let max_scroll = workspace_max_scroll(
        workspace_extent(viewport_size, [target, shown]),
        viewport_size,
    );
    let mut revealed = scroll;
    for axis in 0..2 {
        if target.min[axis] < revealed[axis] {
            revealed[axis] = target.min[axis];
        } else if target.max[axis] > revealed[axis] + viewport_size[axis] {
            revealed[axis] = target.max[axis] - viewport_size[axis];
        }
        revealed[axis] = revealed[axis].clamp(0.0, max_scroll[axis]);
    }
    revealed
}

/// Clamps a logical rectangle to the workspace: its top-left corner never goes
/// above or left of the origin, and nothing else: the workspace has no right
/// or bottom bound (#582), a window saved on a big screen keeps its place and
/// size on a small one. This is the only clamp applied to floating windows —
/// egui adds no other (see
/// [`show_floating_window`](crate::app::window_chrome::show_floating_window)),
/// so what this function returns is exactly what is painted, outlined and
/// persisted.
pub(super) fn clamp_to_workspace(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(rect.min.max(egui::Pos2::ZERO), rect.size())
}

/// Where a title-bar drag puts the window (#582, W3): `pointer` is the
/// pointer in workspace coordinates, `grab` the offset of the point the user
/// holds from the window's top-left corner (taken at the press) and `visible`
/// the visible area in workspace coordinates. The held point follows the
/// pointer but stays inside the visible area, so the title bar always stays
/// reachable, while the window itself may go past the right and bottom edges,
/// which extends the canvas. Absolute, not a sum of deltas: a pointer that
/// wandered outside and comes back finds the window right under it. Bounded by
/// the visible area, never by the extent that contains the window (see
/// [`workspace_extent`]).
pub(super) fn bound_drag(pointer: egui::Pos2, grab: egui::Vec2, visible: egui::Rect) -> egui::Pos2 {
    // Vertically the whole title bar stays in view: the part of it below the
    // held point (`WINDOW_HEADER_HEIGHT - grab.y`) must not be clipped.
    let below = (WINDOW_HEADER_HEIGHT - grab.y).max(0.0);
    let bottom = (visible.max.y - below).max(visible.min.y);
    let held = egui::pos2(
        pointer
            .x
            .clamp(visible.min.x, visible.max.x.max(visible.min.x)),
        pointer.y.clamp(visible.min.y, bottom),
    );
    held - grab
}

/// The size of a window after a resize gesture (#582, W3): the right and
/// bottom edges follow the pointer but stop at the visible edge
/// (`visible_far`, in workspace coordinates), unless the window already went
/// past it (then it only may not grow further: it may still shrink). `before`
/// is the rectangle before the gesture, `after` the one it produced.
pub(super) fn bound_resize(
    before: egui::Rect,
    after: egui::Rect,
    visible_far: egui::Vec2,
) -> egui::Vec2 {
    let mut size = after.size();
    for axis in 0..2 {
        let limit = visible_far[axis].max(before.max[axis]);
        if after.max[axis] > limit {
            size[axis] = (limit - after.min[axis]).max(MIN_CONTENT_WINDOW_SIZE[axis]);
        }
    }
    size
}

/// The title-bar drag of a floating window, the one body for the content
/// windows, the extension windows (#621) and the dialogs (#802): on the press it keeps the point
/// held (in the context, under `grab_id`), then puts `position` where
/// [`bound_drag`] says, from the pointer in workspace coordinates
/// (`viewport_rect.min` is the screen origin of the workspace, `scroll` its
/// offset). Without a pointer it falls back on the plain delta.
pub(super) fn drag_by_title(
    ctx: &egui::Context,
    grab_id: egui::Id,
    header: &WindowHeaderActions,
    position: &mut egui::Pos2,
    viewport_rect: egui::Rect,
    scroll: egui::Vec2,
) {
    if header.drag_delta == egui::Vec2::ZERO && !header.title_drag_started {
        return;
    }
    let pointer = ctx
        .input(|input| input.pointer.latest_pos())
        .map(|p| (p - viewport_rect.min).to_pos2() + scroll);
    if header.title_drag_started {
        // The point held, from the position before this frame's move.
        if let Some(pointer) = pointer {
            let grab = pointer.to_vec2() - header.drag_delta - position.to_vec2();
            Slot::<GrabKey>::set(ctx, grab_id, grab);
        }
    }
    let grab = Slot::<GrabKey>::get(ctx, grab_id);
    *position = match (pointer, grab) {
        // The point held under the pointer stays in the visible area (#582, W3).
        (Some(pointer), Some(grab)) => bound_drag(
            pointer,
            grab,
            egui::Rect::from_min_size(scroll.to_pos2(), viewport_rect.size()),
        ),
        _ => *position + header.drag_delta,
    };
}

/// The edge handles of a floating window and their bound, the one body for
/// the content windows and the extension windows (#621): the handles mutate
/// `position` and `size` (logical), then an edge resize follows the pointer but
/// stops at the visible edge ([`bound_resize`], #582).
pub(super) fn resize_by_handles(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    rect: egui::Rect,
    position: &mut egui::Pos2,
    size: &mut egui::Vec2,
    viewport_rect: egui::Rect,
    scroll: egui::Vec2,
) {
    let before = egui::Rect::from_min_size(*position, *size);
    floating_resize_handles(ui, key, rect, position, size);
    let after = egui::Rect::from_min_size(*position, *size);
    if after != before {
        *size = bound_resize(before, after, scroll + viewport_rect.size());
    }
}

/// What a graph window remembers of the figure it last painted (#394), so that
/// the window follows the figure: when the figure's logical size changes (a cell
/// added or removed, an undo, a size field, a handle drag, an axis or a title
/// that makes the image grow around a fixed plot area, `pyst`), the window grows
/// or shrinks by the difference at the display scale it had, top-left fixed.
/// When the room runs out the figure is contained, and the window then follows
/// the contained figure on both sides (no blank band); the scale it had before
/// is kept here so that a return to a size that fits restores it.
/// Window geometry stays in the shell (invariant 2): app-state never sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FigureFollow {
    /// Size of the figure in points the last time it was recorded.
    size: (u32, u32),
    /// Stored page coordinates of the figure's top-left corner the last time
    /// it was recorded (free placement, #398); `None` on the grid.
    origin: Option<(f64, f64)>,
    /// Screen points per figure point the window keeps (the "display scale"):
    /// the displayed one while the figure fits, the one from before the clamp
    /// while it does not.
    scale: f32,
    /// The smaller scale the window showed when the room ran out, until the
    /// displayed scale moves away from it (the user resized the window).
    held: Option<f32>,
    /// Shift the workspace edge refused to the window's corner, and where the
    /// window was put (#398): the next shift starts from the unclamped
    /// position, so that an Undo gives the window back where it was instead of
    /// moving it by the full shift from a corner that never moved.
    slack: egui::Vec2,
    placed: Option<egui::Pos2>,
}

/// A change of figure size to follow, see [`FigureFollow::observe`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FollowStep {
    /// The new size of the figure, in points.
    figure: egui::Vec2,
    /// How much the figure grew (negative: shrank), in points.
    delta: egui::Vec2,
    /// The scale the window keeps.
    scale: f32,
    /// The figure was contained (the room had run out) before this change.
    was_held: bool,
    /// How far the figure's origin moved in page points (free placement,
    /// #398): new origin minus old. A layer dragged to the left of the origin
    /// makes it negative; the window moves by it at the kept scale so that the
    /// page coordinates stay still on screen. `None` on the grid or when the
    /// graph just became free.
    origin_shift: Option<egui::Vec2>,
}

impl FigureFollow {
    /// Records the figure `graph` paints this frame (`size` in points, `scale`
    /// the display scale of its view) and returns the step to follow if the
    /// figure's size changed since the previous record. The scale is the one
    /// from before the change, so that the figure keeps its display scale.
    /// Nothing is returned the first time a graph is seen: opening or loading a
    /// project never resizes a window.
    ///
    /// In free placement `origin` is the stored position of the image's
    /// top-left corner (#398): a step is also returned when only the origin
    /// moves (one layer dragged left while the image keeps its size), with the
    /// move in [`FollowStep::origin_shift`].
    pub(super) fn observe(
        follows: &mut HashMap<NodeId, FigureFollow>,
        graph: NodeId,
        size: (u32, u32),
        origin: Option<(f64, f64)>,
        scale: Option<f32>,
    ) -> Option<FollowStep> {
        let scale = scale.filter(|scale| scale.is_finite() && *scale > 0.0);
        let Some(follow) = follows.get_mut(&graph) else {
            follows.insert(
                graph,
                FigureFollow {
                    size,
                    origin,
                    scale: scale.unwrap_or(1.0),
                    held: None,
                    slack: egui::Vec2::ZERO,
                    placed: None,
                },
            );
            return None;
        };
        if follow.size == size && follow.origin == origin {
            if let Some(shown) = scale {
                match follow.held {
                    // Still the contained figure we sized the window to.
                    Some(held) if (shown - held).abs() <= 0.01 * held => {}
                    // The user resized the window: the new scale is the one to keep.
                    _ => {
                        follow.scale = shown;
                        follow.held = None;
                    }
                }
            }
            return None;
        }
        let delta = egui::vec2(
            (i64::from(size.0) - i64::from(follow.size.0)) as f32,
            (i64::from(size.1) - i64::from(follow.size.1)) as f32,
        );
        let origin_shift = match (follow.origin, origin) {
            (Some(before), Some(now)) => Some(egui::vec2(
                (now.0 - before.0) as f32,
                (now.1 - before.1) as f32,
            )),
            _ => None,
        };
        follow.size = size;
        follow.origin = origin;
        Some(FollowStep {
            figure: egui::vec2(size.0 as f32, size.1 as f32),
            delta,
            scale: follow.scale,
            was_held: follow.held.is_some(),
            origin_shift,
        })
    }

    /// How far the window's top-left corner moves for `step` in free placement
    /// (#398): the origin's move in page points at the kept scale, so that page
    /// coordinates stay still on screen (an image that grows to the left moves
    /// the window left by the growth; one that shrinks from the left moves it
    /// right). Zero without an origin move.
    pub(super) fn origin_follow(step: FollowStep) -> egui::Vec2 {
        step.origin_shift
            .map_or(egui::Vec2::ZERO, |shift| shift * step.scale)
    }

    /// The window corner after moving it by `shift`, never past the top-left
    /// corner of the workspace. What the edge refuses is remembered and given
    /// back by the shifts that follow, as long as the window was not moved by
    /// something else in between.
    pub(super) fn shifted_corner(
        follows: &mut HashMap<NodeId, FigureFollow>,
        graph: NodeId,
        corner: egui::Pos2,
        shift: egui::Vec2,
    ) -> egui::Pos2 {
        let Some(follow) = follows.get_mut(&graph) else {
            return (corner + shift).max(egui::Pos2::ZERO);
        };
        let slack = if follow.placed == Some(corner) {
            follow.slack
        } else {
            egui::Vec2::ZERO
        };
        let wanted = corner + slack + shift;
        let applied = wanted.max(egui::Pos2::ZERO);
        follow.slack = wanted - applied;
        follow.placed = Some(applied);
        applied
    }

    /// The window size that follows `step`, from the current `window` size,
    /// `chrome` (what the window adds around the figure's area: header, margins,
    /// controls) and `room`, the largest size it may take. The window changes by
    /// the figure's change at the kept scale; when it cannot, the figure is
    /// contained at the largest scale that fits and the window shrinks on the
    /// other side to fit the contained figure, so no blank band is left. A
    /// window that was already contained is sized from the figure at the kept
    /// scale (not from its delta), which makes clamp then unclamp return to the
    /// same size.
    pub(super) fn resize(
        follows: &mut HashMap<NodeId, FigureFollow>,
        graph: NodeId,
        step: FollowStep,
        window: egui::Vec2,
        chrome: egui::Vec2,
        room: egui::Vec2,
    ) -> egui::Vec2 {
        let desired = if step.was_held {
            chrome + step.figure * step.scale
        } else {
            window + step.delta * step.scale
        };
        let room = room.max(MIN_CONTENT_WINDOW_SIZE);
        let fitted = desired.max(MIN_CONTENT_WINDOW_SIZE).min(room);
        let area = (fitted - chrome).max(egui::vec2(1.0, 1.0));
        let shown = (area.x / step.figure.x.max(1.0)).min(area.y / step.figure.y.max(1.0));
        let held = (shown < step.scale * 0.999).then_some(shown);
        if let Some(follow) = follows.get_mut(&graph) {
            follow.held = held;
        }
        match held {
            Some(shown) => (chrome + step.figure * shown)
                .max(MIN_CONTENT_WINDOW_SIZE)
                .min(room),
            None => fitted,
        }
    }
}

/// The largest size a floating window of top-left `position` may take: up to
/// `limit`, the far corner, in workspace coordinates, of what is visible (the
/// scroll area's viewport; no fixed cap, #582), so that its title bar and
/// buttons stay reachable.
pub(super) fn floating_room(position: egui::Pos2, limit: egui::Vec2) -> egui::Vec2 {
    (limit - position.to_vec2()).max(MIN_CONTENT_WINDOW_SIZE)
}

/// The largest inner size of a detached OS window: its monitor, when known.
pub(super) fn viewport_room(monitor: Option<egui::Vec2>) -> egui::Vec2 {
    monitor.unwrap_or(egui::Vec2::splat(f32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    // B3 (`retours-2026-09-23-bugs.md`): a collapsed window
    // kept an outline at its expanded size, a big green frame around an
    // empty area — because the window was forced (`.fixed_size`) to its
    // expanded size even when only its header band is painted.
    #[test]
    fn the_size_requested_from_egui_shrinks_to_the_header_during_a_collapse() {
        let current_size = egui::vec2(400.0, 300.0);
        let window_margin = egui::vec2(12.0, 12.0);

        let expanded = floating_window_display_size(current_size, false, 28.0, window_margin);
        assert_eq!(
            expanded, current_size,
            "expanded, the window keeps its logical size"
        );

        let collapsed = floating_window_display_size(current_size, true, 28.0, window_margin);
        assert_eq!(
            collapsed,
            egui::vec2(400.0, 40.0),
            "collapsed, only the header band (+ the Frame's margins) must be requested from egui"
        );
        assert!(
            collapsed.y < current_size.y,
            "the requested size must be strictly smaller than the expanded size"
        );
        // Only the vertical margin counts: the collapsed width never
        // depends on the horizontal margin.
        assert_eq!(
            floating_window_display_size(current_size, true, 28.0, egui::vec2(50.0, 12.0)),
            collapsed
        );
    }

    #[test]
    fn workspace_to_screen_offsets_by_the_view_origin_and_the_scroll() {
        let viewport_min = egui::pos2(40.0, 20.0);
        assert_eq!(
            workspace_to_screen(
                egui::pos2(500.0, 400.0),
                viewport_min,
                egui::vec2(300.0, 150.0)
            ),
            egui::pos2(240.0, 270.0)
        );
        // Without scrolling, the workspace and the screen differ only by the
        // origin of the visible area — same behavior as the old
        // `workspace_rect.min + position`.
        assert_eq!(
            workspace_to_screen(egui::pos2(10.0, 5.0), viewport_min, egui::Vec2::ZERO),
            viewport_min + egui::vec2(10.0, 5.0)
        );
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
    }

    #[test]
    fn the_extent_is_the_visible_area_when_no_window_goes_past_it() {
        let visible = egui::vec2(2560.0, 1440.0);
        assert_eq!(workspace_extent(visible, []), visible);
        assert_eq!(
            workspace_extent(visible, [rect(100.0, 100.0, 500.0, 400.0)]),
            visible
        );
        assert_eq!(
            workspace_max_scroll(workspace_extent(visible, []), visible),
            egui::Vec2::ZERO,
            "no window past the edge: no scroll bar, whatever the screen"
        );
    }

    #[test]
    fn the_extent_covers_a_window_past_the_visible_edge() {
        let visible = egui::vec2(1100.0, 700.0);
        let extent = workspace_extent(visible, [rect(2400.0, 900.0, 300.0, 200.0)]);
        assert_eq!(extent, egui::vec2(2700.0, 1100.0));
        assert_eq!(
            workspace_max_scroll(extent, visible),
            egui::vec2(1600.0, 400.0)
        );
        let window = rect(2400.0, 900.0, 300.0, 200.0);
        assert_eq!(clamp_to_workspace(window), window, "left where it is");
    }

    #[test]
    fn workspace_max_scroll_is_never_negative() {
        let viewport = egui::vec2(800.0, 600.0);
        assert_eq!(
            workspace_max_scroll(egui::vec2(500.0, 600.0), viewport),
            egui::Vec2::ZERO
        );
        assert_eq!(
            workspace_max_scroll(egui::vec2(2000.0, 600.0), viewport),
            egui::vec2(1200.0, 0.0),
            "each axis on its own"
        );
    }

    #[test]
    fn a_title_drag_may_pass_the_edge_but_keeps_the_held_point_visible() {
        let visible = rect(0.0, 0.0, 1100.0, 700.0);
        let grab = egui::vec2(200.0, 14.0);
        // Inside: the window is right under the pointer.
        assert_eq!(
            bound_drag(egui::pos2(530.0, 290.0), grab, visible),
            egui::pos2(330.0, 276.0)
        );
        // Far past the right and bottom edges: the held point stops at the edge,
        // the window goes past it.
        let at_edge = bound_drag(egui::pos2(5000.0, 4000.0), grab, visible);
        assert_eq!(
            at_edge,
            egui::pos2(900.0, 672.0),
            "the whole title bar stays in view"
        );
        assert!(
            at_edge.x + 400.0 > visible.max.x,
            "the window passes the edge"
        );
        // Scrolled visible area: the bound is the visible area in workspace
        // coordinates, not the origin.
        let scrolled = rect(1600.0, 0.0, 1100.0, 700.0);
        assert_eq!(
            bound_drag(egui::pos2(0.0, 100.0), grab, scrolled),
            egui::pos2(1400.0, 86.0)
        );
    }

    #[test]
    fn a_resize_stops_at_the_visible_edge_unless_the_window_was_already_past_it() {
        let far = egui::vec2(1100.0, 700.0);
        let before = rect(100.0, 100.0, 400.0, 300.0);
        // Pulled far to the right and down: stops at the visible edge.
        let after = rect(100.0, 100.0, 3000.0, 2000.0);
        assert_eq!(bound_resize(before, after, far), egui::vec2(1000.0, 600.0));
        // Inside: untouched.
        let inside = rect(100.0, 100.0, 600.0, 400.0);
        assert_eq!(bound_resize(before, inside, far), inside.size());
        // Already past the edge (saved on a big screen): may shrink, may not grow.
        let big = rect(900.0, 100.0, 600.0, 300.0);
        let grown = rect(900.0, 100.0, 900.0, 300.0);
        assert_eq!(bound_resize(big, grown, far), egui::vec2(600.0, 300.0));
        let shrunk = rect(900.0, 100.0, 400.0, 300.0);
        assert_eq!(bound_resize(big, shrunk, far), shrunk.size());
    }

    #[test]
    fn workspace_scroll_to_reveal_does_not_move_if_already_visible() {
        let viewport_size = egui::vec2(800.0, 600.0);
        let scroll = egui::vec2(100.0, 50.0);
        let visible = egui::Rect::from_min_size(egui::pos2(200.0, 100.0), egui::vec2(300.0, 200.0));
        assert_eq!(
            workspace_scroll_to_reveal(scroll, viewport_size, visible),
            scroll,
            "a window already entirely in the visible area must not scroll"
        );
        // A window that runs exactly along the edges of the view is visible
        // too: no scrolling by a single point.
        let edge_to_edge = egui::Rect::from_min_size(scroll.to_pos2(), viewport_size);
        assert_eq!(
            workspace_scroll_to_reveal(scroll, viewport_size, edge_to_edge),
            scroll
        );
    }

    #[test]
    fn workspace_scroll_to_reveal_brings_an_out_of_view_window_back_on_screen() {
        let viewport_size = egui::vec2(800.0, 600.0);
        let scroll = egui::Vec2::ZERO;

        // Out of view to the right/bottom: scroll just enough to run along
        // the nearest edge of the targeted window, not center it arbitrarily.
        let past_right =
            egui::Rect::from_min_size(egui::pos2(1200.0, 50.0), egui::vec2(100.0, 80.0));
        let revealed = workspace_scroll_to_reveal(scroll, viewport_size, past_right);
        assert_eq!(revealed.x, past_right.max.x - viewport_size.x);
        assert_eq!(revealed.y, 0.0, "the vertical axis was already visible");
        let target_screen = egui::Rect::from_min_size(
            past_right.min.to_vec2().to_pos2() - revealed,
            past_right.size(),
        );
        assert!(
            egui::Rect::from_min_size(egui::Pos2::ZERO, viewport_size).contains_rect(target_screen),
            "after scrolling, the window must fit in the visible area: {target_screen:?}"
        );

        // Out of view to the left/top (scroll already advanced).
        let scroll = egui::vec2(500.0, 400.0);
        let before_left =
            egui::Rect::from_min_size(egui::pos2(50.0, 20.0), egui::vec2(100.0, 80.0));
        let revealed = workspace_scroll_to_reveal(scroll, viewport_size, before_left);
        assert_eq!(revealed.x, before_left.min.x);
        assert_eq!(revealed.y, before_left.min.y);

        // Always clamped to [0, max_scroll], even for a target that overflows
        // the workspace (window larger than it, degenerate case):
        // the scroll stops exactly at the bound, without exceeding it.
        let out_of_bounds = rect(1920.0, 1080.0, 50.0, 50.0);
        let revealed = workspace_scroll_to_reveal(egui::Vec2::ZERO, viewport_size, out_of_bounds);
        assert_eq!(revealed, egui::vec2(1170.0, 530.0));
        // A window far to the right on a narrow view, bigger than any old
        // fixed workspace: scroll 1600 to bring `x = 2400..2700` into 1100.
        let far = rect(2400.0, 50.0, 300.0, 200.0);
        let revealed = workspace_scroll_to_reveal(egui::Vec2::ZERO, egui::vec2(1100.0, 700.0), far);
        assert_eq!(revealed, egui::vec2(1600.0, 0.0));
    }

    #[test]
    fn the_persisted_geometry_keeps_the_logical_size_even_when_collapsed() {
        // The rectangle actually painted this frame (`area_rect`) is that
        // of a collapsed window — smaller than its logical size.
        let painted_rect =
            egui::Rect::from_min_size(egui::pos2(50.0, 60.0), egui::vec2(400.0, 40.0));
        let current_size = egui::vec2(400.0, 300.0);

        let persisted = floating_window_geometry_to_persist(painted_rect, current_size);

        assert_eq!(
            persisted,
            egui::Rect::from_min_size(painted_rect.min, current_size),
            "the saved geometry must keep the expanded size, otherwise a reloaded project \
             would reopen the window tiny even after clicking \"expand\""
        );
    }

    // Bug 1 (`retours-2026-09-24-bugs.md`), the cause: the
    // position was clamped twice, by egui (`constrain_to`) and by
    // us, so that the outline followed the requested position and the frame
    // the readjusted position. There is now only one clamp, this one.
    #[test]
    fn a_position_outside_the_workspace_is_clamped_by_a_single_function() {
        let size = egui::vec2(500.0, 400.0);
        assert_eq!(
            clamp_to_workspace(egui::Rect::from_min_size(egui::pos2(-300.0, 80.0), size)),
            egui::Rect::from_min_size(egui::pos2(0.0, 80.0), size),
        );
        // No right or bottom bound, and no cap on the size (#582): a geometry
        // saved on a big screen is kept as is.
        for far in [
            egui::Rect::from_min_size(egui::pos2(1800.0, 1000.0), size),
            egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(5000.0, 5000.0)),
            egui::Rect::from_min_size(egui::pos2(3000.0, 2000.0), size),
        ] {
            assert_eq!(clamp_to_workspace(far), far);
        }
        // The witness: a window already inside does not move by a single point.
        let legal = egui::Rect::from_min_size(egui::pos2(120.0, 80.0), size);
        assert_eq!(clamp_to_workspace(legal), legal);
    }

    fn graph() -> NodeId {
        NodeId::from_raw(7)
    }

    fn step(
        follows: &mut HashMap<NodeId, FigureFollow>,
        size: (u32, u32),
        scale: f32,
    ) -> Option<FollowStep> {
        FigureFollow::observe(follows, graph(), size, None, Some(scale))
    }

    fn free_step(
        follows: &mut HashMap<NodeId, FigureFollow>,
        size: (u32, u32),
        origin: (f64, f64),
        scale: f32,
    ) -> Option<FollowStep> {
        FigureFollow::observe(follows, graph(), size, Some(origin), Some(scale))
    }

    #[test]
    fn the_first_record_of_a_graph_never_resizes() {
        let mut follows = HashMap::new();
        assert_eq!(step(&mut follows, (960, 360), 1.5), None);
        assert_eq!(step(&mut follows, (960, 360), 1.5), None, "same size");
    }

    /// The difference is taken at the scale from before the change: a figure
    /// that grows by 480 points at scale 1.5 asks for 720 screen points.
    #[test]
    fn a_change_of_size_moves_the_window_by_the_difference_at_the_display_scale() {
        let mut follows = HashMap::new();
        step(&mut follows, (480, 360), 1.5);
        // The frame the figure changes is painted contained in the old window:
        // its fresh scale (0.75 here) must not be used.
        let grow = step(&mut follows, (960, 360), 0.75).expect("step");
        assert_eq!(grow.delta * grow.scale, egui::vec2(720.0, 0.0));
        let shrink = step(&mut follows, (480, 360), 1.5).expect("step");
        assert_eq!(shrink.delta * shrink.scale, egui::vec2(-720.0, 0.0));
    }

    /// #398: an image that grows to the left (origin -30 pt) at scale 2 moves
    /// the window 60 left; one that shrinks from the left moves it back right.
    #[test]
    fn an_origin_moving_left_moves_the_window_by_the_shift_at_the_kept_scale() {
        let mut follows = HashMap::new();
        free_step(&mut follows, (700, 300), (0.0, 0.0), 2.0);
        let grow = free_step(&mut follows, (730, 300), (-30.0, 0.0), 2.0).expect("step");
        assert_eq!(FigureFollow::origin_follow(grow), egui::vec2(-60.0, 0.0));
        assert_eq!(grow.delta * grow.scale, egui::vec2(60.0, 0.0));
        let shrink = free_step(&mut follows, (700, 300), (0.0, 0.0), 2.0).expect("step");
        assert_eq!(FigureFollow::origin_follow(shrink), egui::vec2(60.0, 0.0));
        let up = free_step(&mut follows, (700, 320), (0.0, -20.0), 2.0).expect("step");
        assert_eq!(FigureFollow::origin_follow(up), egui::vec2(0.0, -40.0));
    }

    /// #398: one layer dragged left while another keeps the image's size
    /// moves the origin without changing the size: that is a step too. Witness:
    /// returning `None` when the size is unchanged.
    #[test]
    fn an_origin_move_with_the_same_size_is_a_step() {
        let mut follows = HashMap::new();
        free_step(&mut follows, (700, 300), (0.0, 0.0), 1.5);
        let step = free_step(&mut follows, (700, 300), (-20.0, 0.0), 1.5).expect("step");
        assert_eq!(step.delta, egui::Vec2::ZERO);
        assert_eq!(FigureFollow::origin_follow(step), egui::vec2(-30.0, 0.0));
        assert_eq!(free_step(&mut follows, (700, 300), (-20.0, 0.0), 1.5), None);
        // Going from the grid to free (no origin before) shifts nothing.
        let mut follows = HashMap::new();
        step_grid(&mut follows);
        let first = free_step(&mut follows, (700, 300), (0.0, 0.0), 1.0).expect("step");
        assert_eq!(FigureFollow::origin_follow(first), egui::Vec2::ZERO);
    }

    fn step_grid(follows: &mut HashMap<NodeId, FigureFollow>) {
        step(follows, (480, 360), 1.0);
    }

    /// #398: a shift the workspace edge refuses is given back by the opposite
    /// one (Undo of a drag past the edge), unless the user moved the window.
    #[test]
    fn what_the_workspace_edge_refuses_is_given_back() {
        let mut follows = HashMap::new();
        step(&mut follows, (480, 360), 1.0);
        let at = |x: f32| egui::pos2(x, 30.0);
        let there =
            FigureFollow::shifted_corner(&mut follows, graph(), at(10.0), egui::vec2(-50.0, 0.0));
        assert_eq!(there, at(0.0));
        let back =
            FigureFollow::shifted_corner(&mut follows, graph(), there, egui::vec2(50.0, 0.0));
        assert_eq!(back, at(10.0), "back where it was");
        // Pinned again, then the user moves the window: the debt is forgotten.
        let pinned =
            FigureFollow::shifted_corner(&mut follows, graph(), back, egui::vec2(-50.0, 0.0));
        assert_eq!(pinned, at(0.0));
        let moved =
            FigureFollow::shifted_corner(&mut follows, graph(), at(200.0), egui::vec2(50.0, 0.0));
        assert_eq!(moved, at(250.0));
    }

    const CHROME: egui::Vec2 = egui::vec2(60.0, 100.0);

    /// Room runs out on the width: the window follows the CONTAINED figure on
    /// the height too, no blank band; Undo back to a size that fits gives the
    /// original window again, whatever the number of clamp/unclamp cycles.
    #[test]
    fn a_clamped_window_follows_the_contained_figure_and_returns_to_its_size() {
        let mut follows = HashMap::new();
        let room = egui::vec2(1000.0, 800.0);
        let original = egui::vec2(540.0, 460.0);
        // Figure 480 x 360, shown at scale 1.0 in the 500 x 360 area.
        step(&mut follows, (480, 360), 1.0);
        let mut window = original;
        for _ in 0..3 {
            // Two more cells: 1440 x 360 would need 1500 x 360 + chrome.
            let two = step(&mut follows, (1440, 360), 1.0).expect("step");
            window = FigureFollow::resize(&mut follows, graph(), two, window, CHROME, room);
            assert_eq!(window.x, 1000.0, "stops at the room");
            let contained = (1000.0 - CHROME.x) / 1440.0;
            assert!(
                (window.y - (CHROME.y + 360.0 * contained)).abs() < 0.01,
                "{window:?}"
            );
            // The view now shows the contained scale: still the same figure.
            assert_eq!(step(&mut follows, (1440, 360), contained), None);
            // Undo twice, one frame each: back to the original window.
            let one = step(&mut follows, (960, 360), contained).expect("step");
            window = FigureFollow::resize(&mut follows, graph(), one, window, CHROME, room);
            let zero = step(&mut follows, (480, 360), 0.9).expect("step");
            window = FigureFollow::resize(&mut follows, graph(), zero, window, CHROME, room);
            assert!((window - original).length() < 0.01, "{window:?}");
            assert_eq!(step(&mut follows, (480, 360), 1.0), None);
        }
    }

    /// The height can be the clamped side too.
    #[test]
    fn a_clamped_height_shrinks_the_width_to_the_contained_figure() {
        let mut follows = HashMap::new();
        step(&mut follows, (480, 360), 1.0);
        let tall = step(&mut follows, (480, 1080), 1.0).expect("step");
        let window = FigureFollow::resize(
            &mut follows,
            graph(),
            tall,
            egui::vec2(560.0, 460.0),
            CHROME,
            egui::vec2(1000.0, 460.0),
        );
        assert_eq!(window.y, 460.0);
        let contained = (460.0 - CHROME.y) / 1080.0;
        assert!(
            (window.x - (CHROME.x + 480.0 * contained)).abs() < 0.01,
            "{window:?}"
        );
    }

    /// A user resizing a contained window sets the scale to keep.
    #[test]
    fn resizing_a_contained_window_by_hand_resets_the_kept_scale() {
        let mut follows = HashMap::new();
        step(&mut follows, (480, 360), 1.0);
        let wide = step(&mut follows, (1440, 360), 1.0).expect("step");
        FigureFollow::resize(
            &mut follows,
            graph(),
            wide,
            egui::vec2(560.0, 460.0),
            CHROME,
            egui::vec2(1000.0, 800.0),
        );
        assert_eq!(step(&mut follows, (1440, 360), 0.9), None);
        let back = step(&mut follows, (480, 360), 0.9).expect("step");
        assert_eq!(back.scale, 0.9);
        assert!(!back.was_held);
    }

    #[test]
    fn rooms() {
        let position = egui::pos2(100.0, 50.0);
        assert_eq!(
            floating_room(egui::pos2(100.0, 100.0), egui::vec2(2560.0, 1440.0)),
            egui::vec2(2460.0, 1340.0),
            "no cap at 1920 x 1080"
        );
        assert_eq!(
            floating_room(position, egui::vec2(1050.0, 600.0)),
            egui::vec2(950.0, 550.0),
            "the visible part"
        );
        assert_eq!(viewport_room(None).x, f32::MAX);
        assert_eq!(
            viewport_room(Some(egui::vec2(1280.0, 800.0))),
            egui::vec2(1280.0, 800.0)
        );
    }
}
