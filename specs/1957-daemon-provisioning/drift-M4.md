# M4 plan drift

- Task paths are written relative (`daemon/provisioning/pod.rs`); the real paths are `crates/micold-daemon/src/orchestrator/provisioning/...` (as in drift-M3). `pod.rs`, `supervisor.rs`, `service.rs`, `audit.rs` carry T033/T038/T039; `fake.rs`/`fake_cluster.rs` gain the probe, unreachable and delay hooks the tests need (`FakeProbe`, `set_unreachable`, `set_delay`); `provisioning/mod.rs` gains the `DaemonProbe` port and `Provisioner::will_delete`.
- `crates/micold-core/.../provisioning/failure.rs`: the `SecretMissing` failure cause (M3 deferral F6).
- `crates/micold-daemon/src/orchestrator/{link.rs,directory.rs,mod.rs}`: the wiring T033/T034 need: a link refused for its version reaches the service (`version_mismatch`/`linked`), the session probe is built over the sessions list, and a new session on a mismatched daemon is refused in `directory.rs::create`.
- `crates/micold-daemon/Cargo.toml`: the four new test targets (autotests are off).
- `tests/provisioning_client_api.rs`, `tests/provisioning_pod.rs`: the M3 "stop and remove are not supported yet" cases now describe behaviour that exists (unknown-daemon refusal; stop/remove covered in `provisioning_stop_remove.rs`).
- `deploy/helm/micold/{templates/networkpolicy.yaml,values.yaml,values.schema.json,README.md}`, `scripts/tests/chart-provisioner.test.sh`: the `networkPolicy.apiServer` egress value, the other M3 deferral.
- A restart now reuses this daemon's own volume and replaces its stale secrets (`pod.rs::create`), so Stop then Start/Replace does not end as a name clash (found by the Replace test).
