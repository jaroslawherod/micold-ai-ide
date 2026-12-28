# Implementation Plan: A worker's unreported pull request is monitored, and the worker is told to report it

**Branch**: `task-e2e67d1e` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2900-attach-unreported-pr/spec.md`

## Summary

At the moment `UnitSupervisor::spell` would store the idle notice for a task in IMPLEMENT without a reported open pull request, it starts one background lookup instead and holds the notice back. The lookup lists the pull requests of the task's branch in each repository, links them with a mark, `only_monitored`, that the board does not read, and sends the worker one `unreported_pr` event for each ready one. The notice then goes out by the rules of today: at once when nothing was sent, or 30 s after the event when the worker still does nothing. `report_pr` stays the only way on. One milestone, one PR.

## Technical Context

**Language/Version**: Rust (workspace toolchain)

**Primary Dependencies**: existing only: `micold_core::review::pull_request` (list query), `micold_daemon::trackers::github_http::HttpGh`, `sqlx`, `tokio`

**Storage**: the orchestrator's store (SQLite and PostgreSQL): migration 0043, one column on `pr_monitor_units`

**Testing**: `cargo test`: unit tests in the crates, store tests on both dialects, and an end-to-end test with a real orchestrator, daemon and sockets against `micold_e2e::trackers::fake_github`

**Target Platform**: Linux pods

**Project Type**: orchestrator service; no client change

**Constraints**: the idle notice at most 30 s later than today when nothing was sent (FR-009); no lookup on the thread that reads a daemon's messages (FR-013); read-only GitHub access (FR-014)

**Scale/Scope**: one GraphQL request per repository of the task per unfinished turn end

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS: each design part has a failing test first; the end-to-end test drives the real path over real sockets |
| II. Multi-Session | PASS: lookup state is kept per unit, in its supervisor row |
| III. Worktree Integration | PASS: no git or worktree operation |
| IV. Kubernetes Runtime, User-Owned Data | PASS: no new runtime; state in the orchestrator's store; GitHub is read with the project's configured token |
| V. TypeScript Client, Rust Core | PASS: Rust only; no API type changes |
| VI. Linux Daemons, Web Reach | PASS: no browser-specific code; the client is unchanged |
| VII. Documentation | PASS: `docs/user-guide/agent-tools.md` in the same PR (FR-015) |
| VIII. Reusable UI | PASS: no UI |
| IX. Standard, Domain-Named Layout | PASS: domain `coordination`. Rule 1: the lookup is a use case in `operations/`. Rule 2: it takes the stores and functions it uses. Rule 3: its course is a step function in `micold-core`. Rule 4: only `runtime.rs` wires. Rule 5: no new trait. The checks in `spell` before the lookup predate the principle and are extended where they are |

Same result after the design. No violation, so no Complexity Tracking.

## Design

Decisions and rejected alternatives: [research.md](research.md). State and rules: [data-model.md](data-model.md). What agents see: [contracts/agent-tools.md](contracts/agent-tools.md).

### 1. The newest open pull request of a branch (core)

`crates/micold-core/src/review/pull_request.rs`: new `newest_open(list, branch) -> Option<&BranchPullRequest>`, the first of a `parse_list` answer (newest first) that is `Open` or `Draft` and whose `head_branch` is `branch`. `parse_list` already drops forks and the default branch. `list_args` and `read_list_outcome` are used as they are.

### 2. The mark on a link (store)

- Migration `0043_only_monitored_links.sql` in `migrations/sqlite` and `migrations/postgres`, with the seed fixtures `v0043.sql` of both dialects.
- `pr_monitors_store.rs`: `Link` gets `only_monitored`. The insert of the link in `SqlPrStore::register` clears the mark of a marked link and gives it the new `linked_seq` (`ON CONFLICT … DO UPDATE … WHERE only_monitored = 1`); an unmarked one stays as it is. A new `monitor_only` shares the transaction and inserts a marked link, and changes none. So `report_pr`, `watch_pr` and `report_done` need no change (FR-012).
- `board_store.rs`: the query that fills `Facts::prs` leaves marked links out. The phases, the merge gate and the reports read only that, so a marked one moves nothing, blocks nothing and is never merged or made ready (FR-003), also when the task had a report before.
- `pr_watch::readiness` leaves marked links out, so `ready_to_close` is as today. `monitor_value`, `pr_row` and `mark_children` show them (`get_pr`, `list_prs`).

### 3. When to look (core step, supervisor)

New `crates/micold-core/src/coordination/turn_lookup.rs`, a pure step function beside `unit_ladder` ([data-model.md](data-model.md)). It holds the 25 s limit (`LOOKUP_SECS`) and reads no clock.

| Observation | Effect |
|---|---|
| `Due`: the idle notice is due, with the spell's key and whether the task awaits a report | `LookUp`, `Hold` or `Tell` |
| `Found`: the job has pull requests, and whether the unit is still fit | `Go` or `Drop` |
| `Ended`: the job is over | none |

`crates/micold-orchestrator/src/coordination/unit_supervision.rs` keeps the state in the unit's row and carries the effects out:

- `About` gets `awaits_report`, filled by `queue::about` from a new `Loaded::awaits_report(task)`: `wants_session` holds, the phase is IMPLEMENT, and no pull request in its `Facts::prs` is open. `wants_session` already excludes hold, pause, a pending move and a lost worker; `spell` has checked for an open question before.
- `Telling` gets `look_up: &dyn Fn(&StoredUnit, &str)`, which starts the lookup of a spell and returns at once.
- In `spell`, after every check of today and only for the idle event, the step gets `Due`. `LookUp` calls `look_up` and tells nothing, `Hold` tells nothing, `Tell` goes on as today. The check of today that nothing was sent to the worker for 30 s comes before it, so after a reminder the notice waits for the worker (FR-010) without a new rule.
- `lookup_found` and `lookup_ended` pass the job's observations. The unit is fit when its row is not parked, is in no turn (`works`) and its `spell_seen` is the job's key: a session that works, runs a background agent, stands at a prompt, was cut off or ended another turn since is not.

A turn end that an earlier process already told of returns before the lookup, as today.

### 4. The lookup (use case)

New `crates/micold-orchestrator/src/coordination/operations/monitor_unreported.rs`. It takes the stores, the repository source and the runner that it uses, as `pr_watch::refresh` does.

1. Resolve each repository of the unit (`unit_labels`) with `pr_watch::source_in`. Ask all of them at once, each request with a 20 s limit, for the branch `unit.record.worktree`. A missing token or a failed read is logged with the task, repository and `ReadingFailure`, never the token, and the other repositories go on.
2. Take `newest_open` of each. None: end.
3. Check from the stores that the conditions still hold: the unit runs and is not parked, `awaits_report` holds, it asks nothing, and nothing was sent to its session since the lookup began. Then observe `Found`. On a failed check or `Drop`: end, nothing stored.
4. `monitor_only` for each, wake the poller, announce the change. One of another coordinator (`Elsewhere`) is left out from here on.
5. For each ready one without a message under `<unit>:unreported:<repository>#<number>`: store the `unreported_pr` event for the worker's session with `store_event_for` and park its pointer in the outbox, which types it and so wakes the worker. For one whose message exists, park what `messages::pointer_again` returns: the pointer it still lacks when making it failed, and nothing once one is outstanding or the message was acknowledged. A failure is logged; the next unfinished turn end tries again.

