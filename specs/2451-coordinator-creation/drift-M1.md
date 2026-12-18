# Plan drift, M1 (#2451)

Paths the drift script reports and why each is accepted.

- `crates/micold-core/src/mcp/tools.rs`: T011 names the MCP catalog tests in `crates/micold-core/src/mcp/`; the test lives in `tools.rs`'s tests module. No production code changed there.
- `crates/micold-daemon/migrations/{sqlite,postgres}/0018_coordinators.sql` and `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0018.sql`: named by T005 and T006 with brace expansion, which the script does not expand.
- `packages/protocol/src/generated/client-api.ts`: named by T017; the script reads the `src/generated/` form.
- `crates/micold-daemon/tests/orchestrator/ws_viewer.rs`: not planned. Its harness sends every request kind in one second; the two new kinds took the count past the default session burst of 100 (`rate_limited` at `get_start_attempt`), so `signed_in` now allows a burst of 1000. Test harness only.
- `MISSING contracts/coordinator-api.md`, `contracts/coordinator-store.md`, `data-model.md`: read, not changed (spec inputs named in tasks).
- `MISSING scripts/api-types.sh`, `scripts/autopilot/scoped-gate.sh`, `scripts/build-lock.sh`, `ws_support.rs`, `unit.rs`: run or reused, not changed (`unit.rs` only supplies `IMPLICIT_COORDINATOR`).
- T017 and quickstart step 5 named `cargo test -p micold-core --test client_api_schema`, a target that does not exist (`autotests = false`; the module is aggregated in `tests/main.rs`). Corrected in tasks, quickstart and plan to `cargo test -p micold-core --test main client_api`, the command run (review B round 1, B-F1).
- `specs/2451-coordinator-creation/tdd/cycle-log.md`, `drift-M1.md`: this feature's own records.
