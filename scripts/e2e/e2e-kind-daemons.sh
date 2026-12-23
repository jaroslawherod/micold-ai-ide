# The provisioned daemons of the tokens release (#2838). Sourced by scripts/e2e/e2e-kind.sh before the
# `tokens`, `coordinator`, `access` and daemon-backed `restart` suites; uses its cluster, ns, DAEMON_IMAGE, say
# and the scripts/e2e/e2e-kind-common.sh helpers. Adds three daemons through the client API, each a
# Deployment micold-<id> in $tok_ns, and exports MICOLD_E2E_DAEMON_IDS (crates/micold-e2e/src/daemons.rs).

TOK_VOLUME=/var/lib/micold-daemon
tokk() { e2e_ns_kubectl "$tok_ns" "$@"; }

# tok_wait_online <id>: listed online within 180 s.
tok_wait_online() {
  local i
  for i in $(seq 1 90); do
    e2e_client_call '{"id": 4, "type": "list_daemons"}' |
      jq -e --arg d "$1" '[.rows[]? | select(.id == $d and .status == "online")] | length == 1' >/dev/null && return 0
    sleep 2
  done
  say "daemons: $1 is not online" >&2
  e2e_client_call '{"id": 3, "type": "list_provisioned_daemons"}' | jq -c --arg d "$1" '.rows[]? | select(.id == $d)' >&2 || true
  tokk get deployments,pods,pvc -o wide >&2 || true
  return 1
}

# tok_start_gate <id>: the start gate the kind suites need (the provisioned daemon.toml has none):
# `warn` with a load limit out of reach, as the runner's load is the whole host's, and a worker's share
# of the pod's memory small enough for the suites' sessions (tests/coordinator/harness.rs replaces that
# line). Appended to the config on the volume, then the process restarts to read it: a new pod would
# seed the config afresh.
tok_start_gate() {
  local i
  tokk exec "deployment/micold-$1" -c daemon -- sh -ec \
    "f=$TOK_VOLUME/daemon.toml; chmod u+w \"\$f\"; printf '\n[session.start_gate]\nmode = \"warn\"\nmax_load = 1000000.0\nreserve_mib = 0\nper_unit_mib = 64\nmin_available_mib = 64\n' >>\"\$f\"" || return 1
  tokk exec "deployment/micold-$1" -c daemon -- sh -c 'kill -TERM 1' >/dev/null 2>&1 || true
  for i in $(seq 1 60); do
    [ "$(tokk get pods -l "micold.dev/daemon=$1" \
      -o jsonpath='{.items[0].status.containerStatuses[?(@.name=="daemon")].restartCount}:{.items[0].status.containerStatuses[?(@.name=="daemon")].ready}' 2>/dev/null)" = 1:true ] &&
      return 0
    sleep 2
  done
  say "daemons: $1 did not restart with its start gate" >&2
  return 1
}

