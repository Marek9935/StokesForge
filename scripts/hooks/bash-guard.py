#!/usr/bin/env python3
"""PreToolUse hook of the Bash tool (#699): refuses the commands that a rule forbids every time.

Wired in `.claude/settings.json`. Reads the hook's JSON on stdin; prints a `deny` decision with the
reason the agent reads, or nothing (the call goes on). Any parse error lets the call go on: the
hook never blocks by accident.

Refused:
- `cargo build|test|nextest|clippy`, `scripts/test-all.sh` and `aidevdesk test` in the foreground:
  the build queue can hold them for minutes and a foreground command is cut at 10 minutes;
- `pgrep -f` / `pkill -f` (they match their own command line: #471 blocked for hours) and
  `while`/`until` loops that `sleep` (polling);
- regenerating every manual screenshot: `aidevdesk stokesforge screenshots` (the merge runs it) and
  `scripts/manual-screenshots.sh` without a shot name.

Only words in command position count, so a quoted "cargo test" in a commit message or an `rg`
pattern, or a heredoc body, is never refused.

Tested by `scripts/hooks/bash-guard-test.py` (in `scripts/script-tests.sh`).
"""
import json
import re
import shlex
import sys

SEPARATORS = {";", "&&", "||", "|", "&", "(", ")", "\n", "|&", ";;"}
# Words that run the next word as a command.
WRAPPERS = {"command", "exec", "builtin", "then", "do", "else", "{", "!"}
# Words that run a later word as a command, with their options that take a value; `timeout` also
# takes a duration.
WRAPPER_OPTIONS = {
    "time": set(),
    "nohup": set(),
    "nice": {"-n", "--adjustment"},
    "env": {"-u", "--unset", "-C", "--chdir"},
    "sudo": {"-u", "-g", "--user", "--group"},
    "timeout": {"-s", "--signal", "-k", "--kill-after"},
}
HEAVY_CARGO = {"build", "b", "test", "t", "nextest", "clippy"}
# Cargo options placed before the subcommand that take a value.
CARGO_VALUE_OPTIONS = {"--manifest-path", "--config", "-Z", "--color", "-C", "--target-dir"}

BACKGROUND = (
    "Run it with the Bash tool's run_in_background, with the log in a file "
    "(> \"$tmp/test.log\" 2>&1), and read the summary from the log (rg -n 'FAILED|panicked|^error'). "
    "A foreground command waits in AIDevDesk's build queue and is cut at 10 minutes."
)
POLLING = (
    "Never pgrep -f / pkill -f (they match their own command line: #471 blocked for hours) nor a "
    "sleep polling loop. Run the long command in the background and wait for its notification, or "
    "wait for a log marker with scripts/wait-for.sh [--pid PID] <log> '<regex>' [timeout_s]."
)
SCREENSHOTS = (
    "The manual screenshots are regenerated only at the merge (before_merge runs "
    "aidevdesk stokesforge screenshots). A NEW shot added to manual/screenshots.json is rendered on "
    "the branch with scripts/manual-screenshots.sh <name>."
)

# A redirection (`>`, `2>>`, `<`, `>file`): it and its target are not arguments.
REDIRECT = re.compile(r"\d*(>>?|<<?<?|>&|<&)(.*)")
HEREDOC = re.compile(r"<<-?\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1")


def strip_heredocs(command):
    """Drops the body of every heredoc: its lines are data, not commands."""
    out, lines, i = [], command.split("\n"), 0
    while i < len(lines):
        line = lines[i]
        out.append(line)
        i += 1
        for match in HEREDOC.finditer(line):
            delimiter = match.group(2)
            while i < len(lines) and lines[i].strip() != delimiter:
                i += 1
            i += 1
    return "\n".join(out)


def tokens(command):
    lexer = shlex.shlex(strip_heredocs(command), posix=True, punctuation_chars=";&|()\n")
    lexer.whitespace = " \t\r"
    lexer.whitespace_split = True
    return list(lexer)


