# Plan drift, M1

Paths the diff touches that no M1 task names, and why:

- `crates/micold-core/src/daemon_config/files.rs`: the P1 check of `provider_file` (missing, empty, unreadable) lives with the other file checks; T003/T004 need it.
- `crates/micold-core/src/daemon_config/ai_cli_seed.rs`, `crates/micold-core/src/provision/ai_cli.rs`: the new `provider` and `provider_file` fields on `AiCli` entries must be filled in these two constructors.
- `crates/micold-daemon/Cargo.toml`: T006 and T008a say "wire into `tests/main.rs`"; `claude_provider_env.rs` is a separate target (it sets `PATH`), declared as a `[[test]]` here, like `ai_cli_config.rs`. `config_check.rs` is an existing target.
- T010's `claude_provider_docs.rs` is not built (ledger D3: `documentation_is_not_read` forbids tests reading `micold-docs` paths); review B checks the docs against quickstart section A.

Recorded at close (full paths, so `plan-drift.sh` matches them):

- `contracts/claude-state.md`: a spec artifact (`specs/1952-claude-credentials-per-daemon/contracts/claude-state.md`), written by T001 in the design PR, not a file in the code diff.
- `crates/micold-core/tests/claude_provider_docs.rs`: not built, see T010 above (ledger D3).
