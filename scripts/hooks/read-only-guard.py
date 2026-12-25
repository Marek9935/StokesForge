#!/usr/bin/env python3
"""PreToolUse hook of the Bash tool for the read-only agents `perimetre` and `recherche` (#695 item 7).

Declared in the `hooks:` frontmatter of `.claude/agents/<agent>.md`. Reads the hook's JSON on stdin;
prints a `deny` decision with the reason the agent reads, or nothing (the call goes on). It fails
closed: anything it cannot parse, or does not know, is refused.

Allowed: an allowlist of read commands (see ALLOWED below and the "Bash only to read" sentence of
both agent files), joined by `|`, `&&` or `;`, with `2>&1`, `> /dev/null` and `2> /dev/null` as the
only redirections.

Refused: any other redirection (`>`, `>>`, `<`, heredoc), `$(...)`, backticks, process substitution,
env assignments before a command, newlines, `||`, `&`, subshells, loops, and every command or
option that writes or runs code (`git diff --output`, `rg --pre`, `sort -o`, `sed -i`...).

Tested by `scripts/hooks/read-only-guard-test.py` (in `scripts/script-tests.sh`).
"""
import json
import re
import shlex
import sys

GIT_READ = {"log", "show", "diff", "grep", "blame", "ls-files", "status"}
# Options that write a file or run a program, whatever the command.
GIT_BAD = re.compile(r"-O.+")
# Long options may be abbreviated (`--out=f`): a prefix of one of these, 3 characters or more, counts.
GIT_BAD_LONG = ("--output", "--ext-diff", "--paginate", "--open-files-in-pager", "--exec")
SORT_BAD_LONG = ("--output", "--compress-program", "--temporary-directory")
RG_BAD = re.compile(r"--pre(-glob)?(=.*)?|--hostname-bin(=.*)?|--search-zip|-[A-Za-z]*z[A-Za-z]*")
SORT_BAD = re.compile(r"-[A-Za-z]*[oT][A-Za-z]*")
SED_ADDRESS = r"(\d+|\$|/[^/\\]*/)"
SED_SCRIPT = re.compile(rf"{SED_ADDRESS}(,{SED_ADDRESS})?[p=]")
SED_OPTION = re.compile(r"-[nErs]+|--quiet|--silent|--regexp-extended|--separate")
REDIRECT_TOKENS = {">", ">>", ">&", "<", "<<", "<<<", "<&", "&>", "&>>", "<(", ">(", "<>"}
SEPARATORS = {"|", "&&", ";"}
SIMPLE = {"ls", "cat", "head", "tail", "wc", "cut", "tr", "echo", "cd"}


def refuse(reason):
    raise ValueError(reason)


def check_rg(args):
    for a in args:
        if a == "--":
            break
        if RG_BAD.fullmatch(a):
            refuse(f"rg {a}: runs a program or a decompressor")


def abbreviates(arg, longs):
    name = arg.split("=")[0]
    return len(name) >= 3 and name.startswith("--") and any(l.startswith(name) for l in longs)


def check_sort(args):
    for a in args:
        if SORT_BAD.fullmatch(a) or abbreviates(a, SORT_BAD_LONG):
            refuse(f"sort {a}: writes a file or runs a program")


def check_uniq(args):
    if len([a for a in args if not a.startswith("-")]) > 1:
        refuse("uniq with an output file writes it")


def check_sed(args):
    quiet, script = False, None
    for a in args:
        if script is None and SED_OPTION.fullmatch(a):
            quiet = quiet or a in ("--quiet", "--silent") or ("n" in a and not a.startswith("--"))
        elif script is None:
            if a.startswith("-"):
                refuse(f"sed {a}: only -n, -E, -r, -s are allowed")
            if not SED_SCRIPT.fullmatch(a):
                refuse("sed: only a print script like 1,20p or /re/p is allowed")
            script = a
    if not quiet or script is None:
        refuse("sed: needs -n and a print script (1,20p, /re/p)")


def check_git(args):
    args = list(args)
    while args[:1] == ["-C"]:
        if len(args) < 2:
            refuse("git -C needs a folder")
        args = args[2:]
    if not args:
        refuse("git: no subcommand")
    sub, rest = args[0], args[1:]
    if sub == "branch":
        if rest != ["--show-current"]:
            refuse("git branch: only --show-current")
        return
    if sub not in GIT_READ:
        refuse(f"git {sub}: only log, show, diff, grep, blame, ls-files, status, branch --show-current")
    for a in rest:
        if a == "--":
            break
        if GIT_BAD.fullmatch(a) or abbreviates(a, GIT_BAD_LONG):
            refuse(f"git {sub} {a}: writes a file or runs a program")


def check_glab(args):
    if args[:2] not in (["issue", "view"], ["issue", "list"]) or any(
        a in ("-w", "--web") for a in args
    ):
        refuse("glab: only issue view|list")


def check_cargo(args):
    if args[:1] != ["metadata"]:
        refuse("cargo: only metadata")


def check_command(words):
    name, args = words[0], words[1:]
    if name == "rg":
        check_rg(args)
    elif name == "sort":
        check_sort(args)
    elif name == "uniq":
        check_uniq(args)
    elif name == "sed":
        check_sed(args)
    elif name == "git":
        check_git(args)
    elif name == "glab":
        check_glab(args)
    elif name == "cargo":
        check_cargo(args)
    elif name not in SIMPLE:
        refuse(f"{name}: not in the read allowlist")


def check(command):
    if re.search(r"\$\(|`|\n|\r|\$\{|<\(|>\(", command):
        refuse("command substitution, backticks, process substitution and newlines are refused")
    lexer = shlex.shlex(command, posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    tokens = list(lexer)
    words, segments, i = [], [], 0
    while i < len(tokens):
        t = tokens[i]
        if t in SEPARATORS:
            segments.append(words)
            words = []
        elif t == ">&" and tokens[i + 1 : i + 2] in (["1"], ["2"]):
            words = words[:-1] if words[-1:] in (["1"], ["2"]) else words
            i += 1
        elif t in (">", ">>") and tokens[i + 1 : i + 2] == ["/dev/null"]:
            words = words[:-1] if words[-1:] in (["1"], ["2"]) else words
            i += 1
        elif t in REDIRECT_TOKENS or re.fullmatch(r"[();&|<>]+", t):
            refuse(f"{t}: only 2>&1, > /dev/null and 2> /dev/null are allowed")
        else:
            words.append(t)
        i += 1
    segments.append(words)
    for words in segments:
        if not words:
            refuse("empty command in a chain")
        check_command(words)


def main():
    try:
        event = json.load(sys.stdin)
        command = event["tool_input"]["command"]
        if not isinstance(command, str) or not command.strip():
            raise ValueError("no command")
        check(command)
        return 0
    except Exception as err:  # fail closed
        reason = (
            "This agent only reads: allowed are rg, ls, cat, head, tail, sed -n, wc, sort, uniq, cut, tr, "
            "echo, cd, git log|show|diff|grep|blame|ls-files|status, git branch --show-current, "
            "git -C <dir> <those>, glab issue view|list, cargo metadata, joined by | && ; with 2>&1 or "
            f"> /dev/null as the only redirections. Refused: {err}"
        )
    json.dump(
        {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        },
        sys.stdout,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
