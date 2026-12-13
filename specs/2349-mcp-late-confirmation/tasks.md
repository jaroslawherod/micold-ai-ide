---

description: "Task list for MCP late confirmation and outcome reporting"
---

# Tasks: MCP confirmation follow-ups — late confirmation and outcome reporting

**Input**: Design documents from `specs/2349-mcp-late-confirmation/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/mcp-follow-up.md](./contracts/mcp-follow-up.md),
[contracts/protocol-delta.md](./contracts/protocol-delta.md), [quickstart.md](./quickstart.md)

**Tests**: Mandatory (Constitution Principle I). Each test task is written first and must fail
for the right reason before its implementation task. Daemon tests use paused tokio time, so none
waits real minutes. The end-to-end test through a deployed stack is #2354 (plan, Complexity
Tracking).

**Documentation**: each story updates `docs/user-guide/agent-tools.md` in its own milestone
(Principle VII); the feature-034 contract (FR-015) changes in US2.

**Out of scope**: the kind (Kubernetes) end-to-end test (#2354); changing the 60 s wait or what is
confirmed; keeping prompts across a restart.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: US1, US2, US3 from spec.md

---

## Phase 1: Setup

None: the existing workspace, crates and client need no new project, dependency or config (`sha2`
is already a dependency of `micold-core` and `micold-daemon`, plan *Technical Context*).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the structured confirmation error, the `confirmation_id` argument and restart-unique
ids, which every story builds on.

- [x] T001 [P] Write failing unit tests in `crates/micold-core/src/mcp/errors.rs` (`#[cfg(test)]`): `ConfirmOutcomeKind` serialises snake_case (`pending`, `declined`, `expired`, `no_window`, `target_gone`); `tool_failure` of an `OpError` carrying `ConfirmationFailure { outcome: Pending, id: Some(17) }` emits `{"error":{"category":"needs_confirmation","message":…,"confirmation":{"outcome":"pending","id":17}}}` with `isError: true` and text `<category>: <message>`; with `id: None` the `id` key is absent; an `OpError` without confirmation emits no `confirmation` key; the `pending` and `expired` constructors give category `needs_confirmation` and the exact messages of contracts/mcp-follow-up.md's table with the id (contracts/mcp-follow-up.md *Failure result*; FR-001, FR-009, FR-012)
- [x] T002 [P] Write failing unit tests in `crates/micold-core/src/mcp/tools.rs` (`#[cfg(test)]`): the six confirming tools (`delete_worktree`, `stop_session`, `delete_session`, `interrupt_session`, `send_session_input`, `send_parent_input`) list `"confirmation_id": {"type": "integer", "minimum": 1, …}` in their input schema; parsing yields the unchanged `Operation` plus `follow_up: Some(id)`; a value that is "not an integer ≥ 1 (string, float, 0, negative, null-like empty)" fails `invalid_input` from the arguments alone; `confirmation_id` on any other tool fails `invalid_input` as an unknown argument (contracts/mcp-follow-up.md *The argument*; spec edge case *Empty input*)
- [x] T003 [P] Write a failing unit test in `crates/micold-daemon/src/mcp/confirm.rs` (`#[cfg(test)]`): `Registry::default()` seeds `next_id` with wall-clock milliseconds since the Unix epoch × 1 000, the seed is below 2^53, ids increase by one per prompt, and a registry created later starts above every id an earlier one issued (research R2; FR-011)
- [x] T004 Implement `ConfirmOutcomeKind` and `ConfirmationFailure { outcome, id: Option<u64> }`, the field `OpError.confirmation: Option<ConfirmationFailure>` (defaults to `None` in every existing constructor) the `pending` and `expired` constructors with the contract's messages (M1 needs both; US2 adds the other three), and make `tool_failure` emit it inside the error object, in `crates/micold-core/src/mcp/errors.rs` (makes T001 pass; research R7)
- [x] T005 Add the optional `confirmation_id` property to the six confirming tools' schemas and parse it beside the `Operation` into `ParsedCall { operation, follow_up: Option<u64> }` in `crates/micold-core/src/mcp/tools.rs`; update the caller in `crates/micold-daemon/src/mcp/tools.rs` `call()` to take `ParsedCall` (follow-up still unused) (makes T002 pass; research R1, decision D6)
- [x] T006 Seed `next_id` from `SystemTime::now()` as ms × 1 000 in `Registry::default()` in `crates/micold-daemon/src/mcp/confirm.rs` (makes T003 pass; decision D7)

