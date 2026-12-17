# Drift M3

- `crates/micold-core/src/daemon_config/mod.rs`: untouched. T024 was confirm-only: `max_depth` already rides the live `[session]` table (M1) and `restart_keys` names no session key.
- `daemon.toml`: a test fixture name in T022/T023, not a repo path.
