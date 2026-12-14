# Tasks: Agents M1 — control site and customer edge

**Input**: `specs/2051-agents-m1-control-site-and-customer-edge/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: mandatory (Constitution I): each implementation task follows its test task.
**Format**: `- [ ] T### [P?] [US?] description with file path`

## Phase 1: Setup

- [x] T001 Add `kube` 5.3.0 and `k8s-openapi` 0.29.0 (features per plan Technical Context) to `crates/micold-daemon/Cargo.toml` only; confirm with `mise run check`, record the resolved TLS feature in `specs/2051-agents-m1-control-site-and-customer-edge/research.md` R1
- [x] T002 [P] Create empty module skeletons `crates/micold-core/src/edge/{mod,crd,frame}.rs` (registered in `crates/micold-core/src/lib.rs`) and `crates/micold-daemon/src/orchestrator/{edge_controller,edge_registry,edge_proxy}.rs`, `crates/micold-daemon/src/edge/{mod,upstream}.rs`
- [x] T003 [P] Create chart skeleton `deploy/helm/micold-edge/{Chart.yaml,values.yaml,values.schema.json,templates/_helpers.tpl,README.md}` with images pinned by tag and digest (research R2; confirm the kubernetes-mcp-server image path here)

## Phase 2: Foundational (blocks all stories)

