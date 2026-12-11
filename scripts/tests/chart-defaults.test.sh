#!/usr/bin/env bash
# The default-values invariant of the micold chart (#1740, FR-010, FR-011, SC-006): helm template
# over ci/default.yaml equals scripts/tests/fixtures/chart-default.golden.yaml, taken before any
# #1740 template change, except for the `checksum/config` annotation. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

golden="$ROOT/scripts/tests/fixtures/chart-default.golden.yaml"

if render default -f "$CHART/ci/default.yaml"; then
  # The golden is `helm template micold ... --namespace micold` over the defaults.
  if diff <(grep -v 'checksum/config:' "$work/default.yaml") "$golden" >"$work/diff.txt"; then
    ok "defaults render as the golden copy, apart from checksum/config"
  else
    fail "defaults differ from the golden copy: $(head -5 "$work/diff.txt" | tr '\n' '|')"
  fi
else
  fail "default values render ($(cat "$work/default.err"))"
fi

# FR-010: the annotation follows the ConfigMap, so a config change restarts the pod.
cfg='[auth.providers.github]
client_id = "x"'
render cfg-a --set-string orchestrator.auth.config="$cfg"
render cfg-b --set-string orchestrator.auth.config="${cfg}1"
a="$(sed -n 's/^ *checksum\/config: //p' "$work/cfg-a.yaml")"
b="$(sed -n 's/^ *checksum\/config: //p' "$work/cfg-b.yaml")"
if [ -n "$a" ] && [ -n "$b" ] && [ "$a" != "$b" ]; then
  ok "checksum/config is set and changes with the ConfigMap"
else
  fail "checksum/config is set and changes with the ConfigMap (a='$a' b='$b')"
fi

# FR-011: the grace period and extra pod annotations come from values.
render grace --set orchestrator.terminationGracePeriodSeconds=90 \
  --set-string orchestrator.podAnnotations.reloader\\.example/auto=true
check "terminationGracePeriodSeconds renders from values" "$work/grace.yaml" \
  '^ +terminationGracePeriodSeconds: 90$'
check "orchestrator.podAnnotations render on the pod" "$work/grace.yaml" \
  'reloader\.example/auto: "true"'
rejects "a grace period above 600 is refused" grace601 'terminationGracePeriodSeconds' \
  --set orchestrator.terminationGracePeriodSeconds=601

# #1742 (T013): the pod asks to be scraped on the ops port, and only when the ops listener is on.
render scrape --set ops.port=9191
check "the scrape annotation renders with ops on" "$work/scrape.yaml" 'prometheus\.io/scrape: "true"'
check "the scrape port is the ops port" "$work/scrape.yaml" 'prometheus\.io/port: "9191"'
check "the scrape path is /metrics" "$work/scrape.yaml" 'prometheus\.io/path: /metrics'
render optout --set-string 'orchestrator.podAnnotations.prometheus\.io/scrape=false'
check "podAnnotations override the scrape annotation" "$work/optout.yaml" 'prometheus\.io/scrape: "false"'
refute "the built-in scrape annotation is not repeated" "$work/optout.yaml" 'prometheus\.io/scrape: "true"'
render noops --set ops.enabled=false
refute "no scrape annotation without the ops listener" "$work/noops.yaml" 'prometheus\.io/'

finish chart-defaults
