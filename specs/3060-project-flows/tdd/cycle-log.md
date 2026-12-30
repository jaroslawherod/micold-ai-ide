# Cycle log: Other projects can use the flow

Append only. Newest last. "Re-observed" is a red run made after the code was there, by taking the named part of the
implementation away again in a separate checkout; it was not captured when the test was written.

## M1a

### T001, T005: the check of the framework in the images

- test: `scripts/tests/flow-plugin-smoke.test.sh`
- red (re-observed, without `scripts/checks/flow-plugin-smoke.sh`): `FAIL  correct recordings pass (rc 127; … No such file or
  directory)`, and every other case. Without `flow-plugin-smoke.py`: `FAIL` for each case that judges a recording,
  `can't open file …flow-plugin-smoke.py`; the usage and missing image cases pass.
- Each check inside the script has its own red: the case `broken "…"` changes one recorded request and expects just that
  check to fail.
- green: `flow-plugin-smoke: all 29 cases passed`

### T002, T003, T006: the plugin and the seed layout

- test: `flow/tests/test_plugin.py`, run by `scripts/tests/flow.test.sh`
- red (re-observed): without `flow/.claude-plugin/`, all 6 tests end in errors, `FileNotFoundError: …
  flow/.claude-plugin/plugin.json` and `seed.sh … non-zero exit status 2`; without `flow/seed.sh`, `Ran 6 tests …
  FAILED (errors=4)`.
- green: `Ran 6 tests … OK`, `flow: passed`

### T004: the stand-in for the model

- test: the tests in `crates/micold-e2e/src/sessions/fake_model.rs`
- red (re-observed, with rules that never match, no record, the same id for each answer, unknown keys accepted): 5 of 6
  `FAILED`; `a_request_without_a_rule_is_answered_ok_and_another_path_is_not_found` passes, since that is what is left.
- green: `test result: ok. 6 passed; 0 failed`

### T006, T007, T010: the framework in the real images

- test: `scripts/checks/flow-plugin-smoke.sh --images` in CI (jobs `e2e-images` and `kube-chart`), which needs a container
  runtime and the packages of the base image
- red: of the script on an image with other content, the case `an image with another framework than flow/ fails`; the
  control session of each run shows that without `--agents` the branch's text is used.
- green: on the orchestrator image locally. On both daemon images: not seen yet, open in the ledger.

### T008: the release's image context

- test: `the release builds the published daemon image with the framework in its context` in `flow-plugin-smoke.test.sh`,
  written after the code, in the review's round
- red: not observed; it is a text in `release.yml` that `main` does not have (`git grep` finds none there)
- green: with the suite above

### T009: the model server among the e2e binaries

- test: `scripts/tests/e2e-images.test.sh`
- red (re-observed, `e2e-images.sh` of `main`): `FAIL  compile: both daemon builds (plain and auth-test-control) and the
  three fakes are built in the container`
- green: `e2e-images: all 61 cases passed`

### T010: the CI jobs

- test: `scripts/tests/e2e-images.test.sh`
- red (re-observed, `ci.yml` of `main`): `FAIL  e2e-images checks the flow framework in the prebuilt images, or kube-chart
  in images of its own` and `FAIL  the flow image check runs when …`
- green: as T009

### T011: `flow/` declared

- tests: `ci-plan.test.sh`, `classify-change.test.sh`, `documentation-set.test.sh`
- red (re-observed, the files of `main`): `FAIL flow/ runs its suites and the crates that read it` and three `FAIL …
  runs the job that checks the framework in the images`; `FAIL  flow framework (image input)  want packaging=true
  got=false` and the same for `kube_paths`; `FAIL  export-ignore: specs/x/img/a.png: export-ignore: unspecified, want set`
- green: the three suites pass

### Review A, round 1

- F1, `shell suites` red in CI and here before the fix: `FAIL  kube-chart builds the image only when e2e-images did not, or
  for its compile stage`. Green after the job's text is read once: 61 cases, three runs.
- F2, test first: `FAIL  files of another user do not fail a good run, and the work directory goes (rc 1; …)`. Green after
  the trap ignores a refused `chmod`.
- F3, test first (`crates/micold-daemon/tests/session_env.rs`): `panicked … a session finds the image's plugins: HOME=/root
  …`. Green after `session_env::is_basic` knows `CLAUDE_CODE_PLUGIN_SEED_DIR`: `1 passed`; the core's 10 tests stay green.

## M1b

The tests of T013 to T016 were written before the modules they import, and committed in one commit with them.

- tests: `flow/tests/test_lines.py`, `test_files.py`, `test_mistakes.py` with 36 projects in `mistakes/`, `test_combine.py`, `test_cli.py`
- red, before any code: `flow.test.sh`, `Ran 11 tests … FAILED (errors=5)`: each new module ends in `ImportError`
  (`No module named 'micold_flow.combine'`, `.files`, `.lines`, `cannot import name 'combine'`)
- green for T017 to T019 (`files.py`, `lines.py`, the preset, `combine.py`, `text.py`): all tests but those of `test_cli.py`, which
  stayed red: `No module named 'micold_flow.cli'`, 16 of 21
- green for T020 (`cli.py`, `__main__.py`): `Ran 82 tests … OK (skipped=1)` on Python 3.11, 3.12 and 3.13; the skipped one needs a
  user who is not root, and passes as one
- hostile files, a second cycle. Red: `FAILED (failures=3, errors=3)`: a link above the files was named twice, a linked step used
  twice, a name that is not UTF-8 and a lone surrogate in `.mcp.json` ended in a traceback, `framework = "1"` was told to need
  version 1. Green: `Ran 88 tests … OK (skipped=1)`
- 6000 random flow files and steps (not kept as a test) give a bundle or mistakes, never a traceback

### T013 to T016: red per behaviour, re-observed

In a copy of `flow/`, one behaviour taken out at a time, then `python3 -m unittest discover -s flow/tests -t flow`. Each run was red
only for the tests of that behaviour, and green again after it was put back.

| Task | Taken out | Red |
|---|---|---|
| T013 | the line of what holds an inline key | `test_an_inline_key_has_the_line_of_its_statement`, rows `minutes-text`, `nul` |
| T013 | the line of a syntax error | row `syntax` |
| T013 | the refusal of a link | `test_a_link_is_refused_wherever_it_stands`, `test_a_link_above_the_files_is_named_once`, row `link` |
| T013 | the refusal of an absolute path | `test_what_leaves_the_folder`, row `absolute` |
| T014 | `states no kind` | row `no-kind` |
| T014 | `is not UTF-8 text`, each of its three places | `test_files_that_are_not_utf_8` |
| T014 | `must be a table` for `actions`, an action, `harness` | rows `actions-no-table`, `action-no-table`, `harness-no-table` |
| T014 | `mcpServers must be an object`, the name of a variable | rows `servers-no-object`, `variable-name` |
| T014 | the upper end of `minutes` | rows `minutes-121`, `minutes-hand-off` |
| T014 | the limit of the system prompt, of the agents | `test_the_system_prompt` and two more; `test_the_agents` |
| T015 | the order of the layers | `test_before_and_after_run_framework_preset_project` |
| T015 | `skip` | `test_skip_keeps_before_and_after` |
| T015 | the server's own name in the worker | `test_a_review_with_all_of_the_harness` |
| T015 | the compact JSON | `test_every_byte` |
| T016 | exit 1 of `check` | `test_a_mistake_from_the_folder_and_with_root` |
| T016 | `not verified` | `test_warnings_and_what_only_micold_can_know` |
| T016 | the refusal to overwrite | `test_nothing_is_overwritten` |

