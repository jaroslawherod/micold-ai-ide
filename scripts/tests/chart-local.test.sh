#!/usr/bin/env bash
# S1 (#2657, FR-001, FR-002, SC-001): the local stack installs the production values plus one
# overlay. Renders deploy/environments/prod/micold.yaml (A) and deploy/environments/prod/micold.yaml + deploy/environments/local/micold.yaml (B, B' with the fakes)
# and fails on any difference outside the allowed groups of
# specs/2657-local-stack-prod-chart/contracts/chart-values.md: (a) images and pull policy, (b) test
# fakes, (c) access, (d) the data binding, (f) #2689's provisioner and listener (FR-020), and (g) #3015's policy of the daemon pods. Negative controls
# (a state mode, a resource, a probe-bearing ops switch, a Service type) must each fail it. Needs `helm`
# (scripts/dev/install-kube-tools.sh); skips without it.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="$ROOT/deploy/helm/micold"
if ! command -v helm >/dev/null 2>&1; then
  # CI installs helm: a skip there would pass the check silently.
  [ "${CI:-}" = true ] && { echo "chart-local.test: FAIL: helm is not on PATH and CI=true"; exit 1; }
  echo "chart-local.test: SKIP: helm is not on PATH (scripts/dev/install-kube-tools.sh installs it)"; exit 0
fi

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

render() { helm template micold "$CHART" --namespace micold "$@" 2>&1; }
PROD=(-f "$ROOT/deploy/environments/prod/micold.yaml" --set daemons.image=ghcr.io/example/micold-daemon:test)
OVERLAY=(-f "$ROOT/deploy/environments/local/micold.yaml")

# The allowed differences, one regex per line over "<Kind>/<name>:<path>" (path with list items keyed by
# their name), each tagged with its group. A difference matching none fails.
cat >"$tmp/allowed" <<'ALLOWED'
a	:.*\.(image|imagePullPolicy)$
a	^[A-Za-z]+/micold-web(:.*)?$
b	:.*\.env\[[^]]*\]$
b	:.*\.env$
c	^(HTTPRoute|BackendTrafficPolicy)/
c	^ConfigMap/micold-orchestrator-config:
c	^Deployment/micold-orchestrator:.*containers\[orchestrator\]\.(args|env|volumeMounts\[auth-secrets\])
c	^Deployment/micold-orchestrator:.*volumes\[auth-secrets\]
c	^Service/micold-web
c	^Service/micold-orchestrator-api$
c	^Service/micold-orchestrator-relay$
c	^Service/micold-orchestrator-link:\.spec\.type$
c	^Deployment/micold-orchestrator:.*containers\[api-relay\]$
c	^Deployment/micold-orchestrator:.*annotations\.checksum/config$
c	^NetworkPolicy/.*web
d	^PersistentVolume/
d	^StorageClass/micold-instances$
d	^CronJob/micold-db-dump
d	^PersistentVolumeClaim/micold-data:.*storageClassName$
f	^(DaemonTemplate/default|Deployment/micold-listener|Role/micold-listener|RoleBinding/micold-listener|Secret/micold-listener-credential|ServiceAccount/micold-listener|ServiceAccount/micold-provisioner|Role/micold-orchestrator-instances|RoleBinding/micold-orchestrator-instances)$
f	^Deployment/micold-orchestrator:.*\.(automountServiceAccountToken|serviceAccountName|volumes\[listener-credential\]|volumeMounts\[listener-credential\])$
g	^NetworkPolicy/micold-daemons$
ALLOWED

