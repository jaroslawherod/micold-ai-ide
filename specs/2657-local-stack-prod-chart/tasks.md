# Tasks: The local stack runs the production chart

**Input**: `specs/2657-local-stack-prod-chart/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: required (Constitution I). Every code task has its failing test task before it. Autopilot units cannot run kind, docker or podman: every cluster result comes from CI on a pull request labelled `run-e2e`; offline suites run stub tools or `helm template`.

Format: `- [ ] T### [P] [US#] description (path)`. `[P]` = disjoint files, no dependency on an unfinished task.

User stories: US1 laptop runs what production runs (P1), US2 state survives, daemons keep identity (P1), US3 one kind e2e, nothing lost (P1), US4 ergonomics unchanged (P2), US5 an existing stack moves over (P1).

## Phase 1: Proof first (M1; nothing else in M1 is built on the answer before it is known)

- [x] T001 [US2] Write `scripts/e2e-kind-cnpg-persist.sh` (ladder P-write, P-recreate, P-adopt, P-password, P-uri of plan.md *First proof*, each rung `proof: <rung> ok|FAILED <why>`, copy of the directory before P-recreate) and add the temporary `proof` shard to the `kube-prod-e2e` matrix in `.github/workflows/ci.yml`; push as M1's first commit and open the draft PR labelled `run-e2e`
- [x] T002 [US2] Read the `proof` shard result from CI (one diagnose-and-retry per rung). Record the rung that worked and the exact extra chart values it needs in `specs/2657-local-stack-prod-chart/research.md` (R1) and `contracts/chart-values.md`; the proof FAILED; owner decided 2026-12-17 (dump at down, restore at up), built on the recommended option (b) (plan D7): dump at `down` and by a CronJob, restore at `up`. Result in research.md R1.

## Phase 2: Foundational chart (M1, tests first)

- [x] T003 [US1] Rewrite `scripts/tests/chart-local.test.sh` (S1): render `ci/prod.yaml` and `ci/prod.yaml + ci/overlays/local.yaml`, fail on any difference outside the allowed list of `contracts/chart-values.md`, with negative cases (`--set daemons.mode=sidecar`, `--set state.mode=file`, `--set resources.limits.cpu=1`, a changed probe each fail); a case that the production render is byte-identical but for the explicit list; red before T005, T006
- [x] T004 [P] [US1] Extend `scripts/chart-check.sh` to lint and kubeconform the overlays over `prod.yaml`; add the `hostData.bindClaims` and `hostData.dump.enabled` keys to `deploy/helm/micold/values.schema.json`
- [x] T005 [US1] [US2] Chart additions, default off: `deploy/helm/micold/templates/hostdata-volumes.yaml` (PersistentVolumes with `claimRef`, class `micold-hostdata`, orchestrator and daemons only), `templates/hostdata-dump-cronjob.yaml` (D7), edits of `templates/_helpers.tpl`, `templates/deployment.yaml`, `values.yaml`
- [x] T006 [US1] Values: new `deploy/helm/micold/ci/overlays/local.yaml` (the five groups of FR-002 only), rename `ci/local.yaml` to `ci/local-sidecar.yaml` (fixture of M2), `ci/prod.yaml` addition `daemons.enroll.tokenSecret`, update references to the old file name; `deploy/helm/micold/README.md` values table

## Phase 3: US1 and US2, the script (M1)

- [x] T007 [US1] [US2] (FR-008, FR-010, FR-019) Rewrite `scripts/tests/local-stack-kind.test.sh` (S2) for the pod topology, red first: layout directories and secrets modes and persistence across runs, `helm` arguments (the values sources; no secret value in argv, env or logs), two-step versus one-step install, enrollment calls, old-layout refusal with no file changed, foreign-directory refusal, cluster reuse and data-mount refusal, stopped node, `down`/`reset`, ephemeral, daemon count 0 and 9 refused with exit 2, CloudNativePG fetch failure message
- [x] T008 [P] [US2] Test for the enrollment helper, red first: `scripts/tests/local-stack-enroll.test.mjs` (stub API: signs in with the link, mints a token bound to `local-<i>` only for daemons not certificate-enrolled, prints a Secret manifest on stdout, no token in argv or logs)
- [x] T009 [P] [US2] `scripts/lib/local-stack-secrets.sh`: CA, link certificate (397 days, renewed under 30), `0600` in `0700`, Secrets applied through stdin or `--from-file`
- [x] T010 [P] [US2] `scripts/local-stack-enroll.mjs`
- [x] T011 [US1] [US2] (FR-008, FR-010, FR-012, FR-019) Rewrite `scripts/local-stack-kind.sh` to the pod topology (node image presence check with a message and `pullPolicy: Never` for loaded images (FR-008), daemon resources from the overlay (FR-012), the summary line printing the sign-in command per daemon (FR-010), FR-019 messages): values layering, host layout and `layout` file, install order, CloudNativePG install from `scripts/install-kube-tools.sh cloudnative-pg`, image loads and workload restart on reuse, the old-layout refusal of `contracts/cli.md`; depends on T005, T006, T009, T010
- [x] T012 [US4] Probe and doctor tests first (`scripts/tests/local-stack-doctor.test.sh`, `local-stack-session-probe.test.sh`, `local-stack-probe.test.sh`), then edit `scripts/local-stack.sh`, `local-stack-doctor.sh`, `local-stack-session-probe.sh`, `local-stack-probe.sh`, `local-stack-link.sh` to address daemon pods (`pod/micold-daemon-<i> -c daemon`) with the same checks and summary

