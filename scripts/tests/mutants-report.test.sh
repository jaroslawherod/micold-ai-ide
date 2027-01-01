#!/usr/bin/env bash
# Drives scripts/ci/mutants-report.sh (#2568): one tracking issue for the nightly's surviving mutants.
# A stand-in `gh` records what is filed.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/mutants-report.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
case "$*" in
  "issue list"*) cat "$GH_ISSUE" 2>/dev/null || true ;;
  "issue create"*) echo create >>"$GH_FILED" ;;
  "issue comment"*) echo "comment $3" >>"$GH_FILED" ;;
esac
exit 0
STANDIN
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" REPO=o/r RUN_URL=http://run SHA=abc GH_FILED="$work/filed" GH_ISSUE="$work/issue"

run() { : >"$work/filed"; "$S" "$work/art" >/dev/null 2>&1; cat "$work/filed"; }

mkdir -p "$work/art/mutants-diff-0" "$work/art/mutants-diff-1"
: >"$work/art/mutants-diff-0/missed.txt"; : >"$work/art/mutants-diff-1/timeout.txt"
[ -z "$(run)" ] && pass "no survivor files nothing" || fail "no survivor files nothing"

echo 'src/a.rs:1: replace f -> bool with true' >"$work/art/mutants-diff-1/missed.txt"
[ "$(run)" = create ] && pass "a survivor opens an issue" || fail "a survivor opens an issue"

echo 42 >"$work/issue"
[ "$(run)" = "comment 42" ] && pass "an open issue is commented on, not duplicated" || fail "an open issue is commented on, not duplicated"

echo 'src/b.rs:2: timed out' >"$work/art/mutants-diff-0/timeout.txt"
grep -q 'src/b.rs' < <("$S" "$work/art" 2>/dev/null) && pass "a timeout in another shard is listed" || fail "a timeout in another shard is listed"

[ "$failures" -eq 0 ] || { echo "$failures failure(s)"; exit 1; }
echo "mutants-report: all passed"
