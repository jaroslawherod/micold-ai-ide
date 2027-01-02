#!/usr/bin/env bash
# The CI build plan (#2382): what a change needs built and tested, as one JSON document.
#
#   ci-plan.sh [<base-ref> [<head-ref>]]      (defaults: origin/main HEAD)
#
# Prints, on stdout:
#   {rust:{crates,run_lint,run_mutants}, client:{jest,e2e}, shell, kube,
#    e2e:{full,images,kube,breakage,prod,policy,compose,local,browsers}, docs_only, reason, full}
# and the reason for every decision on stderr. ci.yml's `classify` job runs it and exposes the JSON as
# its `plan` output; the jobs read it through scripts/ci/ci-plan-select.sh.
#
# Environment (all optional):
#   EVENT / GITHUB_EVENT_NAME   `pull_request`, `merge_group` (#3131) and `push` (to main, #2578) plan the range
#                               base...head; any other event (schedule, workflow_dispatch, release) is `full`. Unset means
#                               a local run, planned as a pull request. ci.yml passes a push the newest
#                               earlier commit with a run as <base> (scripts/ci/ci-main-base.sh), so the
#                               commits #2577 skipped are in the range; a missing base is `full`.
#   FORCE_FULL_CI               1|true|TRUE|yes forces `full` (the `ci:full` label), as in classify-change.sh.
#   CI_PLAN_METADATA            a `cargo metadata --no-deps` JSON file to use instead of running cargo
#                               (the test suite's fixture).
#   CI_PLAN_E2E_FULL            1|true|yes forces every e2e target (the `run-e2e` label).
#
# Safety, one rule: every doubt selects everything. Any error, an unreadable or empty diff, a path this
# script cannot place, or `cargo metadata` failing prints the full plan (`full: true`) and exits 0. The
# script never prints a plan that skips work because something went wrong.
#
# Placement reuses the declarations in .gitattributes (scripts/ci/classify-change.sh): `micold-docs`,
# `micold-rust`, `micold-client`, `micold-kube`, `micold-daemon-runtime`. This script adds only what an
# attribute cannot say: which crate a path belongs to (from `cargo metadata`), which crates depend on it,
# and which shell suite and client test a path maps to.
#
# Selection:
#   crates       changed workspace crates plus their reverse dependencies (path dependencies, dev included).
#                Whole workspace: any micold-rust path outside a crate (Cargo.lock, Cargo.toml, toolchain,
#                clippy.toml, .cargo/**, deploy/**, ...) or a build.rs in a crate.
#                A file under a crate's src/ also selects each crate that names it by `<crate dir>/src/...`, the file or a
#                directory above it (#3370): a test that reads another crate's sources by path, dependency or not.
#                A test that walks every crate says so with a `//! ci-reads: every crate` line: its crate runs with any
#                changed .rs file of a crate (#3370).
#                A file under a crate's tests/ or benches/ (#3205) selects that crate and the crates that name its
#                path, not the dependents: they do not compile it. A source that names it does bring its dependents.
#                A path the shell suites or some crate read (scripts/**, site/**, evals/**, .claude/**, docs/user-guide/**,
#                docs/admin-guide/**, packages/protocol/**) selects only the crates whose files name it or its file name
#                (#2463, #3205), by the same rule for a test and a source; named outside every crate: the workspace.
#                A comment line of a .rs file names nothing.
#                A `micold-docs` path counts by its full path alone (documentation_is_not_read.rs holds crates to that).
#                flow/** selects the two crates whose tests read it, micold-core and micold-orchestrator (#3060).
#   tests        #3472, only when narrowed: {"<crate>": [{target, modules|null}]} for a crate selected for its test files
#                alone (changed, reading a changed path, walking every crate); nextest runs those targets and modules
#                (scripts/ci/ci-test-select.py, which says what it follows). Lint, build and doctests stay per crate.
#   run_lint     crates is not empty.   run_mutants: a .rs file changed.
#   client.jest  changed files under apps/client/{src,app,tests}, for `jest --findRelatedTests`; "*" for
#                config, packages/** or the pnpm files. client.e2e: changed spec files only when nothing
#                else of the client changed, else "*". run_real_stack: any client change, or a path that
#                can change the daemon it drives.
#   shell        the suites in scripts/tests: the suite of a changed script or test; all of them for
#                shared helpers, site/**, .gitattributes, mise.toml, workflows, and any script with no suite;
#                with selected crates, the suites that name one of them (#2463). ci.yml's `shell suites`
#                job runs this list. flow/** and scripts/autopilot/** also run autopilot-moved.test.sh (#3062), which
#                ci.yml's `docs check` job runs on every change.
#   kube         the existing micold-kube attribute.
#   e2e          #2826: which e2e jobs the change needs. `full` (every target, all three browsers) for the nightly, a
#                dispatch, `CI_PLAN_E2E_FULL` (the `run-e2e` label) and every doubt; else the targets scripts/ci/ci-e2e-map.txt
#                names for the changed paths (kube-e2e shards, prod, policy, compose, local), in chromium alone on a pull
#                request and a merge group and in all three browsers, with the chart breakages, on a push to main (#3369).
#                A changed twin of a full-set check (scripts/ci/ci-kind-checks.txt) also selects the check's full-set shard (#2943).
#                A change to that list itself selects every kube-e2e shard, which is all it decides (#3205).
#                `breakage` (#2852) is no job: the `core` shard also runs the seeded chart breakages.
#   full         forced, an event that is neither a pull request, a merge group nor a push, a .github/workflows or .github/actions
#                change, a change to the scripts that make the plan, or any doubt.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
base="${1:-origin/main}"
head="${2:-HEAD}"
event="${EVENT:-${GITHUB_EVENT_NAME:-pull_request}}"