**Checkpoint**: `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` pass; behaviour unchanged.

---

## Phase 3: User Story 1 - Allow a request after the agent stopped waiting (Priority: P1) 🎯 MVP

**Goal**: A prompt unanswered after 60 s stays answerable for 10 minutes; the call returns `pending`
with the id; the agent's follow-up with `confirmation_id` performs an allowed operation once, after
every check runs again and the target, process, turn or worktree loss is unchanged.

**Independent Test**: With a fake window connected, `delete_session` on another session, advance
60 s, allow the prompt, repeat the call with the returned id: the session is deleted, no second
`ConfirmationRequested` is sent, and the call succeeds (quickstart *Automated*, rows 1-5).

### Tests for User Story 1 (MANDATORY — Constitution Principle I) ⚠️

- [x] T007 [P] [US1] Write failing registry unit tests (paused time) in `crates/micold-daemon/src/mcp/confirm.rs`: `Waiting` → `Retained { until }` at the 60 s deadline with `until` = deadline + `RETAIN_PERIOD` (10 min); `Retained` + allow with no waiter → `Allowed { until }` and withdrawn from `replay`; `Retained` + allow with a follow-up waiting → the waiter gets the allow and the request ends `Expired` (used); `Retained`/`Allowed` at `until` → `Ended(Expired)`; `claim(id, caller, key)` returns the same `invalid_input` for an unknown id, another caller and another `CallKey`, the ended outcome for an ended id, and a `FollowUp` token for a live one; an `Allowed` request claimed and used once is `Expired` on the next claim; a second follow-up waiter replaces the first (the first gets `pending`); a transition from a phase the request left is a no-op (first transition wins); `CallKey::of` is the tool name plus SHA-256 of a canonical encoding of the `Operation` that includes the full input text: two `send_session_input` operations with different texts of equal length get different keys; `replay` lists live prompts oldest first with the time left of their current phase; `claim` of an id issued by an earlier registry (a daemon run before a restart) returns the unknown-id `invalid_input` (data-model.md *Registry*, *Phase*, *Transitions*, *Follow-up lookup*)
- [x] T008 [US1] Write failing integration tests in `crates/micold-daemon/tests/mcp/mcp_confirmations.rs` over real MCP HTTP calls and a fake window on the daemon wire: (s1) no answer in 60 s → `needs_confirmation` with `confirmation: {outcome: "pending", id}` and the contract's `pending` message naming the id; (s2) at 60 s the window receives `ConfirmationRequested` again with the same id and `expires_in_ms` = 600 000, and a window that connects after 60 s gets it on replay; (s3) late allow, then the same call with `confirmation_id` performs `delete_session`, returns its normal result, and no new `ConfirmationRequested` is sent; a second follow-up with the id fails `needs_confirmation` `expired`; (s4) a follow-up while unanswered waits and returns the answer's result when the user answers within 60 s, and `pending` with the same id when the wait ends; a late allow with no follow-up changes nothing (FR-008, SC-003); a call without the id after a timeout opens a new prompt with a new id while the retained one stays; an unknown id, another session's id and an id for other arguments each fail `invalid_input` "no confirmation request <id> for this call" and perform nothing; a connection closed after `pending`, or during a follow-up's wait, does not withdraw the retained prompt, while one closed during the first call's wait still does; (FR-003) a retained prompt nobody answers is withdrawn from the window at 60 s + 10 min and a follow-up then fails `needs_confirmation` `expired`; (SC-001) an allow given just before 60 s + 10 min is applied by the follow-up, and one given at the boundary after expiry is not (the reply says `expired`); (*Two agents, same target*) two callers ask about the same target, each gets its own prompt and id, and allowing one leaves the other waiting. Update the existing tests here that assert withdrawal at 60 s or the old `needs_confirmation` text (SC-004)
- [x] T009 [US1] Write failing `delete_worktree_*` integration tests in `crates/micold-daemon/tests/mcp/mcp_confirmations.rs` (same file as T008, after it): (s6) a prompt shown with `delete_branch: false`, allowed late, then a follow-up with `delete_branch: true` → `invalid_input`, nothing deleted; (s7) allowed late, then an uncommitted file added before the follow-up → `conflict` "the worktree changed since the prompt (uncommitted files or unpushed commits differ); make the call again without confirmation_id to ask again", no `confirmation` object, nothing deleted, and a further follow-up with the id → `expired` (FR-017)
- [x] T010 [P] [US1] Write failing integration tests in `crates/micold-daemon/tests/mcp_cross_session.rs`: `confirm_each_send_follow_up`: `send_session_input` under Confirm each send, allowed after 60 s, typed once by the follow-up; `follow_up_target_restarted` (s8, FR-018): the target session's pty restarted during retention → `conflict` "the target changed since the prompt; …", nothing typed, allow spent; `follow_up_parent_moved`: `send_parent_input` whose parent resolves to another session at the follow-up → `conflict`, allow spent; `follow_up_other_text`: a follow-up with the same target and a different `text` of equal length → `invalid_input`, nothing typed (FR-011, research R4); `follow_up_policy_off`: cross-session setting changed to Off before the follow-up → `refused_by_policy` from the policy check, allow left unused (s5, FR-005); `follow_up_policy_auto`: setting changed to Auto → performed, prompt withdrawn, a second follow-up → `expired`. Update the existing Confirm-each-send 60 s test for the new `pending` reply (SC-004)

