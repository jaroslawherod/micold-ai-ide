# Implementation Plan: Auto-start the next queued task when the board has room

**Branch**: `task-5ad773fe` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

## Summary

Two new per-project board rules, `auto_start` (bool, default off) and `max_waiting_in_plan` (1..=100,
default 1), resolved like the other rules. A pure selector in `micold-core` picks the first startable
TODO task of a project across the running coordinators' queues (position, then enqueue time), reusing
`start_check` and counting PLAN items that wait for IMPLEMENT. The daemon runs it in `capacity_changed`
and `board_tick` before `emit_capacity_free`, starts each pick through the same second half as
`start_task` (extracted from `serve_queue`), and stores an `auto_started` event. A failed start goes
through `unclaim` and is not retried until the coordinator starts or re-queues the task. The rules show
in `list_queue`, the client API, the generated types, the web board settings, helm and the docs.
Decisions: [research.md](research.md). Data: [data-model.md](data-model.md). Contracts: [contracts/](contracts/).

## Technical Context

**Language/Version**: Rust (workspace), TypeScript + React (apps/client, packages/protocol)

**Primary Dependencies**: existing: `micold-core` (`orchestrator::{kanban,board,queue}`), `micold-daemon` (`orchestrator::{queue,coordinator_calls,messages}`), schemars-generated client API

**Storage**: board rules live in the project's board file / daemon config `kanban.rules.*` (no new store); the no-retry hold is one boolean column on the queued task row (research R3)

**Testing**: `cargo test -p micold-core` (selector, kanban resolve), `cargo test -p micold-daemon` orchestrator board tests, vitest in apps/client and packages/protocol, `mise run api-types -- --check`

**Target Platform**: Linux daemon on Kubernetes; web client in Chromium, Firefox, Safari

**Project Type**: desktop-app/web-service (Rust daemon + TS client)

**Performance Goals**: one extra board read per capacity change or tick; no new polling

**Constraints**: `start_task`, `capacity_free`, stall handling and slot waits unchanged (FR-011)

**Scale/Scope**: about 10 touched source files plus docs and generated files

## Constitution Check

- [x] **I. Test-First**: selector, kanban resolve, daemon start and the settings form each get a failing test first (Test strategy below).
- [x] **II. Multi-Session Support**: no session state; the rules are per project, the hold per task.
- [x] **III. Worktree Integration**: the start reuses `start_worktree`, so worktree creation is unchanged.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: no new runtime or store; helm gets two keys.
- [x] **V. TypeScript + React Native Client, Rust Core**: client uses generated types; logic in Rust core.
- [x] **VI. Linux Daemons, Web Client Reach**: the control uses the neighbouring shared form components.
- [x] **VII. Documentation First-Class**: `docs/user-guide/daemon-configuration.md` updated in the same change.
- [x] **VIII. Reusable UI Component Foundation**: reuses the controls in `ProjectKanbanGroup.tsx`; no one-off component.

## Project Structure

```text
specs/2910-auto-start-queued-task/{plan,research,data-model,quickstart}.md, contracts/
crates/micold-core/src/orchestrator/kanban.rs      # Limits, KanbanRulesOverride, apply (+ unit tests)
crates/micold-core/src/orchestrator/queue.rs       # auto_start_pick selector beside capacity_free_for
crates/micold-core/src/client_api/messages.rs      # BoardRules (~3158)
crates/micold-daemon/src/orchestrator/queue.rs     # list_queue rules (~236), auto_start step, guard, event
crates/micold-daemon/src/orchestrator/coordinator_calls.rs  # start_claimed out of serve_queue; auto_start_tick
crates/micold-daemon/src/orchestrator/{messages.rs,db/queue.rs}, migrations/{sqlite,postgres}/  # watcher call; auto_start_held column
packages/protocol/{schema,src/generated,src/mock/index.ts}  # regenerated + mock
apps/client/src/features/settings/ProjectKanbanGroup.tsx    # control; i18n en.json, pl.json
deploy/helm/micold/templates/orchestrator-config.yaml (`[kanban.rules]`) and deploy/helm/micold/values.yaml (`orchestrator.kanban.rules.autoStart`, `maxWaitingInPlan`); docs/user-guide/daemon-configuration.md
```

**Structure Decision**: extend the existing kanban/queue modules; no new crate or module.

## Design

