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
- **Phase**: milestone M3
- **Next step**: see Handover (finish M3 wiring, compile, tests, docs, reviews, PR).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2295 | Design | merged | a02901a22afa03d9bddbb0057fb58247efbba3de |
| #2521 | Design amendment + M1 | merged | 7c6bdd03cdf8c2ed3497e08c2f6bdc43187f03b0 |
| #2588 | M2 chart RBAC | merged | 70c51dcf7e16bd7e22fc47475f31bfbc5d4d7e3b |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T022 | full | core behind the client API (fake provisioner), code ships in the design-amendment PR | #2521 | merged |
| M2 | T023–T025 | full | chart provisioner RBAC | #2588 | merged |
| M3 | T026–T032 | full | pod start | #… | in progress |
| M4 | T033–T041 | full | failures, version, edit, stop, remove, kind e2e | #… | pending |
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M3 in progress (first unit hit the 150k cap). Branch merged with origin/main (M2 #2588 merged 70c51dcf7). All of the below is UNCOMMITTED-then-committed as one WIP commit, NOT pushed, and only partly compiled.

Done (core compiled, 10 tests green): `crates/micold-core/src/orchestrator/provisioning/pod.rs` (T026/T027: manifest builder, `names`, `labels`, `config_toml`, `DEFAULT_HELPER_IMAGE`; registered in that module's `mod.rs`). Impl was written before its tests (TDD order deviation, say so in the PR).

Written, NEVER COMPILED (run `scripts/build-lock.sh cargo check -p micold-daemon --lib` first; the build lock was held by other worktrees for 10+ minutes; `export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"`):
- `crates/micold-daemon/src/orchestrator/provisioning/{cluster.rs, cluster_rest.rs, fake_cluster.rs, pod.rs}` and `pub mod` lines in its `mod.rs` (T029, T031 provisioner; `PodProvisioner`, `PodConfig`, `StepBounds`, `availability(ns, has_token)`). Likely compile fixes: `ureq::tls::parse_pem`/`PemItem`/`RootCerts::Specific` API names (ureq 3.6), `Config::new_agent`, `force_send_body`, `send(String)`; `Step`/`ObjectKind` ordering derive; unused imports.
- Tests (T028, T030, never run): `crates/micold-daemon/tests/provisioning_cluster_rest.rs`, `crates/micold-daemon/tests/provisioning_pod.rs`. Run: `scripts/build-lock.sh cargo test -p micold-daemon --test provisioning_cluster_rest --test provisioning_pod`. The link-reporter in provisioning_pod.rs and ureq's `http_status_as_error(false)` are the likely trouble spots.
- `config.rs`: `ProvisioningSettings::with_env` (+ the two env consts) applied in `resolve`; no test yet (add one next to `the_provisioning_table_fills_its_settings_and_defaults`). It consumes the chart env vars.
- Chart: `deployment.yaml` now always sets `MICOLD_PROVISION_ADVERTISE_URL` (derived link Service URL when `provisioner.advertiseUrl` is empty, FR-015); `scripts/tests/chart-provisioner.test.sh` and the chart README updated (run `bash scripts/tests/chart-provisioner.test.sh`, needs helm).

Next steps (in order): 1) compile, fix, run the two daemon test files and `mise run test-core`-scoped core test; 2) T031 wiring: in `orchestrator/mod.rs` `build_provisioning` (it takes `auth.provisioning`; pass the `ProvisioningSettings`) build `RestCluster::in_cluster(ns)`, `PodProvisioner::new(Arc::new(cluster), PodConfig::new(ns, advertise_url, availability(Some(ns), cluster.is_some())))` and push it into `provisioners` (when no namespace/token, register nothing or an Unavailable one so FR-024 reports the reason); `PodConfig.helper_image` from `pod_image`? no: `pod_image` is the daemon image default only; 3) T032 docs: `docs/user-guide/kubernetes-daemons.md` and `provisioned-daemons.md` (pod start, steps, failure causes; allowed secrets: `micold-signin-<cli>` mounted at `/etc/micold/signin/<cli>`, git credential = allowed sign-in `git` with a `credentials` key in git-credential-store format; stop/remove not supported until M4); 4) tick T026–T032 in tasks.md, gate list rows, drift note if the plan differs (stop/remove typed Unsupported at step `CreatePod`); 5) scoped gate (`scripts/autopilot/scoped-gate.sh` detached + hold.sh), review A (code-review high) and review B (sonnet, rubrics/conformance.md) per tasks/verify.md, record every round with `scripts/autopilot/record-verdict.sh` (head before ledger commit), open the PR `feat(1957): start a pod daemon through the client API (#1957)`.

