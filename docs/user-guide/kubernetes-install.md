# Installing the orchestrator in a Kubernetes cluster

The chart needs **Kubernetes 1.30** or newer: a worker's pod waits at a scheduling gate until it matches the values of its
project. Apply the CRDs before each install and upgrade
([Install and upgrade](daemon-templates.md#install-and-upgrade)); Helm does not upgrade them.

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

## Set up the OAuth apps

The web UI signs people in with GitHub or Google (see
[sign in with GitHub or Google](orchestrator-mode.md#sign-in-with-github-or-google)); nobody signs
in without a provider. For each provider you use:

1. Make an OAuth app at the provider. Register `https://<gateway.host>/auth/callback` as its
   callback (redirect) URL.
2. Put the client secret in the Secret `orchestrator.auth.secret` names, one key per provider, for
   example
   `kubectl -n <namespace> create secret generic micold-auth --from-file=github-secret=./github-secret --from-file=google-secret=./google-secret`.
3. Name the provider in `orchestrator.auth.config`, with the secret as a file:

```yaml
orchestrator:
  api: {enabled: true, bindAll: true}
  auth:
    secret: micold-auth
    config: |
      callback_url = "https://micold.example.com/auth/callback"
      redirect_uris = ["https://micold.example.com/signin/complete"]

      [auth.providers.github]
      client_id = "Iv1.0123456789abcdef"
      client_secret_file = "/etc/micold/auth/github-secret"
```

`callback_url` and `redirect_uris` use the host name of your gateway or ingress. Only invited people
sign in: create the first account with the bootstrap code (the pod's log, or the Secret key named in
`orchestrator.auth.bootstrapCodeFile`), then invite the rest from the web UI.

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

The chart runs no fixed daemons. Each daemon is a pod the orchestrator provisions
(see [Daemon templates](daemon-templates.md) and [Kubernetes daemons](kubernetes-daemons.md)): it
has its own volume and dials `<release>-orchestrator-link` over mTLS. The first one, on which the users work,
[is made by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself) when the orchestrator starts. Provisioning needs
`link.enabled`, `orchestrator.enroll.enabled`, `state.mode: postgres`, `daemons.image` (a shell and
git) or an `image` on every template, and, with the default `crd` backend, the CA Secret. The values `daemons.mode`, `count`, `storage`, `enroll`, `demo`, `resources`,
`seedImage`, `startGateMode`, `startGateMaxLoad` and `envByIndex` are gone; an upgrade that still
sets one fails the values check.

With `provisioner.backend: pod` there is no template to take the image from, so the chart gives the orchestrator the image of the
template named by `provisioner.crd.template`, else `daemons.image`, as `MICOLD_PROVISION_POD_IMAGE`. Without an image the daemon that is
made by itself fails to start, and its cause names that setting.

### Room for coordinators and workers

With the default `crd` backend the users' own daemon takes one place of the template, and the room of a coordinator's pod: count it
once beside the tables below. With `provisioner.backend: pod` it takes 2 CPU and 4 GiB of memory.
A coordinator has one pod, and each of its workers one more
([A pod for each worker](coordinators.md#a-pod-for-each-worker)). The chart's template gives them these limits, which are
also what they request (a coordinator, whose two CPU numbers are equal, may use more CPU than that while its node has it free).
Room is counted by the request:

| Pod | CPU | Memory | Volume |
|---|---|---|---|
| a coordinator | 1 | 2 GiB | 5 GiB |
| a worker | 4 | 6 GiB | 5 GiB |

| Workers at once, one coordinator | CPU | Memory |
|---|---|---|
| 1 | 5 | 8 GiB |
| 3 | 13 | 20 GiB |
| 6 | 25 | 38 GiB |
| 8 (the default 10 places, one with the users' daemon) | 33 | 50 GiB |

The room must be there per node: a worker needs one node with 4 CPU and 6 GiB free. When there is less, starts wait and
the board says so; nothing fails. For a smaller cluster lower `daemonTemplates.default.roles.worker`, or
`daemonTemplates.default.maxInstances` to the number of pods that fit. A worker that builds large projects may need more
memory: raise the limit, not the number. A `ResourceQuota` of the sessions namespace must cover the same sum, and the volumes.

**A request below the limit.** Workers that need much memory only now and then can request less than they may use
([both numbers of a role](daemon-templates.md#values)). Then more of them fit: count the request in the tables above, not the limit.
What they use above it is not kept free for them. When the pods of a node together need more memory than the node has, the
cluster evicts some, those that are furthest above their request first. An evicted worker starts again on its volume when there is
room, and its turn is cut off. Keep the request near what a worker uses most of the time.

The same holds for the processor: with `cpu.requests` below `cpu.limits` more pods fit on a node, and count the request in the
tables above. Pods that together need more processor than the node has are slowed down to their share; none is evicted for it.

A `ResourceQuota` can count the requests (`requests.memory`, `requests.cpu`), the limits (`limits.memory`, `limits.cpu`) or both.
A pod that is above either is not made, and its worker waits for room. A quota that counts `limits.cpu` also refuses a
coordinator's pod whose template has equal CPU numbers, which names no CPU limit, unless a `LimitRange` gives it one.
Such a quota also refuses a pod with a container that names no memory, as the ones that
prepare a daemon's volume do, so it needs a `LimitRange` beside it that gives these a default (for CPU the same way, when the
quota counts it):

```yaml
apiVersion: v1
kind: LimitRange
metadata: {name: defaults, namespace: <sessions namespace>}
spec:
  limits:
    - type: Container
      defaultRequest: {memory: 64Mi}
      default: {memory: 1Gi}
```

**Limits of a project's own value.** A user can confirm more or less memory and CPU for the workers of one project
([When a worker needs more](coordinators.md#when-a-worker-needs-more)). `workerLimits` says how far that may go, by default 1 to
12 GiB and 0.5 to 8 CPU. `memory` holds for the project's memory limit and for its memory request:

```yaml
workerLimits:
  memory: {min: 1Gi, max: 12Gi}
  cpu: {min: 500m, max: "8"}
```

A user can confirm a value above the largest one, after a warning; when you lower the limit later, that value is cut to it. A
changed limit restarts no pod. Count the larger request in the table above, and in the `ResourceQuota` what that counts. A worker whose
larger pod finds no room waits for it and is shown as such; its files stay on its volume.

**What else a project can have.** A user can also confirm a start-up script, variables and
[additions to the harness](coordinators.md#additions-to-the-harness) for the workers of a project. They need nothing in `values.yaml`.
They are in the project's `WorkerSettings` object beside its sizes, and each worker's pod gets them in its configuration Secret. The
script runs with the rights and the network of the worker's pod: what it fetches must be reachable from there
([Limit coordinator and worker pods](#limit-coordinator-and-worker-pods)), and it has the pod's memory and volume. Its time, up to 10 minutes,
comes before the session; the worker is online meanwhile. No credential can be in them: give those to the template.

**While the listener is down** a worker's new pod is not scheduled: it stays `Pending` at its gate, since nobody can say
that it has the project's values. Workers that run go on. The pods start by themselves when a listener is back;
`listener.replicas: 2` keeps one there during a node's restart.

The Kanban limits of a project ([Board](coordinators.md#board)) say how many tasks may run at once; keep them at or below the
workers that fit.

### Daemons you run yourself

`deploy/examples/daemon-statefulset.yaml` is a StatefulSet of daemons you manage apart from the
chart, in the orchestrator's cluster. Each replica enrolls once with a one-time token, keeps its
certificate on its own volume, dials the link Service over mTLS, and never mounts `ca.key`.

1. Turn on `link.enabled` and `orchestrator.enroll.enabled`.
2. Make one enrollment token per replica with the request `create_enrollment_token`
   ([one complete example](enrolling-daemons.md#one-complete-example)) and store them in a Secret, key `token-<ordinal>`:
   `kubectl -n <namespace> create secret generic micold-daemon-tokens --from-file=token-0=./token-0 --from-file=token-1=./token-1`.
3. Set `daemonExample.caSha256` in the example's ConfigMap to the SHA-256 of the orchestrator CA
   certificate. It is a fingerprint, not a secret. Compute it from the CA certificate you gave
   `orchestrator.ca.secret`:
   `openssl x509 -in ca.crt -outform DER | sha256sum` (use the first field, 64 hex characters).
4. Replace `REPLACE-TAG` with the micold release you installed, then
   `kubectl -n <namespace> apply -f deploy/examples/daemon-statefulset.yaml`.

A release name other than `micold` changes the two Service names in the example
(`<release>-orchestrator-enroll`, `<release>-orchestrator-link`). A pod that restarts keeps its
certificate and does not enroll again, because its token is spent. One that was away longer than its certificate lasts
(24 hours by default) is enrolled again with a new token, and is then a new daemon
([Renewal](enrolling-daemons.md#renewal-and-identity-on-the-link)).

### Link certificate renewal restarts the pod

The link listener reads its certificate and key once when it starts. A renewed certificate reaches
the pod only after a restart: run `kubectl rollout restart deployment/<release>-orchestrator`
before the certificate's renewal window, or add a reloader annotation in
`orchestrator.podAnnotations` so a tool such as Stakater Reloader does it.

## Metrics

With `ops.enabled` (the default) the orchestrator pod carries `prometheus.io/scrape: "true"`,
`prometheus.io/port: "<ops.port>"` and `prometheus.io/path: /metrics`, so a Prometheus that
discovers pods by annotation scrapes it with no extra setup. The metrics are listed in
[Orchestrator mode](orchestrator-mode.md#health-and-metrics---ops-addr). With
`ops.enabled=false` there is no ops port and no annotation.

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

Set `networkPolicy.enabled=true` on a cluster whose CNI enforces NetworkPolicy (Calico, Cilium, and kind's own
since kind 0.24). The orchestrator may then reach DNS, its database and TCP 443 outside the cluster,
and nothing else; only the gateway namespace reaches the API and web, anyone reaches the link port,
and only the monitoring namespace reaches the ops port. `networkPolicy.daemons.enabled=true` is a policy of its own, for
the pods that agents work in ([below](#limit-coordinator-and-worker-pods)). Name those namespaces and your cluster's real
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
  daemons:
    enabled: true
```

`clusterCIDRs` defaults to the three private ranges. If your cluster uses other ranges, set them:
otherwise pods in those ranges stay reachable on port 443. With `database.existingSecret`, also set
`networkPolicy.database` (`cidr` or `podSelector`), because the chart cannot read the Secret's URL.

### Limit coordinator and worker pods

An agent reads issues, web pages and code that other people wrote, and a text in them can try to make it act against you. With
`networkPolicy.daemons.enabled=true` such an agent cannot get from its pod to your private network, the cluster or the cloud's
metadata address. The setting is off until you choose it, and while it is off and the chart makes daemon pods (the
provisioner is on), the notes after an install or upgrade warn. It does
not need `networkPolicy.enabled`, and turning it on or off, or changing its exceptions, restarts no pod.

It covers every daemon pod the orchestrator makes: coordinators, workers, the daemon made by itself and those an owner adds. All follow
the same rules:

| A daemon pod may connect to | On |
|---|---|
| the cluster's DNS (`networkPolicy.dns`) | port 53, UDP and TCP |
| the orchestrator | its daemon link and enrollment ports only |
| public IPv4 addresses | TCP port 443 |
| what an exception names | the ports it names |

Everything else is blocked, among it:

- the private and shared ranges `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `100.64.0.0/10` and `169.254.0.0/16`, on every
  port. No setting takes one off this list. The ranges in `networkPolicy.clusterCIDRs` are blocked besides: if your cluster gives its
  pods or services addresses that look public, name them there. So the database, other pods, the client API, machines in your
  network and the cloud's metadata address are out of reach;
- every other port of a public address: Git over SSH (use HTTPS), plain HTTP on port 80, HTTP/3 (UDP 443);
- DNS servers outside the cluster;
- IPv6, on every port;
- connections from other pods **to** a daemon pod, those of another worker included.

#### Name a service that they need

A Git server or a package registry in your network needs an exception:

```yaml
networkPolicy:
  daemons:
    enabled: true
    exceptions:
      - podLabels: {app.kubernetes.io/name: gitea}   # pods in the cluster, by their own labels
        namespace: tools                             # left out: the namespace of the daemon pods
        ports: [3000]                                # TCP
      - cidr: 192.168.1.20/32                        # an address, or a range of them; IPv6 works too
        ports: [443, {port: 53, protocol: UDP}, {port: 8000, endPort: 8010}]
```

- For pods, give the port **the pods listen on**. It can differ from the port of the Service in front of them.
- An entry that is not valid stops the install or upgrade with a message that names it, counted from 0:
  `networkPolicy.daemons.exceptions[0]: …`.
- An exception is for all daemon pods. A wide one is your choice: every address on every port is accepted.

Two setups do not work without one:

- **DNS on an address of the node** (NodeLocal DNSCache, often `169.254.20.10`): name that address with port 53, once as
  `53` and once as `{port: 53, protocol: UDP}`.
- **An orchestrator that daemon pods reach from outside the cluster**, at a private address or on a port other than 443: name that address
  and port. A public name that leads to a private address counts as private.

#### Check that it works

A cluster whose network does not enforce NetworkPolicy accepts the policy and ignores it. So check it after you turned it on, and after a change to the
cluster's network. This needs Helm 3.18 or newer; put your release and namespace in the place of the two `micold`:

```sh
out=$(helm test micold -n micold --timeout 1m 2>&1); rc=$?; printf '%s\n' "$out"; [ $rc = 0 ] || case $out in *"NOT RESTRICTED"": a daemon pod"*) ;; *) echo "THE TEST DID NOT WORK";; esac; (exit $rc)
```

It starts a few small pods in the namespace of the daemon pods, for up to three minutes, and removes them. It tries to connect to another pod
on port 8080: an ordinary pod must get through, and a pod with the label of the daemon pods must not. No daemon is touched.

| It ends with | It means |
|---|---|
| exit status 0 | daemon pods are restricted |
| a line that starts with `NOT RESTRICTED: a daemon pod` | they are not: the policy is off or was deleted, the cluster's network does not enforce it, or an exception opens port 8080 of the pods |
| a line that starts with `THE TEST DID NOT WORK` | nothing is known: a test pod did not start or did not finish, or the pod they connect to did not answer |

The check does not try the blocked ranges on port 443.

#### What it does not stop

- **Public sites.** An agent can still send data to any public address on port 443, GitHub among them, and in DNS lookups.
  The policy filters addresses, not names: it cannot allow one site and block another.
- **The pod's node.** Kubernetes promises nothing about a pod and the node it runs on. In our tests, on Calico and on
  kind's own network, a daemon pod cannot connect to its node, but a process on the node can connect to a port of the pod. Another
  network may let the pod through to its node.
- **Connections that are already open** when you turn the policy on. They can last until they close; new ones are refused.
- **The first moments of a pod.** On some networks the policy reaches a new pod a little after it starts.
- **Daemons outside the namespace of the daemon pods**: those you run yourself, in other pods or on other machines.

## Monitor it

With the Prometheus Operator installed, `serviceMonitor.enabled=true` scrapes the orchestrator's
`/metrics` on the ops port every `serviceMonitor.interval` (30s). Add `serviceMonitor.labels` if your
Prometheus selects ServiceMonitors by label. Without the CRD the install fails and names it.

## Run the database with CloudNativePG

With the CloudNativePG operator installed, set `state.mode=postgres` and `cloudnativepg.enabled=true`
(`cloudnativepg.instances`, `cloudnativepg.storage.size`). The chart creates a `Cluster` and the
orchestrator reads the URL from the Secret CloudNativePG generates, so `database.existingSecret` stays
empty. Use exactly one of `postgres.enabled`, `database.existingSecret` and `cloudnativepg.enabled`.

## Shutdown and the grace period

When Kubernetes stops the pod it sends `SIGTERM` and, after `terminationGracePeriodSeconds`
(`orchestrator.terminationGracePeriodSeconds`, 30 s by default), `SIGKILL`. The orchestrator drains
on `SIGTERM` and exits by 25 s after it, so it always leaves before the kill: readiness fails at
once, clients and daemons are told to reconnect, writes in flight finish, and a peer or a write that
will not finish is cut off at 25 s. If you raise the value above 30, the orchestrator still exits at
25 s; keep it above 25 so the forced exit is the orchestrator's, not Kubernetes'. What each peer
sees is in [Orchestrator mode](orchestrator-mode.md#stopping-it-sigterm).

## Upgrade

```bash
helm upgrade <release> deploy/helm/micold -n <namespace> -f values.yaml --set image.tag=<version>
```

A pinned `daemons.image` or template `image` has to be changed to the new version in the same
upgrade, or the daemons keep the old one.

The orchestrator is one replica with the `Recreate` strategy: Kubernetes stops the old pod before it
starts the new one, so the web UI and the daemon links are down for the length of the restart (a
daemon reconnects by itself). This is deliberate. The orchestrator takes an exclusive lock on its
data directory (and on the database) and must not run twice
([the pod being replaced](orchestrator-storage.md#the-pod-being-replaced)); a rolling update would
start the new pod beside the old one and leave it waiting for the lock. While the new pod waits,
`/healthz` answers and `/readyz` does not.

The new build brings the database schema forward on start. It refuses a database from a newer
build, so a downgrade needs the backup from before the upgrade:
[Back up and restore](orchestrator-storage.md#back-up-and-restore). Take that backup before you
upgrade. The Secrets and the link and enrollment certificates stay as they are; a change to a Secret
needs the `rollout restart` described above.
