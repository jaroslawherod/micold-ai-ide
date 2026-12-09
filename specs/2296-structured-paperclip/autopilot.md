# Autopilot ledger — #2296 structured-paperclip

- **Input**: "redesign structured mode to be more user friendly make it look more like paperclip"; labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2296
- **Worktree branch**: claude/project-thread-v88w7g
- **Started**: 2026-12-09
- **Phase**: tasks
- **Next step**: design PR review/merge, then M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2303 | Design (draft) | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | conversation view + tool cards | - | pending |
| M2 | T013–T022 | full | run header, status pill, Raw events | - | pending |
| M3 | T023–T028 | full | pill composer, + menu, split send | - | pending |
| M4 | T029–T033 | light | subagent lines, attention prompts, docs | - | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md (rev 2: composer, A6/A7) | - | 23d84c208c2b6c8e2efa353fef5d781eccf373f1:e7db61f77c1194c0ed331536ac26c46582583d17 | CHANGES (F1-F4: checklist tick, send options named, FR-005 wording, assumptions ordered); fixed, prose only |
| Plan review | 1 | plan.md, research.md, data-model.md, contracts/client-ui.md | - | - | PASS (fresh opus, run by orchestrator); advisories applied: FR-005 wording, quickstart colours note, no-hex jest scan, RunHeader renamed TranscriptHeader, composer e2e named as "+" regression; prose only |
| Tasks review | 1 | tasks.md | - | - | PASS (fresh opus, run by orchestrator); advisories applied: T003 scan ignores comments, T011 RTL bubble mirror, T008 truncated result (moved before T006), T019 Disconnected and Ended pills, T007/T009 focus ring and muted thinking/raw notes, M4 pseudo/rtl/axe coverage, verify steps name three browsers and run jest |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Cloud: preflight failed (no mise, gh GraphQL refused); `scripts/gate.sh` and `gh api` REST only.
- Mockups are static HTML (no node_modules, mock export not built); `mockups/current.html` is drawn from the code, not a screenshot of the app.
