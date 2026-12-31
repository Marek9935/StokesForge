//! The one screen of the import: the
//! file tabs, the recognition line, the left panel (40 % of the width, at
//! least 380 pt), the grid with its File | Result tabs, the « You get » line,
//! and the two footer buttons (Destination, Template).

use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense};
use stokesforge_app_state::errors;
use stokesforge_app_state::state::{Action, AppState, ImportDestination, ShownFileStatus};
use stokesforge_app_state::tr;
use stokesforge_import::ImportRecipe;
use stokesforge_ui_memory::{Key, Slot};

use super::check::{self, CheckCmd};
use super::guide;
use super::panel::{self, Left};
use super::{
    action_bar, build_bands, build_rows, file_grid, fold_range, import_result_table, load_gs,
    make_geom, metrics, refused_card, store_gs, GridOut, GridUi, Sel, View, LETTER_H, SB,
};
use crate::import_body::ImportRequests;
use crate::import_to::{self, to_menu, LayoutOptions, ToPick, WhereOption};
use stokesforge_widgets::cursors;
use stokesforge_widgets::icons::{icon_button, icon_image, Icon, IconRole};
use stokesforge_widgets::menu_sections::{
    caret_button, drop_down, keep_above, menu_choice, toggle_on_hover, MenuEntry, MenuSections,
};
use stokesforge_widgets::tab_strip::{
    tab_strip, tab_strip_on_rule, TabStripSide, TAB_STRIP_HEIGHT,
};
use stokesforge_widgets::theme;

/// The left panel takes 35 % of the width, but never less than this.
const LEFT_MIN_W: f32 = 380.0;
/// The grid keeps at least this much, even in a small window.
const GRID_MIN_W: f32 = 340.0;
/// Height of the « You get » line.
const RECEIPT_H: f32 = 22.0;

// -- File tabs -----------------------------------------------------------------

/// The tabs of the files (one `tab_strip`), the state of the file shown, and
/// the « Add Files… » button.
fn file_row(ui: &mut egui::Ui, state: &mut AppState, requests: &mut ImportRequests) {
    let Some(import) = state.import_state() else {
        return;
    };
    let marks = state.import_file_marks();
    let tabs: Vec<(usize, String)> = import
        .paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string();
            match marks.get(i).and_then(|m| m.refusal) {
                Some(_) => format!("{name} — {}", tr!("import-status-refused")),
                None => name,
            }
        })
        .enumerate()
        .collect();
    let current = import.preview_index.min(tabs.len().saturating_sub(1));
    let many = tabs.len() > 1;
    let status = state.shown_file_status();
    let mut picked = None;
    let mut removed = false;
    let row = vec2(ui.available_width(), TAB_STRIP_HEIGHT);
    let line = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(row, line, |ui| {
        ui.set_min_height(TAB_STRIP_HEIGHT);
        // The room the end of the row needs: the status of the file, the
        // button to remove it and « Add Files… », measured in the language
        // in use (a longer text must not push the button out of the window).
        let measure = |text: &str| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            ui.painter()
                .layout_no_wrap(text.to_string(), font, ui.visuals().text_color())
                .size()
                .x
        };
        let status_text = match status {
            ShownFileStatus::Refused => tr!("import-status-refused"),
            ShownFileStatus::Check(count) => tr!("import-status-check", count = count),
            ShownFileStatus::Ready => tr!("import-status-ready"),
        };
        let reserve = measure(&tr!("import-files-add-files"))
            + measure(&status_text)
            + if many { 2.0 * 24.0 } else { 24.0 }
            + 60.0;
        let width = (ui.available_width() - reserve).max(160.0);
        // A few files: all the tabs. Too many to fit: the first ones, the one
        // shown, and « + N more » that lists every file with its status.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let color = ui.visuals().text_color();
        let widths: Vec<f32> = tabs
            .iter()
            .map(|(_, t)| {
                ui.painter()
                    .layout_no_wrap(t.clone(), font.clone(), color)
                    .size()
                    .x
                    + 26.0
            })
            .collect();
        let overflow = widths.iter().sum::<f32>() > width;
        let nav_w = 2.0 * 24.0;
        let more_w = 110.0;
        let (shown_tabs, hidden) = if overflow {
            let budget = (width - nav_w - more_w).max(80.0);
            let mut vis: Vec<usize> = Vec::new();
            let mut used = 0.0;
            for (i, w) in widths.iter().enumerate() {
                if used + w > budget {
                    break;
                }
                vis.push(i);
                used += w;
            }
            if vis.is_empty() {
                vis.push(0);
            }
            if !vis.contains(&current) {
                if let Some(last) = vis.last_mut() {
                    *last = current;
                }
            }
            let shown: Vec<(usize, String)> = vis.iter().map(|&i| tabs[i].clone()).collect();
            let hidden = tabs.len() - shown.len();
            (shown, hidden)
        } else {
            (tabs.clone(), 0)
        };
        if overflow {
            if icon_button(
                ui,
                Icon::CaretLeft,
                IconRole::Neutral,
                tr!("import-files-prev"),
            )
            .clicked()
                && current > 0
            {
                picked = Some(current - 1);
            }
            if icon_button(
                ui,
                Icon::CaretRight,
                IconRole::Neutral,
                tr!("import-files-next"),
            )
            .clicked()
                && current + 1 < tabs.len()
            {
                picked = Some(current + 1);
            }
        }
        let strip_w = if overflow {
            (width - nav_w - more_w).max(80.0)
        } else {
            width
        };
        ui.allocate_ui_with_layout(
            vec2(strip_w, TAB_STRIP_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().interact_size.y = TAB_STRIP_HEIGHT;
                // Two strips live on this screen: tell their scroll areas apart.
                ui.push_id("stokesforge_import_file_tabs", |ui| {
                    tab_strip(
                        ui,
                        TabStripSide::Top,
                        &shown_tabs,
                        current,
                        |i| picked = Some(i),
                        None,
                        || {},
                    );
                });
            },
        );
        if overflow {
            picked = more_files(ui, &tabs, &marks, current, hidden).or(picked);
        }
        // Flush right, like the buttons of the line below: added from the right.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = ui
                .add(egui::Button::new(tr!("import-files-add-files")))
                .on_hover_text(tr!("import-files-add-files", "hint"));
            if cursors::clickable(add).clicked() {
                requests.picks.push(Action::PickFile(
                    stokesforge_app_state::file_picker::PickRequest::AddImportFiles,
                ));
            }
            if many
                && icon_button(
                    ui,
                    Icon::Close,
                    IconRole::Neutral,
                    tr!("import-files-remove"),
                )
                .clicked()
            {
                removed = true;
            }
            // The state of the file shown, by its icon.
            if status == ShownFileStatus::Refused {
                ui.label(
                    egui::RichText::new(tr!("import-status-refused"))
                        .color(ui.visuals().error_fg_color),
                );
                ui.add(icon_image(Icon::Close, IconRole::Danger));
            } else if let ShownFileStatus::Check(doubts) = status {
                ui.label(
                    egui::RichText::new(tr!("import-status-check", count = doubts))
                        .color(theme::warning_color(ui.visuals().dark_mode)),
                );
                ui.add(icon_image(Icon::Stale, IconRole::Neutral));
            } else {
                ui.label(theme::dimmed_text(tr!("import-status-ready")));
                ui.add(icon_image(Icon::Check, IconRole::Neutral).tint(theme::help_icon_tint()));
            }
        });
    });
    if let Some(i) = picked {
        state.set_import_preview_index(i);
    }
    if removed {
        state.remove_import_path(current);
    }
}

