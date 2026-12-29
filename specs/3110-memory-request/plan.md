# Implementation Plan: Tune a pod's memory request separately from its limit

**Branch**: `claude/project-thread-5r8ud6` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

## Summary

Today's one memory number becomes the limit, and a second, optional one is added beside it: the request. A template may give a limit above its request, and a project gets a new worker setting `memory_request` that goes the whole way of the existing ones: proposal, confirmation, custom resource, pod, list of changes, revert.
Two pure functions decide both numbers for the listener, the diagnostics, the checks and the card ([research](research.md) R3). Where nobody sets a request, every number, hash and stored row stays what it is (R2).

One milestone, one pull request (R10).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript + React Native client.
**Primary Dependencies**: kube 5.3, schemars, sqlx, serde; no new crate or package.
**Storage**: `WorkerSettings` objects (values in force); SQLite or PostgreSQL (proposals, evidence, changes).
**Testing**: cargo test, listener tests on fakes, vitest and Playwright in `apps/client`, `micold-e2e` on kind.
**Target Platform**: Kubernetes 1.30 or later; Chromium, Firefox, WebKit.
**Performance Goals**: none new; the card reads no cluster (R7).
**Constraints**: an upgrade replaces no pod; no new right in the cluster; no change of the daemon.
**Scale/Scope**: tens of projects, ten places by default.
No open clarification.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Each rule is a pure function in `micold-core`, tested first. Every acceptance item has an end-to-end test (*Test strategy*). |
| II. Multi-Session | PASS. Values are per project, evidence per unit; no state is shared between sessions. |
| III. Worktree Integration | PASS. No worktree or file in one is touched. |
| IV. Kubernetes Runtime, User-Owned Data | PASS. The value is in the custom resource, records are in the cluster's database; no other service. |
| V. TypeScript Client, Rust Core | PASS. Generated types; "follows", source and mark are enum values, not text that the client reads. |
| VI. Linux Daemons, Web Reach | PASS. No browser-specific code; Playwright on three engines. |
| VII. Documentation | PASS. The pages of FR-022 are in the same pull request. |
| VIII. Reusable Components | PASS. `AppText`, `AppPill` and the existing `Setting` and `Value`; no new component. |
| IX. Standard, Domain-Named Layout | PASS. No new source file but the migration; everything stands in `fleet`, `coordination` and `platform` as it is. |
| Task size gate | PASS. One milestone in three parts of one session each, handed over by a commit and the ledger (*Milestone*). |

Checked again after the design: no change.

## Project Structure

```text
crates/micold-core/
├── src/fleet/daemon_instance/spec.rs              # template check, limit of a role, settings_for, AppliedSettings
├── src/fleet/daemon_instance/worker_settings.rs   # memoryRequest, effective_request, PodValues, hash
├── src/fleet/daemon_instance/{reconcile,workload,termination,room}.rs  # both numbers in and out; eviction; quota
├── src/fleet/provisioning/{settings,pod}.rs       # memory_limit_bytes; resources of the container
├── src/coordination/worker_settings_view.rs       # Setting::MemoryRequest, view of the request
├── src/coordination/worker_tuning.rs              # request_in_force, evictions for memory
├── src/coordination/worker_tuning/proposal.rs     # checks, basis, recheck
├── src/coordination/worker_resize.rs              # request_mib, what is larger
├── src/platform/client_api/{worker_tuning,messages}.rs, src/platform/mcp/tools.rs
└── prompts/coordinator.md
crates/micold-orchestrator/
├── src/coordination/worker_{diagnostics,evidence,evidence_store,proposals,proposals_store,resize,settings}.rs
├── src/fleet/provisioning/worker_settings.rs      # strict patch, dry run
└── migrations/{sqlite,postgres}/0045_memory_request.sql   # NEW (next free number at merge)
crates/micold-e2e/tests/workers/{tuning,proposals}.rs      # T7, T8, the request of a pod
packages/protocol/                                 # generated types, mock
apps/client/src/features/coordination/{workerTuning.ts,ProposalBody.tsx}, features/workspaces/WorkerSettingsGroup.tsx, i18n/{en,pl}.json
apps/client/e2e/worker-tuning.spec.ts
deploy/helm/micold/crds/{daemoninstances,workersettings}.yaml   # generated
docs/user-guide/{daemon-templates,kubernetes-install,projects,coordinators,agent-tools}.md
```

