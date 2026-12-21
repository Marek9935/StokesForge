---
name: release-wait
description: "Declare that an item can only be proven by a release (rc or final tag): `aidevdesk release-wait add`. Use when you merge something that a published release must prove."
---

# Items that a release must prove

Some changes cannot be checked before the merge: only a published release (a tag whose build succeeded) proves
them. Do not close the issue, and do not leave the proof to memory: declare the wait after the merge.

```sh
aidevdesk release-wait add <item> <kind>     # kind: a key of the project's `kinds` setting (rc, final…)
aidevdesk release-wait list                  # what waits, and for what
aidevdesk release-wait remove <item>         # the wait was a mistake
```

- The merge message must not close the issue (no `Closes #N`): the module closes it when the user says OK, if the
  project asked for that. Store it with `aidevdesk merge prepare <item> <file> --partial "closes when <kind>
  proves it (release-wait)"` (`<kind>`: rc, final…): the merge card tells the user the issue stays open, and a
  project with `[policy] require_close` refuses the merge without it.
- Declare the wait after the merge: only tags created after the declaration count.
- When the matching release is published the module adds a trial entry to the item by itself; the user answers it
  on the page. Nothing to do on your side: do not write that entry yourself.
- A returned entry keeps the wait going; the next matching release gets a new entry. Settle the returned entry
  (`aidevdesk trial settle`) once you handled it.