/// The « + N more » button and its list of every file. Returns the file picked.
fn more_files(
    ui: &mut egui::Ui,
    tabs: &[(usize, String)],
    marks: &[stokesforge_app_state::state::FileMark],
    current: usize,
    hidden: usize,
) -> Option<usize> {
    let more = caret_button(
        ui,
        tr!("import-files-more", count = hidden),
        Icon::CaretDown,
    )
    .on_hover_text(tr!("import-files-more", "hint"));
    let mut picked = None;
    let shown = egui::Popup::from_toggle_button_response(&more)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if let Some(i) = file_list(ui, tabs, marks, current) {
                picked = Some(i);
                ui.close();
            }
        });
    if let Some(shown) = shown {
        keep_above(&more.ctx, more.layer_id, shown.response.layer_id);
    }
    picked
}

/// Memory key of the file list's filter text (#716).
struct FilterKey;
impl Key for FilterKey {
    type Value = String;
}

/// The list of every file, grouped by kind, with a filter: ✔ same kind as
/// the file shown, ⚠ different kind, ✖ refused. Returns the file picked.
fn file_list(
    ui: &mut egui::Ui,
    tabs: &[(usize, String)],
    marks: &[stokesforge_app_state::state::FileMark],
    current: usize,
) -> Option<usize> {
    let filter_id = egui::Id::new("stokesforge_import_files_filter");
    let mut filter: String = Slot::<FilterKey>::get(ui.ctx(), filter_id).unwrap_or_default();
    ui.set_width(380.0);
    let edit = ui.add(
        // CARET-IN-VIEW(#681): filter field of the column header strip, outside the page scroll area
        egui::TextEdit::singleline(&mut filter)
            .hint_text(tr!("import-files-filter"))
            .desired_width(f32::INFINITY),
    );
    if !edit.has_focus() && filter.is_empty() {
        edit.request_focus();
    }
    Slot::<FilterKey>::set(ui.ctx(), filter_id, filter.clone());
    let needle = filter.to_lowercase();
    let mut picked = None;
    let groups = [
        (Icon::Check, tr!("import-files-same"), 0u8),
        (Icon::Stale, tr!("import-files-other"), 1),
        (Icon::Close, tr!("import-files-refused"), 2),
    ];
    let group_of = |i: usize| -> u8 {
        match marks.get(i) {
            Some(m) if m.refusal.is_some() => 2,
            Some(m) if m.same_kind || m.shown => 0,
            _ => 1,
        }
    };
    let mut any = false;
    // RAW-SCROLL(#347): the list of the files, in a popup.
    egui::ScrollArea::vertical()
        .id_salt("stokesforge_import_files_list")
        .max_height(320.0)
        .show(ui, |ui| {
            for (icon, title, group) in groups {
                let members: Vec<&(usize, String)> = tabs
                    .iter()
                    .filter(|(i, name)| {
                        group_of(*i) == group && name.to_lowercase().contains(&needle)
                    })
                    .collect();
                if members.is_empty() {
                    continue;
                }
                any = true;
                ui.label(theme::dimmed_text(format!("{title} ({})", members.len())));
                for (i, name) in members {
                    ui.horizontal(|ui| {
                        let role = if group == 2 {
                            IconRole::Danger
                        } else {
                            IconRole::Neutral
                        };
                        ui.add(icon_image(icon, role));
                        if stokesforge_widgets::menu_sections::menu_choice(
                            ui,
                            *i == current,
                            name.clone(),
                        )
                        .clicked()
                        {
                            picked = Some(*i);
                        }
                    });
                }
            }
            if !any {
                ui.label(theme::dimmed_text(tr!("import-files-none")));
            }
        });
    if picked.is_some() {
        Slot::<FilterKey>::set(ui.ctx(), filter_id, String::new());
    }
    picked
}

