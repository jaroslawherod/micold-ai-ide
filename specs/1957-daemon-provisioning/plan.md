# Implementation Plan: Daemon provisioning in the orchestrator

**Branch**: `feat/1957_triage-daemon-provisioning` | **Date**: 2026-12-08 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/1957-daemon-provisioning/spec.md` (issue #1957, part of #1722, FR-044)

## Summary

The orchestrator gets a `Provisioner` trait with three implementations (local container, SSH host,
Kubernetes pod). The owner adds, edits, starts, stops and removes a **provisioned daemon** from the web
client; the orchestrator keeps desired and last known state in its SQL store, runs the start sequence on a
per-daemon supervisor, and the started daemon **dials the orchestrator itself** with a single-use enrollment
token (the existing #1726/#1734 flow). Decisions (details and rejected alternatives in
[research.md](./research.md), D1 to D16):

1. Feature 806's start sequence (`micold_core::provision`) is reused; only its last step changes: a NEW
   `provision::start_linked` writes the daemon's `[orchestrator]` config and token, starts it detached, and
   the orchestrator waits for that daemon id to link (D1).
2. One async `Provisioner` trait in NEW `crates/micold-daemon/src/orchestrator/provisioning/`; pure rules in
   NEW `micold_core::orchestrator::provisioning` (D2).
3. Three NEW SQL tables (migration `0012`: `provisioned_daemons`, `ssh_trust`, `provision_attempts`) hold metadata; keys and archives are owner-only files (D3, FR-023).
4. One supervisor task per daemon, a compare-and-set on stored state, a persisted `AttemptLedger` (D4).
5. Progress rides the feed `Snapshot` (new `provisioned` list) so reload and second browsers agree (D5).
6. The pod kind uses a small REST adapter over `ureq` with the ServiceAccount token, no `kube` crate; the
   Role covers pods, PVCs and secrets in one namespace (D6, D7, D15).
7. SSH host keys are pinned only after the owner confirms the shown fingerprint (D8).
8. FR-025 is enforced by a gate script test (D16).

## Technical Context

**Language/Version**: Rust (workspace toolchain via `mise`); TypeScript + React Native web client.

**Primary Dependencies**: existing only: `sqlx` (Any), `ureq` 3 (rustls), `serde`, `schemars`, `tokio`,
`futures-util`; reused adapters `sandbox::cli::CliRuntime` and `ssh::system::SystemSsh`. No new crate (D6).

**Storage**: the orchestrator's SQL store (SQLite local default, PostgreSQL), three NEW tables; secret
material in owner-only files (`micold_core::owner_only`).

**Testing**: `micold-core` unit tests with the fakes (`provision` Fake `SshHost`, `kube::fake::FakeCluster`,
the `ContainerRuntime` fake); `micold-daemon` integration tests; `micold-e2e`; `mise run test-sandbox`,
`mise run test-ssh`, `mise run e2e-kind`, `mise run chart-check`; web unit and Playwright; quickstart §B.

**Target Platform**: Linux orchestrator and daemons; Chrome, Firefox, Safari web client.

**Project Type**: Rust workspace (orchestrator + daemon in `micold-daemon`, library in `micold-core`) plus
`apps/client` and `packages/protocol`.

**Performance Goals**: SC-001 under 5 min to an online container daemon (warm image); SC-005 at most 10%
change in other daemons' operation time; SC-007 re-link within 60 s.

**Constraints**: no secret in any reply, log, progress line or audit record (FR-023); blocking calls off the
async runtime (`spawn_blocking`, as `enroll_api.rs`); steps bounded by `StepBounds`.

**Scale/Scope**: tens of provisioned daemons; one tenant today (rows carry `tenant_id`).

## Constitution Check

*GATE: passes before Phase 0; re-checked after Phase 1 (unchanged).*

- [x] **I. Test-First (NON-NEGOTIABLE)**: every task is a failing test then its code; layer per requirement
  below. No glue exemption is claimed.
- [x] **II. Multi-Session Support**: no session state touched. FR-011 is a tested property (one supervisor
  per daemon, no lock across target calls). Stop and remove never end sessions without the owner's
  confirmation naming them (FR-006, FR-007a).
- [x] **III. Worktree Integration**: daemons keep worktrees on their volume or state directory and stop keeps
  them (FR-020). The orchestrator creates no worktree; the pod clone (FR-016a) is a project checkout.
- [x] **IV. Local-First Storage**: local mode runs on SQLite and local files with the container and SSH
  kinds and no external service; PostgreSQL stays opt-in; the pod kind exists only inside a cluster and is
  off by default; nothing leaves the device but to targets the owner chose.
- [x] **V. TypeScript + React Native Client, Rust Core**: UI talks only to `/api/ws` through generated types
  (`scripts/api-types.sh`); provisioning is Rust; `KindSettings` and `ProvisionState` are closed enums.
- [x] **VI. Linux Daemons, Web Client Reach**: Linux orchestrator and daemons; state comes from the snapshot
  so a dropped mobile socket loses nothing; Playwright on three browsers and 600 px.
- [x] **VII. Documentation First-Class**: NEW `docs/user-guide/provisioned-daemons.md`; updates to
  `kubernetes-daemons.md`, `remote-daemons.md`, `web-client.md`, chart README; in the same milestones.
- [x] **VIII. Reusable UI Component Foundation**: built from `AppDialog`, `ChoiceGroup`, `CopyField`,
  `OverflowMenu`, `StateIndicator`, `IconAction` of `apps/client/src/components`; NEW shared `StepProgress.tsx`
  with typed props lives in `components/`, not in the feature (D9).

## Requirement map

| Requirement | Built in | Proved by |
|---|---|---|
| FR-001, FR-002 | `provisioning/mod.rs` `Provisioner` and `Supervisor` (one authz, audit, progress, failure path); [contracts/provisioner.md](./contracts/provisioner.md) | daemon integration: same assertions run against the three kinds' fakes |
| FR-003 | migration `0012`, NEW `db/provisioned.rs`, `Supervisor::restore`; [data-model.md](./data-model.md) | daemon integration: store round trip on SQLite and PostgreSQL, restore after restart |
| FR-004, FR-005, FR-006 | NEW `authz::may_provision`, audit per attempt, `ProvisionedDaemons.tsx` role hiding, confirmation dialogs; [contracts/client-api.md](./contracts/client-api.md) | daemon integration (non-owner refused, audited), Playwright (hidden, confirmations) |
| FR-007, FR-007a | `provision` sequence, `start_linked`, NEW `LinkOutcomeSink`, `ReplaceProvisionedDaemon`; D1, D10 | core unit (version rule, Replace only with no sessions), e2e (US1 s5) |
| FR-008 | snapshot `provisioned` list, `GetStartAttempt`; D5 | Playwright (reload keeps progress), e2e |
| FR-009, FR-010, FR-011 | supervisor CAS, persisted ledger rollback, per-daemon tasks; D4 | daemon integration: 100-repeat failure injection (SC-003), concurrent start, isolation probe (SC-005) |
| FR-012 | `container.rs` over `CliRuntime`, archive upload endpoint; D11 | core unit (image choices, no released image), `test-sandbox` |
| FR-013 | `ssh_host.rs`, `host_key.rs`, `ScanHostKey`/`ConfirmHostKey`; D8 | daemon integration (nothing pinned before confirm, changed key refused), `test-ssh` |
| FR-014, FR-015, FR-016a | `pod.rs`, `kube/manifest.rs` (Secret for config), `Clone` step, advertise URL; D6, D7, D15 | core unit (manifest non-root, read-only root, labels, namespace), `e2e-kind` |
| FR-016 | `KindSettings` AI CLI selection and allowed shares/secrets; D12 | core unit (none allowed means none created or mounted) |
| FR-017, FR-018, FR-019 | chart `provisioner-rbac.yaml`, values, schema; [contracts/chart.md](./contracts/chart.md) | `chart-check` (default renders none), `e2e-kind` cross-namespace refusal |
| FR-020, FR-021 | per-kind `stop` and `remove`, `Leftovers`; D13 | daemon integration (unreachable target), `test-sandbox`, `test-ssh` |
| FR-022 | no re-provision on boot, daemon's own reconnect; D4 | `micold-e2e` restart test (SC-007) |
| FR-023 | owner-only files, `micold_core::orchestrator::redact`, secret-scan test on the `enroll_secret_scan.rs` pattern; D3 | daemon integration secret scan over replies, logs, progress, audit |
| FR-024 | `ListProvisioners`; D14 | daemon integration (kind refused with reason), Playwright (kind not offered) |
| FR-025 | provisioning only in orchestrator crates; NEW `scripts/tests/no-client-provisioning.test.sh`; D16 | that script in `mise run gate` |
| SC-001 | whole container path | `test-sandbox` run timed in quickstart §A3 |
| SC-002 | authz and audit | daemon integration, every action as a non-owner |
| SC-003 | rollback | 100-repeat injection test |
| SC-004 | chart | `chart-check` default and `ci/provisioner.yaml`, `e2e-kind` |
| SC-005 | per-daemon tasks | daemon integration: operation latency of daemon B while A starts (fake target with delay) |
| SC-006 | parity rows | e2e rows per quickstart §D |
| SC-007 | no re-provision, relink | `micold-e2e` restart test |

## Test strategy (layer per requirement)

| Layer | Covers |
|---|---|
| core unit (`mise run test-core`) | settings validation and field errors; state machine and "already starting"; version rule and Replace; fingerprint pin rules; manifest security fields; Role manifest scope; redaction of failure texts; `start_linked` writes config and token only into the state dir; `Clone` step |
| daemon integration (`cargo test -p micold-daemon`) | store (both dialects), authz and audit, concurrency, failure injection, stop during start, restart mid-start, isolation, unavailable kinds, secret scan |
| `micold-e2e` | client API against a real orchestrator and a fake target; two connections see one change; restart re-link |
| real runtime (`test-sandbox`, `test-ssh`) | real container and real sshd host online, stop, remove |
| kind (`e2e-kind`, `chart-check`) | default chart renders nothing; enabled chart pod online; cross-namespace refusal; RBAC, quota, storage-class denial named |
| web unit and Playwright (mock) | add form per kind, role hiding, confirmations, progress from snapshot, reload, 600 px, three browsers; standing daemons show no lifecycle actions |
| quickstart §B | visual pass of the add form, progress list, confirmations |

## Project Structure

### Documentation (this feature)

```text
specs/1957-daemon-provisioning/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/ (provisioner.md, client-api.md, chart.md)
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root; NEW marks new files, others are extended)

