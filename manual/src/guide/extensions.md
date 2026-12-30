# Extensions

An extension is a small Python file that adds a tool to StokesForge: it reads a few columns, computes something from settings you move, and shows the result in a graph. The settings sit in a small panel next to the data, with sliders, number fields, lists and buttons that the extension itself declares. A phase correction, a baseline or a smoothing can all be written as extensions.

An extension runs in a program of its own, on this computer, with your access rights. StokesForge asks before it opens a file for the first time.

## Open an extension

Choose **Extensions** in the menu bar. The menu lists the Python files of the extensions folder, then **Open File…** and **Open Extensions Folder**.

- Click the name of an extension to open it.
- **Open File…** opens an extension from any folder.
- **Open Extensions Folder** opens the folder in your file manager, and creates it if it is missing. Put your extensions there.

When the folder holds no Python file, the menu shows **No extensions**, greyed out; the tooltip says where to put the files.

The first time you open a file, StokesForge asks "Open Extension": the file is a Python file that runs on this computer. Click **Open** only if you trust where it comes from. When the file lists packages in its header (see below), the question adds a line "It installs:" followed by their names. The question is not asked again for that file. If you opened the extension while columns or whole rows were selected in a worksheet, they become its data.

Opening the same file twice brings its window to the front.

## Python environments

Each extension runs in a Python that StokesForge sets up from the packages its file lists in its header. Choose **Extensions ▸ Python Environments…**, or **File ▸ Preferences** and the **Python** tab, to see them. The tab has one row per extension you have opened or put in the extensions folder:

- the file name (the tooltip shows its full path);
- the Python it uses: "StokesForge Python 3.12" for the Python that comes with StokesForge, a version such as "Python 3.13.18" for a Python set up for that file, or the path of a Python you chose;
- its packages, and the **Space** column: the room that removing its environment alone would give back ("—" when it shares the one that comes with StokesForge). Environments share some files; a file that another environment also uses stays, so it is not counted here, and an environment that shares most of its files with another shows only a few MB;
- **Choose…**, which runs this extension in a Python you installed yourself instead (version 3.11 or later, with numpy; you look after its packages). If that Python cannot run extensions, the row says so. **Reset** appears once you chose one and goes back to the Python StokesForge sets up.

A file that was moved or deleted shows "File missing".

At the bottom, "Unused" counts the environments that no extension file uses any more, with the space that **Remove Unused** gives back: the same figure the message after the click reports. **Remove Unused** deletes them and cleans the download cache; it asks nothing, because anything an extension needs is set up again, with the network, the next time you open it. The Python that comes with StokesForge and the one of the script console are never removed, nor those of the extensions you have open. The buttons stay greyed while the work runs.

StokesForge also cleans up by itself: when it starts, an extension file that has been missing for 30 days in a row loses the packages only it used. If the file comes back before that, nothing is removed.

## The panel

The panel opens as a free window in the main window. It has:

