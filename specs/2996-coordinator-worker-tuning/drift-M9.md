# Plan drift, M9

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M9 <base>` does not match to a path in tasks.md, and what became of a path that is gone.

| Path | Task | Reason |
|---|---|---|
| `ChatQuestions.tsx`, `InboxPane.tsx` | T066 | gone since #2989: the desk shows `QuestionCard` in `desk/NeedsYou.tsx` and `desk/ItemArea.tsx`, so the change is in `NeedsYou.tsx` |
| `features/review/DiffView.tsx` | T066 | not used: the proposal has no `diff` before the texts of delivery 2 (client-api.md); T094 brings it. A long reason folds out with `FoldToggle` |
| `apps/client/src/features/coordination/{QuestionCard,useQuestionNotifications}`, `features/platform/overview/Overview.tsx` | T066, T068 | the title of a proposal in the user's language wherever a question is named |
| `apps/client/src/features/coordination/workerTuning.ts` | T066 to T068 | the words of settings, values, evidence and outcomes, shared by the two parts |
| `apps/client/src/features/workspaces/{ProjectCard,OrchestratorProjects}.tsx`, `features/platform/settings/SettingsPage.tsx` | T067 | the group's place, also on a viewer's page |
| `apps/client/src/ui/FoldToggle.tsx` | T069 | `aria-expanded` was missing on the web |
| `apps/client/src/platform/api/errors.ts`, `tests/i18n/refusal-reasons.test.ts` | T068 | the words of `use_the_proposal` |
| `packages/protocol/src/{api,mock/index,real/RealOrchestratorApi}.ts` and their tests | T066, T067 | the three requests, and the mock that the tests run on |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs`, `apps/client/playwright.real.config.ts`, `mise.toml`, `docs/development/client.md` | T073 | no job runs a browser against a real orchestrator any more, so an ignored test plays the installation; `mise run client-e2e-real` |
