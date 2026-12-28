//! Dragging a set of free texts and shapes (#705), or of titles and legends
//! (#732), together.
//!
//! A primary drag that starts on a **member** of a selection of several texts
//! and shapes, or of several linked texts, moves the whole set; one that
//! starts elsewhere keeps its single path (the object alone moves and becomes
//! the selection). While the set holds several objects no member has a handle
//! of its own: a set of texts and shapes has one box with handles (#731,
//! `set_resize`), which wins over a member under the pointer, a set of titles
//! has none; the handles of an object come back with one object.
//!
//! Same principle as one text (#35): the previews live in the view
//! (`set_preview`), set on the clone of the spec when the figure is built, and
//! **one** [`GraphEvent::FreeObjectsMoved`] (or
//! [`GraphEvent::LinkedTextsMoved`]) is sent on release, so the whole
//! gesture is one history entry. Each member goes through **its own**
//! transform (right Y axis, logarithmic axes): the gap is a pixel gap, so
//! every member shows the same move on screen. A shape on linear axes carries
//! the gap in data instead, to keep its exact size. A title is anchored to
//! data, a legend hangs on its frame: both are recomputed at each frame from
//! their position at the start and the panels as drawn now, because moving a
//! title frees its band and lays the figure out again.

use egui::{PointerButton, Pos2, Response};
use stokesforge_plot::{
    AnnotationRef, AnnotationSpec, LegendOffset, PlotSpec, SeriesAxis, ShapeRef, ShapeSpec,
    TextAnchor, TextTarget,
};
use stokesforge_render::PanelTransform;

use crate::set_resize::Resize;
use crate::{press_point, GraphEvent, GraphView, ObjectRef};

/// A moved member, as the figure previews it and the event carries it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Moved {
    Annotation(AnnotationRef, AnnotationSpec),
    Shape(ShapeRef, ShapeSpec),
    /// A title, an axis title or a colour bar.
    Text(TextTarget, TextAnchor),
    /// The legend of a layer.
    Legend(usize, LegendOffset),
}

impl Moved {
    /// Writes the moved version into `spec`.
    pub(crate) fn apply(&self, spec: &mut PlotSpec) {
        match self {
            Self::Annotation(target, annotation) => {
                target.set(spec, annotation.clone());
            }
            Self::Shape(target, shape) => {
                target.set(spec, shape.clone());
            }
            Self::Text(target, anchor) => {
                target.set_anchor(spec, Some(*anchor));
            }
            Self::Legend(panel, offset) => {
                if let Some(panel) = spec.panels.get_mut(*panel) {
                    panel.legend.offset = Some(*offset);
                    panel.legend.legacy_anchor = None;
                }
            }
        }
    }
}

/// One member of the set being dragged.
#[derive(Debug, Clone)]
pub(crate) struct Member {
    /// Its version at the start of the gesture.
    pub(crate) original: Moved,
    /// Drawn center of a text or of a linked text, or the two points of a
    /// shape, in figure coordinates, at the start of the gesture.
    pub(crate) start: (Pos2, Pos2),
}

/// A drag of a set, in progress.
#[derive(Debug, Clone)]
pub(crate) struct SetDrag {
    /// Press point, in figure coordinates.
    press: Pos2,
    members: Vec<Member>,
    /// The handle of the set box pulled (#731); `None`: the set moves.
    resize: Option<Resize>,
}

impl GraphView {
    /// The preview of a dragged set, empty outside the gesture.
    pub(crate) fn set_set_preview(&mut self, preview: Vec<Moved>) {
        self.preview_until = None;
        if self.set_preview != preview {
            self.set_preview = preview;
            self.preview_generation += 1;
        }
    }

