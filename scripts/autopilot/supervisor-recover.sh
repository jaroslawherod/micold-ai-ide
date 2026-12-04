#!/usr/bin/env bash
# Sourced by supervisor.sh: the `recover` family (#1814). Classifies one run of the supervisor from
# its run-status JSON and the session metadata of `list_sessions`; prints, never calls gh or MCP.
# Uses die, hdr, LEDGER from supervisor.sh. Bash 3.2: no associative arrays, no mapfile.
# Contract: specs/1814-supervisor-watch-recovery/contracts/recover-cli.md; decision order:
# specs/1814-supervisor-watch-recovery/data-model.md.

# rc_limit <VAR> <default>: prints `<value> <env|default>`; a set value that is not a positive whole
# number exits 2 naming the variable.
rc_limit() {
  local v
  eval "v=\"\${$1-}\""
  if [ -z "${v}" ] && eval "[ -z \"\${$1+x}\" ]"; then echo "$2 default"; return 0; fi
  case "$v" in ''|*[!0-9]*) die "$1 must be a positive whole number, got '$v'" ;; esac
  [ "$v" -gt 0 ] 2>/dev/null || die "$1 must be a positive whole number, got '$v'"
  echo "$v env"
}
# rc_limits: sets DWELL, RESTART_CAP, CONTEXT_CAP and their sources (DWELL_SRC, ...).
rc_limits() {
  local l
  l="$(rc_limit AUTOPILOT_SUP_DWELL 1800)" || exit 2; DWELL="${l% *}"; DWELL_SRC="${l#* }"
  l="$(rc_limit AUTOPILOT_SUP_RESTART_CAP 2)" || exit 2; RESTART_CAP="${l% *}"; RESTART_CAP_SRC="${l#* }"
  l="$(rc_limit AUTOPILOT_SUP_CONTEXT_CAP 150000)" || exit 2; CONTEXT_CAP="${l% *}"; CONTEXT_CAP_SRC="${l#* }"
}
# shellcheck source=supervisor-ledger.sh
. "$(dirname "${BASH_SOURCE[0]}")/supervisor-ledger.sh"
rc_age() { local a=$(($1 - $2)); [ "$a" -lt 0 ] && a=0; echo "$a"; } # now, then -> max(0, now - then)

# rc_dead <lifecycle> <activity>: success when the session has no running process (research D5).
rc_dead() {
  case "$1" in idle|failed|interrupted_resumable|stopped) return 0 ;; esac
  case "$2" in ended|stopped) return 0 ;; esac
  return 1
}

# rc_rows <branch>: the branch's *Interventions* rows as `<epoch> <kind>` lines, oldest first.
rc_rows() {
  sl_interventions "$LEDGER" "$1" | awk -F'|' '{ for (i = 3; i <= 4; i++) gsub(/^ +| +$/, "", $i)
    if ($3 ~ /^[0-9]+$/) print $3, $4 }' | sort -n -s -k1,1
}
# rc_newest <rows> <min> <kind>...: the newest epoch among the rows of those kinds at or after <min>,
# or empty.
rc_newest() {
  local rows="$1" min="$2"; shift 2
  printf '%s\n' "$rows" | awk -v min="$min" -v kinds=" $* " '
    $1 >= min && index(kinds, " " $2 " ") { if ($1 > m || m == "") m = $1 } END { if (m != "") print m }'
}
# rc_count <rows> <kind>: how many rows of that kind.
rc_count() { printf '%s\n' "$1" | awk -v k="$2" '$2 == k { n++ } END { print n + 0 }'; }

# rc_ladder <rows> <episode-start> <now>: prints `<action> <reason>` for a stalled run.
rc_ladder() {
  local rows="$1" e="$2" now="$3" n i esc
  n="$(rc_newest "$rows" "$e" nudge)"
  i="$(rc_newest "$rows" "$e" interrupt-resume clear-resume)"
  esc="$(rc_newest "$rows" "$e" escalate)"
  if [ -n "$i" ]; then
    if [ "$(rc_age "$now" "$i")" -lt "$DWELL" ]; then echo "none stalled-wait"
    elif [ -n "$esc" ]; then echo "none escalated"
    else echo "escalate stalled-spent"; fi
  elif [ -n "$n" ]; then
    if [ "$(rc_age "$now" "$n")" -lt "$DWELL" ]; then echo "none stalled-wait"; else echo "interrupt-resume stalled-nudged"; fi
  else echo "nudge stalled-first"; fi
}

