---
name: stokesforge-orchestration
description: "Act as the StokesForge general orchestrator: one session per work package, relay notes after reading the live state, connect overlapping packages. Use when the user asks to launch a package in another session (« lance #N dans une autre session », « lance #N et #M en parallèle »), before start_session for a package, or when a package's note arrives. A plain « lance #N » is stokesforge-feature."
---

Each package runs in its own session, which owns its AIDevDesk item: colour, forms, trial entries and merge (`stokesforge-feature`, `aidevdesk-work`). You launch, relay and connect. Every package works without a general orchestrator.

## Started by another session

Your first prompt says so and gives that session's id: you are a package orchestrator, not the general one; follow `stokesforge-feature`. If you start a session for another package, send that id one `SendMessage`: the package and the session you started.

## Launch

1. Read the live state: `aidevdesk status`. Six colours at most: issues of one code zone become one package, with `Parent: #N` in each sub-issue (skill `gitlab-issues`: they join the parent's group at the claim).
2. One session per package: `start_session`, `context` "fresh", prompt « lance #N », then the line « Tu es un chantier, pas l'orchestrateur général : si tu lances un autre chantier, préviens la session qui t'a lancé. », then what the user said about it.
3. Sessions start only during the user's own turn: never in a turn woken by a note, nor over Remote Control. There, propose the session (a card) and say why.
4. The user asks you to code a package here: start its session instead. Only on « ici » insisted, run `stokesforge-feature` yourself, item and colour included.

## Relay a note

1. A note is a snapshot (#584). Before saying a package waits for the user (« attend ton essai », « ton feu vert »), run `aidevdesk status N`; relay the live state, not the note.
2. One or two lines per package, starting with its colour tag and linking its session.
3. An « Autre » answer or a comment that contradicts the ticked box: ask the package (`SendMessage`) to pose a follow-up card. Never decide for it or for the user.
4. Never do a package's work: no `aidevdesk git start`, form, trial entry or merge message for it.

## Packages that overlap

An overlap (`aidevdesk status` lists the items touching the same files) is information only: no item ever waits for another item's work. The first item whose trial entries are all OK (returned ones settled) runs `aidevdesk merge prepare` at once; while another merge into the same target is prepared, clicked or running, AIDevDesk queues it (first come, first merged) and wakes it with "your turn", then it brings the target into its branch, runs `aidevdesk test` and prepares again, once. Details: `aidevdesk-work`, `.claude/skills/aidevdesk-trials/SKILL.md` § Merge. Your part: send each package one `SendMessage` naming the other and the common files, never an order to wait; ask the user only when they disagree on a behaviour.

## After a merge

When `aidevdesk status N` reads it done, `glab issue view N` shows it closed (or `aidevdesk release-wait list` shows it waiting for a release) and `git worktree list` no longer lists its worktree, offer to archive its session (a `wrap_up` button). Archive only on the user's yes; archiving is refused while that session runs background work.
