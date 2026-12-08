# Autopilot ledger — #1737 web-model-picker

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #1737 (rewritten at triage 2026-12-07): model picker in the web structured-session composer, beside the effort and permission-mode chips; related #2250 covers the same gap (reference it, do not duplicate). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1737
- **Worktree branch**: feat/1737_triage-web-composer
- **Started**: 2026-12-08
- **Phase**: clarify
- **Next step**: clarify unit: resolve FR-012 (model at session creation, #2250) and FR-013 (`/model` in the web composer).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Which issue owns the model picker, #1737 or #2250? | #1737; #2250 closed as duplicate when this merges | agent-resolved | spec.md#Context (issue body asks to decide; #1737 is the triaged parent-linked issue) |
| D2 | spec | Is #1736 (read-only viewers) a blocker? | No: the picker follows the chips' existing enable rule | agent-resolved | spec.md#Context, Composer.tsx EffortChip `enabled` |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 6cd2a4e130276218bd03359e745338cca147f9c5:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 1 MAJOR, 3 MINOR |
| Spec | 2 | fix diff | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 4e318dc04a88a90bdada3d331b36b7e6845ac2f6:845ccc4a320ed247744762ab96a3c83ef2714a83 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
