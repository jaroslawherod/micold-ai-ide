# Tasks: Kubernetes is the only runtime (#2492)

**Input**: spec.md, plan.md, research.md (R1-R10), data-model.md, contracts/, quickstart.md.
**Tests**: mandatory (Principle I): each test task precedes the code it covers; a pure deletion of code that covers only a removed runtime needs no new test, but its removed-test table (FR-009, R7) does.
**Format**: `[ID] [P?] [Story] description with path`. `[P]` = disjoint files. Stories: US1 keep list proven, US2 nothing starts outside a pod, US3 CI cheaper, US4 docs, US5 failing clearly.

## Rules copied from the plan

1. **Gate G1**: no task from M4 on starts until #2502 is merged (`gh issue view 2502 --json state -q .state` is `CLOSED` and the amended Principle IV is on `origin/main`). M0-M3 are pure additions (new files, tests, re-exports).
2. **K2 moves first**: M1 merges before any of M5-M11; old paths re-export, nothing is deleted.
3. **Gate G2**: M6 starts only when M2's `config --migrate` is in a **release tag**. **Waived by the owner** (2026-12-25, ledger decision 7): no release tag is needed; old config files are migrated by hand with `micold-daemon config --migrate`.
4. **Settled by the owner (R8)**: the plan's earlier assumption was plan assumes no release is needed between flipping the pod default and deleting sidecar mode (M5). The owner chose: a release is required between the two, so M5 is two milestones: M5a flips the chart default to `pod`, gate G3 (a release tag containing M5a, recorded in the ledger) follows, then M5b deletes sidecar mode. If the owner waives it, M5a and M5b merge into one PR.
5. Every removal PR lists removed paths, runs `scripts/check-removed-paths.sh` (from M2), states none is in K1/K2, and carries its removed-test table. `kube-chart`, `kube-e2e`, `local-stack-kind` green on each merge (SC-002). A removal PR that changes no user-visible behaviour uses a `refactor`/`chore` title or the `docs-not-needed` label; the user-guide gate fires on `feat`.
6. **Docs travel with the milestone (Constitution documentation gate, same PR)**: M5b, M6, M7, M8, M9 each carry the doc edits for what they remove; M12 keeps the README, site, `docs/SUMMARY.md` and the upgrade note. **Milestone e2e (Principle I)**: for M5a-M12 the kind e2e shards (`kube-e2e`, `local-stack-kind`, `kube-chart`) are the milestone's e2e test; M7 adds a client e2e check (`mise run client-e2e`). Deletion milestones are not split by the 800-line rule: splitting would leave dead code on `main`; each is split into the task groups below instead.
7. One cargo build or clippy at a time (`scripts/build-lock.sh`).

## Phase M0: CI baseline

- [x] T001 [US3] Write `specs/2492-kubernetes-only-runtime/ci-baseline.md` with three successful `main` runs that contain a Rust change: per-job minutes, runner minutes (arm separate), longest-pole job, shard count, via the `gh run` commands of research R6.
- [x] T002 [US3] Record the method and the median in the same file, and the SC-005 line count baseline (`git ls-files 'crates/*.rs' | xargs cat | wc -l`) and the `cargo test -- --list` counts per kept crate (SC-003 baseline).

## Phase M1: K2 moves (US1)

