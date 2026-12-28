#!/usr/bin/env python3
"""Tests of scripts/hooks/read-only-guard.py (#695 item 7), through its real stdin/stdout contract.

Run: python3 scripts/hooks/read-only-guard-test.py (part of scripts/script-tests.sh).
What no test here proves: that Claude Code runs the `hooks:` of an agent's frontmatter (the
orchestrator proves it by hand with a real `recherche` call).
"""
import json
import pathlib
import re
import subprocess
import sys

GUARD = pathlib.Path(__file__).with_name("read-only-guard.py")
ROOT = GUARD.parent.parent.parent


def decide(command=None, raw=None):
    """None if the call goes on, else the deny reason."""
    payload = raw if raw is not None else json.dumps({"tool_name": "Bash", "tool_input": {"command": command}})
    done = subprocess.run(
        [sys.executable, str(GUARD)], input=payload, capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, f"exit {done.returncode}: {done.stderr}"
    if not done.stdout.strip():
        return None
    out = json.loads(done.stdout)["hookSpecificOutput"]
    assert out["hookEventName"] == "PreToolUse" and out["permissionDecision"] == "deny", out
    return out["permissionDecisionReason"]


ALLOWED = [
    "rg -n x crates",
    "rg -l --type rust 'a|b' crates docs",
    "git -C /w/wt diff a...b",
    "git -C /w/wt -C sub log --oneline -5",
    "git log --stat -3 -- crates",
    "git show HEAD:docs/tests.md",
    "git grep -n foo -- '*.rs'",
    "git blame -L 1,5 f",
    "git ls-files crates",
    "git status --short",
    "git branch --show-current",
    "glab issue view 695 --comments",
    "glab issue list --label x",
    "cargo metadata --no-deps",
    "ls 2>&1 | head",
    "ls > /dev/null",
    "ls 2> /dev/null",
    "ls >/dev/null 2>&1",
    "cd x && rg y",
    "cd x; rg y | sort | uniq -c | head -5",
    "sed -n 1,20p f",
    "sed -n '/foo/,/bar/p' f",
    "sed -nE '$p' f",
    "cat a | tr a-z A-Z | cut -d, -f1 | wc -l",
    "tail -n 5 f",
    "echo hello",
    "sort -u -k2 f",
    "uniq f",
    "rg 'a{2}$' f",
    "echo 'a;b' | head",
    'echo "a|b"',
    "cargo metadata --offline --format-version 1",
    "cargo metadata --locked",
]

DENIED = [
    "rm x",
    "touch f",
    "mv a b",
    "git commit -m x",
    "git push",
    "git diff --output=f",
    "git diff --output f",
    "git diff --outp=f a",
    "git -c core.pager=sh log",
    "git branch -D x",
    "git branch new",
    "git grep -Osh x",
    "rg --pre sh x",
    "rg --pre=sh x",
    "rg --pre-glob '*' x",
    "rg -z x",
    "sed -i s/a/b/ f",
    "sed -n -i p f",
    "sed -n 'w out' f",
    "sed -n '1e id' f",
    "sed s/a/b/ f",
    "sed -n -f s f",
    "echo x > f",
    "echo x >> f",
    "echo x 2> f",
    "ls &> f",
    "cat a | tee f",
    "cat < f",
    "cat <<EOF\nx\nEOF",
    "echo $(id)",
    "echo `id`",
    "cat <(ls)",
    "VAR=x git diff",
    "VAR=x rg y",
    "glab issue note 1 -m x",
    "glab issue create",
    "glab issue close 1",
    "glab issue view 1 --web",
    "cargo build",
    "cargo test",
    "cargo run",
    "for f in *; do cat $f; done",
    "while true; do ls; done",
    "awk '{print}' f",
    "find . -delete",
    "xargs rm",
    "bash -c ls",
    "python3 -c 1",
    "sort -o f g",
    "sort --output=f g",
    "sort --compress-program=sh g",
    "uniq in out",
    "ls || rm x",
    "ls & rm x",
    "(rm x)",
    "ls;",
    "ls && ",
    "/bin/ls",
    "'unterminated",
    # review fixes (lot 3)
    "sed -n 1p -i f",
    "sed -n 1p --expression='w out' f",
    "sort -o/tmp/x f",
    "sort -o./f g",
    "sort -T/tmp f",
    "sort $'-o' f g",
    "sort $U-o f g",
    "sort -{o,u} f",
    "sed -n 1p {-i,f}",
    "sort ';' echo -o f",
    "sort '|' -o f",
    "git grep -nOsh x",
    "git grep --open-files-in-pager=sh x",
    "git grep --open x",
    'cargo metadata --no-deps --config "build.rustc=\'/p/prog\'"',
    "sort -\\\no f g",
    "git diff --out\\\nput=f",
    'git diff "--out\\\nput=f"',
    "sort -\\\ro f g",
    "glab issue view 1 -cw",
    "glab issue view 1 --web=true",
    "cargo metadata",
    "cargo metadata -Z unstable-options --no-deps",
]

UNPARSABLE = ["", "not json", "{}", '{"tool_input": {}}', '{"tool_input": {"command": 5}}', "[]"]


# Agents that write, hence not bound by the read-only hook (#762). Any other agent with Bash is.
WRITERS = {"codeur"}
CODEUR_KEYS = (
    "model: sonnet",
    "tools: Read, Edit, Write, Bash, Skill, Monitor, TaskStop, SendMessage",
)


def agent_files():
    return sorted((ROOT / ".claude" / "agents").glob("*.md"))


def frontmatter(path):
    m = re.match(r"---\n(.*?)\n---\n", path.read_text(), re.S)
    assert m, f"{path}: no frontmatter"
    return m.group(1)


def holds_bash(fm):
    tools = re.search(r"^tools:\s*(.*)$", fm, re.M)
    return bool(tools) and "Bash" in [t.strip() for t in tools.group(1).split(",")]


def main():
    fails = 0
    for command in ALLOWED:
        reason = decide(command)
        if reason is not None:
            print(f"FAIL allowed {command!r}: {reason}")
            fails += 1
    for command in DENIED:
        if decide(command) is None:
            print(f"FAIL denied {command!r}: the call goes on")
            fails += 1
    # fail closed on input that is not the hook's JSON
    for raw in UNPARSABLE:
        if decide(raw=raw) is None:
            print(f"FAIL unparsable {raw!r}: the call goes on")
            fails += 1
    named = holders = 0
    for path in agent_files():
        fm = frontmatter(path)
        if path.stem in WRITERS:
            lines = fm.split("\n")
            for needle in CODEUR_KEYS:
                if needle not in lines:
                    print(f"FAIL {path.name}: frontmatter lacks the line {needle!r}")
                    fails += 1
            if any(line.startswith("effort:") for line in lines):
                print(f"FAIL {path.name}: effort must stay unset")
                fails += 1
            continue
        if not holds_bash(fm):
            continue
        holders += 1
        # every agent that holds Bash, writers apart, declares the hook
        for needle in ("hooks:", "PreToolUse:", 'matcher: "Bash"', "type: command", "scripts/hooks/read-only-guard.py"):
            if needle not in fm:
                print(f"FAIL {path.name} holds Bash but its frontmatter lacks {needle!r}")
                fails += 1
        # every example of the "Bash only to read" sentence is accepted
        sentences = [l for l in path.read_text().split("\n") if "Bash **only** to read" in l]
        if len(sentences) != 1:
            print(f"FAIL {path.name}: expected one 'Bash only to read' sentence, got {len(sentences)}")
            fails += 1
            continue
        for example in re.findall(r"`([^`]+)`", sentences[0].split("only** to read", 1)[1]):
            if re.fullmatch(r"[|&;]+", example):  # an operator, not a command
                continue
            named += 1
            reason = decide(example.replace("<dir>", "d"))
            if reason is not None:
                print(f"FAIL {path.name}: example {example!r} is refused: {reason}")
                fails += 1
    if holders < 2 or named < 20:
        print(f"FAIL {holders} agent files hold Bash, {named} examples found")
        fails += 1
    total = len(ALLOWED) + len(DENIED) + len(UNPARSABLE) + named + holders
    if fails:
        print(f"read-only-guard-test: {fails} of {total} failed")
        return 1
    print(f"read-only-guard-test: {total} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
