# Plan drift, M2

| Path | Reason |
|---|---|
| crates/micold-daemon/src/config_migrate.rs, crates/micold-daemon/src/lib.rs | the `config --migrate` subcommand lives in its own module, as `config check` does (T019) |
| crates/micold-daemon/src/config_check.rs | dispatches `--migrate` to it: `crates/micold-daemon/src/main.rs` already hands every `config ...` call to `config_check::main`, so it stays untouched (reported MISSING) |
| crates/micold-daemon/tests/config_migrate.rs, crates/micold-daemon/tests/pod_unreachable.rs, crates/micold-daemon/tests/main.rs | the T018a and T015 tests and their wiring |
| crates/micold-daemon/src/server.rs | `in_app_owned_container(dir)` extracted from `run` so T015 (a), (e) test the real check |
| crates/micold-daemon/src/state.rs | `container_home_fix`, `offered_clis`, `setup_turn` made `pub` for T015 (b), (c), (d); no other change |
| scripts/chart-daemon-env.sh | T015 reads the chart's rendered env through it; `scripts/chart-check.sh` (reported MISSING) is not edited: it only lints and runs the render tests |
| crates/micold-core/src/daemon_config/mod.rs, crates/micold-core/src/daemons.rs | `Kind::ALL`, `DaemonRuntime::LABELS`: the one function that lists the variants for T016 |
| crates/micold-core/tests/runtime_variants.rs, crates/micold-core/tests/main.rs | the T016 test and its wiring |
| .github/pull_request_template.md | the removed-paths block of T020 (no template existed) |
