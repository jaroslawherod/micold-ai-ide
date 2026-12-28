# Quickstart: check the feature

Prerequisites: a trusted `mise.toml` and `cargo` on the `PATH`. No cluster is needed.

1. `scripts/dev/build-lock.sh cargo test -p micold-core closing_question`: what counts as a closing question, its text and the cut.
2. `scripts/dev/build-lock.sh cargo test -p micold-daemon --test secret_mask`, and the daemon's test target that holds the turn end cases: the question on the session's summary, masked, and gone with the next turn.
3. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --lib unit_supervision`: when the event is told, passed over and tried again; the older events as before.
4. `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test unreported_pr`: end to end. A worker ends its turn with a question; within 10 seconds the coordinator has `worker_question` with the text, and no `worker_idle` after it. An answer starts a turn, whose question raises the next event.

What is seen in each case: [contracts/agent-tools.md](contracts/agent-tools.md).
