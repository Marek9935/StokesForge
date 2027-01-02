//! Free texts and shapes fixed to the plot frame (#775): the "Move with Data"
//! tick and the hand-over of the objects of a deleted axis layer. Both convert
//! coordinates through drawn layers ([`PanelTransform`]), never through
//! guessed ranges.

use stokesforge_plot::{AnnotationSpec, PanelSpec, PlotSpec, ShapeSpec};
use stokesforge_render::PanelTransform;

use crate::object_manager::VisibilityTarget;

/// Each drawn layer of a figure, by its index in [`PlotSpec::panels`].
pub type LayerTransforms = [(usize, PanelTransform)];

fn of(transforms: &LayerTransforms, layer: usize) -> Option<&PanelTransform> {
    transforms
        .iter()
        .find(|(index, _)| *index == layer)
        .map(|(_, transform)| transform)
}

/// The tick of "Move with Data" for the texts and shapes among `targets`: on
/// only if all of them move with the data; `None` if there is none.
pub fn moves_with_data(spec: &PlotSpec, targets: &[VisibilityTarget]) -> Option<bool> {
    targets
        .iter()
        .filter_map(|target| match target {
            VisibilityTarget::Annotation(a) => a.get(spec).map(|a| a.frame_corner.is_none()),
            VisibilityTarget::Shape(s) => s.get(spec).map(|s| s.frame_corner.is_none()),
            _ => None,
        })
        .fold(None, |all, one| Some(all.unwrap_or(true) && one))
}

/// `annotation` moving with the data or fixed to the frame, where it is now;
/// `None` if it cannot be (a value an axis cannot show).
pub fn set_annotation(
    transform: &PanelTransform,
    annotation: &AnnotationSpec,
    move_with_data: bool,
) -> Option<AnnotationSpec> {
    let point = (annotation.x, annotation.y);
    let (frame_corner, [(x, y), _]) =
        transform.with_move_with_data(annotation.frame_corner, [point; 2], move_with_data)?;
    Some(AnnotationSpec {
        frame_corner,
        x,
        y,
        ..annotation.clone()
    })
}

/// [`set_annotation`] for a shape.
pub fn set_shape(
    transform: &PanelTransform,
    shape: &ShapeSpec,
    move_with_data: bool,
) -> Option<ShapeSpec> {
    let points = [(shape.x1, shape.y1), (shape.x2, shape.y2)];
    let (frame_corner, [(x1, y1), (x2, y2)]) =
        transform.with_move_with_data(shape.frame_corner, points, move_with_data)?;
    Some(ShapeSpec {
        frame_corner,
        x1,
        y1,
        x2,
        y2,
        ..shape.clone()
    })
}

/// Applies the tick to the texts and shapes among `targets`. Returns `false`
/// if one of them could not be converted; it is left as it is.
pub fn set_move_with_data(
    spec: &mut PlotSpec,
    targets: &[VisibilityTarget],
    move_with_data: bool,
    transforms: &LayerTransforms,
) -> bool {
    let mut all = true;
    for target in targets {
        match target {
            VisibilityTarget::Annotation(at) => {
                let Some(annotation) = at.get(spec) else {
                    continue;
                };
                let converted = of(transforms, at.panel)
                    .and_then(|t| set_annotation(t, annotation, move_with_data));
                match converted {
                    Some(annotation) => {
                        at.set(spec, annotation);
                    }
                    None => all = false,
                }
            }
            VisibilityTarget::Shape(at) => {
                let Some(shape) = at.get(spec) else {
                    continue;
                };
                let converted =
                    of(transforms, at.panel).and_then(|t| set_shape(t, shape, move_with_data));
                match converted {
                    Some(shape) => {
                        at.set(spec, shape);
                    }
                    None => all = false,
                }
            }
            _ => {}
        }
    }
    all
}

/// Appends the texts and shapes of the deleted axis layer `removed` to layer
/// `base` of `spec` (the graph without it), at the same place on the plot
/// frame: one that moves with the data is read on the axes of `removed`
/// (`old`) and written on those of `base` (`new`); a fixed one keeps its
/// numbers, the frame being the same. One that has no value on the new axes
/// keeps its numbers too.
pub fn hand_over_objects(
    spec: &mut PlotSpec,
    base: usize,
    removed: &PanelSpec,
    old: Option<&PanelTransform>,
    new: &LayerTransforms,
) {
    let Some(layer) = spec.panels.get_mut(base) else {
        return;
    };
    let new = of(new, base);
    let moved = |(x, y): (f64, f64)| {
        let (old, new) = (old?, new?);
        let (px, py) = old.object_to_pixel(None, x, y)?;
        let (from, _) = old.frame();
        let (to, _) = new.frame();
        new.pixel_to_object(None, to.0 + px - from.0, to.1 + py - from.1)
    };
    layer.shapes.extend(removed.shapes.iter().map(|shape| {
        let mut shape = shape.clone();
        if shape.frame_corner.is_none() {
            if let (Some(a), Some(b)) = (moved((shape.x1, shape.y1)), moved((shape.x2, shape.y2))) {
                ((shape.x1, shape.y1), (shape.x2, shape.y2)) = (a, b);
            }
        }
        shape
    }));
    layer
        .annotations
        .extend(removed.annotations.iter().map(|annotation| {
            let mut annotation = annotation.clone();
            if annotation.frame_corner.is_none() {
                if let Some((x, y)) = moved((annotation.x, annotation.y)) {
                    (annotation.x, annotation.y) = (x, y);
                }
            }
            annotation
        }));
}
