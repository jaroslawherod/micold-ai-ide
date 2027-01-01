#!/usr/bin/env bash
# deploy/helmfile.yaml.gotmpl and deploy/hooks/ (#2913), no cluster.
#   - the hooks over a stub kubectl and helm that record their calls;
#   - the helmfile is the only installer: no script installs a chart or an operator's manifest itself;
#   - what each environment installs, rendered with the real helmfile and helm: skipped without them, and with
#     MICOLD_HELMFILE_REQUIRED=1 (CI's kube-chart job, which also has the operator charts) their absence fails.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
HELMFILE="$ROOT/deploy/helmfile.yaml.gotmpl"
HOOKS="$ROOT/deploy/hooks"
INSTALLER="$ROOT/scripts/dev/install-kube-tools.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (exit ${rc:-}; out: $(head -c 600 <<<"${out:-}"); calls: $(tr '\n' '|' <"$calls" 2>/dev/null))"; fi; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
calls="$work/calls"
mkdir "$work/bin"
cat >"$work/bin/kubectl" <<'EOF'
#!/usr/bin/env bash
echo "kubectl $*" >>"$CALLS"
case "$*" in
  *"get deployment cnpg-controller-manager"*) printf '%s' "${STUB_OPERATOR:-}" ;;
  *"get namespace"*) [ "${!#}" != missing ] || exit 1 ;;
  *"get secret micold-ca micold-link-tls"*) [ -n "${STUB_HAS_CA:-}" ] || exit 1 ;;
  *"create secret"*) echo "kind: Secret" ;;
  *"create --dry-run=server"*) cat >/dev/null; echo . >>"$CALLS.probes"
    [ "$(wc -l <"$CALLS.probes")" -gt "${STUB_REFUSALS:-0}" ] || { echo "${STUB_REFUSAL:-failed calling webhook \"mcluster.cnpg.io\": connection refused}" >&2; exit 1; } ;;
  *"-f -"*) cat >/dev/null ;;
