#!/usr/bin/env bash
# scripts/e2e/e2e-kind-common.sh's helpers that need no cluster (#2486). The live run is CI's
# kube-prod-e2e job.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

# shellcheck source=../e2e/e2e-kind-common.sh
. "$ROOT/scripts/e2e/e2e-kind-common.sh"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# #3154: e2e_owner_signin over a forward that answers on the third try. `signin <E2E_SIGNIN_NOW>`: its status, token and the requests made.
signin() {
  (
    E2E_SIGNIN_NOW="$1" E2E_PF_PID="" posts=0
    : >"$work/curl"
    k() { echo pod/x; }
    k_bg() { :; }
    sleep() { :; }
    curl() {
      case "$*" in *POST*) echo post >>"$work/curl" ;; *) echo probe >>"$work/curl"; return 7 ;; esac
      [ "$(grep -c post "$work/curl")" -ge "${ANSWERS_AT:-3}" ] || return 7
      echo '{"access_token":"t1"}'
    }
    e2e_owner_signin n; rc=$?
    echo "rc=$rc token=$MICOLD_E2E_OWNER_TOKEN probes=$(grep -c probe "$work/curl") posts=$(grep -c post "$work/curl")"
  )
}
got="$(signin 1)"
[ "$got" = "rc=0 token=t1 probes=0 posts=3" ] && ok "with E2E_SIGNIN_NOW the sign-in tries the exchange until the forward answers" || fail "the sign-in with E2E_SIGNIN_NOW: $got"
got="$(ANSWERS_AT=99 signin 1)"
[ "$got" = "rc=1 token= probes=0 posts=30" ] && ok "with E2E_SIGNIN_NOW the sign-in gives up after 30 tries" || fail "a forward that never answers: $got"
got="$(ANSWERS_AT=1 signin "")"
[ "$got" = "rc=0 token=t1 probes=30 posts=1" ] && ok "without E2E_SIGNIN_NOW the sign-in keeps its wait and asks once" || fail "the default sign-in: $got"

# #2689: e2e_wait_gone and e2e_client_call over fake kubectl and websocat on PATH.
mkdir -p "$work/bin"
cat >"$work/bin/kubectl" <<'EOF'
#!/usr/bin/env bash
n="$(cat "$FAKE_STATE" 2>/dev/null || echo 0)"
echo $((n + 1)) >"$FAKE_STATE"
[ "$n" -lt "${FAKE_LEFT:-0}" ] && echo "pod/x"
exit 0
EOF
cat >"$work/bin/websocat" <<'EOF'
#!/usr/bin/env bash
cat >"$FAKE_SENT"
printf '%s\n' '{"id": 9, "type": "other"}' '{"id": 7, "rows": []}'
EOF
chmod +x "$work/bin/kubectl" "$work/bin/websocat"
CLUSTER=fake
if PATH="$work/bin:$PATH" FAKE_STATE="$work/s1" FAKE_LEFT=2 E2E_POLL=0 e2e_wait_gone ns pod a=b 5; then
  ok "e2e_wait_gone returns once the objects are gone"
else
  fail "e2e_wait_gone returns once the objects are gone"
fi
if PATH="$work/bin:$PATH" FAKE_STATE="$work/s2" FAKE_LEFT=9 E2E_POLL=0 e2e_wait_gone ns pod a=b 3; then
  fail "e2e_wait_gone fails while an object stays"
else
  ok "e2e_wait_gone fails while an object stays"
fi
if command -v jq >/dev/null 2>&1; then
  reply="$(PATH="$work/bin:$PATH" FAKE_SENT="$work/sent" MICOLD_E2E_OWNER_TOKEN=tok MICOLD_E2E_CLIENT_URL=ws://x PROV_CALL_WAIT=0 \
    e2e_client_call '{"id": 7, "type": "list_provisioned_daemons"}')"
  [ "$reply" = '{"id":7,"rows":[]}' ] && ok "e2e_client_call prints the reply with its id" || fail "e2e_client_call reply ($reply)"
  [ "$(head -n1 "$work/sent")" = '{"type":"auth","token":"tok"}' ] && ok "e2e_client_call signs in first" || fail "e2e_client_call signs in first"

  # #3279: e2e_wait_state over a daemon that is `stopping` for the first FAKE_LEFT looks.
  cat >"$work/bin/websocat" <<'EOF'
