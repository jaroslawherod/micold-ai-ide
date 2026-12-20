# Implementation Plan: Coordinator in the web client, end to end

**Branch**: `claude/project-thread-j4m55k` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2778-coordinator-web/spec.md`, issue #2778 (epic #2286). Design only: no build
until jaro reviews this plan. Research: [research.md](research.md). Data:
[data-model.md](data-model.md). Contracts: [contracts/client-api.md](contracts/client-api.md),
[contracts/mcp-tools.md](contracts/mcp-tools.md). Run and verify: [quickstart.md](quickstart.md).

## Summary

The backlog (`specs/2286-coordinator/plan.md`) already built the coordinator's roles, creation,
runtime and pods. A user still cannot use one from the web client, and a coordinator cannot do real
work. The plan delivers M21 (registry and question inbox) with the minimal slices of M12b, M18, M24
and M6 it depends on, and the two runtime features of the owner's later scope (the task queue, FR-060..069, and the PR
monitors, FR-070..079) in **six milestones**, each ending in an end-to-end test (FR-050):

1. Coordinators in the web client: list, create, chat, edit, start again, remove (no worker yet).
2. The coordinator works in selected projects: project-less tools, selection, placement.
3. Durable questions, answers and done reports, with the user's answer path.
4. Children and the "Needs you" inbox in the web client, and the shell that tells the user.
5. The task queue: durable, ordered, started by the runtime without polling, and its page tab.
6. PR monitors: one watcher per PR, events to workers and coordinator, ready to close; the full journey.

Technical approach: reuse what exists (the snapshot and live feed, the session view, the link, the
unit store, the peer transport, the orchestrator's GitHub reads of #2126) and add pure, table-tested
functions (`choose_daemon`, `child_state`, `needsYouQuestions`, `coordinatorCauseKey`, `next_startable`,
`edge_check`, `task_final_state`, `pr_transitions`), four migrations (`0021` to `0024`), three client
request families, five feed row entities (`Entity` variants), one event-driven queue scheduler (no
timer, R14), one shared PR poller (R15), and a scripted-tool trigger in the e2e fake CLI. No new
dependency (research R11).

## Technical Context

**Language/Version**: Rust (stable, via mise; core crate `micold-core`, `micold-daemon` hosting the
orchestrator and the daemon); TypeScript 5 with React Native Web (Expo Router) for
`apps/client`; generated types in `packages/protocol`.

**Primary Dependencies**: existing only: serde, schemars, sqlx (any driver: SQLite, PostgreSQL),
tokio, tracing; client: React Native, zustand, Playwright, jest. Latest-version check: none added
(Constitution, Technology constraints); a unit that needs one records the checked version.

**Storage**: orchestrator SQL store (SQLite default on the volume, PostgreSQL optional); migrations
`crates/micold-daemon/migrations/{sqlite,postgres}/0021_units_session_reservations.sql` (M2) and
`.../0022_coordinator_messages.sql` (M3), `.../0023_queue_tasks.sql` (M5) and
`.../0024_pr_monitors.sql` (M6); never edit a shipped migration.

**Testing**: `cargo test -p micold-core` (`mise run test-core`) for pure functions;
`crates/micold-daemon/tests/orchestrator/` for store and ws; `crates/micold-e2e` on kind
(`mise run e2e-kind`) for runtime; jest under `apps/client/tests`; Playwright stack e2e under
`apps/client/e2e/stack` (`mise run client-e2e-stack`) in Chromium, Firefox and WebKit; the existing
axe, pseudo-locale, RTL, screenshot specs under `apps/client/e2e`.

**Target Platform**: orchestrator and daemons: Linux pods; client: Chromium, Firefox, Safari.

**Project Type**: web application plus Rust services (existing workspace).

**Performance Goals**: a child state change shows in under 5 s on the local stack (SC-002, by the
feed, no timer); a first child within 60 s of the user's own time (SC-001); reservation bound 120 s
(SC-006).

**Constraints**: no daemon, pod or node named in any rendered string or new answer (FR-007, FR-013,
SC-004); no polling timer for coordinator data in the client (FR-041); question and answer bodies at
most 16 KiB; at most 200 children per page.

**Scale/Scope**: tens of coordinators per tenant at most, up to a few hundred units each.

## Constitution Check

*Re-checked after Phase 1 design.*

- [x] **I. Test-First**: each milestone's task list starts with its failing e2e (named in the table
  below) and its failing pure-function table tests; code follows. A fake stands in for the model
  only (research R2); the tool server, orchestrator, store and link under test are real, and a
  kind test calls the same tools directly, so the fake cannot hide a missing component.
- [x] **II. Multi-Session**: messages and questions are keyed by coordinator and request id, two
  coordinators share nothing (US6 test); sessions stay addressable by id; all state is in the
  orchestrator store and survives restarts (US8, kind e2e); no daemon holds durable message state.
- [x] **III. Worktree**: workers are created through `create_worktree` and live in worktrees; the
  coordinator's own session runs in its state area exactly as 2460 built it, a location this
  feature adds no use of; no tool lets an agent create a worktree by other means.
- [x] **IV. Kubernetes, user-owned data**: nothing new runs; placement chooses among the cluster's
  daemon pods; the new tables are in the orchestrator's SQLite on its volume or PostgreSQL; no
  outside service; the kind stack runs the runtime e2e.
- [x] **V. TypeScript + RN, Rust core**: every new answer is a Rust type generated to TypeScript
  (generated-types check); every string is an i18n key (lint); the client reads only through the
  orchestrator API; states are enums (`ChildState`, `Answerer`), not strings.
- [x] **VI. Browsers**: Playwright specs run on all three engine projects of
  `playwright.stack.config.ts`; the daemon and orchestrator code is Linux only as built.
- [x] **VII. Documentation**: each milestone updates `docs/user-guide/coordinators.md` (already in
  `docs/SUMMARY.md`), `docs/user-guide/web-client.md` and `docs/user-guide/agent-tools.md` in the
  same PR; the docs build and link check run in CI.
- [x] **VIII. Reusable UI**: composed from the shared components listed in research R9; no new
  shared primitive is planned. The child row and question row are feature-local compositions of
  `StatusPill`, `RelativeTime`, `IconAction`; if a later feature needs them, they are promoted into
  `apps/client/src/components` with typed props at that point (note, not a deviation).

## Project Structure

### Documentation (this feature)

```text
specs/2778-coordinator-web/
├── spec.md
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/{client-api.md,mcp-tools.md}
├── checklists/
└── tasks.md            # the tasks unit
```

### Source code (new files marked NEW)

```text
crates/micold-core/src/
├── client_api/{messages.rs,classify.rs}     # new requests, rows, ChangeKinds, classes
├── orchestrator/
│   ├── placement.rs      NEW  # choose_daemon: pure, table-tested (M1, flow in M2)
│   ├── child_state.rs    NEW  # the six-state derivation (M3)
│   ├── message.rs        NEW  # message kinds incl. `event`, ids, the store trait, in-memory impl (M3)
│   ├── queue.rs          NEW  # TaskState, next_startable, edge_check, task_final_state (M5)
│   ├── pr_monitor.rs     NEW  # PrRecord, pr_transitions, ready_to_close (M6)
│   └── unit.rs                # session_id on the record
└── mcp/{errors.rs,policy.rs,peer.rs}        # rows, RoleRows, redaction of daemon names

