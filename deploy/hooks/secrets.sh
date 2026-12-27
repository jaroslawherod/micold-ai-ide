#!/usr/bin/env bash
# The Secrets the micold chart names but does not make (#2913, a helmfile hook). No value is ever an argument
# or printed: kubectl reads files.
#   secrets.sh <kube context> <namespace> <kind> <directory>
#     auth    micold-auth (OAuth client secrets, bootstrap code): one key per file of <directory>/auth
#     ca      micold-ca and micold-link-tls from <directory>; with no directory, a random CA unless both exist
#     claude  micold-signin-claude from <directory>/claude-token, when that file is there
set -euo pipefail
context="$1" ns="$2" kind="$3" dir="${4:-}"
# shellcheck source=../../scripts/lib/local-stack-secrets.sh
. "$(cd "$(dirname "$0")/../.." && pwd)/scripts/lib/local-stack-secrets.sh"
target=(--context "$context" -n "$ns")

case "$kind" in
  auth)
    [ -d "$dir/auth" ] || { echo "secrets: no directory $dir/auth with the files of micold-auth" >&2; exit 1; }
    kubectl "${target[@]}" create secret generic micold-auth --from-file="$dir/auth" --dry-run=client -o yaml |
      kubectl "${target[@]}" apply -f -
    ;;
  ca)
    if [ -z "$dir" ]; then
      ! kubectl "${target[@]}" get secret micold-ca micold-link-tls >/dev/null 2>&1 || exit 0
      dir="$(mktemp -d "${TMPDIR:-/tmp}/micold-ca-XXXXXX")"
      trap 'rm -rf "$dir"' EXIT
    fi
    secrets_init "$dir" "$ns" || { echo "secrets: cannot make the CA and the link certificate (is openssl working?)" >&2; exit 1; }
    secrets_apply "$dir" "${target[@]}"
    ;;
  claude) secrets_claude_apply "$dir" "${target[@]}" >/dev/null ;;
  *) echo "secrets: unknown kind '$kind' (auth, ca or claude)" >&2; exit 2 ;;
esac
