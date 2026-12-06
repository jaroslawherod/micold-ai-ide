# Data model

## SessionKind (existing, persisted)
`Terminal | Structured`. A record with no kind restores as `Terminal` (unchanged).

## New-session kind resolution (`resolve_new_kind`)

| CLI \ `structured` | omitted | `false` | `true` |
|---|---|---|---|
| Claude Code | Structured (mode Auto, fallback per #2206) | Terminal | Structured (mode Auto, fallback per #2206) |
| other AI CLI | Terminal | Terminal | refused (KindRefusal) |
| plain shell | Terminal | Terminal | refused `not_structured` |

Applies only on create; restore/resume/restart read the record. No shared state.
