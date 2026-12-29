//! The body of the Origin chooser (#490, #537): the `To:` and `Folder:` line,
//! the `Show` tabs, the scrolling tree of files, workbooks, sheets, columns and
//! graphs with their check boxes, the option "Include the columns formulas read"
//! and the warnings under the tree. It only reads [`AppState`] and pushes
//! [`Action`]s; the shell owns the modal window (title, footer, `Check All` /
//! `Check None`, Cancel, Import) and what it answers. The `To:` and `Folder:`
//! menus are the ones of the Import window (`crate::import_to`, one painter).

use stokesforge_app_state::state::{
    Action, AppState, OriginBookView, OriginColumnView, OriginFileView, OriginGraphView,
    OriginSheetView, OriginShow, OriginTick, OriginWhere,
};
use stokesforge_app_state::tr;
use stokesforge_import::origin::OriginDesignation;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::icons::Icon;
use stokesforge_widgets::menu_sections::{caret_button, context_menu, MenuEntry};
use stokesforge_widgets::tab_strip::{tab_strip, TabStripSide};
use stokesforge_widgets::theme;

use crate::import_to::{folder_label, folder_menu, to_menu, LayoutOptions, ToPick, WhereOption};

/// Beyond this many characters a name may be cut: it then gets a tooltip.
const LONG_NAME: usize = 36;

/// Where a sheet lives in the chooser: file, book and sheet ranks.
#[derive(Clone, Copy)]
struct SheetAt {
    file: usize,
    book: usize,
    sheet: usize,
}

/// The body of the chooser: the `To:` and `Folder:` line, the `Show` tabs, the
/// scrolling tree of the files, the options and the warnings under it. It only
/// reads the state and pushes actions.
pub fn origin_import_contents(ui: &mut egui::Ui, state: &AppState, requested: &mut Vec<Action>) {
    let files = state.origin_import_files();
    let summary = state.origin_import_summary();
    let own_x = state.origin_import_x_warning();
    let reads_warning = state.origin_import_reads_warning();
    let show = state.origin_import_show();
    let include_reads = state.origin_import_include_reads();
    let include_reads_blocker = state.origin_import_include_reads_blocker();
    // The two menus of the Import window, above the tree: their labels
    // are too long for the footer.
    ui.horizontal(|ui| to_and_folder(ui, state, requested));
    ui.horizontal(|ui| show_buttons(ui, show, requested));
    ui.add_space(theme::SPACE_ITEM);
    let reserved = 52.0
        + if own_x.is_some() { 44.0 } else { 0.0 }
        + if reads_warning.is_some() { 44.0 } else { 0.0 };
    let list_height = (ui.available_height() - reserved).max(80.0);
    theme::page_scroll_area()
        .id_salt("stokesforge_origin_import_list")
        .max_height(list_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (file_index, file) in files.iter().enumerate() {
                let partial_note = |ui: &mut egui::Ui| {
                    if file.partial {
                        ui.label(
                            egui::RichText::new(tr!("origin-import-partial"))
                                .color(theme::warning_color(ui.visuals().dark_mode)),
                        );
                    }
                };
                if files.len() == 1 {
                    ui.label(theme::bold(&file.file_name))
                        .on_hover_text(file.path.display().to_string());
                    partial_note(ui);
                    file_body(ui, file_index, file, show, files.len() > 1, requested);
                } else {
                    egui::CollapsingHeader::new(theme::bold(&file.file_name))
                        .id_salt(("stokesforge_origin_file", file_index))
                        .default_open(true)
                        .show(ui, |ui| {
                            partial_note(ui);
                            file_body(ui, file_index, file, show, files.len() > 1, requested);
                        })
                        .header_response
                        .on_hover_text(file.path.display().to_string());
                }
            }
        });
    ui.add_space(theme::SPACE_ITEM);
    include_reads_box(
        ui,
        include_reads,
        include_reads_blocker.as_deref(),
        requested,
    );
    if let Some(line) = &reads_warning {
        ui.label(egui::RichText::new(line).color(theme::warning_color(ui.visuals().dark_mode)));
    }
    if let Some(line) = &own_x {
        ui.label(egui::RichText::new(line).color(theme::warning_color(ui.visuals().dark_mode)));
    }
    if let Some(summary) = &summary {
        ui.label(theme::dimmed_text(summary));
    }
}

