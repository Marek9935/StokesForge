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

use eframe::egui;
use stokesforge_app_state::r_squared::RSquaredLevel;
use stokesforge_app_state::result_table::{Cell, CellKind, ResultTable};
use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;

use crate::icons::{icon_button, Icon, IconRole};
use crate::theme;

/// Draws `table` as a grid and answers its copy gestures.
pub(super) fn result_table(ui: &mut egui::Ui, id: egui::Id, table: &ResultTable) {
    let width = table.headers.len();
    egui::Grid::new(id.with("grid"))
        .striped(true)
        .show(ui, |ui| {
            for (column, header) in table.headers.iter().enumerate() {
                let rich = theme::table_header(header.as_str());
                cell_label(ui, rich, column + 1 == width, None);
            }
            ui.end_row();
            for row in &table.rows {
                for (column, cell) in row.iter().enumerate() {
                    let last = column + 1 == row.len();
                    let uncertainty = table
                        .headers
                        .get(column)
                        .is_some_and(|h| h.starts_with('±'));
                    draw_cell(ui, cell, last, !uncertainty);
                }
                ui.end_row();
            }
        });
}

/// The "Copy All" button of a table: pushes [`Action::CopyResultTable`].
pub(super) fn copy_all_button(ui: &mut egui::Ui, table: &ResultTable, actions: &mut Vec<Action>) {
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
            cell_label(ui, egui::RichText::new(""), last, None);
        }
        CellKind::Text(text) => {
            cell_label(ui, egui::RichText::new(text.as_str()), last, None);
        }
        CellKind::Number { shown, exact } => {
            let rich = if cell.level.is_warning() {
                theme::bold(shown.as_str())
                    .color(theme::r_squared_color(cell.level, ui.visuals().dark_mode))
            } else {
                egui::RichText::new(shown.as_str())
            };
            ui.horizontal(|ui| {
                let hover = hover_text(cell, *exact);
                cell_label(ui, rich, last && !icon, Some((*exact, hover)));
                if icon
                    && icon_button(
                        ui,
                        Icon::Copy,
                        IconRole::Neutral,
                        tr!("results-copy-value", "hint"),
                    )
                    .clicked()
                {
                    copy_bare(ui.ctx(), *exact);
                }
            });
        }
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
