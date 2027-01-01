//! The left panel of the import screen, built
//! with the building blocks of the application. From top to bottom: the file
//! format (four drop-down lists), the block of the points to check, the
//! offer to save a template, « What was found » as readable rows. The model
//! (what was found, how sure) is `stokesforge_app_state::state::import_check`;
//! this file only paints it and turns clicks into [`CheckCmd`]s.

use std::sync::Arc;

use egui::{vec2, Rect, Sense, Stroke};
use stokesforge_app_state::state::{
    AdvancedChange, AdvancedSetting, AppState, CheckFinding, CheckKind, CheckView, Confidence,
    Evidence, FoundGroup, FoundRole, FoundRow, Offer, Piece, ToCheckPoint, ToCheckSource,
    ADVANCED_SETTINGS,
};
use stokesforge_app_state::tr;
use stokesforge_import::{BlockSplit, DateOrder, DecimalStyle, Encoding, Separator};
use stokesforge_ui_memory::{Key, Slot};

use super::check::{self, CheckCmd};
use super::{encoding_label, same_variant, GridOut, GridUi};
use stokesforge_widgets::cursors;
use stokesforge_widgets::form::{choice as form_choice, choice_by, drop_list, form, ChoiceOption};
use stokesforge_widgets::hover_help::{help_text, hover_help};
use stokesforge_widgets::icons::{icon_image, Icon, IconRole};
use stokesforge_widgets::list_row::{with_list_row_height, ListRowBackground, LIST_ROW_HEIGHT};
use stokesforge_widgets::menu_sections::MenuSections;
use stokesforge_widgets::tab_strip::TAB_STRIP_HEIGHT;
use stokesforge_widgets::theme::{self, import_color, ImportColor};

/// What the left panel needs to paint one frame.
pub(super) struct Left<'a> {
    pub(crate) state: &'a mut AppState,
    pub(crate) view: Arc<CheckView>,
    pub(crate) gs: &'a mut GridUi,
    pub(crate) out: &'a mut GridOut,
}

/// Paints the left panel in `rect`: one scroll area, the file format
/// always on top, then the review, or the offer, the points to check and what
/// was found.
pub(super) fn left_panel(ui: &mut egui::Ui, rect: Rect, l: Left<'_>) {
    let Left {
        state,
        view,
        gs,
        out,
    } = l;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect);
    // Each mode (the list, one doubt, the end of the review) starts at the top.
    let mode = (
        state.check_review_kind().map(|k| k as u8),
        state.check_review_done().is_some(),
    );
    theme::page_scroll_area()
        .id_salt(("stokesforge_import_j_left", mode))
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.set_width(rect.width() - theme::scroll_bar_allocated_width());
            format_row(ui, state, &view);
            if let Some(info) = state.check_review_info() {
                check::review_panel(ui, &info, gs, out);
                return;
            }
            if let Some(log) = state.check_review_done() {
                done_card(ui, &view, &log, out);
            }
            if let Some(offer) = state.template_offer() {
                offer_card(ui, &offer, out);
            }
            if let Some(note) = &view.note {
                ui.label(
                    egui::RichText::new(note).color(theme::warning_color(ui.visuals().dark_mode)),
                );
            }
            warnings_block(ui, state, &view, gs, out);
            found_rows(ui, state, &view, gs, out);
            advanced_fold(ui, state);
        });
    // A « To check » tag was clicked: its evidence stays framed for a moment.
    if let Some((ev, since)) = gs.pinned.clone() {
        let now = ui.input(|i| i.time);
        if now - since > PIN_SECONDS {
            gs.pinned = None;
        } else {
            check::focus_hint(gs, &ev, theme::accent());
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

/// How long the evidence of a clicked « To check » stays framed.
const PIN_SECONDS: f64 = 6.0;

// -- The file format -----------------------------------------------------------

/// « Name (glyph) »: `Semicolon (;)`.
fn named(name: String, glyph: impl std::fmt::Display) -> String {
    format!("{name} ({glyph})")
}

/// The name of a delimiter, with its character where it has one.
fn separator_name(separator: &Separator) -> String {
    match separator {
        Separator::Semicolon => named(tr!("import-delimiter-semicolon"), ';'),
        Separator::Comma => named(tr!("import-option-comma"), ','),
        Separator::Tab => tr!("import-delimiter-tab"),
        Separator::Whitespace => tr!("import-delimiter-whitespace"),
        Separator::Custom(c) => named(tr!("import-option-other"), c),
        Separator::FixedWidth(_) => tr!("import-delimiter-fixed"),
        Separator::Auto => tr!("common-auto"),
    }
}

/// What the « ? » quotes for a delimiter: its character, else its name.
fn separator_glyph(separator: &Separator) -> String {
    match separator {
        Separator::Semicolon => ";".to_string(),
        Separator::Comma => ",".to_string(),
        Separator::Custom(c) => c.to_string(),
        other => separator_name(other),
    }
}

fn separator_value(separator: &Separator, detected: &Separator) -> String {
    match separator {
        Separator::Auto => tr!("common-auto-value", value = separator_name(detected)),
        other => separator_name(other),
    }
}

fn decimal_name(decimal: DecimalStyle) -> String {
    match decimal {
        DecimalStyle::Comma => named(tr!("import-option-comma"), ','),
        DecimalStyle::Dot => named(tr!("import-option-dot"), '.'),
        DecimalStyle::Auto => tr!("common-auto"),
    }
}

fn decimal_value(decimal: DecimalStyle, detected: DecimalStyle) -> String {
    match decimal {
        DecimalStyle::Auto => tr!("common-auto-value", value = decimal_name(detected)),
        other => decimal_name(other),
    }
}

fn thousands_name(thousands: Option<char>) -> String {
    match thousands {
        None => tr!("import-option-none"),
        Some(' ') => tr!("import-option-space"),
        Some(',') => named(tr!("import-option-comma"), ','),
        Some('.') => named(tr!("import-option-dot"), '.'),
        Some('\'') => named(tr!("import-option-apostrophe"), '\''),
        Some(c) => named(tr!("import-option-other"), c),
    }
}

fn encoding_value(encoding: Encoding, detected_name: &str) -> String {
    match encoding {
        Encoding::Auto => tr!("common-auto-value", value = detected_name.to_string()),
        other => encoding_label(other),
    }
}

/// The closed list of a delimiter: its character, else its short name.
fn separator_short(separator: &Separator, detected: &Separator) -> String {
    match separator {
        Separator::Auto => separator_glyph(detected),
        other => separator_glyph(other),
    }
}

fn decimal_short(decimal: DecimalStyle, detected: DecimalStyle) -> String {
    match if decimal == DecimalStyle::Auto {
        detected
    } else {
        decimal
    } {
        DecimalStyle::Comma => ",".to_string(),
        _ => ".".to_string(),
    }
}

fn thousands_short(thousands: Option<char>) -> String {
    match thousands {
        None => tr!("import-option-none"),
        Some(' ') => tr!("import-option-space"),
        Some(c) => c.to_string(),
    }
}

/// An entry of a format list; returns true when it was clicked, the current
/// one included.
fn menu_entry(ui: &mut egui::Ui, selected: bool, text: String) -> bool {
    ui.add(stokesforge_widgets::menu_sections::MenuEntry::new(text).selected(selected))
        .clicked()
}

/// One setting of the format: its caption, then its list, which shows `short`;
/// the hover text gives the full name and value. Both take the given widths, so
/// that the two lines of a column are aligned.
fn format_list(
    ui: &mut egui::Ui,
    (caption, caption_width): (String, f32),
    (short, list_width): (String, f32),
    hint: String,
    menu: impl FnOnce(&mut egui::Ui),
) {
    let height = ui.spacing().interact_size.y;
    let id = ("stokesforge_import_format", caption.clone());
    ui.allocate_ui_with_layout(
        vec2(caption_width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(caption_width);
            ui.label(caption);
        },
    );
    ui.allocate_ui_with_layout(
        vec2(list_width, height),
        egui::Layout::top_down_justified(egui::Align::Min),
        |ui| {
            let combo = egui::ComboBox::from_id_salt(id)
                .selected_text(short)
                .width(list_width)
                .height(400.0)
                .truncate();
            drop_list(ui, combo, menu).on_hover_text(hint);
        },
    );
}

/// The width a caption takes.
fn caption_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_string(), font, ui.visuals().text_color())
        .size()
        .x
        .ceil()
}

