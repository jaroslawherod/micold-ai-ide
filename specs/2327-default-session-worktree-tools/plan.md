# Implementation Plan: Default session renames and deletes worktrees through the tool server

**Branch**: `feat/2327_constitution-let-a-default-project-root-session` | **Date**: 2026-12-10 |
**Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2327-default-session-worktree-tools/spec.md`

## Summary

A Default session (one in the project root) is refused `rename_worktree` and `delete_worktree` by a
single arm of the tool server's policy table, `policy::decide` in `micold-core`, which cites
Principle III. The change amends Principle III (3.0.0 → 3.1.0) so the tool server is a sanctioned
way to create, rename and delete a worktree from the project root, removes that arm so both tools
take the path a worktree caller takes (rename proceeds; delete waits for the user's confirmation
after every existing guard), replaces the tests that expect the refusal, adds integration tests
for the Default path through the running tool server, and updates the gate text and the agent-tools
user guide, and drops "a session running in the project root (Default) is refused" from the two
tools' agent-facing descriptions in the `tools/list` catalog. No input schema, protocol message,
storage or client change. Details: [research.md](research.md).

## Technical Context

**Language/Version**: Rust (stable, `rust-toolchain.toml`); Markdown for constitution and docs

**Primary Dependencies**: existing only: `micold-core` (`mcp::policy`), `micold-daemon` (`mcp::tools`,
`mcp::confirm`), tokio, serde_json. No new crate.

**Storage**: N/A (worktree records and the audit log already handle the operations)

**Testing**: `cargo test` via `mise run test-core` (policy unit tests) and
`scripts/build-lock.sh cargo test -p micold-daemon --test mcp` (tool-server integration tests,
real git repository, real TCP tool server); `mise run gate` before push

**Target Platform**: Linux daemon

**Project Type**: Rust workspace (core library + daemon) with a docs tree

**Performance Goals**: N/A (one fewer match arm)

**Constraints**: Order of checks unchanged: input → scope → policy → live-session guard →
confirmation → operation (034 `contracts/mcp-tools.md`); a request refused before confirmation
never shows a dialog (FR-005)

**Scale/Scope**: 1 production arm and 1 constant removed, 2 doc comments updated; ~5 tests
replaced, ~8 tests added; 4 Markdown files amended

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- [x] **I. Test-First (NON-NEGOTIABLE)**: PASS. The new policy unit tests (Default caller: rename
  `Proceed`, delete `Confirm(DeleteWorktree{..})` with the flags carried) and the Default-caller
  integration tests are written first and fail against today's `decide`; the arm is removed only
  then. The integration tests drive the real tool server and git (e2e clause).
- [x] **II. Multi-Session Support**: PASS. No new state; isolation unchanged. The live-session
  guard still protects sessions of the target worktree.
- [x] **III. Worktree Integration**: PASS **after the amendment this feature makes**. Today's text
  forbids exactly the behaviour FR-001/FR-002 require; the feature amends the principle first
  (FR-009, MINOR 3.1.0, per Governance) in the same change, so code and constitution agree at every
  merged commit. The amendment keeps the ban on any other means and the operation stays inside the
  application, which is what the principle protects. Recorded in Complexity Tracking.
- [x] **IV. Local-First Storage**: PASS. Nothing leaves the device.
- [x] **V. TypeScript + React Native Client, Rust Core**: PASS. Rust core only; no client or
  generated-type change.
- [x] **VI. Linux Daemons, Web Client Reach**: PASS. Daemon-only change; no browser code.
- [x] **VII. Documentation First-Class**: PASS. `docs/user-guide/agent-tools.md` is updated in the
  same change (FR-013).
- [x] **VIII. Reusable UI Component Foundation**: N/A. No UI.
- **Isolation & lifecycle gate**: PASS. The Default exception's new reach is covered by
  integration tests (FR-011, FR-014), and the gate text says so.

Post-design re-check: unchanged, all PASS (design adds no type, wire field or state).

## Project Structure

### Documentation (this feature)

```text
specs/2327-default-session-worktree-tools/
├── spec.md
├── plan.md                         # this file
├── research.md                     # R1–R7: what changes, what stays, why
├── data-model.md                   # policy decision table for the two tools
├── quickstart.md                   # how to verify
├── contracts/
│   └── default-worktree-tools.md   # rename_worktree / delete_worktree for a Default caller
└── tasks.md                        # next unit
```

### Source Code (repository root)

```text
crates/micold-core/src/mcp/policy.rs          # remove the Default arm and PRINCIPLE_III; doc comments of decide, the constant, Caller::location
crates/micold-core/src/mcp/tools.rs           # rename_worktree / delete_worktree descriptions: drop "(Default) is refused"
crates/micold-core/tests/mcp_policy.rs        # replace U106/U107 and the_default_refusal_names_rename_and_delete_and_not_create; module doc; FR-015a comments
crates/micold-core/tests/mcp_tools_catalog.rs # replace only_rename_and_delete_worktree_say_a_default_session_is_refused
crates/micold-daemon/src/mcp/tools.rs         # doc comments of delete_worktree / rename_worktree only
crates/micold-daemon/tests/mcp/mcp_lifecycle_tools.rs  # replace 2 refusal tests; add Default-caller tests
crates/micold-daemon/tests/mcp/mcp_create_worktree.rs  # replace a_default_session_is_still_refused_rename_after_creating
crates/micold-daemon/tests/mcp_audit_log.rs   # Default caller's delete and rename are audited
.specify/memory/constitution.md               # Principle III, its rationale, isolation gate, version
.specify/memory/constitution-history.md       # 3.1.0 entry
.specify/templates/plan-template.md           # checked; edited only if it restates the ban
docs/user-guide/agent-tools.md                # project-folder paragraph
```

**Structure Decision**: Existing crates and files only. The policy change sits in `micold-core`
(render-free, unit-tested by `mise run test-core`); the tool-server behaviour is proved in the
existing `mcp` integration-test binary of `micold-daemon`, whose `Fixture` already has worktrees
`b`, `c`, `d` (session records; `f.start` makes one live) and two Default sessions (`ROOT`, `DEFAULT_SHELL`).

## Design

### D1: Policy (FR-001, FR-002, FR-006, FR-007)

Delete the arm `Operation::RenameWorktree { .. } | Operation::DeleteWorktree { .. } if
caller.is_default() => refused(PRINCIPLE_III)` and the constant. Every other arm, and its order,
stays. Result table: [data-model.md](data-model.md). Update the doc comments that state the old
ban: `decide` (policy.rs:130), the removed constant's (policy.rs:104), and `Caller::location`
(policy.rs:23, "`Default` ... is what FR-015a restricts").

### D1b: Tool catalog (FR-006, FR-013)

In `crates/micold-core/src/mcp/tools.rs`, the `rename_worktree` description drops "A session
running in the project root (Default) is refused." and the `delete_worktree` description drops
"; a session running in the project root (Default) is refused". The agent reads these through
`tools/list`; the rest of each description stays. Only the description strings change, not the
input schemas.

### D2: Handlers (FR-003, FR-004, FR-005, FR-008)

No code change in `tools.rs`; only the doc comments of `delete_worktree` ("Principle III for a
Default caller, FR-015a") and `rename_worktree` ("policy (FR-015a)") are corrected. Guards and
order: research R2. Dialog: research R3. Audit: research R4.

### D3: Tests (FR-014, FR-015), written before D1

Unit (`crates/micold-core/tests/mcp_policy.rs`):

- U106′ A Default caller's `rename_worktree` is `Proceed`, as a worktree caller's.
- U107′ A Default caller's `delete_worktree` is `Confirm(DeleteWorktree { stop_sessions,
  delete_branch })` with both flags carried, equal to a worktree caller's decision; no refusal
  message names Principle III.
- Replaced: `the_default_refusal_names_rename_and_delete_and_not_create` (folded into U106′/U107′:
  a Default caller gets no refusal for create, rename or delete). The comments at
  `mcp_policy.rs` lines 6, 150, 269 and 527 that cite FR-015a's ban are reworded.
- Catalog (`crates/micold-core/tests/mcp_tools_catalog.rs`): replace
  `only_rename_and_delete_worktree_say_a_default_session_is_refused` with a test that no tool
  description says a Default session is refused (`"(Default) is refused"` appears in none).
- Existing U108-style check extended: every other operation's decision for a Default caller is
  unchanged (FR-007), by comparing against the worktree caller's for the session operations and
  `Proceed` for `create_worktree`.

Integration (`mcp_lifecycle_tools.rs`, real tool server, `ROOT` as the Default caller):

1. Delete `d` from `ROOT`, window allows → success, `d`'s folder gone, worktree gone from the
   catalog every window sees, branch deleted (US1 s1, FR-001).
2. Same, window declines → `refused_by_policy` (declined by the user), `d` untouched; no window →
   `needs_confirmation`, `d` untouched (US1 s2, FR-003).
3. Delete `c` with `IN_C` started (live) from `ROOT` without `stop_sessions` → conflict naming the sessions,
   no prompt counted, `c` untouched (US1 s3, FR-005).
4. Delete `default` from `ROOT` → `invalid_input`, no prompt (US1 s4).
5. Rename `b` from `ROOT` → success without a prompt, display name changed, folder and branch
   unchanged (US2 s1); rename `default` or empty name → refused as for any caller (US2 s2).
6. `ROOT` and `DEFAULT_SHELL` both delete `d`; first allowed → one removal, second `not_found`
   (edge case, FR-014).
7. Delete a worktree with no recorded parent from `ROOT`: the test adds one with `add_worktree`
   and calls no `record_worktree_parent` for it (the fixture's `c` and `d` both have parent `b`,
   so test 1 already covers a parent that is not the caller) → the same dialog, and removal on
   allow (US1 s5, FR-016). May share test 1's body via a helper.

Replaced: `a_default_session_is_refused_rename_worktree`, `a_default_session_is_refused_delete_worktree`
(by 5 and 1–2), `a_default_session_is_still_refused_rename_after_creating` (by: a Default session
renames the worktree it just created). Audit (`mcp_audit_log.rs`): a Default caller's allowed
delete and rename each write one audit line naming the caller and target (FR-008).

### D4: Constitution and docs (FR-009 to FR-013)

Text changes per research R7. The amended exception bullet in Principle III, in substance:

> **Exception — creating, renaming and deleting a worktree through the application's tool
> server.** A Default session MAY create, rename and delete a worktree by calling the
> application's own agent tool server (`create_worktree`, `rename_worktree`, `delete_worktree`),
> because each call is the application performing the operation on the session's behalf after its
> own checks — and, for deletion, after the user confirms it — exactly as the corresponding dialog
> would. A Default session MUST NOT create, rename or remove a worktree by any other means (a
> `git worktree` command, a script, a file operation), and MUST NOT modify a worktree in any other
> way.

The rationale's last sentences become: the tool server keeps the lifecycle inside the application,
where the deletion dialog lets the user approve each removal, so a Default session that hands work
to worktrees can also rename and clean them up without manual steps. The isolation & lifecycle
gate names "the project-root (Default) session exception, including creating, renaming and
deleting worktrees through the tool server". Version line: `3.1.0`, Last Amended: the merge date.

## Milestone shape (for the tasks unit)

One milestone fits a day: tests first (D3), then D1 and D2 comments, then D4, then `mise run gate`.
Constitution and code change land in the same PR so no merged commit contradicts the other.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| Principle III (3.0.0) forbids a Default session to rename or remove a worktree "by any means, the tool server included" | The issue's goal: a supervisor in the Default session must clean up its finished worktrees; the ban leaves that to the user by hand | Running the supervisor in a worktree instead: it would host sessions in a location it may then delete, and the issue asks for the project root. The amendment is made under Governance (rationale, review, MINOR bump), not bypassed |
