# Plan drift, M2

`plan-drift.sh` compares this PR's diff with the tasks' paths. These paths are outside the plan:

- `crates/micold-core/tests/mcp_tools_catalog.rs`, `crates/micold-daemon/tests/mcp_binding_spawn.rs`,
  `crates/micold-daemon/tests/mcp_read_latency.rs`: tests that pin the tool catalog (the shipped
  names, the full `tools/list`, and the arguments each read-only tool is timed with). A new tool
  fails them until it is added; T008 names `mcp/tools.rs` tests, but these three are where the
  catalog is pinned.
- `crates/micold-core/tests/mcp_policy.rs`: T008's policy test, in the file that holds the policy
  table tests (the plan named `mcp/policy.rs`, which has no test module).
- `crates/micold-daemon/tests/mcp/mcp_start_gate.rs`: `sample` and `BLOCK` made `pub(crate)` so
  `mcp_start_capacity.rs` reuses them rather than copying them.
- `contracts/start_capacity.md` (MISSING): a spec-relative path that is read, not changed; the
  contract needed no edit.
