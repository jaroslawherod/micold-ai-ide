# Implementation Plan: Structured mode, Paperclip-style

**Branch**: `claude/project-thread-v88w7g` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2296-structured-paperclip/spec.md` (issue #2296)

## Summary

Presentation-only redesign of the structured transcript (`apps/client/src/features/transcript`) and its session header: conversation bubbles with one avatar per assistant run (FR-001), tool call and result joined into one collapsible card (FR-002, FR-003), a sticky run header with status pill, figures and a "Raw events" toggle (FR-004, FR-006), a pill composer with a "+" menu and a split Send button (FR-005), subagent group lines and attention-styled permission cards (FR-007). The stream, window, follow-bottom, merge and spawn-tree logic stay untouched (FR-011); no protocol, daemon or orchestrator change (FR-012). New views are shared components under `apps/client/src/components` where reusable (Principle VIII).

## Technical Context

**Language/Version**: TypeScript (React Native + react-native-web, Expo), strict. No Rust change.

**Primary Dependencies**: `react-native-paper` (MD3), `@micold/protocol` types (`ContentEntry`, `AgentRow`), existing `useT` i18n catalog (`apps/client/src/i18n/{catalog.ts,en.json,pl.json,pseudo.ts}`), theme `tokens.generated`. No new dependency.

**Storage**: N/A. View state (card open, raw toggle) is component state per session (Principle II); nothing persisted.

**Testing**: jest (`apps/client`, pure logic: card pairing, run status, grouping); Playwright e2e in the mock build (`apps/client/e2e`) in Chromium, Firefox, WebKit; `e2e/screenshots.spec.ts` visual pass; pseudo-locale and rtl e2e.

**Target Platform**: web client (Chromium, Firefox, WebKit) and the React Native shells.

**Project Type**: client app inside a Rust + TypeScript monorepo.

**Performance Goals**: opening a 2,000-entry transcript no slower than today (#2249 budget in `long-transcript.spec.ts`).

**Constraints**: theme tokens only (A3); the 200-entry window unchanged; `testID`s kept; settings screens untouched.

**Scale/Scope**: about 8 client files changed or added, 2 locale files, 1 user-guide page, e2e specs.

## Constitution Check

| Principle | Status |
|---|---|
| I. Test-First | PASS. Each milestone writes failing jest or Playwright tests before the view code; pure logic (`toolCards.ts`, `runStatus.ts`, `groups.ts`) is jest-tested first. |
| II. Multi-Session | PASS. Card, toggle and menu state is component state keyed by session; the transcript already resets per `daemon/project/sessionId`. |
| III. Worktree | PASS. Not touched. |
| IV. Local-First | PASS. No network or storage; works offline in local mode. |
| V. TS + RN client, Rust core | PASS. Client only, through the existing `useApi` orchestrator API; no ad hoc wire types. |
| VI. Linux daemons, web reach | PASS. Layout via flex and tokens only; e2e runs in all three browsers; no browser-specific code. |
| VII. Documentation | PASS. `docs/user-guide/web-client.md` gets the new transcript, header and composer; CHANGELOG by release-please. |
| VIII. Reusable UI | PASS. New `ToolCard`, `StatusPill`, `SplitSendButton` and `AvatarMark` are shared components (the header is `TranscriptHeader`, a feature view) with typed props; `IconAction`, `FoldToggle`, `Tooltip`, `OverflowMenu` are reused, not forked. |

No violations; Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/2296-structured-paperclip/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-ui.md
├── mockups/  checklists/
└── tasks.md   # /speckit-tasks
```

### Source Code (repository root)

