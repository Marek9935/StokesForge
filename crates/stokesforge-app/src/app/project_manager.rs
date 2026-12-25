//! The Project Manager tree: one piece of code for the fixed panel and the
//! detached OS window, on an already built tree
//! ([`stokesforge_app_state::state::ProjectTreeNode`]). What the clicks ask for
//! (open, close, select) accumulates in
//! [`PmInteraction`], applied by `StokesForgeApp` after painting.
//!
//! The title belongs to the shared `panel_header` frame, not to the tree:
//! docked or detached, no double header and the same gestures (#100).
//! A selection taken over by the active window must also move the Shift-click
//! anchor in both viewports: the selected background alone does not define the
//! next range after a click in the workspace (#154).
//! Open and Close live in an entry's context menu and apply to the whole
//! selection; the tree starts directly under the header.
//!
//! A selectable entry is a folder **or** a window ([`PmEntry`], #170 point 4).
//! **A plain click only selects** (#423), a window or a folder: it opens
//! nothing and expands nothing. A window opens or activates on the
//! double-click, Enter and the menu's Open; a folder expands or collapses on
//! the triangle, the double-click (exactly one toggle), Enter and → / ←. There
//! is no slow-click rename: Rename is F2 or the menu. Delete and Rename act on
//! a folder, a folder selection pastes **into** that folder (which then
//! expands to show what arrived). Copy and Duplicate work on a folder too
//! (#391): `AppState` copies the whole subtree, what is inside the copy reads
//! the copy, and pasting with the copied folder itself selected puts the copy
//! beside it. **Cut** (Ctrl+X, the menu) copies and marks the rows
//! (`PmInteraction::cut`, painted dimmed): pasting that same copy into this
//! project moves it (`Action::MoveObjects`, one history entry).
//!
//! **Keyboard navigation (#170, point 6; #423).** With the panel focused
//! (`PmMemory::focus`, set by a click), ↑ and ↓ move the selection from one
//! **visible** row to the other (`PmMemory::visible`, collected while painting:
//! collapsed folders are skipped, unlike `order`, which serves the Shift
//! ranges). Shift+↑ / Shift+↓ extend the selection from the anchor with the
//! range rule of the Shift-click (#327); the moving end is `PmMemory::lead`.
//! → expands a closed folder, then goes to its first child; ← collapses an
//! open folder, otherwise goes to the parent folder (nothing at the root
//! level). Enter opens the selected window(s), expands or collapses the
//! folders. The arrows touch no window and not the history. The keys are
//! consumed here, before a workbook's grid (painted after the panel), which
//! reads the arrows without consuming them; Alt+↓, which egui would confuse
//! with ↓ (it ignores extra Shift and Alt), is consumed first and left without
//! effect. The row that carries the keyboard cursor has the focus outline of
//! list rows (`list_row::paint_focus_outline`).

use std::collections::HashSet;

use eframe::egui;

use stokesforge_app_state::file_picker::PickRequest;
use stokesforge_app_state::state::{Action, ProjectTreeNode, WindowKind};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::icons::{icon_image, Icon, IconRole};

use super::tab::{tab_for_window, tab_node, Tab};
use super::window_chrome::{panel_header, PanelPlacement, PANEL_STRIP_THICKNESS};
use super::StokesForgeApp;
use stokesforge_widgets::inplace_edit;
use stokesforge_widgets::keys::shortcut_text_delete;
use stokesforge_widgets::keys::{SHORTCUT_DUPLICATE_OBJECT, SHORTCUT_RENAME_OBJECT};
use stokesforge_widgets::list_row::{
    list_row_focused, neighbour, raise_to_list_row_height, read_tree_navigation,
    restore_row_height, with_list_row_height, TreeKey, LIST_ROW_HEIGHT,
};
use stokesforge_widgets::menu_sections::MenuSections;

/// What the Project Manager tree rendering accumulates or reads, through
/// [`project_manager_contents_from_tree`]/[`project_tree_node_ui`] — one single
/// bundle rather than five parameters, for the same two contexts as the rest of
/// the module (fixed panel and detached OS window, which paint with the same
/// [`StokesForgeApp::project_manager_body`], see `detached_panel.rs`).
pub(super) struct PmInteraction<'a> {
    pub(super) actions: &'a mut Vec<Action>,
    pub(super) root: NodeId,
    /// Tab opened or focused by a double-click, Enter or Open — see
    /// [`StokesForgeApp::open_tab`].
    pub(super) open_requests: &'a mut Vec<Tab>,
    /// Current selection in the tree — Ctrl/Cmd-click toggles the membership
    /// without opening the tab.
    pub(super) selection: &'a mut HashSet<PmEntry>,
    /// Tabs currently open (floating or detached): the other rows are dimmed
    /// in the tree (#327).
    pub(super) open: &'a HashSet<Tab>,
    /// Tabs that "Close" asks to close, through the same path as the window's
    /// cross (floating or detached).
    pub(super) close_requests: &'a mut Vec<Tab>,
    /// Nodes of the last Cut, painted dimmed until the paste (#423).
    pub(super) cut: &'a HashSet<NodeId>,
    /// The folders in manual order (#425); any other folder, the root
    /// included, is shown sorted. Sort is greyed for those.
    pub(super) manual: &'a std::collections::BTreeSet<NodeId>,
}

/// The selection is shared with the viewport; the editor and the focus stay in
/// the memory of the viewport that receives the keyboard.
#[derive(Clone, Default)]
struct PmMemory {
    focus: bool,
    anchor: Option<PmEntry>,
    /// The moving end of a Shift+arrow range (#423): the keyboard cursor
    /// while `anchor` stays put. `None` after any other gesture.
    lead: Option<PmEntry>,
    rename: Vec<NodeId>,
    renamed: Vec<(NodeId, String)>,
    text: Option<String>,
    /// The tree's folders and windows in reading order, collapsed folders
    /// included (#327): the Shift range and the acting ids depend on it.
    order: Vec<PmEntry>,
    /// The folder that contains each entry (none at the top level): what ←
    /// walks up (#423).
    parents: std::collections::HashMap<PmEntry, PmEntry>,
    /// The folders painted open in the previous frame: what → and ← read.
    open_folders: HashSet<NodeId>,
    /// Folders to expand on their next painting (#326): the parent of a
    /// folder just created must show its new child.
    reveal: Vec<NodeId>,
    /// The **visible** rows of the previous frame, in reading order: what ↑
    /// and ↓ walk through (a collapsed folder hides its children, unlike
    /// `order`).
    visible: Vec<PmEntry>,
    /// Folders that Enter must expand or collapse on their next painting.
    toggle: Vec<NodeId>,
    /// Row the keyboard has just reached: to make appear in the scroll area
    /// on its next painting.
    scroll_to: Option<PmEntry>,
    /// The rectangle of each row painted this frame: where a drag's pointer is
    /// (#425).
    rects: std::collections::HashMap<NodeId, egui::Rect>,
    /// The closed folder a drag has been hovering, and since when: it opens
    /// after a second (#425, `tree_drop::OPEN_AFTER_SECS`).
    open_since: Option<(NodeId, f64)>,
}

/// Key of the panel's gesture memory, one per viewport (#723): private to this
/// module, so nothing else can reach the entry.
struct PmMemoryKey;
impl Key for PmMemoryKey {
    type Value = PmMemory;
}

/// Key of the folder a right-click Paste targets, one per viewport (#723).
struct PasteParentKey;
impl Key for PasteParentKey {
    type Value = NodeId;
}

/// Changes the gesture memory under `memory_key`, created empty when absent.
fn edit_memory<R>(
    ctx: &egui::Context,
    memory_key: egui::Id,
    f: impl FnOnce(&mut PmMemory) -> R,
) -> R {
    Slot::<PmMemoryKey>::update(ctx, memory_key, Default::default, f)
}

/// A selectable entry of the Project Manager tree (#170, point 4): a folder,
/// or a window (its tab).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PmEntry {
    Folder(NodeId),
    Window(Tab),
}

impl PmEntry {
    /// The model node the entry designates.
    pub(super) fn node(self) -> NodeId {
        match self {
            PmEntry::Folder(id) => id,
            PmEntry::Window(tab) => tab_node(tab),
        }
    }

    fn is_folder(self) -> bool {
        matches!(self, PmEntry::Folder(_))
    }
}

/// The folders and windows of `tree`, in depth-first order, a folder before
/// its children.
fn tree_order(
    tree: &[ProjectTreeNode],
    parent: Option<PmEntry>,
    out: &mut Vec<PmEntry>,
    parents: &mut std::collections::HashMap<PmEntry, PmEntry>,
) {
    for node in tree {
        let entry = match node {
            ProjectTreeNode::Folder { id, .. } => PmEntry::Folder(*id),
            ProjectTreeNode::Window { id, kind, .. } => PmEntry::Window(tab_for_window(*id, *kind)),
        };
        out.push(entry);
        if let Some(parent) = parent {
            parents.insert(entry, parent);
        }
        if let ProjectTreeNode::Folder { children, .. } = node {
            tree_order(children, Some(entry), out, parents);
        }
    }
}

/// Where the clipboard is pasted: the creation folder rule of a new window
/// (#425, `stokesforge_app_state::creation_folder`). One folder selected:
/// inside it; one window: its folder; nothing or several rows: the root.
fn paste_parent(selection: &HashSet<PmEntry>, memory: &PmMemory, root: NodeId) -> NodeId {
    let nodes: Vec<NodeId> = selection.iter().map(|entry| entry.node()).collect();
    stokesforge_app_state::creation_folder::creation_folder_by(root, &nodes, |id| {
        let entry = memory.order.iter().find(|entry| entry.node() == id)?;
        let parent = memory.parents.get(entry).map(|parent| parent.node());
        Some((entry.is_folder(), parent))
    })
}

/// The row that carries the keyboard cursor: the moving end of the last
/// Shift+arrow range, else the anchor of the last gesture, if it is selected,
/// otherwise the only selected entry.
fn cursor_of(selection: &HashSet<PmEntry>, memory: &PmMemory) -> Option<PmEntry> {
    memory
        .lead
        .filter(|entry| selection.contains(entry))
        .or(memory.anchor.filter(|entry| selection.contains(entry)))
        .or_else(|| {
            let mut entries = selection.iter();
            match (entries.next(), entries.next()) {
                (Some(entry), None) => Some(*entry),
                _ => None,
            }
        })
}

/// Notes where a row is painted this frame: what a drag reads (#425).
fn note_rect(ctx: &egui::Context, memory_key: egui::Id, id: NodeId, rect: egui::Rect) {
    edit_memory(ctx, memory_key, |memory| {
        memory.rects.insert(id, rect);
    });
}

/// Notes that a row is visible in this frame (see `PmMemory::visible`).
fn note_visible(ctx: &egui::Context, memory_key: egui::Id, entry: PmEntry) {
    edit_memory(ctx, memory_key, |memory| memory.visible.push(entry));
}

pub(super) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("stokesforge_project_manager_window")
}

/// No editor can survive a replacement of the project's identity.
pub(super) fn forget_views(ctx: &egui::Context) {
    Slot::<PmMemoryKey>::remove_all(ctx);
    Slot::<PasteParentKey>::remove_all(ctx);
}

fn memory_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("project_manager_gestures", ctx.viewport_id()))
}

/// An external activation replaces the anchor, without touching the focus nor
/// the panel's editor. Internal gestures keep their own anchor, notably when a
/// Shift range comes back to a single entry.
pub(super) fn follow_selection_anchor(ctx: &egui::Context, tab: Option<Tab>) {
    let anchor = tab.map(PmEntry::Window);
    for viewport in [egui::ViewportId::ROOT, viewport_id()] {
        let key = egui::Id::new(("project_manager_gestures", viewport));
        edit_memory(ctx, key, |memory| {
            memory.anchor = anchor;
            memory.lead = None;
        });
    }
}

/// After *Add Folder* (#326): expands `parent` and opens the name field on
/// `folder`, in the panel that is on screen (`viewport`).
pub(super) fn begin_rename_of_new_folder(
    ctx: &egui::Context,
    viewport: egui::ViewportId,
    folder: NodeId,
    parent: NodeId,
) {
    let key = egui::Id::new(("project_manager_gestures", viewport));
    edit_memory(ctx, key, |memory| {
        memory.rename = vec![folder];
        memory.renamed.clear();
        memory.text = None;
        memory.focus = true;
        memory.reveal.push(parent);
    });
    ctx.request_repaint_of(viewport);
}

/// Expands `folder` in the panel that is on screen (`viewport`): the folder
/// that has just received a new window shows it (#425).
pub(super) fn reveal_folder(ctx: &egui::Context, viewport: egui::ViewportId, folder: NodeId) {
    let key = egui::Id::new(("project_manager_gestures", viewport));
    edit_memory(ctx, key, |memory| memory.reveal.push(folder));
    ctx.request_repaint_of(viewport);
}

/// The text typed in the name field of the panel of `viewport` (tests).
#[cfg(test)]
pub(super) fn rename_text_in(ctx: &egui::Context, viewport: egui::ViewportId) -> Option<String> {
    let key = egui::Id::new(("project_manager_gestures", viewport));
    Slot::<PmMemoryKey>::get(ctx, key).and_then(|memory| memory.text)
}

/// The names being edited in the panel of `viewport` (tests).
#[cfg(test)]
pub(super) fn renaming_in(ctx: &egui::Context, viewport: egui::ViewportId) -> Vec<NodeId> {
    let key = egui::Id::new(("project_manager_gestures", viewport));
    Slot::<PmMemoryKey>::get(ctx, key)
        .map(|memory| memory.rename)
        .unwrap_or_default()
}

/// Who owns the keyboard this frame (#423): true while the Project Manager of
/// this viewport has the focus (a click inside it) and no modal window is
/// shown. Then the clipboard and object keys (Ctrl+C/X/V, Delete, F2, Ctrl+D,
/// Enter, arrows) go to the panel and to nothing else: the graph in front must
/// not copy its figure, delete its selected object, and a grid must not paste
/// or move its selection. Every workspace key consumer asks this one question.
pub(super) fn owns_keyboard(ctx: &egui::Context) -> bool {
    !super::dialogs::modal_shown(ctx) && has_focus(ctx)
}

/// Gives or takes the keyboard focus of the panel (tests of the other windows).
#[cfg(test)]
pub(super) fn set_focus_for_test(ctx: &egui::Context, focus: bool) {
    let key = memory_id(ctx);
    edit_memory(ctx, key, |memory| memory.focus = focus);
}

pub(super) fn has_focus(ctx: &egui::Context) -> bool {
    let memory_key = memory_id(ctx);
    Slot::<PmMemoryKey>::get(ctx, memory_key).is_some_and(|m| m.focus || !m.rename.is_empty())
}

fn selected_ids(selection: &HashSet<PmEntry>, order: &[PmEntry]) -> Vec<NodeId> {
    order
        .iter()
        .filter(|entry| selection.contains(entry))
        .map(|entry| entry.node())
        .collect()
}

/// The graphs among the selected windows, in tree order (#541).
fn selected_graphs(selection: &HashSet<PmEntry>, order: &[PmEntry]) -> Vec<NodeId> {
    order
        .iter()
        .filter(|entry| selection.contains(entry))
        .filter_map(|entry| match entry {
            PmEntry::Window(Tab::Graph(id)) => Some(*id),
            _ => None,
        })
        .collect()
}

/// The target of a Project Manager object menu: windows, or a folder (which
/// additionally offers Add Folder, and whose Copy and Duplicate are grayed out
/// for now, as for any selection that contains one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ObjectMenuTarget {
    Windows,
    /// A folder; `sorted`: it is shown sorted already (Sort is greyed).
    Folder {
        sorted: bool,
    },
}

/// The content of the object menu (#157), **flat**: the right click shows it
/// as is, Edit › Selection wraps it. Sections of `docs/menus.md` —
/// clipboard (Cut · Copy · Paste), organize (Rename · Duplicate), delete.
/// `sections` is the calling menu's: the entries specific to the panel
/// (Open · Close) are painted before, under the same count of separators.
/// Pasting triggers a read request to egui-winit, hence also uses the Wayland
/// receiver.
pub(super) fn object_menu(
    ui: &mut egui::Ui,
    sections: &mut MenuSections,
    target: ObjectMenuTarget,
    ids: &[NodeId],
    parent: NodeId,
    actions: &mut Vec<Action>,
    rename_viewport: egui::ViewportId,
) {
    let memory_key = egui::Id::new(("project_manager_gestures", rename_viewport));
    let enabled = !ids.is_empty();
    let copy_reason = || tr!("project-manager-selection-needed");
    if matches!(target, ObjectMenuTarget::Folder { .. }) {
        // The only gesture that creates in a subfolder (#326, `docs/menus.md`).
        sections.section(ui, true, |ui| add_folder_entry(ui, parent, actions));
    }
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(tr!("action-cut")).shortcut_text(
                    ui.ctx()
                        .format_shortcut(&stokesforge_widgets::keys::SHORTCUT_CUT),
                ),
            )
            .on_disabled_hover_text(copy_reason())
            .clicked()
        {
            actions.push(Action::CutObjects(ids.to_vec()));
            ui.close();
        }
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(tr!("action-copy")).shortcut_text(
                    ui.ctx()
                        .format_shortcut(&stokesforge_widgets::keys::SHORTCUT_COPY),
                ),
            )
            .on_disabled_hover_text(copy_reason())
            .clicked()
        {
            actions.push(Action::CopyObjects(ids.to_vec()));
            ui.close();
        }
        paste_entry(ui, parent);
    });
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(tr!("action-rename-project-object"))
                    .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_RENAME_OBJECT)),
            )
            .on_disabled_hover_text(tr!("project-manager-selection-needed"))
            .clicked()
        {
            edit_memory(ui.ctx(), memory_key, |memory| {
                memory.rename = ids.to_vec();
                memory.renamed.clear();
                memory.text = None;
                memory.focus = true;
            });
            ui.ctx().request_repaint_of(rename_viewport);
            if rename_viewport != ui.ctx().viewport_id() {
                ui.ctx()
                    .send_viewport_cmd_to(rename_viewport, egui::ViewportCommand::Focus);
            }
            ui.close();
        }
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(tr!("action-duplicate-project-object"))
                    .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_DUPLICATE_OBJECT)),
            )
            .on_disabled_hover_text(copy_reason())
            .clicked()
        {
            actions.push(Action::DuplicateObjects(ids.to_vec()));
            ui.close();
        }
        if let ObjectMenuTarget::Folder { sorted } = target {
            sort_entry(ui, parent, sorted, actions);
        }
    });
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(tr!("action-delete-project-object"))
                    .shortcut_text(shortcut_text_delete()),
            )
            .on_disabled_hover_text(tr!("project-manager-selection-needed"))
            .clicked()
        {
            actions.push(Action::DeleteObjects(ids.to_vec()));
            ui.close();
        }
    });
}

