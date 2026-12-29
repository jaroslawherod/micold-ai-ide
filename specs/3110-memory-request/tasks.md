---
description: "Tasks for #3110: tune a pod's memory request separately from its limit"
---

# Tasks: Tune a pod's memory request separately from its limit

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/interfaces.md](contracts/interfaces.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). In each part a test task comes before what it covers, and is seen to fail first.

**Organization**: by the three parts of plan.md (*Milestone*), one session each, not one phase per story: the stories share the two numbers, the setting and its rules, so no story is built apart. Story labels say which story a task serves. No setup phase: no new crate, package or source file but the migration.

Paths are from the repository root. Each part ends with a commit, its tests green and a handover in [autopilot.yml](autopilot.yml).

## Phase 1: Part A — the two numbers (US1, US2)

**Goal**: a template may give a limit above its request, a project's `memoryRequest` reaches the pod, and no pod changes at an upgrade.

**Independent test**: `scripts/dev/build-lock.sh cargo test -p micold-core`, `cargo test -p micold-orchestrator --test listener_reconcile`, `bash scripts/tests/chart-listener.test.sh`.

- [x] T001 [US1] Before any change to the code, add two tests in `crates/micold-core/src/fleet/daemon_instance/spec.rs` that hold the template hash and the settings hash of today as literal values (FR-007, research R2); add a case in `crates/micold-orchestrator/tests/listener_reconcile.rs` that a listener upgrade over unchanged values makes no action
- [x] T002 [US1] Failing tests in `crates/micold-core/src/fleet/daemon_instance/spec.rs` and `crates/micold-core/src/fleet/provisioning/pod.rs`, for both roles: a limit above the request reaches `resources.limits.memory`; no limit or an equal one gives two equal numbers; a limit below the request or no quantity is refused with `roles.<role>.memory.limits must be a quantity not below requests`; the processor rule stays. In `scripts/tests/chart-listener.test.sh`: a limit above the request is rendered for both roles
- [x] T003 [US1] Implement in `crates/micold-core/src/fleet/daemon_instance/spec.rs` (`resources_refusal`, `Resources::memory_limit_bytes`, `settings_for` sets `memory_limit_bytes` only when the limit is another number), `crates/micold-core/src/fleet/provisioning/settings.rs` (`memory_limit_bytes: Option<u64>`, left out of the JSON when `None`, not read from a client, not in the API schema) and `crates/micold-core/src/fleet/provisioning/pod.rs` (`main_container`); `POD_BUILDER_VERSION` stays 3
- [x] T004 [US2] Failing tests in `crates/micold-core/src/fleet/daemon_instance/worker_settings.rs`: one table over every combination of template, project values and allowed range (data-model *Values in force*; SC-003, SC-004): sources project, template, follows; mark `cut_to_memory_limit` wins over a range cut; no mark for a request that follows; a `memoryRequest` that is no quantity is ignored with "the memory request is not a quantity like 2Gi"; an object without `memoryRequest` reads as before; `memoryRequest` enters the hashed values only when it differs from the limit. In `crates/micold-core/src/coordination/worker_tuning/proposal.rs`: `patch_of` of one memory value leaves the other
- [x] T005 [US2] Implement `spec.memoryRequest` (`SizeSetting`, `{value, aboveLimit?}`), `Setting::MemoryRequest` (in every `match` on `Setting` the compiler names), `effective_memory` (takes the template's limit), `effective_request`, `LimitMark::CutToMemoryLimit`, `PodValues.memory_request_bytes` (`memory_bytes` is the limit) in `crates/micold-core/src/fleet/daemon_instance/worker_settings.rs`, and `patch_of` in `crates/micold-core/src/coordination/worker_tuning/proposal.rs`
- [x] T006 [US2] Failing tests in `crates/micold-core/src/fleet/daemon_instance/reconcile.rs` and `crates/micold-core/src/fleet/daemon_instance/workload.rs`: `Made::of` puts both numbers; `settings_in` reads both from a pod; a placed pod is left alone and one not placed is remade when only the request changes, also downwards (FR-008); `status.applied` / `wanted.memoryRequest` are absent when equal to the limit
- [x] T007 [US2] Implement both numbers in and out in `crates/micold-core/src/fleet/daemon_instance/{reconcile,workload}.rs`, with `AppliedSettings.memory_request` in `spec.rs` beside them, then regenerate `deploy/helm/micold/crds/daemoninstances.yaml` and `workersettings.yaml` with `MICOLD_UPDATE_CRD=1 cargo test -p micold-core --test daemon_instance_crd`
- [x] T008 [US3] Failing tests in `crates/micold-core/src/fleet/daemon_instance/termination.rs`, with recorded pod statuses: reason `Evicted` with `The node was low on resource: memory.` sets `forMemory`; an eviction for disk does not; the request of the ended pod is kept, absent when equal to the limit
- [x] T009 [US3] Implement `Termination.memory_request` and `for_memory` in `crates/micold-core/src/fleet/daemon_instance/termination.rs` (research R5) and regenerate the CRD as in T007
- [x] T010 [US2] Failing tests in `crates/micold-core/src/fleet/daemon_instance/room.rs` and `crates/micold-core/tests/worker_resize.rs` (FR-009, research R6): `quota_counts_limit` reads between `requested:` and `used:` of the quota's message; `asks_more_than` compares request and processor, and the limit only when the quota names it; `restarts_for`, `answer` and `wants_restart` still go by the limit alone
- [x] T011 [US2] Implement `quota_counts_limit` in `crates/micold-core/src/fleet/daemon_instance/room.rs` and `Size.request_mib` with `asks_more_than` in `crates/micold-core/src/coordination/worker_resize.rs`
- [x] T012 [US2] Run the Part A tests named above and `cargo check --workspace`, commit, write the handover

## Phase 2: Part B — tuning (US2, US3)

**Goal**: a request is proposed, confirmed, stored, written to the cluster, listed, reverted and reported; the rules between the two values and the evidence hold.

**Independent test**: the orchestrator tests `worker_tuning*` and `worker_pods` on both databases, with `worker_tuning_e2e`.

- [x] T013 [US3] Failing tests in `crates/micold-core/src/coordination/worker_tuning/proposal.rs`, one per row of the data-model table *Checks of a proposal*: `above_memory_limit` and `below_memory_request` with the texts of contracts/interfaces.md, "each other" before the allowed range; a removal of the request may more than double; a raise needs `out_of_memory` or `evicted_for_memory` under the request in force, never `memory_use`; `request_in_force` `unknown` supports no raise; `old_basis` and every way to be outdated; `recheck` asks a removal for no evidence; a value and a removal, each in both orders with a larger limit (FR-013, SC-005); a template that rose
- [x] T014 [US3] Implement in `crates/micold-core/src/coordination/worker_tuning/proposal.rs` (`change_of`, `within`, `supports`, `judge`, `recheck`, `declined_at`, `Draft.old_basis`) and `crates/micold-core/src/coordination/worker_tuning.rs` (`EvidenceKind::EvictedForMemory` and `reason()`, `request_in_force`, `Measurements.memory_request_mib` and `memory_request_limit_mib`)
- [x] T015 [US3] Failing tests in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_evidence.rs` and `store_migrations.rs`, both databases: records per request in force; a record from before reads its one value as both and an old `evicted` is not for memory; `look` (`crates/micold-core/src/coordination/worker_tuning.rs`, in-file tests) puts the request or `unknown` on every sighting of memory, also with a kill before the first status; `old_basis` is stored. Add fixtures `crates/micold-orchestrator/tests/fixtures/orchestrator/{sqlite,postgres}/v0045.sql`
- [x] T016 [US3] Add `crates/micold-orchestrator/migrations/{sqlite,postgres}/0045_memory_request.sql` (next free number at merge): `worker_evidence.request_in_force TEXT NOT NULL DEFAULT ''`, `worker_evidence_once` over `(tenant_id, unit, kind, value_in_force, request_in_force)`, `worker_proposals.old_basis TEXT`
- [x] T017 [US3] Implement in `crates/micold-orchestrator/src/coordination/worker_evidence_store.rs` (`see_in`, `COLUMNS`), `worker_evidence.rs` and `look` in `crates/micold-core/src/coordination/worker_tuning.rs` (the request from `status.applied` or `Measurements` beside the same limit, else `unknown`); in `worker_evidence.rs`, `name_failure`, `tell`, `is_told_as_cut_off`, `last_failure` use `EvidenceKind::reason()`; and `old_basis` in `worker_proposals_store.rs`
- [x] T018 [US2] Failing tests in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_write.rs`, `worker_tuning_changes.rs` and `crates/micold-orchestrator/tests/kube_adapters.rs`: confirm and write `memory_request` without touching `memory`; revert to a value, to none, and of the limit below the request (not refused); audit and list entry under `memory_request`; a second window sees it; a stored proposal, change and record from before keep their meaning; the merge patch carries `fieldValidation=Strict`; a first write whose dry run drops the field is refused and the proposal stays open (research R8)
- [x] T019 [US2] Implement the strict patch and the dry run in `crates/micold-orchestrator/src/fleet/provisioning/worker_settings.rs`, and what T018 still needs in `crates/micold-orchestrator/src/coordination/{worker_proposals,worker_settings}.rs`
- [x] T020 [US2] Failing tests in `crates/micold-orchestrator/tests/orchestrator/worker_pods/resize.rs`, `worker_tuning_proposals.rs` and `worker_tuning_diagnostics.rs`: a change of the request starts no worker again; a kill restarts with both values in force; "waiting for room" names the request, or the limit under a quota that counts it; a confirmed and a reverted request each end the wait (SC-008); an open proposal carries `memory: {now, next}`; both rows with `source` `memory_limit`, `mark` `cut_to_memory_limit`, `allowed`, `waiting_value`; `memory.request`, `evidence[].request_in_force` (contracts/interfaces.md)
- [x] T021 [US2] Implement `Confirmed.request` and `SizesSeen` in `crates/micold-core/src/coordination/worker_resize.rs`, `SeenSettings` in `crates/micold-orchestrator/src/coordination/worker_settings.rs`, `shown()` in `worker_proposals.rs`, `Cluster::size` for `memory_request` and the diagnostics in `worker_diagnostics.rs`, and the view in `crates/micold-core/src/coordination/worker_settings_view.rs` with its in-file tests first
- [x] T022 [P] [US3] Failing tests in `crates/micold-core/tests/role_prompt_contract.rs` and `mcp_tools_catalog.rs`, then `memory_request` and what each value does in `crates/micold-core/src/platform/mcp/tools.rs` and `crates/micold-core/prompts/coordinator.md`
- [x] T023 [US2] Add `WorkerProposal.memory`, `PodMemory {limit, request, follows}`, the row's source and mark and `Cited.request_in_force` in `crates/micold-core/src/platform/client_api/{worker_tuning,messages}.rs`, then `scripts/dev/api-types.sh` (updates `packages/protocol/src/generated/client-api.ts`); `KubernetesSettings` in the schema does not change
- [x] T024 [US2] Failing case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs`, real orchestrator and daemon: confirm a request and a larger limit, then a revert of the limit cuts the request, marks it, and can be taken back; make it pass
- [x] T025 [US2] Run the orchestrator tests and `cargo fmt --check`, commit, write the handover

## Phase 3: Part C — seen and proved (US1, US2, US3)

**Goal**: the app shows both values, the guide describes them, and kind proves them.

**Independent test**: `pnpm --filter @micold/client test`; kind T7, T8 and the three browsers in CI.

- [x] T026 [US2] Run the `ui-design` table of plan.md as the reference; failing vitest cases in `apps/client/tests/features/coordination/workerTuning.test.ts`, `proposalBody.test.tsx` and `apps/client/tests/features/workspaces/workerSettings.test.tsx`: two rows "Memory limit" and "Memory request", "The same as the limit", pill "Cut to the memory limit", the card's "The next worker's pod" block with its sentence for limit and for request, removal texts, "none of its own", "request not known", the text of the evidence kind `evicted_for_memory`, the two new outdated reasons, a viewer sees no button
- [x] T027 [US2] Failing browser cases, before the UI: extend `apps/client/e2e/worker-tuning.spec.ts` (both rows and both proposals in either order, the card block, a viewer, by keyboard, phone and desktop widths) and its case against a real orchestrator, with `a_user_confirms_and_reverts_in_the_browser` in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (both proposals; `#[ignore]`, run by the commands in T032)
- [x] T028 [US2] Implement in `apps/client/src/features/coordination/workerTuning.ts` (`SETTINGS`, `isSize`, exclusion list of `isText`, `REASONS`, the `KINDS` entry for `evicted_for_memory`, `evidenceText` with the request in force or "request not known"), `ProposalBody.tsx`, `apps/client/src/features/workspaces/WorkerSettingsGroup.tsx`, `apps/client/src/i18n/{en,pl}.json` (both languages, also for the evidence kind) and the mock in `packages/protocol/src/mock/index.ts`; tokens only, no new component
- [x] T029 [P] [US2] Update `docs/user-guide/daemon-templates.md` (both numbers of a role, the refusal, a project's two values), `kubernetes-install.md` (room counted by the request, eviction on an overcommitted node, a quota can count both and needs a `LimitRange` for init containers, range for both, apply the CRDs first), `projects.md` (two rows, the new mark), `coordinators.md` (the two proposals and what restarts), `agent-tools.md` (setting, codes, evidence)
- [x] T030 [US2] Add kind test T7 of quickstart.md in `crates/micold-e2e/tests/workers/tuning.rs`, and make `Tuned` in `proposals.rs` keep the template's `roles` and put them back in its `Drop`; declare it in `scripts/ci/ci-kind-checks.txt` as a `full` row (the `workers` suite has no pull-request shard) with a cluster-free twin from T002 or T024, a fault seeded that the twin sees, and its failure
- [x] T031 [US2] Add kind test T8 of quickstart.md in `crates/micold-e2e/tests/workers/tuning.rs`, its `ResourceQuota` and `LimitRange` removed in a `Drop`; declare it in `scripts/ci/ci-kind-checks.txt` as T030 does, with a twin from T020 (`worker_pods/resize.rs`), a seeded fault and its failure
- [x] T032 [US2] Run vitest, the client's typecheck and lint, `cargo check --workspace`, the changed shell suites, `bash scripts/tests/e2e-inventory.test.sh`, the real-browser test (no `mise` here: `pnpm install --frozen-lockfile`, `pnpm --filter @micold/client web:export:e2e`, `pnpm --filter @micold/client exec playwright install chromium`, `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- --ignored a_user_confirms_and_reverts_in_the_browser`) and `scripts/checks/check-user-guide-updated.sh`; commit, write the handover. `ui-review` with screenshots follows with the review of the diff; kind and the browsers run in CI (`run-e2e` on the pull request)

## Phase 4: Bugfix BUG-3143 — processor limit above the request (FR-023, SC-009)

**Bugfix**: 2026-12-28 — [BUG-3143] Updated from bugfix patch. All paths under `crates/`. Order: T033, then T034-T036, then T037-T039.

- [x] T033 [US1] Failing tests: `micold-core/src/fleet/daemon_instance/spec.rs` (both roles: 1/4 accepted, 4/1 and `lots` refused with the FR-023 text, equal and absent give the settings and `template_hash` of today), `provisioning/pod.rs` (`limits.cpu`), `worker_settings.rs` (request and limit in force without and with a project value, above and below the template's request; hash unchanged when equal), `workload.rs` (`settings_in` reads both), `coordination/worker_resize.rs` (room by request), `room.rs` (a quota that counts `limits.cpu`), `coordination/worker_tuning/proposal.rs` and the orchestrator's `worker_tuning_diagnostics.rs` (the processor's template value is the limit), `micold-orchestrator/tests/listener_reconcile.rs` (worker 1/4 is ungated with exactly these; a coordinator too)
- [x] T034 [US1] `spec.rs`: refuse only a limit below the request, `Resources::cpu_limit_milli`, `settings_for` sets `cpu_limit_milli: apart(limit, request)`, the doc comment of `ResourceQuantities`; `provisioning/settings.rs`: that field, as `memory_limit_bytes`; `pod.rs` writes `limits.cpu` when it is there; `micold-orchestrator/src/fleet/listener/executor.rs` copies the request into a worker's `limits.cpu` only without one. Adjust the two tests that expect "must equal requests"
- [x] T035 [US1] `worker_settings.rs`: `effective_cpu` falls back to the template's limit; `PodValues` gets the request of FR-023, hashed only `apart`; `reconcile.rs` maps both into the settings. The template value of the processor is the limit also in `coordination/worker_tuning/proposal.rs` and in `micold-orchestrator/src/coordination/{worker_diagnostics,worker_resize}.rs`
- [x] T036 [US1] `AppliedSettings.cpu_request?` (absent: `cpu`), `settings_in`, `Size` with `asks_more_than` and the room text by request (the processor limit only where the quota counts `limits.cpu`: `fleet/daemon_instance/room.rs` `quota_counts_limit` knows `limits.memory` alone and its test expects `false` for `limits.cpu`, so it answers per resource); regenerate `deploy/helm/micold/crds/`
- [x] T037 [US1] Kind test in `micold-e2e/tests/workers/tuning.rs` (T9 of quickstart.md): a template with worker processor request below its limit; a worker's pod has exactly both and is not gated. It fails without T034. As T030: its row in `scripts/ci/ci-kind-checks.txt`, its cluster-free twin and seeded fault
- [x] T038 [P] [US1] `docs/user-guide/daemon-templates.md`, `kubernetes-install.md`, `projects.md`: processor request and limit; the comment in `deploy/environments/e2e/tokens.yaml`
- [x] T039 [US1] `cargo fmt --check`, `mise run check` equivalent, tests of `micold-core` and `micold-orchestrator`, `scripts/tests/e2e-inventory.test.sh`; commit

## Dependencies and order

Part A, then B, then C: B uses the types and functions of A, C the generated types of B. Inside a part the tasks run in order (T023's types may be added as T020 and T021 need them). The compiler does not name every place for `Setting::MemoryRequest`: check the catch-all arms of `read`, `size_of`, `in_force`, `speaks` and the range pick of `change_of` in `proposal.rs`, and `is_size`, `named`, `renamed` in `worker_settings_view.rs` (T014, T021). Only T022 and T029 are `[P]`. The stories are complete together at the end of C.

## Implementation Strategy

One pull request with the spec, the plan and the code (research R10): a request without evidence, room and the card would be a value that nobody can judge. US1 is observable after Part A, but does not merge alone.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — memory request beside the limit 🎯 MVP

- **Tasks**: T001–T032
- **Deliverable**: a template can set a limit above its request, and a user sees both values of a project and changes each through its coordinator; the worker's pod has both.
- **Satisfies**: US1 scenarios 1–5; US2 scenarios 1–8; US3 scenarios 1–6; FR-001 to FR-022
- **Verify**: quickstart.md, *Without a cluster* and *In a browser* (the raw commands of T032); kind T7 and T8 in CI
- **Depends on**: —
- **Tier**: full

### M2 — BUG-3143: processor limit above the request

- **Tasks**: T033–T039
- **Deliverable**: a template can set a processor limit above its request, and pods get both as written.
- **Satisfies**: FR-023, SC-009
- **Verify**: tests of `micold-core` and `micold-orchestrator`; kind T9 in CI
- **Depends on**: M1
- **Tier**: full
