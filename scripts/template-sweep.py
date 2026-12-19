#!/usr/bin/env python3
"""Sweep the template target (#523): delete every file the refresh builds did not list.

    template-sweep.py <target-dir> <cargo-json-log>...
    template-sweep.py --trim [--incremental] <target-dir> <cargo-json-log>...

Each log holds the stdout of one refresh command run with cargo's JSON messages (lines that are
not JSON are skipped). Kept: the `filenames` and `executable` of every `compiler-artifact`, their
`.d` siblings (same stem), the `.fingerprint/<unit>` directories whose hash belongs to a kept unit,
and the `build/<unit>` directories holding a kept file or a build script `out_dir`. Everything
else in `deps/`, `.fingerprint/` and `build/` of each profile directory is deleted, and
`incremental/` and `target/doc` go entirely: the template never keeps incremental state.

--trim (#648) is the light mode for a worktree's own target. It knows the unit layout of the cargo build
dir (`debug/build/<pkg>/<16-hex hash>/{fingerprint,out}`): for each package that holds a listed path, a
unit directory is deleted whole when its `out/` holds an executable extensionless regular file that is not
a `build_script_*`, no file of `out/` is listed, and none shares an inode with a listed file or with a regular
file directly in `debug/` (uplifted bins). The two newest units (by executable mtime) of each bin, a test binary without `-<hash>`, stay.
Units with only libraries or build scripts, `release/`, and other
packages are never touched. `--incremental` also empties `debug/incremental`. The full sweep applies the same
inode protection and, in this layout, keeps units (`build/<pkg>/<hash>`), not whole packages.

Nothing is deleted when no log lists a single artifact (a failed refresh must not empty the
target): exit 2. Prints one summary line. Stdlib only.
"""
import json
import os
import re
import shutil
import sys

HASH = re.compile(r"-([0-9a-f]{16})$")


def listed(logs):
    files, dirs = set(), set()
    for path in logs:
        with open(path, errors="replace") as f:
            for line in f:
                line = line.strip()
                if not line.startswith("{"):
                    continue
                try:
                    m = json.loads(line)
                except ValueError:
                    continue
                reason = m.get("reason")
                if reason == "compiler-artifact":
                    for p in m.get("filenames") or []:
                        files.add(os.path.normpath(p))
                    if m.get("executable"):
                        files.add(os.path.normpath(m["executable"]))
                elif reason == "build-script-executed" and m.get("out_dir"):
                    dirs.add(os.path.normpath(m["out_dir"]))
    return files, dirs


UNIT_HASH = re.compile(r"^[0-9a-f]{16}$")


def inode(path):
    try:
        st = os.stat(path)
    except OSError:
        return None
    return (st.st_dev, st.st_ino)


def protected_inodes(target, files):
    """Inodes of the listed files and of the regular files directly in each profile directory."""
    ids = {inode(f) for f in files}
    for prof in os.listdir(target):
        pdir = os.path.join(target, prof)
        if os.path.isdir(pdir) and not os.path.islink(pdir):
            for n in os.listdir(pdir):
                p = os.path.join(pdir, n)
                if os.path.isfile(p) and not os.path.islink(p):
                    ids.add(inode(p))
    ids.discard(None)
    return ids


def unit_files(unit):
    out = os.path.join(unit, "out")
    if not os.path.isdir(out):
        return []
    return [os.path.join(out, n) for n in sorted(os.listdir(out))]


def is_test_binary(p):
    n = os.path.basename(p)
    return (os.path.isfile(p) and not os.path.islink(p) and not os.path.splitext(n)[1]
            and not n.startswith("build_script_") and os.access(p, os.X_OK))


def unit_used(unit, files, prot):
    """True when a file of the unit is listed or shares an inode with a protected file."""
    for p in unit_files(unit):
        if os.path.normpath(p) in files or inode(p) in prot:
            return True
    return False


def hash_of(name):
    """The 16-hex metadata hash at the end of `name` (extension already removed), or None."""
    m = HASH.search(name)
    return m.group(1) if m else None


def size_kb(path):
    total = 0
    if os.path.islink(path) or os.path.isfile(path):
        return os.lstat(path).st_blocks // 2
    for root, _, names in os.walk(path):
        for n in names:
            try:
                total += os.lstat(os.path.join(root, n)).st_blocks // 2
            except OSError:
                pass
    return total


def remove(path):
    kb = size_kb(path)
    if os.path.isdir(path) and not os.path.islink(path):
        shutil.rmtree(path, ignore_errors=True)
    else:
        try:
            os.remove(path)
        except OSError:
            return 0
    return kb


