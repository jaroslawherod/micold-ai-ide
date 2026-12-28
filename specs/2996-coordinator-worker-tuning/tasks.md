# Tasks: A coordinator diagnoses its workers and proposes changes to how they run

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory and first (Constitution I). In each phase the test tasks come before the code they cover, and each must be seen to fail.

**Organization**: one phase per milestone of the plan. A milestone is a unit of work for one session; a delivery is one pull request that collects its milestones (delivery 1: M1 to M10, delivery 2: M11 to M13).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: touches only files that no other open task of the phase touches.
- **[US1]..[US6]**: the user story of [spec.md](spec.md). Tasks without one are shared groundwork or documents.
- `core` = `crates/micold-core/src`, `orch` = `crates/micold-orchestrator/src`, `daemon` = `crates/micold-daemon/src`. A new test file under `tests/` is wired into that directory's `main.rs`.

## Phase 1: M1 Values in the cluster

- [x] T001 [P] [US2] Tests for the effective value, one per rule of [data-model.md](data-model.md) *Effective value*, in `core/fleet/daemon_instance/worker_settings.rs`: no project value gives the template's; within the limits the value; below the smallest "the smallest, marked *cut*"; above the largest "the value, marked *above the limit*, when `aboveLimit` is set and the largest limit now is not lower than it; else the largest, marked *cut*"; a value that is no quantity is ignored with that reason and the default applies
- [x] T002 [P] [US2] Tests in `crates/micold-core/tests/daemon_instance_crd.rs`: the `workersettings` manifest matches `deploy/helm/micold/crds/workersettings.yaml`; `spec.project` is immutable; `spec.changes`, `env`, `skills`, `hooks`, `mcpServers` are list maps with a unique key; script, instructions and each addition carry "up to 64 KiB"; `spec.workerSettingsRef` may be set once and is then immutable; `DaemonTemplate` `refusal()` refuses a `workerLimits` with min > max
- [x] T003 [US2] Kind `WorkerSettings` (`workersettings.micold.dev`, namespaced, `v1alpha1`) with every field of data-model.md (also the delivery 2 ones), the object name "`project-` and the first 16 hex digits of SHA-256 over tenant and project id", and the effective value, in `core/fleet/daemon_instance/worker_settings.rs` (export in `mod.rs`)
- [x] T004 [US2] `spec.workerSettingsRef.name?` ("worker only, may be set once", clause of research R1 in `IMMUTABLE_RULE`) in `core/fleet/daemon_instance/{spec,crd}.rs`
- [x] T005 [US2] `spec.workerLimits?` `{memory: {min, max}, cpu: {min, max}}`, "default 1Gi to 12Gi and 500m to 8", in `DaemonTemplate` (`core/fleet/daemon_instance/spec.rs`), checked by `refusal()` and left out of `template_hash`; add a test that a changed limit leaves the hash
- [x] T006 [US2] Generate `deploy/helm/micold/crds/workersettings.yaml` (`MICOLD_UPDATE_CRD=1`, add it to the list in `daemon_instance_crd.rs`) and regenerate the two other CRDs
- [x] T007 [P] [US2] Chart test first in `scripts/tests/chart-defaults.test.sh` (or `chart-check.test.sh`, where rights are asserted): orchestrator gets `workersettings` get, list, create, patch, delete and nothing on pods, claims, secrets; listener gets `workersettings` get, list, watch and `pods` patch; `workerLimits` values are rendered into the DaemonTemplate with the defaults of FR-017; `Chart.yaml` has `kubeVersion: ">=1.30.0-0"`
- [x] T008 [US2] Chart: `deploy/helm/micold/values.yaml`, `values.schema.json`, `templates/{daemontemplate,provisioner-crd-rbac,listener-rbac}.yaml`, `Chart.yaml`, `README.md`
- [x] T009 [US2] Tests first in `crates/micold-orchestrator/tests/crd_provisioner.rs`: a new worker instance carries the reference (`spec_of` in `orch/fleet/provisioning/crd.rs`), a coordinator's does not; at boot an existing worker instance is patched once; the object is deleted with its project
- [x] T010 [US2] Reference in `spec_of`, the boot patch, and `orch/fleet/provisioning/worker_settings.rs` (NEW: read, create, patch, delete; the only writer of the kind), with fakes in `fleet/provisioning/fake_cluster.rs` and `fake_instances.rs`; delete on project removal
- [x] T011 [US2] End-to-end case in `crates/micold-e2e/tests/workers/tuning.rs` on kind (chart behaviour): the installed CRD is accepted, the DaemonTemplate has `workerLimits`, a worker's instance has the reference

## Phase 2: M2 The gate

