# Research: memory request apart from the limit (#3110)

Read in the tree at 33ca759. Paths are under `crates/` unless they say otherwise.

## R1. Where the request is kept

**Decision**: `WorkerSettings.spec.memory` stays and is the limit. A new optional `spec.memoryRequest` of the same type (`SizeSetting`) holds the project's request. The setting is called `memory_request` in proposals, changes and evidence (`Setting::MemoryRequest`), beside `memory`.
**Why**: Open proposals, listed changes and stored values keep their meaning (FR-006, FR-016). `written`, `stands`, `applied`, `patch_of` and the revert work per setting, so the new one gets its list of changes, its revert and "changed in the cluster" from what is there.
**Rejected**: `memory: {limit, request}`: every stored object and open proposal would need a conversion, and one write would touch both values. A new name for the limit: the same, for a word.

## R2. How a pod whose two values are equal stays as it is (FR-007)

**Decision**: The second number exists only where it differs.

- `KubernetesSettings.memory_bytes` is the request, as its comment says already. A new `memory_limit_bytes: Option<u64>` is set only when the limit is another number, is left out of the JSON when it is `None`, and is neither read from a client nor in the API schema.
- `pod_values` puts `memoryRequest` into the hashed values only when it differs from the limit. `source_hash` serializes the spec, which leaves an absent `memoryRequest` out.
- `AppliedSettings.memory_request`, `Termination.memory_request` and `Sighting.request_in_force` are absent when equal.

`POD_BUILDER_VERSION` stays 3. Two tests hold the template hash and the settings hash of today as literal values.
**Why**: `template_hash` serializes `KubernetesSettings`; a field that is always there would roll out every daemon at the upgrade. A settings hash that changed would replace the pods that wait for room.
**Rejected**: a new builder version (it rolls out everything); a second pair of hashes (nothing would read them apart).

## R3. Which request is in force

**Decision**: `effective_request` beside `effective_memory` in `fleet/daemon_instance/worker_settings.rs`: the project's own, held to the allowed range by the same `effective`; else the request of a template whose limit is above it; else the limit. After that it is cut to the limit in force (`LimitMark::CutToMemoryLimit`). `effective_memory` takes the template's limit.
The listener, the diagnostics, the checks of a proposal and the card all call these two.
**Why**: FR-003 to FR-005 in one pure place, as #2996 has it.
**Rejected**: to refuse a revert or a template that leaves the project's request above the limit: the user could not take a change back, and the administrator cannot know every project (FR-014, FR-004).

## R4. When an open proposal for the request is outdated

**Decision**: A proposal keeps `old_basis` beside `old_value`: the project's own request, else the one that the template sets apart, else the words `the memory limit`. `recheck` compares the basis for this setting, and `old_value` for all others. `old_value` stays the request in force when the proposal was made, as for every size.
**Why**: With the request in force as the old value, each change of the limit would end the open proposal for a request that follows it (FR-013). With only the basis, a closed card and the direction of a declined change would have no number.
**Rejected**: to compare nothing for the request: a second coordinator's confirmed request would be overwritten silently.
**A removal** is outdated only when the basis changed: `recheck` asks it for no evidence of a raise. Example: request 4Gi of the project, limit 4Gi, a removal is proposed without evidence, since it raises nothing; the limit is confirmed at 8Gi. The removal now means 8Gi. It stays open, the card says "the same as the limit, 8 GiB" (R7), and the user confirms that. `judge` still asks for evidence or the user's word when the removal is a raise at the time it is proposed.
**Why**: The larger value comes from a limit that a user confirmed, or from the administrator's template, and bounds it. Which of the two directions held at the proposal is not stored, and the coordinator could give no evidence under a request that no worker had.
**Rejected**: to end the proposal: the two confirmations would work in one order only (FR-013, SC-005).
**Follow-up of it**: a removal has as its target what holds without the project's own value, computed from the project's other values, not from the template alone (`declined_at`, `change_of`). For the other settings that is what is computed today.

## R5. Evidence for a higher request

