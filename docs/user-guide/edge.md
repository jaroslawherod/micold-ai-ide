# A customer edge: read-only Grafana and Kubernetes tools in a remote cluster

A customer edge lets the AI in your sessions read a customer's Grafana and Kubernetes cluster
without any inbound port on that cluster. The `micold-edge` Helm chart (`deploy/helm/micold-edge`)
runs a tunnel client that dials your control site (the orchestrator's link listener) and two MCP
servers beside it. Sessions reach the servers as `edge/<name>/grafana` and `edge/<name>/kubernetes`.

Everything is read-only unless you change a value on purpose. The cluster's own RBAC is the
boundary: the MCP servers' read-only flags are a second layer.

## Before you install

On the control site, in the namespace of the orchestrator release:

1. Turn on the Edge controller: `orchestrator.edgeController.enabled=true`. The chart then adds
   `--edge-controller`, a ServiceAccount and a namespaced `Role` on `edges` and `edges/status` (see
   [installing the orchestrator in a Kubernetes cluster](kubernetes-install.md)). It also needs
   `orchestrator.enroll.enabled=true` and `link.enabled=true`.
2. Create the `Edge` resource. Its name is the edge's identity and cannot change:

```yaml
apiVersion: micold.dev/v1
kind: Edge
metadata:
  name: acme
spec:
  customer: Acme Corp
  servers: [grafana, kubernetes]
```

3. Mint a one-time enrollment token for that existing `Edge` name. A second enrollment for a name
   that already holds a certificate is refused, and so is a name that a daemon already uses.

## Install on the customer cluster

Store the token in a Secret; the chart only references it, and no secret goes into `values.yaml`:

```sh
kubectl -n micold-edge create secret generic edge-enrollment --from-literal=token=<token>
kubectl -n micold-edge create secret generic edge-grafana --from-literal=token=<grafana service-account token>
helm install edge deploy/helm/micold-edge -n micold-edge --create-namespace \
  --set controlSite.linkUrl=wss://control.example.com:8443 \
  --set controlSite.enrollUrl=https://control.example.com:8444 \
  --set controlSite.caPin=<CA SHA-256 fingerprint> \
  --set enrollment.secretName=edge-enrollment \
  --set edge.name=acme \
  --set grafana.url=https://grafana.acme.example \
  --set grafana.tokenSecret=edge-grafana
```

The chart refuses to render without `controlSite.linkUrl`, `controlSite.enrollUrl`,
`controlSite.caPin`, `enrollment.secretName` and `edge.name`, so a bad install leaves nothing
behind. The edge is online when `kubectl get edge acme` on the control site shows `Online`.

## Values

| Value | Default | Meaning |
|---|---|---|
| `controlSite.linkUrl`, `.enrollUrl`, `.caPin` | none | link endpoint (`wss://`), enrollment endpoint (`https://`), CA fingerprint; all required |
| `enrollment.secretName`, `.secretKey` | none, `token` | Secret holding the one-time token |
| `edge.name` | none | the `Edge` name |
| `grafana.enabled`, `.url`, `.tokenSecret` | true, none, none | URL and token Secret required when enabled |
| `grafana.allowWrite` | false | false runs `mcp-grafana` with `--disable-write` |
| `kubernetes.enabled` | true | the Kubernetes MCP server |
| `kubernetes.namespaces` | the release namespace | one read-only `Role` and `RoleBinding` each |
| `kubernetes.clusterWide`, `.acknowledgeClusterWide` | false | a read-only `ClusterRole`; refused unless both are true |
| `kubernetes.allowWrite`, `.writeVerbs` | false, none | drops `--read-only`; RBAC write verbs come only from `writeVerbs` |
| `mcp.callTimeoutSeconds` | 60 | how long the edge waits for one MCP server call before it answers with an error; at most 70, since the control site gives up on a call after 75 s |

## What it renders, and what it does not

A `Deployment` (tunnel client plus MCP sidecars on `127.0.0.1`), `ServiceAccount`, `ConfigMap`, a
`NetworkPolicy` that denies all ingress, and `Role`/`RoleBinding` or `ClusterRole`/`ClusterRoleBinding`.
No `Service`, `Ingress`, `HTTPRoute` or `TLSRoute` renders, so nothing listens for a connection from
outside the pod. Every rule grants `get`, `list` and `watch` only, and never `secrets`.

## Read-only by default

`kubernetes.allowWrite=true` removes `--read-only` but grants no verb: the cluster still refuses a
write until you also list verbs in `kubernetes.writeVerbs` (for example `[patch]`), which applies to
namespaced Roles only. A cluster-wide role is always read-only. Test a change by asking the AI to
write and expecting the cluster to answer `forbidden`.

## Using an edge's MCP servers from a session

Once an edge shows `Online`, every task the orchestrator hands to a daemon that relays MCP gets the
edge's servers too. A server is named `edge/<edge>/<server>` (for example `edge/acme/kubernetes`);
the session's relay lists it as `edge-<edge>-<server>`, so the AI sees its tools as
`mcp__micold-edge-<edge>-<server>__<tool>` (for example `mcp__micold-edge-acme-kubernetes__pods_list`).
The grant behind it lasts for the task only: when the task ends it stops working.

A call travels from the session's relay to the orchestrator's `/v1/edge-mcp/<edge>/<server>`
endpoint, over the edge's link, to the MCP server on `127.0.0.1` in the edge pod, and back. Daemons
reach that endpoint at `http://127.0.0.1:<API port>` of the orchestrator unless
`MICOLD_EDGE_MCP_URL` on the orchestrator names another address (set it when daemons run elsewhere).

| What the session sees | Why |
|---|---|
| error `-32001`, `edge "<edge>" is offline` | the edge's link is down, or dropped while the call waited. The `Edge` shows `Offline`. Once the link is back, the next call works without restarting the session. |
| error `-32002` naming the server | the MCP server in the edge pod failed or did not answer within `mcp.callTimeoutSeconds` (`MICOLD_EDGE_CALL_TIMEOUT_SECONDS` in the pod) |
| a tool result saying `forbidden` | a write the Kubernetes server's read-only role does not allow ([Read-only by default](#read-only-by-default)) |

Both servers start read-only: `mcp-grafana` with `--disable-write`, the Kubernetes server with
`--read-only` and a role that grants `get`, `list` and `watch`. Writes are an explicit opt-in per
server in the chart values (`grafana.allowWrite`; `kubernetes.allowWrite` plus `writeVerbs`).
