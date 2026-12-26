#!/usr/bin/env python3
"""Refuse new imports from the shared platform code into a product domain (constitution, IX).

`crates/<crate>/src/platform` is the kernel every domain uses, so it imports none of them; only the
start-up code (`runtime.rs`) wires domains together. What imports one today is listed in
`platform-imports.baseline`, one `<file> <crate>::<domain>::...::<item>` (the full path) a line; anything else fails.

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
ROOTS = "crate micold_core micold_daemon micold_e2e micold_orchestrator".split()
IDENT = re.compile(r"\s*(r#)?(\w+|\*)(?:\s+as\s+(\w+))?\s*")
# One pass, so that a `//` in a string starts no comment and a `"` in a comment starts no string.
SKIP = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\bb?r(\#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\[^']+|[^\\'])'""", re.S
)
INLINE_MOD = re.compile(r"\bmod\s+(\w+)\s*\{")


def tree(text, at, prefix, out, aliases):
    """Read the path or `{...}` group at `at` under `prefix`; add each full path to `out` and each
    `as` name of a whole crate to `aliases`."""
    while at < len(text) and text[at].isspace():
        at += 1
    if at < len(text) and text[at] == "{":
        at += 1
        while at < len(text) and text[at] != "}":
            at = tree(text, at, prefix, out, aliases)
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
        return tree(text, at + 2, path, out, aliases)
    out.append(path)
    if found[3] and len(path) == 1:
        aliases[found[3]] = path[0]
    return at


def module_of(path):
    """The module that the file at `path`, relative to its crate's `src`, is."""
    parts = list(path.with_suffix("").parts)
    if parts[-1] in ("mod", "lib", "main"):
        parts.pop()
    return ["crate", *parts]


def inline_mods(text):
    """`(start, end, name)` of each `mod name { ... }` in `text`."""
    spans = []
    for found in INLINE_MOD.finditer(text):
        depth, at = 1, found.end()
        while at < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[at], 0)
            at += 1
        spans.append((found.end(), at, found[1]))
    return spans


def resolve(path):
    """`path` with each `super` taken out together with the module before it."""
    out = []
    for part in path:
        if part == "super" and out:
            out.pop()
        else:
            out.append(part)
    return out


def imports(source, module):
    """Every path into a domain that `source`, the file of module `module`, names."""
    text = SKIP.sub(lambda m: " " if m[0].startswith("/") else '""', source)
    mods = inline_mods(text)
    aliases = {}
    # `use crate as c;` names a root too: a first pass finds those names, a second reads them.
    for _ in range(2):
        found = set()
        roots = "|".join([*ROOTS, *aliases, "super"])
        for start in re.finditer(rf"(?<![\w:])(?:::)?({roots})(?=\s*::|\s+as\s)", text):
            root = start[1]
            prefix = [aliases.get(root, root)]
            if root == "super":
                inside = [name for at, end, name in mods if at <= start.start() < end]
                prefix = [*module, *inside, "super"]
            paths = []
            at = start.end()
            colons = re.compile(r"\s*::").match(text, at)
            if colons:
                tree(text, colons.end(), prefix, paths, aliases)
            else:
                tree(text, start.start(1), [], paths, aliases)
            for path in map(resolve, paths):
                if len(path) > 1 and path[0] in ROOTS and path[1] in DOMAINS:
                    found.add("::".join(path))
    return found


def current(root):
    entries = set()
    for file in sorted(root.glob("crates/*/src/platform/**/*.rs")):
        if file.name in WIRING:
            continue
        name = file.relative_to(root).as_posix()
        module = module_of(Path(*file.relative_to(root).parts[3:]))
        source = file.read_text(encoding="utf-8")
        entries.update(f"{name} {path}" for path in imports(source, module))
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
