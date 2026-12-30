# Contract: `[session.coordinator_auto_compact]`

```toml
[session.coordinator_auto_compact]
mode = "on"              # "on" (the default), "default" (the CLI's own) or "off"
window_tokens = 180000   # with "on" only; at least 100000; this is the default
```

`[session]` is live: an edit is in force within 5 seconds and reaches a coordinator at its next start or resume.

## Refusals

Rule `V21`, at `session.coordinator_auto_compact`. The configuration is refused whole, as for every rule.

| Value | Message |
|---|---|
| `mode = "maybe"` | `session.coordinator_auto_compact`: auto-compact mode must be `default`, `on` or `off`, not `maybe` |
| `window_tokens = 99999` | `session.coordinator_auto_compact`: `window_tokens` must be a whole number of at least 100000, not 99999 |
| `mode = "off"`, `window_tokens = 200000` | `session.coordinator_auto_compact`: a threshold applies to `on` only |
| `threshold_pct = 70`, or a value of the wrong type | the unknown-key and type errors that every table has |

The messages of `[session.worker_auto_compact]` do not change.

## What the CLI is started with

| CLI | `on` | `off` | `default` |
|---|---|---|---|
| Claude Code | `CLAUDE_CODE_AUTO_COMPACT_WINDOW=<window_tokens>` | `DISABLE_AUTO_COMPACT=1` | nothing |
| Codex, Copilot, Pi, OpenCode | nothing | nothing | nothing |

Nothing is added in any mode when the session's environment already has one of `CLAUDE_CODE_AUTO_COMPACT_WINDOW`,
`CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`, `DISABLE_AUTO_COMPACT` or `DISABLE_COMPACT`, whatever its value.
