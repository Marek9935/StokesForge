# The script console

The script console lets you drive StokesForge with Python. You write a script, run it, and the changes appear in your project like any other edit. This page shows how to use the console and how to run a script from a terminal. The functions you can call are listed in [The pyst API](api.md).

## What the console is

The console is a panel at the bottom of the main window, titled **Python Script**. It contains:

- a text box where you type or paste your script;
- the buttons **Run**, **Run File…**, **Run Again** and **Stop**;
- an output area under the buttons.

It is not a line-by-line prompt. You write a whole script, then you run it. The script text stays in the box after the run, so you can edit it and run it again.

The console runs in a Python that StokesForge installs and manages itself, with numpy and scipy included; your system Python is not used. The first time you run a script, the status bar shows "Preparing Python…" while it is set up, then "Running script…". Other packages (matplotlib, pandas…) are not included. The standard library is available.

Scripts reach your project through a module called `pyst`. It is already loaded: you do not need to write `import pyst`. numpy and scipy are not loaded for you; import them as usual:

```python
import numpy as np
```

If you see the message "The Python packages could not be installed", the status bar names a log file with the details; run the script again. If the problem persists, the log file says what uv reported.

## Run a script

1. Click in the text box and type your script.
2. Click **Run**, or press <kbd>Ctrl</kbd>+<kbd>Enter</kbd> (<kbd>Cmd</kbd>+<kbd>Enter</kbd> on macOS).

The status bar shows "Running script…" (on the very first run, "Preparing Python…" comes first) and the output area shows a busy indicator. The window stays responsive while the script runs.

The first run takes a little longer, because Python is prepared and started then (a few seconds; Python comes with StokesForge, so no internet connection is needed). Later runs start at once.

When the script ends:

- the status bar shows "Script finished";
- the grid, the managers and the graphs update with what the script changed;
- the output area shows what the script printed.

A new console contains a short example that reads the first column of **Book1**. Replace it with your own script.

<img src="../images/scripting-console.png" alt="The Python Script console after a run. The text box holds a script that reads columns A and B of the Spectrum sheet of Book1 with pyst.column and prints the maximum. Under the Run and Stop buttons, the Standard output part shows: Maximum: 0.89 at 520.0 nm." width="1000">

### Type several lines

The text box accepts any number of lines. Press <kbd>Enter</kbd> for a new line. <kbd>Ctrl</kbd>+<kbd>Enter</kbd> runs the script instead of adding a line. Indent with spaces, as in any Python file.

```python
a = pyst.resolve("[Book1]Sheet1!A")
values = pyst.column(a)
for i in range(3):
    print(i, values[i])
```

Pasting a script written elsewhere works the same way. The whole text is run as one script.

### Variables are kept between runs

The console keeps its Python variables from one run to the next, as an interactive Python session does. A variable you set in one run is available in the next (they are lost only if the Python process stops, for example after a crash, or when you close the program):

```python
# First run
a = pyst.resolve("[Book1]Sheet1!A")
```

```python
# Second run
print(len(pyst.column(a)))
```

The variables disappear when you close StokesForge. The text in the box is not saved in the project file either: keep the scripts you want to reuse in a file of your own.

There is no input history. To repeat a script, edit the text and run it again.

## See the output

After the run, the output area shows up to three parts:

| Part | Content |
|---|---|
| **Standard output** | What the script printed with `print(...)` |
| **Error output** | What the script wrote to the error stream |
| **Traceback** | The Python error trace, if the script failed |

If the script printed nothing, the area shows "(no output)". Before the first run it shows "Not run yet. Write a script, then click Run".

The output appears when the run ends, not line by line. The output area scrolls when the text is long.

## Stop a script

Click **Stop** to interrupt a running script. The status bar shows "Interrupt requested", then "Script interrupted".

The stop takes effect when the script next calls `pyst`, or at the next Python instruction. A single long numpy calculation on a very large array finishes before the stop is seen. Stop does not end the Python process: your variables are kept. A script that catches every exception in a loop with a bare `except:` and never calls `pyst` cannot be stopped this way.

## Errors

If your script raises an error that it does not catch, the run fails:

- the status bar shows "Script failed. See the console";
- the **Traceback** part of the output area shows the Python trace, with the line that failed.

A failed script leaves your project as it was before the run. Everything that run changed is undone, and your earlier undo history is kept.

If your script catches the error itself (with `try` and `except`), it continues, and its other changes are kept.

A script that is interrupted with **Stop** is rolled back in the same way.

## Run a script file

A script can live in a file, with the modules it imports next to it. To run it:

- choose **File ▸ Run Script File…**, or click **Run File…** in the console, then pick a `.py` or `.pyst` file;
- or drop the file on a StokesForge window. A window asks you to confirm, naming the file and its folder, with **Cancel** selected: click **Run** to run it.

