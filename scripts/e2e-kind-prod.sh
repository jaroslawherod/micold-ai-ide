#!/usr/bin/env bash
# The production path end to end on kind (#1740 M5, T043, FR-009, FR-010, FR-015, US5, US3-3): CI's
# `kube-prod-e2e` job runs this. A kind cluster (deploy/kind/prod.yaml) with Envoy Gateway,
# CloudNativePG and the Gateway API CRDs from the pinned manifests (scripts/install-kube-tools.sh
# gateway-api envoy-gateway cloudnative-pg), the Gateway of deploy/e2e/gateway.yaml, then the chart
# with ci/prod.yaml and random OAuth, enrollment, CA and link Secrets. It checks:
#   - the HTTPRoute reaches the API through the Gateway's NodePort (the sign-in, enrollment and session
#     flow is the `gateway` suite, T042, which waits for #1742: it runs here once its directory exists);
#   - the secret scan (SC-004, FR-009): no random Secret value in `helm get values`, a container's
#     environment or the pod logs;
#   - the config checksum rollout (FR-010): a changed ConfigMap changes the checksum annotation and
#     rolls the pod;
#   - Secret rotation (US3-3): a changed OAuth Secret and a rollout, and the new pod reads the new file.
# The orchestrator process is read from a Ready, non-terminating pod through a detached ephemeral
# container whose log is read after it terminates (an attached `kubectl debug -i` can lose the output, #2547).
# Needs docker or podman, kind, kubectl, helm, cargo and openssl; Linux amd64 only (a skip line elsewhere).
#
#   MICOLD_E2E_CLUSTER  kind cluster name (micold-prod)   MICOLD_E2E_NAMESPACE  release namespace (micold)
#   MICOLD_E2E_KEEP=1   keep the cluster afterwards        MICOLD_E2E_LOG_DIR    failure logs (target/e2e-logs/<cluster>)
# Exit status is the first failing step's.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT_NAME=e2e-kind-prod
CLUSTER="${MICOLD_E2E_CLUSTER:-micold-prod}"
NS="${MICOLD_E2E_NAMESPACE:-micold}"
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
CHART="$ROOT/deploy/helm/micold"
IMAGE_TAG=e2e
HOST=micold.e2e.test
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
require_environment openssl curl

# P8: the harness's own cases (no cluster).
run_check P8 bash "$ROOT/scripts/tests/e2e-kind-common.test.sh" || exit 1

work="$(mktemp -d "${TMPDIR:-/tmp}/micold-prod-XXXXXX")"
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
trap 'exit_rc=$?; rm -rf "$work"; finish_run "$exit_rc"' EXIT

say "creating kind cluster $CLUSTER (deploy/kind/prod.yaml) while building the images"
kind create cluster --name "$CLUSTER" --config "$ROOT/deploy/kind/prod.yaml" --wait 300s
build_orchestrator_image "ghcr.io/jaroslawherod/micold-orchestrator:$IMAGE_TAG"
build_image fake-idp "micold-fake-idp:$IMAGE_TAG" fake-idp

say "installing Gateway API, Envoy Gateway and CloudNativePG at their pinned versions"
apply_server_side "$(manifest gateway-api)"
without_gateway_api_crds "$(manifest envoy-gateway)" >"${TMPDIR:-/tmp}/micold-envoy-gateway-$$.yaml"
apply_server_side "${TMPDIR:-/tmp}/micold-envoy-gateway-$$.yaml"
rm -f "${TMPDIR:-/tmp}/micold-envoy-gateway-$$.yaml"
wait_deployment envoy-gateway-system envoy-gateway 300s
apply_server_side "$(manifest cloudnative-pg)"
wait_deployment cnpg-system cnpg-controller-manager 300s
k apply -f "$ROOT/deploy/e2e/gateway.yaml" >/dev/null

