# Feature Specification: A daemon pod per coordinator, created at runtime and recreated from orchestrator state (Pods 5, cut)

**Feature Branch**: `claude/project-thread-20qzqf`

**Created**: 2026-12-18

**Status**: Draft

**Input**: Issue #2460 (Pods 5, epic #2286), cut to coordinator pods. jaro, 2026-12-18: "start the
coordinator and orchestrator of pods at runtime"; "the ochestrator state not be lost but daemons it
can be lsot". When a coordinator is created (M12a #2451, `create_coordinator {name, projects[]}`),
the orchestrator obtains a dedicated daemon pod for it through the `crd` provisioner backend of
#2689 (M7 of #1957), waits for the daemon to enrol, starts the coordinator session on it, and
releases the pod when the coordinator is removed. A lost pod or daemon is replaced, and the
coordinator session started again, from the orchestrator's state alone.

## Background: what exists today (verified in the tree, origin/main 92a5322)

- **Daemon instances (#2689, merged as PR #2706).** The orchestrator gets a daemon pod by creating a
  `DaemonInstance` (role `coordinator`) and releases it by deleting it; the listener creates, repairs
  and deletes the pod, its volume claim and its enrolment Secret. Online means enrolled and linked.
  The `crd` backend (`crates/micold-daemon/src/orchestrator/provisioning/crd.rs`) already applies the
  30 s "listener not running" and the 120 s enrol clock (start fails `LinkTimeout`, the instance is
  deleted), behind #1957's `Provisioner` contract and its `Supervisor` (`supervisor.rs`), whose rows
  (desired state, last known state, attempt ledger) live in the orchestrator's SQL store
  (`db/provisioned.rs`). Today an owner adds such a daemon by hand in the web client; nothing creates
  one for a coordinator.
- **Unit record (#2450, merged).** The store has one implicit coordinator row per tenant and unit rows
  (project, worktree, coordinator, attempt, state, PR, daemon) that survive an orchestrator restart;
  the daemon is never shown to agents (`db/units.rs`, `micold_core::orchestrator::unit`).
- **Coordinator creation (M12a #2451, not merged; specified in parallel).** Its issue gives a
  user-only `create_coordinator {name, projects[]}` and `set_coordinator_projects`, a coordinator
  record with no owner project, `coordinator_projects` as the permission, and a backfill of M5's
  implicit row. It gives no removal operation.
- **What the orchestrator already keeps per daemon** (#2309): the task book (which task runs where),
  token hand-over notes (`orchestrator/handovers.rs`, `db/handovers.rs`: which credential was handed
  to which daemon for which task) and the project registry (`db/projects.rs`, with repository URL, so
  a daemon can clone a project by URL: `ProjectAddUrl` in `orchestrator/directory.rs`).
- **What lives only on the daemon**: the AI CLI conversation, the worktrees and their files, and (once
  M14 #2453 lands) the coordinator's local state repository. #2309 put "100% of daemon data on
  volumes"; for coordinator pods this feature relaxes that (see Clarifications).

## Clarifications

### Session 2026-12-18

- Decision (jaro, 2026-12-18): orchestrator state MUST never be lost; daemon state MAY be lost. A
  lost coordinator pod is recreated, and its coordinator session restarted, from orchestrator state
  (coordinator record, instance record, unit rows, task book, hand-over notes), never restored from
  the old daemon's volume. This relaxes #2309's "100% of daemon data on volumes" for coordinator
  pods only. Effect: FR-008 to FR-012, SC-003.
- Constitution Principle II ("each session MUST be persisted and restorable across application and
  daemon restarts; ... durable session state is owned by the orchestrator"): the decision fits the
  principle's own split, since the durable state (coordinator record, FR-002 record, unit rows,
  task book, hand-over notes) is orchestrator state and survives. It deviates in one point: the
  coordinator *session* itself (its conversation and transcript on the daemon) is not restored after
  a pod loss; a new session is started and briefed from orchestrator state (FR-011), which is this
  feature's restore. A daemon restart that keeps the pod and relinks (FR-009) restores the session
  as today. The plan MUST record the pod-loss case as a deviation in Complexity Tracking, citing
  jaro's decision of 2026-12-18.
- Q: Does the implicit coordinator of M5 (backfilled by M12a) get a pod? → A: No. Only a coordinator
  created through `create_coordinator` after this feature ships gets a dedicated pod; the implicit
  one keeps running where its session runs today. _(agent-resolved: the backfilled row has no
  creation event and its session was started by hand)_
- Q: Is the M12a coordinator record shape a blocker? → A: No. This feature keeps its own record keyed
  by the coordinator's id (see *Dependency on M12a*), so it needs from M12a only a stable id, the
  owning user and tenant, the name, the selected projects, and a point where a creation and a
  removal become known. _(agent-resolved)_
- Q: Removal: M12a has none. → A: This feature adds a user-only removal of a coordinator unless M12a
  ships one first; either way the removal releases the pod (FR-007). _(agent-resolved: scope says
  "deletes the instance when the coordinator is removed")_
- Q: Workers? → A: Workers a coordinator starts keep running in the coordinator's pod (#2689 FR-008);
  a pod per worker, placement (M18 #2454) and the namespace-quota cap stay in #2460's remaining scope,
  as do Pods 4 (#2459) and the local-stack scripts. _(scope)_
- Q: How does the user start a `failed` coordinator again, when M12a gives no start operation? →
  A: Like the removal: unless M12a ships one, this feature adds a user-only
  `start_coordinator {coordinator}`, accepted only for a `failed` coordinator (any other state is
  refused with its state named); a coordinator or worker call is refused. _(agent-resolved:
  specs/2460-coordinator-pods/spec.md#FR-007 pattern; #2451 issue body lists no start operation)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Creating a coordinator gives it its own running pod and session (Priority: P1)

The user creates a coordinator with a name and projects. Without any further step, the orchestrator
obtains a dedicated daemon pod sized for a coordinator, waits until the daemon is online, and starts
the coordinator session on it. The user sees the coordinator move from starting to running.

**Why this priority**: it is the feature: coordinators no longer need a daemon prepared by hand.

**Independent Test**: on kind with the `crd` backend, call `create_coordinator`; one `DaemonInstance`
with role `coordinator` exists, its pod has the template's coordinator resources, the daemon is
online, and one coordinator session runs on that daemon.

**Acceptance Scenarios**:

1. **Given** the `crd` backend is active, **When** the user creates coordinator "alpha" with projects
   P and Q, **Then** the call returns at once with the coordinator in state `starting`, one daemon
   instance with role `coordinator` is created for it, and within the bound of SC-001 the
   coordinator is `running` with one coordinator session on that instance's daemon.
2. **Given** two coordinators created by the same user, **When** both are running, **Then** each has
   its own pod and daemon, and neither's session runs on the other's daemon.
3. **Given** a running coordinator, **When** it starts a worker, **Then** the worker runs on the
   coordinator's daemon and no additional pod is created.
4. **Given** the provisioner is off, or its backend is `pod`, **When** the user creates a coordinator,
   **Then** the coordinator record is created as M12a defines, no instance is created, and the
   coordinator is shown as having no dedicated pod (today's behaviour: its session is started by
   hand).

---

### User Story 2 - A pod that does not come up is replaced, a bounded number of times (Priority: P1)

**Why this priority**: issue acceptance ("a pod start that does not enrol in 120 s is released and
retried"); without a bound a broken image would create pods forever.

**Independent Test**: kind with a template whose image never enrols; create a coordinator; observe
instances deleted and recreated, then the coordinator `failed` with the cause shown.

**Acceptance Scenarios**:

1. **Given** a coordinator whose daemon has not enrolled 120 s after its instance's first status,
   **When** the clock runs out, **Then** the instance is deleted (the listener removes its pod,
   Secret and volume claim) and a new instance is created for the same coordinator.
2. **Given** 3 consecutive failed attempts (FR-005), **When** the third fails, **Then** no further
   instance is created, the coordinator is `failed`, and the user sees the cause in plain words
   (for example "the daemon did not come online within 120 seconds").
3. **Given** a `failed` coordinator, **When** the user calls `start_coordinator` on it, **Then** a
   fresh series of attempts begins; the same call on a coordinator in any other state is refused
   with its state named, and from a coordinator or worker session it is refused.
4. **Given** the listener is not running (#2689 FR-019), **When** a coordinator is created, **Then**
   the coordinator shows "listener not running", no attempt is consumed, and the start resumes when
   the listener returns.
5. **Given** the template's coordinator entry sets storage retention `keep` (FR-007), **When** a
   coordinator is created, **Then** no instance is created, no attempt is counted, and the
   coordinator is `failed` with the cause `coordinator.pod.retention_keep` shown in plain words.

---

### User Story 3 - A lost coordinator pod comes back from orchestrator state (Priority: P1)

The coordinator's pod, its volume, or its daemon is lost. The orchestrator notices, obtains a new
pod, and starts a new coordinator session there, briefed from what the orchestrator stored: the
coordinator's name and projects, and its units and their last known state. Nothing is read from the
old daemon.

**Why this priority**: jaro's decision makes the orchestrator's state the only thing that must
survive; this story proves that it is enough.

**Independent Test**: on kind, with a running coordinator that has started one unit, delete the
coordinator's pod and its volume claim together; a new pod comes up, a new coordinator session runs
on it, and its briefing names the coordinator's projects and the interrupted unit.

**Acceptance Scenarios**:

1. **Given** a running coordinator, **When** its pod and volume are deleted, **Then** within the
   bound of SC-003 the coordinator is `running` again with exactly one coordinator session, on a
   daemon of a new instance, and the old instance no longer exists.
2. **Given** a recovered coordinator, **When** its new session starts, **Then** its first prompt
   (the briefing) carries the coordinator's name, its selected projects, and each unit of this
   coordinator that was live on the lost daemon, with project, worktree, attempt and PR.
3. **Given** the pod is deleted but the listener recreates it with the same volume and the daemon
   relinks within the bound of FR-008, **When** the daemon relinks, **Then** the instance is kept;
   if the coordinator session is still there (the daemon restored it), nothing is started; if not,
   one new coordinator session is started with the briefing.
4. **Given** the old daemon comes back after its instance was replaced, **When** it tries to link,
   **Then** it is refused, so the coordinator never has two sessions.
5. **Given** the orchestrator itself restarts while a coordinator is running, **When** it is back,
   **Then** it takes over the coordinator's existing instance (no second instance), and the
   coordinator is `running` with one session once its daemon relinks.

---

### User Story 4 - Removing a coordinator releases its pod (Priority: P2)

**Why this priority**: issue acceptance (cleanup); nothing may outlive its coordinator.

**Independent Test**: kind: remove a running coordinator; within 60 s no instance, pod, Secret or
volume claim of it remains, and its record is gone or marked removed.

**Acceptance Scenarios**:

1. **Given** a running coordinator, **When** the user removes it, **Then** its session is stopped,
   its instance is deleted, and within 60 s nothing created for it remains in the namespace.
2. **Given** a coordinator still `starting` or being recovered, **When** the user removes it,
   **Then** the start or recovery is cancelled and the same cleanup happens.
3. **Given** a coordinator's dedicated daemon in the owner's daemon list, **When** the owner tries to
   stop or remove that daemon directly, **Then** the action is refused with a message that says the
   daemon belongs to the coordinator and that removing the coordinator releases it.
4. **Given** a coordinator or worker session, **When** it calls the removal, **Then** it is refused
   (user-only, as M12a's operations).

### Edge Cases

- Orchestrator restarts in the middle of a start, a replacement or a removal: it resumes from its
  stored state (#1957 FR-022 rules: an interrupted start counts as a failed attempt and is retried
  within the bound; a removal under way finishes). It never creates a second instance for one
  coordinator.
- The `DaemonTemplate` has no coordinator entry or the quota refuses the pod: the listener's failure
  (`QuotaExceeded`, `Unschedulable`) counts as a failed attempt and its cause is shown.
- A coordinator that crash-loops (its session or daemon is lost again within 10 minutes of each
  `running`): every loss counts against the same series (FR-005), so after 3 it is `failed` with the
  last cause shown, instead of restarting forever.
- A long-lived coordinator lost three times, each after more than 10 minutes of `running`: each loss
  begins a new series, so it is recovered every time and never ends `failed` for spaced losses.
- A coordinator with no selected project: at `create_coordinator`, or when
  `set_coordinator_projects` empties the selection while it runs. What happens depends on the FR-006
  clarification (see the question there); until then this case is open.
- `set_coordinator_projects` while running: stored as M12a defines; the new selection is used by the
  next briefing; no pod is recreated for it.
- The coordinator session ends on its own (crash, exit) while the daemon stays online: treated as a
  lost session: one new session is started with the briefing, counted against the same attempt
  bound.
- Units of a lost coordinator's pod: the workers ran in that pod, so they are lost too. Their unit
  rows are kept (orchestrator state), set to `stopped` with the lost daemon kept as the last known
  placement (#2450 FR-007), and listed in the briefing so the new coordinator session can start them
  again from their pushed branches. Restarting them automatically is M9/M19, out of scope.
- A project of the coordinator is not yet on the new daemon: the briefing names it; the orchestrator
  adds it to the new daemon by its repository URL before the session starts, as it does for any
  daemon (FR-006).
- Two removals, or a removal and a recovery, at once: one wins; the end state is "removed, nothing
  left".
- Browser differences (Principle VI): only the refusal and failure texts are new web text; they are
  i18n keys and shown where provisioned-daemon failures already are.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a coordinator is created through `create_coordinator` and the provisioner is on
  with backend `crd`, the orchestrator MUST create exactly one daemon instance with role
  `coordinator` dedicated to it, through #2689's `crd` backend (no new pod right for the
  orchestrator). Creation MUST return without waiting for the pod; the coordinator's state is
  `starting`.
- **FR-002**: The orchestrator MUST keep, in its SQL store (SQLite and PostgreSQL), the link from a
  coordinator to its dedicated instance (provisioned-daemon row), the coordinator's pod state
  (`starting`, `running`, `recovering`, `failed`, `removing`, or "no dedicated pod") with the last
  failure cause, the attempt count of the current series, and when it last became `running`
  (FR-005). This record MUST survive an
  orchestrator restart and MUST be the only input recovery reads (FR-010).
- **FR-003**: The pod's resources MUST be the template's coordinator entry (#2689 FR-007); this
  feature adds no sizing of its own.
- **FR-004**: The coordinator is `running` only when its daemon is enrolled and linked and its
  coordinator session runs there; the instance status alone never makes it `running` (#2689 FR-014).
- **FR-005**: A daemon not enrolled within 120 s of its instance's first status MUST be treated as a
  failed attempt: the instance deleted and a new one created (#2689 FR-009). At most **3**
  consecutive failed attempts per series, then `failed` with the cause shown to the user. A
  **series** begins at creation, at a user start of a `failed` coordinator, and at a loss (FR-008)
  or session end (Edge Cases) of a coordinator that had been `running` for at least 10 minutes. A
  failed attempt is: a daemon not enrolled within the bound, a refused or failed instance, or a loss
  or session end less than 10 minutes after the coordinator became `running`. Becoming `running`
  alone never resets the count. The "listener not running" condition MUST NOT consume an attempt.
- **FR-006**: Once the daemon is online, the orchestrator MUST make the coordinator's selected
  projects available on it (by repository URL, the existing add path) and start exactly one
  structured coordinator session there, whose first prompt is the briefing (FR-011). Where the
  session runs is [NEEDS CLARIFICATION: until M14 (#2453) gives a coordinator a project-less state
  area, which location does the coordinator session use: (A, recommended) the default location of
  its first selected project, moved to M14's state area when M14 lands; (B) block this feature on
  M14?; and with that choice, what happens to a coordinator with no selected project, at creation
  or when its last project is removed while it runs: (A) creation refused with a shown cause, and
  emptying the selection of a running coordinator refused, or (B) the session runs in a project-less
  location (only possible with M14)?].
- **FR-007**: Removing a coordinator MUST stop its session, delete its instance, and leave nothing it
  created in the namespace (#2689 FR-010), including when a start or recovery is under way. Every
  coordinator instance MUST use storage retention `delete`, so that neither a removal nor the
  deletion of an old instance on recovery (FR-009) leaves a volume claim behind; if the template's
  coordinator entry says `keep`, the instance is not created, and the coordinator is `failed` with
  the cause shown (`coordinator.pod.retention_keep`). If M12a
  ships no removal, this feature adds a user-only `remove_coordinator {coordinator}`; a coordinator
  or worker call is refused. Likewise, if M12a ships no start operation, this feature adds a
  user-only `start_coordinator {coordinator}`, accepted only for a `failed` coordinator (it begins a
  new series, FR-005). Removal and start are audited as M12a audits its operations.
- **FR-008**: The orchestrator MUST treat the coordinator's daemon as lost when its instance is gone
  or `Failed`, or when the daemon has not relinked within 180 s of losing its link while the
  instance exists. Recovery MUST NOT depend on any data on the lost pod or its volume.
- **FR-009**: On a loss, the orchestrator MUST set the coordinator `recovering`, delete the old
  instance, retire the old daemon's identity (a returning old daemon is refused at link), create a
  new instance, and continue as FR-005 and FR-006. A daemon that relinks within the 180 s bound
  keeps its instance; the orchestrator then starts a new coordinator session only if none is
  running there.
- **FR-010**: Recovery MUST read only orchestrator state: the coordinator record (name, projects),
  the record of FR-002, the coordinator's unit rows (#2450), the task book and the hand-over notes
  of #2309. Credentials needed on the new daemon MUST be handed over again from the orchestrator's
  records, never copied from the old daemon.
- **FR-011**: The briefing MUST name the coordinator, its selected projects, and every unit of this
  coordinator that was live on the lost daemon (project, worktree, attempt, PR), and say that the
  previous session and its worktrees are gone. It MUST NOT name any daemon (#2450 FR-009). On a
  first start it names the coordinator and its projects only. When only the session ended and the
  daemon stayed online (Edge Cases), it names the coordinator, its projects and every unit of this
  coordinator still live on that daemon, and says that the previous session ended while those units
  and their worktrees are still there.
- **FR-012**: On a loss, the coordinator's unit rows that were `running` on the lost daemon MUST be
  set to `stopped` (daemon kept as last placement), so a new start on the same worktree creates a new
  unit row (#2450 FR-004).
- **FR-013**: At every moment a coordinator MUST have at most one instance and at most one
  coordinator session, across orchestrator restarts, concurrent recoveries and a returning old
  daemon.
- **FR-014**: On orchestrator start, every coordinator with a dedicated pod MUST be reconciled from
  its stored record: an existing instance is taken over, a missing one is recreated (as a loss), a
  removal under way is finished.
- **FR-015**: The owner MUST NOT be able to stop, remove or replace a coordinator's dedicated daemon
  through the provisioned-daemon actions; the refusal names the coordinator. The coordinator's
  state and last failure cause MUST be visible to the user where provisioned-daemon failures are
  shown today, and every new web text is an i18n key (dotted, for example
  `coordinator.pod.failed`).
- **FR-016**: The feature MUST ship a kind e2e shard (run with the `run-e2e` label) that covers: a
  created coordinator gets one pod with the coordinator resources and one session on it; a worker it
  starts adds no pod; a never-enrolling image is deleted and retried 3 times, then `failed`; deleting
  the pod and its volume claim brings the coordinator back on a new instance with one session whose
  briefing names the interrupted unit; an orchestrator restart creates no second instance; removing
  the coordinator leaves nothing within 60 s. It MUST NOT touch `scripts/local-stack-kind.sh`,
  `deploy/helm/micold/ci/local*.yaml` or `scripts/e2e-kind-local.sh`.

### Dependency on M12a (#2451)

M12a is not merged and is specified in parallel. This feature needs from it only:

- a stable coordinator id, its tenant and owning user, its name and its selected projects;
- the point where a coordinator becomes created (and, if M12a has one, removed), at which this
  feature's start (and release) is called;
- the user-only check M12a applies to its operations, reused for removal and for a user start of a
  `failed` coordinator.

This feature stores its own record (FR-002) keyed by the coordinator id and adds no column to M12a's
coordinator table. If M12a lands with a different shape (another id type, projects in another table,
a removal of its own, a template parameter), only the adapter that reads those fields and the hook
points change; FR-001 to FR-016 stand. If M12a lands after this feature's plan, the plan rebases on
it; this feature MUST NOT merge before M12a.

### Key Entities

- **Coordinator**: M12a's record (id, owner, name, projects). Read, never changed by this feature
  except its removal.
- **Coordinator pod record**: coordinator id, the provisioned-daemon (instance) it uses now, pod
  state, last failure cause, attempts in the current series. Orchestrator state: never lost.
- **Daemon instance**: #2689's `DaemonInstance` and #1957's provisioned-daemon row, role
  `coordinator`. Daemon state: may be lost.
- **Briefing**: the first prompt of a coordinator session, built only from orchestrator state.
- **Unit row**: #2450's record; its state is set to `stopped` on a loss.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the kind e2e with a warm image, a created coordinator is `running` with its session
  within 180 s of `create_coordinator` returning.
- **SC-002**: A never-enrolling coordinator image ends `failed` after exactly 3 instances, with no
  instance, pod, Secret or volume claim of it left within 60 s of the last failure.
- **SC-003**: After its pod and volume claim are deleted, a coordinator is `running` again within
  420 s (180 s relink bound plus the 180 s start of SC-001, plus margin), with exactly one instance and one coordinator session, in 100% of the kind e2e runs; its
  briefing names every unit that was live on the lost pod.
- **SC-004**: Across an orchestrator restart, the number of instances per coordinator never exceeds 1
  (checked by listing instances throughout the e2e step).
- **SC-005**: After a removal, nothing created for the coordinator remains within 60 s.
- **SC-006**: No briefing, start result or event in the tests names a daemon id.

## Assumptions

- The `crd` backend is the default (#2689, jaro 2026-12-18); with it off or with backend `pod`, no
  dedicated pod is created (User Story 1, scenario 4). Supporting the `pod` backend is out of scope.
- The `DaemonTemplate` rendered by the chart carries a coordinator entry with storage retention
  `delete` (FR-007): the volume is not needed for recovery, and `keep` would leave a claim behind on
  every removal and recovery (#2689 FR-010).
- The bound of 3 attempts is chosen here (enough to ride out a transient pull or scheduling failure,
  low enough to stop a broken image within about 6 minutes); jaro may change it.
- The 180 s relink bound of FR-008 is longer than #2689's 120 s enrol and repair bound, so the
  listener's own pod repair (#2689 SC-005) finishes before a replacement is considered and the two
  never race.
- Constitution IV holds: the orchestrator state is in the user's SQL store; the daemon volume is still
  in the cluster, it is just not relied on.

## Out of scope

Worker pods and worker placement (M18 #2454), the namespace-quota cap, Pods 4 (#2459), automatic
restart of the units of a lost pod (M9, M19), durable coordinator state on the daemon (M13 to M15),
the coordinator web registry (M21), the local-stack scripts and values files, and the `pod` backend.
