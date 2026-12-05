# Plan drift — M5c2


## Recorded at close-out

`plan-drift.sh M5c2 40fec77^ 40fec77` (PR #2105) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `crates/micold-core/src/client_api/classify.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/client_api/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/issue_types.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-core/src/naming.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-core/src/protocol/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/protocol/version.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/tests/protocol_roundtrip.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/tests/schema_hash.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/src/catalog.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/jira_reads.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/state.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `packages/protocol/schema/client-api.schema.json` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `packages/protocol/src/generated/client-api.ts` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `contracts/settings-ws.md` | missing | planned spec artifact under specs/; plan-drift does not compare specs/ paths |
