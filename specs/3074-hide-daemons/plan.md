# Implementation Plan: Hide Daemons from Settings and Forget Stale Ones

**Branch**: `claude/project-thread-srqe3q` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3074-hide-daemons/spec.md`

## Summary

One new loop in the orchestrator, *upkeep*, looks at the daemons every 5 seconds and does by itself what
people did in Settings > Daemons: it makes and starts the user's daemon, tries a failed start again, rebuilds a
daemon of an unsupported version, and forgets a daemon that nobody saw for 30 days. What it decides is a pure
step in `micold-core`; the loop only observes and carries out, through the existing `Supervisor` and the
existing `forget_daemon`. A start that it makes never deletes the volume of a daemon that enrolled.

The web client loses the Daemons section and everything only it used, and gets one shared message for "no
daemon is online": being prepared, start failed, or none connected.

No client API request, wire type or daemon protocol changes. One column is added to the database.

Two milestones, two pull requests:

| | What | Ships |
|---|---|---|
| **M1** | Upkeep in the orchestrator, volumes kept, forgetting, its end-to-end test, its documentation | first |
| **M2** | The client without the section, the message, the rest of the documentation | after M1: without it a fresh install is unusable |

## Technical Context

**Language/Version**: Rust (toolchain of `rust-toolchain.toml`); TypeScript (React Native + Expo).

**Primary Dependencies**: existing only. `micold-core` (`fleet::registry`, `fleet::backoff`,
`fleet::provisioning`), `micold-orchestrator` (`fleet::provisioning`, `fleet::provisioned_store`,
`fleet::directory`, `platform::runtime`, `platform::config`), `@micold/protocol`, the client's `src/ui` kit.

**Storage**: the orchestrator's database (PostgreSQL or SQLite): migration `0042_user_daemon.sql` in both
dialects adds one column to `provisioned_daemons`. The backoff is in memory.

**Testing**: `cargo test` (core step, stores, both backends over their fakes, orchestrator over real sockets),
Jest, Playwright (Chromium, Firefox, WebKit), the kind suite for what only a cluster shows.

**Target Platform**: Linux pods; the three browser engines.

**Project Type**: web service + web client.

**Performance Goals**: a look costs one read of `provisioned_daemons`, one of `enrolled_daemons` and the
registry in memory; a cluster read only for a daemon recorded running and away for 5 minutes; the coordinators'
and units' tables only when a listed daemon is stale. SC-001 to SC-004 hold with a 5 s look.

**Constraints**: a store or cluster that does not answer makes the loop do nothing in that look, never forget,
make or start on a guess.

**Scale/Scope**: tens of daemons; one loop per orchestrator. One orchestrator runs on a database at a time
(`platform/state_lock.rs`), so one loop decides.

## Constitution Check

*GATE: passed before Phase 0; checked again after Phase 1.*

- [x] **I. Test-First**: every part below names the test that fails first. FR-025's first test runs a real
  orchestrator with a real daemon over real sockets; Playwright covers the client.
- [x] **II. Multi-Session Support**: no session state is added. Forgetting refuses a linked daemon in the
  registry's own lock (`Registry::forget`), so no session ends by it; FR-027 keeps sessions' conversations.
- [x] **III. Worktree Integration**: not touched.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: daemons are pods made by the two existing backends; state is
  in the orchestrator's database and the daemons' volumes. Nothing leaves the cluster.
- [x] **V. TypeScript + React Native Client, Rust Core**: the decision is Rust in `micold-core`; the client
  reads generated types it already has.
- [x] **VI. Linux Daemons, Web Client Reach**: no browser-specific code; Playwright runs on the three engines.
- [x] **VII. Documentation First-Class**: each milestone changes the user guide in its own pull request.
- [x] **VIII. Reusable UI Component Foundation**: the message is built from `EmptyState` and `AppBanner`; no
  new kit primitive.

IX (layout): both new Rust files are in the domain `fleet`; work that runs over time is a step function in
`micold-core` (rule 3); `platform` only spawns the loop from `runtime.rs` (rule 4); no new trait (rule 5).

No violation, so no Complexity Tracking.

## Design

Decisions and what was rejected are in [research.md](research.md); fields, states and the rules of the step in
[data-model.md](data-model.md); what clients and operators see in [contracts/](contracts/).

### 1. Upkeep: the step (`crates/micold-core/src/fleet/upkeep.rs`, new)

`Upkeep::step(&mut self, seen: &Seen) -> Vec<Effect>`: observation in, effects out, no clock and no I/O. Its
memory is when it started and, per daemon, the running backoff. Effects: `Make`, `Start { id }`,
`Restart { id, why }`, `Forget { id }`. The rules (which daemon counts as existing, online, held, barred, which
of several is tried, the pauses) are the tables in data-model.md. `fleet::backoff::Backoff` gets a constructor
with its first delay and its cap, instead of a second backoff (15 s, doubled to 15 min).

Covers FR-007 to FR-010, FR-012, FR-013, FR-016 to FR-019 (the decision part of each).

### 2. Upkeep: the loop (`crates/micold-orchestrator/src/fleet/upkeep.rs`, new)

Spawned in `platform/runtime.rs::serve_all` beside `migrate_linked`, for every orchestrator that serves the
client API. Each look: read, `step`, carry out one effect after the other.

- **Reads**: the registry (`Shared::registry().list()`; a record with the capability `edge-mcp` is an edge, not
  a daemon, and is left out), the rows with their `held_until`, `EnrollmentService` for revoked and enrolled,
  `Supervisor::target` for a user's daemon recorded running but away for 5 minutes (`Emptied` bars it, `Absent`
  means its pod is gone), and, when a record is stale, the daemons in use (below).
- **Make** (FR-007, FR-011): inserts a row made for `MadeFor::Owner`, `created_by` = `orchestrator`, named
  `daemon-<4 hex of its id>` and starts it. Its settings come from the install: `ProvisioningService` gets
  `set_user_daemon(KindSettings)` from `build_provisioning`. Without that call the automatic part is off, which
  is how the existing tests with a fake cluster stay as they are.
- **Start / Restart** (FR-009, FR-012, FR-013): `Supervisor::start_by_itself` (section 3). `Restart` first
  turns a row recorded `running` or `version_mismatch` into `failed` with the cause `version_mismatch` or
  `away`, so a restart of the orchestrator in between leaves a failed start, which is tried again.
- **Forget** (FR-016, FR-020 to FR-022): `InProcess::forget_daemon`, unchanged, and one `info` line with id,
  name and last-seen time. The row in `provisioned_daemons` and the certificate are not touched, so the daemon
  links again and is listed by `Registry::confirm` as today (FR-021), also after its certificate expired:
  `runtime.rs::returning` lets a daemon back whose row is asked to run, which a start sets.
- **Audit** (FR-014): actor `orchestrator` (people have user ids), the existing actions `provision.add`,
  `provision.start`, `provision.replace`, detail `by itself: <why>`. A failed try writes one entry with its cause
  when the cause is not the one last written for that daemon.

**Daemons in use** (FR-019): a new query in `coordination` (`daemons_in_use`): the `instance` of every
coordinator in `coordinator_runtime.live()`, the daemons in `coordinator_areas` of those coordinators, the
daemon of every `running` unit (parked ones too), and the daemon of every row made for a worker whose
coordinator is live. If it fails, nothing is forgotten in that look.

### 3. A start the orchestrator makes by itself (`fleet/provisioning/`)

`Supervisor::start` keeps its meaning for people, coordinators and workers. `start_by_itself(id)` runs the same
start with `StartRun.by_itself = true`. Differences:

- **The volume stays** (FR-027). `EnrollmentMinter` gets `enrolled(id)`; one that cannot tell answers yes. At the
  end of a failed or cancelled start by itself the unused token is revoked first, then `enrolled` is asked, so
  no daemon can enroll between the question and the deletion. If it enrolled: `crd.rs` suspends the instance
  instead of deleting it (as it does for an expired certificate, #3064), at the timeout and on cancel, and the
  `Supervisor` leaves the volume out of the rollback for the pod backend. If it did not enroll, everything goes
  as today, so a volume made with a wrong storage class does not outlive the class (story 1, scenario 4).
- **The last failure stays on the row while the next try runs**, so the client keeps showing the cause
  (FR-015). A start by a person clears it, as today.
- **The image** (FR-013, pod backend): a row the orchestrator made takes the install's image at each such start;
  one that a person added takes it only after a version mismatch. An edit by a person sets `created_by` to that
  person. The `crd` backend ignores the row's settings: the listener rolls the template's image out by itself.

Fixes both kinds of start need for a retry to work:

- `crd.rs`: an instance with the reason `IdentityMissing` ends the start of a user's daemon at once with the new
  cause `identity_missing`, instead of waiting for the timeout; one that waits for a place or a node until the
  timeout fails with the existing cause `NoRoom` instead of `LinkTimeout`, so the recorded cause is the real one.
- `pod.rs`: an enrolled daemon whose volume does not exist fails with `identity_missing` before anything is
  created, as does one whose `identity` init container fails; a pod of the same daemon left by a start that a
  restart cut off is deleted and made again instead of failing with `NameClash` for ever (story 1, scenario 9).

**A person's stop holds for an hour** (FR-009): `ProvisioningService` writes `held_until = now + 3600` with an
add, an edit and a confirmed stop (before it cancels a start under way), and 0 with a person's start. A stop is
refused today for a `failed` daemon; now that one is tried again by itself, a person must be able to end that
(FR-012, FR-013), so the state table (`fleet/provisioning/state.rs`) allows `failed` to `stopping`.

### 4. Seen (`fleet/registry.rs`, `fleet/link.rs`, `platform/runtime.rs`)

- A dial refused for its version sets the record's last-seen time in the same registry lock as the refusal
  (`Registry::seen`), at both places in `link.rs` that refuse for the version. A dial with a certificate that is
  invalid, expired or revoked is refused before that and is not seen.
- With that, a record without a last-seen time can only come from before the upgrade. `serve_all` gives such a
  record the time of this start before `Registry::restore` and saves it, which is FR-017's rule with no column.

### 5. The client (`apps/client`)

- **Removed**: `"daemons"` from `SETTINGS_SECTIONS` and `TITLES` in `SettingsPage.tsx`; `sectionOf` already
  answers `account` for a name it does not know, which is FR-003. With it go `DaemonConnections`,
  `ProvisionedDaemons`, `AddDaemonDialog`, `StepProgress`, `StartupScript`, `StartupScriptForm`,
  `DaemonsSettings` and the `daemons` switches of `DaemonSettingsSection.tsx`, `EnrollmentTokens`, `CopyField`,
  `ClaudeStateLine`, `PromptTemplateField`, `EnvIncludeSettings`, `DaemonEnvAllowlist`, their tests and the i18n
  keys only they used. A file goes only when `git grep` shows no other user. `Integrations`, `Tokens`
  (`InterruptedTasks` too), `MemoryBanner` and `NoticeBanner` stay. The `refusal.*` texts stay: they map
  answers of the API.
- **Added**: `src/features/fleet/noDaemon.ts` (`useNoDaemon(): null | { state: "preparing" } | { state:
  "failed"; cause: string } | { state: "none" }`) and `NoDaemonNotice.tsx`. The data is there: the snapshot's
  `provisioned` rows with no `role` and their `failure`, which every role gets, and `list_provisioners`, asked
  once while no daemon is online. The mapping is in [contracts/ui.md](contracts/ui.md).
- **Shown** wherever the client has no online daemon to work with: above the desk (`Desk.tsx`, the landing
  page), the Overview, above the sidebar's tree (also when offline daemons are listed), `AddProjectDialog`,
  `NewSessionDialog`, Settings > Integrations. The New session button's disabled reason and the Alt+N toast show
  the state's short title. `NewSessionDialog` with an online daemon and no project says that a project is needed.
- `en.json` and `pl.json` lose `settings.daemons.*`, `provisioned.*`, `settings.enroll.*`, `settings.startup.*` and
  the "Start one" texts as far as nothing uses them; `tests/i18n/catalog.test.ts` gets a check that no text names
  the section or tells a user to start or add a daemon (FR-006).

**UI rules** (`docs/development/ui-design-rules.md`): `#empty-loading-and-error-states` R-STATE-1, R-STATE-2,
R-STATE-3; `#banners` R-BANNER-1; `#dialogs` R-DIALOG-1; `#cards` R-CARD-1; `#principles` R-PRIN-3;
`#spacing-scale` R-SPACE-1, R-SPACE-2; `#type-scale-and-roles` R-TYPE-1, R-TYPE-2, R-TYPE-4; `#colour-roles`
R-COLOR-2, R-COLOR-4; `#iconography` R-ICON-1, R-ICON-2; `#motion` R-MOTION-3; `#light-and-dark` R-THEME-1;
`#guards-ci` (prune the lint suppressions). Mockups: `layout-1.html#empty-light` / `#empty-dark` for "none",
`#error-light` / `#error-dark` for "failed". One deviation: `#settings-light` and `#settings-dark` show a
Daemons card; the user asked for its removal (D13).

