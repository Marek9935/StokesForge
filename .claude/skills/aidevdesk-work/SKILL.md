---
name: aidevdesk-work
description: "Work-item lifecycle in AIDevDesk-tracked projects (`.aidevdesk.toml`): claim, colour tag, `aidevdesk item set`, waiting for the user, finish, failing `aidevdesk` commands. Use at the start of every coding session there."
---

# Working on an item with AIDevDesk

The user follows parallel sessions on one local page (`http://127.0.0.1:8440/p/<project>/`): each work item has a
colour, and the page shows whose turn it is. What you declare is what the user sees: keep it true, short and current.

## Start

```sh
aidevdesk git start <item> --title "short name"     # default flow: branch item/<item>-<slug>, worktree, claim
aidevdesk item claim <item> --title "short name" [--worktree DIR --branch NAME]   # after the project's own start script
```

Use the project's `[commands] start` (`.aidevdesk.toml`) when it is not `aidevdesk git start`, then claim unless it
claimed for you. Work in the printed worktree.

The command prints your colour. Start every message about the item with its tag: `🟦 #<item> short name`. All colours
taken: the claim fails; tell the user, never pause someone else's item.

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
  entries are OK, run `merge prepare` at once. If it answers "queued: waiting for #N's merge", end your turn; when
  woken with "your turn", bring the target into your branch, `aidevdesk test`, then `merge prepare` again, once.
  A branch stacked on another item's branch (you merged it in) runs `merge prepare` too once its entries are OK:
  it queues behind that item. Never wait by hand with `--wait dependency` for a merge.
  A finished item holds a colour and its build folder: free them.

## Waiting for the user

After `aidevdesk form pose`, `aidevdesk trial add` or `aidevdesk merge prepare`, **end your turn** with a short
message. A hook keeps a wait running and wakes you with the events once the user's answers are worth acting on (a
finished form, a merge click or result, a batch of trial results). Do not poll, do not sleep. On wake-up, read them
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
