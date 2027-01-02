# Task 1fea8797: notes (#3523, #3499, #3088, #2942)

## Done
- One PR, #3542, branch `task-1fea8797`, head 2d1bd09dd (four issue commits and a merge of origin/main).
- Reported with `report_pr(3542)`; phase CI, waiting for checks. Nothing merged.
- Before/after screenshots are in the PR body (branch `screenshots/3523-batch`). Local checks and limits are listed there too.
- Inbox read before the PR was opened: nothing pending.

## Left
- Wait for a `returned` event. Fix failed checks and conflicts without asking, push, `report_pr` again.
- Never merge. After the merge, at hand-off, check the acceptance of all four issues from CI and the diff, then `report_done`.

## If checks fail
- `token_use_store::sc005_a_view_of_a_large_history_is_shown_in_time` failed locally on time (7.2 s, 2 CPUs); the code is untouched.
- A new migration needs `tests/fixtures/orchestrator/{sqlite,postgres}/vNNNN.sql`; ours is 0062. If main adds 0062, renumber ours.
- Jest: run `apps/client/node_modules/.bin/jest --config apps/client/jest.config.js --maxWorkers=2` from the repo root (about 10 min).
- PATH: `$HOME/.cargo/bin:$HOME/.local/share/mise/shims`.
