# Cycle Log: 1857 worktree parent, milestone M1 (#1858)

## Honest account

Milestone M1 was **not** driven test-first. The code, the tests and the docs were written in one
pass (WIP commit `5cfb009ca`), and the build lock was contended for over 20 minutes, so nothing was
compiled or run until after all of it existed. There is no per-behaviour red-before-green evidence
from the time of writing. The tests were run for the first time against finished code:

- first run: 12 of 13 daemon tests passed; one failed for a test bug, not a behaviour bug
  (`deleting_the_parent_leaves_children_removed_and_a_same_name_worktree_adopts_none` recreated the
  deleted worktree with the default `new_branch` mode, and the branch still existed: `conflict:
  branch 'w' already exists locally`). Fixed in the test with `mode: existing_local`.
- after the fix: `-p micold-core --lib worktree_parent` 9 passed; `--test main mcp_` 115 passed;
  `-p micold-daemon --test mcp worktree_parent` 13 passed.

## Substitute red-phase evidence: mutants

Each mutant edits `crates/micold-core/src/worktree_parent.rs`, runs the tests, and is reverted.

| Mutant | Daemon tests (`mcp worktree_parent`) | Core unit tests |
|---|---|---|
| `record` ignores the chosen parent (`Some(_) if true => return`) | 9 of 13 FAILED (every test that reads a recorded link) | not run |
| `retire` never sets `removed` (`link.removed = false`) | survived (13 passed) | see below |
| `retire` keeps the deleted child's link entry | survived (13 passed) | see below |

The first survivor (`removed` never set) was also invisible to the core unit tests: the flag is
persisted but every read path also goes through the missing id. Added an assertion on the persisted
flag to `forgetting_a_child_drops_its_entries_and_a_parent_tombstones` (red evidence: with `link.removed = false`, 8 passed and 1 FAILED, that test; reverted).
The second survivor is killed by the same core unit test (8 passed, 1 FAILED:
`forgetting_a_child_drops_its_entries_and_a_parent_tombstones`).

## Daemon-wiring mutants (review B F3)

Each edit reverted after the run; `-p micold-daemon --test mcp worktree_parent`:

| Mutant | Result |
|---|---|
| `refresh_worktrees` never calls `reconcile_worktree_parents` (state.rs) | 2 FAILED: `the_first_refresh_mints_an_id_for_every_live_worktree_and_keeps_them`, `a_worktree_removed_outside_the_app_tombstones_its_children_at_the_next_refresh` |
| session rows lose the parent (mcp/tools.rs `session_row`) | 1 FAILED: `session_rows_carry_the_worktrees_parent_independent_of_origin` |
| `ops::delete_worktree` does not call `forget_worktree_parent` | survived (13 passed): the refresh that follows every delete reconciles the same way, so the explicit forget is an equivalent mutant at this surface; it keeps the maps current when the refresh is skipped |

## Milestone M1b (T030-T032, #1858): red against origin/main, green on the branch

Honest account: the M1b tests and the filter landed in one commit, so git history shows no
red-before-green. This section records the red run after the fact. Method: copy `origin/main`'s
`crates/micold-daemon/src/mcp/tools.rs` over the branch's, run each test of
`tests/mcp/mcp_worktree_parent_visibility.rs` (`scripts/build-lock.sh cargo test -p micold-daemon
--test mcp <name>`), restore the branch's file, run again.

| Test | On origin/main's `tools.rs` | On the branch |
|---|---|---|
| `a_worktree_with_a_parent_lists_itself_its_parent_siblings_and_children` | FAILED: left `[A,B,C,P,X,Y,default]`, right `[A,B,C,P]` | passed |
| `an_unparented_worktree_sees_itself_and_its_children` | FAILED: left `[A,B,C,P,X,Y,default]`, right `[X,Y]` | passed |
| `a_default_caller_sees_everything` | passed (guard: the unrestricted caller is unchanged, so it cannot be red) | passed |
| `every_tool_reports_an_out_of_scope_target_as_not_found` | FAILED: `get_session succeeded` for an out-of-scope session | passed |
| `a_message_to_an_out_of_scope_session_is_refused_while_the_parent_is_reachable` | FAILED: left `conflict`, right `not_found` | passed |
| `an_explicit_parent_outside_the_callers_set_is_invalid_input` | FAILED: `create_worktree succeeded` with `parent: default` | passed |
| `list_branches_does_not_name_a_worktree_the_caller_cannot_see` | FAILED: `checked_out_in` left `"X"`, right `null` | passed |

### FR-015, review B F4: the reason text names no hidden worktree (test first)

