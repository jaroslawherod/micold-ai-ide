# Tasks: Stored role and depth (coordinator|worker) (M1b of #2286)

**Input**: `specs/2414-stored-role-and-depth/` (spec.md, plan.md, research.md, data-model.md, contracts/mcp-role.md, quickstart.md)

**Prerequisites**: PR #2605 (M1a depth report, branch `feat/2413_depth-limit-for-orchestrator-roles`) merged to `main`. The design PR does not depend on it; the implementation starts from `main` after it merges.

**Tests**: mandatory (Constitution I). Each test task is written red first and comes before the implementation task it covers.

**Documentation**: the user guide and skill change in the milestone that ships the behaviour (Constitution VII).

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Foundational (the stored types)

- [X] T001 [U1][U2] [P] Tests: in `crates/micold-core/src/depth.rs`, `Role` serialises as `coordinator`/`worker` only; `Standing::worker(Depth)` yields worker at that depth; delete the three `Role::of` tests and the three-label test.
- [X] T002 [U1][U2] In `crates/micold-core/src/depth.rs`: replace `Bot|Lead|Worker` and `Role::of` with `Role { Coordinator, Worker }`; add `Standing { role, depth }` (private fields, `Standing::worker` the only constructor).
- [X] T003 [U3][U4] [P] Tests: in `crates/micold-core/src/worktree.rs`, JSON of a `ParentLink` with a depth and no role loads (role `None`) and round-trips with both fields.
- [X] T004 [U3][U4] In `crates/micold-core/src/worktree.rs`: `ParentLink.role: Option<Role>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`.
- [X] T005 [U5][U6][U7] [P] Tests: in `crates/micold-core/src/store.rs`, a `StoredSession` JSON with neither `role` nor `depth` loads; a store file without `worktree_roles` loads with an empty map; both round-trip.
- [X] T006 [U5][U6][U7] In `crates/micold-core/src/store.rs` and `crates/micold-core/src/session.rs`: `StoredSession.role`/`depth` (`#[serde(default)]`, `Option`), the `worktree_roles: BTreeMap<WorktreeId, Standing>` map, and `Session` carrying a `Standing`.
- [X] T007 [U8][U9][U10][U11][U12] [P] Tests: in `crates/micold-core/src/worktree_parent.rs`, `record` with a placement stores `Worker` and the depth; `backfill`, `retire` and a rename keep role and depth; `record(.., None)` writes a `worktree_roles` entry; `retire`, `forget` and `reconcile` prune it; `standing_of` falls back to worker at the derived depth for old data; the link-less `recorded`/`implicit` result is unchanged.
- [X] T008 [U8][U9][U10][U11][U12] In `crates/micold-core/src/worktree_parent.rs`: `Placement` carries a `Standing` built in `place` (always worker); `record`, `retire`, `forget`, `reconcile` take and prune the roles map; `backfill` stores the role on a link that lacks one; add `standing_of`; views carry role and depth.

## Phase 2: User Story 1 - A role is recorded where it is made, and an agent cannot choose it (P1) 🎯 MVP

- [X] T009 [A1][A2][A3][A4][A5] [US1] Tests: new `crates/micold-daemon/tests/mcp/mcp_stored_role.rs`, wired in `tests/mcp/main.rs`: `create_worktree` and `create_session` with and without `role: "coordinator"` and `depth: 9` give identical results and records, no error; a coordinator caller (session record JSON with `"role": "coordinator"`) creates workers; a worktree created from `default` is stored as worker at depth 1 and a session created from that depth-1 worktree as worker at depth 1; a refused create records nothing; app-created worktree and session are `worker`.
- [X] T010 [US1] In `crates/micold-daemon/src/catalog.rs` and `crates/micold-daemon/src/session_records.rs`: `create_session*` take a `Standing`; `edit_worktree_parents` also hands out `worktree_roles`; the record keeps role and depth on save and load, and a missing one is filled after load with `Standing::worker(depth of location)`.
- [X] T011 [US1] Pass a `Standing` at every caller: `crates/micold-daemon/src/ops.rs`, `runs.rs`, `server.rs`, `state.rs`, `orchestrator/ws.rs` (table in plan.md, *Callers of session creation*), and the MCP create paths in `crates/micold-daemon/src/mcp/tools.rs` (depth the M1a check computed; no argument reaches a `Standing`); add `caller_standing`.

## Phase 3: User Story 2 - A session learns its stored depth and role (P1)