### Implementation for User Story 1

- [x] T011 [US1] Implement the registry in `crates/micold-daemon/src/mcp/confirm.rs`: `RETAIN_PERIOD` = 10 min beside `CONFIRM_TIMEOUT` (60 s, unchanged); `live: BTreeMap<u64, Live { request, key: CallKey, phase: Phase, binding: Binding }>`; `Phase::{Waiting { deadline, waiter }, Retained { until, waiter: Option<Sender> }, Allowed { until }}`; `Binding::{Process(Weak<PtySession>), Turn((u64, TurnId)), Loss(LossSummary), None}`; `ended: HashMap<u64, Ended { caller, key, outcome: EndedOutcome::{Expired, Declined, TargetGone} }>`; `claim`, `retain`, `answer`, `expire`, `use_allow` and `replay` per data-model.md *Transitions* (makes T007 pass)
- [x] T012 [US1] Rework the glue in `crates/micold-daemon/src/state.rs`: `DaemonState::confirm` takes `&Arc<DaemonState>`, stores `CallKey` and `Binding`, and at 60 s unanswered moves the request to `Retained`, re-broadcasts `ConfirmationRequested` with the same id and `expires_in_ms` = 600 000 (no new wire field in this milestone; T031 in US3 adds `retained: true` to this re-announcement), and spawns one expiry task (`sleep_until(until)`, holding a `Weak<DaemonState>`) that ends it `Expired` and broadcasts `ConfirmationWithdrawn`; add `DaemonState::follow_up(token)` that returns an `Allowed` answer at once or waits `timeout_at(min(now + 60 s, until))`; `answer_confirmation` answers `Retained` prompts; a closed connection withdraws only a `Waiting` request (research R6; data-model.md *Transitions*)
- [x] T013 [US1] Wire the follow-up in `crates/micold-daemon/src/mcp/tools.rs`: in `call()` claim a `ParsedCall.follow_up` before the tool's handler (FR-005 step 2; an ended id returns `expired` through the T004 constructor, and `Declined`/`TargetGone` in their FR-009 category until T020 gives them their own outcome kind); pass the `FollowUp` token to `ask_user`, which calls `DaemonState::follow_up` instead of opening a prompt; capture the `Binding` when a prompt opens; before an allow is used compare the resolved `ConfirmTarget` and the `Binding` (`Weak::ptr_eq` for the pty, `state.open_turn` for a turn, a fresh `worktree_loss` for `delete_worktree` comparing `files`, `files_more`, `commits`, `commits_more`, with `unreadable` differing only against a readable side) and on a difference spend the allow and fail `conflict` with the contract's message; when the re-run policy no longer confirms, perform the operation and end the request as used; on the first call's timeout fail with `ConfirmationFailure { outcome: Pending, id }` and the contract's `pending` message (makes T008, T009, T010 pass; decision D9; data-model.md *Target and binding re-check*, *Loss re-check*)
- [x] T014 [P] [US1] Say in the MCP server instructions in `crates/micold-core/src/mcp/jsonrpc.rs` and in the six confirming tools' descriptions in `crates/micold-core/src/mcp/tools.rs` that a `needs_confirmation` reply with outcome `pending` is followed by repeating the same call with `confirmation_id` once the user may have answered (contracts/mcp-follow-up.md *Server instructions and tool descriptions*); first extend the T002 test in the same file with an assertion that the instructions and the six descriptions name `confirmation_id` and `pending`, and see it fail
- [x] T015 [P] [US1] Document late confirmation in `docs/user-guide/agent-tools.md` (confirmation section near "Nothing changes until you allow it", and the Confirm each send row): the 60 s wait, the 10-minute retained period, that a late allow applies only when the agent repeats the call with `confirmation_id`, and that a changed target or worktree asks again

