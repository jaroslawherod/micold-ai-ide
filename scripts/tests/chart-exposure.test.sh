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
else
  fail "link service values render ($(cat "$work/linkset.err"))"
fi
if render linklb "${LINK[@]}" --set link.service.loadBalancerClass=example.com/lb \
  --set link.service.externalTrafficPolicy=Local; then
  svc "$work/linklb.yaml" -link >"$work/linklb.svc"
  check "loadBalancerClass is settable" "$work/linklb.svc" 'loadBalancerClass: example\.com/lb'
  check "externalTrafficPolicy is settable" "$work/linklb.svc" 'externalTrafficPolicy: Local'
else
  fail "link load balancer values render ($(cat "$work/linklb.err"))"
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

# --- Routes (#1740 M3: FR-004, FR-005, US2-1, US2-2, US2-4): HTTPRoute, Ingress, TLSRoute -------
GWCRD=(--api-versions gateway.networking.k8s.io/v1/HTTPRoute --api-versions gateway.networking.k8s.io/v1alpha2/TLSRoute)
REF='gateway.parentRefs[0].name=eg'
ROUTE=(--set web.enabled=true --set gateway.enabled=true --set gateway.host=micold.example
  --set "$REF" --set gateway.parentRefs[0].namespace=infra "${API[@]}")

# doc <file> <kind>: the first document of that kind, empty when absent.
doc() {
  awk -v want="kind: $2" 'BEGIN { RS = "\n---\n" } index($0, "\n" want "\n") || index($0, want "\n") == 1 { print; exit }' "$1"
}

if render gw "${ROUTE[@]}" "${GWCRD[@]}"; then
  doc "$work/gw.yaml" HTTPRoute >"$work/gw.route"
  check "HTTPRoute exists on the gateway API v1" "$work/gw.route" 'apiVersion: gateway\.networking\.k8s\.io/v1$'
  check "HTTPRoute names the host" "$work/gw.route" '- "?micold\.example"?'
  check "HTTPRoute attaches to the parent gateway" "$work/gw.route" 'name: eg$'
  check "HTTPRoute sends /api to the API Service" "$work/gw.route" 'value: /api$'
  check "HTTPRoute sends /auth to the API Service" "$work/gw.route" 'value: /auth$'
  check "HTTPRoute sends / to the web Service" "$work/gw.route" 'name: micold-web$'
  check "API backend is the API Service on 8080" "$work/gw.route" 'name: micold-orchestrator-api$'
  refute "the ops port is in no HTTPRoute" "$work/gw.route" '9090|orchestrator-ops|micold-orchestrator$'
  refute "no Ingress with only the gateway" "$work/gw.yaml" '^kind: Ingress$'
  refute "no TLSRoute by default" "$work/gw.yaml" '^kind: TLSRoute$'
else
  fail "gateway values render ($(cat "$work/gw.err"))"
fi
if render gwnoweb "${ROUTE[@]}" "${GWCRD[@]}" --set web.enabled=false; then
  doc "$work/gwnoweb.yaml" HTTPRoute >"$work/gwnoweb.route"
  refute "without web.enabled the HTTPRoute has no web rule" "$work/gwnoweb.route" 'micold-web'
  check "without web.enabled the API rules remain" "$work/gwnoweb.route" 'value: /api$'
else
  fail "gateway without web values render ($(cat "$work/gwnoweb.err"))"
fi
rejects "gateway.enabled without the Gateway API CRDs says so" gwcrd 'Gateway API.*(CRD|not installed)|gateway\.networking\.k8s\.io' "${ROUTE[@]}"
if render gwskip "${ROUTE[@]}" --set capabilityChecks=false; then ok "capabilityChecks=false renders without the CRDs"; else fail "capabilityChecks=false renders without the CRDs ($(cat "$work/gwskip.err"))"; fi
rejects "gateway.enabled without gateway.host names it" gwhost 'gateway\.host' "${ROUTE[@]}" "${GWCRD[@]}" --set gateway.host=
rejects "gateway.enabled without parentRefs names them" gwparent 'gateway\.parentRefs' \
  --set gateway.enabled=true --set gateway.host=h "${API[@]}" "${GWCRD[@]}"

ING=(--set web.enabled=true --set ingress.enabled=true --set ingress.host=micold.example
  --set ingress.className=nginx "${API[@]}")
