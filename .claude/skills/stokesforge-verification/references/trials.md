# Trials of a StokesForge change

The mechanics (entry fields, `aidevdesk trial add`, waking, settling, the merge button) are AIDevDesk's: skill
`aidevdesk-trials`. This sheet holds StokesForge's own rules for what goes in the entries.

## Trial entries

(#423) Write the entries of a change in one go, before the user is asked anything. The user does not guess what to test.

Entries are **guided routes**, at most 5 unmerged per item (`[policy] max_open_trials`; `--force` only with the reason in the report). One entry is one story of 2 to 3 minutes. Group what only the user can judge into routes (look, gesture, feel, what the driver cannot show, see Pre-trial below); the detailed edge-case list (refusal and its message, `STOKESFORGE_LANG=en-XA` when texts changed) stays with the pre-trial tester, not in the entries. Routine steps (Ctrl+Z/Ctrl+Y, save and reopen) are not entries: automatic tests cover them (#518). Be didactic. Sibling issues are tried in one round, one entry per issue, each with its own `try`.

- `title` « Parcours 1/3 (3 min) », `goal` one line (« On teste : … »), `around` on the last route, `where` (menu or window steps, English labels as on screen), `steps` (short French imperatives, each « gesture → what you must see »), `expect`.
- `try`: `aidevdesk stokesforge try <n>` (the project's `[commands] try`), plus `--release` or a project file: `aidevdesk stokesforge try <n> <file.stf>` opens that project instead of the demo, as a fresh copy at every run, so the entry can say « relance la commande » without losing anything. `trial add` dry-runs it and refuses a broken one. It works on a paused item too (a temporary folder from its pushed branch, removed once every entry is answered).
- **Review entries**: a change with nothing visible to try (docs, refactoring, internal cleanup) gets one `"kind": "review"` entry (`summary`, `decisions`, `checked`; no `try`) rather than a made-up route; never both a fake route and a review for the same change. Plain language still applies to `summary`; `decisions` may name the architecture.
- **Measurement entries (#483)**: an action before any code (a probe page, a diagnostic) is an entry with `"kind": "measure"`; its `try` is the command to run first.

**Pitfalls** (each one cost the user a trial; a flawed entry looks like a bug): the `try` command opens a prepared project and can be rerun without losing anything (no destructive variant within reach of the up-arrow); no Python to paste unless only a script reaches the case (then say so); prove the route fails without the fix; one route is one window, and every button or field is located on screen ("bottom of the page, the field right of Graph 4"); for a web page write "browser tab" and give the link. A defect that makes a route unpredictable is fixed before the trial, not noted in the entry. A new concept is explained in plain words in the chat before the entries. When redoing or adding entries, re-read ALL open entries of the item against the latest commits and labels (`aidevdesk trial remove` + `trial add`), and say in the report which were redone and which only verified. While entries are open nobody edits that worktree (the `try` builds it as it is on disk); further work goes in a temporary worktree (`git worktree add -b tmp/<n>-x`) and is brought in after the answers. A step that needs the real machine is one command block for the user, no fake `systemctl` or simulation.

**Copyable text**: write in backticks or a fenced block ONLY what is pasted outside the app (commands, file paths, scripts, URLs). Menu paths and gestures inside the app (`Graph ▸ Apply Theme…`, tabs, windows) are plain text with ▸.

A retour round (a returned entry): the orchestrator rewrites the return cleanly for the resumed implementer, and the resumed tester replays only the routes the fix touched when a gesture or a drawing changed (`.claude/skills/stokesforge-feature/references/agent-prompts.md` § Steps, step 5); it runs the touched crate's tests and the workspace clippy only, no screenshots. A small fix with the user at the screen is a live touch-up, made by the orchestrator itself (`.claude/skills/stokesforge-feature/SKILL.md` § 4. Test, look, document; #515). A retour **after** the merge becomes a GitLab issue through `stokesforge-bug-report`; then settle the entry with `--note "#N"` (#496).

## Slowness seen at the trial (#474)

`scripts/try.sh` builds in debug by default (build time), and debug draws far slower than release (#340: about 23 frames/s against 120). When a trial reports a slowness, the agent first asks the user to rerun with `aidevdesk stokesforge try <n> --release` and to say how loaded the machine was (other builds, tests or apps running); it diagnoses only what survives in release.

## Pre-trial

(#452, #678) Before `trial add`, only when a gesture or a drawing changes, a fresh pre-trial tester (Sonnet, effort low) works in the item's worktree on the invisible screen (`run-stokesforge`). The loop, the roles and the prompts live in [`stokesforge-feature/references/agent-prompts.md`](../../stokesforge-feature/references/agent-prompts.md) (steps 4 and 5); here, what the tester checks:

1. It plays **every route literally** (each step as written, in order) before `trial add`, then the detailed checks: each edge case of the start form, refusals and their messages, `STOKESFORGE_LANG=en-XA` when texts changed; for a drag or resize, the gesture and its reverse, with no modifier, then Shift, Ctrl, Alt. Its brief holds only what no automatic test sees: undo/redo, save/reopen and other routines are the Rust tests' job (#518), but a check where the screen can lag behind the state stays (a test passes while the display shows the result late).
2. It **fixes nothing**: it returns a list of defects. The orchestrator sends them to the resumed implementer, then resumes the tester to re-check only what was fixed, until everything passes. Only then the orchestrator writes the entries: the user tests only what works.
3. The detailed list and the captures live outside the worktree (the session's scratchpad): `aidevdesk test` and `aidevdesk git pause` refuse untracked files.
4. The message to the user names what the driver cannot show: native Wayland, `rfd` file chooser, detached OS window, OS drag and drop, multi-screen, scale other than 1, real GPU look, and « is it what I wanted ».

**Agent screenshots are the agent's own internal check** (#455): never shown to the user in an entry, as proof or as a comparison bank. The user always opens the app themselves.

The user's trial stays mandatory for a visible change; the pre-trial replaces none of it, nor the checks of `stokesforge-verification` before the merge.

## Reminders

- When an entry is added, say how many are still unchecked.
- When an unchecked entry touches the area of the next decision form, say so before the form.
- `PushNotification` at three moments: start form ready, trial ready, merge ready. The message starts with `<square> #<n>` and carries the page link `http://127.0.0.1:8440/p/stokesforge/`.
