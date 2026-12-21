---
name: aidevdesk-forms
description: "Ask the user decisions with an AIDevDesk decision form (`aidevdesk form pose`): when, writing the cards, reading answers. Use when work in an AIDevDesk-tracked project needs the user's choices."
---

# Asking the user with a decision form

A decision form shows your questions on the tracking page, one card per decision, the options side by side and your
recommendation first. The user answers when they have time (with screenshots if needed), may skip a card ("later"),
and presses "I'm done". The answers stay on record.

## When

- At the start of an item: confirm what you understood (a list card) and settle the choices that change the work.
- Before a choice the user would notice (look, gesture, wording, behaviour) or that is hard to undo.
- Not for what the code or the docs answer, nor for one trivial yes/no.

## Cards

`aidevdesk form template` prints a complete example form with every field: start from it.

- One decision per card, at most `max_form_cards` cards (default 8; a list card counts as one).
- Open with a `list` card "What I understood" at the start of an item.
- 2-4 options per card; **the first is your recommendation**. `plus` / `minus` when the trade-off is not obvious.
- `now` says what happens today, with a sketch when layout matters.
- `priority`: 1 risk of loss or silent trap, 2 visible inconsistency, 3 finish. `kind: tech` is shown last.
- Plain language: say what the user sees and does, never code. Bullets under about 20 words. The check refuses
  backticks, `::`, `snake_case` and file names in shown text (sketches excepted); never change `plain_language`
  under `[policy]` yourself.

## Pose, read, withdraw

```sh
aidevdesk form pose <item> form.json        # prints the form id and its page link; then end your turn
aidevdesk form answers <form-id>            # once woken; --json for the full records
```

- One open form per item. To replace it: `aidevdesk form withdraw <id>` (`--answered` once you have read its
  answers). A finished form needs no withdrawal.
- Never ask again a question answered in a withdrawn form (`form pose` names those forms).
- "later" is not a decision: carry it as an open point, never as the recommendation.
- "other", or a list line marked "to discuss", with a comment: follow the comment, or ask in the next form if unclear.
- Every check yields to `--force`; use it only with the reason stated in your report.
