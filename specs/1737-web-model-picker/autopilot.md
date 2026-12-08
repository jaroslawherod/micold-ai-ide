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
- **Next step**: clarify unit, continued with the answers to Open escalation Q1 (FR-012) and Q2 (FR-013): apply them to spec.md, record in Clarifications, run the next round.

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

- **Category**: 1 Product or scope decision the repo does not settle
- **Banner**: sent 2026-12-08

### Q1

- **Question**: Does this feature add a model choice to the web New session dialog (FR-012, #2250's extra ask), or move it to a follow-up issue?
- **Options**:
  1. In this feature (Recommended) — the dialog offers Default/sonnet/opus/haiku/typed name for a structured Claude Code session, beside its permission-mode choice; the pick is stored before launch.
  2. Follow-up issue — this feature ships the chip only; a new issue carries the creation-time choice and #2250 stays open or points at it.
- **Recommended**: In this feature — the dialog can send a first prompt at creation (NewSessionDialog.tsx:154), so "change it with the chip before the first prompt" does not hold on that path; the daemon already takes a model at creation (specs/2226-mcp-session-parameters FR-001, stored pre-launch pick); the dialog already has the permission-mode picker to mirror; closes #2250 outright (SC-005).
- **Evidence**: apps/client/src/features/session/NewSessionDialog.tsx:95-186 (mode picker, options sent at 154); packages/protocol/src/api.ts:27 (createSession options have no model); specs/2226-mcp-session-parameters/spec.md:233 (web dialog model choice was out of 2226's scope, not decided against).

### Q2

- **Question**: Should `/model` in the web composer open the picker and `/model <name>` pick (desktop feature 943 FR-018), or stay out of this feature?
- **Options**:
  1. Leave out; follow-up for `/model` and `/effort` together (Recommended) — the command list keeps omitting the app's own commands.
  2. Desktop parity — add `model` to the web command list: `/model` opens the chip's menu, `/model <name>` is a pick, nothing goes to the CLI.
- **Recommended**: Leave out — #2061 M6b left `/effort` out although its picker exists, so wiring `/model` alone makes the two chips inconsistent; #1737 asks for the picker only.
- **Evidence**: apps/client/src/features/transcript/commands.ts:1-4; specs/2061-web-desktop-parity/plan.md:1011 (*M6b design*: app commands `model`, `effort`, `shortcuts` left out; "the effort picker exists, the web has no model picker"); specs/943-structured-commands-fallback/spec.md:469 (desktop FR-018).

## Follow-ups not done

None.
