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

## M1c red runs

| Task | Test | Red evidence (before the green commit) |
|---|---|---|
| T018 | tests/terminal/stream.test.ts | `Cannot find module '../../src/features/terminal/stream'` |
| T020 | packages/protocol/tests/real/terminal.test.ts, mockTerminal.test.ts | `listProviders is not a function`; `Cannot find module '../../src/terminalBytes'` (4 failed) |
| T022 | tests/i18n/refusal-reasons.test.ts | `refusalMessage is not a function` |
| T024 | tests/session/NewSessionDialog.test.tsx, EndSessionDialog.test.tsx | `Cannot find module …/NewSessionDialog`, `…/EndSessionDialog` |
| T026 | tests/session/TerminalView.test.tsx, TerminalView.native.test.tsx | `Cannot find module …/TerminalView` |
| T028 | e2e/pseudo.spec.ts (chromium, local Chrome) | `getByTestId('terminal-view')` not visible after Start: SessionContent does not show the terminal. e2e/stack/terminal.spec.ts not run locally (no daemon build / browsers in the cloud sandbox); CI runs it |