recover_classify() {
  local run="" sessions="" session="" have_sessions=0 branch="" now="" me="" started="" grace="" escalated=no
  while [ $# -gt 0 ]; do
    case "$1" in
      --run|--sessions|--session|--branch|--now|--me|--started|--grace|--escalated)
        [ $# -ge 2 ] || die "$1 needs a value" ;;
    esac
    case "$1" in
      --run) run="$2" ;; --sessions) sessions="$2"; have_sessions=1 ;; --session) session="$2" ;;
      --branch) branch="$2" ;; --now) now="$2" ;; --me) me="$2" ;; --started) started="$2" ;;
      --grace) grace="$2" ;; --escalated) escalated="$2"; case "$2" in yes|no) ;; *) die "--escalated takes yes or no" ;; esac ;;
      *) die "unknown classify option $1" ;;
    esac
    shift 2
  done
  rc_limits
  [ -n "$run" ] || die "recover classify needs --run <run-status.json|->"
  [ -n "$branch" ] || die "recover classify needs --branch <branch>"
  case "$now" in ''|*[!0-9]*) die "recover classify needs --now <epoch seconds>" ;; esac
  [ "$run" = - ] && [ "$sessions" = - ] && die "--run and --sessions cannot both read stdin"

  local rjson state since
  if [ "$run" = - ]; then rjson="$(cat)"; else [ -f "$run" ] || die "no run-status file $run"; rjson="$(cat "$run")"; fi
  state="$(printf '%s' "$rjson" | jq -r '.state // empty' 2>/dev/null)" || true
  [ -n "$state" ] || die "unreadable run-status: no state"
  since="$(printf '%s' "$rjson" | jq -r '.since // empty | tostring' 2>/dev/null)" || true
  case "$since" in ''|*[!0-9]*) since=0 ;; esac
  case "$state" in done|dead-no-ledger|asking|stuck|blocked|waiting-ci|running) ;; *) die "unknown run-status state $state" ;; esac

  # The session list: an array or {sessions: [...]}; missing, invalid or empty is unreadable.
  local sjson="" rows="" readable=0
  if [ "$have_sessions" = 1 ]; then
    if [ "$sessions" = - ]; then sjson="$(cat)"; elif [ -f "$sessions" ]; then sjson="$(cat "$sessions")"; fi
  fi
  rows="$(printf '%s' "$sjson" | jq -c 'if type == "array" then . elif type == "object" and (.sessions | type) == "array" then .sessions else error("no sessions") end
    | if length > 0 then . else error("empty") end' 2>/dev/null)" && [ -n "$rows" ] && readable=1

  # The session's row: found lifecycle activity parent last_activity context_tokens (`-` when absent).
  local found=0 lc=- ac=- parent=- last=- ctx=-
  if [ "$readable" = 1 ] && [ -n "$session" ]; then
    local line
    line="$(printf '%s' "$rows" | jq -r --arg id "$session" '
      [.[] | objects | select(.ref == $id)] | first // empty
      | [ (.lifecycle // "-"), (.activity // "-"), (.parent // "-"),
          (.last_activity // "-" | tostring), (.context_tokens // "-" | tostring) ] | join(" ")' 2>/dev/null)"
    [ -n "$line" ] && { found=1; read -r lc ac parent last ctx <<<"$line"; }
  fi

  # 1-3: done, foreign, dead-no-ledger; 4: unreadable list; 5: blocked.
  [ "$state" = done ] && { echo "none done"; return 0; }
  if [ -n "$me" ] && [ "$parent" != - ] && [ "$parent" != "$me" ]; then echo "none foreign"; return 0; fi
  if [ "$state" = dead-no-ledger ]; then
    case "$started" in ''|*[!0-9]*) die "a dead-no-ledger run needs --started <epoch seconds>" ;; esac
    if [ -z "$grace" ]; then [ -f "$LEDGER" ] && grace="$(hdr Grace)"; [ -n "$grace" ] || grace=600; fi
    case "$grace" in *[!0-9]*) die "--grace is whole seconds" ;; esac
    if [ "$(rc_age "$now" "$started")" -le "$grace" ]; then echo "none grace"; else echo "report lost-grace"; fi
    return 0
  fi
  [ "$readable" = 1 ] || { echo "none sessions-unreadable"; return 0; }
  [ "$state" = blocked ] && { echo "report blocked"; return 0; }
  local rows nrest newest_restart esc
  rows="$(rc_rows "$branch")"
  # 6: dead (absent, no Session cell, or no running process): restart under the cap, then escalate once.
  if [ "$found" = 0 ] || rc_dead "$lc" "$ac"; then
    nrest="$(rc_count "$rows" restart)"
    [ "$nrest" -lt "$RESTART_CAP" ] && { echo "restart dead"; return 0; }
    newest_restart="$(rc_newest "$rows" 0 restart)"
    esc="$(rc_newest "$rows" "${newest_restart:-0}" escalate)"
    if [ -n "$esc" ]; then echo "none escalated"; else echo "escalate dead-cap"; fi
    return 0
  fi
  # 7: asking; 8: over the context cap; 9: stalled.
  [ "$state" = asking ] && { echo "route asking"; return 0; }
  local stalled=0 overcap=0 e="$since"
  [ "$state" = stuck ] && stalled=1
  if [ "$state" = running ]; then
    case "$last" in -|*[!0-9]*) ;; *)
      if [ "$(rc_age "$now" "$last")" -gt "$DWELL" ]; then
        stalled=1; e=$((last - 60)); [ "$e" -lt 0 ] && e=0
      fi ;;
    esac
  fi
  case "$ctx" in -|*[!0-9]*) ;; *) [ "$ctx" -gt "$CONTEXT_CAP" ] && overcap=1 ;; esac
  if [ "$overcap" = 1 ]; then
    if [ -z "$(rc_newest "$rows" "$since" clear-resume)" ]; then echo "clear-resume over-cap"; return 0; fi
    [ "$stalled" = 0 ] && { echo "none over-cap-done"; return 0; }
  fi
  [ "$stalled" = 1 ] && { rc_ladder "$rows" "$e" "$now"; return 0; }
  [ "$escalated" = yes ] && { echo "none recovered"; return 0; }
  echo "none healthy"
}

