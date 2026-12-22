#!/usr/bin/env bash
# S1 (#2657, FR-001, FR-002, SC-001): the local stack installs the production values plus one
# overlay. Renders ci/prod.yaml (A) and ci/prod.yaml + ci/overlays/local.yaml (B, B' with the fakes and
# the demo) and fails on any difference outside the allowed groups of
# specs/2657-local-stack-prod-chart/contracts/chart-values.md: (a) images and pull policy, (b) test
# fakes, (c) access, (d) the data binding, (e) the daemon count, and (f) #2689's provisioner and listener (FR-020). Negative controls (a daemon mode,
# a state mode, a resource, a probe-bearing ops switch, a Service type) must each fail it. Needs `helm`
# (scripts/install-kube-tools.sh); skips without it.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="$ROOT/deploy/helm/micold"
if ! command -v helm >/dev/null 2>&1; then
  # CI installs helm: a skip there would pass the check silently.
  [ "${CI:-}" = true ] && { echo "chart-local.test: FAIL: helm is not on PATH and CI=true"; exit 1; }
  echo "chart-local.test: SKIP: helm is not on PATH (scripts/install-kube-tools.sh installs it)"; exit 0
fi

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

SHA=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
render() { helm template micold "$CHART" --namespace micold "$@" 2>&1; }
PROD=(-f "$CHART/ci/prod.yaml" --set daemons.count=2 --set daemons.image=ghcr.io/example/micold-daemon:test --set "daemons.enroll.caSha256=$SHA")
OVERLAY=(-f "$CHART/ci/overlays/local.yaml")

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
c	^Deployment/micold-orchestrator:.*annotations\.checksum/config$
c	^NetworkPolicy/.*web
d	^PersistentVolume/
d	^StorageClass/micold-instances$
d	^CronJob/micold-db-dump
d	^PersistentVolumeClaim/micold-data:.*storageClassName$
d	:.*volumeClaimTemplates(\[daemon\]\.spec\.storageClassName)?$
e	^StatefulSet/micold-daemon:.*\.replicas$
f	^(DaemonTemplate/default|Deployment/micold-listener|Role/micold-listener|RoleBinding/micold-listener|Secret/micold-listener-credential|ServiceAccount/micold-listener|ServiceAccount/micold-provisioner|Role/micold-orchestrator-instances|RoleBinding/micold-orchestrator-instances)$
f	^Deployment/micold-orchestrator:.*\.(automountServiceAccountToken|serviceAccountName|volumes\[listener-credential\]|volumeMounts\[listener-credential\])$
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

render "${PROD[@]}" >"$tmp/A.yaml" || { fail "ci/prod.yaml does not render: $(head -c 600 "$tmp/A.yaml")"; exit 1; }
render "${PROD[@]}" "${OVERLAY[@]}" >"$tmp/B.yaml" || { fail "prod + overlay does not render: $(head -c 600 "$tmp/B.yaml")"; exit 1; }
render "${PROD[@]}" "${OVERLAY[@]}" -f "$CHART/ci/local-fakes.yaml" --set daemons.demo=true >"$tmp/B2.yaml" || fail "prod + overlay + fakes does not render: $(head -c 600 "$tmp/B2.yaml")"

for b in B B2; do
  extra="$(disallowed "$tmp/A.yaml" "$tmp/$b.yaml")"
  [ -z "$extra" ] && pass "$b: every difference from production is in an allowed group" || fail "$b: not in an allowed group: $(printf '%s' "$extra" | head -20 | tr '\n' ' ')"
done

# Negative controls: each must produce a difference (or a render error) the allow-list refuses.
negative() { # <label> <helm args...>
  local label="$1"; shift
  if ! render "${PROD[@]}" "${OVERLAY[@]}" "$@" >"$tmp/neg.yaml"; then pass "negative control: $label is refused by the chart"; return; fi
  if [ -n "$(disallowed "$tmp/A.yaml" "$tmp/neg.yaml")" ]; then pass "negative control: $label fails the check"; else fail "negative control: $label passes the check"; fi
}
negative "daemons.mode=sidecar" --set daemons.mode=sidecar
negative "state.mode=file" --set state.mode=file
negative "daemons.resources.limits.cpu=1" --set daemons.resources.limits.cpu=1
negative "ops.enabled=false" --set ops.enabled=false
negative "link.service.type=ClusterIP" --set link.service.type=ClusterIP
negative "resources.limits.cpu=1" --set resources.limits.cpu=1

