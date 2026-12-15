# Implementation Plan: Daemon provisioning in the orchestrator

**Branch**: `feat/1957_triage-daemon-provisioning` | **Date**: 2026-12-08 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/1957-daemon-provisioning/spec.md` (issue #1957, part of #1722, FR-044)

## Summary

The orchestrator gets a `Provisioner` contract whose only production implementation is the **Kubernetes pod**
(owner decision of 2026-12-13; #2492 removes the other runtimes, so no part of this plan depends on
`micold_core::{sandbox,ssh,provision,kube}`). The owner adds, edits, starts, stops and removes a
**provisioned daemon** from the web client; the orchestrator keeps desired and last known state in its SQL
store, runs the start on a per-daemon supervisor, and the started pod's daemon **dials the orchestrator itself**
with a single-use enrollment token (the existing #1726/#1734 flow, as in the chart's StatefulSet). Decisions
(details in [research.md](./research.md)):

1. The pod runs the daemon image; an `enroll` init container and an optional `clone` init container prepare it;
   nothing is copied or executed from the orchestrator (D1).
2. One async `Provisioner` trait in `crates/micold-daemon/src/orchestrator/provisioning/`; pure rules and the
   pod manifest in `micold_core::orchestrator::provisioning` (D2, D7).
3. Two SQL tables (migration `provisioned_daemons`, `provision_attempts`); no secret values in SQL (D3).
4. One supervisor task per daemon, a compare-and-set on stored state, a persisted `AttemptLedger` (D4).
5. Progress rides the feed `Snapshot` (`provisioned` list) (D5).
6. A small REST adapter over `ureq` with the ServiceAccount token, no `kube` crate; the Role covers pods,
   PVCs and secrets in one namespace (D6).
7. FR-025 is enforced by a small gate script test (D16).

## Technical Context

**Language/Version**: Rust (workspace toolchain via `mise`); TypeScript + React Native web client.

**Primary Dependencies**: existing only: `sqlx` (Any), `ureq` 3 (rustls), `serde`, `schemars`, `tokio`,
`futures-util`. No new crate (D6). No use of `micold_core::{sandbox,ssh,provision,kube}` (FR-026).

**Storage**: the orchestrator's SQL store (SQLite default, PostgreSQL), two NEW tables; no secret in SQL.

**Testing**: `micold-core` unit tests; `micold-daemon` integration tests against a `FakeCluster` and a
`FakeProvisioner`; `micold-e2e`; `mise run e2e-kind`, `mise run chart-check`; web unit and Playwright;
quickstart §B.

**Target Platform**: Linux orchestrator and daemons in Kubernetes; Chrome, Firefox, Safari web client.

**Project Type**: Rust workspace (orchestrator + daemon in `micold-daemon`, library in `micold-core`) plus
`apps/client` and `packages/protocol`.

**Performance Goals**: SC-001 under 5 min to an online pod daemon (warm image); SC-005 at most 10% change in
other daemons' operation time; SC-007 re-link within 60 s.

**Constraints**: no secret in any reply, log, progress line or audit record (FR-023); blocking calls off the
async runtime (`spawn_blocking`, as `enroll_api.rs`); steps bounded by `StepBounds` (owned by the
orchestrator module); must not collide with #2492's removals (FR-026).

**Scale/Scope**: tens of provisioned daemons; one tenant today (rows carry `tenant_id`).

## Constitution Check

*GATE: passes before Phase 0; re-checked after the 2026-12-13 amendment (unchanged).*

- [x] **I. Test-First (NON-NEGOTIABLE)**: every task is a failing test then its code. No glue exemption.
- [x] **II. Multi-Session Support**: no session state touched. FR-011 is a tested property. Stop and remove
  never end sessions without the owner's confirmation naming them (FR-006, FR-007a).
- [x] **III. Worktree Integration**: daemons keep worktrees on their volume and stop keeps it (FR-020).
- [ ] **IV. Local-First Storage**: **same deviation as #2492**: the pod kind exists only inside a cluster and
  is off by default; the loopback local mode the principle names is removed by #2492 and amended by #2502,
  not by this feature. Nothing leaves the cluster.
- [x] **V. TypeScript + React Native Client, Rust Core**: UI talks only to `/api/ws` through generated types;
  provisioning is Rust; `KindSettings` and `ProvisionState` are closed enums.
- [x] **VI. Linux Daemons, Web Client Reach**: Linux pods; state comes from the snapshot; Playwright on three
  browsers and 600 px.
- [x] **VII. Documentation First-Class**: NEW `docs/user-guide/provisioned-daemons.md`; updates to
  `kubernetes-daemons.md`, `web-client.md`, chart README, in the same milestones.
- [x] **VIII. Reusable UI Component Foundation**: `AppDialog`, `ChoiceGroup`, `OverflowMenu`,
  `StateIndicator`, `IconAction`; NEW shared `StepProgress.tsx` in `components/` (D9).

## Requirement map

| Requirement | Built in | Proved by |
|---|---|---|
| FR-001, FR-002 | `provisioning/mod.rs` `Provisioner` and `Supervisor`; [contracts/provisioner.md](./contracts/provisioner.md) | daemon integration against `FakeProvisioner` |
| FR-003 | migration, `db/provisioned.rs`, `Supervisor::restore`; [data-model.md](./data-model.md) | store round trip on SQLite and PostgreSQL, restore |
| FR-004, FR-005, FR-006 | `authz::may_provision`, audit per attempt, `ProvisionedDaemons.tsx`; [contracts/client-api.md](./contracts/client-api.md) | daemon integration (non-owner refused, audited), Playwright |
| FR-007, FR-007a | `pod.rs` steps, `LinkOutcomeSink`, `ReplaceProvisionedDaemon`; D1, D10 | core unit (version rule), daemon integration, e2e-kind |
| FR-008 | snapshot `provisioned`, `GetStartAttempt`; D5 | Playwright (reload keeps progress), e2e |
| FR-009, FR-010, FR-011 | supervisor CAS, persisted ledger rollback; D4 | 100-repeat failure injection (SC-003), concurrent start, isolation probe (SC-005) |
| FR-014, FR-015, FR-016a | `core/.../pod.rs` manifest, `pod.rs`, `Clone` init container; D1, D7 | core unit (non-root, read-only root, labels, namespace), `e2e-kind` |
| FR-016 | `KubernetesSettings.allowed_secrets`; D12 | core unit (none allowed means none created or mounted) |
| FR-017, FR-018, FR-019 | chart `provisioner-rbac.yaml`, values, schema; [contracts/chart.md](./contracts/chart.md) | `chart-check`, `e2e-kind` cross-namespace refusal |
| FR-020, FR-021 | pod `stop` and `remove`, `Leftovers`; D13 | daemon integration (unreachable cluster), `e2e-kind` |
| FR-022 | no re-provision on boot; D4 | `micold-e2e` restart test (SC-007) |
| FR-023 | `orchestrator/redact.rs`, secret-scan test | daemon integration secret scan |
| FR-024 | `ListProvisioners`; D14 | daemon integration, Playwright (kind not offered) |
| FR-025 | `scripts/tests/no-client-provisioning.test.sh`; D16 | that script in `mise run gate` |
| FR-026 | no import of removed modules | `grep` check inside the FR-025 script; compile after #2492 |
| SC-001..SC-007 | as above | quickstart §A to §D |

## Test strategy (layer per requirement)

| Layer | Covers |
|---|---|
| core unit (`mise run test-core`) | settings validation and field errors; state machine and "already starting"; version rule; pod manifest security fields and labels; Role manifest scope; redaction |
| daemon integration (`cargo test -p micold-daemon`) | store (both dialects), authz and audit, concurrency, failure injection, stop during start, restart mid-start, isolation, unavailable kind, secret scan, REST adapter against a stub server, pod provisioner against `FakeCluster` |
| `micold-e2e` | client API against a real orchestrator and a fake provisioner; two connections see one change; restart re-link |
| kind (`e2e-kind`, `chart-check`) | default chart renders nothing; enabled chart pod online, stop, remove; cross-namespace refusal; RBAC, quota, storage-class denial named |
| web unit and Playwright (mock) | add form, role hiding, confirmations, progress from snapshot, reload, 600 px, three browsers |
| quickstart §B | visual pass |

## Project Structure

### Documentation (this feature)

```text
specs/1957-daemon-provisioning/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/ (provisioner.md, client-api.md, chart.md)
└── tasks.md
```

### Source Code (repository root; NEW marks new files, others are extended)

```text
crates/micold-core/src/
├── orchestrator/redact.rs            # extended (FR-023)
├── orchestrator/provisioning/        # NEW pure rules: kind, settings, state, rules, failure, pod manifest
└── client_api/{messages,classify,diff}.rs   # new RequestBody, ServerBody, Snapshot.provisioned

