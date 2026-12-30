# Install in a cluster

The Helm chart `deploy/helm/micold` installs the orchestrator, the web client and the daemons it makes. It
needs Kubernetes 1.30 or newer. The chart's `README.md` lists every value.

## Install

1. Apply the CRDs, on every install and upgrade (Helm does not upgrade them):

   ```sh
   kubectl apply --server-side -f deploy/helm/micold/crds/
   ```

2. Make the Secrets (below) and a `values.yaml`.
3. Install:

   ```sh
   helm upgrade --install micold deploy/helm/micold -n micold --create-namespace -f values.yaml
   ```

Daemon pods are made (the provisioner is on) when `state.mode: postgres`, `orchestrator.enroll.enabled`,
`link.enabled` and a CA Secret are set. Otherwise the install notes say what is missing.

## Secrets

No secret value goes into `values.yaml`. Create each Secret yourself and name it in the values.

| Value | Secret keys |
|---|---|
| `orchestrator.auth.secret` | OAuth client secrets, optionally `bootstrap-code` |
| `orchestrator.ca.secret` | `ca.key`, `ca.crt` |
| `link.tls.secret` | `tls.crt`, `tls.key`, signed by that CA |
| `orchestrator.signingKey.secret` | `signing-key.pem` (optional) |

After you change a Secret, run `kubectl rollout restart deployment/micold-orchestrator`.
Back up [the certificate authority](orchestrator-ca.md) too.

## Sign-in

Make an OAuth app at GitHub or Google with the callback `https://<host>/auth/callback`, then:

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

Create the first account with the bootstrap code (in the orchestrator's log, or the Secret key named in
`orchestrator.auth.bootstrapCodeFile`), then invite others in the web client.

## Reach the web client

Set `gateway.enabled=true`, `gateway.host` and `gateway.parentRefs` (Gateway API), or `ingress.enabled=true`,
`ingress.host` and `ingress.className`. The client keeps a WebSocket open on `/api/ws`, so raise the proxy
timeouts: `gateway.backendTrafficPolicy.enabled=true` with Envoy Gateway, or the
`proxy-read-timeout` and `proxy-send-timeout` annotations with ingress-nginx. Certificates:
`certManager.gateway.enabled=true` and `certManager.link.enabled=true`.

## Daemons

Daemons dial the orchestrator on the link listener (`link.enabled`, port 8443; a `LoadBalancer` Service, or
`link.tlsRoute`). Set `daemons.image` to the daemon image, or an `image` on each template.

A coordinator has one pod and each worker one more. Default limits: a coordinator 1 CPU and 2 GiB, a worker
4 CPU and 6 GiB, both with a 5 GiB volume. A worker needs one node with that room free; when there is none,
it waits. Change `daemonTemplates.default.roles` and `maxInstances`, and count them in any `ResourceQuota`.
`workerLimits` bounds what a project may ask for.

### Daemons you run yourself

`deploy/examples/daemon-statefulset.yaml` runs daemons apart from the chart. Each replica enrolls once with a
one-time token and keeps its certificate on its volume.

1. Turn on `link.enabled` and `orchestrator.enroll.enabled`.
2. Make one token per replica with the client API request `create_enrollment_token` (owner only) and store
   them in a Secret, one key `token-<ordinal>` each.
3. Set `daemonExample.caSha256` to `openssl x509 -in ca.crt -outform DER | sha256sum`, where `ca.crt` is the
   one you put in the `orchestrator.ca.secret` Secret.
4. Replace `REPLACE-TAG` with your release and `kubectl apply` the file.

`revoke_daemon` takes a daemon away again.

To make a token, sign in to the web client as the owner and run this in the browser's developer console on
that page:

```js
const api = location.origin;
const reply = await fetch(`${api}/auth/refresh`, { method: "POST", credentials: "include" });
const { access_token } = await reply.json();
const socket = new WebSocket(`${api.replace("http", "ws")}/api/ws`);
socket.onopen = () => {
  socket.send(JSON.stringify({ type: "auth", token: access_token }));
  socket.send(JSON.stringify({ id: 1, type: "create_enrollment_token", ttl_seconds: 3600, label: "build box" }));
};
socket.onmessage = ({ data }) => console.log(data);
```

## Database

Set `state.mode=postgres` with one of: `postgres.enabled`, `database.existingSecret`, or
`cloudnativepg.enabled` (with the CloudNativePG operator). Outside the chart, an orchestrator uses
`[database] url_file` in its `daemon.toml`, or a local SQLite file when it listens on loopback only.

Back up the database before each upgrade: a newer database is refused by an older build.

## Restrict the network

Set `networkPolicy.enabled=true` on a cluster whose network enforces NetworkPolicy (Calico, Cilium, or
kind's own since kind 0.24). Name your pod and service ranges in `networkPolicy.clusterCIDRs`, and the
gateway and monitoring namespaces in `networkPolicy.gateway` and `networkPolicy.monitoring`.

### Limit coordinator and worker pods

An agent reads text that other people wrote, and a text can try to make it act against you. With
`networkPolicy.daemons.enabled=true` its pod can reach only:

| Where | On |
|---|---|
| the cluster's DNS | port 53 |
| the orchestrator | its link and enrollment ports |
| public IPv4 addresses | TCP 443 |
| what an exception names | the ports it names |

The private ranges, `clusterCIDRs`, other ports, IPv6 and other pods are blocked. A service in your network
needs an exception:

```yaml
networkPolicy:
  daemons:
    enabled: true
    exceptions:
      - podLabels: {app.kubernetes.io/name: gitea}   # pods in the cluster
        namespace: tools
        ports: [3000]
      - cidr: 192.168.1.20/32                        # an address or range
        ports: [443, {port: 53, protocol: UDP}]
```

A NodeLocal DNS cache (often `169.254.20.10`) needs an exception for port 53, TCP and UDP.

Check that it works (Helm 3.18 or newer; put your release and namespace in place of `micold`):

```sh
out=$(helm test micold -n micold --timeout 1m 2>&1); rc=$?; printf '%s\n' "$out"; [ $rc = 0 ] || case $out in *"NOT RESTRICTED"": a daemon pod"*) ;; *) echo "THE TEST DID NOT WORK";; esac; (exit $rc)
```

Exit status 0 means daemon pods are restricted; `NOT RESTRICTED: a daemon pod` means they are not. An agent
can still send data to any public site on port 443.

## A customer edge

The chart `deploy/helm/micold-edge` gives sessions read-only Grafana and Kubernetes tools in another
cluster, with no inbound port there. On the control site set `orchestrator.edgeController.enabled=true`,
create an `Edge` resource and a one-time token for it; then install the chart on the other cluster with
`controlSite.linkUrl`, `controlSite.enrollUrl`, `controlSite.caPin`, `enrollment.secretName` and
`edge.name`. Its `README.md` lists the values.

## Monitoring and upgrade

`ops.enabled` (on by default) exposes `/metrics`; `serviceMonitor.enabled=true` adds a ServiceMonitor.

To upgrade, apply the CRDs, then:

```sh
helm upgrade micold deploy/helm/micold -n micold -f values.yaml --set image.tag=<version>
```

Change pinned `daemons.image` values to the new version too. The orchestrator is one replica: the web client
and daemon links drop for the restart and reconnect.
