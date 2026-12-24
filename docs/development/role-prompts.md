# Role prompts: what coordinator and worker sessions are told

A coordinator session and a worker session start with a **role prompt**: the definition of the
role and how to act through the runtime (the `micold` MCP tools). It is the highest-priority
instruction the agent has, not a first message.

## Source of truth

The prompts are versioned templates in `crates/micold-core/prompts/`:

| File | Role |
|---|---|
| `coordinator.md` | the session the runtime starts in a coordinator's state area |
| `worker.md` | a session the runtime started for a queue task |

`micold_core::coordination::role_prompt` renders them. Placeholders: `{{project}}` (the project,
or for a coordinator its state area) and `{{task}}` (the task id, workers only). A fact the runtime
does not have renders as "(not known to the runtime)". An unknown placeholder is an error.

Tools are written in a template as `` `tool(arg, arg?)` ``: an argument ending in `?` is optional.
`crates/micold-core/tests/role_prompt_contract.rs` checks each of them against the MCP catalog: the
tool exists, every argument exists, every required argument is named, and a worker prompt names no
coordinator-only tool (and the other way round). Changing a tool's schema without its prompt fails
that test. The worker prompt's `## Handoff` section (what to do before `report_done`: verify acceptance on
`main`, close the issue, drop `in-progress`, post the Tokens line, file follow-ups, and never end a turn
with a background job running) is also pinned by that test; a per-project `.micold/prompts/worker.md`
override replaces it, so keep the section when overriding.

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
- The text follows the template under "Project instructions" and may use the placeholders.
- A file whose first line is `<!-- micold: replace -->` replaces the template with the rest of the
  file.
- A file that does not render (an unknown placeholder) is ignored and logged, and the template is
  used.
