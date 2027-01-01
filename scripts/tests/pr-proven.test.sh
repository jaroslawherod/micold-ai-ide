#!/usr/bin/env bash
# Drives scripts/ci/pr-proven.sh (#959) against a stand-in `gh` that answers from files, so what is
# checked is the decision, not GitHub. The stand-in applies no --jq: the PR list file already holds
# the "<number> <head sha>" lines the script's filter would produce.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
SCRIPT="$PWD/scripts/ci/pr-proven.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n' "$1"
  [ $# -gt 1 ] && printf '      %s\n' "$2"
  failures=$((failures + 1))
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
# PRS: lines "<number> <head sha>"; tree-<sha> files hold a commit's tree; GH_FAIL makes it exit 1.
[ -z "${GH_FAIL:-}" ] || exit 1
case "$*" in
  "api repos/o/r/commits/tip/pulls"*) cat "$GH_DIR/prs" 2>/dev/null || true ;;
  "api repos/o/r/commits/"*) sha="${2##*/}"; cat "$GH_DIR/tree-$sha" 2>/dev/null || exit 1 ;;
esac
STANDIN
chmod +x "$work/bin/gh"

run() { PATH="$work/bin:$PATH" GH_DIR="$work" REPO=o/r SHA=tip "$SCRIPT"; }
reset() { rm -f "$work"/prs "$work"/tree-*; }
expect() { # <name> <wanted pr_proven>
  local out
  out="$(run)"
  if grep -qx "pr_proven=$2" <<<"$out"; then pass "$1"; else fail "$1" "$out"; fi
}

reset
printf '42 head1\n' >"$work/prs"; echo T1 >"$work/tree-tip"; echo T1 >"$work/tree-head1"
expect "one merged PR whose head tree equals the pushed tree: proven" true

reset
printf '42 head1\n' >"$work/prs"; echo T1 >"$work/tree-tip"; echo T2 >"$work/tree-head1"
expect "tree differs (branch was not up to date): not proven" false

reset
echo T1 >"$work/tree-tip"
expect "no merged PR (direct push): not proven" false

reset
printf '42 head1\n43 head2\n' >"$work/prs"
echo T1 >"$work/tree-tip"; echo T1 >"$work/tree-head1"; echo T1 >"$work/tree-head2"
expect "two PRs carry the commit: not proven" false

reset
printf '42 head1\n' >"$work/prs"; echo T1 >"$work/tree-tip"
expect "the PR head's tree cannot be read: not proven" false

reset
printf '42 head1\n' >"$work/prs"; echo T1 >"$work/tree-head1"
expect "the pushed tree cannot be read: not proven" false

reset
printf '42 head1\n' >"$work/prs"; echo T1 >"$work/tree-tip"; echo T1 >"$work/tree-head1"
if out="$(GH_FAIL=1 run)" && grep -qx 'pr_proven=false' <<<"$out"; then
  pass "the API fails: not proven"
else fail "the API fails" "$out"; fi

# #3201: the ruleset does not require up-to-date branches, so neither place may say it does, and the
# page says what protects the skip instead.
DOC=docs/development/ci-pipeline.md
says() { # <name> <grep -E pattern>
  if grep -Eq -- "$2" "$DOC"; then pass "$1"; else fail "$1" "no line of $DOC matches: $2"; fi
}
says "the page states the setting as it is" '`strict_required_status_checks_policy` is `false`'
says "the page names the tree comparison as the protection" 'tree comparison'
if grep -qi 'branch protection' "$SCRIPT"; then
  fail "the script claims no up-to-date guarantee" "$(grep -i 'branch protection' "$SCRIPT")"
else pass "the script claims no up-to-date guarantee"; fi

[ "$failures" -eq 0 ] || { echo "$failures failed"; exit 1; }
