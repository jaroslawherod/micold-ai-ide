# Token report

runs: 2  rows: 6

## Totals

| Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|
| 380 | 33000 | 3800 | 850 | 12710 | 0.89 |

## By flow

| Flow | Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|---|
| bug | 230 | 23000 | 2300 | 550 | 8185 | 0.90 |
| chore | 150 | 10000 | 1500 | 300 | 4525 | 0.86 |

## By phase

| Phase | Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|---|
| bug | 230 | 23000 | 2300 | 550 | 8185 | 0.90 |
| chore | 150 | 10000 | 1500 | 300 | 4525 | 0.86 |

## By model

| Model | Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|---|
| opus-4-6 | 50 | 2000 | 500 | 100 | 1375 | 0.78 |
| sonnet-4-6 | 330 | 31000 | 3300 | 750 | 11335 | 0.90 |

## By issue

| Issue | Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|---|
| #101 | 150 | 10000 | 1500 | 300 | 4525 | 0.86 |
| #102 | 230 | 23000 | 2300 | 550 | 8185 | 0.90 |

## By week

| Week | Input | Cache read | Cache write | Output | Cost eq | Cache-read ratio |
|---|---|---|---|---|---|---|
| 2026-W50 | 380 | 33000 | 3800 | 850 | 12710 | 0.89 |

## Top costs

| Issue | Flow | Phase | Unit | Cost eq |
|---|---|---|---|---|
| #102 | bug | bug | orchestrator | 6700 |
| #101 | chore | chore | orchestrator | 3150 |
| #102 | bug | bug | review | 1485 |
| #101 | chore | chore | code-review | 1375 |

## Outliers

- review round that found nothing: #101 Review A C round 1
- retry loop: #102 bug review ran 3 times

## Hints

- flow chore: 1 row(s), cost 1375, ran on opus; the model table allows sonnet
- re-review: 1 of 1 later review round(s) changed nothing
- #101: 1 cache rebuild(s) (context re-written after an idle wait, /clear or restart)
