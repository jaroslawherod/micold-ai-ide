#!/usr/bin/env bash
# The ui-design and ui-review skills and their autopilot wiring (#2381, M2; contracts/skills.md).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
fail=0
bad() { echo "FAIL: $*"; fail=1; }

fm() { awk '/^---$/{n++; next} n==1{print}' "$1"; }

for skill in ui-design ui-review; do
  f=.claude/skills/$skill/SKILL.md
  [ -f "$f" ] || { bad "$f is missing"; continue; }
  h="$(fm "$f")"
  for want in 'context: fork' 'model: sonnet' 'user-invocable: true'; do
    printf '%s\n' "$h" | grep -qx "$want" || bad "$f: frontmatter lacks '$want'"
  done
  tools="$(printf '%s\n' "$h" | sed -n 's/^allowed-tools: //p')"
  printf '%s' "$tools" | grep -Eq '(^|, )(Edit|Write|NotebookEdit)' && bad "$f: allowed-tools has a write tool"
  base='Read, Bash(git diff:*), Bash(grep:*), Bash(scripts/autopilot/visual-change.sh:*)'
  if [ "$skill" = ui-design ]; then
    [ "$tools" = "$base" ] || bad "$f: allowed-tools is '$tools'"
  else
    [ "$tools" = "$base, Bash(scripts/autopilot/ui-capture.sh:*), Bash(pnpm --filter @micold/client lint)" ] || bad "$f: allowed-tools is '$tools'"
  fi
  grep -q 'SKIP: no visual change' "$f" || bad "$f does not return SKIP when there is no visual change"
done

a=.claude/skills/speckit-autopilot/tasks
grep -q 'ui-design' $a/plan.md || bad "tasks/plan.md does not call ui-design"
grep -q 'ui-review' $a/verify.md || bad "tasks/verify.md does not call ui-review"
grep -q 'ui-review' $a/review.md || bad "tasks/review.md has no UI review round"
grep -q 'ui-review' $a/close.md || bad "tasks/close.md does not fail on open ui-review findings"
grep -q 'visual-update' $a/pr.md || bad "tasks/pr.md lacks the screenshots and visual-update label"
grep -q 'ui-design' CLAUDE.md && grep -q 'ui-review' CLAUDE.md || bad "CLAUDE.md pin list lacks ui-design / ui-review"
grep -q 'ui-design-rules' CLAUDE.md || bad "CLAUDE.md does not link the rules doc"

# The capture draws the screens of the visual specs, so there is one screen list.
grep -q 'playwright.visual.config.ts' scripts/autopilot/ui-capture.sh || bad "ui-capture.sh does not use the visual specs' screen list"

# visual-change.sh on sample diffs.
vc() { VISUAL_CHANGE_FILES="$1" scripts/autopilot/visual-change.sh >/dev/null 2>&1 && echo yes || echo no; }
[ "$(vc $'apps/client/src/components/X.tsx')" = yes ] || bad "visual-change: apps/client/src is visual"
[ "$(vc $'crates/micold-core/src/platform/tokens/shape.rs')" = yes ] || bad "visual-change: tokens are visual"
[ "$(vc $'docs/development/ui-design-rules.md')" = yes ] || bad "visual-change: the rules doc is visual"
[ "$(vc $'README.md\ncrates/micold-daemon/src/main.rs')" = no ] || bad "visual-change: unrelated files are not visual"

[ "$fail" = 0 ] && echo "ui-skills: ok"
exit "$fail"
