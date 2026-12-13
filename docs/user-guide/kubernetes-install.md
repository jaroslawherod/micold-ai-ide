# Installing the orchestrator in a Kubernetes cluster

The Helm chart `deploy/helm/micold` runs the orchestrator in a cluster. This page covers the
parts that handle secrets and daemon links; the chart's `README.md` lists every value.

## Keep secrets in Secrets, as files

No secret value goes into `values.yaml`, an environment variable or a log. Create each Secret
yourself and name it in the values; the chart mounts it read-only as files.

| Value | Secret keys | Mounted at |
|---|---|---|
| `orchestrator.auth.secret` | the OAuth client secret files, optionally `bootstrap-code` | `/etc/micold/auth` |
| `orchestrator.signingKey.secret` | `signing-key.pem` | `/etc/micold/signing` |
| `link.tls.secret` | `tls.crt`, `tls.key` | `/etc/micold/link-tls` |
| `orchestrator.ca.secret` | `ca.key`, `ca.crt` | `/etc/micold/ca-seed` (init container only) |

The `[auth]` configuration in `orchestrator.auth.config` points at the files
(`client_secret_file = "/etc/micold/auth/github-secret"`); the chart refuses a `client_secret`
value there. Without `orchestrator.signingKey.secret` the orchestrator generates a signing key in
its data directory. Without a bootstrap Secret it generates the bootstrap code and prints it once
in its log; with one, set `orchestrator.auth.bootstrapCodeFile` to the file in `auth.secret`.

After you change a Secret, run `kubectl rollout restart deployment/<release>-orchestrator`. A
change to the chart's ConfigMap restarts the pod by itself.

## The CA seed

