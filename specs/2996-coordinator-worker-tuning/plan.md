# Implementation Plan: A coordinator diagnoses its workers and proposes changes to how they run

**Branch**: `claude/project-thread-256ucw` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

## Summary

The coordinator reads why a worker failed and proposes a change of a worker setting. The proposal is a question in its chat. Once a user confirms it, the
value is written to a new custom resource, `WorkerSettings`, one per project. The listener, which already turns custom resources into pods, reads it when it makes a worker pod. A running pod is never
touched: a scheduling gate on worker pods lets the listener check the values of every *new* pod before it starts (research R2). Only a worker that ran out of memory is started again,
after its turn, through the instance's existing `suspended` field (R4).

Two pull requests: (1) diagnostics, proposals, persistence, memory, CPU, model and effort; (2) start-up script, variables and harness additions.

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript + React Native client.
**Primary Dependencies**: kube, schemars, sqlx, tokio, serde; no new crate.
**Storage**: `WorkerSettings` objects (values in force); SQLite or PostgreSQL (proposals, evidence, changes).
**Testing**: cargo test, listener tests on fakes, vitest and Playwright in `apps/client`, `micold-e2e` on kind.
**Target Platform**: Kubernetes 1.30 or later (scheduling gates stable); Chromium, Firefox, WebKit.
**Performance Goals**: message within 60 s of a kill; confirmed worker back within 240 s; measurements at most 30 s old.
**Constraints**: no right on pods for the orchestrator; one added field on DaemonInstance; 512 KiB of values per project.
**Scale/Scope**: 10 places by default, tens of projects.
No open clarification blocks the design.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Decisions are pure functions in `micold-core`, tested first; each FR has a test layer below. |
| II. Multi-Session | PASS. State is per unit, project and coordinator; a second worker in a turn is an acceptance test. |
| III. Worktree Integration | PASS. No file is written into a worktree; volumes and worktrees stay as #2915 has them. |
| IV. Kubernetes Runtime, User-Owned Data | PASS. Values are custom resources, records are in the cluster's database; no other runtime or service. |
| V. TypeScript Client, Rust Core | PASS. Generated types; states as enums; the client talks to the orchestrator only. |
| VI. Linux Daemons, Web Reach | PASS. Playwright on three engines; cgroup reading stays behind `MemorySource`. |
| VII. Documentation | PASS. FR-036 pages ship in the same pull request as the behaviour. |
| VIII. Reusable Components | PASS. `QuestionCard`, `DiffView`, `SettingsCard` and the `ui/` kit; one new group component. |
| IX. Standard, Domain-Named Layout | PASS. New files stand in the domains `fleet`, `coordination`, `sessions` and `access` of each crate and in `features/coordination` and `features/workspaces` of the client; no new top-level or layer folder. |
| Task size gate | PASS. Thirteen milestones, each cut to one session (*Milestones*). |

Checked again after the design: no change.

## Project Structure

```text
crates/micold-core/src/
├── fleet/daemon_instance/{spec,crd,reconcile,workload}.rs   # reference, limits, status fields, gate, hashes, worker strategy
├── fleet/daemon_instance/worker_settings.rs                 # NEW: kind, effective values, settings hash
├── fleet/provisioning/pod.rs                                # gate, worker.toml beside daemon.toml, files (delivery 2)
├── fleet/facts.rs, platform/memory.rs                       # more measurements, CPU
├── coordination/worker_tuning.rs                            # NEW: checks and states of a proposal, evidence rules
├── coordination/board.rs                                    # BlockCause::WaitingForRoom
├── access/credential_shape.rs                               # NEW: names and shapes of credentials
└── platform/{mcp/tools.rs,client_api/*,protocol/*}          # tools, requests, link messages
crates/micold-daemon/src/
├── platform/{memory,server}.rs, fleet/orchestrator_link/facts.rs   # sampler, held resume
└── sessions/{startup_script,additions}.rs                   # NEW, delivery 2
crates/micold-orchestrator/
├── src/fleet/listener/{executor,store}.rs                   # reads WorkerSettings, opens the gate, status
├── src/fleet/provisioning/worker_settings.rs                # NEW: read, write, fence
├── src/coordination/worker_{settings,proposals,proposals_store,evidence,evidence_store,diagnostics,resize,status}.rs   # NEW
├── src/coordination/{messages,worker_pods,coordinator_calls}.rs
└── migrations/{sqlite,postgres}/0040_worker_tuning.sql      # NEW (next free number at merge)
crates/micold-e2e/tests/workers/{tuning,additions}.rs         # NEW
apps/client/src/features/coordination/{QuestionCard,ProposalBody}.tsx     # ProposalBody NEW
apps/client/src/features/workspaces/WorkerSettingsGroup.tsx   # NEW
deploy/helm/micold/                                           # CRD, rights, workerLimits, kubeVersion
docs/user-guide/{coordinators,projects,kubernetes-install,daemon-templates,agent-tools}.md, .claude/skills/coordinator/
```

