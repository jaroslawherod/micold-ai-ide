#!/usr/bin/env python3
"""Every path pattern CI decides with matches at least one tracked file (#2913).

    check-ci-paths.py [<repository root>]

A pattern that matches nothing is silent: a renamed directory leaves `ci-e2e-map.txt`, `.gitattributes`
or a workflow's `paths:` naming the old one, and the tests it selected stop running. CI's `docs check`
job, which has no path gate itself, runs this on every change. Read:

  - the globs of the e2e map (scripts/ci/ci-e2e-map.txt),
  - the `case` patterns with a `/` of the CI scripts (ci-plan.sh and the others of its directory),
  - every pattern of .gitattributes (what classify-change.sh and ci-plan.sh place a path with),
  - the globs of guardrails-scope.conf,
  - the paths the workflows, actions, mise.toml and .claude/settings.json name (`paths:` filters,
    `hashFiles`, commands); a git-ignored one is build output and passes,
  - dependabot.yml's directories and release-please-config.json's extra files.

Prints one `<file>:<line>: <pattern>` line per pattern without a file and exits 1; 2 when a source it
should read is missing or gives no pattern at all (the reader broke, not the pattern).
Tested by scripts/tests/check-ci-paths.test.sh.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

E2E_MAP = "scripts/ci/ci-e2e-map.txt"
GUARDRAILS = "scripts/ci/guardrails-scope.conf"
CI_SCRIPTS = "scripts/ci/*.sh"

# Patterns declared for paths that are not tracked, with the reason.
ALLOWED = {
    (".gitattributes", ".orchestrator/**"): "the coordinator's task books are untracked today",
    (".gitattributes", "/*.png"): "a screenshot at the root is documentation; there is none today",
}

# The top directories a path named by a command starts with, and the root files CI names.
TOP = r"(?:scripts|deploy|packaging|site|apps|packages|crates|assets|ci|docs|specs|evals|e2e|\.github|\.cargo|\.config|\.claude|\.specify)"
NAMED = re.compile(r"(?<![\w@./:$~*-])(?:\./)?(" + TOP + r"/[\w./*@-]*[\w*]|(?:Dockerfile|Containerfile)\.\w+)")
ROOT_PREFIX = re.compile(r"\{\{\s*config_root\s*\}\}/|\$\{?(?:CLAUDE_PROJECT_DIR|GITHUB_WORKSPACE|ROOT|root)\}?\"?/")


def git(root, *args, stdin=None):
    return subprocess.run(["git", "-C", str(root), *args], input=stdin, capture_output=True, text=True)


def bash_glob(pattern):
    """A bash `case` or `[[ == ]]` pattern: `*` also matches `/`."""
    out = "".join(".*" if c == "*" else "." if c == "?" else re.escape(c) for c in pattern)
    return re.compile(out + r"\Z")


def path_glob(pattern):
    """`**` crosses directories, `*` does not (workflow filters, guardrails-scope.conf)."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif pattern[i] == "*":
            out, i = out + "[^/]*", i + 1
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.compile(out + r"\Z")


def attr_glob(pattern):
    """A gitignore-style pattern: anchored when it holds a `/`, else a name at any depth."""
    if "/" in pattern.rstrip("/"):
        return path_glob(pattern.lstrip("/"))
    return path_glob("**/" + pattern)