## Phase 4: US3, one e2e (M1)

- [x] T013 [US3] `scripts/e2e-inventory.txt` (row, shard, description) and `scripts/tests/e2e-inventory.test.sh` first (a row without a `check: <ID>` call, a row in two shards or none, a matrix shard without rows, `local-stack-kind` still present, a spec inventory row missing from the registry each fail; registry rows marked `pending M2` (S5, M1..M9) are accepted without a script call or matrix entry and listed as pending), red
- [x] T013a [US3] Shared helpers `scripts/e2e-kind-common.sh` (check printing, registry comparison, log dump, kind helpers) and `scripts/tests/e2e-kind-common.test.sh` first (P8); sole owner of that file before T014 and T015
- [x] T014 [US3] `scripts/e2e-kind-local.sh` (shard `local`: S1..S4 prelude, L01..L15 in pod form including SC-004 timing and the SC-006 reuse ratio of L08 and the L10 database assertion carried from the proof, negative controls B1..B3 seeded breakage) ported from `scripts/local-stack-kind-live.sh`
- [x] T015 [US3] `scripts/e2e-kind-prod.sh`: shard `prod`, rows P1..P8 as named `check:` lines over the helpers of T013a (no edit of `scripts/e2e-kind-common.sh` here; a helper change goes through T013a)
- [x] T016 [US3] `.github/workflows/ci.yml`: `kube-prod-e2e` becomes the matrix `prod`, `local` (remove the temporary `proof` shard), delete the `local-stack-kind` job and its `needs`; `ci-complete`, `scripts/ci-complete-verdict.sh` and `scripts/tests/ci-complete-verdict.test.sh`, `scripts/tests/e2e-images.test.sh`, `scripts/tests/classify-change.test.sh`, `.gitattributes` (tests edited first)
- [x] T017 [US3] Delete `scripts/local-stack-kind-live.sh`; delete `scripts/e2e-kind-cnpg-persist.sh` (the proof is spent; L10 carries the dump and restore assertion); update `mise.toml` task descriptions and tools
- [x] T018 [US1] [US2] [US3] [US4] Docs (FR-018, same milestone as the behaviour): `docs/user-guide/web-client.md`, `docs/development/kube-e2e.md`, header comments of the scripts and CI comments; check `scripts/local-stack-docs.test.sh` and the docs job inputs
- [x] T019 [US3] PR description draft of every assertion removed from `chart-local.test.sh`, `local-stack-kind.test.sh`, `local-stack-doctor.test.sh`, `local-stack-session-probe.test.sh` and the chart README with its reason "sidecar-only" (FR-017), saved as `specs/2657-local-stack-prod-chart/removed-assertions.md` and pasted into the PR

## Phase 5: US5, carrying an existing stack over (M2)

