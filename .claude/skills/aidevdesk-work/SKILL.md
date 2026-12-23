---
name: aidevdesk-work
description: "Work-item lifecycle in AIDevDesk-tracked projects (`.aidevdesk.toml`): claim, colour tag, `aidevdesk item set`, documents for the user: reports, diagrams, pages (`aidevdesk doc publish`), waiting for the user, finish, failing `aidevdesk` commands. Use at the start of every coding session there."
---

# Working on an item with AIDevDesk

The user follows parallel sessions on one local page (`http://127.0.0.1:8440/p/<project>/`): each work item has a
colour, and the page shows whose turn it is. What you declare is what the user sees: keep it true, short and current.

## Start

```sh
aidevdesk git start <item> --title "short name"     # default flow: branch item/<item>-<slug>, worktree, claim
aidevdesk item claim <item> --title "short name" [--worktree DIR --branch NAME]   # after the project's own start script
```

When your change needs another item's unmerged code, say so when you start:

```sh
aidevdesk git start <item> --title "short name" --on <other>   # branch from the other item's head; it becomes your base
aidevdesk item base <item> <other>                              # already stacked by hand: declare it (--clear removes it)
aidevdesk git sync <item>                                       # in your worktree: bring the base's new commits in
```

`git sync` merges the base's branch while the base is not merged; otherwise, and for an item without a base, your
target. Bring the target in once, just before the merge (or when the hub's merge failed on a conflict), not at
every step; a paused item you resume: sync once, then re-read its open trial entries. On a conflict the merge stays
open and the files are listed: resolve each one, then `aidevdesk git sync <item> --continue` commits the merge
(`--abort` gives up). Fixes beyond the conflicts go in a commit after it. Never commit a merge by hand, never merge
in a temporary clone, never `git reset --hard` onto another branch, never merge another item's branch by hand.
Overlaps without a code dependency stay information only: no base.

Use the project's `[commands] start` (`.aidevdesk.toml`) when it is not `aidevdesk git start`, then claim unless it
claimed for you. Work in the printed worktree.

The command prints your colour. Start every message about the item with its tag: `🟦 #<item> short name`. All colours
taken: the claim fails; tell the user, never pause someone else's item.

### A piece of work made of steps: an umbrella

A ticket that frames several steps (each its own branch and merge, often stacked: #668 -> #669 -> #670) is an
**umbrella**: one colour and one card for the whole piece of work, its documents (the map, the plan), and it never
codes or merges.

```sh
aidevdesk item claim 660 --title "Latency work"        # the orchestrator: owns the umbrella (optional)
aidevdesk git start 668 --title "step 1" --umbrella 660
aidevdesk git start 669 --title "step 2" --umbrella 660 --on 668   # stacked on the previous step
aidevdesk item umbrella 669 660                         # after the fact (--clear removes it)
```

Each step is an item like any other: its own trial entries, `merge prepare`, `git finish`. Never `git start` the
umbrella, never stack a step on it. Projects with the gitlab-issues module frame sub-issues by themselves (its
skill). Once every step is done: `aidevdesk item done 660`.

**A step that needs the previous one merged** (not only its branch): a session started early, for instance by the
user before the night, gates itself on that merge before it claims anything. Run in the background, it ends when the
merge is delivered (or the item finished); a failed merge does not end it:

```sh
aidevdesk wait 699 --delivered        # background; then: aidevdesk git start 672 --title "..." --umbrella 660
```

## While working

```sh
aidevdesk item set <item> --state code --what "rewriting the parser"
```

- Run it whenever the step or what you do changes. `--state`: `questions` (clarifying with the user), `code`,
  `trial` (the user tries the change), `merge`.
- `--wait user|dependency|agent --waiting "note"`: who you wait on. Every `item set` erases the note unless you
  restate it. `--wait user` is refused while the user has no open form or trial entry: pose one first
  (`aidevdesk-forms`, `aidevdesk-trials`).
- `aidevdesk status [<item>]`: the live state of every item. Read it in the same turn, just before any sentence
  telling the user what waits on them or what state an item is in (relay, summary, recap, closing message); never
  list open trial entries or forms from memory or an earlier read: the user may have answered since.
- Overlaps (`status` lists items touching the same files) are information, never a reason to wait: once your trial
  entries are OK, run `merge prepare` once and end your turn; the hub merges in line after the user's click (it
  brings the target into your branch and tests again by itself). A branch stacked on another item's branch (its declared base) runs
  `merge prepare` too once its entries are OK: it merges after that item. If `merge prepare` says your branch carries
  #N's commits, declare it (`aidevdesk item base <item> N`); say `--not-stacked N --reason "..."` only when it does
  not depend on them. Never wait by hand,
  with `--wait dependency` or otherwise, for a merge.
  A finished item holds a colour and its build folder: free them.

## Documents for the user

Anything you write for the user to read, keep or come back to — a report, an analysis, a comparison, a design or
spec, a diagram, an explainer, a dashboard or interactive page, a progress map, the questions still open — is an
item document on the hub, never a claude.ai artifact or a page elsewhere. It belongs to the item (the ticket) it is
about; a piece of work made of steps keeps its overview (the map, the plan) on its umbrella, where the steps'
documents show too. A document tied to no ticket (an explanation or a diagram asked outside any work item) belongs
to the project: `aidevdesk doc publish @project file.md`. Decisions still go in forms, things to
try in trial entries.

```sh
aidevdesk doc publish <item> report.md [--name N] [--title "..."]   # Markdown; prints the document's address
aidevdesk doc publish <item> explorer.html                         # a self-contained interactive page
aidevdesk doc show <item> <name> > report.md                        # its current text, to edit it
aidevdesk doc list [--item <item>]
```

- **Markdown** (headings, lists, task lists, tables, code, links; no HTML): the images it shows
  (`![Map](map.svg)`, SVG or PNG) and the files it links to (`[measures](data.csv)`: CSV, JSON, PDF, logs, text) are
  attached from beside the file. Images and files from the web are not shown.
- **HTML** when it needs to be interactive (charts, sliders, filters): one file with everything inline (scripts,
  styles, `data:` images). It runs in a sandbox that loads nothing and reaches nothing: no library from a CDN, no
  call to the hub or the web.
- Publishing the same name again makes a new version; the page keeps the earlier ones.
- Publishing is silent: nobody is notified. In your message, give the address as a link,
  `[Latency report #660](http://127.0.0.1:8440/p/<project>/doc/660/report)`, and say what is new in it.
- A finished item's documents are read-only.

## Waiting for the user

After `aidevdesk form pose`, `aidevdesk trial add` or `aidevdesk merge prepare`, **end your turn** with a short
message. A hook keeps a wait running and wakes you with the events once the user's answers are worth acting on (a
finished form, a failed or delivered merge, a batch of trial results). Do not poll, do not sleep. On wake-up, read them
(`aidevdesk form answers <id>`, `aidevdesk trial list --item <item>`), act, and continue.

