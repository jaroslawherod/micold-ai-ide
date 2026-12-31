#!/usr/bin/env bash
# The admin guide's local-stack page documents the persistent local kind stack (#2071 US4 AC1, FR-012): the data
# directory and ephemeral variables, and the down and reset commands; and the owner's file and the check of the daemon
# pods' network policy (#3015, FR-015, FR-016).

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
PAGE="${LOCAL_STACK_DOCS_PAGE:-$ROOT/docs/admin-guide/local.md}"

failures=0
for term in MICOLD_LOCAL_DATA_DIR MICOLD_LOCAL_EPHEMERAL local-stack-down local-stack-reset network-policy.yaml local-stack-policy \
  "daemon pods are restricted (checked)" "daemon pods are not restricted: turned off in" "WARNING: daemon pods are not restricted" "WARNING: the network check did not work"; do
  if grep -qF -- "$term" "$PAGE"; then printf 'ok    %s names %s\n' "${PAGE#"$ROOT"/}" "$term"
  else printf 'FAIL  %s does not name %s\n' "${PAGE#"$ROOT"/}" "$term"; failures=$((failures + 1)); fi
done
# The down and reset commands are shown as commands to run: inside a fenced code block.
for cmd in "mise run local-stack-down" "mise run local-stack-reset" "mise run local-stack-policy"; do
  if awk -v c="$cmd" '/^```/ { f = !f; next } f && index($0, c) { found = 1 } END { exit !found }' "$PAGE"; then
    printf 'ok    %s shows `%s` in a code block\n' "${PAGE#"$ROOT"/}" "$cmd"
  else printf 'FAIL  %s does not show `%s` in a code block\n' "${PAGE#"$ROOT"/}" "$cmd"; failures=$((failures + 1)); fi
done
exit "$failures"
