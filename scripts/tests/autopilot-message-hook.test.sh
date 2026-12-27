#!/usr/bin/env bash
# scripts/autopilot/message-hook.sh (#2727): a PreToolUse hook on send_parent_input and
# send_session_input. A body whose first line is `msg: <KIND>` is validated with schema.sh and an
# invalid one is blocked (exit 2) with the failing field; any other input passes unchecked.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
H="$ROOT/scripts/autopilot/message-hook.sh"
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
run() { jq -nc --arg t "$1" '{tool_name: "mcp__micold__send_parent_input", tool_input: {text: $t}}' | "$H" 2>&1; echo "rc=$?"; }

valid=$'msg: STATUS\nunit: u1\nissue: 2484\nstate: running\nsummary: "Schemas merged, writers next"'
ok "a valid message passes" "$(run "$valid")" "rc=0"
bad=$'msg: STATUS\nunit: u1\nissue: 2484\nstate: bogus\nsummary: "x"'
out="$(run "$bad")"
ok "an invalid message is blocked" "$(tail -1 <<<"$out")" "rc=2"
ok "the failing field is named" "$(grep -c 'state' <<<"$out" | sed 's/^0$/none/;s/^[1-9].*$/named/')" "named"
ok "an unknown kind is blocked" "$(run $'msg: NOPE\nunit: u1' | tail -1)" "rc=2"
ok "a slash command passes" "$(run '/clear')" "rc=0"
ok "a resume command passes" "$(run '/speckit-autopilot resume')" "rc=0"
ok "a plain prompt passes" "$(run 'please check the PR')" "rc=0"
ok "msg: not on the first line passes" "$(run $'hello\nmsg: STATUS\nbogus')" "rc=0"
ok "no input passes" "$("$H" </dev/null 2>&1; echo "rc=$?")" "rc=0"
exit $fail