# The production render is unchanged by this feature (FR-001: one production values file): the chart and
# prod.yaml of the base (CHART_BASE_REF, default origin/main) render the same as now, at the same inputs.
base="${CHART_BASE_REF:-origin/main}"
if git -C "$ROOT" rev-parse -q --verify "$base^{commit}" >/dev/null && git -C "$ROOT" cat-file -e "$base:deploy/helm/micold/ci/prod.yaml" 2>/dev/null; then
  mkdir -p "$tmp/base" && git -C "$ROOT" archive "$base" deploy/helm/micold | tar -x -C "$tmp/base"
  helm template micold "$tmp/base/deploy/helm/micold" --namespace micold -f "$tmp/base/deploy/helm/micold/ci/prod.yaml" \
    --set daemons.count=2 --set daemons.image=ghcr.io/example/micold-daemon:test --set "daemons.enroll.caSha256=$SHA" --set daemons.enroll.tokenSecret=micold-daemon-tokens >"$tmp/base.yaml" 2>&1
  # The base has no tokenSecret in prod.yaml: pass it, and the same daemons.image as PROD, so only the chart's own rendering is compared.
  # #2449 adds an unset-by-default SEED_START_GATE_MODE to the seed script the config map carries (and so to its
  # checksum): neither changes what a production pod runs, so those lines are left out of the comparison.
  # #2824 pins the CloudNativePG Cluster to the image the dump client uses (`imageName`, and its comment): the pin is the
  # fix, the same Postgres major the operator's default already runs, so those two lines are left out as well.
  # #2814 writes the board's limits, `[kanban]`, with the values the orchestrator has built in: its tables are left
  # out too, up to the next table or the end of the config.
  strip_gate() {
    awk '/^ *\[/ { skip = /^ *\[kanban/ } !/^    / && !/^$/ { skip = 0 } !skip' "$1" |
      grep -v -e 'SEED_START_GATE_' -e 'session.start_gate' -e 'per_unit_mib' -e 'checksum/config:' -e '^  imageName: "ghcr.io/cloudnative-pg/' -e '#2824: pinned'
  }
  strip_gate "$tmp/base.yaml" >"$tmp/base.cmp"; strip_gate "$tmp/A.yaml" >"$tmp/A.cmp"
  cmp -s "$tmp/base.cmp" "$tmp/A.cmp" && pass "the production render is identical to $base" || fail "the production render differs from $base: $(diff "$tmp/base.cmp" "$tmp/A.cmp" | head -10)"
else
  echo "skip  production render against $base: not available"
fi

# Assertions carried from the sidecar test in meaning (FR-017).
python3 - "$tmp/B.yaml" "$tmp/B2.yaml" <<'PY' && pass "pod topology: daemons.resources on daemon containers only, local-<i> names, claims bound to their own directories, web on 8731, both origins, SEED_DEMO only with daemons.demo" || fail "pod-topology assertions failed (see python output above)"
import sys, yaml
def docs(f): return [d for d in yaml.safe_load_all(open(f)) if d]
b, b2 = docs(sys.argv[1]), docs(sys.argv[2])
def get(ds, kind, name): return next(d for d in ds if d["kind"] == kind and d["metadata"]["name"] == name)
sts = get(b, "StatefulSet", "micold-daemon")
spec = sts["spec"]["template"]["spec"]
want = {"limits": {"cpu": "4", "memory": "8Gi"}, "requests": {"cpu": "500m", "memory": "512Mi"}}
for c in spec["containers"]:
    got = {k: {q: str(v) for q, v in c.get("resources", {}).get(k, {}).items()} for k in ("limits", "requests")}
    assert got == want, (c["name"], got)
