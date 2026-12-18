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
3. **Given** an Antigravity session, **Then** the permission-mode control offers Auto (default) and Bypass (`--dangerously-skip-permissions`, behind the same confirmation as Claude's), plus Default, which soft-denies every permission request (no prompts); Accept edits and Plan are not offered (not in the official headless doc, only a third-party cheat sheet; see open question 6).
4. **Given** agy soft-denies a permission in headless, **Then** the stderr notice appears in the transcript as a "permission denied by agy" notice, with the tool step marked denied; no approve button is shown.
5. **Given** a Claude session, **Then** all its controls are unchanged (regression).

### User Story 3 - Antigravity in a daemon pod: sign-in, image, MCP (Priority: P2)

Daemons run in k8s pods with no system keyring. `agy` installs at provision time from the pinned table; agy signs in with the user's Google subscription sign-in (jaro, 2026-12-18): the user signs in once through agy's own browser flow (open URL, paste code), and agy's own cached credential store is kept in an `allowedSecrets` sign-in Secret so a recreated pod reuses it; agy can reach Micold's MCP tools through a worktree config file (path to be confirmed by the spike; third-party source only).

**Independent Test**: kind e2e: provisioned pod (fake `agy` image variant) starts an Antigravity session; a real-`agy` smoke test, gated on a secret, starts a real session against the pinned binary and gets a text reply.

**Acceptance Scenarios**:

1. **Given** a provisioned target, **Then** the provisioning table offers `agy` at its pin (`offered.json`) and `agy --version` prints the pinned version (checked in the sandbox suite and the kind e2e).
2. **Given** no agy sign-in yet, **When** the user starts an Antigravity session, **Then** the web client shows agy's sign-in URL and a code field (the same sign-in surface Claude uses), and after the user pastes the code the session starts; **given** the sign-in Secret holds a valid cached sign-in, **Then** a session on a new or recreated pod starts with no prompt; **given** the sign-in expired, the session shows "authentication required" with a Sign in action, not a hang.
3. **Given** a session with Micold MCP tools enabled, **Then** the worktree has the agy MCP config pointing at Micold's tool server, and the file is not committed (ignored via the worktree's exclude file).
4. **Given** the real-`agy` smoke secret is absent (forks, PRs from outside), **Then** the smoke test skips visibly, never passes silently.

### Edge Cases

