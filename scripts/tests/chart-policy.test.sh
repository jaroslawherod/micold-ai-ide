#!/usr/bin/env bash
# Network policy, ServiceMonitor and CloudNativePG of the micold chart (#1740 M4: FR-006, FR-007,
# FR-014, US4-1..4). Render checks only; enforcement on a real CNI is the kind policy job (M5).
# Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

# named <file> <kind> <name suffix>: the document of that kind named micold<suffix>, empty when absent.
named() {
  awk -v kind="kind: $2" -v want="name: micold$3" '
    BEGIN { RS = "\n---\n" }
    (index($0, "\n" kind "\n") || index($0, kind "\n") == 1) && index($0, "\n  " want "\n") { print; exit }
  ' "$1"
}

API=(--set orchestrator.api.enabled=true --set orchestrator.api.bindAll=true
  --set-string orchestrator.auth.config='[auth.providers.github]
client_id = "x"')
NP=(--set networkPolicy.enabled=true
  --set networkPolicy.gateway.namespaceSelector.matchLabels.team=gw
  --set networkPolicy.monitoring.namespaceSelector.matchLabels.team=mon)
PG=(--set state.mode=postgres --set postgres.enabled=true)

# --- NetworkPolicy (FR-006, US4-1, US4-2, R9) --------------------------------------------------
render npoff "${API[@]}" --set web.enabled=true
refute "no NetworkPolicy under the defaults" "$work/npoff.yaml" '^kind: NetworkPolicy$'

if render np "${NP[@]}" "${API[@]}" "${PG[@]}" --set web.enabled=true --set link.enabled=true --set link.tls.secret=lt \
  --set orchestrator.ca.secret=ca --set orchestrator.enroll.enabled=true; then
  named "$work/np.yaml" NetworkPolicy -orchestrator >"$work/np.orch"
  named "$work/np.yaml" NetworkPolicy -web >"$work/np.web"
  check "orchestrator policy exists" "$work/np.orch" 'kind: NetworkPolicy'
  check "orchestrator policy selects the orchestrator pod" "$work/np.orch" 'app.kubernetes.io/component: orchestrator'
  check "orchestrator policy restricts egress" "$work/np.orch" '^ +- Egress$'
  check "orchestrator policy restricts ingress" "$work/np.orch" '^ +- Ingress$'
  check "egress allows DNS over UDP" "$work/np.orch" 'protocol: UDP'
  check "egress allows DNS over TCP" "$work/np.orch" 'protocol: TCP'
  check "egress allows port 53" "$work/np.orch" 'port: 53$'
  check "DNS peer is kube-dns by default" "$work/np.orch" 'k8s-app: kube-dns'
  check "DNS namespace is kube-system by default" "$work/np.orch" 'kubernetes.io/metadata.name: kube-system'
  check "egress allows the chart's Postgres" "$work/np.orch" 'app.kubernetes.io/component: postgres'
  check "egress allows 5432" "$work/np.orch" 'port: 5432$'
  check "egress allows 443" "$work/np.orch" 'port: 443$'
  check "443 goes to any address" "$work/np.orch" 'cidr: 0\.0\.0\.0/0'
  check "443 excludes 10.0.0.0/8" "$work/np.orch" '- "?10\.0\.0\.0/8"?'
  check "443 excludes 172.16.0.0/12" "$work/np.orch" '- "?172\.16\.0\.0/12"?'
  check "443 excludes 192.168.0.0/16" "$work/np.orch" '- "?192\.168\.0\.0/16"?'
  check "API port comes from the gateway namespace" "$work/np.orch" 'team: gw'
  check "API port is the container's 8730" "$work/np.orch" 'port: 8730$'
  check "link port is open" "$work/np.orch" 'port: 8443$'
  check "enroll port is open" "$work/np.orch" 'port: 8444$'
  check "ops port comes from the monitoring namespace" "$work/np.orch" 'team: mon'
  check "ops port is 9090" "$work/np.orch" 'port: 9090$'
  # The ops port appears once, in the rule that names the monitoring namespace (single source).
  [ "$(grep -c 'port: 9090$' "$work/np.orch")" = 1 ] && ok "the ops port is in exactly one rule" || fail "the ops port is in exactly one rule"
  check "web policy exists" "$work/np.web" 'kind: NetworkPolicy'
  check "web policy selects the web pod" "$work/np.web" 'app.kubernetes.io/component: web'
  check "web port comes from the gateway namespace" "$work/np.web" 'team: gw'
  check "web port is 8080" "$work/np.web" 'port: 8080$'
  refute "the web policy lets nothing else in" "$work/np.web" 'team: mon'
  refute "the web policy opens no egress" "$work/np.web" 'port: (53|443)$'
else
  fail "networkPolicy values render ($(cat "$work/np.err"))"
fi
render npfile "${NP[@]}"
refute "no web policy without web.enabled" "$work/npfile.yaml" 'name: micold-web$'
refute "no database egress for state.mode=file" "$work/npfile.yaml" 'port: 5432$'
refute "no API ingress rule without the API" "$work/npfile.yaml" 'team: gw'
refute "no link rule without the link listener" "$work/npfile.yaml" 'port: 8443$'

if render npcidr "${NP[@]}" --set 'networkPolicy.clusterCIDRs={100.64.0.0/10,10.244.0.0/16}'; then
  check "clusterCIDRs is settable (first)" "$work/npcidr.yaml" '- "?100\.64\.0\.0/10"?'
  check "clusterCIDRs is settable (second)" "$work/npcidr.yaml" '- "?10\.244\.0\.0/16"?'
  refute "set clusterCIDRs replace the defaults" "$work/npcidr.yaml" '192\.168\.0\.0/16'
else
  fail "npcidr renders ($(cat "$work/npcidr.err"))"
fi
if render npdns "${NP[@]}" --set networkPolicy.dns.podSelector.matchLabels.app=coredns \
  --set networkPolicy.dns.namespaceSelector.matchLabels.ns=dns; then
  check "dns pod selector is settable" "$work/npdns.yaml" 'app: coredns'
  check "dns namespace selector is settable" "$work/npdns.yaml" 'ns: dns'
else
  fail "npdns renders ($(cat "$work/npdns.err"))"
fi
if render npext "${NP[@]}" --set state.mode=postgres --set database.existingSecret=db \
  --set networkPolicy.database.cidr=10.9.8.7/32 --set networkPolicy.database.port=6432; then
  check "existingSecret database comes from networkPolicy.database cidr" "$work/npext.yaml" 'cidr: 10\.9\.8\.7/32'
  check "existingSecret database port is settable" "$work/npext.yaml" 'port: 6432$'
else
  fail "npext renders ($(cat "$work/npext.err"))"
fi
if render npextpod "${NP[@]}" --set state.mode=postgres --set database.existingSecret=db \
  --set networkPolicy.database.podSelector.matchLabels.db=x; then
  check "existingSecret database may be a pod selector" "$work/npextpod.yaml" 'db: x'
else
  fail "npextpod renders ($(cat "$work/npextpod.err"))"
fi
rejects "existingSecret needs networkPolicy.database" npextnone 'networkPolicy\.database' "${NP[@]}" \
  --set state.mode=postgres --set database.existingSecret=db
rejects "enabled without networkPolicy.gateway names it (API in use)" npnogw 'networkPolicy\.gateway' \
  --set networkPolicy.enabled=true --set networkPolicy.monitoring.namespaceSelector.matchLabels.team=mon "${API[@]}"
rejects "enabled without networkPolicy.gateway names it (web in use)" npnogw2 'networkPolicy\.gateway' \
  --set networkPolicy.enabled=true --set networkPolicy.monitoring.namespaceSelector.matchLabels.team=mon --set web.enabled=true
rejects "enabled without networkPolicy.monitoring names it (ops in use)" npnomon 'networkPolicy\.monitoring' \
  --set networkPolicy.enabled=true
render npnoops --set networkPolicy.enabled=true --set ops.enabled=false \
  && ok "no monitoring namespace is needed when ops is off" || fail "no monitoring namespace is needed when ops is off ($(cat "$work/npnoops.err"))"

# --- ServiceMonitor (FR-007, US4-4, R10) -------------------------------------------------------
SMCRD=(--api-versions monitoring.coreos.com/v1/ServiceMonitor)
render smoff "${SMCRD[@]}"
refute "no ServiceMonitor under the defaults" "$work/smoff.yaml" '^kind: ServiceMonitor$'
if render sm --set serviceMonitor.enabled=true "${SMCRD[@]}"; then
  named "$work/sm.yaml" ServiceMonitor "" >"$work/sm.doc"
  check "ServiceMonitor is monitoring.coreos.com/v1" "$work/sm.doc" 'apiVersion: monitoring\.coreos\.com/v1$'
  check "ServiceMonitor scrapes the ops endpoint" "$work/sm.doc" 'port: ops$'
  check "ServiceMonitor scrapes /metrics" "$work/sm.doc" 'path: /metrics$'
  check "ServiceMonitor interval defaults to 30s" "$work/sm.doc" 'interval: 30s'
  check "ServiceMonitor selects the orchestrator Service" "$work/sm.doc" 'app.kubernetes.io/component: orchestrator'
  check "ServiceMonitor selects the release's Services" "$work/sm.doc" 'app.kubernetes.io/instance: micold'
  check "ServiceMonitor is namespace-scoped" "$work/sm.doc" 'namespaceSelector'
else
  fail "serviceMonitor values render ($(cat "$work/sm.err"))"
fi
if render smset --set serviceMonitor.enabled=true --set serviceMonitor.interval=10s \
  --set-string serviceMonitor.labels.release=prom "${SMCRD[@]}"; then
  check "ServiceMonitor interval is a value" "$work/smset.yaml" 'interval: 10s'
  check "ServiceMonitor labels are settable" "$work/smset.yaml" 'release: "?prom"?'
else
  fail "smset renders ($(cat "$work/smset.err"))"
fi
rejects "serviceMonitor.enabled without the CRD names it" smcrd 'monitoring\.coreos\.com/v1' --set serviceMonitor.enabled=true
if render smskip --set serviceMonitor.enabled=true --set capabilityChecks=false; then
  ok "capabilityChecks=false renders the ServiceMonitor without the CRD"
else fail "capabilityChecks=false renders the ServiceMonitor without the CRD ($(cat "$work/smskip.err"))"; fi
rejects "serviceMonitor.enabled needs ops.enabled" smops 'ops\.enabled' --set serviceMonitor.enabled=true --set ops.enabled=false "${SMCRD[@]}"

# --- CloudNativePG (FR-007, US4-3, R10) --------------------------------------------------------
PGCRD=(--api-versions postgresql.cnpg.io/v1/Cluster)
CNPG=(--set state.mode=postgres --set cloudnativepg.enabled=true)
render cnoff "${PGCRD[@]}"
refute "no CNPG Cluster under the defaults" "$work/cnoff.yaml" '^kind: Cluster$'
if render cn "${CNPG[@]}" "${PGCRD[@]}"; then
  named "$work/cn.yaml" Cluster -db >"$work/cn.doc"
  check "Cluster is postgresql.cnpg.io/v1" "$work/cn.doc" 'apiVersion: postgresql\.cnpg\.io/v1$'
  check "Cluster is named after the release" "$work/cn.doc" 'name: micold-db$'
  check "Cluster has one instance by default" "$work/cn.doc" 'instances: 1$'
  check "Cluster storage is 1Gi by default" "$work/cn.doc" 'size: 1Gi'
  refute "no storageClass by default" "$work/cn.doc" 'storageClass'
  refute "the chart's Postgres is not rendered" "$work/cn.yaml" 'name: micold-postgres$'
  check "the database volume projects the CNPG app Secret" "$work/cn.yaml" '^ +secretName: micold-db-app$'
  check "the database volume takes key uri" "$work/cn.yaml" '^ +- key: uri$'
  check "the database volume writes it as url" "$work/cn.yaml" '^ +path: url$'
  refute "key url is not used with CNPG" "$work/cn.yaml" '^ +- key: url$'
else
  fail "cloudnativepg values render ($(cat "$work/cn.err"))"
fi
if render cnset "${CNPG[@]}" "${PGCRD[@]}" --set cloudnativepg.instances=3 \
  --set cloudnativepg.storage.size=20Gi --set cloudnativepg.storage.storageClass=fast; then
  check "instances is a value" "$work/cnset.yaml" 'instances: 3$'
  check "storage size is a value" "$work/cnset.yaml" 'size: 20Gi'
  check "storage class is a value" "$work/cnset.yaml" 'storageClass: fast'
else
  fail "cnset renders ($(cat "$work/cnset.err"))"
fi
if render cnnp "${CNPG[@]}" "${PGCRD[@]}" "${NP[@]}"; then
  check "network policy allows the CNPG pods" "$work/cnnp.yaml" 'cnpg\.io/cluster: micold-db'
  check "network policy allows 5432 to them" "$work/cnnp.yaml" 'port: 5432$'
else
  fail "cnnp renders ($(cat "$work/cnnp.err"))"
fi
rejects "cloudnativepg.enabled without the CRD names it" cncrd 'postgresql\.cnpg\.io/v1' "${CNPG[@]}"
rejects "cloudnativepg.enabled needs state.mode=postgres" cnmode 'state\.mode' --set cloudnativepg.enabled=true "${PGCRD[@]}"
# state.mode=postgres needs exactly one source of the database.
rejects "postgres mode with no database source is refused" dbnone 'exactly one' --set state.mode=postgres
rejects "postgres.enabled with cloudnativepg.enabled is refused" dbtwo 'exactly one' "${CNPG[@]}" --set postgres.enabled=true "${PGCRD[@]}"
rejects "existingSecret with cloudnativepg.enabled is refused" dbtwo2 'exactly one' "${CNPG[@]}" --set database.existingSecret=db "${PGCRD[@]}"
rejects "postgres.enabled with existingSecret is refused" dbtwo3 'exactly one' "${PG[@]}" --set database.existingSecret=db
render dbone "${PG[@]}" && ok "postgres.enabled alone is accepted" || fail "postgres.enabled alone is accepted ($(cat "$work/dbone.err"))"
render dbext --set state.mode=postgres --set database.existingSecret=db \
  && ok "existingSecret alone is accepted" || fail "existingSecret alone is accepted ($(cat "$work/dbext.err"))"
check "existingSecret's key is still url" "$work/dbext.yaml" '^ +- key: url$'

finish chart-policy
