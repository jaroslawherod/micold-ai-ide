# Research: Kubernetes is the only runtime

## R1. Keep-list enforcement per removal PR (FR-001, US1.2)

Decision: a script `scripts/check-removed-paths.sh <module>...` (new, M2, with a `scripts/tests/` case) greps `crates/` outside the named modules for `crate::<module>`, `micold_core::<module>` and `use <module>::` and fails on a hit; each removal PR runs it and pastes the removed-path list and "none in K1 or K2" in its description. Rejected: relying on `cargo check` alone (it finds Rust references but not docs, scripts, chart or CI references to removed paths); a CODEOWNERS rule (no owner for "kept").

## R2. Constitution gate (FR-016, Q3, A6)

Decision: M0 to M3 are pure additions; M4 and later wait for #2502. Detect with `gh issue view 2502 --json state` plus a grep of `.specify/memory/constitution.md` on `origin/main` for the amended Principle IV; both MUST hold. Rejected: starting M4 on the owner's word (the gate is the owner's own rule, Q3); editing the constitution here (barred).

## R3. K2 moves keep the old path alive (FR-002)

Decision: each K2 item moves to a neutral module with its tests, and the old location gets `pub use <new path>` so M1 deletes nothing; the removal PRs delete the old module including the re-export. New homes: `Bytes`, `MilliCpus`, `DEFAULT_MEMORY`, `DEFAULT_MILLI_CPUS` into `daemon_resources.rs` (their user); `SecretsBase`, `relink_ai_cli_sign_ins`, `ai_cli_sign_in_links`, `CredentialLayout` into new `ai_cli_sign_in.rs`; `kube::credentials::{sign_in_dir, POD_ENV}` into new `pod_env.rs`; `KubeSettings` into new `kube_settings.rs` (used by `daemons.rs`); `ssh::argv::CONTAINER_DATA_DIR` into the daemon crate beside `supervisor.rs` (its only user; M1 re-greps whether the pod needs it, else it is K2b); `ssh::status::{LinkStatusReport, STATUS_FILE, STATUS_VERSION}` into new `link_status.rs`; `ssh::reconnect::{Backoff, MAX_DELAY}` into new `backoff.rs`; `provision::CancelToken` into new `cancel.rs`; `AiCliSelection`, `ImageRef`, `basic_image` constants are used only by `kube/start.rs` and `kube/settings.rs`: they are not moved but removed with `kube/` unless M1's grep finds another caller (then they follow the caller). Rejected: moving the callers to the old paths later (two touches per caller); a `kept/` umbrella module (a name that says nothing about what is inside).

## R4. `MountSet`, `pathmap::reverse`, `STATE_CONTAINER_DIR` (spec K2, K2b)

