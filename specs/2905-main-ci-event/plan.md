# Implementation Plan: The coordinator is told when CI on main fails

**Branch**: `task-7b8c3845` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2905-main-ci-event/spec.md`

## Summary

A new watcher in the orchestrator reads the workflow runs of the default branch of every repository
that a running coordinator has selected, every 40 seconds, over GitHub's REST API with the project's
token. A pure state machine in `micold-core` keeps the newest result of each job of each CI
workflow and what each coordinator was told, says which request it needs next, and answers with the
events to store. The state and the events are written in one database transaction. The events reach the
coordinator through the message store and the pointers that `ci_failed` uses today.

One milestone, one pull request for spec and code. No client change, no new dependency, no new tool.

## Technical Context

**Language/Version**: Rust, stable, as `rust-toolchain.toml` pins it

**Primary Dependencies**: `serde_json`, `sqlx`, `tokio`, `ureq` (through `HttpGh`); all in the workspace today

**Storage**: the orchestrator's store, PostgreSQL or SQLite; one new table, migration `0050_main_ci.sql`
in `crates/micold-orchestrator/migrations/{sqlite,postgres}/` (the next free number at the merge)

**Testing**: `cargo test`: unit tests in `micold-core`; `crates/micold-orchestrator/tests/orchestrator/`
over the SQL store with a scripted `GhRunner`; one end-to-end target over real sockets with the fake GitHub

**Target Platform**: the orchestrator pod (Linux)

**Project Type**: Cargo workspace (core library, orchestrator service)

**Performance Goals**: an event within 60 seconds of the end of a run (FR-004)

**Constraints**: at most 300 requests an hour for one repository and one token (FR-013); no secret in a log

**Scale/Scope**: a few repositories for one coordinator; this repository has about 70 runs of main in 24 hours

## Constitution Check

*Checked before Phase 0 and again after Phase 1: no violation.*

| Principle | Verdict | Why |
|---|---|---|
| I. Test-First | PASS | Every step below starts with its failing test (*Test strategy*). The end-to-end test runs a real orchestrator and a real linked daemon over real sockets; only GitHub is the fake that the e2e suites use. No Kubernetes behaviour changes, so no new kind test. |
| II. Multi-Session | PASS | State is kept for each repository and, for what was told, each coordinator (FR-010). No session state is touched. |
| III. Worktree Integration | PASS | No file or git operation. |
| IV. Kubernetes Runtime, User-Owned Data | PASS | Runs inside the orchestrator pod; state in its PostgreSQL or SQLite. Only GitHub, which the user configured for the project, is asked, with the project's own token. |
| V. TypeScript client, Rust core | PASS | Rust only; the client and the client API do not change. |
| VI. Linux Daemons, Web Client Reach | PASS | No daemon and no browser code changes. |
| VII. Documentation | PASS | `docs/user-guide/agent-tools.md`, `coordinators.md` and `projects.md` in the same change (FR-015). |
| VIII. Reusable UI Components | PASS | No user interface. |
| IX. Domain-Named Layout | PASS | All code is in `coordination`. The work that runs over time is a step function in `micold-core` (rule 3); `platform` only wires it in `runtime.rs` (rule 4); no new interface, `GhRunner` exists and tests replace it (rule 5). |

## Design

### The parts

| File | What |
|---|---|
| `crates/micold-core/src/coordination/main_ci.rs` (new) | `RepoState` and its step functions: `next` (the request it needs), `take` (its answer), `tell` (the events for one coordinator); the request paths and the parsing of the answers |
| `crates/micold-orchestrator/src/coordination/main_ci_store.rs` (new) | `SqlMainCiStore`: `load(repository)` (state and budget), `save_requests(repository, budget, state)` before a request is sent, `save(repository, state, events)` in one transaction, with `messages_store::insert_in` |
| `crates/micold-orchestrator/src/coordination/main_ci_watch.rs` (new) | who watches what (`watched`), one cycle (`cycle_once`), the request budget (`Budget`), the loop (`watch`) |
| `crates/micold-orchestrator/src/coordination/pr_watch.rs` | the reason of a failed answer moves out of `read_batch` into `reason_of`, which both use; behaviour as before |
| `crates/micold-orchestrator/src/coordination/{mod,service}.rs` | the modules; the store as a field of `CoordinationService` |
| `crates/micold-orchestrator/src/platform/runtime.rs` | starts `main_ci_watch::watch` beside `pr_watch::watch` |
| `crates/micold-e2e/src/trackers/fake_github.rs` | scripted runs: `POST /__main_ci`, and the REST routes the watcher reads |
| `docs/user-guide/{agent-tools,coordinators,projects}.md` | FR-015 |

### Who watches what (FR-001, FR-010, FR-013)

`watched` takes the coordinators whose runtime row is `PodState::Running`
(`SqlCoordinatorRuntimeStore::live`), their selected projects (`CoordinatorRecord::projects`) and each
project's repositories (`pr_watch::project_repos`, `pr_watch::source_in`). A repository is keyed by
`owner/name` in lower case, so that two projects with one repository share one state. A repository that
is not on GitHub is left out; one without a token is "cannot be read" with `CiReason::NoToken`.

A repository can be reached with several tokens. The first token that lists its runs serves the cycle.
Each other token is only proved, with the same first request. A coordinator is judged in a cycle only
when a token of one of **its own** projects listed the runs in that cycle, so nobody hears of a
repository that its project's token may not read. The event names the first such project.

### One cycle (FR-002 to FR-009)

Every 40 seconds (`MICOLD_PR_POLL_SECS`, the variable of the PR poller, shortens it in tests), one
blocking task for each repository, never two at once, so a slow one delays no other:

1. Load the state. If there is none, or the default branch is another one than the state's, begin anew.
   The default branch is read every 5 minutes and before the first list.
2. Ask `state.next()` what to request, send it when the budget allows, hand the answer to `state.take()`,
   until nothing is needed. The order: the newest runs, page by page back to
   `read_to`, or further after a gap (`listed_at`); the runs in progress; a run that vanished from both; the look at an
   old run; whether an unknown workflow runs on pushes; the jobs of failed runs, then of cancelled and passed ones, the
   newest first ([research.md](research.md) R2 to R5).
3. For each coordinator to judge: `state.tell(coordinator)` compares the broken jobs of each *settled*
   workflow with its told jobs and answers the events. A workflow is settled when no unread run could
   change which of its jobs are broken ([data-model.md](data-model.md), *Settled*).
4. Save the state and the events in one transaction; if a message cannot be
   inserted, nothing is saved. Then make the pointers
   (`messages::pointers_of`) and deliver them with `coordinator_calls::deliver_or_park`, as the PR
   poller does (FR-011).

When a request fails, the cycle asks nothing more of that repository with that token, keeps what it
learned, and stores no event. The reason (`CiReason`) is logged when it differs from the last one
logged for the repository, so an outage does not fill the log. A 404 for one run, after the list was
read, means that the run was deleted: it is forgotten.

In the first cycle of a process, an unread event of this feature that never got a pointer, because the
process stopped between the transaction and the pointer, gets it with `messages::pointer_again` (FR-007, FR-011).

### The request budget (FR-013)

| Request | An hour |
|---|---|
| newest runs, first page, every cycle | 90 |
| runs in progress, every cycle | 90 |
| a look at an old run, every second cycle | 45 |
| the default branch, every 5 minutes | 12 |
| everything else (further pages, ended runs, all old runs after a gap, jobs, workflow checks) | at most 55, counted over the last 60 minutes |
| **Total** | **292**, and at most 296 in any 60 minutes, as each distance can fit once more |

`Budget` keeps the times in the store, saved before a request is sent, so that the distances and the count
hold over a restart ([research.md](research.md) R9). After a restart the first cycle of a repository begins 40 seconds
after its last one began. A token that is only proved sends the first request alone, 90 an hour. When it takes over, it
goes on with the same `Budget`, as that belongs to the repository.

**Accepted limits** (spec, *Edge Cases*): more than 55 such requests in an hour cannot be sent under FR-013. Then the
workflows that still need one are judged later than 60 seconds, never wrongly. The first read here needs about
45. A look finds a very short re-run of an old run up to 80 seconds later for each such run.

### The events (FR-005, FR-006, FR-012)

[contracts/events.md](contracts/events.md). Both go to the coordinator only (`to_session: None`).

## Requirements and where they are met

| Requirement | Design | Tested in |
|---|---|---|
| FR-001 | *Who watches what*; `watch` | orchestrator, end to end |
| FR-002, FR-003 | `RepoState::tell` | core, orchestrator, end to end |
| FR-004 | 40-second cycle; *The request budget* | core (what is asked in one cycle), end to end (with a short cycle) |
| FR-005, FR-012 | [contracts/events.md](contracts/events.md) | core (body), end to end |
| FR-006 | told jobs, [data-model.md](data-model.md) | core, orchestrator |
| FR-007 | `SqlMainCiStore::save`, one transaction; `pointer_again` | orchestrator (store reopened, both databases) |
| FR-008 | [data-model.md](data-model.md), *Transitions*; R2 to R4 | core |
| FR-009 | *One cycle*, failed request | orchestrator (each `CiReason`, captured log) |
| FR-010 | *Who watches what*; told by coordinator | orchestrator |
| FR-011 | pointers as in `pr_watch::cycle` | orchestrator |
| FR-013 | `Budget` | orchestrator (requests counted over a simulated hour, also with a restart after the 55 are used) |
| FR-014 | only `reason_of` is moved | the tests of `pr_monitors.rs` and `merge_gate.rs`, unchanged |
| FR-015 | user guide | the docs build in CI; review |

## Test strategy

- **Core unit** (`main_ci.rs`, `mod tests`): one test for each acceptance scenario and edge case that is
  a rule: job results of failed and passed runs, the nameless job, skipped jobs, an older run that ends
  later, re-runs, attempt 1 failed and unread while attempt 2 is in progress, two passed runs between two reads
  (the recovery names the newer), a waiting run off the lists, a gap (after an outage with failed cycles, and after a start), cancelled runs with and without a failed job, the first read and its 24 hours, a changed default branch, told jobs,
  settled, 20 jobs with the new ones first, long and multi-byte names, parsing recorded answers.
- **Orchestrator** (`crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, new, in `main.rs`):
  `cycle_once` with a scripted `GhRunner` over a real store: two coordinators and a third without the
  project, a stopped one, two projects with one repository, two tokens of which one is refused,
  restart by reopening the store, two failure events about one run, a message that cannot be inserted, each
  failure reason, the budget. The store cases also on PostgreSQL
  (`store_suite.rs` pattern).
- **End to end** (`crates/micold-orchestrator/tests/main_ci.rs`, new target, the rig of
  `unreported_pr.rs`): orchestrator, linked daemon and fake GitHub over sockets. A run of main fails: one
  `main_ci_failed` in `read_inbox` with run, commit and jobs; read again, re-run and failed again: none;
  a newer run passes: one `main_ci_recovered`.
- No client, geometry or visual test: there is no screen.

## Project Structure

### Documentation (this feature)

```text
specs/2905-main-ci-event/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── contracts/events.md
├── quickstart.md
└── tasks.md            # by the tasks unit
```

### Source Code (repository root)

The files of *The parts*. `crates/micold-orchestrator/tests/main_ci.rs` is wired as `unreported_pr.rs` is
(`tests/every_test_file_is_wired.rs` checks it).

**Structure Decision**: a watcher of its own beside `pr_watch.rs`, not an extension of it: the PR poller
works on monitors that a tool registered, stops when none is open and reads by pull request; this one
works on repositories and has no monitor.

## Complexity Tracking

No violation to justify.
