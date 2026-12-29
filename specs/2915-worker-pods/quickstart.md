# Quickstart: each worker runs in its own pod (#2915)

How to see that the feature works. Contracts: [contracts/](contracts/). States: [data-model.md](data-model.md).

## A. Checks without a cluster

```bash
mise run test-core                                   # worker_pod, places, unsaved, board, reconcile
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator worker_pods    # real orchestrator, real daemons
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test listener_reconcile --test crd_provisioner
pnpm --filter client test && pnpm --filter client exec playwright test coordinator-workers
```

Expected: green. The `worker_pods` tests need no container runtime; each played pod is a daemon process with a home of its own.

## B. On kind

```bash
mise run image
scripts/e2e/e2e-kind-workers.sh            # rows W1 to W8; W1 to W4 with M1, W5 to W8 with M2
```

| Row | What is done | What must be seen |
|---|---|---|
| W1 | template of 3 places; one coordinator starts three tasks | two new pods with the worker limits, each with the project cloned and one session, within 180 s; none in the coordinator's pod; the third start is refused `no_capacity` naming 3 |
| W2 | close a unit whose commits are pushed | pod, claim and secrets gone within 60 s; the coordinator is told once; the third task's worker runs within 240 s; its pod stays while its pull request waits for a review, comes back for the hand-off after a person merged it on GitHub (#3060), and goes within 60 s of the worker's report |
| W3 | close a unit with an uncommitted file; then discard it as the owner | the pod stays and the file is named; after the discard nothing is left within 60 s |
| W4 | a worker size that no node has, then a quota with no room, then an image that never enrols | after 120 s the item is in TODO with the reason, no instance is left, 0 failed attempts; with the image, 3 instances one after another, then TODO with the cause and nothing left (SC-006) |
| W5 | delete a worker's pod, keep its claim | the uncommitted file is there and the same conversation goes on within 240 s |
| W6 | delete a pod and its claim | unit `stopped`, item BLOCKED, one message within 300 s, nothing left |
| W7 | one worker fills its memory | only it is interrupted; the coordinator and the other worker answer within 30 s |
| W8 | delete the coordinator's pod and claim; then change the template's image | the new briefing lists the worker as running and its pod is the same; then the worker resumes in its own pod |

## C. By hand on the local stack (visual pass)

1. `scripts/local-stack/local-stack-kind.sh up`, sign in, create a coordinator, start two tasks. The board shows "starting", then the running
   workers.
2. Leave a file uncommitted and close the unit. The worker's row shows the kept pod, the file and *Discard*.
3. Remove the coordinator. The dialog lists the file. Cancel: nothing changed. Confirm: no worker pod is left after a minute
   (`kubectl get daemoninstances`).
4. Repeat step 2 at phone width, by keyboard only, and with a screen reader; as a viewer there is no *Discard*.

## Results

| Part | When and where | Result |
|---|---|---|
| A | 2026-12-24, container of the milestone units | pass; the browser tests in Chromium there, in Firefox and WebKit in CI |
| B, W1 to W8 | 2026-12-24, CI on 4bd490e61, the head of #2975 | pass, as did the shards without the provisioner and with the backend `pod` (SC-009) |
| C | not run | needs a person with the local stack; T047 stays open for it |
