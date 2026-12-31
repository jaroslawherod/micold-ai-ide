"""The commands of contracts/commands.md, which run nothing of the project, and the calls of a worker (contracts/runner.md).
None opens a connection."""

import argparse
import json
import os
import re
import shlex
import sys
import tomllib
from pathlib import Path

from . import text
from .combine import DEFAULT, FLOW_FILE, PRESETS, STEP_NAME, STEPS, combine, compact, layers, listed, nearest
from .files import Checkout, default_step, default_steps

MISTAKES, NOT_RUN = 1, 2


class NotRun(Exception):
    """The command could not do its work: exit 2."""


# The calls of a worker, their arguments, and what each is for.
CALLS = {
    "next": ([], "in a worker: the step to do now"),
    "run": (["step"], "in a worker: run a command step"),
    "begin": (["step"], "in a worker: a review begins"),
    "verdict": (["step", "verdict"], "in a worker: the reviewer's verdict, clean or changes"),
    "done": (["step"], "in a worker: a step is done"),
    "failed": (["step", "reason"], "in a worker: a step is not done, and why"),
    "flow": (["name", "why"], "in a worker: the flow that choose-flow chose, and what it was chosen by"),
    "choose": ([], "in a worker: choose the flow anew, in Plan"),
    "returned": (["reason"], "in a worker: the task came back, for red, changes, conflict or a merged part"),
    "at": (["column"], "in a worker: the task stands in todo, plan, implement or done"),
    "answered": ([], "in a worker: the coordinator answered a stop"),
    "report": ([], "in a worker: what ran, and what did not and why"),
}
CHOICES = {"verdict": ["clean", "changes"], "why": ["brief", "label", "text", "answer"]}


def main(arguments):
    try:
        options = _options(arguments)
        code, out = options.command(options)
        if out:
            # UTF-8 whatever the locale is: the orchestrator runs this without one.
            sys.stdout.buffer.write((out + "\n").encode("utf-8"))
            sys.stdout.buffer.flush()
    except (NotRun, OSError, RecursionError, UnicodeError) as error:
        print(f"micold-flow: {error}", file=sys.stderr)
        return NOT_RUN
    return code


def _options(arguments):
    parser = argparse.ArgumentParser(prog="micold-flow", description="Check, show and change the flow of a project.")
    commands = parser.add_subparsers(required=True, metavar="command")

    def command(name, run, said):
        made = commands.add_parser(name, help=said, description=said)
        made.add_argument("--root", default=".", help="a checkout of the harness repository (the current directory)")
        made.set_defaults(command=run)
        return made

    command("check", _check, "print every mistake in the project's files")
    show = command("show", _show, "print the combined flow")
    show.add_argument("--json", action="store_true", help="for a program")
    show.add_argument("--flow", help="one flow of a preset with named flows")
    copy = command("copy", _copy, "write a default step into the project, to change it there")
    copy.add_argument("step", metavar="default-step", help=", ".join(default_steps()))
    copy.add_argument("--as", dest="name", help="the name of the copy (that of the default step)")
    whole = command("combine", _combine, "print the combined flow with all its files, for the orchestrator")
    whole.add_argument("--json", action="store_true", required=True)
    whole.add_argument("--variables", type=Path, help="a file with the names a worker of the project has, one a line")
    whole.add_argument("--commit", help="the commit the files are from")
    whole.add_argument("--project", help="the project's name")
    stages = command("milestones", _milestones, "print the milestones of an issue's task list and how far each is")
    stages.add_argument("issue", type=int, help="the number of the issue")
    stages.add_argument("--ref", help="where to read the list (the fetched default branch)")
    stages.add_argument("--json", action="store_true", help="for a program")
    again = command("rerun", _rerun, "run a failed check of a pull request again, as often as its class allows")
    again.add_argument("pr", type=int, help="the number of the pull request")
    again.add_argument("--check", required=True, help="the name of the failed check")
    again.add_argument("--class", dest="kind", required=True, choices=["ci", "flaky"], help="what failed: CI or a flaky test")
    again.add_argument("--evidence", required=True, help="the line that shows it")
    again.add_argument("--issue", type=int, help="the open issue that names the flaky test")
    again.add_argument("--go-on", action="store_true", help="the owner let the task go on")
    again.add_argument("--repo", help="<owner>/<name> on GitHub (that of origin)")
    _epic_commands(commands)
    for name, (wanted, said) in CALLS.items():
        made = commands.add_parser(name, help=said, description=said)
        for argument in wanted:
            given = {("failed", "reason"): "+", ("flow", "why"): "?"}.get((name, argument))
            made.add_argument(argument, nargs=given, choices=CHOICES.get(argument))
        made.set_defaults(command=_call, call=name, wanted=wanted)
    return parser.parse_args(arguments)


