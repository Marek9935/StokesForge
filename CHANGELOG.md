# Changelog

Format inspired by [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow the numbering `MAJOR.MINOR.PATCH`; the V1 criteria are in
[`docs/v1-criteria.md`](docs/v1-criteria.md).

What counts as compatibility from V1 on: the `.stf` file format (a V1 file can
be read back and migrated up to V3, invariant 12). The `pyst` API is alpha
(`pyst.__api_version__` is `0.x`) and promises nothing until `1.0`
([API version](docs/python-and-scripting.md)). The rest of the code has no
compatibility promise.

One section per version, titled `## [X.Y.Z] - date`. The release job
(`scripts/release-notes.sh`) reads the section of the tag's version and
refuses a tag whose section is missing, empty or still "undated" (tolerated
on an `-rcN`).

Who fills in `[Unreleased]`: every change visible to the user adds a line
there, in the commit that carries it. The version commit renames this section
to `[X.Y.Z] - date` and opens a new empty one. A fix cherry-picked to
`release/N.x` also carries its line there. An additive field of the `.stf`
format is announced there (an older version that saves the file again loses it
without a message, see `docs/persistence.md`).

## [Unreleased]

### Changed

- Texts and shapes are drawn over the curves of every layer of their plot, right axis curves included, and deleting a right axis layer keeps them at the same place (#775).
- A plot has **one legend**: the layers overlaid on it (a right Y axis) no longer have their own, and every entry point opens the plot's one. Every line now reads the **Text from** of the legend that shows it, so a right-axis line whose layer had another setting changes text. A graph where only a right layer's legend was shown opens with it on the plot and the same lines (#775).

### Added

- **List curves of: This plot / Whole figure** on the Legend page: one legend for every plot, with one line for curves of different plots that read and look the same (#775). The `.stf` gains an additive field (an older version that saves the file again drops it). Scripts set it with `pyst.set_graph(..., legend_curves='figure')` (`pyst.__api_version__` 0.25).
- **Show in Legend** on the right-click of a layer in the Object Manager, for all its curves (#775).
- **Move with Data** on the right-click of a text or a shape, and in the properties of a shape: unticked, the object stays at the same place on the plot area whatever the zoom, the axis ranges or the size of the graph, and may lie outside it. The `.stf` gains an additive field (an older version that saves the file again drops it, and shows the object at the wrong place) (#775).
- Python scripts can transpose rows into the linked sheet: `pyst.transpose_rows(sheet, rows)` returns the sheet, its x' column and the column of each row (#777). `pyst.__api_version__` is 0.24.

### Fixed

- A dialog such as **Graph Properties** dragged against an edge of StokesForge now waits for the pointer to come back to the point you hold before it moves again, like workbook and graph windows (#802).

### Changed

- **Import window**: left and right click on the preview open the same bar of roles, in clear groups and with a fixed layout; the right-click list of framed buttons is gone. The **File format** (Delimiter, Decimal, Thousands, Encoding) is four drop-down lists, two on a line, and **To:**, **Folder:** and **Template** are drop-down lists like the others. Rules separate the two halves and the header band, and **Unfold** sits above the line numbers (#770).
- Analysing a row keeps its X value: the column of the transposed sheet is named after it (**450 nm**) and holds it as x'. The sheet follows that value by default, so inserting or deleting rows no longer changes what it reads; a **Follows:** list in its banner switches to the row number. A value that is gone leaves the numbers and is named in red. A transposition by value is refused when the value is ambiguous, with **Follow row numbers instead**. Sheets transposed before keep following row numbers. Editing an X column now makes the transposed sheet out of date.
- `.stf`: a file holding a column that follows an X value is written in format 2, which older versions refuse to open. Other files are unchanged. New additive fields of a transposed link: the X columns read and what it follows (an older version that saves the file again loses the former without a message).
- The **numbers of an axis** can be selected on the graph: a click on them puts a box around them (a click on the line or the tick marks still selects the axis, a double-click on either still opens its settings), and <kbd>Ctrl</kbd>+click adds them to titles and legends. The **Text format** toolbar sets their font, size, **Bold**, **Italic** and colour (the line keeps its own), and <kbd>Del</kbd> hides them (#756).
- **Bold** and **Italic** of the **Text format** toolbar now work on a selected **legend** and **color bar** (the whole legend or bar), alone or together with titles. The color bar follows the legend until you set it on its own. The two settings are saved in the `.stf` file only when set: an older version that saves the file again drops them. The missing-face message counts them too (#756).
- With several texts, free texts, shapes or curves selected, the **Text format** and object format toolbars show only the settings they all share: a differing font, size, line width or colour shows an empty box, as in word processors, no alignment button is lit and **Bold** and **Italic** are unpressed (a click puts all the texts in bold or italic, a second one takes it off all). Leaving such a field changes nothing; a typed or picked value applies to all of them (#756).
- The line color and line width of the Format bar now reach **every selected curve**, in one step of **Undo**, instead of the last clicked one only (#756).

### Removed

- **Import window**: the **Column names** line role is gone, it named no column (a column keeps its letter). A line of names just above the numbers is now read as **Long Name**; saved templates still open (#807).
- The matrix object is removed (#785): it could not be edited and held no data. A project that holds one opens without it; its name and comment are lost at the next save. Scripts no longer get `"matrix"` from `kind`, and `pyst.__api_version__` is 0.23.
- The **Window** menu (#803). Maximize, Restore, Detach and Reattach stay on the buttons of the window and panel headers.

### Fixed

- **Cancel** in the properties of a shape gives the shape back as it was when the window opened; the first change stayed, and only Ctrl+Z removed it (#775).
- **Import window**: a list or menu no longer opens behind the window or under the guide (#770).
- **Import window**: the data handle goes up to the first line of the file (#806).
- **Import window**: the **Result** tab shows the worksheet to come, its columns side by side under their header rows with the values read, instead of one line per column (#807).
- Drop-down lists: a click between two rows no longer closes the list; rows touch, as in menus (#809).
- <kbd>Esc</kbd> on a graph now deselects whatever is selected (legend, title, curve, text, shape, colour bar, layers).
- <kbd>Ctrl</kbd>+<kbd>C</kbd> on a graph with something selected now says that nothing was copied, instead of doing nothing.

## [1.3.0] - 2026-12-30

### Added

- **Copy Graph with Data** (**Graph ▸ Export**, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd>) copies a graph together with every workbook it reads, whole, and those they depend on (#576, #661). The data travel inside the copied SVG (the PNG stays a plain picture); **Export Graph ▸ Include data** writes them into an SVG file (#688), and **File ▸ Open** or a drop reopens such an image as a new project. Anyone who receives the file can read the data.
- A graph pasted into LibreOffice is a StokesForge object (#577, #612): the **LibreOffice module**, installed from **Preferences ▸ Export** on Linux and Windows, reopens it in StokesForge on a double-click and updates the document at each save. On Windows the same object pastes into Word and PowerPoint and reopens the same way (#579). OnlyOffice cannot reopen it; the manual says how to get the graph back (#611).
- **File ▸ Open** reads a Word, PowerPoint or LibreOffice document and opens the StokesForge graphs it holds (#578). Several graphs give a list with thumbnails; select one or more and they are added to the current project, each with its own workbook, in one undo step (#623).
- The data that travel with a graph (Copy Graph with Data, Include data) and the project an object of another program sends back carry an optional `.stf` field `document_graph` (#577): the graph the document shows. An ordinary `.stf` does not write it, and an older version that saves such a file again drops it without a message (it then shows the first graph). `FORMAT_VERSION` does not move.
- The scale of an axis is a list, **Type**, on the **Scale** sub-tab of its page in Graph Properties (#656): **Linear**, **Log10**, **Ln** (ticks at powers of e, written e⁻¹, e⁰, e¹…) and **Log2** (ticks at powers of 2). Ln and Log2 place points like Log10. The `pyst` axis scales accept `ln`, `log2` and `log10` (`pyst.__api_version__` 0.15). **Minor ticks per interval** is shown on a linear axis only. A file with an Ln or Log2 axis still opens in an earlier version, with a log10 axis; saved again there, the Ln or Log2 scale is lost and the axis stays Log10 (additive `.stf` field `scale_kind`, no format version change).
- Five more axis scales, as in Origin (#656): **Reciprocal** (-1/x), **Offset Reciprocal** (-1/(x + Offset), with an **Offset** field under the list, 273.15 by default), **Probability**, **Probit** and **Logit** (data as fractions strictly between 0 and 1). Probability and Logit are labelled in fractions, Probit in probits (5 + the normal quantile: 3, 4, 5, 6, 7). Reciprocal, Offset Reciprocal, Probability and Logit have ticks that are nice data values, not evenly spaced on the axis, and a label that would touch another is dropped (its tick stays), and are the same on screen and in the SVG, PDF and PNG exports. A reciprocal axis shows one side of 0 at a time (Auto keeps the positive side; data across it is not drawn) and refuses a range across 0; zoom and pan stop at 0, and at 0 and 1 for the fractions. `pyst` accepts `reciprocal`, `offset_reciprocal`, `probability`, `probit` and `logit` and the options `x_scale_offset` / `y_scale_offset` (still `pyst.__api_version__` 0.15). A file with one of these axes still opens in an earlier version with a linear axis; saved again there, the scale is lost (additive `.stf` fields `scale_kind` and `scale_offset`, no format version change).
- A scale that cannot place some points now says so (#684): a gesture that raises the number of hidden points (a scale picked, a curve added, a value typed in a worksheet) writes an orange line such as « 2 points are hidden: outside the range of the Probit scale (X axis) », and a grey note under the **Type** row of the axis page follows the scale you pick. Points on the far side of the pole of a reciprocal axis count too. With one point or none in the domain, **Auto** frames the scale's usual range (1 % to 99 % on Probability, Probit and Logit; the decade around the point on logarithms; half to double the point on Reciprocal). `pyst.plot` and `pyst.set_graph` give one `UserWarning` in English. Picking a **Type** now always puts the axis back on **Auto** (a range you typed is lost, one Ctrl+Z restores it): Probit then Linear on x = 0.5, 2, 20 frames the data again. Nothing is stored in the file.
- The top axis of a graph can show a second unit computed from the bottom one, point for point: wavelength in nm at the bottom and wavenumber in cm⁻¹ at the top (500 nm sits under 20000 cm⁻¹), or nm / cm⁻¹ / eV in the other combinations (**Unit** on the **Axis** sub-tab of the Top axis, with its own title). The top ticks fall on round values of the unit, follow zoom and pan, and the export matches the screen. `pyst.set_graph(x_top_unit=, x_top_title=)`, API 0.19. Additive `.stf` field (written only when set; an older version that saves the file again loses it) (#657)
- Tick labels have a notation (#689): **Notation**, on the **Labels** sub-tab of an axis, picks **Automatic** (the writing of the scale, the default: nothing changes in existing graphs), **Decimal** (in full), **Scientific** (1.5×10⁶) or **Engineering** (SI prefixes: 250k, 1.5M, 3.3µ), and **Significant digits** (1 to 10, 2 by default, zeros kept, plain rounding) sets the digits of the last two. Grayed out on Ln and Probit. A Y axis in Scientific notation with a title gets extra room in its label band, set by its significant digits, so the labels do not touch the title; the plot area keeps its size and the image grows (#696). Both settings are saved in the project only when not the default (an older version that saves the file again loses them), a theme carries them with the Axes part, and `pyst.set_graph(x_tick_label_notation=, y_tick_label_notation=, x_tick_label_digits=, y_tick_label_digits=)` sets them (API 0.20).
- Tick labels can show the data times a factor (#676): the **Labels** sub-tab of an axis has **Multiply labels by** (0.1 reads 10 with 100; the data and the file keep their values). The factor applies on Linear, Reciprocal, Offset Reciprocal, Probability and Logit (greyed, kept and ignored on Log10, Ln, Log2 and Probit); the ticks fall on round displayed numbers, and **From**, **To** and the reference lines of the window are shown and typed in the same numbers. A theme never carries it; the `.stf` gains one optional key per axis (an older version that saves the file again loses it); `pyst.set_graph` takes `x_tick_label_factor` and `y_tick_label_factor` (`pyst.__api_version__` 0.18).
- Reference lines (#665, #686): the **Reference lines** page of a layer lists, for each active axis (Bottom, Left, Right when a curve is on it, and the own axes of an added layer), lines at values you type (**Add Line** proposes 0, **Remove** takes one out). A line crosses the plot area under the curves and is drawn only inside the visible range; a value the scale cannot show (0 on a log axis) stays in the list, grayed. Each line has its own color (**Auto** is the axis color, faded) and dash (**Solid**, **Dashed** or **Dotted**). `pyst.set_graph` accepts `x_reference_lines` / `y_reference_lines`, lists of numbers or of `{"value", "color", "line_style"}` dicts. A theme never sets reference lines. The `.stf` gains the additive field `reference_lines`; an older version ignores it and loses the lines if it saves the file again.
- Several curves, series groups, or texts and shapes can be selected (Object Manager, figure, series window) and moved or edited together (#705).
- The graph title, layer titles, axis titles, legends and color bars can be selected together, across layers: <kbd>Ctrl</kbd>+click in the graph, or <kbd>Ctrl</kbd>/<kbd>Shift</kbd>+click on their rows in the Object Manager. Dragging one of them moves them all by the same gap, and **Hide**, <kbd>Del</kbd> (which hides) and **Reset Position** act on all the selected ones at once, in one step of **Undo**. So does the **Text format** toolbar: font, size, color, bold, italic and alignment reach every one that can take them (#732).
- Several selected texts and shapes are resized together by the handles of one box around them; texts keep their font size, <kbd>Shift</kbd> keeps the proportions, and one undo takes it all back; <kbd>Ctrl</kbd> on a resize handle, of a set or of one shape, keeps each object on its own centre, and <kbd>Ctrl</kbd>+<kbd>Shift</kbd> keeps the proportions too (#731).
- The right-click of a graph offers **New Axis Layer** below **Layout**: a layer with its own top X axis, right Y axis or both, on the layer under the click. The same submenu of the **Graph** menu, until now **New Layer**, takes this name (#662).
- The right-click menu of the Object Manager offers **Group** when two or more series are selected (#720).
- A series can be taken out of the legend from the right-click menu of its curve, of a series group or of its legend entry, with the **Show in Legend** tick; the curve stays on the graph, all the selected curves change at once and one undo brings them back. While the menu of a legend entry is open, the line it aims at is outlined in blue, or the lines of all the selected curves it acts on (#757).
- The right-click menu of a legend entry has **Reset Position** and **Hide Legend**, for the whole legend (#746).
- A new analysis operation, the **Linear Combination Fit** (#644, Analysis ▸ Peaks and Deconvolution; references picked one by one or several at once with Ctrl+click and Shift+click in the pick mode): a curve is fitted as a weighted sum of 1 to 8 reference columns, with optional non-negative weights and no offset term. The `.stf` format gains one additive field, `references`, on a calculation: written only by this operation, so the bytes of every other calculation do not move. An older version that opens such a file drops the calculation (unknown operation) and, if it saves the file again, loses it without a message.
- `pyst.analysis.combination` (#644, `pyst.__api_version__` 0.14) runs the Linear Combination Fit from a script: `y`, 1 to 8 `references` (each with its own `reference_x` if needed), `non_negative`, `fit_range`, `residuals`, `reference_columns`, `sigma`; it returns the weights `param.w1` … `param.wN` with their errors, the R² and the written columns, and `readiness("combination")` is accepted.
- Reconvolution has a **Background** choice (#645), like Decompose Peaks: **None** (the background is fixed at 0), **Before the rise** (fixed at the mean of the signal before the rise of the instrument response, measured rather than fitted; the rise is found from the response, with a field to type its limit by hand, and the zone read is shaded on the preview) or **Fitted** (the former behaviour). A new calculation, in the window and in `pyst.analysis.reconvolve(background="before_rise", rise=None)` (pyst API 0.13), starts at **Before the rise**; with no signal point before the rise the background is 0 and a warning says so. Calculations in existing files keep their result bit for bit (a file without the choice reads as **Fitted**, format version unchanged); a file saved with **Before the rise** or **None** read by an older version is read as **Fitted** there.
- Reconvolution and Direct Deconvolution have a **Subtract the response floor** checkbox (#658), ticked by default for a new calculation: the constant floor under the instrument response (dark counts, stray light) is removed before the response is normalized, instead of being read as a slow decay. The floor is the mean of the response points before its own rise (found by reading back from its peak, or a limit typed in **Response rise at**; the same rise rule now serves the signal background of **Before the rise**, robust to a noisy floor); a negative floor is subtracted too, what falls below 0 is kept except in Richardson-Lucy, the results give the floor subtracted and the points read, and a response with no point before its rise is left alone with a warning. **Rise at** and **Response rise at** sit in a collapsed **Advanced** block. In `pyst`, `reconvolve` and `deconvolve` take `subtract_response_floor=True` and `response_rise=None` (API 0.17). Calculations in existing files and recents without the key read as unticked and keep their result bit for bit (the `.stf` format gains two optional keys, version unchanged); a file saved with the box ticked read by an older version is computed without the subtraction there.
- The Output block of the analysis window has a **New workbook** destination (#631): the columns the calculation creates (fit, residuals, peaks, corrected, smoothed, deconvolved, baseline, integrals) go into a new workbook, in the folder of the source workbook, named "<source> – <method>". The X column always comes with them, and one checkbox per input column copies the source Y, its errors, or the reference or response with its own X. The copies follow their source. The calculation stays linked (Recalculate, Edit Calculation, Delete with columns) and the whole is one undo step. The `.stf` format does not change.
- The Output block of the analysis window has one **Columns** list (#631): a table with one row per kind of column the method can write, each with a checkbox, the same for both destinations (after the source and New workbook). It replaces the scattered boxes (Write the residuals, Write one column per peak, Write the sum of the peaks, Write the baseline, the two integral boxes). The main curve (fit, corrected, smoothed, deconvolved) is shown ticked and greyed: it is always written. In a new workbook, the columns are grouped per series: the X, then each series' copies and results, the reference last.
- A reconvolution can write one column per exponential (`Exponential N of <column>`, `Aᵢ e^(−t/τᵢ)` convolved with the shifted response) and its constant background; with the fit, they add up. Both are off by default, the preview draws them when ticked. The `.stf` format and `pyst` do not change.
- The reference or instrument-response column of an analysis can come from any workbook (#630): pick it in the drop-down, type its path, or use **Pick in Workbook** and click the column.
- Analysis values are easy to keep and copy (#564): the **Show** / **Keep in Results** choice is gone, **Create** always keeps the values and closing the window keeps nothing. The analysis window shows a live **Results** zone (name, value, **±** in its own column, one column per series computed in the background, then the inputs used as copyable lines); corrections, baselines and smoothing show none. Select the values with the mouse (tabs kept), double-click one or use its copy icon for the exact number with a dot, or **Copy All** to paste a real table in Excel and Word. The Results pane uses the same gestures, shows a **±** column and the R² first, and no longer lists corrections, baselines or smoothing. The `keep_results` parameter of `pyst.analysis` is accepted and ignored; the old preferences are ignored; an old file's calculation without values offers **Recalculate**. A new **Results** header row (under Metadata; **Workbook ▸ Show Results Row**, default in **File ▸ Preferences… ▸ Display ▸ New**) shows the name of the latest calculation of a column and **+N** for the others; a click opens the **Results of** window, one block per calculation with the shared copy table and one **Copy All**.
- Import from Origin brings the column formulas (#556): a formula that StokesForge translates and that gives the same values as Origin (relative 1e-9) is set on the imported column and stays live; one that gives other values is listed in the new window **Formulas with Different Values** (nothing checked at first, one example row each, Cancel imports nothing); every other formula column (not translatable, an unchecked input, a loop) keeps Origin's values and a line `Origin formula: …` in its Comments. The chooser shows an orange line under a checked column that reads an unchecked one, and the status bar counts the formulas set and kept. The whole import stays one step of the history. The command line and `pyst.import_file` set the formulas that match and keep the values of the others, without asking.
- Import from Origin lists the graphs of each file under its workbooks (#557): ticking a graph checks the columns it plots (X, Y and the error columns next to a plotted Y), shared with the workbook rows; unticking it unchecks only the columns no other checked graph uses. The window now opens with nothing checked, and **Show: All / Workbooks / Graphs** hides one kind of row without unchecking. A box **Include the columns that formulas read** (unchecked at every opening) also imports the columns the formulas of the checked columns read, over the sheets and workbooks of the same file and through formulas that read formulas, so that those formulas stay live; those columns show checked and greyed out ("Read by the formula of C"), and turning the box off returns to what was checked by hand or through a graph. The command line and `pyst` keep importing the `Data` sheets.
- Formulas read a column of another sheet or workbook row by row (#556): `Sheet3!B - 1`, `Sheet3!B` alone, `max(Sheet3!B, C)`, `sqrt(Sheet3!B)` and `[Book2]Sheet5!B / 2` now work, no longer only inside `at`, `max(Sheet3!B)` and the other whole-column functions. The result is as long as the longest column read row by row, in its own sheet or in another; a row the shorter column lacks is an empty cell, and a column read by a whole-column function does not change the length. A project saved before holding a kept formula such as `Sheet3!B + 1` now computes it when it is opened (the grammar changed, nothing stored did; the file format and its version are unchanged). The refusal message "A column of another sheet can only be read by at, max, …" is gone. An analysis calculation fed by such a column is recomputed (automatic) or marked out of date (manual) the first time the file is opened.
- The metadata of a column is no longer hidden away (#565). The window is now called **Note**: the metadata, never editable but selectable and with a **Copy** button, then a free note you can always edit (one undoable entry). The Metadata row is hidden by default; **Show Metadata** in the right-click of a column opens the window. Ctrl+Shift+C on columns also carries their role, display format and metadata, and a paste replaces the target's with them in one Undo; Ctrl+C on the letters is unchanged. An import keeps the header lines it reads as names, long names, units and comments (text files and Origin) as the original header of each column, even after you edit the title. The `.stf` format gains two additive column fields, the original header and the note: an older version ignores them and loses them if it saves the file again.
- **Add Note**, in the File bar and in **File ▸ New**, creates an empty note (#664).
- A warning with **Undo** appears when deleting rows moves the data that a transposed sheet reads (#773).
- **Extensions** (#616, #617, #618): a new menu opens Python files of the extensions folder as small panels with sliders, number fields, lists and buttons that the file declares (`@tool` functions, module `stokesforge_extension`), as a free window or attached to the side of a graph (**Attach to Graph**); several can be open at once. Moving a slider previews the result in the graph, letting go writes it once, and one Ctrl+Z takes it back. StokesForge asks before it opens a file for the first time. Each extension runs in a process of its own, so a crash or an endless loop cannot touch the project; its output goes to a log file.
- An extension works on the curve you pick and keeps one result per curve, unless it declares `keep_results=False`; one that declares `transpose_rows=True` gets a row transposed as soon as it is picked, the others say to transpose it first (#767). Its settings are kept with the data it read: columns gain "extension notes" in the `.stf` (additive field: an older version that saves the file again loses them without a message).
- An extension lists the packages it needs in a PEP 723 block at the top of its file (no block: numpy and scipy); other packages are downloaded once. **Preferences ▸ Python** (also **Extensions ▸ Python Environments…**) lists each extension with its Python, packages and size, lets you choose your own interpreter for it (Python 3.11 or later, with numpy) and **Remove Unused** environments (#638, #641).
- Run a Python file as `python file.py` would (#552): **File ▸ Run Script File…**, **Run File…** and **Run Again** in the console, dropping a `.py` or `.pyst` file (which asks first, because a script can write files that Ctrl+Z does not undo), and `stokesforge-cli run`. Modules next to the script import, an edited module is read again at each run, and tracebacks show the real file and line.
- Script Settings (#548): a new project object that holds a TOML text for scripts, saved in the `.stf` file as an additive node kind (format version unchanged; an older version keeps the node as an unrecognised kind and writes it back unchanged). Create it with **File ▸ New ▸ Add Script Settings**, **File ▸ Import ▸ Script Settings…** or by dropping a `.toml` file, edit it in its window (a Form tab with one field per value and hints read from comments, and a Text tab), and export it from the Project Manager. Scripts read and write the values by name with `pyst.settings(target)` and `pyst.set_settings(target, values)`.

### Changed

- The `.stf` format version does not change: what this version adds is additive, and each entry says what an older version loses when it opens or saves such a file. The `pyst` API (alpha) goes from 0.11 to 0.22.
- **Preferences ▸ Export ▸ Copy Graph ▸ Editable STF graph** is ticked by default (#788): <kbd>Ctrl</kbd>+<kbd>C</kbd> on a graph pastes into Word, PowerPoint and LibreOffice as an object that a double-click reopens in StokesForge. Its data, whole workbooks included, travel with every copy. On Windows the SVG, PNG and PDF are then not copied: untick the box to copy a plain picture; a line under the box says so there. A box you already ticked or unticked keeps its state.
- **Preferences ▸ Export ▸ Copy Graph** keeps its list of formats and gains the **Editable STF graph** box above; a copy whose data are too large to travel holds the plain images only, with an orange message (#661).
- New built-in themes, which never change, replace those of 1.2 (#649): **Work** (the theme of new graphs unless you chose another in Preferences: left and bottom axes, large texts, thick tick marks, 18 × 12 cm plot area), **Light**, **Dark**, **Article** (black and white, for a journal column), **Slides** and **Slides Dark**. Saving a theme under a built-in name makes your own theme of that name under **User**; the edits you had made to a built-in theme become such themes, nothing lost. The themes file moves to version 2 (an older StokesForge reads it read-only).
- A theme is now a list of chosen parts: **Colours, Fonts, Axes, Legend, Curves, Size** (#635). A graph follows a theme by a link, and the file carries a copy of every theme it uses. Curve colours say where they come from (automatic, theme, picked by hand): a theme leaves alone those you picked, and a theme without **Curves** keeps the curves. **Graph ▸ Apply Theme…** shows the themes in three groups (**In this file**, **User**, **Default**) with **Before** and **After** previews and applies to several graphs in one step; **Save Graph as Theme…** keeps the ticked parts, as a new theme or over one of yours; a look made by hand is listed as a numbered variant (**Dark 2**). The **Theme** page of Graph Properties shows the theme on the graph at once. The `.stf` gains additive fields (a theme's `parts`, `id` and `origin`, a graph's `theme` link, a curve's `color_source`); an older version that saves the file again drops them: the themes keep their look, the links and curve sources are lost.
- `pyst.apply_theme(graph, theme)` without `families=` applies the parts the theme sets, like the Apply Theme window; named families work as before (#635).
- **Graph Properties** is reorganized: a tree at the left chooses the page, and it opens on a new **Essentials** page (title, figure size, font and text scale, then each axis and the legend, with **More…** to reach the detailed page) (#686). The page of an axis has four sub-tabs, **Axis**, **Scale**, **Ticks** and **Labels**, each with one subject (#776), and the fixed help notes are now **?** icons (#783).
- **Preferences ▸ Display ▸ Interface** has a **Show help icons** box that turns the formula help icons off at once (#697).
- No value is left purely automatic in the `.stf` (#634, engine): a graph now stores its **base**, what its Auto fields start from: the built-in text sizes, the font family, the legend metrics, the tick marks (in pixels, so resizing a graph no longer rescales them), the colour-bar thickness and the automatic ink with the background it was computed for. It is written when the graph is created and, for an older project, once when it is opened (the project then shows as modified, like the axis ranges). A later version that changes one of these defaults can no longer change the look of a saved project; a text on Auto still follows the graph's text scale, and a changed background rewrites the stored ink. The ends of colour-bar segments, the width of bars and the place of the legend are written too, like the axis ranges. Applying a theme replaces the base. The base is a new field of the `.stf` file (`base` in the graph record): an older version that saves the file again drops it without a message. An Auto size or width shows its value in grey, for example **16 (auto)**; typing a value, even the same one, makes it yours. The bar width and the legend position the software wrote are flagged as Auto (two more fields of the `.stf`: `bar_width_auto`, `anchor_auto`). New entry **Graph ▸ Update Base** (last, greyed when the graph already has the current defaults, undoable). The tick rule is stored as a rule (a share of the plot area, capped), so small graphs and resized graphs keep drawing exactly as before.
- The color bar has a font of its own (#614): **Font** and **Font size (pt)** on the **Color bar** page of Graph Properties and on the **Text format** toolbar when the bar is selected. On Auto the bar follows the legend's font, and its texts are bigger than before: tick numbers and break labels take the size of the axis tick numbers, the title the size of the axis titles. A graph that already has a bar looks different. The font is a new field of the `.stf` file (under `text_font` in the bar record, written only when set): an older version that saves the file again drops it without a message.
- The automatic legend always stays inside the plot frame (#663): it is placed from its measured size at its **Position** corner, so zoom, pan and typed limits no longer move it; a legend too tall ends with "... and N more", and one too wide overflows on the right only. A dragged legend is attached to the frame from its nearest corner; legends dragged in older files are converted at opening with the same look. The `.stf` gains additive legend fields.
- **Y axis: Right** in the series window now moves the curve, or the whole group, to a **right Y axis layer** of the same plot area, created if needed; **Left** brings it back; the layer stays once the change was confirmed with OK, and before OK going back leaves nothing. One curve of a group leaves its group. Curves moved right are drawn above the left ones and listed after them in the legend (#769).
- A graph saved with an earlier version that has curves on the right Y axis opens with a right Y axis layer that holds them: same curves, values and written ranges. The look can differ: curves on the right are drawn above all the left ones; the legend lists the left curves then the right ones; a right axis whose curves are all hidden stays drawn; a curve whose right axis was hidden uses its own scale again; a group on both sides shows as two groups with the same name; a right axis title you moved keeps its height when both Y axes had a written range, and otherwise goes back to its default place. Version 1.2 still opens what this version saves (#769).
- A plot area takes up to **four** axis layers, instead of three (#769).
- Scripts: `axis="right"` in `pyst.plot`, `pyst.set_graph` and `pyst.add_shape` uses a right Y axis layer, created if missing. `pyst.series(g)` no longer lists the curves on the right: use `axis="right"`, which `series`, the group functions, `color_bar` and `remove_shape` accept. A script's first curve on the right no longer takes the color of the first one on the left. `pyst.__api_version__` is 0.22 (#769).
- A theme numbers the curves over all the layers of a plot area, so a curve on the right no longer takes the color of the first curve on the left (#769).
- The Object Manager lists the graph title and, under each layer, a **Titles and Legend** category (layer title, axis titles, legend, color bar), collapsed by default, with a check box per row and on the category; **Show Titles and Legend** turns it off. **Objects** still holds the free texts and shapes only. While they are listed, unticking a layer now hides its titles and legend too (an overlaid layer, whose legend is hidden at creation, shows a partly ticked box) (#738).
- Free texts and shapes have **Hide** in their right-click menu (all the selected ones at once), and the **Delete** key on a selected title, axis title, legend or color bar hides it and keeps its text; with the Object Manager focused it used to empty a title (#738).
- The Object Manager no longer has a row for the graph itself: the layers are its first level, which saves one level of indentation. Untick each layer to hide a whole graph; **Expand by Default** has no **Graph** box any more (#760).
- Every line of a legend now has the same right-click menu, outline and double-click rename, including the lines of curves on a right Y axis, and **Rename** (menu or <kbd>F2</kbd>) of such a curve opens on its legend line (#771).
- An axis of a graph is now picked only on its line, its ticks and its numbers, plus a few pixels. A right-click in the blank past the numbers, or beside the axis title, now opens the menu of the graph instead of the menu of the axis; a double-click there resets the zoom (#746).
- Outside Page Layout Mode, a graph window has no **Reset Zoom** button or strip under its figure, which takes the full height; double-click, the toolbar and **Graph ▸ Reset Zoom** still reset the zoom (#666).
- A change of layout only (window position, size, order) no longer asks to save; <kbd>Ctrl</kbd>+<kbd>S</kbd> still saves the layout (#632).
- The workspace follows the screen and the windows, and the main window remembers its size (#582).
- The **Font** fields are typed in, with a filtered list (#554).
- A click just beside a menu entry no longer closes the menu, and a second right-click moves it (#764).
- StokesForge's Python (with numpy and scipy, still shipped with the package) now runs outside the application, for the script console, **Run Script File…** and `stokesforge-cli run` as for extensions (#639, #641). The `pyst` functions are the same, `column()` now returns a read-only copy, and `exit()` or `exit(0)` ends a script normally while any other exit is an error that rolls back.
- The user manual is up to date, carries the logo and has a foldable page tree (#781).

### Removed

- The link between a column and the file it came from is gone (#633), with **File ▸ Import ▸ Refresh from Source** and its history entry: it made no sense in this project. To read a file again, use **Reopen Last Import** or import it again. The `.stf` format stops writing `import_source` and gains an additive `imported` marker (only when true, no version change): a file saved before reads as before and loses nothing visible when this version saves it again; versions up to 1.2 that open a file saved by this version see no source on its columns.
- The built-in themes **Publication**, **Publication Wide**, **Presentation**, **Fit + Residuals**, **Kinetics**, **Side by Side** and **Color Map** are removed (#649). A script that names one gets the unknown-theme error.

### Fixed

- Fits, peaks, reconvolution, direct deconvolution, baselines, interpolation, integrals and `integral()` give correct results, or a true refusal, on extremely large or small values (#567, #570, #575, #585, #588, #591, #594, #595, #596, #597, #598, #599, #603, #604, #605).
- More Origin `.opju` files open completely (#580): five byte forms of the format that were refused or cut the windows short are read (a distinct numeric segment of one value, a numeric block without a run header, a non-empty tail on legend annotations, a stored or blob second block, an empty window label). Imports of such files now bring their sheet names, units and formulas.
- Importing more than 200,000 data lines no longer reports a false "several blocks" doubt with a doubled row count (#609).
- The application no longer closes when you drag something (a scroll bar, for example) over a worksheet that has just lost a column it was showing, after an undo for example (#778).
- Grid: a drag started on the column letters keeps selecting whole columns, and a selection drag held at the right edge no longer jitters (#629, #636).
- A logarithmic axis (Log10, Ln, Log2) that covers less than two decades (or less than two powers of e, or of 2) shows round values (2, 5, 10…) instead of a single raw 17-digit number (#680), and an axis under two decades no longer writes half decades with fifteen decimals such as 0.0316227766 (#685).
- Symbols and error bars outside the axis range are no longer piled up on the edge of the plot (#690).
- A typed axis bound is kept when you leave the field, a log axis refuses a bound at or below 0 (#655), and a typed or scripted range, or **Auto**, replaces the zoom of that axis (#583).
- The axes of an overlay layer (**Right Y**, **Top X**) now draw their tick marks and minor ticks, place their numbers like a left or bottom axis, and obey every tick setting of the axis page. Graphs already saved with an axis layer now show its ticks (#763).
- The axes of an axis layer draw their gridlines (#772), and gridlines stay when an axis has no tick labels (#774).
- Hiding a right Y axis no longer moves its curves: its layer keeps its own scale (#754).
- Shapes, texts and reference lines on a right Y axis stay on that axis when its curves are hidden (#768).
- With a color bar, the axes of an axis layer (**Right Y**, **Top X**) keep to the plot area: their line and numbers no longer run into the room of the bar, so the numbers match the curves (#769).
- A color bar no longer covers the title of a right Y axis layer, and the X title of a top axis layer no longer pushes a bar below the graph down (#769).
- The legend of a graph is drawn over the curves of its axis layers, not under them (#769).
- The automatic range of an axis shared by a plot area and its axis layers (the X of a right Y axis layer, the Y of a top X axis layer) now frames the curves of all of them: a curve on a layer that reaches further is no longer cut (#769).
- A mirror axis takes the color of the axis it repeats, and small layout and greyed-row defects of the axis page are fixed (#782).
- A graph with a color bar made by an earlier version no longer grows at its first edit (#743).
- **Delete** removes the curve clicked on the figure (#727), and the layer whose header was just clicked in the Object Manager (#726).
- In the Object Manager, the moved item stays selected after a drop, and a cancelled drag no longer comes back (#705, #701).
- In the Object Manager, a selected layer, "Series" or "Axes" header, or axis row, is highlighted like a selected curve row (background, bold, keyboard focus outline); the "Objects" header stays unselectable, a click in the figure that activates a layer moves the highlight to that layer's header, a click on an axis of the figure highlights that axis row, a folded node lights in place of the selected row it hides (a title, the legend or the color bar included; with **Show Titles and Legend** off, the layer lights), and ↑ and ↓ walk through the headers with the rows (#737).
- On a selected row of the Object Manager and of the import templates list, the green accent strip is no longer hidden under the checkbox or the first letter; in Graph Properties, selecting a row no longer makes it taller. Every check box of the Object Manager is at the same distance from the strip (#760).
- A series whose name you typed with variables, a condition or formatting (`#c`, `#ln`, `*a*`) is listed with the text the legend shows, not with what you typed, in the Object Manager and the series list of Graph Properties; the editors still show what you typed (#766).
- Dragging one free text, shape, title or legend, or drawing a shape or a zoom rectangle, follows the pointer from where the button went down: the first pixels of the gesture are no longer lost, and a width handle pressed near its edge is grabbed (#758).
- **Bold** and **Italic** use the real faces of installed fonts (#574), work with the embedded Fira Sans and Libertinus Sans (their faces are now embedded, so bold text is wider and a **Fixed** size figure can grow; Libertinus Sans has no Bold Italic) (#584), and survive the SVG and PDF exports and Copy Graph in the default font (#586). The buttons show the state of the text and a second click takes the style off (#587). The PDF export now goes through krilla; its text stays selectable.
- Typing in a field scrolled out of view brings it back into view (#681), and a long note wraps and scrolls (#674).
- Small question and alert dialogs always open centred on the whole window (#562).
- Stop works during the very first script run of a session, console or file (#552); a Stop clicked while Python is still starting takes effect as soon as the script runs and does not carry over to the next run.

## [1.2.0] - 2026-11-17

### Added

- Graph Properties: every text size is a field, with **Auto (N)** showing the size actually drawn: **Title size** (General), **Layer title size** (Plot Area), **Axis title size** and **Tick label size** (Axes, per axis), next to the Legend tab's size (fr « Taille du titre », « Taille du titre du calque », « Taille du titre de l'axe », « Taille des étiquettes de graduation »). A size typed by hand is kept as typed whatever the **Text scale (%)**. The `.stf` file gains an additive per-axis `tick_label_size` (format version unchanged; an older version that saves such a file again drops it without a message) (#545).
- Graph Properties › General gets **Font** and **Text scale (%)** (fr « Police », « Échelle du texte (%) »): a graph font and a text scale that every text left on Auto follows (graph and layer titles, axis titles, tick numbers, legend, color bar, free texts added from now on); a text whose font or size was set by hand keeps it. The room reserved for ticks and axis titles grows with the text size, the plot area keeps its size, and a graph with no setting is drawn pixel for pixel as before. The Title fonts theme family carries both, and the format toolbar's « Auto (N) » shows the size actually drawn. The `.stf` file gains additive `text_font`, `text_scale` and a free-text `follows_graph_size` marker (format version unchanged; an older version that saves such a file again drops them without a message). `pyst.set_graph()` accepts `text_font` and `text_scale` (API 0.11). **Reset Parts to Graph Settings** now also puts every font and size set by hand (graph title, layer titles, axis titles, tick label sizes, legend, free texts) back to Auto, in one undo step, and stays enabled when only a size is set; it never touches the graph's own settings or the curves (#545).
- Graph Properties > General **Text color** and **Axes color** now recolor only the parts still on automatic color (#550): a graph keeps a graph-level text colour and axes colour (additive `text_color` / `axes_color` fields of the `.stf` graph record, format version unchanged; an older version that saves the file again loses them). A part with its own colour keeps it. Text color reaches every text (layer titles, legend text and colour bar labels too), a note under each row counts the parts with their own colour, **Reset Parts to Graph Settings** clears them (curves are never touched), a part's Auto reads « Auto (graph color) », and Light and Dark still clear the local colours. `pyst.set_graph` accepts `text_color` and `axes_color` (pyst API 0.10).
- Series window: the Symbol section is shown only for the plot types that draw symbols (Scatter, Line + Symbol, Line + Error Bars), and a new **Symbol every** setting (fr « Un symbole sur ») draws one symbol every N points, counted by data row, identically on screen, SVG, PDF and PNG (#547). On a group page the section shows when at least one member draws symbols and edits reach only those members. The `.stf` file gains an additive `every` field in the symbol (format version unchanged; an older version that saves such a file again drops it without a message). `pyst.plot()` accepts `symbol_every` (API 0.8).
- `pyst.apply_theme(graph, theme, *, families=None, add_missing_layers=False)` applies a named graph theme (built-in, user or project) to a graph, undoable inside the script's group, and `pyst.themes()` lists the themes available; a missing name raises the new `pyst.UnknownThemeError`, and a name shared by several themes takes the project theme, then the user theme, then the built-in, with a warning. Graphs made by a script still take no default theme. A user theme exists on one machine and is unknown to the command line, so a script that names one is less portable (#546). The pyst API moves to 0.9.
- Graph themes can be saved in the project (#540): the `.stf` file gains an additive `project_themes` field (format version unchanged), changed by one undoable command per add, rename, overwrite or delete; a duplicate name in the project is refused, case ignored. An older version that saves such a file again drops the themes without a message. The picker and the Save as theme form follow in the same package (#514).
- A series added to a graph (dragging columns onto it, Add rows, an analysis
  result plotted on it) that goes beyond the written axis range widens only the
  exceeded side, at once, with the margins of Preferences > Display > Graphs
  (#529). It is a history step of its own: the first Ctrl+Z gives the old range
  back and keeps the series, the second removes the series. An orange message
  says which axis widened. A script that adds a curve (`pyst`) never widens.

- Origin detection by content (#509): the application recognises an Origin
  project by its extension or by its first bytes (`CPYA`/`CPYUA`), like the
  CLI and `pyst`, so a renamed Origin file opens the Import from Origin
  window instead of a "not a text file" refusal. A drop of a text file that
  needs a look and an Origin file opens the Import window first and the status
  bar says that the Origin file will open after it.
- Preferences > Display > New > Legend text from offers Custom… (#502): a
  Template row (the Legend tab's own field and validation) sets the template
  that every new graph starts with. An empty template is flagged but kept.

- Legend text source (#499): Graph Properties > Legend has a « Text from »
  setting that chooses which worksheet header row gives every legend entry
  (Long Name, Comments, x', Units, Short Name, Long Name (Units), Long Name,
  Comments, or Custom… with a Typst template that reads the variables
  `#long-name`/`#ln`, `#short-name`/`#sn`, `#units`/`#u`, `#comments`/`#c`,
  `#x-prime`/`#xp`). A series name you typed still wins; an empty chosen row
  gives an empty entry. A row series can show the cell of a chosen column.
  New graphs take their default from Preferences > Display > New. Additive
  `.stf` fields (an older version that saves the file again loses them);
  `pyst` API 0.6: `set_graph(legend_text_from=…, legend_template=…)`.

- Legend box (#507): the legend gets a frame (shown or not, colour,
  thickness), a background (automatic or a colour with opacity), several
  columns (entries fill down first, then the next column), row and column
  gaps and the length of the line sample, all in points. A graph you create
  now has **no legend frame**; an existing file keeps its frame and its look.
  The colour bar uses the legend's font. Additive `.stf` fields (an older
  version that saves the file again loses them); `pyst` API 0.6:
  `set_graph(legend_frame=…, legend_frame_color=…, legend_frame_width=…,
  legend_background=…, legend_columns=…, legend_row_gap=…,
  legend_column_gap=…, legend_swatch_length=…)`.
  The **Legend** tab of Graph Properties edits all of it (with the font, size
  and colour of the format toolbar), and choosing a **Position** puts a
  dragged legend back in its corner.

- Color bar (#499): a layer can color the curves of one or more series
  groups by a value (x' by default; also Comments, Long Name, Short Name,
  Units, or the value of a column for a row series) instead of by their rank,
  on a linear or log scale, and shows the scale as a bar that replaces those
  groups in the legend. Graph Properties has a new **Color Bar** tab (groups
  in bar order with a typed range and a Typst break label each, a chain
  option, position in a corner, below or right of the frame, orientation,
  ticks, title); the group page has **On the color bar**; the colors of a
  group on the bar are greyed out in the Series window; the bar is dragged
  like the legend and a double-click opens its tab. The value color is
  computed at each draw, never stored. Additive `.stf` field (an older
  version that saves the file again loses it); `pyst` API 0.6:
  `pyst.color_bar(…)` (with `length=` / `thickness=`), and `apply_gradient`
  now retains the stops. A bar inside the plot area shows resize handles when
  selected, like a drawn rectangle: pulling one changes the length and
  thickness of the strip, the texts keep their size; below / right of the
  frame only the thickness handle exists. Additive stored fields, one undo
  step per pull.

- Origin projects (#490, #492): an `.opj` or `.opju` file dropped on the window, picked in the
  Import Wizard or reached by File > Import opens the "Import from Origin"
  window instead of the wizard. It lists the workbooks and sheets of the
  project (several files at once are listed together) with a check box for
  each; Import creates one workbook per checked Origin workbook, named after
  its long name, with the Horiba information in the columns' metadata. Only
  workbooks are read: graphs and matrices are left out. `.opju` files
  (Origin 2018 and later) are read the same way; when part of one cannot be
  read, the window says so and some workbooks may lack names. The CLI and
  `pyst.import_file` import the `Data` sheets of an `.opj` or `.opju`.

### Changed

- Page Layout Mode: the page grows from the graphs themselves (#512). On a
  Regular Grid, pulling a graph's outer edge outward (or an internal line with
  Alt) first uses the empty space on that side, then enlarges the page; in Free,
  moving, resizing or nudging a graph past the page enlarges it. Past the edge
  of the drawing area the view zooms out, and coming back while the pointer is
  still outside shrinks nothing. Only the pointer position is read, so the
  gesture is the same on every system and in a virtual machine. The page's
  L-shaped corner handles are gone; a graph moved into a new grid column (row)
  keeps its own width (height). Undo keeps the gesture's name.
- Opening a project made with an earlier version writes its automatic axis
  ranges once (#529): every axis left on Auto, in every graph that has data,
  gets its From and To computed with the new framing rule and the margins of
  Preferences > Display > Graphs, so the figures may be reframed slightly. The
  project then counts as modified and an orange message says how many graphs
  were written; save to keep them. The `.stf` format does not change.
- Axis title (#506): Graph Properties > Axes has one free field, **Axis title**;
  the Units field is gone. A new graph fills its axis titles with a formula that
  reads the column (long name, else short name, then ` / units` only when there
  are some), and typed text replaces it. A file made with an older version keeps
  its look: a title and a unit are joined into one text at load. In-place
  editing keeps the whole text. `.stf` unchanged; `pyst` API 0.7: `set_graph`
  loses `x_unit` and `y_unit` (the titles take the whole text), and `plot()`
  titles the axes of a new graph like the application.

## [1.1.0] - 2026-11-11

### Added

- Import: the six-step Import Wizard is replaced by **one screen** (#488). StokesForge reads every file once, says in sentences what it recognised (delimiter, decimal, encoding, lines of data, x' line, column names, units, long name, sheet name) and shows the file as a grid: click a line number or a value to give it a role, drag the data handles, **File** and **Result** tabs. What it is not sure of is listed under **To check**, with **Mark as Checked** and **Check Now**; the answers are remembered per kind of file (**Answers remembered** in **Manage Templates…**, **Forget** takes one back). The rare settings (date order, leading characters, blocks, missing values, comment prefix, skipped lines) are in an **Advanced** fold; a short first-use guide shows until **Don't show again** (**Show Guide** brings it back).
  - The detector reads **JCAMP-DX** files (not NMR: an NMR file is refused with a clear message, an NMR block of a mixed file is left out and flagged), recognises the instrument from the content, never picks one of several blocks of numbers silently, and guesses a thousands separator only on strict evidence.
  - **Templates** carry conditions (the instrument, the data type, the number of columns, a header line, the file name, the extension): **Save as Template…** proposes a name and shows what triggers the template; **Manage Templates…** edits them. A template that fits is applied at once; when two fit, the one with the most conditions wins and a point to check offers the other. Templates saved before 1.1 are **kept but no longer applied automatically**: their old Auto-select criteria became conditions that are not active, because those criteria were broad (a `.csv` that starts with `ORIGIN;JASCO` fits every JASCO file) and an old template silently misread a file of another shape (a kinetic whose x' line it read as data). Such a template shows **Not automatic** in **Manage Templates…**, stays usable from the **Template:** menu, and **Use Automatically** turns its conditions back on. A template saved from the new window is automatic. The command line and `pyst.import_file` follow the same rule (a named template still works).
  - **Dropping files** imports straight away when nothing needs a look; if a file has a point to check (or cannot be read), the window opens on all the dropped files. **Reopen Last Import…** reopens every file with its own settings.
  - `stokesforge-cli import` and `pyst.import_file` use the same detector and templates (a named template still comes first); the command line skips a file it cannot read and lists it. A sheet takes the title of the file (a `TITLE` key) when it has one, else the name of the file; the **Sheet name** setting in the **Advanced** fold (**Title from the file** or **File name**, saved with templates) makes it always the file name.
  - **Refresh from Source** reads the file again with the stored settings, without detection, and is not promised to give the same result from one version to the next.
  - The window is now titled **Import** (it was the Import Wizard). The `.stf` format stays version 1 and gains optional fields on the stored import settings (`main_until_marker`, `header_props`, `skip_text_rows`, `format`, `name_unit_slash`, `strip_unit_brackets`, `sheet_name_from_file`): a 1.0 that opens and saves such a file again loses them.

- Import: with **One Workbook per File** (or a single file into **New Workbook**), the workbook takes the title of the file (else its name) and its sheet is called **Raw Data** (#488). The sheet keeps that name while no value of an imported column changes. At the first change (a typed or pasted cell, a cleared cell, rows added, deleted or sorted, a column type changed, an x' changed, a formula put on an imported column, an imported column deleted) the sheet renames itself **Sheet1** (the first free `SheetN`) in the same undoable step: Ctrl+Z gives **Raw Data** back. Editing a header (Long Name, Units, Comments), a role, a display format, the order of the columns or adding a calculated column beside is not a change; a sheet you renamed yourself is never renamed again, and **Refresh from Source** keeps the name. The other destinations are unchanged. The `.stf` format stays version 1 and gains one optional field on a sheet (`raw_modified_base`, written only on a sheet that still carries the mark): a 1.0 that opens and saves such a file again drops it and the sheet keeps its name for good.
- Import: **Long Name** and **Comments** can span several sub-header lines (joined with a space), **Units** and **x'** read one line, and x' takes the first number of its text (`t=12.5 s` gives 12.5) (#488). The recipe gains the optional field `join_lines` (`.stf` stays version 1): a project saved before keeps its first-line reading on Refresh from Source, and an older version that saves it again drops the field. Saved import templates all read the new way, and a sub-header line used as Long Name, Units, Comments or x' is no longer listed as file metadata.
- Analysing whole rows of a sheet that has no x' values now works (#493): the
  rows are analysed with the column numbers 1, 2, 3… as x', a **No x' Values**
  window says so and offers **Cancel Analysis**, and the right-click of those
  rows is the rows menu (Plot and Send to greyed out). It used to analyse, in
  silence, the columns the rows cross.

- A transposed sheet has a **Recalculate automatically** box, checked by
  default (#463). Checked, the sheet follows its source by itself; unchecked, it
  is the snapshot it was (banner, **Recalculate**). A value you type in the
  sheet is never overwritten: the whole sheet waits until **Relink** or
  Ctrl+Z. While the box is checked, the source sheet cannot calculate from the
  transposed sheet (a formula, directly or through another sheet, or an
  analysis whose result lands in the source), and the box is greyed with the
  column to fix while one does. Sheets of files saved before this change open
  unchecked. The `.stf` format keeps version 1 and gains the optional field
  `auto_recalc` on the link of a transposed sheet: an older version that opens
  and saves such a file again loses it (the box comes back unchecked, no number
  is lost).

- A detached window or panel says why a gesture did nothing or failed (#471):
  a band at the bottom of that window, for 5 seconds, orange for a refusal or
  a warning, red for an error. While any dialog is open in the main window, the
  gestures of the detached workbooks, graphs and panels are refused with
  "<Dialog> is open in the main window. Apply or cancel it first" (not only
  for Graph Properties as before). A value typed in a detached cell or header
  stays open with its text until the dialog is closed. The refusal is in the
  status bar and the history of the main window, no longer in the footer of the
  dialog. Warnings of the local view of a detached workbook (an unreadable
  clipboard) now show in its window and in the main history.

- Copy, paste and duplicate a folder in the Project Manager (#391): what is
  inside the copy reads the copy (a graph of the copied folder plots the copied
  workbook), and what is outside is still read from the original. Windows copied
  together in one gesture keep each other the same way. Pasting a folder into
  another project brings what it plots.
- An empty **entry row** (marked `*`) is always shown below the last row of a
  sheet (#440), also in a new workbook, which has no row yet. Typing in it
  creates the row, and one Undo removes it. It is not data: not saved, not
  plotted, not part of Select All.
- User manual (#364, #365, #366, #367): the guide chapters, the Shortcuts, Mouse
  gestures and Interface texts references (generated from the application) and
  reproducible screenshots are written, published with each release.

### Changed

- One rule for the status bar messages (#453). Within one action, the most
  serious message stays on the line (a warning is no longer replaced at once by
  the plain message of the same action, for example when adding a sheet that a
  kept formula names, or on Ctrl+S over the size limit); the others are in the
  message list. A warning fades after 30 seconds, an error stays until a later
  action says something (clicking a sheet tab no longer erases it). A plain
  message that no action caused (script finished, recalculation stopped,
  progress) never replaces a warning or an error. The list keeps, per action,
  its last plain message and its warnings and errors; import progress is no
  longer stored in it. Refiled: columns dropped by a paste, and a layout or
  language choice that could not be saved, are now warnings. Refusing a gesture
  in a detached window shows the band each time. In the message list, a long
  message wraps, and the same message said again directly after is one line with
  a count (`Nothing to undo (×13)`) at the time of the last one, so a repeat no
  longer pushes older messages out of the 50. "Nothing to undo" and "Nothing
  to redo" are plain messages (no colour), so a detached window shows no band
  for them.
- Only the workbook and the graph detach (#473): a note and a matrix stay in
  the main window. Their title bar already had no detach icon; the code now
  refuses it too. The manual no longer says that dragging a title outside the
  application detaches a window (no such gesture exists).

### Fixed

- A number being typed in a field is entered on its own target when another
  target is clicked (#498): typing a From on the Bottom axis, then clicking the
  Left tab, sets Bottom and leaves Left unchanged (before, Left received the
  number).
- Legend entries with the same text all show their text on screen (#500):
  before, only the last one did, the others kept their line and symbol with no
  text. The export was already right.
- The third-party notices (`THIRD-PARTY-LICENSES.txt`) are readable by every
  user (#486): the file was written with mode 600 and an installation by the
  RPM, the DEB or `install.sh --system` kept it, so a normal user could not
  open it. The RPM and the DEB now declare the glibc of the archive (2.35):
  an older system refuses the package instead of failing at start.
- **Recalculate**, **Relink** and Analyze Rows on a checked transposed sheet no
  longer empty a row while a column of the source calculates from that sheet
  (#484). They are refused and say why (Column C of Sheet1 calculates from
  Sheet1ᵀ. Remove that formula to follow): the sheet keeps its last numbers and
  stays out of date. Relink says so before asking for confirmation. An
  unchecked sheet is not concerned.
- Enter in a cell of a detached workbook moves the cursor to the row below, as
  in the main window (#470): the move was undone by the window's own selection.
- Ctrl+Z, Ctrl+Y and Ctrl+S now work in the detached windows (#459): the graph,
  the workbook, the Project Manager, the Object Manager and the console undo,
  redo and save the project, even with the cursor in a cell or a field (the
  typed text stays, the last command is undone, as in the main window). A
  dialog open in the main window refuses them with the band. Ctrl+Shift+S saves
  nothing there. Ctrl+Q in a detached window no longer closes it (a typed cell
  seemed lost): nothing closes and the band says "Quit is in the main window".
  A name field of the Project Manager closes when its folder is removed by
  Undo. Help › Keyboard Shortcuts and the manual say that only Undo, Redo and
  Save work in a detached window.
- A dialog open in the main window now stops the keys of the detached windows
  (#460): with Graph Properties (or any dialog) open, Esc, `G` and the arrows of
  a detached graph in Page Layout Mode, and the keys of a detached workbook, the
  Object Manager, the Project Manager and the console, do nothing, and the band
  of that window says why. Letters typed in an open cell or field keep working.
- A detached window can be grabbed by its title, or resized by its edges, every
  time (#457): before, on Wayland, every second grab did nothing, and moving a
  window could then extend the selected columns of a sheet when the mouse
  passed over the column letters. Present on `main` too.
- Esc closes a dialog that is open over a visible workbook (#406): the grid
  no longer takes the key first. While a dialog is open, the keys of the grid
  and of the Project Manager stand aside.
- Saving includes what you are still typing (#465, #466): Ctrl+S, Save As and
  the **Save** answer of the Unsaved Changes question first enter the open
  cell, header field or note, in a detached window too, and the graph title,
  legend name or free text being edited. A number the cell refuses stays open
  and is left out of the save.
- Undoing or redoing a group of changes over formula columns or calculation
  results no longer stops half way (#448): the columns are made to fit and
  recalculated. A manual calculation whose result had to be refitted is marked
  out of date.
- Inserting or deleting rows beyond the last row of the data, when that moves a
  series plotted by rows, now adds its Undo step (#436).
- The axis line, the edge of the plot area, is a target like the numbers of the
  axis (#385): double-click it to open Graph Properties on that axis, even when
  a curve runs along the edge.
- Tick labels never overlap (#397): the number of labels follows the length of
  the axis, so a short axis writes fewer numbers.
- On Windows, dropping files from Explorer onto the application reads the real
  position of the cursor (#383), so the drop reaches the window under it.

### Changed

- The logo in `assets/logo/` is now under GPL-3.0-or-later, like the code (#450).
- Project Manager (#423): a click selects a window or a folder and opens
  nothing; a double-click opens a window or opens or closes a folder, and
  Enter does the same on the selection. There is no more slow click to rename:
  use F2. Left and Right close and open a folder, Shift with Up or Down
  extends the selection, **Cut** then **Paste** moves entries into the
  selected folder in one Undo step, and a copy keeps its name when the
  destination folder does not use it. While the panel has the focus, Ctrl+C,
  Ctrl+X, Ctrl+V, Delete, F2, Ctrl+D and the arrows act on it, not on the graph
  or workbook in front.
- Layer numbers sit at the top left of the layer's own cell (#395), above its
  plot area, instead of at the corner of the graph window. Overlay layers of one
  cell have their badges side by side.
- **Graph Properties** > **Axes** (#396) lists the four sides, Bottom, Left,
  Right and Top, on every layer, each axis named where it is drawn. A side that
  another layer of the same plot area already uses is greyed, with the reason on
  hover. An overlay layer has an **Own scale** box on its Top and Right sides.
  A mirror axis and an overlay axis cannot share a side.
- Primary tabs are on top and secondary tabs are vertical at the left (#393):
  the Preferences rubrics are across the top and the tabs inside a page (Display,
  the axes of Graph Properties) are listed at the left.
- Secondary text (help, reasons) is one step smaller than body text, 11 pt, and
  empty states or labels beside a result are dimmed at body size (#392). The
  header rows of a sheet (x', Long Name, Units, Comments, F(x)) are no longer
  dimmed.
- In a cell, a refused entry or a formula in error tints the cell instead of
  drawing a red frame (#410). The **?** icon of the F(x)= help sits in the next
  cell, so the field keeps the whole width of its cell.
- Pages that scroll keep a margin under their last control (#347).
- The history entry of **Refresh from Source** reads "Refresh from Source", like
  its menu (#451).
- Opening a menu and moving the pointer over another menu title opens that one
  without a click (#343). With no menu open, hovering opens nothing.
- The Formula Functions help and the manual say that `mod(-1e-20, 3)` is 3,
  like Python and Excel (#412).
- A transposed sheet over a formula column no longer says "Out of date" when
  the formula still gives the same numbers, nor after reopening the file (#439).
  The recalculation now keeps the version of a formula column it recomputes to
  the same values. Pasting the same number in the source, or changing a value
  and undoing it, still says "Out of date" until you recalculate; typing the
  number a cell already holds writes nothing, as before. Transposing
  again or recalculating an up-to-date sheet no longer adds an Undo step.
- Pasting a formula that cannot be read behaves like typing it (#433): it is
  kept, framed in red with the reason, and its column is emptied (the copied
  values are never pasted in its place); the other columns of the paste go
  through, one **Undo** restores everything, and it calculates by itself when
  the missing column or sheet appears. The status bar says "The formula of
  column C does not compute: …". A pasted comma range is rewritten and shown
  in orange exactly like a typed one. Scripts (`pyst`) stay strict.
- Status bar warnings use one amber colour, further from the error red.

### Added

- A free graph can store a page (#426), the minimum size of its figure; it is
  an optional `.stf` field (an older version that saves the file again drops it
  without a message). Nothing is visible yet.

- A detached graph window in the Page Layout Mode (#426, #457) is maximized
  with the mode and restored when you leave it, like a graph window in the main
  window, and its **Maximize the window** button, pressed while it is maximized,
  restores it and leaves the mode. On Wayland a detached
  window covering the main window no longer freezes the application: what you
  do in the detached window still takes effect, about a tenth of a second late
  while the main window is hidden.
- A dialog opened from a detached window (Graph Properties, About, the import
  window, a confirmation...) always appears in the main window (#472, which
  replaces the opposite choice of #457). The detached window shows an orange
  band for 5 seconds that names the dialog, and the main window is asked to come
  forward (it does on Windows and X11; on Wayland use the band, the system's
  notice or Alt+Tab). The rule: a content feature works in every window, a global
  feature stays in the main window; object properties (rectangle, arrow) are the
  one exception and stay in their graph's window. Ctrl+Z in a text field of a
  dialog does not reach the model.
- Page Layout Mode (#426): **Layout ▸ Page Layout Mode**, and a toolbar button,
  show a graph as a page with rulers, a grid, handles and a settings strip
  (figure size with a padlock shared with Graph Properties, position and size of
  the selected graph, Align, Same Size, Distribute, Snap, **Grid mode**, and
  when axes are added). Entering or leaving the mode changes nothing in the
  file; **Grid mode** is the layer placement, one undo step. The padlock of the
  figure size now belongs to the graph for the session instead of to the
  Properties window, and two labels of Graph Properties are renamed: the total
  is **Figure size**, the Advanced choice is **When axes are added**.
  In **General**, **Figure size** now comes first in **Size**; the plot area
  sizes (and Left and Top, or the four fields of a Free layer) moved into the
  closed **Advanced** block. Nothing changes in the file.
- A formula kept because a column or a sheet it names does not exist yet
  computes by itself when that column or sheet appears (#433): add the column,
  move one in, rename a sheet, delete a duplicate workbook, or open the file.
  The binding is part of the history entry of that action (one **Undo** takes
  both) and the status bar says which column the formula now reads. A binding
  that would make a loop stays framed. Once bound, the formula holds the column
  by identifier, so moving it later gives no `#REF`.
- Application icon (#388): the StokesForge logo is the icon of the window, of
  the Windows `stokesforge-app.exe` and of its installer, of the menu entry and
  of the `.stf` files (a landscape sheet with the logo), and sits at the top of
  the About window. The same picture at every size. It is in the official
  packages and installers only: the code builds and runs without it, and its
  notice (`licenses/logo/LICENSE`) allows its use with the unmodified software
  only (the wording is a draft, to be reviewed before the release). All windows,
  detached ones included, now carry the application id `stokesforge` that the
  menu entry matches.
- RPM and DEB packages are published with each release (#390, #388): the
  publication switch `PUBLISH_LINUX_PACKAGES` is now 1, so a failure of the
  package jobs blocks the release. The manual says how to install them and that
  a per-user `install.sh` copy shadows the package. `install.sh` also installs
  and removes the icon of the `.stf` type.

- A new graph plotted from a workbook is named after it (#434): "Book1 plot",
  then "Book1 plot 2"… (numbered after the highest existing number, a deleted
  graph leaves a gap) instead of Graph1, Graph2. `pyst.plot` without `name`
  does the same. A graph without series is still named GraphN.

- Project Manager (#425): drag rows to move them. Drop on a folder to put them
  inside it, between two rows to reorder, below the last row to move them to the
  root. A closed folder opens after a second under the pointer, Escape cancels,
  one Undo gives it all back. Every folder is now shown sorted (folders first,
  then by name, Fit2 before Fit10); dropping between rows puts that folder in
  manual order, and right-click > Sort (on the folder, or on the empty area for
  the root) sorts it again. Copying or duplicating a manual-order folder keeps
  the manual order in the copy. The `.stf` file gains an optional list of
  manual-order folders: an older version that opens and saves the file again
  loses those orders.

- Set the total size of a graph (#407): in Graph Properties > General > Size,
  **Graph size** is now two fields, width and height, in the unit of the
  Preferences. Typing one resizes every plot area in proportion (the axes,
  margins and title keep their size; in Free placement the positions scale too),
  the plot area fields follow, and one typed value is one **Undo** step. A size
  the axes cannot fit is brought back to the nearest possible one (orange field,
  bubble with the minimum). A padlock beside the fields keeps the height / width
  ratio of the image taken when it is closed; it is window state, never stored
  in the file. `pyst`: `figure_width` / `figure_height` in `set_graph` (API 0.4).

- Free placement of graph layers (#398), first batch: Graph Properties >
  General > Size > **Layer placement** switches between **Regular grid** and
  **Free**. In Free each layer has its own plot area, set with **Position, left**,
  **Position, top**, **Plot area width** and **Plot area height** (positions are
  page coordinates: read back as typed, unchanged when another layer moves,
  possibly negative); the image is the bounding box of the layers. Switching to Free moves
  nothing; going back to the grid puts layers side by side in a row and gives
  each column and row its largest plot area. **New Layer Beside** places the new
  layer next to the active one without overlap, **Delete Layer** moves no other
  layer. No mouse gestures yet (they come in a later batch). **Additive `.stf` fields** (`layer_placement`,
  and `free_frame` on each panel): an older version that opens and saves a file
  again drops them without a message and shows the grid.

- Layout menu for free layers (#398), third batch: a new **Layout** menu after
  Graph (and **Layout ▸** in the right-click of the figure) holds **Layer
  Placement** (Regular Grid / Free), **New Layer Beside** (moved from Graph),
  **Align** (Bottom, Top, Vertical Center, Left, Right, Horizontal Center),
  **Same Width**, **Same Height**, **Distribute Horizontally / Vertically**,
  **Bring to Front**, **Send to Back** and **Delete Layer**; in Free placement
  only the arranging entries apply. **Shift + click** a layer (or its number
  badge) to select several layers (a second Shift + click removes it): the
  arranging entries then act on the selection, with the active layer as the
  reference, or on every layer when fewer than two are selected. Each is one
  step of **Undo**. A curve hidden by a layer in front no longer shows selection
  handles under it, a detached graph window follows the image when a layer
  goes left of or above its origin (not on native Wayland, where a window
  cannot be placed), and Ctrl+Z pressed in the very frame a drag is released
  undoes that drag.

- Mouse gestures of free layers (#398), second batch (second part): with
  **Layer placement = Free**, drag a layer's plot area with the Pointer tool to
  move it, and drag the outer boundary of a layer (edges and corners) to resize
  it; left and top edges keep the opposite edge still, sizes stay within 36 and
  2000 pt. Edges snap to the edges of the other layers (6 screen points, a
  dashed guide shows it); hold **Shift** for no magnet. Each gesture is one
  step of **Undo** ("Move Layer", "Resize Layer"), and the graph window follows
  the image when a layer goes left of or above its origin (and on Undo / Redo),
  so the other layers stay still on screen. The regular grid is unchanged.

- Stacking and background of free layers (#398), second batch (first part):
  overlapping layers are drawn in creation order (a new layer starts in
  front); right-click a layer or its Object Manager node for **Bring to Front**
  and **Send to Back** (layer numbers are kept), and set a layer's
  **Layer Background** in General > Size. **Auto** paints only where a layer covers
  another one (white, or the graph's color), so a graph without overlap and
  transparent exports are unchanged. A click on the shared area picks the front
  layer, and what lies under a front layer cannot be picked. **Additive `.stf`
  fields** (`stack` in `free_frame`, `layer_background` on each panel): an older
  version that saves the file again drops them without a message.

- `pyst` graph sizes (#399): `pyst.set_graph` gains `plot_width`, `plot_height`
  (plot area of the column / row of `panel`), `plot_left`, `plot_top` (`None` =
  Auto) and `fixed_size`, with a `unit="cm"|"mm"|"pt"|"in"` keyword (centimetres
  by default, never the Preferences unit); values out of range are refused. The
  new `pyst.graph_size(graph, unit="cm")` reads the image size, the plot areas,
  Left / Top and Fixed. `pyst.__api_version__` is now `0.2`.

- `pyst` total image size (#407): `pyst.set_graph` gains `figure_width` and
  `figure_height` (the whole image, in `unit`): the plot areas follow in
  proportion, the axes, margins and titles keeping their size; a value out of
  the range the graph allows is refused with that range. They cannot be
  combined with `plot_width` / `plot_height` in one call.
  `pyst.__api_version__` is now `0.4`.

- `pyst` free placement (#411): `pyst.set_graph` gains `layer_placement="grid"|"free"`
  (applied first in the call), `layer_left` and `layer_top` (position of the layer of
  `panel` in page coordinates, in `unit`, may be negative); in Free `plot_width` and
  `plot_height` size that layer alone and `plot_left` / `plot_top` are refused.
  `pyst.graph_size` adds `layer_placement` and `layers` (left, top, width, height per
  layer). `pyst.__api_version__` is now `0.3`.

- Column formulas (#401): the `^` operator, comparisons (`<`, `<=`, `>`, `>=`,
  `==`, `!=`, true = 1) and row-wise functions in **F(x)=** (`sqrt`, `root`,
  `exp`, `ln`, `log`, `log2`, `logx`, `abs`, `sign`, trigonometry, `round`,
  `floor`, `ceil`, `mod`, `min`, `max`, `if`, `pi()`). A name followed by `(`
  is a function, a lone name stays a column. The Fit gains `round`, `mod` and
  `root`, accepts `pi()` and no longer cares about the case of function names.

- Column formulas (#403): a formula reads a column of **another sheet or
  workbook**: `max(Sheet3!B)`, `B / at(Sheet3!B, 340)`,
  `integral([Book2]Sheet5!B, 10, 100)` (quotes for names with a space or a
  special character, `'Blanc 2'!B`; a workbook is always followed by its sheet).
  The formula follows the sheet when it is renamed or moved, shows `#REF` when
  it is deleted, and a loop between sheets is refused at typing. Two siblings
  can no longer differ only by case. **Additive `.stf` field**
  (`formula_remote` on a column, written only for such a formula): an older
  version that opens and saves a file again drops it without a message, and the
  formula then shows `#REF`.

- Column formulas (#402): functions that give one value for a whole column,
  usable in a row-by-row formula: `at(B, 340)` (linear interpolation at an X,
  empty outside the data), `max`, `min`, `mean`, `sum`, `std` (n - 1) and
  `integral(B)` (same area as the Integration tool), each with an optional X
  range (`max(B, 330, 350)`, bounds in any order, or columns read row by
  row). Example: `B / at(B, 340)` normalizes a spectrum. The X is the column
  paired with B by the rule of the plot; without one the cells show `---` and
  the **F(x)=** cell is framed in red. `max(B)` is the column, `max(B, C)` stays
  row by row, three values are a range. The first argument must be a column
  letter (`max(B*2)` is refused).

- Graph size (#394): the size of a graph is the size of its **plot area**, one
  width per grid column and one height per row, in points, set in Graph
  Properties > General > Size (in the unit chosen in Preferences, centimetres by
  default). The axes, their numbers and the title are added around it, so adding
  or removing one grows or shrinks the image, never the plot area; the plot
  areas of a column and of a row line up. A new graph is 480 x 360 pt; a layer
  added Beside or Below has a plot area of the same size as its reference layer
  and the figure grows. The screen, the exports and the copy of the figure all
  use the same size. A graph from an older file is drawn as before; its first
  edit fixes the plot areas it was drawn with. New additive `.stf` fields on the
  graph (`frame_widths`, `frame_heights`; absent = the old 480 x 360 pt shared
  equally): an older version that saves the file again loses them without a
  message. The outer right and bottom boundaries of a layer are drag handles that
  resize its column or row (one undo step), and the graph window grows or
  shrinks with the graph at the same display scale.
- Fixed figure size and plot area position (#405): Graph Properties > General >
  **Advanced** (closed by default) has **Figure size**: **Grows with the axes**
  (default) or **Fixed**. With Fixed the image keeps room for one axis on each
  side from the start, so adding or removing an axis, a mirror axis or an
  overlaid layer leaves the image and the plot area exactly as they are (for
  slides that switch from one graph to the next). An axis beyond that room, or a
  title (graph or layer), still makes the image bigger, and says so in the status
  bar and under Size. **Size** also gets **Plot area, from the left edge** and
  **from the top edge** (empty = Auto): where the first plot area sits in the
  image, never below what the axes (and the title, for the top) need. Dragging
  the left or top edge of the figure sets them (one undo step; the window grows
  to the left or upward so the plot area stays still on screen). New additive
  `.stf` fields on the graph (`fixed_figure`, `figure_left`, `figure_top`; absent
  = Grows with the axes, Auto): an older version that saves the file again loses
  them without a message.
- Error bars (#360): the first Y Error (X Error) column to the right of a Y
  column, before the next Y column, is paired with it at plot time, and the
  **Y error** / **X error** fields of Series Properties change or remove it
  ("None"; per series, not copied to a group). The bars are now drawn on every
  plot type (Line, Scatter, Line + Symbol, Bar, Error Bars), not only on Error
  Bars. `pyst.plot` pairs the same way unless `x_error=` / `y_error=` is given
  (`None` goes without). A new fit on a series with an error column starts with
  "Weight by the error column" ticked. In the demo, the Uncertainty column now follows Decay.

- Series Properties (#358): a **Y axis: Left / Right** field attaches a series to
  the right axis of its layer (Right shows the axis; "Whole group" copies it to
  the members). It is grayed out on a layer drawn on top.

- Help for the **F(x)=** cell (#404): a **?** icon at the right of the cell while
  it is edited lists the functions by family with an example each (preference
  **Show F(x)= help** in Preferences > Display > Interface). A misspelled function
  name proposes the nearest one, and a wrong argument count says what the
  function takes in words ("takes 1 or 2 arguments", "takes no arguments") and
  names the function to write instead (`log(B, 2)`: `logx`; `atan(A, B)`:
  `atan2`; `sqrt(A, 2)`: `root`).

### Fixed

- A result column with **Recalculate automatically** off (#458) is now marked out of
  date when rows are inserted or deleted in its source sheet. Undo restores the rows
  and leaves the mark until **Recalculate**, like an edit followed by Undo.

- Window names (#437): a folder named `Book1`, `Graph1`, `MBook1` or `Note1` next to the place where a window is created no longer refuses the new unnamed window; the automatic name moves on to the next free number.

- Column type (#431): the Type entries (right-click on a column letter, Workbook > Columns) are greyed, with the reason as tooltip, on a column computed by a formula or produced by a calculation (they used to answer "Change Type" and be silently undone by the next recalculation). On a selection that also holds other columns, only those change. `pyst.set_column_type` raises `InvalidValueError` on such a column.

- Formulas (#428): `round(x, n)` rounds the shortest decimal representation of
  the stored value, like Excel: `round(1.005, 2)` is 1.01 (it was 1), and
  `round(2.675, 2)` is 2.68.
- A transposed sheet whose source holds a formula column is no longer shown stale
  right after opening a file where it was up to date (#430).
- Pasting a Formulas copy of a column no longer ends on the error "This column is
  computed by a formula": the frozen values are not written into a column whose
  formula was just pasted. Pasting a Formulas copy on a data cell of a column now writes
  the formula into the column, like on its F(x)= field, instead of shifted frozen values (#432).
- Formulas (#429): `logx` of an exact power is exact (`floor(logx(1000, 10))` is
  3, `logx(243, 3)` is 5); `erf` and `erfc` keep their relative precision
  everywhere (within 2 ulps on the Boost.Math tables, `erfc` subnormal up to
  27.2, `erf(-0)` is -0); `mean`, `sum` and `std` of a whole column or a range
  use compensated sums (the mean of ten 0.1 is 0.1, the `std` of a constant
  column is 0) and no longer lose a representable result to an intermediate
  overflow (`mean` of two 1.7e308); a number typed or pasted in a formula or a cell
  beyond the `f64` range (`1e400`) or too small to be stored (`1e-400`) is refused with a
  sentence (the cell stays open; a pasted block holding one is refused as a whole; imported values are not checked),
  while a stored formula holding one still loads.
- A custom Fit model typed with a number beyond the `f64` range (`1e400`) or too
  small to be stored (`1e-400`) is refused at entry with the same sentences as
  formulas (**Create** stays greyed; `pyst.analysis.fit` raises and
  `readiness` says `bad_expression`), while a stored model holding one still
  loads and recalculates as before (#438). Once you leave it, the Custom model field is framed in red
  with the reason for every model error (the text stays, an empty field is not
  framed); a stored calculation holding such a number must be corrected before
  Edit Calculation or a range-handle drag works.
- Peak Decomposition window (#384): the preview no longer overflows the window
  (the last tick read "70" instead of "700") and "Keep in Results" no longer
  wraps; the settings column is wider and the preview takes the width that
  remains.
- Formulas (#427): `at(B, x)` on a stored X now returns the stored value exactly
  (it could be off by a rounding error, and `B / at(B, x)` was not exactly 1);
  the same exact read applies to corrections by a reference, integration
  bounds and segment baselines.

### Changed

- Behavior change (#426): resizing and moving graphs with the mouse now happens
  only in the **Page Layout Mode** (**Layout ▸ Page Layout Mode**). The old
  gestures of the Pointer tool are removed: dragging the outer boundary of a
  cell (#394), dragging the left or top edge of the figure (#405), and moving or
  resizing a layer of a Free graph by dragging its plot area or its edges
  (#398), together with their resize pointers. Outside the mode a plain drag in
  the plot area of a Free graph now does nothing, as on a Regular graph. Texts,
  legends, shapes and annotations are still dragged (and their width handles
  pulled), Shift + click still selects layers, and **Ctrl** or middle-button
  drag still pans. The fields of Graph Properties, **Undo** and `pyst` are
  unchanged, and files that store Left, Top or layer frames open and draw the
  same. The history entry "Position Plot Area" is gone.
- Formulas (#433): `0/0`, infinity minus infinity and zero times infinity are
  a failed calculation (`---`), like `ln(-1)`; `1/0` stays infinity. An infinite
  bound of a range means "to the end" (`max(B, 330, 1/0)`), and `integral(B, 2, 2)`
  is 0 when the column has a point. A sheet that holds only constants or
  formulas of other sheets has one row. A formula column copied alone into its
  own sheet (`pyst.duplicate`) reads the same columns.
- Refresh from Source with a shorter file shrinks a sheet that has formula
  columns; they are recomputed on the new length (#433).
- `pyst.set_column_meta(formula=None)` removes the formula and the values it
  computed, like the interface; `keep_data=True` keeps them. `pyst` API 0.5
  (alpha) (#433).
- Formulas (#433): a formula you type in the **F(x)=** field is now always kept
  (Enter, Tab or a click elsewhere closes the field, Esc cancels). When it
  cannot be calculated (unknown column or function, wrong argument count, loop,
  `#REF`, syntax error such as `A +`, number too large) the text stays as typed,
  the column is empty, the cell is framed in red with the reason, and Ctrl+Z
  brings the old formula back. A column the formula could read still follows
  moves. A loop is kept uncalculated, its columns framed. Unreadable and
  looping formulas leave empty cells instead of `---`. A syntax error has one
  short sentence ("The formula is incomplete or not valid…"). A range written
  with a decimal comma (`max(B,1,5)`) keeps its range, is rewritten
  `max(B, 1, 5)` and shows orange for 10 s with the reason, also in the status
  bar. Pasting a formula that cannot be read writes nothing into its column
  (not the copied values either), the other columns go through and the status
  bar names the column. `pyst` raises `InvalidValueError` for every badly
  written formula, `A +` included, and writes nothing.

- The axes are named **Bottom / Top / Left / Right** everywhere in the interface
  (Bas / Haut / Gauche / Droite in French), instead of "X (bottom)", "Secondary Y
  (right)"...: axis tabs, context menu, Object Manager (#358).
- Preferences window (#148): the rubrics (General, Display, Export) are now
  vertical tabs at the left, and Display has the sub-tabs Interface, Object
  Manager and New. Display › Object Manager sets the same lists and
  expand-by-default groups as the panel's menu; Export sets SVG Text and PNG
  Resolution, as Graph › Export does.
- PNG Resolution (#148) is now remembered from one session to the next (it came
  back to ×4).
- Analysis windows (#148): validating a window no longer changes the default of
  Values (Show / Keep in Results) for every analysis. Each analysis remembers its
  own last choice; one never run starts on the new default in Preferences ›
  General › Analysis.
- Linux archive (#389): it is now built on Ubuntu 22.04 and checked in CI, so it
  runs on glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later).
  RHEL, AlmaLinux and Rocky Linux 9 are not supported.

### Added

- Default folders (#148): **File ▸ Preferences… ▸ Folders** shows the configuration
  folder (with **Open Folder** and its files) and the folder of the recovery copies,
  and sets a default folder for **Open and Save**, **Import files** and **Export
  graphs**, typed or picked with **Browse…**. A file dialog starts in that folder the
  first time you use it in a session, then in the last folder you used; an empty field
  keeps the old behavior, and a folder that no longer exists is skipped (the page says
  "Folder not found"). Save As of a saved project starts in the project's own folder.
- Panels (#148): StokesForge now remembers, for the Project Manager, the Object
  Manager and the Script Console, whether each is collapsed or detached and the
  size and position of its window. At launch, a detached panel comes back in its
  window only if the computer has the same number of screens as when it was
  saved, otherwise it comes back attached. On Wayland the position cannot be
  read or set: the window comes back at its size and the system places it.
- Preferences (#148): **Show formula syntax help** (Display › Interface) hides the
  help icon of the formula fields, and **Decimal comma on tick labels** (Display ›
  New) makes new graphs write 1,5; existing graphs and graphs made by scripts do
  not change.
- Histogram and bar series (#359): **Series Properties** has a **Bins** field
  (1 to 65536) for a Histogram series and a **Width (X units)** field for a Bar
  series, Auto by default (gray "Auto (computed width)"; empty the field or type
  `auto` to go back). In "Whole group" scope both are copied to the members of
  the matching type.
- Grid of layers (#357): **Graph ▸ New Layer Beside ▸ Right / Below** adds a
  layer next to the active one, columns dropped on the right or bottom edge of a
  graph create a layer beside the nearest one, and **Delete** in the Object
  Manager removes a layer (with its overlay layers) or an overlay layer alone.
  One undo step each.

- Version display (#382): **Help ▸ About StokesForge** shows the version, the
  license and the project page, with a **Copy** button for a line to paste in a
  bug report; `stokesforge-app --version` and `stokesforge-cli --version`
  (`-V`) print it.

- `pyst.__api_version__` (#356): the `pyst` API now has its own version,
  `"0.1"`, and is marked alpha (the V1 promise that scripts keep working is
  withdrawn until API `1.0`). CI refuses a surface change without a bump and
  a frozen snapshot `tests/api-witnesses/vX.Y.txt`.

- Linux installer (#387): the archive contains `install.sh`. `./install.sh`
  installs for the current user (program in `~/.local/share/stokesforge/`,
  command `stokesforge`, menu entry, `.stf` in **Open with**), `--system` for
  all users in `/opt/stokesforge` (with `sudo`), `--keep-previous` keeps the
  previous version beside the new one, `--uninstall [X.Y.Z]` removes it. It
  never touches projects, preferences or recovery copies.

- User manual skeleton (#362): `manual/`, built with mdBook, attached to each
  release and published on GitLab Pages for final versions.

### Removed

- No built-in import templates (#378): the five templates the program carried
  (Jasco, AnalytikJena, RPE, generic CSV) are gone from the application, the
  CLI and `pyst`. The first launch starts with an empty template list; only
  the templates you saved exist. `pyst.import_file(recipe=...)` and
  `stokesforge-cli import --recipe` refuse the former names («Jasco
  (point-virgule)», «Jasco (tabulation)», «AnalytikJena (sans en-tête)»,
  «RPE (tabulation)», «CSV avec noms de colonnes»). Templates embedded in
  `.stf` files are unaffected: a file imported with one of them still
  reimports.

### Added

- French guard (#377): `scripts/french-guard.py` (and its tests,
  `scripts/french-guard-test.py`) fails CI on French text outside the exempt
  places or a `lang: fr` marker. Run it locally with
  `python3 scripts/french-guard.py`; contributors mark deliberate French test
  data as described in `docs/tests.md`.
- Language (#380): our own files under `vendor/` (fork notes, comments, notices) are
  translated to English, and the French guard no longer exempts `vendor/`.
- Interaction language setting (#377): one line in `CLAUDE.md` and `AGENTS.md`
  sets the language agents use to talk to the developer; the repository stays
  English.
- Minor ticks on axes (#344): a "Show minor ticks" box per axis (on in a new
  graph, off in an existing file), alone or together with the major ticks, the
  number of minor ticks between two ticks, and "Label every" n to write only
  one tick label out of n. Additive fields of the `.stf` format
  (`minor_ticks`, `minor_tick_count`, `label_every`): an older version that
  saves the file again loses them.
- Collapsible "Advanced" block in the Ticks section (#344), closed by
  default, per axis (mirrors included): length of the major and minor tick
  marks (px), thickness (pt) and color of the tick marks, all Auto until they
  are touched (the Auto minor tick mark is half the major one). Additive
  fields of the `.stf` format (`tick_length`, `minor_tick_length`,
  `tick_width`, `tick_mark_color`): an older version that saves the file again
  loses them.

### Changed

- Drop target (#386): while you drag files or columns, the border of the one window that will receive them turns light blue (no more green line inside the workbook, which overlapped the scrollbar); over the workspace only the main window is outlined.
- Repository in English (#377): docs, skills and scripts are translated, and
  renamed accordingly: `scripts/ci-status.sh`, `versions-aligned.sh`,
  `release-publish.sh`, `release-upload.sh`, `release-tag-increasing.sh`,
  `release-tag-on-main.sh`, `perf/measure-windows.sh`; most `docs/` files
  (`docs/chantiers/` is now `docs/work-packages/`); the skills
  `stokesforge-command`, `-explain`, `-rendering`, `-ui-texts`; the crate
  `stokesforge-robustesse` is now `stokesforge-robustness`.
- The demo project is now in English (#379): folders, workbooks, sheets,
  column titles, units, graph names, axis labels, series names and the
  note (`Workbooks`, `Analysis`, `Spectrum`, `Kinetics`, `Panels`,
  `PlotTypes`, `Groups`, `Rows`, `FitGaussian`…), whatever the interface
  language. Absorbance carries no unit; arbitrary units read `a.u.`.
- Axes page of the properties (#344): the "Reverse axis" and "Auto range"
  boxes disappear. The direction of the axis is read from the order of the
  bounds (From > To inverts the axis); From and To are always editable, follow
  the data until something is typed, and typing freezes both bounds (the
  "Auto" button of the row gives them back to the data, direction kept). The
  ticks have their own "Ticks" section.
- When a `.stf` file is opened, an axis that carries `inverted` next to
  increasing bounds has its bounds swapped (the `inverted` field is still
  written in the file, the figure does not change); the `pyst` surface
  (`x_inverted`, `x_auto_range`…) does not change, but `x_inverted=True` also
  swaps the bounds.
- The "Closed Frame" box (Axes page and layer menu) disappears from the
  interface; its settings are made per axis (mirrors, ticks).
- The default name proposed when exporting a graph without a name is
  "graph" (was "graphe") (#374).

### Fixed

- Texts written in French in the English interface (#369): the "(broken
  reference)" placeholder and the "… and N more" line of the legend, the
  Light and Dark theme names, the import failure messages of the status
  bar and the tooltips of the window header buttons (close, detach,
  reattach, maximize, show/hide contents) now follow the interface language
  (en/fr); the "Row N" name of an
  unnamed row series too. Figures exported by a `pyst` script or the CLI keep
  English.
- English text in the tools (#376): the `pyst` docstrings (`help()` in the
  console), the output of `stokesforge-selftest` and `stokesforge-pyhello`,
  the default recipe name of the CLI and of `pyst` ("Untitled", was "Sans
  titre"), the encoding shown for UTF-16 files in the import window
  ("little-endian"/"big-endian"), and the name given to an imported file
  without a stem ("file"). Names and parameters of the `pyst` API do not
  change.
- The robustness probes are renamed `stokesforge-alloc-probe` and
  `stokesforge-stack-probe` (arguments `build`, `undo`, `clear`, `drop`).

## [1.0.1] - 2026-10-27

License fix only (#348), with no code change: StokesForge is under the pure
GPL-3.0-or-later, with no additional permission. The extension exception for
`pyst` of 1.0.0 is removed (`LICENSE-EXCEPTION` deleted). An additional
permission is asked of the author, case by case.

## [1.0.0] - 2026-10-27

Première version publiée. Portage de StokesForge de Python/Qt vers Rust
(l'ancienne implémentation reste au tag `legacy-python`).

### Ajouté

- Application de bureau (Linux et Windows) : classeurs et feuilles, import de
  fichiers d'appareil avec prévisualisation, formules par colonne, graphes
  (rendu, export SVG, PDF et PNG, copie de la figure au presse-papiers),
  historique annulable.
- Analyse : lignes de base, correction, intégrale, ajustements, pics,
  déconvolution, lissage de données (#324).
- Rôles de colonne supplémentaires X3, X4… et Y3, Y4… : calques superposés
  (#168).
- Scripts Python embarqués par le module `pyst`, dont l'API est figée
  (#331) ; `stokesforge-cli import` et `stokesforge-cli run`.
- Première ouverture : un projet de démonstration est offert, enregistré dans
  `demo.stf` du dossier de configuration ; les lancements suivants démarrent
  sur un projet vide.
- Distribution autonome : archive Linux x86_64 et installeur Windows, avec
  l'interpréteur Python embarqué et les notices de licences (#332).

### Installation sous Windows

- L'installeur n'est pas signé : Windows affiche « éditeur inconnu » (ou « Windows
  a protégé votre ordinateur ») au lancement. C'est attendu ; choisir « Informations
  complémentaires » puis « Exécuter quand même ».

### Format de fichier `.stf`

- Version 1 figée (#323) : tout fichier V1 se relira et se migrera jusqu'en V3.
  Un fichier d'une version plus récente est refusé avec un message qui invite
  à mettre à jour StokesForge.
- Les fichiers écrits avant la V1 (développement) ne sont pas garantis.

### Corrigé

- Fichier `.stf` d'un tiers : chargement quadratique, amplification mémoire et
  recalcul non interruptible (#316).
- Séries « ligne » : la suppression de lignes réécrit le numéro de ligne (#307).
- Une courbe tracée depuis une ligne peut être analysée (#253).
- Project Manager : « Hide » ferme la fenêtre comme la croix (#327).
- Tests d'état de l'application : la langue de la personne qui teste ne fuit
  plus dans les tests (#329).
- Fenêtre d'analyse : libellés qui passent à la ligne, pluriel de l'aperçu,
  rond d'aimantation (#334, #335, #336).
