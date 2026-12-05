# Plan drift — M1a


## Recorded at close-out

`plan-drift.sh M1a f22161c^ f22161c` (PR #2063) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `crates/micold-core/src/client_api/diff.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-core/src/protocol/version.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/tests/client_api_vectors.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/tests/protocol_roundtrip.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/tests/schema_hash.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/src/lib.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/orchestrator/directory.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/orchestrator/mod.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/src/output_log.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
| `crates/micold-daemon/tests/orchestrator/main.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/tests/orchestrator/ws_drive.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/tests/sessions/main.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/src/generated/client-api.ts` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `contracts/terminal-ws.md` | missing | planned spec artifact under specs/; plan-drift does not compare specs/ paths |
| `research.md` | missing | planned spec artifact under specs/; plan-drift does not compare specs/ paths |
| `scripts/api-types.sh` | missing | existing tool and test the task runs (regenerate the types, schema test green); used, not changed |
| `tests/client_api_schema.rs` | missing | existing tool and test the task runs (regenerate the types, schema test green); used, not changed |