crates_json='["*"]'
# The kube-e2e shards, from the file ci.yml's matrix is made of (scripts/ci/ci-plan-select.sh e2e-matrix), so the plan and the
# matrix cannot differ (#2830), and the e2e plan of everything: the fallback of every failure path, and what main, the nightly
# and a dispatch run. `full` alone selects every leg, so an unreadable file still leaves nothing out.
KUBE_SHARDS="$(jq -r '."kube-e2e"[].shard' "$here/ci-kube-shards.json" 2>/dev/null | tr '\n' ' ')"
kube_all="$(jq -c '[."kube-e2e"[].shard]' "$here/ci-kube-shards.json" 2>/dev/null)" || kube_all=""
E2E_ALL='{"full":true,"images":true,"kube":'"${kube_all:-[]}"',"breakage":true,"prod":true,"policy":true,"compose":true,"local":true,"browsers":["chromium","firefox","webkit"]}'
E2E_NONE='{"full":false,"images":false,"kube":[],"breakage":false,"prod":false,"policy":false,"compose":false,"local":false,"browsers":["chromium"]}'
suites_json='[]'
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# full_plan <reason>: everything on. The fallback of every failure path.
full_plan() {
  jq -n --argjson crates "$crates_json" --argjson shell "$suites_json" --arg reason "$1" '{
    rust: {crates: $crates, run_lint: true, run_mutants: true},
    client: {jest: ["*"], e2e: ["*"]},
    shell: $shell, kube: true, e2e: '"$E2E_ALL"', docs_only: false, reason: $reason, full: true}'
  echo "plan: full ($1)" >&2
  exit 0
}
fail() { full_plan "plan error: $1"; }

command -v jq >/dev/null 2>&1 || {
  # No jq: print the full plan by hand.
  printf '{"rust":{"crates":["*"],"run_lint":true,"run_mutants":true},"client":{"jest":["*"],"e2e":["*"]},"shell":[],"kube":true,"e2e":'"$E2E_ALL"',"docs_only":false,"reason":"plan error: jq missing","full":true}\n'
  exit 0
}

root="$(git rev-parse --show-toplevel 2>/dev/null)" || fail "not inside a git repository"
cd "$root" || fail "cannot enter the repository root"

# Every suite of the checkout, so the full plan lists them.
if [ -d scripts/tests ]; then
  suites_json="$(cd scripts/tests && ls -1 -- *.test.sh 2>/dev/null | jq -R . | jq -s .)" || suites_json='[]'
  [ -n "$suites_json" ] || suites_json='[]'
fi

# Workspace crates and their path dependencies, from cargo metadata (no compile).
if [ -n "${CI_PLAN_METADATA:-}" ]; then
  cp -- "$CI_PLAN_METADATA" "$work/metadata.json" 2>/dev/null || fail "cannot read $CI_PLAN_METADATA"
else
  cargo metadata --no-deps --format-version 1 >"$work/metadata.json" 2>"$work/metadata.err" \
    || fail "cargo metadata failed"
fi
jq -r '.workspace_root as $r | .packages[] |
  [.name, ((.manifest_path | sub("/Cargo.toml$"; "") | ltrimstr($r + "/"))),
   ([.dependencies[] | select(.path != null) | .name] | join(","))] | @tsv' \
  "$work/metadata.json" >"$work/crates.tsv" 2>/dev/null || fail "cargo metadata output unreadable"
