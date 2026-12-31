# Install in a cluster

The Helm chart `deploy/helm/micold` installs the orchestrator, the web client and the daemons it makes. It
needs Kubernetes 1.30 or newer. The chart's `README.md` lists every value.

## Install and upgrade

1. Apply the CRDs, on every install and upgrade (Helm does not upgrade them):

   ```sh
   kubectl apply --server-side -f deploy/helm/micold/crds/
   ```

2. Make the Secrets and a `values.yaml` (below).
3. Install:

   ```sh
   helm upgrade --install micold deploy/helm/micold -n micold --create-namespace -f values.yaml
   ```

To upgrade, back up the database (an older build refuses a newer one), repeat the steps with the new
`image.tag`, and move pinned `daemons.image` values with it.

Daemon pods are made when `state.mode: postgres`, `orchestrator.enroll.enabled`, `link.enabled` and a CA
Secret are set. Otherwise the install notes say what is missing.

## Secrets

No secret value goes into `values.yaml`. Create each Secret yourself and name it in the values.

| Value | Secret keys |
|---|---|
| `orchestrator.auth.secret` | OAuth client secrets, optionally `bootstrap-code` |
| `orchestrator.ca.secret` | `ca.key`, `ca.crt` |
| `link.tls.secret` | `tls.crt`, `tls.key`, signed by that CA |
| `orchestrator.signingKey.secret` | `signing-key.pem` (optional) |

After you change a Secret, run `kubectl rollout restart deployment/micold-orchestrator`.

## Back up the certificate authority

Every daemon trusts the orchestrator's CA; lose its key and each daemon has to be enrolled again. Keep a copy
of the CA Secret (outside a cluster: `<data_dir>/ca/`, modes `0700` and `0600`) and of the database. To
restore, put both back, the database from the same time or later. If the key leaks, make a new CA and enroll
every daemon again.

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

Set `gateway.enabled`, `gateway.host` and `gateway.parentRefs` (Gateway API), or `ingress.enabled`,
`ingress.host` and `ingress.className`. The client keeps a WebSocket on `/api/ws`, so raise the proxy
timeouts (`gateway.backendTrafficPolicy.enabled` with Envoy Gateway, the `proxy-read-timeout` and
`proxy-send-timeout` annotations with ingress-nginx). Certificates: `certManager.gateway.enabled` and
`certManager.link.enabled`.

## Database

Set `state.mode=postgres` with one of `postgres.enabled`, `database.existingSecret` or
`cloudnativepg.enabled` (needs the CloudNativePG operator).

## Daemons

Daemons dial the orchestrator on the link listener (`link.enabled`, port 8443; a `LoadBalancer` Service, or
`link.tlsRoute`). Set `daemons.image` to the [daemon image](kubernetes-daemons.md), or an `image` on each
template.

A coordinator has one pod and each worker one more. Default limits: a coordinator 1 CPU and 2 GiB, a worker
4 CPU and 6 GiB, both with a 5 GiB volume. A worker with no room waits. Change
`daemonTemplates.default.roles` and `maxInstances`, and count them in any `ResourceQuota`. `workerLimits`
bounds what a project may ask for.

### Daemons you run yourself

`deploy/examples/daemon-statefulset.yaml` runs daemons apart from the chart. Each replica enrolls once with a
one-time token. Their settings are in [daemon configuration](daemon-configuration.md).

1. Turn on `link.enabled` and `orchestrator.enroll.enabled`.
2. Make one token per replica and store them in a Secret, one key `token-<ordinal>` each.
3. Set `daemonExample.caSha256` to `openssl x509 -in ca.crt -outform DER | sha256sum`.
4. Replace `REPLACE-TAG` with your release and `kubectl apply` the file.

To make a token, sign in to the web client as the owner and run this in the browser's developer console
(`revoke_daemon` takes a daemon away again):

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

## Restrict the network

On a cluster that enforces NetworkPolicy (Calico, Cilium, kind 0.24 or newer), set
`networkPolicy.enabled=true`, name your pod and service ranges in `networkPolicy.clusterCIDRs`, and the
gateway and monitoring namespaces in `networkPolicy.gateway` and `networkPolicy.monitoring`.

### Limit coordinator and worker pods

An agent reads text that other people wrote, and a text can try to make it act against you. With
`networkPolicy.daemons.enabled=true` its pod reaches only the cluster's DNS, the orchestrator, public IPv4
addresses on TCP 443 and your exceptions. Private ranges, `clusterCIDRs`, other ports, IPv6 and other pods
are blocked. It can still send data to any public site on port 443.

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

Exit status 0 means daemon pods are restricted; `NOT RESTRICTED: a daemon pod` means they are not.

## A customer edge

The chart `deploy/helm/micold-edge` gives sessions read-only Grafana and Kubernetes tools in another
cluster, with no inbound port there. On the control site set `orchestrator.edgeController.enabled=true`,
create an `Edge` resource and a one-time token for it; then install the chart on the other cluster. Its
`README.md` lists the values.

## Monitoring

`ops.enabled` (on by default) exposes `/metrics`; `serviceMonitor.enabled=true` adds a ServiceMonitor.
