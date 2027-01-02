#!/usr/bin/env bash
# What the CI jobs take from the build plan (#2382). The plan is the JSON of scripts/ci/ci-plan.sh, in $PLAN.
#
#   ci-plan-select.sh cargo-args        `--workspace`, or `-p <crate>` for each selected crate
#   ci-plan-select.sh nextest-args      cargo-args, or for a plan with `.rust.tests` (#3472) the packages with the test
#                                       targets to build
#   ci-plan-select.sh nextest-filter    the filterset that goes with it; nothing when everything built runs
#   ci-plan-select.sh has-crate <name>  exit 0 when that crate is selected (always, for the workspace)
#   ci-plan-select.sh rust-needed       exit 0 when the plan needs the Rust jobs (lint, test)
#   ci-plan-select.sh client-needed     exit 0 when the plan needs the client jobs
#   ci-plan-select.sh shell-needed      exit 0 when the plan needs the `shell suites` job (#2463)
#   ci-plan-select.sh shell-suites      the suites to run, one scripts/tests/<name> per line; every
#                                       suite of the checkout for a full, missing or malformed plan
#   ci-plan-select.sh jest-args         `--findRelatedTests <files>`, or nothing (the whole suite)
#   ci-plan-select.sh e2e-specs         spec files, one per line; `*` for every spec; nothing for none
#   ci-plan-select.sh e2e-job <name>    exit 0 when the plan selects that e2e job: images, kube-e2e, kube-prod-e2e, kube-policy,
#                                       compose-example (#2826); a doubt is a yes
#   ci-plan-select.sh e2e-shard <job> <shard>   the same for one matrix leg: `kube-e2e core`, `kube-prod-e2e local-a`, ...
#   ci-plan-select.sh e2e-matrix <job>  the matrix of that kind job, as a JSON array: the legs of scripts/ci/ci-kube-shards.json the plan
#                                       selects (#2845), so no leg starts only to stop; every leg on a doubt. Exit 1 and no output
#                                       when the file cannot be read or lists none: ci.yml's `fromJSON('')` then fails the job.
#                                       A leg's `"matrix": "chart"` becomes 1 when the plan's `e2e.breakage` asks for the seeded chart
#                                       breakages, or on a doubt, and 0 when it is false (#2852)
#   ci-plan-select.sh fast-lane         exit 0 when this run is a draft pull request's fast lane (#2849): $DRAFT is `true` and
#                                       neither a full-ci ($FORCE_FULL_CI) nor a run-e2e ($CI_PLAN_E2E_FULL) label is on it
#   ci-plan-select.sh browsers          the browsers of the web client e2e matrix, as a JSON array: chromium on a pull request,
#                                       all three on a push to main (the plan's) and when the plan is full or unusable
#   ci-plan-select.sh summary           the plan as markdown, with the reason for each skip
#
# One rule, as in ci-plan.sh: every doubt selects everything. An empty, unparsable or malformed plan,
# a missing jq, a `*` entry or a failed `cargo metadata` select the whole workspace and the whole
# client, and `*-needed` answer yes.
#
# The draft fast lane (#2849) is no doubt: with $FAST_LANE `true` (ci.yml's `classify` sets it from `fast-lane`) no e2e job is
# selected, whatever the plan says or lacks. The cheap checks are selected as on any pull request.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# valid: $PLAN parses and has the shape this script reads.
valid() {
  [ -n "${PLAN:-}" ] && command -v jq >/dev/null 2>&1 \
    && jq -e '(.full | type == "boolean") and (.rust.crates | type == "array") and (.client.jest | type == "array")
      and (.client.e2e | type == "array") and (.shell | type == "array")
      and (.shell | all(type == "string"))' <<<"$PLAN" >/dev/null 2>&1
}
# q <filter>: the jq filter's raw output.
q() { jq -r "$1" <<<"$PLAN"; }
# yes <filter>: exit 0 when true, and also when jq itself fails (a doubt is a yes).
yes() { jq -e "$1" <<<"$PLAN" >/dev/null 2>&1; [ "$?" -ne 1 ]; }

# workspace_args: true when the selection is the whole workspace.
whole_workspace() {
  valid || return 0
  yes '.full or (.rust.crates | index("*") != null) or (.rust.crates | length == 0)' || return 1
  return 0
}
# A selection naming every crate of the workspace is the workspace.
covers_workspace() {
  local total sel
  total="$(cargo metadata --no-deps --format-version 1 2>/dev/null | jq '.packages | length' 2>/dev/null)" || return 0
  [ -n "$total" ] || return 0
  sel="$(q '.rust.crates | length')" || return 0
  [ "$sel" -ge "$total" ]
}