crates/micold-daemon/
├── migrations/{sqlite,postgres}/0021_units_session_reservations.sql   NEW (M2)
├── migrations/{sqlite,postgres}/0022_coordinator_messages.sql   NEW (M3)
├── migrations/{sqlite,postgres}/0023_queue_tasks.sql   NEW (M5)
├── migrations/{sqlite,postgres}/0024_pr_monitors.sql   NEW (M6)
├── src/orchestrator/
│   ├── coordinator_runtime.rs   # optional daemon: choose (M1)
│   ├── start_flow.rs     NEW    # reserve, worktree, start, confirm, retry (M2)
│   ├── coordinator_calls.rs NEW # CoordinatorCall: authorize, resolve unit, forward (M2)
│   ├── messages.rs       NEW    # question/answer/done/event service, pointers (M3)
│   ├── queue.rs          NEW    # queue service and the scheduler loop (M5)
│   ├── pr_watch.rs       NEW    # monitor service and the shared poller (M6)
│   ├── db/{messages,queue,pr_monitors}.rs NEW   # Sql stores; db/units.rs: session_id
│   ├── ws.rs, feed.rs, directory.rs   # requests, feed rows, record_unit
└── src/mcp/{tools.rs,server.rs}   # coordinator role routing, messaging tools

apps/client/
├── src/features/coordinators/   NEW   # store, list, CoordinatorPage, NewCoordinatorDialog,
│                                      # ChatPane, ChildrenPane, InboxPane, QueuePane (M5), PrChip (M6),
│                                      # coordinatorCauseKey.ts, child.ts, queue.ts
├── src/features/{sidebar,attention,overview,navigation,shell}/   # section, badge, triage, status
├── src/i18n/{en.json,pl.json}
└── e2e/stack/{coordinators,coordinator-worker,coordinator-children,coordinator-queue,coordinator-prs,coordinator-journey}.spec.ts  NEW
    + fake-cli/claude (@tool trigger)

