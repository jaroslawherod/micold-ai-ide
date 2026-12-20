#!/usr/bin/env bash
# Tests Antigravity portability config: .agents/skills.json, .agents/hooks.json, and
# scripts/hooks/agy-adapter.py bridging to bare-cargo-hook.sh, gate-hook.sh, read-hook.sh,
# and write_beat.
set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
skills_cfg="$ROOT/.agents/skills.json"
hooks_cfg="$ROOT/.agents/hooks.json"
adapter="$ROOT/scripts/hooks/agy-adapter.py"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

failures=0
cases=0
ok() { cases=$((cases + 1)); }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); echo "FAIL: $*"; }

# 1. .agents/skills.json points to .claude/skills containing SKILL.md files.
if [ -f "$skills_cfg" ] && jq -e '.entries[] | select(.path == ".claude/skills")' "$skills_cfg" >/dev/null 2>&1; then
  target="$ROOT/$(jq -r '.entries[0].path' "$skills_cfg")"
  count="$(find "$target" -maxdepth 2 -name SKILL.md 2>/dev/null | wc -l)"
  if [ "$count" -gt 0 ]; then ok; else fail "no SKILL.md found under $target"; fi
else
  fail ".agents/skills.json missing or does not register .claude/skills"
fi

# 2. .agents/hooks.json commands are silent {} no-ops when python3 is absent (matches settings-hooks.test.sh).
if [ -f "$hooks_cfg" ] && jq -e 'type == "object" and (length > 0)' "$hooks_cfg" >/dev/null 2>&1; then
  mkdir -p "$tmp/bin"
  IFS=: read -ra dirs <<<"$PATH"
  for d in "${dirs[@]}"; do
    for f in "$d"/*; do
      n="${f##*/}"
      [ -x "$f" ] && [ ! -d "$f" ] && [ "$n" != python3 ] && [ ! -e "$tmp/bin/$n" ] && ln -s "$f" "$tmp/bin/$n"
    done
  done
  while IFS= read -r cmd; do
    err="$tmp/err"
    out="$(cd "$ROOT/.agents" && PATH="$tmp/bin" bash -c "$cmd" </dev/null 2>"$err")"
    rc=$?
    if [ "$rc" -ne 0 ] || [ -s "$err" ] || [ "$out" != "{}" ]; then
      fail "no-python3 hook failed (rc=$rc out=$out err=$(cat "$err")): $cmd"
    else
      ok
    fi
  done < <(jq -r '.. | objects | select(.type? == "command" and (.command? | type == "string")) | .command' "$hooks_cfg")
else
  fail ".agents/hooks.json missing or invalid JSON"
fi

run_hook() { # <mode> <payload-json>
  python3 "$adapter" "$1" <<<"$2"
}

check_decision() { # <name> <expected: allow|deny> <mode> <payload-json>
  local name="$1" want="$2" mode="$3" payload="$4" out rc dec
  if [ ! -x "$adapter" ]; then fail "$name: adapter missing or not executable"; return; fi
  out="$(run_hook "$mode" "$payload" 2>"$tmp/stderr")"
  rc=$?
  if [ "$rc" -ne 0 ]; then fail "$name: exit $rc stderr=$(cat "$tmp/stderr")"; return; fi
  dec="$(jq -r '.decision // "allow"' <<<"$out" 2>/dev/null || echo INVALID)"
  if [ "$dec" = "$want" ]; then ok; else fail "$name: want=$want got=$dec out=$out err=$(cat "$tmp/stderr")"; fi
}

# 3. bare-cargo mode.
check_decision "bare cargo test denied" deny bare-cargo \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"cargo test"}},"cwd":"'"$ROOT"'"}'
check_decision "mise run test-core allowed" allow bare-cargo \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"mise run test-core"}},"cwd":"'"$ROOT"'"}'
check_decision "CARGO_TARGET_DIR cargo test allowed" allow bare-cargo \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"CARGO_TARGET_DIR=/tmp/t cargo test"}},"cwd":"'"$ROOT"'"}'

# 4. Prepare a temp git repo with an autopilot ledger branch (and one plain branch).
repo="$tmp/repo"
mkdir -p "$repo/specs/quick" "$repo/.claude/skills/demo"
git -C "$repo" init -q -b chore/test-agy
git -C "$repo" config user.email t@t
git -C "$repo" config user.name t
printf 'worktree_branch: chore/test-agy\n' > "$repo/specs/quick/2026-12-20-1-t.autopilot.yml"
seq 1 500 > "$repo/long.txt"
printf 'short\n' > "$repo/short.txt"
seq 1 500 > "$repo/.claude/skills/demo/SKILL.md"
git -C "$repo" add -A
git -C "$repo" commit -qm init

