# Implementation Plan: A daemon pod per coordinator, recreated from orchestrator state, with the coordinator state area (Pods 5 cut; Refs #2453)

**Branch**: `claude/project-thread-20qzqf` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2460-coordinator-pods/spec.md` (clarified; decisions D1 to D10 in `autopilot.yml`). Builds on
#2689 (crd backend, merged PR #2706), #1957 (`Provisioner`, `Supervisor`), #2450 (units), #2415 (M2 binding),
#2414 (stored role) and M12a #2451 (not merged; see *Merge order after M12a*).

## Summary

Milestone 1 (Refs #2453) gives a coordinator a **state area** on the daemon its session runs on: a local git
repository per coordinator under the daemon's data dir, its worktree `state` bound to the coordinator session
through the existing one-session-per-worktree binding, committed per change, lost with the daemon. One new link
request starts a coordinator session there with role `coordinator`. Milestones 2 and 3 give every coordinator created
through `create_coordinator` (with the `crd` backend) a **dedicated daemon pod**: a pure core state machine decides,
an orchestrator reconcile task acts through #1957's `Supervisor` and #2689's `DaemonInstance`s, and a new SQL record
(orchestrator state, never lost) is the only input to recovery. A lost pod is replaced and a new session briefed from
that record, the unit rows and M12a's coordinator record; removal releases everything. Milestones 4 and 5 (amendment
2026-12-19, ledger decisions D15, D17) back the area up (M4) and restore it (M5): after each commit the daemon sends a git bundle of the area to the
orchestrator as a control frame on the existing link (the `DaemonFacts` pattern, debounced, 4 MiB cap); the
orchestrator keeps the latest per dedicated coordinator in its SQL store and, before starting the coordinator on a new
instance, sends it back on its own conversation (the `CoordinatorSessionStart` pattern); the daemon clones the area from
it. The daemon's volume is then disposable (FR-025).

## Technical Context

**Language/Version**: Rust (workspace edition, stable via `mise`); TypeScript client for one list column and i18n.

**Primary Dependencies**: none new (R12: `notify` 9.0.0, `kube` 5.3.0, `k8s-openapi` 0.29.0 are already the latest
and in use; `git` runs as a process as in `repo_clone.rs`).

**Storage**: orchestrator SQL store (SQLite and PostgreSQL), migration `0019_coordinator_runtime.sql` (number after
M12a's 0018; data-model.md), and `0020_coordinator_area_backups.sql` (M4: one bundle per coordinator, at most 4 MiB; M5 reads it);
daemon: files and a git repo on the daemon's volume (may be lost).

**Testing**: core unit tests (`mise run test-core`); daemon integration tests (`micold-daemon/tests/`, real git in
a temp dir; in-process orchestrator with `FakeInstances`, `FakeProvisioner`, a fake clock); client Jest tests; kind
e2e (`micold-e2e` harness scripts, label `run-e2e`).

**Target Platform**: Linux daemons and orchestrator as Kubernetes pods (kind locally); web client on three browsers.

**Project Type**: Rust workspace (core, daemon/orchestrator) plus the React Native web client.

**Performance Goals**: SC-001 running within 180 s; SC-003 within 420 s; reconcile tick 5 s per coordinator.

**Constraints**: at most one instance and one coordinator session per coordinator at every moment (FR-013); no
daemon id in any briefing, answer or event (SC-006); no new pod right for the orchestrator (FR-001); local-stack
files untouched (FR-016).

**Scale/Scope**: a handful of coordinators per tenant (so at most a few 4 MiB backups each); four milestones.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

| Principle | Result |
|---|---|
| I. Test-First | PASS. Every behaviour has a red test first (see *Test strategy*); every milestone ships a kind e2e step that fails without it (quickstart C1 to C9; M4's C4 backup wait fails without M4, since no backup is ever shown; M5's C7 restore check fails without M5, since without a restore the area after the pod loss holds only the initial layout). The e2e uses the real daemon image, real listener and real AI CLI binary; only the never-enrolling image is a deliberate broken image, not a stand-in. |
| II. Multi-Session | **Deviation, justified** (Complexity Tracking row 1): after a pod loss the coordinator session is not restored; a new briefed session starts (jaro, 2026-12-18, D1/D4). M4 and M5 narrow it: the session's state area is restored from the orchestrator's backup (D15), so only the conversation and changes after the last backup are lost. Durable state stays the orchestrator's. Isolation: one area per coordinator, one session per area (M2 binding); two coordinators never share a daemon or area. |
| III. Worktree Integration | **Amendment named** (Complexity Tracking row 2): the coordinator session runs in a worktree the runtime creates and deletes, but of a repository that is not a project (D8; `specs/2286-coordinator/plan.md` principle III row names this amendment for M2 and M14). No session runs in an unmanaged directory; the area's lifecycle is the runtime's (creation, removal on every daemon, FR-020). |
| IV. Kubernetes Runtime, User-Owned Data | PASS. Pods only (`DaemonInstance` through the listener); orchestrator state in its SQL store in the cluster; the area on the daemon's volume; its backup (M4) goes over the link into the orchestrator's SQL store, in the cluster; no git remote, nothing leaves the cluster (FR-019). |
| V. TS client, Rust core | PASS. Rules in core (`coordinator_pod.rs`, `briefing.rs`); client types generated from `client_api/messages.rs` (`scripts/api-types.sh`); `PodRecord::instance` has no `Serialize`, so a daemon id cannot reach the wire (invalid state unrepresentable). |
| VI. Linux, web reach | PASS. Only new strings and one column in the existing provisioned-daemons card; client tests run on the three engines as today. |
| VII. Documentation | PASS. NEW `docs/user-guide/coordinators.md` (SUMMARY entry), updates to `provisioned-daemons.md` and `daemon-templates.md` (retention `delete` required) in the milestone that ships each behaviour. |
| VIII. Reusable UI | PASS. The coordinator state and cause reuse the provisioned-daemons row and its existing failure text component; no new widget. |

## Project Structure

### Documentation (this feature)

```text
specs/2460-coordinator-pods/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/coordinator-api.md     # /api/ws requests, view, refusals
├── contracts/link-protocol.md       # the three link messages, capability, version bump; M4: bundle; M5: restore
└── tasks.md                         # tasks unit
```

### Source Code

```text
crates/micold-core/src/
├── orchestrator/coordinator_pod.rs   # NEW (M2): PodState, PodRecord, Observation, Effect, step(), Bounds
├── orchestrator/briefing.rs          # NEW (M1, extended M3): Briefing kinds, render()
├── orchestrator/unit.rs              # NewUnit::for_coordinator (M2)
├── orchestrator/store.rs             # UnitStore::start_unit honours it; MemoryUnitStore too (M2)
├── orchestrator/mod.rs               # pub mod + re-exports
├── protocol/messages.rs              # CoordinatorSessionStart, CoordinatorLedgerWrite, CoordinatorAreaRemove, answers (M1)
├── protocol/version.rs               # PROTOCOL_VERSION + 1, one edit (M1)
├── project.rs                        # Project::area: Option<CoordinatorAreaTag> (M1)
├── structured/attachment.rs (M4)     # picture_bytes::option submodule beside the existing helper (Option<Vec<u8>>)
├── work_order.rs                     # CAP_COORDINATOR_AREA = "coordinator-area/1" (M1); CAP_COORDINATOR_AREA_BACKUP (M4), CAP_COORDINATOR_AREA_RESTORE (M5)
├── protocol/messages.rs (M4, M5)     # M4: ClientMsg::CoordinatorAreaBundle (daemon→orchestrator control); M5: CoordinatorAreaRestore + answer
├── orchestrator/briefing.rs (M5)     # AreaFate {Restored {head}, Gone}: the area sentence of any briefing whose start tried a restore
└── client_api/{messages.rs,classify.rs}  # requests and CoordinatorRuntimeView (M1, M2), ProvisionedSummary.coordinator (M2); CoordinatorRuntimeView.backup (M4)
crates/micold-daemon/src/
├── state_area.rs                     # NEW (M1): create, layout, worktree, commit watcher, ledger write, remove; M4: bundle(); M5: restore()
├── orchestrator_link/area_backup.rs  # NEW (M4): pure debounce rule (5 s quiet, 30 s max) + sender, as facts.rs
├── orchestrator_link/dial.rs         # M4: send due bundles as control frames when the verdict listed the capability; one per area after confirm
├── server.rs                         # three ClientMsg arms (M1); refusal of CoordinatorAreaBundle (M4); CoordinatorAreaRestore arm (M5)
├── state.rs, catalog.rs              # tagged project: create session with role coordinator; hidden from identities and user ops (M1)
├── orchestrator_link/mod.rs, orchestrator/list.rs, orchestrator/watch.rs  # announce coordinator-area/1; tagged projects out of project_identities (M1); announce coordinator-area-backup/1 (M4), coordinator-area-restore/1 (M5)
└── orchestrator/
    ├── coordinator_runtime.rs        # NEW (M1): service behind the requests; area records; removal of areas (online now, pending on link)
    ├── coordinator_pods.rs           # NEW (M2-M3): reconcile tasks, effects through Supervisor, hooks
    ├── coordinator_hooks.rs          # NEW (M2): adapter onto M12a's create point (R1); M5: `Ports::session` restores before the start, area sentence (first briefing rendered here when a restore was tried), `retire_lost` unchanged
    ├── db/coordinator_runtime.rs     # NEW (M1): SqlCoordinatorRuntimeStore (both tables); M4: the backups table
    ├── db/mod.rs                     # + module
    ├── provisioning/crd.rs           # TemplateApi + KubeTemplates (M2); enrol bound from env (M2)
    ├── provisioning/service.rs       # coordinator_owned refusal; summary.coordinator (M2)
    ├── directory.rs                  # coordinator_session_start / ledger / area_remove conversations (M1); record_unit attribution (M2); area_restore conversation (M5)
    ├── link.rs                       # wake coordinator pods on `linked` (M3), pending area removals are per link in directory.rs (M1); M4: Inbound::AreaBundle
    ├── area_backups.rs               # NEW (M4): accept a bundle only from the current instance's daemon; one pending slot per coordinator, one writer task
    ├── ws.rs                         # request arms (M1, M2, M3); backup in the runtime view (M4)
    ├── tokens.rs                     # one call to CoordinatorHooks after create_coordinator commits (M2)
    ├── config.rs                     # MICOLD_COORDINATOR_RELINK_SECS, MICOLD_PROVISION_CRD_ENROL_SECS (M2, M3)
    └── mod.rs                        # wiring, restore on start (M3)
