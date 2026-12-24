#!/usr/bin/env bash
# scripts/ci/playwright-install.sh retries a transient failure and gives up after the last try.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
dir="$(mktemp -d)"; trap 'rm -rf "$dir"' EXIT
failures=0
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1 (got $2, want $3)"; failures=$((failures + 1)); fi; }

# A command that fails its first two calls, then succeeds.
cat > "$dir/flaky" <<SH
#!/usr/bin/env bash
n=\$(cat "$dir/n" 2>/dev/null || echo 0); echo \$((n + 1)) > "$dir/n"
[ "\$n" -ge 2 ]
SH
cat > "$dir/dead" <<'SH'
#!/usr/bin/env bash
exit 100
SH
chmod +x "$dir/flaky" "$dir/dead"
export PLAYWRIGHT_INSTALL_PAUSE=0

PLAYWRIGHT_INSTALL_CMD="$dir/flaky" scripts/ci/playwright-install.sh chromium 2>/dev/null && rc=0 || rc=$?
check "a transient failure is retried to success" "$rc" 0
check "it took three calls" "$(cat "$dir/n")" 3

PLAYWRIGHT_INSTALL_TRIES=2 PLAYWRIGHT_INSTALL_CMD="$dir/dead" scripts/ci/playwright-install.sh chromium 2>/dev/null && rc=0 || rc=$?
check "a permanent failure still fails the job" "$rc" 1

exit "$failures"