for d in b:
    s = d.get("spec", {}); s = s.get("template", {}).get("spec", s)
    if not isinstance(s, dict) or d["metadata"]["name"] == "micold-daemon": continue
    for c in s.get("containers", []) + s.get("initContainers", []):
        assert "resources" not in c, (d["kind"], d["metadata"]["name"], c["name"])
assert sts["spec"]["replicas"] == 2 and sts["spec"]["volumeClaimTemplates"][0]["spec"]["storageClassName"] == "micold-hostdata"
pvs = {d["metadata"]["name"]: d for d in b if d["kind"] == "PersistentVolume"}
for i in (0, 1):
    pv = pvs[f"micold-daemon-{i}"]
    assert pv["spec"]["hostPath"]["path"] == f"/var/micold-local/daemon-pvc-{i}", pv
    assert pv["spec"]["claimRef"]["name"] == f"daemon-micold-daemon-{i}", pv
assert pvs["micold-data"]["spec"]["hostPath"]["path"] == "/var/micold-local/orchestrator-pvc"
assert not any("cnpg" in p for p in (v["spec"]["hostPath"]["path"] for v in pvs.values())), "a database volume is bound"
# BUG-2829: the listener's claims go under the namespace the script links to <data>/instance-pvc, and
# an unlinked coordinator is kept.
sc = get(b, "StorageClass", "micold-instances")
assert sc["provisioner"] == "rancher.io/local-path" and sc["reclaimPolicy"] == "Delete", sc
assert sc["parameters"] == {"pathPattern": "{{ .PVC.Namespace }}/{{ .PVC.Name }}/volume"}, sc
assert get(b, "DaemonTemplate", "default")["spec"]["storage"]["className"] == sc["metadata"]["name"]
oenv = get(b, "Deployment", "micold-orchestrator")["spec"]["template"]["spec"]["containers"][0]["env"]
assert {"name": "MICOLD_COORDINATOR_ON_UNLINKED", "value": "keep"} in oenv, oenv
lenv = get(b, "Deployment", "micold-listener")["spec"]["template"]["spec"]["containers"][0]["env"]
assert {"name": "MICOLD_LISTENER_VOLUMES_PERSIST", "value": "true"} in lenv, lenv
web = get(b, "Deployment", "micold-web")
assert web["spec"]["template"]["spec"]["containers"][0]["image"] == "micold-web:local"
assert any(p.get("containerPort") == 8731 for p in web["spec"]["template"]["spec"]["containers"][0]["ports"])
orch = get(b, "Deployment", "micold-orchestrator")["spec"]["template"]["spec"]["containers"][0]
for o in ("http://127.0.0.1:8731", "http://localhost:8731"):
    assert f"--allow-origin={o}" in orch["args"], orch["args"]
def seeds(ds):
    out = set()
    for s in get(ds, "StatefulSet", "micold-daemon")["spec"]["template"]["spec"]["initContainers"] + get(ds, "StatefulSet", "micold-daemon")["spec"]["template"]["spec"]["containers"]:
        if any(e["name"] == "SEED_DEMO" for e in s.get("env", [])): out.add(s["name"])
    return out
assert not seeds(b), seeds(b)
assert seeds(b2), "daemons.demo=true renders no SEED_DEMO"
assert "CronJob" in {d["kind"] for d in b}
PY

# The exact state.mode refusal is the chart's own (kept).
out="$(render "${PROD[@]}" "${OVERLAY[@]}" --set state.mode=bogus --set provisioner.enabled=false)"
grep -qF "state.mode=bogus is not supported by this chart: use file or postgres" <<<"$out" && pass "state.mode=bogus refused with the exact message" || fail "state.mode=bogus: $out"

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

# Default off: the chart's defaults and ci/prod.yaml alone render no PersistentVolume and no dump CronJob.
grep -qE '^kind: (PersistentVolume|CronJob)$' "$tmp/A.yaml" && fail "production render has a PersistentVolume or CronJob" || pass "production render has no PersistentVolume and no CronJob"

exit "$failures"
