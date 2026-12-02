# Tasks: Persistent local kind stack with the web client

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the task it covers and must fail
first. Offline tests: `bash scripts/tests/<name>.test.sh`; chart: `scripts/chart-check.sh`. Live
kind runs (`scripts/local-stack-kind-live.sh`) run only in CI's `local-stack-kind` job.

## Phase 1: Setup

- [x] T001 Add `hostData.path: ""` with its comment to `deploy/helm/micold/values.yaml` and a string property (empty or `^/`) to `deploy/helm/micold/values.schema.json` (contracts/chart-values.md)

## Phase 2: Foundational (chart and seed; blocks every story)

- [x] T002 [P] Test in `scripts/tests/chart-local.test.sh`: with `hostData.path` empty, `helm template` of `ci/default.yaml` and `ci/local.yaml` (minus the value) renders the same manifests as before (FR-011); with `hostData.path=/var/micold-local`, Postgres `data` is `hostPath /var/micold-local/postgres type: Directory` with no `volumeClaimTemplates`, orchestrator `data` is `.../orchestrator`, `daemon-<i>` is `.../daemon-<i>`, and no `<fullname>-data` PVC renders (FR-003, FR-004)
- [x] T003 Add a `micold.hostData` helper to `deploy/helm/micold/templates/_helpers.tpl` and use it for the `data` volumes in `templates/postgres.yaml` (no `volumeClaimTemplates` when set) and `templates/deployment.yaml` (orchestrator and `daemon-<i>`); `micold.persistent` is false when `hostData.path` is set, so `templates/pvc.yaml` renders no PVC, unchanged; T002 passes (plan Design 5)
- [x] T004 Set `hostData.path: /var/micold-local` in `deploy/helm/micold/ci/local.yaml` and drop its `state.persistence`; `scripts/chart-check.sh` passes
- [x] T005 Test in `scripts/tests/local-stack.test.sh` (seed-catalog case): an existing `daemon/projects.json` is left unchanged, a missing one is written, `daemon.toml` is regenerated each run
- [x] T006 Make `deploy/helm/micold/files/seed-catalog.sh` write `projects.json` only when absent so T005 passes (plan Design 6)

## Phase 3: User Story 1 - Work survives stopping and rerunning (P1) 🎯 MVP

**Independent test**: quickstart steps 1-2, 4, 7, 8.

- [x] T007 [US1] Tests in `scripts/tests/local-stack-kind.test.sh`: data dir resolved from `MICOLD_LOCAL_DATA_DIR` (default XDG path), canonicalised, `postgres`/`orchestrator`/`daemon-0` created; unwritable dir exits 1 with `data directory <dir> is not writable` before any `kind` call (FR-005, FR-013)
- [x] T008 [US1] Tests in `scripts/tests/local-stack-kind.test.sh`: generated kind config holds the extraMount of the data dir at `/var/micold-local` with `selinuxRelabel: true`; helm gets `hostData.path=/var/micold-local` (FR-003, FR-004)
- [x] T009 [US1] Tests in `scripts/tests/local-stack-kind.test.sh`: on TERM the cluster is kept and the `kept cluster micold-local ...` message printed; `MICOLD_LOCAL_EPHEMERAL=1` deletes it; `MICOLD_LOCAL_KEEP` is ignored; a reused cluster gets the new images (FR-001, FR-002, FR-007)
- [x] T010 [US1] Tests in `scripts/tests/local-stack-kind.test.sh`: the lock `${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock` is taken first; a second run while it is held exits 1 with `another local-stack is running; stop it first`, makes no tool call and writes nothing (no data dir created); two runs with different `MICOLD_LOCAL_DATA_DIR` exclude each other; a run after the holder is killed proceeds; a run proceeds after the script exits while a port-forward child is still alive (children start with `9>&-`) (FR-014)
- [x] T011 [US1] Tests in `scripts/tests/local-stack-kind.test.sh`: a reused cluster whose node `inspect` lacks the mount, or mounts a different source, exits 1 with the `no data mount` message (FR-009)
- [x] T012 [US1] Add the `__MICOLD_LOCAL_DATA_DIR__` extraMount (`selinuxRelabel: true`) to `deploy/kind/local.yaml`
- [x] T013 [US1] In `scripts/local-stack-kind.sh`: data dir resolution, modes and writability probe (Design 1), `flock -n` lock on fd 9 at the fixed path, taken first, background children with `9>&-` (Design 2), temp kind config from the placeholder, keep-by-default exit trap with `MICOLD_LOCAL_EPHEMERAL` (Design 3), mount check on reuse (Design 4), `hostData.path` to helm; header comments and the startup hint updated; T007-T011 pass
- [x] T014 [US1] Extend `scripts/local-stack-kind-live.sh`: drop `MICOLD_LOCAL_KEEP`, create a session, stop, rerun, assert the session is still listed (SC-001)
- [x] T015 [US1] Update `docs/user-guide/web-client.md`: keep-by-default, data dir and `MICOLD_LOCAL_DATA_DIR`, `MICOLD_LOCAL_EPHEMERAL`, `MICOLD_LOCAL_KEEP` ignored, the `kind delete cluster` interim way to remove it (FR-012); update the `local-stack` description in `mise.toml`