esac
exit 0
EOF
printf '#!/usr/bin/env bash\necho "helm $*" >>"$CALLS"\necho "kind: CustomResourceDefinition"\n' >"$work/bin/helm"
printf '#!/usr/bin/env bash\nexit 0\n' >"$work/bin/sleep"
chmod +x "$work/bin"/*
# hook <name> <args...>: the hook with the stubs on PATH.
hook() {
  : >"$calls"
  rm -f "$calls.probes"
  out="$(CALLS="$calls" PATH="$work/bin:$PATH" "$HOOKS/$1" "${@:2}" 2>&1)"
  rc=$?
}

hook namespaces.sh ctx there missing
check "namespaces.sh makes only the namespace that is missing" '[ "$rc" = 0 ] && [ "$(grep -c "create namespace" "$calls")" = 1 ] && grep -qx "kubectl --context ctx create namespace missing" "$calls"'

hook crds.sh ctx ./crds/
check "crds.sh applies a directory server-side" '[ "$rc" = 0 ] && grep -qx "kubectl --context ctx apply --server-side --force-conflicts -f ./crds/" "$calls"'
hook crds.sh ctx /c/x-1.tgz --set a=b
check "crds.sh renders a packaged chart and applies that" '[ "$rc" = 0 ] && grep -qx "helm template crds /c/x-1.tgz --set a=b" "$calls" && grep -qx "kubectl --context ctx apply --server-side --force-conflicts -f -" "$calls"'

# The adoption of an operator installed by its plain manifest (the local stack before #2913).
export STUB_OPERATOR
STUB_OPERATOR="cnpg-controller-manager "
hook cloudnative-pg-adopt.sh ctx
check "an operator of the plain manifest: its Deployment goes and its pod is waited for" \
  '[ "$rc" = 0 ] && grep -q "delete deployment cnpg-controller-manager" "$calls" && grep -q "wait --for=delete pod" "$calls"'
check "no CustomResourceDefinition, database, namespace or webhook is deleted" '! grep -vqE "delete (deployment cnpg-controller-manager|serviceaccount cnpg-manager|clusterrolebinding cnpg-manager-rolebinding|clusterrole cnpg-manager)( |$)" < <(grep " delete " "$calls")'
for STUB_OPERATOR in "" "cnpg-controller-manager cloudnative-pg"; do
  hook cloudnative-pg-adopt.sh ctx
  check "nothing is deleted with no operator or Helm's own ('$STUB_OPERATOR')" '[ "$rc" = 0 ] && ! grep -q " delete " "$calls"'
done
unset STUB_OPERATOR

# #2738: after a node restart the operator's Deployment still reads Available while its webhook refuses.
STUB_REFUSALS=2 hook cloudnative-pg-webhook.sh ctx ok
check "the webhook is asked until it answers (#2738)" '[ "$rc" = 0 ] && [ "$(grep -c "create --dry-run=server -f -" "$calls")" = 3 ]'
STUB_REFUSALS=2 STUB_REFUSAL="admission denied" hook cloudnative-pg-webhook.sh ctx ok
check "any other answer is not waited on" '[ "$rc" = 0 ] && [ "$(grep -c "create --dry-run=server" "$calls")" = 1 ]'
hook cloudnative-pg-webhook.sh ctx failed
check "a failed release is not waited on" '[ "$rc" = 0 ] && [ ! -s "$calls" ]'

# The Secrets: files only, no value in a call or the output.
mkdir -p "$work/s/auth"
printf 'gh-very-secret' >"$work/s/auth/github-secret"
hook secrets.sh ctx ns1 auth "$work/s"
check "micold-auth is made from the directory's files" '[ "$rc" = 0 ] && grep -q "create secret generic micold-auth --from-file=$work/s/auth --dry-run=client" "$calls" && ! grep -q very-secret "$calls" && ! grep -q very-secret <<<"$out"'
hook secrets.sh ctx ns1 auth "$work/none"
check "micold-auth without its files fails, naming the directory" '[ "$rc" != 0 ] && grep -q "$work/none/auth" <<<"$out"'
hook secrets.sh ctx ns1 ca "$work/s"
san="$(openssl x509 -noout -ext subjectAltName -in "$work/s/link.crt" 2>/dev/null)"
check "the CA and a link certificate for the namespace are made in the directory and applied from there" \
  '[ "$rc" = 0 ] && grep -q "micold-orchestrator-link.ns1.svc" <<<"$san" && grep -q "create secret generic micold-ca --from-file=ca.key=$work/s/ca.key" "$calls" && grep -q "create secret tls micold-link-tls --cert=$work/s/link.crt" "$calls"'
before="$(cat "$work/s/ca.crt")"
hook secrets.sh ctx ns1 ca "$work/s"
check "a CA that is there is kept" '[ "$rc" = 0 ] && [ "$(cat "$work/s/ca.crt")" = "$before" ]'
hook secrets.sh ctx ns1 ca ""
check "with no directory a random CA is applied and leaves no file" '[ "$rc" = 0 ] && grep -q "create secret generic micold-ca" "$calls" && f="$(sed -n "s/.*--from-file=ca.key=\([^ ]*\) .*/\1/p" "$calls")" && [ -n "$f" ] && [ ! -e "$f" ]'
STUB_HAS_CA=1 hook secrets.sh ctx ns1 ca ""
check "with no directory the CA of an earlier install stays" '[ "$rc" = 0 ] && ! grep -q "create secret" "$calls"'
hook secrets.sh ctx ns1 claude "$work/s"
check "no saved Claude token, no Secret" '[ "$rc" = 0 ] && [ ! -s "$calls" ]'
echo sk-very-secret >"$work/s/claude-token"
hook secrets.sh ctx ns1 claude "$work/s"
check "a saved Claude token is applied from its file, never printed" '[ "$rc" = 0 ] && grep -q "micold-signin-claude --from-file=token=$work/s/claude-token" "$calls" && ! grep -q very-secret "$calls" && ! grep -q very-secret <<<"$out"'

# One installer. The e2e row L25 puts the operator back as it was before; nothing else applies a manifest of one.
: >"$calls"
rc=0
out="$(cd "$ROOT" && grep -rnE '\bhelm (upgrade|install)\b|apply .*manifest ' scripts deploy/hooks mise.toml .github --include='*.sh' --include='*.toml' --include='*.yml' |
  grep -vE '^[^:]*:[0-9]+:[[:space:]]*#|^scripts/tests/|_fail "|manifest cloudnative-pg-manifest')"