    /// Dragging a set of texts and shapes, or of linked texts. Returns `true`
    /// if the gesture is a drag of the set (the single-object paths and the
    /// navigation then do nothing with it).
    pub(crate) fn handle_set_drag(&mut self, response: &Response, spec: &PlotSpec) -> bool {
        if response.drag_stopped_by(PointerButton::Primary) {
            let Some(drag) = self.set_drag.take() else {
                return false;
            };
            let moved = std::mem::take(&mut self.set_preview);
            let changed = moved
                .iter()
                .any(|now| !drag.members.iter().any(|member| member.original == *now));
            if changed {
                let event = moved_event(&drag.members, &moved);
                // Put back: `hold_preview` keeps it until the model changes.
                self.set_preview = moved;
                self.events.push(event);
                self.hold_preview();
            } else {
                self.set_preview = moved;
                self.set_set_preview(Vec::new());
            }
            return true;
        }
        if !response.dragged_by(PointerButton::Primary) {
            return false;
        }
        let Some(pos) = response.interact_pointer_pos() else {
            return self.set_drag.is_some();
        };
        if self.set_drag.is_none() {
            // Only the first frame of a drag: a drag that starts elsewhere and
            // passes over a member stays what it is (#705).
            if !response.drag_started_by(PointerButton::Primary) {
                return false;
            }
            let origin = press_point(response, pos);
            let Some(press) = self.figure_position(origin) else {
                return false;
            };
            // A handle of the set box wins over a member under it (#731).
            let resize = self.set_box_handle_at(press, spec);
            if resize.is_none() && !self.starts_set_drag(origin) {
                return false;
            }
            let members: Vec<Member> = self
                .selected_object_set()
                .into_iter()
                .filter_map(|object| self.member_at_start(object, spec))
                .collect();
            // A member that is not drawn (a hidden text) stays in the set but
            // does not move; one drawn member is enough to drag it.
            if members.is_empty() {
                return false;
            }
            self.set_drag = Some(SetDrag {
                press,
                members,
                resize,
            });
        }
        let Some(drag) = self.set_drag.clone() else {
            return false;
        };
        let Some(current) = self.figure_position(pos) else {
            return true;
        };
        let delta = current - drag.press;
        // Read live: pressing or releasing them switches the mode.
        let (shift, centred) = response
            .ctx
            .input(|input| (input.modifiers.shift, input.modifiers.command));
        let map = drag
            .resize
            .map(|resize| self.set_map(&resize, delta, shift, centred));
        let preview: Vec<Moved> = drag
            .members
            .iter()
            .map(|member| {
                match &map {
                    Some(map) => self.resized_member(member, map),
                    None => self.moved_member(member, drag.press, delta),
                }
                .unwrap_or_else(|| member.original.clone())
            })
            .collect();
        self.set_set_preview(preview);
        true
    }

    /// True if a press at `origin` (egui points) starts the drag of the set: a
    /// set of several and a press on one of its members (the lead has no
    /// handle of its own then, #705).
    fn starts_set_drag(&self, origin: Pos2) -> bool {
        if self.extra_objects.is_empty() {
            return false;
        }
        let hit = self
            .annotation_at(origin)
            .map(ObjectRef::Annotation)
            .or_else(|| self.shape_at(origin).map(ObjectRef::Shape))
            .or_else(|| self.text_target_at(origin).map(ObjectRef::Text));
        hit.is_some_and(|hit| self.selected_object_set().contains(&hit))
    }

    fn member_at_start(&self, object: ObjectRef, spec: &PlotSpec) -> Option<Member> {
        match object {
            ObjectRef::Annotation(target) => {
                let drawn = self.drawn_annotation(target)?;
                let center = Pos2::new(drawn.center.0 as f32, drawn.center.1 as f32);
                Some(Member {
                    original: Moved::Annotation(target, target.get(spec)?.clone()),
                    start: (center, center),
                })
            }
            ObjectRef::Shape(target) => {
                let drawn = self.drawn_shape(target)?;
                Some(Member {
                    original: Moved::Shape(target, target.get(spec)?.clone()),
                    start: (
                        Pos2::new(drawn.p1.0 as f32, drawn.p1.1 as f32),
                        Pos2::new(drawn.p2.0 as f32, drawn.p2.1 as f32),
                    ),
                })
            }
            ObjectRef::Text(target) => {
                let drawn = self.drawn_text(target)?;
                let center = Pos2::new(drawn.center.0 as f32, drawn.center.1 as f32);
                let original = match target {
                    TextTarget::Legend { panel } => {
                        Moved::Legend(panel, self.legend_offset_at(target, center)?)
                    }
                    _ => {
                        let right = target
                            .anchor(spec)
                            .is_some_and(|anchor| anchor.axis == SeriesAxis::Right);
                        Moved::Text(target, self.text_anchor_at(target, right, center)?)
                    }
                };
                Some(Member {
                    original,
                    start: (center, center),
                })
            }
            _ => None,
        }
    }