- [X] T020 [US5] `scripts/tests/local-stack-migrate.test.sh` (S5), stub tools and temporary directories, red first: every case of row S5, including: every helper manifest mounts old paths only `readOnly` at `/old` (restore and row-delete Jobs mount only `migration/` `readOnly`) and writes only through `subPath`; the stub runtime records no `run`; the restore Job connects as `app`, reads `dump.sql` as UID 70, and with the row-delete Job runs in namespace `micold` with the Secret from its own namespace; a rerun and `verified` delete prior restore and row-delete Jobs by label; the `copy-pg` Job leaves `pgdata-copy` and `migration/` writable by UID 70 and the restored-ownership check holds; after a failure at each phase from `quiesced` on the stub `kind` records `delete cluster micold-local` before the exit and none for a `preflight` failure; classification, resume at each phase, space check, `daemon-<i>` at or above the count
- [X] T021 [P] [US5] `scripts/lib/local-stack-migrate-jobs.yaml`: helper Job templates (digest, space, copy, copy-pg, dump, clean-pg, restore, row-delete, remove); names only substituted
- [X] T022 [P] [US5] `scripts/local-stack-verify.mjs` with a test first (`scripts/tests/local-stack-verify.test.mjs`): project, session and daemon lists equal `expected.json`, marker rows, daemons online
- [X] T023 [US5] `scripts/lib/local-stack-migrate.sh` in the phase order of `contracts/data-layout-migration.md` (preflight, quiesced, copied, dumped, restored, enrolled, verified), `scripts/local-stack-kind.sh` calls it where M1 refused; failure deletes the new cluster (FR-026)
- [X] T024 [US5] `remove-old-layout` command (dry run lists, `--yes` removes only verified old paths): `scripts/local-stack.sh` dispatch and `mise.toml` task, with its cases in `scripts/tests/local-stack-migrate.test.sh` first
- [X] T025 [US5] Fixture `deploy/e2e/previous-local-stack/` (the previous `local-stack-kind.sh` from `baa38dce044c85f902e99282cf25a3299aa47402`, byte for byte but `ROOT=` and `ci/local.yaml` to `ci/local-sidecar.yaml`, README with the pin) and a test (in `scripts/tests/local-stack-migrate.test.sh`) that diffs it against `git show <pin>:scripts/local-stack-kind.sh`, written first
- [x] T026 [US5] `scripts/e2e-kind-upgrade.sh` (shard `upgrade`: S5 and M1..M9, M3 cases a to c, M6 interruptions with `MICOLD_LOCAL_MIGRATE_STOP_AFTER`, M8 failed verification, the S5 UID 70 restore and Job cleanup assertions), registry rows of S5 and M1..M9 in `scripts/e2e-inventory.txt` (removing their `pending M2` markers; a new case in `scripts/tests/e2e-inventory.test.sh` fails on any remaining `pending M2` row), the matrix entry and `fetch-depth: 0` in `.github/workflows/ci.yml`, `scripts/tests/e2e-images.test.sh` case placement
- [x] T027 [US5] Docs: migration section and removal command in `docs/user-guide/web-client.md`, `docs/development/kube-e2e.md`, `quickstart.md` check, header comments

## Dependencies and order

- T001 then T002 gate everything else in M1. T003 before T005, T006; T007, T008 before T009 to T011; T013 and T013a before T014 to T017; T014 and T015 do not edit `scripts/e2e-kind-common.sh`.
- T012 after T011; T016 after T014, T015; T018, T019 after the behaviour they describe.
- M2 (T020 to T027) is built stacked on M1 (M1 need not be merged first); M1's PR merges only when M2's is green (plan D3). T020 first; T021, T022 [P]; T023 after T021, T022; T026 after T023, T025.

## Implementation Strategy

M1 first proves CloudNativePG on a kept directory (a draft PR whose only job is that proof), then chart, script, probes, the single merged e2e and docs in test-first order; main then has the production topology and refuses an old layout with a message (no file changed). M2 adds the carry-over and its `upgrade` shard; M2 is built stacked on M1 and M1's PR is not merged until M2's PR is green; then both merge back to back, so `main` never refuses an existing local stack (plan D3).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Plan D3 fixed two milestones; no acceptance-scenario split of M1 exists (the topology, persistence and the e2e that guards both are one deliverable: removing `local-stack-kind` needs the `local` shard), so M1 stays whole (milestones.md rule 3).

### M1 — Production topology, persistence and the one e2e 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: `mise run local-stack` installs `ci/prod.yaml` plus one overlay with daemons as enrolled StatefulSet pods and CloudNativePG, state kept in the host data directory across `down`/recreation, an old layout refused with a message; CI has one `kube-prod-e2e` matrix (`prod`, `local`) and no `local-stack-kind`
- **Satisfies**: US1, US2, US3, US4 acceptance scenarios; FR-001–FR-012, FR-014–FR-019 (FR-013 is satisfied by M2; M1 only refuses an old layout and must not merge alone, plan D3); SC-001–SC-008
- **Verify**: `scripts/tests/chart-local.test.sh`, `scripts/tests/local-stack-kind.test.sh`, `scripts/tests/e2e-inventory.test.sh`, `scripts/chart-check.sh`; CI `kube-prod-e2e` shards `prod` and `local` green with the `run-e2e` label (L01–L15, B1–B3)
- **Depends on**: —
- **Tier**: full

