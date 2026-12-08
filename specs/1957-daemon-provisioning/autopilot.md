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
- **Phase**: plan
- **Next step**: tasks unit.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | … | #… | pending / in-progress / in-review / ci / merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review B M1 | 1 | M1 | <git rev-parse HEAD, 40 hex> | <review-snapshot.sh tree:head> | CHANGES: 2 MAJOR |
| Spec review | 1 | design | 11721e0f3d5c6d8e1c92dd5d12d481f6b91f3d2c | aee08844351f344c76d6523315c7c92f504750a6:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 5 MAJOR, 3 MINOR (all fixed) |
| Plan review | 1 | design | cde282bd7861766d1aee2269a4cd191e62cc34ac | ef35eb8051072722b7f204d6c2a0294108cb3edc:cde282bd7861766d1aee2269a4cd191e62cc34ac | CHANGES: 1 BLOCKER (plan.md empty by my truncation bug), 5 MAJOR, 2 MINOR (all fixed: D15, D16 added, token minted at StartLinked, Clone step, FR/SC map, NEW marks) |
| Spec review | 2 | design | b1031ce273c32d24aa17c9a32939365e61c25a8f | 031565493399e166954d525da9c64e691a4cf852:11721e0f3d5c6d8e1c92dd5d12d481f6b91f3d2c | CHANGES: 1 MAJOR 3 MINOR (fixed) |
| Plan review | 2 | design | e6d54059d2ef319e5b24e2d61c078251a8ca9855 | 97c4b41383e2f86d82f6c292457d38b430965d87:7bbab9c539ecc76007b3e3a4ca4d49c876bb1719 | CLEAN: 1 MINOR (fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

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
