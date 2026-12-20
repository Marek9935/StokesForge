//! The shell of the pick mode (#630): what the state cannot know.
//!
//! The mode itself lives in `stokesforge_app_state::state::pick` (the form
//! steps aside, the whitelist of actions, the selection). This module is what
//! the windows paint and the workspace gives back:
//!
//! - **the published view** ([`publish`]): the root and every detached window
//!   publish "the mode is on, N gestures refused so far" into the egui
//!   `Context`, the channel all the viewports share, so that a window reads it
//!   without the application lock and paints its frame;
//! - **the frame** ([`paint_frame`]): a violet border
//!   ([`theme::pick_mode_stroke`]) around the whole content of each window,
//!   main and detached, which flashes dark red like a blocked modal when an
//!   action is refused (the count moved);
//! - **Esc** ([`take_escape`]): read first in every viewport, it ends the pick
//!   and nothing else;
//! - **the hint** ([`show_hint`]): a small overlay in a corner of the main
//!   window, never in a detached window's band;
//! - **the grid** ([`grid_overlay`]): while picking, a click in a column letter,
//!   header rows or cell selects the column instead of editing; a double click
//!   anywhere in the column picks it at once;
//!
//! Nothing is given back when the mode ends: the windows opened, closed, moved or
//! maximized to browse stay as they are. Closing, moving and maximizing work as
//! usual; only Detach and Reattach are greyed out (a window cannot change its
//! kind in the middle of the pick).

use eframe::egui;
use stokesforge_app_state::analysis::aux_refusal_text;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::NodeId;

use super::{dialogs, StokesForgeApp};
use crate::theme;
use stokesforge_app_state::tr;

/// What a viewport knows of the mode: it is on, and how many gestures it has
/// refused (the frame flashes when this moves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PickView {
    refusals: u64,
}

fn view_id() -> egui::Id {
    egui::Id::new("stokesforge_pick_view")
}

fn flash_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::new(("stokesforge_pick_flash", viewport))
}

fn seen_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::new(("stokesforge_pick_seen", viewport))
}

/// Publishes the mode for every viewport (`None` when it is off).
pub(super) fn publish(ctx: &egui::Context, state: &AppState) {
    let view = state.picking().then(|| PickView {
        refusals: state.pick_refusal_count(),
    });
    ctx.data_mut(|data| data.insert_temp(view_id(), view));
}

/// For the tests of the windows: the mode is on for this context.
#[cfg(test)]
pub(super) fn publish_for_test(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(view_id(), Some(PickView { refusals: 0 })));
}

fn view(ctx: &egui::Context) -> Option<PickView> {
    ctx.data(|data| data.get_temp::<Option<PickView>>(view_id()))
        .flatten()
}

/// Is the mode on, as this viewport last read it?
pub(super) fn active(ctx: &egui::Context) -> bool {
    view(ctx).is_some()
}

/// Esc, taken before any other reader of the keys: it ends the pick and does
/// nothing else (no cell, no field, no layer sees it).
pub(super) fn take_escape(ctx: &egui::Context) -> Option<Action> {
    if !active(ctx) {
        return None;
    }
    ctx.input_mut(|input| input.consume_shortcut(&super::shortcuts::KEY_ESCAPE))
        .then_some(Action::CancelPick)
}

/// The frame of the mode around the whole content of this window, flashing when
/// a gesture was refused since the last paint. Called last in each pass; when the
/// mode is off it only forgets its memory.
pub(super) fn paint_frame(ctx: &egui::Context, state: &AppState) {
    publish(ctx, state);
    let viewport = ctx.viewport_id();
    let Some(view) = view(ctx) else {
        ctx.data_mut(|data| {
            data.remove::<f64>(flash_id(viewport));
            data.remove::<u64>(seen_id(viewport));
        });
        return;
    };
    let now = ctx.input(|input| input.time);
    let seen = ctx.data(|data| data.get_temp::<u64>(seen_id(viewport)));
    ctx.data_mut(|data| {
        // The first paint of a window only learns the count: nothing was refused
        // in it yet.
        if seen.is_some_and(|seen| seen != view.refusals) {
            data.insert_temp(flash_id(viewport), now);
        }
        data.insert_temp(seen_id(viewport), view.refusals);
    });
    let flash = ctx
        .data(|data| data.get_temp::<f64>(flash_id(viewport)))
        .and_then(|start| dialogs::flash_intensity(now - start));
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("stokesforge_pick_frame"),
    ));
    let rect = ctx.content_rect();
    painter.rect_stroke(
        rect,
        0.0,
        theme::pick_mode_stroke(),
        egui::StrokeKind::Inside,
    );
    if let Some(intensity) = flash {
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(
                theme::pick_mode_stroke().width,
                theme::blocked_flash_color().gamma_multiply(intensity as f32),
            ),
            egui::StrokeKind::Inside,
        );
        ctx.request_repaint();
    }
}

