#!/usr/bin/env bash
# #3207: scripts/ci/ci-cache-prune.sh keeps the newest of main's cache entries that differ only in a
# content hash. Drives it with a stub gh that lists two pages and records the deletions.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/ci/ci-cache-prune.sh"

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
case "$*" in
  *"-X DELETE"*) echo "${@: -1}" >>"$STUB_DELETED" ;;
  *--paginate*refs/heads/main*) cat "$STUB_JSON" ;;
  *) exit 1 ;;
esac
SH
chmod +x "$work/bin/gh"

# entry <id> <day> <key>
entry() { printf '{"id":%s,"created_at":"2026-01-%sT00:00:00Z","size_in_bytes":2097152,"key":"%s"}' "$1" "$2" "$3"; }
page() { local IFS=,; printf '{"actions_caches":[%s]}\n' "$*"; }
a="$(printf 'a%.0s' {1..64})"
b="$(printf 'b%.0s' {1..64})"
run() {
  : >"$work/deleted"
  out="$(env PATH="$work/bin:$PATH" STUB_JSON="$work/list.json" STUB_DELETED="$work/deleted" REPO=o/r "$SCRIPT" 2>&1)"
  rc=$?
}
deleted() { sed 's|.*/||' "$work/deleted" | sort -n | paste -sd' '; }

{
  page "$(entry 1 01 v0-rust-lint-Linux-x64-763e6d0f-11111111)" \
    "$(entry 3 01 "v0-rust-$a-e2e-images-Linux-x64-763e6d0f-11111111")" \
    "$(entry 5 01 v0-rust-test-Linux-x64-84515c15-11111111)" \
    "$(entry 6 02 v0-rust-test-Linux-x64-763e6d0f-22222222)" \
    "$(entry 7 01 "playwright-Linux-chromium-$a")" \
    "$(entry 9 01 "playwright-Linux-webkit-$a")"
  page "$(entry 2 02 v0-rust-lint-Linux-x64-763e6d0f-22222222)" \
    "$(entry 4 02 "v0-rust-$b-e2e-images-Linux-x64-763e6d0f-22222222")" \
    "$(entry 8 02 "playwright-Linux-chromium-$b")"
} >"$work/list.json"
run
check "the older of each pair goes; another toolchain hash, another browser and the newest stay" '[ "$rc" -eq 0 ] && [ "$(deleted)" = "1 3 7" ]'
check "it says what it deleted, with its size" 'grep -q "deleted v0-rust-lint-Linux-x64-763e6d0f-11111111 (2 MiB)" <<<"$out"'
page >"$work/list.json"
run
check "an empty cache: nothing is deleted" '[ "$rc" -eq 0 ] && [ -z "$(deleted)" ] && grep -q "nothing superseded" <<<"$out"'
check "ci.yml runs it on a push to main only, with the right to delete" \
  'b="$(awk "\$0 == \"  ci-complete:\" {on=1} on" "$ROOT/.github/workflows/ci.yml")"; grep -q "github.event_name == .push. && github.ref == .refs/heads/main." < <(grep -B6 "ci-cache-prune.sh" <<<"$b") && grep -q "^      actions: write$" <<<"$b"'

echo
if [ "$failures" -ne 0 ]; then
  echo "ci-cache-prune: $failures of $cases case(s) failed"
  exit 1
fi
echo "ci-cache-prune: all $cases cases passed"
