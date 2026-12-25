//! Dragging a set of free texts and shapes together (#705).
//!
//! A primary drag that starts on a **member** of a selection of several texts
//! and shapes moves the whole set; one that starts elsewhere keeps its single
//! path (the object alone moves and becomes the selection). The resize
//! handles stay on the lead: a drag from one resizes the lead alone.
//!
//! Same principle as one text (#35): the previews live in the view
//! (`set_preview`), set on the clone of the spec when the figure is built, and
//! **one** [`GraphEvent::FreeObjectsMoved`] is sent on release, so the whole
//! gesture is one history entry. Each member goes through **its own**
//! transform (right Y axis, logarithmic axes): the gap is a pixel gap, so
//! every member shows the same move on screen. A shape on linear axes carries
//! the gap in data instead, to keep its exact size.

use egui::{PointerButton, Pos2, Response};
use stokesforge_plot::{AnnotationRef, AnnotationSpec, PlotSpec, SeriesAxis, ShapeRef, ShapeSpec};
use stokesforge_render::PanelTransform;

use crate::{GraphEvent, GraphView, ObjectRef};

/// A moved member, as the figure previews it and the event carries it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Moved {
    Annotation(AnnotationRef, AnnotationSpec),
    Shape(ShapeRef, ShapeSpec),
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
        }
    }
}

/// One member of the set being dragged.
#[derive(Debug, Clone)]
struct Member {
    /// Its version at the start of the gesture.
    original: Moved,
    /// Drawn center of a text, or the two points of a shape, in figure
    /// coordinates, at the start of the gesture.
    start: (Pos2, Pos2),
}

/// A drag of a set of texts and shapes, in progress.
#[derive(Debug, Clone)]
pub(crate) struct SetDrag {
    /// Press point, in figure coordinates.
    press: Pos2,
    members: Vec<Member>,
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

    /// Dragging a set of texts and shapes. Returns `true` if the gesture is a
    /// drag of the set (the single-object paths and the navigation then do
    /// nothing with it).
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
                let (mut annotations, mut shapes) = (Vec::new(), Vec::new());
                for item in &moved {
                    match item {
                        Moved::Annotation(target, annotation) => {
                            annotations.push((*target, annotation.clone()));
                        }
                        Moved::Shape(target, shape) => shapes.push((*target, shape.clone())),
                    }
                }
                // Put back: `hold_preview` keeps it until the model changes.
                self.set_preview = moved;
                self.events.push(GraphEvent::FreeObjectsMoved {
                    annotations,
                    shapes,
                });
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
            // Only the first frame of a drag, and only when no other drag is
            // running: a resize of the lead that passes over a member must
            // stay a resize (#705).
            if !response.drag_started_by(PointerButton::Primary) || self.another_drag_runs() {
                return false;
            }
            let origin = pos - response.drag_delta();
            if !self.starts_set_drag(origin) {
                return false;
            }
            let Some(press) = self.figure_position(origin) else {
                return false;
            };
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
            self.set_drag = Some(SetDrag { press, members });
        }
        let Some(drag) = self.set_drag.clone() else {
            return false;
        };
        let Some(current) = self.figure_position(pos) else {
            return true;
        };
        let delta = current - drag.press;
        let preview: Vec<Moved> = drag
            .members
            .iter()
            .map(|member| {
                self.moved_member(member, drag.press, delta)
                    .unwrap_or_else(|| member.original.clone())
            })
            .collect();
        self.set_set_preview(preview);
        true
    }

    /// True if a drag of a single object, of a title or of a bar is running.
    fn another_drag_runs(&self) -> bool {
        self.annotation_drag.is_some()
            || self.shape_drag.is_some()
            || self.text_drag.is_some()
            || self.bar_drag.is_some()
    }

    /// True if a press at `origin` (egui points) starts the drag of the set: a
    /// set of several, a press on one of its members, and not on a handle of
    /// the lead (that one resizes the lead alone, #705).
    fn starts_set_drag(&self, origin: Pos2) -> bool {
        if self.extra_objects.is_empty() {
            return false;
        }
        if self
            .selected_annotation
            .is_some_and(|lead| self.width_handle_at(lead, origin))
        {
            return false;
        }
        if self.shape_handle_at(origin) {
            return false;
        }
        let hit = self
            .annotation_at(origin)
            .map(ObjectRef::Annotation)
            .or_else(|| self.shape_at(origin).map(ObjectRef::Shape));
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
        }
    }
}
