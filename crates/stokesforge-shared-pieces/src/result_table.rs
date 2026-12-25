//! The table of computed values, shared by the live zone of the analysis window
//! and the Results pane (#564): the same cells, the same copy gestures.
//!
//! The table text is built without egui (`stokesforge_app_state::result_table`).
//! This module only draws it and answers the gestures:
//!
//! - **free selection** with the mouse (egui's label selection). Each cell of a
//!   row ends with a hidden tab (a one-point section of the label's text), so
//!   the selected text keeps a tab between the cells of a row and a line break
//!   between rows: it pastes as a table in Excel;
//! - **double-click** on a value, or the copy icon beside it: the bare exact
//!   number (`format_exact`, a dot, no uncertainty, no unit);
//! - **Copy All**: headers and exact values as text and as an HTML table, offered
//!   together to the system clipboard ([`Action::CopyResultTable`], then
//!   `figure_copy.rs::offer_figure`).

use stokesforge_app_state::r_squared::RSquaredLevel;
use stokesforge_app_state::result_table::{Cell, CellKind, ResultTable};
use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;

use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::icons::{icon_button, Icon, IconRole};
use stokesforge_widgets::theme;

/// Draws `table` as a grid and answers its copy gestures. The copy icons have
/// their own column right of each value column, so they line up (trial 564-1).
pub fn result_table(ui: &mut egui::Ui, id: egui::Id, table: &ResultTable) {
    let width = table.headers.len();
    // A value column (not a name, not an uncertainty) carries copy icons.
    let has_icons: Vec<bool> = (0..width)
        .map(|column| {
            let uncertainty = table.headers[column].starts_with('±');
            !uncertainty
                && table.rows.iter().any(|row| {
                    matches!(
                        row.get(column).map(|c| &c.kind),
                        Some(CellKind::Number { .. })
                    )
                })
        })
        .collect();
    let grid = egui::Grid::new(id.with("grid"))
        .striped(true)
        .show(ui, |ui| {
            for (column, header) in table.headers.iter().enumerate() {
                let rich = theme::table_header(header.as_str());
                cell_label(ui, rich, column + 1 == width, None);
                if has_icons[column] {
                    ui.label("");
                }
            }
            ui.end_row();
            for row in &table.rows {
                for (column, cell) in row.iter().enumerate() {
                    let last = column + 1 == row.len();
                    let icon = has_icons.get(column).copied().unwrap_or(false);
                    draw_cell(ui, cell, last, icon);
                }
                ui.end_row();
            }
        });
    // Copy All sits at the right edge of the table (trial 564-7): the title row
    // reads this width on the next frame.
    // The striped rows reach half an item spacing beyond the grid's rect.
    let width = grid.response.rect.width() + ui.spacing().item_spacing.x * 0.5;
    remember_grid_width(ui.ctx(), id, width);
}

/// The width of a table's grid, read back by its title row on the next frame.
struct GridWidthKey;
impl Key for GridWidthKey {
    type Value = f32;
}

/// Stores the grid width; a change under half a point is not worth a repaint.
fn remember_grid_width(ctx: &egui::Context, id: egui::Id, width: f32) {
    let key = grid_width_id(id);
    let known = Slot::<GridWidthKey>::get(ctx, key);
    if known.is_none_or(|old| (old - width).abs() > 0.5) {
        Slot::<GridWidthKey>::set(ctx, key, width);
        ctx.request_repaint();
    }
}

fn grid_width_id(id: egui::Id) -> egui::Id {
    id.with("grid-width")
}

/// The title of a table at the left and its "Copy All" button at the right
/// (trial 564-1: above the table, not under it).
pub fn table_title_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    title: Option<egui::RichText>,
    table: &ResultTable,
    actions: &mut Vec<Action>,
) {
    // `id` is the one given to `result_table`: its grid width, remembered from
    // the previous frame, is the width of this row (the first frame uses the
    // whole width).
    let width = Slot::<GridWidthKey>::get(ui.ctx(), grid_width_id(id));
    ui.scope(|ui| {
        if let Some(width) = width.filter(|w| *w > 1.0) {
            ui.set_max_width(width.min(ui.available_width()));
        }
        ui.horizontal(|ui| {
            if let Some(title) = title {
                ui.label(title);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                copy_all_button(ui, table, actions);
            });
        });
    });
}

/// The "Copy All" button of a table: pushes [`Action::CopyResultTable`].
fn copy_all_button(ui: &mut egui::Ui, table: &ResultTable, actions: &mut Vec<Action>) {
    if table.is_empty() {
        return;
    }
    if ui
        .button(tr!("results-copy-all"))
        .on_hover_text(tr!("results-copy-all", "hint"))
        .clicked()
    {
        actions.push(Action::CopyResultTable {
            text: table.tsv(),
            html: table.html(),
        });
    }
}

fn draw_cell(ui: &mut egui::Ui, cell: &Cell, last: bool, icon: bool) {
    match &cell.kind {
        CellKind::Empty => {
            cell_label(ui, egui::RichText::new(""), last && !icon, None);
            if icon {
                ui.label("");
            }
        }
        CellKind::Text(text) => {
            cell_label(ui, egui::RichText::new(text.as_str()), last && !icon, None);
            if icon {
                ui.label("");
            }
        }
        CellKind::Number { shown, exact } => {
            let rich = if cell.level.is_warning() {
                theme::bold(shown.as_str())
                    .color(theme::r_squared_color(cell.level, ui.visuals().dark_mode))
            } else {
                egui::RichText::new(shown.as_str())
            };
            let hover = hover_text(cell, *exact);
            cell_label(ui, rich, last && !icon, Some((*exact, hover)));
            if icon {
                copy_icon(ui, *exact);
            }
        }
    }
}

