# Plan drift, M1 (#1742)

Paths `scripts/autopilot/plan-drift.sh specs/1742-health-metrics-limits-shutdown M1` reports, each
with its reason.

## UNPLANNED (changed, named by no M1 task)

| Path | Reason |
|---|---|
| `crates/micold-daemon/src/orchestrator/terminal.rs` | T005: `Shared::new` gained the `Arc<Metrics>` parameter; this file's tests build a `Shared` |
| `crates/micold-daemon/src/orchestrator/watch.rs` | T005: same `Shared::new` signature change in its tests |
| `crates/micold-daemon/src/orchestrator/directory.rs` | T005: same `Shared::new` signature change in its tests |
| `crates/micold-daemon/tests/orchestrator/ws_signin.rs` | T006: `rig_with(rate, metrics)` lets the sign-in case (US1.3) count into a `Metrics` the test scrapes; the existing `rig` delegates to it |
| `scripts/tests/chart-defaults.test.sh` | T013: the chart test checks the scrape annotations (on, port, `podAnnotations` precedence, off) |
| `scripts/tests/fixtures/chart-default.golden.yaml` | T013: the default render now carries the scrape annotations |

## MISSING (named by an M1 task, not in the diff)

| Path | Reason |
|---|---|
| `Cargo.toml` | T001: the `rt` feature is in the diff; the drift script misses it when the M1 range is diffed after a rebase. Kept although M1 does not use it: T001 adds it for M4's `TaskTracker` (research R7) |
| `specs/1742-health-metrics-limits-shutdown/contracts/metrics.md` | Written in the design PR (#2358); the implementation renders it byte for byte, no change needed |
| `crates/micold-daemon/src/orchestrator/hub.rs` | T005: the hub reaches the metrics through `Shared`, which carries the `Arc<Metrics>`; no hub change needed |
| `crates/micold-daemon/src/orchestrator/link_listener.rs` | T005: the link listener hands `Shared` to `link.rs`, which reads the metrics from it; no listener change needed |
| `scripts/e2e-kind.sh` | T008: the `ops` suite already runs under `MICOLD_E2E_SUITES=ops`; the new case needs no script change |