def _epic_commands(commands):
    epic = commands.add_parser("epic", help="the plan of an epic, its issues and its end",
                               description="the plan of an epic, its issues and its end")
    calls = epic.add_subparsers(required=True, metavar="call")

    def call(name, said, number="epic"):
        made = calls.add_parser(name, help=said, description=said)
        made.add_argument("number", metavar=number, type=int, help=f"the number of the {number}")
        made.add_argument("--root", default=".", help="a checkout of the harness repository (the current directory)")
        made.add_argument("--repo", help="<owner>/<name> on GitHub (that of origin)")
        made.set_defaults(command=_epic, what=name)
        return made

    call("check", "name every fault of the plan")
    call("read", "print the plan and the digest that a review of it is for")
    call("seal", "mark the plan as reviewed").add_argument("--reviewed", help="the digest that the reviewer named")
    call("issues", "create one issue for each milestone")
    call("progress", "count the epic's closed issues", "issue").add_argument(
        "--pr", type=int, action="append", default=[], help="a merged pull request of the issue")
    for name, said in [("close", "comment the result and close the epic"), ("left", "file what is left as a further issue")]:
        made = call(name, said)
        made.add_argument("--issue", type=int, required=True, help="the issue whose hand-off ends the epic")
        made.add_argument("--result", required=True, help="a file with the result, a line for each acceptance line")
        if name == "left":
            made.add_argument("--title", required=True, help="the title of the issue for what is left")
            made.add_argument("--body", required=True, help="a file with its text")


def _epic(options):
    from . import epic
    from . import github
    from .worktrees import GitFailed
    root, what, number = _root(options), options.what, options.number
    base = f"repos/{_repository(options)}"
    calls = {"check": lambda: epic.check(root, base, number),
             "read": lambda: epic.read(root, base, number),
             "seal": lambda: epic.seal(root, base, number, options.reviewed),
             "issues": lambda: epic.issues(root, base, number),
             "progress": lambda: epic.progress(root, base, number, options.pr),
             "close": lambda: epic.close(root, base, number, options.issue, options.result),
             "left": lambda: epic.left(root, base, number, options.issue, options.result, options.title, options.body)}
    try:
        return 0, calls[what]()
    except epic.Not as error:
        return MISTAKES, str(error)
    except epic.Misuse as error:
        raise NotRun(error) from error
    except github.Refused as error:
        return MISTAKES, f"GitHub refused: {error}"
    except (github.Silent, GitFailed) as error:
        raise NotRun(error) from error


def _repository(options):
    from . import github
    repo = options.repo or github.origin(options.root)
    if not repo or not re.fullmatch(r"[\w.-]+/[\w.-]+", repo):
        raise NotRun("no repository on GitHub: give --repo <owner>/<name>")
    return repo


def _milestones(options):
    from . import milestones
    from .worktrees import GitFailed
    try:
        return 0, milestones.answer(_root(options), options.issue, options.ref, options.json)
    except milestones.Not as error:
        return MISTAKES, str(error)
    except GitFailed as error:
        raise NotRun(error) from error


def _rerun(options):
    from . import github
    from . import rerun
    root = _root(options)
    try:
        return 0, rerun.rerun(root, _repository(options), options.pr, options.check, options.kind, options.evidence,
                              options.issue, options.go_on)
    except rerun.Not as error:
        return MISTAKES, str(error)
    except github.Refused as error:
        return MISTAKES, f"GitHub refused: {error}"
    except github.Silent as error:
        raise NotRun(error) from error


def _call(options):
    # Only a worker needs what this loads, and a worker runs on Linux.
    from . import runner
    given = [getattr(options, name) for name in options.wanted]
    arguments = [one for value in given if value is not None for one in (value if isinstance(value, list) else [value])]
    try:
        return runner.call(options.call, arguments, dict(os.environ), _program())
    except runner.Misuse as error:
        raise NotRun(error) from error


def _program():
    """How this program was called, for the calls it names."""
    path = os.path.abspath(sys.argv[0])
    if os.path.basename(path) == "__main__.py":
        return "python3 -P -m micold_flow"
    return ("python3 " if path.endswith(".pyz") else "") + shlex.quote(path)


def _root(options):
    if not Path(options.root).is_dir():
        raise NotRun(f"no folder {options.root}")
    return options.root


def _lines(lines):
    return "\n".join(lines)


def _check(options):
    result = combine(_root(options))
    if not result.mistakes:
        print("micold-flow: no mistake found", file=sys.stderr)
    return MISTAKES if result.mistakes else 0, _lines(text.report(result) + text.unverified(result))


def _show(options):
    if options.flow and options.json:
        raise NotRun("--flow is for the text; --json holds every flow")
    result = combine(_root(options))
    if result.mistakes:
        return MISTAKES, result.text() if options.json else _lines(text.report(result))
    if options.json:
        form, bundle = result.bundle["worker_prompt"]["form"], result.bundle
        named = {"flows": bundle["flows"]} if "flows" in bundle else {}
        return 0, compact({"format": bundle["format"], "worker_prompt": form, **named, "actions": bundle["actions"],
                           "warnings": result.warnings})
    flows = result.bundle.get("flows", [])
    if options.flow and options.flow not in flows:
        raise NotRun(f'there is no flow "{options.flow}"{nearest(options.flow, flows)}' if flows else "this preset has no named flows")
    return 0, _lines(text.shown(result, options.flow) + text.report(result))