// -- File | Result tabs, fold, help ------------------------------------------------------

fn grid_tab_row(
    ui: &mut egui::Ui,
    state: &mut AppState,
    rect: Rect,
    gs: &mut GridUi,
    fold_possible: bool,
) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let tabs = [
        (false, tr!("import-grid-view-file")),
        (true, tr!("import-grid-view-result")),
    ];
    let mut result_view = gs.result_view;
    child.allocate_ui_with_layout(
        vec2(160.0, TAB_STRIP_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            // The strip is a `horizontal`: at the default height it would
            // start centred and hang below the line.
            ui.spacing_mut().interact_size.y = TAB_STRIP_HEIGHT;
            ui.push_id("stokesforge_import_view_tabs", |ui| {
                tab_strip_on_rule(ui, &tabs, gs.result_view, |v| result_view = v);
            });
        },
    );
    gs.result_view = result_view;
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .button(tr!("import-guide-show"))
            .on_hover_text(tr!("import-guide-show", "hint"))
            .clicked()
        {
            state.import_guide_show();
            guide::restart(gs);
        }
        if fold_possible && !gs.result_view {
            let label = if gs.unfolded {
                tr!("import-grid-fold")
            } else {
                tr!("import-grid-unfold")
            };
            if ui.button(label).clicked() {
                gs.unfolded = !gs.unfolded;
            }
        }
    });
}

// -- The screen ----------------------------------------------------------------------------

pub(crate) fn import_screen(
    ui: &mut egui::Ui,
    state: &mut AppState,
    requests: &mut ImportRequests,
    covered: bool,
) {
    import_screen_inner(ui, state, requests, covered);
}

