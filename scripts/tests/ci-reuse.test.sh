#!/usr/bin/env bash
# Drives scripts/ci/ci-reuse.sh (#3206): a key changes with every input of its job, and a result is
# reused only from a green first-attempt run of this repository's ci.yml. Every doubt runs the job.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/ci-reuse.sh"
failures=0
cases=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

pass() { cases=$((cases + 1)); echo "ok   $1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); echo "FAIL $1"; [ -z "${2:-}" ] || echo "     $2"; }
check() { if eval "$2"; then pass "$1"; else fail "$1" "${3:-$out}"; fi; }

# --- a stub `gh`: artifacts and runs come from files ------------------------------------------------
mkdir -p "$work/bin" "$work/api"
cat >"$work/bin/gh" <<'EOF'
#!/usr/bin/env bash
[ ! -e "$API/down" ] || exit 1
case "$2" in
  repos/o/r/actions/artifacts\?name=*) name="${2#*name=}"; cat "$API/art-${name%%&*}" 2>/dev/null || echo '{"artifacts":[]}' ;;
  repos/o/r/actions/runs/*) cat "$API/run-${2##*/}" ;;
  *) exit 1 ;;
esac
EOF
chmod +x "$work/bin/gh"

# --- a repository -----------------------------------------------------------------------------------
repo="$work/repo"
mkdir -p "$repo"
cd "$repo" || exit 1
git init -q -b main .
git config user.email t@example.invalid
git config user.name t
cp "$ROOT/.gitattributes" .
put() { mkdir -p "$(dirname "$1")"; echo "${2:-x}" >>"$1"; }
for f in crates/a/src/lib.rs apps/client/src/a.ts scripts/x.sh docs/a.md specs/a/spec.md docs/user-guide/a.md unknown/file; do put "$f"; done
git add -A && git commit -qm base
git branch base
put crates/a/src/lib.rs change && git commit -qam change

plan='{"rust":{"crates":["*"]},"client":{"jest":["*"],"e2e":["*"]},"shell":[],"full":false,"e2e":{"full":false}}'
kube='[{"shard":"core","set":"pr"},{"shard":"auth2"}]'
prod='[{"shard":"prod"}]'

# reuse [VAR=VAL]...: the script's output in $out.
reuse() {
  out="$(env PATH="$work/bin:$PATH" API="$work/api" PLAN="$plan" EVENT=pull_request BASE=base REPO=o/r REPO_ID=7 RUN_ID=100 \
    DOCS_ONLY=false FORCE_FULL_CI=false CI_PLAN_E2E_FULL=false FAST_LANE=false CLIENT=true KUBE_PATHS=true PLAN_RUST=true PLAN_CLIENT=true \
    PLAN_SHELL=true RUN_E2E=true E2E_KUBE=true E2E_PROD=true E2E_POLICY=true E2E_COMPOSE=true BROWSERS='["chromium","firefox"]' \
    KUBE_MATRIX="$kube" PROD_MATRIX="$prod" IMAGE_COLD=false FLOW_IMAGES=false REUSE_NOW=1000000000 "$@" "$S" 2>"$work/err")"
  status=$?
}
val() { sed -n "s/^$1=//p" <<<"$out"; }
keyof() { val keys | jq -r --arg n "$1" '.[$n]'; }

