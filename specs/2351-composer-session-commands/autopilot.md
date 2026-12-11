# Autopilot ledger — #2351 composer-session-commands

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: /speckit-autopilot #2351 (labels: bug). Started as the bug flow; switched to feature
  because the daemon's per-session `CommandList` has no wire path to the web client. Earlier bug
  ledger: `specs/quick/2026-12-11-2351-composer-session-commands.autopilot.md` (gitignored).
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Issue**: #2351
- **Worktree branch**: fix/2351_web-client-typing-in-the-composer-lists-a-fixed
- **Started**: 2026-12-11
- **Phase**: plan
- **Next step**: tasks unit

## Pull requests

None.

## Milestones

None yet.

## Decisions

- Clarify round 1 (2026-12-11): coverage scan found no critical ambiguities; wire shape, transport and history replay are plan-level. No spec change.
- Plan (2026-12-11): list rides on the transcript (`transcript_opened.commands`+`commands_seq`, push `transcript_commands{seq}`), computed in the orchestrator by core `CommandTracker` over latest Init/CommandsReported; no daemon wire bump (research R1-R5).
- Plan review F1 (2026-12-11): `/reload-skills` does not change the list (one CommandsReported per spawn, #943 rule); spec US3 prose example changed to a restart, acceptance scenarios unchanged.
| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | ad4450cc1066ee28a680514b2689db5b04722220 | 87ead2ace78159c923490f991b584ebde322e21e:03f61a8ce70bd0a9aa2ac7bfa452adb5c3eafa6c | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Review spec | 2 | design | ad4450cc1066ee28a680514b2689db5b04722220 | e7858d932b516b174ded19fa8850dfb77503791a:be5c996c612a2fdcdfbb83666781a078f69aea9b | CLEAN |
| Review plan | 1 | design | 6310cfb07652a9f03fa041d33ffc3b4f20c3c035 | 8e89b36a79b8aef66f28ca9170adc512641e9aec:ec3627ce6bda3f5e6aec7456e750c37f091e2903 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Review plan | 2 | design | 6310cfb07652a9f03fa041d33ffc3b4f20c3c035 | 6be8ae345c17cf6a60048dc813b21cd11d326577:0baf848901a5c0399ae2f1bf4a35faa8feff8d95 | CLEAN (1 MINOR fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
