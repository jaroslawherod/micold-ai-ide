# Autopilot ledger — #1957 <slug> [BUG-<issue>]

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1957 "feat: daemon provisioning moves into the orchestrator (container, SSH host, Kubernetes pod)"; labels: effort:high, flow:feature, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1957
- **Worktree branch**: feat/1957_triage-daemon-provisioning
- **Started**: 2026-12-08
- **Phase**: milestone M4
- **Next step**: M4 PR open; orchestrator waits on CI and merges; then M5.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2295 | Design | merged | a02901a22afa03d9bddbb0057fb58247efbba3de |
| #2521 | Design amendment + M1 | merged | 7c6bdd03cdf8c2ed3497e08c2f6bdc43187f03b0 |
| #2588 | M2 chart RBAC | merged | 70c51dcf7e16bd7e22fc47475f31bfbc5d4d7e3b |
| #2594 | M3 pod start | merged | 332ea0e1fb694cc0c82260a270e94c0208cf72ff |
| #2664 | M4 failures, version, stop, remove | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T022 | full | core behind the client API (fake provisioner), code ships in the design-amendment PR | #2521 | merged |
| M2 | T023–T025 | full | chart provisioner RBAC | #2588 | merged |
| M3 | T026–T032 | full | pod start | #2594 | merged |
| M4 | T033–T041 | full | failures, version, edit, stop, remove, kind e2e | #2664 | PR open |
| M5 | T042–T046 | full | web client | #… | pending |
| M6 | T047–T049 | full | restart, FR-025/FR-026 script, parity | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | design | 11721e0f3d5c6d8e1c92dd5d12d481f6b91f3d2c | aee08844351f344c76d6523315c7c92f504750a6:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 5 MAJOR, 3 MINOR (all fixed) |
| Plan review | 1 | design | cde282bd7861766d1aee2269a4cd191e62cc34ac | ef35eb8051072722b7f204d6c2a0294108cb3edc:cde282bd7861766d1aee2269a4cd191e62cc34ac | CHANGES: 1 BLOCKER (plan.md empty by my truncation bug), 5 MAJOR, 2 MINOR (all fixed: D15, D16 added, token minted at StartLinked, Clone step, FR/SC map, NEW marks) |
| Spec review | 2 | design | b1031ce273c32d24aa17c9a32939365e61c25a8f | 031565493399e166954d525da9c64e691a4cf852:11721e0f3d5c6d8e1c92dd5d12d481f6b91f3d2c | CHANGES: 1 MAJOR 3 MINOR (fixed) |
| Tasks review | 1 | design | 374a593fea082f5f87e545f527eb887a998c8dda | 620574a17d19705fecdb52e5b6e69a7a86847fdf:c2bf2ac0c7a5efa94cfdf2a5dd843ee6b27ac1bf | CHANGES: 6 MAJOR 2 MINOR (all fixed; M1 kept whole, foundations alone are no milestone) |
| Tasks review | 2 | design | a84d507a99d10c8795a788cdc08dd8df77d7ce80 | a84d507a99d10c8795a788cdc08dd8df77d7ce80:acd7554ed49a2230759f4c67960d9effeb9c29fd | CLEAN: 3 MINOR (fixed, prose only) |
| Plan review | 2 | design | e6d54059d2ef319e5b24e2d61c078251a8ca9855 | 97c4b41383e2f86d82f6c292457d38b430965d87:7bbab9c539ecc76007b3e3a4ca4d49c876bb1719 | CLEAN: 1 MINOR (fixed, prose only) |
| Spec review | 3 | design | d2321893270fafdb227915bba3e02bed086b0eaf | a1691bbe5f40d5e38de2a601b24b950ff96ef864:2f41d13b1d84026efbbf3dae0d6d6b428d244d0b | CHANGES: 2 MAJOR 3 MINOR (all fixed: storage wording, host-key scenarios) |
| Spec review | 4 | design | d2321893270fafdb227915bba3e02bed086b0eaf | 5c5194801b487c7ed1b027e5ca1549077614d7e6:d2321893270fafdb227915bba3e02bed086b0eaf | CLEAN: 2 MINOR (1 fixed in T039, 1 declined cosmetic 2a/2b numbering) |
| Spec review | 5 | design | f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | 74e9402be285b2e55e5918ca7cedc890134a6e5f:f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | CLEAN (fresh Sonnet review of rebased head; feature.json conflict kept main's) |
| Plan review | 3 | design | f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | 74e9402be285b2e55e5918ca7cedc890134a6e5f:f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | CLEAN (fresh Sonnet review of rebased head; feature.json conflict kept main's) |
| Tasks review | 3 | design | f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | 74e9402be285b2e55e5918ca7cedc890134a6e5f:f9239f2c3a19b6f3bd5a7cf6c8fd4e5dd478f4e0 | CLEAN (fresh Sonnet review of rebased head; feature.json conflict kept main's) |
| Spec review | 4 | design | 7f680bf5e5f070f39c6597e127939229ca397cdd | 576c73b6d547cbc6af499522264e8f4adf8de016:d80a78f48d7ce626b7ff8f4f4d0532be05e462d5 | CLEAN round 2 (sonnet) of amended artifacts: 1 MAJOR (Verify filter) + 1 MINOR fixed |
| Review B | 1 | M1 | 7f680bf5e5f070f39c6597e127939229ca397cdd | 576c73b6d547cbc6af499522264e8f4adf8de016:d80a78f48d7ce626b7ff8f4f4d0532be05e462d5 | CLEAN: 3 MINOR (Verify filter fixed, output_tail noted, plan-drift path shorthand accepted) |
| Review B | 2 | 2521 | d1de514f22e28521740623b5e1e12ca2c0261b5e | b08ac8cb24092c3a8367c511c1e4bca4975c37bf:d1de514f22e28521740623b5e1e12ca2c0261b5e | CLEAN: 1 MINOR (Verify local env: terminal_history_store setgid, stale shared e2e rlib; CI green) |
| Review B | 3 | 2521 | 94ab4a51ccca76f216226e6b316ded71ca412ed4 | c4e21763e34f21618d67573d7b84a66cdbbe94dd:94ab4a51ccca76f216226e6b316ded71ca412ed4 | CLEAN: fix diff since d1de514f2 (merge e33bde81e resolutions, 94ab4a51c); ws_viewer 8 pass, client_api 90 pass; no findings |
| Review B | 1 | M2 | f7dd04c70e113f06e38ba820ecaf751a836a838e | 718013e0612e0198b6af36f4334ff8c6f09724ca:12fecbd99029638fc05af3f26bb9d08390ff8d96 | CHANGES: 2 MAJOR 1 MINOR (all fixed: drift-M2.md, gates, test); review A declined/noted |
| Review B | 2 | 2588 | a09bb1a2e64b5a9d0981790a27f5a082f37f0d02 | eb6448c16ed339b653914af551bf43b2d58ede42:a09bb1a2e64b5a9d0981790a27f5a082f37f0d02 | CLEAN: fix diff 718013e06..12fecbd99 holds; chart-provisioner.test.sh 27 checks pass (helm) |
| Review B | 2 | M2 | a09bb1a2e64b5a9d0981790a27f5a082f37f0d02 | eb6448c16ed339b653914af551bf43b2d58ede42:a09bb1a2e64b5a9d0981790a27f5a082f37f0d02 | CLEAN: fix diff 718013e06..12fecbd99 holds; chart-provisioner.test.sh 27 checks pass (helm) |
| Review A | 1 | M3 | 0a8fa1db191a3253e44b516e4a750fdc7f1100c5 | 8b60343675e73b6c7f8ff2c6218ab7d7fa5db42f:430044783efeed96fa14aeee7bb2f6059fa485c6 | CHANGES: 5 MAJOR 3 MINOR (5 MAJOR, F7, F8 fixed; F6 declined) |
| Review B | 1 | M3 | 0a8fa1db191a3253e44b516e4a750fdc7f1100c5 | 8b60343675e73b6c7f8ff2c6218ab7d7fa5db42f:430044783efeed96fa14aeee7bb2f6059fa485c6 | CHANGES: 1 MAJOR (gate rows, run and recorded) 2 MINOR (doc Secret fixed, SQL-store note in drift-M3) |
| Review A | 2 | M3 | 0a8fa1db191a3253e44b516e4a750fdc7f1100c5 | 5b79046ff9e144a6baff59823842b1c79bad7d43:0a8fa1db191a3253e44b516e4a750fdc7f1100c5 | CLEAN: fix diff 430044783..0a8fa1db1 holds |
| Review B | 2 | 2594 | fe72b05b12494a9782b8156c455ed03d637212b3 | c237eec264036b6c1e06e9747bb27be8e37c80fe:fe72b05b12494a9782b8156c455ed03d637212b3 | CLEAN: fix diff holds; provisioning_pod 9, provisioning_cluster_rest 6 pass; 1 MINOR (no own tests for abandoned-create record and rollback wait) noted |
| Review B | 2 | M3 | fe72b05b12494a9782b8156c455ed03d637212b3 | c237eec264036b6c1e06e9747bb27be8e37c80fe:fe72b05b12494a9782b8156c455ed03d637212b3 | CLEAN: fix diff holds; provisioning_pod 9, provisioning_cluster_rest 6 pass; 1 MINOR (no own tests for abandoned-create record and rollback wait) noted |
| Review A | 1 | M4 | 149bd9ade5730d2cde58f2c873c78db32acb225b | b6696f8def69813c232c508ba86b926c08a0b829:8112ce2479e25c962f0e45c89422ec6f656f0655 | CHANGES: 7 MAJOR (probe unknown/offline/deadline, NeedsUpdate and non-version link report, replace stop failure, move_from race) all fixed; 1 MINOR declined |
| Review A | 2 | M4 | 149bd9ade5730d2cde58f2c873c78db32acb225b | 6b9739f1ec927d4f3fc1b70bac39c73ac56a6841:38a27b369aaf6f956f647203060dc89622fff45d | CLEAN: fix diff holds; 2 MINOR (const docs fixed; waiter reads non-version refusal as VersionMismatch, pre-existing, noted) |
| Review B | 1 | M4 | 149bd9ade5730d2cde58f2c873c78db32acb225b | b6696f8def69813c232c508ba86b926c08a0b829:8112ce2479e25c962f0e45c89422ec6f656f0655 | CHANGES: 2 MAJOR (stop probe None fixed, covered by A round 2; e2e-kind harness not wired: gate row records exclusion, follow-up for M6) 2 MINOR (drift paths, SC-005 wall-clock noted) |
| Review B | 2 | M4 | 2186508729bb42a49ac740e3deedc9c477781caa | 9ce4871f76e2e95679b41c47048b1bd15a3a14ca:2186508729bb42a49ac740e3deedc9c477781caa | CLEAN: T040 harness wired in M4 (round 1 MAJOR fixed, deferral to M6 rejected); 3 MINOR (pod selector fixed, wait-loop text fixed, helper image pull noted) |
| Review B | 2 | 2664 | 2186508729bb42a49ac740e3deedc9c477781caa | 9ce4871f76e2e95679b41c47048b1bd15a3a14ca:2186508729bb42a49ac740e3deedc9c477781caa | CLEAN: T040 harness wired in M4 (round 1 MAJOR fixed, deferral to M6 rejected); 3 MINOR (pod selector fixed, wait-loop text fixed, helper image pull noted) |
| Review A | 2 | 2664 | 2186508729bb42a49ac740e3deedc9c477781caa | 9ce4871f76e2e95679b41c47048b1bd15a3a14ca:2186508729bb42a49ac740e3deedc9c477781caa | CLEAN (A round 2 covered the fix diff; harness changes are scripts only) |
| Review A | 2 | M4 | 2186508729bb42a49ac740e3deedc9c477781caa | 9ce4871f76e2e95679b41c47048b1bd15a3a14ca:2186508729bb42a49ac740e3deedc9c477781caa | CLEAN (A round 2 covered the fix diff; later changes are scripts only) |
| Review B | 3 | 2664 | a57e1fefc19b1fc88219bbb561159ab229734215 | 779d3143d6485341ad0a10f64895985414ae71e6:97455e593f4295b2a812285b1f9f2f99e4957118 | CLEAN: red-CI fix (enroll+link listeners); 2 MINOR fixed (doc, half-made Secrets) |
| Review B | 3 | M4 | a57e1fefc19b1fc88219bbb561159ab229734215 | 779d3143d6485341ad0a10f64895985414ae71e6:97455e593f4295b2a812285b1f9f2f99e4957118 | CLEAN: red-CI fix; 2 MINOR fixed |
| Review B | 3 | 2664 | f8f56d2d4c216f14480412ba3bc91aa5773bee90 | 779d3143d6485341ad0a10f64895985414ae71e6:97455e593f4295b2a812285b1f9f2f99e4957118 | CLEAN: red-CI fix covered; head after merging origin/main (record-verdict.sh cannot append to a Markdown ledger since #2628, row added by hand) |
| Review B | 3 | M4 | f8f56d2d4c216f14480412ba3bc91aa5773bee90 | 779d3143d6485341ad0a10f64895985414ae71e6:97455e593f4295b2a812285b1f9f2f99e4957118 | CLEAN: red-CI fix covered; head after merging origin/main (record-verdict.sh cannot append to a Markdown ledger since #2628, row added by hand) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M4 | A | F8 MINOR remove with confirm=true does not re-check sessions | The remove confirmation names what is deleted; sessions of a daemon being removed go with it, and the owner confirmed the removal. |
| M3 | A | F6 MINOR missing allowed sign-in Secret ends as TimedOut{pod} | The cause names the pod step; a pre-check of the Secret belongs to the M4 failure causes (T033). |

## Handover

None.

## Dropped by the Kubernetes-only decision

Owner decision 2026-12-13: Kubernetes is the only runtime; #2492 removes the rest. Requirements (spec.md table): FR-007 container/SSH parts, FR-012 (container kind, image choices, archive upload, limits), FR-013 (SSH host kind, host-key pinning), FR-016 container side and per-daemon AI CLI install selection, FR-020 SSH parts (key pair and pinned-key deletion, revoke notice), FR-024 "all three kinds", US1 scenarios 2/2a/2b (SSH start, host key confirm/change). Added FR-026 (no import of removed modules).
Old tasks: T004/T005 container+SSH variants, T008/T009 host-key pin rule, T011 `provision::start_linked` and its causes (replaced by neutral T011), T021, T022, T023 (container rules, archive upload endpoint and route), T024 (container sandbox test), T025 (container provisioner), T062 (container limits/AI CLI), T031–T035 (SSH host kind, host key, ssh sandbox test, docs), T038 container stop/remove, T039 and T063 (SSH stop/remove, key revoke notice), D8, D11, D15 (adapting `kube::start`, replaced by D1/D7), AI CLI install selection, `ssh_trust` table, `max_archive_bytes`, `[provisioning]` archive cap, `test-sandbox`/`test-ssh` verifications.
Code removed: core `orchestrator/provisioning/container.rs`; daemon `provisioning/{container.rs,upload.rs,secrets.rs}`; tests `provisioning_container_sandbox.rs`, `provisioning_upload.rs`; `RequestBody::{ScanHostKey,ConfirmHostKey}`, `ServerBody::HostKeys`, audit actions scan/confirm_host_key, upload route and `ApiOptions.provision_upload`; `ProvisionKind::{Container,Ssh}`, `KindSettings::{Container,Ssh}`, `ImageSelection`, `ResourceLimits`, `ai_clis`, `copy_percent`, `pin_fingerprint`/`require_pinned`/`PinRefusal`; `ssh_trust` table; `ProvisioningConfig.max_archive_bytes`; edits to `micold_core::{provision,sandbox,ssh}` reverted to origin/main. Renumbered tasks T001–T051, milestones M1–M6 (was M1–M8).
Still done and kept (trimmed): T001–T003, T004–T010, T012–T020, e2e API test, user guide.
Open risk: M1 proves everything against `FakeProvisioner`; `build_provisioning` registers no provisioner until M3.

## Open escalation

None. (MCP flake escalation of 2026-12-14 resolved: rerun and merge on green; CI green on 2bfa5e0a7.)

## Follow-ups not done

- Flake on #2594 (outside this flow): ssh_real_concurrent::ssh_real_two_clients_share_one_daemon_and_one_leaving_leaves_the_other (rerun passed).

- Web client e2e `worktree-session.spec.ts:51` flaked once on #2521 (outside this flow; rerun passed).
- M2: with both `provisioner.enabled` and `orchestrator.edgeController.enabled`, the pod's one ServiceAccount is the provisioner's and the Edge Role is bound to it (the `<release>-orchestrator` account is still rendered, unused). The contract names only `<release>-provisioner`.
- M3: networkPolicy egress to the API server with `provisioner.enabled` (and the Edge controller) still open: left for M4.
- M2 review A (high): declined: default namespace = release namespace is the spec'd default (contract chart.md), now documented in the README. Open for M3/M4: networkPolicy egress to the API server when `provisioner.enabled` (the Edge controller has the same gap); the env vars are consumed in M3.

## Gates (M3: T026-T032)

| Gate | Status | Result |
|---|---|---|
| core pod.rs tests | run | 10 green |
| daemon provisioning_cluster_rest, provisioning_pod, config test | run | 6, 9, 1 green |
| scripts/autopilot/scoped-gate.sh | run | fmt, clippy green; core tests green except terminal_history_store `unix::the_directory_is_0700_and_the_file_0600` (local setgid env, known, untouched); daemon lib 692 pass, 1 local-env failure `git_credential::get_without_a_file...` (a real token in the env, untouched file) |
| chart-provisioner.test.sh | run | 27 checks pass (helm 4.3.2) |
| e2e-kind, sandbox | excluded | M4 owns the kind e2e; on demand in CI |

## Gates (M4: T033-T041)

| Gate | Status | Result |
|---|---|---|
| provisioning_version, _failure, _edit, _stop_remove, _supervisor, _pod, _client_api | run | 7, 5, 7, 7, 10, 8, 6 green |
| chart-provisioner.test.sh | run | 31 checks pass (helm 4.3.2) |
| scripts/autopilot/scoped-gate.sh | run | fmt, clippy green; core 2271+ green except terminal_history_store 0700 (local env, untouched); daemon lib 702 pass, 1 local-env failure git_credential (untouched); 8 provisioning_* targets green |
| doc-set check | run | pass |
| e2e-kind | run in CI only | T040 harness wired in `scripts/e2e-kind.sh` (provisioner mode: `ci/provisioner.yaml` install, owner token via local-link, add and start through the client API, then stop/remove/kube-system refusal) and a `provisioner` shard in ci.yml (websocat pinned); no kind cluster locally, so proof is the `kube-e2e` provisioner shard on PR #2664 (runs with the run-e2e label) |

## Follow-ups (M4)

- Red CI 50014052873 (attempt 1): the provisioner release had no enrollment listener, so no provisioning service (kind_unavailable). Fixed: chart refuses provisioner.enabled without enroll+link, ci/provisioner.yaml enables both, harness makes the CA and link Secrets, orchestrator warns. Still unproven until the provisioner shard runs green.
- T040 harness: wired in M4 (review B round 2 judged deferral to M6 unacceptable). Unproven until the `provisioner` kube-e2e shard runs green; helper image (alpine/git) is pulled on the kind node.
- SC-005 isolation probe asserts a 10% median bound on wall time; if it flakes on CI use a paused clock.
