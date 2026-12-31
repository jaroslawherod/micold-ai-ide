# TDD cycle log (#3062)

Each row: the test seen failing for the right reason (red), then green.

| Tasks | Red | Green |
|---|---|---|
| T001 | characterisation: recorded from the framework before the change, passes by design; `light` answers compared byte for byte | `tests.test_presets.Light` |
| T004, T005 | without the implementation (`git stash` of `flow/micold_flow`): `tests.test_presets` 5 failures, 21 errors | 228 tests of `flow/tests` |
| T006, T007 | `tests.runner.test_named` before `runner.py` and `cli.py` changed: 23 failures, 1 error | 248 tests of `flow/tests` |
| T020, T021 | `tests.test_rerun` before `github.py` and `rerun.py`: the module does not import, 1 error | 19 tests of `tests.test_rerun` |
| T022, T023 | story 7 in `flow_named.rs` before the step `triage-red`: 4 of 13 tests failed | 13 tests of `flow_named`; `flow_named_e2e` in Chromium |
| T024 | with the line left out of the prompt, both `flow_named::a_labelled…` tests fail | `hand_offs` unit tests; `flow_named` |
| T025 | documentation, no test; its examples run by `micold-flow check`, `show` and `copy` on a scratch project | |
