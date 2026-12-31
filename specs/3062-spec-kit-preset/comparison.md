# Comparison: the preset against today's skill (#3062, FR-024, SC-008)

Status: **baseline only**. The runs on the owner's board have not happened; their rows say so, and there is no conclusion yet (quickstart.md, section C; task T052).

## Numbers

| Run | Flow | Side | Input | Cache write | Cache read | Output | Weighted | Review rounds |
|---|---|---|---|---|---|---|---|---|
| #2726 | bugfix | skill | 134 | 533374 | 5644365 | 41611 | 1439343 | not recorded |
| #2903 | feature | skill | 1246 | 4256390 | 55632106 | 502438 | 13397134 | 11 |
| #2905 | feature | skill | 1352 | 5663434 | 51337139 | 766402 | 16046368 | 13 |
| #3218 | feature | skill | 2674 | 9408847 | 115731780 | 1239596 | 29534891 | 28 |
| #3229 | feature | skill | 930 | 3381359 | 34800095 | 455067 | 9982973 | 14 |
| #3230 | feature | skill | 2230 | 8811309 | 95147497 | 1068117 | 25871701 | 34 |
| a bug of this repository | bug | board | the run has not happened | - | - | - | - | - |
| a feature of this repository | feature | board | the run has not happened | - | - | - | - | - |

The table is what `scripts/autopilot/compare-runs.py scripts/tests/fixtures/compare-runs/*.json` prints. Those files are its source: each holds one run's numbers and names where they came from. `scripts/tests/autopilot-compare-runs.test.sh` produces the table again from them.

## How a number is counted

| Number | A run of the skill | A task on the board |
|---|---|---|
| Input, cache write, cache read, output | The sums of the ledger's `tokens` rows of kind `unit`, or its `Tokens:` line | The four sums the runtime recorded for the task (`Figures`, #3141), also as the `Tokens:` line of a hand-off |
| Review rounds | The rows of the ledger's `reviews` | `rounds`: each verdict of a review step, over all visits |
| A feature | One run | Its tasks added up, each listed too |
| Weighted | The formula of `autopilot-tokens.py`: input 1, cache write 1.25, cache read 0.1, output 5 | The same |

- A cache write counts at the 5-minute price on both sides, because the time of each write is not kept on both. The weighted figure of a ledger row or a `Tokens:` line (`cost_eq`) knows the 1-hour writes and is higher: for #3218 it is 30426470, here 29534891.
- The weighted figure is not money: it leaves out the price differences between models.

## Baseline: what it covers and what it does not

- **Features (5):** #2903, #2905, #3218, #3229, #3230, the finished feature runs whose ledgers have rows for the clarify or specify, plan, tasks and milestone phases with all four kinds. #3218, #3229 and #3230 also posted the same sums on their issue.
- **Left out of the features:** #2414 (milestone rows only), #2449 (the last milestone and the close only), #2632 (one milestone and the close only) would count a part of a run as a whole one. #2996 has no split by kind in its rows. #2904 is finished (PR #3165), but its ledger ends at the open pull request: its milestone rows (phase `implement`) add 5 279 output tokens to those of the tasks phase and hold 18 tool calls of the milestone unit, so it too would count a part of a run as a whole one.
- **Bugs: none.** No `bug` run of the skill has its tokens recorded: the ledger of a bug is not committed, and the issues of the finished `bug` runs that were looked at (searched on GitHub for `Tokens` in comments of closed `flow:bug` issues) say not measured, not tracked or unknown.
- **One `bugfix` run (#2726)** is the only run of a fix with numbers. Its review rounds were not recorded. It is not a `bug` run: `bugfix` patches a specification.
- So a `bug` task on the board has no baseline of its own flow. The next boardless bug run after the move (SC-007) can give one: record its `Tokens:` line here.
- Cloud-thread usage logs were not used: they count whole sessions and do not say which flow ran.

## Conclusion

None yet: the runs on the owner's board have not happened.
