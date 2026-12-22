#!/usr/bin/env bash
# Drives scripts/ci-plan-select.sh (#2382): what the CI jobs take from the build plan, and that every
# doubt (no plan, a malformed one, `*`, a failed `cargo metadata`) selects everything.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci-plan-select.sh"
failures=0
cases=0

# A workspace of three crates, whatever the checkout has.
stub="$(mktemp -d)"
trap 'rm -rf "$stub"' EXIT
cat >"$stub/cargo" <<'STUB'
#!/usr/bin/env bash
echo '{"packages":[{"name":"a"},{"name":"b"},{"name":"c"}]}'
STUB
chmod +x "$stub/cargo"
bad="$(mktemp -d)"
printf '#!/usr/bin/env bash\nexit 101\n' >"$bad/cargo"; chmod +x "$bad/cargo"
trap 'rm -rf "$stub" "$bad"' EXIT

# expect <name> <want-output> <want-exit> <PLAN> <path-dir> <args...>
expect() {
  local name="$1" want="$2" wantrc="$3" plan="$4" dir="$5"; shift 5
  local out rc
  out="$(PATH="$dir:$PATH" PLAN="$plan" "$S" "$@" 2>/dev/null)"; rc=$?
  cases=$((cases + 1))
  if [ "$out" = "$want" ] && [ "$rc" -eq "$wantrc" ]; then printf 'ok   %s\n' "$name"
  else failures=$((failures + 1)); printf 'FAIL %s: want [%s] rc %s, got [%s] rc %s\n' "$name" "$want" "$wantrc" "$out" "$rc"; fi
}

mk() { # <crates-json> <jest-json> <e2e-json> <full>
  printf '{"rust":{"crates":%s},"client":{"jest":%s,"e2e":%s},"shell":[],"reason":"r","full":%s}' "$1" "$2" "$3" "$4"
}
leaf="$(mk '["a","b"]' '[]' '[]' false)"
all="$(mk '["a","b","c"]' '[]' '[]' false)"
star="$(mk '["*"]' '["*"]' '["*"]' false)"
none="$(mk '[]' '[]' '[]' false)"
jest="$(mk '[]' '["apps/client/src/x.ts","apps/client/src/y.ts"]' '[]' false)"
specs="$(mk '[]' '["apps/client/src/x.ts"]' '["apps/client/e2e/a.spec.ts","apps/client/e2e/b.spec.ts"]' false)"
full="$(mk '["a"]' '[]' '[]' true)"

