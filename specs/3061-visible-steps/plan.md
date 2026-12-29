# Implementation Plan: The owner sees each step

**Branch**: `claude/project-thread-2xqk4c` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/3061-visible-steps/spec.md`; ledger `autopilot.yml`

## Summary

The worker's flow program already writes a journal at each call. It now keeps the last result of each step there. The daemon reads
the journal, sends what may leave the pod to the orchestrator whenever it changed, and once more when the orchestrator asks for it
at a report. The orchestrator turns it into one view of the task's steps. The rule for a pull request report, the refusal's text and
the card all read that view. No worker makes an extra call.

A pull request report is judged before anything is stored. When a required step has not passed for the commit that GitHub names, the
report is refused with the missing steps, the pull request stays only monitored, and the task stays in Implement as long as that
refusal stands. The project settings get the combined flow from the same code that a start uses.

## Technical Context

**Language/Version**: Rust 1.97 (edition 2021); TypeScript with React Native; Python 3.11 or later, standard library only, for the
flow program (`flow/`)

**Primary Dependencies**: no new crate, npm package or Python package

**Storage**: the orchestrator's database (SQLite and PostgreSQL), one migration `0050_task_steps.sql` with two tables; new keys in the
worker's journal on the daemon's volume ([data-model.md](data-model.md))

**Testing**: `unittest` for the flow program, `cargo test`, the orchestrator suite over real sockets with real daemons and the real
flow program, Playwright on three engines, and browser tests against a real orchestrator (`mise run client-e2e-real`)

**Target Platform**: Kubernetes pods on Linux; the web client on current Chromium, Firefox and Safari

**Project Type**: web service with daemons and a web client

**Performance Goals**: a step's end is on the card within 5 s (SC-003); the settings show the flow within 10 s (SC-008)

**Constraints**: a report is answered within the daemon's 20 s for a call (`ANSWER_DEADLINE`, `platform/mcp/peer.rs`): 3 s for the
steps, 8 s for the commit; no bundle (up to 1 MiB) is read when the board is read; nothing of a command's output leaves the pod

**Scale/Scope**: 27 requirements, 3 stories; five milestones in two pull requests

## Constitution Check

*Checked before research and again after design: same result.*

| Principle | Result | How |
|---|---|---|
| I. Test-First | PASS | Each milestone starts with failing tests and ships end-to-end tests over real sockets, with the real daemon and the real flow program |
| II. Multi-Session | PASS | Steps belong to one start of one task, named by the digest of its stored flow; a daemon reads only the journal of a session's own flow |
| III. Worktree | PASS | Nothing writes into a worktree; the flow program reads commits as it does today |
| IV. Kubernetes, user-owned data | PASS | No new service. State is in the install's database and on the daemon's volume; GitHub is read with the project's own token |
| V. TypeScript client, Rust core | **EXCEPTION** (kept from #3060) | The journal is written by the Python flow program. What a result means, the rule and the state are Rust; client types are generated |
| VI. Linux daemons, web client | PASS | Card, dialog and settings are tested on Chromium, Firefox and WebKit, at 390 px too |
| VII. Documentation | PASS | `docs/user-guide/project-flows.md`, `coordinators.md` and `agent-tools.md` change in the same pull requests |
| VIII. Shared components | PASS | Kit primitives only; the refusal block and the list of mistakes of `StartRefusal.tsx` become shared parts of the feature |
| IX. Domain layout | PASS | Rules in `micold-core/src/coordination/task_steps.rs`; use cases in `coordination/operations/`; `platform` gets texts and one method of the trait `TaskFlows`, and no import of a domain (`check-platform-imports.py`, baseline unchanged) |

## Design

Decisions and rejected alternatives: [research.md](research.md). State: [data-model.md](data-model.md). Interfaces:
[contracts/steps.md](contracts/steps.md) (journal, link, rule), [contracts/tools-and-client.md](contracts/tools-and-client.md)
(refusals, events, client API).

### 1. The flow program keeps results (FR-001, FR-004, FR-005)

`flow/micold_flow/runner.py`. Results are written where `_note`, `_mark` and `_count` are called today, so each call of today's
contract is enough. New journal keys: `began`, `changes`, `planned`, `results`; the step in hand gets `heads` and `clean`
([contracts/steps.md](contracts/steps.md), *Journal*). `results` outlives a new visit; `marks` and `attempts` begin anew as today.

- A result has a `code` with a `value` for each reason that the program itself gives, so that the client can say it in the user's
  language, and a `reason` as text. The output of a command goes into the answer and into `stop.reason` as today, never into a result.
- For a step of `check` or `review` it has the commit of each worktree and whether files were uncommitted. `run` takes the commit
  from before the command, as the mark does. A commit that Git cannot tell gives a result without one.
- An older journal without `results` gets them at the first call from its `marks` and the last entry of its `log`, so a worker
  whose pod was replaced in the middle of a task keeps what passed (SC-007).
- The format stays 1: keys are added, none changes. `flow/tests/bundles/1/` stays as it is and proves the upgrade.

### 2. From the pod to the orchestrator (FR-002, FR-003, FR-010)

- **Read.** `TaskFlows` (`crates/micold-daemon/src/platform/task_flows.rs`) gets `steps(flow) -> Option<String>`;
  `coordination/task_flows.rs` reads the journal into `StepsReport` and writes only that type out again, so `log`, `stop.reason` and
  any unknown key stay in the pod. No journal gives a report in which nothing ran; one without `results` gives none.
- **Push.** New `crates/micold-daemon/src/fleet/orchestrator_link/task_steps.rs`: once a second it looks at the journals of the flows
  that its sessions run by, and sends `ClientMsg::TaskSteps` for each that changed; after linking, and every 60 s, for all. It is sent
  only when the orchestrator's verdict lists `task-steps/1`.
- **Pull.** `ClientMsg::ReadTaskSteps`, answered `OperationResult::TaskSteps`, sent only to a daemon that announced `task-steps/1`.
  The new interface `ReadSteps` in `coordination/daemons.rs` asks it. `report_pr`, `report_done`, `watch_pr` with a task,
  `report_hand_off` and `report_not_ready` ask first, so a result from before the call counts whichever arrives first.
- **Keep.** New use case `coordination/operations/record_steps.rs`: accepted only from the daemon that has the live session of the
  task's unit, for the digest of the task's stored flow, and only when `(began, changes)` is larger than what is stored. It makes the
  view and stores it with its short form for the board. New store `coordination/task_steps_store.rs`. A changed view tells the
  clients as every change of the board does (`messages_changed`).

### 3. What the results mean (FR-001, FR-008, FR-018)

New `crates/micold-core/src/coordination/task_steps.rs`, pure:

- `view(flow, context, report) -> StepsView`: every action and step in order with its state; *left out*, *skipped* and *not reached*
  follow from the flow, the task's facts, the column and `planned` ([data-model.md](data-model.md), *State of a step*).
- `missing(view, repository, commit) -> Vec<MissingStep>`: the rule of FR-008 ([contracts/steps.md](contracts/steps.md), *The
  rule*). Empty for a view without required steps.

A task whose steps are not stored, or whose present daemon did not announce `task-steps/1`, has unknown steps: its reports are
accepted as today (FR-012) and its card says so.

### 4. The report of a pull request (FR-006 to FR-013)

New use case `coordination/operations/judge_report.rs`, called by `report_pr::run`, `watch_pr::run` (with a task) and for each pull
request of `report_done` before `register`, after the checks of today (hold, phase, repository, an earlier part):

1. Unknown steps, no required step, or the commit of the last accepted report again: accept.
2. The worker's daemon is linked: ask it for the steps. No answer in 3 s: `steps_unread`, report again. Not linked (only `watch_pr`
   can meet it): what is stored counts.
3. Read the pull request's commit with `pr_watch::read_batch`, which gets the time limit as an argument. Unreadable:
   `pr_commit_unread`, no step named.
4. `missing` is empty: accept, and `board::reported` stores the accepted commit in its transaction.
5. Else: `Loaded::refuse` in one `board::change`, then `monitor_only` (#2900), which leaves the link of an accepted one alone. The
   answer is `steps_missing`. Nothing of the task's report, its follow-up or its counts was touched before this point.

**The hold.** `Facts` gets `refused`, the pull requests with a standing refusal. In `observe`, an item in Implement with one is read as
not reported (`reported_at` none), so it wants no place in CI, takes none in the line and waits for no checks; the stored
`reported_at` stays and counts at the first look without a refusal. Because the refusal is stored inside `board::change`, a task that
waits for a free place cannot get it in between. A refusal has no effect in another column.

**The end of a refusal** (FR-016) is read from facts at each look, and the row is deleted in the same write: the pull request is
merged or closed, a newer one of its repository was accepted, or the digest is that of another start or the task left Implement for
To do or its end. Acceptance of the pull request itself deletes it in `reported`.

**`report_done`** is stored as today. A pull request that is refused gets `pr_link: "refused"` with the missing steps; when all are,
`reported_fresh` is not called, so the success does not end the task (`board_store.rs`, `linking`).

**At a turn's end** (FR-013) `next` of `unreported_pr` and the body of `worker_idle` name the missing steps. Their request ids, and so
how often each is sent, do not change. `About` gets the standing refusals for it.

**The words** (FR-009): one function in `micold-core` writes the refusal for a worker and for a coordinator, so every caller gives the
same steps and the same ways on.

### 5. The card (FR-014 to FR-018)

`TaskRow` gets `steps` (short form) and `refused_reports`. The whole list is read with `get_task_steps` when the dialog opens and again
when `steps.version` in the row changes, so every open window follows without a reload, and no board carries a long flow.
New `TaskSteps.tsx` (line and dialog), `RefusedReports.tsx`; `Refusal` of `StartRefusal.tsx` is exported. The client compares a
result's commit with `head_full` of the task's newest pull request in that repository, which the snapshot has.

Pictures as text, texts and states: [design/screens.md](design/screens.md). Rules of `docs/development/ui-design-rules.md`:

- **R-CARD-1** (`#cards`): **Steps** is an entry of the card's one menu; the line where the flow stands and the refusal are on the card.
- **R-TYPE-1** to **R-TYPE-4** (`#type-scale-and-roles`): the card gets `caption` lines only; commits, `file:line` and paths in `code`.
- **R-COLOR-2**, **R-COLOR-4** (`#colour-roles`), **R-ICON-1**, **R-ICON-2** (`#iconography`): each state has a word and an icon; a
  status colour means a state only.
