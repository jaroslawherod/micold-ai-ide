# Research: a coordinator diagnoses its workers and proposes changes (#2996)

Read in the tree at `14302bfc7` (main merged). Paths are under `crates/` unless they start with another top directory.

## R1. Which custom resource holds the project values

**Decision**: a new kind `WorkerSettings` (`workersettings.micold.dev`, namespaced, `v1alpha1`), one object per project, written by the
orchestrator and read by the listener. `DaemonInstance` gets one optional field, `spec.workerSettingsRef.name`. The object may be absent: then
the project has no value.
**Rationale**: values outlive every instance (FR-026), the chart never owns the object, so an upgrade cannot overwrite it (FR-038), and the
administrator's template stays read-only for the orchestrator.
**Rejected**:
- *A DaemonTemplate per project*: `maxInstances` counts per template, so the shared limit of places would split (FR-038). A write of a template rolls
  out to running instances (#2794), and the chart's changes would have to be copied into each one.
- *Fields on DaemonInstance*: deleted with the worker, and forbidden by #2689 FR-005.
- *A ConfigMap*: the user asked for custom resource instances, and it has no schema.

`IMMUTABLE_RULE` in `micold-core/src/fleet/daemon_instance/crd.rs` gets a clause that lets the reference be set once
(`!has(oldSelf.workerSettingsRef) || (has(self.workerSettingsRef) && oldSelf.workerSettingsRef == self.workerSettingsRef)`). The orchestrator patches
it into worker instances that exist at the upgrade.

## R2. How a value waits for the next pod

Kubernetes, not the listener, makes a replacement pod, from the Deployment's pod template (`fleet/daemon_instance/workload.rs`, strategy `Recreate` today).
Patching that template replaces the running pod at once. Not patching it gives the replacement the old values. Both break the spec (FR-027, FR-028).

**Decision**: worker pod templates carry a scheduling gate, `micold.dev/worker-settings`. Every new worker pod so waits, unscheduled, until the
listener has looked at it. The listener compares the *settings hash* on the pod with the one of the values in force: equal, it removes the gate; not
equal, it patches the Deployment, which replaces a pod that never ran, and then opens the gate of the new one. While a pod is bound to a node, a
difference only in the settings hash is no action and changes no phase.

**A lost node.** Its pod stays `Terminating` for as long as the node object is there. The ReplicaSet makes a replacement at once, because it does not
count a pod that is being deleted. A `Recreate` Deployment whose template was patched does not: it makes no pod of the new template while a pod of an older one
exists that has not ended. With `Recreate`, a waiting value would so keep a worker away that comes back today.
**Decision**: a worker's Deployment uses `RollingUpdate` with `maxSurge: 0` and `maxUnavailable: 1`. It scales the old ReplicaSet to 0 and then makes the new pod
without waiting for a `Terminating` one. What `Recreate` gave, one pod at a time on the volume, the gate now gives: the listener opens it only when every other
pod of the instance is gone, has ended (`Succeeded`, `Failed`), or is more than 10 seconds past its `deletionTimestamp` (which has the grace period in it). A pod
of a live node is gone by then; one of a lost node is not waited for, as today. The API server writes the `deletionTimestamp`, the listener compares it with its
own clock: assumed is that both are synchronised (NTP) to well under the 10 seconds. A listener clock that is
more than that ahead would open the gate while a pod still uses its grace period; one that is behind only waits longer. The gate is also stricter than today for a deleted or evicted pod, whose replacement is not held back at all.
The first patch after the upgrade changes the strategy together with the pod template (`template_patch` leaves the strategy alone now). Coordinators have no gate and keep `Recreate`.
"The pod" of an instance is from now on its newest pod that is not being deleted (`current_pod` in the listener's executor).
Whether the new pod gets the volume of a lost node depends on the storage, as today; #2915 FR-034 (reported as unreachable, discard by the user) is unchanged.
**Consequences**: the listener needs `patch` on pods. While the listener is down no replacement worker pod starts; today one does. Accepted, because a pod with old
values must not resume its session (FR-027); the listener is a Deployment with a lease and comes back by itself.
In a rollout under a used-up quota the new pod can be refused until the old one is gone; the ReplicaSet tries again when that one is deleted, and the bound of 180 seconds covers it. Scheduling gates are stable since
Kubernetes 1.30; the chart's minimum version is raised to that and the kind stack runs 1.37.
**Rejected**:
- *`Recreate` kept, the wait on a lost node accepted*: a confirmed value would make a worker stay away that returns today; the user would have to delete the pod or the node by hand.
- *The listener force-deletes the stuck pod*: Kubernetes then forgets a pod that may still run on the lost node.
- *A paused Deployment*: the paused template is not used for replacements, the old ReplicaSet makes them.
- *A bare ReplicaSet* (a template patch reaches only later pods): fits, but the listener's readiness, rollout, quota and migration code is built on
  Deployments, and the rollout would have to be written by hand.
- *A StatefulSet with `OnDelete`*: does not replace the pod of a lost node until the node object goes, which changes #2915 FR-034.
- *Putting the values in a separate mounted object that is updated live*: the kubelet would change files under a running pod, and memory and CPU
  cannot travel that way.

## R3. Two hashes

**Decision**: `template_hash` stays as it is, computed from the template alone, and so stays the only thing that starts a rollout. A second
annotation, `micold.dev/worker-settings-hash`, covers the effective project values that the pod is made from (after the cut to the limits; not model and effort, which
are read at a start). A third, `micold.dev/worker-settings-source`, covers the same values before the cut. It is needed only when the template is missing or invalid: then no limits and
no pod can be computed, and the listener opens the gate only if the project's values are still those that the waiting pod was made from. Else the pod waits until the template is repaired. A template rollout builds the pod
from both, so it also brings waiting values. `POD_BUILDER_VERSION` goes up once, so that workers from before the upgrade get the gate in the rollout which
the upgrade's new image makes anyway.
**Rejected**: one hash over both, which would roll out a confirmed value to every worker.

## R4. Starting a worker again after an out-of-memory kill

**Decision**: the orchestrator uses the mutable field that exists, `spec.suspended`: true, wait until the pod is gone, then false. The new pod is
gated (R2) and gets the values. A durable step on the worker's row (`resize`) carries this over a restart of the orchestrator.
The listener does not decide this: it does not know whether a turn runs.
**Rejected**: a new spec field that asks for a replacement (FR-038 allows one added field only, the reference); a pod delete by the orchestrator (no right on pods);
in-place resize of a running pod (feature support differs per cluster, no path for a script or harness, and memory of a killed container is not its problem alone).

## R5. The session must not resume in the old pod first

After a kill the kubelet restarts the container inside the same pod with the old limit, and `resume_after_restart` in
`micold-daemon/src/platform/server.rs` resumes at once, before the link is up.
**Decision**: a worker daemon that starts a second time in the same pod (a marker file in the pod's `tmp` volume) holds its startup resume until the
orchestrator answers over the link with *go* or *hold*. It reports how many times it has started in this pod. A first start in a pod does not wait: the gate has made sure of its values. The orchestrator decides in this order:
1. The project's memory in force is not larger than the pod's limit: *go*, whatever the reason was.
2. The reason for *this* restart is known (`lastTermination` is of this pod, with a restart count of at least the daemon's starts less one): *hold* after an out-of-memory kill, then R4; else *go*.
3. The reason is not known, or the values in force cannot be read: the hold stays, **without a time limit**. A *go* here could resume a session in the pod that just killed it (FR-028).

Each new status of the instance, each change of the values and each new link decides again, so a revert to a value that is not larger ends the hold too. While it lasts, the diagnostics show `starting` with
`resume_held`, so the coordinator sees that the worker waits and is not lost.
 The same pair of link requests stops new turns before R4's suspend: *hold* is answered `busy` while a turn runs.
**Consequence**: a worker whose container restarts while the orchestrator is down resumes only when it is back. One for which a larger value waits also needs the listener to be up.
This is a control signal; it carries no setting, so FR-037 holds.
**Rejected**: *go* after 30 seconds without a reason (an out-of-memory session resumes in the old pod while the listener is down); resume and then replace (forbidden by FR-028); the daemon reading the custom resource (no cluster credentials in a worker).

## R6. Where failures are measured

- **The pod's end** (killed as a whole, exit code, evicted, not placed): only the listener reads pods. **Decision**: it adds `lastTermination`, `restarts` and `applied` to the
  DaemonInstance's status; the orchestrator already reads that. The orchestrator gets no right on pods.
- **A killed child process** and the measurements: the daemon's cgroup sampler (`micold-core/src/platform/memory.rs`, `micold-daemon/src/platform/memory.rs`). **Decision**: extend `DaemonFacts`
  (`micold-core/src/fleet/facts.rs`) with optional fields.
- The counters of a cgroup start at zero with a new container, so one kill is seen by one of the two sources, never both.
- **Peak** is the highest sample of memory in use *without reclaimable page cache*. `memory.peak` counts the cache: every build would reach the limit and support a raise.
- **CPU** comes from `cpu.stat` and `cpu.max` of the same cgroup, as the use over each sampling interval.
- *Rejected*: metrics-server (not installed on every cluster, no history), Kubernetes events (deleted after an hour).

## R7. A proposal is a question

**Decision**: a proposal has a row in `worker_proposals` and one message of kind `Question` with the event type `worker_setting`, which joins
`BOUNCE_QUESTION` in `user_only` (`micold-orchestrator/src/coordination/messages.rs`). Chat, **Needs you**, counts and notifications come from the code that
shows questions. The answer has its own client request, because free text is no answer here (FR-010) and it needs an outcome.
**Rejected**: a feed of its own (a second set of counts and notifications); the generic answer request (its free text answers `bounce_limit`).

## R8. A confirmation over two stores

The value is in the cluster, the proposal in the database. **Decision**: the proposal goes `open` → `applying` with a new change id (this decides who was first), the custom resource is
written with its `resourceVersion` as a precondition and the change id, then one transaction stores `confirmed`, the change, the audit entry and the message.
The change id does not stand in the value but in `spec.changes`, a map from the setting to the id of its last change. A removal, and a revert to "no value", so leave a trace too: the value is gone,
the entry names the change that took it away. An unclear write is settled by reading that entry: the id is there, so finish; it is not, so *fence* the object (write an annotation under the version just read, or create the
empty object), which makes a late write fail, and go back to `open`. A conflict is settled the same way, since the client sends a write again
whose answer was 429, 503 or 504, and the second one conflicts with the first. The same runs at boot and every 30 seconds for writes that are under way.
A setting has at most one write under way, confirmation or revert (primary key of `worker_settings_writes`), so no later write of this product can cover the entry of one that is not settled. A decline is refused
while the state is `applying`, so no declined value can appear later.
**Rejected**: the change id beside the value (a removal has no place for it: a landed one reads as not written and could not be reverted); write first and record afterwards (a crash leaves a value without a user's name, SC-008); record first (FR-016).

## R9. The limits

**Decision**: `spec.workerLimits` in the DaemonTemplate, written by the chart from the Helm values. The orchestrator (checks) and the listener (cut) both read the template
already, so they cannot disagree and nothing new passes configuration. It is not part of the template hash, so a changed limit restarts nothing.
**Rejected**: environment or configuration of both processes (two copies during an upgrade).

## R10. Model and effort

**Decision**: read from the custom resource when a worker is accepted, as the model and effort of its session. With a project value, a start that asks for another one is refused
before the unit exists. The user confirmed this (ledger D12, D13). The check is one function, `worker_settings::choice`.
In order: what the start names (with a project value, only that value), the confirmed project value, the worker default of its coordinator (#2811), for the model the worker default of Settings (#2992), the CLI's default; for model and effort each on
its own. The user decided that the project value goes before the coordinator's default (ledger D41); a default that differs refuses nothing. A session that takes no such choice
(#2811 FR-004a) skips the project value as it skips the default.

## R11. "The user asked for it"

**Decision**: the orchestrator records the time at which a person sent a prompt to the coordinator's session through the client API; prompts that the
runtime types do not count. FR-014 compares it with the last proposal on that ground and the last decline.
**Rejected**: reading the text (a guess, and it stores what the user wrote).

## R12. Delivery 2: how script, variables and additions reach the session

**Decision**: the listener writes them into the config Secret of the pod, which exists (`daemon.toml`, built by `config_toml`), as `worker.toml` (script and variables in it, T083; files beside it only for what does not fit in it; an older daemon image ignores them; `daemon.toml` refuses unknown keys).
The Secret of a worker is written only when its pod is made or replaced, so a container restart in the same pod finds the same content.
- *Script*: the daemon runs it once per process start, before it resumes or accepts a session, in its own process group.
- *Variables*: in the environment of the session and the script, not of the pod, so that the repository's `settings.json` wins (FR-022).
- *Instructions*: added to the text for `--append-system-prompt` that `micold-core/src/sessions/provider.rs` builds.
- *Skills, hooks, MCP servers*: a plugin directory owned by the runtime, outside every worktree, given to the CLI with `--plugin-dir`. A name that the harness repository has is left out.
- *Hooks* run through a guard command of the daemon binary, which passes on a block or a request to ask and drops an allow or a changed input.
**Proved** (T080, 2026-12-27, the pinned Claude Code 2.1.358, with a local stand-in for the model's API; the script is not kept): `--plugin-dir` does what is needed, so the managed files are not used.
- *Loads*: a directory with `.claude-plugin/plugin.json`, `skills/<name>/SKILL.md`, `hooks/hooks.json` and `.mcp.json` gives its skill, hooks and MCP server beside `--settings`, `--mcp-config` and the repository's own `.claude/`.
- *Names*: the CLI puts the plugin's name before each: skill `<plugin>:<name>`, server `plugin:<plugin>:<name>`, tool `mcp__plugin_<plugin>_<server>__<tool>`. An added name so never hides the repository's and is not hidden by it: the daemon has to leave a name out itself (FR-024).
  An added server that starts the same command as one of `--mcp-config` is dropped by the CLI, which only its debug log says.
- *Hooks*: those of `--settings`, the repository and the plugin all run for one event. A refusal (`deny`, or exit code 2) of any one wins over every `allow`, and `ask` wins over `allow`. A `deny` rule of the settings wins over a hook's `allow`.
  When two hooks change the input, the order is not fixed: the plugin's won in one run and the repository's in another. An `allow` of an added hook does skip the question to the user, so the guard has to drop it, and a changed input too.
- *Variables*: a name in `env` of the repository's `.claude/settings.json` wins over the environment that the CLI was started with, for its tools and its hooks. This is FR-022, without anything done by the daemon but the report.
- *Without a model turn* (T093): the `system`/`init` message of `--output-format stream-json` comes before the first request, also when the API cannot be reached. It names `skills`, `plugins`, `mcp_servers` with their status, and `tools`; with `--include-hook-events` the hooks of
  `SessionStart` and `UserPromptSubmit` are seen as well. Only the decision of a `PreToolUse` hook needs a tool call, and so a turn or a stand-in for the API.
**Rejected**: pod environment variables (they win over nothing and are shown in the pod's spec); files in the workspace (#2778 FR-092, FR-023).
**A worker with another CLI** that has no equivalent shows the addition as not in effect.

## R13. #2995 is open

No branch, commit or spec of #2995 is on the remote on 2026-12-25; only the issue. What it will bring: a worker's status, the *interrupted* mark and one notice per change.
**Decision**: everything that does not need it is built first (M1 to M9). The two places that need it are behind one seam, `worker_status` in the orchestrator: what the status
is, and who sends the notice for a failure. On main today the seam reads the unit's state and pod phase, and the failure notice is sent by this feature. M10 connects both to #2995.
The delivery merges after #2995, as the spec says. If only #2995 is missing, the orchestrator of the run asks the user whether delivery 1 goes first
without the *interrupted* mark.
**Since M4** #2995 is on main: the seam is `worker_state.rs`, whose one function says the status in `list_queue` and in the diagnostics. **Since M10** the end of a container in a turn is left to `worker_interrupted` for 50 s, which then has the reason (ledger D83).
**Rejected**: building a status here (the spec forbids a second one); waiting with the whole delivery.
