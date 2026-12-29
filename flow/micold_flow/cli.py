"""The commands of contracts/commands.md, which run nothing of the project, and the calls of a worker (contracts/runner.md).
None opens a connection."""

import argparse
import os
import shlex
import sys
from pathlib import Path

from . import text
from .combine import DEFAULT, FLOW_FILE, FORMAT, STEP_NAME, STEPS, combine, compact, layers, nearest
from .files import default_step, default_steps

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
    "flow": (["name"], "in a worker: the flow that choose-flow chose"),
    "returned": (["reason"], "in a worker: the task came back, for red, changes, conflict or a merged part"),
    "at": (["column"], "in a worker: the task stands in todo, plan, implement or done"),
    "answered": ([], "in a worker: the coordinator answered a stop"),
    "report": ([], "in a worker: what ran, and what did not and why"),
}
CHOICES = {"verdict": ["clean", "changes"]}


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
    command("show", _show, "print the combined flow").add_argument("--json", action="store_true", help="for a program")
    copy = command("copy", _copy, "write a default step into the project, to change it there")
    copy.add_argument("step", metavar="default-step", help=", ".join(default_steps()))
    copy.add_argument("--as", dest="name", help="the name of the copy (that of the default step)")
    whole = command("combine", _combine, "print the combined flow with all its files, for the orchestrator")
    whole.add_argument("--json", action="store_true", required=True)
    whole.add_argument("--variables", type=Path, help="a file with the names a worker of the project has, one a line")
    whole.add_argument("--commit", help="the commit the files are from")
    whole.add_argument("--project", help="the project's name")
    for name, (wanted, said) in CALLS.items():
        made = commands.add_parser(name, help=said, description=said)
        for argument in wanted:
            made.add_argument(argument, nargs="+" if (name, argument) == ("failed", "reason") else None, choices=CHOICES.get(argument))
        made.set_defaults(command=_call, call=name, wanted=wanted)
    return parser.parse_args(arguments)


def _call(options):
    # Only a worker needs what this loads, and a worker runs on Linux.
    from . import runner
    given = [getattr(options, name) for name in options.wanted]
    arguments = [one for value in given for one in (value if isinstance(value, list) else [value])]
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
    result = combine(_root(options))
    if result.mistakes:
        return MISTAKES, result.text() if options.json else _lines(text.report(result))
    if options.json:
        form = result.bundle["worker_prompt"]["form"]
        return 0, compact({"format": FORMAT, "worker_prompt": form, "actions": result.bundle["actions"], "warnings": result.warnings})
    return 0, _lines(text.shown(result) + text.report(result))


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
    return 0, _in_use(source, name, has_flow=(root / FLOW_FILE).exists())


def _in_use(source, name, has_flow):
    """What to put into flow.toml for the copy to run in place of the default step."""
    action = next(action for action, parts in layers()["preset"].items() if parts["default"]["step"] == source)
    head = "" if has_flow else 'framework = 1\npreset = "light"\n\n'
    return (f"{STEPS}/{name} is written. To use it, put this into {FLOW_FILE}:\n\n"
            f'{head}[actions.{action}]\nreplace = {{ step = "{name}" }}')
