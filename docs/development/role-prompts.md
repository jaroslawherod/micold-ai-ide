# Role prompts: what coordinator and worker sessions are told

A coordinator session and a worker session start with a **role prompt**: the definition of the
role and how to act through the runtime (the `micold` MCP tools). It is the highest-priority
instruction the agent has, not a first message.

## Source of truth

The prompts are versioned templates in `crates/micold-core/prompts/`:

| File | Role |
|---|---|
| `coordinator.md` | the session the runtime starts in a coordinator's state area |
| `worker.md` | a session the runtime started for a queue task that has a flow, as each one started now does |
| `worker_before_flows.md` | the same for a task that has no stored flow, because it started before Micold stored one. It goes when no such task is left |

`micold_core::coordination::role_prompt` renders them. Placeholders: `{{project}}` (the project,
or for a coordinator its state area), `{{task}}` (the task id, workers only) and `{{fix_rule}}` (whether the worker
fixes failed checks and conflicts without asking, workers only). A fact the runtime
does not have renders as "(not known to the runtime)". An unknown placeholder is an error. `worker.md` has one
more, `{{micold-flow}}`, the full path of the program that says which step is next. It is the runtime's own: in a project's file
it is an unknown placeholder.

`worker.md` says how a worker acts through the runtime. What it does for its task stands in the flow and not here: the
template names no action, and the contract test below checks that. A list of the flow's steps follows it
([project flows](../user-guide/project-flows.md)).

Tools are written in a template as `` `tool(arg, arg?)` ``: an argument ending in `?` is optional.
`crates/micold-core/tests/role_prompt_contract.rs` checks each of them against the MCP catalog: the
tool exists, every argument exists, every required argument is named, and a worker prompt names no
coordinator-only tool (and the other way round). Changing a tool's schema without its prompt fails
that test. It checks this repository's own `.micold/prompts/worker.md` in the same way.

The worker prompt's `## Handoff` section (what to do before `report_done`: verify acceptance on
`main`, close the issue, drop `in-progress`, post the Tokens line, file follow-ups, and never end a turn
with a background job running) is also pinned by that test; a per-project `.micold/prompts/worker.md`
override replaces it, so keep the section when overriding. Until the runtime runs the action `hand-off`,
this section is all that describes it: the list of the flow's steps leaves it out, and a project's
`flow.toml` cannot change it.

## Delivery

The daemon adds the prompt to every launch of the session in `ai_cli_extra`: a fresh start, a
resume and a crash respawn. Claude Code gets it as `--append-system-prompt`, which a system prompt
keeps through compaction and, because it is given again on each launch, after a resume or restart.

| CLI | Mechanism |
|---|---|
| Claude Code | `--append-system-prompt` |
| Copilot, Pi, Codex, OpenCode | none. They have no system-prompt flag the runtime knows, and the runtime starts no coordinator or worker on them today (it starts Claude Code). `AiCliProvider::role_prompt_args` returns `None`; give a CLI its mechanism there. |

A session gets a role prompt only when it has a role: a coordinator by the standing stored when
the runtime created it, a worker only when the runtime started it for a task. A user's own session
gets none.

## Per-project extension

A project adds to a role prompt, or replaces it, with a file in the session's directory (for a
worker, the worktree, so it is versioned with the code):

- `.micold/prompts/worker.md`, `.micold/prompts/coordinator.md`
- For a worker whose task has a flow, the file is read once, when the task starts, from the default branch of the project's harness
  repository. It is stored with the flow, so nothing on the worker's branch changes it. Only a coordinator and a worker without a
  stored flow read it from the session's directory.
- The text follows the template under "Project instructions" and may use the placeholders. For a task with a flow it also
  follows the list of steps.
- A file whose first line is `<!-- micold: replace -->` replaces the template with the rest of the
  file, and for a task with a flow the list of steps too.
- A file that does not render (an unknown placeholder) refuses the start of a task, as every mistake in the flow's files does.
  Where the file is read from the session's directory it is ignored and logged, and the template is used.

This repository replaces the template: `.micold/prompts/worker.md` holds the text that `worker_before_flows.md` has, so its
workers work as they did before flows. The contract test keeps the two the same.
