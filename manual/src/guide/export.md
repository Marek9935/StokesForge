# Exporting and copying

This page shows how to get a graph out of StokesForge: as a file (SVG, PDF or PNG), or copied to the clipboard so you can paste it into a document or a slide. It also covers copying cells and copying objects between projects.

## Export a graph to a file

1. Bring the graph window to the front.
2. Choose **Graph ▸ Export ▸ Export Graph…**, or press <kbd>Ctrl</kbd>+<kbd>E</kbd> (<kbd>Cmd</kbd>+<kbd>E</kbd> on macOS). You can also right-click the plot area and use **Export ▸ Export Graph…**, or use the export button of the toolbar.
3. In the window **Export Graph**, choose the **Format** (**SVG**, **PNG** or **PDF**), tick **Include data** if you want it (see below), then click **Export…**.
4. In the file window of your system, pick a folder and a file name. It starts in the default folder set in **File ▸ Preferences… ▸ Folders**, then in the last folder you exported to.
5. Confirm. The status bar shows "Graph exported to" followed by the path.

The format comes from the **extension** of the file name: `.svg`, `.pdf` or `.png`. Any other extension is refused with a message that lists the three valid ones. If you type a name with no extension, StokesForge adds `.svg` and asks before replacing a file of that name.

The suggested file name is the name of the graph in the project, with the extension of the chosen format.

### Include the data in the file

