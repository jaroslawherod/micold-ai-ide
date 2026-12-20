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
and M6 it depends on, in **five milestones**, each ending in an end-to-end test (FR-050):

1. Coordinators in the web client: list, create, chat, edit, start again, remove (no worker yet).
2. The coordinator works in selected projects: project-less tools, selection, placement.
3. Durable questions, answers and done reports, with the user's answer path.
4. Children and the "Needs you" inbox in the web client.
5. The shell tells the user, several coordinators, polish matrix, and the full journey.

Technical approach: reuse what exists (the snapshot and live feed, the session view, the link, the
unit store, the peer transport) and add four pure, table-tested functions (`choose_daemon`,
`child_state`, `needsYouQuestions`, `coordinatorCauseKey`), two migrations (`0021`, `0022`), two client request families,
three feed row entities (`Entity` variants), and a scripted-tool trigger in the e2e fake CLI. No new dependency (research R11).

## Technical Context

**Language/Version**: Rust (stable, via mise; core crate `micold-core`, `micold-daemon` hosting the
orchestrator and the daemon); TypeScript 5 with React Native Web (Expo Router) for
`apps/client`; generated types in `packages/protocol`.

**Primary Dependencies**: existing only: serde, schemars, sqlx (any driver: SQLite, PostgreSQL),
tokio, tracing; client: React Native, zustand, Playwright, jest. Latest-version check: none added
(Constitution, Technology constraints); a unit that needs one records the checked version.

**Storage**: orchestrator SQL store (SQLite default on the volume, PostgreSQL optional); migrations
`crates/micold-daemon/migrations/{sqlite,postgres}/0021_units_session_reservations.sql` (M2) and
`.../0022_coordinator_messages.sql` (M3); never edit a shipped migration.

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
│   ├── message.rs        NEW  # message kinds, ids, the store trait, in-memory impl (M3)
│   └── unit.rs                # session_id on the record
└── mcp/{errors.rs,policy.rs,peer.rs}        # rows, RoleRows, redaction of daemon names

crates/micold-daemon/
├── migrations/{sqlite,postgres}/0021_units_session_reservations.sql   NEW (M2)
├── migrations/{sqlite,postgres}/0022_coordinator_messages.sql   NEW (M3)
├── src/orchestrator/
│   ├── coordinator_runtime.rs   # optional daemon: choose (M1)
│   ├── start_flow.rs     NEW    # reserve, worktree, start, confirm, retry (M2)
│   ├── coordinator_calls.rs NEW # CoordinatorCall: authorize, resolve unit, forward (M2)
│   ├── messages.rs       NEW    # question/answer/done service, pointers (M3)
│   ├── db/messages.rs    NEW    # Sql store; db/units.rs: session_id
│   ├── ws.rs, feed.rs, directory.rs   # requests, feed rows, record_unit
└── src/mcp/{tools.rs,server.rs}   # coordinator role routing, messaging tools

apps/client/
├── src/features/coordinators/   NEW   # store, list, CoordinatorPage, NewCoordinatorDialog,
│                                      # ChatPane, ChildrenPane, InboxPane, coordinatorCauseKey.ts, child.ts
├── src/features/{sidebar,attention,overview,navigation,shell}/   # section, badge, triage, status
├── src/i18n/{en.json,pl.json}
└── e2e/stack/{coordinators,coordinator-worker,coordinator-children,coordinator-journey}.spec.ts  NEW
    + fake-cli/claude (@tool trigger)

