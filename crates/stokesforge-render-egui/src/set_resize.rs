//! Resizing a set of free texts and shapes by one box (#731).
//!
//! With several texts and shapes selected, one box with handles surrounds the
//! drawn members, a few pixels out so that the handles do not cover them.
//! Pulling a handle maps every member, in figure pixels, from where it stood
//! at the press: the objects and the gaps between them scale together (Shift
//! keeps the proportions, crossing the opposite edge mirrors, Ctrl keeps
//! every member on its own centre, the factors being those of the box about
//! its centre). A text only
//! has its centre mapped: its font never changes, it is never mirrored, and
//! its wrapping width, when it has one, follows. The gesture is
//! the set drag of [`crate::set_drag`], so it is one
//! [`crate::GraphEvent::FreeObjectsMoved`], one history entry.
//!
//! A direction in which the members' points (centres of texts, ends of
//! shapes) do not spread is **flat**: it has no handle and keeps a factor of
//! 1, so that nothing is divided by zero.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use stokesforge_plot::{AnnotationSpec, LegendPosition, PlotSpec, ShapeSpec};

use crate::shape_tools::{refixed_annotation, refixed_shape};
use stokesforge_render::PanelTransform;

use crate::set_drag::{Member, Moved};
use crate::shape_tools::{
    box_handles, resized_points, Handle, HANDLE_GRAB, HANDLE_HALF, SELECTION_BLUE,
};
use crate::{GraphView, ObjectRef, SelectionKind};

/// Distance, in screen pixels, between the members and the box. Above
/// [`HANDLE_GRAB`]: a press on a member stays a move.
const BOX_PAD: f32 = 9.0;
/// Smallest extent, in screen pixels, a pulled box keeps, so that a release on
/// the opposite edge does not merge the members.
const MIN_EXTENT: f32 = 8.0;
/// Spread of the points, in figure pixels, under which a direction is flat.
const FLAT: f32 = 1.0;

/// The box of a set, without its padding, in figure coordinates.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetBox {
    /// Around the drawn members: the box painted and its handles.
    outline: Rect,
    /// Around what the mapping moves (text centres, shape ends): anchor,
    /// pulled side and factors. The two are the same for shapes.
    points: Rect,
    flat_x: bool,
    flat_y: bool,
}

impl SetBox {
    /// The handles of the box grown by `pad`, those of a flat direction left
    /// out.
    fn handles(&self, pad: f32) -> Vec<(Handle, Pos2)> {
        let mut handles = box_handles(self.outline.expand(pad));
        handles.retain(|(handle, _)| {
            matches!(handle, Handle::Box(hx, hy)
                if (*hx == 0 || !self.flat_x) && (*hy == 0 || !self.flat_y))
        });
        handles
    }
}

/// A handle of the set box being pulled.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Resize {
    handle: Handle,
    from: SetBox,
}

/// The mapping of figure pixels of a pulled box: each side scales about
/// `anchor`, or each member about its own centre (`None`, Ctrl); a negative
/// factor mirrors.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetMap {
    anchor: Option<Pos2>,
    factor: Vec2,
}

impl SetMap {
    fn apply(&self, (x, y): (f64, f64), own: (f64, f64)) -> (f64, f64) {
        let (ax, ay) = self
            .anchor
            .map_or(own, |anchor| (f64::from(anchor.x), f64::from(anchor.y)));
        let side = |at: f64, anchor: f64, factor: f32| anchor + (at - anchor) * f64::from(factor);
        (side(x, ax, self.factor.x), side(y, ay, self.factor.y))
    }

    /// The wrapping width of a text rotated by `rotation` degrees, scaled
    /// by what the mapping does along the direction of the text.
    fn width(&self, width: f64, rotation: f64) -> f64 {
        let (sin, cos) = rotation.to_radians().sin_cos();
        let along = (f64::from(self.factor.x) * cos).hypot(f64::from(self.factor.y) * sin);
        if (along - 1.0).abs() < 1e-6 {
            return width;
        }
        (width * along).clamp(AnnotationSpec::MIN_WIDTH, 1.0)
    }

    /// The stored `(x, y)` of a member carried through the mapping; a coordinate
    /// whose pixel does not move keeps its exact value.
    fn data(
        &self,
        transform: &PanelTransform,
        corner: Option<LegendPosition>,
        (x, y): (f64, f64),
        drawn: Pos2,
        own: Option<(f64, f64)>,
    ) -> Option<(f64, f64)> {
        // From the pixel of the stored value, not of the rounded drawn point,
        // so that repeated gestures do not drift.
        let from = transform
            .object_to_pixel(corner, x, y)
            .unwrap_or((f64::from(drawn.x), f64::from(drawn.y)));
        let to = self.apply(from, own.unwrap_or(from));
        let (nx, ny) = transform.pixel_to_object(corner, to.0, to.1)?;
        let kept = |a: f64, b: f64| (a - b).abs() < 1e-6;
        Some((
            if kept(from.0, to.0) { x } else { nx },
            if kept(from.1, to.1) { y } else { ny },
        ))
    }
}

