#!/usr/bin/env bash
# Drift test for the session tool list (#2247, FR-005, FR-006): `scripts/checks/image-binaries.list` rows
# tagged `session` (`<binary> <image> session`) are the tools a session in the daemon image needs for
# `scripts/autopilot/*.sh`. Forward: each tool of a fixed set (git gh jq python3 mise cargo uptime) that
# a script mentions as a whole word on a non-comment line, and each name in preflight.sh's
# `required=(...)` / `required+=(...)` lines, is a `session` row or on the allow-list below. Reverse: every
# `session` row is mentioned by some script. A malformed row (a misspelt or misplaced `session`) is
# rejected. Matching is by whole word, with no command-position parsing: it can over-match (a string, a
# jq field), which only weakens the reverse check, never fails the forward one.
#
# Hint table: every `session` row needs an entry in preflight.sh's hint() (a line `<tool>) reason=...`),
# so its missing-tool line says what needs the tool and how to get it (research R6).
#
# Outside the checked set, by design: coreutils/POSIX tools of the base image (awk sed grep tr paste wc
# sort nproc), host-only `sysctl` and `vm_stat`, `timeout` and `shellcheck`.
#
# Allow-list (tool, reason), tools a script uses that are no `session` row:
ALLOW=("rust-analyzer:optional, the preflight requires it only with PREFLIGHT_NEED_LSP=1")

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
FIXED=(git gh jq python3 mise cargo uptime)

# session_rows <list>: prints the binary of each `session` row; exit 1 and a message on a malformed row.
session_rows() {
  local list="$1" line n=0 rc=0 binary image tag extra
  while IFS= read -r line || [ -n "$line" ]; do
    n=$((n + 1))
    line="${line%%#*}"
    read -r binary image tag extra <<<"$line"
    [ -n "$binary" ] || continue
    if { [ "$image" != daemon ] && [ "$image" != host ]; } || { [ -n "$tag" ] && [ "$tag" != session ]; } || [ -n "$extra" ]; then
      echo "malformed row $n of $list: '$(printf '%s' "$line" | tr -s ' ')' (want <binary> daemon|host [session])" >&2
      rc=1
    elif [ "$tag" = session ]; then
      echo "$binary"
    fi
  done <"$list"
  return "$rc"
}