packages/protocol/src/{api.ts,types.ts,mock/,real/,generated/}   # api methods, applyChanges, mock
crates/micold-e2e/
├── Cargo.toml                    # M2: `[[test]] name = "coordinator" path = "tests/coordinator/main.rs"`
│                                 # (the crate has `autotests = false`: a suite needs this entry)
├── tests/coordinator/main.rs NEW # M2 creates it with `mod tools;`; M3 adds `mod messages;`, M5 `mod queue;`, M6 `mod prs;`
├── tests/coordinator/{tools,messages,queue,prs}.rs NEW   # kind: tools, placement, messages, queue, PR monitors
└── src/fake_github.rs            # M6: scripted PR state endpoint and by-number GraphQL answer (R15)
scripts/e2e-kind.sh               # M2: `coordinator` added to `KNOWN_SUITES` (an unknown suite is refused)
docs/user-guide/{coordinators.md,web-client.md,agent-tools.md}
.claude/skills/coordinator/SKILL.md   # M6: names the new tools
```

**Structure Decision**: existing web-application-plus-services layout; the new client code is one
feature directory, the new Rust is split along the existing core (pure) and daemon (I/O) line.

## Milestones

Each is one PR, merged before the next starts. "Gate" is the end-to-end test that would have caught
the milestone's regression and is in the same PR; it is written and observed failing first.

| M | Name (spec steps) | Delivers | FR / US | Gate (e2e) |
|---|---|---|---|---|
| M1 | Coordinators in the web client (W1, W2) | `ListCoordinators`, `Entity::Coordinator` feed rows; `CoordinatorView` with its daemon-free runtime; `placement.rs` `choose_daemon` and `StartCoordinatorSession` with the daemon optional; sidebar section; New dialog; page shell with header actions (edit projects, start again, remove), chat on the coordinator's session; `coordinatorCauseKey` and daemon-free scan; en+pl; light and dark; its pages join the axe, pseudo, RTL and screenshot specs in this milestone | FR-001..007, 041..044; US1, US2, US7 (UI: s2, s3); G1, G6 | Playwright `coordinators.spec.ts` on the local stack with the fake CLI: create, reload, state to `running`, chat echo, edit selection, remove, viewer read-only, scan; refusal per code, composer disabled per state, start again from `failed`, recovered note, empty section; first test opens the chat (R1 verification) |
| M2 | The coordinator works in selected projects (M12b, M24 min, M18 flow) | project-less parent and `neighbourhood`; `project_not_assigned`; `CoordinatorCall` serving the seven tools by project-qualified ref; migration 0021 (`units.session_id`, `placement_reservations`); start flow with reservation, retry, `no_capacity`; daemon-name redaction; fake CLI `@tool`; `RoleRow`s; the kind suite `coordinator` (Cargo `[[test]]`, `main.rs`, `KNOWN_SUITES`) | FR-010..014; US5; US7 s1; G3, G4 | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind`, two daemons (workers placed on both, retry, `no_capacity`, reservation timeout and restart clears rows, unselected project refused, a selection change obeyed by the next call, other coordinator's unit and a worker caller refused) and Playwright `coordinator-worker.spec.ts` (local stack: scripted `create_worktree` and `create_session` in a selected project succeed, unselected refused, no daemon in results) |
| M3 | Durable messages (M6 min) | migration 0022, `messages` (kinds `question`, `answer`, `done`, `event`), `message_state`, services, tools `ask_coordinator`, `report_done`, `read_inbox`, `answer_question`, `escalate_question`, `close_unit`; pointers; first answer wins; `ListQuestions`, `AnswerQuestion`, `DismissQuestion`, `Entity::Question` feed rows; `child_state` and the unit-transition rule; cross-daemon delivery (FR-015) | FR-015, 025, 026, 030..039; US8; G5 | kind suite `coordinator` mod `messages`: ask, escalate, user answers over the client API, asker gets the answer once across resume and `/clear`, orchestrator restart keeps the question and does not redeliver, second answer `already_answered`, replay and `request_mismatch`, a two-daemon ask and done, asker gone and removal, one pointer per batch, answer after done |
| M4 | Children, "Needs you" and the shell (W3, W4, W5 shell) | `ListChildren`, `Entity::Child` feed rows (sorted on the client); children pane (states, order, PR number, open transcript, breadcrumb, greyed finished rows); inbox pane (answer, options, already-answered notice, asker gone, dismiss); coordinator page tabs on a phone; sidebar badge and state, status bar, Overview needs-you group, one notification per question, two coordinators without cross-talk | FR-020..024, 032, 040, 044; US3, US4, US6, US9; G2 | Playwright `coordinator-children.spec.ts` with scripted tools: two children, states move within 5 s with no timer, escalate and answer from the page lands in the worker's transcript with the same request id, coordinator-first answer refuses the user, coordinator `failed` sends a question to the user, asker gone and dismiss, `close_unit` greys a row, the badge clears in two windows of one user |
| M5 | The task queue (M4 start-gate use, minimal) | migration 0023 `queue_tasks`; `queue.rs` (core: `next_startable`, `edge_check`, `task_final_state`; daemon: service and the event-driven scheduler); tools `enqueue_task`, `list_queue`, `reorder_task`, `set_task_after`, `cancel_task`; `ListQueue`, `ReorderQueueTask`, `CancelQueueTask`; `Entity::Task` feed rows; queue pane and tab; `task_blocked` event to the coordinator | FR-060..069; US10; SC-009, SC-010 | kind suite `coordinator` mod `queue`: capacity N with more than N tasks (at most N run, each starts once, in order, within 5 s of capacity freeing), a stopped coordinator with free capacity and an enqueued task starts nothing and, started again, starts it within 5 s (FR-068), `after` edge, a task blocked twice (different dependencies) gives two `task_blocked` messages, failed dependency `blocked`, cycle and foreign edge refused, restart keeps queue and starts nothing twice; Playwright `coordinator-queue.spec.ts` (scripted enqueue, user reorders and cancels, second window sees it) |
| M6 | PR monitors and the journey (M8 PR events, minimal; W5 journey) | migration 0024 `pr_monitors`, `pr_monitor_units`; `pr_monitor.rs` (core: `pr_transitions`, `ready_to_close`); service and the shared poller over the #2126 reads; tools `report_pr`, `watch_pr`, `list_prs`, `get_pr`; `event` messages to workers and coordinator; `ChildRow.ready_to_close`, `Entity::Pr`, `ListPrs`; PR chip and read-only view; the fake GitHub's scripted PR; coordinator skill update, final docs; journey spec | FR-070..079, 050, 051; US11; SC-001..008 (journey and matrix), SC-011, SC-012 | kind suite `coordinator` mod `prs` (kind only: the fake GitHub is deployed there and not in process mode, R15) with the fake GitHub counting reads (one monitor for two units, one message each, none over 10 minutes, a head change with a second failure sends one new message each, an ended worker session stores `asker gone` and the coordinator copy is delivered, an orchestrator restart does one reconcile read per PR in `/__requests` and sends nothing, merge shows ready to close within 30 s, unreadable GitHub shows `unknown`, repeated reason `no_token`, `rate_limited`, `no_token` sends three notices, a second coordinator's `report_pr` is refused `pr_watched_elsewhere`); Playwright `coordinator-prs.spec.ts` (process mode, no GitHub: scripted `report_pr`, chip shows the number and `unknown`, PR view has no write control for owner and viewer, GitHub link when the record has a url) and `coordinator-journey.spec.ts`: create, goal, task, child, report PR (chip), question, answer, done in under 60 s of user time |

Order and why: M1 first because it is user-visible and needs no runtime change beyond list and an
optional daemon; M2 before M3 and M4 because children cannot exist without it; M3 before M4 so the
UI is built on a stable wire; M5 (queue) needs the start flow (M2), `close_unit` and the latest
`done` (M3) and the page tabs (M4); M6 (PR monitors) needs the `event` messages (M3) and the child
row (M4) and does not use M5's code; M6 is last because the journey joins everything. Each milestone is buildable on the merged ones before it and
leaves main green: no milestone leaves a half-wired request, table or tool. M3 and M5's runtime
parts gate on kind, M1 and M4 on Playwright; M2, M5 and M6 have both because they change behaviour
in both layers. Six is the cap: the shell moved into M4 (it reads M3's questions) so that the two
new features fit without a seventh milestone; the polish matrix (axe, pseudo, RTL, screenshots) is
extended by each milestone for its own pages instead of once at the end (FR-043 holds from M1).

### Per-milestone notes

- **M1.** First failing test opens the coordinator chat. If the area session is missing from the
  snapshot (R1), the milestone publishes it as a `Session` row under a reserved location the project
  tree hides. `CoordinatorView.needs_you` is 0 until M3. The Children and "Needs you" regions render
  their empty states with the text from US3 s6; the tab strip exists from M1.
- **M2.** `CoordinatorCall` is the orchestrator's counterpart of `PeerServe` (research R3, R4).
  `start_flow.rs` is the single start path for workers and coordinators; the 120 s reservation is a
  `placement_reservations` row (migration 0021, data-model.md) and a restart deletes every row. The fake CLI `@tool <name> <json>` trigger is added here and
  documented in the file header comment.
- **M3.** Unit transitions: a session end after a stored `done` leaves the unit `running` (FR-026);
  removal of a coordinator closes its questions `asker gone` and its units `done` (FR-036).
- **M4.** The inbox lists every pending question, "needs you" first; a permission prompt stays on
  the existing attention path and shows only as `waiting_on_user` on the child row.
- **M4.** The shell parts (badge, status bar, Overview group, notification) are pure selectors over
  the snapshot's `questions` (`needsYouQuestions`, `questionsToNotify`, R10) plus one mount point
  each, so they add no wire.
- **M5.** The queue is event-driven (R14): one scheduler task that sleeps on a coalescing wake channel
  and a single deadline for the earliest reservation expiry, never a poll. `next_startable` is the
  only place that chooses a task; the claim is a conditional update (`queued` to `running` where
  still `queued`), so two events at once start one task; a boot step resets claimed tasks with no unit
  to `queued` and links a unit that exists for the task's worktree (the worktree name derives from the
  task id, so a start interrupted by a crash is found, not repeated). The first task checks how the
  local stack's start gate is lowered for the Playwright gate and records it in the ledger (R14).
- **M6.** One poller (R15) reads each distinct open PR once per cycle in batched GraphQL requests
  with the orchestrator's token for the project (#2126); it runs only while a monitor is open.
  `pr_transitions(previous, read)` is pure and table-tested; an event is stored in the same
  transaction as the monitor's new record, and its message key makes a replay a no-op (FR-073,
  FR-077). The coordinator skill (`.claude/skills/coordinator/SKILL.md`) names the new tools
  (queue and PR); the skill shrink stays M20.

