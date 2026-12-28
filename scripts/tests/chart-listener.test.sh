#!/usr/bin/env bash
# The daemon listener in the micold chart (#2689, FR-011, FR-013, FR-015, SC-003, SC-004): off with
# the provisioner; backend pod renders #1957's pod Role only; backend crd (the default) renders the
# listener, its Role (Deployments, pods read and deleted, never created: #2794), the orchestrator's instance Role, the
# credential Secret and a DaemonTemplate, and no pod Role; listener.enabled=false with backend crd is refused. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

ON=(-f "$ROOT/deploy/environments/e2e/provisioner.yaml")
# The crd backend's templates need the daemon image (the orchestrator image has no shell).
DIMG=(--set daemonTemplates.default.image=micold-daemon:ci)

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

if render crd "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd; then
  c="$work/crd.yaml"
  [ "$(grep -c '^kind: Role$' "$c")" = 2 ] && ok "two Roles: listener and orchestrator-instances" || fail "two Roles"
  refute "no ClusterRole" "$c" '^kind: ClusterRole'
  refute "no pod Role" "$c" 'verbs: \["create", "get", "list", "delete"\]'
  check "listener Deployment" "$c" '^  name: micold-listener$'
  check "listener ServiceAccount used" "$c" 'serviceAccountName: micold-listener$'
  check "instance Role verbs" "$c" 'verbs: \["create", "get", "list", "watch", "delete", "patch"\]'
  check "template Role verbs" "$c" 'verbs: \["get", "list"\]'
  check "lease read" "$c" 'verbs: \["get"\]'
  check "listener claim verbs" "$c" 'verbs: \["get", "list", "watch", "create", "delete"\]'
  # #2794: an instance is a Deployment; Kubernetes makes its pods, the listener never creates one
  # (it deletes the bare pod of a #2689 instance).
  grep -q 'verbs: \["get", "list", "watch", "create", "patch", "delete"\]' <<<"$(grep -A2 'resources: \["deployments"\]' "$c")" &&
    ok "listener deployments verbs" || fail "listener deployments verbs"
  # #2996: patch opens the scheduling gate of a worker's pod.
  grep -q 'verbs: \["get", "list", "watch", "patch", "delete"\]$' <<<"$(grep -A1 'resources: \["pods"\]' "$c")" &&
    ok "listener pods: read, patch and delete, no create" || fail "listener pods: read, patch and delete, no create"
  check "listener secrets verbs" "$c" 'verbs: \["get", "list", "create", "update", "delete"\]'
  check "listener status verbs" "$c" 'verbs: \["get", "patch", "update"\]'
  check "listener lease verbs" "$c" 'verbs: \["get", "list", "watch", "create", "update"\]'
  check "a DaemonTemplate default" "$c" '^kind: DaemonTemplate$'
  check "the template runs the daemon image" "$c" 'image: "micold-daemon:ci"'
  # #2794 M2: a template edit rolls out, one instance at a time by default; the listener watches
  # templates for it.
  check "the template's rolloutConcurrency" "$c" '^  rolloutConcurrency: 1$'
  grep -q 'verbs: \["get", "list", "watch"\]' <<<"$(grep -A1 'resources: \["daemoninstances", "daemontemplates"\]' "$c")" &&
    ok "listener watches templates" || fail "listener watches templates"
  # #2996: the values of a project. The orchestrator writes them and still has no right on what a pod is made of; the
  # listener reads them.
  # The verbs of <resource> in the Role <name>, one rule a line.
  verbs() {
    awk -v name="  name: $1" -v res="\"$2\"" '
      /^---$/ { role = 0; hit = 0 }
      $0 == "kind: Role" { role = 1 }
      role && $0 == name { hit = 1 }
      hit && /^    resources:/ { on = index($0, res) }
      hit && on && /^    verbs:/ { sub(/^ *verbs: /, ""); print }' "$c"
  }
  same() { [ "$2" = "$3" ] && ok "$1" || fail "$1: $2"; }
  same "orchestrator worker settings verbs" "$(verbs micold-orchestrator-instances workersettings)" '["get", "list", "create", "patch", "delete"]'
  same "listener worker settings verbs" "$(verbs micold-listener workersettings)" '["get", "list", "watch"]'
  for k in pods persistentvolumeclaims secrets deployments; do
    same "orchestrator has no right on $k" "$(verbs micold-orchestrator-instances "$k")" ''
  done
  same "orchestrator only reads templates" "$(verbs micold-orchestrator-instances daemontemplates)" '["get", "list"]'
  # #3110: a role's memory limit may be above its request.
  memory() { awk '/^  roles:$/ { on = 1 } /^  storage:$/ { on = 0 } on && /memory:/ { m = 1; next } on && m && /limits:|requests:/ { printf "%s ", $0 } on && !/limits:|requests:/ { m = 0 }' "$1" | tr -d '"' | tr -s ' '; }
  if render memory "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd \
    --set daemonTemplates.default.roles.coordinator.memory.requests=1Gi --set daemonTemplates.default.roles.coordinator.memory.limits=3Gi \
    --set daemonTemplates.default.roles.worker.memory.requests=2Gi --set daemonTemplates.default.roles.worker.memory.limits=8Gi; then
    same "a memory limit above the request, for both roles" "$(memory "$work/memory.yaml")" ' limits: 3Gi requests: 1Gi limits: 8Gi requests: 2Gi '
  else
    fail "a memory limit above the request renders ($(cat "$work/memory.err"))"
  fi
  limits() { grep -A6 '^  workerLimits:$' "$1" | tail -n +2 | tr -d ' "' | tr '\n' ' '; }
  same "the default worker limits" "$(limits "$c")" 'memory: min:1Gi max:12Gi cpu: min:500m max:8 '
  if render limits "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set workerLimits.memory.max=16Gi --set workerLimits.cpu.max=4; then
    same "worker limits from the values" "$(limits "$work/limits.yaml")" 'memory: min:1Gi max:16Gi cpu: min:500m max:4 '
  else
    fail "worker limits render ($(cat "$work/limits.err"))"
  fi
  rejects "a worker limit that is no quantity is refused" badlimit 'workerLimits' \
    "${ON[@]}" "${DIMG[@]}" --set workerLimits.memory.max=lots
  # A values file has no quotes around a number, which Helm then reads as a float: 1.7179869184e+10 is no quantity.
  printf 'workerLimits:\n  memory: {min: 1073741824, max: 17179869184}\n  cpu: {min: 0.5, max: 4}\n' >"$work/numbers-values.yaml"
  if render numbers "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd -f "$work/numbers-values.yaml"; then
    same "worker limits that are numbers" "$(limits "$work/numbers.yaml")" 'memory: min:1073741824 max:17179869184 cpu: min:0.5 max:4 '
  else
    fail "worker limits that are numbers render ($(cat "$work/numbers.err"))"
  fi
  # What the listener refuses (`limits_refusal`), and with it every daemon of the template, the chart does not install.
  refused() {
    rejects "refused worker limits: $1" "limit-$1" "$2" "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd "${@:3}"
  }
  refused memory-min-above-max 'workerLimits\.memory\.min must not be above max' --set workerLimits.memory.min=13Gi
  refused memory-units 'workerLimits\.memory\.min must not be above max' --set workerLimits.memory.min=2G --set workerLimits.memory.max=1900Mi
  refused memory-too-small 'workerLimits\.memory\.min must be at least 64Mi' --set workerLimits.memory.min=63Mi
  refused memory-fraction 'workerLimits' --set-json workerLimits.memory.min=1073741824.5
  refused memory-too-large 'workerLimits\.memory must be quantities like 8Gi' --set workerLimits.memory.max=99999999999Ti
  refused cpu-min-above-max 'workerLimits\.cpu\.min must not be above max' --set-string workerLimits.cpu.min=1500m --set-string workerLimits.cpu.max=1
  refused cpu-too-small 'workerLimits\.cpu must be 50m to 64' --set workerLimits.cpu.min=49m
  refused cpu-too-large 'workerLimits\.cpu must be 50m to 64' --set workerLimits.cpu.max=65
  if render bounds "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set workerLimits.memory.min=64Mi --set workerLimits.memory.max=65536Ki \
    --set-string workerLimits.cpu.min=0.05 --set workerLimits.cpu.max=64; then
    same "the outermost worker limits" "$(limits "$work/bounds.yaml")" 'memory: min:64Mi max:65536Ki cpu: min:0.05 max:64 '
  else
    fail "the outermost worker limits render ($(cat "$work/bounds.err"))"
  fi
  rejects "a cluster without scheduling gates is refused" oldkube '1\.30\.0' "${ON[@]}" "${DIMG[@]}" --kube-version 1.29.4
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