def commands(words):
    """Splits the words into simple commands, wrappers and assignments removed."""
    current, skip_target = [], False
    for word in words + [";"]:
        if word in SEPARATORS or (word and set(word) <= set(";&|()\n")):
            if current:
                yield current
            current, skip_target = [], False
            continue
        if skip_target:
            skip_target = False
            continue
        redirect = REDIRECT.fullmatch(word)
        if redirect:
            skip_target = not redirect.group(2)
            continue
        if not current and (word in WRAPPERS or re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*=.*", word)):
            continue
        current.append(word)


def skip_options(words, with_value):
    """Drops the leading options (and the values of those in `with_value`) and assignments."""
    while words and (words[0].startswith("-") or re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*=.*", words[0])):
        words = words[2:] if words[0] in with_value else words[1:]
    return words


def unwrap(cmd):
    """`timeout -s KILL 600 X`, `nice -n 5 X`, `aidevdesk run [--heavy] X`, `bash X` -> X."""
    while cmd:
        head = cmd[0]
        if head in WRAPPER_OPTIONS:
            cmd = skip_options(cmd[1:], WRAPPER_OPTIONS[head])
            if head == "timeout":
                cmd = cmd[1:]
        elif head == "aidevdesk" and len(cmd) > 1 and cmd[1] == "run":
            rest = cmd[2:]
            while rest and rest[0].startswith("-"):
                rest = rest[1:]
            cmd = rest
        elif head in ("bash", "sh") and len(cmd) > 1 and not cmd[1].startswith("-"):
            cmd = cmd[1:]
        else:
            return cmd
    return cmd


def is_heavy(cmd):
    head = cmd[0]
    if head == "cargo":
        rest = cmd[1:]
        while rest and rest[0].startswith(("+", "-")):
            rest = rest[2:] if rest[0] in CARGO_VALUE_OPTIONS else rest[1:]
        return bool(rest) and rest[0] in HEAVY_CARGO and "--help" not in cmd
    if head.endswith("scripts/test-all.sh"):
        return True
    return head == "aidevdesk" and len(cmd) > 1 and cmd[1] == "test"


def is_self_matching(cmd):
    if cmd[0] not in ("pgrep", "pkill"):
        return False
    return any(re.fullmatch(r"-[A-Za-z]*f[A-Za-z]*", w) or w == "--full" for w in cmd[1:])


def is_all_screenshots(cmd):
    if cmd[:3] == ["aidevdesk", "stokesforge", "screenshots"]:
        return True
    if cmd[0].endswith("scripts/manual-screenshots.sh"):
        return not [w for w in cmd[1:] if not w.startswith("-")]
    return False


def verdict(tool_input):
    """The reason to refuse this Bash call, or None."""
    command = tool_input.get("command") or ""
    background = tool_input.get("run_in_background") is True
    words = tokens(command)
    simple = [unwrap(c) for c in commands(words)]
    simple = [c for c in simple if c]
    for cmd in simple:
        if cmd[0] in ("bash", "sh") and "-c" in cmd[1:-1]:
            inner = verdict({"command": cmd[cmd.index("-c") + 1], "run_in_background": background})
            if inner:
                return inner
        if is_self_matching(cmd):
            return POLLING
        if is_all_screenshots(cmd):
            return SCREENSHOTS
        if is_heavy(cmd) and not background:
            return BACKGROUND
    heads = {c[0] for c in simple}
    if heads & {"while", "until"} and "sleep" in {w for c in simple for w in c}:
        return POLLING
    return None


def main():
    try:
        event = json.load(sys.stdin)
        reason = verdict(event.get("tool_input") or {})
    except (ValueError, AttributeError, TypeError):
        return 0
    if reason:
        json.dump(
            {
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": "Refused by scripts/hooks/bash-guard.py: " + reason,
                }
            },
            sys.stdout,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
