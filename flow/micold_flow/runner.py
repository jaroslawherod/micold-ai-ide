"""The flow in a worker (contracts/runner.md): which step is next, what counts as an attempt, and the journal.

Every call reads the journal, answers with a text and writes the journal. It asks nobody but Git."""

import contextlib
import difflib
import fcntl
import hashlib
import json
import os
import tempfile
import time
import uuid
from pathlib import Path
from typing import NamedTuple

from . import process
from .files import Checkout, Refused, digest, frozen, printable
from .worktrees import GitFailed, Worktree, pattern

# Of the journal and of the context of a task.
FORMAT = 1
# Of the flow of a task: 2 has a preset with named flows, or uses a form that format 1 has not.
FLOW_FORMAT = 2
# Stands for the answer that asks for the flow, where no step can be found without one.
NAME_THE_FLOW = "name the flow"
CHECKED = ("check", "review")
RETURNS = {"red": "on-red", "changes": "on-changes", "conflict": "on-conflict"}
# A pull request merged and more follow: no action of its own, a new visit of Implement.
MERGED = "merged"
COLUMNS = ("todo", "plan", "implement", "done")
MOST_ATTEMPTS = 3
MINUTE = 60
# What the call of a command gets on top of the command's own limit, so that this one always comes first.
LEEWAY = 30
# How long a command may take to end after it was told to.
GRACE = 5
# What a result keeps of a reason, and of how many sets of commits it keeps what was found.
MOST_REASON = 1000
MOST_FOUND = 8
NOT_FOR_COMMANDS = ("MICOLD_FLOW_PROGRAM", "MICOLD_FLOW_DIR", "MICOLD_FLOW_CONTEXT", "MICOLD_FLOW_JOURNAL", "MICOLD_FLOW_LAUNCH")
STOP = "stop: ask your coordinator"
# The line of a commit's message that says a step about documents passed for them as they were (`of`).
PASSED = "Micold-Flow-Passed:"

clock = time.time


class Stop(Exception):
    """The flow cannot go on; the worker asks its coordinator."""


class Misuse(Exception):
    """A call that makes no sense where the flow stands. It changed nothing."""


class Why(NamedTuple):
    """The reason of a result, as text and, where the program itself gives it, as a code with a value."""

    text: str | None
    code: str | None = None
    value: str | None = None


NOTHING = Why(None)
CUT_OFF = "cut_off"


def call(name, arguments, environment, program):
    """Exit code and answer of a call. `program`: how the worker calls this."""
    try:
        return getattr(_Runner(environment, program), name)(*arguments)
    except (Stop, GitFailed) as stop:
        return 2, f"{STOP}\n{stop}"
    except process.Ended as ended:
        # Nobody is there to read an answer; the journal says that the command began.
        return 128 + ended.args[0], ""


def _document(text, what, newest=FORMAT):
    """JSON of a format that this program knows."""
    try:
        document = json.loads(text)
    except ValueError as error:
        raise Stop(f"{what} cannot be read: {error}") from error
    if not isinstance(document, dict) or type(document.get("format")) is not int:
        raise Stop(f"{what} states no format.")
    if not 1 <= document["format"] <= newest:
        raise Stop(f"{what} has format {document['format']}. This program reads formats up to {newest}.")
    return document


def _read(path, what):
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise Stop(f"{what} cannot be read: {error}") from error


