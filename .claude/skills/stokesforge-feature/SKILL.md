---
name: stokesforge-feature
description: "Implement a StokesForge feature end to end — layer, menus, toolbars, icons, shortcut, texts, tests, docs. Use for any change made in the repo, even one line (« ajoute » / add, « implémente » / implement, « fais que… » / make it so that…, « traite #N », « lance #N », « lance le package sur les axes » — any phrasing that starts a work package, with or without a number; « reprends #N » resumes one after /clear); during issue reporting, only once implementation is explicitly asked. Launching a package in another session is stokesforge-orchestration."
---

A feature almost always spans several layers. This skill keeps each piece in the right one and none forgotten.

**Context gate.** While the conversation collects feedback or fills issues, an imperative (« ajoute », « enlève ») is content for the issue, not a request to code: follow `stokesforge-bug-report`. Start here only on an explicit request to change the repo.

## 1. Before writing code

**Identify the work (#420).** A number (« lance #392 »): take it. None (« lance le package sur la traduction »): search the open issues (`glab issue list --per-page 100 -O json`), a package's parent first. One clear match: name it in one line and start. Several candidates, only a closed or neighbouring one, or nothing: ask with `AskUserQuestion`, the candidates as options (nothing found: offer to open it, `stokesforge-bug-report`). Never launch on a guess.

**Start the item** from the main checkout, in this session: `aidevdesk git start <n> --title "<3 words>"` (`.claude/skills/aidevdesk-work/SKILL.md` § Start). A package (`lance #<parent>` with sub-issues, `gitlab-issues`): `aidevdesk item claim <parent>`, the start form, then `aidevdesk git start <sub>` for each in turn; they share the colour and merge one by one in the parent's order (independent ones may overlap). A paused item: `aidevdesk git start <n>`, merge its target into it once, re-read its open trial entries against the new head. Otherwise merge the target into the branch once, just before the merge. One orchestrator session per package (#517): never carry it into the next package; wake an idle one with `/clear` + `lance #<n>`. Before scoping, beyond `CLAUDE.md` § Delegation and model choice: `scripts/ci-status.sh` on `main` (a red `main` is reported first). Keep out of other worktrees.

**« reprends #N » (#678).** Read the checkpoint and scope comments (`glab issue view <n> --comments`) and `aidevdesk status <n>`, then continue in the item's worktree from the step the checkpoint names; every agent starts fresh from the scope comment ([references/agent-prompts.md](references/agent-prompts.md), step 8).

1. `git status --short`, then `git diff` on the target files: preserve the user's work in progress.
2. Read `docs/invariants.md` and the domain's `.claude/rules/<domain>.md` (`.claude/rules.md` § Routing) with the Read tool, never the whole workspace.
3. Search what exists (`rg`): an `Action`, a `Command`, a helper that already does most of it. Reuse beats writing.
4. A limit that looks wrong may be arbitrated: `docs/archive/rustrewrite/questions-ouvertes.md` §11.
5. Run `perimetre` and save its answer as the scope comment; its `changes behaviour` edge cases become the cards of **one start form** ([`../stokesforge-bug-report/references/decision-form.md`](../stokesforge-bug-report/references/decision-form.md)). Interface package: the understanding line says prototype variants are possible on request; a new surface gets its sketch or mockup in the form, validated before code (W4).
6. New window, dialog or gesture: name the existing twin you imitate (`docs/windows.md`, `docs/gestures.md`) and compare screenshots with `run-stokesforge`. Prototype variants (only on « maquettes », « plusieurs versions », « surprends-moi »), sibling issues on one mechanism, gesture feedback: [references/ui-exploration.md](references/ui-exploration.md).
7. Announce what you reuse, the zone you change and the checks you will run, then code.

**Agent pipeline (#678).** Roles, loops, resuming, escalation, saturation (400k), the prompt templates and the "Bans" block: [references/agent-prompts.md](references/agent-prompts.md). Start every agent from them.

**Stacked work packages.** Stack only when B really needs A's unmerged code: start B with `aidevdesk git start <B> --title "…" --on <A>` (a branch already stacked by hand: `aidevdesk item base <B> <A>`), and bring A's new commits, or `main` once A merged, with `aidevdesk git sync <B>`. Never `git reset --hard` onto another item's head, never merge its branch by hand. Do not wait for A's trial: `perimetre` and Sonnet start at once; B runs `merge prepare` as soon as its entries are OK and merges after A by itself (`.claude/skills/aidevdesk-work/SKILL.md` § While working).

A work note (`docs/*-work-package.md`, `docs/work-packages/`) proves nothing: the code is the truth.

## 2. Choose the layer

| The feature… | Lives in | Trap |
|---|---|---|
| changes the model | a `Command` (`stokesforge-command`) | never a `core` primitive directly (invariant 1) |
| is a per-document view setting | egui memory under the node id; default for new documents in preferences (`grid::header_rows`) | never a global flag; nothing in the `.stf` |
| is a per-node view setting that survives the file (#325) | a `NodeId -> value` table beside `window_geometries` (`ViewTables`, `geometry_revision`) | no command; never purged on mutation (invariant 7); pushed at gesture end; reset = remove the key |
| analyses a row (#253) | a linked transposed sheet (`Command::TransposeRows`), then the existing tool | never a "by rows" tool; `MacroKind::AnalyzeRows` |
| reorders columns (#319) | `stokesforge-app-state::column_move` + `Action::MoveColumns` | `Move` index counted after removal; one macro |
| changes zoom or pan | `ViewState` on `GraphView` | not a model mutation |
| is a UI decision (offer, grey out, name) | `stokesforge-app-state/src/state.rs` (no egui, #263) | must stay testable without a window |
| is egui drawing or events | the surface's module in `stokesforge-app/src/app/` | `app.rs` only orchestrates |
| is a plotting feature | `stokesforge-render` (`stokesforge-rendering`) | never one backend (invariant 5) |
| reads a data file | `stokesforge-import` (`stokesforge-import`) | independent of UI, core, commands, session |

## 3. Topic sheets

Each sheet holds only pointers to the rule (`docs/`, `.claude/rules/`) and a checklist; a rule that exists only here moves to its home first. Read the sheet of every topic you touch, then its sources.

| Sheet | Read when |
|---|---|
| [layer-and-graph](references/layer-and-graph.md) | graph gesture, layer, adding series, action that reads the zoom |
| [docked-detached](references/docked-detached.md) | any UI surface, new `AppState` field, global shortcut |
| [code-layout](references/code-layout.md) | new module, menu, window, building block, splitting `app.rs` |
| [appearance](references/appearance.md) | scrolling, tabs, lists, bold, titles, forms, colours, icons |
| [actions-and-menus](references/actions-and-menus.md) | every feature (where is it found?), new action, shortcut, menu or right-click entry |
| [windows-dialogs](references/windows-dialogs.md) | window, dialog, wizard, confirmation, fixed panel |
| [behaviour-standard](references/behaviour-standard.md) | field, message, greying, number, keyboard, mouse, long task |
| [object-manager-analysis](references/object-manager-analysis.md) | Object Manager, graph selection, analysis correction |

Texts: `stokesforge-ui-texts`. Commands, rendering, import, Python: their own skills.

## 4. Test, look, document

- `AppState` logic: `crates/stokesforge-app-state/tests/shell.rs`; a painted gesture: the surface module's `tests`. Placement and witnesses: `stokesforge-verification`.
- Tests cover geometry, not appearance: a visual change is **looked at** (`run-stokesforge`), before and after, also with `STOKESFORGE_LANG=en-XA`.
- **Trial (#413, #423)**: a visible change gets trial entries (`.claude/skills/stokesforge-verification/references/trials.md` § Trial entries), never a checklist in the terminal, after the pre-trial when a gesture or a drawing changes ([references/agent-prompts.md](references/agent-prompts.md), steps 4 and 5). After a late fix, rerun the app, look again, redo the entries it touches. The merge: `stokesforge-verification` step 6.
- **Live touch-up (#515)**, when `CLAUDE.md` § Delegation and model choice allows it: **no start form** (a question goes to the single follow-up form). Edit, rebuild (about 13 s), reopen the app with `scripts/try.sh --dir <worktree>`, run `cargo nextest run -p stokesforge-app` in the background while the user looks. Clippy, the full tests and the screenshots wait for the delivery.
- `//!` of the module carries the *why*; the `docs/` page describes the code as it is. A new rule goes to `.claude/rules/<domain>.md` or `docs/`, in the same commit.

Finish with `stokesforge-verification`. Done when every touched topic sheet is ticked, the place in the menus is stated in the report, and verification is green.