def sweep(target, files, dirs):
    target = os.path.normpath(os.path.abspath(target))
    stems = {os.path.splitext(f)[0] for f in files} | set(files)
    hashes = set()
    for f in files:
        h = hash_of(os.path.splitext(os.path.basename(f))[0])
        if h:
            hashes.add(h)
    keep_build = set()       # build/<unit> directories to keep
    for p in list(files) + list(dirs):
        rel = os.path.relpath(p, target)
        parts = rel.split(os.sep)
        if parts[0] != ".." and len(parts) >= 4 and parts[1] == "build":
            if len(parts) >= 5 and UNIT_HASH.match(parts[3]):
                keep_build.add(os.path.join(target, *parts[:4]))     # unit layout: keep the unit only
                hashes.add(parts[3])
                continue
            keep_build.add(os.path.join(target, *parts[:3]))
            h = hash_of(parts[2])
            if h:
                hashes.add(h)
    prot = protected_inodes(target, files)
    freed, deleted = 0, 0
    for prof in sorted(os.listdir(target)):
        pdir = os.path.join(target, prof)
        if not os.path.isdir(pdir) or os.path.islink(pdir):
            continue
        if prof in ("doc", "nextest", "tmp"):
            if prof == "doc":
                freed += remove(pdir)
                deleted += 1
            continue
        for name in ("incremental", "examples"):
            p = os.path.join(pdir, name)
            if os.path.lexists(p):
                freed += remove(p)
                deleted += 1
        deps = os.path.join(pdir, "deps")
        if os.path.isdir(deps):
            for n in os.listdir(deps):
                p = os.path.join(deps, n)
                if os.path.normpath(p) in files or os.path.splitext(os.path.normpath(p))[0] in stems:
                    continue
                freed += remove(p)
                deleted += 1
        fp = os.path.join(pdir, ".fingerprint")
        if os.path.isdir(fp):
            for n in os.listdir(fp):
                h = hash_of(n)
                if h and h in hashes:
                    continue
                freed += remove(os.path.join(fp, n))
                deleted += 1
        bd = os.path.join(pdir, "build")
        if os.path.isdir(bd):
            for n in os.listdir(bd):
                p = os.path.normpath(os.path.join(bd, n))
                if p in keep_build:
                    continue
                if not os.path.isdir(p):
                    continue       # build/.rustc-info and the like
                units = [u for u in os.listdir(p) if UNIT_HASH.match(u) and os.path.isdir(os.path.join(p, u))]
                if units:      # unit layout: build/<pkg>/<hash>
                    left = len(os.listdir(p))
                    for u in units:
                        up = os.path.join(p, u)
                        if up in keep_build or unit_used(up, files, prot):
                            continue
                        freed += remove(up)
                        deleted += 1
                        left -= 1
                    if left == 0:
                        os.rmdir(p)
                    continue
                freed += remove(p)
                deleted += 1
    return deleted, freed


def trim(target, files, incremental):
    """Delete the stale test-binary units of debug/build; see the module doc."""
    target = os.path.normpath(os.path.abspath(target))
    pdir = os.path.join(target, "debug")
    bdir = os.path.join(pdir, "build")
    prot = protected_inodes(target, files)
    pkgs = set()
    for f in files:
        parts = os.path.relpath(f, bdir).split(os.sep)
        if parts[0] != ".." and len(parts) >= 3:
            pkgs.add(parts[0])
    freed, deleted = 0, 0
    for pkg in sorted(pkgs):
        pk = os.path.join(bdir, pkg)
        if not os.path.isdir(pk):
            continue
        cands, groups = [], {}
        for h in sorted(os.listdir(pk)):
            unit = os.path.join(pk, h)
            if not UNIT_HASH.match(h) or not os.path.isdir(unit) or os.path.islink(unit):
                continue
            exes = [p for p in unit_files(unit) if is_test_binary(p)]
            if not exes:
                continue
            cands.append(unit)
            for p in exes:       # bins and examples (no -<hash> in the name): grouped by name
                if not HASH.search(os.path.basename(p)):
                    groups.setdefault(os.path.basename(p), []).append((os.lstat(p).st_mtime, unit))
        newest = set()           # the two newest units of each bin: the test-profile and the dev one stay live
        for g in groups.values():
            newest.update(u for _, u in sorted(g, reverse=True)[:2])
        for unit in cands:
            if unit in newest or unit_used(unit, files, prot):
                continue
            freed += remove(unit)
            deleted += 1
    inc = os.path.join(pdir, "incremental")
    if incremental and os.path.lexists(inc):
        freed += remove(inc)
        deleted += 1
    return deleted, freed


def main(argv):
    if len(argv) > 1 and argv[1] == "--trim":
        rest = argv[2:]
        incremental = "--incremental" in rest
        rest = [a for a in rest if a != "--incremental"]
        if len(rest) < 2:
            print(__doc__.strip().splitlines()[0], file=sys.stderr)
            return 2
        files, _ = listed(rest[1:])
        if not files:
            print("template-sweep: no compiler-artifact in the logs; nothing deleted", file=sys.stderr)
            return 2
        deleted, freed = trim(rest[0], files, incremental)
        print("template-sweep: trimmed %d entries (%d MB)" % (deleted, freed // 1024))
        return 0
    if len(argv) < 3:
        print(__doc__.strip().splitlines()[0], file=sys.stderr)
        return 2
    target, logs = argv[1], argv[2:]
    files, dirs = listed(logs)
    if not files:
        print("template-sweep: no compiler-artifact in the logs; nothing deleted", file=sys.stderr)
        return 2
    deleted, freed = sweep(target, files, dirs)
    print("template-sweep: kept %d listed files, deleted %d entries (%d MB)" % (len(files), deleted, freed // 1024))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
