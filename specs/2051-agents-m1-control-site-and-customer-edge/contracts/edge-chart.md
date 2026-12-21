# Contract: `micold-edge` chart

## Values (required marked *)

| Key | Default | Rule |
|---|---|---|
| `controlSite.linkUrl`* | none | `wss://` link endpoint of the control site |
| `controlSite.enrollUrl`*, `controlSite.caPin`* | none | enrollment endpoint and CA fingerprint (#1729) |
| `enrollment.secretName`*, `enrollment.secretKey` | none, `token` | Secret holding the one-time token; empty or missing fails render |
| `edge.name`* | none | `EdgeName` |
| `grafana.enabled`, `grafana.url`, `grafana.tokenSecret`, `grafana.allowWrite` | true, none, none, false | when enabled `url` and `tokenSecret` required |
| `kubernetes.enabled`, `kubernetes.namespaces`, `kubernetes.clusterWide`, `kubernetes.allowWrite` | true, `[release ns]`, false, false | `clusterWide` only with `kubernetes.acknowledgeClusterWide=true`; read verbs only either way; `allowWrite` adds no RBAC verbs unless `kubernetes.writeVerbs` is also set |
| `runners.enabled` | false | optional runner Deployment (empty in M1 beyond the toggle and schema) |
| `images.*` | pinned tag+digest | R2 |

## Rendered objects (the only kinds allowed)

`Deployment` (tunnel client; one per enabled MCP server), `ServiceAccount`, `Role`/`RoleBinding` (one per allowed namespace) or `ClusterRole`/`ClusterRoleBinding` (read-only), `NetworkPolicy` (deny ingress), `ConfigMap`, `Secret` references only. Cluster-internal `Service` (type ClusterIP) is allowed only for the loopback-to-pod MCP hop and is asserted not to be `NodePort`/`LoadBalancer`; no `Ingress`, `HTTPRoute`, `TLSRoute`. The MCP servers listen on `127.0.0.1` in the tunnel client's pod (sidecars), so in the default render no Service exists at all.

## Tests (`scripts/tests/chart-edge-*.test.sh`)

kinds whitelist; no Service of type other than ClusterIP; every Role rule verbs subset of `get,list,watch`; missing enrollment secret fails; `clusterWide` without acknowledgement fails.