if render ing "${ING[@]}"; then
  doc "$work/ing.yaml" Ingress >"$work/ing.doc"
  check "Ingress is networking.k8s.io/v1" "$work/ing.doc" 'apiVersion: networking\.k8s\.io/v1$'
  check "Ingress names the class" "$work/ing.doc" 'ingressClassName: nginx'
  check "Ingress names the host" "$work/ing.doc" 'host: "?micold\.example"?'
  check "Ingress sends /api to the API Service" "$work/ing.doc" 'path: /api$'
  check "Ingress sends /auth to the API Service" "$work/ing.doc" 'path: /auth$'
  check "Ingress sends / to the web Service" "$work/ing.doc" 'name: micold-web$'
  refute "the ops port is in no Ingress" "$work/ing.doc" '9090|orchestrator-ops'
  refute "no HTTPRoute with only the ingress" "$work/ing.yaml" '^kind: HTTPRoute$'
else
  fail "ingress values render ($(cat "$work/ing.err"))"
fi
if render both "${ROUTE[@]}" "${GWCRD[@]}" --set ingress.enabled=true --set ingress.host=h; then
  check "both are rendered when both are enabled (HTTPRoute)" "$work/both.yaml" '^kind: HTTPRoute$'
  check "both are rendered when both are enabled (Ingress)" "$work/both.yaml" '^kind: Ingress$'
else
  fail "gateway and ingress together render ($(cat "$work/both.err"))"
fi
rejects "ingress.enabled without ingress.host names it" inghost 'ingress\.host' "${API[@]}" --set ingress.enabled=true

TLSR=(--set link.tlsRoute.enabled=true --set link.tlsRoute.host=link.example
  --set link.tlsRoute.parentRefs[0].name=eg --set link.service.type=ClusterIP "${LINK[@]}")
if render tlsr "${TLSR[@]}" "${GWCRD[@]}"; then
  doc "$work/tlsr.yaml" TLSRoute >"$work/tlsr.doc"
  check "TLSRoute defaults to v1alpha2" "$work/tlsr.doc" 'apiVersion: gateway\.networking\.k8s\.io/v1alpha2$'
  check "TLSRoute names the SNI host" "$work/tlsr.doc" '- "?link\.example"?'
  check "TLSRoute goes to the link Service on 8443" "$work/tlsr.doc" 'name: micold-orchestrator-link$'
  check "TLSRoute backend port 8443" "$work/tlsr.doc" 'port: 8443$'
  refute "the ops port is in no TLSRoute" "$work/tlsr.doc" '9090|orchestrator-ops'
else
  fail "tlsRoute values render ($(cat "$work/tlsr.err"))"
fi
if render tlsrv --set link.tlsRoute.apiVersion=v1 "${TLSR[@]}" "${GWCRD[@]}" --api-versions gateway.networking.k8s.io/v1/TLSRoute; then
  check "tlsRoute.apiVersion is a value" "$work/tlsrv.yaml" 'apiVersion: gateway\.networking\.k8s\.io/v1$'
else
  fail "tlsRoute.apiVersion values render ($(cat "$work/tlsrv.err"))"
fi
rejects "link.tlsRoute without link.enabled names it" tlsnolink 'link\.enabled' \
  --set link.tlsRoute.enabled=true --set link.tlsRoute.host=h --set link.tlsRoute.parentRefs[0].name=eg "${GWCRD[@]}"
rejects "link.tlsRoute without a host names it" tlshost 'link\.tlsRoute\.host' "${TLSR[@]}" "${GWCRD[@]}" --set link.tlsRoute.host=
rejects "link.tlsRoute without the TLSRoute CRD says so" tlscrd 'TLSRoute|v1alpha2' "${TLSR[@]}"

# The WebSocket timeout policy (Envoy Gateway): only on request.
if render btp "${ROUTE[@]}" "${GWCRD[@]}" --api-versions gateway.envoyproxy.io/v1alpha1/BackendTrafficPolicy \
  --set gateway.backendTrafficPolicy.enabled=true; then
  doc "$work/btp.yaml" BackendTrafficPolicy >"$work/btp.doc"
  check "BackendTrafficPolicy targets the HTTPRoute" "$work/btp.doc" 'kind: HTTPRoute$'
  check "BackendTrafficPolicy sets a request timeout" "$work/btp.doc" 'requestTimeout:'
  check "BackendTrafficPolicy sets an idle timeout" "$work/btp.doc" 'connectionIdleTimeout:'
else
  fail "backendTrafficPolicy values render ($(cat "$work/btp.err"))"
fi
refute "no BackendTrafficPolicy by default" "$work/gw.yaml" 'kind: BackendTrafficPolicy'

