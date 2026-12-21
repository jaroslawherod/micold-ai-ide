#!/usr/bin/env bash
# The chart's kind-mode values deploy/helm/micold/ci/local-sidecar.yaml (#1732 M5, FR-020, FR-021, FR-022):
# Postgres StatefulSet, Service and Secret; the orchestrator on state.mode=postgres reading the URL
# from that Secret through a [database] config; the seeded daemon sidecars dialling its socket; the
# allow-origin list; the web image on 8731; and the exact state.mode refusal. Needs `helm`
# (scripts/install-kube-tools.sh); skips without it. kubeconform runs in scripts/chart-check.sh.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="$ROOT/deploy/helm/micold"
if ! command -v helm >/dev/null 2>&1; then
  # CI installs helm: a skip there would pass the check silently.
  [ "${CI:-}" = true ] && { echo "chart-local-sidecar.test: FAIL: helm is not on PATH and CI=true"; exit 1; }
  echo "chart-local-sidecar.test: SKIP: helm is not on PATH (scripts/install-kube-tools.sh installs it)"; exit 0
fi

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

if ! render -f "$CHART/ci/local-sidecar.yaml" >"$tmp/local.yaml"; then fail "ci/local-sidecar.yaml does not render: $(cat "$tmp/local.yaml")"; fi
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
# BUG-2093: the demo seed is opt-in.
grep -q "SEED_DEMO" "$tmp/orch" && fail "default values render SEED_DEMO" || pass "no SEED_DEMO by default"
render -f "$CHART/ci/local-sidecar.yaml" --set daemons.demo=true >"$tmp/demo.yaml"
doc "$tmp/demo.yaml" Deployment micold-orchestrator | grep -q "SEED_DEMO" && pass "daemons.demo=true renders SEED_DEMO" || fail "daemons.demo=true renders no SEED_DEMO"
# #2317 FR-006: the demo project's sessions have fixed ids, so only seed-0 seeds it.
python3 - "$tmp/demo.yaml" <<'PY7' && pass "daemons.demo=true sets SEED_DEMO on seed-0 only" || fail "SEED_DEMO seeds: $(doc "$tmp/demo.yaml" Deployment micold-orchestrator)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
seeds = {c["name"]: {e["name"] for e in c.get("env", [])} for c in d["spec"]["template"]["spec"]["initContainers"] if c["name"].startswith("seed-")}
assert len(seeds) >= 2, sorted(seeds)
with_demo = sorted(n for n, env in seeds.items() if "SEED_DEMO" in env)
assert with_demo == ["seed-0"], with_demo
PY7
# #2317 FR-001, FR-003, FR-004: ci/local-sidecar.yaml runs two daemon sidecars, daemon-0 and daemon-1, each
# seeded, each on its own hostPath directory, mounting only that one, with its HOME inside it.
python3 - "$tmp/local.yaml" <<'PY8' && pass "ci/local-sidecar.yaml: daemon-0 and daemon-1, seed-0 and seed-1, each daemon on its own hostPath volume only, HOME inside it" || fail "two daemons: $(doc "$tmp/local.yaml" Deployment micold-orchestrator)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
spec = d["spec"]["template"]["spec"]
containers = {c["name"]: c for c in spec["containers"]}
daemons = sorted(n for n in containers if n.startswith("daemon-"))
assert daemons == ["daemon-0", "daemon-1"], daemons
seeds = sorted(c["name"] for c in spec["initContainers"] if c["name"].startswith("seed-"))
assert seeds == ["seed-0", "seed-1"], seeds
v = {v["name"]: v for v in spec["volumes"]}
daemon_vols = {n for n in v if n.startswith("daemon-")}
for i in (0, 1):
    name = f"daemon-{i}"
    assert v[name]["hostPath"] == {"path": f"/var/micold-local/daemon-{i}", "type": "Directory"}, v[name]
    mounts = [m for m in containers[name]["volumeMounts"] if m["name"] in daemon_vols]
    assert [m["name"] for m in mounts] == [name], (name, mounts)
    home = {e["name"]: e.get("value") for e in containers[name]["env"]}["HOME"]
    assert home.startswith(mounts[0]["mountPath"].rstrip("/") + "/"), (name, home, mounts[0]["mountPath"])
