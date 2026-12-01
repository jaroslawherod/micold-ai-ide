# TDD cycle log — #2061

## M1b (T012–T016)

| Task | Behaviour | Red | Green |
|---|---|---|---|
| T012 | `ws_session_control.rs`: list_providers, create (terminal, provider), end, end twice, refusals | **Not run.** Written in the same unit as T013 and landed in one commit (94fc07d); no failing run was captured. | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_session_control` green at 94fc07d |
| T014 | `ws_terminal.rs`: replay then live with contiguous `pos`, `from` resume, `terminal_gap`, `terminal_reset`, input/resize, `terminal_ended` | **Not run.** Same as T012: one commit with T015, no red evidence. | `... --test orchestrator ws_terminal` green at 94fc07d |
| T015 | 1 MiB backlog cap → `terminal_gap` | Not run. | unit test in `orchestrator/terminal.rs` green |
| — | `ExitOutcome::code` | Not run. | `supervision.rs` unit test green |

Honest record: M1b did not follow red-then-green for these tasks; the tests were written beside the
implementation. Before each was committed it was checked to assert the behaviour (not a tautology) by
reading it against contracts/terminal-ws.md, not by a failing run. From M1c on, red runs are logged here
before the green commit.
