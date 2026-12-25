# Sheet: interface behaviour (fields, messages, greying, keyboard)

Read when placing a field, message, dialog, confirmation, greying, keyboard or mouse gesture, displayed number, long task or empty panel. `docs/interface-standard.md` is the single source; start at its rule index, then the gesture's section.

## Where the rule lives

- Rule index: `docs/interface-standard.md` § Rule index.
- A draft field of a target page is drawn through its `TargetPage` (`target_page::DraftFields`); a target pick (tab, row) is noted on the panel's `Pick` and applied after the page it governs is drawn, unless `Pick::refused`, so a typed number lands on its own target (#498, #706).
- Numeric fields, bounds, steps, wheel: `docs/interface-standard.md` § Numeric fields.
- Refused or clamped input: `docs/interface-standard.md` § Input refused or brought back.
- Decimal comma: `docs/interface-standard.md` § Decimal comma.
- Displayed numbers: `docs/interface-standard.md` § Number display.
- Text, in-place editing, Typst: `docs/interface-standard.md` § Text fields and in-place editing. A multi-line field in a scroll area calls `keeps_edit_on_scroll_bar_press` (S-T7, guard); the caret follow is S-T8: every `TextEdit` goes through `widgets/text_in_view.rs` (`text_in_view::add` / `show`, or `inplace_edit::show`) so a page scrolled away follows the caret, or carries `// CARET-IN-VIEW(#681): <why>` (guard `every_text_edit_goes_through_the_in_view_helper`).
- Field help, dimmed text: `docs/interface-standard.md` § Messages and help.
- Greyed and its reason: `docs/interface-standard.md` § Disabled.
- Keyboard, mouse, cursors: `docs/interface-standard.md` § Keyboard and mouse ; `docs/gestures.md` § The model.
- Long task, empty panel: `docs/interface-standard.md` § Long tasks and empty states.
- Building blocks in place / to come: `docs/interface-standard.md` § Building blocks and guards.
- A rule that looks wrong: `docs/interface-standard.md` § A rule that looks wrong.
- Overview: `docs/ui-principles.md` § 4. Nothing is greyed out or refused silently.

## Check

- [ ] each field, message or dialog reread against its section
- [ ] *planned* rules, building blocks and guards handled as `.claude/rules/app-ui.md` says (point behavior standard, #217)
- [ ] number typed by `number_field`, displayed by `number_format`, read by `parse_input`
- [ ] every greyed element says why (`.on_disabled_hover_text`)
- [ ] no `.weak()` on a dialog's main content
