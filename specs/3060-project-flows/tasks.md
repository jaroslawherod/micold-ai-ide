# Tasks: Other projects can use the flow

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (constitution I). In each phase the test tasks come first and must fail before the code.

**Phases are the plan's milestones**, in the order of work. A story that spans several of them keeps its label.
Paths: `core/` = `crates/micold-core/src/`, `daemon/` = `crates/micold-daemon/src/`, `orch/` =
`crates/micold-orchestrator/src/`, `orch-tests/` = `crates/micold-orchestrator/tests/orchestrator/` (each new
file there is listed in its `main.rs`).

## Phase 1: Setup and proof (M1a)

**Goal**: both images hold a first plugin of the framework, and the real `claude` in them is proved to load it
with a worker's launch arguments. **If the proof fails, stop and return to the plan.**

- [X] T001 Write `scripts/tests/flow-plugin-smoke.test.sh`: the script's own cases without a container (usage, a missing image, a recorded request with and without the expected text, model, effort, tools and skill)
- [X] T002 [P] Write `scripts/tests/flow.test.sh`: runs `python3 -m unittest discover -s flow/tests -t flow`; and `flow/tests/test_plugin.py`, a first real test (Python 3.12 and later fail a run with none): the version in `flow/.claude-plugin/plugin.json` equals `version` of `[workspace.package]` in `Cargo.toml`
- [X] T003 Create the first plugin: `flow/.claude-plugin/plugin.json` (name `micold-flow`, the application's version), `flow/skills/run-flow/SKILL.md`, `flow/micold_flow/__init__.py`, `flow/tests/__init__.py`
- [X] T004 [P] Write the recording model server `crates/micold-e2e/src/bin/micold-fake-model.rs` (std and `serde_json` only, as `micold-fake-github.rs`; answers the Anthropic messages API by a script and records each request) with its `[[bin]]` in `crates/micold-e2e/Cargo.toml`
- [X] T005 Write `scripts/checks/flow-plugin-smoke.sh <image>` (quickstart.md B1, research.md R2 and R13): fresh and resumed session with `--plugin-dir` on `/opt/micold-flow/seed/cache/micold/micold-flow/<version>` and on a frozen folder, `--agents`, `--mcp-config`, `--settings`; expects the plugin's skill in the first session, the agent's frozen text, model, effort and tools against a branch agent of the same name, a 3 minute command that ends by itself although the branch's `.claude/settings.json` lowers `BASH_MAX_TIMEOUT_MS`, the control run without `--agents` with the branch's text; starts the orchestrator binary of an orchestrator-built image and `python3 -I` in it
- [X] T006 Put the framework into the seed layout in `packaging/orchestrator/Dockerfile` (stage `daemon` and the last stage; root-owned, read-only, `CLAUDE_CODE_PLUGIN_SEED_DIR=/opt/micold-flow/seed`) and move the last stage to `gcr.io/distroless/python3-debian12:nonroot`, pinned by digest
- [X] T007 [P] Put the same seed layout into `packaging/sandbox/Containerfile` (copies `flow/` from its build context)
- [X] T008 [P] Copy `flow/` into the context of `packaging/sandbox` in job `image` of `.github/workflows/release.yml`, and in the local build commands of `packaging/sandbox/README.md`; ignore the copied folder in `.gitignore`
- [X] T009 Add `micold-fake-model` to `compile` in `scripts/e2e/e2e-images.sh` (into `e2e-bin/plain/`), with its case in `scripts/tests/e2e-images.test.sh`
- [X] T010 In `.github/workflows/ci.yml`: job `e2e-images` runs the smoke script on the orchestrator's daemon image it built, then copies `flow/` and `e2e-bin/plain/micold-daemon` into `packaging/sandbox`, builds that image and runs the script on it; job `kube-chart` does the same (building the daemon target and `micold-fake-model` itself) when `run_e2e` is not `true`
- [X] T011 [P] Declare `flow/`: in `.gitattributes` (`flow/**` `micold-kube`, `micold-packaging`, `micold-rust`; `specs/**/*.png export-ignore`), `scripts/ci/ci-e2e-map.txt` (`flow/*` to `core`), `scripts/ci/ci-plan.sh` (`flow/*` selects `flow.test.sh`, `flow-plugin-smoke.test.sh`, `micold-core`, `micold-orchestrator`), with the cases in their `scripts/tests/` suites
- [X] T012 [P] Add "the flow framework in `flow/`" to Principle IX's top-level list in `.specify/memory/constitution.md` (version 4.5.0, MINOR) and prepend the sync report with the rationale (plan.md, *An amendment*) to `.specify/memory/constitution-history.md`

## Phase 2: User Story 5, the commands (P2, M1b)

**Goal**: a developer checks, shows and copies a project's flow without Micold; the light preset exists.
**Independent test**: quickstart.md A3, A4 on a checkout, with `PYTHONPATH=flow python3 -m micold_flow` in place of the file (it is built in M1d).

- [X] T013 [P] [US5] Write failing tests for reading files and lines in `flow/tests/test_files.py` and `test_lines.py`: the form of contracts/flow-files.md, line of a value, of an inline key, of a syntax error; links, `..`, absolute paths
- [X] T014 [P] [US5] Write one failing test for each row of contracts/flow-files.md, *Mistakes*, with its files under `flow/tests/mistakes/<row>/`, both argument limits (96 KiB prompt, 120 KiB agents), the file limits (256 KiB, 200 files, 1 MiB, the last measured on the bundle, also when the files alone pass) and `minutes` 1, 120, 0, 121, and 30, 31 on a step of `hand-off`; several mistakes are all reported
- [X] T015 [P] [US5] Write failing tests for combining in `flow/tests/test_combine.py`: layer order before and after, replace, skip with before and after kept, the harness defaults, both forms of `worker.md`, placeholders, `.mcp.json` servers renamed `flow_<name>`, `--variables`, the bundle and `agents` of contracts/bundle.md byte for byte
- [X] T016 [P] [US5] Write failing tests for the commands in `flow/tests/test_cli.py` (contracts/commands.md): exit codes 0, 1, 2; output of `check`, the warnings and `not verified` lines; `show` and `show --json`; `copy`, `copy --as`, a second `copy` writes nothing; no network use
- [X] T017 [US5] Implement `flow/micold_flow/files.py` and `lines.py` (standard library only, `tomllib`)
- [X] T018 [US5] Write the preset: a step folder for each default action of spec.md FR-011 under `flow/steps/<name>/` and `flow/presets/light.toml`, assuming only Git, GitHub and Claude Code (FR-012); without an issue `ready` reads the brief and asks only that it says what is to be done, with a test that `check` passes over it
- [X] T019 [US5] Implement `flow/micold_flow/combine.py` (rules, mistakes, limits, the bundle) and `text.py` (one function for the text of a mistake)
- [X] T020 [US5] Implement `flow/micold_flow/cli.py` with `flow/micold_flow/__main__.py`: `check`, `show`, `copy`, `combine --json`
- [X] T021 [US5] Write `docs/user-guide/project-flows.md` (the actions, the files with an example, the mistakes, the three commands, name variables and never put secrets in a step) and add it to `docs/SUMMARY.md`

## Phase 3: User Stories 1 and 2, the runner (P1, M1c)

**Goal**: a script drives a combined flow to its end in a git repository.
**Independent test**: `flow.test.sh` runs the preset and a project's flow through the runner.

- [X] T022 [P] [US2] Write failing tests in `flow/tests/runner/test_next.py` with a real git repository: order, conditions on paths (merge base plus uncommitted, each worktree), labels in any case, flow, a replacing step that does not match, `fast_path`, no context gives `stop`, the digest check, the journal
- [X] T023 [P] [US2] Write failing tests in `flow/tests/runner/test_attempts.py`: exit 1, 2 and others, `begin`/`verdict` with a changed worktree or commit, the third failure, `open-pr` sends back to `check` for a new head, `returned red|changes|conflict`, the time limit of a step that is no command, `report`
- [X] T024 [P] [US2] Write failing tests in `flow/tests/runner/test_long_commands.py` (contracts/runner.md, *Long commands*): the variables of a command step (flow-files.md), the printed `timeout` (`minutes` 11 gives 690000), the group ended at the limit, `cut off: run it again`, a new `MICOLD_FLOW_LAUNCH`
- [X] T025 [P] [US1] Write a failing end-to-end test `flow/tests/runner/test_end_to_end.py`: in a real git repository the preset, and a project's flow with a command, a review and a step after it, go through `combine` and then the CLI's `next`, `run`, `begin`, `verdict` and `done` to `action done` of the last action, in the order `show` prints (`flow.test.sh` runs it)
- [X] T026 [US2] Implement `flow/micold_flow/runner.py`: `next`, `run`, `begin`, `verdict`, `done`, `failed`, `flow`, `returned`, `report`, and add the calls to `cli.py`
- [X] T027 [US1] Write the worker's rule and calls in `flow/skills/run-flow/SKILL.md`
- [X] T028 [US1] Write the examples of format 1 under `flow/tests/bundles/1/` (bundle, context, a journal in progress) and a test that reads every number from 1 to the current one and goes on to the end; never change them afterwards
- [X] T029 [US2] Extend `docs/user-guide/project-flows.md`: order, the four kinds and when each passes, conditions, three attempts, long commands, and that a command which calls the project's code follows the branch

## Phase 4: User Story 5, release and CI (P2, M1d)

**Goal**: another project checks its files with the released file or the action.
**Independent test**: quickstart.md A2.

- [X] T030 [US5] Extend `scripts/tests/flow.test.sh`: `pack.sh` gives the same bytes twice, the single file checks a bare checkout, the steps of `flow/action.yml` pass on a correct project and fail on a wrong one, `python3` older than 3.11 ends with 2
- [X] T031 [P] [US5] Extend `crates/micold-core/tests/release_publishes_complete_sets.rs`: job `flow-file` uploads and is in `needs` of `publish`; `release-please-config.json` names `flow/.claude-plugin/plugin.json`
- [X] T032 [US5] Write `scripts/flow/pack.sh <dir>` (`micold-flow.pyz` with the steps, presets and `LICENSE`, reproducible)
- [X] T033 [P] [US5] Write `flow/action.yml` (composite, input `root`, contracts/commands.md)
- [X] T034 [US5] Add job `flow-file` to `.github/workflows/release.yml` and the `extra-files` entry (`$.version`) to `release-please-config.json`
- [X] T035 [US5] Measure the size of GitHub's archive of the pushed branch with the `export-ignore` line, note it in `research.md` R3, and add the download and CI example to `docs/user-guide/project-flows.md` (the action if the archive is small, else the file)

## Phase 5: User Stories 4 and 7, the start (P2, M2a)

**Goal**: the orchestrator reads the flow at a start, refuses a mistake with file and line, and stores the result.
Merged only together with Phases 6 to 9.

- [x] T036 [P] [US4] Write failing unit tests for the types of data-model.md in `crates/micold-core/tests/task_flow.rs` (listed in `tests/main.rs`): `TaskFlow` and `TaskContext` read `flow/tests/bundles/<n>/`, `FlowRefusal` (variants `mistakes`, `unreadable` with its six reasons, and `not_ready`)
- [x] T037 [P] [US4] Write failing tests in `orch-tests/flow_start.rs` against the fake GitHub (extend `crates/micold-e2e/src/trackers/fake_github.rs` with branch, commit, trees, blobs and labels): all files from one commit; each mistake gives the check command's text; unreadable default branch, link, labels unread, harness not on GitHub; a flow at both argument limits is accepted and stored unchanged (its launch is T052's); refusal goes with the next start that succeeds
- [x] T038 [US4] Write failing tests in `orch-tests/flow_start.rs` for the store: the row and claim in one transaction on both ways through `admit`, the board moved between judge and claim, a new start replaces the row, migrations on SQLite and PostgreSQL (`store_migrations.rs`), no command of the project runs, at most 5 s added
- [x] T039 [US7] Write failing tests in `orch-tests/flow_start.rs`: only the harness repository's files apply; flow files elsewhere give the preset; another harness choice applies to the next start
- [x] T039a [US4] Write failing tests in `orch-tests/flow_start.rs`: a refused auto-start and **First** are not tried again and tell the coordinator once for each reason; other tasks start
- [x] T040 [US4] Add `TaskFlow`, `TaskContext` in `core/coordination/task_flow.rs`, `FlowRefusal` in `core/platform/client_api/`, and regenerate the client types (`scripts/dev/api-types.sh`)
- [x] T041 [US4] Add `crates/micold-orchestrator/migrations/{sqlite,postgres}/0047_task_flows.sql` (`task_flows`, `queue_tasks.flow_refusal`, `task_hand_offs`, `units.person_since`, as data-model.md) and `orch/coordination/task_flows_store.rs`
- [x] T042 [US4] Implement `orch/coordination/flow_source.rs` (research.md R4: one commit, trees and blobs, at most 8 at once, 10 s, links passed on as links)
- [x] T043 [US4] Implement `orch/coordination/flow_program.rs` (`python3 -I`, empty environment, temporary directory, 3 s, 256 MiB; any other outcome is `check_failed`), with the framework's path from the image and the checkout's `flow/` in tests
- [x] T044 [US4] Extend the judge of `orch/coordination/operations/start_task.rs` and `claim` (research.md R5), and make `reads_fast_path` in `orch/coordination/queue.rs` the one read of the labels
- [x] T045 [US4] Answer refusals as `flow_mistakes` and `flow_unreadable` (contracts/runtime.md), keep `flow_refusal`, and give `orch/coordination/operations/auto_start.rs` the new reason, told once, and hold the task there and for **First** (FR-013's rule; the tests are T039a)

## Phase 6: User Story 4, the card (P2, M2b)

**Goal**: the card in To do shows every mistake.

- [x] T046 [US4] Plan the card with the `ui-design` skill and put annotated screenshots (wide and 390 px, light and dark) of `apps/client/src/features/coordination/StartRefusal.tsx` in the milestone's notes (plan.md, design 5)
- [x] T047 [P] [US4] Write failing tests `apps/client/e2e/flow-refusal.spec.ts` (Chromium, Firefox, WebKit, 390 px): three titles, every mistake with `file:line`, long paths wrap, the reason leaves after a good start; and one case "real orchestrator" for a refused start, added to `apps/client/playwright.real.config.ts` and started by the Rust test `orch-tests/flow_refusal_e2e.rs` (listed in `main.rs`), as `worker_tuning_e2e.rs` does
- [x] T048 [P] [US4] Write failing tests in `orch-tests/flow_start.rs`: `flow_refusal` reaches the client with every mistake, `unreadable` with its reason, and leaves with the next start that succeeds. The field is there since M2a (drift-M2a.md): see them red with the line `flow_refusal:` of `task_row` in `orch/coordination/queue.rs` set to `None`
- [x] T049 [US4] Send `flow_refusal` to the client in `orch/coordination/web.rs` and `core/platform/client_api/` (built in M2a as `TaskRow.flow_refusal`, filled by `task_row` in `orch/coordination/queue.rs`: drift-M2a.md)
- [x] T050 [US4] Extend `StartRefusal.tsx` (rules of plan.md, design 5; `AppText`, `AppIcon`, `TextLink`, `DocsLink`, no new primitive) and `BoardItem.tsx` if needed; run `ui-review`
- [x] T051 [US4] Describe the refusal on the card, the unreadable cases and projects not on GitHub in `docs/user-guide/project-flows.md` and `coordinators.md`

## Phase 7: User Stories 3 and 7, the worker's launch (P1, M3a)

**Goal**: a worker is started with the stored flow; its branch changes nothing in the run.

- [x] T052 [P] [US3] Write failing unit tests for the arguments, environment and shell limit of contracts/runtime.md in `crates/micold-daemon/src/coordination/task_flows.rs` or its test file: limit for no command step, 5 and 45 minutes; the daemon's own version in the seed path; a newer format refused with both versions; every earlier format read; the launch test of contracts/runtime.md: a real process started with a flow exactly at both argument limits, full of quotes, line ends and non-ASCII characters, finds both texts unchanged (one byte more is T014's)
- [x] T053 [P] [US3] Write failing tests in `orch-tests/flow_worker.rs` on the `Stand` of `worker_pods.rs`, with a scripted worker in place of `claude` that reads its launch arguments and calls the real runner: branch edit of flow, step, script and skill; merged change while running; resume, new pod, orchestrator restart; `PutTaskFlow` sent again for an unknown digest; a step with `labels` runs for a labelled issue only, the variables a command sees, the stored context after the issue's labels changed; an old daemon that does not know the message fails the start naming the release it needs, and no worker starts; another harness repository chosen while a task runs leaves its digest and steps unchanged
- [x] T054 [US3] Add `PutTaskFlow`, `TaskFlowStored` and the digest in the session start to `core/platform/protocol/messages.rs`, with the protocol's contract test
- [x] T055 [US3] Add the trait `TaskFlows` in `daemon/platform/task_flows.rs` and implement it in `daemon/coordination/task_flows.rs`: frozen read-only folder under `<data_dir>/task-flows/<task>/<digest>/`, context and journal files, path check, removed with the workspace; hand it over in `daemon/platform/runtime.rs` (no new line in `platform-imports.baseline`)
- [x] T056 [US3] Make `role_prompt_launch_for` in `daemon/platform/state.rs` ask the trait (arguments of contracts/runtime.md on each launch, `LaunchSpec` with the digest, `env` in the `--settings` file) and read no file of the worktree for a task with a flow
- [x] T057 [US3] Send the flow from the orchestrator before the session starts and on a daemon's report without the digest (`orch/coordination/worker_pods.rs`, `task_flows_store.rs`); a daemon that does not know the message fails the start with the release it needs
- [x] T058 [US3] Say in `docs/user-guide/project-flows.md` what a branch can and cannot change (`CLAUDE.md`, `.claude/settings.json`, code a command calls)