check "no script installs a chart or an operator beside the helmfile" '[ -z "$out" ]'
out=""
for chart in cloudnative-pg gateway-helm gateway-crds-helm tigera-operator calico-crds gateway-api; do
  file="$(basename "$("$INSTALLER" --path "$chart")")"
  grep -qF "{{ \$charts }}/$file" "$HELMFILE" || out+="$file "
done
check "the helmfile names every chart at the version the installer pins" '[ -z "$out" ]'

if ! command -v helmfile >/dev/null 2>&1 || ! command -v helm >/dev/null 2>&1; then
  if [ "${MICOLD_HELMFILE_REQUIRED:-0}" = 1 ]; then fail "helmfile and helm are not on PATH ($INSTALLER helm helmfile)"; fi
  echo "skip  the renders: helmfile and helm are not on PATH"
else
  # render <environment> [helmfile args...]: its micold release, into $out.
  render() {
    out="$(helmfile -q -f "$HELMFILE" -e "$1" -l name=micold --state-values-set capabilityChecks=false "${@:2}" template 2>"$work/err")"
    rc=$?
    [ "$rc" = 0 ] || out="$(cat "$work/err")"
  }
  render default
  check "no environment named is refused, naming them" '[ "$rc" != 0 ] && grep -q "name an environment" <<<"$out"'
  for e in local prod policy e2e e2e-auth e2e-bindrule e2e-provisioner e2e-listener e2e-coordinator e2e-workers e2e-refusal; do
    render "$e"
    check "$e renders" '[ "$rc" = 0 ] && grep -q "name: micold-orchestrator" <<<"$out"'
  done
  # Helm stores a null with the release, and `helm upgrade --reuse-values` then refuses it: "got null, want string" (#3015).
  out="$(for e in local prod policy e2e-tokens e2e-provisioner e2e-listener e2e-coordinator e2e-workers; do
    helmfile -q -f "$HELMFILE" -e "$e" build 2>&1 | grep -E 'chart: \./helm/micold$|: (null|~)$' | sed "s/^/$e/"
  done)"
  check "no release is installed with a null value" '[ "$(grep -c "chart: " <<<"$out")" = 8 ] && ! grep -vq "chart: " <<<"$out" && ! grep -rqE ": *(null|~)$" "$ROOT/deploy/environments"'
  render e2e-listener --state-values-set imageTag=t1,namespace=ns1
  check "the image tag and the namespace are state values" 'grep -q "micold-orchestrator:t1" <<<"$out" && grep -q "micold-postgres.ns1.svc" <<<"$out"'
  render e2e-signin --state-values-set bootstrapCodeFile=/etc/x/code
  check "the sign-in release takes the bootstrap code's file" '[ "$rc" = 0 ] && grep -q "bootstrap_code_file = \"/etc/x/code\"" <<<"$out"'
  render e2e-tokens --state-values-set sessionsNamespace=s1,daemonImage=d:x
  check "the tokens release runs its daemons in the sessions namespace, from this run's image, on its own database" \
    '[ "$rc" = 0 ] && [ "$(grep -c "image: \"*d:x" <<<"$out")" -ge 2 ] && grep -q "namespace: \"*s1" <<<"$out" && grep -q "name: micold-postgres" <<<"$out" && ! grep -q "name: \"*db\"*$" <<<"$out"'
  render local --state-values-set orchestratorStopped=true
  check "the local stack can be installed with its orchestrator stopped" 'grep -q "replicas: 0" <<<"$out"'
  render local
  check "the local stack runs the orchestrator, and daemons with no sign-in" '! grep -q "replicas: 0" <<<"$out" && ! grep -q "signIn" <<<"$out"'
  render local --state-values-set claudeSignIn=true,fakes=true
  check "a saved sign-in and the fake GitHub reach the daemons" 'grep -q "signIn" <<<"$out" && grep -q "http://fake-github:8080" <<<"$out"'
  # The policy of the daemon pods (#3015). daemon_policy: its rules besides DNS, the orchestrator and public 443, as JSON; "off" with none.
  daemon_policy() { python3 -Ic 'import sys, json, yaml
p = [d for d in yaml.safe_load_all(sys.stdin) if d and d["kind"] == "NetworkPolicy" and d["metadata"]["name"] == "micold-daemons"]
def fixed(r): return r["ports"][0]["port"] in (53, 8443) or r["to"][0].get("ipBlock", {}).get("cidr") == "0.0.0.0/0"
print(json.dumps([p[0]["metadata"]["namespace"]] + [r for r in p[0]["spec"]["egress"] if not fixed(r)]) if p else "off")' <<<"$out"; }
  fake_rule() { printf '{"to": [{"namespaceSelector": {"matchLabels": {"kubernetes.io/metadata.name": "%s"}}, "podSelector": {"matchLabels": {"app.kubernetes.io/name": "fake-github"}}}], "ports": [{"protocol": "TCP", "port": 8080}]}' "$1"; }
  render e2e-workers --state-values-set namespace=n1,sessionsNamespace=s1
  check "the workers release limits its daemon pods, with the fake GitHub as the one exception" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"s1\", $(fake_rule n1)]" ]'
  check "and its client API is on a node port, so that pods can try it" 'grep -q "nodePort: 30730" <<<"$out"'
  # #3303: a node port that Kubernetes picks can be the one a later Service of the install asks for. Every release, not only micold.
  out="$(helmfile -q -f "$HELMFILE" -e e2e-workers --state-values-set capabilityChecks=false template 2>"$work/err")"
  rc=$?
  picked="$(python3 -Ic 'import sys, yaml