/// The `To:` and `Folder:` buttons of the footer, with the menus the Import
/// window has (`import_to.rs`).
fn to_and_folder(ui: &mut egui::Ui, state: &AppState, requested: &mut Vec<Action>) {
    let (Some(current), Some(layout)) = (state.origin_import_where(), state.origin_import_layout())
    else {
        return;
    };
    let wheres = [
        (
            OriginWhere::PerOriginWorkbook,
            tr!("origin-import-where-per-book"),
        ),
        (OriginWhere::NewWorkbook, tr!("import-destination-new")),
    ]
    .map(|(value, label)| WhereOption {
        value,
        selected: value == current,
        label,
        unavailable: None,
    });
    let layouts = LayoutOptions {
        heading: tr!("origin-import-sheets"),
        labels: [
            tr!("origin-import-layout-per-sheet"),
            tr!("origin-import-layout-side-by-side"),
            tr!("origin-import-layout-shared-x"),
        ],
        current: layout,
    };
    let shown = wheres
        .iter()
        .find(|option| option.selected)
        .map(|option| option.label.clone())
        .unwrap_or_default();
    let button = caret_button(ui, tr!("import-footer-to", value = shown), Icon::CaretDown);
    let pick = egui::Popup::from_toggle_button_response(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| to_menu(ui, &wheres, None, Some(&layouts)))
        .and_then(|menu| menu.inner);
    match pick {
        Some(ToPick::Where(value)) => requested.push(Action::SetOriginWhere(value)),
        Some(ToPick::Layout(value)) => requested.push(Action::SetOriginLayout(value)),
        None => {}
    }
    if let Some(folder) = state.import_folder() {
        let choices = state.import_folder_choices();
        let button = caret_button(
            ui,
            tr!(
                "import-footer-folder",
                value = folder_label(&choices, folder)
            ),
            Icon::CaretDown,
        );
        let picked = egui::Popup::from_toggle_button_response(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| folder_menu(ui, &choices, folder))
            .and_then(|menu| menu.inner);
        if let Some(picked) = picked {
            requested.push(Action::SetImportFolder(picked));
        }
    }
}

/// The box "Include the columns formulas read" (#556, #557): greyed out, with
/// the reason, while no file has a formula that reads another column.
fn include_reads_box(
    ui: &mut egui::Ui,
    on: bool,
    blocker: Option<&str>,
    requested: &mut Vec<Action>,
) {
    let mut checked = on;
    let response = ui
        .add_enabled(
            blocker.is_none(),
            egui::Checkbox::new(&mut checked, tr!("origin-import-include-reads")),
        )
        .on_hover_text(tr!("origin-import-include-reads", "hint"))
        .on_disabled_hover_text(blocker.unwrap_or_default());
    if response.changed() {
        requested.push(Action::SetOriginIncludeReads(checked));
    }
}

/// The tabs `Show: All / Workbooks / Graphs` (#557).
fn show_buttons(ui: &mut egui::Ui, current: OriginShow, requested: &mut Vec<Action>) {
    // The tabs carry an underline below their text: the label drops a little
    // to share their baseline.
    ui.vertical(|ui| {
        ui.add_space(theme::SPACE_ITEM);
        ui.label(tr!("origin-import-show"));
    });
    let tabs = [
        (OriginShow::All, tr!("origin-import-show-all")),
        (OriginShow::Workbooks, tr!("origin-import-show-workbooks")),
        (OriginShow::Graphs, tr!("origin-import-show-graphs")),
    ];
    tab_strip(
        ui,
        TabStripSide::Top,
        &tabs,
        current,
        |picked| {
            if picked != current {
                requested.push(Action::SetOriginShow(picked));
            }
        },
        None,
        || {},
    );
}

