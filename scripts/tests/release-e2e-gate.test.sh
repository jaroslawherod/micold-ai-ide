#!/usr/bin/env bash
# Drives scripts/ci/release-e2e-gate.sh (#2475) against a stand-in `gh` serving canned jobs.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
SCRIPT="$PWD/scripts/ci/release-e2e-gate.sh"
failures=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
echo "gh $*" >>"$GH_LOG"
case "$*" in
  *"/runs?head_sha="*) cat "$GH_RUNS" ;;
  *"/jobs?"*) cat "$GH_JOBS" ;;
  "workflow run"*) : ;;
esac
STANDIN
chmod +x "$work/bin/gh"

mapfile -t required < <("$SCRIPT" jobs)
jobs_file() { # <conclusion of the job> [the job, default the first]: the others are green
  local n
  for n in "${required[@]}" 'unrelated job'; do
    if [ "$n" = "${2:-${required[0]}}" ]; then printf '%s\t%s\n' "$n" "$1"; else printf '%s\tsuccess\n' "$n"; fi
  done
}
run() { # <name> <want exit> <want dispatch yes|no> ; jobs on stdin via $work/jobs
  local name="$1" want="$2" dispatch="$3" got=0
  : >"$work/log"
  echo 7 >"$work/runs"
  REPO=o/r SHA=abc REF=v1 E2E_WAIT_MINUTES=0 E2E_POLL_SECONDS=0 PATH="$work/bin:$PATH" \
    GH_LOG="$work/log" GH_RUNS="$work/runs" GH_JOBS="$work/jobs" "$SCRIPT" >"$work/out" 2>&1 || got=$?
  local did=no
  grep -q '^gh workflow run ci.yml' "$work/log" && did=yes
  if [ "$got" = "$want" ] && [ "$did" = "$dispatch" ]; then printf 'ok    %s\n' "$name"
  else printf 'FAIL  %s: exit %s (want %s), dispatched %s (want %s)\n' "$name" "$got" "$want" "$did" "$dispatch"; cat "$work/out"; failures=$((failures + 1)); fi
}

jobs_file success >"$work/jobs"; run "all green" 0 no
jobs_file failure >"$work/jobs"; run "a red shard blocks, no dispatch" 1 no
jobs_file skipped >"$work/jobs"; run "a skipped shard dispatches, then times out" 1 yes
jobs_file pending >"$work/jobs"; run "pending waits and times out" 1 no
: >"$work/jobs"; run "no e2e jobs dispatches" 1 yes
# #2850: every job of the full set is required, by the name it has in ci.yml.
for n in "${required[@]}"; do
  jobs_file failure "$n" >"$work/jobs"; run "red '$n' blocks" 1 no
  jobs_file success | grep -vF "$n"$'\t' >"$work/jobs"; run "missing '$n' is not green" 1 yes
done
if problems="$(printf '%s\n' "${required[@]}" | python3 -I -c '
import json, re, sys
required = sys.stdin.read().splitlines()
ci = open(".github/workflows/ci.yml").read()
shards = json.load(open("scripts/ci/ci-kube-shards.json"))
want = []
for job, block in re.findall(r"^  ([\w-]+):\n((?:    .*\n|\n|  #.*\n)+)", ci.split("\njobs:\n", 1)[1], re.M):
    # The full set: every job that runs the images built once, and the web client.
    if job == "ci-complete" or not (job == "client-e2e" or re.search(r"^    needs: \[.*e2e-images", block, re.M)):
        continue
    name = re.search(r"^    name: (.*)$", block, re.M).group(1)
    values = [leg["shard"] for leg in shards.get(job, [])] or (["chromium", "firefox", "webkit"] if job == "client-e2e" else [])
    if "${{" in name:
        want += [re.sub(r"\$\{\{ matrix\.\w+ \}\}", v, name) for v in values]
    else:
        want += ["%s (%s)" % (name, v) for v in values] or [name]
for n in sorted(set(want) ^ set(required)):
    print(("ci.yml has %s, the gate does not require it" if n in want else "the gate requires %s, ci.yml has no such job") % n)
sys.exit(1 if set(want) != set(required) or len(want) < 15 else 0)
')"; then printf 'ok    the gate requires exactly the e2e jobs of ci.yml\n'
else printf 'FAIL  the gate and ci.yml differ:\n%s\n' "$problems"; failures=$((failures + 1)); fi
mkdir -p "$work/scripts/ci"; cp "$SCRIPT" "$work/scripts/ci/"
for bad in '{' '{"kube-e2e":[],"kube-prod-e2e":[{"shard":"prod"}]}'; do
  echo "$bad" >"$work/scripts/ci/ci-kube-shards.json"
  if "$work/scripts/ci/release-e2e-gate.sh" jobs >/dev/null 2>&1; then printf 'FAIL  a shard list that names no shard (%s) passed\n' "$bad"; failures=$((failures + 1))
  else printf 'ok    a shard list that names no shard blocks: %s\n' "$bad"; fi
done
[ "$failures" -eq 0 ] && echo "release-e2e-gate: all cases passed" || { echo "release-e2e-gate: $failures failed"; exit 1; }
