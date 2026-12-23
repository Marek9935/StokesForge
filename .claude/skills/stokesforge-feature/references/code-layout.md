# Sheet: where UI code goes

Read when adding or moving code in `stokesforge-app` (new surface, menu, window, building block, test, guard) or splitting a giant function.

## Where the rule lives

- Module → role table: `docs/application/shell-and-code.md` § Code split.
- Layout rules (one module per surface, explicit imports, `app.rs` = orchestration, tests follow their code): `.claude/rules/app.md` § Application (`stokesforge-app` and `stokesforge-app-state`): building blocks and guards, first point "`app.rs` split".
- In-place splitting, witnesses: `docs/tests.md` § Re-split of interface functions (#124) ; the agent pipeline: [agent-prompts.md](agent-prompts.md).
- Guards that read the code (single reader): `docs/tests.md` § Guards not to break.

## Check

- [ ] drawing and events in the surface module; nothing new in `app.rs` beyond orchestration
- [ ] new surface: explicit imports, `//!` header, row added to the table of `docs/application/shell-and-code.md`
- [ ] visibility `pub(super)` at most (imports: guard `no_global_import_outside_tests`)
- [ ] a restructuring is its own commit, without changing egui IDs or event order
- [ ] a test moves with its code; a guard whose function was renamed is updated, not bypassed