plain="$tmp/plain"
mkdir -p "$plain"
git -C "$plain" init -q -b main
git -C "$plain" config user.email t@t
git -C "$plain" config user.name t
printf 'x\n' > "$plain/f.txt"
git -C "$plain" add -A
git -C "$plain" commit -qm init

# 5. gate mode.
check_decision "gate denies gh pr merge on ledger branch" deny gate \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"gh pr merge 1"}},"cwd":"'"$repo"'"}'
check_decision "gate denies git push --force on ledger branch" deny gate \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"git push --force origin HEAD"}},"cwd":"'"$repo"'"}'
check_decision "gate denies git worktree remove on ledger branch" deny gate \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"git worktree remove foo"}},"cwd":"'"$repo"'"}'
check_decision "gate allows git status on ledger branch" allow gate \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"git status"}},"cwd":"'"$repo"'"}'
check_decision "gate allows gh pr merge off ledger branch" allow gate \
  '{"toolCall":{"name":"run_command","args":{"CommandLine":"gh pr merge 1"}},"cwd":"'"$plain"'"}'

# 6. read mode.
check_decision "read denies unbounded long file on ledger branch" deny read \
  '{"toolCall":{"name":"read_file","args":{"Path":"'"$repo/long.txt"'"}},"cwd":"'"$repo"'"}'
check_decision "read allows bounded long file on ledger branch" allow read \
  '{"toolCall":{"name":"read_file","args":{"Path":"'"$repo/long.txt"'","StartLine":1,"EndLine":50}},"cwd":"'"$repo"'"}'
check_decision "read allows short file on ledger branch" allow read \
  '{"toolCall":{"name":"read_file","args":{"Path":"'"$repo/short.txt"'"}},"cwd":"'"$repo"'"}'
check_decision "read allows unbounded skill file" allow read \
  '{"toolCall":{"name":"read_file","args":{"Path":"'"$repo/.claude/skills/demo/SKILL.md"'"}},"cwd":"'"$repo"'"}'
check_decision "read denies unbounded relative long file on ledger branch" deny read \
  '{"toolCall":{"name":"read_file","args":{"Path":"long.txt"}},"cwd":"'"$repo"'"}'

# 6b. End-to-end command wrapper from .agents/ with python3 present.
if [ -f "$hooks_cfg" ]; then
  bc_cmd="$(jq -r '.["bare-cargo"].PreToolUse[0].hooks[0].command' "$hooks_cfg")"
  out="$(cd "$ROOT/.agents" && bash -c "$bc_cmd" <<<'{"toolCall":{"name":"run_command","args":{"CommandLine":"cargo test"}},"cwd":"'"$ROOT"'"}' 2>"$tmp/stderr")"
  rc=$?
  dec="$(jq -r '.decision // "allow"' <<<"$out" 2>/dev/null || echo INVALID)"
  if [ "$rc" -eq 0 ] && [ "$dec" = deny ]; then ok; else fail "hooks.json bare-cargo e2e failed (rc=$rc dec=$dec out=$out err=$(cat "$tmp/stderr"))"; fi
fi

# 7. beat mode.
if [ -x "$adapter" ]; then
  mkdir -p "$repo/.autopilot"
  printf '{}\n' > "$repo/.autopilot/unit-state.json"
  out="$(run_hook beat '{"cwd":"'"$repo"'"}')"
  if [ "$out" = "{}" ] && [ -s "$repo/.autopilot/beat" ]; then ok; else fail "beat did not write .autopilot/beat (out=$out)"; fi
  out="$(run_hook beat '{"cwd":"'"$plain"'"}')"
  if [ "$out" = "{}" ] && [ ! -e "$plain/.autopilot/beat" ]; then ok; else fail "beat unexpectedly wrote on plain repo"; fi
fi

# 8. malformed JSON (and wrong-typed nested fields) fail open.
if [ -x "$adapter" ]; then
  for bad in 'not-json' '{"toolCall":"bad"}' '{"toolCall":{"args":[]}}' '{"workspacePaths":"bad"}'; do
    out="$(run_hook bare-cargo "$bad")"
    rc=$?
    if [ "$rc" -eq 0 ] && [ "$out" = "{}" ]; then ok; else fail "malformed input did not fail open ($bad: rc=$rc out=$out)"; fi
  done
fi

if [ "$failures" -eq 0 ]; then
  echo "ok: agy-hooks.test.sh ($cases cases)"
else
  echo "FAIL: agy-hooks.test.sh ($failures/$cases failed)"
fi
exit "$failures"