impl GraphView {
    /// The box of the selected set, from the last drawn figure: `None` unless
    /// several texts and shapes are selected and one of them is drawn. The
    /// points come from the stored values (`spec`, or the preview), through
    /// each member's own transform as in [`SetMap::data`]: a rounded drawn
    /// point as anchor would drift by the rounding times the factor.
    fn set_box(&self, spec: &PlotSpec) -> Option<SetBox> {
        let set = self.selected_object_set();
        if set.len() < 2
            || set
                .iter()
                .any(|object| object.kind() != SelectionKind::FreeObject)
        {
            return None;
        }
        let (mut outline, mut points) = (Rect::NOTHING, Rect::NOTHING);
        for object in set {
            match object {
                ObjectRef::Annotation(target) => {
                    let Some(drawn) = self.drawn_annotation(target) else {
                        continue;
                    };
                    let center = Pos2::new(drawn.center.0 as f32, drawn.center.1 as f32);
                    let half = egui::vec2(drawn.size.0 as f32, drawn.size.1 as f32) / 2.0;
                    let (sin, cos) = (drawn.rotation as f32).to_radians().sin_cos();
                    let stored = self
                        .set_preview
                        .iter()
                        .find_map(|moved| match moved {
                            Moved::Annotation(at, annotation) if *at == target => Some(annotation),
                            _ => None,
                        })
                        .or_else(|| target.get(spec));
                    let point = stored.map_or(center, |stored| {
                        self.stored_point(
                            target.panel,
                            stored.frame_corner,
                            (stored.x, stored.y),
                            center,
                        )
                    });
                    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let (u, v) = (sx * half.x, sy * half.y);
                        outline.extend_with(
                            center + egui::vec2(u * cos + v * sin, -u * sin + v * cos),
                        );
                    }
                    points.extend_with(point);
                }
                ObjectRef::Shape(target) => {
                    let Some(drawn) = self.drawn_shape(target) else {
                        continue;
                    };
                    let stored = self
                        .set_preview
                        .iter()
                        .find_map(|moved| match moved {
                            Moved::Shape(at, shape) if *at == target => Some(shape),
                            _ => None,
                        })
                        .or_else(|| target.get(spec));
                    let ends = [drawn.p1, drawn.p2].map(|p| Pos2::new(p.0 as f32, p.1 as f32));
                    let ends = stored.map_or(ends, |stored| {
                        let corner = stored.frame_corner;
                        let at = |data, drawn| self.stored_point(target.panel, corner, data, drawn);
                        [
                            at((stored.x1, stored.y1), ends[0]),
                            at((stored.x2, stored.y2), ends[1]),
                        ]
                    });
                    for end in ends {
                        outline.extend_with(end);
                        points.extend_with(end);
                    }
                }
                ObjectRef::Series(_) | ObjectRef::Group(_) | ObjectRef::Text(_) => {}
            }
        }
        (points.min.x <= points.max.x).then_some(SetBox {
            outline,
            points,
            flat_x: points.width() < FLAT,
            flat_y: points.height() < FLAT,
        })
    }

    /// The transform of layer `panel`, as last drawn.
    pub(crate) fn member_transform(&self, panel: usize) -> Option<PanelTransform> {
        let drawn = self
            .last
            .as_ref()?
            .panels
            .iter()
            .find(|drawn| drawn.index == panel)?;
        PanelTransform::of(drawn)
    }

    /// The figure pixel of the stored `(x, y)` of an object (data, or points
    /// from `corner`), `drawn` if it has none.
    pub(crate) fn stored_point(
        &self,
        panel: usize,
        corner: Option<LegendPosition>,
        (x, y): (f64, f64),
        drawn: Pos2,
    ) -> Pos2 {
        self.member_transform(panel)
            .and_then(|transform| transform.object_to_pixel(corner, x, y))
            .map_or(drawn, |(x, y)| Pos2::new(x as f32, y as f32))
    }

    /// The handle of the set box under the figure point `press`, a corner
    /// before a side.
    pub(crate) fn set_box_handle_at(&self, press: Pos2, spec: &PlotSpec) -> Option<Resize> {
        let scale = self.display_scale()?;
        let from = self.set_box(spec)?;
        from.handles(BOX_PAD / scale)
            .into_iter()
            .map(|(handle, at)| (handle, (at - press).length() * scale))
            .filter(|(_, distance)| *distance <= HANDLE_GRAB)
            .min_by(|a, b| {
                let side =
                    |handle: Handle| matches!(handle, Handle::Box(hx, hy) if hx == 0 || hy == 0);
                side(a.0).cmp(&side(b.0)).then(a.1.total_cmp(&b.1))
            })
            .map(|(handle, _)| Resize { handle, from })
    }

    /// The mapping given by the pointer, moved by `delta` figure pixels since
    /// the press. `centred` (Ctrl): the factors are those of the box scaled
    /// about its centre, and each member then scales about its own.
    pub(crate) fn set_map(
        &self,
        resize: &Resize,
        delta: Vec2,
        shift: bool,
        centred: bool,
    ) -> SetMap {
        let Resize { handle, from } = *resize;
        let rect = from.points;
        let (hx, hy) = match handle {
            Handle::Box(hx, hy) => (hx, hy),
            Handle::Endpoint(_) => (0, 0),
        };
        let side = |h: i8, low: f32, high: f32| match h {
            -1 => (low, high),
            1 => (high, low),
            _ => ((low + high) / 2.0, (low + high) / 2.0),
        };
        let (pulled_x, anchor_x) = side(hx, rect.left(), rect.right());
        let (pulled_y, anchor_y) = side(hy, rect.top(), rect.bottom());
        let shift = shift && !from.flat_x && !from.flat_y;
        let (a, b) = resized_points(
            (rect.min, rect.max),
            handle,
            Pos2::new(pulled_x, pulled_y) + delta,
            shift,
            centred,
        );
        let smallest = MIN_EXTENT / self.display_scale().unwrap_or(1.0);
        // A box already smaller than the minimum is not blown up.
        let mut floor = egui::vec2(
            (smallest / rect.width()).min(1.0),
            (smallest / rect.height()).min(1.0),
        );
        if shift {
            floor = Vec2::splat(floor.max_elem());
        }
        let factor = |flat: bool, pulled: f32, start: f32, floor: f32| {
            if flat {
                return 1.0;
            }
            let factor = pulled / start;
            if factor.abs() < floor {
                floor.copysign(factor)
            } else {
                factor
            }
        };
        SetMap {
            anchor: (!centred).then_some(Pos2::new(anchor_x, anchor_y)),
            factor: egui::vec2(
                factor(from.flat_x, b.x - a.x, rect.width(), floor.x),
                factor(from.flat_y, b.y - a.y, rect.height(), floor.y),
            ),
        }
    }

    /// `member` through `map`, on its own axes.
    pub(crate) fn resized_member(&self, member: &Member, map: &SetMap) -> Option<Moved> {
        match &member.original {
            Moved::Annotation(target, original) => {
                let transform = self.member_transform(target.panel)?;
                // A text's own centre is its point: Ctrl leaves it there.
                let (x, y) = map.data(
                    &transform,
                    original.frame_corner,
                    (original.x, original.y),
                    member.start.0,
                    None,
                )?;
                Some(Moved::Annotation(
                    *target,
                    refixed_annotation(
                        &transform,
                        AnnotationSpec {
                            x,
                            y,
                            width: original
                                .width
                                .map(|width| map.width(width, original.effective_rotation())),
                            ..original.clone()
                        },
                    ),
                ))
            }
            Moved::Shape(target, original) => {
                let transform = self.member_transform(target.panel)?;
                let (first, second) = ((original.x1, original.y1), (original.x2, original.y2));
                let corner = original.frame_corner;
                let pixel = |(x, y): (f64, f64), drawn: Pos2| {
                    transform
                        .object_to_pixel(corner, x, y)
                        .unwrap_or((f64::from(drawn.x), f64::from(drawn.y)))
                };
                let (a, b) = (pixel(first, member.start.0), pixel(second, member.start.1));
                let own = Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
                let (x1, y1) = map.data(&transform, corner, first, member.start.0, own)?;
                let (x2, y2) = map.data(&transform, corner, second, member.start.1, own)?;
                Some(Moved::Shape(
                    *target,
                    refixed_shape(
                        &transform,
                        ShapeSpec {
                            x1,
                            y1,
                            x2,
                            y2,
                            ..original.clone()
                        },
                    ),
                ))
            }
            // A set of titles and legends has no box (#732).
            Moved::Text(..) | Moved::Legend(..) => None,
        }
    }

    /// The box of the set and its handles, over the figure.
    pub(crate) fn paint_set_box(&self, painter: &Painter, spec: &PlotSpec) {
        let (Some(display), Some(scale), Some(set)) =
            (self.display_rect, self.display_scale(), self.set_box(spec))
        else {
            return;
        };
        let pad = BOX_PAD / scale;
        let handles = set.handles(pad);
        if handles.is_empty() {
            return;
        }
        let to_screen = |p: Pos2| display.min + p.to_vec2() * scale;
        let stroke = Stroke::new(1.0, SELECTION_BLUE);
        let rect = set.outline.expand(pad);
        painter.add(Shape::closed_line(
            [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ]
            .map(to_screen)
            .to_vec(),
            stroke,
        ));
        for (_, at) in handles {
            let square = Rect::from_center_size(to_screen(at), Vec2::splat(HANDLE_HALF * 2.0));
            painter.rect_filled(square, 0.0, Color32::WHITE);
            painter.rect_stroke(square, 0.0, stroke, StrokeKind::Middle);
        }
    }
}
