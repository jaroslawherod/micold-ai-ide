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
- **Phase**: clarify
- **Next step**: clarify unit (continue): apply the user's FR-002 placement answer to spec.md, record it in Clarifications and D3, then run the next clarify round (round 1 found no other critical ambiguity)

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
| D3 | spec | Placement of the three controls | Open: [NEEDS CLARIFICATION] in FR-002, recommended always-visible chip row under the pill bar | open (clarify) | specs/2296-structured-paperclip/mockups/reference-composer.png has no model/effort/mode controls; issue says the reporter supplies the design |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | 1f2300ef0829864ec277448422f74fdcaf04c164 | c1a893771d203ac32adefb743b10e90f21e3213c:15522af77bf928af2aaf5807d129207271e78a6a | MINOR-ONLY 3 MINOR fixed, prose only |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

- **Category**: 1 Product or scope decision the repo does not settle
- **Question**: Where and how should the composer show the Model, Effort and Mode controls (spec FR-002)?
- **Options**:
  1. Chip row under the bar (Recommended) — an always-visible row of three compact chips (Model, Effort, Mode, in that order) directly under the pill bar, left-aligned, wrapping at narrow widths, reusing the existing `ChoiceChip` look; the effort and mode chips already render in a row below the bar, so this only removes the "+" toggle and adds a Model chip.
  2. Chip row above the bar — same three chips, placed between the transcript and the pill bar; closer to the transcript, but pushes the input up and separates the chips from the Send button.
  3. Inside the pill bar — three compact selectors inline in the bar, beside the in-pill icons or the Send button; one line on desktop, but crowds the text input at 360 px and needs a new compact control.
  4. Wait for a mockup — pause the run until the reporter supplies a design, as the issue text suggests.
- **Recommended**: Chip row under the bar — smallest change from today's code (apps/client/src/features/transcript/Composer.tsx `EffortChip`/mode chip already form a row below the bar), wraps cleanly at 360 px (SC-002, Principle VI), and needs no new control.
- **Evidence**: issue #2344 ("Placement needs a design/mockup from the reporter", none attached); specs/2296-structured-paperclip/mockups/reference-composer.png has no model/effort/mode controls; apps/client/src/features/transcript/Composer.tsx lines 6-7, 86-111 (chips open from the "+" menu into a row below the bar, `ChoiceChip`).
- **Banner**: sent 2026-12-10

## Follow-ups not done

- Offering the CLI's runtime-reported model list in the web client (needs the list relayed through the client API).
