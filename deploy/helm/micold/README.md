# micold Helm chart

Deploys the micold orchestrator (`micold-daemon orchestrator`) and, optionally, the web UI. This is
the first slice of the Kubernetes deployment in `specs/1722-rn-client-k8s/plan.md`; #1740 extends
it. Design and values contract: `specs/1981-kube-e2e/` (`contracts/chart-values.md`).

```sh
docker build -f packaging/orchestrator/Dockerfile -t ghcr.io/jaroslawherod/micold-orchestrator:dev .
helm install micold deploy/helm/micold -n micold --create-namespace --set image.tag=dev
```

No image is published yet: the release workflow that builds, signs and pushes the images, and keeps
`appVersion` in step with the release, belongs to #1740. Until then build `:dev` locally (and load
it into the cluster, e.g. `kind load docker-image`, or with podman `podman save -o img.tar <image>` and
`kind load image-archive img.tar`) as above. `scripts/local-stack/local-stack-kind.sh` and `scripts/e2e/e2e-kind.sh` use docker,
else podman; `MICOLD_CONTAINER_RUNTIME` picks one (`scripts/lib/container-runtime.sh`).

## What it renders

| Values | Resources |
|---|---|
| defaults | orchestrator `Deployment` (1 replica, `Recreate`), its `PersistentVolumeClaim` and its ops `Service` |
| `state.persistence.enabled=false` | no `PersistentVolumeClaim`; the data directory is an `emptyDir` |
| `ops.enabled=false` | no ops `Service`, no `--ops-addr` and no probes |
| `link.enabled=true` | the `[link_listener]` config, container port 8443, the `<release>-orchestrator-link` `Service` (`LoadBalancer` unless `link.service.type` says otherwise); needs `orchestrator.ca.secret` and `link.tls.secret` |
| API on every pod address with a provider | the `<release>-orchestrator-api` `Service`, 8080 to `orchestrator.api.port` (`api.enabled`, `bindAll` and `auth.config` all set) |
| `orchestrator.enroll.enabled=true` | `--enroll-listen=0.0.0.0:8444`, `--public-url`, the `<release>-orchestrator-enroll` `Service` |
| `orchestrator.ca.secret` | the `ca-seed` init container |
| `web.enabled=true` | also a web `Deployment` and `Service` (needs `web.image.repository`) |
| `networkPolicy.enabled=true` | a `NetworkPolicy` for the orchestrator pod and one for the web pod (see *Network policy*) |
| `networkPolicy.daemons.enabled=true` | a `NetworkPolicy` `<release>-daemons` for the daemon pods, in their namespace (see *Network policy*) |
| always, as test hooks | a target `Deployment` and `Service` and three `Pod`s that try the policy of the daemon pods; they exist only while the check runs |
| `serviceMonitor.enabled=true` | a Prometheus Operator `ServiceMonitor` on the ops Service (needs `monitoring.coreos.com/v1`) |
| `cloudnativepg.enabled=true` | a CloudNativePG `Cluster` `<release>-db` whose app Secret feeds the database URL (needs `postgresql.cnpg.io/v1`) |

