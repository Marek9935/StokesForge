# OnlyOffice: a StokesForge graph as a plugin object (#611) — kept, not merged

**Decision (2026-12-16): stop at #578 for OnlyOffice.** The work below was built,
tested off screen and left on a branch; it is not in `main` and is not planned.
This page keeps what was measured and designed so that nobody measures it again,
and says what resuming it would take. Like the other pages of this folder it is a
handover note, not a reference: the code of the branch is authoritative.

- Branch kept on the remote: **`keep/611-onlyoffice-plugin`**, head commit
  **`794791af`** (on top of `main` at `c612c0c3`). No tag, never merged.
- Since #688 Export Graph no longer writes data into a PNG (SVG only); the plugin
  route built on "a PNG exported with Include data" would need rethinking.
- What `main` says to the user: `manual/src/guide/export.md` § Graphs in OnlyOffice
  and `docs/windows.md` § Platforms.

## Measured (OnlyOffice Desktop 10.0.0.169, Windows 11, real window)

| Question | Answer |
|---|---|
| Double-click on the StokesForge OLE object (#610, `progId` `StokesForge.Graph.1`), with or without the OLE server registered (#579) | Only selects the object. No process starts, no log. **OnlyOffice never uses the Windows OLE registration.** |
| Right-click on it | The menu has « Edit object » but it is greyed out. |
| Save from the window | The object comes back byte for byte (same MD5); only `progId` is kept as an attribute. |
| Plugin and that object | `GetAllOleObjects` lists it (class `oleObject`, `progId`, size); `GetData()` is empty; `LocalFileGetSourcePath()` is empty. The bytes cannot be read nor replaced. |
| Plugin and a picture with data (#576) | `GetImageDataFromSelection` returns a **re-encoded** PNG (93 bytes for the 2×2 test picture), without the `iTXt` data. `PutImageDataToSelection` replaces the picture in place but changes its size and is not undoable. |
| Right-click entry without the plugin panel open | A `type: "background"` variation with `autostart` never starts (only « AI Tools » is listed under Background plugins), so no entry appears. With the panel open the entry exists, but the ribbon button needs two clicks and a second click closes the panel. |
| Object made by a plugin (`AddOleObject`, `progId` `asc.{GUID}`) | A double-click **starts the plugin** (no panel) with `init(data)`, `info.objectId`, `info.width`; `EditOleObject` replaces the object by its id, **one undo step**. A string of 14 MB (and 2 MB) was read in full and updated in under 15 s. Written as a compound file holding the string, plus the PNG beside it. |
| That PNG in the saved `.pptx`/`.docx` | Kept byte for byte, `iTXt` included, so File ▸ Open (#578) finds the graph as a picture with data. The plugin object's own `.bin` has no `Native` stream (`ole_object::read` says `Ok(None)`). |
| A picture exported with Include data and inserted by the user | Kept byte for byte in the saved document: this is the supported path (#578). |
| Reaching StokesForge from a plugin | A plugin page (`file://`) can GET/POST `http://127.0.0.1:<port>` (origin `file://`), and `window.open("<scheme>://…")` starts the program of a registered URL scheme (no prompt). It cannot write a file. |

## Tracks compared

| Track | Verdict |
|---|---|
| OLE objects of #610 | Closed: see the first rows above. |
| Picture + right-click entry, plugin reads the picture | Dead: the data is lost when the plugin reads the picture, and the background plugin does not start. |
| **Plugin object whose string holds the data** | Worked off screen, built; see below. Not kept for the product: covers only graphs inserted by the plugin, not Word's, LibreOffice's or « Copy Graph with Data » (which pastes nothing into OnlyOffice), for a plugin, a bridge, an installer row and a URL scheme to maintain. |

## The design that was built (Windows only)

- **Object.** Made by the plugin from a PNG exported with Include data. Its
  **string is the text of the data of that PNG** (the base64 of the `SFGP` envelope,
  `persistence.md` § Graph payload, taken from the `iTXt` chunk), its **picture is that
  PNG**. Width 120 mm, height from the PNG's ratio.
- **Plugin** (`integrations/onlyoffice/`: `config.json`, `index.html`, `plugin.js`,
  `icon.png`, GUID `asc.{4F7D2A60-9B1E-4C35-8A6D-2E0B5C3F7A11}`, `initDataType: "ole"`):
  Plugins ▸ StokesForge inserts (`AddOleObject`); a double-click starts it with the string,
  it POSTs the string to the bridge and long-polls for updates; each update becomes an
  `EditOleObject` by `info.objectId`, keeping the width.
- **Bridge**: `stokesforge-ole.exe --onlyoffice` (`stokesforge_ole::bridge`, `png_data`), loopback HTTP on
  **port 36611**, `std` only. `POST /edit` (base64 envelope) starts
  `stokesforge-app --edit-object` through `link::Link` (the transport of the LibreOffice
  module and the COM server: Ctrl+S, close, title « <graph> in OnlyOffice »);
  `GET /update?id=N` long-polls 20 s and answers each update as the 300 dpi PNG with the new
  data embedded (`200` + `X-Update`, `204` nothing yet, `410` the application ended). Served only to a
  `Host` of its own and an `Origin` of `file://` or `null`; ends after 10 idle minutes; one per user
  (the port is taken once).
- **Link**: the URL scheme `stokesforge-onlyoffice://start`, registered under `HKCU` with
  `"…\stokesforge-ole.exe" --onlyoffice "%1"`; the plugin opens it when `/ping` fails and retries
  for about 10 s. Measured with a python bridge: about 5 s from the double-click to the window,
  no confirmation from OnlyOffice or the system.
- **Preferences ▸ Export ▸ OnlyOffice module** (`state/onlyoffice_module.rs`, the shape of the
  LibreOffice row, same `OfficeJob`/`OfficeFailure` types): Install writes the four files into
  `%LOCALAPPDATA%\ONLYOFFICE\DesktopEditors\data\sdkjs-plugins\{GUID}` and registers the scheme with
  `reg.exe`; statuses Not installed / Installed (byte-identical files and the scheme runs this
  installation's bridge) / Out of date / OnlyOffice not found. OnlyOffice reads its plugins at start-up.
- **Size of the work**: plugin ≈ 140 lines of JS, bridge ≈ 230 lines of Rust plus `png_data` ≈ 90,
  installer row ≈ 250 plus UI and texts, tests ≈ 600; no new dependency.

## Limits and choices of that design

- Insertion only through the plugin, from a PNG with data. A picture pasted into OnlyOffice stays a plain
  picture; there is no « convert » because the bytes cannot be read.
- Windows only; OnlyOffice Desktop only (Document Server and the other systems were not tried); the
  plugin's texts are English only.
- The bridge answers an update `ok` once it built the picture; one the plugin cannot apply (document closed
  meanwhile) is lost.

## Not verified (blocked: the on-screen session waited for an access approval)

The tests off screen are green (bridge over a real socket against a fake application, `png_data` against
`stokesforge-persistence`, the module on a fake system, the Preferences row) and the first measures above
come from a python prototype. Never seen in a real window with the Rust parts: the Ctrl+S round trip, a
second update, Ctrl+Z after an update, the docx case, Remove/Update of the row, the preferences left untouched.

**Open anomaly (unconfirmed).** With the python bridge started on demand by the URL scheme (cold start),
« session ended, status 410 » was logged while the application window was still open: the plugin would have
stopped listening and Ctrl+S would never reach the document. Not reproduced with a bridge started by hand. To
look at first: `Link::poll`/`has_exited` on a cold start and whether the application process re-executes itself.

## To resume

1. `git fetch origin keep/611-onlyoffice-plugin`, then a new work package branched from it merged with `main`.
2. Run the round trip in a real window (the sheets used are the four routes of #611's tracking entries: the
   Preferences row; insert from a PNG; double-click, Ctrl+S twice, Ctrl+Z; save and reopen in `.pptx` and `.docx`),
   and settle the 410 anomaly.
3. Decide what the product wants: only « insert through the plugin » (a plain PNG pasted in OnlyOffice stays a
   picture), the plugin's French texts, a trial entry with the installer, and whether a maintained OnlyOffice plugin
   is worth it. `try.sh` (branch) also builds `stokesforge-ole` on Windows.
4. Docs to update with it: `windows.md` (Preferences row), `application/graph.md`, `persistence.md` § Office
   document scan, `architecture.md` (`stokesforge-ole`), `manual/src/guide/export.md`, `CHANGELOG.md`.
