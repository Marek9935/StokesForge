//! The common look of a list field (#234, S-N1/S-N9): a single frame, a
//! **filled arrow inside**, on the right — the one of egui's `ComboBox`.
//!
//! The `ComboBox` keeps its own drawing (egui); this module takes over its
//! arrow so that `number_field` no longer diverges from it.

/// Room reserved to the right of the text for the arrow, in points.
pub(crate) const ARROW_ROOM: f32 = 18.0;

/// The arrow's rectangle, inside `field` on the right.
pub(crate) fn arrow_rect(field: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(field.right() - ARROW_ROOM, field.top()),
        field.right_bottom(),
    )
}

/// Paints the filled arrow (downward triangle) in `rect`, hover tint
/// included.
pub(crate) fn paint_arrow(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
    let color = ui.style().interact(response).fg_stroke.color;
    let triangle = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width() * 0.45, rect.height() * 0.3),
    );
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            triangle.left_top(),
            triangle.right_top(),
            triangle.center_bottom(),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_is_inside_the_field_frame() {
        let field = egui::Rect::from_min_size(egui::pos2(10.0, 5.0), egui::vec2(80.0, 20.0));
        let arrow = arrow_rect(field);
        assert!(field.contains_rect(arrow));
        assert_eq!(arrow.right(), field.right());
    }
}
