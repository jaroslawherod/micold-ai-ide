# Quickstart (#2968), kind stack with `maxInstances` for workers set to 1

## A. Automated

`scripts/e2e/e2e-kind.sh` suite `workers`.

## B. By hand (visual pass, wide and 390 px, `en` and `pl`)

1. Let a task end with an uncommitted file. Within a minute **Workers** shows its files, "takes no place" and both times; a second task runs.
2. Start session while the second runs: the row waits for room; when it ends, the worker comes back with the file and the conversation.
3. Discard on a row without a pod: the confirmation lists the file; afterwards no volume is left.
4. M2: hold a running task, start another, resume. Report a pull request, fail its checks, then pass them.

## Results

- §A: passed in the CI run of main at 6542bfd09 (2026-12-29), the merge of M2: W1 to W9 on kind, of which W2 and W3 cover this feature.
- §B: 2026-12-29, as a visual pass on the client's mock in Chromium, items 1 to 4 at 1280 and 390 px, `en` and `pl` (PR #3153). By hand on a
  cluster: not done, none was at hand.
