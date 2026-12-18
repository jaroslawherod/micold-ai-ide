#!/usr/bin/env bash
# Decisions of the autopilot supervisor skill, reproducible from fixtures: the supervisor ledger
# (.autopilot/supervisor.md) and the start gate and queue. Prints; never calls gh or MCP.
# Usage: supervisor.sh <ledger init|owner|set|get|table | next | touches | overlap | gate | cap | map | retry | check-owner | route add|next|state|answer|gate|compose|sent|overdue|target|drop|table | recover limits|classify|record|escalation> [--ledger <file>] ...
# Exit: 0 answered, 1 gate FAIL, 2 usage error or malformed ledger.
# Contract: specs/1813-supervisor-skill/contracts/supervisor-cli.md (bash 3.2: no associative arrays);
# recover: specs/1814-supervisor-watch-recovery/contracts/recover-cli.md
STATES="queued starting running awaiting_input done failed lost skipped"
FIELDS="Issue State Touches Worktree Session Started Tries Note Parent"
LEDGER=".autopilot/supervisor.md"

die() { echo "supervisor.sh: $*" >&2; exit 2; }

# Pull `--ledger <f>` out of the arguments wherever it stands; the rest stays in ARGS.
ARGS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --ledger) [ $# -ge 2 ] || die "--ledger needs a file"; LEDGER="$2"; shift 2 ;;
    *) ARGS[${#ARGS[@]}]="$1"; shift ;;
  esac
done
set -- ${ARGS[@]+"${ARGS[@]}"}
[ $# -ge 1 ] || die "usage: supervisor.sh <ledger|next|gate> ..."
cmd="$1"; shift

hdr() { grep -m1 -- "^- \*\*$1\*\*:" "$LEDGER" | sed 's/^- \*\*[A-Za-z]*\*\*: *//'; }
need_ledger() {
  [ -f "$LEDGER" ] || die "no ledger at $LEDGER"
  grep -q '^- \*\*Cap\*\*: [0-9][0-9]*$' "$LEDGER" && grep -q '^| Issue | State |' "$LEDGER" \
    || die "malformed ledger $LEDGER"
}
# rows: one `issue state` pair per ledger row.
rows() { awk -F'|' '$2 ~ /^ *[0-9]+ *$/ { a=$2; b=$3; gsub(/ /,"",a); gsub(/ /,"",b); print a, b }' "$LEDGER"; }
# awaiting_input (a unit parked on a question) frees its slot (#2602); it still holds its paths.
occupied() { rows | awk '$2 == "starting" || $2 == "running"' | wc -l | tr -d ' '; }
# eff_cap: `supervisor.sh cap` is the one source (#2602); the ledger Cap may only lower it. The
# AUTOPILOT_SUP_CAP override stands in for the memory-derived number; unreadable memory keeps the ledger Cap.
eff_cap() {
  local l d; l="$(hdr Cap)"
  d="${AUTOPILOT_SUP_CAP:-$(cap_cmd 2>/dev/null || true)}"
  case "$d" in ''|*[!0-9]*) echo "$l"; return ;; esac
  [ "$d" -lt "$l" ] && echo "$d" || echo "$l"
}
col() { # field name -> column number (1-based among the row's cells)
  local i=0 f; for f in $FIELDS; do i=$((i + 1)); [ "$f" = "$1" ] && { echo "$i"; return; }; done
  die "unknown field $1 (one of: $FIELDS)"
}
# An 8-column ledger (made before the Parent column) has no cell for Parent: writing it would run
# past the closing pipe. Refuse, and say how to migrate.
need_field() {
  [ "$1" = Parent ] && ! grep -q '^| Issue | .*| Parent |$' "$LEDGER" \
    && die "ledger $LEDGER predates the Parent column: add a Parent cell to the header and every row, or re-init"
  return 0
}

ledger_cmd() {
  local sub="${1:-}"; [ $# -gt 0 ] && shift
  case "$sub" in
    init)
      local owner="" cap="" grace=600 source=""
      while [ $# -gt 0 ]; do
        case "$1" in --owner|--cap|--grace|--source) [ $# -ge 2 ] || die "$1 needs a value" ;; esac
        case "$1" in
          --owner) owner="$2"; shift 2 ;; --cap) cap="$2"; shift 2 ;;
          --grace) grace="$2"; shift 2 ;; --source) source="$2"; shift 2 ;;
          -*) die "unknown option $1" ;; *) break ;;
        esac
      done
      [ -e "$LEDGER" ] && die "ledger exists: $LEDGER"
      case "$cap" in ''|*[!0-9]*) die "ledger init needs --cap <number>" ;; esac
      local n; for n in "$@"; do
        case "$n" in ''|*[!0-9]*) die "issue numbers only: $n" ;; esac
      done
      [ "$(printf '%s\n' "$@" | sort | uniq -d | wc -l | tr -d ' ')" = 0 ] || die "duplicate issue numbers"
      mkdir -p "$(dirname "$LEDGER")"
      {
        echo "# Autopilot supervisor ledger"
        echo "- **Owner**: $owner"; echo "- **Cap**: $cap"; echo "- **Grace**: $grace"; echo "- **Source**: $source"
        echo; echo "| Issue | State | Touches | Worktree | Session | Started | Tries | Note | Parent |"
        echo "|---|---|---|---|---|---|---|---|---|"
        for n in "$@"; do
          echo "| $n | queued | - |  |  |  | 0 |  |  |"
        done
      } > "$LEDGER" ;;
    owner)
      need_ledger; [ $# -eq 1 ] || die "usage: ledger owner <id>"
      V="$1" awk '/^- \*\*Owner\*\*:/ { print "- **Owner**: " ENVIRON["V"]; next } { print }' "$LEDGER" > "$LEDGER.tmp" \
        && mv "$LEDGER.tmp" "$LEDGER" ;;
    set)
      need_ledger; [ $# -eq 3 ] || die "usage: ledger set <issue> <field> <value>"
      local c; c="$(col "$2")" || exit 2; need_field "$2"
      case "$3" in *'|'*) die "a cell holds no pipe" ;; esac
      if [ "$2" = State ]; then case " $STATES " in *" $3 "*) ;; *) die "unknown state $3 (one of: $STATES)" ;; esac; fi
      rows | awk -v n="$1" '$1 == n { f = 1 } END { exit !f }' || die "no row for issue $1"
      N="$1" C="$c" V="$3" awk -F'|' -v OFS='|' '
        { k = $2; gsub(/ /, "", k) }
        k == ENVIRON["N"] && $2 ~ /^ *[0-9]+ *$/ { $(ENVIRON["C"] + 1) = " " ENVIRON["V"] " " }
        { print }' "$LEDGER" > "$LEDGER.tmp" && mv "$LEDGER.tmp" "$LEDGER" ;;
    get)
      need_ledger; [ $# -eq 2 ] || die "usage: ledger get <issue> <field>"
      local c; c="$(col "$2")" || exit 2; need_field "$2"
      rows | awk -v n="$1" '$1 == n { f = 1 } END { exit !f }' || die "no row for issue $1"
      N="$1" C="$c" awk -F'|' '{ k = $2; gsub(/ /, "", k) }
        k == ENVIRON["N"] && $2 ~ /^ *[0-9]+ *$/ { v = $(ENVIRON["C"] + 1); gsub(/^ +| +$/, "", v); print v }' "$LEDGER" ;;
    table)
      need_ledger
      echo "cap $(eff_cap) occupied $(occupied)"
      awk -F'|' '$2 ~ /^ *[0-9]+ *$/ { for (i = 2; i <= 9; i++) { gsub(/^ +| +$/, "", $i) }
        printf "#%s %s%s%s\n", $2, $3, ($6 != "" ? " " $6 : ""), ($9 != "" ? " " $9 : "") }' "$LEDGER" ;;
    *) die "usage: ledger init|owner|set|get|table" ;;
  esac
}