**Structure Decision**: decisions in `micold-core` without clock, network or files; the orchestrator and the listener carry them out. Entities: [data-model.md](data-model.md). Interfaces: [contracts/](contracts/).

## Design

### 1. Values in the cluster (FR-026, FR-037 to FR-039)

`WorkerSettings` per project (R1). `spec_of` in `fleet/provisioning/crd.rs` sets the reference on new worker instances; at boot the orchestrator patches it into existing ones. The object is made at the first confirmation and
deleted with the project. It keeps the id of each setting's last change apart from the value (`spec.changes`), so that a removal is as traceable and revertible as a new value (R8). The orchestrator writes it only in `provisioning/worker_settings.rs`. No value is read back from the database.

### 2. From the resource to the pod (FR-017, FR-019, FR-027, FR-028)

`plan()` in `reconcile.rs` gets the effective values, their hashes, whether the pod is placed or gated, and whether another pod of the instance still runs, beside the template. It follows the table in
[contracts/daemon-and-cluster.md](contracts/daemon-and-cluster.md). `rolling()` and `others_rolling` see no difference for a waiting value, so a rollout is neither started nor held up.
A pod that is not placed never waits for a rollout slot. A worker's Deployment uses `RollingUpdate` without surge, and the gate keeps two pods off one volume, so a pod stuck `Terminating` on a lost node does not keep the worker away (R2). The same functions for effective values are used by the diagnostics,
so what is shown is what is applied. Coordinators' pods get no gate and no reference and keep `Recreate`.

### 3. A worker that ran out of memory (FR-028 to FR-030)

`worker_resize.rs`, driven per unit beside `worker_pods.rs`, durable in `worker_pods.resize`:

1. It starts when the last failure is an out-of-memory kill under a smaller limit than the memory in force: at a confirmation, and at a later kill. A unit that is over is left alone.
2. `holding`: `WorkerHold`; `busy` waits for the end of the turn. A worker whose container was killed is held already (R5).
3. `suspending`: `suspended = true`, until the instance is `Suspended` and `status.podName` is empty; the gate keeps the new pod back until the old one has ended (R2).
4. `starting`: `suspended = false`. The gate lets the pod through with the values in force. The existing path resumes the session; `LadderCause::Rollout` spends no attempt; `worker_back` is sent.
5. `waiting_for_room`: any new pod that asks for more memory or CPU than the last bound one (`status.wanted` against `applied`), not placed for want of room (`Unschedulable`, or `QuotaExceeded` with no pod at all) within the relink bound: `BlockCause::WaitingForRoom {size}` and one message, in one
   transaction. The absence check of #2915 (`BlockCause::Unreachable`) skips a row in this state. Placed: the item gets its phase back. A revert changes the resource, and the listener replaces the pod that is not placed.

A failure at any step leaves the row, and the driver goes on from it after a restart. The daemon holds without a time limit, so step 1 always ends in a hold with a restart, or in `go`; while the reason for the restart is not known and a larger value waits, the hold stays (R5).

