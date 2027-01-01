//! The "form" building block (#227, `docs/interface-standard.md`, § Choices,
//! layout): a **two-column** grid — labels on the left, fields
//! aligned on one vertical, checkboxes and notes in the fields column
//! (S-L1) — and the **exclusive choice** that is painted as radio buttons for
//! 2 or 3 options, as a dropdown list from 4 (S-C1), radios side by side if
//! each label fits in 3 words, one under the other otherwise (S-C2).
//!
//! Why not `egui::Grid`: an egui grid has no cell spanning two columns,
//! so a section title (S-L3) would widen the labels column there, and
//! `add_space` is forbidden in it (egui assertion) — yet the section title
//! sets its gap. The building block keeps ordinary rows
//! (`ui.horizontal`), where the "?" icon of `hover_help` is placed as elsewhere,
//! and aligns the fields column on the widest label, measured on the
//! previous frame and kept in egui's memory under the form's identifier
//! (as `egui::Grid` does for its columns). When this
//! width changes (first frame, other page), the frame is redone
//! (`request_discard`): a misaligned form is never seen.
//!
//! The Tab order follows the reading order (S-K6) because the rows are
//! painted from top to bottom and, within a row, from left to right: a
//! form does not have to set it.
//!
//! No collapsible section in a form (S-L5): too long, it goes into
//! tabs (`tab_strip`). The only exception, [`Form::collapsible`] (S-L8, #344):
//! an "Advanced" block closed by default, for settings that are almost never
//! touched and whose default is Auto. The field widths are those of
//! [`theme::FieldWidth`] (S-L2); the gaps, [`theme::SPACE_ITEM`] and
//! [`theme::SPACE_SECTION`] (S-L4).

use std::hash::Hash;

use crate::color_picker::{color_button, ColorUsage, PickerEnv};
use crate::theme;
use stokesforge_ui_memory::{Key, Slot};

use crate::hover_help::help_beside;
use crate::menu_sections::{keep_above, rows_of_a_list, MenuEntry};

/// A form being painted: see [`form`].
pub struct Form<'a> {
    ui: &'a mut egui::Ui,
    /// Width of the labels column kept for this frame (the widest of the
    /// previous frame).
    label_width: f32,
    /// The widest label painted in this frame.
    widest: f32,
    /// The labels column has a width given by the caller, and labels wrap in
    /// it ([`form_fixed`]).
    fixed: bool,
}

/// The width of the labels column of a form.
struct LabelWidthKey;
impl Key for LabelWidthKey {
    type Value = f32;
}

/// Paints a form as a two-column grid (S-L1): `add` places its
/// rows through [`Form::row`], [`Form::field`], [`Form::note`] and
/// [`Form::section`]. `id_salt` tells two forms of the same `Ui` apart.
pub fn form<R>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Form<'_>) -> R,
) -> R {
    let id = ui.make_persistent_id(("stokesforge_form", id_salt));
    let label_width = Slot::<LabelWidthKey>::get(ui.ctx(), id).unwrap_or(0.0);
    let (inner, widest) = {
        let mut form = Form {
            ui: &mut *ui,
            label_width,
            widest: 0.0,
            fixed: false,
        };
        let inner = add(&mut form);
        (inner, form.widest)
    };
    if (widest - label_width).abs() > 0.5 {
        Slot::<LabelWidthKey>::set(ui.ctx(), id, widest);
        ui.ctx().request_discard("labels column of a form");
    }
    inner
}