- [x] T003 [US1] Grep every caller of `MountSet`, `pathmap::reverse`, `STATE_CONTAINER_DIR`, `AiCliSelection`, `ImageRef`, `basic_image`, `CONTAINER_DATA_DIR` (R3, R4) and write the verdict table in the PR body and `research.md` R4 note.
- [x] T004 [US1] Test in `crates/micold-core/tests/` pinning that a pod config yields the identity path map (before call sites change, R4).
- [x] T004a [US1] Declare every new module in `crates/micold-core/src/lib.rs` (`ai_cli_sign_in`, `pod_env`, `kube_settings`, `link_status`, `backoff`, `cancel`) as empty modules; T005-T011 then fill them.
- [x] T005 [US1] Move tests with `Bytes`, `MilliCpus`, `DEFAULT_MEMORY`, `DEFAULT_MILLI_CPUS` to `crates/micold-core/src/daemon_resources.rs`; old `sandbox` path `pub use`.
- [x] T006 [US1] New `crates/micold-core/src/ai_cli_sign_in.rs`: `SecretsBase`, `relink_ai_cli_sign_ins`, `ai_cli_sign_in_links`, `CredentialLayout`, with tests; old path re-exports.
- [x] T007 [US1] New `crates/micold-core/src/pod_env.rs`: `sign_in_dir`, `POD_ENV`, with tests; `micold-daemon` `git_credential.rs` and old `kube::credentials` use/re-export it.
- [x] T008 [US1] New `crates/micold-core/src/kube_settings.rs`: `KubeSettings`; `daemons.rs` uses it; old path re-exports.
- [x] T009 [US1] New `crates/micold-core/src/link_status.rs`: `LinkStatusReport`, `STATUS_FILE`, `STATUS_VERSION`; `runtime_status.rs`, `orchestrator_link/mod.rs` use it.
- [x] T010 [US1] New `crates/micold-core/src/backoff.rs`: `Backoff`, `MAX_DELAY`; `orchestrator/dial.rs` uses it.
- [x] T011 [US1] New `crates/micold-core/src/cancel.rs`: `CancelToken`; `repo_clone.rs` uses it.
- [x] T012 [US1] Apply the T003 verdict: move `CONTAINER_DATA_DIR` beside `crates/micold-daemon/src/supervisor.rs` (or record it K2b), and any caller-bound item to its new home.
- [x] T013 [US1] `mise run check`, targeted tests of every moved item; confirm `git diff --stat` deletes no file (M1 removes nothing).

## Phase M2: Pure additions (US1, US5)

- [x] T014 [US1] Test `scripts/tests/check-removed-paths.test.sh` (R1): hit and no-hit cases, then `scripts/check-removed-paths.sh <module>...`.
- [x] T015 [US1] Tests in `crates/micold-daemon/tests/` FR-014 proof (R5), one test per item, each using the chart's rendered env (`scripts/chart-check.sh` render, not retyped): (a) `set_in_sandbox` false, (b) `offered_clis()` None, (c) `align_container_home` not called, (d) no setup turn, (e) `STATE_CONTAINER_DIR` not the pod data dir; (f) a case with non-empty `image` and `daemon.home`. T041 cites them in its removed-path statement.
- [x] T016 [US2] Test in `crates/micold-core/` enumerating runtime variants through one function, asserting exactly `[Kubernetes]` (+`Unsupported`); `#[ignore = "until M6 reduces Kind and DaemonRuntime"]`.
- [x] T017 [US1] Test that a local project path containing `:` works (FR-017), in the crate owning `project.rs`.
- [x] T018 [US5] Tests in `crates/micold-core/src/settings.rs` for `migrate_retired_settings(&Path)`: removes `sandbox`, `container_name`, image namespace; writes `.bak` once; idempotent; keeps registry entries (R10).
- [x] T018a [US5] Test in `crates/micold-daemon/tests/` running the binary: `config --migrate --dry-run` leaves the file unchanged and reports keys; `config --migrate` rewrites it, writes `.bak`, reports keys; exit codes; second run is a no-op.
- [x] T019 [US5] Implement `migrate_retired_settings` and the explicit `micold-daemon config --migrate [--dry-run]` subcommand in `crates/micold-daemon/src/main.rs`; never run automatically.
- [x] T020 [US1] Implement T015 support if needed and the `check-removed-paths.sh` script (R1); add the PR-template block listing removed paths and "none in K1 or K2".
- [x] T021 [US5] User guide: document `micold-daemon config --migrate` in `docs/user-guide/daemon-configuration.md`.

## Phase M3: #2457 additive half (US2)

