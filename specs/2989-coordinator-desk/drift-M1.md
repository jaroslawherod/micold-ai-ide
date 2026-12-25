# Plan drift, M1

The tasks write paths with the short names of tasks.md (*client*, *coord*, *desk*, *shell*, *ctests*), which the
check does not expand. The files that no task names, with their reasons:

| Path | Reason |
|---|---|
| `.specify/feature.json` | spec-kit's pointer to the feature directory, written by its skills. |
| `apps/client/src/features/coordination/ChildrenPane.tsx` | Shown as a view that scrolls as a whole: its own scroll box is gone, its chips are cut. |
| `apps/client/src/features/coordination/PrChip.tsx` | The short chip of FR-010, and a chip that is cut at the edge of a phone instead of running out of it. |
| `apps/client/src/features/coordination/desk/DeskRoute.tsx` | The desk as a page, shared by the two routes of T015. |
| `apps/client/src/features/coordination/desk/DeskView.tsx` | The frame of T031's views. |
| `apps/client/src/features/coordination/desk/ReadOnly.tsx` | The read-only line of T028. |
| `apps/client/src/features/coordination/desk/Section.tsx` | The titled part the three lists of T019 share. |
| `apps/client/src/features/coordination/desk/StartFailure.tsx` | The refused start of T028, in the header or in place. |
| `apps/client/src/features/coordination/desk/WorkerTranscript.tsx` | The worker transcript of T019. |
| `apps/client/src/features/coordination/desk/useCoordinatorActions.tsx` | The menu's actions of T026, also used by the state panel (T028). |
| `apps/client/src/features/coordination/desk/useDeskAddress.ts` | The address of the desk (T014, T019, T031). |
| `apps/client/src/features/sessions/SessionContent.tsx` | `tight`, passed to the transcript. |
| `apps/client/src/features/sessions/transcript/TranscriptView.tsx` | `tight`: under a waiting item the transcript gives height up before the composer does (T029's geometry found the composer cut). |
| `apps/client/src/platform/storage.ts` | The window's storage for the selection (T004). |
| `apps/client/src/ui/AppListRow.tsx` | `meta`, `tooltip` and an accessible name for the list's rows (T014). |
| `apps/client/src/ui/CutText.tsx` | Cut text with its full text at hand (T012, T018). |
| `packages/protocol/src/mock/index.ts` | `?mock-coordinators=`: coordinators that a reload of the mock finds again, for `e2e/desk.spec.ts`. |
| `apps/client/src/platform/drafts.ts` | Review 1: half-typed text outlives the page the router mounts afresh for each entry. |
| `apps/client/src/features/sessions/transcript/Composer.tsx` | Its message and pictures are such a draft. |
| `apps/client/src/features/access/signOut.ts` | Sign-out forgets the drafts. |
| `apps/client/src/features/access/SessionProvider.tsx` | Review 1: a lost session forgets the drafts. |
| `apps/client/tests/features/access/AuthGate.test.tsx` | Review 2: a sign-out and a lost session forget the drafts. |
| `apps/client/tests/features/sessions/transcript/attachments.test.tsx` | Review 2: a send in flight follows its draft. |
| `apps/client/tests/support/resetSidebarState.js` | Each component test starts without drafts. |
| `apps/client/src/features/coordination/desk/DeskNotifiers.tsx` | Review 1: the main screen keeps notifying of sessions and failed setups, which the sidebar did. |
| `apps/client/tests/features/coordination/desk/deskNotifiers.test.tsx` | Its test, and the drafts'. |
| `apps/client/src/features/sessions/attention/useAttentionNotifications.ts` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/sessions/attention/AllowNotifications.tsx` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/sessions/attention/AttentionList.tsx` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/workspaces/setup/SetupNotifier.tsx` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/workspaces/setup/SetupTag.tsx` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/platform/sidebar/LocationRow.tsx` | The notification or its offer, shared by the sidebar and the desk. |
| `apps/client/src/features/platform/navigation/history.ts` | Review 1: the back arrow of a session does not lead to the desk. |
| `apps/client/src/ui/AppBanner.tsx` | Its action takes an icon, a disabled state and a test id, for the failed coordinator (R-STATE-3). |
| `apps/client/eslint-suppressions.json`, `apps/client/e2e/visual/screens.ts` | The merge of #2987: fewer raw values are left, and its screens start from "All sessions". |
| `apps/client/tests/features/coordination/coordinatorChoices.test.tsx`, `docs/user-guide/coordinators.md` | The merge of #2811 (PR #2813): what a coordinator and its new workers run on moves from the removed page to the desk's header (at every width, #2811 FR-008; above a phone's chat only while nothing waits, or the question no longer fits 390 px whole, SC-002), its pickers to the menu's **Edit projects and models**, its page test to the desk. |
| `scripts/ci/ci-kind-checks.txt` | Declares row L26 (T034); the registry's test asks for it. |

Named by a task under its short name, or a test of such a file (T-number in tasks.md):

- `apps/client/app/(app)/coordinator.tsx`
- `apps/client/app/(app)/index.tsx`
- `apps/client/app/(app)/sessions.tsx`
- `apps/client/app/(app)/settings.tsx`
- `apps/client/e2e/coordinator-approval.spec.ts`
- `apps/client/e2e/coordinator-board.spec.ts`
- `apps/client/e2e/coordinator-ci-loop.spec.ts`
- `apps/client/e2e/coordinator-hold.spec.ts`
- `apps/client/e2e/coordinator-workers.spec.ts`
- `apps/client/e2e/desk.spec.ts`
- `apps/client/e2e/drawer.spec.ts`
- `apps/client/e2e/helpers.ts`
- `apps/client/e2e/issue-confirmation.spec.ts`
- `apps/client/e2e/phone.spec.ts`
- `apps/client/e2e/pseudo.spec.ts`
- `apps/client/e2e/rtl.spec.ts`
- `apps/client/e2e/runs.spec.ts`
- `apps/client/e2e/screenshots.spec.ts`
- `apps/client/e2e/shortcuts.spec.ts`
- `apps/client/e2e/smoke.spec.ts`
- `apps/client/e2e/topbar.spec.ts`
- `apps/client/src/features/coordination/ChatQuestions.tsx`
- `apps/client/src/features/coordination/CoordinatorPage.tsx`
- `apps/client/src/features/coordination/CoordinatorsSection.tsx`
- `apps/client/src/features/coordination/InboxPane.tsx`
- `apps/client/src/features/coordination/QuestionCard.tsx`
- `apps/client/src/features/coordination/QuestionNotifier.tsx`
- `apps/client/src/features/coordination/child.ts`
- `apps/client/src/features/coordination/coordinatorCauseKey.ts`
- `apps/client/src/features/coordination/desk/CoordinatorList.tsx`
- `apps/client/src/features/coordination/desk/Desk.tsx`
- `apps/client/src/features/coordination/desk/DeskChat.tsx`
- `apps/client/src/features/coordination/desk/DeskHeader.tsx`
- `apps/client/src/features/coordination/desk/ItemArea.tsx`
- `apps/client/src/features/coordination/desk/NeedsYou.tsx`
- `apps/client/src/features/coordination/desk/QueueList.tsx`
- `apps/client/src/features/coordination/desk/WorkerList.tsx`
- `apps/client/src/features/coordination/desk/WorkersSummary.tsx`
- `apps/client/src/features/coordination/desk/address.ts`
- `apps/client/src/features/coordination/desk/derive.ts`
- `apps/client/src/features/coordination/desk/selection.ts`
- `apps/client/src/features/coordination/useCoordinatorTab.ts`
- `apps/client/src/features/coordination/useQuestionNotifications.ts`
- `apps/client/src/features/platform/overview/Overview.tsx`
- `apps/client/src/features/platform/shell/AppShell.tsx`
- `apps/client/src/features/platform/shell/ModalDrawer.tsx`
- `apps/client/src/features/platform/shell/NavigationDrawer.tsx`
- `apps/client/src/features/platform/shell/NavigationRail.tsx`
- `apps/client/src/features/platform/shell/useSessionActions.tsx`
- `apps/client/src/features/platform/shell/useShellDrawer.tsx`
- `apps/client/src/features/platform/sidebar/Sidebar.tsx`
- `apps/client/src/i18n/en.json`
- `apps/client/src/i18n/pl.json`
- `apps/client/src/theme/layout.ts`
- `apps/client/src/ui/EmptyState.tsx`
- `apps/client/src/ui/StateIndicator.tsx`
- `apps/client/src/ui/StateMark.tsx`
- `apps/client/src/ui/index.ts`
- `apps/client/tests/app/index.test.tsx`
- `apps/client/tests/app/layout.test.tsx`
- `apps/client/tests/app/runs.test.tsx`
- `apps/client/tests/app/sessions.test.tsx`
- `apps/client/tests/features/coordination/board.test.tsx`
- `apps/client/tests/features/coordination/child.test.ts`
- `apps/client/tests/features/coordination/childrenInbox.test.tsx`
- `apps/client/tests/features/coordination/coordinatorCauseKey.test.ts`
- `apps/client/tests/features/coordination/coordinatorFlows.test.tsx`
- `apps/client/tests/features/coordination/coordinatorPage.test.tsx`
- `apps/client/tests/features/coordination/coordinatorTabs.test.tsx`
- `apps/client/tests/features/coordination/decisionDialog.test.tsx`
- `apps/client/tests/features/coordination/desk/coordinatorList.test.tsx`
- `apps/client/tests/features/coordination/desk/derive.test.ts`
- `apps/client/tests/features/coordination/desk/desk.test.tsx`
- `apps/client/tests/features/coordination/desk/deskChat.test.tsx`
- `apps/client/tests/features/coordination/desk/deskHeader.test.tsx`
- `apps/client/tests/features/coordination/desk/deskNarrow.test.tsx`
- `apps/client/tests/features/coordination/desk/needsYou.test.tsx`
- `apps/client/tests/features/coordination/desk/queueList.test.tsx`
- `apps/client/tests/features/coordination/desk/selection.test.ts`
- `apps/client/tests/features/coordination/desk/support.tsx`
- `apps/client/tests/features/coordination/desk/workerList.test.tsx`
- `apps/client/tests/features/coordination/prChip.test.tsx`
- `apps/client/tests/features/coordination/questionNotifier.test.tsx`
- `apps/client/tests/features/coordination/workerPod.test.tsx`
- `apps/client/tests/features/platform/navigation/home.test.tsx`
- `apps/client/tests/features/platform/navigation/planUsage.test.tsx`
- `apps/client/tests/features/platform/overview/layout.test.tsx`
- `apps/client/tests/features/platform/shell/AppShell.test.tsx`
- `apps/client/tests/features/platform/shell/ModalDrawer.test.tsx`
- `apps/client/tests/features/platform/shell/NavigationDrawer.test.tsx`
- `apps/client/tests/features/platform/shell/NavigationRail.test.tsx`
- `apps/client/tests/features/platform/shell/SettingsRoute.test.tsx`
- `apps/client/tests/features/platform/shell/useShellDrawer.test.tsx`
- `apps/client/tests/features/platform/sidebar/Sidebar.test.tsx`
- `apps/client/tests/features/platform/sidebar/readOnly.test.tsx`
- `apps/client/tests/i18n/screens.test.tsx`
- `apps/client/tests/support/nativeSetup.js`
- `apps/client/tests/ui/emptyState.test.tsx`
- `apps/client/tests/ui/stateMark.test.tsx`
- `scripts/e2e/e2e-desk-browser.mjs`

`MISSING contracts/desk-ui.md` and `MISSING playwright-install.sh` are references in task text, not planned edits.

Found by row L26: `crates/micold-orchestrator/src/trackers/tokens.rs` (and its test
`crates/micold-orchestrator/tests/orchestrator/ws_coordinator_runtime.rs`). The orchestrator kept a removed coordinator in the list,
the snapshot and the feed, so the desk went on showing it. It now leaves them.

Found by CI Firefox after merging main (#3020): `apps/client/src/features/sessions/transcript/followBottom.ts`, so that a view shrunk by the connection banner keeps following.