# record <name> [artifact filter] [run filter]: a passed run of the name's current key.
record() {
  local k
  k="$(keyof "$1")"
  jq -n --arg n "ok-$k" '{artifacts:[{name:$n, expired:false, created_at:"2001-09-09T00:00:00Z",
    workflow_run:{id:5, repository_id:7, head_repository_id:7}}]}' | jq "${2:-.}" >"$work/api/art-ok-$k"
  jq -n '{status:"completed", conclusion:"success", run_attempt:1, path:".github/workflows/ci.yml",
    head_repository:{full_name:"o/r"}, html_url:"https://github.com/o/r/actions/runs/5"}' | jq "${3:-.}" >"$work/api/run-5"
}
forget() { rm -f "$work"/api/*; }

reuse
check "nothing recorded: nothing is reused" '[ "$status" = 0 ] && [ "$(val reused)" = " " ] && [ -z "$(val kube_matrix)" ]'
check "every job and leg has a key" '[ "$(val keys | jq length)" = 15 ]' "$(val keys)"
keys_before="$(val keys)"

record lint
reuse
check "a green run of the same inputs is reused" '[ "$(val reused)" = " lint " ] && [ "$(val reused_runs | jq -r .lint)" = https://github.com/o/r/actions/runs/5 ]'

# What does not count.
doubts() { # <name> <artifact filter> <run filter> [VAR=VAL]...
  local name="$1" a="$2" r="$3"
  shift 3
  forget; reuse; record lint "$a" "$r"; reuse "$@"
  check "$name runs the job" '[ "$status" = 0 ] && ! grep -q "reused=.* lint " <<<"$out"'
}
doubts "a failed run" . '.conclusion = "failure"'
doubts "a cancelled run" . '.conclusion = "cancelled"'
doubts "a running run" . '.status = "in_progress" | .conclusion = null'
doubts "a second attempt (a flaky pass)" . '.run_attempt = 2'
doubts "another workflow" . '.path = ".github/workflows/other.yml"'
doubts "a fork's run" . '.head_repository.full_name = "x/r"'
doubts "a fork's artifact" '.artifacts[0].workflow_run.head_repository_id = 8' .
doubts "an expired artifact" '.artifacts[0].expired = true' .
doubts "an old result (over 3 days)" '.artifacts[0].created_at = "2001-09-05T00:00:00Z"' .
doubts "this run's own artifact" '.artifacts[0].workflow_run.id = 100' .
doubts "another artifact name" '.artifacts[0].name = "ok-other"' .
doubts "a garbled answer" '"nonsense"' .
doubts "the nightly" . . EVENT=schedule
doubts "a dispatch" . . EVENT=workflow_dispatch
doubts "the full-ci label" . . FORCE_FULL_CI=true
doubts "the run-e2e label" . . CI_PLAN_E2E_FULL=true
forget; reuse; record lint; touch "$work/api/down"; reuse
check "an API error runs the job" '[ "$status" = 0 ] && [ "$(val reused)" = " " ]'
forget; reuse; record lint; reuse EVENT=merge_group
check "a merge group reuses" '[ "$(val reused)" = " lint " ]'
forget; reuse EVENT=push; record lint; reuse EVENT=push
check "a push to main reuses" '[ "$(val reused)" = " lint " ]'
forget; reuse EVENT=push; record kube-chart; reuse EVENT=push KUBE_PATHS=false
check "a push reuses the chart job whatever paths it changed" '[ "$(val reused)" = " kube-chart " ]'
# A push has no pull request diff: it also looks for the pass of one whose diff was the pushed commit's (#3476).
for job in test shell client kube-chart; do
  forget; reuse; record "$job"; reuse EVENT=push
  check "a push takes a pull request's $job pass of the same tree and diff" \
    '[ "$status" = 0 ] && [ "$(val reused)" = " '"$job"' " ] && [ "$(val reused_runs | jq -r ".[\"'"$job"'\"]")" = https://github.com/o/r/actions/runs/5 ]'
done
git checkout -q -B probe main && put crates/a/src/lib.rs second && git commit -qam second
forget; reuse; record test; record shell; reuse EVENT=push
check "a push does not take a pass of the same tree with another diff" '[ "$(val reused)" = " " ]'
forget; reuse BASE=main; record test; reuse EVENT=push
check "a push of one commit takes the pass of that commit's diff" '[ "$(val reused)" = " test " ]'
forget; reuse BASE=main; record test; put crates/a/src/lib.rs third && git commit -qam third; reuse EVENT=push
check "a push does not take a pass of another tree" '[ "$(val reused)" = " " ]'
git checkout -q --orphan rootless && git commit -qm rootless
forget; reuse EVENT=push BASE=HEAD; record lint; reuse EVENT=push BASE=HEAD
check "a pushed commit without a parent still reuses" '[ "$status" = 0 ] && [ "$(val reused)" = " lint " ]'
git checkout -q main
forget; reuse EVENT=schedule
check "the nightly still records its keys" '[ "$(val keys | jq length)" = 15 ] && [ -z "$(val reused)" ]'

# A plan or selection change is another key.
forget
reuse PLAN="${plan/\"jest\":\[\"\*\"\]/\"jest\":[\"apps/client/src/a.ts\"]}"
check "another Jest selection changes the client key" '[ "$(keyof client)" != "$(jq -r .client <<<"$keys_before")" ] && [ "$(keyof lint)" = "$(jq -r .lint <<<"$keys_before")" ]'
reuse KUBE_MATRIX='[{"shard":"core","set":"full"}]'
check "another leg setting changes the leg key" '[ "$(keyof kube-e2e-core)" != "$(jq -r ".[\"kube-e2e-core\"]" <<<"$keys_before")" ]'

# Matrices and the images.
forget; reuse; record kube-e2e-core; reuse
check "a passed leg leaves the matrix" '[ "$(val kube_matrix | jq -c "[.[].shard]")" = "[\"auth2\"]" ] && [ "$(val reused)" = " " ]'
forget; reuse; record kube-e2e-core; record kube-e2e-auth2; reuse
check "every leg passed: the job is skipped" '[ "$(val kube_matrix)" = "[]" ] && [ "$(val reused)" = " kube-e2e " ]'
forget; reuse; record e2e-images; reuse
check "the images are built while a job still needs them" '! grep -q "reused=.* e2e-images " <<<"$out"'
forget; reuse
for n in kube-e2e-core kube-e2e-auth2 kube-prod-e2e-prod kube-policy compose-example e2e-images; do record "$n"; done
reuse
check "no job needs the images: they are skipped too" 'grep -q "reused=.* e2e-images " <<<"$out" && grep -q "reused=.* kube-prod-e2e " <<<"$out"'
forget; reuse; record client-e2e-chromium; reuse
check "a passed browser leaves the matrix" '[ "$(val browsers)" = "[\"firefox\"]" ] && [ "$(val reused)" = " " ]'
record client-e2e-firefox; reuse
check "every browser passed: the job is skipped" '[ "$(val browsers)" = "[]" ] && [ "$(val reused)" = " client-e2e " ]'
forget; reuse; record lint; reuse PLAN_RUST=false
check "a job the plan skips is not named as reused" '[ "$(val reused)" = " " ]'

# What changes which keys. changed <path>: the names whose key differs after a commit of <path>.
forget; reuse; before="$(val keys)"
changed() {
  git checkout -q -B probe main
  put "$1" probe
  git add -A && git commit -qm probe
  reuse
  jq -rn --argjson a "$before" --argjson b "$(val keys)" '[$a | to_entries[] | select(.value != $b[.key]) | .key] | join(" ")'
  git checkout -q main
}
has() { case " $names " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
for f in Cargo.lock crates/a/src/new.rs unknown/file .gitattributes docs/user-guide/a.md; do
  names="$(changed "$f")"
  check "$f changes the Rust, kind and shell keys" 'has lint && has test && has shell && has kube-e2e-core && has e2e-images' "$f: $names"
done
names="$(changed crates/a/src/lib.rs)"
check "crates/ does not change the browsers' keys" '! has client-e2e-chromium && has client && has test' "$names"
names="$(changed apps/client/src/a.ts)"
check "the web client does not change the Rust keys" '! has lint && ! has test && ! has test-extras && has client && has client-e2e-chromium' "$names"
names="$(changed docs/a.md)"
check "a documentation change keeps every key but the shell suites'" '[ "$names" = shell ]' "$names"
names="$(changed specs/a/spec.md)"
check "a spec change keeps every key but the shell suites'" '[ "$names" = shell ]' "$names"

# The diff is an input of `test` and `client`: the same tree against another base is another key.
git checkout -q main
reuse BASE=HEAD~0
check "an empty diff records nothing" '[ -z "$(val keys)" ]'
git branch -q base2 main && git checkout -q base2 && put crates/a/src/lib.rs other && git commit -qam other && git checkout -q main
reuse BASE=base; one="$(val keys)"
git checkout -q -B older base && put docs/a.md older && git commit -qam older && git checkout -q main
reuse BASE=older
check "documentation in the base changes no key" '[ "$(val keys)" = "$one" ]'

# A change to the pipeline is judged by a real run.
for f in scripts/ci/ci-reuse.sh .github/workflows/ci.yml; do
  git checkout -q -B probe main && put "$f" && git add -A && git commit -qm pipeline
  forget; reuse; record lint; reuse
  check "a change to $f reuses nothing" '[ "$(val reused)" = "" ]'
  git checkout -q main
done

cd "$ROOT" || exit 1

# The browsers leave crates/ out of their inputs: no file the mock export or a spec is made of reads it.
# Jest tests do (the `client` job keeps crates/). Allowed: a path glob in a spec's data and a vector file's description.
out="$(git grep -nwI crates -- apps/client packages scripts/ci/playwright-install.sh ':!apps/client/tests' \
  | grep -vE '^apps/client/e2e/project-flow\.spec\.ts:.*crates/\*\*' \
  | grep -vE '^packages/protocol/tests/vectors/[^:]+\.json:[0-9]+:[[:space:]]*"description"' \
  | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|\*|/\*)')"
check "no web client build or browser spec reads crates/" '[ -z "$out" ]'

# ci.yml: every job with a key records it last and skips when reused.
CI="$ROOT/.github/workflows/ci.yml"
job_block() { awk -v j="  $1:" '$0==j {f=1; next} f && /^  [a-z0-9_-]+:$/ {exit} f' "$CI"; }
for job in lint shell client client-e2e test test-extras kube-chart e2e-images kube-e2e kube-prod-e2e kube-policy compose-example; do
  out="$(job_block "$job")"
  check "$job skips when reused" 'grep -qF "!contains(needs.classify.outputs.reused, '"'"' $job '"'"')" <<<"$out"'
  # The record step is the last one, so that a job that fails anywhere records nothing.
  out="$(grep -E '^      - ' <<<"$out" | tail -n1)"
  check "$job records its pass last" 'grep -qF "./.github/actions/record-green" <<<"$out"'
done

echo
if [ "$failures" -ne 0 ]; then echo "ci-reuse: $failures of $cases case(s) failed"; exit 1; fi
echo "ci-reuse: all $cases cases passed"
