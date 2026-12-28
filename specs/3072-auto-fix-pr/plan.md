# Implementation Plan: Workers fix failed checks and merge conflicts automatically

**Branch**: `task-d96d1dbc` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

## Summary

The board's rules in `micold-core` decide, for a failed check or a conflict that the worker was not given yet, between today's return (ON) and a hold that waits for the user (OFF). The hold is a blocked mark with a stored record of its trouble and one question to the user, written and answered in the board's own transaction. The value is a column of the coordinator with an override on the task; it reaches the worker's instructions with the work order and its messages as a sentence. The same work closes three gaps of ON: a re-report with the same conflict, a conflict that comes back on a commit, and one that appears in IMPLEMENT.

Decisions: [research.md](research.md). State: [data-model.md](data-model.md). Interfaces: [client-api](contracts/client-api.md), [agent tools and events](contracts/agent-tools-and-events.md), [daemon order](contracts/daemon-order.md).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript with React Native Web
**Primary Dependencies**: existing only (sqlx, serde, schemars, react-native-paper)
**Storage**: PostgreSQL or SQLite, migration `0042` in both dialects
**Testing**: `cargo test`, client unit tests, Playwright (`apps/client/e2e`)
**Target Platform**: Linux daemons and orchestrator; Chromium, Firefox, Safari
**Project Type**: Cargo workspace and web client
**Performance Goals**: a changed value shows on held tasks within one minute (SC-005): the board runs right after the change
**Constraints**: no new GitHub request (one more field in the existing query); an older daemon or client keeps working
**Scale/Scope**: about 8 Rust modules, 4 client components, one pull request

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | each design part starts with its failing test; two end-to-end tests over real sockets (*Test strategy*) |
| II. Multi-Session | PASS | the record is per task, the held value per `TaskId`; nothing is shared by sessions |
| III. Worktrees | PASS | no worktree operation changes |
| IV. Kubernetes, user-owned data | PASS | state in the existing database; nothing new leaves the cluster |
| V. TypeScript client, Rust core | PASS | rules in core; types generated; a hold without trouble cannot be built |
| VI. Linux, web reach | PASS | kit controls only, checked in the existing browser matrix |
| VII. Documentation | PASS | user guide in the same pull request |
| VIII. Reusable UI | PASS | `ChoiceGroup`, `AppText`, `AppBanner`, `QuestionCard` reused, `ChoiceGroup` extended with `disabled`; no new primitive |
| IX. Standard layout | PASS | domain `coordination`; the answer is one operation file, entry points only translate, the rules are a step function in core |

Checked again after the design: no change, no violation.

## Project Structure

```text
specs/3072-auto-fix-pr/   plan.md research.md data-model.md quickstart.md contracts/

crates/micold-core/
  prompts/worker.md, prompts/coordinator.md
  src/coordination/board.rs                 # facts, observe, judge, returning, absorb, apply_to
  src/coordination/board/trouble.rs         # NEW: trouble, record, transitions; tests beside it
  src/coordination/board/decision.rs        # ReviewClock stands while held
  src/coordination/pr_monitor.rs            # baseRefName
  src/coordination/role_prompt.rs           # {{fix_rule}}
  src/coordination/work_order.rs            # auto_fix on the order and on WorkspaceAccess
  src/platform/client_api/{messages,classify}.rs
  tests/role_prompt_contract.rs             # extended: ON, OFF, no value
crates/micold-orchestrator/
  migrations/{postgres,sqlite}/0042_auto_fix.sql   # NEW
  src/coordination/board_store.rs           # load, step, store, ask and close in the transaction
  src/coordination/board.rs                 # messages, refusals, report answers
  src/coordination/auto_fix.rs              # NEW: the two setters, value of a location
  src/coordination/operations/answer_go_ahead.rs   # NEW
  src/coordination/operations/answer_question.rs   # dispatch; user_only text
  src/coordination/{messages,decisions_store,queue,queue_store,pr_monitors_store,coordinators_store,unit_supervision}.rs
  src/fleet/directory.rs                    # `for_task`; the value in location and workspace orders
  src/coordination/worker_pods.rs, src/coordination/operations/create_worktree.rs   # name the task of a start
  src/platform/ws.rs
  tests/orchestrator/auto_fix.rs            # NEW
  tests/hold_and_first/auto_fix_e2e.rs      # NEW
crates/micold-daemon/
  src/coordination/{work_orders,held_fix_rule}.rs  # held_fix_rule NEW
  src/platform/state.rs                     # role_prompt_launch_for, WorkspaceHold, end_task
  tests/mcp_binding_spawn.rs
apps/client/src/features/coordination/
  AutoFixSwitch.tsx, TaskAutoFix.tsx, GoAheadBody.tsx   # NEW
  desk/DeskHeader.tsx, BoardItem.tsx, QuestionCard.tsx, board.ts
apps/client/e2e/coordinator-auto-fix.spec.ts # NEW; playwright.real.config.ts
packages/protocol/src/{api.ts,real,mock}       # setters, rows, question
docs/user-guide/{coordinators,agent-tools}.md
.claude/skills/coordinator/SKILL.md
```

