---
name: gitlab-issues
description: "How sub-issues are declared so AIDevDesk frames them as steps of the issue you claim, an umbrella (gitlab-issues module). Use when splitting a GitLab issue into sub-issues, or when claiming an issue that has some or that names a parent."
---

# Sub-issues and umbrellas

When you claim an item whose id is a GitLab issue number (`aidevdesk item claim 660`, `aidevdesk git start 668`),
AIDevDesk reads the issue and prints what it found.

- **An issue with sub-issues, claimed without a branch** (`aidevdesk item claim 660`) becomes their **umbrella**:
  one colour and one card for the piece of work, and its documents. Each sub-issue is a **step**: its own branch,
  its own trial entries, its own merge, and it may be stacked on the previous step
  (`aidevdesk git start 669 --on 668`). The steps merge one by one, in the order of their bases.
- **An issue claimed with a branch of its own** (`aidevdesk git start 203`) codes: its sub-issues become children of
  its group, merged together with it.
- **A sub-issue you claim** whose description names its parent (`Parent: #660`) becomes a step of that parent.

An umbrella never codes or merges: start its steps, never the umbrella itself.

## Declaring a sub-issue

Either way works (the project may list other phrasings in `patterns`):

- In the sub-issue's description, a line `Parent: #660`.
- In the parent's description, a task list whose lines start with the sub-issue: `- [ ] #668 short title`.
  Only the first `#number` of each line counts.

Text in backticks or code fences never declares anything: quote an example freely.

## What to know

- Only open sub-issues are framed; one that cannot be a step (a child of another group, an umbrella, done) is left
  alone and reported with the reason.
- Umbrellas have one level: claiming a step or a child frames nothing more.
- Declare sub-issues before claiming the parent, or claim the parent again (`item claim` is repeatable) after
  adding them.
- The lines printed after the claim are the only report: read them, they name every issue framed or left alone.