# norm_path <p>: strip a leading ./ and everything from the first path component that holds a glob
# character (* ? [), then trailing slashes. A bare glob normalises to the empty path (whole repo).
norm_path() {
  local p="${1#./}"
  p="$(printf '%s' "$p" | sed -E 's#(^|/)[^/]*[*?[].*$##; s#/+$##')"
  echo "$p"
}
# overlap_yes <touches-a> <touches-b>: success when any path equals, or contains, one of the other's.
ov_lists() {
  local a b x y IFS=,
  for a in $1; do
    [ -n "$a" ] && [ "$a" != "-" ] || continue
    x="$(norm_path "$a")"
    for b in $2; do
      [ -n "$b" ] && [ "$b" != "-" ] || continue
      y="$(norm_path "$b")"
      [ -n "$x" ] && [ -n "$y" ] || return 0
      case "$x/" in "$y"/*) return 0 ;; esac
      case "$y/" in "$x"/*) return 0 ;; esac
    done
  done
  return 1
}
overlap_yes() { local r; set -f; ov_lists "$@"; r=$?; set +f; return "$r"; }
overlap_cmd() {
  [ $# -eq 2 ] || die "usage: overlap <touches-a> <touches-b>"
  if overlap_yes "$1" "$2"; then echo yes; else echo no; fi
}

# touches <issue-body-file> [--labels "a b"]: paths on stdout (comma separated, - when none), and
# declared|inferred|none on stderr. A `Touches:` line wins; else `specs/<dir>` paths in the body and
# the flow file of each `flow:<name>` label.
touches_cmd() {
  local body="" labels="" out="" decl l
  while [ $# -gt 0 ]; do
    case "$1" in
      --labels) [ $# -ge 2 ] || die "--labels needs a value"; labels="$2"; shift 2 ;;
      *) body="$1"; shift ;;
    esac
  done
  [ -n "$body" ] && [ -f "$body" ] || die "touches needs an issue body file"
  local key='^[[:space:]]*([-*][[:space:]]+)?\**[Tt]ouches\**:\**[[:space:]]*'
  decl="$(tr -d '\r' < "$body" | { grep -E "$key" || true; } | sed -E "s/$key//" | sed -n '/[^[:space:]]/{p;q;}' | tr ' ,' '\n\n' | sed '/^$/d' | paste -sd, -)"
  if [ -n "$decl" ]; then echo "$decl"; echo declared >&2; return 0; fi
  out="$( { grep -oE 'specs/[0-9]+-[A-Za-z0-9._-]+' "$body" || true
            for l in $labels; do case "$l" in flow:?*) echo ".claude/skills/speckit-autopilot/flows/${l#flow:}.md" ;; esac; done
          } | sort -u | paste -sd, -)"
  if [ -n "$out" ]; then echo "$out"; echo inferred >&2; else echo "-"; echo none >&2; fi
}

# next: queued issues within the cap, ascending, none overlapping a starting or running row, a queued
# row with a lower number, or an earlier pick (FR-004). Empty or `-` Touches is disjoint.
next_cmd() {
  need_ledger
  local slots=$(( $(eff_cap) - $(occupied) ))
  [ "$slots" -gt 0 ] || return 0
  local n st t held picks=0 m mst mt rowt
  # rowt: issue|state|touches per row, ascending by issue.
  rowt="$(awk -F'|' '$2 ~ /^ *[0-9]+ *$/ { for (i = 2; i <= 4; i++) gsub(/ /, "", $i); print $2 "|" $3 "|" $4 }' "$LEDGER" | sort -t'|' -k1,1n)"
  while IFS='|' read -r n st t; do
    [ "$st" = queued ] || continue
    [ "$picks" -lt "$slots" ] || break
    held=0
    while IFS='|' read -r m mst mt; do
      [ "$m" != "$n" ] || continue
      case "$mst" in
        starting|running|awaiting_input) ;;
        queued) [ "$m" -lt "$n" ] || continue ;;
        *) continue ;;
      esac
      if overlap_yes "$t" "$mt"; then held=1; break; fi
    done <<< "$rowt"
    [ "$held" = 0 ] || continue
    echo "$n"; picks=$((picks + 1))
  done <<< "$rowt"
}

load1() {
  [ -n "${AUTOPILOT_SUP_LOAD:-}" ] && { echo "$AUTOPILOT_SUP_LOAD"; return; }
  if [ -r /proc/loadavg ]; then awk '{ print $1 }' /proc/loadavg; return; fi
  uptime | sed -E 's/.*load averages?: *//' | awk '{ gsub(/,/, "", $1); print $1 }'
}
cores() {
  [ -n "${AUTOPILOT_SUP_CORES:-}" ] && { echo "$AUTOPILOT_SUP_CORES"; return; }
  nproc 2>/dev/null || sysctl -n hw.ncpu
}

