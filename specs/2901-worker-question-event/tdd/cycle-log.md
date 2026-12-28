# Cycle Log: the worker_question event

Append only. Newest last.

## Baseline

- suite: not run at planning; the workspace suite is left to CI (CLAUDE.md), and the branch adds only documents to `origin/main`
- commit: `e81cfda02`
- recorded: cycle 0, before any change

## Cycle 1: U1-U7, A5, A6 (T001, T002)

- test: `crates/micold-core/src/sessions/closing_question.rs`, module `tests`, 11 tests
- red: `scripts/dev/build-lock.sh cargo test -p micold-core --lib closing_question`: `test result: FAILED. 1 passed; 10 failed`, for example `left: None  right: Some("Is `foo()` right?")`
- green: the same command, `11 passed; 0 failed`
- refactor: none needed
- notes: one batch for the whole detector, as T001 and T002 are cut, not one cycle for each behavior. The test that passed at once is `a_text_that_ends_without_a_question_has_none`: the stub returns none

## Cycle 2: U8 (T003, T004)

- test: `crates/micold-core/tests/protocol_roundtrip.rs`, `crates/micold-core/tests/schema_hash.rs`
- red: `scripts/dev/build-lock.sh cargo test -p micold-core --test main -- closing_question protocol_version one_version_bump`, with the field declared but skipped by serde: `assertion failed: back.closing_question.is_some()`, and `left: 137  right: 138` in both pins
- green: `scripts/dev/build-lock.sh cargo test -p micold-core --all-targets`: `--lib` 2203 passed, `--test main` 1850 passed, both with 0 failed; the run stopped at `terminal_history_store`, 50 passed and 1 failed, as the pod's `/tmp` is setgid, so the binaries after it did not run
- refactor: none needed
- notes: `a_printed_closing_question_hides_its_text` is test-after: `Debug` hid the text from the start
