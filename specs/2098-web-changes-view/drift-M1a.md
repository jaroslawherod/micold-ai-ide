# Plan drift, M1a

| Path | Reason |
|---|---|
| `crates/micold-core/src/review/mod.rs` | `RelPath::from_wire`: validates a wire path (relative, no `..`, no empty part) for T009; also `GitCli::diff_only` in `review/git.rs` (review A F2: no side reads for a daemon diff). |
| `crates/micold-core/tests/schema_hash.rs` | The protocol-version constant follows the T005 bump 90 to 91. |
| `crates/micold-daemon/Cargo.toml` | `[[test]] change_reads` for the socket-level test of T010. |
| `crates/micold-daemon/src/lib.rs` | Registers the `change_reads` module (T007). |
| `crates/micold-daemon/src/state.rs` | `change_location`: resolves a worktree dir name from the catalog to its directory (T007). |
| `crates/micold-daemon/tests/change_reads.rs` | T010's test lives here, not in `server.rs` tests: a socket-level test needs the `tests/support` connection helpers. tasks.md T010 and the M1a Verify line name it. |

`MISSING data-model.md` is a read-only spec input named in T005's text (the wire types are described there), not a planned edit.

## Merge of main before #2103 merged (2026-12-03)

#2061's settings writes (PR #2105) also took protocol 90 → 91 first, so this feature's changes reads move to 91 → 92 (`version.rs`, `tests/schema_hash.rs`, `docs/daemon.md`, contracts/changes-ws.md). Earlier mentions of "91" in tasks.md, plan.md, research.md and tdd/cycle-log.md mean this bump.