## Requirement coverage

| Requirement | Where |
|---|---|
| FR-001, 002 | M1: `ListCoordinators`, `Entity::Coordinator` feed rows, `NewCoordinatorDialog` over `CreateCoordinator` |
| FR-003 | M1 section and state; M4 badge |
| FR-004, 005, 006 | M1 `CoordinatorPage`, header actions, `ChatPane` over `TranscriptView` |
| FR-007 | M1 `coordinatorCauseKey` mapping and scan test; the scan grows each milestone |
| FR-010, 011, 012, 013, 014 | M2 `coordinator_calls.rs`, `placement.rs`, `start_flow.rs`, redaction |
| FR-015 | M3 delivery over the link, kind two-daemon test |
| FR-020..024 | M4 `ListChildren`, `Entity::Child` feed rows, `ChildrenPane`, session view breadcrumb |
| FR-025, 026, 037 | M3 `child_state.rs` and unit rule; shown in M4 (FR-076 ready-to-close flag added in M6) |
| FR-030..039 | M3 migration, services, tools, `AnswerQuestion`, classes |
| FR-040 | M4 `questionsToNotify`, triage, status bar |
| FR-060..063, 065, 067..069 | M5 `queue.rs` (core pure rules, daemon service and scheduler), migration 0023, `ReorderQueueTask`, `CancelQueueTask` |
| FR-064 | M5 coordinator tools and `RoleRow`s |
| FR-066 | M5 `QueuePane`, `Entity::Task` feed rows |
| FR-070, 072, 075, 077 | M6 `pr_watch.rs` (monitors, the shared poller, restore and reconcile), migration 0024 |
| FR-071, 076, 079 | M6 `PrRecord`, `ready_to_close`, `Entity::Pr`, `ChildRow.ready_to_close`, read-only PR view (asserted by `coordinator-prs.spec.ts`: no write control for owner or viewer, GitHub link, viewer) |
| FR-073, 074 | M6 `pr_transitions`, `event` messages (kind in M3), the worker's and coordinator's copies |
| FR-078 | M6 `ci: unknown` with a reason class; one notice per change of reason |
| FR-041 | M1 onward: feed only; a jest test fails on `setInterval` or `setTimeout` loops in `features/coordinators` |
| FR-042, 043 | every milestone: keys in both files, token-only colours, its pages in the matrix specs |
| FR-044 | research R9 list |
| FR-050, 051 | the Gate column; M6 journey |

