"""What people read: a mistake, the result of a check, the combined flow."""

NOTHING_USES = "no action uses this step"


def mistake(found):
    """`<file>:<line>: <reason>`; a file as a whole has no line."""
    return f"{found.file}:{found.line}: {found.reason}" if found.line else f"{found.file}: {found.reason}"


def report(result):
    return [mistake(m) for m in result.mistakes] + [f"warning: {text}" for text in result.warnings]


def unverified(result):
    return [f"not verified: a worker needs the variable {name}" for name in result.variables]


def conditions(step, steps):
    """When a step runs, or an empty text for always."""
    when = step["when"]
    said = []
    if when["paths"]:
        said.append("paths " + ", ".join(when["paths"]))
    if when["labels"]:
        said.append("label " + ", ".join(when["labels"]))
    if when["flow"]:
        said.append(f"flow {when['flow']}")
    if step["part"] == "default":
        said += [f"step {n} does not apply" for n, other in enumerate(steps, 1) if other["part"] == "replace"]
    return "when " + "; ".join(said) if said else ""


def shown(result):
    """The combined flow for `show`."""
    out = []
    if result.bundle["worker_prompt"]["form"] == "replacement":
        out.append(".micold/prompts/worker.md replaces the worker's instructions: only hand-off runs.")
    for action in result.bundle["actions"]:
        out.append(f"{action['action']} ({action['column']})")
        if action["skipped"]:
            out.append(f"  skipped: {action['skipped']}")
        elif not action["steps"]:
            out.append("  nothing")
        for number, step in enumerate(action["steps"], 1):
            parts = [f"{number}. {step['name']}", step["kind"], step["layer"], conditions(step, action["steps"])]
            out.append("  " + "  ".join(part for part in parts if part))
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