### 4. Diagnostics and evidence (FR-001 to FR-005, FR-040)

`worker_evidence.rs` takes the listener's status and the daemon's facts, writes evidence, the last failure and the peak on the worker's row, and stores the message in the same transaction. Repeats while the message is unread only
count. `worker_diagnostics.rs` puts row, facts, values and `worker_status` (R13) together and masks with `sessions/secret_mask.rs`. Texts name the unit and task, never a daemon.
Where a message of #2915 (`worker_start_failed`, `worker_unreachable`) or #2995 (`worker_interrupted`) covers the event, it gets the reason and `worker_failed` is not sent.

### 5. Proposals (FR-006 to FR-016, FR-018, FR-020, FR-025, FR-033)

The pure checks of the data model run in `propose_worker_setting` and again at the confirmation. Insert, replacement, the closing of the old question and the audit entry are one transaction; the unique index decides between calls at the same moment.
`answer_worker_proposal` follows R8. `user_only` gets the new event type, so the coordinator's `answer_question` is refused, and `answer` refuses free text for a proposal. A removed coordinator, or one that loses the project, has its open proposals withdrawn.
`worker_settings::choice` decides model and effort of a start (R10); a confirmed project value goes before the coordinator's worker default of #2811 and before the worker default of Settings (#2992).

### 6. Changes and revert (FR-031, FR-032)

Each confirmation and revert writes `worker_changes`, through one row in `worker_settings_writes` while it is under way. A change can be reverted when `spec.changes` still names it, whether it wrote a value or removed one. A revert restores the value before with its `aboveLimit` mark, or no value, and goes through the same write, limits and audit as a confirmation, without a proposal.

### 7. Client (FR-008 to FR-010, FR-031, FR-034)

From `ui-design`, by [ui-design-rules.md](../../docs/development/ui-design-rules.md):