**Structure Decision**: what #2996 laid out. Entities: [data-model.md](data-model.md). Interfaces: [contracts/interfaces.md](contracts/interfaces.md).

## Design

### 1. Two numbers in a pod (FR-001 to FR-007)

- `Resources::memory_limit_bytes()` gives the limit, or the request without one. `resources_refusal` refuses a limit below the request or one that is no quantity, and names the role. `memory_bytes()` stays the request.
- `settings_for` sets `memory_limit_bytes` only when the limit is another number, for both roles. `main_container` in `pod.rs` writes the two; the listener's `executor.rs` does not change.
- `effective_memory` and `effective_request` as in the data model. `Made::of` in `reconcile.rs` puts both from `PodValues` into the settings. `settings_in` reads both from the pod.
- `plan()` stays as it is: the settings hash differs when either number does. A placed pod is left alone, one that is not placed is remade at once, also when only the request fell.

### 2. The setting (FR-006, FR-010, FR-011, FR-014 to FR-016)

`Setting::MemoryRequest` in every `match` on `Setting`; the compiler names the places. `patch_of` writes `memoryRequest`. Proposals, the write of #2996 R8, changes, audit, revert and the feed's revision are per setting already and get no code of their own. A revert of the limit is not checked against the request: the cut holds.
`view of the request` in `worker_settings_view.rs`: `size()` with the source and mark of the contract. `WorkerSettings` with an older CRD: R8.

### 3. Rules of a proposal (FR-013, FR-017)

In `change_of`, `within`, `supports`, `judge` and `recheck`, as the table in the data model; `recheck` asks a removal of the request for no evidence (R4). `in_force` of a removal is computed from the project's values without the setting (R4). `Draft.old_basis` is set by `change_of` and stored.
Both rules between the two values sit in `change_of`, so a proposal, its confirmation and the look every 30 seconds apply the same ones. Two proposals that are each allowed now can be confirmed in either order; a request above the limit in force is refused although a larger limit is proposed.

### 4. Evidence and room (FR-008, FR-009, FR-018)

- `Termination::of_pod` reads the request and whether an eviction was for memory (R5). `look` puts the request on every sighting of memory, or `unknown`. `name_failure`, `tell`, `is_told_as_cut_off` and `last_failure` use `EvidenceKind::reason()`.
- `see_in` and `COLUMNS` in `worker_evidence_store.rs` take the new column into the search for a record.
- `Size`, `SizesSeen` and `Confirmed` get the request (R6). `Confirmed.request`: the project's own, or its limit when the request follows it or is cut to it. The start after a kill goes by the limit alone, with both values in force in the new pod.

### 5. What users and coordinators see (FR-010, FR-012, FR-019, FR-020)

- `Cluster::size` serves `memory_request` too; `get_worker_diagnostics` and `list_worker_settings` get the row and the fields of the contract. The prompt and the tool texts say what each value does.
- `SeenSettings` keeps values and template; `shown()` in `worker_proposals.rs` adds `memory` (R7).
- Client: `workerTuning.ts` gets the setting in `SETTINGS`, `isSize`, the exclusion list of `isText` and the texts of a missing request; "Memory" becomes "Memory limit". `REASONS` gets the reasons that the two new refusals have as an outdated proposal. `WorkerSettingsGroup` gets one source and one mark. `ProposalBody` gets the block of the contract.

From `ui-design`, by [ui-design-rules.md](../../docs/development/ui-design-rules.md):

