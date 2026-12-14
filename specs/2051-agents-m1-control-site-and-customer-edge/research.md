# Research: Agents M1

Versions checked 2026-12-11 against crates.io and GitHub releases.

## R1. Kubernetes API client and CRD generation

**Decision**: `kube` 5.3.0 (released 2026-12-05) with `kube-runtime` features (watcher), `k8s-openapi` 0.29.0 (the version `kube` 5.3.0 requires), `schemars` 1 for the CRD schema. The `Edge` type derives `kube::CustomResource`; a unit test renders the CRD and compares it to `deploy/helm/micold/crds/edge.yaml`.
**Why**: the controller needs watch with resync and status-subresource patch; parent FR-001 names a controller in the orchestrator. `Cargo.lock` has no `kube` today (comments in the daemon's `Cargo.toml` mention it, stale), so this is a new dependency, vetted: Apache-2.0, kube-rs is a CNCF sandbox project, release two weeks old.
**Relation to `micold_core::kube`**: that module is the `Cluster` port for daemon pods (its live adapter crate no longer exists); the controller's needs (watch CRs, patch status) are not on that port, so the controller uses `kube` directly behind a small `EdgeStore` trait in `edge_controller.rs` with an in-memory fake for tests. The port is left alone.
**Rejected**: `kubectl` shell-out (no watch, extra binary); hand-written `ureq` client (re-implements auth, watch, reconnect); waiting for #2052 (Edge CRD is this milestone's scope).
**Open check for the first task**: the `kube` TLS feature that keeps rustls on `ring` (workspace rule: no OpenSSL, no C TLS). If 5.3.0 forces `aws-lc-rs`, the task records it and picks the feature set without it.

## R2. MCP server images

**Decision**: Grafana: `grafana/mcp-grafana` v2.7.0, run with `--transport streamable-http --address 0.0.0.0:8000`-style loopback binding in the pod and `--disable-write` by default (value `grafana.allowWrite` removes it). Kubernetes: `containers/kubernetes-mcp-server` v0.2.0 with `--read-only` by default (value `kubernetes.allowWrite`); image registry (`ghcr.io/containers/` or `quay.io/containers/kubernetes_mcp_server`) to be confirmed against the release's published images by the first chart task, which must fail the chart test when the digest does not resolve.
**Why**: both are upstream, maintained, support HTTP transports and a read-only switch. RBAC (FR-003) is the enforced boundary; the flag is defence in depth, so a flag rename cannot grant writes.
**Rejected**: writing our own MCP servers (maintenance, not the product); stdio inside the tunnel client (couples lifecycle, one process per call).
**Note**: Grafana over `sse` drops per-request headers; use `streamable-http`.

## R3. How the edge dials

**Decision**: a new subcommand `micold-daemon edge` in the existing image: enroll via the `enroll.rs` flow (token + CA pin from values/Secret, key generated in the pod's memory-backed volume, not persisted beyond it), then run `orchestrator_link` dial/renew with an announcement carrying capability `edge-mcp` and id = Edge name. The orchestrator routes by the kind recorded at enrollment, never by the announced capability: the enrollment token records `kind=edge` and the issued certificate serial is filed against the Edge (new column/field beside the daemon records of #1729). `link_listener` refuses an edge certificate on the daemon path and a daemon certificate on the edge path; minting an edge token whose name equals an existing daemon id (and the reverse) is refused. The `edge-mcp` capability is informational only.
**Why**: reuses the certificate check (`check_link_certificate`), backoff and renewal (FR-002, SC-005); no new wire protocol or port.
**Rejected**: a new `Kind::Edge` (every exhaustive `Kind` match, config schema and UI gain a variant for no benefit); a separate gRPC tunnel (second protocol, second security review); inbound NodePort on the edge (violates FR-001).
**Enrollment binding (FR-012)**: the operator creates the `Edge` CR; the enrollment token is minted for that Edge name (`enroll_api` takes the name as the daemon id the certificate will carry). A second enrollment for a name that already holds a certificate is refused. First task verifies how #1729 binds a token to a daemon id and extends it only if it does not.

## R4. MCP proxy and naming

**Naming**: the user-facing name stays `edge/<name>/<server>` (spec, Edge CR, docs, UI). A relay upstream name allows only `[A-Za-z0-9._-]` (`UpstreamName::parse`) and the CLI sees `mcp__micold-<upstream>`, so the relay name is `edge-<name>-<server>` and the CLI tool prefix `mcp__micold-edge-<name>-<server>__`. Server names are the fixed set `grafana`, `kubernetes` (no `-`) and `EdgeName` forbids `--`, so the join is unambiguous; `ExposedName` converts both ways.
**Decision**: reuse the streaming MCP relay `crates/micold-daemon/src/mcp_relay.rs` and the upstream entries of `micold_core::mcp::binding` (a session gets a loopback URL `/u/<name>` and a per-task token, replies are streamed, bodies capped at 4 MiB). Each online-or-known edge server is a relay upstream named `edge-<name>-<server>` whose target is a NEW streamable-http endpoint of the orchestrator, `/v1/edge-mcp/<name>/<server>` (`orchestrator/edge_proxy.rs`). Auth: the relay does not forward the session's own token, it sends the stored credential of an `UpstreamGrant`. So the orchestrator mints, per task and per edge server, an `UpstreamGrant` (`UpstreamCredential{name=edge-<n>-<s>, url=<orchestrator URL>/v1/edge-mcp/<n>/<s>, bearer}` plus a random value bound to the task id) and adds it to the task's work order beside the project-mapped grants (extension point in the work-order builder, NEW code). `edge_proxy` verifies the value, learns the task, and checks the task belongs to this control site. The existing `UpstreamHoldings` revoke path removes it at task end. The URL must satisfy `UpstreamUrl::parse` (https, or http for a loopback or cluster-local `.svc`/`.svc.cluster.local` host), so the orchestrator URL given to daemons must be one of those. The daemon therefore needs no daemon-to-orchestrator frame: it calls an HTTP endpoint, as it already does for any upstream. M1 supports sessions on daemons that can reach the orchestrator API (control-site daemons); remote-host daemons are not in scope. The orchestrator endpoint terminates the session's MCP HTTP (including `initialize`, `Mcp-Session-Id`, SSE replies) and relays JSON-RPC over the edge link as `McpFrame`s. On the edge, `edge/upstream.rs` holds one initialised MCP session per server, handles `Mcp-Session-Id` and SSE, and re-initialises after link loss or upstream restart. Frames carry a call id so concurrent calls from several sessions interleave (contracts/edge-mcp-link.md). Names are fixed in M1 by the Edge CR's `spec.servers` list; #2052's `MCPServer` CRD later supplies the same names.
**Rejected**: extending the stateless `POST /mcp` tool server (`mcp/server.rs`: no session header, no stream, cannot front streamable-http upstreams); a daemon-to-orchestrator frame over `virtual_conn` (that path is orchestrator-initiated); static MCP config files per session (spec Assumption: M1 needs none); one HTTP port per edge on the control site (port management, auth per port).
**Risk**: how the session's CLI is given the MCP config (`--mcp-config`, `provider.rs:898`) is existing behaviour; the task extends the generated file, and a test asserts the entry shape.

## R5. SC-002 test (token absence)

**Decision**: kind e2e `token_absence.rs`. A fake issuer (a stand-in for Anthropic's flow only) lets the real `claude`-less CLI stub write a recognisable token (`sk-ant-oat-TEST-<random>`) into `CLAUDE_CONFIG_DIR`; then the test searches every member of the token-absence set: PVC contents (mounted in a scanner pod), `docker save`/image layers of the running images, edge pod filesystems and `/proc/*/environ` (except the CLI's), pod logs, a Postgres dump, orchestrator data dir and stored terminal scrollback. The one allowed hit is the Memory volume; the test also asserts it IS there (so the search cannot pass vacuously), and that after `kubectl delete pod` the volume is empty.
**Constitution I note**: the CLI stub is a fake of the real CLI, which the constitution says must not hide absence of the real component; the gate is the real storage and logging path, and a second test (nightly or opt-in, `CLAUDE_BIN` present) runs the same search with the real `claude --version` binary present to prove the CLI honours `CLAUDE_CONFIG_DIR`. Recorded so reviewers see the limit.
**Rejected**: only grepping logs (misses disk); using the real Anthropic sign-in in CI (needs a human).

## R6. Controller and edge gating

**Decision**: the controller starts only when the orchestrator runs in-cluster with `--edge-controller` (the chart sets it) and its ServiceAccount token exists; otherwise it logs once and does nothing. Local and process modes never touch it (Principle IV). No leader election in M1: one replica; #2052 adds it with the rest of the controller RBAC.
**Status rules**: online when `edge_registry` holds a live link; reason strings from a closed enum (`NeverConnected`, `LinkClosed`, `CertificateExpired`, `CertificateNotEnrolled`, `DuplicateName`); `lastSeen` updated at most every 15 s to bound API writes. Only the orchestrator's ServiceAccount has `patch edges/status`.

## R7. Memory-backed credential volume and sign-in guide

**Decision**: Memory `emptyDir` mounted at the daemon's `CLAUDE_CONFIG_DIR` (default `~/.claude` of the control-site daemon; value `credentials.path`), `sizeLimit: 16Mi`. Terminal scrollback persistence for the sign-in session is disabled by the guided flow: the orchestrator marks the guided terminal `transient` so its output is not stored (the token-absence set includes stored scrollback); the interactive login prints an OAuth URL and takes a pasted code, not a long-lived token (no `setup-token`, spec clarification). Detection of "no credential": the existing daemon sign-in check (`micold-doctor` logic "signed in" per provider) exposed as a `SigninGuide` message to the web client.
**Rejected**: tmpfs through `/dev/shm` hacks; encrypting a PVC (token still on disk, fails SC-002).
**Risk**: Claude Code may write the credential outside `CLAUDE_CONFIG_DIR` (home `.claude.json`). The kind test fails if the token appears anywhere but the volume, and the first task confirms the paths with the real binary.

## R8. Daemon env defaults

**Decision**: `session_env::build` gains a first layer `CLI_TRAFFIC_DEFAULTS = [(CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC,"1"),(DISABLE_FEEDBACK_COMMAND,"1")]`, below the allowlist: an allowlisted name present in the daemon's inherited environment overrides it (the operator's explicit setting, spec US4 scenario 2); the names are not reserved. All spawns already go through `build` (`supervisor.rs:529`); a test greps no spawn bypasses it.
**Rejected**: a new config table (the allowlist is the existing operator override path).

## R9. Chart conventions

**Decision**: `deploy/helm/micold-edge` mirrors `deploy/helm/micold`: `values.schema.json`, `ci/*.yaml` scenarios, `helm template` tests under `scripts/tests/`, kubeconform in the existing tool installer. Required values fail with `required` (empty enrollment secret fails the install). NetworkPolicy default-deny ingress is included. Cluster-wide Kubernetes scope renders a `ClusterRole` with `get,list,watch` only, behind `kubernetes.clusterWide=true`.
**Rejected**: Helm hooks for enrollment (partial release on failure).

## M1 outcomes (R1, R2, R3 checks)

- **R1 (ring-only TLS)**: `kube` 5.3.0 with `default-features = false` and features `client, rustls-tls, ring, runtime, derive` plus `k8s-openapi` 0.29.0 (`v1_36`). `cargo tree -p micold-daemon -i aws-lc-rs` and `-i openssl-sys` print nothing, so no C TLS enters the workspace. The CRD is generated from `micold_core::edge::crd::crd()` (schemars, no `kube::CustomResource` derive in core) and committed as `deploy/helm/micold/crds/edge.yaml` (JSON, which is YAML); `committed_crd_matches_the_generated_one` fails on drift.
- **R2 (images)**: Kubernetes server `quay.io/containers/kubernetes_mcp_server` v0.2.0; Grafana `grafana/mcp-grafana` tag `2.7.0`. Digest resolution check stays with the chart test.
- **R3 (token binding, no migration)**: "kind = edge" is "an `Edge` CR of that name exists". The orchestrator mirrors the CR names into `EdgeRegistry::set_known`; no database column. A token bound by `CreateToken{bound_daemon_id}` to the Edge name already limits who can enroll that id (#1729). A clash (an unbound token enrolled as an Edge name) is refused at the link: a known edge that does not announce `edge-mcp` gets `KindMismatch`, an `edge-mcp` announcement without an `Edge` gets `CertificateNotEnrolled`, a second link of an edge gets `DuplicateName`. The `edge-mcp` capability is therefore checked, not informational.
- **Known gaps (follow-ups)**: the chart keeps the enrolled key in a memory `emptyDir`, so a re-created pod cannot re-enroll with a spent token; the controller polls `list` every 5 s and on registry change instead of a kube watch.
