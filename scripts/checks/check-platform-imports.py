#!/usr/bin/env python3
"""Refuse new imports from the shared platform code into a product domain (constitution, IX).

`crates/<crate>/src/platform` is the kernel every domain uses, so it imports none of them; only the
start-up code (`runtime.rs`) wires domains together. What imports one today is listed in
`platform-imports.baseline`, one `<file> <crate>::<domain>::<item>` a line; anything else fails.

Run with `--update` to rewrite the baseline, which is for taking entries out as they are worked
off. CHECK_ROOT overrides the repository root.
"""

import os
import re
import sys
from pathlib import Path

DOMAINS = "access coordination fleet review sessions trackers workspaces".split()
WIRING = {"runtime.rs"}
BASELINE = "scripts/checks/platform-imports.baseline"
PATH_START = re.compile(r"\b(crate|micold_core|micold_daemon|micold_orchestrator)\s*::\s*")
IDENT = re.compile(r"\s*(r#)?(\w+|\*)(\s+as\s+\w+)?\s*")
COMMENT = re.compile(r"//[^\n]*|/\*.*?\*/", re.S)


def tree(text, at, prefix, out):
    """Read the path or `{...}` group at `at` under `prefix`; add each full path to `out`."""
    while at < len(text) and text[at].isspace():
        at += 1
    if at < len(text) and text[at] == "{":
        at += 1
        while at < len(text) and text[at] != "}":
            at = tree(text, at, prefix, out)
            while at < len(text) and text[at] in ", \t\r\n":
                at += 1
        return at + 1
    found = IDENT.match(text, at)
    if not found:
        out.append(prefix)
        return at + 1
    path = prefix if found[2] == "self" else prefix + [found[2]]
    at = found.end()
    if text.startswith("::", at):
        return tree(text, at + 2, path, out)
    out.append(path)
    return at


def imports(source):
    """Every `<crate>::<domain>[::<item>]` that `source` names."""
    text = COMMENT.sub("", source)
    found = set()
    for start in PATH_START.finditer(text):
        paths = []
        tree(text, start.end(), [start[1]], paths)
        found.update("::".join(p[:3]) for p in paths if len(p) > 1 and p[1] in DOMAINS)
    return found


def current(root):
    entries = set()
    for file in sorted(root.glob("crates/*/src/platform/**/*.rs")):
        if file.name in WIRING:
            continue
        name = file.relative_to(root).as_posix()
        entries.update(f"{name} {path}" for path in imports(file.read_text(encoding="utf-8")))
    return entries


def main():
    root = Path(os.environ.get("CHECK_ROOT") or Path(__file__).resolve().parents[2])
    baseline = root / BASELINE
    now = current(root)
    if "--update" in sys.argv[1:]:
        baseline.write_text("".join(f"{e}\n" for e in sorted(now)), encoding="utf-8")
        return 0
    known = set(baseline.read_text(encoding="utf-8").splitlines())
    new = sorted(now - known)
    for entry in new:
        file, path = entry.split(" ", 1)
        print(f"{file}: new import of a product domain from platform code: {path}")
    if new:
        print(
            "platform/ imports no domain: move the code into the domain, or wire it in runtime.rs "
            "(docs/development/session-operations.md)",
            file=sys.stderr,
        )
        return 1
    gone = len(known - now)
    if gone:
        print(f"{gone} baseline entries are gone: run {Path(__file__).name} --update")
    return 0


if __name__ == "__main__":
    sys.exit(main())