/// « File format (?) », then Delimiter, Decimal, Thousands and Encoding, two on
/// a line, always visible; the « ? » says how each was found.
fn format_row(ui: &mut egui::Ui, state: &mut AppState, view: &CheckView) {
    let Some(import) = state.import_state() else {
        return;
    };
    let recipe = &import.recipe;
    let detected = &view.detected;
    let separator = recipe.separator.clone();
    let decimal = recipe.decimal;
    let thousands = recipe.thousands;
    let encoding = recipe.encoding;
    let full = |name: String, value: String| format!("{name}: {value}");

    // The line of the File | Result tabs, to its right.
    let line = egui::vec2(ui.available_width(), TAB_STRIP_HEIGHT);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(line, layout, |ui| {
        ui.set_min_height(TAB_STRIP_HEIGHT);
        ui.label(theme::section_heading(tr!("import-format-title")));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            hover_help(ui, |ui| {
                ui.set_max_width(360.0);
                ui.label(theme::bold(tr!("import-help-title")));
                ui.label(tr!(
                    "import-help-sep",
                    sep = separator_glyph(&separator),
                    rows = view.n_rows.to_string(),
                    cols = view.n_cols.to_string()
                ));
                if !view.decimal_sample.is_empty() {
                    if separator == Separator::Comma {
                        ui.label(tr!(
                            "import-help-decimal-point",
                            sample = view.decimal_sample.clone()
                        ));
                    } else {
                        ui.label(tr!(
                            "import-help-decimal",
                            sample = view.decimal_sample.clone(),
                            sep = separator_glyph(&separator)
                        ));
                    }
                }
                ui.label(view.encoding_detail.clone());
            });
        });
    });

    let captions = [
        tr!("import-format-short-delimiter"),
        tr!("import-format-short-decimal"),
        tr!("import-format-short-thousands"),
        tr!("import-format-short-encoding"),
    ];
    let shorts = [
        separator_short(&separator, &detected.separator),
        decimal_short(decimal, detected.decimal),
        thousands_short(thousands),
        match encoding {
            Encoding::Auto => view.encoding_name.clone(),
            other => encoding_label(other),
        },
    ];
    let widths = captions.each_ref().map(|c| caption_width(ui, c));
    let padding = 2.0 * ui.spacing().button_padding.x;
    // What a list needs to show its value whole, beside its arrow.
    let arrow = ui.spacing().icon_spacing + ui.spacing().icon_width;
    let needs = shorts
        .each_ref()
        .map(|v| caption_width(ui, v) + arrow + padding);
    let gap = theme::SPACE_ITEM;
    let mut left = widths[0].max(widths[2]);
    let mut right = widths[1].max(widths[3]);
    let (first_need, second_need) = (needs[0].max(needs[2]), needs[1].max(needs[3]));
    // What the captions leave to the two lists; the right one, which holds
    // the encodings, takes a little more.
    let lists = ui.available_width() - left - right - 2.0 * gap - theme::SPACE_SECTION;
    let two_columns = first_need + second_need <= lists;
    let (first, second) = if two_columns {
        let first = (lists * 0.45)
            .floor()
            .clamp(first_need, lists - second_need);
        (first, lists - first)
    } else {
        // Long texts (the pseudo-locale): one setting on each line.
        left = left.max(right);
        right = left;
        let list = ui.available_width() - left - gap;
        (list, list)
    };
    let [delimiter_caption, decimal_caption, thousands_caption, encoding_caption] = captions;
    let [delimiter_short, decimal_short, thousands_short, encoding_short] = shorts;
    let line =
        |ui: &mut egui::Ui, a: &mut dyn FnMut(&mut egui::Ui), b: &mut dyn FnMut(&mut egui::Ui)| {
            let row = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    add(ui);
                });
            };
            if two_columns {
                row(ui, &mut |ui| {
                    a(ui);
                    ui.add_space(theme::SPACE_SECTION - gap);
                    b(ui);
                });
            } else {
                row(ui, a);
                row(ui, b);
            }
        };

    let mut picked_separator = None;
    let mut picked_decimal = None;
    line(
        ui,
        &mut |ui| {
            format_list(
                ui,
                (delimiter_caption.clone(), left),
                (delimiter_short.clone(), first),
                full(
                    tr!("import-format-delimiter"),
                    separator_value(&separator, &detected.separator),
                ),
                |ui| picked_separator = separator_menu(ui, &separator, &detected.separator),
            );
        },
        &mut |ui| {
            format_list(
                ui,
                (decimal_caption.clone(), right),
                (decimal_short.clone(), second),
                full(
                    tr!("import-format-decimal"),
                    decimal_value(decimal, detected.decimal),
                ),
                |ui| {
                    let mut sections = MenuSections::new();
                    sections.section(ui, true, |ui| {
                        let auto = decimal_value(DecimalStyle::Auto, detected.decimal);
                        if menu_entry(ui, decimal == DecimalStyle::Auto, auto) {
                            picked_decimal = Some(DecimalStyle::Auto);
                        }
                    });
                    sections.section(ui, true, |ui| {
                        for d in [DecimalStyle::Comma, DecimalStyle::Dot] {
                            if menu_entry(ui, decimal == d, decimal_name(d)) {
                                picked_decimal = Some(d);
                            }
                        }
                    });
                },
            );
        },
    );
    if let Some(sep) = picked_separator {
        if let Some(import) = state.import_state_mut() {
            import.recipe.separator = sep;
        }
        state.check_touch(CheckKind::Separator);
    }
    if let Some(d) = picked_decimal {
        if let Some(import) = state.import_state_mut() {
            import.recipe.decimal = d;
        }
        state.check_touch(CheckKind::Decimal);
    }
    separator_field(ui, state, left, gap);

    let mut picked_thousands = None;
    let mut picked_encoding = None;
    line(
        ui,
        &mut |ui| {
            format_list(
                ui,
                (thousands_caption.clone(), left),
                (thousands_short.clone(), first),
                full(tr!("import-format-thousands"), thousands_name(thousands)),
                |ui| {
                    for t in [None, Some(' '), Some(','), Some('.'), Some('\'')] {
                        if menu_entry(ui, thousands == t, thousands_name(t)) {
                            picked_thousands = Some(t);
                        }
                    }
                },
            );
        },
        &mut |ui| {
            format_list(
                ui,
                (encoding_caption.clone(), right),
                (encoding_short.clone(), second),
                full(
                    tr!("import-format-encoding"),
                    encoding_value(encoding, &view.encoding_name),
                ),
                |ui| {
                    let mut sections = MenuSections::new();
                    sections.section(ui, true, |ui| {
                        let auto = encoding_value(Encoding::Auto, &view.encoding_name);
                        if menu_entry(ui, encoding == Encoding::Auto, auto) {
                            picked_encoding = Some(Encoding::Auto);
                        }
                    });
                    sections.section(ui, true, |ui| {
                        for e in [
                            Encoding::Utf8,
                            Encoding::Windows1252,
                            Encoding::Latin1,
                            Encoding::Utf16Le,
                            Encoding::Utf16Be,
                        ] {
                            if menu_entry(ui, encoding == e, encoding_label(e)) {
                                picked_encoding = Some(e);
                            }
                        }
                    });
                },
            );
        },
    );
    if let Some(t) = picked_thousands {
        if let Some(import) = state.import_state_mut() {
            import.recipe.thousands = t;
        }
        state.check_touch(CheckKind::Decimal);
    }
    if let Some(e) = picked_encoding {
        if let Some(import) = state.import_state_mut() {
            import.recipe.encoding = e;
        }
        state.check_touch(CheckKind::Encoding);
    }
}