say "making the random Secrets"
k create namespace "$NS"
gh_secret="$(openssl rand -hex 16)"
google_secret="$(openssl rand -hex 16)"
token="$(openssl rand -hex 16)"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$work/ca.key" -out "$work/ca.crt" -days 2 -subj "/CN=micold e2e CA" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout "$work/link.key" -out "$work/link.csr" -subj "/CN=micold-orchestrator-link" 2>/dev/null
printf 'subjectAltName=DNS:micold-orchestrator-link,DNS:micold-orchestrator-link.%s.svc,DNS:micold-orchestrator-link.%s.svc.cluster.local\n' "$NS" "$NS" >"$work/link.ext"
openssl x509 -req -in "$work/link.csr" -CA "$work/ca.crt" -CAkey "$work/ca.key" -CAcreateserial -out "$work/link.crt" -days 2 -extfile "$work/link.ext" 2>/dev/null
k -n "$NS" create secret generic micold-auth --from-literal=github-secret="$gh_secret" --from-literal=google-secret="$google_secret"
k -n "$NS" create secret generic micold-daemon-tokens --from-literal=token-0="$token"
k -n "$NS" create secret generic micold-ca --from-file=ca.key="$work/ca.key" --from-file=ca.crt="$work/ca.crt"
k -n "$NS" create secret tls micold-link-tls --cert="$work/link.crt" --key="$work/link.key"
sed "s|micold-fake-idp:local|micold-fake-idp:$IMAGE_TAG|" "$ROOT/deploy/e2e/fake-idp.yaml" | k -n "$NS" apply -f - >/dev/null
k -n "$NS" wait pod/fake-idp --for=condition=Ready --timeout=120s >/dev/null

install_chart() { helm upgrade --install micold "$CHART" -n "$NS" --kube-context "kind-$CLUSTER" -f "${1:-$CHART/ci/prod.yaml}" \
  --set image.tag="$IMAGE_TAG" --set capabilityChecks=true --wait --timeout 420s; }
say "installing the chart with ci/prod.yaml"
# P1: the chart installs with ci/prod.yaml and capabilityChecks on Gateway API, Envoy Gateway and CloudNativePG.
run_check P1 install_chart || exit 1

rc=0
note_rc() { [ "$rc" -ne 0 ] || rc=$1; }
status_through_gateway() { curl -s -o /dev/null -w '%{http_code}' -m 10 -H "Host: $HOST" "http://127.0.0.1:18080$1" || true; }

# The route reaches the orchestrator: a 200 from GET /auth/providers, which needs no credential.
# Not /api/ws: the API closes a request that is no WebSocket upgrade without a reply, which Envoy
# reports as 503, the same code as no healthy upstream.
# P2: the HTTPRoute reaches the API through the Gateway's NodePort.
route_reaches_api() {
  local code="000" body _
  for _ in $(seq 1 30); do
    code="$(status_through_gateway /auth/providers)"
    [ "$code" = 200 ] && break
    sleep 2
  done
  if [ "$code" = 200 ]; then
    say "GET /auth/providers through the Gateway answered 200"
  else
    # Envoy's body names the cause (no route, no healthy upstream, connection refused or reset).
    body="$(curl -s -m 10 -H "Host: $HOST" "http://127.0.0.1:18080/auth/providers" 2>&1 | head -c 300 || true)"
    say "GET /auth/providers through the Gateway answered $code: $body" >&2
    return 1
  fi
}
say "checking the HTTPRoute reaches the API through the Gateway"
run_check P2 route_reaches_api || note_rc 1

# The gateway suite (T042): sign-in, a linked daemon and a structured session, then the pod delete.
if [ -f "$ROOT/crates/micold-e2e/tests/gateway/main.rs" ]; then
  say "running the gateway suite"
  run_check P3 env MICOLD_E2E=1 MICOLD_E2E_REQUIRED=1 MICOLD_E2E_NAMESPACE="$NS" MICOLD_E2E_CONTEXT="kind-$CLUSTER" MICOLD_E2E_HOST="$HOST" \
    MICOLD_E2E_GATEWAY_URL=http://127.0.0.1:18080 MICOLD_E2E_GH_SECRET="$gh_secret" MICOLD_E2E_ENROLL_TOKEN="$token" \
    "$ROOT/scripts/build-lock.sh" cargo test -p micold-e2e --test gateway -- --test-threads=1 || note_rc 1