## Phase 8: User Stories 1 and 2, the worker's words (P1, M3b)

**Goal**: instructions and first message carry the combined flow; an issue that is not ready goes back to To do.

- [x] T059 [P] [US1] Write failing tests in `crates/micold-core/tests/role_prompt_contract.rs`: the new `worker.md`, `worker_before_flows.md`, the repository's `.micold/prompts/worker.md` name real tools only; each action once; 16 KiB limit for the runtime's text with placeholders filled
- [x] T060 [P] [US1] Write failing tests in `orch-tests/flow_worker.rs`: addition and replacing `worker.md` (FR-017), several repositories, `report_not_ready` (a task without an issue passes `ready` on a brief that says what is to be done; To do, unit closed, no attempt counted, held from auto-start and **First**, `wrong_phase`, `on_hold`, next task starts), the card shows `not_ready`
- [x] T061 [US1] Rewrite `crates/micold-core/prompts/worker.md` (research.md R11; its *Handoff* section stays until M4; it gives the full path of `bin/micold-flow`, and says that the plan is handed in when `next` answers `wait: hand in the plan`, D35), keep today's text as `worker_before_flows.md` for a task without a stored flow, adapt `core/coordination/role_prompt.rs` and `first_prompt` in `orch/coordination/operations/start_task.rs`
- [x] T062 [US1] Until M4a, have `flow/micold_flow/combine.py` leave `hand-off` out of the index and report an entry on it as the mistake `hand-off cannot be changed yet`, so no action is described twice and none is accepted and not run (tests in `flow/tests/test_combine.py` first; say it in `docs/user-guide/project-flows.md`)
- [x] T063 [US1] Add `MoveCause::NotReady` in `core/coordination/board.rs`, the use case `orch/coordination/operations/report_not_ready.rs`, and the tool `report_not_ready` (the catalog in `core/platform/mcp/tools.rs`, and `daemon/platform/mcp/tools.rs`)
- [x] T064 [US1] Add `.micold/prompts/worker.md`: the replace marker and today's worker text (FR-019)
- [x] T065 [US1] Update `docs/development/role-prompts.md`, `docs/user-guide/coordinators.md` and `project-flows.md` (both forms of `worker.md`, not ready, the light preset)

