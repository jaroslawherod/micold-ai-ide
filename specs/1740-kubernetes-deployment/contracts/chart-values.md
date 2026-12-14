# Chart values added by #1740 (`deploy/helm/micold`)

Extends `specs/1981-kube-e2e/contracts/chart-values.md`; no existing key changes meaning or default.
`values.schema.json` has `additionalProperties: false` at the top, so every key below is added to it
(FR-014). Rules the schema or the helpers enforce are in the last column; a `fail` message names the
missing value.

| Key | Default | Renders / does | Rule |
|---|---|---|---|
| `link.enabled` | `false` | `[link_listener]` in the ConfigMap, container port 8443, the link Service | needs `orchestrator.ca.secret` and `link.tls.secret` or `certManager.link.enabled` |
| `link.port` | `8443` | `listen` and Service port | |
| `link.tls.secret` | `""` | Secret (`tls.crt`, `tls.key`) mounted 0400 at `/etc/micold/link-tls` | else the `certManager.link` Secret name; the certificate MUST be signed by the orchestrator CA and name the link Service DNS (R3) |
| `certManager.link.caSecret` | `""` | Secret (`tls.crt`, `tls.key` = the orchestrator CA) for the chart's CA `Issuer` | needed with `certManager.link.enabled` (`issuerRef` is not used for the link) |
| `link.service.type` / `annotations` / `loadBalancerClass` / `externalTrafficPolicy` | `LoadBalancer` / `{}` / `""` / `""` | the link Service | |
| `link.host` | `""` | `TLSRoute` hostname, `Certificate` DNS name | required by either |
| `link.tlsRoute.enabled` / `apiVersion` / `host` / `parentRefs` | `false` / `v1alpha2` / `""` / `[]` | `TLSRoute` (Passthrough listener, `gateway.networking.k8s.io/<apiVersion>`) to the link Service | needs `link.enabled`, `host` (SNI), `parentRefs`; CRD check |
| `orchestrator.ca.secret` | `""` | init container `ca-seed` copies `ca.key`, `ca.crt` into `/var/lib/micold/ca` | |
| `orchestrator.signingKey.secret` | `""` | Secret (`signing-key.pem`) at `/etc/micold/signing`; `signing_key_file` in `[auth]` | |
| `orchestrator.enroll.enabled` | `false` | `--enroll-listen=0.0.0.0:8444`, `--public-url`, port 8444, the enroll Service | needs `ca.secret` or `state.persistence.enabled` |
| `orchestrator.enroll.publicUrl` | `""` | `--public-url`; empty: `https://<enroll Service>.<namespace>.svc:8444` | https only |
| `orchestrator.enroll.service.type` / `annotations` | `ClusterIP` / `{}` | the enroll Service | |
| `orchestrator.terminationGracePeriodSeconds` | `30` | pod `terminationGracePeriodSeconds` | 1..600 |
| `gateway.enabled` | `false` | `HTTPRoute` | needs API enabled + `bindAll` + `auth.config`, `gateway.host`, `gateway.parentRefs`, `web.enabled`; CRD check |
| `gateway.host` / `parentRefs` | `""` / `[]` | route hostnames and parents | |
| `gateway.backendTrafficPolicy.enabled` / `requestTimeout` / `connectionIdleTimeout` | `false` / `0s` / `1h` | Envoy Gateway `BackendTrafficPolicy` targeting the `HTTPRoute` (WebSocket timeouts) | needs `gateway.enabled`; CRD check |
| `ingress.enabled` | `false` | `Ingress` | same needs as `gateway.enabled` (`ingress.host`, no `parentRefs`); not both unless both set |
| `ingress.host` / `className` / `annotations` / `tls.secretName` | `""` / `""` / `{}` / `""` | | |
| `certManager.gateway.enabled` / `issuerRef{name,kind,group}` / `secretName` | `false` / `{"", ClusterIssuer, cert-manager.io}` / `<fullname>-gateway-tls` | `Certificate` for `gateway.host` and `ingress.host`; the Ingress `tls` names its Secret | needs `issuerRef.name`; CRD check |
| `certManager.link.duration` / `renewBefore` | `8760h` / `720h` | the link `Certificate`'s lifetime | hours |
| `certManager.link.enabled` / `host` / `secretName` | `false` / `""` / `<fullname>-link-tls` | CA `Issuer` and `Certificate` for `host` and the in-cluster link Service name; renewal needs a pod restart (R3) | needs `caSecret`, `host`; CRD check |
| `orchestrator.podAnnotations` | `{}` | extra pod annotations (a reloader annotation for link-certificate renewal) | |
| `daemonExample.caSha256` | `""` | `--ca-sha256` of the daemon example; the example never mounts `ca.key` | |
| `networkPolicy.enabled` | `false` | the two NetworkPolicies | |
| `networkPolicy.clusterCIDRs` | the three private ranges | `except` of the 443 egress rule | |
| `networkPolicy.dns` / `gateway` / `monitoring` | kube-dns in `kube-system` / `{}` / `{}` | `namespaceSelector` and `podSelector` of each peer | `gateway` and `monitoring` required when `enabled` and their port is in use |
| `networkPolicy.database` | `{}` | `cidr` or `podSelector`, `port` for `database.existingSecret` | required with `existingSecret` |
| `serviceMonitor.enabled` / `interval` / `labels` | `false` / `30s` / `{}` | `ServiceMonitor` on the ops Service | needs `ops.enabled`; CRD check |
| `cloudnativepg.enabled` / `instances` / `storage.size` / `storage.storageClass` | `false` / `1` / `1Gi` / `""` | `postgresql.cnpg.io/v1` `Cluster`; app Secret `uri` projected to `database/url` | `state.mode=postgres`; exactly one of `postgres.enabled`, `database.existingSecret`, `cloudnativepg.enabled`; CRD check |

