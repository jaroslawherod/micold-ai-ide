#!/usr/bin/env bash
# Drives scripts/autopilot/preflight.sh (#1441) with a PATH of stand-in tools, so what is checked is
# the decision: every missing piece is named at once, and a healthy environment passes.

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
REAL_LIST="$PWD/scripts/checks/image-binaries.list"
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

# The script under test runs from a copy beside a list of its own (it resolves the list relative to
# itself), so a case can swap the list.
mkdir -p "$work/tree/scripts/autopilot" "$work/tree/scripts/checks"
cp "$PWD/scripts/autopilot/preflight.sh" "$work/tree/scripts/autopilot/preflight.sh"
SCRIPT="$work/tree/scripts/autopilot/preflight.sh"
use_list() { cp "${1:-$REAL_LIST}" "$work/tree/scripts/checks/image-binaries.list"; }
use_list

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
  for t in gh mise cargo python3 jq uptime; do ok_tool "$t"; done
  stand_git
}
# Use a PATH with only the stand-ins and the few system tools the script needs (grep).
mkdir -p "$work/sys"
ln -s "$(command -v grep)" "$work/sys/grep"
run() { env -i PATH="$work/bin:$work/sys" HOME="$work" EMAIL="${EMAIL-me@x.y}" LS_ERR="${LS_ERR:-}" \
  NAME="${NAME-n}" MICOLD_GIT_IDENTITY_MISSING="${NOTICE:-}" REMOTE="${REMOTE:-}" PREFLIGHT_NEED_LSP="${NEED_LSP:-}" \
  GIT_AUTHOR_NAME="${ENV_NAME:-}" GIT_COMMITTER_NAME="${ENV_NAME:-}" GIT_AUTHOR_EMAIL="${ENV_EMAIL:-}" GIT_COMMITTER_EMAIL="${ENV_EMAIL:-}" "$BASH_BIN" "$SCRIPT" 2>&1 || true; }
run_here() { env -i PATH="$work/bin:$work/sys" HOME="$HOME" EMAIL=me@x.y PWD="$PWD" "$BASH_BIN" "$SCRIPT" 2>&1 || true; }
has() { printf '%s\n' "$out" | grep -qF -- "$1"; }

healthy
out="$(run)"
if has PREFLIGHT-OK; then pass "healthy environment passes"; else fail "healthy environment passes" "$out"; fi

# --- missing tools: one line each (#2247, FR-007)
count() { printf '%s\n' "$out" | grep -cF -- "$1" || true; }

healthy; rm "$work/bin/gh" "$work/bin/jq" "$work/bin/uptime"
out="$(run)"
if has PREFLIGHT-FAILED && [ "$(count 'missing tool')" = 3 ] && [ "$(count 'missing tool gh:')" = 1 ] \
  && [ "$(count 'missing tool jq:')" = 1 ] && [ "$(count 'missing tool uptime:')" = 1 ] \
  && [ "$(count 'install:')" = 3 ] && [ "$(count 'missing tools:')" = 0 ]; then
  pass "three missing tools give three lines, each once with an install hint"
else fail "three missing tools give three lines, each once with an install hint" "$out"; fi
if [ "$(printf '%s\n' "$out" | grep -c '^  - ')" = 3 ]; then pass "no follow-on problem beside the three lines"
else fail "no follow-on problem beside the three lines" "$out"; fi
# the uptime line names the session probe, not the deleted supervisor.sh load check (#2449)
if printf '%s\n' "$out" | grep -F 'missing tool uptime:' | grep -qF 'local-stack-session-probe.sh' \
  && ! printf '%s\n' "$out" | grep -F 'missing tool uptime:' | grep -qF 'supervisor.sh'; then
  pass "the uptime line names the session probe, not supervisor.sh"
else fail "the uptime line names the session probe, not supervisor.sh" "$out"; fi
code=0; env -i PATH="$work/bin:$work/sys" HOME="$work" EMAIL=me@x.y "$BASH_BIN" "$SCRIPT" >/dev/null 2>&1 || code=$?
if [ "$code" = 1 ]; then pass "missing tools exit 1"; else fail "missing tools exit 1" "exit $code"; fi

