//! The shared building block for menu sections (#155, grammar of
//! `docs/menus.md`): every menu, menu bar or right-click, arranges its
//! entries in **sections** (main action, create, clipboard, organize, delete,
//! exit, `Properties…`) and places a thin line only **between two present
//! sections** — never at the start, at the end, or doubled.
//!
//! Why a building block rather than hand-written `ui.separator()` calls: a
//! menu whose section depends on the target ("Show Data" only on a curve) left
//! an orphan line as soon as the section disappeared. Here the caller only
//! says whether the section **exists** for this target; the line follows. The
//! only `ui.separator()` of a menu is the one in [`section_separator`] (guard
//! `no_raw_separator_in_a_menu`, `tests/guards.rs`, no exemption).
//!
//! "Absent" (not applicable to the target) is not "greyed out" (relevant but
//! momentarily impossible, with a `.disabled` tooltip): an absent section is
//! not called at all, a greyed-out section is painted with its entries greyed
//! out.
//!
//! An exclusive choice in a menu (Type ▸, Role ▸, language, SVG text) is
//! painted by [`menu_choice`]: a **lone check mark** in front of the current
//! option, with no radio and no selection background (S-C3, #227).
//!
//! A menu has **no dead zone** (#764): a click that hit no entry closed the
//! menu, and egui's rows left gaps around every entry and rule. Rows therefore
//! touch ([`MENU_ROW_HEIGHT`]), only a click *outside* the menu closes it (an
//! action entry calls `ui.close()` itself), and a second right-click beside an
//! open menu moves it there. The highlight of an entry stays smaller than its
//! click zone. Every right-click menu goes through [`context_menu`], every
//! submenu or menu button through [`menu_button`], every drop-down opened by a
//! [`caret_button`] through [`drop_down`], every action entry is a
//! [`MenuEntry`], and the menu bar takes [`menu_config`] (guard `menus_go_through_the_helper`,
//! `tests/guards.rs`, which refuses a menu built by hand; it does not see a
//! caret button opened by something else than [`drop_down`]). Buttons that
//! stand side by side switch on hover like the titles of the bar
//! ([`toggle_on_hover`]).
//!
//! A modal window is in the layer order of egui's popups, so a popup of a
//! window stays above it only as its sublayer ([`keep_above`]).

use egui::containers::menu::{is_in_menu, menu_style, MenuButton, MenuConfig, SubMenuButton};

/// Height of a menu entry, which is its click zone; rows touch each other.
const MENU_ROW_HEIGHT: f32 = 22.0;

/// Height of the highlight of an entry, centred in its click zone.
const HIGHLIGHT_HEIGHT: f32 = 18.0;

/// Height of the strip holding the rule between two sections, the only place
/// of a menu without an entry.
const MENU_RULE_HEIGHT: f32 = 3.0;

/// egui's menu style, with touching rows. Buttons and checkboxes take
/// `interact_size.y` by themselves.
fn style_of_a_menu(style: &mut egui::Style) {
    menu_style(style);
    style.spacing.item_spacing.y = 0.0;
    style.spacing.interact_size.y = MENU_ROW_HEIGHT;
}

/// The configuration of the menus of a menu bar or menu button; submenus
/// inherit it.
pub fn menu_config() -> MenuConfig {
    MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .style(style_of_a_menu)
}

/// Keeps `layer` right above `window`, the window it belongs to. egui sorts the
/// layers of one order by who asked to come to the top, and keeps their old
/// places among those who asked in the same frame: a list reopened by a click
/// that also raises its modal window (press and release in one frame) stayed
/// behind the window. Call it in every frame that shows `layer`. Nothing to do
/// for a window of a lower order, which its popups are always above.
pub fn keep_above(ctx: &egui::Context, window: egui::LayerId, layer: egui::LayerId) {
    if window.order == layer.order {
        ctx.set_sublayer(window, layer);
    }
}

/// The right-click menu of `response`.
pub fn context_menu(response: &egui::Response, contents: impl FnOnce(&mut egui::Ui)) {
    let popup = egui::Popup::context_menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .style(style_of_a_menu);
    let above = |layer| keep_above(&response.ctx, response.layer_id, layer);
    if !(response.secondary_clicked() && popup.is_open()) {
        if let Some(shown) = popup.show(contents) {
            above(shown.response.layer_id);
        }
        return;
    }
    // A second right-click beside the open menu. egui moves the menu, then
    // closes it in the same frame because the click is "outside" of it and of
    // its open submenu: ignore the click for this frame. The submenu is not
    // painted in that frame (the ids under `sized_again` differ), so it has no
    // say and egui forgets it. The pass only measures: discard it, or the empty
    // box of the popup, still at its old size, would show for one frame. The
    // next pass of the same frame has no click and paints the menu as usual.
    let shown = popup
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .show(|ui| sized_again(ui, contents));
    if let Some(shown) = shown {
        above(shown.response.layer_id);
    }
    response
        .ctx
        .request_discard("a right-click menu moved: measure its new content");
}