[ -s "$work/crates.tsv" ] || fail "cargo metadata lists no crates"
crates_json="$(cut -f1 "$work/crates.tsv" | jq -R . | jq -s .)" || fail "cannot list crates"

case "${FORCE_FULL_CI:-}" in 1 | true | TRUE | yes) full_plan "forced by ci:full" ;; esac
case "$event" in pull_request | push | merge_group) ;; *) full_plan "$event runs everything" ;; esac

zero='0000000000000000000000000000000000000000'
{ [ -n "$base" ] && [ "$base" != "$zero" ] && git rev-parse --verify --quiet "$base^{commit}" >/dev/null; } \
  || full_plan "base ref unavailable"
git rev-parse --verify --quiet "$head^{commit}" >/dev/null || full_plan "head ref unavailable"
git merge-base "$base" "$head" >/dev/null 2>&1 || full_plan "no merge base"

git -c core.quotePath=false diff --no-renames --name-only -z "$base...$head" >"$work/changed" 2>/dev/null \
  || full_plan "could not read the diff"
[ -s "$work/changed" ] || full_plan "empty diff"
mapfile -d '' paths <"$work/changed"
[ "${#paths[@]}" -gt 0 ] || full_plan "empty diff"

# The attribute answers, one check-attr call: attrs["path|attribute"]=value.
git check-attr --stdin -z micold-docs micold-rust micold-client micold-kube micold-daemon-runtime \
  <"$work/changed" >"$work/attrs" 2>/dev/null || full_plan "could not read the path attributes"
declare -A attrs=()
while IFS= read -r -d '' p && IFS= read -r -d '' a && IFS= read -r -d '' v; do
  attrs["$p|$a"]="$v"
done <"$work/attrs"
is() { [ "${attrs["$1|$2"]:-}" = "set" ]; }

# Booleans the existing classifier already owns.
cls="$("$here/classify-change.sh" "$base" "$head" 2>/dev/null)" || full_plan "classify-change.sh failed"
cval() { printf '%s\n' "$cls" | sed -n "s/^$1=//p" | sed -n 1p; }
for k in docs_only kube_paths; do
  case "$(cval "$k")" in true | false) ;; *) full_plan "classify-change.sh gave no $k" ;; esac
done

if [ "$(cval docs_only)" = "true" ]; then
  jq -n --arg reason "documentation only" '{
    rust: {crates: [], run_lint: false, run_mutants: false},
    client: {jest: [], e2e: []},
    shell: [], kube: false, e2e: '"$E2E_NONE"', docs_only: true, reason: $reason, full: false}'
  echo "plan: documentation only" >&2
  exit 0
fi

