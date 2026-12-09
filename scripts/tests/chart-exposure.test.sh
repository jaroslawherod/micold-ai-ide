#!/usr/bin/env bash
# The Services of the micold chart (#1740 M2: FR-003, FR-016, US2-3): the link, API and enroll
# Services render only under their conditions, with named container ports; routes need the API.
# Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

# svc <file> <name suffix>: that Service's document, empty when absent.
svc() {
  awk -v want="name: micold-orchestrator$2" '
    BEGIN { RS = "\n---\n" }
    /\nkind: Service\n/ && index($0, "\n  " want "\n") { print }
  ' "$1"
}

LINK=(--set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca)
API=(--set orchestrator.api.enabled=true --set orchestrator.api.bindAll=true
  --set-string orchestrator.auth.config='[auth.providers.github]
client_id = "x"')

render default
[ -z "$(svc "$work/default.yaml" -link)" ] && ok "no link Service under the defaults" || fail "no link Service under the defaults"
[ -z "$(svc "$work/default.yaml" -api)" ] && ok "no API Service under the defaults" || fail "no API Service under the defaults"
[ -z "$(svc "$work/default.yaml" -enroll)" ] && ok "no enroll Service under the defaults" || fail "no enroll Service under the defaults"

if render link "${LINK[@]}"; then
  s="$(svc "$work/link.yaml" -link)"; printf '%s\n' "$s" >"$work/link.svc"
  check "link Service exists" "$work/link.svc" 'kind: Service'
  check "link Service is a LoadBalancer by default" "$work/link.svc" 'type: LoadBalancer'
  check "link Service port 8443 targets the named port" "$work/link.svc" 'targetPort: link'
  check "the container names the link port" "$work/link.yaml" '^ +- name: link$'
  refute "the API Service is not tied to link.enabled" "$work/link.yaml" 'name: micold-orchestrator-api$'
else
  fail "link values render ($(cat "$work/link.err"))"
fi
if render linkset "${LINK[@]}" --set link.service.type=ClusterIP \
  --set-string link.service.annotations.lb\\.example/x=y --set link.service.loadBalancerClass=example.com/lb; then
  svc "$work/linkset.yaml" -link >"$work/linkset.svc"
  check "link Service type is settable" "$work/linkset.svc" 'type: ClusterIP'
  check "link Service annotations are settable" "$work/linkset.svc" 'lb\.example/x: "?y"?'
  refute "ClusterIP carries no loadBalancerClass" "$work/linkset.svc" 'loadBalancerClass'
fi
if render linklb "${LINK[@]}" --set link.service.loadBalancerClass=example.com/lb \
  --set link.service.externalTrafficPolicy=Local; then
  svc "$work/linklb.yaml" -link >"$work/linklb.svc"
  check "loadBalancerClass is settable" "$work/linklb.svc" 'loadBalancerClass: example\.com/lb'
  check "externalTrafficPolicy is settable" "$work/linklb.svc" 'externalTrafficPolicy: Local'
fi

if render api "${API[@]}"; then
  svc "$work/api.yaml" -api >"$work/api.svc"
  check "API Service exists" "$work/api.svc" 'kind: Service'
  check "API Service is ClusterIP" "$work/api.svc" 'type: ClusterIP'
  check "API Service port 8080" "$work/api.svc" 'port: 8080'
  check "API Service targets the named api port" "$work/api.svc" 'targetPort: api'
  check "the container names the api port at orchestrator.api.port" "$work/api.yaml" 'containerPort: 8730'
  refute "no link Service when link.enabled is off" "$work/api.yaml" 'name: micold-orchestrator-link$'
else
  fail "api values render ($(cat "$work/api.err"))"
fi
# FR-016: every one of the three conditions is needed.
render apiloop --set orchestrator.api.enabled=true
[ -z "$(svc "$work/apiloop.yaml" -api)" ] && ok "no API Service on loopback" || fail "no API Service on loopback"
render apinoauth --set orchestrator.api.enabled=true --set orchestrator.api.bindAll=true
[ -z "$(svc "$work/apinoauth.yaml" -api)" ] && ok "no API Service without a sign-in provider" || fail "no API Service without a sign-in provider"

if render enroll --set orchestrator.enroll.enabled=true; then
  svc "$work/enroll.yaml" -enroll >"$work/enroll.svc"
  check "enroll Service exists, ClusterIP" "$work/enroll.svc" 'type: ClusterIP'
  check "enroll Service targets the named enroll port" "$work/enroll.svc" 'targetPort: enroll'
  check "enroll listens on 8444" "$work/enroll.yaml" '--enroll-listen=0\.0\.0\.0:8444'
  check "the public URL defaults to the in-cluster enroll Service" "$work/enroll.yaml" \
    '--public-url=https://micold-orchestrator-enroll\.micold\.svc:8444'
else
  fail "enroll values render ($(cat "$work/enroll.err"))"
fi
render enrollurl --set orchestrator.enroll.enabled=true --set orchestrator.enroll.publicUrl=https://enroll.example:9443
check "enroll.publicUrl overrides the default" "$work/enrollurl.yaml" '--public-url=https://enroll\.example:9443'

# FR-016: a route needs the API, bindAll and a provider; the message names the missing value.
rejects "gateway.enabled without the API names orchestrator.api.enabled" gwapi 'api/enabled|api\.enabled' \
  --set gateway.enabled=true
rejects "gateway.enabled without bindAll names bindAll" gwbind 'bindAll' \
  --set gateway.enabled=true --set orchestrator.api.enabled=true
rejects "ingress.enabled without a provider names auth.config" ingauth 'auth/config|auth\.config' \
  --set ingress.enabled=true --set orchestrator.api.enabled=true --set orchestrator.api.bindAll=true
rejects "ingress.enabled without the API is refused" ingapi 'api' --set ingress.enabled=true

finish chart-exposure
