# Implementation Plan: Hide Daemons from Settings and Forget Stale Ones

**Branch**: `claude/project-thread-srqe3q` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3074-hide-daemons/spec.md`

## Summary

One new loop in the orchestrator, *upkeep*, looks at the daemons every 5 seconds. It makes and starts the user's
daemon when none exists, tries a failed start again, and forgets a daemon that nobody saw for 30 days. What it
decides is a pure step in `micold-core`; the loop only observes and carries out, through the existing `Supervisor`
and the existing `forget_daemon`. A start that it makes never deletes the volume of a daemon that enrolled. A daemon
that ran is left to Kubernetes and the listener, which already keep it running.

The web client loses the Daemons section and everything only it used, and gets one shared message for "no
daemon is online": waited for, start failed, or none connected.

The snapshot's `ProvisionedSummary` gets one optional field, `lost`. No client API request, daemon protocol or database
schema changes.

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

**Storage**: the orchestrator's database (PostgreSQL or SQLite), the existing tables. The backoff is in memory.

**Testing**: `cargo test` (core step, stores, both backends over their fakes, orchestrator over real sockets),
Jest, Playwright (Chromium, Firefox, WebKit), the kind suite for what only a cluster shows.

**Target Platform**: Linux pods; the three browser engines.

**Project Type**: web service + web client.

**Performance Goals**: a look costs one read of `provisioned_daemons`, one of `enrolled_daemons` and the
registry in memory; a cluster read only for a user's daemon that is recorded running or failed and is not linked; the
coordinators' table only when a listed daemon is stale. SC-001 to SC-004 hold with a 5 s look.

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
  reads the generated types.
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
memory is when it started and, per daemon, the running backoff. Effects: `Make`, `Start { id }`, `Forget { id }`. The
rules (which daemon counts as existing, up, lost, which of several is tried, the pauses) are the tables in
data-model.md. `fleet::backoff::Backoff` gets a constructor with its first delay and its cap (15 s, 15 min), instead of
a second backoff.

Covers FR-007 to FR-010, FR-012, FR-016 to FR-019 (the decision part of each).

### 2. Upkeep: the loop (`crates/micold-orchestrator/src/fleet/upkeep.rs`, new)

Spawned in `platform/runtime.rs::serve_all` beside `migrate_linked`, for every orchestrator that serves the
client API. Each look: read, `step`, carry out one effect after the other.

- **Reads**: the registry (`Shared::registry().list()`; a record with the capability `edge-mcp` is an edge, not
  a daemon, and is left out), the rows, `EnrollmentService::enrolled` for `revoked_at`, `Supervisor::target` for a user's
  daemon recorded running or failed and not linked (`Emptied`: it is lost), and, when a record is stale,
  `coordinator_runtime.live()` for the daemons of coordinators that exist and of their workers (FR-019). If that read
  fails, nothing is forgotten in that look.
- **Lost** (FR-015): `step` also answers which user's daemons are lost, and the loop gives their ids to
  `ProvisioningService::set_lost` before it carries out an effect; `rows()` marks those rows `lost`, and a change wakes the
  feed (`changed`). So the client leaves a revoked or emptied daemon out by the same rule by which another one is made.
- **Make** (FR-007, FR-011): inserts a row made for `MadeFor::Owner`, `created_by` = `orchestrator`, named
  `daemon-<4 hex of its id>` (another id when the name is taken), and starts it in the same look with
  `start_by_itself`, not after the first minute, so it is never left `stopped` for a later look, where the client would
  say that none is connected (FR-015). A restart between the insert and the start leaves it `stopped` with `attempt` 0,
  which rule 2 starts. Its settings come from the install: `ProvisioningService` gets
  `set_user_daemon(KindSettings)` from `build_provisioning`. Without that call the automatic part is off, which
  is how the existing tests with a fake cluster stay as they are.
- **Start** (FR-012): `Supervisor::start_by_itself` (section 3). A row that the orchestrator made gets the install's
  settings first (`SqlProvisionedStore::set_settings`), so a corrected image or storage class reaches the next try on
  the pod backend; `crd` ignores a row's settings.
- **Forget** (FR-016, FR-020 to FR-022): `InProcess::forget_daemon`, unchanged, and one `info` line with id,
  name and last-seen time. The row in `provisioned_daemons` and the certificate are not touched, so the daemon
  links again and is listed by `Registry::confirm` as today (FR-021), also after its certificate expired:
  `runtime.rs::returning` lets a daemon back whose row is asked to run.
- **Audit** (FR-014): actor `orchestrator` (people have user ids), the existing actions `provision.add` and
  `provision.start`, detail `by itself: <why>`, not repeated for the same daemon and cause.

### 3. A start the orchestrator makes by itself (`fleet/provisioning/`)

`Supervisor::start` keeps its meaning for people, coordinators and workers. `start_by_itself(id)` runs the same
start with `StartRun.by_itself = true`. Differences:

- **The backends undo nothing** (FR-027). `crd.rs` neither deletes nor suspends the instance, at the timeout and on
  cancel; the `Supervisor` skips the rollback. After a failed or cancelled start it writes the row, revokes the
  unused token and then asks the new `EnrollmentMinter::enrolled(id)` (one that cannot tell answers yes), in that order
  (research R3):
  - not enrolled: `Provisioner::remove`, so a volume made with a wrong storage class does not outlive the class
    (story 1, scenario 4); not when the listener is not running, which resumes the instance;
  - enrolled and cancelled by a person: `Provisioner::stop`, which keeps the volume;
  - enrolled and failed: nothing. The daemon may still link, and the next try takes the instance over.
- **A link before the start counts** (`LinkOutcomeSink`): the early link is not forgotten when the last start failed, as
  for `interrupted` today. So a daemon that links between the look and the start ends that start as `running`.
- **A link while the failed start is closed counts**: its `linked` finds the slot held and gives up, but the sink keeps it as an
  early link. So after such a start has failed and given its slot back, the `Supervisor` takes an early link of the daemon
  (new `LinkOutcomeSink::take_early`) and, when there is one, calls `linked` itself. A link after that finds the slot free.
- **It waits longer for a slow daemon**: 15 minutes while the instance's status names no reason; a named reason ends
  it after the existing bound and is the recorded cause, with the listener's message (research R8).
- **The last failure stays on the row while the next try runs**, so the client keeps showing the cause (FR-015), and
  `desired` stays `running` after a failure. A start by a person clears the failure, as today.

For both kinds of start:

- **A person's stop is told from a failure** (FR-009): a stop that fails records the cause `stop_failed`, and a start that
  fails after it was cancelled records `cancelled`. Rule 2 starts neither.

- **A daemon that links is running** (FR-013): `Supervisor::linked` moves a user's row from `failed` to `running`
  (`desired` too), not only from `version_mismatch`; not when the cause is `cancelled`. Rows of coordinators and workers
  keep their own handling. This is what brings a daemon back whose image the listener rolled out after a refused
  version.
- **A lost volume is not written over** (research R7): when a failed start of a user's daemon finds the row `failed` with
  `volume_replaced`, which the listener's endpoint wrote meanwhile, it leaves that record. The other rows keep today's
  handling.
- **A pod left by a start that a restart cut off** (`pod.rs`, story 1, scenario 9): `create` replaces this daemon's own pod
  on a name clash, as it does for its Secrets, instead of failing with `NameClash` for ever.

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
- **Added**: `src/features/fleet/noDaemon.ts` (`useNoDaemon(): null | { state: "waiting" } | { state:
  "failed"; cause: string } | { state: "none" }`) and `NoDaemonNotice.tsx`. The data is there: the snapshot's
  `provisioned` rows with no `role`, their `failure` and `lost`, which every role gets, and `list_provisioners`, asked
  once while no daemon is online. The mapping is in [contracts/ui.md](contracts/ui.md).
- **Shown** wherever the client has no online daemon to work with: above the desk (`Desk.tsx`, the landing
  page), the Overview, `AddProjectDialog`, `NewSessionDialog`, Settings > Integrations. The sidebar shows the state's
  title above its tree as plain text, the New session button's disabled reason and the Alt+N toast show it too, so
  the error banner (`role=alert`) is on the page once and `AppBanner` needs no new prop.
  `NewSessionDialog` with an online daemon and no project says that a project is needed.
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

- M1: `provisioned-daemons.md` (a daemon is made by itself; tries, and how to end them; a stopped one stays stopped; how to have none; what a
  removal does; Replace, and stop and start of one whose pod is gone, on the pod backend), `enrolling-daemons.md` (30 days; a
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
| FR-009 | 1, 3 | core step table: stopped, cancelled, stop failed, added and not started; no second one is made; `provisioning_supervisor.rs`: the causes of a failed stop and of a cancel that comes as the start fails |
| FR-011 | 2 | orchestrator test: name and settings of the row made, and of a later try |
| FR-012 | 1, 3 | core step: pauses, reset, the first minute; `provisioning_pod.rs`: a pod left behind; `crd_provisioner.rs`: slow, and a named reason |
| FR-013 | 3 | `provisioning_supervisor.rs`: refused, rolled out, linked in the pause, just before the next try and while the failed start is closed; `cancelled` stays |
| FR-014 | 2 | orchestrator test over `MemoryAuditStore`: one entry per cause |
| FR-015 | 2, 3, 5 | `provisioning_supervisor.rs`: failure kept in a retry; orchestrator test: a revoked and an emptied daemon are `lost` in the snapshot; Jest table of `useNoDaemon`; Playwright |
| FR-016 to FR-018, FR-022 | 1, 2, 4 | core step with a test clock; registry test of `seen`; orchestrator with `TestClock` |
| FR-019 | 1, 2 | core step; orchestrator test: a coordinator's daemon, then without the coordinator |
| FR-020, FR-021 | 2 | orchestrator test: forgotten, certificate expired, started, listed with its projects |
| FR-023, FR-024 | 6 | `rg` of the section's name in `docs/` and `deploy/` is empty; docs build; `check-user-guide-updated.sh` |
| FR-025 | below | `user_daemon_e2e.rs`; Playwright `settings.spec.ts` |
| FR-027 | 3 | `crd_provisioner.rs`, `provisioning_pod.rs`, `provisioning_supervisor.rs`: enrolled or not, times failed, cancelled, cut off; the volume lost in a start, `volumesPersist` on and off |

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
└── backoff.rs  registry.rs        # first delay and cap; `seen`
crates/micold-core/src/platform/client_api/messages.rs   # `lost` (M1); schema and types in packages/protocol
crates/micold-orchestrator/
├── src/fleet/upkeep.rs            # new: the loop
├── src/fleet/link.rs
├── src/fleet/provisioning/{supervisor,crd,pod,link_outcome,service,audit,mod}.rs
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
