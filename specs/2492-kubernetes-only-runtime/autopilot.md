# Autopilot ledger — #2492 kubernetes-only-runtime

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2492 — issue #2492 "Kubernetes is the only runtime: remove the container sandbox, SSH daemons, sidecar and local modes"; labels: none (in-progress, flow:feature set by issue.sh start)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2492
- **Worktree branch**: claude/project-thread-g2iazg
- **Started**: 2026-12-13
- **Phase**: done
- **Next step**: handoff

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
| #2613 | M7 | merged | 35cf4f489d70fe0c76ad5b1c09066d1a054c0b17 |
| #2853 | M5b (issue #2838) | merged | fadcc0e604c75e5d7881c10242927b06ac382b77 |
| #3013 | M6 (owner approved the merge by card) | merged | cf7db6380cc663176de5efe22c46f2769955ba58 |
| #3023 | M8 to M10 (owner approved the merge by card) | merged | a6bff5c9b |
| #3040 | M11 and M12 | merged | 7b3eb2d4f5be5687a4a05400f941efba49ab3ff0 |
| #3055 | M13, close | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M0 | T001-T002 | docs | ci-baseline.md before-measurements | #2506 | merged |
| M1 | T003-T013, T004a | full | K2 moves, old paths re-export | #2507 | merged |
| M2 | T014-T021, T018a | full | config --migrate, proof tests, check-removed-paths.sh | #2511 | merged |
| M3 | T022-T024 | full | pod-mode e2e beside shared-pod | #2512 | merged |
| M4 | T025a, T025-T027 | full | K1 tests off removed runtime; spawn tests on kind=kubernetes (needs G1) | #2590 | merged |
| M5a | T028c-T028d | light | chart default flips to pod (needs G1) | #2595 | merged |
| M5b | T028, T028a, T029-T031 | full | remove sidecar mode; done by issue #2838, not by this run | #2853 | merged |
| M6 | T032-T036, T033a, T034a | full | start only as kubernetes (G2 waived, decision 7) | #3013 | merged |
| M7 | T037-T039, T039a | full | client surface | #2613 | merged |
| M8 | T040-T042, T041a-d, T042a | full | remove sandbox/ | #3023 | merged |
| M9 | T043-T045, T044a-d, T045a | full | remove ssh/ | #3023 | merged |
| M10 | T046-T048, T047a-b | full | remove provision/, kube/ | #3023 | merged |
| M11 | T049-T051, T050a-b, T051a | full | packaging, scripts, CI | #3040 | merged |
| M12 | T052-T055 | docs | docs, upgrade note | #3040 | merged |
| M13 | T056-T057 | docs | close-out measurement (close unit) | #3055 | review |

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
| T033a | M6 unit | opus, default | unit | done | - | decision 7 records the waiver | Rust build: ledger only |
| T032 | M6 unit | opus, high | unit | done | - | `cargo test -p micold-daemon --test main config_load` 18 ok; with the refusals disabled in `cli.rs` the 2 real-binary tests fail (cycle 7); `idle_race`, `fatal_startup_is_logged` ok | full gate, workspace tests: CI |
| T033 | M6 unit | opus, high | unit | done | - | core `runtime_variants` 3 ok; orchestrator `store_migrations` ok (a row of a removed runtime) | full gate, workspace tests: CI |
| T034 | M6 unit | opus, high | unit | done | - | clippy workspace `-D warnings` 0; core lib 2734 ok, core main 2143 ok, then 1 fixed (`settings_contract_examples`), 2 failing only because this container is root; daemon lib 590 and main 127 ok; orchestrator targeted 58 ok; `retired-env-release.test.sh` ok on the release binary | full gate: CI; compose-example: no docker here; ssh_real*: feature-gated, PR #3002 deletes them |
| T035 | M6 unit | opus, high | unit | done | - | core `settings_*` 103 ok (2 root-only failures); `documentation-set.test.sh` ok | full gate, workspace tests: CI |
| T034a | M6 unit | opus, high | unit | done | - | core `runtime_variants::kubernetes_is_the_only_kind_and_runtime` ok, not ignored | full gate, workspace tests: CI |
| T036 | M6 unit | opus, high | unit | done | - | page-set and documentation checks ok | Rust build: docs only |
| T040-T048 | M8 to M10 unit (parts 1 and 2) | opus, high | unit | done | - | clippy workspace `-D warnings` green; T043 red then green (cycle 9); core, daemon and orchestrator tests: see the PR body; plan-drift M8, M9, M10 none; script suites guide-own-image, image-smoke, ci-plan, classify-change, documentation-set, e2e-images, check-ci-paths green | full gate, kube-e2e: CI; T042, T042a deferred to M11 (T050b) |
| T039a | M7 unit | opus, high | unit | done | - | `mise run client-e2e` here: 742 failed, every one `browserType.launch` (headless shell exit 127: no browser libraries on this host), not the diff; user guide Runs note updated | client-e2e: CI job `client-e2e` |
| T049-T051, T050a-b, T051a (with T042, T042a) | M11 unit | opus, default | unit | done | - | micold-core clippy, `ci_gate`, `release_publishes` tests; `cargo fmt --check`; suites classify-change, ci-plan, ci-plan-select, ci-plan-miss, ci-complete-verdict, e2e-images, guide-own-image, image-smoke, check-ci-paths, chart-secrets green | own-image build: no container daemon here, CI `kube-chart` runs it; full gate, kind jobs: CI |
| T052-T055 | M12 unit | opus, default | unit | done | - | SC-006 grep over docs, README, site, CLAUDE.md, .specify/memory: nothing starts a daemon outside Kubernetes; internal links and anchors ok (script); page-set, media-references, check-ci-paths, guide-own-image, local-stack-docs, documentation-set, classify-change, e2e-images, check-doc-set-complete, shared-build-doc, chart-secrets green; core `protocol_auth` 10 ok | `links.sh`: lychee is not installed here, CI's docs check runs it; full gate, kube jobs: CI |
| T056-T057 | close unit | opus, medium | unit | done | #3055 | `--list` counts of the four crates; core `runtime_variants` 4 ok and `every_runtime_is_listed` ok; clippy `-p micold-core --all-targets -D warnings`; fmt; daemon `config_load` 21 ok; check-doc-set-complete; plan-drift of every milestone: none left | full gate, kind and web jobs: CI |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | clarify | kube/ removed or kept | Remove if unused, K2 moved out first; checked no other caller | user | spec.md Clarifications Q1 |
| 2 | clarify | retired settings keys | Migration removes them, then support dropped: start-up fails naming key and migration (FR-018) | user | Q2 |
| 4 | plan | #2459/#2457 | Take over ("yes take over"): FR-006, FR-019, A2, M5 | user | spec.md Q4 |
| 5 | tasks | G2 release tag vs owner waiver | real release tag (conservative default) | owner | owner answer to orchestrator, 2026-12-13 | tasks.md rule 3 |
| 6 | tasks | R8 release between pod default flip and sidecar deletion | release required between M5a and M5b (G3) | owner | owner answer to orchestrator, 2026-12-13 | tasks.md rule 4 |
| 7 | M6 | G2: release tag before M6 | Waived: the owner picked "Clean up, then pilot use cases" on the architecture review card, 2026-12-25 13:58 UTC. No release tag needed; old config files are migrated by hand with `micold-daemon config --migrate`. Replaces decision 5 and tasks.md rule 3 | owner | https://claude.ai/artifact/5E2mGUK9bBBvtQd6Vu1FZs, relayed by the orchestrator |
| 8 | M5b | T028-T031 | Done by issue #2838 (PR #2853), which also removed the fixed daemons and the static-pod mode | orchestrator | merge fadcc0e604 |
| 9 | close | SC-002, SC-004, SC-005 not met: close #2492? | Close and accept the misses | user | decision card in the close thread, 2026-12-27 10:32 UTC |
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
| A | 2 | M7 | c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | a42353afa6618e99d9b34e073036c50096de3a57:c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | CLEAN (fix diff, sonnet) |
| B | 1 | M7 | c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | a42353afa6618e99d9b34e073036c50096de3a57:c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | CLEAN (Verify: client_api_ 11 ok, api-types check ok, client jest 19 ok, protocol jest 12 ok; no plan drift) |
| A | 1 | 2613 | 882bf6f4320be4551cdfe3d37e2a9aa197babf5e | f3485d53c169b112adf490f72011fb973603356a:67a538278a7b2b1cad525b4ce68dc964ab86afcd | CHANGES: F1 MAJOR e2e host kind fixed; F2, F3 MINOR fixed |
| A | 2 | 2613 | c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | a42353afa6618e99d9b34e073036c50096de3a57:c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | CLEAN (fix diff, sonnet) |
| B | 1 | 2613 | c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | a42353afa6618e99d9b34e073036c50096de3a57:c0b534da797297d8db596b6a3aa4c6b1a3411ce0 | CLEAN (Verify green; no plan drift) |
| A | 1 | M6 | fbc6a1a1f02669246be5fa1e876805996d05cad0 | 026f6f08edfc20d39c6c087884309d8dc82c9045:fbc6a1a1f02669246be5fa1e876805996d05cad0 | CHANGES: 3 MAJOR (orchestrator store moved without data_dir; migration command without the file; daemon.home ignored), 3 MINOR; all fixed |
| B | 1 | M6 | fbc6a1a1f02669246be5fa1e876805996d05cad0 | 026f6f08edfc20d39c6c087884309d8dc82c9045:fbc6a1a1f02669246be5fa1e876805996d05cad0 | CHANGES: 1 MAJOR (US5 scenario 1: removed kind not shown as unsupported), 3 MINOR; all fixed |
| A | 2 | M6 | cd021178087acea0ec94a848cc55874a8c438542 | 7973784a3279bd79e7d918c36d068afba3187327:cd021178087acea0ec94a848cc55874a8c438542 | CHANGES: 1 MAJOR (retired settings checked before daemon.home is taken), 2 MINOR; all fixed |
| B | 2 | M6 | cd021178087acea0ec94a848cc55874a8c438542 | 7973784a3279bd79e7d918c36d068afba3187327:cd021178087acea0ec94a848cc55874a8c438542 | CLEAN |
| A | 3 | M6 | 0179b1c2e7b4fa0335447c5fc924585aa961ccdf | cd021178087acea0ec94a848cc55874a8c438542:0179b1c2e7b4fa0335447c5fc924585aa961ccdf | CLEAN (fix diff) |
| B | 3 | M6 | 0179b1c2e7b4fa0335447c5fc924585aa961ccdf | cd021178087acea0ec94a848cc55874a8c438542:0179b1c2e7b4fa0335447c5fc924585aa961ccdf | MINOR-ONLY (drift row for main.rs, added) |
| A | 4 | M6 | 5cc273bd51d07fbf68a70ac58ac0b3922d41b5f1 | 35a46b9c97705a0ab3a7905a1a4e0c6d8ef095cb:5cc273bd51d07fbf68a70ac58ac0b3922d41b5f1 | CLEAN (CI fix: test fixture, one test, one doc sentence) |
| B | 4 | M6 | 5cc273bd51d07fbf68a70ac58ac0b3922d41b5f1 | 35a46b9c97705a0ab3a7905a1a4e0c6d8ef095cb:5cc273bd51d07fbf68a70ac58ac0b3922d41b5f1 | CLEAN (CI fix: test fixture, one test, one doc sentence) |
| A | 1 | M8 | dbba9d3f3dd5619325706e587eb37c452e6f01ff | e87630b36d70744c1c442d12dcb5e5c1b0f96eaf:dbba9d3f3dd5619325706e587eb37c452e6f01ff | CHANGES: 2 MAJOR, 1 MINOR (fixed) |
| B | 1 | M8 | dbba9d3f3dd5619325706e587eb37c452e6f01ff | e87630b36d70744c1c442d12dcb5e5c1b0f96eaf:dbba9d3f3dd5619325706e587eb37c452e6f01ff | MINOR-ONLY (3, fixed) |
| A | 2 | M8 | bbd457360ac0b478b2bcabb1bf7ac356c4ed19d3 | dbba9d3f3dd5619325706e587eb37c452e6f01ff:bbd457360ac0b478b2bcabb1bf7ac356c4ed19d3 | CLEAN (fix diff) |
| B | 2 | M8 | bbd457360ac0b478b2bcabb1bf7ac356c4ed19d3 | dbba9d3f3dd5619325706e587eb37c452e6f01ff:bbd457360ac0b478b2bcabb1bf7ac356c4ed19d3 | CLEAN (fix diff) |
| A | 1 | M11 | ec525a3c0674a477263228caf80d243f81a6171a | 847fd92df99a16f7aeb5ac90a3f7980f2388d929:ec525a3c0674a477263228caf80d243f81a6171a | CHANGES: 4 MAJOR, 1 MINOR (fixed) |
| B | 1 | M11 | ec525a3c0674a477263228caf80d243f81a6171a | 847fd92df99a16f7aeb5ac90a3f7980f2388d929:ec525a3c0674a477263228caf80d243f81a6171a | CHANGES: 1 MAJOR, 3 MINOR (fixed) |
| A | 2 | M11 | 4da86621436b2dea6409db9aed96be6993fc75ef | ec525a3c0674a477263228caf80d243f81a6171a:4da86621436b2dea6409db9aed96be6993fc75ef | CLEAN (fix diff) |
| B | 2 | M11 | 4da86621436b2dea6409db9aed96be6993fc75ef | ec525a3c0674a477263228caf80d243f81a6171a:4da86621436b2dea6409db9aed96be6993fc75ef | MINOR-ONLY (upgrade section sentence, added) |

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