# #2722: a provisioned pod gets every daemon's env (daemons.env) unless the template sets its own.
if render tenv "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set 'daemons.env[0].name=MICOLD_GITHUB_API_URL' \
  --set 'daemons.env[0].value=http://fake-github:8080'; then
  check "the template inherits daemons.env" "$work/tenv.yaml" 'value: "http://fake-github:8080"'
else
  fail "template env renders ($(cat "$work/tenv.err"))"
fi
if render townenv "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set 'daemons.env[0].name=A' --set 'daemons.env[0].value=daemons' \
  --set 'daemonTemplates.default.env[0].name=A' --set 'daemonTemplates.default.env[0].value=template'; then
  check "the template's own env wins" "$work/townenv.yaml" 'value: "template"'
else
  fail "template own env renders ($(cat "$work/townenv.err"))"
fi

# #2794 M2: a new Micold version reaches instances through daemons.image: the template's image
# renders from it when the template sets none, so `helm upgrade` edits the template.
if render dimage "${ON[@]}" --set provisioner.backend=crd --set daemons.image=micold-daemon:next; then
  check "the template's image follows daemons.image" "$work/dimage.yaml" 'image: "micold-daemon:next"'
else
  fail "daemons.image renders ($(cat "$work/dimage.err"))"
fi

