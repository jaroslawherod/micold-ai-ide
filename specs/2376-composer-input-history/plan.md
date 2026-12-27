# Implementation Plan: Arrow keys step through the composer's input history

**Branch**: `claude/project-thread-zoutmr` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2376-composer-input-history/spec.md`

## Summary

A client-only change in one milestone and one PR. The composer gets the transcript entries it already
sits under, derives the history from them when browsing starts (R1), and adds the texts it sent itself
until the transcript shows them (R2). Two new files hold the rules: a pure state machine
(`inputHistory.ts`) and a hook that ties it to the composer (`useInputHistory.ts`). A platform helper
(`caretLines.ts`) says whether the caret is on the first or last *displayed* line, by laying the
field's text out in a hidden copy (R3). No protocol, orchestrator or daemon change. Details:
[research.md](research.md), [data-model.md](data-model.md), [quickstart.md](quickstart.md).

## Technical Context

**Language/Version**: TypeScript (`apps/client`; the mock in `packages/protocol`)

**Primary Dependencies**: existing only: React Native Web, `react-native-paper`, Jest, Playwright

**Storage**: none (Principle II, D1): the history is derived, browsing state lives in the component

**Testing**: Jest `web` project (pure logic, `*.test.ts`), Jest `components` project (`*.test.tsx`,
native host, no DOM), Playwright against the mock backend

**Target Platform**: web, Chromium, Firefox and Safari; native falls back to line breaks (R3)

**Performance Goals**: a press of Up under 100 ms with 1,000 messages (SC-004)

**Constraints**: no server change; no new kind job; small, separate edits in `Composer.tsx`, because
the open PRs #2375 and #2378 change it too (R7)

**Scale/Scope**: at most 5,000 transcript events, 64 KiB per message

## Constitution Check

Checked before research and again after design: unchanged.

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS, one deviation | Each step below starts with its failing test. Real-path e2e: see Complexity Tracking |
| II. Multi-Session | PASS | History comes from this session's transcript; `SessionContent` keys `TranscriptView` by session, so a switch discards browsing state and own sends |
| III. Worktree | N/A | No file or git operation |
| IV. Kubernetes, user data | PASS | Nothing stored in the browser or sent anywhere |
| V. TypeScript client, Rust core | PASS | Uses the generated `ContentEntry`; strings go through i18n |
| VI. Web client reach | PASS | DOM use only in `src/platform/`; the e2e spec runs on the three engines before merge (*Test strategy*) |
| VII. Documentation | PASS | `docs/user-guide/web-client.md` in the same PR |
| VIII. Reusable UI | PASS | No new widget; the sheet reads the `SHORTCUTS` registry |

## Project Structure

```text
apps/client/src/
├── platform/caretLines.ts                  # NEW: is the caret on the first / last displayed line
├── features/transcript/inputHistory.ts     # NEW: pure: sent texts, own sends, stepping
├── features/transcript/useInputHistory.ts  # NEW: hook over it
├── features/transcript/Composer.tsx        # `entries` prop, key branch, hooks into edit/send/selection
├── features/transcript/TranscriptView.tsx  # passes `state.entries`
├── features/navigation/shortcuts.ts        # two rows in the registry
└── i18n/{en,pl}.json                       # `shortcuts.olderMessage`, `shortcuts.newerMessage`
apps/client/tests/transcript/inputHistory.test.ts       # NEW
apps/client/tests/transcript/composerHistory.test.tsx   # NEW
apps/client/tests/platform/caretLines.test.ts           # NEW
apps/client/tests/navigation/shortcuts.test.ts          # extended
apps/client/e2e/composer-history.spec.ts                # NEW
packages/protocol/src/mock/index.ts, tests/mock.test.ts # three controls; pictures no longer added to the text
docs/user-guide/web-client.md                           # Prompt paragraph and shortcut table
```

## Design

### Keys (`Composer.onKeyPress`)

The history is asked after the existing IME guard and slash-list branch, before the `Enter` handling.
The first row that matches decides; "field" means the key is left to the browser, with no
`preventDefault`.

| Case | Result |
|---|---|
| Composing, or the slash list shows commands (existing code) | as today |
| An arrow key other than Up and Down, any other key, or Shift/Ctrl/Alt/Meta held, or `busy` | field (other keys go on to the existing handling) |
| Down while not browsing | field |
| Browsing and `untouched` (on web, after the textarea's selection has been read, R4) | step |
| Text selected, or caret not on the first line (Up) / last line (Down), or where a line wraps (R3) | field |
| Up while not browsing and the history is empty | field |
| otherwise | step |

A step consumes the key (`preventDefault`) and shows the neighbour's text. Up on the oldest message
consumes the key and changes nothing, so the caret does not wander off and Down still steps.

Showing a text sets, in one batch, `text`, `selection` to its end, `closedFor` to that text (FR-011) and
clears `terminalRefused`. It does not go through `edit`. The attached pictures are never touched.

### Hooks into the composer

- `edit(next)` (typing, palette pick, large editor, Alt+Enter) also reports the edit (FR-008) and
  resets `closedFor`. Without the reset, retyping a recalled `/compact` would leave the list closed.
- `onSelectionChange` reports the selection, which ends `untouched` when it is not the end of the text.
  Lengths are compared with the field's own text (`nativeEvent.text`), as a textarea drops `\r`.
  A report is never handed back through the `selection` prop, which holds only a caret the composer
  placed itself (a step, Alt+Enter): a render that comes after the browser moved the caret on would undo
  the move, as CI's Firefox run showed (FR-005, SC-003).
- `send` adds the own send, with the transcript's newest entry, when Send is pressed. On acceptance it
  ends browsing, which drops the draft; on refusal it removes that own send and nothing else, so Down
  still reaches the draft (FR-009).
- An effect on `entries` settles the own sends the transcript now shows (R2).

### Requirement map

| Requirement | Where |
|---|---|
| FR-001, FR-006, FR-007, FR-008, FR-012 | `inputHistory.ts` stepping; data-model *Browsing* |
| FR-002, FR-004 | `sentTexts`; R1 |
| FR-003 | own sends; R2 |
| FR-005 | *Keys*; `caretLines.ts`; R3 |
| FR-009 | `send` hook above |
| FR-010, FR-011 | *Keys*; showing a text |
| FR-013 | `SHORTCUTS`, i18n, user guide |

## Test strategy

| Layer | Covers |
|---|---|
| `inputHistory.test.ts` | FR-001 to FR-004, FR-006 to FR-008, FR-012: each kind of text nobody sent; `/compact` kept next to the CLI's lines (US3-5); truncated and over-64-KiB texts; equal neighbours; own sends across a reopen; `x`, `y`, `x` sent with one `after`, their entries arriving one by one and together; an entry that arrives before the answer (`x` and then `c` sent gives `x`, `c`); a refused send removed; SC-004 on 1,000 messages |
| `composerHistory.test.tsx` | US1-3, 5, 6, 7; US2-3, 4, 6, 7, 8; US3-4 to 7; edits from the large editor and the palette; arrows while a send is pending; disconnected and ended transcripts; transcript not loaded (FR-009 to FR-011) |
| `caretLines.test.ts` | Line breaks, empty text, no DOM, and no layout (jsdom) |
| `shortcuts.test.ts`, i18n suite | FR-013 |
| `composer-history.spec.ts` (Playwright) | Every acceptance scenario of US1 to US3 through real key presses (SC-003), plus wrapped text (R3): a wrapped draft, **End** on its first line, Up (text stays, caret moves), Up (history); a recalled message of two wrapped lines, Left, Up, Down (text stays). US1-4 is a real `page.reload()`, after which the mock is given the same prompts before the session opens |
| Quickstart, visual pass | The hint sheet and a recalled long message, light and dark |

CI runs a pull request's Playwright specs in Chromium only (`scripts/ci-plan.sh`). Caret behaviour is
what differs between engines, so the PR gets the existing `run-e2e` label once it is otherwise ready;
that adds Firefox and WebKit, and also runs the existing kind jobs once. US3-6 uses a dispatched `keydown` with
`isComposing`: Playwright cannot drive a real IME.

The mock needs three controls, all tested in `mock.test.ts`: `addPrompts(session, texts)` (prompts from
another window, or already in the transcript), `clearTranscript(session)` (its sessions start with a sent message) and `refuseNextPrompt()`. Its `sendPrompt` stops
appending `[picture names]` to the entry's text: the real transcript holds the text alone
(`client_api/content.rs`), and US1-6 depends on that.

## Order of work (one milestone, one PR)

1. `inputHistory.ts`. 2. Mock controls and the e2e spec, seen failing. 3. `caretLines.ts`. 4. Hook,
`Composer`, `TranscriptView`. 5. Shortcut rows and i18n; e2e green. 6. User guide.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| Principle I: no e2e of this milestone through a real orchestrator and daemon | #2826 removed the real-stack web e2e; web specs run on the mock only. The one server fact relied on, that a sent text (also `/compact`) is saved and served as written, is held by existing Rust tests (R1) | A new kind job for browser-only behaviour costs far more CI time than the risk it covers, and the run's scope excludes it |