## Phase 4: User Story 2 - Survives cluster recreation and reboot (P2)

**Independent test**: quickstart step 3.

- [x] T016 [US2] Tests in `scripts/tests/local-stack-kind.test.sh`: existing cluster with a stopped node container runs `$RT start micold-local-control-plane` and `kubectl wait node --for=condition=Ready --timeout=120s`; a failed wait exits 1 naming `mise run local-stack-down` and keeps data; a missing cluster with an existing data dir is created with the same mount and data untouched (FR-008)
- [x] T017 [US2] Implement the stopped-node restart in `scripts/local-stack-kind.sh` (Design 3) so T016 passes
- [x] T018 [US2] Extend `scripts/local-stack-kind-live.sh`: `kind delete cluster --name micold-local`, rerun, assert the session is listed (SC-002)
- [x] T019 [US2] Add the reboot/recreation behaviour to `docs/user-guide/web-client.md`

## Phase 5: User Story 3 - Reset on purpose (P2)

**Independent test**: quickstart steps 5-6.

- [ ] T020 [US3] Tests in `scripts/tests/local-stack-kind.test.sh`: `down` and `reset` take the lock and exit 0 with the data dir absent; `down` deletes the cluster, keeps the data, exits 0 with no cluster; `reset` deletes cluster and data, prints `removed <dir>` / `nothing to remove at <dir>`, exits 0 when absent; reset runs the container `rm -rf` when the host `rm` of container-written files fails; reset refuses `/`, `$HOME` and a path with an empty last component; a held lock refuses both (FR-006, FR-010, FR-015)
- [ ] T021 [US3] Test in `scripts/tests/local-stack.test.sh`: `scripts/local-stack.sh down|reset` passes the subcommand to `local-stack-kind.sh`
- [ ] T022 [US3] Implement `down` and `reset` subcommands in `scripts/local-stack-kind.sh` (Design 7) and the pass-through in `scripts/local-stack.sh`; T020-T021 pass
- [ ] T023 [US3] Add `local-stack-down` and `local-stack-reset` tasks to `mise.toml`; point the kept-cluster message and the FR-009 message at them
- [ ] T024 [US3] Document down/reset in `docs/user-guide/web-client.md`, replacing the interim `kind delete cluster` text

## Phase 6: User Story 4 - Documented how-to (P3) and Polish

- [ ] T025 [US4] Check `docs/user-guide/web-client.md` covers start, URLs, persistence location, reset/teardown, opt-out, data-dir variable and the process-mode alternative in one page (FR-012, SC-005); fix `docs/development/kube-e2e.md` if it names `MICOLD_LOCAL_KEEP`
- [ ] T026 Run quickstart offline checks; record live-step results from CI's `local-stack-kind` job (SC-003 timing)

## Dependencies

Setup → Foundational → US1 → US2 → US3 → US4/Polish. US2 and US3 both touch `scripts/local-stack-kind.sh`, so run them in order.

## Implementation Strategy

MVP is US1 (M1). Each later story ships on its own; the user guide is updated in the same milestone as its behaviour.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — State persists across stop and rerun 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: `mise run local-stack` keeps the cluster at exit and stores Postgres, orchestrator and daemon data under `MICOLD_LOCAL_DATA_DIR`, so a rerun shows the same sessions; a second concurrent run is refused.
- **Satisfies**: US1 acceptance scenarios 1–3; FR-001–FR-005, FR-007, FR-009, FR-011, FR-013, FR-014; US3 scenario 3 (FR-002)
- **Verify**: `bash scripts/tests/local-stack-kind.test.sh`, `bash scripts/tests/chart-local.test.sh`, `bash scripts/tests/local-stack.test.sh`, `scripts/chart-check.sh`; CI `local-stack-kind` job (stop/rerun)
- **Depends on**: —
- **Tier**: full

Not split although over 10 tasks: chart, seed and script changes are each needed for any observable persistence; the diff stays well under 800 lines.

### M2 — Survives cluster recreation and reboot

- **Tasks**: T016–T019
- **Deliverable**: a stopped kind node is restarted and a deleted cluster is recreated with the previous state from the host directory.
- **Satisfies**: US2 acceptance scenarios 1–2; FR-008
- **Verify**: `bash scripts/tests/local-stack-kind.test.sh`; CI `local-stack-kind` job (delete/rerun)
- **Depends on**: M1
- **Tier**: full

### M3 — Down and reset commands, docs complete

- **Tasks**: T020–T026
- **Deliverable**: `mise run local-stack-down` removes the cluster and keeps data; `mise run local-stack-reset` removes both without sudo, idempotently.
- **Satisfies**: US3 acceptance scenarios 1–2; US4 scenario 1; FR-006, FR-010, FR-012, FR-015
- **Verify**: `bash scripts/tests/local-stack-kind.test.sh`, `bash scripts/tests/local-stack.test.sh`
- **Depends on**: M1, M2
- **Tier**: full
