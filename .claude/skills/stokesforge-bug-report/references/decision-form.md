# Asking the user to decide: the decision form

Used by every skill that asks questions (feature, bug report, bug fix, commands). The user is not a developer and is dyslexic: they arbitrate **observable behaviour**, never code structure, and decide best one card at a time, in short bullets with a sketch.

## When to ask

Ask, in one start batch, before freezing a classification, a report or code, when:

| Situation | Why |
|---|---|
| the request does not say the behaviour **at the edges** (last column, empty selection, detached window, mixed column) | most round trips hide there |
| doing it **breaks an existing gesture** | the user must know what they lose, before |
| a code comment says "deliberate choice" but the request **differs from the rejected option** | a comment closes one alternative, not all |
| the request has several plausible readings that do not cost the same | price the options, let them choose |
| the scope is fuzzy (« revoir toute la logique de X ») | a fix and a redesign diverge there |
| the symptom cannot be reproduced without their screenshot or file | guessing produces a false report |

State what is already established and give concrete options (cost, risk, what breaks), recommendation first. Never an open question that hands the work back. What has an obvious default is not asked: choose it, say so in one line, move on.

"Faithful to what you chose before" is not an argument for an option, unless a general interface rule (`docs/interface-standard.md`, `docs/menus.md`) imposes the consistency. Challenge earlier answers that lead somewhere doubtful (a one-entry submenu…), and check a menu mockup against the submenu rule (`docs/menus.md` § Rules) before proposing it.

Before offering options on an architecture choice, give the figures the user decides on: memory cost, development cost (how many mechanisms to write), and whether the bugs would be detectable. Each card reads on its own: no bare code (« C2 », « A ») without its question; the user does not remember them. Read the user's answers **before** launching any search agent.

Architecture choices are shown as step-by-step concrete scenarios (one gesture, what each actor does at each step), never as bare `A -> B -> C` arrows; answer the user's fears with a measurement, not an argument; separate what the user wants (they decide) from the technique that delivers it (you recommend and explain). Read the free comments before the ticked boxes. The user dictates: « tag » may mean a GitLab label or a version tag, write which one in full on the cards.

**Channel.** The decisions of a work package, start form and follow-up, are always an AIDevDesk decision form, even for one question (`aidevdesk-forms`: `aidevdesk form template`, `form pose`, `form answers`). `AskUserQuestion` stays only for a quick yes/no on process outside a work package. Never a list of questions in the terminal. The form is written in the interaction language (`CLAUDE.md`).

## When: one start batch, one follow-up batch (#413)

