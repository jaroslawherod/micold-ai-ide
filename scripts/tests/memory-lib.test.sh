#!/usr/bin/env bash
# scripts/lib/memory.sh (build-lock.sh sources it for its job count): cgroup, meminfo and macOS
# readings, and every row of the fixture table the Rust memory tests share.
set -uo pipefail
# shellcheck source=lib/autopilot-fixtures.sh
. "$(dirname "$0")/lib/autopilot-fixtures.sh"
# A fake cgroup: fc <name> <max> <current-MiB> <inactive_file-MiB> -> $FC (the dir), v2 layout.
fc() { FC="$tmp/fc.$1"; mkdir -p "$FC"; printf '%s\n' "$2" > "$FC/memory.max"
  echo "$(($3 * 1048576))" > "$FC/memory.current"; printf 'inactive_file %s\n' "$(($4 * 1048576))" > "$FC/memory.stat"; }
GIB6=6442450944
fc a "$GIB6" 5632 205
check "memory lib: 6 GiB, 5.5 used, 205 reclaimable reads limit, used, reclaimable, available" 0 '^6144 5632 205 717$' env AUTOPILOT_SUP_CGROUP_DIR="$FC" bash -c '. "$0"; mem_stats_mib' "$ROOT/scripts/lib/memory.sh"
fc e max 1024 0; printf 'MemTotal:        8388608 kB\n' > "$FC/meminfo"
check "memory lib: memory.max max falls back to MemTotal" 0 '^8192$' env AUTOPILOT_SUP_CGROUP_DIR="$FC" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_limit_mib' "$ROOT/scripts/lib/memory.sh"
rm "$FC/memory.max"
check "memory lib: an absent memory.max falls back to MemTotal" 0 '^8192$' env AUTOPILOT_SUP_CGROUP_DIR="$FC" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_limit_mib' "$ROOT/scripts/lib/memory.sh"
mkdir -p "$tmp/fc.v1"; echo 4294967296 > "$tmp/fc.v1/memory.limit_in_bytes"; echo 1073741824 > "$tmp/fc.v1/memory.usage_in_bytes"; echo 'inactive_file 0' > "$tmp/fc.v1/memory.stat"
check "memory lib: v1 limit is read when memory.max is absent" 0 '^4096$' env AUTOPILOT_SUP_CGROUP_DIR="$tmp/fc.v1" bash -c '. "$0"; mem_limit_mib' "$ROOT/scripts/lib/memory.sh"
echo 9223372036854771712 > "$tmp/fc.v1/memory.limit_in_bytes"
check "memory lib: a v1 limit at or above 2^62 is unlimited (MemTotal)" 0 '^8192$' env AUTOPILOT_SUP_CGROUP_DIR="$tmp/fc.v1" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_limit_mib' "$ROOT/scripts/lib/memory.sh"
fc u "$GIB6" 2048 0
check "threshold: 1536 on 6 GiB" 0 '^1536$' bash -c '. "$1"; AUTOPILOT_SUP_CGROUP_DIR="$2" mem_threshold_mib' x "$ROOT/scripts/lib/memory.sh" "$FC"
fc u 34359738368 2048 0
check "threshold: 4915 on 32 GiB" 0 '^4915$' bash -c '. "$1"; AUTOPILOT_SUP_CGROUP_DIR="$2" mem_threshold_mib' x "$ROOT/scripts/lib/memory.sh" "$FC"
for bad in memory.max memory.current memory.stat; do
  for val in "" "lots"; do
    fc u "$GIB6" 2048 0; printf '%s' "$val" > "$FC/$bad"
    check "memory lib: unreadable $bad = '$val' fails naming the file" 1 "unreadable .*$bad\$" env AUTOPILOT_SUP_CGROUP_DIR="$FC" bash -c '. "$0"; mem_stats_mib 2>&1' "$ROOT/scripts/lib/memory.sh"
  done
  fc u "$GIB6" 2048 0; rm "$FC/$bad"
done
# every row of the fixture table the Rust memory tests share: limit, available and threshold
FIX="$ROOT/crates/micold-core/tests/fixtures/memory-budget.json"
nrows="$(jq '.rows | length' "$FIX")"
i=0
while [ "$i" -lt "$nrows" ]; do
  name="$(jq -r ".rows[$i].name" "$FIX")"; FC="$tmp/fx.$i"; mkdir -p "$FC"
  jq -r ".rows[$i].files | to_entries[] | select(.value != null) | .key" "$FIX" | while IFS= read -r k; do
    jq -j ".rows[$i].files[\"$k\"]" "$FIX" > "$FC/$k"
  done
  [ -f "$FC/meminfo" ] || printf 'MemTotal: 1 kB\n' > "$FC/meminfo"
  unr="$(jq -r ".rows[$i].expect.unreadable // empty" "$FIX")"
  if [ -n "$unr" ]; then
    check "fixture $name: unreadable $unr" 1 "unreadable .*$unr\$" env AUTOPILOT_SUP_CGROUP_DIR="$FC" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_stats_mib 2>&1' "$ROOT/scripts/lib/memory.sh"
  else
    lim="$(jq -r ".rows[$i].expect.limit" "$FIX")"; av="$(jq -r ".rows[$i].expect.available" "$FIX")"
    th="$(jq -r ".rows[$i].expect.threshold" "$FIX")"
    check "fixture $name: limit $lim, available $av" 0 "^$lim [0-9]+ [0-9]+ $av\$" env AUTOPILOT_SUP_CGROUP_DIR="$FC" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_stats_mib' "$ROOT/scripts/lib/memory.sh"
    check "fixture $name: threshold $th" 0 "^$th\$" env AUTOPILOT_SUP_CGROUP_DIR="$FC" AUTOPILOT_SUP_MEMINFO="$FC/meminfo" bash -c '. "$0"; mem_threshold_mib "$1"' "$ROOT/scripts/lib/memory.sh" "$lim"
  fi
  i=$((i + 1))
done
# macOS: hw.memsize and vm_stat, through stubs on PATH.
STUB="$tmp/stub"; mkdir -p "$STUB"
printf '#!/bin/sh\necho Darwin\n' > "$STUB/uname"
printf '#!/bin/sh\ncase "$2" in hw.memsize) echo 8589934592 ;; hw.pagesize) echo 4096 ;; esac\n' > "$STUB/sysctl"
printf '#!/bin/sh\nprintf "Pages free: 100000.\\nPages inactive: 100000.\\nPages speculative: 24288.\\n"\n' > "$STUB/vm_stat"
chmod +x "$STUB"/*
check "memory lib, macOS: limit is hw.memsize, available from vm_stat" 0 '^8192 7316 0 876$' env PATH="$STUB:$PATH" bash -c '. "$0"; mem_stats_mib' "$ROOT/scripts/lib/memory.sh"

echo "memory-lib: $cases cases, $failures failed"
[ "$failures" -eq 0 ]
