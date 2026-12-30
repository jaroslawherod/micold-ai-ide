# Data model: auto-compact threshold for coordinator sessions

In `crates/micold-core/src/sessions/auto_compact.rs`, but for the coordinator's table. Nothing is stored and nothing crosses the wire.

| Type | State | Content |
|---|---|---|
| `AutoCompact` | changed | `Default`, `Off`, `On { threshold: Option<Threshold> }` (was `On { threshold_pct: Option<u8> }`) |
| `Threshold` | new | `Pct(u8)`, 1 to 95; `Tokens(u64)`, at least 100,000 |
| `AutoCompactError` | changed | plus `WindowTokens(i64)`: below 100,000 |
| `AutoCompactConfig` | unchanged | the workers' table: `mode`, `threshold_pct` |
| `CoordinatorAutoCompactConfig` | new | the coordinator's table: `mode: Option<String>`, `window_tokens: Option<i64>`, `deny_unknown_fields`. The struct is in `platform/daemon_config/mod.rs`, its `setting()` in `auto_compact.rs` (research R6) |

Constants: `MIN_WINDOW_TOKENS = 100_000`, `COORDINATOR_WINDOW_TOKENS = 180_000`.

`Session` in `platform/daemon_config/mod.rs` gets `coordinator_auto_compact: CoordinatorAutoCompactConfig`.

## What the coordinator's table means

| `mode` | `window_tokens` | Setting |
|---|---|---|
| absent or `on` | absent | `On`, `Tokens(180000)` |
| absent or `on` | 100,000 or more | `On`, `Tokens(n)` |
| absent or `on` | less, zero or negative | refused, `WindowTokens` |
| `default` | absent | `Default` |
| `off` | absent | `Off` |
| `default`, `off` | any valid number | refused, `ThresholdWithoutOn` |
| anything else | absent or a valid number | refused, `Mode` |

For the workers' table a missing mode stays `Default`, and `on` without a threshold stays `On { threshold: None }`, which adds nothing.

## Which setting a launch gets

| `role_of_launch` | `cwd` is a task's worktree | Start | Respawn after a crash |
|---|---|---|---|
| `Coordinator` | either | the coordinator's, `apply_unless_set` | the same |
| any other | yes | the workers', `apply` (as today) | nothing (as today) |
| any other | no | nothing (as today) | nothing (as today) |