## Test strategy

| Layer | Covers | Where |
|---|---|---|
| Core unit (table tests) | `choose_daemon` (eligible, health, headroom, tie order), `child_state` precedence, message id and first-answer rules, redaction of daemon names, policy rows, `next_startable` (order, `after`, blocked, selection, `no_capacity` skip, coordinator not `running` gives empty), `task_blocked` key twice for one task, `edge_check` (unknown, cycle), `task_final_state`, `pr_transitions` (edge, head change, no repeat, same reason or review state twice on one head with another between: two events), `ready_to_close` | `micold-core`, `mise run test-core` |
| Store and ws | migration both dialects, conditional first-answer update, conditional task claim, replayed event key, restart, classes `Write` and viewer `forbidden`, link and tool enumerations carry no user-only request (FR-039), start flow refusals and reservation timeout, `CoordinatorCall` as worker and as another coordinator | `crates/micold-daemon/tests/orchestrator` |
| Kind e2e | placement on two daemons, retry, selection refusal, durable messages across resume, `/clear`, restart, queue under capacity, PR monitors against the fake GitHub counting reads | `crates/micold-e2e` suite `coordinator` (`MICOLD_E2E_SUITES=coordinator mise run e2e-kind`) |
| Client unit | `coordinatorCauseKey`, `needsYouQuestions`, `questionsToNotify`, child ordering, store from feed, no timers, mock API | `apps/client/tests` |
| Stack e2e (3 engines) | each page, journey, viewer, phone width | `apps/client/e2e/stack` |
| Existing matrix | axe light and dark, pseudo-locale, RTL, screenshots | `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts`, extended by every milestone for its own pages |
| Quickstart section B | the visual pass in a real browser, before each review | [quickstart.md](quickstart.md) |

