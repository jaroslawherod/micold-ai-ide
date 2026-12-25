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

# --- What daemon pods reach (#3015, specs/3015-pod-network-policy/contracts/chart-values.md) -----
# policy <file>: the daemon policy of a render as compact JSON, empty when there is none.
policy() {
  python3 -I - "$1" <<'PY'
import json, sys, yaml
for d in yaml.safe_load_all(open(sys.argv[1])):
    if d and d["kind"] == "NetworkPolicy" and d["metadata"]["name"] == "micold-daemons":
        print(json.dumps(d))
PY
}
# holds <description> <file> <python expression over p, the policy, and s, its spec>
holds() {
  if policy "$2" | python3 -I -c '
import json, sys
p = json.load(sys.stdin); s = p["spec"]
rules = s["egress"]
def ports(r): return [(x.get("protocol"), x["port"]) + ((x["endPort"],) if "endPort" in x else ()) for x in r["ports"]]
def block(r): return r["to"][0].get("ipBlock")
public = [r for r in rules if block(r) and block(r)["cidr"] == "0.0.0.0/0"]
assert eval(sys.argv[1]), json.dumps(s)' "$3" 2>"$work/holds.err"; then ok "$1"; else fail "$1 ($(tail -n 1 "$work/holds.err" | cut -c1-700))"; fi
}
ON=(--set networkPolicy.daemons.enabled=true)
LINK=(--set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca --set orchestrator.enroll.enabled=true)
FIXED='["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10", "169.254.0.0/16"]'

# FR-001, FR-014: a switch of its own, off by default.
render dpoff "${NP[@]}"
[ -s "$work/dpoff.yaml" ] && [ -z "$(policy "$work/dpoff.yaml")" ] && ok "networkPolicy.enabled alone renders no daemon policy" || fail "networkPolicy.enabled alone renders no daemon policy"
render dpnone && [ -z "$(policy "$work/dpnone.yaml")" ] && ok "no daemon policy under the defaults" || fail "no daemon policy under the defaults"
render dpon "${ON[@]}"
[ -n "$(policy "$work/dpon.yaml")" ] && ok "networkPolicy.daemons.enabled alone renders the daemon policy" || fail "networkPolicy.daemons.enabled alone renders the daemon policy ($(cat "$work/dpon.err"))"
[ "$(grep -c '^kind: NetworkPolicy$' "$work/dpon.yaml")" = 1 ] && ok "one policy with the daemon switch alone" || fail "one policy with the daemon switch alone"
render dpboth "${NP[@]}" "${ON[@]}"
[ "$(grep -c '^kind: NetworkPolicy$' "$work/dpboth.yaml")" = "$(($(grep -c '^kind: NetworkPolicy$' "$work/dpoff.yaml") + 1))" ] &&
  ok "both switches render the existing policies and the daemon one" || fail "both switches render the existing policies and the daemon one ($(cat "$work/dpboth.err"))"
render dpport "${ON[@]}" --set orchestrator.api.enabled=true --set orchestrator.api.nodePort=30730 --set web.enabled=true --set web.service.nodePort=30731
[ -n "$(policy "$work/dpport.yaml")" ] && ok "the daemon policy goes with published node ports" || fail "the daemon policy goes with published node ports ($(cat "$work/dpport.err"))"

# FR-002, FR-003.
holds "it selects every pod with the daemon label and no other" "$work/dpon.yaml" \
  's["podSelector"] == {"matchExpressions": [{"key": "micold.dev/daemon", "operator": "Exists"}]}'
holds "nobody may open a connection to a daemon pod" "$work/dpon.yaml" 's["policyTypes"] == ["Ingress", "Egress"] and s["ingress"] == []'
holds "it is in the installation's namespace by default" "$work/dpon.yaml" 'p["metadata"]["namespace"] == "micold"'
render dptwo "${ON[@]}" "${LINK[@]}" --set provisioner.namespace=sess
holds "it is in the sessions namespace when there is one" "$work/dptwo.yaml" 'p["metadata"]["namespace"] == "sess"'

# FR-004: exactly these rules. The seeded fault of reach::r1's twin is a fixed range left out.
ORCH='{"namespaceSelector": {"matchLabels": {"kubernetes.io/metadata.name": "micold"}}, "podSelector": {"matchLabels": {"app.kubernetes.io/name": "micold", "app.kubernetes.io/instance": "micold", "app.kubernetes.io/component": "orchestrator"}}}'
render dplink "${ON[@]}" "${LINK[@]}"
for f in dplink dptwo; do
  holds "a daemon pod may reach exactly DNS, the orchestrator and public 443 ($f)" "$work/$f.yaml" "len(rules) == 3 \
    and rules[0] == {'to': [{'namespaceSelector': {'matchLabels': {'kubernetes.io/metadata.name': 'kube-system'}}, 'podSelector': {'matchLabels': {'k8s-app': 'kube-dns'}}}], 'ports': [{'protocol': 'UDP', 'port': 53}, {'protocol': 'TCP', 'port': 53}]} \
    and rules[1]['to'] == [$ORCH] and ports(rules[1]) == [('TCP', 8443), ('TCP', 8444)] \
    and rules[2]['to'] == [{'ipBlock': {'cidr': '0.0.0.0/0', 'except': public and block(public[0])['except']}}] and ports(rules[2]) == [('TCP', 443)]"