Facts: `link/resolve.rs`, `link/mod.rs` and `path_insert/mod.rs` call `MountSet`/`pathmap`. In a pod nothing is mounted at a different path than on the host (the daemon runs in the pod's own filesystem), so the path map is the identity there. Decision: M1 greps each caller and writes the verdict in the milestone's PR; default is that `MountSet` and `pathmap::reverse` are removed in M8 with their `link/` and `path_insert/` call sites simplified to the identity (a test in M1 pins that a pod config yields the identity map before the call sites change); `STATE_CONTAINER_DIR` goes with them. If a caller turns out to need the map, it moves to `link/mount_map.rs` and `STATE_CONTAINER_DIR` moves with it (the spec's K2b rule). Rejected: deciding now without the grep (the spec says the plan MUST grep; this plan records the method and default, M1 records the result).

### R4 verdict (M1, T003, grep of `crates/` and tests)

| Item | Callers outside its own module | Verdict |
|---|---|---|
| `MountSet` | `path_insert/mod.rs` (container insert target), `link/resolve.rs` (doc only), tests of `sandbox_*`, `daemons_isolation`, `protocol_auth`, daemon `sandbox_real_*` | Container-only. Removed in M8 with its tests; `path_insert` simplified to the identity. Not K2. |
| `pathmap::reverse` | `link/resolve.rs::file` (only when `ctx.sandbox` is `Some`), `link/mod.rs` (a comment), `sandbox_*` tests | Container-only. Removed in M8; the `Some(sandbox)` arm goes, the `None` arm is the identity. Pinned by `tests/pod_identity_path_map.rs`. Not K2. |
| `STATE_CONTAINER_DIR` | `path_insert` (tests), daemon `server.rs` (`set_in_sandbox`), `state.rs` (comments) | Container-only (detects a container daemon). Removed with `server.rs`'s `in_sandbox` in M6/M8. Not K2. |
| `AiCliSelection` | `kube/start.rs`, `provision/{mod,ai_cli}.rs`, tests | Used only by `kube/start.rs` and `provision/`: removed with them (M10). Not moved. |
| `ImageRef` | `kube/settings.rs` (a field of `KubeSettings`), `daemons_kube` and daemon `session_start` tests | Follows `KubeSettings`: `kube_settings.rs` still imports `sandbox::image::ImageRef`; M8 must move `ImageRef` (and `basic_image`'s pinned default) with it or drop the field. Recorded as a follow-up. |
| `basic_image` | `kube/settings.rs` (default image constants) | Same as `ImageRef`. |
| `CONTAINER_DATA_DIR` | `supervisor.rs` `container_git_tests` only | K2b, container-only: the test module now holds its own literal; `ssh::argv`'s constant goes with `ssh/` (M9). |

M1 also leaves two edges for later milestones, not K2 items themselves: `ai_cli_sign_in.rs` still imports `sandbox::{CredentialShare, CONTAINER_SECRETS_DIR}` (M8 moves `CredentialShare` and drops the container `SecretsBase::ContainerAuth` arm), and `kube_settings.rs` still imports `kube::credentials` and `sandbox::image::ImageRef` (M10/M8).

## R5. Proof that container-only items are unreachable in a pod (FR-014, K2b)

Decision: a daemon-crate test starts the daemon state with the config the chart renders (`kind = kubernetes`, data dir `/var/lib/micold-daemon`, `HOME` under it, no `offered.json`) and asserts `set_in_sandbox` is false, `offered_clis()` is `None`, `align_container_home` is not called and no setup turn runs; a second case adds a non-empty `image` and a `daemon.home`. The chart's values are read from `deploy/helm/micold/templates/daemon-statefulset.yaml` through the existing `scripts/chart-check.sh` render, not retyped. The `image` setting on a pod config: **ignored with a warning in M6, dropped from the model with the migration key list** (Q2: it is one of the retired keys). Rejected: deleting first and relying on the kind e2e (a late failure in a 40-minute job).

## R6. CI savings measurement (SC-004, M0, M13)

Decision: `gh run list --workflow ci.yml --branch main --status success --limit 3 --json databaseId,createdAt,updatedAt` then `gh run view <id> --json jobs` per run gives per-job start and end; record job minutes, total runner minutes (sum of job durations, arm runners separate), longest-pole job and the shard count in `ci-baseline.md` (M0) and the same table after M11 (M13). Three runs each, median reported, runs chosen to contain a Rust change. Rejected: one run before and after (the issue's own jobs vary by cache state); estimating from the workflow files (the spec's table lists steps, not minutes).

## R7. Removed-test list (FR-009, SC-003)

Decision: before each removal, `cargo test -p <crate> -- --list` is saved (scratchpad); each removal PR carries a table `file | tests | covers only removed runtime? | reason`. A test that also covers K1 is rewritten in M4 (before the removal) to run without the runtime. M13 compares the K1 counts. Rejected: counting at the end only (a lost test then has no reason recorded).

## R8. Sidecar removal order (#2459, Q4)

#2459's staged order (both modes, default `pod`, drain, delete one release later) protects installs with running sidecar daemons. The owner's decision that Kubernetes pods are the only runtime and takeover of the issue would let the plan shorten it to: M3 adds pod-mode e2e, M5 flips the default and deletes sidecar mode, and the upgrade note (M12) says an install with `daemons.mode: sidecar` must move to `pod` first; `values.schema.json` rejects the old value with a message naming the removed mode (US2.2). **Owner decision (settled: yes): is a release required between the default flip and the deletion?** Conservative default, in force until answered: yes. M5a flips the chart default to `pod`, gate G3 is a release containing it, then M5b deletes sidecar mode. If the owner waives the release, M5a and M5b merge into one PR.

## R9. `Unsupported` registry entries (FR-008, SC-007)

`DaemonRuntime::Unsupported` already exists (spec Key Entities). Decision: M6 keeps `Host`, `Container`, `Ssh` only as the serde input shape that deserialises into `Unsupported { original }`, which serialises back verbatim; the test loads a registry with all three, asserts none is started and the saved bytes equal the input. Rejected: dropping the entries on load (destroys data, the owner's rule in US5).

## R10. Settings-key migration (FR-018, Q2)

Decision: new `migrate_retired_settings(&Path)` in `settings.rs`, reached only by a new explicit subcommand `micold-daemon config --migrate [--dry-run]` (added in M2, a pure addition: the container runtime still reads these keys until M8, so nothing strips them automatically before G1). It removes `sandbox`, `container_name`, `image` namespace keys from the file, writes a `.bak` copy once, reports each key removed, and is idempotent. M6 drops the read path; a file still holding a key then fails start-up with "unsupported config: key `<k>` was removed; run `micold-daemon config --migrate`" (the failure is therefore testable, and the command is the way out). Rejected: migrating automatically at start-up in M2 (switches off a live container sandbox profile before G1, and makes the M6 failure unreachable); silently ignoring unknown keys forever (hides the removed runtime from the user).
