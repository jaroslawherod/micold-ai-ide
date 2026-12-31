"""`micold-flow milestones`: the milestones of an issue's task list and how far each is (contracts/helpers.md). A milestone
is merged when its tasks are ticked in the list on the default branch, so the answer rests on no memory."""

import json
import re
from typing import NamedTuple

from .worktrees import GitFailed, Worktree

# The refs of the default branch of `origin`, in the order they are asked; `HEAD` is what a clone says it is.
DEFAULT_REFS = ("refs/remotes/origin/HEAD", "refs/remotes/origin/main", "refs/remotes/origin/master")
_HEADING = re.compile(r"^(#{1,6})\s+(.*)$")
_MILESTONE = re.compile(r"^(M\d+)\b\s*[—–:-]*\s*(.*)$")
_TASK = re.compile(r"^\s*- \[([ xX])\] (T\d+[a-z]?)(?!\w)")


class Not(Exception):
    """What was asked for is not there."""


class Milestone(NamedTuple):
    id: str
    name: str
    goal: str
    tasks: list


def section(lines, title):
    """The lines under the first heading that is `title`, up to the next heading of its level or above."""
    for at, line in enumerate(lines):
        found = _HEADING.match(line)
        if found and found[2].strip().casefold() == title.casefold():
            level = len(found[1])
            body = []
            for rest in lines[at + 1:]:
                next_one = _HEADING.match(rest)
                if next_one and len(next_one[1]) <= level:
                    break
                body.append(rest)
            return body
    return None


def field(block, name):
    """A `- **Name**: …` field, with its wrapped lines joined."""
    for at, line in enumerate(block):
        found = re.match(r"^- \*\*" + re.escape(name) + r"\*\*:\s*(.*)$", line)
        if found:
            parts = [found[1]]
            for rest in block[at + 1:]:
                if not rest.strip() or rest.lstrip().startswith("- **") or _HEADING.match(rest):
                    break
                parts.append(rest.strip())
            return " ".join(parts).strip()
    return ""


def ids(text, prefix):
    """The ids that `T001–T003, T090` names. A range may be written with a dash of any length, and its end without the
    prefix; one that runs backwards gives its two ends."""
    letter = re.escape(prefix)
    one = r"(?<!\w)" + letter + r"(\d+)([a-z]?)(?!\w)"
    found = []
    for first, suffix, last, end in re.findall(one + r"(?:\s*[-–—]\s*(?:" + letter + r")?(\d+)([a-z]?)(?!\w))?", text):
        width = len(first)
        found.append(f"{prefix}{first}{suffix}")
        if last:
            found += [f"{prefix}{number:0{width}d}" for number in range(int(first) + 1, int(last))]
            found.append(f"{prefix}{int(last):0{width}d}{end}")
    return list(dict.fromkeys(found))


def parse(text):
    """The milestones of a task list in their order. None when it has no section `## Milestones`."""
    lines = section(text.splitlines(), "Milestones")
    if lines is None:
        return None
    heads = []
    for at, line in enumerate(lines):
        found = _HEADING.match(line)
        named = found and _MILESTONE.match(found[2])
        if named:
            heads.append((at, named[1], named[2].replace("🎯 MVP", "").strip()))
    made = []
    for number, (at, one, name) in enumerate(heads):
        block = lines[at + 1:heads[number + 1][0] if number + 1 < len(heads) else len(lines)]
        made.append(Milestone(one, name, field(block, "Deliverable"), ids(field(block, "Tasks"), "T")))
    return made


def ticked(text):
    """Whether each task of the list is ticked, by its id."""
    found = {}
    for line in text.splitlines():
        task = _TASK.match(line)
        if task:
            found[task[2]] = found.get(task[2], True) and task[1] != " "
    return found


def states(text, path):
    """Each milestone of the list at `path`: id, name, state, goal and path."""
    found, done = parse(text), ticked(text)
    if not found:
        raise Not(f"{path} has no milestone under \"## Milestones\"")
    made, unknown = [], []
    for one in found:
        if not one.tasks:
            unknown.append(f"{one.id} names no task")
        absent = [task for task in one.tasks if task not in done]
        if absent:
            unknown.append(f"{one.id} names tasks that the list does not have: {', '.join(absent)}")
        count = sum(done.get(task, False) for task in one.tasks)
        state = "merged" if count == len(one.tasks) else "part" if count else "open"
        made.append({"id": one.id, "name": one.name, "state": state, "goal": one.goal, "path": path})
    if unknown:
        raise Not(f"{path}: " + "; ".join(unknown))
    return made


def _commit(tree, ref):
    """The commit to read: that of `ref`, else of the default branch."""
    if ref:
        found = tree.commit(ref)
        if not found:
            raise GitFailed(f"there is no commit {ref} here: fetch it")
        return found, ref
    for one in DEFAULT_REFS:
        found = tree.commit(one)
        if found:
            return found, "the default branch"
    raise GitFailed("there is no default branch of origin here: fetch it, or give --ref")


def read(root, issue, ref=None):
    """The answer for the issue's task list at `ref`, by default the fetched default branch."""
    tree = Worktree("the checkout", str(root), None)
    commit, ref = _commit(tree, ref)
    wanted = re.compile(rf"specs/{issue}-[^/]+/tasks\.md")
    paths = [path for path in tree.names_at(commit, "specs") if wanted.fullmatch(path)]
    if len(paths) != 1:
        which = "no" if not paths else f"more than one: {', '.join(paths)}; no single"
        raise Not(f"{ref} has {which} specs/{issue}-*/tasks.md")
    found = states(tree.show(commit, paths[0]), paths[0])
    left = [one["id"] for one in found if one["state"] != "merged"]
    return {"milestones": found, "next": left[0] if left else None, "closing": left[0] if len(left) == 1 else None}


def words(answer):
    """The answer in lines."""
    lines = [f"{one['id']} {one['name']}: {one['state']}. {one['goal']} ({one['path']})" for one in answer["milestones"]]
    lines.append(f"next: {answer['next'] or 'none'}")
    if answer["closing"]:
        lines.append(f"closing: {answer['closing']}")
    return "\n".join(lines)


def answer(root, issue, ref=None, as_json=False):
    found = read(root, issue, ref)
    return json.dumps(found, ensure_ascii=False) if as_json else words(found)