- **R-DIALOG-1** (`#dialogs`): the small dialog, `AppDialogScroll`, Close at the right.
- **R-STATE-1** to **R-STATE-3** (`#empty-loading-and-error-states`): unknown steps, loading and a failed read with a way to repeat it.
- **R-SPACE-1** to **R-SPACE-3** (`#spacing-scale`), **R-THEME-1** (`#light-and-dark`).

No deviation; the list opens from the menu, and the spec's assumption says so.

### 6. The project settings (FR-019 to FR-024)

- `fixed_flow` of `operations/start_task.rs` is split: its first part, from the project's repositories to the checked flow, becomes
  `combined_flow` in the new `coordination/project_flow.rs`, which a start and the settings call with the same variables, limits and
  refusals. Mistakes are cut by the same `FlowRefusal::of_mistakes`.
- New use case `coordination/operations/read_project_flow.rs` answers `get_project_flow` with `ProjectFlow`: the combined flow, the
  mistakes, or why it could not be read. It stores nothing and runs only `micold-flow combine`, in the empty environment it has today
  (FR-024). At most two readings run at once in an orchestrator, and each ends within 10 s; a user's repeated presses wait their turn.
- A viewer may ask (`client_api/classify.rs`).
- `ProjectFlowGroup.tsx`, a group of `ProjectCard.tsx` that loads by itself, so the other groups are usable meanwhile. The list of
  mistakes moves out of `FlowRefused` into `FlowMistakes.tsx`, used by both. Rules as in 5, with **R-BTN-1** (`#buttons`) and
  **R-BANNER-1** (`#banners`). Not gated by `useMayChange`.

