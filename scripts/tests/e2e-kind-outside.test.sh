#!/usr/bin/env bash
# scripts/e2e/e2e-kind-outside.sh (#3015): the stand-ins outside the cluster, over a stand-in container runtime that records its
# calls. That the addresses answer is what the `policy` and `workers` suites see on a cluster. Needs openssl; skips without it.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1"; fi; }
command -v openssl >/dev/null 2>&1 || { echo "e2e-kind-outside.test: SKIP: openssl is not on PATH"; exit 0; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
calls="$work/calls"
cat >"$work/runtime" <<'STUB'
#!/usr/bin/env bash
echo "$*" >>"$CALLS"
case "$1" in
  inspect) echo 172.18.0.9 ;;
  exec) case "$*" in *wget*) [ -z "${STUB_SILENT:-}" ] || exit 1 ;; esac ;;
esac
exit 0
STUB
chmod +x "$work/runtime"

# outside <commands>: they run in a shell of their own that sourced the script.
outside() {
  : >"$calls"
  out="$(CALLS="$calls" CONTAINER_RT="$work/runtime" TMPDIR="$work" OUTSIDE_WAIT="${OUTSIDE_WAIT:-2}" ROOT="$ROOT" bash -c '
    set -euo pipefail
    say() { echo "$*"; }
    . "$ROOT/scripts/e2e/e2e-kind-outside.sh"
    '"$1" 2>&1)"
  rc=$?
}

outside 'outside_up kc fake-github:x; cp -r "$(dirname "$MICOLD_E2E_OUTSIDE_CA")" "'"$work"'/kept"; echo "ca=$MICOLD_E2E_OUTSIDE_CA"'
check "the stand-ins start" '[ "$rc" = 0 ]' || true
[ "$rc" = 0 ] || printf '%s\n' "$out" | sed -n 1,5p
for a in 203.0.113.10 172.31.255.10 192.168.255.10 100.64.0.10 169.254.169.254; do
  check "$a is an address of the container" 'grep -qF "$a" < <(grep -E "^run .*ip addr add" "$calls")'
  check "the node has a route to $a by the container" 'grep -qx "exec kc-control-plane ip route replace $a/32 via 172.18.0.9" "$calls"'
done
check "the container is on kind's network, with the policy environment's nginx" 'grep -qE "^run .*--network kind .*nginx-unprivileged:1.29-alpine" "$calls"'
check "the fake GitHub is in the same network namespace and listens on its loopback" 'grep -qE "^run .*--network container:[a-z0-9-]+kc .*fake-github:x --listen 127\.0\.0\.1:" "$calls"'
conf="$work/kept/nginx.conf"
for l in "443 ssl" 80 8443; do check "the server listens on $l" 'grep -qE "listen +$l;" "$conf"'; done
port="$(sed -n 's/.*--listen 127\.0\.0\.1:\([0-9]*\).*/\1/p' "$calls" | sed -n 1p)"
check "443 goes to the fake GitHub's port" '[ -n "$port" ] && grep -qF "proxy_pass http://127.0.0.1:$port;" "$conf"'
check "the exported CA signed a certificate for 203.0.113.10" \
  'openssl verify -CAfile "$work/kept/ca.crt" -verify_ip 203.0.113.10 "$work/kept/tls.crt" >/dev/null 2>&1'
check "the CA's own key is not kept" '! grep -q "ca.key" < <(ls "$work/kept")'

STUB_SILENT=1 outside 'outside_up kc fake-github:x'
check "a stand-in that does not answer fails the run" '[ "$rc" != 0 ] && grep -qi "did not answer" <<<"$out"'

outside 'outside_up kc fake-github:x; d="$(dirname "$MICOLD_E2E_OUTSIDE_CA")"; : >"$CALLS"; outside_down kc; [ ! -e "$d" ] && echo gone'
check "outside_down removes both containers, the routes and the certificates" \
  '[ "$rc" = 0 ] && [ "$(grep -c "^rm -f " "$calls")" -ge 1 ] && grep -q "outside-kc" < <(grep "^rm -f " "$calls") && grep -q "outside-git-kc" < <(grep "^rm -f " "$calls") && [ "$(grep -c "ip route del " "$calls")" = 5 ] && grep -qx gone <<<"$out"'
outside 'outside_down kc'
check "outside_down before outside_up does nothing wrong" '[ "$rc" = 0 ]'

echo
[ "$failures" -eq 0 ] || { echo "e2e-kind-outside: $failures of $cases check(s) failed"; exit 1; }
echo "e2e-kind-outside: all $cases checks passed"
