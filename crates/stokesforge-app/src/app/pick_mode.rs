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
//!   main and detached, which flashes dark red like a blocked modal when a
//!   gesture is refused (the count moved);
//! - **Esc** ([`take_escape`]): read first in every viewport, it ends the pick
//!   and nothing else;
//! - **the hint** ([`show_hint`]): a small overlay in a corner of the main
//!   window, never in a detached window's band;
//! - **the grid** ([`grid_overlay`]): while picking, a click in a column letter,
//!   header rows or cell selects the column instead of editing; a double click
//!   on the letter picks it at once;
//! - **the workspace snapshot** ([`WorkspaceSnapshot`]): taken when the mode
//!   starts, given back when it ends, so that windows opened or moved to browse
//!   leave no trace. Window layout is view state, never a command.

use std::collections::{HashMap, HashSet};

use eframe::egui;
use stokesforge_app_state::analysis::aux_refusal_text;
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::NodeId;
use stokesforge_session::WindowGeometry;

use super::project_manager::PmEntry;
use super::tab::Tab;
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

fn refused_flag_id() -> egui::Id {
    egui::Id::new("stokesforge_pick_refused_gesture")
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

/// A gesture of a detached window that no action carries (its Reattach, its
/// Close, the cross of its OS window) is refused while the mode is on:
/// returns whether it was. The root counts it at its next pass.
pub(super) fn refuse_window_gesture(ctx: &egui::Context) -> bool {
    if !active(ctx) {
        return false;
    }
    ctx.data_mut(|data| data.insert_temp(refused_flag_id(), true));
    ctx.request_repaint_of(egui::ViewportId::ROOT);
    true
}

/// Takes the refusals the viewports noted with [`refuse_window_gesture`].
pub(super) fn take_refused_gesture(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(refused_flag_id()))
        .unwrap_or(false)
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
                                egui::Button::new(tr!("analysis-pick-use")),
                            )
                            .on_disabled_hover_text(tr!("analysis-pick-use", "disabled"));
                        if use_button.clicked() {
                            actions.push(Action::ConfirmPick);
                        }
                        ui.label(theme::dimmed_text(tr!("analysis-pick-escape")));
                    });
                });
        });
}

/// The columns of a sheet, as the grid painted them: `(column, left, right)`.
type Extents<'a> = &'a [(NodeId, f32, f32)];