/// The list of the delimiters; returns the one clicked.
fn separator_menu(
    ui: &mut egui::Ui,
    current: &Separator,
    detected: &Separator,
) -> Option<Separator> {
    let mut sections = MenuSections::new();
    let mut picked = None;
    sections.section(ui, true, |ui| {
        let auto = separator_value(&Separator::Auto, detected);
        if menu_entry(ui, matches!(current, Separator::Auto), auto) {
            picked = Some(Separator::Auto);
        }
    });
    sections.section(ui, true, |ui| {
        for sep in super::separator_options()
            .into_iter()
            .filter(|s| !matches!(s, Separator::Auto))
        {
            let selected = super::same_variant(current, &sep);
            let text = match &sep {
                Separator::Custom(_) => format!("{}…", tr!("import-option-other")),
                other => separator_name(other),
            };
            // The current kind picked again is no answer to the check.
            if menu_entry(ui, selected, text) && !selected {
                picked = Some(sep);
            }
        }
    });
    picked
}

/// The character or the widths of the two delimiters that need one, on a line
/// under the Delimiter list.
fn separator_field(ui: &mut egui::Ui, state: &mut AppState, caption_width: f32, gap: f32) {
    let mut changed = false;
    if let Some(import) = state.import_state_mut() {
        let caption = match &import.recipe.separator {
            Separator::Custom(_) => tr!("import-grid-other-char"),
            Separator::FixedWidth(_) => String::new(),
            _ => return,
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                vec2(caption_width, ui.spacing().interact_size.y),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(caption_width);
                    ui.label(caption);
                },
            );
            match &mut import.recipe.separator {
                Separator::Custom(c) => {
                    let mut text = c.to_string();
                    if stokesforge_widgets::text_in_view::add(
                        ui,
                        egui::TextEdit::singleline(&mut text).desired_width(40.0),
                    )
                    .changed()
                    {
                        if let Some(ch) = text.chars().last() {
                            *c = ch;
                            changed = true;
                        }
                    }
                }
                Separator::FixedWidth(widths) => {
                    let mut text = widths
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    let room = ui.available_width().min(200.0);
                    if stokesforge_widgets::text_in_view::add(
                        ui,
                        egui::TextEdit::singleline(&mut text).desired_width(room),
                    )
                    .changed()
                    {
                        *widths = text
                            .split(',')
                            .filter_map(|p| p.trim().parse::<usize>().ok())
                            .collect();
                        changed = true;
                    }
                }
                _ => {}
            }
        });
    }
    if changed {
        state.check_touch(CheckKind::Separator);
    }
}

// -- The points to check -----------------------------------------------------------

/// A sentence of a finding without its chips as buttons: « Line 18 is x′ (the
/// times) ».
fn plain(f: &CheckFinding) -> String {
    f.pieces
        .iter()
        .map(|piece| match piece {
            Piece::Text(text) => text.as_str(),
            Piece::Chip { text, .. } => text.as_str(),
        })
        .collect()
}

/// The frame that says what is not sure: a warning border, a light warning
/// fill, one block per point to check (its sentence: a click shows where it
/// comes from in the file and settles nothing; « Mark as Checked » beside it
/// settles it; a tie between two templates offers the other one), what the
/// file does not say, and the « Check Now » button that starts the review.
fn warnings_block(
    ui: &mut egui::Ui,
    state: &AppState,
    view: &CheckView,
    gs: &mut GridUi,
    out: &mut GridOut,
) {
    let dark = ui.visuals().dark_mode;
    let warn = theme::warning_color(dark);
    let points = state.to_check();
    let missing: Vec<&CheckFinding> = view
        .findings
        .iter()
        .filter(|f| f.confidence == Confidence::Missing)
        .collect();
    if points.is_empty() && missing.is_empty() {
        return;
    }
    ui.add_space(theme::SPACE_SECTION);
    egui::Frame::new()
        .fill(theme::import_warning_fill(dark))
        .stroke(Stroke::new(1.5, warn))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !points.is_empty() {
                ui.label(
                    theme::section_heading(tr!("import-check-warn-title", count = points.len()))
                        .size(16.0)
                        .color(warn),
                );
                ui.add_space(theme::SPACE_ITEM);
                for point in &points {
                    to_check_point(ui, view, point, gs, out);
                }
            }
            for f in &missing {
                let r = ui.add(egui::Label::new(plain(f)).wrap().sense(Sense::hover()));
                r.on_hover_text(tr!("import-check-missing-tip"));
            }
            if view.doubts().is_empty() {
                return;
            }
            ui.add_space(theme::SPACE_SECTION);
            let button = egui::Button::new(theme::bold(tr!("import-check-warn-check-now")))
                .fill(ui.visuals().selection.bg_fill)
                .min_size(vec2(
                    stokesforge_widgets::theme::FOOTER_BUTTON_SIZE.x + 24.0,
                    28.0,
                ));
            if cursors::clickable(ui.add(button)).clicked() {
                out.check.push(CheckCmd::ReviewStart(None));
            }
        });
}

