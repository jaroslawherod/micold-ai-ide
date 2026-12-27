# Contract: `micold-flow combine --json`

Between the program and Rust. `format` is 1; Rust refuses another number as *could not be checked*.

Correct files, exit 0:

```json
{
  "format": 1,
  "framework": "1.0.0",
  "commit": "…",
  "preset": "light",
  "worker_prompt": { "form": "none | addition | replacement", "text": "…" },
  "index": "Markdown: the actions, their steps, and how to ask for the next one",
  "actions": [
    { "action": "check", "column": "implement", "skipped": null,
      "steps": [ { "id": "check/1", "name": "make test", "kind": "command", "layer": "project",
                   "runs": "process", "when": { "paths": [], "labels": [], "flow": null },
                   "minutes": 20, "digest": "sha256:…" } ] }
  ],
  "agents": { "flow-review": { "description": "…", "prompt": "…", "model": "…", "effort": "…",
                               "tools": [], "skills": [], "mcpServers": [] } },
  "mcp": { "flow_tracker": { } },
  "files": { "steps/review/rubric.md": { "text": "…", "executable": false } },
  "warnings": []
}
```

`agents` is given to `--agents` as it is and `mcp` to `--mcp-config`. `files` is the frozen folder and includes
`.claude-plugin/plugin.json` (name `task-flow`), `skills/<name>/` and `flow.json` (the `actions`, for the
runner). A file that is not UTF-8 has `base64` in place of `text`. Every path is relative and has no `..`; Rust
checks that again before it writes.

For a replacing `worker.md`, `actions` holds only `hand-off`.

Mistakes, exit 1: `{ "format": 1, "mistakes": [ { "file": "…", "line": 7, "where": "review", "reason": "…" } ] }`.

Any other exit code, no JSON, or the time limit: the start is refused as `unreadable` with `check_failed`.

The Rust side is pinned by a test over the examples of the framework (`packaging/micold-flow/tests/bundles/`),
and the framework's own tests write the same examples.
