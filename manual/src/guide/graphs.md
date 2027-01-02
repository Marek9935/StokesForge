# Graphs

This page covers how to create a graph, add data to it, and change how it looks. You also learn to write titles with subscripts, superscripts and Greek letters, to place text on the figure, and to zoom and pan.

To save a graph as an image or paste it into another application, see [Exporting and copying](export.md).

## Vocabulary

- A **graph** is a window that shows your data as a figure.
- A **layer** is one plot area with its axes. A graph has one layer to start with. You can add layers on top of it (see [Overlay layers](#overlay-layers)).
- A **series** is one curve: a Y column drawn against an X column.
- A **series group** is a set of series added together. You can style a group as a whole.

## Create a graph

There are two ways to start.

### Plot columns from a workbook

1. In a workbook, select the columns you want to plot. Click a column letter, or use <kbd>Ctrl</kbd>+click to add more columns.
2. Right-click a selected column letter and choose **Plot**, then a plot type. You can also use the **Plot** entry of the **Workbook** menu.
3. The new graph opens in its own window. It is named after the workbook: "Book1 plot", then "Book1 plot 2" for the next one. Numbering continues after the highest existing number: if you delete "Book1 plot 2" but keep "Book1 plot 3", the next graph is "Book1 plot 4".

When a workbook is in front, the **Tools** toolbar also has three buttons for the same job: **Line**, **Scatter** and **Bar**. Their tooltip reads "Plots the selected columns in a new graph".

The plot types of the **Plot** menu are:

| Type | What it draws |
|---|---|
| **Line** | Points joined by a line |
| **Scatter** | Symbols only, no line |
| **Line + Symbol** | A line with a symbol on each point |
| **Bar** | One bar per point |

Two more types, **Histogram** and **Line + Error Bars**, are available in the series settings (see [Change a series](#change-a-series)).

#### How columns become series

StokesForge follows the column roles of the sheet:

- Each column with the **Y** role becomes a series.
- Its X values come from the nearest **X** column to its left. That X column does not need to be selected.
- A Y column with no X column to its left is plotted against the row number.
- Columns with any other role never make a series on their own.
- If your selection holds no Y column, no graph is created. The status bar says "No Y column selected. Select a Y column to plot".

Columns with the roles **Y2**, **Y3** and **Y4** are paired with the nearest **X2**, **X3** or **X4** to their left. Each pair goes to its own overlay layer, with its own axes (see [Overlay layers](#overlay-layers)).

If you select several Y columns at once, the new series form one series group.

Error columns follow the same idea, on the right. The first column with the **Y Error** role to the right of a Y column (and the first with the **X Error** role) becomes the error of that series, up to the next Y column. It does not need to be selected. A Y Error column to the left of its Y, or after another Y column, pairs with nothing. Error bars are drawn as soon as a series has an error column, whatever its plot type. To change or remove the pairing, use the **Y error** and **X error** fields of **Series Properties**.

### Start from an empty graph

Choose **File ▸ New ▸ Add Graph**, or click **Add Graph** in the **File** toolbar. You get an empty graph with one plot area. Then add data as described next.

## Add data to a graph

You can add series to a graph that is already open in three ways.

### Drag columns onto the graph

1. In a workbook, select whole columns.
2. Point at the left or right edge of the selection, below the row of letters. The cursor becomes a hand.
3. Drag the edge and drop it on the graph. The border of the graph window turns light blue to show that the graph accepts the drop.

Press <kbd>Esc</kbd> during the drag to cancel. The new series take the plot type of the last series in the layer. In an empty layer they are lines. They go into the active layer (see [The active layer](#the-active-layer)).

Dragging works inside one window. To reach a graph in a detached window, use the next method.

### Send columns to a graph

1. Select whole columns in a workbook.
2. Right-click, then choose **Send to** followed by the graph name. You can also use the **Workbook** menu.

With three or more open graphs, the entries are grouped under **Send to Graph**. If no graph is open, the entry is absent. This method works for graphs in the main window and for detached graphs.

Undo (<kbd>Ctrl</kbd>+<kbd>Z</kbd>) removes the added series in one step.

### Plot rows

A sheet can hold an **x'** row, a number above the long name of each column. Choose **Workbook ▸ Show x' Row** to see it. When at least one column has an x' value, you can plot whole rows:

1. Select whole rows by clicking the row numbers.
2. Right-click and choose **Plot**, or **Send to** a graph.

One row makes one series, named "Row 1", "Row 2" and so on. If you send rows to a graph that already has an X axis, the dialog **Plot Rows** asks where to draw them:

- **Create Axis** adds a layer with its own X axis, scaled by the x' values.
- **Use Present Axis** draws the rows against the X axis of the active layer.

## Remove series

1. Click the curve in the figure, or its row in the Object Manager.
2. Press <kbd>Del</kbd>, or right-click and choose **Delete**.

To remove a whole group, select the group in the Object Manager and press <kbd>Del</kbd>. This deletes the group and all its series. To keep the series and only dissolve the group, choose **Ungroup** instead.

To hide a series without deleting it, clear its visibility box in the Object Manager, or right-click it and choose **Hide**. A hidden series is left out of the legend and of the automatic axis limits.

To keep a series on the graph but take it out of the legend, right-click it (on the figure or in the Object Manager) and untick **Show in Legend**. With several series selected, all of them change at once; on a series group, all its members do. Right-click the curve again to tick it back. The same tick is on a layer in the Object Manager (right-click its row): it adds or removes all the curves of that layer at once.

Deleting a series never deletes the columns of the workbook.

**Hide** hides a curve, a title, a legend, an axis, a text or a shape without deleting it. <kbd>Del</kbd> removes a curve, a text or a shape, and hides a selected title, axis title, legend or color bar, keeping its text. Several titles, legends and color bars selected together (<kbd>Ctrl</kbd>+click, of any layers) are hidden at once, dragging one of them moves them all together, the **Text format** toolbar applies to all of them, and **Reset Position** puts back all those you moved, in one step of **Undo**.

## Open the graph settings

The settings of a graph are in the **Graph Properties** window. A tree at its left, always visible, chooses the page shown at its right. The series have their own window, **Series Properties**.

The first page, **Essentials**, gathers the settings changed most: the graph title, figure size, font and text scale; the title, scale type and range of each axis; and the legend. It opens with **Graph Properties…**, its toolbar button or a right-click on the graph background. The **More…** button of a block opens its detailed page.

You can open them in several ways:

- Double-click an axis, a curve or a shape on the figure. For an axis, double-click its numbers (the tick labels), just outside the plot area, or its line (the edge of the plot area). A double-click on the plot area itself resets the zoom.
- Right-click a part of the figure and choose **Properties…**. The window opens on the page for that part.
- Use the **Graph** menu, then **Properties**. It lists **Graph Properties…**, **Plot Area…**, **Axes…**, **Series…**, **Legend…** and **Theme…**.
- Double-click a row in the Object Manager.

<img src="../images/graphs-graph-menu.png" alt="The Graph menu: Show Data, Add Text, New Axis Layer, the mirror axes, Reset Zoom, Export and Properties." width="139">

While the window is open, your changes show on the graph at once. Click **OK** to keep them as a single undo step. Click **Cancel**, or press <kbd>Esc</kbd>, to go back to how the graph was. The rest of the application is locked while the window is open. If the graph is in its own window, the properties open inside that window; click on the main window to bring them back there.

### The tree and its pages

| Row of the tree | What you set on its page |
|---|---|
| **Graph** | **Title**, **Title color**, **Title size**, **Background**, **Text color**, **Axes color**, **Font**, **Text scale (%)**, **Warn about out-of-date data** |
| **Page** | **Figure size**, **Layer placement**, and the closed **Advanced** block (plot area sizes and **When axes are added**) |
| **Layer 1**, **Layer 2**… | The plot area of the layer: **Layer title**, **Layer title size**, vertical and horizontal **Gridlines**; in **Free** placement, its position, size and **Layer Background** |
| **Bottom Axis**, **Left Axis**, **Right Axis**, **Top Axis** | One axis of the layer, with the sub-pages **Axis**, **Scale**, **Ticks** and **Labels** |
| **Reference lines** | The reference lines of the Bottom, Left and Right axes of the layer |
| **Legend** | **Show legend**, **Position**, **List curves of** (with several plots), **Text from**, the **Text**, **Frame** and **Layout** settings of the legend |
| **Color bar** | The color bar of the layer |
| **Theme** | The theme the graph follows, the themes as tiles (a click shows the theme on the graph), **Save Graph as Theme…** and **Manage themes…** |

Click a row, then use <kbd>↑</kbd> and <kbd>↓</kbd> to walk the tree; <kbd>Tab</kbd> goes to the page. The **Graph** menu, the toolbar and a right-click on the background open the **Essentials** row; a right-click on a part of the figure opens its row.

A scale such as **Log10** or **Probit** cannot place every value: zero and negative values on a logarithm, values outside 0 to 1 on **Probability**, **Probit** and **Logit**, 0 on **Reciprocal**. Those points are not drawn. Under the **Type** row, a grey note such as « 2 of 3 points are outside this scale: hidden » tells you how many, and follows the type you pick; a gesture that hides more points (a new scale, a curve added, a value typed in the worksheet) also says so in orange on the status line. With one point or none left in the domain, **Auto** frames the usual range of the scale (1 % to 99 % for the fractions, the decade around the point for a logarithm).

A new graph has no background color: the figure is transparent when exported, and white on screen. Choose a dark background and the automatic text turns white.

**Text color** and **Axes color** set a color for the whole graph, but only for the parts still on automatic color: the graph title, the axis titles and the free texts for **Text color**, the axis line, ticks, numbers and gridlines for **Axes color**. A part whose color you set yourself on another page keeps it, and changing the global color later recolors again every part left on automatic. **Text color** reaches every text of the graph: the graph title, the layer titles, the axis titles, the free texts, the legend text and the labels of the color bar; it does not change a frame, an outline or a curve.

Under each row, a grey note such as « 1 part has its own color » tells you when some parts keep a color of their own. The **Reset Parts to Graph Settings** button, under **Font** and **Text scale (%)**, is described below. It is one step of **Undo** once you press **OK**. In the color choice of a title, an axis, the legend or a free text, **Auto (graph color)** means that this part follows the graph. Applying **Work**, **Light**, **Dark**, **Article**, **Slides** or **Slides Dark** puts every part back to automatic or to the theme's ink, since they set **Colours**.

**Font** and **Text scale (%)** do the same for fonts and sizes. **Font** sets the font of every text that is on **Auto** (the same field as on the **Text format** toolbar: type part of a name to find a font, or open the list with its arrow; **Graph font** is the default one), tick numbers and the numbers of a color bar included. **Text scale (%)** multiplies the size of those texts, from 25 to 400; **Auto** is 100 %, the usual size. The titles, the tick numbers, the legend, the color bar and the free texts you add follow them, and the room around the axes grows with the text while the plot area keeps its size. A text whose font or size you set yourself keeps it: the scale does not change a size you typed. The size shown as **Auto (N)** on the **Text format** toolbar is the size actually drawn.

**Reset Parts to Graph Settings** puts every part back on the graph's settings in one go: it clears the colors you set on the titles, the axes, the legend and the free texts, and puts every font and size you set yourself (graph title, layer titles, axis titles, tick label sizes, legend, free texts) back to **Auto**. It never touches **Font**, **Text scale (%)**, **Text color** and **Axes color** themselves, the colors of your curves, the **Title color** of the graph, the backgrounds or the legend frame. It is greyed when no part has a color, a font or a size of its own, and **Undo** brings everything back in one step.

### Graph size

What you set is the size of the **plot area**, the rectangle bounded by the axes.

- The **Page** row starts with the **Figure size**, then the **Layer placement**. The plot area width of each column of layers and the plot area height of each row are in the closed **Advanced** block below, in the unit chosen in **File ▸ Preferences… ▸ General ▸ Length unit** (centimeters by default; millimeters, points or inches). A graph with one layer has **Plot area width** and **Plot area height**; with several, **Plot area width, column 1**, **Plot area width, column 2**, **Plot area height, row 1** and so on.
- **Figure size** is the whole figure: the plot areas plus the room taken around them by the margins, the axes with their numbers and titles, and the title of the graph. It has two fields, the width and the height, which you can type in: every plot area grows or shrinks in proportion, and the margins, the axes and the title keep their size, so the figure ends up exactly the size you typed and the plot area fields in **Advanced** follow at once. A size the axes cannot fit is brought back to the nearest one the graph can have: the field turns orange and a bubble tells you the minimum.
- The padlock beside the two fields is open at first. Click it to keep the proportions of the graph as they are now: typing a width then sets the height to match, and the other way round. Change anything else about the size (a plot area, a move in the Page Layout Mode, **Undo**) and the padlock keeps the proportions of the graph as they have become. The padlock belongs to the window and is not saved in the file; each typed size is one step of **Undo**.

<img src="../images/graphs-properties-size.png" alt="The Page page of Graph Properties for a graph with two layers side by side: the Figure size and its padlock first, Layer placement (Regular grid selected), and the opened Advanced block with Plot area width for columns 1 and 2, Plot area height, the distance from the left and top edges, and When axes are added." width="480">

A new graph takes the size of its theme: with **Work**, the default, a plot area of 18 × 12 cm. A graph made by a script, which takes no theme, is 480 × 360 points (about 17 × 12.7 cm) in all. Adding an axis, or a title, makes the figure bigger around the plot area: the plot area keeps its size, and the whole figure is shown scaled to fit its window. Removing one makes the figure smaller. A plot area can be from 36 points (about 1.3 cm) to 2000 points (about 70 cm) wide or high. Changing one size does not change the others: the graph grows or shrinks by the difference. The plot areas of one column are as wide as each other and line up, and so do those of one row, even when one layer has more axes than its neighbor. Setting the plot area of two graphs to the same numbers lets you place them one over the other at the same scale. The size is part of the file, and the change is one step of the window's single **Undo**.

Dragging the edge of a layer or of the graph with the pointer no longer resizes anything: resizing and moving with the mouse happens only in the **Page Layout Mode** (**Layout ▸ Page Layout Mode**, described below). Outside the mode a plain drag in the plot area does nothing, on the regular grid and in **Free** alike.

When the graph gets bigger or smaller, whether in the Page Layout Mode, by the **Size** fields, by adding or deleting a layer, by adding an axis or by **Undo**, its window grows or shrinks by the same amount on screen, to the right and downward (at most to the visible edge of the workspace, after which the graph is scaled down to fit; a detached window stops at the edge of the screen). A maximized window does not change size: the graph is scaled to fit it.

**Plot area, from the left edge** and **Plot area, from the top edge** (in **Advanced**) say where the first plot area sits in the image: the distance from the left edge, and from the top edge (the graph title included), in the same unit. Leave them empty (**Auto**) and the image takes what the axes and the title need. A value smaller than that is raised to it, and the field tells you why when you point at it. To move the plot areas with the mouse, use the Page Layout Mode.

#### Keeping the image still when axes come and go

Open **Advanced** at the bottom of the **Page** page and set **When axes are added** to **Fixed**. The graph then keeps room for one axis on each side from the start. Add a right axis, a top axis, a mirror axis or an overlaid layer, or remove them again, and neither the image nor the plot area moves: put two such graphs on consecutive slides and the first curves stay where they were. **Grows with the axes**, the default, is what the graph did before: each axis added makes the image bigger.

Fixed is not a hard limit. A second axis on the same side, or a title (of the graph or of a layer), needs more room than was kept: the image grows anyway, the plot area keeps its size, and the status bar and a note under **Size** say so. **Left** and **Top** replace the room kept on their side.

#### Placing layers freely

By default the layers of a graph sit on a regular grid. On the **Page** page, set **Layer placement** to **Free** and each layer gets its own plot area, anywhere in the graph. Nothing moves when you switch: every plot area stays where it was drawn.

In **Free**, the plot area fields of **Advanced** belong to one layer, the one chosen in the layer list at the top of the page (**Layer 1**, **Layer 2**…).

- **Position, left** and **Position, top** place its plot area on the page, in the same unit as the other sizes: what you type is what you read back, and a layer that you do not touch keeps its numbers when you move the others. Right after you switch to **Free**, they are the distances from the left and top edges of the graph. They can be negative, to put a layer left of or above where the graph started; the title of the graph is not counted in **Position, top**. **Plot area width** and **Plot area height** give its size.
- Without a page, the figure is the smallest rectangle that holds all the layers with their axes and titles, so it grows and shrinks by itself and nothing is cut. A figure size typed in the strip of the **Page Layout Mode** stores a page: from then on the figure is at least that page, and it stays as it is until the layers and their axes leave the page.
- Layers may overlap.

**Stacking.** Overlapping layers are drawn in the order they were created: the newest is in front, and a layer added with **New Layer Beside** starts in front. Choose **Layout ▸ Bring to Front** or **Layout ▸ Send to Back** (or right-click a layer, on its plot area or in the Object Manager) to change the order. The layer numbers do not change, only what hides what; an entry is grayed out when the layer is already in front or at the back, and the two entries do not exist on the regular grid. A click or a double-click in the area two layers share goes to the one in front, and what lies under the front layer (its axes and titles included) cannot be picked.

**Background.** On the page of a layer in **Free** placement, the **Layer Background** is **Auto** by default: nothing is painted unless the layer covers another one, and then the whole layer, axes and titles included, gets a solid background so that the layer behind does not show through. That background is white if the graph has no background color, otherwise the color of the graph. A graph with no overlap looks exactly as before, and a transparent export stays transparent. Pick a color to give a layer its own background even where nothing overlaps.

**Layout ▸ New Layer Beside** puts the new layer to the left of, to the right of, above or below the active one, with the same plot area, never on top of another layer: if the place is taken it goes further along. **Layout ▸ Delete Layer** (or **Delete** in the Object Manager) removes a layer without moving the others, and the graph shrinks around what is left. **When axes are added = Fixed** (in **Advanced**) then keeps room for one axis on each side of every layer.

Choose **Regular grid** to go back. Layers whose rows overlap on the page share a row, from left to right, then each column takes the widest plot area of its layers and each row the tallest, so no plot area shrinks. Switching, and each edit, is one step of **Undo**, and so are **Bring to Front**, **Send to Back** and **Layer Background**. 

**Moving and resizing with the mouse.** Layers are moved and resized with the mouse only in the **Page Layout Mode** (below). With the **Pointer** tool, outside the mode, a plain drag in the plot area of a layer does nothing, and the edges of a layer show no resize pointer. A text, a shape, a title or a legend still moves with a drag, **Ctrl** (or the middle button) still pans the view, and a click still selects the layer. When a layer goes left of or above the start of the graph (in the mode, or by typing its position) the window follows the graph, so the other layers stay where they are on screen (a graph in a separate window follows too, except on Linux desktops that use Wayland natively, where a program cannot place its own windows). A curve you selected shows its handles only where nothing in front of it covers it.

#### The Layout menu

The **Layout** menu, next to **Graph**, gathers everything that places layers (the right-click on the background of the graph offers the same entries under **Layout**). It exists whenever a graph is in front.

- **Page Layout Mode** turns the mode described below on or off. It has a check mark while it is on, and a toolbar button beside **Properties**.
- **Fit Page to Layout** resizes the page to the space the layers use (see the Page Layout Mode below). It is grayed out, with the reason in the tooltip, when the page already fits.
- **Fit Layout to Page** scales the layers to fill the page. It is grayed out, with the reason in the tooltip, when the layers already fill it.
- **Layer Placement** chooses **Regular Grid** or **Free**, like the field in Graph Properties. The one in use has a check mark.
- **New Layer Beside** adds a layer to the **Left** or **Right** of the active layer, **Above** it or **Below** it.
- **Align** lines the layers up on the **Bottom**, **Top**, **Vertical Center**, **Left**, **Right** or **Horizontal Center** of the active layer. **Same Width** and **Same Height** give the layers the plot area width or height of the active layer. **Distribute Horizontally** and **Distribute Vertically** spread the layers with equal gaps between them, the two outermost staying where they are. These entries exist only in **Free**; **Align**, **Same Width** and **Same Height** are grayed out with fewer than two layers, and the two **Distribute** entries with fewer than three.
- **Bring to Front** and **Send to Back** change what hides what (Free only).
- **Delete Layer** removes the active layer. It is grayed out for the last layer of a graph.

By default these entries act on every layer, the active layer being the reference. To act on some layers only, hold **Shift** and click the plot area of each layer you want, or its number badge at the top left of the layer. The layers selected get an outline; the active layer stays the reference, and a second **Shift** click on a selected layer takes it out. A click on a layer without **Shift** ends the selection. Each entry is one step of **Undo**, and the selection stays after it so you can chain several.

#### The Page Layout Mode

**Layout ▸ Page Layout Mode** (or the page layout button of the toolbar) shows the graph as a page: a ruler along the top and the left edge in your length unit, a grid, and handles on the graphs. Turning the mode on or off changes nothing in the graph and is not a step of **Undo**; it works the same on a **Regular Grid** and on a **Free** graph. While the mode is on, a graph window in the main window fills the workspace, so that the whole figure and its handles are in view; when you leave the mode the window comes back to the position and size it had (a window that was already maximized stays maximized). A graph in its own detached window is maximized the same way and comes back to its size when you leave the mode. Pressing the **Maximize the window** button of that window while it is maximized by the mode restores it and leaves the mode. Click a graph to select it: its handles are solid, the graph under the pointer shows them faintly.

<img src="../images/graphs-page-layout-mode.png" alt="A graph with two layers side by side in the Page Layout Mode: rulers along the top and left edges, the selected graph with its handles, and under the figure the settings strip: Figure size with its padlock and Fit Page to Layout and Fit Layout to Page, Graph 1 with X, Y, W and H, Align, Same Size, Distribute, Snap with Coarse and Fine, Grid mode with Regular and Free, and When axes are added with Grows with the axes and Fixed." width="640">

Under the figure, a strip of settings follows what is selected.

- **Figure size (cm)** is the width and the height of the whole figure, with the padlock of Graph Properties: closed, the two keep their ratio when you type them. The lock is the same one as on the **Page** page. Beside it, **Fit Page to Layout** resizes the page to the space the layers use, and **Fit Layout to Page** scales the layers to fill the page (see below); each is grayed out, with the reason in the tooltip, when there is nothing to do.
- **Graph 1** and its **X**, **Y**, **W**, **H** give the position and the size of the selected graph, plot area and axes included, from the top left corner of the figure. On a regular grid **X** and **Y** are grayed out, because the grid places the graphs, and **W** and **H** trade size with the neighbor on the right (the last column with the one on its left, the same for rows): the figure keeps its size. Below, the size of the plot area.
- **Align**, **Same Size** and **Distribute** are the entries of the **Layout** menu. They are grayed out on a regular grid, with the reason in the tooltip.
- **Snap** turns the grid on or off (key **G**). Beside it, **Coarse | Fine** is one button that shows both steps, the one in use highlighted: click it anywhere to switch to the other step, and the whole button is outlined in green when the pointer is over it. It is grayed out while Snap is off. Hold **Shift** while dragging to go without, in every gesture of the mode. These are only how you work: they are not saved and not a step of **Undo**.
- **Grid mode:** with **Regular | Free** is the placement of the layers, the same as **Layout ▸ Layer Placement** and the field in Graph Properties. It is one button that shows both, the one in use highlighted: click it anywhere to switch to the other, one step of **Undo**.
- **When axes are added** with **Grows with the axes | Fixed** is the choice of the same name in the **Advanced** block of Graph Properties, shown the same way: one button, a click anywhere switches.

On a regular grid, the line between two graphs has a handle: drag it, and the graph on one side takes the size the other one gives up, for every graph on that line; the figure keeps its size. A corner shared by several graphs moves all the lines it lies on at once. One drag is one step of **Undo**.

To resize one row or column alone, drag the **outer edge** of the first or last row or column, over a graph.

- Pull it inward and only that row (column) gets smaller: the figure keeps its size, and the space you free stays empty on that side of the page. In the mode the page is outlined with a dashed line when it has such empty space, and the export keeps it. Pull the edge outward and it takes the empty space back first; if you keep pulling, the page grows with the row (column), so no edge ever stops at the page edge. Near the edge of the drawing area the picture zooms out so that the whole page stays visible, and the edge stays under your pointer; if you move the pointer back while it is outside the drawing area, nothing shrinks until it is back inside.
- The page stops growing at the largest size the program accepts. The page also changes size through the page tools (the **Figure size** field and **Fit Page to Layout**), and adding a row or column (dropping a graph or columns into a band or between two lines) or emptying one (moving its last graph away, **Delete Layer**) changes the page by that row or column.
- To change one row (column) in the middle alone, hold **Alt** when you press a line between two rows (columns) and drag: only the row above (the column to the left) changes, the others keep their size, and the empty space at the bottom (right) takes the difference; once it is used up, the page grows too. Without Alt the line moves the boundary between its two neighbours. Alt and Shift together give one row alone without the snap.
- Each drag is one step of **Undo**.

**Fit Page to Layout** resizes the page to the space the layers use, margins included, and moves no graph. On a regular grid it removes the empty space left by an outer edge; in **Free** the page becomes the smallest rectangle that holds all the layers with their axes and titles, so it shrinks around smaller graphs and grows to hold a graph that went beyond it. It is one step of **Undo**, and it is also in the **Layout** menu.

**Fit Layout to Page** does the opposite: the page keeps its size and the graphs grow to fill it. On a regular grid the empty space goes to zero and the rows and columns scale, each direction by its own factor; in **Free** the layers are scaled from the smallest rectangle that holds them to the page. The padlock of **Figure size** does not change this: each direction always has its own factor, open or closed. It is one step of **Undo**, and it is also in the **Layout** menu, right after **Fit Page to Layout**.

To move a graph on a regular grid, drag it from inside, away from the lines and corners. While you drag, nothing moves yet: the cell under the pointer is outlined, and the four edges of the figure show strips, one beside each row or column of graphs, cut at 45 degrees in the corners like a picture frame, so you see before you aim where the new place will be; the strip under the pointer is filled.

- Release on a cell with a graph and the two graphs swap places; release on an empty cell and the graph goes there. Release in the left or right strip and the graph goes into a new column, in the top or bottom strip into a new row, at the row or column of the strip you released on, even if that is the graph's own row: a graph dragged to the left of its own row opens a new column there and leaves the cells below it empty. In a corner, the diagonal decides.
- Release on the line between two graphs (the same place as the handle that resizes them, vertical or horizontal) and the graph goes into a new column or row right there, between them, shown as a thick bar like the strips: with two graphs on top and one at the bottom, drop the bottom one on the line between the top two and it ends up between them, the emptied row disappearing.
- A new row or column first fills the empty space you left on that side of the page (below the graphs for a row, at their right for a column; above or at the left if that is not enough), and the page grows only by what that space could not hold. The new column is as wide as the graph's own column was (the new row as tall as its own row), so the graph keeps its size. A row or column the graph leaves empty disappears with its size, as when you delete a graph.
- Release on the graph's own cell, or outside the figure, and nothing happens; a click without moving only selects.
- The arrow keys do the same one cell at a time: the selected graph moves one cell in that direction, swapping with the graph there, and stays where it is at the edge of the grid. Each move is one step of **Undo**.

The graph keeps its number, so the numbers do not follow the new places. A script that addresses a graph with `panel=(row, column)` reaches whichever graph is now in that cell. Swapping graphs whose axes take different room may change the size of the figure.

In **Free**, drag a graph to move it, drag the handles around it to resize it, or nudge the selected graphs with the arrow keys (**Shift** for ten steps); the magnets and the grid help to line them up.

- Where two graphs touch, the middle of the line moves both of them, and the strip on each side moves the graph on that side only.
- Move a graph past the edge of the page, or pull one of its handles past it, and the page grows to hold it (a corner grows it both ways, and the arrow keys do the same); move the graph back and the page comes back to its size at the start of the drag, no smaller. Near the edge of the drawing area the picture zooms out so that the whole page stays visible, and the graph stays under your pointer; if you move the pointer back while the graph is at that edge, nothing shrinks until it is back inside. The page stops growing at the largest size the program accepts.
- The page also changes size through the **Figure size** field and **Fit Page to Layout**.
- Each gesture is one step of **Undo**, named after the gesture (**Move Layer** or **Resize Layer**), even when the page grows.

Press <kbd>Esc</kbd> in the graph window to leave the mode. It leaves the mode only from the graph window: with Graph Properties or another window open, <kbd>Esc</kbd> closes that window and the graph stays in the mode, and in a field of the strip the first <kbd>Esc</kbd> gives the field back and the second leaves the mode. **Restore**, closing the graph and **Layout ▸ Page Layout Mode** also leave it.

A graph saved by an older version has no sizes of its own. It keeps its familiar look, and its first change, of any kind, fixes the plot areas it had: from then on an axis or a title you add grows the graph instead of squeezing the plot area.

## Change a series

Double-click a curve, or choose **Graph ▸ Properties ▸ Series…**.

<img src="../images/graphs-properties-series.png" alt="The Series Properties window of Graph1: the list of series on the left, the curve page of the selected series on the right: name, plot type, Y axis, error columns, group, line and symbol settings." width="640">

What you select in the list chooses the page on the right: a curve opens its **curve page**, a group header opens its **group page** (see [Series groups](#series-groups)). The graph selects it too, as a click in the Object Manager does. The curve page has:

- **Name**. If you leave it empty, the series uses the name of its column.
- **Plot type**: **Scatter**, **Line**, **Line + Symbol**, **Bar**, **Histogram** or **Line + Error Bars**.
- **Show series** and **Show in legend**.
- **Y axis**: **Left** or **Right**. **Right** moves the series to a right Y axis layer of the same plot area (see [Overlay layers](#overlay-layers)), which is created if there is none; its axis starts with the look of the left axis. **Left** brings the series back. Before you click **OK**, going back leaves nothing: no right axis, the series where it was. Once the change was confirmed with **OK**, the right axis layer stays, with its title and range, and **Delete Layer** removes it. A plot area with several right axis layers lists one entry for each, with its layer number. A series of a group leaves the group when you move it; the other series stay grouped. **Right** is grayed out when the plot area already has four layers on top, and the whole field is grayed out on a layer with its own X axis.
- **Line**: **Color**, **Line style** and **Line width (pt)**. Line styles are **None**, **Solid**, **Dashed**, **Dotted** and **Dash-dot**.
- **Symbol**: **Shape**, **Size (pt)**, **Symbol every** and **Symbol color**. Shapes are **None**, **Circle**, **Square**, **Triangle**, **Diamond**, **Plus (+)** and **Cross (×)**. **Symbol every** draws a symbol on only one point out of this many, starting with the first; 1, the default, draws them all. Rows are counted, so an empty cell does not shift the later symbols, and the line still passes through every point. The row is grayed out, with the reason, while the shape is **None**. The section appears only for the plot types that draw symbols (**Scatter**, **Line + Symbol** and **Line + Error Bars**); the values you set are kept when you switch to another type and back.

The line and symbol of the curve page apply to this curve only. On a group page, the **Symbol** section appears when at least one member draws symbols, and its changes reach only the members that draw them. Its colors are grayed out, with the reason, while the color bar of the layer gives them.

Select a curve in the list and click **Move Up** or **Move Down** under it to change the drawing order. The shortcuts are <kbd>Ctrl</kbd>+<kbd>↑</kbd> and <kbd>Ctrl</kbd>+<kbd>↓</kbd>.

### Colors

Every color field is a small swatch. Click it to open the color picker. It offers a palette, **Auto** when the color can follow the theme, your saved colors, and a hexadecimal field (`#RRGGBB`, or `#RRGGBBAA` with opacity). Tick **Custom color** to see the full picker.

Use **Save Color** to keep a color in the project or for yourself. Right-click a saved color to remove it.

### Error bars and histograms

- **Histogram** counts the values of one column and draws the counts as bars. In **Series Properties**, the **Bins** field sets the number of bars, from 1 to 65536.
- **Bar** draws one bar per point. The **Width (X units)** field sets the width of the bars in the units of the X axis. It shows **Auto** with the computed width in gray until you type a value; empty the field, or type `auto`, to go back to it.
- **Y error** and **X error** (in **Series Properties**) choose the column of uncertainties of the series. **None** is the first choice and removes the error bars. The list holds the other columns of the same worksheet. By default, the field shows the column paired by its role (see [How columns become series](#how-columns-become-series)). The field applies to the selected series only, because an error column is data, not style. It is not shown for a histogram or for a series made from a row.
- Error bars are drawn for every plot type as soon as the series has an error column: **Line**, **Scatter**, **Line + Symbol**, **Bar** and **Line + Error Bars**. A whisker is drawn above and below each point for **Y error**, and left and right for **X error**.
- With a script, `pyst.plot` pairs the error columns the same way. The `x_error` and `y_error` options choose a column explicitly, and `None` goes without. See [The pyst API](../scripting/api.md).

### Series groups

Series added together form a group. In the list of **Series Properties**, a group is a header with its curves below it, and the header is what you click to set the group.

The **group page** (click the header) has:

- **Group**: the **Name** of the group, **Ungroup** to turn the members back into single series, and **Delete Group** to delete the group and all its series.
- **Colors**: a **Gradient** (**Blue to Red**, **Viridis**, **Plasma** and others, or **Custom** with your own colors added by **Add Color**), spread over the curves in list order. You can save a custom gradient in the project or for yourself. The color bar is not set here: see [Color bar](#color-bar).
- **All curves**: the **Y axis** (which moves the whole group, with its name, gradient and color bar segment), and **Bins** or **Width (X units)** when every curve of the group is a histogram or a bar; a group that mixes types shows neither. What you change is copied to each member.
- The **Line** and **Symbol** of every curve of the group: what you change is copied to each member.

The **curve page** (click a curve) has the fields of that curve, then a **Group** row to choose **None**, an existing group or **New group**, and **Leave Group** to detach the curve, which keeps its style. Its line and symbol touch this curve only. Its colors stay editable and override the gradient of the group; they are grayed out only while the color bar gives them.

To change the order, select the group header or a curve and use **Move Up** and **Move Down** under the list: they move what is selected, the whole group or the one curve. You can also drag a header or a row.

## Axes

In the tree, pick **Bottom Axis**, **Left Axis**, **Right Axis** or **Top Axis** under the layer, then the sub-page **Axis**, **Scale**, **Ticks** or **Labels**. Or double-click an axis on the figure. Every layer shows the four sides, and each axis is named where it is drawn.

A side that another layer of the same plot area already uses is grayed out. Hover it to see which layer uses it and what to do. An [overlay layer](#overlay-layers) draws its X axis at the top and its Y axis on the right, so its settings are on **Top** and **Right**; **Bottom** and **Left** belong to the layer it covers.

<img src="../images/graphs-properties-axes.png" alt="The Graph Properties window on the Bottom axis of a layer: the tree at the left, the axis sub-pages at the right." width="480">

### Axis

The page of an axis has four sub-tabs: **Axis**, **Scale**, **Ticks** and **Labels**.

The **Axis** sub-tab holds:

- **Show axis**
- **Axis color**, which sets the line, the ticks and the tick labels. Gridlines use the same color, faded. An axis of an overlay layer has its own gridlines, at its own ticks.
- **Axis title**, **Title color** and **Axis title size** (see below).

### Axis title

The **Axis title** field is one free text. Write the name and the units together, for example `Wavenumber / cm⁻¹`. It accepts formulas (see [Titles and formulas](#titles-and-formulas)).

A new graph fills the field for you with a formula that reads the column: its **Long Name**, or its **Short Name** when it has no long name, then ` / ` and its **Units** only when it has some. With the long name "Absorbance" and the units "a.u." you get `Absorbance / a.u.`. Type over it to write your own title. An axis with no title stays without one, and the title of a file made with an older version is kept as it was drawn, for example `Absorbance (a.u.)`.

**Axis title size** sits under the title color. It reads **Auto (24)**, for example: the size the title is drawn at, the **Text scale (%)** of the graph included. Type a size to set it by hand: that size is kept as typed, whatever the scale. Empty the field or type `auto` to go back to Auto. The same rows exist for the graph title (**Graph** page, **Title size**) and the layer title (layer page, **Layer title size**).

You can also double-click an axis title on the figure to edit it in place.

### Scale and range

In the **Scale** sub-tab:

- Pick the scale of the axis in the **Type** list: **Linear**, **Log10**, **Ln**, **Log2**, **Reciprocal**, **Offset Reciprocal**, **Probability**, **Probit** or **Logit**. The three logarithmic scales place a point in the same spot; only the ticks differ: powers of 10 on **Log10**, of e on **Ln** (written e⁻¹, e⁰, e¹, e²…), of 2 on **Log2** (written 1, 2, 4, 8…, and 2²¹ for the very large ones). Zero and negative values are not drawn on a logarithmic axis. A logarithmic axis that covers less than two decades (or less than two powers of e, or of 2) shows round values (2, 5, 10…) instead of powers. **Minor ticks per interval** appears only on a linear axis.
- **Reciprocal** plots -1/x and shows one side of 0 at a time: **Auto** keeps the positive side, and a range across 0 is refused (the field turns red and says so). **Offset Reciprocal** plots -1/(x + **Offset**); the **Offset** row appears under the list only on this scale, 273.15 by default (°C to K). **Probability**, **Probit** and **Logit** take data as fractions strictly between 0 and 1. **Probability** and **Logit** are labelled in fractions (0.001, 0.01, 0.1, 0.5, 0.9, 0.99, 0.999…); **Probit** is labelled in probits, 5 plus the normal quantile (3, 4, 5, 6, 7, with finer steps when you zoom in); values outside are not drawn, and zoom and pan stop before 0 and 1. On these scales, except Probit, the ticks are not evenly spaced, and a label that would touch another is left out (its tick stays). Picking one of them while the range is fixed and cannot be shown gives the range back to **Auto**.
- Type two values in **From** and **to** to fix the range. The order is free: if the first value is larger than the second, the axis is reversed. This is useful for spectra plotted in wavenumbers.
- On a logarithmic axis, **From** and **to** refuse 0 and negative numbers: the field turns red, shows "On a log axis, enter a number above 0", and the previous range stays on the graph.
- Picking a **Type** always gives the range back to **Auto**, so that the fields show the bounds computed from the data for the new scale. A range you typed is lost by the change, and one **Undo** brings back both the old scale and the old range.
- Click **Auto** to compute the range from the data once and write it in **From** and **to**, with the margins of Preferences (**Display** > **Graphs**). The range does not follow the data afterwards, and the axis keeps its direction.

A new graph does the same when it is created: its ranges are written once, so they never move by themselves.

When you add a series that goes beyond the range (by dragging columns onto the graph, with **Add rows**, or with an analysis result), the axis widens at once on the side that is exceeded, with the same margins, and an orange message tells you so. It is a step of its own in the history: **Ctrl+Z** once gives the old range back and keeps the series, **Ctrl+Z** a second time removes the series. When you open a project made with an earlier version, the ranges that were left on automatic are written once in the same way, the figures may be reframed slightly, and the project is marked as modified: save it to keep them.

<img src="../images/graphs-axes-log-scale.png" alt="The Bottom axis with the Log10 scale picked." width="480">

### Ticks

The **Ticks** sub-tab has these options:

- **Show ticks**
- **Tick direction** (**Outward**, **Inward** or **Both sides**)
- **Show minor ticks**, with **Minor ticks per interval**
- **Show gridlines**

Open **Advanced** for tick lengths, tick width and tick color.

### Labels

The **Labels** sub-tab is about the numbers of the ticks:

- **Show tick labels**, with **Tick label size** under it: **Auto (N)** is the size drawn, scale included, and a size you type is kept as typed. Each axis has its own, and the room around the axis follows it
- **Label every** writes only one tick label out of the number you give
- **Decimal comma on tick labels**, which writes 1,5 instead of 1.5 on every axis of the graph. New graphs start with the choice set in **File ▸ Preferences… ▸ Display ▸ New**

The number of tick labels follows the length of the axis: a short axis, for example a narrow plot area, writes fewer numbers so they never touch. **Label every** applies on top of that.

Three rows of the **Labels** sub-tab change how the tick labels are written, never the data:

- **Multiply labels by** writes each tick label times the number you type. With 100, a tick at 0.5 reads 50, so data stored as fractions can be shown in percent. The ticks fall on round displayed numbers (with 2.54, at 0.5, 1, 1.5…), and **From**, **To** and the lines of the **Reference lines** section are shown and typed in the same displayed numbers; the file keeps the data values. The factor must be above 0. It applies on the **Linear**, **Reciprocal**, **Offset Reciprocal**, **Probability** and **Logit** scales; on the others, whose labels are powers or probits, the row is grayed out, the number is kept, and it applies again if you pick a scale that takes it. A mirror axis follows the axis it repeats.

- **Notation** chooses how the numbers are written: **Automatic** (the usual writing of the scale, the default), **Decimal** (every number in full, 1500000), **Scientific** (1.5×10⁶) or **Engineering** (a unit prefix: 250k, 1.5M, 3.3µ). Nothing switches by itself: a long number stays long until you pick a notation, and may then overlap the axis title. The one exception is **Scientific**: its label band gets extra room, set by the significant digits, so the labels keep clear of the axis title (the plot area keeps its size and the image grows). The factor applies first, then the notation. The row is grayed out on the **Ln** and **Probit** scales, whose labels are powers of e or probits.

- **Significant digits** sets how many digits a **Scientific** or **Engineering** label has, from 1 to 10 (2 by default). The count is fixed and zeros are kept (1.0×10⁶, 1.5×10⁶); the last digit is rounded. It is grayed out in **Automatic** and **Decimal**. A theme carries it, and the notation, with the **Axes** part; a mirror axis follows the axis it repeats. The one exception is a top axis showing a derived **Unit**: its numbers are its own, so it has its own **Notation** and **Significant digits** rows.

The rows are grayed out while **Show tick labels** is off. **Multiply labels by** is never carried by a theme.

### Reference lines

To see a level clearly without turning on the gridlines, such as the zero of a signal, use the **Reference lines** page of the layer. Each active axis (Bottom, Left, and Right when a curve is on it) has its own list. Click **Add Line** to add a line at 0, then type the value you want in its field; **Remove** takes a line out. The line is a straight line across the plot area, drawn under the curves. Under its value, each line has its own color and dash (**Solid**, **Dashed** or **Dotted**). With the color on **Auto** the line takes the color of the axis, faded; a color you pick is drawn exactly as picked. **Ctrl+Z** undoes each change.

A line is drawn only when its value lies inside the visible range of the axis. A value the scale cannot show, such as 0 on a logarithmic axis, stays in the list, grayed, with the reason in its bubble, and is drawn again if you pick a scale that holds it. On an **Offset Reciprocal** axis, 0 is the data value 0, so a line at 0 °C is drawn. A reference line never changes the range of the axis, and a theme never sets one.

### Mirror axes

To repeat a scale on the opposite side of the plot, choose **Graph ▸ Top Mirror Axis** or **Graph ▸ Right Mirror Axis**. A mirror axis repeats the scale of the opposite axis and has no title (except the top axis when it shows its own unit, see below). You can also tick **Show mirror axis** on the **Axis** sub-tab of the Top or Right axis; a mirror axis has no **Scale** sub-tab, and its **Ticks** and **Labels** settings are grayed out until the box is ticked. A mirror axis and an overlay axis cannot share a side: while a mirror is shown, the same side is grayed out for an overlay layer, and the other way round. Adding an overlay axis on a side that shows a mirror turns the mirror off; **Undo** brings both back.

#### Showing another unit on the top axis

A top mirror axis can also show a **second unit computed from the bottom axis**, as is usual in spectroscopy: nanometres at the bottom, wavenumber in cm⁻¹ at the top. Pick the **Top** axis, open its **Axis** sub-tab and choose a **Unit**: **Same as bottom** (the default), **nm → cm⁻¹**, **nm → eV**, **cm⁻¹ → nm**, **cm⁻¹ → eV** or **eV → nm**.

- Each top number sits above the bottom value it comes from (500 nm under 20000 cm⁻¹), so the top ticks fall on round values of the new unit and are not evenly spaced. They follow zoom and pan, and the exported figure shows the same numbers. The top axis carries no curves of its own; the **Top axis title** field under the list is empty until you write one, for example *Wavenumber / cm⁻¹*.
- The list is available while **Show mirror axis** is ticked and the bottom scale is **Linear** or **Log10**; otherwise it is grayed out and says why.
- **Multiply labels by** on the bottom axis does not apply to the top numbers. When the bottom range crosses 0, a unit of the form 1/x shows the numbers of both sides (negative on the left) and leaves out the crowded ones near 0.
- Under a closed frame (the Light and Dark themes) the top keeps its numbers and tick marks when it has a unit; without one it stays a plain line. Adding an overlay axis on the top turns the mirror and its unit off; **Undo** brings both back.

## Legend

A graph area with its axes, plus the layers overlaid on it (a right Y axis, for instance), is one plot, and **a plot has one legend**. It lists the curves of all its layers; an overlaid layer has no legend of its own. To take a curve out of it, untick **Show in Legend** (see [above](#delete-or-hide-a-series)). The legend's settings are the same whichever layer is active, and every line reads the same **Text from** setting, curves of the right axis included.

A graph saved with version 1.3 or earlier can have had a second legend on an overlaid layer. If both were shown, the plot's one is kept. If only the overlaid layer's one was shown, it opens as the plot's legend, listing the same curves. In both cases the text of every line follows the plot's **Text from**.

With several plots side by side, each has its own legend. **List curves of**, on the Legend page, changes that: **This plot** (the default) or **Whole figure**. A **Whole figure** legend lists the curves of every plot, in the order of the layers, and the other legends are not drawn while it is on; switch it back to **This plot** and they return as they were. Only one legend of a figure can be set to **Whole figure**. In it, curves of different plots that read the same text and have the same line sample (line, color, width and symbol) share one line, so a sample measured in two plots appears once; two curves of one plot never do. **Show in Legend** and renaming on such a line act on all its curves. Hiding that legend hides it: the other legends do not come back. Deleting its plot takes the setting with it, and the other legends return.

The **Legend** page has **Show legend** and **Position**: **Top left**, **Top right**, **Bottom left** or **Bottom right**.

**Bold** and **Italic** of the **Text format** toolbar, with the legend selected, apply to the whole legend. To make one entry bold or italic, double-click it and select its text.

Choosing a **Position** puts the legend back in that corner, even if you had dragged it: a dragged legend shows **Dragged** in the list.

<img src="../images/graphs-properties-legend.png" alt="The Graph Properties window on its Legend page: Show legend, Position, Text from, then the Text, Frame and Layout sections." width="640">

The **Text** section has **Font**, **Font size (pt)** and **Text color**. They are the values of the **Text format** toolbar: set on the toolbar or here, it is the same setting. **Graph font** and **Auto** follow the figure. In **Font**, type part of a name and the list shows the fonts whose name contains every word you typed, in any order; press <kbd>Enter</kbd> to take the first one, or <kbd>↓</kbd> then <kbd>Enter</kbd> for another. <kbd>Esc</kbd>, <kbd>Tab</kbd> or a click elsewhere give the old name back.

The **Frame** section has **Show frame**, **Frame color** (**Auto (text color)** by default), **Frame width (pt)** and **Background**. **Background** is **Auto (background of the layer)** or a color; write it as `#RRGGBBAA` or use the opacity of the color picker to let the curves show through. A legend without a frame stays clickable, and its background is still painted. New graphs start without a frame; graphs from earlier files keep theirs.

The **Layout** section has **Columns**, **Row gap (pt)**, **Column gap (pt)** and **Line sample length (pt)**. The entries fill the first column from top to bottom, then the next one. The number of columns never exceeds the number of entries, and a legend of more than 24 entries still ends with its line "… and N more" over the full width. Auto gives the usual spacing. All lengths are in points. A legend wider than the plot area keeps its margin on the left and runs out on the right, unclipped. A legend taller than the plot area lists only the entries that fit, then the line "… and N more"; more columns bring the others back.

Each entry shows the name of its series. To rename a series, double-click its entry in the legend, whichever Y axis its curve is on, and type the new name. An empty name goes back to the column name.

**Text from** chooses which header row of the worksheet gives the text of every entry: **Long Name** (the default; an empty long name shows the short name), **Comments**, **x'**, **Units**, **Short Name**, **Long Name (Units)**, **Long Name, Comments**, or **Custom…**. The choice applies to every line of the legend.

- A name you typed for a series still wins.
- The lists (Object Manager, series list of Graph Properties, curve list of an extension panel) show each name as plain text, as the legend renders it: variables replaced, formatting removed. If the chosen row is empty for a column, its entry is empty (its line or symbol stays). These lists then show the column in grey, as `(empty) Sheet1 B`, so the row stays recognisable. A typed name that Typst cannot read is listed as typed.
- A number taken from a column (x', or the value of a column on a row series) is written as the worksheet grid shows it (6 significant digits). The column picker of **Value of column…** lists each column as its letter and Long Name, for example `A — Wavelength`.
- With **Custom…** a **Template** field appears, filled with the Typst equivalent of the previous choice (what you already typed is never replaced). The template is Typst text that reads the variables of the column of each entry (see Variables from the columns, under Titles and formulas), each with a long and a short name: `#long-name` (`#ln`), `#short-name` (`#sn`), `#units` (`#u`), `#comments` (`#c`) and `#x-prime` (`#xp`). Their text is shown exactly as it is written in the column, whatever characters it holds. For example `*#ln* #if u != "" [(#u)]` writes the Long Name in bold, then the Units in parentheses only when there are some. The names are the same in every interface language. The lists show the plain text of the result, without formatting; a template Typst cannot read turns the field red and shows the grey `(empty)` fallback in the lists.
- A Row series does not use the template.

For a series made from a row of a worksheet, **Row series** chooses between **Row number** and **Value of column…**, which shows the cell of the column you pick on that row.

New graphs start with the **Legend text from** setting of **File** > **Preferences** > **Display** > **New**, including a **Custom…** template: it is typed once there, and every new graph starts with it.

Drag the legend to move it anywhere on the figure. It stays attached to the frame of the plot from its nearest corner: zooming, panning or typing new axis limits does not move it, and when its names grow it grows away from that corner. Right-click it and choose **Reset Position** to put it back in the corner chosen in **Position**. Right-click the line of one entry, whichever Y axis its curve is on, and untick **Show in Legend** to take that series out of the legend; the curve stays on the graph. If that series is one of several selected curves, all of them leave the legend. A series taken out does not appear: to bring it back, right-click its curve, on the figure or in the Object Manager, and tick **Show in Legend**.

## Color bar

A color bar colors the curves of one or more groups by a **value** instead of by their rank in the group, and shows the scale. It replaces the entries of those groups in the legend. Each layer has at most one bar. It is the way to show, for example, the time of each spectrum of a kinetic: the curves keep the gradient of their group, and the bar says which color is which time.

The whole bar is set in one place: the **Color bar** page of the layer in Graph Properties. Tick **Show color bar**, then tick the groups to put on the bar in its **Groups** table. A group that had no color gradient gets the first one of the list. Unticking a group gives the curves their own colors and legend entries back: a group left off the bar, like a reference spectrum, keeps its color and its legend entry. While a group is on a visible bar, the line and symbol colors of its curves are greyed out in the Series window: the color comes from the bar. Under **Show color bar**, a small preview of the bar follows each change: one strip per ticked group, with the group names above it, and under it the graduations of its **Ticks** setting and the break labels.

<img src="../images/graphs-properties-color-bar.png" alt="The Graph Properties window on its Color bar page: Show color bar ticked, then the Groups table (Kinetics ticked, with its gradient and its From and to range), the Breaks, Value and Look blocks." width="640">

The **Color bar** page has:

- **Show color bar**. Cleared, the curves get their own colors and legend entries back; the settings are kept.
- **Groups**. A table with one row per series group of the layer, in the order of the graph (the same order as in the Object Manager); the order of the bar always follows it, there is nothing to move. Each row has a box with the name of the group (ticked, the group is on the bar), its gradient, and a **From** and **to** range (empty means **Auto**, the smallest and the largest value of the curves of the group; grayed out, with the reason, while the group is not ticked). A group has to be grouped first, in the Series window, to appear here.
- **Breaks**. Shown only with two groups or more on the bar. One row per break, named by its two neighbours (**Kinetics | Cooling**), with its **Break label**: the Typst text written under the bar, right of the value of the break between the two groups. The label stays with the group above it, so it comes back when you tick again a group you had cleared below it. **Chain the segments** makes each segment start where the previous one ends: groups of 0 to 57 and 0 to 25 are drawn from 0 to 57 and from 57 to 82. The colors do not change, only the scale.
- **Value from** (block **Value**). The header row that gives the value of each curve: **x'** (the default), **Comments**, **Long Name**, **Short Name** or **Units**. For a row series, **Row series** chooses **No value** or **Value of column…** with the column to read. A cell that holds text or a unit (`57 min`) has no value. The value is read each time the figure is drawn: change the x' of a column and the color follows. A line such as **1 curve has no value** lists the curves of the bar that have none; they keep their own color and are left off the bar.
- **Scale** (block **Value**): **Linear** or **Log**. On a log scale a value of zero or less has no color.
- **Position** (block **Look**): the four corners of the plot area, **Below the frame** or **Right of the frame**. Outside the frame the figure grows to make room; the plot area keeps its size. **Orientation** (**Horizontal** or **Vertical**) is greyed out for those two places, which force it. Drag the bar to move it anywhere on the figure; **Position** then reads **Dragged**, and choosing any place in the list, even **Below the frame**, brings the bar back there. A bar inside the plot area keeps its size when moved and is not stretched: click it, then pull one of the small squares around it, as for a rectangle drawn on the graph, to make it longer, shorter, thicker or thinner. The texts of the bar keep their font size and are placed again around the strip. Below or right of the frame the length follows the frame and only the thickness can be pulled. Choosing another **Position** keeps the size; a drag of the bar is undone in one step.
- **Ticks**: **Ends and breaks** (the default) or **Automatic**.
- **Title**: Typst text written under the bar.
- **Font** and **Font size (pt)** (block **Look**): the font of the bar's texts (title, tick numbers and break labels). Left on **Auto**, each follows the legend's font; with no size set on the legend either, the tick numbers and break labels have the size of the axis tick numbers and the title the size of the axis titles. The same two fields are on the **Text format** toolbar while the bar is selected, as are **Bold** and **Italic**: the bar follows the legend's until you set them on the bar itself.

A value outside the range of a segment takes the color of the nearer end. Double-click the bar to open its **Color bar** page. In a script, `pyst.color_bar(…)` does the same, with `length=` and `thickness=` for the size of the strip; the order of its `groups` list does not matter, the bar follows the graph.

## Graph themes

A **theme** is a list of chosen parts of a graph's look, kept under a name. It never holds data. There are six parts, and a theme sets only the ones it lists:

| Part | What it holds |
|---|---|
| **Colours** | Every colour of the graph except the curves: backgrounds, texts, scales, legend text, frame and background |
| **Fonts** | Font, size and visibility of the texts |
| **Axes** | Scales, ticks, grid and the look of the color bar |
| **Legend** | The look of the legend, not its position or its text |
| **Curves** | Line and marker styles and colours of the curves |
| **Size** | Size of the graph on the page and its layout |

Applying a theme replaces what its parts contain and leaves the rest alone. **Work**, **Light**, **Dark**, **Slides** and **Slides Dark** set **Colours**, **Fonts**, **Axes**, **Legend** and **Size**, never the curves. **Article** sets every part, the curves and the size included. A graph keeps its curves when you change theme: the colours the software chose follow the background (a brighter palette on a dark graph), and a colour you picked by hand stays.

A graph made with **Add Graph**, **Plot** or a drop starts with the **Default** theme, **Work** at first: left and bottom axes, 18 × 12 cm. Graphs made by a script take no theme. When a theme changes the size or the texts, a legend the software placed goes back to its corner; a legend you dragged stays where you put it.

### Where themes live

The themes are in three groups, in this order:

- **In this file**: the project's own copies. A graph follows a theme of the file, and the file carries the whole theme of every theme used in it, so the graph looks the same on another computer.
- **User**: your themes, kept for every project on this computer.
- **Default**: **Work**, **Light**, **Dark**, **Article**, **Slides** and **Slides Dark** as StokesForge ships them. A default theme never changes: saving « Light » makes your own **Light** in **User**, next to the default one. A graph made with **Add Graph…** starts with the default theme, **Work** at first (change it with **Set as Default**):
  - **Work** is made to work on data: left and bottom axes only, large texts, thick tick marks and an 18 × 12 cm plot area (3:2), with no grid. It has no dark version.
  - **Light** and **Dark** have a **closed frame**: the top and right axes are plain lines, with no ticks, no numbers and no title (a right Y axis layer keeps its own numbers). Their plot area is 8.5 × 6.4 cm, the size of a journal column.
  - **Article** is a black-and-white closed frame for a journal column: a plot area of 8.5 × 6.4 cm, texts at 60 %, and nine curves that differ by line style (solid, dashed, dotted) and by shade (black, dark grey, light grey).
  - **Slides** keeps the left and bottom axes only, with large texts, thick tick marks and a 24 × 16 cm plot area (3:2). **Slides Dark** is its dark twin. To get a closed slide, close a Slides graph by hand and save it as a theme.

Applying a theme from **User** or **Default** first copies it into the file, once.

### Copy a theme to another graph

1. Right-click the graph and choose **Copy Theme**. In the **Graph** menu it is **Graph ▸ Copy Theme**.
2. Right-click the other graph and choose **Paste Theme**. It gives the copied theme's style and sizes to the graph and keeps its texts and axis ranges. One **Ctrl+Z** takes it back.

You can also select several graphs in the Project Manager and right-click one of them: **Paste Theme** and **Apply Theme…** then act on all the selected graphs. Folders are skipped, and the graphs inside a folder are not included. **Copy Theme** works on one graph at a time, so it is greyed out when several are selected. **Ctrl+C** still copies the graph itself as an image.

### Apply a theme to graphs

Choose **Apply Theme…** (right-click a graph, or **Graph ▸ Apply Theme…**). The window has three columns:

- On the left, the themes as tiles, in the three groups (click a group title to fold it). A tile shows a sample graph drawn with the theme and its name; under it, how many graphs follow it. The tile you click is selected (grey frame); a green dot and frame mark the theme the first ticked graph follows. A ★ marks the theme new graphs start with. Rest the pointer on a tile to see it larger.
- In the middle, the first ticked graph before (**Before**) and after (**After**) the theme, and under them what the selected theme sets (**Sets**) and leaves alone (**Leaves alone**). When nothing would change the preview says « No change on » the graph's name.
- On the right, **Graphs**: every graph of the file with a tick box, the theme it follows and how many hand edits it has. **None** unticks all, **Tick graphs using** the selected theme ticks the graphs that follow it. A ticked graph whose hand edits would be replaced says so in orange.

Clicking a tile only selects it. Click **Apply to 2 graphs** (the number is the number of ticked graphs) to apply the theme in one step; **Ctrl+Z** takes back the graphs and the copy in the file together. The button is greyed out while no graph is ticked.

Under the preview, the buttons act on the selected theme: **Set as Default** (new graphs start with it), **Save Graph as Theme…**, **Rename…** and **Delete**. A button that cannot act is greyed out, and a bubble on it says why. A theme of **In this file** is deleted at once (**Ctrl+Z** takes it back) and the graphs that followed it read « No theme ». A theme of **User** is not part of the project, so StokesForge asks first. A default theme keeps its name and cannot be deleted; your own theme of the same name is deleted like any other. When a file holds two themes of the same name (the default **Light** and your **Light**, say), each tile says where it comes from under its name, and applying one never changes the graphs that follow the other.

### A look you made by hand

A graph whose look differs from the theme it follows (you changed its background, say) has that look listed under **In this file**, named after the theme and a number (**Dark 2**), or **&lt;Graph&gt; look** for a graph that follows no theme. Graphs with exactly the same look share one entry. **Apply Theme…** and the **Theme** tab open with it selected (green dot and frame), so pressing **Apply** or **OK** without touching anything changes nothing. The entry is only a listing: it becomes a real theme of the file, in one step you can undo with **Ctrl+Z**, when you apply it to another graph, rename it, save over it or set it as default. It disappears when no graph has that look any more, for example after **Revert to** the theme.

### Keep a theme

Choose **Save Graph as Theme…** in the window above, on the **Theme** page, or **Graph ▸ Save Theme As…**. Type a name, tick the parts to keep (**Curves** is not ticked to start with), then **Save**.

- A **new name** makes a theme in **User**, and the graph follows it. Saved themes hold their colours as real colours, so they look the same on any background.
- An **existing name** says « Replace » with a summary: only the ticked parts change, the others stay as the theme had them. Only your own theme (in **User**, or made in the file) is replaced, with its copy in the file. A default theme is never replaced: a name that only a default theme bears, **Light** say, makes your own theme of that name in **User** and leaves the default one as it is.
- If the file of your themes is read-only (written by a newer StokesForge), the theme is kept in this file only and the status bar says so.

### The Theme page of Graph Properties

The **Theme** page shows **Theme:** and the name of the theme the graph follows, or « No theme ». If you changed something the theme sets, it counts the hand edits and lists their parts, and **Revert to** the theme's name puts the theme's values back.

Click a tile: the theme appears on the graph at once, in the window you are in. **OK** keeps it with your other changes as one step; **Cancel** or **Esc** gives the graph back, and takes back the copy made in the file. Under the tiles, **Sets** and **Leaves alone** describe the selected theme, then **Save Graph as Theme…** and **Manage themes…**, which opens **Apply Theme…**.

The default theme is also a row in **File ▸ Preferences… ▸ Display ▸ New**, the same setting as **Set as Default**. Graphs that already exist do not change.

An older graph that follows no theme but is exactly equal to one reads as following it; otherwise it reads « No theme ».

## Titles and formulas

The title of the graph, the title of a layer, the axis titles and the series names accept formulas. You write them in Typst markup. Text between dollar signs is math. Everything else is plain text.

Next to each of these fields, a small help icon (<img class="icon" src="../images/icons/question.neutral.svg" alt="">) shows the most common forms when you hover over it. You can hide these icons in **File ▸ Preferences… ▸ Display ▸ Interface**.

If a formula is not valid, the field shows a message after you leave it. The graph shows your text as typed until you fix it.

### Examples

<img src="../images/graphs-formula-title.png" alt="The Annotations example graph: text written with formulas (subscripts, Greek letters), a rectangle, an ellipse and an arrow." width="758">

| You type | You get |
|---|---|
| `$lambda$` and `$Delta$` | the Greek letters λ and Δ |
| `$x_2$` | x with subscript 2 |
| `$"Ru(bpy)"_3$` | Ru(bpy) with subscript 3, in upright letters |
| `$x^2$` | x squared |
| `$"cm"^(-1)$` | cm with superscript −1 |
| `$"L mol"^(-1)$` | L mol with superscript −1 |
| `$Delta H = sum_i n_i$` | an equation with several terms |
| `*bold*` | bold text |
| `_italic_` | italic text |

### Rules to remember

- **Upright text in math**: put it in double quotes. `$"cm"^(-1)$` writes "cm" upright. Without quotes, `cm` would be read as math.
- **Several characters in an exponent or index**: put them in parentheses. `$"cm"^(-1)$` raises `-1`, not just `-`.
- **Greek letters**: type their English name. `alpha`, `beta`, `mu`, `pi`, `theta`, `sigma` give lowercase letters. A capital first letter gives the capital: `Delta`, `Omega`.
- **Special characters**: write `\$` for a dollar sign, `\_` for an underscore, `\*` for a star and `\#` for a hash. In plain text, `_`, `*`, `#` and `$` have a meaning in Typst.
- **Series names**: a series name that you leave empty uses the column name exactly as written, so characters like `_` and `#` in the column name are safe. A name that you type is read as a formula, and can use the variables below.

### Variables from the columns

A title, an axis title, a text on the graph, a series name and the break labels of a color bar can use **variables**: names that the graph replaces by a field of a column. They follow the column, so renaming it or editing its **Long Name** or **Units** updates the graph by itself.

| You type | You get |
|---|---|
| `#long-name` or `#ln` | the **Long Name** of the column |
| `#short-name` or `#sn` | the **Short Name** of the column |
| `#units` or `#u` | the **Units** of the column |
| `#comments` or `#c` | the **Comments** of the column |
| `#x-prime` or `#xp` | the **x'** of the column |

The names are the same in every interface language. The help icon of each field lists them. For example, `#ln (#u)` as an axis title gives `Absorbance (a.u.)`, and `#ln#if u != "" { " / " + u }` writes the units after a slash only when there are some. The title a new graph starts with is this kind of formula (see [Axis title](#axis-title)). The value is shown exactly as it is written in the column, whatever characters it holds. A formula such as `$ln(x)$` is still the logarithm.

Which column a text reads depends on where it is:

- an axis title reads the X column (bottom and top axes) or the Y column (left and right axes) of the first series on that axis;
- the graph title, a layer title and a text on the graph read the Y column of the first series of the layer;
- a color bar break label reads the Y column of the first series of its group;
- a legend entry reads its own series.

If there is no such series, or its column was deleted, the variable shows **(broken reference)**. The fields and the editors always show what you typed, not the value; the lists of series show the value. A name that is not a variable, such as `#nope`, turns the field red.

To name a column yourself, write `#col.A` followed by a dot and the variable: `#col.A.ln` is the **Long Name** of column A, `#col.A.u` its **Units**, and every variable above works the same way (`.long-name`, `.sn`, `.comments`, `.xp`…). `A` is the **Short Name** of a column of the same worksheet as the column the text reads. With two curves, a Y axis title `#col.B.ln, #col.C.ln` gives `Absorbance, Fluorescence`, where `#ln` alone would only give the first. A Short Name that is not a plain identifier (spaces, a leading digit…) goes through `at`: `#col.at("Abs 1").ln`. A name that no column has shows **(broken reference)**; renaming the Short Name of a column breaks the references to it.

### Axis titles with units

Write the units after a slash in the **Axis title** field, with a formula for a superscript:

| Axis title | Result |
|---|---|
| `Wavenumber / $"cm"^(-1)$` | Wavenumber / cm⁻¹ |
| `Absorbance / a.u.` | Absorbance / a.u. |
| `$lambda$ / nm` | λ / nm |

The tick labels are numbers and never go through this.

### Format toolbar

The **Text format** toolbar has a row of its own and is always shown; its buttons are greyed out until a graph is in front. It edits the text you have selected on the graph or are editing.

The numbers of an axis are selected too: click on them (a click on the line or the tick marks selects the axis), and <kbd>Ctrl</kbd>+click adds them to titles and legends, so that one size or **Bold** applies to all. The toolbar sets their font, size, **Bold**, **Italic** and color; the line and tick marks keep theirs. <kbd>Del</kbd> hides the numbers (**Ctrl+Z** or **Show tick labels** brings them back), <kbd>Ctrl</kbd>+drag on them still moves that scale, and a double-click still opens the axis settings.

- It has **Bold**, **Italic**, **Subscript**, **Superscript** and **Math** buttons.
- Fira Sans and Noto Sans have both a bold and an italic face. Libertinus Sans has no bold italic face: bold and italic together show italic at regular weight, and the status bar says so in orange ("Libertinus Sans has no bold italic face: shown in italic."). The same message appears for an installed font that lacks the face you asked for, and when you pick a font (in **Font**, in the font of the whole graph in Graph Properties, or through a theme) under text that is already bold and italic and the new font lacks that face.
- It also has **Font**, **Size** and **Text color**. In **Font**, type part of a name to find a font (the list shows the names that contain every word you typed), or press the arrow to see them all; <kbd>Enter</kbd> takes the first one, <kbd>Esc</kbd> gives the old name back, and the text you were editing keeps its selection. Titles and the legend only take a font and a size.

## Edit and move titles

- **Edit**: double-click a title, an axis title or a legend entry. Press <kbd>Enter</kbd> or click elsewhere to confirm. Press <kbd>Esc</kbd> to cancel.
- **Move**: drag the title or the legend. A title stays tied to the data, so it follows the zoom; the legend stays tied to the frame of the plot (see **Legend**). The move is saved with the project and is used in exports.
- **Reset one**: right-click the title and choose **Reset Position**.
- **Reset all**: choose **Graph ▸ Reset Text Positions**.

## Deselect

Press <kbd>Esc</kbd> in the graph window to deselect whatever is selected: curves, texts, shapes, titles, the legend, colour bars or layers. A menu, an open editor or a window takes the first <kbd>Esc</kbd>, and in the Page Layout Mode <kbd>Esc</kbd> leaves the mode.

## Defaults stored with the graph

Each graph keeps in its file the defaults its Auto fields start from (text sizes, font, tick marks, legend spacing, colour-bar thickness, the automatic text colour). An Auto field shows its value in grey, for example **16 (auto)**; typing a number, even the same one, makes it your own value, and the **Auto** entry of the field gives it back. A newer version of StokesForge never changes how an old project looks. To adopt the defaults of the version you run, choose **Graph ▸ Update Base** (last entry, greyed when there is nothing to update); **Ctrl+Z** takes it back. **Reset Parts to Graph Settings** in Graph Properties makes every text follow the graph's font and text scale again.


## Text on the graph

You can place free text on the figure, for example to label a peak. The text is tied to a point in the data, so it moves with the data when you zoom or pan, unless you untick **Move with Data** (below).

1. Right-click in the plot area and choose **Add Text**. You can also click **Text** in the **Tools** toolbar and click the plot area, or use **Graph ▸ Add Text**.
2. Type the text. It accepts the same formulas as the titles. Press <kbd>Enter</kbd> or click elsewhere to confirm.
3. To change it later, double-click the text, or right-click it and choose **Edit Text**.

### Keep a text or a shape in place

By default a text or a shape follows the data. To keep it at one place on the graph, whatever the zoom, right-click it and untick **Move with Data**. It does not move when you untick it. It then stays at the same distance from the nearest corner of the plot area, also when you change an axis range or the size of the graph, and it may sit outside the plot area. Tick **Move with Data** again to tie it back to the data. With several texts and shapes selected, the tick changes them all in one step of **Undo**. The same tick is at the top of the properties window of a shape.

Texts and shapes are drawn over all the curves of their plot, also the curves of a right axis. Deleting a right axis layer keeps its texts and shapes, at the same place.

While you edit, a small bar above the text gives the color, the **Font size (pt)** and the **Rotation (°)**. When the text is selected, it has an outline. Drag the text to move it. Press <kbd>Del</kbd> to remove it.

## Shapes

The **Tools** toolbar also has **Rectangle**, **Ellipse**, **Line** and **Arrow**. Click the tool, then drag in the plot area. A click without a drag places a shape of default size. The head of an arrow is where you release the mouse.

After you draw a shape, the tool goes back to **Pointer** and the shape is selected:

- Drag the shape to move it.
- Drag a handle to resize it. Hold <kbd>Shift</kbd> to keep the proportions.
- Press <kbd>Del</kbd> to remove it.
- Right-click it for **Bring to Front** and **Send to Back**.

The toolbar shows the format of the selected shape: **Line color**, **Fill color** (or **No fill**) and **Line width (pt)**.

## Zoom and pan

The wheel alone does nothing on a graph. A plain drag with the **Pointer** tool does not move the view either. This avoids moving the view by accident.

| Gesture | Effect |
|---|---|
| <kbd>Ctrl</kbd>+wheel on the plot area | Zooms around the pointer |
| <kbd>Ctrl</kbd>+wheel on an axis | Zooms that axis only |
| <kbd>Ctrl</kbd>+drag, or middle-button drag, on the plot area | Pans the view |
| <kbd>Ctrl</kbd>+drag, or middle-button drag, on an axis | Pans that axis only |
| **Zoom** tool, then drag a rectangle | Zooms in on the rectangle |
| Double-click an empty part of the plot or the margin | Resets the view |

A pinch gesture on a trackpad also zooms.

To go back to the original view, use any of these:

- Double-click an empty area of the graph.
- Choose **Graph ▸ Reset Zoom**.

Zoom and pan only change what you see. They are not part of the graph settings and do not change the range you typed on the axis page. An exported figure uses the current view.

When you type **From** or **To** on an axis page, or click **Auto** there, the range you wrote replaces the zoom of that axis at once. The other axes keep their zoom. A range written by a script does the same. Any other setting of the dialog keeps the zoom.

For all mouse actions, see [Mouse gestures](../reference/gestures.md).

## Overlay layers

An overlay layer draws a second set of curves on top of the first, with its own axes. Use it when two series share X values but have very different Y scales.

Choose **Graph ▸ New Axis Layer**, or right-click the background or the plot area of the graph and choose **New Axis Layer**, and pick one:

- **Top X (Linked Y)**: a new X axis at the top. The Y scale follows the active layer.
- **Right Y (Linked X)**: a new Y axis on the right. The X scale follows the active layer.
- **Top X, Right Y**: both new axes.

Each plot area can hold up to four overlay layers. After that, the three choices are disabled.

On an overlay layer, the **Top Axis** and **Right Axis** pages of Graph Properties each have an **Own scale** box on their **Scale** sub-tab. Ticked, the layer has its own scale on that side. Unticked, the layer follows the layer it covers, and the scale fields and **Show axis** (on the **Axis** sub-tab) are grayed out. **Show axis** only hides the axis: the curves stay where they are.

<img src="../images/graphs-properties-overlay-axes.png" alt="The Graph Properties window for an overlay layer: Top Axis is chosen in the tree, with Own scale on its Scale sub-tab; Bottom and Left are grayed out." width="480">

### Graphs saved with an earlier version

A graph saved with version 1.2 or earlier, with curves on the right Y axis, opens with a right Y axis layer that holds them. The curves, their values and the ranges written in the file are unchanged. The look can differ a little:

- the curves on the right are drawn above all the curves on the left;
- the legend lists the curves on the left first, then those on the right;
- a right axis whose curves are all hidden stays drawn;
- a curve whose right axis was hidden uses its own scale again, instead of the left one;
- a group with curves on both sides shows as two groups with the same name;
- a title of the right axis that you moved keeps its height when both Y axes had a written range; otherwise it goes back to its default place.

Version 1.2 still opens a graph saved by this version.

### The active layer

Additions go to the **active layer**. A small numbered badge for each layer sits at the top left of the layer's own cell, above its plot area. Overlay layers of the same cell have their badges side by side. A layer that cannot be drawn, for instance because its cell is too small, keeps its badge at the top left of the window. Click a badge to make that layer active. The layer also becomes active when you click or right-click in its plot area, or select one of its objects.

<img src="../images/graphs-layer-badges.png" alt="A graph with two cells side by side: badges 1 and 2 at the top left of their own cells." width="560">

These actions use the active layer: dropping columns, **Send to**, **Add Text** and **New Axis Layer**.

Zoom and pan act on all the layers that share a plot area.

## Several layers side by side

A graph can show several plot areas in a grid. To add one, choose **Layout ▸ New Layer Beside** and pick **Left**, **Right**, **Above** or **Below**: an empty layer appears next to the active layer and becomes active. Its plot area is as big as that of the layer it sits next to, so a 4:3 plot area gets a 4:3 neighbor, and the graph grows to make room (its axes come on top). On a grid of several rows, **Left** and **Right** add a whole column (the other rows get an empty space there) and **Above** and **Below** a whole row.

You can also drag columns from a worksheet onto an edge of the graph. While you drag, each edge is shown as strips, one beside each row or column of layers, and the strip under the pointer is filled: the new layer opens at that row or column. Drop on the left, right, top or bottom edge to put the series in a new layer on that side. In a corner, the diagonal between the two edges decides. If the graph you want is behind another graph window, hold the columns over its visible part for about a second and it comes to the front, ready for the drop; this does not work for a graph in its own detached window. Drop on the line between two layers, shown as a thick bar, to put the series in a new layer between them.

To delete a layer, right-click its node in the Object Manager and choose **Delete**. The layer disappears with the layers overlaid on it. If it was alone in its column or row, that column or row goes away with its plot area and the graph shrinks by it; otherwise it leaves an empty space. The last layer cannot be deleted. Deleting an overlay layer removes only that layer. **Undo** brings it back in one step.

## The Object Manager

The Object Manager lists the content of the active graph as a tree: the graph title, layers, series groups, series, axes, titles and legends, and free objects. A plot's legend is listed under its first layer; while another legend lists the whole figure, its visibility box is greyed, with the reason. Set it up from the **View ▸ Object Manager** menu.

<img src="../images/interface-object-manager-series.png" alt="The Object Manager for Graph1 with the series Sample µ1 selected." width="300">

In the tree you can:

- Click a row to select the matching object on the figure. A layer, **Series** or **Axes** row is highlighted too, but selects nothing on the figure. When you click the figure without selecting an object, the row of the active layer is highlighted. When you click an axis (its line or its numbers), the row of that axis is highlighted and its layer becomes active. When the row of what is selected is folded away, the closed row above it (**Axes**, **Series**, a group, **Objects** or the layer) is highlighted instead.
- Double-click a row to open its settings.
- Clear the visibility box to hide a series, a group or a layer.
- Press <kbd>F2</kbd> to rename a series or a group in place.
- Drag a row to reorder it.
- Right-click a row for the same menu as a right-click on the figure: **Select Members**, **Rename**, **Move Up**, **Move Down**, **Ungroup**, **Show in Legend**, **Hide**, **Delete**, **Properties…**. The tree adds **Group** when two or more series are selected.

The menu **View ▸ Object Manager** also has **Show Axes**, **Show Titles and Legend**, **Show Objects**, **Expand by Default** and **Reset Settings**. **Show Axes** lists the axes in the tree, but does not hide them on the graph.

If no graph is active, the panel says "No graph is active. Click a graph to see its objects".

## Detached graph windows

A graph normally lives in the main window. You can move it into a window of its own, for example onto a second screen.

- Click **Detach into a separate window** in the title bar of the graph.
- To bring it back, click **Reattach to the main window**.

A detached graph has the same menus, right-clicks, zoom and pan as a docked one. **Send to** works for it too. Drag and drop from a workbook does not cross from one window to another, so use **Send to** instead.

A dialog such as **Graph Properties** always opens in the main window, even when you asked for it from a detached graph. The detached window shows an orange band that says so, and the main window comes forward where the system allows it (on some systems, use Alt+Tab or the notice the system shows). While it is open, you cannot change a detached window. Click **OK** or **Cancel** first.

## Common tasks

| I want to… | Do this |
|---|---|
| Plot two columns | Select them, right-click the letters, then **Plot ▸ Line** |
| Add a curve to a graph | Drag the edge of the selected columns onto it, or right-click ▸ **Send to** |
| Change a curve color | Double-click the curve, then use the color in the **Line** section |
| Write cm⁻¹ in a title | Type `$"cm"^(-1)$` |
| Use a log axis | Double-click the axis, then pick **Log10**, **Ln** or **Log2** in the **Type** list; for the others, **Reciprocal**, **Offset Reciprocal**, **Probability**, **Probit** or **Logit** |
| Reverse an axis | Double-click the axis, then type the larger value in **From** and the smaller in **to** |
| Zoom in | <kbd>Ctrl</kbd>+wheel, or the **Zoom** tool and a rectangle |
| Reset the zoom | Double-click an empty part of the plot |
| Label a peak | Right-click the plot area ▸ **Add Text** |
