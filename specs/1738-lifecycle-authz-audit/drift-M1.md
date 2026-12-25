# Plan drift, M1 (#1738)

- `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs`: UNPLANNED, accepted. Its
  private `interrupted_stack` is parameterised (`interrupted_stack_with(options)`, `pub(crate)`) so
  T008's restart test reuses it with a downgradable authenticator instead of copying it (T002: no
  copies).
- `plan-drift.sh` MISSING lines (`contracts/lifecycle-audit.md`, `data-model.md`, `self.user.lock`,
  `ws_project_prompt.rs`, `ws_upstreams.rs`) are references or prose in task text, not planned files.
