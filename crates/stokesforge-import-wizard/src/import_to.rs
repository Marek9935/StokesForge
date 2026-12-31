//! The "To:" and "Folder:" controls shared by the Import window and the Import
//! from Origin window (#537, R1): one painter, two windows.
//!
//! Both windows put two secondary buttons on the left of their footer (S-F6),
//! each a drop-down list: **To:** (where the workbooks go, then how the sheets share
//! worksheets) and **Folder:** (the project folders as an indented list, then
//! "New Folder…" with its name field). The lists are painted here from neutral
//! data and answer with a pick; each window applies the pick to its own state
//! (the classic window writes its import state, Origin pushes an action).

use stokesforge_app_state::state::{ImportFolder, ImportFolderChoice};
use stokesforge_app_state::tr;
use stokesforge_import::FilesLayout;
use stokesforge_ui_memory::{Key, Slot};

use stokesforge_widgets::menu_sections::MenuSections;
use stokesforge_widgets::theme;

/// One choice of "Where": a destination of the new workbooks.
pub(super) struct WhereOption<W> {
    /// What the window stores when it is picked.
    pub(crate) value: W,
    /// Its text.
    pub(crate) label: String,
    /// It is the current one.
    pub(crate) selected: bool,
    /// Greyed out, with this reason (the tooltip of a greyed entry).
    pub(crate) unavailable: Option<String>,
}

/// The sheet layouts of a window: a heading and the three classic choices.
pub(super) struct LayoutOptions {
    /// The heading of the section ("Multiple files", "Origin sheets").
    pub(crate) heading: String,
    /// Per file/sheet, side by side, shared X: in this order.
    pub(crate) labels: [String; 3],
    /// The current layout.
    pub(crate) current: FilesLayout,
}

/// What the "To:" menu answers.
pub(super) enum ToPick<W> {
    /// A destination.
    Where(W),
    /// A sheet layout.
    Layout(FilesLayout),
}

/// The "To:" list: the destinations, then `between` (a section of the classic
/// window, absent when `None`), then the layouts (absent when `None`).
pub(super) fn to_menu<W: Copy>(
    ui: &mut egui::Ui,
    wheres: &[WhereOption<W>],
    between: Option<&mut dyn FnMut(&mut egui::Ui)>,
    layouts: Option<&LayoutOptions>,
) -> Option<ToPick<W>> {
    let mut pick = None;
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        for option in wheres {
            match &option.unavailable {
                None => {
                    let entry = egui::Button::selectable(option.selected, option.label.as_str());
                    if ui.add(entry).clicked() {
                        pick = Some(ToPick::Where(option.value));
                        ui.close();
                    }
                }
                Some(reason) => {
                    let entry = egui::Button::selectable(false, option.label.as_str());
                    ui.add_enabled(false, entry).on_disabled_hover_text(reason);
                }
            }
        }
    });
    sections.section(ui, between.is_some(), |ui| {
        if let Some(between) = between {
            between(ui);
        }
    });
    sections.section(ui, layouts.is_some(), |ui| {
        let Some(layouts) = layouts else { return };
        ui.label(theme::dimmed_text(layouts.heading.as_str()));
        for (layout, text) in [
            FilesLayout::SheetPerFile,
            FilesLayout::SideBySide,
            FilesLayout::SharedX,
        ]
        .into_iter()
        .zip(&layouts.labels)
        {
            let current = layouts.current == layout;
            if ui
                .add(egui::Button::selectable(current, text.as_str()))
                .clicked()
            {
                pick = Some(ToPick::Layout(layout));
                ui.close();
            }
        }
    });
    pick
}

/// The text of the "Folder:" button: the path of the chosen folder, "Project"
/// for the root, the path of the parent then the typed name for a new folder.
pub(super) fn folder_label(choices: &[ImportFolderChoice], folder: &ImportFolder) -> String {
    let path_of = |id| {
        choices
            .iter()
            .find(|choice| choice.id == id)
            .map_or_else(|| tr!("import-folder-root"), |choice| choice.label.clone())
    };
    match folder {
        ImportFolder::Existing(id) => path_of(*id),
        ImportFolder::New { parent, name } => match name.trim() {
            "" => tr!("import-folder-new"),
            name => format!("{} / {name}", path_of(*parent)),
        },
    }
}

/// Memory key of the "focus already asked for the New folder name" flag (#716).
struct NameFocusAskedKey;
impl Key for NameFocusAskedKey {
    type Value = bool;
}

fn name_focus_id() -> egui::Id {
    egui::Id::new("stokesforge_import_folder_name_focused")
}

