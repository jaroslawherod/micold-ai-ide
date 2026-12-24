# Quickstart: hold a task and run one first (#2956)

Contracts: [contracts/](contracts/). States: [data-model.md](data-model.md).

## A. Checks without a cluster

```bash
scripts/dev/build-lock.sh cargo test -p micold-core board               # hold, order, keeping, generated boards
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test hold_and_first        # real orchestrator, real daemon (M1)
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- board queue worker_pods ws_board_contract
pnpm --filter client test && pnpm --filter client exec playwright test coordinator-hold
```

| Test of `hold_and_first.rs` | What is done | What must be seen |
|---|---|---|
| E1 hold, run another first, resume | IMPLEMENT 1; worker A in a turn that runs a child process, with an uncommitted file; B and C in TODO, auto-start off; the user runs C first and picks A | A's process and its child are gone within 30 s, count free, C's worker runs within 60 s, B does not start; when C is in CI, A is still on hold; resume A: the same conversation, the file unchanged, one `resumed` message with `cut_off` |
| E2 a check fails during the hold | hold A in CI; the scripted GitHub fails its check and asks for changes | no session, no message, `bounces` as before; after the resume A is in IMPLEMENT with `bounces + 1` and reads one message with both |
| E3 restart during the hold | hold A, mark C first while there is no room; stop the orchestrator and start it on the same data; restart the daemon | A on hold and without a process, C still first; room frees: C starts |
| E4 two coordinators | two coordinators call `start_task` as room frees, auto-start on, C first | C gets it in 20 runs of 20; the calls are refused `kept_for_first` |
| E5 by hand | `send_prompt`, `restart_session` on A's session; a message and an answer to A | the first two refused `on_hold`; the others read once after the resume |

## B. On kind (M2)

```bash
scripts/e2e/e2e-kind-workers.sh                                          # beside: --test listener_reconcile without a cluster
```

New check of the suite `workers` (`crates/micold-e2e/tests/workers/rows.rs`), `full` in `scripts/ci/ci-kind-checks.txt` as its other rows,
with the test of `worker_pods.rs` and one of `listener_reconcile.rs` as twins; a pull request that changes it runs it: template with one place
for a worker; hold its task with an uncommitted file, a commit that was not pushed and a stash: the pod is gone within 60 s, the claim stays,
a second task's worker runs; end it, resume the first: a new pod on the same claim, all three are there, the same conversation goes on.

## C. Visual pass

`pnpm --filter client start:mock`, both themes, 1280 px and 390 px, English, Polish, the long and the right-to-left test languages:

1. A column with 2 working items and 1 on hold: `2/2`, "1 on hold", the mark with who and when.
2. An item on hold in CI whose checks failed; one that waits for room; one marked first that waits, with what it lacks.
3. "Run first" with nothing, with too little and with enough picked; with room; with an empty list; with a task that cannot be picked.
4. The same with the keyboard alone, and with a screen reader: each state is said in words.
5. As a viewer: the marks and no action.
