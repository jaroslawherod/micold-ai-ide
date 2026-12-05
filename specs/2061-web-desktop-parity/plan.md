# Implementation Plan: Web client replaces the desktop app (feature parity)

**Branch**: `claude/project-thread-d4uyd2` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2061-web-desktop-parity/spec.md`

## Summary

An epic in seven milestones (M1a, M1b, M1c, M2 to M5). M1a-M1c and M2 (planned in full here) let a
signed-in user start, drive, rename and end sessions from the browser with a live terminal. M1a-M1c
deliver start, type, resize, scrollback and end; M2 adds rename, paste, switching and lost-connection
handling. The mechanism: the daemon gains an in-memory byte-addressed
**output log** per PTY process (research R1), the orchestrator's `/api/ws` gains session-control
requests and a resumable terminal stream (contracts/terminal-ws.md, superseding 1732's
`terminal_not_supported` for terminal output), and the web client renders the stream with xterm.js
6 (R2) behind translated dialogs (en, pl). M3-M5 are outlined only; each gets its own plan pass when
it starts, because their specs are provisional (spec US2-US4).

## Technical Context

**Language/Version**: Rust (workspace toolchain) for core, daemon and orchestrator; TypeScript ~5.9
with React 19 / React Native Web 0.21 / Expo 58 for `apps/client` and `packages/protocol`.

**Primary Dependencies**: existing — tokio, tokio-tungstenite, serde, schemars (client API schema),
alacritty_terminal (daemon VT), zustand, @formatjs/intl. New (npm, checked 2026-12-01, `latest`
tags): `@xterm/xterm` 6.0.0, `@xterm/addon-fit` 0.11.0, `@xterm/addon-unicode11` 0.9.0, pinned exactly as
reviewed (no auto-drift; changing a pin needs a ledger *Decisions* note, T017). No new crates.

**Storage**: none new. The output log is memory only (4 MiB ring per running PTY process); rename
reuses the catalog's persisted worktree display name (R7).

**Testing**: `cargo test` (micold-core unit tests for the log and messages; micold-daemon
`tests/orchestrator/` integration over a real socket, as `ws_read_session.rs` does); Jest +
Testing Library for the client; Playwright `e2e/stack/` in Chromium, Firefox and WebKit for SC-001
to SC-004; `e2e/pseudo.spec.ts` for SC-005.

**Target Platform**: Linux daemons and orchestrator; the web client in Chromium, Firefox, WebKit.

**Project Type**: web client + Rust service (orchestrator and daemon in `micold-daemon`).

**Performance Goals**: keystroke-to-echo p95 < 100 ms on loopback (SC-002); a several-MB burst does
not freeze the page (xterm writes are batched per animation frame by xterm itself; the client never
holds more than one pending write queue per session).

**Constraints**: text frames only on `/api/ws` (R6); per-socket per-terminal unsent-output cap 1 MiB
→ gap (R5); every new string in en and pl catalogs (FR-010), including one catalog key per daemon refusal `reason` code (T022-T023); D1 authz isolated in one function (R8).

**Scale/Scope**: M1a-M2 add ~8 client-API request kinds, 3 daemon messages, 1 daemon module, 4 client
screens/dialogs.

## Constitution Check

| Principle | Status |
|---|---|
| I Test-first | Each implementation task follows its failing-test task; the log and stream-state logic are pure (core / `stream.ts`) and unit-tested first. |
| II Multi-session | Streams are per session per socket; back-pressure cap keeps one session from stalling another (R5); two tabs both receive output. |
| III Worktree integration | Sessions are created in an existing location (worktree); M2 adds worktree creation. |
| IV Local-first storage | No new persistence; log is memory only. |
| V TS + RN client, Rust core | Client in TS/RNW; protocol types generated from Rust. xterm is DOM-only, isolated in a `.web.tsx` file; native shows a translated "web only" note (native is out of scope). |
| VI Linux daemons, web reach | Three-browser stack e2e. |
| VII Docs | `docs/user-guide/web-client.md` updated in M1c and M2 (sessions, terminal, the 4 MiB / 10 000-line caps). |
| VIII Reusable UI | Dialogs use the existing react-native-paper components and theme tokens; the confirmation dialog is one component reused for End. |

No violations; Complexity Tracking empty.

## Project Structure

### Documentation (this feature)

```text
specs/2061-web-desktop-parity/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── contracts/terminal-ws.md
└── autopilot.md
```

### Source Code (M1a-M2)

```text
crates/micold-core/src/
├── terminal_log.rs                 # NEW: byte ring, read_from/gap logic (pure)
├── client_api/messages.rs          # new RequestBody/ServerBody variants, Session fields
├── client_api/classify.rs          # Write access for the new kinds
└── protocol/messages.rs            # TerminalLogOpen/Close, TerminalLogBytes/Gap/Reset
crates/micold-daemon/src/
├── supervisor.rs                   # reader thread appends to the log (epoch per start)
├── server.rs                       # serve TerminalLogOpen/Close on a connection
└── orchestrator/
    ├── authz.rs                    # NEW: may_drive (D1)
    ├── terminal.rs                 # NEW: per-socket OpenTerminal, cap → gap
    ├── directory.rs                # create/input/resize/end/rename via the daemon link
    └── ws.rs                       # dispatch the new request kinds
