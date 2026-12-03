# Plan drift, M5e4

- `crates/micold-core/src/protocol/messages.rs` and `crates/micold-core/src/protocol/version.rs`: T122 (`ClientMsg::PrChanges`, `OperationResult::PrChanges`; the 95 → 96 bump and its note).
- `crates/micold-core/tests/{protocol_roundtrip.rs,schema_hash.rs}`: T122 tests and version pins.
- `crates/micold-daemon/src/github_reads.rs`: T123 (`pr_changes`, `pr_changes_from` and their lib tests).
- `crates/micold-daemon/src/server.rs`: T123 (the `PrChanges` handler; a non-repository refused as `ReviewStatus`).
- `crates/micold-daemon/src/change_reads.rs`: `map_files` made `pub(crate)` so `PrChanges` rows are sorted and capped exactly as `ChangeList`'s (review B F3); no behaviour change.
- `docs/daemon.md`: T123 (one line for `PrChanges`, as T117 added one for `ChangeIds`).