With `ops.enabled` the orchestrator runs `--ops-addr=0.0.0.0:<ops.port>`: `GET /healthz` answers
200 whenever the process does, `GET /readyz` 200 once the registry is loaded and the link listener
is bound (503 before). The startup and liveness probes use `/healthz`, the readiness probe `/readyz`,
and the `<release>-orchestrator` Service exposes the port. `GET /metrics` answers Prometheus text
(#1742), and the pod carries `prometheus.io/scrape: "true"`, `prometheus.io/port: <ops.port>` and
`prometheus.io/path: /metrics`, so an annotation-driven Prometheus scrapes it.

Every pod runs as UID 65532 with `runAsNonRoot`, a read-only root filesystem, no privilege
escalation, all capabilities dropped, the `RuntimeDefault` seccomp profile and no service account
token. These are fixed, not values.

The orchestrator runs with fixed paths: `--data-dir=/var/lib/micold` (the PVC or `emptyDir`; the
registry is `orchestrator/registry.json` inside it), `--socket=/run/micold/orchestrator.sock` (an
`emptyDir`) and `/tmp` (an `emptyDir`).

## Values

| Key | Default | Notes |
|---|---|---|
| `image.repository` | `ghcr.io/jaroslawherod/micold-orchestrator` | |
| `image.tag` | the chart's `appVersion` | CI and the kind harness use `dev` |
| `image.pullPolicy` | `IfNotPresent` | |
| `state.mode` | `file` | `file` or `postgres` (needs exactly one of `postgres.enabled`, `database.existingSecret` and `cloudnativepg.enabled`); anything else fails to render |
| `provisioner.enabled` | `false` | `true`: the orchestrator may create daemon pods in `provisioner.namespace` (#1957). Renders a ServiceAccount `<release>-provisioner` (the orchestrator pod uses it and mounts its token), a `Role` and a `RoleBinding`. Needs `state.mode=postgres`, `orchestrator.enroll.enabled` and `link.enabled`; without them it fails to render (the orchestrator mints the daemons' enrollment tokens and they dial the link Service). Off, none of these exist. On, the orchestrator makes one daemon for the users by itself, which, with the `crd` backend, takes one of the template's `maxInstances` places and the size of its `coordinator` entry, and with the `pod` backend 2 CPU and 4 GiB of memory ([daemons](../../../docs/admin-guide/kubernetes-daemons.md)) |
| `provisioner.namespace` | `""` | The one sessions namespace. Empty uses the release namespace |
| `provisioner.advertiseUrl` | `""` | The in-cluster URL provisioned daemons dial; sets `MICOLD_PROVISION_ADVERTISE_URL`. Empty derives the link Service URL (`https://<release>-orchestrator-link.<namespace>.svc:<link.port>`) |
| `provisioner.crd.onUnlinked` | `replace` | a coordinator's daemon unlinked for longer than `provisioner.crd.relinkSeconds` (`180`) is replaced by a new one; `keep` never replaces one for being unlinked (`deploy/environments/local/micold.yaml` sets it) |
| `state.persistence.enabled` | `true` | `false` loses the registry with the pod |
| `state.persistence.size` | `1Gi` | |
| `state.persistence.storageClass` | `""` | empty uses the cluster default |
| `database.existingSecret` | `""` | `state.mode=postgres`: a Secret holding the database URL under `url` |
| `cloudnativepg.enabled` / `instances` / `imageName` / `storage.size` / `storage.storageClass` | `false` / `1` / pinned `ghcr.io/cloudnative-pg/postgresql:19.0-…-standard-trixie@sha256:…` / `1Gi` / `""` | a CloudNativePG `Cluster` running `imageName` (the same image the `hostData.dump` CronJob runs `pg_dump` from, so client and server match, #2824); its `<release>-db-app` Secret's `uri` is the database URL; needs `state.mode=postgres` |
| `serviceMonitor.enabled` / `interval` / `labels` | `false` / `30s` / `{}` | a `ServiceMonitor` of the ops Service's `ops` port, `/metrics`; needs `ops.enabled` |
| `networkPolicy.enabled` | `false` | the two policies below |
| `networkPolicy.clusterCIDRs` | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` | the `except` of the port 443 egress rule; see the caveat below |
| `networkPolicy.dns` | kube-dns in `kube-system` | `namespaceSelector` and `podSelector` of the DNS pods |
| `networkPolicy.gateway` / `monitoring` | `{}` | `namespaceSelector` and `podSelector` of the gateway or ingress controller (API and web ports) and of Prometheus (ops port); required while their port is in use |
| `networkPolicy.daemons.enabled` | `false` | the policy of the daemon pods; independent of `networkPolicy.enabled`. While it is off and the provisioner is on, the notes warn |
| `networkPolicy.daemons.exceptions` | `[]` | what daemon pods may reach besides: entries of `cidr`, or `podLabels` with an optional `namespace`, and `ports` (a number, or `{port, endPort, protocol}`; TCP unless it says `UDP`), the pods' own ports |
| `networkPolicy.database` | `{}` | `cidr` or `podSelector`, and `port` (5432), for `database.existingSecret`; required with it |
| `networkPolicy.apiServer` | `cidr: ""`, `port: 6443` | egress to the Kubernetes API server, rendered with `provisioner.enabled` or `orchestrator.edgeController.enabled`; an empty `cidr` allows the port to any destination |
| `postgres.enabled` / `image` / `size` / `storageClass` | `false` / pinned `postgres:18.7-alpine3.24` / `1Gi` / `""` | a single-instance Postgres for `state.mode=postgres` |
| `orchestrator.api.enabled` / `port` | `false` / `8730` | the client API on the pod's loopback, reached with `kubectl port-forward` |
| `orchestrator.api.nodePort` / `relayPort` | `0` / `8732` | not `0`: an `api-relay` container listens on `relayPort` and carries it to the API on loopback, and the `NodePort` Service `<release>-orchestrator-relay` publishes it on this node port. For a local cluster that publishes node ports on the host's loopback: pods in the cluster reach it too (each request still needs a token). Refused with `bindAll`, without `enabled`, or with `networkPolicy.enabled` |
| `orchestrator.api.bindAll` | `false` | every pod address; needs a provider in `orchestrator.auth.config` |
| `orchestrator.auth.config` / `secret` / `bootstrapCodeFile` | `""` | the `[auth]` table without its header; a Secret mounted read-only at `/etc/micold/auth` (client secret files, a bootstrap code); the code's file. A client secret value in `config` is refused; a `bootstrapCodeFile` under `/etc/micold/auth/` needs `secret` |
| `orchestrator.signingKey.secret` | `""` | a Secret with `signing-key.pem`, mounted read-only at `/etc/micold/signing`; `signing_key_file` points at it. Empty: the orchestrator generates a key in its data directory |
| `orchestrator.ca.secret` | `""` | a Secret with `ca.key` and `ca.crt`. The `ca-seed` init container (UID 65532) copies them into `/var/lib/micold/ca` (directory 0700, key 0600), always overwriting, and deletes `server.crt` and `server.key` so a rotated CA is not served with the old certificate. Empty: the orchestrator generates the CA, which needs a persistent data volume. The key then also sits on the data volume: back that up like the Secret |
| `orchestrator.enroll.enabled` / `publicUrl` | `false` / `""` | the enrollment listener on 8444; needs `ca.secret` or `state.persistence.enabled`. Empty `publicUrl`: `https://<release>-orchestrator-enroll.<namespace>.svc:8444` |
| `orchestrator.enroll.service.type` / `annotations` | `ClusterIP` / `{}` | |
| `orchestrator.podAnnotations` | `{}` | extra pod annotations, for example a reloader annotation (see below) |
| `orchestrator.terminationGracePeriodSeconds` | `30` | 1 to 600; it must exceed the orchestrator's drain time. On `SIGTERM` the orchestrator fails `/readyz`, tells clients and daemons to reconnect, finishes writes in flight and exits by 25 s after the signal (a second signal changes nothing), so 30 s, Kubernetes' default (which renders nothing), leaves 5 s of margin before `SIGKILL` (#1742) |
| `orchestrator.limits.sessionRequestsPerSecond` | `20` | requests a second one `/api/ws` connection (one browser tab) may send; a positive integer, or `"off"` for no limit. Over the budget a request gets a `rate_limited` error and the connection stays open. Per replica: the aggregate is the value times the replicas. Rendered into `[limits]` of the orchestrator's `daemon.toml` |
| `orchestrator.limits.sessionRequestBurst` | `100` | the burst one connection may spend at once; a positive integer, ignored with `"off"` |
| `orchestrator.limits.upgradesPerMinute` | `60` | `/api/ws` connection upgrades a minute one source address may make (the forwarded address behind a trusted proxy); a positive integer, or `"off"`. Over it the upgrade completes and is closed 4429 `rate_limited` before any authentication frame. Per replica. Rendered into `[limits]` as `upgrades_per_minute` |
| `orchestrator.limits.linkBytesPerSecond` | `33554432` (32 MiB) | bytes a second one daemon link carries, each direction on its own; a positive integer, or `"off"`. Traffic over it is slowed, never refused; other links are unaffected. Per replica. Rendered into `[limits]` as `link_bytes_per_second` |
| `orchestrator.kanban.globalCap` | `8` | the most tasks in PLAN and IMPLEMENT over all projects, for new starts only; 1 to 1000. The `orchestrator.kanban` values are rendered into `[kanban]` of the orchestrator's `daemon.toml` and hold in every project without an own value in its settings |
| `orchestrator.kanban.limits.plan` / `implement` / `ci` / `reviewShip` | `3` / `2` / `6` / `10` | the most tasks in each phase of one project's board, of all coordinators; 1 to 100 |
| `orchestrator.kanban.rules.maxCiBounces` / `returnOverflow` / `reviewReminderHours` | `3` / `1` / `24` | failed checks before a user is asked (1 to 20), tasks that may come back over the limit of IMPLEMENT (0 to 10), hours in REVIEW/SHIP before a reminder (1 to 720) |
| `orchestrator.kanban.rules.fastPathLabel` | `fast-path` | the GitHub issue label of a task that skips PLAN; 1 to 50 characters |
| `orchestrator.kanban.rules.noChecksGreen` | `false` | whether a pull request without any check counts as green |
| `link.enabled` / `port` | `false` / `8443` | the daemon-link listener (mTLS, terminated by the orchestrator) |
| `link.tls.secret` | `""` | a Secret with `tls.crt` and `tls.key`, signed by the orchestrator CA and naming the link host; mounted read-only at `/etc/micold/link-tls` |
| `link.service.type` / `annotations` / `loadBalancerClass` / `externalTrafficPolicy` | `LoadBalancer` / `{}` / `""` / `""` | the link Service. `ClusterIP` suits a `TLSRoute` |
| `capabilityChecks` | `true` | fail the render when a CRD a resource needs is not installed; `false` for `helm template`, `helm lint` and GitOps renderers (`ci/exposure.yaml`) |
| `gateway.enabled` / `host` / `parentRefs` | `false` / `""` / `[]` | an `HTTPRoute` for the host: `/api` and `/auth` to the API Service (8080), `/` to the web Service when `web.enabled`. Needs the API on every pod address and a provider (FR-016), the Gateway API CRDs, and a `parentRefs` list of `{name, namespace, sectionName}`. The chart renders the route, not the Gateway. The ops port is in no route |
| `gateway.backendTrafficPolicy.enabled` / `requestTimeout` / `connectionIdleTimeout` | `false` / `0s` / `1h` | an Envoy Gateway `BackendTrafficPolicy` on the route, so `/api/ws` WebSockets are not cut by the default timeouts |
| `ingress.enabled` / `host` / `className` / `annotations` | `false` / `""` / `""` / `{}` | the same paths as a classic `Ingress`; both exist only when both are enabled |
| `ingress.tls.secretName` | `""` | the host's TLS Secret; empty uses `certManager.gateway`'s Secret when that is enabled, else no `tls` |
| `certManager.gateway.enabled` / `issuerRef` / `secretName` | `false` / `{name: "", kind: ClusterIssuer, group: cert-manager.io}` / `""` | a `Certificate` for the gateway and ingress hosts, written to `<release>-gateway-tls` by default. The Ingress references it; set the Gateway listener's `certificateRefs` to it yourself |
| `certManager.link.enabled` / `caSecret` / `host` / `secretName` | `false` / `""` / `""` / `""` | a CA `Issuer` over `caSecret` and a `Certificate` for the link listener with `dnsNames` `host` and `<release>-orchestrator-link.<namespace>.svc`, written to `<release>-link-tls` by default; replaces `link.tls.secret`. `caSecret` is a `tls` Secret (`tls.crt`, `tls.key`) holding the same CA as `orchestrator.ca.secret`: the daemon trusts only that CA |
| `certManager.link.duration` / `renewBefore` | `8760h` / `720h` | the link certificate's lifetime and renewal window; a renewal needs a pod restart |
| `link.tlsRoute.enabled` / `host` / `parentRefs` / `apiVersion` | `false` / `""` / `[]` / `v1alpha2` | a `TLSRoute` passing the link's TLS through to the link Service (the orchestrator terminates it, so the daemon's client certificate arrives). Needs `link.enabled`; the Gateway listener must be `protocol: TLS`, `tls.mode: Passthrough`; set `link.service.type=ClusterIP` to skip the LoadBalancer. `apiVersion` follows the installed Gateway API channel |
| `orchestrator.allowOrigins` | `[]` | web origins allowed to open `/api/ws` |
| `hostData.path` / `bindClaims` / `dump.enabled` | `""` / `false` / `false` | the local kind stack (#2657): `path` is the node directory of the data; `bindClaims=true` renders a `PersistentVolume` (class `micold-hostdata`, `Retain`, `claimRef`) for the orchestrator's claim (`orchestrator-pvc/`), so a recreated cluster finds its data; set `state.persistence.storageClass` to `micold-hostdata`; it also renders the StorageClass `micold-instances` for the listener's claims (the overlay sets `listener.volumesPersist=true`: a claim made again finds its directory, so the listener does not take it for an emptied volume and the pod's `identity` check decides) (`daemonTemplates.<name>.storage.className`): kind's local-path provisioner at `<namespace>/<claim>/volume`, which `scripts/local-stack/local-stack-kind.sh` links to `<path>/instance-pvc`; `dump.enabled=true` adds a CronJob that writes a `pg_dump` of the CloudNativePG database into `<path>/dumps` every 10 minutes (newest 6 kept), which `mise run local-stack` restores into a new cluster |
| `ops.enabled` / `ops.port` | `true` / `9090` | the ops listener, its Service and the probes |
| `web.enabled` | `false` | renders nothing when false |
| `web.image.repository` / `tag` / `pullPolicy` | `ghcr.io/jaroslawherod/micold-web` / `appVersion` / `IfNotPresent` | |
| `web.containerPort` / `web.service.port` | `8080` / `80` | |
| `web.proxyApi` | `false` | the web server forwards `/api/ws` and `/auth/*` to the API relay, for a web image built for `same-origin`; needs `orchestrator.api.nodePort` |
| `web.service.nodePort` | `0` | not `0`: the web Service is a `NodePort` on this node port; refused with `networkPolicy.enabled` |
| `daemons.image` | `""` | the image of provisioned daemons (`packaging/orchestrator/Dockerfile --target daemon`: a shell and git); empty uses the orchestrator image, which has neither. A `daemonTemplates` entry's `image` overrides it. With `provisioner.backend=pod` the image of the template named by `provisioner.crd.template`, else this one, is given to the orchestrator as `MICOLD_PROVISION_POD_IMAGE` |
| `daemons.env` | `[]` | extra environment of each provisioned daemon's container (tests only); a template's own `env` replaces it |
| `workerLimits.memory.min` / `max` | `1Gi` / `12Gi` | the smallest and the largest memory a project may give its workers, at least `64Mi`; a `min` above its `max` is refused ([size and limits](../../../docs/admin-guide/kubernetes-daemons.md#size-and-limits)); written into every `DaemonTemplate`. A changed limit restarts nothing |
| `workerLimits.cpu.min` / `max` | `500m` / `8` | the same for the processor, between `50m` and `64` |
| `resources` | `{}` | the orchestrator container's requests and limits |

| `testDaemon.enabled` | `false` | test only (`deploy/environments/e2e/micold.yaml`): a second container, same image, running `micold-daemon e2e-link idle` on the shared `/run/micold` volume |
| `testing.corruptRegistry.enabled` | `false` | test only (`deploy/environments/e2e/corrupt-registry.yaml`): a digest-pinned busybox init container writes an invalid `orchestrator/registry.json` |
| `testing.breakage` | `none` | test only: `command`, `user`, `volume`, `dataDir` or `opsPort` renders one deliberately wrong manifest for the e2e seeded-breakage matrix |

`values.schema.json` refuses any other key.

A change to the orchestrator's ConfigMap restarts the pod: the pod template carries a
`checksum/config` annotation. A Secret's content is the operator's, so the chart adds no checksum
for it: roll out (`kubectl rollout restart`) after changing one. The link listener reads its
certificate and key once at start, so a renewed link certificate needs a restart before
`renewBefore` too; add a reloader annotation in `orchestrator.podAnnotations` to automate it.
Secrets are mounted by name as files, never as values or environment variables.

### The provisioner's Role

With `provisioner.enabled=true` the chart renders one namespaced `Role` in `provisioner.namespace`:
`pods` and `persistentvolumeclaims` with `create`, `get`, `list`, `delete`, and `secrets` with the
same verbs plus `update`. There is no `ClusterRole` or `ClusterRoleBinding`, no `watch`, `patch`,
`pods/exec` or `pods/portforward`, and no access to `events`, `configmaps` or `namespaces`; the
cluster refuses the credentials anywhere outside that namespace. `provisioner.namespace` must already exist (the chart does not create it); leave it empty only if the orchestrator's own Secrets (database URL, CA, link TLS) may be read by its token, since the Role then covers the release namespace. The orchestrator also gets
`MICOLD_PROVISION_POD_NAMESPACE`. The example daemon StatefulSet gets no ServiceAccount and no token.
When the Edge controller is also on, its `Role` is bound to the provisioner's ServiceAccount, since
a pod has one.

## Exposing it

Choose one front door for the web UI and API: `gateway.enabled` (Gateway API) or `ingress.enabled`
(classic); both render when both are on. Each needs `orchestrator.api.enabled`, `bindAll` and a
provider in `orchestrator.auth.config`, and refuses to render otherwise. The route paths are `/api`
(including the `/api/ws` WebSocket) and `/auth` to the API Service, and `/` to the web Service.

**WebSocket timeouts.** `/api/ws` is a long-lived connection. Envoy Gateway's default request
timeout cuts it: set `gateway.backendTrafficPolicy.enabled=true`. With ingress-nginx add
`nginx.ingress.kubernetes.io/proxy-read-timeout: "3600"` and `proxy-send-timeout` to
`ingress.annotations`; other controllers have their own idle-timeout setting.

`ci/exposure.yaml` renders every route and certificate; `scripts/checks/chart-check.sh` validates them
with kubeconform against the public CRD schema catalogue (override with `CRD_CATALOGUE`) and, on a
failure, says which CRD versions it looked for.

## Network policy, monitoring and the database

`networkPolicy.enabled` renders two policies; the cluster's CNI must enforce them (Calico, Cilium and kind's own do). The orchestrator may reach DNS, the database (the chart's Postgres, the CloudNativePG
pods, or `networkPolicy.database` with `database.existingSecret`) and TCP 443 outside
`networkPolicy.clusterCIDRs`, and nothing else. It accepts the API port from `networkPolicy.gateway`,
the link and enroll ports from anywhere, and the ops port from `networkPolicy.monitoring`; kubelet
probes come from the node, which the supported CNIs allow. The web pod accepts its port from
`networkPolicy.gateway` and opens no egress.

With `provisioner.enabled` or `orchestrator.edgeController.enabled` the orchestrator may also reach the API
server on `networkPolicy.apiServer.port` (6443), limited to `networkPolicy.apiServer.cidr` when set. The
policy sees the post-DNAT endpoint (`kubectl get endpoints kubernetes`), not the `kubernetes` Service IP.

**`clusterCIDRs` caveat.** The 443 rule is "anywhere except these ranges", so it only keeps the
orchestrator out of the cluster if the ranges are the cluster's real pod and service CIDRs. The
defaults are the three private ranges, which cover most clusters; a cluster that uses other ranges
(for example `100.64.0.0/10`) must set them, or pods there stay reachable on 443.

The `Cluster` carries `helm.sh/resource-policy: keep`, so `helm uninstall` leaves it and its data; delete it yourself. The two policies above do not select daemon pods, and the 443 rule is IPv4 (`0.0.0.0/0`).

**The daemon pods.** `networkPolicy.daemons.enabled` renders one policy more, for every pod with the label `micold.dev/daemon`. Such a pod
may open connections to `networkPolicy.dns` on 53, to the orchestrator's link port and enrollment port, to public IPv4 addresses on
TCP 443, and to what `networkPolicy.daemons.exceptions` names; nobody may open one to it. `10.0.0.0/8`, `172.16.0.0/12`,
`192.168.0.0/16`, `100.64.0.0/10`, `169.254.0.0/16` and the ranges of `clusterCIDRs` stay closed on 443 too. It goes with node ports and without
`networkPolicy.enabled`, and changing it restarts no pod. The values of an older release render as off (`--reuse-values`). It does not stop data
sent to a public site on 443 or in DNS lookups, and it filters addresses, not names;
[the guide](../../../docs/admin-guide/kubernetes-install.md#limit-coordinator-and-worker-pods) has the whole list, the exceptions that
some clusters need and how to read the check. This tells whether the cluster really enforces it (Helm 3.18 or newer; release and namespace `micold`):

```sh
out=$(helm test micold -n micold --timeout 1m 2>&1); rc=$?; printf '%s\n' "$out"; [ $rc = 0 ] || case $out in *"NOT RESTRICTED"": a daemon pod"*) ;; *) echo "THE TEST DID NOT WORK";; esac; (exit $rc)
```

Only a line `NOT RESTRICTED: a daemon pod …` says that daemon pods are not restricted; any other failure ends with `THE TEST DID NOT WORK`. The
check connects to a pod on port 8080, so an exception that opens that port makes it say `NOT RESTRICTED`.

`serviceMonitor.enabled` scrapes the ops port's `/metrics`; the endpoint itself is #1742, so the target stays down until it merges. Both it
and `cloudnativepg.enabled` fail the render with the CRD named when the CRD is missing
(`capabilityChecks=false` skips this). With `cloudnativepg.enabled` the chart projects the
CloudNativePG app Secret's `uri` key as `database/url`; `ci/policy.yaml` renders all three.

## Checking it

`mise run chart-check` (or `scripts/checks/chart-check.sh`) runs `helm lint`, `kubeconform` over the
defaults, every `ci/*.yaml` and the values of real setups in `deploy/environments/`, then `scripts/tests/chart-conformance.test.sh`. It needs `helm` and
`kubeconform`; `scripts/dev/install-kube-tools.sh helm kubeconform` installs the pinned versions.
`scripts/checks/chart-check.sh --image` builds `packaging/orchestrator/Dockerfile` and runs it as UID 65532 on a
read-only root. CI runs both in the `kube-chart` job.

## Released images

Each release publishes `ghcr.io/jaroslawherod/micold-orchestrator` and `ghcr.io/jaroslawherod/micold-web`
as one multi-architecture (amd64 and arm64) reference per version, `:<version>`, built by the
`orchestrator-image`, `web-image` and `chart-images-manifest` jobs of `.github/workflows/release.yml`.
The release is not published when any of them fails. Both images run as UID 65532 on a read-only
root. The index of each is signed keyless with cosign; verify it against the workflow identity:

```sh
cosign verify ghcr.io/jaroslawherod/micold-orchestrator:<version> \
  --certificate-identity-regexp '^https://github\.com/jaroslawherod/micold-ai-ide/\.github/workflows/release\.yml@' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

Run the same with `micold-web` for the web image.

`appVersion` in `Chart.yaml` is the release version: release-please rewrites the line annotated
`# x-release-please-version` in the release PR, so an empty `image.tag` pulls an image that exists.
`scripts/tests/chart-conformance.test.sh` fails when `appVersion` differs from
`.release-please-manifest.json`. The chart's own `version` stays hand-bumped.