- [x] T012 [P] [US2] Tests in `core/fleet/daemon_instance/reconcile.rs`, one per row of the listener table of [contracts/daemon-and-cluster.md](contracts/daemon-and-cluster.md), among them: a gated pod whose template hash differs while `others_rolling` is at the limit, and behind a failed rollout; that pod with no room, and no pod at all; template missing and invalid with the same and with other `worker-settings-source`; the gate against another pod that runs, has ended, is `Terminating` before and after "10 s past its `deletionTimestamp`"; a placed pod with each hash differing; `rolling()` and `others_rolling` unchanged for a waiting value (a gated pod that is `Starting` without a reason counts, one `Starting` with a reason does not)
- [x] T013 [P] [US2] Tests in `core/fleet/daemon_instance/workload.rs`: a worker's pod template has the gate `micold.dev/worker-settings` and both annotations `micold.dev/worker-settings-hash` and `micold.dev/worker-settings-source`; its Deployment is `RollingUpdate` with `maxSurge: 0`, `maxUnavailable: 1`; a coordinator keeps `Recreate` and has no gate; `template_hash` does not change with a project value
- [x] T014 [US2] Settings hash (effective values after the cut, not model and effort) and source hash (before the cut) in `core/fleet/daemon_instance/worker_settings.rs`; gate, annotations, strategy and `template_patch` with the strategy in `workload.rs`; `POD_BUILDER_VERSION` up by one; `worker.toml` with `hold_resume = true` beside `daemon.toml` in the config Secret (`core/fleet/provisioning/pod.rs`), with a test that `daemon.toml` itself gets no new key
- [x] T015 [US2] `plan()` takes effective values, hashes, placed or gated, and whether another pod of the instance runs, and follows the table, in `reconcile.rs`; "`PodScheduled=False` with the reason `SchedulingGated` is not `Unschedulable`"
- [x] T016 [US2] Tests in `crates/micold-orchestrator/tests/listener_reconcile.rs`: WorkerSettings unreadable (error, not absent) makes no pod, replaces no template, opens no gate and is retried; a settings change alone gives no action on a bound pod; a gated pod gets away while its template's rollout waits; `current_pod` is the newest pod not being deleted; the gate opens only when no other pod runs; the fake cluster has `RollingUpdate` without surge and a pod that stays `Terminating`
- [x] T017 [US2] Listener: watch and read `WorkerSettings`, `current_pod`, gate removal by pod patch, recheck every 2 s, in `orch/fleet/listener/{executor,store,run}.rs` and `fleet/provisioning/{cluster,cluster_rest,fake_cluster}.rs`
- [x] T018 [US2] Tests then code for `status.applied?` `{settingsHash, memory, cpu}` (the pod last bound to a node, kept while there is none) and `status.wanted?` (read from the pod template whenever no pod is bound; absent once bound and while suspended), in `core/fleet/daemon_instance/spec.rs`, the CRD files and `orch/fleet/listener/executor.rs`
- [x] T019 [US2] End-to-end case in `crates/micold-e2e/tests/workers/tuning.rs` on kind (Kubernetes behaviour): a worker starts past the gate; with a value written by `kubectl` the running pod keeps its UID and the pod made after deleting it has the value

## Phase 3: M3 Measurements and evidence

- [x] T020 [P] [US1] Tests then code in `core/fleet/daemon_instance/spec.rs` and `reconcile.rs` for `status.lastTermination?` `{reason: OutOfMemory|Error|Evicted|Other, exitCode?, finishedAt, memoryLimit, podName, restartCount}` (every container end, also exit code 0 as `Other`, the newest kept over pods) and `status.restarts?` (container restarts and replaced pods since the instance was made); regenerate CRDs
- [x] T021 [US1] Listener fills both from the pod's container status (OOMKilled, exit code, eviction) in `orch/fleet/listener/executor.rs`, with cases in `tests/listener_reconcile.rs` first
- [x] T022 [P] [US1] Tests then code in `core/platform/memory.rs` and `daemon/platform/memory.rs`: peak is the highest sample of memory in use without reclaimable page cache (not `memory.peak`); CPU use and limit from `cpu.stat` and `cpu.max` per sampling interval; `cpu_high_since` while use is above 90% of the limit; kill counter; free disk
- [x] T023 [US1] Optional, additive `DaemonFacts` fields `memory_peak_mib`, `memory_peak_at`, `oom_kills`, `cpu_use_milli`, `cpu_limit_milli`, `cpu_high_since?`, `disk_free_mib`, `process_started_at`, `pod_starts` (a marker file in the pod's `tmp` volume counts daemon starts) in `core/fleet/facts.rs` and `daemon/fleet/orchestrator_link/facts.rs`; test in `crates/micold-daemon/tests/sampler.rs` first, measured values at most 30 seconds old
- [x] T024 [US1] Migration `crates/micold-orchestrator/migrations/{sqlite,postgres}/0040_worker_tuning.sql` (next free number) with every table and column of data-model.md *In the database*, including the unique partial index on `(tenant_id, project, setting)` for `open` or `applying` and the primary key of `worker_settings_writes`; migration test in `tests/orchestrator/store_migrations.rs`
- [x] T025 [P] [US1] Tests then code for the evidence rules in `core/coordination/worker_tuning.rs` (NEW): kinds `out_of_memory`, `error`, `evicted`, `no_room`, `script_failed`, `could_not_start`, `unknown`, `memory_use` (peak above 90% of the limit), `cpu_use` (above 90% over one minute or longer); a repeat under the same value raises `count` and `last_at`; the same `last_source` counts once; expiry 30 days after `last_at`
- [x] T026 [US1] Tests first on SQLite and PostgreSQL in `tests/orchestrator/worker_pod_store.rs`, then `orch/coordination/worker_evidence_store.rs` (NEW): unique on `(tenant_id, unit, kind, value_in_force)`, expiry, deletion with the project, kept over a restart and over unit release
- [x] T027 [US1] Tests first (`tests/orchestrator/worker_tuning_evidence.rs`, fake clock), then `orch/coordination/worker_evidence.rs` (NEW) and `worker_pods.rs`: listener status and daemon facts become evidence, `failure`, `memory_peak` and `measurements` (last values with time, shown for a gone or unreachable worker) on the row, and one `worker_failed` message `{unit, task, reason, limit?, exit_code?}` (with "`get_worker_diagnostics` has more") in the same transaction, within 60 seconds; repeats while unread only count; no `worker_failed` where `worker_start_failed` or `worker_unreachable` of #2915 covers the event, which then carries the reason; an end that is no failure is no `failure`; texts name unit and task, never a daemon or pod
- [x] T028 [US1] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either): a daemon reporting an out-of-memory kill counter gives one `worker_failed` message and an evidence record

