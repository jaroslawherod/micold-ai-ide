#!/usr/bin/env bash
# The web client guide documents the persistent local kind stack (#2071 US4 AC1, FR-012): the data
# directory and ephemeral variables, and the down and reset commands.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
PAGE="${LOCAL_STACK_DOCS_PAGE:-$ROOT/docs/user-guide/web-client.md}"

failures=0
for term in MICOLD_LOCAL_DATA_DIR MICOLD_LOCAL_EPHEMERAL local-stack-down local-stack-reset; do
  if grep -qF -- "$term" "$PAGE"; then printf 'ok    %s names %s\n' "${PAGE#"$ROOT"/}" "$term"
  else printf 'FAIL  %s does not name %s\n' "${PAGE#"$ROOT"/}" "$term"; failures=$((failures + 1)); fi
done
exit "$failures"
