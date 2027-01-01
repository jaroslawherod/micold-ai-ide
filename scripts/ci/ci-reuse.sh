#!/usr/bin/env bash
# Skips a CI job whose inputs have passed before (#3206). `classify` runs it, so a skipped job never
# starts a runner. See docs/development/ci-pipeline.md, "Reusing a green result".
#
#   PLAN=<plan> EVENT=<event> ... scripts/ci/ci-reuse.sh   (writes GITHUB_OUTPUT lines to stdout)
#
#   keys         {"<job>": "<job>-<sha256>"}: each job (and matrix leg) uploads `ok-<key>` when it passes
#                (.github/actions/record-green). <job> is the ci.yml job id, plus the browser or shard.
#   reused       " <job id> <job id> " : the jobs ci.yml skips and `ci complete` accepts as skipped.
#   reused_runs  {"<job>": "<run url>"}: the run each reused result comes from.
#   browsers, kube_matrix, prod_matrix   the matrices without the reused legs, when a leg was reused.
#
# A key is a hash of the job's inputs: every tracked file of HEAD except those that cannot change the
# job's result (`included`), what the plan selects for the job, and, for `test`, `client`, `shell`
# and `kube-chart` on a pull request, the diff of those files against the base (diff coverage, no-new-images and
# chart-local.test.sh read it). A push also takes a pull request's pass whose diff was the pushed commit's
# against its parent.
#
# A result is reused only on a pull request, a merge group or a push to main without a full-CI label,
# whose change leaves .github/ and scripts/ci/ alone, and only from a ci.yml run of this repository that concluded
# `success` on its first attempt within the last 3 days. A doubt runs the job: on any error this
# prints nothing about reuse and still exits 0.
#
# Environment: PLAN, EVENT, BASE, REPO, REPO_ID, RUN_ID, DOCS_ONLY, FORCE_FULL_CI, CI_PLAN_E2E_FULL,
# FAST_LANE, CLIENT, KUBE_PATHS, PLAN_RUST, PLAN_CLIENT, PLAN_SHELL, RUN_E2E, E2E_KUBE, E2E_PROD,
# E2E_POLICY, E2E_COMPOSE, BROWSERS, KUBE_MATRIX, PROD_MATRIX, IMAGE_COLD, FLOW_IMAGES.
# REUSE_NOW (epoch seconds) replaces the clock. Needs `gh` with GH_TOKEN and `actions: read`.
# Tested by scripts/tests/ci-reuse.test.sh.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MAX_AGE_DAYS=3

doubt() { echo "reuse: every job runs ($1)" >&2; exit 0; }
sel() { "$here/ci-plan-select.sh" "$@"; }

work="$(mktemp -d)" || doubt "no temporary directory"
trap 'rm -rf "$work"' EXIT
command -v jq >/dev/null 2>&1 || doubt "jq missing"
root="$(git rev-parse --show-toplevel 2>/dev/null)" || doubt "not inside a git repository"
cd "$root" || doubt "cannot enter the repository root"

# --- the inputs ---------------------------------------------------------------------------------

# lines <file of NUL-terminated records> <out>: one record per line; a record with a newline or a tab
# in a path cannot be told apart, so it is a doubt.
lines() {
  [ "$(tr -cd '\n' <"$1" | wc -c)" -eq 0 ] || return 1
  tr '\0' '\n' <"$1" >"$2"
}

git ls-tree -rz --full-tree HEAD >"$work/tree.z" 2>/dev/null || doubt "cannot list the tree"
lines "$work/tree.z" "$work/tree" || doubt "a path with a newline"
[ -s "$work/tree" ] || doubt "empty tree"
cut -f2- "$work/tree" >"$work/paths"

# diff_lines <base> <out>: the diff of HEAD against <base> as "path<TAB>modes and blobs" lines.
diff_lines() {
  git diff --raw --no-renames --abbrev=40 -z "$1...HEAD" >"$work/diff.z" 2>/dev/null \
    && lines "$work/diff.z" "$work/diff.lines" \
    && paste - - <"$work/diff.lines" | awk -F'\t' '{ print $2 "\t" $1 }' >"$2"
}
# The diff a pull request's keys hash. A push has none, so it also hashes its commit's diff against
# the parent, to find the pass of the pull request that diffed the same (#3476).
diff_of="none"
: >"$work/diff"
: >"$work/diff.parent"
if [ "${EVENT:-}" = pull_request ]; then
  diff_of="pull_request"
  diff_lines "${BASE:-}" "$work/diff" || doubt "cannot read the diff"
  [ -s "$work/diff" ] || doubt "empty diff"
