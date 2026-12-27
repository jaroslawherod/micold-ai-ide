---
feature: 2376-composer-input-history
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 23
planned_at: 2aa011fb7
updated_at: c9725e618
suite_baseline: green
---

# Test List: Arrow keys step through the composer's input history

One row per test group, not per case. `history` is `apps/client/tests/transcript/inputHistory.test.ts`,
`composer` is `composerHistory.test.tsx` beside it, `e2e` is `apps/client/e2e/composer-history.spec.ts`.

## Outer loop: acceptance behaviors

| id | behavior | traces | task | kind | state | test |
|---|---|---|---|---|---|---|
| A1 | Sent messages are recalled, edited and sent, per session, after a reload | US1-1 to 8 | T006, T008 | example | DONE | `e2e` US1; `composer` US1 |
| A2 | The draft and its pictures are never lost | US2-1 to 8 | T006, T009 | example | DONE | `e2e` US2; `composer` US2 |
| A3 | Caret, selection, modifiers, command list and IME keep the arrows | US3-1 to 7 | T006, T010 | example | DONE | `e2e` US3; `composer` US3 |

## Inner loop: unit behaviors

| id | behavior | traces | task | kind | state | test |
|---|---|---|---|---|---|---|
| U1 | Which transcript entries are the history | FR-002, FR-004 | T001 | example | DONE | `history` "the history of a transcript" |
| U2 | Texts sent from here, until and after the transcript shows them | FR-003 | T001 | example | DONE | `history` "texts sent from here" |
| U3 | Steps, edits, draft, `untouched`, no shift | FR-001, FR-006 to FR-008, FR-012 | T001 | example | DONE | `history` "steps" |
| U4 | The first Up over 1,000 messages is under 100 ms | SC-004 | T001 | example | DONE | `history`, last test |
| U5 | First and last line by line breaks, without DOM or layout | FR-005 | T003 | example | DONE | `apps/client/tests/platform/caretLines.test.ts` |
| U6 | Mock: prompts added, a transcript emptied, one prompt refused, no picture names in the text | US1-6, US1-7, US2-7, US2-8 | T004 | example | DONE | `packages/protocol/tests/mock.test.ts` |
| U7 | The shortcut sheet names Up and Down | FR-013 | T016 | example | DONE | `apps/client/tests/navigation/shortcuts.test.ts` |

## Out of scope

- Firefox and WebKit: not installed here; the same `e2e` spec runs in CI on the `run-e2e` label.
