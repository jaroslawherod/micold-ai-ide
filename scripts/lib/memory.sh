#!/usr/bin/env bash
# Sourced library: the memory budget of this host or cgroup, in MiB. One formula, shared with the
# Rust side through crates/micold-core/tests/fixtures/memory-budget.json
# (specs/2383-daemon-memory-pressure/contracts/memory-budget.md). bash 3.2: no associative arrays.
# Environment: AUTOPILOT_SUP_CGROUP_DIR (default /sys/fs/cgroup), AUTOPILOT_SUP_MEMINFO (default
# /proc/meminfo). An unreadable or non-numeric value prints `unreadable <file>` on stderr and
# returns 1: callers fail closed.

# _mem_digits <text> [big]: the digits without leading zeros; non-zero when empty, not all digits,
# or (unless "big") longer than 18 digits, which bash arithmetic could wrap into a small number.
_mem_digits() {
  local v="$1"
  case "$v" in ''|*[!0-9]*) return 1 ;; esac
  v="${v#"${v%%[!0]*}"}"; v="${v:-0}"
  [ -n "${2:-}" ] || [ "${#v}" -le 18 ] || return 1
  printf '%s\n' "$v"
}
# _mem_num <file> [big]: the file's content when it is only digits; else non-zero.
_mem_num() {
  local v; v="$(tr -d ' \t\r\n' < "$1" 2>/dev/null)" || return 1
  _mem_digits "$v" "${2:-}"
}
# _mem_unlimited <digits>: at or above 2^62 (compared as text: bash arithmetic overflows past 2^63).
_mem_unlimited() {
  [ "${#1}" -gt 19 ] && return 0
  [ "${#1}" -eq 19 ] && ! [[ "$1" < 4611686018427387904 ]]
}
# _mem_key <file> <key>: the number after <key> in a memory.stat style file, if any.
_mem_key() {
  _mem_digits "$(awk -v k="$2" '$1 == k { print $2; exit }' "$1" 2>/dev/null)"
}
_mem_first() { local f; for f in "$@"; do [ -e "$f" ] && { printf '%s\n' "$f"; return 0; }; done; return 1; }

# mem_stats_mib: `<limit> <used> <reclaimable> <available>` in MiB.
mem_stats_mib() {
  if [ "$(uname)" = Darwin ]; then
    local ps total avail
    ps="$(sysctl -n hw.pagesize 2>/dev/null || echo 4096)"
    total="$(sysctl -n hw.memsize 2>/dev/null)" || { echo "unreadable hw.memsize" >&2; return 1; }
    avail="$(vm_stat | awk -v ps="$ps" '/^Pages (free|inactive|speculative):/ { gsub(/\./, "", $NF); p += $NF } END { printf "%d\n", p * ps / 1048576 }')"
    case "$total$avail" in ''|*[!0-9]*) echo "unreadable vm_stat" >&2; return 1 ;; esac
    total=$((total / 1048576))
    echo "$total $((total - avail)) 0 $avail"; return 0
  fi
  local root="${AUTOPILOT_SUP_CGROUP_DIR:-/sys/fs/cgroup}" mi="${AUTOPILOT_SUP_MEMINFO:-/proc/meminfo}"
  local f v lim="" host=0 curf statf cur rec file act
  f="$root/memory.max"
  if [ -e "$f" ]; then
    if [ "$(tr -d ' \t\r\n' < "$f" 2>/dev/null)" = max ]; then :
    elif v="$(_mem_num "$f" big)"; then _mem_unlimited "$v" || lim=$((v / 1048576))
    else echo "unreadable $f" >&2; return 1; fi
  fi
  if [ -z "$lim" ]; then
    for f in "$root/memory.limit_in_bytes" "$root/memory/memory.limit_in_bytes"; do
      [ -e "$f" ] || continue
      v="$(_mem_num "$f" big)" || { echo "unreadable $f" >&2; return 1; }
      _mem_unlimited "$v" || lim=$((v / 1048576))
      break
    done
  fi
  if [ -z "$lim" ]; then
    v="$(_mem_digits "$(awk '/^MemTotal:/ { print $2; exit }' "$mi" 2>/dev/null)")" || { echo "unreadable $mi" >&2; return 1; }
    lim=$((v / 1024)); host=1
  fi
  [ "$lim" -gt 0 ] || { echo "unreadable ${f:-$mi}" >&2; return 1; }
  if curf="$(_mem_first "$root/memory.current" "$root/memory.usage_in_bytes" "$root/memory/memory.usage_in_bytes")"; then
    cur="$(_mem_num "$curf")" || { echo "unreadable $curf" >&2; return 1; }
    cur=$((cur / 1048576))
    statf="$(_mem_first "$root/memory.stat" "$root/memory/memory.stat")" || { echo "unreadable $root/memory.stat" >&2; return 1; }
    if rec="$(_mem_key "$statf" inactive_file || _mem_key "$statf" total_inactive_file)"; then :
    elif file="$(_mem_key "$statf" file)" && act="$(_mem_key "$statf" active_file)"; then
      rec=$((file > act ? file - act : 0))
    else echo "unreadable $statf" >&2; return 1; fi
    rec=$((rec / 1048576))
  elif [ "$host" = 1 ]; then
    v="$(_mem_digits "$(awk '/^MemAvailable:/ { print $2; exit }' "$mi" 2>/dev/null)")" || { echo "unreadable $mi" >&2; return 1; }
    cur=$((lim - v / 1024)); rec=0
  else
    echo "unreadable $root/memory.current" >&2; return 1
  fi
  local avail=$((lim - cur + rec)); [ "$avail" -ge 0 ] || avail=0
  echo "$lim $cur $rec $avail"
}
mem_limit_mib() { local s; s="$(mem_stats_mib)" || return 1; set -- $s; echo "$1"; }
mem_available_mib() { local s; s="$(mem_stats_mib)" || return 1; set -- $s; echo "$4"; }
# mem_threshold_mib [<limit>]: max(1536, 15% of the limit).
mem_threshold_mib() {
  local l="${1:-}"; [ -n "$l" ] || l="$(mem_limit_mib)" || return 1
  local t=$((l * 15 / 100)); [ "$t" -ge 1536 ] || t=1536
  echo "$t"
}
