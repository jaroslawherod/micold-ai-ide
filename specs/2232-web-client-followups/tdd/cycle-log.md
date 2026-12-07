# TDD cycle log — #2232

Red runs: tests from 2d1485bd4 (plus round-1 fixes) against base a601815 in a throwaway worktree. Green: 2d1485bd4 + round-1 fixes.

| Task | Behaviour | Red (a601815) | Green |
|---|---|---|---|
| T001 | core: idle exit returns `TurnEndedWithoutResult`; `is_error` on ContentEntry; `ended_without_result` counts open turn only | in-source unit tests replace the pinned `an_exit_mid_turn_ends_it_with_a_note_and_an_idle_exit_adds_none` (base asserted no idle note) and need the new `is_error` field: do not compile at base | `cargo test -p micold-core` green |
| T002 | daemon: idle CLI exit adds a note | `an_idle_exit_the_daemon_did_not_ask_for_adds_a_note` FAILED | ok |
| T002 | daemon: requested stop / shutdown kill adds none | `a_requested_stop_while_idle_adds_no_note`, `a_shutdown_kill_while_idle_adds_no_note` pass at base (base emitted no idle note): characterization guards for the fix | ok |
| T003 | jest spawnTree: error ends `error`, idle exit ends `exited`, labels EN/PL | 5 of 14 failed (error/exited cases, labels; fixtures missing) | 14/14 |
| T003 (R1 F4) | foreground run closed by a turn end before a CLI exit is not `exited` | failed at 2d1485bd4 (`end` was `"exited"`) | ok |
| T003 (R2) | foreground run nested under a background run, CLI exit after main turn end, ends `exited` | failed at 3af2f00a7 (`end` was null) | ok |
| T004 | e2e background-subagent.spec.ts scenarios 1-4 | 3/4 failed (scenario 3 is a pin), chromium via system Chrome | 4/4 |

## M3 (T022-T028)

Red: `e2e/rtl.spec.ts` against `src` + `app` at the M2 head (3fc5e96), chromium. Pins: `shortcuts.spec.ts` (T022) and `terminal.spec.ts` (T023) are moved and strengthened from `settings-shortcuts.spec.ts` (2198); they pass at base by design.

| Task | Behaviour | Red (base) | Green |
|---|---|---|---|
| T022 | Alt+N with no daemon: toast, no dialog, no new session (pin) | passes at base; mutation: `newSessionShortcut = newSession` makes it FAIL (no toast) | ok |
| T023 | `?` and Alt+N typed in xterm reach it (pin) | passes at base (`keptByTarget`); Firefox/WebKit not run here | ok |
| T024 | rtl.spec.ts drawer/handle on the right and left edge | FAILED (handle on the outer edge: react-native-web resolves `start`/`end` from its locale context, not from `dir`) | ok |
| T024 | handle arrow keys, drag, rail glyph, tree arrows, phone drawer slide-in | FAILED (JS `I18nManager.isRTL` is always false on web) | ok |
| T024 | breadcrumb order | passes at base (CSS direction) | ok |
| T025 | jest `direction.test.ts`, `Direction.test.tsx`, `layout.test.tsx` | new | ok |

Product fixes under T026: `src/platform/direction.ts` `isRtl()`; the four `I18nManager.isRTL` defaults read it at render; `IconAction` `mirrored` passed `direction: "auto"`, which Paper resolves with `I18nManager` (never RTL on web), so a back arrow never flipped: now `isRtl()`; `app/_layout.tsx` wraps the tree in a `View dir="rtl"` (set after mount, since the static export renders without a document) so `start`/`end` styles resolve.
