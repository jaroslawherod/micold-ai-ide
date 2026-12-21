# Research: Kubernetes deployment of the orchestrator (#1740)

Each decision lists what was rejected. "Verify" marks a fact the plan relies on that the first task
of its milestone must confirm in code before building on it.

## R1. Image build and signing in `release.yml`

**Decision.** Two new job pairs beside the existing `image` / `image-manifest` pair (which builds the
sandbox image): `orchestrator-image` and `web-image`, each a matrix over `amd64` (ubuntu-latest) and
`arm64` (ubuntu-24.04-arm), pushing `ghcr.io/<owner>/micold-orchestrator:<version>-<arch>` (Dockerfile
`Dockerfile.orchestrator`, last stage, the distroless one) and `micold-web` (`Dockerfile.web`). A
single `chart-images-manifest` job composes `:<version>` with `docker buildx imagetools create`, then
signs each index by digest with `cosign sign --yes` (keyless: `id-token: write`, the workflow's OIDC
identity). `publish` gains the new manifest job in `needs`, so a failed build or signature leaves the
release a draft (FR-001, US1-4). The orchestrator image is smoke-run before push with the check
`scripts/chart-check.sh --image` already does (UID 65532, read-only root).

**Rejected.** QEMU cross-build on one runner: the existing sandbox image uses native runners and the
Rust build under QEMU is an order of magnitude slower. Key-based cosign: needs a secret to rotate;
keyless matches the spec's assumption. Signing per-arch images instead of the index: `cosign verify`
on the version tag would then fail.

**Verify.** `crates/micold-core/tests/release_publishes_complete_sets.rs` pins the set of jobs that
run `gh release upload`; the new jobs upload no asset, so the test stays valid, but run it.

## R2. Keeping `appVersion` equal to the release version

**Decision.** `release-please-config.json` gets `extra-files` with the generic updater on
`deploy/helm/micold/Chart.yaml`, `appVersion` annotated `# x-release-please-version`. The release PR
then changes `appVersion`, and the tag (and so the images) is cut from that commit. The chart's own
`version` is bumped by hand (unchanged rule). A shell test (`scripts/tests/chart-conformance.test.sh`
extended) fails when `appVersion` differs from `.release-please-manifest.json`'s version.

**Rejected.** Rewriting `appVersion` with `sed` in the workflow: the tagged commit would not hold it,
and `helm package` from the tag would disagree with the images. A second release component for the
chart: two version lines for one deployable.

## R3. Link listener: where TLS ends, and the files it needs