# diffrender <A.yaml> <B.yaml>: print every difference as "<Kind>/<name>:<path>" (a document only in one
# render as "<Kind>/<name>"), one per line.
diffrender() {
  python3 - "$@" <<'PY'
import sys, yaml
def load(f):
    out = {}
    for d in yaml.safe_load_all(open(f)):
        if d:
            out[f'{d["kind"]}/{d["metadata"]["name"]}'] = d
    return out
a, b = load(sys.argv[1]), load(sys.argv[2])
def keyed(l):
    return {x["name"]: x for x in l} if l and all(isinstance(x, dict) and "name" in x for x in l) else None
def walk(x, y, path, out):
    if isinstance(x, dict) and isinstance(y, dict):
        for k in sorted(set(x) | set(y)):
            if k not in x or k not in y:
                out.append(f"{path}.{k}")
            else:
                walk(x[k], y[k], f"{path}.{k}", out)
    elif isinstance(x, list) and isinstance(y, list) and keyed(x) is not None and keyed(y) is not None:
        kx, ky = keyed(x), keyed(y)
        for k in sorted(set(kx) | set(ky)):
            if k not in kx or k not in ky:
                out.append(f"{path}[{k}]")
            else:
                walk(kx[k], ky[k], f"{path}[{k}]", out)
    elif x != y:
        out.append(path)
for k in sorted(set(a) | set(b)):
    if k not in a or k not in b:
        print(k)
    else:
        out = []
        walk(a[k], b[k], f"{k}:", out)
        print("\n".join(out)) if out else None
PY
}

# disallowed <A.yaml> <B.yaml>: the differences no allowed regex matches.
disallowed() {
  diffrender "$1" "$2" | while IFS= read -r line; do
    ok=0
    while IFS=$'\t' read -r _ re; do
      if [[ "$line" =~ $re ]]; then ok=1; break; fi
    done <"$tmp/allowed"
    [ "$ok" = 1 ] || printf '%s\n' "$line"
  done
}

render "${PROD[@]}" >"$tmp/A.yaml" || { fail "deploy/environments/prod/micold.yaml does not render: $(head -c 600 "$tmp/A.yaml")"; exit 1; }
render "${PROD[@]}" "${OVERLAY[@]}" >"$tmp/B.yaml" || { fail "prod + overlay does not render: $(head -c 600 "$tmp/B.yaml")"; exit 1; }
render "${PROD[@]}" "${OVERLAY[@]}" -f "$ROOT/deploy/environments/local/fakes.yaml" >"$tmp/B2.yaml" || fail "prod + overlay + fakes does not render: $(head -c 600 "$tmp/B2.yaml")"

for b in B B2; do
  extra="$(disallowed "$tmp/A.yaml" "$tmp/$b.yaml")"
  [ -z "$extra" ] && pass "$b: every difference from production is in an allowed group" || fail "$b: not in an allowed group: $(printf '%s' "$extra" | sed -n 1,20p | tr '\n' ' ')"
done

# #3015 (FR-015): the overlay limits what daemon pods can reach, and the switch changes that one object.
render "${PROD[@]}" "${OVERLAY[@]}" --set networkPolicy.daemons.enabled=false >"$tmp/Boff.yaml"
# The listener's credential is random in every render.
extra="$(diffrender "$tmp/Boff.yaml" "$tmp/B.yaml" | grep -v '^Secret/micold-listener-credential:')"
[ "$extra" = NetworkPolicy/micold-daemons ] && pass "the overlay turns the daemon pods' policy on, and nothing else comes with it" || fail "the daemon pods' policy in the overlay: $(tr '\n' ' ' <<<"$extra" | cut -c1-300)"

# Negative controls: each must produce a difference (or a render error) the allow-list refuses.
negative() { # <label> <helm args...>
  local label="$1"; shift
  if ! render "${PROD[@]}" "${OVERLAY[@]}" "$@" >"$tmp/neg.yaml"; then pass "negative control: $label is refused by the chart"; return; fi
  if [ -n "$(disallowed "$tmp/A.yaml" "$tmp/neg.yaml")" ]; then pass "negative control: $label fails the check"; else fail "negative control: $label passes the check"; fi
}
negative "state.mode=file" --set state.mode=file
negative "ops.enabled=false" --set ops.enabled=false
negative "orchestrator.enroll.service.type=NodePort" --set orchestrator.enroll.service.type=NodePort
negative "resources.limits.cpu=1" --set resources.limits.cpu=1

