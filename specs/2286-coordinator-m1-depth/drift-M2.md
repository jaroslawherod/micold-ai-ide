# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-daemon/tests/mcp/mcp_worktree_parent_neighbourhood.rs` | T019: two spec 1945 tests compare the removed parent and the unknown-worktree answer as whole objects; their expected objects gain `depth`/`role` and `max_depth` (contract `mcp-depth.md`). Every field they pinned keeps its value (FR-008). |
| `crates/micold-core/src/lib.rs` | Merge of `origin/main` (`pub mod edge;` beside `pub mod depth;`), not an M2 change. |

`crates/micold-core/tests/mcp_tools_catalog.rs`: T020 updates it only if it pins the tool text; it does not, so it is untouched.