## Phase 9: User Stories 1, 2, 3 and 7, end to end (P1, M3c)

**Goal**: the three cases of the issue are proved over real sockets and on kind.

- [x] T066 [P] [US1] Add to `orch-tests/flow_worker.rs`: a non-Rust project without files from issue to merged pull request, the actions in the order `show` prints, the empty check named in the report, a failing review and a fresh one, `on-red`, `on-changes`, `on-conflict`
- [x] T067 [US2] Add to `orch-tests/flow_worker.rs`: the project of story 2 (own review with model, effort, tools, instructions; command replacing `check`; step after `review`), order and agent equal to the files, exit 1 then 0, exit 2 asks the coordinator
- [x] T068 [US1] Extend the kind suite `crates/micold-e2e/tests/workers/` and `scripts/e2e/e2e-kind-workers.sh` with `micold-fake-model` as model server: the non-Rust project with its flow goes from issue to merged pull request through a real pod, the branch edit changes nothing, and the project without files gets the preset
- [x] T069 [US2] Complete `docs/user-guide/project-flows.md` with the walk through a project's own flow

## Phase 10: User Story 6, the hand-off (P2, M4a)

**Goal**: after the merge the worker checks the acceptance lines and closes the issue.

- [ ] T070 [P] [US6] Write failing unit tests in `crates/micold-core/tests/hand_off.rs` (listed in `tests/main.rs`) for each row of data-model.md, *Transitions*: failed start once and twice, the 30 minute limit of `due`, waiting for room not counted, `tries`
- [ ] T071 [P] [US6] Write failing tests in `orch-tests/flow_hand_off.rs`: merge by the runtime and on GitHub, no pull request (`DoneWithoutPr`), several pull requests once, Done takes no place, CLI that never starts, give-up tells once, open issue tells, replaced `hand-off`, rejected, cancelled and failed get none, a task without a stored flow as today; a replacing `.micold/prompts/worker.md` still gets the preset's hand-off (US2 scenario 11); a merged pull request that changes the flow files gets the stored hand-off (US3 scenario 4)
- [ ] T072 [US6] Implement `core/coordination/hand_off.rs` (`step(state, observation)`) and `orch/coordination/hand_offs_store.rs`
- [ ] T073 [US6] Add the use case `orch/coordination/operations/report_hand_off.rs` and the tool `report_hand_off` (the catalog in `core/platform/mcp/tools.rs`, and `daemon/platform/mcp/tools.rs`); the runtime reads the issue after the report
- [ ] T074 [US6] Drive it in `orch/coordination/board_sessions.rs` (resume or new session, type the hand-off prompt, the hand-off's index with a replacing `worker.md`), and leave a unit with an open hand-off in `merge_gate.rs` `clear_away`, `unclosed` and `worker_pods.rs`
- [ ] T075 [US6] Remove the *Handoff* section from `crates/micold-core/prompts/worker.md` and `.micold/prompts/worker.md`, and the temporary rule of `combine.py` for `hand-off` (T062), with its tests and guide text
- [ ] T076 [US6] Extend the kind suite `crates/micold-e2e/tests/workers/`: the issue is closed with a line for each acceptance line and the pod goes
- [ ] T077 [US6] Describe the hand-off and the events `issue_left_open`, `hand_off_given_up` in `docs/user-guide/coordinators.md` and `project-flows.md`

## Phase 11: User Story 6, after the hand-off (P2, M4b)

**Goal**: a late message is refused with a reason; a session a person started keeps running (#2947).

- [ ] T078 [P] [US6] Write failing unit tests for `hand_off::message_to_finished` in `crates/micold-core/tests/hand_off.rs`
- [ ] T079 [P] [US6] Write failing tests in `orch-tests/flow_hand_off.rs`: delivered while the hand-off is open; `task_finished` from `send_session_input`, `answer_question` and each other path that stores a message, nothing stored; a hand-started session keeps running and is not parked; a kept pod stays until the person ends the session, then goes once saved
- [ ] T080 [US6] Implement `message_to_finished` and ask it in `orch/coordination/operations/send_session_input.rs`, `answer_question.rs` and every other path that stores a message for a worker (find them with `findReferences` on the message store)
- [ ] T081 [US6] Set and clear `units.person_since` at the web entry point that starts and stops a session (`orch/coordination/web.rs`, `units_store.rs`), and let `worker_pods.rs` leave such a unit alone
- [ ] T082 [US6] Say in `docs/user-guide/coordinators.md` when a message is refused and when the pod of a finished task is removed

## Dependencies and order

- Phases run in number order. M1a's proof gates everything after it.
- Phase 2 needs Phase 1; Phase 3 needs Phase 2 (the bundle); Phase 4 needs Phase 2.
- Phases 5 to 9 need PR 1's framework; 6 needs 5; 7 needs 5; 8 needs 7; 9 needs 8.
- Phases 10 and 11 need Phase 8; 11 needs 10.
- The user-story priorities do not set the order: P1 stories need the commands, the check and the start first.

## Parallel work

`[P]` tasks touch disjoint files and may be done together inside their phase: T013 to T016, T022 to T025,
T036 and T037, T047 and T048, T052 and T053, T059 and T060, T070 and T071, T078 and T079. T038 and T039 write the
file of T037 (`flow_start.rs`), and T067 the file of T066 (`flow_worker.rs`), so each follows the one before it.

## Implementation strategy

PR 1 first: it gives every project the commands and proves the loading. PR 2 turns flows on (the MVP of the
issue: stories 1 to 4, 5 and 7). PR 3 changes how a task ends.

## Milestones

Eleven milestones in **three pull requests**, all in this repository (plan.md, *Milestones and pull requests*).
A departure from one milestone, one pull request: the milestones of a pull request run one after the other on
its branch, each in a fresh unit with its own reviews, and name the same `pr` in the ledger. The rules of what
reaches `main` (something observable, P1 in the first behaviour merge) hold for each pull request; a milestone
inside one need not stand alone. The design ships in PR 1.

### M1a — Proof and images

- **Tasks**: T001–T012
- **Deliverable**: both images hold the framework's plugin, and CI proves the real `claude` loads it with a worker's launch arguments.
- **Satisfies**: FR-027
- **Verify**: the steps running `scripts/checks/flow-plugin-smoke.sh` in CI are green (PR 1 opened as a draft with the label `full-ci`); `bash scripts/tests/flow-plugin-smoke.test.sh`. On failure, stop and return to the plan.
- **Depends on**: —
- **Tier**: full

### M1b — The commands (US5)

- **Tasks**: T013–T021
- **Deliverable**: a developer checks, shows and copies a project's flow in a plain checkout.
- **Satisfies**: US5 scenarios 1, 3–5; FR-001, FR-002, FR-004, FR-005, FR-011, FR-012, FR-020, FR-021, FR-024, FR-025, FR-026
- **Verify**: quickstart.md A1, and A3, A4 with `python3 -m micold_flow`
- **Depends on**: M1a
- **Tier**: full

### M1c — The runner (US1, US2)

- **Tasks**: T022–T029
- **Deliverable**: a script drives the preset and a project's flow to their end in a git repository.
- **Satisfies**: FR-003, FR-006, FR-007, FR-008, FR-009
- **Verify**: `bash scripts/tests/flow.test.sh`
- **Depends on**: M1b
- **Tier**: full

### M1d — Release and CI (US5)

- **Tasks**: T030–T035
- **Deliverable**: the packed file and the action check a foreign checkout.
- **Satisfies**: US5 scenario 2; FR-024, FR-027
- **Verify**: quickstart.md A2
- **Depends on**: M1b, M1c
- **Tier**: full

### M2a — The start (US4, US7)

- **Tasks**: T036–T045, T039a
- **Deliverable**: a start with a mistake on the default branch is refused with file and line, and no worker starts.
- **Satisfies**: US4 scenarios 1–6; US7 scenarios 1–3; FR-010, FR-014, FR-015, FR-020, FR-021, FR-022, FR-023; SC-008
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_start`
- **Depends on**: M1d
- **Tier**: full

### M2b — The card (US4)

- **Tasks**: T046–T051
- **Deliverable**: the card in To do shows every mistake in three browsers.
- **Satisfies**: US4 scenarios 1, 4; FR-022
- **Verify**: quickstart.md A6
- **Depends on**: M2a
- **Tier**: full

### M3a — The worker's launch (US3, US7)

- **Tasks**: T052–T058
- **Deliverable**: an edit on the worker's branch changes nothing in its run.
- **Satisfies**: US3 scenarios 1–3, and 4 before the merge (its hand-off is M4a's); US7 scenario 3; FR-015, FR-016
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_worker`
- **Depends on**: M2b
- **Tier**: full

### M3b — The worker's words (US1, US2)

- **Tasks**: T059–T065
- **Deliverable**: an issue that is not ready is back in To do with what is missing.
- **Satisfies**: US1 scenarios 2, 3, 6; US2 scenarios 10, 12, and 11 before the merge (its hand-off is M4a's); US7 scenario 4; FR-013, FR-017, FR-018, FR-019
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_worker`; `cargo test -p micold-core role_prompt_contract`
- **Depends on**: M3a
- **Tier**: full

### M3c — End to end (US1 to US3, US7)

- **Tasks**: T066–T069
- **Deliverable**: the non-Rust project, the branch edit and the project without files pass over real sockets and on kind.
- **Satisfies**: US1 scenarios 1, 4, 5; US2 scenarios 1–9; SC-001, SC-002, SC-003; FR-036
- **Verify**: quickstart.md A5, B2
- **Depends on**: M3b
- **Tier**: full

### M4a — The hand-off (US6)

- **Tasks**: T070–T077
- **Deliverable**: after the merge the worker comments each acceptance line and closes the issue.
- **Satisfies**: US6 scenarios 1–5, 10, 11; US2 scenario 11 and US3 scenario 4, their hand-off; FR-028, FR-029, FR-030, FR-031, FR-032; SC-006
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_hand_off`; quickstart.md B2
- **Depends on**: M3c
- **Tier**: full

### M4b — After the hand-off (US6)

- **Tasks**: T078–T082
- **Deliverable**: a message to a finished worker is refused with a reason, and a hand-started session keeps running.
- **Satisfies**: US6 scenarios 6–9; FR-033, FR-034, FR-035, FR-036, FR-037; SC-007
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_hand_off`; quickstart.md C4, C5
- **Depends on**: M4a
- **Tier**: full
