# Feature Specification: A daemon pod per coordinator, created at runtime and recreated from orchestrator state (Pods 5, cut)

**Feature Branch**: `claude/project-thread-20qzqf`

**Created**: 2026-12-18

**Status**: Closed 2026-12-20 — shipped in PRs #2732, #2737, #2749, #2752, #2756, #2771 and the close PR

**Input**: Issue #2460 (Pods 5, epic #2286), cut to coordinator pods, with the local cut of M14
(#2453, coordinator state area) folded in as its first milestone (jaro, 2026-12-18). jaro, 2026-12-18: "start the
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
- **What lives only on the daemon**: the AI CLI conversation, the worktrees and their files, and
  the coordinator's local state repository that this feature adds (FR-017, the M14 #2453 cut). #2309 put "100% of daemon data on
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
- Q: Where does the coordinator session run on its pod, given that M14 (#2453) had not given a
  coordinator a project-less state area? → A: This feature builds the local cut of M14 itself, as
  its first milestone (its PRs also say `Refs #2453`): a state area that is a worktree of a local git
  repo on the coordinator's daemon, belonging to no project, with the coordinator session bound to
  it. The state area is daemon state: it is lost with the daemon and recreated empty on recovery
  (amended 2026-12-19, D15: restored from the orchestrator's backup when one exists, FR-024);
  the new session is briefed from orchestrator state. _(decided by user: jaro, 2026-12-18, "Build
  M14 here first")_ Effect: FR-006, FR-017 to FR-021, User Story 5, SC-007.
- Q: What happens to a coordinator with no selected project, at creation or when
  `set_coordinator_projects` empties the selection while it runs? → A: It is allowed. The session
  runs in its state area as for any coordinator, and the briefing says it has no projects.
  _(decided by user: jaro, 2026-12-18)_ Effect: FR-011, FR-021, Edge Cases.
- Q: A state area is a worktree of a repository that belongs to no project; Principle III allows a
  session only in a worktree or a project's root. Is that a conflict? → A: No new decision: the
  session is bound to a git worktree that the runtime creates and cleans up, as III requires; III's
  wording assumes a project's repository. The plan MUST record it in its Constitution Check as the
  amendment to III that the coordinator plan names for M2 and M14. _(agent-resolved:
  specs/2286-coordinator/plan.md#Constitution Check, principle III row; .specify/memory/constitution.md#III)_
- Q: When a coordinator with no dedicated pod (session started by hand on an owner's daemon) is
  removed, what happens to its state area, since that daemon stays? → A: The runtime deletes the
  coordinator's state area (worktree and local repository) on each daemon that has one: at once on
  an online daemon, and when it relinks on an offline one. A session started by hand on another
  daemon gets a new state area there (FR-017); moving it is M15. _(agent-resolved:
  .specify/memory/constitution.md#III "create, switch between, and clean up worktrees on the
  user's behalf"; #2453 body defers move to M15)_ Effect: FR-020.
- Q (plan): #2689's listener repairs a deleted pod and claim, and the daemon re-enrols under the same
  identity within the 180 s bound; is that a loss (US3.1 expects a new instance) or a relink
  (FR-009 keeps the instance)? → A: A loss: a coordinator daemon that relinks without the state area
  recorded on it lost its volume; a relink with the area present keeps the instance (US3.3).
  _(agent-resolved: specs/2689-crd-daemon-listener/spec.md US4; plan research R9)_ Effect: FR-008.
- Q (plan): An orchestrator restart during a start: the Edge Cases said it counts as a failed
  attempt and is retried, but FR-005's list of failed attempts is closed and FR-014 takes an
  existing instance over. Which holds? → A: FR-005 and FR-014: the interrupted start's instance is
  taken over (started again on the same row; the crd backend adopts the existing instance) and the
  interruption is not a failed attempt. _(agent-resolved: FR-005, FR-014;
  crates/micold-daemon/src/orchestrator/provisioning/crd.rs `ensure` takes over an existing
  instance; plan Design 6)_ Effect: Edge Cases.

### Session 2026-12-19 (amendment for milestones 4 and 5, ledger decisions D15, D17)

- Decision (jaro, 2026-12-18, card, D15): back up the coordinator's state area to the orchestrator.
  The daemon sends a git bundle of the area over the existing link after each commit (debounced,
  size-capped); the orchestrator stores the latest one per coordinator in its SQL store; when it
  starts the coordinator on a new pod, it sends the bundle back and the daemon restores the area by
  cloning from it. The backup is orchestrator state (never lost); the area on the daemon stays
  daemon state (may be lost), so the daemon's volume is no longer needed for anything and may be
  pod-scoped. This amends FR-019 ("nothing is pushed anywhere"), FR-020 and US5.4 ("created empty",
  "never copied"), FR-011 (the briefing after a loss), SC-007, and the earlier clarification that
  the area is "recreated empty on recovery". Effect: User Story 6, FR-022 to FR-025, SC-008.
- Q: Does the restore read the old daemon or its volume, against FR-008 and FR-010? → A: No. The
  bundle is read from the orchestrator's store, where it arrived over the link while the old daemon
  was alive; recovery still reads only orchestrator state. _(agent-resolved: FR-010's list gains
  the area backup)_
- Q: Which areas are backed up? → A: Only a dedicated pod's area: the orchestrator keeps a bundle
  only when it comes from the daemon of the coordinator's current instance (FR-002 record), and
  restores only when it starts the coordinator on a new instance. An area on a daemon its session
  was started on by hand (US1.4) is not backed up. _(agent-resolved: D15 names recovery and the
  coordinator pod volume; a hand-started area has no recovery path)_
- Q: What does "the volume may be pod-scoped" require of this feature? → A: Nothing new in the
  template: every coordinator instance already uses retention `delete` (FR-007), and recovery
  deletes the old instance (FR-009), so its claim already goes with it. This feature makes
  correctness independent of the volume (FR-025); a storage kind without a claim (an `emptyDir`) in
  `DaemonTemplate` changes #2689's listener and is a follow-up, not this cut. _(agent-resolved:
  `crates/micold-core/src/daemon_instance/spec.rs` `Storage` has only a claim with retention
  `delete|keep`; D14 keeps pod-lifetime volumes for worker pods, later)_
- Q: A daemon that relinks under the same identity without its area (fresh volume, R9): restore in
  place or treat as a loss? → A: Still a loss (FR-008 unchanged): a new instance is created and the
  area restored there from the backup. One recovery path, one place that restores. _(agent-resolved:
  keeps M3's classification and tests)_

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

### User Story 5 - A coordinator works in its own state area (Priority: P1, milestone 1, M14 cut #2453)

A coordinator's session runs in a state area of its own on the daemon it is placed on: a worktree of
a local git repository that belongs to the coordinator, not to any project. Its notes and decisions
there survive a daemon restart and a context reset on the same daemon; they are lost with the daemon.

**Why this priority**: the coordinator session needs a location that belongs to no project (plan
decision 3, Principle III); the pod of User Story 1 has nowhere else to start it.

**Independent Test**: on one daemon, create a coordinator and start its session; the session's
location is the coordinator's state area with the layout of FR-017; write a note; restart the daemon
and reset the session's context; the note is still there and committed.

**Acceptance Scenarios**:

1. **Given** a created coordinator, **When** its session is started on a daemon, **Then** the
   coordinator's state area exists on that daemon with the layout of FR-017, and the session is
   bound to it.
2. **Given** a session bound to a coordinator's state area, **When** a second session is started in
   it, **Then** it is refused (M2 binding).
3. **Given** a running coordinator that has written to `notes/` and `decisions.md`, **When** its
   daemon restarts or its context is reset, **Then** the content is still there and each change is a
   commit in the state area's repository.
4. **Given** a coordinator whose daemon is lost (User Story 3) and for which the orchestrator holds
   no area backup (User Story 6), **When** its session starts on the new daemon, **Then** its state
   area there is new and holds only the initial layout, and the briefing says the previous state
   area is gone. With a backup, User Story 6 applies (amended 2026-12-19, D15).
5. **Given** a coordinator with no selected project, **When** its session starts, **Then** it runs in
   its state area and the briefing says it has no projects.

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

---

### User Story 6 - A coordinator's state area survives the loss of its pod (Priority: P1, milestones 4 and 5, D15, D17)

The coordinator keeps its notes, decisions and memory in its state area. When its pod and volume are
lost, the new pod's area holds what the old one held at its last backup, with its history, so the
new session reads its own notes instead of starting from the briefing alone.

**Why this priority**: jaro's decision D15: the area's content is worth keeping, and the orchestrator,
whose state is never lost, is where it is kept; the daemon's volume can then be disposable.

**Independent Test**: on kind, with a running dedicated coordinator, write and commit a note in its
area; wait until `get_coordinator_runtime` shows a backup whose head is that commit; delete the pod
and its volume claim; once the coordinator is `running` again on a new instance, the note is in the
new area with its commit, and the briefing says the area was restored.

**Acceptance Scenarios**:

1. **Given** a running dedicated coordinator, **When** a change in its area is committed and no
   further commit follows for the backup delay (FR-022), **Then** within 30 s of the commit the
   orchestrator holds a backup of the area whose head is that commit, shown by
   `get_coordinator_runtime`, and the backup survives an orchestrator restart.
2. **Given** a coordinator with a backup, **When** its pod and volume are lost (US3.1), **Then** the
   area on the new instance's daemon holds the backed-up branches with their history (its `state`
   head equals the backup's head), the new session is bound to it (FR-018), and the briefing says
   the area was restored from the backup and that changes made after it may be missing.
3. **Given** an area whose bundle is larger than the cap (FR-022), **When** it commits, **Then** no
   bundle is sent, the orchestrator keeps its previous backup and shows it as out of date with the
   backup's cause `coordinator.backup.over_cap`, and a recovery restores that previous backup.
4. **Given** a coordinator lost before any backup arrived, **When** it is recovered, **Then** the new
   area holds only the initial layout and the briefing says the area is gone (US5.4).
5. **Given** a bundle sent by a daemon that is not the daemon of the coordinator's current instance
   (an old daemon, a daemon a session was started on by hand), **When** it arrives, **Then** it is
   not stored.
6. **Given** a coordinator with a backup, **When** it is removed (US4), **Then** its backup is
   deleted from the orchestrator's store with its record.

### Edge Cases

- Orchestrator restarts in the middle of a start, a replacement or a removal: it resumes from its
  stored state (FR-014: the instance of an interrupted start is taken over and the start resumed,
  not counted as a failed attempt (FR-005); a removal under way finishes). It never creates a
  second instance for one coordinator.
- The `DaemonTemplate` has no coordinator entry or the quota refuses the pod: the listener's failure
  (`QuotaExceeded`, `Unschedulable`) counts as a failed attempt and its cause is shown.
- A coordinator that crash-loops (its session or daemon is lost again within 10 minutes of each
  `running`): every loss counts against the same series (FR-005), so after 3 it is `failed` with the
  last cause shown, instead of restarting forever.
- A long-lived coordinator lost three times, each after more than 10 minutes of `running`: each loss
  begins a new series, so it is recovered every time and never ends `failed` for spaced losses.
- A coordinator with no selected project, at `create_coordinator` or when
  `set_coordinator_projects` empties the selection while it runs: allowed (FR-021); the session runs
  in its state area, and the next briefing says it has no projects. Its running session is not
  stopped.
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
- Area backup (User Story 6): the link is down when a commit's bundle is due: the daemon sends the
  area's bundle once after the link is next confirmed (FR-022), so a relink never leaves the
  orchestrator behind for longer than the link was down. A pod lost after a commit and before its
  bundle arrived loses that change; the restore gives the last backup and the briefing says later
  changes may be missing.
- A stored bundle that the new daemon cannot verify (`git bundle verify` fails): nothing is
  created from it; the session starts in a new area with the initial layout, as with no backup, and
  the briefing says the area is gone; the backup's cause is `coordinator.backup.restore_failed`.
  The new area is then the coordinator's area: its first bundle replaces the stored one (FR-023),
  since keeping a bundle no daemon could restore would only block every later backup. The cause
  stays until a later restore succeeds.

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
  structured coordinator session there, whose first prompt is the briefing (FR-011). The session
  runs in the coordinator's state area on that daemon (FR-017, FR-018), never in a project's
  location.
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
  or `Failed`, when the daemon has not relinked within 180 s of losing its link while the
  instance exists, or when it relinks without the state area recorded on it (its volume was lost:
  #2689's listener repairs a deleted pod and claim with a fresh volume under the same identity; plan
  research R9). Recovery MUST NOT depend on any data on the lost pod or its volume.
  With `provisioner.crd.onUnlinked: keep` (default `replace`; the local stack sets `keep`) a daemon whose
  instance exists MUST NOT be treated as lost for being unlinked, however long, and its units MUST stay
  `running`; past the 180 s bound it is lost when its instance is found gone, or when its volume holds no
  certificate of the daemon, so that it can never relink. A daemon without an instance is not kept. A coordinator session that ended while its kept daemon was
  unlinked (its pod was restarted) MUST NOT count as a failed attempt (FR-005): a few restarts in a row would otherwise delete the instance with its volume. The restart keeps the credit of the time the coordinator ran (a series of two attempts is not made fatal by a restart). Not covered: a daemon that relinks before the orchestrator's first look at it (2 s after it starts) counts one, and a pod that crash-loops is never retired for it (an operator stops or removes the coordinator); the orchestrator logs a warning past three such restarts in ten minutes. On start the orchestrator MUST create again, under the same identity, the missing instance of a
  daemon it records as running (BUG-2829).
- **FR-009**: On a loss, the orchestrator MUST set the coordinator `recovering`, delete the old
  instance, retire the old daemon's identity (a returning old daemon is refused at link), create a
  new instance, and continue as FR-005 and FR-006. A daemon that relinks within the 180 s bound
  keeps its instance; the orchestrator then starts a new coordinator session only if none is
  running there.
- **FR-010**: Recovery MUST read only orchestrator state: the coordinator record (name, projects),
  the record of FR-002, the coordinator's unit rows (#2450), the task book and the hand-over notes
  of #2309, and the coordinator's area backup (FR-023). Credentials needed on the new daemon MUST be
  handed over again from the orchestrator's records, never copied from the old daemon.
- **FR-011**: The briefing MUST name the coordinator, its selected projects, and every unit of this
  coordinator that was live on the lost daemon (project, worktree, attempt, PR), and say that the
  previous session and its worktrees are gone, and either that its state area is gone (no backup,
  or the restore failed) or that its state area was restored from the last backup and changes
  made after it may be missing (FR-024; amended 2026-12-19, D15). Any other briefing whose start
  attempted a restore (a user start of a `failed` coordinator, FR-024) carries the same area
  sentence. It MUST NOT name any daemon (#2450
  FR-009). On a first start it names the coordinator and its projects only. A coordinator with no
  selected project is briefed that it has no projects. When only the session ended and the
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
  created coordinator gets one pod with the coordinator resources and one session on it, in its
  state area; a worker it
  starts adds no pod; a never-enrolling image is deleted and retried 3 times, then `failed`; deleting
  the pod and its volume claim brings the coordinator back on a new instance with one session whose
  briefing names the interrupted unit and whose state area holds the content committed and backed
  up before the deletion (FR-024, SC-008); an orchestrator restart creates no second instance;
  removing the coordinator leaves nothing within 60 s. It MUST NOT touch `scripts/local-stack-kind.sh`,
  `deploy/helm/micold/ci/local*.yaml` or `scripts/e2e-kind-local.sh`.

### Coordinator state area (milestone 1, the M14 cut of #2453)

Built first, as its own milestone and PR(s) (`Refs #2460`, `Refs #2453`). It needs M2 (#2415,
merged) and M12a (#2451), not the pods of FR-001 to FR-016, and serves both a dedicated pod and a
daemon a coordinator's session is started on by hand (User Story 1, scenario 4).

- **FR-017**: When a coordinator session of a coordinator created through `create_coordinator` is
  started on a daemon, the runtime (not the session) MUST create that coordinator's state area on
  that daemon if it is not there: a worktree of a local git repository on that daemon, one
  repository per coordinator, belonging to no project, with the layout `memory.md`, `decisions.md`,
  `notes/`, `coordinator.toml` and `ledger.md`. `ledger.md` is a mirror written only by the runtime
  from the coordinator's unit rows (#2450). If the state area is already there (same daemon), it is
  reused as it is.
- **FR-018**: The coordinator session MUST be bound to its state area through M2's one session per
  worktree binding: a second session in it is refused, and resume and context reset keep the
  binding. The implicit coordinator of M5 gets no state area (see Clarifications).
- **FR-019**: Each change in the state area MUST be committed in its local repository (one commit per
  change), so its history is kept on that daemon. Nothing is pushed to any git remote; the only copy
  that leaves the daemon is the area backup sent to the orchestrator over the link (FR-022; amended
  2026-12-19, D15).
- **FR-020**: The state area is daemon state (jaro, 2026-12-18): it MUST survive a restart of the
  same daemon and a context reset, and MAY be lost with the daemon. On a new daemon (recovery,
  FR-009) it MUST be restored from the orchestrator's area backup when one exists (FR-024), and
  otherwise created empty with the initial layout; it is never copied from the old daemon or its
  volume. What the new session knows comes from the briefing (FR-011) and the restored area.
  Removing the coordinator
  (FR-007) removes its state area: with its pod for a dedicated pod; otherwise the runtime deletes
  the state area (worktree and local repository) on each daemon that has one, at once when the
  daemon is online and when it relinks when it is not.
- **FR-021**: A coordinator with no selected project MUST be accepted at `create_coordinator`, and
  emptying the selection of a running coordinator through `set_coordinator_projects` MUST be
  accepted without stopping its session; its session runs in its state area as any coordinator's.

### Area backup to the orchestrator (milestones 4 and 5, decisions D15, D17)

- **FR-022**: A daemon whose link verdict lists the backup capability MUST, after a commit in a state
  area, send the orchestrator one bundle of that area's repository (every local branch, with
  history) on the existing link, together with the area's `state` head. Sends are debounced: a
  bundle goes 5 s after the last commit with no further commit, and at most 30 s after the first
  commit not yet sent. After each link confirmation the daemon sends one bundle per area it holds.
  A bundle larger than **4 MiB** is not sent; the daemon sends a notice with the head and the size
  instead. A daemon never sends a bundle to an orchestrator that did not list the capability. The
  daemon does not know which of its areas the orchestrator keeps: it sends for every area, and the
  orchestrator drops what FR-023 does not keep (an area on a daemon a session was started on by
  hand); that cost, at most one bundle per 5 s of commits per area, is accepted.
- **FR-023**: The orchestrator MUST store, in its SQL store (SQLite and PostgreSQL), the latest
  bundle per coordinator with its head, size and receipt time, only when it comes from the daemon
  of the coordinator's current dedicated instance (FR-002), and replace the previous one; any other
  sender's bundle is dropped. An over-cap notice keeps the stored bundle and marks the backup out of
  date (the backup's cause `coordinator.backup.over_cap`) until a later bundle arrives, which clears
  that cause; the cause `coordinator.backup.restore_failed` (FR-024) is cleared only by a later
  successful restore. The backup
  MUST survive an orchestrator restart, MUST be deleted when the coordinator is removed (FR-007), and
  its head, size, time and cause MUST be visible in `get_coordinator_runtime`; the bundle bytes are
  never sent to a client.
- **FR-024**: When the orchestrator starts a dedicated coordinator's session on the daemon of a new
  instance (after a loss, FR-009, or a user start of a `failed` coordinator) and holds a backup, it
  MUST first send the bundle to that daemon, which restores the area by cloning from it (the `state`
  branch with its history, then the `state` worktree), and only then start the session in the
  restored area (FR-006, FR-018). A daemon without the restore capability, or a bundle it cannot
  verify, gets a new area as before (FR-020), and the backup's cause becomes
  `coordinator.backup.restore_failed`; neither counts as a failed attempt (FR-005) nor changes the
  coordinator's own state or cause. An area that already exists on the daemon is left as it is;
  when its `state` head is the backup's head (a restore resumed after an orchestrator restart,
  FR-014), the briefing says restored, else it says nothing about the area.
- **FR-025**: No requirement of this feature may depend on the coordinator daemon's volume
  outliving its pod: with FR-024 a pod and its volume may be lost at any time and the coordinator
  comes back with its session (briefing) and its state area (last backup). The volume may therefore
  be pod-scoped; adding a claim-less storage kind to `DaemonTemplate` is not part of this feature
  (see Clarifications 2026-12-19).

### Dependency on M12a (#2451); M14 (#2453) built here

M14's local cut (#2453) is not a dependency: it is this feature's first milestone (FR-017 to
FR-021), and its PRs say `Refs #2453` as well as `Refs #2460`.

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
- **State area**: a coordinator's worktree of a local git repository on the daemon it is placed on
  (FR-017), bound to its session. Daemon state: may be lost; restored from the area backup on a new
  daemon, or recreated empty when there is none.
- **Area backup**: the latest git bundle of a dedicated coordinator's state area, with its `state`
  head, size, receipt time and cause (FR-023). Orchestrator state: never lost; deleted
  with the coordinator.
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
- **SC-007**: In the state area test, a note and a decision written before a daemon restart and a
  context reset on the same daemon are present and committed after them, in 100% of runs; after a
  pod loss with no backup, the new state area holds only the initial layout (amended 2026-12-19:
  the kind e2e covers the no-backup half in-process only, since its pod loss now has a backup).
- **SC-008**: In the kind e2e, a note committed in a dedicated coordinator's area is in the
  orchestrator's backup within 30 s of the commit, and after the pod and its volume claim are
  deleted it is present, with its commit, in the area of the new instance, in 100% of runs.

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
  in the cluster, it is just not relied on. The area backup goes from the daemon to the
  orchestrator's SQL store inside the cluster; nothing leaves it.
- The 4 MiB bundle cap (FR-022) is far above a coordinator area of notes and decisions (text, a few
  hundred commits), keeps the base64 link frame well under the link's 16 MiB frame limit, and bounds
  the store at 4 MiB per coordinator; the 5 s and 30 s debounce bounds what a pod loss can cost to
  about half a minute of area changes. jaro may change any of them.

## Out of scope

Worker pods and worker placement (M18 #2454), the namespace-quota cap, Pods 4 (#2459), automatic
restart of the units of a lost pod (M9, M19), the rest of plan M14 and durable coordinator state
(push to an internal git server M13, lease and move M15, template copy M16, layout-violation
refusal, `state-unsynced`; the area backup of FR-022 to FR-024 is not a git server and keeps no
history of backups, only the latest),
the coordinator web registry (M21), the local-stack scripts and values files, and the `pod` backend.
Also out: a backup of an area on a daemon a session was started on by hand, and a claim-less
(pod-scoped) storage kind in `DaemonTemplate` (FR-025).
