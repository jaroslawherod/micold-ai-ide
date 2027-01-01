#!/usr/bin/env bash
# #3195: a reader that leaves at its first match (`grep -q`, `head -n1`) breaks the writer's pipe, and pipefail then
# reads "no match" or a failure. The checks that did are run here over lists longer than a pipe holds, and a scan keeps
# the form out of the end-to-end and CI scripts.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
failures=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
check() { # <name> <command>...
  local name="$1"; shift
  if "$@"; then printf 'ok    %s\n' "$name"; else printf 'FAIL  %s\n' "$name"; failures=$((failures + 1)); fi
}
# Far more than the 64 KiB a pipe buffers, so a writer whose reader left always dies of it.
long() { seq -f "$1" 1 20000; }
mkdir -p "$work/bin"

# kind_step: a step declared full, listed first, is left out of a pull request shard.
{ echo 'full|x.sh|A1'; long 'full|x.sh|B%g'; } >"$work/checks.txt"
step_skipped() { ! (. "$ROOT/scripts/lib/kind-checks.sh"; KIND_CHECKS="$work/checks.txt" MICOLD_E2E_SET=pr kind_step x.sh A1); }
check "kind_step finds a step declared before many others" step_skipped

# The local suite's cluster checks, taken from the script: it cannot be sourced.
printf '#!/usr/bin/env bash\necho micold-local\nseq -f other-%%g 1 20000\n' >"$work/bin/kind"
chmod +x "$work/bin/kind"
helpers="$(grep -E '^cluster_(there|gone)\(\)' "$ROOT/scripts/e2e/e2e-kind-local.sh")"
cluster() { # <helper> <cluster>
  (PATH="$work/bin:$PATH"; CLUSTER="$2"; eval "$helpers"; "$1")
}
not() { ! "$@"; }
check "a cluster listed before many others is there" cluster cluster_there micold-local
check "a cluster listed before many others is not gone" not cluster cluster_gone micold-local
check "a cluster not listed is gone" cluster cluster_gone absent
printf '#!/usr/bin/env bash\nexit 1\n' >"$work/bin/kind"
check "a cluster is not gone when kind cannot list" not cluster cluster_gone micold-local

# The release gate: a success of a job, listed before many other runs of it, is green.
jobs="$("$ROOT/scripts/ci/release-e2e-gate.sh" jobs)"
while IFS= read -r job; do
  printf '%s\tsuccess\n' "$job"
  yes "$job"$'\tfailure' | head -n 10000
done <<<"$jobs" >"$work/jobs.tsv"
printf '#!/usr/bin/env bash\ncase "$*" in *"/jobs?"*) cat %q ;; *) echo 1 ;; esac\n' "$work/jobs.tsv" >"$work/bin/gh"
chmod +x "$work/bin/gh"
gate_green() { PATH="$work/bin:$PATH" REPO=o/r SHA=abc REF=main "$ROOT/scripts/ci/release-e2e-gate.sh" >/dev/null 2>&1; }
check "the release gate finds a success listed before many other runs" gate_green

# The plan selector: a name that is no suite file, before many that are, selects every suite.
plan="$(long 's%g.test.sh' | jq -Rnc '{full: false, rust: {crates: []}, client: {jest: [], e2e: []}, shell: (["../x"] + [inputs])}')"
printf '%s' "$plan" >"$work/plan.json"
# The plan is over the size of one environment variable, so a shell that does not export it sets it (CI exports PLAN).
all_suites() {
  local out
  out="$(bash -c 'unset PLAN; PLAN="$(cat "$1")"; set -- shell-suites; . "$0"' "$ROOT/scripts/ci/ci-plan-select.sh" "$work/plan.json")"
  grep -qx 'scripts/tests/early-exit-pipes.test.sh' <<<"$out"
}
check "a doubtful suite name listed before many others selects every suite" all_suites