fn object_shortcuts(ui: &egui::Ui, interaction: &mut PmInteraction) {
    let ctx = ui.ctx();
    let memory_key = memory_id(ctx);
    let paste_key = egui::Id::new(("project_paste_parent", ctx.viewport_id()));
    let mut memory = Slot::<PmMemoryKey>::get(ctx, memory_key).unwrap_or_default();
    let pending = Slot::<PasteParentKey>::take(ctx, paste_key);
    let ids = selected_ids(interaction.selection, &memory.order);
    // #406: under a modal window the tree keys (Del, F2, Enter, arrows,
    // clipboard) belong to the modal.
    if !super::dialogs::modal_shown(ctx)
        && (pending.is_some()
            || (memory.focus && memory.rename.is_empty() && !ctx.text_edit_focused()))
    {
        let parent = pending
            .unwrap_or_else(|| paste_parent(interaction.selection, &memory, interaction.root));
        let mut paste = None;
        let mut navigation = None;
        ctx.input_mut(|input| {
            if memory.focus {
                navigation = read_tree_navigation(input);
            }
            if memory.focus && !ids.is_empty() {
                if input.consume_shortcut(&stokesforge_widgets::keys::SHORTCUT_RENAME_OBJECT) {
                    memory.rename = ids.clone();
                    memory.renamed.clear();
                    memory.text = None;
                }
                if input.consume_shortcut(&stokesforge_widgets::keys::SHORTCUT_DUPLICATE_OBJECT) {
                    interaction
                        .actions
                        .push(Action::DuplicateObjects(ids.clone()));
                }
                if input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE) {
                    interaction.actions.push(Action::DeleteObjects(ids.clone()));
                }
            }
            input.events.retain(|event| match event {
                egui::Event::Copy if memory.focus => {
                    interaction.actions.push(Action::CopyObjects(ids.clone()));
                    false
                }
                egui::Event::Cut if memory.focus => {
                    interaction.actions.push(Action::CutObjects(ids.clone()));
                    false
                }
                egui::Event::Paste(text) => {
                    paste = Some(text.clone());
                    false
                }
                _ => true,
            });
        });
        if let Some(text) = paste {
            // The target folder opens to show what arrives (#423).
            if parent != interaction.root {
                memory.reveal.push(parent);
            }
            interaction
                .actions
                .push(Action::PasteObjects { parent, text });
        } else if let Some(parent) = pending {
            Slot::<PasteParentKey>::set(ctx, paste_key, parent);
        }
        if let Some(key) = navigation {
            handle_tree_key(ctx, interaction, &mut memory, key);
        }
    }
    Slot::<PmMemoryKey>::set(ctx, memory_key, memory);
}

/// Moves the selection to `entry` alone (a plain arrow, ←, →).
fn select_only(
    ctx: &egui::Context,
    interaction: &mut PmInteraction,
    memory: &mut PmMemory,
    entry: PmEntry,
) {
    interaction.selection.clear();
    interaction.selection.insert(entry);
    memory.anchor = Some(entry);
    memory.lead = None;
    memory.scroll_to = Some(entry);
    ctx.request_repaint();
}

/// What one tree key does (#170 point 6, #423). Everything reads the previous
/// frame's `visible`, `order`, `parents` and `open_folders`.
fn handle_tree_key(
    ctx: &egui::Context,
    interaction: &mut PmInteraction,
    memory: &mut PmMemory,
    key: TreeKey,
) {
    let cursor = cursor_of(interaction.selection, memory);
    match key {
        TreeKey::Up | TreeKey::Down => {
            let step = if key == TreeKey::Up { -1 } else { 1 };
            if let Some(entry) = neighbour(&memory.visible, cursor, step) {
                select_only(ctx, interaction, memory, entry);
            }
        }
        TreeKey::ShiftUp | TreeKey::ShiftDown => {
            let step = if key == TreeKey::ShiftUp { -1 } else { 1 };
            let Some(target) = neighbour(&memory.visible, cursor, step) else {
                return;
            };
            // Same range rule as the Shift-click (#327): the complete order,
            // collapsed folders included, from the anchor to the target.
            let anchor = memory.anchor.or(cursor).unwrap_or(target);
            if let (Some(a), Some(b)) = (
                memory.order.iter().position(|e| *e == anchor),
                memory.order.iter().position(|e| *e == target),
            ) {
                interaction.selection.clear();
                interaction
                    .selection
                    .extend(memory.order[a.min(b)..=a.max(b)].iter().copied());
                memory.anchor = Some(anchor);
                memory.lead = Some(target);
                memory.scroll_to = Some(target);
                ctx.request_repaint();
            }
        }
        TreeKey::Right => {
            if let Some(PmEntry::Folder(id)) = cursor {
                if !memory.open_folders.contains(&id) {
                    memory.toggle.push(id);
                    ctx.request_repaint();
                } else if let Some(child) = neighbour(&memory.visible, cursor, 1)
                    .filter(|child| memory.parents.get(child) == cursor.as_ref())
                {
                    select_only(ctx, interaction, memory, child);
                }
            }
        }
        TreeKey::Left => {
            let Some(entry) = cursor else {
                return;
            };
            match entry {
                PmEntry::Folder(id) if memory.open_folders.contains(&id) => {
                    memory.toggle.push(id);
                    ctx.request_repaint();
                }
                _ => {
                    if let Some(parent) = memory.parents.get(&entry).copied() {
                        select_only(ctx, interaction, memory, parent);
                    }
                }
            }
        }
        TreeKey::Enter => {
            // Like the menu's "Open": each selected window opens, each folder
            // toggles.
            for entry in memory
                .order
                .iter()
                .filter(|e| interaction.selection.contains(e))
            {
                match entry {
                    PmEntry::Window(tab) => interaction.open_requests.push(*tab),
                    PmEntry::Folder(id) => memory.toggle.push(*id),
                }
            }
            ctx.request_repaint();
        }
    }
}

/// The body of the Project Manager, from a tree already read from the shared
/// state ([`StokesForgeApp::project_manager_body`] reads it, for the fixed panel
/// and for the detached window alike).
pub(super) fn project_manager_contents_from_tree(
    ui: &mut egui::Ui,
    tree: &[ProjectTreeNode],
    interaction: &mut PmInteraction,
) {
    let memory_key = memory_id(ui.ctx());
    object_shortcuts(ui, interaction);
    edit_memory(ui.ctx(), memory_key, |memory| {
        memory.order.clear();
        memory.visible.clear();
        memory.parents.clear();
        memory.open_folders.clear();
        memory.rects.clear();
        let PmMemory { order, parents, .. } = &mut *memory;
        tree_order(tree, None, order, parents);
        // A deleted folder does not stay selected (a script, Ctrl+Z).
        interaction
            .selection
            .retain(|entry| !entry.is_folder() || memory.order.contains(entry));
        // Nor does a name field stay open on an object that is gone (Ctrl+Z of
        // its creation, #459): the field closes and the arrows work again.
        let present: HashSet<NodeId> = memory.order.iter().map(|entry| entry.node()).collect();
        let first_gone = memory
            .rename
            .first()
            .is_some_and(|id| !present.contains(id));
        memory.rename.retain(|id| present.contains(id));
        memory.renamed.retain(|(id, _)| present.contains(id));
        if first_gone {
            memory.text = None;
        }
    });
    // RAW-SCROLL(#347): tree: the area under the last row is the drop target of a
    // Project Manager drag (`drive_drag`, #425) and carries the root's right-click
    let response = egui::ScrollArea::vertical().show(ui, |ui| {
        stokesforge_widgets::tree_lines::begin_tree(ui);
        for node in tree {
            project_tree_node_ui(ui, node, tree, interaction);
        }
        // Under the last row there is always a free strip (#425): scrolled to the
        // bottom, the root's right-click is reachable even when the rows fill the
        // panel. It grows to the panel's bottom edge when the tree is short.
        let rest =
            (ui.clip_rect().bottom() - ui.cursor().top()).max(FREE_STRIP_ROWS * LIST_ROW_HEIGHT);
        let (_, empty) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), rest), egui::Sense::click());
        // Like a file explorer, a click in the empty area deselects: the next
        // new window or Paste then goes to the root (the creation folder comes
        // from the selection only). Following the active tab does not bring the
        // row back until the active tab changes.
        if empty.clicked() || empty.secondary_clicked() {
            interaction.selection.clear();
            edit_memory(ui.ctx(), memory_key, |memory| {
                memory.anchor = None;
                memory.lead = None;
            });
        }
        empty.context_menu(|ui| root_menu(ui, interaction));
    });
    drive_drag(ui, tree, interaction, memory_key, response.inner_rect);
    // A keyboard request is valid only for the next frame: a hidden folder
    // (collapsed under another) must not keep it in reserve.
    edit_memory(ui.ctx(), memory_key, |memory| {
        memory.toggle.clear();
        memory.scroll_to = None;
    });
    // A window that stops being the active one of the system keeps no
    // keyboard focus in the panel (a detached graph clicked, #423).
    if ui.input(|input| input.viewport().focused) == Some(false) {
        edit_memory(ui.ctx(), memory_key, |memory| memory.focus = false);
    }
    if ui.input(|input| input.pointer.any_pressed()) {
        let inside = ui
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|pos| response.inner_rect.contains(pos));
        edit_memory(ui.ctx(), memory_key, |memory| memory.focus = inside);
    }
}

/// One frame of a Project Manager drag (#425): feedback under the pointer, the
/// folder that opens after a second, and on release the one action. Without a
/// payload (no drag, or Escape took it) nothing happens: a release is then not
/// a drop.
fn drive_drag(
    ui: &egui::Ui,
    tree: &[ProjectTreeNode],
    interaction: &mut PmInteraction,
    memory_key: egui::Id,
    area: egui::Rect,
) {
    let ctx = ui.ctx();
    let Some(drag) = super::project_dnd::dragged(ctx) else {
        edit_memory(ctx, memory_key, |memory| memory.open_since = None);
        return;
    };
    let Some(pos) = ui.input(|input| input.pointer.hover_pos().or(input.pointer.interact_pos()))
    else {
        return;
    };
    let (rects, open_folders) = Slot::<PmMemoryKey>::get(ctx, memory_key)
        .map(|memory| (memory.rects, memory.open_folders))
        .unwrap_or_default();
    let is_open = |id: NodeId| open_folders.contains(&id);
    let slack = ui.spacing().item_spacing.y;
    let frame = super::project_dnd::frame(
        tree,
        interaction.root,
        &drag.ids,
        &rects,
        area,
        pos,
        slack,
        &is_open,
    );
    if area.contains(pos) {
        stokesforge_widgets::cursors::grabbing(ctx);
    }
    if ui.input(|input| input.pointer.any_released()) {
        if let Some(target) = frame.target {
            interaction
                .actions
                .push(super::project_dnd::drop_action(&drag.ids, target));
            // The folder that received rows shows them.
            if target.parent != interaction.root {
                edit_memory(ctx, memory_key, |memory| memory.reveal.push(target.parent));
            }
        }
        egui::DragAndDrop::clear_payload(ctx);
        return;
    }
    if let Some(target) = frame.target {
        super::project_dnd::paint_feedback(
            ui.painter(),
            tree,
            interaction.root,
            target,
            &rects,
            area,
        );
    }
    let now = ctx.input(|input| input.time);
    let opened = edit_memory(ctx, memory_key, |memory| {
        let opened =
            super::project_dnd::hover_open(&mut memory.open_since, frame.closed_folder, now);
        if let Some(folder) = opened {
            memory.reveal.push(folder);
        }
        opened
    });
    if frame.closed_folder.is_some() || opened.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// The right-click on the empty area under the last row: the root folder's menu
/// (#425). Add Folder and Paste target the root; Sort puts the root back in
/// automatic order, greyed with its reason when it already is.
fn root_menu(ui: &mut egui::Ui, interaction: &mut PmInteraction) {
    root_entries(ui, &mut MenuSections::new(), interaction);
}

/// The entries of the root menu (the empty-area right-click).
fn root_entries(ui: &mut egui::Ui, sections: &mut MenuSections, interaction: &mut PmInteraction) {
    let root = interaction.root;
    sections.section(ui, true, |ui| {
        add_folder_entry(ui, root, interaction.actions)
    });
    sections.section(ui, true, |ui| paste_entry(ui, root));
    sections.section(ui, true, |ui| {
        sort_entry(
            ui,
            root,
            !interaction.manual.contains(&root),
            interaction.actions,
        )
    });
}

fn add_folder_entry(ui: &mut egui::Ui, parent: NodeId, actions: &mut Vec<Action>) {
    if ui
        .button(tr!("action-add-folder"))
        .on_hover_text(tr!("action-add-folder", "hint"))
        .clicked()
    {
        actions.push(Action::AddFolder { parent });
        ui.close();
    }
}

fn paste_entry(ui: &mut egui::Ui, parent: NodeId) {
    let paste_key = egui::Id::new(("project_paste_parent", ui.ctx().viewport_id()));
    if ui
        .add(
            egui::Button::new(tr!("action-paste")).shortcut_text(
                ui.ctx()
                    .format_shortcut(&stokesforge_widgets::keys::SHORTCUT_PASTE),
            ),
        )
        .clicked()
    {
        Slot::<PasteParentKey>::set(ui.ctx(), paste_key, parent);
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        ui.close();
    }
}

/// Sort (#425): the folder shown sorted again. Greyed, with the reason, when it
/// already is (`already_sorted`).
fn sort_entry(ui: &mut egui::Ui, folder: NodeId, already_sorted: bool, actions: &mut Vec<Action>) {
    let clicked = ui
        .add_enabled(
            !already_sorted,
            egui::Button::new(tr!("action-sort-folder")),
        )
        .on_hover_text(tr!("action-sort-folder", "hint"))
        .on_disabled_hover_text(tr!("action-sort-folder", "disabled"))
        .clicked();
    if clicked {
        actions.push(Action::SortFolder(folder));
        ui.close();
    }
}

/// True if `id` is being renamed in this panel.
fn is_renaming(ctx: &egui::Context, memory_key: egui::Id, id: NodeId) -> bool {
    Slot::<PmMemoryKey>::get(ctx, memory_key).is_some_and(|m| m.rename.first() == Some(&id))
}

/// Why this name is refused (S-T4, red frame): empty, or already taken by
/// another child of the same folder under the sibling rule (case and the
/// transpose mark `ᵀ` read as `T`, #494).
fn rename_refusal(siblings: &[ProjectTreeNode], id: NodeId, name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some(tr!("field-refused-name-empty"));
    }
    let taken = siblings.iter().any(|node| {
        let (other, text) = match node {
            ProjectTreeNode::Folder { id, name, .. } | ProjectTreeNode::Window { id, name, .. } => {
                (*id, name.as_str())
            }
        };
        other != id && stokesforge_core::same_name_ignoring_case(text, name)
    });
    taken.then(|| tr!("field-refused-name-taken"))
}

/// A row's in-place rename field (window or folder), under the common
/// contract of [`inplace_edit`](stokesforge_widgets::inplace_edit): the whole name selected,
/// Enter, Tab or a click elsewhere commit and move to the next row of the
/// selection, Escape abandons everything. An empty or already taken name stays
/// open under a red frame. All the typed names go out in a single
/// `Action::RenameObjects` after the last row.
fn rename_editor(
    ui: &mut egui::Ui,
    interaction: &mut PmInteraction,
    memory_key: egui::Id,
    id: NodeId,
    name: &str,
    siblings: &[ProjectTreeNode],
) -> egui::Response {
    let mut memory = Slot::<PmMemoryKey>::get(ui.ctx(), memory_key).unwrap_or_default();
    let text = memory.text.get_or_insert_with(|| name.to_string());
    let refusal = rename_refusal(siblings, id, text);
    let shown = inplace_edit::show(
        ui,
        egui::Id::new(("pm_rename", id)),
        egui::TextEdit::singleline(text).desired_width(ui.available_width()),
        inplace_edit::Opening::SelectAll,
        inplace_edit::FocusLoss::Ends,
        refusal.as_deref(),
    );
    if let Some(end) = shown.end {
        let refused = rename_refusal(siblings, id, text).is_some();
        match inplace_edit::resolve(end, text.trim() == name, refused) {
            inplace_edit::Resolution::Stay => {}
            inplace_edit::Resolution::Close {
                end: inplace_edit::EditEnd::Cancel,
                ..
            } => {
                memory.rename.clear();
                memory.renamed.clear();
                memory.text = None;
            }
            inplace_edit::Resolution::Close { write, .. } => {
                if write {
                    memory.renamed.push((id, text.clone()));
                }
                memory.rename.remove(0);
                if memory.rename.is_empty() && !memory.renamed.is_empty() {
                    interaction
                        .actions
                        .push(Action::RenameObjects(std::mem::take(&mut memory.renamed)));
                }
                memory.text = None;
            }
        }
    }
    Slot::<PmMemoryKey>::set(ui.ctx(), memory_key, memory);
    shown.response
}

/// What a row received as a selection gesture (see [`select_gestures`]).
#[derive(Default)]
struct RowGestures {
    /// Double-click without modifier.
    double: bool,
}

