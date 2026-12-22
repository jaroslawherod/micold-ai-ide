#!/usr/bin/env bash
# scripts/e2e-kind-common.sh's helpers that need no cluster (#2486). The live run is CI's
# kube-prod-e2e job.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

# shellcheck source=../e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The shape of Envoy Gateway's install.yaml: Gateway API's experimental CRDs and its safe-upgrades
# policy, then Envoy Gateway's own CRDs and the controller.
cat >"$work/install.yaml" <<'EOF'
---
# Source: gateway-crds-helm/templates/experimental-gatewayapi-crds.yaml
apiVersion: apiextensions.k8s.io/v1
kind: CustomResourceDefinition
metadata:
  annotations:
    gateway.networking.k8s.io/channel: experimental
  name: udproutes.gateway.networking.k8s.io
spec:
  group: gateway.networking.k8s.io
---
apiVersion: apiextensions.k8s.io/v1
kind: CustomResourceDefinition
metadata:
  name: xmeshes.gateway.networking.x-k8s.io
spec:
  group: gateway.networking.x-k8s.io
---
apiVersion: admissionregistration.k8s.io/v1
kind: ValidatingAdmissionPolicy
metadata:
  name: "safe-upgrades.gateway.networking.k8s.io"
spec:
  failurePolicy: Fail
---
apiVersion: admissionregistration.k8s.io/v1
kind: ValidatingAdmissionPolicyBinding
metadata:
  name: safe-upgrades.gateway.networking.k8s.io
spec:
  policyName: safe-upgrades.gateway.networking.k8s.io
---
apiVersion: apiextensions.k8s.io/v1
kind: CustomResourceDefinition
metadata:
  name: envoyproxies.gateway.envoyproxy.io
spec:
  group: gateway.envoyproxy.io
---
apiVersion: apps/v1
kind: Deployment
metadata:
  name: envoy-gateway
EOF

out="$(without_gateway_api_crds "$work/install.yaml" 2>&1)"
rc=$?
if [ "$rc" -eq 0 ] && ! grep -q 'udproutes\|safe-upgrades' <<<"$out"; then
  ok "drops Gateway API's CRDs and its safe-upgrades policy and binding"
else
  fail "drops Gateway API's CRDs and its safe-upgrades policy and binding (exit $rc; out: $out)"
fi
kept=0
for name in xmeshes.gateway.networking.x-k8s.io envoyproxies.gateway.envoyproxy.io 'name: envoy-gateway'; do
  grep -qF "$name" <<<"$out" && kept=$((kept + 1))
done
if [ "$kept" -eq 3 ] && [ "$(grep -c '^---$' <<<"$out")" -eq 3 ]; then
  ok "keeps every other document whole"
else
  fail "keeps every other document whole (out: $out)"
fi

# #2689: e2e_wait_gone and e2e_client_call over fake kubectl and websocat on PATH.
mkdir -p "$work/bin"
cat >"$work/bin/kubectl" <<'EOF'
#!/usr/bin/env bash
n="$(cat "$FAKE_STATE" 2>/dev/null || echo 0)"
echo $((n + 1)) >"$FAKE_STATE"
[ "$n" -lt "${FAKE_LEFT:-0}" ] && echo "pod/x"
exit 0
EOF
cat >"$work/bin/websocat" <<'EOF'
#!/usr/bin/env bash
cat >"$FAKE_SENT"
printf '%s\n' '{"id": 9, "type": "other"}' '{"id": 7, "rows": []}'
EOF
chmod +x "$work/bin/kubectl" "$work/bin/websocat"
CLUSTER=fake
if PATH="$work/bin:$PATH" FAKE_STATE="$work/s1" FAKE_LEFT=2 E2E_POLL=0 e2e_wait_gone ns pod a=b 5; then
  ok "e2e_wait_gone returns once the objects are gone"
else
  fail "e2e_wait_gone returns once the objects are gone"
fi
if PATH="$work/bin:$PATH" FAKE_STATE="$work/s2" FAKE_LEFT=9 E2E_POLL=0 e2e_wait_gone ns pod a=b 3; then
  fail "e2e_wait_gone fails while an object stays"
else
  ok "e2e_wait_gone fails while an object stays"
fi
if command -v jq >/dev/null 2>&1; then
  reply="$(PATH="$work/bin:$PATH" FAKE_SENT="$work/sent" MICOLD_E2E_OWNER_TOKEN=tok MICOLD_E2E_CLIENT_URL=ws://x PROV_CALL_WAIT=0 \
    e2e_client_call '{"id": 7, "type": "list_provisioned_daemons"}')"
  [ "$reply" = '{"id":7,"rows":[]}' ] && ok "e2e_client_call prints the reply with its id" || fail "e2e_client_call reply ($reply)"
  [ "$(head -n1 "$work/sent")" = '{"type":"auth","token":"tok"}' ] && ok "e2e_client_call signs in first" || fail "e2e_client_call signs in first"
