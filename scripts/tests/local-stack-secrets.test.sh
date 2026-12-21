#!/usr/bin/env bash
# scripts/lib/local-stack-secrets.sh (#2657 T009): modes, persistence across runs, renewal that keeps the CA.
set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
. "$ROOT/scripts/lib/local-stack-secrets.sh"
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
d="$tmp/secrets"
secrets_init "$d" && pass "secrets_init creates the CA and the link certificate" || fail "secrets_init failed"
[ "$(stat -c %a "$d")" = 700 ] && [ "$(stat -c %a "$d/ca.key")" = 600 ] && [ "$(stat -c %a "$d/link.key")" = 600 ] && pass "0700 directory, 0600 files" || fail "modes: $(stat -c '%a %n' "$d" "$d"/*)"
ca="$(cat "$d/ca.crt")"; link="$(cat "$d/link.crt")"; sha="$(secrets_ca_sha256 "$d")"
secrets_init "$d"
[ "$(cat "$d/ca.crt")" = "$ca" ] && [ "$(cat "$d/link.crt")" = "$link" ] && pass "a rerun keeps both certificates" || fail "a rerun regenerated a certificate"
[ "${#sha}" = 64 ] && [ "$sha" = "$(secrets_ca_sha256 "$d")" ] && pass "the CA fingerprint is 64 hex characters and stable" || fail "fingerprint '$sha'"
openssl verify -CAfile "$d/ca.crt" "$d/link.crt" >/dev/null 2>&1 && pass "the link certificate chains to the CA" || fail "link certificate does not verify"
# Expiring link certificate: renewed under the same CA.
openssl req -newkey rsa:2048 -nodes -keyout "$d/link.key" -out "$tmp/l.csr" -subj "/CN=x" 2>/dev/null
openssl x509 -req -in "$tmp/l.csr" -CA "$d/ca.crt" -CAkey "$d/ca.key" -CAcreateserial -out "$d/link.crt" -days 5 2>/dev/null
old="$(cat "$d/link.crt")"
secrets_init "$d"
[ "$(cat "$d/link.crt")" != "$old" ] && [ "$(cat "$d/ca.crt")" = "$ca" ] && openssl x509 -checkend 2592000 -noout -in "$d/link.crt" >/dev/null && pass "a link certificate under 30 days is renewed, the CA is not" || fail "renewal"
# A regenerated CA reissues the link certificate under it (a kept link.crt would not verify).
rm -f "$d/ca.key" "$d/ca.crt"
secrets_init "$d"
[ "$(cat "$d/ca.crt")" != "$ca" ] && openssl verify -CAfile "$d/ca.crt" "$d/link.crt" >/dev/null 2>&1 && pass "a new CA reissues the link certificate under it" || fail "the link certificate does not verify against the regenerated CA"
# The link certificate lives 397 days (renewed under 30 days left): its end date is 397 days out, within a day.
LINK_DAYS=397 TOLERANCE_S=86400
end="$(date -d "$(openssl x509 -enddate -noout -in "$d/link.crt" | cut -d= -f2)" +%s)"
want=$(( $(date +%s) + LINK_DAYS * 86400 ))
[ "$end" -ge $((want - TOLERANCE_S)) ] && [ "$end" -le $((want + TOLERANCE_S)) ] && pass "the link certificate lives $LINK_DAYS days" || fail "link certificate end $end, want $want +- $TOLERANCE_S"
# #2722: the Claude token becomes micold-signin-claude only when saved; its value is never an argument.
mkdir -p "$tmp/bin"
cat >"$tmp/bin/kubectl" <<'K'
#!/usr/bin/env bash
echo "$*" >>"$KLOG"
case " $* " in *" apply "*) cat >>"$KLOG.stdin" ;; *) echo "kind: Secret" ;; esac
K
chmod +x "$tmp/bin/kubectl"
export KLOG="$tmp/klog"
out="$(PATH="$tmp/bin:$PATH" secrets_claude_apply "$d" --context c -n micold)"
[ -z "$out" ] && [ ! -e "$KLOG" ] && pass "no saved Claude token: nothing applied" || fail "applied without a token: '$out'"
printf 'sk-ant-oat-secret\n' >"$d/claude-token"
out="$(PATH="$tmp/bin:$PATH" secrets_claude_apply "$d" --context c -n micold)"
[ "$out" = yes ] && grep -q 'create secret generic micold-signin-claude --from-file=token=' "$KLOG" && pass "a saved Claude token is applied as micold-signin-claude" || fail "claude secret: '$out' $(cat "$KLOG" 2>/dev/null)"
grep -q sk-ant-oat-secret "$KLOG" && fail "the token value was an argument" || pass "the token value is never an argument"
[ "$(stat -c %a "$d/claude-token")" = 600 ] && pass "the token file is 0600" || fail "token file mode $(stat -c %a "$d/claude-token")"
exit "$failures"
