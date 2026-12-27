# Feature Specification: Google Antigravity CLI (`agy`) Structured Sessions

**Feature Branch**: `claude/project-thread-pa9kou` · **Created**: 2026-12-18 · **Status**: Design (awaiting jaro review)

**Input**: jaro, 2026-12-18: "start in parallel also support for google antigravity"; then "Use Google subscription" and "Orca does it and we do same". Issue #2740. Design only: no build until the design PR is reviewed.

## Terms

- **agy**: Google Antigravity CLI, command `agy`. Driven the way Orca (github.com/stablyai/orca, the reference) drives it: `agy acp`, the Agent Client Protocol (ACP, JSON-RPC over stdio). Wire facts: [contracts/agy-acp.md](contracts/agy-acp.md), unverified until spike T001.
- **Structured session**: `SessionKind::Structured`, rendered by the web client from events, not a terminal. Claude stream-json only today.
- **Backend**: provider-specific code that turns a CLI's protocol into the daemon's provider-neutral `StructuredEvent` model and turns user actions (message, interrupt, model, mode, permission answer) into that CLI's protocol.
- **Capability flags**: per-provider booleans the client reads to hide controls the CLI cannot honour.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Run an Antigravity structured session (Priority: P1) 🎯 MVP

A user picks Antigravity in the provider picker, starts a session in a worktree, and chats with `agy`: text streams in, tool calls and their output appear, each turn ends with a result and usage. Several turns reuse one process. New sessions start in Auto permission mode.

**Independent Test**: in-process daemon e2e with a fake `agy` that speaks ACP (replays recorded ACP traffic): start, send two turns, check the event sequence, the turn results and that one process and one ACP session served both turns.

**Acceptance Scenarios**:

1. **Given** `agy` is installed, **When** the user starts a structured session choosing Antigravity, **Then** the daemon spawns `agy acp` in the worktree with the daemon's agy home, runs `initialize` and `session/new`, and the session row is labelled `agy`, in Auto mode.
2. **Given** a running session, **When** the user sends a message, **Then** `session/prompt` streams message chunks as assistant text, tool calls with parameters, output and failure, and the prompt response ends the turn with usage.
3. **Given** two consecutive messages, **Then** both use the same process and ACP session.
4. **Given** `agy` is not on the `PATH`, **Then** the provider is listed unavailable with the reason and a start is refused (as for Codex/OpenCode).
5. **Given** the process exits (crash, signed out), **Then** the session shows the failure with agy's stderr and can be restarted; a restart resumes with `session/load` only if agy advertises `loadSession` (else a new session and a notice), without duplicating the replayed history.

### User Story 2 - Controls and permissions that agy can honour (Priority: P1)

ACP gives agy a real control channel, so the client offers what the negotiated capabilities allow: Stop cancels the turn, permission requests show the same approve/deny prompt as Claude, the mode control offers Auto, Default and Bypass.

**Independent Test**: in-process e2e with the ACP fake: cancel mid-turn, a permission request answered each way, model/mode change, mid-turn steer.

**Acceptance Scenarios**:

1. **Given** a turn in progress, **When** the user presses Stop, **Then** the daemon sends `session/cancel`, the turn ends with `cancelled` and shows as interrupted; the process stays up.
2. **Given** Default mode, **When** agy sends `session/request_permission`, **Then** the web client shows the existing permission prompt for that tool call; Allow, Always allow and Deny reply with the option of the matching kind; a turn end withdraws the prompt and replies cancelled.
3. **Given** Auto mode (default), **Then** agy's own auto policy runs and its requests that still arrive are prompted as in Default; **given** Bypass (behind the same confirmation as Claude's), **Then** Micold answers every request with allow-once and shows no prompt.
4. **Given** agy advertises model or mode setters (stable: `session/set_mode`, `session/set_config_option`; `session/set_model` is unstable, a dialect fallback only; to be confirmed, T001), **When** the user changes them, **Then** the daemon calls the setter and the UI reflects the confirmed value; otherwise the control is hidden by the capability flags and the choice applies to the next session.
5. **Given** the user sends a message while a turn runs, **Then** it is sent as a steer (agy's concurrent `session/prompt`) and shown in order.
6. **Given** a Claude session, **Then** all its controls are unchanged (regression).

### User Story 3 - Antigravity in a daemon pod: sign-in, image, MCP (Priority: P2)

Daemons run in k8s pods with no system keyring. `agy` installs at provision time from the pinned table. The user signs in with their Google subscription (jaro, 2026-12-18) once: the pod runs `agy login --no-browser`, the web client shows the link and a code field on a NEW sign-in component (the existing sign-in surface is status only: Claude's `claude setup-token` Secret is pre-created and mounted read-only, and the web shows `kubectl exec … claude auth login`; nothing in the repo writes Secrets), the pasted code goes to agy's stdin, and agy's login file is persisted in the orchestrator-owned `allowedSecrets` sign-in Secret. Daemon pods may be lost and are recreated; the orchestrator's state is not lost, so a recreated pod gets the login file back and starts with no prompt (as Orca keeps it in its own home).

**Independent Test**: kind e2e: a provisioned pod (fake `agy` image variant that speaks ACP and fakes `login --no-browser`) shows the sign-in link and code field, accepts the code, stores the login file in the Secret; the pod is deleted, the recreated pod starts a session with no prompt. A real-`agy` smoke, gated on a secret, gets a text reply.

**Acceptance Scenarios**:

1. **Given** a provisioned target, **Then** the provisioning table offers `agy` at its pin (`offered.json`) and `agy --version` prints the pinned version (sandbox suite and kind e2e).
2. **Given** no sign-in yet, **When** the user starts an Antigravity session, **Then** the client shows the link from `agy login --no-browser` and a code field; after the code is pasted and agy exits 0 the session starts; a cancel kills agy; no code within 300 s fails with a retry action.
3. **Given** the Secret holds a login file, **Then** a session on a new or recreated pod starts with no prompt; **given** the login expired (`-32000` on session/new), the session shows "sign-in needed" with a Sign in action, not a hang.
4. **Given** a session with Micold MCP tools enabled, **Then** Micold's tool server is passed in `session/new` `mcpServers` (no file written, nothing to exclude from git), subject to T001 confirming agy honours it; otherwise a worktree config file is the fallback.
5. **Given** the real-`agy` smoke secret is absent (forks), **Then** the smoke test skips visibly, never passes silently.

### Edge Cases

- agy older than the pin: `initialize` or `session/new` fails or the version probe is below the pin; the session fails with a clear notice naming the minimum.
- A prompt beginning with `/` is escaped (zero-width space) so agy never runs it as a slash command; client slash commands are not offered for agy.
- Daemon or process restart: the ACP `sessionId` is persisted; `session/load` resumes (only if `loadSession` is advertised; the history agy replays is suppressed, the transcript is not doubled); `-32002 Session not found` starts a new session and shows a notice.
- Concurrent sessions share one agy home (login file, settings) and one process each; each has its own ACP session id; nothing writes shared settings besides the sign-in flow; a test starts two sessions at once (M1).
- Daemon pod lost mid-sign-in: the login child dies with the pod; the sign-in restarts from the link step; the Secret is written only after agy exits 0.
- A cancel racing a permission prompt: the prompt is withdrawn and the request answered `cancelled`; never left hanging.
- Unknown ACP `session/update` variants, tool kinds and stop reasons: shown as a notice, never dropped.
- Browser differences: the picker, prompt and sign-in surface are the existing components; capability flags make desktop and mobile web identical.

## Requirements *(mandatory)*

- **FR-001**: `AiCli` gains an `Antigravity` variant (command `agy`) in `AiCli::ALL`, with an `AiCliProvider` implementation (terminal-only methods explicit stubs), availability detection and serialisation that leaves existing sessions unchanged.
- **FR-002**: Structured sessions are provider-neutral: a backend seam with the Claude backend (existing behaviour, moved, not changed) and an ACP backend, both emitting `StructuredEvent` and both fed by the same user actions. The ACP framing and decode half (pure, golden-tested) lives in `micold-core`; the process, request correlation and control half in the daemon. The repo has no ACP client today (searched `crates`, `apps`), so it is new; the permission, event, replay and web paths are reused.
- **FR-003**: The ACP backend spawns `agy acp` with `GEMINI_HOME` set, runs `initialize` (and the model catalog fetch agy needs), `session/new` or `session/load`, keeps one process across turns and stores the ACP `sessionId`.
- **FR-004**: The backend maps `session/update` variants, the prompt response `stopReason`, usage and stderr per the contract, tolerating unknown variants.
- **FR-005**: Interrupt is `session/cancel`; mid-turn messages steer; model and mode changes use ACP setters when advertised; the session id is stored with the session.
- **FR-006**: Capability flags per provider are sent to the client; the client hides or adjusts controls from them, never from the provider name. New strings go through the web i18n catalog.
- **FR-007**: Permission requests map onto the existing structured permission prompt path (`permission.rs`, `PromptRegistry`). Modes: Auto (default, project rule), Default (prompts), Bypass (client auto-allow). Accept edits and Plan are offered only if agy advertises matching ACP modes (open question 4).
- **FR-008**: `agy` is a row in the pinned provisioning table (`AiCliTable::pinned()`, agy >= 1.5.25, latest checked at implementation time) and baked into the sandbox image. Sign-in: `agy login --no-browser` run by the daemon, link and pasted code on a NEW sign-in component with a NEW daemon endpoint; `GEMINI_HOME` is a fixed in-pod path (`structured_env` returns static strings); the Secret mount is read-only (0o400, `/etc/micold/signin`), so the daemon copies the login file from the mount into the writable `GEMINI_HOME` at start (the relink pattern of `ai_cli_sign_in.rs`); after `agy login` exits 0 the file is persisted through a NEW orchestrator Secret-write path (with RBAC) into the `allowedSecrets` sign-in Secret `micold-signin-agy`, so pod loss does not lose it. Micold never parses or reuses the tokens; API key mode is not offered.
- **FR-009**: Micold MCP tools reach agy through ACP `mcpServers` in `session/new`/`session/load` (a new `ToolServerSupport` variant in `crates/micold-core/src/provider.rs`; stdio entries always, http/sse only if `mcpCapabilities.http`/`sse` is advertised, T001 records it and picks the fallback); the upstream credential relay is used only for upstream tools.
- **FR-010**: Every milestone states and ships its e2e: in-process e2e against a fake `agy` that speaks ACP, kind e2e for sign-in and pod recreation, and one real-`agy` smoke gated on a secret.
- **FR-011**: Terminal Antigravity sessions (including an explicit `structured: false`, which `resolve_new_kind` maps to Terminal unchecked today) are out of scope (structured only, jaro 2026-12-06) and refused: `SessionKind::check` returns a new `KindRefusal` for Terminal + Antigravity, with a test. There is no session kind switch (main removed it), so creation and a stored record's start are the only places the rule applies (#2740 M1c).
- **FR-012**: The user guide documents Antigravity setup, sign-in and capability differences.

## Out of Scope

Terminal-mode agy; subagent visualisation beyond a plain tool-step detail; extracting or reusing OAuth tokens (never); API key mode; ACP `fs/*` and `terminal/*` client methods (agy uses its own tools); `logout` (shared account); scheduled/reactive agy features (`reactiveWakeups`).

## Open questions for jaro

Each has a recommended answer; the plan assumes the recommendation and does not block. Decided: pod sign-in (Google subscription, `agy login --no-browser`, jaro 2026-12-18) and protocol (ACP as Orca does). Interrupt by SIGINT and relaunch for model/effort are gone: ACP replaces them.

1. **Terms of use.** Settled by the subscription choice and by Orca doing the same: Micold launches the official `agy` binary and never extracts tokens or calls Google endpoints.
2. **Where the login file lives.** Spike T001 confirms agy keeps its login as a file under `GEMINI_HOME` and that a copy works on another pod (Orca copies it). **Recommended:** one daemon-wide home, login file in the sign-in Secret. If agy needs a keyring, a pod-local secret-service shim is the fallback (not assumed).
3. **Auto semantics.** Auto is the default per project rule; agy's own auto policy is confirmed in T001. **Recommended:** Auto, labelled with agy's own name; requests that still reach the client are prompted.
4. **Further modes (Accept edits, Plan).** **Recommended:** offer them only when agy lists them in its ACP session modes and `session/set_mode` works; the spike decides.
5. **Mid-turn messages.** agy steers the active turn on a concurrent prompt (Orca's `promptSteers`). **Recommended:** send as a steer and label it "steering" in the UI.
6. **MCP wiring.** `mcpServers` in `session/new` versus a config file. **Recommended:** `mcpServers`; T001 confirms agy applies it.

## Success Criteria

- **SC-001**: A user starts an Antigravity session and completes a two-turn conversation with tool use in the in-process e2e and in the kind e2e.
- **SC-002**: No Claude e2e or unit test changes behaviour after the backend refactor.
- **SC-003**: With the smoke secret set, a real `agy` replies to a prompt in a provisioned pod, and a recreated pod needs no new sign-in.
- **SC-004**: No control the CLI cannot honour is clickable in an Antigravity session.

## Clarifications

### Session 2026-12-18

- Q: One neutral layer or a separate agy path? → A: neutral backend seam; `StructuredEvent` already is the daemon's model and the client consumes only it. _(agent-resolved: crates/micold-daemon/src/structured.rs)_
- Q: Terminal or structured? → A: structured only. _(agent-resolved: memory, jaro 2026-12-06)_
- Q: Initial permission mode? → A: Auto. _(agent-resolved: memory project rules)_
- Q: Which e2e tiers? → A: in-process per milestone, kind from M3, plus the gated real smoke. _(agent-resolved: memory project rules)_
- Q: Auth and protocol? → A: Google subscription; agy over ACP with `agy login --no-browser`, as Orca does. _(jaro, 2026-12-18)_
