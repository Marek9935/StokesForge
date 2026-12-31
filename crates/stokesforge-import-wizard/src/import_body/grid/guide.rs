//! The first-use guide of the import screen: a light card over the grid (not a
//! modal over the whole window), three short steps, each with a pointer to the
//! real thing it talks about. It opens with the window every time until
//! « Don't show again » is ticked; the « Show Guide » button of the grid tabs
//! brings it back.

use egui::{pos2, Pos2, Rect};
use stokesforge_app_state::state::{AppState, KeyEntry};
use stokesforge_app_state::tr;

use super::{row_of_line, row_y, Geom, GridUi, View, ROW_H};
use stokesforge_widgets::keys::KEY_ESCAPE;
use stokesforge_widgets::menu_sections::keep_above;
use stokesforge_widgets::theme;

const STEPS: u8 = 3;
const CARD_W: f32 = 300.0;

/// Where the guide points, in screen coordinates.
pub(super) struct Targets {
    pub(crate) grid: Rect,
    pub(crate) panel: Rect,
    pub(crate) line_number: Option<Pos2>,
    pub(crate) value: Option<Pos2>,
}

/// « Show Guide »: starts again at the first step, with the box as the
/// preference has it.
pub(super) fn restart(gs: &mut GridUi) {
    gs.guide_step = 0;
    gs.guide_dont = None;
}

/// The line number and a value cell to point at: those of the units line when
/// the file has one, else of the second line.
pub(super) fn line_targets(
    g: &Geom,
    v: &View<'_>,
    gs: &GridUi,
    keys: &[KeyEntry],
) -> (Option<Pos2>, Option<Pos2>) {
    let line = keys
        .iter()
        .find(|k| k.key.to_uppercase().contains("UNITS"))
        .map_or(1, |k| k.line.saturating_sub(1));
    let r = row_of_line(v.rows, line);
    let mut y = row_y(g, gs.pan, r) + ROW_H / 2.0;
    if y < g.rows_top || y > g.rows_top + g.view_h {
        y = g.rows_top + 3.0 * ROW_H;
    }
    let number = pos2(g.nums.right() - 6.0, y);
    let x = (g.grid.left() + v.metrics.colx.get(1).copied().unwrap_or(60.0) - gs.pan.x + 30.0)
        .clamp(g.grid.left() + 10.0, g.grid.right() - 10.0);
    (Some(number), Some(pos2(x, y)))
}

/// Paints the card of the current step and its pointer, and handles its keys.
/// Whether the guide is open, and what « Don't show again » keeps, is in the
/// state. `window` is the layer of the Import window; `popup_open` says whether
/// a list or menu was open when the frame began: Escape is then its.
pub(super) fn show(
    ctx: &egui::Context,
    state: &mut AppState,
    gs: &mut GridUi,
    targets: &Targets,
    covered: bool,
    window: egui::LayerId,
    popup_open: bool,
) {
    if !state.import_guide_open() {
        restart(gs);
        return;
    }
    // A template window is a modal over the screen: the guide waits behind it.
    if covered {
        return;
    }
    let step = gs.guide_step;
    let mut dont = gs.guide_dont.unwrap_or_else(|| state.import_guide_hidden());
    gs.guide_dont = Some(dont);
    if !popup_open && ctx.input_mut(|i| i.consume_shortcut(&KEY_ESCAPE)) {
        state.import_guide_finish(dont);
        restart(gs);
        return;
    }
    let text = match step {
        0 => tr!("import-guide-1"),
        1 => tr!("import-guide-2"),
        _ => tr!("import-guide-3"),
    };
    let last = step + 1 >= STEPS;
    let (mut next, mut done) = (false, false);
    let area = egui::Area::new(egui::Id::new("stokesforge_import_guide"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(
            (targets.grid.right() - CARD_W - 48.0).max(targets.grid.left() + 20.0),
            targets.grid.top() + 78.0,
        ))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(ui.visuals().panel_fill)
                .stroke(egui::Stroke::new(1.5, theme::accent()))
                .shadow(ui.visuals().popup_shadow)
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(CARD_W);
                    ui.label(theme::secondary_text(tr!(
                        "import-guide-step",
                        n = (step + 1).to_string(),
                        total = STEPS.to_string()
                    )));
                    ui.add(egui::Label::new(theme::bold(text)).wrap());
                    ui.add_space(theme::SPACE_SECTION);
                    ui.checkbox(&mut dont, tr!("import-guide-dont"));
                    ui.add_space(theme::SPACE_ITEM);
                    ui.horizontal(|ui| {
                        let label = if last {
                            tr!("import-guide-done")
                        } else {
                            tr!("import-guide-next")
                        };
                        let button = egui::Button::new(label).fill(ui.visuals().selection.bg_fill);
                        if ui.add(button).clicked() {
                            if last {
                                done = true;
                            } else {
                                next = true;
                            }
                        }
                    });
                });
        });
    // Over the wizard window, and clickable (a tooltip layer is not). Not moved
    // to the top: the lists and menus of the window open over the card.
    keep_above(ctx, window, area.response.layer_id);
    gs.guide_dont = Some(dont);
    let card = area.response.rect;
    let target = match step {
        0 => targets.line_number,
        1 => targets.value,
        _ => Some(pos2(targets.panel.left() + 110.0, targets.panel.center().y)),
    };
    if let Some(target) = target {
        let from = if target.x < card.left() {
            card.left_center()
        } else {
            card.center_bottom()
        };
        let stroke = egui::Stroke::new(2.0, theme::accent());
        // An area, so that it is ordered with the layers of the window: a bare
        // layer painter would be over the action bar and the menus.
        let line = egui::Area::new(egui::Id::new("stokesforge_import_guide_pointer"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .interactable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                let painter = ui.painter();
                painter.line_segment([from, target], stroke);
                painter.circle_filled(target, 6.0, theme::accent());
                painter.circle_stroke(target, 10.0, stroke);
            });
        keep_above(ctx, window, line.response.layer_id);
    }
    if done {
        state.import_guide_finish(dont);
        restart(gs);
        ctx.request_repaint();
    } else if next {
        gs.guide_step = step + 1;
        ctx.request_repaint();
    }
}
