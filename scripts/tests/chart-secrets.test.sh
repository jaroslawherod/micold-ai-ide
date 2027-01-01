#!/usr/bin/env bash
# Secrets as files in the micold chart (#1740 M2: FR-008, FR-009, US3-1, US3-4): the config's
# subtable ordering, the CA seed init container, read-only Secret mounts, no secret value in any
# render, and the schema rules that reject a plain secret or a missing Secret. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

cat >"$work/secrets.yaml" <<'YAML'
orchestrator:
  api: {enabled: true, bindAll: true}
  auth:
    secret: auth-secrets
    bootstrapCodeFile: /etc/micold/auth/bootstrap-code
    config: |
      callback_url = "https://micold.example/auth/callback"

      [auth.providers.github]
      client_id = "id"
      client_secret_file = "/etc/micold/auth/github-secret"
  signingKey: {secret: signing-keys}
  ca: {secret: ca-secret}
  enroll: {enabled: true}
link:
  enabled: true
  tls: {secret: link-tls}
YAML
S=(-f "$work/secrets.yaml")

if render s "${S[@]}"; then
  f="$work/s.yaml"
  # The subtable ordering: the keys of [auth] precede the providers' subtables.
  cfg="$(awk '/daemon.toml: \|/{p=1} p' "$f")"
  order="$(printf '%s\n' "$cfg" | grep -nE '^ *(signing_key_file|bootstrap_code_file|\[auth\.providers\.github\]|\[link_listener\])' | sed 's/^\([0-9]*\): */\1 /')"
  line() { printf '%s\n' "$order" | grep -F -- "$1" | sed -n 1p | cut -d' ' -f1; }
  sk="$(line signing_key_file)"; bc="$(line bootstrap_code_file)"; pr="$(line '[auth.providers.github]')"; ll="$(line '[link_listener]')"
  if [ -n "$sk" ] && [ -n "$bc" ] && [ -n "$pr" ] && [ "$sk" -lt "$pr" ] && [ "$bc" -lt "$pr" ]; then
    ok "signing_key_file and bootstrap_code_file render before the provider subtables"
  else
    fail "signing_key_file and bootstrap_code_file render before the provider subtables (sk=$sk bc=$bc pr=$pr)"
  fi
  if [ -n "$ll" ] && [ -n "$pr" ] && [ "$ll" -gt "$pr" ]; then ok "[link_listener] is a separate table after [auth]"; else fail "[link_listener] is a separate table after [auth] (ll=$ll pr=$pr)"; fi
  check "signing_key_file names the mounted file" "$f" 'signing_key_file = "/etc/micold/signing/signing-key\.pem"'
  check "link listener binds 8443" "$f" 'listen = "0\.0\.0\.0:8443"'
  check "link listener cert and key come from the mounted Secret" "$f" 'cert_file = "/etc/micold/link-tls/tls\.crt"'
  check "link listener client CA is the orchestrator CA" "$f" 'client_ca_file = "/var/lib/micold/ca/ca\.crt"'
  check "ca-seed init container" "$f" '^ +- name: ca-seed$'
  awk '/^        - name: ca-seed$/{p=1;next} p&&/^        - name: /{exit} p' "$f" >"$work/seed.txt"
  check "ca-seed runs as 65532" "$work/seed.txt" '^ +runAsUser: 65532$'
  check "ca-seed sets the key to 0600" "$work/seed.txt" 'chmod 0?600 .*ca\.key'
  check "ca-seed sets the certificate to 0644" "$work/seed.txt" 'chmod 0?644 .*ca\.crt'
  check "ca-seed makes the directory 0700" "$work/seed.txt" 'chmod 0?700 '
  check "ca-seed deletes server.crt and server.key" "$work/seed.txt" 'rm -f .*server\.crt.*server\.key'
  check "ca-seed mounts the CA Secret" "$work/seed.txt" 'mountPath: /etc/micold/ca-seed'
  check "signing key Secret mounts at /etc/micold/signing" "$f" 'mountPath: /etc/micold/signing'
  check "link TLS Secret mounts at /etc/micold/link-tls" "$f" 'mountPath: /etc/micold/link-tls'
  # defaultMode renders as written (0400); accept the decimal 256 too.
  for v in auth-secrets signing-key; do
    awk -v want="        - name: $v" '$0 == want { p = 1; print; next } p && /^        - name: / { exit } p' "$f" >"$work/vol-$v.txt"
    check "$v Secret volume is 0400" "$work/vol-$v.txt" '^ +defaultMode: (0400|256)$'
  done
  # Every secret-backed mount is read-only.
  mounts="$(grep -cE 'mountPath: /etc/micold/(auth|signing|link-tls|ca-seed)$' "$f")"
  ro="$(grep -A1 -E 'mountPath: /etc/micold/(auth|signing|link-tls|ca-seed)$' "$f" | grep -c 'readOnly: true')"
  if [ "$mounts" -ge 4 ] && [ "$mounts" = "$ro" ]; then ok "every Secret mount is read-only"; else fail "every Secret mount is read-only ($ro of $mounts)"; fi
  refute "no Secret value in the render (Secrets are referenced by name)" "$f" '^kind: Secret$'