crates/micold-daemon/
├── migrations/{sqlite,postgres}/NNNN_provisioned_daemons.sql   # NEW
└── src/orchestrator/
    ├── provisioning/                 # NEW: mod.rs, supervisor.rs, service.rs, audit.rs, link_outcome.rs,
    │                                 #      fake.rs, pod.rs, cluster_rest.rs
    ├── db/provisioned.rs             # NEW
    ├── authz.rs                      # NEW may_provision(role)
    └── ws.rs, directory.rs, config.rs   # dispatch, snapshot rows, [provisioning] table

deploy/helm/micold/                   # NEW templates/provisioner-rbac.yaml, ci/provisioner.yaml; values, schema
scripts/tests/no-client-provisioning.test.sh   # NEW
apps/client/src/features/settings/    # NEW ProvisionedDaemons.tsx, AddDaemonDialog.tsx
apps/client/src/components/           # NEW StepProgress.tsx
packages/protocol/src/                # api.ts, wire.ts, mock/, real/, generated/
docs/user-guide/                      # NEW provisioned-daemons.md and updates
```

**Structure Decision**: pure rules in `micold-core`, I/O and supervision in the orchestrator module beside
`enroll_api.rs`; neutral names, nothing under `sandbox/`, `ssh/`, `provision/` or `kube/` (D2).

## Milestones

Authoritative list: tasks.md *Milestones* (M1 core, store, supervisor, API, owner/audit; M2 chart RBAC; M3 pod
start; M4 failures, version, edit, stop and remove, kind e2e; M5 web client; M6 restart, gate script, parity).

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Principle IV (same as #2492) | Kubernetes is the only runtime (owner decision); amendment is #2502 | keeping a local runtime contradicts the decision |
