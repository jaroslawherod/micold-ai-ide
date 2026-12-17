# Tasks: Depth limit and roles on the worktree parent chain (orchestrator bots M1)

**Input**: Design documents from `specs/2286-orchestrator-bots-m1-depth/`
**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/mcp-depth.md,
contracts/config-max-depth.md, quickstart.md

**Tests**: MANDATORY (Constitution Principle I). Every test task is written first and must fail
before its implementation task starts. `[A<n>]`/`[U<n>]` markers are behavior ids of
[tdd/test-list.md](tdd/test-list.md); `speckit-tdd-run` ticks a task only through them.

**Organization**: by user story. US1 and US2 are P1, US3 is P2.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: US1, US2, US3 (spec.md)

## Path Conventions

Rust workspace: `crates/micold-core/` (pure rules), `crates/micold-daemon/` (MCP tools, catalog,
state), `crates/micold-e2e/` (real-stack tests). Docs under `docs/user-guide/`.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: no new crate, dependency or build configuration (plan.md, Technical Context).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the pure depth rules, the stored depth on the parent link, the `depth_limit` category
and the `session.max_depth` key. Every user story reads them.

**⚠️ CRITICAL**: no user story work starts before this phase is complete.

- [X] T001 [P] [U1][U2][U3][U4][U5][U6][U7][U8] Create `crates/micold-core/src/depth.rs` with empty stubs of `Depth`, `MaxDepth`, `Role`, `DepthRefusal` (bodies `todo!()`) and add `pub mod depth;` to `crates/micold-core/src/lib.rs`, so the tests compile and fail; then write failing unit tests in its `#[cfg(test)] mod tests` (plan D2, D3, data-model.md): `MaxDepth::try_from(i64)` accepts 1, 2, 3, 4 and refuses 0, 5, -1 with an error naming `session.max_depth` and "1 to 4"; `MaxDepth::default().get() == 3`; `MaxDepth::HARD_MAX == 4`; `Role::of(depth, max)` table: depth 0 → `Bot` for every max, `depth >= max` → `Worker`, else `Lead`, including max 1 (depth 1 → `Worker`); `Role` serialises to `"bot"`, `"lead"`, `"worker"`; `DepthRefusal::message()` yields exactly the three forms of `contracts/mcp-depth.md` (`creating worktree "<dir>" would put it at depth <d>, deeper than the maximum depth <max> set by session.max_depth; do not create it: hand this work to your parent session (send_parent_input)`, the same with `a new worktree` in place of `worktree "<dir>"`, and `worktree "<dir>" is at depth <d>, deeper than the maximum depth <max> set by session.max_depth; no new session may be created there: hand this work to your parent session (send_parent_input)`)
- [X] T002 [U1][U2][U3][U4][U5][U6][U7][U8] Implement `Depth(u8)`, `MaxDepth(u8)` ("range 1 to 4 (`HARD_MAX = 4`); no other value is constructible", `Default` = 3, `TryFrom<i64>`, `get()`), `Role` (`Bot | Lead | Worker`, serde `snake_case`, `Role::of`, never stored) and `DepthRefusal { attempted: Depth, max: MaxDepth, target: NewWorktree(Option<String>) | Session(String) }` with `message()` in `crates/micold-core/src/depth.rs` (T001 green)
- [X] T003 [P] [U9] Write failing tests for the seventh error category: `ErrorCategory::DepthLimit` has wire text `depth_limit` and `ErrorCategory::ALL` has 7 entries in the closed-set test of `crates/micold-core/src/mcp/errors.rs`, and the category list in `crates/micold-core/tests/mcp_jsonrpc.rs` (plan D5)
- [X] T004 [U9] Implement `ErrorCategory::DepthLimit` (`"depth_limit"`), append it to `ALL`, and update the category doc comment in `crates/micold-core/src/mcp/errors.rs`; existing categories keep their meaning (T003 green)
- [X] T005 [P] [U12][U13][U14][U15][U16][U17][U18][U19][U20][U21] Write failing tests in the test module of `crates/micold-core/src/worktree_parent.rs` (plan D1, D4; spec edge cases): `depth_of` gives 0 for the root (`None`), 1 for an unlinked worktree (also a live directory named `default`), parent + 1 along a chain `default` → A → B → C (1, 2, 3); a stored `depth` wins over derivation; a link without `depth` whose parent was removed derives 2; a renamed or removed ancestor leaves the stored depth unchanged; `ParentView.parent_depth` is 0 for the root, the live parent's depth, or stored − 1 for a removed parent (1 when nothing is stored); `reconcile` backfills `depth` on every link lacking it; `retire` backfills before it forgets, so deleting the parent before the first refresh keeps the child's depth; `record` refuses self-parenting as before and stores the placement's depth; `place(None, ..)` is `Ok(None)` and never refused; `place(Some(choice), views, max)` admits parent depth + 1 ≤ max and returns `DepthRefusal` with `attempted` = parent depth + 1 otherwise
- [X] T006 [P] [U10][U11] Write failing tests for the stored field: `ParentLink` with `depth: None` serialises without a `depth` key and an older JSON link without `depth` deserialises to `None` (in the tests of `crates/micold-core/src/worktree.rs`); extend `ids_and_parent_links_round_trip_through_the_store` in `crates/micold-core/src/store.rs` (or add a sibling test there) so a link's `depth` survives a store round trip and a project relocation (FR-003, contract `config-max-depth.md` § Project state)
- [X] T007 [U10][U11][U12][U13][U14][U15][U16][U17][U18][U19][U20][U21] Implement the stored depth: add `depth: Option<u8>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` ("the child's depth; set by `record`, backfilled by `reconcile`; never changed afterwards") to `ParentLink` in `crates/micold-core/src/worktree.rs`; in `crates/micold-core/src/worktree_parent.rs` add `ParentView.parent_depth: u8`, `depth_of(views, dir)`, `Placement { parent: ParentChoice, depth: Depth }` with private fields built only by `place(choice, views, max)`, make `record` take a `Placement` and store its depth, and backfill in `reconcile` and in `retire` (bounded by the number of links, saturating, never looping) (T005, T006 green)
- [X] T008 [P] [U22][U23][U24] Write failing config tests in `crates/micold-core/src/daemon_config/tests.rs` (contract `config-max-depth.md`, US3 s1-s3): `[session]` without `max_depth` → `Session::max_depth().get() == 3`; `max_depth = 1` and `= 4` apply; `0`, `5`, `-1`, `"3"`, `2.5` each fail rule V20 at `session.max_depth` with the message `` `session.max_depth` must be a whole number from 1 to 4 ``; the resolved print contains `session.max_depth: 3` when absent and `session.max_depth: 2` when set to 2
- [X] T009 [U22][U23][U24] Implement `session.max_depth`: store it raw as `Option<toml::Value>` on `Session` in `crates/micold-core/src/daemon_config/mod.rs` with `Session::max_depth() -> MaxDepth` (default 3 on a validated config); add rule V20 in `crates/micold-core/src/daemon_config/validate.rs`; print `session.max_depth: <n>` always in `crates/micold-core/src/daemon_config/resolved.rs` (T008 green)
- [x] T010 Wire the daemon to the core types (no behaviour change yet): `DaemonState::max_depth() -> MaxDepth` reading `config_current()` on every call (3 when the daemon has no file) and `record_worktree_parent` / `try_record_worktree_parent` taking `Option<&Placement>` in `crates/micold-daemon/src/state.rs`; `record_worktree_parent(project, dir, Option<&Placement>)` in `crates/micold-daemon/src/catalog.rs` (update its tests near line 2978); `StartDefinition.parent: Option<&Placement>` in `crates/micold-daemon/src/ops.rs` (the app-dialog path at line 201 keeps passing `None`); `mise run check` passes and the existing spec 1857/1945 tests stay green (SC-005)

