#!/usr/bin/env bash
# scripts/autopilot/queue.sh (#2591): add, push, move, drop, list, next, pop on a bot ledger; the
# ledger validates after every command, writes are atomic and concurrent callers do not lose rows.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
Q="$ROOT/scripts/autopilot/queue.sh"
S="$ROOT/scripts/autopilot/schema.sh"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

# a fake gh: issues 90-99 are closed, the rest open
mkdir "$tmp/bin"
cat >"$tmp/bin/gh" <<'G'
#!/bin/sh
n="$3"
case "$n" in 9?) s=CLOSED ;; *) s=OPEN ;; esac
case "$*" in *state,title*) printf '%s\ttitle of %s\n' "$s" "$n" ;; *) printf '%s\n' "$s" ;; esac
G
chmod +x "$tmp/bin/gh"; export PATH="$tmp/bin:$PATH"
export ORCHESTRATOR_DIR="$tmp"
L="$tmp/bot-t.yml"
"$S" new bot-ledger bot=bot-t >"$L"
order() { "$Q" list bot-t | cut -f2 | tr '\n' ' '; }
valid() { "$S" validate bot-ledger "$L"; }

ok "add appends" "$("$Q" add bot-t 11 --flow chore --goal "first" && "$Q" add bot-t 12 && "$Q" add bot-t 13 --blocked-by 14; order)" "added #11 at 1
added #12 at 2
added #13 at 3
11 12 13 "
ok "list columns" "$("$Q" list bot-t | head -1)" "$(printf '1\t11\tchore\tfirst\t-')"
ok "list shows blocked-by" "$("$Q" list bot-t | tail -1 | cut -f5)" "#14"
ok "goal from the issue title" "$("$Q" list bot-t | sed -n 2p | cut -f4)" "title of 12"
ok "valid after add" "$(valid | head -1)" "valid bot-ledger"
ok "duplicate refused" "$("$Q" add bot-t 12 2>&1)" "refused: #12 is already in the ledger (queued)"
ok "closed issue refused" "$("$Q" add bot-t 95 2>&1)" "refused: #95 is closed"
ok "closed issue adds nothing" "$(order)" "11 12 13 "
ok "push to front" "$("$Q" push bot-t 13 >/dev/null; order)" "13 11 12 "
ok "push of an unqueued unit refused" "$("$Q" push bot-t 77 2>&1)" "refused: #77 is not queued"
ok "move to 2" "$("$Q" move bot-t 12 2 >/dev/null; order)" "13 12 11 "
ok "move past the end" "$("$Q" move bot-t 13 9 >/dev/null; order)" "12 11 13 "
ok "queue numbers are contiguous" "$("$Q" list bot-t | cut -f1 | tr '\n' ' ')" "1 2 3 "
ok "drop" "$("$Q" drop bot-t 11 >/dev/null; order)" "12 13 "
ok "drop renumbers" "$("$Q" list bot-t | cut -f1 | tr '\n' ' ')" "1 2 "
ok "next skips a blocked row" "$("$Q" next bot-t | cut -f2)" "12"
"$Q" push bot-t 13 >/dev/null
ok "next with the front blocked" "$("$Q" next bot-t | cut -f2)" "12"
ok "blocked row unblocks when closed" "$(sed -i 's/^\( *\)- 14$/\1- 95/' "$L"; "$Q" next bot-t | cut -f2)" "13"

# pop: the gate decides; a fake gate records its arguments
printf '#!/bin/sh\necho "FAIL cap: full"; exit 1\n' >"$tmp/gate-fail"
printf '#!/bin/sh\necho "$*" >"%s/gate-args"; echo PASS\n' "$tmp" >"$tmp/gate-pass"
chmod +x "$tmp/gate-fail" "$tmp/gate-pass"
ok "pop refused when the gate fails" "$(AUTOPILOT_QUEUE_GATE="$tmp/gate-fail" "$Q" pop bot-t 2>&1)" "refused: FAIL cap: full"
ok "a refused pop changes nothing" "$(order)" "13 12 "
ok "pop prints the front and starts it" "$(AUTOPILOT_QUEUE_GATE="$tmp/gate-pass" "$Q" pop bot-t | cut -f2)" "13"
ok "popped row is starting, not queued" "$(order)" "12 "
ok "popped row has queue 0" "$(grep -A14 'unit: u13' "$L" | grep -E '^ +(state|queue):' | tr -d ' \n')" "state:startingqueue:0"
ok "valid after pop" "$(valid | head -1)" "valid bot-ledger"
ok "gate gets cap and live count" "$(cat "$tmp/gate-args")" "--cap 3 --running 0"
ok "pop of the last row" "$(AUTOPILOT_QUEUE_GATE="$tmp/gate-pass" "$Q" pop bot-t | cut -f2)" "12"
ok "gate counts the starting unit" "$(cat "$tmp/gate-args")" "--cap 3 --running 1"
ok "empty queue" "$(AUTOPILOT_QUEUE_GATE="$tmp/gate-pass" "$Q" pop bot-t 2>&1)" "refused: none"
ok "a missing ledger is refused" "$("$Q" list nope 2>&1)" "refused: no ledger at $tmp/nope.yml"
ok "a bad option is refused" "$("$Q" add bot-t 20 --bogus x 2>&1)" "refused: unknown option --bogus"

# concurrent writers lose nothing and leave no temp file
"$S" new bot-ledger bot=bot-c >"$tmp/bot-c.yml"
for i in 31 32 33 34 35 36; do "$Q" add bot-c "$i" >/dev/null & done; wait
ok "concurrent adds all land" "$("$Q" list bot-c | wc -l)" "6"
ok "concurrent queue numbers are distinct" "$("$Q" list bot-c | cut -f1 | sort -n | tr '\n' ' ')" "1 2 3 4 5 6 "
ok "no temp file is left" "$(ls -A "$tmp" | grep -c '^\.ledger-')" "0"
exit $fail
