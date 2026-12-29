# Quickstart: check token use

## A. By command

| What | Command |
|---|---|
| Analysis: worked examples, random splits, recorded transcripts, sizes (SC-004) | `cargo test -p micold-core token_use` |
| Collector: files, restart, lost state, labels | `cargo test -p micold-daemon --test main token_use` |
| Parts, views, bounds, size of a day, suggestions | in the first row's command |
| Store, web socket, SC-005 | `cargo test -p micold-orchestrator --test orchestrator token_use` |
| Removal, facts of board and inbox | `cargo test -p micold-orchestrator --lib token_` |
| E2e over the real link, no cluster | `cargo test -p micold-orchestrator --test orchestrator token_use_e2e` |
| E2e in the browser | `cargo test -p micold-orchestrator --test orchestrator -- --ignored token_use_in_the_browser` (task `client-e2e-real`) |
| The real CLI in the images still writes what is read | `scripts/checks/token-use-smoke.sh <daemon image>` |
| Client | `pnpm --filter @micold/client test`, `playwright test token-use` |

## B. By hand, on the installation

1. Open a finished task's card, menu, **Token use**: parts and sources each add up to the total. Restart the orchestrator, reload: the same figures.
2. Compare a session's total with `/cost` in it, or with `scripts/autopilot/autopilot-tokens.py` over the same files: same input and cache figures.
3. Look at a project and at the coordinator, in both languages, light and dark, 360 px and 1,440 px wide.
4. SC-004 on real work: `micold-daemon token-use-check <conversation.jsonl>` in a pod prints, without any text, the median difference between estimated and reported growth: at most 20%. With `--sizes` it prints the sizes of each step, for the fixture of T064.