## Phase 4: M4 Diagnostics

- [x] T029 [P] [US1] Tests then tool definitions in `core/platform/mcp/tools.rs` and `core/coordination/coordinator_permissions.rs`: `get_worker_diagnostics {unit}` and `list_worker_settings {project}` with the answer shapes of [contracts/agent-tools.md](contracts/agent-tools.md); a worker or plain session is refused; contract test `crates/micold-core/tests/mcp_tools_catalog.rs`
- [x] T030 [US1] Tests first (`tests/orchestrator/worker_tuning_diagnostics.rs`): every field of FR-002; a value never measured reads `"unknown"`; values carry their time; `source` is `template`, `default`, `chosen_at_start`, `project` or `cluster`; `mark` `cut_to_limit` or `above_limit`; `waiting_value` and `allowed`; a unit of another coordinator is `not_found`; a unit that ended is readable until released; an unreachable or gone worker shows its last values with their time; where the orchestrator makes no worker pods the unknown fields read as unavailable; a known secret in `failure` text is masked (masked with `core/sessions/secret_mask.rs`, as `orch/access/audit_store.rs` does); no pod or daemon names
- [x] T031 [US1] `orch/coordination/worker_diagnostics.rs` (NEW) and the one seam of research R13 in `worker_state.rs`, which #2995 brought to main (ledger D42), wired in `orch/coordination/coordinator_calls.rs`; effective values come from the functions of M1
- [x] T032 [US1] `list_worker_settings`: values in force with source and mark, limits, evidence records of the projects in the selection (other coordinators' workers show only what FR-040 lists), open proposals and changes empty until M5/M6; tests first in the same file
- [x] T033 [US1] The coordinator skill learns `worker_failed`, the two tools and their refusals in `.claude/skills/coordinator/SKILL.md` and `core/prompts/coordinator.md` (`formats.md` has the formats of the bus only)
- [x] T034 [US1] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either): the coordinator calls `get_worker_diagnostics` and `list_worker_settings` on a running worker

## Phase 5: M5 Proposals

- [x] T035 [P] [US3] Tests in `core/coordination/worker_tuning.rs`, one per check of data-model.md *Checks of a proposal* and in its order: project in the selection and worker pods made here (`no_worker_pods`); changeable (`not_changeable`) and supported (`not_supported_yet` for script, variables, additions); form: quantity, known model and effort (`unknown_value`), total of project values at most 512 KiB (`too_large`, size in use), reason 1 to 2,000; differs from the value in force (`no_change`); below the smallest or above double refused `out_of_range` with the range, above the largest accepted and marked; same value, reason and evidence as own open one answered with it; after a decline, without newer evidence or `user_asked`, the same value is refused (`declined_before`), and for memory and CPU also another value in the same direction, while a value in the other direction and another model are accepted; a raise needs evidence under the value in force or `user_asked` (`needs_evidence`)
- [x] T036 [US3] Implement the checks and the states `open`, `applying`, `confirmed`, `declined`, `withdrawn`, `outdated`, `replaced` in `core/coordination/worker_tuning.rs`
- [x] T037 [US3] Store tests on both databases first (`tests/orchestrator/store_suite.rs`): one open proposal per setting and project with calls at the same moment; replacement closes the old question and writes the audit entry in one transaction; then `orch/coordination/worker_proposals_store.rs` (NEW) with `coordinators.last_user_prompt_at`; from here on the deletion of a project's row (`orch/workspaces/projects_store.rs`, both places, as for `worker_evidence`) also deletes its `worker_proposals`
- [x] T038 [US3] Tests first (`tests/orchestrator/worker_tuning_proposals.rs`): `propose_worker_setting` and `withdraw_worker_proposal` (only own); evidence copied into the proposal; a newer one replaces also another coordinator's and tells it; while the old one is `applying` wait up to 10 seconds then refuse "a confirmation is being stored, try again"; a removed coordinator or one that loses the project has its open ones withdrawn; project removal removes them; `user_asked` only after a person's prompt (client API, not one the runtime types) since the last proposal on that ground and since the last decline; audit entry without the text of scripts or values; no custom resource and no pod changes
- [x] T039 [US3] Implement in `orch/coordination/worker_proposals.rs` (NEW), `coordinator_calls.rs`, the two tools in `core/platform/mcp/tools.rs` and `coordinator_permissions.rs`; record the user-prompt time where the client API sends a prompt (`orch/platform/ws.rs`); `list_worker_settings` now lists the open proposals
- [x] T040 [US3] Tests first, then the question: event type `worker_setting` in `user_only` of `orch/coordination/messages.rs` so `answer_question` of the coordinator is refused and free text is refused with `use_the_proposal`; `proposal?` `{id, project, setting, old_value?, new_value?, diff?, reason, evidence[], user_asked, above_limit?, replaces_value?, affects: {workers, restarts}, coordinator, created_at}` in the coordinator feed (`core/platform/client_api/{messages,schema}.rs`); it counts as a waiting question and gives one notification; the feed carries every change
- [x] T041 [US3] Tests first, then `answer_worker_proposal {proposal, answer: "decline", note?}` (note up to 2,000): owner or operator only, classified in `core/platform/client_api/{classify,permission}.rs`, outcomes `declined`, `already_answered {by, answer}`, `replaced {by_proposal}`, one `worker_proposal_answered` message; an audit entry for a decline (a test also for the one of a withdrawal); confirm answers come in M6
- [x] T042 [US3] Regenerate the client's generated types (`docs/development/api-types.md`) and commit them
- [x] T043 [US3] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either): propose over the coordinator tool, decline over the client socket, one answer message, nothing changed