# recover_record <branch> <epoch> <kind>: appends one *Interventions* row and prints it.
recover_record() {
  [ $# -eq 3 ] || die "usage: recover record <branch> <epoch seconds> <kind>"
  sl_intervention_add "$LEDGER" "$1" "$2" "$3" || exit 2
}

# recover_escalation <issue> <branch> <reason>: the report text for the person.
recover_escalation() {
  [ $# -eq 3 ] || die "usage: recover escalation <issue> <branch> <reason>"
  rc_limits
  printf '#%s %s: no convergence (%s)\n' "$1" "$2" "$3"
  printf 'limits: dwell %ss, restart cap %s, context cap %s\n' "$DWELL" "$RESTART_CAP" "$CONTEXT_CAP"
  rc_rows "$2"
}

recover_cmd() {
  local sub="${1:-}"; [ $# -gt 0 ] && shift
  case "$sub" in
    limits)
      [ $# -eq 0 ] || die "usage: recover limits"
      rc_limits
      echo "dwell $DWELL $DWELL_SRC"; echo "restart-cap $RESTART_CAP $RESTART_CAP_SRC"
      echo "context-cap $CONTEXT_CAP $CONTEXT_CAP_SRC" ;;
    classify) recover_classify "$@" ;;
    record) recover_record "$@" ;;
    escalation) recover_escalation "$@" ;;
    *) die "usage: recover limits|classify|record|escalation" ;;
  esac
}