/// [`form`] with a labels column of `label_width`, whatever its labels: a long
/// label wraps inside it. For a window whose pages change in place (Graph
/// Properties, #686): the fields column does not move from a page or a value
/// to the next.
pub fn form_fixed<R>(
    ui: &mut egui::Ui,
    label_width: f32,
    add: impl FnOnce(&mut Form<'_>) -> R,
) -> R {
    add(&mut Form {
        ui,
        label_width,
        widest: 0.0,
        fixed: true,
    })
}

impl Form<'_> {
    /// The form's `Ui`, for what spans the whole width (a
    /// table, a preview, a list of rows).
    pub fn ui(&mut self) -> &mut egui::Ui {
        self.ui
    }

    /// A section title (S-L3), over the whole width: [`theme::section_title`].
    pub fn section(&mut self, title: impl Into<String>) -> egui::Response {
        theme::section_title(self.ui, title)
    }

    /// A row: `label` in the labels column, `field` in the fields column
    /// (the field, then if applicable its "?" icon).
    pub fn row<R>(
        &mut self,
        label: impl Into<egui::WidgetText>,
        field: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        let label_width = self.label_width;
        if self.fixed {
            return self
                .ui
                .horizontal(|ui| {
                    let height = ui.spacing().interact_size.y;
                    ui.allocate_ui_with_layout(
                        egui::vec2(label_width, height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(label_width);
                            ui.set_max_width(label_width);
                            ui.add(egui::Label::new(label).wrap());
                        },
                    );
                    // The fields wrap in what is left of the page.
                    ui.horizontal_wrapped(field).inner
                })
                .inner;
        }
        let (inner, width) = self
            .ui
            .horizontal(|ui| {
                let width = ui.label(label).rect.width();
                ui.add_space((label_width - width).max(0.0));
                (field(ui), width)
            })
            .inner;
        self.widest = self.widest.max(width);
        inner
    }

    /// A row without a label: `field` in the fields column (checkbox,
    /// button, group of radios under its label).
    ///
    /// Its texts wrap within the column (#525): a horizontal row extends
    /// them by default, and a long checkbox label (the French tick labels
    /// checkbox of the Axes page) then ran past the dialog edge and widened
    /// the `Ui`, so that the notes below wrapped past it too.
    pub fn field<R>(&mut self, field: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let indent = self.indent();
        self.ui
            .horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.add_space(indent);
                field(ui)
            })
            .inner
    }

    /// A checkbox in the fields column, its reminder as a "?" icon
    /// on the right if `hint` is given. Returns `true` if it changed.
    pub fn checkbox(
        &mut self,
        value: &mut bool,
        text: impl Into<egui::WidgetText>,
        hint: Option<String>,
    ) -> bool {
        self.field(|ui| match hint {
            Some(hint) => help_beside(ui, hint, |ui| ui.checkbox(value, text).changed()),
            None => ui.checkbox(value, text).changed(),
        })
    }

    /// A color row: `label` on the left, the swatch of the common picker
    /// ([`color_button`], identified by its label like
    /// `color_field`) in the fields column. Returns `true` when a gesture
    /// has just ended.
    pub fn color(
        &mut self,
        label: &str,
        value: &mut String,
        usage: ColorUsage,
        auto_label: Option<&str>,
        env: &mut PickerEnv,
    ) -> bool {
        self.row(label, |ui| {
            color_button(ui, label, value, usage, auto_label, env)
        })
    }

    /// A faded plain text (side effect, scope: S-M1) in the fields column,
    /// which wraps within its column.
    pub fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        let indent = self.note_indent();
        self.ui.horizontal_top(|ui| {
            ui.add_space(indent);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(theme::secondary_text(text)).wrap());
            });
        });
    }

    /// Like [`Form::note`], but at body size ([`theme::dimmed_text`]): for an
    /// empty state or a warning in the fields column rather than a help.
    pub fn note_dimmed(&mut self, text: impl Into<String>) {
        let text = text.into();
        let indent = self.note_indent();
        self.ui.horizontal_top(|ui| {
            ui.add_space(indent);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(theme::dimmed_text(text)).wrap());
            });
        });
    }

    /// The rows of `add`, greyed out if `enabled` is false (S-G4: values
    /// visible and kept). Returns the group's response, for its reason.
    pub fn enabled<R>(
        &mut self,
        enabled: bool,
        add: impl FnOnce(&mut Form<'_>) -> R,
    ) -> egui::InnerResponse<R> {
        let label_width = self.label_width;
        let fixed = self.fixed;
        let mut widest = self.widest;
        let response = self.ui.add_enabled_ui(enabled, |ui| {
            let mut inner_form = Form {
                ui,
                label_width,
                widest,
                fixed,
            };
            let inner = add(&mut inner_form);
            widest = inner_form.widest;
            inner
        });
        self.widest = widest;
        response
    }

    /// A collapsible block (S-L8, #344), **closed by default**: an arrow and its
    /// title on a row, then the rows of `add` — in the same grid,
    /// hence aligned on the fields above — when it is open. Returns
    /// `None` when closed. The open/closed state lives in egui's memory under
    /// `id_salt`: it is kept for the session, never in the file.
    /// Reserved for "Advanced" settings whose defaults are all Auto; a
    /// form that is too long always goes into tabs (S-L5).
    pub fn collapsible<R>(
        &mut self,
        id_salt: impl Hash + std::fmt::Debug,
        title: impl Into<String>,
        add: impl FnOnce(&mut Form<'_>) -> R,
    ) -> Option<R> {
        self.collapsible_open(id_salt, title, false, add)
    }

    /// [`Self::collapsible`] that is **open the first time** it is painted
    /// when `default_open` (a block that holds a value already set); after
    /// that, egui's memory keeps what the user chose.
    pub fn collapsible_open<R>(
        &mut self,
        id_salt: impl Hash + std::fmt::Debug,
        title: impl Into<String>,
        default_open: bool,
        add: impl FnOnce(&mut Form<'_>) -> R,
    ) -> Option<R> {
        let id = self
            .ui
            .make_persistent_id(("stokesforge_form_fold", id_salt));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            self.ui.ctx(),
            id,
            default_open,
        );
        let title = title.into();
        let accessible_title = title.clone();
        // Arrow and title are a single clickable area, in the labels column
        // like "Tick direction": no dead space between them, and
        // the title is not selectable (S-L8).
        let (toggled, width) = self
            .ui
            .horizontal(|ui| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let galley = ui
                    .painter()
                    .layout_no_wrap(title, font, ui.visuals().text_color());
                let icon = ui.spacing().icon_width;
                let gap = ui.spacing().icon_spacing;
                let size = egui::vec2(
                    icon + gap + galley.size().x,
                    galley.size().y.max(ui.spacing().interact_size.y),
                );
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &accessible_title)
                });
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + icon / 2.0, rect.center().y),
                    egui::vec2(icon, icon),
                );
                let icon_response =
                    ui.interact(icon_rect, response.id.with("icon"), egui::Sense::hover());
                let openness = if state.is_open() { 1.0 } else { 0.0 };
                egui::collapsing_header::paint_default_icon(ui, openness, &icon_response);
                let color = if response.hovered() {
                    ui.visuals().strong_text_color()
                } else {
                    ui.visuals().text_color()
                };
                ui.painter().galley(
                    egui::pos2(
                        rect.left() + icon + gap,
                        rect.center().y - galley.size().y / 2.0,
                    ),
                    galley,
                    color,
                );
                (response.clicked(), rect.width())
            })
            .inner;
        self.widest = self.widest.max(width);
        if toggled {
            state.toggle(self.ui);
        }
        let open = state.is_open();
        state.store(self.ui.ctx());
        open.then(|| add(self))
    }

    /// Notes take the whole width of a fixed form: in what is left beside
    /// its labels column they would run to a dozen lines.
    fn note_indent(&self) -> f32 {
        if self.fixed {
            0.0
        } else {
            self.indent()
        }
    }

    /// The indent of the fields column: the labels column and
    /// the gap between the two columns.
    fn indent(&self) -> f32 {
        if self.label_width > 0.0 {
            self.label_width + self.ui.spacing().item_spacing.x
        } else {
            0.0
        }
    }
}

