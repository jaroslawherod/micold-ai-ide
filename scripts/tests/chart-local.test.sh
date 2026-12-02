#!/usr/bin/env bash
# The chart's kind-mode values deploy/helm/micold/ci/local.yaml (#1732 M5, FR-020, FR-021, FR-022):
# Postgres StatefulSet, Service and Secret; the orchestrator on state.mode=postgres reading the URL
# from that Secret through a [database] config; the seeded daemon sidecars dialling its socket; the
# allow-origin list; the web image on 8731; and the exact state.mode refusal. Needs `helm`
# (scripts/install-kube-tools.sh); skips without it. kubeconform runs in scripts/chart-check.sh.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="$ROOT/deploy/helm/micold"
command -v helm >/dev/null 2>&1 || { echo "chart-local.test: SKIP: helm is not on PATH (scripts/install-kube-tools.sh installs it)"; exit 0; }

failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

render() { helm template micold "$CHART" --namespace micold "$@" 2>&1; }
# doc <file> <kind> <name>: the one rendered document of that kind and name.
doc() {
  python3 - "$@" <<'PY'
import sys, yaml
f, kind, name = sys.argv[1:4]
for d in yaml.safe_load_all(open(f)):
    if d and d.get("kind") == kind and d["metadata"]["name"] == name:
        print(yaml.safe_dump(d)); break
PY
}

if ! render -f "$CHART/ci/local.yaml" >"$tmp/local.yaml"; then fail "ci/local.yaml does not render: $(cat "$tmp/local.yaml")"; fi
doc "$tmp/local.yaml" StatefulSet micold-postgres >"$tmp/pg"
grep -q "image: docker.io/library/postgres:18.7-alpine3.24@sha256:" "$tmp/pg" && pass "Postgres StatefulSet with a pinned image" || fail "postgres statefulset: $(cat "$tmp/pg")"
doc "$tmp/local.yaml" Service micold-postgres | grep -q "port: 5432" && pass "Postgres Service on 5432" || fail "postgres service"
doc "$tmp/local.yaml" Secret micold-postgres >"$tmp/sec"
grep -q "url:" "$tmp/sec" && grep -q "password:" "$tmp/sec" && pass "Postgres Secret holds the password and the URL" || fail "postgres secret: $(cat "$tmp/sec")"
doc "$tmp/local.yaml" ConfigMap micold-orchestrator-config >"$tmp/cm"
grep -q 'url_file = \\"/etc/micold/database/url\\"\|url_file = "/etc/micold/database/url"' "$tmp/cm" && pass "orchestrator config names the URL file" || fail "orchestrator config: $(cat "$tmp/cm")"
doc "$tmp/local.yaml" Deployment micold-orchestrator >"$tmp/orch"
grep -q -- "- --config=/etc/micold/daemon.toml" "$tmp/orch" && grep -q "secretName: micold-postgres" "$tmp/orch" && pass "orchestrator runs with the database config and Secret" || fail "orchestrator db wiring"
grep -q -- "- --api-addr=127.0.0.1:8730" "$tmp/orch" && grep -q -- "- --allow-origin=http://127.0.0.1:8731" "$tmp/orch" && grep -q -- "- --allow-origin=http://localhost:8731" "$tmp/orch" && pass "API on pod loopback, both origins allowed" || fail "api/origin args: $(grep -- '--' "$tmp/orch")"
grep -q "name: daemon-0" "$tmp/orch" && grep -q "name: seed-0" "$tmp/orch" && pass "a seeded daemon sidecar dials the orchestrator socket" || fail "daemon sidecar missing"
doc "$tmp/local.yaml" ConfigMap micold-seed >"$tmp/seed"
grep -q "seed-catalog.sh" "$tmp/seed" && pass "the seed script ships in a ConfigMap" || fail "seed configmap"
doc "$tmp/local.yaml" Deployment micold-web >"$tmp/web"
grep -q 'image: micold-web:local' "$tmp/web" && grep -q "containerPort: 8731" "$tmp/web" && pass "web image micold-web:local on 8731" || fail "web: $(cat "$tmp/web")"