#!/usr/bin/env bash
cat >/dev/null
n="$(cat "$FAKE_STATE" 2>/dev/null || echo 0)"
echo $((n + 1)) >"$FAKE_STATE"
st=stopped
[ "$n" -ge "${FAKE_LEFT:-0}" ] || st=stopping
printf '{"id": 3, "rows": [{"id": "other", "state": "running"}, {"id": "d1", "state": "%s"}]}\n' "$st"
EOF
  wait_state() {
    PATH="$work/bin:$PATH" FAKE_STATE="$work/$1" FAKE_LEFT="$2" E2E_POLL=0 PROV_CALL_WAIT=0 \
      MICOLD_E2E_OWNER_TOKEN=tok MICOLD_E2E_CLIENT_URL=ws://x e2e_wait_state d1 stopped 3 2>&1
  }
  if wait_state s3 2 >/dev/null && [ "$(cat "$work/s3")" = 3 ]; then
    ok "e2e_wait_state returns once the daemon is in the state"
  else
    fail "e2e_wait_state returns once the daemon is in the state"
  fi
  if got="$(wait_state s4 9)"; then
    fail "e2e_wait_state fails while the daemon stays in another state"
  elif grep -q "d1 is stopping, not stopped" <<<"$got"; then
    ok "e2e_wait_state fails while the daemon stays in another state"
  else
    fail "e2e_wait_state message: $got"
  fi

  # #3279, the fault and the fix: the pod is gone but the row stays `stopping` for FAKE_LEFT more looks, and a
  # remove is refused until then.
  cat >"$work/bin/websocat" <<'EOF'
#!/usr/bin/env bash
req="$(tail -n1)"
n="$(cat "$FAKE_STATE" 2>/dev/null || echo 0)"
st=stopped
[ "$n" -ge "${FAKE_LEFT:-0}" ] || st=stopping
case "$req" in
  *remove_provisioned_daemon*)
    if [ "$st" = stopped ]; then
      printf '{"id": 11, "type": "removed", "leftovers": []}\n'
    else
      printf '{"id": 11, "type": "error", "code": "not_allowed"}\n'
    fi
    ;;
  *)
    echo $((n + 1)) >"$FAKE_STATE"
    printf '{"id": 3, "rows": [{"id": "d1", "state": "%s"}]}\n' "$st"
    ;;
esac
EOF
  stopping() {
    PATH="$work/bin:$PATH" FAKE_STATE="$work/$1" FAKE_LEFT=2 E2E_POLL=0 PROV_CALL_WAIT=0 \
      MICOLD_E2E_OWNER_TOKEN=tok MICOLD_E2E_CLIENT_URL=ws://x "${@:2}" 2>&1
  }
  if got="$(stopping s5 e2e_remove_daemon d1)"; then
    fail "e2e_remove_daemon fails on a refused remove"
  elif grep -q "not_allowed" <<<"$got"; then
    ok "e2e_remove_daemon fails on a refused remove, printing the reply"
  else
    fail "e2e_remove_daemon message: $got"
  fi
  if stopping s6 e2e_wait_state d1 stopped >/dev/null && stopping s6 e2e_remove_daemon d1 >/dev/null; then
    ok "a remove after e2e_wait_state is done"
  else
    fail "a remove after e2e_wait_state is done"
  fi

  # #3300: the orchestrator drains a daemon before it answers a remove, so the helper waits longer than 3 s for the reply.
  reply_wait() { (
    e2e_client_call() { echo "${PROV_CALL_WAIT:-unset}" >"$work/wait"; echo '{"id": 11, "type": "removed"}'; }
    [ -z "$1" ] || PROV_CALL_WAIT="$1"
    e2e_remove_daemon d1 >/dev/null && cat "$work/wait"
  ); }
  got="$(unset PROV_CALL_WAIT; reply_wait "") $(reply_wait 0)"
  [ "$got" = "10 0" ] && ok "e2e_remove_daemon waits 10 s for the reply unless PROV_CALL_WAIT says otherwise" || fail "the reply wait of a remove: $got"
fi

# #3300: in these checks every remove whose result is checked goes through e2e_remove_daemon, and one that follows a
# stop waits for `stopped` first.
for f in listener coordinator; do
  got="$(grep -A1 'remove_provisioned_daemon' "$ROOT/scripts/e2e/e2e-kind-$f.sh" | grep -E "_fail .*[Rr]emove (request|during|with)")"
  [ -z "$got" ] && ok "e2e-kind-$f.sh discards no checked remove's reply" || fail "e2e-kind-$f.sh discards a remove's reply: $got"
