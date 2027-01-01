#!/usr/bin/env python3
"""Which test targets and modules of a crate a change to its test files can reach (#3472).

    ci-test-select.py <head-tree> <base-ref>   < {"<crate>": {"dir": "crates/x",
                                                   "targets": [["name", "crates/x/tests/name.rs"]],
                                                   "hits": ["crates/x/tests/name/m.rs"]}}
    prints {"<crate>": [{"target": "name", "modules": ["m"] | null}]}

scripts/ci/ci-plan.sh asks this for the crates it selected for their test files alone; `hits` are those
files. `<head-tree>` holds the head's crates/ with comment lines removed. The working directory is the
repository. A crate left out of the answer runs whole: every doubt leaves it out.

A module is reached when it is changed or names a reached module (`crate::x`, `super::x`, a use group, a
bare path beside a glob import or in the parent). A reached root of a target, a macro or an impl for a type
of elsewhere takes the whole target. `modules: null` is the whole target.

A test that walks directories may read any test file, so it always runs with its crate's narrowed set. One
that reads only sources or data declares it with a `//! ci-reads: no test files` line (`quiet`).
"""

import json
import os
import re
import subprocess
import sys

MOD = re.compile(r"^(\s*)(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
MOD_LINE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;\s*$")
USE = re.compile(r"\buse\s+(?:crate|super|self)\b[^;]*;")
GLOB = re.compile(r"\buse\s+(?:crate|super)(?:::\w+)*::\*")
IMPL = re.compile(r"^\s*(?:unsafe\s+)?impl\b[^{;]*?\bfor\s+&?(?:'\w+\s+)?([\w:]+)", re.M)


class Doubt(Exception):
    pass


def read(tree, path):
    try:
        with open(os.path.join(tree, path), encoding="utf-8") as f:
            return f.read()
    except (OSError, UnicodeDecodeError):
        raise Doubt(path)


def closure(tree, root):
    """The files a target compiles: {path: module path}, the root's being ""."""
    files = {}
    queue = [(root, "", os.path.dirname(root))]
    while queue:
        path, module, mod_dir = queue.pop()
        if path in files:
            continue
        files[path] = module
        text = read(tree, path)
        if re.search(r"\binclude!\s*\(", text):
            raise Doubt(path + " includes source")
        attr = None
        for line in text.splitlines():
            found = PATH_ATTR.search(line)
            if found:
                attr = found.group(1)
            decl = MOD.match(line)
            if not decl:
                if line.strip() and not line.lstrip().startswith("#["):
                    attr = None
                continue
            indent, name = decl.group(1), decl.group(2)
            if indent:
                raise Doubt(path + " declares a module inside a block")
            child = name if not module else module + "::" + name
            if attr:
                target = os.path.normpath(os.path.join(os.path.dirname(path), attr))
                queue.append((target, child, os.path.dirname(target)))
            else:
                flat = os.path.join(mod_dir, name + ".rs")
                nested = os.path.join(mod_dir, name, "mod.rs")
                if os.path.isfile(os.path.join(tree, flat)):
                    queue.append((flat, child, os.path.join(mod_dir, name)))
                else:
                    queue.append((nested, child, os.path.join(mod_dir, name)))
            attr = None
    return files


def names(text, module, referrer):
    """Whether the text of module `referrer` names `module`."""
    parent, _, last = module.rpartition("::")
    word = re.escape(last)
    if re.search(r"\b(?:crate|super|self)\s*::\s*(?:\w+\s*::\s*)*%s\b" % word, text):
        return True
    if any(re.search(r"\b%s\b" % word, use) for use in USE.findall(text)):
        return True
    if referrer == parent or GLOB.search(text):
        return re.search(r"\b%s\s*::" % word, text) is not None
    return False


def leaks(text):
    """Whether a module's items reach code that does not name it."""
    if "macro_rules!" in text:
        return True
    local = set(re.findall(r"\b(?:struct|enum)\s+(\w+)", text))
    return any(kind.split("::")[-1] not in local for kind in IMPL.findall(text))


def added_modules(tree, base, path):
    """The modules a change to a root declares, when `mod` lines are all it changes; else None."""
    old = subprocess.run(["git", "show", "%s:%s" % (base, path)], capture_output=True, text=True)
    if old.returncode != 0:
        return None
    keep = lambda text: [l.rstrip() for l in text.splitlines() if l.strip() and not l.lstrip().startswith("//")]
    before, after = keep(old.stdout), keep(read(tree, path))
    rest = lambda lines: [l for l in lines if not MOD_LINE.match(l)]
    if before == after or rest(before) != rest(after):
        return None
    mods = lambda lines: {MOD_LINE.match(l).group(1) for l in lines if MOD_LINE.match(l)}
    return mods(after) - mods(before)


def walks(path, text):
    """Whether a test reads the crate's files without naming them."""
    if os.path.basename(path) == "every_test_file_is_wired.rs":
        return True
    return "CARGO_MANIFEST_DIR" in text and ("read_dir" in text or "test_wiring::" in text)


def select(tree, base, crate):
    tests = crate["dir"] + "/tests/"
    # A declared target without its root is not built (cargo would refuse the checkout first).
    targets = {name: closure(tree, root) for name, root in crate["targets"] if os.path.isfile(os.path.join(tree, root))}

    def listing(sub):
        found = []
        for where, _, entries in os.walk(os.path.join(tree, crate["dir"], sub)):
            found += [os.path.relpath(os.path.join(where, e), tree) for e in entries if e.endswith(".rs")]
        return found

    sources = [read(tree, p) for p in listing("src")]
    test_files = {p: read(tree, p) for p in listing("tests")}
    compiled = {p for files in targets.values() for p in files}

    quiet = set(crate.get("quiet", []))
    seeds, walkers = set(), {p for p, text in test_files.items() if p not in quiet and walks(p, text)}
    for hit in crate["hits"]:
        if not hit.startswith(tests) or not hit.endswith(".rs"):
            raise Doubt(hit + " is no test source")
        parts = hit.split("/")
        name = "/".join(parts[-2:]) if parts[-1] == "mod.rs" else parts[-1]
        spelled = re.compile(r'"(?:[^"\n]*/)?%s"' % re.escape(name))
        if any(spelled.search(text) for text in sources):
            raise Doubt(hit + " is named by a source")
        if os.path.isfile(os.path.join(tree, hit)):
            if hit not in compiled:
                raise Doubt(hit + " is compiled by no target")
            seeds.add(hit)
        walkers |= {p for p, text in test_files.items() if p != hit and spelled.search(text)}

    chosen = {}  # target -> set of modules, or None for all of it

    def take_all(name):
        chosen[name] = None

    def take(name, module):
        if chosen.get(name, set()) is not None:
            chosen.setdefault(name, set()).add(module)

    for name, files in targets.items():
        texts = {p: read(tree, p) for p in files}
        reached = set()
        for path in seeds & set(files):
            if files[path]:
                reached.add(path)
                if leaks(texts[path]):
                    take_all(name)
                continue
            new = added_modules(tree, base, path)
            if new is None:
                take_all(name)
            else:
                reached |= {p for p, m in files.items() if m in new}
        grew = True
        while grew:
            grew = False
            for path in list(reached):
                for other, referrer in files.items():
                    if other in reached or not names(texts[other], files[path], referrer):
                        continue
                    if not referrer:
                        take_all(name)
                    reached.add(other)
                    grew = True
        for path in reached | (walkers & set(files)):
            if files[path]:
                take(name, files[path])
            else:
                take_all(name)

    # A deleted module: its parent's tests, which the compiler held it against.
    for hit in crate["hits"]:
        if os.path.isfile(os.path.join(tree, hit)):
            continue
        for name, files in targets.items():
            for path, module in files.items():
                stem = os.path.dirname(hit)
                if path == stem + ".rs" or path == stem + "/mod.rs":
                    take(name, module) if module else take_all(name)

    if not chosen:
        raise Doubt("nothing to run")
    return [{"target": n, "modules": None if m is None else sorted(m)} for n, m in sorted(chosen.items())]


def main():
    tree, base = sys.argv[1], sys.argv[2]
    answer = {}
    for name, crate in json.load(sys.stdin).items():
        try:
            answer[name] = select(tree, base, crate)
        except Doubt as doubt:
            print("plan: every test of %s: %s" % (name, doubt), file=sys.stderr)
    json.dump(answer, sys.stdout)


if __name__ == "__main__":
    main()
