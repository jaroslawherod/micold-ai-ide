# Tasks: The orchestrator enrolls the daemons it manages

**Input**: `specs/1731-orchestrator-enrolls-daemons/` (spec.md, plan.md, research.md, data-model.md, contracts/client-api.md, quickstart.md)

**Tests**: mandatory (Constitution I). Every implementation task has its failing test task before it.

**Documentation**: each story's user-guide task sits in the milestone that ships its behaviour (Constitution VII).

**Platform**: Linux daemons and orchestrator; web client on Chromium, Firefox, Safari (VI).

## Format: `[ID] [P?] [Story] Description`

`[P]` = different files, no dependency on an unfinished task.

## Phase 1: Setup and spikes (fail-early on the plan's one risky dependency)

- [ ] T001 [US2] Licence and vendoring check of the new Linux-only `landlock` crate (licence text, `cargo tree`, no vendored copy needed, absent from the Windows build); record the result in `specs/1731-orchestrator-enrolls-daemons/research.md` R3, then add it under `[target.'cfg(target_os = "linux")'.dependencies]` in `crates/micold-daemon/Cargo.toml`. A refused licence is an escalation, not a workaround.
- [ ] T002 [US2] Red probe first: `crates/micold-daemon/tests/sandbox_real_identity_hidden.rs` (existing `sandbox_real_*` feature, wired in `every_test_file_is_wired.rs`): in a container with the pod's dropped capabilities and RuntimeDefault seccomp, a child restricted to deny the identity directory cannot read a marker file there while the parent can.
- [ ] T003 [US2] Minimal `restrict_identity_dir(path)` in `crates/micold-daemon/src/identity_guard.rs` (Landlock ABI v1, read/write deny of one tree, `cfg(target_os = "linux")`), making T002 green. Record the spike outcome in research.md R3. **Fallback if the probe cannot pass** (Landlock blocked by seccomp or kernel): record the manifest change (identity held by a separate container) in plan.md Complexity Tracking with its Principle I/II impact and escalate; M3 is not built until decided. No container runtime: say so, leave the result to CI's sandbox job, and the first M3 task re-checks it.

## Phase 2: Foundational