/// Paints `contents` as the first frame of a menu does, invisible and at its
/// natural size: egui measures a popup only when it was not open the frame
/// before, so a moved menu would keep the width of the previous target.
fn sized_again(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let room = egui::Rect::from_min_size(ui.cursor().min, ui.spacing().default_area_size);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(room)
            .sizing_pass()
            .invisible(),
        contents,
    );
}

/// The highlight of the entry `response`, of the colour of its state (nothing
/// at rest). A highlight as tall as the click zone looks heavy and off-centre:
/// it is a rectangle of its own, [`HIGHLIGHT_HEIGHT`] tall.
fn highlight(response: &egui::Response, visuals: &egui::style::WidgetVisuals) -> egui::Shape {
    let inset = ((response.rect.height() - HIGHLIGHT_HEIGHT) / 2.0).max(0.0);
    egui::Shape::rect_filled(
        response.rect.shrink2(egui::vec2(0.0, inset)),
        visuals.corner_radius,
        visuals.weak_bg_fill,
    )
}

/// An action entry of a menu: an egui button whose highlight is painted apart
/// from its click zone ([`highlight`]). egui paints a button's frame over the
/// whole zone and has no setting for the height alone.
#[must_use = "add the entry to a menu with `ui.add`"]
pub struct MenuEntry<'a>(egui::Button<'a>);

impl<'a> MenuEntry<'a> {
    pub fn new(label: impl egui::IntoAtoms<'a>) -> Self {
        Self(egui::Button::new(label))
    }

    /// The shortcut, in grey on the right.
    pub fn shortcut_text(self, text: impl egui::IntoAtoms<'a>) -> Self {
        Self(self.0.shortcut_text(text))
    }
}

impl egui::Widget for MenuEntry<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let behind = ui.painter().add(egui::Shape::Noop);
        let response = ui.add(self.0.fill(egui::Color32::TRANSPARENT));
        let shape = highlight(&response, ui.style().interact(&response));
        ui.painter().set(behind, shape);
        response
    }
}

/// `ui.menu_button` for the menus: in a menu, the entry of a submenu,
/// highlighted like a [`MenuEntry`]; elsewhere (menu bar, strip), a button that
/// opens a menu with [`menu_config`].
pub fn menu_button<'a, R>(
    ui: &mut egui::Ui,
    label: impl egui::IntoAtoms<'a>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    if !is_in_menu(ui) {
        let (response, inner) = MenuButton::new(label)
            .config(menu_config())
            .ui(ui, contents);
        return egui::InnerResponse::new(inner.map(|inner| inner.inner), response);
    }
    let behind = ui.painter().add(egui::Shape::Noop);
    let button = egui::Button::new(label)
        .right_text(SubMenuButton::RIGHT_ARROW)
        .fill(egui::Color32::TRANSPARENT);
    let (response, inner) = SubMenuButton::from_button(button).ui(ui, contents);
    // An open submenu keeps its entry marked while the pointer is in it.
    let at_rest =
        !(response.hovered() || response.has_focus() || response.is_pointer_button_down_on());
    let visuals = if inner.is_some() && at_rest {
        &ui.visuals().widgets.open
    } else {
        ui.style().interact(&response)
    };
    ui.painter().set(behind, highlight(&response, visuals));
    egui::InnerResponse::new(inner.map(|inner| inner.inner), response)
}

/// Counts the sections already painted in a menu to separate the next one.
#[derive(Debug, Default)]
pub struct MenuSections {
    painted: usize,
    separators: usize,
}

impl MenuSections {
    pub fn new() -> Self {
        Self::default()
    }

    /// Paints a section if it is `present` for the target, preceded by a thin
    /// line when a section has already been painted. `paint` is not called for
    /// an absent section.
    pub fn section(&mut self, ui: &mut egui::Ui, present: bool, paint: impl FnOnce(&mut egui::Ui)) {
        if !present {
            return;
        }
        if self.painted > 0 {
            section_separator(ui);
            self.separators += 1;
        }
        paint(ui);
        self.painted += 1;
    }
}

/// The thin line between two sections: the only separator of a menu.
fn section_separator(ui: &mut egui::Ui) {
    ui.add(egui::Separator::default().spacing(MENU_RULE_HEIGHT));
}

