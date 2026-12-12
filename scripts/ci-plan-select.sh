#!/usr/bin/env bash
# What the CI jobs take from the build plan (#2382). The plan is the JSON of scripts/ci-plan.sh, in $PLAN.
#
#   ci-plan-select.sh cargo-args        `--workspace`, or `-p <crate>` for each selected crate
#   ci-plan-select.sh has-crate <name>  exit 0 when that crate is selected (always, for the workspace)
#   ci-plan-select.sh rust-needed       exit 0 when the plan needs the Rust jobs (lint, test, linux-daemons)
#   ci-plan-select.sh client-needed     exit 0 when the plan needs the client jobs
#   ci-plan-select.sh jest-args         `--findRelatedTests <files>`, or nothing (the whole suite)
#   ci-plan-select.sh e2e-specs         spec files, one per line; `*` for every spec; nothing for none
#   ci-plan-select.sh summary           the plan as markdown, with the reason for each skip
#
# One rule, as in ci-plan.sh: every doubt selects everything. An empty, unparsable or malformed plan,
# a missing jq, a `*` entry or a failed `cargo metadata` select the whole workspace and the whole
# client, and `*-needed` answer yes.
set -uo pipefail

# valid: $PLAN parses and has the shape this script reads.
valid() {
  [ -n "${PLAN:-}" ] && command -v jq >/dev/null 2>&1 \
    && jq -e '(.full | type == "boolean") and (.rust.crates | type == "array") and (.client.jest | type == "array")
      and (.client.e2e | type == "array") and (.shell | type == "array")' <<<"$PLAN" >/dev/null 2>&1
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

case "${1:-}" in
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
  jest-args)
    valid || exit 0
    # Nothing to select (or `*`) is the whole suite: an empty --findRelatedTests would not be.
    yes '.full or (.client.jest | length == 0) or (.client.jest | index("*") != null)' && exit 0
    q '.client.jest | "--findRelatedTests " + join(" ")' ;;
  e2e-specs)
    if ! valid || yes '.full or (.client.e2e | index("*") != null)'; then echo '*'; exit 0; fi
    q '.client.e2e[]' ;;
  summary)
    if ! valid; then echo "Plan unusable or missing: every job is selected."; exit 0; fi
    q '
      def list: if length == 0 then "none" else map("`" + . + "`") | join(", ") end;
      "Reason: `\(.reason)`" + (if .full then " (full plan: nothing is skipped)" else "" end),
      "",
      (if .docs_only then "- Skipped: Rust, client, shell and kube jobs (documentation only)."
       else
         (if (.rust.crates | length) == 0 then "- Skipped: clippy, tests and the musl daemons (no Rust crate affected)."
          else "- Clippy and tests: " + (if .rust.crates | index("*") then "whole workspace" else (.rust.crates | list) end) end),
         (if (.client.jest | length) == 0 then "- Skipped: Jest (no client source changed)."
          else "- Jest: " + (if .client.jest | index("*") then "whole suite" else (.client.jest | length | tostring) + " changed file(s), related tests only" end) end),
         (if (.client.e2e | length) == 0 then "- Skipped: Playwright specs (no client change reaches them)."
          else "- Playwright: " + (if .client.e2e | index("*") then "every spec" else (.client.e2e | list) end) end),
         (if .kube then empty else "- Skipped: kube jobs (no kube path changed)." end),
         (if .sandbox then empty else "- Skipped: sandbox and ssh-remote runtime jobs (no daemon-runtime path changed)." end)
       end)' ;;
  *)
    echo "usage: ci-plan-select.sh cargo-args|has-crate <name>|rust-needed|client-needed|jest-args|e2e-specs|summary" >&2
    exit 2 ;;
esac
