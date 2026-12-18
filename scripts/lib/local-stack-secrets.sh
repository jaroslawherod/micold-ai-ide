# shellcheck shell=bash
# The local stack's generated secrets (#2657, FR-004, plan Design 3). Sourced by local-stack-kind.sh.
# Made once into <data>/secrets (0700 directory, 0600 files) so a recreated cluster keeps the CA and
# every daemon certificate stays valid: ca.key and ca.crt (10 years), link.key and link.crt (397 days,
# renewed, never the CA, when under 30 days remain). No value is ever an argument: the Secrets are
# applied from files or a pipe.

# secrets_init <dir>: create what is missing, renew the link certificate when it expires within 30 days.
secrets_init() {
  local d="$1" ext
  (umask 077 && mkdir -p "$d") && chmod 700 "$d" || return 1
  if [ ! -s "$d/ca.key" ] || [ ! -s "$d/ca.crt" ]; then
    (umask 077 && openssl req -x509 -newkey rsa:2048 -nodes -keyout "$d/ca.key" -out "$d/ca.crt" -days 3650 -subj "/CN=micold local CA") 2>/dev/null || return 1
    rm -f "$d/link.key" "$d/link.crt"
  fi
  if [ ! -s "$d/link.key" ] || [ ! -s "$d/link.crt" ] || ! openssl x509 -checkend 2592000 -noout -in "$d/link.crt" >/dev/null 2>&1; then
    ext="$(mktemp "$d/.link-ext.XXXXXX")"
    # The names the production e2e's link certificate carries (e2e-kind-prod.sh), in the namespace micold.
    printf 'subjectAltName=DNS:micold-orchestrator-link,DNS:micold-orchestrator-link.micold.svc,DNS:micold-orchestrator-link.micold.svc.cluster.local\n' >"$ext"
    (umask 077 && openssl req -newkey rsa:2048 -nodes -keyout "$d/link.key" -out "$d/link.csr" -subj "/CN=micold-orchestrator-link" \
      && openssl x509 -req -in "$d/link.csr" -CA "$d/ca.crt" -CAkey "$d/ca.key" -CAcreateserial -out "$d/link.crt" -days 397 -extfile "$ext") 2>/dev/null
    local rc=$?
    rm -f "$ext" "$d/link.csr"
    [ "$rc" = 0 ] || return 1
  fi
  chmod 600 "$d"/*.key "$d"/*.crt
}

# secrets_ca_sha256 <dir>: the public fingerprint daemons pin (lower-case hex).
secrets_ca_sha256() {
  openssl x509 -in "$1/ca.crt" -outform DER 2>/dev/null | openssl dgst -sha256 | sed 's/^.*= *//'
}

# secrets_apply <dir> <kubectl args...>: apply micold-ca and micold-link-tls from the files, through a pipe.
secrets_apply() {
  local d="$1"; shift
  kubectl "$@" create secret generic micold-ca --from-file=ca.key="$d/ca.key" --from-file=ca.crt="$d/ca.crt" --dry-run=client -o yaml | kubectl "$@" apply -f - || return 1
  kubectl "$@" create secret tls micold-link-tls --cert="$d/link.crt" --key="$d/link.key" --dry-run=client -o yaml | kubectl "$@" apply -f -
}

# secrets_claude_apply <dir> <kubectl args...> (#2722): when <dir>/claude-token holds Claude Code's
# long-lived token (`claude setup-token`), apply it as micold-signin-claude (key `token`), the sign-in
# a provisioned (coordinator) pod mounts and hands to Claude as CLAUDE_CODE_OAUTH_TOKEN. Prints `yes`
# when applied; prints nothing, and applies nothing, without the file.
secrets_claude_apply() {
  local d="$1"; shift
  [ -s "$d/claude-token" ] || return 0
  chmod 600 "$d/claude-token"
  kubectl "$@" create secret generic micold-signin-claude --from-file=token="$d/claude-token" --dry-run=client -o yaml | kubectl "$@" apply -f - >/dev/null || return 1
  echo yes
}