fn import_screen_inner(
    ui: &mut egui::Ui,
    state: &mut AppState,
    requests: &mut ImportRequests,
    covered: bool,
) {
    let ctx = ui.ctx().clone();
    // Read before anything paints: a list closes itself on Escape when it is
    // painted, and the guide, painted last, must not take that Escape too.
    let popup_open = egui::Popup::is_any_open(&ctx);
    let mut gs = load_gs(&ctx);
    // A new file: back to the top, folded.
    let shown = state.import_shown_path();
    if gs.last_path != shown {
        gs.last_path = shown;
        gs.pan = egui::Vec2::ZERO;
        gs.unfolded = false;
        gs.sel = Sel::None;
        gs.extras.clear();
        gs.bar_rect = Rect::NOTHING;
        gs.focus = None;
        gs.focus_line = None;
        gs.pinned = None;
        gs.auto_why = None;
    }
    file_row(ui, state, requests);
    if state.import_state().is_none_or(|i| i.paths.is_empty()) {
        ui.add_space(theme::SPACE_SECTION);
        ui.label(theme::dimmed_text(tr!("import-grid-no-file")));
        store_gs(&ctx, gs);
        return;
    }

    let mut out = GridOut::default();
    if let Some(refusal) = state.import_refusal() {
        let avail = ui.available_rect_before_wrap();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(avail));
        refused_card(&mut child, refusal);
        ui.allocate_rect(avail, Sense::hover());
        store_gs(&ctx, gs);
        return;
    }

    state.check_review_sync();
    let check_view = state.import_check();
    let map_rc = state.import_file_map();
    if let Some(cmd) = check::review_keys(&ctx, state) {
        out.check.push(cmd);
    }
    gs.focus_next = None;
    if let Some(view) = &check_view {
        check::recognition_line(ui, view, &mut gs);
    }
    let recipe = state
        .import_state()
        .map(|i| i.recipe.clone())
        .unwrap_or_else(|| ImportRecipe::new(String::new()));
    let props = state.import_prop_rows();

    let avail = ui.available_rect_before_wrap();
    let content = Rect::from_min_max(
        avail.min,
        pos2(
            avail.right(),
            (avail.bottom() - RECEIPT_H - theme::SPACE_ITEM).max(avail.top() + 120.0),
        ),
    );
    let left_w = (content.width() * 0.35)
        .max(LEFT_MIN_W)
        .min((content.width() - GRID_MIN_W).max(LEFT_MIN_W.min(content.width() * 0.5)));
    let left_rect = Rect::from_min_size(content.min, vec2(left_w, content.height()));
    // The rule between the two halves stands in the middle of their gap.
    let rule_x = left_rect.right() + theme::SPACE_SECTION;
    let right = Rect::from_min_max(
        pos2(rule_x + theme::SPACE_SECTION, content.top()),
        content.max,
    );
    // One line with the title of the left panel; the gap keeps the mark of the
    // tab clear of the grid.
    let tabs_rect = Rect::from_min_size(right.min, vec2(right.width(), TAB_STRIP_HEIGHT));
    let body = Rect::from_min_max(
        pos2(right.left(), tabs_rect.bottom() + theme::SPACE_ITEM),
        right.max,
    );
    // Under the left panel only: the rule between the halves goes down to the
    // footer's.
    let receipt_rect = Rect::from_min_max(
        pos2(avail.left(), content.bottom() + theme::SPACE_ITEM),
        pos2(left_rect.right(), avail.bottom()),
    );
    // The window's rules, painted before the tab strip so that its mark stays
    // whole on the lower one.
    let rule = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter()
        .vline(rule_x, content.top()..=avail.bottom(), rule);
    ui.painter().hline(
        rule_x..=avail.right(),
        tabs_rect.bottom() - rule.width / 2.0,
        rule,
    );

    // The left panel first: what it hovers tells the grid what to show.
    if let Some(view) = &check_view {
        panel::left_panel(
            ui,
            left_rect,
            Left {
                state,
                view: view.clone(),
                gs: &mut gs,
                out: &mut out,
            },
        );
    }
    gs.focus = gs.focus_next.take();
    gs.pick_active = state.check_pick().is_some();
    let pick = state.check_pick();

    let fold_possible = match map_rc.as_deref() {
        Some(Ok(map)) => fold_range(map).is_some(),
        _ => false,
    };
    grid_tab_row(ui, state, tabs_rect, &mut gs, fold_possible);

    let mut guide_targets = guide::Targets {
        grid: body,
        panel: left_rect,
        line_number: None,
        value: None,
    };
    match map_rc.as_deref() {
        None => {}
        Some(Err(message)) => {
            ui.painter().text(
                body.left_top() + vec2(10.0, 20.0),
                Align2::LEFT_CENTER,
                errors::import::read_message(message),
                FontId::proportional(13.0),
                ui.visuals().error_fg_color,
            );
        }
        Some(Ok(map)) => {
            if gs.result_view {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
                import_result_table(&mut child, &*state);
            } else {
                let dark = ui.visuals().dark_mode;
                let font = FontId::monospace(12.0);
                let small = FontId::monospace(10.5);
                let cw = ui
                    .painter()
                    .layout_no_wrap("M".into(), font.clone(), Color32::WHITE)
                    .size()
                    .x;
                check::focus_scroll(&mut gs, map, body.height() - LETTER_H - SB);
                let rows = build_rows(map, gs.unfolded, gs.frozen_fold);
                check::apply_focus_scroll(&mut gs, &rows);
                let metrics = metrics(&ctx, map, &recipe, cw);
                let marker = recipe.main_until_marker.clone();
                let bands = build_bands(&rows, map, marker.as_deref());
                let spans = state.import_spans();
                let view = View {
                    map,
                    recipe: &recipe,
                    info: None,
                    props: &props,
                    rows: &rows,
                    metrics: &metrics,
                    marker,
                    bands,
                    dark,
                    font,
                    small,
                    cw,
                    spans,
                };
                file_grid(ui, body, &view, &mut gs, &mut out);
                super::auto_why_popup(ui, &view, &mut gs, &mut out);
                // Action bar (drawn above the grid) and context menu.
                let mut scroll = gs.pan;
                let g = make_geom(
                    body,
                    rows.len(),
                    *view.metrics.colx.last().unwrap_or(&0.0),
                    &mut scroll,
                );
                action_bar(ui, &g, &view, &mut gs, &mut out);
                if let Some(kind) = pick {
                    check::pick_banner(ui, &g, kind);
                }
                (guide_targets.line_number, guide_targets.value) = guide::line_targets(
                    &g,
                    &view,
                    &gs,
                    check_view
                        .as_ref()
                        .map(|v| v.keys.as_slice())
                        .unwrap_or(&[]),
                );
            }
        }
    }
    if let Some(view) = &check_view {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(receipt_rect));
        check::receipt_line(&mut child, view);
    }
    ui.allocate_rect(avail, Sense::hover());
    guide::show(
        &ctx,
        state,
        &mut gs,
        &guide_targets,
        covered,
        ui.layer_id(),
        popup_open,
    );

    requests.grid.append(&mut out.cmds);
    requests.checks.append(&mut out.check);
    requests.auto.append(&mut out.auto);
    store_gs(&ctx, gs);
}

// -- The footer buttons ------------------------------------------------------------------------

