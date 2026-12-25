# Implementation Plan: Remove what desktop windows left in the daemon

**Branch**: `claude/project-thread-43moxk` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2999-desktop-window-leftovers/spec.md`

## Summary

The daemon loses everything only a desktop window used: 35 messages towards it, the answers and notices that then have no
sender, the state behind them, and 21 stored settings (14 deleted, 7 turned into constants). The web client loses the
Notifications switch. A test in the orchestrator crate parses the three product crates and fails for a message without a sender.

The order protects the behaviour that stays: first the safety net (old settings file, older daemon, sender check, all red or
pinned), then the daemon tests move to the messages the orchestrator uses while the old messages still exist, then the code goes.
One milestone, one pull request (research D9).

## Technical Context

**Language/Version**: Rust (workspace toolchain), TypeScript for the client and `packages/protocol`

**Primary Dependencies**: serde, tokio, `alacritty_terminal`, all present. New dev-dependency of `micold-orchestrator` only:
`syn` (features `full`, `visit`; 3.0.6 is already in `Cargo.lock`), for the sender check (research D5)

**Storage**: `settings.json` and `projects.json` in the daemon's data directory (persistent volume). No PostgreSQL change

**Testing**: `cargo test` per crate, Jest and Playwright for the client, the check script suites

**Target Platform**: Linux pods; Chromium, Firefox and Safari

**Project Type**: Rust workspace (`micold-core`, `micold-daemon`, `micold-orchestrator`, `micold-e2e`) with a web client

**Performance Goals**: none new; the idle cost of a connection falls (no grid stream, no view state)

**Constraints**: `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97; an existing settings file needs no manual step

**Scale/Scope**: about 12 000 lines removed, tests included; about 1 000 added or ported

## Constitution Check

*GATE: passed before research, re-checked after design.*

- [x] **I. Test-First**: every task group starts with tests. For removals the red test is the sender check, which starts with an
  empty exception list and names all messages to remove; for the settings it is the old-file test. Behaviour tests are ported and
  green *before* the code they no longer need is removed. The end-to-end test runs a real daemon process under an orchestrator.
- [x] **II. Multi-Session Support**: per-session state (streams, inputs, sizes) is untouched. Removing the per-project attachment
  removes the only rule that let one viewer push out another.
- [x] **III. Worktree Integration**: worktree creation, deletion and rename stay. Including, excluding and refreshing by message
  go; the refresh after each worktree operation stays (`refresh_worktrees_and_broadcast`).
- [x] **IV. Kubernetes Runtime, User-Owned Data**: no runtime is added; `RepoClone`, a leftover of a retired one, goes. No file of
  the user is deleted. Only the 21 removed settings leave `settings.json`, at the daemon's own first save.
- [x] **V. TypeScript + React Native Client, Rust Core**: the client API types are regenerated from Rust, not edited by hand.
- [x] **VI. Linux Daemons, Web Client Reach**: no browser-specific code changes.
- [x] **VII. Documentation First-Class**: user guide and `docs/daemon.md` change in the same pull request (FR-017).
- [x] **VIII. Reusable UI Component Foundation**: one row leaves an existing `SettingsCard`; no component is added.

Principle IX (layout): the new test sits in the orchestrator crate's tests; no new module folder.

## Design

### 1. Settings (FR-003 to FR-007)

Full lists: [data-model.md](data-model.md), *Settings file*. Contract: [contracts/settings-file.md](contracts/settings-file.md).

- `crates/micold-core/src/platform/settings.rs`: `Settings` and `StoredSettings` lose the 21 fields, their defaults, clamps and
  tests. Serde already ignores unknown keys, so an old value of any type cannot fail the load.
- NEW `REMOVED_SETTINGS_KEYS: [&str; 21]`: `merged_with_existing` drops these from the old document before it lays the new values
  over it. The special case for `setup_commands` goes. Keys nobody knows and the keys #2492 owns (`daemons`, `next_daemon_id`,
  `legacy_default_daemon`, `daemon`, `RETIRED_SETTINGS_KEYS`) behave as before.
- The seven fixed values become constants beside the code that uses them ([data-model.md](data-model.md), *Fixed values*).
  Their setters and getters in `platform/catalog.rs` and `platform/state.rs` go.
- `mcp/policy.rs`: with cross-session access always "Auto", the `CrossSessionAccess` type, its parameter, the "Off" refusal and
  the "Confirm" branch go. `ConfirmOperation::SendInput` stays on the wire: an older daemon can still ask it (research D3).
