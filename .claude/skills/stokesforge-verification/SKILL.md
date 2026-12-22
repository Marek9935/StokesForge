---
name: stokesforge-verification
description: Verify a StokesForge change before delivering it — test in the right place, fmt, clippy, tests, Python tests, docs, English commit message. Use on « teste » (test), « vérifie » (verify), « c'est bon ? » (is it good?), « commit », « pousse » (push), « j'ai fini » (I'm done), and at the end of any implementation or fix.
---

A green `cargo test --workspace` does not prove what one assumes in this repo. This skill says what it does not prove.

## Steps

1. **Place the tests**: unit, integration, robustness, app logic, painted gesture, witness, reproduction: [references/test-placement.md](references/test-placement.md). Value bar for any new test: `audit-test`.
2. **Run the base checks** of `CLAUDE.md` § Commands. **Retour rounds (#515)**: only `cargo nextest run -p <touched crate>` plus the workspace clippy `cargo clippy --workspace --all-targets -- -D warnings` (never `-p` for clippy: a different feature set, and slower warm, 94 s against 28 s). `scripts/test-all.sh` runs once, on the commit to merge, as `aidevdesk test <n>` (it stamps the commit the merge requires); on a documentation-only branch it runs the short set (`docs/tests.md`, « Short run for documentation (#619) »). `Disk quota exceeded` on `/tmp` proves nothing about the code: put `TMPDIR` on disk (`docs/tests.md` § Using CI day to day) or ask the user to run `! cargo test …`; never merge first.
3. **Run what the change adds**: Python tests (test interpreter), ignored reproductions, targeted recalculation, licenses, screenshots, a real window: [references/checks-by-change.md](references/checks-by-change.md). A task that touches an off-default feature compiles and tests it explicitly, or it validates dead code.
4. **Check what `perimetre`'s review does not cover** (`.claude/skills/stokesforge-feature/references/agent-prompts.md` § Steps): `git status --short`, `git diff --stat`; never carry the user's untracked files or work in progress into a commit: `git add <path>` one by one, never `-A`, and say when a changed file does not come from the task. No test weakened, no architecture guard bypassed (`docs/tests.md` § Guards not to break), arbitrated limits still in place.
5. **Update the docs the change made wrong**: the module `//!` (the *why*), the `docs/` page (the *what*); the user manual `manual/src/` if the change is visible (`CLAUDE.md` § Conventions); routing files (`.claude/rules.md`, `CLAUDE.md`, `.claude/rules/`) if paths, scripts or boundaries moved; the skills concerned if a new rule was installed, in the same commit.
6. **Commit on the branch freely; the merge is the user's button.** The branch is never squashed nor rebased once shared. Message: `<domain>: <imperative verb> <object>` (`stokesforge-app: align window actions`). No merge request unless asked.
   - **Merge rule (#413).** Entries, answers, settling and the merge button are AIDevDesk's (`aidevdesk-trials`); here: a **visible** change (screen, gesture or text the user would see) gets trial entries, after the pre-trial when a gesture or a drawing changes ([references/trials.md](references/trials.md)). **Nothing visible to try** (docs, refactoring, internal cleanup): one review entry. Work left on the issue (a lot, a part of the scope) is never merged silently: `.claude/skills/aidevdesk-trials/SKILL.md` § Merge (`merge prepare --partial`); a partial merge says `Refs #<n>`.
   - **Sequence** (`.claude/skills/aidevdesk-trials/SKILL.md` § Merge). The click's `aidevdesk git deliver` also regenerates the manual screenshots (`before_merge`: `aidevdesk stokesforge screenshots`) when the branch touches the interface or the build (`crates/`, `assets/`, `manual/screenshots.json`, `Cargo.lock`), committed on the branch. Delivered: clean up (below).
   - **Integration line (#480)** (`--base <line>`, `CLAUDE.md` § Conventions): the issue closes only when the line lands in `main`; `main` reaches the line by a regular merge, never the other way. Landing a line is the user's decision (a form). A line in use is added to `[modules.gitlab-ci] branches` in `.aidevdesk.toml`. Details: `docs/v1-criteria.md` § Branches and versions.
   - **No CI polling** (`CLAUDE.md` § Conventions): a package's next sub-issue does not wait either. When the CI is read (`scripts/ci-status.sh`), a newer push cancels the running series (`ci.yml` concurrency): read the CI of the newest `main` that contains your commit (`git merge-base --is-ancestor`). A red `main` is reported and fixed first, whoever broke it.
   - **Release entries**: the release files come from the GitLab generic package `stokesforge/<version>` (never "GitHub Actions"): `aidevdesk release-download get <version> [--kind linux|windows|rpm|deb|manual]` puts them in `~/Downloads/StokesForge-<version>/`.
7. **Close the issues the diff settles**: the item's issue by the merge message (`.claude/skills/aidevdesk-trials/SKILL.md` § Merge); any other, `Closes #<n>` in a commit (« Refs » closes nothing) or `glab issue close <n>` citing the commit; check with `glab issue view <n>`. Report which issues are closed and which stay open. An issue that stays open **only because a release proves it**: skill `release-wait`, declared after the merge with the kind `rc` (an `-rcN` tag) or `final`.
8. **Report** three things without rounding: what changed, the checks **actually run** (not planned), the validation limits. A failing test is reported with its output; a skipped step is said. **Last line (#462), once merged, closed and cleaned up:** the user should not have to ask whether the conversation can go. Nothing left in this session (no open question, no « Retour », no next sub-issue, no other issue held): say in the interaction language that everything is done and `/clear` is safe. Something left: name it instead, without offering. Only the user can run `/clear`; never offer it before the merge.

## Clean up after a merge on `main`

The same after a merge into an integration line.

After the merge result `ok`, finish the item without waiting to be asked (`.claude/skills/aidevdesk-work/SKILL.md` § Finish, pause: `aidevdesk git finish <n>`) and name the freed colour in the report. Keep any undelivered work; untracked or modified files that block it are shown to the user, who decides. List the item's open sub-agents and its `backup-*` branches too.

- On « mets en pause #n »: commit, then `aidevdesk git pause <n>` (`.claude/skills/aidevdesk-work/SKILL.md` § Finish, pause); a paused item can still be tried (`aidevdesk stokesforge try <n>`).
- After the last sub-issue of a package has merged and its worktree is finished, mark the package done: `aidevdesk item done <parent>`.
- Confirm nothing remains and include the cleanup in the report; if it blocks, give the precise cause and keep what is left to deliver.

Only the finished task's temporary resources: never other work's branches or remote branches without an explicit request. A request to keep the worktree or the branch wins.

Done when the base checks and every check the change requires ran with their real result stated, the diff holds only the task's files, and the docs the change made wrong are updated.