Decisions to record: network-policy egress to the API server is NOT handled in M3 (needs a `networkPolicy.apiServer` value, schema and chart test): left for M4, recorded under Follow-ups; document it as a limitation in kubernetes-daemons.md. AllowedSecret has no git variant, so the clone init container takes its credential from an allowed `SignIn { cli: "git" }` secret.

## Dropped by the Kubernetes-only decision

Owner decision 2026-12-13: Kubernetes is the only runtime; #2492 removes the rest. Requirements (spec.md table): FR-007 container/SSH parts, FR-012 (container kind, image choices, archive upload, limits), FR-013 (SSH host kind, host-key pinning), FR-016 container side and per-daemon AI CLI install selection, FR-020 SSH parts (key pair and pinned-key deletion, revoke notice), FR-024 "all three kinds", US1 scenarios 2/2a/2b (SSH start, host key confirm/change). Added FR-026 (no import of removed modules).
Old tasks: T004/T005 container+SSH variants, T008/T009 host-key pin rule, T011 `provision::start_linked` and its causes (replaced by neutral T011), T021, T022, T023 (container rules, archive upload endpoint and route), T024 (container sandbox test), T025 (container provisioner), T062 (container limits/AI CLI), T031–T035 (SSH host kind, host key, ssh sandbox test, docs), T038 container stop/remove, T039 and T063 (SSH stop/remove, key revoke notice), D8, D11, D15 (adapting `kube::start`, replaced by D1/D7), AI CLI install selection, `ssh_trust` table, `max_archive_bytes`, `[provisioning]` archive cap, `test-sandbox`/`test-ssh` verifications.
Code removed: core `orchestrator/provisioning/container.rs`; daemon `provisioning/{container.rs,upload.rs,secrets.rs}`; tests `provisioning_container_sandbox.rs`, `provisioning_upload.rs`; `RequestBody::{ScanHostKey,ConfirmHostKey}`, `ServerBody::HostKeys`, audit actions scan/confirm_host_key, upload route and `ApiOptions.provision_upload`; `ProvisionKind::{Container,Ssh}`, `KindSettings::{Container,Ssh}`, `ImageSelection`, `ResourceLimits`, `ai_clis`, `copy_percent`, `pin_fingerprint`/`require_pinned`/`PinRefusal`; `ssh_trust` table; `ProvisioningConfig.max_archive_bytes`; edits to `micold_core::{provision,sandbox,ssh}` reverted to origin/main. Renumbered tasks T001–T051, milestones M1–M6 (was M1–M8).
Still done and kept (trimmed): T001–T003, T004–T010, T012–T020, e2e API test, user guide.
Open risk: M1 proves everything against `FakeProvisioner`; `build_provisioning` registers no provisioner until M3.

## Open escalation

None. (MCP flake escalation of 2026-12-14 resolved: rerun and merge on green; CI green on 2bfa5e0a7.)

## Follow-ups not done

- Web client e2e `worktree-session.spec.ts:51` flaked once on #2521 (outside this flow; rerun passed).
- M2: with both `provisioner.enabled` and `orchestrator.edgeController.enabled`, the pod's one ServiceAccount is the provisioner's and the Edge Role is bound to it (the `<release>-orchestrator` account is still rendered, unused). The contract names only `<release>-provisioner`.
- M3: networkPolicy egress to the API server with `provisioner.enabled` (and the Edge controller) still open: left for M4.
- M2 review A (high): declined: default namespace = release namespace is the spec'd default (contract chart.md), now documented in the README. Open for M3/M4: networkPolicy egress to the API server when `provisioner.enabled` (the Edge controller has the same gap); the env vars are consumed in M3.

## Gates (M2: T023-T025)

| Gate | Status | Result |
|---|---|---|
| scripts/chart-check.sh (lint, kubeconform, 6 render tests) | run | ok, 18 values sets, chart-provisioner 27 checks |
| chart-edge-crd-rbac.test.sh | run | 19 checks passed |
| doc-set check | run | complete |
| Rust scoped gate | excluded | no Rust changed |
| e2e-kind SC-004 probe | excluded | M4 owns the kind e2e; CI runs on demand only |