# cap [--limit-mib N] [--reserve-mib N] [--per-unit-mib N]: max(1, floor((limit - reserve) / per_unit)).
cap_cmd() {
  local lim="" res="${AUTOPILOT_SUP_RESERVE_MIB:-1536}" per="${AUTOPILOT_SUP_PER_UNIT_MIB:-1536}"
  while [ $# -gt 0 ]; do
    case "$1" in --limit-mib|--reserve-mib|--per-unit-mib) [ $# -ge 2 ] || die "$1 needs a value" ;; esac
    case "$1" in
      --limit-mib) lim="$2"; shift 2 ;; --reserve-mib) res="$2"; shift 2 ;; --per-unit-mib) per="$2"; shift 2 ;;
      *) die "unknown cap option $1" ;;
    esac
  done
  [ -n "$lim" ] || lim="$(mem_limit_mib 2>&1)" || die "cannot read the memory limit: $lim"
  local x; for x in "$lim" "$res" "$per"; do
    case "$x" in ''|*[!0-9]*) die "cap needs numeric MiB values (limit '$lim', reserve '$res', per-unit '$per')" ;; esac
    [ "${#x}" -le 18 ] || die "cap value too large: $x"
  done
  lim=$((10#$lim)); res=$((10#$res)); per=$((10#$per))
  [ "$per" -gt 0 ] 2>/dev/null || die "per-unit must be above 0"
  local n=$(((lim - res) / per)); [ "$lim" -gt "$res" ] && [ "$n" -ge 1 ] || n=1
  echo "$n"
}

gate_cmd() {
  local cap="" running="" minmem="" maxload=""
  while [ $# -gt 0 ]; do
    case "$1" in --cap|--running|--min-mem-mib|--max-load) [ $# -ge 2 ] || die "$1 needs a value" ;; esac
    case "$1" in
      --cap) cap="$2"; shift 2 ;; --running) running="$2"; shift 2 ;;
      --min-mem-mib) minmem="$2"; shift 2 ;; --max-load) maxload="$2"; shift 2 ;;
      *) die "unknown gate option $1" ;;
    esac
  done
  if [ -z "$cap" ] || [ -z "$running" ]; then
    if [ -f "$LEDGER" ]; then
      need_ledger
      [ -n "$cap" ] || cap="$(eff_cap)"; [ -n "$running" ] || running="$(occupied)"
    fi
  fi
  [ -n "$cap" ] || die "gate needs --cap or a ledger with a Cap"
  [ -n "$running" ] || running=0
  isnum() { case "$1" in ''|*[!0-9]*) return 1 ;; esac; }
  isnum "$cap" && isnum "$running" || { echo "FAIL cap: unreadable cap or running ($cap, $running)"; return 1; }
  if [ "$running" -ge "$cap" ]; then echo "FAIL cap: $running running, cap $cap"; return 1; fi
  local l st lim="n/a" used="n/a" rec="n/a" m="" thr="$minmem"
  if st="$(mem_stats_mib 2>&1)"; then set -- $st; lim="$1"; used="$2"; rec="$3"; m="$4"
  elif [ -z "${AUTOPILOT_SUP_MEM_MIB:-}" ] || [ -z "$thr" ]; then echo "FAIL memory: $st"; return 1; fi
  [ -z "${AUTOPILOT_SUP_MEM_MIB:-}" ] || m="$AUTOPILOT_SUP_MEM_MIB"
  [ -n "$thr" ] || thr="$(mem_threshold_mib "$lim")" || { echo "FAIL memory: unreadable limit"; return 1; }
  l="$(load1)"; [ -n "$maxload" ] || maxload="$(cores)"
  isnum "$thr" && isnum "$m" || { echo "FAIL memory: unreadable ('$m', min '$thr')"; return 1; }
  if [ "$m" -lt "$thr" ]; then
    echo "FAIL memory: limit $lim MiB, used $used, reclaimable $rec, available $m, threshold $thr"; return 1
  fi
  isfloat() { case "$1" in ''|*[!0-9.]*|*.*.*|.) return 1 ;; esac; }
  isfloat "$l" && isfloat "$maxload" || { echo "FAIL load: unreadable ('$l', max '$maxload')"; return 1; }
  if awk -v l="$l" -v m="$maxload" 'BEGIN { exit !(l > m) }'; then echo "FAIL load: load $l above $maxload"; return 1; fi
  echo PASS
}

