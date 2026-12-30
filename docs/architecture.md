# Architecture

The workspace crates, one direction of dependency, and no optional feature
(since #639 there is no `python` feature and no Python in the application
process). This page gives the map; the detail of each tier is in
its own page.

## The graph, from bottom to top

Arrow = "depends on" (`Cargo.toml` manifests, checked with
`cargo metadata --no-deps --format-version 1 --offline`).

```text
stokesforge-id            NodeId only, zero dependencies
   ↑
stokesforge-analysis      pure computation (baselines, integrals, fits, peaks,
                          deconvolution): f64 in and out, no stokesforge
                          dependency — read by core, commands,
                          persistence, session, script and app
   ↑
stokesforge-plot          PlotSpec: what to plot, without knowing how
   ↑
stokesforge-core          project tree, columns, resolution of a spec
   ↑            ↑            ↑
stokesforge-commands  stokesforge-persistence  stokesforge-render ← stokesforge-render-svg
(core, plot)     (core, plot, import)  (core, plot)     (core, plot, render)
   ↑       ↑
stokesforge-session       the actor: the session's &mut Project
(commands, persistence, core)
   ↑            ↑
stokesforge-script   stokesforge-render-egui (core, plot, render, session, ui-memory)
(analysis, commands, core, extensions, import, importer, plot, render-svg, session)

stokesforge-ui-memory (egui only, no workspace dependency) — a leaf below the screen backend (render-egui) and the UI crates: the typed door to egui memory
               (#702) and drag payload (#728): `Slot`, `Mailbox`, `PassLocal`, `DragPayload`; the only
               crate allowed to touch the `IdTypeMap` and egui's drag payload functions (clippy `disallowed-methods`, root `clippy.toml`)

stokesforge-extensions (id, session) — the process of an extension (#616) and of
               the script runner (#639): framed protocol over the child's
               stdin/stdout, launcher, uv-managed environment, host threads,
               mailbox, the client that writes a result through the session.
               No Python linked, no UI; read by script and app-state

stokesforge-cli    (core, commands, import, importer, persistence)
               import: a fresh `Project` built directly, then `.stf`
               run: script, extensions, session; same actor as the console
stokesforge-import (no stokesforge dependency) — reading instrument files;
               read by persistence: the mirror of the recipe in the `.stf` (S2, #323)
stokesforge-importer (core, import) — plan of sheets and model columns, without
               commands: shared by the application, the CLI and the scripts
stokesforge-clipboard (no stokesforge dependency) — multi-format offer to the
               system clipboard (SVG, PNG, PDF), one backend per display server
stokesforge-app-state (analysis, commands, core, import, importer, persistence, plot,
               render, render-svg, session, script) — the state of
               the application WITHOUT an interface: AppState, selection, preferences,
               analysis forms, texts (Fluent) and errors put into sentences
stokesforge-widgets (app-state, core, plot, render-egui, ui-memory; egui, no eframe/winit; dev:
               analysis, render, ui-testkit) — the widget kit (#669): theme, fields,
               lists, tabs, icons, the registry of keys; never the shell
stokesforge-shared-pieces (app-state, widgets, analysis, core, plot, render, render-egui, ui-memory; egui, no
               eframe/winit; dev: ui-testkit) — the pieces two surfaces draw (#670): the
               theme picker, the object drag, the legend template field, the formula help,
               the table of computed values (#672), the Analysis menu (#700)
stokesforge-graph-properties (app-state, widgets, shared-pieces, core, plot, render,
               render-egui, session for `Revision` only, ui-memory; egui, no eframe/winit; dev:
               ui-testkit, egui_kittest) — the Graph Properties panel (#670): its tabs,
               pages and editors, the body of the column note window
stokesforge-analysis-forms (app-state, widgets, shared-pieces, analysis, core, plot,
               render, render-egui, ui-memory; egui, no eframe/winit; dev: ui-testkit) — the body of
               the Analysis window (#672): settings forms, live preview, values and warnings
stokesforge-import-wizard (app-state, widgets, import, ui-memory; egui, no eframe/winit; dev:
               ui-testkit, core, session) — the body of the Import window and of the
               Origin chooser (#671): the one-screen import grid and the To:/Folder: menus
stokesforge-grid (app-state, widgets, shared-pieces, core, plot, ui-memory; egui, egui_extras, no
               eframe/winit; dev: ui-testkit, session, render-egui) — the worksheet grid (#700):
               cells, header, menus, mirrored scroll bars, pick layer, Send to Graph
stokesforge-ui-testkit (core, render-egui, widgets) — test helpers, a
               dev-dependency only (egui and core types in and out)
stokesforge-app    (app-state, widgets, ui-memory, shared-pieces, graph-properties, analysis-forms, import-wizard, grid, analysis, clipboard, commands, core, extensions, import,
               plot, render, render-egui, render-svg, session) — the
               eframe shell: paints the state, turns keyboard and mouse into actions
stokesforge-logo-gen (no stokesforge dependency; resvg, image) — release tool:
               rasterises the icon SVG into PNG and .ico files (#388)
stokesforge-ole    (no stokesforge dependency; `windows` on Windows only) — the COM
               server Word and PowerPoint start at a double-click on a graph (#579)
```

