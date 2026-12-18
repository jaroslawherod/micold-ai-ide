#!/usr/bin/env bash
# The daemon listener in the micold chart (#2689, FR-011, FR-013, FR-015, SC-003, SC-004): off with
# the provisioner; backend pod renders #1957's pod Role only; backend crd (the default) renders the
# listener, its Role, the orchestrator's instance Role, the credential Secret and a DaemonTemplate,
# and no pod Role; listener.enabled=false with backend crd is refused. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

ON=(-f "$CHART/ci/provisioner.yaml")

render off
refute "provisioner off: no DaemonTemplate" "$work/off.yaml" '^kind: DaemonTemplate$'
refute "provisioner off: no listener" "$work/off.yaml" 'micold-listener'

if render pod "${ON[@]}"; then
  p="$work/pod.yaml"
  check "backend pod: the pod Role" "$p" '^  name: micold-provisioner$'
  refute "backend pod: no listener" "$p" 'micold-listener'
  refute "backend pod: no instance Role" "$p" 'orchestrator-instances'
  refute "backend pod: no DaemonTemplate" "$p" '^kind: DaemonTemplate$'
  check "backend pod reaches the orchestrator" "$p" 'value: "pod"'
else
  fail "backend pod renders ($(cat "$work/pod.err"))"
fi

if render crd "${ON[@]}" --set provisioner.backend=crd; then
  c="$work/crd.yaml"
  [ "$(grep -c '^kind: Role$' "$c")" = 2 ] && ok "two Roles: listener and orchestrator-instances" || fail "two Roles"
  refute "no ClusterRole" "$c" '^kind: ClusterRole'
  refute "no pod Role" "$c" 'verbs: \["create", "get", "list", "delete"\]'
  check "listener Deployment" "$c" '^  name: micold-listener$'
  check "listener ServiceAccount used" "$c" 'serviceAccountName: micold-listener$'
  check "instance Role verbs" "$c" 'verbs: \["create", "get", "list", "watch", "delete", "patch"\]'
  check "template Role verbs" "$c" 'verbs: \["get", "list"\]'
  check "lease read" "$c" 'verbs: \["get"\]'
  check "listener pods verbs" "$c" 'verbs: \["get", "list", "watch", "create", "delete"\]'
  check "listener secrets verbs" "$c" 'verbs: \["get", "list", "create", "update", "delete"\]'
  check "listener status verbs" "$c" 'verbs: \["get", "patch", "update"\]'
  check "listener lease verbs" "$c" 'verbs: \["get", "list", "watch", "create", "update"\]'
  check "a DaemonTemplate default" "$c" '^kind: DaemonTemplate$'
  check "the credential Secret" "$c" '^  name: micold-listener-credential$'
  [ "$(grep -c 'secretName: micold-listener-credential$' "$c")" = 2 ] && ok "credential mounted in both Deployments" || fail "credential mounted in both Deployments"
  for v in BACKEND CRD_TEMPLATE LISTENER_CREDENTIAL_FILE LISTENER_LEASE; do
    check "orchestrator gets MICOLD_PROVISION_$v" "$c" "name: MICOLD_PROVISION_$v$"
  done
  check "listener gets its orchestrator URL" "$c" 'value: "https://micold-orchestrator-enroll\.'
  check "listener trusts the orchestrator CA" "$c" 'name: MICOLD_LISTENER_CA_FILE'
else
  fail "backend crd renders ($(cat "$work/crd.err"))"
fi

rejects "backend crd with listener.enabled=false is refused" nolistener 'needs listener\.enabled=true' \
  "${ON[@]}" --set provisioner.backend=crd --set listener.enabled=false

finish chart-listener