# The production render is unchanged by this feature (FR-001: one production values file): the chart and
# prod.yaml of the base (CHART_BASE_REF, default origin/main) render the same as now, at the same inputs.
base="${CHART_BASE_REF:-origin/main}"
prod=deploy/environments/prod/micold.yaml
# A base from before #2913 has the values beside the chart.
git -C "$ROOT" cat-file -e "$base:$prod" 2>/dev/null || prod=deploy/helm/micold/ci/prod.yaml
if git -C "$ROOT" cat-file -e "$base:$prod" 2>/dev/null; then
  mkdir -p "$tmp/base" && git -C "$ROOT" archive "$base" deploy/helm/micold "$prod" | tar -x -C "$tmp/base"
  # The hooks of `helm test` (#3015) are no part of what an install makes.
  render "${PROD[@]}" --skip-tests >"$tmp/Anotests.yaml"
  # A release bumps appVersion (the version label and the image tag): the base renders with this tree's.
  app_line="$(grep -m1 '^appVersion:' "$ROOT/deploy/helm/micold/Chart.yaml")"
  sed -i "s|^appVersion:.*|$app_line|" "$tmp/base/deploy/helm/micold/Chart.yaml"
  helm template micold "$tmp/base/deploy/helm/micold" --namespace micold --skip-tests -f "$tmp/base/$prod" \
    --set daemons.image=ghcr.io/example/micold-daemon:test >"$tmp/base.yaml" 2>&1
  # #2824 pins the CloudNativePG Cluster to the image the dump client uses (`imageName`, and its comment): the pin is the
  # fix, the same Postgres major the operator's default already runs, so those two lines are left out.
  # #2814 writes the board's limits, `[kanban]`, with the values the orchestrator has built in: its tables are left
  # out too, up to the next table or the end of the config.
  strip_gate() {
    awk '/^ *\[/ { skip = /^ *\[kanban/ } !/^    / && !/^$/ { skip = 0 } !skip' "$1" |
      grep -v -e 'checksum/config:' -e '^  imageName: "ghcr.io/cloudnative-pg/' -e '#2824: pinned'
  }
  strip_gate "$tmp/base.yaml" >"$tmp/base.cmp"; strip_gate "$tmp/Anotests.yaml" >"$tmp/A.cmp"
  cmp -s "$tmp/base.cmp" "$tmp/A.cmp" && pass "the production render is identical to $base" || fail "the production render differs from $base: $(diff "$tmp/base.cmp" "$tmp/A.cmp" | sed -n 1,10p)"
else
  echo "skip  production render against $base: not available"
fi