# tok_fresh_daemons: a new pod for each daemon tok_daemons made (daemons that already existed are left alone), with its start gate again (a new pod seeds
# daemon.toml afresh). kubelet's crash backoff counts per pod, so what follows starts with none of the restarts the
# suites before made (#2621).
tok_fresh_daemons() {
  local id
  [ "${tok_made:-}" = 1 ] || return 0
  e2e_owner_signin "$ns" || return 1
  for id in ${MICOLD_E2E_DAEMON_IDS//,/ }; do
    tokk rollout restart "deployment/micold-$id" >/dev/null &&
      tokk rollout status "deployment/micold-$id" --timeout=180s >/dev/null &&
      tok_start_gate "$id" && tok_wait_online "$id" || return 1
  done
}

# tok_daemons: with MICOLD_E2E_DAEMON_IDS already set (a run against daemons that exist), nothing;
# else three daemons, online, the third announcing only `sessions` (a daemon of an older
# release, SC-012): the template is one for all, so its Deployment alone gets the variable; the
# listener leaves it, as it patches a pod template only when the DaemonTemplate's hash changes.
tok_daemons() {
  local i id ids=()
  [ -z "${MICOLD_E2E_DAEMON_IDS:-}" ] || return 0
  e2e_owner_signin "$ns" || return 1
  for i in 0 1 2; do
    id="$(e2e_add_start "e2e-daemon-$i")" || return 1
    tok_wait_online "$id" || return 1
    ids+=("$id")
  done
  # Placement breaks a tie of load by id, and the suites expect it to go to the first daemon.
  if [[ "${ids[0]}" > "${ids[1]}" ]]; then
    ids=("${ids[1]}" "${ids[0]}" "${ids[2]}")
  fi
  tokk set env "deployment/micold-${ids[2]}" -c daemon MICOLD_LINK_CAPABILITIES=sessions >/dev/null &&
    tokk rollout status "deployment/micold-${ids[2]}" --timeout=180s >/dev/null || return 1
  for id in "${ids[@]}"; do
    tok_start_gate "$id" && tok_wait_online "$id" || return 1
  done
  MICOLD_E2E_DAEMON_IDS="$(IFS=,; echo "${ids[*]}")"
  export MICOLD_E2E_DAEMON_IDS
  tok_made=1
  say "daemons: $MICOLD_E2E_DAEMON_IDS"
}

# tok_end_units: marks the units the suites before left `running` as done. Placement counts them as a
# daemon's load, and the coordinator and access suites assert how it spreads workers by load.
tok_end_units() {
  kubectl --context "kind-$cluster" -n "$ns" exec micold-postgres-0 -- sh -c \
    'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "${POSTGRES_DB:-$POSTGRES_USER}" -c "update units set state = '"'"'done'"'"' where state = '"'"'running'"'"'"'
}

# tok_release: the sessions namespace, the CA and link certificate, the CRDs, the release with the
# token store and the listener, and the Service name the daemons clone from.
tok_release() {
  local work
  kubectl --context "kind-$cluster" create namespace "$tok_ns" >/dev/null 2>&1 || true
  work="$(mktemp -d "${TMPDIR:-/tmp}/micold-e2e-tok-XXXXXX")"
  make_ca_and_link_secrets "$work" || { rm -rf "$work"; return 1; }
  rm -rf "$work"
  # helm installs crds/ only on a first install, and this is an upgrade.
  kubectl --context "kind-$cluster" apply --server-side --force-conflicts -f "$CHART/crds/" >/dev/null || return 1
  # The daemons run in another namespace: the name they clone from points back at the release's.
  tokk create service externalname fake-github --external-name "fake-github.$ns.svc.cluster.local" >/dev/null || return 1
  install_chart wait 300s -f "$CHART/ci/auth.yaml" -f "$CHART/ci/listener.yaml" -f "$CHART/ci/tokens.yaml" \
    --set database.existingSecret=null --set "provisioner.namespace=$tok_ns" --set provisioner.advertiseUrl= \
    --set "daemonTemplates.default.image=$DAEMON_IMAGE" --set "daemonTemplates.keep.image=$DAEMON_IMAGE"
}

# tok_files_pod: the pod `orchestrator-files`, with a shell and the orchestrator's data volume
# read-only as the user that owns it: the orchestrator's image has no shell to list its files
# (tests/tokens/issue_tracker.rs). The caller deletes it: it holds the claim.
tok_files_pod() {
  kubectl --context "kind-$cluster" -n "$ns" get pods -l app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator -o json |
    jq --arg image "$DAEMON_IMAGE" '.items[0].spec | {apiVersion: "v1", kind: "Pod", metadata: {name: "orchestrator-files"},
      spec: {securityContext, automountServiceAccountToken: false,
        containers: [{name: "files", image: $image, imagePullPolicy: "IfNotPresent", command: ["sleep", "infinity"],
          securityContext: .containers[0].securityContext,
          volumeMounts: [{name: "data", mountPath: "/var/lib/micold", readOnly: true}]}],
        volumes: [.volumes[] | select(.name == "data")]}}' |
    kubectl --context "kind-$cluster" -n "$ns" apply -f - &&
    kubectl --context "kind-$cluster" -n "$ns" wait pod/orchestrator-files --for=condition=Ready --timeout=120s
}