done
for pair in 'listener did' 'coordinator wd'; do
  read -r f v <<<"$pair"
  awk -v v="\"\$$v\"" 'index($0, "e2e_wait_state " v " stopped") { w = 1 } index($0, "e2e_remove_daemon " v) { if (w) found = 1; exit } END { exit !found }' \
    "$ROOT/scripts/e2e/e2e-kind-$f.sh" && ok "e2e-kind-$f.sh waits for stopped before it removes \$$v" ||
    fail "e2e-kind-$f.sh does not wait for stopped before it removes \$$v"
done

# check printing and the registry comparison (#2657 T013a, P8): a shard's printed `check:` lines must cover its rows.
reg="$work/inventory.txt"
printf '# comment\nA1|demo|one\nA2|demo|two\nA3|demo|three\nZ1|other|elsewhere\nM1|pending-M2|later\n' >"$reg"
CHECKS_LOG="$work/checks.log"
CHECK_SKIP_ALLOWED="A2"
: >"$CHECKS_LOG"
out="$( { check_ok A1; check_skip A2 "waits for #1742"; } 2>&1)"
[ "$out" = "e2e-kind: check: A1 ok
e2e-kind: check: A2 skip waits for #1742" ] || [ "$out" = "check: A1 ok
check: A2 skip waits for #1742" ] && ok "check_ok and check_skip print their line" || fail "check lines: $out"
check_ok A1 >/dev/null; check_skip A2 x >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "missing check: A3" <<<"$out" && ! grep -q "Z1\|M1" <<<"$out"; then ok "compare_registry names the row with no check line and ignores other shards and pending rows"; else fail "compare_registry missing (rc $rc): $out"; fi
check_ok A3 >/dev/null
compare_registry demo "$reg" >/dev/null 2>&1 && ok "compare_registry passes when every row printed a check line (a skip on an allow-listed row counts)" || fail "compare_registry complete"
: >"$CHECKS_LOG"
check_fail A1 "why not" >/dev/null 2>&1; check_ok A2 >/dev/null; check_ok A3 >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "failed check: A1" <<<"$out"; then ok "a FAILED check fails the comparison"; else fail "failed row (rc $rc): $out"; fi
: >"$CHECKS_LOG"
run_check A1 true >/dev/null; run_check A2 false >/dev/null 2>&1; rcc=$?
if [ "$rcc" -ne 0 ] && grep -q '^check: A1 ok$' "$CHECKS_LOG" && grep -q '^check: A2 FAILED' "$CHECKS_LOG"; then ok "run_check records ok or FAILED from the command's status"; else fail "run_check: $(cat "$CHECKS_LOG")"; fi

# A skip is allowed only for the allow-listed rows; a log left by an earlier run does not vouch for a new one.
: >"$CHECKS_LOG"
check_skip A1 "not wanted" >/dev/null; check_ok A2 >/dev/null; check_ok A3 >/dev/null
out="$(compare_registry demo "$reg" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ] && grep -q "skipped check not allowed to skip: A1" <<<"$out"; then ok "a skip on a row outside CHECK_SKIP_ALLOWED fails the comparison"; else fail "skip A1 (rc $rc): $out"; fi
printf 'check: A1 ok\ncheck: A2 ok\ncheck: A3 ok\n' >"$work/stale.log"
out="$(CHECKS_LOG="$work/stale.log" ROOT="$ROOT" bash -c '. "$ROOT/scripts/e2e/e2e-kind-common.sh"; wc -l <"$CHECKS_LOG"' 2>&1)"
[ "$out" = 0 ] && ok "sourcing the harness truncates a CHECKS_LOG left by an earlier run" || fail "stale CHECKS_LOG kept: $out"
# #2689 L07: killing a background k_bg job stops kubectl itself, so a port-forward frees its port.
mkdir -p "$work/bin"
printf '#!/bin/sh\nexec sleep 3%s\n' 07 >"$work/bin/kubectl"; chmod +x "$work/bin/kubectl"
(
  PATH="$work/bin:$PATH" CLUSTER=demo
  k_bg -n x port-forward pod/p 18730:8730 >/dev/null 2>&1 &
  pf=$!; sleep 0.3; kill "$pf"; wait "$pf" 2>/dev/null; sleep 0.2
  if pgrep -f "sleep 307" >/dev/null; then pkill -f "sleep 307"; exit 1; fi
) && ok "killing a k_bg port-forward stops kubectl" || fail "a killed k_bg left kubectl running"
if grep -nE '(^|[^_])k -n [^|]*port-forward[^|]*&[[:space:]]*$' "$ROOT/scripts/e2e/e2e-kind-common.sh" "$ROOT/scripts/e2e/e2e-kind-local.sh" "$ROOT/scripts/e2e/e2e-kind-listener.sh"; then fail "a port-forward is backgrounded through k, not k_bg"; else ok "every backgrounded port-forward uses k_bg"; fi
# #2657 upgrade M8: a registry pull failure in a log is told from a fault of the code under test.
printf 'Error from server (BadRequest): container "postgres" in pod "micold-postgres-0" is waiting to start: trying and failing to pull image\n' >"$work/pull.log"
printf 'migration failed at dumped: pg_dump: error: connection refused\n' >"$work/other.log"
image_pull_failed "$work/pull.log" && ! image_pull_failed "$work/other.log" && ! image_pull_failed "$work/none.log" \
  && ok "image_pull_failed tells a failed pull from another failure" || fail "image_pull_failed"
# BUG-2829: parts c and d of e2e-kind-local.sh sign in again on every look; the token and the forward's pid must reach the next look, or
# each one leaks a forward on 18730 and the row after it runs on an expired token. `looks <case>`: state_kept over stubs, the case
# breaking one thing.
kept="$(sed -n '/^kept_miss() {/,/^}/p; /^state_kept() {/,/^}/p; /^c_unlinked() {/,/^}/p' "$ROOT/scripts/e2e/e2e-kind-local.sh")"
looks() {
  local broken="$1" signins=0 NS=n co_id=c1 co_users=u1 co_daemon=d1 co_worker=w1 CO_HOME=/h CO_TALK=t1 co_talk=p1
  local CO_RECORDS=/r CO_WORKER_DIR=/w CO_TALK_FILE=/t.jsonl
  eval "$kept"
  sleep() { SECONDS=$((SECONDS + 60)); }; say() { echo "$*"; }; phase_note() { :; }; co_diagnose() { :; }
  e2e_owner_signin() { signins=$((signins + 1)); }
  co_runtime() { case "$1" in state) echo running ;; *) echo 0 ;; esac; }
  co_daemon_now() { if [ "$broken" = daemon ] || { [ "$broken" = second-look ] && [ "$signins" = 2 ]; }; then echo d2; else echo d1; fi; }
  co_daemon_status() { if [ "$broken" = offline ]; then echo offline; else echo online; fi; }
  # The user's daemon (#3074) and the coordinator's.
  k() { printf 'daemoninstance.micold.dev/micold-%s\n' u1 d1; [ "$broken" != instance ] || echo daemoninstance.micold.dev/micold-d2; }
  co_exec() {
    case "$broken $1" in
      "record "*/r/w1.json) return 1 ;;
      "login "*.credentials.json | "talk "*/t.jsonl) return 1 ;;
      *.credentials.json) echo '{"sentinel":true}' ;;
      */r/w1.json) echo '{"schema_version":1,"project":"/w","session":{"id":"w1"}}' ;;
      */t.jsonl) echo 'an answer to keep' ;;
    esac
  }
  # The worker's session is not listed as running and has no unit: neither is asked for.
  e2e_client_call() { case "$1" in *open_transcript*) echo '{"entries":[{"text":"an answer to keep"}]}' ;; *) echo '{"rows":[{"id":"x-t1"}]}' ;; esac; }
  state_kept test; echo "rc=$? signins=$signins"
}
got="$(looks none | tail -1)"
[ "$got" = "rc=0 signins=2" ] && ok "each look of parts c and d signs in in the main shell" || fail "the sign-ins of parts c and d: $got"
got="$(looks second-look | tail -1)"
[ "$got" = "rc=0 signins=4" ] && ok "a change on the second look starts the two looks again" || fail "the second look: $got"
for broken in daemon instance offline login record talk; do
  got="$(looks "$broken" 2>&1)"
  grep -q '^rc=1' <<<"$got" && grep -q '^test: ' <<<"$got" && ok "a lost $broken fails the row" || fail "a lost $broken: $got"
done
grep -q e2e_owner_signin < <(sed -n '/^c_unlinked() {/,/^}/p' <<<"$kept" | grep -E '^  (e2e_owner_signin|k -n )' | sed -n 1p) \
  && ok "the unlinked row signs in before it waits" || fail "c_unlinked runs on the token of an earlier row"
echo "$cases cases, $failures failures"
[ "$failures" -eq 0 ]