### 6. Documentation

- M1: `provisioned-daemons.md` (a daemon is made by itself, tries, the hour, provisioning off is the way to have
  none, what a removal does), `daemon-templates.md` (`IdentityMissing`), `enrolling-daemons.md` (30 days; a
  self-run daemon away longer than its certificate lasts is enrolled again and is a new daemon),
  `kubernetes-install.md` and the chart's README (one place taken by the user's daemon, the pod backend's image).
- M2: every page that names the section: `web-client.md`, `provisioned-daemons.md`, `enrolling-daemons.md`,
  `kubernetes-daemons.md`, `kubernetes-install.md`, `daemon-configuration.md`, `orchestrator-mode.md`,
  `docs/daemon.md`, and `deploy/examples/daemon-statefulset.yaml`. FR-024's table (action, client API request,
  example for `create_enrollment_token`) goes into `enrolling-daemons.md`; [contracts/client-api.md](contracts/client-api.md)
  is its source.

### 7. Chart

`templates/deployment.yaml` sets `MICOLD_PROVISION_POD_IMAGE` (new in `platform/config.rs`, beside the existing
file key `pod_image`) to the image the default `DaemonTemplate` gets, for the pod backend only. Without an image
that backend's start fails with a cause that names the setting.

## Requirements to parts and tests