Tick **Include data** to save an SVG that also holds the graph and its data, the same as [Copy Graph with Data](#copy-a-graph-with-its-data): the graph, every workbook it reads, whole, and those they depend on. The picture looks the same. You can insert the file in a document, and later [open it again in StokesForge](projects-and-workbooks.md#open-the-data-of-an-image).

**The data travel with the file**: anyone who receives it can read all of it. The box is off each time the window opens. It is greyed out for **PNG** and **PDF**: only an SVG carries the data, because a program that saves a picture again may drop what is hidden in it, Microsoft Office among them. For a Word, PowerPoint or LibreOffice document, [Copy Graph with Data](#copy-a-graph-with-its-data) puts an object that carries the data. A PNG with data exported by an older version still opens. If the data are larger than 64 MiB, the file is written without them and an orange message says so.

### What the file contains

The export shows what you see:

- **The current zoom.** If you zoomed in on a peak, the file shows that zoomed view. Use **Reset Zoom** first if you want the full range.
- **Everything drawn in the graph:** curves, symbols, axes, ticks, grid, legend, titles, free texts and shapes.
- **Titles and texts set as on screen**, including scientific notation and the formulas you typed between `$` signs.

The export does not depend on the size of the window. The page is the size of the graph itself (see [Graph size](graphs.md#graph-size)): the size its theme gives a new graph (a plot area of 18 × 12 cm with **Work**, the default). A graph exports identically whether its window is small, large or detached. To change the proportions of the text against the curves, change the font sizes and line widths in the graph settings.

If the graph has no background color (the "no color" choice), the file has a transparent background. A graph without a background color embedded in Word or PowerPoint with **Copy Graph with Data** can be selected by a click anywhere inside it. Pasted as a picture (**Copy Graph**) or inserted from an SVG file, it is selected by a click on a drawn line.

### SVG

SVG is a vector format. It stays sharp at any size and opens in vector editors such as Inkscape or Illustrator.

Text in an SVG can be written in two ways. Choose it in **Graph ▸ Export ▸ SVG Text**, or in **File ▸ Preferences… ▸ Export**:

| Choice | What it does | Use it when |
|---|---|---|
| **Text** | Keeps text as editable SVG text. The font must be installed on the computer that opens the file. | You want to edit the labels in a vector editor. |
| **Outlines** | Draws text as outlines. The file looks the same everywhere. | You send the file to someone else, or the journal asks for outlined text. |

**Text** is the default. StokesForge remembers your choice for the next sessions. It applies to SVG files only.

### PDF

The PDF is a vector page with selectable text. The fonts StokesForge needs are embedded, so the PDF looks the same on every computer. Use it for LaTeX, for journals that accept PDF figures, or to print.

### PNG

PNG is a bitmap. Choose its size in **Graph ▸ Export ▸ PNG Resolution**, or in **File ▸ Preferences… ▸ Export** (**×1**, **×2** or **×4**). StokesForge remembers it for the next sessions.

The sizes below are those of a graph of 480 × 360 points; a bigger or smaller graph gives a bigger or smaller image.

| Choice | Size of the image |
|---|---|
| **×1** | 480 × 360 px |
| **×2** | 960 × 720 px |
| **×4** | 1920 × 1440 px |

The menu shows the exact size next to each choice. **×4** is the default. For a figure printed 16 cm wide, it gives about 300 dpi, which suits most publications.

The PNG is drawn with outlined text, so it does not depend on the fonts installed. The resolution goes back to **×4** each time you start StokesForge.

### Calculations that are out of date

If the graph shows a calculation whose source data changed, StokesForge asks before it exports. The window **Out-of-date data** tells you how many calculations are out of date and offers these choices:

| Button | Result |
|---|---|
| **Export Anyway** | Exports the graph as shown, with grey curves and a warning mark. |
| **Export Without Warning** | Exports the graph with normal colors and no warning mark. |
| **Recalculate and Export** | Brings the calculations up to date first, then exports. |
| **Cancel** | Exports nothing. |

The same window appears when you copy the graph.

### If the export fails

The status bar names the cause: the file could not be written (a read-only folder, a full disk), the fonts could not be loaded, or the PNG size is invalid. Fix the cause and export again. An export never changes your project.

## Copy a graph to the clipboard

To paste a graph into a word processor, a presentation or a vector editor, copy it instead of exporting a file:

- Choose **Graph ▸ Export ▸ Copy Graph**, or right-click the plot area and use **Export ▸ Copy Graph**; or
- click an empty part of the graph so that no object is selected, then press <kbd>Ctrl</kbd>+<kbd>C</kbd> (<kbd>Cmd</kbd>+<kbd>C</kbd> on macOS).

The shortcut copies the whole graph only when **no object is selected** in the graph (no curve, text, shape, title or legend) and no text field has the focus. With an object selected, the shortcut copies nothing and a message says so: press <kbd>Esc</kbd> to deselect, then copy again, or use the menu.

The copy has the same content, zoom and size as an export.

### Which formats are offered

StokesForge puts several versions of the same figure on the clipboard at once: **SVG**, **PNG** and **PDF**. The program you paste into chooses the one it prefers. As a rule:

| You paste into | You usually get |
|---|---|
| A word processor or slides | The PNG, or the SVG if the program supports it. |
| A vector editor | The SVG, which you can edit. |
| A program that only accepts PDF | The PDF. |

Programs differ, so try your own. If a program pastes a version you do not want, change the offered formats as described below, or export a file instead.

The SVG on the clipboard always keeps its text as text (the **Text** choice). The PNG uses the resolution chosen in **Graph ▸ Export ▸ PNG Resolution** (or in **Preferences ▸ Export**).

### Choose the formats and their order

1. Choose **File ▸ Preferences…** and open the **Export** page.
2. In the section **Copy Graph**, tick the formats to offer. At least one format must stay ticked.
3. Drag a row to change the order. The order tells the receiving program which format you prefer, but the program has the last word.

<img src="../images/preferences-export.png" alt="The Export rubric of Preferences: SVG text, PNG resolution and the formats offered together by Copy Graph, in order." width="480">

Under the three formats, the box **Editable STF graph** is ticked at first. <kbd>Ctrl</kbd>+<kbd>C</kbd> or **Copy Graph** then also offers a StokesForge object that carries the graph and its data; the images stay plain. Word, PowerPoint and LibreOffice paste it instead of a picture, and a double-click reopens it in StokesForge.

Two things to know while the box is ticked:

- **On Windows, the other formats are not copied**: the copy is the object alone, as with **Copy Graph with Data**, without the SVG, PNG and PDF. On Windows, a line under the box recalls it. If a program pastes nothing, or if you want a plain picture (in an e-mail, a chat or a drawing program), untick the box and copy again.
- **The data travel with every copy**, whole workbooks included. Anyone who receives the document can read them. Untick the box when the data must not leave your computer.

If the data are too large to travel, only the images are copied, and a message says so. **Copy Graph with Data** does not depend on this box.

The change applies right away.

### Copy a graph with its data

**Graph ▸ Export ▸ Copy Graph with Data**, also under **Export** of the plot area's right-click menu, copies the same image and puts the data inside it. Its shortcut, shown beside it in both menus, is <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> on a graph. <kbd>Ctrl</kbd>+<kbd>C</kbd> and **Copy Graph** also carry the data, in the StokesForge object, while **Editable STF graph** is ticked in the formats list, as it is at first (see above); once it is unticked, they copy the image alone.

What travels with the image:

- the graph and its look (themes of the project are not carried, only what they look like);
- every workbook the graph reads, **whole**, including the columns and sheets that are not plotted;
- every workbook those depend on, through formulas, fits and other linked calculations, or transposed sheets. Hidden workbooks travel too and stay hidden.

Anyone who receives the document can read all of it. When the data must not leave your computer, untick **Editable STF graph**, then use **Copy Graph**.

If you zoomed or panned, the axis limits kept with the data are those of the image; otherwise the axes stay automatic. Your project does not change.

Only the **SVG** carries data, never the PNG or the PDF, which stay plain pictures. If SVG is not ticked in the formats above, no picture carries data, and LibreOffice still gets its object. If the data are larger than 64 MiB, the image is copied without them and an orange message says so. A program that converts or compresses the picture drops the data.

LibreOffice Impress and Draw keep them when you paste: for them the copy also offers a LibreOffice drawing that holds a StokesForge object, shown as the picture of the graph.

To open such a graph again from a Word, PowerPoint or LibreOffice document without the module, see [Open a graph from a document](projects-and-workbooks.md#open-a-graph-from-a-word-powerpoint-or-libreoffice-document).

### Paste a graph into Word, PowerPoint or Excel (Windows)

On Windows, **Copy Graph with Data** does not put a picture on the clipboard: it puts a StokesForge **object**, with the graph and its data inside. Paste it with <kbd>Ctrl</kbd>+<kbd>V</kbd> into Word, PowerPoint, Excel or LibreOffice and the document shows the graph as a sharp, vector picture with a transparent background. Nothing pastes into OnlyOffice, and a StokesForge object that reaches it another way does not open there: see [Graphs in OnlyOffice](#graphs-in-onlyoffice). **Copy Graph** does the same while **Editable STF graph** is ticked; once it is unticked, it pastes a picture everywhere, with no data.

Then **double-click the graph** in the document: StokesForge opens on the graph and its data. This needs StokesForge installed on that computer by its installer. Without it, the document still shows the picture, and a double-click says that the program cannot be found.

- <kbd>Ctrl</kbd>+<kbd>S</kbd> in the StokesForge window updates the document.
- Closing the StokesForge window, or closing the document, sends the changes you have not sent, with no question.
- The document's own <kbd>Ctrl</kbd>+<kbd>Z</kbd> brings the previous graph back in Word and PowerPoint.
- In Word, PowerPoint and Excel, closing the document while the StokesForge window holds a change you have not sent: the program asks whether to save the changes. **Save** keeps the new graph in the document and closes StokesForge. **Don't Save** drops your change with the rest of the document, and StokesForge closes. A change made in the last half second before the program saves may be missed: press <kbd>Ctrl</kbd>+<kbd>S</kbd> in StokesForge first when in doubt.
- In PowerPoint, after **Cancel**, StokesForge stays open until you save or close the presentation.
- While the document has not taken the graph yet, the status bar of StokesForge says "Sending the graph to the document…", or "StokesForge closes once the document has taken the graph…" when you closed the window meanwhile. After a few seconds a **Stop** button gives up waiting: the window stays, with your work, and <kbd>Ctrl</kbd>+<kbd>S</kbd> sends it again.
- In PowerPoint, a graph you scaled down keeps its scale when its height changes in StokesForge: scaled to 50 %, it stays at 50 % and the shape grows in proportion. A change of colour or text keeps the size.
- In LibreOffice for Windows without [StokesForge's module](#reopen-a-pasted-graph-from-libreoffice), or through its **Edit Object** menu entry, the first change to a reopened `.docx` or `.pptx` may not be kept by the document. StokesForge says so ("The document did not keep the change. Your work is still here: Ctrl+S tries again, Save As keeps a copy") and keeps your work open in its window.

### Graphs in OnlyOffice

OnlyOffice cannot reopen a StokesForge graph. On a StokesForge object that a Word or PowerPoint document brings, a double-click only selects it, nothing starts, and its **Edit object** entry stays greyed out. The graph is kept in the document, though, and StokesForge can read it from there.

To get a graph back from a document that went through OnlyOffice, save the document in OnlyOffice, then open it in StokesForge with **File ▸ Open…** (see [Open a graph from a document](projects-and-workbooks.md#open-a-graph-from-a-word-powerpoint-or-libreoffice-document)). To put a graph into an OnlyOffice document on purpose, export it as an **SVG** with **Include data** ticked (see [Include the data in the file](#include-the-data-in-the-file)) and insert the file as a picture: OnlyOffice keeps the SVG and its data in the saved `.docx` or `.pptx`.

### Reopen a pasted graph from LibreOffice

On Linux and Windows, the section **Copy Graph** of **Preferences ▸ Export** ends with the row **LibreOffice module**. Click **Install** to add StokesForge's module to LibreOffice; **Update** replaces it after you update StokesForge, and **Remove** takes it out without asking. Close LibreOffice first, its Quickstarter included: while it runs, the row says **Close LibreOffice, then try again.** If the row says **LibreOffice not found**, the module cannot be installed on this computer.

Once the module is installed, **double-click a pasted graph** in Impress or Draw (on Windows, in Writer too): StokesForge opens on the graph, with its data. The window title reads the graph and the document, for example *Graph1 in Slides.odp*.

- Double-click the same graph again while it is open: StokesForge is not started twice, its window comes to the front. On Wayland the front needs the click you just made in LibreOffice (its GTK 3 interface); with another interface the window only asks for attention.
- <kbd>Ctrl</kbd>+<kbd>S</kbd>, **File ▸ Save** (called **Update in** the name of the document) and the Save button update the document at once, with no question. The document's own Undo brings back the graph as it was. In Impress and Draw, **Edit ▸ Undo** does not name that step: it keeps the name of the previous action, for example *Undo: Insert embedded object*. This is a LibreOffice limitation with every extension; the Undo still restores the graph. In the document the graph keeps its width, and its height follows the proportions you gave it.
- Closing the StokesForge window sends the changes you have not sent, with no question, then closes. If the document does not take them, the window stays and says why; closing it again then asks the usual question about unsaved changes.
- Closing the document sends the last changes and closes StokesForge. If the document is already closed, the window stays: **Save As…** keeps your work.
- Everything in the window goes back into the object: the graphs, workbooks and folders you added. The document keeps showing the graph you opened, and a double-click opens that one again.
- **New Project** and **Open** are greyed out in this window: close it first.

### Notes by system

| System | What to know |
|---|---|
| Linux, Wayland | Copy from the StokesForge window, with the key or the menu. The desktop accepts a copy only from the window that has the focus, right after you act. |
| Linux, X11 | The copy stays available while StokesForge is running and is lost when you close it. A very large format (about 16 MB or more) is left out; the others are still offered. |
| Windows | **Copy Graph** offers the StokesForge object alone while **Editable STF graph** is ticked, as it is at first; once it is unticked, SVG, PNG and PDF as separate clipboard formats. **Copy Graph with Data** offers only the StokesForge object; see [Paste a graph into Word, PowerPoint or Excel](#paste-a-graph-into-word-powerpoint-or-excel-windows). |
| macOS | The same, through the system pasteboard. |

If your system cannot receive the copy, the status bar says so ("This display cannot receive a copied graph") or gives the cause. Export a file instead.

## Copy cells

In a sheet, select cells and use **Copy** in the right-click menu, or press <kbd>Ctrl</kbd>+<kbd>C</kbd>. The cells go to the clipboard as tab-separated text. You can paste them into a spreadsheet program, a text editor or another sheet.

- **Copy with Header** copies the values and the column header.
- **Paste** puts the cells starting from the selected cell.
- **Paste in Place** puts them at the position they were copied from. It needs a copy made in the grid.
- **Paste Transposed** (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd>) puts them with rows and columns swapped, for example a column copied from a spreadsheet as a row.
- If the pasted cells reach past the last column, StokesForge adds the missing columns at the end of the sheet. One <kbd>Ctrl</kbd>+<kbd>Z</kbd> removes them with the pasted values. The status bar tells you how many columns were added, and how many header fields were left out.

StokesForge has no command that writes a sheet to a CSV file. To get your data out, copy the cells and paste them into a spreadsheet program or a text file.

## Copy objects between projects

You can copy workbooks, graphs, notes and folders, and paste them in a folder of the same project or of another project.

1. In the Project Manager, select the objects.
2. Right-click and choose **Copy**, or use **Edit ▸ Selection ▸ Copy**.
3. In the Project Manager of the destination project, select the folder.
4. Right-click the folder and choose **Paste**, or use **Edit ▸ Selection ▸ Paste**.

What to expect:

- A copy keeps its name when the destination folder does not use it; otherwise it gets a new one ("copy 1", "copy 2"…).
- A graph pasted into **another** project brings the data it plots, in a hidden workbook. Choose **Show Data** in the **Graph** menu to open it. If the workbook it plots is copied in the same gesture, the graph plots the pasted workbook and no hidden workbook is added. A graph pasted in the **same** project without its workbook keeps pointing at the original columns.
- Objects copied **together** (several windows selected, then **Copy** and **Paste**, or **Duplicate**) keep each other: the copied graph plots the copied workbook, a formula reads the copied sheet, and a calculation links the copied columns. What is not part of the gesture keeps reading the original.
- A copied **folder** keeps what is inside it together: a graph of the folder plots the workbook copied with it, and a formula reads the copied sheet. What the folder reads from outside stays on the original in the same project; in another project, a formula that reads outside the folder shows `#REF`.
- Analysis calculations travel with the folder or workbook that holds both their data and their results. A calculation that reads data outside what you copied is not carried over, and its columns become ordinary columns.
- To paste a copied folder next to itself, select that folder and choose **Paste**.
- A paste is one step in the history: a single **Undo** removes all the pasted objects.
- If the clipboard does not hold StokesForge objects, the status bar says so.

To make a copy in the same folder, use **Duplicate** instead.