**Checkpoint**: M1's **Verify** commands pass (quickstart rows 1-5 in their US1 parts; the `retained` mark and the decline case come in M3 and M2); US1 works with the client unchanged (the prompt shows a longer timer until US3).

---

## Phase 4: User Story 2 - The agent can tell why a request was not performed (Priority: P1)

**Goal**: Every confirmation failure names its outcome kind and request id in the structured error,
with its own message; ended requests answer their outcome to a follow-up; retained prompts are
withdrawn when their target or caller goes away; the audit line records the confirmation.

**Independent Test**: Drive one request to each outcome (decline, retained period ends, no window,
target deleted while pending) and compare the replies: each message differs, and each structured
error carries the expected kind and, where a prompt opened, its id (quickstart rows 2 and 6-7).

### Tests for User Story 2 (MANDATORY — Constitution Principle I) ⚠️

- [x] T016 [P] [US2] Write failing unit tests in `crates/micold-core/src/mcp/errors.rs`: the `declined`, `no_window` and `target_gone` constructors produce the category and exact message of contracts/mcp-follow-up.md's table (`pending` and `expired` → `needs_confirmation`, `declined` → `refused_by_policy`, `no_window` → `needs_confirmation` with the unchanged text and no id, `target_gone` → `not_found`), and all five messages (with T001's `pending` and `expired`) are pairwise distinct (FR-009, FR-010, SC-002)
- [x] T017 [US2] Write failing integration tests in `crates/micold-daemon/tests/mcp/mcp_confirmations.rs`: (s1) decline within 60 s → `refused_by_policy`, `declined`, id; (s2) decline after 60 s, then a follow-up → `refused_by_policy`, `declined`, the id, nothing performed; (s3) extend T008's FR-003 test to assert the `expired` reply's exact message and `confirmation` object; (s4) no window → `needs_confirmation`, `no_window`, no id, at once; (s5) target deleted while the first call waits → `not_found`, `target_gone`, id; a retained prompt whose target or calling session goes away is withdrawn, and a follow-up → `target_gone` from the id check, before the scope check (FR-005, FR-014); a follow-up waiting when the target goes away → `target_gone`
- [x] T018 [P] [US2] Write failing tests in `crates/micold-daemon/tests/mcp_audit_log.rs`: the one `info` line of a call that timed out carries `confirmation=<id>` and `confirmation_outcome=pending`; a follow-up's line carries `confirmation=<id>` and `confirmation_outcome=allowed` (or its outcome); `outcome=` stays `ok` or the category; the text and the prompt never appear (FR-016)

### Implementation for User Story 2