crates/micold-daemon/migrations/{sqlite,postgres}/0019_coordinator_runtime.sql   # NEW (M1)
crates/micold-daemon/migrations/{sqlite,postgres}/0020_coordinator_area_backups.sql   # NEW (M4)
crates/micold-daemon/tests/
├── state_area.rs                     # NEW (M1) (+ every_test_file_is_wired)
├── orchestrator/ws_coordinator_runtime.rs   # NEW (M1, extended M2-M3)
├── orchestrator/coordinator_pods.rs  # NEW (M2-M3): fakes + fake clock
├── orchestrator_link/area_backup tests (in-file) and tests/orchestrator/coordinator_area_backup.rs   # NEW (M4: storing; M5: restoring cases)
└── fixtures/orchestrator/{sqlite,postgres}/v0019.sql, v0020.sql (M4)
apps/client/src/features/settings/ProvisionedDaemons.tsx   # coordinator state, cause, owned refusal (M2)
apps/client/src/i18n/{en,pl}.json                          # coordinator.* keys (M2)
apps/client/tests/settings/provisionedDaemons.test.tsx     # (M2)
packages/protocol/{schema/client-api.schema.json, src/generated/client-api.ts}  # regenerated
deploy/helm/micold/values.yaml, templates/orchestrator-config.yaml or deployment.yaml (env)  # coordinators.relinkSeconds, provisioner.crd.enrolSeconds (M2, M3)
deploy/helm/micold/ci/coordinator.yaml                     # NEW (M2): shortened bounds for the shard
scripts/e2e-kind-coordinator-area.sh                       # NEW (M1): C1-C3, in the provisioner shard
scripts/e2e-kind-coordinator.sh                            # NEW (M2): C4-C9, the coordinator shard; M4: C4 waits for the backup; M5: C7 checks the restore
scripts/e2e-kind.sh, scripts/e2e-inventory.txt, scripts/tests/e2e-images.test.sh, .github/workflows/ci.yml (shard row)
docs/user-guide/coordinators.md (NEW), docs/SUMMARY.md, docs/user-guide/provisioned-daemons.md, daemon-templates.md
```

Not touched (FR-016): `scripts/local-stack-kind.sh`, `deploy/helm/micold/ci/local*.yaml`, `scripts/e2e-kind-local.sh`.

**Structure Decision**: rules in core, effects in the orchestrator, file work in the daemon, as #1957 and #2450 split
them. The daemon-side work is one file (`state_area.rs`) behind three link arms.

## Design

1. **State area on the daemon (M1; FR-017 to FR-020; R2 to R4).** `state_area.rs` creates
   `<data_dir>/coordinator-areas/<id>/` (`git init`, layout, initial commit, `.git/info/exclude` with `.claude/`),
   `git worktree add .claude/worktrees/state -b state`, and registers the catalog project with `area` set. The
   `CoordinatorSessionStart` arm (contracts/link-protocol.md) creates the session through `create_session_in_mode`
   at `Worktree("state")` through a new runtime creation path in `state.rs` that records role
   `coordinator` (`micold_core::depth::Role::Coordinator`), depth 0 (#2414's daemon-decided role). A `notify` watcher per area (started when the area is created or found on
   boot) commits each settled change after 2 s. `CoordinatorAreaRemove` kills and deletes the area's sessions, drops
   the watcher, unregisters the project and removes the directory. Tagged projects are skipped in
   `project_identities`, the registry sync and user `ProjectAdd/Remove/Rename`.
2. **Coordinator runtime service (M1; FR-017, FR-018, FR-020, FR-021).** `coordinator_runtime.rs` serves
   `start_coordinator_session` (refuses `implicit`, `removed`, a dedicated pod, an offline or too old daemon), builds
   the first briefing (`Briefing::first`, projects from M12a's `CoordinatorStore::get`; none: "no projects"), sends
   `CoordinatorSessionStart` through a new `directory.rs` conversation, writes the `coordinator_areas` row and the
   `coordinator_runtime` row (`placement: none`), and sends the ledger mirror. `remove_coordinator` (M1 part) removes
   every area: online daemons now, offline ones marked `remove_pending` and sent once per link of the daemon (the per-link loop `migrate_linked` uses, shared as
   `InProcess::on_each_link` in `directory.rs`, which sees every daemon's link, not only a provisioned one's). `set_coordinator_projects` needs nothing: the next briefing reads the selection (FR-021).
3. **Pure pod rules (M2; FR-004, FR-005, FR-008, FR-009, FR-013).** `coordinator_pod::step` as in data-model.md, with
   `Bounds::default()` = 3 attempts, 600 s stable window, 180 s relink. Inputs are observations, outputs effects; no
   I/O, fake clock in tests.
4. **Starting a dedicated pod (M2; FR-001, FR-003, FR-006, FR-007 keep, US2.4, US2.5).** `CoordinatorHooks::created`
   (called by M12a's `create_coordinator` after commit) inserts the `coordinator_runtime` row: `dedicated` +
   `starting` when the provisioner is on with backend `crd`, else `none` (US1.4), and returns at once. The reconcile
   task (`coordinator_pods.rs`) reads the template (`TemplateApi`, R7): retention `keep` fails with
   `coordinator.pod.retention_keep`, no attempt; else inserts a `ProvisionedRow` with `settings_for(template,
   Role::Coordinator)` and calls `Supervisor::start` (R6). `ListenerNotRunning` keeps the attempt pending, uncounted.
   An enrol timeout (`LinkTimeout`), `Failed` instance or refused start removes the row (`Supervisor::remove`) and
   counts; the third is `failed` with the cause. Online: it adds each selected project by repository URL
   (`directory.rs` `add_url`, the existing path, which re-hands credentials from the orchestrator's records,
   FR-010) and sends `CoordinatorSessionStart`; `running` once the session id is back (FR-004).
   `start_coordinator` resets the series. Units started on the dedicated daemon are attributed to it (R8).
5. **Owner refusal and visibility (M2; FR-015).** `ProvisioningService::handle` refuses `Stop`, `Remove`, `Replace`,
   `Edit` and `Start` of a row named by a `coordinator_runtime.instance`, reason `coordinator_owned`, naming the
   coordinator. `summary_of` adds `coordinator {id, name, state, cause}`; the client shows them in the row with
   i18n keys `coordinator.*`.
6. **Loss and recovery (M3; FR-008 to FR-012, FR-014, R9).** Each tick observes: instance absent or `Failed`; the
   link down past `relink` (`unlinked_since`, set on the first tick that sees `!has_link`); the session gone from
   `DaemonProbe::sessions`. While linked and the recorded session is missing from `DaemonProbe::sessions` (after a
   relink or not), the task sends one `CoordinatorSessionStart` with `require_existing_area: true` and the
   `after_session_end` briefing, and its answer alone classifies the observation, once: `area_missing` is a loss (the
   volume is fresh, D10); `CoordinatorSessionStarted` is a session end (the new session is the restart); `Occupied`
   means the session is there after all (US3.3): the instance is kept, the named session recorded, nothing counted.
   A session listed by `DaemonProbe::sessions` sends nothing. A loss:
   state `recovering`; collect the coordinator's `running` units on the old daemon, set them `stopped` (FR-012);
   `Supervisor::remove` the old row; `revoke_daemon` the old id (a returning daemon is refused at link); then as M2's
   start, with `Briefing::after_loss(name, projects, units)`. A session end with the daemon online: one new session
   with `Briefing::after_session_end`, counted by the series rule. On orchestrator start (`mod.rs`, after
   `Supervisor::restore`), every non-`removed` dedicated record gets its task: an existing instance is taken over
   (FR-014), a missing one is recreated as a loss, `removing` is finished. Take-over: a `Running` row is kept as is; a
   row `restore` marked `Failed {interrupted}` (a start under way when the orchestrator stopped) is started again
   through `Supervisor::start` on the **same** row, whose crd `ensure` takes over the existing `DaemonInstance`
   (`AlreadyExists` with the same daemon id, unsuspended if needed; `provisioning/crd.rs`); the transition
   `Failed → Starting` is allowed (`check_transition`). The interruption is no failed attempt: FR-005's list is
   closed, so the series count is unchanged and the enrol clock restarts. The compare-and-set on `instance` and one task per
   coordinator keep FR-013.
7. **Removal of a dedicated pod (M3; FR-007, US4).** `remove_coordinator` on a dedicated coordinator: state
   `removing`, `Supervisor::cancel` of a start in flight, end the session, `Supervisor::remove` the row (the listener
   deletes pod, Secret and claim, retention `delete`), delete the area rows, `removed`. Two removals, or a removal
   and a recovery: the per-coordinator task serialises them; `removing` wins over any recovery effect.
8. **Area backup (M4) and restore (M5) (FR-019 amended, FR-020, FR-022 to FR-025, US6; research R13; split D17).**
   Reuses three existing patterns, adds no new channel:
   - *Daemon, sending* (M4; the `DaemonFacts` pattern, `orchestrator_link/facts.rs`): `state_area::Area::bundle()` runs
     `git bundle create <tmp> --branches` in the area's repository and returns the bytes and the `state` head, or the
     size alone when it is over `BUNDLE_CAP` (4 MiB). Every commit the area makes (watcher, ledger write, creation)
     marks the area dirty in `DaemonState` (one `tokio::sync::Notify`, no extra task per area).
     `orchestrator_link/area_backup.rs` holds the pure rule (`BackupRule`: due 5 s after the last mark, or 30 s after
     the first unsent one; manual clock in tests) and, in the dial loop beside the facts `Reporter`, sends each due
     area as `ClientMsg::CoordinatorAreaBundle` through the same `try_send(control_frame(..))`, only when the verdict
     listed `coordinator-area-backup/1`. A full channel or a dropped link leaves the area dirty; after each link
     confirmation every area is marked due once (FR-022). Bundles are made on a blocking thread, one at a time, and an
     area's bundles are sent in the order they were made.
   - *Orchestrator, storing* (M4): `link.rs` `inbound` maps the frame to `Inbound::AreaBundle` when the daemon announced
     the capability (as `Inbound::Facts`), and hands it to `area_backups.rs` without waiting on SQL. `area_backups.rs`
     keeps one pending slot per coordinator (a `Mutex<HashMap<coordinator, frame>>`): a frame replaces the one still
     pending for its coordinator, and one orchestrator-wide writer task, woken by a `Notify`, takes the slots and
     stores them one at a time. A coordinator's frames are therefore stored in the order the orchestrator received
     them, never an older one over a newer one (FR-023: the latest), and memory holds at most one pending bundle per
     coordinator. It stores (upsert) only when `coordinator_runtime.instance` of that coordinator, in the sender's
     tenant, is the sender's daemon id and placement is `dedicated`; else it drops it with a debug log (FR-023). An
     over-cap notice sets the row's `cause` to `coordinator.backup.over_cap` and keeps the bytes; a later bundle
     clears it. `remove_coordinator`'s final step deletes the row with the area rows (Design 7).
   - *Orchestrator, restoring* (M5; the `CoordinatorSessionStart` conversation in `directory.rs`): `Ports::session` in
     `orchestrator/coordinator_hooks.rs` (the one `PodPorts::start_session` implementation), for a start with
     `require_existing_area: false` on a daemon that announced `coordinator-area-restore/1` and a stored backup, first
     sends `ClientMsg::CoordinatorAreaRestore {coordinator, name, head, bundle}` on the orchestrator's own
     conversation, then the session start. The outcome picks the area sentence, appended to the briefing of whatever
     kind: `AreaFate::Restored {head}` on `restored: true`, or on `restored: false` with the backup's head; no sentence
     on `restored: false` with another head; `AreaFate::Gone` after `bundle_invalid`, a daemon without the capability,
     or no backup on an after-loss start. When a restore was tried for a first start, `Ports::session` renders
     `Briefing::first` itself with the sentence and passes it to `coordinator_runtime::start_in_area` as `Some`;
     `start_in_area`'s own `Briefing::first` fallback stays for every other first start, so `coordinator_runtime.rs`
     does not change. `retire_lost` (same file) keeps preparing the after-loss text without the area; `Ports::session`
     appends the sentence to it, so an after-loss briefing always has one.
     *No answer* (the 60 s `COORDINATOR_AREA_DEADLINE` passed, or the conversation failed) is not a failed restore:
     the daemon shapes areas one at a time (`state_area.rs` `SHAPING`, which `restore()` takes too), so the session
     start sent next waits behind a restore still running, and its answer decides: `area_created: false` means the
     restore made the area (a new instance's volume holds no other), giving `Restored` with the backup's head;
     `area_created: true` gives `Gone`. Neither sets a cause; a session start that fails too is the start's failure as
     before (M2, M3).
     `restore_failed` is set only by a `bundle_invalid` answer or a daemon without the restore capability; the start
     then continues in a new area: no attempt is counted, the pod state is untouched (FR-024); the new area's first
     bundle replaces the unusable one, and only a later successful restore clears the cause (FR-023). The first start
     at creation has no backup, so it sends nothing and appends nothing.
   - *Daemon, restoring* (M5; `server.rs` arm, `state_area::Area::restore`): orchestrator-only like the other area
     messages; an existing area answers `restored: false` and is left as it is; else, under `SHAPING`, it writes the
     bytes to a temp file, `git bundle verify`, `git clone` it into the area's repository path, creates the local
     branches from the clone's refs, drops the `origin` remote, writes `.git/info/exclude` (`.claude/`), then the
     `state` worktree through `ensure`'s existing-branch path (M1, history kept; `SHAPING` is held once for the whole
     restore, not taken again for that step), registers the tagged project and
     starts the watcher. A failed verify or clone removes what it made and answers
     `OperationError {kind: Invalid, message: "bundle_invalid"}`.
   The volume: recovery already deletes the old instance with retention `delete`, so its claim goes with it; nothing
   in the template changes (FR-025).

**BUG-2829** (FR-008): `Bounds.keep_unlinked` is set under `provisioner.crd.onUnlinked: keep`: past `relink` the pod task asks
`Supervisor::target` and loses only an `Absent` or `Emptied` instance (`Emptied`: the listener's `IdentityMissing`, from the `identity` init
container), and a session answered `Started` while `unlinked_since` is set counts no attempt; the exit watch keeps the daemons with a running provisioned row; `ProvisionSupervisor::restore` makes a `Running` row's missing instance again under its id; the relist of placed
projects ignores state areas; the local stack keeps the claims in its data directory. Record and decisions D1 to D5:
[bugs/BUG-2829.md](bugs/BUG-2829.md). Tasks T049 to T057.

## Merge order after M12a (#2451)

- M12a is not merged (R1). The design PR of this feature carries only `specs/2460-coordinator-pods/` and may merge
  first. **No implementation milestone merges, or starts, before M12a's implementation PR is on origin/main**
  (spec, *Dependency on M12a*); each milestone unit checks it after `branch-start.sh` and returns `blocked` if not.
- From M12a this feature reads `CoordinatorStore::get` (id, name, projects), reuses its `Access::Write` user-only
  pattern and audit helper, and calls into its `TokenService::create_coordinator` at one point (after commit) through
  `CoordinatorHooks`. If M12a lands without such a point, M2 adds the one call itself (the minimal surface); if M12a
  lands with removal or start operations of its own, this feature's requests of the same name are dropped and the
  adapter calls into M12a's.
- Migration: `0019` if M12a takes `0018`; otherwise the next free number at implementation time.

## Milestones

Each is one PR (`Refs #2460`; M1 also `Refs #2453`) with a kind e2e step that would fail without it.