### Reviews A and B, round 1

- Tests first: `Ran 93 tests … FAILED (failures=9, errors=1)`: rows `nul`, `nul-step`, `server-form`, `server-name`, `skill-name`,
  `tool-name`, `tool-server`; `test_a_server_named_twice_gives_no_more_tools`,
  `test_a_folder_of_steps_with_a_name_that_is_not_utf_8` and `test_a_number_python_does_not_read` (a `ValueError`).
- Green: `Ran 93 tests … OK (skipped=1)` on Python 3.11, 3.12 and 3.13, and without the skip as a user who is not root.
- Written for behaviour that was there: rows `no-kind`, `actions-no-table`, `action-no-table`, `harness-no-table`,
  `servers-no-object`, `variable-name` and `test_files_that_are_not_utf_8`. Their red is in the table above.
- `test_a_module_of_the_checkout_does_not_take_the_place_of_pythons` holds the call of the user guide, with `-P`; it was never red.
- M1a, review A round 2: the stub of `flow-plugin-smoke.test.sh` left a folder that a user who is not root cannot remove. The suite
  now passes as uid 4321 and as root: `all 29 cases passed`.

### Review A of M1b, round 2

- Tests first: `Ran 95 tests … FAILED (failures=1, errors=1)`: `test_a_number_python_does_not_read` with `0xff…` (`ValueError: Exceeds the
  limit (4300 digits) for integer string conversion`) and `test_what_a_tool_is_limited_to_may_hold_brackets`. Green: `Ran 95 tests … OK`.
- `test_the_largest_number_that_can_be_written` was green before.

## M1c

### T022 to T025: the runner

- Tests first, `python3 -m unittest discover -s flow/tests/runner -t flow`, against a module whose `call` answers `0, ""`: `Ran 71 tests …
  FAILED (failures=95, errors=1)`; the failures count each `subTest`.
- Green: `Ran 71 tests … OK`. Two tests were corrected on the way, not the program: a commit of the test without an identity, and a
  helper that did not know the line `cut off: run it again`.
- `test_paths` then became a table of the patterns (`test_patterns`) and two cases with a repository: 17 s for the same rows before.
- Written for behaviour that was there: `test_a_file_whose_name_is_not_utf_8` (red without `printable`, as `UnicodeEncodeError`), and
  the one answer for all steps that went back together, in `test_the_third_time`.

### T028: the examples of format 1

- Written by the program of this milestone. `test_formats.py` goes on from the journal, in a new launch, to `action done: hand-off`; the
  commits have fixed dates, so they are those the journal names.

### Reviews A and B of M1c, round 1

- Tests first, `python3 -m unittest discover -s flow/tests/runner -t flow`: `Ran 86 tests … FAILED (failures=10, errors=1)`:

| Finding | Test | Red |
|---|---|---|
| F1 | `test_the_third_failure` | the output of the command was not in the stop |
| F2 | `test_a_call_that_makes_no_sense_leaves_the_command_alone` | `Misuse not raised : ['answered']`: a call before it had ended the command |
| F2 | `test_a_third_run_after_two_that_were_cut_off_says_why_it_stops` | `run` was refused as a wrong call, and the stop was not in the journal |
| F3 | `test_the_pull_request_is_reported_for_the_commit_that_passed` | the answer named no commit |
| F4 | `test_a_task_that_another_kind_of_step_finds_not_ready` | `failed: ready/1` |
| F5 | `test_paths_around_the_hand_off_are_those_of_the_task` | `hand-off/1` was passed over |
| F6 | `test_what_names_the_call_that_chooses`, `test_the_flow_after_the_journal_was_lost` | the call was not named |
| F7 | `test_the_correction_after_a_stop_is_not_counted_either` | `{'check/1': 1} != {}` |
| F8 | `test_what_it_leaves_with_another_environment_is_ended_too` | the process was alive |

- Green: `Ran 86 tests … OK`. `test_no_flow_without_a_step_that_chooses` was green before.

## M1d

- T030, tests first, `bash scripts/tests/flow.test.sh`: 16 of 16 new cases `FAIL`, since neither `pack.sh` nor `action.yml` was there. Two
  cases were corrected on the way, not the program: a comment that names `uses:`, and a warning for the step that an earlier case copied.
- T031, tests first, `cargo test -p micold-core release_publishes`: `no {…plugin.json…} in extra-files` and `left: [] right: ["flow-file"]`.
- Green: `flow: passed`, 181 tests and 16 cases; 8 tests of `release_publishes_complete_sets`.
- The script of the job `flow-file` was run by hand: exit 0 with the tag of the packed version, 1 with another tag.

## M2a

The tests of T036 to T039a were written after most of the program: they needed its types and a GitHub that every stand of the
orchestrator can read. So the red below was observed again, by taking parts of the program away in one build.

`cargo test -p micold-orchestrator --test orchestrator flow_start`: `FAILED. 4 passed; 9 failed`.

| Taken away | Test | Red |
|---|---|---|
| the row in the claim's transaction | `a_new_start_replaces_the_flow`, `a_start_fixes_the_flow_of_one_commit_…`, `a_flow_at_both_argument_limits_…`, `only_the_files_of_the_harness_repository_…` | no row: `called Option::unwrap() on a None value` |
| the same | `the_flow_is_stored_with_the_claim_or_not_at_all` | the start went through without the table |
| the names of a worker's variables | `a_step_whose_variable_no_worker_has_refuses_the_start` | `unwrap_err() on an Ok value: … "starting"` |
| links laid out as links | `every_mistake_refuses_a_start_…`, `the_files_are_laid_out_as_the_commit_has_them` | `link`: `file "do.md" does not exist` in place of the link |
| the reason in the key of the event | `a_refused_auto_start_and_first_are_told_once_for_each_reason` | the second reason was not told |
| the limits of time and memory | `a_check_gets_little_time_little_memory_and_no_environment` | it ran on, and had 512 MiB |

- Seen red in the round after the reviews, by taking away or breaking what each covers (`test result: FAILED` of `flow_start`: 10 of 15, of
  `task_flow`: 6 of 6):