/// The "Folder:" list: the folders as an indented list (root first), then
/// "New Folder…", which brings a name field into the list.
pub(super) fn folder_menu(
    ui: &mut egui::Ui,
    choices: &[ImportFolderChoice],
    current: &ImportFolder,
) -> Option<ImportFolder> {
    let mut pick = None;
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        // No end margin: in a menu it is a strip without an entry (#764).
        theme::page_scroll_area()
            .content_margin(egui::Margin::ZERO)
            .max_height(260.0)
            .auto_shrink([true, true])
            .id_salt("stokesforge_import_folder_list")
            .show(ui, |ui| {
                for choice in choices {
                    let selected =
                        matches!(current, ImportFolder::Existing(id) if *id == choice.id);
                    let name = if choice.depth == 0 {
                        choice.label.as_str()
                    } else {
                        choice.label.rsplit(" / ").next().unwrap_or(&choice.label)
                    };
                    // The indent is inside the row, which keeps the menu's full
                    // width (a row in a `horizontal` would not).
                    let clicked = ui
                        .scope(|ui| {
                            ui.spacing_mut().button_padding.x +=
                                theme::SPACE_SECTION * 2.0 * choice.depth as f32;
                            ui.add(egui::Button::selectable(selected, name)).clicked()
                        })
                        .inner;
                    if clicked {
                        pick = Some(ImportFolder::Existing(choice.id));
                        ui.close();
                    }
                }
            });
    });
    sections.section(ui, true, |ui| {
        let (new_selected, parent) = match current {
            ImportFolder::New { parent, .. } => (true, *parent),
            ImportFolder::Existing(id) => (false, *id),
        };
        let entry = egui::Button::selectable(new_selected, tr!("import-folder-new"));
        if ui.add(entry).clicked() && !new_selected {
            pick = Some(ImportFolder::New {
                parent,
                name: String::new(),
            });
        }
        if let ImportFolder::New { parent, name } = current {
            let mut typed = name.clone();
            let response = stokesforge_widgets::text_in_view::add(
                ui,
                egui::TextEdit::singleline(&mut typed)
                    .hint_text(tr!("import-folder-name-hint"))
                    .desired_width(180.0),
            );
            if !Slot::<NameFocusAskedKey>::get(ui.ctx(), name_focus_id()).unwrap_or(false) {
                response.request_focus();
                Slot::<NameFocusAskedKey>::set(ui.ctx(), name_focus_id(), true);
            }
            if response.changed() {
                pick = Some(ImportFolder::New {
                    parent: *parent,
                    name: typed,
                });
            }
        } else {
            Slot::<NameFocusAskedKey>::set(ui.ctx(), name_focus_id(), false);
        }
    });
    pick
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::Project;
    use stokesforge_ui_testkit::{context, image, texts, Text};

    /// Focus is asked once when the New folder name appears, not again on the
    /// next passes; leaving New and coming back asks again. Witness: with the
    /// `false` write of the else branch removed, coming back asks nothing.
    #[test]
    fn the_new_folder_name_asks_for_focus_once_per_appearance() {
        let root = Project::new("T").unwrap().tree().root();
        let new = ImportFolder::New {
            parent: root,
            name: String::new(),
        };
        let existing = ImportFolder::Existing(root);
        let ctx = context();
        let pass = |current: &ImportFolder| {
            image(&ctx, Vec::new(), |ui| {
                folder_menu(ui, &[], current);
            });
        };
        let focused = || ctx.memory(|memory| memory.focused());

        pass(&new);
        pass(&new);
        assert!(focused().is_some(), "the field took the focus");
        // The user clicks elsewhere: the next pass must not ask again.
        ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        pass(&new);
        pass(&new);
        assert!(focused().is_none(), "not asked a second time");
        // Leaving New resets the flag; coming back asks again.
        pass(&existing);
        pass(&new);
        pass(&new);
        assert!(focused().is_some(), "asked again after coming back");
    }

    /// #770: a folder row takes the list's width at any depth: it answers left
    /// of its indented name. Witness: the rows back in a `ui.horizontal` after
    /// an `add_space`.
    #[test]
    fn a_folder_row_takes_the_width_of_the_menu() {
        let root = Project::new("T").unwrap().tree().root();
        let choice = |depth, label: &str| ImportFolderChoice {
            id: root,
            depth,
            label: label.to_owned(),
        };
        let choices = [
            choice(0, "A folder with a rather long name"),
            choice(2, "B"),
        ];
        let current = ImportFolder::Existing(root);
        let ctx = context();
        let mut picked = 0;
        let mut pass = |events: Vec<egui::Event>| {
            let shapes = image(&ctx, events, |ui| {
                let combo = egui::ComboBox::from_id_salt("folder").selected_text("Open");
                stokesforge_widgets::form::drop_list(ui, combo, |ui| {
                    picked += usize::from(folder_menu(ui, &choices, &current).is_some());
                });
            });
            (texts(&shapes), picked)
        };
        let at = |shown: &[Text], text: &str| {
            shown
                .iter()
                .find(|t| t.text == text)
                .map(|t| t.center)
                .unwrap_or_else(|| panic!("{text} not painted: {shown:?}"))
        };
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let shown = pass(Vec::new()).0;
        let open = at(&shown, "Open");
        pass(vec![egui::Event::PointerMoved(open)]);
        pass(vec![press(open, true)]);
        pass(vec![press(open, false)]);
        pass(Vec::new());
        pass(Vec::new());
        let shown = pass(Vec::new()).0;
        let long = at(&shown, "A folder with a rather long name");
        let deep = at(&shown, "B");
        assert!(deep.y > long.y, "{long:?} {deep:?}");
        // Inside the indent, left of the name.
        let left = egui::pos2(deep.x - 22.0, deep.y);
        pass(vec![egui::Event::PointerMoved(left)]);
        pass(vec![press(left, true)]);
        assert_eq!(pass(vec![press(left, false)]).1, 1, "the deep row answers");
    }
}
