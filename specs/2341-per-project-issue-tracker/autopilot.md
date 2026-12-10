# Autopilot ledger — #2341 per-project-issue-tracker

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2341 Make Jira and GitHub issues integration a per-project setting; labels: enhancement
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2341
- **Worktree branch**: feat/2341_make-jira-and-github-issues-integration-a
- **Started**: 2026-12-10
- **Phase**: implement
- **Next step**: M1 verify, see Handover

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2345 | design (spec, plan, tasks) | merged | c3b204eca29c65a9164591ea88a3d7eec7ddf038 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | Tracker setting and Jira token saved per project over the client API | | in progress |
| M2 | T013–T022 | full | Issue and ticket lists follow a set tracker; new refusal codes | | pending |
| M3 | T023–T031 | full | Work orders carry the tracker; daemon MCP/prompt facts follow it | | pending |
| M4 | T032–T047 | full | *Issue tracker* group on the project card; *New worktree* gating; default tracker for new projects | | pending |
| M5 | T048–T057 | full | Migration step 3 (switches and Jira tokens into project settings), one-time notice | | pending |
| M6 | T058–T061 | light | *Integrations* without tracker switches for capable daemons | | pending |

Milestone notes (tasks unit): US1 is split along its scenarios into M1 (storage), M2 (reads), M4
(UI); US3 into M3 (scenario 3) and M6 (scenario 1). Every project keeps `tracker = NULL` until M4
ships the group (review tasks round 1 F1: no half-wired setting), so M1 to M3 change nothing a user
reaches and carry `docs-not-needed`; US2's migration (M5) follows the UI so migrated settings are
editable at once, and needs `issue-tracker/1` from M3. M4 has 16 tasks: the group, the gating and
the texts naming the group have no deliverable apart (four of the 16 are user-guide edits). The
plan's docs-pass milestone changes no code: T062–T064 go to the close unit. The plan's milestone
table was updated to match (speckit-analyze I3, review F1).

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Jira API token: orchestrator hands it over per work, or copied to every placing daemon? | Orchestrator keeps it, hands it per piece of work like named GitHub tokens; a linked daemon never writes it to disk (FR-005) | agent-resolved | docs/user-guide/daemon-configuration.md#tokens-a-daemon-is-handed, #a-stateless-daemon-and-what-a-restart-does |
| D2 | clarify | Does a daemon in local mode (no orchestrator) need its own per-project tracker setting? | No: it keeps today's switches and Jira tokens; FR-008/US3 apply to linked daemons; FR-012 migrates it when it links | agent-resolved | docs/user-guide/daemon-configuration.md#a-stateless-daemon-and-what-a-restart-does; spec.md#assumptions (web client only UI) |
| D3 | clarify | Can a project use GitHub issues and Jira at the same time? | No: exactly one tracker (GitHub issues, Jira or None); a project that had both migrates to Jira with a one-time notice on its card (FR-001, FR-012, US2 scenario 8) | decided by user | AskUserQuestion 2026-12-10 |
| D4 | clarify | Does a worktree from an issue of a tracker the project no longer uses keep a live status? | No: it keeps its link and last status read; that tracker is not read again (FR-010) | agent-resolved | spec.md FR-010, US1 scenario 1 |

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 325f344cbff812fa79e18eef9175e3fddb451c16:15522af77bf928af2aaf5807d129207271e78a6a | CHANGES: 3 MAJOR, 3 MINOR (fixed) |
| Review spec | 2 | spec fix diff | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 6c882fca02a06d8508fd2656849328b75c68dbf0:b901e83b2bd20ad96706c680af64f17d2be4cf3f | CLEAN (1 MINOR fixed, prose only) |
| Review plan | 1 | plan, research, data model, contracts | 6082ef879be4532272b05f1f75a29b65b607a2b9 | b7e86ee3b4f080309055893a15645b1236b85ea9:6082ef879be4532272b05f1f75a29b65b607a2b9 | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Review plan | 2 | plan fix diff | 81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | b6fa1bd24962c830e56d44aae3852e724864fd40:81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | CLEAN |
| Review tasks | 1 | design | 3b455a074f0b2626e8052dc1e821189388fa288c | 781fe80e1082d2338115f9d76eb4f4505405f1da:d9bd79480654a2f0909a860b0bfaecbecb8871ab | CHANGES: 2 MAJOR (fixed: NULL until M4 group, UI before migration; checklist ticked) |
| Review tasks | 2 | design | c8d55bd17edcaefa6b979d2b5e98184da4bf9f91 | 2e786e3b183a97e96f5e37e573011d6611988a2b:3b455a074f0b2626e8052dc1e821189388fa288c | CLEAN (1 MINOR fixed) |
| Review design | 1 | 2345 | a046849fa70b94fdfba18f8ff42669a2d19b79c8 | c447650eef2c536bcff75508bec56a38363b9ccc:a046849fa70b94fdfba18f8ff42669a2d19b79c8 | MINOR-ONLY: 2 MINOR (not fixed, see Declined) |
| Review A M1 (code-review high) | 1 | origin/main...HEAD | 885ad3c84866eda26663682713fab0d4e267dc7d | b7d69f896301791d387bc2997db767cfbf8e74d4:885ad3c84866eda26663682713fab0d4e267dc7d | CHANGES: 5 MAJOR, 3 MINOR (F1-F4 fixed, F5 host fallback fixed, rest declined; F7, F8 fixed) |
| Review A M1 (sonnet re-review) | 2 | fix diff | 9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | CHANGES: 1 BLOCKER (stray `holds` param on `ensure_in`, did not compile; fixed); all r1 fixes and declines confirmed |
| Review B M1 (conformance, sonnet) | 1 | origin/main...HEAD | 9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | CHANGES: 1 MAJOR (plan drift unrecorded; fixed, prose only: drift-M1.md), 2 MINOR (ProjectCard UI change recorded in drift-M1.md; cycle-log green column for r1 rows still "scoped gate"). Verify: TS 324 passed, tsc clean; Rust pending gate |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| design | Review design r1 (PR 2345) | MINOR: SC-004 not named on any *Satisfies* line | MINOR, left so the verdict keeps its head; M1 unit adds SC-004 to M1's *Satisfies* (FR-014, which it measures, is already there); done in M1 |
| design | Review design r1 (PR 2345) | MINOR: T062–T064 in no milestone | Documented convention: polish/docs tasks go to the close unit (Milestone notes) |
| M1 | Review A r1 | MAJOR F5: refuse `githubIssues` with no repository override on a non-GitHub remote | Not in the spec or contract: `other_host` is "repository on another host than the remote" (contracts/client-api.md). A project without a GitHub repository is answered by the reads (M2), and M4's default tracker must not be refused by this check. The fallback to the identity's forge for an unsplittable URL was applied |
| M1 | Review A r1 | MINOR F6: a non-Owner with a bad repository entry gets `invalid_input` before `forbidden` | The entry is read at parse time on purpose (research R7: a typed entry is not a malformed request); the contract sets no precedence, and the refusal names only the user's own input |

