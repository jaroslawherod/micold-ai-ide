"""What people read: a mistake, the result of a check, the combined flow."""

NOTHING_USES = "no action uses this step"


def mistake(found):
    """`<file>:<line>: <reason>`; a file as a whole has no line."""
    return f"{found.file}:{found.line}: {found.reason}" if found.line else f"{found.file}: {found.reason}"


def report(result):
    return [mistake(m) for m in result.mistakes] + [f"warning: {text}" for text in result.warnings]


def unverified(result):
    return [f"not verified: a worker needs the variable {name}" for name in result.variables]


def number(step):
    """Where a step stands in its action, as its id and `next` give it."""
    return step["id"].rsplit("/", 1)[1]


def in_flow(step, flow):
    """Whether a step is one of the flow `flow`; a step without a condition on the flow is one of all."""
    named = step["when"]["flow"]
    return named is None or flow in (named if isinstance(named, list) else [named])


def conditions(step, steps, within=None):
    """When a step runs, or an empty text for always. `within`: the flow whose steps are listed, which goes without
    saying."""
    when = step["when"]
    said = []
    if when["paths"]:
        said.append("paths " + ", ".join(when["paths"]))
    if when["labels"]:
        said.append("label " + ", ".join(when["labels"]))
    if when["flow"] and not within:
        named = when["flow"]
        said.append(f"flow {', '.join(named) if isinstance(named, list) else named}")
    if step["part"] == "default":
        said += [f"step {number(other)} does not apply" for other in steps if other["part"] == "replace"]
    return "when " + "; ".join(said) if said else ""


def shown(result, flow=None):
    """The combined flow for `show`: of a preset with named flows, each of them or the one `flow`."""
    out = []
    if result.bundle["worker_prompt"]["form"] == "replacement":
        out.append(".micold/prompts/worker.md replaces the worker's instructions: only hand-off runs.")
    flows = result.bundle.get("flows", [])
    for name in [flow] if flow else flows or [None]:
        if name:
            out.append(f"flow {name}")
        out += _listed(result.bundle["actions"], name, "  " if name else "")
    return out


def _listed(actions, flow, indent):
    out = []
    for action in actions:
        steps = [step for step in action["steps"] if flow is None or in_flow(step, flow)]
        out.append(f"{indent}{action['action']} ({action['column']})")
        if action["skipped"]:
            out.append(f"{indent}  skipped: {action['skipped']}")
        elif not steps:
            out.append(f"{indent}  nothing")
        for step in steps:
            parts = [f"{number(step)}. {step['name']}", step["kind"], step["layer"], conditions(step, steps, flow)]
            out.append(f"{indent}  " + "  ".join(part for part in parts if part))
    return out


def index(actions):
    """The part of the worker's instructions that lists the flow."""
    out = [
        "## The flow of this task",
        "",
        "Work through these actions in their order, one step at a time. The skill `micold-flow:run-flow` says how to ask for",
        "the next step and how to report one. The flow was fixed when the task started: your branch does not change it.",
        "",
        "| Column | Action | Steps |",
        "|---|---|---|",
    ]
    for action in actions:
        steps = [_cell(step, action["steps"]) for step in action["steps"]]
        if action["skipped"]:
            steps.insert(0, "skipped: " + action["skipped"])
        text = "; then ".join(steps) or "nothing"
        out.append(f"| {action['column']} | `{action['action']}` | " + text.replace("|", "\\|").replace("\n", " ") + " |")
    return "\n".join(out) + "\n"


def _cell(step, steps):
    condition = conditions(step, steps)
    return f"{step['name']} ({step['kind']}{', ' + condition if condition else ''})"
