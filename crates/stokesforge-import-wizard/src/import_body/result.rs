//! The "Result" tab of the Import window (#807): a read-only preview of the
//! worksheets the import would create, columns side by side under their header
//! rows. What is in it is decided by `AppState::import_result`; this module
//! only paints it. Only the cells in view are painted: a file can hold
//! hundreds of columns and thousands of rows.

use egui::{pos2, vec2, Align2, Rect, Sense, TextStyle};
use stokesforge_app_state::state::{AppState, ResultColumn, ResultPreview, ResultSheet};
use stokesforge_app_state::tr;
use stokesforge_core::ColumnRole;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::tab_strip::{tab_strip, TabStripSide};

const ROW_H: f32 = 20.0;
/// Least width of the column of the row numbers and header names, which
/// widens to hold the longest name.
const HEAD_MIN_W: f32 = 96.0;
const COL_W: f32 = 112.0;
const PAD: f32 = 6.0;

/// Memory key of the sheet shown when there are several.
struct SheetKey;
impl Key for SheetKey {
    type Value = usize;
}

/// The header rows above the data, in the worksheet's order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Head {
    Column,
    LongName,
    Units,
    Comments,
    XPrime,
}

impl Head {
    fn label(self) -> String {
        match self {
            Head::Column => String::new(),
            Head::LongName => tr!("column-long-name"),
            Head::Units => tr!("column-units"),
            Head::Comments => tr!("column-comments"),
            Head::XPrime => tr!("column-x-prime"),
        }
    }

    fn text(self, index: usize, column: &ResultColumn) -> String {
        let meta = column.column.meta();
        match self {
            Head::Column => {
                let letter = stokesforge_core::spreadsheet_name(index);
                match role_label(column.role) {
                    Some(role) => format!("{letter}({role})"),
                    None => letter,
                }
            }
            Head::LongName => meta.long_name.clone(),
            Head::Units => meta.unit.clone(),
            Head::Comments => meta.comment.clone(),
            Head::XPrime => meta.x_prime.map_or_else(String::new, |v| v.to_string()),
        }
    }
}

/// The role as the letter line of a worksheet writes it.
fn role_label(role: ColumnRole) -> Option<String> {
    Some(match role {
        ColumnRole::X => tr!("workbook-role-x"),
        ColumnRole::Y => tr!("workbook-role-y"),
        ColumnRole::XError => tr!("column-role-x-error"),
        ColumnRole::YError => tr!("column-role-y-error"),
        _ => return None,
    })
}

/// Paints the tab for the file shown.
pub(super) fn import_result(ui: &mut egui::Ui, state: &AppState) {
    let Some(preview) = state.import_result() else {
        ui.weak(tr!("import-preview-empty"));
        return;
    };
    let sheets = match preview.as_ref() {
        ResultPreview::Failed(message) => {
            ui.colored_label(ui.visuals().error_fg_color, message);
            return;
        }
        ResultPreview::Sheets(sheets) => sheets,
    };
    let columns: usize = sheets.iter().map(|sheet| sheet.columns.len()).sum();
    ui.weak(tr!("import-result-count", count = columns));
    let id = egui::Id::new("stokesforge_import_result");
    let mut shown = Slot::<SheetKey>::get(ui.ctx(), id)
        .unwrap_or(0)
        .min(sheets.len().saturating_sub(1));
    if sheets.len() > 1 {
        let tabs: Vec<(usize, String)> = sheets
            .iter()
            .enumerate()
            .map(|(i, sheet)| (i, sheet.name.clone()))
            .collect();
        ui.push_id("stokesforge_import_result_sheets", |ui| {
            tab_strip(
                ui,
                TabStripSide::Top,
                &tabs,
                shown,
                |i| shown = i,
                None,
                || {},
            );
        });
        Slot::<SheetKey>::set(ui.ctx(), id, shown);
    }
    if let Some(sheet) = sheets.get(shown) {
        table(ui, sheet);
    }
}