# #2852: the three values A6, A8b and C6 install kind with: the template the orchestrator places on, its enrolment bound
# and a template's cap.
if render crdvals "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set provisioner.crd.template=keep \
  --set provisioner.crd.enrolSeconds=30 --set daemonTemplates.default.maxInstances=2; then
  v="$work/crdvals.yaml"
  grep -q 'value: "keep"$' <<<"$(grep -A1 'name: MICOLD_PROVISION_CRD_TEMPLATE$' "$v")" &&
    ok "the orchestrator gets provisioner.crd.template" || fail "the orchestrator gets provisioner.crd.template"
  grep -q 'value: "30"$' <<<"$(grep -A1 'name: MICOLD_PROVISION_CRD_ENROL_SECS$' "$v")" &&
    ok "the orchestrator gets provisioner.crd.enrolSeconds" || fail "the orchestrator gets provisioner.crd.enrolSeconds"
  check "the template's maxInstances" "$v" '^  maxInstances: 2$'
else
  fail "crd values render ($(cat "$work/crdvals.err"))"
fi

rejects "an inherited reserved env name is refused" reservedenv 'must not set HOME' \
  "${ON[@]}" "${DIMG[@]}" --set provisioner.backend=crd --set 'daemons.env[0].name=HOME' --set 'daemons.env[0].value=/x'

rejects "backend crd with listener.enabled=false is refused" nolistener 'needs listener\.enabled=true' \
  "${ON[@]}" --set provisioner.backend=crd --set listener.enabled=false

# T035 (D4): the defaulted (null) enable skips the provisioner when a prerequisite is missing, and
# renders it when all hold; an explicit true fails instead.
rejects "backend crd without a daemon image is refused" noimage 'needs daemons\.image or daemonTemplates\.default\.image' \
  "${ON[@]}" --set provisioner.backend=crd
DEF=("${ON[@]}" "${DIMG[@]}" --set provisioner.enabled=null --set provisioner.backend=crd)
if render deflistener "${DEF[@]}"; then
  check "default enable with prerequisites: listener on" "$work/deflistener.yaml" '^  name: micold-listener$'
else
  fail "default enable renders ($(cat "$work/deflistener.err"))"
fi
if render defskip "${DEF[@]}" --set listener.enabled=false; then
  refute "default enable without the listener: skipped" "$work/defskip.yaml" 'micold-provisioner|micold-listener|^kind: DaemonTemplate$'
else
  fail "default enable without the listener renders ($(cat "$work/defskip.err"))"
fi
if render sqlite; then
  refute "default values (file state): provisioner skipped" "$work/sqlite.yaml" 'micold-provisioner|micold-listener'
else
  fail "default values render"
fi
notes="$(helm install micold "$CHART" --dry-run=client --namespace micold 2>&1)"
case "$notes" in
  *"provisioner is on by default but was skipped: it needs state.mode=postgres"*) ok "NOTES warns about a skipped default" ;;
  *) fail "NOTES warns about a skipped default" ;;
esac
off="$(helm install micold "$CHART" --dry-run=client --namespace micold --set provisioner.enabled=false 2>&1)"
case "$off" in *"was skipped"*) fail "provisioner.enabled=false: no warning" ;; *) ok "provisioner.enabled=false: no warning" ;; esac
rejects "explicit enable on file state is refused" filestate 'needs state\.mode=postgres' \
  "${ON[@]}" --set state.mode=file

# T025: the listener shard's values: two templates, the keep one with retention keep.
if render lisci -f "$ROOT/deploy/environments/e2e/listener.yaml"; then
  [ "$(grep -c '^kind: DaemonTemplate$' "$work/lisci.yaml")" = 2 ] && ok "deploy/environments/e2e/listener.yaml: two DaemonTemplates" || fail "deploy/environments/e2e/listener.yaml: two DaemonTemplates"
  check "deploy/environments/e2e/listener.yaml: retention keep" "$work/lisci.yaml" 'retention: "keep"'
else
  fail "deploy/environments/e2e/listener.yaml renders ($(cat "$work/lisci.err"))"
fi

finish chart-listener