| Changed for the run | Test | Red |
|---|---|---|
| a branch that is not there gives the preset | `what_cannot_be_read_refuses_a_start_and_says_what` | the start went through; its first case, the branch, was seen, the later ones were not (seen after round 2, below) |
| GitHub gets the whole bound of the start | `a_silent_github_refuses_a_start_in_time` | 8.27 s in place of less than 8 |
| no `-I`, and the step's folder as the current one | `a_start_runs_nothing_of_the_project_and_adds_little_time` | the project's module ran in the check: `flow_unreadable` in place of `flow_mistakes` |
| a repository that is not on GitHub gives the preset | `a_harness_that_is_not_on_github_refuses_the_start` | never refused |
| no judge for a start that the rules refused a moment ago | `a_board_that_moves_between_the_two_looks_starts_no_task_without_a_flow` | the start went through |
| only the first mistake is handed on | `every_mistake_refuses_a_start_with_the_text_of_the_check`, `a_flow_at_both_argument_limits_…` | `bad-mcp`: the second line is missing |
| any format is read | `a_newer_format_and_a_text_that_is_no_flow_are_refused` | format 2 was read |
| `skipped` is not written | `every_format_the_framework_ever_wrote_is_read_…` | the field is missing |
| a path that leaves the folder is let through | `a_file_outside_the_frozen_folder_is_refused` | `../x` was read |
| the digest of the bundle alone | `the_digest_is_of_both_texts` | another digest |
| `place` instead of `where` | `a_refusal_names_every_mistake_and_reads_back_…` | `Null` in place of `review` |

- Red on the way, for a fault that was there before: with another harness repository the project's own one was read at the harness's URL
  (`repository app is not on github.com`). Corrected in `repository_url_of`.
- Green: flow_start 13; the whole suite `orchestrator` 1297 (before `a_board_that_moves_…` was added and the bound of T044 corrected); lib 459;
  `hold_and_first` 9; `bounce_limit` 3; store and board tests on PostgreSQL 16 as well, 116.
- Not run here: the kind suites. `access::refusal` changed with FR-023: a start that a silent GitHub does not answer is refused now.

### The findings of round 1

Each with its fix taken away, in the same runs:

| Finding | Test | Red |
|---|---|---|
| A-F1 | `a_renamed_harness_repository_is_read_where_it_went`, `a_read_follows_a_renamed_repository_on_the_same_host_alone` | `GitHub answered 301: Moved Permanently`; `None` |
| A-F2 | `only_the_files_of_the_harness_repository_make_the_flow` | `develop` of the repository before was looked for in the new one |
| A-F3 | `a_silent_github_…`, `a_slow_github_leaves_a_pod_its_check_and_its_place`, `a_check_gets_little_time_…` | 8.27 s; 0 s left for the check; it had 3 s |
| A-F4 | `a_step_whose_variable_no_worker_has_refuses_the_start` | `a worker has no variable "LC_ALL"` |
| A-F5 | `an_issue_of_a_repository_that_left_the_project_refuses_the_start` | `acme/a/issues/45` was read and the task started |
| A-F6 | `a_refusal_keeps_a_limited_part_of_very_many_mistakes` | 5,000 kept |
| A-F7 | `a_project_without_files_gets_the_preset` | `the check ended with 2` |
| A-F8 | `the_requests_of_one_reader_share_a_connection` | the second request had no answer |

- Green: the whole suite `orchestrator` 1300 (flow_start 15), its lib 460, `hold_and_first` 9, `bounce_limit` 3; core task_flow, client_api, errors, mcp
  169; daemon `github` 25; e2e `fake_github` 10; clippy of the four crates with `-D warnings`; `tsc` of the protocol and the client.

### The findings of round 2

Each fix or mapping broken alone, by a variable in one build that is not in the commit (`HttpGh`, `flow_source.rs`, `queue.rs`, `issues.rs`):

| Finding | Broken | Test | Red |
|---|---|---|---|
| A-F1 | any redirect of an issue is followed | `an_issue_is_read_in_its_own_repository_alone` | `left: 200, right: 301` |
| A-F1 | the same | `a_transferred_issue_refuses_the_start` | the start went through: `"state": "starting"` |
| A-F1 | the same | `an_issue_that_was_transferred_is_not_found_and_no_comment_is_asked_about` | `"title": "Of another repository"` under the old number |
| A-F2 | no words of its own for a redirected write | `a_write_to_a_renamed_repository_says_that_its_address_is_to_be_corrected` | the message does not name the address |
| B-F1 | a write follows as a read does | `a_write_follows_no_redirect` | `left: 200, right: 301` for POST |
| B-F1 | a redirect that is not followed reads as no answer | `a_repository_that_went_to_another_host_is_not_found` | `no_answer` in place of `not_found` |
| B-F1 | the client follows to any host by itself | the same | `GitHub did not answer in time`: it went to the other host |
| B-F3 | 502 of the branch reads as not found | `what_cannot_be_read_refuses_a_start_and_says_what` | its case `/git/ref/heads/main`, 502 |
| B-F3 | 403 reads as no answer | the same | its case `/git/trees/`, 403 |
| B-F3 | 500 of a file reads as not found | the same | its case `/git/blobs/`, 500 |
| B-F3 | the labels keep the reason of the read, for no answer | the same | its case `/issues/42`, 502 |
| B-F3 | the same, for a refusal | the same | its case `/issues/42`, 401 |

- Green: orchestrator `flow_start` 17 and `issues` 21; daemon `github_http` 9. The whole suite `orchestrator` was not run again.

### The minor findings of round 3

GitHub's answer to the look at a repository by its name, which decides whether a moved issue is followed, was lost. Fixed at the start of M2b:

| Broken | Test | Red |
|---|---|---|
| 401, 403, 404 and 429 of the look read as a moved issue | `an_issue_is_read_in_its_own_repository_alone` | `left: (200, "repositories/7/issues/5"), right: (401, "repos/o/r")` |
| 500 and 502 of the look are not seen | the same | `left: (200, …), right: (500, "repos/o/r")` |

- Green: daemon `github_http` 9.

## M2b: the card (US4)

T049 was built in M2a, so T048 is seen red with its line `flow_refusal:` of `task_row` set to `None`.

| Changed for the run, or not there yet | Test | Red |
|---|---|---|
| `flow_refusal: None` in `task_row` | `flow_start::a_client_has_the_reason_of_a_refused_start_until_one_succeeds` | `a server message arrives: nothing within 20s`: no row with a reason |
| no card for the refusal | `flow-refusal.spec.ts`, its 4 cases on the mock, wide and 390 px | `getByTestId('task-flow-refusal-a')`: `element(s) not found` |
| each mistake on one line, cut | the same, *every mistake is on the card* | the three lines are named as wider than their box |
| the first mistake alone | the same | the text of the second is not in the card |
| the block 700 px wide | the same | the block and each line are outside the card |

