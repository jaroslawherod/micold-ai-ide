# Quickstart: 3079

## A. On kind (`t10` in `crates/micold-e2e/tests/workers/tuning.rs`)

1. As `t8`: a worker runs, a larger memory is confirmed, and its next pod finds no room. **Verify**: `waiting_for_room`; both sizes in its view.
2. Leave it alone for a while. **Verify**: it still waits; `keepLastSize` is not set. (The wait is shown only after the relink bound, 900 s in the workers release, which the case waits out.)
3. `continue_at_last_size`. **Verify**: within 240 s the worker is back; the pod's requests and limits are those of the pod before; the claim's name and a file that is not committed are the same; the project's value and its changes are unchanged; one `worker_back` names the size; `keepLastSize` is gone.
4. Make room and delete the pod. **Verify**: the next pod has the value in force.

## B. Visual pass

Light and dark, wide and phone width, by keyboard: a worker that waits (as operator and as viewer, with and without a known last size, after an out-of-memory kill), after the choice, *had room*, a refused choice; a proposal with *no room*, *not known*, *room* (mock), loading, failed, and one for a smaller size without the line.

## C. By hand

`mise run test-core`; `scripts/dev/build-lock.sh cargo test -p micold-orchestrator last_size`; the client's jest and `coordinator-workers.spec.ts`. One heavy run at a time.

## Results (close, 2026-12-31)

- **A**: `t10` runs in CI's kind jobs for the workers; all of them passed on #3347.
- **B**: not run as listed at the close. The last UI reviews of M2 and M3 were MINOR-only (ledger, `reviews`); which of
  B's states and keyboard paths they looked at is not recorded.
- **C**: the core `worker_resize` tests (41 passed), the orchestrator `last_size` tests (16 passed) and jest
  `proposalBody` (56 passed) ran at the close; the web client e2e job passed on #3347. No full `test-core` run.