/// Least width of a sentence of the « To check » block, beside its button.
const MIN_SENTENCE_W: f32 = 160.0;

/// One point to check: its sentence, « Mark as Checked » beside it, and, for
/// a tie, one button per other template.
fn to_check_point(
    ui: &mut egui::Ui,
    view: &CheckView,
    point: &ToCheckPoint,
    gs: &mut GridUi,
    out: &mut GridOut,
) {
    // The lines it comes from: the finding's own cells when it is a finding.
    let evidence: Vec<Evidence> = match &point.source {
        ToCheckSource::Finding(kind) => view
            .finding(*kind)
            .map(|f| f.evidence.clone())
            .unwrap_or_default(),
        _ => point
            .lines
            .iter()
            .map(|line| Evidence {
                line: *line,
                cell: None,
            })
            .collect(),
    };
    // « Mark as Checked » sits beside the sentence while the sentence keeps a
    // readable width, and moves below it otherwise (a long translation, a
    // narrow panel), never cut at the edge.
    let button_text = tr!("import-check-mark-checked");
    let button_w = ui
        .painter()
        .layout_no_wrap(
            button_text.clone(),
            egui::TextStyle::Button.resolve(ui.style()),
            ui.visuals().text_color(),
        )
        .size()
        .x
        + ui.spacing().button_padding.x * 2.0
        + ui.spacing().item_spacing.x;
    let beside = ui.available_width() - button_w >= MIN_SENTENCE_W;
    let sentence = |ui: &mut egui::Ui, gs: &mut GridUi, out: &mut GridOut| {
        let sense = if evidence.is_empty() {
            Sense::hover()
        } else {
            Sense::click()
        };
        let r = ui.add(egui::Label::new(point.sentence.clone()).wrap().sense(sense));
        if !evidence.is_empty() {
            let r = cursors::clickable(r).on_hover_text(tr!("import-check-tag-check-go"));
            if r.hovered() {
                check::focus_hint(gs, &evidence, theme::accent());
            }
            if r.clicked() {
                // Shows where to look; settles nothing.
                let now = ui.input(|i| i.time);
                gs.pinned = Some((evidence.clone(), now));
            }
        }
        if let ToCheckSource::Tie { others } = &point.source {
            ui.horizontal_wrapped(|ui| {
                for name in others {
                    let button = ui
                        .button(tr!("import-tie-use", name = name.clone()))
                        .on_hover_text(tr!("import-tie-use", "hint"));
                    if button.clicked() {
                        out.check.push(CheckCmd::UseTemplate(name.clone()));
                    }
                }
            });
        }
    };
    let mark = |ui: &mut egui::Ui, out: &mut GridOut| {
        if ui
            .button(button_text.clone())
            .on_hover_text(tr!("import-check-mark-checked", "hint"))
            .clicked()
        {
            out.check.push(CheckCmd::MarkPoint(point.id.clone()));
        }
    };
    if beside {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2((ui.available_width() - button_w).max(MIN_SENTENCE_W), 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| sentence(ui, gs, out),
            );
            mark(ui, out);
        });
    } else {
        ui.vertical(|ui| {
            sentence(ui, gs, out);
            mark(ui, out);
        });
    }
    ui.add_space(theme::SPACE_ITEM);
}

/// The card of the end of a review: what was decided.
fn done_card(ui: &mut egui::Ui, view: &CheckView, log: &[String], out: &mut GridOut) {
    let dark = ui.visuals().dark_mode;
    let green = theme::import_sure_color(dark);
    ui.add_space(theme::SPACE_SECTION);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, green))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if view.n_check == 0 {
                    ui.add(icon_image(Icon::Check, IconRole::Neutral));
                    ui.label(theme::section_heading(tr!("import-check-done-title")).color(green));
                } else {
                    ui.label(
                        theme::section_heading(tr!(
                            "import-check-done-left",
                            count = view.n_check.to_string()
                        ))
                        .color(green),
                    );
                }
            });
            for line in log {
                ui.label(format!("• {line}"));
            }
            if ui.button(tr!("import-check-done-close")).clicked() {
                out.check.push(CheckCmd::DoneClose);
            }
        });
}

/// « Save these settings for JASCO V-770 files? »
fn offer_card(ui: &mut egui::Ui, offer: &Offer, out: &mut GridOut) {
    ui.add_space(theme::SPACE_SECTION);
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::section_heading(tr!(
                "import-template-offer-title",
                name = offer.display.clone()
            )));
            ui.label(theme::secondary_text(tr!(
                "import-template-offer-name",
                name = offer.name.clone()
            )));
            ui.add_space(theme::SPACE_ITEM);
            ui.horizontal(|ui| {
                let save = egui::Button::new(tr!("import-template-offer-save"))
                    .fill(ui.visuals().selection.bg_fill);
                let r = ui.add(save).on_hover_ui(|ui| {
                    ui.set_max_width(320.0);
                    ui.label(theme::bold(tr!("import-template-offer-note-tip")));
                    for rule in &offer.rules {
                        ui.label(format!("• {rule}"));
                    }
                });
                if cursors::clickable(r).clicked() {
                    out.check.push(CheckCmd::SaveOpen);
                }
                if ui.button(tr!("import-template-offer-later")).clicked() {
                    out.check.push(CheckCmd::NotNow);
                }
            });
            let manage =
                ui.add(egui::Button::new(tr!("import-template-offer-manage")).frame(false));
            if cursors::clickable(manage).clicked() {
                out.check.push(CheckCmd::ManageOpen);
            }
        });
}

// -- What was found --------------------------------------------------------------------

fn group_title(group: FoundGroup) -> String {
    match group {
        FoundGroup::Data => tr!("import-found-group-data"),
        FoundGroup::Columns => tr!("import-found-group-columns"),
        FoundGroup::Sheet => tr!("import-found-group-sheet"),
    }
}

fn role_color(dark: bool, role: FoundRole) -> Option<egui::Color32> {
    match role {
        FoundRole::None => None,
        FoundRole::LongName => Some(import_color(dark, ImportColor::LongName)),
        FoundRole::Units => Some(import_color(dark, ImportColor::Units)),
        FoundRole::Comments => Some(import_color(dark, ImportColor::Comments)),
        FoundRole::XPrime => Some(import_color(dark, ImportColor::XPrime)),
    }
}