/// The hint, in the main window only: what is picked and why, the selected
/// column when there is one, "Use This Column" (grey until then) and how to
/// leave. A small overlay in the bottom right corner above the status bar: it
/// covers as little as possible and the rest stays clickable.
pub(super) fn show_hint(ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) {
    if !state.picking() {
        return;
    }
    let selected = state.pick_selected_text();
    egui::Area::new(egui::Id::new("stokesforge_pick_hint"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -38.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .stroke(theme::pick_mode_stroke())
                .show(ui, |ui| {
                    ui.label(state.pick_prompt());
                    ui.horizontal(|ui| {
                        if let Some(name) = &selected {
                            ui.label(theme::bold(tr!("analysis-pick-selected", name = name)));
                        }
                        let use_button = ui
                            .add_enabled(
                                selected.is_some(),
                                egui::Button::new(if state.pick_selects_many() {
                                    tr!("analysis-pick-use-many")
                                } else {
                                    tr!("analysis-pick-use")
                                }),
                            )
                            .on_disabled_hover_text(tr!("analysis-pick-use", "disabled"));
                        if use_button.clicked() {
                            actions.push(Action::ConfirmPick);
                        }
                        ui.label(theme::dimmed_text(state.pick_escape_text()));
                    });
                });
        });
}

/// The columns of a sheet, as the grid painted them: `(column, left, right)`.
type Extents<'a> = &'a [(NodeId, f32, f32)];

