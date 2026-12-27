# Quickstart: check the feature

Prerequisites: a trusted `mise.toml` and `cargo` on the `PATH`. No cluster and no GitHub access are needed.

1. `scripts/dev/build-lock.sh cargo test -p micold-core newest_open`: the choice of the pull request.
2. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --lib unit_supervision`, and `-p micold-core turn_lookup`: when a lookup starts and when the notice goes out.
3. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --lib attach_unreported`: the lookup, the draft, the dropped results.
4. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test unreported_pr`: end to end. A worker ends its turn with a ready pull request on its branch; within 2 minutes its task is in CI, IMPLEMENT has room and `get_pr` answers. The draft case stays in IMPLEMENT with one `worker_idle`, and is attached after it was made ready and the next turn ended.
5. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator pr_monitors`: the mark on a link; `--test orchestrator board`: `awaits_report`.

The migration runs on PostgreSQL in CI, or locally with the variable that `tests/orchestrator/store_support.rs` reads.

What is seen in each case: [contracts/agent-tools.md](contracts/agent-tools.md).