PY8
# #2317 FR-007, FR-008, FR-010: every daemon-<i> container carries daemons.resources, and no other
# container or init container of any workload has resources.
# bounded <render> <daemons> <limits.cpu> <limits.memory> <requests.cpu> <requests.memory>
bounded() {
  python3 - "$@" <<'PY9'
import sys, yaml
f, count = sys.argv[1], int(sys.argv[2])
lcpu, lmem, rcpu, rmem = sys.argv[3:7]
want = {"limits": {"cpu": lcpu, "memory": lmem}, "requests": {"cpu": rcpu, "memory": rmem}}
daemons = []
for d in (d for d in yaml.safe_load_all(open(f)) if d):
    spec = d.get("spec", {})
    spec = spec.get("template", {}).get("spec", spec)
    for c in spec.get("containers", []):
        if c["name"].startswith("daemon-"):
            # Quantities compared as strings: `4` and "4" are the same quantity.
            got = {k: {q: str(v) for q, v in c.get("resources", {}).get(k, {}).items()} for k in ("limits", "requests")}
            assert got == want, (c["name"], got, want)
            daemons.append(c["name"])
        else:
            assert "resources" not in c, (d["kind"], d["metadata"]["name"], c["name"], c["resources"])
    for c in spec.get("initContainers", []):
        assert "resources" not in c, (d["kind"], d["metadata"]["name"], c["name"], c["resources"])
assert sorted(daemons) == [f"daemon-{i}" for i in range(count)], daemons
PY9
}
bounded "$tmp/local.yaml" 2 4 8Gi 500m 512Mi && pass "ci/local-sidecar.yaml: daemon-0 and daemon-1 bounded by the default daemons.resources, no other container has resources" || fail "daemon resources: $(doc "$tmp/local.yaml" Deployment micold-orchestrator)"
render -f "$CHART/ci/local-sidecar.yaml" --set daemons.count=3 >"$tmp/three.yaml"
bounded "$tmp/three.yaml" 3 4 8Gi 500m 512Mi && pass "daemons.count=3: all three daemons bounded" || fail "three daemons' resources: $(doc "$tmp/three.yaml" Deployment micold-orchestrator)"
render -f "$CHART/ci/local-sidecar.yaml" --set-string daemons.resources.limits.cpu=2 --set daemons.resources.requests.memory=1Gi >"$tmp/res-set.yaml"
bounded "$tmp/res-set.yaml" 2 2 8Gi 500m 1Gi && pass "daemons.resources values replace the defaults on every daemon" || fail "daemons.resources override: $(doc "$tmp/res-set.yaml" Deployment micold-orchestrator)"
out="$(render --set daemons.resources.cpu=4)" && fail "daemons.resources.cpu=4 renders: the schema accepts it" || { grep -q "daemons/resources" <<<"$out" && pass "daemons.resources.cpu=4 refused by the values schema" || fail "daemons.resources.cpu=4: $out"; }
# US5-1: the tokens suite's three daemons are bounded too.
render -f "$CHART/ci/e2e.yaml" -f "$CHART/ci/tokens.yaml" >"$tmp/tokens.yaml" || fail "ci/tokens.yaml does not render: $(cat "$tmp/tokens.yaml")"
bounded "$tmp/tokens.yaml" 3 4 8Gi 500m 512Mi && pass "ci/tokens.yaml: three daemons, each bounded, no other container has resources" || fail "tokens daemons' resources: $(doc "$tmp/tokens.yaml" Deployment micold-orchestrator)"
# #2341, #2582: the tokens suite's orchestrator reads GitHub and Jira from the fake, as the issue tracker e2e needs.
python3 - "$tmp/tokens.yaml" <<'PY10' && pass "ci/tokens.yaml: the orchestrator reads GitHub and Jira from the fake" || fail "tokens orchestrator env: $(doc "$tmp/tokens.yaml" Deployment micold-orchestrator)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
c = next(c for c in d["spec"]["template"]["spec"]["containers"] if c["name"] == "orchestrator")
env = {e["name"]: e.get("value") for e in c.get("env", [])}
for name in ("MICOLD_GITHUB_API_URL", "MICOLD_JIRA_API_URL"):
    assert env.get(name) == "http://fake-github:8080", (name, env)