- [x] T022 [US2] Test in `scripts/tests/chart-daemon-pods.test.sh`: no volume name appears in both the orchestrator and a daemon pod spec (FR-019); expected red against the shared-pod values, so it is added with the pod-mode values file only.
- [x] T023 [US2] Add a pod-mode matrix entry beside the shared-pod one in the kind e2e (`scripts/e2e-kind.sh`, `.github/workflows/ci.yml` `kube-e2e`), values under `deploy/helm/micold/ci/`.
- [x] T024 [US2] Verify `status_relay.rs` posting to `127.0.0.1` within the daemon's own pod; add a test or note.

## Gate G1: #2502 merged (record in ledger)

## Phase M4: K1 tests off the removed runtime (US2)

- [X] T025a [US2] Test-first helper: one shared helper that gives every daemon-spawning test, `crates/micold-e2e`, and the orchestrator test stores that use `Kind::Host` a `--config` file with `kind = "kubernetes"` (config_load.rs today treats no config as a host process, so M6 would break them); convert all ~36 spawning test files; record before/after `--list` counts. Excepted, decided in M6 with FR-003 (T032): the idle-race test (a 150 ms window; the file takes whole seconds) and the fatal-start logging test (forces the fatal start through `MICOLD_LISTEN_ADDR`, which a kubernetes daemon does not bind). Paths: the M4 drift record. [A1] [U1] [U2] [U3]

- [X] T025 [US2] List K1 tests that run through sandbox, SSH or provision (`grep` for `sandbox_real`, `ssh_real`, container fixtures) and save `--list` per crate (R7). [U4]
- [X] T026 [US2] Rewrite each so it runs without the removed runtime, still green on the old runtime; no test deleted (FR-009). [U4]
- [X] T027 [US2] Record before/after K1 test counts in the PR.

## Phase M5a: flip the chart default to pod (US2)

- [x] T028c [US2] Test first in `scripts/tests/chart-local.test.sh`: default render has no sidecar daemons and `daemons.mode` defaults to `pod` (values.yaml:222 is `sidecar` today).
- [x] T028d [US2] Flip `daemons.mode` default to `pod` in `deploy/helm/micold/values.yaml` and `values.schema.json`, and the kind e2e values; note it in the upgrade-note draft.

## Gate G3: a release tag containing M5a (default; owner may waive, R8)

## Phase M5b: #2459 and #2457 removal half (US2)

Done by issue #2838 (PR #2853), outside this run.

- [x] T028 [US2] Chart tests first: `helm lint`/`template` fail with `daemons.mode was removed; pods are the only runtime` (contracts/chart-values.md) in `scripts/tests/chart-*.test.sh`.
- [x] T028a [US2] Docs: remove sidecar-mode text from `docs/user-guide/kubernetes-daemons.md` and chart README in the same PR.
- [x] T029 [US2] Delete sidecar mode: `daemons.mode` in `deploy/helm/micold/values.yaml` and `values.schema.json`, the `range` in `templates/deployment.yaml`, shared `run` emptyDir, `daemon-<i>` dirs, socket-only branch of `files/seed-catalog.sh`, `test-daemon`.
- [x] T030 [US2] Rework `crates/micold-daemon/src/e2e_link.rs` and `crates/micold-e2e` to pod-only; drop the shared-pod e2e matrix entry and `hostData`.
- [x] T031 [US2] `scripts/chart-check.sh` and `scripts/tests/chart-*.test.sh` for every `ci/*.yaml`; removed-path and removed-test tables in the PR; note R8 decision outcome; closes #2459 and #2457 on merge.

## Gate G2: M2's migration released (or owner waiver; default release tag)

## Phase M6: Start only as kubernetes (US2, US5)