# narrowed: true when the plan runs only some tests of a crate (#3472, `.rust.tests`) and that part is usable.
narrowed() {
  valid && yes '(.full | not) and (.rust.tests | type == "object" and length > 0
    and all(.[]; type == "array" and length > 0
      and all(.[]; (.target | test("^[A-Za-z0-9_-]+$"))
        and (.modules == null or (.modules | length > 0 and all(.[]; test("^[A-Za-z0-9_:]+$")))))))
    and (.rust.crates | index("*") == null)' \
    && yes '. as $p | .rust.tests | keys | all(.[]; . as $c | $p.rust.crates | index($c) != null)'
}
# nextest_args: the packages and targets nextest builds for a narrowed plan. Prints nothing and fails when
# `cargo metadata` cannot list the targets of the crates that run whole.
nextest_args() {
  local metadata
  metadata="$(cargo metadata --no-deps --format-version 1 2>/dev/null)" && [ -n "$metadata" ] || return 1
  jq -r --argjson meta "$metadata" '
    .rust.crates as $crates | .rust.tests as $tests
    | [$crates[] | select($tests[.] == null)] as $whole
    | if ($whole - [$meta.packages[].name]) != [] then error("unknown crate") else . end
    | [$meta.packages[] | select(.name | IN($whole[])) | .targets[] | select(.kind == ["test"]) | .name] as $names
    | ($crates | map("-p " + .))
      + (if $whole == [] then [] else ["--lib", "--bins"] end)
      + (($names + [$tests[][].target]) | unique | map("--test " + .))
    | join(" ")' <<<"$PLAN" 2>/dev/null
}

