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
- **Phase**: milestones
- **Next step**: after the design PR #2353 merges: milestone M1 (T001–T012). Tasks done: analyze fixed (C1–C3, C5–C10), tasks review 2 rounds CLEAN, checklist all ticked, specs-only gate green. Spec and plan verdict heads predate the rebase onto origin/main (2026-12-10).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2353 | design (spec, plan, tasks) | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | `/api/ws` `set_model`, row `model`/`provider`, model list, markers; mock | — | pending |
| M2 | T013–T020 | full | `create_session.model` stored before first launch (wire 110) | — | pending |
| M3 | T021–T033 | full | composer model chip with listed models, refusals, markers, two clients | — | pending |
| M4 | T034–T041 | full | **Other model…** typed name with client validation | — | pending |
| M5 | T042–T045 | light | New session dialog model choice | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Which issue owns the model picker, #1737 or #2250? | #1737; #2250 closed as duplicate when this merges | agent-resolved | spec.md#Context (issue body asks to decide; #1737 is the triaged parent-linked issue) |
| D2 | spec | Is #1736 (read-only viewers) a blocker? | No: the picker follows the chips' existing enable rule | agent-resolved | spec.md#Context, Composer.tsx EffortChip `enabled` |
| D3 | clarify | Model choice in the web New session dialog (FR-012)? | In this feature; #2250 closes with it (SC-005) | user | Open escalation Q1, answered 2026-12-09 |
| D4 | clarify | `/model` in the web composer (FR-013)? | Left out; `/model` and `/effort` together in follow-up #2333 | user | Open escalation Q2, answered 2026-12-09 |
| D5 | clarify | Dialog options and refusal at first launch? | Shortcut names + typed name; daemon's existing stored-choice handling, shown as FR-006 | agent-resolved | spec.md#Clarifications, NewSessionDialog.tsx:22-90 |
| D6 | tasks | Plan's composer milestone (M3) had ~21 tasks: split? | Yes: typed name split off as M4, dialog becomes M5; plan Delivery updated | agent-resolved | milestones.md rule 3; plan.md#Delivery |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 6cd2a4e130276218bd03359e745338cca147f9c5:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 1 MAJOR, 3 MINOR |
| Spec | 2 | fix diff | 845ccc4a320ed247744762ab96a3c83ef2714a83 | 4e318dc04a88a90bdada3d331b36b7e6845ac2f6:845ccc4a320ed247744762ab96a3c83ef2714a83 | CLEAN |
| Plan | 1 | design | 11cee66b5c37f38245e4a2eee64ef5526895d5fc | 296852cbb59e22a88a8bcd5afff9267cef6d414f:6f543d1031e586aeaa237174d0ac0c159632bf94 | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Plan | 2 | design | 11cee66b5c37f38245e4a2eee64ef5526895d5fc | 3445af28765dccbbfd25409ab57bc3338f79e144:11cee66b5c37f38245e4a2eee64ef5526895d5fc | CLEAN |
| Tasks | 1 | tasks.md, plan.md | b7bd6b4808dc3971c1a103b30b3ab62dceda7a11 | d47c0ab6998b0ecaa0f14aa9057ff59b613af0fa:b7bd6b4808dc3971c1a103b30b3ab62dceda7a11 | CHANGES: 2 MAJOR, 3 MINOR (F1, F2, F4, F5 fixed; F3 partly) |
| Tasks | 2 | design | 61681c0b819f7898a0ce0bcf43c26e1a8f9b362f | cc66d4cce55d3b75a08887437882993ef0b1eaa2:61681c0b819f7898a0ce0bcf43c26e1a8f9b362f | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| tasks | Tasks 1 | F3 MINOR: split T010, T011, T019 into test and code tasks | Partly: T011's `[P]` dropped (it depends on T010); the test-then-code order is stated in each task, and splitting would renumber all later tasks for a MINOR |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- #2333: web composer `/model` and `/effort` as app commands (FR-013, D4).
