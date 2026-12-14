#!/usr/bin/env bash
# What the chart gives a daemon pod (#2492, FR-014): renders the chart in pod mode and prints the
# daemon container's data directory and environment, one `KEY=value` line each:
#
#   DATA_DIR=/var/lib/micold-daemon
#   ENV_HOME=/var/lib/micold-daemon/home
#   ENV_MICOLD_LOG_STDERR=1
#
# The daemon crate's FR-014 proof test reads this instead of retyping the values. `CHART_RENDERED=<file>`
# reads an already rendered manifest (the script's own test). Exit 3: no helm on PATH.

set -euo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CHART="${CHART:-$ROOT/deploy/helm/micold}"

rendered="${CHART_RENDERED:-}"
if [ -z "$rendered" ]; then
  helm version >/dev/null 2>&1 || { echo "chart-daemon-env: helm is not on PATH or not usable" >&2; exit 3; }
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  rendered="$work/rendered.yaml"
  helm template micold "$CHART" --namespace micold \
    --set daemons.mode=pod --set daemons.count=1 --set link.enabled=true --set link.tls.secret=lt \
    --set orchestrator.ca.secret=ca --set orchestrator.enroll.enabled=true \
    --set daemons.image=example/daemon:1 --set daemons.enroll.tokenSecret=tok \
    --set daemons.enroll.caSha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef \
    >"$rendered"
fi

# The StatefulSet's `daemon` container: its `--config <dir>/daemon.toml` and its env list.
awk '
  function unq(s) { gsub(/^"|"$/, "", s); return s }
  /^kind: StatefulSet$/ { sts = 1 }
  /^---/ { sts = 0; main = 0; inenv = 0 }
  sts && /^      containers:/ { main = 1 }
  main && /^          command: \[/ {
    n = split($0, parts, "\"")
    for (i = 1; i <= n; i++) if (parts[i] == "--config") { dir = parts[i + 2]; sub(/\/daemon\.toml$/, "", dir); print "DATA_DIR=" dir }
  }
  main && /^          env:/ { inenv = 1; next }
  main && inenv && /^            - name: / { name = unq(substr($0, 21)); next }
  main && inenv && /^              value: / { print "ENV_" name "=" unq(substr($0, 22)); next }
  main && inenv && /^          [a-z]/ { inenv = 0 }
' "$rendered"
