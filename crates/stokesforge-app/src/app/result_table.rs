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

/// Draws `table` as a grid and answers its copy gestures. The copy icons have
/// their own column right of each value column, so they line up (trial 564-1).
pub(super) fn result_table(ui: &mut egui::Ui, id: egui::Id, table: &ResultTable) {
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
    egui::Grid::new(id.with("grid"))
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
            for (row_index, row) in table.rows.iter().enumerate() {
                for (column, cell) in row.iter().enumerate() {
                    let last = column + 1 == row.len();
                    let icon = has_icons.get(column).copied().unwrap_or(false);
                    draw_cell(ui, id.with((row_index, column)), cell, last, icon);
                }
                ui.end_row();
            }
        });
}

/// The title of a table at the left and its "Copy All" button at the right
/// (trial 564-1: above the table, not under it).
pub(super) fn table_title_row(
    ui: &mut egui::Ui,
    title: Option<egui::RichText>,
    table: &ResultTable,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        if let Some(title) = title {
            ui.label(title);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            copy_all_button(ui, table, actions);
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

/// How long the copy icon shows a check mark after a click (trial 564-1: the
/// click gave no visual answer).
const COPIED_FEEDBACK_SECS: f64 = 1.0;

fn draw_cell(ui: &mut egui::Ui, id: egui::Id, cell: &Cell, last: bool, icon: bool) {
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
                copy_icon(ui, id, *exact);
            }
        }
    }
}

/// The copy icon of a value; after a click it shows a check mark for
/// [`COPIED_FEEDBACK_SECS`].
fn copy_icon(ui: &mut egui::Ui, id: egui::Id, exact: f64) {
    let now = ui.input(|i| i.time);
    let copied_at: Option<f64> = ui.data(|d| d.get_temp(id.with("copied")));
    let recent = copied_at.is_some_and(|t| now - t < COPIED_FEEDBACK_SECS);
    let (icon, hint) = if recent {
        (Icon::Check, tr!("results-copy-value", "done"))
    } else {
        (Icon::Copy, tr!("results-copy-value", "hint"))
    };
    if icon_button(ui, icon, IconRole::Neutral, hint).clicked() {
        copy_bare(ui.ctx(), exact);
        ui.data_mut(|d| d.insert_temp(id.with("copied"), now));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_FEEDBACK_SECS));
    } else if recent {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_FEEDBACK_SECS));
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