done
holds "the five fixed ranges are blocked" "$work/dplink.yaml" "block(public[0])['except'] == $FIXED"
holds "no rule names the orchestrator when it takes no daemon link" "$work/dpon.yaml" 'len(rules) == 2'
render dplonly "${ON[@]}" --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca --set link.port=9443
holds "the link port alone, at its own number, without the enrolment listener" "$work/dplonly.yaml" "rules[1]['to'] == [$ORCH] and ports(rules[1]) == [('TCP', 9443)]"
render dpeonly "${ON[@]}" --set orchestrator.ca.secret=ca --set orchestrator.enroll.enabled=true
holds "the enrolment port alone without the link listener" "$work/dpeonly.yaml" "ports(rules[1]) == [('TCP', 8444)]"
holds "no IPv6 range and no UDP beside DNS" "$work/dplink.yaml" "'::' not in json.dumps(s) and [q for r in rules for q in ports(r) if q[0] != 'TCP'] == [('UDP', 53)]"

# FR-005: the administrator's ranges come on top of the fixed ones.
render dpnarrow "${ON[@]}" --set 'networkPolicy.clusterCIDRs={10.244.0.0/16,10.96.0.0/12}'
holds "narrowed clusterCIDRs do not open a fixed range" "$work/dpnarrow.yaml" "block(public[0])['except'] == $FIXED + ['10.244.0.0/16', '10.96.0.0/12']"
render dpextend "${ON[@]}" --set 'networkPolicy.clusterCIDRs={10.0.0.0/8,198.51.100.0/24,100.64.0.0/10}'
holds "further clusterCIDRs are blocked too, none twice" "$work/dpextend.yaml" "block(public[0])['except'] == $FIXED + ['198.51.100.0/24']"
render dpsix "${ON[@]}" --set 'networkPolicy.clusterCIDRs={10.244.0.0/16,fd00:10:244::/56}'
holds "an IPv6 range is left out of the IPv4 rule" "$work/dpsix.yaml" "block(public[0])['except'] == $FIXED + ['10.244.0.0/16']"
render dpempty "${ON[@]}" --set networkPolicy.clusterCIDRs=null
holds "with no clusterCIDRs the fixed ranges stay" "$work/dpempty.yaml" "block(public[0])['except'] == $FIXED"
rejects "an empty networkPolicy.dns is refused with the policy on" dpnodns 'networkPolicy\.daemons\.enabled needs networkPolicy\.dns' "${ON[@]}" \
  --set networkPolicy.dns.namespaceSelector=null --set networkPolicy.dns.podSelector=null
render dpnodnsoff --set networkPolicy.dns.namespaceSelector=null --set networkPolicy.dns.podSelector=null &&
  ok "an empty networkPolicy.dns is no matter with the policy off" || fail "an empty networkPolicy.dns is no matter with the policy off ($(cat "$work/dpnodnsoff.err"))"

# FR-007 to FR-009: exceptions, one rule for each.
values() { cat >"$work/$1.values"; }
values dpex <<'YAML'
networkPolicy:
  daemons:
    enabled: true
    exceptions:
      - podLabels: {app.kubernetes.io/name: gitea}
        namespace: tools
        ports: [3000]
      - podLabels: {app: registry, tier: "1"}
        ports: [{port: 5000}]
      - cidr: 192.168.1.20/32
        ports: [443, {port: 53, protocol: UDP}, {port: 8000, endPort: 8010, protocol: TCP}]
      - cidr: fd00:1::/64
        ports: [8443]
      - cidr: 0.0.0.0/0
        ports: [{port: 1, endPort: 65535}]
YAML
render dpex -f "$work/dpex.values"
holds "pods by their labels in a named namespace, on the port alone" "$work/dpex.yaml" \
  "rules[2] == {'to': [{'namespaceSelector': {'matchLabels': {'kubernetes.io/metadata.name': 'tools'}}, 'podSelector': {'matchLabels': {'app.kubernetes.io/name': 'gitea'}}}], 'ports': [{'protocol': 'TCP', 'port': 3000}]}"
holds "pods with no namespace are those beside the daemon pods" "$work/dpex.yaml" \
  "rules[3] == {'to': [{'podSelector': {'matchLabels': {'app': 'registry', 'tier': '1'}}}], 'ports': [{'protocol': 'TCP', 'port': 5000}]}"
