# Research: one session per worktree binding

- **R1. What 776 left.** `grep -rn LocationHasSession crates` and `occupancy.rs`: the occupancy check, `start_block`, the `main` marker and the `Additional` soft limit exist. The epic plan's "nothing stops several sessions" predates reading them. Decision: M2 is the agent half of the rule.
- **R2. Where to refuse.** Options: refuse in the daemon's tool handlers, or in `decide`. `decide` is pure, table-tested and already runs on every call (`check_policy`), which is the epic's "checked on every tool call". Decision: `decide`.
- **R3. Hide the flag from the schema?** Dropping it would turn a refusal an agent can read into `unknown property`, and `mcp_tools_catalog` pins it. Decision: keep it, refuse it with a reason.
- **R4. Plain shell terminals.** The analysis suggests allowing them beside an agent session. Out of scope; 776's occupancy counts every un-archived session.