/// The books of a file, then its graphs under a heading, as `show` says.
fn file_body(
    ui: &mut egui::Ui,
    file_index: usize,
    file: &OriginFileView,
    show: OriginShow,
    several: bool,
    requested: &mut Vec<Action>,
) {
    let none = |ui: &mut egui::Ui, alone: String, named: String| {
        ui.label(theme::dimmed_text(if several { named } else { alone }));
    };
    if show == OriginShow::Workbooks && file.books.is_empty() {
        none(
            ui,
            tr!("origin-import-no-workbook"),
            tr!(
                "origin-import-no-workbook-in",
                file = file.file_name.as_str()
            ),
        );
    }
    if show == OriginShow::Graphs && file.graphs.is_empty() {
        none(
            ui,
            tr!("origin-import-no-graph"),
            tr!("origin-import-no-graph-in", file = file.file_name.as_str()),
        );
    }
    if show != OriginShow::Graphs {
        for (book_index, book) in file.books.iter().enumerate() {
            book_node(ui, file_index, book_index, book, requested);
        }
    }
    if show != OriginShow::Workbooks && !file.graphs.is_empty() {
        ui.add_space(theme::SPACE_ITEM);
        ui.label(theme::bold(tr!("origin-import-graphs-heading")));
        for (graph_index, graph) in file.graphs.iter().enumerate() {
            graph_node(ui, file_index, graph_index, graph, requested);
        }
    }
}

/// One graph: its three-state box, name and curve count on the header row, its
/// curves below once opened (closed by default). A curve row has no box.
fn graph_node(
    ui: &mut egui::Ui,
    file: usize,
    index: usize,
    graph: &OriginGraphView,
    requested: &mut Vec<Action>,
) {
    let mut checked = graph.tick == OriginTick::All;
    let mixed = graph.tick == OriginTick::Some;
    let id = ui.make_persistent_id(("stokesforge_origin_graph", file, index));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::secondary_text(tr!(
                    "origin-import-graph-curves",
                    count = i64::try_from(graph.curves.len()).unwrap_or(i64::MAX)
                )));
                if !graph.short_name.is_empty() && graph.short_name != graph.name {
                    ui.label(theme::secondary_text(&graph.short_name));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // A long name is cut with an ellipsis where the row ends.
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let response = ui
                        .add_enabled(
                            graph.unavailable.is_none(),
                            egui::Checkbox::new(&mut checked, graph.name.as_str())
                                .indeterminate(mixed),
                        )
                        .on_disabled_hover_text(graph.unavailable.clone().unwrap_or_default());
                    let response = if graph.name.chars().count() > LONG_NAME {
                        response.on_hover_text(&graph.name)
                    } else {
                        response.on_hover_text(tr!("origin-import-graph-hint"))
                    };
                    if response.changed() {
                        requested.push(Action::ToggleOriginGraph { file, graph: index });
                    }
                });
            });
        })
        .body(|ui| {
            for curve in &graph.curves {
                // One line per curve, cut where the row ends; full on hover.
                ui.add(egui::Label::new(curve.as_str()).truncate())
                    .on_hover_text(curve);
            }
        });
}

/// One workbook: its three-state box and name on the header row, its sheets
/// below. Open by default when something of it is ticked.
fn book_node(
    ui: &mut egui::Ui,
    file: usize,
    index: usize,
    book: &OriginBookView,
    requested: &mut Vec<Action>,
) {
    let importable = book.sheets.iter().any(|s| s.columns > 0);
    let mut checked = book.tick == OriginTick::All;
    let mixed = book.tick == OriginTick::Some;
    let id = ui.make_persistent_id(("stokesforge_origin_book", file, index));
    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        book.tick != OriginTick::None,
    )
    .show_header(ui, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !book.short_name.is_empty() && book.short_name != book.name {
                ui.label(theme::secondary_text(&book.short_name));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // A long name is cut with an ellipsis where the row ends.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let response = ui
                    .add_enabled(
                        importable && !book.locked,
                        egui::Checkbox::new(&mut checked, book.name.as_str()).indeterminate(mixed),
                    )
                    .on_disabled_hover_text(if book.locked {
                        tr!("disabled-origin-all-read-by-formulas")
                    } else {
                        tr!("disabled-origin-sheet-empty")
                    });
                let response = if book.name.chars().count() > LONG_NAME {
                    response.on_hover_text(&book.name)
                } else {
                    response.on_hover_text(tr!("origin-import-book-hint"))
                };
                if response.changed() {
                    requested.push(Action::SetOriginBookTicked {
                        file,
                        book: index,
                        ticked: book.tick != OriginTick::All,
                    });
                }
            });
        });
    })
    .body(|ui| {
        for (sheet_index, sheet) in book.sheets.iter().enumerate() {
            let at = SheetAt {
                file,
                book: index,
                sheet: sheet_index,
            };
            sheet_node(ui, at, sheet, requested);
        }
    });
}

