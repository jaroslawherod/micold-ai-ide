# Plan drift, M5e6a

- `crates/micold-daemon/src/change_reads.rs`: `map_diff`, `wire_weight` and `DIFF_WIRE_BUDGET` made `pub(crate)` so a pull request file's diff is mapped and bounded as `ChangeDiff`'s.
- `crates/micold-core/src/protocol/version.rs`: the protocol 97 bump T129 implies.

## Recorded at close-out

`plan-drift.sh M5e6a b7f8647^ b7f8647` (PR #2124) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `crates/micold-core/src/protocol/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-daemon/src/github_reads.rs` | unplanned | implementation file the milestone's tasks needed but did not name |
