# #2900 working notes

- Workspace limit 2 GiB: `micold-core` does not even type-check here. Do NOT build locally; `cargo fmt` only, CI compiles and tests.
- No subagent while anything builds. Unreported PRs are monitored only (user decision, ledger D10).

## Done
- T001-T008, T016-T020: written, never compiled locally
- T011, T012: partial service and supervisor tests (main paths)

## Left
- CI on the PR, review A and B, report_pr, handoff
- Not written: T009, T010 (fake GitHub script + end-to-end test), the rest of T011-T015: file as a follow-up