The folder of the file is searched first when the script imports a module, so `import helpers` finds `helpers.py` next to it. A module you edit is read again at the next run. StokesForge writes nothing next to your files (no `__pycache__` folder), and an error in a module shows that module's file and line in the **Traceback**.

The console opens to show the output, and the text in its box is left alone. The file runs as a separate program: it does not see the variables of the console, and the console does not see its variables. It is one undo step, like a run from the box, and **Stop** works.

**Run Again** runs the last file of this session once more, for example after you edit it in your editor. Its tooltip shows the full path. It stays grey until a file has run, and StokesForge forgets the file when you quit. Opening a project never runs a script.

Relative paths keep meaning the folder StokesForge was started from. To read a file next to the script, build its path from the script's own location:

```python
from pathlib import Path
here = Path(__file__).parent
```

Text files opened without an explicit encoding are read as UTF-8, and a script folder may contain accents.

There is no `pip`, and a script cannot add packages: only the modules of this Python, numpy, scipy and the files next to your script can be imported. A package list written at the top of a script file (a `# /// script` block) is ignored in the console; it works for extensions only.

The Python of a script runs in its own process. If a script makes it crash, the changes of that run are undone, the status bar says that Python stopped, and the next run starts a new Python (your variables from before are gone).

**Run only scripts you trust.** A script is a program that runs with your rights: it can change the project and write or delete files on your disk. Ctrl+Z undoes what it did in the project, not what it wrote elsewhere.

## How scripts change the project

Scripts use the same operations as the menus. Every change a script makes is part of your project history.

- All the changes of one run form **one undo step**, named "Run Script". One <kbd>Ctrl</kbd>+<kbd>Z</kbd> (**Edit ▸ Undo Run Script**) removes everything the run created or changed. <kbd>Ctrl</kbd>+<kbd>Y</kbd> redoes it.
- A script that only reads data adds nothing to the history.
- A script can call `pyst.undo()` and `pyst.redo()` itself. See [The pyst API](api.md#undo-and-redo).

While a script runs, you cannot save the project, and **Run** is disabled. Wait for the script to end, or click **Stop**.

If a script has read a column and you edit that column by hand before the script writes it back, the script's write is refused rather than overwriting your edit. The script then fails with an error that says the column changed.

## Collapse, detach and resize the console

The title bar of the console has two buttons:

- **Collapse the panel** shrinks the console to its title bar. The button then reads **Expand the panel**. Running a script, or a file, expands the console again.
- **Detach into a separate window** moves the console into its own window. The button then reads **Reattach to the main window**.

Drag the top edge of the panel to change its height.

## Run a script from a terminal

You can run a script without opening the window, with the `stokesforge-cli` program. This is useful for batch work on a server or for repeating the same processing on many files.

The Windows installer and the Linux archive do not include `stokesforge-cli` yet. You get it by building StokesForge from its source code.

```sh
stokesforge-cli run --project data.stf --out result.stf process.pyst
```

| Argument | Meaning |
|---|---|
| `process.pyst` | The script file. Required. The extension does not matter. |
| `--project data.stf` | A project to start from. Without it, the script starts with an empty project. |
| `--out result.stf` | Where to save the project when the script succeeds. Without it, nothing is saved. |

The script runs the same way as in the console, with `pyst` already loaded, except that it starts from a fresh set of variables and that the folder of the script file is importable: a module placed next to the script (`helper.py`) can be imported with `import helper`, whatever the folder you ran the command from. Relative paths still start from the folder you ran the command in; use `Path(__file__).parent` to find files next to the script.

`exit()` or `exit(0)` ends the script normally and keeps its changes. `exit(2)` or `exit("message")` is an error, like an exception: the changes are undone and the `--out` file is not written. The same holds in the console.

- What the script prints goes to the terminal, on the standard output and the error output.
- If the script fails, the full Python trace is printed and the program ends with a non-zero code. The `--out` file is not written.
- If the script succeeds and you gave `--out`, the program saves the project and prints "saved" followed by the path.
- If the script is interrupted, the program ends with the message "script interrupted" and does not save.

In a terminal run there is no current project file. In your script, call `pyst.save_as(path)` to save, or use `--out`. `pyst.save()` does not work there, because it needs an existing path.

### Example: process a project and save it

Write the script to a file, `normalise.pyst`:

```python
import numpy as np

y = pyst.resolve("[Book1]Sheet1!B")
data = pyst.column(y)
print("maximum:", np.nanmax(data))
pyst.set_column(y, data / np.nanmax(data))
```

Run it on a project:

```sh
stokesforge-cli run --project spectra.stf --out spectra-normalised.stf normalise.pyst
```

The same `stokesforge-cli` program can also import instrument files without a window. Run `stokesforge-cli --help` to see all its commands.

## Where to go next

- [The pyst API](api.md) lists every function a script can call, with examples.