# map <json|-> --started E [--now E] [--grace S] | map --exit <2|3> ...: the ledger state (FR-011).
map_cmd() {
  local src="" started="" now="" grace="" ex=""
  while [ $# -gt 0 ]; do
    case "$1" in --started|--now|--grace|--exit) [ $# -ge 2 ] || die "$1 needs a value" ;; esac
    case "$1" in
      --started) started="$2"; shift 2 ;; --now) now="$2"; shift 2 ;;
      --grace) grace="$2"; shift 2 ;; --exit) ex="$2"; shift 2 ;;
      -) src="-"; shift ;; -*) die "unknown map option $1" ;; *) src="$1"; shift ;;
    esac
  done
  case "$started" in ''|*[!0-9]*) die "map needs --started <epoch seconds>" ;; esac
  if [ -n "$ex" ]; then
    case "$ex" in 2|3) echo lost; return 0 ;; *) die "map --exit takes 2 or 3" ;; esac
  fi
  [ -n "$src" ] || die "map needs a run-status JSON file or -"
  local json
  if [ "$src" = - ]; then json="$(cat)"; else [ -f "$src" ] || die "no json file $src"; json="$(cat "$src")"; fi
  local state; state="$(printf '%s' "$json" | jq -r '.state // empty' 2>/dev/null)" || true
  [ -n "$state" ] || die "unreadable json: no state"
  [ -n "$now" ] || now="$(date +%s)"
  if [ -z "$grace" ]; then
    if [ -f "$LEDGER" ]; then need_ledger; grace="$(hdr Grace)"; fi
    [ -n "$grace" ] || grace=600
  fi
  case "$now$grace" in *[!0-9]*) die "--now and --grace are whole seconds" ;; esac
  case "$state" in
    done) echo done ;;
    dead-no-ledger) if [ $((now - started)) -le "$grace" ]; then echo running; else echo lost; fi ;;
    asking|stuck|blocked|waiting-ci|running) echo running ;;
    *) die "unknown run-status state $state" ;;
  esac
}