expect "a subset selects -p per crate" "-p a -p b" 0 "$leaf" "$stub" cargo-args
expect "every crate is the workspace" "--workspace" 0 "$all" "$stub" cargo-args
expect "a * is the workspace" "--workspace" 0 "$star" "$stub" cargo-args
expect "a full plan is the workspace" "--workspace" 0 "$full" "$stub" cargo-args
expect "no crates, a running job is the workspace" "--workspace" 0 "$none" "$stub" cargo-args
expect "no plan is the workspace" "--workspace" 0 "" "$stub" cargo-args
expect "garbage is the workspace" "--workspace" 0 "not json" "$stub" cargo-args
expect "a malformed plan is the workspace" "--workspace" 0 '{"full":false}' "$stub" cargo-args
expect "failing cargo metadata is the workspace" "--workspace" 0 "$leaf" "$bad" cargo-args
expect "has-crate: selected" "" 0 "$leaf" "$stub" has-crate a
expect "has-crate: not selected" "" 1 "$leaf" "$stub" has-crate c
expect "has-crate: workspace" "" 0 "$all" "$stub" has-crate c
expect "has-crate: no plan" "" 0 "" "$stub" has-crate c
expect "rust-needed: crates" "" 0 "$leaf" "$stub" rust-needed
expect "rust-needed: none" "" 1 "$none" "$stub" rust-needed
expect "rust-needed: full" "" 0 "$(mk '[]' '[]' '[]' true)" "$stub" rust-needed
expect "rust-needed: no plan" "" 0 "" "$stub" rust-needed
expect "client-needed: jest files" "" 0 "$jest" "$stub" client-needed
expect "client-needed: none" "" 1 "$leaf" "$stub" client-needed
expect "client-needed: garbage" "" 0 "x" "$stub" client-needed
expect "jest: related tests" "--findRelatedTests apps/client/src/x.ts apps/client/src/y.ts" 0 "$jest" "$stub" jest-args
expect "jest: * is the whole suite" "" 0 "$star" "$stub" jest-args
expect "jest: nothing listed is the whole suite" "" 0 "$leaf" "$stub" jest-args
expect "jest: full is the whole suite" "" 0 "$(mk '[]' '["a.ts"]' '[]' true)" "$stub" jest-args
expect "jest: no plan is the whole suite" "" 0 "" "$stub" jest-args
expect "e2e: listed specs" "$(printf 'apps/client/e2e/a.spec.ts\napps/client/e2e/b.spec.ts')" 0 "$specs" "$stub" e2e-specs
expect "e2e: none" "" 0 "$jest" "$stub" e2e-specs
expect "e2e: * is every spec" "*" 0 "$star" "$stub" e2e-specs
expect "e2e: no plan is every spec" "*" 0 "" "$stub" e2e-specs
expect "e2e: full is every spec" "*" 0 "$(mk '[]' '[]' '["a"]' true)" "$stub" e2e-specs
# Sharding (#2382 M4b): the test job's partition count and matrix; every doubt is one unsharded job.
sharded='{"rust":{"crates":["*"],"shards":4},"client":{"jest":[],"e2e":[]},"shell":[],"reason":"r","full":true}'
expect "shards: the plan's count" "4" 0 "$sharded" "$stub" shards
expect "shards: no count is one" "1" 0 "$leaf" "$stub" shards
expect "shards: zero is one" "1" 0 "$(sed 's/"shards":4/"shards":0/' <<<"$sharded")" "$stub" shards
expect "shards: a string is one" "1" 0 "$(sed 's/"shards":4/"shards":"4"/' <<<"$sharded")" "$stub" shards
expect "shards: no plan is one" "1" 0 "" "$stub" shards
expect "shards: garbage is one" "1" 0 "x" "$stub" shards
expect "shard-matrix: one leg per shard" "[1,2,3,4]" 0 "$sharded" "$stub" shard-matrix
expect "shard-matrix: no plan is one leg" "[1]" 0 "" "$stub" shard-matrix
expect "an unknown command fails" "" 2 "$leaf" "$stub" nonsense

# #2463: the `shell suites` job runs the plan's suites; every doubt runs every suite.
all_suites="$(cd "$ROOT" && ls -1 scripts/tests/*.test.sh)"
one='{"full":false,"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":["ci-plan.test.sh"]}'
none='{"full":false,"rust":{"crates":["a"]},"client":{"jest":[],"e2e":[]},"shell":[]}'
odd='{"full":false,"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":["../x.sh"]}'
expect "shell-suites: the plan's suites" "scripts/tests/ci-plan.test.sh" 0 "$one" "$stub" shell-suites
expect "shell-suites: no plan is every suite" "$all_suites" 0 "" "$stub" shell-suites
expect "shell-suites: a full plan is every suite" "$all_suites" 0 "${one/\"full\":false/\"full\":true}" "$stub" shell-suites
expect "shell-suites: an odd name is every suite" "$all_suites" 0 "$odd" "$stub" shell-suites
expect "shell-suites: a non-string entry is every suite" "$all_suites" 0 "${odd/\"..\/x.sh\"/1}" "$stub" shell-suites
expect "shell-needed: a suite" "" 0 "$one" "$stub" shell-needed
expect "shell-needed: no suite" "" 1 "$none" "$stub" shell-needed
expect "shell-needed: no plan" "" 0 "" "$stub" shell-needed

