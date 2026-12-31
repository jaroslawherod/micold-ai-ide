#!/usr/bin/env bash
# #3207: scripts/ci/e2e-bin-reuse.sh, which lets CI's `e2e-images` job take binaries an earlier run
# compiled from the same inputs. Drives it in a throwaway repository with a stub gh, then checks that its
# list of inputs covers what the crates include from outside themselves, and ci.yml's use of it.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/ci/e2e-bin-reuse.sh"

failures=0
cases=0
check() {
  cases=$((cases + 1))
  if eval "$2"; then printf 'ok    %s\n' "$1"; else failures=$((failures + 1)); printf 'FAIL  %s (rc %s; out: %s)\n' "$1" "$rc" "$out"; fi
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'SH'
#!/usr/bin/env bash
[ -z "${STUB_RC:-}" ] || exit "$STUB_RC"
cat "$STUB_JSON"
SH
chmod +x "$work/bin/gh"

repo="$work/repo"
mkdir -p "$repo/scripts/ci" "$repo/crates/a" "$repo/docs"
cp "$SCRIPT" "$repo/scripts/ci/"
git -C "$repo" init -q
commit() { git -C "$repo" add -A; }
echo one >"$repo/crates/a/lib.rs"
commit

# artifact <run id> <head repository id> <branch> [expired]
artifact() { printf '{"expired":%s,"workflow_run":{"id":%s,"repository_id":7,"head_repository_id":%s,"head_branch":"%s"}}' "${4:-false}" "$1" "$2" "$3"; }
listing() { local IFS=,; printf '{"artifacts":[%s]}' "$*" >"$work/list.json"; }
run() { # [env...]
  out="$(env PATH="$work/bin:$PATH" STUB_JSON="$work/list.json" REPO=o/r REPO_ID=7 BRANCH=feat EVENT=pull_request "$@" "$repo/scripts/ci/e2e-bin-reuse.sh" 2>/dev/null)"
  rc=$?
}
key_of() { sed -n 's/^key=//p' <<<"$out"; }
id_of() { sed -n 's/^run_id=//p' <<<"$out"; }

listing
run
first="$(key_of)"
check "no artifact: a key and no run" '[ "$rc" -eq 0 ] && [[ "$first" =~ ^[0-9a-f]{32}$ ]] && grep -qx "run_id=" <<<"$out"'
echo text >"$repo/docs/page.md"
commit
run
check "a file that is no input leaves the key" '[ "$(key_of)" = "$first" ]'
echo two >"$repo/crates/a/lib.rs"
commit
run
check "a changed input changes the key" '[ -n "$(key_of)" ] && [ "$(key_of)" != "$first" ]'

listing "$(artifact 1 7 other)" "$(artifact 2 8 main)" "$(artifact 3 7 main true)" "$(artifact 4 8 feat)"
run
check "another branch, a fork and an expired artifact are not taken" '[ "$rc" -eq 0 ] && [ -z "$(id_of)" ]'
listing "$(artifact 1 7 other)" "$(artifact 5 7 main)"
run
check "main's run is taken" '[ "$(id_of)" = 5 ]'
listing "$(artifact 6 7 feat)"
run
check "the branch's own run is taken" '[ "$(id_of)" = 6 ]'
run EVENT=schedule
check "the nightly compiles" '[ "$rc" -eq 0 ] && [ -z "$(id_of)" ] && [ -n "$(key_of)" ]'
run EVENT=workflow_dispatch
check "a dispatched run compiles" '[ -z "$(id_of)" ]'
run STUB_RC=1
check "a failed lookup compiles, and the step passes" '[ "$rc" -eq 0 ] && grep -qx "run_id=" <<<"$out"'

# What the compiled sources (not the other crates' tests, which this job does not build) include has to be an input, or a change to it reuses
# binaries that hold the old text.
read -ra inputs <<<"$(sed -n 's/^INPUTS=(\(.*\))$/\1/p' "$SCRIPT")"
missing=""
found=0
while IFS=: read -r file rel; do
  target="$(realpath -m --relative-to="$ROOT" "$ROOT/$(dirname "$file")/$rel")"
  found=$((found + 1))
  covered=""
  for i in "${inputs[@]}"; do case "$target" in "$i" | "$i"/*) covered=1 ;; esac; done
  [ -n "$covered" ] || missing+="$file includes $target; "
done < <(git -C "$ROOT" grep -noE 'include(_str|_bytes)?!\("[^"]+"\)' -- 'crates/*/src/*.rs' 'crates/*/build.rs' 'crates/micold-e2e/tests/*.rs' |
  sed -E 's/^([^:]+):[0-9]+:include(_str|_bytes)?!\("([^"]+)"\)$/\1:\3/')
rc=0
out="$missing"
check "every included file is an input ($found includes)" '[ "$found" -gt 0 ] && [ -z "$missing" ]'

block="$(awk '$0 == "  e2e-images:" {on=1; print; next} on && /^  [a-z0-9-]+:/ {exit} on {print}' "$ROOT/.github/workflows/ci.yml")"
out=""
check "e2e-images looks, downloads and unpacks before it compiles" \
  '[ "$(grep -nE "e2e-bin-reuse.sh|load-bin|e2e-images.sh compile" <<<"$block" | sed -E "s/.*(e2e-bin-reuse|load-bin|compile).*/\1/" | paste -sd" ")" = "e2e-bin-reuse load-bin compile" ]'
check "it compiles, and saves the binaries, only when it reused none" '[ "$(grep -c "if: steps.reuse.outcome != .success." <<<"$block")" -eq 5 ]'
check "it may read other runs artifacts" 'grep -q "^      actions: read$" <<<"$block"'

echo
if [ "$failures" -ne 0 ]; then
  echo "e2e-bin-reuse: $failures of $cases case(s) failed"
  exit 1
fi
echo "e2e-bin-reuse: all $cases cases passed"
