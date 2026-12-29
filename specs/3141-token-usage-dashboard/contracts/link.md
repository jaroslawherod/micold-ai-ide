# Contract: daemon to orchestrator

Protocol 139 → 140, `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. Two capabilities in `crates/micold-core/src/coordination/work_order.rs`: the orchestrator lists `token-use/1` in its verdict (`ORCHESTRATOR_CAPABILITIES`), a daemon announces `token-use-drain/1`. Neither side sends a message to one that does not know it.

## `ClientMsg::TokenUse { batch }`, pushed on the link

JSON control frame on the backup queue of `write_out`, at most 100 requests and 200 KB. As `CoordinatorAreaBundle`: only on the link, refused by a daemon.

```rust
pub struct UseBatch {
  pub n: u64,                    // counts up on this link; the answer names it
  pub sent_at: i64,              // the daemon's clock, Unix ms
  pub session: String, pub terminal: bool,
  pub project: Option<String>,   // identity, as the daemon lists it
  pub requests: Vec<UseRecord>, pub entries: Vec<(EntryKind, Entry)>,
  pub at_least: bool,                   // analysis.md §5; a batch may hold nothing but its change
  pub incomplete: Option<Incomplete>,   // Unreadable | OtherCli
}
pub struct UseRecord {
  pub id: String, pub at: i64,
  pub opener: Opener, pub turn_at: i64,
  pub starts_turn: bool,         // the first main request of its turn: the turn counts once, with it
  pub subagent: bool, pub model: String, pub effort: Option<String>,
  pub kinds: Kinds, pub excess: Kinds,       // excess is part of kinds
  pub context: u64,                          // T(i), for the peak
  pub sources: Vec<(Owner, Kinds)>,          // sum = kinds, exactly
  pub startup: Vec<(Owner, u64)>, pub used: Vec<Owner>,
  pub tools: Vec<(String, ToolUse)>, pub savings: Vec<Saving>,   // a saving has began_at
}
```

Answer `DaemonMsg::TokenUseStored { n, stored: bool }`. The daemon sends the next batch only after it. `stored: false`, no answer in 30 s or a new link: the same batch again at the next look (10 s). After `true` it raises `stored` in its file.
A session of another CLI sends one batch without requests, `incomplete: OtherCli`.

## Storing: one transaction for each batch, in one writer task

1. `offset = received − sent_at`; under 2,000 ms it is 0. `received` is `board::wall_ms()` when the batch arrives, the clock of `at_ms`: never the link's `wall_secs()`, which has only seconds. All times of the batch get it.
2. Who the session is: a unit's (`units.session_id`: task, project, `handed_by`), a coordinator's (`coordinator_runtime.session_id`, or the row that is there), else the batch's project. A session on a worker's daemon (`worker_pods.instance`) whose unit is not linked to it yet: `stored: false` for up to 60 s from its first batch, then as one without a task.
   What the session row says first stays.
3. `INSERT INTO token_use_requests … ON CONFLICT DO NOTHING`; only records whose row is new go on. If their sources do not sum to `kinds`, the difference goes to `NotExplained`, or the record's sources are scaled by `split`, and a warning is logged: the total holds.
4. Each new record is added to the `DayUse` of its day: cell (part, model, effort), sources, tools, …; its `turns` on the day and in the part of `turn_at`; each saving on the day of its `began_at`.
5. Entries go to the day of `began_at`, except those whose `request_id` is stored for another session.
6. Limits, write, session row (`first_at`, `last_at`, `at_least`, `incomplete`), commit. Then the change `token_use` goes to the clients.

A failed transaction answers `stored: false`. PostgreSQL reads the day rows `FOR UPDATE`; SQLite has the one writer.

### The part of a task's request at time `t`

The last row of `board_moves` of the task with `at_ms ≤ t`, by `seq`:

| `to_phase` | `cause` | Part |
|---|---|---|
| none yet, `todo`, `done`, `failed`, `cancelled` | any | Other |
| `plan` | any | Plan |
| `ci` | any | CI |
| `review_ship` | any | Review and ship |
| `implement` | `checks_failed` | CI fixes, round = number of such moves up to `t` |
| `implement` | `changes_requested` | Review changes |
| `implement` | `conflict`, `behind` | Conflict fixes |
| `implement` | any other | Implementation |

A turn's part is the part at `turn_at`. **Example**: moves (Plan, started, 0), (Implement, planned, 100), (Ci, reported, 200), (Implement, checks_failed, 300), (Ci, reported, 400): requests at 50, 100, 199, 200, 350, 400 are Plan, Implementation, Implementation, CI, CI fixes 1, CI.

### The part of a coordinator's request

By `opener`: `Start`, `User`, `Unknown` as they are, `Runtime` *Other events*. `Pointer`: of the messages with this `coordinator_id`, `to_session` null, `created_at ≤ turn_at` and not yet acknowledged, answered, dismissed or left by their asker at `turn_at` (seconds; a time equal to `turn_at` is not before it), the first that fits: a `question`: *Worker questions*;
a `done`: *Worker reports*; an `event` of type `returned`, `ci_failed` or `review_changes`: *Returned work*; else *Other events*.

## `ClientMsg::TokenUseDrain { req }`

On the orchestrator's own conversation (`ORCHESTRATOR_ONLY` in `routing.rs`), as `CheckUnsavedWork`. The daemon first waits for the session stops and starts under way (the orchestrator sends `SessionStop` for each running session before this, and the stop closes the turn once the processes have ended), then treats every turn without a running process as closed, sends what is left, waits for the answers and answers `OperationResult::TokenUseDrained { left: u32 }`. Limit 30 s in all.

The orchestrator calls it, in one place `drain(daemon)`, before the instance is deleted: `WorkerPods::remove` (release, discard, an orphan, a failed start), `CoordinatorHooks` before `release_row` of a coordinator that is removed, and the removal of a provisioned daemon in `fleet/provisioning/service.rs`. Sessions are ended before it. At most once for an instance in one
process. Not linked, no capability, `left > 0` or the time over: its sessions get `incomplete = 'lost'` with `last_at`, unless all of them were confirmed whole.