PY10

# #2115: ci/local-fakes.yaml (MICOLD_LOCAL_FAKES=1) adds the fake-GitHub and fake-CLI environment to the
# daemon sidecar only, and the default values add none.
render -f "$CHART/ci/local-sidecar.yaml" -f "$CHART/ci/local-fakes.yaml" >"$tmp/fakes.yaml"
python3 - "$tmp/fakes.yaml" "$tmp/local.yaml" <<'PY6' && pass "ci/local-fakes.yaml sets the daemon's PATH and git rewrite, nothing else does" || fail "fakes env: $(doc "$tmp/fakes.yaml" Deployment micold-orchestrator)"
import sys, yaml
def envs(f):
    docs = [d for d in yaml.safe_load_all(open(f)) if d]
    d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
    return {c["name"]: {e["name"]: e.get("value") for e in c.get("env", [])} for c in d["spec"]["template"]["spec"]["containers"]}
fakes, plain = envs(sys.argv[1]), envs(sys.argv[2])
e = fakes["daemon-0"]
assert e["PATH"].startswith("/tmp/fake-bin:"), e
assert e["GIT_CONFIG_KEY_0"] == "url.http://fake-github:8080/.insteadOf" and e["GIT_CONFIG_VALUE_0"] == "https://github.com/", e
assert e["MICOLD_LOG_STDERR"] == "1", e
assert "PATH" not in fakes["orchestrator"], fakes["orchestrator"]
# #2126: the orchestrator reads GitHub's API from the fake, and only with the fakes on.
assert fakes["orchestrator"]["MICOLD_GITHUB_API_URL"] == "http://fake-github:8080", fakes["orchestrator"]
assert "MICOLD_GITHUB_API_URL" not in plain["orchestrator"], plain["orchestrator"]
# #2341: the orchestrator reads Jira from the fake too, and only with the fakes on.
assert fakes["orchestrator"]["MICOLD_JIRA_API_URL"] == "http://fake-github:8080", fakes["orchestrator"]
assert "MICOLD_JIRA_API_URL" not in plain["orchestrator"], plain["orchestrator"]
assert "PATH" not in plain["daemon-0"] and "GIT_CONFIG_COUNT" not in plain["daemon-0"], plain["daemon-0"]
# BUG-2222: so does a daemon reading an issue with a project's token.
assert e["MICOLD_GITHUB_API_URL"] == "http://fake-github:8080", e
assert "MICOLD_GITHUB_API_URL" not in plain["daemon-0"], plain["daemon-0"]
PY6
doc "$tmp/local.yaml" ConfigMap micold-seed >"$tmp/seed"
grep -q "seed-catalog.sh" "$tmp/seed" && pass "the seed script ships in a ConfigMap" || fail "seed configmap"
doc "$tmp/local.yaml" Deployment micold-web >"$tmp/web"
grep -q 'image: micold-web:local' "$tmp/web" && grep -q "containerPort: 8731" "$tmp/web" && pass "web image micold-web:local on 8731" || fail "web: $(cat "$tmp/web")"