s = [d for d in yaml.safe_load_all(sys.stdin) if d and d["kind"] == "Service"]
assert any(p.get("nodePort") == 30730 for d in s for p in d["spec"].get("ports", []))
print(*[d["metadata"]["name"] for d in s if d["spec"].get("type") in ("NodePort", "LoadBalancer")
        and not all(p.get("nodePort") for p in d["spec"]["ports"])])' <<<"$out")" || picked="not read"
  check "no Service of the workers stack gets a node port that Kubernetes picks${picked:+: $picked}" '[ "$rc" = 0 ] && [ -z "$picked" ]'
  render policy
  check "the policy release limits the pods of a sessions namespace of its own, with no exception" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold-e2e-sessions\"]" ]'
  for e in e2e-tokens e2e-listener e2e-coordinator e2e-provisioner prod; do
    render "$e"
    check "$e leaves the policy of the daemon pods off" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = off ]'
  done
  # The local stack: on from the start, the owner's file over it, the fake GitHub after the owner's entries.
  render local
  check "the local stack limits its daemon pods, with no exception" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\"]" ]'
  render local --state-values-set fakes=true
  check "with the fake GitHub it is the one exception" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\", $(fake_rule micold)]" ]'
  own="$work/network-policy.yaml"
  printf 'exceptions:\n  - cidr: 192.168.1.20/32\n    ports: [443]\n' >"$own"
  own_rule='{"to": [{"ipBlock": {"cidr": "192.168.1.20/32"}}], "ports": [{"protocol": "TCP", "port": 443}]}'
  render local --state-values-set "networkPolicyFile=$own"
  check "the owner's file adds a service and leaves the policy on" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\", $own_rule]" ]'
  render local --state-values-set "networkPolicyFile=$own,fakes=true"
  check "the fake GitHub comes after the owner's service" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\", $own_rule, $(fake_rule micold)]" ]'
  echo 'enabled: false' >"$own"
  render local --state-values-set "networkPolicyFile=$own,fakes=true"
  check "the owner's file turns the policy off" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = off ]'
  echo 'exceptions:' >"$own"
  render local --state-values-set "networkPolicyFile=$own,fakes=true"
  check "an empty list of exceptions keeps the fake GitHub" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\", $(fake_rule micold)]" ]'
  echo '# nothing chosen' >"$own"
  render local --state-values-set "networkPolicyFile=$own"
  check "a file with nothing in it leaves the policy on" '[ "$rc" = 0 ] && [ "$(daemon_policy)" = "[\"micold\"]" ]'
  for bad in 'exceptions: [{cidr: 192.168.1.20, ports: [443]}]|exceptions[0]: 192.168.1.20 is not an address range' 'exceptions: gitea|got string, want array' 'enable: false|additional properties'; do
    echo "${bad%%|*}" >"$own"
    render local --state-values-set "networkPolicyFile=$own,fakes=true"
    check "refused with the chart's message: ${bad%%|*}" '[ "$rc" != 0 ] && grep -qF -- "${bad##*|}" <<<"$out"'
  done
  # state <environment> <release> <key>: a setting of the release in the resolved helmfile.
  state() { helmfile -q -f "$HELMFILE" -e "$1" build 2>/dev/null | python3 -Ic 'import sys, yaml
r = [r for d in yaml.safe_load_all(sys.stdin) for r in (d or {}).get("releases", []) if r["name"] == sys.argv[1]]
print(r[0].get(sys.argv[2]) if r else "")' "$2" "$3"; }
  out="$(for e in e2e e2e-refusal e2e-bindrule e2e-listener prod local; do echo "$e $(state "$e" micold wait) $(state "$e" micold timeout) $(state "$e" micold forceConflicts)"; done)"
  want="e2e True 180 False
e2e-refusal False 60 False
e2e-bindrule False 60 False
e2e-listener True 300 True
prod True 420 False
local True 600 False"
  check "a release that must never be Ready is not waited for, the others get their time" '[ "$out" = "$want" ]'
  out="$(state local cloudnative-pg takeOwnership) $(state local cloudnative-pg namespace) $(state local micold needs)"
  check "the operator's chart takes over a cluster's objects, before the release that needs it" '[ "$out" = "True cnpg-system ['"'kind-micold-local/cnpg-system/cloudnative-pg'"']" ]'

  # The operators and the fakes, whose charts CI's job installs.
  missing=""
  for chart in cloudnative-pg gateway-helm tigera-operator; do [ -s "$("$INSTALLER" --path "$chart")" ] || missing+="$chart "; done
  if [ -n "$missing" ]; then
    [ "${MICOLD_HELMFILE_REQUIRED:-0}" != 1 ] || fail "the pinned charts are not installed: $missing"
    echo "skip  the operators' renders: no $missing($INSTALLER)"
  else
    for e in prod policy local; do
      out="$(helmfile -q -f "$HELMFILE" -e "$e" -l tier!=app --state-values-set fakes=true template 2>&1)"
      rc=$?
      case "$e" in
        prod) check "prod brings Envoy Gateway, its Gateway, CloudNativePG and the fake identity provider, and no Gateway API CRD" \
          '[ "$rc" = 0 ] && grep -q "kind: GatewayClass" <<<"$out" && grep -q "image: docker.io/envoyproxy/gateway:" <<<"$out" && grep -q "image: \"ghcr.io/cloudnative-pg/cloudnative-pg:" <<<"$out" && grep -q "image: \"micold-fake-idp:e2e\"" <<<"$out" && ! grep -q "group: gateway.networking.k8s.io$" <(grep -A40 "kind: CustomResourceDefinition" <<<"$out") && ! grep -q safe-upgrades <<<"$out"' ;;
        policy) check "policy brings Calico with the pod range of deploy/kind/policy.yaml" \
          '[ "$rc" = 0 ] && grep -q "cidr: $(sed -n "s/^ *podSubnet: *//p" "$ROOT/deploy/kind/policy.yaml")" <<<"$out"' ;;
        local) check "local brings CloudNativePG, whose CRDs outlive the release, and the fake GitHub when asked" \
          '[ "$rc" = 0 ] && grep -q "helm.sh/resource-policy: keep" <<<"$out" && grep -q "image: \"micold-fake-github:local\"" <<<"$out"' ;;
      esac
    done
  fi
fi

echo
if [ "$failures" -ne 0 ]; then
  echo "helmfile: $failures of $cases case(s) failed"
  exit 1
fi
echo "helmfile: all $cases cases passed"