### M2 — Carry an existing local stack over

- **Tasks**: T020–T027
- **Deliverable**: `mise run local-stack` on a sidecar-layout data directory migrates it in place (projects, sessions, daemons, database) and keeps the old directories until `remove-old-layout`
- **Satisfies**: US5 acceptance scenarios; FR-013, FR-020–FR-027; SC-009–SC-011
- **Verify**: `scripts/tests/local-stack-migrate.test.sh`, `scripts/tests/e2e-inventory.test.sh`; CI `kube-prod-e2e` shard `upgrade` green (S5, M1–M9)
- **Depends on**: M1 (stacked; both merge together, plan D3)
- **Tier**: full

## Phase 6: TDD remediation

Audit `tdd/verification.md` (verdict FAIL at 92a5322). T028, T030, T031, T033 and T035 were fixed at close; T029, T032 and T034 are deferred follow-ups (see the ledger).

- [x] T028 [US2] (finding 2, `scripts/tests/local-stack-secrets.test.sh:15-23`) Add a case: delete `ca.key` and `ca.crt` from a made directory, rerun `secrets_init`, assert the new `link.crt` verifies against the new `ca.crt` (`openssl verify -CAfile`); proof: `bash scripts/tests/local-stack-secrets.test.sh`, and the mutant that drops `rm -f link.key link.crt` in `scripts/lib/local-stack-secrets.sh:14` must fail it
- [ ] T029 [US1] (finding 1) Run the kind, migrate, doctor, enroll and verify suites in an environment with a real `rm` and the full history, record in `tdd/cycle-log.md` a red command and its failure output for B1 and B3 to B8, B10 (revert or stash the production file, run the test, paste the failing summary) and the green; proof: each log row names a command and an `N failed` line — deferred (close unit): the history is one squash (00e5c8b), so red evidence for B1, B3-B8, B10 cannot be recovered; follow-up
- [x] T030 [US2] (finding 3, `scripts/tests/local-stack-secrets.test.sh:20-23`) Assert the issued link certificate lifetime is 397 days (`openssl x509 -enddate` against `date`, with a tolerance named in a constant); proof: the `-days 3650` mutant fails the suite
- [x] T031 [US5] (finding 1, B2 `scripts/chart-check.sh`) Add a case in `scripts/tests/` that `chart-check.sh` lints each overlay over `prod.yaml` and fails on a broken overlay, or record in the cycle log why CI's run of it is the test; proof: `bash scripts/tests/<new>.test.sh` — closed by the alternative: recorded in `tdd/cycle-log.md` (`chart-check.sh` lints every `ci/overlays/*.yaml` over `prod.yaml`, CI runs it in `kube-chart`, `chart-check.test.sh` covers its failure path)
- [ ] T032 [US3] (finding 5, `.github/workflows/ci.yml:1324`) Pin the `kube-prod-e2e` shard timeouts in `scripts/tests/e2e-inventory.test.sh` and either bring them within SC-008 (25) or amend SC-008 in spec.md with the owner's decision; proof: `bash scripts/tests/e2e-inventory.test.sh` — deferred to T037 (owner decision on SC-008); follow-up
- [x] T033 [US1] (finding 7, `scripts/tests/chart-local.test.sh:14`) Make the missing-helm skip a failure when `CI=true`; proof: `CI=true PATH=/usr/bin:/bin bash scripts/tests/chart-local.test.sh` exits non-zero without helm
- [ ] T034 [US5] (finding 4, `scripts/tests/local-stack-migrate.test.sh:27-62`) Where the offline suite pins a Job template by text, add one case that renders the template with the stub values and asserts the resulting manifest fields (parsed, not grepped) for the restore and copy-pg Jobs; proof: `bash scripts/tests/local-stack-migrate.test.sh` — deferred (close unit): follow-up
- [x] T035 [US2] (finding 6, `crates/micold-daemon/src/orchestrator/auth_check.rs:462`) Make the guard also scan `ci/overlays/*.yaml`; proof: `scripts/build-lock.sh cargo test -p micold-daemon auth_check`

## Phase 7: Convergence

Found by the close unit's converge (2026-12-18). Not built in this feature: recorded as follow-ups in `autopilot.yml`, the orchestrator decides whether they become a new issue or milestone.