### 7. Texts in two languages

Every state, reason code, heading and next step is a dotted key in `apps/client/src/i18n/en.json` and `pl.json` (`board.steps.*`,
`board.refusedReport.*`, `settings.project.flow.*`), also run in the pseudo locale (`pseudo.spec.ts`). Shown as they are, as text and never as markup:
names of steps, a project's reason for a skip, a worker's own reason, and a mistake's text, which is that of `check`.

## Requirements and tests

Layers: **F** `unittest` of the flow program; **C** unit test in `micold-core`; **D** daemon test; **S** store and use case tests on both
dialects; **O** `crates/micold-orchestrator/tests/orchestrator/flow_steps.rs`: real orchestrator, real daemon, real flow program, fake
GitHub; **W** Playwright against the mock on three engines; **B** browser against a real orchestrator.

| Requirement | Where | Tests | Milestone |
|---|---|---|---|
| FR-001 | 1, 3 | F: a result for each end of a step, `answered`, a new visit, the fast path and back to Plan; C: each row of *State of a step*; O | M1, M2 |
| FR-002, FR-003 | 2; data-model.md | S: another daemon, an earlier start, a repeat, an older one, a new journal, a new start, removal; O: restart of the orchestrator, a new pod, a lost journal | M2 |
| FR-004 | 1, 2 | F: a command that prints a mark, a variable with a mark; D: the report has neither, also after a stop; the reason is cut | M1, M2 |
| FR-005 | 1 | O: the walk of `flow_worker.rs`, unchanged, fills every step | M2 |
| FR-006, FR-008 | 3, 4 | C: table over every kind of `known`, two repositories, conditions, replace, skip; O: scenarios 1 to 6, 9 to 11, 16 | M1, M3 |
| FR-007 | 4 | C: `observe` with a standing refusal, the line for CI with another task; O: scenarios 7, 12, 13, 14 | M3 |
| FR-009 | 4 | S: each of the three calls; O: scenario 15; C: the text names both ways on; a check that no request of the client changes a refusal | M3 |
| FR-010 | 2 | O: the push is held back in the test, the report counts the result all the same | M3 |
| FR-011 | 4 | O: the fake GitHub fails, then answers | M3 |
| FR-012 | 3, 4 | O: a daemon without the capability, a replacing `worker.md`, a flow that skips `review`; S: a task without a stored flow; F: the journal of format 1 from before | M1, M3 |
| FR-013 | 4 | S: both texts; O: scenario 8, each sent as often as today | M3 |
| FR-014, FR-015, FR-018 | 5 | W: every state, order, two repositories, an older commit, uncommitted, the fast path, a long flow and long names at 390 px, light and dark, both languages, axe; B: a run of the flow program in two windows | M4 |
| FR-016 | 4, 5 | C, S: each end of a refusal; W: visible without opening anything; B | M3, M4 |
| FR-017 | 2, 5 | B: two windows, within 5 s, dialog open | M4 |
| FR-019, FR-020 | 6 | O: `get_project_flow` equals `show --json` over a set of projects; W, B | M5 |
| FR-021 | 6 | O: each folder of `flow/tests/mistakes/`: the same text as the refused start; W | M5 |
| FR-022, FR-023 | 6 | O: no answer, no token, no repository, a viewer, a merged change read again; the project's files and tasks unchanged; W | M5 |
| FR-024 | 6 | O: the test of #3060 that a start runs nothing, over the settings' request | M5 |
| FR-025 | 4 | O: a task whose steps all passed still waits for CI and the approval | M3 |
| FR-026 | O and B above | the first test of `flow_steps.rs` is the acceptance line of the issue | M3 to M5 |
| FR-027 | docs | docs build, link check | M3 to M5 |

