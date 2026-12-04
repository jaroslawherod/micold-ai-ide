# Autopilot ledger — #1814 supervisor-watch-recovery

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions (issue #1814); labels: enhancement, in-progress, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #1814
- **Worktree branch**: claude/project-thread-xmjcg1
- **Started**: 2026-12-04
- **Phase**: plan written, review pending
- **Next step**: plan review round 2, then tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | tbd | tbd | Pure classifier (`recover limits`, `recover classify`, stateless rules) | - | planned |
| M2 | tbd | tbd | Ladder over Interventions rows, `recover record`, escalated marker, escalation text | - | planned |
| M3 | tbd | tbd | Skill and docs, Watcher on every wake, quickstart fixture run | - | planned |

## Decisions

- Clarify: both markers resolved from the repo (session_row has no context size or activity time: clear-resume and idle detection dormant until reported; defaults 2 restarts and 30 min kept, overridable). No escalation.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | spec | 5c8134755fef1065cfca68027638992d03f864aa | 0efe05be41905512a43f8a2398284c4a868e84b8:35f343d129dec4f7a292fdc5f6df37931876132f | CHANGES: 4 MAJOR 2 MINOR (fixed) |
| Spec review | 2 | spec | a6da7e9ba8b152748137194101180adb1e8bae68 | fe5e89cbb00a3a16d5a08a663948d2fc841005f3:0ebff1e3d750f50c5ab3b43b75a14fa9e26e7d2c | CLEAN: 2 MINOR (fixed, prose only) |
| Plan review | 1 | plan | 7d2dbcbbbe879087c9a8c2c1470b37b57bca8e05 | 111576dd09c7f07540d96cb61a179bc6161f686b:da10929174b0657b1922828f5ae7406c0e1397d2 | CHANGES: 1 MEDIUM 1 LOW (fixed) |
| Plan review | 2 | plan fix diff | pending | 232b188e309d621fddeefb884ec971dbf96cfbe4:7d2dbcbbbe879087c9a8c2c1470b37b57bca8e05 | pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
