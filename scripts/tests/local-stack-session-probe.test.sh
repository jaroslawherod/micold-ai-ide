#!/usr/bin/env bash
# scripts/local-stack-session-probe.sh's preflight (#2190) against a stub kubectl: the probe fails
# naming Claude Code when the daemon image lacks it, fails on an unwritable HOME, and runs the real
# `claude --version` with the image's own PATH (never the fake's).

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
run X=1; rc=$?
if [ "$rc" = 42 ] && grep -q "env PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin claude --version" "$tmp/log" && ! grep "claude --version" "$tmp/log" | grep -q fake-bin; then
  pass "runs the real claude on the image's PATH, then goes on to the fake CLI"; else fail "good: rc $rc $(cat "$tmp/o") $(cat "$tmp/log")"; fi

# #2206: the stand-in `claude` the probe installs records every launch's arguments one per line, and
# a structured launch (stream-json) execs the REAL claude of the image's PATH with the same arguments;
# a terminal launch does not. The stand-in is the probe's own heredoc, run here against a fake real one.
standin="$tmp/standin"
awk '/<<"CLI"$/{on=1;next} /^CLI$/{on=0} on' "$PROBE" >"$standin"
mkdir -p "$tmp/real" "$tmp/work"
printf '#!/bin/sh\necho "real-claude: $*"\n' >"$tmp/real/claude"
chmod +x "$tmp/standin" "$tmp/real/claude"
# The stand-in looks the real one up on the image's own PATH (/usr/local/bin ...), which this host
# does not have: point that lookup at the fake real one.
sed -i "s#/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin#$tmp/real#" "$standin"
rm -f /tmp/fake-claude-argv.*
out="$(cd "$tmp/work" && echo "# hello" >README.md && timeout 5 "$standin" -p --output-format stream-json --permission-mode auto 2>&1)"
rec="$(cat /tmp/fake-claude-argv.* 2>/dev/null | tr '\n' ' ')"
if [ "$out" = "real-claude: -p --output-format stream-json --permission-mode auto" ] && [ "$rec" = "-p --output-format stream-json --permission-mode auto " ]; then
  pass "a structured launch is recorded and exec'd into the real claude"; else fail "structured: out=[$out] rec=[$rec]"; fi
rm -f /tmp/fake-claude-argv.*
out="$(cd "$tmp/work" && timeout 2 "$standin" --session-id abc 2>&1 || true)"
rec="$(cat /tmp/fake-claude-argv.* 2>/dev/null | tr '\n' ' ')"
if [ "$rec" = "--session-id abc " ] && printf '%s' "$out" | grep -q "fake-claude: ready in" && ! printf '%s' "$out" | grep -q real-claude; then
  pass "a terminal launch is recorded and stays the stand-in"; else fail "terminal: out=[$out] rec=[$rec]"; fi
rm -f /tmp/fake-claude-argv.*
exit "$failures"
