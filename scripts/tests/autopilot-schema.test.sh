#!/usr/bin/env bash
# scripts/autopilot/schema.sh (#2484): every kind accepts the document `new` writes, rejects a missing
# required field and a wrong enum value, and names the field; the message receiver answers
# `A <unit>: invalid <field>`; the YAML reader handles the subset the formats use.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/autopilot/schema.sh"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
FX="$ROOT/scripts/tests/fixtures/schema"

# Remove top-level key $1 (and its block) from stdin.
drop() { awk -v f="$1" '$0 ~ "^" f ":" {skip=1; next} skip && /^[ -]/ {next} {skip=0; print}'; }

for kind in $("$S" kinds); do
  "$S" new "$kind" >"$tmp/$kind.yml"
  ok "$kind: new is valid" "$("$S" validate "$kind" "$tmp/$kind.yml")" "valid $kind"
  ok "$kind: stdin" "$("$S" validate "$kind" - <"$tmp/$kind.yml")" "valid $kind"
  while read -r name type req; do
    if [ "$req" = required ]; then
      out="$(drop "$name" <"$tmp/$kind.yml" | "$S" validate "$kind" - 2>&1)"
      ok "$kind: missing $name" "$(grep -c "^invalid $name: missing" <<<"$out")" "1"
    fi
    case "$type" in
      enum:*)
        [ "$req" = required ] || continue
        out="$(sed "s/^$name: .*/$name: bogus/" "$tmp/$kind.yml" | "$S" validate "$kind" - 2>&1)"
        ok "$kind: wrong $name" "$(grep -c "^invalid $name: expected one of" <<<"$out")" "1" ;;
    esac
  done < <("$S" fields "$kind")
done

# nested faults carry their path
ok "nested enum path" "$(sed 's/^\( *\)status: run$/\1status: bogus/' "$tmp/ledger.yml" | "$S" validate ledger - | cut -d: -f1)" "invalid tasks[0].gates[0].status"
ok "gate run needs a result" "$("$S" validate gates "$FX/gates-no-result.yml" | head -1)" "invalid gates[0].result: missing"
ok "gate excluded needs a reason" "$("$S" validate gates "$FX/gates-excluded-ok.yml")" "valid gates"
ok "done: a bad sha" "$("$S" validate done "$FX/done-bad-sha.yml" | head -1)" "invalid prs[0].sha: expected a hex commit SHA (7 to 40)"
ok "done: an unknown field" "$(sed 's/^unit:/typo: 1\nunit:/' "$tmp/done.yml" | "$S" validate done - | head -1)" "invalid typo: unknown field"
ok "done: a real message" "$("$S" validate done "$FX/done-valid.yml")" "valid done"
ok "unknown kind" "$("$S" validate nokind "$tmp/done.yml" 2>&1; echo "exit $?")" "no schema kind nokind (kinds: $("$S" kinds | tr '\n' ' ' | sed 's/ $//'))
exit 2"
ok "unparsable document" "$(printf 'a: [1, 2\n' | "$S" validate done - | head -1 | cut -c1-24)" "invalid document: line 1"

# the receiver: a good message, and a fault answered as the bot answers it
ok "receive ok" "$("$S" receive "$FX/done-valid.yml")" "ok done u2484"
out="$("$S" receive "$FX/done-bad-sha.yml" 2>/dev/null)"; rc=$?
ok "receive A line" "$out" "A u2484: invalid prs[0].sha"
ok "receive exit" "$rc" "1"
ok "receive unknown msg" "$(printf 'msg: HELLO\nunit: u1\n' | "$S" receive - 2>/dev/null)" "A u1: invalid msg"

# the YAML subset: block scalars, flow lists, comments, quotes, nested lists
cat >"$tmp/y.yml" <<'Y'
# a comment
a: "x # not a comment"   # a comment
b: [1, "two, three", four]
c: |
  line one
  # kept
d:
  - k: 1
    l:
      - m: n
  - 'it''s'
e: {p: 1, q: "r:s"}
Y
ok "yaml subset" "$("$S" json "$tmp/y.yml")" '{"a": "x # not a comment", "b": [1, "two, three", "four"], "c": "line one\n# kept", "d": [{"k": 1, "l": [{"m": "n"}]}, "it'"'"'s"], "e": {"p": 1, "q": "r:s"}}'

# new with overrides, and render
ok "new override" "$("$S" new orchestrator bot=b9 depth=2 | sed -n '2p;5p' | tr '\n' ' ')" "bot: b9 depth: 2 "
"$S" new pr >"$tmp/pr.yml"
ok "render pr ends with Refs" "$("$S" render pr "$tmp/pr.yml" | tail -1)" "Refs #2484"
ok "render issue" "$("$S" new issue | "$S" render issue - | grep -c '^## \(Goal\|Scope\|Acceptance\)')" "3"
ok "doc has an example that validates" "$("$S" doc q | sed -n '/^```yaml/,/^```/p' | sed '1d;$d' | "$S" validate q -)" "valid q"
for k in status blocked esc; do
  ok "new $k validates" "$("$S" new $k | "$S" validate $k -)" "valid $k"
  ok "$k rejects a missing unit" "$("$S" new $k | grep -v '^unit:' | "$S" validate $k - | head -1 | cut -d: -f1)" "invalid unit"
done
ok "receive status" "$("$S" new status | "$S" receive -)" "ok status u2484"
ok "receive bad blocked" "$("$S" new blocked | sed 's/^blocker:.*//' | "$S" receive - 2>/dev/null)" "A u2484: invalid blocker"
# bot-ledger owner (#2632): an optional string, the session id of the bot acting on the ledger
ok "bot-ledger: owner validates" "$("$S" new bot-ledger owner=6b0f2c9e-sess | "$S" validate bot-ledger -)" "valid bot-ledger"
ok "bot-ledger: a non-string owner is refused" "$("$S" new bot-ledger | sed 's/^bot: .*/&\nowner: [a, b]/' | "$S" validate bot-ledger - | head -1 | cut -d: -f1)" "invalid owner"
exit $fail
