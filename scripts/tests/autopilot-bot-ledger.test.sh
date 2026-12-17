#!/usr/bin/env bash
# scripts/autopilot/bot-ledger.sh (#2632): select picks the bot ledger to resume (latest last_tick,
# or named), owner holds a ledger for one live bot session, and every refusal changes no file.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
BL="$ROOT/scripts/autopilot/bot-ledger.sh"
S="$ROOT/scripts/autopilot/schema.sh"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
T=$'\t'

# ledger <dir> <bot> <last_tick> [mtime]: a valid ledger with one running unit
ledger() {
  "$S" new bot-ledger bot="$2" last_tick="\"$3\"" >"$1/$2.yml"
  if [ -n "${4:-}" ]; then touch -d "$4" "$1/$2.yml"; fi
}
# snapshot <dir>: a checksum of every file, to prove a refusal changed nothing
snapshot() { (cd "$1" && find . -type f ! -name '*.lock' -exec md5sum {} + | sort; find . -type f ! -name '*.lock' -printf '%T@ %p\n' | sort); }
sel() { ORCHESTRATOR_DIR="$1" "$BL" select "${@:2}"; }

# --- select ---
D="$tmp/one"; mkdir "$D"; ledger "$D" bot-a "2026-12-17T10:00:00Z"
ok "one ledger is selected" "$(sel "$D")" "selected${T}bot-a${T}2026-12-17T10:00:00Z"

D="$tmp/two"; mkdir "$D"
ledger "$D" bot-a "2026-12-17T09:00:00Z"; ledger "$D" bot-b "2026-12-17T11:00:00Z"; ledger "$D" bot-c "2026-12-17T10:00:00Z"
ok "latest last_tick wins, others listed latest first" "$(sel "$D")" "selected${T}bot-b${T}2026-12-17T11:00:00Z
other${T}bot-c${T}2026-12-17T10:00:00Z
other${T}bot-a${T}2026-12-17T09:00:00Z"
ok "a named ledger wins whatever its last_tick" "$(sel "$D" bot-a | head -1)" "selected${T}bot-a${T}2026-12-17T09:00:00Z"
before="$(snapshot "$D")"
out="$(sel "$D" bot-x 2>"$tmp/err")"; rc=$?
ok "unknown name is refused" "$(cat "$tmp/err"):$rc" "refused: no ledger bot-x:1"
ok "unknown name lists the ledgers" "$out" "other${T}bot-b${T}2026-12-17T11:00:00Z
other${T}bot-c${T}2026-12-17T10:00:00Z
other${T}bot-a${T}2026-12-17T09:00:00Z"
sel "$D" >/dev/null; sel "$D" bot-a >/dev/null
ok "select and refusals change no file" "$(snapshot "$D")" "$before"

D="$tmp/tie"; mkdir "$D"
ledger "$D" bot-old "2026-12-17T10:00:00Z" "2026-12-17 08:00"; ledger "$D" bot-new "2026-12-17T10:00:00Z" "2026-12-17 09:00"
ok "a tie is broken by file time" "$(sel "$D")" "selected${T}bot-new${T}2026-12-17T10:00:00Z
tie${T}bot-new${T}bot-old
other${T}bot-old${T}2026-12-17T10:00:00Z"

D="$tmp/bad-tick"; mkdir "$D"
ledger "$D" bot-x "not a time" "2026-12-17 12:00"; ledger "$D" bot-y "2026-12-01T00:00:00Z" "2026-12-17 08:00"
"$S" new bot-ledger bot=bot-z last_tick='""' >"$D/bot-z.yml"; touch -d "2026-12-17 06:00" "$D/bot-z.yml"
ok "empty and unparsable last_tick rank last" "$(sel "$D" | cut -f1,2 | tr '\n' ' ')" "selected${T}bot-y other${T}bot-x other${T}bot-z "

D="$tmp/invalid-top"; mkdir "$D"
ledger "$D" bot-good "2026-12-17T09:00:00Z"
ledger "$D" bot-bad "2026-12-17T11:00:00Z"; sed -i 's/^cap: .*/cap: many/' "$D/bot-bad.yml"
before="$(snapshot "$D")"
out="$(sel "$D" 2>"$tmp/err")"; rc=$?
ok "an invalid top ledger is refused, no fallback" "$(cut -d: -f1-2 "$tmp/err"):$rc" "refused: $D/bot-bad.yml invalid:1"
ok "the refusal names the fault" "$(grep -c 'invalid cap' "$tmp/err")" "1"
ok "the refusal lists the other ledgers" "$out" "other${T}bot-good${T}2026-12-17T09:00:00Z"
ok "an invalid ledger refusal changes no file" "$(snapshot "$D")" "$before"

D="$tmp/invalid-lower"; mkdir "$D"
ledger "$D" bot-good "2026-12-17T11:00:00Z"
printf 'bot: [unclosed\n' >"$D/bot-broken.yml"
ok "an invalid lower ledger is listed as invalid" "$(sel "$D" | sed -n 2p | cut -f1-3)|$(sel "$D" | sed -n 2p | cut -f4 | cut -d' ' -f1)" "other${T}bot-broken${T}none|invalid:"

ok "no ledger is refused" "$(sel "$tmp/none" 2>&1; echo "exit $?")" "refused: no bot ledger in $tmp/none/
exit 1"
mkdir "$tmp/empty"
ok "an empty directory is refused" "$(sel "$tmp/empty" 2>&1 >/dev/null)" "refused: no bot ledger in $tmp/empty/"

# --- owner ---
D="$tmp/owner"; mkdir "$D"; ledger "$D" bot-o "2026-12-17T10:00:00Z"
L="$D/bot-o.yml"
own() { ORCHESTRATOR_DIR="$D" "$BL" owner bot-o "$@"; }
owner_of() { grep '^owner:' "$L" | sed 's/^owner: *//'; }
ok "no owner: FREE" "$(own --live-sessions "s1 s2" --me s1)" "FREE"
ok "FREE records me" "$(owner_of)" "s1"
ok "valid after FREE" "$("$S" validate bot-ledger "$L")" "valid bot-ledger"
ok "my own ledger: OWN" "$(own --live-sessions "s1 s2" --me s1)" "OWN"
cp "$L" "$tmp/owner-before.yml"
out="$(own --live-sessions "s1 s2" --me s2)"; rc=$?
ok "owner live and not me: HELD, exit 1" "$out:$rc" "HELD s1:1"
ok "HELD leaves the file identical" "$(cmp "$L" "$tmp/owner-before.yml" && echo same)" "same"
ok "owner not live: FREE" "$(own --live-sessions "s2 s3" --me s2)" "FREE"
ok "a dead owner is replaced by me" "$(owner_of)" "s2"
ok "no live sessions at all: owner not live" "$(own --live-sessions "" --me s3)" "FREE"
own --live-sessions "s1" >/dev/null 2>&1; rc=$?
ok "--me missing is a usage error" "$rc" "2"
own --live-sessions "s1" --me "" >/dev/null 2>&1; rc=$?
ok "--me empty is a usage error" "$rc" "2"
ok "owner of a missing ledger is refused" "$(ORCHESTRATOR_DIR="$D" "$BL" owner nope --live-sessions "" --me s1 2>&1; echo "exit $?")" "refused: no ledger at $D/nope.yml
exit 1"

exit $fail
