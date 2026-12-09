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

- [x] T020 [US3] Tests in `scripts/tests/local-stack-kind.test.sh`: `down` and `reset` take the lock and exit 0 with the data dir absent; `down` deletes the cluster, keeps the data, exits 0 with no cluster; `reset` deletes cluster and data, prints `removed <dir>` / `nothing to remove at <dir>`, exits 0 when absent; reset runs the container `rm -rf` when the host `rm` of container-written files fails; reset refuses `/`, `$HOME` and a path with an empty last component; a held lock refuses both (FR-006, FR-010, FR-015)
- [x] T021 [US3] Test in `scripts/tests/local-stack.test.sh`: `scripts/local-stack.sh down|reset` passes the subcommand to `local-stack-kind.sh`
- [x] T022 [US3] Implement `down` and `reset` subcommands in `scripts/local-stack-kind.sh` (Design 7) and the pass-through in `scripts/local-stack.sh`; T020-T021 pass
- [x] T023 [US3] Add `local-stack-down` and `local-stack-reset` tasks to `mise.toml`; point the kept-cluster message and the FR-009 message at them
- [x] T024 [US3] Document down/reset in `docs/user-guide/web-client.md`, replacing the interim `kind delete cluster` text

## Phase 6: User Story 4 - Documented how-to (P3) and Polish

- [x] T025 [US4] Check `docs/user-guide/web-client.md` covers start, URLs, persistence location, reset/teardown, opt-out, data-dir variable and the process-mode alternative in one page (FR-012, SC-005); fix `docs/development/kube-e2e.md` if it names `MICOLD_LOCAL_KEEP`
- [x] T026 Run quickstart offline checks; record live-step results from CI's `local-stack-kind` job (SC-003 timing)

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

## Phase 7: TDD remediation

From `tdd/verification.md` (verdict FAIL, audited at 6cae0880a). The feature is not done until T027-T032 (the HIGH findings) are cleared. Tests only change here; a task that must touch a script says so. Offline checks run with `PATH=/usr/bin:$PATH`.

