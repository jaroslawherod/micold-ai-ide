# Shared by the chart render tests (chart-secrets, chart-exposure, chart-defaults; #1740 M2):
# source it after setting ROOT. Provides ok/fail/check/refute/render and the skip without helm.
# MICOLD_CHART_REQUIRED=1 (the `kube-chart` CI job) turns the skip into a failure.

CHART="${CHART:-$ROOT/deploy/helm/micold}"

if ! command -v helm >/dev/null 2>&1; then
  if [ "${MICOLD_CHART_REQUIRED:-}" = 1 ]; then
    echo "$(basename "$0"): helm is not on PATH and MICOLD_CHART_REQUIRED=1" >&2
    exit 1
  fi
  echo "$(basename "$0"): SKIP: helm is not on PATH (scripts/dev/install-kube-tools.sh installs it)"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
cases=0

ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

# render <name> [helm template args...]: into $work/<name>.yaml, stderr into $work/<name>.err.
render() {
  local name="$1"
  shift
  helm template micold "$CHART" --namespace micold "$@" >"$work/$name.yaml" 2>"$work/$name.err"
}

# check <description> <file> <grep -E pattern>: some line matches.
check() {
  if grep -qE -- "$3" "$2"; then ok "$1"; else fail "$1 (no line matching /$3/ in $(basename "$2"))"; fi
}

# refute <description> <file> <grep -E pattern>: no line matches.
refute() {
  if grep -qE -- "$3" "$2"; then fail "$1 (a line matches /$3/ in $(basename "$2"))"; else ok "$1"; fi
}

# rejects <description> <name> <grep -E pattern on stderr> [helm template args...]: the render
# fails and its message matches (the message names the missing value).
rejects() {
  local desc="$1" name="$2" pattern="$3"
  shift 3
  if render "$name" "$@"; then
    fail "$desc (rendered, but must be refused)"
  else
    check "$desc" "$work/$name.err" "$pattern"
  fi
}

# finish <script name>: the exit status and summary line.
finish() {
  echo
  if [ "$failures" -ne 0 ]; then
    echo "$1: $failures of $cases check(s) failed"
    exit 1
  fi
  echo "$1: all $cases checks passed"
}