/// The pick layer of a grid, docked or detached: one surface over the table
/// that takes every click, so that nothing below selects, edits, resizes or
/// drags. A click selects the column under the pointer, a double click anywhere
/// in it (letter, header rows or cells) picks it at once; a refused column says
/// why on hover. The selected column is painted by the grid itself, like any
/// selected column.
pub(super) fn grid_overlay(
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
    // Ctrl+click adds a reference while the mode picks references (#644): the
    // tooltip says what that gesture would do.
    let adds = state.picking_references() && ui.input(|input| input.modifiers.command);
    let verdict = if adds {
        state.pick_add_verdict(column)
    } else {
        state.pick_verdict(column)
    };
    match verdict {
        Err(refusal) => {
            response.on_hover_text_at_pointer(aux_refusal_text(refusal));
        }
        Ok(()) => {
            if response.clicked() {
                if adds {
                    actions.push(Action::PickColumnAdd(column));
                } else if ui.input(|input| input.modifiers.shift) {
                    // Shift+click: from the anchor to this column (#644).
                    let from = state.pick_anchor().unwrap_or(column);
                    actions.push(Action::SelectPickRange { from, to: column });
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

impl StokesForgeApp {
    /// The windows are woken when the mode starts or ends, so that each one
    /// paints its frame or drops it. Called by the root after the actions of
    /// its pass are dispatched.
    pub(super) fn follow_pick_mode(&mut self, ctx: &egui::Context) {
        let on = self.state.picking();
        if on != self.pick_was_on {
            self.pick_was_on = on;
            self.wake_everything(ctx);
        }
    }

    /// Every open window paints again (the frame appears, flashes or goes).
    pub(super) fn wake_everything(&self, ctx: &egui::Context) {
        ctx.request_repaint();
        for viewport in self.open_viewports() {
            ctx.request_repaint_of(viewport);
        }
    }

    /// Wakes the windows when the mode refused something since the last time,
    /// so that each one flashes its frame.
    pub(super) fn wake_pick_flash(&mut self, ctx: &egui::Context) {
        let count = self.state.pick_refusal_count();
        if count != self.pick_refusals_told {
            self.pick_refusals_told = count;
            self.wake_everything(ctx);
        }
    }

    /// The start of every pass, in the root and in each detached window: the
    /// view is published, Esc ends the pick.
    pub(super) fn pick_pass_start(&mut self, ctx: &egui::Context) -> Option<Action> {
        publish(ctx, &self.state);
        take_escape(ctx)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::super::tab::Tab;
    use super::super::test_support::bench::{Bench, Pass};
    use super::super::test_support::key;
    use super::super::window_band;
    use super::*;
    use stokesforge_app_state::analysis::Preset;

    /// The detached workbook of the bench with a correction of its second column
    /// open and the pick mode on; returns the first column, an acceptable
    /// reference, and the second.
    fn picking() -> (Bench, NodeId, NodeId) {
        let mut bench = Bench::with_detached_book();
        bench.start_book();
        let state = &mut bench.app.state;
        let book = state.books()[0].0;
        let sheet = state.worksheets_of(book)[0].0;
        let columns = state.sheet_column_ids(sheet);
        let (reference, analysed) = (columns[0], columns[1]);
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Correct,
            sheet,
            columns: vec![analysed],
        });
        state.dispatch(Action::StartAuxPick);
        assert!(state.picking());
        (bench, reference, analysed)
    }

    fn band_in_book(bench: &Bench) -> Option<String> {
        window_band::text_at(&bench.ctx, bench.book_id(), Instant::now()).map(|(text, _)| text)
    }

    /// Case 1. A detached workbook takes part in the pick: its pick actions are
    /// accepted, an edit is refused without a message (no band), counted so that
    /// its frame flashes, and the project does not move. Witness: the gate of the
    /// state removed makes the edit run; a dialog gate would band every pick.
    #[test]
    fn a_detached_workbook_picks_and_its_edits_are_refused_without_a_band() {
        let (mut bench, reference, analysed) = picking();
        let id = bench.book_id();
        bench.act_in(id, Action::SelectPickColumn(reference));
        assert_eq!(
            bench.app.state.pick_mode().and_then(|pick| pick.selected()),
            Some(reference)
        );
        let revision = bench.app.state.revision();
        let refused = bench.app.state.pick_refusal_count();
        bench.act_in(
            id,
            Action::CommitCell {
                column: analysed,
                row: 0,
                text: "9".into(),
            },
        );
        assert_eq!(bench.app.state.pick_refusal_count(), refused + 1);
        assert_eq!(bench.app.state.revision(), revision, "nothing was written");
        assert_eq!(band_in_book(&bench), None, "no message, no band");
        assert!(bench.app.state.picking());
        bench.act_in(id, Action::ConfirmPick);
        assert!(!bench.app.state.picking());
        let form = bench.app.state.analysis_form().unwrap();
        assert_eq!(form.aux.as_ref().map(|aux| aux.y), Some(reference));
    }

    /// Case 2. Esc in a detached window ends the pick and nothing else; its frame
    /// is violet while the mode is on and gone after. Witness: without the wiring
    /// of `pick_pass_start` in the detached pass the pick stays on.
    #[test]
    fn escape_in_a_detached_workbook_ends_the_pick_and_its_frame_goes() {
        let (mut bench, _, _) = picking();
        let id = bench.book_id();
        let has_frame = |output: &egui::FullOutput| {
            output.shapes.iter().any(|painted| {
                matches!(&painted.shape, egui::Shape::Rect(rect)
                    if rect.stroke.color == theme::pick_mode_stroke().color)
            })
        };
        bench.root(Pass::root());
        let output = bench.child_in(id, Pass::child());
        assert!(has_frame(&output), "the detached window is framed");
        let output = bench.child_in(id, Pass::child().events(vec![key(egui::Key::Escape)]));
        assert!(!bench.app.state.picking(), "Esc ended the pick");
        assert!(bench.app.state.analysis_form().is_some());
        assert!(!has_frame(&output), "the frame goes with the mode");
    }

    /// Case 3. The workspace is left as it is when the pick ends, by "Use This
    /// Column" as by Esc: a window opened while browsing is still open, one moved
    /// stays where it was put, one maximized stays maximized, and the geometry
    /// is written like any window move outside the pick. Witness: restoring the
    /// windows at the end closes the graph again.
    #[test]
    fn the_workspace_is_left_as_it_is_when_the_pick_ends() {
        for end in [Action::CancelPick, Action::ConfirmPick] {
            let (mut bench, reference, _) = picking();
            let graph = Tab::Graph(bench.graph);
            let book = Tab::Book(bench.book());
            let app = &mut *bench.app;
            app.floating_tabs.retain(|tab| *tab != graph);
            app.state.dispatch(Action::SelectPickColumn(reference));
            app.follow_pick_mode(&egui::Context::default());
            // Browsing: a window opens, another moves, a third is maximized.
            app.open_tab(graph);
            app.window_positions.insert(graph, egui::pos2(300.0, 200.0));
            app.maximized_tab = Some(book);
            let geometry = app.state.snapshot().geometry_revision;
            app.sync_window_views();
            app.state.dispatch(end);
            app.follow_pick_mode(&egui::Context::default());
            assert!(!app.state.picking());
            assert!(app.floating_tabs.contains(&graph), "witness: restore ran");
            assert_eq!(
                app.window_positions.get(&graph).copied(),
                Some(egui::pos2(300.0, 200.0))
            );
            assert_eq!(app.maximized_tab, Some(book), "still maximized");
            assert!(
                app.state.snapshot().geometry_revision >= geometry,
                "the geometry sync ran during the pick"
            );
        }
    }

    /// Case 4. Closing a window during the pick is navigation: it closes. The
    /// pick goes on. Witness: refusing the close while picking keeps the window.
    #[test]
    fn closing_a_window_while_picking_is_accepted() {
        let (mut bench, _, _) = picking();
        let graph = Tab::Graph(bench.graph);
        let app = &mut *bench.app;
        app.open_tab(graph);
        let refused = app.state.pick_refusal_count();
        app.close_floating_tabs(vec![graph]);
        assert!(!app.floating_tabs.contains(&graph), "closed");
        assert_eq!(app.state.pick_refusal_count(), refused, "not a refusal");
        assert!(app.state.picking(), "the pick goes on");
    }
}
