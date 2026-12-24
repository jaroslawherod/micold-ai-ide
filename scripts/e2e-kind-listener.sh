# The `listener` shard of scripts/e2e-kind.sh (#2689, FR-018; plan.md *kind e2e plan*): the crd
# backend's daemon listener on kind. Sourced by scripts/e2e-kind.sh with MICOLD_E2E_LISTENER=1, after
# the other suites; uses its cluster, ns, CHART, install_chart, make_ca_and_link_secrets, note_rc
# and the scripts/e2e-kind-common.sh helpers. Every miss is a `listener_fail`; the run goes on.
# Steps A1..A10 (with A8b), #2794 M1's B1..B4 (an instance is a Deployment), M2's B5..B9 (a
# template change rolls out, paced; storage drift is reported) and the leak check.
#
# #2852: on a pull request (MICOLD_E2E_SET=pr) a step scripts/ci-kind-checks.txt declares for the full set is left
# out: `kind_step` asks. What stays needs none of them: A1 to A5, B1, B5, A8 and the leak check.
#
# #2830: the steps take over 20 minutes on one cluster, so the full set runs them as two shards, each on its
# own cluster, with MICOLD_E2E_LISTENER_PART: `a` is A1..A7, B1, B2, B3, B5..B9 (the first
# instance's life and its template rollouts), `b` is A3 (an instance to stop), A8, B4, A8b, A9 and
# A10 (stop and remove, migration, other templates and failures); both end with the leak check.
# Unset, every step runs, as a local run does.

lis_ns="${MICOLD_E2E_LISTENER_NAMESPACE:-$ns-sessions}"
lis_part="${MICOLD_E2E_LISTENER_PART:-}"
# lis_in <part>: the steps of that part run: an unset part runs them all.
lis_in() { [ -z "$lis_part" ] || [ "$lis_part" = "$1" ]; }
lisk() { e2e_ns_kubectl "$lis_ns" "$@"; }
listener_fail() {
  say "listener: FAIL $*" >&2
  note_rc 1
  listener_failed=1
  listener_fails=$((${listener_fails:-0} + 1))
}
# listener_ok <step>: the step's result: ok only when no listener_fail since the last step ended.
listener_ok() {
  if [ "${listener_fails:-0}" = "$listener_step_mark" ]; then
    say "listener: $* ok"
  else
    say "listener: $* FAILED ($((listener_fails - listener_step_mark)) miss(es))" >&2
  fi
  listener_step_mark="${listener_fails:-0}"
}
listener_failed=0
listener_fails=0
# Under the caller's `set -e`, a command that fails outside a listener_fail guard would end the run
# with no word of where: say the line and the command first.
trap 'say "listener: ERR exit $? at line $LINENO: $BASH_COMMAND" >&2' ERR
listener_step_mark=0
# The listener's ServiceAccount lives in the release namespace; its Role is in the sessions one.
lis_sa="system:serviceaccount:$ns:micold-listener"
prov_sa_name="system:serviceaccount:$ns:micold-provisioner"
# The release's values: the listener file plus postgres in the release (no database in kind).
# The templates run the daemon image built for this run (ci/listener.yaml's is a placeholder).
lis_values=(-f "$CHART/ci/auth.yaml" -f "$CHART/ci/listener.yaml" --set database.existingSecret=null
  --set "daemonTemplates.default.image=$DAEMON_IMAGE" --set "daemonTemplates.keep.image=$DAEMON_IMAGE"
  --set postgres.enabled=true --set "provisioner.namespace=$lis_ns" --set provisioner.advertiseUrl=)

# listener_dump: the listener's objects and the Lease, into the failure logs.
listener_dump() {
  mkdir -p "$log_dir"
  lisk get daemontemplates,daemoninstances -o yaml >"$log_dir/listener-objects.yaml" 2>&1 || true
  lisk get lease micold-listener -o yaml >"$log_dir/listener-lease.yaml" 2>&1 || true
  lisk get deployments,pods,pvc,secrets -o wide >"$log_dir/listener-sessions.txt" 2>&1 || true
}

# listener_diagnose <id>: into the job log itself (the e2e-logs artifact may be unreachable): the
# daemon's row with its failure, its DaemonInstance, the sessions namespace's objects and events,
# the listener's and the orchestrator's logs.
listener_diagnose() {
  {
    say "listener: diagnose $1: row"
    e2e_client_call '{"id": 4, "type": "list_provisioned_daemons"}' |
      jq -c --arg d "$1" '.rows[]? | select(.id == $d)' || true
    say "listener: diagnose $1: DaemonInstance"
    lisk get daemoninstance "micold-$1" -o yaml || true
    lisk get daemoninstances,daemontemplates,deployments,pods,pvc -o wide || true
    lisk get events --sort-by=.lastTimestamp | tail -n 30 || true
    say "listener: diagnose $1: listener logs"
    k -n "$ns" logs -l app.kubernetes.io/component=listener --all-containers --prefix --tail=80 || true
    say "listener: diagnose $1: orchestrator logs"
    k -n "$ns" logs deployment/micold-orchestrator --all-containers --tail=200 |
      grep -Ei "provision|listener|instance|crd|lease|warn|error" | tail -n 80 || true
  } >&2 2>&1
}

# listener_install [helm args...]: the listener release with extra arguments, then both rollouts.
listener_install() {
  install_chart wait 300s "${lis_values[@]}" --force-conflicts "$@" || return 1
  k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null &&
    k -n "$ns" rollout status deployment/micold-orchestrator --timeout=180s >/dev/null || return 1
  # An old replica that is terminating still leads and makes pods from the old values (A9, A10): wait until none is left.
  local i
  for i in $(seq 1 60); do
    [ -z "$(k -n "$ns" get pods -l app.kubernetes.io/component=listener -o json | jq -r '.items[] | select(.metadata.deletionTimestamp != null) | .metadata.name')" ] && return 0
    sleep 2
  done
  return 1
}

# listener_add_start <name>: add and start a daemon; prints its id.
listener_add_start() { e2e_add_start "$1"; }

# listener_row <id> <field>: the field of the daemon's list_provisioned_daemons row.
listener_row() {
  e2e_client_call '{"id": 3, "type": "list_provisioned_daemons"}' |
    jq -r --arg d "$1" --arg f "$2" '.rows[]? | select(.id == $d) | .[$f] // empty | tostring'
}

# listener_wait_state <id> <state> [tries]: the row reaches the state within tries*2 seconds.
listener_wait_state() {
  local i
  for i in $(seq 1 "${3:-60}"); do
    [ "$(listener_row "$1" state)" = "$2" ] && return 0
    sleep 2
  done
  return 1
}