"nobody is listening" after those commands: no hook can wake you (the session has no id,
`CLAUDE_CODE_SESSION_ID`, or the project lacks the hooks from `aidevdesk project init`). Run
`aidevdesk wait <item>` in the background instead: it ends when the answers are worth acting on.

## Finish, pause

- Merged (merge button: `aidevdesk-trials`): `aidevdesk git finish <item>` in the default flow (removes the worktree
  and branch, marks the item done), or the project's cleanup; then report.
- Finished without a merge: `aidevdesk item done <item>`. Both refuse while returned trial entries are unsettled:
  settle them (`aidevdesk-trials`); `--force` only with the reason in your report.
- Stopping for now: `aidevdesk item pause <item>`; the colour stays while the user has a form or trial of it open.
- Setting it aside for longer (default flow): commit, then `aidevdesk git pause <item>` pushes the branch and removes
  the worktree; `aidevdesk git start <item>` later resumes from that branch.
- Woken with "disk full: the user asks you to pause this item": do exactly that now (commit, `aidevdesk git pause
  <item>`), say so in one line, end the turn.

## When a command fails

- `aidevdesk` not found: run `~/.local/bin/aidevdesk`, and tell the user that `~/.local/bin` is not on PATH.
- "belongs to no registered project": this machine does not know the repository. Ask the user to run
  `/aidevdesk-setup` (a setup skill only the user can start).
- The page does not answer: commands still work, but the user cannot answer. Run `aidevdesk doctor` and give the
  user its hint (usually `systemctl --user start aidevdesk.service`).
- A merge does not move and you do not know why: `aidevdesk merge log <item>` shows what happened to it.

## Never

- Never edit the tracking database or its files by hand; only the `aidevdesk` commands.
- Never claim, pause or finish an item another live session owns.
