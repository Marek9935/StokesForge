# CLAUDE.md

## Interaction language

Interaction language: **French**. Agents use it to talk to the developer: answers, questions, decision forms. Change this line to work in another language. The repository itself (code, docs, skills, commit messages) stays English whatever this line says.

## Context

Branch `main`: port of StokesForge (analysis and plotting of scientific data, OriginLab-style) from Python/Qt to Rust. All the code lives in the Cargo workspace at the root. The old Python/Qt implementation (`legacy-python/`, which served as the behavior spec) was deleted from this branch. It still exists under the tag `legacy-python`.

Code documentation: `docs/`. [`docs/README.md`](docs/README.md) is the entry point and routes by task. `docs/invariants.md` lists the rules not to break; read them before touching rendering, history or the actor.

`docs/archive/` keeps the earlier design documents, no longer maintained; code comments cite them by file name. Where they differ from the code, the code is right (`.claude/rules.md` § `docs/archive/`).

## Commands

```sh
cargo build --workspace
scripts/test-all.sh                          # the full gate (docs/tests.md); run it as `aidevdesk test <n>`, which stamps the commit
cargo test --workspace                       # includes stokesforge-robustness (except #[ignore])
cargo test -p <crate> <test_name>             # a single test
cargo test -p stokesforge-robustness -- --ignored  # costly benches
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/french-guard.py              # no French outside exempt places / `lang: fr` markers
```

## Architecture (crates/, dependencies bottom→top)

`stokesforge-id`, `stokesforge-plot` (graph description, neutral toward the renderer) and `stokesforge-analysis` (pure computation, no workspace dependency) → `stokesforge-core` (model Project/Folder/Workbook/Worksheet/Column, zero UI dependency) → `stokesforge-commands` (undoable commands) and `stokesforge-persistence` (`.stf`), two **parallel** crates → `stokesforge-session` (actor that owns the model) → `stokesforge-extensions` (process of a Python extension or of the script runner: protocol, launcher, uv environment, host, client; no Python, no UI, #616, #639) and `stokesforge-script` (host side of the script runner and the `pyst` surface; its Python half is `python/pyst/`) → `stokesforge-app-state` (application state, texts, errors put into sentences) → `stokesforge-widgets` (widget kit on egui, #669) → `stokesforge-shared-pieces` and `stokesforge-graph-properties` (on egui, #670) → `stokesforge-app` (UI shell on eframe); test helpers in `stokesforge-ui-testkit` (dev-dependency only). Rendering: `stokesforge-render` (all the rendering, generic over the backend) → `stokesforge-render-egui` and `stokesforge-render-svg` (SVG, PDF, PNG export). Stands apart, depending on no workspace crate: `stokesforge-ole` (#579), the Windows COM server Word and PowerPoint start at a double-click on an embedded graph; it starts `stokesforge-app --edit-object` and puts the updates back into the document. Its file-transport part is neutral and tested on Linux, its COM part is Windows only (`Agile = false`, guarded by a test).

Boundaries are held by the compiler or a guard (`docs/architecture.md`, `docs/tests.md` § Guards not to break); a new crate gets its row there, a dependency allow list and, for a UI crate, an A5 cap.

No feature outside `default` and **no Python in the application process** (invariant 9, #639).

Rules by domain: routing (what to load, what not to open) in `.claude/rules.md`; the rules themselves in `.claude/rules/<domain>.md`, loaded automatically when a matching file is read, edited or written (never by `rg` or `cat`: **Read the file explicitly** before scoping). They carry the same weight as this file. Skills: `.claude/skills/` (index in `.claude/skills/README.md`).

## Conventions

- License: pure GPL-3.0-or-later, `assets/logo/` included; the logo changes only on the user's order (an edit there asks for approval). Dependencies, notices, contributions: `docs/license-and-extensions.md`.
- A work package that installs a rule updates the skills concerned and this file or `.claude/rules/<domain>.md` in the same commit. **One rule added = one rule removed or turned into a script, test or setting** (`rule_paths.rs` caps this file's size).
- Decisions for the user are **always** an AIDevDesk decision form, never questions in the terminal (`.claude/skills/stokesforge-bug-report/references/decision-form.md`).
- Bugs and changes are GitLab issues (`glab`), never `.md` files; an AIDevDesk item's id is its issue number.
- **Never create or push a tag without an explicit order from the user**: a tag starts the release (`docs/v1-criteria.md`; `git tag` asks for approval).
- A worktree comes only from `aidevdesk git start <n>` (`git worktree add` is denied).
- Every model mutation goes through an undoable command of `stokesforge-commands`, never through a direct `core` primitive.

## Delegation

Opus scopes (`perimetre`) and reviews, Sonnet implements: `.claude/skills/stokesforge-feature/references/agent-prompts.md`. A search over more than ten files goes to `recherche`; re-check yourself any conclusion of **absence** it gives.

<!-- aidevdesk:begin (written by aidevdesk project init; edit outside this block) -->
## AIDevDesk

This project is tracked by AIDevDesk (page: http://127.0.0.1:8440/p/stokesforge/). Follow the skills:
`aidevdesk-work` in every session, `aidevdesk-forms` to ask the user decisions, `aidevdesk-trials` to hand a
change over, `aidevdesk-builds` before any build, test suite or heavy script.
<!-- aidevdesk:end -->
