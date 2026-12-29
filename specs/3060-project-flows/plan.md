# Implementation Plan: Other projects can use the flow

**Branch**: `claude/project-thread-ktcp82` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/3060-project-flows/spec.md`; ledger `autopilot.yml`

> **Answered by the owner on 2026-12-27.** FR-027: the framework lives in this repository, in `flow/`; there is no
> `micold-flow` repository ([research.md](research.md) R3). FR-034: a message after the hand-off is refused with a
> reason. `micold-flow` below is the name of the program and its plugin.

## Summary

A project may hold a flow file and step folders in its harness repository. At the start of a task the
orchestrator reads them from one commit of the default branch, lets the framework's program `micold-flow` check
and combine them with the light preset, and refuses the start with every mistake, or stores the result with the
task. The daemon writes the stored flow to a folder outside the worktree and starts Claude Code with arguments
that win over anything on the branch. In the worker a small runner says which step is next. After the merge the
worker gets one more turn, and its unit closes when that ended.

The framework is one Python program with TOML files and no packages, in the folder `flow/` of this repository. Both
images are built with it from the same commit, and each release of the application carries it as one file for other
projects. The parts that hold Micold's state are Rust.

## Technical Context

**Language/Version**: Rust 1.97 (edition 2021); TypeScript with React Native; Python 3.11 or later, standard
library only, for the framework (images: 3.11 and 3.13)

**Primary Dependencies**: no new crate, npm package or Python package. Used: `serde_json`, `sha2`, `sqlx`, `tokio`; Claude Code 2.1.358, as pinned in both images

**Storage**: the orchestrator's database (SQLite or PostgreSQL), migration `0047_task_flows.sql`; a frozen copy on
the daemon's volume ([data-model.md](data-model.md))

**Testing**: `cargo test`, the orchestrator suite over real sockets, Playwright on three engines, `unittest` for
the framework, shell suites in `scripts/tests/`, the kind suite `workers`

**Target Platform**: Kubernetes pods on Linux; the commands on a developer's Linux or macOS machine and in CI

**Project Type**: web service with daemons and a web client, plus a command line program

**Performance Goals**: reading and checking adds at most 5 s to a start (SC-008)

**Constraints**: one argument of a process holds at most 128 KiB, checked before a start (flow-files.md, *Limits*); the stored flow at most 1 MiB; the orchestrator
runs no command of a project

**Scale/Scope**: 37 requirements, 7 stories; 13 actions, 4 kinds, 3 layers; eleven milestones in three pull requests

## Constitution Check

*Checked before research and again after design: same result.*

| Principle | Result | How |
|---|---|---|
| I. Test-First | PASS | Each milestone starts with failing tests and ships end-to-end tests over real sockets. The real `claude` runs in the image check and on kind, so the stand-in hides nothing (R12) |
| II. Multi-Session | PASS | The stored flow belongs to one start of one task; the frozen folder and journal are per task and digest |
| III. Worktree | PASS | Nothing is written into a worktree; the runner only reads it. Worktrees are still made and removed by the application |
| IV. Kubernetes, user-owned data | PASS | No new service. The flow is in the install's database. Reading uses the project's own GitHub token; the framework is in the image and makes no network call |
| V. TypeScript client, Rust core | **EXCEPTION** | The program for the file format is Python: *Complexity Tracking*. State, start, link, launch and hand-off are Rust; the client's types are generated |
| VI. Linux daemons, web client | PASS | The card is tested on Chromium, Firefox and WebKit, at 390 px too |
| VII. Documentation | PASS | `docs/user-guide/project-flows.md` (with its `docs/SUMMARY.md` entry) grows in each milestone; `coordinators.md` changes with the hand-off |
| VIII. Shared components | PASS | `StartRefusal.tsx` is extended with `AppText`, `AppIcon`, `TextLink`, `DocsLink`; no new primitive |
| IX. Domain layout | PASS | New operations are use cases in `coordination/operations/`; the hand-off is a step function in `micold-core`; the framework is an ecosystem of its own (Python) with that ecosystem's layout, in the top-level folder `flow/`. The principle lists the top level, so PR 1 adds `flow/` to that list (*An amendment*, below); `platform` gets no new import of a domain: the daemon's flow comes through a trait that `runtime.rs` fills, wire types stand in `platform` (`check-platform-imports.py`, baseline unchanged) |

## Design

### 1. The framework (FR-001 to FR-012, FR-024 to FR-027)

`micold-flow` reads the files, reports mistakes with file and line, and combines three layers. The light preset is
made of step folders in the form a project uses. Contracts: [flow-files.md](contracts/flow-files.md),
[commands.md](contracts/commands.md), [bundle.md](contracts/bundle.md), [runner.md](contracts/runner.md).
Why Python: R1. Where it lives, and how it is released: R3. In short:

- **One source.** `flow/` is the only copy. Images, tests and the released file are made from it; nothing is
  synchronised and no version is pinned in a file. The commit is the pin.
- **Version.** `flow/.claude-plugin/plugin.json` carries the application's version; release-please raises it with
  `Cargo.toml`. The major version of the file format is a number in the program.
- **Other projects** take `micold-flow.pyz` from a release of the application, or use the action
  `jaroslawherod/micold-ai-ide/flow@<release tag>` ([commands.md](contracts/commands.md)).
- **Releases stay as they are.** No tag or release of its own, and no moving tag, so release-please, the newest
  release and the documentation site see what they see today.

### 2. The start (FR-013 to FR-015, FR-020 to FR-023)

In `operations/start_task.rs` the judge passed to `admit` gets a second part after the access check: read (R4),
check, and answer with the bundle and the task context; `claim` stores both in its transaction, and claims nothing
without them, on both ways through `admit` (R5). The context holds the task's facts for conditions and variables:
issue, labels, bases, fast path ([bundle.md](contracts/bundle.md)). New modules in
`crates/micold-orchestrator/src/coordination/`: `flow_source.rs` (GitHub to files), `flow_program.rs` (runs the
program, bounded), `task_flows_store.rs`. A refusal is kept in `flow_refusal` and is also the coordinator's
answer. `auto_start.rs` already tells once and holds the task after a failed start; it needs only the new
reason. The names of the variables a worker has come from the project's daemon template and the tokens the runtime
hands out; values are never read. `report_not_ready` is a new operation (R7).

### 3. The worker (FR-005 to FR-010, FR-016 to FR-019)

The daemon keeps the flow (`crates/micold-daemon/src/coordination/task_flows.rs`), which also builds the arguments,
the environment and the shell limit of [runtime.md](contracts/runtime.md) at each launch. It implements the trait
`TaskFlows` of `platform/task_flows.rs`; `platform/runtime.rs` hands it over, and `role_prompt_launch_for` in
`platform/state.rs` asks the trait, so no platform file imports the domain. A session of
several repositories needs nothing special, since the text no longer comes from the working directory (story 7).
Prompt texts: R11.

What a branch can still change, and the guide says so: `CLAUDE.md`, `.claude/settings.json`, and the code a command
calls.

### 4. The hand-off (FR-028 to FR-035)

`micold-core/src/coordination/hand_off.rs` decides, `coordination/hand_offs.rs` drives beside `board_sessions.rs`, `merge_gate::clear_away` and the
pod driver wait for it (R8 to R10). The runtime reads the issue after the worker's report.

### 5. The card (FR-013, FR-022, FR-023)

`StartRefusal.tsx`, by the rules of `docs/development/ui-design-rules.md` (result of `ui-design`):

- R-STATE-3 (`#empty-loading-and-error-states`): inline on the card, what failed and the next step. Three titles:
  the flow files have mistakes; they could not be read; the issue is not ready.