# Defaults render no Postgres, no daemon, no api args.
render >"$tmp/default.yaml"
grep -q "micold-postgres\|daemon-0\|--api-addr" "$tmp/default.yaml" && fail "defaults render kind-mode pieces" || pass "defaults render none of it"

# state.mode: file and postgres render, anything else fails with the exact message.
for mode in sqlite bogus; do
  out="$(render --set state.mode=$mode)"
  grep -qF "state.mode=$mode is not supported by this chart: use file or postgres" <<<"$out" && pass "state.mode=$mode refused" || fail "state.mode=$mode: $out"
done
render --set state.mode=postgres --set postgres.enabled=true >/dev/null && pass "state.mode=postgres renders" || fail "state.mode=postgres"
out="$(render --set state.mode=postgres)"
grep -q "state.mode=postgres needs postgres.enabled=true or database.existingSecret" <<<"$out" && pass "postgres without a database is refused" || fail "postgres without db: $out"

# hostData.path (#2071, FR-003, FR-004): every volume of state on the node's directory, no PVC.
python3 - "$tmp/local.yaml" <<'PY2' && pass "hostData.path puts postgres, orchestrator and daemon-0 on hostPath subdirectories, no PVC" || fail "hostData volumes: $(doc "$tmp/local.yaml" StatefulSet micold-postgres)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
def vols(kind, name):
    d = next(d for d in docs if d["kind"] == kind and d["metadata"]["name"] == name)
    return d, {v["name"]: v for v in d["spec"]["template"]["spec"]["volumes"]}
pg, v = vols("StatefulSet", "micold-postgres")
assert "volumeClaimTemplates" not in pg["spec"], "postgres still has a volumeClaimTemplate"
assert v["data"]["hostPath"] == {"path": "/var/micold-local/postgres", "type": "Directory"}, v["data"]
_, v = vols("Deployment", "micold-orchestrator")
assert v["data"]["hostPath"] == {"path": "/var/micold-local/orchestrator", "type": "Directory"}, v["data"]
assert v["daemon-0"]["hostPath"] == {"path": "/var/micold-local/daemon-0", "type": "Directory"}, v["daemon-0"]
assert not [d for d in docs if d["kind"] == "PersistentVolumeClaim"], "a PVC rendered"
PY2

# hostData.path empty renders what main's chart renders (FR-011), for the defaults and for
# ci/local.yaml without the value (both sides use the same values, so main itself passes).
if base="$(git -C "$ROOT" merge-base HEAD origin/main 2>/dev/null)"; then
  mkdir "$tmp/main"
  git -C "$ROOT" archive "$base" deploy/helm/micold | tar -x -C "$tmp/main"
  mchart="$tmp/main/deploy/helm/micold"
  helm template micold "$mchart" --namespace micold >"$tmp/m-default" 2>&1
  render >"$tmp/n-default"
  grep -v "hostData" "$CHART/ci/local.yaml" | grep -v "path: /var/micold-local" >"$tmp/local-nohost.yaml"
  helm template micold "$mchart" --namespace micold -f "$tmp/local-nohost.yaml" >"$tmp/m-local" 2>&1
  render -f "$tmp/local-nohost.yaml" >"$tmp/n-local"
  # The Postgres password is random per render: drop the Secret lines that carry it.
  strip() { grep -vE '^\s*(password|url): ' "$1" | grep -v 'checksum/'; }
  for c in default local; do
    diff <(strip "$tmp/m-$c") <(strip "$tmp/n-$c") >"$tmp/diff-$c" && pass "hostData.path empty renders main's manifests ($c)" || fail "hostData.path empty changes the $c render: $(head -40 "$tmp/diff-$c")"
  done
else
  echo "skip  no origin/main to compare the empty hostData.path render against"
fi

exit "$failures"
