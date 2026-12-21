# Data model: Web client worktree runs

No stored or wire entity is added. Both entities below are derived in the client from `Snapshot`.

## Run (derived, per session)

| Field | Source | Notes |
|---|---|---|
| `session` | `Session` | id, kind (`structured`/`terminal`), state, `effort?`, `displayName?` |
| `name` | `sessionLabel(session, t)` | same fallback as the sidebar |
| `daemon` | `Project.daemonId` of the session's location | needed to end it |
| `available` | `daemon.status !== "offline" && session.reachable !== false` | FR-006 |
| `running` | state in {`working`,`waiting`} | exhaustive switch with `assertNever` |
| `isError` | `state === "error"` | rendered distinct from idle and stopped (icon plus text, not colour alone) |

## WorktreeRuns (derived, per location)

| Field | Rule |
|---|---|
| `running: Run[]` | runs with `running`, ordered by Overview urgency (`triageGroup` rank, with `open` passed as `undefined`), then snapshot order |
| `notRunning: Run[]` | the rest, same order |
| `parallelCount: number` | count of `running` runs that are `available`; the badge shows when `>= 2` |

Invariant (SC-004): every session of the location is in exactly one of the two arrays.

## State transitions

A `session-state` change in the feed replaces the session in the snapshot; `worktreeRuns` is
recomputed from the new snapshot, so the run moves between arrays with no local state. A removed
session drops out of both arrays; an open end dialog for it closes without error.

## HomeView (existing, extended)

`HomeView` gains `runs?: LocationId`. At most one of `session`, `changes`, `runs` is set; `file`
applies to `changes` only; `drawer` unchanged. The parent of a `runs` view is the list.
