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

**Channel.** The decisions of a work package, start form and follow-up, are always an AIDevDesk decision form (`aidevdesk-forms`), even for one question; never a list of questions in the terminal. `AskUserQuestion` stays only for a quick yes/no on process outside a work package: one question, 2 to 4 options, recommendation first with « (Recommandé) » ("(Recommended)" in the interaction language), advantage and drawback in each description. Cards are written in the interaction language (`CLAUDE.md`); interface texts appear in English, as on screen.

## When: one start batch, one follow-up batch (#413)

- **Start**: every decision known before coding goes in **one** form (card cap: `aidevdesk-forms`, `[policy] max_form_cards` = 8 here, #520), posed once `perimetre` has returned (its `changes behaviour` edge cases become cards; `stated by the issue` and `obvious default` are not asked, the default is said in one line). Over 8 cards: two forms, the essentials first, the second after the first is finished. Each card of a joint form names its issue (number and short name) in its title or context. **Sibling issues on one mechanism share one joint form**: first a « rule across issues » card (the one choice that holds for all), then the list card, then the cards of each issue (`.claude/skills/stokesforge-feature/references/ui-exploration.md` § Sibling issues on one mechanism). **First card, always: the list card « je fais ceci sauf objection »** (`kind: "list"`, no priority): its **first line is the understanding** (what the issue asks, in one line); the other lines are what you will do anyway (obvious defaults, choices followed 90 % of the time). The user marks a line « à discuter » or leaves it. A line marked « à discuter » that the code depends on (the understanding line, or a choice the code needs): do not code that part; pose the follow-up form **at once** with those lines as real cards (within the cap) and code the rest meanwhile. Other marked lines wait for the normal follow-up. Lots that no answer can change (no answer can alter their files or behaviour) start when the form is posed; the report and `aidevdesk item set <n> --what` name the running lots. A work split inside one issue is called a step with a trial on the cards, never a « livraison »: one issue, one merge.
- **Follow-up**: a question born during coding is not decided silently and not asked at once. It waits for the **single follow-up form**: at the trial when the change is visible, before the merge otherwise. Work that does not depend on the answer goes on meanwhile.
- The orchestrator decides the purely technical choices alone only if the user said so for that kind of choice; by default everything is asked, technical cards grouped last.

## Each card of the form, in this order

1. **Question** (`title`): short, with its `priority` (`aidevdesk-forms`) and a `code` (`R1`, `N4`…) that the related cards cite.
2. **Contexte** (`context`): where and when the user meets the case (window, gesture, concrete example) and the **related decisions** by code. Never assume they remember the screen or an earlier answer.
3. **Aujourd'hui (avant)** (`now`): what the software does now, **checked in the code**, with a sketch.
4. **«Les choix (après)»** (`options`): recommendation first; each option has "after" bullets (`points`), a `sketch` when drawable, a `plus` line and a `minus` line — for every option, recommendation included.
5. « Autre / à discuter » and a free comment (built into the page).

**Plain-language check** (6 cards were not understood in 12 days, #455), before posing, for every sentence of the card:

1. At most 12 words per bullet.
2. One idea per bullet.
3. The window or the gesture is named; no function, file or type name.
4. The options differ by what the user **sees**, not by how the code does it.
5. Read it aloud once: if you stumble, cut it.

## Building the form

1. Start from `aidevdesk form template` (`aidevdesk-forms`), in a JSON file in the scratchpad; `intro` names the issues of the batch (a sequence as plain-text steps when it helps).
2. `kind`: `look`, `gesture`, `syntax`, `other` (default), `tech` or `list`. Order: look, gesture, syntax and other first (by priority), then the `tech` cards.
3. Start form of a **package** (a parent with sub-issues, #419): one form for the whole package on the parent's item; the first card is the understanding card, the second the list and order of the sub-issues (the user removes, adds or reorders), then the cards grouped by sub-issue, each title naming `#<sub>`.
4. Sketches are plain text (`sketch` in `now` and in each option): a few lines drawing the window, the field, the button, aligned in a monospace block. A new window gets one.
5. Posing, replacing or withdrawing a form, its checks and `--force`: `.claude/skills/aidevdesk-forms/SKILL.md` § Pose, read, withdraw

## After the answers

1. Read them as `aidevdesk-forms` says (after a `/clear`, `aidevdesk form list --item <n>` finds the id). Open every screenshot an answer lists.
2. Cross-check them against each other and against `CLAUDE.md` and `docs/`: look for **inconsistencies**.
3. For each choice that is not the recommendation: state its drawback and propose an adjustment that keeps its intent.
4. An « Autre » that needs context: fetch it in the code, then ask again.
5. Remaining questions: they wait for the single follow-up form (see « When: one start batch, one follow-up batch »), not for a new round per question.
6. Record the decisions in the issues (« **Cohérence** » line) or the docs concerned. No code without an explicit request.
