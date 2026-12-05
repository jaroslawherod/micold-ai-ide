# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-core/src/protocol/messages.rs` | T042 named `#[serde(default, skip_serializing_if = "Option::is_none")]` for `WorktreeSnapshot.parent_dir`. Skipping broke the existing postcard round-trips of `WorktreeSnapshot` and `ProjectSnapshot` (`protocol_roundtrip.rs`: postcard is not self-describing and the field is not the last of its frame), so it is `#[serde(default)]` only, as `SessionCreate.first_prompt`: `None` is written as `null`, and JSON without the field (a daemon older than 103) still reads as `None`. The T036 test asserts `null` instead of "not serialized" and round-trips both wires. `Location.parent_id` (client API, JSON only) keeps `skip_serializing_if`. contracts/location-parent.md says so under Hop 1. |
| `crates/micold-daemon/src/catalog.rs` (`display_name_of`) | T043 replaces both copies of the display-name closure: the two snapshot builders now share one helper for the worktree's own display name and its parent's, instead of a third copy inside `ParentView::wire`. |
| `crates/micold-daemon/src/orchestrator/directory.rs` | `add_project` also refuses an empty `parent_dir`, which would make `location_id` the project root's id (FR-022: never the root). Covered by the T038 test's `blank` row. |
| `crates/micold-core/tests/client_api_vectors.rs` | `parent_id: None` in its `Location` literal (compile fix; vectors unchanged). |
| `packages/protocol/src/mock/index.ts` | `MOCK_PROTOCOL_VERSION` 102 → 103 with the wire bump, so the mock's daemon details report the current version. |
| T039 socket test | The web client's `create_worktree` names no parent yet, so the test records the link a create from inside worktree A records (spec 1857) through `DaemonState::record_worktree_parent`, then broadcasts; removal goes through `ops::delete_worktree`, the same path the app's delete takes. |
