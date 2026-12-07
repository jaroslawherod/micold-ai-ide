# Research: web client follow-ups (#2232)

Findings are from the sources at this commit. The cloud container has no `node_modules`, so
react-native-web internals (R8) are from its 0.21 source as known, and are confirmed by the first
RTL e2e (M3 task order says so).

## R1. FR-001 exit signal (resolves the spec's open assumption)

**Finding**: the client cannot derive an idle exit. `spawnTree(entries, ended)` ends a run on
`cli_exited` (a `turn_end` entry), and `ended` is `state.connection === "closed"`, the transcript
stream closing. An idle exit closes neither: `TurnState::on_exit` (`crates/micold-core/src/structured/turn.rs`)
returns `None` unless a turn is in progress, so no `TurnEndedWithoutResult` reaches the history, and
the session stays addressable (the CLI restarts on the next prompt, `structured_session.rs`).

**Decision**: a small daemon change. `on_exit` returns `TurnEndedWithoutResult` also when idle. The note
rides the existing path (`StructuredEvent::TurnEndedWithoutResult` to a `Status` entry with
`turn_end` and `cli_exited`, `client_api/content.rs`), so no wire variant, no new field and no
client branch beyond what #2198 FR-010 built. Check at implementation: `state.rs` ~8220 and `digest.rs`
treat it as a turn end; confirm an idle one does not flip a session to "attention" or clear
a busy flag it never set.

**Rejected**:
- Derive from session state the client already gets (daemon status, `connection`): no per-session
  CLI-alive signal exists; `closed` fires only at session end.
- A new `cli_idle_exit` entry or protocol field: a second spelling of the same fact, new generated
  type, new client branch.
- Client heuristics (timeout since last event): wrong for a quiet but live background task.

**Consequence**: a restart while idle also appends the note and ends background runs, which is true: they die with the process. The transcript shows the "CLI exited" line once (`TranscriptView.tsx:75`).

## R2. FR-002 error result

**Decision**: add `is_error: bool` to `ContentEntry` (serde default and skip-if-false, like `cli_exited`), set from `ContentBlock::ToolResult.is_error` at the two `EntryKind::ToolResult` push sites in `content.rs` (the `task_ended` push stays false). `spawnTree` treats a background call whose results include an error as finished with end `error`; any run whose result is an error shows `error`, not `ended`.

**Rejected**: parse the result text for "error" (fragile, i18n); a separate daemon event (the data is already on the block, dropped in conversion).

## R3. FR-003 keys while a terminal opens

**Finding**: `send` in `TerminalView.web.tsx` returns when `takeSerial` gives none or `handle` is null; the refused note (`setInputRefused`) shows only for `disconnected`. In `opening` the keys vanish.

**Decision**: queue bytes in a ref while `state.connection === "opening"` (cap 64 KiB; beyond it drop and show the note), flush in order through the same `takeSerial`/`handle.write` path when the stream turns live, and discard with the note when it ends `disconnected` or `ended` instead (FR-003's failure case: the failure text exists already, the new note says the input was not sent). One new string `terminal.inputUnsent` in en and pl.

**Rejected**: dropping with a note always (loses input the user can have back); queueing in the registry across switch-backs (state stays per mounted view; a kept terminal re-enters `opening` on the same view).

## R4. FR-004 phone drawer pick

**Finding**: #2198 FR-003 already put the pick in `usePickedWorktree` (module store), read by `index.tsx`, and the effect that clears it ignores the phone. By reading, the bug is not reproduced: so the cause is open. Candidates: `onActivate` (`Sidebar.tsx:316`) picks but the modal drawer's close path calls `openSession`-like reset; the sidebar `selectedKey` row highlight reads another source; `hiddenBefore` effect fires when `wide` flips on viewport resize; a `?session=` push remounts and `resetSidebarState` runs.

**Decision**: M2's first task is the failing 390 px e2e (pick, then close by pick/Escape/backdrop, assert the highlighted row and the New session dialog's worktree). The root cause is recorded in the milestone drift file and fixed in place; the fix stays in the module store (project rule). If the e2e passes unmodified, the finding is recorded and FR-004 closes as a pin (spec says "bug": escalate only then).

## R5. FR-005 Settings drawer