# mentions <name> <dir>: the first script of <dir> with a whole-word match on a non-comment line.
# Not `grep -v | grep`: the second grep stops at its first match, and under pipefail the first one's
# broken pipe would turn the match into a miss (#3106).
mentions() {
  local name="$1" dir="$2" f
  for f in "$dir"/*.sh; do
    [ -f "$f" ] || continue
    if grep -qw -- "$name" <(grep -v '^[[:space:]]*#' "$f" 2>/dev/null); then echo "$f"; return 0; fi
  done
}

# preflight_tools <dir>: the literal names in the preflight's own `required=(...)` / `required+=(...)` lines (a `"$binary"` expansion is not a name).
preflight_tools() {
  [ -f "$1/preflight.sh" ] || return 0
  grep -oE 'required\+?=\([^)]*\)' "$1/preflight.sh" | sed -E 's/^required\+?=\(//; s/\)$//' | tr ' ' '\n' | grep -E '^[a-z][a-z0-9._-]*$'
}

# has_hint <tool> <preflight.sh>: a line of the hint table, `<tool>) reason=...`, beside leading blanks.
has_hint() {
  awk -v p="$1) reason=" '{ sub(/^[ \t]+/, "") } index($0, p) == 1 { f = 1 } END { exit !f }' "$2"
}

allowed() { local a; for a in "${ALLOW[@]}"; do [ "${a%%:*}" = "$1" ] && return 0; done; return 1; }

# drift <list> <scripts dir>: prints each problem; exit 1 when there is one.
drift() {
  local list="$1" dir="$2" rc=0 rows name f hit
  rows="$(session_rows "$list")" || return 1
  for name in $(printf '%s\n' "${FIXED[@]}" $(preflight_tools "$dir") | sort -u); do
    grep -qx -- "$name" <<<"$rows" && continue
    allowed "$name" && continue
    hit="$(mentions "$name" "$dir")"
    if [ -n "$hit" ] || printf '%s\n' "$(preflight_tools "$dir")" | grep -qx -- "$name"; then
      echo "tool $name is used by ${hit:-$dir/preflight.sh} but is no session row of $list"
      rc=1
    fi
  done
  for name in $rows; do
    [ -n "$(mentions "$name" "$dir")" ] || { echo "session row $name of $list is used by no script in $dir"; rc=1; }
  done
  if [ -f "$dir/preflight.sh" ]; then
    for name in $rows; do
      has_hint "$name" "$dir/preflight.sh" || { echo "session row $name of $list has no hint-table entry in $dir/preflight.sh"; rc=1; }
    done
  fi
  return "$rc"
}

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
# expect <name> <want: ok | text of the output> <list> <dir>
expect() {
  local out rc
  out="$(drift "$3" "$4" 2>&1)"; rc=$?
  if [ "$2" = ok ]; then
    [ "$rc" -eq 0 ] && ok "$1" || fail "$1: $out"
  else
    [ "$rc" -ne 0 ] && grep -qF -- "$2" <<<"$out" && ok "$1" || fail "$1 (rc $rc): $out"
  fi
}

# --- the repository itself
expect "the real list and the real scripts do not drift" ok "$ROOT/scripts/checks/image-binaries.list" "$ROOT/scripts/autopilot"

# the uptime row and its hint name the session probe, not the deleted supervisor.sh load check (#2449)
uptime_text="$(grep -E '^uptime |^[[:space:]]*uptime\) reason=' "$ROOT/scripts/checks/image-binaries.list" "$ROOT/scripts/autopilot/preflight.sh")"
if [ "$(printf '%s\n' "$uptime_text" | grep -c 'local-stack-session-probe.sh')" = 2 ] && ! grep -qF 'supervisor.sh' <<<"$uptime_text"; then
  ok "the uptime row and hint name the session probe, not supervisor.sh"
else fail "the uptime row and hint name the session probe, not supervisor.sh: $uptime_text"; fi

# --- fixtures
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/s"
printf '#!/usr/bin/env bash\n# jq in a comment only\ngit status\ngh pr list | jq -r .\n' >"$work/s/a.sh"
printf '#!/usr/bin/env bash\nrequired=(git gh)\n[ "${NEED:-}" = 1 ] && required+=(rust-analyzer)\n' >"$work/s/preflight.sh"
for t in git gh jq; do printf '  %s) reason="x" ;;\n' "$t" >>"$work/s/preflight.sh"; done
good() { printf '# header\n\n  \ngit daemon session\ngh daemon session # why\njq daemon session\nssh host\n' >"$work/l"; }

good
expect "a list that covers the scripts passes, blank and comment rows skipped" ok "$work/l" "$work/s"

good; sed -i '/^jq /d' "$work/l"
expect "a tool a script uses that is no session row fails naming tool and script" "tool jq is used by $work/s/a.sh" "$work/l" "$work/s"

good; sed -i 's/^jq daemon session/jq daemon/' "$work/l"
expect "a row without the session tag does not count" "tool jq is used by" "$work/l" "$work/s"

good; printf 'python3 daemon session\n' >>"$work/l"
expect "a session row no script uses fails (reverse)" "session row python3 of $work/l is used by no script" "$work/l" "$work/s"

good; printf '# jq daemon session\n' >"$work/l.c"; sed -i '/^jq /d' "$work/l"; cat "$work/l.c" >>"$work/l"
expect "a commented row is no session row" "tool jq is used by" "$work/l" "$work/s"

good; sed -i 's/^jq daemon session/jq daemon sesion/' "$work/l"
expect "a misspelt session tag is rejected" "malformed row" "$work/l" "$work/s"

good; sed -i 's/^jq daemon session/jq session daemon/' "$work/l"
expect "a session tag in the wrong position is rejected" "malformed row" "$work/l" "$work/s"

good; printf 'tmux host session extra\n' >>"$work/l"
expect "a fourth field is rejected" "malformed row" "$work/l" "$work/s"

good; printf 'curl daemon session\n' >>"$work/l"; printf 'curl x\n' >>"$work/s/a.sh"; printf '  curl) reason="x" ;;\n' >>"$work/s/preflight.sh"
expect "a session row used by a script outside the fixed set passes" ok "$work/l" "$work/s"

good; printf 'ssh host\nyq daemon session\n' >>"$work/l"; printf 'yq x\n' >>"$work/s/a.sh"
expect "a session row with no hint-table entry fails naming the tool" "session row yq of $work/l has no hint-table entry" "$work/l" "$work/s"

good; printf 'curl daemon session\n' >>"$work/l"; sed -i '/^  curl)/d' "$work/s/preflight.sh"; printf 'curl x\n' >>"$work/s/a.sh"
expect "a hint entry for another tool does not cover the row" "session row curl of $work/l has no hint-table entry" "$work/l" "$work/s"
printf '  curl) reason="x" ;;\n' >>"$work/s/preflight.sh"

good; printf 'required=(git gh yq)\n' >>"$work/s/preflight.sh"
expect "a preflight tool that is no session row fails" "tool yq is used by" "$work/l" "$work/s"

good; printf 'required=(git gh)\nrequired+=(rust-analyzer)\n  git) reason="x" ;;\n  gh) reason="x" ;;\n  jq) reason="x" ;;\n' >"$work/s/preflight.sh"
expect "rust-analyzer is on the allow-list" ok "$work/l" "$work/s"

# A match early in a script far larger than a pipe buffer: the writer must not fail the match (#3106).
mkdir "$work/big"
printf 'git daemon session\n' >"$work/l"
{ echo 'git status'; yes 'true # filler' | head -n 20000; } >"$work/big/a.sh" 2>/dev/null
expect "a match early in a large script still counts" ok "$work/l" "$work/big"

echo "$cases cases, $failures failed"
[ "$failures" -eq 0 ]