holds "an address range with TCP, UDP and a range of ports" "$work/dpex.yaml" \
  "rules[4]['to'] == [{'ipBlock': {'cidr': '192.168.1.20/32'}}] and ports(rules[4]) == [('TCP', 443), ('UDP', 53), ('TCP', 8000, 8010)]"
holds "an IPv6 range, and a very wide one, are the administrator's choice" "$work/dpex.yaml" \
  "rules[5]['to'] == [{'ipBlock': {'cidr': 'fd00:1::/64'}}] and rules[6]['to'] == [{'ipBlock': {'cidr': '0.0.0.0/0'}}] and len(rules) == 7"
holds "the fixed rules stay as they are beside exceptions" "$work/dpex.yaml" "block(rules[1])['except'] == $FIXED and ports(rules[1]) == [('TCP', 443)]"

# FR-008: <name> <fault, a fixed string> <the entry after a good one, as YAML flow>. Refused with the policy off too.
faulty() {
  local on
  for on in true false; do
    values dpbad <<YAML
networkPolicy: {daemons: {enabled: $on, exceptions: [{cidr: 192.0.2.1/32, ports: [1]}, $3]}}
YAML
    if render dpbad -f "$work/dpbad.values"; then fail "refused with the policy $on: $1"
    elif grep -qF "networkPolicy.daemons.exceptions[1]: $2" "$work/dpbad.err"; then ok "refused with the policy $on: $1"
    else fail "refused with the policy $on: $1 ($(tail -c 300 "$work/dpbad.err"))"; fi
  done
}
faulty "no destination" "needs a destination: cidr or podLabels" '{ports: [443]}'
faulty "a namespace alone" "needs a destination: cidr or podLabels" '{namespace: tools, ports: [443]}'
faulty "empty labels" "needs a destination: cidr or podLabels" '{podLabels: {}, ports: [443]}'
faulty "an empty range" "needs a destination: cidr or podLabels" '{cidr: "", ports: [443]}'
faulty "two destinations" "cidr and podLabels do not go together" '{cidr: 192.0.2.1/32, podLabels: {a: b}, ports: [443]}'
faulty "a namespace with a range" "namespace goes only with podLabels" '{cidr: 192.0.2.1/32, namespace: tools, ports: [443]}'
faulty "no ports" "needs at least one port" '{cidr: 192.0.2.1/32}'
faulty "empty ports" "needs at least one port" '{podLabels: {a: b}, ports: []}'
for bad in 192.168.1.20 192.168.1.300/32 192.168.1.0/33 192.168.1/24 tools.example 1:2:3/64 fd00::/129 ::1::/64 012.1.1.1/8; do
  faulty "the range $bad" "$bad is not an address range such as 192.168.1.20/32" "{cidr: \"$bad\", ports: [443]}"
done
faulty "port 0" "port 0 is not allowed: a port is 1 to 65535" '{podLabels: {a: b}, ports: [0]}'
faulty "port 65536" "port 65536 is not allowed: a port is 1 to 65535" '{podLabels: {a: b}, ports: [443, {port: 65536}]}'
faulty "no port in the entry of a port" "port 0 is not allowed: a port is 1 to 65535" '{podLabels: {a: b}, ports: [{protocol: UDP}]}'
faulty "endPort below port" "endPort 79 is not allowed: it is port 80 to 65535" '{podLabels: {a: b}, ports: [{port: 80, endPort: 79}]}'
faulty "endPort above 65535" "endPort 70000 is not allowed: it is port 80 to 65535" '{podLabels: {a: b}, ports: [{port: 80, endPort: 70000}]}'
faulty "protocol SCTP" "protocol SCTP is not allowed: TCP or UDP" '{podLabels: {a: b}, ports: [{port: 80, protocol: SCTP}]}'
for good in ::/0 ::1/128 fd00::/8 2001:db8:1:2:3:4:5:6/128 2001:db8::1:0/112 10.0.0.0/8 0.0.0.0/0; do
  render dpgood "${ON[@]}" --set "networkPolicy.daemons.exceptions[0].cidr=$good" --set 'networkPolicy.daemons.exceptions[0].ports={443}'
  holds "the range $good is taken" "$work/dpgood.yaml" "rules[2]['to'] == [{'ipBlock': {'cidr': '$good'}}]"
done
rejects "an unknown key of the setting is refused" dpkey1 "additional properties 'enable' not allowed" --set networkPolicy.daemons.enable=true
rejects "an unknown key of an exception is refused" dpkey2 "additional properties 'port' not allowed" --set 'networkPolicy.daemons.exceptions[0].port=1'
rejects "an unknown key of a port is refused" dpkey3 "additional properties 'proto' not allowed" --set 'networkPolicy.daemons.exceptions[0].ports[0].proto=UDP'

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
