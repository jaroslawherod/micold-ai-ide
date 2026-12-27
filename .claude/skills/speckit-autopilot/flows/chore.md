# Flow: chore (no Spec Kit)

CI, build, tooling, tests, docs, a dependency or config bump, a small refactor: no behaviour a
user sees changes, and no spec requirement is touched. One unit, one PR.

Columns: [phases](../rules/phases.md). No Spec Kit skill runs.

| Phase (unit) | Executes | Model | Effort | Task files, in order |
|---|---|---|---|---|
| Chore | unit | `effort:high`: omit (session model). Otherwise `"sonnet"`. Never `"haiku"`: [cost.md](cost.md) *Model and effort* | docs-only or `effort:low`: low; CI or scripts: medium; omit: high | [chore](../tasks/chore.md), [gate](../tasks/gate.md), [pr](../tasks/pr.md) |
| Dispatch, merge, handoff | self | session | session | the orchestrator's merge and handoff |

Continued with a red CI log, the unit also reads [red-ci](../tasks/red-ci.md).

**Requires**, by what the diff touches (the unit decides at the start and checks it against the real
diff before the PR):

| Diff | Tests | TDD artifacts | Review rounds | Check |
|---|---|---|---|---|
| Docs-only (see [cost.md](cost.md)) | none | none | none | `scripts/checks/check-doc-set-complete.sh origin/main HEAD` |
| CI, scripts, tooling | the changed scripts' suites; a red test first for a code change | none | review A at `low` | the cheap local checks ([gate](../tasks/gate.md)) |

- **Keeps:** the issue, green CI, and the row above.
- **Skips:** every Spec Kit skill, the BUG record, review B, the scoped gate, the visual pass, the
  close unit. A docs-only chore also skips the red test, review A and every prose review.
- **Ledger:** `specs/quick/<YYYY-MM-DD>-<issue>-<slug>.autopilot.yml` (gitignored, never
  committed), `flow: chore`, one milestone row `C`.
- **Ends with:** the PR merged, then the handoff. Or `NEXT: bug` (behaviour is broken),
  `NEXT: bugfix` (a spec is wrong) or `NEXT: feature` (new behaviour).
- **Cap:** [switch.md](switch.md) *Effort caps*. A chore the user sized `effort:high` may pass the
  line cap when it stays one PR and changes no behaviour; say so in the PR body.

Tokens: the ledger is not committed, so `checkpoint.sh` and `handoff-check.sh --close` append its rows and the unit returns the `Tokens:` and `Wall:` lines in `DONE`; the orchestrator posts it on the issue.