1. **Rules (FR-001, 002, 009, 010)**: add `auto_start: bool` (default false) and `max_waiting_in_plan: u32` (default 1) to `Limits`; `Option<bool>`/`Option<i64>` to `KanbanRulesOverride`; range `1..=100` const and a bool assignment in `apply` (field names `rules.auto_start`, `rules.max_waiting_in_plan`; out-of-range gives `InvalidKanban` with the range, as for the other rules). Add both to `BoardRules` in client_api, to the `rules` JSON of `list_queue`, the mock, helm and docs; regenerate schema and types with `mise run api-types`.
2. **Selector (FR-004..007)**: `auto_start_pick(running, board, tasks) -> Option<AutoStart>` in core queue.rs. Candidates: tasks of running coordinators whose project has `auto_start`, whose `start_check` admits (covers `after`, block, phase limit, global cap, selection), and while `waiting_in_plan(board, project) < max_waiting_in_plan`. `waiting_in_plan(board, project)` counts open items of the project with `phase == Plan && want.is_some_and(|w| w.to == Phase::Implement)`, read after `advance`; items held for owner approval count as waiting once their `want` is set (they hold a PLAN place and wait on IMPLEMENT). Input is a small struct `Candidate { task: &Task, fast_path: bool, created_at: i64, held: bool }` (enqueue time and the hold come from the daemon's `StoredTask`). Choose the smallest `(position, created_at)`; the daemon loops (re-reading the board each time) until no pick, so several tasks start in order and limits hold after every start. Fast-path tasks target IMPLEMENT and skip the wait-cap count (spec edge case).
3. **Daemon (FR-004, 007, 008, 011)**: the step needs `Arc<Shared>` and the project rows (for `start_worktree`, `candidates_for`, `project_access::repositories`), which the blocking `capacity_changed`/`board_tick` do not have. So it runs from the async watcher in `messages.rs` (which holds `strong`), right after each `capacity_changed` and `board_tick` call and before the next `emit_capacity_free` pass, every tick (not only on a capacity-version change, so a settings change is seen, FR-007), and only while `slot_free`. New `async fn auto_start_tick(shared, tokens, directory, rows)` in coordinator_calls.rs loops: read the board (`queue::loaded`), call `auto_start_pick` with `running_coordinators`, then `admit` (same `judge` as `start_task`), the extracted `start_claimed(shared, tokens, directory, rows, caller, task, checked)` (second half of `serve_queue`: `start_worktree`, `link_start`, first prompt), then `store_event` `auto_started` (key `auto_started:<task>:a<attempt>`). `serve_queue` calls the same `start_claimed`, so `start_task` is unchanged. The loop ends when no pick remains or a start fails. `emit_capacity_free` runs inside the blocking calls, before the step, and is left unchanged (FR-011): a coordinator may get `capacity_free` and then `auto_started` for the same task; its `start_task` is then refused `task_running`, as for any started task. On a real start failure the step also stores an `auto_start_failed:<task>:a<attempt>` event with the cause (once per attempt), so the coordinator is told (edge case).
4. **Failed start (edge case)**: a new boolean column `auto_start_held` on the queued task row (SQL files `crates/micold-daemon/migrations/{sqlite,postgres}/NNNN_auto_start_held.sql`, `ALTER TABLE ... ADD COLUMN auto_start_held ... DEFAULT false`; `db/queue.rs`: `StoredTask.held`, the column list at line 27, `set_held`, cleared in `set_positions` which `move_task` calls). The step sets it when `start_claimed` fails for a real start failure (not a no-room refusal such as `no_capacity`/placement, which only leaves the task in TODO and retries next tick). `start_task` clears it in `admit` (via `env.queue`, before the claim) and `move_task` (`reorder_task`) clears it through `set_positions`; `boot`'s `unclaim` never sets it. The selector skips held tasks. See research R3.
5. **Races**: the claim in `admit` re-checks rules inside `change`, so two evaluations cannot exceed limits; a lost race is a refusal that the step ignores.
6. **No coordinator running**: the selector takes only `running_coordinators`.
7. **UI (FR-010)**: a switch and a number field in `ProjectKanbanGroup.tsx` beside the existing rules; i18n keys `settings.project.kanban.autoStart`, `settings.project.kanban.maxWaitingInPlan` in en and pl; refusal text comes from the daemon.

## Requirement map

FR-001/002: kanban.rs; FR-003/011: the step is gated on `auto_start` (default false, so off changes nothing), `start_task` only gains the refactor and a hold clear, `capacity_free` is untouched; FR-004..007: selector + step; FR-008: `store_event`; FR-009: `list_queue`, `BoardRules`; FR-010: client; FR-012: the Test strategy bullets below (selector unit tests cover queue order, limits, global cap, `after`, blocked, wait cap, default off; daemon tests cover the rest).

## Test strategy

- core unit (`kanban.rs`, `queue.rs`): defaults, range refusal, resolve; selector for order, ties, `after`, blocked, phase limit, global cap, wait cap 1 and 3, fast path, off by default.
- daemon orchestrator tests (also: no daemon room leaves the task unheld; reorder clears the hold) (`crates/micold-daemon/tests/orchestrator/board.rs` pattern): auto-start on capacity free, no start with it off, one `auto_started` notice per task, a failed start tells the coordinator once and is not retried, no running coordinator.
- client vitest (`apps/client/tests/settings/projectKanbanGroup.test.tsx`) and protocol tests: the control, save, range error.
- schema check (`mise run api-types -- --check`); quickstart §B visual pass for the settings page.

## Complexity Tracking

None: no constitution violation.