/// How an exclusive choice is painted (S-C1, S-C2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChoiceLayout {
    /// 2 or 3 options with labels of at most 3 words: radios side by side.
    RadiosRow,
    /// 2 or 3 options of which a label exceeds 3 words: radios one under
    /// the other.
    RadiosColumn,
    /// 4 options or more: dropdown list.
    List,
}

/// The number of options from which a choice becomes a list (S-C1).
pub(crate) const LIST_FROM: usize = 4;

/// The number of words beyond which the radios go one under the other (S-C2).
const RADIO_ROW_WORDS: usize = 3;

/// The decision of S-C1 and S-C2, pure: the shape of a choice from its labels.
pub(crate) fn choice_layout<S: AsRef<str>>(labels: &[S]) -> ChoiceLayout {
    if labels.len() >= LIST_FROM {
        ChoiceLayout::List
    } else if labels
        .iter()
        .all(|label| label.as_ref().split_whitespace().count() <= RADIO_ROW_WORDS)
    {
        ChoiceLayout::RadiosRow
    } else {
        ChoiceLayout::RadiosColumn
    }
}

/// An option of a [`choice`]: its value, its label, and the optional
/// reminder placed as a "?" icon next to its radio (or as a bubble on its
/// list entry).
pub struct ChoiceOption<T> {
    pub(crate) value: T,
    pub(crate) label: String,
    pub(crate) hint: Option<String>,
    pub(crate) disabled: Option<String>,
}

impl<T> ChoiceOption<T> {
    /// An option without a reminder.
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            hint: None,
            disabled: None,
        }
    }

    /// Greys out an option with the reason for the refusal shown on hover.
    pub fn disabled(mut self, reason: Option<String>) -> Self {
        self.disabled = reason;
        self
    }

    /// The same option, with its reminder.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// The application's drop-down list: egui's `ComboBox`, its list kept above
/// the window it belongs to, its rows touching like a menu's (#809, guard
/// `drop_down_lists_go_through_drop_list`). What [`choice_by`] drops from four options, and
/// what a list with sections or a field of its own is made of.
pub fn drop_list(
    ui: &mut egui::Ui,
    combo: egui::ComboBox,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let window = ui.layer_id();
    let mut shown = None;
    let response = combo
        .show_ui(ui, |ui| {
            keep_above(ui.ctx(), window, ui.layer_id());
            rows_of_a_list(ui);
            contents(ui);
            shown = Some((ui.layer_id(), ui.min_rect().height()));
        })
        .response;
    if let Some((list, height)) = shown {
        let key = response.id;
        let before = Slot::<ListHeightKey>::get(ui.ctx(), key);
        if before.is_some_and(|before| height > before + 0.5) {
            measure_again(ui.ctx(), list);
        }
        Slot::<ListHeightKey>::set(ui.ctx(), key, height);
    }
    response
}