- R-COLOR-2, R-COLOR-4 (`#colour-roles`), R-ICON-2 (`#iconography`): `error` only on the title row with the 16 px
  `alert-circle-outline`; the words tell the cases apart.
- R-TYPE-1 to R-TYPE-4 (`#type-scale-and-roles`): title and reasons `caption`, `file:line` in `code`.
- R-SPACE-1 to R-SPACE-3 (`#spacing-scale`), R-CARD-1 (`#cards`): one gap `spacing.xs`, no nested card or banner.
- Every mistake is shown, none cut; a long path wraps at 390 px.
- The file's Paper `Text` moves to `AppText`. An annotated screenshot of the card, wide and 390 px, light and dark,
  goes into the milestone before its code. No deviation.

## Requirements and tests

Layers: **F** the framework's `unittest`; **C** unit test in `micold-core`; **O** orchestrator suite over real
sockets (`crates/micold-orchestrator/tests/orchestrator/flow_*.rs`); **W** Playwright; **I** the image check with
the real `claude`; **K** the kind suite `workers`.

| Requirement | Where | Tests | Milestone |
|---|---|---|---|
| FR-001, 002, 004, 005 | contracts/flow-files.md; design 1 | F; order in O | M1, M3 |
| FR-003, 006, 007, 008, 009 | contracts/runner.md, flow-files.md, bundle.md (*Task context*); R13 | F with a real git repository: conditions on labels from the context, each variable, a command cut off; O: a step with `labels` runs for a labelled issue only, the variables a command sees, the stored context after the labels changed; model, effort, tools and a command over the shell limit in I | M1, M3 |
| FR-010 | no key for it exists; `combine` runs nothing | F: such keys are unknown; O: the orchestrator starts no command of the project | M1, M2 |
| FR-011, 012 | the preset | F: `check` over it; O: project without files; K | M1, M3 |
| FR-013 | R7; `report_not_ready` | C, O (auto-start leaves it, the next task starts), W | M3 |
| FR-014, 015, 023 | R4, R5; design 2 | O against the fake GitHub: one commit, unreadable, link, labels unread, the board moved between judge and claim | M2 |
| FR-016 | R2, R5; design 3 | O: branch edit, merged change, resume, new pod, restart; F and C: every earlier format is read and its journal continued; I | M3 |
| FR-017, 018, 019 | R11 | C: `role_prompt_contract.rs`; O: both forms, several repositories | M2, M3 |
| FR-020, 021, 022 | contracts/flow-files.md, *Mistakes* | F: a file for each row, both argument limits and `minutes` at and over their edge; O: the same rows give the same text, a real start at both limits; W | M1, M2 |
| FR-024, 025, 026 | contracts/commands.md | F; shell suite `flow.test.sh`: the single file in a bare checkout, and the steps of `flow/action.yml` run there with a correct and a wrong project | M1 |
| FR-027 | R3 | `flow.test.sh`: the version equals `Cargo.toml`'s, `pack.sh` gives the same bytes twice; `release_publishes_complete_sets.rs`: the upload holds up publication; I: the plugin in each image equals `flow/` of the commit | M1 |
| FR-028 to 033 | R8; data-model.md, `task_hand_offs` | C: each row of the transitions, among them the failed start (once, twice), the limit of `due`, and that waiting for room does not count; O: merge by the runtime, on GitHub, no pull request, a CLI that never starts, give-up; K | M4 |
| FR-034 | R9 | C, O | M4 |
| FR-035 | R10 | C, O: keeps running, pod kept and then removed | M4 |
| FR-036 | R12 | the O and K tests above | M2 to M4 |
| FR-037 | `docs/user-guide/project-flows.md`, `coordinators.md` | docs build, link check | M1 to M4 |

