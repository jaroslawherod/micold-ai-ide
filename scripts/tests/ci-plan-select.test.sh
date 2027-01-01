#!/usr/bin/env bash
# Drives scripts/ci/ci-plan-select.sh (#2382): what the CI jobs take from the build plan, and that every
# doubt (no plan, a malformed one, `*`, a failed `cargo metadata`) selects everything.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-plan-select.sh"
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
e2e_none='{"full":false,"images":false,"kube":[],"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}'
e2e_some='{"full":false,"images":true,"kube":["core","auth2"],"breakage":false,"prod":false,"policy":false,"compose":false,"local":true,"browsers":["chromium"]}'
p_none="$(e2e_plan "$e2e_none")"; p_some="$(e2e_plan "$e2e_some")"; p_full="$(e2e_plan "${e2e_some/\"full\":false/\"full\":true}")"
for job in images kube-e2e kube-prod-e2e kube-policy compose-example; do
  expect "e2e-job $job: nothing selected" "" 1 "$p_none" "$stub" e2e-job "$job"
  expect "e2e-job $job: a full e2e plan" "" 0 "$p_full" "$stub" e2e-job "$job"
  expect "e2e-job $job: no plan" "" 0 "" "$stub" e2e-job "$job"
  expect "e2e-job $job: a plan without the e2e object" "" 0 "$one" "$stub" e2e-job "$job"
done
expect "e2e-job images: selected" "" 0 "$p_some" "$stub" e2e-job images
expect "e2e-job kube-e2e: selected" "" 0 "$p_some" "$stub" e2e-job kube-e2e
expect "e2e-job kube-prod-e2e: the local stack alone selects it" "" 0 "$p_some" "$stub" e2e-job kube-prod-e2e
expect "e2e-job kube-policy: not selected" "" 1 "$p_some" "$stub" e2e-job kube-policy
expect "e2e-shard kube-e2e core: selected" "" 0 "$p_some" "$stub" e2e-shard kube-e2e core
expect "e2e-shard kube-e2e provisioning: not selected" "" 1 "$p_some" "$stub" e2e-shard kube-e2e provisioning
expect "e2e-shard kube-e2e provisioning: no plan" "" 0 "" "$stub" e2e-shard kube-e2e provisioning
expect "e2e-shard kube-prod-e2e prod: not selected" "" 1 "$p_some" "$stub" e2e-shard kube-prod-e2e prod
expect "e2e-shard kube-prod-e2e local-a: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-a
expect "e2e-shard kube-prod-e2e local-b: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-b
# #2845: the kind matrices are the selected legs of scripts/ci/ci-kube-shards.json, every leg on a doubt.
# legs <job> [breakage]: what the select prints for every leg, `"matrix": "chart"` being 1 with the seeded breakages, else 0 (#2852).
legs() { jq -c --arg j "$1" --arg b "${2:-1}" '[.[$j][] | del(.about) | if .matrix == "chart" then .matrix = $b else . end]' "$ROOT/scripts/ci/ci-kube-shards.json"; }
for job in kube-e2e kube-prod-e2e; do
  expect "e2e-matrix $job: a full e2e plan is every leg" "$(legs "$job")" 0 "$p_full" "$stub" e2e-matrix "$job"
  expect "e2e-matrix $job: no plan is every leg" "$(legs "$job")" 0 "" "$stub" e2e-matrix "$job"
  expect "e2e-matrix $job: nothing selected is no leg" "[]" 0 "$p_none" "$stub" e2e-matrix "$job"
