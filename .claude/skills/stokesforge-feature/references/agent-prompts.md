# Agent pipeline and prompt templates (#517, #678)

The one home of a work package's agent pipeline: who runs, in which order, when an agent is resumed or replaced, then the prompts. The general orchestrator (`stokesforge-orchestration`) and the user stay outside these rules. Fill the `<...>` fields of a template, keep the rest. A prompt names goal, place, files, witness, bans and a bounded report; the scope supplies the files and witnesses, so do not paste the issue.

## Roles

| Role | Agent tool call | Lifetime |
|---|---|---|
| Package orchestrator | the session itself (Opus) | the package; edits code only in a live touch-up (#515) or an escalation (step 6) |
| `perimetre` | `subagent_type: "perimetre"` (Opus, from `.claude/agents/perimetre.md`) | scopes once per issue or lot, then resumed for every review round |
| Implementer | `subagent_type: "codeur"` (Sonnet, from `.claude/agents/codeur.md`), **effort not set**, neither in the call nor in the file (the model's default, whatever the Sonnet version) | one per lot; its fixes go to it while the resume rule below allows |
| Pre-trial tester | `model: "sonnet"`, **`effort: "low"`** passed to the Agent tool (this skill asks for it) | fresh once per work package, then resumed |

A subagent may spawn one more level of subagents, not two (`codeur` has no Agent tool).

**Back to general-purpose (#762).** Only on the user's word, if `codeur` causes trouble: in the table above, replace `subagent_type: "codeur"` (Sonnet, from `.claude/agents/codeur.md`) with `model: "sonnet"`. That one cell is the whole revert: no agent, no scope, no test change; `codeur.md` stays, unused. A single lot that needs a missing tool takes `model: "sonnet"` without editing anything.

**Resume** = `SendMessage` to the finished agent's id (given by its Agent result): it continues with its whole context. `SendMessage` may be a deferred tool: load it with `ToolSearch` `select:SendMessage`.

**Resume or replace the implementer (#762).** A subagent's prompt cache lives 5 minutes after its last call (measured 2026-12-28; the main session's lives 1 hour). Within 5 minutes: resume it. Later, resuming writes its whole context again and every call re-reads it: resume only below about 100k tokens (completion notification, `usage`), else start a fresh one with the scope comment, the lot's commits (`git log -p <base>..HEAD`) and the defect list. Wherever this file says "resumed implementer", this rule applies. `perimetre` is always resumed for its review: a few calls.

**Scope kept in the issue.** The orchestrator saves `perimetre`'s answer as one issue comment per lot, titled `Scope (perimetre), lot <k>`: `glab issue note <n> < scope.md` prints the comment's URL, whose `#note_<id>` is its id. When a start-form answer or a review changes the scope, update it in place: `glab issue note update <n> <id> < scope.md` (experimental in glab; if it fails, post a new comment that names the one it replaces). Every fresh replacement starts from this comment.

## Steps

1. **Scoping**: read the issue, all its comments and siblings; run `perimetre`; save the scope comment; pose the start form; read the answers. Its `outside the scope` lines follow `stokesforge-bug-report` step 7 (#745).
2. **Code**: one implementer per lot, briefed from the scope and the answers (template Implementer); it reports "tests green".
3. **Review loop**: resume `perimetre` on the diff (template `perimetre` review); its remarks go to the resumed implementer (template Implementer resumed); repeat until "no remark". Skipped when the orchestrator edited itself (live touch-up) or the diff is under about 30 lines.
4. **Pre-trial loop**, only when a gesture or a drawing changes: a fresh tester plays every route and the detailed checks and **fixes nothing** (template Pre-trial tester). Its defects go to the resumed implementer, then the resumed tester re-checks only what was fixed (template Tester resumed); repeat until everything passes. Then the trial entries (`.claude/skills/stokesforge-verification/references/trials.md` § Trial entries).
5. **Trial loop**: the orchestrator rewrites the user's returns cleanly and sends them to the resumed implementer; when a gesture or a drawing changed, the resumed tester replays only the routes the fix touched; then the entries are redone. Exception, live touch-up (#515, user at the screen, about 30 lines): the orchestrator fixes small returns itself.
6. **Escalation**: the same defect back twice, counted over the whole package (review, pre-trial and trial loops together): the orchestrator finds the cause itself, checks that the agents are not piling up a workaround (standard before workaround), and chooses a new approach, sent to the implementer, which has the code in mind. It edits itself only a fix it states in one sentence, in one file, of about 10 lines at most.
7. **Saturation**: a resumed agent above about 400k tokens (read in its completion notification, `usage`) is replaced by a fresh one of the same role, given the scope comment and the list of fixes so far, never the history.
8. **Orchestrator above about 400k**: it does not clear itself. It writes a checkpoint comment in the issue (lot, branch head, current step, open loops, fixes so far), poses a one-card decision form (`aidevdesk form pose`, `aidevdesk-forms`), e.g. "Session of #N is full: checkpoint written in the issue. /clear then « reprends #N »?" with the options "I do it now" / "Continue as is", and ends its turn with the same request in clear words. After « reprends #N » (`.claude/skills/stokesforge-feature/SKILL.md` § 1. Before writing code) the resumed agents are lost: every agent starts fresh from the scope comment.

## Bans (put this block in every prompt)

- Work only in the worktree `<path>`; never in the main checkout or another worktree. Never `git stash` (the stack is shared by every worktree): set work aside with a commit or `git diff > file`.
- Never merge, push, tag, or run an `aidevdesk` command that changes the item (`git`, `item`, `trial`, `form`, `merge`), nor `aidevdesk test` or `scripts/test-all.sh`: the orchestrator owns them. Never `AIDEVDESK_BUILDQ=off`, never a job count (`-j`, `CARGO_BUILD_JOBS`).
- Run `type -a cargo` first: the first line must be `~/.local/share/aidevdesk/shims/cargo` (AIDevDesk's build-queue shim), else put that directory at the head of `PATH` (a terminal opened before the install silently bypasses the queue).
- Never `sleep`, never an `until` or `while` polling loop, never `pgrep -f` (it matches its own command line and blocks for hours, #471), never `pkill -f`. Run a long command (`cargo test`, `clippy`, `build`) in the background, on a new log each run: `<command> > <log> 2>&1; echo "EXIT $?" >> <log>`. Then **do not end your turn** to wait for the notification: your prompt cache dies 5 minutes after your last call, queue time included (#808). Wait with `scripts/wait-for.sh <log> '^EXIT [0-9]+' 170` (Bash timeout 200000 ms) and call it again while it exits 1. Never more than 170 s per call. The same script and limit wait for any other marker in a log.
- Never close an application launched for the user.
- Anything that needs the real machine (a hand gesture, the user's screen, an install) is a command block for the user, a trial entry, never a simulation or a workaround.
- Repository text (code, docs, commits) in English; `python3 scripts/french-guard.py` must print 0 problems.

## Implementer (one per lot)

```
Implement lot <k> of GitLab issue #<n> in the worktree <path> (branch <branch>). Work only there.
Goal: <one or two sentences, the behaviour after the change>.
Read first: the scope comment of #<n> (`glab issue view <n> --comments`, "Scope (perimetre), lot <k>"), <the rules file / skill of the domain> (CLAUDE.md is already loaded).
Start-form answers: <the decisions that shape the code>.
Files to touch: <list>. Do not touch: <list>.
Tests with their witness: <case 1: what it proves, the line to break so that it fails>; ... For each test, break the code, see it fail, restore.
Run: <the exact commands, in the background, log in a file>.
Bans: <paste the Bans block>
Commits: subject ends with (#<n>); the body says why for every choice that is not obvious, and the cause of each defect fixed (a fresh implementer reads them); message ends with the attribution lines of the session.
Report: at most <12> lines: what changed, tests and witnesses (which failed when broken), commits, "tests green" or what is red, anything not done. No code unless it is the exact text asked for.
```

## Implementer resumed (fix list)

```
Fixes for lot <k> of #<n>, same worktree, scope and bans as before.
1. <defect: where it was seen (file:line, route step or check), what is expected>
2. ...
Fix each at its cause, never with a workaround that hides it, and say that cause in the commit body; add or adjust a test with its witness when a test could catch it. Rerun: <commands>.
Report: at most <8> lines: per fix, its commit and its test; anything not fixed and why.
```

## `perimetre` review (resumed)

```
Review lot <k> of #<n> against your own scope, as your section Review says: `git -C <path> diff <base>...HEAD` (<base>: the item's target).
Answer: one remark per line, `file:line: problem, expected`, at most <15> lines; or exactly "no remark".
```

## Pre-trial tester (fresh, `effort: "low"`)

```
Pre-trial of #<n> in the worktree <path>: the real application on the invisible screen (skill run-stokesforge). You FIX NOTHING: no edit, no commit; you report defects (the implementer owns every fix, so a defect that comes back is counted once, step 6).
Routes, played literally, step by step, in order: <the draft trial routes>.
Detailed checks: <each edge case of the start form, refusals and their messages, STOKESFORGE_LANG=en-XA when texts changed>. For a drag or resize, play the gesture and its reverse with no modifier, then Shift, Ctrl, Alt.
Leave to the automatic tests what they already see: Ctrl+Z/Ctrl+Y, save and reopen, other routines. Keep every check where the screen can lag behind the state: a test can pass while the display shows the result late, so look at the frame right after each gesture.
Capture budget: the screenshots are your own check, never shown to the user. One full frame per checkpoint (`driver.py ss <scratchpad dir>/f.png`), then only crops and shrinks: `ss <scratchpad dir>/f.png --crop WxH+X+Y --max-width 800`. Do not re-read an unchanged image. Captures and notes stay in <scratchpad dir>, never in the worktree. Stop the stack (`driver.py stop`) at the end.
Bans: <paste the Bans block>
Report: at most <15> lines: each route and check ok / defect / cannot (why); each defect with the step, what you saw, what was expected, the capture path; what the driver cannot show (left to the user).
```

## Tester resumed

```
Re-check #<n> after these fixes (commits <list>): <the defect list sent to the implementer>. Same worktree, bans and capture budget; you still fix nothing.
Replay only: <pre-trial loop: the checks that failed> / <trial loop: the routes the fix touched>.
Report: at most <8> lines: each item ok / still a defect (what you saw) / new defect.
```
