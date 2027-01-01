#!/usr/bin/env bash
# #2395: scripts/dev/test-env.sh, the cargo runner that hides a Micold session's daemon, task and git
# credential variables from test executables, and its wiring (.cargo/config.toml, run-unprivileged.sh,
# the CI test step's markers).
set -uo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
runner="$root/scripts/dev/test-env.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fail=0
ok() { if eval "$2"; then echo "ok - $1"; else echo "not ok - $1"; fail=1; fi; }

session=(GH_TOKEN GITHUB_TOKEN GH_HOST GH_ENTERPRISE_TOKEN GITHUB_ENTERPRISE_TOKEN
  GIT_ASKPASS GIT_SSH_COMMAND GIT_SSL_CAINFO GIT_TERMINAL_PROMPT GIT_CONFIG GIT_CONFIG_COUNT GIT_CONFIG_KEY_7
  GIT_CONFIG_VALUE_7 GIT_CONFIG_GLOBAL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME
  GIT_COMMITTER_EMAIL MICOLD_DAEMON_CONFIG MICOLD_GIT_FALLBACK_HELPERS MICOLD_GIT_CREDENTIAL_ROOT
  MICOLD_GIT_IDENTITY_MISSING MICOLD_TASK_ID MICOLD_TASK_HOST MICOLD_TASK_SOCK
  MICOLD_STATUS_RELAY MICOLD_ORCHESTRATOR_SOCKET MICOLD_KUBERNETES_POD MICOLD_TOOLS_BINDING
  COPILOT_CUSTOM_INSTRUCTIONS_DIRS)
kept=(MICOLD_TEST_POSTGRES_URL MICOLD_REQUIRE_POSTGRES MICOLD_E2E MICOLD_LOG MICOLD_SESSION_CWD CI)

set_all=()
for v in "${session[@]}"; do set_all+=("$v=micold-marker"); done
for v in "${kept[@]}"; do set_all+=("$v=kept"); done

# A test executable is `<name>-<16 hex digits>`; anything else is a program `cargo run` starts.
ln -s "$(command -v sh)" "$work/probe-0123456789abcdef"
ln -s "$(command -v sh)" "$work/micold-daemon"

out="$(env "${set_all[@]}" "$runner" "$work/probe-0123456789abcdef" -c env)"
ok "a test executable sees no session variable" 'grep -qx CI=kept <<<"$out" && ! grep -q micold-marker <<<"$out"'
for v in "${kept[@]}"; do ok "a test executable keeps $v" 'grep -qx "$v=kept" <<<"$out"'; done
mkdir "$work/rustdoctestAb12"
ln -s "$(command -v sh)" "$work/rustdoctestAb12/rust_out"
out="$(env "${set_all[@]}" "$runner" "$work/rustdoctestAb12/rust_out" -c env)"
ok "a doctest sees no session variable" 'grep -qx CI=kept <<<"$out" && ! grep -q micold-marker <<<"$out"'
out="$(env "${set_all[@]}" "$runner" "$work/micold-daemon" -c env)"
ok "a program that is not a test keeps them" '[ "$(grep -c micold-marker <<<"$out")" -eq "${#session[@]}" ]'
"$runner" "$work/probe-0123456789abcdef" -c 'exit 3'
ok "the exit code is the executable's" '[ $? -eq 3 ]'
out="$("$runner" "$work/probe-0123456789abcdef" -c 'echo "$1|$2"' x 'a b' c)"
ok "arguments pass through unchanged" '[ "$out" = "a b|c" ]'

out="$(env "${set_all[@]}" bash -c '. "$1"; env' _ "$runner")"
ok "sourced, it only removes them" 'grep -qx CI=kept <<<"$out" && ! grep -q micold-marker <<<"$out"'

ok "cargo runs test executables through it" \
  'grep -qx "runner = \[\"scripts/dev/test-env.sh\"\]" < <(grep -A2 -F "[target.'"'"'cfg(unix)'"'"']" "$root/.cargo/config.toml")'
ok "the root-container runner removes them too" 'grep -q "test-env.sh" "$root/scripts/dev/run-unprivileged.sh"'
step="$(awk '/- name: Test \(selected crates, with coverage\)/{f=1;next} f&&/- name:/{exit} f' "$root/.github/workflows/ci.yml")"
for v in GH_TOKEN GITHUB_TOKEN GH_HOST GIT_ASKPASS GIT_SSH_COMMAND GIT_AUTHOR_NAME MICOLD_GIT_IDENTITY_MISSING GIT_CONFIG_COUNT MICOLD_DAEMON_CONFIG MICOLD_TASK_SOCK; do
  ok "CI runs the tests with a marker in $v" 'grep -qE "^ +$v: .*(micold-marker|\"1\")" <<<"$step"'
done

# #3510: a test executable never starts an AI CLI the host has installed. Each one found on PATH is
# shadowed by one that refuses; one that is not installed stays absent.
clis="$(grep -A1 -E "fn command\(&self\) -> &'static str" "$root/crates/micold-core/src/sessions/provider.rs" |
  sed -nE 's/^ +"([a-z]+)"$/\1/p' | sort -u)"
ok "the providers name their programs" '[ "$(wc -l <<<"$clis")" -ge 6 ]'
mkdir "$work/installed" "$work/tools"
for tool in bash env sh; do ln -s "$(command -v "$tool")" "$work/tools/$tool"; done
for cli in $clis; do
  printf '#!/bin/sh\necho started >>"%s"\n' "$work/started" >"$work/installed/$cli"
  chmod +x "$work/installed/$cli"
done
for cli in $clis; do
  PATH="$work/installed:$work/tools" "$runner" "$work/probe-0123456789abcdef" -c "$cli --resume x" 2>/dev/null
  ok "a test executable cannot start an installed $cli" '[ $? -ne 0 ] && [ ! -e "$work/started" ]'
  PATH="$work/tools" "$runner" "$work/probe-0123456789abcdef" -c "command -v $cli" >/dev/null
  ok "$cli stays absent where it is not installed" '[ $? -ne 0 ]'
done
PATH="$work/installed:$work/tools" bash -c '. "$1"; claude' _ "$runner" 2>/dev/null
ok "sourced, it shadows them too" '[ $? -ne 0 ] && [ ! -e "$work/started" ]'

exit "$fail"
