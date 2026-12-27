# Cycle log, M1

Red before green, from the commits and the runs of M1. The full audit is left to `speckit-tdd-verify` at close.

| Behaviour | Red | Green |
|---|---|---|
| Kit: chip, menu choices, tip on press (T001, T002) | `31c5e4ffc`, tests only | `923df39e9` |
| E1 to E14 on the desk's bottom (T011) | `31c5e4ffc`; `desk-bottom.spec.ts` on the old build: 22 failed, 3 passed (E8, which held before) | `57548fa47`, `fa15dfa94` |
| US1: the message box (T003, T004) | `8e222353f`, tests only | `b79387cba` |
| US2, US3: status, marks, counts (T008) | `dd2b7d2ba`, tests only | `57548fa47` |
| Row L26 on the real stack (T012) | **none**: written after the code, never run here (no Docker or kind) | CI, first run |

## Review round 1 fixes

Browser red: the reviewed build (`0d8232d0f`), Chromium. Jest red: the new tests over the reviewed `src/`.

| Finding | Red | Green |
|---|---|---|
| UI-F1, low windows: E14 at 844x390, 1024x420 (667x375 added after the fix, measured before it: notice 0 px) | box 0.88 in view at rest; refused send 0.39 in view | E14 at the three sizes |
| UI-F1, unit: one notice or command kept; session header in little height | `composerLayout`, `sessionHeader`: failed | passed |
| A-F1: tip and ring of a chip that went off | E15: tooltip count 1; `ActionChip`: failed | passed |
| A-F2: a kept tip goes with the focus | E7: tooltip count 1; `IconAction`: failed | passed |
| A-F3: a tip too high for the window | `IconAction` (`tipPlace`): failed | passed |
| B-F2: pickers off while saving | none: it held before; the assertion was missing | `coordinatorChoices` |
| B-F1: E10 measured a moving drawer | 4 of 16 failed with `--repeat-each 8` (reviewer's run) | `--repeat-each 8`: all passed |

## Review round 2 fixes

Browser red: the reviewed build (`5c4720987`), for A-F1 the same with UI-F1's fix. Chromium.

| Finding | Red | Green |
|---|---|---|
| UI-F1: a worker's row in a very low window | E14 at the three sizes: `desk-workers-summary` count 1 | E14; `deskNarrow` "in very little height…", written with the fix |
| A-F1: the box scrolled away from the field while typing | E14: the field 0.68 and 0.10 in view with the command list open | E14 |

## CI round 1 fixes

Red: CI on `31b949157`. WebKit runs locally in the official Playwright image.

| Failure | Cause | Red | Green |
|---|---|---|---|
| WebKit: E1, E12, E14 and the long question of `desk.spec.ts`, the box 0.9968 in view | The field's two lines were 19.2 px each, so the box was 116.4 px high; WebKit cuts a scroll area at 116 and took the rest of the lower border | E1 at both sizes, WebKit | `Composer`: a line of whole px; WebKit, 114 passed |
| Chromium: E3; WebKit, flaky: a default picked by keyboard | The tests moved the focus while the menu faded in; the menu then took it to its first item | E3 `--repeat-each 12` with every core busy: 6 of 24 failed | `menuHasFocus`; the same load, with the two menu tests of `default-models` and `coordinator-workers`: 48 passed |

## After the merge of main (#3043, #3040)

| Failure | Cause | Red | Green |
|---|---|---|---|
| WebKit: E14 at 667x375, the field 0.59 in view with "/" typed. Not from the merge: the head before it (`1c09bbf0d`) fails too, though CI passed it | WebKit does not always bring the field into view on focus, so the command list could open with the box still scrolled to its row of controls | E14 `--repeat-each 6`: 6 of 6 at that size; the head before the merge, 3 of 3 | `Composer` scrolls the box to its field when a command is typed; E14 `--repeat-each 12`, WebKit: 48 passed |

## After the merge of main (#3048)

Browser red: the merged build before the fix, Chromium.

| Finding | Cause | Red | Green |
|---|---|---|---|
| E14 at 844x390 and 667x375: `/mcp`, whose reason takes two lines there, 0.955 in view beside a refused file. New step of E14 | A notice held the notes at 64 px while the list of commands was open; such a command is 67 px high in #3048's card | E14 at both sizes, the only 2 of 500 that failed | `COMPOSER_COMMAND_MIN` 68, used whenever the list is open; E14 in the three browsers, `composerLayout` |
| Send 4 px below the middle of the phone's row. New step of E2 | The row is as high as "+", 48 px, and Send's half was 40 | seen in a picture and measured (chips 804, Send 808); E2's step was written with the fix, not seen failing | E2 in the three browsers |

## After the merge of main (#3001)

Browser red: the merged build at each step, Chromium. The cases named "#3001:" of `desk-bottom.spec.ts` were written after the code.

| Finding | Red | Green |
|---|---|---|
| The opened queue left the conversation 0 px on the desk at 390x667 | `desk.spec.ts` "waiting messages (open)…": 0 of 39 | `areaLeast` in `TranscriptView` |
| The first waiting message cut beside an overdue turn on a phone | `geometry.spec.ts` "20 waiting messages at 390 (stop overdue)": 0.29, then 0.64 in view | a phone's gaps; the notice in its short form beside a queue |
| The box 0.9991 in view beside a long queue and a refused send | the new case at 1280x800 | `YIELDS`, one share for the notes and the queue |
| "Stopping…" wrapped the row at 1280x800, the box 25 px higher | measured; its case not seen failing | the word in the status line |
| Send cut to 31 and 25 px at 667x375 by a queue on hold and an overdue turn | measured; its case not seen failing | the queue's header and the notice scroll |
| Review round 10: Save and Cancel of an edited waiting message out of view in a desk view that is low only by its height | the new case "a waiting message is edited with its Save…", written first: Save 0.025 in view at 1280x720 and 1366x650, 0.75 at 1280x800 | `listMost` in `QueueCard`, `queueEditing` in `TranscriptView` |

## CI round on 83a7ccc62

| Finding | Red | Green |
|---|---|---|
| Stop's icon wrapped the row at 1280x800 in CI, the box 127 to 152 px | CI, "#3001: Stop is in the box's row…" at 1280x800; here the new case "with words of any width…", written first: the same 127 to 152 at 1280x800 (0.25 px between the letters), 1024x768 (0.75) and 1440x900 (2); 390x844 held before | Stop out of the wide row's flow, the model chip gives way (`Composer`); the three browsers |