/// Least width of the right column of a row: the « To check » tag and its ✓.
const TAG_COLUMN_MIN_W: f32 = 118.0;

/// Width of the right column of a row: the « To check » tag and its ✓, wide
/// enough for the text of the current language (a long translation widens the
/// column instead of being cut at the edge of the panel).
fn tag_column_w(ui: &egui::Ui) -> f32 {
    let text_w = ui
        .painter()
        .layout_no_wrap(
            tr!("import-check-tag-check"),
            egui::FontId::proportional(theme::SECONDARY_TEXT_SIZE),
            ui.visuals().text_color(),
        )
        .size()
        .x;
    let pad = ui.spacing().button_padding.x * 2.0;
    // The tag button, the gap, the ✓ button.
    let wanted = text_w + pad + ui.spacing().item_spacing.x + ICON_COLUMN_W + pad;
    wanted.max(TAG_COLUMN_MIN_W)
}
/// Width of the icon column of a row.
const ICON_COLUMN_W: f32 = 18.0;
/// Spare width at the end of a row, against rounding and the scroll bar.
const ROW_SLACK: f32 = 6.0;

/// « What was found » as rows grouped under their titles. Hovering a row
/// frames its line in the grid; clicking its value opens the correction.
/// Every row has the same columns (icon, label, value, tag), so a long value
/// is cut with an ellipsis and never pushes the tag out of the panel.
fn found_rows(
    ui: &mut egui::Ui,
    state: &mut AppState,
    view: &Arc<CheckView>,
    gs: &mut GridUi,
    out: &mut GridOut,
) {
    let label_w = (ui.available_width() * 0.30).clamp(90.0, 140.0);
    let mut last: Option<FoundGroup> = None;
    for (index, row) in view.rows.iter().enumerate() {
        if last != Some(row.group) {
            // Room between two groups: the title alone separates them.
            ui.add_space(theme::SPACE_SECTION * 2.0);
            theme::section_title(ui, group_title(row.group));
            ui.add_space(theme::SPACE_ITEM);
            last = Some(row.group);
        }
        found_row(ui, state, view, row, index, label_w, gs, out);
    }
}

#[allow(clippy::too_many_arguments)]
fn found_row(
    ui: &mut egui::Ui,
    state: &mut AppState,
    view: &Arc<CheckView>,
    row: &FoundRow,
    index: usize,
    label_w: f32,
    gs: &mut GridUi,
    out: &mut GridOut,
) {
    let dark = ui.visuals().dark_mode;
    let warn = theme::warning_color(dark);
    let doubt = row.confidence == Confidence::Check;
    let background = ListRowBackground::reserve(ui);
    let total_w = ui.available_width();
    let tag_w = tag_column_w(ui);
    let gap = ui.spacing().item_spacing.x;
    // The tag column is reserved first, so a long value can only eat into
    // the value column; the slack keeps the ✓ clear of the scroll bar.
    let value_w = (total_w - ICON_COLUMN_W - label_w - tag_w - 3.0 * gap - ROW_SLACK).max(40.0);
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.visuals_mut().indent_has_left_vline = false;
        let mut value_response = None;
        with_list_row_height(ui, |ui| {
            ui.horizontal(|ui| {
                // Icon column.
                ui.allocate_ui_with_layout(
                    vec2(ICON_COLUMN_W, LIST_ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(ICON_COLUMN_W);
                        if doubt {
                            ui.add(icon_image(Icon::Stale, IconRole::Neutral));
                        } else {
                            ui.add(
                                icon_image(Icon::Check, IconRole::Neutral)
                                    .tint(theme::help_icon_tint()),
                            );
                        }
                    },
                );
                // Label column.
                ui.allocate_ui_with_layout(
                    vec2(label_w, LIST_ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(label_w);
                        ui.add(egui::Label::new(row.label.clone()).truncate());
                    },
                );
                // Value column: cut with an ellipsis, the whole text on hover.
                ui.allocate_ui_with_layout(
                    vec2(value_w, LIST_ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(value_w);
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                        let mut text = theme::bold(row.value.clone());
                        if let Some(color) = role_color(dark, row.role) {
                            text = text.color(color);
                        }
                        let full_w = ui
                            .painter()
                            .layout_no_wrap(
                                row.value.clone(),
                                egui::TextStyle::Body.resolve(ui.style()),
                                ui.visuals().text_color(),
                            )
                            .size()
                            .x;
                        let cut = full_w > value_w - 12.0;
                        let r = if row.chip.is_some() {
                            let r = ui.add(egui::Button::new(text).frame(false).truncate());
                            let r = cursors::clickable(r);
                            value_response = Some(r.clone());
                            r
                        } else {
                            ui.add(egui::Label::new(text).truncate().sense(Sense::hover()))
                        };
                        if cut {
                            r.on_hover_text(row.value.clone());
                        }
                    },
                );
                // Tag column: « To check » and « Mark as Checked ».
                ui.allocate_ui_with_layout(
                    vec2(tag_w, LIST_ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(tag_w);
                        if !doubt {
                            return;
                        }
                        let tag = egui::Button::new(
                            egui::RichText::new(tr!("import-check-tag-check"))
                                .color(warn)
                                .size(theme::SECONDARY_TEXT_SIZE),
                        )
                        .small();
                        let tag = cursors::clickable(ui.add(tag))
                            .on_hover_text(tr!("import-check-tag-check-go"));
                        if tag.clicked() {
                            // Shows the evidence; settles nothing.
                            let now = ui.input(|i| i.time);
                            gs.pinned = Some((row.evidence.clone(), now));
                        }
                        if stokesforge_widgets::icons::icon_button(
                            ui,
                            Icon::Check,
                            IconRole::Neutral,
                            tr!("import-check-mark-checked"),
                        )
                        .clicked()
                        {
                            out.check.push(CheckCmd::MarkChecked(row.kind));
                        }
                    },
                );
            });
        });
        if !row.source.is_empty() {
            ui.indent(("stokesforge_import_j_src", index), |ui| {
                ui.add(egui::Label::new(theme::secondary_text(row.source.clone())).wrap());
            });
        }
        ui.add_space(theme::SPACE_ITEM);
        value_response
    });
    let rect = inner.response.rect;
    background.paint(ui, rect, false, false);
    // A hairline under the row keeps the rows apart.
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    if let (Some(response), Some(chip)) = (inner.inner, row.chip) {
        let key = key_of(state, view, row);
        check::chip_popup(&response, state, view, row.kind, key, chip, gs, out);
    }
    let hovered = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| rect.contains(p))
        && !egui::Popup::is_any_open(ui.ctx());
    if hovered {
        check::focus_hint(gs, &row.evidence, theme::accent());
    }
}

