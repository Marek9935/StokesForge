---
name: stokesforge-orchestration
description: "Act as the StokesForge general orchestrator — start one session per work package, relay each package's note after reading the live state, introduce packages that touch the same files, offer to archive a delivered package's session. Use when the user asks this session to launch a work package in another session (« lance #N dans une autre session », « lance #N et #M en parallèle », « ouvre une session pour #N »), before any start_session for a package, and when a package session's note arrives. Not for a plain « lance #N » worked here: that is stokesforge-feature."
---

Each package runs in its own session, which owns its colour, forms, trial and merge (`stokesforge-feature`). You launch, relay and connect. Add nothing to the scripts that needs you: every package works without a general orchestrator.

## Started by another session

Your first prompt says so and gives that session's id: you are a package orchestrator, not the general one; follow `stokesforge-feature`. If you start a session for another package, send that id one `SendMessage`: the package and the session you started.

## Launch

1. Read the live state: `python3 scripts/suivi.py status`. Six colours at most: issues of one code zone become one package, with `Parent: #N` in each sub-issue. How: `.claude/skills/stokesforge-verification/references/suivi.md` § Work packages and worktrees
2. One session per package: `start_session`, `context` "fresh", prompt « lance #N », then the line « Tu es un chantier, pas l'orchestrateur général : si tu lances un autre chantier, préviens la session qui t'a lancé. », then what the user said about it.
3. Sessions start only during the user's own turn: never in a turn woken by a note, nor over Remote Control. There, propose the session (a card) and say why.
4. The user asks you to code a package here: start its session instead. Only on « ici » insisted, run `stokesforge-feature` yourself, colour included.

## Relay a note

1. A note is a snapshot (#584). Before saying a package waits for the user (« attend ton essai », « ton feu vert »), run `python3 scripts/suivi.py status N`; relay the live state, not the note.
2. One or two lines per package, starting with its colour tag and linking its session.
3. An « Autre » answer or a comment that contradicts the ticked box: ask the package (`SendMessage`) to pose a follow-up card. Never decide for it or for the user.
4. Never do a package's work: no `chantier.sh`, form, trial entry, merge message or `deliver.sh` for it.

## Packages that overlap

`suivi.py status` prints `overlap: #A ↔ #B: …`. Send each package one `SendMessage` naming the other and the common files. They agree on the order: the first ready delivers, the other merges its branch early and drops duplicates (stacking: `stokesforge-feature`). Ask the user only when they disagree on a behaviour.

## After a merge

When `suivi.py status N` reads `done: … merged as …`, `glab issue view N` shows it closed and `git worktree list` no longer lists `feature<n>`, offer to archive its session (a `wrap_up` button). Archive only on the user's yes; archiving is refused while that session runs background work.