# The scan. Lines that run inside a container, with no pipefail there, are exempt.
scan() {
  local f
  for f in "$ROOT"/scripts/{e2e,lib,ci,checks}/*.sh; do
    awk -v f="${f#"$ROOT/"}" '
      /^[[:space:]]*#/ { next }
      { line = line $0 }
      /(^|[^|])\|[[:space:]]*\\?$/ { sub(/\\$/, "", line); next }
      { if (line ~ /(^|[^|])\|[[:space:]]*(grep[[:space:]]+(-[A-Za-z]+[[:space:]]+)*(-[A-Za-z]*[qm][A-Za-z0-9]*|--quiet|--max-count)|head[[:space:]]+(-n[[:space:]]*|-)1([^0-9]|$)|awk[^|]*[^A-Za-z_]exit[^A-Za-z_])/ &&
            line !~ /find \/ |sh -c .containerd config dump|in_orchestrator /) print f ":" FNR ": " line
        line = "" }' "$f"
  done
}
found="$(scan)"
[ -z "$found" ] || printf '%s\n' "$found" >&2
check "no end-to-end or CI script pipes into a reader that leaves early" [ -z "$found" ]

# The test suites and autopilot scripts (#3452) are held to more: no pipe at all into `grep -q`/`-m`/`-l`, `head` or
# an `awk` that exits, so that no line has to be judged. Give grep the output as `< <(cmd)`; for the first lines use
# `sed -n 1p` or `sed -n 1,5p`, which read all of their input.
leaves='(^|[^|])\|&?[[:space:]]*(grep[[:space:]]+(-[A-Za-z0-9]+[[:space:]]+([0-9]+[[:space:]]+)?)*(-[A-Za-z0-9]*[qml][A-Za-z0-9]*|--quiet|--max-count|--files-with)|head([^A-Za-z0-9_-]|$)|awk[^|]*[^A-Za-z_]exit([^A-Za-z_]|$))'
piped() { # <file>...
  local f
  for f in "$@"; do
    LEAVES="$leaves" awk -v f="${f#"$ROOT/"}" '
      /^[[:space:]]*#/ { next }
      { line = line $0 }
      /(^|[^|])\|&?[[:space:]]*\\?$/ { sub(/\\$/, "", line); next }
      { if (line ~ ENVIRON["LEAVES"]) print f ":" FNR ": " line
        line = "" }' "$f"
  done
}
# The samples are assembled so that this file holds none of the forms.
p='|'
for reader in 'grep -q x' 'grep -Fxq x' 'grep -A3 -i -q x' 'grep -m1 x' 'grep -m 1 x' 'grep --quiet x' 'grep -l x' \
  'head' 'head -1' 'head -n 5' 'head -c 300' "awk '{ exit }'"; do
  printf 'cmd %s %s\n' "$p" "$reader" >"$work/sample.sh"
  check "the scan refuses a pipe into $reader" [ -n "$(piped "$work/sample.sh")" ]
done
printf 'cmd %s\n  grep -q x\n' "$p" >"$work/sample.sh"
check "the scan refuses a pipe continued on the next line" [ -n "$(piped "$work/sample.sh")" ]
printf 'grep -q x < <(cmd)\ncmd %s grep x\ncmd %s sed -n 1p\ntrue %s%s grep -q x f\n' "$p" "$p" "$p" "$p" >"$work/sample.sh"
check "the scan accepts readers that take all of their input" [ -z "$(piped "$work/sample.sh")" ]

mapfile -t suites < <(git -C "$ROOT" ls-files -- 'scripts/tests/*.sh' 'scripts/autopilot/*.sh' ':!scripts/tests/early-exit-pipes.test.sh')
found="$(piped "${suites[@]/#/$ROOT/}")"
[ -z "$found" ] || printf '%s\n' "$found" >&2
check "no test or autopilot script pipes into a reader that leaves early" [ -z "$found" ]

[ "$failures" -eq 0 ] || { echo "$failures failed" >&2; exit 1; }