/// The key of the file a row reads its value from (for the correction menu).
fn key_of(state: &AppState, view: &CheckView, row: &FoundRow) -> Option<String> {
    if row.kind == CheckKind::Comment {
        return state.import_state().and_then(|i| {
            i.recipe
                .header_props
                .iter()
                .find(|p| p.field == stokesforge_import::PropField::Comment)
                .map(|p| p.key.clone())
        });
    }
    view.finding(row.kind).and_then(|f| f.key.clone())
}

// -- Advanced ----------------------------------------------------------------------

/// Memory key of the draft of an Advanced text field (#716).
struct DraftKey;
impl Key for DraftKey {
    type Value = String;
}

/// A text field whose draft survives the frames while it has the focus (the
/// recipe stores the parsed value, which would eat a trailing comma as you
/// type). Returns the new text when the user changed it.
fn draft_text(ui: &mut egui::Ui, salt: &str, current: &str, width: f32) -> Option<String> {
    let id = ui.make_persistent_id(("stokesforge_import_advanced_text", salt));
    let draft_id = id.with("draft");
    let editing = ui.memory(|memory| memory.has_focus(id));
    let mut text = if editing {
        Slot::<DraftKey>::get(ui.ctx(), draft_id).unwrap_or_else(|| current.to_string())
    } else {
        current.to_string()
    };
    let response = stokesforge_widgets::text_in_view::add(
        ui,
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(width),
    );
    if response.has_focus() || response.changed() {
        Slot::<DraftKey>::set(ui.ctx(), draft_id, text.clone());
    }
    response.changed().then_some(text)
}

