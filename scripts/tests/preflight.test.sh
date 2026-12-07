#!/usr/bin/env bash
# Drives scripts/autopilot/preflight.sh (#1441) with a PATH of stand-in tools, so what is checked is
# the decision: every missing piece is named at once, and a healthy environment passes.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
SCRIPT="$PWD/scripts/autopilot/preflight.sh"
BASH_BIN="$(command -v bash)"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n' "$1"
  [ $# -gt 1 ] && printf '      %s\n' "$2"
  failures=$((failures + 1))
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Stand-in tool: prints nothing, exits 0.
ok_tool() { printf '#!/bin/sh\nexit 0\n' >"$work/bin/$1"; chmod +x "$work/bin/$1"; }
# Stand-in git: ls-remote prints $LS_ERR and fails when set; config user.email prints $EMAIL.
stand_git() {
  cat >"$work/bin/git" <<'STANDIN'
#!/bin/sh
case "$1" in
  ls-remote) [ -z "${LS_ERR:-}" ] || { echo "$LS_ERR" >&2; exit 128; } ;;
  config) case "$*" in *user.name*) printf '%s' "${NAME-n}" ;; *) printf '%s' "${EMAIL:-}" ;; esac ;;
  remote) echo "${REMOTE:-https://example.com/o/r.git}" ;;
esac
exit 0
STANDIN
  chmod +x "$work/bin/git"
}
healthy() { # rebuild the bin dir with every tool present
  rm -rf "$work/bin"; mkdir -p "$work/bin"
  for t in gh mise cargo python3; do ok_tool "$t"; done
  stand_git
}
# Use a PATH with only the stand-ins and the few system tools the script needs (grep).
mkdir -p "$work/sys"
ln -s "$(command -v grep)" "$work/sys/grep"
run() { env -i PATH="$work/bin:$work/sys" HOME="$work" EMAIL="${EMAIL-me@x.y}" LS_ERR="${LS_ERR:-}" \
  NAME="${NAME-n}" MICOLD_GIT_IDENTITY_MISSING="${NOTICE:-}" REMOTE="${REMOTE:-}" PREFLIGHT_NEED_LSP="${NEED_LSP:-}" "$BASH_BIN" "$SCRIPT" 2>&1 || true; }
has() { printf '%s\n' "$out" | grep -qF -- "$1"; }

healthy
out="$(run)"
if has PREFLIGHT-OK; then pass "healthy environment passes"; else fail "healthy environment passes" "$out"; fi

rm "$work/bin/gh" "$work/bin/cargo"
out="$(run)"
if has PREFLIGHT-FAILED && has "missing tools: gh cargo"; then pass "names every missing tool at once"; else fail "names every missing tool at once" "$out"; fi

healthy; out="$(NEED_LSP=1 run)"
if has "rust-analyzer"; then pass "rust-analyzer required when LSP is"; else fail "rust-analyzer required when LSP is" "$out"; fi

healthy; out="$(EMAIL= run)"
if has "user.email is not set"; then pass "missing git email named"; else fail "missing git email named" "$out"; fi

healthy
out="$(LS_ERR='Host key verification failed.' REMOTE='git@github.com:o/r.git' run)"
if has "Host key verification failed" && has "HTTPS rewrite or credential helper"; then
  pass "host key failure on git@ remote blames the missing rewrite, not SSH"
else fail "host key failure on git@ remote blames the missing rewrite, not SSH" "$out"; fi

healthy; printf '#!/bin/sh\nexit 1\n' >"$work/bin/gh"
out="$(run)"
if has "gh is not authenticated"; then pass "unauthenticated gh named"; else fail "unauthenticated gh named" "$out"; fi

# Stand-in mise: `trust --show` lists an ancestor line and the repo's own line (as ~ paths).
stand_mise() { # <parent state> <repo state>
  printf '#!/bin/sh\necho "~/parent: %s"\necho "%s: %s"\n' "$1" "${PWD/#$HOME/\~}" "$2" >"$work/bin/mise"
  chmod +x "$work/bin/mise"
}
run_here() { env -i PATH="$work/bin:$work/sys" HOME="$HOME" EMAIL=me@x.y PWD="$PWD" "$BASH_BIN" "$SCRIPT" 2>&1 || true; }

healthy; stand_mise untrusted trusted
out="$(run_here)"
if has PREFLIGHT-OK; then pass "untrusted parent mise config does not fail"; else fail "untrusted parent mise config does not fail" "$out"; fi

healthy; stand_mise trusted untrusted
out="$(run_here)"
if has PREFLIGHT-FAILED && has "mise config is untrusted"; then pass "untrusted repo mise config fails"; else fail "untrusted repo mise config fails" "$out"; fi


healthy; out="$(NAME= run)"
if has "user.name is not set"; then pass "missing git name named"; else fail "missing git name named" "$out"; fi

healthy; out="$(EMAIL= NOTICE='set the project git identity' run)"
if has "user.email is not set: set the project git identity"; then pass "daemon notice printed with the missing email"; else fail "daemon notice printed with the missing email" "$out"; fi

healthy; out="$(NAME= NOTICE='set the project git identity' run)"
if has "user.name is not set: set the project git identity"; then pass "daemon notice printed with the missing name"; else fail "daemon notice printed with the missing name" "$out"; fi

[ "$failures" -eq 0 ]