- [x] T027 [P] Fix finding F1 in `scripts/tests/chart-local.test.sh:79-95`: drop the `merge-base HEAD origin/main` comparison and the silent `skip`. With `hostData.path` empty, assert on the render itself that Postgres has `volumeClaimTemplates`, the orchestrator `data` volume is a PVC (or `emptyDir` under `no-persistence.yaml`), `daemon-0` is `emptyDir`, and no `hostPath` renders. Missing helm stays the only skip. Proof: `scripts/tests/chart-local.test.sh` green on a PR checkout and on `main`, and the job `helm chart and orchestrator image (linux)` and `local stack on kind (linux)` pass on a push to `main`
- [x] T028 Fix finding F3a together with T027: restore the removed non-local PVC/`volumeClaimTemplates` assertion (`chart-local.test.sh:33` area) and check `scripts/chart-check.sh` and `scripts/tests/chart-conformance.test.sh` for an existing guard. Proof: with the `{{- if not .Values.hostData.path }}` guard in `templates/postgres.yaml` mutated away, `scripts/tests/chart-local.test.sh` fails
- [x] T029 Fix finding F2 in `scripts/local-stack-kind-live.sh`: after the last EPHEMERAL step, run `scripts/local-stack.sh down` on a kept cluster (cluster gone, data dir present), then `scripts/local-stack.sh reset` (data dir gone, no `sudo`, exit 0), and again with nothing there (exit 0). Correct the cycle-log claim for T026. Proof: the CI job `local stack on kind (linux)` log shows the three steps pass
- [x] T030 Fix finding F5 in `scripts/tests/local-stack-kind.test.sh`: a `helm` stub that exits 1 (`STUB_HELM_FAIL`) makes the script exit 1, print the pod diagnostics, keep the cluster and leave the data marker; add a case where a port-forward exits and the script stops with the cluster kept. Proof: `bash scripts/tests/local-stack-kind.test.sh` green, and it fails with `exit 1` removed after the diagnostics (`scripts/local-stack-kind.sh:213`)
- [x] T031 Fix finding F4 for the M2 and M3 behaviors: add the missing M2 rows (T016-T018) to `tdd/cycle-log.md` using the mutation evidence in `tdd/verification.md` (M9, M13, M4), mark each as after-the-fact, and `git add` `drift-M2.md`. Proof: `git ls-files specs/2071-persistent-local-kind-stack | grep -c drift-M2` prints 1
- [x] T032 Fix finding F3b: keep the `docker --version` exemptions in `scripts/tests/local-stack-kind.test.sh:210` and `scripts/tests/e2e-kind.test.sh:64` but assert the remaining calls are exactly empty, with a case that a stub `kubectl` call still fails them. Proof: `bash scripts/tests/e2e-kind.test.sh` and `bash scripts/tests/local-stack-kind.test.sh` green
- [x] T033 Fix finding F6 in `scripts/tests/local-stack-kind.test.sh` near `:87`: assert `stat -c %a` is 700 on the data directory and 777 on `postgres`, `orchestrator` and `daemon-0`. Proof: both mutants (`chmod 700` to 755 on `scripts/local-stack-kind.sh:111`, `chmod 777` to 755 on `:114`) make the file fail
- [x] T034 Fix finding F7: make `scripts/local-stack-kind-live.sh` assert that `orchestrator/` and `daemon-0/` hold files after the rerun, and that the reuse `up` time is at most 70 percent of the fresh one (SC-003); copy the CI figures (fresh 409 s, reuse 40 s, PR #2086) into `drift-M3.md`. Proof: the live job log shows both checks. As built, the `orchestrator/` file check became a check that the orchestrator pod's `data` volume is `/var/micold-local/orchestrator` (with `state.mode=postgres` it writes nothing there); see `drift-M3.md`
- [x] T035 Fix finding F8 in `scripts/tests/chart-local.test.sh`: render with `--set postgres.password=abc` and assert the Secret holds `abc`; without it, the password is 32 characters. Proof: `scripts/tests/chart-local.test.sh` green; with the `postgres.password` branch removed from `templates/postgres.yaml` it fails
- [x] T036 Fix finding F9: split the longest `a && b && c && pass || fail` chains (`local-stack-kind.test.sh:134,139,148,178,185`) so each conjunct reports its own FAIL line. Proof: `bash scripts/tests/local-stack-kind.test.sh` still 49 or more ok, 0 FAIL
- [x] T037 Fix findings F11 and F12: remove the redundant branch at `scripts/local-stack-kind.sh:89-92` or note it as defense in depth in a comment, and wrap each stack start in the test with `timeout` so a hang reports FAIL. Proof: `bash scripts/tests/local-stack-kind.test.sh` green; with `flock` removed (`:50`) it fails within 60 s
- [x] T038 Document US4 AC1 and FR-012 coverage: add a check to `scripts/tests/documentation-set.test.sh` (or a new `scripts/tests/local-stack-docs.test.sh`) that `docs/user-guide/web-client.md` names `MICOLD_LOCAL_DATA_DIR`, `MICOLD_LOCAL_EPHEMERAL`, `local-stack-down`, `local-stack-reset`. Proof: the new case passes, and fails when `local-stack-reset` is deleted from the page

### M4 — TDD remediation (close found)

- **Tasks**: T027–T038
- **Deliverable**: the FR-011 chart test passes on PR checkouts and on `main`; the live kind job exercises `down` and `reset` and asserts SC-003 timing; the gaps in `tdd/verification.md` (F1–F12) are closed.
- **Satisfies**: FR-006, FR-011, FR-015, SC-003, SC-004 test coverage; US4 AC1 docs check
- **Verify**: `PATH=/usr/bin:$PATH bash scripts/tests/local-stack-kind.test.sh`, `bash scripts/tests/chart-local.test.sh`, `bash scripts/tests/e2e-kind.test.sh`; CI `local stack on kind (linux)` and `helm chart and orchestrator image (linux)`
- **Depends on**: M3
- **Tier**: full

## Phase 8: TDD remediation (re-run after M4)

From `tdd/verification.md` (verdict FAIL, audited at 959c9f7). The feature is not done until T039 is cleared: the test-first findings cannot be repaired from history, so closing the feature needs CI evidence for the unexecuted chart and live tests and an explicit decision to accept the `TEST_AFTER` rows.

- [x] T039 Fix finding N2: record the conclusion of CI jobs `helm chart and orchestrator image (linux)` and `local stack on kind (linux)` on the `main` push of `f4002a381` (or later) in `tdd/cycle-log.md` with the run URL, including the `down`, `reset`, `reset` again and SC-003 lines of the live log. Proof: `grep -c "actions/runs" specs/2071-persistent-local-kind-stack/tdd/cycle-log.md` is at least 1 and the jobs are `success`
- [x] T040 Fix finding N1: commit or revert the working-tree edits to `scripts/tests/chart-local.test.sh` (PY4 default-render case), `scripts/tests/local-stack-kind.test.sh` (doubled `timeout 60` at `:154`, `:162`) and `tasks.md` (T034 note). Proof: `git status --short` prints nothing for those paths
- [x] T041 Fix finding N4: in `scripts/tests/local-stack-kind.test.sh:164` replace `[ "$rc" != 124 ]` with the exit code the script returns after an exited port-forward. Proof: the file stays 53 ok, 0 FAIL; with `wait -n || true` removed at `scripts/local-stack-kind.sh:231` it fails
- [x] T042 Fix finding N3: make `scripts/tests/local-stack-docs.test.sh` require `mise run local-stack-down` and `mise run local-stack-reset` inside a fenced code block of `docs/user-guide/web-client.md`. Proof: the file passes; a copy with the commands only in prose fails
- [x] T043 Fix finding N5: in `scripts/tests/chart-local.test.sh:80` render the hostData-empty case with `--set hostData.path=` instead of filtering `ci/local.yaml` with `grep -v`. Proof: `scripts/tests/chart-local.test.sh` green in CI

## Phase 9: Bugfix BUG-2309 (state lost with the pod)

From `bugs/BUG-2309.md`. Each fix task follows its failing test; the regression tests are red on `main` first.

- [ ] T044 [P] Test first, `crates/micold-daemon/tests/session_discovery.rs`: a Claude Code conversation found by `discover_external_sessions` is a `Structured` session in `Auto`, a Copilot one stays `Terminal`, a second pass adds nothing, and a session already catalogued as terminal is not changed; and in `structured_resume.rs` style the adopted session resumes its conversation on its first prompt. Proof: red on `main` with `left: Terminal, right: Structured` (probe in `bugs/BUG-2309.md`), green after T045 (FR-017)
- [ ] T045 Fix `DaemonState::discover_external_sessions` in `crates/micold-daemon/src/state.rs`: build the adopted session with `catalog::new_session_kind(which, None)` and `Session::restored_of_kind` plus the mode it returns, so Claude Code is structured in Auto and the other CLIs stay terminal. Proof: T044 green; with `new_session_kind` replaced by `Terminal` it fails (FR-017)
- [ ] T046 [P] Test first, `crates/micold-daemon/src/orchestrator/task_book.rs`: a book opened on a path, changed (begin, running, boot id) and opened again holds the same rows and boot ids; a missing file is empty; a corrupt file is moved to `.bak` and the book is empty; a daemon whose boot id was saved before is not first-seen. Proof: red on `main` (no `open`), green after T047 (FR-016)
- [ ] T047 Persist the task book: `TaskBook::open(path)` and a save after each mutation in `crates/micold-daemon/src/orchestrator/task_book.rs`; open it under `config.data_dir` (`keep_env_notices_in` takes a `TokenService`, not a directory; the follow-up feature may move the book into the SQL store); add `knows_boot` and the `first_seen` relist in `crates/micold-daemon/src/orchestrator/link.rs` exactly as PR #2300 does (#2299). In-process test in `crates/micold-daemon/tests/orchestrator/ws_registry_sync.rs`: orchestrator and daemon both restarted, the placed project is listed again, and a task interrupted before the orchestrator restart is still listed as interrupted. Proof: T046 and the new test green; with the save removed they fail (FR-016)
- [ ] T048 Interrupted-work Restart, test first in `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs`: restarting an interrupted Claude task starts a structured Auto session. Fix `restart_task_of` in `crates/micold-daemon/src/orchestrator/directory.rs` to create with the location's default kind (Claude Code: structured), keeping the token held. Proof: red on `main` (terminal), green after the fix (FR-018). The doc comment of `restart_task_of` is updated; 2126's M9 follow-up (1) in its `autopilot.md` (another run's ledger) stays as history, superseded by the note in 2126 `spec.md`
- [ ] T049 Kind e2e `crates/micold-e2e/tests/tokens/pod_recovery.rs` (a module of `tokens/main.rs`): add a project, a setting and a Claude conversation record, plus a Claude sign-in file, on daemon-0's HOME; `kubectl delete pod` the orchestrator pod (`Cluster::delete_orchestrator_pod`), wait Ready and the daemon online; assert the project is listed, the session is listed as `structured` in `auto`, the setting is unchanged, and the sign-in file is still there. CI only (`scripts/e2e-kind.sh`). Proof: the `tokens` suite job passes; a build with T045 reverted fails it (SC-006)
- [ ] T050 [P] Docs: `docs/user-guide/orchestrator-storage.md` gets the state inventory table (where each piece lives, what survives pod deletion, what does not) and says `helm uninstall` deletes a non-local claim; `docs/user-guide/kubernetes-daemons.md` says a daemon's sessions come back from its conversation records as structured Auto sessions. Proof: `scripts/tests/documentation-set.test.sh` green
- [ ] T051 [P] Chart check in `scripts/tests/chart-local.test.sh`: with persistence on (default render, and with `hostData.path`), every volume that is not `data`, a `daemon-<i>` hostPath, or the config, secrets and seed volumes is one of `run`, `tmp`, `tmp-daemon-<i>`, and the daemon's `HOME` is under the data volume. Proof: green; with `HOME` pointed at `/tmp` in `deployment.yaml` it fails

### M5 — State survives pod deletion (BUG-2309)

- **Tasks**: T044–T051
- **Deliverable**: a Claude conversation recovered by a daemon is a structured Auto session; the task book survives the orchestrator pod; Restart on a Claude task starts a structured session; the kind suite proves it with `kubectl delete pod`
- **Satisfies**: FR-016, FR-017, FR-018, SC-006 (and SC-001, SC-002 again)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test session_discovery`, `cargo test -p micold-daemon --lib task_book`, `bash scripts/tests/chart-local.test.sh`; CI `tokens` e2e suite
- **Depends on**: M4
- **Tier**: full

