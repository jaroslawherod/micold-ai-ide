# Autopilot ledger — #2344 composer-model-effort-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #2344` — Web client: composer needs model selection, effort and permission controls (follow-up of #2340, PR #2343; amends spec 2296 FR-005, touches FR-012). labels: enhancement
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2344
- **Worktree branch**: feat/2344_web-client-composer-needs-model-selection-effort
- **Started**: 2026-12-10
- **Phase**: tasks
- **Next step**: tasks unit (plan reviewed CLEAN in round 2; milestones proposed in plan.md: M1 client API model, M2 composer chips)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Can the web client set a model without a daemon change? | Yes: add a client-API set-model request and the model on the session row; the orchestrator forwards to the daemon's existing `SetSessionModel` | agent-resolved | crates/micold-core/src/protocol/messages.rs (SetSessionModel), crates/micold-daemon/src/orchestrator/directory.rs (set_effort forwards `ClientMsg::SetSessionEffort`), packages/protocol/src/generated/client-api.ts (no set_model, no model field) |
| D2 | spec | Which models does the control offer? | Default + MODEL_SHORTCUTS (sonnet, opus, haiku) + the current non-shortcut choice; no free-form entry | agent-resolved | crates/micold-core/src/structured/model.rs (MODEL_SHORTCUTS); client API does not relay the CLI's reported models |
| D3 | clarify | Placement of the three controls | Always-visible row of three chips (Model, Effort, Mode) under the pill bar, left-aligned, wrapping at narrow widths, existing ChoiceChip look (option 1); applied to FR-002 | decided by user | specs/2296-structured-paperclip/mockups/reference-composer.png has no model/effort/mode controls; issue says the reporter supplies the design |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | 1f2300ef0829864ec277448422f74fdcaf04c164 | c1a893771d203ac32adefb743b10e90f21e3213c:15522af77bf928af2aaf5807d129207271e78a6a | MINOR-ONLY 3 MINOR fixed, prose only |
| Review plan | 1 | design | d20e8f4c27886688aab2fbb02b36026d31f2e504 | 68748d34a155a74e64c2142352adcd14a95eebf4:c901b54dea334f61e08638afe7734ff10c72c83b | CHANGES 1 MAJOR 2 MINOR fixed |
| Review plan | 2 | design | d20e8f4c27886688aab2fbb02b36026d31f2e504 | 5a4360305165c05519ea075a198c47097e44548d:2915f1182cee362e7904b0434d2bc197419c539a | CLEAN 1 MINOR fixed, prose only |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Showing the CLI's own refusal text in the chips (client `ApiError` carries only a reason; plan research R3 keeps parity with effort and mode).
- Offering the CLI's runtime-reported model list in the web client (needs the list relayed through the client API).
