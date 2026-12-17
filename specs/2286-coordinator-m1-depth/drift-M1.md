# Plan drift, M1

| Path | Reason |
|---|---|
| `crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs` | T010: `record_worktree_parent` now takes `Option<&Placement>`, so the existing test builds the link with `place_worktree` first. No assertion changed (SC-005). |
| `crates/micold-daemon/tests/mcp/mcp_worktree_parent.rs` | T010 signature fallout, as above (spec 1857 tests stay green, SC-005). |
| `crates/micold-daemon/tests/mcp/mcp_worktree_parent_neighbourhood.rs` | T010 signature fallout, as above. |
| `crates/micold-daemon/tests/mcp_create_session.rs` | T010 signature fallout, as above (spec 1945 tests). |
| `crates/micold-daemon/tests/mcp_cross_session.rs` | T010 signature fallout, as above. |
| `crates/micold-daemon/tests/orchestrator/ws_projects.rs` | T010 signature fallout, as above. |
| `crates/micold-daemon/tests/support/mcp.rs` | T010 signature fallout in the shared test helper that links a caller worktree. |
| `crates/micold-daemon/src/mcp/tools.rs` (`create_with_optional_session`) | Review A round 1 F1: a worktree-only `create_worktree` that asked for a parent now fails with `service_error` when the link cannot be written, as the session path already did (spec 1945). The depth limit counts from the stored link (FR-002), so a silently missing link would let a later child escape the limit. |

`MISSING config-max-depth.md`, `MISSING contracts/mcp-depth.md`, `MISSING mcp-depth.md`, `MISSING data-model.md` and `MISSING tdd/test-list.md` are read-only references in task text, not planned edits. `MISSING crates/micold-core/tests/mcp_tools_catalog.rs`: T015 updates it only if it pins the tool text; it does not, so it is untouched.
