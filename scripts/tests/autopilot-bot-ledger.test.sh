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
printf 'bot: \xff\xfe\n' >"$D/bot-binary.yml"; mkdir "$D/bot-dir.yml"
ok "a non-UTF-8 file and a directory are listed, select still works" "$(sel "$D" 2>&1 | grep -c 'invalid:')|$(sel "$D" | head -1 | cut -f1,2)" "3|selected${T}bot-good"
rm -rf "$D/bot-binary.yml" "$D/bot-dir.yml"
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
own --me s4 >/dev/null 2>&1; rc=$?
ok "--live-sessions missing is a usage error, owner kept" "$rc:$(owner_of)" "2:s3"
own --live-sessions "s1" --me "" >/dev/null 2>&1; rc=$?
ok "--me empty is a usage error" "$rc" "2"
ok "owner of a missing ledger is refused" "$(ORCHESTRATOR_DIR="$D" "$BL" owner nope --live-sessions "" --me s1 2>&1; echo "exit $?")" "refused: no ledger at $D/nope.yml
exit 1"

# --- restarts, row, event, note, tick ---
D="$tmp/write"; mkdir "$D"; L="$D/bot-w.yml"
cat >"$L" <<'Y'
bot: bot-w
projects: [default]
cap: 3
priority: "start order"
last_tick: "2026-12-17T10:00:00Z"
units:
  - {unit: u10, project: default, issue: 10, goal: g10, depth: 1, flow: chore, model: sonnet, state: running, queue: 0, session: s10, done_received: false, worktree_deleted: false, resets: []}
  - {unit: u11, project: default, issue: 11, goal: g11, depth: 1, flow: feature, model: opus, state: queued, queue: 1, done_received: false, worktree_deleted: false, resets: []}
  - {unit: u12, project: default, issue: 12, goal: g12, depth: 1, flow: feature, model: opus, state: queued, queue: 2, done_received: false, worktree_deleted: false, resets: []}
Y
bl() { ORCHESTRATOR_DIR="$D" "$BL" "$@"; }
units() { "$S" json "$L" | python3 -c 'import json,sys; print(" ".join(u["unit"] for u in json.load(sys.stdin)["units"]))'; }
field() { "$S" json "$L" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1]))' "$1"; }
valid() { "$S" validate bot-ledger "$L"; }
refused_same() { # <name> <want stderr> <command...>: refused with exit 1 and the file byte-identical
  local name="$1" want="$2"; shift 2
  cp "$L" "$tmp/w-before.yml"
  ok "$name" "$("$@" 2>&1 >/dev/null; echo "exit $?")" "$want
exit 1"
  ok "$name changes no file" "$(cmp "$L" "$tmp/w-before.yml" && echo same)" "same"
}

ok "restarts with no events" "$(bl restarts bot-w u10)" "0"
ok "event appends" "$(bl event bot-w restart u10 --at 2026-12-17T10:05:00Z --text "dead, restarted" && field 'd["events"][-1]')" "{'at': '2026-12-17T10:05:00Z', 'event': 'restart', 'unit': 'u10', 'text': 'dead, restarted'}"
bl event bot-w restart u11 >/dev/null; bl event bot-w started u10 --pr 77 >/dev/null
ok "event --at defaults to now in UTC" "$(field 'd["events"][1]["at"]' | grep -cE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$')" "1"
ok "event --pr is a number" "$(field 'd["events"][-1]["pr"]')" "77"
ok "restarts counts only that unit's restart events" "$(bl restarts bot-w u10):$(bl restarts bot-w u11):$(bl restarts bot-w u12)" "1:1:0"
refused_same "an event of an unknown unit is refused" "refused: no unit u1O" bl event bot-w restart u1O
refused_same "an unknown event is refused" "refused: would invalidate the ledger: invalid events[3].event: expected one of started, merged, done, answered, restart, reset, deleted, left" bl event bot-w exploded u10

ok "row sets fields" "$(bl row bot-w u10 state=asking 'question=which one?' recommended=A pr=42 && field '[d["units"][0][k] for k in ("state","question","recommended","pr")]')" "['asking', 'which one?', 'A', 42]"
ok "text and string fields stay as given" "$(bl row bot-w u10 recommended=1 'question=[a, b] or "c"?' news=null && field '[d["units"][0][k] for k in ("recommended","question","news")]')" "['1', '[a, b] or \"c\"?', 'null']"
refused_same "a bad number is refused" "refused: would invalidate the ledger: invalid units[0].pr: expected an integer" bl row bot-w u10 pr=abc
bl row bot-w u10 'question=which one?' recommended=A >/dev/null
ok "row keeps the unit order" "$(bl row bot-w u12 news='reset requested' && units)" "u10 u11 u12"
ok "row keeps the queue numbers" "$(field '[u["queue"] for u in d["units"]]')" "[0, 1, 2]"
ok "valid after row" "$(valid)" "valid bot-ledger"
refused_same "row of an unknown unit is refused" "refused: no unit u99" bl row bot-w u99 state=done
refused_same "row cannot rename a unit" "refused: row cannot set unit" bl row bot-w u10 unit=u13
refused_same "row cannot set the queue order" "refused: row cannot set queue (queue.sh owns the order)" bl row bot-w u11 queue=5
refused_same "row refuses a value the schema rejects" "refused: would invalidate the ledger: invalid units[0].state: expected one of $("$S" json "$ROOT/.claude/skills/speckit-autopilot/schemas/enums.yml" | python3 -c 'import json,sys; print(", ".join(json.load(sys.stdin)["state"]))')" bl row bot-w u10 state=bogus
refused_same "row refuses an unknown field" "refused: would invalidate the ledger: invalid units[0].colour: unknown field" bl row bot-w u10 colour=red
ok "row with no field is a usage error" "$(bl row bot-w u10 >/dev/null 2>&1; echo $?)" "2"

today="$(date -u +%F)"
ok "note appends a dated note" "$(bl note bot-w "depth limit 3 lowered to the daemon maximum 2" && field 'd["notes"][-1]')" "{'date': '$today', 'text': 'depth limit 3 lowered to the daemon maximum 2'}"
ok "tick sets last_tick" "$(bl tick bot-w 2026-12-17T12:00:00Z && field 'd["last_tick"]')" "2026-12-17T12:00:00Z"
ok "tick defaults to now in UTC" "$(bl tick bot-w && field 'd["last_tick"]' | grep -cE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$')" "1"
ok "a ticked ledger is selected first" "$(bl select | cut -f1,2)" "selected${T}bot-w"
ok "valid after note and tick" "$(valid)" "valid bot-ledger"
ok "units unchanged by event, note and tick" "$(units)" "u10 u11 u12"

# concurrent writers lose no update
for i in 1 2 3 4 5 6; do bl event bot-w reset u1$((i % 3)) --text "w$i" >/dev/null & bl note bot-w "n$i" >/dev/null & done; wait
ok "concurrent events all land" "$(field 'len([e for e in d["events"] if e.get("text","").startswith("w")])')" "6"
ok "concurrent notes all land" "$(field 'len([n for n in d["notes"] if n["text"].startswith("n")])')" "6"
ok "no temp file is left" "$(ls -A "$D" | grep -c '^\.ledger-')" "0"

exit $fail
