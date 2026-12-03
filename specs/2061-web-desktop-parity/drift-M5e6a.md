# Plan drift, M5e6a

- `crates/micold-daemon/src/change_reads.rs`: `map_diff`, `wire_weight` and `DIFF_WIRE_BUDGET` made `pub(crate)` so a pull request file's diff is mapped and bounded as `ChangeDiff`'s.
- `crates/micold-core/src/protocol/version.rs`: the protocol 97 bump T129 implies.