elif [ "${EVENT:-}" = push ]; then
  # No parent, or it cannot be read: only this second look-up is lost.
  diff_lines 'HEAD^' "$work/diff.parent" || : >"$work/diff.parent"
fi
cut -f1 "$work/diff" "$work/diff.parent" >>"$work/paths"

sort -u "$work/paths" | tr '\n' '\0' \
  | git check-attr --stdin -z micold-docs micold-rust micold-client >"$work/attrs.z" 2>/dev/null \
  || doubt "cannot read the path attributes"
lines "$work/attrs.z" "$work/attrs.lines" || doubt "a path with a newline"
paste - - - <"$work/attrs.lines" >"$work/attrs"

# included <class> <file> <path field>: the lines whose path is an input of that class of job. Only a
# path that .gitattributes (or, for the browsers, this function) says cannot change the result is left
# out; a path nobody declared stays in.
#   all      everything (shell suites read any file)
#   rust     without documentation and the web client, unless also micold-rust
#   browser  without documentation that is not micold-rust, and without crates/ (the mock export reads
#            no crate; scripts/tests/ci-reuse.test.sh holds the client to that)
#   other    without documentation that is neither micold-rust nor micold-client
included() {
  awk -F'\t' -v class="$1" -v field="$3" '
    NR == FNR { if ($3 == "set") has[$1, $2] = 1; next }
    {
      if (field == 2) { p = $0; sub(/^[^\t]*\t/, "", p) } else p = $1
      docs = (p, "micold-docs") in has; rust = (p, "micold-rust") in has; client = (p, "micold-client") in has
      drop = 0
      if (class == "rust") drop = !rust && (docs || client)
      else if (class == "browser") drop = (docs && !rust && !client) || p ~ /^crates\//
      else if (class == "other") drop = docs && !rust && !client
      if (!drop) print
    }' "$work/attrs" "$2"
}
for class in all rust browser other; do
  { included "$class" "$work/tree" 2 >"$work/inputs.$class" \
    && { echo "diff $diff_of"; included "$class" "$work/diff" 1; } >"$work/changes.$class"; } || doubt "cannot list the inputs"
  if [ -s "$work/diff.parent" ]; then
    { echo "diff pull_request"; included "$class" "$work/diff.parent" 1; } >"$work/parent.$class" || doubt "cannot list the inputs"
  fi
  sha256sum <"$work/inputs.$class" | cut -d' ' -f1 >"$work/hash.$class"
done

# --- the jobs -----------------------------------------------------------------------------------

keys='{}'
declare -A key_of=() pr_key_of=()
# hash_of <name> <class> <selection> [<diff file>]: prints the key.
hash_of() {
  local h
  h="$({ printf 'v1\n%s\n%s\n%s\n' "$1" "$3" "$(cat "$work/hash.$2")"; [ -z "${4:-}" ] || cat "$4"; } | sha256sum | cut -d' ' -f1)"
  [ "${#h}" -eq 64 ] && echo "$1-$h"
}
# key <name> <class> <selection> [diff]: `diff` for a job with a step that reads the pull request's diff.
# On a push such a job has a second key, looked up and never recorded: the pull request's.
key() {
  local changes=""
  [ "${4:-}" != diff ] || changes="$work/changes.$2"
  key_of[$1]="$(hash_of "$1" "$2" "$3" "$changes")" || doubt "cannot hash"
  if [ "${4:-}" = diff ] && [ -e "$work/parent.$2" ]; then
    pr_key_of[$1]="$(hash_of "$1" "$2" "$3" "$work/parent.$2")" || doubt "cannot hash"
  fi
  keys="$(jq -c --arg n "$1" --arg k "${key_of[$1]}" '.[$n] = $k' <<<"$keys")" || doubt "cannot list the keys"
}

