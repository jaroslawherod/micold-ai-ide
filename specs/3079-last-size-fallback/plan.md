# Implementation Plan: A worker waiting for room can go on at its last size

**Branch**: `task-1f5e7c99` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

## Summary

A user lets one waiting worker go on at the size of its last pod. The choice is a part of the worker's row. The driver of
its pod carries it to the cluster as one flag on the `DaemonInstance`, which holds no size: the listener takes the size
from what it already keeps in `status.applied`. The flag goes when the worker is back, so each later pod asks for the
value in force. An open proposal for a larger size says "no room" or "not known", from the instances' status alone.

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript + React Native client.
**Primary Dependencies**: kube, schemars, sqlx, tokio, serde; no new crate or package.
**Storage**: `spec.keepLastSize` on `DaemonInstance`; one JSON column on `worker_pods` (SQLite and PostgreSQL).
**Testing**: cargo test (core, orchestrator over sockets, listener on fakes), jest and Playwright in `apps/client`, `micold-e2e` on kind.
**Target Platform**: Kubernetes 1.30 or later; Chromium, Firefox, WebKit.
**Performance Goals**: back within 240 s of the choice (SC-002); the answer about room at most 60 s old, read within 5 s.
**Constraints**: no new right on the cluster (FR-021); an instance holds no size (#2996 FR-038).
**Scale/Scope**: 10 places by default, tens of projects.
No open clarification.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. The rules are pure functions in `micold-core`, tested first; each FR has a test layer below; each milestone ends with a test over real sockets, M2 with one on kind (a pod's size is the cluster's behaviour). |
| II. Multi-Session | PASS. The choice is in the row of one unit; that a second waiting worker stays as it is, is a test. |
| III. Worktree Integration | PASS. No worktree, file or volume is touched. |
| IV. Kubernetes Runtime, User-Owned Data | PASS. Pods only; state in the custom resource and the cluster's database; nothing leaves the cluster. |
| V. TypeScript Client, Rust Core | PASS. Generated types; the stages of the choice are an enum. |
| VI. Linux Daemons, Web Reach | PASS. Playwright on three engines; no browser branch. |
| VII. Documentation | PASS. The guide ships in the same pull request as the behaviour. |
| VIII. Reusable Components | PASS. `AppButton`, `AppText`, `AppBanner`, `AppLoading`, `Mark`, `ReadNote`; no new primitive. |
| IX. Standard, Domain-Named Layout | PASS. New files stand in `coordination` and `fleet`. The web socket only translates and calls one use case; the work over time is the existing step function. |

Checked again after the design: no change.

## Project Structure

```text
crates/micold-core/src/
├── fleet/daemon_instance/{spec,reconcile,worker_settings}.rs   # keepLastSize; values with the last size
├── fleet/daemon_instance/room.rs                               # reads how much no node has free
├── coordination/last_size.rs                                   # NEW: the choice, its stages, the spared kill
├── coordination/{worker_resize,worker_pod}.rs                  # step with the choice; two effects
├── coordination/cluster_room.rs                                # NEW: the answer about room
├── platform/client_api/{messages,classify}.rs                  # two requests, one answer, view
└── ../prompts/coordinator.md
crates/micold-orchestrator/
├── src/fleet/provisioning/{crd,fake_instances}.rs              # set_keep_last_size, checked by its answer
├── src/coordination/last_size.rs                               # NEW: use case of the choice
├── src/coordination/proposal_room.rs                           # NEW: use case of the answer
├── src/coordination/{worker_resize,worker_proposals,worker_pods,worker_pods_store,worker_diagnostics,worker_calls,worker_state,web}.rs
├── src/platform/ws.rs                                          # translates
├── migrations/{sqlite,postgres}/0051_last_size.sql             # NEW (next free number at merge)
└── tests/orchestrator/worker_pods/last_size.rs                 # NEW
crates/micold-e2e/tests/workers/tuning.rs                       # one case more
deploy/helm/micold/crds/daemoninstances.yaml                    # generated from the types
packages/protocol/src/{api.ts,mock,real}                        # two calls
apps/client/src/features/coordination/{WorkerPod.tsx,worker.ts,ProposalBody.tsx,ProposalRoom.tsx}  # ProposalRoom NEW
docs/user-guide/{coordinators,projects,agent-tools}.md
```

**Structure Decision**: as #2996: decisions in `micold-core`, hands in the orchestrator and the listener.
Entities: [data-model.md](data-model.md). Interfaces: [contracts/interfaces.md](contracts/interfaces.md). Decisions: [research.md](research.md).

## Design

### 1. The pod of the last size (FR-006, FR-009, FR-010)

`Made::of` in `reconcile.rs` gets `keep_last_size` and `status.applied`. With both, the four sizes of `PodValues` are those of
`applied`; everything else is of the values in force. Each limit is cut to the larger of the maximum in the template's `workerLimits`
and the limit in force after `effective()`, then each request to its limit. So a limit that was lowered since holds, and a template size
or a confirmed value above the limits is not cut, as today. `settings_hash` is computed from the sizes that the pod gets, so a pod that waits is replaced by the path of a
revert, and one that is placed is not touched (that path asks `!placed`). The pod's stamp `PodValues.source_hash`, and the gate in `reconcile.rs`
that compares it, have the flag in them when it is set, so that without a template neither the larger pod passes the gate for the smaller one nor
the reverse. The function `source_hash()` and `WorkerFile.settings_source` stay as they are: the orchestrator compares those with the project's values. Without `applied` the flag does nothing.

### 2. The choice in the row (FR-002, FR-005, FR-009, FR-013)

`worker_pods.last_size` holds the last size while the worker waits, whether it ran out of memory there, and the choice with
its stage ([data-model.md](data-model.md)). In `worker_resize.rs`:

- `waiting` and `no_room_for` write the last size from `sizes.applied`; not readable any more: `None`, and no choice.
- With a choice *asked*, `waiting_or_away` never answers `WaitingForRoom`: after the relink bound the worker is
  unreachable as after a revert (FR-011), and is back once its session is up in the new pod (see the ends below).
- The size of the bound pod is judged before the link: when it asks for more than the last size, the choice ends as *had room*, also when the
  daemon is linked in the same look.
- Else it ends as *back* in the step that gives `Change::Back`, not on the link: a linked daemon whose session has not resumed is not back, and
  a pod that is lost then is followed by one of the last size (FR-009). It ends as *over* when the
  value in force no longer asks for more, by what the refusing quota counted at the choice, and when the worker is given
  back, discarded or its unit is over. A failed or evicted pod of the last size does not end it.
- `last_size::spares(choice, killed_at, limit)` is true for a kill of the evidence with `at <=` the choice's time while `limit` is at most the
  memory limit at the choice. `wants_restart` asks it with the limit in force, and `affected` in `worker_proposals.rs` with the proposed one, so that a
  proposal counts only the workers that would start again. A container end of the pod that runs is always later than the choice and counts. The rule reads the
  row, so it holds after the worker is back and over a restart.
- `Effect::KeepLastSize` while asked and the flag is not seen; `Effect::DropLastSize` after the end until it is seen gone. Both
  are repeated on each tick, as every effect. `step` adds them for every state that has an instance, so also for a kept worker: the driver does not rest (`look()` in
  `worker_pods.rs`) while `flag_may_be_set`.

`size_up` reads the instance and the values in force while a choice is asked or its flag may still be set.

### 3. The use case (FR-001, FR-003, FR-004, FR-007, FR-008, FR-010, FR-017)

`coordination/last_size.rs`, called by `ws.rs` for `continue_at_last_size {unit}`:

1. The row waits for room (`waits_for_room`, pod present). A choice already asked is answered `ok`. Else refused `not_waiting_for_room`.
2. The instance is read: a bound pod is refused `has_room`; no `applied`: `last_size_unknown`; not readable: `cluster_unavailable`.
3. One transaction with the row's compare-and-set: choice asked, state running, `resize = starting`, no cause, and the audit entry
   `worker.last_size_chosen`. A lost compare-and-set begins again at 1, so a discard counts.
4. The flag is patched, and the answer of the API server has to hold it: an older CRD drops the field without an error. Only a definite
   answer (a refusal with 4xx other than 408 and 429, or an object without the field) takes the row back to the wait, writes `worker.last_size_not_stored` and is told as `not_stored`.
5. An unclear one (time-out, broken connection, 408, 429, 5xx) leaves the choice asked and is answered `ok`: the patch may have landed. The driver patches while it does not see the flag. It
   treats a definite refusal as in 4, and the app then says on the waiting worker that the choice was not stored. A cut-off after 3 is no loss either.

It writes no project value and no change of one. No agent tool names it, and the request is a write of owner and operator.

A larger pod that is placed between 2 and the listener's look stays (design 1). The stage *had room* shows in the app until the
worker is back; it tells the user so (FR-010).

### 4. Who is told (FR-014 to FR-016)

`WorkerPodView.last_size` (contract) carries offer, asked and had room; the rows of all windows are pushed as today. `worker_back`
after a choice that ended *back* says the size, that a user chose it, and that the value in force waits for the next pod. After *had room* it is today's
message, since the worker has the larger size. It is the
one message of an absence, so there is no second one. `list_queue` and the diagnostics say `starting` with `last_size: true`; the
diagnostics show the size that the pod runs with beside a larger value that waits, and nothing about who chose.

### 5. The answer about room (FR-018 to FR-022)

`get_proposal_room {proposal}` is its own request, so the proposal is shown and answered without it. The use case takes the open proposal,
the sizes in force without and with it, the workers that would start again (`affected`, which now also returns their units), and
`instances.list()` once, all within 5 s. `cluster_room::answer` is pure:

- Not larger in any of the four sizes: refused `not_a_larger_size`; the client does not ask then.
- *No room* when one instance's pod finds no node now and its message says that every node either lacks a resource
  or is closed to our pods, and the asked request of that resource is at least the request of that pod plus the largest
  request that a worker to be started again gives back. Proof and the messages: [research.md](research.md) R5.
- Everything else is *not known*. *Room* is in the contract and in the client, and no code path returns it (FR-021).

Nothing is stored. The client asks when the card opens and every 60 s while it shows.

### 6. Client (FR-002, FR-016, FR-018, FR-023)

From `ui-design`, by [ui-design-rules.md](../../docs/development/ui-design-rules.md); no deviation.

- *Worker* (`WorkerPod.tsx`): the wait stays a muted `Mark` with `timer-sand` in the live region and names both sizes. "Ran out of
  memory at …" and what the choice does are `caption`, muted (`R-TYPE-1`, `R-TYPE-2`, `R-TYPE-4`, #type-scale-and-roles; `R-COLOR-2`, `R-COLOR-4`,
  #colour-roles; `R-ICON-1`, `R-ICON-2`, #iconography). The button "Go on with 2 GiB, 2 CPU" is an `AppButton` with text emphasis in the row of
  *Discard* (`R-BTN-1`, `R-BTN-2`, #buttons; `R-SPACE-1..3`, #spacing-scale), 40 px (`R-DENS-1`, #density), no dialog. Its accessibility label starts with
  the visible one and names the project. Viewers see the texts, not the button.
- *After it*: "Starts with its last size" in place of the wait. *Had room* is announced politely, not as an error.
- *States* (`R-STATE-2`, `R-STATE-3`, #empty-loading-and-error-states; `R-BANNER-1`, #banners): sending: button `loading` and `disabled`; refused or failed: error `AppBanner`,
  the button stays; not stored, found later: the same banner on the waiting worker; last size not known: one muted line why.
- *Proposal* (`ProposalRoom.tsx`, by the "affects" line, above note and buttons): *room* and *not known* a muted `Mark`; *no room* a warning
  `AppBanner` that says that it can still be confirmed, and that a worker would wait and can go on at its last size. It says that it holds for
  now. Loading: `AppLoading` in place; failed: `ReadNote` with retry. It never disables Confirm or Decline.
- *Narrow*: the row wraps, sizes are not cut. A mockup of both, wide and narrow, comes before the code.

## Requirements to design

| Requirement | Where | Proved by |
|---|---|---|
| FR-001, FR-004, FR-005, FR-010 | Design 3 | orchestrator tests over sockets: choice, twice, viewer, each refusal, discard at the same moment, held worker |
| FR-002, FR-016 | Design 2, 6 | store test, view unit test, jest, Playwright in two windows |
| FR-003 | Design 2, 3 | core: no choice, any clock; tool-list test |
| FR-006 | Design 1 | `reconcile.rs` unit tests, `listener_reconcile`, kind |
| FR-007, FR-008 | Design 1, 3 | orchestrator test (attempts, values, changes unchanged), kind (volume, value) |
| FR-009 | Design 2, 3 | core per end of the choice; orchestrator restarted after each step |
| FR-011, FR-012, FR-013 | Design 2 | core step tests (list of FR-025); driver restarted after the worker is back |
| FR-014, FR-015 | Design 4 | orchestrator tests: diagnostics, one message, phase of the task |
| FR-017 | Design 3 | orchestrator test on both databases |
| FR-018 to FR-021 | Design 5 | core table tests; orchestrator test with fake instances; chart rights test unchanged |
| FR-022 | Design 5, 6 | jest: confirm while the answer is late or fails |
| FR-023 | Design 6 | catalogue and lint tests, `ui-review` |
| FR-024 | Documentation | docs build, review |
| FR-025 | all | the tests above; `tuning.rs` on kind |

## Test strategy

- **Core unit**: `made` with the flag (sizes, a template size and a confirmed value above the limits, a limit lowered since, hash, source, no `applied`, placed pod); `step` for each case of FR-025 and each end of the
  choice; linked with the session not resumed and the pod then lost (still asked, flag kept); linked and bound with the larger size (*had room*); the spared kill (before, after, limit equal, lowered, above); the reading of the scheduler's words and the answer (one node, closed nodes,
  two resources, mixed, workers that give room back, a quota's refusal, words that are not understood).
- **Orchestrator**: over real sockets with fake instances, on SQLite and PostgreSQL for the store. The count of a proposal at and above the limit of the choice; `worker_back`
  after *back* and after *had room*. Faults: patch refused, field dropped, time-out with the patch done and not done (both end with one worker back at its last size), a definite refusal seen by the driver,
  a refused drop for a kept worker, a restart after step 3, before the flag is dropped, after the worker is back.
- **Kubernetes adapter**: `kube_adapters.rs`: the patch and the check of its answer. `daemon_instance_crd.rs`: the field.
- **Client**: jest for each state; Playwright (`coordinator-workers.spec.ts`) on three engines, phone width and keyboard; `ui-review` at its four variants.
- **kind**: [quickstart.md](quickstart.md) A, as `t10` in `tuning.rs` (wait made as in `t8`).
- **Visual pass**: quickstart B.

## Documentation

`coordinators.md`: the wait, the choice, when the larger size applies again, that nothing falls back by itself. `projects.md`: the three answers
about room, and that with today's rights "there is room" does not appear. `agent-tools.md` and `prompts/coordinator.md`: what `worker_back` and the diagnostics
say, and that only a user can choose in the app. #2996's spec gets a line at FR-030 that names this one. No new page.

## Milestones

One pull request; each milestone is one session, reviewed on its own.

| | Content | Done when | Needs |
|---|---|---|---|
| M1 The pod | `keepLastSize`, CRD, `Made::of`, hashes, fake cluster | core, CRD, `listener_reconcile` tests | |
| M2 The choice | `last_size.rs` in core, step, migration, store, use case, request, driver, audit, message, diagnostics, view; case on kind | orchestrator tests, `t10` on kind | M1 |
| M3 The answer about room | reading of the words, `cluster_room`, request | core and socket tests | |
| M4 Client and docs | mockup, `WorkerPod`, `ProposalRoom`, catalogues, guide, prompt | jest, Playwright, `ui-review`, docs build | M2, M3 |

## Risks

| Risk | Answer |
|---|---|
| "Not known" on most clusters | the coordinator's decision (FR-021); the way out of story 1 does not depend on it |
| The scheduler's words change | what is not understood is *not known*; the messages in the tests are of the kind stack's version |
| A worker's pod ends in the moment between its being back and the flag's removal | that one pod may be of the last size once more; the flag goes on the next tick |
| A listener older than the CRD ignores the flag | both come with one chart; until it is new the larger pod waits, shown as starting, and the flag stays |
| Migration number taken by another branch | the next free one at merge |

## Complexity Tracking

No violation to justify.
