"""The files of a checkout, of the framework itself, and of the frozen folder."""

import base64
import hashlib
import json
import os
import re
import stat
import zipfile
from pathlib import Path

FILE_LIMIT = 256 * 1024


def _framework():
    """The folder that holds `steps/` and `presets/`; inside the single file it is the archive."""
    root = Path(__file__).parent.parent
    return zipfile.Path(root) if root.is_file() else root.resolve()


FRAMEWORK = _framework()
RELEASE = json.loads((FRAMEWORK / ".claude-plugin" / "plugin.json").read_text(encoding="utf-8"))["version"]


class Refused(Exception):
    """A file that is there and may not be used; `path` is relative to the checkout."""

    def __init__(self, path, reason):
        super().__init__(f"{path}: {reason}")
        self.path, self.reason = path, reason


def leaves_folder(path):
    return path.startswith("/") or "\\" in path or re.match("[A-Za-z]:", path) is not None or ".." in path.split("/")


def printable(name):
    """The name of a file as a text that can be written; what is not UTF-8 in it becomes `?`."""
    return name.encode("utf-8", "replace").decode("utf-8")


class Checkout:
    """What lies below `root`. A link is refused, because what it leads to is not what was checked."""

    def __init__(self, root):
        self.root = Path(root)

    def _state(self, path):
        """What stands at `path`, None when there is nothing."""
        parts = path.split("/")
        found = None
        for length in range(1, len(parts) + 1):
            part = "/".join(parts[:length])
            try:
                found = os.lstat(self.root / part)
            except (FileNotFoundError, NotADirectoryError):
                return None
            if stat.S_ISLNK(found.st_mode):
                raise Refused(part, "a link reaches outside the step's folder")
        return found

    def read(self, path):
        found = self._state(path)
        if found is None or not stat.S_ISREG(found.st_mode):
            return None
        if found.st_size > FILE_LIMIT:
            raise Refused(path, "is larger than 256 KiB")
        return (self.root / path).read_bytes()

    def folder(self, path, refused=None):
        """Each file below `path`: its bytes, and whether it can be executed. None when there is no such folder. With a
        list `refused`, what may not be used is put there and the rest is read."""
        found = self._state(path)
        if found is None or not stat.S_ISDIR(found.st_mode):
            return None
        files = {}
        for name in self.names(path):
            entry = f"{path}/{name}"
            try:
                if printable(name) != name:
                    raise Refused(printable(entry), "has a name that is not UTF-8")
                state = self._state(entry)
                if stat.S_ISDIR(state.st_mode):
                    files.update({f"{name}/{below}": file for below, file in self.folder(entry, refused).items()})
                elif stat.S_ISREG(state.st_mode):
                    files[name] = (self.read(entry), bool(state.st_mode & 0o111))
            except Refused as found:
                if refused is None:
                    raise
                refused.append(found)
        return files

    def names(self, path):
        try:
            return sorted(os.listdir(self.root / path))
        except (FileNotFoundError, NotADirectoryError):
            return []


def default_steps():
    return sorted(entry.name for entry in (FRAMEWORK / "steps").iterdir())


def default_step(name):
    """The files of a default step, as `Checkout.folder` gives those of a project."""
    if name not in default_steps():
        return None
    return {file.name: (file.read_bytes(), False) for file in sorted((FRAMEWORK / "steps" / name).iterdir(), key=lambda one: one.name)}


def frozen(content, executable):
    """A file as the bundle holds it."""
    try:
        return {"text": content.decode("utf-8"), "executable": executable}
    except UnicodeDecodeError:
        return {"base64": base64.b64encode(content).decode("ascii"), "executable": executable}


def digest(step, files):
    """What a step runs: its line, or its folder, and its skills, as they stand in the frozen `files`."""
    held = []
    for root in [step["folder"], *(f"skills/{name}" for name in step["skills"])]:
        for path, file in files.items():
            if root and path.startswith(root + "/"):
                content = file["text"].encode("utf-8") if "text" in file else base64.b64decode(file["base64"])
                held.append([path, file["executable"], hashlib.sha256(content).hexdigest()])
    text = json.dumps([step["run"], sorted(held)], ensure_ascii=False)
    return "sha256:" + hashlib.sha256(text.encode("utf-8")).hexdigest()