class _Runner:
    def __init__(self, environment, program):
        self.environment, self.program = environment, program
        for name in ["MICOLD_FLOW_CONTEXT", "MICOLD_FLOW_DIR", "MICOLD_FLOW_JOURNAL", "MICOLD_FLOW_REPOS"]:
            if not environment.get(name):
                raise Stop(f"{name} is not set, so this session does not know the flow of its task.")
        self.folder = Path(environment["MICOLD_FLOW_DIR"])
        self.path = Path(environment["MICOLD_FLOW_JOURNAL"])
        self.launch = environment.get("MICOLD_FLOW_LAUNCH", "")
        self.context = _document(_read(Path(environment["MICOLD_FLOW_CONTEXT"]), "The context of the task"), "The context of the task")
        flow = _document(_read(self.folder / "flow.json", "The flow of the task"), "The flow of the task", FLOW_FORMAT)
        try:
            # The names of the preset's flows; none for a preset with the one flow.
            self.flows = list(flow.get("flows", []))
            self.actions = {action["action"]: action for action in flow["actions"]}
            self.steps = {step["id"]: (action, step) for action in flow["actions"] for step in action["steps"]}
            self.labels = {label.casefold() for label in self.context["labels"]}
            self.fast_path, self.issue = self.context["fast_path"], self.context["issue"]
            paths = {one["label"]: one["path"] for one in json.loads(environment["MICOLD_FLOW_REPOS"])}
            repositories = self.context["repositories"]
            self.trees = [Worktree(one["label"], paths[one["label"]], one["base"]) for one in repositories]
            self.harness = next(tree for tree, one in zip(self.trees, repositories) if one["harness"])
            self.context["task"]
        except (KeyError, TypeError, AttributeError, ValueError, StopIteration) as error:
            raise Stop(f"The flow, the context of the task and its worktrees do not fit together: {error!r}") from error
        self.journal, self.before, self.fresh, self.found = None, None, False, None

    # The journal

    @contextlib.contextmanager
    def opened(self, check=None, settle=True):
        """The journal, for one call at a time; written when the call ends, also with a stop. `check` refuses a call that
        makes no sense, before such a call ends a command that still runs."""
        held = os.open(self.path.parent, os.O_RDONLY)
        try:
            fcntl.flock(held, fcntl.LOCK_EX)
            self._load()
            if check:
                check()
            if settle:
                self._settle()
            try:
                if check:
                    self._go_on()
                yield self.journal
            except (Stop, GitFailed):
                self._save()
                raise
            self._save()
        finally:
            os.close(held)

    def _load(self):
        self.fresh, self.found, self.before = not self.path.exists(), None, None
        if self.fresh:
            first = next(iter(self.actions.values()))
            self.journal = {
                "format": FORMAT, "column": first["column"], "returned": None, "flow": "default", "current": None, "running": None,
                "marks": {}, "attempts": {}, "corrected": False, "stop": None, "planning": False, "visit": 1, "log": [],
            }
        else:
            text = _read(self.path, "The journal of the flow")
            self.journal, self.before = (_document(text, "The journal of the flow") for _ in range(2))
        if "results" not in self.journal:
            self._begin_results()

    def _begin_results(self):
        """The keys for the runtime. A journal from before them gets the results that its marks and its log still tell, without a time."""
        journal = self.journal
        entries = {}
        for entry in journal["log"]:
            if entry["id"] in self.steps:
                entries.setdefault(entry["id"], {})[entry["result"]] = entry
                entries[entry["id"]]["last"] = entry
        planned = journal.get("planning") or any(self.steps[step][0]["column"] == "plan" for step in entries)
        journal.update(began=_milliseconds(), changes=0, planned=bool(self.fast_path and planned), results={})
        for name, said in entries.items():
            mark = journal["marks"].get(name, {})
            # The log says once that a step did not apply, so its last entry can be older than the mark.
            marked = {"passed over": "did not apply"}.get(mark.get("result"), mark.get("result"))
            entry = said.get(marked, said["last"])
            stopped = journal["stop"] and journal["stop"]["id"] == name
            self._result(*self.steps[name], "stopped" if stopped else entry["result"], Why(entry["reason"]), _seen(mark), at=None)

    def _save(self):
        if self.journal == self.before:
            return
        self.journal["changes"] += 1
        handle, name = tempfile.mkstemp(dir=self.path.parent, prefix=f".{self.path.name}.")
        try:
            with open(handle, "w", encoding="utf-8") as file:
                json.dump(self.journal, file, ensure_ascii=False)
            os.replace(name, self.path)
        except BaseException:
            os.unlink(name)
            raise

    def _settle(self):
        """End what a run left over that was cut off, and give the step in hand its time in a new launch."""
        running, current = self.journal["running"], self.journal["current"]
        if running:
            process.end(running["run"], GRACE)
            self.journal["running"] = None
            action, step = self.steps[running["id"]]
            if running["launch"] == self.launch:
                self._count(action, step, Why("it was cut off", CUT_OFF), seen=_seen(current))
            else:
                why = Why("it was cut off with its session", CUT_OFF)
                self._note(action, step, "failed", why.text)
                self._result(action, step, "failed", why, _seen(current))
            current = self.journal["current"] = None if self.journal["stop"] else self._given(running["id"], cut=True)
        if current and current["launch"] != self.launch:
            self.journal["current"] = self._given(current["id"], cut=current["cut"])

    def _given(self, step, cut=False):
        given = {"id": step, "launch": self.launch, "since": clock(), "begun": None, "cut": cut}
        if self.steps[step][0]["action"] in CHECKED:
            given["heads"], given["clean"] = self._commits()
        return given

    def _note(self, action, step, result, reason=None, commit=None):
        entry = {"visit": self.journal["visit"], "action": action["action"], "id": step and step["id"], "name": step and step["name"],
                 "kind": step and step["kind"], "result": result, "reason": reason, "commit": commit}
        # What did not apply is found again for each new commit, and said once.
        if result in ("passed", "failed") or entry not in self.journal["log"]:
            self.journal["log"].append(entry)

    def _result(self, action, step, result, why=NOTHING, seen=None, **known):
        """Keep the last result of a step for the runtime (specs/3061-visible-steps/contracts/steps.md). `seen`: the commits and
        whether nothing was uncommitted, when it is not what is there now. `known`: what is not as at a result of now. No output of
        a command comes here."""
        text = why.text and why.text[:MOST_REASON]
        kept = {"result": result, "at": _milliseconds(), "code": why.code, "value": why.value, "reason": text, "cut": text != why.text, **known}
        if action["action"] in CHECKED:
            heads, clean = seen or self._commits()
            found = self.journal["results"].get(step["id"], {}).get("found", [])
            if clean and heads:
                found = [one for one in found if one["heads"] != heads][1 - MOST_FOUND:]
                found.append({**{key: kept[key] for key in ("result", "at", "code", "value", "reason", "cut")}, "heads": heads})
            kept.update(heads=heads, clean=clean, found=found)
        self.journal["results"][step["id"]] = kept

    def _visit(self, column, returned=None):
        self.journal.update(column=column, returned=returned, current=None, running=None, marks={}, attempts={}, corrected=False, stop=None,
                            planning=False)
        self.journal["visit"] += 1
        if column == "done":
            self.journal["merged"] = True

    # The commits

    def _now(self):
        """Commit by label, and the files that are not committed. Asked once in a call."""
        if self.found is None:
            left = [name if len(self.trees) == 1 else f"{tree.label}: {name}" for tree in self.trees for name in tree.uncommitted()]
            self.found = {tree.label: tree.head() for tree in self.trees}, left
        return self.found

    def _commits(self):
        """Commit by label and whether nothing is uncommitted, for a result; none when Git cannot tell."""
        try:
            heads, left = self._now()
        except GitFailed:
            return None, False
        return heads, not left

    def _mark(self, action, step, result):
        self.journal["marks"][step["id"]] = {"result": result}
        if action["action"] in CHECKED:
            heads, left = self._now()
            self.journal["marks"][step["id"]].update(heads=heads, clean=not left)

    def _drop_other_commits(self):
        """Take back what passed in `check` and `review` for another commit than the one that is there now."""
        marks = self.journal["marks"]
        checked = [step for name in CHECKED if name in self.actions for step in self.actions[name]["steps"] if step["id"] in marks]
        if not checked:
            return
        heads, left = self._now()
        old = [step for step in checked if left or not marks[step["id"]]["clean"] or marks[step["id"]]["heads"] != heads]
        dropped = [(step, marks.pop(step["id"])) for step in old]
        passed = [step for step, mark in dropped if mark["result"] == "passed"]
        if self.journal["corrected"]:
            # The failure was counted; the new commit corrects it.
            self.journal["corrected"] = not passed
            return
        for step in passed:
            attempts = self.journal["attempts"]
            attempts[step["id"]] = attempts.get(step["id"], 0) + 1
        for step in passed:
            if self.journal["attempts"][step["id"]] >= MOST_ATTEMPTS:
                why = f"the commit, or a file, changed again after it had passed; after {MOST_ATTEMPTS} attempts the coordinator decides"
                self._stop(self.steps[step["id"]][0], step, Why(why, "commit_changed"), failed=False)

    def _remember(self):
        """Where each branch left the default branch, and its head. After the merge Git no longer tells them."""
        kept = self.journal.setdefault("branches", {})
        for tree in self.trees:
            try:
                base, head = tree.merge_base(), self._now()[0][tree.label]
            except GitFailed:
                # The default branch was never fetched. A step that needs it says so.
                continue
            if base != head or tree.label not in kept:
                if self.journal.get("merged") and tree.label in kept:
                    # A merge moved what Git calls the start of the branch; the task began where it did.
                    base = kept[tree.label]["base"]
                kept[tree.label] = {"base": base, "head": head}

    def _branch(self, tree):
        """The commits between which the task's changes lie; in Done those from before the merge."""
        kept = self.journal.get("branches", {}).get(tree.label) if self.journal["column"] == "done" else None
        return (kept["base"], kept["head"]) if kept else (tree.merge_base(), tree.head())

    # What an attempt comes to

    def _passed(self, step):
        action, step = self.steps[step]
        if action["action"] == "choose-flow":
            self.journal.pop("choosing", None)
        self._mark(action, step, "passed")
        self.journal["current"] = None
        commit = None
        if action["action"] in CHECKED:
            self.journal["corrected"] = False
            commit = self._now()[0][self.harness.label]
        self._note(action, step, "passed", commit=commit)
        self._result(action, step, "passed")
        if self.journal["column"] == "implement":
            self._remember()
        chosen = f"Call `{self.program} flow <name>` with the flow that was chosen, unless you did. Then call" if action["action"] == "choose-flow" else "Call"
        documents = step.get("of") and self._documents(step)
        if documents:
            chosen = (f"In {self.harness.path}, run `git commit --allow-empty -m \"flow: {step['name']} passed\" "
                      f"-m \"{PASSED} {step['name']} {documents}\"`, so that it is not done again for the same documents. "
                      f"Then call")
        return 0, f"passed: {step['id']}\n{chosen} `{self.program} next`."

    def _count(self, action, step, why, output="", seen=None):
        """A failed attempt; the third ends the visit until the coordinator answers."""
        attempts = self.journal["attempts"]
        attempts[step["id"]] = attempts.get(step["id"], 0) + 1
        self.journal["current"] = None
        if action["action"] in CHECKED:
            self.journal["corrected"] = True
        self._note(action, step, "failed", why.text)
        third = attempts[step["id"]] >= MOST_ATTEMPTS
        self._result(action, step, "stopped" if third else "failed", why, seen)
        if third:
            self.journal["stop"] = {"id": step["id"], "reason": f"{why.text}; after {MOST_ATTEMPTS} attempts the coordinator decides{output}"}

    def _failed(self, step, why, output=""):
        """The step says no: of `ready` that is an answer, of any other a failed attempt."""
        action, step = self.steps[step]
        if action["action"] == "ready":
            self._note(action, step, "failed", why.text)
            self._result(action, step, "failed", why)
            self.journal["current"] = None
            return f"wait: report that the task is not ready\nReport what is missing, as your instructions say, and write no plan.{output}"
        return self._again(action, step, why, output)

    def _again(self, action, step, why, output="", seen=None):
        self._count(action, step, why, output, seen)
        self._go_on()
        left = MOST_ATTEMPTS - self.journal["attempts"][step["id"]]
        return (f"failed: {step['id']}\n{why.text[0].upper()}{why.text[1:]}. {left} of {MOST_ATTEMPTS} attempts left. "
                f"Correct the cause, commit, and call `{self.program} next`.{output}")

    def _stop(self, action, step, why, output="", failed=True, late=False):
        self.journal["current"] = None
        if failed and action["action"] in CHECKED:
            self.journal["corrected"] = True
        self._note(action, step, "stopped", why.text)
        self._result(action, step, "stopped", why)
        self.journal["stop"] = {"id": step["id"], "reason": why.text + output, "late": late}
        self._go_on()

    def _go_on(self):
        """Refuse everything while a stop waits for its answer."""
        stop = self.journal["stop"]
        if stop:
            raise Stop(f"Step {stop['id']} ({self.steps[stop['id']][1]['name']}): {stop['reason']}\n\n"
                       f"Once your coordinator has answered, and you did what it says, call `{self.program} answered` and then `{self.program} next`.")

    def _in_hand(self, step, kinds):
        """Refuse a call for a step that was not given out, or is of none of these kinds."""
        current = self.journal["current"]
        if self.journal["stop"]:
            raise Misuse(f"the flow is stopped at {self.journal['stop']['id']}: call `{self.program} next` for the reason")
        if not current or current["id"] != step:
            raise Misuse(f"{step} is not the step in hand" + (f", {current['id']} is" if current else "") + f": call `{self.program} next`")
        kind = self.steps[step][1]["kind"]
        if kind not in kinds:
            raise Misuse(f"{step} is a {kind}: call `{self.program} next` for how to do it")

    def _in_time(self, action, step):
        if clock() - self.journal["current"]["since"] > step["minutes"] * MINUTE:
            self._stop(action, step, _over(step), late=True)

    def _unchanged(self, step):
        """A step whose files are not those the task was started with is not run."""
        frozen_folder, files = Checkout(self.folder), {}
        try:
            for root in [step["folder"], *(f"skills/{name}" for name in step["skills"])]:
                if root:
                    files.update({f"{root}/{path}": frozen(*file) for path, file in (frozen_folder.folder(root) or {}).items()})
            same = digest(step, files) == step["digest"]
        except (Refused, OSError):
            same = False
        if not same:
            raise Stop(f"Step {step['id']} ({step['name']}): its files are not those that the task was started with. It is not run.")

    # Which step is next

    def _without_plan(self):
        """Whether the actions of Plan are left out: on the fast path, until the worker says that its task went back to Plan."""
        return self.fast_path and not self.journal.get("planning")

    def _stage(self):
        """The actions from the first one of the column to the next report, in their order."""
        journal = self.journal
        if journal["returned"]:
            return [journal["returned"], *CHECKED]
        if journal.get("choosing"):
            return ["choose-flow", *(name for name, action in self.actions.items() if action["column"] == "plan")]
        columns = [journal["column"]]
        if journal["column"] == "todo":
            columns.append("plan")
        if self._without_plan() and columns[-1] == "plan":
            columns.append("implement")
        return [name for name, action in self.actions.items() if action["column"] in columns and name not in RETURNS.values()]

    def _open_step(self):
        """The first step that is neither done nor passed over."""
        for name in self._stage():
            action = self.actions[name]
            if self._without_plan() and action["column"] == "plan":
                self._note(action, None, "left out", "the task is on the fast path")
                continue
            if action["skipped"]:
                self._note(action, None, "skipped", action["skipped"])
            elif not action["steps"]:
                self._note(action, None, "nothing to do", "the project names no step")
            for step in action["steps"]:
                if step["id"] in self.journal["marks"]:
                    continue
                # Which steps are the flow's is not known without its name; none is passed over for want of it.
                if step["when"]["flow"] is not None and self._no_flow():
                    return NAME_THE_FLOW
                why = self._does_not_apply(action, step)
                if why is None:
                    # A choice made anew stays in Plan.
                    if not self.journal.get("choosing"):
                        self.journal["column"] = action["column"]
                    return action, step
                self._mark(action, step, "passed over")
                self._note(action, step, "did not apply", why.text)
                self._result(action, step, "did not apply", why)
        return None

    def _does_not_apply(self, action, step):
        if step["part"] == "default":
            for other in action["steps"]:
                if other["part"] == "replace" and self.journal["marks"][other["id"]]["result"] == "passed":
                    return Why(f"{other['id']} takes its place", "replaced", other["id"])
        when = step["when"]
        why = self._not_for_the_task(when)
        if why:
            return why
        if when["paths"]:
            patterns = [pattern(glob) for glob in when["paths"]]
            if not any(one.fullmatch(name) for tree in self.trees for name in tree.changed(*self._branch(tree)) for one in patterns):
                named = ", ".join(when["paths"])
                return Why(f"no changed file matches {named}", "paths", named)
        if step.get("of") and self._passed_before(action, step):
            return Why("it passed before, and the documents are the same", "unchanged")
        return None

    # What passed for documents that have not changed since

    def _documents(self, step):
        """A digest of the files that the step is about and the branch changed; None when there is no such file."""
        patterns = [pattern(glob) for glob in step["of"]]
        held = sorted((name, blob) for name, blob in self.harness.added(*self._branch(self.harness))
                      if any(one.fullmatch(name) for one in patterns))
        if not held:
            return None
        return "sha256:" + hashlib.sha256(json.dumps(held).encode()).hexdigest()

    def _passed_before(self, action, step):
        """Whether a commit of the branch says that the step, or a later one of its action about the same documents, passed
        for them as they are now. A later step counts when it is one of this task's flow."""
        digest_now = self._documents(step)
        if not digest_now:
            return False
        later = action["steps"][action["steps"].index(step) + 1:]
        names = [step["name"], *(one["name"] for one in later
                                 if one.get("of") == step["of"] and self._not_for_the_task(one["when"]) is None)]
        said = {f"{PASSED} {name} {digest_now}" for name in names}
        return any(line.strip() in said for message in self.harness.messages(*self._branch(self.harness))
                   for line in message.splitlines())

    def _committed(self, step):
        """Refuse to pass a step about documents while a file is not committed: its digest is of a commit."""
        if step.get("of") and self._now()[1]:
            raise Misuse(f"commit or remove these files first; {step['id']} passes only for a commit: {_some(self._now()[1])}")

    def _not_for_the_task(self, when):
        """Why the flow or the labels of the task do not let a step with these conditions run; None when they do."""
        if when["flow"] is not None:
            named = when["flow"] if isinstance(when["flow"], list) else [when["flow"]]
            if self.journal["flow"] not in named:
                said = ", ".join(named)
                return Why(f"the flow is {self.journal['flow']}, not {said}", "flow", said)
        if when["labels"] and not self.labels & {label.casefold() for label in when["labels"]}:
            named = ", ".join(when["labels"])
            return Why(f"the issue has none of the labels {named}", "labels", named)
        return None

    def _no_flow(self):
        """Whether a preset with named flows waits to know which one this task has."""
        return bool(self.flows) and self.journal["flow"] == "default"

    def _without_pull_request(self):
        """Whether flow and labels leave the task no step that opens a pull request: each default step of `open-pr` fails
        one of the two, and no step that replaces them passed. A condition on paths does not count, and a task that came
        back has a pull request."""
        steps = self.actions.get("open-pr", {}).get("steps", [])
        return (bool(self.flows) and self.journal["returned"] is None
                and all(self._not_for_the_task(step["when"]) for step in steps if step["part"] == "default")
                and not any(self.journal["marks"].get(step["id"], {}).get("result") == "passed"
                            for step in steps if step["part"] == "replace"))

    # The calls

    def next(self):
        with self.opened() as journal:
            self._go_on()
            self._drop_other_commits()
            found = self._open_step()
            if found == NAME_THE_FLOW:
                journal["current"] = None
                return 0, self._ask_for_flow()
            if found is None:
                journal["current"] = None
                if journal["column"] == "implement":
                    self._remember()
                return 0, self._end_of_stage()
            action, step = found
            self._unchanged(step)
            if not journal["current"] or journal["current"]["id"] != step["id"]:
                journal["current"] = self._given(step["id"])
            first = f"step {step['id']} ({step['kind']}): {step['name']}"
            lines = ["cut off: run it again", first] if journal["current"]["cut"] else [first]
            if self.fresh:
                lines.append(f"The flow begins here. When your task is past the column To do already, call `{self.program} at <column>` first."
                             + (f" When it is past To do, then also call `{self.program} flow <name>` with the flow that choose-flow chose."
                                if self._unchosen() else ""))
            if (action["action"] in CHECKED or step.get("of")) and self._now()[1]:
                lines.append(f"Commit or remove these files first; it passes only for a commit: {_some(self._now()[1])}.")
            if action["action"] == "choose-flow":
                lines.append(f"It chooses the flow: call `{self.program} flow <name>` with the one that was chosen, before the next step.")
            return 0, "\n".join(lines + self._how(step))

    def _how(self, step):
        """What the worker does for the step, and what it calls afterwards."""
        name, me, minutes = step["id"], self.program, f"It has {step['minutes']} minutes."
        if step["kind"] == "command":
            timeout = (step["minutes"] * 60 + LEEWAY) * 1000
            return [f"Call this with your shell tool, with timeout {timeout}, and wait for it:", "", f"    {me} run {name}", "", f"Then call `{me} next`."]
        if step["kind"] == "review":
            return [f"1. Call `{me} begin {name}`.",
                    f"2. Start the agent `{step['agent']}` anew, not one that reviewed before. Tell it the task, its issue and plan, and what to review: "
                    + "; ".join("{}, commit {head} against {base}".format(tree.path, **dict(zip(("base", "head"), self._branch(tree))))
                                for tree in self.trees) + ".",
                    "   Change nothing while it works.",
                    f"3. Call `{me} verdict {name} clean` or `{me} verdict {name} changes`, as it answered. {minutes}"]
        if step["runs"] == "agent":
            how = f"Start the agent `{step['agent']}`, tell it the task and what it needs to know, and wait for it."
        elif step["kind"] == "skill":
            how = f"Use the skill `{step['skill']}`."
        else:
            how = f"Read {self.folder / step['read']} and do what it says."
        if step["skills"] and step["runs"] == "conversation" and step["kind"] == "prompt":
            named = ", ".join(f"`task-flow:{skill}`" for skill in step["skills"])
            how += f" The skills that it names are those of this task's flow: use {named}."
        return [f"{how} {minutes}", f"Then call `{me} done {name}`, or `{me} failed {name} <reason>`."]

    def _ask_for_flow(self):
        return (f"wait: name the flow\nCall `{self.program} flow <name>` with the flow that choose-flow chose, one of "
                f"{', '.join(self.flows)}, then `{self.program} next`.")

    def _end_of_stage(self):
        column = self.journal["column"]
        if column == "done":
            return "action done: hand-off\nThe flow is at its end. Report the hand-off with report_hand_off, as you were told."
        if column in ("todo", "plan") and not self._without_plan():
            return (f"wait: hand in the plan\nHand it in as your instructions say, unless you did. When you may go on, call `{self.program} at implement` "
                    f"and then `{self.program} next`.")
        if self._no_flow():
            return self._ask_for_flow()
        if self._without_pull_request():
            return ("wait: report that the work is done\nCall the tool `report_done` with `succeeded` and what was done, "
                    "without a pull request; then end the turn.")
        again = " again" if self.journal["returned"] else ""
        heads = "; ".join(f"{tree.path}, commit {self._now()[0][tree.label]}" for tree in self.trees)
        return (f"wait: report the pull request\nPush each branch first, unless `origin` has this commit, the one that passed: {heads}.\n"
                f"Then report it{again} as your instructions say, unless you did, with what `{self.program} report` prints. "
                f"When the task comes back, call `{self.program} returned red`, `returned changes` or `returned conflict`, `returned merged` "
                f"when a part of it merged and more follows, and after the last merge "
                f"`{self.program} at done`.")

    def run(self, name):
        with self.opened(lambda: self._in_hand(name, ["command"])) as journal:
            _, step = self.steps[name]
            self._unchanged(step)
            before = self._now()
            environment = self._variables(step)
            number = uuid.uuid4().hex
            journal["running"] = {"id": name, "launch": self.launch, "run": number}
            journal["current"]["cut"] = False
            if self.steps[name][0]["action"] in CHECKED:
                journal["current"].update(heads=before[0], clean=not before[1])
        code, output = process.run(step["run"], self.harness.path, environment, number, step["minutes"] * MINUTE, GRACE)
        with self.opened(settle=False) as journal:
            if not journal["running"] or journal["running"]["run"] != number:
                raise Misuse(f"another call ended this run of {name}")
            journal["running"] = None
            # The commit it was started with is the one it checked.
            self.found = before
            action = self.steps[name][0]
            shown = f"\n\nThe end of its output:\n\n{output}\n" if output else "\n\nIt printed nothing.\n"
            if code == 0:
                return 0, self._passed(name)[1] + shown
            if code == 1:
                return 1, self._failed(name, Why("it ended with 1", "exit", "1"), shown)
            said = _over(step) if code is None else Why(
                f"it could not run, it ended with {code}" if code > 0 else f"it could not run, signal {-code} ended it", "could_not_run", str(code))
            self._stop(action, step, said, shown)
        return None

    def _variables(self, step):
        repositories = [{"label": tree.label, "path": str(tree.path), **dict(zip(("base", "head"), self._branch(tree)))} for tree in self.trees]
        harness = next(one for one in repositories if one["label"] == self.harness.label)
        return {
            **{name: value for name, value in self.environment.items() if name not in NOT_FOR_COMMANDS},
            "MICOLD_FLOW_TASK": self.context["task"],
            "MICOLD_FLOW_ISSUE": f"{self.issue['repository']}#{self.issue['number']}" if self.issue else "",
            "MICOLD_FLOW_COLUMN": self.steps[step["id"]][0]["column"],
            "MICOLD_FLOW_BASE": harness["base"],
            "MICOLD_FLOW_HEAD": harness["head"],
            "MICOLD_FLOW_STEP": str(self.folder / step["folder"]) if step["folder"] else "",
            "MICOLD_FLOW_REPOS": json.dumps(repositories, ensure_ascii=False),
        }

    def _state(self):
        return hashlib.sha256("\n".join(tree.state() for tree in self.trees).encode()).hexdigest()

    def begin(self, name):
        with self.opened(lambda: self._in_hand(name, ["review"])) as journal:
            _, step = self.steps[name]
            self._unchanged(step)
            journal["current"] = {**self._given(name), "begun": self._state()}
            return 0, f"begun: {name}\nStart the agent `{step['agent']}` now. Then call `{self.program} verdict {name} clean` or `changes`."

    def _has_chosen(self, name):
        """Refuse to end the step of `choose-flow` before the flow has a name."""
        if self.steps[name][0]["action"] == "choose-flow" and self._no_flow():
            raise Misuse(f"choose the flow first: call `{self.program} flow <name>` with one of {', '.join(self.flows)}")

    def verdict(self, name, found):
        def check():
            self._in_hand(name, ["review"])
            if found == "clean":
                self._committed(self.steps[name][1])

        with self.opened(check) as journal:
            action, step = self.steps[name]
            if not journal["current"]["begun"]:
                raise Misuse(f"no review of {name} began in this session: call `{self.program} begin {name}`")
            self._in_time(action, step)
            if self._state() != journal["current"]["begun"]:
                why = Why("the commit or a file changed during the review, so its verdict does not count", "review_changed")
                return 0, self._again(action, step, why, seen=_seen(journal["current"]))
            if self.flows:
                rounds = journal.setdefault("rounds", {}).setdefault(name, {"clean": 0, "changes": 0})
                rounds[found] += 1
            return self._passed(name) if found == "clean" else (0, self._failed(name, Why("the reviewer asks for changes", "changes")))

    def done(self, name):
        def check():
            self._in_hand(name, ["prompt", "skill"])
            self._has_chosen(name)
            self._committed(self.steps[name][1])

        with self.opened(check):
            self._in_time(*self.steps[name])
            return self._passed(name)

    def failed(self, name, *reason):
        with self.opened(lambda: self._in_hand(name, ["prompt", "skill", "review"])):
            self._in_time(*self.steps[name])
            return 0, self._failed(name, Why(" ".join(reason).strip() or "the worker gave no reason"))

    def _unchosen(self):
        """Whether a flow should be chosen and the journal knows of no choice: before choose-flow, and when it was lost after it."""
        chooses = self.actions.get("choose-flow", {}).get("steps")
        return bool(chooses) and self.journal["flow"] == "default" and not any(entry["action"] == "choose-flow" for entry in self.journal["log"])

    def _then_next(self, past_todo=True):
        """What a worker whose task moved on calls now; past To do a lost choice of the flow is asked for first."""
        unchosen = self._no_flow() if self.flows else self._unchosen()
        chosen = (f"This journal knows of no flow: call `{self.program} flow <name>` with the one that choose-flow chose. Then call"
                  if past_todo and unchosen else "Call")
        return f"{chosen} `{self.program} next`."

    def flow(self, name, why=None):
        with self.opened(settle=False) as journal:
            current = journal["current"]
            action = self.steps[current["id"]][0]["action"] if current else journal["log"][-1]["action"] if journal["log"] else None
            unknown = self._no_flow() if self.flows else self._unchosen()
            if action != "choose-flow" and not unknown:
                raise Misuse("the flow is chosen in choose-flow, and that is not the action in hand")
            if self.flows:
                if name not in self.flows:
                    close = difflib.get_close_matches(name, self.flows, 1)
                    raise Misuse(f'there is no flow "{name}"' + (f', did you mean "{close[0]}"?' if close else ""))
                if why:
                    journal["flow_why"] = why
            journal["flow"] = name
            return 0, f"flow: {name}"

    def choose(self):
        """In Plan: forget the flow, so that `choose-flow` and then Plan's steps are given anew."""
        def check():
            if not self.flows:
                raise Misuse("this flow has no choice to change")
            if self.journal["running"]:
                raise Misuse("a step runs: wait for it, then call this again")
            if self.journal["column"] != "plan":
                raise Misuse("the flow is chosen anew in Plan: report the plan as invalid first")

        with self.opened(check) as journal:
            names = [name for name, action in self.actions.items() if name == "choose-flow" or action["column"] == "plan"]
            anew = {step["id"] for name in names for step in self.actions[name]["steps"]}
            for kept in (journal["marks"], journal["attempts"]):
                for step in anew & kept.keys():
                    del kept[step]
            journal.update(current=None, flow="default", choosing=True)
            journal.pop("flow_why", None)
            return 0, f"choose: the flow is chosen anew\nCall `{self.program} next`."

    def returned(self, reason):
        if reason == MERGED:
            return self._part_merged()
        if reason not in RETURNS or RETURNS[reason] not in self.actions:
            raise Misuse(f"a task comes back for one of {', '.join([*RETURNS, MERGED])}")
        with self.opened():
            self._visit("implement", RETURNS[reason])
            return 0, f"returned: {reason}\n{self._then_next()}"

    def _part_merged(self):
        """A part of the task merged and more follows: Implement starts anew, unless the flow plans."""
        with self.opened():
            journal = self.journal
            # The next part's commits start at that merge; the task's changes still start where it began.
            journal["merged"] = True
            planning = journal.get("planning") or journal["column"] in ("todo", "plan") and not self._without_plan()
            if not planning:
                self._visit("implement")
            return 0, f"returned: {MERGED}\n{self._then_next()}"

    def at(self, column):
        if column not in COLUMNS:
            raise Misuse(f"a column is one of {', '.join(COLUMNS)}")
        if not any(action["column"] == column for action in self.actions.values()):
            raise Misuse(f"the flow has no action in {column}")
        with self.opened(settle=False) as journal:
            if journal["column"] != column:
                self._settle()
                self._visit(column)
            elif column == "done":
                # The worker is asked for its hand-off once more: the step in hand has its time again, also one that was too late.
                if journal["stop"] and journal["stop"].get("late"):
                    journal["current"], journal["stop"] = self._given(journal["stop"]["id"]), None
                elif journal["current"]:
                    journal["current"]["since"] = clock()
            journal["planning"] = column == "plan"
            journal["planned"] = journal["planned"] or (self.fast_path and column == "plan")
            anew = (f"\nWhen the flow itself does not fit the task, call `{self.program} choose` first."
                    if column == "plan" and self.flows else "")
            return 0, f"at: {column}\n{self._then_next(column != 'todo')}{anew}"

    def answered(self):
        with self.opened(settle=False) as journal:
            if not journal["stop"]:
                current = journal["current"]
                # An answer that came late: the step that asked has its whole time again.
                if not (self.flows and current and self.steps[current["id"]][1]["kind"] in ("prompt", "skill")):
                    raise Misuse("the flow is not stopped")
                current["since"] = clock()
                return 0, f"answered\nCall `{self.program} next`."
            # Steps that went back together reach the limit together, and one answer is for all of them.
            journal["attempts"] = {step: count for step, count in journal["attempts"].items() if count < MOST_ATTEMPTS and step != journal["stop"]["id"]}
            journal["stop"] = None
            return 0, f"answered\nCall `{self.program} next`."

    def report(self):
        self._load()
        lines, visit = [], 0
        if self.journal["flow"] != "default":
            lines.append(f"Flow: {self.journal['flow']}")
        for entry in self.journal["log"]:
            if entry["visit"] != visit:
                if visit:
                    lines += ["", f"Then, in visit {entry['visit']}:"]
                visit = entry["visit"]
            what = f"{entry['id']} {entry['name']}" if entry["id"] else entry["action"]
            said = entry["result"] + (f" for {entry['commit'][:12]}" if entry["commit"] else "") + (f", {entry['reason']}" if entry["reason"] else "")
            lines.append(f"- {what}: {said}")
        return 0, "\n".join(lines) or "Nothing ran yet."


def _milliseconds():
    return int(clock() * 1000)


def _seen(kept):
    """The commits that a mark or the step in hand has; one from before they were kept has none."""
    return kept.get("heads"), kept.get("clean", False)


def _over(step):
    return Why(f"it took longer than its limit of {step['minutes']} minutes", "time_limit", str(step["minutes"]))


def _some(names):
    return ", ".join(printable(name) for name in names[:5]) + (f" and {len(names) - 5} more" if len(names) > 5 else "")
