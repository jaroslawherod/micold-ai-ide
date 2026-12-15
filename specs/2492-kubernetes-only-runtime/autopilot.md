# Autopilot ledger — #2492 kubernetes-only-runtime

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2492 — issue #2492 "Kubernetes is the only runtime: remove the container sandbox, SSH daemons, sidecar and local modes"; labels: none (in-progress, flow:feature set by issue.sh start)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2492
- **Worktree branch**: chore/2492_kubernetes-is-the-only-runtime-remove-the
- **Started**: 2026-12-13
- **Phase**: milestone M7
- **Next step**: M7 (client surface) in progress (opus, high). M5b waits on release G3; M6 waits on release G2

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2505 | design | merged | 803f728d36d2393206b20a815e621ab6db030c34 |
| #2506 | M0 | merged | f594a25b4d2d7c77a07475047b83a21ff9de453c |
| #2507 | M1 | merged | 0018ed73ef83d24e3ccb63c9ff1a1b32fea8ab7f |
| #2511 | M2 | merged | bb42ac3be208298ef76e9125a250c6ac96186804 |
| #2512 | M3 | merged | b571e0025d38616c1dba6d86b62de45640d13fb8 |
| #2590 | M4 | merged | 2e6edd6d20a441d17b70bc5f222fcba2e7f0078d |
| #2595 | M5a | merged | 838fe99355b7bd4923dbbb5dde7476718d16f273 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M0 | T001-T002 | docs | ci-baseline.md before-measurements | #2506 | merged |
| M1 | T003-T013, T004a | full | K2 moves, old paths re-export | #2507 | merged |
| M2 | T014-T021, T018a | full | config --migrate, proof tests, check-removed-paths.sh | #2511 | merged |
| M3 | T022-T024 | full | pod-mode e2e beside shared-pod | #2512 | merged |
| M4 | T025a, T025-T027 | full | K1 tests off removed runtime; spawn tests on kind=kubernetes (needs G1) | #2590 | merged |
| M5a | T028c-T028d | light | chart default flips to pod (needs G1) | #2595 | merged |
| M5b | T028, T028a, T029-T031 | full | remove sidecar mode (needs G3) | - | todo |
| M6 | T032-T036, T033a, T034a | full | start only as kubernetes (needs G2) | - | todo |
| M7 | T037-T039, T039a | full | client surface | - | running |
| M8 | T040-T042, T041a-d, T042a | full | remove sandbox/ | - | todo |
| M9 | T043-T045, T044a-d, T045a | full | remove ssh/ | - | todo |
| M10 | T046-T048, T047a-b | full | remove provision/, kube/ | - | todo |
| M11 | T049-T051, T050a-b, T051a | full | packaging, scripts, CI | - | todo |
| M12 | T052-T055 | docs | docs, upgrade note | - | todo |
| M13 | T056-T057 | docs | close-out measurement (close unit) | - | todo |

## Tasks

