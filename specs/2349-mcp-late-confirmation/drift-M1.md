# Plan drift, M1

| Path | Reason |
|---|---|
| `crates/micold-daemon/tests/orchestrator/ws_confirmations.rs` | Call sites updated for the new `DaemonState::confirm` signature (T012: `CallKey` and `Binding` parameters); the test's behaviour is unchanged (SC-004). |

`MISSING contracts/mcp-follow-up.md` and `MISSING data-model.md` are read-only references in task text, not planned edits.