## Handover

M1 unit (part 2), context at the cap. **Done**: review A r1 (5 MAJOR: F1-F4 fixed, F5 declined
with forge fallback applied, F6 declined, F7/F8 fixed), commit 9a08640d7; review A r2 found one
BLOCKER (stray parameter on `ensure_in`), fixed in the next commit with `drift-M1.md` (review B r1
MAJOR, prose only). `mise run check` clean after the fix. Review B: done, needs no re-run.
**Next step**: (1) review A r3 on `model: "sonnet"`, fix diff = `review-snapshot.sh diff
a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef` (one line in
`db/projects.rs`: `ensure_in` lost the `holds` parameter); counted round 3 of 3. (2) Fill the
cycle-log green column of the three "Review A r1" rows with the test run result (B r1 F3, MINOR).
(3) Gate: the scoped gate is red only on `micold-core` `process::tests::{terminate_also_ends_a_descendant_in_its_own_process_group,
a_child_exiting_between_the_look_and_the_reap_still_loses_its_tree}` ("outlived the tree
kill"). Environmental: `process.rs` is unchanged on the branch, they fail alone too, and PID 1 in
this container is `micold-daemon` (orphans are not reaped by an init). The daemon and other suites
did not run after it. Run them with those two skipped
(`scripts/build-lock.sh cargo nextest run --workspace --no-fail-fast -- --skip <both names>`,
plus clippy `-D warnings`), then take gate.md's "Let CI validate instead" path (record the tree in
`autopilot-gate-ok`, say `Local gate: scoped only, full gate left to CI` and why in the PR body).
(4) Record verdicts with `record-verdict.sh`, then PR per pr.md (`feat(2341): save a project's
issue tracker and Jira token over the client API (#2341)`, label `docs-not-needed`).
Disk: build with `CARGO_INCREMENTAL=0`; the shared target's `debug/incremental` was deleted when
the disk hit 0 bytes (73 GB free after).

## Open escalation

None.

## Follow-ups not done

None.