- *Proposal*: `ProposalBody` inside `QuestionCard`, in `ChatQuestions` and `InboxPane`. A flat card (`R-CARD-1`, #cards). Decline is `text`, Confirm `tonal` (`R-BTN-1`, `R-BTN-2`, #buttons): the composer's Send stays the only primary. The limit is an
  `AppBanner tone="warning"` (`R-BANNER-1`, #banners). Note: `AppTextField` (`R-INPUT-1`, #inputs) without a send button. Long texts: `FoldToggle`, then `features/review/DiffView.tsx`, for which the server sends a `FileDiff`.
- *Settings*: `WorkerSettingsGroup` beside the other project groups, not in the save form of `ProjectSettingsEditor`; `SettingsCard`, one gap in the list (`R-LIST-1`, #lists; `R-SPACE-1..3`, #spacing-scale). Marks have words (`R-COLOR-2`, `R-COLOR-4`, #colour-roles). Revert is `text`, in place.
- *Type and shape*: `R-TYPE-1..4` (#type-scale-and-roles), `R-SHAPE-1` (#radius-and-elevation).
- *States* (`R-STATE-1..3`, #empty-loading-and-error-states): loading in place, an error stays with the card, an empty list is one line, a viewer sees no buttons, a closed or replaced proposal loses them and says that nothing changed.
- *Narrow*: values, rows and buttons stack; code wraps; targets of 40 px (`R-DENS-1`, #density).
- A mockup of both, wide and narrow, comes before the code. No deviation from the rules is needed. If the folded-out diff is too cramped in the chat's 35% height, raising that cap is a question to the user.

Labels are catalogue keys in `en` and `pl`, not the stored option strings.

### 8. Script, variables, additions (FR-021 to FR-024), delivery 2

As R12. `startup_script.rs` runs the script with a limit of 10 minutes, ends its process group, keeps 4 KiB of masked output, and lets sessions start whatever the result. `additions.rs` lays out the plugin directory anew at each start, leaves out names that the harness
repository has and reports them as `not_in_effect`. The hook guard is a subcommand of the daemon binary. `credential_shape.rs` refuses credentials in every text and value, before anything is stored or logged. In delivery 1 these settings answer `not_supported_yet`.

## Requirements to design

| Requirement | Where | Proved by |
|---|---|---|
| FR-001, FR-002, FR-004 | Design 4, agent-tools | orchestrator tests; masking unit tests |
| FR-003, FR-040 | Design 4, `worker_evidence` | core (counting, expiry), store tests on both databases |
| FR-005 | Design 4, messages | orchestrator tests with a fake clock; e2e |
| FR-006, FR-011, FR-012 to FR-014, FR-018, FR-025 | Design 5, checks | core unit tests per rule; store test with calls at one moment |
| FR-007 | Design 5, R8 | orchestrator test on fake cluster (no write); e2e snapshot |
| FR-008 | Design 5, client-api | permission and tool-list tests; Playwright viewer |
| FR-009, FR-010 | Design 7 | vitest, Playwright |
| FR-015, FR-016 | Design 5, R8 | orchestrator tests: failure and restart at each step |
| FR-017, FR-019 | R9, effective value | core unit tests; chart tests |
| FR-020 | R10 | core and orchestrator tests |
| FR-021 to FR-024 | Design 8, R12 | daemon tests; e2e of delivery 2 |
| FR-026, FR-037, FR-038, FR-039 | Design 1, contracts | CRD test (`tests/daemon_instance_crd.rs`), chart rights test, e2e steps 5 and 6 |
| FR-027, FR-028 | Design 2, 3 | `reconcile.rs` unit tests, `tests/listener_reconcile.rs`, held-resume tests, e2e steps 4, 8, 9 and 11 |
| FR-029, FR-030 | Design 3 | `tests/orchestrator/worker_pods/` with fake instances, among them one without a pod under a used-up quota |
| FR-031, FR-032, FR-033 | Design 6 | orchestrator tests (also removal and revert to no value), Playwright, e2e step 10 |
| FR-034 | Design 7 | catalogue and lint tests, `ui-review` |
| FR-035 | quickstart | `micold-e2e` |
| FR-036 | Documentation | docs build; review |

## Test strategy

- **Core unit**: effective values, hashes, `plan()`, checks and states of a proposal, evidence rules. Most rules live here.
  `plan()` has one test per row of the listener's table. Among them: a gated pod whose template hash differs while `others_rolling` is at the limit, and behind a failed rollout; the same pod found with no room, and no pod at all;
  template missing and invalid with the same and with other values; the gate against another pod that runs, has ended, is `Terminating` before and after its time; a placed pod with each hash differing.
- **Orchestrator**: stores on SQLite and PostgreSQL. The write of R8 with a fault at each step (before the write, after it with the answer lost, before the closing transaction), each for four changes: a new value, a removal, a revert to the value
  before, a revert to no value. Each ends as stored with its change and revertible, or as not written. A removal does not read as changed in the cluster; an administrator's edit and removal do.
  The resize driver with fake instances, restarted at each step. The answer to a held resume: with the listener down and a larger value waiting no *go* comes, however far the fake clock runs; it comes with a reason other than memory (also a container end with exit code 0), and with a revert;
  a reason from an earlier restart does not count. The fake cluster learns `RollingUpdate` without surge and a pod that stays `Terminating`.
- **Daemon**: sampler, held resume, hold against a turn that starts at the same moment; script and additions.
- **Client**: vitest and Playwright; the visual pass is `ui-review` at its four variants.
- **End to end per milestone** (constitution I): each milestone has its own case, over a real orchestrator and daemon on sockets, or on kind where the behaviour is Kubernetes' or the chart's.
- **kind**: [quickstart.md](quickstart.md). Each e2e must fail without the change (FR-035).
- Upgrade: a worker made before this change gets the reference, the gate and the values at its next pod.

## Documentation

`coordinators.md` (diagnostics, proposals, *A restart*), `projects.md` (worker settings, list, revert), `kubernetes-install.md` (limits, Kubernetes 1.30, CRD, the worker that waits while the listener is down), `daemon-templates.md` (what a project value is beside a template; the strategy of a worker's Deployment, which the page names as `Recreate`), `agent-tools.md`, and the coordinator skill. No new page.

## Milestones

The constitution's task size gate asks for work that one session finishes in about 150 tool calls. Each milestone is one such unit, reviewed on its own and with its own tests green; it hands over through the ledger and a commit.
A delivery is one pull request that collects its milestones. The tasks unit splits a milestone further if its tasks show that it does not fit.

| | Content | Done when | Needs |
|---|---|---|---|
| **Delivery 1** | one pull request | | merges after #2995 |
| M1 Values in the cluster | kind `WorkerSettings` with `changes`, reference on instances (new and existing), `workerLimits`, effective values, chart: CRD, rights, values | core, CRD and chart tests | |
| M2 The gate | gate, hashes, worker strategy, `plan()` table, executor, `applied` and `wanted`, fake cluster | `reconcile.rs` and `listener_reconcile` tests; a worker starts on kind as before | M1 |
| M3 Measurements | `lastTermination`, `restarts`, daemon sampler and facts, evidence store, `worker_failed` | core, daemon and store tests | M2 |
| M4 Diagnostics | `worker_status` on what main has, `get_worker_diagnostics`, `list_worker_settings` (values, limits, evidence), masking | orchestrator tests | M3 |
| M5 Proposals | checks, store, tools, the question, decline, withdraw, replace | core rules, store tests on both databases | M4 |
| M6 Confirmation | the write of R8 with fence and settling, `worker_changes`, audit, answers to the coordinator | fault tests for a value and a removal | M5 |
| M7 Changes, revert, model and effort | list of changes, revert, "changed in the cluster", outdated proposals, `choice` | fault tests for both kinds of revert, orchestrator tests | M6 |
| M8 Resize and room | held resume, `WorkerHold`, resize driver, `WaitingForRoom`, `worker_back` | driver restarted at each step; listener-down test | M7 |
| M9 Client and docs | mockup, `ProposalBody`, `WorkerSettingsGroup`, catalogues, user guide, coordinator skill | vitest, Playwright, `ui-review` | M7, M8 |
| M10 #2995 and the proof | `worker_status` and the notice on #2995, *interrupted* after a resize, e2e steps 1 to 11 | e2e on kind | M9, **#2995** |
| **Delivery 2** | one pull request, after delivery 1 | | |
| M11 Script and variables | proof of the CLI (R12), `credential_shape`, config Secret, script, variables | daemon and listener tests | delivery 1 |
| M12 Additions | instructions, skills, hooks with their guard, MCP servers, `not_in_effect` | daemon tests | M11 |
| M13 Client, docs, proof | texts and diffs of the new settings, docs, e2e | e2e on kind, Playwright | M12 |

M1 to M9 are built and reviewed on the branch while #2995 is open. FR-020 is decided by the user (ledger D12, D13) and sits in one function (R10).

## Risks

| Risk | Answer |
|---|---|
| Worker pods wait while the listener is down (R2) | documented; the diagnostics show `starting`; the listener's restart opens the gate |
| #2995 chooses another message or status shape | one seam (`worker_status`), all in M10 |
| Memory is short on the node after a raise | FR-030: waiting for room, revert |
| A node is lost while a value waits (R2) | `RollingUpdate` without surge: the new pod does not wait for the stuck one; unit tests, `listener_reconcile` and e2e step 9. If the storage does not let go of the volume, the worker is reported as unreachable and the user can discard it, as today (#2915 FR-034) |
| Two pods of one worker at a time, now that `Recreate` is gone | the gate opens only when no other pod still runs; a unit test per state of the other pod |
| The listener is down after an out-of-memory kill (R5) | the resume stays held, the diagnostics say so; it goes on when the listener is back or the value is reverted |
| `WorkerHold` lost on the link | the request is repeated; the daemon's answer is the same each time |
| `--plugin-dir` does not do what is needed | proved first in M11, fallback in R12 |
| Migration number taken by another branch | the next free one at merge |

## Complexity Tracking

No violation to justify.
