"""A task as the daemon gives it to a worker: worktrees with an `origin`, the frozen flow, the context and the journal."""

import base64
import json
import os
import subprocess
import tempfile
from pathlib import Path
from unittest import mock

from micold_flow import runner

from ..support import FLOW, HEAD, combined, step, write

GIT = {"GIT_AUTHOR_NAME": "a", "GIT_AUTHOR_EMAIL": "a@example.org", "GIT_COMMITTER_NAME": "a", "GIT_COMMITTER_EMAIL": "a@example.org",
       "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z", "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z", "GIT_CONFIG_GLOBAL": "/dev/null",
       "GIT_CONFIG_NOSYSTEM": "1"}
CONTEXT = {"format": 1, "task": "t-1", "start": 1, "issue": {"repository": "acme/shop", "number": 12}, "labels": [], "fast_path": False,
           "repositories": [{"label": "shop", "base": "main", "harness": True}]}


def flow(actions, *steps):
    """The files of a project whose `flow.toml` has these lines."""
    files = {FLOW: HEAD + actions}
    for name, content in steps:
        files.update(step(name, content))
    return files


def git(path, *arguments):
    done = subprocess.run(["git", "-C", str(path), *arguments], env={**os.environ, **GIT}, capture_output=True, check=True)
    return done.stdout.decode().strip()


def repository(path, files):
    """A worktree on a branch, with `files` on its `origin/main`."""
    path.mkdir(parents=True)
    git(path, "init", "-q", "-b", "main")
    write(path, files)
    git(path, "add", "-A")
    git(path, "commit", "-q", "--allow-empty", "-m", "base")
    git(path, "update-ref", "refs/remotes/origin/main", "HEAD")
    git(path, "switch", "-q", "-c", "work")


def freeze(bundle, folder):
    """Write the files of a bundle, as the daemon does."""
    for name, file in bundle["files"].items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(file["text"].encode() if "text" in file else base64.b64decode(file["base64"]))
        path.chmod(0o755 if file["executable"] else 0o644)


class Stand:
    """`files`: the project's flow. `context`: what is different from CONTEXT. `more`: labels of more repositories."""

    def __init__(self, test, files=None, more=(), bundle=None, **context):
        scratch = tempfile.TemporaryDirectory()
        test.addCleanup(scratch.cleanup)
        self.test, self.root, self.launch = test, Path(scratch.name), "one"
        self.bundle = bundle or combined(test, files or {}).bundle
        self.context = {**CONTEXT, **context}
        self.context["repositories"] = CONTEXT["repositories"] + [{"label": label, "base": "main", "harness": False} for label in more]
        self.trees = {}
        for label in ["shop", *more]:
            self.trees[label] = self.root / "trees" / label
            repository(self.trees[label], {"README.md": "x\n"})
        self.work = self.trees["shop"]
        self.folder, self.journal = self.root / "flow", self.root / "journal.json"
        freeze(self.bundle, self.folder)
        self.write_context()

    def write_context(self):
        (self.root / "context.json").write_text(json.dumps(self.context), encoding="utf-8")

    def environment(self):
        return {"PATH": os.environ["PATH"], "HOME": str(self.root), "MICOLD_FLOW_DIR": str(self.folder), "MICOLD_FLOW_LAUNCH": self.launch,
                "MICOLD_FLOW_CONTEXT": str(self.root / "context.json"), "MICOLD_FLOW_JOURNAL": str(self.journal),
                "MICOLD_FLOW_REPOS": json.dumps([{"label": label, "path": str(path)} for label, path in self.trees.items()])}

    def call(self, name, *arguments):
        """Exit code and answer."""
        return runner.call(name, list(arguments), self.environment(), "micold-flow")

    def says(self, name, *arguments):
        """The first line of the answer."""
        return self.call(name, *arguments)[1].split("\n")[0]

    def next(self):
        """The id of the step that is given, or the first line."""
        line = self.given()
        return line.split()[1] if line.startswith("step ") else line

    def given(self):
        """The line that names the step, or the first line."""
        return self.call("next")[1].removeprefix("cut off: run it again\n").split("\n")[0]

    def commit(self, name="work.txt", text=None, label="shop"):
        path = self.trees[label] / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text if text is not None else f"{len(self.head(label))} {self.head(label)}\n", encoding="utf-8")
        git(self.trees[label], "add", "-A")
        git(self.trees[label], "commit", "-q", "-m", name)

    def head(self, label="shop"):
        return git(self.trees[label], "rev-parse", "HEAD")

    def read_journal(self):
        return json.loads(self.journal.read_text(encoding="utf-8"))

    def passes(self, until=None):
        """Go on, with each step passing, until the step `until` is given or no step is. The ids in their order."""
        given = []
        while True:
            line = self.given()
            if not line.startswith("step ") or line.split()[1] == until:
                return given, line
            _, name, kind = line.split(maxsplit=3)[:3]
            given.append(name)
            self.test.assertLess(len(given), 50)
            if kind == "(command):":
                code, answer = self.call("run", name)
            elif kind == "(review):":
                self.call("begin", name)
                code, answer = self.call("verdict", name, "clean")
            else:
                code, answer = self.call("done", name)
            self.test.assertEqual((code, answer.split("\n")[0]), (0, f"passed: {name}"), answer)

    def to(self, step):
        """Go on until `step` is given."""
        line = self.passes(step)[1]
        if line == "wait: hand in the plan":
            self.call("at", "implement")
            line = self.passes(step)[1]
        self.test.assertTrue(line.startswith(f"step {step} "), line)

    def later(self, minutes):
        """The clock of the runner, moved on, for a `with`."""
        now = runner.clock()
        return mock.patch.object(runner, "clock", lambda: now + minutes * 60)
