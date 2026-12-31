"""The rules for a project's files (contracts/flow-files.md), and the one flow made of three layers (contracts/bundle.md).

`combine` reads a checkout and returns every mistake, or the bundle that a task is started with. It runs nothing."""

import difflib
import json
import re
import tomllib
from dataclasses import dataclass, field

from . import text
from .files import FRAMEWORK, RELEASE, Checkout, Refused, default_step, default_steps, digest, frozen, leaves_folder, printable
from .lines import Lines, number_too_long, syntax_error

# The format of the mistakes that are answered, and of the bundle of a flow that uses nothing new.
FORMAT = 1
# A bundle whose preset has named flows, or whose steps use a new form (contracts/preset.md of #3062). A program from
# before refuses it, so that no half of a flow runs.
BUNDLE_FORMAT = 2
MAJOR = 1

FLOW_FILE = ".micold/flow/flow.toml"
STEPS = ".micold/flow/steps"
WORKER = ".micold/prompts/worker.md"
SERVERS = ".mcp.json"
SKILLS = ".claude/skills"
REPLACES = "<!-- micold: replace -->"
DEFAULT = "micold-flow:"

COLUMNS = {
    "ready": "todo", "choose-flow": "todo", "prepare": "todo",
    "write-plan": "plan", "review-plan": "plan",
    "build": "implement", "check": "implement", "review": "implement", "open-pr": "implement",
    "on-red": "implement", "on-changes": "implement", "on-conflict": "implement",
    "hand-off": "done",
}
NOT_SKIPPED = {"write-plan", "build", "open-pr", "on-red", "on-changes", "on-conflict", "hand-off"}
PRESETS = ["light", "spec-kit"]
# The one flow of a preset that has no named ones.
FLOWS = ["default"]
# Actions whose steps may be about documents (`of`).
ABOUT_DOCUMENTS = ("write-plan", "review-plan", "build")

CONTENT = {"command": "run", "prompt": "instructions", "skill": "skill", "review": "rubric"}
HARNESS = ["model", "effort", "tools", "skills", "mcp", "minutes"]
EFFORTS = ["low", "medium", "high", "xhigh", "max"]
READING = ["Read", "Grep", "Glob", "Bash"]
EDITING = {"Edit", "Write", "MultiEdit", "NotebookEdit", "Agent", "Task", "Workflow"}
MINUTES = {"command": 20, "prompt": 30, "skill": 30, "review": 30}
MOST_MINUTES = 120
MOST_MINUTES_HAND_OFF = 30

CONDITIONS = ("paths", "labels", "flow")
OPEN_PR_OF_ALL = "open-pr cannot be skipped or replaced for every flow: name the flows in replace.flow"

MOST_FILES = 200
MOST_BYTES = 1024 * 1024
MOST_PROMPT = 96 * 1024
MOST_AGENTS = 120 * 1024
TASK_ID = 36
# Bytes that the longest of the runtime's rules on failed checks and conflicts can have (role_prompt.rs).
FIX_RULE = 400

STEP_NAME = re.compile(r"[a-z0-9-]{1,64}")
VARIABLE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
SKILL_NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9._-]{0,63}")
SERVER_NAME = re.compile(r"[A-Za-z0-9_-]+")
TOOL_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_-]*")
HOLDS_NUL = "holds a NUL character"
USED_VARIABLE = re.compile(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}")


@dataclass(frozen=True)
class Mistake:
    file: str
    line: int | None
    where: str
    reason: str


@dataclass
class Result:
    mistakes: list
    warnings: list
    variables: list
    bundle: dict | None = None

    def text(self):
        """The JSON for the orchestrator."""
        return compact(self.bundle or {"format": FORMAT, "mistakes": [vars(m) for m in self.mistakes]})


@dataclass
class Entry:
    """A line of a flow: a command, or the name of a step."""

    layer: str
    part: str
    line: int
    run: str | None = None
    step: str | None = None
    when: dict = field(default_factory=lambda: {"paths": [], "labels": [], "flow": None})

    def conditional(self):
        return any(self.when.values())