**Checkpoint**: core rules, stored depth, category and setting exist; the daemon compiles against
them and behaves as before.

---

## Phase 3: User Story 1 - A runaway tree is stopped by the daemon (Priority: P1) 🎯 MVP

**Goal**: no agent tool creates a worktree deeper than `session.max_depth`, nor a new session in a
worktree deeper than it; the refusal is `depth_limit` and leaves nothing behind.

**Independent Test**: maximum 3, chain `default` → A → B → C through `create_worktree`; from C a
create is refused naming depth 4, maximum 3 and `session.max_depth`; no worktree, branch,
directory or parent link for it exists.

### Tests for User Story 1 (MANDATORY — Constitution Principle I) ⚠️

- [x] T011 [US1] [A1][A2][A3][A4][A5][U25][U26][U27] Write failing in-process daemon tests in the new file `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs` (fixture style of `mcp_worktree_parent_visibility.rs`; `set_config` with a `ConfigRuntime` for a non-default maximum) and add `mod mcp_depth_limit;` to `crates/micold-daemon/tests/mcp/main.rs`: (a) US1 s1, s2: chain by the caller's own location `default` → A → B → C succeeds, then C's session creating a worktree gets `depth_limit` whose message names depth 4, maximum 3 and `session.max_depth` and says to hand the work to the parent, and no branch, directory or parent link for it exists; (b) US1 s3: `default` naming `parent: "C"` is refused the same way; (c) the derived form (no name) refused says `a new worktree`; (d) US1 s4: `default` creates at depth 1 under max 1; (e) FR-009: with max 1, a session in A creating a child is refused (the `default` session is limited by the same rule as every caller); (f) a hidden or unknown explicit parent is still `invalid_input`, not `depth_limit`, and an invalid `name` at a too-deep parent is `invalid_input` (order of checks, contract `mcp-depth.md`); (g) US1 s5, FR-005: with C at depth 3 and the maximum lowered to 2, `create_session` in C is `depth_limit` with the session message form, and `start_session` of C's existing session succeeds
- [x] T012 [P] [US1] [A2] Write a failing real-stack e2e test in the new file `crates/micold-e2e/tests/tokens/mcp_depth.rs` (pattern of `crates/micold-e2e/tests/tokens/mcp_structured.rs`) and add its `mod` line to `crates/micold-e2e/tests/tokens/main.rs`: one Claude Code session in `default` creates A, B (`parent: "A"`), C (`parent: "B"`), then D (`parent: "C"`) gets `depth_limit` naming 4, 3 and `session.max_depth`, and D's branch does not exist

