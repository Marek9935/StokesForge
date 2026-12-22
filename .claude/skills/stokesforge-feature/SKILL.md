---
name: stokesforge-feature
description: "Implement a StokesForge feature end to end — layer, menus, toolbars, icons, shortcut, texts, tests, docs. Use for any change made in the repo, even one line (« ajoute » / add, « implémente » / implement, « fais que… » / make it so that…, « traite #N », « lance #N », « lance le package sur les axes » — any phrasing that starts a work package, with or without a number; « reprends #N » resumes one after /clear); during issue reporting, only once implementation is explicitly asked. Launching a package in another session is stokesforge-orchestration."
---

A feature almost always spans several layers. This skill keeps each piece in the right one and none forgotten.

**Context gate.** While the conversation collects feedback or fills issues, an imperative (« ajoute », « enlève ») is content for the issue, not a request to code: follow `stokesforge-bug-report`. Start here only on an explicit request to change the repo.

## 1. Before writing code

**Identify the work (#420).** The user launches in plain words: « lance #392 », « lance l'issue 392 », « lance le package sur la traduction ». With a number, take it. Without one, find it yourself: `glab issue list --per-page 100 -O json` (titles and descriptions of open issues), the parent of a package first. One clear match: say it in one line (« #345 Manuel utilisateur en anglais, lot de 1 sous-issue ») and start the item at once. In doubt, ask which issue, with the candidates as options (a quick process question: `AskUserQuestion`): several plausible issues, only a closed or neighbouring one (« la doc en anglais »: #346 closed, #345 is the manual), or nothing found (then offer to open the issue, `stokesforge-bug-report`). Never launch on a guess.

**Start the item (AIDevDesk, `aidevdesk-work`).** From the main checkout, in the current session: `aidevdesk git start <n> --title "<3 words>"` (branch `item/<n>-<slug>`, a worktree, the colour; it prints the issue and the sub-issues grouped under it, `gitlab-issues`, and whether the template target was copied). Work only in the printed worktree; every message to the user starts with the colour tag. An integration line: `--base <line>` (the item merges into the line, commits say `Refs #<n>`, `CLAUDE.md` § Conventions). A package (`lance #<parent>` with sub-issues): claim the parent first (`aidevdesk item claim <parent>`, which groups the sub-issues), pose the start form, then `aidevdesk git start <sub>` for each sub-issue in turn; they share the package colour, are merged one by one in the parent's order, independent ones may overlap. A paused item resumes with the same `aidevdesk git start <n>` (its pushed branch comes back): merge its target into it once, then re-read its open trial entries against the new head. Merge the target into the branch once, just before the merge (not at every step); never squash or rebase a shared branch. One orchestrator session per package (#517): do not carry a session from one package into the next, and wake an idle orchestrator with `/clear` + `lance #<n>` rather than resuming a huge context. Above about 400k tokens the orchestrator writes a checkpoint comment and asks for `/clear` + « reprends #<n> » ([references/agent-prompts.md](references/agent-prompts.md), step 8). Before scoping: `aidevdesk status` (who holds which colour, overlaps; never edit its state by hand), `scripts/ci-status.sh` on `main` (a red `main` is reported first), the issue, **all its comments** and its sibling issues; keep out of the other worktrees.

**« reprends #N » (#678).** Read the issue's checkpoint comment and its scope comment (`glab issue view <n> --comments`), then `aidevdesk status <n>`, and continue in the item's worktree from the step the checkpoint names. The agents of the previous session are lost: every agent starts fresh from the scope comment.

1. `git status --short`, then `git diff` on the target files: preserve the user's work in progress.
2. Read the domain page first, never the whole workspace: `.claude/rules.md` § Routing, `docs/invariants.md`, then the matching `.claude/rules/<domain>.md` (column "Rules file" of the routing). **Read it explicitly with the Read tool**: a path-scoped rule loads only when Read, Edit or Write touches a matching file, never through `rg` or `cat`.
3. Search what exists (`rg`): an `Action`, a `Command`, a helper that already does most of it. Reuse beats writing.
4. A limit that looks wrong may be arbitrated: `docs/archive/rustrewrite/questions-ouvertes.md` §11.
5. Run `perimetre` first (`CLAUDE.md` § Delegation and model choice) and save its answer as the issue's scope comment: its edge cases decide the cards. Resolve the `changes behaviour` ones now, in **one start form** (at most 8 cards, a list card counts as one; the understanding of the issue is the first line of the list card, which for an interface package adds that prototype variants are possible on request; sibling issues share **one joint form**: first a « rule across issues » card, then the list card, see [references/ui-exploration.md](references/ui-exploration.md) § Sibling issues on one mechanism; sketch or mockup of a new surface inside the form, W4), posed with `aidevdesk form pose` (`aidevdesk-forms`; end the turn, the agent wakes on the answers). Lots that no answer can change start when the form is posed (W8); name the running lots in the report and in `aidevdesk item set <n> --what`. A question born during coding waits for the single follow-up form: [`../stokesforge-bug-report/references/decision-form.md`](../stokesforge-bug-report/references/decision-form.md) says when and how to ask.
6. New window, dialog or gesture: name the existing twin you imitate (`docs/windows.md`, `docs/gestures.md`), compare screenshots with `run-stokesforge`; a new window gets a mockup the user validates before code. Prototype variants (only when the user asks: « maquettes », « plusieurs versions », « surprends-moi »), sibling issues on one mechanism and the gesture feedback checklist: [references/ui-exploration.md](references/ui-exploration.md).
7. Announce what you reuse, the zone you change and the checks you will run, then code. Scope and delegation: `CLAUDE.md` § Delegation and model choice (agent `perimetre`, Sonnet implements).

**Agent pipeline (#678).** Scope, `perimetre` review loop, implementer, pre-trial tester, resuming, escalation and saturation, then the prompt templates and the shared "Bans" block: [references/agent-prompts.md](references/agent-prompts.md). Start every agent from them.

**Stacked work packages.** Stack only when B really needs A's unmerged code. Then do not wait for A's trial: `git reset --hard <A head>` in B's fresh worktree (no own commit yet), then `perimetre` and Sonnet. Once B's trial entries are OK, run `aidevdesk merge prepare` at once: AIDevDesk queues B behind A and wakes it with "your turn"; then merge `main` into B, `aidevdesk test`, prepare again (`.claude/skills/aidevdesk-work/SKILL.md`). Never wait by hand with `--wait dependency` for a merge.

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
- **Trial (#413, #423)**: write the **trial entries** (`aidevdesk-trials`; StokesForge's rules: [`trials.md`](../stokesforge-verification/references/trials.md)): at most 5 guided routes of 2 to 3 minutes, each step « gesture → what you must see », in the user's words, each entry with its `goal` and the last one with its `around`, and `try: "aidevdesk stokesforge try <n>"` (plus `--release` or a `.stf` file; `trial add` dry-runs it). Never the checklist only in the terminal. Before the entries, when a gesture or a drawing changes, the **pre-trial** (`.claude/skills/stokesforge-verification/references/trials.md` § Pre-trial): a low-effort tester plays the routes in the real app and reports defects, fixed by the resumed implementer ([references/agent-prompts.md](references/agent-prompts.md), steps 4 and 5), so the user tests only what works. Then end the turn (the agent wakes on the answers). With all entries OK: `aidevdesk test <n>`, `aidevdesk merge prepare <n> <message-file>`; the user's merge button merges. A returned entry goes, rewritten, to the resumed implementer (step 5); after a late fix, rerun the app and look again, and redo the entries it touches (`aidevdesk trial remove`, `trial add`); a returned entry fixed without a new trial is settled first (`aidevdesk trial settle <id> --commit <fix>`). An « OK + idée » never blocks the merge, but is settled the same way (now in the same issue, or `--note "#N"` for a new one).
- **Live touch-up (#515)**: while the user is at the screen, a small change (about 30 changed lines, no new window, no new text or command; more lines with the reason stated in the report) is edited by the orchestrator itself, with no Sonnet agent (`CLAUDE.md` § Delegation and model choice) and **with no start form** (a question goes to the single follow-up form). Edit, rebuild (about 13 s), reopen the app with `scripts/try.sh --dir <worktree>`, and run `cargo nextest run -p stokesforge-app` in the background while the user looks. Clippy, the full tests and the screenshots wait for the delivery. When the user is away, normal delegation.
- Manual: a user-visible feature is described in `manual/src/` in the same commit (rule in `CLAUDE.md`, « Conventions »). **No screenshot regeneration during work or retour rounds**: the merge regenerates them (`before_merge`: `aidevdesk stokesforge screenshots`, #515). Only a NEW shot added to the manifest is rendered on the branch, with its name filter (`scripts/manual-screenshots.sh <name>`).
- `//!` of the module carries the *why*; the `docs/` page describes the code as it is. A new rule goes to `.claude/rules/<domain>.md` or `docs/`, in the same commit.

Finish with `stokesforge-verification`. Done when every touched topic sheet is ticked, the place in the menus is stated in the report, and verification is green.