def _combine(options):
    variables = None
    if options.variables:
        variables = set(options.variables.read_text(encoding="utf-8").split())
    result = combine(_root(options), variables, options.commit, options.project)
    return MISTAKES if result.mistakes else 0, result.text()


def _copy(options):
    source = options.step.removeprefix(DEFAULT)
    files = default_step(source)
    if files is None:
        raise NotRun(f'there is no default step "{source}"{nearest(source, default_steps())}')
    name = source if options.name is None else options.name
    if not STEP_NAME.fullmatch(name):
        raise NotRun(f'"{name}" is no name for a step: lower-case letters, digits and "-", at most 64')
    root = Path(_root(options))
    preset = _preset_of(root, source)
    folder = root
    for part in f"{STEPS}/{name}".split("/"):
        folder /= part
        if folder.is_symlink():
            return MISTAKES, f"{folder.relative_to(root)} is a link: nothing was written"
    if os.path.lexists(folder):
        return MISTAKES, f"{STEPS}/{name} is there already: nothing was written"
    folder.mkdir(parents=True)
    for file, (content, _) in files.items():
        (folder / file).write_bytes(content)
    return 0, _in_use(source, name, preset, has_flow=(root / FLOW_FILE).exists())


def _uses(preset, source):
    """The actions of a preset whose default entries run the step, with those entries."""
    return {action: [entry for entry in listed(parts.get("default", [])) if entry["step"] == source]
            for action, parts in layers(preset)["preset"].items()}


def _preset_of(root, source):
    """The preset of the project that has the step; without a flow file, the first preset that has it."""
    content = Checkout(root).read(FLOW_FILE)
    if content is None:
        preset = next((preset for preset in PRESETS if any(_uses(preset, source).values())), PRESETS[0])
    else:
        try:
            preset = tomllib.loads(content.decode("utf-8")).get("preset", PRESETS[0])
        except (UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
            raise NotRun(f"{FLOW_FILE} cannot be read: {error}") from error
        preset = preset if preset in PRESETS else PRESETS[0]
    if not any(_uses(preset, source).values()):
        raise NotRun(f'the preset "{preset}" has no step "{source}"')
    return preset


def _in_use(source, name, preset, has_flow):
    """What to put into flow.toml for the copy to run in place of the default step, in the flows that have it."""
    action, entries = next((action, entries) for action, entries in _uses(preset, source).items() if entries)
    plain = [entry for entry in entries if not entry.get("paths") and not entry.get("labels")]
    shown = plain or entries[:1]
    flows = list(dict.fromkeys(flow for entry in shown if "flow" in entry for flow in listed(entry["flow"])))
    replace = "replace = " + _entry(name, flows, shown[0])
    before, after = _beside(source, listed(layers(preset)["preset"][action]["default"]), flows)
    if before or after:
        # `replace` takes the place of every default step of the action, not of one.
        lines = [f"# replace takes the place of every default step of {action} in its flows: the others are listed again."]
        lines += [f"before = [{', '.join(before)}]"] if before else []
        lines.append(replace)
        lines += [f"after = [{', '.join(after)}]"] if after else []
        replace = "\n".join(lines)
    head = "" if has_flow else f'framework = 1\npreset = "{preset}"\n\n'
    others = "".join(f"\n# The preset also has it, unchanged, for {_said(entry)}." for entry in entries if entry not in shown)
    return (f"{STEPS}/{name} is written. To use it, put this into {FLOW_FILE}:\n\n"
            f"{head}[actions.{action}]\n{replace}{others}")


def _beside(source, defaults, flows):
    """The other default steps of an action in these flows, as entries: those before the step, and those after it."""
    before, after = [], []
    into = before
    for entry in defaults:
        if entry["step"] == source:
            into = after
            continue
        theirs = listed(entry["flow"]) if "flow" in entry else None
        both = flows if theirs is None else [flow for flow in theirs if not flows or flow in flows]
        if both or theirs is None:
            into.append(_entry(DEFAULT + entry["step"], both, entry))
    return before, after


def _entry(step, flows, conditions):
    """An entry of flow.toml: the step for these flows, with the paths and labels of a preset's entry."""
    said = [f'step = "{step}"']
    if flows:
        said.append("flow = " + (f'"{flows[0]}"' if len(flows) == 1 else json.dumps(flows)))
    said += [f"{key} = {json.dumps(conditions[key])}" for key in ("paths", "labels") if conditions.get(key)]
    return f"{{ {', '.join(said)} }}"


def _said(entry):
    """The conditions of a default entry, in words."""
    words = [f"flow {', '.join(listed(entry['flow']))}"] if "flow" in entry else []
    words += [f"{key[:-1]} {', '.join(entry[key])}" for key in ("paths", "labels") if entry.get(key)]
    return " with the ".join(words)