/// An option of an exclusive choice in a menu (S-C3, `docs/menus.md`): a
/// check mark in the margin in front of the current option, nothing in front
/// of the others — never a radio nor the background of a selected button. The
/// margin is reserved for all options, which stay aligned. On hover, the
/// background of a menu entry. Accessibility describes it as a radio button,
/// checked or not.
pub fn menu_choice(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let spacing = ui.spacing();
    let (padding, mark, gap) = (
        spacing.button_padding,
        spacing.icon_width,
        spacing.icon_spacing,
    );
    let galley = text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let size = egui::vec2(
        padding.x * 2.0 + mark + gap + galley.size().x,
        (galley.size().y.max(mark) + padding.y * 2.0).max(spacing.interact_size.y),
    );
    // The layout justifies the entry to the menu's width, like a button: never
    // `ui.available_width()`, which in a popup is the window's (#426).
    let (id, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            ui.is_enabled(),
            selected,
            galley.text(),
        )
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.has_focus() {
            ui.painter().add(highlight(&response, visuals));
        }
        let box_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + padding.x + mark / 2.0, rect.center().y),
            egui::Vec2::splat(mark),
        )
        .shrink(mark / 5.0);
        if selected {
            ui.painter().add(egui::Shape::line(
                vec![
                    egui::pos2(box_rect.left(), box_rect.center().y),
                    egui::pos2(box_rect.center().x - 1.0, box_rect.bottom()),
                    egui::pos2(box_rect.right(), box_rect.top()),
                ],
                visuals.fg_stroke,
            ));
        }
        let text_pos = egui::pos2(
            rect.left() + padding.x + mark + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(text_pos, galley, visuals.text_color());
    }
    response
}

/// The menu of a [`caret_button`] (or of any button that only opens a menu):
/// the button opens and closes it, a click outside or Escape closes it, and its
/// rows are those of every menu (#764): full width, touching. An entry that
/// acts calls `ui.close()`. It takes the place of [`menu_button`] where the
/// button is not egui's own.
pub fn drop_down<R>(
    button: &egui::Response,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let shown = egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .style(style_of_a_menu)
        .show(contents)?;
    keep_above(&button.ctx, button.layer_id, shown.response.layer_id);
    Some(shown.inner)
}

/// Toggle on hover (#343), of the menu bar titles and of the drop-down buttons
/// of a footer (#770): one is open and the pointer passes over another, which
/// which opens while the open one closes,
/// without a click. egui only does this for submenus. Bar at rest: nothing
/// (no opening on a mere hover). The open title is recognized by the
/// identifier of its popup, never by `Popup::is_any_open` (an open context
/// menu must not toggle anything). When the pointer is heading toward the
/// open popup (diagonal toward an entry), we do not toggle and we repaint to
/// detect the end of the gesture, like egui does for its submenus.
pub fn toggle_on_hover(ctx: &egui::Context, titles: &[egui::Response]) {
    let popup_of = |title: &egui::Response| egui::Popup::default_response_id(title);
    let Some(open_title) = titles
        .iter()
        .find(|title| egui::Popup::is_id_open(ctx, popup_of(title)))
    else {
        return;
    };
    let Some(pos) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let Some(target_title) = titles
        .iter()
        .find(|title| title.id != open_title.id && title.enabled() && title.rect.contains(pos))
    else {
        return;
    };
    let toward_popup = ctx
        .memory(|mem| mem.area_rect(popup_of(open_title)))
        .is_some_and(|rect| {
            ctx.input(|input| {
                let pointer = &input.pointer;
                // `Rect::intersects_ray` ignores the other axis when the
                // direction is exactly horizontal or vertical: we
                // rule out these cases here (the ray misses the rectangle).
                let direction = pointer.direction();
                let misses = (direction.y == 0.0 && !(rect.min.y..=rect.max.y).contains(&pos.y))
                    || (direction.x == 0.0 && !(rect.min.x..=rect.max.x).contains(&pos.x));
                !misses && pointer.is_moving_towards_rect(&rect)
            })
        });
    if toward_popup {
        ctx.request_repaint();
        return;
    }
    egui::Popup::open_id(ctx, popup_of(target_title));
    ctx.request_repaint();
}

