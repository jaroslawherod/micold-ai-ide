# Plan drift — M4c1


## Recorded at close-out

`plan-drift.sh M4c1 08379c01c^ 08379c01c` (PR #2084) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `apps/client/tests/support/nativeSetup.js` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/src/client_api/classify.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/client_api/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/protocol/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/protocol/version.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/tests/protocol_roundtrip.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/tests/schema_hash.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/src/github_reads.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/lib.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/orchestrator/directory.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/orchestrator/ws.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/server.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/state.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/tests/orchestrator/main.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/tests/orchestrator/ws_github.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/tests/orchestrator/ws_support.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/schema/client-api.schema.json` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `packages/protocol/src/generated/client-api.ts` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `contracts/projects-ws.md` | missing | planned spec artifact under specs/; plan-drift does not compare specs/ paths |