packages/protocol/src/{api.ts,types.ts,mock/,real/,generated/}   # api methods, applyChanges, mock
crates/micold-e2e/tests/{coordinator/*}  NEW   # kind: tools, placement, messages, restart
docs/user-guide/{coordinators.md,web-client.md,agent-tools.md}
.claude/skills/coordinator/SKILL.md   # M5: names the new tools
```

**Structure Decision**: existing web-application-plus-services layout; the new client code is one
feature directory, the new Rust is split along the existing core (pure) and daemon (I/O) line.

## Milestones

Each is one PR, merged before the next starts. "Gate" is the end-to-end test that would have caught
the milestone's regression and is in the same PR; it is written and observed failing first.

| M | Name (spec steps) | Delivers | FR / US | Gate (e2e) |
|---|---|---|---|---|
| M1 | Coordinators in the web client (W1, W2) | `ListCoordinators`, `Entity::Coordinator` feed rows; `CoordinatorView` with its daemon-free runtime; `placement.rs` `choose_daemon` and `StartCoordinatorSession` with the daemon optional; sidebar section; New dialog; page shell with header actions (edit projects, start again, remove), chat on the coordinator's session; `coordinatorCauseKey` and daemon-free scan; en+pl; light and dark | FR-001..007, 041..044; US1, US2, US7; G1, G6 | Playwright `coordinators.spec.ts` on the local stack with the fake CLI: create, reload, state to `running`, chat echo, edit selection, remove, viewer read-only, scan; first test opens the chat (R1 verification) |
| M2 | The coordinator works in selected projects (M12b, M24 min, M18 flow) | project-less parent and `neighbourhood`; `project_not_assigned`; `CoordinatorCall` serving the seven tools by project-qualified ref; migration 0021 (`units.session_id`, `placement_reservations`); start flow with reservation, retry, `no_capacity`; daemon-name redaction; fake CLI `@tool`; `RoleRow`s | FR-010..014; US5; G3, G4 | `crates/micold-e2e` kind, two daemons (workers placed on both, retry, unselected project refused, other coordinator's unit unreachable) and Playwright `coordinator-worker.spec.ts` (local stack: scripted `create_worktree` and `create_session` in a selected project succeed, unselected refused, no daemon in results) |
| M3 | Durable messages (M6 min) | migration 0022, `messages`, `message_state`, services, tools `ask_coordinator`, `report_done`, `read_inbox`, `answer_question`, `escalate_question`, `close_unit`; pointers; first answer wins; `ListQuestions`, `AnswerQuestion`, `DismissQuestion`, `Entity::Question` feed rows; `child_state` and the unit-transition rule; cross-daemon delivery (FR-015) | FR-015, 030..039; US8; G5 | `crates/micold-e2e` kind: ask, escalate, user answers over the client API, asker gets the answer once across resume and `/clear`, orchestrator restart keeps the question and does not redeliver, second answer `already_answered`, replay and `request_mismatch` |
| M4 | Children and "Needs you" in the web client (W3, W4) | `ListChildren`, `Entity::Child` feed rows (children sorted on the client); children pane (states, order, PR, open transcript, breadcrumb); inbox pane (answer, options, already-answered notice, asker gone, dismiss); coordinator page tabs on a phone | FR-020..026, 032, 044; US3, US4; G2 | Playwright `coordinator-children.spec.ts` with scripted tools: two children, states move within 5 s with no timer, escalate and answer from the page lands in the worker's transcript with the same request id, coordinator-first answer refuses the user |
| M5 | The shell tells the user; polish; journey (W5) | sidebar badge and state, status bar, Overview needs-you group, notification once per question, two coordinators without cross-talk, skill update, docs; axe, pseudo, RTL, screenshots in both themes on three engines | FR-003 (badge), 040, 042, 043, 050, 051; US6, US9; SC-001..008 | Playwright `coordinator-journey.spec.ts`: create, goal, child, question, answer, done in under 60 s of user time; plus the matrix specs |

Order and why: M1 first because it is user-visible and needs no runtime change beyond list and an
optional daemon; M2 before M3 and M4 because children cannot exist without it; M3 before M4 so the
UI is built on a stable wire; M5 last because it joins everything. M3 has no web code and its gate
runs on kind; M2 and M4 have both gates because they change behaviour in both layers.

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
- **M5.** The coordinator skill (`.claude/skills/coordinator/SKILL.md`) names the new tools; the
  skill shrink stays M20.

## Requirement coverage

| Requirement | Where |
|---|---|
| FR-001, 002 | M1: `ListCoordinators`, `Entity::Coordinator` feed rows, `NewCoordinatorDialog` over `CreateCoordinator` |
| FR-003 | M1 section and state; M5 badge |
| FR-004, 005, 006 | M1 `CoordinatorPage`, header actions, `ChatPane` over `TranscriptView` |
| FR-007 | M1 `coordinatorCauseKey` mapping and scan test; the scan grows each milestone |
| FR-010, 011, 012, 013, 014 | M2 `coordinator_calls.rs`, `placement.rs`, `start_flow.rs`, redaction |
| FR-015 | M3 delivery over the link, kind two-daemon test |
| FR-020..024 | M4 `ListChildren`, `Entity::Child` feed rows, `ChildrenPane`, session view breadcrumb |
| FR-025, 026, 037 | M3 `child_state.rs` and unit rule; shown in M4 |
| FR-030..039 | M3 migration, services, tools, `AnswerQuestion`, classes |
| FR-040 | M5 `questionsToNotify`, triage, status bar |
| FR-041 | M1 onward: feed only; a jest test fails on `setInterval` or `setTimeout` loops in `features/coordinators` |
| FR-042, 043 | every milestone: keys in both files, token-only colours; M5 matrix |
| FR-044 | research R9 list |
| FR-050, 051 | the Gate column; M5 journey |

## Test strategy

| Layer | Covers | Where |
|---|---|---|
| Core unit (table tests) | `choose_daemon` (eligible, health, headroom, tie order), `child_state` precedence, message id and first-answer rules, redaction of daemon names, policy rows | `micold-core`, `mise run test-core` |
| Store and ws | migration both dialects, conditional first-answer update, replay, restart, classes `Write` and viewer `forbidden`, link and tool enumerations carry no user-only request (FR-039) | `crates/micold-daemon/tests/orchestrator` |
| Kind e2e | placement on two daemons, retry, selection refusal, durable messages across resume, `/clear`, restart | `crates/micold-e2e` |
| Client unit | `coordinatorCauseKey`, `needsYouQuestions`, `questionsToNotify`, child ordering, store from feed, no timers, mock API | `apps/client/tests` |
| Stack e2e (3 engines) | each page, journey, viewer, phone width | `apps/client/e2e/stack` |
| Existing matrix | axe light and dark, pseudo-locale, RTL, screenshots | `e2e/pseudo.spec.ts`, `rtl.spec.ts`, `screenshots.spec.ts`, extended in M5 |
| Quickstart section B | the visual pass in a real browser, before each review | [quickstart.md](quickstart.md) |

## Risks

- **Snapshot lacks the coordinator's area session** (R1): handled by M1's first test and fallback.
- **Orchestrator-served tools change the trust boundary** (R4): `CoordinatorCall` authorizes by the
  caller's session id and role on the link, never by an argument; a test calls it as a worker and
  as another coordinator.
- **kind e2e cost**: M2 and M3 add suites to `MICOLD_E2E_SUITES`; keep to one cluster run each.
- **Local stack has one daemon**: two-daemon behaviour is gated on kind, not Playwright (R2).

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Coordinator tools are served by the orchestrator, not the daemon tool server (one new layer, `CoordinatorCall`) | A project-less caller has no project scope and must reach units on any daemon without naming one (FR-013, FR-014) | Extending the daemon's peer relay keeps daemon-qualified refs and a per-project target set (research R3) |