| Requirement | Part | First failing test |
|---|---|---|
| FR-001, FR-003 | 5 | Jest `SettingsPage.test.tsx`; Playwright `settings.spec.ts` (old address, three engines) |
| FR-002, FR-026 | 5 | Jest: no control of the list for owner, operator, viewer; `claudeState` transcript test stays |
| FR-004 | 5 | existing `settings*.spec.ts`, `daemonSettingsProvider.test.tsx` stay green |
| FR-005 | none changes | existing `provisioning_client_api.rs`, `micold-e2e/tests/provisioning_api.rs` stay green |
| FR-006 | 5 | Jest `catalog.test.ts`, both languages |
| FR-007, FR-008, FR-010 | 1, 2 | core step table; orchestrator test: a restart in creation gives one row |
| FR-009 | 1, 2, 3 | core step table; store test of `held_until`; service test: stop (also of a failed one), edit, start |
| FR-011 | 2 | orchestrator test: name and settings of the row made |
| FR-012 | 1, 3 | core step: pauses, reset, after a restart; `provisioning_pod.rs`: a pod left behind |
| FR-013 | 1, 2, 3 | core step; orchestrator with a daemon of an older version; `provisioning_pod.rs`: the image |
| FR-014 | 2 | orchestrator test over `MemoryAuditStore`: one entry per cause |
| FR-015 | 3, 5 | `provisioning_supervisor.rs`: failure kept in a retry; Jest table of `useNoDaemon`; Playwright |
| FR-016 to FR-018, FR-022 | 1, 2, 4 | core step with a test clock; registry test of `seen`; orchestrator with `TestClock` |
| FR-019 | 2 | store test of `daemons_in_use`; core step |
| FR-020, FR-021 | 2 | orchestrator test: forgotten, certificate expired, started, listed with its projects |
| FR-023, FR-024 | 6 | `rg` of the section's name in `docs/` and `deploy/` is empty; docs build; `check-user-guide-updated.sh` |
| FR-025 | below | `user_daemon_e2e.rs`; Playwright `settings.spec.ts` |
| FR-027 | 3 | `crd_provisioner.rs` and `provisioning_pod.rs`: enrolled or not, times failed, cancelled, cut off |