else
  check_skip P3 "the gateway suite is T042 and waits for #1742"
fi

# orchestrator_pod: the name of the orchestrator pod that is Ready and not terminating. A pod being
# replaced by a rollout still reports phase Running, and a `kubectl debug` on it reads a dying process
# (or none), so wait for a live one instead of taking the first Running pod.
orchestrator_pod() {
  local name="" _
  for _ in $(seq 1 60); do
    name="$(k -n "$NS" get pods -l app.kubernetes.io/component=orchestrator -o jsonpath='{range .items[*]}{.metadata.name}{" "}{.metadata.deletionTimestamp}{"\n"}{end}' 2>/dev/null | awk 'NF==1 {print $1; exit}')"
    if [ -n "$name" ] && k -n "$NS" wait "pod/$name" --for=condition=Ready --timeout=5s >/dev/null 2>&1; then
      printf '%s' "$name"
      return 0
    fi
    sleep 2
  done
  return 1
}

# in_orchestrator <script>: run a busybox script in an ephemeral container that shares the orchestrator
# container's process namespace (the image is distroless). The script waits for what it reads to
# appear (an event, not a fixed delay) and exits non-zero after 60 s, printing what it saw. Its output
# is read from the container's log once it has terminated: an attached `kubectl debug -i` loses the
# output of a script that finishes before the attach completes (an empty read, the flake of #2547).
in_orchestrator() {
  local pod name="dbg-$RANDOM$RANDOM" code="" _
  pod="$(orchestrator_pod)" || { say "no Ready orchestrator pod" >&2; return 1; }
  k -n "$NS" debug "pod/$pod" -q --image=docker.io/library/busybox:1.37.0 --target=orchestrator --profile=general -c "$name" -- sh -c "$1" >/dev/null || return 1
  for _ in $(seq 1 120); do
    code="$(k -n "$NS" get pod "$pod" -o jsonpath="{.status.ephemeralContainerStatuses[?(@.name==\"$name\")].state.terminated.exitCode}" 2>/dev/null || true)"
    [ -n "$code" ] && break
    sleep 1
  done
  k -n "$NS" logs "$pod" -c "$name" 2>&1 || true
  [ "$code" = 0 ]
}

# secret_scan: every random value is searched for in `helm get values`, a container's environment and
# the logs; a hit names the label, never the value.
secret_scan() {
  local env_dump logs values label value pod
  values="$(helm get values micold -n "$NS" --kube-context "kind-$CLUSTER" --all 2>&1)"
  # The process environment is read from the orchestrator container's process (see in_orchestrator),
  # plus the pod spec's own env entries below.
  pod="$(orchestrator_pod)" || { say "secret scan: no Ready orchestrator pod" >&2; return 1; }
  env_dump="$(in_orchestrator 'i=0; while [ "$i" -lt 60 ]; do out="$(for p in /proc/[0-9]*; do tr "\0" "\n" <"$p/environ" 2>/dev/null; done)"; if printf "%s\n" "$out" | grep -q "^RUST_LOG="; then printf "%s\n" "$out"; exit 0; fi; i=$((i+1)); sleep 1; done; echo "scan: uid=$(id -u) processes=$(ls -d /proc/[0-9]* | wc -l)"; exit 1' 2>&1)" || { say "secret scan: cannot read the container environment: ${env_dump:0:300}" >&2; return 1; }
  # RUST_LOG is set only on the orchestrator container (the pod's service-link variables reach busybox too): its presence proves the read reached that process.
  grep -q '^RUST_LOG=' <<<"$env_dump" || { say "secret scan: the orchestrator's environment was not readable" >&2; return 1; }
  env_dump+="$(k -n "$NS" get pod "$pod" -o json 2>&1)"
  logs="$(k -n "$NS" logs --all-containers -l app.kubernetes.io/instance=micold --tail=-1 2>&1 || true)"
  for pair in "github-secret:$gh_secret" "google-secret:$google_secret" "enrollment-token:$token"; do
    label="${pair%%:*}"
    value="${pair#*:}"
    for corpus in values env_dump logs; do
      if grep -qF -- "$value" <<<"${!corpus}"; then
        say "secret scan: $label found in $corpus" >&2
        return 1
      fi
    done
  done
}
say "scanning helm values, the container environment and the logs for the random secrets"
# P4: the secret scan.
run_check P4 secret_scan || note_rc 1

# The pod's name and checksum annotation now, and again after a ConfigMap change.
pod_uid() { k -n "$NS" get pods -l app.kubernetes.io/component=orchestrator -o jsonpath='{.items[0].metadata.uid}'; }
checksum() { k -n "$NS" get deployment micold-orchestrator -o jsonpath='{.spec.template.metadata.annotations.checksum\/config}'; }
# P5: the config checksum rollout.
config_rollout() {
  say "checking a ConfigMap change restarts the pod"
  before_uid="$(pod_uid)"
  before_sum="$(checksum)"
  # One more redirect URI: a change to the rendered ConfigMap that the orchestrator still accepts.
  sed 's|\["https://micold.e2e.test/signin/complete"\]|["https://micold.e2e.test/signin/complete", "https://micold.e2e.test/signin/again"]|' \
    "$CHART/ci/prod.yaml" >"$work/prod-changed.yaml"
  if cmp -s "$CHART/ci/prod.yaml" "$work/prod-changed.yaml"; then
    say "config checksum rollout: the edit of ci/prod.yaml changed nothing" >&2
    return 1
  elif ! install_chart "$work/prod-changed.yaml"; then return 1; fi
  after_uid="$(pod_uid)"
  after_sum="$(checksum)"
  if [ -n "$before_sum" ] && [ "$before_sum" != "$after_sum" ] && [ "$before_uid" != "$after_uid" ]; then
    say "config checksum changed and the pod was replaced"
  else
    say "config checksum rollout: checksum $before_sum -> $after_sum, pod $before_uid -> $after_uid" >&2
    return 1
  fi
}
run_check P5 config_rollout || note_rc 1

# Secret rotation: the pod reads the OAuth Secret from a file, so a new value needs a rollout and the
# new pod must read it. The file is read through an ephemeral container sharing the pod's processes;
# it prints the file's sha256, never the value: an ephemeral container's output is in the pod's logs,
# which the secret scan below searches.
# P6: a rotated OAuth Secret reaches the restarted pod, and the scan again.
rotation() {
  say "checking a rotated OAuth Secret reaches the restarted pod"
  rotated="$(openssl rand -hex 16)"
  k -n "$NS" patch secret micold-auth --type merge -p "{\"stringData\":{\"github-secret\":\"$rotated\"}}" >/dev/null
  k -n "$NS" rollout restart deployment/micold-orchestrator >/dev/null
  k -n "$NS" rollout status deployment/micold-orchestrator --timeout=300s
  seen="$(in_orchestrator 'i=0; while [ "$i" -lt 60 ]; do for p in /proc/[0-9]*; do f="$p/root/etc/micold/auth/github-secret"; if [ -r "$f" ]; then sha256sum <"$f" | cut -d" " -f1; exit 0; fi; done; i=$((i+1)); sleep 1; done; exit 1' 2>/dev/null || true)"
  if [ -n "$seen" ] && [ "$seen" = "$(printf %s "$rotated" | sha256sum | cut -d' ' -f1)" ]; then say "the new pod reads the rotated secret"; else say "the new pod does not read the rotated secret" >&2; return 1; fi
  gh_secret="$rotated"
  secret_scan
}
run_check P6 rotation || note_rc 1

# P7: the failure logs the CI artifact uploads are collected.
logs_collected() { collect_logs && [ -s "$LOG_DIR/pods.txt" ]; }
run_check P7 logs_collected || note_rc 1

compare_registry prod || note_rc 1
exit "$rc"
