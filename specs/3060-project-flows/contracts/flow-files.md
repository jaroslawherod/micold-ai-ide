# Contract: a project's flow files

In the harness repository, read from the default branch. Two forms and nothing else under `.micold/flow/`.

## `.micold/flow/flow.toml`

```toml
framework = 1            # required: major version of the framework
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

`minutes` is a whole number from 1 to 120, for every kind; on a step of `hand-off` from 1 to 30, because a try of the
hand-off ends after 30 minutes (the same mistake, with 30).

Documented defaults of a fresh agent: model and effort of the worker; tools `Read`, `Grep`, `Glob`, `Bash`, and
for `prompt` and `skill` also `Edit` and `Write`; no skill; no MCP server; 30 minutes. A command: 20 minutes. The default steps state their own where that is
too short for the work: `write-plan` 60, `build`, `on-red`, `on-changes` and `on-conflict` 120.

`effort` is `low`, `medium`, `high`, `xhigh` or `max`. An MCP server named by `mcp` brings all its tools, unless `tools` names
some of them (`mcp__tracker__lookup`): then those alone.

A tool is one name, such as `Read`, `Bash(git diff:*)` or `mcp__tracker__lookup`. Brackets inside the brackets come in pairs, or
behind a backslash.

Editing tools: `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, `Agent`, `Task`, `Workflow`.

## Environment of a command step

| Variable | Value | From |
|---|---|---|
| `MICOLD_FLOW_TASK` | the task's id | context `task` |
| `MICOLD_FLOW_ISSUE` | `<owner>/<name>#<number>`, empty without one | context `issue` |
| `MICOLD_FLOW_COLUMN` | `todo`, `plan`, `implement` or `done` | the bundle's `column` of the action |
| `MICOLD_FLOW_BASE` | commit: the merge base of the head and `origin/<base>` | context `repositories`, and git |
| `MICOLD_FLOW_HEAD` | commit: `HEAD` | git |
| `MICOLD_FLOW_STEP` | the frozen step folder; empty for a `run` entry | the frozen folder |
| `MICOLD_FLOW_REPOS` | JSON list of `label`, `path`, `base`, `head` | all worktrees of the task |

A command runs in the worktree of the harness repository, and base and head are that repository's. In Done they are, for each worktree,
those from before the merge. The context is
in [bundle.md](bundle.md). Exit 0: passed. 1: fix and run again. Any other code, or the time limit: it could not
run.

## Limits (a file above one is a mistake)

256 KiB for a file, 200 files and 1 MiB for one flow, measured as the bundle `combine` writes (bundle.md). Two more follow from the start of the worker, where Linux
takes at most 131,071 bytes in one argument (tried: one byte more is refused):

- **System prompt**: the project's text of `worker.md` and the index together at most 96 KiB. 16 KiB are kept for
  the text of the runtime itself with its placeholders filled; a test in `micold-core` holds it to that.
- **Agents**: the `agents` of the bundle at most 120 KiB, as bytes of UTF-8 of the JSON that is passed on: compact,
  with all escapes, non-ASCII characters as they are. `combine` writes this text and the daemon passes the same
  bytes, so what was measured is what is started.

`check` and `combine` both measure, so a mistake is found before a start.

## Mistakes

Every row stops a start and fails the check.

| Mistake | Reason text (fixed part) |
|---|---|
| TOML syntax, or a number of more than 4300 digits, which Python does not read or write | `not valid TOML: …` |
| NUL character in `flow.toml`, `step.toml` or `worker.md` (no argument can hold one) | `holds a NUL character` |
| empty file, no `framework` or no `preset` | `states no framework version` / `states no preset` |
| version not installed | `needs version <n> of the flow framework, this is version <major> (Micold <release>)` |
| unknown action, key, kind, preset, flow, effort | `unknown <what> "<name>"`, with the nearest known name |
| value of another form | `<key> must be …` (a text, one line of text, a list of texts, a list of entries, a table, a whole number) |
| entry with none or both of `step` and `run` | `an entry names exactly one of step and run` |
| step without a kind, or without the key of its kind | `states no kind` / `a <kind> needs <key>` |
| `.mcp.json` that a step needs and that is no JSON | `not valid JSON: …` |
| file that must be text, or a file's name, in another encoding | `is not UTF-8 text` / `has a name that is not UTF-8` |
| step, file or skill not there | `<what> "<name>" does not exist` |
| link, `..` or absolute path | `"<path>" reaches outside the step's folder` / `a link reaches outside the step's folder` |
| `skip` refused, without reason, or beside `replace` | `<action> cannot be skipped` / `skip needs a reason` / `replace and skip contradict each other` |
| any entry on `hand-off`, until the runtime runs its steps (M4a) | `hand-off cannot be changed yet` |
| content or harness key the kind may not state | `a <kind> cannot state <key>` |
| review with an editing tool | `a review cannot have the editing tool "<name>"` |
| tool that is not one name, with or without `(…)` (a list, a wildcard) | `"<name>" is not the name of a tool` |
| tool of an MCP server that `mcp` of the step does not name | `mcp does not name the server of the tool "<name>"` |
| skill whose name is not 1 to 64 letters, digits, `.`, `_`, `-`, the first no `.` or `-` | `"<name>" is not the name of a skill` |
| entry of `env` that is no name | `"<name>" is not the name of a variable` |
| `mcpServers` in another form | `mcpServers must be an object` |
| used MCP server with other characters than letters, digits, `_`, `-`, or without a `command` or `url` | `"<name>" is not the name of an MCP server` / `the MCP server "<name>" must be an object with command or url`, at `.mcp.json` |
| MCP server not set up | `the project has not set up the MCP server "<name>"` |
| variable a worker would not have (start only) | `a worker has no variable "<name>"` |
| flow file beside a replacing `worker.md` | `replaces the worker's instructions, which a flow file does not allow` |
| unknown or open placeholder in `worker.md` | `unknown placeholder {{<name>}}` / `a placeholder is not closed` |
| over a limit | `is larger than <limit>`, for all files together `the flow is larger than <limit>` at `flow.toml` |
| system prompt over 96 KiB | `the worker's instructions are <n> bytes with the flow's index, at most 98304` at `.micold/prompts/worker.md`, or at `flow.toml` without one |
| agents over 120 KiB | `the steps that run as an agent need <n> bytes, at most 122880` at `flow.toml`, then the largest steps with their size |
| `minutes` out of range | `minutes must be a whole number from 1 to 120` |

A mistake has the line of its key; a key inside an inline table or a list has the line of the statement that holds it.
A file as a whole (a link, a limit) has none: `<file>: <reason>`.

The files of the `.claude/skills/<name>/` a step names follow the same rules as those of its folder. Other files under
`.micold/flow/` are not read.

A step folder that no action uses is a **warning**: shown by the commands, stops nothing. What is not UTF-8 in its name is shown as `?`.

A variable is named by `env`, or by `${NAME}` without a default in the definition of a used MCP server.

## `.micold/prompts/worker.md`

As today ([docs/development/role-prompts.md](../../../docs/development/role-prompts.md)), read from the default
branch of the harness repository. Placeholders `{{project}}` and `{{task}}`, and `{{fix_rule}}` of #3072.
