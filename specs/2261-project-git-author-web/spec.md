# Feature Specification: Set a project's git author from the web client

**Feature Branch**: `claude/project-thread-ue8aem`

**Created**: 2026-12-07

**Status**: Draft

**Input**: User description: "#2261 Set a project's git author from the web client. Follow-up of #2248 (PR #2256). The orchestrator accepts a project's git author on a project update, but the web client has no way to set it, so in the local kind setup sessions never commit as the configured identity. Want: a project-settings field for git author name and email (set, change, clear), validation, i18n strings, a kind e2e (set the author, start a session, commit, check author and committer), a jest test for the form."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Set a project's git author (Priority: P1)

An operator opens Settings, finds a project in the orchestrator's project list and types the git author name and email its sessions should commit as. After saving, the project shows the author, and sessions started in it commit as that author.

**Why this priority**: Without it the orchestrator's git-author capability is unreachable from the web client; in the local kind setup sessions have no identity and commits fail or carry the wrong author.

**Independent Test**: In the web client, enter a name and email for a project and save; reload the settings page and the project still shows both values.

**Acceptance Scenarios**:

1. **Given** a project with no author, **When** the operator enters a valid name and email and saves, **Then** the project lists that name and email, and a reload shows the same.
2. **Given** a project with an author, **When** the operator changes the email and saves, **Then** the project lists the new email and the unchanged name.
3. **Given** a project with an author, **When** the operator clears the author, **Then** the project lists no author, and a reload shows none. (What sessions then do is User Story 3.)

---

### User Story 2 - Refuse an invalid author before saving (Priority: P2)

An operator who leaves the name empty or types something that is not an email is told which field is wrong and nothing is saved.

**Why this priority**: The orchestrator refuses a malformed author; the form must say why instead of showing a generic failure.

**Independent Test**: Enter an email without `@` and press save; the email field shows an error and no update request is sent.

**Acceptance Scenarios**:

1. **Given** the form, **When** the name is empty or blank and the email is filled, **Then** save is refused with a name error and no request is sent.
2. **Given** the form, **When** the name is filled and the email is empty, **Then** save is refused with an email error and no request is sent.
3. **Given** the form, **When** the email has no `@`, nothing before or after it, or contains whitespace, **Then** save is refused with an email error and no request is sent.
4. **Given** the orchestrator refuses the author anyway or is unreachable, **When** the operator saves, **Then** the form shows a catalog message in the user's language (not the server's text) and keeps what was typed.

---

### User Story 3 - Sessions commit as the configured author (Priority: P1)

After the author is set through the web client or the API, a session started in that project in the kind local stack commits with that name and email as both author and committer.

**Why this priority**: This is the outcome #2248 wanted and the owner requires it proven end to end.

**Independent Test**: The kind e2e sets the author, starts a session, has it commit, and reads the commit's author and committer.

**Acceptance Scenarios**:

1. **Given** a kind stack with a project whose author was set, **When** a session commits a file, **Then** `git log` shows the configured name and email as author and committer.
2. **Given** the same project after the author is cleared, **When** a new session commits, **Then** no commit carries the cleared name and email: where no machine identity resolves, as in the kind stack, the commit is refused and the session's `MICOLD_GIT_IDENTITY_MISSING` is set (`git_identity.rs`); the e2e asserts that.

---

### Edge Cases

- Empty input: both fields empty means "no author" (clear); exactly one filled is a validation error naming the empty field.
- Surrounding whitespace in either field is trimmed before validation and before sending; control characters in the name or the email are refused.
- Failure: the orchestrator is unreachable or refuses the update (HTTP error, `Invalid`): the typed values stay, an alert shows the translated reason, the project's saved author is unchanged.
- Concurrency (Principle II): two operators or tabs edit the same project; the last save wins and the list refreshed from the orchestrator's reply shows the stored value. Other projects' fields are not touched.
- A save in flight: the project list's controls are disabled until it returns, as for the existing token and placement controls.
- Browser differences (Principle VI): the fields are plain text inputs with `autoCapitalize="none"`, no browser-specific validation API, and work in Chromium, Firefox and Safari.
- The email's validity is syntactic only (as the orchestrator checks it); no address is verified or contacted.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each project in the Settings orchestrator project list MUST show its git author (name and email), or say none is set.
- **FR-002**: The operator MUST be able to set, change and clear a project's git author from that list, and the saved value MUST survive a reload.
- **FR-003**: The form MUST refuse, before sending, an empty name, an empty email when the name is filled, and an email that is not `local@domain` without whitespace, and control characters in either field, naming the faulty field; nothing is sent.
- **FR-004**: The form MUST trim both fields, and MUST send only the author; the project's token, placements and allowlist are left as they were.
- **FR-005**: A refusal (`Invalid`) or network failure from the orchestrator MUST be shown as a translated catalog message, never the server's text, and MUST keep the typed values.
- **FR-006**: Every new visible string, label and error MUST come from the i18n catalog in every shipped language, and no hard-coded user-visible text is added.
- **FR-007**: The fields MUST carry accessibility labels naming the project, as the neighbouring controls do.
- **FR-008**: A kind e2e MUST set a project's author through the orchestrator API (the call the form makes), start a session, have it commit, and assert the commit's author and committer name and email equal the configured ones; it then clears the author, starts a new session, and asserts its commit is refused with `MICOLD_GIT_IDENTITY_MISSING` set. It runs with the other kind suites and fails the run when skipped under `MICOLD_E2E_REQUIRED`.
- **FR-009**: A jest test MUST cover the form: render with and without an author, set, change, clear, each validation refusal, and the failure path.
- **FR-010**: The mock orchestrator API used by the web client's own tests and previews MUST behave as the real one for the author (set, clear, keep when absent).

### Key Entities

- **Project git author**: a name and an email belonging to one registry project; absent when unset. Sessions started in the project commit as it.
- **Registry project**: the orchestrator's project entry (identity, name, token, placements, allowlist, git author) shown in Settings.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An operator sets a project's author in under 30 seconds from the Settings page, with no API call typed by hand.
- **SC-002**: In the kind e2e, 100% of commits made by a session in a project with an author carry that author as both author and committer.
- **SC-003**: Each of the validation refusals in FR-003 is shown with zero update requests sent.
- **SC-004**: Every new string exists in all shipped locales; the i18n catalog checks pass.
- **SC-005**: The new form's changed lines are covered by jest, as CI's diff coverage requires.

## Assumptions

- The orchestrator's `gitIdentity` field on a project update and its validation (non-empty name without control characters; email with text either side of one `@`, no whitespace) are as built in #2248 and are not changed here.
- The Settings orchestrator project list (`OrchestratorProjects`) is the right home; no new page.
- Clearing is sending `gitIdentity: null`; omitting the field keeps the stored author.
- The kind e2e can reach a session's workspace to read the commit; how is a plan matter.

## Out of Scope

- Changing orchestrator-side validation or storage of the author.
- A per-session or per-user author, or signing keys.
- Setting the author for projects outside the orchestrator registry (daemon-local project settings).
- Verifying that an email address exists.