- [x] T033a [US5] Gate G2 evidence first: record in the ledger the release tag containing M2 (or the owner's waiver). Waived: ledger decision 7.
- [x] T032 [US2] Tests in `crates/micold-daemon/tests/` (contracts/daemon-startup.md): other or missing `kind` exits 2 before bind with the message; retired settings key exits 2 naming key and `config --migrate`.
- [x] T033 [US5] Test: registry with `Host`, `Container`, `Ssh` entries loads as `Unsupported`, none started, saved bytes equal input (FR-008, SC-007).
- [x] T034 [US2] Reduce `daemon_config::Kind` to `Kubernetes`; start-up failure in `crates/micold-daemon/src/platform/cli.rs` (was `crates/micold-daemon/src/main.rs`); `daemons.rs` `DaemonRuntime` to `Kubernetes` + `Unsupported { original }`.
- [x] T035 [US5] Drop the read path of retired settings keys in `settings.rs`; `image` on a pod config follows R5.
- [x] T034a [US2] Un-ignore the T016 runtime-variant test (FR-005); it passes once `Kind` and `DaemonRuntime` are reduced.
- [x] T036 [US5] User guide: failure message and the migration steps in `docs/user-guide/daemon-configuration.md`.

## Phase M7: Client surface (US2)

- [X] T037 [US2] List exact messages and client files by `grep -rn` (`sandbox`, `Ssh`, `Container`, `remote_host`, `image`) over client_api, orchestrator, `apps/client/src`, `packages/protocol` (contracts/client-api-removals.md); put it in the PR.
- [X] T038 [US2] Update `client_api_schema` and `client_api_vectors` tests, client unit tests, to the reduced API (red first).
- [X] T039 [US2] Remove the messages, generated types, JSON Schema and the web client views and forms; no K1 message removed; `Client API types drift` green.
- [X] T039a [US2] Client e2e check (`mise run client-e2e`) for the reduced daemon views; update any client doc page.

## Phase M8: `sandbox/` (US2, US3)

- [x] T040 [US2] Run `check-removed-paths.sh crates/micold-core/src/sandbox`; save `--list`; removed-test table with a K1 test recount against T002.
- [x] T041a [US2] Core source: delete `crates/micold-core/src/sandbox/`, `MountSet`/`pathmap` with `link/` and `path_insert/` call sites to identity (R4), `STATE_CONTAINER_DIR` (cite T015 tests).
- [x] T041b [US2] Core tests: delete `sandbox_*` and `toolchain_path` tests (removed-test table, K1 recount).
- [x] T041c [US2] Daemon: delete container branches of `server.rs`, `supervisor.rs`, `state.rs`, `align_container_home`, setup turn, and `sandbox_real_*` tests.
- [x] T041d [US4] Delete `docs/user-guide/sandboxed-daemon.md` and fix its links in `docs/SUMMARY.md` and other pages.
- [x] T042a [US3] Docs: remove `sandbox-runtime` from `docs/development/ci-pipeline.md`; `mise run image`/`test-sandbox` from `CLAUDE.md` and `.specify/memory/tdd-profile.md`. (Deferred to T050b with the image.) Also the feature `sandbox-real-runtime`, the jobs `real-runtime-build` and `sandbox-runtime` with their `ci-complete` entries, and their mentions in `docs/development/ci-pipeline.md`, `CLAUDE.md` and `.specify/memory/tdd-profile.md` (from T042, T042a).
- [x] T042 [US3] Remove feature `sandbox-real-runtime`, job `sandbox-runtime` from `.github/workflows/ci.yml`, `ci-complete` and `ci_gate_covers_every_job` entries; `cargo tree -i` shows lockfile loses its dependencies. (Deferred to T050b: since #2998 the feature and job only check the published basic image.)

## Phase M9: `ssh/` (US2, US3)

- [x] T043 [US2] Test: subcommands `remote bridge`, `status`, `stop`, `prune`, `prepare-link`, `hold-link` exit 2 with usage and are absent from `--help` (FR-004), red first.
- [x] T044a [US2] Core source: delete `crates/micold-core/src/ssh/`, `RemoteLocation` and `host:path` handling (FR-017; T017 stays green).
- [x] T044b [US2] Daemon: delete `remote.rs`, the SSH half of `runtime_status.rs`, and the subcommands.
- [x] T044c [US2] Tests: delete `remote_*`, `ssh_real*`, `daemons_ssh*` (removed-test table, K1 recount against T002).
- [x] T044d [US4] Delete `docs/user-guide/remote-daemons.md` and `remote-daemon-tailscale.md`; fix links.
- [x] T045a [US3] Docs: remove `ssh-remote` and `test-ssh` from `docs/development/ci-pipeline.md`, `CLAUDE.md`, `.specify/memory/tdd-profile.md`. (Already gone.)
- [x] T045 [US3] Remove feature `ssh-real-runtime`, job `ssh-remote`, matching `ci-complete` entries. (Already gone: #2826, #2998.)

## Phase M10: `provision/` and `kube/` (US2)

- [x] T046 [US2] Re-run the Q1 grep for callers of `crate::kube` and `crate::provision`; record in the PR.
- [x] T047a [US2] Delete `crates/micold-core/src/provision/` (K2 moved in M1).
- [x] T047b [US2] Delete `crates/micold-core/src/kube/`, `tests/daemons_kube.rs`, feature `kube-fake` (removed-test table, K1 recount against T002). (`tests/daemons_kube.rs` kept: it covers the persisted `KubeSettings` entry; see drift-M8.md.)
- [x] T048 [US2] Run T016 and the SC-001 grep; FR-005 still passes.

## Phase M11: Packaging, scripts, CI, release (US3)

- [X] T049 [US3] Update tests first: `scripts/tests/classify-change.test.sh`, `ci-plan.sh` tests and `ci_gate_covers_every_job` for the new job list.
- [X] T050a [US3] Remove `packaging/sandbox/`, `packaging/basic/`, `.github/workflows/basic-image.yml`. (`packaging/sandbox/` kept: it is the published daemon image; see the M11 drift record.)
- [X] T050b [US3] Remove scripts `basic-image-hash.sh`, `check-guide-own-image.sh`, `remote-daemon-bundle.sh`, `remote-daemon-tailscale-setup.sh` and their `scripts/tests/`, and `mise.toml` tasks `image`, `test-sandbox`, `test-ssh`, cross-build task. (`check-guide-own-image.sh` and its test kept, with the example they check; see the M11 drift record.)
- [X] T051a [US3] Docs: remove `linux-daemons`, release `image` jobs from `docs/development/ci-pipeline.md` and other developer docs.
- [X] T051 [US3] Remove jobs `linux-daemons`, release `image`, `image-manifest`, the `daemon_runtime` classifier output; move the `mise.sha256` pin read by `Dockerfile.orchestrator`. (Release jobs `image` and `image-manifest` kept: they publish the daemon image; see the M11 drift record.)

## Phase M12: Docs (US4)

- [x] T052 [US4] Confirm the three deleted guide pages (T041d, T044d) leave no link in `docs/`, README or the site.
- [x] T053 [P] [US4] Rewrite `docs/daemon.md`, `README.md`, `docs/install.md`, `docs/SUMMARY.md`, the site, and finish `docs/user-guide/kubernetes-daemons.md` and `daemon-configuration.md`; one file per sub-step.
- [x] T054 [US4] Upgrade note (changelog entry and user-guide section) naming each removed runtime, what an existing install sees, the replacement, the `daemons.mode: sidecar` move (R8), and the step to run `micold-daemon config --migrate` before upgrading to the release that carries M6 (FR-015, FR-018). (Corrected order: migrate after upgrading, not before. The changelog entry is a commit override in the PR body; see the M11 drift record.)
- [x] T055 [US4] Check SC-006 grep (also over `CLAUDE.md`, `docs/development/`, `.specify/memory/`) and the docs job.

## Phase M13: Close-out measurement (US3)

- [ ] T056 [US3] Three `main` runs after M11, same table as T001 appended to `ci-baseline.md`; SC-004 (3 fewer jobs, longest pole and total minutes fall).
- [ ] T057 SC-001 to SC-007 verification table, SC-003 counts vs T002, SC-005 line count; ledger and issues (#2459, #2457 confirmed closed). Executed by the close unit in the close PR (no code).

## Dependencies

M0 none; M1 none; M2 after M1; M3 none; G1 before M4-M12; M4 after M1, M2, G1; M5a after M3, M4; G3 after M5a; M5b after G3; M6 after M4, G2; M7 after M4, G1; M8 after M1, M4, M6, M7; M9 after M1, M4, M6, M7; M10 after M8, M9; M11 after M8-M10; M12 after M5b, M6, M7, M11; M13 after M5b, M6, M7, M11, M12.

**Blocking release tasks (owner decisions settled)**: (1) a release tag containing M2 (G2): waived, ledger decision 7; (2) a release tag containing M5a (G3).

## Implementation Strategy

MVP = M1 (K2 moves, nothing deleted). Then M2/M3, wait for G1, then removals smallest blast radius first. One PR per milestone.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M0 — CI baseline

- **Tasks**: T001–T002
- **Deliverable**: `specs/2492-kubernetes-only-runtime/ci-baseline.md` holds the before-measurements for job minutes, runner minutes, shard count, line count and test counts.
- **Satisfies**: SC-004 (baseline), SC-003 (baseline)
- **Verify**: read `ci-baseline.md`; three run ids resolve with `gh run view <id>`
- **Depends on**: —
- **Tier**: docs

### M1 — K2 moves 🎯 MVP

- **Tasks**: T003–T013 (T004a)
- **Deliverable**: every K2 item lives in a neutral module with its tests, old paths re-export, nothing deleted.
- **Satisfies**: US1 acceptance scenarios 1–2; FR-001, FR-002
- **Verify**: `mise run check` and `scripts/build-lock.sh cargo test -p micold-core` for the moved items; `git diff --stat origin/main...HEAD` shows no deleted file
- **Depends on**: —
- **Tier**: full

### M2 — Pure additions: migration, proofs, keep-list check

- **Tasks**: T014–T021 (T018a)
- **Deliverable**: `micold-daemon config --migrate` works, the pod-unreachable proof test, runtime-variant test (ignored), `:` path test, `scripts/check-removed-paths.sh` exist.
- **Satisfies**: US1 scenario 2; US5 scenario 2; FR-001, FR-014, FR-017, FR-018 (migration half)
- **Verify**: `scripts/tests/check-removed-paths.test.sh`; targeted `cargo test` of the new tests; `micold-daemon config --migrate --dry-run` on a fixture
- **Depends on**: M1
- **Tier**: full

### M3 — Pod-mode e2e beside shared-pod (#2457 additive)

- **Tasks**: T022–T024
- **Deliverable**: `kube-e2e` runs a pod-mode entry and the chart render test proves no volume is in both pod specs.
- **Satisfies**: FR-019 (additive), FR-014
- **Verify**: `scripts/tests/chart-daemon-pods.test.sh`; CI `kube-e2e` pod-mode entry green
- **Depends on**: —
- **Tier**: full

### M4 — K1 tests rewritten off the removed runtime (after G1)

- **Tasks**: T025a, T025–T027
- **Deliverable**: no K1 test needs sandbox, SSH or provision, test counts unchanged.
- **Satisfies**: FR-009, SC-003
- **Verify**: before/after `cargo test -- --list` counts in the PR; CI green
- **Depends on**: M1, M2, G1 (#2502 merged)
- **Tier**: full

### M5a — Chart default flips to pod

- **Tasks**: T028c–T028d
- **Deliverable**: `helm template` with default values renders pod-mode daemons; sidecar still selectable.
- **Satisfies**: FR-006 (first half), FR-019
- **Verify**: `scripts/tests/chart-local.test.sh`; CI `kube-chart`, `kube-e2e`
- **Depends on**: M3, M4, G1
- **Tier**: light

### M5b — Remove chart sidecar mode (#2459, #2457)

- **Tasks**: T028, T028a, T029–T031 (not T028c, T028d: those are M5a)
- **Deliverable**: the chart has no `daemons.mode`; e2e runs pod-only; #2459 and #2457 close.
- **Satisfies**: US2 scenario 2; FR-006, FR-019
- **Verify**: `scripts/chart-check.sh`, `scripts/tests/chart-*.test.sh`; CI `kube-chart`, `kube-e2e`
- **Depends on**: M5a, G3 (release containing M5a, or owner waiver), G1
- **Tier**: full

### M6 — Daemon starts only as kubernetes

- **Tasks**: T032–T036 (T033a, T034a)
- **Deliverable**: any other kind or a retired key exits 2 with a named message; unsupported registry entries round-trip.
- **Satisfies**: US2 scenario 1; US5 scenarios 1–2; FR-003, FR-005, FR-008, FR-018, SC-007
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-daemon --test main config_load`; registry round-trip `scripts/dev/build-lock.sh cargo test -p micold-core --test main runtime_variants`
- **Depends on**: M2, M4, G1, G2 (migration released)
- **Tier**: full

### M7 — Client surface

- **Tasks**: T037–T039 (T039a)
- **Deliverable**: client API and web client expose no sandbox, container/SSH daemon, image or remote-host entry; `Client API types drift` green.
- **Satisfies**: US2 scenario 3; FR-007
- **Verify**: `client_api_schema`, `client_api_vectors` tests; client unit tests; CI drift job
- **Depends on**: M4, G1
- **Tier**: full

### M8 — Remove `sandbox/`

- **Tasks**: T040–T042 (T041a–T041d, T042a)
- **Deliverable**: container runtime code, tests, feature and CI job gone; lockfile lost its dependencies.
- **Satisfies**: US2; US3 scenario 1; FR-005 (part), FR-009, FR-012, FR-010
- **Verify**: `scripts/check-removed-paths.sh crates/micold-core/src/sandbox`; `mise run check`; CI green
- **Depends on**: M1, M4, M6, M7, G1
- **Tier**: full

### M9 — Remove `ssh/`

- **Tasks**: T043–T045 (T044a–T044d, T045a)
- **Deliverable**: SSH code, subcommands, `host:path` input, tests, feature and job gone; `:` local path still works.
- **Satisfies**: US2; FR-004, FR-017, FR-012, FR-010
- **Verify**: subcommand refusal test; T017 test; CI green
- **Depends on**: M1, M4, M6, M7, G1
- **Tier**: full

### M10 — Remove `provision/` and `kube/`

- **Tasks**: T046–T048 (T047a–T047b)
- **Deliverable**: `provision/` and `kube/` gone; the FR-005 runtime-variant test (un-ignored in M6) still passes.
- **Satisfies**: US2 scenario 1; FR-005, FR-012
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core runtime_variants`; `scripts/check-removed-paths.sh` on both modules
- **Depends on**: M8, M9
- **Tier**: full

### M11 — Packaging, scripts, CI and release

- **Tasks**: T049–T051 (T050a–T050b, T051a)
- **Deliverable**: removed jobs, workflow, packaging, scripts and mise tasks; classifier and `ci-complete` agree.
- **Satisfies**: US3 scenarios 1–2; FR-010, FR-011
- **Verify**: `bash scripts/tests/classify-change.test.sh`; `ci_gate_covers_every_job` test; CI green
- **Depends on**: M8, M9, M10
- **Tier**: full

### M12 — Docs and upgrade note

- **Tasks**: T052–T055
- **Deliverable**: docs, README and site describe Kubernetes as the only runtime; upgrade note shipped.
- **Satisfies**: US4 scenarios 1–2; FR-013, FR-015, SC-006 (guide deletions land in M8, M9)
- **Verify**: docs job green; SC-006 grep finds nothing
- **Depends on**: M5b, M6, M7, M11, G1
- **Tier**: docs

### M13 — Close-out measurement

- **Tasks**: T056–T057
- **Deliverable**: `ci-baseline.md` has the after-table; SC-001 to SC-007 verified. No code, so the close unit does it in the close PR.
- **Satisfies**: SC-001 to SC-007
- **Verify**: read the table; `gh run view` ids resolve
- **Depends on**: M5b, M6, M7, M11, M12
- **Tier**: docs