## Design

### 1. Rules (core)

`trouble.rs` has two pure functions: the trouble of now (data-model.md, *What is trouble now*) and the next record (*Transitions*). `observe` calls them for CI and REVIEW/SHIP before `returning`.

- `returning` keeps its order (new commit first, then all causes) and takes the part of the trouble that may return: all with ON, the covered part with **Go on**, none otherwise. Reviews and the owner's `Changes` are independent of it. `behind` is skipped while held.
- `blocks` adds `GoAhead` in the three held states; `movable` then stops a forward move, `gate` answers `Blocked`, the slot stays.
- `judge`, `forget` and the conflict told in IMPLEMENT: R3 to R5.
- `absorb` puts `uncounted` on the item; `apply_to` reads it.
- `ReviewClock::tick` stands while the item has `GoAhead`, as while it has no slot.
- An item that a user holds: the record shrinks or ends as usual, an open question follows the trouble, no first question is asked (`Unasked`), a return waits as today.

### 2. Board transaction (orchestrator)

`facts_in` reads the coordinator's value, the override, the record, and `checks`, `conflict_unknown`, `base` of each pull request. `step` writes the records, evidence and forgotten conflicts back. `change_beside` then, in the same transaction: stores the question that is asked, escalated; closes the one that is over; collects for `tell` the holds that began and ended (with the outcome), and the conflicts to tell. `advance` counts a changed record as a change.

- `tell_mark` sends the coordinator's `item_blocked`; its key has the hold's `since`, so the next question of a hold tells nothing.
- `bounce_limit` is untouched: it exists only in IMPLEMENT, a hold only in CI and REVIEW/SHIP.
- `returned_body` builds the text for conflicts, both kinds together, `cleared`, `go_ahead` and `rule`; `report_answer`, `tell_resumed` and the two refusals use the same helpers.
- `go_ahead_ended` is written in the board's own transaction through `loaded.told`, as the messages of an order on hold are: the outcome is known only there, and a crash cannot lose it.
- What a worker is told of trouble rests on the stored `returned` and `told` of the record (data-model.md), not on the live read: `moved` stores them with the move, `returned_body` and the failure log take the pull requests, checks, links, conflict, base, `go_ahead` and `cleared` from them, for `returned`, for `resumed` and for the message after the question about too many failed checks. So a return during a rerun still names its checks, and `tell_again` and `tell_missed` build the same body under the same key. Live reads stay the source for reviews, `behind` and the `*_still_*` causes, and for a task without a stored `returned` (one returned before the upgrade).
- `unit_supervision` parks a unit whose task has the mark, so no `stuck`.
- `close_questions` skips `go_ahead` questions (R6).

### 3. Answers and settings (orchestrator)

`answer_go_ahead` (R7) returns the question's row and the pointers. The user's name and role come from the socket as for a decision (`decide_as_user`); `ws.rs` passes them for `answer_question`. The stored answer is a quiet message, so the row shows who answered what; the worker reads the return, not the answer.

`auto_fix.rs`: `set_coordinator_auto_fix` and `set_task_auto_fix` compare, store and audit in one transaction and run the board, then wake the feed and send the location orders of the affected running workers again (contracts/daemon-order.md). Only `ws.rs` calls them. `decide` refuses an approval with `WaitsForGoAhead`.

### 4. Instructions