- Green: `flow-refusal`, `coordinator-board` and `worker-tuning` in Chromium, 28 passed; the two cases against a real orchestrator
  (`client-e2e-real`'s test filter, `in_the_browser`), 2 passed; jest `features/coordination`, `i18n` and `lint`, 701; typecheck and lint.
- Not run here: Firefox and WebKit, which CI runs on PR 2.

### The findings of round 1

Seen red before the fix:

| Finding | Test | Red |
|---|---|---|
| A-F1 | `board.test.tsx`, *says in en / pl what could not be read* | "GitHub did not tell the labels of the task's issue." |
| A-F2 | the same file, *names each mistake as the check does* | the next step names the default branch alone |
| A-F4 | `a_part_of_a_list_is_no_answer` | `left: Refused, right: NoAnswer` |

- A-F2 also changes the coordinator's text (`FlowRefusal::message`). A-F3 is the guide: a repository keeps its branch when another becomes the harness, as
  `only_the_files_of_the_harness_repository_make_the_flow` already shows. A-F5 is a timeout, A-F6 the place of a comment: neither has a test of its own.
- Green: jest `features/coordination` and `i18n` 664; orchestrator `flow_start` 19; core `flow` 17; `flow-refusal` in Chromium 4; clippy of core and the
  orchestrator; typecheck and lint. The case against a real orchestrator was not run again.

## M3a: the worker's launch (US3)

Each behaviour broken alone, by a variable in one build that is not in the commit; the same build without the variable is green. `lib` is
`task_flows/tests.rs` of the daemon, `conn` its `tests/task_flows.rs`, the rest is `flow_worker.rs`.

| Changed for the run | Test | Red |
|---|---|---|
| the CLI gets the worktree in place of the frozen folder | `nothing_on_the_branch_or_merged_later_changes_the_flow_of_a_worker_that_runs`, `another_harness_repository_leaves_a_running_worker_its_flow`, `a_daemon_without_the_flow_gets_it_again_before_the_session_goes_on` | `left: …/.claude/worktrees/task-…`, `right: …/task-flows/<task>/<digest>` |
| a missing flow is not given again | `a_daemon_without_the_flow_gets_it_again_before_the_session_goes_on` | `its session is resumed: nothing within 20s` |
| a daemon without `task-flow/1` is asked all the same | `a_daemon_that_is_too_old_starts_no_worker_and_the_release_is_named` | `the start failed: nothing within 20s`: the worker started |
| the flow's variables are not in the settings file | lib `a_worker_starts_on_the_frozen_flow_alone`; conn | `MICOLD_FLOW_CONTEXT`, `left: None` |
| the digest is not compared | lib `what_is_not_the_flow_that_is_named_is_not_kept`; conn | `unwrap_err()` on `Ok` |
| another version of the framework is taken | lib `every_format_up_to_this_releases_is_run_and_no_later_one` | `unwrap_err()` on `Ok` |
| the daemon says that it has every flow | lib, 4 tests; conn | `!flows.has(&flow)`; the session was created |
| the session does not keep the name of its flow | conn `a_session_starts_on_the_flow_it_names_or_not_at_all` | the CLI's arguments are those without a flow |
| `--agents` for a flow without agents | lib `a_flow_without_agents_and_servers_adds_no_argument_for_them` | `left: 1, right: 0` |
| the flow stays when its workspace goes | lib `a_flow_goes_with_its_workspace_and_one_that_never_ran_with_the_next_start` | `!kept.flows.has(&second)` |
| the limit of a shell call is fixed | lib `a_shell_call_may_last_as_long_as_the_longest_command` | `left: "600000", right: "2760000"` |

- Green: core 1805 of its suite `main`; daemon lib 556 and the 15 targets of sessions, holds and launches; orchestrator lib 460, `flow_worker` 5, and its
  whole suite `orchestrator` once: 1309 passed, 5 failed. Four of them, in `worker_news.rs`, had a daemon in the test's process without a keeper of flows,
  and pass since it has one. The fifth, `ws_turn_queue::a_take_back_whose_daemon_is_gone_says_that_no_answer_came`, failed once in that run, beside other
  builds; it passed 6 times alone and 64 times with 16 at a time. Its cause is not known. The whole suite was not run again.
- Four tests of core and one of the daemon take a right away from a file, which root does not notice; they fail here as root and pass as another user.
- Two `--mcp-config` add up: tried with Claude Code 2.1.358, both servers started. No test has the real CLI.

### M3a, after round 1 of the reviews

All reds of M3a, those above and these, were seen **after** the program was written, by breaking one behaviour at a time in a build that is not in the
commit. None is a red from before the code. `lib` and `conn` as above; `orch` is the suite `orchestrator`.

| Changed for the run | Test | Red |
|---|---|---|
| a worktree is made before the flow is handed | orch `nothing_starts_on_a_daemon_that_does_not_take_the_flow` | `left: ["make d1 api", "make d2 api", "make d2 api", "start d2 1"]`, `right: ["make d2 api", "start d2 1"]` |
| a replacing session is created without the flow | orch `the_session_that_replaces_one_runs_by_the_flow_of_its_task` | `left: [… "create d1:a d1:task-48fb0363"]`, `right: [… "create d1:a d1:task-48fb0363 by d1ge57"]` |
| the prompt's `\r\n` arrive as `\n` | lib `a_process_gets_both_texts_whole_at_their_limits` | `assertion failed: prompt.contains(&index) && prompt.contains(&own)` |
| `--agents` is cut at 100,000 characters | the same | `left == right` on the text of `--agents` |
| a refusal by the daemon is taken for no room | orch `nothing_starts_on_a_daemon_that_does_not_take_the_flow` | `left: "no_capacity"`, `right: "flow_refused"` |
| the session that replaces one over several repositories is only created | orch `the_session_that_replaces_one_over_several_repositories_is_laid_out_again` | `left: [… "create d1:a … by d1ge57"]`, `right: [… "lay out a / task-1286e971 …"]` |
| a task over several repositories starts without them | lib `a_task_over_several_repositories_does_not_start_before_they_are_known`; conn `a_second_session_of_a_workspace_knows_its_repositories_too` | `unwrap_err()` on `Ok`; the session is `Running` |
| a deleted worktree takes the flow although a session is left | conn `a_deleted_worktree_takes_the_flow_of_its_worker_and_of_no_other`; lib `a_flow_goes_with_its_workspace_and_one_that_never_ran_with_the_next_start` | `left: Some("this daemon does not have the flow of the session's task")`, `right: None` |
| `WorktreeDelete` forgets no flow | conn, the same | `assertion failed: !folder.join("t-1").exists()` |
| the flow is handed before the access | orch `a_session_without_its_flow_has_its_token_before_it_gets_the_flow` | `left: Some(false)`, `right: Some(true)` |
| a refused flow ends the round over the sessions | orch `a_refused_flow_keeps_no_other_session_waiting` | `both flows are handed: nothing within 20s` |
| the instructions are not measured | conn `a_worker_whose_instructions_do_not_fit_in_one_argument_does_not_start` | `Couldn't start this session: Argument list too long (os error 7)` |
| a launch without the settings file is not refused | conn `a_worker_does_not_start_without_its_settings_file` | the session is `Running` |

- Found on the way: `a_daemon_that_starts_a_second_time_in_its_pod_waits_for_the_orchestrator` failed (`it resumes by itself: nothing within 20s`) once a
  launch without the settings file was refused. The daemon resumed its sessions **before** it bound the receiver of the hooks, so a worker that it
  resumed after a restart had no settings file, and its branch could have named another flow. The receiver is bound first now; the test passes.
- Not changed: `BASH_MAX_TIMEOUT_MS` is written for every flow (A-F8). T005 and contracts/runner.md want it so, as the branch could lower it; the guide and
  the contract say now that a higher limit of the project does not hold either.
- Green at the end, on the code without a break: daemon lib 557 and `task_flows` 5, `auto_resume`, `hold_resume`, `stateless_order`, `session_survival`,
  `session_start`, `hooks_receiver`, `history_service_restart`, `one_session_per_worktree`, `worktree_processes`, `startup_script`, `mcp_binding_spawn`,
  `supervision_giveup`; core lib, protocol and mcp 104; orchestrator lib 460, `hold_and_first` 9; the modules of the suite `orchestrator` that the fixes touch: 235
  passed, 1 failed. That one, `worker_pods::a_close_goes_on_after_a_restart_and_a_failed_deletion` (a placement of the closed worker is still there), is older:
  alone it passes, and with 8 at a time it fails in 8 of 24 runs here and in 10 of 24 runs of the build from before M3a.

### M3a, after round 2 of the reviews

Seen after the program was written too, by breaking one behaviour at a time.

| Changed for the run | Test | Red |
|---|---|---|
| `WorkspaceHold` resumes nothing on a daemon that kept its list | conn `a_worker_over_several_repositories_resumes_after_a_restart_once_they_are_known` | `1 of 2 starts` |
| the resume at the start does not leave such a session out | the same | `assertion failed: !shop.state.resume_attempts_spent(session)` |
| the new session is looked for in the repository's worktree | orch `a_new_session_over_several_repositories_whose_answer_was_lost_is_taken` | the unit still has its old session |

- The restart in the first test is a second `DaemonState` on the `projects.json`, the flows and the conversations that the first left, more often than a
  session has tries, with the resume of the start each time and the real messages after it.

## M3b: the worker's words (US1, US2)

`contract` is `role_prompt_contract.rs`, `flow_worker` the module of the suite `orchestrator`, `op` the unit tests of `report_not_ready.rs`.

### T059: the texts of the worker

- test: `contract::the_worker_prompts_match_the_catalog`, `the_worker_prompt_describes_no_action_of_the_flow`, `the_worker_prompt_names_the_program_by_its_full_path`,
  `the_worker_prompt_is_at_most_16_kib_once_it_is_filled`, `this_repositorys_workers_read_what_they_read_before_the_flows`
- red: before the new text, `7 passed; 4 failed`: `the worker prompt must name report_not_ready(...) with its arguments`; `read and explore` is still in it;
  `assertion failed: WORKER_TEMPLATE.contains(PROGRAM)` twice. The test on this repository's file was green at once: the file is a copy of today's text.
- green: T061 and T064; core `main` 158 passed.

### T060: the worker that is told, and the task that is not ready

- test: `flow_worker::a_worker_is_told_each_action_once_and_the_projects_text_behind_it_or_alone`, `a_task_that_is_not_ready_waits_in_to_do_for_its_coordinator`,
  `a_task_that_was_not_ready_starts_again_on_a_machine`
- red: before the code, `1 passed; 3 failed`: `the plan is an action: … (Your task is in PLAN: read and explore …`; `left: "not_found"`, `right: "wrong_phase"`, as the
  tool did not exist; `CoordinatorCallError { code: "not_found", message: "no such unit" }`.
- green: T061 and T063.

### T062: `hand-off` cannot be changed yet

- test: `flow/tests/test_combine.py` (`HandOff`, `test_the_hand_off_is_the_runtimes_until_it_runs_as_the_flow_says`, the index), the mistakes `hand-off-changed` and
  `minutes-hand-off`
- red: before the code, `FAILED (failures=5, errors=4)`: the rows of both mistakes, the index with `hand-off`, no `FIXED`.
- green: 187 tests. The tests that need steps on `hand-off` open it by `opens_the_hand_off`; `test_cli.py` runs a process of its own and expects the mistake.

### T063: `report_not_ready`

- red: that of T060 for the whole. The unit tests of the operation, of the branch names, of the session's end and of a task sent back later were written with the
  code or after it. Each behaviour broken alone after that, by a variable in one build that is not in the commit; without the variable the build is green.

| Changed for the run | Test | Red |
|---|---|---|
| the next start has the branch of the last | `merge_gate::a_task_that_was_not_ready_before_is_sent_back_with_its_last_worker`; `flow_worker`, on a machine | `left: "task-1c776469"`, `right: "task-1c776469-r2"`; no second unit |
| only an attempt that was sent back is an earlier start | `board_sessions::the_worker_of_a_task_that_was_not_ready_is_stopped_once` | `left: []`, `right: ["stop s-…"]` |
| a decision is carried out on the first start of its attempt | `merge_gate`, the same | `left: Running`, `right: Done` |
| the task is not held from auto-start | `op`, `flow_worker` (2) | `assertion failed: kept.held && …`; `task.held && task.first.is_none()` |
| it stays first | `op`, `flow_worker` | the same assertions |
| its place is no news | `op` | `assertion failed: env.queue.capacity().unwrap().of("c1") > capacity` |
| its unit stays open | `op`, `board_sessions`, `flow_worker` (2) | `left: Running`, `right: Done` |
| a task with a plan is taken | `op`, `flow_worker` | `unwrap_err()` on `Ok` |
| a repeat is not known | `op` | `unwrap()` on `not_found` |

- Green at the end: orchestrator lib `coordination::` 195; of its suite the modules `flow_start`, `flow_worker`, `merge_gate`, `board`, holds 196, and `board_sessions`,
  `coordinator_calls`, `start_flow`, `worker_pods`, `queue`, `auto_start`, `ws_default_models` 357 passed, 1 failed. That one is
  `worker_pods::a_close_goes_on_after_a_restart_and_a_failed_deletion`, known from M3a (8 of 24 runs, 8 at a time); with this code 11 of 24, and 10 of 24 before M3a.
- Not run here: the store on Postgres (`MICOLD_TEST_POSTGRES_URL` is not set).

## M3b, after round 1 of the reviews

Seen before the code:

| Test | Red |
|---|---|
| `flow/tests/runner/test_next.py`, `test_a_task_on_the_fast_path_whose_worker_goes_back_to_plan` | `'build/1' != 'write-plan/1'` |
| `contract::the_worker_prompt_acts_once_on_a_plan_that_does_not_hold` | the row of `plan_invalid` names the call alone |
| `board::capacity_free_leaves_out_a_task_that_is_not_ready` | `left: (1, [the task, the other])`, `right: (1, [the other])` |

- `board::an_auto_start_after_a_task_was_not_ready_is_told_too` and `flow_worker::a_worker_that_reported_its_plan_invalid_keeps_its_place_when_it_reads_of_it`
  failed before the code too, but for a mistake in the test. Their reds, by a variable in one
  build that is not in the commit: with the old key `request_mismatch` on the second start; with the old words of the event
  `read the reason, then call record_plan with a new plan`.
- `op::a_task_on_the_fast_path_is_not_ready_until_its_worker_reported` describes what was there (D74) and was green at once.
- `board::tests::a_worker_by_a_flow_is_sent_to_the_program_and_told_no_step` was written with the code.

## The merge of main before M3c

- `store_migrations::the_task_flows_migration_adds_its_tables_…` was red with the old fixture (`v0042.sql` over 43 migrations), green with `v0043.sql`.
- `role_prompt::tests` were red until the text without a flow had `{{fix_rule}}` filled in. The rest of the merge was held by the tests of both sides;
  those of `next_step` and of the prompts were changed to the words of D78 and D79, and `a_worker_by_a_flow_is_told_of_the_trouble_beside_the_cause` is new.

## M3c

T066 to T068 test what M1 to M3b built, so most of it was green once the test was right. What was red:

| Test | Red | Cause |
|---|---|---|
| `flow_worker::a_project_without_files_goes_from_its_issue_to_the_merge_by_the_preset` | `its task comes back: nothing within 20s`, with no read of the pull request at the stand's GitHub | the monitors asked the address of the environment, not the one the orchestrator was given (D82) |
| `flow_worker::a_project_with_its_own_steps_runs_them_in_the_order_of_its_files` | `left: ("check/1", Some(2))`, `right: ("check/1", Some(1))` | the test: a worktree of the stand is a clone of another repository, without the project's files |
| `worker_pods::merged::closing_a_done_worker_with_a_merged_pr_frees_its_place`, after D82 | `nothing is left of the worker: nothing within 20s` | the test wrote the merge into the store, and the monitor now read the pull request as open. These tests have GitHub refuse such reads, as it did before |
| `scripts/tests/e2e-inventory.test.sh` | `flow::f1_… is declared neither for pull requests nor for the full set` | the new kind test, declared since |

Seeded after that, to show that each faster twin of `f1` sees it: the actions of a column run in the reverse order (`runner.py` `_stage`). T066 `left: "open-pr/1"`, `right: "build/1"`; T067
`left: ("review/1", Some(2))`, `right: ("check/1", Some(1))`; the test of T053 `left: ["open-pr", "look", "tool", "build"]`, `right: ["build", "tool", "look", "open-pr"]`.

- US2 scenarios 5 to 9 beside the label in T067: `flow/tests/runner/` (conditions, a skip with steps around it, a review whose files changed, a prompt that runs as an agent) and
  `flow/tests/test_combine.py` (the defaults of a review).
- `f1` did not run here: there is no cluster. Its rules and its project did, against `claude` 2.1.358 with the arguments of a worker, the frozen flow, the built `micold-fake-github` and
  a stand-in for the tools `record_plan` and `report_pr`: 17 requests, every step in the order of `show`, the reviewer with the rubric of the default branch, effort `low` and the tools `Read` and
  `Grep`. What the test reads of the requests was tried on that record, and the push and the restore of the default branch by hand against the same program.
- Two faults of the script were found that way: the mode `auto` refuses what broad rules allow, since its check needs the real API (D81), and an agent's report comes back in another
  message than the result of its call.

### PR 2, the first CI run (52373927078 on 4f3bef53)

16 tests of `build + test` were red, the kind suites green. Each cause was seen here with CI's message before its fix, and the same test passed after it.

| Tests | Red | Cause |
|---|---|---|
| 13 of `hold_and_first` | `flow_unreadable: … the branch  of github.com/octo/repo: GitHub answered 404` | the fake GitHub's repository was kept in the target folder for the next run. `rust-cache` keeps the folders there and deletes the files, and `seed_repo` took the folder for the repository; a start of a task reads it since M2a. Seen here with the files deleted. `seed_repo` now asks for the branch (`a_repository_that_lost_its_files_is_seeded_again_…`), and each process has a repository of its own |
| `auto_fix::at_a_start::a_task_that_is_off_…` | `flow_unreadable: … repository app is not on github.com` | the test came with main (#3072): its project was on gitlab.com and its daemon kept no flows |
| both of `unreported_pr` | `flow_refused: this daemon keeps no flows of tasks` | the test came with main (#2900): its daemon kept no flows |

Main moved twice before the next run (#3136, #3108): our protocol is 139 and our migration 0047. After #3108 `flow_worker::a_task_that_is_not_ready_waits_in_to_do_for_its_coordinator` was red with `the next task
starts: nothing within 20s`. The next task had started; the stand's `passes` waited, with the clock at rest, for an answer of the daemon whose pod had just gone. `heard` now asks the pods that are up only.

## M4a

- T070: `hand_off::step` was a stub that changes nothing first: 8 of the 10 tests of `crates/micold-core/tests/hand_off.rs` were red (each on its state or number of tries), the two that ask for no change were green. After the code 10 passed.
- T071 was written with the driver, not before it, except where a test found something:

| Test | Red | Cause |
|---|---|---|
| `board_sessions::hand_off::a_new_session_reads_the_task_with_its_prompt` | no `Its pull requests: ` in the prompt | the board forgot the pull requests of a task once it was Done; `facts_in` keeps them now |
| `merge_gate::an_approved_item_merges_once_…`, `the_unit_of_every_item_that_is_done_is_closed` | `left: Running`, `right: Done` | the rule changed: a unit with a hand-off stays until that is over. Both assert that now, and then that it is closed |
| `worker_pods::done::a_merge_on_github_gives_the_pod_back_…`, `flow_hand_off::several_pull_requests_of_a_task_have_one_hand_off`, in about half of the runs | `it is asked for its hand-off: nothing within 20s` | two causes. The hand-off stood at `due` and waited for room: the daemons of the stand told the load of this machine, above its cores; they have the open start gate now that `worker_news.rs` has. And without any hand-off: a read of GitHub that had begun before the test wrote the merge into the store wrote the open pull request over it; the test's write has a new version now, which turns such a read away. After both 8 of 8 alone and 3 of 3 with their modules |
| `daemon/tests/task_flows.rs::a_session_starts_on_the_flow_it_names_or_not_at_all` | `left: 6`, `right: 5` variables | `MICOLD_FLOW_PROGRAM` is new |
| `flow/tests`, the cases that expected `hand-off cannot be changed yet` | red once `FIXED` had left `combine.py` | the temporary rule of M1 (T075); its case `hand-off-changed` is gone |

- T076: `f1` did not run here, as there is no cluster. Its three new rules did, against `claude` 2.1.358 with the prompt that `hand_offs.rs` types, a flow frozen from the test's project, the built `micold-fake-github`,
  `gh` over the socket of `gh_forward.py` and a stand-in for `report_hand_off`: 4 requests; the issue `closed`, one comment with a line for each acceptance line, `finished` reported.

### M4a, after the reviews

T071, T073 and T074 were not written test first: the driver, the report and their tests came together, and only the rows above were seen red.
What follows is red proof after the fact. Each production path was disabled by a temporary switch in the built code (`MUT=<name>`, never
committed), and the test that names the behaviour was run against it. The same build without a switch passed all of them.

| Behaviour | Disabled | Test | Red |
|---|---|---|---|
| US6.1 | the look at open hand-offs | `flow_hand_off::the_worker_settles_the_issue_after_the_merge_…` | `it is asked for its hand-off: nothing within 20s` |
| US6.1, one session | the same | `board_sessions::hand_off::a_parked_worker_is_resumed_…` | `left: []`, `right: ["restart s-…"]` |
| US6.2, US6.11 | the message about an open issue | `flow_hand_off::an_issue_that_a_projects_own_hand_off_leaves_open_…` | `the coordinator is told: nothing within 20s` |
| US6.3 | `Loaded::hands_off`: the unit is closed with the merge | `flow_hand_off::the_worker_settles_the_issue_after_the_merge_…` | `it is asked for its hand-off: nothing within 20s` |
| US6.4 | the message about a hand-off that was given up | `flow_hand_off::a_hand_off_that_is_not_reported_…` | `the coordinator is told: nothing within 20s` |
| US6.5 | the limit to tasks that ended Done | `board_sessions::hand_off::a_task_that_did_not_get_done_…` | `RejectClose`: it has a hand-off |
| US6.10 | the look at tasks without a pull request | `flow_hand_off::a_hand_off_that_is_not_reported_…`; `board_sessions::hand_off::a_worker_without_a_pull_request_…` | `it is asked for its hand-off: nothing within 20s`; `one prompt: []` |
| US2.11 | the index in the prompt | `flow_hand_off::a_worker_with_the_projects_own_instructions_…` | `left: 0`, `right: 1` tables |
| US3.4 | nothing: no code reads the flow again, so none could be disabled. The project had the changed flow already when the task started | `flow_hand_off::an_issue_that_a_projects_own_hand_off_leaves_open_…` | the step printed `announced: second` |

The fixes of the review findings, the same way for the Rust ones, and against the old `runner.py` for A6:

| Finding | Disabled | Test | Red |
|---|---|---|---|
| A2 | `at_prompt` | `nothing_is_typed_into_a_session_that_asks_the_user` | a call `before the prompt` |
| A3 | the look goes on after an error; the wait for another worker | `a_hand_off_that_fails_leaves_the_others_alone`, `a_worker_whose_worktree_another_one_has_…` | the look ends with `internal`, in both |
| A4 | only a failed start is replaced | `a_session_that_ends_in_its_turn_is_resumed_and_not_replaced` | `left: ["create …"]`, `right: ["restart …"]` |
| A5 | `stops_later` | `a_session_that_comes_up_after_the_end_…`, `a_worker_that_does_not_come_up_…` | `left: []`, `right: ["stop …"]` |
| A6 | the old runner | `test_a_hand_off_that_is_asked_for_again_has_its_time_again`, both cases | `stop: ask your coordinator` instead of `passed: hand-off/2` and of the step |
| B2 | the 10 minutes; the message after them | `an_issue_that_cannot_be_read_is_told_after_ten_minutes` | told at once; `once: []` |
| B3 | the limit of the report | `a_report_that_is_too_long_is_refused` | `Ok(…"ended"…)`. A coordinator that calls `report_hand_off` is refused in `the_worker_settles_…`; that was green at once |

`a_coordinator_does_not_close_the_unit_of_a_task_that_is_done` (A1, B4) came after its text; the text before has none of the phrases that it
looks for. `a_session_that_its_daemon_forgot_in_its_turn_is_replaced` came after its code and was not seen red.

## M4b

- T078: `message_to_finished` did not exist: `crates/micold-core/tests/hand_off.rs` did not compile (`E0432: no `message_to_finished`, `Message``). After the code its table passed.
- T081, the pod: three tests of `crates/micold-core/tests/worker_place.rs` were red first (29 passed, 3 failed): a worker that is over got `EndSession` instead of `Check`, and a kept pod went `Suspending` instead of staying
  `Present`. After the code 92 of core's `hand_off`, `worker_p…` and `worker_resize` passed.
- T079 and the rest of T080 and T081 were not written test first: the paths that store a message came first, then their tests. What follows is red proof after the fact, with switches in the built code as for M4a. The same
  build without a switch passed all of them.

| Behaviour | Disabled | Test | Red |
|---|---|---|---|
| US6.6, FR-033 | refused while the hand-off is open | `flow_hand_off::after_the_hand_off_a_message_is_refused_…`; `board_sessions::hand_off::a_message_reaches_a_worker_…` | `Err: task_finished`, in both |
| US6.6, a worker that is brought back | a message for it takes the usual way | `board_sessions::hand_off::a_message_reaches_a_worker_…` | `left: Null`, `right: true` for `in_hand_off` |
| US6.7, US6.9, FR-034 | the refusal | `flow_hand_off::after_the_hand_off_…`; `board_sessions::hand_off::a_message_after_the_hand_off_is_refused_and_not_stored` | `left: "unit_ended"`, `right: "task_finished"`; the answer is stored |
| SC-007 | `tell_unread` | `flow_hand_off::after_the_hand_off_…` | `the unread answer is told: nothing within 20s` |
| US6.8, FR-035: who started it | `person_starts` in `web.rs`; `by_person` of the driver | `flow_hand_off::after_the_hand_off_…`, `a_session_started_by_hand_outlives_the_hand_off` | the pod is not `Present`; `its pod is kept: nothing within 20s` |
| FR-035: idle, and all saved | the two rules of `worker_place.rs`, one each | both of `flow_hand_off` | the pod is away; its row is gone |
| FR-035: the check of a worker that is over | the rule of `checking` | `flow_hand_off::a_session_started_by_hand_…` | `its pod is kept: nothing within 20s` |
| FR-035: the board parks nobody's session, workers without a pod | `to_stop` | `board_sessions::hand_off::a_session_that_a_person_started_after_the_end_runs_on`, `a_persons_session_outlives_the_hand_off_…` | the unit is parked; a stop is made |
| FR-035: then today's rule | `persons_left` | `flow_hand_off::a_session_started_by_hand_…`; `board_sessions::hand_off::a_session_that_a_person_started_after_the_end_runs_on` | `its pod goes: nothing within 20s`; `person_since` stays |

- `flow_hand_off::a_session_started_by_hand_…` was red under load and green alone at first: its clock stood still while it waited, so the second look at the session that ended never came a minute after the first. The clock goes on in
  the wait now; the module passed 4 of 4 after it.

### M4b, the findings of round 1

Test first: the commit "red tests for the findings of the first reviews of M4b" has these tests without the fixes.

| Finding | Test | Red |
|---|---|---|
| A1, B1: a prompt starts a finished worker that is down | `flow_hand_off::a_prompt_of_a_person_starts_a_finished_worker_for_them` | `left: (Kept, Away)`, `right: (Kept, Present)` |
| A2: the runtime brings a person's session back for the hand-off | `board_sessions::hand_off::a_session_that_the_runtime_brings_back_is_no_persons` | `left: Some(1004)`, `right: None` for `person_since` |
| A3: a new start and an earlier "down since" | `board_sessions::hand_off::a_new_start_of_a_person_has_its_own_minute` | `person_since` is gone; only after the person had ended the earlier one, the other case was green |
| A4: a session out of reach that its person ends | `flow_hand_off::a_session_out_of_reach_that_its_person_ends_gives_its_pod_back` | `left: Some(1700000000)`, `right: None` for `person_since` |
| A4: a pod that failed | `worker_place::a_persons_pod_that_failed_is_given_back` (core) | `left: Present`, `right: Suspending` |
| A5: one unread answer, told twice | `queue::tests::an_answer_unread_at_the_end_of_a_hand_off_is_not_told_twice` (lib) | told although the hand-off had ended |

- The first run of A4 after the fix was red for its test: a check of what is unsaved that had begun waits 8 s for the daemon, and the clock went on before the driver noted when that was away. The test waits for the note now.
- B3: `flow_hand_off::a_session_started_by_hand_…` waited 20 s for the minute, the last check and the release together. It waits for each by itself now.

### M4b, after the merge of main with #2968 M2

Since #3153 a worker gives its pod back while its task waits. Test first: the commit "red tests for a hand-off without a pod, and a person's start meanwhile" has these tests on the merge, without the code.

| What | Test | Red |
|---|---|---|
| The pod comes back for the hand-off, waits for a place, and that costs no try | `flow_hand_off::a_worker_without_a_pod_gets_it_back_for_its_hand_off` | `it waits for a place: nothing within 20s` |
| A pod that does not come back in both tries | `flow_hand_off::a_hand_off_whose_pod_does_not_come_back_is_given_up` | `it gave up: nothing within 20s` |
| A person starts it while its pod is away, and the hand-off ends before the pod is back | `flow_hand_off::a_persons_start_outlives_a_hand_off_that_ends_without_a_pod` | `its pod is back: nothing within 20s` |
| A person starts it while the driver reads what is unsaved for the last time | `flow_hand_off::a_session_that_a_person_starts_during_the_last_read_keeps_its_pod` | `its pod is there` |
| The same in the rules | core `worker_place`: `a_pod_comes_back_for_a_hand_off_without_a_slot_and_without_its_session`, `the_pod_of_a_persons_session_is_not_given_back_for_its_task`, `a_persons_start_goes_on_when_the_unit_ends_before_the_pod_is_back` | `Resuming` instead of `Present`; `EndSession` for a task on hold; `Checking` instead of `Kept` |

- The give-up test had one more step after the first green: that the second try asks for the pod again. It was red on the first form of the code, which took the time of the row for the failure of this try, and looped with a clock that
  stood still. The try is remembered instead.
- A first form of the code parked the unit when it asked for the pod. That took it from a person who started the session at the same time, once in six runs of the third test. It parks nothing now.
- The merge made `flow_hand_off::a_session_out_of_reach_…` red for its test, with and without the new code: the stand reads what is unsaved for 600 s since #3153, and a check in flight held the driver as long. The test has a stand of its own with 3 s.
- `flow_hand_off::a_session_started_by_hand_…` failed now and then, on the merge without the new code too: the board looks at the sessions when the clock is at a full ten, and ticks each second, so a clock that went on at once was seldom seen there.
  The clock stands still there for a tick now.
- `worker_pods::resize::a_session_that_its_new_pod_left_down_…` of main failed in the whole run (`it is None: nothing within 20s`). With 8 copies at once 7 of 24 passed, and 10 of 24 on the merge without the new code; alone it passes. Not touched.

### M4, the review of the hand-off without a pod

Test first: the commit "red tests for the review of the hand-off without a pod" has the tests without the code.

| Finding | Test | Red |
|---|---|---|
| F1: `flow_hand_off::a_session_that_a_person_starts_during_the_last_read_keeps_its_pod` waited a fixed time after the read | itself; it waits for the row to be `Kept` now | a flaky test, the code is as before: 7 of 12 failed with 4 copies at once in the review, 28 of 28 passed since, 4 copies at once |
| F2: the pod of a worker that was not parked, whose session is down | core `worker_place::a_pod_comes_back_for_a_hand_off_without_a_slot_and_without_its_session`, with `at_rest` false | `(Resuming, Some(100000))` instead of `(Present, None)` |
| F3: a refused restart makes the session a person's | `flow_hand_off::a_refused_restart_makes_a_session_without_a_pod_nobodys` | `left: Some(1700000030)`, `right: None` for `person_since` |
| F4: a person started the session anew, or ended it, since the look began | none: nothing in a test can come between the read and the write of one look | |

- The first form of F3 asked whether the daemon is listed as online. It was still red: the link is listed for a while after its pod went. A pod that is away is not asked for that now.

### M4, the kind jobs of PR 3188

Test first: the commit "red tests for a hand-off held by a message from before it" has the two tests without the code.

| Finding | Test | Red |
|---|---|---|
| W2: an event that was unread before the prompt held the hand-off of a silent worker, and its pod, for 30 minutes a try | `board_sessions::hand_off::only_what_came_after_the_prompt_keeps_an_ended_turn_open` | `one prompt: []` |
| The same with a pod that came back | `flow_hand_off::a_silent_worker_that_got_its_pod_back_does_not_hold_it` | `it is asked for its hand-off: nothing within 20s` |

- W2 and K3 (`board::an_approved_item_merges_once_…`) of before this feature expected that no worker runs once its task is merged. Its hand-off comes first now (FR-028, FR-030). The CLI of the cluster is signed out and reports nothing, so
  the tests report as that worker, and expect after it what they expected before, in the same 60 s. `board::failed_checks_resume_…` failed for the worker that K3 had left.
- F1 counted one comment on the issue. The orchestrator posts the plan there too (#2814 FR-022), so there are two: the test tells them apart by the mark of the plan and checks both.
- Not run here: there is no cluster. The two orchestrator tests are green, and the kind cases compile.
