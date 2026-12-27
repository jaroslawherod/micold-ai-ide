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