# #2826: the e2e jobs, their matrix legs and the browsers come from the plan's `e2e` object; a doubt is a yes.
e2e_plan() { # <e2e-json>
  printf '{"full":false,"rust":{"crates":[]},"client":{"jest":[],"e2e":[]},"shell":[],"e2e":%s}' "$1"
}
e2e_none='{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"sandbox":false,"browsers":["chromium"]}'
e2e_some='{"full":false,"images":true,"kube":["auth","auth2"],"prod":false,"policy":false,"compose":false,"local":true,"sandbox":false,"browsers":["chromium"]}'
p_none="$(e2e_plan "$e2e_none")"; p_some="$(e2e_plan "$e2e_some")"; p_full="$(e2e_plan "${e2e_some/\"full\":false/\"full\":true}")"
for job in images kube-e2e kube-prod-e2e kube-policy compose-example sandbox; do
  expect "e2e-job $job: nothing selected" "" 1 "$p_none" "$stub" e2e-job "$job"
  expect "e2e-job $job: a full e2e plan" "" 0 "$p_full" "$stub" e2e-job "$job"
  expect "e2e-job $job: no plan" "" 0 "" "$stub" e2e-job "$job"
  expect "e2e-job $job: a plan without the e2e object" "" 0 "$one" "$stub" e2e-job "$job"
done
expect "e2e-job images: selected" "" 0 "$p_some" "$stub" e2e-job images
expect "e2e-job kube-e2e: selected" "" 0 "$p_some" "$stub" e2e-job kube-e2e
expect "e2e-job kube-prod-e2e: the local stack alone selects it" "" 0 "$p_some" "$stub" e2e-job kube-prod-e2e
expect "e2e-job kube-policy: not selected" "" 1 "$p_some" "$stub" e2e-job kube-policy
expect "e2e-job sandbox: not selected" "" 1 "$p_some" "$stub" e2e-job sandbox
expect "e2e-shard kube-e2e auth: selected" "" 0 "$p_some" "$stub" e2e-shard kube-e2e auth
expect "e2e-shard kube-e2e base: not selected" "" 1 "$p_some" "$stub" e2e-shard kube-e2e base
expect "e2e-shard kube-e2e base: no plan" "" 0 "" "$stub" e2e-shard kube-e2e base
expect "e2e-shard kube-prod-e2e prod: not selected" "" 1 "$p_some" "$stub" e2e-shard kube-prod-e2e prod
expect "e2e-shard kube-prod-e2e local-a: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-a
expect "e2e-shard kube-prod-e2e local-b: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-b
expect "e2e-shard kube-prod-e2e local-c: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-c
expect "e2e-shard kube-prod-e2e local-d: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-d
expect "browsers: a pull request's plan" '["chromium"]' 0 "$p_some" "$stub" browsers
expect "browsers: a full e2e plan" '["chromium","firefox","webkit"]' 0 "$p_full" "$stub" browsers
expect "browsers: no plan" '["chromium","firefox","webkit"]' 0 "" "$stub" browsers
expect "browsers: a plan without the e2e object" '["chromium","firefox","webkit"]' 0 "$one" "$stub" browsers

out="$(PLAN="$leaf" "$S" summary)"
cases=$((cases + 1))
if grep -q 'micold' <<<"$out" || grep -q 'Skipped: Jest' <<<"$out"; then echo "ok   summary names the skips"
else failures=$((failures + 1)); echo "FAIL summary names the skips"; echo "$out"; fi
out="$(PLAN="$sharded" "$S" summary)"
cases=$((cases + 1))
if grep -q '4 shards' <<<"$out"; then echo "ok   summary names the shards"
else failures=$((failures + 1)); echo "FAIL summary names the shards"; echo "$out"; fi

echo
if [ "$failures" -ne 0 ]; then echo "ci-plan-select: $failures of $cases case(s) failed"; exit 1; fi
echo "ci-plan-select: all $cases cases passed"