cargo="$(sel cargo-args)" || doubt "no crate selection"
jest="$(sel jest-args)" || doubt "no Jest selection"
specs="$(sel e2e-specs)" || doubt "no spec selection"
suites="$(sel shell-suites)" || doubt "no suite list"
key lint rust "$cargo"
# #3472: a run of some tests records no key a run of all of them would take for its own.
key test rust "$cargo $(sel nextest-args) $(sel nextest-filter)" diff
key test-extras rust "$cargo"
key shell all "$suites" diff # a suite compares the chart with origin/main (chart-local.test.sh)
key client other "$jest" diff
for b in chromium firefox webkit; do key "client-e2e-$b" browser "$specs"; done
key kube-chart other "${RUN_E2E:-} ${IMAGE_COLD:-} ${FLOW_IMAGES:-}" diff # it runs chart-local.test.sh too
key e2e-images other "${FLOW_IMAGES:-}"
key kube-policy other ""
key compose-example other ""
for job in kube-e2e kube-prod-e2e; do
  matrix="$KUBE_MATRIX"; [ "$job" = kube-e2e ] || matrix="$PROD_MATRIX"
  while IFS= read -r leg; do
    [ -n "$leg" ] || continue
    key "$job-$(jq -r .shard <<<"$leg")" other "$leg"
  done < <(jq -c '.[]' <<<"${matrix:-[]}" 2>/dev/null)
done
# Every job records under its key, also where nothing is reused (main, the nightly, a label).
printf 'keys=%s\n' "$keys"

# --- what may be reused -------------------------------------------------------------------------

case "${EVENT:-}" in pull_request | merge_group | push) ;; *) doubt "a ${EVENT:-unknown} run reuses nothing" ;; esac
[ "${FORCE_FULL_CI:-}" != true ] || doubt "the full-ci label"
[ "${CI_PLAN_E2E_FULL:-}" != true ] || doubt "the run-e2e label"
[ "${DOCS_ONLY:-}" = false ] || doubt "documentation only, or not classified"
: "${REPO:?}" "${REPO_ID:?}" "${RUN_ID:?}"
# A change to the pipeline is judged by a real run.
git diff --quiet "${BASE:-}...HEAD" -- .github scripts/ci 2>/dev/null || doubt "the change touches the pipeline"

now="${REUSE_NOW:-$(date +%s)}"
cutoff="$(jq -rn --argjson t "$((now - MAX_AGE_DAYS * 86400))" '$t | todate')" || doubt "no clock"

reused_runs='{}'
declare -A url_of=() run_url=()
# passed <name>: exit 0 when a run this may rely on recorded one of the name's keys.
passed() {
  local k
  [ -n "${key_of[$1]:-}" ] || return 1
  for k in "${key_of[$1]}" ${pr_key_of[$1]:-}; do recorded "$1" "$k" && return 0; done
  return 1
}
# recorded <name> <key>
recorded() {
  local ids id url
  ids="$(gh api "repos/$REPO/actions/artifacts?name=ok-$2&per_page=30" 2>/dev/null \
    | jq -r --argjson repo "$REPO_ID" --argjson run "$RUN_ID" --arg name "ok-$2" --arg cutoff "$cutoff" '
      .artifacts[] | select(.name == $name and .expired == false and .created_at > $cutoff
        and .workflow_run.id != $run and .workflow_run.repository_id == $repo
        and .workflow_run.head_repository_id == $repo) | .workflow_run.id')" || return 1
  for id in $ids; do
    if [ -z "${run_url[$id]+set}" ]; then
      run_url[$id]="$(gh api "repos/$REPO/actions/runs/$id" 2>/dev/null \
        | jq -r --arg repo "$REPO" 'select(.status == "completed" and .conclusion == "success" and .run_attempt == 1
            and .path == ".github/workflows/ci.yml" and .head_repository.full_name == $repo) | .html_url')" || run_url[$id]=""
    fi
    url="${run_url[$id]}"
    [ -n "$url" ] || continue
    url_of[$1]="$url"
    return 0
  done
  return 1
}
reused=" "
take() { # <job id> <name>...
  local job="$1" n
  shift
  reused+="$job "
  for n in "$@"; do reused_runs="$(jq -c --arg n "$n" --arg u "${url_of[$n]}" '.[$n] = $u' <<<"$reused_runs")" || doubt "cannot list the runs"; done
}
# one <job id> <would it run?>...: a job without a matrix.
one() {
  local job="$1" c
  shift
  for c in "$@"; do [ "$c" = true ] || return 0; done
  if passed "$job"; then take "$job" "$job"; fi
}
full_fast="${FAST_LANE:-}"
slow=true; [ "$full_fast" != true ] || slow=false
client=false; { [ "${CLIENT:-}" != true ] && [ "${PLAN_CLIENT:-}" != true ]; } || client=true