- `agy` older than the stdout-isatty fix (bug #76): the pinned version is at or above the fix; a startup probe fails the session with a clear notice if no `init` event arrives within 20 s.
- Slash commands and `control_request` in the input exit agy with code 2: the adapter never forwards them; client slash commands are not offered for agy.
- Daemon restart mid-session: the conversation id is persisted, and the session resumes with `--conversation <id>` (daemon state may be lost; the conversation lives in agy's own store).
- Concurrent sessions share agy's `~/.gemini` settings and conversation store: each session passes its own `--conversation`, never writes shared settings, and a test starts two sessions at once (M1).
- A relaunch (model/effort/interrupt fallback) racing an incoming user message: the message is queued and sent after the new process emits `init`; never dropped, never sent to the dying process.
- Browser differences: the picker and notices use the existing components; no browser-specific behaviour is added, and the capability flags make desktop and mobile web identical.
- `result.status` of `WAITING`/`INVALID`/`CANCELED`: mapped to turn outcomes by the contract; unknown values are shown as a notice, never dropped.

## Requirements *(mandatory)*

- **FR-001**: `AiCli` gains an `Antigravity` variant (command `agy`) in `AiCli::ALL`, with an `AiCliProvider` implementation (terminal-only methods explicit stubs), availability detection and serialisation that leaves existing sessions unchanged.
- **FR-002**: Structured sessions are provider-neutral: a stream adapter trait with a Claude adapter (existing behaviour, moved, not changed) and an agy adapter, both emitting `StructuredEvent`; the decode/encode half lives in `micold-core`, the process/control half in the daemon.
- **FR-003**: The agy adapter spawns `agy` with stream-json in and out, the session's mode flag, `--model`/`--effort` when chosen and `--conversation <id>` on every relaunch, and keeps one process across turns.
- **FR-004**: The adapter maps `init`, `step_update`, `result` and stderr notices per the contract, tolerating unknown fields and unknown `step_type`/`status` values.
- **FR-005**: Interrupt, model change and effort change work without `control_request`, as in US2; the conversation id is stored with the session.
- **FR-006**: Capability flags per provider are sent to the client; the client hides or adjusts controls from them, never from the provider name. All new strings go through the web app i18n catalog.
- **FR-007**: Permission modes for agy map to `--mode auto|default`/`--dangerously-skip-permissions` (the headless doc lists only auto and default; `init.permission_mode` request-review/always-proceed maps to them); new sessions start in Auto. No approval prompts are generated for agy.
- **FR-008**: `agy` is a row in the pinned provisioning table (`AiCliTable::pinned()`, version/checksum recorded in research.md, latest checked at implementation time) and baked into the sandbox image; the pod signs in with the user's Google subscription sign-in (jaro, 2026-12-18): agy's own browser sign-in flow surfaced in the web client, agy's own credential cache (file store, no keyring in pods) persisted in an `allowedSecrets` sign-in Secret owned by the orchestrator and mounted back for agy. Micold never reads, parses or reuses the tokens itself; only `agy` uses them. API key and ADC are not offered.
- **FR-009**: Micold MCP tools reach agy through a new `ToolServerSupport` variant (worktree config file) in `mcp/binding.rs`; the upstream credential relay is used only for upstream tools.
- **FR-010**: Every milestone ships an e2e test; agy e2e uses a fake `agy` replaying recorded stream-json, plus one real-`agy` smoke gated on a secret.
- **FR-011**: Terminal (non-structured) Antigravity sessions are out of scope (structured only, jaro 2026-12-06) and refused: `SessionKind::check` returns a new `KindRefusal` for Terminal + Antigravity, with a test.
- **FR-012**: The user guide documents Antigravity setup, capability differences and sign-in.

## Out of Scope

Terminal-mode agy; subagent visualisation beyond showing `subagent_info` as a plain tool-step detail; extracting or reusing a user's OAuth tokens (never); agy-specific settings editing UI.

## Open questions for jaro

Each has a recommended answer; the plan assumes the recommendation and does not block.

1. **Pod sign-in method.** DECIDED (jaro, 2026-12-18): use the Google subscription. agy's own sign-in flow runs in the pod and the web client shows its URL and code field; agy's cached credentials persist in the orchestrator-owned sign-in Secret. The spike T001 confirms where agy stores credentials when no keyring exists (file fallback, or a secret-service shim in the pod) and that a copied cache works on another pod. If agy needs a keyring, the pod runs a minimal secret-service with its store on the Secret mount.
2. **Terms of use.** Settled by jaro's choice of the subscription (2026-12-18). The design stays inside what the community answer says is allowed: Micold launches the official `agy` binary over stdin/stdout and never extracts OAuth tokens or calls Google endpoints itself.
3. **Interrupt semantics.** SIGINT then fall back to kill + `--conversation` relaunch (assumed), versus always kill + relaunch. **Recommended:** SIGINT first; the spike (T001) confirms whether agy's SIGINT ends the turn cleanly.
4. **Mid-turn model/effort change.** Apply at the next turn boundary (assumed) versus kill the turn. **Recommended:** next boundary.
5. **Default mode.** Auto per project rule; agy's `auto` semantics differ from Claude's (to be confirmed in the spike). **Recommended:** Auto, with the label showing agy's own name for it.
6. **Further modes (Accept edits, Plan).** Only a third-party cheat sheet (blog.austinss.com) lists `accept-edits` and `plan`; the official headless page does not. **Recommended:** do not offer them; the spike checks the real binary and adds them only if it accepts them in headless.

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