- [x] T036 Make a session carried over from the sidecar stack follow FR-021 after the upgrade (not resumed by the new daemon pod, or resumed with its task env `MICOLD_TASK_*` so gh/git get the project token) (BUG-2657, patched below)
- [x] T036a (BUG-2657) Regression test: `ws_stateless_restart::a_carried_session_with_no_task_row_gets_its_projects_token_when_resumed` fails on main (no task env on a resumed session with no task-book row)
- [x] T036b (BUG-2657) `rehold_locations` also orders the own checkout of each registry placement on the restarting daemon that the task book does not name (`directory.rs carried_locations`)
- [x] T036c (BUG-2657) Carry the clones' `.claude/worktrees` and Claude's `projects/` and `sessions/` history in the migration (`MIG_EXCLUDES` leaves out build dirs of the worktrees instead; owner's decision, reverting #2759's exclusion), and assert in M4 (`m4_carried_session_has_task`, prompting the carried session if it is idle) that the carried session has `MICOLD_TASK_SOCK` and that an uncommitted file in its `.claude/worktrees` worktree is carried
- [x] T037 Bring the `kube-prod-e2e` shard timeouts (`local` 35, `upgrade` 60 min) within 25 minutes by moving work to another shard, or amend SC-008 with the owner's decision per SC-008 (contradicts) — done by splitting (owner decision, SC-008 not amended): `local-a`/`local-b` and `upgrade-a`/`upgrade-b`/`upgrade-c` (`MICOLD_E2E_PART`), every shard `timeout-minutes: 25` pinned by `scripts/tests/e2e-inventory.test.sh` (T032); new row M3b

## Phase 8: BUG-2925 (local stack without port forwarding)

Decision and design: [bugs/BUG-2925.md](bugs/BUG-2925.md). In order; tests first.

- [ ] T038 [US4] (BUG-2925) Regression test, red on main, in `scripts/tests/local-stack-kind.test.sh`: `up` starts no `kubectl port-forward` and returns 0 after the summary; the kind config maps `127.0.0.1:<API>` and `:<web>` to 30730 and 30731; `MICOLD_LOCAL_EPHEMERAL=1` waits and deletes on TERM; a kept cluster without these mappings is refused naming `local-stack-down` with nothing changed; a rerun of a kept cluster does not fail on its own ports; a port in use before `kind create` exits 1; a custom web port is passed to the helmfile as `webPort`. Replace the forward cases and list each removed assertion with its reason in `removed-assertions.md` (FR-017)
- [ ] T039 [US4] (BUG-2925) `micold-daemon relay --listen <addr> --to <loopback addr>`: a TCP relay in a new module of `crates/micold-daemon` (tests first: bytes both ways, half-close, an unreachable target closes the client, a non-loopback `--to` is refused); it exits on SIGTERM
- [ ] T040 [US4] (BUG-2925) Chart: `web.service.nodePort`, `orchestrator.api.nodePort`, `relayPort` (default off), the `api-relay` container and NodePort Services, the render failures of the BUG record, `values.schema.json`, the chart README; set them in `deploy/environments/local/micold.yaml`; extend the allow list of `scripts/tests/chart-local.test.sh` and keep the production render unchanged; a failing render test for each refused value combination
- [ ] T041 [US4] (BUG-2925) `deploy/kind/local.yaml` port mappings; `local-stack-kind.sh`: substitute the ports, move the in-use check from `local-stack.sh`, refuse a kept cluster without the mappings, pass `webPort` (`deploy/helmfile.yaml.gotmpl`, `orchestrator.allowOrigins`) for a custom web port, start no forward, return unless ephemeral; update the messages of `local-stack-doctor.sh` and `mise.toml`, the script headers and the comments of `deploy/kind/local.yaml` and `deploy/environments/local/micold.yaml`
- [ ] T042 [US2] (BUG-2925) `scripts/e2e/e2e-kind-local.sh`: `up` expects the command to return (ephemeral: to stay); L07 drops its `stop_stack` (the command has returned), deletes the web pod too and probes the published ports after the restarts, asserts loopback-only port bindings and no forward of the stack; update `e2e-inventory.txt` L07
- [ ] T043 [US4] (BUG-2925) Docs: `docs/user-guide/web-client.md`, `docs/development/client.md`, `docs/development/kube-e2e.md`

**Bugfix**: 2026-12-24 — BUG-2925 Updated from bugfix patch