**End to end** (M1): `crates/micold-orchestrator/tests/orchestrator/user_daemon_e2e.rs`, on the rig of
`worker_tuning_e2e.rs`: a real orchestrator with empty storage, and an instance API that runs a real daemon for
each instance. It links, a project is added, a session starts, and no daemon request was sent. A second case
loses the first start after the enrollment (story 1, scenario 15). In the cluster, `e2e-kind-local.sh` part a
uses the daemon that was made instead of adding one.

**Visual pass** (M2): quickstart §B, with screenshots of the three states, wide and at 390 px, light and dark.

**Suites that count daemons**: with provisioning on, one more daemon now appears. The kind suites that count
daemons or places switch the automatic daemon off with `MICOLD_E2E_NO_USER_DAEMON`, read only by an
`auth-test-control` build, as `MICOLD_E2E_SHARED_COORDINATORS` is; it is no setting of a release.

## Project Structure

### Documentation (this feature)

```text
specs/3074-hide-daemons/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md   # what operators use, audit entries, causes
├── contracts/ui.md           # the message: states, texts, places
└── tasks.md                  # by the tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/fleet/
├── upkeep.rs                      # new: the step
├── backoff.rs  registry.rs        # first delay and cap; `seen`
└── provisioning/{failure,state}.rs  # cause IdentityMissing; failed to stopping
crates/micold-orchestrator/
├── migrations/{sqlite,postgres}/0042_user_daemon.sql   # new
├── src/fleet/upkeep.rs            # new: the loop
├── src/fleet/link.rs  provisioned_store.rs
├── src/fleet/provisioning/{supervisor,crd,pod,link_outcome,service,audit,mod}.rs
├── src/coordination/              # daemons_in_use
├── src/platform/{runtime,config}.rs
└── tests/                         # as named in the table
apps/client/
├── src/features/fleet/{noDaemon.ts,NoDaemonNotice.tsx}  # new; the section's files go
├── src/features/platform/{settings,shell,sidebar,overview}/  src/features/coordination/desk/
├── src/features/{workspaces,sessions,access}/  src/i18n/{en,pl}.json
└── e2e/  tests/
deploy/helm/micold/templates/deployment.yaml   deploy/examples/daemon-statefulset.yaml   scripts/e2e/
docs/user-guide/   docs/daemon.md
```

**Structure Decision**: the existing workspace; two new Rust files and two new client files, all in the domain
`fleet`.
