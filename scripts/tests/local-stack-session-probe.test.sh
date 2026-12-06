#!/usr/bin/env bash
# scripts/local-stack-session-probe.sh's preflight (#2190) against a stub kubectl: the probe fails
# naming Claude Code when the daemon image lacks it, fails on an unwritable HOME, and runs the real
# `claude --version` with the image's own PATH (never the fake's), writing no fake CLI before the API.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
PROBE="$ROOT/scripts/local-stack-session-probe.sh"
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
# The stub logs each exec's arguments; STUB_NO_CLAUDE / STUB_RO_HOME make that step fail.
cat >"$tmp/bin/kubectl" <<'STUB'
#!/usr/bin/env bash
echo "$*" >>"$STUB_LOG"
case "$*" in
  *" claude --version"*) [ -z "${STUB_NO_CLAUDE:-}" ] && echo "2.1.337 (Claude Code)" || { echo 'exec: "claude": executable file not found in $PATH' >&2; exit 1; } ;;
  *'HOME is not set'*) [ -z "${STUB_RO_HOME:-}" ] || { echo "touch: Read-only file system" >&2; exit 1; } ;;
  *) echo "stub kubectl reached the fake-CLI step" >&2; exit 42 ;;
esac
STUB
chmod +x "$tmp/bin/kubectl"
run() { env PATH="$tmp/bin:$PATH" STUB_LOG="$tmp/log" "$@" "$PROBE" >"$tmp/o" 2>&1; }

: >"$tmp/log"
if run STUB_NO_CLAUDE=1; then fail "passed without Claude Code"
elif grep -q "Claude Code (claude) is not installed in the daemon image" "$tmp/o"; then pass "names the missing Claude Code"; else fail "no claude: $(cat "$tmp/o")"; fi

if run STUB_RO_HOME=1; then fail "passed with a read-only HOME"
elif grep -q "HOME is not writable in daemon-0" "$tmp/o"; then pass "names the unwritable HOME"; else fail "ro home: $(cat "$tmp/o")"; fi

: >"$tmp/log"
# Port 9 has no client API: the probe gets as far as the API, and has not written the fake CLI yet
# (#2205: the real claude runs a structured session first).
run MICOLD_LOCAL_API_PORT=9; rc=$?
if [ "$rc" = 1 ] && grep -q "cannot connect to ws://127.0.0.1:9/api/ws" "$tmp/o" \
  && grep -q "env PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin claude --version" "$tmp/log" && ! grep -q fake-bin "$tmp/log"; then
  pass "runs the real claude on the image's PATH, then goes on to the API before any fake CLI"; else fail "good: rc $rc $(cat "$tmp/o") $(cat "$tmp/log")"; fi
exit "$failures"
