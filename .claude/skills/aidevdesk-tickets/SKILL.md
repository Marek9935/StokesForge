---
name: aidevdesk-tickets
description: "Read, create and update the project's tickets with `aidevdesk ticket` (numbers, scoped labels, close, sync). Use when a task mentions a ticket number, when you find a defect or idea outside your item, or before reporting work."
---

# Tickets in an AIDevDesk project

The project's tickets live in its git repository (stored by git-bug, outside every branch) and show on the Board tab
of the project page. A work item whose id is a ticket number (item `42`, `0042`, `42b` → ticket #42) is that
ticket's work: the board shows it in progress, paused or waiting for the user by itself. Use only
`aidevdesk ticket …`, never `git bug` directly.

## Reading

```sh
aidevdesk ticket show 42                 # title, state, labels, body, comments, its work item
aidevdesk ticket list [--label L]… [--state open|closed|all] [WORDS]
```

Read the ticket before starting its item; its body is the brief.

## Writing

```sh
aidevdesk ticket new --title "short title" --label area::screen --body-file body.md      # prints #N
aidevdesk ticket label 42 +priority::high -waiting::decision
aidevdesk ticket comment 42 --body "what was found, decided or done"
aidevdesk ticket edit 42 --body-file body.md           # rewrites the body: keep what was there
aidevdesk ticket close 42                              # or reopen
```

- `scope::value` labels hold one value per scope: adding `priority::high` replaces the other `priority::*`. Use
  the scopes and labels the project already uses (`aidevdesk ticket list` shows them); do not invent new scopes.
- Something outside your item (a defect, an idea from a trial, a follow-up): create a ticket rather than doing it,
  and name it in your report.
- Close a ticket when its work is merged; say in a comment what was done and where (commit, merge).
- Do not touch tickets other sessions are working on (their item is live: `aidevdesk status`).

## Sync and problems

- `aidevdesk ticket sync` pulls then pushes the tickets to the project's remote. Only when the user asks for it:
  it publishes the tickets.
- "duplicate number" (two clones gave the same number): follow the command it prints (`ticket renumber`).
- "two values for priority" after a sync: ask the user which one, then set it with `ticket label`.
- "git-bug is not installed": tell the user (`aidevdesk doctor`); do not install it yourself.