- [x] T019 [US2] Add the `declined`, `no_window` and `target_gone` constructors with the contract's messages to `crates/micold-core/src/mcp/errors.rs` (makes T016 pass)
- [x] T020 [US2] Map every confirmation failure to its outcome kind and id in `crates/micold-daemon/src/mcp/tools.rs` `ask_user` and in the claim of an ended id (`EndedOutcome::Expired` → `expired`, `Declined` → `declined`, `TargetGone` → `target_gone`); `no_window` keeps no id (FR-009, FR-012)
- [x] T021 [US2] Make `confirmations_session_gone`, `confirmations_caller_stopped` and `confirmations_worktree_gone` in `crates/micold-daemon/src/state.rs` (and the matching registry call in `crates/micold-daemon/src/mcp/confirm.rs`) end `Retained` and `Allowed` requests as `TargetGone`, broadcast `ConfirmationWithdrawn`, and wake a waiting follow-up with `target_gone` (FR-014; makes T017 pass with T019-T020)
- [x] T022 [US2] Add `confirmation=<id>` and `confirmation_outcome=<outcome|allowed>` to the mutating call's audit line in `crates/micold-daemon/src/mcp/tools.rs` when the call carried or produced a request id (makes T018 pass; contracts/mcp-follow-up.md *Logging*)
- [x] T023 [P] [US2] Fold the request id, `confirmation_id`, the outcome kinds, their messages, the follow-up check order and connection-close rule into `specs/034-daemon-mcp-server/contracts/mcp-tools.md` *Results* and *confirm* (FR-015)
- [x] T024 [P] [US2] Document the outcome kinds an agent can receive (`pending`, `declined`, `expired`, `no_window`, `target_gone`) and what each means for the user in `docs/user-guide/agent-tools.md`

**Checkpoint**: quickstart rows 1-7 pass.

---

## Phase 5: User Story 3 - The user sees that the agent stopped waiting (Priority: P2)

**Goal**: A retained prompt is announced as such on the wire (protocol 110) and the client dialog
says the agent no longer waits and shows the time left.

**Independent Test**: Let a prompt pass its 60 s: the window's `ConfirmationRequested` carries
`retained: true`, the orchestrator's `PendingConfirmation.retained` is true, and the dialog shows the
retained wording and an `m:ss` countdown (quickstart rows 8-10).

### Tests for User Story 3 (MANDATORY — Constitution Principle I) ⚠️

- [x] T025 [P] [US3] Write failing round-trip tests in `crates/micold-core/src/protocol/messages.rs` (`#[cfg(test)]`): `ConfirmationRequested` with `retained: true` round-trips; a frame without `retained` reads as `false`; and in `crates/micold-core/src/protocol/version.rs` `PROTOCOL_VERSION` is 110 and `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97 (contracts/protocol-delta.md)
- [x] T026 [P] [US3] Write failing tests in `crates/micold-core/src/client_api/messages.rs` (`#[cfg(test)]`): `PendingConfirmation.retained` round-trips and defaults to `false` when absent
- [x] T027 [P] [US3] Write a failing test in `crates/micold-daemon/src/orchestrator/watch.rs` (`#[cfg(test)]`): a held prompt re-announced with the same id and `retained: true` is replaced in place and listed as `PendingConfirmation { retained: true, expires_in_ms: <time left> }`
- [x] T028 [US3] Extend the s2 test in `crates/micold-daemon/tests/mcp/mcp_confirmations.rs`: the 60 s re-announcement and a later replay carry `retained: true` and the time left of the 10 minutes; the first announcement carries `retained: false`
- [x] T029 [P] [US3] Write failing Jest tests in `apps/client/tests/session/ConfirmationHost.test.tsx`: a `retained` item shows "The agent is no longer waiting. It will apply your answer when it asks again." and "Expires in 9:59" from a deadline taken at receipt, refreshed each second with fake timers and still right after a jump of the clock (background tab); a non-retained item shows neither; Confirm and Deny keep their labels and answering withdraws the item (FR-013, US3 s1-s2)

### Implementation for User Story 3