- Declined A M2 F3 (migration shares `settings.json.bak` with the corrupt-file recovery; no store lock) and F5 (FR-017 test goes through `canonicalize_best_effort` only): MINOR.
- Env-only test failures here, unrelated: `terminal_history_store` 0700 mode, daemon `git_credential` get test, daemon cold-start and journald tests.
- Not in M5a's tasks (T028c-T028d), carried to M5b: the `pod` shard of `kube-e2e` installs pod mode with `daemons.count=0` (orchestrator side only). A daemon pod needs an enrollment token the orchestrator issued (client API `CreateEnrollmentToken`; a random Secret is refused, review A M3 F1). Mint one in `scripts/e2e-kind.sh`, create `micold-daemon-tokens`, scale to 1 and wait, so a session runs in a daemon pod (US2.4). T024 note: the relay posts only to loopback, pinned by `a_url_that_is_not_loopback_is_never_posted_to` (no red phase: pins existing behaviour).

- M5a review A+B (one sonnet reviewer, snapshot 60873d2b:e26151e39): CLEAN; one MINOR (README whitespace) fixed.

- M6: PR #3002 (#2998) merged before this one and deleted the `sandbox_real_*` daemon suites, `ssh_real*` and `test-ssh`; part of T041c is done there.
- After M10: the write path of `startup_edit` and `env_allowlist_edit` has no caller that can succeed (a pod's file is provisioned, so `editable` is always false), nor have the web client's edit forms for them. Remove both, or give pods a way to save.
- After M10: `[listen] tcp` is accepted and never served, and `Transport::Loopback` with its tests exists only for the handshake-timeout test; the `MICOLD_IMAGE_REFERENCE` warning still names `daemon.image`, which is ignored.
- After M10: `[[ai.cli]]` keys `settings_file` and `place` are documented and validated, but nothing applies them in a pod: only the host and SSH seeding did, unused since M6 and now deleted. Apply them in a pod or refuse them. `ai_cli::place_target` and `settings_file_name` are kept for that.
- After M10: `sessions/link` and `path_insert::plan_insertion` have no production caller (desktop leftovers).
- M12: FR-015's changelog entry is open: release-please takes none from a title starting `#2492:` (drift-M12.md). Owner to choose.
- M12: `.claude/skills/speckit-autopilot/tasks/gate.md` (lines 9, 42-43) still names the real-runtime sandbox job.
- M12: `[ssh] dir` in `daemon.toml` is accepted and used for nothing; remove the key.
- After M11: a pod the orchestrator creates runs `/micold-daemon`, but the published `micold-daemon` image has it only in `/usr/local/bin`, so `daemons.image` cannot name that image as it is. Put the daemon at both paths, or publish `packaging/orchestrator/Dockerfile --target daemon`.
- After M11: neither daemon image has `git-lfs`, which the basic image had.

- Close: SC-002, SC-004 and SC-005 are not met as written (`ci-baseline.md`). The owner accepted this on 2026-12-27 (decision 9): close #2492.
- Close, `tdd/verification.md` finding 2 (HIGH, open): no test fails when the relink of the AI CLI sign-in at a session's start is removed (`relink_ai_cli_sign_ins_before_launch` in the daemon's `state.rs`). A test needs the delivery root `/run/micold` to be injectable, so it is a source change.
- Close, finding 4: the same dead write paths as the `startup_edit` and `env_allowlist_edit` note above.
- Close: `ssh_resolved_hostname` and its callers still have comments about a "host-process daemon" and a "container daemon".

