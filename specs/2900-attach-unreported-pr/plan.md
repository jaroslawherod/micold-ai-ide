# Implementation Plan: A worker's open pull request is attached to its task

**Branch**: `task-e2e67d1e` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2900-attach-unreported-pr/spec.md`

## Summary

At the moment `UnitSupervisor::spell` would store the idle notice for a task in IMPLEMENT without an open reported pull request, it starts one background lookup instead and holds the notice back. The lookup lists the pull requests of the task's branch in each repository. Ready ones are registered and reported through the code `report_pr` uses. With a draft among them, all are linked with a mark, `only_monitored`, that the board does not read. When nothing was attached, or after 25 s, the notice goes out as today. One milestone, one PR.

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

Same result after the design. No violation, so no Complexity Tracking.

## Design

Decisions and rejected alternatives: [research.md](research.md). State and rules: [data-model.md](data-model.md). What agents see: [contracts/agent-tools.md](contracts/agent-tools.md).

### 1. The newest open pull request of a branch (core)

`crates/micold-core/src/review/pull_request.rs`: new `newest_open(list, branch) -> Option<&BranchPullRequest>`, the first of a `parse_list` answer (newest first) that is `Open` or `Draft` and whose `head_branch` is `branch`. `parse_list` already drops forks and the default branch. `list_args` and `read_list_outcome` are used as they are.

### 2. The mark on a link (store)

- Migration `0042_only_monitored_links.sql` in `migrations/sqlite` and `migrations/postgres`, with the seed fixtures `v0042.sql` of both dialects.
- `pr_monitors_store.rs`: `Link` gets `only_monitored`. `SqlPrStore::register` keeps its meaning, a report, and now also clears the mark and gives the link a new `linked_seq`. A new `monitor_only` shares its transaction, sets the mark on a new link and never on an existing one.
- `board_store.rs`: the query that fills `Facts::prs` leaves marked links out. So a marked one moves nothing, blocks nothing, is no evidence and is never merged (FR-002a), also when the task had a report before.
- `pr_watch::readiness` leaves marked links out, so `ready_to_close` is as today. `monitor_value`, `pr_row` and `mark_children` show them (`get_pr`, `list_prs`).

### 3. When to look (supervisor)

`crates/micold-orchestrator/src/coordination/unit_supervision.rs`:

- `About` gets `awaits_report`, filled by `queue::about` from a new `Loaded::awaits_report(task)`: `wants_session` holds, the phase is IMPLEMENT, no question is open, and no pull request in its `Facts::prs` is open. `wants_session` already excludes hold, pause, a pending move and a lost worker.
- `Telling` gets `look_up: &dyn Fn(&StoredUnit, &str)`, which starts the lookup of a spell and returns at once.
- In `spell`, after every check of today and only for the idle event: with `awaits_report` and no lookup of this spell yet, set the row's lookup to `Asking` at `env.now`, call `look_up`, tell nothing. While it is `Asking` for less than `LOOKUP_SECS` (25) or `Attaching`, tell nothing. Otherwise tell as today.
- `claim_lookup(unit, key)`: `Asking` to `Attaching`, only while the row's spell is still `key`, the unit is not parked and its session does not work. `end_lookup(unit, key, attached)`: to `Over`; when attached, the spell counts as told.

A turn end that an earlier process already told of returns before the lookup, as today.

### 4. The lookup and the attachment (new module)

`crates/micold-orchestrator/src/coordination/unreported.rs`, run with `spawn_blocking` from `Shared::observe_unit` (`platform/runtime.rs`; its `unit_supervision` becomes an `Arc` so that the job can hold it):

1. Resolve each repository of the unit (`unit_labels`) with `pr_watch::source_in`. Ask all of them at once, each request with a 20 s limit, for the branch `unit.record.worktree`. A missing token or a failed read is logged with the task, repository and `ReadingFailure`, never the token, and the other repositories go on.
2. Take `newest_open` of each and drop those that another coordinator monitors.
3. None left: end. Else `claim_lookup`, then check again from the stores: the unit runs and is not parked, `awaits_report` holds, and nothing was sent to its session since the lookup began. If any fails: end, nothing stored.
4. One is a draft: `monitor_only` for all, wake the poller, announce the change, end as not attached.
5. All ready: attach.

A guard ends the lookup as not attached when the job returns early or panics, so the notice is never lost.

**Attach** is what `serve_prs` does for `report_pr`: `register` each, then once `pr_watch::reported_fresh`, `prs_wake.notify_one()` and `messages_changed()`; its pointers go to the outbox. The code after the registration becomes one function that both call. A refusal (`checks_still_failed`) or an error is logged and ends as not attached.

### 5. The fake GitHub

`crates/micold-e2e/src/trackers/fake_github.rs`: `POST /__pr` takes an optional `branch` (and `fork`). The `p0: pullRequests` answer holds the scripted pull requests of the asked repository and branch, and today's fixed one when none is scripted for it.

### 6. User guide

`docs/user-guide/agent-tools.md`: the paragraph on `report_pr` and phases, the `worker_idle` row and the PR tools section, as in [contracts/agent-tools.md](contracts/agent-tools.md).

## Requirement map and test strategy

| Requirement | Design | Tested by |
|---|---|---|
| FR-001, FR-005 | 3 | supervisor unit tests (when `look_up` is called); `Loaded::awaits_report` store tests: PLAN, hold, pause, question, reported open PR, only-monitored PR, closed PR |
| FR-002, FR-003 | 4 | end to end: phase CI, free slot, `get_pr`, `returned` after a red check, no message to the worker; store test for no room in CI |
| FR-002a | 2, 4 | store test on both dialects (a marked link moves and blocks nothing, also after an earlier report); end to end: a draft stays, then ready is attached |
| FR-004 | 3 | supervisor unit test: one `look_up` per spell, a new spell looks again; end to end counts list requests |
| FR-006 | 1, 4 | core unit test (fork, default branch, other head, closed, merged, newest); service test for another coordinator |
| FR-007, FR-008 | 3, 4 | supervisor unit tests: notice after `Over`, after 25 s, none when attached; service test: no token, failing GitHub |
| FR-009 | 3, 4 | supervisor unit tests of `claim_lookup`; service tests with a hold, a report and a question that arrive during the lookup; one monitor after a report at the same time |
| FR-010 | 4 | service test: `observe_unit` returns while the scripted runner still blocks |
| FR-011 | 4 | end to end: the fake GitHub saw no write |
| FR-012 | 6 | docs checks in CI; review |

The service tests inject the repository source and the runner as `poll_once` does. The end-to-end test is `crates/micold-orchestrator/tests/unreported_pr.rs`, its own target like `bounce_limit.rs` because it sets process-wide variables, with its `[[test]]` entry in `Cargo.toml` (`autotests = false`). It waits out the real 30 s, so its cases run at the same time. No Kubernetes, visual or browser test: nothing there changes.

## Project Structure

```text
specs/2900-attach-unreported-pr/   plan.md research.md data-model.md quickstart.md contracts/agent-tools.md
crates/micold-core/src/review/pull_request.rs                     newest_open
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0042_only_monitored_links.sql    new
├── src/coordination/unreported.rs                                new: lookup and attachment
├── src/coordination/{unit_supervision,queue,board_store}.rs      when to look, awaits_report, facts
├── src/coordination/{pr_monitors_store,pr_watch,coordinator_calls}.rs   the mark, shared report step
├── src/platform/runtime.rs                                       starts the job
└── tests/unreported_pr.rs, tests/orchestrator/pr_monitors.rs, tests/fixtures/orchestrator/*/v0042.sql
crates/micold-e2e/src/trackers/fake_github.rs                     scripted branch
docs/user-guide/agent-tools.md
```

**Structure Decision**: the existing coordination domain of `micold-orchestrator`; one new module, no new crate.