# Crate ownership: the longest package directory that prefixes the path.
mapfile -t crate_rows <"$work/crates.tsv"
owner() { # <path> -> crate name, or nothing
  local best="" bestlen=-1 row name dir
  for row in "${crate_rows[@]}"; do
    IFS=$'\t' read -r name dir _ <<<"$row"
    [ -n "$dir" ] || continue
    case "$1" in "$dir"/*) [ "${#dir}" -gt "$bestlen" ] && { best="$name"; bestlen="${#dir}"; } ;; esac
  done
  printf '%s' "$best"
}

whole_rust=false
rust_src=false
client_any=false
client_all=false
jest_files=()
e2e_specs=()
e2e_other=false
shell_all=false
suite_list=()
changed_crates=()
notes=()
unknown=()
leaf_crates=()
kind_checks=false
rs_in_crate=false
declare -A test_only=() followed=() refs_to=() refs_own=() refs_src=() hits_of=()

add_suite() { suite_list+=("$1"); }
# dir_of <crate>: its directory.
dir_of() { local row name dir; for row in "${crate_rows[@]}"; do IFS=$'\t' read -r name dir _ <<<"$row"; [ "$name" != "$1" ] || printf '%s' "$dir"; done; }
# is_test <path> <crate dir>: a file of the crate that only its test and bench targets compile.
is_test() { case "$1" in "$2"/tests/* | "$2"/benches/*) return 0 ;; esac; return 1; }
# The greps below read crates/ of the head from a copy: `git grep <rev>` took half a second a call, and there is one or two
# per path (#3205). head_tree makes it once; call it outside `$( )` so that its failure ends the plan.
head_tree() {
  [ ! -d "$work/head/crates" ] || return 0
  mkdir -p "$work/head/crates" || full_plan "cannot copy crates/"
  ! git cat-file -e "$head:crates" 2>/dev/null \
    || git archive "$head" crates 2>/dev/null | tar -x -C "$work/head" 2>/dev/null || full_plan "cannot copy crates/"
  # A comment reads nothing (documentation_is_not_read.rs's rule), and mentions of test files are common in them.
  find "$work/head/crates" -name '*.rs' -exec sed -i -E '/^[[:space:]]*\/\//d' {} + || full_plan "cannot copy crates/"
}
# grep_head <grep args>: in that copy. Fails when the grep itself fails (no match is no failure).
grep_head() {
  (cd "$work/head" && grep -rI "$@")
  [ "$?" -le 1 ]
}
# reads <file under crates/>: the file takes part in the change. A test brings its crate (and who names it), a source its crate
# and the dependents (`built`), a file of no crate the workspace.
reads() {
  local c
  c="$(owner "$1")"
  if [ -z "$c" ]; then whole_rust=true; built=true; notes+=("$1 is in no crate")
  elif is_test "$1" "$(dir_of "$c")"; then
    # A test of a crate outside the daemon-runtime set (micold-e2e) is built into the kind jobs.
    [ "$(git check-attr micold-daemon-runtime -- "$1")" = "$1: micold-daemon-runtime: set" ] || built=true
    test_file "$1" "$c"
  else changed_crates+=("$c"); built=true
  fi
}
# test_file <path> <crate>: #3205. Its crate alone, plus every file that names it: another crate by `<crate dir>/tests/...`
# (`#[path]`, include_str!, a joined path), the crate's own sources by `../tests/...`. A name of a directory covers its files,
# a name of a .rs file its siblings too (nested modules).
test_file() {
  [ -z "${followed[$1]:-}" ] || return 0
  followed[$1]=1
  leaf_crates+=("$2")
  hits_of[$2]+="$1"$'\n'
  local dir base rel own hits="" line file ref
  head_tree
  dir="$(dir_of "$2")"
  base="${dir##*/}"
  rel="$base/${1#"$dir"/}"
  own="${1#"$dir"/}"
  # One grep per crate, however many of its test files changed.
  if [ -z "${refs_to[$2]+set}" ]; then
    refs_to[$2]="$(grep_head -oE -e "$base/(tests|benches)[A-Za-z0-9_./-]*" crates)" || full_plan "grep failed"
    if [ -d "$work/head/$dir/src" ]; then
      refs_own[$2]="$(grep_head -ohE -e '\.\./(tests|benches)/[A-Za-z0-9_./-]*' "$dir/src")" || full_plan "grep failed"
    fi
  fi
  hits="${refs_to[$2]}"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    file="${line%%:*}"; ref="${line##*:}"
    [[ "$file" != "$dir"/* ]] || continue
    while [[ "$ref" == *[./] ]]; do ref="${ref%?}"; done
    case "$ref" in *.rs) ref="${ref%/*}" ;; esac
    [[ "$rel" != "$ref"* ]] || reads "$file"
  done <<<"$hits"
  hits="${refs_own[$2]:-}"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    ref="${line##*../}"
    case "$ref" in *.rs) ref="${ref%/*}" ;; esac
    [[ "$own" != "$ref"* ]] || { changed_crates+=("$2"); built=true; }
  done <<<"$hits"
}
# src_readers <path> <crate>: #3370. The files of other crates that name the source, or a directory above it, by
# `<crate dir>/src/...` take part in the change too.
src_readers() {
  local dir base rel line file ref
  dir="$(dir_of "$2")"
  base="${dir##*/}"
  rel="$base/${1#"$dir"/}"
  case "$rel" in "$base"/src/*) ;; *) return 0 ;; esac
  head_tree
  if [ -z "${refs_src[$2]+set}" ]; then
    refs_src[$2]="$(grep_head -oE -e "$base/src[A-Za-z0-9_./-]*" crates)" || full_plan "grep failed"
  fi
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    file="${line%%:*}"; ref="${line##*:}"
    [[ "$file" != "$dir"/* ]] || continue
    while [[ "$ref" == *[./] ]]; do ref="${ref%?}"; done
    if [ "$rel" = "$ref" ] || [[ "$rel" == "$ref"/* ]]; then
      [ -n "${followed[$file]:-}" ] || notes+=("$file reads $1")
      reads "$file"
    fi
  done <<<"${refs_src[$2]}"
}
# crate_reads <path>: take in the files under crates/ that name the path or its file name (a doubt is a yes).
crate_reads() {
  # The full path counts anywhere under crates/. The bare file name (a join of segments) counts only in
  # Rust sources: a fixture or README that says "SKILL.md" reads nothing (#2570). Documentation counts by full
  # path alone (#3205): documentation_is_not_read.rs fails a source that reads it.
  local hits more="" file
  head_tree
  hits="$(grep_head -lF -e "$1" crates)" || full_plan "grep failed"
  if ! is "$1" micold-docs; then
    more="$(grep_head -lF --include='*.rs' -e "${1##*/}" crates)" || full_plan "grep failed"
  fi
  while IFS= read -r file; do
    [ -n "$file" ] || continue
    notes+=("$file names $1")
    reads "$file"
  done < <(printf '%s\n%s\n' "$hits" "$more" | sort -u)
}

