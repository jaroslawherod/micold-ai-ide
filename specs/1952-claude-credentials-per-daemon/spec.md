# Feature Specification: Claude credentials per daemon

**Feature Branch**: `feat/1952_triage-claude-credentials`

**Created**: 2026-12-08

**Status**: Closed 2026-12-17 — shipped in PRs #2288, #2335, #2660, #2677 and the close PR

**Input**: User description: "Issue #1952 — Claude credentials per daemon: Bedrock/Vertex/Foundry provider files and Claude sign-in state in the web client. Part of #1722, covers FR-043."

## Context

The Anthropic API key by file (`api_key_file`) and the user's own sign-in in unmodified Claude Code
(`sign_in_file`, `token_file`, `use_machine_sign_in`) are built (#1532, PR #1828) and documented in
`docs/user-guide/daemon-configuration.md`. They are out of scope here. Micold offers no Claude
login and never collects, stores or relays a Claude credential; this feature keeps that rule.

## Out of scope

`api_key_file`, `sign_in_file`, `token_file`, `use_machine_sign_in` (built); the signed-out notice on a failed session start (#2205, built: `sign_in_needed`); a Claude login flow; other AI CLIs; the retired iced desktop app.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Run Claude Code against Bedrock, Vertex or Foundry (Priority: P1)

A daemon owner whose organisation uses Claude through Amazon Bedrock, Google Vertex AI or Microsoft
Foundry names the provider and the file holding its credential in the daemon configuration. Sessions
the daemon starts then use that provider.

**Why this priority**: Without it, owners on a cloud provider cannot use the daemon at all.

**Independent Test**: Configure a provider with a credential file; start a Claude Code session; the
Claude Code process receives the provider selection and credential, and nothing else sees the secret.

**Acceptance Scenarios**:

1. **Given** a Claude entry names provider Bedrock and a credential file, **When** a session starts, **Then** Claude Code is started with Bedrock selected and the credential from the file.
2. **Given** the same for Vertex or Foundry, **Then** the matching provider is selected and its credential passed.
3. **Given** a configured provider, **When** the daemon logs, reports its configuration or relays anything to the orchestrator or a client, **Then** nothing the daemon itself produces carries the credential's content, and the file's path appears only as the owner wrote it.
4. **Given** a credential file that is missing, unreadable or empty, **When** the daemon loads its configuration or starts a session, **Then** it refuses with a message naming the key and the file path, not the content.
5. **Given** a provider combined with `api_key_file`, `sign_in_file`, `token_file` or `use_machine_sign_in`, **When** the configuration loads, **Then** it is refused as mutually exclusive.

---

### User Story 2 - See each daemon's Claude state in the web client (Priority: P1)

A user opens the web client and sees, per daemon, whether Claude Code is signed in on that daemon
and by which method (own sign-in, API key, Bedrock, Vertex, Foundry), with a link to the docs
for setting it up.

**Why this priority**: Today a signed-out daemon only shows up as a failed session start.

**Independent Test**: With a daemon signed in and one signed out, the client shows each state and the docs link.

**Acceptance Scenarios**:

1. **Given** a daemon where Claude Code is signed in, **When** the user views daemons, **Then** the client shows "signed in" and the method.
2. **Given** a signed-out daemon, **Then** the client shows "not signed in" with a link to the docs.
3. **Given** the state cannot be determined (Claude Code missing, the check fails or times out), **Then** the client shows "unknown" with the reason, never "signed in".
4. **Given** the state was last checked more than the freshness bound ago, **When** the user views daemons, **Then** the client shows the check time and offers a refresh, and never presents an older check as current.
5. **Given** the existing signed-out notice on a failed session start (#2205), **Then** it carries the docs link too.

---

### User Story 3 - Read the rules in the docs (Priority: P2)

A daemon owner reads the daemon configuration guide and finds how to configure each Claude route,
Anthropic's terms for using a Claude account or provider quoted, and a pointer to Anthropic for edge cases.

**Why this priority**: Owners carry the compliance duty; Micold must not give advice that belongs to Anthropic.

**Independent Test**: The guide has the provider keys, a verbatim quote of the relevant Anthropic terms with its source link, and the pointer.

**Acceptance Scenarios**:

1. **Given** the guide, **Then** each provider key, its secret-file rule and an example are documented.
2. **Given** the guide, **Then** Anthropic's terms are quoted with source and date, and unclear cases are referred to Anthropic.

### Edge Cases

- The state check is slow or hangs: it is bounded by a timeout and reports "unknown".
- An empty or unrecognised provider name: refused, naming the key and the allowed values (FR-004).
- Claude Code is not installed on the daemon: "unknown", reason "not installed".
- State changes after the report (user signs in or out outside Micold): the next refresh (FR-011) shows it.
- A daemon reached through the orchestrator and one reached directly show the same state.
- The status command's output contains account details (email, organisation): only state and method are relayed, nothing else.
- Several sessions start while a state check runs, or two clients ask at once: one check serves them; no session waits on it.
- Different browsers show the same state; the client needs no browser-specific feature.
- Empty credential file path: refused as a missing file (FR-004).
- Kubernetes pod with a mounted Secret as the credential file: works as any other file path.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The daemon configuration MUST let an owner select Amazon Bedrock, Google Vertex AI or Microsoft Foundry for Claude Code, with the credential given as a file path (secret by file path, like `api_key_file`).
- **FR-002**: The daemon MUST pass the provider selection and credential to the Claude Code process it starts, and to no other process.
- **FR-003**: The daemon MUST NOT let the credential's content be read back through any API, logged, put in an error, or relayed to the orchestrator or any client.
- **FR-004**: The configuration MUST refuse a provider combined with another Claude credential route, a missing, unreadable or empty credential file, and an empty or unrecognised provider name, with a message that names the key and path (or the allowed values) only.
- **FR-005**: The daemon MUST determine Claude Code's sign-in state and report signed in, not signed in or unknown, plus the method, bounded by a timeout. At most one check runs per daemon at a time; no session start waits on it.
- **FR-006**: The report MUST carry only state, method and (when unknown) a reason; no account identifier, email, organisation or token.
- **FR-007**: The web client MUST show the state and method per daemon, and a link to the docs.
- **FR-008**: The existing signed-out notice on a failed session start (#2205) MUST carry the docs link.
- **FR-009**: The docs MUST describe the provider keys, quote Anthropic's terms with source and date, and point to Anthropic for edge cases. Verified by review, not by a test: tests may not read `docs/` (`crates/micold-core/tests/documentation_is_not_read.rs`; ledger decision D3). This covers US3 scenarios 1 and 2.
- **FR-010**: Micold MUST NOT offer a Claude login flow, nor collect, store or relay a Claude credential.
- **FR-011**: The state shown MUST be at most 5 minutes old or carry its check time with a refresh action; a refresh runs the check again.

### Key Entities

- **Claude provider entry**: which provider (Bedrock, Vertex, Foundry) and the credential file path, part of the daemon's Claude configuration.
- **Claude state report**: per daemon; state (signed in, not signed in, unknown), method, reason when unknown, time of the check.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner can configure each of the three providers from the docs alone, and a session then runs against it.
- **SC-002**: A search of daemon logs, API responses and error messages in the tests finds the credential content in none.
- **SC-003**: A user sees a daemon's Claude state in the web client without starting a session, and the state matches the daemon's actual state in every tested case.
- **SC-004**: A signed-out failure at session start tells the user what to do in one message with a docs link.

## Assumptions

- The web client and orchestrator already list daemons and relay per-daemon status (#1735); this adds a field.
- The source of the state is `claude auth status`, as the issue mandates.
- Session transcript content is Claude Code's own output; FR-003 covers what the daemon produces, not what the agent prints.
- The iced desktop app is retired (#2061, #2198); only the web client is in scope.
- Provider-specific settings that are not secret (region, project, resource) are written in the configuration as plain values; which exact set is a planning decision.
- The state report refreshes at daemon start and on demand, and after a session start failure.
- The credential file holds what Claude Code's chosen provider natively reads: a Google service-account JSON for Vertex, an AWS shared-credentials file for Bedrock, an API key for Foundry. For Bedrock and Vertex the daemon hands Claude Code the file's path and never reads or parses its content; for Foundry, which takes the key only as a value, the daemon reads the file at session start and gives the content to the Claude Code process alone (see research D1); a Kubernetes Secret is mounted as a file at that path. Which environment variable carries it per provider is a planning decision.
- The terms to quote are the Consumer Terms, Commercial Terms, Usage Policy and the Claude Code legal and compliance page; the passages quoted are chosen from the current pages when the docs are written (FR-009).

## Clarifications

### Session 2026-12-08

- Q: Does the credential file hold a bare secret or a provider-native file? → A: Provider-native: Vertex and Bedrock authenticate through files (service-account JSON, shared-credentials file) that Claude Code reads by path; the daemon passes the path only, so FR-003 holds and a mounted Secret needs no conversion. _(agent-resolved: specs/1952-claude-credentials-per-daemon/spec.md#Requirements FR-001, FR-003)_
- Q: Which Anthropic terms to quote? → A: The four named pages; exact passages are a docs-writing step, not a design decision. _(agent-resolved: specs/1952-claude-credentials-per-daemon/spec.md#Requirements FR-009)_
- Q: Does the daemon never read the credential file? → A: Only for Bedrock and Vertex (path variables exist). Foundry has no path variable, so the daemon reads the key at launch into the Claude process environment, as `token_file` does; FR-003 still holds. _(plan-found, research.md D1)_