- `sessions/attention.rs` (core): `NotificationKind(s)`, the threshold, `AttentionTracker`, `Claim`, `Reveal`,
  `notification_text` go. `TurnClock` keeps only what `paused_on_user` needs.

### 2. Protocol (FR-008 to FR-010, FR-013)

Full lists: [contracts/daemon-protocol.md](contracts/daemon-protocol.md).

- Control messages are JSON tagged by name (`protocol/codec.rs`), so removing a variant changes no other message.
- `PROTOCOL_VERSION` 132 → 133 with the usual paragraph in `version.rs`; the minimum stays 97.
- `ClientMsg::SettingsSet` loses the eleven fields of removed settings. An older daemon reads an absent `Option` as "leave it".
- `DaemonSettings` (the wire struct) loses the removed settings except three it keeps reporting because the web client shows or
  uses them: `default_ai_cli`, `plan_usage_enabled`, `plan_usage_warn_percent`. A new daemon fills them from the constants; an
  older one reports its own values and the orchestrator goes on using those (spec edge case).
- Grid frames: `Frame::Grid` leaves the codec. `Kind::Grid` stays a reserved header value that is refused like any frame the
  receiver cannot decode. `GridFrame` stays as the output type of `sessions/framer.rs`, which the agent tools read.
- The orchestrator already skips a daemon message it cannot decode (`Conversation::recv`), so the notices an older daemon still
  sends are harmless. `VIEW_RELAY_BUILD` stays: older daemons tell the web's view report by it.

### 3. Daemon state (FR-011, FR-012)

- `platform/server.rs`: the handlers, `view_stream`, `viewing`, `viewed_terminals`, `TerminalStreams`, `show_single_view`,
  `sync_terminal_streams`, `restart_view`, `stream_view`, and `stream_events` as far as only they use it.
- `platform/state.rs`: `Inner.attachments`, `ClientHandle.viewed`, `LiveSession.attached` (a request without a process means the
  primary one), `terminal_colors`' setter, `ssh_github_aliases`, `runs`, `attach*`, `detach`, `set_viewed`, `set_pane_layout`,
  `reveal_session`, `claim_attention`, `error_notice`, `release_attachments` (its view clean-up moves to the caller), the
  `*_on_attach` helpers.
- `sessions/attention.rs` (daemon): `Views` becomes one map from connection to the session in view. `WindowView` keeps its wire
  shape, `focused` included.
- `platform/logging.rs`: the ring of recent errors and the level reload handle go; logging itself is unchanged.
- Whole modules: `coordination/runs.rs` in the daemon and `coordination/runs/` in core except `parse_merge_tree_conflicts`, which
  `workspaces/git.rs` uses and which moves there; `sessions/pane_layout.rs`; the parts of `workspaces/attach.rs` that provider
  discovery does not use.
- `projects.json`: the pane layout and the last-viewed session of a project are no longer read or written
  (`workspaces/store.rs`, `workspaces/workspace.rs`). A file that holds them loads. Files of run groups on disk are left alone.
- **Rule for everything behind a removed message**: before deleting a function, `findReferences` on it. If a caller other than
  the removed handler or a test remains (agent tools, a kept message, start-up), it stays. Known stays: `interrupt` for
  `interrupt_session`; `refresh_worktrees_and_broadcast`; `repo_clone.rs` as used by `project_clone.rs`; session discovery and
  name recovery (called by the refresh); the structured event streams behind `ReadStructuredEvents`.

### 4. Web client (FR-001, FR-002)

- `platform/client_api/messages.rs`: `Settings.notifications` and `SettingsChange.notifications` go; schema, generated types and
  vectors are regenerated; `packages/protocol/src/{api.ts,mock/index.ts,real/RealOrchestratorApi.ts}` follow.
- `apps/client/src/features/fleet/DaemonSettingsSection.tsx`: one entry of `SWITCHES` goes, with `settings.notifications` in
  `i18n/en.json` and `i18n/pl.json`.