**Finding**: `AppShell` already takes `drawer?: ShellDrawer` and shows it (rail, standard, modal); `settings.tsx` passes none. The drawer's contents (header, filter, `Sidebar`, FAB, destinations) are built inline in `index.tsx` (lines ~191-217) around home-only state (`open`, `onList`, `level`, the address history).

**Decision**: extract the builder into `features/shell/useShellDrawer.tsx` taking the few inputs it needs (open session, selection callbacks, modal state); `index.tsx` uses it unchanged in behaviour, `settings.tsx` uses it with `open` none, session click navigating home with `?session=`, and the modal open state held in the page's own state (Settings is a separate route; there is no address key for it, and `SettingsPage` already keeps its sections drawer the same way). On a phone Settings then has two menu affordances: the shell's navigation icon (this drawer) and the sections menu already in `SettingsPage`; labels differ (`shell.nav.open`, `settings.sections.open`) and the e2e asserts both.

**Rejected**: a second drawer implementation in Settings (Principle VIII); moving the Settings route under the home route (large, out of scope).

## R6, R7. FR-006, FR-007 pins

Behaviour exists. `newSessionShortcut` shows `noDaemonToast` with no daemon (index.tsx:180), and `shortcuts.ts:73` matches `textarea`, which xterm's helper element is. Both get e2e that fail when the behaviour is removed (mutation noted in the test: remove the guard). If the xterm keys reach the page on a browser (Firefox or WebKit), that is a proven bug and is fixed with its test (spec US4).

## R8. FR-008 RTL feasibility

**Finding**: react-native-web does not expose a mutable direction; its `I18nManager.isRTL` is false on web and `forceRTL` is a no-op. Components default their direction from it (`ModalDrawer.tsx:88`, `NavigationRail.tsx:57`, `ResizeHandle.tsx:27`, `TreeView.tsx:142`), so `dir=rtl` on the document would flip flex rows (CSS) but not these.

**Decision**: add `src/platform/direction.ts` (`isRtl()`: `document.documentElement.dir === "rtl"` or an RTL locale, guarded like `colorScheme.ts`) and use it where `I18nManager.isRTL` is read as a default. The e2e sets `dir=rtl` before load and asserts bounding-box positions (drawer right of centre, rail right, FAB left, handle on the drawer's start edge, breadcrumb order). Fallback per FR-008: where a position cannot be asserted in react-native-web, a Jest style-level test is the pin and the reason goes in the close-out.

**Rejected**: `I18nManager.forceRTL` (no-op on web); a locale `ar`/`he` bundle (no strings exist; a `dir` flag suffices).

## R9. FR-010 test debt (T125 to T129)

- T125: run the M4a C6 and M4b C7 tests in a `git worktree` at `40c0eec` and `4e241b2`; record the assertion failures in `specs/2174-web-client-usability/tdd/cycle-log.md`, or the reason (a commit missing, tests not buildable there) if not runnable.
- T126: replace `waitForTimeout(300)` in `e2e/md3.spec.ts` with a wait on the rendered view (a locator `toBeVisible` or a `data-` signal the view already sets); 3 consecutive runs.
- T127: value assertions (`toHaveTextContent`, role, state) for the `toBeTruthy` calls in `tests/shell/AppShell.test.tsx`, `tests/session/sessionHeader.test.tsx`, `tests/settings/SettingsPage.test.tsx`; each proven to fail on a wrong target.
- T128: `tests/sidebar/latency.test.tsx` asserts render counts or uses fake timers, not a 100 ms wall bound; 10 runs `--runInBand`.
- T129: Firefox/WebKit results come from CI links in the close PR (cloud cannot download the browsers).
- M4a Review B: a fresh reviewer checks M4a against its tasks and files; verdict recorded via `record-verdict.sh` in `specs/2174-web-client-usability/autopilot.md`.

## R10. FR-011 #2206 SC-002

**Decision**: the automated part is the stand-in CLI hand-over case (`specs/2206-.../contracts/e2e.md`): it asserts exactly one card for a handed-over request and 0 for a routine one when the stand-in emits no hand-over. The real-classifier part is manual: numbered steps (account, launch, a routine task, a handed-over task, expected 0 and 1 cards, where to record) in `specs/2206-structured-auto-permission-mode/quickstart.md` section B, under 15 minutes (SC-006). Whether the stand-in hand-over e2e already exists is checked first in M4 (grep `e2e.md` cases) and only gaps are added.

**Rejected**: running the real classifier in CI (no account, out of scope).
