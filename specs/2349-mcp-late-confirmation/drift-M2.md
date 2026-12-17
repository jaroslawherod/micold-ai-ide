# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-daemon/tests/mcp_cross_session.rs` | The US2 outcome tests for a retained `send_session_input` prompt (late decline, expiry, target or caller gone) sit beside M1's follow-up tests and their helpers (`left_pending`, `following_up`). |
| `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs` | Asserts the declined message now naming the request id (FR-010). |

`MISSING crates/micold-daemon/src/state.rs`: T021 needed no change there. The registry (`confirm.rs`, M1) already ends `Retained` and `Allowed` requests as `TargetGone`, broadcasts the withdrawal and wakes a waiting follow-up; the `state.rs` entry points only delegate. T017's tests cover it. `MISSING contracts/mcp-follow-up.md` is a read-only reference in task text.