for p in "${paths[@]}"; do
  case "$p" in *.rs) rust_src=true ;; esac
  placed=false

  # CI configuration: the plan cannot judge what a workflow change affects.
  case "$p" in .github/workflows/* | .github/actions/*) full_plan "CI configuration changed: $p" ;; esac
  # The scripts that decide what runs (#2578): a change to one is judged by nothing but a full run.
  case "$p" in
    scripts/ci/ci-plan.sh | scripts/ci/ci-plan-select.sh | scripts/ci/ci-main-base.sh | scripts/ci/classify-change.sh | scripts/ci/ci-complete-verdict.sh | scripts/ci/ci-kube-shards.json | scripts/ci/ci-reuse.sh | scripts/ci/ci-test-select.py)
      full_plan "CI plan changed: $p" ;;
    scripts/ci/ci-kind-checks.txt) kind_checks=true ;;
  esac

  if is "$p" micold-docs; then placed=true; fi

  c="$(owner "$p")"
  if [ -n "$c" ]; then
    placed=true
    case "$p" in *.rs) rs_in_crate=true ;; esac
    case "$(basename -- "$p")" in
      build.rs) whole_rust=true; notes+=("build script $p selects the whole workspace") ;;
      *)
        if is_test "$p" "$(dir_of "$c")"; then
          built=false
          test_file "$p" "$c"
          # The tests of micold-e2e are the kind suites: only a daemon-runtime crate's test floors nothing.
          if ! $built && is "$p" micold-daemon-runtime; then test_only[$p]=1; fi
        else changed_crates+=("$c"); src_readers "$p" "$c"; fi ;;
    esac
  elif is "$p" micold-rust; then
    placed=true
    case "$p" in
      # A deleted suite has nothing to run.
      scripts/tests/*.test.sh) if git cat-file -e "$head:$p" 2>/dev/null; then add_suite "$(basename -- "$p")"; fi ;;
      # ci/** is data for scripts/ci/ci-triage.sh (#2716): its suite, no crate and no other suite.
      ci/*) add_suite "ci-triage.test.sh" ;;
      # The flow framework (#3060): its own suites, and below the crates whose tests read it.
      # #3062: also what holds flow/ and the autopilot scripts together: nothing that moved has a second copy, and
      # both kinds of runs write one epic.
      flow/*) add_suite "flow.test.sh"; add_suite "flow-plugin-smoke.test.sh"
        add_suite "autopilot-moved.test.sh"; add_suite "autopilot-epic-both-ways.test.sh"; add_suite "flow-own.test.sh" ;;
      scripts/*.sh)
        s="$(basename -- "$p" .sh).test.sh"
        # A script another script mentions (calls, sources) can break that one's suite: all suites.
        users="$(grep -rlF -- "$(basename -- "$p")" scripts --include='*.sh' 2>/dev/null \
          | grep -vxF -e "$p" -e "scripts/tests/$s")"
        if [ -f "scripts/tests/$s" ] && [ -z "$users" ]; then add_suite "$s"; else shell_all=true; fi ;;
      *) shell_all=true ;;
    esac
    case "$p" in scripts/autopilot/*) add_suite "autopilot-moved.test.sh" ;; esac
    # #3195: the scan of this suite reads every script of these directories.
    case "$p" in scripts/e2e/*.sh | scripts/lib/*.sh | scripts/ci/*.sh | scripts/checks/*.sh) add_suite "early-exit-pipes.test.sh" ;; esac
    # A client path that the Rust side also owns (packages/protocol, package.json) is handled below.
    # #2463: a path the shell suites read builds no crate, unless a file under crates/ names it.
    case "$p" in
      apps/client/* | ci/*) ;;
      flow/*) changed_crates+=("micold-core" "micold-orchestrator") ;;
      scripts/* | site/* | evals/* | .claude/* | docs/user-guide/* | docs/admin-guide/* | packages/protocol/*) crate_reads "$p" ;;
      *) whole_rust=true ;;
    esac
  fi

  if is "$p" micold-client; then
    placed=true
    client_any=true
    case "$p" in
      apps/client/src/* | apps/client/app/* | apps/client/tests/*) jest_files+=("$p")
        case "$p" in *.test.ts | *.test.tsx) ;; *) e2e_other=true ;; esac ;;
      apps/client/e2e/*.spec.ts) e2e_specs+=("$p") ;;
      *) client_all=true ;;
    esac
  fi
  for a in micold-kube micold-daemon-runtime; do is "$p" "$a" && placed=true; done

  case "$p" in
    site/*) placed=true; shell_all=true ;;
    .gitattributes | mise.toml) placed=true; shell_all=true; whole_rust=true ;;
    .github/ISSUE_TEMPLATE/* | .github/dependabot.yml | .gitignore | .specify/* | evals/*) placed=true ;;
  esac

  $placed || unknown+=("$p")
done

if [ "${#unknown[@]}" -gt 0 ]; then
  { echo "paths the plan cannot place:"; printf '  %s\n' "${unknown[@]}"; } >&2
  full_plan "unknown path: ${unknown[0]}"
fi

# #3370: the tests that walk every crate. The line is a comment, so it is read from the head, not from head_tree's copy.
if $rs_in_crate; then
  hits="$(git grep -lE '^//! ci-reads: every crate' "$head" -- crates 2>/dev/null)"
  [ "$?" -le 1 ] || full_plan "git grep failed"
  while IFS= read -r h; do
    [ -n "$h" ] || continue
    c="$(owner "${h#*:}")"
    [ -z "$c" ] || { leaf_crates+=("$c"); hits_of[$c]+="${h#*:}"$'\n'; }
  done <<<"$hits"
fi

# Crates: the changed ones plus everything that depends on them, or the whole workspace.
tests_json='{}'
if $whole_rust; then
  sel_json="$crates_json"
  notes+=("whole workspace selected")
else
  changed_json="$(printf '%s\n' "${changed_crates[@]:-}" | sed '/^$/d' | jq -R . | jq -s 'unique')" \
    || fail "cannot list changed crates"
  leaf_json="$(printf '%s\n' "${leaf_crates[@]:-}" | sed '/^$/d' | jq -R . | jq -s 'unique')" || fail "cannot list test crates"
  sel_json="$(jq -R 'split("\t") | {name: .[0], deps: ((.[2] // "") | split(",") | map(select(. != "")))}' \
      <"$work/crates.tsv" | jq -s --argjson changed "$changed_json" --argjson leaf "$leaf_json" '
      . as $pk
      | def step: . as $s | ($s + [$pk[] | select(any(.deps[]; IN($s[]))) | .name]) | unique;
      ($changed | until(. == step; step)) + $leaf | unique')" || fail "cannot compute reverse dependencies"
  # #3472: a crate selected for its test files alone (neither changed nor a dependent of a change) may run only
  # the targets and modules that reach them (scripts/ci/ci-test-select.py). No answer is the whole crate.
  built_json="$(jq -R 'split("\t") | {name: .[0], deps: ((.[2] // "") | split(",") | map(select(. != "")))}' \
      <"$work/crates.tsv" | jq -s --argjson changed "$changed_json" '
      . as $pk
      | def step: . as $s | ($s + [$pk[] | select(any(.deps[]; IN($s[]))) | .name]) | unique;
      $changed | until(. == step; step)')" || fail "cannot compute reverse dependencies"
  # A test that walks directories is taken to read the crate's test files, unless it says otherwise.
  quiet="$(git grep -lE '^//! ci-reads: no test files$' "$head" -- crates 2>/dev/null)"
  [ "$?" -le 1 ] || full_plan "git grep failed"
  quiet_json="$(jq -R 'sub("^[^:]*:"; "")' <<<"$quiet" | jq -sc 'map(select(. != ""))')" || fail "cannot list test readers"
  ask='{}'
  for c in "${!hits_of[@]}"; do
    ! jq -e --arg n "$c" 'index($n) != null' <<<"$built_json" >/dev/null || continue
    head_tree
    ask="$(jq -c --arg n "$c" --argjson quiet "$quiet_json" --arg dir "$(dir_of "$c")" --arg hits "${hits_of[$c]}" --argjson ask "$ask" '
      .workspace_root as $r | [.packages[] | select(.name == $n) | .targets[]? | select(.kind == ["test"])
        | [.name, (.src_path | ltrimstr($r + "/"))]] as $targets
      | $ask + {($n): {dir: $dir, targets: $targets, hits: ($hits | split("\n") | map(select(. != "")) | unique), quiet: $quiet}}' \
      "$work/metadata.json")" || fail "cannot list the test targets"
  done
  if [ "$ask" != '{}' ]; then
    tests_json="$(python3 -I "$here/ci-test-select.py" "$work/head" "$(git merge-base "$base" "$head")" <<<"$ask")" \
      && jq -e 'type == "object"' <<<"$tests_json" >/dev/null 2>&1 || tests_json='{}'
  fi
fi
n_crates="$(jq 'length' <<<"$sel_json")" || fail "cannot count crates"

# Client selection.
if $client_all; then
  jest_json='["*"]'
  e2e_json='["*"]'
else
  jest_json="$(printf '%s\n' "${jest_files[@]:-}" | sed '/^$/d' | jq -R . | jq -s 'unique')" || fail "cannot list jest files"
  if $e2e_other; then
    e2e_json='["*"]'
  else
    e2e_json="$(printf '%s\n' "${e2e_specs[@]:-}" | sed '/^$/d' | jq -R . | jq -s 'unique')" || fail "cannot list e2e specs"
  fi
fi

# #2463: the suites that name a selected crate (its name or its directory) run with it.
if ! $shell_all && [ "$n_crates" -gt 0 ]; then
  pats=()
  while IFS=$'\t' read -r name dir _; do
    jq -e --arg n "$name" 'index($n) != null' <<<"$sel_json" >/dev/null 2>&1 || continue
    pats+=(-e "$name"); [ -n "$dir" ] && pats+=(-e "$dir")
  done <"$work/crates.tsv"
  hits="$(git grep -lF "${pats[@]}" "$head" -- 'scripts/tests/*.test.sh' 2>/dev/null)"
  case "$?" in
    0) while IFS= read -r h; do add_suite "$(basename -- "${h#*:}")"; done <<<"$hits" ;;
    1) ;;
    *) shell_all=true ;;
  esac
fi

# Shell suites.
if $shell_all; then
  shell_json="$suites_json"
else
  shell_json="$(printf '%s\n' "${suite_list[@]:-}" | sed '/^$/d' | jq -R . | jq -s 'unique')" || fail "cannot list suites"
fi

# #2826: the e2e plan. Everything on the nightly, a dispatch (neither gets here) and the `run-e2e` label; else the
# targets scripts/ci/ci-e2e-map.txt gives each changed path, and the floor of its attributes when no line matches.
case "${CI_PLAN_E2E_FULL:-}" in 1 | true | TRUE | yes) e2e_all=true ;; *) e2e_all=false ;; esac
# #3369: a push to main runs the jobs its paths need, in every browser.
push=false
[ "$event" != push ] || push=true
# #2850: the release gate reuses a push run's web client jobs and sees only their conclusion, so a run of everything, and a
# push, that runs them at all runs every spec, not only the changed ones (or none).
if { $e2e_all || $push; } && $client_any; then e2e_json='["*"]'; fi
if $e2e_all; then
  e2e_plan="$E2E_ALL"
else
  [ -f "$here/ci-e2e-map.txt" ] || fail "scripts/ci/ci-e2e-map.txt is missing"
  [ -n "$KUBE_SHARDS" ] || fail "scripts/ci/ci-kube-shards.json lists no kube-e2e shard"
  declare -A e2e_target=()
  # map_targets <path>: the targets of every line of the map the path matches, one per line.
  map_targets() {
    local glob targets t
    while IFS='|' read -r glob targets; do
      case "$glob" in '' | '#'*) continue ;; esac
      # shellcheck disable=SC2053 # the glob is the pattern
      [[ "$1" == $glob ]] || continue
      for t in ${targets//,/ }; do echo "$t"; done
    done <"$here/ci-e2e-map.txt"
  }
  for p in "${paths[@]}"; do
    hit=false
    for t in $(map_targets "$p"); do hit=true; e2e_target[$t]=1; done
    $hit && continue
    # #3205: no binary is built from a test file of a daemon-runtime crate, so it floors nothing.
    [ -z "${test_only[$p]:-}" ] || continue
    # The crates and the manifests are both sets: they floor at `core`; a path only the kube set holds (chart, harness) at all.
    if is "$p" micold-daemon-runtime; then
      e2e_target[core]=1
    elif is "$p" micold-kube; then
      for t in core provisioning breakage prod policy compose local; do e2e_target[$t]=1; done
    fi
  done
  # #2943: a full-set check has cluster-free twins. A change to a twin's file may change what the original on kind has to see
  # (#2883 updated the twin alone), so it also runs the original's full-set shard, as a change to the original would.
  [ -f "$here/ci-kind-checks.txt" ] || fail "scripts/ci/ci-kind-checks.txt is missing"
  full_shards=" $(jq -r '."kube-e2e"[] | select(.set != "pr") | .shard' "$here/ci-kube-shards.json" | tr '\n' ' ') "
  declare -A changed=()
  for p in "${paths[@]}"; do changed[$p]=1; done
  while IFS='|' read -r kind suite _ twins _; do
    [ "$kind" = full ] || continue
    for twin in $twins; do
      [ -n "${changed[${twin%%::*}]:-}" ] || continue
      case "$suite" in *.sh) original="scripts/e2e/$suite" ;; *) original="crates/micold-e2e/tests/$suite/twinned.rs" ;; esac
      for t in $(map_targets "$original"); do
        case "$full_shards" in *" $t "*) e2e_target[$t]=1 ;; esac
      done
    done
  done <"$here/ci-kind-checks.txt"
  if $kind_checks; then
    for t in $KUBE_SHARDS breakage; do e2e_target[$t]=1; done
  fi
  # #2830: the listener suite runs in two parts (shards `listener` and `listener2`); a map line names `listener` for both.
  [ -z "${e2e_target[listener]:-}" ] || e2e_target[listener2]=1
  # The breakages run in the `core` shard (#2852).
  [ -z "${e2e_target[breakage]:-}" ] || e2e_target[core]=1
  # A target no job has (a shard renamed or never added) would select nothing: a doubt, so everything (#2845).
  for t in "${!e2e_target[@]}"; do
    case " $KUBE_SHARDS breakage prod policy compose local " in *" $t "*) ;; *) full_plan "unknown e2e target in ci-e2e-map.txt: $t" ;; esac
  done
  kube_json="$(for t in $KUBE_SHARDS; do if [ -n "${e2e_target[$t]:-}" ]; then echo "$t"; fi; done | jq -R . | jq -sc .)" || fail "cannot list the kube shards"
  flag() { if [ -n "${e2e_target[$1]:-}" ]; then echo true; else echo false; fi; }
  e2e_plan="$(jq -nc --argjson kube "$kube_json" --argjson breakage "$(flag breakage)" --argjson prod "$(flag prod)" --argjson policy "$(flag policy)" \
    --argjson compose "$(flag compose)" --argjson local "$(flag local)" '{
      full: false,
      images: (($kube | length > 0) or $prod or $policy or $compose or $local),
      kube: $kube, breakage: $breakage, prod: $prod, policy: $policy, compose: $compose, local: $local,
      browsers: ["chromium"]}')" || fail "cannot assemble the e2e plan"
  # #3369: the gate reads a push's green `core` shard as a whole one, so it keeps the chart breakages.
  if $push; then
    e2e_plan="$(jq -c '.browsers = ["chromium","firefox","webkit"] | .breakage = true' <<<"$e2e_plan")" || fail "cannot widen the e2e plan of a push"
  fi
fi

reason="$(printf '%s; ' "${notes[@]:-}")"
reason="${reason%; }"
[ -n "$reason" ] || reason="selected by changed paths"

plan_json="$(jq -n --argjson crates "$sel_json" --argjson n "$n_crates" --argjson jest "$jest_json" \
  --argjson e2e_specs "$e2e_json" --argjson shell "$shell_json" --arg reason "$reason" \
  --argjson rust_src "$rust_src" --argjson e2e "$e2e_plan" \
  --argjson kube "$(cval kube_paths)" --argjson tests "$tests_json" '{
    rust: ({crates: $crates, run_lint: ($n > 0), run_mutants: $rust_src} + if $tests == {} then {} else {tests: $tests} end),
    client: {jest: $jest, e2e: $e2e_specs},
    shell: $shell, kube: $kube, e2e: $e2e, docs_only: false, reason: $reason, full: false}')" || fail "cannot assemble the plan"
printf '%s\n' "$plan_json"
echo "plan: $reason" >&2
