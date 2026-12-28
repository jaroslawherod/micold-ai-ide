# Plan drift, M9

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M9 <base>` does not match to a path in tasks.md, and what became of a path that is gone.

| Path | Task | Reason |
|---|---|---|
| `ChatQuestions.tsx`, `InboxPane.tsx` | T066 | gone since #2989: the desk shows `QuestionCard` in `desk/NeedsYou.tsx` and `desk/ItemArea.tsx`, so the change is in `NeedsYou.tsx` |
| `features/review/DiffView.tsx` | T066 | not used: the proposal has no `diff` before the texts of delivery 2 (client-api.md); T094 brings it. A long reason folds out with `FoldToggle` |
| `apps/client/src/features/coordination/ProposalBody.tsx` | T066 | planned by its short name: the body of a proposal in its question's card |
| `apps/client/src/features/coordination/QuestionCard.tsx` | T066 | planned by its short name: it shows `ProposalBody`, and the title of a proposal in the user's language |
| `apps/client/src/features/coordination/desk/NeedsYou.tsx` | T066, T068 | in place of `ChatQuestions.tsx` and `InboxPane.tsx`: it keeps a proposal that ended under the user's answer until it is hidden |
| `apps/client/src/features/coordination/useQuestionNotifications.ts` | T066 | a notification names a proposal in the user's language |
| `apps/client/src/features/platform/overview/Overview.tsx` | T066 | the overview names a proposal in the user's language |
| `apps/client/src/features/coordination/workerTuning.ts` | T066 to T068 | the words of settings, values, evidence, outcomes and the server's fixed reasons, shared by the two parts |
| `apps/client/tests/features/coordination/workerTuning.test.ts` | T068 | the fixed reasons have words here, and the server still says them (review A round 1, A4) |
| `apps/client/src/features/workspaces/WorkerSettingsGroup.tsx` | T067 | planned by its short name: the values and the changes of a project's workers |
| `apps/client/src/features/workspaces/ProjectCard.tsx` | T067 | the group's place beside the other groups of a project |
| `apps/client/src/features/workspaces/OrchestratorProjects.tsx` | T067 | the group on a viewer's page, which has no `ProjectCard` |
| `apps/client/src/features/platform/settings/SettingsPage.tsx` | T067 | a viewer reaches the projects section |
| `apps/client/src/i18n/en.json` | T068 | planned as `i18n/{en,pl}`: the words |
| `apps/client/src/i18n/pl.json` | T068 | planned as `i18n/{en,pl}`: the words |
| `apps/client/src/platform/api/errors.ts` | T068 | the refusal `use_the_proposal` has words |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | T068 | the test of the refusals lists `use_the_proposal` |
| `apps/client/src/ui/FoldToggle.tsx` | T069 | `aria-expanded` was missing on the web |
| `apps/client/tests/features/coordination/proposalBody.test.tsx` | T066, T068 | the component tests of `ProposalBody` |
| `apps/client/tests/features/coordination/questionNotifier.test.tsx` | T066 | the test of the notification's words |
| `apps/client/tests/features/workspaces/workerSettings.test.tsx` | T067, T068 | the component tests of `WorkerSettingsGroup` |
| `apps/client/tests/support/workerTuning.ts` | T066, T067 | a proposal and its question, shared by the three tests above |
| `apps/client/e2e/worker-tuning.spec.ts` | T069, T073 | the Playwright cases. The one of another window has no second window: the mock lives in the page, so a change of its feed simulates the other window. That a real orchestrator tells a second client of a change and a revert is proved by `another_window_hears_that_the_settings_changed` (`worker_tuning_changes.rs`) |
| `apps/client/eslint.config.js` | T073 | `dist-e2e`, the export that the browser test serves, is build output and not linted |
| `packages/protocol/src/api.ts` | T066, T067 | the three requests |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T066, T067 | the three requests over the socket |
| `packages/protocol/src/mock/index.ts` | T066, T067 | the mock that the component and Playwright tests run on |
| `packages/protocol/tests/api.test.ts` | T066, T067 | its stub of the interface has the three requests |
| `packages/protocol/tests/real/workerTuning.test.ts` | T066, T067 | the wire form of the three requests |
| `packages/protocol/tests/workerTuning.test.ts` | T066, T067 | holds the mock to the contract |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs`, `apps/client/playwright.real.config.ts`, `mise.toml`, `docs/development/client.md` | T073 | no job runs a browser against a real orchestrator any more, so an ignored test plays the installation; `mise run client-e2e-real` |
| `apps/client/eslint.config.js` | T069 | found at close: lint leaves out `dist-e2e`, the export that the browser tests make |