The orchestrator rewrites files beside its CA key, so the CA directory must be writable, and a
Secret mount is not. With `orchestrator.ca.secret` an init container copies `ca.key` and `ca.crt`
into `/var/lib/micold/ca` on the data volume (directory 0700, key 0600) on every start and deletes
the old `server.crt` and `server.key`. The Secret is the source of truth: rotating it and rolling
out replaces the CA, with the consequences in
[the orchestrator's certificate authority](orchestrator-ca.md). The key therefore also lives on the
data volume, so protect and back up that volume like the Secret.

## The link listener

Set `link.enabled=true` to accept daemon links over mutual TLS on port 8443, terminated by the
orchestrator itself (a gateway that terminated TLS would drop the daemon's client certificate). It
needs `orchestrator.ca.secret` and `link.tls.secret`, a certificate signed by that CA that names
the address daemons dial. The chart renders a `Service` of type `LoadBalancer` (change
`link.service.type`, annotations, `loadBalancerClass`, `externalTrafficPolicy`) and nothing at all
while `link.enabled` is false.

The enrollment listener (`orchestrator.enroll.enabled`) listens on 8444 behind a ClusterIP
`Service`; its certificate names `orchestrator.enroll.publicUrl`, by default the in-cluster Service
name. A daemon pod runs `micold-daemon enroll` against that URL and sets its own `[orchestrator]
url` to the link Service, `https://<release>-orchestrator-link.<namespace>.svc:8443`: the
enrollment reply carries no link address.

### Daemons in pods of their own

`daemons.mode=pod` runs the daemons as a StatefulSet `<release>-daemon` instead of sidecars: each pod
has its own volume, the name `local-<ordinal>`, and dials `<release>-orchestrator-link` over mTLS.
It needs `link.enabled`, `orchestrator.enroll.enabled`, `daemons.image` and a Secret
(`daemons.enroll.tokenSecret`) with one enrollment token per pod, keys `token-0`, `token-1`, and the
CA fingerprint in `daemons.enroll.caSha256`. The pod enrolls on its first start only. Deleting a
pod leaves the others and the orchestrator running. The default stays `sidecar`.

### Daemons you run yourself

`deploy/examples/daemon-statefulset.yaml` is a StatefulSet of daemons you manage apart from the
chart, in the orchestrator's cluster. Each replica enrolls once with a one-time token, keeps its
certificate on its own volume, dials the link Service over mTLS, and never mounts `ca.key`.

1. Turn on `link.enabled` and `orchestrator.enroll.enabled`.
2. Make one enrollment token per replica in Settings > Daemons and store them in a Secret, key
   `token-<ordinal>`:
   `kubectl -n <namespace> create secret generic micold-daemon-tokens --from-file=token-0=./token-0 --from-file=token-1=./token-1`.
3. Set `daemonExample.caSha256` in the example's ConfigMap to the SHA-256 of the orchestrator CA
   certificate. It is a fingerprint, not a secret. Compute it from the CA certificate you gave
   `orchestrator.ca.secret`:
   `openssl x509 -in ca.crt -outform DER | sha256sum` (use the first field, 64 hex characters).
4. Replace `REPLACE-TAG` with the micold release you installed, then
   `kubectl -n <namespace> apply -f deploy/examples/daemon-statefulset.yaml`.

A release name other than `micold` changes the two Service names in the example
(`<release>-orchestrator-enroll`, `<release>-orchestrator-link`). A pod that restarts keeps its
certificate and does not enroll again, because its token is spent.

### Link certificate renewal restarts the pod

The link listener reads its certificate and key once when it starts. A renewed certificate reaches
the pod only after a restart: run `kubectl rollout restart deployment/<release>-orchestrator`
before the certificate's renewal window, or add a reloader annotation in
`orchestrator.podAnnotations` so a tool such as Stakater Reloader does it.

## The client API

The API Service (`<release>-orchestrator-api`, port 8080) exists only with
`orchestrator.api.enabled`, `orchestrator.api.bindAll` and a sign-in provider in
`orchestrator.auth.config` all set. The chart refuses `gateway.enabled` or `ingress.enabled`
otherwise, naming the missing value.

## Reach the web UI and API

Pick a front door with a host name. Both need the API settings above.

- **Gateway API**: `gateway.enabled=true`, `gateway.host=micold.example.com` and
  `gateway.parentRefs` naming your Gateway. The chart renders an `HTTPRoute` (not the Gateway):
  `/api` and `/auth` go to the API Service, `/` to the web UI when `web.enabled`. The ops port
  (9090) is in no route.
- **Ingress**: `ingress.enabled=true`, `ingress.host` and `ingress.className` render the same
  paths as a classic `Ingress`. Turning on both renders both.

The chart checks that the Gateway API CRDs are installed and says which are missing. Set
`capabilityChecks=false` to render without a cluster (`helm template`, a GitOps tool).

### WebSocket timeouts

The client holds a WebSocket on `/api/ws` open for the whole session, so a proxy's idle or request
timeout ends it. With Envoy Gateway set `gateway.backendTrafficPolicy.enabled=true` (request
timeout `0s`, idle timeout `1h`, both values). With ingress-nginx add
`nginx.ingress.kubernetes.io/proxy-read-timeout` and `proxy-send-timeout` (`"3600"`) to
`ingress.annotations`. Other controllers have their own setting.

### Daemon links through a TLSRoute

Instead of a `LoadBalancer`, set `link.tlsRoute.enabled=true`, `link.tlsRoute.host` (the name
daemons dial) and `link.tlsRoute.parentRefs`, and `link.service.type=ClusterIP`. The route passes
TLS through: the Gateway listener must be `protocol: TLS` with `tls.mode: Passthrough`, because the
orchestrator terminates the link's mutual TLS itself. `link.tlsRoute.apiVersion` is `v1alpha2` by
default; use `v1` when your Gateway API release serves `TLSRoute` there.

### Certificates with cert-manager

- `certManager.gateway.enabled=true` and `certManager.gateway.issuerRef` create a `Certificate`
  for the route hosts, stored in `<release>-gateway-tls`. The `Ingress` references that Secret;
  add it to your Gateway listener's `certificateRefs` yourself.
- `certManager.link.enabled=true` creates a CA `Issuer` over `certManager.link.caSecret` and a
  `Certificate` for the link listener (names: `certManager.link.host` and the in-cluster link
  Service), valid 8760h and renewed 720h early. `caSecret` is a `kubernetes.io/tls` Secret holding
  the same CA as `orchestrator.ca.secret`, because daemons trust only that CA. It replaces
  `link.tls.secret`. The listener reads the certificate once, so restart the pod after a renewal
  (see above).

## Restrict the network

Set `networkPolicy.enabled=true` on a cluster whose CNI enforces NetworkPolicy (Calico, Cilium; kind's
default does not). The orchestrator may then reach DNS, its database and TCP 443 outside the cluster,
and nothing else; only the gateway namespace reaches the API and web, anyone reaches the link port,
and only the monitoring namespace reaches the ops port. Name those namespaces and your cluster's real
pod and service ranges:

```yaml
networkPolicy:
  enabled: true
  clusterCIDRs: [10.244.0.0/16, 10.96.0.0/12]   # your pod and service CIDRs
  gateway:
    namespaceSelector:
      matchLabels: {kubernetes.io/metadata.name: envoy-gateway-system}
  monitoring:
    namespaceSelector:
      matchLabels: {kubernetes.io/metadata.name: monitoring}
```

`clusterCIDRs` defaults to the three private ranges. If your cluster uses other ranges, set them:
otherwise pods in those ranges stay reachable on port 443. With `database.existingSecret`, also set
`networkPolicy.database` (`cidr` or `podSelector`), because the chart cannot read the Secret's URL.

## Monitor it

With the Prometheus Operator installed, `serviceMonitor.enabled=true` scrapes the orchestrator's
`/metrics` on the ops port every `serviceMonitor.interval` (30s). Add `serviceMonitor.labels` if your
Prometheus selects ServiceMonitors by label. Without the CRD the install fails and names it.

## Run the database with CloudNativePG

With the CloudNativePG operator installed, set `state.mode=postgres` and `cloudnativepg.enabled=true`
(`cloudnativepg.instances`, `cloudnativepg.storage.size`). The chart creates a `Cluster` and the
orchestrator reads the URL from the Secret CloudNativePG generates, so `database.existingSecret` stays
empty. Use exactly one of `postgres.enabled`, `database.existingSecret` and `cloudnativepg.enabled`.