class Check:
    def __init__(self, root):
        self.root = root
        listed = git(root, "ls-files", "-z")
        if listed.returncode != 0:
            sys.exit(f"check-ci-paths: {listed.stderr.strip()}")
        self.files = [f for f in listed.stdout.split("\0") if f]
        self.dirs = {str(p) for f in self.files for p in Path(f).parents}
        self.stale = []
        self.broken = []

    def matches(self, regex):
        return any(regex.match(f) for f in self.files)

    def report(self, source, line, pattern):
        if (source, pattern) not in ALLOWED:
            self.stale.append(f"{source}:{line}: {pattern}")

    def lines(self, source):
        path = self.root / source
        if not path.is_file():
            self.broken.append(f"{source} is missing")
            return
        yield from enumerate(path.read_text(encoding="utf-8").splitlines(), 1)

    def globs(self, source, found, regex_of):
        """found: (line, pattern) pairs of a source that must hold some."""
        n = 0
        for line, pattern in found:
            n += 1
            if not self.matches(regex_of(pattern)):
                self.report(source, line, pattern)
        if n == 0 and (self.root / source).is_file():
            self.broken.append(f"{source} gave no pattern")

    def e2e_map(self):
        self.globs(E2E_MAP, ((n, text.split("|")[0]) for n, text in self.lines(E2E_MAP)
                             if text.strip() and not text.startswith("#")), bash_glob)

    def guardrails(self):
        self.globs(GUARDRAILS, ((n, text.strip()) for n, text in self.lines(GUARDRAILS)
                                if text.strip() and not re.match(r"\s*(#|\[|\w+\s*=)", text)), path_glob)

    def attributes(self):
        self.globs(".gitattributes", ((n, text.split()[0]) for n, text in self.lines(".gitattributes")
                                      if text.strip() and not text.startswith("#")), attr_glob)

    def case_patterns(self):
        """The arms of the CI scripts' `case "$path" in`: patterns with a `/` and no expansion."""
        arm = re.compile(r"(?:^|\bin\s+|;;\s*)\s*\(?([^\s()'\"`$;][^()'\"`$;]*)\)")
        found = 0
        for script in sorted(self.root.glob(CI_SCRIPTS)):
            source = str(script.relative_to(self.root))
            for n, text in self.lines(source):
                if text.lstrip().startswith("#"):
                    continue
                for alternatives in arm.findall(text):
                    for pattern in (p.strip() for p in alternatives.split("|")):
                        if "/" not in pattern.strip("*") or " " in pattern or not re.match(TOP + "/", pattern):
                            continue
                        found += 1
                        if not self.matches(bash_glob(pattern)):
                            self.report(source, n, pattern)
        if not found:
            self.broken.append(f"{CI_SCRIPTS} gave no case pattern")

    def exists(self, name):
        name = name.rstrip("/")
        return name in self.dirs or self.matches(path_glob(name)) or self.matches(path_glob(name + "/**"))

    def named_paths(self):
        sources = [str(p.relative_to(self.root)) for g in (".github/workflows/*.yml", ".github/actions/*/action.yml")
                   for p in sorted(self.root.glob(g))]
        if not sources:
            self.broken.append(".github/workflows holds no workflow")
        named = []
        for source in [*sources, "mise.toml", ".claude/settings.json"]:
            for n, text in self.lines(source):
                text = re.sub(r"(^|\s)#.*", "", text)
                if re.match(r"\s*description\s*=", text):
                    continue  # prose
                text = ROOT_PREFIX.sub(" ", text)
                for name in NAMED.findall(text):
                    if not self.exists(name):
                        named.append((source, n, name))
        if not named:
            return
        # What the build makes is git-ignored.
        asked = "".join(f"{x[2]}\n{x[2]}/\n" for x in named)  # `dist/` ignores a directory alone
        ignored = set(git(self.root, "check-ignore", "--stdin", stdin=asked).stdout.splitlines())
        for source, n, name in named:
            if name not in ignored and name + "/" not in ignored:
                self.report(source, n, name)

    def dependabot(self):
        source = ".github/dependabot.yml"
        n_found = 0
        for n, text in self.lines(source):
            m = re.match(r"\s*(?:-\s*)?directory:\s*[\"']?([^\s\"'#]+)", text)
            if not m:
                continue
            n_found += 1
            name = m.group(1).strip("/")
            if name and name not in self.dirs:
                self.report(source, n, m.group(1))
        if not n_found and (self.root / source).is_file():
            self.broken.append(f"{source} names no directory")

    def release_please(self):
        source = "release-please-config.json"
        if not (self.root / source).is_file():
            self.broken.append(f"{source} is missing")
            return
        config = json.loads((self.root / source).read_text(encoding="utf-8"))
        for package, settings in config.get("packages", {}).items():
            names = [package] if package != "." else []
            names += [f if isinstance(f, str) else f["path"] for f in settings.get("extra-files", [])]
            for name in names:
                if not self.exists(name.lstrip("/")):
                    self.report(source, 1, name)


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else git(Path(__file__).parent, "rev-parse", "--show-toplevel").stdout.strip())
    check = Check(root.resolve())
    for read in (check.e2e_map, check.guardrails, check.attributes, check.case_patterns, check.named_paths,
                 check.dependabot, check.release_please):
        read()
    for line in check.broken:
        print(f"check-ci-paths: {line}", file=sys.stderr)
    if check.stale:
        print("check-ci-paths: patterns that match no tracked file:", file=sys.stderr)
        print("\n".join(check.stale))
    if check.broken:
        return 2
    if check.stale:
        return 1
    print("check-ci-paths: every pattern matches a tracked file")
    return 0


if __name__ == "__main__":
    sys.exit(main())