Two tests added before the fix, red on the branch as it was:

- `an_unavailable_reason_does_not_name_a_worktree_the_caller_cannot_see`: FAILED, `unavailable_reason`
  for branch X seen by A was `'X' is already checked out in the worktree 'X'.`, expected
  `'X' is already checked out in another worktree.`
- `a_create_worktree_conflict_does_not_name_a_worktree_the_caller_cannot_see`: FAILED, the
  `create_worktree` conflict message named worktree 'X' for A.

Fix: `Scope::explain` (tools.rs) replaces the holder with generic wording when it is outside the
scope; `describe_situation`, `describe_derived_collision`, `create_failure` and `list_branches` use
it. After the fix: `-p micold-daemon --test mcp worktree_parent` 22 passed (both new tests green,
the sibling case still named, `default` still sees the name).

## Milestone M2 (T015-T017, #1859): red with the M2 logic stubbed out, green on the branch

Honest account: the M2 tests (`crates/micold-client/tests/sidebar_parent.rs`) and the code landed
in one commit (`b733a25c6`), so git history shows no red-before-green. This section records the red
run after the fact (review B F1). Method: in the main checkout (a scratch worktree would have built
a private ~20 GB target directory, more than the free disk), stub out the M2 logic in
`crates/micold-client/src/features/worktree.rs` (`worktree_tags` pushes no `Tag::Parent`) and
`crates/micold-client/src/features/sidebar.rs` (`from_token` parses no `parent:`, `matches_filters`
ignores the parent dimension, `row_chips` adds no parent chip, `available_tag_filters` offers no
parent), run `cargo test -p micold-client --test main sidebar_parent`, restore both files, run
again. The new types (`TagFilter::Parent`, `RowChip::Parent`, `Tag::Parent`) stay so the tests
compile; each test is red on behaviour, not on a build error.

| Test | Stubbed | Branch |
|---|---|---|
| `a_worktree_with_a_parent_has_a_parent_tag_and_one_without_has_none` | FAILED: `tags("fix-c")` has no `Tag::Parent(sup)` | passed |
| `the_row_shows_the_parent_name_and_marks_a_removed_parent` | FAILED: `row_chips("fix-c")` has no `RowChip::Parent("sup")` | passed |
| `the_parent_filter_narrows_to_that_parents_direct_children` | FAILED: left all six worktrees, right `[feat-abc-1_a, fix-c]` | passed |
| `the_default_parent_is_a_valid_filter_and_a_removed_parent_is_its_own` | FAILED: left all six, right `[feat-abc-2_b]` | passed |
| `the_parent_filter_composes_with_the_issue_and_type_filters` | FAILED: left `[feat-abc-1_a, feat-abc-2_b]`, right `[feat-abc-1_a]` | passed |
| `two_parent_filters_show_either_parents_children` | FAILED: left all six, right `[feat-abc-1_a, fix-c, feat-abc-2_b]` | passed |
| `only_parents_that_have_children_are_offered` | FAILED: left `[]`, right `[default, old (removed), sup]` | passed |
| `renaming_the_parent_updates_the_label_and_keeps_order` | FAILED: no `RowChip::Parent("Supervisor")` (its order assertion is a guard and held) | passed |
| `the_launch_hook_names_a_live_parent` | FAILED: `parent:sup` is not a filter (Err) | passed |

Stubbed: 0 passed, 9 failed. Branch: 9 passed.

### Mutants

Each edit in `crates/micold-client/src/features/sidebar.rs`, reverted after the run:

| Mutant | Result |
|---|---|
| (a) `matches_filters` combines the parent and tag dimensions by OR when both are on (`by_parent \|\| by_tag`), against D8 | killed: 1 FAILED, `the_parent_filter_composes_with_the_issue_and_type_filters` (left `[feat-abc-1_a, fix-c, feat-abc-2_b]`, right `[feat-abc-1_a]`) |
| (b) `available_tag_filters` offers every worktree as a parent, children or not | killed: 1 FAILED, `only_parents_that_have_children_are_offered` (`plain`, `fix-c` and the other childless worktrees offered) |

No survivor, so no test was added.

## M3 (T023-T025, T033)

Honest account: `307e04e11` holds the test and the helper together, so git history shows no
red-before-green. Red runs recorded after the fact; the first review round found the fixture used
an invented `name` field, so the test was rebuilt on the real `list_worktrees` row shape
(`ref`, `display_name`, `branch`, `path`, `status`, `session_count`, `parent`, `parent_state`;
`tools.rs` `worktree_rows`) and the fixes below went test first.

### The original T023 cases against origin/main