done
expect "e2e-matrix kube-e2e: the selected legs, with their settings" "$(legs kube-e2e 0 | jq -c '[.[] | select(.shard == "core" or .shard == "auth2")]')" 0 "$p_some" "$stub" e2e-matrix kube-e2e
core_matrix() { # <name> <plan> <want>: whether the core shard runs the seeded chart breakages
  cases=$((cases + 1))
  local got
  got="$(PLAN="$2" "$S" e2e-matrix kube-e2e | jq -r '.[] | select(.shard == "core") | .matrix')"
  if [ "$got" != "$3" ]; then echo "FAIL $1: want $3, got $got"; failures=$((failures + 1)); fi
}
core_matrix "the breakages stay out when the plan does not select them" "$p_some" 0
core_matrix "the breakages run when the plan selects them" "${p_some/\"breakage\":false/\"breakage\":true}" 1
core_matrix "the breakages run when the plan does not say" "${p_some/\"breakage\":false,/}" 1
core_matrix "the breakages run in the full set" "$p_full" 1
core_matrix "the breakages run without a plan" "" 1
expect "e2e-matrix kube-prod-e2e: the local stack alone" '[{"shard":"local-a"},{"shard":"local-b"},{"shard":"local-c"},{"shard":"local-d"}]' 0 "$p_some" "$stub" e2e-matrix kube-prod-e2e
expect "e2e-matrix: a job with no legs fails" "" 1 "$p_full" "$stub" e2e-matrix nosuch
expect "e2e-shard kube-prod-e2e local-c: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-c
expect "e2e-shard kube-prod-e2e local-d: selected" "" 0 "$p_some" "$stub" e2e-shard kube-prod-e2e local-d
expect "browsers: a pull request's plan" '["chromium"]' 0 "$p_some" "$stub" browsers
expect "browsers: a full e2e plan" '["chromium","firefox","webkit"]' 0 "$p_full" "$stub" browsers
expect "browsers: no plan" '["chromium","firefox","webkit"]' 0 "" "$stub" browsers
expect "browsers: a plan without the e2e object" '["chromium","firefox","webkit"]' 0 "$one" "$stub" browsers

# #2849: the draft fast lane. A draft with neither a full-ci nor a run-e2e label starts no kind, image or
# browser job; the same plan on the same commit, once the pull request is ready, selects them again.
lane() { # <name> <want-exit> <DRAFT> <FORCE_FULL_CI> <CI_PLAN_E2E_FULL>
  DRAFT="$3" FORCE_FULL_CI="$4" CI_PLAN_E2E_FULL="$5" expect "$1" "" "$2" "$p_full" "$stub" fast-lane
}
lane "fast-lane: a draft" 0 true false false
lane "fast-lane: a ready pull request" 1 false false false
lane "fast-lane: a push (no draft state)" 1 "" "" ""
lane "fast-lane: a draft with the full-ci label" 1 true true false
lane "fast-lane: a draft with the run-e2e label" 1 true false true
for job in images kube-e2e kube-prod-e2e kube-policy compose-example; do
  FAST_LANE=true expect "draft: e2e-job $job is not selected, even by a full plan" "" 1 "$p_full" "$stub" e2e-job "$job"
  FAST_LANE=true expect "draft: e2e-job $job is not selected without a plan" "" 1 "" "$stub" e2e-job "$job"
  FAST_LANE=false expect "draft then ready: e2e-job $job is selected again" "" 0 "$p_full" "$stub" e2e-job "$job"
done
FAST_LANE=true expect "draft: no kube-e2e leg" "[]" 0 "$p_full" "$stub" e2e-matrix kube-e2e
FAST_LANE=true expect "draft: no kube-prod-e2e leg" "[]" 0 "" "$stub" e2e-matrix kube-prod-e2e
FAST_LANE=true expect "draft: the cheap checks stay, Rust" "" 0 "$leaf" "$stub" rust-needed
FAST_LANE=true expect "draft: the cheap checks stay, web client" "" 0 "$jest" "$stub" client-needed
FAST_LANE=true expect "draft: the cheap checks stay, shell suites" "" 0 "$one" "$stub" shell-needed
cases=$((cases + 1))
if grep -q 'Draft fast lane' <<<"$(FAST_LANE=true PLAN="$p_full" "$S" summary)"; then echo "ok   summary names the draft lane"
else failures=$((failures + 1)); echo "FAIL summary names the draft lane"; fi

# The workflows wire the lane up: marking ready starts a run without a push, the gate of a draft is never `ci complete`,
# and the jobs the plan does not gate (browsers, the chart and orchestrator image) read the lane themselves.
CI="$ROOT/.github/workflows/ci.yml"
job_block() { awk -v j="  $2:" '$0==j {f=1; next} f && /^  [a-z0-9_-]+:$/ {exit} f' "$1"; }
wired() { # <name> <text> <fixed string>
  cases=$((cases + 1))
  if grep -qF -- "$3" <<<"$2"; then echo "ok   $1"; else failures=$((failures + 1)); echo "FAIL $1: no [$3]"; fi
}
for wf in ci; do
  wired "$wf.yml runs on ready_for_review" "$(grep -E '^    types:' "$ROOT/.github/workflows/$wf.yml")" "ready_for_review"
  wired "$wf.yml runs on labeled" "$(grep -E '^    types:' "$ROOT/.github/workflows/$wf.yml")" "labeled"
