---

description: "Task list for #2317: local kind stack runs 2 bounded daemon sidecars (interim step)"
---

# Tasks: Local kind stack runs 2 daemons with bounded resources (interim step)

**Input**: Design documents from `specs/2317-local-kind-daemon-pods/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/chart-values.md, contracts/cli.md, quickstart.md

**Tests**: Constitution Principle I: every test task below is written first and must fail for the
stated reason before the implementation task it covers. All tests are shell tests under
`scripts/tests/` (run by `mise run test-scripts` and `mise run gate`); no crate is touched.

**Documentation**: Principle VII: each story carries its own user-guide task
(`docs/user-guide/web-client.md`) in the same milestone.

**Live checks**: the `scripts/local-stack-kind-live.sh` tasks are written in each story's test block, before the change they cover; their red run needs kind, so where it cannot run locally the first CI `local-stack-kind` run is the evidence (recorded in the ledger).

**Organization**: one phase per user story, in priority order (US1, US3 are P1; US5, US2, US4 are P2).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story (US1..US5) of spec.md

## Path Conventions

Chart under `deploy/helm/micold/`, scripts under `scripts/`, shell tests under `scripts/tests/`, docs
under `docs/`.

---

## Phase 1: Setup

- [X] T001 Run the baseline suites and confirm they pass before any change: `scripts/tests/chart-local.test.sh`, `scripts/tests/local-stack-kind.test.sh`, `scripts/tests/local-stack-doctor.test.sh`, `scripts/tests/local-stack-session-probe.test.sh` (record a failing one in the ledger before going on)

## Phase 2: Foundational

None: the chart already renders `daemons.count` sidecars, each with its own seed, volume, `HOME`
and `/tmp`, and doctor already checks every `daemon-*` container (research.md R1).

---

## Phase 3: User Story 1 - Two daemons by default (Priority: P1) 🎯 MVP

**Goal**: `mise run local-stack` runs `daemon-0` and `daemon-1` in the orchestrator pod, each with its
own data directory, and both come online as `local-0` and `local-1`.

**Independent Test**: `scripts/tests/chart-local.test.sh` and `scripts/tests/local-stack-kind.test.sh`
pass; CI's `local-stack-kind` job sees 2 registered daemons and `daemon-1/` on the host.

### Tests for User Story 1 (write first, each failing) ⚠️

- [X] T002 [P] [US1] In `scripts/tests/chart-local.test.sh`, assert over `helm template -f ci/local.yaml`: containers `daemon-0` and `daemon-1`, init containers `seed-0` and `seed-1`, volumes `daemon-0` and `daemon-1` with hostPath `/var/micold-local/daemon-<i>`; each `daemon-<i>` container mounts only volume `daemon-<i>` and its `HOME` is under that mount (contract chart-values.md, *Chart tests*, row 1). Keep the existing `daemon-0` assertions. Fails today: `ci/local.yaml` has `count: 1`.
- [X] T003 [US1] In `scripts/tests/chart-local.test.sh`, assert over `-f ci/local.yaml --set daemons.demo=true`: `SEED_DEMO` is set on `seed-0` and on no other `seed-<i>` (contract row 6). Fails today: every seed gets it.
- [X] T004 [P] [US1] In `scripts/tests/local-stack-kind.test.sh`, assert the default run creates `<data>/daemon-0` and `<data>/daemon-1` with mode 0777 before `kind` is called, and that a data directory holding only `daemon-0/` with a file in it keeps that file and gains `daemon-1/` (contracts/cli.md; spec edge case 1). Fails today: only `daemon-0` is created.
- [X] T005 [P] [US1] In `scripts/tests/local-stack-session-probe.test.sh`, make the stub's `list_daemons` return two online daemons, `{id: "local-1", name: "local-1"}` first, then `{id: "local-0", name: "local-0"}`, and assert the probe's `list_providers` and `add_project` requests name `local-0`. Fails today: the probe picks the first online daemon.
- [X] T006 [US1] In `scripts/local-stack-kind-live.sh`, after the first up, wait (bounded, as the session probe waits) until the daemons named `local-0` and `local-1` are both registered (`SELECT name FROM daemons`) and both listed online by the client API's `list_daemons` (read as `scripts/local-stack-session-probe.sh` reads it); set `daemons_before` from that, so the existing restart and rerun steps require both again (SC-005); extend the data-directory check to `postgres daemon-0 daemon-1` (run by CI's `local-stack-kind` job).

### Implementation for User Story 1

- [X] T007 [US1] In `deploy/helm/micold/ci/local.yaml`, set `daemons.count: 2` (T002 passes).
- [X] T008 [US1] In `deploy/helm/micold/templates/deployment.yaml`, init container `seed-<i>`: set `SEED_DEMO` only when `$.Values.daemons.demo` and `eq $i 0` (research.md R5; T003 passes).
- [X] T009 [US1] In `scripts/local-stack-kind.sh`, replace the data-directory loop `for sub in postgres orchestrator daemon-0` with `postgres orchestrator` plus `daemon-$i` for `i` in `0..DAEMONS-1`, with `DAEMONS=2` set once near the top (US2 makes it configurable); existing directories are only `chmod 777`ed, nothing deleted (T004 passes).
- [X] T010 [US1] In `scripts/local-stack-session-probe.sh`, pick the daemon with `r.rows.find((d) => d.status === "online" && (d.name ?? d.id) === "local-0")`, so project, worktree and session are on the daemon whose container (`daemon-0`) it execs into (research.md R9; T005 passes).
- [X] T011 [US1] In `docs/user-guide/web-client.md`, change the local-stack row "One daemon" to two daemons, `local-0` and `local-1`, each a container `daemon-<i>` with its own data directory `daemon-<i>/`.
- [X] T012 [P] [US1] In `docs/development/kube-e2e.md` and `deploy/helm/micold/README.md`, say the local stack runs 2 daemon sidecars (`ci/local.yaml` sets `daemons.count: 2`) and that the demo project is seeded on daemon 0 only.

**Checkpoint**: two daemons by default; every existing suite still passes.

---

## Phase 4: User Story 3 - Each daemon has bounded resources (Priority: P1)

**Goal**: every `daemon-<i>` container gets `daemons.resources` (requests `500m`/`512Mi`, limits
`"4"`/`8Gi`), no other container does, and values override them.

**Independent Test**: `scripts/tests/chart-local.test.sh` asserts the four values per daemon
container; `mise run chart-check` passes.

### Tests for User Story 3 (write first, each failing) ⚠️

- [X] T013 [US3] In `scripts/tests/chart-local.test.sh`, add a python block asserting over `-f ci/local.yaml` and over `-f ci/local.yaml --set daemons.count=3`: each `daemon-<i>` has `limits.cpu == "4"`, `limits.memory == "8Gi"`, `requests.cpu == "500m"`, `requests.memory == "512Mi"` (quantities compared as strings), and no other container or init container has `resources` (contract rows 2 and 5; US3-1, US3-4). Fails today: no `resources` on any daemon.
- [X] T014 [US3] In `scripts/tests/chart-local.test.sh`, assert over `-f ci/local.yaml --set-string daemons.resources.limits.cpu=2 --set daemons.resources.requests.memory=1Gi`: every daemon container carries `"2"` and `1Gi` for those keys and the other two defaults (contract row 4; US3-2).
- [X] T015 [US3] In `scripts/tests/chart-local.test.sh`, assert `helm template --set daemons.resources.cpu=4` is refused by the values schema (contract row 7; FR-009).
- [X] T016 [US3] In `scripts/tests/chart-local.test.sh`, assert over `-f ci/e2e.yaml -f ci/tokens.yaml`: three daemon containers, each with the four default `daemons.resources` values, and no `resources` on any other container or init container (contract row 3; US5-1, FR-010). Fails today: no daemon has `resources`.
- [X] T017 [US3] In `scripts/local-stack-kind-live.sh`, after the first up, read each running `daemon-<i>` container's `resources` with `kubectl --context kind-micold-local -n micold get pod -l app.kubernetes.io/component=orchestrator -o jsonpath=...` and fail unless every one shows limits cpu `4`, memory `8Gi`, requests `500m`, `512Mi` and the `orchestrator` container shows none (US3-3, SC-003 "running"; run by CI's `local-stack-kind` job).

### Implementation for User Story 3

- [X] T018 [US3] In `deploy/helm/micold/values.yaml`, add `daemons.resources` exactly as contracts/chart-values.md gives it (requests `cpu: 500m`, `memory: 512Mi`; limits `cpu: "4"`, `memory: 8Gi`), with a comment: applies to the daemon sidecars only; a key set to `null` removes it.
- [X] T019 [P] [US3] In `deploy/helm/micold/values.schema.json`, add `daemons.properties.resources` in the shape the contract gives (`resources` has `additionalProperties: false` and only `requests`/`limits`, so `daemons.resources.cpu` is refused; T015 passes).
- [X] T020 [US3] In `deploy/helm/micold/templates/deployment.yaml`, sidecar `daemon-<i>`: render `{{- with $.Values.daemons.resources }} resources: {{ toYaml . | nindent 12 }}{{- end }}` after `securityContext`, the pattern the orchestrator container uses for `.Values.resources` (T013, T014 pass).
- [X] T021 [P] [US3] In `deploy/helm/micold/README.md`, add a `daemons.resources` row (defaults, applies to every daemon sidecar and no other container).
- [X] T022 [US3] In `docs/user-guide/web-client.md` and `docs/development/kube-e2e.md`, describe each daemon's requests and limits and how to change them (`daemons.resources` in a values file), including that the `tokens` suite's three daemons are bounded too.

**Checkpoint**: every daemon container is bounded in every render.

---

## Phase 5: User Story 5 - Existing chart users and suites keep working (Priority: P2)

**Goal**: `ci/tokens.yaml`'s three daemons and every `ci/*.yaml` still render, lint and validate.

**Independent Test**: `scripts/tests/chart-local.test.sh` and `mise run chart-check` pass.

- [X] T023 [US5] Run `mise run chart-check` (helm lint + kubeconform over every `ci/*.yaml`) and the four suites of T001; fix any render the new value breaks (US5-2, FR-013).

**Checkpoint**: no existing suite regressed.

---

## Phase 6: User Story 2 - Choose how many daemons run (Priority: P2)

**Goal**: `MICOLD_LOCAL_DAEMONS` (1 to 8, default 2) sets `daemons.count`; any other non-empty value
stops the stack before it changes anything.

**Independent Test**: `scripts/tests/local-stack-kind.test.sh` covers default, explicit and refused
values.

### Tests for User Story 2 (write first, each failing) ⚠️

- [X] T024 [US2] In `scripts/tests/local-stack-kind.test.sh`: the expected `helm upgrade` argv gains `--set daemons.count=2` right after `--set hostData.path=/var/micold-local` (contracts/cli.md); `MICOLD_LOCAL_DAEMONS=` (empty) gives `daemons.count=2`; `MICOLD_LOCAL_DAEMONS=1` gives `daemons.count=1` and creates only `daemon-0`; `MICOLD_LOCAL_DAEMONS=3` gives `daemons.count=3` and creates `daemon-2`; each of `0`, `9`, `02`, `-1`, `two`, `1.5` exits 2 with stderr `local-stack: MICOLD_LOCAL_DAEMONS=<value> is not a whole number from 1 to 8`, calls no stub (the existing `only_probe` helper) and creates no data directory. Fails today: the variable is ignored.
- [X] T025 [US2] In `scripts/local-stack-kind-live.sh`, run the last (`MICOLD_LOCAL_EPHEMERAL=1`) `up` with `MICOLD_LOCAL_DAEMONS=3` and fail unless the deployment's containers are `orchestrator daemon-0 daemon-1 daemon-2` and `<data>/daemon-2` exists (US2-1, SC-002; run by CI's `local-stack-kind` job).

### Implementation for User Story 2

- [X] T026 [US2] In `scripts/local-stack-kind.sh`, for `up` only (after the subcommand `case`, before the `flock`): `DAEMONS="${MICOLD_LOCAL_DAEMONS:-2}"`; refuse unless it matches `^[1-8]$` (a string match, so no arithmetic on long input), with the message and exit 2 of contracts/cli.md; replace the T009 constant; add `--set "daemons.count=$DAEMONS"` after `--set hostData.path=...` (T024 passes).
- [X] T027 [US2] In the header comment of `scripts/local-stack-kind.sh`, document `MICOLD_LOCAL_DAEMONS` (1 to 8, default 2, `up` only) with the other variables, and change "a daemon sidecar" to "the daemon sidecars".
- [X] T028 [P] [US2] In `mise.toml`, change the `local-stack` task description to say two daemons (`MICOLD_LOCAL_DAEMONS`).
- [X] T029 [P] [US2] In `docs/user-guide/web-client.md`, document `MICOLD_LOCAL_DAEMONS` (1 to 8, default 2, kind mode only) and that lowering it keeps the removed daemons' data directories (they show offline).

**Checkpoint**: any count from 1 to 8 runs; a bad value changes nothing.

---

## Phase 7: User Story 4 - Sign-in hints and doctor cover every daemon (Priority: P2)

**Goal**: the start-up summary prints one sign-in command per daemon; doctor names each daemon that
is not signed in.

**Independent Test**: `scripts/tests/local-stack-kind.test.sh` and `scripts/tests/local-stack-doctor.test.sh`.

### Tests for User Story 4 (write first) ⚠️

- [x] T030 [P] [US4] In `scripts/tests/local-stack-kind.test.sh`, assert the default run prints, after the `web client` line, two lines exactly in the contracts/cli.md *Start-up summary* format, for `daemon-0` (`local-0`) and `daemon-1` (`local-1`), in index order, and `MICOLD_LOCAL_DAEMONS=3` prints three. Also, in `scripts/local-stack-kind-live.sh`, fail unless the first `up`'s log holds one `sign in` line naming each of `daemon-0` and `daemon-1` (the end-to-end check, run by CI's `local-stack-kind` job). Fails today: one `daemon-0` line in the old format.
- [x] T031 [P] [US4] In `scripts/tests/local-stack-doctor.test.sh`, make the kubectl stub list containers `daemon-0` and `daemon-1`, with `claude auth status` failing only in `daemon-1`; assert doctor prints `OK       daemon-0: Claude Code is signed in` and the `PROBLEM  daemon-1: Claude Code is not signed in` line with the `-c daemon-1 -- claude auth login` command (contracts/cli.md), and exits 1. A characterization test: expected to pass at once (research.md R1), so no red run is required; if it fails, fix `scripts/local-stack-doctor.sh` until it does.

### Implementation for User Story 4

- [x] T032 [US4] In `scripts/local-stack-kind.sh`, replace the single `sign in` line with a loop over `0..DAEMONS-1` printing the contracts/cli.md line for each daemon (T030 passes).
- [x] T033 [US4] In `docs/user-guide/web-client.md`, say each daemon keeps its own Claude sign-in: sign in once per daemon with `kubectl ... exec -it deployment/micold-orchestrator -c daemon-<i> -- claude auth login`, and `mise run doctor` names each daemon that is not signed in.

**Checkpoint**: every daemon has its sign-in hint and doctor line.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T034 Run quickstart.md *Without a cluster* and, on a Linux host with kind, *With kind* steps 1 to 7; record the results in `specs/2317-local-kind-daemon-pods/quickstart.md` (SC-001..SC-006).

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup (T001) first. No foundational work.
- US1 (Phase 3) before every other story: it sets the default count of 2 the others build on.
- US3 (Phase 4) depends on US1 only through `ci/local.yaml` (count 2 in its renders).
- US5 (Phase 5) depends on US3 (its chart-check runs over the new value).
- US2 (Phase 6) depends on US1 (T009's loop); US4 (Phase 7) depends on US2 (`DAEMONS` from T026).
- Polish last.

### Within Each User Story

Tests first and failing, then chart values/schema, then templates and scripts, then docs.

### Parallel Opportunities

- US1: T002, T003, T004, T005 touch different assertions/files ([P]); T002 and T003 share
  `chart-local.test.sh`, so write them in one sitting.
- US3: T019 and T021 beside T018.
- US2: T028, T029 beside T026/T027. US4: T030 and T031.

## Parallel Example: User Story 1

```bash
# Tests first, in parallel:
T004 scripts/tests/local-stack-kind.test.sh
T005 scripts/tests/local-stack-session-probe.test.sh
T002+T003 scripts/tests/chart-local.test.sh
```

## Implementation Strategy

### MVP First (User Story 1)

T001–T012: the local stack runs two daemons, both online; CI's live job checks it.

### Incremental Delivery

M1 (US1) → M2 (US3 + US5: bounded daemons, every chart user still green) → M3 (US2: count
setting) → M4 (US4: per-daemon sign-in hints). Each merges to `main` green.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Two daemons by default 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: `mise run local-stack` runs `daemon-0` and `daemon-1` in the orchestrator pod, each with its own data directory, and both register as `local-0` and `local-1`.
- **Satisfies**: US1 acceptance scenarios 1–4; FR-001, FR-003, FR-004, FR-005, FR-006
- **Verify**: `scripts/tests/chart-local.test.sh`, `scripts/tests/local-stack-kind.test.sh`, `scripts/tests/local-stack-session-probe.test.sh`; CI's `local-stack-kind` job (2 daemons registered, `daemon-1/` on the host)
- **Depends on**: —
- **Tier**: full

### M2 — Bounded daemon resources

- **Tasks**: T013–T023
- **Deliverable**: every rendered daemon container, in the local stack and in `ci/tokens.yaml`'s three, has requests `500m`/`512Mi` and limits `4`/`8Gi` from `daemons.resources`, overridable in values; no other container changes.
- **Satisfies**: US3 acceptance scenarios 1–4; US5 acceptance scenarios 1–2; FR-007, FR-008, FR-009, FR-010, FR-013
- **Verify**: `scripts/tests/chart-local.test.sh`; `mise run chart-check`; CI's `local-stack-kind` job (running daemon resources, T017)
- **Depends on**: M1
- **Tier**: full

### M3 — Daemon count setting

- **Tasks**: T024–T029
- **Deliverable**: `MICOLD_LOCAL_DAEMONS=N mise run local-stack` runs N daemons (1 to 8, default 2) and refuses any other value before changing the cluster.
- **Satisfies**: US2 acceptance scenarios 1–3; FR-002
- **Verify**: `scripts/tests/local-stack-kind.test.sh`; CI's `local-stack-kind` job (3 daemons in the last run, T025)
- **Depends on**: M1
- **Tier**: light

### M4 — Per-daemon sign-in hints and doctor

- **Tasks**: T030–T033
- **Deliverable**: the start-up summary prints one `claude auth login` command per daemon container, and `mise run doctor` names each daemon that is not signed in.
- **Satisfies**: US4 acceptance scenarios 1–3; FR-011, FR-012; FR-014 completed with M1–M3's docs
- **Verify**: `scripts/tests/local-stack-kind.test.sh`, `scripts/tests/local-stack-doctor.test.sh`; CI's `local-stack-kind` job (sign-in lines, T030)
- **Depends on**: M3
- **Tier**: light

T034 (quickstart results, no code) is left to the close unit.

## Notes

- [P] = different files, no dependency on an incomplete task.
- Commit after each task or logical group; stop at any checkpoint to validate the story alone.

---

## Phase 9: TDD remediation

Added by `/speckit-tdd-verify` (verdict FAIL). The feature is not done until T035 and T036 are cleared. See `tdd/verification.md`.

- [X] T035 [US2] Finding 1 (`scripts/tests/local-stack-kind.test.sh:292`, M3): record the red for T024. In a scratch copy, revert `scripts/local-stack-kind.sh` to before `1bd0df7c6`, run `scripts/tests/local-stack-kind.test.sh`, and append the failing `MICOLD_LOCAL_DAEMONS` lines to `tdd/cycle-log.md` as an M3 section. Done when the section shows each T024 assertion failing and then passing. Do the same for T025's live check from the first CI `local-stack-kind` run.
- [X] T036 [US4] Finding 2 (`scripts/tests/local-stack-kind.test.sh:292-300`, M4): record the red for T030 the same way against the pre-`54cc07c94` `scripts/local-stack-kind.sh`, and add an M4 section to `tdd/cycle-log.md`. Done when it shows the sign-in assertions failing, then passing.
- [X] T037 [US1] Finding 3 (`scripts/local-stack-kind-live.sh:60,104-111,116`): record the first CI `local-stack-kind` result (job URL and pass or fail) for T006, T017, T025 and T030 in `tdd/cycle-log.md`. Done when each live check has a CI run next to it.
- [X] T038 [US3] Finding 4 (`scripts/tests/chart-local.test.sh:105-113`): run it with PyYAML (`pip install pyyaml`, or CI's chart job) and record `ok` counts for the `bounded` and PY7 to PY9 checks. Done when the log shows them passing.
- [X] T039 [P] Finding 7 done (cycle-log note that the T013 limit became `8Gi` in #2420). ~~Finding 6~~ declined (see the ledger *Declined review findings*): the `sleep 1` retry stays. Original text: (`scripts/local-stack-kind-live.sh:108`, `tdd/cycle-log.md:50`): replace the `sleep 1` retry with a wait on the log line, and note in the cycle log that the T013 limit became `8Gi` in #2420. Done when `bash -n scripts/local-stack-kind-live.sh` passes.
