# Plan drift, M1a

| Path | Reason |
|---|---|
| `apps/client/src/features/sidebar/Sidebar.tsx` | Passes the selected worktree to New session as its preferred location (T016, FR-010) and keeps the attention list beside the tree. Named in plan.md for M4a; M1a touches only the New session call and the dialog wiring. |
| `apps/client/src/components/StateIndicator.tsx` | Exports the existing `label` as `stateLabel`, so the Overview card's session line names its state with the same message (T008). No behaviour change. |
| `apps/client/tests/support/escape.ts` | Test helper: one Escape through the overlay stack's handler, since the native test renderer delivers no `window` events (T013, T017). |
| `apps/client/tests/attention/attention.test.tsx` | The needs-you rule now counts waiting sessions (T001, FR-002): the fixture's rows start working, and the snapshot's waiting sessions are set idle, so the test still isolates the daemon's flag. |
| `apps/client/tests/navigation/home.test.tsx` | The status bar's "Need you: N" now counts waiting or flagged (FR-002) and is the jump button (T008); the assertion follows both. |
| `apps/client/tests/navigation/switcher.test.tsx` | Escape now closes the switcher through the overlay stack (FR-009, T013), not the field's key handler. |
| `apps/client/tests/transcript/largeEditor.test.tsx` | Same as the switcher: Escape goes through the overlay stack (T013). |
| `apps/client/tests/projects/promptPrefill.test.tsx` | New session now preselects the daemon's default agent (FR-010, T016); the two tests that start a terminal pick Terminal first. |
| `apps/client/tests/sidebar/latency.test.tsx` | The attention list now lists waiting sessions too (FR-002), so the test reads the tree's session rows only instead of every `session N` text on the page. What it measures is unchanged. |
| `apps/client/e2e/smoke.spec.ts` | The keyboard test's Tab loop gave up after 20 presses. The needs-you rule now lists waiting sessions (FR-002), so the attention list holds the mock's 12 waiting sessions before the tree: `main,` became the 20th stop in Chromium and the 21st in Firefox, which also stops on the sidebar's scroll container (PR #2181 CI, Firefox only). The bound is now 40; the stops the test walks are unchanged. |

`MISSING contracts/client-ui.md` is a read-only reference in task text, not a planned edit.
`scripts/autopilot/plan-drift.sh` does not match `.ts`/`.tsx` paths, so it reports every client file
as unplanned; the rows above are the paths no task names.

## Test order

T009 (`e2e/overview.spec.ts`) and T017 (`e2e/dialogs.spec.ts`) say "write failing", but both e2e
specs were written after the component code: the red phase of their behaviours was shown by the
jest tests of the same tasks (`tdd/cycle-log.md` C3, C5), whose red runs are recorded there. The
Playwright specs were then run green in Chromium only (see the ledger's *Follow-ups not done*).
