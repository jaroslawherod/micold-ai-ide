#!/usr/bin/env bash
# scripts/autopilot/bot-live.sh (#2552): builds the live JSON bot-status.sh takes via --live from the
# bot ledger, a list_sessions dump and `gh` (stubbed here); the result renders through bot-status.sh.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
L="$ROOT/scripts/autopilot/bot-live.sh"
FX="$ROOT/scripts/tests/fixtures/bot-status"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

mkdir -p "$tmp/bin"
cat >"$tmp/bin/gh" <<'G'
#!/usr/bin/env bash
[ "$1 $2" = "pr view" ] || exit 1
[ "$4 $5" = "--repo o/r" ] || exit 1
case "$3" in
  2550) echo '{"statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"},{"status":"COMPLETED","conclusion":"SUCCESS"},{"status":"COMPLETED","conclusion":"NEUTRAL"},{"status":"IN_PROGRESS","conclusion":""}]}' ;;
  2541) echo '{"statusCheckRollup":[{"context":"ci/legacy","state":"FAILURE"},{"context":"ci/old","state":"ERROR"},{"context":"ci/wait","state":"PENDING"},{"context":"ci/exp","state":"EXPECTED"},{"context":"ci/ok","state":"SUCCESS"}]}' ;;
  2540) echo '{"statusCheckRollup":[{"name":"clippy","status":"COMPLETED","conclusion":"FAILURE"}]}' ;;
  *) exit 1 ;;
esac
G
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH"
echo '{"sessions":[{"id":"s-aaa","activity":"working"},{"id":"s-bbb","activity":"awaiting_input"}]}' >"$tmp/sessions.json"

"$L" --ledger "$FX/bot.yml" --repo o/r --sessions "$tmp/sessions.json" --gate PASS >"$tmp/live.json"
ok "activity from the session list" "$(jq -r '.units.u2484.activity, .units.u2486.activity' "$tmp/live.json" | tr '\n' ' ')" "working awaiting_input "
ok "checks from gh" "$(jq -r '.units.u2484.checks' "$tmp/live.json")" "pass 3, pending 1, failed none"
ok "a unit with no PR has no checks" "$(jq -r '.units.u2486.checks' "$tmp/live.json")" "none"
ok "a unit without a session is n/a" "$(jq -r '.units.u2480.activity' "$tmp/live.json")" "n/a"
ok "a failed check is named" "$(jq -r '.units.u2480.checks' "$tmp/live.json")" "pass 0, pending 0, failed clippy"
ok "gate passed through" "$(jq -r '.gate' "$tmp/live.json")" "PASS"
ok "without --gate the gate is n/a, nothing is probed" "$("$L" --ledger "$FX/bot.yml" --repo o/r | jq -r '.gate')" "n/a"
ok "the script has no gate probe" "$(grep -c 'supervisor.sh' "$ROOT/scripts/autopilot/bot-live.sh")" "0"
ok "queued unit is left out" "$(jq -r '.units | has("u2490")' "$tmp/live.json")" "false"
ok "bot-status.sh renders it" "$("$ROOT/scripts/autopilot/bot-status.sh" --ledger "$FX/bot.yml" --live "$tmp/live.json" | grep -c 'working')" "1"
sed 's/2540/2541/' "$FX/bot.yml" >"$tmp/legacy.yml"
ok "legacy statuses: FAILURE/ERROR red, PENDING/EXPECTED running" "$("$L" --ledger "$tmp/legacy.yml" --repo o/r --gate PASS | jq -r '.units.u2480.checks')" "pass 1, pending 2, failed ci/legacy/ci/old"
ok "no repo is exit 2" "$(env -u GH_REPO "$L" --ledger "$FX/bot.yml" --gate PASS >/dev/null 2>&1; echo $?)" "2"
"$L" 2>/dev/null; ok "no ledger is a usage error" "$?" "2"
exit $fail