# --- Certificates (#1740 M3: FR-005, US2-5, R3) ---------------------------------------------
CERT=(--set certManager.gateway.enabled=true --set certManager.gateway.issuerRef.name=letsencrypt
  --set certManager.gateway.issuerRef.kind=ClusterIssuer --api-versions cert-manager.io/v1/Certificate --api-versions cert-manager.io/v1/Issuer)
if render gwcert "${ING[@]}" "${CERT[@]}"; then
  doc "$work/gwcert.yaml" Certificate >"$work/gwcert.doc"
  check "gateway Certificate is cert-manager.io/v1" "$work/gwcert.doc" 'apiVersion: cert-manager\.io/v1$'
  check "gateway Certificate names the host" "$work/gwcert.doc" '- "?micold\.example"?'
  check "gateway Certificate names the issuer" "$work/gwcert.doc" 'name: letsencrypt$'
  check "gateway Certificate names its Secret" "$work/gwcert.doc" 'secretName: micold-gateway-tls$'
  doc "$work/gwcert.yaml" Ingress >"$work/gwcert.ing"
  check "the Ingress TLS references the Certificate's Secret" "$work/gwcert.ing" 'secretName: micold-gateway-tls$'
else
  fail "gateway certificate values render ($(cat "$work/gwcert.err"))"
fi
rejects "certManager.gateway without an issuer names it" certnoissuer 'issuerRef' "${ING[@]}" \
  --set certManager.gateway.enabled=true --api-versions cert-manager.io/v1/Certificate --api-versions cert-manager.io/v1/Issuer
rejects "certManager without the cert-manager CRDs says so" certcrd 'cert-manager' "${ING[@]}" \
  --set certManager.gateway.enabled=true --set certManager.gateway.issuerRef.name=i

LCERT=("${LINK[@]}" --set link.tls.secret= --set certManager.link.enabled=true
  --set certManager.link.caSecret=link-ca --set certManager.link.host=link.example --api-versions cert-manager.io/v1/Certificate --api-versions cert-manager.io/v1/Issuer)
if render lcert "${LCERT[@]}"; then
  doc "$work/lcert.yaml" Certificate >"$work/lcert.doc"
  check "link Certificate has the public host" "$work/lcert.doc" '- "?link\.example"?'
  check "link Certificate has the in-cluster Service name" "$work/lcert.doc" '- "?micold-orchestrator-link\.micold\.svc"?'
  check "link Certificate lasts 8760h" "$work/lcert.doc" 'duration: 8760h'
  check "link Certificate renews 720h before" "$work/lcert.doc" 'renewBefore: 720h'
  check "link Certificate is issued by the CA Issuer" "$work/lcert.doc" 'name: micold-link-ca$'
  check "link Certificate writes the Secret the pod mounts" "$work/lcert.doc" 'secretName: micold-link-tls$'
  doc "$work/lcert.yaml" Deployment >"$work/lcert.dep"
  check "the pod mounts the Certificate's Secret" "$work/lcert.dep" '^ +secretName: micold-link-tls$'
  doc "$work/lcert.yaml" Issuer >"$work/lcert.issuer"
  check "the CA Issuer is named micold-link-ca" "$work/lcert.issuer" 'name: micold-link-ca$'
  check "the CA Issuer uses certManager.link.caSecret" "$work/lcert.issuer" 'secretName: link-ca$'
else
  fail "link certificate values render ($(cat "$work/lcert.err"))"
fi
rejects "certManager.gateway without any route host is refused" certnohost 'host' --set certManager.gateway.enabled=true \
  --set certManager.gateway.issuerRef.name=i --api-versions cert-manager.io/v1/Certificate
if render lcertboth "${LCERT[@]}" --set link.tls.secret=manual; then
  check "certManager.link replaces link.tls.secret in the pod" "$work/lcertboth.yaml" '^ +secretName: micold-link-tls$'
  refute "link.tls.secret is not used when certManager.link is enabled" "$work/lcertboth.yaml" 'secretName: manual'
else
  fail "certManager.link with link.tls.secret renders ($(cat "$work/lcertboth.err"))"
fi
rejects "certManager.link without caSecret names it" lcertca 'certManager\.link\.caSecret' "${LCERT[@]}" --set certManager.link.caSecret=
rejects "certManager.link without a host names it" lcerthost 'certManager\.link\.host' "${LCERT[@]}" --set certManager.link.host=

finish chart-exposure
