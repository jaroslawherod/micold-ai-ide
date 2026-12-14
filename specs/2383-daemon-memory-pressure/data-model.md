# Data model: daemon memory pressure (#2383)

## MemorySnapshot (`micold-core/src/memory.rs`, new; wire and client type)

| Field | Type | Meaning |
|---|---|---|
| `limit_mib` | u64 | effective limit (D1) |
| `current_mib` | u64 | `memory.current` |
| `reclaimable_mib` | u64 | `inactive_file` |
| `available_mib` | u64 | limit - current + reclaimable, floor 0 |
| `percent_used` | u8 | `current / limit`, rounded down, 0 to 100 |
| `events` | `MemoryEvents { oom, oom_kill, max, high }` | cumulative counters |
| `taken_at` | unix seconds | |

Unavailable is `Option<MemorySnapshot>::None` on the wire, never a snapshot of zeros (FR-014). The
banner shows when `percent_used > 85` (FR-013: "exceeds"; 85 exactly shows none). Pure functions:
`read(root: &Path) -> Result<MemorySnapshot, MemoryError>`, `deltas(prev, next) -> MemoryEvents`,
`threshold_mib(limit)`, `cap(limit, reserve, per_unit)`, `jobs(limit, reserve, per_job, nproc)`.
`MemoryError` names the file (fail-closed reads).

## RunRecord (fields added to `StoredSession`, `micold-core/src/store.rs`)

| Field | Type | Default | Meaning |
|---|---|---|---|
| `was_running` | bool | false | set when the daemon starts the session's process, cleared by a user stop and a clean exit of the process; survives a kill and a daemon-initiated shutdown (upgrade, `systemctl restart`), so a planned restart resumes too; a planner test and a daemon test cover it |
| `resume_attempts` | u8 | 0 | startup-resume counter, rules in research D7 |
| `lost_to_oom` | bool | false | set at startup when `oom_kill` rose (D10); cleared by dismiss or a normal end |

All three use `#[serde(default)]`, so a record written by an older daemon loads (schema version
unchanged). `was_running` and `resume_attempts` are written on the transition, not on every sample.

## SessionLifecycle

Adds `WaitingForMemory` (not persisted, like the rest of the lifecycle). Transitions: startup sweep
queues a session it may not start yet `InterruptedResumable -> WaitingForMemory`; when the
throttle admits it `WaitingForMemory -> Starting`; a user start, stop or dismiss leaves it. A
`WaitingForMemory` session is not `is_live`. The client maps it to a "waiting for memory" badge.

## Resume plan (not stored)

`plan_resume(sessions: &[StoredSession], snapshot: Option<&MemorySnapshot>, oom_lost: bool, max_attempts: u8) -> ResumePlan`
with `ResumePlan { start_now: Vec<SessionId>, wait: Vec<SessionId>, give_up: Vec<SessionId> }`.
Pure, deterministic order (oldest `was_running` first by session id).