**What would catch a regression.** O and B use no stand-in for the daemon, the flow program or the store; only `claude` and GitHub are
stand-ins. B for the card is `flow_steps_e2e.rs` with `apps/client/e2e/task-steps.spec.ts`, for the settings `project_flow_e2e.rs` with
`apps/client/e2e/project-flow.spec.ts`, in the form of `flow_refusal_e2e.rs`. No kind test: nothing here is Kubernetes, image or
chart behaviour. The kind suite `workers`
runs the flow with the fake model (`tests/workers/flow/rules.json`); M3 checks that its walk reports only after the review, and corrects its rules when not.

**Tests that exist** report pull requests with a real daemon and a worker that follows no flow. They would now be refused, rightly. Their
default flow gets `review` skipped with a reason, in one shared fixture; those that are about the flow walk it. M3 changes them and
no expectation.

## Milestones and pull requests

**Two pull requests.** The design ships with the first.

| Milestone | Delivers | Seen when done | Pull request |
|---|---|---|---|
| **M1 Results and the rule** | `runner.py`, `task_steps.rs` in the core with view and rule, the upgrade of an old journal | the tests F and C | PR 1 |
| **M2 To the orchestrator** | the trait, push and pull, capability, migration, `record_steps`, `get_task_steps` | a real worker's steps can be asked for | PR 1 |
| **M3 The report** (US1) | `judge_report`, hold, end of a refusal, `report_done`, `watch_pr`, both turn-end texts, the guide on refusals | the acceptance test of the issue is green | PR 1 |
| **M4 The card** (US2) | line, dialog, refusal, both languages, the guide on the card | a run is followed in two windows | PR 1 |
| **M5 The settings** (US3) | `combined_flow`, `get_project_flow`, `ProjectFlowGroup.tsx`, the guide on the settings | the settings equal `show` and `check` | PR 2 |