/// `To: New Workbook` and `Template: Auto · JASCO V-770`, each with its menu
/// (S-F6: the secondary buttons of a draft sit on the left of the footer).
pub(crate) fn footer_buttons(
    ui: &mut egui::Ui,
    state: &mut AppState,
    requests: &mut ImportRequests,
) {
    let destination = match state.import_state().map(|i| i.destination) {
        Some(ImportDestination::ActiveBook(_)) => tr!("import-destination-active"),
        Some(ImportDestination::NewBookPerFile) => tr!("import-destination-each"),
        Some(ImportDestination::NewBookForAll) | None => tr!("import-destination-new"),
    };
    let template = match (state.template_in_use(), state.import_check()) {
        (Some(name), _) => tr!("import-footer-template-yours", name = name),
        (None, Some(v)) if v.fingerprint.recognised => tr!(
            "import-footer-template-auto",
            name = v.fingerprint.display.clone()
        ),
        _ => tr!("common-auto"),
    };
    let button = caret_button(
        ui,
        tr!("import-footer-to", value = destination),
        Icon::CaretUp,
    );
    drop_down(&button, |ui| destination_menu(ui, state));
    let mut buttons = vec![button];
    // The folder of the new workbooks: unused when importing into the active
    // workbook, so greyed out then.
    let choices = state.import_folder_choices();
    let folder = state.import_folder().cloned();
    let into_active = matches!(
        state.import_state().map(|i| i.destination),
        Some(ImportDestination::ActiveBook(_))
    );
    if let Some(folder) = folder {
        let label = tr!(
            "import-footer-folder",
            value = import_to::folder_label(&choices, &folder)
        );
        let shown = ui.add_enabled_ui(!into_active, |ui| {
            let button = caret_button(ui, label, Icon::CaretUp);
            let picked =
                drop_down(&button, |ui| import_to::folder_menu(ui, &choices, &folder)).flatten();
            (button, picked)
        });
        shown
            .response
            .on_disabled_hover_text(tr!("disabled-import-folder-active-book"));
        let (button, picked) = shown.inner;
        buttons.push(button);
        if let Some(picked) = picked {
            state.dispatch(Action::SetImportFolder(picked));
        }
    }
    let button = caret_button(
        ui,
        tr!("import-footer-template", value = template),
        Icon::CaretUp,
    );
    drop_down(&button, |ui| template_menu(ui, state, requests));
    buttons.push(button);
    toggle_on_hover(ui.ctx(), &buttons);
}

fn destination_menu(ui: &mut egui::Ui, state: &mut AppState) {
    use stokesforge_import::ImportMode;
    let Some(import) = state.import_state_mut() else {
        return;
    };
    let current = import.destination;
    let mut wheres = vec![
        WhereOption {
            value: ImportDestination::NewBookForAll,
            label: tr!("import-destination-new"),
            selected: current == ImportDestination::NewBookForAll,
            unavailable: None,
        },
        WhereOption {
            value: ImportDestination::NewBookPerFile,
            label: tr!("import-destination-each"),
            selected: current == ImportDestination::NewBookPerFile,
            unavailable: None,
        },
    ];
    wheres.push(WhereOption {
        value: import
            .active_book
            .map_or(current, ImportDestination::ActiveBook),
        label: tr!("import-destination-active"),
        selected: matches!(current, ImportDestination::ActiveBook(_)),
        unavailable: import
            .active_book
            .is_none()
            .then(|| tr!("disabled-import-no-active-book")),
    });
    let layouts = (import.paths.len() > 1).then(|| LayoutOptions {
        heading: tr!("import-destination-multiple"),
        labels: [
            tr!("import-layout-per-file"),
            tr!("import-layout-side-by-side"),
            tr!("import-layout-shared-x"),
        ],
        current: import.recipe.files_layout,
    });
    let mut modes = |ui: &mut egui::Ui| {
        ui.label(theme::dimmed_text(tr!("import-destination-mode")));
        for (mode, text) in [
            (ImportMode::NewSheet, tr!("import-mode-new-sheet")),
            (ImportMode::ReplaceSheet, tr!("import-mode-replace")),
            (ImportMode::AddColumns, tr!("import-mode-add-columns")),
            (ImportMode::AddRows, tr!("import-mode-add-rows")),
        ] {
            if menu_choice(ui, import.recipe.import_mode == mode, text).clicked() {
                import.recipe.import_mode = mode;
                ui.close();
            }
        }
    };
    let between: Option<&mut dyn FnMut(&mut egui::Ui)> =
        matches!(current, ImportDestination::ActiveBook(_)).then_some(&mut modes);
    let pick = to_menu(ui, &wheres, between, layouts.as_ref());
    let Some(import) = state.import_state_mut() else {
        return;
    };
    match pick {
        Some(ToPick::Where(destination)) => import.destination = destination,
        Some(ToPick::Layout(layout)) => import.recipe.files_layout = layout,
        None => {}
    }
}

