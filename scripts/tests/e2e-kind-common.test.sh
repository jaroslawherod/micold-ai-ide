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

echo "$cases cases, $failures failures"
[ "$failures" -eq 0 ]