/// The copy icon of a value. It darkens while the button is held down and comes
/// back at release: an instant answer to the click (trial 564-4: a check mark
/// that lingered made quick clicks look like several copies).
fn copy_icon(ui: &mut egui::Ui, exact: f64) {
    let response = icon_button(
        ui,
        Icon::Copy,
        IconRole::Neutral,
        tr!("results-copy-value", "hint"),
    );
    if response.is_pointer_button_down_on() {
        let shade = ui.visuals().widgets.active.bg_fill.linear_multiply(0.5);
        ui.painter()
            .rect_filled(response.rect.expand(2.0), 2.0, shade);
    }
    if response.clicked() {
        copy_bare(ui.ctx(), exact);
    }
}

/// The exact value in a tooltip, with one more line for a low R² (two signals,
/// not color alone, #288).
fn hover_text(cell: &Cell, exact: f64) -> String {
    let exact_text = stokesforge_app_state::result_table::bare_number(exact);
    if cell.level == RSquaredLevel::Good {
        exact_text
    } else {
        format!("{exact_text}\n{}", tr!("analysis-r2-low-hint"))
    }
}

fn copy_bare(ctx: &egui::Context, exact: f64) {
    let text = stokesforge_app_state::result_table::bare_number(exact);
    if !text.is_empty() {
        ctx.copy_text(text);
    }
}

/// A selectable label whose text ends with a tab one point wide (unless `last`
/// in its row), so that a selection across a row is tab-separated.
fn cell_label(
    ui: &mut egui::Ui,
    rich: egui::RichText,
    last: bool,
    number: Option<(f64, String)>,
) -> egui::Response {
    let mut job = (*egui::WidgetText::from(rich).into_layout_job(
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    ))
    .clone();
    if !last {
        job.append(
            "\t",
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(1.0),
                ..egui::TextFormat::default()
            },
        );
    }
    let response = ui.add(
        egui::Label::new(job)
            .wrap_mode(egui::TextWrapMode::Extend)
            .sense(egui::Sense::click()),
    );
    match number {
        Some((exact, hover)) => {
            if response.double_clicked() {
                copy_bare(ui.ctx(), exact);
            }
            response.on_hover_text(hover)
        }
        None => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_ui_testkit as kit;

    fn table() -> ResultTable {
        ResultTable {
            headers: vec!["a".into(), "b".into()],
            rows: vec![vec![Cell::number("1", 1.0), Cell::number("2", 2.0)]],
        }
    }

    /// Draws the title row and the table for two passes; returns the width of
    /// the title row and the one of the grid plus half an item spacing.
    fn widths(ctx: &egui::Context, id: egui::Id) -> (f32, f32) {
        let table = table();
        let mut title = 0.0;
        let mut grid = 0.0;
        for _ in 0..2 {
            kit::image(ctx, vec![], |ui| {
                title = ui
                    .scope(|ui| table_title_row(ui, id, None, &table, &mut Vec::new()))
                    .response
                    .rect
                    .width();
                let area = ui.scope(|ui| result_table(ui, id, &table)).response.rect;
                grid = area.width() + ui.spacing().item_spacing.x * 0.5;
            });
        }
        (title, grid)
    }

    /// The title row (Copy All at its right) is as wide as the grid. Both are
    /// laid out from the same pixel snapped rects, so the tolerance is only
    /// float rounding. Witness: the title row reading the width under another
    /// suffix.
    #[test]
    fn the_title_row_is_as_wide_as_the_grid() {
        let ctx = kit::context();
        let (title, grid) = widths(&ctx, egui::Id::new("t"));
        assert!(title > 1.0, "title row {title}");
        assert!((title - grid).abs() < 0.01, "title {title}, grid {grid}");
    }

    /// A change under half a point is neither stored nor repainted; a bigger
    /// one is stored and asks for a repaint. The repaint is read with
    /// `has_requested_repaint` inside a pass after a warm-up pass, so the
    /// request of the call alone is seen (egui offers no finer reading: the
    /// cause is not exposed). Witness: the `> 0.5` test removed.
    #[test]
    fn a_width_change_under_half_a_point_is_ignored() {
        let ctx = kit::context();
        let id = egui::Id::new("w");
        let key = grid_width_id(id);
        let mut call = |width: f32| {
            let mut asked = false;
            // The first pass of a frame may itself ask for one: settle it.
            kit::image(&ctx, vec![], |_| {});
            kit::image(&ctx, vec![], |_| {});
            kit::image(&ctx, vec![], |_| {
                assert!(!ctx.has_requested_repaint(), "not settled");
                remember_grid_width(&ctx, id, width);
                asked = ctx.has_requested_repaint();
            });
            asked
        };
        assert!(call(100.0), "a first width asks for a repaint");
        assert_eq!(Slot::<GridWidthKey>::get(&ctx, key), Some(100.0));
        assert!(!call(100.4), "under the threshold: no repaint");
        assert_eq!(Slot::<GridWidthKey>::get(&ctx, key), Some(100.0));
        assert!(call(100.6), "over the threshold: repaint");
        assert_eq!(Slot::<GridWidthKey>::get(&ctx, key), Some(100.6));
    }
}
