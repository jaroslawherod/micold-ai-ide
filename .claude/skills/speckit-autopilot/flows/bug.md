# Flow: bug (least effort)

Broken behaviour that no spec covers, or whose spec is right and stays as it is. One unit, one PR.

Columns: [phases](../rules/phases.md). No Spec Kit skill runs.

| Phase (unit) | Executes | Model | Effort | Task files, in order |
|---|---|---|---|---|
| Bug | unit | `effort:low` or none: `"sonnet"`. `effort:high`: omit (session model) | `"sonnet"`: medium; omit: high | [bug](../tasks/bug.md), [gate](../tasks/gate.md), [pr](../tasks/pr.md) |
| Dispatch, merge, handoff | self | session | session | the orchestrator's merge and handoff |

Continued with a red CI log, the unit also reads [red-ci](../tasks/red-ci.md).

**Requires:** a regression test (red first), no TDD artifacts, review A at `medium`; the unit confirms
the flow against the diff before the PR ([../rules/unit.md](../rules/unit.md)).

- **Keeps:** the issue, a red test first, cheap local checks, review A at `medium`, green CI.
- **Skips:** spec, clarify, plan, tasks, the BUG record and spec patch, review B, the scoped gate,
  the close unit (`speckit-tdd-verify`, `speckit-converge`).
- **Ledger:** `specs/quick/<YYYY-MM-DD>-<issue>-<slug>.autopilot.yml` (gitignored, never
  committed), `flow: bug`, one milestone row `B`.
- **Ends with:** the fix PR merged, then the handoff. Or `NEXT: bugfix` (a spec is wrong),
  `NEXT: feature` (the fix is new behaviour) or `NEXT: chore` (nothing a user sees is broken).
- **Cap:** [switch.md](switch.md) *Effort caps*.

Tokens: the ledger is not committed, so `checkpoint.sh` and `handoff-check.sh --close` append its rows and the unit returns the `Tokens:` and `Wall:` lines in `DONE`; the orchestrator posts it on the issue.
