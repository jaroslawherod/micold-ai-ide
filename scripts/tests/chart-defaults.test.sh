#!/usr/bin/env bash
# The default-values invariant of the micold chart (#1740, FR-010, FR-011, SC-006): helm template
# over ci/default.yaml equals scripts/tests/fixtures/chart-default.golden.yaml, taken before any
# #1740 template change, except for the `checksum/config` annotation
# and the chart's appVersion, which the golden copy writes as @APP_VERSION@. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

golden="$ROOT/scripts/tests/fixtures/chart-default.golden.yaml"
# A release bumps the chart's appVersion, so the golden copy names it @APP_VERSION@.
app_version="$(sed -n 's/^appVersion: *"\([^"]*\)".*/\1/p' "$ROOT/deploy/helm/micold/Chart.yaml")"

if render default --skip-tests -f "$CHART/ci/default.yaml"; then
  # The golden is `helm template micold ... --namespace micold` over the defaults, without the hooks of `helm test` (#3015).
  if diff <(grep -v 'checksum/config:' "$work/default.yaml") <(sed "s/@APP_VERSION@/$app_version/g" "$golden") >"$work/diff.txt"; then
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

# #1742 (T024): the orchestrator's [limits] table, rendered with the config (here via the signing key).
render lim --set-string orchestrator.signingKey.secret=sk
check "limits default: session_requests_per_second = 20" "$work/lim.yaml" '^ +session_requests_per_second = 20$'
check "limits default: session_request_burst = 100" "$work/lim.yaml" '^ +session_request_burst = 100$'
render limoff --set-string orchestrator.signingKey.secret=sk --set orchestrator.limits.sessionRequestsPerSecond=off
check "limits \"off\" renders as a TOML string" "$work/limoff.yaml" '^ +session_requests_per_second = "off"$'
render limonly --set orchestrator.limits.sessionRequestsPerSecond=off
check "a non-default limit alone renders the config" "$work/limonly.yaml" '^ +session_requests_per_second = "off"$'
render limburst --set orchestrator.limits.sessionRequestBurst=7
check "a non-default burst alone renders the config" "$work/limburst.yaml" '^ +session_request_burst = 7$'
check "limits default: upgrades_per_minute = 60" "$work/lim.yaml" '^ +upgrades_per_minute = 60$'
check "limits default: link_bytes_per_second = 32 MiB" "$work/lim.yaml" '^ +link_bytes_per_second = 33554432$'
render upoff --set orchestrator.limits.upgradesPerMinute=off
check "a non-default upgrade limit alone renders the config" "$work/upoff.yaml" '^ +upgrades_per_minute = "off"$'
render linkcap --set orchestrator.limits.linkBytesPerSecond=1000000
check "a non-default link cap alone renders the config" "$work/linkcap.yaml" '^ +link_bytes_per_second = 1000000$'
rejects "a zero upgrade limit is refused" upzero 'upgradesPerMinute' --set orchestrator.limits.upgradesPerMinute=0
rejects "a zero link cap is refused" linkzero 'linkBytesPerSecond' --set orchestrator.limits.linkBytesPerSecond=0
rejects "a zero rate is refused" limzero 'sessionRequestsPerSecond' --set orchestrator.limits.sessionRequestsPerSecond=0
rejects "a zero burst is refused" limburst0 'sessionRequestBurst' --set orchestrator.limits.sessionRequestBurst=0

# #2814: the [kanban] table: the board's default limits and rules.
check "kanban default: global_cap = 8" "$work/lim.yaml" '^ +global_cap = 8$'
check "kanban default: review_ship = 10" "$work/lim.yaml" '^ +review_ship = 10$'
check "kanban default: the label is a TOML string" "$work/lim.yaml" '^ +fast_path_label = "fast-path"$'
check "kanban default: no checks are not green" "$work/lim.yaml" '^ +no_checks_green = false$'
render kanplan --set orchestrator.kanban.limits.plan=1
check "a non-default phase limit alone renders the config" "$work/kanplan.yaml" '^ +plan = 1$'
rejects "a zero phase limit is refused" kanzero 'plan' --set orchestrator.kanban.limits.plan=0
rejects "an empty fast-path label is refused" kanlabel 'fastPathLabel' --set-string orchestrator.kanban.rules.fastPathLabel=

# #2838: the chart runs no fixed daemons; their values are gone and the schema refuses them.
rejects "daemons.mode is no longer a value" oldmode 'daemons' --set daemons.mode=sidecar
rejects "daemons.count is no longer a value" oldcount 'daemons' --set daemons.count=1
render nofixed --set daemons.image=example/daemon:1
refute "no daemon StatefulSet is rendered" "$work/nofixed.yaml" '^kind: StatefulSet$'
refute "no daemon container beside the orchestrator" "$work/nofixed.yaml" '^ +- name: (daemon|seed)-[0-9]$'

finish chart-defaults
