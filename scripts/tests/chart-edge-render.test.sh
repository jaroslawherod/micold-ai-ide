#!/usr/bin/env bash
# The micold-edge chart's rendered objects and required values (#2051 US1, FR-001, FR-003;
# contracts/edge-chart.md): only the whitelisted kinds, no inbound route, no Service by default,
# read-only RBAC, and a render that fails whole (no partial release) when a required value is
# missing. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="$ROOT/deploy/helm/micold-edge"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

BASE=(--set controlSite.linkUrl=wss://control.example:8443 --set controlSite.enrollUrl=https://control.example:8444
  --set controlSite.caPin=abcd1234 --set enrollment.secretName=edge-token --set edge.name=acme
  --set grafana.url=https://grafana.example --set grafana.tokenSecret=grafana-token)

# kinds <file>: the sorted unique `kind:` values, one line.
kinds() { sed -n 's/^kind: //p' "$1" | sort -u | tr '\n' ' ' | sed 's/ $//'; }

# role_verbs <file>: every verb listed under a `verbs:` key of a Role or ClusterRole, unique.
role_verbs() {
  awk '
    /^ +verbs:/ { inv = 1; next }
    inv && /^      - / { sub(/^ +- /, ""); gsub(/"/, ""); print; next }
    { inv = 0 }
  ' "$1" | sort -u | tr '\n' ' ' | sed 's/ $//'
}

if render default "${BASE[@]}"; then
  d="$work/default.yaml"
  allowed=" ConfigMap Deployment NetworkPolicy Role RoleBinding ServiceAccount "
  bad=""
  for k in $(kinds "$d"); do case "$allowed" in *" $k "*) ;; *) bad="$bad $k" ;; esac; done
  [ -z "$bad" ] && ok "only whitelisted kinds render" || fail "only whitelisted kinds render (got:$bad)"
  refute "no Ingress, HTTPRoute or TLSRoute" "$d" '^kind: (Ingress|HTTPRoute|TLSRoute|Gateway)$'
  refute "no Service in the default render" "$d" '^kind: Service$'
  refute "no NodePort or LoadBalancer" "$d" '(NodePort|LoadBalancer)'
  refute "no hostNetwork or hostPort" "$d" '(hostNetwork: true|hostPort:)'
  check "a Deployment renders" "$d" '^kind: Deployment$'
  check "a NetworkPolicy denies ingress" "$d" '^ +- Ingress$'
  refute "the NetworkPolicy allows no ingress rule" "$d" '^ +ingress:'
  check "the tunnel client runs micold-daemon edge" "$d" '^ +- edge$'
  check "the tunnel client image is the micold image" "$d" 'image: "?ghcr\.io/jaroslawherod/micold-orchestrator:'
  check "grafana is pinned by tag and digest" "$d" 'image: "?docker\.io/grafana/mcp-grafana:2\.7\.0@sha256:[0-9a-f]{64}"?'
  check "kubernetes MCP is pinned by tag and digest" "$d" 'image: "?quay\.io/containers/kubernetes_mcp_server:v0\.2\.0@sha256:[0-9a-f]{64}"?'
  check "kubernetes MCP is read-only by default" "$d" '^ +- --read-only$'
  check "grafana MCP disables writes by default" "$d" '^ +- --disable-write$'
  check "grafana listens on loopback" "$d" '127\.0\.0\.1:8000'
  check "the enrollment token is a Secret reference" "$d" 'secretName: \"?edge-token\"?'
  refute "no token value in the render" "$d" '(token|secret): ?"?[A-Za-z0-9+/=]{20,}'
  v="$(role_verbs "$d")"
  [ -n "$v" ] && [ -z "$(tr ' ' '\n' <<<"$v" | grep -vxE 'get|list|watch')" ] && ok "Role verbs are a subset of get,list,watch ($v)" || fail "Role verbs are a subset of get,list,watch (got: $v)"
  check "the Role is in the release namespace" "$d" '^kind: Role$'
  refute "no ClusterRole by default" "$d" '^kind: ClusterRole'
else
  fail "base values render ($(cat "$work/default.yaml.err" 2>/dev/null; cat "$work/default.err"))"
fi

# Namespaces: one Role and RoleBinding each, in that namespace.
if render ns "${BASE[@]}" --set 'kubernetes.namespaces={app,data}'; then
  n="$(grep -c '^kind: Role$' "$work/ns.yaml")"
  [ "$n" = 2 ] && ok "one Role per allowed namespace" || fail "one Role per allowed namespace (got $n)"
  check "Role in namespace data" "$work/ns.yaml" '^  namespace: data$'
fi

# Cluster-wide: only with the acknowledgement; read verbs only.
rejects "clusterWide without acknowledgeClusterWide fails" cw 'acknowledgeClusterWide' "${BASE[@]}" --set kubernetes.clusterWide=true
if render cwack "${BASE[@]}" --set kubernetes.clusterWide=true --set kubernetes.acknowledgeClusterWide=true; then
  check "acknowledged clusterWide renders a ClusterRole" "$work/cwack.yaml" '^kind: ClusterRole$'
  check "acknowledged clusterWide renders a ClusterRoleBinding" "$work/cwack.yaml" '^kind: ClusterRoleBinding$'
  [ "$(role_verbs "$work/cwack.yaml")" = "get list watch" ] && ok "ClusterRole verbs are get,list,watch" || fail "ClusterRole verbs are get,list,watch"
fi

# Write opt-in: allowWrite alone grants no verb; writeVerbs does, in a namespaced Role only.
if render aw "${BASE[@]}" --set kubernetes.allowWrite=true; then
  refute "allowWrite drops --read-only" "$work/aw.yaml" '^ +- --read-only$'
  [ "$(role_verbs "$work/aw.yaml")" = "get list watch" ] && ok "allowWrite alone adds no RBAC verb" || fail "allowWrite alone adds no RBAC verb"
fi
if render wv "${BASE[@]}" --set kubernetes.allowWrite=true --set 'kubernetes.writeVerbs={patch}'; then
  check "writeVerbs adds the verb" "$work/wv.yaml" '^ +- patch$'
fi
if render gw "${BASE[@]}" --set grafana.allowWrite=true; then
  refute "grafana.allowWrite drops --disable-write" "$work/gw.yaml" '^ +- --disable-write$'
fi
if render nograf --set controlSite.linkUrl=wss://c:8443 --set controlSite.enrollUrl=https://c:8444 \
  --set controlSite.caPin=ab --set enrollment.secretName=t --set edge.name=acme --set grafana.enabled=false; then
  refute "grafana disabled renders no grafana container" "$work/nograf.yaml" 'mcp-grafana'
fi

# Required values: each missing one fails, naming the value.
rejects "missing enrollment secret fails" nosecret 'secretName|enrollment' "${BASE[@]}" --set enrollment.secretName=
rejects "missing edge name fails" noname 'edge' "${BASE[@]}" --set edge.name=
rejects "missing linkUrl fails" nolink 'linkUrl' "${BASE[@]}" --set controlSite.linkUrl=
rejects "missing caPin fails" nopin 'caPin' "${BASE[@]}" --set controlSite.caPin=
rejects "a ws:// link URL fails" wslink 'linkUrl' "${BASE[@]}" --set controlSite.linkUrl=ws://insecure:8443
rejects "an invalid edge name fails" badname 'edge' "${BASE[@]}" --set edge.name=a--b
rejects "grafana without a token Secret fails" notok 'tokenSecret' "${BASE[@]}" --set grafana.tokenSecret=

# Empty values: the render fails and emits nothing (no partial release).
if render empty; then
  fail "empty values must be refused"
elif [ ! -s "$work/empty.yaml" ]; then
  ok "empty values fail without any rendered object"
else
  fail "empty values fail without any rendered object (output not empty)"
fi

finish chart-edge-render
