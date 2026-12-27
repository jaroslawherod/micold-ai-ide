# Contract: the sender check

A test in `crates/micold-orchestrator/tests/orchestrator/protocol_senders.rs`.

- **C1** Messages: every variant of `ClientMsg`, `DaemonMsg` and `OperationResult` in `protocol/messages.rs`, read from the source.
- **C2** Product code: `src/` of `micold-core`, `micold-daemon`, `micold-orchestrator`. Not product code: `micold-e2e`, `tests/`,
  `test_doubles/`, and any item under `#[cfg(test)]`, `#[test]` or `feature = "test-support"` / `"test-env"`.
- **C3** A sender is an expression that builds the variant. A pattern, the first argument's pattern in `matches!`, a comment and a
  doc link are not.
- **C4** Macros: arguments of expression macros and the arms of `tokio::select!` are read. A macro that names a message and cannot
  be parsed fails the test with file and line, so nothing is skipped silently.
- **C5** Allow list: `(message, reason)` in the same file; content: [daemon-protocol.md](daemon-protocol.md) P5.
- **C6** Failures, all listed at once: `no sender: <message>`; `allowed but sent: <message>, <file>:<line>`;
  `allowed but unknown: <message>`; `allowed without a reason: <message>`.
- **C7** The scan fails when it finds fewer than 50 messages or no sender at all: a broken scan is not a pass.
- **C8** The rules are tested on small source strings, one case for each of C2 to C6.

Known limit: product code that builds a message without sending it counts as a sender (a work order becomes a
`WorktreeCreate` inside the daemon). The review covers that.
