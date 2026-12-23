---
name: aidevdesk-trials
description: "Hand a change to the user with AIDevDesk trial entries (`aidevdesk trial add`), settle returned ones, store the merge (`aidevdesk merge prepare`). Use when a change is ready to try or to merge."
---

# Handing a change to the user with trial entries

A trial entry is a short guided test the user runs by hand on the real application: where to go, what to do, what
they must see, and the command that launches your change. The user marks it OK, returned (not OK, with a comment or a
screenshot), or OK with an idea. The user checks what your entries point at: aim them at what could be wrong.

## Writing entries

`aidevdesk trial template` prints a complete example entry file with every field: start from it.

- One route per entry, a few minutes each; at most `max_open_trials` (default 5) unmerged entries per item.
- `goal`: one line, what this route tests. `steps`: imperative, "gesture → what you must see". `expect`: what
  makes it OK. `around`: what else is worth poking nearby (at least one entry with a `try` has it; a batch of review entries needs none).
- `try`: the command that opens your change without merging: the project's `[commands] try` with `{args}` filled in,
  if it has one (`trial add` may dry-run it and refuse a broken one). Test it yourself first. **Every entry needs
  one**: an entry without `try` is not watched (it never wakes you, does not count for the merge button, and does
  not let `--wait user` through).
- `kind: "measure"`: something the user must do before you code (a measurement on their machine); its `try` is the
  command to run first.
- Plain language, no code words (not in a review, below).
- **Nothing visible to try** (docs, refactoring, internal cleanup): post one `kind: "review"` entry instead of an
  invented test: `summary` (what you did), `decisions` (architecture, trade-offs: what the user may push back on),
  `checked` (what you verified yourself, tests run). No `try`. It is watched like any entry, so the user's OK or
  return counts for the merge. Never both a fake test and a review for the same change.

```sh
aidevdesk trial add <item> trials.json      # prints the entry ids
aidevdesk item set <item> --state trial --what "waiting for the trials" --wait user --waiting "routes 1 and 2"
# end your turn: returned entries wake you once the user has stopped answering for a few minutes
```

## Reading answers

```sh
aidevdesk trial list --item <item>          # status, comments, ideas, screenshot paths
```

- **Returned**: read the comment and look at every screenshot. Fix, then file it as handled with the fixing commit:
  `aidevdesk trial settle <id> --commit <sha> [--note "…"]`. If the fix changes what to try, add a new entry.
- **OK + idea**: not a defect. Do it now if small and in scope, else note it for a ticket; then settle it with a
  note saying which.
- Remove an entry only if it is wrong or obsolete: `aidevdesk trial remove <item> <id> [--answered]`.

## Merge

Once your entries are posted and everything is committed on the item's branch: you need not wait for the user's
OK. Stored while entries are still to validate, the merge becomes ready by itself at the last OK, and the user
validates and merges in one click ("Validate and merge"); a returned entry drops it: fix, settle, `merge prepare`
again. Refused while a returned entry is not settled. The branch must be on record: `aidevdesk git start` records
it; otherwise `aidevdesk item claim <item> --branch <name>`.

The message's first line is `Merge #<item>: <what the change does>` (for a group, the group's item); the rest
says what changed and why. If the project requires tested commits, run its tests on the final commit first.

**Work left on the item?** Even when the user says "merge", an item whose work is not finished (a second lot, a
sub-item, a postponed part) is not merged silently: tell the user what remains and ask why merge now, then store
with `--partial "<what remains, and why merge now>"`; the merge card shows it, so the click is informed. With
`[policy] require_close`, `merge prepare` refuses a message that neither closes the item (`Closes #<item>`) nor has
`--partial`; an item that stays open by design (a module closes it after a release) takes `--partial` with that
reason.

```sh
aidevdesk test <item>                        # the project's test command on the worktree's HEAD, stamped if green
aidevdesk merge prepare <item> message.txt   # stores the merge message, once; the Merge button appears on the page
                                             # [--partial "<what remains, and why merge now>"]
aidevdesk item set <item> --state merge --what "waiting for the merge click"
# end your turn
```

**Prepare once, then end your turn**, also at night before the user has looked. The user clicks Merge, maybe for several items in one visit; the hub then
merges them one after the other, in order, per target branch: it brings the target into your branch and tests again
by itself when the target moved. You wait for nothing and do nothing meanwhile: never merge by hand, never poll.
You are woken only twice:

- **Failed** (conflict, red tests, the branch moved...): read the reason and the log path given, fix it, run
  `aidevdesk test <item>`, then `merge prepare` again. A conflict with the target: `aidevdesk git sync <item>`,
  resolve the listed files, `aidevdesk git sync <item> --continue`, then test and `merge prepare` again; never merge
  the target by hand or in a temporary clone. The user's click is kept when no trial entry changed since;
  if one did, the line says "approval void" and the user must click again.
- **Delivered**: finish the item (`aidevdesk git finish <item>` in the default flow) and report.

Also:

- "based on #N (declared), not merged into <target> yet: it merges after #N": your branch is stacked on #N's.
  Nothing to do: yours merges once #N is delivered, and the other merges do not wait for it. "base #N finished
  without merging": its commits go in with yours. "your branch carries #N's commits": declare the base
  (`aidevdesk item base <item> N`) or, if it does not depend on them, `--not-stacked N --reason "..."`.
- Going back to work after `merge prepare`: `aidevdesk merge withdraw <item>` takes your merge out of the line.
- A commit on the branch after `merge prepare` makes the run fail ("the branch moved"): `merge prepare` again.
- A change of a trial entry after the user's click voids the click: tell the user, in your message, that the merge
  needs a new click.