### Implementation for User Story 1

- [x] T013 [US1] [A1][A2][A3][A4][U25][U26][U27] In `create_literal_worktree` and `create_derived_worktree` of `crates/micold-daemon/src/mcp/tools.rs`, call `worktree_parent::place` with `state.max_depth()` after `parent_choice` (and, in the literal form, after the `dir_name` check); map a `DepthRefusal` to `OpError::new(ErrorCategory::DepthLimit, refusal.message())` before the repository, policy, git or catalog is touched; pass the admitted `Placement` to `StartDefinition.parent` so the link records the admitted depth (plan D4)
- [x] T014 [US1] [A5] In `create_session` of `crates/micold-daemon/src/mcp/tools.rs`, after the scope check compute the target's depth (`default` 0, else `depth_of`) and refuse with `depth_limit` (session form) when it is greater than `state.max_depth()`, before policy, mode, occupancy, CLI probe or record; leave `start_session` and resume unchecked (FR-005) (T011 green)
- [x] T015 [US1] Update the `create_worktree` and `create_session` descriptions in `crates/micold-core/src/mcp/tools.rs` and add one sentence on the depth limit to the server instructions in `crates/micold-core/src/mcp/jsonrpc.rs` (plan D7); update `crates/micold-core/tests/mcp_tools_catalog.rs` if it pins the text
- [x] T016 [US1] Docs (FR-010, Constitution VII): in `docs/user-guide/agent-tools.md` add the section "How deep a tree of worktrees can grow" (depth, `session.max_depth` default 3 range 1 to 4, the `depth_limit` refusal of `create_worktree` and `create_session`, existing deeper worktrees stay and allow start and resume only, the limit binds agent tools only, not the app); in `docs/user-guide/daemon-configuration.md` add the `session.max_depth` row to the `[session]` table and rule V20; in `specs/1857-worktree-parent/spec.md` line 168 ("no nesting limit") mark the edge case amended by spec 2286 M1

- [x] T028 [US1] [A1][A2][A3][A4][A5] Outer loop: the acceptance tests A1–A5 of `tdd/test-list.md` (in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, A2 also in `crates/micold-e2e/tests/tokens/mcp_depth.rs`) are green before US1 is complete

**Checkpoint**: US1 is observable: the daemon stops a runaway tree (T011, T012 green).

---

## Phase 4: User Story 2 - A session knows its depth and role (Priority: P1)

**Goal**: `neighbourhood` reports `max_depth` and `depth`/`role` on every entry; the
orchestrator-bot skill uses them.

**Independent Test**: chain `default` → A → B → C, maximum 3: `neighbourhood` from each reports
depth 0, 1, 2, 3, role bot, lead, lead, worker, `max_depth` 3, and every listed parent, sibling and
child carries its own depth and role.

### Tests for User Story 2 (MANDATORY — Constitution Principle I) ⚠️

