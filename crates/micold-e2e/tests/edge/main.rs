//! The `edge` suite (#2051 M1, US1, SC-001): a customer edge enrolls against the control site and
//! its `Edge` CR shows Online; the edge cluster exposes nothing inbound; a pod without a valid
//! certificate stays Offline. Needs the control-site release of scripts/e2e-kind.sh (installed with
//! `--edge-controller`) plus an edge release of `deploy/helm/micold-edge` and its enrollment token
//! Secret, announced through `MICOLD_E2E_EDGE_NAME` (the Edge the release enrolled as) and
//! `MICOLD_E2E_EDGE_CONTEXT` / `MICOLD_E2E_EDGE_NAMESPACE` (the edge cluster); skips without them.

mod mcp;
mod online;

use std::time::Duration;

/// SC-001: an enrolled edge is Online within 60 s of its pod starting.
pub const ONLINE_WITHIN: Duration = Duration::from_secs(60);