## Tokens

Append-only, written at each phase end and at the handoff by `scripts/autopilot-tokens.py --ledger`. `unit` rows hold the change since the last rows of that unit; `total` and `model` rows are cumulative. Sum only `unit` rows.

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| M7 | unit | orchestrator | sonnet-5-5 | high | self | 486 | 15540019 | 595910 | 51566 | 3004137 | 179096 | 148 | 5 | - |
| M7 | unit | Review A M3 2492 [a061b1] | opus-5-5 | high | unit | 28 | 565789 | 58719 | 10421 | 182111 | 108 | 17 | 0 | - |
| M7 | unit | general-purpose [a2ed5e] | sonnet-5-5 | high | unit | 16 | 285796 | 53859 | 5036 | 121099 | 44 | 7 | 0 | - |
| M7 | unit | Re-review tasks 2492 round 3 [a358fe] | sonnet-5-5 | high | unit | 12 | 153938 | 28102 | 2635 | 63708 | 22 | 6 | 0 | - |
| M7 | unit | Review A M1 2492 current head [a3b7b8] | sonnet-5-5 | high | unit | 18 | 278497 | 44687 | 3613 | 101791 | 86 | 9 | 0 | - |
| M7 | unit | Re-review M1 2492 round 2 [a49f7d] | sonnet-5-5 | high | unit | 22 | 273581 | 23336 | 3333 | 73215 | 2195 | 12 | 0 | - |
| M7 | unit | Milestone M3 2492 [a4fd25] | sonnet-5-5 | high | unit | 98 | 4006807 | 245086 | 31398 | 864126 | 2255 | 48 | 1 | - |
| M7 | unit | Re-review tasks 2492 round 2 [a55164] | sonnet-5-5 | high | unit | 10 | 131731 | 35711 | 3207 | 73857 | 26 | 5 | 0 | - |
| M7 | unit | Review A round 2 M2 2492 [a551b0] | sonnet-5-5 | high | unit | 8 | 47415 | 25989 | 1477 | 44621 | 11 | 2 | 0 | - |
| M7 | unit | Review plan 2492 [a55994] | opus-5-5 | high | unit | 14 | 225128 | 48372 | 7553 | 120757 | 69 | 10 | 0 | - |
| M7 | unit | Tasks 2492 [a628bd] | sonnet-5-5 | high | unit | 56 | 1612859 | 196530 | 33653 | 575269 | 1139 | 24 | 1 | - |
| M7 | unit | Milestone M2 2492 [a7093c] | sonnet-5-5 | high | unit | 122 | 6262635 | 304944 | 54251 | 1278821 | 1674 | 65 | 1 | - |
| M7 | unit | Milestone M1 2492 [a71566] | sonnet-5-5 | high | unit | 154 | 6829680 | 405279 | 41275 | 1396096 | 6100 | 73 | 2 | - |
| M7 | unit | Review A M2 2492 [a740ba] | opus-5-5 | high | unit | 36 | 811309 | 65157 | 11915 | 222188 | 119 | 18 | 0 | - |
| M7 | unit | Review B round 2 M2 2492 [a857b4] | sonnet-5-5 | high | unit | 12 | 125828 | 27263 | 1369 | 53519 | 497 | 7 | 0 | - |
| M7 | unit | Clarify 2492 [a86b28] | sonnet-5-5 | high | unit | 14 | 247256 | 45731 | 7424 | 119023 | 49 | 10 | 0 | - |
| M7 | unit | Spec 2492 [a86f89] | sonnet-5-5 | high | unit | 64 | 2420626 | 122922 | 32917 | 560364 | 374 | 34 | 0 | - |
| M7 | unit | Review B M0 2492 [a88a40] | sonnet-5-5 | high | unit | 6 | 50632 | 30353 | 2345 | 54735 | 23 | 5 | 0 | - |
| M7 | unit | Review B M1 2492 [a8cd85] | sonnet-5-5 | high | unit | 18 | 258651 | 39797 | 4005 | 95654 | 255 | 12 | 0 | - |
| M7 | unit | Re-review M1 drift fix [a97b02] | sonnet-5-5 | high | unit | 4 | 27848 | 18332 | 600 | 28704 | 6 | 2 | 0 | - |
| M7 | unit | Review B M2 2492 [aa2474] | sonnet-5-5 | high | unit | 22 | 392663 | 49584 | 4612 | 124328 | 392 | 13 | 0 | - |
| M7 | unit | general-purpose [aae695] | sonnet-5-5 | high | unit | 8 | 121383 | 55187 | 5386 | 108060 | 42 | 5 | 0 | - |
| M7 | unit | Re-review M1 fix diff [aaf7a2] | sonnet-5-5 | high | unit | 6 | 46842 | 26666 | 1683 | 46438 | 13 | 3 | 0 | - |
| M7 | unit | Review spec 2492 [abba9c] | opus-5-5 | high | unit | 26 | 498737 | 53845 | 9922 | 166816 | 90 | 14 | 0 | - |
| M7 | unit | Review B M3 2492 [ac4981] | sonnet-5-5 | high | unit | 8 | 77610 | 35914 | 2411 | 64716 | 30 | 4 | 0 | - |
| M7 | unit | Plan 2492 [ac560d] | sonnet-5-5 | high | unit | 36 | 874843 | 83402 | 23424 | 308893 | 256 | 16 | 0 | - |
| M7 | unit | Re-review spec 2492 fixes [ac6f7e] | sonnet-5-5 | high | unit | 10 | 132532 | 42363 | 2794 | 80187 | 24 | 5 | 0 | - |
| M7 | unit | Review A+B round 2 M3 [adcbdf] | sonnet-5-5 | high | unit | 8 | 50476 | 28948 | 1613 | 49306 | 22 | 3 | 0 | - |
| M7 | unit | Re-review plan 2492 r2 [add4ab] | sonnet-5-5 | high | unit | 8 | 88686 | 34614 | 2068 | 62484 | 18 | 4 | 0 | - |
| M7 | unit | Review tasks 2492 [ade72e] | opus-5-5 | high | unit | 20 | 491090 | 61873 | 9971 | 176325 | 91 | 15 | 1 | - |
| M7 | unit | Milestone M3 2492 part 2 [ae06e6] | sonnet-5-5 | high | unit | 12 | 143065 | 31286 | 1587 | 61361 | 59 | 6 | 0 | - |
| M7 | unit | Milestone M0 2492 [af82cb] | sonnet-5-5 | high | unit | 70 | 1562429 | 53800 | 12888 | 288003 | 942 | 34 | 0 | - |
| M7 | unit | Convert spawning tests M4 2492 [a03f0a] | opus-5-5 | high | unit | 90 | 3604648 | 119121 | 32622 | 672566 | 715 | 46 | 0 | - |
| M7 | unit | Review A round 2 M7 2492 [a0d5d5] | sonnet-5-5 | high | unit | 4 | 21802 | 29331 | 358 | 40638 | 7 | 2 | 0 | - |
| M7 | unit | general-purpose [a1bec6] | opus-5-5 | high | unit | 26 | 502613 | 49204 | 7710 | 150342 | 76 | 12 | 0 | - |
| M7 | unit | T025/T026 inventory M4 2492 [a22669] | opus-5-5 | high | unit | 136 | 6824093 | 299939 | 54561 | 1330274 | 2004 | 71 | 1 | - |
| M7 | unit | Triage red prod e2e job [a29586] | sonnet-5-5 | high | unit | 20 | 272199 | 41246 | 2733 | 92462 | 37 | 11 | 0 | - |
| M7 | unit | Review A+B M3 merge diff [a2e9f4] | sonnet-5-5 | high | unit | 12 | 146501 | 30490 | 2343 | 64490 | 22 | 6 | 0 | - |
| M7 | unit | Review B M7 2492 [a37024] | sonnet-5-5 | high | unit | 12 | 149768 | 34828 | 1736 | 67204 | 122 | 6 | 0 | - |
| M7 | unit | general-purpose [a37a1e] | opus-5-5 | high | unit | 20 | 402270 | 51652 | 10348 | 156552 | 93 | 9 | 0 | - |
| M7 | unit | Milestone M5a 2492 [a55417] | sonnet-5-5 | high | unit | 58 | 1440414 | 134752 | 15685 | 390964 | 1679 | 34 | 1 | - |
| M7 | unit | Review B M4 2492 [a70bfe] | sonnet-5-5 | high | unit | 16 | 329774 | 57374 | 5349 | 131456 | 46 | 9 | 0 | - |
| M7 | unit | Review A M7 2492 [a7aab5] | opus-5-5 | high | unit | 12 | 145593 | 33927 | 2036 | 67160 | 96 | 6 | 0 | - |
| M7 | unit | Milestone M4 2492 part 2 [a9a13e] | opus-5-5 | high | unit | 158 | 6556619 | 114616 | 41424 | 1006210 | 2744 | 90 | 0 | - |
| M7 | unit | TDD plan for M4 2492 [aa3e2c] | sonnet-5-5 | high | unit | 12 | 165174 | 40644 | 3794 | 86304 | 31 | 7 | 0 | - |
| M7 | unit | Review B M4 2492 round 2 [aa976c] | sonnet-5-5 | high | unit | 6 | 53221 | 24190 | 942 | 40276 | 10 | 3 | 0 | - |
| M7 | unit | Review A+B M5a 2492 [aadf49] | sonnet-5-5 | high | unit | 14 | 214669 | 44870 | 3790 | 96518 | 39 | 7 | 0 | - |
| M7 | unit | Milestone M4 2492 [ac1884] | opus-5-5 | high | unit | 106 | 4050812 | 369526 | 36882 | 1051505 | 3868 | 68 | 2 | - |
| M7 | unit | general-purpose [ad8bec] | opus-5-5 | high | unit | 60 | 2122104 | 92745 | 21435 | 435377 | 204 | 29 | 0 | - |
| M7 | unit | Milestone M3 re-review of merge diff [add7f5] | sonnet-5-5 | high | unit | 18 | 260261 | 35286 | 3928 | 89792 | 77 | 8 | 0 | - |
| M7 | unit | Milestone M7 2492 [ae0b3e] | opus-5-5 | high | unit | 150 | 6336845 | 251070 | 42228 | 1158812 | 15851 | 80 | 1 | - |
| M7 | total | run | - | - | - | 2362 | 78235761 | 4828372 | 678256 | 17699614 | 223848 | 1140 | 16 | 39 |
| M7 | model | model:opus-5-5 | opus-5-5 | - | - | 882 | 33137650 | 1669766 | 299028 | 6896995 | 26128 | 485 | 5 | - |
| M7 | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 1480 | 45098111 | 3158606 | 379228 | 10802619 | 197720 | 655 | 11 | - |