# retry <issue>: a failed start. Tries < 3 -> back to queued; 3 or more -> failed. Prints the state.
retry_cmd() {
  need_ledger; [ $# -eq 1 ] || die "usage: retry <issue>"
  local t; t="$(ledger_cmd get "$1" Tries)" || exit 2
  case "$t" in ''|*[!0-9]*) t=0 ;; esac
  local s=queued; [ "$t" -ge 3 ] && s=failed
  ledger_cmd set "$1" State "$s"; echo "$s"
}

# check-owner --live-sessions "ids" --me <id>: OWN, FREE, or HELD <owner> (exit 1).
owner_cmd() {
  local live="" me="" have_me=0
  while [ $# -gt 0 ]; do
    case "$1" in --live-sessions|--me) [ $# -ge 2 ] || die "$1 needs a value" ;; esac
    case "$1" in
      --live-sessions) live="$2"; shift 2 ;; --me) me="$2"; have_me=1; shift 2 ;;
      *) die "unknown check-owner option $1" ;;
    esac
  done
  [ "$have_me" = 1 ] && [ -n "$me" ] || die "check-owner needs --me <id>"
  need_ledger
  local owner; owner="$(hdr Owner)"
  [ "$owner" = "$me" ] && { echo OWN; return 0; }
  case " $live " in
    *" $owner "*) [ -n "$owner" ] && { echo "HELD $owner"; return 1; } ;;
  esac
  echo FREE
}

. "$(dirname "${BASH_SOURCE[0]}")/../lib/memory.sh"
. "$(dirname "${BASH_SOURCE[0]}")/supervisor-route.sh"
. "$(dirname "${BASH_SOURCE[0]}")/supervisor-recover.sh"

case "$cmd" in
  route) route_cmd "$@" ;;
  recover) recover_cmd "$@" ;;
  map) map_cmd "$@" ;;
  retry) retry_cmd "$@" ;;
  check-owner) owner_cmd "$@" ;;
  ledger) ledger_cmd "$@" ;;
  next) next_cmd "$@" ;;
  touches) touches_cmd "$@" ;;
  overlap) overlap_cmd "$@" ;;
  gate) gate_cmd "$@" ;;
  cap) cap_cmd "$@" ;;
  *) die "unknown subcommand $cmd" ;;
esac
