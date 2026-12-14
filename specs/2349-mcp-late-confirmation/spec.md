# Feature Specification: MCP confirmation follow-ups — late confirmation and outcome reporting

**Feature Branch**: `fix/2349_web-client-mcp-confirmation-follow-ups-late`

**Created**: 2026-12-10

**Status**: Closed 2026-12-13 — shipped in PRs #2355, #2488, #2493, #2501, #2509

**Input**: Issue #2349 "Web client: MCP confirmation follow-ups (late confirm, denied/expired
reporting, kind e2e)". Follow-up to #2284 (fixed in #2325: the web client shows the MCP
confirmation with Confirm and Deny, and the answer reaches the daemon). Missing: (1) late
confirmation: confirming after the tool call's 60 s wait still applies the operation, or the tool
call reports a pending request id the agent can poll once; (2) denied/expired reporting, clearly
reported to the agent (the daemon's own 60 s timeout and deny/expired result unchanged); (3) a kind
end-to-end test, split to #2354. Labels at entry: bug (switched to feature).

Extends feature 034 (`specs/034-daemon-mcp-server`, FR-013, FR-014 and
[contracts/mcp-tools.md](../034-daemon-mcp-server/contracts/mcp-tools.md) *confirm*).

## Clarifications

### Session 2026-12-10

- Q: How is a confirmation given after the tool call stopped waiting handled? → A: The timeout
  reply carries the request id; the prompt stays answerable for a retained period after the
  unchanged 60 s wait; the agent asks once for the outcome with that id. _(decided by user)_
- Q: Are a denied and an expired request reported distinctly to the agent? → A: Yes: a distinct
  message per outcome, and the request id and the outcome kind in the structured result.
  _(decided by user)_
- Q: Is the kind end-to-end test in scope? → A: No, split to #2354. _(decided by user)_
- Q: The waiting tool call has returned by the time a late answer comes. Does the late "Allow"
  perform the operation by itself, or does the agent's follow-up call perform it? → A: The
  follow-up call performs it, after every check of the original call runs again; a late "Allow"
  on its own changes nothing. _(agent-resolved: the contract's check order "policy → state
  conflicts → confirmation → effect" (contracts/mcp-tools.md) must hold at the moment of the
  effect, the operation's result can only reach the agent as a tool-call reply, and an operation
  performed with no caller waiting would also contradict "a failure changes nothing" for an agent
  that has moved on)_
- Q: How long does a prompt stay answerable after the 60 s wait, and what is the follow-up? → A:
  10 minutes (one constant); the follow-up is the same tool call with the same arguments plus the
  request id, and it waits up to 60 s for an unanswered prompt. _(agent-resolved: the user's
  decision above fixes a retained period and a single follow-up by id; 10 minutes is the repo's
  existing expiry for a pending user action (specs/1733-always-authenticated-access/spec.md#FR-005,
  specs/1951-local-mode/spec.md#FR-010); the tool list in
  specs/034-daemon-mcp-server/contracts/mcp-tools.md has no polling tool, and a repeat of the same
  call reruns its checks in the contract's order; the 60 s follow-up wait is the unchanged
  confirmation wait of that contract's **confirm**)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Allow a request after the agent stopped waiting (Priority: P1)

An agent asks to delete a worktree (or stop, interrupt, delete or type into another session). The
user is away from the window for more than 60 seconds. The agent's call returns "needs
confirmation" with the request's id and the note that the user can still answer. The prompt stays
in every window. The user comes back and allows it. The agent then repeats the request with the
id, and the operation is performed and its result returned, without a second prompt.

**Why this priority**: This is the reported defect: today an answer given after 60 seconds is
lost, the prompt disappears, and the user has to wait for the agent to ask again.

**Independent Test**: With a window connected, have an agent call `delete_session` on another
session, let 60 seconds pass, allow the prompt, then repeat the call with the returned id: the
session is deleted, no second prompt is shown, and the call succeeds.

**Acceptance Scenarios**:

1. **Given** a pending confirmation, **When** 60 seconds pass with no answer, **Then** the tool
   call fails `needs_confirmation`, its message says the request is still awaiting the user and
   how to ask for the outcome, and its structured error holds the request id and the outcome kind
   `pending`.
2. **Given** that reply, **When** the 60 seconds have passed, **Then** every connected window
   still shows the prompt, marked as answerable until the retained period ends, and a window that
   connects now is shown it too.
3. **Given** the user allowed the retained prompt, **When** the agent repeats the same request
   with the request id, **Then** the operation is performed, the call returns the operation's
   normal result, and no new prompt is shown.
4. **Given** the agent repeats the request with the id while the prompt is still unanswered,
   **When** the user answers within the follow-up call's wait, **Then** the call returns with that
   answer's result (performed, or declined).
5. **Given** the user allowed a retained prompt, **When** the agent repeats the request with the
   id, **Then** every check of the original request (scope, input, policy, state conflicts) runs
   again first, and a check that now fails returns its own failure, performs nothing and leaves the
   allow unused until the retained period ends (except scenarios 7 and 8).
6. **Given** the user allowed a `delete_worktree` prompt that showed `delete_branch: false`,
   **When** the agent repeats the request with the id but `delete_branch: true`, **Then** the call
   fails `invalid_input` and nothing is performed.
7. **Given** the user allowed a retained `delete_worktree` prompt, **When** the worktree's
   uncommitted files or unpushed commits differ, at the follow-up, from those the prompt listed,
   **Then** the call fails `conflict` saying the worktree changed since the prompt, nothing is
   performed, and the allow is used up.
8. **Given** the user allowed a retained prompt for a session target, **When** at the follow-up the
   target resolves to another session (`send_parent_input`'s parent moved) or the target session's
   process or open structured turn is no longer the one the prompt was about, **Then** the call
   fails `conflict` saying the target changed since the prompt, nothing is performed, and the allow
   is used up.

---

### User Story 2 - The agent can tell why a request was not performed (Priority: P1)

When a confirmed operation is not performed, the agent receives a reply that names the outcome:
declined by the user, expired with no answer, no window open to ask, or target gone. Each has its
own message, and the structured result names the outcome kind and the request id, so an agent can
act on it without parsing text.

**Why this priority**: Today a declined request and an unanswered one read alike to an agent that
keys on the category, and neither carries an id the agent could use.

**Independent Test**: Drive one request to each outcome (decline, retained period ends, no window,
target deleted while pending) and compare the replies: each message differs, and each structured
error carries the expected outcome kind and, where a prompt was opened, its id.

**Acceptance Scenarios**:

1. **Given** a pending confirmation, **When** the user declines it, **Then** the call fails
   `refused_by_policy` with a message saying the user declined, and the structured error holds the
   request id and the outcome kind `declined`.
2. **Given** a request the user declined after the 60 seconds, **When** the agent repeats it with
   the id, **Then** the call fails `refused_by_policy` with the `declined` outcome and the id, and
   nothing is performed.
3. **Given** a retained prompt nobody answered, **When** the retained period ends, **Then** the
   prompt is withdrawn from every window, and a follow-up call with its id fails
   `needs_confirmation` with a message saying the request expired unanswered and the outcome kind
   `expired`.
4. **Given** no window is connected, **When** the agent makes a request that needs confirmation,
   **Then** the call fails `needs_confirmation` at once with the outcome kind `no_window` and no
   request id, as today.
5. **Given** a pending or retained prompt, **When** its target or its calling session goes away,
   **Then** the prompt is withdrawn, the waiting call (if any) fails `not_found` with the outcome
   kind `target_gone` and the id, and a follow-up call with the id fails the same way.

---

### User Story 3 - The user sees that the agent stopped waiting (Priority: P2)

A prompt the agent's call no longer waits on reads differently in the windows: it says the agent
will apply the answer when it asks again, and shows when the prompt expires. Allowing it does not
claim the operation is done.

**Why this priority**: Without it a user who allows a retained prompt expects the effect at once,
and is surprised when nothing happens until the agent asks again.

**Independent Test**: Let a prompt pass its 60 seconds in the client (`apps/client`, web and
native builds) and check the prompt's wording and expiry shown.

**Acceptance Scenarios**:

1. **Given** a prompt past its 60 seconds, **When** a window shows it, **Then** it states that the
   agent is no longer waiting and will apply the answer when it asks again, and shows the time
   left of the retained period.
2. **Given** a retained prompt, **When** the user answers it in one window, **Then** it is
   withdrawn from every window, as a pending prompt is today.

### Edge Cases

- **Follow-up with a wrong id**: an id that was never issued, belongs to another calling session,
  or was for different arguments than the repeated request fails `invalid_input` and performs
  nothing; it does not reveal another session's request.
- **Follow-up without an id after a timeout**: the request is treated as new: a new prompt opens
  with a new id; the retained one stays until it is answered or expires.
- **One allow, one effect**: an allowed answer is used by the one follow-up call that performs the
  operation; a second follow-up with the same id fails as expired.
- **Repeated follow-ups while unanswered**: each waits up to the same follow-up wait; when that ends
  unanswered, the reply is `pending` again with the same id until the retained period ends.
- **Concurrent answer and expiry**: the first transition wins, as today: an answer that lands in
  the same instant as the retained period's end either counts or does not, and the reply says which.
- **Two agents, same target**: each request has its own prompt and id; allowing one does not allow
  the other (Principle II, multi-session).
- **Agent's connection closes while its call waits**: unchanged for the first call: the prompt is
  withdrawn and nothing changes (abandoned). A connection that closes after the call already
  returned `pending`, or during a follow-up call's wait, does not withdraw the retained prompt.
- **Caller stopped or deleted while a prompt is retained**: the prompt is withdrawn, as for a
  pending one.
- **Daemon restart**: pending and retained prompts, and the outcomes of ended requests, are not
  kept across a restart; ids are never reused, even across a restart, so a follow-up with an id
  from before a restart is an unknown id and fails `invalid_input` (FR-011).
- **Browsers**: the web client's prompt shows the retained state and countdown the same in every
  supported browser, and keeps working when the tab was in the background through the 60 seconds
  (Principle VI).
- **Empty input**: a follow-up with an empty or non-numeric id fails `invalid_input` from the
  arguments alone, before any lookup.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The wait a request makes for its confirmation MUST stay 60 seconds; when it ends
  unanswered, the call MUST fail `needs_confirmation` with outcome kind `pending`, the request's
  id, and a message that names the id and says the user can still answer and how to ask again.
- **FR-002**: A prompt whose 60 seconds passed unanswered MUST stay answerable in every window, and
  be shown to windows that connect, for a retained period of 10 minutes after the 60 seconds.
- **FR-003**: When the retained period ends unanswered, the prompt MUST be withdrawn from every
  window, and the request MUST count as expired.
- **FR-004**: An agent MUST be able to repeat a request that needs confirmation with the id a
  previous reply gave it, with the same tool and the same arguments.
- **FR-005**: A repeated request with an id MUST be checked in this order: the arguments alone
  (`invalid_input`); then the id (FR-011, FR-012); then every other check of the original request
  in the contract's order (scope, input, policy, state conflicts); then the answer. No new prompt
  opens for it. So a follow-up whose prompt was withdrawn because its target went away answers
  `target_gone` from the id check, before the scope check. A later check that fails leaves an
  allow unused (except FR-017 and FR-018).
- **FR-006**: A repeated request whose prompt was allowed MUST perform the operation and return its
  normal result; the allow MUST be used once.
- **FR-007**: A repeated request whose prompt is still unanswered MUST wait up to 60 seconds for an
  answer, then reply with that answer's result, or `pending` again with the same id.
- **FR-008**: A late "Allow" with no follow-up request MUST change nothing.
- **FR-009**: Every confirmation failure MUST carry, in its structured error, the outcome kind
  (`pending`, `declined`, `expired`, `no_window`, `target_gone`) and, when a prompt was opened,
  the request id; the category of each outcome MUST stay as today (declined → `refused_by_policy`;
  pending, expired, no window → `needs_confirmation`; target gone → `not_found`).
- **FR-010**: Each outcome kind MUST have its own message text, so the text alone tells them apart.
- **FR-011**: Request ids MUST never be reused, also across daemon restarts. A repeated request
  with an id this daemon run did not issue, that belongs to another caller, or whose tool or
  arguments (the target, and every flag the prompt showed, such as `stop_sessions` and
  `delete_branch`) differ from the original request MUST fail `invalid_input` and perform nothing.
- **FR-012**: A repeated request for an id this daemon run issued and that has ended MUST fail
  with the outcome it ended in: `expired` when it expired unanswered or its allow was already used,
  `declined`, or `target_gone`. Ended outcomes are kept until the daemon stops.
- **FR-013**: A window MUST show a retained prompt as one the agent no longer waits on, with the
  time left of its retained period, in every build of the client (`apps/client`).
- **FR-014**: Withdrawing a prompt for its target or caller going away (feature 034 FR-014) MUST
  apply to retained prompts too.
- **FR-015**: The tool contract of feature 034 (*confirm* and *Results*) MUST document the request
  id, the outcome kinds and the follow-up request.
- **FR-016**: Each follow-up request MUST be logged as the original is (feature 034 FR-018), with
  the outcome it ended in.
- **FR-017**: A repeated `delete_worktree` request MUST fail `conflict`, perform nothing and use up
  the allow when the worktree's uncommitted files or unpushed commits differ from those the prompt
  listed.
- **FR-018**: A repeated request MUST fail `conflict`, perform nothing and use up the allow when its
  target resolves to another session or worktree than the prompt named, or the target session's
  process or open structured turn is not the one the prompt was about.

### Key Entities

- **Confirmation request**: one agent request awaiting the user; has an id, the calling session,
  the tool, the operation and its target, and a state: pending (call waiting), retained (call
  returned, still answerable), answered (allowed or declined, not yet used), or ended (used,
  expired, withdrawn). The outcome kind `pending` is what the agent is told while the request is
  retained; the plan's registry calls the states `Waiting`, `Retained` and `Allowed`.
- **Confirmation outcome**: what the agent is told: `pending`, `declined`, `expired`, `no_window`,
  `target_gone`; or the operation's own result when allowed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user who answers "Allow" up to 11 minutes after an agent's request gets the
  operation performed on the agent's next follow-up call, with no second prompt, in 100% of runs of
  the scenario test.
- **SC-002**: For each of the five outcome kinds, an agent can tell the outcome from the
  structured result alone, without reading the message, in 100% of cases.
- **SC-003**: No operation is performed without an allow followed by a call from the same agent:
  0 operations performed by an answer alone in the test suite.
- **SC-004**: The existing confirmation tests of feature 034 pass unchanged except where they assert
  the old message text or the prompt's withdrawal at 60 seconds.

## Assumptions

- The retained period is 10 minutes after the 60-second wait. It is long enough for a user who
  stepped away and short enough that a stale prompt does not linger; it is one constant, easy to
  change.
- The follow-up is the same tool call with the id added; there is no separate polling tool. The
  exact argument name is the plan's choice.
- Prompts are held in memory only, as today; a daemon restart drops them.
- The client's confirmation prompt exists (#2325, feature 034); this feature changes its wording
  and expiry display, not where it appears.
- The protocol message announcing a prompt may need a field for the retained state; a protocol
  change bumps the protocol version as the project requires.

## Out of Scope

- The kind (Kubernetes) end-to-end test of the confirmation flow: #2354.
- Changing the 60-second wait, or what is confirmed (feature 034 FR-014's classification).
- Performing an operation detached from an agent's call.
- Keeping prompts across a daemon restart.
