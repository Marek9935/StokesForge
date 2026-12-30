# Application: Project Manager and Object Manager

Continuation of the table of contents [`README.md`](README.md). Contents: Project Manager and windows by content, graph pasted between projects, Object Manager.

### Project Manager and windows by content

The context menu of windows (flat) and the *Edit* › Selection menu offer
Copy, Paste, Rename, Duplicate and Delete (#105); a folder offers
Add Folder, Paste, Rename (in place) and Delete (#157), and its Copy and
Duplicate are disabled (see below). A click selects and opens the object; Ctrl
toggles a target without opening it, Shift selects a range in tree order,
including the windows of collapsed folders (#327).

**Selectable folders (#170, point 4).** The Project Manager selection
is a set of `PmEntry` entries (`app/project_manager.rs`): a folder or
a window (its `Tab`). A folder is painted like a window
(`list_row`: pale background, accent rule, hover). A click **only selects** it (#423:
it neither expands nor opens anything; `open_requests` stays reserved for
windows); the triangle, the double-click (exactly one toggle), Enter and → / ←
expand and collapse it, and a paste into it expands it to show what arrived
(`PmMemory::reveal`). There is no slow-click rename: F2 or the menu. Delete and F2 act
on it (one history entry, `DeleteObjects` / `RenameObjects`). Paste
follows the same place rule as a new window (#425, `paste_parent` asks
`creation_folder_by`): one folder selected, **into** it; one window, into its
folder; nothing or several rows, the root. A deleted folder leaves the selection. **Copy and
Duplicate work on a folder (#391)**: the whole subtree is copied in one history
entry, **what is inside the copy reads the copy** (a graph plots the copied
workbook, a formula the copied sheet, a calculation or a transposed sheet the
copied columns) and the rest keeps reading the original. The same rule covers every window of one gesture, not only one subtree (#391, S1): Book1 and Graph1 selected together give a copied Graph1 that plots the copied Book1. Duplicate puts the
copy beside the original; Ctrl+V with the copied folder itself selected also
pastes beside it (`AppState::paste_objects`), with another folder selected
inside that folder.
**New windows go into the selected folder (#425).** Add Workbook, Add Graph and Add Note (#664: one empty note, opened at once)
(File menu, File bar, shortcut) create in the folder given by
`stokesforge_app_state::creation_folder::creation_folder` over the Project
Manager selection: one folder, inside it; one window, in its folder; nothing or
several rows, the root. The shell hands the selected nodes to the state
(`AppState::set_project_manager_selection`, in `dispatch_action`) and reveals the
folder afterwards (`project_manager::reveal_folder`). The Import and Import from
Origin windows open on the same folder (#537): their Folder field defaults to
`AppState::creation_folder` and can be changed (`ImportFolder`, see
`project-and-import.md`). *Plot* from columns keeps its own destination. A new window takes its
place in an automatic folder and goes to the end of a manual one. The empty
area under the last row (always at least two rows tall) gives the root's menu
(`root_entries`), and a click or right-click there clears the selection (the
creation folder comes from the selection only; following the active tab
re-selects a row only when the active tab changes).

**Keyboard (#170, point 6, S-K9).** With the panel focused, Up and Down move the
selection from one visible row to the next (`PmMemory::visible`, collected during
painting; `order`, which keeps collapsed folders, is used only for Shift ranges),
Enter opens the selected windows and toggles the folders. Shift+Up / Shift+Down
extend the selection from the anchor (`PmMemory::lead` is the moving end; same
range rule as the Shift-click, over `order`); Right expands a closed folder then
goes to its first child, Left collapses an open folder, otherwise goes to the
parent (`PmMemory::parents`, `open_folders`), nothing at the root level. The
cursor row (the lead, else the anchor of the last gesture) is selected, so it
shows the accent strip and no focus outline; the area scrolls to it. The keys
are read and consumed by `list_row::read_tree_navigation` (Alt+Down first,
without effect; the Object Manager keeps `read_navigation`, which also swallows
Shift+arrow) before a workbook grid; the detached window has its
own memory per viewport. The Object Manager follows the same contract
(`object_manager_contents`): Up and Down select the neighbouring visible series,
group or object, Enter asks for its Properties; Ctrl+Up/Down stays "move the
series".

**Cut and Paste move (#423).** Ctrl+X and the menu's Cut (first of the clipboard
section) run `Action::CutObjects`: a copy to the system clipboard plus a mark in
`AppState` (`cut_objects()`, painted dimmed through `PmInteraction::cut`). A
Paste of that very text (same origin and epoch) into this project runs
`move_objects` (one `MoveObjects` history entry, nodes keep their `NodeId`) and
clears the mark; Copy, a new Cut, a project change or the deletion of the nodes
also clear or filter it, and a text from elsewhere (another project, an outside
copy) pastes as a copy. Provisional edge cases, all in
`AppState::paste_cut_objects`: the cut folder itself selected moves nothing; a
destination inside a cut folder, or a name already taken there, is refused
whole with `error-move-into-itself` / `error-move-name-taken`; after a move the
consumed text is remembered (`consumed_cut`): a cut pastes once, a second Ctrl+V of
that text does nothing, until a Copy or a Cut replaces it; a cut row is painted
with its label and its icon faded (`list_row`'s `cut` flag), unlike a closed window,
which fades its label only. Drag and drop
to move: #425.

**Drag and drop, and the order of a folder (#425).** `app/project_dnd.rs` holds the payload (`PmDrag`, a type of its own, distinct from the Object Manager's `RowDrag`), the target under the pointer (from the row rectangles painted this frame, `PmMemory::rects`) and the feedback (the folder highlight and the insertion line use the theme's drop colours, the cursor goes through `cursors`); the decisions are pure in `stokesforge-app-state/src/tree_drop.rs` (`drop_target`, `hover_opens_folder`, `final_order`, `plan_moves`). The row senses a drag (`list_row_cuttable`, the Project Manager only). The drop asks for `Action::MoveObjects { ids, parent, place }` with `MovePlace::{Inside, Before(anchor), AtEnd}`; the checks are those of the paste of a cut and live in one function, `AppState::check_move_into`. `Inside` appends and leaves the order mode alone. An insertion is one `MacroKind::MoveObjects` group: `Command::SetFolderOrder { manual: true }` when the folder was automatic, then the fewest `Command::Move`s (`plan_moves`, longest run kept in place) that make the model order the displayed order with the rows inserted; one Ctrl+Z gives back both. A drop that changes nothing sends nothing. **Order**: `Tree::displayed_children` (`manual_order` set, carried by the tree) sorts an automatic folder (folders first, then `natural_cmp`, ties by identifier) and shows a manual one in model order; `AppState::project_tree` uses it, so the keyboard order, the Shift range and the detached window (which paints the same shared tree) follow. New objects and Paste still append to the model end: they show last in a manual folder and in their sorted place in an automatic one. `Action::SortFolder` (right-click on a folder, or on the empty area for the root; greyed with its reason when already automatic) sends `SetFolderOrder { manual: false }` and does not touch the model order. Copy + Paste and Duplicate of a manual folder keep the manual order: `NodeCopy::manual_folders` (captured from the tree, carried by the clipboard text), then `insert_object_copies` sends `SetFolderOrder { manual: true }` for the new folders inside the paste macro; automatic folders stay automatic. The flag is not read by any formula (invariant 11). The empty area under the last row is also the root's right-click (Add Folder · Paste ─ Sort).

F2, Ctrl+D, Ctrl+C, Ctrl+X, Ctrl+V and Delete apply to this selection when the
Project Manager has focus, also in a detached window. Multiple renames
input the names one after another, then commit a single undoable entry;
Esc abandons the whole set. The field is committed by Enter or by losing focus.
Open and Close are in the context menu of an entry and act on
the whole selection: Open opens or activates (like a click), Close closes by the
same path as the cross (floating and detached windows). A closed window
is dimmed in the tree; a click on its row opens it. The tree starts directly under the panel header,
with no counter banner or intermediate buttons.

The selection uses the rounded shape of the buttons, with no rectangular background
added around the entries (#144), also in the detached Project Manager.

The single selection follows changes of the active content window (#146),
whether it is floating, maximized or detached. A multiple selection is
kept during passive changes and remains the target of the panel actions.
A single click on an entry, or a click in a workspace window
(floating or maximized), replaces the multiple selection with the targeted window
and re-enables following (#154), even if that window is already active. Hovering,
a click on empty space and panels covering the content do not replace it.
When the active window takes over the selection, it also becomes the anchor of
Shift-click in the fixed and detached panel: the next range therefore starts from
this window, and not from the last entry clicked in the Project Manager.
`follow_project_manager_active_tab` ensures passive following before the menus;
`window_stack` handles the explicit click and asks the detached Project
Manager to republish.

Names are unique in the parent folder. A pasted copy keeps its name when
the destination does not hold it (#423); otherwise it gets the first free
suffix "copy N" / "copie N" after its base name (a copy suffix of the
original, English or current language, is dropped first, so duplicating
"Folder copy 1" gives "Folder copy 2", never "Folder copy 1 copy 1"; "Graph10"
keeps its digits). Copies get new identifiers for their whole
descendants. A graph copied within its project keeps its references to the
original columns. A duplicated workbook keeps its open or closed state;
the graphs that use it are not duplicated. Delete closes the floating
and detached windows; undo restores the objects without reopening the windows.
Nothing asks for confirmation (a single Ctrl+Z gives everything back, #229); the message
names the remaining graphs that used the data.

Copy captures the content at the time of the gesture, then writes it to the system
clipboard; paste reads that, without rereading the source objects. Workbooks,
notes and matrices transfer between projects and between processes; graphs
between projects carry their columns in a hidden workbook (#107).
Paste in a folder's menu places the copies there. The grid refuses this object transport instead of
turning it into cells. `Action::MoveObjects` moves rows between folders in a single undoable group (Cut + Paste, and the drag below).



The Project Manager shows the project tree **stopped** at `Workbook`,
`Graph`, `Matrix`, `Note`: these four kinds are the clickable leaves of
this panel, never expanded further (no descent into the sheets
of a workbook, no descent into the content of a graph); folders
are expandable nodes, following the real hierarchy of the tree.
`AppState::project_tree` builds this view by generalizing the principle already
set by `AppState::graphs`/`AppState::sheets` (query the snapshot, never
duplicate access to the tree) rather than reinventing it: it returns
a light structure (`ProjectTreeNode`, folders and typed windows with their
`NodeId` and name), with no dependency on egui.

Clicking a window opens or focuses it, for the four kinds:

- **`Tab::Book`** replaces the old single global `Tab::Grid`: one window
  per open workbook, with an internal sub-navigation between its sheets
  (`AppState::worksheets_of`, `AppState::selected_sheet_in` — a
  `Workbook -> Worksheet` map rather than a single global selection, so that
  two workbooks open at the same time never interfere with each
  other). The grid itself (virtualization, a single editable cell at a
  time, `MISSING_TEXT_DISPLAY`…) is unchanged in principle; it is
  only scoped to "the sheet currently chosen in this workbook"
  rather than to a global selection — `AppState::visible_columns` and
  `AppState::row_count` now take an explicit sheet `NodeId`.
- **`Tab::Note`** is truly editable: `stokesforge-core` already exposes the text
  of a note (`NodeKind::Note::text`) and an undoable command
  (`Command::SetNoteText`). The editor follows the same deferred input
  principle as a grid cell (`AppState::NoteEdit`, symmetric to
  `CellEdit`: the buffer reaches the model only when focus is lost).
- **`Tab::ScriptSettings`** (#548) is the twin of the note for the TOML a script
  reads: `AppState::SettingsEdit` holds the Text tab's buffer (committed on focus
  loss and by a save), `AppState::settings_view` parses the stored text once per
  revision for the Form tab, and a form edit is `Action::ChangeScriptSettings`
  (core rewrites one value, every other byte stays). See `docs/windows.md`.
- **`Tab::Matrix`** is a **documented placeholder**: the window opens and
  is focused like the other three, but shows only an explicit message
  — `stokesforge-core::NodeKind::Matrix` has no content to edit today, and
  the full matrix editor is explicitly out of scope for this
  task.

### Data of a graph pasted between projects (#107)

The Copy gesture also freezes the X, Y, X error and Y error columns referenced
by all series and all panels. A paste into another project
creates a separate hidden workbook per graph and per paste, without merging;
the source sheets are kept with distinct names if necessary.
Unused columns are not carried over. Computed columns
carry their frozen results, without their formula: the new layout
of the columns and the omitted dependencies must not recalculate these values. A paste into the same
project keeps its original references and creates no workbook.

Graph › Show Data, also in the right-click menu of the
graph, reveals and opens the referenced workbooks. Hiding the embedded
data is persisted workbook metadata, distinct from the hidden
windows of the interface; the reveal is undoable. A whole paste
is undone in one gesture. A reference that is already broken stays broken, even if the
destination has a column with the same identifier.

The clipboard text is limited to 64 MiB (hexadecimal included); the
serializer stops before the overflow and the error is shown without
replacing the clipboard. Pasting a transport that is too large is refused.


## Object Manager (#81–85)

The Object Manager panel shows the tree of the
active graph: layers (`PlotSpec::panels`) › plot group ›
series (the graph itself has no row, which would only cost a level of
indentation, #760), as well as the rare objects, free texts and graphic objects
(rectangle, ellipse, line, arrow), when there are any. The **linked
texts** are listed apart from them (#738): one "Graph Title" row, first row of
the tree, level with the layers, and under each layer a "Titles and Legend" category
(`VisibilityTarget::Titles`, `LayerRow::titles`), after "Axes" and before
"Objects", with a checkbox per row and on its header (the header is not
selectable), collapsed by default. The rows are one selection kind across layers (#732, `ObjectRef::Text`): Ctrl and Shift build a set, Delete and Hide hide it, Reset Position puts back its moved members, each in one history entry. `object_manager::linked_texts` gives the rows
and their order: layer title, axis titles (the sides of `axis_sides`, named where
the axis is drawn), legend, colour bar. A title is listed when its text is not
empty, the legend when the layer has a series, the colour bar when it is set;
hidden ones are listed, unticked. A row is labelled by its role, its text is the
tooltip. A click selects the text in the figure, Delete hides it and keeps its
text, also while its category is collapsed or the titles are not listed. While listed, they count in the
checkbox of their layer and of the graph, and follow it. It has its toggle "Show Titles and
Legend" (`show_titles`, `Action::SetObjectManagerShowTitles`, listed by default).
The group "Objects" lists only free objects, is collapsed by default and
disappears when it is empty. "Objects" has its toggle "Show Objects" (`show_objects`, listed by default); when unchecked, its objects do not count in the parent checkboxes. The **axes** (#111, #147) follow the same
pattern with their own toggle, "Show Axes"
(`Action::SetObjectManagerShowScales`, preference `object_manager_show_scales`,
same View submenu and in the background menu): not listed by default, they
add under each layer, after the plot group, an "Axes" group
(`VisibilityTarget::Axes`, `LayerRow::axes`) that gathers one row per axis — the
axes the figure draws: bottom, left, right and top, the last two
being, on an ordinary layer, **mirror axes** (#176) — with
a single checkbox that controls `AxisSpec::visible` (axis line, ticks and
labels at once; the title keeps its `title_visible`); for the top, and the right
when no series is attached to it, it controls `AxisSpec::mirror`
(`AxisRef::is_mirror`), and is disabled when an overlaid layer of the checkbox
occupies this side (`AxisRef::blocked`). The checkbox of the
"Axes" group controls its axes and stays mixed as long as a mirror is unchecked; its
Properties open the axis page (Top and Right axes: `mirror_axis_editor`,
"Show mirror axis" on Axis; "Show
ticks", their direction, the subticks and the "Advanced" block of the
tick marks on Ticks; "Show tick labels" on Labels; no title or axis color). **Closed frame** (#344):
`compose::frame_closed` / `set_frame_closed` (which count a right axis layer of
the cell as holding the right side, #769), `Action::SetClosedFrame`, history
pattern `PlotEditKind::ClosedFrame` (**one** undoable entry) still
exist, but **no interface command** triggers them any more (neither the
layer menu, nor the Axes page: an axis is set by itself, mirrors
included). State update only: removing the action and its history
pattern is deferred (É5, `state.rs`). `set_frame_closed` sets the top, and the
right as long as no series is attached to it, as a mirror without numbers and copies
**once** the presence, direction and subticks of the bottom and left ticks; it has
no effect on an overlaid layer. An **overlaid layer** (#171)
lists only the axes it displays (`object_manager::axis_sides`): its X axis
named "Top Axis" if `x_top`, its Y axis named "Right Axis" if `y_right`,
each controlling the `AxisSpec` `bottom` / `left` that carries it; its dead
`right` / `top` rows do not exist. Which layer holds which side of the cell (the
mirror "blocked" by an overlay, the name where the axis is drawn) is the rule of
`stokesforge_app_state::cell_sides`, the same one that greys the axis rows of the tree of
Graph Properties (#396, #686). The group is **collapsed by
default** (#138): a click on its arrow expands the axis rows, without touching
the model. The checkbox of the
layer counts only the **listed children** (#173), gathered in `Shown`:
the axes without "Show Axes"; an unlisted child keeps its state. When axes are listed, they count
(layer mixed if a mirror is unchecked); the checkbox of the plot
group has only its series (`VisibilityTarget::contents_shown`,
`visibility_shown`, `set_shown`). Activating a toggle recalculates the parents. `Action::SetPlotVisibility` reads the toggle from the state. The panel is resizable on the right;
its Detach button opens a system window, Reattach puts it back on the right. It is
visible by default; the chosen opening or closing is remembered in
`preferences.json`, outside the project and the history.

The view settings (#139) are grouped in **View › Object Manager**,
also available flat in the right-click menu on the background (#152), even with no
active graph. The three filters are at the first level; **Expand by
Default** sets graph, layers, plot groups, axes, titles and legend, and objects. Objects
are grouped by graph or layer, without changing their visibility.
The menu is disabled when the panel is closed. **Reset** restores the hidden
filters, the collapsed axes and the other expanded groups; the collapses already
chosen stay free and are kept. The initial values apply
only to groups without egui state, never to a group already painted or manipulated.
Preferences › Display › Object Manager (#148) shows the same lists, the six
defaults and Reset, through the same actions (no second source). The panel is always
shown: there is no "show at startup" setting, folding it is enough.
`preferences::ObjectManagerSettings` is the single table of defaults; the
settings go to `preferences.json`, outside `.stf` and history. The old
fields of the two filters are still read and written for compatibility.
`object_manager_settings_menu` and `object_manager_contents` also serve the
detached viewport; a change of settings wakes it even if the
project and the selection have not changed.

Each series keeps its column-derived name and its legend sample
(line, color, thickness, marker or bar). The parent checkboxes change
their contents together; the group controls only the series. An indeterminate checkbox
signals partial visibility. Hiding keeps data,
style, text, position and rank; a hidden series leaves the plot, the legend
and the automatic bounds. The checkboxes of the graph and of the layer always control the full content,
hidden texts included. Titles have their own `title_visible`:
hiding an axis title leaves the axis in place. A toggle writes a single
`EditPlotSpec` command, with the history pattern `PlotEditKind::Visibility`.

Clicking a content item in the tree or on the plot synchronizes the selection, in
bold in the tree; the series is highlighted on the figure. A hidden item
stays selectable in the tree. The object format part of the `Tools` bar sets the line
of a series or of an object; the text part sets the selected text. The
panel and these bars also follow a detached graph window.

The right-click in the tree or on the figure and Graph › Selection share
the same menu (`object_node_menu`, #152): Show Data (curve),
Rename (F2), Move Up/Down (Ctrl+Up/Down), Show/Hide,
Delete (Delete) and Properties… last, depending on the target. A single click on a row, or on a layer, group or axes header, gives
keyboard focus to the panel (left or right click): F2, Ctrl+arrows and Delete act from this click,
without a prior drag (#126, #726). A click on a layer, group or axes header, or on an axis row, also clears
the selection in the figure (the layer becomes active, nothing else is selected), so Delete
removes that layer and Enter, F2 and Ctrl+arrows no longer act on the object selected before. The header is then shown
selected like a curve row (list-row background, accent strip, bold): the node chosen last lives in
`GraphView` (`TreeNode`, `choose_tree_node`, `chosen_tree_node`, hidden while an object or a text is selected, cleared by
`follow_selection` and `remap_layers`), read by the Object Manager through `selected_tree_target` and never by
`selected_manager_target` (#737). Every pointer gesture in the figure ends on `GraphView::show_active_layer` (end of `handle_navigation`, layout mode included, and the layer badges): the node is the active layer, or none while an object or a text is selected. A plain Pointer click on an axis chooses its row instead (`clicked_axis`, outside layout mode). A folded node holding a selected row is painted as selected without being the lead (`ObjectManagerPaint::stand_in`, read from the model and the folding at paint time, no state), once its body is no longer painted. A selected title that is not listed (Show Titles and Legend off) lights its layer (`LayerRow::title_selected`), the graph title nothing (#738, #760); it keeps the Delete key without a row (`ObjectTree::linked_selection`). The keyboard target is a visible row only: with the lead of a multi-selection folded away it has none. The figure's context menu then chooses an axis row, kept only if nothing is selected (`drop_node_under_selection`). The figure's Delete reads only texts and shapes, never a layer. The colored line and the name of the series offer
the same gestures (selection, right-click, double-click and drag, #151).
F2 on a group selected in the figure opens the editor of its name in the figure (on the legend), tree hidden or collapsed included (#206).
Deleting a series deletes no data column and none of the other
curves; Undo/Redo restores its place and its settings. A click elsewhere
gives this focus back.

The menu of a curve and of a series group has the tick **Show in Legend** (#757,
`show_in_legend_entry`, also painted on a legend entry, where it takes the whole
selection when the line's curve is in it): one
`Action::SetSeriesLegendShown` over the selected curves, or the members of the
selected groups; the menu stays open. No Object Manager row marks a curve left
out of the legend.

Drag and drop of a series changes its rank in the group of its layer, with a before/after marker on the targeted
row; a drop on another layer is refused. The release sends a
single action. The selection follows the moved content, also after
Undo/Redo, and a deletion shifts the addresses of the selected neighbours.

The properties choose the exact series and layer, even hidden; the
layer selector is shared by the pages of the window; it is disabled, with
a tooltip, on "Graph" and "Theme", which apply to the whole graph (#180). A free text
reuses its in-place editor. A graphic object opens a draft of
properties (coordinates, line, fill): confirming sends an action,
Cancel changes nothing. Parents have their properties and their visibility;
deletion applies to the leaves, and renaming to the series.

`object_manager.rs` carries the projection, the visibility and the
reordering rules; `app/object_manager_ui.rs` (#121) paints the shared
docked/floating content (`object_manager_contents`, menus, checkboxes, drag, shortcuts)
and carries the selection glue to `GraphView` (`select_manager_target`,
`selected_manager_target`); what it asks of the view goes up as
`ObjectManagerRequest`, executed after painting by
`StokesForgeApp::run_object_manager_request` (same module, #122, which also carries
the `object_manager_panel` panel) — the "Graph › Selection" menu goes through the same path. Mutation decisions stay in
`AppState::dispatch`, with the session commands.