/// The rare settings (date order, characters removed, blocks, missing values,
/// comment prefix, skipped lines), in a fold closed by default at the bottom
/// of the panel. A setting that is not at its default value also reads as a
/// sentence just below the fold, so nothing set here stays hidden. Nothing
/// above or inside the fold changes height with a setting, so the control
/// just clicked never moves on screen.
fn advanced_fold(ui: &mut egui::Ui, state: &mut AppState) {
    let Some(recipe) = state.import_state().map(|i| i.recipe.clone()) else {
        return;
    };
    let mut changes: Vec<AdvancedChange> = Vec::new();
    // A new opening of the import is a new fold: closed by default (C1).
    let opening = state.import_opening();
    ui.add_space(theme::SPACE_SECTION * 2.0);
    form(ui, "stokesforge_import_advanced_form", |f| {
        f.collapsible(
            ("stokesforge_import_advanced", opening),
            tr!("import-advanced-title"),
            |f| {
                for setting in ADVANCED_SETTINGS {
                    let label = setting.label();
                    f.row(label, |ui| match setting {
                        AdvancedSetting::DateOrder => {
                            let mut order = recipe.date_order;
                            let options = [
                                ChoiceOption::new(
                                    DateOrder::DayFirst,
                                    tr!("import-advanced-date-day-first"),
                                ),
                                ChoiceOption::new(
                                    DateOrder::MonthFirst,
                                    tr!("import-advanced-date-month-first"),
                                ),
                            ];
                            if form_choice(
                                ui,
                                "stokesforge_import_advanced_date",
                                &mut order,
                                &options,
                            ) {
                                changes.push(AdvancedChange::DateOrder(order));
                            }
                        }
                        AdvancedSetting::SkipChars => {
                            let mut count = recipe.skip_chars;
                            if stokesforge_widgets::number_field::number_field(
                                ui,
                                "stokesforge_import_advanced_skip_chars",
                                &mut count,
                                &stokesforge_app_state::quantities::COUNT,
                            )
                            .changed
                            {
                                changes.push(AdvancedChange::SkipChars(count));
                            }
                            help_text(ui, tr!("import-advanced-skip-chars", "hint"));
                        }
                        AdvancedSetting::Blocks => {
                            let mut split = recipe.block_split.clone();
                            let options = [
                                ChoiceOption::new(
                                    BlockSplit::None,
                                    tr!("import-advanced-blocks-single"),
                                ),
                                ChoiceOption::new(
                                    BlockSplit::BlankLines,
                                    tr!("import-advanced-blocks-blank"),
                                ),
                                ChoiceOption::new(
                                    BlockSplit::BeforeLine(String::new()),
                                    tr!("import-advanced-blocks-line-start"),
                                ),
                            ];
                            ui.vertical(|ui| {
                                if choice_by(
                                    ui,
                                    "stokesforge_import_advanced_blocks",
                                    &mut split,
                                    &options,
                                    same_variant,
                                ) {
                                    changes.push(AdvancedChange::Blocks(split.clone()));
                                }
                                if let BlockSplit::BeforeLine(text) = &recipe.block_split {
                                    if let Some(new) = draft_text(ui, "blocks", text, 140.0) {
                                        changes.push(AdvancedChange::Blocks(
                                            BlockSplit::BeforeLine(new),
                                        ));
                                    }
                                }
                            });
                        }
                        AdvancedSetting::MissingValues => {
                            let current = recipe.missing_tokens.join(", ");
                            if let Some(text) = draft_text(ui, "missing", &current, 130.0) {
                                changes.push(AdvancedChange::MissingValues(text));
                            }
                            help_text(ui, tr!("import-advanced-missing", "hint"));
                        }
                        AdvancedSetting::CommentPrefix => {
                            if let Some(text) =
                                draft_text(ui, "comment", &recipe.comment_prefix, 80.0)
                            {
                                changes.push(AdvancedChange::CommentPrefix(text));
                            }
                            help_text(ui, tr!("import-advanced-comment-prefix", "hint"));
                        }
                        AdvancedSetting::SkipLines => {
                            let mut count = recipe.skip_data_rows;
                            if stokesforge_widgets::number_field::number_field(
                                ui,
                                "stokesforge_import_advanced_skip_lines",
                                &mut count,
                                &stokesforge_app_state::quantities::COUNT,
                            )
                            .changed
                            {
                                changes.push(AdvancedChange::SkipLines(count));
                            }
                            help_text(ui, tr!("import-advanced-skip-lines", "hint"));
                        }
                        AdvancedSetting::SheetName => {
                            let mut from_file = recipe.sheet_name_from_file;
                            let options = [
                                ChoiceOption::new(false, tr!("import-advanced-sheet-name-title")),
                                ChoiceOption::new(true, tr!("import-advanced-sheet-name-file")),
                            ];
                            if form_choice(
                                ui,
                                "stokesforge_import_advanced_sheet_name",
                                &mut from_file,
                                &options,
                            ) {
                                changes.push(AdvancedChange::SheetNameFromFile(from_file));
                            }
                            help_text(ui, tr!("import-advanced-sheet-name", "hint"));
                        }
                    });
                }
            },
        );
    });
    for change in changes {
        state.import_set_advanced(change);
    }
    // After the fold, and after this frame's changes: the sentences grow or
    // shrink below the clicked control, never above it.
    let sentences = state.import_advanced_sentences();
    if !sentences.is_empty() {
        ui.add_space(theme::SPACE_SECTION * 2.0);
        theme::section_title(ui, tr!("import-advanced-set-title"));
        for sentence in &sentences {
            ui.add(egui::Label::new(format!("• {sentence}")).wrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_ui_testkit::{context, image, texts};

    /// While the field has the focus, what is typed ("1,", which the recipe
    /// would parse back to "1") stays on the next pass; without the focus the
    /// field shows the recipe value. Witness: with the draft never stored, the
    /// next pass shows "1".
    #[test]
    fn a_focused_draft_is_kept_and_an_unfocused_field_shows_the_recipe_value() {
        let ctx = context();
        let field = std::cell::Cell::new(egui::Id::NULL);
        let pass = |events: Vec<egui::Event>| {
            let shapes = image(&ctx, events, |ui| {
                field.set(ui.make_persistent_id(("stokesforge_import_advanced_text", "salt")));
                draft_text(ui, "salt", "1", 120.0);
            });
            texts(&shapes)
                .into_iter()
                .map(|t| t.text)
                .collect::<Vec<_>>()
        };
        pass(Vec::new());
        ctx.memory_mut(|memory| memory.request_focus(field.get()));
        pass(Vec::new());
        pass(Vec::new());
        assert!(ctx.memory(|memory| memory.has_focus(field.get())));
        pass(vec![egui::Event::Text(",".to_owned())]);
        let shown = pass(Vec::new());
        assert!(shown.iter().any(|t| t == "1,"), "draft kept: {shown:?}");
        ctx.memory_mut(|memory| memory.surrender_focus(field.get()));
        let shown = pass(Vec::new());
        assert!(
            shown.iter().any(|t| t == "1") && !shown.iter().any(|t| t == "1,"),
            "recipe value without the focus: {shown:?}"
        );
    }

    use crate::import_body::test_bench::{bench, Bench, SURE};
    use stokesforge_app_state::i18n::{test_language, Language};
    use stokesforge_ui_testkit::{click, Text};

    /// The format block alone, as wide as in the narrowest left panel.
    struct Format {
        bench: Bench,
        ctx: egui::Context,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    /// The narrowest left panel (`LEFT_MIN_W`), less its scroll bar.
    fn panel_width() -> f32 {
        380.0 - theme::scroll_bar_allocated_width()
    }

    impl Format {
        fn new() -> Self {
            let mut bench = bench(SURE);
            bench.state.check_review_sync();
            let mut format = Self {
                bench,
                ctx: context(),
                shapes: Vec::new(),
            };
            format.settle();
            format
        }

        fn paint(ui: &mut egui::Ui, state: &mut AppState) {
            let view = state.import_check().expect("a file is read");
            let rect = Rect::from_min_size(egui::pos2(10.0, 10.0), vec2(panel_width(), 600.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            child.set_width(rect.width());
            format_row(&mut child, state, &view);
        }

        fn pass(&mut self, events: Vec<egui::Event>) {
            let state = &mut self.bench.state;
            self.shapes = image(&self.ctx, events, |ui| Self::paint(ui, state));
        }

        fn settle(&mut self) {
            for _ in 0..3 {
                self.pass(Vec::new());
            }
        }

        fn click(&mut self, pos: egui::Pos2) {
            let state = &mut self.bench.state;
            click(&self.ctx, pos, egui::PointerButton::Primary, |ui| {
                Self::paint(ui, state)
            });
            self.settle();
        }

        fn shown(&self) -> Vec<Text> {
            texts(&self.shapes)
        }

        /// The height of a plain button: the standard control height.
        fn control_height(&self) -> f32 {
            let mut height = 0.0;
            let ctx = context();
            image(&ctx, Vec::new(), |ui| {
                height = ui.button("Text").rect.height();
            });
            height
        }

        fn find(&self, text: &str) -> Option<egui::Pos2> {
            self.shown()
                .iter()
                .find(|t| t.text.trim_end() == text)
                .map(|t| t.center)
        }

        /// The frames of the four lists, in reading order (a text field is
        /// taller).
        fn lists(&self) -> Vec<Rect> {
            let height = self.control_height();
            let mut frames: Vec<Rect> = self
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(r)
                        if r.brush.is_none()
                            && r.rect.width() > 40.0
                            && (r.rect.height() - height).abs() < 1.0 =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            frames.sort_by(|a, b| {
                (a.top(), a.left())
                    .partial_cmp(&(b.top(), b.left()))
                    .unwrap()
            });
            frames
        }

        fn recipe(&self) -> &stokesforge_import::ImportRecipe {
            &self.bench.state.import_state().unwrap().recipe
        }

        fn set(&mut self, change: impl FnOnce(&mut stokesforge_import::ImportRecipe)) {
            change(&mut self.bench.state.import_state_mut().unwrap().recipe);
            self.bench.state.check_review_sync();
            self.settle();
        }

        /// Opens the list `index` and clicks its row `text`.
        fn pick(&mut self, index: usize, text: &str) {
            let list = self.lists()[index];
            self.click(list.center());
            let row = self
                .shown()
                .iter()
                .find(|t| t.text == text && !list.contains(t.center))
                .map(|t| t.center)
                .unwrap_or_else(|| panic!("no {text}: {:?}", self.shown()));
            self.click(row);
            assert!(
                !egui::Popup::is_any_open(&self.ctx),
                "{text}: the list closes"
            );
        }

        fn marked(&self) -> usize {
            self.bench.state.remembered_answers().len()
        }
    }

    /// #770: at 380 pt and in every language, the four lists are of the
    /// standard height, inside the panel, their values whole: two aligned
    /// columns, or one in the pseudo-locale.
    /// Witnesses: captions and lists without their widths; a list at
    /// `min_size` 28; the lists twice as wide.
    #[test]
    fn the_format_lists_are_two_aligned_columns_that_fit() {
        use stokesforge_app_state::i18n::LANGUAGE_VARIABLE;
        let _language = test_language(Language::English);
        the_format_lists_fit(Language::English);
        // Another language is one process of its own (#729).
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name = format!("{module}::the_format_lists_fit_in_the_process_language");
        for language in Language::ALL {
            if language == Language::English {
                continue;
            }
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    name.as_str(),
                    "--exact",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(LANGUAGE_VARIABLE, language.tag())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{stdout}\n{stderr}");
            assert!(
                stdout.contains(&format!("format lists checked in {}", language.tag())),
                "the child did not run in {language:?}:\n{stdout}"
            );
        }
    }

    #[test]
    #[ignore = "run in a subprocess by the_format_lists_are_two_aligned_columns_that_fit"]
    fn the_format_lists_fit_in_the_process_language() {
        let language = stokesforge_app_state::i18n::language();
        assert_ne!(language, Language::English);
        println!("format lists checked in {}", language.tag());
        the_format_lists_fit(language);
    }

    fn the_format_lists_fit(language: Language) {
        let mut format = Format::new();
        for (separator, encoding) in [
            (Separator::Auto, Encoding::Auto),
            (Separator::Whitespace, Encoding::Windows1252),
            (Separator::FixedWidth(vec![10]), Encoding::Utf16Le),
        ] {
            format.set(|recipe| {
                recipe.separator = separator;
                recipe.encoding = encoding;
            });
            let lists = format.lists();
            assert_eq!(lists.len(), 4, "{language:?}: {lists:?}");
            if language == Language::PseudoEnglish {
                // Its long texts: one setting on each line.
                for list in &lists[1..] {
                    assert_eq!(list.left(), lists[0].left(), "{lists:?}");
                    assert_eq!(list.width(), lists[0].width(), "{lists:?}");
                }
            } else {
                assert!(
                    (lists[0].top() - lists[1].top()).abs() < 2.0,
                    "{language:?}: {lists:?}"
                );
                assert_eq!(lists[0].left(), lists[2].left(), "{language:?}: {lists:?}");
                assert_eq!(lists[1].left(), lists[3].left(), "{language:?}: {lists:?}");
                assert_eq!(
                    lists[0].width(),
                    lists[2].width(),
                    "{language:?}: {lists:?}"
                );
                assert_eq!(
                    lists[1].width(),
                    lists[3].width(),
                    "{language:?}: {lists:?}"
                );
            }
            let right = 10.0 + panel_width() + 0.5;
            let height = format.control_height();
            for list in &lists {
                assert!(
                    (list.height() - height).abs() < 0.5,
                    "{language:?}: {list:?}"
                );
                assert!(list.right() <= right, "{language:?}: {lists:?}");
            }
            for clipped in &format.shapes {
                let egui::Shape::Text(text) = &clipped.shape else {
                    continue;
                };
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                let words = &text.galley.job.text;
                assert_eq!(text.galley.rows.len(), 1, "{language:?}: {words} wraps");
                assert!(rect.right() <= right, "{language:?}: {words} is cut");
                if let Some(list) = lists
                    .iter()
                    .find(|l| l.contains(rect.left_center() + vec2(1.0, 0.0)))
                {
                    // The value leaves the caret its room.
                    let value = words.trim_end();
                    let end = rect.left()
                        + text.galley.rows[0]
                            .glyphs
                            .iter()
                            .take(value.chars().count())
                            .map(|g| g.advance_width)
                            .sum::<f32>();
                    assert!(
                        end <= list.right() - stokesforge_widgets::icons::ICON_SIZE,
                        "{language:?}: {value} under the caret of {list:?}"
                    );
                }
            }
        }
    }

    /// #770: each list writes the recipe, marks its check and closes; picking
    /// the current value again still marks it, but not for the delimiter.
    /// Witnesses: no `check_touch`; `choice` without `ui.close()`; a pick of
    /// the current delimiter kept; a pick of another current value ignored.
    #[test]
    fn each_format_list_writes_the_recipe_and_marks_the_check() {
        let _language = test_language(Language::English);
        type Read = fn(&stokesforge_import::ImportRecipe) -> String;
        let separator: Read = |r| format!("{:?}", r.separator);
        let decimal: Read = |r| format!("{:?}", r.decimal);
        let thousands: Read = |r| format!("{:?}", r.thousands);
        let encoding: Read = |r| format!("{:?}", r.encoding);
        for (index, row, read, wanted) in [
            (0, "Tab".to_owned(), separator, "Tab"),
            (1, decimal_name(DecimalStyle::Comma), decimal, "Comma"),
            (2, thousands_name(Some(' ')), thousands, "Some(' ')"),
            (3, encoding_label(Encoding::Latin1), encoding, "Latin1"),
        ] {
            let mut format = Format::new();
            assert_eq!(format.marked(), 0, "{row}");
            format.pick(index, &row);
            assert_eq!(read(format.recipe()), wanted, "{row}");
            assert_eq!(format.marked(), 1, "{row} is checked");
            for answer in format.bench.state.remembered_answers() {
                format
                    .bench
                    .state
                    .forget_remembered_answer(&answer.kind, &answer.doubt);
            }
            assert_eq!(format.marked(), 0, "{row}");
            format.pick(index, &row);
            assert_eq!(read(format.recipe()), wanted, "{row} again");
            let checked = usize::from(index != 0);
            assert_eq!(format.marked(), checked, "{row} again");
        }
    }

    /// #770: « Other… » and « Fixed width » keep their field, under the lists'
    /// first line, and what is typed reaches the recipe; picking the same kind
    /// again keeps it. Witness: the pick always overwriting the separator.
    #[test]
    fn other_and_fixed_width_keep_their_field() {
        let _language = test_language(Language::English);
        for (row, typed, wanted) in [
            (
                format!("{}…", tr!("import-option-other")),
                "#",
                Separator::Custom('#'),
            ),
            (
                tr!("import-delimiter-fixed"),
                "0",
                Separator::FixedWidth(vec![100]),
            ),
        ] {
            let mut format = Format::new();
            format.pick(0, &row);
            let current = match &wanted {
                Separator::Custom(_) => "|",
                _ => "10",
            };
            // The list shows the character too: the field is off the lists.
            let lists = format.lists();
            let field = format
                .shown()
                .iter()
                .find(|t| t.text == current && !lists.iter().any(|l| l.contains(t.center)))
                .map(|t| t.center)
                .unwrap_or_else(|| panic!("no field"));
            assert!(
                field.y > format.lists()[0].bottom() && field.y < format.lists()[2].top(),
                "{row}: between the two lines"
            );
            format.click(field + vec2(6.0, 0.0));
            format.pass(vec![egui::Event::Text(typed.to_owned())]);
            format.settle();
            assert_eq!(format.recipe().separator, wanted, "{row}");
            format.pick(0, &row);
            assert_eq!(format.recipe().separator, wanted, "{row} again");
        }
    }

    /// #770: hovering the « ? » of the title says how each was found.
    #[test]
    fn the_help_of_the_format_says_how_each_was_found() {
        let _language = test_language(Language::English);
        let mut format = Format::new();
        let title = tr!("import-help-title");
        assert!(format.find(&title).is_none());
        let line = format
            .find(&tr!("import-format-title"))
            .expect("the title")
            .y;
        let mark = egui::pos2(10.0 + panel_width() - 8.0, line);
        format.pass(vec![egui::Event::PointerMoved(mark)]);
        for _ in 0..10 {
            format.pass(Vec::new());
        }
        assert!(format.find(&title).is_some(), "{:?}", format.shown());
    }
}