```text
crates/micold-core/src/
├── orchestrator/redact.rs            # extended: failure-text redaction (FR-023)
├── orchestrator/provisioning/        # NEW pure rules: kind, settings, state, container, validation, version rule
├── client_api/messages.rs            # new RequestBody, ServerBody, Snapshot.provisioned
├── client_api/{classify,diff}.rs     # Write access; diff of the provisioned list
├── provision/mod.rs                  # NEW start_linked; Start split from the bridge handshake
├── kube/{mod,start,lifecycle,manifest,classify}.rs  # Cluster trimmed (NEW pod_ip), Secret config, D15
└── ssh/, sandbox/                    # reused

crates/micold-daemon/
├── migrations/{sqlite,postgres}/0012_provisioned_daemons.sql   # NEW
└── src/orchestrator/
    ├── provisioning/                 # NEW: mod.rs, container.rs, ssh_host.rs, pod.rs,
    │                                 #      cluster_rest.rs, host_key.rs, secrets.rs, upload.rs, link_outcome.rs
    ├── db/provisioned.rs             # NEW
    ├── authz.rs                      # NEW may_provision(role)
    ├── ws.rs, directory.rs, feed.rs, config.rs   # dispatch, snapshot rows, [provisioning] table

deploy/helm/micold/                   # NEW templates/provisioner-rbac.yaml, NEW ci/provisioner.yaml; values, schema
scripts/tests/no-client-provisioning.test.sh   # NEW
apps/client/src/features/settings/    # NEW ProvisionedDaemons.tsx, AddDaemonDialog.tsx
apps/client/src/components/           # NEW StepProgress.tsx
packages/protocol/src/                # api.ts, wire.ts, mock/, real/, generated/ (regenerated)
docs/user-guide/                      # NEW provisioned-daemons.md and updates
```

**Structure Decision**: pure rules in `micold-core` (fast tests), I/O and supervision in the orchestrator
module beside `enroll_api.rs` and `tokens.rs`; existing sequences are extended in place (D2).

## Milestones

Authoritative list: tasks.md *Milestones* (M1 core rules, store, supervisor, API, owner/audit; M2 container kind
and archive upload; M3 failures, version, edit; M4 SSH host and host-key pinning; M5 stop and remove; M6 web client;
M7 chart; M8 pod kind; M9 restart, FR-025 gate script, parity).

## Complexity Tracking

No violations.