# The local overlay's own objects (FR-017): no fixed daemon, the claim bound to its directory, web on
# 8731, both origins.
python3 - "$tmp/B.yaml" <<'PY' && pass "local topology: no fixed daemon, the data claim bound to its directory, web on 8731, both origins" || fail "local-topology assertions failed (see python output above)"
import sys, yaml
b = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
def get(kind, name): return next(d for d in b if d["kind"] == kind and d["metadata"]["name"] == name)
assert not any(d["kind"] == "StatefulSet" and d["metadata"]["name"] == "micold-daemon" for d in b)
pvs = {d["metadata"]["name"]: d for d in b if d["kind"] == "PersistentVolume"}
assert list(pvs) == ["micold-data"], list(pvs)
assert pvs["micold-data"]["spec"]["hostPath"]["path"] == "/var/micold-local/orchestrator-pvc"
assert not any("cnpg" in p for p in (v["spec"]["hostPath"]["path"] for v in pvs.values())), "a database volume is bound"
# BUG-2829: the listener's claims go under the namespace the script links to <data>/instance-pvc, and
# an unlinked coordinator is kept.
sc = get("StorageClass", "micold-instances")
assert sc["provisioner"] == "rancher.io/local-path" and sc["reclaimPolicy"] == "Delete", sc
assert sc["parameters"] == {"pathPattern": "{{ .PVC.Namespace }}/{{ .PVC.Name }}/volume"}, sc
assert get("DaemonTemplate", "default")["spec"]["storage"]["className"] == sc["metadata"]["name"]
oenv = get("Deployment", "micold-orchestrator")["spec"]["template"]["spec"]["containers"][0]["env"]
assert {"name": "MICOLD_COORDINATOR_ON_UNLINKED", "value": "keep"} in oenv, oenv
lenv = get("Deployment", "micold-listener")["spec"]["template"]["spec"]["containers"][0]["env"]
assert {"name": "MICOLD_LISTENER_VOLUMES_PERSIST", "value": "true"} in lenv, lenv
web = get("Deployment", "micold-web")
assert web["spec"]["template"]["spec"]["containers"][0]["image"] == "micold-web:local"
assert any(p.get("containerPort") == 8731 for p in web["spec"]["template"]["spec"]["containers"][0]["ports"])
orch = get("Deployment", "micold-orchestrator")["spec"]["template"]["spec"]["containers"]
assert [c["name"] for c in orch] == ["orchestrator", "api-relay"], [c["name"] for c in orch]
# BUG-2925: the published ports. The API stays on the pod's loopback; the relay carries the NodePort to it.
assert "--api-addr=127.0.0.1:8730" in orch[0]["args"], orch[0]["args"]
relay = orch[1]
assert relay["image"] == "micold-orchestrator:local" and relay["command"] == ["/micold-daemon", "relay"], relay
assert relay["args"] == ["--listen=0.0.0.0:8732", "--to=127.0.0.1:8730"], relay["args"]
assert relay["ports"] == [{"name": "relay", "containerPort": 8732}], relay["ports"]
assert relay["securityContext"] == orch[0]["securityContext"], relay["securityContext"]
rs = get("Service", "micold-orchestrator-relay")["spec"]
assert rs["type"] == "NodePort" and rs["ports"] == [{"name": "api", "port": 8730, "targetPort": "relay", "nodePort": 30730}], rs
assert rs["selector"]["app.kubernetes.io/component"] == "orchestrator", rs
ws = get("Service", "micold-web")["spec"]
assert ws["type"] == "NodePort" and ws["ports"][0]["nodePort"] == 30731, ws
for o in ("http://127.0.0.1:8731", "http://localhost:8731"):
    assert f"--allow-origin={o}" in orch[0]["args"], orch[0]["args"]
assert "CronJob" in {d["kind"] for d in b}
# #3267: a node port that Kubernetes picks can be the one a later Service of the install asks for.
for s in (d for d in b if d["kind"] == "Service" and d["spec"].get("type") in ("NodePort", "LoadBalancer")):
    assert all(p.get("nodePort") for p in s["spec"]["ports"]), (s["metadata"]["name"], s["spec"])
PY

# The exact state.mode refusal is the chart's own (kept).
out="$(render "${PROD[@]}" "${OVERLAY[@]}" --set state.mode=bogus --set provisioner.enabled=false)"
grep -qF "state.mode=bogus is not supported by this chart: use file or postgres" <<<"$out" && pass "state.mode=bogus refused with the exact message" || fail "state.mode=bogus: $out"

# BUG-2925: what the published ports refuse, and that they are off by default.
refused() { # <label> <message> <helm args...>
  local label="$1" msg="$2"; shift 2
  local out rc=0
  out="$(render "${PROD[@]}" "${OVERLAY[@]}" "$@")" || rc=$?
  { [ "$rc" != 0 ] && grep -qF -- "$msg" <<<"$out"; } && pass "refused: $label" || fail "not refused: $label: $(tail -c 300 <<<"$out")"
}
refused "api.nodePort with bindAll" "orchestrator.api.nodePort does not go with orchestrator.api.bindAll" \
  --set orchestrator.api.bindAll=true --set 'orchestrator.auth.config=[auth]'
