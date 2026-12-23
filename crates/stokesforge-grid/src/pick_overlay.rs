//! The column-pick layer of a grid (#630): while a pick is on, one surface over
//! the table takes every click, so that nothing below selects, edits, resizes or
//! drags. Cut out of the shell's `pick_mode.rs` (the rest of that file names
//! `StokesForgeApp`): the layer paints over the grid, so the grid draws it.

use stokesforge_app_state::analysis::aux_refusal_text;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::NodeId;

/// The columns of a sheet, as the grid painted them: `(column, left, right)`.
type Extents<'a> = &'a [(NodeId, f32, f32)];

/// The pick layer of a grid, docked or detached: one surface over the table
/// that takes every click, so that nothing below selects, edits, resizes or
/// drags. A click selects the column under the pointer, a double click anywhere
/// in it (letter, header rows or cells) picks it at once; a refused column says
/// why on hover. The selected column is painted by the grid itself, like any
/// selected column.
pub(crate) fn grid_overlay(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    grid_rect: egui::Rect,
    extents: Extents<'_>,
) {
    let id = ui.id().with(("stokesforge_pick_overlay", sheet));
    let response = ui.interact(grid_rect, id, egui::Sense::click_and_drag());
    let hover = response.hover_pos().filter(|pos| grid_rect.contains(*pos));
    let spans = spans_of(extents, ui.spacing().item_spacing.x);
    let hovered = hover.and_then(|pos| column_at(&spans, pos.x));
    let Some(column) = hovered else {
        return;
    };
    // A drag across the columns selects the range dragged over (#644): from the
    // column where the press began to the one under the pointer, whatever the
    // verdict of the columns in between (the state leaves the refused ones out).
    if response.drag_started_by(egui::PointerButton::Primary) {
        let start = ui
            .input(|input| input.pointer.press_origin())
            .and_then(|pos| column_at(&spans, pos.x))
            .unwrap_or(column);
        ui.data_mut(|data| data.insert_temp(id.with("drag_from"), start));
        actions.push(Action::SelectPickColumn(start));
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let from = ui.data(|data| data.get_temp::<NodeId>(id.with("drag_from")));
        if let Some(from) = from {
            let last = ui.data(|data| data.get_temp::<(NodeId, NodeId)>(id.with("drag_last")));
            if last != Some((from, column)) {
                ui.data_mut(|data| data.insert_temp(id.with("drag_last"), (from, column)));
                actions.push(Action::SelectPickRange { from, to: column });
            }
        }
        return;
    }
    ui.data_mut(|data| data.remove::<(NodeId, NodeId)>(id.with("drag_last")));
    // Ctrl and Shift only mean something while picking references (#644); for
    // the other purpose they are a plain click.
    let references = state.picking_references();
    let modifiers = ui.input(|input| input.modifiers);
    match state.pick_verdict(column) {
        Err(refusal) => {
            response.on_hover_text_at_pointer(aux_refusal_text(refusal));
        }
        Ok(()) => {
            if response.clicked() {
                // The anchor of a Shift+click is resolved by the state, never
                // read here: two clicks in one frame would lose it.
                if references && modifiers.command {
                    actions.push(Action::TogglePickColumn(column));
                } else if references && modifiers.shift {
                    actions.push(Action::ExtendPickRange(column));
                } else if response.double_clicked() || clicked_again(ui, id, column) {
                    actions.push(Action::PickColumnNow(column));
                } else {
                    actions.push(Action::SelectPickColumn(column));
                }
            }
        }
    }
}

/// The column whose span holds `x`.
fn column_at(spans: &[(NodeId, f32, f32)], x: f32) -> Option<NodeId> {
    spans
        .iter()
        .find(|(_, left, right)| x >= *left && x < *right)
        .map(|(column, ..)| *column)
}

/// Is this click the second one, in time, on `column` of the pick layer `id`?
/// egui counts a click made less than 0.6 s after the click two clicks before as
/// a *triple* click, wherever that one was: a double click on a letter right
/// after any other double click (opening the workbook from the Project Manager,
/// say) is then no double click for `Response::double_clicked`. The layer keeps
/// the last click itself. A click ends the memory when it is the second.
fn clicked_again(ui: &egui::Ui, id: egui::Id, column: NodeId) -> bool {
    let now = ui.input(|input| input.time);
    let delay = ui
        .ctx()
        .options(|options| options.input_options.max_double_click_delay);
    let memory = id.with("last_click");
    let again = ui
        .data(|data| data.get_temp::<(NodeId, f64)>(memory))
        .is_some_and(|(last, at)| last == column && now - at < delay);
    ui.data_mut(|data| {
        if again {
            data.remove::<(NodeId, f64)>(memory);
        } else {
            data.insert_temp(memory, (column, now));
        }
    });
    again
}

/// The horizontal span each column answers for: its cells and half the gap to
/// the next one, so that the pointer between two columns still picks one.
fn spans_of(extents: Extents<'_>, gap: f32) -> Vec<(NodeId, f32, f32)> {
    extents
        .iter()
        .enumerate()
        .map(|(index, (column, left, right))| {
            let right = extents
                .get(index + 1)
                .map_or(*right + gap, |(_, next_left, _)| *next_left);
            (*column, *left, right)
        })
        .collect()
}
