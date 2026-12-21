# Plan drift, M1

`scripts/autopilot/plan-drift.sh specs/2673-premerge-check M1` reports four `MISSING` paths. Each is
a read-only reference that a task of M1 names and does not change:

| Path | Named by | Reason not in the diff |
|---|---|---|
| `contracts/premerge-check.md` | T005, T006 | the contract the check and its tests follow; written in the design PR (#2688) |
| `contracts/verdict-lib.md` | T003 | the contract `verdict-lib.sh` follows; written in the design PR (#2688) |
| `ledger-of.sh` | T005 | `scripts/autopilot/ledger-of.sh`, sourced to resolve a worktree `<unit>`; unchanged |
| `scripts/check-doc-set-complete.sh` | T008 | run as M1's convergence check (it printed `complete`); unchanged |

No `UNPLANNED` path.