Orchestrator: the value in force of the task at the location, read when the order is built. At the first start no unit is recorded yet, so the start names its task: `InProcess::for_task(id)`, new, beside `working_for`. `on_a_daemon` sets it from `claimed`, `worker_pods.rs` from its row's `task`. Resume, reconnect and `Hold::Change` find the task through the unit at the location. None for a location without a task. A value changed between the first order and the recording of the unit reaches the instructions at the next start or resume; until then the `rule` of the messages holds. Daemon: `held_fix_rule.rs` holds it by task; `role_prompt_launch_for` passes it to `RoleFacts`. Texts: contracts/agent-tools-and-events.md, *Role instructions*.

### 5. Client

Rules of `docs/development/ui-design-rules.md` that apply:

| Element | Built from | Rules |
|---|---|---|
| Switch row in `DeskHeader`, outside the condition that hides `CoordinatorModels` on a phone | Paper `Switch` as in `features/fleet/DaemonSettingsSection.tsx`, `AppText` body label that wraps, `spacing.sm`, at least 40 px high | `R-SPACE-1..3` (#spacing-scale), `R-TYPE-1`, `R-TYPE-2` (#type-scale-and-roles), `R-DENS-1` (#density) |
| Override on `BoardItem` | `ui/ChoiceGroup.tsx`, three choices, muted label; it gets a `disabled` property (new) for saving and for viewers; not on an ended task | `R-SPACE-1..3`, `R-TYPE-4`, `R-DENS-1` |
| Question | `QuestionCard` with `GoAheadBody` (links as in `PrChip`, `TextLink`); **Go on** then **Leave it**, both tonal; no own words | `R-CARD-1` (#cards), `R-BTN-1`, `R-BTN-2` (#buttons) |
| Blocked line | `Mark` and `BLOCK_KEY`; icon and words | `R-COLOR-2`, `R-COLOR-4` (#colour-roles) |
| Saving, failing, late answer | control disabled while it saves; back to the stored value with an `AppBanner` above; a late answer shows what happened (`onLate`) | `R-STATE-2`, `R-STATE-3` (#empty-loading-and-error-states), `R-BANNER-1` (#banners) |
| Viewer | visible, disabled (`useMayChange`); no buttons on the card | |

`ui-design` listed no deviation. It asks for a mockup of the header row (wide, phone with and without a waiting question) and of the override on a card before their code; that is the first client task. `R-MENU-1` does not apply: there is no menu (R11). Presses: header switch 1; override on a phone 3 (menu, board, choice).

New strings go in every locale file under dotted keys (`coordinator.autoFix.*`, `board.block.goAhead*`, `question.goAhead.*`).

## Requirements to design

| Requirement | Where | Tested by |
|---|---|---|
| FR-001, FR-002, FR-005 | data-model *columns*, Design 3 | T3, T6 |
| FR-003 | client-api *Requests*, *Rows*; Design 5 | T3, T7 |
| FR-004, FR-006, SC-006 | no tool, no other value; agent-tools | T4 |
| FR-007 | agent-tools `list_queue` | T4 |
| FR-008, FR-012 | Design 1 and 2, data-model *Transitions* | T1, T2 |
| FR-009 | R4 | T1, T2 |
| FR-010 | R5 | T1, T2 |
| FR-011 | R3 | T1 |
| FR-013, FR-016 | Design 1 | T1, T2 |
| FR-014 | R6, client-api `answer_question` | T1, T2, T7 |
| FR-015 | R7, classify, `user_only` | T3, T4 |
| FR-017, FR-018, FR-019 | data-model *Transitions* | T1, T2 |
| FR-020 | R8 | T1 |
| FR-021 | agent-tools *To the coordinator* | T2 |
| FR-022, FR-023, FR-025 | Design 4 | T5 |
| FR-024 | R9, daemon-order | T5, T6 |
| FR-026 | agent-tools *The rule* | T2, T5 |
| FR-027, FR-028, FR-029 | Design 3, *Transitions* | T1, T3 |
| FR-030 | R3, Design 1 | the existing suites stay green, T1 |
| FR-031 | *Documentation* | review |
| FR-032 | data-model *Audit actions* | T3 |

## Test strategy

- **T1, core unit** (`board/trouble.rs`, `board/returns.rs`): every row of *Transitions*, sticky trouble on pending and unreadable, same or less, two pull requests, one new commit after **Go on**, requested changes with trouble, hold and resume, merging, behind while held, conflict cleared and back, stored evidence with a "behind" head, the review clock. A replay test: the same facts twice give the same record and nothing to ask or tell.
- **T2, orchestrator with a store** (`tests/orchestrator/auto_fix.rs`, SQLite and PostgreSQL as the store suite does): questions stored, replaced and closed in the transaction; messages to worker and coordinator exactly once, also after a boot; refusals; a worker session stopped while held keeps the question. **Go on** and a switch to ON while the check re-runs: the message and the failure log name the check. A stop between the commit and the telling, for a **Go on** return, a conflict in IMPLEMENT and `go_ahead_ended`: after the boot the body, not only the key, is complete. Return, fix, accepted report, hold, resume: `resumed` names no old check. Requested changes with trouble: `cleared` is `true` with ON and after **Go on**, else `false`.
- **T3, client API** (same file and `ws_board_contract.rs`): roles, unchanged values, audit entries, two answers at once, an answer against a clearing read, an approval refused, migration defaults, restart.
- **T4, tools**: the schemas of all coordinator and worker tools have no such argument; `answer_question` and `escalate_question` refused; `list_queue` shows the value.
- **T5, instructions**: `tests/role_prompt_contract.rs` for ON, OFF and none; `mcp_binding_spawn.rs` for the launch arguments of start, resume and respawn with an order that carries only the value, and an older order; `for_task` on both start paths (own pod and shared daemon) puts the value into the first order, before a unit exists.
- **T6, end to end** (`tests/hold_and_first/auto_fix_e2e.rs`, in the target `hold_and_first`: real orchestrator and linked daemon over sockets, GitHub answers from the existing `fake_github`), one part per milestone:
  - M1: with nothing touched a conflict returns the task and the worker reads the method.
  - M2: both values are set over the socket, read by the coordinator, and survive a restart of both.
  - M3: with OFF a failed check asks and **Go on** returns.
  - M4: switching to ON returns a held task and closes its question.
  - M5: a task set to OFF before its first start starts its worker with the OFF instructions; after a change the resumed worker has the new ones.
  - M6: the web export against the real orchestrator and daemon (`playwright.real.config.ts`, started by a Rust test as `worker_tuning_e2e.rs` does).
- **T7, client**: unit tests of the card, switch and choice; `coordinator-auto-fix.spec.ts` with keyboard, touch and viewer; the geometry gate at 360 px; screenshots before and after for the pull request.
- By hand: [quickstart.md](quickstart.md) B.

## Documentation

`docs/user-guide/coordinators.md`: *Board* (override, blocked cause), *Needs you* (question, two answers, how to change one's mind after **Leave it**), *In the web client* (switch, what a running worker gets when it changes), *Approval and merge* (approval while held). `docs/user-guide/agent-tools.md`: *The coordinator's task queue*, *Pull requests the runtime watches*, *Who answers first*, *Refusal codes*. No new page.

## Milestones

One pull request at the end; each milestone is a set of commits that builds and passes its tests. Each has its end-to-end test (Constitution I). Tasks: [tasks.md](tasks.md).

1. **M1 ON without gaps**: migration of `trouble` and `base`, rules, evidence, base branch, messages and refusals for conflicts, the stored `returned` and `told` (US1).
2. **M2 the two values**: the two columns in the same migration file, client API and `packages/protocol`, setters, audit, `list_queue` (US3).
3. **M3 the hold and the answer**: OFF rules, question, answers, coordinator `item_blocked`, rule in messages (US2).
4. **M4 changes while work runs**: the remaining transitions, question replaced and closed, `go_ahead_ended` (US5).
5. **M5 instructions**: order, daemon, templates, coordinator prompt and skill (US4).
6. **M6 client and docs**: mockup, controls, question, blocked line, real-backend scenario, user guide (US2, US3).

## Risks

| Risk | Answer |
|---|---|
| A held task is returned by a path outside `returning` (exchange, resume, `Behind`) | a held task has no `want`; a property test over random fact sequences: OFF and no **Go on**, no change request, no new commit: no return |
| A stale read clears the mark | only a read since the report counts, and unknown keeps it |
| An order that only carries the value books tasks that were not booked before | T5 checks git's environment of such a session; `Hold::Change` failures are logged only |
| Exhaustive matches on `BlockCause` and `Judged` in other crates | the compiler finds them; the client's `BLOCK_KEY` is a typed record |

## Complexity Tracking

None.