/// One sheet: its three-state box and name, its size on the right, its columns
/// below once opened (closed by default).
fn sheet_node(
    ui: &mut egui::Ui,
    at: SheetAt,
    sheet: &OriginSheetView,
    requested: &mut Vec<Action>,
) {
    let mut checked = sheet.tick == OriginTick::All;
    let mixed = sheet.tick == OriginTick::Some;
    let id = ui.make_persistent_id(("stokesforge_origin_sheet", at.file, at.book, at.sheet));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::secondary_text(tr!(
                    "origin-import-sheet-size",
                    columns = i64::try_from(sheet.columns).unwrap_or(i64::MAX),
                    rows = i64::try_from(sheet.rows).unwrap_or(i64::MAX)
                )));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // A long name is cut with an ellipsis where the row ends.
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let response = ui
                        .add_enabled(
                            sheet.columns > 0 && !sheet.locked,
                            egui::Checkbox::new(&mut checked, sheet.name.as_str())
                                .indeterminate(mixed),
                        )
                        .on_disabled_hover_text(if sheet.locked {
                            tr!("disabled-origin-all-read-by-formulas")
                        } else {
                            tr!("disabled-origin-sheet-empty")
                        });
                    let response = if sheet.name.chars().count() > LONG_NAME {
                        response.on_hover_text(&sheet.name)
                    } else {
                        response.on_hover_text(tr!("origin-import-sheet-hint"))
                    };
                    if response.changed() {
                        requested.push(Action::ToggleOriginSheet {
                            file: at.file,
                            book: at.book,
                            sheet: at.sheet,
                        });
                    }
                });
            });
        })
        .body(|ui| column_rows(ui, at, &sheet.column_list, requested));
}

/// The designation of a column as its short badge.
fn designation_text(designation: OriginDesignation) -> String {
    match designation {
        OriginDesignation::X => tr!("workbook-role-x"),
        OriginDesignation::Y => tr!("workbook-role-y"),
        OriginDesignation::Z => tr!("workbook-role-z"),
        OriginDesignation::XError => tr!("column-role-x-error"),
        OriginDesignation::YError => tr!("column-role-y-error"),
        OriginDesignation::Label => tr!("workbook-role-label"),
        OriginDesignation::Disregard => tr!("workbook-role-none"),
    }
}

