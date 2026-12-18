# Plan drift, M2

`scripts/autopilot/plan-drift.sh specs/2673-premerge-check M2` reports two `UNPLANNED` and three
`MISSING` paths.

## Unplanned

| Path | Why it changed |
|---|---|
| `.claude/skills/speckit-autopilot/tasks/premerge.md` | T014 asks for the check-act-check loop as a section of `tasks/merge.md`. With it, `merge.md` would pass the 60-line module ceiling that `scripts/tests/autopilot.test.sh` enforces, so the loop lives in this new task file, linked from `merge.md` (its *Before arming* step and the `VERDICT-REFUSED` row). Content is as T014 specifies. |
| `scripts/tests/lib/verdict-fixtures.sh` | The shared `gh` stub gained `pr list`, which `ledger-repair.sh` (T009 to T011) calls to find a branch's open PR; its tests reuse the stub. |

## Missing

Each is a read-only reference an M2 task names and does not change:

| Path | Named by | Reason not in the diff |
|---|---|---|
| `premerge-check.sh`, `scripts/premerge-check.sh` | T015, T016 | `scripts/premerge-check.sh`, written in M1 (#2698); M2 calls it and documents its loop |
| `drift-M2.md` | T014 | this record itself, under `specs/`, which `plan-drift.sh` does not compare; T014's line names it as the reason for the new `premerge.md` |
| `scripts/check-doc-set-complete.sh` | T017 | run as M2's convergence check (it printed `complete`); unchanged |
