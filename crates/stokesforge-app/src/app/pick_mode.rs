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
//! - **the grid**: while picking, a click in a column letter, header rows or cell
//!   selects the column instead of editing; a double click anywhere in the column
//!   picks it at once. That layer is drawn by the grid crate
//!   (`stokesforge_grid`, `pick_overlay`, #700);
//!
//! Nothing is given back when the mode ends: the windows opened, closed, moved or
//! maximized to browse stay as they are. Closing, moving and maximizing work as
//! usual; only Detach and Reattach are greyed out (a window cannot change its
//! kind in the middle of the pick).

use eframe::egui;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_ui_memory::{Key, Slot};

use super::{dialogs, StokesForgeApp};
use stokesforge_app_state::tr;
use stokesforge_widgets::theme;

/// What a viewport knows of the mode: it is on, and how many gestures it has
/// refused (the frame flashes when this moves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PickView {
    refusals: u64,
}

/// The mode as the root published it, for every viewport.
struct PickViewKey;
impl Key for PickViewKey {
    type Value = Option<PickView>;
}

/// When the frame of a viewport started to flash.
struct FlashKey;
impl Key for FlashKey {
    type Value = f64;
}

/// The refusal count a viewport last saw.
struct SeenKey;
impl Key for SeenKey {
    type Value = u64;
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
    Slot::<PickViewKey>::set(ctx, view_id(), view);
}

/// For the tests of the windows: the mode is on for this context.
#[cfg(test)]
pub(super) fn publish_for_test(ctx: &egui::Context) {
    Slot::<PickViewKey>::set(ctx, view_id(), Some(PickView { refusals: 0 }));
}

fn view(ctx: &egui::Context) -> Option<PickView> {
    Slot::<PickViewKey>::get(ctx, view_id()).flatten()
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
    ctx.input_mut(|input| input.consume_shortcut(&stokesforge_widgets::keys::KEY_ESCAPE))
        .then_some(Action::CancelPick)
}

/// The frame of the mode around the whole content of this window, flashing when
/// a gesture was refused since the last paint. Called last in each pass; when the
/// mode is off it only forgets its memory.
pub(super) fn paint_frame(ctx: &egui::Context, state: &AppState) {
    publish(ctx, state);
    let viewport = ctx.viewport_id();
    let Some(view) = view(ctx) else {
        Slot::<FlashKey>::remove(ctx, flash_id(viewport));
        Slot::<SeenKey>::remove(ctx, seen_id(viewport));
        return;
    };
    let now = ctx.input(|input| input.time);
    let seen = Slot::<SeenKey>::get(ctx, seen_id(viewport));
    // The first paint of a window only learns the count: nothing was refused
    // in it yet.
    if seen.is_some_and(|seen| seen != view.refusals) {
        Slot::<FlashKey>::set(ctx, flash_id(viewport), now);
    }
    Slot::<SeenKey>::set(ctx, seen_id(viewport), view.refusals);
    let flash = Slot::<FlashKey>::get(ctx, flash_id(viewport))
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
    use super::super::window_band;
    use super::*;
    use stokesforge_app_state::analysis::Preset;
    use stokesforge_core::NodeId;
    use stokesforge_ui_testkit::key;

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