- UI rules (from `docs/development/ui-design-rules.md`, `ui-design` run on 2026-12-25, no deviation): `R-SPACE-3`
  (#spacing-scale) and `R-PRIN-4` (#principles), the remaining rows keep one equal gap; `R-CARD-1` (#cards), card unchanged;
  `R-DENS-1` (#density), row height unchanged. States: loading, failed load, failed save and busy stay as they are. Narrow: two
  rows, labels wrap, no sideways scroll, English and Polish.

### 5. Sender check (FR-014)

[contracts/sender-check.md](contracts/sender-check.md). A test of `micold-orchestrator`, because CI selects the changed crates and
all that depend on them (`scripts/ci/ci-plan.sh`), and the orchestrator depends on both others: every change of core, daemon or
orchestrator code runs it, in the required `test` job.

### 6. Tests that move (FR-015)

| Way of looking | Replaced by |
|---|---|
| `Attach` + `SetViewedSession` / `SetViewedTerminals`, grid frames | `TerminalLogOpen`, `TerminalLogBytes`; for screen text the framer through `read_session_output` |
| the same for a structured session | `ReadStructuredEvents { follow }` |
| `Attach` to receive the catalog | the `Welcome` catalog and `CatalogChanged` |
| `ScrollbackRequest` | `TerminalLogOpen` from a position |
| `AttentionClaim`, `AttentionGranted` | `unread` and `attention_seq` in `SessionSummary`, with `WindowView` |

Shared helpers move first: `crates/micold-daemon/tests/support/{conn,structured,attention}.rs`. Which file is ported and which
goes: [data-model.md](data-model.md), *Tests*. Tests that need a small scrollback, or another default agent, name the agent in
`SessionCreate`, or use a setter that exists only with the `test-env` feature.

### Requirement map and test layers

| Requirement | Where | Tested by |
|---|---|---|
| FR-001 | Design 4 | client API schema check, Jest, Playwright, orchestrator `ws_settings.rs` |
| FR-002 | Design 1, 3 | orchestrator `ws_view.rs`, daemon `connection/unread_state.rs`, Jest `needsYou.test.ts` |
| FR-003, FR-004, FR-005, FR-007 | Design 1 | core unit tests, FR-016's test |
| FR-006 | Design 1 | NEW daemon `settings/fixed_values.rs` on an old file; `mcp_cross_session.rs` |
| FR-008, FR-009, FR-010 | Design 2, 3 | sender check |
| FR-011 | Design 3, *Rule* | daemon `mcp/`, `structured_*`, orchestrator end-to-end tests |
| FR-012 | Design 3 | `attention.rs` unit tests, `unread_state.rs`; review by reading |
| FR-013 | Design 2 | wire fixtures of version 132, `ws_settings.rs` on an older daemon |
| FR-014 | Design 5 | its own cases on small sources |
| FR-015 | Design 6 | the ported tests; [data-model.md](data-model.md) *Tests* |
| FR-016 | [quickstart.md](quickstart.md) A | NEW orchestrator test with a real daemon process |
| FR-017 | Docs tasks | docs build, `check-user-guide-updated.sh`, quickstart B |

## Project Structure

### Documentation (this feature)

```text
specs/2999-desktop-window-leftovers/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
└── contracts/{daemon-protocol,settings-file,sender-check}.md
```

### Source Code (repository root)

```text
crates/micold-core/src/platform/{settings.rs,mcp/policy.rs,mcp/tools.rs,client_api/messages.rs}
crates/micold-core/src/platform/protocol/{messages.rs,codec.rs,version.rs}
crates/micold-core/src/{sessions/attention.rs,sessions/pane_layout.rs,coordination/runs/,workspaces/}
crates/micold-daemon/src/platform/{server.rs,state.rs,catalog.rs,logging.rs,mcp/tools.rs}
crates/micold-daemon/src/{sessions/attention.rs,coordination/runs.rs}
crates/micold-orchestrator/src/fleet/{directory.rs,client.rs,peer.rs}
crates/micold-orchestrator/tests/orchestrator/{protocol_senders.rs,old_settings_file.rs}   # NEW
crates/micold-daemon/tests/settings/fixed_values.rs   # NEW
packages/protocol/, apps/client/src/{features/fleet/DaemonSettingsSection.tsx,i18n/}
docs/daemon.md, docs/user-guide/{web-client.md,agent-tools.md}
```

**Structure Decision**: existing crates and folders; three new test files, no new source module.

## Complexity Tracking

No constitution violation. One deviation from the autopilot's size rule (about 800 changed lines a milestone): the change is one
pull request at the owner's wish, and most of it is deletion (research D9). Each task stays within the task-size gate.