done
wired "a draft's gate is not ci complete" "$(job_block "$CI" ci-complete)" "name: \${{ github.event.pull_request.draft && 'draft checks' || 'ci complete' }}"
wired "classify reads the draft state" "$(job_block "$CI" classify)" 'DRAFT: ${{ github.event.pull_request.draft == true }}'
for job in client-e2e kube-chart; do
  wired "$job does not start on a draft" "$(job_block "$CI" "$job")" "needs.classify.outputs.fast_lane != 'true'"
done
# Every other kind and image job takes its condition from the selector above.
for job in e2e-images kube-e2e kube-prod-e2e kube-policy compose-example; do
  wired "$job is gated by run_e2e" "$(job_block "$CI" "$job")" "needs.classify.outputs.run_e2e == 'true'"
done

# #3131: the merge queue's runs report `ci complete` and are selected by the paths the group changes.
wired "ci.yml runs on merge_group" "$(cat "$CI")" "  merge_group:"
wired "classify takes the group's base" "$(job_block "$CI" classify)" 'BASE="${{ github.event.merge_group.base_sha }}"'
[ "$(job_block "$CI" classify | grep -c 'pull_request | push | merge_group)')" = 2 ] && two=2 || two=no
wired "the image and flow checks read a merge group's diff" "$two" "2"
wired "kube-chart is path-gated on a merge group" "$(job_block "$CI" kube-chart)" "github.event_name != 'merge_group'"
wired "a red cheap check cancels a merge group" "$(job_block "$CI" fail-fast)" "github.event_name == 'merge_group'"
wired "the assertion freeze diffs the group" "$(job_block "$CI" assertions)" 'github.event.merge_group.base_sha'

# #3472: a plan that runs some tests of a crate.
meta="$(mktemp -d)"
cat >"$meta/cargo" <<'STUB'
#!/usr/bin/env bash
echo '{"packages":[{"name":"a","targets":[{"kind":["lib"],"name":"a"},{"kind":["test"],"name":"main"}]},
 {"name":"b","targets":[{"kind":["test"],"name":"suite"}]},{"name":"c","targets":[]}]}'
STUB
chmod +x "$meta/cargo"
trap 'rm -rf "$stub" "$bad" "$meta"' EXIT
part() { mk "$1" '[]' '[]' false | jq -c --argjson t "$2" '.rust.tests = $t'; }
only="$(part '["b"]' '{"b":[{"target":"suite","modules":["queue","pods::hold"]}]}')"
mixed="$(part '["a","b"]' '{"b":[{"target":"suite","modules":null}]}')"
expect "nextest-args: narrowed crates build the chosen targets" "-p b --test suite" 0 "$only" "$meta" nextest-args
expect "nextest-args: whole crates keep lib, bins and every target" "-p a -p b --lib --bins --test main --test suite" 0 "$mixed" "$meta" nextest-args
expect "nextest-filter: the chosen modules" \
  "not (package(=b)) | (package(=b) & binary(=suite) & test(/^(queue|pods::hold)::/))" 0 "$only" "$meta" nextest-filter
expect "nextest-filter: a whole target" "not (package(=b)) | (package(=b) & binary(=suite))" 0 "$mixed" "$meta" nextest-filter
expect "nextest-args: no .rust.tests is cargo-args" "-p a -p b" 0 "$leaf" "$stub" nextest-args
expect "nextest-filter: no .rust.tests is no filter" "" 0 "$leaf" "$stub" nextest-filter
expect "nextest-args: failing cargo metadata is the workspace" "--workspace" 0 "$only" "$bad" nextest-args
expect "nextest-filter: and no filter" "" 0 "$only" "$bad" nextest-filter
for broken in '{"b":[]}' '{"b":[{"target":"x y","modules":null}]}' '{"b":[{"target":"suite","modules":[]}]}' '{"c":[{"target":"suite","modules":null}]}'; do
  expect "nextest-args: unusable $broken runs the crate whole" "-p b" 0 "$(part '["b"]' "$broken")" "$meta" nextest-args
  expect "nextest-filter: unusable $broken filters nothing" "" 0 "$(part '["b"]' "$broken")" "$meta" nextest-filter
done

out="$(PLAN="$leaf" "$S" summary)"
cases=$((cases + 1))
if grep -q 'micold' <<<"$out" || grep -q 'Skipped: Jest' <<<"$out"; then echo "ok   summary names the skips"
else failures=$((failures + 1)); echo "FAIL summary names the skips"; echo "$out"; fi
echo
if [ "$failures" -ne 0 ]; then echo "ci-plan-select: $failures of $cases case(s) failed"; exit 1; fi
echo "ci-plan-select: all $cases cases passed"