/// A standard button whose label ends with a small caret icon: it opens a menu
/// ([`drop_down`]). The caret is an icon at the right of the label, which leaves
/// room for it: down in the body of a window, up in a footer. While its menu is
/// open the caret turns over and the button keeps the look of an open
/// `ComboBox`: the pointer is in the menu, so hover no longer marks it.
pub fn caret_button(ui: &mut egui::Ui, text: String, caret: crate::icons::Icon) -> egui::Response {
    // The popup id is `Popup::default_response_id` of the button added below.
    let open = egui::Popup::is_id_open(ui.ctx(), ui.next_auto_id().with("popup"));
    let at_rest = ui.visuals().widgets.inactive;
    if open {
        ui.visuals_mut().widgets.inactive = ui.visuals().widgets.open;
    }
    let response = ui.add(egui::Button::new(format!("{text}\u{2003}\u{2002}")));
    ui.visuals_mut().widgets.inactive = at_rest;
    let size = crate::icons::ICON_SIZE;
    let rect = egui::Rect::from_center_size(
        egui::pos2(response.rect.right() - size, response.rect.center().y),
        egui::vec2(size, size),
    );
    let caret = match caret {
        crate::icons::Icon::CaretDown if open => crate::icons::Icon::CaretUp,
        crate::icons::Icon::CaretUp if open => crate::icons::Icon::CaretDown,
        closed => closed,
    };
    crate::icons::icon_image(caret, crate::icons::IconRole::Neutral).paint_at(ui, rect);
    crate::cursors::clickable(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_ui_testkit::{click, context, frame_of, image, texts};

    /// S-C3: a check mark (a three-point line) in front of the current option
    /// only, no radio circle or selection background, and the option labels
    /// aligned. Witness: with no current option, no check mark.
    #[test]
    fn a_menu_choice_checks_only_the_current_option() {
        let context = context();
        let checks = |current: Option<usize>| {
            let shapes = image(&context, Vec::new(), |ui| {
                for (index, text) in ["One", "Two"].into_iter().enumerate() {
                    menu_choice(ui, current == Some(index), text);
                }
            });
            let lines = shapes
                .iter()
                .filter(|shape| {
                    matches!(&shape.shape, egui::Shape::Path(path) if path.points.len() == 3)
                })
                .count();
            let circles = shapes
                .iter()
                .filter(|shape| matches!(shape.shape, egui::Shape::Circle(_)))
                .count();
            (lines, circles, texts(&shapes))
        };
        let (lines, circles, painted) = checks(Some(1));
        assert_eq!(lines, 1, "one check mark, in front of the current option");
        assert_eq!(circles, 0, "no radio");
        let one = painted.iter().find(|t| t.text == "One").unwrap().center;
        let two = painted.iter().find(|t| t.text == "Two").unwrap().center;
        assert!(two.y > one.y);
        assert_eq!(
            checks(None).0,
            0,
            "witness: with no current option, no check mark"
        );
    }

    /// Two right-clickable areas side by side and a menu made of every kind of
    /// row, whose clicks are recorded.
    #[derive(Default)]
    struct Bench {
        /// The entries painted last frame, `(name, rect)`.
        rows: Vec<(&'static str, egui::Rect)>,
        sub_rows: Vec<(&'static str, egui::Rect)>,
        /// The names of the entries that acted.
        acted: Vec<&'static str>,
        checked: bool,
        /// What the last right-click pointed at: the menu's content.
        target: &'static str,
        /// The long content has one very wide entry.
        long: bool,
        /// Paint the second area before the first.
        reversed: bool,
    }

    const LEFT: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(700.0, 900.0));
    const RIGHT: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(700.0, 0.0), egui::pos2(1400.0, 900.0));

    impl Bench {
        fn paint(&mut self, ui: &mut egui::Ui) {
            self.rows.clear();
            self.sub_rows.clear();
            let order = if self.reversed {
                [("right", RIGHT), ("left", LEFT)]
            } else {
                [("left", LEFT), ("right", RIGHT)]
            };
            for (name, rect) in order {
                let response = ui.interact(rect, egui::Id::new(name), egui::Sense::click());
                if response.secondary_clicked() {
                    self.target = name;
                    self.long = response
                        .interact_pointer_pos()
                        .is_some_and(|pos| pos.y < 200.0);
                }
                context_menu(&response, |ui| self.menu(ui));
            }
        }

        fn menu(&mut self, ui: &mut egui::Ui) {
            let mut sections = MenuSections::new();
            sections.section(ui, true, |ui| {
                let header = ui.weak(self.target).rect;
                self.rows.push(("header", header));
                if self.long {
                    let wide = ui.add(MenuEntry::new(
                        "A very, very, very, very long entry of the menu",
                    ));
                    self.rows.push(("wide", wide.rect));
                }
                let first = ui.add(MenuEntry::new("First"));
                if first.clicked() {
                    self.acted.push("first");
                    ui.close();
                }
                self.rows.push(("first", first.rect));
                let checkbox = ui.checkbox(&mut self.checked, "Check");
                self.rows.push(("checkbox", checkbox.rect));
                let choice = menu_choice(ui, true, "Choice");
                if choice.clicked() {
                    self.acted.push("choice");
                }
                self.rows.push(("choice", choice.rect));
            });
            sections.section(ui, true, |ui| {
                let greyed = ui.add_enabled(false, MenuEntry::new("Greyed"));
                self.rows.push(("greyed", greyed.rect));
                let sub = menu_button(ui, "Submenu", |ui| {
                    let mut sections = MenuSections::new();
                    sections.section(ui, true, |ui| {
                        let header = ui.weak("Sub header").rect;
                        self.sub_rows.push(("header", header));
                        let one = ui.add(MenuEntry::new("Sub one"));
                        if one.clicked() {
                            self.acted.push("sub one");
                            ui.close();
                        }
                        self.sub_rows.push(("one", one.rect));
                    });
                    sections.section(ui, true, |ui| {
                        let greyed = ui.add_enabled(false, MenuEntry::new("Sub greyed"));
                        self.sub_rows.push(("greyed", greyed.rect));
                        let two = ui.add(MenuEntry::new("Sub two"));
                        self.sub_rows.push(("two", two.rect));
                    });
                });
                self.rows.push(("submenu", sub.response.rect));
            });
            sections.section(ui, true, |ui| {
                let last = ui.add(MenuEntry::new("Last"));
                if last.clicked() {
                    self.acted.push("last");
                    ui.close();
                }
                self.rows.push(("last", last.rect));
            });
        }

        fn row(&self, name: &str) -> egui::Rect {
            self.rows
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("the menu does not paint {name}"))
                .1
        }

        fn sub_row(&self, name: &str) -> egui::Rect {
            self.sub_rows
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("the submenu does not paint {name}"))
                .1
        }

        fn frame(&mut self, context: &egui::Context, events: Vec<egui::Event>) {
            image(context, events, |ui| self.paint(ui));
        }

        fn settle(&mut self, context: &egui::Context) {
            for _ in 0..4 {
                self.frame(context, Vec::new());
            }
        }

        fn click_at(
            &mut self,
            context: &egui::Context,
            pos: egui::Pos2,
            button: egui::PointerButton,
        ) {
            click(context, pos, button, |ui| self.paint(ui));
            self.settle(context);
        }

        fn open_at(context: &egui::Context, pos: egui::Pos2) -> Self {
            let mut bench = Self::default();
            bench.settle(context);
            bench.click_at(context, pos, egui::PointerButton::Secondary);
            assert!(!bench.rows.is_empty(), "the menu opens");
            bench
        }

        /// Hovers the submenu entry until its submenu is painted.
        fn open_submenu(&mut self, context: &egui::Context) {
            let pos = self.row("submenu").center();
            self.frame(context, vec![egui::Event::PointerMoved(pos)]);
            self.settle(context);
            assert!(!self.sub_rows.is_empty(), "the submenu opens");
        }
    }

    /// The rect of the menu of the area `name`, frame included.
    fn menu_rect(context: &egui::Context, name: &str) -> egui::Rect {
        let id = egui::Id::new(name).with("popup");
        assert!(egui::Popup::is_id_open(context, id), "{name}: no menu");
        context
            .memory(|memory| memory.area_rect(id))
            .expect("the menu has an area")
    }

    /// The points of a menu that no entry covers: the rule between `above` and
    /// `below` rows, the margin, the header and the greyed entry.
    fn dead_points(
        rows: impl Fn(&str) -> egui::Rect,
        above: &str,
        below: &str,
        first: &str,
    ) -> [(&'static str, egui::Pos2); 4] {
        let rule = egui::pos2(
            rows(above).center().x,
            (rows(above).bottom() + rows(below).top()) / 2.0,
        );
        let margin = egui::pos2(rows(first).left() - 2.0, rows(first).center().y);
        [
            ("rule", rule),
            ("margin", margin),
            ("header", rows("header").center()),
            ("greyed", rows("greyed").center()),
        ]
    }

    /// #764: from the first entry to the last one, every height belongs to an
    /// entry, but for the strip of each rule; the rows have the same height.
    /// Witnesses: `item_spacing.y` back to 3 in `style_of_a_menu`; `menu_choice`
    /// without its minimum height.
    #[test]
    fn entries_of_a_menu_leave_no_gap_but_the_rules() {
        let context = context();
        let bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        let mut rows: Vec<egui::Rect> = bench.rows.iter().map(|(_, rect)| *rect).collect();
        rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
        let gaps: Vec<f32> = rows
            .windows(2)
            .map(|pair| pair[1].top() - pair[0].bottom())
            .filter(|gap| *gap > 0.01)
            .collect();
        assert_eq!(gaps.len(), 2, "one strip per rule: {:?}", bench.rows);
        assert!(gaps.iter().all(|gap| *gap <= MENU_RULE_HEIGHT), "{gaps:?}");
        for name in ["first", "checkbox", "choice", "greyed", "submenu", "last"] {
            assert_eq!(bench.row(name).height(), MENU_ROW_HEIGHT, "{name}");
        }
    }

    /// #764: the highlight is a rectangle of its own, 18 px tall, centred in a
    /// click zone of 22 px and as wide as it; a submenu entry keeps it while the
    /// pointer is in the submenu. Witness: `highlight` without its inset.
    #[test]
    fn the_highlight_is_smaller_than_the_click_zone() {
        let context = context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        let highlights = |bench: &mut Bench, pos: egui::Pos2| -> Vec<egui::Rect> {
            bench.frame(&context, vec![egui::Event::PointerMoved(pos)]);
            bench.settle(&context);
            let widgets = context.global_style().visuals.widgets.clone();
            image(&context, Vec::new(), |ui| bench.paint(ui))
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Rect(rect)
                        if [widgets.hovered.weak_bg_fill, widgets.open.weak_bg_fill]
                            .contains(&rect.fill)
                            && rect.rect.height() <= MENU_ROW_HEIGHT =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect()
        };
        let expected = |row: egui::Rect| row.shrink2(egui::vec2(0.0, 2.0));
        for name in ["first", "choice", "last", "submenu"] {
            // The very edge of the click zone highlights the entry too.
            let row = bench.row(name);
            let edge = egui::pos2(row.center().x, row.top() + 0.5);
            assert_eq!(highlights(&mut bench, edge), [expected(row)], "{name}");
        }
        let (entry, inside) = (bench.row("submenu"), bench.sub_row("one"));
        let mut both = highlights(&mut bench, inside.center());
        both.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(both, [expected(entry), expected(inside)]);
    }

    /// #764: a click that hits no entry does nothing, whichever the button, and
    /// so does a right-click on the menu itself. Witness: `CloseOnClick` in
    /// `context_menu`.
    #[test]
    fn a_click_beside_the_entries_leaves_the_menu_open() {
        let context = context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        let points = dead_points(|name| bench.row(name), "choice", "greyed", "first");
        let right = [
            ("entry", bench.row("first").center()),
            ("margin", points[1].1),
        ];
        let clicks = points
            .into_iter()
            .map(|point| (point, egui::PointerButton::Primary))
            .chain(right.map(|point| (point, egui::PointerButton::Secondary)));
        for ((what, pos), button) in clicks {
            bench.click_at(&context, pos, button);
            assert!(!bench.rows.is_empty(), "{what} {button:?}: the menu closed");
            assert!(
                bench.acted.is_empty(),
                "{what} {button:?}: {:?}",
                bench.acted
            );
        }
        bench.click_at(
            &context,
            bench.row("checkbox").center(),
            egui::PointerButton::Primary,
        );
        assert!(bench.checked, "the checkbox toggles");
        assert!(!bench.rows.is_empty(), "a checkbox keeps the menu open");
        bench.click_at(
            &context,
            bench.row("first").center(),
            egui::PointerButton::Primary,
        );
        assert_eq!(bench.acted, ["first"]);
        assert!(bench.rows.is_empty(), "an action closes the menu");
    }

    /// #764: the same in a submenu, which inherits the configuration. Witness:
    /// `.config(MenuConfig::new())` on the `SubMenuButton` of `menu_button`.
    #[test]
    fn a_click_beside_the_entries_of_a_submenu_leaves_both_menus_open() {
        let context = context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        bench.open_submenu(&context);
        let points = dead_points(|name| bench.sub_row(name), "one", "greyed", "one");
        for (what, pos) in points {
            bench.click_at(&context, pos, egui::PointerButton::Primary);
            assert!(!bench.rows.is_empty(), "{what}: the menu closed");
            assert!(!bench.sub_rows.is_empty(), "{what}: the submenu closed");
            assert!(bench.acted.is_empty(), "{what}: {:?}", bench.acted);
        }
        // A right-click in the submenu, on an entry and on its margin.
        for (what, pos) in [("entry", bench.sub_row("one").center()), points[1]] {
            bench.click_at(&context, pos, egui::PointerButton::Secondary);
            assert!(!bench.rows.is_empty(), "right {what}: the menu closed");
            assert!(
                !bench.sub_rows.is_empty(),
                "right {what}: the submenu closed"
            );
            assert!(bench.acted.is_empty(), "right {what}: {:?}", bench.acted);
        }
        bench.click_at(
            &context,
            bench.sub_row("one").center(),
            egui::PointerButton::Primary,
        );
        assert_eq!(bench.acted, ["sub one"]);
        assert!(
            bench.rows.is_empty() && bench.sub_rows.is_empty(),
            "all closed"
        );
    }

    /// Witness: `IgnoreClicks` always in `context_menu`.
    #[test]
    fn a_click_elsewhere_or_escape_closes_the_menu() {
        let context = context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        bench.click_at(
            &context,
            egui::pos2(1000.0, 700.0),
            egui::PointerButton::Primary,
        );
        assert!(bench.rows.is_empty(), "a click elsewhere closes");
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        bench.frame(
            &context,
            vec![stokesforge_ui_testkit::key(egui::Key::Escape)],
        );
        bench.settle(&context);
        assert!(bench.rows.is_empty(), "Escape closes");
    }

    /// #764: a second right-click beside the menu moves it there in one click,
    /// with the content of the new point, whether or not a submenu was open and
    /// whether the other target is painted before or after. Witnesses: drop the
    /// special frame of `context_menu`; show the contents directly instead of
    /// through `sized_again` (the open submenu then has its say on the click).
    #[test]
    fn a_second_right_click_moves_the_menu_at_once() {
        let second = egui::PointerButton::Secondary;
        for reversed in [false, true] {
            for (submenu, pos, name) in [
                (false, egui::pos2(450.0, 500.0), "left"),
                (true, egui::pos2(450.0, 500.0), "left"),
                (false, egui::pos2(900.0, 500.0), "right"),
                (true, egui::pos2(900.0, 500.0), "right"),
            ] {
                let case = format!("to {name}, submenu {submenu}, reversed {reversed}");
                let context = context();
                let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
                bench.reversed = reversed;
                bench.settle(&context);
                if submenu {
                    bench.open_submenu(&context);
                }
                bench.click_at(&context, pos, second);
                assert_eq!(bench.target, name, "{case}");
                assert!(!bench.rows.is_empty(), "{case}: the menu closed");
                let rect = menu_rect(&context, name);
                assert!(rect.left_top().distance(pos) < 2.0, "{case}: {rect:?}");
                assert!(bench.sub_rows.is_empty(), "{case}: the submenu stayed");
                bench.click_at(
                    &context,
                    bench.row("first").center(),
                    egui::PointerButton::Primary,
                );
                assert_eq!(bench.acted, ["first"], "{case}");
            }
        }
    }

    /// #764: a moved menu takes the size of its new content, and stays on
    /// screen. Witness: show the contents directly instead of through
    /// `sized_again`.
    #[test]
    fn a_moved_menu_takes_the_size_of_its_new_content() {
        let second = egui::PointerButton::Secondary;
        let context = context();
        let short = {
            let _ = Bench::open_at(&context, egui::pos2(100.0, 300.0));
            menu_rect(&context, "left").size()
        };
        // Short, then long (the upper part of an area), then short again.
        let context = self::context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        bench.click_at(&context, egui::pos2(450.0, 100.0), second);
        let long = menu_rect(&context, "left").size();
        assert!(long.x > short.x + 50.0, "grows: {long:?} {short:?}");
        assert!(long.y > short.y, "grows: {long:?} {short:?}");
        assert_eq!(bench.row("wide").height(), MENU_ROW_HEIGHT, "not wrapped");
        bench.click_at(&context, egui::pos2(100.0, 500.0), second);
        let moved = menu_rect(&context, "left").size();
        assert!(
            (moved - short).length() < 1.0,
            "shrinks: {moved:?} {short:?}"
        );
        bench.click_at(&context, egui::pos2(1395.0, 895.0), second);
        let corner = menu_rect(&context, "right");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
        assert!(screen.contains_rect(corner), "{corner:?}");
        assert!(!bench.rows.is_empty());
    }

    /// #764: the frame shown right after the second right-click already paints
    /// the new content, at its final size: the pass that measures the moved menu
    /// is never displayed. Witness: `request_repaint` instead of
    /// `request_discard` in `context_menu`.
    #[test]
    fn a_moved_menu_is_never_shown_empty() {
        let context = context();
        let mut bench = Bench::open_at(&context, egui::pos2(100.0, 300.0));
        let pos = egui::pos2(450.0, 100.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        bench.frame(&context, vec![egui::Event::PointerMoved(pos)]);
        bench.frame(&context, vec![button(true)]);
        let shown = texts(&image(&context, vec![button(false)], |ui| bench.paint(ui)));
        assert!(
            shown.iter().any(|t| t.text.starts_with("A very")),
            "the new content is visible"
        );
        let first_shown = menu_rect(&context, "left");
        bench.settle(&context);
        assert_eq!(first_shown, menu_rect(&context, "left"));
    }

    /// A caret button and its drop-down, at the top of the screen.
    #[derive(Default)]
    struct DropDown {
        button: Option<egui::Response>,
        rows: Vec<egui::Rect>,
        acted: usize,
    }

    impl DropDown {
        fn paint(&mut self, ui: &mut egui::Ui) {
            self.rows.clear();
            let button = caret_button(ui, "Menu".to_owned(), crate::icons::Icon::CaretDown);
            drop_down(&button, |ui| {
                let mut sections = MenuSections::new();
                sections.section(ui, true, |ui| {
                    self.rows
                        .push(menu_choice(ui, true, "A long option of the menu").rect);
                    self.rows.push(menu_choice(ui, false, "B").rect);
                });
                sections.section(ui, true, |ui| {
                    let entry = ui.add(MenuEntry::new("Act"));
                    self.rows.push(entry.rect);
                    if entry.clicked() {
                        self.acted += 1;
                        ui.close();
                    }
                });
            });
            self.button = Some(button);
        }

        fn click_at(&mut self, context: &egui::Context, pos: egui::Pos2) {
            click(context, pos, egui::PointerButton::Primary, |ui| {
                self.paint(ui)
            });
            for _ in 0..3 {
                image(context, Vec::new(), |ui| self.paint(ui));
            }
        }

        /// The fill of the button's frame and the picture of its caret,
        /// pointer at `pointer`.
        fn button_look(
            &mut self,
            context: &egui::Context,
            pointer: egui::Pos2,
        ) -> (egui::Color32, egui::TextureId) {
            image(context, vec![egui::Event::PointerMoved(pointer)], |ui| {
                self.paint(ui)
            });
            let shapes = image(context, Vec::new(), |ui| self.paint(ui));
            let rect = self.button.as_ref().unwrap().rect;
            let rects = || {
                shapes.iter().filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(r) => Some(r),
                    _ => None,
                })
            };
            let fill = rects()
                .find(|r| r.rect == rect)
                .expect("the button has a frame")
                .fill;
            let caret = rects()
                .filter(|r| rect.contains_rect(r.rect))
                .find_map(|r| r.brush.as_ref().map(|brush| brush.fill_texture_id))
                .expect("the button has a caret");
            (fill, caret)
        }
    }

    /// #770: the button opens and closes its drop-down, the rows are those of a
    /// menu (full width, touching), a click in a dead zone keeps it open and an
    /// action closes it, and the button and its caret show which of the two it
    /// is. Witnesses: `CloseOnClick` or `menu_style` in `drop_down`; without
    /// the open visuals, or without the turned caret, in `caret_button`.
    #[test]
    fn a_drop_down_is_a_menu_toggled_by_its_button() {
        let context = context();
        let mut menu = DropDown::default();
        for _ in 0..3 {
            image(&context, Vec::new(), |ui| menu.paint(ui));
        }
        let button = menu.button.as_ref().unwrap().rect.center();
        let away = egui::pos2(1000.0, 700.0);
        let closed = menu.button_look(&context, away);
        menu.click_at(&context, button);
        assert_eq!(menu.rows.len(), 3, "the button opens it");
        let open = menu.button_look(&context, away);
        assert_ne!(open.0, closed.0, "the button shows that it is open");
        assert_ne!(open.1, closed.1, "its caret turns over");
        for row in &menu.rows {
            assert_eq!(row.height(), MENU_ROW_HEIGHT);
            assert_eq!(row.width(), menu.rows[0].width(), "full width");
        }
        let rule = menu.rows[2].top() - menu.rows[1].bottom();
        assert_eq!(menu.rows[1].top(), menu.rows[0].bottom(), "touching");
        assert!(rule <= MENU_RULE_HEIGHT, "{rule}");
        let dead = egui::pos2(menu.rows[0].center().x, menu.rows[2].top() - rule / 2.0);
        menu.click_at(&context, dead);
        assert_eq!(menu.rows.len(), 3, "the rule keeps it open");
        menu.click_at(&context, button);
        assert!(menu.rows.is_empty(), "the button closes it");
        assert_eq!(menu.button_look(&context, away), closed);
        menu.click_at(&context, button);
        menu.click_at(&context, menu.rows[2].center());
        assert_eq!(menu.acted, 1);
        assert!(menu.rows.is_empty(), "an action closes it");
    }

    fn separators(present: &[bool]) -> (usize, usize) {
        let context = context();
        let mut sections = MenuSections::new();
        frame_of(&context, egui::vec2(300.0, 300.0), Vec::new(), |ui| {
            sections = MenuSections::new();
            for &is_present in present {
                sections.section(ui, is_present, |ui| {
                    ui.label("x");
                });
            }
        });
        (sections.painted, sections.separators)
    }

    #[test]
    fn a_line_only_between_two_present_sections() {
        assert_eq!(separators(&[true, true, true]), (3, 2));
        assert_eq!(separators(&[true]), (1, 0));
        assert_eq!(separators(&[]), (0, 0));
    }

    #[test]
    fn an_absent_section_leaves_no_line_at_the_start_the_end_or_doubled() {
        assert_eq!(separators(&[false, true, false]), (1, 0));
        assert_eq!(separators(&[true, false, false, true]), (2, 1));
        assert_eq!(separators(&[false, false]), (0, 0));
    }

    #[test]
    fn an_absent_section_does_not_call_its_content() {
        let context = context();
        let mut calls = 0;
        frame_of(&context, egui::vec2(300.0, 300.0), Vec::new(), |ui| {
            calls = 0;
            let mut sections = MenuSections::new();
            sections.section(ui, false, |_| calls += 1);
            sections.section(ui, true, |_| calls += 1);
        });
        assert_eq!(calls, 1);
    }
}