/// Memory key of the height a drop-down list had at the last frame it was open.
struct ListHeightKey;
impl Key for ListHeightKey {
    type Value = f32;
}

/// Gives the open list `layer` room again. egui sizes a list when it opens: one
/// whose content grows afterwards (a name field) would stay at its old height
/// and scroll. The area of a sizing pass leaves the default height, which the
/// next frame of the list shrinks to its content. The width stays: the list
/// takes all of the one it is given.
fn measure_again(ctx: &egui::Context, layer: egui::LayerId) {
    let Some(area) = ctx.memory(|memory| memory.area_rect(layer.id)) else {
        return;
    };
    egui::Area::new(layer.id)
        .order(layer.order)
        .sizing_pass(true)
        .interactable(false)
        .show(ctx, |ui| {
            ui.allocate_space(egui::vec2(area.width(), ui.spacing().default_area_size.y));
        });
}

/// An exclusive choice among fixed options, painted per [`choice_layout`]:
/// radios (2–3 options) or dropdown list (4 and more). `same` says whether a
/// value is the current option (equality, or same variant when the option
/// carries a parameter). Returns `true` if the user picked a **different**
/// option, written into `value`.
pub fn choice_by<T: Clone>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    value: &mut T,
    options: &[ChoiceOption<T>],
    same: impl Fn(&T, &T) -> bool,
) -> bool {
    let labels: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
    let current = options.iter().position(|option| same(&option.value, value));
    let mut picked = None;
    match choice_layout(&labels) {
        ChoiceLayout::List => {
            let shown = current.map(|index| labels[index]).unwrap_or_default();
            // egui cuts the list at `combo_height` (200 px) and scrolls: nine
            // scales (#656) would hide the last row. Grow with the options,
            // up to a cap.
            let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            let height =
                (options.len() as f32 * (row + 4.0) + 16.0).clamp(ui.spacing().combo_height, 400.0);
            let mut combo = egui::ComboBox::from_id_salt(id_salt)
                .selected_text(shown)
                .height(height);
            // A selected text wider than what is left of the row (a long unit
            // in a narrow dialog, #657) would run past the dialog edge: the box
            // then takes what is left and cuts its text. A text that fits keeps
            // the box as it was.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let selected = ui
                .painter()
                .layout_no_wrap(shown.to_owned(), font, egui::Color32::PLACEHOLDER)
                .size()
                .x;
            let room = ui.available_width();
            if selected + ui.spacing().icon_width + 2.0 * ui.spacing().button_padding.x > room {
                combo = combo.width(room).truncate();
            }
            drop_list(ui, combo, |ui| {
                for (index, option) in options.iter().enumerate() {
                    let mut entry = ui
                        .add_enabled(
                            option.disabled.is_none(),
                            MenuEntry::new(option.label.as_str()).selected(current == Some(index)),
                        )
                        .on_disabled_hover_text(option.disabled.as_deref().unwrap_or_default());
                    if let Some(hint) = &option.hint {
                        entry = entry.on_hover_text(hint);
                    }
                    if entry.clicked() {
                        picked = Some(index);
                    }
                }
            });
        }
        layout => {
            let radios = |ui: &mut egui::Ui| {
                // A label that does not fit wraps (#335), it is not
                // clipped by the edge of the column.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.push_id(id_salt, |ui| {
                    for (index, option) in options.iter().enumerate() {
                        let radio = |ui: &mut egui::Ui| {
                            ui.add_enabled(
                                option.disabled.is_none(),
                                egui::RadioButton::new(
                                    current == Some(index),
                                    option.label.as_str(),
                                ),
                            )
                            .on_disabled_hover_text(option.disabled.as_deref().unwrap_or_default())
                        };
                        let clicked = match &option.hint {
                            Some(hint) => help_beside(ui, hint.clone(), radio).clicked(),
                            None => radio(ui).clicked(),
                        };
                        if clicked {
                            picked = Some(index);
                        }
                    }
                });
            };
            // A radio wider than what is left of the row does not wrap in a
            // wrapping row (#686): the column wraps its text.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let icon = ui.spacing().icon_width + ui.spacing().icon_spacing;
            // Within what shows: a page beside a scroll bar clips before
            // its own edge.
            let room = ui
                .available_width()
                .min(ui.clip_rect().right() - ui.cursor().left())
                .max(0.0);
            let fits = labels.iter().all(|label| {
                let text = ui.painter().layout_no_wrap(
                    (*label).to_owned(),
                    font.clone(),
                    egui::Color32::PLACEHOLDER,
                );
                icon + text.size().x <= room
            });
            if layout == ChoiceLayout::RadiosRow && fits {
                ui.horizontal_wrapped(radios);
            } else {
                ui.vertical(|ui| {
                    if !fits {
                        ui.set_max_width(room);
                    }
                    radios(ui);
                });
            }
        }
    }
    match picked {
        Some(index) if current != Some(index) => {
            *value = options[index].value.clone();
            true
        }
        _ => false,
    }
}