fi

# check printing and the registry comparison (#2657 T013a, P8): a shard's printed `check:` lines must cover its rows.
reg="$work/inventory.txt"
printf '# comment\nA1|demo|one\nA2|demo|two\nA3|demo|three\nZ1|other|elsewhere\nM1|pending-M2|later\n' >"$reg"
CHECKS_LOG="$work/checks.log"
CHECK_SKIP_ALLOWED="A2"
: >"$CHECKS_LOG"
out="$( { check_ok A1; check_skip A2 "waits for #1742"; } 2>&1)"
[ "$out" = "e2e-kind: check: A1 ok
e2e-kind: check: A2 skip waits for #1742" ] || [ "$out" = "check: A1 ok
check: A2 skip waits for #1742" ] && ok "check_ok and check_skip print their line" || fail "check lines: $out"
check_ok A1 >/dev/null; check_skip A2 x >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "missing check: A3" <<<"$out" && ! grep -q "Z1\|M1" <<<"$out"; then ok "compare_registry names the row with no check line and ignores other shards and pending rows"; else fail "compare_registry missing (rc $rc): $out"; fi
check_ok A3 >/dev/null
compare_registry demo "$reg" >/dev/null 2>&1 && ok "compare_registry passes when every row printed a check line (a skip on an allow-listed row counts)" || fail "compare_registry complete"
: >"$CHECKS_LOG"
check_fail A1 "why not" >/dev/null 2>&1; check_ok A2 >/dev/null; check_ok A3 >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "failed check: A1" <<<"$out"; then ok "a FAILED check fails the comparison"; else fail "failed row (rc $rc): $out"; fi
: >"$CHECKS_LOG"
run_check A1 true >/dev/null; run_check A2 false >/dev/null 2>&1; rcc=$?
if [ "$rcc" -ne 0 ] && grep -q '^check: A1 ok$' "$CHECKS_LOG" && grep -q '^check: A2 FAILED' "$CHECKS_LOG"; then ok "run_check records ok or FAILED from the command's status"; else fail "run_check: $(cat "$CHECKS_LOG")"; fi

# A skip is allowed only for the allow-listed rows; a log left by an earlier run does not vouch for a new one.
: >"$CHECKS_LOG"
check_skip A1 "not wanted" >/dev/null; check_ok A2 >/dev/null; check_ok A3 >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "skipped check not allowed to skip: A1" <<<"$out"; then ok "a skip on a row outside CHECK_SKIP_ALLOWED fails the comparison"; else fail "skip A1 (rc $rc): $out"; fi
printf 'check: A1 ok\ncheck: A2 ok\ncheck: A3 ok\n' >"$work/stale.log"
out="$(CHECKS_LOG="$work/stale.log" ROOT="$ROOT" bash -c '. "$ROOT/scripts/e2e-kind-common.sh"; wc -l <"$CHECKS_LOG"' 2>&1)"
[ "$out" = 0 ] && ok "sourcing the harness truncates a CHECKS_LOG left by an earlier run" || fail "stale CHECKS_LOG kept: $out"
# #2689 L07: killing a background k_bg job stops kubectl itself, so a port-forward frees its port.
mkdir -p "$work/bin"
printf '#!/bin/sh\nexec sleep 3%s\n' 07 >"$work/bin/kubectl"; chmod +x "$work/bin/kubectl"
(
  PATH="$work/bin:$PATH" CLUSTER=demo
  k_bg -n x port-forward pod/p 18730:8730 >/dev/null 2>&1 &
  pf=$!; sleep 0.3; kill "$pf"; wait "$pf" 2>/dev/null; sleep 0.2
  if pgrep -f "sleep 307" >/dev/null; then pkill -f "sleep 307"; exit 1; fi
) && ok "killing a k_bg port-forward stops kubectl" || fail "a killed k_bg left kubectl running"
if grep -nE '(^|[^_])k -n [^|]*port-forward[^|]*&[[:space:]]*$' "$ROOT/scripts/e2e-kind-common.sh" "$ROOT/scripts/e2e-kind-local.sh" "$ROOT/scripts/e2e-kind-listener.sh"; then fail "a port-forward is backgrounded through k, not k_bg"; else ok "every backgrounded port-forward uses k_bg"; fi
# #2657 upgrade M8: a registry pull failure in a log is told from a fault of the code under test.
printf 'Error from server (BadRequest): container "postgres" in pod "micold-postgres-0" is waiting to start: trying and failing to pull image\n' >"$work/pull.log"
printf 'migration failed at dumped: pg_dump: error: connection refused\n' >"$work/other.log"
image_pull_failed "$work/pull.log" && ! image_pull_failed "$work/other.log" && ! image_pull_failed "$work/none.log" \
  && ok "image_pull_failed tells a failed pull from another failure" || fail "image_pull_failed"
# #2829: the sign-in waits for the forward on a route the listener answers. Any other path gets no reply (curl's exit 52), so a
# wait on one runs out of tries on every sign-in.
got="$(
  waits=0 E2E_PF_PID=""
  k() { case "$*" in *"get pods"*) echo pod/o ;; *) echo link ;; esac; }
  k_bg() { :; }; sleep() { waits=$((waits + 1)); }
  curl() { case "$*" in *"/auth/local"*) echo '{"access_token":"tok"}' ;; *"/auth/providers"*) return 0 ;; *) return 52 ;; esac; }
  e2e_owner_signin n; echo "rc=$? waits=$waits token=$MICOLD_E2E_OWNER_TOKEN"
)"
[ "$got" = "rc=0 waits=0 token=tok" ] && ok "a sign-in waits only for its forward" || fail "the sign-in's wait: $got"
# BUG-2829: parts c and d of e2e-kind-local.sh sign in again on every look; the token and the forward's pid must reach the next look, or
# each one leaks a forward on 18730 and the row after it runs on an expired token. `looks <case>`: state_kept over stubs, the case
# breaking one thing.
kept="$(sed -n '/^kept_miss() {/,/^}/p; /^state_kept() {/,/^}/p; /^c_unlinked() {/,/^}/p' "$ROOT/scripts/e2e-kind-local.sh")"
looks() {
  local broken="$1" signins=0 NS=n co_id=c1 co_daemon=d1 co_worker=w1 CO_HOME=/h CO_TALK=t1 co_talk=p1
  local CO_RECORDS=/r CO_WORKER_DIR=/w CO_TALK_FILE=/t.jsonl
  eval "$kept"
  sleep() { SECONDS=$((SECONDS + 60)); }; say() { echo "$*"; }; phase_note() { :; }; co_diagnose() { :; }
  e2e_owner_signin() { signins=$((signins + 1)); }
  co_runtime() { case "$1" in state) echo running ;; *) echo 0 ;; esac; }
  co_daemon_now() { if [ "$broken" = daemon ] || { [ "$broken" = second-look ] && [ "$signins" = 2 ]; }; then echo d2; else echo d1; fi; }
  co_daemon_status() { if [ "$broken" = offline ]; then echo offline; else echo online; fi; }
  k() { echo one; }
  co_exec() {
    case "$broken $1" in
      "record "*/r/w1.json) return 1 ;;
      "login "*.credentials.json | "talk "*/t.jsonl) return 1 ;;
      *.credentials.json) echo '{"sentinel":true}' ;;
      */r/w1.json) echo '{"schema_version":1,"project":"/w","session":{"id":"w1"}}' ;;
      */t.jsonl) echo 'an answer to keep' ;;
    esac
  }
  # The worker's session is not listed as running and has no unit: neither is asked for.
  e2e_client_call() { case "$1" in *open_transcript*) echo '{"entries":[{"text":"an answer to keep"}]}' ;; *) echo '{"rows":[{"id":"x-t1"}]}' ;; esac; }
  state_kept test; echo "rc=$? signins=$signins"
}
got="$(looks none | tail -1)"
[ "$got" = "rc=0 signins=2" ] && ok "each look of parts c and d signs in in the main shell" || fail "the sign-ins of parts c and d: $got"
got="$(looks second-look | tail -1)"
[ "$got" = "rc=0 signins=4" ] && ok "a change on the second look starts the two looks again" || fail "the second look: $got"
for broken in daemon offline login record talk; do
  got="$(looks "$broken" 2>&1)"
  grep -q '^rc=1' <<<"$got" && grep -q '^test: ' <<<"$got" && ok "a lost $broken fails the row" || fail "a lost $broken: $got"
done
sed -n '/^c_unlinked() {/,/^}/p' <<<"$kept" | grep -E '^  (e2e_owner_signin|k -n )' | head -1 | grep -q e2e_owner_signin \
  && ok "the unlinked row signs in before it waits" || fail "c_unlinked runs on the token of an earlier row"
echo "$cases cases, $failures failures"
[ "$failures" -eq 0 ]