/// One worksheet: the header rows stay at the top and the row numbers at the
/// left while the rest scrolls.
fn table(ui: &mut egui::Ui, sheet: &ResultSheet) {
    let mut heads = vec![Head::Column, Head::LongName, Head::Units, Head::Comments];
    if sheet
        .columns
        .iter()
        .any(|c| c.column.meta().x_prime.is_some())
    {
        heads.push(Head::XPrime);
    }
    let head_h = heads.len() as f32 * ROW_H;
    let font = TextStyle::Body.resolve(ui.style());
    let head_w = heads.iter().fold(HEAD_MIN_W, |width, head| {
        let text =
            ui.painter()
                .layout_no_wrap(head.label(), font.clone(), egui::Color32::PLACEHOLDER);
        width.max(text.size().x + 2.0 * PAD)
    });
    let rows = sheet.row_count();
    let size = vec2(
        head_w + sheet.columns.len() as f32 * COL_W,
        head_h + rows as f32 * ROW_H,
    );
    // RAW-SCROLL(#347): table preview, rows are the content: no end margin
    egui::ScrollArea::both()
        .id_salt("stokesforge_import_result_scroll")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let corner = rect.min + viewport.min.to_vec2();
            let first_row = ((viewport.min.y / ROW_H) as usize).min(rows);
            let last_row = (((viewport.max.y) / ROW_H).ceil() as usize).min(rows);
            let first_col = ((viewport.min.x / COL_W) as usize).min(sheet.columns.len());
            let last_col = (((viewport.max.x) / COL_W).ceil() as usize).min(sheet.columns.len());

            let line = ui.visuals().widgets.noninteractive.bg_stroke;
            let header_fill = ui.visuals().faint_bg_color;
            let back = ui.visuals().panel_fill;
            let text = ui.visuals().text_color();
            let weak = ui.visuals().weak_text_color();
            let painter = ui.painter().clone();
            let write = |area: Rect, value: &str, right: bool, color: egui::Color32| {
                let (at, align) = if right {
                    (area.right_center() - vec2(PAD, 0.0), Align2::RIGHT_CENTER)
                } else {
                    (area.left_center() + vec2(PAD, 0.0), Align2::LEFT_CENTER)
                };
                painter
                    .with_clip_rect(area.intersect(painter.clip_rect()))
                    .text(at, align, value, font.clone(), color);
            };
            // The bottom and right rules of a cell, inside it: the fill of
            // the next cell must not paint over them.
            let rule = |area: Rect| {
                let inner = area.shrink(0.5);
                painter.line_segment(
                    [
                        pos2(area.left(), inner.bottom()),
                        pos2(area.right(), inner.bottom()),
                    ],
                    line,
                );
                painter.line_segment(
                    [
                        pos2(inner.right(), area.top()),
                        pos2(inner.right(), area.bottom()),
                    ],
                    line,
                );
            };
            let cell = |x: f32, y: f32, w: f32| Rect::from_min_size(pos2(x, y), vec2(w, ROW_H));

            // Data.
            for r in first_row..last_row {
                let y = rect.top() + head_h + r as f32 * ROW_H;
                for (c, column) in sheet
                    .columns
                    .iter()
                    .enumerate()
                    .take(last_col)
                    .skip(first_col)
                {
                    let area = cell(rect.left() + head_w + c as f32 * COL_W, y, COL_W);
                    let value = column.text(r);
                    write(area, &value, column.is_number(r), text);
                    rule(area);
                }
            }
            // Row numbers, at the left edge.
            for r in first_row..last_row {
                let area = cell(corner.x, rect.top() + head_h + r as f32 * ROW_H, head_w);
                painter.rect_filled(area, 0.0, header_fill);
                write(area, &(r + 1).to_string(), true, weak);
                rule(area);
            }
            // Header rows, at the top edge.
            for (h, head) in heads.iter().enumerate() {
                let y = corner.y + h as f32 * ROW_H;
                for (c, column) in sheet
                    .columns
                    .iter()
                    .enumerate()
                    .take(last_col)
                    .skip(first_col)
                {
                    let area = cell(rect.left() + head_w + c as f32 * COL_W, y, COL_W);
                    painter.rect_filled(area, 0.0, back);
                    painter.rect_filled(area, 0.0, header_fill);
                    let value = head.text(c, column);
                    write(area, &value, false, text);
                    rule(area);
                    if !value.is_empty() {
                        ui.interact(
                            area,
                            egui::Id::new(("stokesforge_import_result_head", h, c)),
                            Sense::hover(),
                        )
                        .on_hover_text(value);
                    }
                }
                let area = cell(corner.x, y, head_w);
                painter.rect_filled(area, 0.0, back);
                painter.rect_filled(area, 0.0, header_fill);
                write(area, &head.label(), false, weak);
                rule(area);
            }
        });
}
