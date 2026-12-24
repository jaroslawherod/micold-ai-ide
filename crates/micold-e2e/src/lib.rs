//! End-to-end suites for the orchestrator on a kind cluster (#1981, FR-010).
//!
//! `scripts/e2e/e2e-kind.sh` creates the cluster, installs the chart and runs each suite under
//! `tests/` with `MICOLD_E2E=1`. Anywhere else (`cargo test --workspace`) every suite test skips
//! and prints why; [`env::cluster_or_skip`] is the one gate. [`cluster`] wraps the `kubectl` calls
//! the suites make. Environment: `specs/1981-kube-e2e/contracts/harness-env.md`.

pub mod cluster;
pub mod daemons;
pub mod env;
pub mod fake_github;
pub mod fake_idp;
pub mod fake_jira;
pub mod fake_upstream;
pub mod listing;
pub mod mcp_tools;
pub mod secret_scan;
pub mod session_runner;
pub mod signin;
pub mod ws;