- [ ] T004 Tests first for the store: migration upgrade fixtures and the one-pending-per-id index under concurrency in `crates/micold-daemon/tests/orchestrator/store_suite.rs`; bound-token lookup, revoke-previous-and-create in one transaction, `refused_reason` write, concurrent creates leave one live token (`crates/micold-daemon/tests/orchestrator_store_enroll.rs`).
- [ ] T005 [P] Migrations `crates/micold-daemon/migrations/sqlite/0013_enrollment_refused.sql` and `crates/micold-daemon/migrations/postgres/0013_enrollment_refused.sql`: nullable `refused_reason`, partial unique index on pending `bound_daemon_id`.
- [ ] T006 Enrollment queries in `crates/micold-daemon/src/orchestrator/db/auth.rs` and the store trait in `crates/micold-core/src/orchestrator/{store,token,enroll}.rs`: bound-token lookup, revoke-previous, record refused attempt, serialised per id (makes T004 green).
- [ ] T007 [P] Tests first (core unit) in `crates/micold-core/src/orchestrator/provisioning.rs`: `render_daemon_toml` passes `daemon_config::parse` (core cannot call the daemon crate's `config_load`), names the token file only, no secret text; `EnrollmentState` derivation for all six states and precedence (Enrolled > DeliveryFailed > token state).
- [ ] T008 `crates/micold-core/src/orchestrator/provisioning.rs` (+ `mod.rs`): render, `EnrollmentState`, placement request types, bounded `DeliveryAttempt` map types (makes T007 green).
- [ ] T009 [P] Tests first, then types: `ProvisionDaemon` request, `DaemonProvisioned` reply (no token field), `enrollment` on `DaemonDetail` in `crates/micold-core/src/client_api/messages.rs`; regenerate the client types in `apps/client`; round-trip test that the reply cannot carry a token.
- [ ] T010 [P] Tests first, then code: audit entry `{actor, daemon_id, kind, outcome}` in `crates/micold-core/src/orchestrator/audit.rs`, redaction of token and key text in `redact.rs`.

## Phase 3: User Story 1 - one token, one config file (P1) 🎯 MVP

**Goal**: an Owner provisions a host daemon; it enrolls from the delivered file and token alone. SSH, container and pod follow in M2.

**Independent test**: `crates/micold-daemon/tests/provision_daemon.rs` with the host placement double.

- [ ] T011 [US1] Tests first, `crates/micold-daemon/tests/provision_daemon.rs` (host kind; new file wired in `every_test_file_is_wired.rs`): delivered `daemon.toml` passes `config check`; a viewer/operator refused by `authz::may_manage_enrollment`; `enroll_not_configured` refused before any delivery; `daemon_enrolled` refused; failed delivery leaves no usable token and reports `step` (FR-009); retry replaces both files; unused bound token revoked first (FR-011); audit entry fields (FR-008); files 0600 and owned by the daemon's user (FR-005); `invalid_placement` and `delivery_failed` reasons; the enrolls-from-delivered-files assertion lives in T012.
- [ ] T012 [P] [US1] Tests first, `crates/micold-daemon/tests/startup_enroll.rs`: success removes the token file; identity present ignores it; refusal keeps the daemon running and shows the reason on its status; a transient failure keeps the file; a host daemon started from exactly the file and token T014 delivers reaches "enrolled" and holds a link (SC-001, host) (FR-013).
- [ ] T013 [P] [US1] Prove the existing, caller-less `provision` host path still writes `ConfigDelivery` config and secrets at 0600 against its target double: tests in `crates/micold-core/src/provision/` (fix what they find), including ownership.
- [ ] T017 [P] [US1] Extend `crates/micold-daemon/tests/enroll_secret_scan.rs` over logs, audit and client replies of provisioning (SC-003).
- [ ] T014 [US1] `crates/micold-daemon/src/orchestrator/provision_api.rs`: handler, `Placement` trait, host adapter, delivery-attempt log; on error revoke the new token (FR-002, FR-009, FR-010, FR-011).
- [ ] T015 [US1] Wire the route and checks in `crates/micold-daemon/src/orchestrator/{enroll_api,authz,ops,list}.rs`: Owner check, `enroll_not_configured`, `daemon_enrolled`, audit, enrollment state on `DaemonDetail` including token-only (pending) rows, pushed on the existing feed.
- [ ] T016 [US1] `crates/micold-daemon/src/startup_enroll.rs` and its call in `main.rs`: in-process `enroll::enroll` from `enrollment_token_file` when no identity, remove the file after success only.
- [ ] T018 [P] [US1] User guide: `docs/user-guide/orchestrator-ca.md` (provision action, token never shown, `invalid_placement`).

- [ ] T040 [P] [US1] User guide: `docs/user-guide/daemon-configuration.md` (`enrollment_token_file`, removal after enroll, status of a refused enrollment).

## Phase 4: User Story 1, remaining placements (P1)

- [ ] T043 [US1] Tests first in `crates/micold-daemon/tests/provision_daemon.rs`: a disallowed SSH target and a disallowed pod namespace each give `invalid_placement` before any token is minted (FR-007).
- [ ] T019 [US1] Tests first: SSH adapter through the `SshHost` double (`ssh::provision` with `ConfigDelivery`, hash-based upload, 0600, owner) in `crates/micold-core/src/ssh/provision.rs` tests.
- [ ] T020 [P] [US1] Tests first: container deliver-only function (copy config and token into a running container, no start, no install) against the `sandbox` fake (file owner is the container user), `crates/micold-core/src/sandbox/lifecycle.rs`.
- [ ] T021 [P] [US1] Tests first: pod deliver-only function (ConfigMap plus token Secret with `defaultMode` 0600 applied to the Owner's existing namespace, `runAsUser`/`fsGroup` asserted; `kube::start` never called) against `kube::fake`, `crates/micold-core/src/kube/lifecycle.rs`.
- [ ] T022 [US1] Tests first in `crates/micold-daemon/tests/provision_daemon.rs` (Secret deletion) and `crates/micold-daemon/tests/startup_enroll.rs` (read-only mount): the token Secret is deleted on the first `Enrolled` of a pod daemon (kube fake) (FR-013, pod kind); best effort when the in-memory record is gone after a restart (research R2); the daemon tolerates a read-only token mount it cannot remove (T016).
- [ ] T023 [US1] Implement T020 and T021 in `sandbox/lifecycle.rs` and `kube/lifecycle.rs` (reuse `kube::manifest::{config_map,secret}`).
- [ ] T024 [US1] SSH adapter and `invalid_placement` validation (SSH target) in `crates/micold-daemon/src/orchestrator/provision_api.rs`.
- [ ] T041 [US1] Container adapter in `crates/micold-daemon/src/orchestrator/provision_api.rs` (after T020/T023).
- [ ] T042 [US1] Pod adapter, namespace validation (`invalid_placement`) and the pod Secret deletion on first `Enrolled` in `crates/micold-daemon/src/orchestrator/provision_api.rs` (after T021/T022/T023).
- [ ] T025 [US1] Extend `crates/micold-daemon/tests/provision_daemon.rs` to ssh, container and pod (SC-001 per kind, FR-009 per kind, retry per kind).
- [ ] T026 [P] [US1] User guide: `docs/user-guide/kubernetes-daemons.md` (Secret delivery and Secret removal).

## Phase 5: User Story 2 - a session cannot read the key or token (P1)

**Goal**: in container and pod daemons no session can read the identity directory.

**Independent test**: `crates/micold-daemon/tests/sandbox_real_identity_hidden.rs`.

- [ ] T027 [US2] Re-check the T002/T003 spike outcome in research.md R3; if it was left to CI, confirm it ran green, else stop and escalate per T003's fallback.
- [ ] T028 [US2] Tests first: `sandbox_real_*` probe that a session cannot read the key, token or their directory by path, environment, `/proc/<daemon>/{environ,fd,mem}`, a ptrace attach (same uid) or mounts in a container (the residual risk is recorded in plan.md if any is reachable, and escalated), plus a mutation check that loosening the restriction fails it (SC-002), in `sandbox_real_identity_hidden.rs`.
- [ ] T029 [P] [US2] Tests first (default suite): render test of the pod spec `kube::manifest` produces (the documented layout for Owner-prepared pods; provisioning itself applies only ConfigMap and Secret), identity volume separate, token Secret read-only 0600, mounted for the daemon container only, in `crates/micold-core/src/kube/manifest.rs` tests.
- [ ] T030 [P] [US2] Tests first: a daemon with an orchestrator identity or token file refuses session start where Landlock is unavailable; a daemon with neither is unchanged (`crates/micold-daemon/tests/session_identity_guard.rs`, wired in `every_test_file_is_wired.rs`).
- [ ] T031 [US2] Apply `identity_guard::restrict_identity_dir` in the `pre_exec` of `spawn_ai_cli`, `spawn_shell` and `spawn` in `crates/micold-daemon/src/supervisor.rs`, with the scoped refusal.
- [ ] T032 [US2] Pod manifest (the layout the user guide documents for prepared pods): separate identity volume and token Secret mount in `crates/micold-core/src/kube/manifest.rs`.
- [ ] T033 [P] [US2] User guide: `docs/user-guide/kubernetes-daemons.md` (identity-volume layout for prepared pods) and `docs/user-guide/sandboxed-daemon.md` (what sessions cannot read, refusal where Landlock is unavailable).

## Phase 6: User Story 3 - enrollment state in Settings → Daemons (P2)

**Goal**: an Owner provisions from Settings → Daemons and watches the state change.

**Independent test**: Vitest component tests against the mock client.

- [ ] T034 [US3] Tests first (Vitest): `DaemonConnections` shows each of the six states as text, announced in a live region, "pending enrollment" with expiry, row updates without reload, "Provision again" on expired and revoked (`apps/client/src/features/settings/DaemonConnections.test.tsx`).
- [ ] T035 [P] [US3] Tests first (Vitest): `ProvisionDaemon` form per kind, validation, keyboard path (`apps/client/src/features/settings/ProvisionDaemon.test.tsx`).
- [ ] T036 [US3] State text and rows in `apps/client/src/features/settings/DaemonConnections.tsx`, reusing the status-badge and button primitives of `EnrollmentTokens.tsx`.
- [ ] T037 [US3] `apps/client/src/features/settings/ProvisionDaemon.tsx` (kind, SSH target, container, cluster, namespace), shared form primitives, wired into Settings → Daemons and the mock client.
- [ ] T038 [P] [US3] Playwright spec `apps/client/e2e/provision-daemon.spec.ts` (state screenshots) via `mise run client-e2e` (three browsers, keyboard-only path).
- [ ] T039 [P] [US3] User guide: `docs/user-guide/orchestrator-ca.md` section for the provisioning form and the state texts.

## Dependencies and order

Setup (T001-T003) first so the Landlock risk is known before M3. Phase 2 blocks everything. Phase 3 before 4 (the `Placement` trait). Phase 5 needs T003. Phase 6 needs T009 and T015 (the form offers all four kinds, so after Phase 4).

## Implementation Strategy

MVP = M1: foundation plus host provisioning; M2 adds start-up enrollment (a split along the delivery/enroll halves of US1 scenario 1, as M1 would otherwise exceed the task-size gate). Then the other placements, session hiding, UI. The quickstart pass (§A and §B) is left to the close unit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Provision a host daemon: token minted, config and token file delivered 🎯 MVP

- **Tasks**: T001–T011, T013–T015, T017, T018
- **Deliverable**: an Owner's `provision_daemon` request for a host placement mints a bound token (revoking an unused one), delivers a valid `daemon.toml` and a 0600 token file, writes the audit entry and shows the pending state in the daemon list; the `landlock` licence check and the Landlock spike result are recorded.
- **Satisfies**: US1 acceptance scenarios 1 (delivery half), 3, 4, 5; US2 acceptance scenario 3 (host); FR-001, FR-002, FR-003, FR-005, FR-007 (host), FR-008, FR-009, FR-010 (host), FR-011
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provision_daemon --test enroll_secret_scan` and `scripts/build-lock.sh cargo test -p micold-core provisioning`
- **Depends on**: —
- **Tier**: full

### M2 — A delivered daemon enrolls itself at start

- **Tasks**: T012, T016, T040
- **Deliverable**: a host daemon started from the delivered file and token enrolls, links and removes its token file; a refused enrollment keeps it running and shows the reason.
- **Satisfies**: US1 acceptance scenario 1 (enrolls half); US2 acceptance scenario 4; FR-013; SC-001 (host)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test startup_enroll`
- **Depends on**: M1
- **Tier**: full

### M3 — Provision SSH, container and pod daemons

- **Tasks**: T019–T026, T041–T043
- **Deliverable**: the same action delivers through SSH copy, container file copy, and ConfigMap plus Secret, and a pod's spent token Secret is deleted on first enrollment.
- **Satisfies**: US1 acceptance scenario 2; US2 acceptance scenario 3 (SSH); SC-001; FR-007 (ssh, pod); FR-009, FR-010, FR-013 (pod)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test provision_daemon` (four kinds) and `scripts/build-lock.sh cargo test -p micold-core kube::`
- **Depends on**: M2
- **Tier**: full

### M4 — Sessions cannot read the daemon's key or token

- **Tasks**: T027–T033
- **Deliverable**: in container and pod daemons a session's read of the identity directory fails by path, environment, `/proc` and mounts; session start is refused where Landlock is unavailable for daemons with an identity or token file.
- **Satisfies**: US2 acceptance scenarios 1–2; FR-004; SC-002
- **Verify**: `mise run test-sandbox` (sandbox_real_identity_hidden) and `scripts/build-lock.sh cargo test -p micold-core kube::manifest`
- **Depends on**: M1
- **Tier**: full

### M5 — Settings → Daemons shows and starts provisioning

- **Tasks**: T034–T039
- **Deliverable**: as Owner, Settings → Daemons has a Provision form and shows each enrollment state as announced text with "Provision again" on expired, revoked, refused and delivery-failed rows.
- **Satisfies**: US3 acceptance scenarios 1–4; FR-006, FR-012; SC-004
- **Verify**: Vitest `DaemonConnections` and `ProvisionDaemon` tests, `mise run client-e2e`, quickstart §B
- **Depends on**: M3
- **Tier**: light
