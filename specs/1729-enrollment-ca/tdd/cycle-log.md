# Cycle log: enrollment CA (#1729)

No red-before-green runs were recorded for M1-M3 (milestones were squash-merged, M2 test and source
share a commit). Every behavior is `TEST_AFTER`.

## Close unit additions (2026-12-06), mutant evidence instead of red

- T041: `is_revoked` `unwrap_or(true)` changed to `unwrap_or(false)`: `a_store_that_cannot_answer_counts_the_certificate_as_revoked` FAILED ("a failed serial lookup must fail closed"); restored, 22 passed.
- T043: `NONCE_TTL_SECS` 30 changed to 3000: `a_nonce_is_answerable_for_thirty_seconds_and_not_a_second_longer` FAILED; restored, 22 passed.
- T044: no mutant run; `enroll_http` 5/5 with the literal.