## Risks

- **Snapshot lacks the coordinator's area session** (R1): handled by M1's first test and fallback.
- **Orchestrator-served tools change the trust boundary** (R4): `CoordinatorCall` authorizes by the
  caller's session id and role on the link, never by an argument; a test calls it as a worker and
  as another coordinator.
- **kind e2e cost**: one suite `coordinator` with a module per milestone (M2, M3, M5, M6); keep to
  one cluster run per milestone. An unregistered suite fails `scripts/e2e-kind.sh`: M2 registers it.
- **A second start path for queued tasks** could drift from `start_flow.rs`: the scheduler calls
  the same function, never its own create steps (M5 test: a queued and a direct start of the same
  project produce the same unit record).
- **The PR poller and GitHub limits** (R15): reads scale with distinct PRs; a rate limit or missing
  token shows `ci: unknown`, sends no failure event, and the poller backs off to the reset time.
- **Worker bound to one project costs tokens**: a worker's context holds one project only, so a
  task that spans projects needs two workers and a hand-off through the coordinator; the plan keeps
  the binding (FR-010 isolation and permissions) and the cost is the coordinator's second brief.
- **Local stack has one daemon**: two-daemon behaviour is gated on kind, not Playwright (R2).

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Coordinator tools are served by the orchestrator, not the daemon tool server (one new layer, `CoordinatorCall`); one orchestrator-side background loop each for the queue (event woken) and the PR poller (interval, only while monitors are open) | A project-less caller has no project scope and must reach units on any daemon without naming one (FR-013, FR-014) | Extending the daemon's peer relay keeps daemon-qualified refs and a per-project target set (research R3); for the loops: an agent-side or client-side poll multiplies reads by agents (FR-072) and tokens (FR-062) |