/// The width of the role badge: 64 points at least, and enough for the longest
/// role name in the language in use, so that none is ever cut (#556).
fn badge_width(ui: &egui::Ui) -> f32 {
    let font = egui::FontId::proportional(theme::SECONDARY_TEXT_SIZE);
    [
        OriginDesignation::X,
        OriginDesignation::Y,
        OriginDesignation::Z,
        OriginDesignation::XError,
        OriginDesignation::YError,
        OriginDesignation::Label,
        OriginDesignation::Disregard,
    ]
    .into_iter()
    .map(|designation| {
        ui.painter()
            .layout_no_wrap(
                designation_text(designation),
                font.clone(),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x
    })
    .fold(64.0_f32, f32::max)
        + 4.0
}

/// Memory key of the last column clicked in a sheet (#716).
struct LastColumnKey;
impl Key for LastColumnKey {
    type Value = usize;
}

/// The columns of an open sheet. Only the rows on screen are painted: the
/// others only take their height, so a thousand columns cost a few dozen
/// widgets, and nothing is cut off.
fn column_rows(
    ui: &mut egui::Ui,
    at: SheetAt,
    columns: &[OriginColumnView],
    requested: &mut Vec<Action>,
) {
    let row_height = ui.spacing().interact_size.y;
    let last_id = egui::Id::new(("stokesforge_origin_last_column", at.file, at.book, at.sheet));
    for index in 0..columns.len() {
        let top = ui.cursor().top();
        let clip = ui.clip_rect();
        if top + row_height < clip.top() || top > clip.bottom() {
            ui.allocate_space(egui::vec2(1.0, row_height));
            if !columns[index].reads_unticked.is_empty() {
                ui.allocate_space(egui::vec2(1.0, row_height));
            }
            continue;
        }
        column_row(ui, at, index, columns, last_id, requested);
    }
}

fn column_row(
    ui: &mut egui::Ui,
    at: SheetAt,
    index: usize,
    columns: &[OriginColumnView],
    last_id: egui::Id,
    requested: &mut Vec<Action>,
) {
    let column = &columns[index];
    let mut clicked = false;
    let mut menu_targets: Vec<egui::Response> = Vec::new();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !column.unit.is_empty() {
                ui.label(theme::secondary_text(&column.unit));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // A long name is cut with an ellipsis where the row ends.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let mut ticked = column.ticked;
                let hint = tr!("origin-import-column-hint");
                // Ticked only because a formula reads it: greyed out, with the
                // reason; neither the box nor the name answers a click.
                let reason = column.read_by.as_ref().map(|reader| {
                    tr!(
                        "disabled-origin-column-read-by-formula",
                        column = reader.as_str()
                    )
                });
                let boxed = ui
                    .add_enabled(reason.is_none(), egui::Checkbox::without_text(&mut ticked))
                    .on_disabled_hover_text(reason.clone().unwrap_or_default());
                let badge = ui
                    .add_sized(
                        egui::vec2(badge_width(ui), ui.spacing().interact_size.y),
                        egui::Label::new(theme::secondary_text(designation_text(
                            column.designation,
                        )))
                        .truncate(),
                    )
                    .on_hover_text(designation_text(column.designation));
                let sense = if reason.is_some() {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                };
                let name = ui.add(egui::Label::new(column.long_name.as_str()).sense(sense));
                let name = if let Some(reason) = &reason {
                    name.on_hover_text(reason)
                } else if column.long_name.chars().count() > LONG_NAME {
                    name.on_hover_text(format!("{}\n{hint}", column.long_name))
                } else {
                    name.on_hover_text(hint)
                };
                clicked = boxed.clicked() || name.clicked();
                menu_targets.extend([boxed, badge, name]);
            });
        });
    });
    if !column.reads_unticked.is_empty() {
        // Orange line under the column (#556): its formula reads columns that
        // are not checked; they are never checked for the user.
        ui.horizontal(|ui| {
            ui.set_height(ui.spacing().interact_size.y);
            ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr!(
                        "origin-import-reads-unchecked",
                        column = column.short_name.as_str(),
                        inputs = column.reads_unticked.join(", ")
                    ))
                    .color(theme::warning_color(ui.visuals().dark_mode)),
                )
                .truncate(),
            );
        });
    }
    let shift = ui.input(|input| input.modifiers.shift);
    let target = !column.ticked;
    if clicked {
        let last = Slot::<LastColumnKey>::get(ui.ctx(), last_id);
        match last {
            Some(last) if shift && last < columns.len() => {
                requested.push(Action::SetOriginColumnRange {
                    file: at.file,
                    book: at.book,
                    sheet: at.sheet,
                    from: last,
                    to: index,
                    ticked: target,
                });
            }
            _ => requested.push(Action::ToggleOriginColumn {
                file: at.file,
                book: at.book,
                sheet: at.sheet,
                column: index,
            }),
        }
        Slot::<LastColumnKey>::set(ui.ctx(), last_id, index);
    }
    for response in menu_targets {
        context_menu(&response, |ui| {
            for (key_ticked, text) in [
                (
                    true,
                    tr!(
                        "origin-import-column-check-in-all",
                        name = column.long_name.as_str()
                    ),
                ),
                (
                    false,
                    tr!(
                        "origin-import-column-uncheck-in-all",
                        name = column.long_name.as_str()
                    ),
                ),
            ] {
                if ui.add(MenuEntry::new(text)).clicked() {
                    requested.push(Action::SetOriginColumnInAllSheets {
                        file: at.file,
                        book: at.book,
                        sheet: at.sheet,
                        column: index,
                        ticked: key_ticked,
                    });
                    ui.close();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The role badge of a column is wide enough for the longest role name, in
    /// English and in the `en-XA` pseudo-locale (accented, +30 %, framed in
    /// `[[ ]]`: the #556 check, moved here from the shell's window test, which
    /// ran it in a child process forced to the pseudo-locale and could not reach
    /// these private functions once the body left it). Witness: a badge that
    /// ignores the width of the names makes `{text} is cut`. The pseudo-locale
    /// pass runs in a child process ([`the_role_badge_fits_in_the_pseudo_locale`]):
    /// a lib test never switches the process language (#729).
    #[test]
    fn the_role_badge_is_wide_enough_for_the_longest_role_name() {
        use stokesforge_app_state::i18n::{test_language, Language};
        let _language = test_language(Language::English);
        role_names_fit_the_badge();
    }

    /// Body of [`the_role_badge_fits_in_the_pseudo_locale`]: runs only in the
    /// child process, started with `STOKESFORGE_LANG=en-XA`.
    #[test]
    #[ignore = "run in a subprocess by the_role_badge_fits_in_the_pseudo_locale"]
    fn the_role_badge_fits_in_the_process_language() {
        use stokesforge_app_state::i18n::{self, Language};
        assert_eq!(i18n::language(), Language::PseudoEnglish);
        println!("role badge checked in {}", i18n::language().tag());
        role_names_fit_the_badge();
    }

    /// Reruns [`the_role_badge_fits_in_the_process_language`] in a child process
    /// in the pseudo-locale; the child must succeed and say it ran in that
    /// language (witness: a child that ran nothing prints no marker).
    #[test]
    fn the_role_badge_fits_in_the_pseudo_locale() {
        use stokesforge_app_state::i18n::{Language, LANGUAGE_VARIABLE};
        let executable = std::env::current_exe().unwrap();
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name = format!("{module}::the_role_badge_fits_in_the_process_language");
        let output = std::process::Command::new(&executable)
            .args([
                name.as_str(),
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(LANGUAGE_VARIABLE, Language::PseudoEnglish.tag())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert!(
            stdout.contains(&format!(
                "role badge checked in {}",
                Language::PseudoEnglish.tag()
            )),
            "the child did not run in the pseudo-locale:\n{stdout}"
        );
    }

    fn role_names_fit_the_badge() {
        let designations = [
            OriginDesignation::X,
            OriginDesignation::Y,
            OriginDesignation::Z,
            OriginDesignation::XError,
            OriginDesignation::YError,
            OriginDesignation::Label,
            OriginDesignation::Disregard,
        ];
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let width = badge_width(ui);
            for designation in designations {
                let text = designation_text(designation);
                let galley = ui.painter().layout_no_wrap(
                    text.clone(),
                    egui::FontId::proportional(theme::SECONDARY_TEXT_SIZE),
                    egui::Color32::PLACEHOLDER,
                );
                assert!(galley.size().x <= width, "{text} is cut: {width}");
            }
        });
        output.textures_delta.clear();
    }

    fn column(name: &str) -> OriginColumnView {
        OriginColumnView {
            short_name: name.to_owned(),
            long_name: name.to_owned(),
            unit: String::new(),
            designation: OriginDesignation::Y,
            ticked: true,
            reads_unticked: Vec::new(),
            read_by: None,
        }
    }

    /// One pass of the column rows of `sheet`, the pointer events given with the
    /// shift key `shift`; returns the painted texts and the actions pushed.
    fn pass(
        ctx: &egui::Context,
        sheet: usize,
        events: Vec<egui::Event>,
        shift: bool,
    ) -> (Vec<stokesforge_ui_testkit::Text>, Vec<Action>) {
        let columns = [column("Time"), column("Abs"), column("Sig")];
        let at = SheetAt {
            file: 0,
            book: 0,
            sheet,
        };
        let mut requested = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            events: std::iter::once(egui::Event::ModifiersChanged(if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            }))
            .chain(events)
            .collect(),
            time: Some(ctx.input(|input| input.time) + 0.1),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| column_rows(ui, at, &columns, &mut requested));
        output.textures_delta.clear();
        (stokesforge_ui_testkit::texts(&output.shapes), requested)
    }

    /// A click on the name of column `name` of `sheet`, with or without shift;
    /// returns the actions of the release pass.
    fn click_column(ctx: &egui::Context, sheet: usize, name: &str, shift: bool) -> Vec<Action> {
        let at = pass(ctx, sheet, Vec::new(), shift)
            .0
            .into_iter()
            .find(|text| text.text == name)
            .map(|text| text.center)
            .expect("the column is painted");
        pass(ctx, sheet, vec![egui::Event::PointerMoved(at)], shift);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            },
        };
        pass(ctx, sheet, vec![button(true)], shift);
        pass(ctx, sheet, vec![button(false)], shift).1
    }

    /// The last column clicked is kept per sheet: Shift+click in the sheet of the
    /// last click is a range, in another sheet it is a plain click. Witness: with
    /// the sheet left out of the `Id`, the Shift+click in sheet B is a range.
    #[test]
    fn the_last_clicked_column_is_per_sheet() {
        let ctx = egui::Context::default();
        pass(&ctx, 0, Vec::new(), false);
        let first = click_column(&ctx, 0, "Time", false);
        assert!(matches!(
            first[..],
            [Action::ToggleOriginColumn { column: 0, .. }]
        ));
        let same_sheet = click_column(&ctx, 0, "Sig", true);
        assert!(
            matches!(
                same_sheet[..],
                [Action::SetOriginColumnRange { from: 0, to: 2, .. }]
            ),
            "{same_sheet:?}"
        );
        let other_sheet = click_column(&ctx, 1, "Sig", true);
        assert!(
            matches!(
                other_sheet[..],
                [Action::ToggleOriginColumn {
                    sheet: 1,
                    column: 2,
                    ..
                }]
            ),
            "{other_sheet:?}"
        );
    }

    /// #764: an entry of the right-click of a column closes the menu. Witness:
    /// remove its `ui.close()`.
    #[test]
    fn an_action_of_the_column_menu_closes_it() {
        let ctx = egui::Context::default();
        let at = |ctx: &egui::Context, needle: &str| {
            pass(ctx, 0, Vec::new(), false)
                .0
                .into_iter()
                .find(|text| text.text == needle)
                .map(|text| text.center)
        };
        let click = |ctx: &egui::Context, pos, button| {
            pass(ctx, 0, vec![egui::Event::PointerMoved(pos)], false);
            let mut actions = Vec::new();
            for pressed in [true, false] {
                let event = egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                actions.extend(pass(ctx, 0, vec![event], false).1);
            }
            actions
        };
        pass(&ctx, 0, Vec::new(), false);
        let column = at(&ctx, "Abs").expect("the column is painted");
        click(&ctx, column, egui::PointerButton::Secondary);
        pass(&ctx, 0, Vec::new(), false);
        let entry = tr!("origin-import-column-check-in-all", name = "Abs");
        let pos = at(&ctx, &entry).expect("the menu is open");
        let actions = click(&ctx, pos, egui::PointerButton::Primary);
        assert!(
            matches!(actions[..], [Action::SetOriginColumnInAllSheets { .. }]),
            "{actions:?}"
        );
        assert!(!egui::Popup::is_any_open(&ctx), "the menu closed");
    }
}