**Decision.** The orchestrator terminates link mTLS itself (D2). The chart renders
`[link_listener]` into the ConfigMap when `link.enabled`: `listen = "0.0.0.0:8443"`,
`cert_file`/`key_file` under `/etc/micold/link-tls/` (a Secret with `tls.crt` and `tls.key`, either the
cert-manager `Certificate`'s output or one the operator made), `client_ca_file =
"/var/lib/micold/ca/ca.crt"`. Exposure is a Service (`LoadBalancer` default type) or a `TLSRoute` in
Passthrough mode; never a gateway that terminates TLS, which would drop the daemon's client
certificate.

**Fact (confirmed in code).** `LinkListener::bind` loads its files eagerly (`link_listener.rs`: "the
files must load now, so a bad one fails the start"), while `EnrollListener::bind` only binds the
socket and the CA is created later in `start`. A first start with a generated CA would therefore fail,
so `link.enabled` requires `orchestrator.ca.secret` (schema rule).

**Link certificate must chain to the orchestrator CA.** An enrolled daemon trusts only the CA from
its enrollment reply (`orchestrator_link/tls.rs`: roots read from `ca_file`; server name is the
link URL host). So `link.tls.secret` MUST hold a certificate signed by the orchestrator CA, and
`certManager.link` uses a cert-manager `Issuer` of kind CA rendered by the chart over
`orchestrator.ca.secret` (keys mapped `ca.crt`->`tls.crt`, `ca.key`->`tls.key` in a derived Secret
the chart does not create: the operator supplies a second Secret named by `certManager.link.caSecret` in the
`kubernetes.io/tls` layout; it must hold the same CA as `orchestrator.ca.secret`, which the M5 link
handshake check catches if it does not). The `Certificate` `dnsNames` carry
both `link.host` (if set) and the in-cluster `<fullname>-orchestrator-link.<namespace>.svc`. The
kind suite checks that an in-cluster daemon completes the link handshake (M5). **Renewal.** `LinkListener` reads the certificate and key files once at bind (`link_listener.rs`), so
a cert-manager renewal does not reach a running pod. The link `Certificate` gets a long
`duration` (default 8760h) and `renewBefore` (720h), and the pod picks the renewed Secret up on a
restart: `orchestrator.podAnnotations` lets the operator add a reloader annotation, and the install
guide documents a `kubectl rollout restart` before `renewBefore`. Rejected: reloading in Rust (a
`ResolvesServerCert` that re-reads the files) is a Rust change outside this feature's scope; a
checksum annotation, because the chart does not own the issued Secret's content. A passthrough
`TLSRoute` is why this works from outside too: the daemon still sees the orchestrator-CA certificate.

**Rejected.** `link.tls.mode=terminate-at-gateway`: loses client-certificate authentication. A
sidecar proxy: a second process in a hardened pod for nothing the orchestrator cannot do.

## R4. CA key as a file from a Secret (FR-008)

**Fact.** The orchestrator keeps its CA at `<data_dir>/ca/` (`ca.key` 0600, `ca.crt`, and the
enrollment `server.crt`/`server.key` it rewrites as they age), the directory 0700, created by
`owner_only::ensure_dir` (`ca_files.rs`). A Secret volume mounted over `ca/` is read-only, so the
orchestrator could not reissue `server.crt`.

**Decision.** `orchestrator.ca.secret` (keys `ca.key`, `ca.crt`) is mounted at `/etc/micold/ca-seed`
read-only into an init container `ca-seed` that runs as 65532 and copies both files into
`/var/lib/micold/ca` with modes 0600/0644 and the directory 0700, always overwriting, and deletes `server.crt`/`server.key`
(`load_or_create` keeps an in-date server certificate without checking its issuer, so after a CA
rotation the old one would be served until it aged out). The Secret is the source of truth; rotating
it and rolling out replaces the CA, with the consequences `docs/user-guide/orchestrator-ca.md`
already states. The copy lands on the data volume, so the key exists outside the Secret; the backup
docs (R13) say so and FR-008 is amended (ledger D6). A render test asserts the delete. The init container reuses the digest-pinned
busybox the chart already pins for `testing.corruptRegistry` (distroless has no shell). With no
`ca.secret` the orchestrator generates the CA as today, which needs the data directory to persist:
the template rejects `orchestrator.enroll.enabled` without either `ca.secret` or a persistent data
volume (`state.persistence.enabled`), and `link.enabled` without `ca.secret` (R3). This is how FR-027R's "no volume" holds for postgres mode:
the registry is in the database, the CA in a Secret.

**Rejected.** Mounting the Secret straight onto `ca/` (read-only, breaks reissue). Teaching the
orchestrator a `ca_dir` setting and a separate writable server-cert dir: a Rust change for a chart
problem, and it widens the surface of `orchestrator-ca.md`. Storing the CA in PostgreSQL: the code
comment forbids it (a database backup must never hold the key).

## R5. Signing keys, OAuth secrets, bootstrap code (FR-008)

**Decision.** OAuth client secrets and the bootstrap code already ride on `orchestrator.auth.secret`
(mounted 0400 at `/etc/micold/auth`; `client_secret_file` and `bootstrap_code_file` point there). The
signing key set adds `orchestrator.signingKey.secret` (key `signing-key.pem`) mounted at
`/etc/micold/signing`, and the chart renders `signing_key_file = "/etc/micold/signing/signing-key.pem"`
in `[auth]` (config field `signing_key_file` exists in `config.rs`). Without it the orchestrator
generates a key under the data directory, as today. The ConfigMap renders `[auth]` also when only the
signing key is set (`micold.orchestratorConfig` helper extended). `signing_key_file` is rendered
before `orchestrator.auth.config`, as `bootstrap_code_file` is, because that value holds
`[auth.providers.*]` subtables and anything after it would land in the last one; `[link_listener]` is
a separate top-level table. Render tests cover both. A pre-created bootstrap Secret is
the existing `auth.secret` with `bootstrapCodeFile` set; the plan adds no new value for it, only docs
and a schema rule that `bootstrapCodeFile` under `/etc/micold/auth/` requires `auth.secret`.

**Rejected.** Secret values in `values.yaml`: forbidden by FR-009. Environment variables from
Secrets: the config reads files and an env var shows in `kubectl exec ... env` (SC-004).

## R6. Services and ports

**Decision.** Existing Service `<fullname>-orchestrator` (ops 9090) is unchanged. New:

| Service | Port -> target | Renders when | Type |
|---|---|---|---|
| `<fullname>-orchestrator-link` | 8443 -> `link` (container 8443) | `link.enabled` | `LoadBalancer`, settable; annotations, `loadBalancerClass`, `externalTrafficPolicy` |
| `<fullname>-orchestrator-api` | 8080 -> `orchestrator.api.port` (8730) | API enabled, `bindAll`, an auth provider (FR-016) | `ClusterIP` |
| `<fullname>-orchestrator-enroll` | 8444 -> `enroll` (container 8444) | `orchestrator.enroll.enabled` | `ClusterIP`, settable |

The container gains named ports `api`, `link`, `enroll`. The link Service renders only with
`link.enabled` (default false): a default `LoadBalancer` fronting a port with no listener would cost
a cloud address and expose nothing, and Principle IV makes network exposure opt-in. The spec text
that said "by default" is corrected to "type defaults to `LoadBalancer`" (ledger D5).

**Rejected.** Reusing the ops Service for API: the ops port must be in no route and no Service that a
route can name. Changing `orchestrator.api.port` to 8080: D1.

## R7. Enrollment listener: port, Service, in-cluster reach (spec clarify note, FR-012)

**Fact.** `--enroll-listen` is a separate HTTPS listener (`enroll_http.rs`, `POST /v1/enroll`, server
certificate issued by the orchestrator CA, no client cert); with an unspecified bind address it needs
`--public-url` whose host the server certificate carries (`config.rs`).

**Decision.** Port 8444 (8443 is the link). Flags `--enroll-listen=0.0.0.0:8444` and
`--public-url=https://<value>` rendered when `orchestrator.enroll.enabled`. The default public URL is
the in-cluster name `https://<fullname>-orchestrator-enroll.<namespace>.svc:8444`, so an in-cluster
daemon enrolls through the `-enroll` ClusterIP Service with no external address (FR-012). The
certificate names one host, so an operator who enrolls daemons from outside sets
`orchestrator.enroll.publicUrl` and exposes the enroll Service (`orchestrator.enroll.service.type`);
docs say the in-cluster example then uses that URL too. The token Secret is mounted into the daemon
pod and read with `micold-daemon enroll --token-file` (existing command, `main.rs`). The command also
needs `--ca-file` or `--ca-sha256` (`enroll.rs`): the example passes `--ca-sha256` from a ConfigMap
value the operator sets (`daemonExample.caSha256`), or a projected volume with only the `ca.crt` item.
The example never mounts `ca.key` (`orchestrator.ca.secret` holds it); an M6 render test greps the
example for `ca.key`.

**Fact (confirmed in code).** `Endpoints` has only `url` and `enroll_url`; there is no link URL in the
enrollment reply. The daemon's `config_snippet` (`micold-daemon/src/enroll.rs`) writes
`[orchestrator] url = <origin of --enroll-url>`, which for the in-cluster example would be the
enrollment listener (8444), not the link. So the daemon example sets `[orchestrator] url =
https://<fullname>-orchestrator-link.<ns>.svc:8443` itself and takes only the ca/cert/key paths from
the enrollment output. If this proves too awkward, M2 adds a test-first `--link-url` flag to
`micold-daemon enroll`; the default plan does not.

**Rejected.** Serving enrollment on the link port (different TLS client-auth mode, a Rust change).
Routing enrollment through the gateway: the daemon pins the orchestrator CA's fingerprint, and a
gateway-terminated certificate is another CA.

## R8. HTTPRoute, Ingress, TLSRoute, Certificate

**Decision.** `gateway.enabled`: `HTTPRoute` (`gateway.networking.k8s.io/v1`) with `parentRefs`
(values: `gateway.parentRefs`), `hostnames: [host]`; rules: `/api/` and `/auth/` (the sign-in
callback) -> API Service 8080, `/` -> web Service. Timeout rules: none set, so the gateway's default
applies; docs and the e2e check name that Envoy Gateway's default stream idle timeout is raised by a
`BackendTrafficPolicy` shipped as an optional template (`gateway.backendTrafficPolicy`, Envoy
Gateway CRD) for `/api/ws`. `ingress.enabled`: `networking.k8s.io/v1` `Ingress` with the same paths,
`ingressClassName`, annotations and TLS secret; WebSocket upgrade works on ingress-nginx by default,
and annotations are values. `link.tlsRoute.enabled`: `TLSRoute` (`gateway.networking.k8s.io/v1alpha2`
until v1 is standard in the supported Gateway API; the apiVersion is a value defaulting to
`v1alpha2`), a listener in `tlsRoute.parentRefs` in Passthrough mode, `hostnames: [link.host]`, backend
the link Service. Two `Certificate` templates, both optional: `certManager.gateway` (host name
certificate for the gateway or ingress, its Secret named in the route's TLS) and
`certManager.link` (the link server certificate and key, Secret mounted by R3). The web Service is
required for the `/` rule (schema: `web.enabled`).

The ops port appears in no route, no Ingress and no `TLSRoute`; a render test asserts the string `9090`
and the ops Service name appear in none.

**Rejected.** One `Certificate` for both: the link certificate is a server certificate signed by the
orchestrator CA, with a different DNS name; a gateway certificate must not be reused for a mutual-TLS server. A route rule for
`/metrics`: ops is separate by design (FR-029R of #1722).

**Verify (first task of M3).** The orchestrator's public paths: `/api/ws` and `/auth/*` on the API
listener (`ws.rs`, `signin`); any other path the web client calls on the API origin, found by reading
the web client's API base usage.

## R9. NetworkPolicy

**Decision.** Rendered when `networkPolicy.enabled`, one policy for the orchestrator pod and one for
the web pod (`default-deny` within the selected pods, since a selected pod with `policyTypes` set is
deny-by-default).

Orchestrator egress: DNS (UDP/TCP 53 to pods labelled `k8s-app=kube-dns` in `kube-system`, values
`networkPolicy.dns.namespaceSelector`/`podSelector`); the database: the chart's Postgres pod or the
CNPG cluster pods by label (port 5432), or, with `database.existingSecret`, `networkPolicy.database`
(`cidr` or `podSelector`, `port`) which the operator fills (a Secret URL cannot be parsed by Helm);
port 443 to `0.0.0.0/0` except `networkPolicy.clusterCIDRs` (values, default the three private ranges
`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, which covers most pod and service CIDRs; docs say to
set the real ones). Ingress to the orchestrator: API port from `networkPolicy.gateway.namespaceSelector`,
link and enroll ports from anywhere, ops port from `networkPolicy.monitoring.namespaceSelector` (kubelet
probes originate on the node and are allowed by the CNIs the chart supports; docs say so).
Web: port 8080 from the gateway namespace only.

**Test strategy.** Render tests in the gate (selectors, ports, the ops port's single source). Enforcement
on a real CNI: kind's default CNI does not enforce (the spec's assumption), so a separate
`deploy/kind/policy.yaml` cluster config (`disableDefaultCNI: true`, pinned Calico manifest) runs the
policy suite (US4-1, US4-2: a probe pod reaches the database, DNS and an external 443 address
stand-in and nothing else) in one CI step. The Envoy/CNPG e2e of US5 keeps the default CNI.

**Rejected.** Cilium's L7/FQDN policies: not portable NetworkPolicy. A policy that lists the database
by Secret parsing: not possible in Helm. Enforcement tests only by render: the spec asks for observed
behaviour.

## R10. ServiceMonitor and CloudNativePG

**Decision.** `serviceMonitor.enabled`: `monitoring.coreos.com/v1` `ServiceMonitor` selecting the ops
Service, endpoint `ops`, path `/metrics`, interval a value; guarded by
`.Capabilities.APIVersions.Has "monitoring.coreos.com/v1"` with `fail` ("serviceMonitor.enabled needs
the Prometheus Operator CRD monitoring.coreos.com/v1") (US4-4). `cloudnativepg.enabled`: a
`postgresql.cnpg.io/v1` `Cluster` (instances value, storage size, class), guarded by the same
capability check; `micold.databaseSecret` resolves to the Secret CNPG generates for the app user
(`<cluster>-app`), whose key `uri` the orchestrator's database file needs as `url`: the chart
projects it (`items: key: uri, path: url`) in the existing `database` volume, so no `existingSecret`
and no extra Secret object. `state.mode=postgres` then needs exactly one of `postgres.enabled`,
`database.existingSecret`, `cloudnativepg.enabled` (schema `oneOf`-style check in the helper).

**Verify.** `/metrics` does not exist yet: `ops.rs` answers 404 and a test pins that. It is #1742's
(open, listed in #1740's `Depends on`). The ServiceMonitor renders and is validated; its scrape is
checked end to end only when #1742 has merged (task T-conditional in M5).

**Rejected.** Own metrics endpoint in this feature: #1742. Vendoring CNPG/Prometheus CRDs in the chart:
the chart does not manage operators (spec Out of Scope); kubeconform uses the public CRD schema
catalogue (`-schema-location` flag, as `chart-check.sh` already fetches schemas).

## R11. Checksum annotation and graceful shutdown

**Decision.** The orchestrator pod template gets `checksum/config: {{ include (print $.Template.BasePath
"/orchestrator-config.yaml") . | sha256sum }}` when the ConfigMap renders (FR-010). The secret-file
mounts already follow the Secret on a rollout; no secret checksum, because the chart does not own
those Secrets. `terminationGracePeriodSeconds` is `orchestrator.terminationGracePeriodSeconds`,
default 30, which exceeds the orchestrator's drain time (FR-011; the drain time is #1742's constant,
verified in M2 and the value raised if it is longer).

**Fact and dependency.** A search of `crates/micold-daemon/src` finds no SIGTERM handling in the
orchestrator (`e2e_link.rs` has its own for the test idler). FR-038 of #1722 and #1742 ("graceful
shutdown") own the drain: stop accepting, tell peers to reconnect, finish writes. Without it, the
container's PID 1 ignores SIGTERM and the pod dies after the grace period, and SC-002 (clients back
within 30 s) cannot hold. This feature does not implement the drain: M5's pod-delete test is gated on
#1742 having merged, and the ledger records it as a blocking dependency for M5 (see the plan's Risks).

**Rejected.** A `preStop` sleep to fake draining: hides the missing drain. Implementing the drain here:
it is #1742's issue and a second implementation would conflict.

## R12. kind CI job (US5)

**Decision.** New job `kube-prod-e2e` beside `kube-e2e`, gated on the same `micold-kube` paths: kind
with a config that publishes NodePorts, Envoy Gateway and CloudNativePG installed from pinned
manifests (`scripts/install-kube-tools.sh` gains pins for the two operators' manifest URLs and
sha256), the fake identity provider already in `deploy/e2e/fake-idp.yaml`, two OAuth Secrets created
by the script with random values, the chart installed with `ci/prod.yaml`. A new suite `gateway` in
`crates/micold-e2e/tests/` signs in through the gateway, enrolls a daemon pod (token from a Secret,
through the `-enroll` Service) with a Deployment from `deploy/examples/daemon-statefulset.yaml`
applied with a test image, opens a structured session over `/api/ws` through the gateway, deletes the
orchestrator pod and polls until client and daemon are connected again (30 s). LoadBalancer: kind has no
controller, so the job renders it (kubeconform) and dials the link through a `NodePort` override
(`ci/prod.yaml` sets `link.service.type=NodePort`). Secret scan (SC-004): the script greps
`helm get values`, `kubectl exec ... env` and logs for each random secret value.

**Rejected.** MetalLB or cloud-provider-kind to get a real LoadBalancer: extra moving parts for a
Service whose only job is an external address; the NodePort path exercises the same pods and port.
Reusing the `kube-e2e` job: its install is the seeded-sidecar flow with `Never` pull policy and no
operators.

## R13. Examples and docs

**Decision.** `deploy/examples/daemon-statefulset.yaml` (StatefulSet of daemon pods, enrollment token
from a Secret, link through the in-cluster Services), `deploy/examples/compose/compose.yaml` plus
`.env.example` (orchestrator and Postgres 18, secrets as files in `./secrets`, `/readyz` healthcheck).
Docs under `docs/user-guide/`: `kubernetes-install.md` (install, OAuth app setup, upgrade) and a
backup section added to `orchestrator-storage.md` (database and CA key); `SUMMARY.md` links them; the
existing docs link check covers them. The kind job applies the daemon example; a CI step runs
`docker compose config` on the compose file, and `docker compose up` runs in the same job on the
runner (Docker is there) with `/readyz` polled.

**Rejected.** Docs under `deploy/helm/micold/README.md` only: the docs site builds from `docs/` and
Principle VII needs the link check.
