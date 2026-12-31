"""What Git says about the worktrees of a task. It only reads them."""

import hashlib
import os
import re
import stat
import subprocess
from pathlib import Path


class GitFailed(Exception):
    pass


class Worktree:
    def __init__(self, label, path, base):
        self.label, self.path, self.base = label, path, base

    def _git(self, *arguments):
        # Nothing the branch or the user set up may run a program or take a lock here.
        command = ["git", "-C", self.path, "-c", "core.fsmonitor=false", *arguments]
        try:
            done = subprocess.run(command, env={**os.environ, "GIT_OPTIONAL_LOCKS": "0", "LC_ALL": "C"}, capture_output=True, check=False)
        except OSError as error:
            raise GitFailed(f"Git cannot be run: {error}") from error
        if done.returncode:
            said = done.stderr.decode("utf-8", "replace").strip() or f"it ended with {done.returncode}"
            raise GitFailed(f"git {' '.join(arguments)} in {self.label}: {said}")
        return done.stdout

    def _names(self, *arguments):
        return [os.fsdecode(name) for name in self._git(*arguments).split(b"\0") if name]

    def origin(self):
        """The URL of the remote `origin`."""
        return self._git("remote", "get-url", "origin").decode("utf-8", "replace").strip()

    def head(self):
        return self._git("rev-parse", "HEAD").decode().strip()

    def commit(self, ref):
        """The commit that the ref leads to; None when it leads to none."""
        try:
            return self._git("rev-parse", "--verify", "--quiet", "--end-of-options", f"{ref}^{{commit}}").decode().strip()
        except GitFailed:
            return None

    def names_at(self, ref, folder):
        """The files below `folder` in the commit of `ref`."""
        return self._names("ls-tree", "-r", "-z", "--name-only", "--full-tree", ref, "--", folder)

    def show(self, ref, path):
        """The text of a file in the commit of `ref`."""
        return self._git("cat-file", "blob", f"{ref}:{path}").decode("utf-8", "replace")

    def added(self, base, head):
        """The path and blob of each file that is in `head` and is not as in `base`; a deleted one is in neither."""
        parts = self._git("diff", "--no-ext-diff", "--no-renames", "--raw", "--no-abbrev", "-z", base, head).split(b"\0")
        return [(os.fsdecode(name), said.split()[3].decode()) for said, name in zip(parts[::2], parts[1::2]) if said.split()[4] != b"D"]

    def messages(self, base, head):
        """The message of each commit of `head` that `base` has not."""
        return self._git("log", "--format=%B%x00", f"{base}..{head}").decode("utf-8", "replace").split("\0")

    def merge_base(self):
        return self._git("merge-base", "HEAD", f"refs/remotes/origin/{self.base}").decode().strip()

    def _untracked(self):
        return self._names("ls-files", "--others", "--exclude-standard", "-z")

    def uncommitted(self):
        """The files, those that Git does not know included, that are not as in the commit."""
        return sorted(entry[3:] for entry in self._names("status", "--porcelain=v1", "--untracked-files=all", "--no-renames", "-z"))

    def changed(self, base, head):
        """What the task changed: from `base` to `head`, and not committed yet."""
        return {*self._names("diff", "--no-ext-diff", "--no-renames", "--name-only", "-z", base, head), *self.uncommitted()}

    def state(self):
        """A hash of the commit and of every file that Git does not ignore."""
        found = hashlib.sha256()
        for part in [self.head().encode(), self._git("diff", "--no-ext-diff", "--no-textconv", "--binary", "--full-index", "HEAD")]:
            found.update(hashlib.sha256(part).digest())
        for name in sorted(self._untracked()):
            path = Path(self.path, name)
            try:
                mode = os.lstat(path).st_mode
                content = os.fsencode(os.readlink(path)) if stat.S_ISLNK(mode) else path.read_bytes() if stat.S_ISREG(mode) else b""
            except OSError:
                mode, content = 0, b""
            for part in [os.fsencode(name), str(mode).encode(), content]:
                found.update(hashlib.sha256(part).digest())
        return found.hexdigest()


def pattern(glob):
    """`*` and `?` stop at `/`, `**` does not, `[…]` is one of these characters."""
    made, at = "", 0
    while at < len(glob):
        if glob.startswith("**/", at) and (at == 0 or glob[at - 1] == "/"):
            made, at = made + "(?:[^/]+/)*", at + 3
        elif glob.startswith("**", at):
            made, at = made + ".*", at + 2
        elif glob[at] in "*?":
            made, at = made + ("[^/]*" if glob[at] == "*" else "[^/]"), at + 1
        else:
            one = re.compile(r"\[([!^]?)(\]?[^\]/]*)\]").match(glob, at)
            if one and one[2]:
                held = re.sub(r"([\\\[\]^&~|])", r"\\\1", one[2])
                made, at = made + f"(?!/)[{'^' if one[1] else ''}{held}]", one.end()
            else:
                made, at = made + re.escape(glob[at]), at + 1
    try:
        return re.compile(made, re.DOTALL)
    except re.error:
        # A range that runs backwards, such as `[z-a]`: the characters as they stand.
        return re.compile(re.escape(glob))