## Phase 6: M6 Confirmation

- [x] T044 [US3] Fault tests first (`tests/orchestrator/worker_tuning_write.rs`) for the write of research R8, a new value and a removal, with a fault before the write, after it with the answer lost, and before the closing transaction: each ends stored with its change and revertible, or not written with the proposal open; settling at boot and every 30 seconds; the fence makes a late write fail; a second write of a setting is refused `settling`; a decline while `applying` is refused; a removal does not read "changed in the cluster"
- [x] T045 [US3] Tests first for the confirm path: check again with the proposal's own evidence copy (FR-016), then `outdated {why}` and nothing changes; an answer to a replaced one changes nothing and shows the newer one; cluster refuses or is silent gives `not_written {why}` and stays open; the first answer wins; a confirmation for a project that was removed and added again is `not_written` while the old object is not deleted yet (`GoneProjects`); a project with confirmed changes stays when its coordinator and its last placement go (spec *Edge Cases*)
- [x] T046 [US2] Implement `answer: "confirm"` in `orch/coordination/worker_proposals.rs`, the fenced write with `spec.changes` and `metadata.annotations["micold.dev/fence"]` in `orch/fleet/provisioning/worker_settings.rs`, `aboveLimit` = the largest limit it was confirmed against, `worker_changes` and `worker_settings_writes` in `orch/coordination/worker_settings_store.rs` (NEW), audit (also that it was above the limit) and `worker_proposal_answered`; a project in `GoneProjects` (`orch/workspaces/projects_store.rs`) is not written; its `EMPTY` counts `worker_changes`, and the deletion of a project's row there also deletes its `worker_changes` and `worker_settings_writes`, with a test
- [x] T047 [US2] Test that after a restart of orchestrator and listener the value is in force and every open proposal open, and that no value is ever read from the database (`worker_tuning_write.rs`)
- [x] T048 [US2] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either) (cluster faked, daemon and orchestrator real): confirm over the client socket, the resource has the value and the change is listed

## Phase 7: M7 Changes, revert, model and effort

