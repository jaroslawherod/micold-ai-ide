# micold-edge Helm chart

A Micold customer edge (#2051): a tunnel client (`micold-daemon edge`, the micold image) that
enrolls with and dials the control site, with read-only Grafana (`grafana/mcp-grafana`) and
Kubernetes (`containers/kubernetes-mcp-server`) MCP servers as sidecars on `127.0.0.1`. No inbound
port. Guide: `docs/admin-guide/kubernetes-install.md` ("A customer edge"). Contract: `specs/2051-agents-m1-control-site-and-customer-edge/contracts/edge-chart.md`.

```sh
helm install edge deploy/helm/micold-edge -n micold-edge --create-namespace -f my-values.yaml
```

Required: `controlSite.{linkUrl,enrollUrl,caPin}`, `enrollment.secretName`, `edge.name`, and
`grafana.{url,tokenSecret}` unless `grafana.enabled=false`. `values.yaml` lists every value.

## Rendered objects

`Deployment`, `ServiceAccount`, `ConfigMap`, `NetworkPolicy` (deny ingress), and per allowed namespace
a `Role` and `RoleBinding` (or a `ClusterRole` and `ClusterRoleBinding` behind
`kubernetes.clusterWide` and `kubernetes.acknowledgeClusterWide`). No `Service`, `Ingress`,
`HTTPRoute` or `TLSRoute`. Role verbs are `get`, `list`, `watch`, plus `kubernetes.writeVerbs` only
when `kubernetes.allowWrite=true`. The enrollment token and Grafana token are Secret references.

## Images

Pinned by tag and digest (research R2, checked 2026-12-11):

| Image | Tag | Digest |
|---|---|---|
| `docker.io/grafana/mcp-grafana` | `2.7.0` | `sha256:e01df3c489fd9efcc93c768b0bcc6db7d4884e2b814bd64a7c61f97f8249d67b` |
| `quay.io/containers/kubernetes_mcp_server` | `v0.2.0` | `sha256:2435ffc744a763df4df29369b222ff4dac98a23ac10493ecf464b7ececd483e0` |

The tunnel client uses `image.repository` (the micold orchestrator image) at the chart's `appVersion`.

## Tests

`scripts/tests/chart-edge-render.test.sh`; `ci/*.yaml` are the lint and kubeconform scenarios.