- [X] T012 [A6][A7][A8][A9][A10] [US2] Tests: update `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, `mcp_worktree_parent_neighbourhood.rs` and `crates/micold-daemon/tests/tokens/mcp_depth.rs` to assert the stored role (`worker`); add to `mcp_stored_role.rs`: top-level `session` and each `sessions` row carry role and depth, lowering `session.max_depth` moves no stored role, and a workspace with an old link and old session record reports `worker`.
- [X] T013 [US2] In `crates/micold-daemon/src/mcp/tools.rs`: `neighbourhood` builds each entry from the stored `Standing` (replacing `Role::of(depth, max)`), adds `session` and the per-row `depth`/`role`; `max_depth` stays.

## Phase 4: User Story 3 - The derived `Role::of` is gone (P2)

- [X] T014 [P] [US3] In `crates/micold-core/src/mcp/tools.rs`: tool descriptions say `coordinator` and `worker`, stored at creation, not settable by an agent; no `bot` or `lead`.
- [X] T015 [P] [US3] In `docs/user-guide/agent-tools.md`: the same text, and the stored `session` field.
- [X] T016 [P] [US3] In `.claude/skills/orchestrator-bot/SKILL.md`: roles are `coordinator` and `worker`, read from `neighbourhood`.
- [X] T017 [US3] Run quickstart steps 1 and 4: `grep -rn "Role::of\|\"lead\"\|\"bot\"" crates docs .claude/skills/orchestrator-bot` has no hit outside history notes.

## Dependencies

T002 before T004, T006, T008; T001, T003, T005, T007 first in each pair (red). T008 before T010. T010 before T011. T011 before T013. T012 before T013. T014 to T016 after T013 (they describe its behaviour).

## Implementation Strategy

One milestone, one PR: the type change (T002) breaks every `Role::of` use, so the report, the creation paths and the docs cannot ship apart without a red `main`. US3 (P2) is in M1 because T002 removes `Role::of`, which the report uses (decision 4 in the ledger). Order: foundational types, then US1, US2, US3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Stored role and depth 🎯 MVP

- **Tasks**: T001–T017
- **Deliverable**: the daemon stores a `coordinator|worker` role and a depth when it creates a worktree or session (always `worker` this milestone, whatever an agent passes), `neighbourhood` reports the stored values, `Role::of` is gone from code, tool descriptions, the user guide and the orchestrator-bot skill. Starts from `main` after PR #2605 merges.
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–5; US3 acceptance scenarios 1–2; FR-001 to FR-010
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_stored_role`, the same for `mcp_depth_limit` and `mcp_worktree_parent_neighbourhood`, and the `tokens` test target for `mcp_depth`; quickstart steps 1, 2 and 4
- **Depends on**: PR #2605 (external, merged to `main`)
- **Tier**: full

## Phase 5: TDD remediation

**Verdict FAIL (tdd/verification.md), remediated at close: T018 to T023 done; T024 left to CI.**

- [x] T018 [U7] Finding 2, 3 (HIGH): in `crates/micold-core/src/store.rs` tests (near line 2036), add a test that saves a `StoredSession` whose standing is a coordinator (`Standing::stored`, crate-private, usable in this module) and loads it back with role and depth intact; red first against a mutant writing or reading `Role::Worker`. Proves: `scripts/build-lock.sh cargo test -p micold-core --lib store::` passes, and the mutants at `store.rs:508` and `store.rs:555` fail it.
- [x] T019 [A8] Finding 5 (HIGH): in `crates/micold-daemon/tests/mcp/mcp_stored_role.rs`, add a test that a stored coordinator session appears in a `neighbourhood` session row (`sessions[].role`) as `coordinator`, with its stored depth. Proves: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_stored_role` passes and a constant `"worker"` at `crates/micold-daemon/src/mcp/tools.rs:3357` fails it.
- [x] T020 [A6] Finding 4 (HIGH): in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs:455`, replace `is_u64()` with the expected value (`assert_eq!(out["session"], json!({"depth": 1, "role": "worker"}), ...)`). Proves: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp an_unknown_worktree_answer_carries_the_maximum`.
- [x] T021 [A1][A2][A3][A4][A5][A6][A7][A9][A10] Finding 1 (HIGH): the daemon acceptance behaviors have no recorded red. For each, record in `tdd/cycle-log.md` a red obtained by reverting the production behavior (a mutant, as in `tdd/verification.md`) and the failing output, then restore. Proves: each of those tests fails under its mutant; the log carries the commands and outputs. Until then these stay TEST_AFTER.
- [x] T022 [A10] Finding 6 (MED): in `mcp_stored_role.rs:177`, assert before the fill that the seeded session records carry no standing (or seed one through the old JSON shape), so the test proves the migration rather than creation. Proves: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_stored_role`.
- [x] T023 Finding 7, 8 (MED, LOW): add rule messages to the bare `assert_eq!`s at `mcp_stored_role.rs:48,52,100,104,108` and `mcp_depth_limit.rs:388-391`; split `role_and_depth_passed_by_an_agent_are_ignored` into result-equality and deeper-depth tests. Proves: same two commands as T019 and T020.
- [ ] T024 (not run in the unit: the mutants-diff job is CI-only here; the mutants of findings 2-4 are logged in tdd/cycle-log.md) Findings 2-5 (HIGH): confirm `mise run mutants-diff` over the branch diff scores no survivor in the files named above after T018 to T021. Proves: the command exits 0.