crates/micold-daemon/tests/orchestrator/ws_terminal.rs, ws_session_control.rs   # NEW
packages/protocol/
├── schema/client-api.schema.json, src/generated/client-api.ts   # regenerated
├── src/api.ts                      # OrchestratorApi: sessions + terminal stream
├── src/real/RealOrchestratorApi.ts # request/stream over the socket, reopen on reconnect
└── src/mock/                       # mock sessions with an echo terminal
apps/client/src/
├── features/terminal/stream.ts     # NEW: resume/dedupe/state machine (pure)
├── features/terminal/TerminalView.web.tsx, TerminalView.tsx     # NEW
├── features/session/NewSessionDialog.tsx, EndSessionDialog.tsx, RenameDialog.tsx  # NEW
├── features/session/SessionContent.tsx, features/sidebar/*      # open terminal, names, actions
└── i18n/en.json, pl.json
apps/client/e2e/stack/terminal.spec.ts, e2e/pseudo.spec.ts
docs/user-guide/web-client.md
specs/1732-client-ws-api/contracts/ws-protocol.md                # amended (FR-012)
```

**Structure Decision**: existing layout; new logic goes where its tests can run without a GUI
(`micold-core`, `stream.ts`).

## Milestones (epic)

| ID | Scope | Plan depth |
|---|---|---|
| M1a | Daemon byte log, client API and daemon protocol types, `authz::may_drive` (T001-T011); tests only | full (this plan) |
| M1b | Orchestrator session control (create/end/providers) and terminal stream over `/api/ws` (T012-T016); tests only | full (this plan) |
| M1c | Web client: new-session and end dialogs, xterm terminal (type, resize, scrollback on attach, resume/gap), en+pl, e2e (T017-T030); FR-001-FR-008, FR-010-FR-012 | full (this plan) |
| M2 | Rename, paste, switching sessions, lost connection, latency and resume proof (T031-T042); FR-009, FR-013 | full (this plan) |
| M3a-M3e | US3: structured sessions (FR-030); see *M3 plan* below | planned 2026-12-01 |
| M4a-M4c | US2: projects and worktrees (FR-020, FR-021); see *M4 plan* below | planned 2026-12-01 |
| M5 | US4: review, navigation, settings, daemon management, terminal extras (FR-040); SC-006 sign-off | own plan pass |

## M3 plan (US3: structured agent sessions)

Planned 2026-12-01 by the M3 unit (coordinator decision: structured sessions before projects, so
US3 is M3 and US2 is M4). The daemon already runs structured Claude Code sessions for the retired
desktop (features 938, 941, 942, 1554); the web gap is the orchestrator relay and the client UI.
Too large for one ~800-line PR, so it ships in five milestones, each with its own deliverable:

| ID | Scope | Scenario |
|---|---|---|
| M3a | Backend: create a structured session, follow its transcript live, send a prompt over `/api/ws` (contracts/structured-ws.md); tests only | US3-1 (server side) |
| M3b | Client: transcript view (rich text, tool calls, status), composer, structured choice in New session, en+pl, stack e2e | US3-1 |
| M3c | Permission prompts and the effort switch: relay `permission_requested`/`permission_resolved`, `answer_permission`, `set_effort`; client cards and picker | US3-2 |
| M3d | Attention list and notifications, usage and subagents, composer attachments | US3-3; inventory |
| M3e | Carry-overs: terminal re-open after a supervised restart (T042a, daemon `restarting` signal), M1b review-A items, LRU cap on hidden terminals, `.xterm` test hook out of production builds | Edge *Connection lost* |

**Design (M3a).**

- **Live transcript without displacing the desktop.** `ClientMsg::ReadStructuredEvents` gains
  `follow: bool` (serde default `false`, so the one-shot read is unchanged). With `follow: true`
  the daemon serves the history then each live event to that connection with the existing
  `stream_events` task, held per session per connection and aborted when the connection ends or a
  second follow replaces it. No attach, lock or view is taken (#1732 R9 holds). The schema hash
  changes: an old daemon shows `needs_update` (Risks).
- **Orchestrator.** `open_transcript` opens a dedicated conversation per socket per session (as
  `open_terminal` does), answers `transcript_opened` with the history as entries, then pushes each
  live event as `transcript_entries`, converted by the same `entries()` mapping `read_session`
  uses. `close_transcript` and the socket's end drop it. The relay's outbox is bounded; a socket
  that falls behind is sent `transcript_reset` and must re-open (no gap semantics for entries).
- **Prompt.** `send_prompt {daemon, session, text}` sends `SessionUserMessage` (no images in M3a)
  and answers `ok`, or `refused` with the daemon's refusal reason. Write access, D1 `may_drive`.
- **Create.** `create_session` gains `structured: bool` (default `false`); `true` with a provider
  creates `SessionKind::Structured`; with `kind: "terminal"` it is refused `not_structured`.

## M4 plan (US2: projects and worktrees)

Planned 2026-12-01 by the M4a unit. The daemon already serves every project and worktree operation
the retired desktop used (features 002, 016, 027, 029); the web gap is the orchestrator relay and
the client UI. GitHub issues, Jira tickets and PR/CI status ran `gh` and Jira calls on the
desktop's machine (features 034, 533, 1123), so they need their own design for where those calls
run now. Three milestones:

| ID | Scope | Scenario |
|---|---|---|
| M4a | Backend: `add_project`, `forget_project`, `list_branches`, `create_worktree` (new, local, remote branch), location `status` (contracts/projects-ws.md); tests only | US2-1, US2-2 (branches), US2-4 (server side) |
| M4b | Client: Add project and Forget (confirm) dialogs, New worktree dialog with branch typeahead, worktree state icon, start a session in the new worktree; en+pl; stack e2e | US2-1, US2-2 (branches), US2-4 |
| M4c | Issue and ticket sources and PR/CI/issue status: design pass first (daemon-side `gh` and Jira, research), then relay and UI | US2-2 (issue, ticket), US2-3 |

**Design (M4a).** Each request is one conversation with the owning daemon, as `rename_session` is:
send the `ClientMsg`, wait for `OperationOk`/`OperationError` of `REQ`, map an error to `refused`
with the daemon's reason. `add_project` gates on `RepoRootQuery` (the desktop's FR-001a gate)
because the daemon's `ProjectAdd` accepts any folder. `create_worktree` maps `from` to
`CreateMode` (`NewBranch`, `ReuseLocal`, `TrackRemote`) and names the directory with
`naming::dir_name_from_branch`, so the location id is known before the feed shows it. Location
`status` is optional on the wire, so older clients and the mock fixture are unchanged.

## M4c design (T072, 2026-12-01)

**Where the calls ran.** The retired desktop listed GitHub issues with the user's own `gh` login
(`micold_core::github::load_listing`, `list_args`, `search_args`), read Jira with a per-project
token stored on the desktop machine (`store::jira_token_path`), and polled PR/CI status with `gh`.
The daemon stores only the Jira switch, connections and base URLs ("never holds a token",
`ServiceSettings.jira_connections`) and has no issue, ticket or PR/CI message. Its only GitHub
credential is the scoped session token (`gh_shim`, `credential_config`), chosen per repository for
agent sessions.

**Where they run now.** On the daemon that owns the project (it has the checkout and its
`origin`), behind new `ClientMsg` requests relayed by the orchestrator as M4a's are: `list_issues`
/ `search_issues` (GitHub), `list_tickets` / `search_tickets` (Jira, the saved JQL filter),
`location_review_status` (PR, CI, issue state of a worktree's branch), and `create_worktree` gains
`from: issue | ticket` (branch named by the desktop's issue/ticket naming). The web never sees a
token. **Credential (D7, jaro 2026-12-02, option A):** the daemon uses its own machine's `gh` login
(the `gh` found as `DaemonState::issue_lookup` finds it: the project's environment-include `PATH`,
then the daemon's) and, for M4c3, a Jira token file on that machine. The web never sends, stores or
sees a token; a daemon without `gh` or without a sign-in answers a typed refusal the client
translates (`gh_missing`, `not_signed_in`, ...). The scoped session token stays for agent sessions
only.

**M4c1 wire.** Protocol 87 → 88: `ClientMsg::IssueList {project, search}` →
`OperationResult::Issues {issues, total_open, complete}` (the desktop's `load_listing`, or
`search_open` for a search), and `ClientMsg::ReviewStatus {project}` →
`OperationResult::ReviewStatus {rows, pull_requests, issues}`: per included worktree its branch, the pull request
`PullRequestSource::read` shows for it (number, title, url, state, checks, review, `conflict`) and, when the
directory names an issue number, whether that issue is open. Pull request status is a daemon setting, off by
default: then no PR is read and `pull_requests` is `false` (likewise `issues`), so the client can show "off"
rather than "none". Issue state reads run 6 at a time within a 12 s budget (an unreadable one is left out; all
failing refuses with their reason). A failure is `OperationError {kind: Refused}` whose `detail` is the code.
The orchestrator relays them as `list_issues` and
`review_status` (read requests). Creating a worktree from an issue goes with the picker (M4c2):
the client names the branch from the issue and sends `create_worktree` as for a new branch.

**Sub-milestones.**

| ID | Scope | Scenario |
|---|---|---|
| M4c1 | GitHub: daemon issue list/search + PR/CI/issue status with the D7 credential; orchestrator relay; tests only | US2-2 (issue), US2-3 |
| M4c2 | Client: issue picker in New worktree, status badges on worktrees; en+pl; stack e2e (fake `gh`) | US2-2 (issue), US2-3 |
| M4c3 | Jira: daemon ticket list/search with the D7 credential, relay, client ticket picker; en+pl | US2-2 (ticket) |

**M4c3 wire (2026-12-02).** Protocol 88 → 89: `ClientMsg::TicketList {project, search}` →
`OperationResult::Tickets {tickets, total_open, complete}`, relayed as `list_tickets`. The daemon
reads the connection from its settings and the token from its own `<data_dir>/jira/<project
id>.token` (the desktop's file and name), and calls Jira Cloud with the desktop's adapter (ported to
the daemon: listing and search only). M4c3 is split: M4c3a backend (tests only) now, M4c3b client
ticket picker after M4c2's issue picker merges, since it lives in the same New worktree dialog.
Saving a token from the web is M5 (settings).

## M5 design (T045, 2026-12-02)

US4 is too large for one PR (milestones rule 3), so M5 is split by the inventory's M5 line:
M5a quick switcher (client only, the snapshot already holds every session, worktree and project);
M5b navigation (back/forward, keyboard, header, breadcrumb, status bar; client only); M5c/M5d
settings (backend relay of the daemon's settings, then the client: label mapping, PR status flag,
GitHub API base, container name, Jira token); M5e/M5f review (diff, file tree, PR comments,
replies, reviewed marks; backend, then client); M5g daemon connections, terminal extras and the
web view report, closing SC-006. Each later part writes its own tasks before it starts.

The quick switcher lists sessions only: a worktree has no screen of its own in the web client, so
typing a worktree's (or project's) name lists that worktree's sessions. Matching is every typed word
as a case-insensitive substring of "project worktree session"; order is the sidebar's.

## M5c design (T092, 2026-12-03)

The M5c line (label mapping, PR status flag, GitHub API base, container name, Jira token save) is
split again by what the daemon's protocol already carries. **M5c** relays the settings the daemon
already sends in `Welcome` (`DaemonSettings`) and already takes in `SettingsSet`, so it needs no
daemon protocol change: `get_settings {daemon}` (read) and `update_settings {daemon, ...}` (write),
both answered `settings` with the daemon's settings after the change, read from a fresh `Welcome`.
The web sees a named subset, not the whole struct: `pull_requests` (`pr_status_enabled`),
`github_issues`, `jira`, `worktree_guard`, `notifications` (`desktop_notifications`),
`save_terminal_history`, and the read-only `default_provider`. A daemon refusal to save is
`refused` with reason `io_failed`. **M5c2** carries what needs a daemon protocol change: saving a
project's Jira token into the daemon's `<data_dir>/jira/<project id>.token` (a new `ClientMsg`) and
the label mapping, which lives in the daemon's catalogue, not in `DaemonSettings`. The GitHub API
base and the container name are daemon configuration-file keys (`daemon.toml`), not settings a
client sets; the web shows them read-only at most, decided in M5d. Contract:
contracts/settings-ws.md.

## M5c2 design (T096, 2026-12-03)

Protocol 90 → 91. Two settings live outside `DaemonSettings`, so each gets its own daemon request,
relayed by the orchestrator as M5c's are (contract: contracts/settings-ws.md, *M5c2*).

- **Jira token.** `ClientMsg::JiraTokenState {project}` and `JiraTokenSet {project, token}` (a
  `None` token removes it), both answered `OperationResult::JiraToken {saved}`. The daemon writes
  `<data_dir>/jira/<project id>.token` with `owner_only::write` (mode 0600, the desktop's file and
  name, the one `jira_reads` reads); a token is trimmed and must not be blank (`ApiToken::parse`,
  else refused `invalid_token`). The token goes one way: no reply, log line or error carries it,
  and the web reads only `saved`. Client API: `get_jira_token {daemon, project}` (read) and
  `set_jira_token {daemon, project, token}` (write), answered `jira_token {saved}`.
- **Label mapping.** `ClientMsg::LabelMappingGet` and `LabelMappingSet {entries}`, both answered
  `OperationResult::LabelMapping {entries}` (the mapping read back from the settings file). The
  daemon checks a mapping with `issue_types::validate_mapping` (refused `invalid_mapping`, detail
  names the first bad entry) and writes only `issue_label_types` in one `update` of the settings
  file, leaving every other field as the file has it. Client API: `get_label_mapping {daemon}`
  (read) and `set_label_mapping {daemon, entries}` (write), answered `label_mapping {entries}`.
- A failed write is `refused` `io_failed`. Authorization is D1's `may_drive`, as `update_settings`.

## M5d design (T100, 2026-12-03)

Client only, over M5c/M5c2's messages; no daemon or orchestrator change. The Settings dialog (header
button) has a section per online daemon: the six switches (`updateSettings` with the one that
flipped, the section then shows the daemon's answer, so a refused save leaves the switch and says
"Not saved: <reason>", including `io_failed`, the T095 deferral), the read-only default provider, the
label mapping editor (checked for blank, repeated and unknown types before sending; the daemon checks
again), and, while Jira is on, one token field per project (cleared after saving; only `saved` is
shown). `pull_requests: false` shows "PR status off" beside the switch, as the sidebar already does
from the review reading. The New worktree dialog reads `get_label_mapping` and names an issue's or
ticket's branch type by it; the client's mirrored default is only the fallback until it is read or if
the read fails.

- **GitHub API base and container name: deferred, not shown.** They are `daemon.toml` keys; the
  daemon's `Welcome` carries neither, so showing them read-only needs a new daemon protocol field
  (and an orchestrator reply). Nobody changes them from a client, so it is not worth a protocol bump
  here; a later milestone may add them to `settings` if wanted.
- **GitHub tokens (proposed M5d2; built differently, see *M5d2 design*).** `github_tokens` is a key of `KubeSettings`
  (crates/micold-core/src/kube/settings.rs): a deployment-level opt-in that delivers stored GitHub
  tokens into a pod's startup Secret, not a `DaemonSettings` field, and a token pasted from the web
  would need a store on the orchestrator or the daemon. Design note: a `ClientMsg` pair on the
  daemon that owns the deployment (`KubeTokensState`/`KubeTokenSet {project?, token}`, token one
  way like the Jira token, never read back) plus a read/write of the `github_tokens` opt-in
  (warning about who can read Secrets), relayed as `get_github_tokens`/`set_github_tokens`; then a
  "GitHub tokens" section in the dialog. It needs protocol 91 to 92 and a security review of where
  the token is kept, so it is a separate milestone.

## M5d2 design (T104, 2026-12-03)

Resolves the "GitHub tokens (proposed M5d2)" note of *M5d design* differently from its first sketch:
the opt-in and the token live **on the daemon**, not in the Kubernetes deployment's settings
(`KubeSettings.github_tokens` is the desktop's delivery of its own stored tokens into a pod's startup
Secret and stays as it is). A cluster daemon has no `gh` login and no desktop store, so the web
pastes a fine-grained token straight to the daemon that needs it.

- **Wire (protocol 91 to 92).** `ClientMsg::{GithubTokensState, GithubTokensEnable, GithubTokenSet}`
  answered `OperationResult::GithubTokens {enabled, saved}`; client API `get_github_tokens`,
  `set_github_tokens {enabled}`, `set_github_token {token|null}` answered `github_tokens`
  (contracts/settings-ws.md *M5d2*). The token is a `SecretText`: redacted in `Debug`.
- **Store.** `micold_core::github_tokens`: `<data_dir>/github/token` (owner-only, written with
  `owner_only::write`) and the marker `<data_dir>/github/enabled`. Not in the daemon's settings
  file, because the git credential helper and the `gh` shim are separate processes that read files
  on every call and need no settings parser; the marker keeps the opt-in beside the token.
- **Use.** `credential_config::with_stored_token` adds the token to a loaded `DaemonConfig` as a
  `github.com` entry while the opt-in is on and a token is stored: `git-credential get`, `gh-token`
  and `supervisor::config_git_edits` (so a session's git gets the helper for github.com even when
  the file names no token) all call it; add by URL's own clone (`project_clone::run`) uses a helper
  that reads the file (`repo_clone::stored_token_credential_config`), so the token is in no argument.
- **Never sent back, never logged.** The reply has `enabled` and `saved` only; a failed write logs
  the error kind, not the value; the refusal texts do not carry it. Tested over the WS (replies) and
  with a captured log (`ws_settings.rs`).
- **Security note shown in the dialog.** The token is stored on the daemon's machine and readable by
  anyone who can read that machine's files as that user; give it only the access needed.
- **Client.** `OrchestratorApi.getGithubTokens/setGithubTokensEnabled/setGithubToken`, mock and real;
  a "GitHub token" block in each daemon's section (opt-in switch, token field, save/remove), en + pl.

## M5e design (T109, 2026-12-03)

The M5e line (review backend) is larger than one PR (milestones rule 3), so it is cut by what each
piece needs. The changes list and a file's diff are #2098's (`list_changes`, `file_diff`); this
epic does not re-plan them. Review **comments** already live on the daemon, as the desktop used
them: `ClientMsg::ReviewEdit` (add, set text, delete, clear sent, discard pending, mark by hand,
reanchor, set reviewed) answered `Ack`, `ClientMsg::ReviewSend`, and the push `DaemonMsg::
ReviewChanged`, which a client gets only after it attaches to a project. The orchestrator attaches
to nothing (it opens one request per conversation, as for `ChangeList`), so what is missing is a
**read**.

- **M5e (T109-T112): the daemon read.** Protocol 93 to 94: `ClientMsg::ReviewRead {req, project,
  worktree_dir}` answered `OperationResult::Review {comments, sending, marks}` (the entry exactly as
  `ReviewChanged` carries it; an entry with nothing answers empty lists). A project the catalog does
  not list or a worktree it lacks is `NotFound`, as `ReviewEdit` (W2). Read only: it takes no lock
  beyond the state's, writes nothing and loads the project's review file on first use, as the push
  on attach does. Tests: `protocol_roundtrip`, `schema_hash`, a daemon test over the socket that
  edits through `ReviewEdit` and reads back (comments, sending flag, empty entry, refusals).
  Tests only; nothing reaches the web yet.
- **M5e2 (own tasks): the web relay.** `get_review {daemon, project, location}` and `edit_review
  {..., edit}` over `/api/ws` (edit: `add`, `set_text`, `delete`, `clear_sent`, `discard_pending`,
  `mark`), both answered `review {comments, sending}` read after the edit; web-shaped comment type
  (id, path, side, start, end, quote, text, status draft/sent/applied/answered, reply, pr number),
  classify (read / write), schema and TS types, real and mock `OrchestratorApi`. M5e3 extends the
  web `review` answer with the reviewed marks (M5e2's answer carries comments and `sending` only).
- **M5e3 (own pass): reviewed marks, PR diff, send.** A mark is made on a file's change id, which
  only the daemon can compute from the working tree (`GitCli::whole_change`), so the web sends
  `set_reviewed {path, reviewed}` and the daemon fills the id; a pull request's diff is fetched by
  the daemon's `gh` (the desktop used `split_pr_diff`) and answered per file; `send_review` types
  the drafts into the entry's session. Needs its own design for the change-id read and the `gh` call.
- **M5f: the client** (review tab, file tree, line comments, marks) on M5e2/M5e3 and #2098.

## M5e3 design (T116, 2026-12-03)

M5e3 as planned (marks, a pull request's diff, send) is more than one PR, so it is cut: **M5e3**
the working tree's reviewed marks and send, **M5e4** a pull request's diff and everything scoped
to a pull request (its comments' anchors, its marks, its send).

- **Change ids are a daemon read.** A mark is made on a file's change id, which only the daemon
  can compute from the worktree (`GitCli::whole_change`). Protocol 94 to 95 adds
  `ClientMsg::ChangeIds {req, project, worktree}` (the location as `ChangeList` names it: `None`
  is the root) answered `OperationResult::ChangeIds {ids: Vec<FileChangeId {path, change}>}`,
  sorted by path; a file whose id git could not read is left out (it cannot be marked). Same
  scope as `ChangeList` (`scope_of`: `HEAD` for the root and a repository without a commit, the
  merge-base otherwise), same refusals (`change_reads::resolve`: `NotFound`, `not_a_repository`,
  `worktree_dir_gone`, `git_failed`). Read only. The existing `ReviewEditOp::SetReviewed` stays
  the only write: the orchestrator fills its `change` from this read, so the daemon wire gains one
  read, no second write path.
- **`set_reviewed {daemon, project, location, path, reviewed}`** (write). The orchestrator reads
  `ChangeIds`, then sends `ReviewEdit SetReviewed {scope: WorkingTree, path, change}`
  (`None` when `reviewed` is false), then `ReviewRead`, on one conversation. Marking a file that
  has no id (not changed, or unreadable) is `refused` `not_changed`; unmarking never needs the
  read.
- **Marks in the `review` answer.** `review {comments, sending, marks}`; `marks[]` is
  `{path, pr?, current?}`. For a working-tree mark, `current` is true when the mark is on the
  file's change id now, false when the file changed since (desktop's "changed since") or is no
  longer changed; the orchestrator reads `ChangeIds` for it only when the entry has a working-tree
  mark. A pull request's mark carries no `current` until M5e4 reads its diff.
- **`send_review {daemon, project, location}`** (write): `ClientMsg::ReviewSend {outdated: [],
  pr: None}`, waited on (the daemon answers once the prompt is typed into the entry's session),
  then `ReviewRead`; answered `review`. The daemon's refusals (no session, nothing to send, a send
  in progress) come back as `refused` with the kind in snake_case, as `edit_review`. `outdated`
  stays empty: the web does not yet judge comments outdated (M5f).
- **Mock and real `OrchestratorApi`**: `setReviewed`, `sendReview`; the mock marks a file current
  and turns drafts into sent comments.
- **M5e4 (own pass):** the daemon fetches a pull request's diff with its `gh` (`gh pr diff`,
  `split_pr_diff`), answers it per file with change ids; `add` with a pull request anchor; marks
  and send scoped to a pull request.

## M5e4 design (T121, 2026-12-03)

M5e4 as planned (a pull request's diff, its anchors, marks and send) is again more than one PR, so
it is cut: **M5e4** the daemon's read of a pull request's files (tests only, as M5e was),
**M5e5** the web relay scoped to a pull request (its file list and per-file diff over `/api/ws`,
`add` with a pull request anchor, `set_reviewed` and `send_review` with `pr`, `current` on a pull
request's marks), then **M5f** the client.

- **The read is the daemon's, with its own `gh`.** Protocol 95 to 96 adds
  `ClientMsg::PrChanges {req, project, number}` answered `OperationResult::PrChanges {files,
  total, omitted, ids}`: the daemon runs `PullRequestSource::diff` (the `gh api` call the desktop
  used, `diff_args`, through `DaemonState::github_source`, so a test injects a fake), splits it
  with `split_pr_diff`, and answers the rows as `ChangeList` does (`ChangedFile`, sorted by path,
  at most `CHANGE_LIST_CAP`, `total` and `omitted`) with each file's change id from
  `pr_change_ids` (`ids`, sorted by path; a file without a patch is left out). The patch text
  stays on the daemon: M5e5 adds the per-file diff read. Read only.
- **Refusals** are `github_reads`' codes (`gh_missing`, `no_github_remote`, `not_signed_in`,
  `rate_limited`, `github_unavailable`, `github_failed`), plus `pr_too_large` for GitHub's HTTP
  406 (`DiffReadFailure::TooLarge`) and `github_disabled` while pull request status is off in
  Settings (the same switch that hides pull requests, feature 040 FR-030). A project that is not a
  repository is refused as `ReviewStatus` is.
- **Why the ids here:** a pull request's mark (`ReviewEditOp::SetReviewed {scope: Pr(n)}`) is made
  on `pr_change_ids`' id, and its `current` compares with it, so M5e5 needs only this one read for
  both.

## M5e5 design (T124, 2026-12-03)

M5e5 as planned (a pull request's file list and per-file diff, its anchors, marks and send) is
again more than one PR, and its anchors and send need what no daemon read gives the orchestrator
yet: a pull request's head branch and head commit (`PrAnchor`, `PrSend`). It is cut: **M5e5** the
pull request's file list and its reviewed marks over `/api/ws` (no protocol change, on
`PrChanges`), **M5e6** a daemon read of one pull request file's diff with the head commit it was
read at (protocol 97), its web relay, `add` with a pull request anchor and `send_review` with `pr`.

- **`list_pr_changes {daemon, project, pr}`** (read), answered `pr_change_list {files, total,
  omitted}`: the daemon's `PrChanges` rows as `change_list` maps them (`ChangedFile`); its
  refusals (`github_disabled`, `pr_too_large`, `gh_missing`, ...) come back as `refused` with the
  code, as `list_changes`. A pull request is a project's, not a location's, so no location.
  `pr` 0 is refused `invalid_input`.
- **`set_reviewed` gains `pr?`.** With `pr`, the orchestrator reads `PrChanges` and marks
  `ReviewEdit SetReviewed {scope: Pr(pr), path, change}` on that id, on one conversation with the
  read back; a file without an id in the pull request is `refused` `not_changed`; unmarking needs
  no read.
- **`current` on a pull request's marks.** On a `review` answer the orchestrator reads
  `PrChanges` once per pull request that has a mark (an unreadable one leaves its marks'
  `current` absent, as the working tree's); a mark is current when it is on the file's id now.
- **Mock and real `OrchestratorApi`**: `listPrChanges`, `setReviewed(..., pr?)`.

## M5e6 design (T128, 2026-12-03)

M5e6 as planned (a per-file pull request diff with its head commit, its web relay, `add` with a
pull request anchor, `send_review` with `pr`, client strings) is again more than one PR, so it is
cut: **M5e6a** the daemon reads (protocol 97, tests only, as M5e and M5e4 were), **M5e6b** the
web relay, the anchor, the send and the client strings.

- **The head is read from the location's branch.** No source call answers a pull request's head
  by number, and comments and sends live on a location, so both reads name a worktree: the daemon
  takes its branch from the catalog and asks `PullRequestSource::list_branches` (the desktop's
  list, feature 1003) for its pull requests; `number` not among them is refused `pr_not_found`,
  a worktree without a branch (or unknown) `not_found`.
- **`ClientMsg::PrHead {req, project, worktree, number}`** answered `OperationResult::PrHead
  {pr: PrSend}`: number, title, head branch, state and head commit, exactly what `ReviewSend`'s
  `pr` carries, so M5e6b's `send_review` with `pr` is this read then `ReviewSend`.
- **`ClientMsg::PrFileDiff {req, project, worktree, number, path, force_large}`** answered
  `OperationResult::PrFileDiff {diff: ChangeFileDiff, pr: PrSend}`: the head is read first, then
  `PullRequestSource::diff`, `split_pr_diff`, the file's patch through `parse_unified` and mapped
  as `ChangeDiff` maps it; `force_large` as `ChangeDiff`'s (a file `PrChanges` flags `large` is
  answered `TooLarge` without it). The head is read again after the diff, and a push between the
  two is refused `pr_moved`, so the answer's head is the one its lines came from. A path not in the
  pull request is refused `not_in_pr`; a diff over the wire budget `diff_too_large`, as
  `ChangeDiff`. The client anchors an `add` on the `pr` the diff
  came with (number, head branch, head commit), so a comment always names the commit its lines
  were read at.
- **Refusals** are `PrChanges`' (`github_disabled`, `pr_too_large`, the reads' codes) plus the
  two above. Both are read only.
- **M5e6b (own tasks below):** `pr_file_diff {daemon, project, location, pr, path}` (read)
  answered `pr_file_diff {diff, pr: {number, title, head_branch, state, head_commit}}`;
  `edit_review` `add` gains `pr?: {number, head_branch, head_commit}` (passed to
  `ReviewEditOp::Add`'s `PrAnchor`, checked by the daemon); `send_review` gains `pr?` (the
  orchestrator reads `PrHead`, then `ReviewSend {pr}`); real and mock `OrchestratorApi`; en and
  pl text for `pr_not_found` and `not_in_pr`.

## M5f design (T134, 2026-12-04)

M5f is the review client on the M5e2..M5e6b relay. The Changes view of #2098 (a location's changed
files and one file's diff) is already the desktop's review tab without the review, so M5f adds the
review to it instead of a second screen. As one PR it is well past 800 lines (marks, line comments,
send, a pull request as a second source, the comments drawer), so it is cut by source and by tool:

- **M5f1 (T134-T138): the working tree's review in the Changes view.** `features/review/useReview.ts`
  holds the location's `ReviewEntry` (`getReview` when the view opens and on Refresh; every write
  answers the entry read after it, which replaces the held one; an answer for a location the user
  left is dropped by token, as `useChanges`). Writes run one at a time; a refused one keeps the
  entry and shows its reason (`errorKeyOf`, which already words `not_changed` and the daemon's
  kinds).
  - **Marks**: each row of the file list says "reviewed" when the location has a working-tree mark
    (`pr` absent) on its path and the mark is `current`, "changed since review" when `current` is
    false; the header counts "n of m reviewed". Above the selected file's diff a toggle marks or
    unmarks it (`setReviewed`).
  - **Line comments**: each line of a text diff has a comment button; it opens an inline editor
    under the line; Save sends `add` with `side` `old` for a removed line (its old number) and
    `new` otherwise, `start` = `end` = that number, `quote` the line's text. The file's comments
    (working tree, same path) show under the line their `end` is on, with their status (draft,
    sent, applied, answered) and reply; a draft can be edited (`set_text`) and deleted. A comment
    whose line is not in the diff now is listed above the hunks, so none is hidden.
  - **Send**: a bar under the header counts the working tree's drafts; **Send to session**
    (`sendReview`) is off with none, while a write runs or while `sending`; **Clear sent**
    (`clear_sent`) shows when sent comments exist.
  - en and pl for every string; jest for the hook and each tool; the mock e2e (`e2e/changes.spec.ts`)
    comments a line, marks the file and sends; user guide *Reviewing the changes*.
- **M5f2 (own tasks): a pull request in the same view.** When the location's review row has a
  pull request, a switch picks **Working tree** or **Pull request #n**: the list from
  `listPrChanges`, a file's diff from `prFileDiff` (its `pr` head kept to anchor `add`), marks and
  send with `pr`, and the pull request refusals (`github_disabled`, `pr_moved`, ...) in words.
- **M5f3 (own tasks): the review drawer and hand marks.** A drawer listing every comment of the
  location across files and sources (selecting one opens its file at its line), marking a sent
  comment applied or answered by hand (`mark`), discarding pending drafts (`discard_pending`), and
  a line range for one comment (Shift+click to extend).

### M5f3 design (T143, 2026-12-04)

- **Drawer**: a panel in the Changes view (not a modal, so the diff stays usable), opened by
  **Comments (n)**. It lists the whole entry (`ReviewEntry.comments`, every source) by source then
  file. No protocol change: `mark`, `discard_pending` and ranged `add` are in `ReviewEdit` already.
- **Open**: a comment of another source switches the source (only the location's own pull request
  is reachable, as D8: calls go through `OrchestratorApi` only). The pick waits (`ChangesView`
  `wanted`) until `useChanges` reports a list of that source (`ListState.pr`), then selects the file
  and marks the card (`CommentTools.focus`, scrolled into view on web); a file no longer changed is
  named.
- **Hand marks**: a sent comment gets Mark applied (empty note) and Mark answered (note required, as
  the daemon); writes go through `useReview.mark`, which answers the entry read after it.
- **Discard**: per source, two presses (`discardPending(pr?)`); sent comments stay.
- **Range**: Shift+click on a line's comment button widens the open editor to that line when it is on
  the same side and in the same hunk (`extendTo`); `add` sends `start` and the quote of every line.

Not planned: judging comments outdated in the client (`send_review` keeps an empty `outdated`; the
daemon relocates working-tree drafts itself, W16).

## M5g design (T147, 2026-12-04)

M5g is the last of M5: what the web client still lacks of the #2061 inventory (daemon connection
management, terminal extras, the web view report) and the close of SC-006. It is four PRs, cut by
what each delivers (milestones.md rule 3); each later one writes its own tasks when it starts.

- **M5g1 (T147-T150): the web view report.** The daemon keeps one `WindowView` per connection
  (feature 039) and clears a session's `unread` when a window reports it in view. Web sockets
  never reported, so a session's `attention` cleared only from a desktop window (ledger M3d, M3e).
  `report_view {daemon?, session?}` over `/api/ws` (write, `may_drive`) names the session this
  socket's window shows with focus; none means nothing in view. The orchestrator keeps one
  `ViewHandle` per socket (`orchestrator/view.rs`): a conversation of its own with the session's
  daemon that sends `WindowView {focused: true, in_view}` after the `Welcome` and stays open, so
  the daemon's per-connection report lives exactly as long as the socket's report (replaced by the
  next, dropped with the socket). No protocol bump, no state held beyond the socket. One small daemon
  rule (review A F1): the conversation's `Hello` is built `orchestrator-view`, and the daemon keeps
  such a connection out of `focus_order` and the reveal and Session error notice targets, so a
  desktop window still gets them while a web window has focus. The client (`useViewReport`, in `SessionContent`) reports while the window has focus
  (`focus`, `blur`, `visibilitychange`), the session's daemon is online and the connection is
  up; it withdraws on unmount (the Changes view, the Overview, another session) and reports again
  after a reconnect. Rejected: reporting from the attention list's hook (it is mounted for the
  sidebar, not for what the pane shows); a daemon-side per-web-client record (daemon state, and
  #2131 makes the daemon stateless).
- **M5g2: terminal extras (FR-040).** Clickable links in terminal output (`@xterm/addon-web-links`,
  latest 0.12.0 at design time, matching xterm 6; a link opens in a new tab with `noopener`);
  files dropped on the terminal and pasted paths (see Q-M5g-1: a browser gives no path for a
  dropped file); split panes (two sessions side by side in the content pane, one active;
  client-only). Cut again when it passes about 800 lines.
- **M5g3: daemon connections.** Desktop dialed daemons (a host address, an SSH target); the web's
  daemons dial the orchestrator (`[orchestrator]` in `daemon.toml`, announcement, enrollment), so
  the desktop's add, remove and reconnect become orchestrator-side operations only:
  *list* (name, kind, version, last seen, health: `ListDaemons` already carries name and status;
  it gains version and last seen), *forget* an offline daemon (`RegistryStore::remove` and its
  projects and session rows; an online daemon is refused), *reconnect* (the orchestrator drops
  the daemon's link so it dials again; a no-op for an offline daemon) and *connect a daemon*
  (the `[orchestrator]` snippet and what the orchestrator needs to accept it). Minting an
  enrollment token needs a redemption path the orchestrator does not have (the store holds
  `enrollments`; nothing redeems them): see Q-M5g-2.
- **M5g4: close SC-006.** Audit every inventory line of spec.md against the delivered milestones,
  list each as delivered (PR) or dropped (jaro's sign-off), update the spec, the user guide's
  parity table and the ledger. No code.

**Overlap with #2126 (PR #2131, `specs/2126-orchestrator-github-tokens`).** That feature moves
projects, GitHub tokens, GitHub reads and all project configuration into the orchestrator and makes
a daemon outside local mode a stateless worker. M5g stays clear of it by rule: M5g adds **no
daemon-held project, token or per-client state** (the view report is the orchestrator's own
conversation, the daemon's own `Views` map already existed); daemon registration stays
orchestrator-owned (the registry the orchestrator already keeps; forget and reconnect act on it
and on the link, never on a daemon's files); and nothing in M5g reads or writes `projects.json`,
`settings.json` or the M5d2 token file. Where the two meet: *forget a daemon* must also drop that
daemon's placements once #2126's registry has them, and *connect a daemon* is where #2126's
migration upload happens on first link; M5g3's design is re-read against #2131's merged
`contracts/work-order.md` and `contracts/client-api.md` before it starts (ledger D9, Follow-ups).

**Questions for jaro (SC-006 sign-off, ledger *Open escalation*):** Q-M5g-1 dropped files and
paths in a terminal; Q-M5g-2 adding a daemon from the web; Q-M5g-3 split panes. They block M5g2,
M5g3 (scope) and M5g4, not M5g1.

## M5g2 design (T151, 2026-12-04)

jaro's answers (ledger D11, D13) cut M5g2 to two client-only items; no protocol, orchestrator or
daemon change.

- **Clickable links.** `@xterm/addon-web-links` 0.12.0 (latest on npm at build time, no peer
  dependency, the line of xterm 6; pinned exact like the other addons) is loaded by `TerminalView`
  with its own handler `openLink` (`src/platform/openLink.ts`): `window.open(uri, "_blank",
  "noopener,noreferrer")`, so the page opened gets no `window.opener`. The addon matches `http`
  and `https` URLs only; nothing else becomes a link.
- **Two panes side by side.** A terminal session's header gains **Side by side** (shown when
  another terminal session is listed): a menu of the other terminal sessions; picking one shows
  both in the content pane, in two columns. The *active* pane is always the session the route
  names, so the header (name, rename, end), the breadcrumb, Back/Forward, Alt+Up/Down and the view
  report (M5g1) act on it unchanged; it is outlined in the primary colour and takes the keyboard.
  Clicking into the other pane (or its **Switch to** button) opens that session the usual way
  (`onOpenSession`, a history entry), so it becomes the active one and the panes stay where they
  are. **One pane** goes back to one. The pair lives in a small store (`usePanePair`), not in
  `SessionContent` state: opening a session pushes a route that mounts the content pane anew (found
  by the e2e; the kept terminals of T063 do not survive that either, ledger *Follow-ups*). Both
  members are kept terminals, mounted in one row in kept order, so no xterm moves within a mount. The pair shows only while the route session is in it and
  both are listed terminal sessions; opening any other session shows that one alone, and coming back
  to a member shows the pair again. Both panes' streams are open (`active` on `TerminalView` means
  shown); only the active one has `focus`. Rejected: an independent second route parameter (two
  sources of truth for Back/Forward and the view report); structured sessions in a pane (the
  inventory item is terminal split panes).
- **Dropped (D11, for SC-006):** files dropped onto a terminal and pasted file paths. A browser
  gives no file path for a dropped file; pasting text already works (T035).

## M5g3 design (T155, 2026-12-04)

jaro's D12: the web lists daemons with details, forgets an offline one, reconnects, and adds a new
daemon by enrollment with tokens the orchestrator issues. Read against #2126's merged design
(`specs/2126-orchestrator-github-tokens`: spec Q5, plan, `contracts/client-api.md`,
`contracts/work-order.md`, `contracts/migration.md`). Cut in two (milestones.md rule 3): the
second half needs a link-authentication path the orchestrator does not have.

- **M5g3a (T155-T161): list, forget, reconnect.** Three requests on `/api/ws`, none of them scoped
  to a daemon's own state: `list_daemon_details` (read; id, name, status, kind, protocol version,
  last answer, capabilities, from the registry), `forget_daemon {daemon}` and `reconnect_daemon
  {daemon}` (write, `may_drive`, like the other requests that name a daemon). The details are a
  request of their own, not fields of the feed's `Daemon` row: the last answer changes with every
  heartbeat and would put a feed change on every ping. The client rereads them when a daemon
  appears, goes or changes status. *Forget* is `Registry::forget`: refused `daemon_online` while the
  record is online or a link is being made, else the record and its link slot are dropped and the
  snapshot is saved (the saver deletes the row). Projects and sessions are listed from live links
  only (no orchestrator table holds them), so they leave with the daemon. *Reconnect* is
  `Hub::reset_link`: the link's loop takes the signal, `Registry::reset` turns the record offline
  and frees the id, the loop returns and the transport closes; the daemon's own dial loop links
  again after about a second. An offline daemon has no link: a no-op answered `ok`. Client: a
  **Daemons** section at the top of the settings dialog (`DaemonConnections`), the row's Forget
  asks first. Mock: `forgetDaemon` refuses an online daemon, `reconnectDaemon` goes offline for
  300 ms. No protocol bump (`PROTOCOL_VERSION` is the daemon wire; this is the client API).
- **M5g3b (own pass): add a daemon by enrollment.** The orchestrator's `AuthStore` already creates
  and redeems enrollments (`create_enrollment`, `redeem_enrollment`, one use, expiry), but nothing
  mints a token for a client or checks one on a link, and a daemon's first link is accepted on the
  socket alone. The pass decides: `create_enrollment_token` (Owner only, as #2126 D11) answering
  the token once and the `[orchestrator]` snippet; the link announcement carrying the token on a
  daemon's first link (redeemed against the announced id; a known daemon relinks without one);
  an audit entry (names and ids, never the token); whether an enrollment is required at all when
  the socket is trusted (a unix socket inside the cluster). Open until then: the daemon's side of
  presenting the token (`daemon.toml`) and the client dialog.

**Overlap with #2126 (recorded in ledger D14).** #2126's registry owns projects, tokens and project
config; its `ProjectEntry` will carry daemon *placements* and the daemon becomes a stateless
worker. M5g3a adds nothing a daemon holds (no file, no per-client state) and nothing in the
orchestrator's project or token tables (they do not exist yet). *Forget* drops the daemon's
placements once #2126 M4 has them: a placement naming a forgotten daemon must go in the same
registry write (a task in #2126's list, `registry service`; M5g3a's `forget_daemon` is the single
place to call it, noted in the code). *Connecting* is where #2126's `migration/1` upload meets the
first link; M5g3b adds nothing to that exchange: enrollment is checked before the link is
accepted, the upload follows it as #2126 contracts/migration.md says. #2126's client errors use
`forbidden` (Owner only) for writes; M5g3a keeps D1 of this feature (every signed-in user who sees a
daemon may drive it) and moves to `forbidden` when #2126 M-roles land, in `authz.rs` only.

## M5g3b design (2026-12-04): stopped on a scope question (Q-M5g3b-1, Q-M5g3b-2)

What the code has today, read before designing the token flow:

- **The only daemon transport is the local socket.** `orchestrator_link::spawn_with` dials
  `DialAddress::Local(link_endpoint(..))` and nothing else; `DialAddress::Local` is "authenticated
  by filesystem permission" (`crates/micold-core/src/endpoint.rs`). The chart's daemons are
  sidecars on `/run/micold/orchestrator.sock` in a shared `emptyDir`
  (`deploy/helm/micold/templates/deployment.yaml`, `files/seed-catalog.sh`). A daemon on another
  machine can reach the orchestrator only through an SSH forward somebody sets up. No TLS or
  WebSocket daemon link exists: that is #1730 (open).
- **Enrollment already has an owner and a design.** `[orchestrator]` (#1728) parses `url`,
  `ca_file`, `cert_file`/`key_file` or `enrollment_token_file` and validates them (O1-O5), but no code
  reads them to dial. `specs/orchestrator/spec.md` (Q of 2026-11-05, FR-012 to FR-016, US "Daemons
  anywhere") settles mTLS: the token binds the daemon's first certificate request, the daemon id
  comes from the certificate, never from the announcement, certificates are short-lived and renewed.
  The store's `enrollments` and `cert_serials` tables are that design's. Its issue, #1729 (built-in
  CA, enrollment tokens and CSR, renewal, revocation), is open.
- **#2126** has no enrollment text; its research.md calls the link "mutually authenticated
  (`cert_serials`, `enrollments`)", which is #1729's target, not today's code.

So the M5g3 sketch (a token in `LinkAnnouncement`, redeemed against the announced id) would guard
only the local socket, which the filesystem already guards, would let no new machine join, and
contradicts #1729's rule that the id comes from the certificate: #1729 would replace it. Building
the real flow means #1729 and #1730 (a CA, CSR signing, a TLS WebSocket listener, renewal, a chart
LoadBalancer), which the orchestrator spec sizes at 4 to 6 weeks: far past milestones.md rule 3.

The shape under each answer to Q-M5g3b-1 (ledger *Open escalation*):

1. **Hand over to #1729 (recommended).** No code in #2061. A comment on #1729 adds its web part:
   create (Owner only, the token shown once with the `[orchestrator]` snippet), list (created by,
   expiry, redeemed by daemon id, never the token) and revoke an unredeemed token, in the Daemons
   section M5g3a built, en + pl. M5g4 records "add by enrollment" as moved to #1729 for the SC-006
   sign-off.
2. **Local-socket tokens now.** M5g3b1: `create_enrollment`, `list_enrollments`,
   `revoke_enrollment` on `/api/ws` (Owner rule as D1 until #2126's roles; token: 32 random bytes,
   base64url, only its hash stored; default expiry 1 h as the orchestrator spec says; an audit
   entry with names and ids, never the token); `AuthStore::list_enrollments`/`revoke_enrollment`
   (memory and SQL; a `revoked_at` column). M5g3b2: `LinkAnnouncement.enrollment` (additive,
   `serde(default)`, no protocol bump); `[orchestrator_link] enrollment_token_file`; the link
   redeems it before `claim` for an id the registry does not know, refused `not_enrolled` with a
   sentence; the Daemons section's dialog; stack e2e (a second daemon with a token links, one
   without is refused). Whether an unknown id without a token is refused is Q-M5g3b-2.
3. **Build #1729 and #1730 here.** Their own design pass and several milestones; #2061 waits.

## M5g4: SC-006 sign-off (2026-12-04)

Each inventory line of spec.md, against the ledger's merged milestones. "Delivered" cites the
milestone and PR. Lines that no task or ledger row names are not claimed delivered: they are listed
under *Open for jaro* (D2: dropping a desktop item needs jaro's sign-off).

| Inventory line | Result | Evidence |
|---|---|---|
| M1-M2 create session (providers, terminal) | delivered | M1a-M1c #2063-#2065 |
| M1-M2 live terminal (stream, keys, paste, resize, scrollback on attach) | delivered | M1a-M1c, M2 #2066 |
| M1-M2 send prompt / text input; end with confirmation | delivered | M1c #2065, M3a-M3b #2067-#2068 |
| M1-M2 several sessions and switching | delivered | M2 #2066, M3e #2073 |
| M1-M2 names, untitled labels, rename | delivered | M2 #2066 |
| M1-M2 errors and lost connection, i18n | delivered | M2 #2066 (en + pl, pseudo-locale) |
| M4 add / list / forget projects | delivered | M4a-M4b #2076, #2078 |
| M4 create worktree (new branch, branch typeahead, worktree parent) | delivered | M4a-M4b |
| M4 create worktree from a GitHub issue / a Jira ticket | delivered | M4c1-M4c3b #2084, #2085, #2087, #2092 |
| M4 sidebar (state icons, groups, filter, stable order, refresh, copy name, tooltips) | delivered, per-detail trace open | M4b #2078, M5a-M5b; see *Open for jaro* 1 |
| M4 hide agent worktrees | delivered | plan.md M4 (feature 040 FR-030 switch) |
| M4 start / env-include scripts, sandbox project setup | env-include (M6a1) and the setup command with its dialog (M6a2) delivered; row tag, failure notification and durable command (M6a2b, D17) and the start script, read and edit (M6a3, M6a3b) delivered | M6a1 #2147, M6a2 #2152, M6a2b #2165, M6a3 #2156, M6a3b #2166 |
| M4 PR / CI status, issue references, Jira status | delivered | M4c1-M4c3b |
| M4 overview of worktrees and cards | delivered | M4b #2078, M5b #2101 (Overview entry) |
| M3 structured transcript (rich rendering) | delivered | M3a-M3b #2067, #2068 |
| M3 transcript selection | delivered by the browser (every entry's text is `selectable`), jaro to confirm | plan.md *M6b design* |
| M3 raw events | delivered | M6c3b #2172 (T266–T267) |
| M3 prompt composer (editor, attachments / drop) | delivered | M3b #2068, M3d #2070 (pictures) |
| M3 composer large editor | delivered | M6b #2143 |
| M3 composer default template | delivered | M6c1 #2150 (T238); late reviews A and B (T250) fixed in close-out #2173 |
| M3 permission prompts, effort switch | delivered | M3c #2069 |
| M3 commands fallback | delivered (the fallback list only; the web has no session command list) | M6b #2143 |
| M3 usage, subagents | delivered | M3d #2070 |
| M3 spawn tree, plan usage | delivered | spawn tree M6c3c #2171 (T268–T269, design M6c3 #2164); plan usage M6c2 #2155 |
| M3 attention, notifications, attention list | delivered | M3d #2070, M5g1 #2134 (view report) |
| M5 diff / changes review, file tree, reviewed marks | delivered | M5e-M5f3 #2111-#2133 (file tree: Changes view list, *Open for jaro* 4) |
| M5 PR review comments and replies, review tab, drawer | delivered | M5e5-M5f3 #2118-#2133 |
| M5 navigation (keyboard, quick switcher, back/forward, breadcrumb, status bar, session header) | delivered | M5a #2095, M5b #2101 |
| M5 settings: daemon, providers | delivered | M5c-M5d2 #2104-#2108 |
| M5 settings: orchestrator config, GitHub API base, container name | dropped from the web (daemon or deployment configuration, user guide *Settings*) | needs jaro's sign-off, *Open for jaro* 5 |
| M5 daemon connections: list, remove (forget), reconnect | delivered | M5g3a #2137 |
| M5 daemon connections: add | moved to #1729 (D15) | M5g3b design pass; comment https://github.com/jaroslawherod/micold-ai-ide/issues/1729#issuecomment-7419949161 |
| M5 terminal: clickable links | delivered | M5g2 #2135 |
| M5 terminal: split panes | delivered (two panes side by side, D13) | M5g2 #2135 |
| M5 terminal: drop files, paste paths | dropped, signed off (D11): browsers give no file path; pasting text works | M5g2 #2135, user guide *Starting, typing in and ending sessions* |

**Signed off by jaro already:** D11 (file drop), D13 (two panes), D15 (add by enrollment moved to
#1729).

**Open for jaro** (not signed off; SC-006 is not closed until each is answered, ledger *Open
escalation*):

1. Sidebar details (groups, stable order, copy name, tooltips): delivered lines are claimed only
   at the level the M4b and M5 rows name; a spot check against the desktop is wanted.
2. Start and env-include scripts, sandbox project setup: no task names them. Deliver, or drop?
3. Transcript selection and raw events, the composer's default template and large editor, the
   commands fallback, the spawn tree and plan usage: no task names them. Deliver, or drop?
4. File tree: the Changes view lists changed files; a full repository tree is not built. Drop?
5. Orchestrator config, GitHub API base, container name: left to daemon and deployment
   configuration. Drop from the web?
6. Setup runs (M6a2): the desktop's sidebar row tag and failure notification are not built in
   M6a2. Answered 2026-12-05 (ledger D17): build all three in M6a2b: the row tag (T217), the
   failure notification (T218) and the durable, readable setup command (T219).

## M6a design (2026-12-04)

Ledger D16 item 2: deliver what the desktop had for project start scripts, env-include scripts and
sandbox project setup. Desktop (git history before #2048, `f2deb55ff^`): `features/setup.rs` and
`shell/setup.rs` (per-project setup command, feature 1289, run in a new worktree with a live output
view, a row tag and one failure notification), `shell/env_include.rs` with Settings fields (feature
011: enabled, script path, timeout; feature 035 reports a missing script), `ui/daemon_details_dialog.rs`
with Settings -> Daemons -> Start script (feature 1533: the script, its run policy and the last
`StartupReport`), `features/sandbox.rs` (container bring-up state; the web has no host to bring up:
the orchestrator and daemons own it, so nothing to build).

What the daemon and orchestrator already expose: the daemon wire has all of it (`SettingsSet`
carries `env_include_*`; `ProjectSetupSet`, `SetupRun`, `SetupStop`, `SetupOutputWatch`,
`SetupChanged`, `SetupOutput`; `StartupReport` in the daemon details). The client API (`/api/ws`)
and the web client expose none: `Settings` has six switches, no setup message, no start script.
So no daemon wire change is needed; each slice adds client API messages (schema and TypeScript
regenerated), `InProcess` relays them, and a client section. en + pl in each.

Cut (each its own PR, in this order; each slice is observable):

- **M6a1 environment-include settings.** `Settings` and `SettingsChange` gain `env_include_enabled`,
  `env_include_script_path`, `env_include_timeout_secs`, relayed by the existing
  `get_settings`/`update_settings` (one `SettingsSet`); the daemon clamps the timeout, and the reply
  shows what it kept. Client: an **Environment include** group in each daemon's settings (switch,
  script path field, timeout field, saved with **Save**). No new message kinds.
- **M6a2 project setup command.** Per project: set or clear the command (`ProjectSetupSet`), run and
  stop it at a worktree (`SetupRun`, `SetupStop`), the per-location run state (`SetupChanged`) as a
  tag on the worktree row, and the output of the latest run (`SetupOutputWatch`). Provisional; its
  own design pass decides the output stream's shape (a watch on the socket, like the terminal).
- **M6a3 start script.** Settings -> Daemons -> Start script: the script, its run policy and the last
  startup report (outcome, tail) per daemon. Provisional; its own design pass reads the
  `daemon_config` `Startup` section and the daemon-details wire.

Not delivered, no question for jaro: the sandbox bring-up state (`features/sandbox.rs`) is the
desktop starting a local container; in the web the orchestrator links daemons and the Daemons
section (M5g3a) already shows their status. The script-path check (feature 035: a missing script is
reported) is a follow-up of M6a1 if the daemon exposes it; M6a1 shows the saved path and the daemon's
timeout only.

## M6a2 design (T210, 2026-12-04)

The daemon keeps a project's setup command **in memory only** (`ProjectSetupSet`, contract C1 of
feature 1289; the desktop kept it in its own settings and sent it on connect) and tells only the
clients it knows: `SetupChanged` goes to every client on a change and, after `Attach`, once per
location with a record; `SetupOutput` goes to a location's watchers. `Attach` is exclusive per
project, so a relay must not use it.

Decisions:

- **Output stream shape.** A followed location, like the transcript: `open_setup` answers
  `setup_opened {location, run, first_line, lines, dropped}` (the state and every line the daemon
  keeps, from one `SetupOutputWatch` on a conversation of the orchestrator's own), then the relay
  pushes `setup_changed` and `setup_output` for that location until `close_setup`, the end of the
  socket or the end of the conversation. One follow per location per socket.
- **A daemon change, one message.** The daemon answers a watch first with the location's
  `SetupChanged` (`run: None` without a record), because a connection that did not attach cannot
  learn an ended run's state any other way. No new type, no protocol bump; the desktop is gone, the
  orchestrator is the only watcher. (Considered and refused: reading the state from the output's
  reason line, which is English text; `Attach`, which takes the project from its other holder.)
- **The daemon's command is the source of truth.** `set_project_setup` sends `ProjectSetupSet` to
  the daemon and the orchestrator keeps the text it was given; `run_setup` and `create_worktree` send
  it again only when they hold one, never `None`, so a command the daemon already has (set
  elsewhere, kept across an orchestrator restart) is not wiped and a new worktree still gets its
  setup. The daemon holds it in memory only (a daemon restart forgets it, the orchestrator's copy
  resends it while it lives), and no daemon request reads it back, so after an orchestrator restart
  the Setup dialog shows none until it is saved again, though the daemon keeps running the one it
  has. Making it durable and readable is T219 (M6a2b).
- **Run state shown in a dialog, not on the sidebar rows.** The sidebar's rows come from the
  change feed, which does not carry setup, and a tag on every row would need one watch per worktree
  for the whole session. The project's **Setup** button opens a dialog that follows every worktree
  of the project while it is open and shows each one's state (*Not run*, *Setting up…*, *Set up*,
  *Setup failed*, *Setup stopped*, *Setup interrupted*), Run, Stop and the output on demand. A failed
  run shows an alert on its worktree's entry in the Setup dialog; its output ends with the daemon's reason line.
- **Row tag and failure notification are desktop items, not dropped.** The desktop tagged the
  sidebar row and raised one notification on a failed run. M6a2 delivers neither; dropping them
  needs jaro's sign-off (SC-006), asked as *Open for jaro* 6; jaro answered build both, and T219
  too, in M6a2b (ledger D17).
- **Authorization** is D1's `may_drive` for every write (`set_project_setup`, `run_setup`,
  `stop_setup`, `open_setup`, `close_setup`); `get_project_setup` is a read.
- **Not built**: a stack e2e (the mock covers the dialog; the daemon test covers the real relay; deferred as T221 in M6a2b);
  the setup command on *New worktree*'s own form (it runs in each new worktree once saved, as on the
  desktop).

## M6a2b design (2026-12-05)

jaro answered *Open for jaro* 6 (ledger D17): build the row tag (T217), the failure notification
(T218) and the durable, readable command (T219). T221 adds the stack e2e M6a2 deferred.

- **T219: the orchestrator keeps the command in its store.** A new table `project_setup` (migration
  0005, SQLite and PostgreSQL, a v0005 fixture for the upgrade chain), keyed by tenant, daemon and
  the client API's project id, on the store the token service opened (`SqlSetupStore`, held beside
  `SqlProjectStore`). `set_project_setup` writes a command's row first, then sends
  `ProjectSetupSet` (the daemon always takes it; a timeout leaves the new row, which the next run
  sends); a clear goes to the daemon, then deletes the row whether or not the daemon
  answered (D18: a lost answer follows the user's intent, so a command the user cleared is never
  sent again); a change, a send and a forget of one project hold that project's lock, so they never
  interleave;
  `get_project_setup` reads the row; a run and `create_worktree` send it first when kept, and an
  unreadable store sends nothing rather than failing them. Forgetting a project deletes its row
  first (a failure refuses the forget) and does not put it back when the daemon's answer is
  lost or refused (D18); forgetting a daemon deletes its rows under each project's lock, and a
  forgotten project's or daemon's locks are dropped.
  Without a store (the JSON registry used by older tests) the in-memory map of M6a2 stays. No new
  daemon message and no protocol bump: the daemon stays stateless about it (#2126), and reading it
  back from the daemon would not survive a daemon restart.
- **T217: one shared follow per location.** The orchestrator keeps one setup follow per location per
  socket, so the sidebar row and the Setup dialog must not each open their own: `follows.ts` keeps
  one per location, counted by its readers, and `useSetupRun` reads through it. A reader that joins
  a follow lost, or refused for a passing reason (timeout, unavailable, internal), opens it again. Each row of a live,
  not-cloning project mounts a `SetupTag` that reads its location's follow and shows *Setting up…*
  while a run goes and *Setup failed* (an alert) after a failed run; other states show nothing, as
  the desktop. The cost is one daemon watch per listed location while the page is open.
- **T218: through `platform/notify`.** The tag raises `showNotification` once per failed run seen
  failing (pure `newFailure`): a run already failed when the follow first went live is a baseline,
  like the attention list's first snapshot. Clicking it opens the project's Setup dialog. No new
  permission prompt: the attention list's *Allow notifications* covers it.
- **T221: a stack e2e** (`e2e/stack/setup.spec.ts`): save, run and read the output, a failed run
  flagged in the dialog and tagged on the row, the command read back after a reload.

## M6a3 design (T220, 2026-12-04)

The desktop (`ui/daemon_details_dialog.rs` before #2048, feature 1533) showed the daemon's last
`StartupReport` as one line (outcome, reason, time) and, for `Failed` and `Warned`, the end of the
script's output; it never rendered the output of a run that went well (FR-029: it may echo what the
script read). The script and its run policy were edited in Settings -> Daemons and **delivered** by the
application: it wrote the daemon's configuration file (`DaemonEntry.file.startup`, `core/daemons.rs`)
on the machine it spawned the daemon on.

What exists for the web: the daemon wire answers `ConfigRequest` with `ConfigStatus`: `resolved` (every
resolved value, with a `startup: script ..., shell ..., timeout ... s, on_failure ..., run ...,
export_env ...` line), `startup: Option<StartupReport>` and `restart_needed`. The client API has none
of it. What does not exist: any message that changes a daemon's configuration. The daemon reads its file
(`config_watch`); `startup` is a restart-only key; nothing in the daemon, orchestrator or client API
writes the file. The web orchestrator does not spawn daemons (they link to it), so it has no delivery.

Cut:

- **M6a3 (#2156): read side.** `get_startup` -> `startup {configured, policy?, restart_needed, last?}`,
  relayed from `ConfigRequest` (no daemon wire change, no protocol bump). `policy` is the daemon's own
  resolved line, passed on as text (no secret: `env_file` is a separate line that is not sent);
  `last` is the report with `reason {kind, detail?}` structured so the client translates it, and
  `output` only for `warned` and `failed`. A daemon with no configuration file, or no `[startup]` table
  and no report, is `configured: false`. Read access (like `get_settings`). Client: a **Start script**
  group in each daemon's settings, with a Refresh button (the report is this start's, it does not
  push), en + pl, user guide.
- **M6a3b (provisional): edit.** Needs a new daemon wire message that writes the `[startup]` table
  and, for an inline script, a file in the daemon's data directory, then the daemon's restart-only
  flag (`restart_needed`) tells the user to restart. That is a protocol bump, a write to a file that
  makes the daemon run a script as its user, and an authorization rule (who may write it: the
  orchestrator's owner, as for token writes, is the likely answer). Its own design pass decides these.
  Until then the group says the script is a file on the daemon's machine.

### M6a3b design (T226, 2026-12-05)

The desktop edited a `StartupSettings` (script: a picked file or inline text; shell; timeout;
`on_failure`; `run`; `env_file`; `export_env`) and wrote it into the daemon's configuration file on
the machine it spawned the daemon on. The web orchestrator spawns nothing, so the daemon writes its
own file.

- **Daemon wire (protocol 100 -> 101: #2126 took 100 first).** The variants are sent only to a
  daemon announcing `startup-edit/1`: control frames are JSON tagged by variant name, so an older
  daemon (`MIN_COMPATIBLE_PROTOCOL_VERSION` is 97) cannot decode them, and the capability gate is
  what keeps them from it; another daemon is `unsupported`, refused before any conversation.
  `ClientMsg::StartupScriptGet {req}` and `ClientMsg::StartupScriptSet {req, script:
  Option<StartupScriptForm>}`, both answered `OperationResult::StartupScript {editable, script}`, or
  `OperationError` `Refused` with `detail` `not_editable`, `invalid_startup`, `env_file_set`,
  `config_invalid` or `io_failed` (and `unsupported` from the orchestrator for an older daemon).
  `StartupScriptForm {source, shell?, timeout_secs?, on_failure, run, export_env}`; `source` is
  `{inline: text}` or `{file: path}`. Defined once in `protocol/messages.rs` (hashed) with
  `JsonSchema`, as `SecretText` is, so the client API carries the same type.
- **What the daemon writes.** The `[startup]` table of the file it was started with, every other
  table, key and comment kept (`toml_edit`, latest 0.25.21: the `toml` crate cannot keep comments).
  `env_file` is a secret's path the machine's owner sets by hand: the web neither sees nor changes it,
  and it is kept across a write; `script: null` removes the whole table. An inline script is the file
  `web-startup.sh` beside the configuration file (not the data directory: the configuration's directory is
  the one the daemon already reads from and is known without resolving `daemon.data_dir`; a name of
  its own so a hand-written `startup.sh` there is never taken for it), written owner-only; the
  configuration file keeps its mode and is written through a symlink; no directory's mode changes.
  The relative `--config` path is made absolute. Moving off an inline script removes that file once
  the file no longer names it. The new text is checked as the daemon loads it (`validate_text`, its
  files included) after the inline script is written and before the file is replaced
  (`invalid_startup` with the first error; a refusal puts the inline script back); a removal is
  refused `env_file_set` while `env_file` is set (the table cannot hold `env_file` alone); a key
  outside `startup` that would not load is `config_invalid`; the file keeps its owner too, and a read
  answers the table the file names now, not the one the watcher last applied; a blank inline script, one over
  64 KiB, or a relative script path is `invalid_startup` too. Then the daemon looks at its file at
  once (`ConfigRuntime::check`), so `get_startup` answers `restart_needed: true` right away:
  `startup` is restart-only, the script runs at the next start, never on save (FR-009 of #1533).
- **Not editable** (`editable: false`, a set `not_editable`): a daemon started without a
  configuration file, and a container or pod daemon (`Kind::is_sandbox`): its file is built by its
  provisioning on every start (a pod's is a read-only ConfigMap), so an edit inside would be lost or
  fail. Its start script stays a provisioning input; the group shows it read-only, as M6a3 does.
- **Reading back.** The form as the file has it: `source` is `inline` with the file's text when
  `script_file` is the inline file, else `file` with the path. The inline text is the script itself,
  not what it read, so FR-029 (no output of a run that went well) is not touched.
- **Who may.** `get_startup_script` and `set_startup_script` are both **write** access: D1's
  `may_drive`, as every other daemon write (`update_settings`, `set_project_setup`,
  `set_jira_token`). Reading is a write too because the inline text may hold what the script needs.
  D1 holds here because a user who may drive a daemon's sessions already runs any command as that
  daemon's user in a terminal session, including editing this file by hand; the start script grants
  nothing a terminal does not. `may_write_settings` (Owner only, #2126) guards the orchestrator's own
  settings, not a daemon's, and is not used. Revisiting D1 (roles) moves this with every other
  daemon write.
- **Client API.** `get_startup_script {daemon}` and `set_startup_script {daemon, script}` answered
  `startup_script {editable, script}`; an offline daemon `daemon_unreachable`, a refusal `refused`
  with the daemon's reason. Client: **Edit** in the Start script group opens a form (inline text or a
  path on the daemon's machine; shell; timeout; on failure; when to run; export the environment),
  **Save**, **Remove script**, **Cancel**; after a save the group refreshes `get_startup`, whose
  restart note says when it takes effect. en + pl, user guide, contract.
- **Not built:** choosing a file through a browser picker (a browser cannot name a path on the
  daemon's machine; the path is typed), editing `env_file` from the web, and running the script
  without a restart (the desktop did neither).

## M6b design (T230, 2026-12-04)

Decision D16 item 3 asks to check *Open for jaro* 3 (transcript selection and raw events, composer
default template and large editor, commands fallback, spawn tree, plan usage) against the web
client first, then build what is missing. The desktop code is `crates/micold-client` at
`f2deb55ff^` (before #2048); the web client is `apps/client/src/features/transcript`.

| Desktop item (before #2048) | Web client today | Cut |
|---|---|---|
| Transcript selection (`features/transcript_selection.rs`, a custom drag and copy model) | Every entry's text is a `selectable` `Text` (`Markdown.tsx`, `TranscriptView.tsx`, `PermissionCard.tsx`): the browser selects and copies natively | delivered by the platform; no build (jaro to confirm, return note) |
| Raw events (a view of the CLI's unparsed event lines) | not in the protocol: `ContentEntry` carries parsed `text` only | next cut (M6c): needs a daemon read of the raw lines and a client flag |
| Composer default template (`default_prompt_template`, the first prompt of a new worktree's session, placeholders `{issue}` `{issue_title}` `{issue_body}` `{branch}` `{type}` `{name}`) | not in the settings relay or the new-worktree dialog | next cut (M6c): settings relay field, field in Settings, prefill in the new-worktree dialog; `PromptTemplate` is Rust, so the render is a daemon or protocol step |
| Large editor (`features/large_editor.rs`: modal copy of the draft; Done or Ctrl/Cmd+Enter writes back, Cancel or Esc drops; text only) | missing | **M6b** |
| Commands fallback (`CommandList::fallback()`: built-ins `clear compact context init usage` offered when the session's own list is unknown; terminal-only `config mcp agents login logout` marked with a reason; palette open while the draft is `/name`) | missing; `/x` goes to the agent as text | **M6b**, client only. The web has no session command list on the wire, so the fallback is the only list, it says so. App commands (`model`, `effort`, `shortcuts`) are left out: the effort picker exists, the web has no model picker or shortcuts sheet |
| Spawn tree (`ui/transcript/insights.rs`: subagent runs nested under their parent) | flat list of runs (`AgentRow`: id, type, running; M3d) | next cut (M6c): `AgentRow` has no parent id; needs the wire field from the daemon |
| Plan usage (`features/plan_usage.rs`: the Claude plan's usage window pushed by the service, label and warning) | session token and cost only (`usage.ts`); the daemon has no plan-usage reading on the web wire | next cut (M6c): daemon push, protocol type, status-bar label, en + pl |

**M6b is the client-only half**: the large editor and the commands fallback, so it is testable
here (jest, typecheck, lint) with no daemon change. The rest needs a wire or daemon change, which
CI alone can test in this thread, so it is the next cut (M6c), not smuggled into this PR.

**Commands fallback behaviour.** The palette is open while the whole draft is `/` plus letters
(`/^\/(\S*)$/`, no space yet). It lists the fallback rows whose name starts with the letters,
case-insensitive, in the list's order, first highlighted. ArrowDown/ArrowUp move the highlight,
Enter or Tab on a built-in row fills `/<name> ` (Enter then no longer breaks the line), Escape
closes it until the text changes, a press on a row does the same as Enter. A terminal-only row
shows its reason and fills nothing. Sending a draft whose command is terminal-only is refused with
the reason; every other draft is sent as written (the agent decides). en + pl: row note,
reasons, empty list ("No command matches. Enter sends the text as typed.").

**Large editor behaviour.** A button next to Attach opens a dialog holding a copy of the draft in a
tall multiline field. **Done** or Ctrl/Cmd+Enter writes the text back to the composer's draft;
**Cancel** or Escape drops the copy. Text only: pictures are untouched. Disabled while the composer
is disabled or sending. en + pl.

## M6c design (2026-12-04)

The four M6c items each need a daemon or wire change, and two have a hard part, so M6c is cut:

| Item | Finding | Cut |
|---|---|---|
| Composer default template | The daemon already stores `default_prompt_template` and takes it in `SettingsSet`; the web `Settings` relay omits it | **M6c1** (this pass): `Settings.default_prompt_template`, `SettingsChange`, a field in Settings with the placeholder help, en + pl. The orchestrator `/api/ws` schema is not the daemon wire, so `PROTOCOL_VERSION` stays |
| Template prefill in the new-worktree dialog | `PromptTemplate::render` is Rust and needs the issue, branch, type and name facts | M6c2 T252: a daemon render request |
| Raw events | The daemon keeps no raw event lines for the web | M6c2 T251 |
| Spawn tree | `SubagentStart` and `SubagentStop` hooks carry no parent id; the desktop nested runs by the parent tool call in the transcript | M6c2 T253, design first |
| Plan usage | The daemon holds `UsageReading` and pushes `PlanUsageChanged` on its own wire; the orchestrator relays none of it | M6c2 T254 |

**Settings field behaviour.** A multiline field per daemon section, labelled "Default first prompt",
with the six placeholders named under it and a **Save prompt template** button. Save sends the text
as written (`update_settings` with `default_prompt_template`) and the field shows what the daemon
answered; a refused save says why and leaves the daemon's text. An empty text means no template.

## M6c2 design (T254, 2026-12-04)

What is left of M6c (the table above), judged for value and size. `PROTOCOL_VERSION` is 97 on `main`
(checked before this pass); #2152 adds an `/api/ws` message only.

| Item | Finding | Cut |
|---|---|---|
| Plan usage | The daemon's `Welcome` already carries `plan_usage` (`UsageReading`) and the settings with `plan_usage_enabled` and `plan_usage_warn_percent`. The orchestrator reads a daemon's settings this way (`Conversation::welcome_settings`), so the same read gives the usage: no daemon wire change, no `PROTOCOL_VERSION` bump. Only the web client API gains a message | **M6c2** (#2155): the most valuable slice that is one coherent PR: a read relay, the status bar label, the warning look |
| Template prefill | `PromptTemplate::render` is in `micold-core`, which the orchestrator links. The orchestrator can answer a `render_prompt_template` request itself from the template its daemon's `Welcome` carries and the dialog's facts | M6c3 T260: a client API message, no daemon wire change |
| Raw events | The daemon keeps no raw event lines for the web: a daemon wire request, so `PROTOCOL_VERSION` moves (check `main` first) | M6c3 T261 |
| Spawn tree | `SubagentStart` and `SubagentStop` carry no parent id; the parent is the transcript's parent tool call. Needs its own design pass from the transcript's shape | M6c3 T262 (design), T263 (build) |

**Why not push.** The daemon pushes `PlanUsageChanged` to its own clients, but the orchestrator holds
no standing connection to a daemon for the web: it opens a short conversation per request. A
standing subscription per daemon is a larger change (reconnect, fan-out), so M6c2 reads: the status
bar asks each online daemon every 60 seconds. A reading changes only when a session reports (its
status line or a plan-limit event), and the daemon keeps an unchanged reading for a minute
(`PLAN_USAGE_UNCHANGED_SECS`), so a faster poll shows little more. Push is a follow-up if the lag
matters.

**Wire** (`contracts/plan-usage-ws.md`). `get_plan_usage { daemon }` is a read request answered
`plan_usage { usage? }`. The orchestrator drops windows that have reset (`UsageReading::current`),
picks the headline as the desktop does (highest used percentage, then earliest reset), and sends
none while the daemon's plan usage setting is off. The warning threshold travels with the reading
so the client needs no second call.

**Status bar.** One label per online daemon after the counts: `Plan <window>: <percent>% · resets
<time>` for the headline window, the daemon's name before it while several daemons are online. A
window at or over the threshold makes the label bold and in the error colour and adds "near the
limit" to its line, so the warning does not rest on colour. The accessible label lists every window.
The label is absent while the daemon answers none, is offline, or the client is not connected
(a stale reading would look current). Window names for `five_hour` and `seven_day` are translated;
another key keeps the daemon's name.

## M6c3 design (T260, T262, 2026-12-05)

`PROTOCOL_VERSION` is 99 on `main` (checked before this pass: #1729 took 98 and 99). The three
items left by M6c2, judged again against the code:

| Item | Finding | Cut |
|---|---|---|
| Template prefill | The web makes a worktree, then offers a session in it (`NewSessionDialog`); the desktop's first prompt rode `WorktreeCreate.session` and was typed by the daemon once the CLI was ready (`ops::type_first_prompt`). The web's own session start (`SessionCreate`) carries no prompt, and the client cannot tell when a terminal CLI is ready, so the prompt needs one optional daemon wire field | **M6c3** (#2164): `render_prompt_template` (orchestrator only) and `SessionCreate.first_prompt` (daemon wire, 99 → 100) |
| Raw events | The daemon already sends every structured event with its CLI line (`StructuredEvent::*.raw`) to the orchestrator (`ReadStructuredEvents`); `client_api::content::entries` drops the low-signal ones. No daemon wire change is needed, only a client API option and a toggle | **M6c3b** (T266) |
| Spawn tree | See *Spawn tree* below: built from the structured transcript's `parent_tool_use_id`, not from the hook rows; client API only | **M6c3c** (T268) |

The milestone would pass the 800-line split rule with all three, so it is cut in three PRs.

**Prefill.** After *Create* in the new-worktree dialog, the session step opens for the new worktree
as before. While an agent provider is chosen for that worktree it shows a multiline **First prompt**
field, prefilled with the daemon's default prompt template rendered for the worktree; a plain
terminal shows none (it runs a shell). The text the user types is kept (a late render does not
overwrite it), and *Start* sends exactly what the field holds; a blank field sends nothing (1161
FR-006, FR-007). Rendering never blocks the start: a failed render leaves the field empty (FR-012).

**Render.** `render_prompt_template { daemon, project, location, issue_title? }` is answered
`rendered_prompt { text? }` by the orchestrator: the template from the daemon's `Welcome`, the facts
from the worktree's directory name and branch in the same `Welcome`'s catalog
(`WorktreeFacts::for_worktree`, the same function the daemon's MCP tools use, FR-011) and the issue
or ticket title the dialog holds. The body stays empty: the web's issue rows carry none (FR-004).

**Delivery.** `create_session` gains `prompt?`; the orchestrator passes it, for an agent session
only, as `SessionCreate.first_prompt`. The daemon answers the create as before and types the prompt
on a task of its own once the CLI is ready, through the path a new worktree's session definition
takes (`type_first_prompt`: trust question, readiness bound, a structured session's first user
message). A prompt that cannot be typed is logged by its reason, never by its text.

### Spawn tree (T262)

What each source holds, from the code:

- **Hooks** (`AgentSignal::Started`/`Stopped`, `AgentRun`): the provider's agent id, its type and
  its transcript path. No parent, and no key shared with the transcript's tool calls, so a hook row
  cannot be placed in a tree. These rows stay the flat list they are (and the only one a terminal
  session has).
- **Structured stream** (`StructuredEvent::{Assistant, User, StreamDelta}.parent_tool_use_id`):
  every event a subagent produces names the tool call that started it. A subagent's own `Task`
  (or `Agent`) tool call is in an assistant event whose `parent_tool_use_id` names the outer call,
  so the tree is: a node per agent tool call, its parent the `parent_tool_use_id` of the event that
  holds it (none: the main agent), running until a tool result for its id arrives. The desktop
  built its threads this way (`Transcript::subagent_events`, `is_subagent_event`; the removed
  `structured_insights.rs` at `f2deb55ff^`).
- **Web content today** (`client_api::content::entries`): flattens subagent events into the main
  flow; a tool call keeps its id, a tool result does not, and no entry names its parent.

**Build (M6c3c, T268).** Client API only, no daemon wire change: `ContentEntry` gains
`parent_tool_use_id` (the run the entry belongs to) and a tool result its call's `tool_use_id`.
The client derives the tree from the entries it already holds: agent tool calls are the nodes,
nested by their parent; the transcript header lists them as an indented tree (type, description,
running or done); a subagent's entries leave the main flow and show under their run, folded until
opened, as the desktop's threads did. The hook rows (`AgentRow`) keep their flat list, so
`AgentRow` gains no parent id (the task's earlier wording assumed a key the hooks do not have).

**As built (M6c3c, review rounds).** `ContentEntry` also gains `turn_end`, set on a turn outcome
only: a run ends when its result arrives, when a turn outcome follows its call (an interrupted
turn sends no result for the call) or while the transcript is closed; an unreadable line is a
status entry too but ends nothing. A user message inside a run (the subagent's prompt, an interrupt
mark) keeps the role `user`, as the desktop's transcript builder labels it. The header shows the tree instead of the hook
rows while the transcript holds a run (the same subagents, with descriptions and nesting); the
hook rows stay the list otherwise, and the only one a terminal session has. Trade-off: a background
subagent shows finished once its call's immediate result arrives (Follow-ups). A subagent only the hooks report (its Task call not in the held entries) is not in the header while the transcript holds a run: the hooks' `agent_id` is the CLI's own agent id, not the Task call's `tool_use_id`, so a hook row cannot be matched to a run and appending the unmatched rows would list every run twice. A run's permission
prompts are drawn once, under its fold's header, so a question is never hidden in a folded run.

## Risks

- **R3 unknown** (shell-primary create): T001 resolves it first (M1a); both outcomes keep the client
  contract.
- **Schema hash**: an old remote daemon shows `needs_update`; the user guide says so.
- **WebKit IME/paste**: covered by the stack e2e in WebKit; a clipboard-permission refusal shows a
  translated message (Edge *Browsers*).

## Complexity Tracking

None.