- the **Data** row, which says which columns the extension works on, and **Use Selection**, which takes the columns, or the whole rows (see [Work on a row](#work-on-a-row)), you selected in the worksheet (an extension with several **Data** rows takes them in order);
- the controls of the extension: sliders with their number field beside them, number fields, lists and static texts;
- at the bottom, the buttons of the extension on the left and a status on the right: **Ready**, **Computing…**, or **Data changed** in orange when the data moved under the panel.

### Move a slider

Drag a slider: the curve in the graph follows while you drag, and **nothing is written** to the project. When you let go, the result is written once: one entry in the history, one **Ctrl+Z** to take it back. Type a value in the number field beside the slider and press **Enter**, or **Tab**: it is written at once, also as one entry. With the keyboard, the arrows of the slider or of the field move the value step by step and the result is written once, when you leave the control. **Esc** during a drag puts the value back and writes nothing.

A button of the extension writes once too. A button that is declared to rescale also brings the graph to the result.

### When something goes wrong

- **Update** appears when the data changed. It runs the extension again on the new data.
- **Stop** appears when a computation lasts long. The extension ends and the sliders go back to the last written values.
- **Restart** appears after the extension stopped or crashed; the data and the settings stay.
- A red status says the extension reported an error; **Open Log** opens its log file.

If you edited a result column by hand, the next write asks "Result Edited": **Overwrite** the column, write in a **New Column**, or **Cancel** (the sliders go back to the last written values). When two extensions ask at the same time, the questions come one after the other.

### Saving and opening again

The settings of an extension are kept with the data it read: save the project, open it again, open the extension on the same column, and the sliders are where you left them. **Attach to Graph** takes the data the result was computed from, never the result itself. The first write after that puts its result in place of the result curve already in the graph (that one is hidden, its column stays); **Ctrl+Z** puts both back.

### Work on a row

A row can be plotted, but to compute on it, it is transposed first: an extension always works on a column. Curves plotted from rows are listed first in the **Data** list, and you can also select whole rows by their numbers. What happens then depends on the extension.

- **The extension asks for the transposition.** As soon as you pick the curve of a row, StokesForge puts the row in a column of the transposed sheet (for example `Sheet1ᵀ`, see [Linked sheets](projects-and-workbooks.md#linked-sheets)). In the graph, the same curve, with the same style, now plots that column, and the extension works on it. One **Ctrl+Z** takes the transposition back. With selected rows and **Use Selection**, the same happens, without a graph. As for an analysis, only the columns with the role **Y** are read, each needs an x' value (unless none has one) and none may hold text. A column with an x' value but another role is refused too, because the row would lose its point. If a column does not fit, the panel names the column, and you can pick another curve.
- **The extension does not.** Nothing changes, and the panel says to transpose the row first.

To transpose a row by hand, select its cells in the **Y** columns, copy them (<kbd>Ctrl</kbd>+<kbd>C</kbd>), click the first cell of an empty column and choose **Paste Transposed** (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd>). Then plot that column, or select it and press **Use Selection**.

**Attach to Graph** never picks a row by itself.

### One result per curve

Pick another curve and move a slider: it gets its own result, and the curves you already worked on stay in the **Data** list. An extension can instead keep a single result, which the next curve replaces: the curve it had replaced is then shown again.

### Two extensions on one column

Each extension writes its own result column. **Ctrl+Z** undoes the latest write, whichever extension made it, and puts back only that extension's column and sliders. If one extension reads the result of another and the other writes again, the first says "Data changed" and waits for **Update**.

## Attach the panel to a graph

Click **Attach to Graph** to move the panel to the right side of the active graph, in a band inside the graph window. It works in floating, maximised and detached graphs. The **Data** row then lists the curves of the graph when there are several: pick the one to work on. The list also shows when the only curve to pick is a row. Several extensions attached to one graph stack in the same band. The band is hidden while the Page Layout Mode is on. Click **Detach** to make the panel a free window again, or close it with its cross.

**Attach to Graph** is greyed out, with its reason, when no graph is open.

If the graph is closed, or another project is opened, the panel becomes a free window.

## Write an extension

An extension is one Python file. The module `stokesforge_extension` gives you `ui(...)`, which declares the panel, and `@tool`, which marks the function it runs. This one multiplies a curve by a factor chosen with a slider:

```python
from stokesforge_extension import Result, button, slider, tool, ui

ui(
    title="Scale",
    inputs=[("y", "Curve")],
    widgets=[
        slider("factor", "Factor", min=0, max=10, default=2),
        button("apply", "Apply", rescale=True),
    ],
)


@tool
def scale(settings, y):
    return Result({"scaled": y * settings["factor"]}, notes=settings)
```

1. Save it as `scale.py`.
2. Choose **Extensions ▸ Open File…** and pick the file.
3. Select a column in a worksheet and click **Use Selection**, or click **Attach to Graph**: the panel then takes a curve of the graph, and **Data** lists the curves when there are several.
4. Move the slider or click **Apply**: a new column holds the result.

The function receives the settings and then one read-only numpy array per curve listed in `inputs`. It returns an array, or a `Result` to name the output column and to keep the settings as notes.

The other widgets (`number`, `choice`, `text`) and every option are described at the top of the [module file](https://gitlab.com/askrzypczak/stokesforge/-/blob/main/crates/stokesforge-extensions/python/stokesforge_extension/__init__.py). The [developer documentation](https://gitlab.com/askrzypczak/stokesforge/-/blob/main/docs/python-and-scripting.md) explains how extensions work inside StokesForge.

### Results when the curve changes

`ui(…, keep_results=True)` is the default: each curve the user works on keeps its own result. With `keep_results=False` the panel has one result, which the next curve replaces; the curve it had replaced is shown again.

### Rows

A row can be plotted; to compute on it, it is transposed first. Your function never receives a row. If it makes sense for your extension to work on one, ask StokesForge to transpose it:

```python
ui(title="Gain", inputs=["y"], widgets=[...], transpose_rows=True)
```

The user picks the curve of a row, StokesForge transposes it, and your function receives the new column like any other. There is nothing else to write. Without `transpose_rows=True` (the default), a row is never sent to you: the panel tells the user to transpose it by hand.

### Declare what the extension needs

An extension runs in a Python that StokesForge installs and manages for itself, never in the Python of your system. If your file needs a package, list it at the top of the file in a comment block (this is the standard "inline script metadata" of Python, PEP 723):

```python
# /// script
# requires-python = ">=3.12"
# dependencies = ["scipy", "lmfit"]
# ///
from stokesforge_extension import tool
import numpy as np


@tool
def smooth(settings, y):
    ...
```

- Without such a block, the extension gets numpy and scipy. With a block, numpy is always added: StokesForge needs it.
- `requires-python` says which Python versions are accepted; leave it out for `>=3.12`.
- Write the block as it is shown: the lines start with `# `, the first is exactly `# /// script` and the last is `# ///`. A file with two blocks, or a block that is never closed, does not start.
- The first time an extension is opened (or after you change its list), StokesForge prepares its Python. Python, numpy and scipy come with StokesForge, so an extension that needs nothing else starts in a few seconds without an internet connection. A package named in the header of the extension, other than numpy and scipy, is downloaded once, which needs an internet connection and can take a few minutes. The panel shows **Preparing Python…** meanwhile, then **Starting…** for a moment. The next openings are immediate.
- If the download fails (no connection, a package name that does not exist), the panel turns red and says "The Python packages could not be installed"; **Open Log** shows what the installer said. An extension that crashes later says "The extension stopped" instead.
