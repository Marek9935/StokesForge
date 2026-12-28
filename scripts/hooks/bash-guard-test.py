#!/usr/bin/env python3
"""Tests of scripts/hooks/bash-guard.py (#699), through its real stdin/stdout contract.

Run: python3 scripts/hooks/bash-guard-test.py (part of scripts/script-tests.sh).
"""
import json
import pathlib
import subprocess
import sys
import tempfile

GUARD = pathlib.Path(__file__).with_name("bash-guard.py")


def decide(command, background=None, raw=None, cwd=None):
    tool_input = {"command": command}
    if background is not None:
        tool_input["run_in_background"] = background
    event = {"tool_name": "Bash", "tool_input": tool_input}
    if cwd:
        event["cwd"] = cwd
    payload = raw if raw is not None else json.dumps(event)
    done = subprocess.run(
        [sys.executable, str(GUARD)], input=payload, capture_output=True, text=True, check=False
    )
    assert done.returncode == 0, f"exit {done.returncode}: {done.stderr}"
    if not done.stdout.strip():
        return None
    out = json.loads(done.stdout)["hookSpecificOutput"]
    assert out["hookEventName"] == "PreToolUse" and out["permissionDecision"] == "deny", out
    return out["permissionDecisionReason"]


DENIED = [
    # heavy commands in the foreground (R1 of form 699-1)
    ("cargo test --workspace", None, "background"),
    ("cargo nextest run -p stokesforge-app", False, "background"),
    ("cargo clippy --workspace --all-targets -- -D warnings", None, "background"),
    ("cargo build -p stokesforge-app", None, "background"),
    ("cargo +nightly test -p x", None, "background"),
    ("cd crates/x && cargo test > log 2>&1", None, "background"),
    ("cd /w\ncargo test", None, "background"),
    ("RUST_LOG=1 cargo test", None, "background"),
    ("timeout 600 cargo test", None, "background"),
    ("aidevdesk run --heavy cargo build --workspace", None, "background"),
    ("scripts/test-all.sh", None, "background"),
    ("bash ./scripts/test-all.sh > /tmp/x.log 2>&1", None, "background"),
    ("aidevdesk test 699", None, "background"),
    ("cargo t -p x", None, "background"),
    ("cargo b", None, "background"),
    ("cargo --manifest-path crates/x/Cargo.toml test", None, "background"),
    ("nice -n 10 cargo build --workspace", None, "background"),
    ("timeout -s KILL 600 cargo test", None, "background"),
    ("env -u RUSTFLAGS cargo clippy --workspace", None, "background"),
    ("bash -c \"cd /w && cargo test\"", None, "background"),
    ("nohup cargo build > log 2>&1 &", None, "background"),
    # polling (R2)
    ("pgrep -f stokesforge-app", True, "pgrep"),
    ("pkill -f try.sh", None, "pgrep"),
    ("pgrep -af cargo", None, "pgrep"),
    ("until grep -q READY log; do sleep 5; done", True, "polling"),
    ("while true; do sleep 1; done", True, "polling"),
    # the manual screenshots are heavy too (#752)
    ("scripts/manual-screenshots.sh", None, "background"),
    ("bash scripts/manual-screenshots.sh > log", None, "background"),
    ("scripts/manual-screenshots.sh import-wizard", None, "background"),
    ("aidevdesk stokesforge screenshots", None, "background"),
]

ALLOWED = [
    ("cargo test --workspace > log 2>&1", True),
    ("scripts/test-all.sh > \"$tmp/t.log\" 2>&1", True),
    ("aidevdesk test 699", True),
    ("cargo fmt --all -- --check", None),
    ("cargo tree -p stokesforge-app", None),
    ("cargo test --help", None),
    ("git commit -m \"Fix: cargo test now passes; scripts/test-all.sh green\"", None),
    ("rg -n 'cargo test|pgrep -f' docs", None),
    ("git commit -F - <<'EOF'\ncargo test\npgrep -f x\nEOF", None),
    ("cat > notes.md <<EOF\naidevdesk stokesforge screenshots\nEOF\ngit status", None),
    ("git commit -m \"$(cat <<'EOF'\nRun cargo test in CI\nscripts/test-all.sh\nEOF\n)\"", None),
    ("cargo run -p stokesforge-app", None),
    ("cargo check -p stokesforge-app", None),
    ("cargo metadata --format-version 1", None),
    ("scripts/try.sh --dir /w", None),
    ("aidevdesk git start 699 --title x", None),
    ("bash -c \"cargo fmt --all\"", None),
    ("pgrep stokesforge-app", None),
    ("ps -eo args= | grep -F cargo", None),
    ("scripts/manual-screenshots.sh", True),
    ("bash scripts/manual-screenshots.sh > log", True),
    ("scripts/manual-screenshots.sh import-wizard", True),
    ("aidevdesk stokesforge screenshots", True),
    ("aidevdesk item set 699 --state code", None),
    ("while read -r line; do echo \"$line\"; done < list", None),
    ("echo 'unclosed", None),
]


def main():
    fails = 0
    for command, background, word in DENIED:
        reason = decide(command, background)
        if reason is None or word not in reason:
            print(f"FAIL denied expected: {command!r} -> {reason!r}")
            fails += 1
    for command, background in ALLOWED:
        reason = decide(command, background)
        if reason is not None:
            print(f"FAIL allowed expected: {command!r} -> {reason!r}")
            fails += 1
    for raw in ("not json", "[]", "{}", json.dumps({"tool_input": None})):
        if decide("", raw=raw) is not None:
            print(f"FAIL a bad input must let the call go on: {raw!r}")
            fails += 1
    # worktrees (R7 of form 699-2): only inside `_<project>/` beside the main checkout
    with tempfile.TemporaryDirectory() as tmp:
        main_checkout = pathlib.Path(tmp, "Proj")
        main_checkout.mkdir()
        subprocess.run(["git", "init", "-q", str(main_checkout)], check=True)
        inside = pathlib.Path(tmp, "_proj")
        cases = [
            ("git worktree add ../Proj-5 -b item/5", True),
            ("git worktree add .claude/worktrees/x", True),
            ("git worktree add -b tmp/5-x /elsewhere/5-x", True),
            ("git worktree add ../_proj/5-x -b tmp/5-x", False),
            (f"git worktree add -b proto/5-b {inside}/5-b", False),
            ("git worktree add --lock --reason trial ../_proj/5-y", False),
            ("git worktree list", False),
        ]
        for command, denied in cases:
            reason = decide(command, cwd=str(main_checkout))
            if denied != (reason is not None and "_proj" in reason):
                print(f"FAIL worktree {command!r}: denied expected {denied}, got {reason!r}")
                fails += 1
        # -C names the repository: from a folder that is not one, it still counts
        through_c = decide("git -C Proj worktree add ../Proj-6", cwd=tmp)
        if through_c is None or "_proj" not in through_c:
            print(f"FAIL git -C must name the repository: {through_c!r}")
            fails += 1
        outside_repo = decide("git worktree add ../Proj-5", cwd=tmp)
        if outside_repo is not None:
            print(f"FAIL outside a repository the call must go on: {outside_repo!r}")
            fails += 1
    total = len(DENIED) + len(ALLOWED) + 4 + 9
    if fails:
        print(f"bash-guard-test: {fails} of {total} failed")
        return 1
    print(f"bash-guard-test: {total} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