The use case never calls the report, the board's writes or the merge gate.

**What bounds the wake-ups**: one event per unit and pull request, for good. A worker that ignores it ends its next turn, the lookup finds the same pull request, nothing is sent, and the coordinator gets the idle notice. One that does not even wake up gets the coordinator told 30 s after the event, for the same turn end.

`Shared::observe_unit` (`platform/runtime.rs`) starts the lookup through a small starter function, which takes the repository source and runner, uses `spawn_blocking` and returns at once; its `unit_supervision` becomes an `Arc` so that the job can hold it. A guard observes `Ended` when the job returns, early or not, or panics, so the notice is never lost.

### 5. The fake GitHub

`crates/micold-e2e/src/trackers/fake_github.rs`: `POST /__pr` takes an optional `branch` (and `fork`). The `p0: pullRequests` answer holds the scripted pull requests of the asked repository and branch, and today's fixed one when none is scripted for it.

### 6. User guide

`docs/user-guide/agent-tools.md`: the paragraph on `report_pr` and phases (with the new `unreported_pr` event), the `worker_idle` row and the PR tools section, as in [contracts/agent-tools.md](contracts/agent-tools.md).

## Requirement map and test strategy

| Requirement | Design | Tested by |
|---|---|---|
| FR-001, FR-007 | 3 | core unit tests of the step; supervisor unit tests (when `look_up` is called); `Loaded::awaits_report` store tests: PLAN, hold, pause, reported open PR, only-monitored PR, closed PR |
| FR-002 | 2, 4 | service tests; end to end: `get_pr` answers |
| FR-003 | 2 | store test on both dialects (a marked link moves, blocks and merges nothing, also after an earlier report); end to end: IMPLEMENT stays with green checks in a project without approval |
| FR-004, FR-005 | 4 | service tests: ready once, a second turn end, a new head and a new process send nothing, a draft nothing, a draft made ready once; end to end |
| FR-006 | 3 | core unit test: one `LookUp` per spell, a new spell looks again; end to end counts list requests |
| FR-008 | 1, 4 | core unit test (fork, default branch, other head, closed, merged, newest); service test for another coordinator |
| FR-009, FR-010 | 3, 4 | core unit tests: `Tell` after `Ended` and after 25 s; supervisor unit tests: the notice after `Ended`, and only 30 s after a message to the worker; service test: no token, failing GitHub |
| FR-011 | 3, 4 | core unit tests of `Found` (other spell, not fit, too late); service tests with a hold, a report and a question that arrive during the lookup |
| FR-012 | 2 | store test: `register` clears the mark with a new `linked_seq`; end to end: the report moves the task to CI |
| FR-013 | 4 | test of the starter function in `runtime.rs`: it returns while the scripted runner still blocks |
| FR-014 | 4 | end to end: the fake GitHub saw no write |
| FR-015 | 6 | docs checks in CI; review |