| milestone | FRs | e2e (quickstart) |
|---|---|---|
| **M1 State area** (Refs #2453): link messages + bump, `state_area.rs`, tagged project, coordinator role, migration 0019, `coordinator_runtime.rs`, `start_coordinator_session`, area part of `remove_coordinator`, `get_coordinator_runtime`, first briefing, ledger mirror, docs | FR-017 to FR-021, FR-011 (first start, no projects) | C1 to C3 in the `provisioner` shard (`scripts/e2e-kind-coordinator-area.sh`) |
| **M2 Dedicated pod start**: core rules, `coordinator_pods.rs` start path, hooks, template read, retention, attempts, `start_coordinator`, owner refusal, client state and cause, enrol knob, unit attribution, shard | FR-001 to FR-007 (not removal), FR-013 (start), FR-015, FR-016 (start parts) | C4 to C6 in the new `coordinator` shard (`scripts/e2e-kind-coordinator.sh`, CI row, `ci/coordinator.yaml`) |
| **M3 Loss, recovery and removal**: observations, retire, units stopped, recovery briefings, restart reconcile, relink knob, pod release, cancel in flight, races | FR-007 (removal), FR-008 to FR-014, US3, US4 | C7 to C9 |
| **M4 Area backup** (amendment 2026-12-19, D15; split D17): `CoordinatorAreaBundle` + `coordinator-area-backup/1` + one bump, `picture_bytes::option`, `bundle()`, dirty mark, debounce rule and sender, `Inbound::AreaBundle` and `area_backups.rs`, migration 0020, `CoordinatorRuntimeView.backup`, removal deletes the backup, docs (backup) | FR-019 (amended), FR-022, FR-023, US6.1, US6.3 (kept bytes, cause), US6.5, US6.6 | C4 waits until `get_coordinator_runtime.backup.head` is the area's `state` head |
| **M5 Area restore** (D15; split D17): `CoordinatorAreaRestore` + answer + `coordinator-area-restore/1` + one bump, `restore()`, the restore conversation, restore before the session start in `Ports::session`, briefing area sentence (`AreaFate`), `restore_failed`, docs (restore, volume) | FR-011 (area sentence), FR-016 (C7), FR-020, FR-024, FR-025, US6.2, US6.3 (restore of kept bytes), US6.4, SC-007 (second half), SC-008 | C7: the pod and its claim deleted, `notes/old.md` and its C4 commit in the new area, briefing says restored |

Recovery and removal share one milestone: they share the per-coordinator task and its `removing` precedence, and each
extra milestone costs a CI run (milestones.md rules 9 and 11). M4 and M5 were decided after
M1 to M3 merged (D15). Together they are far over the ~800 changed-line guide, so they split along US6's acceptance
scenarios (milestones.md rule 3): M4 the backup (US6.1, .3, .5, .6; C4), M5 the restore (US6.2, .4; C7). Each is
still about 1,000 changed lines with its tests; D17 records why neither splits further. Both belong to #2460.

## Test strategy

Red first for each row; layer named per requirement.

| requirement | layer and test |
|---|---|
| FR-017, FR-019, FR-020 (daemon side) | daemon integration `tests/state_area.rs`: real git in a temp data dir: layout, reuse on second start (`area_created: false`), one commit per settled change, ledger write committed, remove leaves no directory, area survives a daemon restart (re-open the data dir) |
| FR-018 | daemon integration: second session in the area refused (`Occupied`); resume and `/clear` keep the binding (the `one_session_per_worktree.rs`/`cleared_session_restart.rs` fixtures on an area); role `coordinator` depth 0 in `neighbourhood`; implicit refused (orchestrator test) |
| FR-021, FR-011 (first) | core unit `briefing.rs` (no projects sentence, never a daemon); orchestrator test: empty selection accepted, session not stopped by an emptied selection |
| link contract | core `tests/schema_hash.rs` (one bump), round-trip serde of the three messages; tagged project absent from identities (daemon test) |
| FR-001, FR-002, FR-004, FR-006 | orchestrator `tests/orchestrator/coordinator_pods.rs` with `FakeInstances` and a fake clock: one instance per create, `starting` then `running` only after link plus session, projects added by URL, record survives a store reopen |
| FR-003, FR-007 (keep) | orchestrator test with a fake template: `settings_for` resources on the row; `keep` → `failed`, no instance, no attempt |
| FR-005 | core unit `coordinator_pod.rs`: 3 failed attempts → failed; listener-not-running uncounted; an interrupted start taken over uncounted; loss within 600 s counts; after 600 s a new series; `start_coordinator` resets |
| FR-008, FR-009, FR-012 | core unit (relink at 179 s keeps, 181 s loses; session listed: no start sent; session missing: one start with `require_existing_area`, then `area_missing` → one loss, `Started` → one session end, `Occupied` → kept, session recorded, nothing counted; a fresh volume counts once, as a loss) and orchestrator test (old row removed, old id revoked, units `stopped` with daemon kept, new row) |
| FR-010, FR-011 (recovery) | orchestrator test: the briefing is built from store reads only (the fake old daemon is unreachable); it names projects and the interrupted unit, no daemon id (SC-006 grep over answers and briefing) |
| FR-013, FR-014 | orchestrator test: restart the in-process orchestrator mid-start, mid-recovery and mid-removal on the same store: never two instances in `FakeInstances`, the interrupted start's instance taken over (same row and instance, the coordinator series count unchanged) |
| FR-020 (orchestrator side) | orchestrator test: `remove_coordinator` with the area's daemon offline marks `remove_pending`; on that daemon's next link `CoordinatorAreaRemove` is sent and the row deleted on the answer; online daemons get it at once |
| US4 races | orchestrator test with `FakeInstances`: removal during a start in flight (`Supervisor::cancel`, no instance left, never `running`) and during a recovery (no new instance after `removing`); two removals: one effect |
| FR-015 | orchestrator test (provisioning service refusals) + client test `provisionedDaemons.test.tsx` (state, cause, refusal text through i18n) |
| FR-016, SC-001 to SC-005, SC-007 | kind e2e C1 to C9 (quickstart), run by the `run-e2e` label; SC-007's first half in C2; its second half (fresh layout after a loss with no backup) in C7 until M5, then in the orchestrator test of FR-024 below (C7 then has a backup) |
| link contract (M4) | core round-trip serde of `CoordinatorAreaBundle` (bytes form, and the over-cap form with `bundle` absent from the JSON) through `picture_bytes::option`; `schema_hash.rs` one bump; `coordinator-area-backup/1` in `ORCHESTRATOR_CAPABILITIES` and the daemon's announced list |
| link contract (M5) | core round-trip serde of `CoordinatorAreaRestore` + `CoordinatorAreaRestored`; `schema_hash.rs` a second bump; `coordinator-area-restore/1` in the daemon's announced list only |
| FR-022 (daemon, M4) | unit tests in `orchestrator_link/area_backup.rs` with a manual clock: due 5 s after the last mark, never later than 30 s after the first unsent, all due after a confirm, nothing sent without the capability, an over-cap area sends the notice (`bundle: None`, head, size); daemon integration `tests/state_area.rs`: `bundle()` of a real area holds both branches and the `state` head; over 4 MiB (a test-only cap) gives the size and no bytes; a watcher commit marks the area dirty |
| FR-024 (daemon, M5) | `tests/state_area.rs`: `restore()` into an empty data dir gives the same `state` head, files and `git log`, the worktree at `.claude/worktrees/state`, and the area's next session bound to it; `.claude/` excluded (no untracked entry in `git status` of `main`); a truncated bundle answers `bundle_invalid` and leaves no directory; an existing area is left untouched (`restored: false` with its head) |
| FR-023 (M4) | store test (SQLite and PostgreSQL, `coordinator_runtime_store.rs`): upsert, over-cap cause kept with the old bytes, delete, survives a reopen; orchestrator test `tests/orchestrator/coordinator_area_backup.rs`: a bundle from the current instance's daemon is stored, one from any other daemon (old, hand-started) is not; two frames of one coordinator arriving while the writer is held (a store that blocks until released) leave the second one stored, never the first; an over-cap notice keeps the bytes and sets `over_cap`, a later bundle clears it; a backup survives an orchestrator restart; `get_coordinator_runtime` shows head, size, time and cause and never bytes; `remove_coordinator` deletes the row |
| FR-024 (orchestrator, M5), FR-011 (area sentence), US6.3, US6.4 | orchestrator test with `FakeInstances`: after a loss with a stored backup the new daemon gets `CoordinatorAreaRestore` with those bytes before `CoordinatorSessionStart`, and the briefing says restored with the head; a user start of a `failed` coordinator with a backup restores too and its first briefing carries the area sentence; no backup: no restore sent, briefing says gone (SC-007 second half: the daemon then makes a new area through M1's `ensure`, whose initial layout `tests/state_area.rs` already checks); `bundle_invalid` or a daemon without the capability: session started in a new area, backup cause `restore_failed`, attempts unchanged, the new area's next bundle replaces the stored one and the cause stays; an over-cap notice (`bundle: None`) keeps the bytes and sets `over_cap`, and a later loss restores those kept bytes; `restored: false` with the backup's head says restored, with another head says nothing; a restore left unanswered past its deadline (a fake directory that never answers) followed by a session start answered `area_created: false` says restored with the backup's head and sets no cause, and one answered `area_created: true` says gone and sets no cause; a backup stored before an orchestrator restart is restored after it; core unit `briefing.rs` for both area sentences on an after-loss and a first briefing, no daemon id |
| FR-025, SC-008 | kind e2e C4 (M4) + C7 (M5) (quickstart): C4 waits until `get_coordinator_runtime.backup.head` equals the area's `state` head (within 30 s of the commit); C7 deletes pod and claim, then finds `notes/old.md` and its commit in the new instance's area (`git log` there shows the commit from C4), and the briefing says restored |

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| II: after a pod loss the coordinator session is not restored; a new session starts, briefed from orchestrator state (from M5 in a state area restored from the orchestrator's backup, D15) | jaro, 2026-12-18 (D1, D4): orchestrator state must never be lost, daemon state may be; recovery must not read the old daemon or its volume. The M4 backup is orchestrator state, received while the old daemon was alive | Restoring from the old volume (keep retention, #2309) contradicts the decision and leaves claims behind on every removal and recovery (FR-007) |
| III: the coordinator session runs in a runtime-managed worktree of a repository that is no project | The coordinator belongs to no project (D6, D7, D8); the amendment to III is the one `specs/2286-coordinator/plan.md` names for M2 and M14 | Running it in a project root or a project worktree ties a multi-project coordinator to one project and lets it share that project's checkout |