## Milestones and pull requests

**Three pull requests**, all in this repository. The design ships with the first.

Each milestone is one unit of work for one session of about 150 tool calls (constitution, *Task-size gate*), with
its own tests and reviews.

| Milestone | Delivers | Seen when done | Pull request |
|---|---|---|---|
| **M1a Proof and images** | `flow-plugin-smoke.sh` and `micold-fake-model`; the seed layout with a first plugin in both images; the orchestrator image on the Python base; the CI steps that run the image check on both images; the parts of *Wiring in CI* marked M1a, and the amendment. Proves R2 and R13 with a worker's launch arguments, fresh and resumed. **Stop and return to the plan if it fails** | the image check is green in CI | PR 1 |
| **M1b The commands** (US5) | Files, lines, mistakes, limits, combining, the preset; `check`, `show`, `copy`, `combine` | a developer checks a project's files | PR 1 |
| **M1c The runner** (US1, US2) | `next`, `run` and the other calls, journal, conditions, attempts, long commands, the examples of format 1 | a script drives the preset to its end in a git repository | PR 1 |
| **M1d Release and CI** (US5) | `pack.sh`, `action.yml`, the upload in `release.yml`, the version in `release-please-config.json`, the parts of *Wiring in CI* marked M1d, the CI example in the guide | the packed file and the action check a foreign checkout | PR 1 |
| **M2a The start** (US4, US7 reading) | Reading, labels and bases, checking, the judge before the claim, `task_flows`, refusals as answers | a start with a mistake is refused with file and line | PR 2 |
| **M2b The card** (US4) | `flow_refusal` for the client, `StartRefusal.tsx`, auto-start and **First** tell once | the card shows it, in three browsers | PR 2 |
| **M3a The worker's launch** (US3, US7) | Link, trait, frozen folder, arguments, environment, shell limit | a branch edit changes nothing in the run | PR 2 |
| **M3b The worker's words** (US1, US2) | Prompts, both forms of `worker.md`, `report_not_ready`, this repository's `.micold/prompts/worker.md` | an issue that is not ready is back in To do | PR 2 |
| **M3c End to end** (US1 to US3, US7) | The non-Rust project, the branch edit and the project without files, over real sockets and on kind | these tests are green | PR 2 |
| **M4a The hand-off** (US6) | `hand_off::step`, its table and driver, `report_hand_off`; the *Handoff* section leaves `worker.md` and this repository's copy; the kind row | the worker closes the issue after the merge | PR 3 |
| **M4b After it** (US6) | Messages refused, hand-started sessions kept, pods | a late message is refused with a reason | PR 3 |