# mise missing, cargo present: the mise line only, no trust line.
healthy; rm "$work/bin/mise"
out="$(run_here)"
if has "missing tool mise:" && has "mise run" && ! has "untrusted" && ! has "missing tool cargo"; then
  pass "mise missing: its line says what it is for, no mise.toml or cargo line follows"
else fail "mise missing: its line says what it is for, no mise.toml or cargo line follows" "$out"; fi

# mise present, cargo absent: mise installs it, so no cargo line.
healthy; rm "$work/bin/cargo"
out="$(run)"
if has PREFLIGHT-OK && ! has "missing tool cargo"; then pass "cargo absent with mise present gives no cargo line"
else fail "cargo absent with mise present gives no cargo line" "$out"; fi

# A malformed session field is no session row; blank and comment lines require nothing.
healthy
printf 'nosuchtool daemon sesion\nnosuchtool2 session daemon\nnosuchtool3 daemon session extra\n' >"$work/l"
use_list "$work/l"
out="$(run)"
if has PREFLIGHT-OK; then pass "a malformed session field is not a session row"; else fail "a malformed session field is not a session row" "$out"; fi
printf '# header\n\n   \n# nosuchtool daemon session\ngit daemon session # why\n' >"$work/l"
use_list "$work/l"
out="$(run)"
if has PREFLIGHT-OK && ! has "missing tool"; then pass "blank and comment lines require no tool"; else fail "blank and comment lines require no tool" "$out"; fi
printf 'nosuchtool daemon session\n' >"$work/l"
use_list "$work/l"
out="$(run)"
if has "missing tool nosuchtool:" && has "install:"; then pass "a session row without a hint entry still gets a generic hint"
else fail "a session row without a hint entry still gets a generic hint" "$out"; fi
use_list

# #2282: jq only in $HOME/.cargo/bin (HOME is $work), not on PATH: the preflight passes.
healthy; mkdir -p "$work/.cargo/bin"; mv "$work/bin/jq" "$work/.cargo/bin/jq"
out="$(run)"
if has PREFLIGHT-OK; then pass "jq in \$HOME/.cargo/bin counts"; else fail "jq in \$HOME/.cargo/bin counts" "$out"; fi
if has "PREFLIGHT-PATH" && has "$work/.cargo/bin"; then pass "off-PATH tool: prints the export line for the caller"; else fail "off-PATH tool: prints the export line for the caller" "$out"; fi
# Same for a mise shim.
rm -rf "$work/.cargo"
healthy; mkdir -p "$work/.local/share/mise/shims"; mv "$work/bin/jq" "$work/.local/share/mise/shims/jq"
out="$(run)"
if has PREFLIGHT-OK; then pass "jq in the mise shims dir counts"; else fail "jq in the mise shims dir counts" "$out"; fi
rm -rf "$work/.cargo" "$work/.local"
# Missing everywhere: says where it looked.
healthy; rm "$work/bin/jq"; out="$(run)"
if has "missing tool jq" && has "$work/.cargo/bin"; then pass "missing tool names where it looked"; else fail "missing tool names where it looked" "$out"; fi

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

# #2342: the daemon delivers the project author as GIT_AUTHOR_*/GIT_COMMITTER_* with no git config.
healthy; out="$(NAME= EMAIL= ENV_NAME='A B' ENV_EMAIL=a@b.c run)"
if has PREFLIGHT-OK; then pass "identity from GIT_AUTHOR/COMMITTER env counts as set"; else fail "identity from GIT_AUTHOR/COMMITTER env counts as set" "$out"; fi

healthy; out="$(NAME= EMAIL= ENV_NAME='A B' run)"
if has "user.email is not set" && ! has "user.name is not set"; then pass "env name alone leaves the email missing"; else fail "env name alone leaves the email missing" "$out"; fi

[ "$failures" -eq 0 ]
