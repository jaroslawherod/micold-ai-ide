# Plan drift, M6

- `docs/SUMMARY.md`: untouched on purpose. T049 names it, but the link to
  `user-guide/provisioned-daemons.md` is already at line 22 (added in M5).
- `crates/micold-e2e/tests/provisioning_rig/mod.rs`, `crates/micold-e2e/tests/provisioning_api.rs`,
  `crates/micold-e2e/Cargo.toml`: the in-process orchestrator rig of T029 moved to a shared module so
  the T047 restart test reuses it (a restart needs to start a second orchestrator on the same data).
  `provisioning_restart` is registered in Cargo.toml.
- `crates/micold-core/src/orchestrator/provisioning/pod.rs`: T048's check found a real FR-026
  dependency (`crate::kube::clone`); `clone_dest` now computes the same directory locally.
- `specs/1722-rn-client-k8s/plan.md`: the parity matrix doc T049 updates.
