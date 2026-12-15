# M3 plan drift

- Paths in tasks.md are written relative (`core/orchestrator/provisioning/pod.rs`, `daemon/provisioning/...`); the real paths are `crates/micold-core/src/...` and `crates/micold-daemon/src/...`. `pod.rs` of core and daemon, and `cluster_rest.rs`, are present; `daemon.toml` is the pod's config content built in core `pod.rs` (`config_toml`), not a file.
- `daemon/provisioning/cluster.rs` (the `Cluster` port) and `fake_cluster.rs` (the `FakeCluster` T030 names): split out of `pod.rs` and `cluster_rest.rs` so the port has one definition.
- `crates/micold-core/.../provisioning/mod.rs`, `crates/micold-daemon/.../provisioning/mod.rs`: module registration.
- `crates/micold-daemon/Cargo.toml`: the two new test targets (the crate has autotests off).
- `crates/micold-daemon/src/orchestrator/config.rs`: `ProvisioningSettings::with_env`, reading the chart's `MICOLD_PROVISION_*` env vars M2 added (T031 needs the namespace and advertise URL).
- `deploy/helm/micold/templates/deployment.yaml`, `README.md`, `scripts/tests/chart-provisioner.test.sh`: the advertise URL env var is always set (derived link Service URL when `provisioner.advertiseUrl` is empty), FR-015.

T030 names "no SQL store" as an unavailable case: without the SQL store `build_provisioning` is never called (it needs the enrollment service and the store handle), so the provisioner is never registered and the kind is not offered; the other two cases are tested in `provisioning_pod.rs`.