/// A row's selection gestures, common to folders and windows: right click
/// (selects if needed), Shift (range), Ctrl/Cmd (toggle), single click
/// (replaces) and double-click. A single click only selects (#423): what the
/// double-click **does** — open the window, toggle the folder — is up to the
/// caller.
fn select_gestures(
    ui: &egui::Ui,
    interaction: &mut PmInteraction,
    memory_key: egui::Id,
    entry: PmEntry,
    response: &egui::Response,
    selected: bool,
) -> RowGestures {
    let mut gestures = RowGestures::default();
    if response.drag_started_by(egui::PointerButton::Primary) {
        begin_drag(ui, interaction, memory_key, entry, selected);
    }
    if response.clicked() || response.secondary_clicked() {
        let modifiers = ui.input(|input| input.modifiers);
        let mut memory = Slot::<PmMemoryKey>::get(ui.ctx(), memory_key).unwrap_or_default();
        if response.secondary_clicked() {
            if !selected {
                interaction.selection.clear();
                interaction.selection.insert(entry);
            }
        } else if modifiers.shift {
            let anchor = memory.anchor.unwrap_or(entry);
            if let (Some(a), Some(b)) = (
                memory.order.iter().position(|t| *t == anchor),
                memory.order.iter().position(|t| *t == entry),
            ) {
                // The complete order of the previous frame stays available in
                // the list of row ranks, including after the target.
                if !modifiers.command {
                    interaction.selection.clear();
                }
                interaction
                    .selection
                    .extend(memory.order[a.min(b)..=a.max(b)].iter().copied());
                memory.lead = Some(entry);
            }
        } else if modifiers.command {
            if !interaction.selection.remove(&entry) {
                interaction.selection.insert(entry);
            }
            memory.anchor = Some(entry);
            memory.lead = None;
        } else {
            interaction.selection.clear();
            interaction.selection.insert(entry);
            memory.anchor = Some(entry);
            memory.lead = None;
        }
        memory.focus = true;
        Slot::<PmMemoryKey>::set(ui.ctx(), memory_key, memory);
        // Without a frame claimed here, the highlight would appear only on
        // the next mouse move.
        ui.ctx().request_repaint();
    }
    if response.double_clicked() {
        gestures.double = ui.input(|input| input.modifiers.is_none());
    }
    gestures
}

/// A row has been grabbed (#425): a selected row takes the whole selection with
/// it, an unselected one goes alone and becomes the selection.
fn begin_drag(
    ui: &egui::Ui,
    interaction: &mut PmInteraction,
    memory_key: egui::Id,
    entry: PmEntry,
    selected: bool,
) {
    let mut memory = Slot::<PmMemoryKey>::get(ui.ctx(), memory_key).unwrap_or_default();
    let ids = if selected {
        selected_ids(interaction.selection, &memory.order)
    } else {
        interaction.selection.clear();
        interaction.selection.insert(entry);
        memory.anchor = Some(entry);
        memory.lead = None;
        vec![entry.node()]
    };
    memory.focus = true;
    Slot::<PmMemoryKey>::set(ui.ctx(), memory_key, memory);
    super::project_dnd::begin(ui.ctx(), ids);
}

/// The row that carries the focus outline: the keyboard cursor, as long as the
/// panel has the focus (`PmMemory::focus`, set by a click inside). Returns
/// `None` when the panel is not focused or while renaming.
fn keyboard_cursor(
    ctx: &egui::Context,
    memory_key: egui::Id,
    selection: &HashSet<PmEntry>,
) -> Option<PmEntry> {
    let memory = Slot::<PmMemoryKey>::get(ctx, memory_key)?;
    (memory.focus && memory.rename.is_empty())
        .then(|| cursor_of(selection, &memory))
        .flatten()
}

/// Scrolls the area to the row the keyboard has just reached.
fn reveal_if_reached(
    ctx: &egui::Context,
    memory_key: egui::Id,
    entry: PmEntry,
    response: &egui::Response,
) {
    let reached = edit_memory(ctx, memory_key, |memory| {
        (memory.scroll_to == Some(entry)).then(|| memory.scroll_to.take())
    });
    if reached.is_some() {
        response.scroll_to_me(None);
    }
}

/// Recursively paints a [`ProjectTreeNode`] node and its children; returns
/// the vertical center of its row, for its parent's connectors.
fn project_tree_node_ui(
    ui: &mut egui::Ui,
    node: &ProjectTreeNode,
    siblings: &[ProjectTreeNode],
    interaction: &mut PmInteraction,
) -> f32 {
    let memory_key = memory_id(ui.ctx());
    match node {
        ProjectTreeNode::Folder { id, name, children } => {
            let entry = PmEntry::Folder(*id);
            note_visible(ui.ctx(), memory_key, entry);
            let state_id = ui.make_persistent_id(("project_tree_folder", id));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                state_id,
                false,
            );
            let (revealed, toggled) = edit_memory(ui.ctx(), memory_key, |memory| {
                let before = memory.reveal.len();
                memory.reveal.retain(|folder| folder != id);
                let toggles = memory.toggle.len();
                memory.toggle.retain(|folder| folder != id);
                (
                    memory.reveal.len() != before,
                    memory.toggle.len() != toggles,
                )
            });
            if revealed {
                state.set_open(true);
            }
            if toggled {
                // Enter (#170, point 6): expands a closed folder, collapses an open one.
                state.set_open(!state.is_open());
            }
            // #170: the header row has the height of a list row; the height is
            // given back after the body (the response borrows the `Ui`).
            let previous_height = raise_to_list_row_height(ui);
            let ctx = ui.ctx().clone();
            let mut gestures = RowGestures::default();
            let mut header = state.show_header(ui, |ui| {
                if is_renaming(ui.ctx(), memory_key, *id) {
                    ui.add(icon_image(Icon::Folder, IconRole::Folder));
                    rename_editor(ui, interaction, memory_key, *id, name, siblings);
                    return;
                }
                // #170 point 4: a folder is a list row like a window
                // (background, bar, hover), selectable.
                let selected = interaction.selection.contains(&entry);
                let focused =
                    keyboard_cursor(ui.ctx(), memory_key, interaction.selection) == Some(entry);
                let response = list_row_focused(
                    ui,
                    Some(icon_image(Icon::Folder, IconRole::Folder)),
                    name,
                    selected,
                    false,
                    interaction.cut.contains(id),
                    focused,
                );
                reveal_if_reached(ui.ctx(), memory_key, entry, &response);
                note_rect(ui.ctx(), memory_key, *id, response.rect);
                gestures = select_gestures(ui, interaction, memory_key, entry, &response, selected);
                response.context_menu(|ui| {
                    let viewport = ui.ctx().viewport_id();
                    let memory = Slot::<PmMemoryKey>::get(ui.ctx(), memory_key).unwrap_or_default();
                    let ids = selected_ids(interaction.selection, &memory.order);
                    let mut sections = MenuSections::new();
                    object_menu(
                        ui,
                        &mut sections,
                        ObjectMenuTarget::Folder {
                            sorted: !interaction.manual.contains(id),
                        },
                        &ids,
                        *id,
                        interaction.actions,
                        viewport,
                    );
                });
            });
            // A click only selects; the double-click toggles the folder, once
            // (the triangle too, #423).
            if gestures.double {
                header.set_open(!header.is_open());
            }
            if header.is_open() {
                edit_memory(&ctx, memory_key, |memory| {
                    memory.open_folders.insert(*id);
                });
            }
            let (toggle, _, _) = header.body(|ui| {
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    if children.is_empty() {
                        branch.mark(ui.weak(tr!("project-folder-empty")).rect.center().y);
                    }
                    for child in children {
                        branch.mark(project_tree_node_ui(ui, child, children, interaction));
                    }
                });
            });
            restore_row_height(ui, previous_height);
            toggle.rect.center().y
        }
        ProjectTreeNode::Window { id, name, kind } => {
            let icon = match kind {
                WindowKind::Book => (Icon::Workbook, IconRole::Workbook),
                WindowKind::Graph => (Icon::Graph, IconRole::Graph),
                WindowKind::Matrix => (Icon::Matrix, IconRole::Matrix),
                WindowKind::Note => (Icon::Note, IconRole::Note),
                WindowKind::ScriptSettings => (Icon::ScriptSettings, IconRole::Neutral),
            };
            let tab = tab_for_window(*id, *kind);
            let entry = PmEntry::Window(tab);
            note_visible(ui.ctx(), memory_key, entry);
            if is_renaming(ui.ctx(), memory_key, *id) {
                return with_list_row_height(ui, |ui| {
                    rename_editor(ui, interaction, memory_key, *id, name, siblings)
                })
                .rect
                .center()
                .y;
            }
            let selected = interaction.selection.contains(&entry);
            let is_closed = !interaction.open.contains(&tab);
            let is_cut = interaction.cut.contains(id);
            let focused =
                keyboard_cursor(ui.ctx(), memory_key, interaction.selection) == Some(entry);
            // The per-tab salt prevents all the rows from sharing the same Id.
            let response = ui
                .push_id(tab, |ui| {
                    // #169: a list row (`list_row`), never a `.selected()` button.
                    list_row_focused(
                        ui,
                        Some(icon_image(icon.0, icon.1)),
                        name,
                        selected,
                        is_closed,
                        is_cut,
                        focused,
                    )
                })
                .inner;
            reveal_if_reached(ui.ctx(), memory_key, entry, &response);
            note_rect(ui.ctx(), memory_key, *id, response.rect);
            let gestures = select_gestures(ui, interaction, memory_key, entry, &response, selected);
            response.context_menu(|ui| {
                let mut sections = MenuSections::new();
                sections.section(ui, true, |ui| {
                    if ui
                        .button(tr!("project-manager-open"))
                        .on_hover_text(tr!("project-manager-open", "hint"))
                        .clicked()
                    {
                        for entry in interaction.selection.iter() {
                            if let PmEntry::Window(tab) = entry {
                                interaction.open_requests.push(*tab);
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .button(tr!("project-manager-close"))
                        .on_hover_text(tr!("project-manager-close", "hint"))
                        .clicked()
                    {
                        for entry in interaction.selection.iter() {
                            if let PmEntry::Window(tab) = entry {
                                interaction.close_requests.push(*tab);
                            }
                        }
                        ui.close();
                    }
                });
                let memory = Slot::<PmMemoryKey>::get(ui.ctx(), memory_key).unwrap_or_default();
                let ids = selected_ids(interaction.selection, &memory.order);
                // Graph themes (#541): the graphs of the selection only (a
                // folder's contents are not included).
                let graphs = selected_graphs(interaction.selection, &memory.order);
                sections.section(ui, !graphs.is_empty(), |ui| {
                    super::theme_menu::theme_menu_entries(ui, &graphs, false, interaction.actions);
                });
                let viewport = ui.ctx().viewport_id();
                let parent = paste_parent(interaction.selection, &memory, interaction.root);
                object_menu(
                    ui,
                    &mut sections,
                    ObjectMenuTarget::Windows,
                    &ids,
                    parent,
                    interaction.actions,
                    viewport,
                );
                sections.section(ui, *kind == WindowKind::ScriptSettings, |ui| {
                    // Script Settings (#548): written as a `.toml` file, exactly as stored.
                    if ui
                        .button(tr!("action-export-script-settings"))
                        .on_hover_text(tr!("action-export-script-settings", "hint"))
                        .clicked()
                    {
                        interaction.actions.push(Action::PickFile(
                            PickRequest::ExportScriptSettings {
                                settings: *id,
                                file_name: format!("{name}.toml"),
                            },
                        ));
                        ui.close();
                    }
                });
            });
            // S-K3: a double-click activates or restores the window, it never
            // closes it (closing is done by Close or the header). A single click
            // only selects (#423).
            if gestures.double {
                interaction.open_requests.push(tab);
            }
            response.rect.center().y
        }
    }
}

/// Height, in rows, of the strip kept free under the last row (#425).
const FREE_STRIP_ROWS: f32 = 2.0;

/// Default width of the fixed Project Manager panel, and of the separate OS
/// window when it is detached.
pub(super) const PROJECT_MANAGER_WIDTH: f32 = 260.0;

impl StokesForgeApp {
    /// #146: follow only the active window changes. Redoing the selection on
    /// every frame would overwrite the panel's click before its open request is
    /// applied. A multiple selection stays the user's as long as no explicit
    /// click on an entry or a workspace window replaces it (#154,
    /// `Workspace::activate_clicked_tab`).
    pub(super) fn follow_project_manager_active_tab(
        &mut self,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
    ) {
        if active_tab != self.pm_last_active_tab {
            self.pm_last_active_tab = active_tab;
            if self.pm_selection.len() <= 1 {
                self.pm_selection.clear();
                self.pm_selection.extend(active_tab.map(PmEntry::Window));
                follow_selection_anchor(ctx, active_tab);
            }
        }
    }

    /// Paints the Project Manager in its fixed panel, anchored left — see
    /// the head doc of `app.rs`, § What stays here (the order of the panels).
    /// Called by
    /// [`StokesForgeApp::ui`](eframe::App::ui) *before* the `CentralPanel`, but
    /// *after* [`StokesForgeApp::script_panel`] — see its head doc for
    /// why this precise order. Like [`StokesForgeApp::menu_bar`]
    /// (`egui::Panel::top`): painting an anchored panel before the rest
    /// guarantees by construction that it is never covered nor covers
    /// what comes after. Not called when [`StokesForgeApp::pm_detached`]
    /// is `true` — that frame, nothing replaces this panel, the real
    /// separate OS window (`detached_panel.rs`)
    /// takes its place. Stays resizable in width by dragging the edge
    /// (default behavior of `egui::Panel::left`) but fixed in
    /// position: no switch to the right nor repositioning by
    /// drag. A separate strip when collapsed keeps the expanded width.
    pub(super) fn project_manager_panel(
        &mut self,
        ui: &mut egui::Ui,
        open_requests: &mut Vec<Tab>,
        close_requests: &mut Vec<Tab>,
        actions: &mut Vec<Action>,
    ) {
        if self.pm_collapsed {
            egui::Panel::left("stokesforge_pm_collapsed")
                .exact_size(PANEL_STRIP_THICKNESS)
                .resizable(false)
                .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(0))
                .show_separator_line(false)
                .show(ui, |ui| {
                    let header = panel_header(
                        ui,
                        &tr!("project-manager-title"),
                        PanelPlacement::Left,
                        true,
                    );
                    self.pm_collapsed ^= header.toggle_collapse;
                    if header.detach {
                        self.detach_project_manager();
                    }
                });
            return;
        }
        egui::Panel::left("stokesforge_pm")
            .default_size(PROJECT_MANAGER_WIDTH)
            .show(ui, |ui| {
                let header = panel_header(
                    ui,
                    &tr!("project-manager-title"),
                    PanelPlacement::Left,
                    false,
                );
                self.pm_collapsed ^= header.toggle_collapse;
                if header.detach {
                    self.detach_project_manager();
                }
                self.project_manager_body(ui, open_requests, close_requests, actions);
            });
    }

    /// The tree of the Project Manager, read from the shared state: THE painter
    /// of the panel, docked (inside [`Self::project_manager_panel`]) and
    /// detached (inside the window's pass, `detached_panel.rs`). The selection,
    /// the open windows and the cut nodes are the application's own.
    pub(super) fn project_manager_body(
        &mut self,
        ui: &mut egui::Ui,
        open_requests: &mut Vec<Tab>,
        close_requests: &mut Vec<Tab>,
        actions: &mut Vec<Action>,
    ) {
        let tree = self.state.project_tree();
        let open = self.open_tabs();
        let cut: HashSet<NodeId> = self.state.cut_objects().into_iter().collect();
        let mut interaction = PmInteraction {
            actions,
            root: self.state.tree().root(),
            open_requests,
            selection: &mut self.pm_selection,
            open: &open,
            close_requests,
            cut: &cut,
            manual: self.state.tree().manual_order_folders(),
        };
        project_manager_contents_from_tree(ui, &tree, &mut interaction);
    }
}

