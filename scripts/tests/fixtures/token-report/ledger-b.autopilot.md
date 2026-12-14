# Autopilot ledger — #102 beta

- **Kind**: bug
- **Issue**: #102
- **Started**: 2026-12-08
- **Phase**: done

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Review A B | 1 | B | abc | s | CHANGES: 1 MAJOR |
| Review A B | 2 | B | def | s | APPROVED |

## Tokens

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| bug | unit | orchestrator | sonnet-4-6 | medium | self | 200 | 20000 | 2000 | 400 | 6700 | 120 | 20 | 0 | - |
| bug | unit | review [aaaaaa] | sonnet-4-6 | medium | unit | 10 | 1000 | 100 | 50 | 495 | 10 | 2 | 0 | - |
| bug | unit | review [bbbbbb] | sonnet-4-6 | medium | unit | 10 | 1000 | 100 | 50 | 495 | 10 | 2 | 0 | - |
| bug | unit | review [cccccc] | sonnet-4-6 | medium | unit | 10 | 1000 | 100 | 50 | 495 | 10 | 2 | 0 | - |
| bug | total | run | - | - | - | 230 | 23000 | 2300 | 550 | 8185 | 150 | 26 | 0 | 2 |