| Task | Assignee (unit, session) | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T025a | M4 unit (workers) | opus, high | unit | done | - | verify at b79485dd3: scoped-gate fmt+clippy green, core lib 2253 ok, core tests/main 2113 ok, stopped at core `terminal_history_store` 0700 check (setgid tmp dir here: 0o2700, not M4); targeted 14 daemon binaries green but the known orchestrator 3 (pass in main CI); clippy -D warnings: green; fmt: green | full gate, workspace tests: CI; sandbox/ssh real-runtime: on demand only (#2475) |
| T025 | M4 unit (worker) | opus, high | unit | done | - | `--list` counts per crate: core 4660/4660, daemon 3129/3131, e2e 87/87 | full gate: CI |
| T026 | M4 unit (worker) | opus, high | unit | done | - | touched binaries green (dial 27, route 23, resume 15, tls 14, core daemons_ 65, store 14, config_load 19); orchestrator binary 548/3 failed, same 3 fail before the change | full gate: CI; sandbox/ssh real-runtime jobs: on demand (#2475) |
| T027 | M4 unit | opus, high | unit | done | - | counts in specs/2492-kubernetes-only-runtime/removed-tests-m4.md (PR body to copy) | Rust build: PR text only |
| T028c | M5a unit | sonnet, medium | unit | done | - | chart-local.test.sh new checks red (values.yaml at sidecar) then green; other chart suites 0 FAIL (chart-local's 25 FAILs are the same before and after: no python yaml module here) | cargo: no Rust touched; full gate: CI |
| T028d | M5a unit | sonnet, medium | unit | done | - | chart-daemon-pods 20 ok, chart-defaults/provisioner/conformance/secrets/exposure/policy/edge 0 FAIL; helm lint ok | kube-chart, kube-e2e: CI |
| T037 | M7 unit | opus, high | unit | done | - | `grep -rn` over client_api, orchestrator, apps/client/src, packages/protocol: no sandbox, container/SSH creation, image choice or remote-host message; runtime words left only in `DaemonDetail.kind` and `editable` docs, fixtures, `runs.scope` (list in the PR) | Rust build: inventory only |
| T038 | M7 unit | opus, high | unit | done | - | red then green: core `client_api_schema::the_schema_names_no_removed_runtime`, client `RunsView` scope note; core `client_api_` 11 ok; protocol jest daemons+enrollment 12 ok; client jest 2107 ok + 1 fixture fixed (daemons.test.tsx), 19 ok after | full gate, workspace tests: CI |
| T039 | M7 unit | opus, high | unit | done | - | `scripts/api-types.sh` regenerated schema + TS; protocol and client typecheck green | full gate: CI |
| T039a | M7 unit | opus, high | unit | done | - | `mise run client-e2e` here: 742 failed, every one `browserType.launch` (headless shell exit 127: no browser libraries on this host), not the diff; user guide Runs note updated | client-e2e: CI job `client-e2e` |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | clarify | kube/ removed or kept | Remove if unused, K2 moved out first; checked no other caller | user | spec.md Clarifications Q1 |
| 2 | clarify | retired settings keys | Migration removes them, then support dropped: start-up fails naming key and migration (FR-018) | user | Q2 |
| 4 | plan | #2459/#2457 | Take over ("yes take over"): FR-006, FR-019, A2, M5 | user | spec.md Q4 |
| 5 | tasks | G2 release tag vs owner waiver | real release tag (conservative default) | owner | owner answer to orchestrator, 2026-12-13 | tasks.md rule 3 |
| 6 | tasks | R8 release between pod default flip and sidecar deletion | release required between M5a and M5b (G3) | owner | owner answer to orchestrator, 2026-12-13 | tasks.md rule 4 |
| 3 | clarify | constitution | Separate issue #2502; first removal milestone waits for it (FR-016, A6) | user | Q3 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 0e5ea9ee9 | 746b120:0e5ea9ee9 | CHANGES: 1 BLOCKER, 1 MAJOR (fixed) |
| Spec | 2 | fix diff | 96c616ef5 | 6b363f2:96c616e | CLEAN (2 MINOR fixed, prose only) |
| Plan | 1 | plan, research, data-model, contracts | 960753dae+ | 72c4664:58853c4 | CHANGES: 5 MAJOR (fixed) |
| Plan | 2 | fix diff | 8ca34c6 | f39888b:8ca34c6 | CLEAN (3 nits fixed, prose only) |
| Tasks | 1 | design | 28e2c742c7be0646cfc82f1cd7cf5a147418baea | 56e2b42:3151ada | CHANGES: 4 MAJOR (fixed) |
| Tasks | 2 | design | 28e2c742c7be0646cfc82f1cd7cf5a147418baea | 60ce8e3:3151ada | CHANGES: 2 MAJOR listing (fixed) |
| Tasks | 3 | design | 28e2c742c7be0646cfc82f1cd7cf5a147418baea | 040c5e0:6514215 | CLEAN (1 MINOR: range IDs, accepted) |
| B | 1 | M0 | 40d9d65d0f2c5f74eb68c73232f32135c1a63698 | ece201a:c5abd10 | CLEAN |
| A | 1 | M1 | a57a97fea233030fd791d90e5cb70a0b096e923d | e37369c8b903517640864af26dbe1f36e0a80226:887c97936956de1aca19525e28fa1c5b544240df | CLEAN (5 nits, declined or recorded as follow-ups) |
| B | 1 | M1 | a57a97fea233030fd791d90e5cb70a0b096e923d | e37369c8b903517640864af26dbe1f36e0a80226:887c97936956de1aca19525e28fa1c5b544240df | CHANGES: 1 MAJOR (drift-M1.md added, fixed, doc only) |
| B | 2 | M1 | 2b6c274704b6e7b03320b520f5df48400bb30d63 | 2abf15759e396ced584ec84072b8347ea53ffef2:2b6c274704b6e7b03320b520f5df48400bb30d63 | CLEAN (re-review after merge of origin/main and the drift record) |
| A | 2 | M1 | f7e8ecef2cfdb59cedd7c56c6679a274f01c1943 | 77cec4164e3f139621d9a19396a8add032c9ca7a:f7e8ecef2cfdb59cedd7c56c6679a274f01c1943 | CLEAN (fresh review of the full diff at this head) |
| A | 3 | M1 | 76600b1f7ae2874a63aff541bf3186dd4b8dbecd | 9737457e81eca698b423e7b8ee4c8d2c077d7cef:76600b1f7ae2874a63aff541bf3186dd4b8dbecd | CLEAN (fix diff: state.rs back to origin/main, reviewed at 371acb60a) |
| B | 3 | M1 | 76600b1f7ae2874a63aff541bf3186dd4b8dbecd | 9737457e81eca698b423e7b8ee4c8d2c077d7cef:76600b1f7ae2874a63aff541bf3186dd4b8dbecd | CHANGES: 1 MAJOR at 371acb60a (drift row path spelled short), fixed, prose only, plan-drift.sh exit 0 checked |
| B | 4 | M1 | a801e949a0e09018754c241d2695c184ef6c1de7 | 3eb650044b7380c1c18cb6d7c88563a8041f648b:a801e949a0e09018754c241d2695c184ef6c1de7 | CLEAN (fix diff of the drift row, re-reviewed) |
| A | 1 | M2 | 593096129fa5a0e7594c53b14a158f4e282d34d5 | ed103eeeae61fa029931ba5e002798c7696e6bc4:1d18c41e252c212b8dcce3de445431650363ddd8 | CHANGES: 2 MAJOR (F1 declined: CI helm wiring is M11, follow-up; F2 fixed by a test pinning the foreign-home case), 3 MINOR |
| B | 1 | M2 | 593096129fa5a0e7594c53b14a158f4e282d34d5 | dc01f0de534b74a679e1b477e6de0bba30d03261:593096129fa5a0e7594c53b14a158f4e282d34d5 | CLEAN (1 MINOR) |
| A | 2 | M2 | 1d18c41e252c212b8dcce3de445431650363ddd8 | ed103eeeae61fa029931ba5e002798c7696e6bc4:1d18c41e252c212b8dcce3de445431650363ddd8 | CLEAN (fix diff) |
| B | 2 | M2 | 1d18c41e252c212b8dcce3de445431650363ddd8 | ed103eeeae61fa029931ba5e002798c7696e6bc4:1d18c41e252c212b8dcce3de445431650363ddd8 | CLEAN (re-review of fix diff) |
| A | 1 | M3 | c64389cd5793089bfd4ae807dc377ccfca124895 | 5b6f194acf51afa9ac2512b281a233c9d9108b0a:c64389cd5793089bfd4ae807dc377ccfca124895 | CHANGES: 1 BLOCKER (random enrollment token refused: install with count 0, minting is a ledger follow-up), 1 MAJOR (test could not fail: fixed), 1 MINOR fixed |
| B | 1 | M3 | c64389cd5793089bfd4ae807dc377ccfca124895 | 5b6f194acf51afa9ac2512b281a233c9d9108b0a:c64389cd5793089bfd4ae807dc377ccfca124895 | CHANGES: 1 MAJOR (drift-M3.md added, fixed), 2 MINOR accepted (ledger follow-up) |
| A | 2 | M3 | bf3af79ec67eb801b9e95c82b1841a77246ee862 | 64de8832d58ab7c9ab771254e193b01ebeef67ec:bf3af79ec67eb801b9e95c82b1841a77246ee862 | CLEAN (fix diff, after origin/main merge: already up to date) |
| B | 2 | M3 | bf3af79ec67eb801b9e95c82b1841a77246ee862 | 64de8832d58ab7c9ab771254e193b01ebeef67ec:bf3af79ec67eb801b9e95c82b1841a77246ee862 | CLEAN (re-review of fix diff) |
| A | 3 | M3 | 63ae4c595e99c5175650905132dc7c1a77cca972 | e07d3e51bf535b409662437825ac890276b188bf:63ae4c595e99c5175650905132dc7c1a77cca972 | CLEAN (merge-only re-review, subagent: PR diff unchanged vs bf3af79ec) |
| A | 3 | 2512 | 63ae4c595e99c5175650905132dc7c1a77cca972 | e07d3e51bf535b409662437825ac890276b188bf:63ae4c595e99c5175650905132dc7c1a77cca972 | CLEAN (merge-only re-review, subagent: PR diff unchanged vs bf3af79ec) |
| B | 3 | M3 | 63ae4c595e99c5175650905132dc7c1a77cca972 | e07d3e51bf535b409662437825ac890276b188bf:63ae4c595e99c5175650905132dc7c1a77cca972 | CLEAN (merge-only re-review, subagent: PR diff unchanged vs bf3af79ec) |
| B | 3 | 2512 | 63ae4c595e99c5175650905132dc7c1a77cca972 | e07d3e51bf535b409662437825ac890276b188bf:63ae4c595e99c5175650905132dc7c1a77cca972 | CLEAN (merge-only re-review, subagent: PR diff unchanged vs bf3af79ec) |
| A | 1 | M4 | e0ba4aef9705884f0a2937799c3a6e78263c759d | 2ad70b1af33a994662114ea7e08ebacb86bf3ff2:4a9f0eeaaf2a7ff814cd2ac5cbe902c27eb0e5b7 | CHANGES: 1 important (client-spawned tests could write daemon.toml to the real data dir) fixed; 3 nits: duplication and stale comments fixed, idle_stop-off leak declined |
| B | 1 | M4 | 8e0df1a90400c2f9e2c8f8f4987034545c17f95f | 29e2799ce2f40e68f62320024441a28b21cd0004:e0ba4aef9705884f0a2937799c3a6e78263c759d | CHANGES: 3 MAJOR (no drift-M4.md; T025a ticked with idle_race/fatal_startup deferred; inventory row claim) fixed; 2 MINOR fixed |
| B | 2 | M4 | dca71232b2f0df651b888ed74d71087d0ec3f40c | 17e3e849e432966097caf3c56faeb2459eca735d:8e0df1a90400c2f9e2c8f8f4987034545c17f95f | CLEAN (fix diff; plan-drift: no drift; 1 MINOR wrap fixed) |
| A | 2 | M4 | b79485dd3f6eafa198ab716e11231e85cbb5a72d | 227da86e5b94bceb052c4d52a6127fcf0d2911b6:dca71232b2f0df651b888ed74d71087d0ec3f40c | CLEAN |
| B | 2 | M4 | b79485dd3f6eafa198ab716e11231e85cbb5a72d | 17e3e849e432966097caf3c56faeb2459eca735d:8e0df1a90400c2f9e2c8f8f4987034545c17f95f | CLEAN |
| A | 1 | M5a | cec9b0475d9ee01eeb2e77d2100df28d775f4424 | 60873d2b78390792b72a2442f3f223648e817400:e26151e39e0fd2df575a7279211ee6e8bd40909b | CLEAN (1 MINOR fixed, whitespace) |
| A | 1 | 2595 | cec9b0475d9ee01eeb2e77d2100df28d775f4424 | 60873d2b78390792b72a2442f3f223648e817400:e26151e39e0fd2df575a7279211ee6e8bd40909b | CLEAN (1 MINOR fixed, whitespace) |
| B | 1 | M5a | cec9b0475d9ee01eeb2e77d2100df28d775f4424 | 60873d2b78390792b72a2442f3f223648e817400:e26151e39e0fd2df575a7279211ee6e8bd40909b | CLEAN (1 MINOR fixed, whitespace) |
| B | 1 | 2595 | cec9b0475d9ee01eeb2e77d2100df28d775f4424 | 60873d2b78390792b72a2442f3f223648e817400:e26151e39e0fd2df575a7279211ee6e8bd40909b | CLEAN (1 MINOR fixed, whitespace) |
| A | 1 | M7 | 882bf6f4320be4551cdfe3d37e2a9aa197babf5e | f3485d53c169b112adf490f72011fb973603356a:67a538278a7b2b1cad525b4ce68dc964ab86afcd | CHANGES: F1 MAJOR e2e daemons.spec expected host kind, fixed; F2 MINOR docs narrower than code until M6, reworded; F3 MINOR mock comment, fixed |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M4 | A1 nit | `--config` spawners with `KubernetesTestConfig::default()` (idle_stop off) leak a daemon if the test panics | pre-existing shape (a panicking test also leaked the host daemon until its 30-min window); changing the default would change what idle tests assert; MINOR |
| M4 | A2 nit | autospawn, version_mismatch_resolves refuse on Windows | Linux is the only supported platform (ci.yml, #1897); refusing beats overwriting the user's file |
| M4 | A2 nit | guard compares lexically, `..` in XDG_DATA_HOME passes | every caller sets XDG_DATA_HOME to a tempdir join without `..`; MINOR |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M4 local only: orchestrator binary `restart::the_orchestrator_hosts_no_session_and_writes_only_its_registry`, `ws_review::an_unchanged_file_cannot_be_marked...`, `ws_review_pr::a_comment_is_anchored...` fail locally on the M4 base and branch alike, but PASS on origin/main in CI (run 49505676001, 70c51dcf7): a local-environment failure, not M4's and not main's. 4 client-spawn tests fail locally only with MICOLD_DAEMON_CONFIG set in the session env.

- M6: `idle_race.rs` (150 ms window, file takes whole seconds) and `fatal_startup_is_logged.rs` (forces the fatal start through MICOLD_LISTEN_ADDR, never bound by a kubernetes daemon) are not on kind=kubernetes; `config_load.rs` real-binary runs test no-file start-up. Decide them with FR-003.
- M6/M7: autospawn, client_restart_input, version_mismatch_resolves, spawn_fd_hygiene start the daemon through the client's spawn path (no arguments) and rely on a kubernetes `daemon.toml` in the data dir (host default location); they break if M6 stops reading that location.
- M8/M10: `micold-daemon/src/state.rs` `with_sandbox_env` calls `sandbox::toolchain_path` and `provision::ai_cli` (not in K2); test `daemons_kube` still imports `kube::names::ResourceNames`, `sandbox::image::ImageRef`.
- M11: pod_unreachable's rendered cases skip without helm; run `MICOLD_CHART_REQUIRED=1 cargo test -p micold-daemon --test main pod_unreachable` in a CI job that has helm (review A M2 F1, declined for M2).
- Declined A M2 F3 (migration shares `settings.json.bak` with the corrupt-file recovery; no store lock) and F5 (FR-017 test goes through `canonicalize_best_effort` only): MINOR.
- M8/M10: `ai_cli_sign_in.rs` still imports `sandbox::{CredentialShare, CONTAINER_SECRETS_DIR}`; `kube_settings.rs` still imports `kube::credentials` and `sandbox::image::ImageRef` (research.md R4 verdict). Untangle before deleting those modules.
- Env-only test failures here, unrelated: `terminal_history_store` 0700 mode, daemon `git_credential` get test, daemon cold-start and journald tests.
- Not in M5a's tasks (T028c-T028d), carried to M5b: the `pod` shard of `kube-e2e` installs pod mode with `daemons.count=0` (orchestrator side only). A daemon pod needs an enrollment token the orchestrator issued (client API `CreateEnrollmentToken`; a random Secret is refused, review A M3 F1). Mint one in `scripts/e2e-kind.sh`, create `micold-daemon-tokens`, scale to 1 and wait, so a session runs in a daemon pod (US2.4). T024 note: the relay posts only to loopback, pinned by `a_url_that_is_not_loopback_is_never_posted_to` (no red phase: pins existing behaviour).

- M5a review A+B (one sonnet reviewer, snapshot 60873d2b:e26151e39): CLEAN; one MINOR (README whitespace) fixed.