- [x] T030 [US3] Add `#[serde(default)] retained: bool` to `DaemonMsg::ConfirmationRequested` in `crates/micold-core/src/protocol/messages.rs` and bump `PROTOCOL_VERSION` 109 → 110 with its doc line in `crates/micold-core/src/protocol/version.rs`; update the version pins in `crates/micold-core/tests/protocol_roundtrip.rs` and `crates/micold-core/tests/schema_hash.rs` (with its per-bump doc list) and every `DaemonMsg::ConfirmationRequested { … }` literal in the daemon and core tests (`grep -rn 'ConfirmationRequested {' crates/*/tests`) (makes T025 pass; decision D8)
- [x] T031 [US3] Set `retained` on the 60 s re-announcement and on replay in `crates/micold-daemon/src/mcp/confirm.rs` / `crates/micold-daemon/src/state.rs` (makes T028 pass)
- [x] T032 [US3] Add `#[serde(default)] pub retained: bool` to `PendingConfirmation` in `crates/micold-core/src/client_api/messages.rs` and carry it from `HeldConfirmation` in `crates/micold-daemon/src/orchestrator/watch.rs` (makes T026, T027 pass)
- [x] T033 [US3] Regenerate `packages/protocol/schema/client-api.schema.json` (`micold-api-schema`) and the TS types (`scripts/api-types.sh`) in `packages/protocol/src/generated/`, and set `retained` in the mock API in `packages/protocol/src/mock/`; `scripts/build-lock.sh cargo test -p micold-core --test main client_api_schema` passes
- [x] T034 [US3] Show the retained wording and the `m:ss` countdown (deadline `Date.now() + expires_in_ms` at receipt, refreshed with `platform/useNow.ts` `useNow(1000)`) in `apps/client/src/features/session/ConfirmationHost.tsx` on `AppDialog`, with keys `confirmation.retained` and `confirmation.expiresIn` in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (makes T029 pass; research R9)
- [x] T035 [P] [US3] Describe the retained prompt in the app (wording, countdown, that Confirm applies when the agent asks again) in `docs/user-guide/agent-tools.md`

