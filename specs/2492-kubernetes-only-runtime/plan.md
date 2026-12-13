# Implementation Plan: Kubernetes is the only runtime

**Branch**: `chore/2492_kubernetes-is-the-only-runtime-remove-the` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2492-kubernetes-only-runtime/spec.md` (Q1-Q4 answered).

## Summary

Remove every way to start a daemon or session outside a Kubernetes pod, in fourteen milestones (M0 to M13) that never delete a K1 or K2 item. Order: (1) a pure-addition phase (M0 to M3) before the constitution amendment #2502 merges: baseline CI measurement, the K2 moves (old paths re-export, nothing deleted), the FR-014 "container-only items are unreachable in a pod" test, the retired-settings-key migration, and the additive half of #2457 (pod-mode e2e beside the shared-pod one); (2) **gate G1**: #2502 merged; (3) removals, smallest blast radius first: chart sidecar mode and shared-pod assumptions (takes over #2459 and #2457), then the daemon start-up failure and the unsupported-config failure (**gate G2**: the migration is released first), client surface, `sandbox/`, `ssh/`, `provision/` + `kube/`, packaging/scripts/CI/release, docs and upgrade note; (4) close-out CI savings measurement. Each milestone is one PR, and `kube-chart`, `kube-e2e`, `local-stack-kind` and `mise run gate` are green on each merge commit (FR-014, SC-002).

## Technical Context

**Language/Version**: Rust (workspace `crates/micold-core`, `micold-daemon`, `micold-e2e`), TypeScript client (`client/`), Helm chart `deploy/helm/micold`, shell in `scripts/`, GitHub Actions `.github/workflows/`.

**Primary Dependencies**: existing only. This feature adds none; it removes those only the removed features used (FR-012: `Cargo.lock` is checked with `cargo tree -i` per dropped feature).

**Storage**: unchanged. The settings file (`settings.rs`) gains a one-time key migration; saved daemon registries keep `Unsupported` entries verbatim (FR-008).

**Testing**: `cargo test` (core and daemon, no cluster), `scripts/tests/*.test.sh` (chart, CI classifier, gate), kind e2e (`kube-e2e` shards, `local-stack-kind`, `kube-chart`), client unit tests plus the `Client API types drift` job.

**Target Platform**: Linux daemons in Kubernetes pods; web client in browsers. `micold-core` stays render-free (A4).

**Project Type**: Rust workspace + web client + Helm chart (a removal across all three).

**Performance Goals**: CI cost falls (SC-004), measured, not assumed.

**Constraints**: the 8 GiB build pod allows one cargo build or clippy at a time (`scripts/build-lock.sh`); no deletion before gate G1; every removal PR lists its paths and states none is in K1 or K2 (FR-001).

**Scale/Scope**: about 14k core source lines, ~17k test lines and ~0.7k packaging lines removed; at least 25,000 Rust lines in total (SC-005).

## Constitution Check

*GATE: passes with one justified deviation (Principle IV) until #2502 merges. Re-checked after design: unchanged.*

- [x] **I. Test-First**: every addition (K2 moves, FR-014 proof test, migration, runtime-variant test, start-up failures) is preceded by a failing test; a removal is preceded by the test that proves the kept behaviour still holds (K2 tests move first). Pure deletions of code covering only a removed runtime need no new test, but FR-005/FR-003 tests are written red before the removal that turns them green.
- [x] **II. Multi-Session**: no per-session state changes. The kind e2e shard with two daemons runs unchanged at every milestone.
- [x] **III. Worktree**: untouched (`worktree*`, `worktree_guard/` are K1).
- [ ] **IV. Local-First Storage**: **deviation until #2502.** The feature removes the loopback local mode and the container sandbox; the kind stack on one machine is the local setup. Justified in Complexity Tracking; the amendment is #2502, not this feature (FR-016). No removal starts before it merges.
- [x] **V. TypeScript + React Native Client, Rust Core**: client surfaces for the removed runtimes go; generated types stay generated (FR-007). Invalid runtime states become unrepresentable: `Kind` has one variant plus `Unsupported`.
- [x] **VI. Linux Daemons, Web Client Reach**: Linux pods stay; wording about local mode is amended in #2502. Client browser coverage unchanged.
- [x] **VII. Documentation First-Class**: M12 rewrites the user guide, README, install docs and ships the upgrade note in the same release (FR-013, FR-015); the docs job gates it.
- [x] **VIII. Reusable UI**: only removes feature-local runtime forms; no new component.

## Requirement map

Test layer: CU core unit (`cargo test -p micold-core`), DT daemon test, SH `scripts/tests/*.test.sh`, E2E kind shard, CL client unit or `Client API types drift`, DOC docs job, MEAS manual measurement.

| Requirement | Where (test layer) |
|---|---|
| FR-001 keep list, per-PR statement (SH `check-removed-paths`) | spec K1/K2, [research.md](research.md) R1 (PR template block and `scripts/` check), every milestone |
| FR-002 K2 moves (CU, moved tests) | M1, [data-model.md](data-model.md) table "K2 destinations" |
| FR-003 start only `kubernetes` (DT) | M6, [contracts/daemon-startup.md](contracts/daemon-startup.md) |
| FR-004 SSH subcommands refused (DT) | M9, contracts/daemon-startup.md |
| FR-005 one runtime variant (CU) | test written in M2 (ignored until M6), contracts/daemon-startup.md |
| FR-006 chart without sidecar (#2459) (SH chart tests, E2E `kube-chart`) | M5, [contracts/chart-values.md](contracts/chart-values.md) |
| FR-019 no shared-pod assumption (#2457) (SH render assertion, E2E pod-mode) | M3 (additive), M5 (removal), contracts/chart-values.md |
| FR-007 client and generated types (CL, CU `client_api_schema`/`client_api_vectors`) | M7, [contracts/client-api-removals.md](contracts/client-api-removals.md) |
| FR-008, SC-007 registry entries kept (CU round trip) | M6 (`Unsupported` round trip test), data-model.md |
| FR-009 test deletions listed (MEAS `--list` diff, PR table) | each removal PR: removed-test table, [research.md](research.md) R7 |
| FR-010, FR-011 CI, packaging, scripts (SH `ci_gate_covers_every_job`, classifier tests) | M8 to M11, [research.md](research.md) R6 |
| FR-012 features and lockfile (CU `cargo tree -i`, gate) | M8 (`sandbox-real-runtime`), M9 (`ssh-real-runtime`), M10 (`kube-fake`) |
| FR-013, FR-015 docs, upgrade note (DOC) | M12 |
| FR-014 behaviour same at every milestone (DT proof test, E2E) | M2 proof test, e2e gate on each milestone |
| FR-016 constitution not edited here (MEAS gate check) | gate G1, [research.md](research.md) R2 |
| FR-017 `host:path` input forms (CU) | M9 (`RemoteLocation`), with a test that a local path containing `:` works (written in M2) |
| FR-018 settings keys (CU migration, DT start-up failure) | M2 migration (addition), M6 support dropped; gate G2 |
| SC-004 CI savings (MEAS) | M0 baseline, M13 after, [research.md](research.md) R6 |

## Milestones

Order is forced by three rules recorded here and copied to `tasks.md`:

1. **Gate G1 (FR-016, A6).** The first non-addition milestone (M4, the first that changes existing tests; M5 is the first removal) MUST NOT start until the constitution amendment #2502 is merged (check `gh issue view 2502` and `git log origin/main` for the amending commit). M0 to M3 are limited to spec, clarify, plan, tasks, measurement and pure additions: new files, new tests, re-exports, a migration that only removes retired keys from files. No code path is deleted or made to fail; a milestone that cannot be shown to be a pure addition waits.
2. **K2 moves before any removal (FR-002, US1).** M1 lands first and removes nothing; each K2 item gets a new home and the old path re-exports it (`pub use`) so the removal milestones delete the old module without touching callers twice. M5 and later touch `kube/`, `sandbox/`, `ssh/`, `provision/` only after M1 is merged.
3. **Migration before failure (FR-018, Q2).** The settings-key migration (M2) merges and is **released** (a release tag that contains it, or the owner's recorded waiver in the ledger) before M6 makes a config with a retired key fail start-up. Gate **G2**.

| ID | Deliverable | Gate | Removes? |
|---|---|---|---|
| M0 | CI baseline: `ci-baseline.md` with three `main` runs (job minutes, runner minutes, shard count). Docs only. | none | no |
| M1 | K2 moves, with tests, old paths re-export. Resolves the `MountSet`/`pathmap::reverse`/`STATE_CONTAINER_DIR` decision (R4). | none | no |
| M2 | Pure additions: explicit `micold-daemon config --migrate` settings-key migration (never automatic before M6), FR-014 pod-unreachable proof test, runtime-variant test (`#[ignore]` with reason until M6), local-path-with-colon test (FR-017), keep-list check script (R1). | none | no |
| M3 | #2457, additive half: pod-mode kind e2e as a second matrix entry beside the shared-pod one; render assertion that no volume is in both pod specs. | none | no |
| **G1** | **#2502 merged.** | | |
| M4 | Rewrite K1 tests that run through a removed runtime so they no longer need it (FR-009), and move every daemon-spawning test to `kind = kubernetes`, still green on the old runtime. Pure test change. | G1, M1, M2 | tests only |
| M5a/M5b | (after M4; M5a flips chart default to `pod`, then a release (G3, default), then M5b) #2459 and #2457, removal half: delete chart sidecar mode (`daemons.mode`, `daemon-<i>` dirs, shared `run` emptyDir, socket-only seed path in `files/seed-catalog.sh`, `e2e_link.rs` shared socket, `test-daemon`), flip the e2e to pod-only. Closes #2459 and #2457 on merge. | G1, M3, M4; M5b also G3 and M5a | chart, e2e |
| **G2** | **M2's migration is released** (or waived by the owner in the ledger). | | |
| M6 | Daemon starts only with `kind = kubernetes` (FR-003); retired settings keys fail start-up (FR-018); `Unsupported` registry entries round-trip (FR-008); FR-005 test un-ignored. | G1, G2, M4 | start-up paths |
| M7 | Client API and web client surfaces (FR-007), generated types and schema. | G1, M4 | client |
| M8 | `sandbox/` (container) and daemon container branches, `sandbox_*` tests, feature `sandbox-real-runtime`, job `sandbox-runtime`, guide page `sandboxed-daemon.md`. | G1, M1, M4, M6, M7 | ~15k lines |
| M9 | `ssh/`, `remote.rs`, `remote_*` tests, subcommands (FR-004), `RemoteLocation` (FR-017), feature `ssh-real-runtime`, job `ssh-remote`, guide pages `remote-daemons.md`, `remote-daemon-tailscale.md`. | G1, M1, M4, M6, M7 | ~8k lines |
| M10 | `provision/` and `kube/` (K3), `kube-fake`. Re-runs the Q1 grep first. | G1, M1, M8, M9 | ~12k lines |
| M11 | `packaging/`, `basic-image.yml`, scripts, mise tasks, jobs `linux-daemons`, release `image`, `image-manifest`, `daemon_runtime` classifier; `mise.sha256` pin moves. | G1, M8 to M10 | CI, scripts |
| M12 | README, site, `docs/SUMMARY.md`, upgrade note and changelog (FR-013, FR-015); each of M5-M9 carries the docs of what it removes (documentation gate). | G1, M5-M7, M11 | docs |
| M13 | Close-out: three `main` runs after, SC-001 to SC-007 verified, ledger and issues. | all | no |

Milestone e2e (Principle I): for M5 to M12 the kind e2e shards are the e2e test; M7 adds a client e2e check. **Open owner decisions** (conservative default holds until answered): G2 needs a real release tag containing M2 (alternative: owner waiver); R8 requires a release between the pod default flip and deleting sidecar mode (alternative: none, as written in research R8).

A CI job is removed in the same PR as its test targets (M8 `sandbox-runtime`, M9 `ssh-remote`, M11 `linux-daemons` and release jobs) so `ci-complete` and `ci_gate_covers_every_job` never name a missing job.

## Project Structure

### Documentation (this feature)

```text
specs/2492-kubernetes-only-runtime/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/ (daemon-startup.md, chart-values.md, client-api-removals.md)
├── ci-baseline.md        # M0, new
└── tasks.md              # next unit
```

### Source Code (touched, by milestone)

```text
crates/micold-core/src/   # new neutral modules (M1): cancel.rs, backoff.rs, link_status.rs, ai_cli_sign_in.rs,
                          # pod_env.rs, kube_settings.rs; Bytes/MilliCpus into daemon_resources.rs
                          # removed M8-M10: sandbox/, ssh/, provision/, kube/
crates/micold-core/tests/ # removed: sandbox_*, daemons_ssh*, daemons_kube.rs, remote tests (listed per PR)
crates/micold-daemon/src/ # removed: remote.rs, container branches (server.rs, supervisor.rs, state.rs); e2e_link.rs reworked (M5)
crates/micold-e2e/        # pod-mode only after M5
deploy/helm/micold/       # values.yaml, values.schema.json, templates/, files/seed-catalog.sh, ci/*.yaml
apps/client/src, packages/protocol  # sandbox and SSH daemon views and shared types (listed in M7 by grep)
packaging/, scripts/, .github/workflows/, mise.toml, docs/, site/
```

**Structure Decision**: no new crate. New neutral modules are single small files in `micold-core`; the Rust workspace shape is unchanged.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Principle IV: the feature removes the loopback local mode the principle names | Owner decision: Kubernetes is the only runtime; the kind stack is the single-machine setup | Keeping local mode contradicts the issue; amending the constitution inside this feature is barred by FR-016, so the amendment is #2502 and gate G1 holds all removals until it merges |
| Two gates (G1, G2) serialise the removals | A removal before the amendment breaks the constitution; failing start-up before the migration ships strands existing configs | Running M5-M12 in parallel with the amendment saves wall time but risks merging a removal the constitution forbids |
