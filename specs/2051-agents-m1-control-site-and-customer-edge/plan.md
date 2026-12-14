# Implementation Plan: Agents M1 — control site and customer edge

**Branch**: `feat/2051_agents-m1-control-site-and-customer-edge` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2051-agents-m1-control-site-and-customer-edge/spec.md` (clarified). Parent: `specs/2046-paperclip-kagent-vision/spec.md`. Reuses #1725 (daemon dial), #1729 (CA, enrollment), #1730 (TLS WebSocket link), #1740 (control-site chart).

## Summary

Four independent pieces, in dependency order:

1. **Daemon env defaults** (US4, FR-009): one layer in `micold_core::session_env::build`; smallest, no dependencies.
2. **Credential volume and sign-in** (US3, FR-007, FR-008, FR-010): the control-site chart mounts the CLI config dir on `emptyDir{medium: Memory}`; the web terminal shows a guided sign-in banner and starts `claude` login; the SC-002 test searches the token-absence set.
3. **Edge CRD and controller** (FR-005, FR-012): a new `Edge` CRD (`micold.dev/v1`), generated from a Rust type, and a minimal reconciler in the orchestrator that writes `status` only. This is the first CRD and the first `kube`-crate client in the workspace (the existing `micold_core::kube` port is left alone, research R1).
4. **Edge chart, edge link, MCP proxy** (US1, US2, FR-001 to FR-004, FR-006): `deploy/helm/micold-edge` (MCP servers + tunnel client), the `micold-daemon edge` subcommand that enrolls and dials like a daemon and announces the `edge-mcp` capability, and an orchestrator-side HTTP endpoint that the daemon's existing `mcp_relay` exposes to sessions as upstream `edge/<name>/<server>`.

The edge reuses the daemon link wholesale (enrollment `enroll.rs`, `orchestrator_link::dial`/`renew`/backoff, `link_listener`, `cert_identity`); the new logic is: which `Edge` a certificate maps to, the MCP multiplexing frames on the link, and the chart.

## Technical Context

**Language/Version**: Rust (workspace edition 2021, MSRV 1.97), Helm v4.3.2 templates and JSON schema (pins of `scripts/install-kube-tools.sh`), bash, TypeScript + React Native (web terminal banner).

**Primary Dependencies** (versions checked 2026-12-11, research R1/R2): new Rust crates `kube` 5.3.0 (features `client`, `runtime`, `derive`, `rustls-tls` on ring if available, else its rustls feature; to be confirmed by the first `mise run check`) and `k8s-openapi` 0.29.0 (feature `v1_36` or the newest the crate offers, matched to kind's node image), both only in `micold-daemon`; `schemars` 1 already in `micold-core`. Existing: `tokio`, `tokio-tungstenite` 0.30, `rustls` 0.23, `rcgen`, `x509-parser`, `serde`. Images, pinned by tag and digest in chart values: `grafana/mcp-grafana` v2.7.0 (released 2026-12-09), `ghcr.io/containers/kubernetes-mcp-server` v0.2.0 (released 2026-12-07; the image path is confirmed by the first chart task, research R2); the tunnel client is the existing `micold-daemon` image.

**Storage**: none new in Postgres. `Edge` desired state is the CR; status is the CR's status subresource (FR-005; parent FR-002). The credential store is a Memory `emptyDir`. Local mode (Principle IV): none of this runs; the `edge` subcommand and controller only start when configured (research R6).

**Testing**: core unit tests (env layer, edge-name parsing, CRD schema snapshot, MCP frame codec); daemon integration tests with the real link and fake MCP server; `scripts/tests/chart-edge-*.test.sh` for `helm template` rules; `micold-e2e` kind suite (edge install, read call, denied write, link drop); the SC-002 test (research R5); web client Jest and Playwright for the sign-in banner; quickstart §B visual pass for the banner in Chromium, Firefox, WebKit.

**Target Platform**: Kubernetes >= 1.31 (same as #1740), amd64 and arm64 images.

**Project Type**: Rust daemons + Helm packaging + web client.

**Performance Goals**: Edge online within 60 s of install (SC-001); reconnect within the #1725 window (SC-005).

**Constraints**: no inbound port on the edge cluster; token on no disk (SC-002); MCP read-only by default; no secret value in chart values (the enrollment token goes through a Secret reference).

**Scale/Scope**: a handful of edges per control site; one orchestrator replica (#1740 FR-046).

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS. Every task pair is test then code; chart rules start as failing `helm template` tests; the kind e2e (real MCP servers, real link, real RBAC denial) and the SC-002 test with a real CLI process write the token, no fake hides the CLI (the sign-in itself is simulated by a fake issuer, the storage path is the real one). |
| II. Multi-Session | PASS. Edge MCP calls carry the session id and a per-call id; the link multiplexes concurrent calls without mixing responses (FR-006, edge case). Credentials are per control site, never per session state. |
| III. Worktree Integration | N/A. No worktree or VCS operation. |
| IV. Local-First Storage | PASS. Everything is the opt-in network deployment: the controller starts only with `--edge-controller` (set by the chart), the `edge` subcommand is separate, local mode is unchanged and offline. The credential volume change applies to the chart only. |
| V. TS + RN client, Rust core | PASS. Sign-in banner is TypeScript through the orchestrator API with generated types (new message in `micold-core` client_api, regenerated into `packages/protocol`); controller, link, proxy are Rust; the `Edge` name is a validated newtype so an invalid name is unrepresentable. |
| VI. Linux Daemons, Web Client Reach | PASS. Linux images; banner and paste of the sign-in code run in Chromium, Firefox and WebKit Playwright projects. |
| VII. Documentation | PASS. `docs/user-guide/edge.md` (install, enrollment, values, read-only defaults) and a sign-in section in the Kubernetes install guide, in `docs/SUMMARY.md`; `deploy/helm/micold-edge/README.md`. |
| VIII. Reusable UI | PASS. The banner uses the shared notice/button primitives; no feature-local one-off (task checks the component library first). |

Re-checked after design: unchanged.

## Complexity Tracking

| Deviation | Why | Rejected simpler |
|---|---|---|
| New `kube` + `k8s-openapi` dependency (large) | The controller must watch `Edge` CRs and patch status (FR-005); parent FR-001 puts the controller in the orchestrator. | Shelling out to `kubectl` in the orchestrator image: no watch, brittle, adds a binary. Hand-rolled `ureq` calls to the API server: re-implements auth, watch and reconnect. |
| No leader election in M1 | One orchestrator replica (#1740 FR-046); a Lease needs the controller RBAC of #2052. Parent FR-001 mentions it, so #2052 owns it. | Lease now: scope creep, untestable with one replica. |

## Project Structure

### Documentation (this feature)

```text
specs/2051-agents-m1-control-site-and-customer-edge/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── edge-crd.md        # Edge CR schema, status rules, RBAC
│   ├── edge-chart.md      # micold-edge values and rendered-object rules
│   └── edge-mcp-link.md   # link capability, MCP frames, naming, errors
└── tasks.md               # from /speckit-tasks
```

### Source Code

```text
crates/micold-core/src/
├── session_env.rs                  # CLI_TRAFFIC_DEFAULTS layer (FR-009)
├── edge/                           # NEW: pure rules
│   ├── mod.rs                      # EdgeName, ServerName, ExposedName (edge/<n>/<s>)
│   ├── crd.rs                      # EdgeSpec, EdgeStatus, Condition reason, schemars CRD
│   └── frame.rs                    # McpFrame codec (request, response, cancel)
├── orchestrator/announce.rs        # capability const EDGE_MCP
└── client_api/messages.rs          # SigninGuide message (FR-008), regenerated TS types
crates/micold-daemon/src/
├── edge/                           # NEW (subcommand `micold-daemon edge`)
│   ├── mod.rs                      # enroll if needed, dial, serve MCP frames
│   └── upstream.rs                 # HTTP client to the in-pod MCP servers (loopback)
├── orchestrator/edge_controller.rs # NEW: watch Edge, write status
├── orchestrator/edge_registry.rs   # NEW: certificate id -> Edge, online/last-seen, refusal reasons
├── orchestrator/edge_proxy.rs      # NEW: /v1/edge-mcp/<n>/<s> endpoint, route frames
├── mcp_relay.rs                    # edge-<n>-<s> relay upstreams (existing; extended); work-order builder adds per-task edge UpstreamGrants
├── orchestrator/enroll_api.rs      # token bound to an Edge name (FR-012)
├── orchestrator/link_listener.rs   # route edge-mcp announcements to edge_registry
└── supervisor.rs                   # applies the env defaults (existing build call)
deploy/helm/
├── micold/                         # + crds/edge.yaml, orchestrator RBAC for edges, memory credential volume
└── micold-edge/                    # NEW chart: Chart.yaml, values.yaml, values.schema.json, templates/
apps/client/src/features/terminal/  # SigninGuide banner (i18n strings in src/i18n)
crates/micold-e2e/tests/edge/       # kind suites; token_absence.rs
scripts/tests/chart-edge-*.test.sh
docs/user-guide/edge.md
```

**Structure Decision**: pure rules (names, schema, frames) in `micold-core` so they are unit-tested without sockets; I/O in `micold-daemon`; Kubernetes types only in the daemon crate (core has no `kube`, per its module comment).

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `micold-edge` chart: templates list in contracts/edge-chart.md; no Service/Ingress/Route template exists; `helm template` test asserts kinds |
| FR-002 | `daemon edge` reuses `enroll.rs`, `orchestrator_link::{dial,renew}`; refusal in `edge_registry` + `check_link_certificate` |
| FR-003, FR-004 | chart RBAC templates and `readOnly` values; kind e2e write denial; MCP flags `--read-only` (k8s) and `--disable-write` (Grafana) from values |
| FR-005 | `core::edge::crd`, `edge_controller.rs`, chart `crds/edge.yaml` and RBAC (status subresource only for the orchestrator SA; users get no `edges/status`) |
| FR-006 | `edge_proxy.rs` + `core::edge::frame`; offline error in contracts/edge-mcp-link.md |
| FR-007 | control-site chart: Memory `emptyDir` on `CLAUDE_CONFIG_DIR`; `readOnlyRootFilesystem` kept |
| FR-008 | `SigninGuide` message + web banner; terminal runs `claude` (login flow) in the session PTY |
| FR-009 | `session_env.rs` |
| FR-010 | `crates/micold-e2e/tests/edge/token_absence.rs` |
| FR-011 | i18n keys in `apps/client/src/i18n`, lint enforces |
| FR-012 | `enroll_api.rs` token-to-Edge binding, `edge_registry` second-enrollment refusal |

Test layer per FR: FR-002 and FR-012 refusals (invalid, unmatched, second, kind-mismatched certificate): daemon integration tests with the real link, plus core unit for refusal reasons; FR-005 RBAC (users hold no `edges/status`): `helm template` test; FR-003/FR-004: chart test plus kind e2e; FR-006: integration test (real link, fake MCP server), a test driving `mcp_relay` against the `edge_proxy` endpoint (grant check, relay name, `Mcp-Session-Id`), and kind e2e.

Test layer per SC: SC-001, SC-003, SC-005 kind e2e; SC-002 token_absence e2e; SC-004 kind e2e restart test plus Jest for the banner state; browser parity quickstart §B.