    /// `member` moved by `delta` figure pixels, through its own transform.
    fn moved_member(&self, member: &Member, press: Pos2, delta: egui::Vec2) -> Option<Moved> {
        match &member.original {
            Moved::Annotation(target, original) => {
                let right = original.axis == SeriesAxis::Right;
                let panel = self
                    .last
                    .as_ref()?
                    .panels
                    .iter()
                    .find(|panel| panel.index == target.panel)?;
                let transform = PanelTransform::of_axis(panel, right)?;
                // From the pixel of the stored anchor, not of the rounded drawn
                // center: the gap is then exactly the pointer's.
                let (px, py) = transform
                    .data_to_pixel(original.x, original.y)
                    .unwrap_or((member.start.0.x as f64, member.start.0.y as f64));
                let (x, y) =
                    transform.pixel_to_data(px + f64::from(delta.x), py + f64::from(delta.y))?;
                Some(Moved::Annotation(
                    *target,
                    AnnotationSpec {
                        x,
                        y,
                        ..original.clone()
                    },
                ))
            }
            Moved::Shape(target, original) => {
                let shape = self
                    .shifted_shape_of(*target, original, press, press + delta)
                    .or_else(|| {
                        self.moved_shape(
                            *target,
                            original,
                            member.start.0 + delta,
                            member.start.1 + delta,
                        )
                    })?;
                Some(Moved::Shape(*target, shape))
            }
            // Kept as it was: no pointer travel, no new position to compute.
            Moved::Text(..) | Moved::Legend(..) if delta == egui::Vec2::ZERO => {
                Some(member.original.clone())
            }
            Moved::Text(target, anchor) => {
                let right = anchor.axis == SeriesAxis::Right;
                let anchor = self.text_anchor_at(*target, right, member.start.0 + delta)?;
                Some(Moved::Text(*target, anchor))
            }
            Moved::Legend(panel, _) => {
                let target = TextTarget::Legend { panel: *panel };
                let offset = self.legend_offset_at(target, member.start.0 + delta)?;
                Some(Moved::Legend(*panel, offset))
            }
        }
    }
}

/// The one event of a released set: a set is of one kind, so it holds either
/// free objects or linked texts. A linked text that did not move is left out,
/// so that it keeps its default place.
fn moved_event(members: &[Member], moved: &[Moved]) -> GraphEvent {
    if moved
        .iter()
        .any(|item| matches!(item, Moved::Text(..) | Moved::Legend(..)))
    {
        let (mut anchors, mut offsets) = (Vec::new(), Vec::new());
        for item in moved
            .iter()
            .filter(|now| !members.iter().any(|member| member.original == **now))
        {
            match item {
                Moved::Text(target, anchor) => anchors.push((*target, *anchor)),
                Moved::Legend(panel, offset) => offsets.push((*panel, *offset)),
                Moved::Annotation(..) | Moved::Shape(..) => {}
            }
        }
        return GraphEvent::LinkedTextsMoved { anchors, offsets };
    }
    let (mut annotations, mut shapes) = (Vec::new(), Vec::new());
    for item in moved {
        match item {
            Moved::Annotation(target, annotation) => {
                annotations.push((*target, annotation.clone()));
            }
            Moved::Shape(target, shape) => shapes.push((*target, shape.clone())),
            Moved::Text(..) | Moved::Legend(..) => {}
        }
    }
    GraphEvent::FreeObjectsMoved {
        annotations,
        shapes,
    }
}
