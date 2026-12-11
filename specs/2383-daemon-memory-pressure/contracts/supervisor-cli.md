# Contract: `supervisor.sh gate` and `supervisor.sh cap`

Environment: `AUTOPILOT_SUP_CGROUP_DIR` (default `/sys/fs/cgroup`), `AUTOPILOT_SUP_MEM_MIB`
(available override, kept), `AUTOPILOT_SUP_RESERVE_MIB`, `AUTOPILOT_SUP_PER_UNIT_MIB`.

## gate

`supervisor.sh gate [--cap N] [--running N] [--min-mem-mib N] [--max-load X]` (existing options keep
their meaning; `--min-mem-mib` now defaults to the computed threshold).

| Outcome | Output (one line) | Exit |
|---|---|---|
| enough | `PASS` | 0 |
| short | `FAIL memory: limit <L> MiB, used <U>, reclaimable <R>, available <A>, threshold <T>` | 1 |
| unreadable | `FAIL memory: unreadable <file>` | 1 |

The cap and load checks run as today, in the same order (cap, memory, load).

## cap

`supervisor.sh cap [--limit-mib N] [--reserve-mib N] [--per-unit-mib N]` prints one integer, exit 0;
a non-numeric option or unreadable limit exits 2 with a message (a cap is advice, so it does not
fail closed to 1 silently).