# The daemon sidecar runs daemons.image (an image with git: repo_clone.rs shells out to it), not the
# distroless orchestrator image, and ci/local-sidecar.yaml names the locally built one.
python3 - "$tmp/local.yaml" <<'PY5' && pass "the daemon sidecar runs the daemon image from ci/local-sidecar.yaml" || fail "daemon image: $(doc "$tmp/local.yaml" Deployment micold-orchestrator)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
c = {c["name"]: c for c in d["spec"]["template"]["spec"]["containers"]}
assert c["daemon-0"]["image"] == "micold-daemon:local", c["daemon-0"]["image"]
assert c["orchestrator"]["image"] == "micold-orchestrator:local"
PY5
# Without hostData.path the daemon's catalog and clones live on the persistent claim, not an emptyDir
# that a pod restart wipes: seed and sidecar share a directory on it.
render -f "$CHART/ci/local-sidecar.yaml" --set hostData.path= >"$tmp/pvc-local"
python3 - "$tmp/pvc-local" <<'PY6' && pass "persistent: daemon-0 state is on the data PVC, seed and sidecar agree on the directory" || fail "daemon PVC: $(doc "$tmp/pvc-local" Deployment micold-orchestrator)"
import sys, yaml
docs = [d for d in yaml.safe_load_all(open(sys.argv[1])) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
spec = d["spec"]["template"]["spec"]
v = {v["name"]: v for v in spec["volumes"]}
assert "daemon-0" not in v or "emptyDir" not in v["daemon-0"], v.get("daemon-0")
side = next(c for c in spec["containers"] if c["name"] == "daemon-0")
seed = next(c for c in spec["initContainers"] if c["name"] == "seed-0")
cfg = side["command"][-1]
assert cfg.endswith("/daemon.toml") and cfg.startswith("/var/lib/micold-daemons/daemon-0/"), cfg
assert seed["command"][-1] == cfg.rsplit("/", 1)[0], seed["command"]
# #2190: the sidecar's HOME is a directory on that same volume (the seed creates it), so Claude Code's
# ~/.claude is writable on a read-only root and persists across restarts.
home = {e["name"]: e.get("value") for e in side["env"]}["HOME"]
assert home == cfg.rsplit("/", 1)[0] + "/home", home
for c in (side, seed):
    m = next(m for m in c["volumeMounts"] if cfg.startswith(m["mountPath"] + "/") or m["mountPath"] == cfg.rsplit("/", 1)[0])
    assert v[m["name"]].get("persistentVolumeClaim"), (c["name"], v[m["name"]])
PY6

# Defaults render no Postgres, no daemon, no api args.
render >"$tmp/default.yaml"
grep -q "micold-postgres\|daemon-0\|--api-addr" "$tmp/default.yaml" && fail "defaults render kind-mode pieces" || pass "defaults render none of it"

# #2492 T028c: daemons.mode defaults to pod: the default render has no daemon sidecar, and
# ci/local-sidecar.yaml (sidecar daemons) selects its mode explicitly.
grep -q '^  mode: pod$' <(sed -n '/^daemons:/,/^  count:/p' "$CHART/values.yaml") && pass "daemons.mode defaults to pod" || fail "daemons.mode default is not pod"
render --set daemons.count=1 --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca \
  --set orchestrator.enroll.enabled=true --set daemons.enroll.tokenSecret=t --set daemons.image=d:1 \
  --set daemons.enroll.caSha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef >"$tmp/defpod.yaml"
grep -q '^kind: StatefulSet$' "$tmp/defpod.yaml" && ! grep -qE '^ +- name: daemon-[0-9]$' "$tmp/defpod.yaml" && pass "default mode renders pod daemons, no sidecar" || fail "default mode does not render pod daemons"

# state.mode: file and postgres render, anything else fails with the exact message.
for mode in sqlite bogus; do
  out="$(render --set state.mode=$mode)"
  grep -qF "state.mode=$mode is not supported by this chart: use file or postgres" <<<"$out" && pass "state.mode=$mode refused" || fail "state.mode=$mode: $out"
done
render --set state.mode=postgres --set postgres.enabled=true >/dev/null && pass "state.mode=postgres renders" || fail "state.mode=postgres"
out="$(render --set state.mode=postgres)"
grep -q "state.mode=postgres needs exactly one of postgres.enabled" <<<"$out" && pass "postgres without a database is refused" || fail "postgres without db: $out"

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

# hostData.path empty (FR-011, #2071 F1/F3a): checked on the render itself, so it means the same on a
# pull request and on main. Postgres keeps its volumeClaimTemplate, the orchestrator's data volume is
# its PVC (an emptyDir with no-persistence.yaml), daemon-0 is an emptyDir, and nothing is a hostPath.
render -f "$CHART/ci/local-sidecar.yaml" --set hostData.path= >"$tmp/n-local"
render -f "$CHART/ci/local-sidecar.yaml" -f "$CHART/ci/no-persistence.yaml" --set hostData.path= >"$tmp/n-noper"
python3 - "$tmp/n-local" "$tmp/n-noper" <<'PY3' && pass "hostData.path empty: Postgres volumeClaimTemplates, orchestrator PVC (emptyDir without persistence), daemon-0 on the PVC (emptyDir without persistence), no hostPath" || fail "hostData.path empty render: $(doc "$tmp/n-local" StatefulSet micold-postgres)"
import sys, yaml
for f, orch in ((sys.argv[1], "pvc"), (sys.argv[2], "emptyDir")):
    text = open(f).read()
    assert "hostPath" not in text, f"{f}: a hostPath rendered"
    docs = [d for d in yaml.safe_load_all(text) if d]
    def vols(kind, name):
        d = next(d for d in docs if d["kind"] == kind and d["metadata"]["name"] == name)
        return d, {v["name"]: v for v in d["spec"]["template"]["spec"]["volumes"]}
    pg, v = vols("StatefulSet", "micold-postgres")
    assert [t["metadata"]["name"] for t in pg["spec"].get("volumeClaimTemplates", [])] == ["data"], pg["spec"]
    _, v = vols("Deployment", "micold-orchestrator")
    if orch == "pvc":
        assert v["data"] == {"name": "data", "persistentVolumeClaim": {"claimName": "micold-data"}}, v["data"]
        assert [d for d in docs if d["kind"] == "PersistentVolumeClaim"], "no orchestrator PVC"
    else:
        assert v["data"] == {"name": "data", "emptyDir": {}}, v["data"]
    # daemon-0: on the data PVC (no volume of its own, see PY6) when persistent, else an emptyDir.
    if orch == "pvc":
        assert "daemon-0" not in v, v["daemon-0"]
    else:
        assert v["daemon-0"] == {"name": "daemon-0", "emptyDir": {}}, v["daemon-0"]
PY3
# Plain defaults (no values file): the orchestrator's data volume is its PVC, and nothing is a hostPath.
python3 - "$tmp/default.yaml" <<'PY4' && pass "defaults: orchestrator data on its PVC, no hostPath" || fail "defaults render: $(doc "$tmp/default.yaml" Deployment micold-orchestrator)"
import sys, yaml
text = open(sys.argv[1]).read()
assert "hostPath" not in text, "a hostPath rendered"
docs = [d for d in yaml.safe_load_all(text) if d]
d = next(d for d in docs if d["kind"] == "Deployment" and d["metadata"]["name"] == "micold-orchestrator")
v = {v["name"]: v for v in d["spec"]["template"]["spec"]["volumes"]}
assert v["data"] == {"name": "data", "persistentVolumeClaim": {"claimName": "micold-data"}}, v["data"]
assert [d for d in docs if d["kind"] == "PersistentVolumeClaim" and d["metadata"]["name"] == "micold-data"], "no orchestrator PVC"
PY4

# postgres.password (#2071 F8): a set value is the Secret's password; unset, a random 32 characters.
render -f "$CHART/ci/local-sidecar.yaml" --set postgres.password=abc >"$tmp/pw-set"
render -f "$CHART/ci/local-sidecar.yaml" >"$tmp/pw-unset"
pw_of() { doc "$1" Secret micold-postgres | sed -n "s/^  password: *//p" | tr -d "'\""; }
[ "$(pw_of "$tmp/pw-set")" = abc ] && pass "postgres.password=abc is the Secret's password" || fail "postgres.password set: $(doc "$tmp/pw-set" Secret micold-postgres)"
p="$(pw_of "$tmp/pw-unset")"
[ "${#p}" = 32 ] && [ "$p" != abc ] && pass "without postgres.password the password is 32 random characters" || fail "postgres.password unset: '$p'"

exit "$failures"