`scripts/tests/supervisor-ownership.test.sh` as of `307e04e11`, run in a detached worktree of
`origin/main` (no `runs-of-parent.sh`, no `Parent` column, no ownership text): 25 cases, 24 FAILED
(helper missing: `No such file`; skill sections absent; the one pass is the usage-error case, which a
missing script also exits 2 on). On the branch: 25 passed.

### Review A F1-F6 and review B F2: test first

Rebuilt test (39 cases) run against the branch's old script, skill and `supervisor.sh`: 20 FAILED.

| Finding | Red on the old code | Green after |
|---|---|---|
| A F1: rows keyed by `ref`, not `name` | every list, check and orphans case: list printed `null`, `--check run-1` printed `refused: run-1 is not listed` | list, check, orphans print `ref` |
| A F3: `--check` given the ledger's `Worktree` path | `--check /work/proj/run-1` refused as not listed | accepted by ref or path; a display name is still not an id |
| A F2: orphan scan on a daemon-filtered list | skill lacked `worktrees-all.json` and `--orphans --rows`; filtered-list case documents that it shows no orphans | skill scans the unfiltered list |
| A F4: empty input and `{}` | exit 0 (want 2); `[1, 2]` gave raw jq exit | all exit 2 `unreadable` |
| A F5: `ledger set 12 Parent x` on an 8-column ledger | exit 0, wrote past the closing pipe | exit 2 naming the Parent column |
| A F6 / B F2: stray `,.` in the relay text | relay-text case failed | plain sentences; `parent and siblings` kept |

After: `bash scripts/tests/supervisor-ownership.test.sh` 39 cases, 0 failures; `supervisor.test.sh`
269 cases, 0 failures.

## Close: test-after debt (T034)

M1, M1b, M2 and M3 were test-after (see each milestone's account above). The close-unit TDD
verification (`verification.md`) verdict is FAIL on that evidence alone: no weakened or skipped test,
no HIGH smell. Core `worktree_parent.rs` was mutated (8 hand-made mutants, 4 killed, 4 judged
equivalent or dead code by reading). The debt is accepted for this spec; T035-T041 (coverage gaps)
stay open as follow-ups in autopilot.md.

## M4: adoption on the user's order (T042-T050, BUG-2600)

Honest account: not test-first. The production Rust of T044 to T047 was committed (`6eb523c`) before
T042 and T043 were written. The red runs below were made afterwards, by running the finished tests on
the old code.

### T042, T043: red on the code before the tool

The test files of `crates/micold-daemon/tests/mcp/` in a detached worktree of `2f28a1f` (the patched
spec, no code). One assertion was left out of that copy: it names `ConfirmOperation::AdoptWorktree`,
which `2f28a1f` does not have, so the file would not compile.
`cargo test -p micold-daemon --test mcp mcp_adopt_worktree`: 0 passed, 12 failed.

| Tests | Red |
|---|---|
| the refusals, the depth limit, no window open (3) | `invalid_input: unknown tool "adopt_worktree"` in place of the category wanted |
| the other 9, which wait for a prompt | no confirmation message within 5 s: no prompt is ever shown |

On the branch: 12 passed.

### T047: mutants for the catalog tests

Both edits in `Catalog::adopt_worktree` (`crates/micold-daemon/src/catalog.rs`), in one build, reverted
after it. Neither changes what the other's test reads.

| Mutant | Result |
|---|---|
| a failed write does not restore the links | killed: `a_failed_write_leaves_the_links_the_roles_and_the_depths_as_they_were` FAILED |
| a session of a moved worktree keeps its old depth | killed: `a_reload_keeps_the_moved_depths_and_the_roles_of_an_adopted_worktree` FAILED |

### The rest

T044 to T046, T048 and T050 have no red run of their own. Two existing contract tests failed on the
finished code and were changed on purpose: `mcp_tools_catalog` required that only destructive tools say
the user confirms (now also `adopt_worktree`), and `schema_hash` pins the protocol version (now 125).

### Review A round 1 fixes

| Behavior | Red |
|---|---|
| a session stores the depth its worktree has when it is recorded | before the fix: `a_session_whose_worktree_was_adopted_since_*` FAILED, depth 2 for 3 |
| a worktree created during an adoption stores its true depth and keeps the limit | the fix taken out of `record`: `a_worktree_placed_before_*` (4 for 3) and `a_create_whose_parent_is_adopted_meanwhile_*` (2 for 3) FAILED |
| the prompt carries directory names and tells the project root apart | no red run: the tests name types the code before did not have |

`mcp_binding_spawn` pins the tool list and lacked `adopt_worktree`; it was red on the branch.