- [x] T049 [P] [US3] Tests then code: `worker_settings {project}` whose changes, reverts and settings reach other windows through the feed (values, sources, marks, limits, open proposals, changes newest first, 50 per page, every role) and `list_worker_settings` with changes, in `orch/coordination/worker_settings.rs` (NEW), `core/platform/client_api/{messages,classify,permission,schema}.rs`; a value that differs from the last listed change, or whose `spec.changes` entry is not the newest row, shows "changed in the cluster"
- [x] T050 [US3] Fault tests first (`worker_tuning_write.rs`) for a revert to the value before and to no value; `revert_worker_change {change}` allowed only when `spec.changes` still names it and the resource has what it wrote, else `not_in_force`; restores the value before with its `aboveLimit` mark, checked against the limits; same write, limits and audit; restarts nothing; viewer refused; outcomes `reverted`, `not_in_force`, `not_written`, `settling`
- [x] T051 [US3] Implement the revert in `orch/coordination/worker_settings.rs`
- [x] T052 [US3] Tests first, then: open proposals become `outdated` when a change, a revert, a new limit or a template value makes their old value or limits invalid, and the coordinator is told (`worker_proposals.rs`)
- [x] T053 [P] [US4] Tests then `worker_settings::choice` in `core/fleet/daemon_instance/worker_settings.rs`: without a project value the coordinator's choice stands; with one, another model (or effort, on its own) is refused `project_value` naming it and `propose_worker_setting`, no unit is made; no choice gets the project value, before the coordinator's worker default (#2811) and the worker default of Settings (#2992), which count only without a project value and never lead to a refusal; an open proposal is no value; the model is checked against what the CLI accepts
- [x] T054 [US4] Apply the choice when a worker is accepted (`create_session`, `create_worktree` in `orch/coordination/coordinator_calls.rs`), source `chosen_at_start` or `project`; the same where a queued task is started; a session that takes no model or effort (#2811 FR-004a) skips the project value and is not refused; a resumed conversation keeps its model; tests in `tests/orchestrator/coordinator_calls.rs`; the description of the tool `start_task` in `core/platform/mcp/tools.rs` says that a confirmed project value goes before the workers' default
- [x] T055 [US4] Test that a confirmed CPU value reaches the next worker pod's request and limit (`tests/listener_reconcile.rs`)
- [x] T056 [US3] Regenerate the client's generated types and commit them
- [x] T057 [US3] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either): revert over the client socket; a start with another model than the confirmed one is refused `project_value`

## Phase 8: M8 Resize and room

- [x] T058 [US2] Tests first in `crates/micold-daemon/tests/` (`hold_resume.rs`): with `hold_resume = true` read from `worker.toml` (absent file: no hold; parsed in `daemon/platform/config_load.rs`) and a second start in the same pod the startup resume waits for `WorkerResume {go}` without time limit; a first start does not wait; `WorkerHold` answers `held` (no turn runs, none starts) or `busy`; a hold against a turn that starts at the same moment; an older pair does not wait
- [x] T059 [US2] Protocol `WorkerResume {go}` and `WorkerHold`/`held|busy` in `core/platform/protocol/messages.rs` (no field for a setting, FR-037); held resume in `daemon/platform/server.rs` and `daemon/sessions/resume.rs`
- [x] T060 [US2] Tests first (`tests/orchestrator/worker_tuning_resume.rs`), then the answer in `orch/coordination/worker_resize.rs` (NEW), in the order of research R5: memory in force not larger than the pod's limit gives go; a known reason for this restart (`lastTermination` of this pod, restart count at least the daemon's starts less one) gives hold after out of memory else go (also a container end with exit code 0); else the hold stays without time limit (also with the listener down, however far the fake clock runs, and with a reason from an earlier restart or a `restartCount` that did not rise); re-decided on each status, value change and new link; a revert ends it; diagnostics show `resume_held` with `because`
- [x] T061 [US2] Tests first (`tests/orchestrator/worker_pods/resize.rs`, fake instances, restarted at each step), then the driver of plan Design 3: start when the last failure is an out-of-memory kill under a smaller limit than the memory in force (at a confirmation and at a later kill, never for a unit that is over); `holding` (busy waits for the turn's end), `suspending` until `Suspended` and `status.podName` empty, `starting`; durable in `worker_pods.resize`; no attempt spent (`LadderCause::Rollout`); `worker_back` sent; only the killed worker restarts, a busy second one does not; driven beside `orch/coordination/worker_pods.rs`
- [x] T062 [US2] Tests first, then `BlockCause::WaitingForRoom {size}` in `core/coordination/board.rs`: a new pod that asks for more (`status.wanted` against `applied`) not placed for want of room (`Unschedulable`, or `QuotaExceeded` with no pod) within the relink bound (180 seconds) gives that cause and one `worker_waiting_for_room` message in one transaction; no `worker_unreachable` for that wait (the absence check of #2915 skips the row); placed again restores the phase; a revert applies to the waiting pod; discard as #2915 FR-034; another failure is reported as before
- [x] T063 [US2] `resize_memory?`, `resize_cpu?`, `waiting_for_room` in `get_worker_diagnostics`, and the board cause shown by `apps/client/src/features/coordination/coordinatorCauseKey.ts` and `useItemText.ts` with `en` and `pl` keys and a jest test; regenerate the client's generated types
- [x] T064 [US2] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either): a real daemon started a second time in one pod holds its resume until the orchestrator answers go

## Phase 9: M9 Client and documents

- [X] T065 [US3] Mockup, wide and narrow, of the proposal in the chat and of the settings group, planned with the `ui-design` skill; keep it out of the repository and cite its rule ids in the pull request
- [X] T066 [P] [US3] Jest tests (`apps/client/tests/features/coordination/proposalBody.test.tsx`) then `features/coordination/ProposalBody.tsx` (NEW) inside `QuestionCard.tsx`, shown by `ChatQuestions.tsx` and `InboxPane.tsx`: old, new, reason, evidence, coordinator, time, affected workers, restart, above-limit `AppBanner tone="warning"`, replaced value, "asked for, no measurement" text, `FoldToggle` then `features/review/DiffView.tsx` for long texts, note field without a send button, `text` Decline and `tonal` Confirm, no dialog, loading, error, closed, viewer without buttons
- [X] T067 [P] [US3] Jest tests (`apps/client/tests/features/workspaces/workerSettings.test.tsx`) then `features/workspaces/WorkerSettingsGroup.tsx` (NEW) beside the project groups of `ProjectSettingsEditor.tsx`: values with source and mark in words, limits, changes list, `text` Revert in place, empty, loading, error, viewer
- [X] T068 [US3] `en` and `pl` catalogue keys with plural forms for every new string (no stored option strings as labels) and the outcome texts `outdated`, `already_answered`, `replaced`, `not_written`, `settling`, `not_in_force`; lint tests green
- [X] T069 [US3] Playwright `apps/client/e2e/worker-tuning.spec.ts` (Chromium, Firefox, WebKit, wide and phone width, keyboard, and accessible names and roles of the proposal, its buttons and the list): shown, folded out, confirmed, declined in the chat and under **Needs you** in at most 2 actions; a replaced one changes nothing; revert in at most 3; viewer sees no buttons; an answer or a revert in one window shows in the other without a reload
- [X] T070 [US3] Run `ui-review` at its four variants and fix what it finds
- [X] T071 [P] [US1] Documents: `docs/user-guide/coordinators.md` (diagnostics, proposals, *A restart*), `projects.md` (worker settings, list, revert), `kubernetes-install.md` (limits, Kubernetes 1.30, apply the CRD, a worker that waits while the listener is down), `daemon-templates.md` (what a project value is beside a template; a worker's Deployment is no longer `Recreate`), `docs/user-guide/agent-tools.md` (the tools `get_worker_diagnostics`, `list_worker_settings`, `propose_worker_setting` and `withdraw_worker_proposal`; the events `worker_failed` and `worker_proposal_answered`; their refusals, also `worker_queue` for a worker that calls them)
- [X] T072 [P] [US1] The coordinator skill: proposals, evidence, the limits, `project_value` at a start, the answers, in `.claude/skills/coordinator/SKILL.md`, `formats.md`, `resume.md`
- [X] T073 [US3] End-to-end Playwright case in `apps/client/e2e/worker-tuning.spec.ts` against a real orchestrator and daemon: confirm and revert in the browser

## Phase 10: M10 #2995 and the proof

Needs #2995 merged.

- [x] T074 [US1] Tests first, then `orch/coordination/worker_status.rs` reads the worker status of #2995 and the failure notice is the one #2995 sends, carrying the reason, with no second message (`worker_evidence.rs`)
- [x] T075 [US2] Tests first, then the *interrupted* mark and report of #2995 for a worker cut off by a resize (FR-029), in `worker_resize.rs`
- [x] T076 [US2] End-to-end `crates/micold-e2e/tests/workers/tuning.rs` (wire in `main.rs`): steps 1 to 8 of [quickstart.md](quickstart.md), checking SC-001 (one message within 60 s), SC-002 (240 s, same conversation, file unchanged), SC-003 (`kubectl get workersettings,pods -o json` the same before the confirmation), SC-005 (second pod's UID), SC-009
- [x] T077 [US2] Steps 9, 10 and 11 of the quickstart in the same file (lost node, remove and revert, listener scaled to 0)
- [x] T078 [US3] Test that a known secret in a reason and in worker output is in no diagnostics, message, proposal, audit entry or log (SC-007), in `tests/orchestrator/secrecy.rs`
- [x] T079 [US2] Run `quickstart.md` *Without a cluster* and fix the commands there if they do not match the test names

## Phase 11: M11 Script and variables (delivery 2)

- [x] T080 [US6] Prove with the pinned CLI that `--plugin-dir` loads skills, hooks and MCP servers beside `--settings`, and in what order hook decisions apply, and which of them can be seen without a model turn (T093); record the result in `research.md` R12 (else use the managed files it names)
- [x] T081 [P] [US5] Tests then `core/access/credential_shape.rs` (NEW): credential names and shapes, variables the product sets or that change sign-in, permissions or request targets; refused values are never stored or logged
- [x] T082 [US5] Tests then: proposals for `startup_script` and `env:<name>` accepted (no longer `not_supported_yet`), checks "up to 64 KiB", credential shape, reserved names (`secret_refused` without repeating the value), in `core/coordination/worker_tuning.rs`; whole text and `FileDiff` in the feed; regenerate the client's generated types
- [x] T083 [US5] Tests then: the listener writes script and variables into the pod's config Secret, in `worker.toml` and files beside it (R12), `daemon.toml` unchanged (the T014 test keeps holding), in `core/fleet/provisioning/pod.rs`, written only when the pod is made or replaced, with tests in `tests/listener_reconcile.rs`; `daemon/platform/config_load.rs` reads them, tests first in `crates/micold-daemon/tests/config_load.rs`
- [x] T084 [US5] Tests first (`crates/micold-daemon/tests/worker_startup_script.rs`), then `daemon/sessions/startup_script.rs` (NEW; reuse what `daemon/platform/startup_script.rs` has for running a script and keeping a tail): runs once per process start before a session is resumed or accepted, own process group, at most 10 minutes, 4 KiB of masked output, sessions start whatever the result
- [x] T085 [US5] Tests first (`crates/micold-daemon/tests/session_env.rs`), then `core/sessions/session_env.rs` and `daemon/sessions/session_exec.rs`: variables go into the environment of the session and the script, not the pod; the harness repository's `settings.json` wins and the confirmed one is reported in `not_in_effect[]` `{setting, because}`
- [x] T086 [US5] Tests first (`crates/micold-orchestrator/tests/orchestrator/worker_tuning_script.rs`, NEW), then `script` `{hash, result: ok|failed|timed_out, exit_code?, duration_ms, tail}` and `not_in_effect[]` in `DaemonFacts` (`core/fleet/facts.rs`), migration `0042` (SQLite and PostgreSQL; data-model.md), and `orch/coordination/worker_evidence.rs`: one `worker_script_failed` per change of the script, remembered in `worker_script_told` per project and coordinator, not on `worker_pods`; test: two failing workers, then a third after both are released, give one message, and a changed script gives a new one; failing script A, then B, then A again tells again (a confirmed change, a revert and a change seen in the cluster each delete the `worker_script_told` rows with the new script's hash, in `worker_evidence.rs`); evidence `script_failed`; diagnostics show script result and `not_in_effect`; a known secret in the script output or a variable is in no diagnostics, message, feed or log (SC-007)
- [x] T087 [US5] Tests first (`worker_tuning_script.rs`), then `orch/coordination/worker_settings.rs`: `worker_settings` and `list_worker_settings` show the script result and `not_in_effect` with its reason from `worker_setting_reports`, the newest report per project and setting, cleared by a newer report or a change of the setting, written only from the report of a pod built with the value in force (its source hash, R3); tests: the mark stays after the last worker is released, and a report of a pod built with an earlier value neither writes nor deletes a row; regenerate the client's generated types
- [x] T088 [US5] End-to-end case in `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` (real orchestrator and real daemon over real sockets, no fake for either; only the cluster is faked): a confirmed script and variable reach the daemon's config, the script runs before the session and the session has the variable

## Phase 12: M12 Harness additions

- [x] T089 [P] [US6] Tests then `daemon/sessions/additions.rs` (NEW): a plugin directory owned by the runtime, outside every worktree, laid out anew at each start; a name the harness repository has is left out and reported `not_in_effect`, and so is an addition that a worker with another CLI cannot take (`crates/micold-daemon/tests/additions.rs` first); `git status` of the worktree stays empty
- [x] T090 [US6] Instructions join the `--append-system-prompt` text of `core/sessions/provider.rs`; the additions are the weakest source of #2778 FR-091; tests first
- [x] T091 [US6] Tests first (`crates/micold-daemon/tests/additions.rs`), then the hook guard in `daemon/sessions/hook_guard.rs` (NEW), a subcommand of the daemon binary wired in `daemon/platform/cli.rs`: passes on a block or a request to ask, drops an allow or a changed input
- [x] T092 [US6] Tests then: proposals for `instructions`, `skill:<name>`, `hook:<name>`, `mcp_server:<name>` accepted: "up to 64 KiB each", no permission rule, no credential, total 512 KiB (`core/coordination/worker_tuning.rs`); they reach the config Secret (`core/fleet/provisioning/pod.rs`) with tests in `listener_reconcile.rs`
- [x] T093 [US6] End-to-end case in `crates/micold-e2e/tests/workers/additions.rs` (NEW, wire in `main.rs`) on kind, with a real orchestrator, daemon and the pinned CLI: the session of a worker sees each confirmed addition, observed without a model turn: the real CLI's structured-session `initialize` answer lists the plugin's skill (no `init` line is written before a turn), a marker written by the confirmed MCP server when the CLI starts it, a marker written by the confirmed hook (a session-start hook), and the instructions in the arguments of the CLI process; T080 records that each of these appears without a turn

## Phase 13: M13 Client, documents and proof of delivery 2

- [x] T094 [US5] Jest tests then `ProposalBody.tsx` and `WorkerSettingsGroup.tsx`: whole new text and its difference, long texts fold out, `not_in_effect` with its reason, script result; `en`/`pl` keys; `ui-design` before, `ui-review` after
- [x] T095 [US5] Playwright additions in `apps/client/e2e/worker-tuning.spec.ts`
- [x] T096 [P] [US5] Documents: `docs/user-guide/{coordinators,projects,agent-tools,kubernetes-install}.md` and `crates/micold-core/prompts/coordinator.md` for script, variables and additions (main removed `.claude/skills/coordinator/` with #3086; the prompt is what a coordinator is told now)
- [x] T097 [US6] End-to-end `crates/micold-e2e/tests/workers/additions.rs` (extends T093) as quickstart *Delivery 2* (FR-035): nothing changed before confirmation; script before the session and again after a container restart; variable and each addition beside the repository's own; worktree clean; a failing script gives one message and the session starts; a reverted addition is missing on the next worker

## Dependencies

M1 to M2 to M3 to M4 to M5 to M6; M7 needs M6; M8 needs M7; M9 needs M7 and M8; M10 needs M9 and #2995. M11 needs delivery 1; M12 needs M11; M13 needs M12.

Within a phase, `[P]` tasks may run together; test tasks go before their code.

## Implementation Strategy

Delivery 1 (M1 to M10) ships diagnostics, proposals, persistence, memory, CPU, model and effort in one pull request. Delivery 2 (M11 to M13) adds script, variables and additions in one pull request. Each milestone ends green and hands over through the ledger and a commit. M1 to M9 are built while #2995 is open. FR-020 follows the user's answer (ledger D12, D13) and sits in one function (R10).

## Milestones

Each delivery merges to `main` through one pull request; each milestone is one unit of work (speckit-autopilot).

### M1 — Values in the cluster 🎯 MVP start

- **Tasks**: T001–T011
- **Deliverable**: the cluster has the `WorkerSettings` kind, worker instances refer to it, the chart renders the limits and rights.
- **Satisfies**: US2 groundwork; FR-017, FR-019, FR-026, FR-037, FR-038
- **Verify**: `cargo test -p micold-core daemon_instance` and `--test main daemon_instance_crd`; `bash scripts/tests/chart-listener.test.sh`; end-to-end T011
- **Depends on**: —
- **Tier**: full

### M2 — The gate

- **Tasks**: T012–T019
- **Deliverable**: a worker pod is made with the project's values, waits at a gate until they match, and no running pod is touched by a value change.
- **Satisfies**: US2 scenarios 3, 4; FR-027, FR-028, FR-037
- **Verify**: `cargo test -p micold-core daemon_instance`; `cargo test -p micold-orchestrator --test listener_reconcile`; a worker starts on kind as before; end-to-end T019
- **Depends on**: M1
- **Tier**: full

### M3 — Measurements and evidence

- **Tasks**: T020–T028
- **Deliverable**: an out-of-memory kill reaches the coordinator as one `worker_failed` message and as a stored evidence record.
- **Satisfies**: US1 scenarios 1, 2; FR-003, FR-005, FR-040
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator worker_tuning_evidence`; `--test sampler` of micold-daemon; end-to-end T028
- **Depends on**: M2
- **Tier**: full

### M4 — Diagnostics

- **Tasks**: T029–T034
- **Deliverable**: a coordinator reads a worker's diagnostics and the project's worker settings.
- **Satisfies**: US1 scenarios 1–5; FR-001, FR-002, FR-004
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator worker_tuning_diagnostics`; end-to-end T034
- **Depends on**: M3
- **Tier**: full

### M5 — Proposals

- **Tasks**: T035–T043
- **Deliverable**: a coordinator proposes a change, it appears as a question the user can decline, and nothing changes.
- **Satisfies**: US3 scenarios 2, 3, 6–9; US2 scenarios 1, 5, 6; FR-006 to FR-014, FR-018, FR-025, FR-033, FR-039
- **Verify**: `cargo test -p micold-core worker_tuning`; `--test orchestrator worker_tuning_proposals`; end-to-end T043
- **Depends on**: M4
- **Tier**: full

### M6 — Confirmation

- **Tasks**: T044–T048
- **Deliverable**: a confirmed proposal is in the custom resource, listed once, and the next worker pod has it.
- **Satisfies**: US2 scenarios 2, 4, 8; US3 scenario 1; FR-007, FR-015, FR-016, FR-026
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator worker_tuning_write`; end-to-end T048
- **Depends on**: M5
- **Tier**: full

### M7 — Changes, revert, model and effort

- **Tasks**: T049–T057
- **Deliverable**: the changes of a project are listed and revertible; a confirmed model or effort binds new workers.
- **Satisfies**: US3 scenarios 4, 5; US4 scenarios 1–5; FR-016, FR-020, FR-031, FR-032
- **Verify**: `--test orchestrator worker_tuning_write`, `coordinator_calls`; end-to-end T057
- **Depends on**: M6
- **Tier**: full

### M8 — Resize and room

- **Tasks**: T058–T064
- **Deliverable**: a worker killed for want of memory starts again with the confirmed value after its turn; a pod that finds no room shows as waiting for room.
- **Satisfies**: US2 scenarios 2, 7; FR-028, FR-029, FR-030
- **Verify**: `--test orchestrator worker_tuning_resume`, `worker_pods::resize`; `cargo test -p micold-daemon --test hold_resume`; end-to-end T064
- **Depends on**: M7
- **Tier**: full

### M9 — Client and documents

- **Tasks**: T065–T073
- **Deliverable**: a user confirms, declines and reverts in the web client, and the guide describes it.
- **Satisfies**: US3 scenarios 6, 8, 9; FR-008 to FR-010, FR-031, FR-034, FR-036
- **Verify**: `mise run client-e2e`; jest; `ui-review`; end-to-end T073
- **Depends on**: M7, M8
- **Tier**: full

### M10 — #2995 and the proof

- **Tasks**: T074–T079
- **Deliverable**: the end-to-end test of delivery 1 passes on kind, with #2995's status and interrupted notice.
- **Satisfies**: FR-002, FR-029, FR-035; SC-001 to SC-006, SC-009
- **Verify**: `crates/micold-e2e/tests/workers/tuning.rs` on kind; quickstart steps 1 to 11; end-to-end T076
- **Depends on**: M9, #2995
- **Tier**: full

### M11 — Script and variables

- **Tasks**: T080–T088
- **Deliverable**: a confirmed script runs before each worker session and a confirmed variable reaches it.
- **Satisfies**: US5 scenarios 1–5; FR-021, FR-022
- **Verify**: `cargo test -p micold-daemon --test main worker_startup_script`; `cargo test -p micold-orchestrator --test orchestrator worker_tuning_script`; end-to-end T088 (`--test orchestrator worker_tuning_e2e`)
- **Depends on**: M10
- **Tier**: full

### M12 — Harness additions

- **Tasks**: T089–T093
- **Deliverable**: confirmed instructions, skills, hooks and MCP servers are in the next worker's session, beside the repository's own.
- **Satisfies**: US6 scenarios 1–3; FR-023, FR-024
- **Verify**: `cargo test -p micold-daemon --test main additions`; end-to-end T093 on kind (`crates/micold-e2e/tests/workers/additions.rs`)
- **Depends on**: M11
- **Tier**: full

### M13 — Client, documents and proof

- **Tasks**: T094–T097
- **Deliverable**: the end-to-end test of delivery 2 passes on kind; the pages and guide cover script, variables and additions.
- **Satisfies**: FR-034, FR-035, FR-036; SC-007, SC-010
- **Verify**: `crates/micold-e2e/tests/workers/additions.rs`; Playwright; end-to-end T097
- **Depends on**: M12
- **Tier**: full

## Phase 14: TDD remediation (close)

- [x] T098 [US3] Finding 1 of `tdd/verification.md`: evidence of the same second as a decline does not lift it, in `crates/micold-core/src/coordination/worker_tuning/proposal.rs`
- [x] T099 [US2] Finding 2: a kill under more memory than is in force starts no worker again, in `crates/micold-core/tests/worker_resize.rs`
