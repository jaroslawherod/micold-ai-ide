# TDD cycle log (#3062)

Each row: the test seen failing for the right reason (red), then green.

| Tasks | Red | Green |
|---|---|---|
| T001 | characterisation: recorded from the framework before the change, passes by design; `light` answers compared byte for byte | `tests.test_presets.Light` |
| T004, T005 | without the implementation (`git stash` of `flow/micold_flow`): `tests.test_presets` 5 failures, 21 errors | 228 tests of `flow/tests` |
| T006, T007 | `tests.runner.test_named` before `runner.py` and `cli.py` changed: 23 failures, 1 error | 248 tests of `flow/tests` |
