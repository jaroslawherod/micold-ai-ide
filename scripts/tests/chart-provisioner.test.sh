#!/usr/bin/env bash
# The pod provisioner's RBAC in the micold chart (#1957 M2, FR-017..FR-019, SC-004): off by default
# with no Role, RoleBinding or provisioning ServiceAccount; on, one ServiceAccount, one Role in the
# sessions namespace listing pods, persistentvolumeclaims and secrets only, no ClusterRole; the
# state.mode=file render is refused; the standing daemons get no token. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

PG=(--set state.mode=postgres --set database.existingSecret=db)
# What the provisioner needs beside the SQL store: the enrollment and link listeners.
LISTENERS=(--set orchestrator.enroll.enabled=true --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca
  --set daemonTemplates.default.image=micold-daemon:ci)

render default
d="$work/default.yaml"
refute "default: no Role" "$d" '^kind: Role$'
refute "default: no RoleBinding" "$d" '^kind: RoleBinding$'
refute "default: no provisioner ServiceAccount" "$d" 'name: micold-provisioner'
refute "default: no provisioning env" "$d" 'MICOLD_PROVISION_'
check "default: no service account token" "$d" '^ +automountServiceAccountToken: false$'

if render on --skip-tests -f "$ROOT/deploy/environments/e2e/provisioner.yaml"; then
  e="$work/on.yaml"
  check "a ServiceAccount micold-provisioner" "$e" '^  name: micold-provisioner$'
  check "one Role" "$e" '^kind: Role$'
  check "one RoleBinding" "$e" '^kind: RoleBinding$'
  [ "$(grep -c '^kind: Role$' "$e")" = 1 ] && ok "exactly one Role" || fail "exactly one Role"
  refute "no ClusterRole or ClusterRoleBinding" "$e" '^kind: ClusterRole'
  [ "$(grep -c '^  namespace: sessions$' "$e")" = 2 ] && ok "the Role and the RoleBinding are in the sessions namespace" || fail "the Role and the RoleBinding are in the sessions namespace"
  check "the core API group" "$e" 'apiGroups: \[""\]'
  check "pods and PVCs: create, get, list, delete" "$e" 'resources: \["pods", "persistentvolumeclaims"\]'
  check "secrets resource" "$e" 'resources: \["secrets"\]'
  check "secrets also update" "$e" 'verbs: \["create", "get", "list", "update", "delete"\]'
  refute "no watch, patch, wildcard or deletecollection" "$e" '"(watch|patch|deletecollection|\*)"'
  refute "no pods/exec or portforward, events, configmaps, namespaces" "$e" '"(pods/[a-z]+|events|configmaps|namespaces)"'
  check "the pod uses the provisioner ServiceAccount" "$e" 'serviceAccountName: micold-provisioner$'
  check "the token is mounted" "$e" '^ +automountServiceAccountToken: true$'
  check "the namespace reaches the orchestrator" "$e" 'name: MICOLD_PROVISION_POD_NAMESPACE'
  check "the advertise URL reaches the orchestrator" "$e" 'value: "https://orch\.example:8443"'
else
  fail "provisioner.enabled renders ($(cat "$work/on.err"))"
fi

# #3074: the pod backend makes the user's daemon from the image the default template gets.
image_of() { grep -A1 'name: MICOLD_PROVISION_POD_IMAGE$' "$1" | grep -o 'value: .*'; }
if render podown "${PG[@]}" "${LISTENERS[@]}" --set provisioner.enabled=true --set provisioner.backend=pod; then
  [ "$(image_of "$work/podown.yaml")" = 'value: "micold-daemon:ci"' ] && ok "backend pod: the template's image reaches the orchestrator" || fail "backend pod: the template's image reaches the orchestrator (got $(image_of "$work/podown.yaml"))"
else
  fail "backend pod renders ($(cat "$work/podown.err"))"
fi
if render poddef "${PG[@]}" "${LISTENERS[@]}" --set provisioner.enabled=true --set provisioner.backend=pod \
  --set daemonTemplates.default.image= --set daemons.image=registry.example/daemon:3; then
  [ "$(image_of "$work/poddef.yaml")" = 'value: "registry.example/daemon:3"' ] && ok "backend pod: without one it is the release's daemon image" || fail "backend pod: without one it is the release's daemon image (got $(image_of "$work/poddef.yaml"))"
else
  fail "backend pod without a template image renders ($(cat "$work/poddef.err"))"
fi
if render crdown "${PG[@]}" "${LISTENERS[@]}" --set provisioner.enabled=true --set provisioner.backend=crd; then
  refute "backend crd: no pod image" "$work/crdown.yaml" 'MICOLD_PROVISION_POD_IMAGE'
else
  fail "backend crd renders ($(cat "$work/crdown.err"))"
fi

if render own "${PG[@]}" "${LISTENERS[@]}" --set provisioner.enabled=true; then
  check "an empty namespace is the release namespace" "$work/own.yaml" '^  namespace: micold$'
  check "an empty advertise URL derives the link Service URL" "$work/own.yaml" 'value: "https://micold-orchestrator-link\.micold\.svc:[0-9]+"'
else
  fail "the release namespace renders ($(cat "$work/own.err"))"
fi

NP=(--set networkPolicy.enabled=true --set networkPolicy.database.cidr=192.0.2.5/32 --set ops.enabled=false --set networkPolicy.gateway.namespaceSelector.matchLabels.a=b)
if render npdef "${PG[@]}" "${NP[@]}"; then
  refute "networkPolicy: no API server egress by default" "$work/npdef.yaml" 'port: 6443'
else
  fail "networkPolicy default renders ($(cat "$work/npdef.err"))"
fi
if render npapi "${PG[@]}" "${NP[@]}" "${LISTENERS[@]}" --set provisioner.enabled=true \
  --set networkPolicy.apiServer.cidr=192.0.2.10/32; then
  check "provisioner: egress to the API server cidr" "$work/npapi.yaml" '^ +cidr: 192\.0\.2\.10/32$'
  check "provisioner: egress to the API server port" "$work/npapi.yaml" '^ +port: 6443$'
else
  fail "provisioner with networkPolicy renders ($(cat "$work/npapi.err"))"
fi
if render npedge "${PG[@]}" "${NP[@]}" --set orchestrator.edgeController.enabled=true; then
  check "edgeController: egress to the API server port" "$work/npedge.yaml" '^ +port: 6443$'
else
  fail "edgeController with networkPolicy renders ($(cat "$work/npedge.err"))"
fi

rejects "provisioner.enabled with state.mode=file is refused" file 'provisioner\.enabled needs state\.mode=postgres' \
  "${LISTENERS[@]}" --set provisioner.enabled=true
# The kind e2e's first run: no enrollment listener, so the orchestrator built no provisioning service
# and answered every add with kind_unavailable "provisioning is not enabled".
rejects "provisioner.enabled without the enrollment listener is refused" noenroll 'provisioner\.enabled needs orchestrator\.enroll\.enabled' \
  "${PG[@]}" --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca --set provisioner.enabled=true
rejects "provisioner.enabled without the link listener is refused" nolink 'provisioner\.enabled needs link\.enabled' \
  "${PG[@]}" --set orchestrator.enroll.enabled=true --set provisioner.enabled=true

finish chart-provisioner
