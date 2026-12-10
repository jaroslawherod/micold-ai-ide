# TDD cycle log, #2341

No `tdd/test-list.md` was planned for this feature: tasks.md's test tasks are the behaviours, as in
#2309 and #2310. Each row records the red run (command and decisive line) taken before the change
that made it green. A test that passed on its first run says so (guard test, no red).

## M1

| Task | Behaviour | Test | Red (before the change) | Green |
|---|---|---|---|---|
| T002/T003 | `ProjectTracker::check`: Jira needs non-blank site, key, email (first missing named); a repository on another host than the remote is refused; `code()` wire codes | `crates/micold-core/tests/project_tracker.rs` (`jira_names_the_first_missing_part_blank_text_counting_as_not_entered`, `a_repository_on_another_host_than_the_remote_is_refused`, others) | `mise exec -- scripts/build-lock.sh cargo test -p micold-core --test main project_tracker`: `panicked at crates/micold-core/src/project_registry.rs:331:9: not yet implemented` (9 failed, 2 passed) | 11 passed; `test-core`, `check`, clippy `-D warnings` clean |
| T004 | `GithubRepo::parse_entry`: `owner/name`, HTTPS, SSH, `.git` give one repository; other host and junk refused with the reason | `crates/micold-core/tests/project_tracker.rs` (`parse_entry_reads_every_form_as_one_repository`, `parse_entry_refuses_another_host_and_junk_with_the_reason`) | same command: `panicked at crates/micold-core/src/github.rs:67:9: not yet implemented` | 11 passed |
| T002/T003 | `ProjectTracker` serde matches contracts/client-api.md (camelCase, `noticeDismissed` default); `GithubRepo` is `{"owner","name"}` | same file (`tracker_serde_*`, `the_github_repository_serializes_as_owner_and_name`) | none: the serde derives came with the types, so the two contract tests passed on the first run (the repository-shape test failed only on the `parse_entry` stub) | passed |