refused "api.nodePort without the API" "orchestrator.api.nodePort needs orchestrator.api.enabled" --set orchestrator.api.enabled=false
refused "api.nodePort with the NetworkPolicies" "do not go with networkPolicy.enabled" --set networkPolicy.enabled=true --set web.service.nodePort=0
refused "web.service.nodePort with the NetworkPolicies" "do not go with networkPolicy.enabled" --set networkPolicy.enabled=true --set orchestrator.api.nodePort=0
grep -qE 'nodePort:|api-relay|orchestrator-relay' "$tmp/A.yaml" && fail "the production render sets a node port or has a relay" || pass "production render sets no node port and has no relay"

# #3530: the web server in front of the orchestrator's API. Off by default; on, it names the relay Service.
render "${PROD[@]}" "${OVERLAY[@]}" --set web.proxyApi=true >"$tmp/proxy.yaml"
extra="$(diffrender "$tmp/B.yaml" "$tmp/proxy.yaml" | grep -v '^Secret/micold-listener-credential:')"
[ "$extra" = 'Deployment/micold-web:.spec.template.spec.containers[web].env' ] && grep -qF 'value: "micold-orchestrator-relay:8730"' "$tmp/proxy.yaml" \
  && pass "web.proxyApi points the web server at the relay Service and changes nothing else" || fail "web.proxyApi: $(tr '\n' ' ' <<<"$extra" | cut -c1-300)"
refused "web.proxyApi without the relay" "web.proxyApi needs orchestrator.api.nodePort" --set web.proxyApi=true --set orchestrator.api.nodePort=0

# #2824: the database server and the dump client are one pinned image. The CloudNativePG Cluster and the
# db-dump CronJob take it from cloudnativepg.imageName, so pg_dump can never be older than the server (the operator's
# own default image moved to a new major while the dump kept an older client). Both follow an override together.
pgimage() {
  python3 - "$1" <<'PY'
import sys, yaml
ds = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
cl = next(d for d in ds if d["kind"] == "Cluster")["spec"].get("imageName", "")
cj = next(d for d in ds if d["kind"] == "CronJob")["spec"]["jobTemplate"]["spec"]["template"]["spec"]["containers"][0]["image"]
print(cl); print(cj)
PY
}
render "${PROD[@]}" "${OVERLAY[@]}" >"$tmp/pg1.yaml"
render "${PROD[@]}" "${OVERLAY[@]}" --set cloudnativepg.imageName=ghcr.io/example/postgresql:99.1 >"$tmp/pg2.yaml"
mapfile -t pg1 < <(pgimage "$tmp/pg1.yaml")
mapfile -t pg2 < <(pgimage "$tmp/pg2.yaml")
{ [ -n "${pg1[0]:-}" ] && [ "${pg1[0]}" = "${pg1[1]:-}" ]; } && pass "the Cluster's imageName and the dump CronJob's image are the same pinned image" || fail "dump image and database image differ: Cluster '${pg1[0]:-}' CronJob '${pg1[1]:-}'"
{ [ "${pg2[0]:-}" = ghcr.io/example/postgresql:99.1 ] && [ "${pg2[1]:-}" = ghcr.io/example/postgresql:99.1 ]; } && pass "cloudnativepg.imageName moves the database and the dump client together" || fail "override reached only one: Cluster '${pg2[0]:-}' CronJob '${pg2[1]:-}'"
grep -qE '@sha256:[0-9a-f]{64}$' <<<"${pg1[0]:-}" && pass "the database image is pinned by digest" || fail "the Cluster's imageName has no sha256 digest"
out="$(render "${PROD[@]}" "${OVERLAY[@]}" --set cloudnativepg.imageName=)"
grep -qF "cloudnativepg.imageName" <<<"$out" && grep -qiE "fail|error" <<<"$out" && pass "an empty cloudnativepg.imageName is refused" || fail "empty cloudnativepg.imageName rendered: $(head -c 300 <<<"$out")"

# Default off: the chart's defaults and deploy/environments/prod/micold.yaml alone render no PersistentVolume and no dump CronJob.
grep -qE '^kind: (PersistentVolume|CronJob)$' "$tmp/A.yaml" && fail "production render has a PersistentVolume or CronJob" || pass "production render has no PersistentVolume and no CronJob"

exit "$failures"
