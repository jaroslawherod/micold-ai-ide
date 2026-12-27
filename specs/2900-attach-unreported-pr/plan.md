# Implementation Plan: A worker's open pull request is attached to its task

**Branch**: `task-e2e67d1e` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2900-attach-unreported-pr/spec.md`

## Summary

At the moment `UnitSupervisor::spell` would store the idle notice for a task in IMPLEMENT without an open reported pull request, it starts one background lookup instead and holds the notice back. The lookup lists the pull requests of the task's branch in each repository. They are linked with a mark, `only_monitored`, that the board does not read. When all are ready, the marks are cleared and the report is counted by the use case that `report_pr` uses. When nothing was attached, or after 25 s, the notice goes out as today. One milestone, one PR.

## Technical Context

**Language/Version**: Rust (workspace toolchain)

**Primary Dependencies**: existing only: `micold_core::review::pull_request` (list query), `micold_daemon::trackers::github_http::HttpGh`, `sqlx`, `tokio`

**Storage**: the orchestrator's store (SQLite and PostgreSQL): migration 0042, one column on `pr_monitor_units`

**Testing**: `cargo test`: unit tests in the crates, store tests on both dialects, and an end-to-end test with a real orchestrator, daemon and sockets against `micold_e2e::trackers::fake_github`

**Target Platform**: Linux pods

**Project Type**: orchestrator service; no client change

**Constraints**: the idle notice at most 30 s later than today (FR-007); no lookup on the thread that reads a daemon's messages (FR-010); read-only GitHub access (FR-011)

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
| VII. Documentation | PASS: `docs/user-guide/agent-tools.md` in the same PR (FR-012) |
| VIII. Reusable UI | PASS: no UI |
| IX. Standard, Domain-Named Layout | PASS: domain `coordination`. Rule 1: the attachment and the shared report are use cases in `operations/`, and the tools and the supervisor's loop call them. Rule 2: they take the stores and functions they use. Rule 3: the lookup's course is a step function in `micold-core`. Rule 4: only `runtime.rs` wires. Rule 5: no new trait. The checks in `spell` before the lookup predate the principle and are extended where they are |

Same result after the design. No violation, so no Complexity Tracking.

## Design

Decisions and rejected alternatives: [research.md](research.md). State and rules: [data-model.md](data-model.md). What agents see: [contracts/agent-tools.md](contracts/agent-tools.md).

### 1. The newest open pull request of a branch (core)

`crates/micold-core/src/review/pull_request.rs`: new `newest_open(list, branch) -> Option<&BranchPullRequest>`, the first of a `parse_list` answer (newest first) that is `Open` or `Draft` and whose `head_branch` is `branch`. `parse_list` already drops forks and the default branch. `list_args` and `read_list_outcome` are used as they are.

### 2. The mark on a link (store)

- Migration `0042_only_monitored_links.sql` in `migrations/sqlite` and `migrations/postgres`, with the seed fixtures `v0042.sql` of both dialects.
- `pr_monitors_store.rs`: `Link` gets `only_monitored`. `SqlPrStore::register` keeps its meaning, a report, and now also clears the mark and gives the link a new `linked_seq`. A new `monitor_only` shares its transaction, sets the mark on a new link and never on an existing one. `set_only_monitored(unit, monitors, bool)` clears or sets the mark of links and returns those it changed; clearing also gives a new `linked_seq`; the lookup sets it again only on links it cleared itself.
- `board_store.rs`: the query that fills `Facts::prs` leaves marked links out. So a marked one moves nothing, blocks nothing, is no evidence and is never merged (FR-002a), also when the task had a report before.
- `pr_watch::readiness` leaves marked links out, so `ready_to_close` is as today. `monitor_value`, `pr_row` and `mark_children` show them (`get_pr`, `list_prs`).

### 3. When to look (core step, supervisor)

New `crates/micold-core/src/coordination/turn_lookup.rs`, a pure step function beside `unit_ladder`: the state of one unit's lookup and an observation in, the new state and an effect out ([data-model.md](data-model.md)). It holds the 25 s limit (`LOOKUP_SECS`) and reads no clock.

| Observation | Effect |
|---|---|
| `Due`: the idle notice is due, with the spell's key and whether the task awaits a report | `LookUp`, `Hold` or `Tell` |
| `Found`: the job has pull requests, and whether the unit is still fit | `Go` or `Drop` |
| `Attach`: the job is ready to count them as reported, and whether the unit is still fit | `Go` or `Drop` |
| `Ended`: the job is over, attached or not | none |

`crates/micold-orchestrator/src/coordination/unit_supervision.rs` keeps the state in the unit's row and carries the effects out:

- `About` gets `awaits_report`, filled by `queue::about` from a new `Loaded::awaits_report(task)`: `wants_session` holds, the phase is IMPLEMENT, no question is open, and no pull request in its `Facts::prs` is open. `wants_session` already excludes hold, pause, a pending move and a lost worker.
- `Telling` gets `look_up: &dyn Fn(&StoredUnit, &str)`, which starts the lookup of a spell and returns at once.
- In `spell`, after every check of today and only for the idle event, the step gets `Due`. `LookUp` calls `look_up` and tells nothing, `Hold` tells nothing, `Tell` goes on as today.
- `lookup_found`, `lookup_attaches` and `lookup_ended` pass the job's observations. The unit is fit when it is not parked and the latest observation of its session gave the spell of the job (`Spell::of`): a session that works, stands at a prompt, runs a background agent, or ended another turn since gives none or another one. The row records that of every observation. After an attachment the spell counts as told.

A turn end that an earlier process already told of returns before the lookup, as today.

### 4. The lookup and the attachment (use cases)

Two new files in `crates/micold-orchestrator/src/coordination/operations/`. They take the stores, the repository source and the runner that they use, as `pr_watch::refresh` does.

**`report_pull_requests.rs`**: the pull requests of a unit are reported now. It takes over `pr_watch::reported_fresh` and the wake of the poller and the announcement that each caller repeats today. `serve_prs` (`report_pr`, `watch_pr` with a task), `serve_messages` (`report_done`) and the lookup call it; the entry points keep only parsing, delivery and the answer, and `serve_prs` keeps the wake and the announcement for a registration without a task. Order: take the time of the report; when something brought the task back before, read GitHub (`refresh`); count the report on the board. For the lookup, the links' marks are cleared between the last two, after its `Attach` observation got `Go`; when the board then refuses or fails, the marks are set again.

**`attach_unreported.rs`**: one lookup.

1. Resolve each repository of the unit (`unit_labels`) with `pr_watch::source_in`. Ask all of them at once, each request with a 20 s limit, for the branch `unit.record.worktree`. A missing token or a failed read is logged with the task, repository and `ReadingFailure`, never the token, and the other repositories go on.
2. Take `newest_open` of each and drop those that another coordinator monitors. None left: end.
3. Check from the stores that the conditions still hold: the unit runs and is not parked, `awaits_report` holds, and nothing was sent to its session since the lookup began. Then observe `Found`. On a failed check or `Drop`: end, nothing stored.
4. `monitor_only` for all, wake the poller, announce the change. One is a draft: end as not attached.
5. All ready: `report_pull_requests`, with the checks of step 3 and the observation `Attach` just before the marks are cleared. On a failed check or `Drop` the pull requests stay only monitored, and the next unfinished turn end tries again. The same holds after a refusal (`checks_still_failed`) or an error, which is logged.

So no pull request counts as reported before the board has the report, and no GitHub read happens while the notice is held without a limit ([research.md](research.md) R3, R8).

`Shared::observe_unit` (`platform/runtime.rs`) starts the lookup with `spawn_blocking`; its `unit_supervision` becomes an `Arc` so that the job can hold it. The start-up code only wires: it passes the pointers to the outbox. A guard ends the lookup as not attached when the job returns early or panics, so the notice is never lost.

### 5. The fake GitHub

`crates/micold-e2e/src/trackers/fake_github.rs`: `POST /__pr` takes an optional `branch` (and `fork`). The `p0: pullRequests` answer holds the scripted pull requests of the asked repository and branch, and today's fixed one when none is scripted for it.

### 6. User guide

`docs/user-guide/agent-tools.md`: the paragraph on `report_pr` and phases, the `worker_idle` row and the PR tools section, as in [contracts/agent-tools.md](contracts/agent-tools.md).

## Requirement map and test strategy

| Requirement | Design | Tested by |
|---|---|---|
| FR-001, FR-005 | 3 | core unit tests of the step; supervisor unit tests (when `look_up` is called); `Loaded::awaits_report` store tests: PLAN, hold, pause, question, reported open PR, only-monitored PR, closed PR |
| FR-002, FR-003 | 4 | end to end: phase CI, free slot, `get_pr`, `returned` after a red check, no message to the worker; store test for no room in CI |
| FR-002a | 2, 4 | store test on both dialects (a marked link moves and blocks nothing, also after an earlier report); end to end: a draft stays, then ready is attached |
| FR-004 | 3, 4 | core unit test: one `LookUp` per spell, a new spell looks again; service test: the report fails after the pull request was linked, and the next turn end attaches it; end to end counts list requests |
| FR-006 | 1, 4 | core unit test (fork, default branch, other head, closed, merged, newest); service test for another coordinator |
| FR-007, FR-008 | 3, 4 | core unit tests: `Tell` after `Ended` and after 25 s, `Drop` for a result that comes later; supervisor unit test: no notice when attached; service test: no token, failing GitHub |
| FR-009 | 3, 4 | core unit tests of `Found` and `Attach` (other spell, not fit, too late); service tests with a hold, a report and a question that arrive during the lookup; one monitor after a report at the same time |
| FR-010 | 4 | service test: `observe_unit` returns while the scripted runner still blocks |
| FR-011 | 4 | end to end: the fake GitHub saw no write |
| FR-012 | 6 | docs checks in CI; review |

The service tests inject the repository source and the runner as `poll_once` does. The end-to-end test is `crates/micold-orchestrator/tests/unreported_pr.rs`, its own target like `bounce_limit.rs` because it sets process-wide variables, with its `[[test]]` entry in `Cargo.toml` (`autotests = false`). It waits out the real 30 s, so its cases run at the same time. No Kubernetes, visual or browser test: nothing there changes.

## Project Structure

```text
specs/2900-attach-unreported-pr/   plan.md research.md data-model.md quickstart.md contracts/agent-tools.md
crates/micold-core/src/review/pull_request.rs                     newest_open
crates/micold-core/src/coordination/turn_lookup.rs                new: the lookup's step function
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0042_only_monitored_links.sql    new
├── src/coordination/operations/attach_unreported.rs              new: one lookup
├── src/coordination/operations/report_pull_requests.rs           new: the report, shared
├── src/coordination/{unit_supervision,queue,board_store}.rs      when to look, awaits_report, facts
├── src/coordination/{pr_monitors_store,pr_watch,coordinator_calls}.rs   the mark, shared report step
├── src/platform/runtime.rs                                       starts the job
└── tests/unreported_pr.rs, tests/orchestrator/pr_monitors.rs, tests/fixtures/orchestrator/*/v0042.sql
crates/micold-e2e/src/trackers/fake_github.rs                     scripted branch
docs/user-guide/agent-tools.md
```

**Structure Decision**: the existing coordination domain of `micold-orchestrator`; two new use cases, one new core module, no new crate.
