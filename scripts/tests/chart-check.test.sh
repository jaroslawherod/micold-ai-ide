#!/usr/bin/env bash
# Drives scripts/checks/chart-check.sh (#1981, FR-005, SC-004) over a chart broken two ways: a template
# helm cannot render, and a manifest Kubernetes would reject. Each must fail the check and name the
# values file it failed with. Skips with the reason without `helm` and `kubeconform` on PATH
# (scripts/dev/install-kube-tools.sh installs both); the `kube-chart` CI job runs it with them.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/chart-check.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# new_chart <dir> <deployment.yaml body>: a one-template chart with a ci/ values file.
new_chart() {
  mkdir -p "$1/templates" "$1/ci"
  printf 'apiVersion: v2\nname: fixture\nversion: 0.1.0\nappVersion: "1"\n' >"$1/Chart.yaml"
  printf 'replicas: 1\n' >"$1/values.yaml"
  printf '{}\n' >"$1/ci/default.yaml"
  printf 'replicas: 2\n' >"$1/ci/two.yaml"
  printf '%s\n' "$2" >"$1/templates/deployment.yaml"
}

deployment='apiVersion: apps/v1
kind: Deployment
metadata:
  name: fixture
spec:
  replicas: {{ .Values.replicas }}
  selector:
    matchLabels: {app: fixture}
  template:
    metadata:
      labels: {app: fixture}
    spec:
      containers:
        - name: c
          image: example.test/c:1'

# #2943: kubeconform fetches its schemas from the network. A failed download is retried; a rejected
# manifest is not. Stubbed tools, so these two cases run without helm and kubeconform installed.
mkdir -p "$work/stub"
printf '#!/bin/sh\nexit 0\n' >"$work/stub/helm"
cat >"$work/stub/kubeconform" <<'STUB'
#!/bin/sh
echo call >>"$STUB_CALLS"
[ "$(wc -l <"$STUB_CALLS")" -le "$STUB_FAILS" ] || exit 0
echo "$STUB_MESSAGE"
exit 1
STUB
chmod +x "$work/stub/helm" "$work/stub/kubeconform"
new_chart "$work/stubbed" "$deployment"
rm "$work/stubbed/ci/two.yaml"
# stubbed <fails> <message>: the check's output and status with a kubeconform that fails <fails> times.
stubbed() {
  : >"$work/calls"
  STUB_CALLS="$work/calls" STUB_FAILS="$1" STUB_MESSAGE="$2" PATH="$work/stub:$PATH" \
    CHART="$work/stubbed" CHART_CHECK_CONFORMANCE=0 CHART_CHECK_RETRY_SECONDS=0 "$SCRIPT" 2>&1
}
out="$(stubbed 1 'x failed validation: failed downloading schema at https://example.test/s.json')"
rc=$?
if [ "$rc" -eq 0 ] && [ "$(wc -l <"$work/calls")" -eq 2 ]; then ok "a failed schema download is retried"; else fail "a failed schema download is retried (exit $rc: $out)"; fi
out="$(stubbed 9 'x is invalid: replicas: got string, want integer')"
rc=$?
if [ "$rc" -ne 0 ] && [ "$(wc -l <"$work/calls")" -eq 1 ]; then ok "a rejected manifest is not retried"; else fail "a rejected manifest is not retried (exit $rc: $out)"; fi

# The rest needs the real tools.
for tool in helm kubeconform; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "chart-check.test: SKIP: $tool is not on PATH (scripts/dev/install-kube-tools.sh installs it); $cases stubbed case(s) ran, $failures failed"
    exit "$((failures > 0))"
  fi
done

# A good chart passes (conformance is the real chart's, so it is switched off here).
new_chart "$work/good" "$deployment"
out="$(CHART="$work/good" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -eq 0 ]; then ok "a valid chart passes"; else fail "a valid chart passes (exit $rc: $out)"; fi

# #2944: the schemas are vendored, so no download is needed: every proxy points at a closed port and
# the check still passes (a fetch from raw.githubusercontent.com would fail here).
out="$(HTTPS_PROXY=http://127.0.0.1:1 HTTP_PROXY=http://127.0.0.1:1 CHART="$work/good" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -eq 0 ]; then ok "a valid chart passes with no network"; else fail "a valid chart passes with no network (exit $rc: $out)"; fi

# No ci/default.yaml: the defaults would go unchecked, so the check refuses.
new_chart "$work/nodefault" "$deployment"
rm "$work/nodefault/ci/default.yaml"
out="$(CHART="$work/nodefault" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && grep -q 'ci/default.yaml' <<<"$out"; then ok "a chart without ci/default.yaml is refused"; else fail "a chart without ci/default.yaml is refused (exit $rc: $out)"; fi

# A template error: helm lint fails.
new_chart "$work/syntax" "${deployment/\{\{ .Values.replicas \}\}/\{\{ .Values.replicas }"
out="$(CHART="$work/syntax" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && grep -q 'helm lint' <<<"$out"; then ok "a template error fails at helm lint"; else fail "a template error fails at helm lint (exit $rc: $out)"; fi

# A schema error only for ci/two.yaml: replicas rendered as a string there.
new_chart "$work/schema" "${deployment/\{\{ .Values.replicas \}\}/\{\{ if eq (int .Values.replicas) 2 \}\}\"two\"\{\{ else \}\}1\{\{ end \}\}}"
out="$(CHART="$work/schema" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && grep -q 'kubeconform' <<<"$out" && grep -q 'ci/two.yaml' <<<"$out"; then
  ok "an invalid manifest fails at kubeconform, naming the values file"
else
  fail "an invalid manifest fails at kubeconform, naming the values file (exit $rc: $out)"
fi

# #2309 FR-011: state is never an emptyDir except where persistence is off. A fixture whose `data`
# volume is a claim when `persist` is true and an emptyDir otherwise (`persist_when`), beside
# scratch emptyDirs.
volumes_chart() {
  new_chart "$1" "$deployment
      volumes:
        - name: run
          emptyDir: {}
        - name: tmp
          emptyDir: {}
        - name: data
          {{- if $2 }}
          persistentVolumeClaim:
            claimName: fixture-data
          {{- else }}
          emptyDir: {}
          {{- end }}"
  printf 'persist: true\n' >>"$1/values.yaml"
  rm -f "$1/ci/two.yaml"
}

# Scratch emptyDirs, the data on a claim, and the no-persistence render holding it in an emptyDir
# (the documented exception): passes.
volumes_chart "$work/claim" .Values.persist
printf 'persist: false\n' >"$work/claim/ci/no-persistence.yaml"
out="$(CHART="$work/claim" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -eq 0 ]; then ok "scratch emptyDirs and a claim pass, and the no-persistence render may use an emptyDir"; else fail "scratch emptyDirs and a claim pass (exit $rc: $out)"; fi

# The data volume an emptyDir in a render that is not the no-persistence one: refused, naming it.
volumes_chart "$work/lost" false
out="$(CHART="$work/lost" CHART_CHECK_CONFORMANCE=0 "$SCRIPT" 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && grep -q "volume 'data' is an emptyDir" <<<"$out"; then
  ok "a state volume that is an emptyDir is refused, naming it"
else
  fail "a state volume that is an emptyDir is refused, naming it (exit $rc: $out)"
fi

echo
if [ "$failures" -ne 0 ]; then
  echo "chart-check: $failures of $cases case(s) failed"
  exit 1
fi
echo "chart-check: all $cases cases passed"