- **Start**: every decision known before coding goes in **one** form of **at most 8 cards** (#520, `[policy] max_form_cards`; `tech` and list cards count; the cap is per form), posed once `perimetre` has returned (its `changes behaviour` edge cases become cards; `stated by the issue` and `obvious default` are not asked, the default is said in one line). Over 8 cards: two forms, the essentials first, the second after the first is finished. Each card of a joint form names its issue (number and short name) in its title or context. **Sibling issues on one mechanism share one joint form**: first a « rule across issues » card (the one choice that holds for all), then the list card, then the cards of each issue (`.claude/skills/stokesforge-feature/references/ui-exploration.md` § Sibling issues on one mechanism). **First card, always: the list card « je fais ceci sauf objection »** (`kind: "list"`, no priority, first in the file; the page shows it first): its **first line is the understanding** (what the issue asks, in one line); the other lines are what you will do anyway (obvious defaults, choices followed 90 % of the time). The user marks a line « à discuter » or leaves it. A line marked « à discuter » that the code depends on (the understanding line, or a choice the code needs): do not code that part; pose the follow-up form **at once** with those lines as real cards (within the cap) and code the rest meanwhile. Other marked lines wait for the normal follow-up. Lots that no answer can change (no answer can alter their files or behaviour) start when the form is posed; the report and `aidevdesk item set <n> --what` name the running lots. A work split inside one issue is called a step with a trial on the cards, never a « livraison »: one issue, one merge.
- **Follow-up**: a question born during coding is not decided silently and not asked at once. It waits for the **single follow-up form**: at the trial when the change is visible, before the merge otherwise. Work that does not depend on the answer goes on meanwhile.
- The orchestrator decides the purely technical choices alone only if the user said so for that kind of choice; by default everything is asked, technical cards grouped last.

## How to ask

- **The decisions of a work package** (start form and follow-up form), even a single question: an AIDevDesk decision form (`aidevdesk form pose <n> form.json`; it appears on the project page, `http://127.0.0.1:8440/p/stokesforge/`). Then end the turn: « I'm done » on the page wakes the agent.
- **`AskUserQuestion`** only for a quick question outside a work package's decisions (a yes/no on process): one question, 2 to 4 options, recommendation first with « (Recommandé) » ("(Recommended)" in the interaction language), advantage and drawback in each description.

The page's own wording follows AIDevDesk; the cards are written in the **interaction language** (`CLAUDE.md`, "Interaction language"). Interface texts appear in English, as on screen.

## Each card of the form, in this order

1. **Question** (`title`): short, with `priority` (1 risk of loss or silent trap, 2 visible inconsistency, 3 polish) and `code` (`R1`, `N4`…).
2. **Contexte** (`context`): where and when the user meets the case (window, gesture, concrete example) and the **related decisions** by code. Never assume they remember the screen or an earlier answer.
3. **Aujourd'hui (avant)** (`now`): what the software does now, **checked in the code**, with a sketch.
4. **«Les choix (après)»** (`options`): recommendation first; each option has "after" bullets (`points`), a `sketch` when drawable, a `plus` line and a `minus` line — for every option, recommendation included.
5. « Autre / à discuter » and a free comment (built into the page).

**Plain-language check** (6 cards were not understood in 12 days, #455), before posing, for every sentence of the card:

1. At most 12 words per bullet.
2. One idea per bullet.
3. The window or the gesture is named; no function, file or type name (`form pose` refuses snake_case, `::`, file names, backticks in the card texts).
4. The options differ by what the user **sees**, not by how the code does it.
5. Read it aloud once: if you stumble, cut it.

## Building the form

1. Start from `aidevdesk form template` (every field), in a JSON file in the scratchpad: `title`, `intro` (the issues of the batch; a sequence as plain-text steps when it helps), `cards`.
2. `kind`: `look`, `gesture`, `syntax`, `other` (default), `tech` or `list`. A list card has `lines` and no `options`; each line can be marked « to discuss » with a comment. Order: look, gesture, syntax and other first (by priority), then the `tech` cards, shown last.
3. Start form of a **package** (a parent with sub-issues, #419): one form for the whole package on the parent's item; the first card is the understanding card, the second the list and order of the sub-issues (the user removes, adds or reorders), then the cards grouped by sub-issue, each title naming `#<sub>`.
4. Sketches are plain text (`sketch` in `now` and in each option): a few lines drawing the window, the field, the button, aligned in a monospace block. A new window gets one.
5. `aidevdesk form pose <n> form.json` refuses a second open form, more than 8 cards, a list card without lines, code words in the card texts, and a card repeating a question answered in a withdrawn form; `--force` overrides each, with the reason in the report.
6. A new batch of decisions is a **new** form, posed after the previous one is finished; an unwanted open form is withdrawn first (`aidevdesk form withdraw <id> [--answered]`). **Before posing a replacement for a withdrawn form, read its answers (`aidevdesk form answers <id>`) and reuse them**: do not ask again what was answered.

## After the answers

1. Read them: `aidevdesk form answers <id> [--json]` (usable after a `/clear`; `aidevdesk form list --open --item <n>` finds the id). Do not ask the user to say they finished, and do not read the answers before, unless asked. Open every screenshot an answer lists.
2. Cross-check them against each other and against `CLAUDE.md` and `docs/`: look for **inconsistencies**.
3. For each choice that is not the recommendation: state its drawback and propose an adjustment that keeps its intent.
4. An « Autre » that needs context: fetch it in the code, then ask again.
5. Remaining questions: they wait for the single follow-up form (see « When: one start batch, one follow-up batch »), not for a new round per question.
6. Record the decisions in the issues (« **Cohérence** » line) or the docs concerned. No code without an explicit request.