**Decision**: A new `EvidenceKind::EvictedForMemory` (`evicted_for_memory`). The listener tells it from the pod's own status: the reason `Evicted` and the kubelet's message `The node was low on resource: memory.` It is stored as `Termination.for_memory`. Messages and diagnostics keep the reason `evicted` (`EvidenceKind::reason`), with the cause in words.
A record has `request_in_force`, and the unique index of `worker_evidence` includes it. `out_of_memory` and `evicted_for_memory` speak for the request when that is the request in force. `memory_use` never does.
The daemon does not know its request. For what it measures, the request is that of `status.applied`, when the limit there is the one that the daemon reads; the last one is kept in `Measurements`, with the limit it was read beside, for the looks that do not read the status. While neither is there, or the limits differ, `request_in_force` is `unknown`, not absent: absent means the same as the limit. Unknown equals no request, so the record supports no raise of it; for the limit it counts as before. It is shown as unknown.
**Why**: A record is counted per kind, so an eviction for a full disk and one for memory do not mix. A record from before has the kind `evicted`, which does not count (FR-018), with no conversion.
**Rejected**: a flag on the record: two causes would share one record, and the last would win. To tell the daemon its request through `worker.toml` or an environment variable: an older image would not report it, and a variable changes every pod. To infer the cause from the node's conditions: the listener has no right on nodes.

## R6. Room is counted by the request

**Decision**: `Size` gets `request_mib`. `asks_more_than` compares the request and the processor, and the limit only when the refusing quota names it. The quota's message is on the instance's status already (`exceeded quota: …, requested: limits.memory=8Gi, used: …`); a pure `room::quota_counts_limit` reads the part between `requested:` and `used:`.
`resize_memory` of a worker that waits for room is the request, or the limit in that case. `restarts_for`, `answer` and `wants_restart` keep comparing limits (FR-008).
A waiting pod that is remade when a value changes needs nothing new: `plan()` replaces the pod template of every worker pod that is not placed when the settings hash differs.
**Found on the way**: the init containers of a pod name no memory (`pod.rs`), so a quota on memory refuses every pod until a `LimitRange` gives them a default. That is so today; the install page says it now, and kind T8 sets one.
**Rejected**: a new status field that says what the quota refused: the text is there, and only the orchestrator needs it.

## R7. How the card knows what the next pod gets

**Decision**: `SeenSettings`, which keeps one word per project for what the cluster last said, keeps the values and the template too. An open proposal for one of the two is shown with `memory: {now, next}`, computed from them with R3 and `applied`.
**Why**: The feed is built from the store alone and must not wait for the cluster. The cache is written by every read: when a proposal is made, after each confirmation and revert (`look_at`), and every 30 seconds for each project with an open proposal. A new word makes the feed send the questions again, so the card shows the values of now (FR-012, FR-013). After a restart the block is missing until the first look, and the card says the rest.
**Rejected**: to store both numbers in the proposal: they would be those of then. To compute them in the client: the rules of R3 would exist twice.

## R8. A cluster whose CRDs are older than the orchestrator

**Decision**: The patch of `WorkerSettings` asks for strict field validation (`PatchParams::validation_strict()` of kube-core 5.3, which sends `fieldValidation=Strict` with a merge patch too), and the first write of a `memoryRequest` into a new object is tried with `dryRun` before, and refused when the field is not in the answer. The user sees "the cluster refused it", and the proposal stays open.
**Why**: Helm does not upgrade `crds/`. The API server drops an unknown field silently, so the proposal would be confirmed and nothing would change. `PostParams` of kube 5.3 has no field validation; its `dry_run` answers with the object as it would be stored.
**Rejected**: to rely on the install page alone, which already says to apply the CRDs first: a silent loss of a confirmed value.

## R9. What proves it where

**Decision**: One new test on kind with two parts, one browser test extended, the rest over real sockets or below. The kind suite has no browser (`micold-e2e/tests/ui` is a placeholder), so there the test sends the requests of the web app; the browser confirms both against a real orchestrator and daemon (`a_user_confirms_and_reverts_in_the_browser`). The spec's FR-021 says so now.
**Rejected**: a browser in the kind job: Node, an export and a browser in each run, for what the two together show.

## R10. One pull request

**Decision**: one milestone, one pull request, worked in three parts (plan.md, *Milestone*).
**Why**: The user prefers fewer and larger pull requests. No part is of use alone: a request without evidence, room and the card would be a value that nobody can judge.
