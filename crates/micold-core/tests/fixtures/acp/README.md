# ACP fixtures

**Unverified until T001 (#2740).** The agent lines in `tests/acp_decode.rs` and the exchange of
`crates/micold-daemon/tests/fixtures/fake-agy/agy` are hand-written from the ACP spec and
`specs/2740-antigravity-cli/contracts/agy-acp.md` (Orca's dialect), not recorded from a real
agent. When the T001 spike records real traffic, replace them with the recordings and re-check
every field name (`sessionUpdate` variants, `usage_update`, `stopReason`, error codes).