/// [`choice_by`] for values comparable by equality.
pub fn choice<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    value: &mut T,
    options: &[ChoiceOption<T>],
) -> bool {
    choice_by(ui, id_salt, value, options, |a, b| a == b)
}

/// The corner radius of a text surrounded by [`toggle_texts`].
const TOGGLE_TEXT_RADIUS: u8 = 6;

/// **Surrounded texts** that act as toggle buttons (#270): a
/// rounded frame around each label, the current option as a solid background in
/// the accent color, the others as an outline only. A click on another
/// option makes it current (returns `true`); a click on the current one changes
/// nothing. It is an exclusive choice, but for the tool row of the analysis
/// preview, where radios would weigh down a bar that changes with the analysis;
/// everywhere else, [`choice`]. Painted by hand: egui's selected background
/// is reserved for the current row of a list.
pub fn toggle_texts<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    value: &mut T,
    options: &[ChoiceOption<T>],
) -> bool {
    let mut picked = None;
    ui.push_id(id_salt, |ui| {
        ui.horizontal(|ui| {
            for (index, option) in options.iter().enumerate() {
                let active = *value == option.value;
                let font = egui::TextStyle::Button.resolve(ui.style());
                // Color chosen at paint time (`galley` takes it as a fallback).
                let galley = ui.painter().layout_no_wrap(
                    option.label.clone(),
                    font,
                    egui::Color32::PLACEHOLDER,
                );
                let size = galley.size() + egui::vec2(16.0, 6.0);
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        ui.is_enabled(),
                        active,
                        option.label.as_str(),
                    )
                });
                let radius = egui::CornerRadius::same(TOGGLE_TEXT_RADIUS);
                let (text_color, outline) = if active {
                    ui.painter().rect_filled(rect, radius, theme::accent());
                    (theme::text_on_accent(), theme::accent())
                } else {
                    let line = if response.hovered() {
                        ui.visuals().widgets.hovered.bg_stroke
                    } else {
                        ui.visuals().widgets.inactive.bg_stroke
                    };
                    (ui.visuals().text_color(), line.color)
                };
                ui.painter().rect_stroke(
                    rect,
                    radius,
                    egui::Stroke::new(1.0, outline),
                    egui::StrokeKind::Inside,
                );
                ui.painter()
                    .galley(rect.center() - galley.size() / 2.0, galley, text_color);
                if response.clicked() {
                    picked = Some(index);
                }
                if let Some(hint) = &option.hint {
                    response.on_hover_text(hint);
                }
            }
        });
    });
    match picked {
        Some(index) if options[index].value != *value => {
            *value = options[index].value.clone();
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {

    use super::{
        choice, choice_layout, form, form_fixed, toggle_texts, ChoiceLayout, ChoiceOption,
    };
    use crate::theme;
    use stokesforge_ui_testkit::{click, context, image, texts};

    /// #686: the fields column of a fixed form does not depend on the labels;
    /// a long label wraps. Witness: `form` in place of `form_fixed` moves the
    /// field with the label.
    #[test]
    fn a_fixed_form_keeps_its_fields_column_and_wraps_long_labels() {
        let context = context();
        let paint = |label: &str| {
            let painted = texts(&image(&context, Vec::new(), |ui| {
                form_fixed(ui, 100.0, |form| {
                    form.row(label, |ui| ui.label("field"));
                });
            }));
            painted.iter().find(|t| t.text == "field").unwrap().center
        };
        paint("Short");
        let short = paint("Short");
        let long = "A label much too long for one hundred points of width";
        paint(long);
        assert_eq!(paint(long).x, short.x);
    }

    /// #782: a long checkbox label wraps and leaves its "?" inside the
    /// form. Witness: a label wrapped on the whole width, the icon past it.
    #[test]
    fn a_long_checkbox_keeps_its_help_icon_inside_the_form() {
        let context = context();
        let text = "A checkbox label much too long for a narrow form column";
        let mut overflow = f32::MAX;
        for _ in 0..2 {
            let _ = image(&context, Vec::new(), |ui| {
                ui.set_max_width(260.0);
                form_fixed(ui, 100.0, |form| {
                    let right = form.ui.max_rect().right();
                    let mut value = false;
                    form.checkbox(&mut value, text, Some("Help".into()));
                    overflow = form.ui.min_rect().right() - right;
                });
            });
        }
        assert!(overflow <= 0.5, "{overflow}");
    }

    /// #809: the rows of a drop-down list touch. A click between two of them
    /// picks one, it does not close the list on nothing. Witness: egui's own
    /// spacing, which leaves a gap between the rows.
    #[test]
    fn a_click_between_two_rows_of_a_list_picks_one() {
        let context = context();
        let options = [
            ChoiceOption::new(0, "Alpha"),
            ChoiceOption::new(1, "Bravo"),
            ChoiceOption::new(2, "Charlie"),
            ChoiceOption::new(3, "Delta"),
        ];
        let mut value = 0;
        let mut content = |ui: &mut egui::Ui| {
            choice(ui, "list", &mut value, &options);
        };
        let place = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            texts(shapes)
                .iter()
                .find(|t| t.text == label)
                .unwrap()
                .center
        };
        image(&context, Vec::new(), &mut content);
        let closed = image(&context, Vec::new(), &mut content);
        click(
            &context,
            place(&closed, "Alpha"),
            egui::PointerButton::Primary,
            &mut content,
        );
        image(&context, Vec::new(), &mut content);
        let open = image(&context, Vec::new(), &mut content);
        let (b, c) = (place(&open, "Bravo"), place(&open, "Charlie"));
        click(
            &context,
            egui::pos2(b.x, (b.y + c.y) / 2.0),
            egui::PointerButton::Primary,
            &mut content,
        );
        assert!(value == 1 || value == 2, "picked {value}");
    }

    /// #811: hovering a row of a list moves no text and draws no outline,
    /// for the current row as for another. Witness: rows whose highlight is
    /// shrunk by `expansion`, or painted by egui's own selectable button.
    #[test]
    fn hovering_a_row_of_a_list_moves_no_text_and_draws_no_outline() {
        let context = context();
        theme::install(&context);
        let options = [
            ChoiceOption::new(0, "Alpha"),
            ChoiceOption::new(1, "Bravo"),
            ChoiceOption::new(2, "Charlie"),
            ChoiceOption::new(3, "Delta"),
        ];
        let mut value = 0;
        let mut content = |ui: &mut egui::Ui| {
            choice(ui, "list", &mut value, &options);
        };
        // The last painted: the row, not the closed box above it.
        let place = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            texts(shapes)
                .iter()
                .rfind(|t| t.text == label)
                .unwrap()
                .center
        };
        image(&context, Vec::new(), &mut content);
        let closed = image(&context, Vec::new(), &mut content);
        click(
            &context,
            place(&closed, "Alpha"),
            egui::PointerButton::Primary,
            &mut content,
        );
        image(&context, Vec::new(), &mut content);
        let rest = image(&context, Vec::new(), &mut content);
        for label in ["Alpha", "Bravo"] {
            let at_rest = place(&rest, label);
            let over = vec![egui::Event::PointerMoved(at_rest)];
            image(&context, over, &mut content);
            let hovered = image(&context, Vec::new(), &mut content);
            assert_eq!(place(&hovered, label), at_rest, "{label} moved");
            let outlined = hovered.iter().any(|shape| match &shape.shape {
                egui::Shape::Rect(rect) => {
                    rect.stroke.width > 0.0
                        && rect.stroke.color == theme::accent()
                        && rect.rect.contains(at_rest)
                }
                _ => false,
            });
            assert!(!outlined, "{label} has an outline");
        }
    }

    /// S-C1, S-C2: 2–3 options as radios, side by side as long as each label
    /// fits in 3 words; 4 and more as a list, whatever their length.
    #[test]
    fn the_shape_of_a_choice_follows_the_number_of_options_and_words() {
        assert_eq!(choice_layout(&["Dot", "Comma"]), ChoiceLayout::RadiosRow);
        assert_eq!(
            choice_layout(&["None", "Constant", "Linear"]),
            ChoiceLayout::RadiosRow
        );
        assert_eq!(
            choice_layout(&["One sheet per file", "Side by side"]),
            ChoiceLayout::RadiosColumn,
            "a label of 4 words puts the radios one under the other"
        );
        assert_eq!(
            choice_layout(&["a b c", "d e f"]),
            ChoiceLayout::RadiosRow,
            "3 words still fit on the row"
        );
        assert_eq!(choice_layout(&["a", "b", "c", "d"]), ChoiceLayout::List);
        assert_eq!(
            choice_layout(&["one two three four", "b", "c", "d"]),
            ChoiceLayout::List,
            "from 4 options, the list, even with a long label"
        );
    }

    /// #686: radios side by side stay on one row when each fits, and stack
    /// when one is wider than the row. Witness: `fits` forced either way.
    #[test]
    fn radios_stack_only_when_one_is_wider_than_the_row() {
        let context = context();
        let rows = |width: f32| {
            let options = [
                ChoiceOption::new(0, "Extraordinarily"),
                ChoiceOption::new(1, "Short"),
            ];
            let paint = || {
                texts(&image(&context, Vec::new(), |ui| {
                    ui.set_max_width(width);
                    choice(ui, "radios", &mut 0, &options);
                }))
            };
            paint();
            let painted = paint();
            let y = |label: &str| {
                let found = painted.iter().find(|t| t.text.starts_with(label));
                found.unwrap().center.y
            };
            y("Short") - y("Extra")
        };
        assert_eq!(rows(400.0), 0.0);
        assert!(rows(60.0) > 0.0);
    }

    /// S-L1: the fields column is one vertical, whatever the
    /// row's label; a checkbox without a label is placed there too. Witness:
    /// the labels, for their part, all start on the left, at different widths.
    #[test]
    fn the_fields_of_a_form_are_aligned_on_one_vertical() {
        let context = context();
        let mut checkbox = false;
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = image(&context, Vec::new(), |ui| {
                form(ui, "trial", |form| {
                    form.row("Short", |ui| ui.label("field one"));
                    form.row("A much longer label", |ui| ui.label("field two"));
                    form.checkbox(&mut checkbox, "checkbox", None);
                    form.note("note");
                });
            });
        }
        // The painted rectangle of a text (its galley placed on the screen).
        let rect = |needle: &str| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == needle => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{needle:?} non peint"))
        };
        let field_one = rect("field one").left();
        assert!((field_one - rect("field two").left()).abs() < 0.5);
        assert!(
            rect("checkbox").left() > field_one,
            "the checkbox is in the fields column (after its tick)"
        );
        assert!((rect("note").left() - field_one).abs() < 0.5);
        // Witness: the labels start from the same left edge, and the longest
        // pushes the fields column beyond its end.
        let long = rect("A much longer label");
        assert!((rect("Short").left() - long.left()).abs() < 0.5);
        assert!(field_one > long.right());
        assert!(rect("Short").right() < long.right());
    }

    /// A click on a radio picks its value; a click on the already
    /// picked option returns no change.
    #[test]
    fn a_click_on_a_radio_picks_its_option() {
        let context = context();
        let mut value = 1;
        let options = [ChoiceOption::new(1, "One"), ChoiceOption::new(2, "Two")];
        let change = std::cell::Cell::new(false);
        let paint = |events: Vec<egui::Event>, value: &mut i32| {
            texts(&image(&context, events, |ui| {
                change.set(choice(ui, "radios", value, &options));
            }))
        };
        let painted_texts = paint(Vec::new(), &mut value);
        let two = painted_texts
            .iter()
            .find(|t| t.text == "Two")
            .unwrap()
            .center;
        let click_event = |pressed| egui::Event::PointerButton {
            pos: two,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        paint(vec![egui::Event::PointerMoved(two)], &mut value);
        paint(vec![click_event(true)], &mut value);
        paint(vec![click_event(false)], &mut value);
        assert_eq!(value, 2);
        assert!(change.get());
        paint(vec![click_event(true)], &mut value);
        paint(vec![click_event(false)], &mut value);
        assert!(!change.get(), "the already picked option changes nothing");
    }
    /// #335: in a narrow column, radios side by side or one under
    /// the other wrap instead of overflowing (and being clipped).
    #[test]
    fn radios_in_a_narrow_column_do_not_overflow() {
        let context = context();
        let mut value = 1;
        let options = [
            ChoiceOption::new(1, "Mathematical Correction"),
            ChoiceOption::new(2, "Constant (point)"),
        ];
        let width = 120.0;
        let shapes = image(&context, Vec::new(), |ui| {
            ui.allocate_ui(egui::vec2(width, 400.0), |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        choice(ui, "narrow", &mut value, &options);
                    });
                });
            });
        });
        for shape in &shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                let right_edge = text.pos.x + text.galley.rect.right();
                assert!(
                    right_edge <= width + 1.0,
                    "{:?} overflows the column ({right_edge} > {width})",
                    text.galley.job.text
                );
            }
        }
    }

    /// #657: a dropdown list whose selected text is wider than the room left
    /// stays inside its column (the Unit list of the Top tab, in a narrow
    /// dialog, ran past the edge). Witness: drop the width cap in `choice_by`.
    #[test]
    fn a_dropdown_with_a_long_selected_text_stays_in_its_column() {
        let context = context();
        let mut value = 1;
        let options: Vec<_> = (1..=4)
            .map(|n| ChoiceOption::new(n, format!("Same as bottom, number {n} with a long tail")))
            .collect();
        let width = 160.0;
        let shapes = image(&context, Vec::new(), |ui| {
            ui.allocate_ui(egui::vec2(width, 400.0), |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    choice(ui, "list", &mut value, &options);
                });
            });
        });
        let mut found = false;
        for shape in &shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                if text.galley.job.text.starts_with("Same as") {
                    found = true;
                    let right_edge = text.pos.x + text.galley.rect.right();
                    assert!(right_edge <= width + 1.0, "{right_edge} > {width}");
                }
            }
        }
        assert!(found, "the selected text is painted");
    }

    /// #657: a list whose selected text fits keeps its natural width even when
    /// another option is long. Witness: the cap decided on the widest option.
    #[test]
    fn a_dropdown_whose_selected_text_fits_keeps_its_width() {
        let context = context();
        let mut value = 1;
        let options = [
            ChoiceOption::new(1, "A"),
            ChoiceOption::new(2, "B"),
            ChoiceOption::new(3, "C"),
            ChoiceOption::new(4, "An option much too long to fit in the narrow row at all"),
        ];
        let width = 160.0;
        let shapes = image(&context, Vec::new(), |ui| {
            ui.allocate_ui(egui::vec2(width, 400.0), |ui| {
                ui.horizontal(|ui| {
                    choice(ui, "fits", &mut value, &options);
                });
            });
        });
        let right = shapes
            .iter()
            .map(|shape| shape.shape.visual_bounding_rect().right())
            .filter(|x| x.is_finite())
            .fold(0.0_f32, f32::max);
        // Content shapes only: the combo box stays well short of the row end.
        assert!(right < width - 40.0, "the box stretched to {right}");
    }

    /// The same refusal must hold in radios and in a dropdown list.
    #[test]
    fn a_greyed_out_option_cannot_be_picked_in_radios_or_in_a_list() {
        use stokesforge_ui_testkit::click;
        for count in [2, 4] {
            let context = context();
            let mut value = 1;
            let options: Vec<_> = (1..=count)
                .map(|n| {
                    ChoiceOption::new(n, n.to_string()).disabled((n == 2).then(|| "refusal".into()))
                })
                .collect();
            let mut paint = |ui: &mut egui::Ui| {
                choice(ui, "refusal", &mut value, &options);
            };
            let mut painted = image(&context, vec![], &mut paint);
            if count == 4 {
                let position = texts(&painted)
                    .iter()
                    .find(|t| t.text == "1")
                    .unwrap()
                    .center;
                click(&context, position, egui::PointerButton::Primary, &mut paint);
                painted = image(&context, vec![], &mut paint);
            }
            let position = texts(&painted)
                .iter()
                .find(|t| t.text == "2")
                .unwrap()
                .center;
            click(&context, position, egui::PointerButton::Primary, &mut paint);
            assert_eq!(value, 1);
        }
    }

    /// #270: surrounded texts are an exclusive toggle choice. The
    /// current option has the solid accent background and its light text; a click on
    /// the other makes it current; a click on the current one changes nothing.
    #[test]
    fn surrounded_texts_toggle_and_mark_the_current_option() {
        let context = context();
        let value = std::cell::Cell::new(1);
        let changes = std::cell::Cell::new(0);
        let options = vec![ChoiceOption::new(1, "Point"), ChoiceOption::new(2, "Zone")];
        let mut paint = |ui: &mut egui::Ui| {
            let mut current = value.get();
            if toggle_texts(ui, "toggle", &mut current, &options) {
                changes.set(changes.get() + 1);
            }
            value.set(current);
        };
        let painted = image(&context, vec![], &mut paint);
        let filled = |painted: &[egui::epaint::ClippedShape]| {
            painted
                .iter()
                .filter(|p| matches!(&p.shape, egui::Shape::Rect(r) if r.fill == theme::accent()))
                .count()
        };
        assert_eq!(filled(&painted), 1, "only one option is solid");
        let text = |painted: &[egui::epaint::ClippedShape], needle: &str| {
            texts(painted)
                .into_iter()
                .find(|t| t.text == needle)
                .unwrap()
        };
        assert_eq!(text(&painted, "Point").color, theme::text_on_accent());
        assert_ne!(text(&painted, "Zone").color, theme::text_on_accent());
        let (point, zone) = (
            text(&painted, "Point").center,
            text(&painted, "Zone").center,
        );
        click(&context, point, egui::PointerButton::Primary, &mut paint);
        assert_eq!(
            (value.get(), changes.get()),
            (1, 0),
            "the current one: nothing changes"
        );
        click(&context, zone, egui::PointerButton::Primary, &mut paint);
        assert_eq!((value.get(), changes.get()), (2, 1));
        let painted = image(&context, vec![], &mut paint);
        assert_eq!(filled(&painted), 1);
        assert_eq!(
            text(&painted, "Zone").color,
            theme::text_on_accent(),
            "Zone is solid"
        );
    }
}
