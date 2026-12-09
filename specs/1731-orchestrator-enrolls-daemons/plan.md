# Implementation Plan: The orchestrator enrolls the daemons it manages

**Branch**: `feat/1731_triage-app-enrolls-daemons` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1731-orchestrator-enrolls-daemons/spec.md` (clarified: FR-010 deliver-only, FR-011 `daemon_enrolled` until revoked, FR-012 placement in the request).

## Summary

One Owner action, `provision_daemon`, makes the orchestrator mint a token bound to a daemon id (revoking an unused earlier one), render that daemon's `daemon.toml` (`[orchestrator]` section only, secrets by path), and deliver config plus token file to a prepared placement through the existing core libraries (`provision` for host and container, `ssh::provision`, `kube`). A new start-up step in `micold-daemon` enrolls from `enrollment_token_file` and removes it after success (FR-013). A new session-launch step hides the key and token directory from agent sessions in container and pod daemons (FR-004). The daemon list gains an enrollment state (pending, enrolled, expired, revoked, refused, delivery failed) shown in Settings → Daemons. Nothing new is stored: state derives from the token store, the registry and an in-memory delivery-attempt record (FR-012).

## Technical Context

**Language/Version**: Rust (workspace edition), TypeScript + React Native web client (`apps/client`).

**Primary Dependencies**: existing crates: `micold-core` (`orchestrator::{enroll,token,ca}`, `provision`, `ssh`, `kube`, `daemon_config`, `client_api`), `micold-daemon` (`orchestrator::enroll_api`, `enroll.rs`). One NEW Linux-only dependency for FR-004: the `landlock` crate (cfg(target_os = "linux"), absent on Windows builds where `win_job.rs` applies), pending its licence and vendoring check (research R3).

**Storage**: SQLite/Postgres `enrollments` table as today (#1729). Schema change: a nullable `refused_reason` column and a partial unique index on pending `bound_daemon_id`, as new SQLite and Postgres migrations (`crates/micold-daemon/migrations/{sqlite,postgres}/`, next number) with `db/auth.rs` queries (see data-model.md). No new table. Delivery-attempt state is process memory, bounded, lost on orchestrator restart (the token store still shows pending/expired). Local mode needs no remote service (IV).

**Testing**: `cargo test` core unit tests with the fake placements (`kube::fake`, `ssh` `SshHost` doubles, `provision` target doubles); daemon integration tests in `crates/micold-daemon/tests` (new files are wired via `every_test_file_is_wired.rs`); `sandbox_real_*` tests behind the existing feature for FR-004; Vitest component tests against the mock client.

**Target Platform**: Linux daemons and orchestrator; web client on Chromium, Firefox, Safari.

**Project Type**: Rust workspace plus web client.

**Performance Goals**: none beyond the existing enrollment path; delivery is bounded by the existing `StepBounds`.

**Constraints**: no secret in config text, log, audit, reply or page (FR-003); default suite needs no runtime or cluster (SC-005); no change to CA, token format or link (#1729, #1730).

**Scale/Scope**: a handful of daemons per orchestrator.

## Constitution Check

- [x] **I. Test-First**: every task pairs a failing test first (test list in this plan, *Test strategy*); FR-004 starts with a red `sandbox_real_*` probe.
- [x] **II. Multi-Session**: sessions stay independent; the session-side changes are the hidden identity directory and a session-start refusal where Landlock is unavailable, scoped to daemons with an orchestrator identity or token file (Complexity Tracking); nothing leaks across sessions.
- [x] **III. Worktree**: no file or VCS operation touched.
- [x] **IV. Local-First**: no new service; delivery uses credentials the orchestrator already has; nothing leaves the machine beyond the chosen placement.
- [x] **V. TS/RN client, Rust core**: Rust logic in core and orchestrator; the client talks only through generated types (`client_api::messages`, regenerated).
- [x] **VI. Linux Daemons, Web Reach**: state is text and announced; no browser-specific code; three-browser CI unchanged.
- [x] **VII. Documentation**: update `docs/user-guide/orchestrator-ca.md`, `daemon-configuration.md`, `kubernetes-daemons.md`, `sandboxed-daemon.md`.
- [x] **VIII. Reusable UI**: the provision form and status use the shared form, status-badge and button primitives already used by `EnrollmentTokens.tsx`; no feature-local one-offs.

Post-design re-check: PASS with one justified Principle II deviation (see Complexity Tracking).

## Project Structure

### Documentation (this feature)

```text
specs/1731-orchestrator-enrolls-daemons/
├── plan.md, research.md, data-model.md, quickstart.md
└── contracts/client-api.md
```

### Source Code

```text
crates/micold-core/src/
├── orchestrator/provisioning.rs   # NEW: render_daemon_toml, EnrollmentState, Placement request types, state derivation (pure)
├── orchestrator/{enroll,token,store}.rs  # bound-token lookup, revoke-previous, record refused attempt (small additions)
├── client_api/messages.rs         # ProvisionDaemon request, DaemonProvisioned reply, enrollment on DaemonDetail
├── provision/mod.rs, ssh/provision.rs  # reused as is: ConfigDelivery for host/SSH
├── sandbox/lifecycle.rs (container) + kube/lifecycle.rs (pod)  # NEW deliver-only functions: copy config+token into a running container; apply ConfigMap+Secret to an existing namespace without starting a pod (reusing kube::manifest::{config_map,secret}); each tested against its fake
├── orchestrator/{audit,redact}.rs  # audit entry fields; redaction extended
└── daemon_config/                 # reused: validate the rendered text
crates/micold-daemon/src/
├── orchestrator/db/auth.rs  # enrollment queries (the `enrollments` table lives here): bound-token lookup, refused_reason, one-pending-per-id
├── orchestrator/provision_api.rs  # NEW: handler; Placement trait + adapters (host, ssh, container, pod); attempt log
├── orchestrator/{enroll_api,authz,ops,list}.rs  # route, Owner check, state in list, audit
├── startup_enroll.rs              # NEW: FR-013, reuses enroll::enroll
└── supervisor.rs (`spawn_ai_cli`, `spawn_shell`, `spawn`)  # pre_exec applies the identity-directory Landlock deny (research R3)
apps/client/src/features/settings/
├── DaemonConnections.tsx          # state text, pending rows, "Provision again"
└── ProvisionDaemon.tsx            # NEW form (kind, SSH target, container, cluster, namespace)
crates/micold-daemon/migrations/{sqlite,postgres}/NNNN_enrollment_refused.sql  # NEW column, partial unique index
docs/user-guide/                   # four pages above
```

**Structure Decision**: pure rendering and state in `micold-core` (testable without GUI), I/O adapters in the orchestrator, because the placement libraries already live in core and the orchestrator is the only caller.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `provisioning::render_daemon_toml`, validated in core by `daemon_config::parse`, and in the daemon crate's integration test by `micold_daemon::config_load::validate_text` (the `config check` path) |
| FR-002, FR-009 | `provision_api::provision`: create token, deliver via adapter; on error revoke the new token and report the failing step; retry replaces both files (hash-based upload, config-map replace) |
| FR-003 | token only in the one-time create reply path (not in `DaemonProvisioned`); `redact.rs`, `enroll_secret_scan.rs` extended |
| FR-004 | R3: session spawn hides the secrets dir; `sandbox_real_*` probe plus render-level pod test |
| FR-005 | adapters write 0600; pod: see research R2 (files 0600 on a writable identity volume); container/host: `ConfigDelivery.secrets` mode asserted |
| FR-006 | `provisioning::EnrollmentState`, list detail, `DaemonConnections.tsx` |
| FR-007 | `authz::may_manage_enrollment`; `enroll_not_configured`; `daemon_enrolled` |
| FR-008 | audit entry (actor, daemon id, kind, outcome) via `orchestrator/audit.rs` |
| FR-010 | adapters call `ConfigDelivery` (host, SSH, via `provision::ensure_build`/`ssh::provision`) and the two NEW deliver-only functions (container, pod); `kube::start` is NOT called (it starts a pod) |
| FR-011 | create refuses `daemon_enrolled`; unused bound token revoked first, under one store transaction (one live token per id) |
| FR-012 | request carries placement; no table added |
| FR-013 | `startup_enroll.rs` |

## Test strategy

- **Store/migrations**: SQLite and Postgres migration tests and upgrade fixtures (`crates/micold-daemon/tests/orchestrator/store_suite.rs`), one-pending-per-id under concurrency.
- **Pod Secret removal**: kube fake test that the token Secret is deleted on first `Enrolled` (FR-013, pod kind).
- **Landlock unavailable**: unit test that an enrolled-identity daemon refuses session start and a daemon without identity or token file is unchanged.
- **Audit and refusals**: daemon integration test of the audit entry fields (FR-008); role refusal reuses the existing authz refusal (`may_manage_enrollment` false), not a new reason.
- **Core unit**: render (passes validation, names token file only, no secret text), state derivation for all six states, one-live-token invariant incl. concurrent creates.
- **Daemon integration (fake placements)**: per kind, provision then start a daemon from exactly the delivered file and token to "enrolled" (SC-001); role refusal, `enroll_not_configured`, `daemon_enrolled`; half delivery leaves no usable token (FR-009); secret scan over logs, audit, replies (SC-003); startup enroll: success removes file, identity present ignores it, refusal keeps running and reports.
- **Sandbox (`sandbox_real_*`, off by default)**: session reads key/token by path, env, `/proc`, mounts in container; mutation check that loosening fails it (SC-002). Pod: manifest render test in the default suite (separate volume, modes, mounted for the daemon only).
- **Client (Vitest)**: each state as text with live-region announcement, form, provision-again; keyboard path.
- **Browser/visual**: quickstart §B pass.

## Complexity Tracking

Principle II: session start is refused when Landlock is unavailable, scoped to daemons with an orchestrator identity or token file configured (other daemons unchanged). Plus, if research R3's spike fails: then a manifest change (see R3) is recorded here with its Principle I/II impact.
