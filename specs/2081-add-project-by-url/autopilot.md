# Autopilot ledger — #2081 add-project-by-url

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "make it possible that I will simply pass the repository url at github and that will be automatically cloned by orchiestrator or daemon" (labels: enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default (user asked low effort, 2-3 milestones)
- **Supervised**: no
- **Issue**: #2081
- **Worktree branch**: claude/project-thread-30eadb
- **Started**: 2026-12-02
- **Phase**: implement (M1)
- **Next step**: orchestrator dispatches the tasks review (rubrics/tasks.md) and speckit-analyze on the design PR; then M1. Cloud thread: gate via scripts/gate.sh, gh api only, merge main, never force-push.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2083 | Design | merged | e242951eb |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | daemon, wire and API clone by URL | - | in progress |
| M2 | T020–T026 | full | web client, translations, user guide | - | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 165f84b12 | 080793ce:5d0292a7 | CHANGES: 6 findings, all applied (F1-F6, coordinator decisions); round 1 fixes applied |
| Plan | 1 | plan.md, research.md, data-model.md, contracts | f3398dab6 | - | CHANGES: 5 findings, all applied |
| Spec | 2 | fix diff | 3d71f2627 | - | CHANGES (wording only), applied; approved after these fixes |
| Tasks | 1 | tasks.md | 9b46333ee | - | CHANGES: 6 findings (F1-F6), all applied |
| Plan | 2 | plan wording fixes | c26281525 | - | APPROVE after wording fixes |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 1 (2026-12-02), branch claude/project-thread-30eadb, commits 6c9e722 and the next. Done: T002 (`micold_core::github_url`), T003 (`ClientMsg::ProjectAddUrl`, `CloneStateWire` externally tagged because postcard cannot decode an internally tagged enum, `CloneReasonWire`, `ProjectSnapshot.clone` placed before `pane_layout`, `OperationResult::ProjectAdded {daemon, identity}`, PROTOCOL_VERSION 89 since main already used 88), T004 (`add_project` `path`/`url` both Option, `ServerBody::ProjectAdded`, `Project.clone: Option<CloneState>` tagged `state`, `clone_refusal` reason consts), T012 (`crates/micold-daemon/src/project_clone.rs`: `Ledger` load/save/start/fail/recover, `dest_of`, `sweep_partials`, `reason_of`, `scrub`, unit tests). Partial: T009 (orchestrator ws.rs routes `url` through `parse_github_url` to `Directory::add_project_url`, which sends `ProjectAddUrl` and expects `OperationResult::ProjectAdded`; the daemon does not answer it yet), T018 (ledger file + recover logic, not wired). Minors resolved: one `CloneStateWire` type (no CloneInfo); `kill_mid_clone_leaves_no_partial` owned by T017 only.

Next, in order: T001 bare-repo fixture; T005 cancellable `run_git` in repo_clone.rs; T007 `ensure_clone_github` (`git -c credential.helper= -c 'credential.helper=!<gh> auth git-credential'` from `locate_gh_on_host`, see state.rs:1778); T008 daemon: hold `Ledger` (file beside projects.json) + job registry in State, `ClientMsg::ProjectAddUrl` in server.rs (refuse `ErrorKind` new variants `InvalidUrl`/`NoCloneRoot`/`NotReady` so directory.rs `refusal_reason` snake-cases them; register path via `catalog.add_project`, reply `OperationResult::ProjectAdded`, spawn clone, on success drop the entry and rescan `is_git_repo` (workspace `open_or_activate` does not rescan it)); catalog.rs:489 `clone: None` must read the ledger, and `project_identity` must answer `remote:github.com/o/r` for a ledger entry so the id does not change when the clone lands; T006/T013/T017 tests; T010/T011; T014-T016; T018 wiring of recover before the socket accepts; T019 gate. Known env failures (root user): micold-core tests settings_refuses_save_over_failed_read and settings_write_is_logged fail as uid 0, unrelated.

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done


<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

## Handover (2026-12-02)

Design PR #2083 squash-merged as e242951eb (jaro approved on a decision card). Branch claude/project-thread-v3xuxa has main merged in. Next: milestone M1 (T001-T019, daemon/wire/API, tier full) in a fresh thread via `/speckit-autopilot resume`. Cloud: units lack the Agent tool, so the orchestrator dispatches reviewers; skip branch-start.sh, never rebase/force-push; squash-merge via `gh api` after jaro's card. Open minors from tasks review round 2: kill_mid_clone_leaves_no_partial owned by both T013 and T017 (keep one); CloneInfo vs CloneStateWire type name (pick one).
