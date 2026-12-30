# Quickstart: prove the feature

Prerequisites: `mise trust`, Python 3.11 or later; for B also Docker and the kind stack.

## A. Without a cluster

`scripts/flow/pack.sh <dir>` writes the file `micold-flow.pyz`.

| # | Run | Expect |
|---|---|---|
| A1 | `python3 -m unittest discover -s flow/tests -t flow` | The framework's own tests pass |
| A2 | `scripts/flow/pack.sh <dir>` twice, then `scripts/tests/flow.test.sh` | The same `micold-flow.pyz` both times; versions agree; the action's steps pass on a correct project and fail on a wrong one |
| A3 | In a scratch repository with each file of `tests/mistakes/`: `python3 micold-flow.pyz check` | Exit 1 and the text of [contracts/flow-files.md](contracts/flow-files.md), *Mistakes* |
| A4 | `copy review`, then `check`, then `show` | The folder is there, no mistake, `show` unchanged; a second `copy` writes nothing |
| A5 | `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator flow_` | Stories 1 to 4, 6 and 7 over real sockets |
| A6 | `pnpm --filter @micold/client exec playwright test flow-refusal` | The card in Chromium, Firefox and WebKit, 390 px too |

## B. With the images

1. `scripts/checks/flow-plugin-smoke.sh <image>` for the daemon image of `packaging/orchestrator` and of
   `packaging/sandbox`. Expect: the plugin's skill in the first session; the reviewer's request with the frozen
   text, model, effort and tools; a command of 3 minutes ends by itself although the branch lowers the shell
   limit; the control run without `--agents` shows the branch's text.
2. `scripts/e2e/e2e-kind.sh workers`. Expect: the non-Rust project goes from issue to merged pull request, its
   steps in the order `show` prints, the issue closed with a line for each acceptance line.

## C. By eye, on the local kind stack

1. Put a mistyped action on the default branch of a project, start a task: the card in To do names file, line and
   name, wide and at phone width, light and dark.
2. Correct it and start again: the reason is gone.
3. Approve the pull request: the task is in Done at once, the worker works on, the issue closes, the pod goes.
4. Start the session of a finished task by hand: it keeps running until you end it.
5. Send that worker a message as the coordinator after its hand-off: the answer says the task is finished.

## Results at the close, 2026-12-29

On `bc27a3096`, unless a run is named. The CI run is 52617806052, on `adf131e90`, the merged head of PR #3188.

| # | Result |
|---|---|
| A1 | 193 tests passed, 1 skipped |
| A2, A3 | `scripts/tests/flow.test.sh` passed: the packed file, the action's steps, every mistake |
| A4 | Done by hand in M1b; `flow/tests/test_cli.py` has it since |
| A5 | 53 passed; the browser case is on demand (`mise run client-e2e-real`) |
| A6 | The CI jobs `web client e2e` in Chromium, Firefox and WebKit passed |
| B1 | Proven in M1a on the real images, and a CI step since |
| B2 | `flow::f1_…` passed in the CI job `workers` on kind |
| C1, C2 | Not done by eye on a stack: no session of this feature had a cluster. M2b's `ui-review` has pictures of the card at both widths, light and dark, and the browser case passed by hand against a real orchestrator |
| C3 to C5 | Not done by eye. `flow_hand_off` does them over real sockets, and `f1` does C3 on kind |
