# Quickstart: check the feature

Prerequisites: a trusted `mise.toml` and `cargo` on the `PATH`. No cluster and no GitHub access are needed.

1. `scripts/dev/build-lock.sh cargo test -p micold-core newest_open`: the choice of the pull request.
2. `scripts/dev/build-lock.sh cargo test -p micold-core turn_lookup`, and `-p micold-orchestrator --lib unit_supervision`: when a lookup starts and when the notice goes out.
3. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --lib monitor_unreported`: the lookup, the draft, the one reminder, the dropped results.
4. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test unreported_pr`: end to end. A worker ends its turn with a ready pull request on its branch; within 2 minutes `get_pr` answers and the worker has one `unreported_pr`, with its task in IMPLEMENT. After `report_pr` the task is in CI. A worker that ignores it gets no second one, and the coordinator gets `worker_idle`. The draft case sends the worker nothing until the draft was made ready and the next turn ended.
5. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator pr_monitors`: the mark on a link; `--test orchestrator board`: `awaits_report`.

The migration runs on PostgreSQL in CI, or locally with the variable that `tests/orchestrator/store_support.rs` reads.

What is seen in each case: [contracts/agent-tools.md](contracts/agent-tools.md).
