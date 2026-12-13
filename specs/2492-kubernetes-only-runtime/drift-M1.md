# Plan drift, M1

| Path | Reason |
|---|---|
| crates/micold-core/src/kube/credentials.rs | old-path re-export of `sign_in_dir`, `POD_ENV` (T007) |
| crates/micold-core/src/kube/settings.rs | old-path re-export of `kube_settings` (T008) |
| crates/micold-core/src/provision/attempt.rs | old-path re-export of `CancelToken` (T011) |
| crates/micold-core/src/sandbox/mod.rs | old-path re-exports of the moved items (T005, T006) |
| crates/micold-core/src/ssh/reconnect.rs | old-path re-export of `Backoff` (T010) |
| crates/micold-core/src/ssh/status.rs | old-path re-export of `LinkStatusReport`, `STATUS_*` (T009) |
| crates/micold-core/tests/main.rs, tests/pod_identity_path_map.rs | the T004 test and its wiring |
| crates/micold-daemon/src/state.rs | caller switch to `ai_cli_sign_in` (T006) |
| research.md (reported MISSING) | false positive: touched (R4 verdict, T003); the task names it without its directory |