else
  fail "the secrets values render ($(cat "$work/s.err"))"
fi

# The default render has no ca-seed and no [link_listener].
render d
refute "defaults have no ca-seed" "$work/d.yaml" 'ca-seed'
refute "defaults have no [link_listener]" "$work/d.yaml" 'link_listener'

# The schema rejects what would put a secret in values or leave the link without its files.
rejects "a plain client secret in the auth config is refused" plain 'auth/config' \
  --set-string orchestrator.auth.config='[auth.providers.github]
client_secret = "hunter2"'
rejects "an inline client secret in a table is refused" inline 'auth/config' \
  --set-string orchestrator.auth.config='[auth.providers.github]
github = { client_secret = "hunter2" }'
rejects "a plain signing key value is refused" plainkey 'pem|additional|signingKey' \
  --set-string orchestrator.signingKey.pem=hunter2
rejects "link.enabled without ca.secret is refused" nocalink 'ca' \
  --set link.enabled=true --set link.tls.secret=t
rejects "link.enabled without a link TLS Secret is refused" notls 'tls' \
  --set link.enabled=true --set orchestrator.ca.secret=c
rejects "enroll without ca.secret or persistence is refused" noenroll 'ca|persistence' \
  --set orchestrator.enroll.enabled=true --set state.persistence.enabled=false
rejects "bootstrapCodeFile under /etc/micold/auth without auth.secret is refused" nobootstrap 'auth|secret' \
  --set orchestrator.auth.bootstrapCodeFile=/etc/micold/auth/bootstrap-code

# A persistent data volume alone is enough for enrollment (the CA is generated and kept).
if render enrollpv --set orchestrator.enroll.enabled=true; then ok "enroll with persistence and no ca.secret renders"; else fail "enroll with persistence and no ca.secret renders ($(cat "$work/enrollpv.err"))"; fi

# The in-cluster daemon example (#1740 M5, T041, FR-012, US6-1): a StatefulSet that enrolls with a token
# from a Secret and the CA fingerprint from a ConfigMap key, links through the in-cluster link
# Service, and never mounts the CA key.
ex="$ROOT/deploy/examples/daemon-statefulset.yaml"
if [ -f "$ex" ]; then ok "the daemon example exists"; else fail "the daemon example exists ($ex)"; fi
if [ -f "$ex" ] && ! grep -q 'ca\.key' "$ex"; then ok "the daemon example never names ca.key"; else fail "the daemon example never names ca.key"; fi
if [ -f "$ex" ] && grep -q 'kind: StatefulSet' "$ex" && grep -q -- '--ca-sha256' "$ex" \
  && grep -q 'key: daemonExample.caSha256' "$ex" && grep -q -- '--token-file' "$ex"; then
  ok "the daemon example enrolls with a token file and the pinned CA fingerprint"
else fail "the daemon example enrolls with a token file and the pinned CA fingerprint"; fi
if [ -f "$ex" ] && grep -qE 'url = "https://[a-z-]+-orchestrator-link\.[^ ]*\.svc:8443"' "$ex" \
  && grep -q 'ghcr.io/jaroslawherod/micold-daemon:' "$ex"; then
  ok "the daemon example links through the in-cluster link Service and names the daemon image"
else fail "the daemon example links through the in-cluster link Service and names the daemon image"; fi
if [ -f "$ex" ] && ! grep -qE '(token|password|secret)[A-Za-z]*: *[A-Za-z0-9+/=]{16,}$' "$ex"; then ok "the daemon example holds no secret value"; else fail "the daemon example holds no secret value"; fi

finish chart-secrets