`stokesforge-robustness` stands apart: it depends on the foundation, and
contains no production code ([`tests.md`](tests.md)). `stokesforge-arch-guard`
is a test tool: the shared reading of manifests for the dependency
guards.

## What each crate holds

| Crate | Role | Page |
|---|---|---|
| `stokesforge-id` | `NodeId`, and nothing else | [model](data-model.md) |
| `stokesforge-analysis` | pure mathematical processing (#181): baselines, correction by reference, integrals, fits, peaks, deconvolution; `f64` where `NaN` means "empty", results with stable keys; transcendental functions through `libm`, same bits on all platforms (#332); no UI, no Python, no other workspace crate | [model](data-model.md) |
| `stokesforge-plot` | `PlotSpec`: the description of a graph, neutral toward the renderer, and the built-in graph theme catalogue (`builtin_themes`, shared with scripts, #546) | [model](data-model.md) |
| `stokesforge-core` | `Project` / `Tree` / `Node` / `Column`, plus `resolve` (spec → data) and `compose` (columns → series of a graph, #257: X/Y pairing, palette by rank, layers; reading of the `PlotSpec`; no sentence, no mutation) | [model](data-model.md) |
| `stokesforge-commands` | the commands, the hybrid undo stack, the macros | [commands](commands-and-history.md) |
| `stokesforge-persistence` | `save`/`load`, transport schema, `.stf` format | [persistence](persistence.md) |
| `stokesforge-session` | the actor, the `Snapshot`s, the `revision` | [session](session.md) |
| `stokesforge-import` | reading of instrument files (CSV/TXT/ASC, JCAMP-DX), the detector (`sniff`, `instrument`, `jcamp`, `thousands`, `props`), recipes, templates with conditions (`templates`, `recipe_for_file`), preview; independent of core/UI | [application](application/project-and-import.md) |
| `stokesforge-render` | text measurement, Plotters pipeline, **all the rendering** | [rendering](rendering.md) |
| `stokesforge-render-egui` | screen backend (`DrawingBackend` → `egui::Shape`), shape cache, reading of egui inputs (wheel, drag), feathering; the computation of zoom/pan and of the nearest point is in `stokesforge-render` (#262) | [rendering](rendering.md) |
| `stokesforge-render-svg` | SVG export, and PDF and PNG on top of it; the application of a graph theme to a spec (`themed_spec`, placement switch and missing layers, #546) | [rendering](rendering.md) |
| `stokesforge-extensions` | runs a Python extension as a **separate process** (#616): framed protocol (`frame`, `message`, `handshake`) over the child's stdin and stdout, `launch` (the one place a process starts), `environment` (the uv-managed Python, shared by extensions and scripts), `host` (reader and writer threads, mailbox, status, stop), `child` (the Rust half of the child), `client` (a result becomes one `apply_extension_write`, with the retry rules); no Python, no UI, nothing on the wire names a project node. Guarded by `tests/no_ui_dependency.rs` | [python](python-and-scripting.md) |
| `stokesforge-script` | the host side of the script runner (#639): the engine thread, the Rust logic of every `pyst` operation, the messages (`wire`), and the Python half (`python/pyst/`, embedded and written to disk); no Python in the process | [python](python-and-scripting.md) |
| `stokesforge-app-state` | the application state **without egui** (#263): `AppState` and its `Action`s, selection, preferences, analysis forms, Object Manager, interface text (`tr!`, Fluent catalogs `en`/`fr`) and errors turned into sentences; testable without a window (`tests/shell.rs`). No `egui`, no `eframe`, no `winit`, no `wgpu`: the compiler holds the boundary | [application](application/state-and-console.md) |
| `stokesforge-ui-memory` | typed access to egui's per-context memory (#702), used by the screen backend (`stokesforge-render-egui`) and the UI crates: a private unit type per entry implements `Key`, and `Slot` (per-`Id` state), `Mailbox` (a value read within a number of passes) and `PassLocal` (a value valid in one pass) store it under a wrapper whose `TypeId` is the key's, so no other crate can name the entry; egui's own state is reached only through named functions, one per egui type and gesture (`forget_scroll_areas`, `set_panel_state`); egui's one drag payload is reached through `DragPayload::<T>` (#728; the type is written at every call, the guards read it there). The only crate allowed to call the `IdTypeMap` methods and egui's drag payload functions (`DragAndDrop::*`, `dnd_*`): the root `clippy.toml` (`disallowed-methods`) refuses them elsewhere, and a crate not migrated yet (none since #715: every crate is migrated) carries `#![allow(clippy::disallowed_methods)]` at its root, listed in `UNMIGRATED_MEMORY_CRATES` (`stokesforge-arch-guard/tests/memory_allow.rs`). Egui only. Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 on its `pub` items | [application](application/shell-and-code.md) |
| `stokesforge-widgets` | the widget kit (#668, #669): `theme`, `icons` (with `assets/icons/`), `keys` (registry of keys), `cursors`, `form`, `number_field`, `slider_field`, `font_list`, `color_picker`, `field_state`, `tab_strip`, `list_row`, `reorder_list`, `inplace_edit`, `menu_sections`…; egui only (no eframe, no winit), never `stokesforge-app`: Cargo refuses the cycle. Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 on its `pub` items (`stokesforge-app/tests/guards.rs`) | [application](application/shell-and-code.md) |
| `stokesforge-shared-pieces` | the pieces two surfaces draw (#670): `theme_picker` (Graph Properties' Theme page and the Apply Theme window), `object_dnd` (Object Manager and series window), `legend_template` (legend Template field of Graph Properties and the Preferences, the Typst formula help), `result_table` (the table of computed values, drawn by the Analysis window, the Results pane and the column results window, #672), `analysis_menu` (the Analysis menu: the menu bar, the right-click of a column and that of a curve, #700); egui only, between the widget kit and the shell, never `stokesforge-app`. Reads no egui memory of another side, and keeps no egui-memory key except the theme picker's fold state (guard `no_egui_memory_key_lives_in_a_shared_piece`; the drag state of `object_dnd` is a slot the shell lends, #698; every `pub fn` that reaches memory is listed by `every_memory_door_of_a_panel_crate_is_listed`). Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 on its `pub` items | [application](application/shell-and-code.md) |
| `stokesforge-graph-properties` | the Graph Properties panel (#670): `plot_settings` (the tree at the left, the pages and editors per family, the formula fields, the body of the column note window), `curve_settings` (Series page), `color_bar_settings` (Color bar page), `theme_manager` (Theme page). Public surface: the two entry functions `plot_settings_contents` and `column_metadata_contents` and the types they take and return (`BodyInputs`, `PanelBounds`, `BodyOutcome`). The shell owns the modal window and exchanges with the panel through parameters and returns only; no egui memory key is shared with it (`no_egui_memory_key_is_shared_with_a_panel_crate`), and no panel crate depends on another (`no_panel_crate_depends_on_another_panel`). Its own state between frames (formula help preference, the two axis flags, the memo of the size layout, the controls height of the Theme page, the gradient editor and the group name being typed) goes through `stokesforge-ui-memory` under private keys (#715). Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 | [application](application/shell-and-code.md) |
| `stokesforge-analysis-forms` | the body of the Analysis window (#672): `analysis_body` (entry `analysis_contents`, the types `BodyInputs` and `BodyOutcome`, the values zone and the warning sentences), `analysis_forms` (the settings of every family), `analysis_preview` (the hand-painted preview and its background calculations). The shell owns the modal window (title, footer, Accept and Cancel), reads the auto margins the graph published and hands them in, and takes back whether the preview failed and the pick request; no egui memory key is shared with it (it keeps its own state in private `Key` types of `stokesforge-ui-memory`, #714), and no panel crate depends on another. Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 | [application](application/shell-and-code.md) |
| `stokesforge-import-wizard` | the body of the Import window and of the Origin chooser (#671): `import_body` (entries `escape_first`, `import_contents`, `import_footer_buttons` and `apply_requests`, the types `ImportRequests` and `ImportClose`; the file grid and its panels under it) and `origin_body` (entry `origin_import_contents`); the To: / Folder: menus both screens share are private (`import_to`). The shell owns the two modal windows (title, footer, Check All / None, Cancel, Import, the template windows) and calls the entries in a fixed order; no egui memory key is shared with it (it keeps its own state in private `Key` types of `stokesforge-ui-memory`, #716), and no panel crate depends on another. Guarded by `tests/dependencies.rs` (allow list) and by the cap A5 | [application](application/shell-and-code.md) |
| `stokesforge-grid` | the worksheet grid (#700): `grid` (entry `grid_area`: the scroll area, the follow of the keyboard cursor and the two mirrored bars; the contract types `GridInputs`, `GraphTarget`, `GridStrips`; the Plot, Columns and Reset menus the Workbook menu wraps; `keyboard_focus_outside_grid`), `send_to_graph` (the "Send to" entries over the open graphs the shell hands in); the "?" icon of the formula cell and the pick layer are private. The workbook around it (tab strip, Results pane, transpose band, the inputs record) stays in `app/workbook.rs`: the shell fills `GridInputs` right before the call and notes the refusal the call returns. Every memory entry of the grid goes through `stokesforge-ui-memory` slots under key types private to the crate (#713, no allow line left). Four keys stay the grid's own, reached through counted `pub` functions (the focus owner, the gutter width, the per-workbook header-row choice, the "horizontal bar reserved" flag); column and row drag to a graph travels through egui drag and drop. No system clipboard (`arboard`): the shell hands the text in. Guarded by `tests/dependencies.rs` (allow list), by the cap A5 and by the panel guards (Cargo and `no_egui_memory_key_is_shared_with_a_panel_crate`) | [application](application/grid.md) |
| `stokesforge-ui-testkit` | test helpers shared by the UI crates (`context`, `frame_of`, `image`, `texts`, `click`…): dev-dependency only, egui and core types in and out, never a kit type | [tests](tests.md) |
| `stokesforge-app` | the eframe UI shell (test bench): windows, menus, the workbook around the grid, copy of the figure to the clipboard; paints the state of `stokesforge-app-state` with the kit. With the state, the kit, the shared pieces and the panel crates (each carries an `i18n.toml` pointing at the state's catalog), the crates that translate the interface (Fluent: `i18n-embed`, `i18n-embed-fl`, `rust-embed`, `fluent-syntax`) | [application](application/shell-and-code.md) |
| `stokesforge-cli` | import and Python scripts without an interface (the script runner, like the console) | [application](application/state-and-console.md) |
| `stokesforge-importer` | from the result of `stokesforge-import` to the columns of the model (sheet plan, column construction) — no commands, no interface, shared by the application, the CLI and the scripts | [application](application/project-and-import.md) |
| `stokesforge-clipboard` | offers the same content to the system clipboard under several MIME types (the figure of a graph: SVG, PNG, PDF); Wayland, X11, Windows, macOS; independent of the rest of the workspace | [application](application/graph.md) |
| `stokesforge-robustness` | 23 test batteries at the limits, 2 out-of-process probes | [tests](tests.md) |
| `stokesforge-arch-guard` | shared reading of the `Cargo.toml` files for the dependency guards (dev-dependency) | [tests](tests.md) |
| `stokesforge-ole` | Windows COM server of the embedded graph (#579, lot L1): `IOleObject`, `IDataObject`, `IPersistStorage` of the class frozen in `persistence.md` § OLE object; starts `stokesforge-app --edit-object` on the envelope of the object, one process per object, and puts every update back into the document through `SaveObject`. The neutral part (`link`: the caller side of the file transport, `extent`, `picture`, `ids`) compiles and is tested everywhere; the COM part is Windows only (`windows` crate), elsewhere the binary says so and exits with 1. Depends on no workspace crate (`stokesforge-persistence` is a dev-dependency that keeps the frozen identity equal); never linked into the application | [persistence](persistence.md#ole-object-610) |
| `stokesforge-logo-gen` | release tool (#388): checks the framing of the two icon SVG (transparent margin, centred on the visual weight across, no tile, no `feDisplacementMap`/`feImage`) and writes the PNG trees (16 to 512 px) and the two `.ico`; reproducible bytes; depends on no workspace crate, never linked into the application | [application](application/shell-and-code.md) |

## The server thread (#475)

One background thread (`stokesforge-server`, `stokesforge-app/src/app/server.rs`) owns the
follow-up of the work that does not depend on painting: autosave, the end of a script run,
the end of a recalculation, the progress of an import. It shares **one** `AppState` with the
interface through one lock (`parking_lot::Mutex`, owned guard `AppSlot` over the whole `StokesForgeApp`): the interface
holds the guard during a pass (`logic`, `ui`, `on_exit`) and gives it back after, the thread
only `try_lock`s between two passes (busy: again in 10 ms). The tick itself is pure
(`AppState::server_tick(now)` in `stokesforge-app-state/src/state/server.rs`, injected clock);
the blocking autosave write runs with the lock released. Windows are woken by one function
(`wake()`: the root and every OPEN window, never a closed one, except the window that
painted), only when something they show changed. Applying a finished import
stays in the paint pass. Step 2 (L0, L1): the windows are published after the guard is
released, and the **detached graph** locks the application itself
(`lock_app_from_viewport`), paints from the shared state and applies its actions in its
own pass (`app/detached_graph.rs`); so does the **detached workbook** (L2,
`app/detached_book.rs`): no fork of the state, one cell entry in the application, and a
sender identity per detached window swapped into the state for its paint (#21). So do the
three **panels** (L3, `app/detached_panel.rs`): the Project Manager, the Object Manager and
the console are painted from the shared state with the function of the docked panel, and
no copy or request queue is left between a window and the application. A covered root, which gets no frame callback on native Wayland, delays nothing: the winit frame-starvation patch of #457 was removed in L5 (only the #72 drop patch remains in `vendor/winit`).
Rules and tests: `.claude/rules/app.md` and the rule files `app-state.md`, `app-server.md`, `app-ui.md`, `docs/application/shell-and-code.md`, `docs/tests.md`.

## The three separation lines

The split is not decorative; each of these three boundaries is
**checked by a test** and not by review.

1. **No UI dependency below `stokesforge-session`, nor in the application
   state.** `stokesforge-analysis`, `stokesforge-core`,
   `stokesforge-plot`, `stokesforge-commands`, `stokesforge-persistence`, `stokesforge-session`,
   `stokesforge-script`, `stokesforge-import`, `stokesforge-importer`, `stokesforge-clipboard` and
   `stokesforge-app-state` (#263: the application state, without egui; the allowlist
   there refuses `winit` and `stokesforge-clipboard`, which pulls it in) each carry a
   `tests/no_ui_dependency.rs`: an allowlist of dependencies, which forces
   a conscious decision for every new edge instead of relying on
   review. The reading of the manifest is shared (`stokesforge-arch-guard`):
   normal, build, conditional (`[target.…]`) and renamed dependencies
   (`package = …`, judged by their real name) count; `dev-dependencies`
   do not. `stokesforge-render` has its own `tests/no_ui_dependency.rs`, which relies on the
   same reading.
2. **The `PlotSpec` knows no renderer.** `stokesforge-plot` depends
   only on `stokesforge-id`: no `plotters`, no `egui`, no `typst`, not even
   `serde`. This is why changing the renderer does not touch the
   description of graphs.
3. **A plotting feature never goes into a single backend.** It
   goes into `stokesforge-render`, generic over `DrawingBackend`. The two backends
   differ only in how they put pixels down. The only living exception
   is `stokesforge-render-egui::feathering`, and it is justified where
   it lives: tessellation exists only for the screen.

The detail of these rules and of what holds them: [`invariants.md`](invariants.md).

## A Cargo cycle avoided, and the trace it left

`stokesforge-id` exists for a single reason, and it explains a visible oddity
of the graph. Making `NodeKind::Graph` carry a `stokesforge_plot::PlotSpec`
creates the edge `stokesforge-core → stokesforge-plot`; `stokesforge-plot` already depended on
the whole of `stokesforge-core`, for the `NodeId` type alone. The two edges together
are a cycle that Cargo refuses (*cyclic package dependency* — checked, not
assumed).

`NodeId` was therefore moved down into a minimal crate with no dependency, below
both. `stokesforge-core` re-exports it unchanged (`pub use stokesforge_id::NodeId`):
no caller of `stokesforge_core::NodeId` had to change. The full reasoning
is at the top of `crates/stokesforge-id/src/lib.rs`.

## Features

**No feature is outside `default`.** The `python` feature (PyO3, an embedded
CPython, `PYO3_CONFIG_FILE`, `vendor/python/`) was removed by #639: the
console, the script files and `stokesforge-cli run` run in a separate Python
process prepared by StokesForge's uv, so `cargo build --workspace` and
`cargo test --workspace` compile and test everything. Tests that need a Python
use a prepared test interpreter (`scripts/python-env.sh`, `scripts/python-test.sh`;
[`tests.md`](tests.md)). An architecture test (invariant 9) refuses pyo3 and
numpy in the workspace resolution.

**Typst is not a feature.** Since issue #29, `typst`, `typst-layout`,
`typst-render` and `typst-svg` (all `=0.15.1`) are hard dependencies of
`stokesforge-render`, `stokesforge-render-egui` and `stokesforge-render-svg`, always
compiled: `cargo build` and `cargo test --workspace` cover them. What
remains optional is the **execution path** of a backend (formulas through Typst
or in plain text), detailed in [`rendering.md`](rendering.md#typst-r8).

## Where the binaries are

| Binary | Crate | What it is for |
|---|---|---|
| `stokesforge-app` | `stokesforge-app` | the window — `stokesforge-app [chemin]` (extensions and scripts run in separate Python processes, #616, #638, #639) |
| `stokesforge-fake-extension` | `stokesforge-extensions` | a fake extension process for the host's tests (#616), never shipped |
| `stokesforge-cli` | `stokesforge-cli` | `import`: instruments → `.stf`, new project without a session; `recipes`; `run`: script through a session without a window |
| `stokesforge-logo-gen` | `stokesforge-logo-gen` | `--icon --project --out`: the icon files of a release (#388), run by `scripts/logo-dist.sh` |
| `stokesforge-ole` | `stokesforge-ole` | Windows only: the COM local server started with `-Embedding` by Word or PowerPoint (#579); registered by the installer, never run by hand |
| `stokesforge-alloc-probe`, `stokesforge-stack-probe` | `stokesforge-robustness` | two out-of-process probes (allocation failure, stack overflow) |

The `scripts/*.sh` at the root assemble and rerun the distributions
(`dist/`) in a clean environment.

**Glibc floor (#389).** The Linux archive needs a glibc at least as recent as its build machine: `release-linux` builds on the `ubuntu-22.04` runner (glibc 2.35) and `scripts/glibc-floor.sh` checks every ELF file of `dist/stokesforge-app` against the floor of `scripts/glibc-floor.env`.

**Release (#333).** `scripts/release-linux.sh` packages `dist/stokesforge-app`
(already proven by `app-dist.sh`) as `StokesForge-<version>-linux-x86_64.tar.gz`,
adding `scripts/install-linux.sh` as `install.sh` (per-user or `--system`
installer, #387; its version comes from `stokesforge-app --version`, and it
never removes the `recovery` folder that lives in the same data directory);
`scripts/release-notes.sh` checks that a `vX.Y.Z` tag matches the versions of the
crates (alignment by `scripts/versions-aligned.sh`, also run on every push by `fmt`: crates, internal dependencies, `Cargo.lock`, format witness; refusal of a tag outside `main` or not increasing by `scripts/release-tag-on-main.sh` and `scripts/release-tag-increasing.sh`) and a section of `CHANGELOG.md`, and prints the notes;
`scripts/release-upload.sh linux|rpm|deb|windows` uploads the archive or the installer to
the GitLab package registry; `scripts/release-publish.sh` creates the GitLab
release, which links the two. Linux and Windows are built on GitHub
(hosted runners), and everything is published on GitLab (the release is created by the GitHub `publier` job): [`v1-criteria.md`](v1-criteria.md).

**Linux packages (#390).** `scripts/release-linux-packages.sh` packs the same assembled
folder (without `install.sh`) into `StokesForge-<version>-linux-x86_64.rpm` and
`.deb` with one configuration, `scripts/nfpm.yaml`, run by nfpm (pinned with its
checksum in `scripts/linux-packages.env`; installed by `scripts/nfpm-install.sh`;
a build tool, not shipped, not a Cargo dependency). Layout: the whole folder in
`/opt/stokesforge/` (owned by the package, which is what `install.sh --system`
looks at to refuse a clash), `/usr/bin/stokesforge` link, and the menu entry, MIME
type and icons written by `install.sh --stage-integration` (the single writer of
that text). An `-rcN` tag gives the version `X.Y.Z~rcN` inside the packages. The
graphics libraries are loaded at run time, so the dependencies are declared by
hand (sonames for the RPM, packages for the DEB). A `preinst` refuses an
installation over a `install.sh --system` one (`/opt/stokesforge/current`).
`PUBLISH_LINUX_PACKAGES` in `scripts/linux-packages.env` is the single publication
switch: at 1 since the icon (#388) the packages are uploaded and linked to the
release, and a failure of their jobs blocks it (at 0 they would be built and
tested at every tag but neither uploaded nor linked, and a failure would not
block). Tests: `docs/tests.md`.

**The logo (#388).** Only packaged builds carry it. `scripts/logo-dist.sh`
(opt-in `STOKESFORGE_DIST_LOGO=1`, set on `release-linux` and `dist-windows`)
runs `stokesforge-logo-gen` on `assets/logo/00-final/stokesforge-icone-clair.svg`
and `stokesforge-fichier-stf-clair.svg`, then installs the result: on Linux `share/icons/hicolor/<size>/{apps,mimetypes}/`
and both `scalable/` SVG (read by `install.sh` and the packages), on Windows the
256 px PNG and `stokesforge-project.ico` (the icon of the `.stf` files, set by
`stokesforge.iss`); the application `.ico` goes into `stokesforge-app.exe` through
`STOKESFORGE_EXE_ICON` read by `crates/stokesforge-app/build.rs` (`winresource`).
At run time `app_logo.rs` reads `<exe dir>/share/icons/hicolor/256x256/apps/stokesforge.png`
(window icon, About logo); with no file the application runs unchanged. No
generated raster is committed and nothing in `crates/` names `assets/logo/`.
Licence: [`license-and-extensions.md`](license-and-extensions.md).

**Windows (#332).**
`scripts/app-dist-windows.sh` (Git Bash) is the counterpart of `app-dist.sh`: it
assembles a staging folder, proves it, then delivers it as an **Inno
Setup installer** (`scripts/stokesforge.iss`, `ISCC.exe` required; per user without
administrator rights, "Open with" association of `.stf` files, full
uninstall). No code signing for now: Windows shows "unknown
publisher". The Visual C++ DLLs are shipped next to the executable;
no Python is shipped (#639; uv comes with #641). The GitHub CI job
`dist-windows` runs automatically on `main` and on a `vX.Y.Z` tag. In release, `stokesforge-app` is of the
windowed subsystem.
The distribution is proven on a GitHub hosted runner (`dist-windows`; tools:
Git Bash, Rust MSVC, cargo-deny, cargo-about, Inno Setup).

## Vocabulary

- **Node** — an entry of the project tree: folder, workbook, sheet,
  column, graph, matrix, note.
- **Window** — a node that can be displayed in a subwindow: workbook,
  graph, matrix, note. `Tree::windows()` lists them; their names are unique
  across the whole project, not only within the parent.
- **Revision** — the monotonic counter of `stokesforge-session`, incremented on every
  accepted mutation. A client knows its snapshot is stale by comparing
  the revision, never the trees.
- **Spec** — a `stokesforge_plot::PlotSpec`: what to plot.
- **Snapshot** — a frozen, immutable view of the project, returned
  by the actor: an `Arc<Tree>` plus the revision and the history state.
- **Macro** — a group of commands that is undone with a single `Ctrl+Z`.
- **Phases** — the comments cite work package markers: phases 0-5
  for the foundation, **R0-R8** for rendering (R0 measurement, R3 anchoring of the spec in
  the model, R4 the two backends, R5 the widening, R6 PDF, R7 interaction,
  R8 Typst). All closed; the corresponding plans are in
  `docs/archive/`.
