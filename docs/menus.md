# Menus and right-clicks: the grammar (#152, #155)

The **single** source of the rules that organize the menu-bar menus and the
right-clicks. A new entry goes into a section of this grammar; a menu that
violates it is reported against this page. The *how* (building block, shared
paints) is in `crates/stokesforge-widgets/src/menu_sections.rs`
and `docs/application/menus-and-toolbars.md` (§ Themed menus (#114)); the terms and capitalization
are in `docs/ui-texts.md`.

## The principle: content and envelope

A submenu that **bears the name of the target** (*Selection*, *Sheet*,
*Columns*, *Text*, *Objects*) is useful in the menu bar, which must say what it
acts on, and one level too many in the right-click, which has already pointed
at the target. The shared paints (`object_menu`, `object_node_menu`,
`object_manager_settings_contents`, `columns_menu_contents` /
`column_type_role_menus` / `plot_menu`, `graph_properties_menu`) therefore paint
**the content**; the top menu wraps it in its submenu, the right-click shows it
flat. There is no second path: only the packaging changes.
**An object has a single menu** (`object_node_menu`), whether it is pointed at
in the figure or in the Object Manager; Graph › Selection wraps it. The figure's right-click and Graph › Selection paint the same menu as the Object Manager minus the entries that are the Object Manager's own: today only **Group** (#720, the user's decision: the graph and the Object Manager are two places, each with its own way, so the graph need not offer everything the Object Manager does). The seam is the `MenuSurface` argument of `object_node_menu`, not a second menu body.

## Canonical order of sections

An empty section disappears with its separators.

1. **Main action** of the target: Show Data, Edit Text, Open / Close of a window…
2. **Create / insert**: Add Text, Insert Object ▸, Add Column, Add Sheet, Plot ▸.
3. **Clipboard**, a single group: Cut, Copy and variants, Paste and variants.
4. **Organize**: Rename, Duplicate, Move Up / Down, Bring to Front…, Hide (graph objects), Move ▸ (columns), Type ▸, Role ▸.
5. **Delete**: Clear, Delete…
6. **Output**: Export ▸.
7. **Properties…**, always last, a direct action that opens the existing window
   on the target's page. No exception: in the Graph menu, **Update Base** (#634)
   sits in its own section just before Properties, greyed while the graph's
   stored defaults are the current ones.

## Rules

- **Separators**: a thin line between two present sections, never at the start,
  at the end or doubled. It is placed **only** by `MenuSections::section(ui,
  présente, contenu)`; the caller says whether the section exists for the
  target, the line follows. Guard `no_raw_separator_in_a_menu` (`tests/guards.rs`),
  with no exemption: no `ui.separator()` in a menu.
- **Clicks (#764)**: a menu has no dead zone. Entries touch each other; the only
  strip without one is the 3 px rule between two sections. Only an **action
  entry** closes the menu (the whole chain): a checkbox, a greyed entry, a
  header, a rule or the margin leave it open, and so does a right-click on the
  menu. A click elsewhere or Escape closes it. A right-click **beside** an open
  menu moves it there at once, with the content of that point. All of this is
  `menu_sections.rs`: `context_menu` for a right-click menu, `menu_button` for a
  submenu or a menu button, `drop_down` for the menu of a button with a caret
  (`caret_button`, which looks pressed and turns its caret over while its menu
  is open), `MenuEntry` for
  an action entry or a row of a list, `menu_config` for
  the menu bar (guard `menus_go_through_the_helper`, which refuses a menu built
  by hand but does not see a caret button opened by something else than
  `drop_down`); an entry that acts calls
  `ui.close()` itself. A popup of a modal window is its sublayer
  (`keep_above`), else it can stay behind the window. The **highlight is not the click zone**: it is 18 px tall,
  centred in a row of 22 px, so that it does not look heavy.
  Known limit: with three levels open (`Layout ▸ Align ▸`), a click on the root
  menu's margin or on its `Layout` row still closes everything.
- **Submenu** only for an exclusive choice (Type, Role, plot type)
  or at least **3** secondary entries of the same family. Never 1 entry;
  2 entries go flat. Important or frequent actions are direct.
- **Exclusive choice** (S-C3, #227): a **lone check mark** in front of the
  current option, never a radio button nor the background of a selected button;
  it is painted by `menu_sections::menu_choice`. Check boxes stay for display
  toggles.
- **Depth 2**: the menu and one submenu. In the right-click this is strict;
  in the bar, the top menu counts as the menu. Accepted exceptions, all of them
  the envelope of a shared content that keeps its depth 2 in the right-click:
  View › Object Manager › Expand by Default, and Workbook › Columns › Move ▸ /
  Type ▸ / Role ▸ (three levels in the bar: Workbook, Columns, the
  submenu; #319 for Move ▸). **Layout (#398)** is the other exception, in the
  right-click: the background of a figure offers `Layout ▸` with the same content
  as the bar's Layout menu, so `Layout ▸ Align ▸ Left` and `Layout ▸ New Layer
  Beside ▸ Right` are three levels (flattening them would have split a family of
  entries between the bar and the right-click; one more exception was chosen).
  `New Axis Layer ▸` (#662), next to it, is two levels: no exception.
- **Absent or disabled**: not applicable to this target → **absent** (Show Data
  outside a curve); relevant but temporarily
  impossible → **disabled with a `.disabled` tooltip** that says why.
- **Target**: a right-click outside the selection replaces it with the element
  pointed at (a curve right-clicked is selected); inside it, it acts
  on the whole selection.
- **Labels**: bare verbs ("Copy", "Rename", "Delete"). The greyed header
  that names the target (`PlotTarget::label`) is **reserved to the graph**,
  where the target is not obvious.
- **Shortcut** displayed on the right as soon as one exists, always through
  `format_shortcut` of a `SHORTCUT_*` constant, never hard-coded.
- **No icon** in the menus.
- **Undo / Redo absent from the right-clicks**: Edit and the keyboard only.
- **Background of a panel**: its settings at the first level, without a
  "Settings ▸" envelope.
- **Nothing is reachable only by right-click**: every entry has its
  equivalent in the menu bar, a shortcut or a toolbar.
  **Accepted exception (#326)**: *Add Folder* in the right-click of a folder
  creates *in* that folder, a destination that File ▸ New ▸ Add Folder and the
  button of the File bar (which create at the root, like Add Workbook, Add
  Graph and Add Note) cannot target. Creating in a subfolder goes only through the
  right-click.
- **Detached windows**: same paints, same targets; the actions
  go up to the root like the others.

## File menu in the window of an edited object (#577)

While the window edits an object of another program's document, **Save** reads « Update in <document> » (« Update Document » without a name), **New ▸ New Project** and **Open…** are greyed, the reason in their tooltip. The toolbar buttons follow. After the document is closed the usual entries come back.

## Run Script File (#552)## Run Script File (#552)

- **File ▸ Run Script File…** sits at the end of the section of Open · Save ·
  Save As (the main actions on the project's files; the canonical order has no
  section for running, and a section of one entry would only add a line). It
  opens the file picker (filters `.py` and `.pyst`, starting in the folder of
  the last file run of the session, else the Import default), then runs the file
  like the console's **Run File…** and shows the console. Greyed out with the
  reason of the console's Run while a script runs or without Python.

## Script Settings (#548)

- **File ▸ New ▸ Add Script Settings** adds the object in the creation folder (like
  Add Workbook) with a commented example, and opens its window.
- **File ▸ Import ▸ Script Settings…** reads a `.toml` file (a file that is not
  exact TOML creates nothing and the status bar says the line). Dropping a `.toml`
  file on the main window does the same.
- **Right-click on the object in the Project Manager**: Open · Close ─ Cut ·
  Copy · Paste ─ Rename · Duplicate ─ Delete ─ Export… (writes the stored text,
  byte for byte). This is the canonical order: *Export…* is Output, after
  Delete.

## Tree by surface

### Graph (greyed header = target)

| Target | Menu |
|---|---|
| Background, plot area | Add Text · Insert Object ▸ (Rectangle, Ellipse, Line, Arrow, placed at the clicked point at the default size) ─ **Copy Theme · Paste Theme · Apply Theme…** (#541, one section; Paste greyed « Copy a theme first » while nothing is copied) ─ Export ▸ (Export Graph…, Copy Graph, Copy Graph with Data (#576, greyed when only PDF is copied)) ─ Properties… |
| Layer (#398), blank of the figure or plot area | `Layout ▸` (below) · **New Axis Layer ▸** (#662: Top X (Linked Y), Right Y (Linked X), Top X, Right Y; on the layer under the click, greyed at four overlays), one section, after the theme section and before Export ▸ |
| Layer node of the Object Manager (#398) | its own Bring to Front · Send to Back (Free only, grayed out with a reason when already in front / at the back), **Show in Legend** ☑ for all the curves of the layer when it has any (ticked only if all are listed, one history entry, #775) and Delete |
| Curve | Show Data (the workbook of **this** curve) ─ Rename · Move Up · Move Down · Show in Legend ☑ · Hide ─ Delete ─ Properties… |
| Title, axis title | Edit Text · Reset Position ─ Hide (Del) ─ Properties… (inside a set of titles and legends, #732: Reset Position and Hide act on the whole set, in one entry each) |
| Legend entry | Edit Text · Reset Position ─ Show in Legend ☑ · Hide Legend ─ Properties… (Reset Position and Hide Legend act on the whole legend, #746; Show in Legend on the line's curve, or on every selected curve when it is one of them, #757; the line of a curve on a right axis layer has the same menu, the legend entries acting on the legend that shows it, #771; on a line that merges curves of several plots, Show in Legend acts on all of them, #775) |
| Legend | Reset Position ─ Hide (Del) ─ Properties… |
| Axis | Hide ─ Properties… |
| Free text | Edit Text ─ Move with Data ☑ · Hide ─ Delete ─ Properties… |
| Object | Bring to Front · Send to Back · Move with Data ☑ · Hide ─ Delete ─ Properties… |

Reset Zoom is not in the right-click: it stays in the toolbar, the Graph menu
and the double-click. Export ▸ is only on the
background and the plot area, never on an object (consistent with Ctrl+C, which
copies the figure only with no selection, #149).

### Object Manager

| Target | Menu |
|---|---|
| Node | the menu of the figure's object (`object_node_menu`), which acts on the selection when the row is inside a selection of several (#705; a right click inside it keeps it and makes that object the lead, a right click outside replaces it): for curves Show Data, Analysis, Move Up/Down (as a block), Hide/Show (the clicked curve's state for all) and Delete take every selected curve; Group (`Action::GroupSeries`, #720; Object Manager only, not on the figure's right-click nor under Graph › Selection) gathers the selected curves of the layer into one new series group in one history entry, absent while only one curve is selected, series already in another group being taken out of it, and selects the new group row afterwards; for texts and shapes Hide/Show too (#746), and **Move with Data** (#775), a tick ticked only if all of them move with the data, one history entry; **Show in Legend** (#757), a tick just before Hide/Show on a curve or a group, lists or unlists the legend lines of every selected curve (of every member of the selected groups), the curves staying on the graph, in one history entry; its state is the clicked curve's, or ticked only if all the members of the clicked group are listed, and a tooltip says when the color bar replaces the line; for groups Delete, Hide/Show, Move Up/Down (as a block, `MoveGroupsBlock`) and Analysis (over the union of their members) take every selected group; for texts and shapes Delete takes every selected one and, for shapes, Bring to Front / Send to Back too (`ReorderShapes`, relative order kept, one entry); Properties, Edit Text, Rename, Ungroup, Select Members and the rest the clicked one (the Format bar and the Text bar, with several free texts selected, apply to all of them in one entry and show the state of the lead; the line and fill formats, with several shapes selected, apply to all of them in one entry); Analysis is greyed with the reason when column and row curves are mixed; layer node: Delete removes the cell and its overlay layers, greyed for the last cell (#357); layer and group "Axes": no more Closed Frame (#344: removed from the interface, `Action::SetClosedFrame` no longer has a menu entry) |
| Background | Show Axes ☐ · Show Titles and Legend ☑ · Show Objects ☑ · Expand by Default ▸ (5 check boxes) ─ Reset Settings |

View contains only "Object Manager ▸" (no Panels nor Toolbars: panels and bars are not hidden through a menu; toolbars are fixed, panels collapse or detach; settings of the Project Manager and of the console may be added there later); it wraps the same content (`object_manager_settings_contents`).
The check boxes keep the menu open (#114).

### Project Manager

| Target | Menu |
|---|---|
| Window(s) | Open · Close ─ **Copy Theme · Paste Theme · Apply Theme…** (#541, only when the selection holds a graph; they act on the graphs of the selection, never on the contents of a folder; Copy Theme greyed « Select a single graph » for several) ─ Cut · Copy · Paste ─ Rename · Duplicate ─ Delete |
| Folder | Add Folder (in this folder) ─ Cut · Copy · Paste (in this folder) ─ Rename (in place) · Duplicate · Sort (this folder back to automatic order, greyed with its reason when it already is, #425) ─ Delete |
| Empty area under the last row | Add Folder · Paste (in the root) ─ Sort (the root, #425) |

The empty-area right-click (strip under the last row, always at least two rows tall, `FREE_STRIP_ROWS`) is the root menu: Add Folder · Paste ─ Sort, all acting on the root. A click or right-click in that area also clears the selection (#425). Paste shows its shortcut, Ctrl+V, in every menu.

Selection ▸ remains only in Edit.

### Grid

| Target | Menu |
|---|---|
| Cell, row, header field | Cut · Copy · Copy with Header · Paste · Paste in Place · Paste Transposed ─ Remove Formula, Keep Data (Formula field holding a formula, #236; also Workbook › Columns) · Clear · Delete and Shift Up |
| Column header | Plot ▸ · Add Column ─ clipboard ─ Move ▸ · Type ▸ (Numeric, Mixed: greyed with their reason on a formula column or a calculation output when no selected column can change type, otherwise only the others change, #431) · Role ▸ · Reset Width (default width of the selection, disabled with no stored width, #330) ─ Clear · Delete (removes the columns; a single Undo restores them); Move ▸ = Move to First · Move Left · Move Right · Move to Last, disabled with their reason when the gesture would change nothing (#319); same entries in Workbook › Columns |
| Row numbers (gutter), whole rows | Plot ▸ · Send to ▸ · Analysis ▸ ─ clipboard ─ Clear · Delete. With no x' on the sheet (#493) Plot and Send to are grayed out ("Set x' values to plot a row") and only Analysis acts; no Move ▸ nor Type/Role (rows are not columns) |
| Empty grid, blank area | Add Column |
| Entry row (cells) | the cell menu above; its gutter `*` has none (#440) |
| Sheet tab, empty strip | Add Sheet ─ Rename · Duplicate · Reset Column Widths (the whole sheet, disabled with no stored width, #330) ─ Delete |

### Columns and curves: Analysis (#181, #210)

The top menu (`analysis_menu_contents`) arranges the methods in
**categories** (#248), one window per category: Data Manipulation ▸
(Constant… · Linear… · Polynomial… · Anchor Points… · Reference Correction…,
flat) · Fitting ▸ (models, Custom Model…) · Peaks and Deconvolution ▸
(Decompose Peaks… · Reconvolution… · Direct Deconvolution…) · Integrate… ─
Recalculate Out of Date ─ the **last three analyses run** (#249),
numbered, under a rule. A click on a last analysis opens the window
pre-filled; Ctrl+click re-runs it on the current selection (the window
opens if a setting is missing). The right-click of a column header has an
`Analysis ▸` submenu with four entries, one per category (which reopens the
last method run in that category), in the "create" section (after `Plot ▸` and
Add Column) — one entry per method would have exceeded depth 2. On a column
that a calculation produces, a section of calculation gestures (Edit ·
Recalculate · Detach · Delete) follows Type/Role. The entries are **disabled**
(`.disabled` tooltip) as long as no Y column is targeted, never absent.

The right-click of a curve or of a group, in the graph as in
the Object Manager, offers the same `Analysis ▸` submenu, among its main actions.
The top Analysis menu takes the selected curve or group when a
graph is active. A group analyzes all its members, in plot order; the series built from a sheet row are disabled.
The X/Y are those of the plot, including in a hidden workbook: the pairing
of the sheet's columns does not come into play. The preview takes over the
framing and the styles of the source; Add to graph is checked and the results
join its layer and its group.

### Import windows (#770)

The settings of these windows that show their value are **drop-down lists**
(`form::drop_list`, the `ComboBox` of every list of the application), not
menus.
Their rows work like those of a menu: they touch, so that a click between two
rows picks one instead of closing the list (#809); they are `MenuEntry` rows,
with the same highlight, no outline, and a text that stays still on hover
(#811); the current value keeps the selection background. The lists of the
number and font fields do the same. `drop_list` is the only way to open a
`ComboBox` (guard `drop_down_lists_go_through_drop_list`).

| List | Entries |
|---|---|
| `To:` (Import and Import from Origin) | destinations (greyed with its reason when not available) ─ import mode (into the active workbook only) ─ layout of the files or sheets |
| `Folder:` (both) | the project folders, indented inside the row ─ New Folder… and its name field (the list stays open while it is used) |
| `Template:` | Auto and the templates ─ Save as Template… · Manage Templates… |
| File format: Delimiter, Decimal, Thousands, Encoding (left panel) | Auto (with what was detected) ─ the values; thousands in one section |

One menu is left, `Add condition` (Save and Manage Templates), which adds
rather than sets: it opens from a `caret_button` through `drop_down` (the
conditions read from the file ─ columns, name, extension ─ a header key). The
list of « + N more » files and the correction of a value are a filtered list and
a small form.

The preview grid has **no right-click menu**: both clicks open the same bar of
coloured toggle buttons beside the selection (`docs/gestures.md`), in ruled
groups, of one fixed layout from its widest width up.

### Menu bar

The top menus arrange their sections in the same order; what they
wrap is the content of the right-clicks: Edit › Selection (menu of the
Project Manager's windows), Graph › Selection (menu of the object),
Workbook › Sheet (including Reset Column Widths) / Columns (including Reset Width) / Plot, View › Object Manager.

**Extensions (#617)** sits between Analysis and View (`extensions_menu`): the
Python files of the extensions folder (`AppState::extensions_menu`, listed each time
the menu opens), a section line, **Open File…** (`PickRequest::OpenExtensionFile`) and
**Open Extensions Folder** (greyed out with its reason without a configuration
folder), then, in a section of its own, **Python Environments…** (#641, opens
Preferences on its Python tab). An empty folder shows **No extensions**, greyed out, with the reason "Put
Python files in the extensions folder". Opening an entry hands the selection of the
active worksheet over as the Data.

**Layout (#398)** sits right after Graph, only when a graph is active
(`layout_menu` / `layout_menu_contents`, one paint for the bar and for the
right-click's `Layout ▸`). Sections, create before organize: **Page Layout Mode**
(#426, first entry, one check mark through `menu_choice` while the mode is on; it is a
view state: no action, no undo step, no shortcut to enter; a toolbar button beside
Properties, icon `Icon::PageLayout`, does the same) ─ **Fit Page to Layout** (#505,
`Action::FitPageToLayout`, one undo step; greyed out with the `.disabled` reason
when the page already fits; the same button is in the Page Layout Mode strip), then **Fit Layout to Page** (K1, `Action::FitLayoutToPage`, one undo step; the inverse, the graphs scale to fill the page; greyed out when the graphs already fill it; same button in the strip) ─
**Layer Placement ▸**
(Regular Grid / Free, one check mark through `menu_choice`) ─ **New Layer Beside ▸**
(Left / Right / Above / Below, moved here from Graph; New Axis Layer, the overlays, is in Graph and, below
`Layout ▸`, in the figure's right-click) ─
**Align ▸** (Bottom, Top, Vertical Center, Left, Right, Horizontal Center) · Same
Width · Same Height · Distribute Horizontally · Distribute Vertically ─ Bring to
Front · Send to Back ─ **Delete Layer** (the active layer; disabled with the
"keeps at least one layer" reason for the last cell). On the regular grid Align,
Same, Distribute, Bring to Front and Send to Back are **absent** (they do not
apply); in Free they are disabled with a `.disabled` tooltip when there are too
few layers (Align and Same need two, Distribute three). The same three are in the
Page Layout Mode strip (`align_items`, `same_size_items`, `distribute_items`, shared
with the menu), where on a regular grid they are **disabled with a reason** instead of
absent, to keep the strip's height stable. They act on the cells
selected with Shift + click (`docs/gestures.md`), on all of them when fewer than
two are selected.

**Graph themes (#541)** sit in the Graph menu, in one section between the mirror
axes and Reset Zoom: **Copy Theme · Paste Theme · Apply Theme… · Save Theme As…**
(`theme_menu_entries`, one paint for this menu and for the two right-clicks, the
bar adds Save Theme As…). Greyed with their reason, never absent: no graph
(« Select a graph first »), several graphs for Copy Theme and Save Theme As…
(« Select a single graph »), Paste Theme with nothing copied (« Copy a theme
first »). The reasons are decided by `theme_window::theme_menu`; a menu painted away
from the state reads « is something copied? » from egui memory, published once
per frame (`theme_menu::publish`).

**Switch on hover (#343).** When a menu of the bar is already open, moving the
pointer over the title of another menu opens that one and closes the first,
without a click. With the bar at rest, hovering opens nothing. If the pointer
heads toward the open popup (a diagonal toward an entry that crosses the
neighboring title), no switch happens; the switch happens as soon as the
pointer no longer aims at the popup (`is_moving_towards_rect` tolerance, as for
egui's submenus). A single piece of code, `toggle_on_hover`
(`menu_sections.rs`), shared with the drop-down buttons that stand side by side
in a footer (#770). A click on the title that is already open closes it.

## No Window menu (#803)

The bar had a **Window** menu with Maximize / Restore and Detach / Reattach
Project Manager. It was removed: each entry duplicated a button already on
screen (window header, maximized view, panel header, detached window), and it
never listed the other panels. Do not bring it back for those gestures. A
Window menu is worth adding only with actions of its own (tile, cascade, list
of open windows). The old code is in git history (#803).

## Adding an entry

1. Choose its section in the canonical order; if none fits, the
   grammar is to be discussed, not worked around.
2. Paint in the surface's **shared paint** (a single write
   for the bar and the right-click), behind `MenuSections::section`.
3. Decide *absent* or *disabled* (`.disabled` tooltip for a disabled entry).
4. Label: bare verb, key in the `en` **and** `fr` catalog; shortcut through
   `SHORTCUT_*`.
5. Test in the surface's module: the entry, its order, its absence
   on a target that does not want it.
