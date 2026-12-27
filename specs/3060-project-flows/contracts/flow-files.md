# Contract: a project's flow files

In the harness repository, read from the default branch. Two forms and nothing else under `.micold/flow/`.

## `.micold/flow/flow.toml`

```toml
framework = 1            # required: major version of micold-flow
preset = "light"         # required: the only preset of this version

[actions.check]
replace = { run = "make test" }

[actions.review]
replace = { step = "review" }
after = [
  { step = "licences", paths = ["vendor/**"] },
  { run = "make docs", labels = ["docs"], flow = "feature" },
]

[actions.review-plan]
skip = "plans are short here"
```

- Actions: `ready`, `choose-flow`, `prepare`, `write-plan`, `review-plan`, `build`, `check`, `review`, `open-pr`,
  `on-red`, `on-changes`, `on-conflict`, `hand-off`.
- Keys of an action: `before`, `after` (lists), `replace` (one entry), `skip` (the reason).
- An entry has exactly one of `step` (a folder of the project, or `micold-flow:<name>` for a default step) and
  `run` (one command line), and may have `paths` (glob patterns; any one matches), `labels` (any one matches)
  and `flow`. All the conditions given must match.
- `flow` is the name `choose-flow` chose. The light preset has one, `default`, so any other name is a mistake
  unless the project replaces `choose-flow`.
- `skip` is refused on `write-plan`, `build`, `open-pr`, `on-red`, `on-changes`, `on-conflict`, `hand-off`.

## `.micold/flow/steps/<name>/step.toml`

`<name>`: lower-case letters, digits and `-`, at most 64 characters.

```toml
kind = "review"              # command | prompt | skill | review
rubric = "rubric.md"         # review; prompt: instructions = "…"; skill: skill = "<name>"; command: run = "…"
env = ["TRACKER_URL"]        # names of variables the step needs

[harness]
model = "claude-sonnet-5"
effort = "high"
tools = ["Read", "Grep", "Glob", "Bash"]
skills = ["house-style"]     # .claude/skills/<name>/ of the harness repository
mcp = ["tracker"]            # a server in .mcp.json, or micold
minutes = 20
```

| Kind | Content key | Harness keys | Runs |
|---|---|---|---|
| `command` | `run`, a command line for `bash -c` in the worktree; the folder is `$MICOLD_FLOW_STEP` | `minutes` | a process |
| `prompt` | `instructions`, a file of the folder | all | the conversation; a fresh agent when a key other than `minutes` stands |
| `skill` | `skill`, a name | all | as `prompt` |
| `review` | `rubric`, a file of the folder | all; no editing tool | a fresh agent |

Documented defaults of a fresh agent: model and effort of the worker; tools `Read`, `Grep`, `Glob`, `Bash`, and
for `prompt` and `skill` also `Edit` and `Write`; no skill; no MCP server; 30 minutes. A command: 20 minutes.

Editing tools: `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, `Agent`, `Task`, `Workflow`.

## Environment of a command step

`MICOLD_FLOW_TASK`, `MICOLD_FLOW_ISSUE` (empty without one), `MICOLD_FLOW_COLUMN`, `MICOLD_FLOW_BASE`,
`MICOLD_FLOW_HEAD`, `MICOLD_FLOW_STEP` (the frozen step folder). Exit 0: passed. 1: fix and run again. Any other
code, or the time limit: it could not run.

## Limits (a file above one is a mistake)

256 KiB for a file, 200 files and 1 MiB for one flow, 96 KiB for the instructions of all fresh agents together.

## Mistakes

Every row stops a start and fails the check.

| Mistake | Reason text (fixed part) |
|---|---|
| TOML syntax | `not valid TOML: …` |
| empty file, no `framework` or no `preset` | `states no framework version` / `states no preset` |
| version not installed | `needs micold-flow <n>, this is <version>` |
| unknown action, key, kind, preset, flow | `unknown <what> "<name>"`, with the nearest known name |
| step, file or skill not there | `<what> "<name>" does not exist` |
| link, `..` or absolute path | `reaches outside the step's folder` |
| `skip` refused, without reason, or beside `replace` | `<action> cannot be skipped` / `skip needs a reason` / `replace and skip contradict each other` |
| harness key the kind may not state | `a <kind> cannot state <key>` |
| review with an editing tool | `a review cannot have the editing tool "<name>"` |
| MCP server not set up | `the project has not set up the MCP server "<name>"` |
| variable a worker would not have (start only) | `a worker has no variable "<name>"` |
| flow file beside a replacing `worker.md` | `replaces the worker's instructions, which a flow file does not allow` |
| unknown or open placeholder in `worker.md` | `unknown placeholder {{<name>}}` / `a placeholder is not closed` |
| over a limit | `is larger than <limit>` |

A step folder that no action uses is a **warning**: shown by the commands, stops nothing.

A variable is named by `env`, or by `${NAME}` without a default in the definition of a used MCP server.

## `.micold/prompts/worker.md`

As today ([docs/development/role-prompts.md](../../../docs/development/role-prompts.md)), read from the default
branch of the harness repository. Placeholders `{{project}}` and `{{task}}`.