`M1` to `M4` elsewhere in this plan mean all milestones of that number.

**Several milestones in one pull request.** The feature flow says one milestone, one pull request
(`flows/feature.md`). This plan departs from it, for two reasons:
- The parts of PR 2 cannot be merged alone. After M2 without M3 a project's correct files would be accepted and then
  not followed; after M3a without M3b a worker would get the flow and instructions that contradict it.
- The owner asks for as few pull requests as possible. Each one is a full CI run, with images and kind for all three.

Fewer than three would not be sensible: PR 1 is useful alone, since a release after it gives every project the
commands, and it proves the loading before 5 milestones are built on it. PR 3 changes how a task ends for every
project and can be merged, and taken back, without the flow.

What the flow protects stays: the milestones of a pull request run one after the other on its branch, each in a fresh
unit that continues from the ledger's `handover`, and each has its commits, its cheap checks and its reviews A and B
before the next begins. In the ledger they name the same `pr`. The last unit of a pull request marks it ready, and its
verdicts must cover the head that is merged.

- Until M4 the *Handoff* section stays where it is, as today. So that PR 2 neither describes finishing twice nor
  accepts steps it does not run, `combine` leaves `hand-off` out of the index until M4a and refuses an entry on it
  (`hand-off cannot be changed yet`).
- What waits for the owner: nothing. The released file and the action's tag exist from the first release of the
  application after PR 1 is merged; the guide names that release as the first with them.
- A cloud thread has no cluster. The kind suite and the image check run in CI.

### Wiring in CI