M3: `capabilityChecks` (default `true`) fails the render when a needed CRD is absent; `false` renders without a cluster (`ci/exposure.yaml`; `helm lint` cannot pass `--api-versions`).

## Resources and ports

| Resource | Name | Port |
|---|---|---|
| ops Service (existing) | `<fullname>-orchestrator` | 9090 -> `ops` |
| API Service | `<fullname>-orchestrator-api` | 8080 -> `orchestrator.api.port` |
| link Service | `<fullname>-orchestrator-link` | 8443 -> `link` |
| enroll Service | `<fullname>-orchestrator-enroll` | 8444 -> `enroll` |
| web Service (existing) | `<fullname>-web` | `web.service.port` -> `http` |
| `HTTPRoute`, `Ingress`, `TLSRoute` | `<fullname>`, `<fullname>`, `<fullname>-link` | |
| `Certificate` | `<fullname>-gateway`, `<fullname>-link` | |
| `Issuer` (CA, link) | `<fullname>-link-ca` | |
| `NetworkPolicy` | `<fullname>-orchestrator`, `<fullname>-web` | |
| `ServiceMonitor`, `Cluster` | `<fullname>-orchestrator`, `<fullname>-db` | |

Route paths: `/api/` and `/auth/` to the API Service, `/` to the web Service. No route, `Ingress`,
`TLSRoute` or `ServiceMonitor`-unrelated object names the ops Service or port 9090 (render test).

## Default-values invariant (SC-006)

With the chart's default values the diff against the current chart is exactly: the
`checksum/config` annotation on the orchestrator pod template (only when the ConfigMap renders). The
link Service is not rendered by default (R6, ledger D5), so the diff is smaller than SC-006 allows. A
golden-file test (`scripts/tests/chart-defaults.test.sh`) holds `helm template` of `ci/default.yaml`
against a committed copy taken before the first template change.

## Mounted files (FR-008, FR-009)

| Path | Source | Mode |
|---|---|---|
| `/etc/micold/auth/*` | `orchestrator.auth.secret` (OAuth client secrets, `bootstrap-code`) | 0400, read-only |
| `/etc/micold/signing/signing-key.pem` | `orchestrator.signingKey.secret` | 0400, read-only |
| `/etc/micold/link-tls/tls.{crt,key}` | `link.tls.secret` or the link `Certificate` | 0400, read-only |
| `/etc/micold/ca-seed/{ca.key,ca.crt}` (init container only) | `orchestrator.ca.secret` | 0400, read-only; copied to `/var/lib/micold/ca` (0700, key 0600) |
| `/etc/micold/database/url` | existing, or CNPG `uri` | 0400, read-only |