/// `pub(super)`: [`tests::find_text_center`] and [`tests::click_at`] also serve
/// the tests of the other `app` modules that click a painted text.
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::cell::RefCell;

    use stokesforge_core::{NodeId, Project};
    use stokesforge_plot::PlotSpec;
    use stokesforge_session::Session;

    use stokesforge_app_state::state::AppState;
    use stokesforge_ui_testkit::painted;
    use stokesforge_widgets::theme;

    /// Finds the center of the painted text containing `needle` in `shapes` —
    /// used to click a Project Manager entry without assuming its exact
    /// position (auto layout), and by the tests of the other `app` modules
    /// (`graph_window.rs`, `format.rs`, `menus.rs`…). Same technique as
    /// `window_chrome::tests::the_graph_header_keeps_its_title_centered_and_its_arrow_on_the_left`.
    pub(in crate::app) fn find_text_center(
        shapes: &[egui::epaint::ClippedShape],
        needle: &str,
    ) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text.contains(needle) => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text containing {needle:?} was painted"))
    }

    /// A click (zero drag, press then release at the same place) on
    /// `pos`, spread over two frames as egui's click detection requires — see
    /// `graph_window::tests::le_pan_principal_atteint_la_figure_dans_la_fenetre_flottante`
    /// for the same pattern applied to a drag.
    pub(in crate::app) fn click_at<R>(
        context: &egui::Context,
        pos: egui::Pos2,
        modifiers: egui::Modifiers,
        mut paint: impl FnMut(&egui::Context, Vec<egui::Event>) -> R,
    ) {
        // `PointerButton::modifiers` does not feed `InputState::modifiers`
        // (see `InputState::begin_pass`, which reads it only on
        // `Event::ModifiersChanged`/`Event::Key`): without this explicit
        // event, `ui.input(|i| i.modifiers.command)` would always stay
        // false, whatever the `modifiers` set on the pointer events
        // themselves.
        paint(
            context,
            vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
            ],
        );
        paint(
            context,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            }],
        );
        paint(
            context,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            }],
        );
        if modifiers != egui::Modifiers::NONE {
            paint(
                context,
                vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
            );
        }
    }

    /// Builds the tree of a Book+Graph project, read by `AppState` the way the
    /// panel reads it — common to the Project Manager's double-click and
    /// multiple-selection tests.
    fn project_manager_fixture() -> (Session, Tab, Tab, Vec<ProjectTreeNode>) {
        let mut project = Project::new("Project Manager").unwrap();
        let root = project.root();
        project.add_empty_workbook(root, None).unwrap();
        let graph = project.add_graph(root, None, PlotSpec::default()).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let tree = state.project_tree();
        let book_id = tree
            .iter()
            .find_map(|node| match node {
                ProjectTreeNode::Window {
                    id,
                    kind: WindowKind::Book,
                    ..
                } => Some(*id),
                _ => None,
            })
            .expect("the fixture project carries a workbook");
        (session, Tab::Book(book_id), Tab::Graph(graph), tree)
    }

    /// A selection of windows (the historical tests have no other).
    pub(in crate::app) fn windows<const N: usize>(tabs: [Tab; N]) -> HashSet<PmEntry> {
        tabs.into_iter().map(PmEntry::Window).collect()
    }

    /// The tabs of the windows of a selection (folders are left out).
    fn tabs_of(selection: &HashSet<PmEntry>) -> HashSet<Tab> {
        selection
            .iter()
            .filter_map(|entry| match entry {
                PmEntry::Window(tab) => Some(*tab),
                PmEntry::Folder(_) => None,
            })
            .collect()
    }

    /// The accumulators of a test's [`PmInteraction`], and a painted frame
    /// of the tree on a 400 × 400 screen.
    struct Bench {
        actions: RefCell<Vec<Action>>,
        open_requests: RefCell<Vec<Tab>>,
        selection: RefCell<HashSet<PmEntry>>,
        open: RefCell<HashSet<Tab>>,
        close_requests: RefCell<Vec<Tab>>,
        /// The nodes of the last Cut (#423).
        cut: RefCell<HashSet<NodeId>>,
        /// The folders in manual order (#425).
        manual: RefCell<std::collections::BTreeSet<NodeId>>,
        /// Was ↓ still readable after the panel, in the same frame?
        /// What a grid painted afterwards would see (it reads the arrows without
        /// consuming them, #170 point 6).
        arrow_down_left: std::cell::Cell<bool>,
        /// Was ← or → still readable after the panel, in the same frame?
        side_arrows_left: std::cell::Cell<bool>,
        /// Paint a modal window after the panel, in the same frame (#406).
        modal: std::cell::Cell<bool>,
    }

    impl Bench {
        fn new(selection: HashSet<PmEntry>) -> Self {
            Bench {
                actions: RefCell::new(Vec::new()),
                open_requests: RefCell::new(Vec::new()),
                selection: RefCell::new(selection),
                open: RefCell::new(HashSet::new()),
                close_requests: RefCell::new(Vec::new()),
                cut: RefCell::new(HashSet::new()),
                manual: RefCell::new(std::collections::BTreeSet::new()),
                arrow_down_left: std::cell::Cell::new(false),
                side_arrows_left: std::cell::Cell::new(false),
                modal: std::cell::Cell::new(false),
            }
        }

        fn paint(
            &self,
            context: &egui::Context,
            tree: &[ProjectTreeNode],
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            self.paint_at(context, tree, events, None)
        }

        /// Like [`Bench::paint`], at instant `time`: the gestures that depend
        /// on the delay (animations) cannot be driven by the real clock.
        fn paint_at(
            &self,
            context: &egui::Context,
            tree: &[ProjectTreeNode],
            events: Vec<egui::Event>,
            time: Option<f64>,
        ) -> egui::FullOutput {
            let input = egui::RawInput {
                time,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 400.0),
                )),
                events,
                ..Default::default()
            };
            let mut interaction = PmInteraction {
                actions: &mut self.actions.borrow_mut(),
                root: NodeId::from_raw(1),
                open_requests: &mut self.open_requests.borrow_mut(),
                selection: &mut self.selection.borrow_mut(),
                open: &self.open.borrow(),
                close_requests: &mut self.close_requests.borrow_mut(),
                cut: &self.cut.borrow(),
                manual: &self.manual.borrow(),
            };
            let mut output = context.run_ui(input, |ui| {
                project_manager_contents_from_tree(ui, tree, &mut interaction);
                self.arrow_down_left
                    .set(ui.input(|input| input.key_pressed(egui::Key::ArrowDown)));
                self.side_arrows_left.set(ui.input(|input| {
                    input.key_pressed(egui::Key::ArrowLeft)
                        || input.key_pressed(egui::Key::ArrowRight)
                }));
                if self.modal.get() {
                    super::super::dialogs::modal_read_only(
                        ui.ctx(),
                        egui::Id::new("pm_test_modal"),
                        "Modal",
                        super::super::dialogs::PlainSize::Content(egui::vec2(200.0, 100.0)),
                        |ui| {
                            ui.label("content");
                        },
                    );
                }
            });
            output.textures_delta.clear();
            output
        }
    }

    /// #170, point 5: a folder's header has the same height as a window
    /// (`LIST_ROW_HEIGHT`); the L connectors aim at the row's center.
    /// Measured by the step between the centers of consecutive rows (folder ->
    /// window -> window -> folder): constant, and equal to the row height
    /// plus the vertical gap. Witness: without the height imposed on the header,
    /// the step from the folder to the window is shorter.
    #[test]
    fn a_folder_has_the_height_of_a_window() {
        use stokesforge_widgets::list_row::LIST_ROW_HEIGHT;
        let mut project = Project::new("Heights").unwrap();
        let root = project.root();
        project.add_folder(root, "Folder A").unwrap();
        project.add_graph(root, None, PlotSpec::default()).unwrap();
        project.add_note(root, None, "").unwrap();
        project.add_folder(root, "Folder B").unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let tree = state.project_tree();
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &tree, Vec::new());
        let output = bench.paint(&context, &tree, Vec::new());
        let mut centers: Vec<f32> = stokesforge_ui_testkit::texts(&output.shapes)
            .iter()
            .filter(|t| {
                t.text.starts_with("Folder") || t.text.contains("Graph") || t.text.contains("Note")
            })
            .map(|t| t.center.y)
            .collect();
        centers.sort_by(f32::total_cmp);
        assert_eq!(centers.len(), 4, "{centers:?}");
        let steps: Vec<f32> = centers.windows(2).map(|w| w[1] - w[0]).collect();
        let spacing = context.global_style().spacing.item_spacing.y;
        for p in &steps {
            assert!(
                (p - (LIST_ROW_HEIGHT + spacing)).abs() < 1.0,
                "steps {p} attendu {} : {steps:?}",
                LIST_ROW_HEIGHT + spacing
            );
        }
    }

    /// #169: a selected entry is a list row — pale accent background over the
    /// whole remaining width and accent bar on the left — and no longer the
    /// buttons' `selection.bg_fill` background, which the other selections of
    /// the application keep. Witness: without selection, neither background
    /// nor bar.
    #[test]
    fn the_project_manager_selection_is_a_list_row_with_a_bar() {
        let mut project = Project::new("List selection").unwrap();
        let root = project.root();
        let book = Tab::Book(project.add_empty_workbook(root, None).unwrap());
        let graph = Tab::Graph(project.add_graph(root, None, PlotSpec::default()).unwrap());
        let note = Tab::Note(project.add_note(root, None, "").unwrap());
        let matrix = Tab::Matrix(project.add_matrix(root, None).unwrap());
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let tree = state.project_tree();
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(windows([book, graph, note, matrix]));
        bench.paint(&context, &tree, Vec::new());
        let output = bench.paint(&context, &tree, Vec::new());
        let rects = |output: &egui::FullOutput, fill: egui::Color32| -> Vec<egui::Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
                    _ => None,
                })
                .collect()
        };
        let marks = stokesforge_ui_testkit::selected_row_marks(&output.shapes);
        let rows = stokesforge_ui_testkit::selected_row_backgrounds(&output.shapes);
        assert_eq!(rows.len(), 4, "a single background per selected entry");
        assert_eq!(marks.len(), 4, "a bar per selected entry");
        for ((_, row), mark) in rows.iter().zip(&marks) {
            assert_eq!(mark.left(), row.left(), "the bar is at the left of the row");
            assert_eq!(mark.height(), row.height(), "the bar covers the row");
            assert!(
                row.width() > 300.0,
                "the row runs over the whole remaining width: {row:?}"
            );
        }
        let button_fill = context.global_style().visuals.selection.bg_fill;
        assert!(
            rects(&output, button_fill).is_empty(),
            "no more selected button background"
        );
        let painted_texts = stokesforge_ui_testkit::texts(&output.shapes);
        for name in ["Book", "Graph1"] {
            assert!(
                painted_texts
                    .iter()
                    .filter(|t| t.text.contains(name))
                    .all(|t| t.bold),
                "{name}: the selected entry is bold"
            );
        }
        bench.selection.borrow_mut().clear();
        let output = bench.paint(&context, &tree, Vec::new());
        assert!(stokesforge_ui_testkit::selected_row_marks(&output.shapes).is_empty());
        assert!(rects(&output, theme::accent()).is_empty());
        assert!(
            !stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.bold),
            "witness: without selection, nothing is bold"
        );
    }

    #[test]
    fn following_the_active_content_preserves_the_multiple_selection() {
        let (session, book, graph, _tree) = project_manager_fixture();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let detached_key = egui::Id::new(("project_manager_gestures", viewport_id()));
        Slot::<PmMemoryKey>::set(
            &context,
            detached_key,
            PmMemory {
                focus: true,
                rename: vec![tab_node(book)],
                ..Default::default()
            },
        );
        let assert_anchor = |anchor| {
            for viewport in [egui::ViewportId::ROOT, viewport_id()] {
                let key = egui::Id::new(("project_manager_gestures", viewport));
                assert_eq!(
                    Slot::<PmMemoryKey>::get(&context, key).unwrap().anchor,
                    anchor
                );
            }
        };
        app.follow_project_manager_active_tab(&context, Some(book));
        assert_eq!(app.pm_selection, windows([book]));
        assert_anchor(Some(PmEntry::Window(book)));
        app.follow_project_manager_active_tab(&context, Some(graph));
        assert_eq!(app.pm_selection, windows([graph]));
        assert_anchor(Some(PmEntry::Window(graph)));
        app.pm_selection.insert(PmEntry::Window(book));
        app.follow_project_manager_active_tab(&context, Some(book));
        assert_eq!(app.pm_selection, windows([book, graph]));
        assert_anchor(Some(PmEntry::Window(graph)));
        app.follow_project_manager_active_tab(&context, None);
        assert_eq!(app.pm_selection, windows([book, graph]));
        // A click replaces the selection. Same active window: do not overwrite
        // that click.
        app.pm_selection = windows([book]);
        app.follow_project_manager_active_tab(&context, None);
        assert_eq!(app.pm_selection, windows([book]));
        app.follow_project_manager_active_tab(&context, Some(graph));
        assert_eq!(app.pm_selection, windows([graph]));
        app.follow_project_manager_active_tab(&context, None);
        assert!(app.pm_selection.is_empty());
        assert_anchor(None);
        let memory = Slot::<PmMemoryKey>::get(&context, detached_key).unwrap();
        assert!(memory.focus, "the other viewport's focus is kept");
        assert_eq!(memory.rename, vec![tab_node(book)], "the editor is kept");
    }

    #[test]
    fn shift_after_a_workspace_click_starts_from_the_selected_window() {
        verify_shift_after_workspace_click(false);
    }

    #[test]
    fn shift_after_a_workspace_click_on_the_same_entry_does_not_select_the_old_anchor() {
        verify_shift_after_workspace_click(true);
    }

    fn verify_shift_after_workspace_click(same_target: bool) {
        for maximized in [false, true] {
            let (session, book, graph, tree) = project_manager_fixture();
            let state = AppState::new(session.handle(), String::new()).unwrap();
            let app = RefCell::new(StokesForgeApp::new(state));
            app.borrow_mut().floating_tabs = vec![book, graph];
            app.borrow_mut()
                .window_positions
                .insert(graph, egui::pos2(30.0, 30.0));
            app.borrow_mut()
                .window_positions
                .insert(book, egui::pos2(750.0, 30.0));
            app.borrow_mut().maximized_tab = maximized.then_some(graph);
            let context = stokesforge_ui_testkit::context();
            egui_extras::install_image_loaders(&context);
            let paint = |ctx: &egui::Context, events| {
                stokesforge_ui_testkit::frame_of(ctx, egui::vec2(1400.0, 900.0), events, |ui| {
                    let mut app = app.borrow_mut();
                    egui::Panel::left("pm_test")
                        .exact_size(260.0)
                        .show(ui, |ui| {
                            let mut interaction = PmInteraction {
                                actions: &mut Vec::new(),
                                root: app.state.tree().root(),
                                open_requests: &mut Vec::new(),
                                selection: &mut app.pm_selection,
                                open: &HashSet::new(),
                                close_requests: &mut Vec::new(),
                                cut: &HashSet::new(),
                                manual: &Default::default(),
                            };
                            project_manager_contents_from_tree(ui, &tree, &mut interaction);
                        });
                    app.show_workspace(
                        ui,
                        Some(graph),
                        &mut Vec::new(),
                        &mut Vec::new(),
                        &mut Vec::new(),
                        &mut Vec::new(),
                    );
                })
            };
            paint(&context, vec![]);
            let first = paint(&context, vec![]);
            let book_pos = find_text_center(&first.shapes, "Book");
            let graph_pos = find_text_center(&first.shapes, "Graph");
            // The anchor comes from a real click on the panel, then the same
            // already active window takes over the selection through the workspace.
            click_at(&context, book_pos, egui::Modifiers::NONE, paint);
            assert_eq!(app.borrow().pm_selection, windows([book]));
            click_at(
                &context,
                egui::pos2(410.0, 150.0),
                egui::Modifiers::NONE,
                paint,
            );
            assert_eq!(app.borrow().pm_selection, windows([graph]));
            let detached_key = egui::Id::new(("project_manager_gestures", viewport_id()));
            assert_eq!(
                Slot::<PmMemoryKey>::get(&context, detached_key)
                    .unwrap()
                    .anchor,
                Some(PmEntry::Window(graph)),
                "the workspace click also moves the detached panel's anchor"
            );
            click_at(
                &context,
                if same_target { graph_pos } else { book_pos },
                egui::Modifiers::SHIFT,
                paint,
            );
            assert_eq!(
                app.borrow().pm_selection,
                if same_target {
                    windows([graph])
                } else {
                    windows([book, graph])
                },
                "maximized={maximized}, same target={same_target}"
            );
            session.shutdown().unwrap();
        }
    }

    #[test]
    fn shift_selects_the_range_and_the_shortcuts_act_on_the_selection() {
        let (_session, book, graph, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let book_pos = find_text_center(&first.shapes, "Book");
        let graph_pos = find_text_center(&first.shapes, "Graph");
        click_at(&context, book_pos, egui::Modifiers::NONE, paint);
        click_at(&context, graph_pos, egui::Modifiers::SHIFT, paint);
        assert_eq!(*bench.selection.borrow(), windows([book, graph]));
        paint(&context, vec![egui::Event::Copy]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::CopyObjects(vec![tab_node(book), tab_node(graph)])]
        );
        paint(
            &context,
            vec![egui::Event::Key {
                key: egui::Key::D,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert_eq!(
            bench.actions.take(),
            vec![Action::DuplicateObjects(vec![
                tab_node(book),
                tab_node(graph)
            ])]
        );
        paint(
            &context,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::Key {
                    key: egui::Key::Delete,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(
            bench.actions.take(),
            vec![Action::DeleteObjects(vec![tab_node(book), tab_node(graph)])]
        );
    }

    #[test]
    fn f2_opens_the_field_and_enter_commits_one_action() {
        let (_session, book, _graph, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(windows([book]));
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let memory_key = memory_id(&context);
        edit_memory(&context, memory_key, |memory| memory.focus = true);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        paint(&context, vec![key(egui::Key::F2)]);
        assert!(context.text_edit_focused());
        // The name is selected on opening: typing replaces it.
        paint(&context, vec![egui::Event::Text("New".to_string())]);
        paint(&context, vec![key(egui::Key::Enter)]);
        assert_eq!(bench.actions.take().len(), 1);
        assert!(
            !has_focus(&egui::Context::default()),
            "another context does not own this focus"
        );
    }

    /// Effective color of the first painted text containing `needle`.
    fn text_color(shapes: &[egui::epaint::ClippedShape], needle: &str) -> egui::Color32 {
        shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text.contains(needle) => {
                    let color = shape.galley.job.sections[0].format.color;
                    Some(if color == egui::Color32::PLACEHOLDER {
                        shape.fallback_color
                    } else {
                        color
                    })
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text containing {needle:?} was painted"))
    }

    /// The fixed panel ([`StokesForgeApp::project_manager_panel`]) occupies the
    /// left edge and links the tree to the application's fields: a
    /// Ctrl-click selects in `pm_selection`, a double-click requests the
    /// opening, applied later by `ui()`.
    #[test]
    fn the_fixed_panel_links_the_tree_to_the_application_fields() {
        let (session, book_tab, _graph_tab, _tree) = project_manager_fixture();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let app = RefCell::new(StokesForgeApp::new(state));
        let open = RefCell::new(Vec::new());
        let context = egui::Context::default();
        let paint = |context: &egui::Context, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                app.borrow_mut().project_manager_panel(
                    ui,
                    &mut open.borrow_mut(),
                    &mut Vec::new(),
                    &mut Vec::new(),
                );
            });
            output.textures_delta.clear();
            output
        };
        paint(&context, Vec::new());
        let output = paint(&context, Vec::new());
        assert!(painted(&output, &tr!("project-manager-title")));
        let panel =
            egui::containers::panel::PanelState::load(&context, egui::Id::new("stokesforge_pm"))
                .expect("the panel is placed")
                .outer_rect;
        assert_eq!(panel.left(), 0.0, "anchored left");
        assert!(panel.width() < 800.0, "it leaves room for the rest");

        let book = find_text_center(&output.shapes, "Book");
        click_at(&context, book, egui::Modifiers::COMMAND, paint);
        assert!(app
            .borrow()
            .pm_selection
            .contains(&PmEntry::Window(book_tab)));
        assert!(
            open.borrow().is_empty(),
            "Ctrl-click selects without opening"
        );
        // The test clock stands still: two clicks make a double-click (#423: a
        // single click no longer opens).
        click_at(&context, book, egui::Modifiers::NONE, paint);
        click_at(&context, book, egui::Modifiers::NONE, paint);
        assert!(open.borrow().contains(&book_tab));
        session.shutdown().unwrap();
    }

    #[test]
    fn double_click_activates_the_entry_without_modifier() {
        let (_session, book_tab, graph_tab, tree) = project_manager_fixture();
        let double_click = |target: &str, modifiers| {
            // Fresh context: in the same one, egui would count these clicks
            // after the previous ones (triple click, then more) and the
            // gesture would no longer be a double-click.
            let context = egui::Context::default();
            let bench = Bench::new(HashSet::new());
            let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
            let first = paint(&context, Vec::new());
            let pos = find_text_center(&first.shapes, target);
            click_at(&context, pos, modifiers, paint);
            click_at(&context, pos, modifiers, paint);
            let open = bench.open_requests.borrow().clone();
            open
        };
        // S-K3: the double-click activates the window (the Project Manager has
        // no closing path anymore, see `PmInteraction`).
        let open = double_click("Graph1", egui::Modifiers::NONE);
        assert!(open.contains(&graph_tab), "open_requests={open:?}");
        let open = double_click("Book", egui::Modifiers::NONE);
        assert!(open.contains(&book_tab), "open_requests={open:?}");
        // Two quick Ctrl-clicks toggle the selection twice: this is not an
        // opening.
        let open = double_click("Book", egui::Modifiers::COMMAND);
        assert!(open.is_empty(), "open_requests={open:?}");
    }

    /// Ctrl/Cmd-click toggles the membership in the selection: it adds, then
    /// removes on the second click, without ever opening the tab.
    #[test]
    fn ctrl_click_selects_without_opening() {
        let (_session, _book_tab, graph_tab, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);

        let first = paint(&context, Vec::new());
        let graph_pos = find_text_center(&first.shapes, "Graph1");
        click_at(&context, graph_pos, egui::Modifiers::COMMAND, paint);

        assert_eq!(
            *bench.selection.borrow(),
            windows([graph_tab]),
            "Ctrl/Cmd-click must add the entry to the selection"
        );
        assert!(
            bench.open_requests.borrow().is_empty(),
            "Ctrl/Cmd-click must never open the tab, open_requests={:?}",
            bench.open_requests.borrow()
        );

        // The selection made the grouped bar appear above the tree: the entry
        // moved down, we read it again before clicking again.
        let with_toolbar = paint(&context, Vec::new());
        let graph_pos = find_text_center(&with_toolbar.shapes, "Graph1");
        click_at(&context, graph_pos, egui::Modifiers::COMMAND, paint);
        assert!(
            bench.selection.borrow().is_empty(),
            "a second Ctrl/Cmd-click removes the entry from the selection, selection={:?}",
            bench.selection.borrow()
        );
        assert!(bench.open_requests.borrow().is_empty());
    }

    #[test]
    fn close_and_open_act_on_the_whole_selection() {
        let (_session, book_tab, graph_tab, tree) = project_manager_fixture();
        let context = egui::Context::default();
        // Selection set directly rather than rebuilt by two successive
        // Ctrl-clicks (see `ctrl_click_selects_without_opening`).
        let bench = Bench::new(windows([graph_tab, book_tab]));
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);

        paint(&context, Vec::new());
        let first = paint(&context, Vec::new());
        let graph_pos = find_text_center(&first.shapes, "Graph");
        let menu = open_context_menu(&context, graph_pos, paint);
        assert_eq!(*bench.selection.borrow(), windows([graph_tab, book_tab]));
        let close_pos = find_text_center(&menu.shapes, &tr!("project-manager-close"));
        click_at(&context, close_pos, egui::Modifiers::NONE, paint);
        let closed: HashSet<Tab> = bench.close_requests.borrow().iter().copied().collect();
        assert_eq!(
            closed,
            HashSet::from([graph_tab, book_tab]),
            "\"Close\" must apply to the whole selection"
        );
        assert!(
            bench.open_requests.borrow().is_empty(),
            "\"Close\" opens nothing"
        );
        assert!(
            !painted(&paint(&context, Vec::new()), &tr!("project-manager-close")),
            "Close closes the context menu"
        );

        let menu = open_context_menu(&context, graph_pos, paint);
        let open_pos = find_text_center(&menu.shapes, &tr!("project-manager-open"));
        click_at(&context, open_pos, egui::Modifiers::NONE, paint);
        assert!(
            bench.open_requests.borrow().contains(&graph_tab)
                && bench.open_requests.borrow().contains(&book_tab),
            "\"Open\" guarantees that each tab is open, open_requests={:?}",
            bench.open_requests.borrow()
        );
        assert!(
            !painted(&paint(&context, Vec::new()), &tr!("project-manager-open")),
            "Open closes the context menu"
        );
    }

    /// #327: a tree whose folder (collapsed by default) hides two windows
    /// between the first and the last visible rows.
    fn tree_with_collapsed_folder() -> (Vec<ProjectTreeNode>, [Tab; 4]) {
        let window = |raw, name: &str, kind| ProjectTreeNode::Window {
            id: NodeId::from_raw(raw),
            name: name.into(),
            kind,
        };
        let tree = vec![
            window(2, "Alpha", WindowKind::Book),
            ProjectTreeNode::Folder {
                id: NodeId::from_raw(3),
                name: "Folder".into(),
                children: vec![
                    window(4, "Beta", WindowKind::Graph),
                    window(5, "Gamma", WindowKind::Note),
                ],
            },
            window(6, "Delta", WindowKind::Matrix),
        ];
        let tabs = [
            Tab::Book(NodeId::from_raw(2)),
            Tab::Graph(NodeId::from_raw(4)),
            Tab::Note(NodeId::from_raw(5)),
            Tab::Matrix(NodeId::from_raw(6)),
        ];
        (tree, tabs)
    }

    /// #327: the Shift range crosses a collapsed folder, and Copy, Delete,
    /// Open and Close act on the whole range, hidden windows included.
    #[test]
    fn the_shift_range_crosses_a_collapsed_folder_and_the_actions_follow_it() {
        let (tree, [alpha, beta, gamma, delta]) = tree_with_collapsed_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        assert!(!painted(&first, "Beta"), "witness: the folder is collapsed");
        let alpha_pos = find_text_center(&first.shapes, "Alpha");
        let delta_pos = find_text_center(&first.shapes, "Delta");
        // From bottom to top, then from top to bottom.
        click_at(&context, delta_pos, egui::Modifiers::NONE, paint);
        click_at(&context, alpha_pos, egui::Modifiers::SHIFT, paint);
        // The collapsed folder is also in the range (#170, point 4).
        let folder = PmEntry::Folder(NodeId::from_raw(3));
        let mut all = windows([alpha, beta, gamma, delta]);
        all.insert(folder);
        assert_eq!(*bench.selection.borrow(), all);
        click_at(&context, alpha_pos, egui::Modifiers::NONE, paint);
        click_at(&context, delta_pos, egui::Modifiers::SHIFT, paint);
        assert_eq!(*bench.selection.borrow(), all);

        // In reading order: the folder precedes its children.
        let ids: Vec<NodeId> = vec![
            tab_node(alpha),
            folder.node(),
            tab_node(beta),
            tab_node(gamma),
            tab_node(delta),
        ];
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Copy]);
        assert_eq!(bench.actions.take(), vec![Action::CopyObjects(ids.clone())]);
        paint(
            &context,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::Key {
                    key: egui::Key::Delete,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(bench.actions.take(), vec![Action::DeleteObjects(ids)]);

        bench.open_requests.borrow_mut().clear();
        let menu = open_context_menu(&context, alpha_pos, paint);
        let close_pos = find_text_center(&menu.shapes, &tr!("project-manager-close"));
        click_at(&context, close_pos, egui::Modifiers::NONE, paint);
        let closed: HashSet<Tab> = bench.close_requests.borrow().iter().copied().collect();
        assert_eq!(
            closed,
            tabs_of(&all),
            "Close also closes the windows of the collapsed folder"
        );
        let menu = open_context_menu(&context, alpha_pos, paint);
        let open_pos = find_text_center(&menu.shapes, &tr!("project-manager-open"));
        click_at(&context, open_pos, egui::Modifiers::NONE, paint);
        let opened: HashSet<Tab> = bench.open_requests.borrow().iter().copied().collect();
        assert_eq!(
            opened,
            tabs_of(&all),
            "Open also opens those of the collapsed folder"
        );
    }

    /// #327: a bound of the range may itself be in a collapsed folder
    /// (the anchor comes from the active window, whose row is not painted).
    #[test]
    fn a_shift_range_bound_in_a_collapsed_folder_counts() {
        let (tree, [_alpha, beta, gamma, delta]) = tree_with_collapsed_folder();
        let context = egui::Context::default();
        let bench = Bench::new(windows([beta]));
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        follow_selection_anchor(&context, Some(beta));
        click_at(
            &context,
            find_text_center(&first.shapes, "Delta"),
            egui::Modifiers::SHIFT,
            paint,
        );
        assert_eq!(*bench.selection.borrow(), windows([beta, gamma, delta]));
    }

    fn open_context_menu(
        context: &egui::Context,
        pos: egui::Pos2,
        mut paint: impl FnMut(&egui::Context, Vec<egui::Event>) -> egui::FullOutput,
    ) -> egui::FullOutput {
        paint(context, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            paint(
                context,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        paint(context, Vec::new())
    }

    /// The visibility actions open on right click. The single click only
    /// selects its entry (#423: it opens nothing), without moving the tree.
    #[test]
    fn the_visibility_actions_are_in_the_context_menu_and_the_single_click_only_selects() {
        let (_session, _book_tab, graph_tab, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);

        let first = paint(&context, Vec::new());
        assert!(
            !painted(&first, &tr!("project-manager-close"))
                && !painted(&first, &tr!("project-manager-open")),
            "without selection, no grouped button to look at"
        );
        let graph_pos = find_text_center(&first.shapes, "Graph1");
        click_at(&context, graph_pos, egui::Modifiers::NONE, paint);
        assert!(
            bench.open_requests.borrow().is_empty(),
            "a single click opens nothing (#423)"
        );
        assert_eq!(
            *bench.selection.borrow(),
            windows([graph_tab]),
            "a single click selects its target (#105)"
        );

        // The selection does not move the entries under the mouse.
        let with_selection = paint(&context, Vec::new());
        assert!(!painted(&with_selection, &tr!("project-manager-close")));
        assert!(!painted(&with_selection, &tr!("project-manager-open")));
        assert_eq!(
            find_text_center(&with_selection.shapes, "Graph1"),
            graph_pos
        );
        let menu = open_context_menu(&context, graph_pos, paint);
        assert!(painted(&menu, &tr!("project-manager-close")));
        assert!(painted(&menu, &tr!("project-manager-open")));
    }

    /// #157: a window's right click is **flat** — Open · Close ─ Cut · Copy ·
    /// Paste ─ Rename · Duplicate ─ Delete, without "Selection ▸".
    #[test]
    fn a_window_right_click_is_flat_in_section_order() {
        let (_session, _book_tab, _graph_tab, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        let first = paint(&context, Vec::new());
        let graph_pos = find_text_center(&first.shapes, "Graph1");
        click_at(&context, graph_pos, egui::Modifiers::NONE, paint);
        let menu = open_context_menu(&context, graph_pos, paint);
        let order = [
            tr!("project-manager-open"),
            tr!("project-manager-close"),
            tr!("action-copy-theme"),
            tr!("action-paste-theme"),
            tr!("action-apply-theme"),
            tr!("action-cut"),
            // "Copy" and "Paste" are not looked up: their text is also in
            // "Copy Theme" and "Paste Theme".
            tr!("action-rename-project-object"),
            tr!("action-duplicate-project-object"),
            tr!("action-delete-project-object"),
        ];
        let heights: Vec<f32> = order
            .iter()
            .map(|label| find_text_center(&menu.shapes, label).y)
            .collect();
        assert!(
            heights.windows(2).all(|pair| pair[0] < pair[1]),
            "the section order: {heights:?}"
        );
        assert!(
            !painted(&menu, &tr!("menu-selected-content")),
            "no wrapper on right click"
        );
    }

    /// #541: the theme entries of a graph row push their actions with the
    /// graph as target; Paste Theme is greyed while nothing is copied.
    #[test]
    fn the_theme_entries_act_on_the_graph_and_paste_waits_for_a_copy() {
        let (_session, _book_tab, graph_tab, tree) = project_manager_fixture();
        let Tab::Graph(graph) = graph_tab else {
            panic!("a graph tab");
        };
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        let first = paint(&context, Vec::new());
        let graph_pos = find_text_center(&first.shapes, "Graph1");
        click_at(&context, graph_pos, egui::Modifiers::NONE, paint);
        for (label, expected) in [
            (tr!("action-copy-theme"), Some(Action::CopyTheme { graph })),
            (tr!("action-paste-theme"), None),
            (
                tr!("action-apply-theme"),
                Some(Action::OpenApplyTheme {
                    graphs: vec![graph],
                }),
            ),
        ] {
            bench.actions.borrow_mut().clear();
            let menu = open_context_menu(&context, graph_pos, paint);
            let at = find_text_center(&menu.shapes, &label);
            click_at(&context, at, egui::Modifiers::NONE, paint);
            assert_eq!(
                *bench.actions.borrow(),
                expected.into_iter().collect::<Vec<_>>(),
                "{label}"
            );
            paint(&context, Vec::new());
        }
    }

    /// #157, #326: a folder offers Add Folder, Paste, Rename and Delete
    /// only, and its renaming is edited in place like a window's.
    #[test]
    fn a_folder_right_click_offers_add_paste_rename_delete() {
        let folder = NodeId::from_raw(7);
        let tree = vec![ProjectTreeNode::Folder {
            id: folder,
            name: "Measurements".into(),
            children: Vec::new(),
        }];
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        paint(&context, Vec::new());
        let first = paint(&context, Vec::new());
        let pos = find_text_center(&first.shapes, "Measurements");
        let menu = open_context_menu(&context, pos, paint);
        for present in [
            tr!("action-add-folder"),
            tr!("action-paste"),
            tr!("action-rename-project-object"),
            tr!("action-delete-project-object"),
        ] {
            assert!(painted(&menu, &present), "{present} on a folder");
        }
        assert!(
            find_text_center(&menu.shapes, &tr!("action-add-folder")).y
                < find_text_center(&menu.shapes, &tr!("action-paste")).y,
            "the creation comes first"
        );
        for absent in [tr!("project-manager-open"), tr!("project-manager-close")] {
            assert!(!painted(&menu, &absent), "{absent} makes no sense here");
        }
        // Copy and Duplicate are enabled on a folder (#391): the right click
        // targets the folder, and the click pushes the action.
        for (label, expected) in [
            (tr!("action-cut"), Action::CutObjects(vec![folder])),
            (tr!("action-copy"), Action::CopyObjects(vec![folder])),
            (
                tr!("action-duplicate-project-object"),
                Action::DuplicateObjects(vec![folder]),
            ),
        ] {
            assert!(painted(&menu, &label), "{label} on a folder");
            let at = find_text_center(&menu.shapes, &label);
            click_at(&context, at, egui::Modifiers::NONE, paint);
            assert_eq!(bench.actions.take(), vec![expected], "{label}");
            open_context_menu(&context, pos, paint);
        }
        let rename = find_text_center(&menu.shapes, &tr!("action-rename-project-object"));
        click_at(&context, rename, egui::Modifiers::NONE, paint);
        paint(&context, Vec::new());
        paint(&context, Vec::new());
        paint(&context, vec![egui::Event::Text("Series".to_string())]);
        paint(
            &context,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            *bench.actions.borrow(),
            vec![Action::RenameObjects(vec![(folder, "Series".into())])],
            "the folder is renamed in place"
        );
    }

    /// A closed window stays listed, dimmed: its color differs from that of
    /// the same open window, and its neighbors do not change; a click on the
    /// dimmed row only selects it, the double-click opens it (#327, #423).
    #[test]
    fn a_closed_window_stays_listed_but_dimmed_and_a_double_click_opens_it() {
        let (_session, book_tab, graph_tab, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.open.borrow_mut().extend([book_tab, graph_tab]);
        bench.paint(&context, &tree, Vec::new());
        let open_frame = bench.paint(&context, &tree, Vec::new());
        bench.open.borrow_mut().remove(&graph_tab);
        let closed_frame = bench.paint(&context, &tree, Vec::new());
        assert_ne!(
            text_color(&closed_frame.shapes, "Graph1"),
            text_color(&open_frame.shapes, "Graph1"),
            "the closed window must stand out from the open one"
        );
        assert_eq!(
            text_color(&closed_frame.shapes, "Book"),
            text_color(&open_frame.shapes, "Book"),
            "the other entries do not change"
        );
        let pos = find_text_center(&closed_frame.shapes, "Graph1");
        click_at(&context, pos, egui::Modifiers::NONE, |ctx, events| {
            bench.paint(ctx, &tree, events)
        });
        assert!(
            bench.open_requests.borrow().is_empty(),
            "a single click on a closed window opens nothing"
        );
        // Fresh context: see `double_click_activates_the_entry_without_modifier`.
        let context = egui::Context::default();
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        let frame = paint(&context, Vec::new());
        let pos = find_text_center(&frame.shapes, "Graph1");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        assert_eq!(*bench.open_requests.borrow(), vec![graph_tab]);
    }

    /// #326: "Add Folder" on a folder's right click creates *inside* that
    /// folder, and a window's right click does not offer the creation.
    #[test]
    fn a_folder_right_click_adds_a_folder_inside() {
        let folder = NodeId::from_raw(7);
        let tree = vec![ProjectTreeNode::Folder {
            id: folder,
            name: "Measurements".into(),
            children: Vec::new(),
        }];
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        paint(&context, Vec::new());
        let first = paint(&context, Vec::new());
        let pos = find_text_center(&first.shapes, "Measurements");
        let menu = open_context_menu(&context, pos, paint);
        let add = find_text_center(&menu.shapes, &tr!("action-add-folder"));
        click_at(&context, add, egui::Modifiers::NONE, paint);
        assert_eq!(
            *bench.actions.borrow(),
            vec![Action::AddFolder { parent: folder }],
            "in the clicked folder, not at the root"
        );

        let window = vec![ProjectTreeNode::Window {
            id: NodeId::from_raw(8),
            name: "Graph1".into(),
            kind: WindowKind::Graph,
        }];
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &window, events);
        paint(&context, Vec::new());
        let first = paint(&context, Vec::new());
        let pos = find_text_center(&first.shapes, "Graph1");
        let menu = open_context_menu(&context, pos, paint);
        assert!(
            painted(&menu, &tr!("action-delete-project-object")),
            "witness"
        );
        assert!(!painted(&menu, &tr!("action-add-folder")));
    }

    /// #326: after the creation, the parent expands and the new folder's name
    /// is edited in place; without the request (witness), the parent stays
    /// collapsed.
    #[test]
    fn a_new_folder_expands_its_parent_and_is_edited_in_place() {
        let parent = NodeId::from_raw(1);
        let fresh = NodeId::from_raw(5);
        let tree = vec![ProjectTreeNode::Folder {
            id: parent,
            name: "Measurements".into(),
            children: vec![ProjectTreeNode::Folder {
                id: fresh,
                name: "Folder1".into(),
                children: Vec::new(),
            }],
        }];
        let witness_context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.paint(&witness_context, &tree, Vec::new());
        let output = bench.paint(&witness_context, &tree, Vec::new());
        assert!(
            !painted(&output, "Folder1"),
            "witness: the parent is collapsed"
        );

        let context = egui::Context::default();
        bench.paint(&context, &tree, Vec::new());
        begin_rename_of_new_folder(&context, egui::ViewportId::ROOT, fresh, parent);
        bench.paint(&context, &tree, Vec::new());
        let output = bench.paint(&context, &tree, Vec::new());
        assert!(painted(&output, "Folder1"), "the parent is expanded");
        let memory = Slot::<PmMemoryKey>::get(&context, memory_id(&context)).expect("panel memory");
        assert_eq!(memory.rename, vec![fresh], "the name is being edited");
        assert!(memory.reveal.is_empty(), "the request is consumed");
    }

    /// A folder is collapsed by default: its children are not painted.
    /// Expanded (click on its triangle), it paints them, and an empty folder
    /// says it is empty instead of showing nothing.
    #[test]
    fn a_folder_is_collapsed_by_default_and_an_empty_folder_says_so() {
        let tree = vec![
            ProjectTreeNode::Folder {
                id: NodeId::from_raw(1),
                name: "Measurements".into(),
                children: vec![ProjectTreeNode::Window {
                    id: NodeId::from_raw(2),
                    name: "Spectrum".into(),
                    kind: WindowKind::Graph,
                }],
            },
            ProjectTreeNode::Folder {
                id: NodeId::from_raw(3),
                name: "Void".into(),
                children: Vec::new(),
            },
        ];
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        paint(&context, Vec::new());
        let closed = paint(&context, Vec::new());
        assert!(painted(&closed, "Measurements") && painted(&closed, "Void"));
        assert!(
            !painted(&closed, "Spectrum"),
            "a collapsed folder does not paint its children"
        );
        assert!(!painted(&closed, &tr!("project-folder-empty")));
        assert!(
            bench.open_requests.borrow().is_empty(),
            "painting opens nothing"
        );

        // A folder's triangle is the first element of its row, left of its
        // icon: we click at mid-height of the row, at the left edge of the
        // tree.
        let toggle = |shapes: &[egui::epaint::ClippedShape], name: &str| {
            let label = find_text_center(shapes, name);
            let left = shapes
                .iter()
                .map(|painted| painted.shape.visual_bounding_rect())
                .filter(|rect| rect.is_finite() && (rect.center().y - label.y).abs() < 4.0)
                .map(|rect| rect.min.x)
                .fold(f32::INFINITY, f32::min);
            egui::pos2(left + 4.0, label.y)
        };
        let at = toggle(&closed.shapes, "Measurements");
        click_at(&context, at, egui::Modifiers::NONE, paint);
        let opened = paint(&context, Vec::new());
        assert!(
            painted(&opened, "Spectrum"),
            "the expanded folder paints its child"
        );
        let at = toggle(&opened.shapes, "Void");
        click_at(&context, at, egui::Modifiers::NONE, paint);
        let opened = paint(&context, Vec::new());
        assert!(painted(&opened, &tr!("project-folder-empty")));
        assert!(
            bench.open_requests.borrow().is_empty(),
            "expanding a folder opens no window"
        );
    }

    /// No slow-click rename (#423): clicking again on the entry that is alone
    /// in the selection, then waiting past the old delay, opens no field;
    /// F2 opens it. Witness: the old slow click armed by that re-click made
    /// the field open.
    #[test]
    fn a_click_on_the_selected_name_never_renames_it_only_f2_does() {
        let (_session, book, _graph, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(windows([book]));
        let clock = std::cell::Cell::new(1.0);
        let paint = |ctx: &egui::Context, events| {
            clock.set(clock.get() + 0.01);
            bench.paint_at(ctx, &tree, events, Some(clock.get()))
        };
        let first = paint(&context, Vec::new());
        let pos = find_text_center(&first.shapes, "Book1");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        paint(&context, Vec::new());
        clock.set(clock.get() + 0.6);
        paint(&context, Vec::new());
        paint(&context, Vec::new());
        assert!(!context.text_edit_focused(), "no slow-click rename");
        paint(
            &context,
            vec![key_with(egui::Key::F2, egui::Modifiers::NONE)],
        );
        paint(&context, Vec::new());
        paint(&context, Vec::new());
        assert!(context.text_edit_focused(), "F2 opens the field");
    }

    /// A name already taken by a sibling keeps the field open: Enter sends
    /// nothing; a free name is written.
    #[test]
    fn a_name_already_taken_keeps_the_field_open() {
        let (_session, book, _graph, tree) = project_manager_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(windows([book]));
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let memory_key = memory_id(&context);
        edit_memory(&context, memory_key, |memory| memory.focus = true);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        paint(&context, vec![key(egui::Key::F2)]);
        paint(&context, vec![egui::Event::Text("Graph1".to_string())]);
        paint(&context, vec![key(egui::Key::Enter)]);
        paint(&context, Vec::new());
        assert!(
            bench.actions.borrow().is_empty(),
            "name taken: nothing written"
        );
        assert!(context.text_edit_focused(), "the field stays open");

        paint(&context, vec![egui::Event::Text("Free".to_string())]);
        paint(&context, vec![key(egui::Key::Enter)]);
        assert_eq!(bench.actions.borrow().len(), 1);
    }

    // -- Selectable folders (#170, point 4) ----------------------------------

    fn pm_key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// The folder of `tree_with_collapsed_folder`.
    fn tree_folder() -> NodeId {
        NodeId::from_raw(3)
    }

    /// Opens the folder on the next draw (as after *Add Folder*).
    fn expand(context: &egui::Context, folder: NodeId) {
        let key = memory_id(context);
        edit_memory(context, key, |memory| memory.reveal.push(folder));
    }

    /// A click on a folder only selects it (#423): it neither expands it nor
    /// opens a window. Witness: without inserting the folder in the
    /// selection, nothing is selected; with the old expand-on-click, Beta is
    /// painted.
    #[test]
    fn a_click_on_a_folder_selects_it_without_expanding_it() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        assert!(!painted(&first, "Beta"), "witness: the folder is collapsed");
        let pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        assert_eq!(
            *bench.selection.borrow(),
            HashSet::from([PmEntry::Folder(folder)])
        );
        paint(&context, vec![]);
        let after = paint(&context, vec![]);
        assert!(!painted(&after, "Beta"), "the click did not expand it");
        assert!(
            bench.open_requests.borrow().is_empty(),
            "a folder opens no window"
        );
    }

    /// A selected folder is painted like a window: pale accent background
    /// and bar on the left; hovered only, no bar. Witness: neither selected
    /// nor hovered, no bar.
    #[test]
    fn a_selected_folder_carries_background_bar_and_hover_like_a_window() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &tree, vec![]);
        let resting = bench.paint(&context, &tree, vec![]);
        assert!(stokesforge_ui_testkit::selected_row_marks(&resting.shapes).is_empty());
        // The hover background itself is tested in the kit (`list_row`).
        let pos = find_text_center(&resting.shapes, "Folder");
        let hovered = bench.paint(&context, &tree, vec![egui::Event::PointerMoved(pos)]);
        assert!(
            stokesforge_ui_testkit::selected_row_marks(&hovered.shapes).is_empty(),
            "hovered only: no bar"
        );
        bench.selection.borrow_mut().insert(PmEntry::Folder(folder));
        let chosen = bench.paint(
            &context,
            &tree,
            vec![egui::Event::PointerMoved(egui::pos2(380.0, 390.0))],
        );
        assert_eq!(
            stokesforge_ui_testkit::selected_row_marks(&chosen.shapes).len(),
            1,
            "accent bar"
        );
        assert!(
            stokesforge_ui_testkit::texts(&chosen.shapes)
                .iter()
                .any(|t| t.text == "Folder" && t.bold),
            "label in bold"
        );
    }

    /// A click on an open folder selects it **without** collapsing it, even
    /// when it is already alone in the selection. Witness: the double-click
    /// collapses it (next test).
    #[test]
    fn a_click_on_an_open_folder_selects_it_without_collapsing_it() {
        let (tree, [alpha, ..]) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let clock = std::cell::Cell::new(1.0);
        let paint = |ctx: &egui::Context, events| {
            clock.set(clock.get() + 0.01);
            bench.paint_at(ctx, &tree, events, Some(clock.get()))
        };
        expand(&context, folder);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        assert!(painted(&first, "Beta"), "precondition: folder open");
        let alpha_pos = find_text_center(&first.shapes, "Alpha");
        let dossier_pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, alpha_pos, egui::Modifiers::NONE, paint);
        assert_eq!(*bench.selection.borrow(), windows([alpha]));
        for _ in 0..2 {
            // Outside the double-click interval: two single clicks.
            clock.set(clock.get() + 2.0);
            click_at(&context, dossier_pos, egui::Modifiers::NONE, paint);
            // A collapse would be animated: we let time pass.
            clock.set(clock.get() + 0.3);
            paint(&context, vec![]);
            let after = paint(&context, vec![]);
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([PmEntry::Folder(folder)])
            );
            assert!(painted(&after, "Beta"), "the click does not collapse");
        }
    }

    /// A double-click toggles the folder exactly once (#423): closed, it
    /// opens; open, it closes. Witness: with the old expand-on-click plus
    /// collapse-on-double-click, the closed folder ended closed.
    #[test]
    fn a_double_click_toggles_the_folder_once() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        for open_at_start in [false, true] {
            // Fresh context: see `double_click_activates_the_entry_without_modifier`.
            let context = egui::Context::default();
            let bench = Bench::new(HashSet::new());
            let clock = std::cell::Cell::new(1.0);
            let paint = |ctx: &egui::Context, events| {
                clock.set(clock.get() + 0.01);
                bench.paint_at(ctx, &tree, events, Some(clock.get()))
            };
            if open_at_start {
                expand(&context, folder);
            }
            paint(&context, vec![]);
            let first = paint(&context, vec![]);
            assert_eq!(painted(&first, "Beta"), open_at_start);
            let pos = find_text_center(&first.shapes, "Folder");
            click_at(&context, pos, egui::Modifiers::NONE, paint);
            click_at(&context, pos, egui::Modifiers::NONE, paint);
            // The animation: we let time pass.
            clock.set(clock.get() + 2.0);
            paint(&context, vec![]);
            let after = paint(&context, vec![]);
            assert_eq!(
                painted(&after, "Beta"),
                !open_at_start,
                "one toggle (open at start: {open_at_start})"
            );
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([PmEntry::Folder(folder)])
            );
        }
    }

    /// The triangle collapses an open folder (egui's gesture, kept).
    #[test]
    fn the_triangle_collapses_an_open_folder() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let clock = std::cell::Cell::new(1.0);
        let paint = |ctx: &egui::Context, events| {
            clock.set(clock.get() + 0.01);
            bench.paint_at(ctx, &tree, events, Some(clock.get()))
        };
        expand(&context, folder);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        assert!(painted(&first, "Beta"));
        let label = find_text_center(&first.shapes, "Folder");
        let triangle = egui::pos2(label.x - 62.0, label.y);
        click_at(&context, triangle, egui::Modifiers::NONE, paint);
        // The collapse is animated: we let time pass.
        clock.set(clock.get() + 2.0);
        paint(&context, vec![]);
        let after = paint(&context, vec![]);
        assert!(!painted(&after, "Beta"), "the triangle collapses");
        assert!(
            bench.selection.borrow().is_empty(),
            "the triangle does not select"
        );
    }

    /// Delete on a selected folder deletes the folder (one history entry,
    /// `DeleteObjects`); F2 opens its in-place rename.
    #[test]
    fn delete_and_f2_act_on_a_selected_folder() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        bench.actions.borrow_mut().clear();
        paint(&context, vec![pm_key(egui::Key::Delete)]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::DeleteObjects(vec![folder])]
        );
        paint(&context, vec![pm_key(egui::Key::F2)]);
        paint(&context, vec![]);
        assert_eq!(
            renaming_in(&context, context.viewport_id()),
            vec![folder],
            "F2 opens the folder rename"
        );
        paint(&context, vec![egui::Event::Text("Sample".to_string())]);
        paint(&context, vec![pm_key(egui::Key::Enter)]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::RenameObjects(vec![(folder, "Sample".into())])]
        );
    }

    /// #406: Del, F2 and Enter on the tree do nothing while a modal window is
    /// shown, even though the tree keeps the focus; they act again once the
    /// modal is gone.
    #[test]
    fn delete_f2_and_enter_do_nothing_under_a_modal() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        bench.modal.set(true);
        paint(&context, vec![]);
        paint(&context, vec![]);
        bench.actions.borrow_mut().clear();
        for key in [egui::Key::Delete, egui::Key::F2, egui::Key::Enter] {
            paint(&context, vec![pm_key(key)]);
            paint(&context, vec![]);
        }
        assert!(bench.actions.borrow().is_empty(), "no action under a modal");
        assert!(
            renaming_in(&context, context.viewport_id()).is_empty(),
            "no rename under a modal"
        );
        // The modal gone for two frames: the tree answers again.
        bench.modal.set(false);
        paint(&context, vec![]);
        paint(&context, vec![]);
        paint(&context, vec![pm_key(egui::Key::Delete)]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::DeleteObjects(vec![folder])]
        );
    }

    /// Ctrl+C on a selected folder copies the folder (#391): the panel pushes
    /// `CopyObjects` with the folder, and the state copies its subtree
    /// (`stokesforge-app-state/tests/project_objects.rs`).
    #[test]
    fn ctrl_c_on_a_folder_copies_the_folder() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Copy]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::CopyObjects(vec![folder])]
        );
    }

    /// Ctrl+V with a single folder selected pastes **into** that folder;
    /// with a window selected, at the root as before. Witness: the two
    /// parents differ.
    #[test]
    fn ctrl_v_with_a_selected_folder_pastes_into_the_folder() {
        let (tree, [alpha, ..]) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let root = NodeId::from_raw(1);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let dossier_pos = find_text_center(&first.shapes, "Folder");
        let alpha_pos = find_text_center(&first.shapes, "Alpha");
        click_at(&context, dossier_pos, egui::Modifiers::NONE, paint);
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Paste("data".into())]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::PasteObjects {
                parent: folder,
                text: "data".into()
            }]
        );
        click_at(&context, alpha_pos, egui::Modifiers::NONE, paint);
        assert_eq!(*bench.selection.borrow(), windows([alpha]));
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Paste("data".into())]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::PasteObjects {
                parent: root,
                text: "data".into()
            }]
        );
    }

    /// A replaced project leaves no name field open in either panel: the fixed
    /// one (root viewport) and the detached one, and no keyboard focus (#723).
    /// Witness: dropping the removal of `PmMemory` in `forget_views` leaves both
    /// editors open and the focus set.
    #[test]
    fn forget_views_closes_the_name_fields_of_both_panels() {
        let context = egui::Context::default();
        let (fixed, detached) = (egui::ViewportId::ROOT, viewport_id());
        for viewport in [fixed, detached] {
            begin_rename_of_new_folder(
                &context,
                viewport,
                NodeId::from_raw(10),
                NodeId::from_raw(1),
            );
        }
        assert_eq!(renaming_in(&context, fixed).len(), 1);
        assert_eq!(renaming_in(&context, detached).len(), 1);
        assert!(has_focus(&context));
        forget_views(&context);
        assert!(renaming_in(&context, fixed).is_empty());
        assert!(renaming_in(&context, detached).is_empty());
        assert!(!has_focus(&context), "the focus goes with the memory");
    }

    /// A right-click Paste on folder A, then the project is replaced: the next
    /// Paste follows the selection rule, not the stale folder (#723). Witness:
    /// dropping the paste-parent removal in `forget_views` pastes into A.
    #[test]
    fn a_paste_after_forget_views_follows_the_selection_rule() {
        let (tree, [alpha, ..]) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let root = NodeId::from_raw(1);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let alpha_pos = find_text_center(&first.shapes, "Alpha");
        // What the Paste entry of the folder's menu stores.
        Slot::<PasteParentKey>::set(
            &context,
            egui::Id::new(("project_paste_parent", context.viewport_id())),
            folder,
        );
        forget_views(&context);
        click_at(&context, alpha_pos, egui::Modifiers::NONE, paint);
        assert_eq!(*bench.selection.borrow(), windows([alpha]));
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Paste("data".into())]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::PasteObjects {
                parent: root,
                text: "data".into()
            }]
        );
    }

    /// `paste_parent` follows the creation folder rule (#425): one folder,
    /// inside it; one window, its folder; nothing or several, the root.
    #[test]
    fn the_paste_parent_follows_the_creation_folder_rule() {
        let root = NodeId::from_raw(1);
        let folder_a = PmEntry::Folder(NodeId::from_raw(3));
        let inside = PmEntry::Window(Tab::Book(NodeId::from_raw(4)));
        let top = PmEntry::Window(Tab::Book(NodeId::from_raw(2)));
        let tree = vec![
            ProjectTreeNode::Folder {
                id: NodeId::from_raw(3),
                name: "A".into(),
                children: vec![ProjectTreeNode::Window {
                    id: NodeId::from_raw(4),
                    kind: WindowKind::Book,
                    name: "Inside".into(),
                }],
            },
            ProjectTreeNode::Window {
                id: NodeId::from_raw(2),
                kind: WindowKind::Book,
                name: "Top".into(),
            },
        ];
        let mut memory = PmMemory::default();
        let PmMemory { order, parents, .. } = &mut memory;
        tree_order(&tree, None, order, parents);
        let parent =
            |entries: &[PmEntry]| paste_parent(&entries.iter().copied().collect(), &memory, root);
        assert_eq!(parent(&[folder_a]), NodeId::from_raw(3));
        assert_eq!(
            parent(&[inside]),
            NodeId::from_raw(3),
            "a window: its folder"
        );
        assert_eq!(parent(&[top]), root);
        assert_eq!(parent(&[folder_a, inside]), root);
        assert_eq!(parent(&[]), root);
    }

    // -- Keyboard navigation (#170, point 6) ----------------------------------

    fn key_with(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// A bench whose panel has the focus (a click on "Alpha"), the tree
    /// `tree_with_collapsed_folder`: Alpha, Folder (collapsed: Beta, Gamma),
    /// Delta. `f` receives the bench, the context and the painter.
    fn with_focused_panel(
        f: impl FnOnce(
            &Bench,
            &egui::Context,
            &dyn Fn(&egui::Context, Vec<egui::Event>) -> egui::FullOutput,
            [Tab; 4],
        ),
    ) {
        let (tree, tabs) = tree_with_collapsed_folder();
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(HashSet::new());
        let clock = std::cell::Cell::new(1.0);
        let paint = |ctx: &egui::Context, events| {
            clock.set(clock.get() + 0.1);
            bench.paint_at(ctx, &tree, events, Some(clock.get()))
        };
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let alpha = find_text_center(&first.shapes, "Alpha");
        click_at(&context, alpha, egui::Modifiers::NONE, paint);
        paint(&context, vec![]);
        bench.open_requests.borrow_mut().clear();
        f(&bench, &context, &paint, tabs);
    }

    /// ↓ twice from Alpha reaches the **third visible row** (Delta), the
    /// collapsed folder counting for one row and its children for none;
    /// the arrow requests neither an opening nor an action. Witness: following
    /// `order` (hidden children included) would stop on Beta.
    #[test]
    fn two_downs_reach_the_third_visible_row() {
        with_focused_panel(|bench, context, paint, [alpha, _beta, _gamma, delta]| {
            assert_eq!(*bench.selection.borrow(), windows([alpha]));
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([PmEntry::Folder(tree_folder())]),
                "the first arrow goes to the folder"
            );
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
            assert_eq!(
                *bench.selection.borrow(),
                windows([delta]),
                "the second skips the children of the collapsed folder"
            );
            assert!(
                bench.open_requests.borrow().is_empty(),
                "an arrow opens nothing"
            );
            assert!(
                bench.actions.borrow().is_empty(),
                "neither action nor history"
            );
            // At the bottom of the list: ↓ stays in place; ↑ goes up one visible row.
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
            assert_eq!(*bench.selection.borrow(), windows([delta]));
            paint(
                context,
                vec![key_with(egui::Key::ArrowUp, egui::Modifiers::NONE)],
            );
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([PmEntry::Folder(tree_folder())])
            );
        });
    }

    /// The arrows apply only to a panel that has the focus: without a click
    /// inside, ↓ moves nothing and stays readable by the rest of the application.
    #[test]
    fn without_focus_the_arrows_do_not_touch_the_panel() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &tree, vec![]);
        bench.paint(
            &context,
            &tree,
            vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
        );
        assert!(bench.selection.borrow().is_empty());
        assert!(
            bench.arrow_down_left.get(),
            "the key stays available to whoever wants it"
        );
    }

    /// From the focused panel, the arrow is consumed: a workbook's grid,
    /// painted afterwards, reads the arrows without consuming them and would
    /// move its cell at the same time. Witness: without focus, the arrow stays readable.
    #[test]
    fn a_panel_arrow_does_not_reach_the_grid() {
        with_focused_panel(|bench, context, paint, _| {
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
            assert!(
                !bench.arrow_down_left.get(),
                "↓ consumed by the panel: the grid does not see it"
            );
        });
    }

    /// Shift+↓ extends the selection from the anchor along `order` (collapsed
    /// folders included, the Shift-click rule), Shift+↑ shrinks it back;
    /// Alt+↓ is consumed and does nothing (#423). Witness: a Shift+↓ that
    /// behaved as ↓ would replace the selection instead of extending it.
    #[test]
    fn shift_arrows_extend_and_shrink_the_range_and_alt_down_does_nothing() {
        with_focused_panel(|bench, context, paint, [alpha, beta, gamma, delta]| {
            let folder = PmEntry::Folder(tree_folder());
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::SHIFT)],
            );
            let mut range = windows([alpha]);
            range.insert(folder);
            assert_eq!(*bench.selection.borrow(), range, "Alpha..Folder");
            assert!(!bench.arrow_down_left.get(), "Shift+Down consumed");
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::SHIFT)],
            );
            let mut range = windows([alpha, beta, gamma, delta]);
            range.insert(folder);
            assert_eq!(
                *bench.selection.borrow(),
                range,
                "the second step reaches the next visible row, hidden children inside the range"
            );
            paint(
                context,
                vec![key_with(egui::Key::ArrowUp, egui::Modifiers::SHIFT)],
            );
            let mut range = windows([alpha]);
            range.insert(folder);
            assert_eq!(*bench.selection.borrow(), range, "Shift+Up shrinks");
            let before = bench.selection.borrow().clone();
            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::ALT)],
            );
            assert_eq!(*bench.selection.borrow(), before, "Alt+Down: no effect");
            assert!(!bench.arrow_down_left.get(), "Alt+Down consumed");
        });
    }

    /// Enter opens the selected window (`open_requests`), expands a closed
    /// folder and collapses an open one. Witness: without Enter, nothing.
    #[test]
    fn enter_opens_the_window_and_toggles_the_folder() {
        with_focused_panel(|bench, context, paint, [alpha, ..]| {
            paint(context, vec![]);
            assert!(bench.open_requests.borrow().is_empty(), "witness");
            paint(
                context,
                vec![key_with(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            assert_eq!(
                *bench.open_requests.borrow(),
                vec![alpha],
                "Enter opens Alpha"
            );

            paint(
                context,
                vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
            let closed_frame = paint(context, vec![]);
            assert!(
                !painted(&closed_frame, "Beta"),
                "precondition: folder collapsed"
            );
            paint(
                context,
                vec![key_with(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            let open_frame = paint(context, vec![]);
            assert!(painted(&open_frame, "Beta"), "Enter expands the folder");
            assert_eq!(
                bench.open_requests.borrow().len(),
                1,
                "a folder opens no window"
            );
            paint(
                context,
                vec![key_with(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            // The collapse is animated: we let time pass.
            let mut after = paint(context, vec![]);
            for _ in 0..10 {
                after = paint(context, vec![]);
            }
            assert!(!painted(&after, "Beta"), "Enter collapses the open folder");
        });
    }

    /// → on a closed folder opens it, the cursor staying on it; → again goes to
    /// its first child; ← on a child goes back to the parent folder; ← on an
    /// open folder closes it; ← at the root level does nothing; the arrows are
    /// consumed (#423, P4). Witness: without the key handling the selection
    /// never leaves Alpha.
    #[test]
    fn left_and_right_fold_unfold_and_walk_the_tree_like_a_file_explorer() {
        with_focused_panel(|bench, context, paint, [alpha, beta, ..]| {
            let folder = PmEntry::Folder(tree_folder());
            let key = |key| vec![key_with(key, egui::Modifiers::NONE)];
            let settle = |n: usize| {
                let mut last = paint(context, vec![]);
                for _ in 0..n {
                    last = paint(context, vec![]);
                }
                last
            };
            // ← at the root level: Alpha has no parent folder.
            paint(context, key(egui::Key::ArrowLeft));
            assert_eq!(*bench.selection.borrow(), windows([alpha]), "root level");
            assert!(bench.actions.borrow().is_empty());
            paint(context, key(egui::Key::ArrowDown));
            assert_eq!(*bench.selection.borrow(), HashSet::from([folder]));
            assert!(!painted(&settle(2), "Beta"), "precondition: closed");
            paint(context, key(egui::Key::ArrowRight));
            assert!(painted(&settle(10), "Beta"), "→ opens the closed folder");
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([folder]),
                "cursor stays"
            );
            paint(context, key(egui::Key::ArrowRight));
            assert_eq!(
                *bench.selection.borrow(),
                windows([beta]),
                "→ goes to the first child"
            );
            paint(context, key(egui::Key::ArrowLeft));
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([folder]),
                "← goes to the parent"
            );
            paint(context, key(egui::Key::ArrowLeft));
            assert!(!painted(&settle(10), "Beta"), "← closes the open folder");
            assert_eq!(*bench.selection.borrow(), HashSet::from([folder]));
            paint(context, key(egui::Key::ArrowLeft));
            assert_eq!(
                *bench.selection.borrow(),
                HashSet::from([folder]),
                "root level again"
            );
            assert!(bench.open_requests.borrow().is_empty());
        });
    }

    /// ← and → are consumed by the panel: a workbook's grid, painted after
    /// it, reads them without consuming them. Witness: without focus, the
    /// keys stay readable.
    #[test]
    fn left_and_right_do_not_reach_the_grid() {
        with_focused_panel(|bench, context, paint, _| {
            for key in [egui::Key::ArrowLeft, egui::Key::ArrowRight] {
                paint(context, vec![key_with(key, egui::Modifiers::NONE)]);
                assert!(!bench.side_arrows_left.get(), "{key:?} consumed");
            }
        });
        let (tree, _tabs) = tree_with_collapsed_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &tree, vec![]);
        bench.paint(
            &context,
            &tree,
            vec![key_with(egui::Key::ArrowLeft, egui::Modifiers::NONE)],
        );
        assert!(
            bench.side_arrows_left.get(),
            "witness: no focus, not consumed"
        );
    }

    /// A click outside the panel takes the keyboard focus away (#423): the front graph or workbook gets its
    /// keys back. Witness: a focus that is never cleared.
    #[test]
    fn a_click_elsewhere_clears_the_panel_focus() {
        with_focused_panel(|_bench, context, paint, _tabs| {
            assert!(has_focus(context));
            click_at(
                context,
                egui::pos2(5000.0, 5000.0),
                egui::Modifiers::NONE,
                paint,
            );
            assert!(!has_focus(context), "a click outside");
        });
    }

    /// Ctrl+X with the panel focused cuts the selection; without focus, the
    /// event is left alone (#423).
    #[test]
    fn ctrl_x_cuts_the_selection_only_with_the_focus() {
        with_focused_panel(|bench, context, paint, [alpha, ..]| {
            bench.actions.borrow_mut().clear();
            paint(context, vec![egui::Event::Cut]);
            assert_eq!(
                bench.actions.take(),
                vec![Action::CutObjects(vec![tab_node(alpha)])]
            );
        });
        let (tree, _tabs) = tree_with_collapsed_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::from([PmEntry::Folder(tree_folder())]));
        bench.paint(&context, &tree, vec![]);
        bench.paint(&context, &tree, vec![egui::Event::Cut]);
        assert!(bench.actions.borrow().is_empty(), "no focus, no cut");
    }

    /// A cut row is painted dimmed until the cut mark goes away (#423).
    /// Witness: the mark absent, same color as its neighbor.
    #[test]
    fn a_cut_row_is_dimmed_and_a_cleared_mark_restores_it() {
        let (tree, tabs) = tree_with_collapsed_folder();
        let alpha = tabs[0];
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.open.borrow_mut().extend(tabs);
        bench.paint(&context, &tree, vec![]);
        let plain = bench.paint(&context, &tree, vec![]);
        assert_eq!(
            text_color(&plain.shapes, "Alpha"),
            text_color(&plain.shapes, "Delta")
        );
        bench.cut.borrow_mut().insert(tab_node(alpha));
        let cut = bench.paint(&context, &tree, vec![]);
        assert_ne!(
            text_color(&cut.shapes, "Alpha"),
            text_color(&cut.shapes, "Delta"),
            "the cut row is dimmed"
        );
        bench.cut.borrow_mut().clear();
        let after_copy = bench.paint(&context, &tree, vec![]);
        assert_eq!(
            text_color(&after_copy.shapes, "Alpha"),
            text_color(&after_copy.shapes, "Delta"),
            "after Copy (mark cleared) the row is back to normal"
        );
        // A cut folder is dimmed too.
        bench.cut.borrow_mut().insert(tree_folder());
        let folder = bench.paint(&context, &tree, vec![]);
        assert_ne!(
            text_color(&folder.shapes, "Folder"),
            text_color(&folder.shapes, "Delta")
        );
    }

    /// The tint of the icon painted at height `y` (`None` if none is painted).
    fn icon_tint_at(shapes: &[egui::epaint::ClippedShape], y: f32) -> Option<egui::Color32> {
        shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect)
                if rect.brush.is_some() && (rect.rect.center().y - y).abs() < 4.0 =>
            {
                Some(rect.fill)
            }
            _ => None,
        })
    }

    /// A cut row fades its text **and** its icon; a closed window fades its
    /// text only (#423). Witness: with the icon not tinted for a cut, the two
    /// rows have the same icon tint.
    #[test]
    fn a_cut_row_fades_its_icon_and_a_closed_window_does_not() {
        let (tree, tabs) = tree_with_collapsed_folder();
        let alpha = tabs[0];
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(HashSet::new());
        // Alpha open and cut, Delta closed, nothing else dimmed.
        bench.open.borrow_mut().insert(alpha);
        bench.cut.borrow_mut().insert(tab_node(alpha));
        for _ in 0..4 {
            bench.paint(&context, &tree, vec![]);
        }
        let frame = bench.paint(&context, &tree, vec![]);
        let alpha_y = find_text_center(&frame.shapes, "Alpha").y;
        let delta_y = find_text_center(&frame.shapes, "Delta").y;
        assert_eq!(
            text_color(&frame.shapes, "Alpha"),
            text_color(&frame.shapes, "Delta"),
            "both texts are dimmed"
        );
        let cut_icon = icon_tint_at(&frame.shapes, alpha_y).expect("cut icon painted");
        let closed_icon = icon_tint_at(&frame.shapes, delta_y).expect("closed icon painted");
        assert_eq!(
            closed_icon,
            egui::Color32::WHITE,
            "a closed window keeps its icon"
        );
        assert_ne!(cut_icon, closed_icon, "a cut row fades its icon");
    }

    /// Paste into a closed folder asks for the paste into it and the folder
    /// shows what arrives: painted open on the next frame (#423, P3).
    #[test]
    fn a_paste_into_a_closed_folder_opens_it() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let folder = tree_folder();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |ctx: &egui::Context, events| bench.paint(ctx, &tree, events);
        paint(&context, vec![]);
        let first = paint(&context, vec![]);
        let pos = find_text_center(&first.shapes, "Folder");
        click_at(&context, pos, egui::Modifiers::NONE, paint);
        assert!(!painted(&paint(&context, vec![]), "Beta"), "still closed");
        bench.actions.borrow_mut().clear();
        paint(&context, vec![egui::Event::Paste("data".into())]);
        assert_eq!(
            bench.actions.take(),
            vec![Action::PasteObjects {
                parent: folder,
                text: "data".into()
            }]
        );
        paint(&context, vec![]);
        assert!(
            painted(&paint(&context, vec![]), "Beta"),
            "opened by the paste"
        );
    }

    /// The row that carries the keyboard cursor has the focus outline of
    /// `selection.stroke`, like a list row that has egui's focus;
    /// without panel focus, no outline. Witness: the outline removed from the
    /// painting of rows makes this test fail.
    #[test]
    fn the_keyboard_cursor_row_has_the_focus_outline() {
        let (tree, _tabs) = tree_with_collapsed_folder();
        let context = stokesforge_ui_testkit::context();
        let bench = Bench::new(HashSet::new());
        let outline = |output: &egui::FullOutput| -> usize {
            let stroke = context.global_style().visuals.selection.stroke;
            output
                .shapes
                .iter()
                .filter(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(rect) if rect.stroke == stroke)
                })
                .count()
        };
        bench.paint(&context, &tree, vec![]);
        let first = bench.paint(&context, &tree, vec![]);
        bench
            .selection
            .borrow_mut()
            .insert(PmEntry::Folder(tree_folder()));
        let without_focus = bench.paint(&context, &tree, vec![]);
        assert_eq!(
            outline(&without_focus),
            0,
            "panel without focus: no outline"
        );
        let pos = find_text_center(&first.shapes, "Alpha");
        click_at(&context, pos, egui::Modifiers::NONE, |ctx, events| {
            bench.paint(ctx, &tree, events)
        });
        let with_focus = bench.paint(&context, &tree, vec![]);
        assert_eq!(outline(&with_focus), 1, "a single row, the cursor's");
    }

    /// `neighbour`: bounded visible neighbor; without a cursor ↓ goes to the start and ↑
    /// to the end; empty list, nothing.
    #[test]
    fn the_neighbor_row_is_bounded_and_without_a_cursor_we_start_from_one_end() {
        use stokesforge_widgets::list_row::neighbour;
        let rows = [10, 20, 30];
        assert_eq!(neighbour(&rows, Some(20), 1), Some(30));
        assert_eq!(neighbour(&rows, Some(20), -1), Some(10));
        assert_eq!(
            neighbour(&rows, Some(30), 1),
            Some(30),
            "bounded at the bottom"
        );
        assert_eq!(
            neighbour(&rows, Some(10), -1),
            Some(10),
            "bounded at the top"
        );
        assert_eq!(neighbour(&rows, None, 1), Some(10));
        assert_eq!(neighbour(&rows, None, -1), Some(30));
        assert_eq!(neighbour(&rows, Some(99), 1), Some(10), "invisible cursor");
        assert_eq!(neighbour::<i32>(&[], Some(1), 1), None);
    }

    // -- drag and drop (#425) --

    /// Docs (a folder holding Inner), then Fit2, Fit10 and Zed: created in the
    /// order Zed, Fit10, Fit2 so that the sorted display differs from the model.
    struct DragFixture {
        _session: Session,
        tree: Vec<ProjectTreeNode>,
        docs: NodeId,
        fit2: NodeId,
        fit10: NodeId,
        zed: NodeId,
    }

    fn drag_fixture() -> DragFixture {
        let mut project = Project::new("Drag").unwrap();
        let root = project.root();
        let zed = project.add_note(root, Some("Zed"), "").unwrap();
        let fit10 = project.add_note(root, Some("Fit10"), "").unwrap();
        let fit2 = project.add_note(root, Some("Fit2"), "").unwrap();
        let docs = project.add_folder(root, "Docs").unwrap();
        project.add_note(docs, Some("Inner"), "").unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        DragFixture {
            _session: session,
            tree: state.project_tree(),
            docs,
            fit2,
            fit10,
            zed,
        }
    }

    fn row_rect(output: &egui::FullOutput, name: &str) -> egui::Rect {
        let center = stokesforge_ui_testkit::texts(&output.shapes)
            .iter()
            .find(|t| t.text == name)
            .unwrap_or_else(|| panic!("no row {name}"))
            .center;
        egui::Rect::from_center_size(center, egui::vec2(100.0, 24.0))
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Press on `from`, move to `to`; the button stays down. `t` is the time of the
    /// last frame.
    fn start_drag(
        bench: &Bench,
        context: &egui::Context,
        tree: &[ProjectTreeNode],
        from: egui::Pos2,
        to: egui::Pos2,
        t: f64,
    ) {
        bench.paint_at(
            context,
            tree,
            vec![egui::Event::PointerMoved(from)],
            Some(0.0),
        );
        bench.paint_at(context, tree, vec![pointer(from, true)], Some(0.0));
        bench.paint_at(
            context,
            tree,
            vec![egui::Event::PointerMoved(to)],
            Some(0.0),
        );
        bench.paint_at(context, tree, vec![egui::Event::PointerMoved(to)], Some(t));
    }

    fn release(
        bench: &Bench,
        context: &egui::Context,
        tree: &[ProjectTreeNode],
        at: egui::Pos2,
        t: f64,
    ) {
        bench.paint_at(context, tree, vec![pointer(at, false)], Some(t));
        bench.paint_at(context, tree, vec![], Some(t + 0.01));
    }

    fn moved(bench: &Bench) -> Vec<Action> {
        bench
            .actions
            .borrow()
            .iter()
            .filter(|a| matches!(a, Action::MoveObjects { .. }))
            .cloned()
            .collect()
    }

    #[test]
    fn dragging_a_row_onto_a_folder_asks_for_one_move_inside() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Zed").center();
        let docs = row_rect(&first, "Docs").center();
        start_drag(&bench, &context, &f.tree, from, docs, 0.1);
        release(&bench, &context, &f.tree, docs, 0.2);
        assert_eq!(
            moved(&bench),
            vec![Action::MoveObjects {
                ids: vec![f.zed],
                parent: f.docs,
                place: stokesforge_app_state::tree_drop::MovePlace::Inside,
            }]
        );
        assert_eq!(
            *bench.selection.borrow(),
            HashSet::from([PmEntry::Window(Tab::Note(f.zed))]),
            "an unselected row drags alone and becomes the selection"
        );
        assert!(
            bench.open_requests.borrow().is_empty(),
            "a drag opens nothing"
        );
    }

    #[test]
    fn the_zones_of_a_window_row_insert_before_or_after() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Zed").center();
        let fit10 = row_rect(&first, "Fit10");
        // Upper half of Fit10: before it.
        let upper = fit10.center() - egui::vec2(0.0, 6.0);
        start_drag(&bench, &context, &f.tree, from, upper, 0.1);
        release(&bench, &context, &f.tree, upper, 0.2);
        let actions = moved(&bench);
        assert!(
            matches!(
                actions.as_slice(),
                [Action::MoveObjects { place: stokesforge_app_state::tree_drop::MovePlace::Before(a), parent, .. }]
                    if *a == f.fit10 && *parent == NodeId::from_raw(1)
            ),
            "{actions:?}"
        );
    }

    #[test]
    fn below_the_last_row_a_drop_goes_inside_the_root() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Fit2").center();
        let empty = egui::pos2(from.x, 380.0);
        start_drag(&bench, &context, &f.tree, from, empty, 0.1);
        release(&bench, &context, &f.tree, empty, 0.2);
        assert_eq!(
            moved(&bench),
            vec![Action::MoveObjects {
                ids: vec![f.fit2],
                parent: NodeId::from_raw(1),
                place: stokesforge_app_state::tree_drop::MovePlace::Inside,
            }]
        );
    }

    #[test]
    fn a_selected_row_drags_the_whole_selection() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let selection = HashSet::from([
            PmEntry::Window(Tab::Note(f.fit2)),
            PmEntry::Window(Tab::Note(f.zed)),
        ]);
        let bench = Bench::new(selection.clone());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Zed").center();
        let docs = row_rect(&first, "Docs").center();
        start_drag(&bench, &context, &f.tree, from, docs, 0.1);
        release(&bench, &context, &f.tree, docs, 0.2);
        let actions = moved(&bench);
        let [Action::MoveObjects { ids, .. }] = actions.as_slice() else {
            panic!("{actions:?}")
        };
        assert_eq!(ids, &vec![f.fit2, f.zed], "both rows, in reading order");
        assert_eq!(
            *bench.selection.borrow(),
            selection,
            "the selection is kept"
        );
    }

    #[test]
    fn escape_before_the_release_cancels_the_drag() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Zed").center();
        let docs = row_rect(&first, "Docs").center();
        start_drag(&bench, &context, &f.tree, from, docs, 0.1);
        bench.paint_at(
            &context,
            &f.tree,
            vec![key_with(egui::Key::Escape, egui::Modifiers::NONE)],
            Some(0.15),
        );
        release(&bench, &context, &f.tree, docs, 0.2);
        assert!(moved(&bench).is_empty(), "{:?}", bench.actions.borrow());
    }

    #[test]
    fn a_closed_folder_opens_after_one_second_of_hover_not_half_a_second() {
        let f = drag_fixture();
        let shows_inner = |output: &egui::FullOutput| {
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == "Inner")
        };
        for (hold, opens) in [(0.5, false), (1.2, true)] {
            let context = egui::Context::default();
            let bench = Bench::new(HashSet::new());
            let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
            assert!(!shows_inner(&first), "closed at the start");
            let from = row_rect(&first, "Zed").center();
            let docs = row_rect(&first, "Docs").center();
            start_drag(&bench, &context, &f.tree, from, docs, 0.0);
            let mid = bench.paint_at(&context, &f.tree, vec![], Some(hold));
            let after = bench.paint_at(&context, &f.tree, vec![], Some(hold + 0.05));
            let after = bench
                .paint_at(&context, &f.tree, vec![], Some(hold + 0.1))
                .shapes
                .len()
                .max(after.shapes.len());
            let _ = (mid, after);
            let last = bench.paint_at(&context, &f.tree, vec![], Some(hold + 0.15));
            assert_eq!(shows_inner(&last), opens, "after {hold} s");
        }
    }

    #[test]
    fn a_row_is_not_a_target_for_itself() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let from = row_rect(&first, "Docs").center();
        start_drag(
            &bench,
            &context,
            &f.tree,
            from,
            from + egui::vec2(0.0, 2.0),
            0.1,
        );
        release(&bench, &context, &f.tree, from, 0.2);
        assert!(moved(&bench).is_empty(), "{:?}", bench.actions.borrow());
    }

    /// The tree is sorted (#425): the keyboard walks the rows as they are shown.
    /// Witness: in model order ↓ from Docs would reach Zed.
    #[test]
    fn the_arrows_follow_the_sorted_order() {
        let f = drag_fixture();
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let first = bench.paint_at(&context, &f.tree, vec![], Some(0.0));
        let docs = row_rect(&first, "Docs").center();
        click_at(&context, docs, egui::Modifiers::NONE, |c, e| {
            bench.paint(c, &f.tree, e)
        });
        bench.paint(
            &context,
            &f.tree,
            vec![key_with(egui::Key::ArrowDown, egui::Modifiers::NONE)],
        );
        assert_eq!(
            *bench.selection.borrow(),
            HashSet::from([PmEntry::Window(Tab::Note(f.fit2))]),
            "Docs, then Fit2"
        );
        bench.paint(
            &context,
            &f.tree,
            vec![key_with(egui::Key::ArrowDown, egui::Modifiers::SHIFT)],
        );
        assert_eq!(
            *bench.selection.borrow(),
            HashSet::from([
                PmEntry::Window(Tab::Note(f.fit2)),
                PmEntry::Window(Tab::Note(f.fit10))
            ]),
            "Shift+Down extends to Fit10, not to Zed"
        );
    }

    /// A project of `n` notes at the root, the whole tree painted on the 400 x
    /// 400 bench.
    fn long_tree(n: usize) -> (Session, Vec<ProjectTreeNode>) {
        let mut project = Project::new("Long").unwrap();
        let root = project.root();
        for _ in 0..n {
            project.add_note(root, None, "").unwrap();
        }
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let tree = state.project_tree();
        (session, tree)
    }

    /// #425: a tree taller than the panel still ends with a free strip. Scrolled
    /// to the bottom, a right-click under the last row opens the root menu.
    /// Witness: without the strip (`FREE_STRIP_ROWS` at 0) the last row touches
    /// the bottom edge and the click lands on a row.
    #[test]
    fn a_tree_taller_than_the_panel_keeps_a_strip_for_the_root_menu() {
        let (_session, tree) = long_tree(30);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        paint(&context, Vec::new());
        let wheel = vec![
            egui::Event::PointerMoved(egui::pos2(100.0, 100.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -10_000.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        paint(&context, wheel);
        for _ in 0..3 {
            paint(&context, Vec::new());
        }
        let menu = open_context_menu(&context, egui::pos2(100.0, 395.0), paint);
        assert!(painted(&menu, &tr!("action-add-folder")));
        assert!(painted(&menu, &tr!("action-sort-folder")));
        assert!(
            !painted(&menu, &tr!("action-delete-project-object")),
            "the root menu, not a row's"
        );
    }

    /// The painted texts of the right-click menu of the row `name`.
    fn row_menu(bench: &Bench, tree: &[ProjectTreeNode], name: &str) -> egui::FullOutput {
        let context = egui::Context::default();
        let paint = |context: &egui::Context, events| bench.paint(context, tree, events);
        paint(&context, Vec::new());
        let first = paint(&context, Vec::new());
        let pos = find_text_center(&first.shapes, name);
        open_context_menu(&context, pos, paint)
    }

    fn painted_ctrl_v(output: &egui::FullOutput) -> bool {
        let shortcut =
            egui::Context::default().format_shortcut(&stokesforge_widgets::keys::SHORTCUT_PASTE);
        painted(output, &shortcut)
    }

    /// #425: the row menus carry no *Project Root* submenu (the empty-area menu
    /// reaches the root), and Paste shows its shortcut in every menu. Witness:
    /// restoring the submenu paints its entry; Paste without `shortcut_text`
    /// paints no Ctrl+V.
    #[test]
    fn row_menus_have_no_project_root_and_paste_shows_ctrl_v() {
        let (_session, _book, _graph, tree) = project_manager_fixture();
        let bench = Bench::new(HashSet::new());
        let window = row_menu(&bench, &tree, "Graph1");
        assert!(!painted(&window, "Project Root"));
        assert!(painted(&window, &tr!("action-paste")));
        assert!(painted_ctrl_v(&window), "window menu: Paste Ctrl+V");

        let folder = vec![ProjectTreeNode::Folder {
            id: NodeId::from_raw(7),
            name: "Measurements".into(),
            children: Vec::new(),
        }];
        let bench = Bench::new(HashSet::new());
        let menu = row_menu(&bench, &folder, "Measurements");
        assert!(!painted(&menu, "Project Root"));
        assert!(painted_ctrl_v(&menu), "folder menu: Paste Ctrl+V");
    }

    /// #425: the empty-area root menu shows Paste with its shortcut too.
    #[test]
    fn the_root_menu_shows_paste_with_ctrl_v() {
        let (_session, tree) = long_tree(3);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
        paint(&context, Vec::new());
        let menu = open_context_menu(&context, egui::pos2(100.0, 300.0), paint);
        assert!(painted(&menu, &tr!("action-add-folder")));
        assert!(painted_ctrl_v(&menu));
    }

    /// #425: a click in the empty area clears the selection (right-click too).
    /// Witness: without the clearing the window stays selected.
    #[test]
    fn a_click_in_the_empty_area_clears_the_selection() {
        for secondary in [false, true] {
            let (_session, tree) = long_tree(3);
            let context = egui::Context::default();
            let bench = Bench::new(HashSet::new());
            let paint = |context: &egui::Context, events| bench.paint(context, &tree, events);
            paint(&context, Vec::new());
            let first = paint(&context, Vec::new());
            let ProjectTreeNode::Window { kind, id, .. } = &tree[0] else {
                unreachable!()
            };
            let row = find_text_center(&first.shapes, &tree_name(&tree[0]));
            click_at(&context, row, egui::Modifiers::NONE, paint);
            assert_eq!(bench.selection.borrow().len(), 1, "a row is selected");
            let _ = (kind, id);
            let empty = egui::pos2(100.0, 300.0);
            if secondary {
                open_context_menu(&context, empty, paint);
            } else {
                click_at(&context, empty, egui::Modifiers::NONE, paint);
            }
            assert!(bench.selection.borrow().is_empty());
        }
    }

    fn tree_name(node: &ProjectTreeNode) -> String {
        match node {
            ProjectTreeNode::Folder { name, .. } | ProjectTreeNode::Window { name, .. } => {
                name.clone()
            }
        }
    }

    /// #425: the front window lives in Folder1; a click in the empty area at root
    /// level, then a new workbook: it goes to the root, and following the active
    /// tab does not bring the row back. Cause of the bug: the empty area did not
    /// deselect, so the followed active window stayed the creation folder.
    #[test]
    fn an_empty_click_then_a_new_workbook_goes_to_the_root() {
        let mut project = Project::new("Empty click").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Folder1").unwrap();
        let book = project.add_empty_workbook(folder, None).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let app = RefCell::new(StokesForgeApp::new(state));
        let front = Tab::Book(book);
        let context = stokesforge_ui_testkit::context();
        egui_extras::install_image_loaders(&context);
        let paint = |ctx: &egui::Context, events| {
            stokesforge_ui_testkit::frame_of(ctx, egui::vec2(1400.0, 900.0), events, |ui| {
                let mut app = app.borrow_mut();
                let tree = app.state.project_tree();
                app.follow_project_manager_active_tab(ui.ctx(), Some(front));
                egui::Panel::left("pm_test")
                    .exact_size(260.0)
                    .show(ui, |ui| {
                        let mut interaction = PmInteraction {
                            actions: &mut Vec::new(),
                            root: app.state.tree().root(),
                            open_requests: &mut Vec::new(),
                            selection: &mut app.pm_selection,
                            open: &HashSet::new(),
                            close_requests: &mut Vec::new(),
                            cut: &HashSet::new(),
                            manual: &Default::default(),
                        };
                        project_manager_contents_from_tree(ui, &tree, &mut interaction);
                    });
            })
        };
        paint(&context, vec![]);
        paint(&context, vec![]);
        assert_eq!(app.borrow().pm_selection, windows([front]), "followed");
        click_at(
            &context,
            egui::pos2(100.0, 600.0),
            egui::Modifiers::NONE,
            paint,
        );
        paint(&context, vec![]);
        assert!(app.borrow().pm_selection.is_empty());
        app.borrow_mut()
            .dispatch_action(&context, Action::AddWorkbook);
        let app = app.borrow();
        let tree = app.state.tree();
        let books_at_root = tree
            .children(root)
            .unwrap()
            .iter()
            .filter(|id| !tree.node(**id).unwrap().kind().is_folder())
            .count();
        assert_eq!(books_at_root, 1, "the new workbook is at the root");
        assert_eq!(tree.children(folder).unwrap().len(), 1, "Folder1 unchanged");
    }

    /// #664: Add Note in a selected folder opens the new note's window and
    /// shows it in the opened folder. Witnesses: without the open branch no
    /// tab; without `creates_note` in the reveal condition the name is not painted.
    #[test]
    fn a_new_note_opens_its_window_and_the_folder_shows_it() {
        let mut project = Project::new("Reveal").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Measurements").unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &app.state.project_tree(), Vec::new());
        app.pm_selection = [PmEntry::Folder(folder)].into_iter().collect();
        app.dispatch_action(&context, Action::AddNote);
        let note = app
            .state
            .tree()
            .children(folder)
            .unwrap()
            .last()
            .copied()
            .expect("the note is in the folder");
        assert_eq!(app.floating_tabs.last().copied(), Some(Tab::Note(note)));
        let name = app.state.tree().node(note).unwrap().name().to_string();
        assert_eq!(name, "Note1");
        let tree = app.state.project_tree();
        bench.paint(&context, &tree, Vec::new());
        let output = bench.paint(&context, &tree, Vec::new());
        assert!(
            painted(&output, &name),
            "{name} is shown in the open folder"
        );
    }

    /// #425: after a new window is created from the File menu or the toolbar,
    /// the folder of the selection is painted open and shows it. Witness: without
    /// the reveal request the folder stays collapsed.
    #[test]
    fn the_folder_that_received_a_new_window_is_painted_open() {
        let mut project = Project::new("Reveal").unwrap();
        let root = project.root();
        let folder = project.add_folder(root, "Measurements").unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let context = egui::Context::default();
        let bench = Bench::new(HashSet::new());
        bench.paint(&context, &app.state.project_tree(), Vec::new());
        app.pm_selection = [PmEntry::Folder(folder)].into_iter().collect();
        app.dispatch_action(&context, Action::AddGraph);
        let tree = app.state.project_tree();
        let new_graph = app
            .state
            .tree()
            .children(folder)
            .unwrap()
            .last()
            .copied()
            .expect("the graph is in the folder");
        let name = app.state.tree().node(new_graph).unwrap().name().to_string();
        bench.paint(&context, &tree, Vec::new());
        let output = bench.paint(&context, &tree, Vec::new());
        assert!(
            painted(&output, &name),
            "{name} is shown in the open folder"
        );
    }
}
