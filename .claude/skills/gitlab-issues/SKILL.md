---
name: gitlab-issues
description: "How sub-issues are declared so AIDevDesk groups them under the item you claim (gitlab-issues module). Use when splitting a GitLab issue into sub-issues, or when claiming an issue that has some."
---

# Sub-issues and groups

When you claim an item whose id is a GitLab issue number (`aidevdesk item claim 203`, `aidevdesk git start 203`),
AIDevDesk reads the issue and prints what it found. Sub-issues become children of the item's group: one colour,
one page card, merged together.

## Declaring a sub-issue

Either way works (the project may list other phrasings in `patterns`):

- In the sub-issue's description, a line `Parent: #203`.
- In the parent's description, a task list whose lines start with the sub-issue: `- [ ] #204 short title`.
  Only the first `#number` of each line counts.

Text in backticks or code fences never declares anything: quote an example freely.

## What to know

- Only open sub-issues are grouped; a child that already belongs to another group, or is itself a group, is left
  alone and reported.
- Declare sub-issues before claiming the parent, or claim the parent again (`item claim` is repeatable) after
  adding them.
- The lines printed after the claim are the only report: read them, they name every issue grouped or skipped.