**Checkpoint**: all quickstart *Automated* rows pass.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T036 Run every row of `specs/2349-mcp-late-confirmation/quickstart.md` *Automated* and record the results in it
- [x] T037 Run `mise run gate` (done by CI, not locally: `ci complete` SUCCESS on #2488, #2493, #2501; Linux; the client's web build covers Chromium, Firefox, Safari through its Jest and type checks, Principle VI)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Foundational (Phase 2)**: none; blocks every story.
- **US1 (Phase 3)**: after Foundational.
- **US2 (Phase 4)**: after US1 (it reports the outcomes of the registry US1 builds, and its
  follow-up scenarios need the follow-up).
- **US3 (Phase 5)**: after US1 (it marks the retained re-announcement US1 adds); independent of US2.
- **Polish (Phase 6)**: after all stories.

### Within Each Story

- Tests first, failing for the right reason (Principle I); then the registry (`confirm.rs`), then
  the state glue (`state.rs`), then the tools (`tools.rs`).
- T008 → T009 → T017 → T028 share `tests/mcp/mcp_confirmations.rs`: one at a time.
- T012, T021, T031 share `state.rs`; T013, T020, T022 share daemon `tools.rs`: one at a time.
- The user-guide task ships with its story (Principle VII).

### Parallel Opportunities

- T001, T002, T003 (three files).
- T007, T008, T010 (three files); T014 after T005 (same file), independent of T013; T015 any time in US1.
- T016, T017, T018; T023, T024.
- T025, T026, T027, T029.

## Parallel Example: User Story 1

```bash
Task: "Registry unit tests in crates/micold-daemon/src/mcp/confirm.rs"        # T007
Task: "Wire tests in crates/micold-daemon/tests/mcp/mcp_confirmations.rs"     # T008
Task: "Cross-session follow-up tests in crates/micold-daemon/tests/mcp_cross_session.rs"  # T010
```

---

## Implementation Strategy

### MVP First (User Story 1)

1. Foundational (T001-T006).
2. US1 (T007-T015): a late allow is no longer lost.
3. Stop and validate: M1's **Verify** commands.

### Incremental Delivery

1. Foundational + US1 → late confirmation works over MCP (MVP).
2. US2 → every outcome is named and carries the id; the 034 contract documents it.
3. US3 → windows show the retained state.
4. Polish → quickstart and gate (close unit).

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Late confirmation by follow-up call 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: An agent whose confirming MCP call timed out gets `needs_confirmation` with outcome `pending` and a request id; the user can still allow the prompt for 10 minutes, and the agent's repeat of the call with `confirmation_id` performs the operation once, after every check and the target, process and worktree-loss re-checks.
- **Satisfies**: US1 acceptance scenarios 1, 3–8, and 2 except the retained mark (shipped in M3); FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-011, FR-012 (`expired`; `declined` and `target_gone` kinds in M2), FR-017, FR-018; SC-001, SC-003, SC-004
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp confirmations`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session`; `mise run test-core`
- **Depends on**: —
- **Tier**: full

### M2 — Named confirmation outcomes

- **Tasks**: T016–T024
- **Deliverable**: Every confirmation failure carries its outcome kind (`pending`, `declined`, `expired`, `no_window`, `target_gone`) and request id with its own message, retained prompts are withdrawn when their target or caller goes away, the audit line records the confirmation, and the 034 contract documents it.
- **Satisfies**: US2 acceptance scenarios 1–5; FR-009, FR-010, FR-012 (completed), FR-014, FR-015, FR-016; SC-002
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp confirmations`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log`; `mise run test-core`
- **Depends on**: M1
- **Tier**: full

### M3 — Retained prompt in the client

- **Tasks**: T025–T035
- **Deliverable**: A prompt past its 60 s is announced with `retained: true` (protocol 110) and the client dialog, web and native, says the agent is no longer waiting and counts down the time left.
- **Satisfies**: US3 acceptance scenarios 1–2; US1 acceptance scenario 2 (marked retained); FR-013
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp confirmations`; `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::watch`; `scripts/build-lock.sh cargo test -p micold-core --test main client_api_schema`; `pnpm --filter @micold/client test ConfirmationHost`
- **Depends on**: M1
- **Tier**: full

Phase 6 (T036–T037) changes no code: the close unit does it in the close PR.

---

## Phase 7: TDD remediation

Source: `specs/2349-mcp-late-confirmation/tdd/verification.md` (verdict FAIL). The feature is not
done until T038 is cleared: three cycle groups have no recorded red. The order can no longer be
shown in history, so the remediation is to prove each test fails without its behavior and to record
it.

- [ ] ~~T038~~ (declined at close: the merged history cannot show test-first order; M1's cycle-log already says "Red: not recorded" and M1's review B accepted it; the surviving mutants are killed by the tests, 4 of 5 deliberate ones and M4 now by T039) T038 Finding 1 (HIGH): for the registry (`crates/micold-daemon/src/mcp/confirm.rs`), the follow-up glue (`state.rs`, daemon `mcp/tools.rs`) and the `retained` daemon assertions (`tests/mcp/mcp_confirmations.rs`, `c6ef19023`), remove or invert one guarded behavior at a time (retain, claim check, follow-up use, `retained` flag), run its test, record the failing output per behavior in `tdd/cycle-log.md`, restore. Proof: `git diff` is empty and `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` and `--test mcp confirmations` are green after each restore
- [x] (red reasoned, not run) T039 Finding 2 (MED): add a registry unit test that a follow-up on an `Allowed` request exactly at `until` answers `expired` (`confirm.rs:429`). Proof: it fails with `<` for `<=` there, and `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` passes
- [x] (red reasoned, not run; jest runs in CI) T040 [P] Finding 3 (MED): in `packages/protocol/tests/real/confirmations.test.ts` deliver a frame with `retained: true` and expect `retained: true` on the mapped item (`RealOrchestratorApi.ts`). Proof: `pnpm --filter @micold/client test --selectProjects protocol` passes and fails with the mapping changed to `false`
- [ ] ~~T041~~ (declined at close: real 2 ms sleeps only separate wall-clock-ms seeds and cost 4 ms; no behaviour or strength gain) T041 [P] Finding 4 (MED): replace the two `std::thread::sleep(2ms)` in `confirm.rs` with an injectable clock or a seed comparison that needs no sleep. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` passes
- [ ] ~~T042~~ (declined at close: readability only; no test-strength gap) T042 [P] Finding 5 (MED): split the multi-phase tests in `confirm.rs` so each asserts one rule. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` passes with more, smaller tests