one lint "${PLAN_RUST:-}"
one test "${PLAN_RUST:-}"
one test-extras "${PLAN_RUST:-}"
one shell "${PLAN_SHELL:-}"
one client "$client"
# A push runs the chart job whatever paths it changed.
chart=false; { [ "${KUBE_PATHS:-}" != true ] && [ "${EVENT:-}" != push ]; } || chart=true
one kube-chart "$slow" "$chart"

matrices=""
# The browsers: the passed ones leave the matrix; the job is skipped when none is left.
if $slow && $client; then
  left=() hit=()
  while IFS= read -r b; do
    [ -n "$b" ] || continue
    if passed "client-e2e-$b"; then hit+=("client-e2e-$b"); else left+=("$b"); fi
  done < <(jq -r '.[]' <<<"${BROWSERS:-[]}" 2>/dev/null)
  if [ "${#hit[@]}" -gt 0 ]; then
    matrices+="browsers=$(printf '%s\n' "${left[@]:-}" | sed '/^$/d' | jq -R . | jq -sc .)"$'\n'
    if [ "${#left[@]}" -eq 0 ]; then take client-e2e "${hit[@]}"; else
      for n in "${hit[@]}"; do reused_runs="$(jq -c --arg n "$n" --arg u "${url_of[$n]}" '.[$n] = $u' <<<"$reused_runs")" || doubt "cannot list the runs"; done
    fi
  fi
fi

# The kind jobs. `consumers_left` counts what still needs the images `e2e-images` builds.
consumers_left=0
legs() { # <job id> <matrix output> <matrix json> <selected?>
  [ "$4" = true ] || return 0
  local leg name left=() hit=()
  while IFS= read -r leg; do
    [ -n "$leg" ] || continue
    name="$1-$(jq -r .shard <<<"$leg")"
    if passed "$name"; then hit+=("$name"); else left+=("$leg"); fi
  done < <(jq -c '.[]' <<<"$3" 2>/dev/null)
  [ "${#left[@]}" -eq 0 ] && [ "${#hit[@]}" -gt 0 ] || consumers_left=$((consumers_left + 1))
  [ "${#hit[@]}" -gt 0 ] || return 0
  matrices+="$2=$(printf '%s\n' "${left[@]:-}" | sed '/^$/d' | jq -sc .)"$'\n'
  if [ "${#left[@]}" -eq 0 ]; then take "$1" "${hit[@]}"; else
    for name in "${hit[@]}"; do reused_runs="$(jq -c --arg n "$name" --arg u "${url_of[$name]}" '.[$n] = $u' <<<"$reused_runs")" || doubt "cannot list the runs"; done
  fi
}
single() { # <job id> <selected?>
  [ "$2" = true ] || return 0
  if passed "$1"; then take "$1" "$1"; else consumers_left=$((consumers_left + 1)); fi
}
if [ "${RUN_E2E:-}" = true ]; then
  legs kube-e2e kube_matrix "${KUBE_MATRIX:-[]}" "${E2E_KUBE:-}"
  legs kube-prod-e2e prod_matrix "${PROD_MATRIX:-[]}" "${E2E_PROD:-}"
  single kube-policy "${E2E_POLICY:-}"
  single compose-example "${E2E_COMPOSE:-}"
  # The images are built for the jobs that load them: skipped only when none of those runs.
  [ "$consumers_left" -ne 0 ] || one e2e-images true
fi

printf '%s' "$matrices"
printf 'reused=%s\n' "$reused"
printf 'reused_runs=%s\n' "$reused_runs"