- [X] T017 [US2] [A6][A7][A8][A9][A10][U28][U29][U30] Write failing tests in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs` (contract `mcp-depth.md` § `neighbourhood` additions): US2 s1-s3 from `default`, A, B, C (own entry depth and role, `max_depth: 3`, `parent` null for `default`); s4 parent, sibling and child entries carry depth and role; a removed parent carries depth = caller depth − 1 and its role with `state: "removed"`; s5 an unparented worktree and a live directory named `default` report depth 1; the unknown-worktree answer carries `max_depth`; no entry appears that scope did not already allow (FR-009)
- [X] T018 [P] [US2] [A6] Extend `crates/micold-e2e/tests/tokens/mcp_depth.rs`: before creating A, the `default` session's `neighbourhood` reports `max_depth: 3`, own `depth: 0`, `role: "bot"`

### Implementation for User Story 2

- [X] T019 [US2] [A6][A7][A8][A9][A10][U28][U29][U30] Add top-level `max_depth` (every answer, the unknown-worktree one too) and `depth`, `role` on the `worktree`, `parent` (removed included), sibling and child entries of `neighbourhood` in `crates/micold-daemon/src/mcp/tools.rs`, computing role with `Role::of` and the live `state.max_depth()` (plan D6) (T017, T018 green)
- [X] T020 [US2] Update the `neighbourhood` description in `crates/micold-core/src/mcp/tools.rs` (depth, role, `max_depth`) and `crates/micold-core/tests/mcp_tools_catalog.rs` if it pins the text; in `docs/user-guide/agent-tools.md` add depth, role and `max_depth` to the `neighbourhood` row and describe roles (bot, lead, worker; positional, not enforced beyond the limit) in the depth section
- [X] T021 [US2] [A11] Update `.claude/skills/orchestrator-bot/SKILL.md` (FR-010, FR-010a, US2 s6): remove "Nothing in the daemon enforces it yet"; `depth=` is optional, absent = the daemon maximum read from `neighbourhood`'s `max_depth`, a value above it is lowered to it and the bot tells the user; children learn their depth and role from `neighbourhood`; a child whose depth equals the bot's limit is told in its prompt to act as a worker even when the daemon reports `lead`

- [X] T029 [US2] [A6][A7][A8][A9][A10][A11] Outer loop: A6–A10 green in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, A11 confirmed by review of `.claude/skills/orchestrator-bot/SKILL.md`, before US2 is complete

**Checkpoint**: US1 and US2 both work; a session plans for the limit before it tries.

---

## Phase 5: User Story 3 - The operator sets the limit (Priority: P2)

**Goal**: the operator changes `session.max_depth` on a running daemon and it takes effect within
5 seconds; an invalid edit is kept out and reported.

**Independent Test**: running daemon at 3; edit to 2: within 5 s a create at depth 3 is refused and
`neighbourhood` reports `max_depth: 2`; edit to 5: ignored, 2 stays, `last_error` names V20.

### Tests for User Story 3 (MANDATORY — Constitution Principle I) ⚠️

- [x] T022 [US3] [A15][A16][A17] Write failing live-reload tests whose names all contain `max_depth`: (1) in `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, with a file-backed `ConfigRuntime` and its watcher (the `setup`/`settled` pattern of `crates/micold-daemon/tests/config_reload.rs`) attached through `DaemonState::set_config`: US3 s5: edit `[session] max_depth` from 3 to 2 in the file; within 5 s a `create_worktree` at depth 3 is `depth_limit` and `neighbourhood` reports `max_depth: 2` and C as `worker`; US3 s6: edit to 5; the edit is ignored, the maximum stays 2, and `last_error` carries the V20 message; US3 s4: worktrees deeper than the new maximum and their sessions stay listed and untouched; (2) in `crates/micold-daemon/tests/config_reload.rs`, a pure reload case: a `max_depth` edit is applied live and an out-of-range one keeps the last value
- [x] T023 [US3] [A12][A13][A14] Write failing start-up tests whose names contain `max_depth`: in `crates/micold-daemon/tests/config_load.rs`, a `daemon.toml` with `max_depth = 0` or `5` stops start-up with the V20 error and an absent, 1 or 4 value loads; in `crates/micold-daemon/tests/config_check.rs`, `micold-daemon config check` prints `session.max_depth: <n>`

### Implementation for User Story 3