@dataclass
class Step:
    """A step folder that was read. `folder` is its place in the bundle."""

    name: str
    folder: str
    agent_name: str
    toml: str
    files: dict
    kind: str = "command"
    content: str = ""
    env: list = field(default_factory=list)
    harness: dict = field(default_factory=dict)
    skills: list = field(default_factory=list)
    minutes_line: int = 1
    needs: list = field(default_factory=list)
    of: list = field(default_factory=list)
    of_line: int = 1

    def fresh_agent(self):
        return self.kind == "review" or (self.kind != "command" and bool(self.harness.keys() - {"minutes"}))


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def layers(preset="light"):
    """What stands below the project: for each action its `before`, `after` and `default`, and of the preset the names
    of its flows and what its coordinator does after a hand-off that was given up. The framework adds nothing of its own
    in this version."""
    document = tomllib.loads((FRAMEWORK / "presets" / f"{preset}.toml").read_text(encoding="utf-8"))
    return {"framework": {}, "preset": document["actions"], "flows": document.get("flows", []),
            "given_up": document.get("given_up", {})}


def listed(value):
    """An entry or a text where also a list may stand."""
    return value if isinstance(value, list) else [value]


def combine(root, variables=None, commit=None, project=None):
    """`variables`: the names a worker of the project has; None when nobody can say. `project`: its name, which counts in
    the length of the worker's instructions."""
    return _Project(Checkout(root), variables).result(commit, project)


def _no_constant(name):
    raise ValueError(f"{name} is no JSON")


def nearest(name, known):
    close = difflib.get_close_matches(name, known, 1)
    return f', did you mean "{printable(close[0])}"?' if close else ""


def unusable(value, path=()):
    """The path of each key whose name or value cannot be used, and why: a NUL, which no argument of a program can hold, and
    a number that Python reads (as `0xff…`) but does not write."""
    if isinstance(value, dict):
        for key, inner in value.items():
            yield from [((*path, key), HOLDS_NUL)] if "\0" in key else unusable(inner, (*path, key))
    elif isinstance(value, list):
        for inner in value:
            yield from unusable(inner, path)
    elif isinstance(value, str) and "\0" in value:
        yield path, HOLDS_NUL
    elif isinstance(value, int):
        try:
            str(value)
        except ValueError:
            yield path, f"not valid TOML: {number_too_long()}"


def tool_name(entry):
    """The name in `Bash` or `Bash(git diff:*)`; None when the entry is anything but one name, with or without one pair of
    brackets around the rest. Brackets in it are in pairs, or behind a backslash."""
    name, opened, rest = entry.partition("(")
    if not TOOL_NAME.fullmatch(name):
        return None
    if not opened:
        return name
    depth = 1
    for bracket in re.finditer(r"\\.|[()]", rest, re.DOTALL):
        depth += {"(": 1, ")": -1}.get(bracket[0], 0)
        if depth == 0:
            return name if 0 < bracket.start() == len(rest) - 1 else None
    return None


def server_of(tool, servers):
    """The one of `servers` that a tool belongs to."""
    return max((name for name in servers if tool == f"mcp__{name}" or tool.startswith(f"mcp__{name}__")), key=len, default=None)


def filled_size(worker, project):
    """The bytes of the project's text once the daemon has filled its placeholders."""
    def value(match):
        return {"task": "x" * TASK_ID, "fix_rule": "x" * FIX_RULE}.get(match[1], project or match[0])
    return len(re.sub(r"\{\{\s*(\w+)\s*\}\}", value, worker).encode("utf-8"))