| Milestone | Where | Change |
|---|---|---|
| M1a | `.gitattributes` | `flow/**` gets `micold-kube`, `micold-packaging` and `micold-rust` (image input, read by tests of `micold-core`); `specs/**/*.png` gets `export-ignore`, which makes the archive the action downloads 23 MB instead of 204 MB |
| M1a | `scripts/ci/ci-e2e-map.txt` | `flow/*` selects `core`: product code selects no shard of the full set on a pull request (#2850), so `workers` runs on main and with `full-ci` |
| M1a | `scripts/ci/ci-plan.sh` | `flow/*` selects the suites `flow.test.sh` and `flow-plugin-smoke.test.sh`, and the crates `micold-core` and `micold-orchestrator` |
| M1a | `scripts/tests/flow.test.sh` | runs the framework's `unittest`, so it runs in CI's shell suites and in `mise run gate` |
| M1a | `scripts/e2e/e2e-images.sh` | `compile` also builds `micold-fake-model` into `e2e-bin/plain/` |
| M1a | `.github/workflows/ci.yml`, job `e2e-images` | runs `flow-plugin-smoke.sh --images`: it checks the orchestrator's image and the daemon image just built, builds the published daemon image from `flow/` and `e2e-bin/plain/micold-daemon`, and checks that too. About 8 minutes, so on a pull request or a push only when `flow/`, `packaging/`, the script, the model server or the workflow changed (output `flow_images`), always on the nightly |
| M1a | `.github/workflows/ci.yml`, job `kube-chart` | when `e2e-images` does not run (`run_e2e` is not `true`), does the same with images and a `micold-fake-model` it builds itself |
| M1a | `release.yml`, job `image`; `packaging/sandbox/README.md` | both copy `flow/` into the context of `packaging/sandbox`, as they do the binary (the README's local build commands) |
| M1d | `release-please-config.json` | an extra file `flow/.claude-plugin/plugin.json`, `$.version`; a commit on `flow/` counts for the application's version and stands in its `CHANGELOG.md` |
| M1d | `release.yml`, new job `flow-file` | checks that the version is the tag's, packs, and runs `gh release upload` on the draft; it is in `needs` of `publish` |

`flow-plugin-smoke.test.sh` covers the script's own cases without a container; only the CI steps above run it
against an image.

### An amendment

Principle IX says what the top level holds. PR 1 (M1a) adds "the flow framework in `flow/`" to that list, as a MINOR
amendment (4.5.0): it materially expands what the principle permits at the top level, as the reports of 1.5.0, 1.7.0
and 4.3.0 rated a narrow, named expansion, and is no wording change. That rationale goes into the sync report in
`constitution-history.md`. An amendment needs approval: the owner gave it for this
folder on 2026-12-27 (ledger, D27). PR 1's description says so in a line of its own.

## Risks

| Risk | Answer |
|---|---|
| A new Claude Code version changes how launch arguments rank | The image check runs on every bump of the pin and has the control run |
| Labels that cannot be read refuse a start that went to Plan before (R4) | Said in `coordinators.md` and in the reason; a later start tries again |
| Existing projects not on GitHub no longer start (R4) | Stated in the guide and in the reason. They could not finish a task with a pull request before |
| Two framework versions: the orchestrator combines, a worker of an older image runs | The bundle names its format. An older daemon refuses it and names both versions; a newer one reads every earlier format of the major, so a replaced pod goes on (bundle.md, *Formats*) |
| A mistake in the framework needs a release of the application to reach other projects | Accepted: an install and the CI of its projects then use the same version, which is what FR-024 asks for |
| A project's CI uses another version than its install | The guide says to use the tag of the install's release. Both read every format of the major; the text of a mistake may differ |
| The changed base image breaks the orchestrator | The image check starts the binary and `python3 -I` in it; the kind suites use it |

## Project Structure

### Documentation (this feature)

```text
specs/3060-project-flows/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, autopilot.yml
└── contracts/  flow-files.md  commands.md  bundle.md  runner.md  runtime.md
```

### Source Code

```text
flow/                                           # new: the framework, its only copy
├── .claude-plugin/plugin.json, skills/run-flow/ # the plugin; plugin.json holds the version
├── bin/micold-flow                             # the program with its full path, for a worker
├── micold_flow/  files.py lines.py combine.py runner.py worktrees.py process.py cli.py text.py
├── steps/<default step>/, presets/light.toml
├── tests/  mistakes/ bundles/<format>/ runner/
└── action.yml                                  # the GitHub action, `check` for any project

packaging/orchestrator/Dockerfile               # Python base, framework in both stages
packaging/sandbox/Containerfile                 # framework (copied into its context by release.yml, as the binary is)
scripts/flow/pack.sh                            # new: flow/ to micold-flow.pyz
scripts/checks/flow-plugin-smoke.sh             # new, with scripts/tests/flow-plugin-smoke.test.sh; new scripts/tests/flow.test.sh
.github/workflows/release.yml, release-please-config.json, .gitattributes, scripts/ci/ci-plan.sh, ci-e2e-map.txt
.specify/memory/constitution.md                 # `flow/` in the list of the top level
crates/micold-core/src/coordination/            # new task_flow.rs, hand_off.rs; board.rs, unit.rs, role_prompt.rs
crates/micold-core/src/platform/                # mcp/tools.rs, protocol/messages.rs, client_api/messages.rs
crates/micold-core/prompts/                     # worker.md, new worker_before_flows.md
crates/micold-daemon/src/                       # new coordination/task_flows.rs, platform/task_flows.rs (the trait);
                                                # platform/state.rs, server.rs, runtime.rs, mcp/tools.rs
crates/micold-orchestrator/migrations/{sqlite,postgres}/0047_task_flows.sql
crates/micold-orchestrator/src/coordination/    # new flow_source.rs, flow_program.rs, task_flows_store.rs, hand_offs_store.rs,
                                                # operations/report_not_ready.rs, operations/report_hand_off.rs;
                                                # start_task.rs, queue.rs, merge_gate.rs, board_sessions.rs, worker_pods.rs
crates/micold-e2e/src/bin/micold-fake-model.rs  # new, for the image check and the kind suite (tests only)
crates/micold-orchestrator/tests/orchestrator/  # new flow_start.rs, flow_worker.rs, flow_hand_off.rs
apps/client/src/features/coordination/StartRefusal.tsx, apps/client/e2e/flow-refusal.spec.ts
docs/user-guide/project-flows.md, coordinators.md, docs/development/role-prompts.md
.micold/prompts/worker.md                       # this repository's own (FR-019)
```

**Structure Decision**: the existing workspace, by domain; the framework is a top-level folder, as `site/` and
`crates/` are, because it is neither Rust, nor a package of the web client, nor the build file of one image.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| Principle V: the rules of the flow files, combining them and the runner are Python, not Rust | The owner decided it. The same program must serve a start, a developer's machine and any project's CI, and later run without Micold (M4 of the epic). It is a tool for a project's files, not Micold's state: Rust keeps that, and gets one typed document | Rust in `micold-core` meets the principle, but every project's CI would need a Micold binary for its platform. Rust and Python side by side would be two sets of rules for FR-024 to keep equal |
| Principle IX: a top-level folder that its list does not name | The framework serves projects that never use Micold, and has its own language and layout. PR 1 adds it to the list | `packaging/` holds build files of images, and the commands are not one; `packages/` is the pnpm workspace; `scripts/` holds this repository's own tools |
