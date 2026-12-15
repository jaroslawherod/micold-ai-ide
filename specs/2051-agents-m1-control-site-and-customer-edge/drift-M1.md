# Plan drift, M1

| Path | Reason |
|---|---|
| `crates/micold-daemon/src/orchestrator/link.rs` | Edge routing lives in the existing link task (kind check, duplicate name, expiry, `EdgeLinkGuard`) instead of a new `link_listener.rs`, which does not exist in the tree (T014). |
| `crates/micold-daemon/src/orchestrator/mod.rs`, `crates/micold-daemon/src/lib.rs` | Module wiring, `Shared.edges`, `Detached::edges()`, the `--edge-controller` flag (T002, T016). |
| `crates/micold-core/src/orchestrator/dial.rs` | `LinkStatus` arms for the three new `RefuseReason` words (T004). |
| `deploy/helm/micold-edge/templates/*`, `deploy/helm/micold-edge/ci/*` | T010/T011 name the chart directory only. |
| `deploy/helm/micold/templates/{deployment,edge-controller-rbac}.yaml`, `deploy/helm/micold/ci/edge-controller.yaml` | T018 names the directory only; the RBAC file is T007's Role. |
| `crates/micold-daemon/tests/edge_controller.rs`, `crates/micold-daemon/tests/edge_enroll.rs`, `crates/micold-daemon/tests/edge_cli.rs` | `[[test]]` entries added (the daemon crate has `autotests = false`); `edge_cli.rs` covers `micold-daemon edge` (argument parsing, loopback enrollment, exit statuses) for the diff coverage gate. |
| `crates/micold-daemon/src/edge/upstream.rs`, `crates/micold-daemon/src/orchestrator/edge_proxy.rs`, `Cargo.lock` | Module stubs for the edge MCP upstream and proxy declared in the plan's layout (one doc line each, M2 fills them); `Cargo.lock` follows the `kube`, `k8s-openapi` and dev-dependency (`tower`, `http`) additions. |

`MISSING orchestrator/enroll_api.rs`, `orchestrator/link_listener.rs`, `enroll.rs`: not edited. Token binding already exists (`CreateToken.bound_daemon_id`, #1729): `create` refuses a second token for a bound name, and the link refuses a certificate whose id is not an `Edge` (`CertificateNotEnrolled`), an edge that does not announce `edge-mcp` (`KindMismatch`) and a second link (`DuplicateName`). The "minting clash check" of T013 is therefore covered at enrollment and link time (research.md, M1 outcomes); `edge_enroll.rs` tests each. `enroll.rs` is reused unchanged by `micold-daemon edge`.

Unobserved Verify step: the kind e2e (`cargo test -p micold-e2e --test edge online`) cannot run here (no kind or helm) and skips without `MICOLD_E2E_EDGE_*`. Follow-up, not in M1: `scripts/e2e-kind.sh` installs the control site with `--edge-controller`, the edge chart and the token Secret, and exports those variables.

`edge` is excluded from the default kind suites in `scripts/e2e-kind.sh` on purpose until a follow-up wires the control site (`--edge-controller`), the edge chart, the token Secret and the `MICOLD_E2E_EDGE_*` variables; SC-001 (Online < 60 s) is not observed in CI before that follow-up lands.
