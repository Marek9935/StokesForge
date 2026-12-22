# Project skills

Each folder holds a `SKILL.md`: its `description` is the trigger, its body the steps, its `references/` the detail read on demand. Skills use the docs, they never copy them: `docs/README.md` routes, `.claude/rules.md` says what to load, `.claude/rules/` holds the rules by domain (path-scoped files).

| Skill | For | Triggers on |
|---|---|---|
| [`stokesforge-feature`](stokesforge-feature/SKILL.md) | implement a feature end to end | a change to make in the repo; « lance #N » or a work package named in plain words |
| [`stokesforge-bug-report`](stokesforge-bug-report/SKILL.md) | triage feedback into GitLab issues | « ça plante », a batch of remarks, an issue |
| [`stokesforge-bug-fix`](stokesforge-bug-fix/SKILL.md) | fix: reproduce first, repair at the cause | an explicit request to fix in the code |
| [`stokesforge-command`](stokesforge-command/SKILL.md) | add an undoable command | any mutation of the project |
| [`stokesforge-rendering`](stokesforge-rendering/SKILL.md) | plots, axes, export, Typst | `stokesforge-render*`, a visual symptom |
| [`stokesforge-import`](stokesforge-import/SKILL.md) | instrument files, recipes, preview | a badly read CSV/TXT/ASC |
| [`stokesforge-python`](stokesforge-python/SKILL.md) | script runner, `pyst`, console | a script, the console, a Python test |
| [`stokesforge-ui-texts`](stokesforge-ui-texts/SKILL.md) | visible texts by the glossary | any label, tooltip or message |
| [`stokesforge-verification`](stokesforge-verification/SKILL.md) | test placement, checks, commit | « vérifie », « commit », end of a task |
| [`run-stokesforge`](run-stokesforge/SKILL.md) | launch, drive and capture the real app on an invisible screen | « lance l'app », « screenshot » |
| [`stokesforge-orchestration`](stokesforge-orchestration/SKILL.md) | general orchestrator: one session per package, relay, overlaps | « lance #N dans une autre session », a package's note |
| [`stokesforge-explain`](stokesforge-explain/SKILL.md) | answer a chemist: features, architecture, concepts in plain words, diagrams | « vulgarise », « fais-moi un schéma », « est-ce que je peux… », « comment ça marche » |

## How they chain

```text
question ──► stokesforge-explain
symptom  ──► stokesforge-bug-report ──(explicit request)──► stokesforge-bug-fix ──┐
launch in another session ──► stokesforge-orchestration ──(one session per package)──► stokesforge-feature
request  ──► stokesforge-feature ──► command / rendering / import / python / ui-texts ──┴─► stokesforge-verification ──► pre-trial if a gesture or drawing changes ──► trial entries ──► merge (the user's button, once every entry is OK)
```

`run-stokesforge` sits beside verification for any change to see or handle in the real app; its screen is invisible, so agents run in parallel, and a change of gesture or drawing gets a pre-trial by an agent in the real app before the user's trial (`stokesforge-verification/references/trials.md` § Pre-trial). The workflow around them is AIDevDesk's (`.aidevdesk.toml`, the `aidevdesk-*` skills copied here by `aidevdesk project init`): `aidevdesk-work` (an item per GitLab issue, its worktree and colour, `aidevdesk status`), `aidevdesk-forms` (asking the user: one start form, one follow-up form, always a form even for one question; StokesForge's card rules: [`stokesforge-bug-report/references/decision-form.md`](stokesforge-bug-report/references/decision-form.md)), `aidevdesk-trials` (trial entries, `aidevdesk stokesforge try <n>` opens a change on the user's screen, the page's merge button merges), `aidevdesk-builds` (the shared build queue); module skills `gitlab-issues` (sub-issues) and `release-wait` (a change a release proves). `aidevdesk-tickets` does not apply: tickets are GitLab issues. Delegation (agents `perimetre` and `recherche` in `.claude/agents/`): `CLAUDE.md`, "Delegation and model choice".

## Keeping them true

- The skills synced from AIDevDesk are never edited here: `.claude/rules.md` § AIDevDesk skills.
- A change that installs a new rule updates the skills concerned in the same commit (`CLAUDE.md`, « Conventions »); a skill that notes a deviation says it must be fixed, never that it exists.
- A user-visible feature updates the manual `manual/src/` in the same commit (`CLAUDE.md`, « Conventions »); `stokesforge-feature` and `stokesforge-verification` carry the step.
- A skill cites a path where the code lives now. References such as "`x.md` § Title" are checked by `crates/stokesforge-arch-guard/tests/skill_references.rs`, which also refuses an unlinked `references/` file and a description a YAML parser would cut (unquoted ` #` or `: `), longer than 1024 characters or holding a tag.
- A new skill earns its place when a domain has traps that raise no error; otherwise `.claude/rules.md` is enough. Format and description rules: `skill-manager` (50–1024 characters, precise trigger terms, one skill per trigger).
