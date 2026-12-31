# Reference catalog of the StokesForge interface (issue #41, work package #39).
#
# English is the source language: a key absent from here does not exist, and `tr!`
# (`src/i18n.rs`) refuses at compile time a key that is not listed here. Writing
# rules: `docs/ui-texts.md`; mechanics: skill
# `stokesforge-ui-texts`.
#
# Key naming: `area-object[-detail]`, lowercase and hyphens.

## Window

window-title-untitled = Untitled project
window-title-project = { $name } — StokesForge
window-title-project-unsaved = { $name } • — StokesForge
window-title-project-manager = StokesForge — Project Manager
window-title-detached = StokesForge — { $name }

## Project file dialogs (#127)

project-open-title = Open Project
project-save-title = Save Project
project-file-filter = StokesForge project
project-open-filter = Project, image with data or document

## Menus and actions (#42)
## One label per action, shared by the menu bar, the context menus and the
## tooltips (`action-*`). `.hint` is the tooltip (the effect); `.disabled` is the
## tooltip of a greyed-out entry (why it is unavailable). Shortcuts are drawn by
## the menu itself, never written in the text.

menu-file = File
menu-edit = Edit
menu-workbook = Workbook
menu-graph = Graph
menu-view = View
menu-window = Window
menu-new = New
menu-import = Import
menu-properties = Properties
menu-insert-object = Insert Object
menu-export = Export
menu-sheet = Sheet
menu-columns = Columns
menu-language = Language

action-add-workbook = Add Workbook
    .hint = Adds a workbook with X and Y columns
action-new-project = New Project
    .hint = Creates an empty project in this window
action-add-graph = Add Graph
    .hint = Adds an empty graph with one plot area
action-add-note = Add Note
    .hint = Adds an empty note
action-add-folder = Add Folder
    .hint = Adds an empty folder, then lets you name it
action-sort-folder = Sort
    .hint = Shows this folder sorted again: folders first, then by name
    .disabled = Already sorted. Dragging a row between two others sorts it by hand
    .hint = Add Folder, Paste and Sort, applied to the top level of the project
unsaved-title = Unsaved Changes
unsaved-new = Save the changes to this project before creating a new one?
unsaved-open = Save the changes to this project before opening another one?
unsaved-quit = Save the changes to this project before quitting?
unsaved-discard = Discard Changes
    .hint = Loses the changes since the last save; this cannot be undone
unsaved-save = Save
    .hint = Saves the project, then goes on (Enter)
alert-save-failed-title = Project Not Saved
alert-save-failed = The project could not be saved. Its changes are kept.
alert-save-as = Save As…
    .hint = Saves the project to another file
alert-open-failed-title = Project Not Opened
alert-open-failed = The project could not be opened. The current project is unchanged.
alert-open-another = Open Another…
    .hint = Chooses another project file
alert-session-lost-title = Session Stopped
alert-session-lost = The project engine stopped unexpectedly. Changes made since your last save are lost. StokesForge will close.
alert-session-lost-recovered = A recovery copy of the last displayed state was saved to { $path }. It may lack your latest change.
alert-session-lost-no-recovery = No recovery copy could be written: { $detail }

alert-low-r2-title = Low R²
alert-low-r2 = Some results follow the data poorly (R² below 0.6). Check the model and the starting values.
alert-no-x-prime-title = No x' Values
alert-no-x-prime =
    { $count ->
        [one] { $sheets } has no x' values. The analysis uses the column numbers 1, 2, 3… as x'.
       *[other] { $sheets } have no x' values. The analysis uses the column numbers 1, 2, 3… as x'.
    }
alert-no-x-prime-recalculated = { $source } has no x' values any more. { $transposed } now uses the column numbers 1, 2, 3… as x'.
alert-no-x-prime-cancel = Cancel Analysis
    .hint = Closes the analysis and removes the transposed sheet
low-r2-summary-head = R² < 0.6 for:
low-r2-summary-see-results = See the Results pane for the values.
low-r2-count-baseline =
    { $count ->
        [one] { $count } correction
       *[other] { $count } corrections
    }
low-r2-count-correct =
    { $count ->
        [one] { $count } reference correction
       *[other] { $count } reference corrections
    }
low-r2-count-integrate =
    { $count ->
        [one] { $count } integration
       *[other] { $count } integrations
    }
low-r2-count-fit =
    { $count ->
        [one] { $count } fit
       *[other] { $count } fits
    }
low-r2-count-peaks =
    { $count ->
        [one] { $count } peak decomposition
       *[other] { $count } peak decompositions
    }
low-r2-count-reconvolution =
    { $count ->
        [one] { $count } reconvolution
       *[other] { $count } reconvolutions
    }
low-r2-count-direct-deconvolution =
    { $count ->
        [one] { $count } direct deconvolution
       *[other] { $count } direct deconvolutions
    }
status-low-r2-badge = { $count } low R²
status-low-r2-badge-hint = Some calculations fit the data poorly (R² below 0.6). Click to list them by type.
overwrite-title = Replace File
overwrite-confirm = “{ $name }” already exists. Replace it?
overwrite-replace = Replace
    .hint = Overwrites the existing file; this cannot be undone
discarded-save-title = Replace File
discarded-save-confirm = “{ $name }” was read with { $what } left out. Saving replaces it without them: discarded data will be lost.
discarded-save-replace = Replace
    .hint = Saves the project over the file; the discarded data cannot be recovered
action-import = Import…
    .hint = Reads instrument files into sheets
action-reopen-last-import = Reopen Last Import…
    .hint = Reopens the Import window with the last files and template
action-open = Open…
action-save = Save
action-save-as = Save As…
action-quit = Quit


menu-graph-properties = Graph Properties…
    .hint = Edits the title and background
menu-graph-plot-area = Plot Area…
    .hint = Edits the plot area title and gridlines
menu-graph-axes = Axes…
    .hint = Edits axis titles, scales and ranges
menu-graph-series = Series…
    .hint = Edits the plot type, line and symbol of each series
menu-graph-legend = Legend…
    .hint = Edits legend text, font, frame, background and layout
menu-graph-theme = Theme…
    .hint = Edits global colors and applies predefined themes
menu-graph-png-resolution = PNG Resolution
    .hint = Scale factor of PNG exports
menu-graph-png-resolution-option = ×{ $scale } ({ $width } × { $height } px)
menu-graph-svg-text = SVG Text
    .hint = How text is written in SVG exports
menu-graph-svg-text-text = Text
    .hint = Keeps text as editable SVG text; the font must be installed to view it
menu-graph-svg-text-outlines = Outlines
    .hint = Draws text as outlines; the file looks the same everywhere

action-reset-zoom = Reset Zoom
    .hint = Returns to the original axis ranges
action-add-text = Add Text
    .hint = Adds a text in the plot area
    .disabled = Right-click inside a plot area
menu-new-layer = New Axis Layer
    .hint = Adds a layer over the active layer, with its own axes
    .disabled = Four overlaid layers at most
action-mirror-axis-top = Top Mirror Axis
    .hint = Repeat the bottom scale along the top of the active layer, with no title
action-mirror-axis-right = Right Mirror Axis
    .hint = Repeat the left scale along the right of the active layer, with no title
action-new-layer-top-x = Top X (Linked Y)
    .hint = Adds a layer with its own X axis at the top; its Y scale follows the active layer
action-new-layer-right-y = Right Y (Linked X)
    .hint = Adds a layer with its own Y axis at the right; its X scale follows the active layer
action-new-layer-top-x-right-y = Top X, Right Y
    .hint = Adds a layer with its own X axis at the top and its own Y axis at the right
menu-new-layer-beside = New Layer Beside
    .hint = Adds an empty layer next to the active layer, in the grid of the graph
    .disabled = The grid of layers is full
action-new-layer-beside-left = Left
    .hint = Adds a layer to the left of the active layer, in the same row
action-new-layer-beside-right = Right
    .hint = Adds a layer to the right of the active layer, in the same row
action-new-layer-beside-above = Above
    .hint = Adds a layer above the active layer, in the same column
action-new-layer-beside-below = Below
    .hint = Adds a layer below the active layer, in the same column
action-edit-text = Edit Text
action-reset-text-position = Reset Position
    .hint = Puts this title or legend back in its default place
action-reset-text-positions = Reset Text Positions
    .hint = Puts every title and the legend back in their default places
    .disabled = No title or legend has been moved
action-update-base = Update Base
    .hint = Replaces the defaults stored with this graph (sizes, tick marks, legend metrics, font, colour) by the ones of this version of the software. Values you set yourself are kept
    .disabled = The defaults of this graph already are the current ones
action-bring-to-front = Bring to Front
    .hint = Puts the selected object above the other objects
    .disabled = Select an object first
action-send-to-back = Send to Back
    .hint = Puts the selected object below the other objects
    .disabled = Select an object first
action-layer-bring-to-front = Bring to Front
    .hint = Draws the layer over the other layers
    .disabled = The layer is already in front
action-layer-send-to-back = Send to Back
    .hint = Draws the layer behind the other layers
    .disabled = The layer is already at the back
menu-layout = Layout
menu-layer-placement = Layer Placement
    .hint = Lays the layers out on a regular grid, or lets each one be placed freely on the page
action-layer-placement-grid = Regular Grid
    .hint = Lays the layers out in columns and rows that share their sizes
action-layer-placement-free = Free
    .hint = Each layer has its own plot area, placed anywhere on the page
action-layout-align-bottom = Bottom
    .hint = Lines the layers up on the bottom edge of the active layer
action-layout-align-top = Top
    .hint = Lines the layers up on the top edge of the active layer
action-layout-align-vcenter = Vertical Center
    .hint = Lines the layers up on the horizontal midline of the active layer
action-layout-align-left = Left
    .hint = Lines the layers up on the left edge of the active layer
action-layout-align-right = Right
    .hint = Lines the layers up on the right edge of the active layer
action-layout-align-hcenter = Horizontal Center
    .hint = Lines the layers up on the vertical midline of the active layer
menu-layout-align = Align
    .hint = Moves the selected layers, or all of them, onto an edge or center of the active layer
    .disabled = Needs at least two layers
action-layout-same-width = Same Width
    .hint = Gives the selected layers, or all of them, the plot area width of the active layer
    .disabled = Needs at least two layers
action-layout-same-height = Same Height
    .hint = Gives the selected layers, or all of them, the plot area height of the active layer
    .disabled = Needs at least two layers
action-layout-distribute-horizontally = Distribute Horizontally
    .hint = Spreads the layers from left to right with equal gaps; the two outermost stay in place
    .disabled = Needs at least three layers
action-layout-distribute-vertically = Distribute Vertically
    .hint = Spreads the layers from top to bottom with equal gaps; the two outermost stay in place
    .disabled = Needs at least three layers
action-layout-fit-page = Fit Page to Layout
    .hint = Resizes the page to the space the layers use, margins included. The layers do not move
    .disabled = The page already fits the layout
action-layout-fit-layout = Fit Layout to Page
    .hint = Scales the layers to fill the page. The page does not change
    .disabled = The layers already fill the page
action-delete-layer = Delete Layer
    .hint = Deletes the active layer
action-properties = Properties…
    .hint = Opens Graph Properties on this item
action-export-graph = Export Graph…
    .hint = SVG, PDF or PNG, at the current zoom
    .disabled = Bring a graph window to the front first
action-copy-graph = Copy Graph
    .hint = Copies the graph in the formats ticked in Preferences › Export (SVG, PNG, PDF and, if ticked, the editable STF graph) to paste into another application. Ctrl+C does the same when no object is selected
    .disabled = Bring a graph window to the front first
action-copy-graph-with-data = Copy Graph with Data
    .hint = Copies the graph with its data: every workbook it reads travels in the SVG, and LibreOffice gets a StokesForge object it can reopen. The PNG and the PDF stay plain images
    .hint-object = Copies the graph as a StokesForge object with its data. Pasted into Word, PowerPoint, Excel or LibreOffice, it reopens with a double-click

menu-window-show-metadata-row = Show Metadata Row
    .hint = Shows the metadata of imported files in the column headers
menu-workbook-show-results-row = Show Results Row
    .hint = Shows, under the Metadata row, the calculation whose results each column holds. The row only exists in a sheet that has results
menu-workbook-show-x-prime-row = Show x' Row
    .hint = Shows the x' row in the column headers of this workbook
action-maximize-window = Maximize Window
    .hint = Fills the workspace with the active window
action-restore-window = Restore “{ $title }”
    .hint = Shows all windows again
action-detach-project-manager = Detach Project Manager
    .hint = Moves the Project Manager to its own window
    .disabled = Not available while a column is being picked
action-reattach-project-manager = Reattach Project Manager
    .hint = Puts the Project Manager back in the main window
    .disabled = Not available while a column is being picked

action-cut = Cut
action-copy = Copy
    .disabled = The selected blocks share neither rows nor columns, so they cannot be copied together
action-copy-with-header = Copy with Header
    .hint = Copies the values and the column header
grid-drag-rows =
    { $count ->
        [one] { $count } row
       *[other] { $count } rows
    }
graph-row-series = Row { $number }
graph-series-broken-reference = (broken reference)
graph-series-broken-reference-named = { $name } — broken reference
graph-series-empty-text = (empty) { $column }
graph-legend-more = … and { $count } more
status-row-no-x-prime = No column of this sheet has an x' value: nothing to plot
row-drop-title = Plot Rows
row-drop-confirm = This graph already has an X axis. Plot the rows against a new X axis, or against the existing one?
row-drop-new-axis = Create Axis
    .hint = Adds a layer with its own X axis, scaled by the x' values
row-drop-present-axis = Use Present Axis
    .hint = Plots the rows against the X axis of the active layer
grid-drag-columns =
    { $count ->
        [one] { $count } column
       *[other] { $count } columns
    }
action-select-all = Select All
    .hint = Selects every column of the sheet, headers included
action-paste = Paste
    .disabled = Select a single block of cells or contiguous columns to paste into
action-paste-in-place = Paste in Place
    .hint = Pastes at the position the cells were copied from
    .disabled = Copy from the grid first. Text from elsewhere has no original position
action-paste-transposed = Paste Transposed
    .hint = Pastes the copied cells with rows and columns swapped, as values
    .disabled = Select a single block of cells or contiguous columns to paste into
action-clear = Clear
    .hint = Empties the selected cells
action-remove-formula-keep-data = Remove Formula, Keep Data
    .hint = Removes the formula and keeps the calculated values as ordinary data
    .disabled = Select a column that has a formula
column-move = Move
action-move-columns-first = Move to First
    .hint = Moves the selected columns to the start of the sheet, keeping their order
    .disabled = The selected columns are already first
action-move-columns-left = Move Left
    .hint = Moves each selected column one place to the left
    .disabled = A selected column is already first
action-move-columns-right = Move Right
    .hint = Moves each selected column one place to the right
    .disabled = A selected column is already last
action-move-columns-last = Move to Last
    .hint = Moves the selected columns to the end of the sheet, keeping their order
    .disabled = The selected columns are already last
action-reset-column-widths = Reset Width
    .hint = Puts the selected columns back to the default width
    .disabled = Columns are already at the default width
action-delete-columns = Delete
    .hint = Removes the selected columns from the sheet. Undo brings them back with their values
action-delete-shift-up = Delete and Shift Up
    .hint = Deletes now and shifts cells up. The Del key first clears, then deletes

shortcut-backspace = Backspace
shortcut-delete = Del

tabs-previous-worksheets = Show previous sheets
tabs-next-worksheets = Show next sheets



window-kind-workbook = Workbook
window-kind-graph = Graph
window-kind-note = Note
window-deleted = { $kind } { $id } (deleted)

status-ready = Ready
status-history = Show the last 50 messages
status-history-title = Messages
status-history-empty = No messages yet. The messages of your actions will appear here
status-history-time = { $time } UTC
status-history-repeated = { $text } (×{ $count })
status-level-warning = Warning
status-level-error = Error
status-formula-now-reads = { $count ->
    [one] The formula of column { $column } now reads { $formula }
   *[other] { $count } formulas now read the columns or sheets that appeared
}
status-saved = Saved to { $path }
status-saved-over-limit = Saved to { $path }, but the file ({ $size } MB) is over the { $limit } MB opening limit. Raise the limit in File > Preferences > General to reopen it
status-loaded = Loaded from { $path }
status-load-discarded-calculations = { $count } { $count ->
        [one] calculation
       *[other] calculations
    }
status-load-discarded-corrections = { $count } { $count ->
        [one] correction record
       *[other] correction records
    }
status-load-discarded-and = { $first } and { $second }
status-load-discarded = { $what } { $total ->
        [one] was
       *[other] were
    } discarded from the project ({ $ids })
status-load-discarded-corrections-only = { $what } { $total ->
        [one] was
       *[other] were
    } discarded from the project ({ $ids })
status-nothing-to-undo = Nothing to undo
status-nothing-to-redo = Nothing to redo
status-clipboard-unreadable = Clipboard is empty or unreadable
status-paste-non-contiguous = Cannot paste into a non-contiguous selection
status-paste-transposed-nothing = Nothing to paste transposed: of the copied header fields, only x' can be pasted
status-paste-header-rows-dropped =
    { $count ->
        [one] One header row other than x' was not pasted
       *[other] { $count } header rows other than x' were not pasted
    }
status-paste-columns-added =
    { $count ->
        [one] One column was added to fit the paste
       *[other] { $count } columns were added to fit the paste
    }
status-cell-decimal-comma = "{ $text }" was read as { $value } (decimal comma)
status-paste-fields-dropped =
    { $count ->
        [one] One header field did not fit and was not pasted
       *[other] { $count } header fields did not fit and were not pasted
    }
status-formula-comma-rewritten = Read as the range from { $from } to { $to } and rewritten { $rewritten }. For the number { $decimal }, write it with a point
status-graph-copy-refused-selection = Graph not copied: something on it is selected. Press Esc to deselect, then copy again
status-graph-copied = Graph copied as { $formats }
status-graph-copied-partly = Graph copied as { $formats }; { $missing } could not be prepared
status-graph-copied-data = Graph copied as { $formats } and as a LibreOffice object that carries its data
status-graph-copied-data-partly = Graph copied as { $formats } and as a LibreOffice object that carries its data; { $missing } could not be prepared
status-graph-copied-without-data = Graph copied as { $formats } without its data: { $cause }
status-results-copied = Results copied as a table
status-graph-copied-object = Graph copied with its data as an object
status-language-not-saved = Could not save the language choice: { $detail }

## Import window (#44)
## Texts of the Import window: the one-screen import, templates, points to check.
## Template names and file contents are data and are never translated.

import-window-title = Import
import-button-finish = Finish
    .hint = Imports with the current settings (Enter)


# Values shared by several lists.
common-auto = Auto
common-advanced = Advanced
common-auto-value = Auto ({ $value })
common-value-auto = { $value } (auto)
import-option-none = None
import-option-comma = Comma
import-option-dot = Dot
import-option-space = Space
import-option-apostrophe = Apostrophe
import-option-other = Other

# Column types, shared by the "Read As" and "Type" columns.
column-type = Type
column-type-numeric = Numeric
column-type-mixed = Mixed
column-type-datetime = Date/Time

# Step 1: files and template.
import-template-untitled = Untitled
import-files-export-title = Export Template
import-files-import-title = Import Template
import-files-template-filter = Import template
import-files-add-title = Choose Files to Import
import-files-remove = Remove

# Step 2: format.
import-delimiter-semicolon = Semicolon
import-delimiter-tab = Tab
import-delimiter-whitespace = Whitespace
import-delimiter-fixed = Fixed width

# Step 3: header and data end.
import-column-names = Column names

# Step 4: columns.
import-columns-values = Values

# Step 5: metadata.

# Step 6: destination and template.
import-destination-mode = In active workbook
import-mode-new-sheet = New sheet
import-mode-replace = Replace active sheet
import-mode-add-columns = Add columns to active sheet
import-mode-add-rows = Add rows to active sheet
import-destination-multiple = Multiple files
import-layout-per-file = One sheet per file
import-layout-side-by-side = One sheet, side by side (X Y X Y…)
import-layout-shared-x = One sheet, X of first file shared

# Preview pane.
import-preview-title = Preview
import-preview-empty = Choose a file to see a preview
import-result-count = { $count } columns after import
import-role-data-start = Data starts here
import-role-data-end = Data ends here
import-role-clear = Clear role
import-role-note-select-first = Select a line in the preview first.
import-role-note-one-line = { $role } uses one line: line { $line }
import-role-note-span = { $role } uses the span of lines { $from } to { $to }
import-role-note-end-after-start = The data cannot end before it starts.

## Import screen: automatic configuration (#488)
import-auto-pill = auto
import-auto-recipe-name = Auto · { $family }
import-auto-family-jasco = JASCO
import-auto-family-jcamp = JCAMP-like
import-auto-family-table = Plain table
import-auto-family-text = Text table
import-auto-sep-semicolon = semicolons
import-auto-sep-tab = tabs
import-auto-sep-comma = commas
import-auto-sep-space = spaces
import-auto-sep-none = nothing (one column)
import-auto-target-all = all the columns
import-auto-prop-long-name-y = Long Name of Y
import-auto-prop-units-x = Units of X
import-auto-prop-units-y = Units of Y
import-auto-prop-comment-y = Comments of Y
import-auto-prop-sheet-name = Sheet name
import-auto-prop-nothing = Nothing
import-auto-prop-suffix = → { $target } · { $field }: { $result }
import-mark-kind-tip = { $family } · { $sep } · decimal { $decimal } · { $columns } columns
import-mark-refused-binary = Not a text file
import-mark-refused-empty = Empty file
import-mark-refused-numbers = No numbers found
import-refused-binary = This file is not text (the format of the device software). Export it as CSV or TXT from that software, then import that file.
import-refused-empty = This file is empty.
import-refused-numbers = No line of numbers was found in this file.
import-mark-refused-nmr = NMR not supported
import-refused-nmr = This file holds NMR data (JCAMP-DX). StokesForge does not read NMR spectra.
status-import-skipped =
    { $count ->
        [one] { $count } file left out (not readable as a table).
       *[other] { $count } files left out (not readable as a table).
    }