- [x] T024 [US3] [A12][A13][A14][A15][A16][A17] Make T022 and T023 pass: confirm `max_depth` rides the live `[session]` table in the reload path (`crates/micold-core/src/daemon_config/mod.rs` and the daemon's watcher) with no restart-required classification, and fix whatever the tests show missing
- [x] T025 [US3] In `docs/user-guide/daemon-configuration.md` state that `session.max_depth` is live (in force within 5 s, an invalid edit keeps the last good value and shows in `last_error`) and that lowering it removes nothing, only limits new creation

- [x] T030 [US3] [A12][A13][A14][A15][A16][A17] Outer loop: A12–A17 green (`crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, `config_reload.rs`, `config_load.rs`, `config_check.rs`) before US3 is complete

**Checkpoint**: all three user stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T026 Run `specs/2286-orchestrator-bots-m1-depth/quickstart.md` (automated and by hand) and record the result in it (automated run; by-hand and kind steps not run, reason recorded)
- [x] T027 Confirm SC-005: the existing spec 1857 and 1945 tests (`mcp_worktree_parent*.rs`, `worktree_parent.rs`) pass unchanged; note any changed assertion in the close PR

---

## Dependencies & Execution Order

### Phase Dependencies

- **Foundational (Phase 2)**: T001 → T002; T003 → T004; T005, T006 → T007 (needs T002); T008 →
  T009 (needs T002); T010 needs T002, T007, T009.
- **US1 (Phase 3)**: needs Phase 2. **US2 (Phase 4)**: needs US1 (shares `mcp_depth_limit.rs`,
  the e2e file and the depth docs section). **US3 (Phase 5)**: needs US1 (refusal to observe) and
  US2 (`neighbourhood` `max_depth`).
- **Polish (Phase 6)**: after all stories.

### Within Each User Story

Tests first and failing, then implementation, then tool text and docs.

### Parallel Opportunities

- Phase 2: T001, T003, T005, T006, T008 are in different files and can be written together.
- US1: T012 (e2e) beside T011. US2: T018 beside T017.

---

## Parallel Example: User Story 1

```text
Task: "T011 in-process refusal tests in crates/micold-daemon/tests/mcp/mcp_depth_limit.rs"
Task: "T012 e2e chain test in crates/micold-e2e/tests/tokens/mcp_depth.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 2 (core rules, stored depth, category, setting, daemon wiring).
2. Phase 3 (US1): the daemon refuses too-deep creation. Stop and validate with T011, T012.

### Incremental Delivery

1. M1: Foundational + US1 → the limit is enforced.
2. M2: US2 → sessions see depth, role and maximum; the bot skill uses them.
3. M3: US3 → live operator change proven and documented.
4. Polish (T026, T027) changes no code: the close unit does it.

---

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — The daemon refuses too-deep worktrees and sessions 🎯 MVP

- **Tasks**: T001–T016, T028
- **Deliverable**: on `main`, an agent tool call that would create a worktree deeper than `session.max_depth` (default 3, 1 to 4), or a new session in a worktree deeper than it, fails with `depth_limit` and creates nothing; new links store their depth.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001 (core rule and V20, unit-tested; daemon start-up and live proof in M3), FR-002, FR-003, FR-004, FR-005, FR-006, FR-007 (core rule), FR-009, FR-010 (agent-tools refusal section, config row, spec 1857 note)
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_depth_limit`; `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (real stack on kind; confirm `mcp_depth` ran and passed, not skipped: without `MICOLD_E2E=1` the `tokens` tests skip)
- **Depends on**: —
- **Tier**: full

### M2 — `neighbourhood` reports depth, role and maximum

- **Tasks**: T017–T021, T029
- **Deliverable**: on `main`, `neighbourhood` returns `max_depth` and `depth`/`role` on every entry, and the orchestrator-bot skill reads them instead of counting depth itself.
- **Satisfies**: US2 acceptance scenarios 1–6; FR-007, FR-008, FR-010 (neighbourhood row, skill), FR-010a; SC-003
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_depth_limit` (neighbourhood cases); `MICOLD_E2E_SUITES=tokens mise run e2e-kind` (confirm `mcp_depth` ran, not skipped)
- **Depends on**: M1
- **Tier**: full

### M3 — The operator changes the limit live

- **Tasks**: T022–T025, T030
- **Deliverable**: on `main`, editing `session.max_depth` in a running daemon's file takes effect within 5 s for creation and `neighbourhood`, and an out-of-range edit is ignored and reported as `last_error`.
- **Satisfies**: US3 acceptance scenarios 1–6; FR-001 (live); SC-004
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp max_depth`; `scripts/build-lock.sh cargo test -p micold-daemon --test main max_depth` (`config_reload`, `config_load`, `config_check` are modules of the `main` target)
- **Depends on**: M1, M2
- **Tier**: light

Polish T026–T027 changes no code: left to the close unit.