| What | Rules |
|---|---|
| Two rows told apart by name, no new primary action | `R-PRIN-3`, `R-PRIN-4` (#principles) |
| Both rows through `Setting`, in the group's one gap; pairs wrap with `spacing.lg` / `spacing.xs` | `R-SPACE-1..3` (#spacing-scale) |
| Name `bodyStrong`, value `body`, source and sentences `caption` muted; no new role | `R-TYPE-1`, `R-TYPE-2`, `R-TYPE-4` (#type-scale-and-roles) |
| Inside the existing `SettingsCard` and question card, no nested card | `R-CARD-1` (#cards) |
| "Cut to the memory limit" is a warning `AppPill` with words; "the same as the limit" is text, not a mark | `R-COLOR-2`, `R-COLOR-4` (#colour-roles), `R-SHAPE-1` (#radius-and-elevation) |
| Decline, Confirm and Revert unchanged | `R-BTN-1`, `R-BTN-2` (#buttons), `R-DENS-1` (#density) |
| Loading, error, viewer as today; light and dark | `R-STATE-2`, `R-STATE-3` (#empty-loading-and-error-states), `R-THEME-1` (#light-and-dark) |

No deviation. The text mockup is in the contract; screenshots of both before and after come with the pull request. #3109 changes the tabs around the group; this changes only what is inside it.

## Requirements to design

| Requirement | Where | Proved by |
|---|---|---|
| FR-001, FR-002 | Design 1 | core: `spec.rs` (refusals, both roles), `pod.rs`; `chart-listener.test.sh` (a limit above the request is rendered for both roles); kind T7 |
| FR-003, FR-004, FR-005 | Design 1, data model | core: one table over all combinations, `reconcile.rs`; kind T7 |
| FR-006 | R1, R8, Design 2 | core: an object without `memoryRequest`; `patch_of` of one leaves the other; orchestrator write tests; `kube_adapters.rs`: the merge patch carries `fieldValidation=Strict`, and a first write whose dry run drops the field is refused |
| FR-007 | R2 | core: both hashes as literal values of main; `listener_reconcile`: a listener upgrade makes no action |
| FR-008 | Design 1, 4 | `reconcile.rs`, `worker_resize` in core, `worker_pods/resize.rs`; kind T7 step 4, T8 |
| FR-009 | R6 | core: `room.rs` with quota messages, `worker_resize`; `worker_pods/resize.rs`: "waiting for room" names the request, or the limit under a quota that counts it; kind T8 |
| FR-010, FR-011 | Design 2, 5 | core view tests; `worker_tuning_changes.rs`; vitest; Playwright with a viewer |
| FR-012 | R7, Design 5 | `worker_tuning_proposals.rs`; vitest, Playwright |
| FR-013 | R4, Design 3 | core `recheck` and `worker_tuning_write.rs`: a value and a removal, each in both orders with a larger limit (request 4Gi and limit 4Gi, removal without evidence, limit 8Gi: the next pod gets 8Gi twice either way); a template that rose; each way to be outdated |
| FR-014 | Design 2 | `worker_tuning_write.rs`: revert to a value, to none, and of the limit below the request; audit |
| FR-015 | Design 2 | `worker_tuning_changes.rs`, second window |
| FR-016 | R1, Design 2 | core: every setting by its name; a stored proposal, change and record from before |
| FR-017 | Design 3 | core: one test per row of the table; `worker_tuning_proposals.rs` for the refusals |
| FR-018 | R5, Design 4 | core: `termination.rs` with recorded statuses of evictions for memory and disk, `look`, also with a kill before the first status, which supports no raise of the request; store tests on both databases, with a record from before |
| FR-019 | Design 5 | `worker_tuning_diagnostics.rs`; `role_prompt_contract.rs`, `mcp_tools_catalog.rs` |
| FR-020 | Design 5 | catalogue and lint tests, Playwright by keyboard, `ui-review` |
| FR-021 | R9 | kind T7; `a_user_confirms_and_reverts_in_the_browser` |
| FR-022 | Documentation | docs build, review |

## Test strategy

Tests come first in each part. **Core unit** has the rules; **orchestrator** tests the stores on both databases and the write with its faults for the new setting; **client** has vitest and Playwright; the visual pass is `ui-review`.

Every acceptance item of the issue has an end-to-end test that fails without the change:

| Acceptance | End to end |
|---|---|
| A worker pod runs with its request and a larger limit | kind T7 steps 1 and 5 |
| Without a request, it equals the limit | kind T7 step 2 |
| A request above the limit is refused, or cut and marked | kind T7 step 3 (refused); `worker_tuning_e2e.rs`, real orchestrator and daemon: a revert of the limit cuts the request, marks it, and the change can be taken back |
| The app shows both, and the user changes each through the coordinator | `a_user_confirms_and_reverts_in_the_browser`, extended by both proposals |
| Both values read from the worker's pod on kind | kind T7 step 5 |
| Waiting for room (story 2, scenario 6; SC-008) | kind T8: the quota refuses the pod, and a smaller request starts it. The state "waiting for room" comes only after `relinkSeconds`, 900 in this suite, so `worker_pods/resize.rs` proves it: a confirmed and a reverted request each end the wait |

The kind tests run in CI (`run-e2e` on the pull request), not in the cloud container that writes them. SC-002 follows from the request alone: 24 / 2 against 24 / 6; T8 shows that the cluster counts it so.

## Documentation

`daemon-templates.md` (both numbers of a role, the refusal, a project's two values), `kubernetes-install.md` (room is counted by the request; a node whose pods may together use more than it has evicts them, those above their request first; a quota can count both, and needs a `LimitRange` for the init containers; allowed range for both), `projects.md` (two rows, "the same as the limit", the new mark), `coordinators.md` (the two proposals and what is started again), `agent-tools.md` (setting, codes, evidence). No new page.

## Milestone

**M1**, one pull request, which also carries the spec and this plan. Three parts in this order, each one session (about 150 tool calls or fewer), each ended by a commit with its crate's tests green and a handover in the ledger. The review and the pull request come after the last.

| Part | Content | Done when |
|---|---|---|
| A. Numbers | Design 1, 2 and 4 in `micold-core`; CRDs; listener; `settings_for`, hashes, eviction, quota, resize | core, chart and `listener_reconcile` tests |
| B. Tuning | Design 3; migration, stores, diagnostics, card data, strict write, tool texts and prompt, generated types | orchestrator tests on both databases, `worker_tuning_e2e` |
| C. Seen and proved | client, mock, catalogues, documentation, browser test, kind T7 and T8 | vitest, Playwright, `ui-review`; kind and the three browsers in CI |

## Risks

| Risk | Answer |
|---|---|
| A field that is always written rolls out every daemon at the upgrade | R2; the literal hashes fail first |
| Helm leaves the CRDs of the older version | R8: the confirmation is refused with the reason. Older `DaemonInstance` CRDs drop the request from the status: evidence then names the limit as the request, so it supports no raise until they are applied. The install page says to apply them first |
| The kubelet words an eviction another way in a later version | the eviction is reported as today and does not count as evidence; the user can still ask for the change |
| A node overcommitted by low requests evicts workers | documented; that eviction is the evidence for a higher request; the user confirms each value |
| T7 or T8 leaves its template, quota or `LimitRange` behind | put back or removed in a `Drop`. `Tuned` restores only `workerLimits` today; it gets the template's `roles` as read before the test |
| #3109 moves the group | the change is inside `WorkerSettingsGroup.tsx`; whoever merges second resolves nothing but imports |

## Complexity Tracking

No violation to justify.

## Bugfix BUG-3143: processor limit above the request

**Bugfix**: 2026-12-28 — [BUG-3143] Updated from bugfix patch

The processor follows the memory's pattern with the roles of the numbers as here: the one number that exists (`cpu`, a project's value) is the limit, and the
request is the second one, present only `apart` from it. In a template's `KubernetesSettings` it is the other way round, as for memory: `cpu_milli` stays the request and `cpu_limit_milli` is the second number. `PodValues` and `AppliedSettings` get the
request beside the limit. Equal values add no field and no hash input, so `POD_BUILDER_VERSION` stays and no pod is replaced.

This supersedes design 1's `executor.rs` note: the listener copies a worker's processor request into its limit only where the pod has none. Also changed: the
resize rules and `room.rs` (room by request; the limit per counted resource), the template value of the processor in proposals and diagnostics,
`status.applied.cpuRequest` in the CRD, a kind test (T9) and the user guide. FR-023 and SC-009 are met by T033-T039.