```text
apps/client/src/
├── components/
│   ├── ToolCard.tsx          # new: summary line, status mark, open body (FR-002, FR-003, FR-009, FR-010)
│   ├── StatusPill.tsx        # new: icon + word + tone (FR-004, FR-009)
│   ├── SplitSendButton.tsx   # new: arrow + optional chevron menu (FR-005)
│   └── AvatarMark.tsx        # new: one mark per assistant run (FR-001); wraps MicoldMark
├── features/transcript/
│   ├── toolCards.ts          # new: pure; join call+result by tool_use_id (FR-002, FR-003)
│   ├── groups.ts             # new: pure; runs of consecutive same-role entries (FR-001)
│   ├── runStatus.ts          # new: pure; running | needs-answer | ended | disconnected (FR-004)
│   ├── TranscriptView.tsx    # changed: render via groups/cards; raw toggle moves out (FR-001, FR-006)
│   ├── TranscriptHeader.tsx  # changed: pill + figures + Raw events toggle, sticky (FR-004, FR-006)
│   ├── Composer.tsx          # changed: "+" menu, pill, icons, split send (FR-005)
│   ├── PermissionCard.tsx    # changed: attention style, same actions (FR-007)
│   └── usage.ts              # changed: add tool-call and subagent counts (FR-004)
├── features/session/SessionContent.tsx  # changed: header gets the status (A4)
└── i18n/{en.json,pl.json,catalog.ts}    # new messages (FR-008)
apps/client/e2e/   # transcript-state, composer, composer-enter, background-subagent, long-transcript, screenshots, pseudo, rtl, phone
docs/user-guide/web-client.md
```

**Structure Decision**: all changes stay in `apps/client`; pure logic goes in `.ts` modules beside the transcript so it is jest-testable without rendering; shared widgets go in `components/`.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `groups.ts`, `AvatarMark`, `TranscriptView` |
| FR-002, FR-003 | `toolCards.ts`, `ToolCard`; first-call dedupe logic of `TranscriptView` (`firstCall`, `callId`) kept |
| FR-004 | `runStatus.ts`, `StatusPill`, `usage.ts`, `TranscriptHeader`, `SessionContent`; running vs idle is the session row's `state` (`working` = turn open, as the daemon follows a structured turn), passed by `SessionContent` to `TranscriptView` (BUG-2514) |
| FR-005 | `Composer`, `SplitSendButton`, `OverflowMenu`, `IconAction`; chevron hidden while one send option exists (client API exposes none other; no interrupt or queue-release call exists in the client) |
| FR-006 | `TranscriptHeader` toggle, state lifted from `TranscriptView` (`showRaw`) |
| FR-007 | `spawnTree.ts` unchanged; `SpawnGroup` in `TranscriptView`, `PermissionCard` |
| FR-008 | catalog keys in `en.json`, `pl.json`; `pseudo.ts` and `rtl.spec.ts` cover them |
| FR-009, FR-010 | tokens, icon plus word on status, `accessibilityState` expanded/busy, `useFocusRing` |
| FR-011, FR-012 | no edits to `stream.ts`, `followBottom.ts`, `spawnTree.ts`, `packages/`, `crates/` |
| FR-013 | one e2e spec per milestone, screenshots updated |

## Milestones

- **M1 Conversation and cards**: `groups.ts`, `toolCards.ts`, `ToolCard`, `AvatarMark`, TranscriptView rewrite (US1, US2).
- **M2 Run header**: `runStatus.ts`, `StatusPill`, `usage.ts` counts, header, Raw events toggle (US3).
- **M3 Composer**: `SplitSendButton`, "+" menu, pill, icons (US4).
- **M4 Subagents, prompts, docs**: group line restyle, attention `PermissionCard`, user guide, screenshots (US5).

## Test strategy

| Layer | Requirements |
|---|---|
| jest, pure logic | FR-001 grouping, FR-002/003 pairing and orphans, FR-004 status derivation and counts |
| jest, component | FR-009/010 names and states; no hex/rgb literal in `ToolCard`, `StatusPill`, `SplitSendButton`, `AvatarMark`, `TranscriptHeader` (source-scan jest test), FR-008 catalog parity (existing catalog test), FR-005 chevron hidden with one option |
| Playwright mock build, 3 browsers | FR-001..007 behaviour; `composer` and `composer-enter` specs are the "+" menu regression check (Enter, Alt+Enter, commands, pictures, drop, refusals), FR-011 testIDs, FR-013, SC-001, SC-003 (`long-transcript`), SC-005 |
| pseudo and rtl e2e | FR-008, SC-006, long Polish string edge case |
| quickstart visual pass | SC-002, SC-004, themes, phone width |

**Bugfix**: 2026-12-23 — [BUG-2514] Updated from bugfix patch.