The feature flow says one milestone, one pull request. This plan departs from it, as #3060's did, since the owner asks for as few as
sensible. M1 to M4 stay together: M3 without M4 refuses reports that the owner cannot see, and M1 and M2 alone show nothing. M5 shares
only the list of mistakes with them, is useful alone and can be taken back alone, so it does not hold up the P1 stories. The
milestones run one after the other on the branch, each in a fresh unit with its own commits, cheap checks and reviews A and B.

## Risks

| Risk | Answer |
|---|---|
| A right report is refused because a result did not arrive | The daemon is asked at the report; no answer is `steps_unread`, never a missing step |
| Workers that run during the upgrade are held up | An old daemon has no capability: unknown, accepted. A new daemon with an old journal: results from its marks. Test on the journal of format 1 from before |
| The clock of a new pod is behind that of the lost one, and a new journal looks older | Only when the clocks of two nodes differ by more than the age of the lost journal. Then its results are passed over, and the card keeps the last known ones |
| A second per look at files on each daemon | A daemon has a handful of flows; it asks for the time and size of a file and reads it only when one changed |
| `flow/` changes the images | The image check of #3060 runs for `flow/` in CI |
| `runner.py` and `task_steps.rs` read one journal | One example journal per kind of result in `flow/tests/steps/`, written by the flow program's test and read by the core's |

## Project Structure

### Documentation (this feature)

```text
specs/3061-visible-steps/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, autopilot.yml
├── contracts/  steps.md  tools-and-client.md
└── design/screens.md
```

### Source Code

```text
flow/micold_flow/runner.py                              # results in the journal
flow/tests/runner/test_results.py, flow/tests/steps/    # new
crates/micold-core/src/coordination/                    # new task_steps.rs; board.rs (Facts.refused), work_order.rs (capability)
crates/micold-core/src/platform/protocol/               # messages.rs, routing.rs, version.rs
crates/micold-core/src/platform/client_api/             # new task_steps.rs, project_flow.rs; messages.rs, classify.rs
crates/micold-core/src/platform/mcp/errors.rs           # steps_missing, steps_unread, pr_commit_unread
crates/micold-core/prompts/worker.md                    # a report can be refused, and what then
crates/micold-daemon/src/platform/task_flows.rs, server.rs; coordination/task_flows.rs
crates/micold-daemon/src/fleet/orchestrator_link/       # new task_steps.rs
crates/micold-orchestrator/migrations/{sqlite,postgres}/0050_task_steps.sql   # and tests/fixtures/orchestrator/*/v0050.sql
crates/micold-orchestrator/src/coordination/            # new task_steps_store.rs, project_flow.rs,
                                                        # operations/{record_steps,judge_report,read_project_flow}.rs;
                                                        # operations/{report_pr,watch_pr,report_done,report_hand_off,
                                                        # report_not_ready,monitor_unreported,start_task}.rs, daemons.rs, board.rs,
                                                        # board_store.rs, pr_watch.rs, queue.rs, coordinator_calls.rs, unit_supervision.rs
crates/micold-orchestrator/src/fleet/                   # link.rs, directory.rs, directory/for_coordination.rs
crates/micold-orchestrator/src/platform/ws.rs           # the two requests
crates/micold-orchestrator/tests/orchestrator/          # new flow_steps.rs, flow_steps_e2e.rs, project_flow.rs, project_flow_e2e.rs
packages/protocol/src/                                  # generated types, api.ts, RealOrchestratorApi.ts, mock
apps/client/src/features/coordination/                  # new TaskSteps.tsx, RefusedReports.tsx, FlowMistakes.tsx; BoardItem.tsx, StartRefusal.tsx
apps/client/src/features/workspaces/                    # new ProjectFlowGroup.tsx; ProjectCard.tsx
apps/client/src/i18n/{en,pl}.json; apps/client/e2e/     # new task-steps.spec.ts, project-flow.spec.ts; visual/screens.ts
docs/user-guide/                                        # project-flows.md, coordinators.md, agent-tools.md
```

The number of the migration is the next free one when M2 begins.

**Structure Decision**: the existing workspace, by domain. No new crate, package or top-level folder.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| Principle V: results are written by the Python flow program | It alone knows what ran and for which commit, and #3060 has the owner's approval for it (`specs/3060-project-flows/plan.md`). It gets no new duty but to keep what it already finds | The daemon would have to guess a result from the worker's shell calls, or the worker would have to report each step itself, which FR-005 rules out |