case "${1:-}" in
  nextest-args)
    if narrowed && args="$(nextest_args)"; then printf '%s\n' "$args"; else "$0" cargo-args; fi ;;
  nextest-filter)
    # A filterset for `cargo nextest -E`, or nothing: run all that nextest-args builds.
    if narrowed && nextest_args >/dev/null; then
      q '.rust.tests as $tests
        | ([$tests | keys[] | "package(=" + . + ")"] | join(" | ")) as $narrowed
        | [$tests | to_entries[] | .key as $c | .value[]
            | "(package(=" + $c + ") & binary(=" + .target + ")"
              + (if .modules == null then "" else " & test(/^(" + (.modules | join("|")) + ")::/)" end) + ")"] as $chosen
        | (["not (" + $narrowed + ")"] + $chosen) | join(" | ")'
    fi ;;
  cargo-args)
    if whole_workspace || covers_workspace; then echo "--workspace"; else q '.rust.crates | map("-p " + .) | join(" ")'; fi ;;
  has-crate)
    if whole_workspace || covers_workspace; then exit 0; fi
    yes ".rust.crates | index(\"${2:?crate name}\") != null" ;;
  rust-needed)
    valid || exit 0
    yes '.full or (.rust.crates | length > 0)' ;;
  client-needed)
    valid || exit 0
    yes '.full or (.client.jest | length > 0) or (.client.e2e | length > 0)' ;;
  shell-needed)
    valid || exit 0
    yes '.full or (.shell | length > 0)' ;;
  shell-suites)
    # A name that is not a plain suite file name is a doubt: every suite.
    names="$(q '.shell[]' 2>/dev/null)"
    if valid && ! yes '.full' \
      && { [ -z "$names" ] || ! grep -qvE '^[A-Za-z0-9._-]+\.test\.sh$' <<<"$names"; }; then
      q '.shell[] | "scripts/tests/" + .'
    else
      (cd "$(dirname "${BASH_SOURCE[0]}")/../.." && ls -1 scripts/tests/*.test.sh)
    fi ;;
  jest-args)
    valid || exit 0
    # Nothing to select (or `*`) is the whole suite: an empty --findRelatedTests would not be.
    yes '.full or (.client.jest | length == 0) or (.client.jest | index("*") != null)' && exit 0
    q '.client.jest | "--findRelatedTests " + join(" ")' ;;
  e2e-specs)
    if ! valid || yes '.full or (.client.e2e | index("*") != null)'; then echo '*'; exit 0; fi
    q '.client.e2e[]' ;;
  fast-lane)
    [ "${DRAFT:-}" = true ] && [ "${FORCE_FULL_CI:-}" != true ] && [ "${CI_PLAN_E2E_FULL:-}" != true ] ;;
  e2e-job | e2e-shard)
    [ "${FAST_LANE:-}" != true ] || exit 1
    # A plan without the e2e object (or none) selects everything: a doubt is a yes.
    if ! valid || ! yes '.e2e | type == "object"' || yes '.e2e.full'; then exit 0; fi
    case "${2:-}" in
      images) yes '.e2e.images' ;;
      kube-e2e)
        if [ "$1" = e2e-shard ]; then yes ".e2e.kube | index(\"${3:?shard}\") != null"; else yes '.e2e.kube | length > 0'; fi ;;
      kube-prod-e2e)
        if [ "$1" = e2e-shard ]; then
          case "${3:?shard}" in
            prod) yes '.e2e.prod' ;;
            local-*) yes '.e2e.local' ;;
            *) exit 0 ;;
          esac
        else yes '.e2e.prod or .e2e.local'; fi ;;
      kube-policy) yes '.e2e.policy' ;;
      compose-example) yes '.e2e.compose' ;;
      *) exit 0 ;;
    esac ;;
  e2e-matrix)
    breakage=1
    if valid && yes '.e2e | type == "object"' && ! yes '.e2e.full or .e2e.breakage != false'; then breakage=0; fi
    legs="$(jq -ce --arg job "${2:?job}" --arg breakage "$breakage" '.[$job][] | select(.shard | type == "string") | del(.about)
      | if .matrix == "chart" then .matrix = $breakage else . end' "$here/ci-kube-shards.json" 2>/dev/null)" || exit 1
    while IFS= read -r leg; do
      if "$0" e2e-shard "$2" "$(jq -r .shard <<<"$leg")"; then printf '%s\n' "$leg"; fi
    done <<<"$legs" | jq -sc . ;;
  browsers)
    if valid && yes '.e2e | type == "object"' && ! yes '.e2e.full'; then q '.e2e.browsers | tojson | gsub("\\s"; "")'
    else echo '["chromium","firefox","webkit"]'; fi ;;
  summary)
    if [ "${FAST_LANE:-}" = true ]; then
      printf '%s\n\n' "**Draft fast lane:** no kind, image or browser job runs, whatever the plan below selects. Mark the pull request ready for the full run."
    fi
    if ! valid; then echo "Plan unusable or missing: every job is selected."; exit 0; fi
    q '
      def list: if length == 0 then "none" else map("`" + . + "`") | join(", ") end;
      "Reason: `\(.reason)`" + (if .full then " (full plan: nothing is skipped)" else "" end),
      "",
      (if .docs_only then "- Skipped: Rust, client, shell and kube jobs (documentation only)."
       else
         (if (.rust.crates | length) == 0 then "- Skipped: clippy and tests (no Rust crate affected)."
          else "- Clippy and tests: " + (if .rust.crates | index("*") then "whole workspace" else (.rust.crates | list) end) end),
         ((.rust.tests // {}) | to_entries[]
           | "- Tests of `" + .key + "`, only: " + (.value | map("`" + .target + "`" + (if .modules == null then "" else " (" + (.modules | join(", ")) + ")" end)) | join(", "))),
         (if (.client.jest | length) == 0 then "- Skipped: Jest (no client source changed)."
          else "- Jest: " + (if .client.jest | index("*") then "whole suite" else (.client.jest | length | tostring) + " changed file(s), related tests only" end) end),
         (if (.client.e2e | length) == 0 then "- Skipped: Playwright specs (no client change reaches them)."
          else "- Playwright: " + (if .client.e2e | index("*") then "every spec" else (.client.e2e | list) end) end),
         (if (.shell | length) == 0 then "- Skipped: shell suites (no script, or crate a suite names, changed)."
          else "- Shell suites: " + (.shell | length | tostring) end),
         (if .kube then empty else "- Skipped: the chart job (no kube path changed)." end),
         (if .e2e.full then "- e2e: every job, every browser (the nightly, a dispatch or a label)."
          else
            "- e2e browsers: " + (.e2e.browsers | list),
            (if .e2e.images then "- e2e images are built; kube-e2e shards: " + (.e2e.kube | list) + (if .e2e.breakage == false then "" else " (with the seeded chart breakages)" end) + "; prod `\(.e2e.prod)`, policy `\(.e2e.policy)`, compose `\(.e2e.compose)`, local stack `\(.e2e.local)`." else "- Skipped: the e2e images and every kind job (no path selects one)." end)
          end)
       end)' ;;
  *)
    echo "usage: ci-plan-select.sh cargo-args|nextest-args|nextest-filter|has-crate <name>|rust-needed|client-needed|shell-needed|shell-suites|jest-args|e2e-specs|e2e-job <name>|e2e-shard <job> <shard>|e2e-matrix <job>|fast-lane|browsers|summary" >&2
    exit 2 ;;
esac
