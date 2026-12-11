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
| M1 | T001–T025, T062, T029, T030 | full | core and container daemon | #… | pending |
| M2 | T026–T028, T061, T065 | full | failures, version mismatch, edit | #… | pending |
| M3 | T031–T035 | full | SSH host and host-key pinning | #… | pending |
| M4 | T036–T039, T063, T040 | full | stop and remove | #… | pending |
| M5 | T041–T045 | full | web client | #… | pending |
| M6 | T046–T047, T066 | full | chart provisioner RBAC | #… | pending |
| M7 | T048–T055, T064 | full | pod daemon | #… | pending |
| M8 | T056–T058 | full | restart, FR-025 script, parity | #… | pending |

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

Branch rebased onto origin/main after #2295 (not pushed, no M1 PR yet). Committed: T001-T023, T025, T030, T062 (HEAD 7acaa3482 at handover). Worker a06b0b24be18bf7ef (autopilot-worker) was dispatched for T029 and may still be running: uncommitted crates/micold-e2e/{Cargo.toml,src/ws.rs,tests/provisioning_api.rs} are its work; check `ps` for cargo of this worktree and `git log` before starting a builder. T024 file crates/micold-daemon/tests/provisioning_container_sandbox.rs is untracked and has NEVER compiled: run `clippy -p micold-core -p micold-daemon --all-targets --features micold-core/sandbox-real-runtime,micold-daemon/sandbox-real-runtime -- -D warnings` under scripts/build-lock.sh, fix, tick T024, commit `test(1957): container sandbox test (T024)`. Build lock is held by other worktrees for hours: run builds detached.
Next: finish T029 (e2e), T024; then scoped gate, review A (high) + review B, full gate, PR (pr.md; title ends `(#1957)`, body ends `Refs #1957`).
Known deviations to carry into review: tests of T015-T019/T021-T023 were written with code not strictly red-first; store is at orchestrator/db/provisioned.rs; ssh_trust has no store methods yet (M3); created_resources is JSON text; ProvisionState allows Starting/Running -> VersionMismatch; audit action for upload is provision.add; GetStartAttempt elapsed_ms is 0; PostgreSQL store round trip ignored here (no MICOLD_TEST_POSTGRES_URL); `mise run test-core` had 2 environmental failures in process::tests (confirm on main); the container provisioner is registered only when a Docker/Podman runtime answers and the sandbox link end-to-end is untested.

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
