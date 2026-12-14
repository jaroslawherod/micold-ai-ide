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
- **Phase**: tasks
- **Next step**: milestone M1 after the design PR merges.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2295 | Design | merged | a02901a22afa03d9bddbb0057fb58247efbba3de |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T022 | full | core behind the client API (fake provisioner), code ships in the design-amendment PR | amendment PR | in review |
| M2 | T023–T025 | full | chart provisioner RBAC | #… | pending |
| M3 | T026–T032 | full | pod start | #… | pending |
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. Open PR: #2521 (artifacts + M1 code); wait for CI, then M2. Red CI 49166295918 (web client diff coverage, wire.ts provisioned mapping) fixed by tests in packages/protocol/tests/wire.test.ts (attempt 1). Red CI 49245985368 (attempt 2): flake outside this flow, micold-daemon mcp `mcp_lifecycle_tools::a_hangup_after_the_accept_still_runs_the_removal` (15 s gone_within timeout, #1602 R2 path, untouched here; passes 5/5 locally); failed jobs rerun per tasks/ci.md, no code change. Failed again on 7bea9d892 (run 49258081899): escalated, see Open escalation. Merged origin/main on 2026-12-14 at the owner's request (conflicts: `orchestrator` mod list and link.rs imports, both kept). Red CI 49376655555 on 2bfa5e0a7 (shard 1/4): flake outside this flow, micold-daemon lib `change_reads::tests::reading_changes_leaves_the_tree_and_git_dir_byte_for_byte_unchanged` (SC-005 root hash changed, change_reads.rs:1078; file untouched by #2521, not seen on main, no issue); 5/5 locally; rerun of the failed job passed.

## Dropped by the Kubernetes-only decision

Owner decision 2026-12-13: Kubernetes is the only runtime; #2492 removes the rest. Requirements (spec.md table): FR-007 container/SSH parts, FR-012 (container kind, image choices, archive upload, limits), FR-013 (SSH host kind, host-key pinning), FR-016 container side and per-daemon AI CLI install selection, FR-020 SSH parts (key pair and pinned-key deletion, revoke notice), FR-024 "all three kinds", US1 scenarios 2/2a/2b (SSH start, host key confirm/change). Added FR-026 (no import of removed modules).
Old tasks: T004/T005 container+SSH variants, T008/T009 host-key pin rule, T011 `provision::start_linked` and its causes (replaced by neutral T011), T021, T022, T023 (container rules, archive upload endpoint and route), T024 (container sandbox test), T025 (container provisioner), T062 (container limits/AI CLI), T031–T035 (SSH host kind, host key, ssh sandbox test, docs), T038 container stop/remove, T039 and T063 (SSH stop/remove, key revoke notice), D8, D11, D15 (adapting `kube::start`, replaced by D1/D7), AI CLI install selection, `ssh_trust` table, `max_archive_bytes`, `[provisioning]` archive cap, `test-sandbox`/`test-ssh` verifications.
Code removed: core `orchestrator/provisioning/container.rs`; daemon `provisioning/{container.rs,upload.rs,secrets.rs}`; tests `provisioning_container_sandbox.rs`, `provisioning_upload.rs`; `RequestBody::{ScanHostKey,ConfirmHostKey}`, `ServerBody::HostKeys`, audit actions scan/confirm_host_key, upload route and `ApiOptions.provision_upload`; `ProvisionKind::{Container,Ssh}`, `KindSettings::{Container,Ssh}`, `ImageSelection`, `ResourceLimits`, `ai_clis`, `copy_percent`, `pin_fingerprint`/`require_pinned`/`PinRefusal`; `ssh_trust` table; `ProvisioningConfig.max_archive_bytes`; edits to `micold_core::{provision,sandbox,ssh}` reverted to origin/main. Renumbered tasks T001–T051, milestones M1–M6 (was M1–M8).
Still done and kept (trimmed): T001–T003, T004–T010, T012–T020, e2e API test, user guide.
Open risk: M1 proves everything against `FakeProvisioner`; `build_provisioning` registers no provisioner until M3.

## Open escalation

- **Category**: 5 Non-convergence — blocked by work outside my flow
- **Question**: PR #2521 is red twice on the same daemon MCP flake outside this flow; how should it get past it?
- **Options**:
  1. Rerun and merge on green (Recommended) — rerun run 49258081899's failed job; the flake stays tracked in #2564 for its own fix.
  2. Wait for the race fix — hold #2521 until #2564's flaky-removal item is fixed on main, then rerun.
  3. Fix the race in this PR — widen #1957's scope into the #1602 R2 self-delete path (not this flow's code).
- **Recommended**: Rerun and merge on green — the failure is in code #2521 does not touch, it passes locally, and it is already tracked.
- **Evidence**: runs 49245985368 (head 6a18b74f2) and 49258081899 (head 7bea9d892), shard 3/4, only failure `micold-daemon::mcp mcp_lifecycle_tools::a_hangup_after_the_accept_still_runs_the_removal` (crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs:1520, 15 s `gone_within` timeout; 1896 of 1897 pass). #2521 touches no file in that path (`git diff --stat origin/main...HEAD -- crates/micold-daemon`: orchestrator/provisioning only). Locally 5/5 passes. Main: 0 hits in 33 failed jobs of the last 8 failed main runs. Known flake: #2466 (closed, seen on #2444), #2564 (open, lists it failing once on PRs #2520, #2521, #2525).
- **Banner**: sent 2026-12-14

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