/// The pick layer of a grid, docked or detached: one surface over the table
/// that takes every click, so that nothing below selects, edits, resizes or
/// drags. A click picks the column under the pointer, a double click on its
/// letter picks it at once; a refused column is not highlighted and says why on
/// hover. `letter_height` is the height of the letter row.
pub(super) fn grid_overlay(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    sheet: NodeId,
    grid_rect: egui::Rect,
    extents: Extents<'_>,
    letter_height: f32,
) {
    let id = ui.id().with(("stokesforge_pick_overlay", sheet));
    let response = ui.interact(grid_rect, id, egui::Sense::click_and_drag());
    let hover = response.hover_pos().filter(|pos| grid_rect.contains(*pos));
    let spans = spans_of(extents, ui.spacing().item_spacing.x);
    let hovered = hover.and_then(|pos| {
        spans
            .iter()
            .find(|(_, left, right)| pos.x >= *left && pos.x < *right)
            .map(|(column, ..)| *column)
    });
    let selected = state.pick_mode().and_then(|pick| pick.selected());
    let painter = ui.painter().with_clip_rect(grid_rect);
    for (column, left, right) in &spans {
        let fill = if Some(*column) == selected {
            theme::pick_selected_fill()
        } else if hovered == Some(*column) && state.pick_verdict(*column).is_ok() {
            theme::pick_hover_fill()
        } else {
            continue;
        };
        let band = egui::Rect::from_min_max(
            egui::pos2(*left, grid_rect.top()),
            egui::pos2(*right, grid_rect.bottom()),
        );
        painter.rect_filled(band, 0.0, fill);
    }
    let (Some(column), Some(pos)) = (hovered, hover) else {
        return;
    };
    match state.pick_verdict(column) {
        Err(refusal) => {
            response.on_hover_text_at_pointer(aux_refusal_text(refusal));
        }
        Ok(()) => {
            let on_letter = pos.y < grid_rect.top() + letter_height;
            if response.double_clicked() && on_letter {
                actions.push(Action::PickColumnNow(column));
            } else if response.clicked() {
                actions.push(Action::SelectPickColumn(column));
            }
        }
    }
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

/// What the windows looked like when the mode started: what browsing can move
/// and the mode must give back (#630). Window layout is view state; nothing
/// here is a command and nothing marks the project modified.
pub(super) struct WorkspaceSnapshot {
    floating_tabs: Vec<Tab>,
    detached: HashSet<Tab>,
    cascade_rank: HashMap<Tab, u32>,
    next_cascade: u32,
    active_detached: Option<Tab>,
    collapsed_tabs: HashSet<Tab>,
    maximized_tab: Option<Tab>,
    window_positions: HashMap<Tab, egui::Pos2>,
    window_sizes: HashMap<Tab, egui::Vec2>,
    floating_rects: HashMap<NodeId, egui::Rect>,
    saved_window_geometries: HashMap<NodeId, WindowGeometry>,
    workspace_scroll: egui::Vec2,
    pm_selection: HashSet<PmEntry>,
}

impl StokesForgeApp {
    /// Starts or ends the snapshot as the state's mode starts or ends. Called
    /// by the root after the actions of its pass are dispatched.
    pub(super) fn follow_pick_mode(&mut self, ctx: &egui::Context) {
        match (self.pick_snapshot.is_some(), self.state.picking()) {
            (false, true) => self.pick_snapshot = Some(self.take_workspace_snapshot()),
            (true, false) => {
                if let Some(snapshot) = self.pick_snapshot.take() {
                    self.restore_workspace(snapshot);
                }
                self.wake_everything(ctx);
            }
            _ => {}
        }
    }

    fn take_workspace_snapshot(&self) -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            floating_tabs: self.floating_tabs.clone(),
            detached: self.detached_tab_list().into_iter().collect(),
            cascade_rank: self.cascade_rank.clone(),
            next_cascade: self.next_cascade,
            active_detached: self.active_detached,
            collapsed_tabs: self.collapsed_tabs.clone(),
            maximized_tab: self.maximized_tab,
            window_positions: self.window_positions.clone(),
            window_sizes: self.window_sizes.clone(),
            floating_rects: self.floating_rects.clone(),
            saved_window_geometries: self.saved_window_geometries.clone(),
            workspace_scroll: self.workspace_scroll,
            pm_selection: self.pm_selection.clone(),
        }
    }

    /// Closes the windows opened while browsing and gives back the layout of the
    /// others: the stack (so the active window), positions, sizes, collapse,
    /// maximize, scroll. The geometry sent to the session is kept as it was, so
    /// the project is not marked modified. The scroll position inside a grid is
    /// not restored (it belongs to egui's own memory).
    fn restore_workspace(&mut self, snapshot: WorkspaceSnapshot) {
        let opened: Vec<Tab> = self
            .floating_tabs
            .iter()
            .copied()
            .chain(self.detached_tab_list())
            .filter(|tab| !snapshot.floating_tabs.contains(tab) && !snapshot.detached.contains(tab))
            .collect();
        for tab in &opened {
            self.close_detached_tab(*tab);
        }
        self.close_floating_tabs(opened);
        self.floating_tabs = snapshot
            .floating_tabs
            .into_iter()
            .filter(|tab| self.state.tree().node(super::tab::tab_node(*tab)).is_some())
            .collect();
        self.cascade_rank = snapshot.cascade_rank;
        self.next_cascade = snapshot.next_cascade;
        self.active_detached = snapshot.active_detached;
        self.collapsed_tabs = snapshot.collapsed_tabs;
        self.maximized_tab = snapshot.maximized_tab;
        self.window_positions = snapshot.window_positions;
        self.window_sizes = snapshot.window_sizes;
        self.floating_rects = snapshot.floating_rects;
        self.saved_window_geometries = snapshot.saved_window_geometries;
        self.workspace_scroll = snapshot.workspace_scroll;
        self.pm_selection = snapshot.pm_selection;
        // egui's layer order is the truth of the stack (the stack is re-read
        // from it every frame): a window clicked while browsing would stay on
        // top. Raise the window that was active before the mode.
        self.focus_next = if self.active_detached.is_some() {
            None
        } else {
            self.floating_tabs.last().copied()
        };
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
    /// view is published, a refusal noted by a window is counted, Esc ends the
    /// pick.
    pub(super) fn pick_pass_start(&mut self, ctx: &egui::Context) -> Option<Action> {
        if take_refused_gesture(ctx) {
            self.state.note_pick_refusal();
        }
        publish(ctx, &self.state);
        take_escape(ctx)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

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

    /// Case 3. The windows opened while browsing are closed again, the active
    /// one is active again, and the project is not marked modified.
    #[test]
    fn the_workspace_comes_back_as_it_was_when_the_pick_ends() {
        let (mut bench, _, _) = picking();
        let graph = Tab::Graph(bench.graph);
        let app = &mut *bench.app;
        // The graph window is not open when the mode starts.
        app.floating_tabs.retain(|tab| *tab != graph);
        // The snapshot is taken by the root once the mode is on.
        app.follow_pick_mode(&egui::Context::default());
        let before = app.floating_tabs.clone();
        let place = app.window_positions.get(&graph).copied();
        let geometry = app.state.snapshot().geometry_revision;
        let title = app.state.window_title();
        assert!(!before.contains(&graph));
        // Browsing: a window opens and takes the front, a position moves.
        app.open_tab(graph);
        app.window_positions.insert(graph, egui::pos2(300.0, 200.0));
        assert!(app.floating_tabs.contains(&graph));
        app.state.dispatch(Action::CancelPick);
        app.follow_pick_mode(&egui::Context::default());
        assert_eq!(app.floating_tabs, before, "witness: restore skipped");
        assert_eq!(
            app.focus_next,
            before.last().copied(),
            "the window that was active is raised again, whatever was clicked"
        );
        assert_eq!(app.window_positions.get(&graph).copied(), place);
        assert_eq!(
            app.state.snapshot().geometry_revision,
            geometry,
            "no geometry was written"
        );
        assert_eq!(app.state.window_title(), title, "not marked modified");
    }

    /// Case 4. Detaching, closing and the window's own cross are refused during
    /// the mode and counted.
    #[test]
    fn closing_and_detaching_windows_are_refused_while_picking() {
        let (mut bench, _, _) = picking();
        let graph = Tab::Graph(bench.graph);
        let app = &mut *bench.app;
        app.open_tab(graph);
        let refused = app.state.pick_refusal_count();
        app.detach_tab(graph);
        assert!(app.floating_tabs.contains(&graph), "still floating");
        app.close_floating_tabs(vec![graph]);
        assert!(app.floating_tabs.contains(&graph), "still open");
        assert_eq!(app.state.pick_refusal_count(), refused + 2);
    }
}
