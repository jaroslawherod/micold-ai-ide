---
feature: 2286-orchestrator-bots-m1-depth
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 17
planned_at: faeb64a88
updated_at: faeb64a88
suite_baseline: unknown # not run in the tasks unit (specs-only); the first milestone records it in cycle-log.md
---

# Test List: Depth limit and roles on the worktree parent chain (orchestrator bots M1)

Traces: `US<n>-<s>` is acceptance scenario `<s>` of User Story `<n>` in `spec.md`; `FR-*`, `SC-*`
as in `spec.md`; `EC-<word>` an edge case of `spec.md` § Edge Cases (`EC-removed`, `EC-legacy`,
`EC-livedefault`, `EC-unknown`, `EC-max1`, `EC-partial`, `EC-inflight`).

## Outer loop: acceptance behaviors

The real entry point is the daemon's MCP endpoint, driven in process
(`crates/micold-daemon/tests/mcp/mcp_depth_limit.rs`, `config_reload.rs`) and, for A2 and A6, also
through the real stack (`crates/micold-e2e/tests/tokens/mcp_depth.rs`). The profile's acceptance
runner is the sandbox suite, which this feature does not touch; the in-process daemon tests are the
highest level that exercises these tools without a cluster, the e2e test the real stack.

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| A1  | Max 3: a session in a depth-2 worktree creates a worktree, which exists and is depth 3 | US1-1, FR-004 | example | DONE | `mcp_depth_limit.rs::a_chain_grows_to_the_maximum_and_the_next_create_is_refused` |
| A2  | Max 3: a create from a depth-3 worktree is `depth_limit` naming depth 4, max 3 and `session.max_depth`, telling the caller to hand the work up; no worktree, branch, directory or parent link exists afterwards | US1-2, FR-004, FR-006, SC-001, SC-002, EC-partial | example | DONE | `mcp_depth_limit.rs::a_chain_grows_to_the_maximum_and_the_next_create_is_refused`; `crates/micold-e2e/tests/tokens/mcp_depth.rs` (kind, CI) |
| A3  | Max 3: `default` naming `parent` at depth 3 is refused the same way (depth counts from the named parent) | US1-3, FR-004 | example | DONE | `mcp_depth_limit.rs::naming_a_parent_at_the_maximum_is_refused` |
| A4  | A session in `default` creates a worktree at depth 1 under max 1 | US1-4, FR-009, EC-max1 | example | DONE | `mcp_depth_limit.rs::default_creates_at_depth_one_under_maximum_one` |
| A5  | Max lowered to 2 with C at depth 3: `create_session` in C is `depth_limit` (session form); `start_session` of C's existing session succeeds | US1-5, FR-005 | example | DONE | `mcp_depth_limit.rs::a_lowered_maximum_refuses_new_sessions_but_starts_existing_ones` |
| A6  | `neighbourhood` from `default`: own entry depth 0, role `bot`, `parent` null, `max_depth` 3 | US2-1, FR-008, SC-003 | example | DONE | `mcp_depth_limit.rs::default_is_the_bot_at_depth_zero_and_the_answer_reports_the_maximum; e2e `tokens/mcp_depth.rs` (CI)` |
| A7  | `neighbourhood` from A and B (max 3): depth 1 and 2, role `lead` | US2-2, FR-008 | example | DONE | `mcp_depth_limit.rs::a_chain_reports_leads_above_the_maximum_and_a_worker_at_it` |
| A8  | `neighbourhood` from C (max 3): depth 3, role `worker` | US2-3, FR-007, FR-008 | example | DONE | `mcp_depth_limit.rs::a_chain_reports_leads_above_the_maximum_and_a_worker_at_it; mcp_depth_limit.rs::the_role_follows_the_maximum_in_force` |
| A9  | Every parent, sibling and child entry of `neighbourhood` carries its own depth and role; a removed parent carries caller depth − 1 and its role | US2-4, FR-008, EC-removed | example | DONE | `mcp_depth_limit.rs::a_sibling_carries_its_depth_and_role; mcp_depth_limit.rs::a_removed_parent_carries_the_depth_it_had` |
| A10 | `neighbourhood` from an unparented worktree reports depth 1 | US2-5, FR-002 | example | DONE | `mcp_depth_limit.rs::an_unparented_worktree_is_at_depth_one` |
| A11 | The orchestrator-bot skill text makes `depth=` optional (absent = daemon max, above max lowered with a note to the user) and tells a child at the bot's limit to act as a worker | US2-6, FR-010a | example | DONE | review of `.claude/skills/orchestrator-bot/SKILL.md` (Inputs and limits, Delegate step 3) |
| A12 | No `max_depth` in `daemon.toml`: the daemon's maximum is 3 | US3-1, FR-001 | example | DONE (test after, cycle 8) | `config_load.rs::max_depth_outside_one_to_four_stops_startup_and_the_rest_loads` (absent); `config_check.rs::the_resolved_view_prints_the_max_depth` |
| A13 | `max_depth` 1 and 4 load and become the maximum | US3-2, FR-001 | example | DONE (test after, cycle 8) | `config_load.rs::max_depth_outside_one_to_four_stops_startup_and_the_rest_loads` (1 and 4 load); value pinned by U22 in micold-core |
| A14 | `max_depth` 0, 5, `"3"`, 2.5 stop start-up with V20 naming `session.max_depth` and 1 to 4 | US3-3, FR-001, SC-004 | example | DONE (test after, cycle 8) | `config_load.rs::max_depth_outside_one_to_four_stops_startup_and_the_rest_loads` |
| A15 | After the max is lowered below existing worktrees' depth, they and their sessions stay listed and untouched | US3-4 | example | DONE (test after, cycle 8) | `mcp_depth_limit.rs::a_lowered_maximum_refuses_new_sessions_but_starts_existing_ones` |
| A16 | Live edit 3 → 2: within 5 s a create at depth 3 is `depth_limit` and `neighbourhood` reports `max_depth` 2 and C `worker` | US3-5, FR-001, SC-004 | example | DONE (test after, cycle 8) | `mcp_depth_limit.rs::max_depth_edit_in_the_file_is_in_force_within_five_seconds`; `config_reload.rs::a_max_depth_edit_is_applied_live_and_an_invalid_one_keeps_the_last_value` |
| A17 | Live edit 2 → 5: ignored, max stays 2, `last_error` carries V20 | US3-6, FR-001, SC-004 | example | DONE (test after, cycle 8) | `mcp_depth_limit.rs::an_invalid_max_depth_edit_is_kept_out_and_reported`; `config_reload.rs::a_max_depth_edit_is_applied_live_and_an_invalid_one_keeps_the_last_value` |