# listener_phase <instance>: the instance's status.phase (and reason, after a slash).
listener_phase() {
  lisk get daemoninstance "$1" -o jsonpath='{.status.phase}/{.status.reason}' 2>/dev/null
}

# listener_wait_phase <instance> <phase/reason> [tries]: the instance reaches it within tries*2 s.
listener_wait_phase() {
  local i
  for i in $(seq 1 "${3:-30}"); do
    [ "$(listener_phase "$1")" = "$2" ] && return 0
    sleep 2
  done
  return 1
}

# listener_show <instance> [daemon]: the instance's yaml and the daemon's row, for a miss.
listener_show() {
  say "listener: instance $1:" >&2
  lisk get daemoninstance "$1" -o yaml >&2 2>&1 || true
  [ -z "${2:-}" ] || say "listener: row $2: $(e2e_client_call '{"id": 3, "type": "list_provisioned_daemons"}' |
    jq -c --arg d "$2" '.rows[]? | select(.id == $d)')" >&2
}

# listener_stop <daemon>: stop it, confirming the sessions the orchestrator names (an unknown
# session list right after an orchestrator restart asks for confirmation).
listener_stop() {
  local answer sessions
  answer="$(e2e_client_call "{\"id\": 10, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$1\", \"confirm_sessions\": []}")" || return 1
  sessions="$(jq -c '.sessions // empty' <<<"$answer")"
  if [ -n "$sessions" ]; then
    answer="$(e2e_client_call "{\"id\": 10, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$1\", \"confirm_sessions\": $sessions}")" || return 1
  fi
  case "$answer" in *'"error'* | *confirmation_required*) say "listener: stop answered: $answer" >&2; return 1 ;; esac
}

# listener_live_pods <selector>: the names of the selector's pods that are not being deleted (a
# Deployment's replacement pod starts while the old one terminates).
listener_live_pods() {
  lisk get pods -l "$1" -o json 2>/dev/null |
    jq -r '.items[] | select(.metadata.deletionTimestamp == null) | .metadata.name' || true
}

# listener_claim_uid <selector>: the uid of the selector's volume claim.
listener_claim_uid() {
  lisk get pvc -l "$1" -o jsonpath='{.items[*].metadata.uid}' 2>/dev/null || true
}

# listener_replicas <instance>: its Deployment's spec.replicas, empty without one.
listener_replicas() {
  lisk get deployment "$1" -o jsonpath='{.spec.replicas}' 2>/dev/null || true
}

# listener_scale <n>: the listener Deployment at n replicas; at 0 its pods are gone too (a
# terminating replica still leads), otherwise it is rolled out.
listener_scale() {
  k -n "$ns" scale deployment/micold-listener --replicas="$1" >/dev/null || return 1
  if [ "$1" = 0 ]; then
    k -n "$ns" wait --for=delete pod -l app.kubernetes.io/component=listener --timeout=120s >/dev/null 2>&1
  else
    k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null
  fi
}

# listener_hash <instance>: the template hash on its Deployment's pod template.
listener_hash() {
  lisk get deployment "$1" -o jsonpath='{.spec.template.metadata.annotations.micold\.dev/template-hash}' 2>/dev/null || true
}

# listener_pod_uid <selector>: the uid of the selector's live pod(s).
listener_pod_uid() {
  lisk get pods -l "$1" -o json 2>/dev/null |
    jq -r '[.items[] | select(.metadata.deletionTimestamp == null) | .metadata.uid] | join(" ")' || true
}

# listener_wait_rolled <instance> <selector> <old pod uid> <step> [tries]: the instance's pod is
# replaced and the instance Ready again within tries*2 s; a second live pod at any time is a miss
# (Recreate on a ReadWriteOnce claim).
listener_wait_rolled() {
  local uid two=0
  for _ in $(seq 1 "${5:-120}"); do
    uid="$(listener_pod_uid "$2")"
    [ "$(wc -w <<<"$uid")" -le 1 ] || two=1
    [ -n "$uid" ] && [ "$uid" != "$3" ] && [ "$(listener_phase "$1")" = "Ready/" ] && break
    sleep 2
  done
  [ "$two" = 0 ] || listener_fail "$4 two live pods of $1 during the rollout"
  [ -n "$uid" ] && [ "$uid" != "$3" ] && [ "$(listener_phase "$1")" = "Ready/" ]
}

# listener_template_patch <json>: merge-patch the default DaemonTemplate, then clear its field
# owners: kubectl-patch would own the patched fields, and the next helm upgrade (server-side
# apply) would fail on the conflict; with no owner, helm takes them back and puts the chart's back.
listener_template_patch() {
  lisk patch daemontemplate default --type merge -p "$1" >/dev/null &&
    lisk patch daemontemplate default --type json \
      -p '[{"op": "replace", "path": "/metadata/managedFields", "value": [{}]}]' >/dev/null
}

listener_setup() {
  k create namespace "$lis_ns" >/dev/null 2>&1 || true
  if ! k -n "$ns" get secret micold-ca micold-link-tls >/dev/null 2>&1; then
    k -n "$ns" delete secret micold-ca micold-link-tls --ignore-not-found >/dev/null 2>&1 || true
    local work
    work="$(mktemp -d "${TMPDIR:-/tmp}/micold-e2e-lis-XXXXXX")"
    make_ca_and_link_secrets "$work" || { rm -rf "$work"; return 1; }
    rm -rf "$work"
  fi
  # helm installs crds/ only on a first install and never upgrades them: the documented step.
  k apply --server-side --force-conflicts -f "$CHART/crds/" >/dev/null || return 1
  listener_install || return 1
  e2e_owner_signin "$ns"
}

if [ -n "$lis_part" ] && [ "$lis_part" != a ] && [ "$lis_part" != b ]; then
  listener_fail "MICOLD_E2E_LISTENER_PART is '$lis_part', expected a, b or unset"
elif ! command -v websocat >/dev/null 2>&1 || ! command -v jq >/dev/null 2>&1; then
  listener_fail "needs websocat and jq on PATH (scripts/install-kube-tools.sh websocat)"
elif ! listener_setup; then
  listener_fail "setup (CRDs, release, owner sign-in)"
