# Contract: `micold-flow combine --json`

Between the program and Rust. `format` is 1. The orchestrator refuses a number it does not know as *could not
be checked*. Readers of a **stored** bundle follow *Formats*, below.

Correct files, exit 0:

```json
{
  "format": 1,
  "framework": 1,
  "release": "0.19.0",
  "commit": "…",
  "preset": "light",
  "worker_prompt": { "form": "none | addition | replacement", "text": "…" },
  "index": "Markdown: the actions, their steps, and how to ask for the next one",
  "actions": [
    { "action": "check", "column": "implement", "skipped": null,
      "steps": [ { "id": "check/1", "name": "make test", "kind": "command", "layer": "project",
                   "part": "replace", "runs": "process", "when": { "paths": [], "labels": [], "flow": null },
                   "minutes": 20, "digest": "sha256:…",
                   "run": "make test", "read": null, "agent": null, "skill": null,
                   "folder": null, "skills": [], "env": [] } ] }
  ],
  "agents": "{\"flow-review\":{\"description\":\"…\",\"prompt\":\"…\",\"model\":\"…\",\"effort\":\"…\",\"tools\":[],\"skills\":[],\"mcpServers\":[]}}",
  "mcp": { "flow_tracker": { } },
  "files": { "steps/review/rubric.md": { "text": "…", "executable": false } },
  "warnings": []
}
```

`framework` is the major version of the file format, `release` the version of the application whose `flow/` made the
bundle (research.md R3). Nothing is decided by `release`; it is for people and for messages.

A step:

- `part`: `before`, `replace`, `default` or `after`. When a replacing step has conditions, the default step follows it
  in the list and runs only when no `replace` step of the action applied.
- `layer`: `framework`, `preset` or `project`; a default step that the project names (`micold-flow:<name>`) is the framework's.
- `runs`: `process` (a command: `run`), `conversation` (`read`, a file, or `skill`) or `agent` (`agent`, a name in `agents`).
- `folder`: the step's folder among `files`: `steps/<name>` of the project, `defaults/<name>` of the framework; null for a `run` entry.
- `digest`: SHA-256 over the JSON list of `run` and, sorted, path, executable bit and SHA-256 of each file of the folder and
  of `skills/<name>/` for each of `skills`.

An agent is named `flow-<name>` for a step of the project and `micold-flow-<name>` for a default one, and has just what the
step states: without a model or an effort it has no such key, and Claude Code takes the worker's. `worker_prompt.text` keeps
its placeholders for the daemon; `--project` only makes `combine` count the name in the limit of the system prompt.

`agents` is a text, the compact JSON that `combine` measured; it is given to `--agents` byte for byte, and `mcp` to `--mcp-config`. `files` is the frozen folder and includes
`.claude-plugin/plugin.json` (name `task-flow`), `skills/<name>/` and `flow.json` (the `actions`, for the
runner). A file that is not UTF-8 has `base64` in place of `text`. Every path is relative and has no `..`; Rust
checks that again before it writes.

For a replacing `worker.md`, `actions` holds only `hand-off`.

Mistakes, exit 1: `{ "format": 1, "mistakes": [ { "file": "…", "line": 7, "where": "review", "reason": "…" } ] }`.

Any other exit code, no JSON, or the time limit: the start is refused as `unreadable` with `check_failed`.

## Task context

What a run needs to know of its task. It is made by the orchestrator, not by `combine`, stored beside the bundle
and sent with it. Rust type `micold_core::coordination::task_flow::TaskContext`.

```json
{
  "format": 1,
  "task": "…",
  "start": 1,
  "issue": { "repository": "acme/shop", "number": 12 },
  "labels": ["docs", "fast-path"],
  "fast_path": true,
  "repositories": [ { "label": "shop", "base": "main", "harness": true } ]
}
```

- `issue` is null and `labels` empty for a task without an issue.
- `labels` are the issue's labels at the start. The orchestrator reads them once, before the judge: the same
  answer decides the fast path and is stored. A label put on or taken off later changes nothing until the task
  starts again.
- For a task with an issue, labels that cannot be read refuse the start as `unreadable` (`labels_unread`). Today
  such a task starts in Plan; a condition that silently does not match would be a step left out in silence.
- `base` is the name of each repository's default branch: the one set in the project, else the one GitHub
  gives. When GitHub does not give it, the start is refused as `unreadable`.
- `fast_path` is what the board decided: the runner then gives no action of Plan.
- The column is not in it, since it changes while a task runs: a step's column is `actions[].column`.

The task's `digest` is the SHA-256 of the bundle's bytes followed by the context's. `start` makes it differ
between two starts, so a new start never meets the journal of an old one.

## Formats

A task keeps its bundle for its whole life, and its pod may be replaced by one with a newer image. So:

- A later commit may write a new `format`. It MUST still read every earlier bundle format, context format and
  journal of its major version, both in Rust (daemon) and in the runner, with the behaviour they had.
- `tests/bundles/<format>/` holds examples of each format with a journal in progress. They are written once and
  never changed. One test in the framework and one in `micold-core` read each number from 1 to the current one
  and fail when a folder is missing; the runner's test goes on from the journal to the end.
- When a new major version comes, the program of the old one stays in this repository in a folder of its own, and the
  images hold both, each in its own folder of the seed layout, for as long as a task may hold a bundle of the old
  one. The daemon takes the runner by the bundle's `framework`. The current program's folder is
  `micold-flow/<daemon's own version>`. The old program's `plugin.json` keeps the version of the last release that
  wrote its format, release-please no longer raises it, and that version names its folder. The bundle's `release`
  never names a folder.
- A daemon older than the bundle's format refuses the start and names both versions.

The Rust side is pinned by a test over the examples of the framework
(`flow/tests/bundles/<format>/`); the framework's own tests write the examples of the current
format.
