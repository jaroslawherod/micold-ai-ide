#!/usr/bin/env bash
# scripts/local-stack/local-stack-doctor.sh against a stub kubectl: it names a Claude Code that is not signed in
# with the command that signs it in, a container that is not ready, the daemon's WARN/ERROR lines,
# and a stack that is not running; and passes the Claude checks when all is well.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
DOCTOR="$ROOT/scripts/local-stack/local-stack-doctor.sh"
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
# STUB_NO_STACK, STUB_SIGNED_OUT, STUB_SIGNED_OUT_1 (daemon-1 only), STUB_NOT_READY, STUB_WARN change one answer each.
cat >"$tmp/bin/kubectl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
  *"get deployment micold-orchestrator") [ -z "${STUB_NO_STACK:-}" ] || { echo 'error: context "kind-micold-local" does not exist' >&2; exit 1; } ;;
  *"get pods -o jsonpath"*"containerStatuses"*)
    echo "micold-orchestrator-abc/orchestrator true 0  "
    if [ -n "${STUB_NOT_READY:-}" ]; then echo "micold-daemon-0/daemon false 3 CrashLoopBackOff Error"; else echo "micold-daemon-0/daemon true 0  "; fi
    echo "micold-daemon-1/daemon true 0  " ;;
  *"get pods -o jsonpath"*) printf 'micold-orchestrator-abc\nmicold-daemon-0\nmicold-daemon-1\n' ;;
  *" claude --version") echo "2.1.337 (Claude Code)" ;;
  *"HOME is not set"*) case "$*" in *"pod/micold-daemon-1"*) echo "/var/lib/micold/daemon-1/home" ;; *) echo "/var/lib/micold/daemon-0/home" ;; esac ;;
  *"pod/micold-daemon-1 -c daemon -- claude auth status --text") [ -z "${STUB_SIGNED_OUT_1:-}" ] && echo "Logged in using Claude account" || { echo "Not logged in. Run claude auth login to authenticate."; exit 1; } ;;
  *" claude auth status --text") [ -z "${STUB_SIGNED_OUT:-}" ] && echo "Logged in using Claude account" || { echo "Not logged in. Run claude auth login to authenticate."; exit 1; } ;;
  *" logs pod/micold-daemon-0 "*) [ -z "${STUB_WARN:-}" ] || echo "2026-12-06T12:00:00Z  WARN micold_daemon::state: session spawn refused; not starting" ;;
  *" logs "*) : ;;
  *) echo "stub kubectl: unexpected $*" >&2; exit 9 ;;
esac
STUB
chmod +x "$tmp/bin/kubectl"
# Port 9 (discard) has no client API, so the API half reports one problem in every run.
run() { env PATH="$tmp/bin:$PATH" MICOLD_LOCAL_API_PORT=9 "$@" "$DOCTOR" >"$tmp/o" 2>&1; }

if run STUB_NO_STACK=1; then fail "passed with no stack"
elif grep -q "is 'mise run local-stack' running?" "$tmp/o"; then pass "says the stack is not running"; else fail "no stack: $(cat "$tmp/o")"; fi

if run STUB_SIGNED_OUT=1; then fail "passed while Claude Code is signed out"
elif grep -q "PROBLEM  daemon-0: Claude Code is not signed in" "$tmp/o" \
  && grep -q "kubectl --context kind-micold-local -n micold exec -it pod/micold-daemon-0 -c daemon -- claude auth login" "$tmp/o"; then
  pass "names the missing sign-in and the command that signs in"; else fail "signed out: $(cat "$tmp/o")"; fi

run STUB_NOT_READY=1
if grep -q "PROBLEM  container daemon-0 is not ready (CrashLoopBackOff), last ended: Error" "$tmp/o"; then pass "names a container that is not ready"; else fail "not ready: $(cat "$tmp/o")"; fi

run STUB_WARN=1
if grep -q "session spawn refused; not starting" "$tmp/o"; then pass "shows the daemon's warnings"; else fail "warn: $(cat "$tmp/o")"; fi

run X=1
if grep -q "OK       daemon-0: Claude Code is signed in" "$tmp/o" && grep -q "OK       daemon-0: HOME /var/lib/micold/daemon-0/home is writable" "$tmp/o" \
  && [ "$(grep "^PROBLEM" "$tmp/o" | grep -vc "ws://")" = 0 ]; then
  pass "a healthy stack has no problem but the unreachable API"; else fail "healthy: $(cat "$tmp/o")"; fi
# #2317 FR-012: with daemon-1 signed out only, daemon-0 is OK and daemon-1 is named with its own command.
if run STUB_SIGNED_OUT_1=1; then fail "passed while daemon-1 is signed out"
elif grep -q "OK       daemon-0: Claude Code is signed in" "$tmp/o" && grep -q "PROBLEM  daemon-1: Claude Code is not signed in" "$tmp/o" \
  && grep -q "pod/micold-daemon-1 -c daemon -- claude auth login" "$tmp/o" && ! grep -q "PROBLEM  daemon-0" "$tmp/o"; then
  pass "reports each daemon by name and names the unsigned one"; else fail "one unsigned: $(cat "$tmp/o")"; fi
exit "$failures"
