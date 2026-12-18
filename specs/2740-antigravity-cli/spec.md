# Feature Specification: Google Antigravity CLI (`agy`) Structured Sessions

**Feature Branch**: `claude/project-thread-pa9kou` · **Created**: 2026-12-18 · **Status**: Design (awaiting jaro review)

**Input**: jaro, 2026-12-18: "start in parallel also support for google antigravity". Issue #2740. Design only: no build until the design PR is reviewed.

## Terms

- **agy**: Google Antigravity CLI, command `agy`. Headless mode: `--input-format stream-json --output-format stream-json` (one long-lived multi-turn process). Wire format: [contracts/agy-stream-json.md](contracts/agy-stream-json.md).
- **Structured session**: `SessionKind::Structured`, rendered by the web client from events, not a terminal. Claude-stream-json only today.
- **Adapter**: provider-specific code that turns a CLI's stream into the daemon's provider-neutral `StructuredEvent` model and turns user actions into that CLI's input.
- **Capability flags**: per-provider booleans the client reads to hide controls the CLI cannot honour (live interrupt, in-session model/effort change, permission prompts).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Run an Antigravity structured session (Priority: P1) 🎯 MVP

A user picks Antigravity in the provider picker, starts a session in a worktree, and chats with `agy`: text streams in, tool calls and their output appear, and each turn ends with a result and usage. Several turns reuse one process. New sessions start in Auto permission mode.

**Independent Test**: in-process daemon e2e with a fake `agy` replaying recorded stream-json: start, send two turns, check the event sequence, the turn results and that one process served both turns.

**Acceptance Scenarios**:

1. **Given** `agy` is installed, **When** the user starts a structured session choosing Antigravity, **Then** the daemon spawns `agy` with stream-json in and out, in the worktree, in Auto mode, and the session row is labelled `agy`.
2. **Given** a running session, **When** the user sends a message, **Then** `step_update` text deltas stream as assistant text, tool steps as tool calls with parameters, output and error, and `result` ends the turn with cumulative usage.
3. **Given** two consecutive messages, **Then** both are served by the same process.
4. **Given** `agy` is not on the `PATH`, **Then** the provider is listed unavailable with the reason and a start is refused (as for Codex/OpenCode).
5. **Given** the process exits (crash, exit 2, signed-out), **Then** the session shows the failure with agy's stderr, and can be restarted.

### User Story 2 - Honest controls: interrupt, model, effort, modes (Priority: P1)

`agy` has no in-stream control channel. The client shows only what works: Stop interrupts the current turn; changing model or effort restarts the process on the same conversation; permission modes are limited to those headless supports; no approve/deny prompt is ever shown.

**Independent Test**: in-process e2e with a fake `agy` that records its argv and signals: interrupt, change model, change effort; check the signal, the relaunch argv (`--conversation <id> --model … --effort …`) and that the transcript continues.

**Acceptance Scenarios**:

1. **Given** a turn in progress, **When** the user presses Stop, **Then** the daemon interrupts the turn (SIGINT to the process; if it does not end the turn in 5 s, kill and relaunch with `--conversation <id>`) and the turn shows as interrupted.
2. **Given** an idle session, **When** the user changes model or effort, **Then** the daemon ends the process after the current turn, relaunches with `--conversation <id>` and the new flags, and the transcript is unbroken. Mid-turn changes apply at the next turn boundary and the UI says so.
3. **Given** an Antigravity session, **Then** the permission-mode control offers Auto (default), Accept edits, Plan and Bypass (`--dangerously-skip-permissions`, behind the same confirmation as Claude's), not Default-with-prompts.
4. **Given** agy soft-denies a permission in headless, **Then** the stderr notice appears in the transcript as a "permission denied by agy" notice, with the tool step marked denied; no approve button is shown.
5. **Given** a Claude session, **Then** all its controls are unchanged (regression).

### User Story 3 - Antigravity in a daemon pod: sign-in, image, MCP (Priority: P2)

Daemons run in k8s pods with no system keyring. The pod image contains a pinned `agy`; credentials come from a Secret; agy can reach Micold's MCP tools (relay, roles) through `.agents/mcp_config.json` in the worktree.

**Independent Test**: kind e2e: provisioned pod (fake `agy` image variant) starts an Antigravity session; a real-`agy` smoke test, gated on a secret, starts a real session against the pinned binary and gets a text reply.

**Acceptance Scenarios**:

1. **Given** the daemon image, **Then** `agy --version` prints the pinned version (checked at image build and in the sandbox suite).
2. **Given** the credentials Secret is mounted, **Then** a session starts without interactive sign-in; **given** it is missing, the session fails with a clear "authentication required" notice naming the Secret, not a hang.
3. **Given** a session with Micold MCP tools enabled, **Then** the worktree has `.agents/mcp_config.json` pointing at the MCP relay, and the file is not committed (ignored via the worktree's exclude file).
4. **Given** the real-`agy` smoke secret is absent (forks, PRs from outside), **Then** the smoke test skips visibly, never passes silently.

### Edge Cases

- `agy` older than the stdout-isatty fix (bug #76): the pinned version is at or above the fix; a startup probe fails the session with a clear notice if no `init` event arrives within 20 s.
- Slash commands and `control_request` in the input exit agy with code 2: the adapter never forwards them; client slash commands are not offered for agy.
- Daemon restart mid-session: the conversation id is persisted, and the session resumes with `--conversation <id>` (daemon state may be lost; the conversation lives in agy's own store).
- `result.status` of `WAITING`/`INVALID`/`CANCELED`: mapped to turn outcomes by the contract; unknown values are shown as a notice, never dropped.

## Requirements *(mandatory)*

- **FR-001**: `AiCli` gains an `Antigravity` variant (command `agy`) in `AiCli::ALL`, with an `AiCliProvider` implementation, availability detection and serialisation that leaves existing sessions unchanged.
- **FR-002**: Structured sessions are provider-neutral: a stream adapter trait with a Claude adapter (existing behaviour, moved, not changed) and an agy adapter, both emitting `StructuredEvent`.
- **FR-003**: The agy adapter spawns `agy` with stream-json in and out, the session's mode flag, `--model`/`--effort` when chosen and `--conversation <id>` on every relaunch, and keeps one process across turns.
- **FR-004**: The adapter maps `init`, `step_update`, `result` and stderr notices per the contract, tolerating unknown fields and unknown `step_type`/`status` values.
- **FR-005**: Interrupt, model change and effort change work without `control_request`, as in US2; the conversation id is stored with the session.
- **FR-006**: Capability flags per provider are sent to the client; the client hides or adjusts controls from them, never from the provider name. All new strings go through the web app i18n catalog.
- **FR-007**: Permission modes for agy map to `--mode`/`--dangerously-skip-permissions`; new sessions start in Auto. No approval prompts are generated for agy.
- **FR-008**: The daemon image installs a pinned `agy` (version recorded in research.md, latest checked at implementation time) and the pod accepts credentials from a Secret (see Open questions).
- **FR-009**: Micold MCP tools reach agy through a generated `.agents/mcp_config.json` in the worktree.
- **FR-010**: Every milestone ships an e2e test; agy e2e uses a fake `agy` replaying recorded stream-json, plus one real-`agy` smoke gated on a secret.
- **FR-011**: Terminal (non-structured) Antigravity sessions are out of scope (structured sessions only for now, jaro 2026-12-06).
- **FR-012**: The user guide documents Antigravity setup, capability differences and sign-in.

## Out of Scope

Terminal-mode agy; subagent visualisation beyond showing `subagent_info` as a plain tool-step detail; extracting or reusing a user's OAuth tokens (never); agy-specific settings editing UI.

## Open questions for jaro

Each has a recommended answer; the plan assumes the recommendation and does not block.

1. **Pod sign-in method.** Options: (a) Gemini API key in a Secret (`modelProvider: gemini` + `GEMINI_API_KEY`); (b) ADC (`AGY_ADC_AUTH=true`) from a service-account Secret; (c) a cached Google sign-in copied into the pod keyring. **Recommended: (a)**, matching how Claude uses a long-lived token Secret, simplest and no keyring. The first task of M3 is a spike (T020) proving (a) on a real pod; if it fails, fall back to (b). Note the API key is billed pay-as-you-go, not the Google account subscription.
2. **Terms of use.** The only evidence that driving `agy` headless from an orchestrator on a user's account is allowed is a community forum answer (not official). **Recommended:** ship API-key auth only (no account sign-in automation) and have jaro confirm against Google's terms before enabling the sign-in path.
3. **Interrupt semantics.** SIGINT then fall back to kill + `--conversation` relaunch (assumed), versus always kill + relaunch. **Recommended:** SIGINT first; the spike confirms whether agy's SIGINT ends the turn cleanly.
4. **Mid-turn model/effort change.** Apply at the next turn boundary (assumed) versus kill the turn. **Recommended:** next boundary.
5. **Default mode.** Auto per project rule; agy's `auto` semantics differ from Claude's (to be confirmed in the spike). **Recommended:** Auto, with the label showing agy's own name for it.

## Success Criteria

- **SC-001**: A user starts an Antigravity session and completes a two-turn conversation with tool use in the in-process e2e and in the kind e2e.
- **SC-002**: No Claude e2e or unit test changes behaviour after the adapter refactor.
- **SC-003**: With the smoke secret set, a real `agy` replies to a prompt in a provisioned pod.
- **SC-004**: No control the CLI cannot honour is clickable in an Antigravity session.

## Clarifications

### Session 2026-12-18

- Q: One neutral stream layer or a separate agy path? → A: neutral adapter trait; `StructuredEvent` already is the daemon's model and the client consumes only it. _(agent-resolved: crates/micold-daemon/src/structured.rs)_
- Q: Terminal or structured? → A: structured only. _(agent-resolved: memory, jaro 2026-12-06)_
- Q: Initial permission mode? → A: Auto. _(agent-resolved: memory project rules)_
- Q: Which e2e tiers? → A: in-process (crates/micold-daemon/tests) per milestone, kind e2e (crates/micold-e2e) from M3, plus the gated real smoke. _(agent-resolved: memory project rules)_
- Q: Pod auth, terms, interrupt, mid-turn change, auto semantics? → A: see Open questions for jaro (recommended answers assumed).
