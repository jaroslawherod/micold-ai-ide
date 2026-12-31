# Quickstart: check that a coordinator is woken only when it can act

Rules: [contracts/inbox-wake.md](contracts/inbox-wake.md), [data-model.md](data-model.md).

## A. Automated

```bash
export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"
scripts/dev/build-lock.sh cargo test -p micold-core coordination::wake
scripts/dev/build-lock.sh cargo test -p micold-orchestrator coordination::
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator coordinator_wake
```

Expected: all pass. The last one runs a real orchestrator with a real daemon over sockets. It moves `created_at` in the store back instead of waiting.

To see the guard for new types, add a variant to `CoordinatorEvent`: the build fails at `class`. With a class but without a row in the guide, the guide test fails and names the type.

## B. By hand, on the kind stack

There is no visual change, so no visual pass. With a coordinator at rest and its terminal open:

1. Let a worker ask a question. The line appears at once.
2. Let two pull requests fail their checks within a minute. One line appears, a little more than 60 seconds after the first, and `read_inbox` returns both.
3. Start a worker. No line appears for `worker_started`. Ask the coordinator to call `read_inbox`: the event is there.
4. Repeat 2 and restart the orchestrator (`kubectl rollout restart`) after 30 seconds. One line appears, not earlier.
5. With every place taken, let the coordinator be refused a start, free a place, let it acknowledge the `capacity_free` and start nothing. Take the place away and give it back: no line.

## Results (close, 2026-12-31)

- A, on `5e4ef217c` with the close PR's test changes, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`: `micold-core coordination::wake` 11 passed; `micold-core coordinator_event_guide` 1 passed; `micold-orchestrator --lib coordination::` 278 passed, 1 ignored; `--test orchestrator coordinator_wake` 7 passed. Clippy of both crates clean.
- B: not run. The pod of the close unit has no `kind`, `kubectl` or `docker`, so no behaviour was checked by hand on a cluster.
