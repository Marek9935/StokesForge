# Analysis

This page covers every analysis tool of StokesForge: corrections, smoothing, integration, curve fitting, peak decomposition and deconvolution. You will learn how to start an analysis, what each method computes, where the results go, and how to change or undo an analysis later.

All analyses work the same way. You pick a method, you adjust its settings in a window with a live preview, and you press **Create**. The result is written as new columns next to your data. The analysis is remembered, so you can edit it, recalculate it, or delete it.

## Starting an analysis

You can start an analysis from four places.

| From | Gesture |
|---|---|
| The menu bar | Select one or more Y columns in a sheet, then use **Analysis**. |
| A column | Right-click the column header, then **Analysis**. |
| A curve | In the Object Manager of a graph, right-click a curve or a group of curves, then **Analysis**. With a graph active, the **Analysis** menu of the menu bar also uses the selected curve or group. |
| A row | Select whole rows of a sheet, right-click, then **Analysis**. See [Analysing rows](#analysing-rows). |

The entries are grayed out until at least one Y column (or curve) is targeted. Select a column first if they are not available.

### The Analysis menu

The **Analysis** menu groups the methods in four categories.

| Entry | Methods |
|---|---|
| **Data Manipulation** | **Constant…**, **Linear…**, **Polynomial…**, **Anchor Points…** (baselines), **Reference Correction…**, **Adjacent Averaging…**, **Savitzky-Golay…**, **Rolling Median…** |
| **Fitting** | **Linear…**, **Polynomial…**, **Exponential…**, **Exponential with Plateau…**, **Two Exponentials…**, **Logarithm…**, **Power…**, **Gaussian…**, **Lorentzian…**, **Custom Model…** |
| **Peaks and Deconvolution** | **Decompose Peaks…**, **Reconvolution…**, **Direct Deconvolution…**, **Linear Combination Fit…** |
| **Integrate…** | Opens the Integrate window directly. |

Below these, **Recalculate Out of Date** refreshes every analysis whose data changed. It is grayed out when everything is up to date.

At the bottom of the menu, the last three analyses you ran are listed. Click one to open the window with the same settings. <kbd>Ctrl</kbd>+click (<kbd>Cmd</kbd>+click on macOS) runs it at once on the current selection, without opening the window. For a correction that can replace the original data, the same shortcut replaces the original data of the selection. <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes it.

The right-click menus have an **Analysis** submenu with one entry per category: **Data Manipulation…**, **Fitting…**, **Peaks and Deconvolution…** and **Integrate…**. These entries open the window of the category, with the last method you used in it already chosen. You pick the method inside the window.

## The analysis window

The window title is **New analysis: ** followed by the category. The settings are on the left, in three blocks (**Input**, the method settings and **Output**). The preview of the curve with the result drawn on it is on the right, with the computed values underneath.

<img src="../images/analysis-baseline.png" alt="The Data Manipulation window on Graph1 with a polynomial baseline: two background zones marked on the preview, the corrected curve and the baseline drawn on it." width="1000">

The preview updates as you change a setting. Long computations run in the background. While one runs, the old result stays visible and the text **Calculating…** appears.

**Create** is grayed out while something is missing, for example a reference column or a background zone. The reason is written in the window and in the button tooltip. When you edit an existing analysis, the button reads **Update**.

### Input

The **Input** block shows the curve being analysed. When you selected several columns or curves, the window works on a batch. The arrows <img class="icon" src="../images/icons/caret-left.neutral.svg" alt=""> **Previous series** and <img class="icon" src="../images/icons/caret-right.neutral.svg" alt=""> **Next series** move through the batch, and the text **Series 2 of 5** shows where you are. The settings apply to all series of the batch. The preview shows one series at a time.

When the window belongs to a category with several methods, the block **Analysis type** lets you switch between them: **Correction**, **Reference** and **Smoothing** for Data Manipulation, or **Peak Decomposition**, **Reconvolution**, **Direct Deconvolution** and **Linear Combination Fit** for Peaks and Deconvolution. The settings of each method are kept when you switch.

### Working in the preview

The preview is clickable. The gesture depends on the method.

| Gesture | Effect |
|---|---|
| Click (**Point** tool) | Places a point: an anchor, a baseline point or a peak position. |
| <kbd>Shift</kbd>+click | Snaps the point to the curve, using the mean of the nearest points. |
| <kbd>Shift</kbd>+wheel | Sets how many points the snapping averages. The default is 5. |
| Drag (**Zone** tool) | Marks a zone or a range on the X axis. |
| Right-click | Removes the marker under the pointer. |
| <kbd>Ctrl</kbd>+wheel | Zooms. Over an axis, only that axis zooms. |
| <kbd>Ctrl</kbd>+drag | Moves the view. |
| Double-click | Resets the view. |

The wheel alone does nothing. The method chooses the tool for you: zones for **Polynomial on background zones** and **Constant (zone mean)** baselines, integration ranges, fits and reconvolution; points for the others. Only **Decompose Peaks…** offers both tools, as the **Point** and **Zone** buttons. The same values can always be typed in the fields on the left.

### Computed values

Under the settings, the **Results** zone lists the computed values: areas, fit parameters, R² and so on, with the standard error in its own **±** column. Values are shown without unit. Hover a value to see it with full precision. To copy, see the gestures below.

Warnings appear above the values. The warnings you may meet are:

| Warning | Meaning |
|---|---|
| The X step is not constant | The result may be inaccurate (Savitzky-Golay, deconvolution). |
| The fit did not converge | The model does not reach the data. Check the starting values. |
| N parameter(s) are not determined by the data | Those parameters get no uncertainty. |
| N negative points were set to zero | Richardson-Lucy deconvolution needs non-negative data. |
| The response is cut off above 1% of its peak | The lifetimes of a reconvolution may be biased. |
| No response point before its rise: no floor was subtracted | **Subtract the response floor** is ticked but the response has no point before its rise (or is flat): the response is used as it is. |
| The response has a different X step than the data | Check that the signal and the response use the same scale. |
| N point(s) were interpolated across an empty cell of the reference column | A hole in the reference was bridged. |
| N division(s) by zero were left empty | The corresponding cells stay empty. |
| Very large Y values: calculated at another scale, the result is exact | Direct deconvolution, fit, peaks and reconvolution; Y was divided by a power of two, then the values were multiplied back. |
| Reduced χ² too large to be stored: cell left empty | The reduced χ² of an unweighted calculation on huge Y does not fit in a number; the other results are right. |
| The constrained polynomial was fitted on X values far from 0 | Precision may be low. Subtract the mean of X first. |

Fits, peaks and reconvolution also work on a very large or very small X: X is divided by a power of two before the calculation and the results (centres, widths, decay times, slopes, areas) are given back in your units, with no warning. Two refusals remain:

- **A fitted value is beyond the range of numbers. Rescale X or Y first**: a result would be larger than a number can hold, or so small that it would be stored as 0. Change the unit of X or Y (divide or multiply the column) and run the analysis again.
- **X values are too large or too small for this model. Rescale X first**: a custom model, a power law or a logarithm cannot be scaled automatically; this appears only when X is beyond about 1e120 or below 1e-120. Below that, nothing changes.

Rows without a valid X, Y or error value are ignored, and the window says how many (**N rows without a valid X, Y or error were ignored**).

## Output settings

The **Output** block decides what is written and how the analysis is kept. **Create** (or **Update**) always keeps the computed values, which you find again in the [Results pane](#the-results-pane) and, for one column, in the [Results row of its header](#the-results-of-a-column); closing the window without it keeps nothing.

### The results zone

Under the preview, the window shows the computed values live, in the **Results** zone: one line per value (name, value, and its **±** uncertainty in its own column), with one column per series. A series that is still being computed shows **Calculating…**; the window stays usable. Below the table, the inputs used (the series, the reference column, the ranges) are plain text lines you can copy. Corrections, baselines and smoothing show no zone, only their warnings.

To copy:

- Select with the mouse, as in any text. The tabs between the cells are kept, so the selection pastes as a table in Excel.
- Double-click a value, or click the copy icon right of it (**Copy the exact value**): the number alone, with a dot and all its digits, without unit or uncertainty. The icon darkens while you hold the click.
- **Copy All**, at the top right of the table, copies the headers and the exact values. It pastes as a real table in Excel and Word.

A value keeps at most 6 significant digits, and its uncertainty is rounded to the same decimal.

| Setting | Effect |
|---|---|
| **New column** / **Replace original data** | Corrections and smoothing only. See [Replacing the original data](#replacing-the-original-data). |
| **Write to**: **Next to the source column** / **New workbook** | Where the new columns go: right after the source Y (default), or into a new workbook. See [Where the results go](#where-the-results-go). Not offered with **Replace original data**, for a calculation that writes no column, nor when editing a calculation. |
| **Copy** | With **New workbook** only: one checkbox per input column (the source Y, its error column, the instrument response with its X) to copy next to the result. The copies follow their source. |
| **Result columns** | Which columns the method writes, one checkbox per kind of column. See [Choosing the columns](#choosing-the-columns). Not shown with **Replace original data**. |
| **Add to graph** | Plots the new columns on the graph that shows the curve, in the same undo step. Only shown when a graph plots the curve. If several graphs plot it, a list lets you choose. |
| **Recalculate automatically** | Recalculates the columns whenever the source data change. When off, the columns are marked out of date instead. |
| **Warn when R² is low** | Opens a dialog after the calculation when the R² of a fit is below 0.6. |

When **Recalculate automatically** is off and a script deletes a row (`pyst.delete_rows`), undoing that script after a **Recalculate** can leave the result columns out of date, with an empty row and an old value; **Recalculate** puts them right.

**Recalculate automatically** is on by default, except for **Reconvolution**, **Direct Deconvolution** and batches of more than 20 series, because these are slow. For a large batch, the window reminds you that recalculating each change can be slow.

### Where the results go

Result columns are inserted in the same sheet, right after the Y column they come from, unless you choose **New workbook** in the Output block (see below). Their names follow a fixed pattern, with the long name of the source column when it has one.

| Method | Columns written |
|---|---|
| Baseline correction | `<name> (<column>-corr)`; optionally `Baseline of <column>` |
| Reference correction | `<name> (corrected)` |
| Smoothing | `<name> (smoothed)` |
| Integration | Optionally `Cumulative integral of <column>` and `Normalized integral of <column>` |
| Fit | `<name> (fit)`; optionally `<name> (resid.)` |
| Peak decomposition | `<name> (fit)`; optionally residuals, `Peak N of <column>`, `Background of <column>` and `Sum of peaks of <column>` |
| Reconvolution | `<name> (fit)`; optionally residuals, `Exponential N of <column>` (one per exponential) and `Background of <column>` |
| Direct deconvolution | `<name> (deconvolved)` |
| Linear combination fit | `<name> (fit)`; optionally residuals and `Reference N of <column>` (one per reference, multiplied by its weight) |

#### Choosing the columns

The **Result columns** list of the Output block has one row per kind of column the method can write, each with a checkbox: **Fit**, **Residuals**, **Peaks** (one column per peak), **Exponentials** (one column per exponential), **Background**, **Sum of peaks**, **Baseline**, **Cumulative integral** and **Normalized integral**. It is the same list for both destinations, next to the source column or in a new workbook, and it is the only place where these choices are made. The main curve of a method (the fit, the corrected curve, the smoothed curve, the deconvolved curve) is always written: its row is ticked and greyed. Editing a calculation shows the columns it writes; unticking a row removes its columns, ticking one adds them after the existing ones. A recalculation never adds a column.

#### Writing into a new workbook

With **New workbook**, the result columns go into a new workbook of one sheet, created in the folder of the source workbook and named `<source workbook> – <method>` (made unique). The X column of the series is always written first. Under the choice, one checkbox per input column, unticked by default, adds a copy of it next to the result: **Copy** the source Y, **Copy (errors)** its ± column, and, for a reconvolution, a direct deconvolution or a reference correction, **Copy with its X** the instrument response or the reference, with its own X column, as measured. A calculation on several series writes one sheet: the X columns first (a single one when the series share it), then for each series its ticked copies followed by its result columns, and last the instrument response or the reference with its own X.

The result columns stay linked to the calculation exactly as after the source Y: **Recalculate**, **Edit Calculation…**, the Results and **Delete** work as before, and the columns stay read-only. The copies are read-only too: they read their source column, so they follow it when the data change. **Add to graph** plots the result against the X of the new workbook. The whole is one undo step. **Edit Calculation…** cannot change the destination; a column you tick later (the residuals, for example) is added after the existing ones in the new workbook.

The columns carry the unit of the source column. They are read-only, because the analysis owns them. To type in one, first detach it (see [Editing, recalculating and undoing](#editing-recalculating-and-undoing)).

## Data manipulation

### Baseline correction

A baseline correction removes a background from a curve. You describe the background in one of five ways, then choose what to do with it: **Subtract** (the corrected value is `y − baseline`) or **Divide** (`y / baseline`). A division by zero leaves the cell empty and is counted in a warning.

The window title of this family is **Correction**. Choose the shape of the background in the first row of the method settings.

| Shape | How you define it | Menu entry |
|---|---|---|
| **Constant (point)** | Click one point. <kbd>Shift</kbd> snaps it to the curve using the local mean. You can edit its X and Y in the fields. | **Constant…** |
| **Constant (zone mean)** | Drag one X range. The mean of Y in the range is the flat background. A new range replaces the previous one. | **Constant…** |
| **Straight line through two points** | Click two points on the preview. | **Linear…** |
| **Polynomial on background zones** | Drag across the zones where there is only background. A polynomial of the chosen **Degree** (1 to 9) is fitted on the points of these zones by least squares. Degree 1 is a straight line. | **Polynomial…** |
| **Curve through anchor points** | Click anchor points on the preview. A right-click removes one. **Segments** joins the anchors with straight segments. **Spline** draws a smooth natural cubic spline through them. | **Anchor Points…** |

Outside the first and last anchor, the curve is extended. Two anchors must not share the same X value. The polynomial needs enough points in the zones for its degree; if not, the window tells you to widen the zones or lower the degree.

Tick **Baseline** in the **Result columns** list of the Output block to also write the baseline itself in a column. This helps to check the correction on a graph.

### Reference correction

A reference correction combines your data with a reference curve, such as a blank or the spectral response of a detector. The window title of this family is **Reference**.

1. Select the Y columns to correct and choose **Analysis ▸ Data Manipulation ▸ Reference Correction…**.
2. In **Reference column**, choose the column that holds the reference. The list shows the other Y columns of the workbook. To use a column of another workbook or folder, type its path in the field, for example `[Book2]Sheet1!B` (or `/Lab/[Book2]Sheet1!B`), and press Enter. A column that cannot be used (an X column, a text column, an empty column, one of the analysed series, a result of this calculation) is refused with the reason, and the previous choice stays. A reference from another workbook is shown by its path. To browse instead of typing, press **Pick in Workbook** beside the field (see [Picking a column in a workbook](#picking-a-column-in-a-workbook)).
3. Choose the operation: **Divide** (`y / reference`), **Multiply** (`y × reference`) or **Subtract** (`y − reference`).
4. Press **Create**.

The reference is interpolated linearly on the X values of your data. Where your data lie outside the X range of the reference, the corrected cell stays empty: StokesForge does not extend a measurement it does not have. The window counts these points as **Points outside the reference**. An empty cell in the middle of the reference is bridged by interpolation and reported in a warning.

The analysis keeps its own copy of the reference values, shown as `copy of <name>`. The copy is taken when you create the analysis.

### Picking a column in a workbook

**Pick in Workbook**, beside the **Reference column** field (and the **Instrument response** field of Reconvolution and Direct Deconvolution, and each **Reference** row of the Linear Combination Fit), hides the analysis window so you can browse the project and choose the column by clicking it.

- A violet frame appears around the main window and around every detached window. A small hint in the bottom right corner of the main window says what to pick.
- Browse as usual: double-click a workbook in the Project Manager to open it, switch window or sheet tabs, scroll, move or resize windows. Windows can be docked or detached.
- Click a column, its letter, a header row or a cell: the whole column is highlighted in violet, like a selected column, and its name appears in the hint. Press **Use This Column** to confirm. A **double-click** anywhere in the column picks it at once.
- A column that cannot be used does nothing when clicked. Hover over it to read the reason.
- For the references of a **Linear Combination Fit**, <kbd>Ctrl</kbd>+click (<kbd>Cmd</kbd>+click on macOS) adds a column to your selection, or removes it if it is already selected, in any workbook, so you can take columns from several workbooks. A plain click selects that column alone. Press **Use These Columns** to confirm.
- For the references of a **Linear Combination Fit**, you can also take a range of columns: <kbd>Shift</kbd>+click from a column you clicked to another one in the same sheet, or drag across the column letters. The columns of the range are highlighted and the hint says how many; press **Use These Columns** to confirm. The first column fills the row you started from and the others are added as new rows, in the order you selected them (column order for a range); a column that cannot be used is left out.
- Press **Esc** (in any window) to cancel. The analysis window comes back unchanged; nothing is added.
- While you pick, nothing can be edited: typing, undo, drops, menus that change the project and deleting are refused, and the frame flashes. You can close windows with their cross, as usual. The **Detach** and **Reattach** buttons of the windows are greyed out until the pick ends.

When you confirm or cancel, the windows stay exactly as you left them (opened, closed, moved or maximized), and each workbook keeps the sheet it shows. Only the analysis window comes back.

### Smoothing

Smoothing replaces each point by a value computed from its neighbours. Choose the method in the first row of the settings, or from the menu.

| Method | What it does |
|---|---|
| **Adjacent averaging** | Mean of the neighbours in the window. |
| **Savitzky-Golay** | Fits a polynomial over the window and keeps its central value. It keeps peak heights better than an average. |
| **Rolling median** | Median of the neighbours. It removes isolated spikes. |

Settings:

- **Width in points** or **Width in X units**: choose the unit of the window. In points, the field is **Width (points)**. It is odd, between 3 and 1001, and the field steps by 2. An even number is raised to the next odd one. In X units, the field is **Width (X units)**; the width is converted to points with the median X step.
- **Polynomial order** (Savitzky-Golay only): 2 to 5.

Neighbours are taken by rank after sorting by X, not by distance. At the ends of the curve, the data are mirrored, so the result has as many points as the input and no shrinking window. A window wider than the curve is reduced to fit. The window used is shown as **Width used (points)**.

Savitzky-Golay assumes a constant X step. If the step varies by more than 1%, a warning appears and the result is still computed.

The defaults are a window of 5 points for averaging and median, and 9 points with order 2 for Savitzky-Golay.

### Replacing the original data

For a baseline, a reference correction or a smoothing, the **Output** block starts with two choices: **New column** and **Replace original data**.

With **Replace original data**, the corrected values overwrite the Y column instead of creating a new one. The column keeps its length and its empty cells. The curves that plot it follow the new values. Instead of the usual output settings, the window says that the correction replaces the source values, that its settings remain in Results, and that Undo restores the original data.

Limits:

- The choice exists only when you create a correction. It is not offered when you edit one.
- It is disabled for columns that are themselves calculated or that hold a formula.
- When several curves use the same data, StokesForge asks for confirmation in a window titled **Replace original data**: they will all show the corrected values. Press **Replace** to go on.

Nothing is recalculated afterwards, because the replacement is not a live link: the settings do not reopen. A small mark in the column header says that the original data were replaced. Its tooltip points to the Results pane.

To go back, use <kbd>Ctrl</kbd>+<kbd>Z</kbd> right after the replacement, or later select the correction in the [Results pane](#the-results-pane) and press **Restore Original Data**. This puts back the values from before the correction and overwrites what you typed since. The button is grayed out when no original values were kept. A column corrected several times keeps one set of raw data, the one from before the first correction.

## Integration

**Analysis ▸ Integrate…** computes areas under the curve by the trapezoid method, in the X units as they are. A wavelength curve is integrated in wavelength, an energy curve in energy. There is no unit conversion.

The curve is sorted by increasing X first, so the area of a positive signal is positive whatever the direction of the recording.

<img src="../images/analysis-integration.png" alt="The Integrate window on Graph1: one range from 470 to 570 nm, its shaded preview and the computed area." width="1000">

Settings:

- **Range**: use **Add Range** or drag across the preview to add an X range. Each range has two bounds, separated by **to**, and a <img class="icon" src="../images/icons/trash.danger.svg" alt=""> **Remove** button. Leave a bound empty to take the end of the data. Without any range, the whole curve is integrated. A range that holds no point is refused.
- **Area down to zero** or **Area above the line between the bounds**. The first integrates down to Y = 0. The second subtracts the straight line that joins the curve at the two bounds, which gives the area of a peak above its local baseline.

In the **Result columns** list of the Output block, **Cumulative integral** writes a column with the running integral and **Normalized integral** writes the curve divided by the total area.

The values shown are **Area 1**, **Area 1: from**, **Area 1: to** and so on for each range, then **Total area**. The edges of a range are interpolated on the curve.

To use the area inside a column formula, for instance to normalize a spectrum to its area, write `integral(B)` (or `integral(B, 300, 400)` for a range) in the **F(x)=** row: it gives the same result as this tool with the area down to zero. See [Values of a whole column](projects-and-workbooks.md#values-of-a-whole-column).

## Fitting

**Analysis ▸ Fitting** fits a model to the curve by least squares. Pick a model from the menu, or from the **Model** list in the window.

<img src="../images/analysis-fit.png" alt="The Fitting window on Graph1: a Gaussian model fitted on the main peak (490 to 550 nm), with its parameters, the residuals and R squared." width="1000">

| Model | Formula | Parameters |
|---|---|---|
| **Linear** | `y = intercept + slope · x` | `intercept`, `slope` |
| **Polynomial** | `y = c₀ + c₁x + … + cₙxⁿ` | `c0`, `c1`, … (**Degree** 1 to 9) |
| **Exponential** | `y = A · e^(−x/τ)` | `A`, `tau` |
| **Exponential with Plateau** | `y = y₀ + A · e^(−x/τ)` | `y0`, `A`, `tau` |
| **Two Exponentials** | `y = y₀ + A₁e^(−x/τ₁) + A₂e^(−x/τ₂)` | `y0`, `A1`, `tau1`, `A2`, `tau2` |
| **Logarithm** | `y = a + b · ln x` | `a`, `b` |
| **Power** | `y = a · x^b` | `a`, `b` |
| **Gaussian** | `y = y₀ + A · exp(−4 ln 2 · (x − xc)² / fwhm²)` | `y0`, `A`, `xc`, `fwhm` |
| **Lorentzian** | `y = y₀ + A / (1 + 4 (x − xc)² / fwhm²)` | `y0`, `A`, `xc`, `fwhm` |
| **Custom model** | Your expression | One per name in the expression |

For the Gaussian and the Lorentzian, `A` is the height above `y0` and `fwhm` is the full width at half maximum. The window shows the formula of the chosen model.

### Method

Linear, polynomial and logarithm models are linear in their parameters. They are solved directly by linear least squares. The other models, and any model with fixed or bounded parameters, are fitted by the Levenberg-Marquardt algorithm. It starts from your initial values and stops when the fit no longer improves. Lifetimes (`tau`) and widths (`fwhm`) are kept positive.

### Parameters

A table lists every parameter, with these columns.

| Column | Meaning |
|---|---|
| **Start** | Initial value. Leave it empty (`auto`) to let StokesForge estimate it. |
| **Fixed** | Check it to keep the parameter at its **Start** value instead of fitting it. |
| **Min**, **Max** | Bounds. Leave empty for no bound. |
| **Shared** | Shown for a batch. A shared parameter has one value for all series (global fit). |

The **Auto** button fills the **Start** column with an estimate computed from the data shown. For a difficult fit, good starting values matter more than anything else. A fit that does not converge is reported by a warning and still shows its best attempt.

If you fix every parameter, the fit is refused: free at least one. Inverted bounds are refused too.

### Custom model

Choose **Custom model** and write `y` as a function of `x`, for example `a*exp(-x/b)+c`. Every name other than `x`, `pi` and `e` becomes a parameter, in the order of its first appearance. Multiplication must be written with `*`: `2x` is not understood.

You can use `+ - * / ^`, parentheses and these functions: `exp`, `ln`, `log` (base 10), `log10`, `log2`, `logx(x, b)`, `sqrt`, `abs`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `sinh`, `cosh`, `tanh`, `erf`, `erfc`, `sign`, `floor`, `ceil`, `pow`, `min`, `max` and `atan2`.

- A syntax error message tells you the position of the mistake in the expression.
- A number the computer cannot store is refused too, with the sentence you know from formulas: beyond about 1.8e308 (`1e400`), or non-zero but under about 4.9e-324 (`1e-400`). Write `0` for zero. While the model holds one, **Create** stays greyed and the message names the number (without a position).
- Whatever the mistake in the expression (syntax, unknown function, number out of range), the footer and the preview give the message while you type, and the field is framed in red once you leave it (its message appears when you hover it); the frame goes away when you click back in to correct the text, which stays in the field. An empty field is not framed.
- A calculation saved earlier with such a number still opens and recalculates, but you must correct the number before you can edit it (**Edit Calculation…** keeps **Update** greyed) or drag its range handles on the graph.

### Range, weights and residuals

- **Range**: fits only the X range you give. Leave both bounds empty to fit all the data.
- **Weight by the error column**: shown when the series has an error column, for example the Y Error column to the right of its Y column (see [How columns become series](graphs.md#how-columns-become-series)). It is ticked when you open the fit on a series that has an error column; untick it to fit without weights. The error is used as the standard deviation of each point. A missing, zero or negative error makes the fit stop with a message; fix it or turn weighting off.

**Residuals**, in the **Result columns** list of the Output block, writes the `data − fit` column.

### Goodness of fit

The values under the preview are the fit parameters with their standard errors, then:

| Value | Meaning |
|---|---|
| **Points used** | Number of points in the fit. |
| **R²** | Coefficient of determination. |
| **Reduced χ²** | Sum of squared residuals divided by the degrees of freedom. |
| **Degrees of freedom** | Points minus free parameters. |

R² is orange when it is below 0.95 and red when it is below 0.8. An R² below 0.6 also triggers a dialog titled **Low R²** after the calculation, unless you turned off **Warn when R² is low** in the **Output** block or in **File ▸ Preferences…**. A badge in the status bar counts the low-R² results.

## Peaks and deconvolution

### Peak decomposition

**Analysis ▸ Peaks and Deconvolution ▸ Decompose Peaks…** fits a sum of peaks to a curve, together with a background.

Settings:

- **Peak shape**: **Gaussian**, **Lorentzian** or **Voigt**.
- **Background**: **None**, **Constant** or **Linear**. It is fitted at the same time as the peaks.
- **Same width for all peaks**: forces one common width.
- **Keep positions within ±**: keeps each peak centre within the given distance of its starting position.
- **Range**: fits only an X range.

To place peaks yourself, switch to the **Point** tool and click the preview. Each peak appears in the list as **Peak 1 at**, with its position, and a <img class="icon" src="../images/icons/trash.danger.svg" alt=""> **Remove** button. If you place none, StokesForge detects them: it keeps the local maxima that stand out by at least **Minimum prominence (%)** of the data range, up to **Maximum peaks**. The defaults are 5% and 6 peaks; the maximum is 100. If detection finds nothing, the window asks you to place a peak or lower the prominence.

The values are listed for each peak: **Peak 1: height**, **center**, **FWHM**, **area** and **area (%)**. For a Voigt peak, the Gaussian and Lorentzian widths are given too. The background appears as **Background: offset** and **Background: slope**. The fit statistics are the same as for a fit.

The **Result columns** list of the Output block chooses what is written: **Peaks** (one column per peak), **Background** (when the decomposition has one), **Sum of peaks** and **Residuals**. The first three are ticked by default.

<img src="../images/analysis-peaks.png" alt="The New analysis: Peaks and Deconvolution window on Graph1, with Peak Decomposition chosen: Gaussian peaks with a Constant background detected on the spectrum. The preview shows the two fitted peaks (centred near 520 and 610 nm), their sum and the Residuals; the list gives Peak 1 and Peak 2 with height, center, FWHM, area and area (%), the background offset, Points used, R², Reduced χ² and Degrees of freedom." width="1000">

### Reconvolution

**Reconvolution** analyses a decay measured with an instrument response function (IRF), for example a fluorescence lifetime. It fits a sum of exponentials convolved with the response.

1. Choose **Analysis ▸ Peaks and Deconvolution ▸ Reconvolution…**.
2. In **Instrument response**, choose the column that holds the measured response, from the list of the workbook by typing its path (`[Book2]Sheet1!B`) when it sits in another workbook or folder, or with **Pick in Workbook** (see [Picking a column in a workbook](#picking-a-column-in-a-workbook)). A column that cannot be used is refused with the reason.
3. Set the number of **Exponentials** (1 to 4).
4. Set the **Response shift** and check **Fit the shift** if it should be fitted.
5. Choose the **Background** (see below).
6. Adjust the starting values in the table, then press **Create**.

The signal and the response must share the origin of the X axis. The response is normalised to a sum of 1 and resampled on the signal grid. The model is the sum `Σ Aᵢ e^(−t/τᵢ)` convolved with the response shifted by `shift`, plus the constant background `bkg`. The parameters are `bkg`, `A1`, `tau1`, `A2`, `tau2`, … and `shift`. You can fix them, bound them, or leave them to the automatic start, as in a fit.

The **Background** choice says where `bkg` comes from. A lifetime decay normally has none, or only the dark counts of the detector, which are measured rather than fitted.

| Background | `bkg` |
|---|---|
| **None** | fixed at 0 |
| **Before the rise** (default) | fixed at the mean of the signal before the rise of the response, over the whole curve |
| **Fitted** | fitted, or set by its row of the table |

With **Before the rise**, the rise is found by reading the response back from its peak: the median of the points before the peak is its floor, and the rise is the point after the last one at or below that floor plus 1% of the height; it is then moved by the **Response shift**. A noisy floor therefore does not fool it. Type an X value in **Rise at** (in the **Advanced** block at the bottom of the settings) to set it by hand; leave it empty for the automatic one. The zone read is shaded in blue on the preview, and the results give the **Points read for the background**. If no point of the signal lies before the rise, the background is 0 and a warning says so. The **bkg** row of the table can be edited only with **Fitted**; leaving **Fitted** keeps what you typed there. With **None**, the **Background** column is not offered.

The measured response can carry its own constant floor (dark counts, stray light), which the fit would read as a slow decay.

- Tick **Subtract the response floor** to remove it: the floor is the mean of the response points before its own rise (found as above, with no shift), subtracted before the response is normalized. A negative floor is subtracted too. What then falls below 0 is kept, so that the noise of the floor cancels out, except in the Richardson-Lucy deconvolution, which sets it to 0.
- The rise of the response can be typed in **Response rise at**, in the response's own X, in the **Advanced** block (it appears when the box is ticked); leave it empty for the automatic one.
- The results give the **Response floor subtracted** and the **Response points read for the floor**. If no point of the response lies before its rise (or the response is flat), nothing is subtracted and a warning says so.
- The box is ticked by default for a new calculation (a calculation saved earlier keeps its own choice), and the **Background** choice is independent of it: the signal's own background is still read as described above.

By default the output is the fit. In the **Result columns** list of the Output block, **Exponentials** also writes one column per exponential, `Aᵢ e^(−t/τᵢ)` convolved with the shifted response and named `Exponential N of <column>`, and **Background** writes the constant `bkg`. The background plus the exponentials add up to the fit. Both are unticked by default, and the preview draws them when they are ticked.

Beyond the usual statistics, the window gives **τ (amplitude-weighted)** and **τ (intensity-weighted)**. If the response is cut off above 1% of its peak at the chosen shift, a warning tells you the lifetimes may be biased.

### Direct deconvolution

**Direct Deconvolution** recovers the signal before the instrument response, without a model. Choose the **Instrument response** column (from the list of the workbook, or by typing its path such as `[Book2]Sheet1!B` for a column of another workbook or folder, or **Pick in Workbook** to click it, see [Picking a column in a workbook](#picking-a-column-in-a-workbook)), then an algorithm.

| Algorithm | Setting |
|---|---|
| **Richardson-Lucy** | **Iterations**, 1 to 5000 (50 by default). It keeps the signal positive. |
| **Wiener** | **Noise ratio**. Leave it empty (`auto`) to estimate it from the spectrum of the signal. The value used is reported as **Noise ratio**. |

Set the **Response shift** if the response and the signal are offset. Tick **Subtract the response floor** to remove the constant floor of the response first, as in [Reconvolution](#reconvolution); the results then give the **Response floor subtracted** and the **Response points read for the floor**, and **Response rise at** sits in the **Advanced** block. The output is one column, `<name> (deconvolved)`. The method refuses a signal whose mean is not positive or whose X steps are too uneven.

### Linear combination fit

**Linear Combination Fit** fits a measured curve as a weighted sum of reference curves you measured separately, `w1·S1 + w2·S2 + …`, and finds the weights. It is used, for example, to say how much of each pure component a mixture spectrum holds.

1. Choose **Analysis ▸ Peaks and Deconvolution ▸ Linear Combination Fit…**.
2. Fill the **Reference 1** row with the column of the first reference: choose it in the list of the workbook, type its path (`[Book2]Sheet1!B`), or use **Pick in Workbook** (see [Picking a column in a workbook](#picking-a-column-in-a-workbook)). Press **+ Add Reference** for another row, which takes the focus; the <img class="icon" src="../images/icons/trash.danger.svg" alt=""> button removes a row. A fit takes 1 to 8 references (one reference fits a single scale factor); **+ Add Reference** is greyed out beyond 8. A row left empty is ignored when you press **Create**.
3. Check **Non-negative weights** to keep every weight at 0 or above.
4. Optionally set a **Range** to fit only an X range, and **Weight by the error column** when the series has one.
5. Press **Create**.

Every reference may have its own X values: it is interpolated on the X of the curve, and the points of the curve outside the range of a reference are left out and counted in **Points outside the reference**. The references are read live: editing one makes the calculation out of date. There is no background term: correct the baseline first. Two identical or proportional references cannot be told apart and are refused, nothing being written.

The results list each weight with the column it belongs to, such as `w2 — Book1 › D`, with its uncertainty (a weight held at 0 by **Non-negative weights** has none), then **R²** and the usual statistics. The output is the fitted curve, `<name> (fit)`. The **Result columns** list also offers **Weighted references** (one column `Reference N of <column>` per reference, multiplied by its weight) and **Residuals**, both unticked by default.

## Analysing rows

Analyses work on columns. To analyse a row, for example a spectrum recorded across several columns, StokesForge transposes it first.

1. Give the columns of the sheet an **x'** value. This is the value that goes on the X axis for a row, such as a time or a wavelength. If you cannot see it, right-click the sheet and tick **Show x' Row**. If no column has an x', StokesForge numbers them 1, 2, 3… in the order of the sheet and says so in a **No x' Values** window (see below).
2. Select the whole rows and right-click.
3. Choose **Analysis** and a category.

StokesForge adds a linked sheet named like the source with a `ᵀ` suffix. A formula can call it with a plain capital `T`: `Sheet1T!B` reads `Sheet1ᵀ!B` (see [Projects and workbooks](projects-and-workbooks.md)). It holds the x' values and one column per row. When the sheet has an X column, the column of a row is named after its X value, for example **450 nm**, and holds it as its own x'; without a usable X value on the row (no X column, text, an empty cell, a date) it is called **Row N**. The analysis then runs on those columns like on any other. If you cancel the analysis window, nothing is added.

### What the sheet follows

A list in the banner, **Follows:**, says what each column reads in the source. You can change it at any time, and Undo takes the change back.

- **X value** (the default when the sheet has an X column): the column reads the row where its X value is now. Inserting, deleting or trimming rows above changes nothing. The value must be found exactly, once, in the X column of every Y column, and on the same row in all of them. When it is not (removed, changed by a recalibration, now on two rows), the sheet keeps all its numbers, reads **Out of date** and says in red which value is missing in which column.
- **Row number**: the column reads the same row number, whatever its X value. Deleting rows above changes what is read; the column is then renamed after its new X value, unless you renamed it or changed its x'.

StokesForge does not transpose by X value when the value is ambiguous: two X columns of the sheet hold different values on the row, or the value is on several rows of its X column. A **Rows Not Transposed** window says why, with **Follow row numbers instead** and **Cancel**. Switching a sheet to **X value** is refused for the same reasons. A row without a usable X value follows its row number. When no column of the sheet has an X value to follow, **X value** is greyed with its reason and the list shows **Row number**.

A sheet is a table: its rows have no identity of their own, only a number. With **Recalculate automatically** checked, a deletion at or above a row followed by its number opens a window, **Transposed sheet affected**, which names the sheets and rows touched: **Undo** takes the deletion back, **Close** keeps it. It does not appear for a column that follows an X value, for a sheet whose values you edited, for a script, or for a deletion in another sheet that a formula of the source reads.

A curve plotted from a row still reads that row number.

A file that holds a column following an X value cannot be opened by an older version of StokesForge, which would read the wrong row: it says that the file is too new. Choose **Row number** on the sheets concerned and save to open it there.

Sheets transposed before this choice existed keep following their row numbers.

Only numeric columns can be transposed. A message names the column, by its letter, when it contains text, or when it has no x' value while other columns have one.

When no column has an x', the analysis still runs: the x' column of the linked sheet, named **Column number**, holds 1, 2, 3… for the Y columns in the order of the sheet, and a **No x' Values** window tells you so. Press **Close** to carry on, or **Cancel Analysis** to stop and remove the linked sheet. Your sheet is not changed. If you give every column an x' later, the linked sheet is **Out of date** (or follows by itself) and takes them. If you remove every x' from a sheet that had them, the linked sheet keeps its numbers and reads **Out of date**, even when it follows its source; **Recalculate** then switches it to 1, 2, 3… and shows the same window. Plot and Send to stay greyed out on those rows, with the hint **Set x' values to plot a row**.

<img src="../images/analysis-transposed-sheet.png" alt="The transposed sheet Kinetics: the banner Transposed from Kinetics with the box Recalculate automatically checked, the x' column and one column per row analysed." width="700">

The transposed sheet shows a banner **Transposed from** followed by the source name, and a box **Recalculate automatically**, checked by default. While it is checked, the sheet follows its source: when you change the source, the rows and the analyses that read them update by themselves. Uncheck it to keep a snapshot. A snapshot shows **Out of date** when the source changed, and **Values edited** when you typed in the linked columns. Press **Recalculate** to refresh the sheet from its source. After you edited values, the button is **Relink**: it also erases your edits, and asks for confirmation first. Undo brings them back.

A value you type in a linked column is never overwritten by itself. The whole sheet then stops following until you press **Relink** or undo your typing; the box stays checked. A source column without x' value or with text also stops it, and so does one whose formula reads the transposed sheet (it stays refused, with no values): the banner says **Out of date** and names the column in full on a second line, and the sheet follows again once it is fixed. A sheet saved in that state stays as it is when you open it, until the source really changes. An analysis whose own **Recalculate automatically** box is unchecked is refused too when it reads a followed sheet.

While the box is checked, the source sheet cannot calculate from the transposed sheet, whether by a formula (directly or through another sheet) or by an analysis whose result lands in the source. A formula typed anyway stays empty and is framed in red with the sentence to read. If the source already calculates from the sheet, the box is greyed and its hover names the column: remove that formula to check it. In that state **Recalculate**, **Relink** and analysing a row of the sheet are refused too, with the same sentence ("Column C of Sheet1 calculates from Sheet1ᵀ. Remove that formula to follow"): the sheet keeps its last numbers and stays **Out of date**, instead of being refreshed from empty cells. Uncheck the box, or remove the formula, to refresh it. An unchecked sheet may be refreshed even when the source reads it. Another sheet may read the transposed sheet freely.

## Analysing curves of a graph

You can analyse the curves of a graph without going back to the sheet.

- Right-click a curve or a group in the Object Manager of the graph, and choose **Analysis**. Or select it and use the **Analysis** menu of the menu bar.
- The window keeps the X and Y columns of each curve. It does not re-pair the columns by their position in the sheet. A group opens a batch.
- The window also keeps the log scales and inverted axes of the graph in its preview.
- **Add to graph** is on at the start. The new columns join the layer and the group of their source curve.
- All the curves must be of one kind: all drawn from columns, or all drawn from rows. Otherwise the entry is grayed out with the message **Analysis needs curves of one kind: all drawn from columns, or all from rows**.
- Data in a hidden workbook can still be analysed.

### Handles on the graph

When you select a curve that comes from an analysis, or choose its row in the Results pane, handles appear on the graph: the anchor points of a baseline, the bounds of zones and ranges, and the positions of peaks. Drag a handle to change the analysis. The new result is drawn while you drag. When you release, one history step is added. The handles never appear in an export.

### Out-of-date curves

When the data behind a curve change and the analysis is not recalculated, the curve turns gray and a warning triangle appears above its last point. The checkbox **Warn about out-of-date data** in the graph properties turns this off. Exporting or copying a figure that shows such a curve asks first: **Export Anyway**, **Export Without Warning**, **Recalculate and Export** or **Cancel**.

## Editing, recalculating and undoing

An analysis is not a one-shot action. Its settings are kept, and you can come back to them.

### Right-click on a result column

Right-click the header of a column written by an analysis.

| Entry | Effect |
|---|---|
| **Edit Calculation…** | Reopens the window with the saved settings. The window title is **Edit calculation:** followed by the method. Press **Update** to rewrite the columns. The method itself cannot be changed. |
| **Recalculate** | Refreshes the columns from the current data. Grayed out when the analysis is up to date. |
| **Detach from Calculation** | Keeps the columns as ordinary columns and removes the analysis. You can then edit their cells. |
| **Delete Calculation…** | Asks what to do with the columns: **Delete** keeps them as ordinary columns, **Delete with Columns** removes them too. |

Deleting a column that an analysis uses opens a confirmation, **Column in use**, which lists the affected analyses.

### Out-of-date results

When a source column changes and **Recalculate automatically** is off, the result columns are marked out of date: the header is tinted, with a warning icon (<img class="icon" src="../images/icons/warning.neutral.svg" alt="">), and the column is grayed out. Its tooltip gives the reason: the source data changed, a source column was deleted, or the last recalculation failed. Use **Recalculate** on the column, or **Analysis ▸ Recalculate Out of Date** for all of them at once.

Inserting or deleting rows in the source sheet also marks a result out of date when **Recalculate automatically** is off. Undo restores the rows but leaves the mark until you use **Recalculate**.

### Undo

Creating, editing and deleting an analysis are steps of the history. <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes them. The entries read, for example, **Add Fit Calculation**, **Edit Fit Calculation** and **Delete Fit Calculation**. A recalculation is not a step of its own: it follows the data.

## The results of a column

To see every result attached to one column, show the **Results** row of the sheet header (see [Header rows](projects-and-workbooks.md#header-rows)). Its cell holds the name of the latest calculation of the column, followed by **+N** when N other calculations concern it. Click the cell: the **Results of** window opens, with one titled block per calculation, the newest on top. Each block shows the method, the inputs used (series, reference column, ranges) and the table of values (name, value, its **±** in its own column, one column per series). **Copy All** at the bottom copies every block, headers included, as text and as an HTML table that Excel and Word paste as tables; the numbers are exact and written with a dot. A calculation from an older file that holds no values says so and offers **Recalculate**.

Only one such window is open at a time: clicking the Results cell of another column shows that column in the same window.

## The Results pane

When a workbook holds an analysis that produces values (fit, integral, peaks, reconvolution, deconvolution), or when original data were replaced, a **Results** pane appears under the sheet. Corrections, baselines and smoothing are not listed, except for the **Restore Original Data** entry of a correction that replaced original data. It is collapsed by default, as a banner with the count, for example **Results (3)**. Use the arrow (<img class="icon" src="../images/icons/caret-right.neutral.svg" alt=""> **Show the results**, <img class="icon" src="../images/icons/caret-down.neutral.svg" alt=""> **Hide the results**) to show or hide it.

When open, the pane has a list of analyses on the left and the detail on the right. The detail is laid out like the results zone of the analysis window: one row per value, one column per series, each followed by its **±** column when it has an uncertainty; the R² of a fit comes first. It shows the main values only: R² and parameters of a fit, areas and their bounds, center and height of each peak, the decay times and amplitudes of a lifetime. **Details** shows every value. The values use the same copy gestures as the results zone, and **Copy All** copies the table as shown. The buttons **This sheet** and **Workbook** choose whether the list shows the current sheet or the whole workbook.

Each row of the list names the method and the place where it ran. An out-of-date analysis is marked `(out of date)`. For the selected analysis, the pane has **Edit Calculation…**, **Recalculate** and **Delete Calculation…**, which do the same as the column menu. For a correction that replaced original data, it shows the settings, the reference used (**Reference: …**) and the button **Restore Original Data**.

If nothing is listed yet, the pane says **No results here. Run a calculation from the Analysis menu**. A calculation from an older file that holds no values says **This calculation holds no values yet. Use Recalculate to fill them.**; **Recalculate** is then available even when the calculation is up to date.

## Scripting

Every analysis of this page is also available from the script console. See [The pyst API](../scripting/api.md).
