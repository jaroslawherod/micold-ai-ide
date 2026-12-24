#!/usr/bin/env bash
# Exit 0 when the diff against origin/main changes how the client looks (apps/client/src, the token
# source, or the UI design rules), else 1. Usage: visual-change.sh [<base>] (default origin/main).
# Used by speckit-autopilot and the ui-design / ui-review skills (#2381).
set -euo pipefail
base="${1:-origin/main}"
if [ "${VISUAL_CHANGE_FILES:-}" != "" ]; then
  files="$VISUAL_CHANGE_FILES" # test hook: newline-separated paths instead of a diff
else
  files="$(git diff --name-only "$base"...HEAD)"
fi
if printf '%s\n' "$files" | grep -Eq '^(apps/client/src/|crates/micold-core/src/platform/tokens/|docs/development/ui-design-rules\.md$)'; then
  exit 0
fi
exit 1
