# Research: coordinator pods and the coordinator state area (#2460, Refs #2453)

Checked against origin/main `6d4da4ea1` (2026-12-18) and M12a's design branch
`origin/claude/project-thread-794ikq` (`specs/2451-coordinator-creation/`, plan and tasks reviewed CLEAN, no
implementation PR yet). Each entry: decision, rationale, alternatives rejected.

## R1. M12a (#2451) state and how this feature merges after it

- **Found**: issue #2451 is open (`in-progress`); no PR exists; its design branch has spec, plan, data model,
  contracts and tasks. Its surface: `/api/ws` requests `create_coordinator {name, projects[], template?}` and
  `set_coordinator_projects {coordinator, projects[]}` (`client_api/messages.rs`, `classify` = `Access::Write`),
  handled in `ws.rs` with the logic in `TokenService` (`tokens.rs`); core `orchestrator/coordinator.rs`
  (`CoordinatorRecord {id, name, creator, projects}`), `CoordinatorStore {create, set_projects, get, list}` in core
  `orchestrator/store.rs`; SQL `db/coordinators.rs`; migration `0018_coordinators.sql` (columns on `coordinators`,
  new `coordinator_projects`). No removal, no start operation, no hook after creation.
- **Decision**: the design PR of this feature (spec, plan, tasks) may merge at any time (documentation only). No
  implementation milestone starts before M12a's implementation PR is merged on origin/main; the milestone's
  unit checks it first (`git log origin/main --grep '#2451'` names a merged `feat(2451)` commit and
  `crates/micold-daemon/src/orchestrator/db/coordinators.rs` exists) and returns `blocked` otherwise. This feature's
  migration takes the next free number at that time (planned `0019`, after M12a's `0018`).
- **Surface this feature adds itself** (because M12a's plan has none of it): `remove_coordinator`,
  `start_coordinator`, `start_coordinator_session` (contracts/coordinator-api.md); a `CoordinatorHooks` callback
  that `TokenService::create_coordinator` calls after its commit (one call added to M12a's method, or, if M12a lands
  with its own event, an adapter onto it); `CoordinatorStore::get` is reused as is. If M12a lands with a different
  shape (another id type, a removal of its own, a template parameter), only `orchestrator/coordinator_hooks.rs`
  (the adapter) and the request arms change.
- **Alternatives**: build M12a's surface here (rejected: it is another thread's open work, two writers of one table);
  wait for M12a before planning (rejected: the scope asks for the plan now, and nothing here depends on M12a's
  internals beyond the four reads above).

## R2. Where the state area lives on the daemon and how the session binds to it

- **Decision**: one local git repository per coordinator at `<data_dir>/coordinator-areas/<coordinator id>/`, with
  the state area as its worktree `state` at `<repo>/.claude/worktrees/state` (branch `state`). The session location
  is then `SessionLocation::Worktree("state")` of a catalog project whose path is the repository, so M2's binding
  (feature 776 occupancy, #2415's policy row) applies with no new location kind. The catalog project carries
  `area: Some(CoordinatorAreaTag {coordinator})`; such a project is never announced in `project_identities`, never
  synced to the orchestrator's project registry, refused for the user's add, remove and rename (it belongs to no
  project), and shown in the client under the coordinator's name.
- **Rationale**: `SessionLocation::cwd` already resolves `repo/.claude/worktrees/<dir>`; one existing binding path,
  one existing resume path. The data dir is on the daemon's volume (#2309), so the area survives a daemon restart
  and is lost with the volume (FR-020).
- **Alternatives**: a third `SessionLocation` variant (rejected: every match on the enum, the wire and the client
  change for one caller); a plain directory without git (rejected: FR-019 needs commits); registering the area as a
  normal project (rejected: it would enter the tenant's project registry and be selectable as a project).

## R3. How the session is started in the area, with the coordinator role

- **Decision**: one new link request `ClientMsg::CoordinatorSessionStart {req, coordinator, name, provider,
  first_prompt, require_existing_area}`: the daemon creates the area if absent (layout of FR-017, one initial
  commit), registers the tagged catalog project, creates one structured session at `Worktree("state")` with role
  `coordinator` at depth 0, and answers `OperationResult::CoordinatorSessionStarted {session, area_created}`. A live
  session in the area answers `Occupied` with that session (M2). `require_existing_area: true` with no area answers
  `ErrorKind::NotFound` reason `area_missing` and creates nothing (R9).
- **Rationale**: #2414 FR-004 has the daemon decide the role from the creation path, never from a client value; a
  dedicated creation path is that path. One message keeps area creation and session start atomic on the daemon's
  event loop (the catalog's single writer).
- **Alternatives**: `SessionCreate` plus a role field (rejected: a client-supplied role, against #2414 FR-003/004);
  two messages, area then session (rejected: a crash between them leaves an area with no session and two failure
  paths to test).

## R4. Commit per change (FR-019) and the ledger mirror (FR-017)

- **Decision**: the daemon watches the area with the `notify` crate it already uses (`config_watch.rs`), debounces
  2 s, and runs `git add -A && git commit` with the runtime's git identity (`git_identity.rs`) and a message naming
  the changed paths; nothing is pushed (no remote is configured). `ledger.md` is written only by
  `ClientMsg::CoordinatorLedgerWrite {coordinator, content}` from the orchestrator, rendered from the coordinator's
  unit rows, sent at each coordinator session start and after a unit of that coordinator is recorded or changes
  state; the daemon commits it as its own change. A session edit to `ledger.md` is overwritten at the next write.
- **Alternatives**: commit at each structured turn end (rejected: a write by a tool outside a turn, or by the
  runtime, would wait; the e2e cannot produce a model turn without a signed-in CLI); a git hook (rejected: the
  session does not run git for its notes).

## R5. The coordinator pod supervisor

- **Decision**: NEW `orchestrator/coordinator_pods.rs`: one reconcile task per coordinator with a dedicated pod
  (a per-coordinator slot, as `Supervisor` keeps per daemon), ticking every 5 s and on events (created, linked,
  removed, start). Each tick reads the stored record (FR-002), the provisioned row and instance state
  (`Provisioner::state`, `SqlProvisionedStore::get`), the link (`Hub::has_link`) and the daemon's sessions
  (`DaemonProbe::sessions`), and applies the pure transition function of core `orchestrator/coordinator_pod.rs`.
  Pure rules (states, series, attempt counting, 10-minute window, 180 s relink bound) live in core and are unit
  tested with a fake clock; the daemon side only performs the effects.
- **Rationale**: a polling reconcile is restart-safe by construction (FR-014): the same function runs after an
  orchestrator start; it needs no new event plumbing through `link.rs`, only `has_link` and the existing
  `ProvisioningService::linked` notification as a wake-up.
- **Alternatives**: extend #1957's `Supervisor` with a coordinator mode (rejected: it is one row per daemon with
  owner semantics, and a coordinator spans several rows over its life); events only, no tick (rejected: the 180 s
  relink bound needs a clock anyway, and a missed event would stall a coordinator).

## R6. One provisioned row per attempt

- **Decision**: each attempt is a new `ProvisionedRow` (id `prov-<uuid>`, name `coordinator-<coordinator id
  prefix>-<n>`, settings `settings_for(template, Role::Coordinator)`) started through `Supervisor::start`; a failed
  or lost attempt's row is removed through `Supervisor::remove` (the instance and everything the listener made go
  with it, FR-007) before the next row is created. The record's `instance` column names the current row.
- **Rationale**: a new daemon id per attempt gives the "retire the old identity" of FR-009 for free (the old id is
  revoked, `EnrollmentService::revoke_daemon`, and never reused) and avoids recreating an instance under a name
  whose deletion the listener is still finishing.
- **Alternatives**: reuse one row and restart it (rejected: same instance name races the listener's finalizer;
  a returning old daemon would have the same identity as the new one).
  Take-over is the exception: a row whose start was interrupted by an orchestrator restart, with its instance live
  and not being finalised, is adopted by `ensure` (plan Design 6) instead of replaced; a row interrupted while its
  instance was being deleted (cancel or enrol timeout) must not be taken over.

## R7. Retention and resources from the template (FR-003, FR-007)

- **Decision**: NEW `TemplateApi` beside `InstanceApi` in `provisioning/crd.rs` (`KubeTemplates::get`), reading the
  `DaemonTemplate` the deployment names (`ProvisioningSettings::crd_template`); the orchestrator Role already allows
  `get` on `daemontemplates` (`provisioner-crd-rbac.yaml`). Retention is template-wide (`spec.storage.retention`,
  `micold_core::daemon_instance::spec::Retention`), not per role: the spec's "coordinator entry says keep" is read as
  "the template the coordinator instances use says keep". `keep` makes the coordinator `failed` with
  `coordinator.pod.retention_keep` and creates nothing; a missing template counts as a failed attempt
  (`Unsupported`).
- **Alternatives**: a per-role retention field in the CRD (rejected: a CRD change owned by #2689 for one check);
  forcing `delete` on the instance (rejected: the instance has no storage field; the template decides).

## R8. Which units belong to a coordinator

- **Found**: `NewUnit` has no coordinator; `start_unit` always attributes to the implicit coordinator. Units are
  recorded only on the orchestrator's own start path (`directory.rs` `record_unit`); an agent's `create_session` on
  its daemon records no unit (2450 spec, follow-up for M7/M18).
- **Decision**: `NewUnit::for_coordinator(CoordinatorId)`; `record_unit` attributes a unit started on a
  coordinator's dedicated daemon to that coordinator (lookup by daemon in the coordinator runtime store). The
  briefing lists the unit rows the store has; worker sessions a coordinator agent starts by MCP get rows once M7/M18
  report them. Stated in the user guide.
- **Alternatives**: report agent starts to the orchestrator here (rejected: it is M7/M18's link work, out of
  scope).

## R9. A repaired pod with a fresh volume (spec FR-008, decision D10)

- **Found**: #2689's listener repairs a deleted pod and claim, and the repaired daemon re-enrols under the same
  identity (#2689 US4 independent test). Deleting a coordinator's pod and claim (US3, SC-003) therefore ends with
  the same daemon relinking within the 180 s bound, which FR-009 alone would keep, contradicting US3.1 ("a daemon
  of a new instance").
- **Decision** (agent-resolved, recorded in the spec's FR-008 and the ledger as D10): a coordinator daemon that
  relinks without the state area recorded on it has lost its volume and is treated as lost. The orchestrator
  restarts the session with `require_existing_area: true`; `area_missing` is a loss (FR-009 replaces the instance).
  A relink with the area present (same volume, US3.3) keeps the instance.
- **Probe** (one classification per observation): the restart is sent only while linked and only when the recorded
  session is missing from `DaemonProbe::sessions`; a listed session sends nothing (US3.3). The answer classifies:
  `area_missing` → loss; `CoordinatorSessionStarted` → session end (that session is the restart, counted by the
  series rule); `Occupied` → the session is there after all, the instance kept and the named session recorded,
  nothing counted. A fresh volume is thus first seen as "session gone, daemon online" but counted once, as a loss,
  never also as a session end.
- **Alternatives**: a volume id in the link announcement (rejected: a protocol field for what one request answers);
  keep the instance and start a new area on the repaired daemon (rejected: contradicts US3.1 and SC-003).

## R10. Removing a coordinator (FR-007, FR-020)

- **Decision**: `remove_coordinator` sets the stored record `removing`, cancels a start or recovery in flight
  (`Supervisor::cancel`), stops the session, removes the current row (`Supervisor::remove`), sends
  `CoordinatorAreaRemove {coordinator}` to every daemon in `coordinator_areas` that is online and marks the others
  `remove_pending` (sent on their next link, from the `linked` wake-up), then sets `removed`. M12a's coordinator row
  is not deleted (units keep their foreign key to it); the record's `removed` state refuses every later request on
  it, and a removed coordinator is left out of every list this feature returns.
- **Alternatives**: delete M12a's row (rejected: `units` has a foreign key to it; changing it is M12a's table).

## R11. Timing knobs for the kind e2e

- **Decision**: the 120 s enrol bound (`CrdBounds::enrol`) and the 180 s relink bound get environment overrides
  (`MICOLD_PROVISION_CRD_ENROL_SECS`, `MICOLD_COORDINATOR_RELINK_SECS`), set by the chart from
  `provisioner.crd.enrolSeconds` and `coordinators.relinkSeconds` (defaults 120 and 180, unchanged), and set to
  30 and 150 in the new `deploy/helm/micold/ci/coordinator.yaml`. The relink bound stays above the listener's
  120 s repair bound (#2689 SC-005, a pod start, not a knob) as the spec's Assumptions require, so in C7 the
  repaired daemon always relinks first and the loss is always the `area_missing` path (R9), never a race with the
  relink timeout. The bound values themselves are tested at their defaults in core with a fake clock.
- **Budget** of the `coordinator` shard (worst case per step with these knobs, against the 25 min `timeout-minutes`
  of `ci.yml` kube-e2e):

  | step | worst case | why |
  |---|---|---|
  | setup (kind, images, release) | 270 s | the ~4.5 min every shard pays |
  | C4 | 180 s | SC-001 |
  | C5 | 30 s | one session start |
  | C6 | 240 s | 3 × (listener status ≤ 30 s + enrol 30 s) + 60 s leak check; image restore is one patch |
  | C7 | 330 s | relink bound 150 s + a new start 180 s (typical: repair ≤ 120 s, then the start) |
  | C8 | 120 s | orchestrator rollout ≤ 60 s, take-over and relink ≤ 60 s |
  | C9 | 60 s | FR-007 cleanup bound |
  | total | 1230 s (20.5 min) | under 25 min; typical ~12 min |

  C1 to C3 add at most ~90 s (one daemon start already running in the shard, two session starts, one restart) to
  the `provisioner` shard.
- **Rationale**: three never-enrolling attempts at 120 s plus a 420 s recovery would not fit the kind shard's
  25 min timeout beside the other steps.
- **Alternatives**: a separate shard per milestone (rejected: each pays ~4.5 min of setup); defaults in e2e
  (rejected: timeout).

## R12. Dependencies

No new crate. `notify` (workspace, 9.0.0), `kube` 5.3.0, `k8s-openapi` 0.29.0, `sqlx`, `uuid` and `git` (process)
are already used. Checked on crates.io 2026-12-18: nothing to re-pin for this feature.

## R13. Area backup to the orchestrator (milestones 4 and 5, D15, D17)

- **Decision**: a `git bundle create --branches` of the area's repository, sent by the daemon as a control frame on the
  existing link (`ClientMsg::CoordinatorAreaBundle`, the `DaemonFacts` pattern of #2452: capability in announcement
  and verdict, `try_send(control_frame(..))` from the dial loop), stored whole in the orchestrator's SQL store, sent
  back on the orchestrator's own conversation (`CoordinatorAreaRestore`, the `CoordinatorSessionStart` pattern of M1)
  and restored with `git clone` from it.
- **Why a whole bundle, not an incremental one**: an area of notes is small; a whole bundle needs no base on the
  orchestrator and makes "latest wins" a single upsert. The 4 MiB cap bounds the frame (about 5.4 MiB base64, under
  `MAX_FRAME_LENGTH` 16 MiB) and the store.
- **Why the link, not a git server**: M13's internal git server is out of scope; the link is already authenticated
  per daemon, so the orchestrator knows the sender's daemon id and can keep only the current instance's bundle.
- **Why a control frame, not a routed conversation from the daemon**: the daemon opens no conversations to the
  orchestrator today; `DaemonFacts` already shows a daemon-initiated, fire-and-forget push, resent on the next tick.
  Here the next commit or the next link confirmation resends.
- **Debounce**: 5 s after the last commit (a session writing several files commits each after 2 s, `SETTLE`), at most
  30 s after the first unsent commit, so a busy coordinator is still backed up.
- **Volume**: nothing to change: every coordinator instance has retention `delete` (FR-007) and recovery deletes the
  old instance (FR-009). A claim-less storage kind (`emptyDir`) would change `Storage` in
  `crates/micold-core/src/daemon_instance/spec.rs` and the listener's claim handling in `crates/micold-core/src/kube/`;
  it is a follow-up (FR-025), close to D14's worker volumes.
- **Alternatives**: push to a remote (rejected: no git server in this cut; FR-019); the orchestrator pulling on each
  reconcile tick (rejected: a bundle every 5 s whether or not anything changed); keep every backup (rejected: the store
  only needs the latest to restore).
