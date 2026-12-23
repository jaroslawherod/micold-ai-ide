# Research: Structured mode, Paperclip-style

## R1 Presentation only, over the same entries
- **Decision**: build bubbles, cards and header from the existing `ContentEntry` stream with pure helper modules; leave `stream.ts`, `followBottom.ts`, `spawnTree.ts` untouched.
- **Rationale**: FR-011; behaviour is already tested and #2249 tuned the window.
- **Rejected**: changing the wire format to carry a status (FR-012 forbids; A5 says text and call/result entries suffice); a virtualised list (separate perf work, risks follow-bottom).

## R2 Tool card status
- **Decision**: status from entries: call without result = running; result with error flag or error text = failed; else done. Summary is the tool name plus the first line of the input text truncated to one line; name alone when none (A5). Orphan result or call renders as its own card (FR-003).
- **Rejected**: parsing tool-specific inputs (brittle, per-tool code).

## R3 Header status
- **Decision**: derive `runStatus` from connection state, held prompts and transcript end: disconnected, then needs-answer (a prompt held), then ended (`closed`/last turn end), else running if the session row's state is `working`, else idle (BUG-2514).
- **Rejected**: deriving turn-open from transcript entries (the daemon already reports it as the session state).

## R4 Send options (F2)
- **Decision**: the client API exposes one send action, `sendPrompt` (the daemon queues while a turn is open). `TurnInterrupt` and queue-release exist only in the daemon protocol; the client calls neither. So `SplitSendButton` renders the chevron only when `options.length > 1`; today it is hidden.
- **Rationale**: FR-012 forbids protocol or orchestrator work; the component is ready for a later issue.
- **Rejected**: wiring interrupt now (out of scope); showing a disabled chevron (a control that does nothing).

## R5 Composer controls
- **Decision**: "+" opens the existing `OverflowMenu` pattern with attach, slash commands, mode, effort and expand; the mode and effort chips (`ChoiceChip`) move into it unchanged in behaviour. In-pill icons use `IconAction` (tooltip, name, 48 px target).
- **Rejected**: a new menu component (Principle VIII); keeping the chips visible (clutters the bar).

## R6 Look
- **Decision**: M3 tokens only (A3), surfaces and radii from `tokens.generated`; avatar is the existing `MicoldMark`; no Paperclip assets (A1).
- **Rejected**: copying a Paperclip palette (breaks high-contrast and theming).

## R7 Raw events toggle
- **Decision**: lift `showRaw` from `TranscriptView` to the header toggle (same `Switch`, new place); the reopen effect keyed on it stays.
- **Rejected**: a separate settings entry (not discoverable).
