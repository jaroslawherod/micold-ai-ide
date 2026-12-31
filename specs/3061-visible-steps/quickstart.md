# Quickstart: check that it works

Setup of a checkout as in `docs/development/`; commands with `mise run`, or `scripts/dev/build-lock.sh cargo` in a cloud thread.

## A. Automatic

| What | Command | Expected |
|---|---|---|
| Results in the journal | `scripts/tests/flow.test.sh` | green |
| View and rule | `cargo test -p micold-core task_steps` | green |
| The acceptance line of the issue | `cargo test -p micold-orchestrator --test orchestrator flow_steps` | a skipped review holds the task in Implement and is named; after it passed the task is in CI |
| Settings equal the commands | `cargo test -p micold-orchestrator --test orchestrator project_flow` | green |
| Card and settings, three engines | `pnpm --filter @micold/client exec playwright test task-steps project-flow` | green |
| Both against a real orchestrator | `mise run client-e2e-real` | green |

## B. By eye

Wide and at 390 px, light and dark, English and Polish; two windows side by side.

1. Start a task in a project with a check, a review and a step with `paths`. Open **Steps** in the card's menu in one window. Each step changes
   there and on the card in the other window within 5 seconds of its end.
2. Let the worker report before its review. The card says that the pull request was not accepted and names the review; the task stays in Implement.
3. Let the review pass and the worker report again. The block is gone and the task is in CI.
4. Push another commit in CI. The results say that they are for an older commit.
5. Settings › Projects: compare **Flow** with `micold-flow show` in a checkout of the same commit. Merge a mistake into the file, press **Read
   again**: the text is that of `micold-flow check`. Take the project's token away: the reason is shown, and no flow.

## C. Results at close (2026-12-31, `963900a`)

§A: every row run here passed but `client-e2e-real`, which was run with each milestone, not at
`963900a`, and is not in CI (its tests are `#[ignore]`: run by hand with `mise run client-e2e-real`). The Playwright row ran in
Chromium only; Firefox and WebKit are CI's (`client-e2e`); counts in
[tdd/verification.md](tdd/verification.md).

§B was not walked by eye against a real orchestrator. The card, the dialog **Steps** and **Flow** were looked at in the mock build
(`board-steps`, `board-steps-dialog`, `settings-project-flow`; wide and 390 px, light and dark, English). Two windows, a real
GitHub and Polish are held only by the automatic tests.