## Waivers (close, 2026-12-17)

- **Characterization, A12 to A17 (R1)**: written after V20 and the live `[session]` table shipped in M1 (#2535), so no red was possible. Their units (U22 to U24) have recorded reds; the `restart_keys` mutant in cycle 8 fails only `config_reload::a_max_depth_edit_is_applied_live_and_an_invalid_one_keeps_the_last_value` (the applied-live half); no mutant exercises the V20 `last_error` half of A17. Accepted as characterization tests, not re-run as reds.
- **A4, U27, U7 (R2)**: guards that already held when written (cycle 1, cycle 6). The ordering and boundary they guard is mutation-checked by `a_session_at_exactly_the_maximum_is_not_refused_for_depth` and the close audit's 4 mutants (`verification.md`, *Mutation*); U7 by the cycle 1 `rename_all` mutant.
- **A11 (R8)**: skill prose (`.claude/skills/orchestrator-bot/SKILL.md`), verified by M2 review A (CLEAN, ledger *Review rounds*); no runnable test.

## Inner loop: unit behaviors

### `crates/micold-core/src/depth.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U1  | `MaxDepth::try_from` accepts 1 and 4 (both ends of the range) | FR-001 | example | DONE | `depth.rs::max_depth_accepts_both_ends_of_the_range` |
| U2  | `MaxDepth::try_from` refuses 0 and 5 (just outside both ends) and -1, the error naming `session.max_depth` and 1 to 4 | FR-001 | example | DONE | `depth.rs::max_depth_refuses_values_outside_the_range_naming_the_setting` |
| U3  | `MaxDepth::default()` is 3 and `HARD_MAX` is 4 | FR-001 | example | DONE | `depth.rs::max_depth_defaults_to_three_with_a_hard_maximum_of_four` |
| U4  | `Role::of(0, max)` is `Bot` for every max 1..=4 | FR-007 | example | DONE | `depth.rs::depth_zero_is_the_bot_for_every_maximum` |
| U5  | `Role::of(max - 1, max)` is `Lead` and `Role::of(max, max)` is `Worker` (both sides of the boundary) | FR-007 | example | DONE | `depth.rs::role_is_lead_below_the_maximum_and_worker_at_it` |
| U6  | `Role::of(1, 1)` is `Worker` (max 1) | FR-007, EC-max1 | example | DONE | `depth.rs::depth_one_is_a_worker_under_maximum_one` |
| U7  | `Role` serialises to `"bot"`, `"lead"`, `"worker"` | FR-008 | example | DONE | `depth.rs::role_serialises_in_snake_case` |
| U8  | `DepthRefusal::message()` gives the exact literal-worktree, derived (`a new worktree`) and session forms of `contracts/mcp-depth.md` | FR-006 | example | DONE | `depth.rs::refusal_messages_follow_the_contract` |

### `crates/micold-core/src/mcp/errors.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U9  | `ErrorCategory::DepthLimit` has wire text `depth_limit`; `ALL` has 7 distinct categories | FR-006 | example | DONE | `tests/mcp_jsonrpc.rs::every_category_serialises_as_its_snake_case_name` |

### `crates/micold-core/src/worktree.rs`, `crates/micold-core/src/store.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U10 | A `ParentLink` without `depth` serialises with no `depth` key; an older JSON link without it reads as `None` | FR-003 | example | DONE | `worktree.rs::a_link_without_depth_has_no_depth_key_and_an_older_link_reads_as_none` |
| U11 | A link's stored `depth` survives a store round trip and a project relocation | FR-003 | example | DONE | `store.rs::ids_and_parent_links_round_trip_through_the_store, a_links_depth_survives_a_project_relocation` |

### `crates/micold-core/src/worktree_parent.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U12 | `depth_of`: root 0, unlinked worktree 1 (a live dir named `default` too), chain `default` → A → B → C gives 1, 2, 3 | FR-002, EC-livedefault | example | DONE | `worktree_parent.rs::depth_is_zero_at_the_root_one_unlinked_and_parent_plus_one_along_a_chain` |
| U13 | A stored `depth` wins over derivation | FR-003 | example | DONE | `worktree_parent.rs::a_stored_depth_wins_over_derivation` |
| U14 | A link without `depth` whose parent was removed derives 2 | EC-legacy | example | DONE | `worktree_parent.rs::a_legacy_link_whose_parent_was_removed_derives_two` |
| U15 | Renaming or removing an ancestor leaves a child's stored depth unchanged | FR-003, EC-removed | example | DONE | `worktree_parent.rs::removing_an_ancestor_leaves_the_stored_depths_unchanged` |
| U16 | `ParentView.parent_depth`: 0 for root, live parent's depth, stored − 1 for a removed parent, 1 when nothing stored | FR-008, EC-removed | example | DONE | `worktree_parent.rs::a_views_parent_depth_is_the_parents_depth` |
| U17 | `reconcile` backfills `depth` on every link lacking it | FR-003, EC-legacy | example | DONE | `worktree_parent.rs::reconcile_backfills_every_link_without_a_depth` |
| U18 | `retire` backfills before it forgets: deleting a parent before the first refresh keeps the child's depth | FR-003, EC-inflight | example | DONE | `worktree_parent.rs::forgetting_a_parent_before_the_first_refresh_keeps_the_descendants_depths` |
| U19 | `place(None, ..)` is `Ok(None)`, never refused | EC-unknown | example | DONE | `worktree_parent.rs::no_known_parent_is_never_refused` |
| U20 | `place` admits parent depth + 1 == max and refuses parent depth + 1 == max + 1 with `attempted` = max + 1 (both sides) | FR-004 | example | DONE | `worktree_parent.rs::place_admits_up_to_the_maximum_and_refuses_one_beyond` |
| U21 | `record` stores the placement's depth on the link and still refuses self-parenting | FR-003 | example | DONE | `worktree_parent.rs::record_stores_the_placed_depth_and_still_refuses_self_parenting` |

### `crates/micold-core/src/daemon_config/{mod,validate,resolved}.rs`

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U22 | `[session]` without `max_depth` → `Session::max_depth()` 3; 1 and 4 apply | FR-001, US3-1, US3-2 | example | DONE | `daemon_config/tests.rs::session_max_depth_defaults_to_three_and_takes_one_to_four` |
| U23 | `max_depth` 0, 5, -1, `"3"`, 2.5 fail V20 at `session.max_depth` with `` `session.max_depth` must be a whole number from 1 to 4 `` | FR-001, US3-3 | example | DONE | `daemon_config/tests.rs::v20_session_max_depth_is_a_whole_number_from_one_to_four` |
| U24 | Resolved print shows `session.max_depth: 3` when absent and the set value otherwise | FR-001, SC-004 | example | DONE | `daemon_config/tests.rs::the_resolved_view_prints_the_maximum_depth_in_force` |

### `crates/micold-daemon/src/mcp/tools.rs` (daemon wiring; observed through MCP in process)

| id  | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U25 | The derived form of `create_worktree` refused for depth says `a new worktree` | FR-006 | example | DONE | `mcp_depth_limit.rs::the_derived_form_refused_names_a_new_worktree` |
| U26 | Max 1: a session in A creating a child is `depth_limit` (the limit binds every caller) | FR-009, EC-max1 | example | DONE | `mcp_depth_limit.rs::under_maximum_one_a_worktree_session_is_refused_a_child` |
| U27 | A hidden or unknown explicit parent is `invalid_input`, not `depth_limit`; an invalid `name` at a too-deep parent is `invalid_input` | FR-009 | example | DONE | `mcp_depth_limit.rs::parent_and_name_errors_win_over_the_depth_limit` |
| U28 | `neighbourhood`'s unknown-worktree answer carries `max_depth` | FR-008 | example | DONE | `mcp_depth_limit.rs::an_unknown_worktree_answer_carries_the_maximum` |
| U29 | `neighbourhood` from a live directory named `default` reports depth 1, its children depth 2 | FR-002, EC-livedefault | example | DONE | `mcp_depth_limit.rs::a_directory_named_default_is_at_depth_one` |
| U30 | `neighbourhood` lists no entry that scope did not already allow | FR-009 | example | DONE | `mcp_depth_limit.rs::depth_and_role_add_no_entry_beyond_the_callers_scope` |

## Invariants and edge cases still to place

- Concurrent creates under the same parent get the same depth answer as serial ones (spec edge
  case, Principle II): guaranteed by construction (D4: the admitted `Placement` is what is
  recorded); no deterministic test planned. Drop or place when the M1 review asks.

## Out of scope

- Bot registry, cross-project tools, question inbox, recovery, per-bot limits (M2 to M6 of the
  epic): `spec.md` § Assumptions.
- Any UI or browser behavior: the feature has no UI (Principle VI).
- Limits on the user's own app actions (dialog, opening a session): spec Assumptions, D2.

## Verification commands

Copied verbatim from `.specify/memory/tdd-profile.md`:

- Single test: `scripts/build-lock.sh cargo test --test {file} {name} -- --exact`
- File: `scripts/build-lock.sh cargo test --test {file}`
- Full suite: `scripts/build-lock.sh cargo test --workspace`
- Fast subset: `scripts/build-lock.sh cargo test -p micold-core --all-targets`
- Coverage: `mise run coverage-diff`
- Mutation (changed files): `mise run mutants-diff`