else
  if lis_in a; then
  # A1: two listener pods, one Lease holder, the default template.
  ready="$(k -n "$ns" get deployment micold-listener -o jsonpath='{.status.readyReplicas}')"
  [ "$ready" = 2 ] || listener_fail "A1 listener ready replicas $ready, expected 2"
  holder="$(lisk get lease micold-listener -o jsonpath='{.spec.holderIdentity}' 2>/dev/null)"
  [ -n "$holder" ] || listener_fail "A1 the Lease has no holder"
  lisk get daemontemplate default >/dev/null 2>&1 || listener_fail "A1 no DaemonTemplate default"
  listener_ok A1

  # A2: RBAC. The orchestrator creates instances only; the listener stays in the sessions namespace.
  for what in pods secrets persistentvolumeclaims deployments.apps; do
    [ "$(k auth can-i create "$what" -n "$lis_ns" --as="$prov_sa_name")" = no ] ||
      listener_fail "A2 the orchestrator may create $what"
  done
  # #2794: the listener makes Deployments; Kubernetes makes their pods.
  [ "$(k auth can-i create deployments.apps -n "$lis_ns" --as="$lis_sa")" = yes ] ||
    listener_fail "A2 the listener may not create deployments"
  # It deletes pods only for the bare pod of an M7 instance (B4), and never creates one.
  [ "$(k auth can-i create pods -n "$lis_ns" --as="$lis_sa")" = no ] || listener_fail "A2 the listener may create pods"
  [ "$(k auth can-i delete pods -n "$lis_ns" --as="$lis_sa")" = yes ] || listener_fail "A2 the listener may not delete pods"
  [ "$(k auth can-i create daemoninstances.micold.dev -n "$lis_ns" --as="$prov_sa_name")" = yes ] ||
    listener_fail "A2 the orchestrator may not create daemoninstances"
  [ "$(k auth can-i get pods -n kube-system --as="$lis_sa")" = no ] || listener_fail "A2 the listener may read kube-system"
  if k get clusterrolebindings -o json | jq -e --arg a micold-listener --arg b micold-provisioner \
    '[.items[].subjects[]? | select(.kind == "ServiceAccount" and (.name == $a or .name == $b))] | length > 0' >/dev/null; then
    listener_fail "A2 a ClusterRoleBinding names a micold ServiceAccount"
  fi
  lis_token="$(k -n "$ns" create token micold-listener 2>/dev/null || true)"
  [ -n "$lis_token" ] || listener_fail "A2 no token for the listener's ServiceAccount"
  api="$(k config view --minify -o jsonpath='{.clusters[0].cluster.server}')"
  code="$(curl -sk -o /dev/null -w '%{http_code}' -X POST "$api/api/v1/namespaces/kube-system/pods" \
    -H "Authorization: Bearer $lis_token" -H 'Content-Type: application/json' \
    -d '{"apiVersion":"v1","kind":"Pod","metadata":{"name":"e2e-forbidden"},"spec":{"containers":[{"name":"c","image":"busybox"}]}}')"
  [ "$code" = 403 ] || listener_fail "A2 listener pod create in kube-system answered $code, expected 403"
  listener_ok A2
  fi

  # A3: add and start; the instance, its pod with the template's limits, Ready, running (SC-001).
  if ! did="$(listener_add_start e2e)"; then
    listener_fail "A3 add and start"
  else
    inst="micold-$did"
    sel="micold.dev/daemon=$did"
    a3_fails="${listener_fails:-0}"
    listener_wait_state "$did" running || listener_fail "A3 $did is $(listener_row "$did" state), not running"
    for _ in $(seq 1 15); do
      phase="$(listener_phase "$inst" || echo "<no instance>")"
      [ "$phase" = "Ready/" ] && break
      sleep 2
    done
    [ "$phase" = "Ready/" ] || listener_fail "A3 instance $inst is '$phase'"
    lim="$(lisk get pods -l "$sel" -o jsonpath='{.items[*].spec.containers[0].resources.requests.cpu} {.items[*].spec.containers[0].resources.limits.memory}')"
    [ "$lim" = "250m 268435456" ] || listener_fail "A3 pod limits '$lim'"
    [ "${listener_fails:-0}" = "$a3_fails" ] || listener_diagnose "$did"
    listener_ok A3

    if lis_in a; then
    # A4: a session opens on the daemon in that pod over its link; still one pod, one instance
    # (SC-006, US2.1). The project is a repository made on the daemon's volume; the session's
    # provider need not be installed: create_session answers with the session's id either way.
    repo=/var/lib/micold-daemon/e2e-repo
    pod="$(lisk get pods -l "$sel" -o name | head -n1)"
    if [ -z "$pod" ]; then
      listener_fail "A4 no pod of $did"
    elif ! lisk exec "$pod" -c daemon -- sh -c \
      "git init -q $repo && git -C $repo -c user.name=e2e -c user.email=e2e@example.invalid commit -q --allow-empty -m init"; then
      listener_fail "A4 git init in $pod"
    fi
    e2e_client_call "{\"id\": 4, \"type\": \"add_project\", \"daemon\": \"$did\", \"path\": \"$repo\"}" >/dev/null ||
      listener_fail "A4 add_project on $did"
    snap="$(e2e_client_call '{"id": 5, "type": "subscribe"}')" || listener_fail "A4 subscribe"
    project="$(jq -r '[.snapshot.projects[] | select(tostring | contains("e2e-repo"))][0].id // empty' <<<"$snap")"
    location="$(jq -r --arg p "$project" '[.snapshot.locations[] | select(.project_id == $p and .is_default)][0].id // empty' <<<"$snap")"
    [ -n "$project" ] && [ -n "$location" ] || listener_fail "A4 no project or location for $repo: $snap"
    created="$(e2e_client_call "{\"id\": 6, \"type\": \"create_session\", \"daemon\": \"$did\", \"project\": \"$project\", \"location\": \"$location\", \"kind\": {\"provider\": \"codex\"}}")" ||
      listener_fail "A4 create_session on $did"
    jq -e '.session // empty' >/dev/null 2>&1 <<<"$created" || listener_fail "A4 create_session answered: $created"
    [ "$(lisk get pods -l "$sel" -o name | wc -l)" = 1 ] || listener_fail "A4 pod count of $did is not 1"
    [ "$(lisk get daemoninstances -o name | wc -l)" = 1 ] || listener_fail "A4 daemoninstance count is not 1"
    listener_ok A4

    # B1 (#2794): the instance is one Deployment (one replica, Recreate, owned by the instance);
    # its pod belongs to the Deployment's ReplicaSet, no bare pod; the status names both.
    dep="$(lisk get deployment "$inst" -o json 2>/dev/null || true)"
    if [ -z "$dep" ]; then
      listener_fail "B1 no Deployment $inst"
    else
      [ "$(jq -r '.spec.replicas' <<<"$dep")" = 1 ] || listener_fail "B1 replicas $(jq -c '.spec.replicas' <<<"$dep")"
      [ "$(jq -r '.spec.strategy.type' <<<"$dep")" = Recreate ] || listener_fail "B1 strategy $(jq -c '.spec.strategy' <<<"$dep")"
      [ "$(jq -r '.metadata.ownerReferences[0].kind' <<<"$dep")" = DaemonInstance ] || listener_fail "B1 the Deployment is not owned by the instance"
    fi
    bare="$(lisk get pods -l "$sel" -o json 2>/dev/null |
      jq -r '[.items[] | select(([.metadata.ownerReferences[]?.kind] | index("ReplicaSet")) == null) | .metadata.name] | join(" ")' || true)"
    [ -z "$bare" ] || listener_fail "B1 bare pod(s) of $did: $bare"
    [ "$(lisk get daemoninstance "$inst" -o jsonpath='{.status.workloadName}' 2>/dev/null)" = "$inst" ] ||
      listener_fail "B1 status.workloadName is not $inst"
    [ "$(lisk get daemoninstance "$inst" -o jsonpath='{.status.podName}' 2>/dev/null)" = "$(listener_live_pods "$sel" | head -n1)" ] ||
      listener_fail "B1 status.podName is not the running pod"
    listener_ok B1

    # A5 (#2915): a worker instance gets exactly one pod, with the limits of the template's worker
    # entry, and nothing is left after its deletion; forbidden fields are refused. Its provisioned row
    # is written by hand, so that the orchestrator gives its daemon an enrolment token.
    k -n "$ns" exec micold-postgres-0 -c postgres -- psql -v ON_ERROR_STOP=1 -U micold -d micold -tAc \
      "insert into provisioned_daemons (tenant_id, id, name, kind, settings, desired, state, attempt, created_by, created_at, updated_at, role, parent)
       select tenant_id, 'e2e-worker', 'e2e-worker', kind, settings, 'running', '{\"state\":\"starting\",\"step\":\"create_pod\",\"since\":1}', 1, created_by, created_at, updated_at, 'worker', 'e2e'
       from provisioned_daemons where id = '$did'" >/dev/null || listener_fail "A5 the worker's row"
    printf 'apiVersion: micold.dev/v1alpha1\nkind: DaemonInstance\nmetadata: {name: micold-e2e-worker}\nspec: {templateRef: {name: default}, daemonId: e2e-worker, displayName: e2e-worker, role: worker, parent: {name: coordinator-e2e}}\n' | lisk apply -f - >/dev/null || listener_fail "A5 worker apply"
    wsel="micold.dev/daemon=e2e-worker"
    for _ in $(seq 1 60); do
      [ "$(listener_phase micold-e2e-worker)" = "Ready/" ] && break
      sleep 2
    done
    [ "$(listener_phase micold-e2e-worker)" = "Ready/" ] || listener_fail "A5 worker is $(listener_phase micold-e2e-worker)"
    [ "$(lisk get pods -l "$wsel" -o name | wc -l)" = 1 ] || listener_fail "A5 the worker's pod count is not 1"
    lim="$(lisk get pods -l "$wsel" -o jsonpath='{.items[*].spec.containers[0].resources.limits.cpu} {.items[*].spec.containers[0].resources.limits.memory}')"
    [ "$lim" = "200m 201326592" ] || listener_fail "A5 the worker's pod limits '$lim'"
    lisk delete daemoninstance micold-e2e-worker --ignore-not-found --wait=false >/dev/null 2>&1 || true
    for kind in deployment pod secret pvc; do
      e2e_wait_gone "$lis_ns" "$kind" "$wsel" 60 || listener_fail "A5 a $kind of the worker is left"
    done
    # The instance has no such label: ask for it by name. A6 counts the instances that are left.
    for _ in $(seq 1 30); do
      left="$(lisk get daemoninstance micold-e2e-worker --ignore-not-found -o name)"
      [ -z "$left" ] && break
      sleep 2
    done
    [ -z "$left" ] || listener_fail "A5 the worker's instance is left"
    k -n "$ns" exec micold-postgres-0 -c postgres -- psql -U micold -d micold -tAc \
      "delete from provisioned_daemons where id = 'e2e-worker'" >/dev/null || listener_fail "A5 the worker's row stays"
    if printf 'apiVersion: micold.dev/v1alpha1\nkind: DaemonInstance\nmetadata: {name: e2e-forbidden}\nspec: {templateRef: {name: default}, daemonId: e2e-forbidden, displayName: e2e-forbidden, role: coordinator, image: evil, privileged: true}\n' |
      lisk apply --validate=strict -f - >/dev/null 2>&1; then
      listener_fail "A5 forbidden fields accepted under strict validation"
    fi
    listener_ok A5

    if kind_step e2e-kind-listener.sh A6; then
    # A6: maxInstances 2: with the A3 instance, a second fits and a third is TemplateFull until the
    # second goes (US5.1).
    for n in 2 3; do
      printf 'apiVersion: micold.dev/v1alpha1\nkind: DaemonInstance\nmetadata: {name: e2e-max%s}\nspec: {templateRef: {name: default}, daemonId: e2e-max%s, displayName: e2e-max%s, role: coordinator}\n' "$n" "$n" "$n" |
        lisk apply -f - >/dev/null || listener_fail "A6 apply e2e-max$n"
      sleep 5
    done
    sleep 5
    [ "$(listener_phase e2e-max3)" = "Pending/TemplateFull" ] || listener_fail "A6 third instance is $(listener_phase e2e-max3)"
    [ -z "$(lisk get pods -l micold.dev/daemon=e2e-max3 -o name)" ] || listener_fail "A6 a pod for the third instance"
    lisk delete daemoninstance e2e-max2 --wait=false >/dev/null 2>&1 || true
    freed=0
    for i in $(seq 1 30); do
      case "$(listener_phase e2e-max3)" in Pending/TemplateFull | "") ;; *) freed=1; break ;; esac
      sleep 2
    done
    [ "$freed" = 1 ] || listener_fail "A6 the third instance stayed TemplateFull after the second went"
    lisk delete daemoninstance e2e-max3 --ignore-not-found --wait=false >/dev/null 2>&1 || true
    for n in 2 3; do e2e_wait_gone "$lis_ns" daemoninstance "micold.dev/daemon=e2e-max$n" 30 || true; done
    listener_ok A6
    fi

    if kind_step e2e-kind-listener.sh A7; then
    # A7: a deleted pod is repaired; never two pods at once (SC-005).
    # items[*], not items[0]: kubectl's jsonpath exits 1 on an empty list, which under set -e ended
    # the run right after "A6 ok" with no output.
    old="$(lisk get pods -l "$sel" -o jsonpath='{.items[*].metadata.uid}' 2>/dev/null || true)"
    [ -n "$old" ] || listener_fail "A7 no pod of $did before the delete"
    lisk delete pods -l "$sel" --wait=false >/dev/null || listener_fail "A7 delete the pod of $did"
    # The orchestrator restarts mid-flight: it must not create a second instance (US4.2).
    k -n "$ns" rollout restart deployment/micold-orchestrator >/dev/null || listener_fail "A7 orchestrator restart"
    repaired=0
    for i in $(seq 1 60); do
      # A Deployment's new pod starts while the deleted one terminates: count the live ones.
      [ "$(listener_live_pods "$sel" | wc -l)" -le 1 ] || listener_fail "A7 two pods of $did"
      now="$(lisk get pods -l "$sel" -o json 2>/dev/null |
        jq -r '[.items[] | select(.metadata.deletionTimestamp == null) | .metadata.uid] | join(" ")' || true)"
      if [ -n "$now" ] && [ "$now" != "$old" ] && [ "${now// /}" = "$now" ] && [ "$(listener_phase "$inst")" = "Ready/" ]; then repaired=1; break; fi
      sleep 2
    done
    [ "$repaired" = 1 ] || listener_fail "A7 the pod of $did was not repaired"
    k -n "$ns" rollout status deployment/micold-orchestrator --timeout=180s >/dev/null &&
      e2e_owner_signin "$ns" || listener_fail "A7 orchestrator back after the restart"
    [ "$(lisk get daemoninstances -o name | wc -l)" = 1 ] || listener_fail "A7 a second instance after the orchestrator restart"
    listener_wait_state "$did" running || listener_fail "A7 $did not running after the repair"
    listener_ok A7
    fi

    if kind_step e2e-kind-listener.sh B2; then
    # B2: with the listener scaled to 0, a killed pod is replaced by Kubernetes alone; the
    # instance is Ready again once the listener is back.
    old="$(listener_live_pods "$sel")"
    replaced=""
    if ! listener_scale 0; then
      listener_fail "B2 scale the listener to 0"
    else
      lisk delete pod "$old" --wait=false >/dev/null 2>&1 || listener_fail "B2 delete pod $old"
      replaced=""
      for i in $(seq 1 60); do
        replaced="$(listener_live_pods "$sel" | grep -vx "$old" | head -n1 || true)"
        [ -n "$replaced" ] && break
        sleep 2
      done
      if [ -z "$replaced" ]; then
        listener_fail "B2 Kubernetes did not replace $old"
      else
        lisk wait --for=condition=Ready "pod/$replaced" --timeout=180s >/dev/null 2>&1 || listener_fail "B2 $replaced not Ready"
      fi
    fi
    listener_scale 2 || listener_fail "B2 scale the listener back to 2"
    listener_wait_phase "$inst" "Ready/" 30 || { listener_fail "B2 instance is $(listener_phase "$inst")"; listener_show "$inst" "$did"; }
    # The phase was Ready before the listener left, so it proves no pass yet: the new leader takes
    # the Lease once the old one lapses, and nothing watches pods, so a later pass (resync 30 s)
    # may be the one that names the replacement.
    for _ in $(seq 1 45); do
      named="$(lisk get daemoninstance "$inst" -o jsonpath='{.status.podName}' 2>/dev/null || true)"
      [ "$named" = "$replaced" ] && break
      sleep 2
    done
    [ "$named" = "$replaced" ] || listener_fail "B2 status.podName is '$named', not $replaced"
    listener_wait_state "$did" running || listener_fail "B2 $did not running after the pod was replaced"
    listener_ok B2
    fi

    if kind_step e2e-kind-listener.sh B7; then
    # B7 (#2794 M2): a listener restart with unchanged inputs rolls nothing out: the same pod.
    uid="$(listener_pod_uid "$sel")"
    hash="$(listener_hash "$inst")"
    [ -n "$hash" ] || listener_fail "B7 no template hash on the Deployment $inst"
    { k -n "$ns" rollout restart deployment/micold-listener >/dev/null &&
      k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null; } ||
      listener_fail "B7 listener restart"
    # The new leader takes the Lease, then passes over every instance at least once (resync 30 s).
    sleep 45
    [ "$(listener_pod_uid "$sel")" = "$uid" ] || listener_fail "B7 the pod of $did was replaced with no input changed"
    [ "$(listener_hash "$inst")" = "$hash" ] || listener_fail "B7 the template hash changed: $(listener_hash "$inst")"
    listener_wait_phase "$inst" "Ready/" 15 || listener_fail "B7 instance is $(listener_phase "$inst")"
    listener_ok B7
    fi

    # B5: a template resources edit replaces the pod (never two), with the new request; the
    # instance is Ready, the daemon runs, the orchestrator's project and session and the volume's
    # repository are still there.
    uid="$(listener_pod_uid "$sel")"
    hash="$(listener_hash "$inst")"
    claim="$(listener_claim_uid "$sel")"
    listener_template_patch '{"spec":{"roles":{"coordinator":{"cpu":{"requests":"300m","limits":"300m"}}}}}' || listener_fail "B5 template edit"
    listener_wait_rolled "$inst" "$sel" "$uid" B5 ||
      { listener_fail "B5 the pod of $did was not replaced, instance $(listener_phase "$inst")"; listener_show "$inst" "$did"; }
    rolled="$(listener_live_pods "$sel" | head -n1)"
    cpu="$(lisk get pod "$rolled" -o jsonpath='{.spec.containers[0].resources.requests.cpu}' 2>/dev/null || true)"
    [ "$cpu" = 300m ] || listener_fail "B5 pod $rolled requests cpu '$cpu', expected 300m"
    [ "$(listener_hash "$inst")" != "$hash" ] || listener_fail "B5 the template hash did not change"
    [ "$(lisk get daemoninstance "$inst" -o jsonpath='{.status.templateHash}')" = "$(listener_hash "$inst")" ] ||
      listener_fail "B5 status.templateHash is not the Deployment's"
    [ "$(listener_claim_uid "$sel")" = "$claim" ] || listener_fail "B5 the claim of $did changed"
    listener_wait_state "$did" running || listener_fail "B5 $did not running after the rollout"
    lisk exec "$rolled" -c daemon -- test -d "$repo/.git" || listener_fail "B5 the repository on the volume is gone"
    snap="$(e2e_client_call '{"id": 19, "type": "subscribe"}')" || listener_fail "B5 subscribe"
    jq -e --arg p "$project" '[.snapshot.projects[] | select(.id == $p)] | length == 1' >/dev/null 2>&1 <<<"$snap" ||
      listener_fail "B5 project $project is gone from the orchestrator"
    session="$(jq -r '.session | if type == "object" then .id else . end // empty' <<<"$created" 2>/dev/null || true)"
    [ -z "$session" ] || grep -qF "$session" <<<"$snap" || listener_fail "B5 session $session is gone from the orchestrator"
    listener_ok B5

    if kind_step e2e-kind-listener.sh B9; then
    # B9: a storage.size change rolls nothing out; the instance reports StorageDrift.
    uid="$(listener_pod_uid "$sel")"
    listener_template_patch '{"spec":{"storage":{"size":"2Gi"}}}' || listener_fail "B9 template edit"
    listener_wait_phase "$inst" "Ready/StorageDrift" 30 ||
      { listener_fail "B9 instance is $(listener_phase "$inst"), not Ready/StorageDrift"; listener_show "$inst" "$did"; }
    [ "$(listener_pod_uid "$sel")" = "$uid" ] || listener_fail "B9 the pod of $did was replaced"
    size="$(lisk get pvc -l "$sel" -o jsonpath='{.items[*].spec.resources.requests.storage}')"
    [ "$size" = 1Gi ] || listener_fail "B9 the claim asks for '$size', expected 1Gi"
    msg="$(lisk get daemoninstance "$inst" -o jsonpath='{.status.message}')"
    case "$msg" in *2Gi*) ;; *) listener_fail "B9 message '$msg' does not name 2Gi" ;; esac
    listener_template_patch '{"spec":{"storage":{"size":"1Gi"}}}' || listener_fail "B9 template edit back"
    listener_wait_phase "$inst" "Ready/" 30 || listener_fail "B9 the drift stayed after the edit back: $(listener_phase "$inst")"
    listener_ok B9
    fi

    if kind_step e2e-kind-listener.sh B8; then
    # B8: two instances, rolloutConcurrency 1: never both rolling out or not ready at once.
    if pid="$(listener_add_start e2e-pace)" && listener_wait_state "$pid" running; then
      pinst="micold-$pid"
      listener_wait_phase "$pinst" "Ready/" 30 || listener_fail "B8 $pinst is $(listener_phase "$pinst")"
      listener_template_patch '{"spec":{"rolloutConcurrency":1,"roles":{"coordinator":{"cpu":{"requests":"350m","limits":"350m"}}}}}' ||
        listener_fail "B8 template edit"
      want="" both=0 done=0
      for _ in $(seq 1 180); do
        busy=0
        for x in "$inst" "$pinst"; do
          case "$(listener_phase "$x")" in "Ready/" | "Updating/RolloutPending" | "Ready/StorageDrift") ;; *) busy=$((busy + 1)) ;; esac
        done
        [ "$busy" -lt 2 ] || both=1
        want="$(lisk get daemontemplate default -o json | jq -r '.metadata.generation')"
        if [ "$(listener_phase "$inst")" = "Ready/" ] && [ "$(listener_phase "$pinst")" = "Ready/" ] &&
          [ "$(lisk get daemoninstance "$inst" -o jsonpath='{.status.templateGeneration}')" = "$want" ] &&
          [ "$(lisk get daemoninstance "$pinst" -o jsonpath='{.status.templateGeneration}')" = "$want" ] &&
          [ "$(listener_hash "$inst")" = "$(listener_hash "$pinst")" ]; then
          done=1
          break
        fi
        sleep 1
      done
      [ "$both" = 0 ] || listener_fail "B8 both instances were rolling out or not ready at once"
      [ "$done" = 1 ] || { listener_fail "B8 the rollout did not finish: $(listener_phase "$inst"), $(listener_phase "$pinst")"; listener_show "$pinst" "$pid"; }
      for x in "$sel" "micold.dev/daemon=$pid"; do
        rolled="$(listener_live_pods "$x" | head -n1)"
        cpu="$(lisk get pod "$rolled" -o jsonpath='{.spec.containers[0].resources.requests.cpu}' 2>/dev/null || true)"
        [ "$cpu" = 350m ] || listener_fail "B8 pod $rolled requests cpu '$cpu', expected 350m"
      done
      listener_wait_state "$did" running || listener_fail "B8 $did not running after the rollout"
      listener_wait_state "$pid" running || listener_fail "B8 $pid not running after the rollout"
      e2e_client_call "{\"id\": 20, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$pid\", \"confirm\": true}" >/dev/null ||
        listener_fail "B8 remove request"
      for kind in deployment pod pvc secret daemoninstance; do
        e2e_wait_gone "$lis_ns" "$kind" "micold.dev/daemon=$pid" 60 || listener_fail "B8 a $kind of $pid is left after remove"
      done
    else
      listener_fail "B8 add and start the second instance"
    fi
    listener_ok B8
    fi

    if kind_step e2e-kind-listener.sh B6; then
    # B6: a helm upgrade with a new daemons.image (the template's image empty, so the chart renders
    # it from daemons.image) rolls the instance onto that image; the release's own values come back.
    b6_image="${DAEMON_IMAGE%:*}:e2e-b6"
    uid="$(listener_pod_uid "$sel")"
    if "$CONTAINER_RT" tag "$DAEMON_IMAGE" "$b6_image" && kind_load_image "$cluster" "$b6_image" &&
      listener_install --set daemonTemplates.default.image= --set "daemons.image=$b6_image"; then
      [ "$(lisk get daemontemplate default -o jsonpath='{.spec.image}')" = "$b6_image" ] ||
        listener_fail "B6 the template's image is $(lisk get daemontemplate default -o jsonpath='{.spec.image}')"
      listener_wait_rolled "$inst" "$sel" "$uid" B6 ||
        { listener_fail "B6 the pod of $did was not replaced, instance $(listener_phase "$inst")"; listener_show "$inst" "$did"; }
      image="$(lisk get pods -l "$sel" -o jsonpath='{.items[*].spec.containers[0].image}')"
      case "$image" in *"$b6_image") ;; *) listener_fail "B6 pod image '$image', expected $b6_image" ;; esac
      e2e_owner_signin "$ns" || listener_fail "B6 owner sign-in after the upgrade"
      listener_wait_state "$did" running || listener_fail "B6 $did not running on $b6_image"
    else
      listener_fail "B6 tag, load $b6_image or helm upgrade"
    fi
    uid="$(listener_pod_uid "$sel")"
    { listener_install && e2e_owner_signin "$ns"; } || listener_fail "B6 restoring the release's values"
    listener_wait_rolled "$inst" "$sel" "$uid" B6 || listener_fail "B6 the instance did not roll back to $DAEMON_IMAGE"
    listener_wait_state "$did" running || listener_fail "B6 $did not running after the restore"
    listener_ok B6
    fi

    if kind_step e2e-kind-listener.sh B3; then
    # B3: stop scales the Deployment to 0 and keeps the claim; start scales it back on that claim.
    claim="$(listener_claim_uid "$sel")"
    [ -n "$claim" ] || listener_fail "B3 no claim of $did"
    listener_stop "$did" || listener_fail "B3 stop request"
    listener_wait_phase "$inst" "Suspended/" 30 || { listener_fail "B3 instance is $(listener_phase "$inst") after stop"; listener_show "$inst" "$did"; }
    [ "$(listener_replicas "$inst")" = 0 ] || listener_fail "B3 replicas $(listener_replicas "$inst") after stop"
    e2e_wait_gone "$lis_ns" pod "$sel" 60 || listener_fail "B3 a pod of $did is there after stop"
    [ "$(listener_claim_uid "$sel")" = "$claim" ] || listener_fail "B3 the claim of $did changed on stop"
    e2e_client_call "{\"id\": 17, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$did\"}" >/dev/null ||
      listener_fail "B3 start request"
    listener_wait_state "$did" running || listener_fail "B3 $did not running after the start"
    [ "$(listener_replicas "$inst")" = 1 ] || listener_fail "B3 replicas $(listener_replicas "$inst") after start"
    [ "$(listener_claim_uid "$sel")" = "$claim" ] || listener_fail "B3 the start did not reuse the claim of $did"
    listener_wait_phase "$inst" "Ready/" 30 || listener_fail "B3 instance is $(listener_phase "$inst") after start"
    listener_ok B3
    fi
    fi

    if lis_in b; then
    # A8: stop keeps the claim, the instance Suspended; remove leaves nothing (SC-002).
    listener_stop "$did" || listener_fail "A8 stop request"
    e2e_wait_gone "$lis_ns" pod "$sel" 60 || { listener_fail "A8 the pod of $did is there after stop"; listener_show "$inst" "$did"; }
    [ -n "$(lisk get pvc -l "$sel" -o name)" ] || listener_fail "A8 stop deleted the claim of $did"
    listener_wait_phase "$inst" "Suspended/" 30 ||
      { listener_fail "A8 instance is $(listener_phase "$inst") after stop"; listener_show "$inst" "$did"; }
    e2e_client_call "{\"id\": 11, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$did\", \"confirm\": true}" >/dev/null ||
      listener_fail "A8 remove request"
    for kind in deployment pod pvc secret daemoninstance; do
      e2e_wait_gone "$lis_ns" "$kind" "$sel" 30 || listener_fail "A8 a $kind of $did is left after remove"
    done
    # A8, listener restarting: a daemon removed during a listener rollout leaves nothing (FR-016).
    if rid="$(listener_add_start e2e-restart)" && listener_wait_state "$rid" running; then
      k -n "$ns" rollout restart deployment/micold-listener >/dev/null || listener_fail "A8 listener restart"
      e2e_client_call "{\"id\": 14, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$rid\", \"confirm\": true}" >/dev/null ||
        listener_fail "A8 remove during the listener restart"
      for kind in deployment pod pvc secret daemoninstance; do
        e2e_wait_gone "$lis_ns" "$kind" "micold.dev/daemon=$rid" 60 || listener_fail "A8 a $kind of $rid is left after the listener restart"
      done
      k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null || listener_fail "A8 listener rollout"
    else
      listener_fail "A8 add and start for the listener-restart run"
    fi
    # A8, listener down: removed while scaled to 0, the leftovers go once it is back (US3.2).
    if zid="$(listener_add_start e2e-down)" && listener_wait_state "$zid" running; then
      k -n "$ns" scale deployment/micold-listener --replicas=0 >/dev/null || listener_fail "A8 scale the listener to 0"
      e2e_client_call "{\"id\": 15, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$zid\", \"confirm\": true}" >/dev/null ||
        listener_fail "A8 remove with the listener down"
      sleep 5
      k -n "$ns" scale deployment/micold-listener --replicas=2 >/dev/null || listener_fail "A8 scale the listener back to 2"
      for kind in deployment pod pvc secret daemoninstance; do
        e2e_wait_gone "$lis_ns" "$kind" "micold.dev/daemon=$zid" 60 || listener_fail "A8 a $kind of $zid is left after the listener came back"
      done
    else
      listener_fail "A8 add and start for the listener-down run"
    fi
    k -n "$ns" scale deployment/micold-listener --replicas=2 >/dev/null 2>&1 || true
    k -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null || true
    listener_ok A8

    if kind_step e2e-kind-listener.sh B4; then
    # B4: an instance as #2689 (M7) left it, a bare pod named like the instance and no Deployment,
    # moves to a Deployment once the listener is back: the bare pod goes, the claim stays.
    if mid="$(listener_add_start e2e-m7)" && listener_wait_state "$mid" running; then
      minst="micold-$mid"
      msel="micold.dev/daemon=$mid"
      mclaim="$(listener_claim_uid "$msel")"
      dep="$(lisk get deployment "$minst" -o json 2>/dev/null || true)"
      owner="$(lisk get daemoninstance "$minst" -o json 2>/dev/null |
        jq -c '{apiVersion, kind, name: .metadata.name, uid: .metadata.uid}' || true)"
      if [ -z "$dep" ] || [ -z "$owner" ] || ! listener_scale 0; then
        listener_fail "B4 fixture: Deployment, instance or listener scale-down"
      else
        lisk delete deployment "$minst" --wait=true >/dev/null 2>&1 || listener_fail "B4 fixture: delete the Deployment"
        e2e_wait_gone "$lis_ns" pod "$msel" 90 || listener_fail "B4 fixture: the Deployment's pod stayed"
        jq --arg n "$minst" --argjson o "$owner" \
          '{apiVersion: "v1", kind: "Pod", metadata: {name: $n, labels: .spec.template.metadata.labels, ownerReferences: [$o]}, spec: .spec.template.spec}' \
          <<<"$dep" | lisk create -f - >/dev/null || listener_fail "B4 fixture: create the bare pod"
        lisk wait --for=condition=Ready "pod/$minst" --timeout=180s >/dev/null 2>&1 || listener_fail "B4 fixture: the bare pod is not Ready"
        listener_scale 2 || listener_fail "B4 scale the listener back to 2"
        migrated=0
        for i in $(seq 1 90); do
          if ! lisk get pod "$minst" >/dev/null 2>&1 && [ "$(listener_replicas "$minst")" = 1 ] &&
            [ "$(listener_live_pods "$msel" | wc -l)" = 1 ] && [ "$(listener_phase "$minst")" = "Ready/" ]; then
            migrated=1
            break
          fi
          sleep 2
        done
        [ "$migrated" = 1 ] || { listener_fail "B4 $minst did not migrate to a Deployment"; listener_show "$minst" "$mid"; }
        [ "$(listener_claim_uid "$msel")" = "$mclaim" ] || listener_fail "B4 the claim of $mid changed"
        listener_wait_state "$mid" running || listener_fail "B4 $mid not running after the migration"
      fi
      e2e_client_call "{\"id\": 18, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$mid\", \"confirm\": true}" >/dev/null ||
        listener_fail "B4 remove request"
      for kind in deployment pod pvc secret daemoninstance; do
        e2e_wait_gone "$lis_ns" "$kind" "$msel" 60 || listener_fail "B4 a $kind of $mid is left after remove"
      done
    else
      listener_fail "B4 add and start"
    fi
    listener_scale 2 >/dev/null 2>&1 || true
    listener_ok B4
    fi
    fi
  fi

  if lis_in b; then

  if kind_step e2e-kind-listener.sh A8b; then
  # A8b: the keep template leaves the claim on remove (US3.5), then the default comes back.
  if listener_install --set provisioner.crd.template=keep && e2e_owner_signin "$ns" && kid="$(listener_add_start e2e-keep)"; then
    listener_wait_state "$kid" running || listener_fail "A8b $kid not running"
    e2e_client_call "{\"id\": 12, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$kid\", \"confirm\": true}" >/dev/null ||
      listener_fail "A8b remove request"
    for kind in deployment pod secret; do
      e2e_wait_gone "$lis_ns" "$kind" "micold.dev/daemon=$kid" 30 || listener_fail "A8b a $kind of $kid is left"
    done
    [ -n "$(lisk get pvc -l "micold.dev/daemon=$kid" -o name)" ] ||
      { listener_fail "A8b retention keep deleted the claim"; lisk get daemontemplate keep -o yaml >&2 2>&1 || true; }
    lisk delete pvc -l "micold.dev/daemon=$kid" --wait=false >/dev/null 2>&1 || true
    listener_ok A8b
  else
    listener_fail "A8b install with the keep template, add and start"
  fi
  listener_install && e2e_owner_signin "$ns" || listener_fail "A8b restoring the default template"
  fi

  if kind_step e2e-kind-listener.sh A9; then
  # A9: an advertised link URL nothing answers on: the daemon never links, so the enrol clock runs
  # out and the start fails LinkTimeout, the provisioner's cause for the spec's NotEnrolled (the
  # same clock: no link within the bound); the instance goes (FR-009, US3.3). Then the default
  # values come back.
  if listener_install --set provisioner.advertiseUrl=https://127.0.0.1:1 && e2e_owner_signin "$ns" &&
    bid="$(listener_add_start e2e-badlink)"; then
    listener_wait_state "$bid" failed 90 || listener_fail "A9 $bid is $(listener_row "$bid" state), not failed"
    cause="$(listener_row "$bid" failure)"
    case "$cause" in *LinkTimeout* | *link_timeout*) ;; *) listener_fail "A9 cause '$cause'" ;; esac
    for kind in deployment pod pvc secret daemoninstance; do
      e2e_wait_gone "$lis_ns" "$kind" "micold.dev/daemon=$bid" 60 || listener_fail "A9 a $kind of $bid is left"
    done
    e2e_client_call "{\"id\": 16, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$bid\", \"confirm\": true}" >/dev/null || true
    listener_ok A9
  else
    listener_fail "A9 install with a dead advertiseUrl, add and start"
  fi
  listener_install && e2e_owner_signin "$ns" || listener_fail "A9 restoring advertiseUrl"
  fi

  if kind_step e2e-kind-listener.sh A10; then
  # A10: no listener: the start fails ListenerNotRunning (FR-019); back up, the daemon runs.
  k -n "$ns" scale deployment/micold-listener --replicas=0 >/dev/null || listener_fail "A10 scale the listener to 0"
  # A terminating replica still leads and would renew the lease (and even make the pod).
  k -n "$ns" wait --for=delete pod -l app.kubernetes.io/component=listener --timeout=120s >/dev/null 2>&1 ||
    listener_fail "A10 listener pods still there after scaling to 0"
  lisk delete lease micold-listener --ignore-not-found >/dev/null 2>&1 || true
  if nid="$(listener_add_start e2e-nolistener)"; then
    cause=""
    for i in $(seq 1 30); do
      cause="$(listener_row "$nid" failure)"
      case "$cause" in *ListenerNotRunning* | *listener_not_running*) break ;; esac
      sleep 2
    done
    case "$cause" in
      *ListenerNotRunning* | *listener_not_running*) ;;
      *) listener_fail "A10 cause '$cause'"; listener_show "micold-$nid" "$nid" ;;
    esac
    k -n "$ns" scale deployment/micold-listener --replicas=2 >/dev/null || listener_fail "A10 scale the listener back to 2"
    e2e_client_call "{\"id\": 13, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$nid\"}" >/dev/null ||
      listener_fail "A10 start request"
    listener_wait_state "$nid" running || listener_fail "A10 $nid not running once the listener is back"
    listener_ok A10
  else
    listener_fail "A10 add and start"
  fi
  k -n "$ns" scale deployment/micold-listener --replicas=2 >/dev/null 2>&1 || true
  fi
  fi

  # Leak check (FR-012): no token and no Secret value in the objects, events or logs.
  leak="$(
    lisk get daemoninstances,events -o yaml 2>/dev/null || true
    k -n "$ns" logs -l app.kubernetes.io/instance=micold --all-containers --tail=-1 2>/dev/null || true
  )"
  ! grep -q 'mce_' <<<"$leak" || listener_fail "leak: a token (mce_) in the objects, events or logs"
  for v in $(lisk get secrets -l micold.dev/daemon -o jsonpath='{range .items[*]}{.data.*}{" "}{end}' 2>/dev/null || true); do
    ! grep -qF "$v" <<<"$leak" || listener_fail "leak: a Secret value in the objects, events or logs"
  done
  listener_ok leak
fi
[ -z "${E2E_PF_PID:-}" ] || kill "$E2E_PF_PID" 2>/dev/null || true
[ "$listener_failed" = 0 ] || listener_dump
trap - ERR