fn template_menu(ui: &mut egui::Ui, state: &mut AppState, requests: &mut ImportRequests) {
    let rows = state.template_rows();
    let in_use = state.template_in_use();
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        if menu_choice(ui, in_use.is_none(), tr!("common-auto")).clicked() {
            requests.checks.push(CheckCmd::UseAuto);
            ui.close();
        }
        for row in &rows {
            let text = row.name.to_string();
            let r = menu_choice(ui, row.in_use, text).on_hover_ui(|ui| {
                ui.set_max_width(320.0);
                for rule in &row.rules {
                    ui.label(format!("• {rule}"));
                }
            });
            if r.clicked() {
                requests
                    .checks
                    .push(CheckCmd::UseTemplate(row.name.clone()));
                ui.close();
            }
        }
    });
    sections.section(ui, true, |ui| {
        if ui
            .add(MenuEntry::new(tr!("import-template-menu-save")))
            .clicked()
        {
            requests.checks.push(CheckCmd::SaveOpen);
            ui.close();
        }
        if ui
            .add(MenuEntry::new(tr!("import-template-menu-manage")))
            .clicked()
        {
            requests.checks.push(CheckCmd::ManageOpen);
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_ui_testkit::{click, context, image, texts};

    fn files() -> Vec<(usize, String)> {
        vec![(0, "alpha.csv".to_owned()), (1, "kinetic.csv".to_owned())]
    }

    /// One pass of the file list, with `events`; returns the file picked.
    fn pass(ctx: &egui::Context, events: Vec<egui::Event>) -> (Option<usize>, Vec<String>) {
        let mut picked = None;
        let shapes = image(ctx, events, |ui| {
            picked = file_list(ui, &files(), &[], 0);
        });
        let shown = texts(&shapes).into_iter().map(|t| t.text).collect();
        (picked, shown)
    }

    /// The filter typed in the file list is the same text on the next pass, and
    /// a file picked empties it for the next opening. Witness: with the reset
    /// of the pick removed, the filter is still "kin" after the click; with the
    /// store removed, it is gone on the next pass.
    #[test]
    fn the_file_filter_is_kept_and_emptied_after_a_pick() {
        let ctx = context();
        for _ in 0..3 {
            pass(&ctx, Vec::new());
        }
        pass(&ctx, vec![egui::Event::Text("kin".to_owned())]);
        let (_, shown) = pass(&ctx, Vec::new());
        assert!(shown.iter().any(|t| t == "kinetic.csv"));
        assert!(!shown.iter().any(|t| t == "alpha.csv"), "filtered");
        let shapes = image(&ctx, Vec::new(), |ui| {
            file_list(ui, &files(), &[], 0);
        });
        let at = texts(&shapes)
            .into_iter()
            .find(|t| t.text == "kinetic.csv")
            .map(|t| t.center)
            .expect("the entry is painted");
        let mut picked = None;
        click(&ctx, at, egui::PointerButton::Primary, |ui| {
            if let Some(i) = file_list(ui, &files(), &[], 0) {
                picked = Some(i);
            }
        });
        assert_eq!(picked, Some(1));
        let (_, shown) = pass(&ctx, Vec::new());
        assert!(
            shown.iter().any(|t| t == "alpha.csv") && shown.iter().any(|t| t == "kinetic.csv"),
            "emptied by the pick: {shown:?}"
        );
    }

    use crate::import_body::test_bench::{bench, Bench, SURE};
    use stokesforge_app_state::tr;
    use stokesforge_ui_testkit::key;

    /// The footer of the Import window painted alone, with what it asked.
    struct Footer {
        bench: Bench,
        ctx: egui::Context,
        asked: Vec<CheckCmd>,
        shown: Vec<stokesforge_ui_testkit::Text>,
    }

    impl Footer {
        /// With one template saved for the file.
        fn new() -> Self {
            let mut bench = bench(SURE);
            bench.state.check_review_sync();
            bench.state.template_save_open();
            bench.state.template_save_commit();
            assert_eq!(bench.state.template_rows().len(), 1, "a template");
            let mut footer = Self {
                bench,
                ctx: context(),
                asked: Vec::new(),
                shown: Vec::new(),
            };
            footer.pass(Vec::new());
            footer.pass(Vec::new());
            footer
        }

        fn paint(ui: &mut egui::Ui, bench: &mut Bench, asked: &mut Vec<CheckCmd>) {
            let mut requests = ImportRequests::default();
            ui.horizontal(|ui| footer_buttons(ui, &mut bench.state, &mut requests));
            asked.append(&mut requests.checks);
        }

        fn pass(&mut self, events: Vec<egui::Event>) {
            let (bench, asked) = (&mut self.bench, &mut self.asked);
            let shapes = image(&self.ctx, events, |ui| Self::paint(ui, bench, asked));
            self.shown = texts(&shapes);
        }

        fn click(&mut self, pos: egui::Pos2) {
            let (bench, asked) = (&mut self.bench, &mut self.asked);
            click(&self.ctx, pos, egui::PointerButton::Primary, |ui| {
                Self::paint(ui, bench, asked)
            });
            for _ in 0..3 {
                self.pass(Vec::new());
            }
        }

        fn find(&self, start: &str) -> Option<egui::Pos2> {
            self.shown
                .iter()
                .find(|t| t.text.starts_with(start))
                .map(|t| t.center)
        }

        fn at(&self, start: &str) -> egui::Pos2 {
            self.find(start)
                .unwrap_or_else(|| panic!("{start} not painted: {:?}", self.shown))
        }

        /// A row of the open menu: the footer button itself may read the same.
        fn row(&self, text: &str) -> egui::Pos2 {
            let button = self.at(&tr!("import-footer-template", value = ""));
            self.shown
                .iter()
                .find(|t| t.text == text && t.center.y > button.y + 8.0)
                .unwrap_or_else(|| panic!("no row {text}: {:?}", self.shown))
                .center
        }

        fn is_open(&self) -> bool {
            self.find(&tr!("import-template-menu-manage")).is_some()
        }

        fn open(&mut self) {
            let button = self.at(&tr!("import-footer-template", value = ""));
            self.click(button);
            assert!(self.is_open(), "the menu opens");
        }
    }

    /// #770: the Template menu is a menu like the others: its rows touch and
    /// take its width, the rule keeps it open, each entry asks its command and
    /// closes it, and a click outside or Escape only closes it. Witnesses: a
    /// plain popup in place of `drop_down`; no `ui.close()` after an entry.
    #[test]
    fn the_template_menu_is_a_menu() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut footer = Footer::new();
        let auto = tr!("common-auto");
        let save = tr!("import-template-menu-save");
        let manage = tr!("import-template-menu-manage");
        let template = footer.bench.state.template_rows()[0].name.clone();
        footer.open();
        let ys = [&auto, &template, &save, &manage].map(|text| footer.row(text).y);
        assert!((ys[1] - ys[0] - 22.0).abs() < 0.6, "touching: {ys:?}");
        assert!((ys[3] - ys[2] - 22.0).abs() < 0.6, "touching: {ys:?}");
        assert!((ys[2] - ys[1] - 25.0).abs() < 0.6, "one rule: {ys:?}");
        footer.click(egui::pos2(footer.row(&save).x, (ys[1] + ys[2]) / 2.0));
        assert!(footer.is_open(), "the rule keeps it open");
        assert!(footer.asked.is_empty(), "{:?}", footer.asked);
        // The short « Auto » row answers as far as the longest entry reaches.
        let longest = footer.row(&manage).x;
        let right = longest + (longest - footer.row(&auto).x) - 4.0;
        footer.click(egui::pos2(right, ys[0]));
        assert!(
            matches!(footer.asked[..], [CheckCmd::UseAuto]),
            "{:?}",
            footer.asked
        );
        assert!(!footer.is_open(), "an entry closes it");
        for text in [&template, &save, &manage] {
            footer.asked.clear();
            footer.open();
            footer.click(footer.row(text));
            let asked = &footer.asked[..];
            assert!(
                match asked {
                    [CheckCmd::UseTemplate(name)] => text == &template && *name == template,
                    [CheckCmd::SaveOpen] => text == &save,
                    [CheckCmd::ManageOpen] => text == &manage,
                    _ => false,
                },
                "{text}: {asked:?}"
            );
            assert!(!footer.is_open(), "{text} closes it");
        }
        footer.asked.clear();
        footer.open();
        footer.click(egui::pos2(1300.0, 800.0));
        assert!(!footer.is_open(), "a click outside closes it");
        footer.open();
        footer.pass(vec![key(egui::Key::Escape)]);
        footer.pass(Vec::new());
        assert!(!footer.is_open(), "Escape closes it");
        assert!(footer.asked.is_empty(), "{:?}", footer.asked);
    }

    /// #770: with one footer menu open, passing over another button opens its
    /// menu, as the titles of the menu bar do; at rest, hovering opens nothing.
    /// The folder list leaves no strip of its own above the rule. Witnesses: no
    /// `toggle_on_hover`; the end margin of `page_scroll_area` in the list.
    #[test]
    fn the_footer_menus_switch_on_hover() {
        let mut footer = Footer::new();
        let to = footer.at(&tr!("import-footer-to", value = ""));
        let folder = footer.at(&tr!("import-footer-folder", value = ""));
        let template = footer.at(&tr!("import-footer-template", value = ""));
        let per_file = tr!("import-destination-each");
        let new_folder = tr!("import-folder-new");
        let hover = |footer: &mut Footer, pos| {
            footer.pass(vec![egui::Event::PointerMoved(pos)]);
            for _ in 0..3 {
                footer.pass(Vec::new());
            }
        };

        hover(&mut footer, template);
        assert!(!footer.is_open(), "at rest, hovering opens nothing");

        footer.click(to);
        assert!(footer.find(&per_file).is_some(), "To: opens");
        hover(&mut footer, template);
        assert!(footer.is_open(), "Template opens on hover");
        assert!(footer.find(&per_file).is_none(), "To: closed");

        hover(&mut footer, folder);
        assert!(!footer.is_open(), "Template closed");
        let root = footer
            .shown
            .iter()
            .filter(|t| t.text == tr!("import-folder-root"))
            .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
            .expect("the root row")
            .center;
        let new = footer.at(&new_folder);
        // One row of 22 and the rule of 3.
        assert!(
            (new.y - root.y - 25.0).abs() < 1.0,
            "a strip without an entry: {} between the rows",
            new.y - root.y
        );

        hover(&mut footer, to);
        assert!(footer.find(&per_file).is_some(), "back to To:");
        assert!(footer.find(&new_folder).is_none(), "Folder: closed");
    }

    /// #770: the band above the content lies on common lines. The title of the
    /// left panel, the File | Result tabs and their buttons share one; the file
    /// tab, its state and « Add Files… » another, which ends flush with « Show
    /// Guide »; nothing paints over the mark of the selected « File » tab.
    /// Witnesses: the strip at its default height; no gap above the grid; the
    /// state of the file added from the left.
    #[test]
    fn the_top_band_is_aligned_and_the_tab_mark_is_clear() {
        let mut bench = bench(&crate::import_body::test_bench::kinetic_630_by_241());
        let ctx = context();
        let mut actions = Vec::new();
        for _ in 0..4 {
            crate::import_body::test_bench::paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        let shapes = crate::import_body::test_bench::shapes(
            &ctx,
            &mut bench.state,
            &mut actions,
            Vec::new(),
        );
        let shown = texts(&shapes);
        let at = |text: String| {
            shown
                .iter()
                .find(|t| t.text == text)
                .unwrap_or_else(|| panic!("{text} not painted: {shown:?}"))
                .center
        };
        let tab = at(tr!("import-grid-view-file"));
        for other in [
            tr!("import-format-title"),
            tr!("import-grid-view-result"),
            tr!("import-grid-unfold"),
            tr!("import-guide-show"),
        ] {
            let y = at(other.clone()).y;
            assert!((y - tab.y).abs() <= 1.0, "{other}: {y} against {}", tab.y);
        }
        let name = at("jasco.csv".to_owned());
        for other in [
            tr!("import-status-check", count = 2),
            tr!("import-files-add-files"),
        ] {
            let y = at(other.clone()).y;
            assert!((y - name.y).abs() <= 1.0, "{other}: {y} against {}", name.y);
        }
        // The frame of a button: the smallest filled rectangle around its text.
        let right_of = |centre: egui::Pos2| {
            shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.rect.contains(centre) => Some(r.rect),
                    _ => None,
                })
                .min_by(|a, b| a.area().total_cmp(&b.area()))
                .expect("a button frame")
                .right()
        };
        let add = right_of(at(tr!("import-files-add-files")));
        let guide = right_of(at(tr!("import-guide-show")));
        assert!((add - guide).abs() <= 1.0, "right edges {add} and {guide}");

        let (index, mark) = shapes
            .iter()
            .enumerate()
            .find_map(|(i, s)| match &s.shape {
                egui::Shape::Rect(r)
                    if r.fill == theme::accent()
                        && (r.rect.height() - 2.0).abs() < 0.1
                        && r.rect.x_range().contains(tab.x)
                        && r.rect.top() > tab.y =>
                {
                    assert!(s.clip_rect.contains_rect(r.rect), "the mark is clipped");
                    Some((i, r.rect))
                }
                _ => None,
            })
            .expect("the mark of the File tab");
        let over: Vec<Rect> = shapes[index + 1..]
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r.rect.intersect(s.clip_rect)),
                _ => None,
            })
            .filter(|r| r.intersect(mark).is_positive())
            .collect();
        assert!(over.is_empty(), "{over:?} paints over the mark {mark}");
    }

    /// #770: a rule parts the two halves, from under the recognition line down
    /// to the footer's, and another runs under the whole header band of the
    /// right half, both those of the footer; the File tab's mark stands whole
    /// on it, and the strip draws no rule of its own. Witnesses: either line
    /// removed; `tab_strip` in place of `tab_strip_on_rule`; the horizontal
    /// rule painted after the tabs.
    #[test]
    fn rules_part_the_halves_and_the_header_band() {
        let _language = stokesforge_app_state::i18n::test_language(
            stokesforge_app_state::i18n::Language::English,
        );
        let mut bench = bench(SURE);
        let ctx = context();
        let mut actions = Vec::new();
        for _ in 0..4 {
            crate::import_body::test_bench::paint(&ctx, &mut bench.state, &mut actions, Vec::new());
        }
        let shapes = crate::import_body::test_bench::shapes(
            &ctx,
            &mut bench.state,
            &mut actions,
            Vec::new(),
        );
        let shown = texts(&shapes);
        let at = |text: String| {
            shown
                .iter()
                .find(|t| t.text == text)
                .unwrap_or_else(|| panic!("{text} not painted: {shown:?}"))
                .center
        };
        let stroke = ctx.global_style().visuals.widgets.noninteractive.bg_stroke;
        let lines: Vec<(usize, [egui::Pos2; 2], egui::Stroke)> = shapes
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match &s.shape {
                egui::Shape::LineSegment { points, stroke } => Some((i, *points, *stroke)),
                _ => None,
            })
            .collect();
        let tab = at(tr!("import-grid-view-file"));
        let format = at(tr!("import-format-title"));
        let recognised = at(tr!("import-recognised"));
        // The body of the bench is 1280 x 740 at (10, 10).
        let (_, v, _) = lines
            .iter()
            .find(|(_, p, s)| *s == stroke && p[0].x == p[1].x && (p[1].y - 750.0).abs() < 1.0)
            .expect("the rule between the halves");
        assert!(v[0].y > recognised.y && v[0].y < format.y, "{v:?}");
        assert!(format.x < v[0].x && v[0].x < tab.x, "{v:?}");
        let (index, h, _) = lines
            .iter()
            .find(|(_, p, s)| {
                *s == stroke
                    && p[0].y == p[1].y
                    && p[0].x == v[0].x
                    && (p[1].x - 1290.0).abs() < 1.0
            })
            .expect("the rule under the header band");
        assert!(h[0].y > tab.y && h[0].y < tab.y + TAB_STRIP_HEIGHT, "{h:?}");
        let mark = shapes
            .iter()
            .position(|s| {
                matches!(&s.shape, egui::Shape::Rect(r) if r.fill == theme::accent()
                    && (r.rect.height() - 2.0).abs() < 0.1
                    && r.rect.x_range().contains(tab.x)
                    && r.rect.y_range().contains(h[0].y))
            })
            .expect("the mark of the File tab, on the rule");
        assert!(*index < mark, "the rule is under the mark");
        // No second rule of another grey where the strip stands.
        assert!(
            !lines.iter().any(|(_, p, s)| *s != stroke
                && p[0].y == p[1].y
                && (p[0].y - h[0].y).abs() < 3.0
                && p[0].x < tab.x
                && p[1].x > tab.x),
            "{lines:?}"
        );
        // « You get » stays on its side.
        let receipt = shown
            .iter()
            .find(|t| t.text.starts_with("You get"))
            .map(|t| t.center);
        assert!(receipt.is_none_or(|r| r.x < v[0].x), "{receipt:?}");
    }
}