import-check-points-ok = { $count } points announced, { $count } read
import-check-points-bad = The file announces { $declared } points, { $read } read
import-why-encoding = The file is not UTF-8: it is read as { $name }.
import-why-separator = The numbers of line { $line } are separated by { $sep }: { $columns } columns.
import-why-decimal-comma = Line { $line } writes decimals with a comma (like 14,98).
import-why-decimal-dot = Line { $line } writes decimals with a point (like 14.98).
import-why-data-start = Line { $line } is the first line of numbers: { $rows } rows of { $columns } columns.
import-why-marker = Line { $line } says { $text }: the header stops there, however long it is.
import-why-xprime = Line { $line } has only numbers, with an empty box at the start: these are the times of each spectrum (x').
import-why-name-xprime = Line { $line } starts with a word, then numbers: the word is the name, the numbers are x'.
import-why-names = Line { $line } is text just above the numbers: these are the column names.
import-why-long-name = Line { $line } is text above the numbers: these are the long names.
import-why-units = Line { $line } is text under the long names: these are the units.
import-why-same-line = The names of line { $line } carry their unit in brackets: Name (unit).
import-why-end-blank = The data stop at the empty line { $line }.
import-why-end-section = Line { $line } opens a section that is no longer measurement: the data stop before it.
import-why-end-text = Line { $line } is no longer a number: the data stop before it.
import-why-footer = { $count } “key; value” lines follow the data: they are kept as metadata.
import-why-sheet-name = Line { $line } says { $key }: it names the new workbook, or the sheet when the data go into an existing workbook.
# The sheet of a new workbook per file, until a value of an imported column changes (#488).
import-sheet-raw-data = Raw Data
# Base of its name at the first change: Sheet1, Sheet2…
import-sheet-modified-base = Sheet
import-why-prop-units = Line { $line } says { $source }: the unit of { $target } is { $result }.
import-why-prop-long-name = Line { $line } says { $source }: the long name of { $target } is { $result }.
import-why-prop-comment = Line { $line } says { $source }: the comment of { $target } is { $result }.

## History entries (issue #46)
## One key per `HistoryLabel` variant (`stokesforge-commands/src/label.rs`). Commands:
## Title Case. A name chosen by the user is quoted; a column is its grid letter.
## A variant with an optional target has a key for each form (named / generic).

history-set-cells = Edit Cells
history-set-cells-in-column = Edit Cells in Column { $column }
history-add-column = Add Column
history-delete-column = Delete Column
history-delete-column-named = Delete Column { $column }
history-rename = Rename “{ $from }” to “{ $to }”
history-rename-unnamed = Rename to “{ $to }”
history-move = Move
history-move-named = Move “{ $name }”
history-set-column-type = Change Column Type
history-set-column-type-of = Change Type of Column { $column }
history-insert-rows =
    Insert { $count } { $count ->
        [one] Row
       *[other] Rows
    }
history-delete-rows =
    Delete { $count } { $count ->
        [one] Row
       *[other] Rows
    }
history-delete-cells =
    Delete Cells and Shift Up ({ $count } { $count ->
        [one] Row
       *[other] Rows
    })
history-add-folder = Add Folder “{ $name }”
history-add-workbook = Add Workbook
history-add-empty-workbook = Add Empty Workbook
history-add-worksheet = Add Sheet
history-duplicate-worksheet = Duplicate Sheet
history-duplicate-worksheet-named = Duplicate Sheet “{ $name }”
history-add-graph = Add Graph
history-add-note = Add Note
history-add-script-settings = Add Script Settings
history-remove-node = Delete
history-remove-node-named = Delete “{ $name }”
history-set-window-meta = Edit Window Properties
history-set-window-meta-named = Edit Properties of “{ $name }”
history-set-sheet-raw-mark = Mark Sheet as Raw Data
history-set-sheet-raw-mark-named = Mark Sheet “{ $name }” as Raw Data
history-set-note-text = Edit Note
history-set-note-text-named = Edit Note “{ $name }”
history-set-script-settings-text = Edit Script Settings
history-set-script-settings-text-named = Edit Script Settings “{ $name }”
history-set-column-meta = Edit Column Properties
history-set-column-meta-of = Edit Properties of Column { $column }
history-set-plot-spec = Edit Graph
history-set-plot-spec-named = Edit Graph “{ $name }”
history-set-project-themes = Edit Project Themes
history-set-saved-colors = Edit Saved Colors
history-sort-folder = Sort Folder
history-sort-folder-named = Sort Folder “{ $name }”
# The label of an extension's write: the extension's own name (#616).
history-extension = { $name }
history-macro-paste-cells = Paste
history-macro-clear-selection = Clear Selection
history-macro-graph-properties = Edit Graph Properties
history-macro-import = Import
history-macro-add-workbook = Add Workbook
history-macro-add-worksheet = Add Sheet
history-macro-script = Run Script
history-macro-set-columns-type = Change Column Types
history-macro-set-columns-role = Change Column Roles
history-macro-analysis-to-graph = Analyze and Plot
history-macro-analysis-to-workbook = Analyze into New Workbook
history-macro-show-data = Show Data
history-macro-remove-formula = Remove Formula
history-macro-delete-columns = Delete Columns
history-macro-move-columns = Move Columns
history-macro-analyze-rows = Analyze Rows
history-macro-apply-theme = Apply Theme
history-macro-add-document-graphs = Add Graphs from Document
history-transpose-rows = Transpose Rows
history-recalculate-transpose = Recalculate Transposed Sheet
history-transpose-auto-on = Check Recalculate Automatically
history-transpose-auto-off = Uncheck Recalculate Automatically
history-transpose-follow-value = Follow X Value
history-transpose-follow-row = Follow Row Numbers

## Undo and Redo

history-undo = Undo
history-undo-entry = Undo { $label }
history-redo = Redo
history-redo-entry = Redo { $label }
history-undone = Undone: { $label }
history-undone-last = Undone last action
history-redone = Redone: { $label }
history-redone-last = Redone last action

## Errors (#47)
## Raw English text of the lower crates stays in their `Display`; each variant
## is mapped to one of these keys in `src/errors.rs`. What happened, then what
## to do (only when useful). `{ $detail }` is the raw cause given by the crate
## or by the system; it is not translated.

# Project model
error-model-invalid-name = Invalid name: { $detail }
error-model-duplicate-name = Name already used: { $detail }
error-model-invalid-path = Invalid path: { $detail }
error-model-invalid-structure = Operation not allowed: { $detail }
error-model-unknown-object = This object no longer exists in the project
error-model-index-out-of-bounds = Position out of range: { $detail }
error-model-incompatible-values = Incompatible values: { $detail }
error-model-ids-exhausted = No more objects can be created in this project
error-model-concurrent-edit = The column changed while it was being edited. Try again
error-model-formula-column-read-only = This column is computed by a formula. Edit the formula to change its values

# Grouped actions and history
error-command-no-group = No grouped action is in progress
error-command-busy = Not available while another action is in progress. Finish it first
error-command-limit-not-empty = The history limit can only be changed when the history is empty
error-command-group-too-deep = Grouped actions are nested too deeply (limit: { $limit })
error-command-foreign-group = Another action is in progress. Wait for it to finish, then try again

# Engine
error-session-closed = The project is no longer available. Restart StokesForge

# Extensions (#616)
error-extension-stale-epoch = The project was replaced while the extension was running
error-extension-stale-read = A column the extension read changed while it was running
error-extension-busy = Another change is in progress. Try again in a moment
error-extension-unseen = The extension tried to change a column it had not read
error-extension-mixed-column = The extension cannot write to a column that mixes numbers and text
error-extension-formula-column = The extension cannot write to a column that holds a formula
error-extension-analysis-column = The extension cannot write to a column produced by an analysis
error-extension-not-a-column = The extension targeted something that is not a column
error-extension-not-a-sheet = The extension targeted something that is not a sheet
error-extension-shortening = The result has { $new_len } rows, fewer than the { $len } of the column it replaces
error-extension-non-finite = A setting the extension keeps is not a finite number
error-extension-panicked = The extension's result could not be applied

# Extensions (#617)
extension-data-label = Data
extension-use-selection = Use Selection
    .hint = Takes the columns or rows selected in the worksheet as the data
extension-use-selection-none = Select columns or rows in a worksheet first
extension-row-not-taken = This extension does not read rows. Transpose row { $number } first, then choose its new column
extension-row-x-prime-not-y = Column { $letter } ({ $name }) has an x' value but not the role Y, so the transposed row would lose its point. Clear its x' or give it the role Y
extension-rows-numbered =
    { $count ->
        [one] { $sheets } has no x' values. Its transposed sheet uses the column numbers 1, 2, 3… as x'.
       *[other] { $sheets } have no x' values. Their transposed sheets use the column numbers 1, 2, 3… as x'.
    }
extension-attach = Attach to Graph
    .hint = Shows this panel at the right of the active graph
extension-detach = Detach
    .hint = Makes this panel a free window again
extension-update = Update
    .hint = Runs the extension again on the changed data
extension-restart = Restart
    .hint = Starts the extension again; the data and settings stay
extension-stop = Stop
    .hint = Ends the extension now; nothing more is written
extension-open-log = Open Log
    .hint = Opens the log file of this extension
extension-status-ready = Ready
extension-status-computing = Computing…
extension-status-preparing = Preparing Python…
extension-status-starting = Starting…
extension-status-stopped = Stopped
extension-status-crashed = The extension stopped
extension-status-data-changed = Data changed
extension-status-no-data = Choose the data
extension-reason-starting = The extension is starting
extension-reason-not-running = The extension is not running. Use Restart
extension-reason-no-data = Choose the data first
extension-reason-no-change = The data has not changed
extension-reason-no-extension = This extension is closed
extension-attach-no-graph = Open a graph first
extension-menu-title = Extensions
extension-menu-open-file = Open File…
    .hint = Opens an extension from any folder
extension-menu-open-folder = Open Extensions Folder
    .hint = Opens the folder the extensions of this menu are read from
extension-menu-empty = No extensions
extension-menu-empty-reason = Put Python files in the extensions folder
extension-menu-folder-unavailable = The configuration folder is not available
extension-open-title = Open Extension
extension-file-filter = Extension (Python file)
extension-trust-title = Open Extension
extension-trust-message = “{ $name }” is a Python file that runs on this computer with your access rights. Open it only if you trust where it comes from
extension-trust-installs = It installs: { $packages }
extension-trust-open = Open
    .hint = Opens the file and runs it
extension-menu-python = Python Environments…
    .hint = Shows the Python each extension runs in and removes the ones nothing uses
preferences-python = Python
preferences-python-note = Each extension runs in a Python set up from the packages its file declares. Choose… runs one in a Python you installed yourself (3.11 or later, with numpy).
python-env-empty = No extension has been opened yet
python-env-looking = Looking…
python-env-column-extension = Extension
python-env-column-python = Python
python-env-column-packages = Packages
python-env-column-size = Space
python-env-python-default = StokesForge Python { $version }
python-env-python-built = Python { $version }
python-env-python-pending = Python { $requires }, not set up yet
python-env-packages-own = Managed by you
python-env-size = { $size } MB
python-env-missing = File missing
python-env-checking = Checking…
python-env-choose = Choose…
    .hint = Runs this extension in a Python you installed
python-env-reset = Reset
    .hint = Runs this extension in the Python StokesForge sets up
python-env-pick-title = Choose a Python
python-env-unused =
    { $count ->
        [one] Unused: { $count } environment, { $size } MB
       *[other] Unused: { $count } environments, { $size } MB
    }
python-env-remove-unused = Remove Unused
    .hint = Deletes the environments no extension file uses. They are set up again when needed
python-env-removing = Removing…
python-env-sweeping = Cleaning up…
python-env-removed =
    { $count ->
        [one] Removed { $count } environment, { $size } MB freed
       *[other] Removed { $count } environments, { $size } MB freed
    }
error-python-env-remove = Some environments could not be removed. See the log
disabled-python-env-busy = Wait for the current task to end
disabled-python-env-nothing-unused = No environment is unused
extension-overwrite-title = Result Edited
extension-overwrite-message = The column “{ $column }” written by “{ $name }” was edited since. Overwrite it, or write the result in a new column?
extension-overwrite-overwrite = Overwrite
    .hint = Writes the result over the edited column
extension-overwrite-new = New Column
    .hint = Keeps the edited column and writes the result in a new one
extension-overwrite-cancel = Cancel
status-extension-closed-mid-commit = “{ $name }” was closed before its result was written. Nothing was changed
error-extension-no-tool = The extension declares no tool to run
error-extension-unknown-input = The extension's result names a curve it did not declare
error-extension-log = The extension's log file could not be created: { $cause }
error-extension-launch = The extension could not be started: { $cause }
error-extension-setup-packages = The Python packages could not be installed
error-extension-setup-interpreter = This Python cannot run extensions: it needs Python 3.11 or later with numpy
error-extension-ui-newer = This extension needs a newer version of StokesForge to show its panel
error-extension-ui-unknown-widget = The extension's panel has a control this version does not know ({ $kind }, number { $position })
error-extension-ui-invalid = The extension's panel is not valid: { $what }, { $reason }
error-extension-ui-malformed = { $detail }
error-extension-ui-duplicate-id = “{ $id }” is used twice
error-extension-ui-empty-id = a name is empty
error-extension-ui-empty-label = a label is empty
error-extension-ui-empty-range = the smallest value must be below the largest
error-extension-ui-not-finite = a number is not finite
error-extension-ui-bad-step = the step must be above zero
error-extension-ui-default-out = the initial value is out of bounds
error-extension-ui-empty-options = a list has no options
error-extension-ui-duplicate-option = the option “{ $option }” appears twice
error-extension-tool = The extension reported an error. Its log file has the details
error-extension-tool-data = The extension did not receive its data
error-extension-tool-missing = The extension has no tool of the name it was asked to run
error-extension-tool-panic = The extension stopped unexpectedly. Its log file has the details
error-extension-unsupported = This build of StokesForge cannot run extensions
error-extension-protocol = The extension was written for another version of StokesForge
error-extension-tool-other = The extension reported an error ({ $kind }). Its log file has the details
error-extension-output-unknown = The extension returned a result it did not declare ({ $name })
error-extension-output-missing = The extension did not return the result “{ $name }”
error-extension-note = The setting “{ $setting }” cannot be kept with the result

# Project files
error-file-io = Could not access { $path }: { $detail }
error-file-not-stokesforge = { $path } is not a StokesForge file
error-file-too-new = { $path } was saved by a newer version of StokesForge (file format { $found }, this version reads up to { $supported }): update StokesForge to open it
error-file-too-many-cells = { $path } declares too many cells ({ $cells } million, limit { $limit } million). Raise the limit in File > Preferences > General, then open it again
error-file-too-large = { $path } is too large to open ({ $size } MB, limit { $limit } MB). Raise the limit in File > Preferences > General, then open it again
error-file-corrupt = { $path } is damaged: { $detail }
error-file-invalid-project = { $path } does not contain a valid project: { $detail }
error-file-unknown-feature = { $path } uses features from a newer version of StokesForge ({ $detail })
error-graph-data-newer = These data were made by a newer version of StokesForge
error-graph-data-too-large = The data are larger than { $limit } MiB
error-graph-data-damaged = The data are damaged: { $detail }
error-figure-newer = { $path } carries data from a newer version of StokesForge: update StokesForge to open it
error-figure-too-large = The data in { $path } are larger than { $limit } MiB
error-figure-damaged = The data in { $path } are damaged: { $detail }
error-figure-no-data = { $path } is an image without data. Only an SVG saved with its data can be opened
error-figure-drop-several = Drop an image with data on its own
error-figure-drop-busy = Finish what is open or running, then drop the image again
status-figure-opened = Opened the data of { $path } as a new project
status-figure-old-png = { $path } is a PNG with data from an older version. StokesForge 2 will no longer read the data of a PNG: export it again as SVG to keep them
error-file-changed = { $path } was modified elsewhere since it was opened or saved. Reload it before saving
error-file-unreadable-target = Cannot save over { $path }: it is a StokesForge file that cannot be read ({ $detail }). Use Save As with another name, or move that file first

# Import
error-import-binary = The file is not readable text
error-import-empty = The file is empty
error-import-no-data = No data found after the header. Check the number of header lines
error-import-whitespace-thousands = A space cannot both separate the columns and group the thousands. Choose another delimiter or another thousands separator
error-import-file = { $path }: { $detail }
error-import-origin-not-origin = The file is not an Origin project
error-import-origin-opju-unsupported = This .opju file uses a part of the format StokesForge cannot read yet. Open it in the free Origin Viewer and save it as .opj (Origin 2018 to 2022b can also save .opj)
error-import-origin-too-many-cells = The Origin file looks damaged: it announces more data than it can hold
error-import-origin-too-much-text = The Origin file looks damaged: it announces more text than it can hold
error-import-origin-version = This Origin file was saved by a version StokesForge cannot read
error-import-origin-truncated = The Origin file is incomplete. It may have been cut short by a copy or a download
error-import-origin-bad-structure = The Origin file is damaged: its structure is not valid
error-import-origin-item-too-large = The Origin file is damaged: an item is larger than the file
error-import-origin-too-deep = The Origin file is too complex to be read
error-import-origin-short-item = The Origin file is damaged: an item is incomplete

# Formulas
error-formula-syntax = The formula is incomplete or not valid. Check the operators and the parentheses
error-formula-unknown-column = Column { $letter } does not exist in this sheet
error-formula-self-reference = A formula cannot refer to its own column ({ $letter })
error-formula-deleted-column = Column deleted. Replace #REF with a column letter
error-formula-cycle = Formulas refer to each other in a loop. Remove one of the references
error-formula-reads-following-sheet = { $sheet } follows { $source }, so { $source } cannot calculate from it. Uncheck Recalculate automatically on { $sheet } first
error-formula-too-deep = The formula is nested too deeply. Simplify it (fewer nested parentheses or chained terms)
error-formula-unknown-function = Unknown function { $name }. Check its spelling
error-formula-unknown-function-suggestion = Unknown function { $name }. Did you mean { $suggestion }?
# The accepted argument counts of a function (#404): `count` is how many
# counts it accepts, `first` and `last` the smallest and the largest, `second`
# the one after the first (three counts: "1, 2 or 3"). A Fluent term cannot
# take variables, so the sentence is written in both messages.
error-formula-wrong-argument-count = Function { $name } takes { $count ->
        [1] { $first ->
            [0] no arguments
            [1] 1 argument
           *[other] { $first } arguments
        }
        [2] { $first } or { $last } arguments
       *[other] { $first }, { $second } or { $last } arguments
    } (found { $found })
error-formula-wrong-argument-count-suggestion = Function { $name } takes { $count ->
        [1] { $first ->
            [0] no arguments
            [1] 1 argument
           *[other] { $first } arguments
        }
        [2] { $first } or { $last } arguments
       *[other] { $first }, { $second } or { $last } arguments
    } (found { $found }). Use { $suggestion } instead
error-formula-not-a-function = { $letter } is a column, not a function. To multiply, write { $letter }*(...)
error-formula-pi-needs-parentheses = For the number π, write pi() (a lone pi would be column PI)
error-formula-column-expected = Function { $name } reads a whole column. Give it a column letter, not a calculation (B, not B*2)
error-formula-no-paired-x = The column this formula reads has no X column. Put a column with the role X to its left
error-formula-no-point = The formula found no point to compute from: the column or the range is empty, or the value asked for is outside the X data. Check the bounds
error-number-too-large = The number { $number } is too large. The largest is about 1.8e308
error-number-too-small = The number { $number } is too small to be stored. The smallest is about 4.9e-324; write 0 for zero
error-paste-number-too-large = Nothing was pasted. The number { $number } (row { $row }) is too large. The largest is about 1.8e308
error-paste-number-too-small = Nothing was pasted. The number { $number } (row { $row }) is too small to be stored. The smallest is about 4.9e-324; write 0 for zero
error-formula-unknown-sheet = There is no sheet named { $name } in this workbook. Check its spelling
error-formula-unknown-workbook = There is no workbook named { $name }. Check its spelling
error-formula-workbook-without-sheet = A reference to another workbook names its sheet. Write [{ $name }]Sheet1!B
error-formula-ambiguous-workbook = Several workbooks are named { $name }. Write the path from the project root, for example [Folder/{ $name }]Sheet1!B
error-formula-ambiguous-name = Several objects are named { $name } apart from case. Rename one of them
error-formula-unknown-column-in = Column { $column } does not exist in sheet { $sheet }
error-formula-remote-x = The X column of an at() on another sheet is read in that sheet. Write it without a prefix (D, not Sheet3!D)
error-paste-formula-kept = The formula of column { $column } does not compute: { $reason }
error-paste-formulas-kept = The formulas of columns { $columns } do not compute. { $first }: { $reason }

# Graph display and export
error-render-unknown-graph = This graph no longer exists
error-render-not-a-graph = This object is not a graph
error-export-drawing = Could not draw the graph: { $detail }
error-export-write = Could not write { $path }: { $detail }
error-export-fonts = Could not load the fonts: { $detail }
error-export-reread = Could not prepare the figure for export: { $detail }
error-export-pdf = Could not create the PDF: { $detail }
error-export-png-scale = Invalid PNG resolution ({ $scale }). Use a positive number
error-export-png-size = The PNG size is invalid ({ $width }×{ $height } px). Increase the resolution
error-export-png-encode = Could not encode the PNG: { $detail }
error-export-emf-size = The graph has no usable size for the vector picture
error-export-emf-too-large = The vector picture of the graph is too large (more than { $limit } bytes)

# Scripts
error-script-thread = Could not start the script engine: { $detail }
error-script-read-file = Could not read the script file { $path }: { $cause }
error-script-busy = A script is already running
error-script-stopped = The script engine has stopped. Run the script again
error-script-runner-files = Could not write the files the script runner needs: { $cause }
error-script-log = The log file of the Python that runs scripts could not be created: { $cause }
error-script-launch = Python could not be started for scripts: { $cause }
error-script-startup = Python did not start properly for scripts: { $detail }
error-script-process-ended = Python stopped during the script, so its changes were undone. Run the script again to start a new Python

## Graph properties and export (#43)
##
## Area `plot-*`: graph properties window (six tabs), right-click targets,
## text editor on the plot. `dialog-*`: common footer of the modal
## dialogs. `export-*`: export dialog. A `.hint` attribute is the tooltip of
## its control. User-entered names, themes and column names are data, never
## translated.

# Footer shared by all modal dialogs (`modal_dialog_with`)

dialog-ok =
    OK
    .hint = Keeps the changes (Enter)
dialog-cancel =
    Cancel
    .hint = Discards the changes (Esc)
dialog-close =
    Close
    .hint = Closes this window (Enter)

# Window and tabs

plot-window-title = Graph Properties — { $name }
plot-tab-general = Graph
plot-tab-plot-area = Plot Area
plot-tab-axes = Axes
plot-tab-series = Series
plot-tab-legend = Legend
plot-tab-essentials = Essentials
plot-essentials-more = More…
plot-tab-theme = Theme
plot-tab-size = Page
plot-tab-reference-lines = Reference lines
    .short = Reference lines
plot-tab-color-bar = Color bar
plot-axis-tab-axis = Axis
plot-axis-tab-scale = Scale
plot-axis-tab-ticks = Ticks
plot-axis-tab-labels = Labels

# The three axes of a layer

plot-axis-bottom = Bottom
plot-axis-left = Left
plot-axis-right = Right
plot-axis-top = Top

# What a right-click designates (head of the context menu)

plot-target-graph = Graph
plot-target-title = Title
plot-target-plot-area = Plot Area
plot-target-axis = { $side ->
        [bottom] Bottom Axis
        [left] Left Axis
        [right] Right Axis
       *[top] Top Axis
    }
plot-target-axis-title = { $side ->
        [bottom] Bottom Axis Title
        [left] Left Axis Title
        [right] Right Axis Title
       *[top] Top Axis Title
    }
plot-target-text = Text
plot-target-object = Object
plot-target-legend = Legend
plot-target-color-bar = Color Bar

# Automatic values of the color fields

plot-color-auto-contrast = Auto (contrasts with background)
plot-color-auto-graph = Auto (graph color)
plot-color-auto-axis = Auto (axis color)
plot-color-auto-white = Auto (white)
plot-color-same-as-line = Same as line

# General tab

plot-general-title =
    Title
    .hint = Shown above the graph
plot-title-color = Title color
plot-title-size = Title size
    .hint = Size of the title, in points. Auto follows the Text scale
plot-layer-title-size = Layer title size
    .hint = Size of the layer title, in points. Auto follows the Text scale
plot-axes-title-size = Axis title size
    .hint = Size of the axis title, in points. Auto follows the Text scale
plot-axes-tick-label-size = Tick label size
    .hint = Size of the numbers of this axis, in points. Auto follows the Text scale
plot-axes-tick-label-color = Tick label color
    .hint = Color of the numbers of this axis; the axis line and tick marks keep the axis color
plot-general-background = Background
    .hint = On a dark background, Auto colors turn white
plot-general-text-color = Text color
plot-general-axes-color = Axes color
plot-general-reset-parts = Reset Parts to Graph Settings
    .hint = Clear the own colors, fonts and sizes of the titles, axes, legend and free texts, so they follow the graph again. The graph settings and the curves are not changed
plot-general-own-colors-note = { $count ->
    [one] { $count } part has its own color
   *[other] { $count } parts have their own color
}
plot-general-text-scale =
    Text scale (%)
    .hint = Multiplies the size of every text left on Auto: titles, tick numbers, legend, color bar and new free texts. A size set by hand keeps its value
plot-stale-warning = Warn about out-of-date data
    .hint = Greys out the curves of calculations that are out of date and marks them, on screen and in exports

plot-size = Size
plot-size-width = Plot area width ({ $unit })
plot-size-height = Plot area height ({ $unit })
plot-size-column-width = Plot area width, column { $n } ({ $unit })
plot-size-row-height = Plot area height, row { $n } ({ $unit })
plot-size-layer-background = Layer Background
plot-size-layer-background-auto = Auto (only over another layer)
plot-size-total = Figure size ({ $unit })
    .hint = Typing a size resizes the plot areas. Added axes and titles enlarge the figure, not the plot areas (except in Fixed mode, under Advanced). With the mouse: Page Layout Mode
plot-size-total-by = ×
plot-size-total-raised = The axes and the title need at least { $minimum } ({ $unit }): the value was raised to it
plot-size-total-lowered = A figure can be at most { $maximum } ({ $unit }) here: the value was lowered to it
plot-size-lock-closed = Width and height keep their ratio. Click to unlock
plot-size-lock-open = Width and height are independent. Click to keep their ratio
plot-size-left = Plot area, from the left edge ({ $unit })
plot-size-top = Plot area, from the top edge ({ $unit })
plot-size-left-raised = The axes need at least { $minimum } ({ $unit }) on the left: the value was raised to it
plot-size-top-raised = The axes and the title need at least { $minimum } ({ $unit }) at the top: the value was raised to it
plot-size-placement = Layer placement
plot-size-placement-grid = Regular grid
plot-size-placement-free = Free
plot-size-position-left = Position, left ({ $unit })
    .hint = Left and Top: position on the page, may be negative. A new figure size scales the layers from the top left corner
plot-size-position-top = Position, top ({ $unit })

plot-figure-size = When axes are added
    .hint = Grows with the axes: an added axis or title makes the image larger. Fixed: room for four axes is kept from the start, so adding an axis leaves the image and the plot area as they are
plot-figure-size-grows = Grows with the axes
plot-figure-size-fixed = Fixed

# Plot Area tab

plot-area-layer-title =
    Layer title
    .hint = Shown above the plot area
plot-area-gridlines = Gridlines
plot-area-gridlines-vertical = Vertical (X ticks)
plot-area-gridlines-horizontal = Horizontal (Y ticks)

# Axes tab

plot-axes-title =
    Axis title
    .hint = Free text, drawn as typed. Variables read the column: #ln long name, #sn short name, #u units. A new graph starts with Long name / Units.
plot-axes-scale = Type
plot-axes-scale-linear = Linear
plot-axes-scale-log10 = Log10
    .hint = Base-10 logarithm: ticks at powers of 10
plot-axes-scale-ln = Ln
    .hint = Natural logarithm: ticks at powers of e. Points sit where Log10 puts them
plot-axes-scale-log2 = Log2
    .hint = Base-2 logarithm: ticks at powers of 2. Points sit where Log10 puts them
plot-axes-scale-reciprocal = Reciprocal
    .hint = 1/x: spectra in wavenumber. One side of 0 at a time; Auto keeps the positive side
plot-axes-scale-offset-reciprocal = Offset Reciprocal
    .hint = 1/(x + Offset): temperature in °C read as 1/T with the default 273.15. One side of the pole at a time
plot-axes-scale-probability = Probability
    .hint = Normal probability: data as fractions between 0 and 1, excluded. A normal distribution draws a straight line
plot-axes-scale-probit = Probit
    .hint = Same positions as Probability, labelled in probits (5 + the normal quantile: 3, 4, 5, 6, 7). Data as fractions between 0 and 1, excluded
plot-axes-scale-logit = Logit
    .hint = ln(x / (1 - x)): data as fractions between 0 and 1, excluded
plot-axes-hidden-points-note =
    { $count ->
        [one] 1 of { $of } points is outside this scale: hidden
       *[other] { $count } of { $of } points are outside this scale: hidden
    }
plot-axes-scale-offset = Offset
    .hint = Added to x before taking 1/x: 273.15 turns °C into K
plot-axes-from = From
plot-axes-from-auto = Auto
    .hint = Computes the range from the data now, with the margins of Preferences > Display > Graphs, and writes it in From and to. It no longer follows the data. The axis keeps its direction
plot-axes-decimal-comma = Decimal comma on tick labels
    .hint = Writes 1,5 instead of 1.5 on every axis of this graph, on screen and in exports
plot-axes-show-axis = Show axis
plot-axes-own-scale =
    Own scale
    .hint = Gives this layer its own scale on this side. Unticked, it follows the scale of the layer it covers
plot-axes-show-gridlines = Show gridlines
plot-axes-show-tick-labels = Show tick labels
plot-axes-show-ticks = Show ticks
plot-axes-show-minor-ticks = Show minor ticks
plot-axes-minor-tick-count = Minor ticks per interval
    .auto = Auto
    .hint = Number of small ticks between two main ticks. Leave empty for Auto.
plot-axes-reference-line = Line { $number }
plot-axes-reference-add =
    Add Line
    .hint = Draws a line across the plot at a value of this axis, starting at 0
plot-axes-reference-remove =
    Remove
    .hint = Takes this line out of the list

plot-axes-tick-length = Major tick length (px)
plot-axes-minor-tick-length = Minor tick length (px)
plot-axes-tick-width = Tick width (pt)
plot-axes-tick-mark-color = Tick color
    .auto = Auto (axis color)
plot-axes-label-every = Label every
    .hint = Write only one tick label out of this many, starting with the first. 1 writes them all
plot-axes-label-factor = Multiply labels by
    .hint = Writes each tick label times this number, e.g. 100 shows 0.5 as 50. The data and the range stay as they are. Used on Linear, Reciprocal, Offset Reciprocal, Probability and Logit axes
plot-axes-label-notation = Notation
    .hint = How the tick labels are written. Only the writing changes: the data and the range stay as they are. Not used on Ln and Probit axes
plot-axes-notation-automatic = Automatic
    .hint = The writing of the scale, as it has always been
plot-axes-notation-decimal = Decimal
    .hint = Every number written in full, e.g. 1500000
plot-axes-notation-scientific = Scientific
    .hint = A number and a power of ten, e.g. 1.5×10⁶
plot-axes-notation-engineering = Engineering
    .hint = A number and an SI prefix, e.g. 250k, 1.5M, 3.3µ
plot-axes-label-digits = Significant digits
    .hint = How many significant digits a tick label has in Scientific and Engineering notation, from 1 to 10. Zeros are kept (1.0×10⁶) and the last digit is rounded
plot-axes-top-unit = Unit
    .hint = Writes the top numbers in a unit computed from the bottom axis, point for point: 500 nm sits under 20000 cm⁻¹. The top ticks fall on round values of that unit, so they are not evenly spaced. Direction follows the bottom axis; the top axis carries no curves
plot-axes-top-unit-same = Same as bottom
plot-axes-top-unit-nm-to-wavenumber = nm → cm⁻¹
    .hint = Wavenumber = 10⁷ / wavelength (nm at the bottom, cm⁻¹ at the top)
plot-axes-top-unit-nm-to-ev = nm → eV
    .hint = Energy = 1239.84 / wavelength (nm at the bottom, eV at the top)
plot-axes-top-unit-wavenumber-to-nm = cm⁻¹ → nm
    .hint = Wavelength = 10⁷ / wavenumber (cm⁻¹ at the bottom, nm at the top)
plot-axes-top-unit-wavenumber-to-ev = cm⁻¹ → eV
    .hint = Energy = wavenumber × 1.23984 × 10⁻⁴ (cm⁻¹ at the bottom, eV at the top)
plot-axes-top-unit-ev-to-nm = eV → nm
    .hint = Wavelength = 1239.84 / energy (eV at the bottom, nm at the top)
plot-axes-top-title = Top axis title
    .hint = Written above the top numbers. Empty by default: write the quantity and unit yourself, e.g. Wavenumber / cm⁻¹
plot-axes-tick-direction = Tick direction
plot-axes-tick-out = Outward
plot-axes-tick-in = Inward
plot-axes-tick-both = Both sides
plot-axes-show-mirror = Show mirror axis
    .hint = Same scale as the opposite axis. Only the top one can have a title, with a unit
plot-axes-color = Axis color
    .hint = Axis line, ticks and numbers (unless set in Labels); gridlines use it, faded

# Series tab

plot-series-empty = This graph has no series. Drag columns from a workbook onto it
plot-series-name =
    Name
    .hint = Empty: uses the plotted column's name as is
plot-series-plot-type = Plot type
plot-series-type-unknown = Unknown type (from a newer version)
plot-series-bins = Bins
plot-series-axis = Y axis
    .hint = The vertical axis this series is drawn against. Right moves it to a right Y axis layer, created if needed.
    .disabled = This layer has its own X axis: its curves cannot move to another Y axis
plot-series-axis-full = This plot area already has four layers on top: delete one to add a right Y axis
plot-axis-right-layer = Right (layer { $n })
plot-series-y-error = Y error
    .hint = The column of uncertainties drawn as vertical error bars, whatever the plot type. None: no error bars. By default, the Y Error column to the right of the Y column.
plot-series-x-error = X error
    .hint = The column of uncertainties drawn as horizontal error bars, whatever the plot type. None: no error bars. By default, the X Error column to the right of the Y column.
plot-series-error-none = None
plot-series-bar-width = Width (X units)
plot-series-show = Show series
plot-series-show-in-legend = Show in legend
plot-series-line-section = Line
plot-series-line-color = Color
plot-series-line-style = Line style
plot-series-line-width = Line width (pt)
plot-series-symbol-section = Symbol
plot-series-symbol-shape = Shape
plot-series-symbol-size = Size (pt)
plot-series-symbol-every = Symbol every
    .hint = Draw a symbol on only one point out of this many, starting with the first. 1 draws them all
plot-series-symbol-color = Symbol color

# Series window and groups (#177–#179)

curve-window-title = Series Properties — { $name }
curve-group-name = Group { $number }
curve-group-section = Group
curve-section = Curve
curve-group-curves-section = All curves
curve-colors-section = Colors
curve-group-field = Group
curve-group-none = None
curve-group-new = New group
curve-group-entry = { $group } ({ $count })
curve-group-leave =
    Leave Group
    .hint = Detaches this series from its group; it keeps its current style
    .disabled = This series is not in a group
curve-group-name-field =
    Name
    .hint = Name of the group in the Object Manager and the series list. Leave empty for the automatic name.
curve-group-ungroup =
    Ungroup
    .hint = Turns every series of the group into a single series; each keeps its style
curve-group-delete =
    Delete Group
    .hint = Deletes the group and all its series from the graph
curve-gradient-saved = { $name } ({ $target })
curve-gradient-delete =
    Delete
    .hint = Deletes this saved gradient
    .disabled = Only a saved gradient can be deleted
curve-gradient-name-field =
    Name
    .hint = Name of the gradient
curve-gradient-save =
    Save
    .hint = Saves the custom gradient in the project or for the user
    .disabled = Give the gradient a name first
curve-gradient-field = Gradient
curve-gradient-custom = Custom
curve-gradient-stop = Color { $number }
curve-gradient-add-stop = Add Color
curve-gradient-remove-stop = Remove Color
curve-gradient-blue-red = Blue to Red
curve-gradient-black-red = Black to Red
curve-gradient-black-blue = Black to Blue
curve-gradient-blue-yellow = Blue to Yellow
curve-gradient-green-red = Green to Red
curve-gradient-blue-white-red = Blue to White to Red
curve-gradient-viridis = Viridis
curve-gradient-plasma = Plasma

plot-type-scatter = Scatter
plot-type-line = Line
plot-type-line-symbol = Line + Symbol
plot-type-bar = Bar
plot-type-histogram = Histogram
plot-type-error-bars = Line + Error Bars
plot-type-unknown = Unknown type

plot-line-style-none = None
plot-line-style-solid = Solid
plot-line-style-dashed = Dashed
plot-line-style-dotted = Dotted
plot-line-style-dash-dot = Dash-dot

plot-symbol-none = None
plot-symbol-circle = Circle
plot-symbol-square = Square
plot-symbol-triangle = Triangle
plot-symbol-diamond = Diamond
plot-symbol-plus = Plus (+)
plot-symbol-cross = Cross (×)

# Legend tab

plot-legend-show = Show legend
plot-legend-position = Position
plot-legend-top-left = Top left
plot-legend-top-right = Top right
plot-legend-bottom-left = Bottom left
plot-legend-bottom-right = Bottom right
plot-legend-text-from = Text from
    .hint = The worksheet header row that gives the text of every legend entry. A series name you typed still wins.
legend-text-from-long-name = Long Name
legend-text-from-comments = Comments
legend-text-from-x-prime = x'
legend-text-from-units = Units
legend-text-from-short-name = Short Name
legend-text-from-long-name-units = Long Name (Units)
legend-text-from-long-name-comments = Long Name, Comments
legend-text-from-custom = Custom…
legend-text-from-unknown = Long Name (setting of a newer version)
plot-legend-template = Template
    .hint = Typst text of each legend entry.
plot-legend-template-empty = The template is empty: legend entries have no text.
plot-legend-row-text = Row series
plot-legend-row-number = Row number
plot-legend-row-column-value = Value of column…
plot-legend-row-column = Column
plot-legend-position-dragged = Dragged
plot-legend-text-section = Text
plot-legend-frame-section = Frame
plot-legend-frame-show = Show frame
plot-legend-frame-color = Frame color
    .auto = Auto (text color)
plot-legend-frame-width = Frame width (pt)
plot-legend-background-auto = Auto (background of the layer)
plot-legend-layout-section = Layout
plot-legend-columns = Columns
plot-legend-row-gap = Row gap (pt)
plot-legend-column-gap = Column gap (pt)
plot-legend-swatch-length = Line sample length (pt)

# Color bar section of the Legend tab (#499, #510)

plot-color-bar-show =
    Show color bar
    .hint = Colors the curves of the groups on the bar by their value, and replaces their entries in the legend. Hidden, the curves get their own colors and legend entries back.
plot-color-bar-groups-section = Groups
plot-color-bar-breaks-section = Breaks
plot-color-bar-break-between = { $left } | { $right }
plot-color-bar-group-on =
    On the color bar
    .hint = Colors the curves of this group by their value on the layer's color bar, and takes their entries out of the legend. A group with no gradient gets the first preset.
plot-color-bar-group-break = Break label
    .hint = Typst text written under the bar, right of the value of the break between this group and the next one on the bar. Leave empty for none. Kept with this group.
plot-color-bar-no-series-groups = This layer has no series group. Group its curves first, in the Series window.
plot-color-bar-chain =
    Chain the segments
    .hint = Each segment starts where the previous one ends: groups of 0 to 57 and 0 to 25 are drawn from 0 to 57 and from 57 to 82. The colors do not change.
plot-color-bar-value-section = Value
plot-color-bar-value-from = Value from
    .hint = The worksheet header row that gives the value of every curve. A value with a unit or text (« 57 min ») has no value.
plot-color-bar-row-none = No value
plot-color-bar-scale = Scale
plot-color-bar-scale-linear = Linear
plot-color-bar-scale-log = Log
    .hint = A value of zero or less has no color on a log scale.
plot-color-bar-no-value =
    { $count ->
        [one] { $count } curve has no value
       *[other] { $count } curves have no value
    }
plot-color-bar-look-section = Look
plot-color-bar-position = Position
plot-color-bar-position-dragged = Dragged
plot-color-bar-position-below = Below the frame
plot-color-bar-position-right = Right of the frame
plot-color-bar-orientation = Orientation
    .disabled = Below the frame, the bar is horizontal; right of the frame, vertical
plot-color-bar-orientation-horizontal = Horizontal
plot-color-bar-orientation-vertical = Vertical
plot-color-bar-ticks = Ticks
plot-color-bar-ticks-breaks = Ends and breaks
plot-color-bar-ticks-auto = Automatic
plot-color-bar-title = Title
    .hint = Typst text written under the bar. Leave empty for none.
plot-color-bar-unknown = Default (setting of a newer version)
disabled-color-bar-off = Turn on « Show color bar » first
disabled-color-bar-group-off = Tick the group first: only a group on the bar has a range
curve-color-overrides-gradient = Overrides the group's gradient
curve-color-by-bar = The color comes from the color bar of this layer. Take the group off the bar to set it here (Graph Properties, Legend, Color bar).

# Theme tab

plot-theme-light = Light
plot-theme-dark = Dark
plot-theme-article = Article
plot-theme-presentation = Slides
plot-theme-presentation-dark = Slides Dark
plot-theme-work = Work

# Memo of the Typst syntax, under every title field

plot-variables-memo-header = Variables
plot-variables-col = The same, read from column A of the sheet
plot-variables-note = Axis titles read the X or Y column of the first series, the other texts its Y column; a legend entry reads its own series.
plot-math-memo-header = Math syntax
plot-math-greek = Greek letters λ, Δ
plot-math-subscript = Subscript
plot-math-superscript = Superscript
plot-math-full = Math with several terms
plot-math-upright = Upright text in math
plot-math-format = Text formatting
plot-math-escape = The character itself
plot-math-footer = Text between $ … $ is math, the rest is plain text. This is Typst syntax; full reference: { $url }

# Text on the graph (editor in place) and view of the graph

plot-text-size = Font size (pt)
plot-text-rotation = Rotation (°)
plot-text-align =
    Alignment
    .hint = Aligns the text in its box (set a width with the handles)
plot-text-align-left = Left
plot-text-align-center = Center
plot-text-align-right = Right
plot-text-ok =
    OK
    .hint = Applies the text (Enter)
plot-text-placeholder = Text, $math$
menu-layout-page-mode = Page Layout Mode
    .hint = Edits the figure size and the position and size of each graph with rulers, a grid and handles (Esc leaves)
layout-mode-placement = Grid mode:
    .hint = Regular: graphs sit in columns and rows that share their sizes. Free: each graph has its own position and size. Click to switch (an undo step of its own)
layout-mode-placement-regular = Regular
layout-mode-placement-free = Free
layout-mode-snap = Snap
    .hint = Snaps what you drag to the grid (G). Hold Shift while dragging to go without
layout-mode-step =
    .hint = Grid step. Coarse: 5 mm, 10 pt or 1/4 in. Fine: 1 mm, 1 pt or 1/16 in. Click to switch
    .disabled = The grid step applies while Snap is on: turn Snap on to choose it
layout-mode-step-coarse = Coarse
layout-mode-step-fine = Fine
layout-mode-layer = Graph { $n }
layout-mode-left = X
    .disabled = The grid places the graphs: switch Grid mode to Free to move them
layout-mode-top = Y
    .disabled = The grid places the graphs: switch Grid mode to Free to move them
layout-mode-width = W
    .disabled = Needs a neighbour in the row to trade width with
layout-mode-height = H
    .disabled = Needs a neighbour in the column to trade height with
layout-mode-plot-area = Plot area { $width } × { $height } { $unit }
layout-mode-same-size = Same Size
layout-mode-distribute = Distribute
layout-mode-arrange-regular = The grid places the graphs: switch Grid mode to Free to arrange them
plot-layer-badge = { $n }
    .hint = Makes layer { $n } the target of additions to this graph

# Export

export-dialog-title = Export Graph
export-format = Format
export-include-data = Include data
    .hint = The graph and the workbooks it reads travel with the file: whoever gets the file can open them. A PNG with data from an older version still opens
export-data-svg-only = Only an SVG carries the data
disabled-export-include-data = Only an SVG carries the data
export-choose-file = Export…
    .hint = Chooses where to write the file

## Workbook, Project Manager, notes, colors, console (#45)

# Project Manager
project-manager-title = Project Manager
project-manager-open = Open
    .hint = Opens the selected windows, or brings them to the front if already open
project-manager-close = Close
    .hint = Closes the selected windows, like the close button of their title bar
project-folder-empty = (empty)

# Workbook: stacked column header (left gutter)
column-x-prime = x'
status-x-prime-invalid = x' must be a finite number
column-long-name = Long Name
column-units = Units
column-comments = Comments
workbook-header-formula = F(x)=
# Help of the F(x)= cell (#404): the functions a column formula can call
formula-help-title = Formula Functions
formula-help-icon = Formula Functions
    .hint = Opens the list of the functions you can use in a formula
formula-help-column-function = Function
formula-help-column-example = Example
formula-help-column-meaning = What it does
formula-help-note = Names are not case-sensitive. A column is written by its letter.
formula-help-family-operators = Operators
formula-help-op-arithmetic = Add, subtract, multiply, divide
formula-help-op-power = Power
formula-help-op-comparison = Comparison: 1 if true, 0 if false
formula-help-reference = Column of another sheet, read row by row like an own column (Sheet3!B - 1) or by the column functions (at, max, min, mean, sum, std, integral). Another workbook: [Book2]Sheet5!B. A name with a space is quoted: 'Blanc 2'!B. A transposed sheet Sheet1ᵀ can be written Sheet1T
formula-help-family-powers = Powers and logarithms
formula-help-family-trigonometry = Trigonometry
formula-help-family-error = Error function
formula-help-family-rounding = Sign and rounding
formula-help-family-choice = Choice and comparison
formula-help-family-column = Column values
formula-help-family-constants = Constants
formula-help-exp = e to the power x
formula-help-ln = Natural logarithm
formula-help-log = Base-10 logarithm
formula-help-log2 = Base-2 logarithm
formula-help-logx = Logarithm of x in base b
formula-help-sqrt = Square root
formula-help-root = n-th root of x
formula-help-pow = x to the power y
formula-help-abs = Absolute value
formula-help-sign = Sign: -1, 0 or 1
formula-help-floor = Largest integer not above x
formula-help-ceil = Smallest integer not below x
formula-help-round = x rounded to n decimals, half away from zero (round(1.005, 2) is 1.01)
formula-help-mod = Remainder of x divided by y, with the sign of y (mod(-1e-20, 3) is 3)
formula-help-sin = Sine, x in radians
formula-help-cos = Cosine, x in radians
formula-help-tan = Tangent, x in radians
formula-help-asin = Inverse sine, in radians
formula-help-acos = Inverse cosine, in radians
formula-help-atan = Inverse tangent, in radians
formula-help-atan2 = Angle of the point (x, y), in radians
formula-help-sinh = Hyperbolic sine
formula-help-cosh = Hyperbolic cosine
formula-help-tanh = Hyperbolic tangent
formula-help-erf = Error function
formula-help-erfc = Complementary error function
formula-help-min = The smaller of x and y
formula-help-max = The larger of x and y
formula-help-if = a if the condition c holds, otherwise b
formula-help-pi = The number π
formula-help-at = Value of column B at X = x, by linear interpolation between the two neighboring points. Empty outside the X data. x can be a column; at(B, x, D) reads the X values in column D.
formula-help-max-column = Largest value of column B. Add two X values to keep only the points between them: max(B, x1, x2). A bound of 1/0 means "to the end".
formula-help-min-column = Smallest value of column B. Add two X values to keep only the points between them: min(B, x1, x2). A bound of 1/0 means "to the end".
formula-help-mean = Mean of column B. Add two X values to keep only the points between them: mean(B, x1, x2). A bound of 1/0 means "to the end".
formula-help-sum = Sum of column B. Add two X values to keep only the points between them: sum(B, x1, x2). A bound of 1/0 means "to the end".
formula-help-std = Sample standard deviation (divided by n − 1) of column B, which needs two values. Add two X values to keep only the points between them: std(B, x1, x2). A bound of 1/0 means "to the end".
formula-help-integral = Area under column B by the trapezoid method, the same result as the Integration tool without a baseline. Add two X values to integrate between them: integral(B, x1, x2). A bound of 1/0 means "to the end".
common-metadata = Metadata
workbook-metadata-hide = Hide Metadata Row
common-results = Results
workbook-results-hide = Hide Results Row
column-results-summary = { $name } +{ $others }
    .hint = Shows the results of this column
column-results-title = Results
column-results-title-named = Results of { $name }
column-results-none = This column holds no results
workbook-metadata-summary =
    { $count ->
        [one] { $count } key
       *[other] { $count } keys
    }
    .hint = Shows the file metadata
workbook-metadata-use-as-x-prime = Use as x'
    .hint = Writes this value into the x' row of the column
workbook-metadata-title = Note
workbook-metadata-title-named = Note — { $name }
workbook-metadata-copy = Copy
    .hint = Copies the metadata as text
workbook-metadata-none = No metadata
workbook-original-column-names = Column names
workbook-note-label = Note
column-show-metadata = Show Metadata
    .hint = Opens the Note window of this column: its metadata and your note
    .disabled = Select a single column to show its metadata

# Workbook: column menu (type, role, plot)
column-role = Role
workbook-role-x = X
workbook-role-y = Y
workbook-role-x2 = X2
workbook-role-y2 = Y2
workbook-role-x3 = X3
workbook-role-y3 = Y3
workbook-role-x4 = X4
workbook-role-y4 = Y4
workbook-role-z = Z
column-role-x-error = X Error
column-role-y-error = Y Error
workbook-role-label = Label
workbook-role-none = None
workbook-plot-menu = Plot
workbook-send-to-graph = Send to { $graph }
    .hint = Adds the selected columns to an open graph
workbook-send-to-graph-menu = Send to Graph
    .hint = Adds the selected columns to an open graph

# Workbook: grid, sheet tabs, empty states
workbook-column-add = Add Column
workbook-grid-no-columns = No columns in this sheet. Right-click here and choose Add Column
grid-entry-row-marker = *
grid-entry-row-hint = Type here to add a row
workbook-no-worksheets = This workbook has no sheets. Use Add Sheet in the sheet tabs
workbook-worksheet-add = Add Sheet
action-rename-sheet = Rename
    .hint = Edit the sheet name
action-duplicate-sheet = Duplicate
    .hint = Add a copy of this sheet, with its columns
action-reset-sheet-column-widths = Reset Column Widths
    .hint = Puts every column of this sheet back to the default width
    .disabled = Columns are already at the default width
action-delete-sheet = Delete
    .hint = Removes this sheet and its columns; Undo brings them back
    .disabled = A workbook must keep at least one sheet
sheet-copy-name = { $name } copy { $number }
sheet-invalid = { $id } is not a sheet of this project
sheet-rename-empty = A sheet name cannot be empty; “{ $name }” kept
sheet-rename-taken = A sheet named “{ $name }” already exists in this workbook; “{ $old }” kept
sheet-delete-last = A workbook must keep at least one sheet
sheet-delete-used = Sheet deleted; it was plotted by { $graphs }. Undo brings it back
note-deleted = This note was deleted

# Script console
script-title = Python Script
script-run = Run
script-stop = Stop
script-running = Running…
script-not-run = Not run yet. Write a script, then click Run
script-stdout = Standard output
script-stderr = Error output
script-traceback = Traceback
script-no-output = (no output)

# Color picker
color-none = No color (transparent)
color-none-swatch = No color (transparent, no background in exports)
color-custom = Custom color
    .hint = Picks any color and its opacity, and saves it
color-shades-dark = Darker shades
color-shades-light = Lighter shades
color-section-text = Text colors
color-section-light-backgrounds = No color (default) and light backgrounds
color-section-dark-backgrounds = Dark backgrounds (auto text is white)
color-saved-project = Saved in project
color-saved-user = My colors (all projects)
color-saved-remove-hint = Right-click to remove
color-save = Save Color
    .hint = Adds the current color to the saved colors
color-target-project = In project
color-target-user = In my colors
color-shape-square = Square
color-shape-wheel = Wheel
color-opacity = Opacity (%)
color-rgb = RGB
color-hsl = HSL
color-hex = Hex
    .hint = #RRGGBB, or #RRGGBBAA with opacity
color-channel-red = R
color-channel-green = G
color-channel-blue = B
color-channel-hue = H (°)
color-channel-saturation = S (%)
color-channel-lightness = L (%)
color-palette-stokesforge = StokesForge (default)
color-palette-tableau = Tableau 10
color-palette-okabe-ito = Okabe-Ito (colorblind-safe)
color-palette-brewer-set1 = ColorBrewer Set1
color-palette-brewer-dark2 = ColorBrewer Dark2
color-palette-brewer-paired = ColorBrewer Paired
color-palette-viridis = Viridis (gradient)
color-palette-plasma = Plasma (gradient)
color-palette-grayscale = Grayscale (gradient)

## Toolbars (#60)

toolbar-file = File
    .hint = Shows or hides the File toolbar
status-toolbars-not-saved = Could not save the toolbar layout: { $detail }

toolbar-tools = Tools
    .hint = Shows or hides the toolbar of the active window
    .disabled = Bring a graph window to the front first
tool-pointer = Pointer
    .hint = Drag to move and resize texts and objects; Ctrl + drag or middle-click + drag pans the view; Ctrl + wheel zooms
tool-zoom = Zoom
    .hint = Drag a rectangle to zoom in on it; Ctrl + drag or middle-click + drag pans the view
tool-text = Text
    .hint = Click in the plot area to add a text
tool-rectangle = Rectangle
    .hint = Drag in the plot area to draw a rectangle
tool-ellipse = Ellipse
    .hint = Drag in the plot area to draw an ellipse
tool-line = Line
    .hint = Drag in the plot area to draw a line
tool-arrow = Arrow
    .hint = Drag in the plot area to draw an arrow; the head is where you release
toolbar-plot-selection = Plot Selection
    .hint = Plots the selected columns in a new graph
    .disabled = Select columns in the sheet first
toolbar-text = Text format
    .hint = Shows or hides the text format toolbar of the active graph
toolbar-edit = Edit
    .hint = Shows or hides the Edit toolbar
format-disabled = Select a text in the graph, or edit one, to format it. Titles and the legend only take a font and a size
format-object-disabled = Select an object in the graph to format it
format-object-line-color = Line color
    .hint = Sets the color of the selected object's line
format-object-fill-color = Fill color
    .hint = Sets the fill of the selected rectangle or ellipse; the opacity is set in the color picker
format-object-no-fill = No fill
format-object-line-width = Line width (pt)
    .hint = Sets the width, in points, of the selected object's line
format-bold = Bold
    .hint = Wraps the selected text in bold tags; press again to remove them
format-italic = Italic
    .hint = Wraps the selected text in italic tags; press again to remove them
format-subscript = Subscript
    .hint = Lowers the selected text
format-superscript = Superscript
    .hint = Raises the selected text
format-math = Math
    .hint = Writes the selected text as math
format-font = Font
    .hint = Sets the font of the whole text box, math included. A system font changes the figure on a computer that lacks it
format-font-default = Graph font
format-font-embedded = Included with StokesForge
format-font-system = Installed on this computer
font-list-no-match = No font name contains "{ $text }". Clear the text to see all fonts.
format-size = Size
    .hint = Sets the size, in points, of the selected text
format-color = Text color

action-object-manager = Object Manager
    .hint = Show or hide the objects of the active graph.
object-manager-no-graph = No graph is active. Click a graph to see its objects
object-manager-visibility = Show or hide this content. Hidden series are excluded from the legend and automatic axis limits.
object-manager-layer = Layer { $index }
object-manager-group = Series
object-manager-axes = Axes
object-manager-show-axes = Show Axes
    .hint = Lists the axes of each layer in the Object Manager. Does not change their visibility on the graph. Not listed by default.

object-manager-show-titles = Show Titles and Legend
    .hint = Lists the graph title and, under each layer, its titles, legend and color bar in the Object Manager. Does not change their visibility on the graph. Listed by default.

object-manager-show-objects = Show Objects
    .hint = Lists the free objects of each layer (free texts, shapes) in the Object Manager. Does not change their visibility on the graph. Listed by default.

menu-selected-content = Selection
    .disabled = Select a curve, a text or an object first
action-rename-series = Rename
action-rename-group = Rename
action-group-series =
    Group
    .hint = Gathers the selected series into one series group
action-ungroup-series =
    Ungroup
    .hint = Turns every series of this group into a single series; each keeps its style
action-select-group-series =
    Select Members
    .hint = Selects the group and shows the handles of all its series
action-move-series-up = Move Up
action-move-series-down = Move Down
action-show-content = Show
action-hide-content = Hide
action-hide-legend = Hide Legend
action-show-in-legend = Show in Legend
    .hint = Lists the curve in the legend; unticked, the curve stays on the graph
    .color-bar = The color bar of this layer replaces the line of this curve in the legend
action-delete-content = Delete
object-properties-title = Object Properties
object-coordinate = { $coordinate }
history-plot-visibility = Change Visibility
history-plot-rename-series = Rename Series
history-plot-reorder-series = Reorder Series
history-plot-remove-series = Delete Series
history-plot-remove-text = Delete Text
history-plot-remove-object = Delete Object
history-plot-reorder-object = Reorder Object
history-plot-rename-group = Rename Group
history-plot-dissolve-group = Ungroup Series
history-plot-group-series = Group Series
history-plot-remove-group = Delete Group
history-plot-reorder-group = Reorder Group
history-plot-closed-frame = Change Closed Frame
history-plot-add-cell = Add Layer Beside
history-plot-remove-cell = Delete Layer
history-plot-resize-cell = Resize Plot Area
history-plot-bring-layer-to-front = Bring Layer to Front
history-plot-send-layer-to-back = Send Layer to Back
history-plot-layer-background = Change Layer Background
history-plot-move-layer = Move Layer
history-plot-resize-layer = Resize Layer
history-plot-resize-figure = Resize Figure
history-plot-align-layers = Align Layers
history-plot-match-layer-size = Match Layer Size
history-plot-distribute-layers = Distribute Layers
history-plot-layer-placement = Change Layer Placement
history-plot-legend-text = Change Legend Text
history-plot-color-bar = Change Color Bar
history-plot-fit-page = Fit Page to Layout
history-plot-fit-layout = Fit Layout to Page
history-plot-widen-ranges = Widen Axis Ranges
history-plot-update-base = Update Base

# Fixed panels and detached windows (#100)
panel-expand = Expand the panel
panel-collapse = Collapse the panel
panel-detach = Detach into a separate window
    .disabled = Not available while a column is being picked
panel-reattach = Reattach to the main window
    .disabled = Not available while a column is being picked
window-header-show-workbook = Show the workbook contents
window-header-hide-workbook = Hide the workbook contents
window-header-show-graph = Show the graph contents
window-header-hide-graph = Hide the graph contents
window-header-close = Close the window
window-header-detach = Detach into a separate window
    .disabled = Not available while a column is being picked
window-header-reattach = Reattach to the main window
    .disabled = Not available while a column is being picked
window-header-maximize = Maximize the window

history-macro-paste-objects = Paste Objects
history-macro-duplicate-objects = Duplicate Objects
history-macro-delete-objects = Delete Objects
history-macro-move-objects = Move Objects

object-rename-empty = The name is empty; the previous name was kept
object-clipboard-invalid = The clipboard contains no valid StokesForge objects
error-move-into-itself = A folder cannot be moved into itself or one of its subfolders. Pick another destination
error-move-name-taken = Nothing was moved: "{ $name }" already exists in the destination folder. Rename one of them first
object-delete-used = Deleted; its data was used by { $graphs }. Undo brings it back

action-rename-project-object = Rename
action-duplicate-project-object = Duplicate
action-delete-project-object = Delete

history-macro-rename-objects = Rename Objects

object-clipboard-use-manager = Select a folder or object in Project Manager to paste these objects

action-show-graph-data = Show Data

## Copying the graph to another application (#149)

error-clipboard-empty = There is nothing to copy
error-clipboard-unsupported = This display cannot receive a copied graph ({ $display })
error-clipboard-backend = Could not copy the graph: { $detail }

# View settings of the Object Manager (#139).
object-manager-default-expansion = Expand by Default
    .hint = Only sets the initial state of new groups; groups already expanded or collapsed keep their state
object-manager-expand-layers = Layers
object-manager-expand-plots = Plot groups
object-manager-titles = Titles and Legend
object-manager-graph-title = Graph Title
object-manager-layer-title = Layer Title
object-manager-objects = Objects
object-manager-reset = Reset Settings
    .hint = Restores the Object Manager settings to their defaults without changing the current state of groups

project-manager-selection-needed = Select at least one object first

history-add-calculation = Add { $kind } Calculation
history-edit-calculation = Edit { $kind } Calculation
history-delete-calculation = Delete { $kind } Calculation
history-detach-calculation = Detach { $kind } Calculation
history-delete-calculation-any = Delete Calculation
history-detach-calculation-any = Detach Calculation
analysis-kind-baseline = Correction
analysis-kind-correct = Reference
analysis-kind-integrate = Integration
analysis-kind-fit = Fit
analysis-kind-peaks = Peak Decomposition
analysis-kind-reconvolution = Reconvolution
analysis-kind-direct-deconvolution = Direct Deconvolution
error-model-calculated-column-read-only = This column is produced by a calculation. Detach it from the calculation to edit its values
error-model-transpose-no-x-prime = Column { $letter } ({ $name }) has no x' value. Set one to transpose a row
error-model-transpose-value-not-found = { $value } is not found in column { $letter } ({ $name })
error-model-transpose-no-x-column = Column { $letter } ({ $name }) has no X column to find { $value } in
error-model-transpose-no-x-value = { $source } gives no X value to follow: a Y column has no X column, or these rows hold no number in it
error-model-transpose-value-duplicated = { $value } is on several rows of column { $letter } ({ $name })
error-model-transpose-x-disagrees = On row { $row }, column { $letter } ({ $name }) holds { $value } and column { $other_letter } ({ $other_name }) holds { $other_value }
error-model-transpose-source-reads-it = Column { $letter } of { $source } calculates from { $sheet }. Remove that formula to follow
error-model-calculation-reads-following-sheet = { $sheet } follows { $source }, so { $source } cannot calculate from it. Uncheck Recalculate automatically on { $sheet } first
error-model-transpose-not-numeric = Column { $letter } ({ $name }) contains text, so the row cannot be transposed

## Analysis — names of the columns an operation produces (#181)
analysis-output-baseline-corrected = { $name } ({ $column }-corr)
analysis-output-corrected = { $name } (corrected)
analysis-output-baseline = Baseline of { $column }
analysis-output-cumulative = Cumulative integral of { $column }
analysis-output-normalized = Normalized integral of { $column }
analysis-output-fit = { $name } (fit)
analysis-output-residuals = { $name } (resid.)
analysis-output-peak = Peak { $index } of { $column }
analysis-output-background = Background of { $column }
analysis-output-peaks-sum = Sum of peaks of { $column }
analysis-output-component = Exponential { $index } of { $column }
analysis-output-reference = Reference { $index } of { $column }
analysis-output-deconvolved = { $name } (deconvolved)

## Analysis — errors of a calculation (#181)
error-analysis-not-enough-points = Only { $found } usable points, at least { $needed } are needed. Check the range and the data
error-analysis-duplicate-x = Two points share the same X value. Remove or average the duplicates first
error-analysis-bad-expression = The model expression is invalid: { $detail }
error-analysis-no-free-parameter = Every parameter is fixed. Free at least one parameter
error-analysis-empty-bounds = The bounds of { $name } are inverted (minimum { $min } is above maximum { $max }). Fix the bounds
error-analysis-non-finite-model = The model gives no valid value with the starting values. Change the starting values
error-analysis-model-not-evaluable = The model cannot be evaluated around the current values: its slope is not a number. Check the expression, the bounds and the starting values
error-analysis-singular-system = The data do not determine the parameters. Fix a parameter or widen the range
error-analysis-not-converged = The fit did not converge after { $iterations } iterations. Change the starting values or the model
error-analysis-not-enough-anchors = The baseline needs at least { $needed } anchor points, { $found } given
error-analysis-zones-too-small = The background zones hold { $found } points, { $needed } are needed for degree { $degree }. Widen the zones or lower the degree
error-analysis-duplicate-anchor = Two anchor points share the same X value. Move one of them
error-analysis-spline-out-of-range = The spline cannot be computed: the gaps between anchor points are too uneven. Move or remove an anchor point
error-analysis-empty-reference = The reference column has no usable value. Choose another column
error-analysis-empty-response = The instrument response has no usable signal. Choose another column
error-analysis-empty-range = The range holds no point. Widen it
error-analysis-invalid-parameter = The value of { $name } is invalid
error-analysis-length-mismatch = A series and its X column do not have the same number of rows
error-analysis-custom-model-y-too-large = Y values are too large for a custom model. Divide Y first
error-analysis-baseline-out-of-range = The baseline slope or intercept is beyond the range of numbers. Move the two points closer to the data or rescale X or Y first
error-analysis-model-x-out-of-range = X values are too large or too small for this model. Rescale X first
error-analysis-fitted-value-out-of-range = A fitted value is beyond the range of numbers. Rescale X or Y first
error-analysis-output-unwritable = A result column no longer accepts the result. Delete that column or detach the calculation
error-analysis-no-peak = No peak to fit. Place a peak on the preview or lower the minimum prominence
error-analysis-bad-sigma = The error column holds a missing, zero or negative value. Fix it or turn weighting off
error-analysis-bad-signal = This signal cannot be deconvolved: its mean is not positive or its X steps are too uneven. Check the data
error-analysis-bad-components = The number of components must be between 1 and 4
error-analysis-bad-degree = The degree must be between 1 and 9
error-analysis-bad-iterations = The number of iterations must be between 1 and 5000
error-analysis-bad-noise = The noise ratio must be a positive number
error-analysis-bad-max-peaks = The maximum number of peaks is 100
error-analysis-expr-empty = The expression is empty
error-analysis-expr-unexpected-char = Unexpected character '{ $symbol }' at position { $position }
error-analysis-expr-unexpected-end = The expression ends too early (position { $position })
error-analysis-expr-unexpected-token = Unexpected symbol at position { $position }
error-analysis-expr-unbalanced = Unbalanced parentheses (position { $position })
error-analysis-expr-bad-number = Malformed number at position { $position }
error-analysis-expr-too-deep = Expression nested too deeply (position { $position })
error-analysis-expr-unknown-function = Unknown function { $name } at position { $position }
error-analysis-expr-wrong-arguments = Function { $name } takes { $expected } argument(s), { $found } given (position { $position })

## Analysis — status messages and what is missing (#181)
status-analysis-no-series = Select at least one Y column to analyze
status-analysis-gone = This calculation no longer exists
status-analysis-recalculated = Calculations recalculated
analysis-title = { $kind } of { $column }
analysis-issue-no-series = Select at least one Y column
analysis-issue-needs-reference = Choose a reference column
analysis-issue-needs-response = Choose the instrument response column
analysis-issue-needs-points =
    { $needed ->
        [one] Place at least { $needed } point ({ $have } placed)
       *[other] Place at least { $needed } points ({ $have } placed)
    }
analysis-issue-needs-zone = Draw at least one background zone
analysis-issue-no-parameter = The model has no parameter
analysis-issue-bad-model = The model is invalid: { $detail }
analysis-issue-missing-column = A column of this calculation no longer exists

## Analysis — menu (#181)
menu-analysis = Analysis
analysis-block-type = Analysis type
action-analysis-open-data-manipulation = Data Manipulation…
    .hint = Opens the Data Manipulation window: baseline corrections, mathematical or by a reference, which can replace the original data
action-analysis-open-fitting = Fitting…
    .hint = Opens the Fitting window: fits a model to the data
action-analysis-open-peaks = Peaks and Deconvolution…
    .hint = Opens the Peaks and Deconvolution window: peak decomposition, reconvolution and direct deconvolution
action-analysis-open-integrate = Integrate…
    .hint = Opens the Integrate window: areas over ranges and the cumulative integral
analysis-category-data-manipulation = Data Manipulation
analysis-category-fitting = Fitting
analysis-category-peaks = Peaks and Deconvolution
analysis-category-integrate = Integrate
analysis-needs-y = Select at least one Y column first
analysis-baseline-linear = Linear…
    .hint = Subtracts or divides by a straight line through two points
analysis-baseline-polynomial = Polynomial…
    .hint = Fits a polynomial on background zones, then subtracts or divides it
analysis-baseline-anchors = Anchor Points…
    .hint = Subtracts or divides by a curve through anchor points you place
action-analysis-correct = Reference Correction…
    .hint = Divides, multiplies or subtracts a reference column, interpolated on the data
action-analysis-integrate = Integrate…
    .hint = Computes areas over one or several ranges, and the cumulative integral
analysis-fit-linear = Linear…
    .hint = Fits a straight line
analysis-fit-polynomial = Polynomial…
    .hint = Fits a polynomial
analysis-fit-exponential = Exponential…
    .hint = Fits a decaying exponential
analysis-fit-exponential-offset = Exponential with Plateau…
    .hint = Fits a decaying exponential that settles on a constant plateau
analysis-fit-exponential2 = Two Exponentials…
    .hint = Fits the sum of two decaying exponentials and a constant plateau
analysis-fit-logarithm = Logarithm…
    .hint = Fits a logarithm
analysis-fit-power = Power…
    .hint = Fits a power law
analysis-fit-gaussian = Gaussian…
    .hint = Fits a Gaussian peak
analysis-fit-lorentzian = Lorentzian…
    .hint = Fits a Lorentzian peak
analysis-fit-custom = Custom Model…
    .hint = Fits a model expression you write, with its own parameters
action-analysis-peaks = Decompose Peaks…
    .hint = Fits several peaks at once, found automatically or placed by hand
action-analysis-reconvolution = Reconvolution…
    .hint = Fits exponentials convolved with the instrument response
action-analysis-direct = Direct Deconvolution…
    .hint = Recovers the signal before the instrument response, without a model
action-analysis-recalculate-stale = Recalculate Out of Date
    .hint = Recalculates every calculation whose data changed
    .disabled = Everything is up to date

## Analysis — recent analyses (#249)
analysis-recent-entry = { $rank } { $label }…
analysis-recent-hint = Opens the window with the same settings. Ctrl+click runs it on the current selection
analysis-recent-hint-replace = Opens the window with the same settings. Ctrl+click replaces the original data of the current selection; Ctrl+Z undoes it
analysis-recent-baseline-constant = Constant Baseline
analysis-recent-baseline-linear = Linear Baseline
analysis-recent-baseline-polynomial = Polynomial Baseline
analysis-recent-baseline-anchors = Anchor Points Baseline
analysis-recent-correct = Reference Correction
analysis-recent-integrate = Integrate
analysis-recent-fit = { $model } Fit
analysis-recent-peaks = Decompose Peaks
analysis-recent-reconvolution = Reconvolution
analysis-recent-direct = Direct Deconvolution
analysis-recent-subtract = Subtract
analysis-recent-divide = Divide
analysis-recent-multiply = Multiply
analysis-recent-degree = degree { $degree }, { $op }
analysis-recent-degree-only = degree { $degree }
analysis-recent-detail = { $name } ({ $detail })
status-analysis-replaced = Original data replaced by { $label } · Ctrl+Z to undo
action-calculation-edit = Edit Calculation…
    .hint = Reopens the calculation that produced this column
action-calculation-recalculate = Recalculate
    .hint = Refreshes the output columns from the current data
    .disabled = This calculation is up to date
action-calculation-detach = Detach from Calculation
    .hint = Keeps the columns as ordinary columns and removes the calculation
action-calculation-delete = Delete Calculation…
    .hint = Deletes the calculation, with or without its columns

## Analysis — names of calculated values (#181)
analysis-value-area = Area { $index }
analysis-value-area-from = Area { $index }: from
analysis-value-area-to = Area { $index }: to
analysis-value-area-total = Total area
analysis-value-out-of-reference = Points outside the reference
analysis-value-points = Points used
analysis-value-r-squared = R²
analysis-value-reduced-chi2 = Reduced χ²
analysis-value-dof = Degrees of freedom
analysis-value-tau-amplitude = τ (amplitude-weighted)
analysis-value-tau-intensity = τ (intensity-weighted)
analysis-value-noise-ratio = Noise ratio
analysis-value-baseline-points = Baseline points
analysis-value-baseline-slope = Baseline slope
analysis-value-baseline-intercept = Baseline intercept
analysis-value-peak-height = Peak { $index }: height
analysis-value-peak-center = Peak { $index }: center
analysis-value-peak-fwhm = Peak { $index }: FWHM
analysis-value-peak-fwhm-gauss = Peak { $index }: Gaussian FWHM
analysis-value-peak-fwhm-lorentz = Peak { $index }: Lorentzian FWHM
analysis-value-peak-area = Peak { $index }: area
analysis-value-peak-area-percent = Peak { $index }: area (%)
analysis-value-background-y0 = Background: offset
analysis-value-background-slope = Background: slope

## Analysis — preview (#181)
analysis-preview-residuals = Residuals
analysis-preview-average = Average over { $count } points

## Analysis — window (#181)
analysis-window-new = New analysis: { $kind }
analysis-window-edit = Edit calculation: { $kind }
analysis-apply-create = Create
    .hint = Runs the calculation and writes its columns
analysis-apply-update = Update
    .hint = Applies the new settings and rewrites the columns
analysis-block-input = Input
analysis-block-output = Output
analysis-series-previous = Previous series
analysis-series-next = Next series
analysis-series-position = Series { $current } of { $total }
analysis-field-reference = Reference column
analysis-field-response = Instrument response
analysis-field-no-candidate = No other Y column in this workbook
analysis-pick-refused-not-found = No such column in the project
analysis-pick-refused-not-column = This is not a column
analysis-pick-refused-not-y = Only a Y column can be used, not an X or another role
analysis-pick-refused-text = This column holds text, not numbers
analysis-pick-refused-empty = This column is empty
analysis-pick-refused-series = This column is one of the analysed series
analysis-pick-refused-own-output = This column is a result of this calculation: it would read itself
analysis-pick-refused-analysis-data = This column is a stored copy of the analysis data
analysis-field-path-hint = Type a column path such as [Book2]Sheet1!B
analysis-pick-button = Pick in Workbook
    .hint = Hides this window so that you can click a column in any workbook
analysis-pick-prompt-reference = Reference column: select a column in any workbook
analysis-pick-prompt-response = Instrument response: select a column in any workbook
analysis-pick-selected = Selected: { $name }
analysis-pick-use = Use This Column
    .disabled = Select a column first
analysis-pick-escape = Press Esc to cancel
analysis-field-auto = auto
analysis-field-to = to
analysis-field-range = Range
analysis-field-remove = Remove
analysis-field-clear-range = Clear the range (use all data)
analysis-field-add-range = Add Range
    .hint = Adds a range you can type; you can also drag across the preview with the Zone tool
analysis-baseline-shape-line = Straight line through two points
analysis-baseline-shape-zones = Polynomial on background zones
analysis-baseline-shape-anchors = Curve through anchor points
analysis-baseline-hint-line = Click two points on the preview
analysis-baseline-hint-anchors = Click anchor points on the preview; right-click removes one. Hold Shift to snap to the curve
analysis-baseline-hint-zones = Drag across the preview to mark the zones where there is only background
analysis-baseline-segments = Segments
analysis-baseline-spline = Spline
analysis-baseline-degree = Degree
analysis-baseline-subtract = Subtract
analysis-baseline-divide = Divide
analysis-correct-hint = The reference is interpolated on the X values of the data; points outside it stay empty
analysis-correct-divide = Divide
analysis-correct-multiply = Multiply
analysis-correct-subtract = Subtract
analysis-integrate-hint = Without a range, the whole curve is integrated. Drag across the preview to add ranges
analysis-integrate-zero = Area down to zero
analysis-integrate-line = Area above the line between the bounds
analysis-model-linear = Linear
analysis-model-polynomial = Polynomial
analysis-model-exponential = Exponential
analysis-model-exponential-offset = Exponential with Plateau
analysis-model-exponential2 = Two Exponentials
analysis-model-logarithm = Logarithm
analysis-model-power = Power
analysis-model-gaussian = Gaussian
analysis-model-lorentzian = Lorentzian
analysis-model-custom = Custom model
analysis-fit-auto = Auto
    .hint = Fills the starting values with an estimate from the data shown
analysis-fit-model = Model
analysis-fit-degree = Degree
analysis-fit-custom-hint = Write y as a function of x; every other name becomes a parameter
analysis-fit-weighted = Weight by the error column
    .hint = Uses the error column of each series as the standard deviation of its points
analysis-param-initial = Start
analysis-param-fixed = Fixed
analysis-param-min = Min
analysis-param-max = Max
analysis-param-shared = Shared
    .hint = A shared parameter has one value for all series (global fit)
analysis-peaks-shape = Peak shape
analysis-peaks-voigt = Voigt
analysis-peaks-background = Background
analysis-peaks-bg-none = None
analysis-peaks-bg-constant = Constant
analysis-peaks-bg-linear = Linear
analysis-peaks-link-widths = Same width for all peaks
analysis-peaks-center-window = Keep positions within ±
    .hint = Each peak center stays within this distance of the position you placed or that was detected
analysis-peaks-hint = Click the preview to place the peaks yourself; without any, they are detected
analysis-peaks-seed = Peak { $index } at
analysis-peaks-prominence = Minimum prominence (%)
    .hint = Share of the data range a peak must stand out by to be detected
analysis-peaks-max = Maximum peaks
analysis-reconv-hint = Fits a sum of exponentials convolved with the instrument response
analysis-reconv-components = Exponentials
analysis-reconv-shift = Response shift
analysis-reconv-fit-shift = Fit the shift
analysis-reconv-background = Background
analysis-reconv-bg-none = None
analysis-reconv-bg-before-rise = Before the rise
analysis-reconv-bg-fitted = Fitted
analysis-reconv-rise-limit = Rise at
    .hint = Where the signal starts to rise. Leave empty to find it from the response: read back from its peak, the point where it leaves its floor by 1% of its height, moved by the shift. The background is the mean of the signal before it.
analysis-reconv-subtract-floor = Subtract the response floor
    .hint = Removes the constant level under the instrument response (dark counts, stray light) before it is normalized: the mean of its points before its own rise. Values that fall below 0 are kept, except in Richardson-Lucy. Without this, that level is read as a slow decay.
analysis-reconv-response-rise-limit = Response rise at
    .hint = Where the response starts to rise, in its own X. Leave empty to find it: read back from its peak, the point where it leaves its floor by 1% of its height. The floor is the mean of the response before it.
analysis-reconv-bkg-locked = The Background choice sets this value. Choose Fitted to edit it.
analysis-direct-hint = Recovers the signal before the instrument response, without a model
analysis-direct-richardson-lucy = Richardson-Lucy
analysis-direct-wiener = Wiener
analysis-direct-iterations = Iterations
analysis-direct-noise = Noise ratio
analysis-output-to-graph = Add to graph
    .hint = Plots the new columns on the graph that shows this curve, in the same undo step
analysis-output-auto = Recalculate automatically
    .hint = Recalculates whenever the source data change; otherwise the columns are marked out of date
analysis-output-low-r2 = Warn when R² is low
    .hint = Opens a dialog after a calculation when the R² of a fit is very low
analysis-r2-low-hint = Low R²: the model may not describe the data well
analysis-output-heavy = A large batch: recalculating each change can be slow
analysis-tool-points = Point
    .hint = Click to place a point; Shift snaps to the curve, Shift + wheel sets the averaging
analysis-tool-zone = Zone
    .hint = Drag to mark a zone or a range
analysis-preview-navigation = Ctrl + wheel zooms, Ctrl + drag moves the view, double-click resets
analysis-warning-step-not-uniform = The X step is not constant: the result may be inaccurate
analysis-warning-irf-step = The response has a different X step than the data
analysis-warning-negative-clipped = { $count } negative points were set to zero
analysis-warning-not-converged = The fit did not converge: the model does not reach the data, check the starting values
analysis-warning-undetermined = { $count } parameter(s) are not determined by the data: no uncertainty is given
analysis-warning-irf-truncated = The response is cut off above 1% of its peak: the missing tail is taken as zero, the lifetimes may be biased
analysis-warning-bridged-reference-gap = { $count } point(s) were interpolated across an empty cell of the reference column
analysis-warning-division-by-zero = { $count } division(s) by zero were left empty
analysis-warning-signal-rescaled = Very large Y values: calculated at another scale, the result is exact
analysis-warning-reduced-chi2-too-large = Reduced χ² too large to be stored: cell left empty
analysis-warning-no-response-point-before-rise = No response point before its rise: no floor was subtracted
analysis-warning-no-point-before-rise = No signal point before the rise of the response: the background is 0
analysis-warning-shifted-x = The constrained polynomial was fitted on X values far from 0: precision may be low. Subtract the mean of X first
stale-series-hint = Out of date: its calculation needs to be recalculated
stale-export-title = Out-of-date data
stale-export-message = This graph shows { $count } calculation(s) that are out of date.
stale-export-anyway = Export Anyway
    .hint = Exports the graph as shown, with grey curves and a warning mark
stale-export-without-warning = Export Without Warning
    .hint = Exports the graph with normal colors and no warning mark
stale-export-recalculate = Recalculate and Export
    .hint = Brings the calculations up to date first, then exports
analysis-calculating = Calculating…
analysis-skipped-rows = { $count } rows without a valid X, Y or error were ignored
analysis-delete-title = Delete calculation
analysis-delete-confirm = Delete the calculation “{ $name }”?
analysis-delete-columns = Its columns can stay as ordinary columns ({ $count } now).
analysis-delete-accept = Delete
    .hint = Deletes the calculation; its columns stay as ordinary columns
analysis-delete-with-columns = Delete with Columns
    .hint = Deletes the calculation and the columns it wrote
analysis-field-x = X
analysis-field-y = Y
analysis-fit-custom-example = a*exp(-x/b)+c

## Results pane (#181)
results-title = Results ({ $count })
results-expand = Show the results
results-collapse = Hide the results
results-scope-sheet = This sheet
results-scope-book = Workbook
results-empty = No results here. Run a calculation from the Analysis menu
results-no-values = This calculation holds no values yet. Use Recalculate to fill them.
results-stale-suffix = { $title } (out of date)
results-replace-hint = The correction overwrites the original data.
results-row = { $kind } · { $place }

## Analysis — out-of-date columns (#181)
analysis-stale-manual = Out of date: the source data changed. Recalculate to update this column
analysis-stale-input-missing = Out of date: a source column was deleted. Edit the calculation or detach this column
analysis-stale-failed = Out of date: the last recalculation failed ({ $detail })

## File system errors (#216)

error-io-not-found = File or folder not found
error-io-permission-denied = Access denied
error-io-already-exists = It already exists
error-io-storage-full = The disk is full
error-io-read-only = The location is read-only
error-io-invalid-data = The content is invalid
error-io-invalid-input = Invalid location or name
error-io-interrupted = The operation was interrupted
error-io-unexpected-eof = The file ends unexpectedly
error-io-is-directory = This is a folder, not a file
error-io-not-directory = This is a file, not a folder
error-io-timed-out = The operation timed out
error-io-other = { $detail }

## Status bar messages (#216)

error-window-geometry = Could not update the window position: { $cause }
error-column-width = Could not save the column width: { $cause }
error-plot-settings-cancel = Could not cancel the graph properties: { $cause }
error-plot-settings-undo-group = Changes to the graph properties cannot be undone together: { $cause }
error-preferences-not-saved = Could not save the preferences: { $cause }
error-folder-not-utf8 = This folder cannot be kept as a default: its name is not valid text. Choose another folder
error-folder-open = Could not open the folder: { $cause }
error-colors-session-only = Saved colors will last for this session only: { $cause }
error-script-vanished = The script engine stopped unexpectedly. Run the script again
error-save-script-running = Wait for the script to finish before saving
error-drop-plot-settings-open = Apply or cancel the graph properties before dropping files
error-import-running = An import is already running
status-import-progress = Importing… { $done } of { $total } { $total ->
    [one] file
   *[other] files
    }
error-import-start = Could not start the import: { $cause }
error-import-stopped = The import stopped before the end
error-import-nothing-to-reopen = There is no import to reopen
status-import-reopened-undone = Last import undone. Adjust its settings, then run it again
status-import-reopened-kept = Adjust the last import settings, then run it again. The previous import stays in place
status-template-exported = Template exported to { $path }
error-template-export = Could not export the template: { $cause }
status-template-imported = Template “{ $name }” imported
error-template-import-not-saved = Template imported but not saved: { $cause }
error-template-name-required = Give the template a name to save it
error-template-save = Could not save the template: { $cause }
status-template-saved = Template “{ $name }” saved
status-template-deleted = Template “{ $name }” deleted
error-import-choose-file-first = Choose a file before detecting the header
error-export-unknown-format = Unknown export format for { $path }. Choose .svg, .pdf or .png
status-graph-exported = Graph exported to { $path }
status-graph-exported-data = Graph and its data exported to { $path }
status-graph-exported-without-data = Graph exported to { $path } without its data: { $cause }
error-sheet-gone = This sheet is no longer in the project
error-sheet-no-workbook = This sheet is not in a workbook
error-column-gone = This column is no longer in the project
error-workbook-no-folder = This workbook is not in a folder
error-graph-gone = This graph is no longer in the project
error-layers-full = There are already four overlaid layers in this graph
error-layer-gone = This layer is no longer in the graph
error-layer-grid-full = The grid of layers of this graph is full
error-last-layer = A graph keeps at least one layer
error-clear-group = Could not clear the selection
error-paste-group = Could not paste
error-columns-group = Could not change the columns
error-create-group = Could not create the objects
error-import-group = Could not import the files
error-group-close = Could not complete the operation as a single undo step: { $cause }
error-theme-undo-group = The theme could not be applied as a single undo step: { $cause }
error-paste-no-cell = Select a cell to paste into
status-paste-absolute-empty = Nothing to paste as absolute: copy from the grid first
status-import-done = { $imported ->
    [one] { $imported } file imported
   *[other] { $imported } files imported
} of { $total }
error-import-partial = { $imported ->
    [one] { $imported } file imported
   *[other] { $imported } files imported
} of { $total }: { $failures }
error-import-close-group = the import history entry could not be closed
error-import-create-book = { $name }: the workbook could not be created
error-import-create-sheet = { $name }: the sheet could not be created
error-plot-no-y = No Y column selected. Select a Y column to plot
error-add-no-y = No Y column selected. Select a Y column to add
error-script-running = A script is already running
error-script-no-python = The Python packages could not be installed. The log has the details: { $log }
status-script-preparing = Preparing Python…
status-script-running = Running script…
error-script-start = Could not start the script: { $cause }
status-script-interrupted = Script interrupted
status-script-exception = Script failed. See the console
status-script-done = Script finished
status-script-interrupt-requested = Interrupt requested
status-script-none-running = No script is running
error-import-not-open = The import window is closed
error-template-import-read = Could not read the template { $path }: { $cause }
error-template-import-invalid = The template { $path } is not valid: { $detail }
status-import-origin-done = Imported { $sheets ->
    [one] { $sheets } sheet
   *[other] { $sheets } sheets
} in { $books ->
    [one] { $books } workbook
   *[other] { $books } workbooks
    }
status-import-origin-partial = Imported { $books ->
    [one] { $books } workbook
   *[other] { $books } workbooks
}; part of the file could not be read
status-import-origin-left-wizard = { $count ->
    [one] The Origin file was
   *[other] { $count } Origin files were
} moved from the Import window to the Import from Origin window
status-import-origin-after-window = { $count ->
    [one] The Origin file
   *[other] The { $count } Origin files
} will open after the Import window
status-origin-drop-refused = Only Origin files can be added here. The other dropped files were not imported
origin-import-title = Import from Origin
origin-import-summary = To create: { $sheets ->
    [one] { $sheets } sheet
   *[other] { $sheets } sheets
} in { $books ->
    [one] { $books } workbook
   *[other] { $books } workbooks
    }
origin-import-partial = Part of this file could not be read: some workbooks keep their data but lose long names, units and X/Y roles, and some graphs may be missing
origin-import-own-x = These sheets keep an X of their own, its values differ from the first X: { $names }
status-import-own-x = These files keep an X of their own, its values differ from the first X: { $names }
status-import-folder-gone = The folder chosen for the import no longer exists: the workbooks were created at the root of the project
import-folder-root = Project
origin-import-accept =
    Import
    .hint = Creates the workbooks and sheets that the checked columns call for (Enter)
origin-import-check-all =
    Check All
    .hint = Checks every column of every sheet and every graph
origin-import-check-none =
    Check None
    .hint = Unchecks every column of every sheet and every graph
origin-import-reads-unchecked = { $column } reads { $inputs }, not checked
origin-import-reads-warning = { $count ->
    [one] { $count } formula reads an unchecked column and will be kept as values: { $names }
   *[other] { $count } formulas read unchecked columns and will be kept as values: { $names }
}
origin-import-reads-names-more = { $names } and { $more } more
status-import-origin-formulas = { $done }; { $set ->
    [one] { $set } formula set
   *[other] { $set } formulas set
}, { $kept ->
    [one] { $kept } kept as values
   *[other] { $kept } kept as values
}
origin-formulas-title = Formulas with Different Values
origin-formulas-intro = These formulas give other values than Origin shows. Check the columns that must take the formula. The others keep Origin’s values
origin-formulas-row = { $book } · { $sheet } · { $column } = { $formula }
origin-formulas-example = row { $row }: Origin { $origin }, formula { $formula }
origin-formulas-empty = empty
origin-formulas-accept =
    Import
    .hint = Imports, setting the checked formulas (Enter)
origin-formulas-check-all =
    Check All
    .hint = Checks every formula
origin-formulas-check-none =
    Check None
    .hint = Unchecks every formula
origin-import-book-hint = Checks or unchecks all the columns of this workbook
origin-import-sheet-size = { $columns ->
    [one] { $columns } column
   *[other] { $columns } columns
}, { $rows ->
    [one] { $rows } row
   *[other] { $rows } rows
}
status-import-dropped = { $count ->
    [one] { $count } file imported with template “{ $models }”
   *[other] { $count } files imported with template “{ $models }”
    }

# Fields: value clamped to a fixed bound (#219).
field-clamped-min = Set to the minimum, { $limit }
field-clamped-max = Set to the maximum, { $limit }
field-refused-number = Enter a number
field-refused-domain-positive = On a log axis, enter a number above 0
field-refused-domain-nonzero = On a reciprocal axis, enter a number other than 0
field-refused-domain-fraction = On this axis, enter a number between 0 and 1, both excluded
field-refused-domain-fraction-scaled = On this axis, enter a number between 0 and { $top }, both excluded
field-refused-above-zero = Enter a number above 0
field-refused-out-of-range = Enter a number between { $min } and { $max }
field-refused-offset-pole = Enter a number other than { $pole }
field-refused-range-pole = The range crosses 0: keep both bounds on the same side
field-refused-range-offset-pole = The range crosses { $pole }: keep both bounds on the same side
field-refused-integer = Enter a whole number
field-refused-use-auto = Type Auto to follow the data
field-refused-name-empty = The name cannot be empty
field-refused-name-taken = This name is already used

# Numeric field: bubble of the ▼ (#220).
number-presets = Common values

## Reasons for graying out (#226): a grayed-out item says why and what to do

disabled-object-gone = This item no longer exists
disabled-reset-parts = No part has its own color, font or size
disabled-move-first = Already first
disabled-move-last = Already last
disabled-visibility-empty = Nothing to show or hide
disabled-axis-blocked = A layer above already draws this axis
disabled-axis-on-overlay = Not available on a layer drawn on top
disabled-axis-own-scale-off = Tick Own scale to give this layer its own scale
disabled-reference-line-off-scale = This value is not on the axis scale
disabled-symbol-every-no-shape = Choose a shape first: with no shape, no symbol is drawn
disabled-axis-side-base-x = The X axis of Layer { $layer } is drawn here. This layer's X axis is on the { $tab } tab
disabled-axis-side-base-y = The Y axis of Layer { $layer } is drawn here. This layer's Y axis is on the { $tab } tab
disabled-axis-side-mirror = Layer { $layer } shows its mirror axis here. Untick Show mirror axis on its { $tab } tab to free this side
disabled-axis-side-overlay-x = Layer { $layer } draws its X axis here. Untick Show axis on its { $tab } tab to free this side
disabled-axis-side-overlay-y = Layer { $layer } draws its Y axis here. Untick Show axis on its { $tab } tab to free this side
disabled-text-not-moved = This text has not been moved
disabled-no-graph-data = This graph has no data to show
disabled-nothing-to-undo = Nothing to undo
disabled-copy-last-format = At least one format must be offered
disabled-office-module-no-office = LibreOffice was not found on this computer
disabled-office-module-busy = Wait for the current task to end
disabled-nothing-to-redo = Nothing to redo
disabled-new-project-busy = Finish or cancel the running script, import or edit first
disabled-column-type-formula = This column is computed by a formula. Remove the formula to change its type
disabled-column-type-calculated = This column is produced by a calculation. Detach it from the calculation to change its type
disabled-origin-import-nothing-ticked = Check at least one column first
disabled-origin-sheet-empty = This sheet has no column to import
disabled-import-folder-name-empty = Type a name for the new folder first
disabled-import-folder-name-taken = The chosen folder already holds an item with this name
disabled-no-last-import = No finished import to reopen
disabled-needs-sheet = Bring a workbook sheet to the front first
disabled-no-window = No window to maximize
disabled-add-file-first = Add a file first
disabled-no-readable-file = None of these files can be read
disabled-import-no-active-book = Bring a workbook to the front first
disabled-script-running = Wait for the script to finish
disabled-script-not-running = No script is running
disabled-color-invalid = Enter a valid color first
disabled-gradient-min-colors = A gradient needs at least two colors
disabled-mirror-off = Tick Show mirror axis on the Axis tab first
disabled-ticks-off = Show the ticks first
disabled-legend-frame-off = Show the frame first
disabled-minor-ticks-off = Show the minor ticks first
disabled-tick-labels-off = Show the tick labels first
disabled-label-factor-scale = The labels of this scale are powers or probits
disabled-label-notation-scale = The labels of this scale are powers of e or probits
disabled-label-digits-notation = Pick Scientific or Engineering notation first
disabled-top-title-no-unit = Choose a unit first: the title is written only with a unit
disabled-top-unit-scale = Needs a Linear or Log10 bottom axis
disabled-analysis-issues = Fix the problem shown in the form first

## Help › Keyboard Shortcuts (#231, S-K5). The lists are generated from the key
## registry (`keys.rs`; the `HELP` table is in `app/shortcuts.rs`).

menu-help = Help
action-keyboard-shortcuts = Keyboard Shortcuts…
    .hint = Lists the keys and gestures of the application
keyboard-shortcuts-title = Keyboard Shortcuts
keyboard-shortcuts-scope = In a detached window only Undo, Redo and Save work. The other shortcuts act in the main window.
action-about = About StokesForge
    .hint = Shows the version, the license and the project page
about-title = About StokesForge
about-version = Version { $version }
about-license = License: { $license }
about-repository = Project page
action-copy-version = Copy
    .hint = Copies the version and the system, to cite in a bug report
status-version-copied = Version copied
action-preferences = Preferences…
    .hint = Sets the application, not the project
preferences-title = Preferences
preferences-general = General
preferences-export = Export
preferences-display = Display
preferences-display-interface = Interface
preferences-display-object-manager = Object Manager
preferences-display-new = New
preferences-display-graphs = Graphs
preferences-graphs-auto-range = Automatic axis range
preferences-graphs-auto-range-note = Empty space left around the data when an axis is automatic, in % of the data extent. A new graph writes its ranges once with these values; graphs that already exist keep theirs. Logarithmic axes are not affected.
preferences-graphs-margin-left = Left (%)
    .hint = Empty space at the left edge of the plot area, in % of the data extent. A new graph writes its ranges once. Default 0.
preferences-graphs-margin-right = Right (%)
    .hint = Empty space at the right edge of the plot area, in % of the data extent. A new graph writes its ranges once. Default 0.
preferences-graphs-margin-bottom = Bottom (%)
    .hint = Empty space at the bottom edge of the plot area, in % of the data extent, even on a reversed axis. A new graph writes its ranges once. Default 1.
preferences-graphs-margin-top = Top (%)
    .hint = Empty space at the top edge of the plot area, in % of the data extent, even on a reversed axis. A new graph writes its ranges once. Default 5.
preferences-show-help-icons = Show help icons
    .hint = Shows the "?" icons of the formulas: the formula syntax help and the F(x)= help. Unchecked, both are hidden whatever their own box says.
disabled-help-icons-off = Check Show help icons first
preferences-show-formula-help = Show formula syntax help
    .hint = Shows the "?" icon next to the text fields that accept a formula (titles, labels, units). Hidden, the fields keep their own reminder.
preferences-show-column-formula-help = Show F(x)= help
    .hint = Shows the "?" icon, which lists the functions, while the F(x)= cell of a column is edited.
preferences-om-listed = Listed in the panel
preferences-new-graphs = New graphs
preferences-new-graphs-note = Starting point of the graphs you create. Each graph then keeps its own setting, in its Graph Properties; graphs that already exist are not changed.
preferences-new-graph-decimal-comma = Decimal comma on tick labels
    .hint = New graphs write 1,5 instead of 1.5 on every axis, on screen and in exports. Graphs that already exist and graphs made by scripts keep their own setting.
preferences-new-graph-legend-text = Legend text from
    .hint = The header row new graphs read for their legend entries, or, with Custom, your own template. Each graph then keeps its own setting, in Graph Properties > Legend. Graphs that already exist and graphs made by scripts are not changed.
preferences-new-graph-theme = Default theme
    .hint = The theme new graphs start with: every part except Texts and Axis ranges. Graphs that already exist and graphs made by scripts are not changed. The same setting as Use for new graphs in Graph Properties > Theme
preferences-export-graph = Export Graph
preferences-export-graph-note = Also set from Graph › Export. Copy Graph uses the same PNG resolution.
preferences-png-scale-option = ×{ $scale }
preferences-folders = Folders
preferences-folders-config = Configuration folder
preferences-folders-config-note = Where StokesForge keeps your settings, saved colors and import templates. Your projects are not stored here.
preferences-folders-location = Location
preferences-folders-open = Open Folder
    .hint = Opens the configuration folder in the file manager, and creates it if it does not exist yet
preferences-folders-files = Files
preferences-folders-file-preferences = Preferences
preferences-folders-file-colors = Saved colors
preferences-folders-file-templates = Import templates
preferences-folders-file-recent = Recently imported files
preferences-folders-file-demo = Demo project
preferences-folders-empty = No file yet
preferences-folders-recovery = Recovery copies
preferences-folders-recovery-note = Kept outside the configuration folder.
preferences-folders-unavailable = Not available
preferences-folders-default = Default folders
preferences-folders-default-note = A file dialog starts in the folder set here the first time you use it in a session, then in the last folder you used. Leave a field empty to always use the last folder used.
preferences-folders-projects = Open and Save
preferences-folders-import = Import files
preferences-folders-export = Export graphs
preferences-folders-browse = Browse…
    .hint = Chooses the folder in a file dialog
preferences-folders-not-found = Folder not found
preferences-folders-pick-title = Choose Default Folder
preferences-length-unit = Length unit
preferences-length-unit-cm = Centimeters (cm)
preferences-length-unit-mm = Millimeters (mm)
preferences-length-unit-pt = Points (pt)
preferences-length-unit-in = Inches (in)
preferences-length-unit-note = Used for the size of graphs. The file keeps points (1 in = 72 pt).
preferences-files = Files
preferences-max-file-size = Maximum file size (MB)
preferences-max-cells = Maximum cells (millions)
preferences-max-cells-note = Most cells a StokesForge file may declare. A file declaring more is refused before its data is loaded, which protects the computer from a file received from someone else.
preferences-max-file-size-note = Largest StokesForge file opened. Larger files are refused before they are read, which protects the computer from a file received from someone else.
preferences-analysis = Analysis
preferences-low-r2-dialog = Warn when R² is low
    .hint = Opens a dialog after a calculation when R² is below 0.6. Each calculation can also turn it off from its Output settings.
preferences-new-workbooks = New workbooks
preferences-new-workbooks-note = Rows of the column header shown when a workbook opens. Each workbook can then change its own from its Workbook menu or from its # cell.
preferences-show-metadata-row = Show Metadata Row
preferences-show-results-row = Show Results Row
preferences-show-x-prime-row = Show x' Row
preferences-copy-graph = Copy Graph
preferences-copy-graph-note = Formats offered together to other applications, in this order; the receiving application chooses among them. Drag a row to reorder.
preferences-copy-move = Move { $format }
preferences-copy-svg = SVG
preferences-copy-png = PNG
preferences-copy-pdf = PDF
preferences-copy-object = Editable STF graph
    .hint = Also offers the graph as an object Word, PowerPoint and LibreOffice paste instead of a picture: a double-click reopens it in StokesForge, with its data. Whole workbooks travel with it.
preferences-copy-object-note = On Windows, ticking this box turns off the copy of the other formats (SVG, PNG, PDF).
preferences-copy-drag = Drag to change the order.
preferences-office-module = LibreOffice module
preferences-office-module-note = Installs StokesForge's module in LibreOffice: double-click a graph pasted there to reopen it in StokesForge.
office-module-checking = Checking…
office-module-no-office = LibreOffice not found
office-module-not-installed = Not installed
office-module-installed = Installed
office-module-other-version = Version { $version } installed
office-module-installing = Installing…
office-module-removing = Removing…
office-module-close-office = Close LibreOffice, then try again.
office-module-unknown-open = Status unknown: close LibreOffice, then try again.
office-module-install = Install
office-module-update = Update
office-module-remove = Remove
preferences-autosave = Save a recovery copy automatically
    .hint = Writes a copy of the open project to a recovery folder, never over your file
preferences-autosave-minutes = Copy every (min)
preferences-autosave-note = If StokesForge does not close properly, the copy is offered the next time it starts. It is deleted when you save or quit.
disabled-autosave-off = Turn on automatic recovery copies first
status-autosave-failed = Could not write the recovery copy: { $cause }
status-quit-waiting-autosave = Writing the recovery copy before closing…
status-server-stopped = Background tasks stopped after an internal error; the main window now runs them.
status-recovery-opened = Opened the recovery copy of { $name }. Save the project to keep it
recovery-title = Recover Projects
recovery-message = StokesForge did not close properly. These recovery copies are newer than the saved files.
recovery-row = { $name } · { $date } UTC
recovery-untitled = Untitled
recovery-open = Open
    .hint = Opens the recovery copy; the list stays open for the others
recovery-ignore = Ignore
    .hint = Keeps the copy; it is offered again the next time StokesForge starts
recovery-delete = Delete
    .hint = Deletes the recovery copy; this cannot be undone
recovery-delete-title = Delete Recovery Copy
recovery-delete-confirm = Delete the recovery copy of “{ $name }”? This cannot be undone.
document-graphs-title = Open from Document
document-graphs-message = { $file } holds { $count } graphs. Select the ones to add to the project.
document-graphs-slide = Slide { $number }
document-graphs-copies = { $count } copies
document-graphs-damaged = Graph that cannot be read
document-graphs-open = Open
    .hint = Adds the selected graphs, with their workbooks, to the current project; the document is not changed (Enter)
document-graphs-none-selectable = None of these graphs can be read
document-graphs-none-selected = Select at least one graph
document-graphs-select-all =
    Select All
    .hint = Selects every graph that can be read (Ctrl+click and Shift+click also work; double-click adds one graph alone)
document-graphs-select-none =
    Select None
    .hint = Unselects every graph
status-document-opened = Added “{ $name }” from { $path } to the project
status-document-opened-slide = Added “{ $name }” from slide { $slide } of { $path } to the project
status-document-opened-several = Added { $count } graphs from { $path } to the project
status-document-old-png = { $path } holds a PNG picture with data from an older version. StokesForge 2 will no longer read the data of a PNG: paste the graph again with Copy Graph with Data to keep them
error-document-no-graph = { $path } holds no graph saved by StokesForge
error-document-unreadable-parts = { $count ->
    [one] 1 part of the document could not be read
   *[other] { $count } parts of the document could not be read
}
error-document-drop-several = Drop a document on its own
error-document-drop-busy = Finish what is open or running, then drop the document again
help-area-general = General
help-area-workbook = Workbook
help-area-graph = Graph
help-area-managers = Project Manager and Object Manager
help-area-fields = Fields and dialogs
help-keys-either = { $first } or { $second }
help-keys-ctrl-wheel = Ctrl+Wheel
help-keys-enter = Enter
help-keys-escape = Esc
help-keys-tab = Tab
help-keys-arrows = Up / Down
help-keys-shift-arrows = Shift+Up / Shift+Down
help-keys-four-arrows = Arrow keys
help-keys-shift-four-arrows = Shift+Arrow keys
help-keys-left-right = Left / Right
help-undo = Undo
help-redo = Redo
help-new-project = New project
help-open = Open a project
help-save = Save
help-save-as = Save as
help-import = Import files
help-export-graph = Export the graph
help-run-script = Run the script
help-edit-cell = Edit the cell or the header field
help-select-all = Select all
help-copy = Copy
help-copy-full-columns = Copy the whole columns
help-cut = Cut
help-paste = Paste
help-paste-absolute = Paste at the same place
help-paste-transposed = Paste with rows and columns swapped
help-clear-cells = Clear the selected cells, then delete them
help-duplicate-sheet = Duplicate the sheet
help-copy-graph = Copy the graph (nothing selected)
help-copy-graph-with-data = Copy the graph with its data
help-delete-object = Delete the selected object (a title, legend or color bar is hidden)
help-move-series-up = Move the selected series up
help-move-series-down = Move the selected series down
help-zoom = Zoom
help-layout-snap = Turn Snap on or off (Page Layout Mode)
help-layout-nudge = Nudge the selected graphs, or on a Regular Grid move the selected graph one cell (Page Layout Mode)
help-layout-nudge-ten = Nudge ten steps (Page Layout Mode)
help-deselect = Deselect
help-layout-leave = Leave the Page Layout Mode
help-rename = Rename
help-delete-selection = Delete the selection
help-duplicate = Duplicate
help-select-neighbour = Select the previous or next row
help-open-entry = Open the window, expand or collapse the folder
help-extend-selection = Extend the selection from the anchor
help-fold-with-arrows = Expand or collapse the folder, go to its first child or to its parent
help-validate = Confirm
help-cancel = Cancel
help-next-field = Confirm and go to the next field
help-step-value = Change the number by one step
help-step-value-ten = Change the number by ten steps
help-open-list = Open the list of values

## Work in progress (#232)
busy-stop = Stop
    .hint = Stops the work in progress
status-import-stopped = Import stopped. Nothing was imported
status-recalculating = Recalculating…
status-figure-grew = The image grew beyond the room kept by the Fixed figure size. The plot area kept its size
status-font-face-missing =
    { $family } has no { $face ->
        [bold] bold
        [italic] italic
       *[bold-italic] bold italic
    } face: shown { $shown ->
        [regular] in regular
        [bold] in bold
       *[italic] in italic
    }.
status-ranges-written =
    { $count ->
        [one] The axis range of { $count } graph was written from the data. Save to keep it
       *[other] The axis ranges of { $count } graphs were written from the data. Save to keep them
    }
status-axes-widened =
    { $count ->
        [one] Widened the { $axes } axis to show the new series. Ctrl+Z undoes the new range
       *[other] Widened the { $axes } axes to show the new series. Ctrl+Z undoes the new ranges
    }
status-points-hidden =
    { $count ->
        [one] 1 point is hidden: outside the range of the { $scale } scale ({ $axis } axis)
       *[other] { $count } points are hidden: outside the range of the { $scale } scale ({ $axis } axis)
    }
status-points-hidden-axes =
    { $count ->
        [one] 1 point is hidden: outside the range of the scales of the { $axes } axes
       *[other] { $count } points are hidden: outside the range of the scales of the { $axes } axes
    }
widen-axis-x = X
widen-axis-y = Y
widen-axis-top-x = top X
widen-axis-right-y = right Y
status-recalc-stopped = Recalculation stopped. The change was undone

analysis-baseline-constant = Constant…
    .hint = Remove a flat background from one point or the mean of a zone
analysis-baseline-shape-constant = Constant (point)
analysis-baseline-shape-constant-zone = Constant (zone mean)
analysis-baseline-hint-constant = Click one point. Shift snaps to the curve using the local mean. Edit X and Y below.
analysis-baseline-hint-constant-zone = Drag one X range. Its mean Y defines a flat background; a new range replaces the previous one.

history-replace-analysis-data = Replace Original Data ({ $kind })
history-restore-original-data = Restore Original Data ({ $kind })
history-restore-original-data-any = Restore Original Data

analysis-output-new-column = New column
analysis-output-replace-original = Replace original data
action-restore-original-data = Restore Original Data
    .hint = Puts back the values from before the correction and overwrites what was typed since. Ctrl+Z undoes it
    .disabled = This correction kept no original values
analysis-reference-copy = copy of { $name }
analysis-reference-line = Reference: { $reference }
analysis-output-replace-hint = The correction replaces the source values. Its settings remain in Results. Undo restores the original data.
disabled-analysis-replace-operation = Only a new correction or reference can replace original data.
disabled-analysis-replace-readonly = Calculated columns and columns with a formula cannot be replaced.
analysis-replace-title = Replace original data
analysis-replace-confirm = Several curves use these data. They will all show the corrected values.
analysis-replace-accept = Replace
analysis-correction-trace = Modified data: { $kind }

# Discreet marker of definitive corrections (#212).
grid-column-modified = Original data replaced by a correction. See Results for the correction settings


# Drag and drop of series, groups and free objects.
object-drag-end = End of the list
# The badge of the row grabbed with others selected, e.g. "+3" (#705).
object-drag-badge = +{ $count }

# Column in use by a calculation (#306)
column-use-title = Column in use
column-use-message = This deletion affects { $count } calculation(s):
column-use-formula = { $name } (formula)
column-use-calculation = { $kind } → { $output }
column-use-calculation-bare = { $kind }
row-shift-title = Transposed sheet affected
row-shift-message = This deletion changes the data read by:
row-shift-line = { $sheet }: { $rows }
row-shift-note = A transposed sheet follows a row number, not its content.
dialog-undo =
    Undo
    .hint = Reverses the deletion

# Copy with header on formula columns (#306)
full-copy-title = Copy with Header
full-copy-message = The copied columns contain formulas. Copy their values or their formulas?
full-copy-values = Values
    .hint = Copies the values; the Formula row stays empty
full-copy-formulas = Formulas
    .hint = Copies the formulas too

## Transposed sheets (#253)
analysis-needs-same-curves = Analysis needs curves of one kind: all drawn from columns, or all from rows
status-analysis-mixed-curves = Select curves drawn all from columns, or all from rows
status-transpose-not-linked = This sheet is not a transposed sheet
transpose-banner = Transposed from { $source }
transpose-state-stale = Out of date
transpose-state-modified = Values edited
transpose-recalculate = Recalculate
transpose-recalculate-hint = Rewrites the linked columns from { $source }
transpose-relink = Relink
transpose-relink-hint = Rewrites the linked columns from { $source } and erases the values edited in them
transpose-follow = Follows:
    .hint = What each column reads in the source: the same X value wherever it moves, or the same row number
transpose-follow-value = X value
transpose-follow-row = Row number
transpose-follow-rows = Follow row numbers instead
    .hint = Each column reads the same row number of the source, whatever its X value
    .hint-existing =
        { $count ->
            [one] { $sheet } switches as a whole: all its columns are then read by row number, which can replace the numbers they keep
           *[other] { $sheet } switch as a whole: all their columns are then read by row number, which can replace the numbers they keep
        }
transpose-refused-title = Rows Not Transposed
transpose-relink-title = Relink transposed sheet
transpose-relink-confirm = Values edited in the linked columns of { $sheet } will be erased. Undo brings them back
transpose-auto = Recalculate automatically
    .hint = Updates { $sheet } whenever { $source } changes. A value typed in it stops the updates until Relink
    .disabled = Column { $letter } of { $source } calculates from { $sheet }. Remove that formula to check this box
transpose-state-stuck = Out of date: { $reason }
transpose-stuck-lost-x-prime = { $source } has no x' values any more. Recalculate to use the column numbers 1, 2, 3… as x'
row-plot-needs-x-prime = Set x' values to plot a row

# Lissage (#324)
analysis-kind-smooth = Smoothing
# Linear combination fit (#644)
analysis-kind-combination = Linear Combination Fit
low-r2-count-combination =
    { $count ->
        [one] { $count } linear combination fit
       *[other] { $count } linear combination fits
    }
analysis-output-smoothed = { $name } (smoothed)
analysis-recent-smooth-adjacent = Adjacent Averaging
analysis-recent-smooth-savitzky-golay = Savitzky-Golay
analysis-recent-smooth-median = Rolling Median
analysis-recent-window-points = { $points } points
analysis-recent-window-x = { $width } X units
low-r2-count-smooth =
    { $count ->
        [one] { $count } smoothing
       *[other] { $count } smoothings
    }
analysis-value-window = Width used (points)
analysis-value-background-points = Points read for the background
analysis-value-response-floor = Response floor subtracted
analysis-value-response-floor-points = Response points read for the floor
analysis-smooth-adjacent = Adjacent Averaging…
    .hint = Replaces each point by the mean of its neighbors
analysis-smooth-savitzky-golay = Savitzky-Golay…
    .hint = Fits a polynomial over a sliding window; keeps the peak heights better than an average
analysis-smooth-median = Rolling Median…
    .hint = Replaces each point by the median of its neighbors; removes isolated spikes
analysis-smooth-hint = Each point is rebuilt from its neighbors in X order; the curve ends are mirrored
analysis-smooth-choice-adjacent = Adjacent averaging
analysis-smooth-choice-savitzky-golay = Savitzky-Golay
analysis-smooth-choice-median = Rolling median
analysis-smooth-unit-points = Width in points
analysis-smooth-unit-x = Width in X units
analysis-smooth-window-points = Width (points)
analysis-smooth-window-x = Width (X units)
analysis-smooth-order = Polynomial order

# Accessibility of layers and window handles (#170)
plot-layer-badge-accessible = Layer { $n }
window-resize-top = Resize from the top edge
window-resize-bottom = Resize from the bottom edge
window-resize-left = Resize from the left edge
window-resize-right = Resize from the right edge
window-resize-top-left = Resize from the top left corner
window-resize-top-right = Resize from the top right corner
window-resize-bottom-left = Resize from the bottom left corner
window-resize-bottom-right = Resize from the bottom right corner

# Settings groups of the import format (#170)

# Why a gesture made outside the main window is refused (#471).
dialog-name-graph-properties = Graph Properties
dialog-name-analysis = Analysis
refused-dialog-editing = { $name } is open in the main window. Apply or cancel it first
refused-dialog-close = { $name } is open in the main window. Close it first
refused-dialog-question = A question is waiting in the main window. Answer it first
# Ctrl+Q pressed in a detached window: nothing closes (#459).
refused-quit-in-main = Quit is in the main window

# Said in the window of the gesture that opened a dialog, which always opens in
# the main window (#472).
opened-dialog-in-main = { $name } is open in the main window
opened-question-in-main = A question is waiting in the main window

# Import screen: the file cut into a grid that is marked directly (#488)
import-grid-view-file = File
import-grid-view-result = Result
import-grid-fold = Fold
import-grid-unfold = Unfold
import-grid-fold-row = ⋯ { $count } data lines ⋯  (click to show all)
import-grid-fold-row-lines = ⋯ { $count } lines ⋯  (click to show all)
import-grid-zone-info = File info
import-grid-zone-marker = Marker
import-grid-zone-data = Data
import-grid-zone-footer = End of file
import-grid-zone-ignored = Ignored
import-grid-sel-line = Line { $line }:
import-grid-sel-lines = { $count } lines ({ $from } – { $to }):
import-grid-sel-col = Column { $col }:
import-grid-sel-cols = Columns { $from } – { $to }:
import-grid-sel-value = { $key } = “{ $value }”:
import-grid-units-line = Units (line { $line })
import-grid-xprime-line = x' (line { $line })
import-grid-btn-text = Text
import-grid-btn-ignore = Ignore
import-grid-handle-tip = Data: lines { $from } – { $to }
import-grid-sheet-tag = → sheet name
import-grid-strip-error = The sheet cannot be made with this cut
import-grid-import = Import
import-grid-exclude = Do not keep this info
import-grid-include = Keep this info
import-grid-cell-number = Number: { $value }
import-grid-cell-text = Text, not a number: "{ $text }"
import-grid-mini-lines = { $count } lines
import-grid-other-char = Other character
import-grid-no-file = No file yet. Use + to add one.
import-grid-ignore-todo = Not yet: the engine cannot skip a single line (only a comment prefix or a count of lines to skip)

# Import screen: what is sure, what to check, the instrument remembered (#488)
import-check-encoding = Text read as { $c0 }
import-check-separator = Columns are split by { $c0 }
import-check-separator-irregular = The rows do not all have the same number of columns.
import-check-decimal = Numbers use a { $c0 }, as in { $sample }
import-check-decimal-plain = Numbers use a { $c0 }
import-check-decimal-comma = comma
import-check-decimal-point = point
import-sepname-semicolon = ; semicolon
import-sepname-tab = tab
import-sepname-comma = , comma
import-sepname-space = · spaces
import-sepname-none = no separator
import-check-data = Data: lines { $c0 } to { $c1 }
import-check-data-detail = { $rows } rows, { $columns } columns
import-check-names = Line { $line } gives the column names
import-check-xprime = Line { $line } is x′ (the times)
import-check-xprime-detail = { $count } values: { $first } – { $last }
import-check-namexp = Line { $line } gives the names and x′
import-check-support-grow = The values grow: { $first } – { $last }
import-check-support-count = The notes say “{ $key }” = { $value }: the same count
import-check-support-last = Last data line I read: { $line }
import-check-npoints = { $count } points, as the file says (line { $line })
import-check-npoints-kept = { $read } rows kept (the file says { $declared })
import-check-npoints-bad = The file says { $declared } points, I read { $read }
import-check-yname = Curve name: { $c0 }, from { $key } (line { $line })
import-check-yname-many = All { $count } curves are called { $c0 }
import-check-yname-detail = From { $key } (line { $line })
import-check-yname-line = Curve names: line { $line }
import-check-sheetname-key = Sheet named { $c0 }, from { $key }
import-check-sheetname-file = Sheet named after the file
import-check-xunit = X unit: { $c0 } from { $key } (line { $line })
import-check-yunit = Y unit: { $c0 } from { $key } (line { $line })
import-check-xunit-line = X unit: { $c0 } from line { $line }
import-check-yunit-line = Y unit: { $c0 } from line { $line }
import-check-unit-unused = Unit of { $axis }: the file gives { $text } ({ $key }, line { $line }), but this template does not use it
import-check-missing-xunit = Unit of X: not in the file
import-check-missing-yunit = Unit of Y: not in the file
import-check-missing-xpunit = Unit of x′: not in the file
import-check-footer-kept = { $count } lines of notes at the end, kept
import-check-footer-dropped = { $count } lines of notes at the end, left out
import-check-note-template-xprime = Your template says times, but this line looks like data.
import-datatype-uv = UV spectrum
import-datatype-fluo = fluorescence
import-datatype-ir = IR
import-kinetic = kinetic ({ $count } curves)
import-template-name-kinetic = kinetic
import-fingerprint-columns = { $count } columns
import-shape-plain = plain table, { $count } columns, no header
import-shape-named = named columns, { $count } columns
import-shape-matrix = matrix, { $count } curves
import-receipt =
    You get: { $sheets ->
        [one] 1 sheet
       *[other] { $sheets } sheets
    } · { $columns } columns · { $rows } rows
import-check-q-xprime-title = Line { $line }: times or data?
import-check-q-xprime-explain = The first cell is empty and the { $count } next ones are numbers. They look like the times of { $count } curves.
import-check-q-xprime-a1 = Line { $line } is the times (x′)
import-check-q-xprime-a2 = Line { $line } is data
import-check-q-xprime-a3 = Pick another line
import-check-q-namexp-title = Line { $line }: names or data?
import-check-q-namexp-explain = A word, then { $count } numbers. They could be names and times, or just a row of data.
import-check-q-namexp-a1 = Line { $line } gives names and x′
import-check-q-namexp-a2 = Names only
import-check-q-namexp-a3 = Line { $line } is data
import-check-q-yname-title = One name for every curve?
import-check-q-yname-explain = { $key } says “{ $name }”. There are { $count } curves: they cannot all have the same name.
import-check-q-yname-a1 = All { $count } curves are called { $name }
import-check-q-yname-a2 = Only the sheet takes this name
import-check-q-yname-a3 = No name
import-check-q-points-title = The file says { $declared } points, I read { $read }
import-check-q-points-explain = The header announces { $declared } points but the data stop after { $read } rows. Is the end of the data in the right place?
import-check-q-points-a1 = Keep the { $read } rows I read
import-check-q-points-a2 = Pick the last data line
import-check-q-decimal-title = Is { $sample } 12.5 or 12500?
import-check-q-decimal-explain = Every number with a comma has three digits after it, as in { $sample }. A comma can also separate thousands.
import-check-q-decimal-a1 = The comma is the decimal: { $sample } is a fraction
import-check-q-decimal-a2 = The comma groups thousands
import-template-rule-xprime = After { $marker }: 1 line of times (x′), then the data
import-template-rule-xprime-plain = 1 line of times (x′), then the data
import-template-rule-data-after = The data start after { $marker }
import-template-rule-units = X unit from { $x }, Y unit from { $y }
import-template-rule-name-sheet = Name from { $key }, for the sheet only
import-template-rule-name-all = Name from { $key }, for every curve
import-template-rule-numbers = { $decimal } decimal, { $sep }
import-template-rule-marker = The header may be longer or shorter: I look for { $marker }.
import-recognised = Recognised:
import-check-not-recognised = Not recognised:
import-template-note-badge = your template “{ $name }”
import-check-missing-tip = You can mark a line of the file to fill this in.
import-fingerprint-title = How I recognised it
import-check-review-of = { $n } of { $total }
import-check-key-enter = Enter
import-check-skip = Skip
import-check-stop = Stop
import-check-back = Previous
import-check-keys-hint = Enter: recommended · 1 2 3: answer · Backspace: previous · Esc: leave
import-check-support-title = WHAT I FOUND IN THE FILE
import-check-done-title = All checked
import-check-done-left = { $count } still to check
import-check-done-close = Close
import-template-offer-note-tip = What I will keep:
import-check-loupe = Line { $line }: the first cells
import-check-loupe-empty = empty
import-check-pick-times = Click the line of the times — Esc: cancel
import-check-pick-last = Click the last data line — Esc: cancel
import-check-log-xprime = Line { $line } is the times (x′)
import-check-log-last = The data end at line { $line }
import-chip-keys = Take the value from
import-chip-nothing = Nothing
import-chip-line = line { $line }
import-check-data-first = First data line
import-check-data-last = Last data line
# Import screen: templates, conditions, file strip (#488)
import-condition-auto-origin = come from { $name } (ORIGIN, SPECTROMETER/DATA SYSTEM)
import-condition-auto-type = are a { $name } (DATA TYPE)
import-condition-auto-marker = have their data after the line { $marker }
import-condition-auto-numbers-comma = use { $sep } and a decimal comma
import-condition-auto-numbers-point = use { $sep } and a decimal point
import-sepsymbol-space = space
import-sepsymbol-tab = tab
import-found-label-data = Data
import-found-value-lines = Lines { $first } to { $last }
import-found-label-names = Column Names
import-found-value-line = Line { $line }
import-found-label-xprime = x'
import-found-label-points = Points
import-found-source-points-ok = from { $key }, line { $line } · same as the data read
import-found-source-points-bad = from { $key }, line { $line } · the file says { $declared }
import-found-label-longname = Long Name
import-found-source-key-all = from { $key }, line { $line } · same for { $count } curves
import-found-source-key = from { $key }, line { $line }
import-found-source-line-names = from the line of names
import-found-label-sheet = Sheet Name
import-found-value-filename = The file name
import-found-source-filename-setting = set in the Advanced settings
import-found-source-filename-no-title = the file has no title
import-found-label-xunits = X Units
import-found-label-yunits = Y Units
import-found-source-key-differs = from { $key }, line { $line } · { $other } says { $text }
import-found-source-key-agrees = from { $key }, line { $line } · { $other } agrees
import-found-source-line = from line { $line }
import-check-q-units-title = { $axis } Units: two different answers
import-check-q-units-explain = { $key } says “{ $text }” but { $other } says “{ $other_text }”. They should be the same.
import-check-support-key = { $key } says “{ $value }”
import-check-q-units-a1 = Use { $text } (from { $key })
import-check-q-units-a2 = Use { $text } (from { $key })
import-found-label-comments = Comments
import-found-label-footer = Footer
import-found-value-n-lines = { $count } lines
import-found-source-footer-kept = kept as file info
import-found-source-footer-dropped = not kept
import-files-add-files = Add Files…
    .hint = Adds files to this import
import-destination-new = New Workbook
import-destination-each = One Workbook per File
import-destination-active = Active Workbook
import-format-title = File format
import-format-delimiter = Delimiter
import-format-decimal = Decimal separator
import-format-thousands = Thousands separator
import-format-encoding = Encoding
import-format-short-delimiter = Delimiter
import-format-short-decimal = Decimal
import-format-short-thousands = Thousands
import-format-short-encoding = Encoding
import-footer-to = To: { $value }
import-footer-folder = Folder: { $value }
import-folder-new = New Folder…
import-folder-name-hint = Folder name
origin-import-where-per-book = One Workbook per Origin Workbook
origin-import-sheets = Origin sheets
origin-import-layout-per-sheet = One sheet per Origin sheet
origin-import-layout-side-by-side = One sheet, side by side (X Y X Y…)
origin-import-layout-shared-x = One sheet, X of first Origin sheet shared
origin-import-column-hint = Click to check or uncheck, Shift+click to check or uncheck a range, right-click for all sheets
origin-import-column-check-in-all = Check “{ $name }” in All Sheets
origin-import-column-uncheck-in-all = Uncheck “{ $name }” in All Sheets
origin-import-sheet-hint = Checks or unchecks all the columns of this sheet
origin-import-graphs-heading = Graphs
origin-import-graph-hint = Checks or unchecks the columns this graph plots (and the error columns next to them)
origin-import-graph-curves = { $count ->
    [one] { $count } curve
   *[other] { $count } curves
}
origin-import-curve = { $y } vs { $x } · { $book } / { $sheet }
origin-import-curve-no-x = { $y } · { $book } / { $sheet }
origin-import-show = Show:
origin-import-show-all = All
origin-import-show-workbooks = Workbooks
origin-import-show-graphs = Graphs
origin-import-include-reads =
    Include the columns that formulas read
    .hint = Also imports the columns that the formulas of the checked columns read, so that those formulas stay live
disabled-origin-include-reads-no-formula = No column of these files has a formula that reads other columns
disabled-origin-column-read-by-formula = Read by the formula of { $column }
disabled-origin-all-read-by-formulas = Every column here is imported because a formula reads it
origin-import-no-graph = No graph in this file
origin-import-no-graph-in = No graph in { $file }
origin-import-no-workbook = No workbook in this file
origin-import-no-workbook-in = No workbook in { $file }
disabled-origin-graph-no-curve = This graph plots no curve
disabled-origin-graph-unresolved = None of the curves of this graph could be matched to a column of a workbook
disabled-import-folder-active-book = The folder is not used when importing into the active workbook
import-footer-template = Template: { $value }
import-footer-template-auto = Auto · { $name }
import-footer-template-yours = { $name }
import-footer-unchecked = 
    { $count ->
        [one] 1 point not checked
       *[other] { $count } points not checked
    }
import-template-forget-title = Forget Template
import-template-forget-button = Forget Template…
    .hint = Removes this template from the list, after a confirmation
import-template-forget-yes = Forget Template
    .hint = Removes the template. This cannot be undone
import-template-forget-confirm = Forget the template “{ $name }”? The files it recognised go back to Auto. This cannot be undone.
import-found-group-data = Data
import-found-group-columns = Columns
import-found-group-sheet = Sheet
import-guide-1 = Click a line number to say what the line is: Long Name, Units, x', data start.
import-guide-2 = Click a value to use it, for example NANOMETERS as the X Units.
import-guide-3 = Hover a sentence on the left to see where it comes from.
import-guide-done = Done
import-guide-next = Next
import-guide-dont = Don't show again
import-guide-step = { $n } / { $total }
import-help-title = How each one was found
import-help-sep = { $sep } cuts all { $rows } data lines into { $cols } cells
import-help-decimal = Decimal: { $sample }. “{ $sep }” is the delimiter, so the comma can only be decimal.
import-help-decimal-point = Decimal: { $sample }
import-help-encoding = “{ $ch }” on line { $line } is not UTF-8, so the text is read as { $name }.
import-help-encoding-plain = Plain text: read as { $name }.
import-template-manage-danger = Remove
import-template-manage-empty = No template yet. Save one from the Template button of the import.
import-template-manage-title = Import Templates
import-template-menu-manage = Manage Templates…
import-template-menu-save = Save as Template…
import-template-offer-later = Not Now
import-template-offer-manage = Manage Templates…
import-template-offer-name = Name: { $name }
import-template-offer-save = Save as Template…
import-template-offer-title = Save these settings for { $name } files?
import-template-save-button = Save
    .hint = Saves the template (Enter)
import-template-save-name = Name
import-template-save-note = The number of header lines does not matter.
import-template-save-reason-name = Type a name
import-template-save-reason-trigger = Keep at least one condition
import-template-save-replaces = Replaces the template of the same name
import-template-save-unchecked =
    { $count ->
        [one] 1 point is still to check. It will be saved as it is now.
       *[other] { $count } points are still to check. They will be saved as they are now.
    }
import-template-save-sets = What it sets
import-template-save-title = Save as Template
import-template-save-used = Used for files that
import-template-warn-data-count =
    { $count ->
        [one] Data: only the first line is read. A longer file will be cut.
       *[other] Data: only the first { $count } lines are read. A longer file will be cut.
    }
import-template-warn-data-tail =
    { $count ->
        [one] Data: the last line of each file is left out. A file with a longer footer will read some of it as data.
       *[other] Data: the last { $count } lines of each file are left out. A file with a longer footer will read some of it as data.
    }
import-template-warn-header =
    { $count ->
        [one] Header: always 1 line. A file with a longer header will be misread.
       *[other] Header: always { $count } lines. A file with a longer header will be misread.
    }
import-template-warn-skip-rows =
    { $count ->
        [one] Data: the first line is always skipped. If the data start elsewhere in another file, it will be misread.
       *[other] Data: the first { $count } lines are always skipped. If the data start elsewhere in another file, it will be misread.
    }
import-template-warn-footer =
    { $count ->
        [one] Footer: the last line of each file is left out. A file with a longer footer will read some of it as data.
       *[other] Footer: the last { $count } lines of each file are left out. A file with a longer footer will read some of it as data.
    }
import-template-warn-role-line = { $role }: line { $line } of the file. If the header changes length, this line moves.
import-template-not-automatic = Not automatic
import-template-not-automatic-note = Kept from an earlier version. This template is never applied by itself; its conditions below are not active. You can still choose it from the Template menu.
import-template-use-automatically = Use Automatically
    .hint = Makes the conditions below active: a file that meets them is read with this template
import-status-check = 
    { $count ->
        [one] 1 point to check
       *[other] { $count } points to check
    }
import-status-ready = Ready
import-status-refused = Refused
import-check-tag-check = To check
import-check-warn-check-now = Check Now
import-check-warn-title = 
    { $count ->
        [one] 1 point to check
       *[other] { $count } points to check
    }

# Import screen: added conditions, Mark as Checked, the reason of an automatic choice, many files (#488)
import-condition-auto-kinetic = have a line of times before the data: several spectra (kinetic)
import-condition-columns-eq = have exactly { $n } columns
import-condition-columns-min = have at least { $n } columns
import-condition-key-eq = have the line { $key } equal to { $value }
import-condition-key-has = have the line { $key } containing { $value }
import-condition-name = have a file name containing { $text }
import-condition-ext = have the extension .{ $ext }
import-condition-add = Add condition
import-condition-add-columns = Number of columns
import-condition-add-name = File name contains
import-condition-add-ext = Extension
import-condition-pick-key = Pick a header line
import-condition-equals = equals
import-condition-atleast = at least
import-condition-contains = contains
import-condition-columns-unit = columns
import-condition-key-is = Line
import-condition-name-is = File name contains
import-condition-ext-is = Extension
import-condition-remove = Remove this condition
import-condition-yours = Your conditions
import-answers-title = Answers remembered
import-answers-note = When you answered a point to check, StokesForge kept the answer for that kind of file and does not ask again.
import-answers-empty = No answer remembered yet.
import-answers-forget = Forget
    .hint = Ask this question again the next time a file of this kind comes
import-check-mark-checked = Mark as Checked
    .hint = Settle this one without the review
import-check-tag-check-go = Show where it comes from in the file
import-tie-use = Use { $name }
    .hint = Read this file with that template instead
import-auto-pick-why-title = Chosen automatically
import-auto-pick-keep = Keep
import-auto-pick-change = Change…
import-auto-pick-drop = Don't use
import-files-more = + { $count } more
    .hint = All the files, with their status
import-files-prev = Previous file
import-files-next = Next file
import-files-filter = Filter by name
import-files-same = Same kind as the file shown
import-files-other = Different kind
import-files-refused = Refused
import-files-none = No file matches.

# --- The import screen: to check, templates, advanced settings, guide (#488) ---
import-condition-start = start with the text { $text }
import-guide-show = Show Guide
    .hint = Shows the short guide of this window again
import-advanced-title = Advanced
    .hint = The rare settings: date order, characters to remove, blocks, missing values, comment lines, skipped lines, sheet name
import-advanced-set-title = Advanced settings in use
import-advanced-date-order = Date order
import-advanced-date-day-first = Day, then month
import-advanced-date-month-first = Month, then day
import-advanced-skip-chars = Remove leading characters
    .hint = Removed at the start of every data line
import-advanced-blocks = Blocks
    .hint = How a file holding several data blocks is split
import-advanced-blocks-single = Single block
import-advanced-blocks-line-start = Line starting with
import-advanced-blocks-blank = Blank lines
import-advanced-missing = Missing values
    .hint = Comma-separated. Read as empty cells: --, n/a, *, NaN…
import-advanced-comment-prefix = Comment prefix
    .hint = Data lines starting with it are skipped (#, ;, //…)
import-advanced-skip-lines = Skip data lines
    .hint = Ignored at the start of the data
import-advanced-sheet-name = Sheet name
    .hint = What names the new workbook (or the sheet, in an existing workbook): the title of the file when it has one, or always the name of the file
import-advanced-sheet-name-title = Title from the file
import-advanced-sheet-name-file = File name
import-advanced-sentence-sheet-name = The new workbook (or the sheet, in an existing workbook) is named after the file, even when the file has a title.
import-advanced-sentence-date-month-first = Dates are read month first: 03/04 is March 4.
import-advanced-sentence-skip-chars = { $count } characters are removed at the start of every data line.
import-advanced-sentence-blocks-line = A new block starts at each line beginning with { $text }.
import-advanced-sentence-blocks-blank = Blocks are separated by empty lines.
import-advanced-sentence-missing = { $tokens } are read as empty cells.
import-advanced-sentence-comment = Lines starting with { $prefix } are skipped.
import-advanced-sentence-skip-lines = The first { $count } data lines are skipped.
import-kind-summary = { $what } files · { $sep } · decimal { $decimal }
import-kind-other = Other files
import-instrument-jasco = JASCO
import-instrument-jcamp = JCAMP-DX
import-instrument-jcamp-ocean = JCAMP-DX (Ocean Optics)
import-instrument-ocean-optics = Ocean Optics
import-instrument-avantes = Avantes
import-instrument-netzsch = Netzsch
import-instrument-perkinelmer-pyris = PerkinElmer Pyris
import-instrument-ta-instruments = TA Instruments
import-instrument-specs = SPECS
import-instrument-craic = CRAIC
import-instrument-plate-reader = Plate reader
import-doubt-text-rows-in-data = { $count } lines of text sit inside the data, from line { $first }. They are skipped and the rest is read as one table.
import-doubt-several-blocks = The file holds { $count } blocks of numbers ({ $rows } rows). Only the longest is read.
import-doubt-several-blocks-split = The file holds { $count } blocks of numbers ({ $rows } rows). Each one becomes its own table.
import-doubt-decimal-or-separator = Line { $line } may write decimals with a comma, but the comma also separates the columns. Check the numbers.
import-doubt-jcamp-npoints = Block { $block }: the file says { $declared } points, { $decoded } were read.
import-doubt-jcamp-ntuples-not-read = Block { $block }: this table of NTUPLES is not read.
import-doubt-jcamp-unreadable-table = Block { $block }: the data table has a form that is not read.
import-doubt-jcamp-bad-lines = Block { $block }: { $count } data lines could not be read and are skipped.
import-doubt-jcamp-dup-capped = Block { $block }: a repeat count was too large and was cut.
import-doubt-jcamp-points-capped = Block { $block }: the file has more points than are read; the rest is left out.
import-doubt-jcamp-nmr-left-out = { $count } NMR blocks of this file are left out (NMR is not supported).
import-doubt-template-tie = { $chosen } is used, but { $others } fit this file as well.
import-doubt-name-check-separator = The delimiter
import-doubt-name-check-decimal = The decimal separator
import-doubt-name-check-encoding = The text encoding
import-doubt-name-check-data = The lines of data
import-doubt-name-check-points = The number of points
import-doubt-name-check-x-prime = The line of times (x′)
import-doubt-name-check-names = The column names
import-doubt-name-check-names-x-prime = The names and times on one line
import-doubt-name-check-x-unit = The units of X
import-doubt-name-check-y-unit = The units of Y
import-doubt-name-check-x-prime-unit = The units of x′
import-doubt-name-check-y-name = The name of the curves
import-doubt-name-check-sheet-name = The name of the sheet
import-doubt-name-check-footer = The lines after the data
import-doubt-name-check-comment = The comments
import-doubt-name-text-rows-in-data = Text lines inside the data
import-doubt-name-several-blocks = Several blocks of numbers
import-doubt-name-several-blocks-split = Several blocks, read as separate tables
import-doubt-name-decimal-or-separator = A comma that may be a decimal
import-doubt-name-jcamp-npoints = A number of points that differs from the file
import-doubt-name-jcamp-ntuples-not-read = A table of NTUPLES that is not read
import-doubt-name-jcamp-unreadable-table = A table in a form that is not read
import-doubt-name-jcamp-bad-lines = Data lines that could not be read
import-doubt-name-jcamp-dup-capped = A repeat count that was cut
import-doubt-name-jcamp-points-capped = Points left out
import-doubt-name-jcamp-nmr-left-out = NMR blocks left out
import-doubt-name-template-tie = Two templates fit: { $names }
import-doubt-name-template-pick = Two templates fit: { $names }. You chose { $chosen }
error-choose-unknown-template = There is no template named “{ $name }”
error-choose-unreadable = The file could not be read: { $detail }
error-choose-no-numbers = No line of numbers was found in the file
error-choose-nmr = This file holds NMR data, which StokesForge does not read
error-template-save-no-condition = Keep at least one condition: a template without one would never be chosen

## Graph themes: right-click, Graph menu and Apply Theme window (#541)
action-copy-theme = Copy Theme
    .hint = Copies the style of this graph so that Paste Theme and Apply Theme can use it
action-paste-theme = Paste Theme
    .hint = Gives the copied theme's style and size to the selected graphs, keeping their texts and axis ranges
action-apply-theme = Apply Theme…
    .hint = Chooses a theme and what to take from it, with a preview
action-save-theme-as = Save Theme As…
    .hint = Keeps the style of this graph under a name, for you or for this project
theme-needs-a-graph = Select a graph first
theme-copy-one-graph = Select a single graph
theme-save-one-graph = Select a single graph to save its theme
theme-nothing-copied = Copy a theme first
theme-copied-name = Copied Theme
status-theme-copied = Theme copied. Use Paste Theme or Apply Theme on another graph
status-theme-saved = Theme “{ $name }” saved
theme-apply-title = Apply Theme
theme-what-style = Style
    .hint = The look of the graph: background, title fonts, axes, legend, curves and color bar. Open the list to choose parts
theme-what-size = Size
    .hint = The sizes of the plot areas and the layout of the layers
theme-what-texts = Texts
    .hint = The titles, axis titles, legend text and color bar title
theme-what-axis-ranges = Axis ranges
    .hint = The axis limits and their inversion. Off by default: the limits depend on the data
theme-part-background = Background
    .hint = The graph and layer backgrounds
theme-part-title-fonts = Title fonts
    .hint = Font, size, color, alignment and visibility of the titles
theme-part-axes = Axes
    .hint = Scale, ticks, grid, mirror and tick colors
theme-part-legend = Legend
    .hint = The look of the legend, not its position nor its text
theme-part-curves = Curves
    .hint = Line and symbol style of the curves and the color gradients of groups
theme-part-color-bar = Color bar
    .hint = The look of the color bar, not its content nor its title
theme-preview-before = Before
theme-preview-after = After
theme-save-name = Name
theme-save-name-hint = Name of the theme
theme-save-mine-read-only = Your themes file was written by a newer StokesForge and cannot be changed
theme-save-name-needed = Type a name for the theme
theme-mgr-rename = Rename…
    .hint = Gives the selected theme another name
theme-mgr-delete = Delete
    .hint = Deletes the selected theme
theme-rename-title = Rename Theme
theme-rename-verb = Rename
    .hint = Gives the theme this name
theme-delete-title = Delete Theme
theme-delete-body = Delete the theme “{ $name }”? This cannot be undone
theme-delete-verb = Delete
    .hint = Deletes the theme for good
status-theme-renamed = Theme renamed to “{ $name }”
status-theme-deleted = Theme “{ $name }” deleted
error-theme-read-only = The themes file was written by a newer StokesForge and cannot be changed
error-theme-empty-name = The theme needs a name
error-theme-duplicate-name = A theme with this name already exists
error-theme-full = There are too many themes: delete one first
error-theme-unknown = This theme no longer exists
error-office-install = The module could not be installed: { $cause }
error-office-remove = The module could not be removed: { $cause }
error-office-look = The module could not be checked: { $cause }
error-office-timed-out = LibreOffice did not answer in 30 seconds
error-theme-not-saved = The themes could not be saved: { $cause }

# Script Settings (#548)
action-add-script-settings = Add Script Settings
    .hint = Adds Script Settings holding a commented example, edited as a form
action-import-script-settings = Script Settings…
    .hint = Reads a TOML file into new Script Settings
action-export-script-settings = Export…
    .hint = Writes the settings to a TOML file, exactly as stored
window-kind-script-settings = Script Settings
settings-tab-form = Form
settings-tab-text = Text
settings-import-title = Import Script Settings
settings-export-title = Export Script Settings
settings-file-filter = TOML file
settings-deleted = These Script Settings were deleted
settings-empty = No settings yet. Add a key in the Text tab, for example iterations = 200
settings-frozen-banner = The text has an error on line { $line }: { $detail }. Fix it in the Text tab
settings-text-kept = The text is kept and saved. The Form tab waits until it is fixed
settings-help-between = Between { $min } and { $max }
settings-help-at-least = At least { $min }
settings-help-at-most = At most { $max }
settings-out-of-choices = Not one of the choices: { $choices }. Kept as written
settings-out-of-limits = Outside the limits of this setting. Kept as written
settings-array-add = Add Value
    .hint = Adds a value, a copy of the last one
    .disabled = The list is empty: add the first value in the Text tab
settings-array-remove = Remove Value
    .hint = Removes this value from the list
settings-array-read-only = A list of several kinds of value: edit it in the Text tab
settings-refused-date = Enter a date such as 2026-11-16
settings-refused-date-time = Enter a date and time such as 2026-11-16 09:30:00
settings-refused-time = Enter a time such as 09:30:00
settings-refused-date-time-offset = Enter a date, time and offset such as 2026-11-16 09:30:00+01:00
status-settings-exported = Settings exported to { $path }
error-settings-syntax = Line { $line }: { $detail }
error-settings-import-invalid = { $path } was not imported. { $message }
error-settings-import-read = Could not read { $path }: { $cause }
error-settings-import-not-text = Could not read { $path }: it is not a UTF-8 text file
error-settings-too-large = The text is too large for Script Settings (4 MB at most)
error-settings-not-found = No setting named { $key }
error-settings-type-mismatch = Setting { $key } expects a value of type { $expected }, not { $found }
error-settings-not-a-list = Setting { $key } is not a list of one kind of value
error-settings-no-element = Setting { $key } has no such value
error-settings-empty-list = Setting { $key } is empty: add the first value in the Text tab
error-settings-bad-date = Setting { $key } is not a valid date or time
error-settings-unsupported = Setting { $key } cannot hold that value

# Running a script file (#552)
action-run-script-file = Run Script File…
    .hint = Runs a Python file with its own folder importable
script-run-file = Run File…
    .hint = Runs a Python file with its own folder importable. The text above is left alone
script-run-again = Run Again
disabled-script-no-file = Run a file first
script-run-file-title = Run Script File
script-file-filter = Python script
script-drop-title = Run Script
script-drop-run = Run
    .hint = Runs the script now
script-drop-body = Run “{ $name }” from the folder { $folder }?
script-drop-warning = A script can change the project and write files on your disk. What it writes outside the project cannot be undone with Ctrl+Z. Run only scripts you trust.
error-script-drop-several = Drop one script at a time. None was run
error-script-drop-import-open = Close the import window before dropping a script

# Editing an object of another program's document (#577)
action-update-object = Update in { $document }
    .hint = Sends the graph back to the document
action-update-object-nameless = Update Document
    .hint = Sends the graph back to the document
window-title-object = { $name } in { $document } — StokesForge
window-title-object-unsaved = { $name } in { $document } • — StokesForge
window-title-object-nameless = { $name } in a document — StokesForge
window-title-object-nameless-unsaved = { $name } in a document • — StokesForge
disabled-object-edit-replace = This window edits a graph of a document: close it to open another project
disabled-object-edit-add-graphs = This window edits a graph of a document: close it to add graphs to a project
status-object-sending = Sending the graph to the document
status-object-sending-work = Sending the graph to the document…
status-object-closing-work = StokesForge closes once the document has taken the graph…
status-object-send-stopped = Sending stopped. Your work stays here: Ctrl+S sends it again
status-object-updated = Updated in { $document }
status-object-updated-nameless = Updated in the document
status-object-gone = The document is closed. Save As keeps your work
error-object-not-ours = This is not a StokesForge object
error-object-no-graph-inside = This object holds no graph
error-object-graph-deleted = The graph of the document was deleted: undo the deletion to update the document
error-object-no-answer = The document did not answer in time. Your work stays here: try again
error-object-refused = The document did not take the update: { $cause }
error-object-not-saved = The document did not keep the change. Your work is still here: Ctrl+S tries again, Save As keeps a copy
error-object-save-refused = The document refused to save the change. Your work is still here: Ctrl+S tries again, Save As keeps a copy
error-object-container-busy = The document is busy (a dialog may be open in its program). Your work is still here: Ctrl+S tries again once it is free
error-object-document-closed = The document was closed before it took the change. Your work is still here: Save As keeps a copy
error-object-no-document = The object is not in a document any more. Your work is still here: Save As keeps a copy
error-object-no-picture = The picture of the graph could not be made
error-object-no-file = --edit-object needs the file of the object
object-unreadable-title = StokesForge
object-unreadable-ok = Close

# Results table (#564)
results-header-name = Name
results-header-value = Value
results-header-uncertainty = ±
results-details = Details
    .hint = Shows every value of the calculation, not only the main ones
results-copy-all = Copy All
    .hint = Copies the headers and the exact values; pastes as a table in Excel and Word
results-copy-value = Copy the exact value
    .hint = Copies the bare number, without unit or uncertainty
analysis-input-series = Series: { $name }
analysis-input-range = Range: { $from } to { $to }
analysis-results-zone = Results

# Analysis: destination of the new columns (#631)
analysis-output-destination = Write to
analysis-output-copy = Copy
analysis-output-after-source = Next to the source column
analysis-output-new-workbook = New workbook
analysis-output-workbook-hint = The result goes into a new workbook, next to its X column. The copies follow their source.
analysis-output-copy-source = { $column }
analysis-output-copy-error = { $column } (errors)
analysis-output-copy-reference = { $column } with its X
disabled-analysis-new-workbook-edit = The destination of an existing calculation cannot change.
disabled-analysis-new-workbook-replace = Replacing original data writes no new column.
disabled-analysis-new-workbook-no-column = This calculation writes no column.

# Analysis: the Columns list of the Output block (#631)
analysis-columns-title = Result columns
analysis-columns-main-tip = This column is always written
analysis-column-fit = Fit
analysis-column-corrected = Corrected curve
analysis-column-smoothed = Smoothed curve
analysis-column-deconvolved = Deconvolved curve
analysis-column-baseline = Baseline
analysis-column-cumulative = Cumulative integral
analysis-column-normalized = Normalized integral
analysis-column-residuals = Residuals
analysis-column-peaks = Peaks
    .hint = One column per peak
analysis-column-background = Background
analysis-column-peaks-sum = Sum of peaks
analysis-column-exponentials = Exponentials
    .hint = One column per exponential, convolved with the instrument response

# Graph themes made of parts (#635)
themes-part-colours = Colours
    .hint = Every colour of the graph except the curves: backgrounds, texts, scales, legend
themes-part-fonts = Fonts
    .hint = Font, size and visibility of the texts
themes-part-axes = Axes
    .hint = Scales, ticks, grid and the look of the colour bar
themes-part-legend = Legend
    .hint = The look of the legend, not its position or its text
themes-part-curves = Curves
    .hint = Line and marker styles and colours of the curves
themes-part-size = Size
    .hint = Size of the graph on the page and its layout
themes-parts-none = nothing
themes-group-file = In this file
themes-group-user = User
themes-group-default = Default
themes-replace-question = Replace “{ $name }”? Only these parts change: { $parts }
status-theme-applied = Theme “{ $name }” applied
status-theme-default-set = Theme “{ $name }” is now the theme of new graphs
status-theme-default-cleared = New graphs no longer start with a theme
error-theme-software = A software theme keeps its name
error-theme-no-part = Tick at least one part to save
themes-part-changes = { $part }: will change
themes-part-same = { $part }: already the same
themes-rename-disabled = A default theme keeps its name
themes-delete-software = A default theme cannot be deleted
status-theme-library-read-only = The user themes file is read-only: the theme is kept in this file only

# The Apply Theme window, the Theme tab and the Save window (#635)
themes-apply-verb = { $count ->
    [one] Apply to 1 graph
   *[other] Apply to { $count } graphs
}
    .hint = One undo step. Hand edits in the parts the theme sets are replaced
    .disabled = Tick the graphs to change
themes-graphs = Graphs
themes-tick-none = None
themes-tick-none-hint = Untick every graph
themes-tick-using = Tick graphs using { $name }
    .hint = Tick every graph that follows { $name }
themes-no-theme = No theme
themes-graph-line = { $graph } · { $theme }
themes-edits = { $count ->
    [one] 1 edit
   *[other] { $count } edits
}
themes-edits-replaced = { $count ->
    [one] 1 edit replaced: { $parts }
   *[other] { $count } edits replaced: { $parts }
}
themes-preview-on = Preview on { $graph }
themes-preview-no-change = No change on { $graph }
themes-preview-tick = Tick a graph to see the theme on it
themes-sets = Sets: { $parts }
themes-leaves = Leaves alone: { $parts }
themes-set-default = Set as Default
    .hint = New graphs start with this theme
    .disabled = Already the default for new graphs
themes-save-graph-as = Save { $graph } as Theme…
    .hint = Keep parts of this graph in this theme, or in a new one
    .disabled = Tick a graph first
themes-save-graph-generic = Save Graph as Theme…
themes-delete-file = The graphs keep their look and become No theme
themes-delete-user = Asks first: it is removed for all your files
themes-tile-graphs = { $count ->
    [one] 1 graph
   *[other] { $count } graphs
}
themes-tile-origin = { $origin } · { $count }
themes-name-origin = { $name } · { $origin }
themes-default-star = ★ Default for new graphs
themes-group-empty = None
themes-tab-theme = Theme: { $name }
themes-tab-edits = · { $count ->
    [one] 1 hand edit
   *[other] { $count } hand edits
}: { $parts }
themes-tab-revert = Revert to { $name }
    .hint = Put the theme's own values back where you changed them
themes-tab-none = No theme
themes-tab-none-hint = This graph follows no theme. Click one below
themes-manage = Manage themes…
    .hint = Open Apply Theme: rename, delete, apply to several graphs
themes-save-title = Save { $graph } as Theme
themes-save-field = Theme
themes-save-field-hint = Existing or new name
themes-save-existing = Existing names
themes-save-parts = Parts
themes-save-verb = Save
    .hint = Keep the ticked parts of this graph in the theme
themes-replace-verb = Replace
    .hint = Keep the ticked parts of this graph in the theme
themes-save-reason-name = Give the theme a name
themes-save-reason-parts = Tick at least one part
themes-save-new = New theme in User with: { $parts }
themes-save-default-note = Default themes never change: this saves your own “{ $name }” in User
themes-save-default-stays = The Default “{ $name }” stays as it is
themes-save-file-note = The copy in this file is replaced too
themes-untouched = Stays untouched: { $parts }
themes-nothing-differs = Nothing differs from what the theme already holds
themes-preview-unavailable = Preview not available
themes-name-default = ★ { $name }
themes-variant-numbered = { $theme } { $number }
themes-variant-look = { $graph } look
themes-delete-variant = This look belongs to its graphs: revert them to their theme to remove it

# Linear combination fit window (#644)
action-analysis-combination = Linear Combination Fit…
    .hint = Fits the curve as a weighted sum of reference curves you measured
analysis-recent-combination = Linear Combination Fit
analysis-issue-needs-references = Choose at least one reference
analysis-column-references = Weighted references
    .hint = One column per reference, multiplied by its weight
analysis-combination-reference-row = Reference { $index }
analysis-combination-add = + Add Reference
    .hint = Adds a reference column; Ctrl+click columns in Pick in Workbook to select several, then use them at once
analysis-combination-remove-disabled = A linear combination needs at least one reference
analysis-combination-non-negative = Non-negative weights
    .hint = Keeps every weight at 0 or above; a weight held at 0 shows no error
disabled-analysis-reference-limit = A linear combination takes at most { $max } references
analysis-pick-refused-reference-used = This column is already a reference of this calculation
analysis-pick-refused-reference-limit = A linear combination takes at most { $max } references
analysis-pick-prompt-references = Reference { $index }: click a column, Shift+click or drag for a range, Ctrl+click to select several
analysis-pick-escape-done = Press Esc when done
analysis-pick-use-many = Use These Columns
analysis-pick-selected-count = { $count } columns
analysis-reference-line-numbered = Reference { $index }: { $reference }
analysis-reference-weight = { $weight } — { $reference }
