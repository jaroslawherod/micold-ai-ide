//! The `restart` suite (#1981, FR-012, US3-3): the registry survives the orchestrator's pod being
//! deleted. Runs first among the suites that link daemons: it expects a fresh, empty volume.
//! Skips unless run by scripts/e2e/e2e-kind.sh.

// The tokens suite's helpers, shared by the tests that run on its release.
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

mod persistence;
mod pod_recovery;
mod shutdown;