The service tests inject the repository source and the runner as `poll_once` does. The end-to-end test is `crates/micold-orchestrator/tests/unreported_pr.rs`, its own target like `bounce_limit.rs` because it sets process-wide variables, with its `[[test]]` entry in `Cargo.toml` (`autotests = false`). It waits out the real 30 s, so its cases run at the same time. No Kubernetes, visual or browser test: nothing there changes.

## Project Structure

```text
specs/2900-attach-unreported-pr/   plan.md research.md data-model.md quickstart.md contracts/agent-tools.md
crates/micold-core/src/review/pull_request.rs                     newest_open
crates/micold-core/src/coordination/turn_lookup.rs                new: the lookup's step function
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0043_only_monitored_links.sql    new
├── src/coordination/operations/monitor_unreported.rs             new: one lookup and its reminders
├── src/coordination/{unit_supervision,queue,board_store}.rs      when to look, awaits_report, facts
├── src/coordination/{pr_monitors_store,pr_watch}.rs              the mark
├── src/platform/runtime.rs                                       starts the job
└── tests/unreported_pr.rs, tests/orchestrator/{pr_monitors,board}.rs, tests/fixtures/orchestrator/*/v0043.sql
crates/micold-e2e/src/trackers/fake_github.rs                     scripted branch
docs/user-guide/agent-tools.md
```

**Structure Decision**: the existing coordination domain of `micold-orchestrator`; one new use case, one new core module, no new crate.