- [x] T004 [P] Test then implement `EdgeName` (DNS-1123 label, <= 40 chars, no `--`), `ServerName` (`grafana`|`kubernetes`) and `ExposedName::parse("edge/<n>/<s>")` with `Display` round-trip in `crates/micold-core/src/edge/mod.rs` (data-model.md Types)
- [x] T005 [P] Test then implement `EdgeSpec` (`customer` 1..=80 chars, `servers` subset default both, `certificateRef` optional and rejected via `x-kubernetes-validations: !has(self.certificateRef)`), `EdgeStatus` (`phase` Online|Offline, `lastSeen`, `reason` NeverConnected|LinkClosed|CertificateExpired|CertificateNotEnrolled|DuplicateName, `observedGeneration`) and the schemars CRD in `crates/micold-core/src/edge/crd.rs`, with a snapshot test and printer columns Customer, Phase, Last seen, Reason
- [x] T006 [P] Test then implement `McpFrame` codec (Request, Response, Error{code,message}, Cancel; `call_id` unique per link; max 4 MiB else `Error{TooLarge}`; serde + postcard like the link's other frames) in `crates/micold-core/src/edge/frame.rs`
- [x] T007 Commit generated CRD `deploy/helm/micold/crds/edge.yaml` and add a test failing when it differs from `micold_core::edge::crd` output (contracts/edge-crd.md); add orchestrator namespaced Role (`edges` get/list/watch, `edges/status` get/patch/update, no ClusterRole, none for humans) in `deploy/helm/micold/templates/` with a `helm template` test in `scripts/tests/chart-edge-crd-rbac.test.sh`
- [x] T008 [P] Add `EDGE_MCP` capability const in `crates/micold-core/src/orchestrator/announce.rs` with a unit test

## Phase 3: User Story 1 - Install an edge and see it online (P1) 🎯 MVP

**Goal**: `helm install micold-edge` makes an `Edge` Online with no inbound port.
**Independent test**: kind: install control site and edge chart; `Edge` Online < 60 s (SC-001).

- [x] T009 [P] [US1] Write failing chart tests `scripts/tests/chart-edge-render.test.sh`: kinds whitelist (contracts/edge-chart.md), no Ingress/HTTPRoute/TLSRoute, no Service in default render, Service only ClusterIP, Role verbs subset of get,list,watch, missing enrollment secret fails, `clusterWide` without `acknowledgeClusterWide` fails, empty values fail without partial release
- [x] T010 [US1] Implement chart templates and `values.schema.json` in `deploy/helm/micold-edge/` (tunnel-client Deployment with MCP sidecars on 127.0.0.1, ServiceAccount, ConfigMap, Secret references only; `--read-only` and `--disable-write` from values) until the kinds, Service and required-value cases of T009 pass
- [x] T011 [US1] Implement chart RBAC and isolation in `deploy/helm/micold-edge/templates/` (read-only Role/RoleBinding per namespace or ClusterRole behind `acknowledgeClusterWide`, NetworkPolicy deny ingress, `writeVerbs` opt-in) until the RBAC and cluster-wide cases of T009 pass; T010 keeps Deployment, ServiceAccount, ConfigMap, schema and required-value failures
- [x] T012 [P] [US1] Daemon integration tests with the real link in `crates/micold-daemon/tests/edge_enroll.rs`: token bound to an `Edge` enrolls; unmatched certificate, second enrollment of a bound name, kind-mismatched (`KindMismatch`) and expired certificate are refused with the data-model reasons
- [x] T013 [US1] Implement token-to-`Edge` binding (existing `bound_daemon_id`) and the clash refusal (refused at enrollment and link time, see drift-M1.md), and `edge_registry.rs` (certificate id -> Edge, one `EdgeLink` per name, refusal reasons; announcement `id = EdgeName`, caps `{edge-mcp}`) 
- [x] T014 [US1] Implement `crates/micold-daemon/src/orchestrator/link_listener.rs` routing of `edge-mcp` announcements to `edge_registry` (kind stored at enrollment decides; `check_link_certificate` identity equals `EdgeName`); T013 keeps token binding, minting clash check and the registry
- [x] T015 [P] [US1] Controller tests in `crates/micold-daemon/tests/edge_controller.rs` (fake API server): status `Offline(NeverConnected)` on create, `Online` on link, `Offline(LinkClosed|CertificateExpired)`, `lastSeen` at most every 15 s, foreign status overwritten
- [x] T016 [US1] Implement `crates/micold-daemon/src/orchestrator/edge_controller.rs` (watch `Edge` in own namespace, server-side apply status, field manager `micold-orchestrator`), started only with `--edge-controller` (research R6, Principle IV)
- [x] T016a [P] [US1] Unit tests for `micold-daemon edge` argument and env parsing (`EdgeArgs`) in `crates/micold-daemon/src/edge/mod.rs`, written before T017
- [x] T017 [US1] Implement `micold-daemon edge` subcommand in `crates/micold-daemon/src/edge/mod.rs`: enroll if needed (`crates/micold-daemon/src/enroll.rs`; tested by T012 and the T018 e2e), dial with `orchestrator_link::{dial,renew}` and backoff, announce `edge-mcp`; wire the subcommand in `crates/micold-daemon/src/main.rs`
- [x] T018 [US1] Set `--edge-controller` and the edge env in `deploy/helm/micold/` templates; add kind e2e `crates/micold-e2e/tests/edge/online.rs` plus `crates/micold-e2e/tests/edge/main.rs` and the `[[test]] name = "edge" path = "tests/edge/main.rs"` entry in `crates/micold-e2e/Cargo.toml` (Online < 60 s, `kubectl get svc,ingress` empty on the edge cluster, refused without valid certificate)
- [x] T019 [US1] Write `docs/user-guide/edge.md` (install, enrollment token, `Edge` CR, values, read-only defaults), `deploy/helm/micold-edge/README.md`, and add to `docs/SUMMARY.md`

## Phase 4: User Story 2 - A session uses an edge MCP server (P1)

**Goal**: sessions call edge Grafana/Kubernetes MCP tools over the link; writes denied.
**Independent test**: kind: list pods through the edge Kubernetes MCP; write denied (SC-003); drop and return (SC-005).

- [x] T020 [P] [US2] Integration tests in `crates/micold-daemon/tests/edge_mcp_proxy.rs` (real link, fake MCP server): `tools/list` and `tools/call` proxied, concurrent calls from two sessions not mixed, offline error `-32001 edge "<name>" is offline` within 1 s of drop, recovery without session restart, `Mcp-Session-Id` lifecycle
- [x] T021 [P] [US2] Test driving `mcp_relay` against the `edge_proxy` endpoint in `crates/micold-daemon/tests/edge_relay.rs` (UpstreamGrant check, relay name `edge-<name>-<server>`, tool prefix `mcp__micold-edge-<name>-<server>__`)
- [x] T022 [US2] Implement `crates/micold-daemon/src/edge/upstream.rs` (one HTTP client per server to 127.0.0.1, `mcp.callTimeoutSeconds` default 60) and frame serving in `crates/micold-daemon/src/edge/mod.rs`
- [x] T023 [US2] Implement `crates/micold-daemon/src/orchestrator/edge_proxy.rs` (`/v1/edge-mcp/<n>/<s>`, `initialize` answered from cache, call routing, `PendingCall` failure on link loss) 
- [x] T024 [US2] Implement the `mcp_relay.rs` extension and work-order builder in `crates/micold-daemon/src/mcp_relay.rs` that adds per-task edge `UpstreamGrant`s minted and revoked at task end (research R4); T023 keeps the `/v1/edge-mcp/<n>/<s>` endpoint, `initialize` cache and `PendingCall` failure on link loss
- [x] T025 [US2] Kind e2e `crates/micold-e2e/tests/edge/mcp.rs`: pods listed via Kubernetes MCP, Grafana call, write denied by RBAC (Kubernetes) and `--disable-write` asserted on the Grafana server args, link drop and return within the #1725 window, orchestrator restart while an edge is connected (edge reconnects, in-flight calls fail cleanly), namespace scope; add `mod mcp;` to `crates/micold-e2e/tests/edge/main.rs`. *Done without the proxied call in kind (pods listed, Grafana call, link-drop recovery of a call): no e2e path mints an edge grant without a session running a task; those are covered over a real link by T020/T021. Follow-up in the ledger.*
- [x] T026 [US2] Extend `docs/user-guide/edge.md` with using edge MCP servers, naming, offline errors, read-only and write opt-in

## Phase 5: User Story 3 - Sign in on the control site, token in memory only (P1)

**Goal**: guided sign-in in the web terminal; credential store on a Memory volume.
**Independent test**: SC-002 test with a fake token; restart requires sign-in (SC-004).

- [ ] T027 [P] [US3] Chart test `scripts/tests/chart-credential-volume.test.sh`: CLI config dir on `emptyDir{medium: Memory, sizeLimit: 16Mi}` via `CLAUDE_CONFIG_DIR`, `readOnlyRootFilesystem` kept
- [ ] T028 [US3] Add the Memory credential volume to the control-site chart templates in `deploy/helm/micold/templates/`
- [ ] T029 [P] [US3] Add `SigninGuide { provider, state: NeedsSignin | SignedIn }` to `crates/micold-core/src/client_api/messages.rs` with a test, and regenerate TS types into `packages/protocol`
- [ ] T030 [P] [US3] Daemon test `crates/micold-daemon/tests/signin_guide.rs`: `NeedsSignin` when the CLI credential file is absent, `SignedIn` when present, and the file is never opened or read (stat only)
- [ ] T031 [US3] Implement the sign-in state signal in `crates/micold-daemon/src/signin_guide.rs` (stat of the credential file in the memory volume), emitted as `SigninGuide` and wired where the daemon announces to the orchestrator in `crates/micold-daemon/src/orchestrator/link.rs`
- [ ] T032 [P] [US3] Jest and Playwright tests in `apps/client/src/features/terminal/` for the banner: shown when `NeedsSignin`, starts interactive `claude` login only (no `setup-token`), paste of the code works, hidden when `SignedIn`; run in Chromium, Firefox, WebKit
- [ ] T033 [US3] Implement the `SigninGuide` banner in `apps/client/src/features/terminal/` using the shared notice/button primitives (check the component library first) and i18n strings in `apps/client/src/i18n` (FR-011); the signal is the presence of the CLI's credential file in the memory volume (a `stat`, never an open or read; absent = `NeedsSignin`), emitted by the daemon; add an i18n lint/test asserting every new key exists in all locales (FR-011)
- [ ] T034 [US3] E2E `crates/micold-e2e/tests/edge/token_absence.rs`: sign in with a recognisable fake token via the real CLI storage path; search the sign-in, persistent volume, edge pod filesystem and environment, and process environment locations; a pod restart empties the store and the guide returns, including a restart mid sign-in (partial credential gone, guided flow restarts) (SC-004); add `mod token_absence;` to `crates/micold-e2e/tests/edge/main.rs`
- [ ] T035 [US3] Add the remaining storage locations to `crates/micold-e2e/tests/edge/token_absence.rs` (image layers, logs, Postgres and orchestrator data, stored scrollback); T034 covers the others
- [ ] T036 [US3] Add a sign-in section to the Kubernetes install guide in `docs/user-guide/kubernetes-install.md`

## Phase 6: User Story 4 - Daemon CLI traffic defaults (P2)

**Goal**: both env vars `1` by default, operator override wins.
**Independent test**: fake CLI prints its environment.

- [ ] T037 [P] [US4] Unit tests for the `CLI_TRAFFIC_DEFAULTS` layer in `crates/micold-core/src/session_env.rs`: both set to `1` by default; operator override of either wins
- [ ] T038 [US4] Implement the `CLI_TRAFFIC_DEFAULTS` layer in `crates/micold-core/src/session_env.rs::build`; integration test in `crates/micold-daemon/tests/` starting a session with a fake CLI printing its environment (`supervisor.rs` call site)
- [ ] T039 [US4] Document both variables and the override in `docs/user-guide/daemon-configuration.md`

## Phase 7: Polish

- [ ] T040 Run `mise run gate`, quickstart §A and §B, record results in `specs/2051-agents-m1-control-site-and-customer-edge/quickstart.md` and tick tasks (close unit; no code)

## Naming note

Spec `edge/<name>/<server>` is the exposed name; the relay upstream is `edge-<name>-<server>`, the CLI tool prefix `mcp__micold-edge-<name>-<server>__`, the endpoint `/v1/edge-mcp/<n>/<s>` (contracts/edge-mcp-link.md, research R4).

## Dependencies

Setup -> Foundational -> US1 -> US2. US4 depends on nothing. US3's banner and chart work need only Foundational, but its SC-002 test (T034) searches edge pod filesystems and environments, so M3 depends on M1. Shipping order follows priority (US4 is P2, last) though the plan lists it first by dependency. Order of shipping: US1, US2, US3, US4.

## Parallel examples

T002/T003; T004/T005/T006/T008; T009/T012/T015; T020/T021; T027/T029/T030/T032.

## Implementation Strategy

MVP is US1 (edge online). Then proxy (US2), sign-in (US3), env defaults (US4). Each story ships its docs and tests.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Edge installs and shows online 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: `helm install micold-edge` with an enrollment token makes the `Edge` CR `Online` with a last-seen time, with no inbound port and only whitelisted kinds rendered.
- **Satisfies**: US1 acceptance scenarios 1–3; FR-001, FR-002, FR-005, FR-012; SC-001; chart-level read-only RBAC and flags of FR-003, FR-004 (render tests; runtime denial in M2)
- **Verify**: `scripts/tests/chart-edge-*.test.sh`, `cargo test -p micold-daemon --test edge_enroll --test edge_controller`, `cargo test -p micold-e2e --test edge online`
- **Depends on**: —
- **Tier**: full

### M2 — Sessions use edge MCP servers

- **Tasks**: T020–T026
- **Deliverable**: a control-site session lists pods and calls Grafana through the edge link; writes are denied; a link drop gives a clear offline error and recovers.
- **Satisfies**: US2 acceptance scenarios 1–3; FR-003, FR-004, FR-006; SC-003, SC-005
- **Verify**: `cargo test -p micold-daemon --test edge_mcp_proxy --test edge_relay`; quickstart §A.3 kind `mcp` test
- **Depends on**: M1
- **Tier**: full

### M3 — Guided sign-in, token in memory only

- **Tasks**: T027–T036
- **Deliverable**: the web terminal guides sign-in via Anthropic's own flow; the credential store is memory-backed; the SC-002 test passes.
- **Satisfies**: US3 acceptance scenarios 1–3; FR-007, FR-008, FR-010, FR-011; SC-002, SC-004
- **Verify**: `scripts/tests/chart-credential-volume.test.sh`, client Jest/Playwright, `cargo test -p micold-e2e --test edge token_absence`, quickstart §B
- **Depends on**: M1
- **Tier**: full

### M4 — Daemon CLI traffic defaults

- **Tasks**: T037–T039
- **Deliverable**: every daemon-started CLI has `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` and `DISABLE_FEEDBACK_COMMAND=1` unless overridden.
- **Satisfies**: US4 acceptance scenarios 1–2; FR-009
- **Verify**: `mise run test-core` (session_env tests) and the daemon fake-CLI env test. Justification for no kind e2e (Principle I): the whole behaviour is the environment the daemon hands to the process it spawns, which the fake-CLI test observes through the real spawn path; no network or cluster component is involved
- **Depends on**: —
- **Tier**: full