class _Project:
    def __init__(self, checkout, variables):
        self.checkout = checkout
        self.known_variables = variables
        self.mistakes = []
        self.variables = {}
        self.steps = {}
        self.absent = set()
        self.skills = {}
        self.servers = None
        self.minutes = {}
        self.entries = {action: [] for action in COLUMNS}
        self.skipped = {}
        self.preset, self.below = "light", layers()
        self.preset_line = 1

    def result(self, commit, project):
        form, worker = self.worker_prompt()
        replaced = form == "replacement"
        flow = self.read(FLOW_FILE, "flow.toml")
        readable = True
        if flow is not None:
            if replaced:
                self.add(WORKER, 1, "worker.md", "replaces the worker's instructions, which a flow file does not allow")
            readable = self.flow_file(flow)
        self.lower_layers()
        actions = ["hand-off"] if replaced else list(COLUMNS)
        if readable:
            for action in actions:
                for entry in self.entries[action]:
                    self.use(entry, action)
        for name, limit in self.minutes.items():
            self.check_minutes(self.steps[name], limit)
        self.check_variables()
        warnings = self.warnings() if readable else []
        result = Result(self.in_order(), warnings, sorted(self.variables))
        if not result.mistakes:
            prompt = {"form": form, "text": worker}
            bundle = self.bundle([self.action(name) for name in actions], prompt, commit, warnings)
            self.check_limits(bundle, project)
            result.mistakes = self.in_order()
            result.bundle = None if result.mistakes else bundle
        return result

    # Reading

    def add(self, file, line, where, reason):
        self.mistakes.append(Mistake(file, line, where, reason))

    def in_order(self):
        # Two readers of one file may find the same.
        once = {(m.file, m.line, m.reason): m for m in reversed(self.mistakes)}
        return sorted(reversed(once.values()), key=lambda m: (m.file, m.line or 0))

    def read(self, path, where):
        """The text of a file, None when it is not there or cannot be used."""
        try:
            content = self.checkout.read(path)
            return None if content is None else content.decode("utf-8")
        except Refused as refused:
            self.add(refused.path, None, where, refused.reason)
        except UnicodeDecodeError:
            self.add(path, None, where, "is not UTF-8 text")
        return None

    def toml(self, path, content, where):
        """The document and its lines, None after a mistake."""
        error = syntax_error(content)
        if error:
            self.add(path, error[0], where, f"not valid TOML: {error[1]}")
            return None, None
        document, lines = tomllib.loads(content), Lines(content)
        found = list(unusable(document))
        for key, reason in found:
            self.add(path, lines.of(*key), where, reason)
        return (None, None) if found else (document, lines)

    def worker_prompt(self):
        content = self.read(WORKER, "worker.md") or ""
        if "\0" in content:
            self.add(WORKER, content.count("\n", 0, content.index("\0")) + 1, "worker.md", HOLDS_NUL)
        self.placeholders(content)
        content = content.strip()
        if content.startswith(REPLACES):
            replacing = content[len(REPLACES):].strip()
            return ("replacement", replacing) if replacing else ("none", "")
        return ("addition", content) if content else ("none", "")

    def placeholders(self, content):
        at = content.find("{{")
        while at >= 0:
            line = content.count("\n", 0, at) + 1
            end = content.find("}}", at + 2)
            if end < 0:
                self.add(WORKER, line, "worker.md", "a placeholder is not closed")
                return
            name = content[at + 2:end].strip()
            if name not in ("project", "task", "fix_rule"):
                self.add(WORKER, line, "worker.md", f"unknown placeholder {{{{{name}}}}}")
            at = content.find("{{", end + 2)

    # The flow file

    def flow_file(self, content):
        """Put the project's entries in; False when the rest of the files cannot be judged."""
        flow, lines = self.toml(FLOW_FILE, content, "flow.toml")
        if flow is None:
            return False
        framework = flow.get("framework")
        if framework is None:
            self.add(FLOW_FILE, 1, "flow.toml", "states no framework version")
        elif type(framework) is not int:
            self.add(FLOW_FILE, lines.of("framework"), "flow.toml", "framework must be a whole number")
            return False
        elif framework != MAJOR:
            self.add(FLOW_FILE, lines.of("framework"), "flow.toml",
                     f"needs version {framework} of the flow framework, this is version {MAJOR} (Micold {RELEASE})")
            return False
        if "preset" not in flow:
            self.add(FLOW_FILE, 1, "flow.toml", "states no preset")
        elif flow["preset"] not in PRESETS:
            self.unknown(FLOW_FILE, lines.of("preset"), "flow.toml", "preset", flow["preset"], PRESETS)
        else:
            self.preset = flow["preset"]
            self.below = layers(self.preset)
            self.preset_line = lines.of("preset")
        self.known_keys(FLOW_FILE, lines, (), flow, ["framework", "preset", "actions"], "flow.toml")
        actions = flow.get("actions", {})
        if not isinstance(actions, dict):
            self.add(FLOW_FILE, lines.of("actions"), "flow.toml", "actions must be a table")
            return True
        chooses = isinstance(actions.get("choose-flow"), dict) and "replace" in actions["choose-flow"]
        for name, action in actions.items():
            if name not in COLUMNS:
                self.unknown(FLOW_FILE, lines.of("actions", name), name, "action", name, COLUMNS)
            elif not isinstance(action, dict):
                self.add(FLOW_FILE, lines.of("actions", name), name, f"{name} must be a table")
            else:
                # A preset with named flows has its own names; else the one flow, or any name a project's choice gives.
                self.flow_action(name, action, lines, self.below["flows"] or (None if chooses else FLOWS))
        return True

    def flow_action(self, name, action, lines, flows):
        path = ("actions", name)
        self.known_keys(FLOW_FILE, lines, path, action, ["before", "after", "replace", "skip"], name)
        if "skip" in action:
            line, reason = lines.of(*path, "skip"), action["skip"]
            if name == "open-pr" and self.below["flows"]:
                self.add(FLOW_FILE, line, name, OPEN_PR_OF_ALL)
            elif name in NOT_SKIPPED:
                self.add(FLOW_FILE, line, name, f"{name} cannot be skipped")
            elif name == "choose-flow" and self.below["flows"]:
                self.add(FLOW_FILE, line, name, "choose-flow cannot be skipped: the preset has named flows")
            elif "replace" in action:
                self.add(FLOW_FILE, line, name, "replace and skip contradict each other")
            elif not isinstance(reason, str) or not reason.strip():
                self.add(FLOW_FILE, line, name, "skip needs a reason")
            else:
                self.skipped[name] = reason.strip()
        for part in ["before", "replace", "after"]:
            if part not in action:
                continue
            line, value = lines.of(*path, part), action[part]
            if part == "replace":
                value = [value]
            if not isinstance(value, list) or not all(isinstance(entry, dict) for entry in value):
                what = "one entry" if part == "replace" else "a list of entries"
                self.add(FLOW_FILE, line, name, f"{part} must be {what}")
                continue
            if part == "replace" and name == "open-pr" and self.below["flows"] and not any(value[0].get(key) for key in CONDITIONS):
                self.add(FLOW_FILE, line, name, OPEN_PR_OF_ALL)
            for entry in value:
                self.flow_entry(name, part, entry, line, flows)

    def flow_entry(self, action, part, entry, line, flows):
        before = len(self.mistakes)
        for key in entry:
            if key not in ("step", "run", "paths", "labels", "flow"):
                self.unknown(FLOW_FILE, line, action, "key", key, ["step", "run", "paths", "labels", "flow"])
        if ("step" in entry) == ("run" in entry):
            self.add(FLOW_FILE, line, action, "an entry names exactly one of step and run")
        elif "run" in entry:
            self.one_line(FLOW_FILE, line, action, "run", entry["run"])
        elif not isinstance(entry["step"], str):
            self.add(FLOW_FILE, line, action, "step must be a text")
        for key in ("paths", "labels"):
            self.texts(FLOW_FILE, line, action, key, entry.get(key, []))
        flow = entry.get("flow")
        if flow is not None:
            names = listed(flow)
            unknown = [name for name in names if flows is not None and name not in flows]
            for name in unknown:
                self.unknown(FLOW_FILE, line, action, "flow", name, flows)
            if not unknown and not (names and all(isinstance(name, str) and name for name in names)):
                self.add(FLOW_FILE, line, action, "flow must be a text or a list of texts")
        if len(self.mistakes) == before:
            when = {"paths": entry.get("paths", []), "labels": entry.get("labels", []), "flow": flow}
            self.entries[action].append(Entry("project", part, line, entry.get("run"), entry.get("step"), when))

    def lower_layers(self):
        """Put the framework's and the preset's entries around the project's, in the order they run."""
        for action, own in self.entries.items():
            found = {part: [entry for entry in own if entry.part == part] for part in ("before", "replace", "after")}
            defaults = {"before": [], "default": [], "after": []}
            for layer in ("framework", "preset"):
                parts = self.below[layer].get(action, {})
                for part, into in defaults.items():
                    for entry in listed(parts.get(part, [])):
                        when = {"paths": entry.get("paths", []), "labels": entry.get("labels", []), "flow": entry.get("flow")}
                        into.append(Entry(layer, part, 1, entry.get("run"), entry.get("step"), when))
            replaced = any(not entry.conditional() for entry in found["replace"])
            keeps = [] if replaced or action in self.skipped else defaults["default"]
            self.entries[action] = [*defaults["before"], *found["before"], *found["replace"], *keeps, *defaults["after"], *found["after"]]

    # Forms that several files share

    def unknown(self, file, line, where, what, name, known):
        self.add(file, line, where, f'unknown {what} "{name}"{nearest(str(name), known)}')

    def known_keys(self, file, lines, path, table, known, where):
        for key in table:
            if key not in known:
                self.unknown(file, lines.of(*path, key), where, "key", key, known)

    def one_line(self, file, line, where, key, value):
        if not isinstance(value, str) or not value.strip() or "\n" in value:
            self.add(file, line, where, f"{key} must be one line of text")
            return False
        return True

    def texts(self, file, line, where, key, value):
        if not isinstance(value, list) or not all(isinstance(item, str) and item for item in value):
            self.add(file, line, where, f"{key} must be a list of texts")
            return []
        return value

    # Steps

    def use(self, entry, action):
        """Read the step an entry names, once, and note how long it may take there."""
        if entry.step is None:
            return
        key = entry.step if entry.layer == "project" else DEFAULT + entry.step
        entry.step = key
        if key not in self.steps:
            self.steps[key] = self.read_step(key, action, entry.line)
        elif key in self.absent:
            self.missing_step(key, action, entry.line)
        if self.steps[key]:
            if self.steps[key].of and action not in ABOUT_DOCUMENTS:
                self.add(self.steps[key].toml, self.steps[key].of_line, self.steps[key].name, f"of has no use in {action}")
            limit = MOST_MINUTES_HAND_OFF if action == "hand-off" else MOST_MINUTES
            self.minutes[key] = min(limit, self.minutes.get(key, limit))

    def missing_step(self, key, action, line):
        self.absent.add(key)
        known = self.checkout.names(STEPS) + [DEFAULT + name for name in default_steps()]
        self.add(FLOW_FILE, line, action, f'step "{key}" does not exist{nearest(key, known)}')

    def read_step(self, key, action, line):
        if key.startswith(DEFAULT):
            name = key[len(DEFAULT):]
            files = default_step(name)
            if files is None:
                return self.missing_step(key, action, line)
            step = Step(key, f"defaults/{name}", f"micold-flow-{name}", f"{key}/step.toml", files)
        else:
            if leaves_folder(key):
                return self.add(FLOW_FILE, line, action, f'"{key}" reaches outside the step\'s folder')
            refused = []
            files = None
            if STEP_NAME.fullmatch(key):
                try:
                    files = self.checkout.folder(f"{STEPS}/{key}", refused)
                except Refused as found:
                    return self.add(found.path, None, key, found.reason)
            for found in refused:
                self.add(found.path, None, key, found.reason)
            refused = {found.path for found in refused}
            if f"{STEPS}/{key}/step.toml" in refused:
                return None
            if files is None or "step.toml" not in files:
                return self.missing_step(key, action, line)
            step = Step(key, f"steps/{key}", f"flow-{key}", f"{STEPS}/{key}/step.toml", files)
            step.files.update({path[len(f"{STEPS}/{key}/"):]: None for path in refused})
        return step if self.step_file(step) else None

    def step_file(self, step):
        try:
            content = step.files["step.toml"][0].decode("utf-8")
        except UnicodeDecodeError:
            return self.add(step.toml, None, step.name, "is not UTF-8 text")
        table, lines = self.toml(step.toml, content, step.name)
        if table is None:
            return False
        kind = table.get("kind")
        if kind is None:
            return self.add(step.toml, 1, step.name, "states no kind")
        if not isinstance(kind, str) or kind not in CONTENT:
            return self.unknown(step.toml, lines.of("kind"), step.name, "kind", kind, CONTENT)
        step.kind = kind
        self.known_keys(step.toml, lines, (), table, ["kind", "env", "harness", "needs", "of", *CONTENT.values()], step.name)
        for key in CONTENT.values():
            if key in table and key != CONTENT[kind]:
                self.add(step.toml, lines.of(key), step.name, f"a {kind} cannot state {key}")
        for key, kinds in [("needs", ("prompt", "skill")), ("of", ("prompt", "skill", "review"))]:
            if key not in table:
                continue
            line = lines.of(key)
            if kind not in kinds:
                self.add(step.toml, line, step.name, f"a {kind} cannot state {key}")
                continue
            setattr(step, key, list(dict.fromkeys(self.texts(step.toml, line, step.name, key, table[key]))))
        step.of_line = lines.of("of")
        for name in step.needs:
            self.needed(step, name, lines.of("needs"))
        self.step_content(step, table, lines)
        line = lines.of("env")
        for name in self.texts(step.toml, line, step.name, "env", table.get("env", [])):
            if VARIABLE.fullmatch(name):
                step.env.append(name)
                self.variables.setdefault(name, []).append((step.toml, line, step.name))
            else:
                self.add(step.toml, line, step.name, f'"{name}" is not the name of a variable')
        self.step_harness(step, table.get("harness", {}), lines)
        return True

    def step_content(self, step, table, lines):
        key = CONTENT[step.kind]
        line, value = lines.of(key), table.get(key)
        if value is None:
            self.add(step.toml, line, step.name, f"a {step.kind} needs {key}")
        elif self.one_line(step.toml, line, step.name, key, value):
            step.content = value
            if step.kind == "skill":
                self.skill(step, value, line)
            elif step.kind != "command":
                self.step_text(step, value, line)

    def step_text(self, step, value, line):
        if leaves_folder(value):
            self.add(step.toml, line, step.name, f'"{value}" reaches outside the step\'s folder')
            return
        step.content = "/".join(part for part in value.split("/") if part not in ("", "."))
        if step.content not in step.files:
            self.add(step.toml, line, step.name, f'file "{value}" does not exist')
        elif step.files[step.content] is not None:
            try:
                step.files[step.content][0].decode("utf-8")
            except UnicodeDecodeError:
                self.add(step.toml, line, step.name, f'file "{value}" is not UTF-8 text')

    def step_harness(self, step, harness, lines):
        if not isinstance(harness, dict):
            self.add(step.toml, lines.of("harness"), step.name, "harness must be a table")
            return
        step.harness = dict(harness)
        step.minutes_line = lines.of("harness", "minutes")
        self.known_keys(step.toml, lines, ("harness",), harness, HARNESS, step.name)
        for key, value in harness.items():
            line = lines.of("harness", key)
            if key not in HARNESS or key == "minutes":
                continue
            if step.kind == "command":
                self.add(step.toml, line, step.name, f"a command cannot state {key}")
            elif key == "model":
                self.one_line(step.toml, line, step.name, key, value)
            elif key == "effort":
                if value not in EFFORTS:
                    self.unknown(step.toml, line, step.name, "effort", value, EFFORTS)
            else:
                value = step.harness[key] = list(dict.fromkeys(self.texts(step.toml, line, step.name, key, value)))
                for name in value:
                    if key == "skills":
                        self.skill(step, name, line)
                    elif key == "mcp":
                        self.server(step, name, line)
        if step.kind != "command":
            self.tools(step, lines.of("harness", "tools"))

    def tools(self, step, line):
        for name in step.harness.get("tools", []):
            tool = tool_name(name)
            if tool is None:
                self.add(step.toml, line, step.name, f'"{name}" is not the name of a tool')
            elif step.kind == "review" and tool in EDITING:
                self.add(step.toml, line, step.name, f'a review cannot have the editing tool "{name}"')
            elif tool.startswith("mcp__") and server_of(tool, step.harness.get("mcp", [])) is None:
                self.add(step.toml, line, step.name, f'mcp does not name the server of the tool "{name}"')

    def check_minutes(self, step, limit):
        minutes = step.harness.get("minutes")
        if "minutes" in step.harness and (type(minutes) is not int or not 1 <= minutes <= limit):
            self.add(step.toml, step.minutes_line, step.name, f"minutes must be a whole number from 1 to {limit}")

    def needed(self, step, name, line):
        """A skill that a step's text uses. Of a step of the preset the project installs it (FR-011), so the mistake
        names the preset, at its line."""
        preset = None
        if step.name.startswith(DEFAULT) and self.preset != "light":
            preset = (FLOW_FILE, self.preset_line, "flow.toml",
                      f'the preset "{self.preset}" needs the skill "{name}", which {SKILLS} does not have: '
                      'see "Install Spec Kit" in docs/user-guide/project-flows.md')
        self.skill(step, name, line, preset)

    def skill(self, step, name, line, preset=None):
        if leaves_folder(name) or "/" in name:
            self.add(step.toml, line, step.name, f'"{name}" reaches outside the step\'s folder')
            return
        if not SKILL_NAME.fullmatch(name):
            self.add(step.toml, line, step.name, f'"{name}" is not the name of a skill')
            return
        if name not in self.skills:
            refused = []
            try:
                self.skills[name] = self.checkout.folder(f"{SKILLS}/{name}", refused)
            except Refused as found:
                self.skills[name] = {"SKILL.md": None}
                refused.append(found)
            for found in refused:
                self.add(found.path, None, step.name, found.reason)
            if refused and self.skills[name] is not None:
                self.skills[name].setdefault("SKILL.md", None)
        if "SKILL.md" not in (self.skills[name] or {}):
            self.add(*(preset or (step.toml, line, step.name, f'skill "{name}" does not exist{nearest(name, self.checkout.names(SKILLS))}')))
        elif name not in step.skills:
            step.skills.append(name)

    def server(self, step, name, line):
        if name == "micold":
            return
        if self.servers is None:
            self.servers = self.read_servers(step.name)
        if name not in self.servers:
            self.add(step.toml, line, step.name, f'the project has not set up the MCP server "{name}"{nearest(name, self.servers)}')
            return
        content = self.checkout.read(SERVERS).decode("utf-8")
        server = self.servers[name]
        reason = None
        if not SERVER_NAME.fullmatch(name):
            reason = f'"{name}" is not the name of an MCP server'
        elif not isinstance(server, dict) or not any(isinstance(server.get(key), str) and server[key] for key in ("command", "url")):
            reason = f'the MCP server "{name}" must be an object with command or url'
        if reason:
            # The first place that has the name as a key, below `mcpServers`.
            found = re.compile(re.escape(json.dumps(name, ensure_ascii=False)) + r"\s*:").search(content, content.find('"mcpServers"') + 1)
            self.add(SERVERS, content.count("\n", 0, found.start()) + 1 if found else 1, step.name, reason)
            return
        definition = json.dumps(server, ensure_ascii=False)
        for variable in USED_VARIABLE.findall(definition):
            place = (SERVERS, content[:content.find(f"${{{variable}}}")].count("\n") + 1, step.name)
            if place not in self.variables.setdefault(variable, []):
                self.variables[variable].append(place)

    def read_servers(self, where):
        content = self.read(SERVERS, where)
        if content is None:
            return {}
        try:
            document = json.loads(content, parse_constant=_no_constant)
            compact(document).encode("utf-8")
        except json.JSONDecodeError as error:
            self.add(SERVERS, error.lineno, where, f"not valid JSON: {error.msg}")
            return {}
        except ValueError as error:
            self.add(SERVERS, None, where, f"not valid JSON: {error}")
            return {}
        servers = document.get("mcpServers", {}) if isinstance(document, dict) else None
        if not isinstance(servers, dict):
            self.add(SERVERS, 1, where, "mcpServers must be an object")
            return {}
        return servers

    def check_variables(self):
        for name, places in self.variables.items():
            if self.known_variables is not None and name not in self.known_variables:
                for file, line, where in places:
                    self.add(file, line, where, f'a worker has no variable "{name}"')

    def warnings(self):
        return [f"{STEPS}/{printable(name)}: {text.NOTHING_USES}" for name in self.checkout.names(STEPS) if name not in self.steps]

    # The bundle

    def format_of(self):
        """2 for a preset with named flows, and for a flow that uses a form from before which there was none."""
        entries = [entry for found in self.entries.values() for entry in found]
        used = [step for step in self.steps.values() if step]
        new = self.preset != "light" or any(isinstance(entry.when["flow"], list) for entry in entries)
        return BUNDLE_FORMAT if new or any(step.needs or step.of for step in used) else FORMAT

    def action(self, name):
        steps = [self.bundle_step(entry, f"{name}/{number}") for number, entry in enumerate(self.entries[name], 1)]
        return {"action": name, "column": COLUMNS[name], "skipped": self.skipped.get(name), "steps": steps}

    def bundle_step(self, entry, identity):
        step = self.steps[entry.step] if entry.step else None
        kind = step.kind if step else "command"
        fresh = step is not None and step.fresh_agent()
        # A default step has its short name where the preset names it, and its full one where the project does.
        name = entry.run or (entry.step if entry.layer == "project" else entry.step[len(DEFAULT):])
        layer = "framework" if entry.layer == "project" and name.startswith(DEFAULT) and step else entry.layer
        made = {
            "id": identity, "name": name, "kind": kind, "layer": layer, "part": entry.part,
            "runs": "process" if kind == "command" else "agent" if fresh else "conversation",
            "when": entry.when,
            "minutes": step.harness.get("minutes", MINUTES[kind]) if step else MINUTES[kind],
            "digest": "",
            "run": (step.content if step else entry.run) if kind == "command" else None,
            "read": f"{step.folder}/{step.content}" if kind in ("prompt", "review") else None,
            "agent": step.agent_name if fresh else None,
            "skill": f"task-flow:{step.content}" if kind == "skill" else None,
            "folder": step.folder if step else None,
            "skills": step.skills if step else [],
            "env": step.env if step else [],
        }
        if self.format_of() == BUNDLE_FORMAT:
            made["of"] = step.of if step else []
        made["digest"] = digest(made, self.frozen_files([step] if step else []))
        return made

    def frozen_files(self, steps):
        files = {}
        for step in steps:
            files.update({f"{step.folder}/{path}": frozen(*file) for path, file in step.files.items()})
            for name in step.skills:
                files.update({f"skills/{name}/{path}": frozen(*file) for path, file in self.skills[name].items()})
        return files

    def agent(self, step):
        """The agent of a step with what the step states; model and effort that it does not state are the worker's."""
        harness = step.harness
        if step.kind == "skill":
            prompt = f"Do what the skill task-flow:{step.content} says.\n"
        else:
            prompt = step.files[step.content][0].decode("utf-8")
        short = step.name[len(DEFAULT):] if step.name.startswith(DEFAULT) else step.name
        made = {"description": f"Step {short} of the task's flow ({step.kind})", "prompt": prompt}
        made.update({key: harness[key] for key in ("model", "effort") if key in harness})
        servers = harness.get("mcp", [])
        tools = harness.get("tools", READING if step.kind == "review" else [*READING, "Edit", "Write"])
        owners = [server_of(tool.split("(")[0], servers) for tool in tools]
        made["tools"] = [f"mcp__{frozen_server(owner)}{tool[len(f'mcp__{owner}'):]}" if owner else tool for tool, owner in zip(tools, owners)]
        made["tools"] += [f"mcp__{frozen_server(server)}" for server in servers if server not in owners]
        if step.skills:
            made["skills"] = [f"task-flow:{name}" for name in step.skills]
        if servers:
            made["mcpServers"] = [frozen_server(server) for server in servers]
        return made

    def bundle(self, actions, worker_prompt, commit, warnings):
        used = sorted((step for step in self.steps.values() if step), key=lambda step: step.folder)
        servers = sorted({name for step in used for name in step.harness.get("mcp", [])} - {"micold"})
        form = self.format_of()
        named = {"flows": self.below["flows"]} if form == BUNDLE_FORMAT else {}
        files = {
            ".claude-plugin/plugin.json": frozen(compact({"name": "task-flow", "version": "1.0.0"}).encode(), False),
            "flow.json": frozen(compact({"format": form, **named, "actions": actions}).encode("utf-8"), False),
            **self.frozen_files(used),
        }
        return {
            "format": form,
            "framework": MAJOR,
            "release": RELEASE,
            "commit": commit,
            "preset": self.preset,
            **named,
            **({"given_up": self.below["given_up"]} if form == BUNDLE_FORMAT else {}),
            "worker_prompt": worker_prompt,
            "index": text.index(actions),
            "actions": actions,
            "agents": compact({step.agent_name: self.agent(step) for step in used if step.fresh_agent()}),
            "mcp": {frozen_server(name): self.servers[name] for name in servers},
            "files": files,
            "warnings": warnings,
        }

    def check_limits(self, bundle, project):
        if len(bundle["files"]) > MOST_FILES:
            self.add(FLOW_FILE, None, "flow.toml", f"the flow is larger than {MOST_FILES} files")
        elif len(compact(bundle).encode("utf-8")) > MOST_BYTES:
            self.add(FLOW_FILE, None, "flow.toml", "the flow is larger than 1 MiB")
        worker = bundle["worker_prompt"]["text"]
        size = filled_size(worker, project) + len(bundle["index"].encode("utf-8"))
        if size > MOST_PROMPT:
            self.add(WORKER if worker else FLOW_FILE, None, "worker.md" if worker else "flow.toml",
                     f"the worker's instructions are {size} bytes with the flow's index, at most {MOST_PROMPT}")
        agents = len(bundle["agents"].encode("utf-8"))
        if agents > MOST_AGENTS:
            sizes = {step.name: len(compact(self.agent(step)).encode("utf-8")) for step in self.steps.values() if step.fresh_agent()}
            largest = sorted(sizes.items(), key=lambda item: -item[1])[:3]
            self.add(FLOW_FILE, None, "flow.toml", f"the steps that run as an agent need {agents} bytes, at most {MOST_AGENTS}: "
                     + ", ".join(f"{name} {size}" for name, size in largest))


def frozen_server(name):
    """The name a server has in the worker: one of its own, so that a server of the branch cannot take its place."""
    return name if name == "micold" else f"flow_{name}"
