---
name: aidevdesk-builds
description: "Run builds, test suites and heavy scripts through AIDevDesk's shared build queue (shims, `aidevdesk run --heavy`). Use before any build, test suite or heavy script in an AIDevDesk-tracked project."
---

# Running heavy work through the AIDevDesk build queue

One build queue serves every project and agent session on this machine, so the user can keep working while agents
build: in the user's chosen mode, agents get only what the user leaves free. You never decide how much of the
machine you get.

## What goes through it

Heavy: a lot of CPU, memory or disk I/O for more than a few seconds (builds, test suites, linters over a whole
workspace, heavy scripts, renders). Not heavy: a quick script, a single fast test, `git`, a search.

- Build tools queue by themselves through shims: run `cargo`, `make`, `ninja`, `cmake --build`, `idf.py` by name,
  as usual.
- The project's scripts may already wrap their heavy steps (listed under `[buildq] heavy` in `.aidevdesk.toml`):
  run them as they are.
- Any other heavy command: prefix it yourself.

  ```sh
  aidevdesk run --heavy -- python3 tools/fit.py --all
  aidevdesk run --heavy --class small -- pytest tests/test_parser.py
  aidevdesk run --heavy -- sh -c 'pytest -n "$AIDEVDESK_JOBS"'
  ```

  `AIDEVDESK_JOBS`, the mode's job count, exists only inside the queued job (hence the single quotes). Use it for a
  script's own parallelism, never `nproc`. `--class small` for a short, narrow job; the default is `big`.

## How to run it

- Run builds and test suites **in the background** with the output in a log file, and read the summary from the
  file: a queued job can wait minutes before it starts, and a foreground command may hit your tool's time limit.
- `aidevdesk buildq: waiting …, N ahead`, with who is ahead: normal. Do other useful work, then read the log. The
  line's hint about `AIDEVDESK_BUILDQ=off` is for the user, not for you.
- `waiting for disk: … free on the volume …`: the disk is under its floor; the job starts by itself when space
  comes back. Do not retry or bypass: free space you own (your old worktrees and build folders, the project's
  `[commands] cleanup`) or tell the user.
- `aidevdesk build status`: mode, running and waiting jobs of every project.

## Never

- Never change the build mode (`aidevdesk build mode`, `build auto`, the machine page): it is the user's choice.
- Never bypass the queue (`AIDEVDESK_BUILDQ=off`) unless the user asks for it.
- Never set a job count yourself (`-j N`, `CARGO_BUILD_JOBS`…): yours wins over the mode's.
- Never start several heavy jobs at once "to go faster": they queue anyway, and you lose track of them.
