//! The wire types of `/api/ws` (data-model.md *Messages*, *Entities*): every request carries a
//! client-chosen `id`, echoed in its reply; an unsolicited message (`changes`) has none. Plain
//! string ids, snake_case JSON, internally tagged by `type` (messages) and `kind` (changes).

pub use crate::coordination::child_state::ChildState;
pub use crate::coordination::message::QuestionStatus;
use crate::platform::client_api::worker_tuning::{
    Cited, Mark, PodMemoryChange, ProposalState, ScriptRun, SettingView, SizeRange, Source,
};
use crate::platform::mcp::binding::BindingNotice;
pub use crate::platform::setting_wire::{
    Approval, ApprovalChange, ApprovalPreview, CoordinatorSetting, Source as SettingSource,
    TaskSetting,
};
use crate::workspaces::unsaved::UnsavedWork;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::fleet::provisioning::{FailureRecord, FieldError, KindSettings, ProvisionKind, Step};

/// The most text one [`ContentEntry`] carries; longer text is cut and flagged `truncated`.
pub const MAX_ENTRY_TEXT: usize = 64 * 1024;

/// A request from a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientRequest {
    /// Chosen by the client, echoed in the reply.
    pub id: u64,
    /// What is asked.
    #[serde(flatten)]
    pub body: RequestBody,
}

/// What a [`ClientRequest`] asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RequestBody {
    /// The application-level heartbeat (FR-005); answered `pong`.
    Ping,
    /// Every daemon the orchestrator knows; answered `daemons`.
    ListDaemons,
    /// Each daemon with what the registry holds of it (kind, protocol version, last answer,
    /// capabilities); answered `daemon_details` (#2061 M5g3a). Not in the feed: the last answer
    /// changes with every heartbeat.
    ListDaemonDetails,
    /// Remove an offline daemon from the registry; an online one is refused `daemon_online`;
    /// answered `ok` (#2061 M5g3a).
    ForgetDaemon {
        /// The daemon's id.
        daemon: String,
    },
    /// End a daemon's link so it dials again; a no-op for an offline daemon; answered `ok`
    /// (#2061 M5g3a).
    ReconnectDaemon {
        /// The daemon's id.
        daemon: String,
    },
    /// Create a one-time enrollment token; answered `enrollment_token_created`, the only reply
    /// that carries the secret (#1729 FR-019). Owner only.
    CreateEnrollmentToken {
        /// Seconds it stays valid, 300 to 86400; 3600 when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ttl_seconds: Option<u64>,
        /// A note shown beside the token.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// The daemon id the token enrolls, when the Owner fixes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bound_daemon_id: Option<String>,
    },
    /// Every enrollment token, newest first, never with its secret; answered `enrollment_tokens`
    /// (#1729 FR-019). Owner only.
    ListEnrollmentTokens,
    /// Revoke a pending enrollment token; answered `ok`, or refused `not_pending` when it was
    /// redeemed, revoked or expired (#1729 FR-019). Owner only.
    RevokeEnrollmentToken {
        /// The token's public id.
        token_id: String,
    },
    /// Revoke an enrolled daemon for good and close its links; answered `ok` (#1729 FR-019).
    /// Owner only.
    RevokeDaemon {
        /// The daemon's id.
        daemon_id: String,
        /// Why, kept in the audit trail.
        reason: String,
    },
    /// Every active user with their linked identities; answered `users` (#1953, FR-001). Owner
    /// only.
    ListUsers,
    /// The provisioner kinds and whether each is offered here; answered `provisioners` (#1957).
    ListProvisioners,
    /// Every provisioned daemon; answered `provisioned_daemons` (#1957).
    ListProvisionedDaemons,
    /// Store a new provisioned daemon; answered `provisioned_daemon`, `invalid_settings` or
    /// `name_in_use` (#1957). Owner only.
    AddProvisionedDaemon {
        /// Its display name.
        name: String,
        /// Its kind and settings.
        settings: KindSettings,
    },
    /// Change a stopped or failed daemon's settings; answered `provisioned_daemon` (#1957).
    EditProvisionedDaemon {
        /// The provisioned daemon's id.
        daemon: String,
        /// The new settings.
        settings: KindSettings,
    },
    /// Start a provisioned daemon; answered `ok` (#1957).
    StartProvisionedDaemon {
        /// The provisioned daemon's id.
        daemon: String,
    },
    /// Stop a provisioned daemon; answered `ok` or `confirmation_required` (#1957).
    StopProvisionedDaemon {
        /// The provisioned daemon's id.
        daemon: String,
        /// The sessions the owner saw and accepts ending.
        #[serde(default)]
        confirm_sessions: Vec<String>,
    },
    /// Remove a provisioned daemon; answered `removed` or `confirmation_required` (#1957).
    RemoveProvisionedDaemon {
        /// The provisioned daemon's id.
        daemon: String,
        /// Whether the owner confirmed the deletion.
        #[serde(default)]
        confirm: bool,
    },
    /// The last start attempt's steps and output; answered `start_attempt` (#1957).
    GetStartAttempt {
        /// The provisioned daemon's id.
        daemon: String,
    },
    /// Replace a version-mismatched daemon with a fresh one; answered `ok` (#1957).
    ReplaceProvisionedDaemon {
        /// The provisioned daemon's id.
        daemon: String,
    },
    /// Create an invite; answered `invite_created`, the only reply that carries its token
    /// (#1733, FR-012). Owner only.
    InviteCreate {
        /// The role the invited user gets.
        role: UserRole,
        /// The email the invite is addressed to; the provider must verify an equal one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        /// Seconds it stays valid, 60 to 2592000; 604800 (a week) when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ttl_seconds: Option<u64>,
    },
    /// Change a user's role; answered `ok`, or refused `last_owner` or `unknown_user` (#1733,
    /// FR-012). Owner only.
    UserSetRole {
        /// The user's id.
        user: String,
        /// The new role.
        role: UserRole,
    },
    /// Remove a user: their refresh tokens are revoked and their sockets close; answered `ok`, or
    /// refused `last_owner` or `unknown_user` (#1733, FR-012). Owner only.
    UserRemove {
        /// The user's id.
        user: String,
    },
    /// Unlink one of the signed-in user's own identities; answered `ok`, or refused
    /// `last_identity` or `unknown_identity` (#1733, FR-018). Owner only.
    IdentityUnlink {
        /// `github` or `google`.
        provider: String,
        /// The provider's id for the person.
        subject: String,
    },
    /// Every session across all daemons; answered `sessions`.
    ListSessions,
    /// One structured session's content; answered `session_content`.
    ReadSession {
        /// The daemon's id.
        daemon: String,
        /// The project's id, as a snapshot names it.
        project: String,
        /// The session's id.
        session: String,
        /// Also the entries left out by default: thinking and the CLI's other lines (#2061 T266).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// The change feed, from `since` when given (resume), else from a fresh snapshot.
    Subscribe {
        /// The last position the client saw.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<Position>,
    },
    /// The AI CLIs a daemon can start; answered `providers` (#2061).
    ListProviders {
        /// The daemon's id.
        daemon: String,
    },
    /// Create and start a session in a location; answered `session_created` once it runs (#2061).
    CreateSession {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
        /// What runs in it.
        kind: NewSessionKind,
        /// Run the provider's CLI as a structured session, not in a terminal (#2061 M3a).
        /// Absent lets the daemon decide (#2225 FR-003): structured for Claude Code, a terminal
        /// for any other CLI; `false` is a terminal session; `true` for a plain terminal or a CLI
        /// with no structured mode is refused `not_structured`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        structured: Option<bool>,
        /// The session's first input, typed once its CLI is ready (a structured session's first
        /// user message); absent or blank types nothing, and a plain terminal takes none (#2061
        /// M6c3, contracts/prompt-prefill-ws.md).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        /// The structured session's permission mode (#2206, FR-001); absent creates it in Default
        /// (from M2 of #2206, in Auto for a structured Claude session). Present with a terminal
        /// or non-Claude create is refused `not_structured` with the sentence of
        /// [`ModeRefusal::NotStructured`](crate::sessions::session::ModeRefusal); `auto` for a daemon
        /// without `permission-auto/1` is refused `daemon_needs_upgrade`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        permission_mode: Option<ClientPermissionMode>,
        /// The structured Claude Code session's model, stored before its first launch so the first
        /// prompt runs on it (#1737 M2); absent is the CLI's default. A name `ModelName::parse`
        /// refuses is `invalid_model`; present with a terminal or non-Claude create is
        /// `not_structured`, and for a daemon older than `MODEL_AT_CREATE_PROTOCOL_VERSION`
        /// `daemon_outdated`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// Stop a session and delete it; answered `ok`, also for an ended or unknown one (#2061).
    EndSession {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
    },
    /// Restart a session with a configuration refresh: its location's task gets its order again
    /// with the upstreams mapped now, a live session is stopped, and it starts again resuming its
    /// conversation; answered `ok` once the daemon has read it, `not_permitted` for an unknown
    /// daemon and `not_found` for an unknown session (#2630, FR-007, D8).
    RestartSession {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
    },
    /// Clear a session's "lost to OOM" marker; answered `ok` (#2383, FR-011).
    DismissLostToOom {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
    },
    /// Set or clear (`null` or `""`) a session's display name; answered `ok` (#2061, FR-013).
    RenameSession {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The new name.
        name: Option<String>,
    },
    /// Stream a terminal session's output: retained output from `from` (all of it when absent),
    /// then live; answered `terminal_opened` (#2061, FR-012).
    OpenTerminal {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// Where the client resumes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<TerminalPosition>,
    },
    /// Stop a session's output stream. No reply on success.
    CloseTerminal {
        /// The session's id.
        session: String,
    },
    /// Bytes typed or pasted into a terminal session. No reply on success.
    TerminalInput {
        /// The session's id.
        session: String,
        /// Monotonic per session per socket.
        serial: u64,
        /// Standard base64 of the bytes.
        data: String,
    },
    /// The client's terminal size changed. No reply on success.
    TerminalResize {
        /// The session's id.
        session: String,
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
    /// Follow a structured session's transcript: answered `transcript_opened` with its entries,
    /// then `transcript_entries` as it grows (#2061 M3a, contracts/structured-ws.md).
    OpenTranscript {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The session's id.
        session: String,
        /// Also the entries left out by default: thinking and the CLI's other lines (#2061 T266).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// Stop following a transcript this socket opened. No reply on success.
    CloseTranscript {
        /// The session's id.
        session: String,
    },
    /// A prompt for a structured session; answered `ok` once delivered or queued (#2061 M3a).
    SendPrompt {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The prompt, delivered unchanged.
        text: String,
        /// Pictures sent with it, in order; refused `attachment_refused` past the daemon's
        /// limits (#2061 M3d).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<PromptImage>,
    },
    /// Stop turn `turn` of a structured session; answered `ok` once the daemon read it, also when
    /// that turn is over: nothing is interrupted then (#3001 FR-002).
    StopTurn {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The turn, from the session's input.
        turn: u64,
    },
    /// Stop a structured session's agent; its conversation and queue are kept, unlike with
    /// `end_session` (#3001 FR-003). Answered `ok`, `not_structured` for
    /// a terminal session, `coordinator_session` for a coordinator's own.
    StopSession {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
    },
    /// Change a message that waits: its text, and which of its pictures stay. Answered `ok`, or
    /// `refused`: `queue_gone`, `queue_pictures_changed`, `queue_edit_outdated`, `blank_prompt`,
    /// `app_handled`, `needs_terminal` (#3001 FR-009, FR-012, FR-013).
    EditQueued {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The entry, from the session's input.
        entry: u64,
        /// Its new text.
        text: String,
        /// The indexes of the pictures that stay.
        keep: Vec<u32>,
        /// How many pictures it had when the edit began.
        pictures: u32,
    },
    /// Remove a message that waits; answered `ok`, or refused `queue_gone` (#3001 FR-010).
    RemoveQueued {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The entry, from the session's input.
        entry: u64,
    },
    /// Take a message that waits out of the queue; answered `queued_taken`, or refused
    /// `queue_gone` (#3001 FR-011).
    TakeQueued {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The entry, from the session's input.
        entry: u64,
    },
    /// Send the messages of a queue on hold; answered `ok`, also when nothing was held (#3001
    /// FR-015).
    ReleaseQueue {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
    },
    /// Hand messages that wait to the agent at its next pause, in the queue's order; answered `ok`,
    /// also for one that was sent now before. Refused `queue_gone`, `needs_turn_end`, `session_held`,
    /// `not_running` or `send_now_outdated` (#3218).
    SendNow {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The entries, from the session's input; at least one.
        #[serde(deserialize_with = "at_least_one")]
        #[schemars(length(min = 1))]
        entries: Vec<u64>,
    },
    /// Interrupt turn `turn` and have the agent answer message `entry`, which waits or was sent
    /// now, next; answered `ok`, also without interrupting when the turn was started for that
    /// message and it is not received yet. Refused `session_held`, `turn_ended`, `queue_gone`,
    /// `not_running` or `send_now_outdated`, and then nothing changes (#3218).
    InterruptAndSend {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The turn, as the session's input names it.
        turn: u64,
        /// The entry, from the session's input.
        entry: u64,
    },
    /// The whole input of a pending permission prompt, whose preview may be cut; answered
    /// `permission_input`, or refused `prompt_closed` (#3001 FR-016, FR-017).
    ReadPermissionInput {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The prompt's id, from `permission_requested`.
        prompt: u64,
    },
    /// Answer a pending permission prompt; answered `ok` once it reached the agent, or `refused`
    /// when it is no longer pending or the choice does not fit it (#2061 M3c).
    AnswerPermission {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The prompt's id, from `permission_requested`.
        prompt: u64,
        /// The answer.
        choice: super::permission::PermissionChoice,
    },
    /// Answer an agent's pending confirmation (`confirmations`, #2284): `allow` performs the
    /// operation, else it is refused. Answered `ok`; a prompt no longer pending is ignored by the
    /// daemon, as it is the first answer that decides.
    AnswerConfirmation {
        /// The daemon's id.
        daemon: String,
        /// The prompt's id, from `confirmations`.
        prompt: u64,
        /// Perform the operation (`true`) or refuse it.
        allow: bool,
    },
    /// Switch a structured session's permission mode; answered `ok`, or `refused` with the CLI's
    /// or the daemon's reason (#2206, FR-003). `auto` for a daemon without `permission-auto/1` is
    /// refused `daemon_needs_upgrade`.
    SetPermissionMode {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The mode it is to run in.
        mode: ClientPermissionMode,
    },
    /// Set a structured session's reasoning effort: a level name, or absent for the agent's
    /// default; answered `ok`, or `refused` with the daemon's reason (#2061 M3c).
    SetEffort {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The level (`low`, `medium`, `high`, ...); absent or `null` is the default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
    /// Set a structured session's model: a name such as `sonnet`, `opus` or `haiku`, or absent
    /// for the CLI's default; answered `ok`, or `refused` with the daemon's reason, `invalid_model`
    /// for a name the app does not accept (#2344, FR-004, FR-009).
    SetModel {
        /// The daemon's id.
        daemon: String,
        /// The session's id.
        session: String,
        /// The model name; absent or `null` is the CLI's default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// What this socket's window has in view (#2061 M5g1): `daemon` and `session` together name
    /// the session in a window that has keyboard focus, so the daemon reads it and counts no
    /// attention event for it; both absent means none (the window lost focus, or shows no
    /// session). Replaces this socket's last report; answered `ok`. A report names a session or
    /// nothing: one field alone is `malformed`.
    ReportView {
        /// The session's daemon.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        daemon: Option<String>,
        /// The session in view.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// Add a git repository root on a daemon as a project; answered `ok`, or refused
    /// `not_a_repository` (#2061 M4a, contracts/projects-ws.md). With `url` instead of `path`
    /// the daemon clones a GitHub repository: answered `project_added` at once, or refused
    /// `invalid_url` / `no_clone_root` (#2081). Exactly one of the two, else `bad_request`.
    AddProject {
        /// The daemon's id.
        daemon: String,
        /// The repository's path on the daemon's host.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// A GitHub repository's URL (#2081).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    /// Remove a project from its daemon's list; no file is touched, its sessions stop; answered
    /// `ok` (#2061 M4a).
    ForgetProject {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
    },
    /// A project's local and remote-tracking branches; answered `branches` (#2061 M4a).
    ListBranches {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
    },
    /// A project's open GitHub issues, or GitHub's hits for `search`, read with the daemon's own
    /// `gh` login; answered `issues`, or refused with a GitHub reason (#2061 M4c1).
    ListIssues {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// Search text; absent lists the open issues.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        search: Option<String>,
    },
    /// The pull request, check and issue status of each of a project's worktrees; answered
    /// `review_status`, or refused with a GitHub reason (#2061 M4c1).
    ReviewStatus {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
    },
    /// The changed files of one location against its base; answered `change_list`, or refused with
    /// the daemon's reason (#2098).
    ListChanges {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id (`project#dir`, an empty dir is the project root).
        location: String,
    },
    /// The changed files of a project's pull request `pr`, read through the daemon's own `gh`;
    /// answered `pr_change_list`, or refused with the daemon's reason (#2061 M5e5).
    ListPrChanges {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The pull request's number, above 0.
        pr: u64,
    },
    /// One file's diff in a project's pull request `pr`, read for `location`'s branch, with the
    /// head it was read at; answered `pr_file_diff`, or refused with the daemon's reason (#2061
    /// M5e6b).
    PrFileDiff {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The worktree whose branch the pull request is on (`project#dir`).
        location: String,
        /// The pull request's number, above 0.
        pr: u64,
        /// The file, relative to the repository, `/`-separated, as `list_pr_changes` lists it.
        path: String,
        /// Send a diff over the size limits too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        force_large: bool,
    },
    /// A location's review comments; answered `review` (#2061 M5e2).
    GetReview {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id (`project#dir`, an empty dir is the project root).
        location: String,
    },
    /// Change a location's review comments; answered `review`, read after the change (#2061
    /// M5e2).
    EditReview {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
        /// What to change.
        edit: ReviewEdit,
    },
    /// Mark a file of a location's working tree, or of pull request `pr`, reviewed on its change
    /// now, or unmark it; answered `review`, read after the change (#2061 M5e3, M5e5).
    SetReviewed {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
        /// The file, relative to the location, `/`-separated.
        path: String,
        /// Mark (`true`) or unmark (`false`).
        reviewed: bool,
        /// The pull request whose file it is; absent for the working tree (#2061 M5e5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
    },
    /// Type a location's drafts, of the working tree or of pull request `pr`, into its session
    /// as one prompt; answered `review` once typed (#2061 M5e3, M5e6b).
    SendReview {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
        /// The pull request whose drafts to send; absent for the working tree's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
    },
    /// One changed file's diff in a location; answered `file_diff` (#2098).
    FileDiff {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
        /// The file's path, relative to the location and `/`-separated.
        path: String,
        /// The old path of a renamed file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// Send a diff over the size limits too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        force_large: bool,
    },
    /// The project's open Jira tickets, or Jira's hits for `search`, read with the daemon's own
    /// stored token; answered `tickets`, or refused with a Jira reason (#2061 M4c3).
    ListTickets {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// Search text; absent lists the open tickets.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        search: Option<String>,
    },
    /// The daemon's settings, by the web's names; answered `settings` (#2061 M5c).
    GetSettings {
        /// The daemon's id.
        daemon: String,
    },
    /// The Claude plan usage a daemon holds, as of now; answered `plan_usage` (#2061 M6c2).
    GetPlanUsage {
        /// The daemon's id.
        daemon: String,
    },
    /// The token use of a task or a session; answered `token_use` (#3141).
    GetTokenUse {
        /// Whose.
        subject: super::token_use::Subject,
        /// Which days count.
        #[serde(default)]
        period: super::token_use::Period,
    },
    /// Mark a suggestion of a project or coordinator, or take the mark back; answered
    /// `suggestion_marked` (#3141). Refused `invalid` for another subject, an unknown rule or a
    /// day after today.
    MarkSuggestion {
        /// The project or coordinator.
        subject: super::token_use::Subject,
        /// The rule's name, as in a view's suggestions.
        rule: String,
        /// The suggestion's key.
        key: String,
        /// What it is now.
        state: super::token_use::MarkState,
    },
    /// Run the daemon's Claude sign-in check now; answered `claude_state` with the new report
    /// (#1952, FR-011). Carries no credential (FR-010).
    RefreshClaudeState {
        /// The daemon's id.
        daemon: String,
    },
    /// The daemon's default prompt template rendered for a worktree; answered `rendered_prompt`
    /// (#2061 M6c3, contracts/prompt-prefill-ws.md).
    RenderPromptTemplate {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The worktree's location id.
        location: String,
        /// The title of the issue or ticket the worktree was made from, when the client holds it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        issue_title: Option<String>,
        /// The plain-text body of that issue, when the client holds it (#2198).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        issue_body: Option<String>,
    },
    /// Change the named settings of a daemon, leaving the absent ones; answered `settings` with
    /// the daemon's settings after the change (#2061 M5c).
    UpdateSettings {
        /// The daemon's id.
        daemon: String,
        /// What is changed; absent fields are left as they are.
        #[serde(flatten)]
        change: SettingsChange,
    },
    /// The daemon's start script as its configuration resolved it and how its last run went;
    /// answered `startup` (#2061 M6a3).
    GetStartup {
        /// The daemon's id.
        daemon: String,
    },
    /// The daemon's start script as a client edits it, and whether the daemon may change it;
    /// answered `startup_script` (#2061 M6a3b). Write access: the inline text may hold what the
    /// script needs.
    GetStartupScript {
        /// The daemon's id.
        daemon: String,
    },
    /// Replace the daemon's start script, or remove it for `null`; answered `startup_script` read
    /// back (#2061 M6a3b). The script runs at the daemon's next start, never on save.
    SetStartupScript {
        /// The daemon's id.
        daemon: String,
        /// The new start script; `null` removes it.
        script: Option<crate::platform::protocol::messages::StartupScriptForm>,
    },
    /// The daemon-wide environment allowlist (`session.env_allowlist` of its configuration) and
    /// whether the daemon may change it; answered `daemon_env_allowlist` (#2175, FR-045).
    GetDaemonEnvAllowlist {
        /// The daemon's id.
        daemon: String,
    },
    /// Replace the daemon-wide environment allowlist in the daemon's configuration file; answered
    /// `daemon_env_allowlist` read back. Names only; a reserved name is refused `env_reserved`
    /// and a malformed one `env_name_invalid` (#2175, FR-045). Sessions started afterwards get
    /// it.
    SetDaemonEnvAllowlist {
        /// The daemon's id.
        daemon: String,
        /// The names.
        names: Vec<String>,
    },
    /// The owner has seen the daemon's one-time upgrade notice (`DaemonDetail.env_notice`): the
    /// orchestrator forgets it; answered `ok` (#2175, FR-046).
    DismissEnvNotice {
        /// The daemon's id.
        daemon: String,
    },
    /// Whether the project's Jira API token is stored on its daemon's machine; answered
    /// `jira_token` (#2061 M5c2).
    GetJiraToken {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
    },
    /// Store the project's Jira API token on its daemon's machine, or remove it for `null`;
    /// answered `jira_token`. The token is never sent back (#2061 M5c2).
    SetJiraToken {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The token; `null` removes the stored one.
        token: Option<crate::platform::protocol::messages::SecretText>,
    },
    /// Whether the daemon's "GitHub tokens" opt-in is on and a token is stored on its machine;
    /// answered `github_tokens` (#2061 M5d2).
    GetGithubTokens {
        /// The daemon's id.
        daemon: String,
    },
    /// The GitHub tokens the daemon holds for its work now: name, project and task, never a value
    /// (#2126 M6, FR-017); answered `held_tokens`, refused `unsupported` by a daemon too old to
    /// report them.
    GetHeldTokens {
        /// The daemon's id.
        daemon: String,
    },
    /// The tasks a restart of their daemon interrupted, which a stateless daemon cannot resume
    /// (#2126 M9, FR-023); answered `interrupted_tasks`.
    ListInterruptedTasks,
    /// Restart an interrupted task: the orchestrator sends the daemon the task's order again with
    /// a fresh token (#2126 M9, FR-023); answered `ok`, refused `not_found` for a task that is not
    /// interrupted (a second click).
    RestartTask {
        /// The daemon's id.
        daemon: String,
        /// The task's id.
        task: String,
    },
    /// Turn the daemon's "GitHub tokens" opt-in on or off; answered `github_tokens` (#2061 M5d2).
    SetGithubTokens {
        /// The daemon's id.
        daemon: String,
        /// The opt-in.
        enabled: bool,
    },
    /// Store the daemon's GitHub token on its machine, or remove it for `null`; answered
    /// `github_tokens`. The token is never sent back (#2061 M5d2).
    SetGithubToken {
        /// The daemon's id.
        daemon: String,
        /// The token; `null` removes the stored one.
        token: Option<crate::platform::protocol::messages::SecretText>,
    },
    /// The orchestrator's named GitHub tokens, never a value; answered `github_token_list`
    /// (#2126, FR-001).
    ListGithubTokens,
    /// Store a new named token; answered `github_token_list`, or refused `duplicate_name`,
    /// `invalid_name`, `invalid_owner` or `invalid_token` (#2126, FR-001). Owner only (FR-004).
    AddGithubToken {
        /// The unique name.
        name: String,
        /// The token; never sent back.
        value: crate::platform::protocol::messages::SecretText,
        /// The repository owner it is for (FR-006); absent: it never matches by owner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
    /// Replace a token's value and owner, keeping its id and name; answered `github_token_list`
    /// (#2126, FR-001). Owner only (FR-004).
    ReplaceGithubToken {
        /// The token's id (`token`: `id` is the request's).
        token: String,
        /// The new value; never sent back.
        value: crate::platform::protocol::messages::SecretText,
        /// The new owner; absent clears it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
    /// Remove a token; answered `github_token_list`, or `confirm_required` naming the projects
    /// mapped to it while `confirm` is false (#2126, US1-3). Owner only (FR-004).
    RemoveGithubToken {
        /// The token's id (`token`: `id` is the request's).
        token: String,
        /// The user confirmed that the mapped projects lose their token.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        confirm: bool,
    },
    /// Map a project, by its identity, to a token, or clear its mapping for `null`; answered
    /// `github_token_list` (#2126, FR-005). Owner only (FR-004).
    MapProjectToken {
        /// The project's identity (`remote:`, `override:` or `local:`).
        project: String,
        /// The token's id; `null` clears the mapping.
        token: Option<String>,
    },
    /// The orchestrator's upstream credentials for the MCP relay, never a value; answered
    /// `upstream_credential_list` (#2175 M16, FR-037).
    ListUpstreamCredentials,
    /// Store a new upstream credential; answered `upstream_credential_list`, or refused
    /// `upstream_name_taken`, `invalid_upstream_name`, `invalid_upstream_url`,
    /// `invalid_upstream_auth` or `invalid_upstream_value` (#2175 M16). Owner only.
    AddUpstreamCredential {
        /// The unique name; also the segment of its relay URL.
        name: String,
        /// The upstream's base URL.
        url: String,
        /// How the value is sent.
        auth: UpstreamAuthSpec,
        /// The value; never sent back.
        value: crate::platform::protocol::messages::SecretText,
    },
    /// Change an upstream credential's value, URL or auth, keeping its name; an absent field is
    /// kept. Answered `upstream_credential_list`; running work is told the new value (#2175 M16).
    /// Owner only.
    ReplaceUpstreamCredential {
        /// The credential's name.
        name: String,
        /// The new value; never sent back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<crate::platform::protocol::messages::SecretText>,
        /// The new URL.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        /// The new auth.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auth: Option<UpstreamAuthSpec>,
    },
    /// Remove an upstream credential and its mappings; answered `upstream_credential_list`.
    /// Running work that holds it is told to drop it (#2175 M16). Owner only.
    RemoveUpstreamCredential {
        /// The credential's name.
        name: String,
    },
    /// Make exactly `names` the upstream credentials of a project (zero or more); answered
    /// `upstream_credential_list` (#2175 M16). Owner only.
    MapProjectUpstreams {
        /// The project's identity.
        project: String,
        /// The credentials' names.
        names: Vec<String>,
    },
    /// The orchestrator's project registry, in identity order; answered `project_registry`
    /// (#2126 M4, FR-023).
    ListProjectRegistry,
    /// Every coordinator of the tenant but `implicit` and the removed ones, with its runtime and no
    /// daemon; answered `coordinators` (#2778, FR-001, FR-007).
    ListCoordinators,
    /// Add a repository to a registry project; answered `project_registry` (#2778, FR-083). As
    /// `update_project`; refused `invalid_repository_url`, `duplicate_repository`,
    /// `repository_in_use` or `unknown_project`. Clones nothing.
    AddProjectRepository {
        /// The project's identity.
        project: String,
        /// The repository URL.
        url: String,
        /// Its default branch; absent: the repository's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default_branch: Option<String>,
    },
    /// Remove a repository from a registry project; answered `project_registry` (#2778, FR-084).
    /// Refused `unknown_repository`, `last_repository`, `harness_repository` or `unknown_project`.
    RemoveProjectRepository {
        /// The project's identity.
        project: String,
        /// The repository's id.
        repository: String,
    },
    /// Make a repository the project's harness; answered `project_registry` (#2778, FR-097).
    /// Refused `unknown_repository` or `unknown_project`.
    SetProjectHarness {
        /// The project's identity.
        project: String,
        /// The repository's id.
        repository: String,
    },
    /// A project's settings warnings, newest first; answered `project_warnings` (#2778, FR-095).
    /// Empty until workspaces record them. Refused `unknown_project`.
    ListProjectWarnings {
        /// The project's identity.
        project: String,
    },
    /// The coordinators' questions, oldest first; answered `questions` (#2778 M3, FR-032).
    /// Refused `not_found` for an unknown coordinator.
    ListQuestions {
        /// Only this coordinator's; absent: every coordinator's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        coordinator: Option<String>,
        /// Only questions in this status; absent: all.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<QuestionStatus>,
    },
    /// A coordinator's children, one row per unit it started (#2778 M4, FR-020); answered
    /// `children`, at most [`CHILDREN_PAGE`] rows, `next` the cursor of the following page.
    /// Refused `not_found` for an unknown coordinator.
    ListChildren {
        /// The coordinator's id.
        coordinator: String,
        /// The `next` of the previous page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<String>,
    },
    /// A coordinator's queue in position order (#2778 M5, FR-064); answered `queue`. Refused
    /// `not_found` for an unknown coordinator.
    ListQueue {
        /// The coordinator's id.
        coordinator: String,
    },
    /// Move a task in TODO to `position` (#2778 M5, FR-065); starts nothing.
    /// Answered `task`; refused `not_found`, `task_running` or `task_finished`. A position past
    /// the end means last.
    ReorderQueueTask {
        /// The task's id.
        task: String,
        /// Its new position, 0 first.
        position: u32,
    },
    /// Cancel a task in TODO (#2778 M5, FR-065); answered `task`. Refused
    /// `not_found`, `task_running` or `task_finished`.
    CancelQueueTask {
        /// The task's id.
        task: String,
    },
    /// Put a task on hold (#2956 FR-001): its worker is stopped and its slot is free until a user
    /// resumes it; answered `task`. A held task stays as it is. Refused `not_found` or
    /// `task_finished`.
    HoldTask {
        /// The task's id.
        task: String,
    },
    /// Set whether the worker of a task fixes failed checks and conflicts without being asked, before
    /// what its coordinator says (#3072 FR-002); answered `task`. It holds at once, and the same value
    /// succeeds and is not audited. Refused `not_found` or `task_finished`.
    SetTaskAutoFix {
        /// The task's id.
        task: String,
        /// `default` follows the coordinator.
        value: AutoFix,
    },
    /// Take the hold of a task away (#2956 FR-011): it goes on once the room it needs is free;
    /// answered `task`. One that is not on hold stays as it is. Refused `not_found` or
    /// `task_finished`.
    ResumeTask {
        /// The task's id.
        task: String,
    },
    /// Run a task before all others (#2956 FR-015, FR-019), and put the tasks of `hold` on hold to make
    /// room for it, in one step; answered `task`. A task on hold is resumed with it, and an id of `hold`
    /// that is over or unknown is passed over. Refused `not_found`, `task_finished`, `held_dependency`
    /// when it comes after one of `hold`, or `invalid_argument` for itself in `hold` or over 200 ids.
    RunTaskFirst {
        /// The task's id.
        task: String,
        /// The ids of the tasks to put on hold.
        hold: Vec<String>,
    },
    /// Take the mark of a task that runs first away (#2956 FR-015); answered `task`. One without the
    /// mark stays as it is. Refused `not_found` or `task_finished`.
    ClearTaskFirst {
        /// The task's id.
        task: String,
    },
    /// What room a task lacks to run first, and which tasks have it (#2956 FR-019); answered
    /// `first_room`. Refused `not_found` or `task_finished`.
    GetFirstRoom {
        /// The task's id.
        task: String,
    },
    /// Take away the task that a task BLOCKED by it comes after (#2814, FR-053); answered `task`.
    /// Refused `not_found` or `not_blocked`.
    RemoveTaskDependency {
        /// The task's id.
        task: String,
    },
    /// Send feedback on the changes of a task to its worker: the note and, rendered, the draft
    /// comments of its worktree; answered `task` (#3178).
    SendTaskFeedback {
        /// The task's id.
        task: String,
        /// The overall note.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// Ask for changes: the item goes back to IMPLEMENT, from CI or REVIEW/SHIP.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        request_changes: bool,
        /// The user has draft comments: refuse rather than send the note without them.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        with_comments: bool,
        /// The pull request whose drafts go along with the working tree's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
        /// With `request_changes`: the pull requests at the commits the user saw.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        heads: Vec<DecidedHead>,
    },
    /// Decide about an item in REVIEW/SHIP (#2814 FR-041); answered `task`. `approve` is for the
    /// owner, the rest for whoever may write. Refused `forbidden`, `not_found`, `not_in_review`,
    /// `heads_changed` for other commits than it is at, `already_decided` naming who decided what,
    /// `note_required` for all but `approve`, or `too_large` over 16 KiB of note.
    DecideTask {
        /// The task's id.
        task: String,
        /// What.
        decision: TaskDecision,
        /// The pull requests and commits the user saw.
        heads: Vec<DecidedHead>,
        /// What the user wrote.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// Take the approval of an item back while nothing of it was sent to GitHub (#3158); answered
    /// `task`. Only an owner. Refused `not_found`, `already_merged`, `merge_under_way`,
    /// `not_approved`, or `merges_without_approval` where the project needs none.
    WithdrawApproval {
        /// The task's id.
        task: String,
    },
    /// Try the merge again that GitHub refused (#2814 FR-044); answered `task`. Refused
    /// `not_found` or `not_approved`.
    RetryMerge {
        /// The task's id.
        task: String,
    },
    /// The recorded plan of a task (#2814, FR-021); answered `task_plan`. Refused `not_found` for
    /// an unknown task and for one without a plan.
    GetTaskPlan {
        /// The task's id.
        task: String,
    },
    /// Every step of a task's flow with its state (#3061); answered `task_steps`. Refused `not_found`
    /// for an unknown task and for one whose steps are not known.
    GetTaskSteps {
        /// The task's id.
        task: String,
    },
    /// What the next task of a project runs (#3061 US3): its flow files of the default branch, combined;
    /// answered `project_flow` within 10 s. It changes nothing, and every role may ask. Refused
    /// `not_found` for an unknown project.
    GetProjectFlow {
        /// The project's identity.
        project: String,
    },
    /// A coordinator's PR monitors (#2778 M6, FR-071, FR-079); answered `prs`. Read only: the
    /// client never writes to GitHub. Refused `not_found` for an unknown coordinator.
    ListPrs {
        /// The coordinator's id.
        coordinator: String,
    },
    /// Answer a question as the user (#2778 M3, FR-033): the first answer wins. Exactly one of
    /// `text` and `option`; answered `question`. Refused `not_found`, `already_answered`,
    /// `question_closed`, `too_large` or `invalid_answer`.
    AnswerQuestion {
        /// The question's request id.
        request_id: String,
        /// A free-text answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// One of the question's options.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        option: Option<String>,
    },
    /// Answer a coordinator's proposal to change how the workers of a project run (#2996 FR-008,
    /// FR-010); answered `worker_proposal_answered`. The only answer to one: `answer_question`
    /// refuses it. Refused `not_found` or `invalid_answer`.
    AnswerWorkerProposal {
        /// The proposal's id.
        proposal: String,
        /// The user's decision.
        answer: ProposalAnswer,
        /// A note to the coordinator, up to 2,000 characters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// Whether the cluster has room now for the larger size of an open proposal (#3079 FR-018);
    /// answered `proposal_room`. Refused `not_open` or `not_a_larger_size`. Every role.
    GetProposalRoom {
        /// The proposal's id.
        proposal: String,
    },
    /// How the workers of a project run: its values, the open proposals and the changes (#2996
    /// FR-031); answered `worker_settings`. Refused `not_found`. Every role.
    WorkerSettings {
        /// The project's registry identity.
        project: String,
        /// The id of the last change that is shown already: the changes before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
    },
    /// Take a change of how a project's workers run back: the value before it applies again (#2996
    /// FR-032); answered `worker_change_reverted`. Refused `not_found`.
    RevertWorkerChange {
        /// The change's id.
        change: String,
    },
    /// Dismiss an `asker gone` question (#2778 M3, FR-036); answered `question`. Refused
    /// `not_found` or `question_closed`.
    DismissQuestion {
        /// The question's request id.
        request_id: String,
    },
    /// Change one registry project, adding it when its identity is new; answered
    /// `project_registry` (#2126 M4, FR-005). Owner only (FR-004).
    UpdateProject {
        /// The project's identity (`project`: `id` is the request's).
        project: String,
        /// What changes; an absent field is kept.
        patch: Box<ProjectPatch>,
    },
    /// Delete a registry project placed nowhere, with its mappings and the credentials only it
    /// used; answered `project_registry` (#2277, FR-003). Owner only, as `update_project`.
    /// Refused `still_placed`, `unknown_project`, or `credentials_changed` naming the credentials
    /// when `remove_credentials` is not exactly them.
    DeleteProject {
        /// The project's identity.
        project: String,
        /// The credentials the user confirmed removing with it, by name.
        #[serde(default)]
        remove_credentials: Vec<String>,
    },
    /// Store a registry project's Jira API token on the orchestrator, or remove it for `null`;
    /// answered `jira_token`, never with the value (#2341, FR-006). Owner only, as
    /// `update_project`; refused `unknown_project` for an identity the registry does not hold.
    SetProjectJiraToken {
        /// The project's identity.
        project: String,
        /// The token; `null` (or blank) removes the stored one.
        token: Option<crate::platform::protocol::messages::SecretText>,
    },
    /// Create a coordinator with its project selection in one step; answered `coordinator` with
    /// its id (#2451, FR-003). User-only (owner or operator): no tool or link message carries it.
    /// Refused `unknown_project`, `duplicate_name`, `reserved_name`, `invalid_name`,
    /// `invalid_project` or `too_many_projects`.
    CreateCoordinator {
        /// The coordinator's name, unique per tenant; `implicit` is reserved.
        name: String,
        /// The projects it may use: registry identities, each once.
        projects: Vec<String>,
        /// A template (M16): accepted and not interpreted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        template: Option<String>,
        /// What its session and its workers start on (#2811); absent, all "Default". Refused
        /// `invalid_choice` naming the field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choices: Option<CoordinatorChoicesWire>,
    },
    /// Replace a coordinator's project selection in one step; answered `coordinator`. The same set
    /// succeeds and is not audited (#2451, FR-004). User-only, as `create_coordinator`; an unknown
    /// coordinator is `not_found`.
    SetCoordinatorProjects {
        /// The coordinator's id.
        coordinator: String,
        /// The projects it may use: registry identities, each once.
        projects: Vec<String>,
        /// What the owner confirmed, needed when the coordinator merges without approval and a
        /// project is added (#3247, FR-012): only an owner may then; refused `owner_only`, or
        /// answered `confirmation_outdated`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirm: Option<ApprovalConfirmation>,
    },
    /// Replace what a coordinator's session and its workers start on, all four values in one step
    /// (#2811); answered `coordinator`. A running session is not changed. User-only, as
    /// `create_coordinator`; refused `invalid_choice` naming the field, or `not_found`.
    SetCoordinatorChoices {
        /// The coordinator's id.
        coordinator: String,
        /// The values.
        choices: CoordinatorChoicesWire,
    },
    /// Set whether the workers of a coordinator fix failed checks and conflicts without being asked
    /// (#3072 FR-001); answered `coordinator`. It holds at once for every task without a value of its
    /// own, and no running session is touched. The same value succeeds and is not audited. User-only;
    /// refused `reserved_name` or `not_found`.
    SetCoordinatorAutoFix {
        /// The coordinator's id.
        coordinator: String,
        /// Whether they do.
        on: bool,
    },
    /// Set or remove one value of a coordinator (#3247, FR-005); answered `coordinator`, or
    /// `invalid_setting` or `confirmation_outdated` with nothing changed. It holds for every task
    /// of the coordinator without an override. The same value succeeds and is not audited. Owner
    /// and operator; the approval only an owner, refused `owner_only` (FR-011). Refused
    /// `not_found`.
    SetCoordinatorSetting {
        /// The coordinator's id.
        coordinator: String,
        /// The setting and its value.
        #[serde(flatten)]
        change: CoordinatorSettingChange,
        /// What the preview named, needed where the change lets merges go without approval.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirm: Option<ApprovalConfirmation>,
    },
    /// Choose one value for one open task before what its coordinator says, or take the choice back
    /// (#3247, FR-006); answered `task`, or `invalid_setting` or `confirmation_outdated` with
    /// nothing changed. A "required" holds for the tasks linked to it too (FR-038). The same choice
    /// succeeds and is not audited. Owner and operator; the approval only an owner, refused
    /// `owner_only` (FR-011). Refused `not_found` or `task_finished`.
    SetTaskSetting {
        /// The task's id.
        task: String,
        /// The setting and the choice; no value is "default".
        #[serde(flatten)]
        change: TaskSettingChange,
        /// What the preview named, needed where the change lets merges go without approval or
        /// lifts a "required" of linked tasks.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirm: Option<ApprovalConfirmation>,
    },
    /// What a change of the approval reaches (#3247, FR-014); answered `approval_preview`.
    /// Nothing is changed. Owner only.
    PreviewApproval {
        /// The change about to be made.
        change: ApprovalChange,
    },
    /// Change one of the two default models of Settings (#2992, FR-002): what sessions started
    /// afterwards run on when nothing closer names a model. No running session is changed. Answered
    /// `default_models`; the same value succeeds and is not audited. User-only; refused
    /// `invalid_choice` for a model the pickers do not offer.
    SetDefaultModel {
        /// Whose default.
        role: DefaultModelRole,
        /// `default`, or one of the offered models.
        model: String,
    },
    /// Start a coordinator's session in its state area on `daemon`, creating the area there when
    /// it is not (#2460 M1, FR-017, FR-021); answered `coordinator_runtime`. For a coordinator
    /// with no dedicated pod. User-only; refused `implicit_coordinator`, `removed`,
    /// `dedicated_pod`, `daemon_offline`, `daemon_too_old` or `occupied`.
    StartCoordinatorSession {
        /// The coordinator's id.
        coordinator: String,
        /// The daemon to start it on; absent: the orchestrator chooses one (#2778, R5), refused
        /// `no_capacity` when none is eligible.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        daemon: Option<String>,
    },
    /// Start a `failed` coordinator's dedicated pod again: a new series of attempts (#2460 M2,
    /// FR-005, US2.3); answered `coordinator_runtime`. User-only; refused `not_failed`,
    /// `no_dedicated_pod`, `pods_unavailable`, `implicit_coordinator` or `removed`.
    StartCoordinator {
        /// The coordinator's id.
        coordinator: String,
    },
    /// Remove a coordinator: stop its session and remove its state areas, now on an online daemon
    /// and when it next links on an offline one (#2460, FR-020); answered `coordinator_runtime`.
    /// Every later request on it is refused `removed`. User-only. Where its workers have pods of
    /// their own (#2915), `loss_confirmation` when one would lose work that `accept_loss` does not
    /// name; without the field, as an older client asks, refused `unsaved_work`.
    RemoveCoordinator {
        /// The coordinator's id.
        coordinator: String,
        /// The units whose loss the user confirmed; an empty list asks what would be lost.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accept_loss: Option<Vec<String>>,
    },
    /// Release the kept pod of a closed worker with what is unsaved in it (#2915 FR-019); answered
    /// `ok`, or `loss_confirmation` when `seen` does not name what is unsaved now. User-only;
    /// refused `not_kept`.
    DiscardWorkerPod {
        /// The unit's id.
        unit: String,
        /// The `digest` of the `loss_confirmation` the user confirmed; empty to ask for one.
        #[serde(default)]
        seen: String,
    },
    /// Let a worker that waits for room go on at its last size (#3079); answered `ok`, also when
    /// the choice is already made. User-only; refused `not_waiting_for_room`, `has_room`,
    /// `last_size_unknown`, `cluster_unavailable` or `not_stored`.
    ContinueAtLastSize {
        /// The unit's id.
        unit: String,
    },
    /// Start the session of a worker again, in a kept pod too (#2915 FR-019); answered `ok`.
    /// User-only.
    StartWorkerSession {
        /// The unit's id.
        unit: String,
    },
    /// A coordinator's runtime: where its session stands (#2460); answered `coordinator_runtime`.
    GetCoordinatorRuntime {
        /// The coordinator's id.
        coordinator: String,
    },
    /// The files of a coordinator's state area (#3160); answered `state_files`. Refused
    /// `area_missing`, `daemon_offline` or `daemon_too_old`.
    ListStateFiles {
        /// The coordinator's id.
        coordinator: String,
    },
    /// One file of a coordinator's state area (#3160); answered `state_file`. Refused as
    /// `list_state_files`, and `file_missing` or `invalid_area_path`.
    ReadStateFile {
        /// The coordinator's id.
        coordinator: String,
        /// Relative to the area, `/` separated.
        path: String,
    },
    /// Replace one file of a coordinator's state area (#3160), if it is still the version `base`;
    /// answered `state_file_written`. Owner and operator.
    WriteStateFile {
        /// The coordinator's id.
        coordinator: String,
        /// `memory.md`, `decisions.md` or a file under `notes/`.
        path: String,
        /// The whole new text.
        content: String,
        /// The version the text was made from; absent for a file that must not exist yet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
    },
    /// A project's implementation rules (#3160); answered `implementation_rules`.
    GetImplementationRules {
        /// The project's registry identity.
        project: String,
    },
    /// Replace a project's implementation rules (#3160), if they are still the version `base`;
    /// answered `implementation_rules_saved`. Owner and operator. Refused `too_long`.
    SetImplementationRules {
        /// The project's registry identity.
        project: String,
        /// The whole new text; empty for no rules.
        text: String,
        /// The version of the rules the text was made from.
        base: String,
    },
    /// Dismiss a registry project's tracker notice for good; answered `ok`, again `ok` when there
    /// is none (#2341). Owner only, as `update_project`.
    DismissTrackerNotice {
        /// The project's identity.
        project: String,
    },
    /// The daemon's label-to-type mapping; answered `label_mapping` (#2061 M5c2).
    GetLabelMapping {
        /// The daemon's id.
        daemon: String,
    },
    /// Replace the daemon's label-to-type mapping; answered `label_mapping` with the mapping
    /// saved (#2061 M5c2).
    SetLabelMapping {
        /// The daemon's id.
        daemon: String,
        /// The mapping, in order.
        entries: Vec<crate::trackers::issue_types::LabelTypeEntry>,
    },
    /// A project's setup command as this orchestrator holds it; answered `project_setup`
    /// (#2061 M6a2).
    GetProjectSetup {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
    },
    /// Set (or, with `command` absent or blank, clear) a project's setup command; answered
    /// `project_setup` with what is kept. Never starts a run (#2061 M6a2).
    SetProjectSetup {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The shell command line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    /// Run the project's setup command at a location; answered `ok`, or refused `invalid_input`
    /// (no command), `busy` (already running) or `not_found` (#2061 M6a2).
    RunSetup {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
    },
    /// End the setup run at a location and what it started; answered `ok`, or refused
    /// `not_found` when none runs there (#2061 M6a2).
    StopSetup {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
    },
    /// Follow a location's latest setup run: answered `setup_opened` with its state and output so
    /// far, then `setup_changed` and `setup_output` as it goes (#2061 M6a2).
    OpenSetup {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The location's id.
        location: String,
    },
    /// Stop following a location's setup run. No reply on success.
    CloseSetup {
        /// The location's id.
        location: String,
    },
    /// Create a worktree on `branch`; answered `worktree_created` (#2061 M4a).
    CreateWorktree {
        /// The daemon's id.
        daemon: String,
        /// The project's id.
        project: String,
        /// The branch.
        branch: String,
        /// Where the branch comes from.
        from: BranchSource,
    },
}

/// Where a project's setup run is (#2061 M6a2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetupRunState {
    /// Still going.
    Running,
    /// Exited with status 0.
    Succeeded,
    /// Exited non-zero, was ended by a signal, or could not start.
    Failed,
    /// Ended by **Stop setup**.
    Stopped,
    /// The daemon stopped while it ran.
    Interrupted,
}

/// The destructive operation an agent asked the user to confirm (#2284).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationOperation {
    /// `delete_worktree`.
    DeleteWorktree,
    /// `delete_session`.
    DeleteSession,
    /// `stop_session`.
    StopSession,
    /// `interrupt_session`.
    InterruptSession,
    /// `send_session_input`.
    SendInput,
    /// `create_issue` (#2816).
    CreateIssue,
    /// `comment_on_issue` (#2816).
    CommentOnIssue,
    /// `adopt_worktree`.
    AdoptWorktree,
}

/// The parent an adoption gives a worktree (BUG-2600). The project folder is a case of its own, so
/// no worktree named `default` is taken for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfirmationParent {
    /// The project folder.
    ProjectRoot,
    /// A worktree.
    Worktree {
        /// Its display name.
        name: String,
        /// Its directory name.
        dir_name: String,
    },
}

/// What a coordinator wants to write to GitHub issues, in full (#2816, FR-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssuePrompt {
    /// `owner/name`.
    pub repository: String,
    /// The issue a comment is for; absent for a new issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
    /// The issue's title.
    pub title: String,
    /// The issue's or the comment's text.
    pub body: String,
}

/// An agent's request waiting for the user's answer (#2284).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PendingConfirmation {
    /// The daemon the agent runs on.
    pub daemon: String,
    /// The prompt's id, echoed by `answer_confirmation`.
    pub id: u64,
    /// What the agent asks to do.
    pub operation: ConfirmationOperation,
    /// The worktree's display name, the session's label, or the repository.
    pub target: String,
    /// For an adoption: the directory name of the worktree `target` names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_dir: Option<String>,
    /// For an adoption: the parent the worktree gets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ConfirmationParent>,
    /// The asking session's label.
    pub requester: String,
    /// Milliseconds left of the daemon's wait, or of the retained period, when this list was sent.
    pub expires_in_ms: u32,
    /// The requester is among the sessions the operation ends.
    pub self_targeted: bool,
    /// For a worktree delete: changed and untracked files that would be lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsaved_files: Option<u32>,
    /// For a worktree delete: commits on no remote-tracking branch that would be lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpushed_commits: Option<u32>,
    /// The agent's call no longer waits; it applies the answer when it asks again, and
    /// `expires_in_ms` is the time left of the retained period (#2349).
    #[serde(default)]
    pub retained: bool,
    /// What is written to GitHub, for `create_issue` and `comment_on_issue` (#2816). An allow also
    /// covers what the same session later writes to this repository's issues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssuePrompt>,
}

/// A location's latest setup run as the client sees it (#2061 M6a2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetupRunView {
    /// The run's id, unique on its daemon.
    pub id: u64,
    /// The command line it ran.
    pub command: String,
    /// Where it is.
    pub state: SetupRunState,
    /// Why it ended, in the daemon's words (the last line of its output); absent while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When it started, seconds since the epoch.
    pub started_at: u64,
    /// When it ended, seconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// The index one past its last output line.
    pub output_lines: u64,
}

/// Where a new worktree's branch comes from (#2061 M4a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BranchSource {
    /// A fresh branch at the project's HEAD.
    New,
    /// An existing local branch.
    Local,
    /// A local branch tracking the branch of this name on `remote`.
    Remote(String),
}

/// One open GitHub issue (#2061 M4c1).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubIssue {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its label names.
    pub labels: Vec<String>,
    /// When it was last updated (RFC 3339).
    pub updated_at: String,
    /// Who opened it.
    pub author: String,
    /// Its whole body as plain text, for the prompt's `{issue_body}` (#2198); empty when absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
}

/// The body is user text: it stays out of every log line and panic message (038 FR-025).
impl std::fmt::Debug for GithubIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GithubIssue")
            .field("number", &self.number)
            .field("title", &self.title)
            .field("labels", &self.labels)
            .field("updated_at", &self.updated_at)
            .field("author", &"<redacted>")
            .field("body", &"<redacted>")
            .finish()
    }
}

/// A pull request's state (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PullRequestState {
    /// Open.
    Open,
    /// Open as a draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

/// A pull request's combined checks (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChecksState {
    /// No checks (or merged, closed).
    None,
    /// Running or queued, none failed.
    Pending,
    /// All passed.
    Passing,
    /// One or more failed.
    Failing,
}

/// GitHub's review decision (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    /// No decision.
    None,
    /// Approved.
    Approved,
    /// Changes requested.
    ChangesRequested,
    /// A review is required.
    ReviewRequired,
}

/// The pull request a worktree's branch is shown with (#2061 M4c1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequest {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its address on GitHub.
    pub url: String,
    /// Its state.
    pub state: PullRequestState,
    /// Its checks.
    pub checks: ChecksState,
    /// Its review decision.
    pub review: ReviewDecision,
    /// GitHub reports a merge conflict.
    pub conflict: bool,
}

/// The issue a worktree's directory names (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueStatus {
    /// Its number.
    pub number: u64,
    /// Still open.
    pub open: bool,
}

/// A daemon's settings as the web sees them (#2061 M5c, contracts/settings-ws.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Settings {
    /// Pull request status is read and shown (`pr_status_enabled`).
    pub pull_requests: bool,
    /// The GitHub issues integration is on.
    pub github_issues: bool,
    /// The Jira integration is on.
    pub jira: bool,
    /// New sessions are guarded to their own worktree.
    pub worktree_guard: bool,
    /// Terminal history is saved to disk.
    pub save_terminal_history: bool,
    /// The provider a new session runs when none is chosen (`default_ai_cli`), as `list_providers`
    /// names it.
    pub default_provider: String,
    /// The text a new worktree's first prompt starts from (`default_prompt_template`), with the
    /// placeholders `{issue}` `{issue_title}` `{issue_body}` `{branch}` `{type}` `{name}`; empty for
    /// none (#2061 M6c).
    pub default_prompt_template: String,
    /// The environment-include script is sourced for new sessions (`env_include_enabled`, #2061
    /// M6a1).
    pub env_include_enabled: bool,
    /// The script it sources (`env_include_script_path`).
    pub env_include_script_path: String,
    /// How long it may run, in seconds, as the daemon keeps it (`env_include_timeout_secs`).
    pub env_include_timeout_secs: u64,
}

/// The Claude plan's usage a daemon holds, the windows still current (#2061 M6c2,
/// contracts/plan-usage-ws.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanUsage {
    /// Non-empty, in the source's key order.
    pub windows: Vec<PlanWindow>,
    /// Index into `windows` of the window the status bar shows.
    pub headline: usize,
    /// The percentage at which a window warns (50 to 100), from the daemon's setting.
    pub warn_percent: u8,
    /// When the daemon accepted the reading, in Unix seconds.
    pub obtained_at: i64,
}

/// One limit window of a [`PlanUsage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanWindow {
    /// The source's key (`five_hour`, `seven_day`, ...).
    pub key: String,
    /// The window's name as the user reads it (`5-hour`, `Weekly`).
    pub name: String,
    /// The used percentage times ten, rounded; above 1000 when the plan is over its limit.
    pub used_tenths: u32,
    /// When the window resets, in Unix seconds; absent when the source gave no time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
}

/// The settings an `update_settings` changes; `None` leaves one as it is (#2061 M5c).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsChange {
    /// See [`Settings::pull_requests`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_requests: Option<bool>,
    /// See [`Settings::github_issues`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_issues: Option<bool>,
    /// See [`Settings::jira`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<bool>,
    /// See [`Settings::worktree_guard`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_guard: Option<bool>,
    /// See [`Settings::save_terminal_history`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_terminal_history: Option<bool>,
    /// See [`Settings::default_prompt_template`] (#2061 M6c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_prompt_template: Option<String>,
    /// See [`Settings::env_include_enabled`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_include_enabled: Option<bool>,
    /// See [`Settings::env_include_script_path`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_include_script_path: Option<String>,
    /// See [`Settings::env_include_timeout_secs`]; the daemon clamps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_include_timeout_secs: Option<u64>,
}

/// A daemon's start script as its configuration file resolved it, and how the last run went
/// (#2061 M6a3, contracts/settings-ws.md). Read-only: the script is a file on the daemon's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartupState {
    /// The daemon's configuration file has a `[startup]` table.
    pub configured: bool,
    /// The daemon's own resolved line for it (script, shell, timeout, `on_failure`, `run`,
    /// `export_env`); never a secret. Absent when not `configured`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// A restart-only key (this one included) changed since the daemon started.
    pub restart_needed: bool,
    /// How this start's run of the script went; absent when it ran none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<StartupRun>,
}

/// How a run of a daemon's start script ended (#2061 M6a3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartupRun {
    /// How it ended.
    pub outcome: StartupRunOutcome,
    /// Why it counts as a failure; absent for `ok` and `skipped`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<StartupRunReason>,
    /// Unix seconds when it ended.
    pub finished_at: u64,
    /// The end of its output, only for `warned` and `failed`: a script that went well may have
    /// echoed what it read, so none of it is sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<String>,
}

/// See [`StartupRun::outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartupRunOutcome {
    /// It exited 0.
    Ok,
    /// `run = once_per_container` and nothing it reads changed.
    Skipped,
    /// It failed and the daemon serves (`on_failure = warn`).
    Warned,
    /// It failed and the daemon refused to start (`on_failure = refuse`).
    Failed,
}

/// See [`StartupRun::reason`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartupRunReason {
    /// What kind of failure.
    pub kind: StartupRunReasonKind,
    /// The exit status, signal number, error text or path the kind has; absent for `timeout`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// See [`StartupRunReason::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartupRunReasonKind {
    /// A non-zero exit status.
    Exit,
    /// A signal ended it.
    Signal,
    /// `timeout_secs` ran out.
    Timeout,
    /// The shell could not be started.
    Spawn,
    /// The script or its env file could not be read.
    FileMissing,
}

/// One open Jira ticket (#2061 M4c3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JiraTicket {
    /// Its key, `<PROJECT>-<number>`.
    pub key: String,
    /// The number in its key.
    pub number: u64,
    /// Its summary.
    pub title: String,
    /// Its labels.
    pub labels: Vec<String>,
    /// When it was last updated, as Jira writes it.
    pub updated_at: String,
    /// Who reported it.
    pub author: String,
    /// Its issue type's name (`Bug`, `Story`, ...); absent when Jira named none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
}

/// What a change list is compared with (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChangeBase {
    /// The merge-base of `HEAD` and the default branch.
    MergeBase {
        /// The default branch as git names it.
        branch: String,
    },
    /// No base: the list is against `HEAD` as far as it can be.
    Unknown {
        /// Why.
        reason: ChangeBaseUnknown,
    },
    /// `HEAD`: the project root, or a repository with no commit.
    Head,
}

/// Why a worktree has no base (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeBaseUnknown {
    /// No `origin/HEAD`, `main` or `master`.
    NoDefaultBranch,
    /// `HEAD` and the default branch share no commit.
    NoCommonHistory,
}

/// How a file changed (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangedFileStatus {
    /// New (an untracked file too, with `untracked` set).
    Added,
    /// Content changed.
    Modified,
    /// Gone.
    Deleted,
    /// Moved from `from`.
    Renamed,
    /// Only the file mode changed.
    ModeOnly,
}

/// One changed file of `change_list` (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedFile {
    /// The path now.
    pub path: String,
    /// The old path of a rename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// How it changed.
    pub status: ChangedFileStatus,
    /// Not tracked by git.
    pub untracked: bool,
    /// Lines added; 0 for a binary file.
    pub added: u32,
    /// Lines removed; 0 for a binary file.
    pub removed: u32,
    /// Binary or not UTF-8.
    pub binary: bool,
    /// Over the size limits: its diff needs `force_large`.
    pub large: bool,
}

/// Which version of a file a review comment's lines are numbered in (#2061 M5e2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSide {
    /// The file as it is now: context and added lines.
    New,
    /// The base version: removed lines.
    Old,
}

/// What a review comment's state means to the user (#2061 M5e2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus {
    /// Written, not sent.
    Draft,
    /// Typed into the session, no report yet.
    Sent,
    /// Reported as applied.
    Applied,
    /// Reported as answered.
    Answered,
}

/// How a sent comment was handled, when a client marks it by hand (#2061 M5e2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOutcome {
    /// The change was made.
    Applied,
    /// Not made; the note says why.
    Answered,
}

/// One review comment on a line range of one side of one file (#2061 M5e2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewComment {
    /// Its identity (a UUID).
    pub id: String,
    /// The file, relative to the location, `/`-separated.
    pub path: String,
    /// Which version the lines are numbered in.
    pub side: ReviewSide,
    /// The first line (1-based).
    pub start: u32,
    /// The last line (inclusive).
    pub end: u32,
    /// Those lines' text when the comment was made, one entry per line.
    pub quote: Vec<String>,
    /// What the user wrote.
    pub text: String,
    /// Draft, sent, applied or answered.
    pub status: CommentStatus,
    /// The latest report's reply, once reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// The pull request whose diff the comment is on; absent for the working tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
}

/// One file marked reviewed (#2061 M5e3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewMark {
    /// The file, relative to the location, `/`-separated.
    pub path: String,
    /// The pull request the mark is on; absent for the working tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    /// The mark is on the file's change now (`false`: changed since, or no longer changed);
    /// absent when not known (a pull request's mark, until its diff is read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<bool>,
}

/// The pull request a comment is anchored on: the number and head branch, and the head commit
/// of the diff the comment's lines were read at (#2061 M5e6b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewPrAnchor {
    /// The pull request's number, above 0.
    pub number: u64,
    /// Its head branch.
    pub head_branch: String,
    /// The head commit of the diff shown (40 or 64 hex digits).
    pub head_commit: String,
}

/// A pull request as `pr_file_diff` read it (#2061 M5e6b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrHead {
    /// The pull request's number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its head branch.
    pub head_branch: String,
    /// Open, draft, merged or closed.
    pub state: PullRequestState,
    /// The head commit the diff was read at.
    pub head_commit: String,
}

/// One change to a location's review comments (#2061 M5e2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReviewEdit {
    /// Add a draft on lines `start..=end` of `side` of `path`, of the working tree.
    Add {
        /// The file, relative to the location, `/`-separated.
        path: String,
        /// Which version the lines are numbered in.
        side: ReviewSide,
        /// The first line (1-based).
        start: u32,
        /// The last line (inclusive).
        end: u32,
        /// Those lines' text, one entry per line.
        quote: Vec<String>,
        /// What the user wrote.
        text: String,
        /// The pull request whose diff the lines are on, as `pr_file_diff` answered it; absent
        /// for the working tree (#2061 M5e6b).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<ReviewPrAnchor>,
    },
    /// Replace a draft's text.
    SetText {
        /// The comment's id.
        id: String,
        /// Its new text.
        text: String,
    },
    /// Delete a draft.
    Delete {
        /// The comment's id.
        id: String,
    },
    /// Remove every sent comment of the working tree, or of pull request `pr`.
    ClearSent {
        /// The pull request; absent for the working tree.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
    },
    /// Remove every draft of the working tree, or of pull request `pr`, not inside a send.
    DiscardPending {
        /// The pull request; absent for the working tree.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
    },
    /// Mark a sent comment applied or answered by hand; `note` is required for `answered`.
    Mark {
        /// The comment's id.
        id: String,
        /// Applied or answered.
        outcome: ReviewOutcome,
        /// The user's note.
        note: String,
    },
}

/// One file's diff (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileDiff {
    /// A text diff; no hunks when the file is unchanged.
    Text {
        /// The unified hunks.
        hunks: Vec<Hunk>,
    },
    /// A binary file.
    Binary,
    /// A file that is not UTF-8.
    NotUtf8,
    /// Only the mode changed.
    ModeOnly,
    /// Over the size limits and not asked for.
    TooLarge {
        /// Lines added.
        added: u32,
        /// Lines removed.
        removed: u32,
    },
}

/// One hunk of a unified diff (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Hunk {
    /// The first old line (0 when the old side is empty).
    pub old_start: u32,
    /// Old lines covered.
    pub old_len: u32,
    /// The first new line (0 when the new side is empty).
    pub new_start: u32,
    /// New lines covered.
    pub new_len: u32,
    /// The text after the second `@@`.
    pub section: String,
    /// The lines, in order.
    pub lines: Vec<DiffLine>,
    /// The old side's last line has no newline.
    pub old_no_newline: bool,
    /// The new side's last line has no newline.
    pub new_no_newline: bool,
}

/// One line of a hunk, without its line ending (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiffLine {
    /// Context, added or removed.
    pub kind: DiffLineKind,
    /// The old line number; absent for an added line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<u32>,
    /// The new line number; absent for a removed line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<u32>,
    /// The text.
    pub text: String,
}

/// Which side a [`DiffLine`] belongs to (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    /// In both versions.
    Context,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

/// One worktree's review status (#2061 M4c1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LocationReview {
    /// The location's id.
    pub location: String,
    /// Its branch.
    pub branch: String,
    /// Its pull request; absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequest>,
    /// The issue its directory names; absent when none or unreadable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueStatus>,
}

/// One branch a worktree can be created on (#2061 M4a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Branch {
    /// Its short name.
    pub name: String,
    /// The remote it is on; absent for a local branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// Checked out somewhere, so no new worktree can take it.
    pub blocked: bool,
}

impl RequestBody {
    /// The daemon a request names, for the kinds that name one.
    pub fn daemon(&self) -> Option<&str> {
        match self {
            Self::ReadSession { daemon, .. }
            | Self::ListProviders { daemon }
            | Self::CreateSession { daemon, .. }
            | Self::EndSession { daemon, .. }
            | Self::RestartSession { daemon, .. }
            | Self::RenameSession { daemon, .. }
            | Self::DismissLostToOom { daemon, .. }
            | Self::OpenTerminal { daemon, .. }
            | Self::OpenTranscript { daemon, .. }
            | Self::AnswerConfirmation { daemon, .. }
            | Self::SendPrompt { daemon, .. }
            | Self::AnswerPermission { daemon, .. }
            | Self::StopTurn { daemon, .. }
            | Self::StopSession { daemon, .. }
            | Self::EditQueued { daemon, .. }
            | Self::RemoveQueued { daemon, .. }
            | Self::TakeQueued { daemon, .. }
            | Self::ReleaseQueue { daemon, .. }
            | Self::SendNow { daemon, .. }
            | Self::InterruptAndSend { daemon, .. }
            | Self::ReadPermissionInput { daemon, .. }
            | Self::SetEffort { daemon, .. }
            | Self::SetModel { daemon, .. }
            | Self::SetPermissionMode { daemon, .. }
            | Self::AddProject { daemon, .. }
            | Self::ForgetProject { daemon, .. }
            | Self::ForgetDaemon { daemon }
            | Self::ReconnectDaemon { daemon }
            | Self::ListBranches { daemon, .. }
            | Self::ListIssues { daemon, .. }
            | Self::ReviewStatus { daemon, .. }
            | Self::ListChanges { daemon, .. }
            | Self::ListPrChanges { daemon, .. }
            | Self::FileDiff { daemon, .. }
            | Self::PrFileDiff { daemon, .. }
            | Self::GetReview { daemon, .. }
            | Self::EditReview { daemon, .. }
            | Self::SetReviewed { daemon, .. }
            | Self::SendReview { daemon, .. }
            | Self::ListTickets { daemon, .. }
            | Self::GetSettings { daemon }
            | Self::GetPlanUsage { daemon }
            | Self::RefreshClaudeState { daemon }
            | Self::RenderPromptTemplate { daemon, .. }
            | Self::GetStartup { daemon }
            | Self::GetStartupScript { daemon }
            | Self::SetStartupScript { daemon, .. }
            | Self::GetDaemonEnvAllowlist { daemon }
            | Self::SetDaemonEnvAllowlist { daemon, .. }
            | Self::DismissEnvNotice { daemon }
            | Self::UpdateSettings { daemon, .. }
            | Self::GetJiraToken { daemon, .. }
            | Self::SetJiraToken { daemon, .. }
            | Self::GetGithubTokens { daemon }
            | Self::GetHeldTokens { daemon }
            | Self::RestartTask { daemon, .. }
            | Self::SetGithubTokens { daemon, .. }
            | Self::SetGithubToken { daemon, .. }
            | Self::GetLabelMapping { daemon }
            | Self::SetLabelMapping { daemon, .. }
            | Self::GetProjectSetup { daemon, .. }
            | Self::SetProjectSetup { daemon, .. }
            | Self::RunSetup { daemon, .. }
            | Self::StopSetup { daemon, .. }
            | Self::OpenSetup { daemon, .. }
            | Self::CreateWorktree { daemon, .. } => Some(daemon),
            Self::ReportView { daemon, .. } | Self::StartCoordinatorSession { daemon, .. } => {
                daemon.as_deref()
            }
            Self::ListUpstreamCredentials
            | Self::AddUpstreamCredential { .. }
            | Self::ReplaceUpstreamCredential { .. }
            | Self::RemoveUpstreamCredential { .. }
            | Self::MapProjectUpstreams { .. }
            | Self::ListGithubTokens
            | Self::AddGithubToken { .. }
            | Self::ReplaceGithubToken { .. }
            | Self::RemoveGithubToken { .. }
            | Self::MapProjectToken { .. }
            | Self::ListProjectRegistry
            | Self::GetTokenUse { .. }
            | Self::MarkSuggestion { .. }
            | Self::ListCoordinators
            | Self::AddProjectRepository { .. }
            | Self::RemoveProjectRepository { .. }
            | Self::SetProjectHarness { .. }
            | Self::ListProjectWarnings { .. }
            | Self::ListQuestions { .. }
            | Self::ListChildren { .. }
            | Self::ListQueue { .. }
            | Self::ReorderQueueTask { .. }
            | Self::CancelQueueTask { .. }
            | Self::HoldTask { .. }
            | Self::SetTaskAutoFix { .. }
            | Self::ResumeTask { .. }
            | Self::RunTaskFirst { .. }
            | Self::ClearTaskFirst { .. }
            | Self::GetFirstRoom { .. }
            | Self::RemoveTaskDependency { .. }
            | Self::DecideTask { .. }
            | Self::SendTaskFeedback { .. }
            | Self::WithdrawApproval { .. }
            | Self::RetryMerge { .. }
            | Self::GetTaskPlan { .. }
            | Self::GetTaskSteps { .. }
            | Self::GetProjectFlow { .. }
            | Self::ListPrs { .. }
            | Self::AnswerQuestion { .. }
            | Self::AnswerWorkerProposal { .. }
            | Self::WorkerSettings { .. }
            | Self::GetProposalRoom { .. }
            | Self::RevertWorkerChange { .. }
            | Self::ListStateFiles { .. }
            | Self::ReadStateFile { .. }
            | Self::WriteStateFile { .. }
            | Self::GetImplementationRules { .. }
            | Self::SetImplementationRules { .. }
            | Self::DismissQuestion { .. }
            | Self::ListInterruptedTasks
            | Self::UpdateProject { .. }
            | Self::DeleteProject { .. }
            | Self::SetProjectJiraToken { .. }
            | Self::DismissTrackerNotice { .. }
            | Self::CreateCoordinator { .. }
            | Self::SetCoordinatorProjects { .. }
            | Self::SetCoordinatorChoices { .. }
            | Self::SetCoordinatorAutoFix { .. }
            | Self::SetCoordinatorSetting { .. }
            | Self::SetTaskSetting { .. }
            | Self::PreviewApproval { .. }
            | Self::SetDefaultModel { .. }
            | Self::StartCoordinator { .. }
            | Self::RemoveCoordinator { .. }
            | Self::DiscardWorkerPod { .. }
            | Self::ContinueAtLastSize { .. }
            | Self::StartWorkerSession { .. }
            | Self::GetCoordinatorRuntime { .. }
            | Self::CreateEnrollmentToken { .. }
            | Self::ListProvisioners
            | Self::ListProvisionedDaemons
            | Self::AddProvisionedDaemon { .. }
            | Self::EditProvisionedDaemon { .. }
            | Self::StartProvisionedDaemon { .. }
            | Self::StopProvisionedDaemon { .. }
            | Self::RemoveProvisionedDaemon { .. }
            | Self::GetStartAttempt { .. }
            | Self::ReplaceProvisionedDaemon { .. }
            | Self::ListEnrollmentTokens
            | Self::RevokeEnrollmentToken { .. }
            | Self::RevokeDaemon { .. }
            | Self::ListUsers
            | Self::InviteCreate { .. }
            | Self::UserSetRole { .. }
            | Self::UserRemove { .. }
            | Self::IdentityUnlink { .. }
            | Self::Ping
            | Self::ListDaemons
            | Self::ListDaemonDetails
            | Self::ListSessions
            | Self::Subscribe { .. }
            | Self::CloseTerminal { .. }
            | Self::TerminalInput { .. }
            | Self::TerminalResize { .. }
            | Self::CloseTranscript { .. }
            | Self::CloseSetup { .. } => None,
        }
    }
}

/// What a new session runs (#2061): a login shell, or an AI CLI by its provider id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NewSessionKind {
    /// A login shell.
    Terminal,
    /// An AI CLI, as `providers` names it.
    Provider(String),
}

/// A position in a terminal session's output: the epoch of its process and a byte offset (#2061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalPosition {
    /// The process's epoch.
    pub epoch: u64,
    /// The byte offset since the process started.
    pub pos: u64,
}

/// A position in the change feed: the orchestrator's epoch and a sequence number in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Position {
    /// The feed's epoch (random per orchestrator process).
    pub epoch: u64,
    /// The last sequence number seen.
    pub seq: u64,
}

/// A message from the orchestrator: a reply (its request's `id`) or unsolicited (no `id`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerMessage {
    /// The request this answers; absent on `changes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    /// What is said.
    #[serde(flatten)]
    pub body: ServerBody,
}

impl ServerMessage {
    /// The reply to request `id`.
    pub fn reply(id: u64, body: ServerBody) -> Self {
        Self { id: Some(id), body }
    }

    /// A `refused` error answering request `id`, with the `reason` a client translates (#2061).
    pub fn refused(id: u64, reason: impl Into<String>, message: impl Into<String>) -> Self {
        Self::error_with_reason(id, ErrorCode::Refused, reason.into(), message.into())
    }

    /// A `rate_limited` error answering request `id`, `reason` naming the limit (#1742, FR-004).
    pub fn rate_limited(id: u64, reason: impl Into<String>, message: impl Into<String>) -> Self {
        Self::error_with_reason(id, ErrorCode::RateLimited, reason.into(), message.into())
    }

    fn error_with_reason(id: u64, code: ErrorCode, reason: String, message: String) -> Self {
        Self {
            id: Some(id),
            body: ServerBody::Error {
                code,
                reason: Some(reason),
                message,
            },
        }
    }

    /// The typed error answering request `id` (or a frame with no readable id).
    pub fn error(id: Option<u64>, code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            id,
            body: ServerBody::Error {
                code,
                reason: None,
                message: message.into(),
            },
        }
    }
}

/// What a [`ServerMessage`] says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerBody {
    /// The answer to a socket's first `auth` frame: who signed in, with their role as of now.
    /// Unsolicited, so it has no `id` (#1736 FR-001).
    AuthOk {
        /// The signed-in user.
        user: SignedInUser,
    },
    /// The signed-in user's role changed while the socket is open: sent within 5 s of the change,
    /// once per change, from the revalidation tick, the user's auth event or before the reply to
    /// the next request. Unsolicited, so it has no `id` (#1736 FR-001, SC-004).
    RoleChanged {
        /// The role now.
        role: UserRole,
    },
    /// The answer to `ping`.
    Pong,
    /// The answer to `list_daemons`.
    Daemons {
        /// In the orchestrator's order.
        rows: Vec<Daemon>,
    },
    /// The answer to `list_daemon_details` (#2061 M5g3a).
    DaemonDetails {
        /// In the registry's order (by id).
        rows: Vec<DaemonDetail>,
    },
    /// The answer to `create_enrollment_token`: the secret, once (#1729 FR-019).
    EnrollmentTokenCreated(CreatedEnrollmentToken),
    /// The answer to `list_enrollment_tokens`: newest first, never a secret.
    EnrollmentTokens {
        /// The tokens.
        tokens: Vec<EnrollmentTokenRow>,
    },
    /// The answer to `list_users`: active users by id (#1953, FR-001).
    Users {
        /// The users.
        rows: Vec<UserRow>,
    },
    /// The answer to `invite_create`: the token, once (#1733, FR-012).
    InviteCreated(CreatedInvite),
    /// The answer to `list_provisioners` (#1957).
    Provisioners {
        /// One row per kind.
        kinds: Vec<ProvisionerKind>,
    },
    /// The answer to `list_provisioned_daemons`.
    ProvisionedDaemons {
        /// The same rows as `Snapshot.provisioned`.
        rows: Vec<ProvisionedSummary>,
    },
    /// The answer to `add_provisioned_daemon` and `edit_provisioned_daemon`.
    ProvisionedDaemon {
        /// The stored row.
        row: ProvisionedSummary,
    },
    /// The settings failed validation; nothing was stored.
    InvalidSettings {
        /// One entry per bad field.
        fields: Vec<FieldError>,
    },
    /// The name is taken.
    NameInUse {
        /// The id of the daemon that holds it.
        existing: String,
    },
    /// A stop or remove needs the owner's confirmation first.
    ConfirmationRequired {
        /// The active sessions a stop would end.
        #[serde(default)]
        sessions: Vec<String>,
        /// What a removal would delete.
        #[serde(default)]
        will_delete: Vec<String>,
        /// What a removal would lose of a worker's work (#2915): only for a worker's daemon that
        /// belongs to no worker.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unsaved: Option<UnsavedWork>,
    },
    /// What a `remove_coordinator` or a `discard_worker_pod` would lose (#2915): nothing was done.
    LossConfirmation {
        /// Each worker with unsaved work, with work that cannot be read, or in a turn.
        workers: Vec<WorkerLoss>,
    },
    /// The answer to a confirmed `remove_provisioned_daemon`.
    Removed {
        /// What could not be cleaned up on the target.
        leftovers: Vec<String>,
    },
    /// The answer to `get_start_attempt`.
    StartAttempt {
        /// The steps run so far, in order.
        steps: Vec<StartStepRow>,
        /// Why it failed, when it did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failure: Option<FailureRecord>,
    },
    /// The answer to `list_sessions`.
    Sessions {
        /// In the orchestrator's order.
        rows: Vec<Session>,
    },
    /// The answer to `read_session`.
    SessionContent {
        /// The session read.
        session: String,
        /// Its content, oldest first.
        entries: Vec<ContentEntry>,
    },
    /// The answer to `subscribe`: changes after `seq` follow, each once and in order.
    Subscribed {
        /// The feed's epoch.
        epoch: u64,
        /// The position the changes follow.
        seq: u64,
        /// Present when the client asked with no `since`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snapshot: Option<Snapshot>,
    },
    /// Changes, unsolicited, in `seq` order.
    Changes {
        /// The feed's epoch.
        epoch: u64,
        /// The changes.
        changes: Vec<Change>,
    },
    /// The changes the client asked from are no longer held: subscribe again with no `since`.
    ResyncNeeded {
        /// The feed's epoch.
        epoch: u64,
        /// The feed's last sequence number.
        seq: u64,
        /// Why.
        reason: ResyncReason,
    },
    /// Unsolicited, no `id`: the orchestrator is shutting down (#1742, FR-007). The close 1012
    /// follows at once; the client reconnects without showing an error.
    GoingAway,
    /// The answer to `list_providers` (#2061).
    Providers {
        /// Provider ids, in the daemon's order.
        rows: Vec<String>,
    },
    /// The answer to `create_session` (#2061).
    SessionCreated {
        /// The new session's id.
        session: String,
    },
    /// The answer to a change that has nothing else to say (#2061).
    Ok,
    /// The answer to `add_project` by `url`: the project, registered and cloning or already
    /// present (#2081).
    ProjectAdded {
        /// The project's id.
        project: String,
    },
    /// The answer to `open_terminal`: output follows from `pos` (#2061).
    TerminalOpened {
        /// The session.
        session: String,
        /// Its process's epoch.
        epoch: u64,
        /// The oldest retained position.
        start: u64,
        /// The position of the next output.
        pos: u64,
    },
    /// Terminal output, unsolicited: `data` starts at `pos` (#2061, FR-012).
    TerminalOutput {
        /// The session.
        session: String,
        /// Its process's epoch.
        epoch: u64,
        /// The position of the first byte.
        pos: u64,
        /// Standard base64 of at most 64 KiB.
        data: String,
    },
    /// Output in `from..to` is lost and skipped, unsolicited (#2061).
    TerminalGap {
        /// The session.
        session: String,
        /// Its process's epoch.
        epoch: u64,
        /// The first skipped position.
        from: u64,
        /// The position after the skipped range.
        to: u64,
    },
    /// Output of `stream` (a session's terminal) was lost while its daemon's link was down and
    /// the daemon's backlog overflowed (#1730 FR-008); output continues after it, unsolicited.
    /// `null` counts are unknown.
    StreamGap {
        /// The stream: the session whose output it is.
        stream: String,
        /// Frames lost.
        frames: Option<u64>,
        /// Bytes lost.
        bytes: Option<u64>,
    },
    /// The process restarted: clear the terminal; output continues from `pos` (#2061).
    TerminalReset {
        /// The session.
        session: String,
        /// The new epoch.
        epoch: u64,
        /// Where output continues.
        pos: u64,
    },
    /// The session's process ended, unsolicited (#2061).
    TerminalEnded {
        /// The session.
        session: String,
        /// Its exit status, when it has one.
        exit_status: Option<i32>,
    },
    /// The answer to `open_transcript`: the entries so far; `transcript_entries` follow (#2061).
    TranscriptOpened {
        /// The session.
        session: String,
        /// Its entries, oldest first.
        entries: Vec<ContentEntry>,
        /// Its permission prompts pending now, oldest first (#2061 M3c).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        prompts: Vec<super::permission::PermissionPrompt>,
        /// Whether it shows raw entries (#2061 T266): absent from an orchestrator that does not
        /// know `raw`, whose pushes then carry none either.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
        /// The session's own command list, when it has one (#2351 FR-001); absent means the
        /// client shows its fixed list. Present with `commands_seq`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commands: Option<Vec<super::commands::SessionCommand>>,
        /// The daemon event `seq` the list was built from, to order it against
        /// `transcript_commands` (#2351).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commands_seq: Option<u64>,
        /// The models the agent reported it accepts, when it has (#1737 FR-002); absent means
        /// the client offers its fixed shortcuts.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        models: Vec<super::models::ReportedModelRow>,
        /// The full id of the model the session runs now, as the agent reported it (#1737
        /// FR-015); absent before it has.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolved_model: Option<String>,
        /// This open's number, as its `session_input` pushes carry it: a client drops one of an
        /// earlier open (#3001 R2). `0`, from an orchestrator that sends none, is left out.
        #[serde(default, skip_serializing_if = "no_stream")]
        stream: u64,
        /// Its turn, hold and waiting messages (#3001); absent when the daemon holds none, which
        /// is an agent that is not running and nothing that waits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<super::session_input::SessionInputView>,
    },
    /// A followed session's turn, hold or queue changed, unsolicited: the whole new state (#3001).
    SessionInput {
        /// The session.
        session: String,
        /// The `stream` of the open whose relay sent it.
        stream: u64,
        /// The state.
        input: super::session_input::SessionInputView,
    },
    /// The answer to `take_queued` (#3001).
    QueuedTaken(super::session_input::TakenMessage),
    /// The answer to `read_permission_input` (#3001).
    PermissionInput(super::session_input::WholeInput),
    /// New transcript entries, unsolicited, in `seq` order (#2061).
    TranscriptEntries {
        /// The session.
        session: String,
        /// The entries, oldest first.
        entries: Vec<ContentEntry>,
        /// The `raw` its `open_transcript` asked: a client that opened the transcript again with
        /// the other value drops what the earlier relay still had in flight, numbered otherwise
        /// (#2061 T266).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// The session's command list changed, unsolicited: the whole new list (#2351 FR-002).
    TranscriptCommands {
        /// The session.
        session: String,
        /// The daemon event `seq` the list was built from, as `commands_seq`.
        seq: u64,
        /// The list.
        commands: Vec<super::commands::SessionCommand>,
        /// The `raw` of the open whose relay sent it, as on `transcript_entries`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// The session's model list or resolved model changed, unsolicited: the whole new state
    /// (#1737).
    TranscriptModels {
        /// The session.
        session: String,
        /// The models the agent reported it accepts.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        models: Vec<super::models::ReportedModelRow>,
        /// The full id of the model the session runs now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolved_model: Option<String>,
        /// The `raw` of the open whose relay sent it, as on `transcript_entries`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// The transcript stream restarted or fell behind: drop it and open it again (#2061).
    TranscriptReset {
        /// The session.
        session: String,
        /// The `raw` of the relay that ended, as on its `transcript_entries` (#2061 T266).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        raw: bool,
    },
    /// A followed session's agent asks the user, unsolicited (#2061 M3c).
    PermissionRequested {
        /// The session.
        session: String,
        /// What is asked.
        prompt: super::permission::PermissionPrompt,
    },
    /// A permission prompt of a followed session ended, unsolicited (#2061 M3c).
    PermissionResolved {
        /// The session.
        session: String,
        /// The prompt's id.
        prompt: u64,
        /// The tool call it belonged to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<String>,
        /// How it ended.
        resolution: super::permission::PermissionResolution,
    },
    /// The answer to `list_branches` (#2061 M4a).
    Branches {
        /// Local branches first, as the daemon orders them.
        rows: Vec<Branch>,
    },
    /// The answer to `list_issues` (#2061 M4c1).
    Issues {
        /// Most recently updated first.
        issues: Vec<GithubIssue>,
        /// GitHub's count of open issues ; for a search, how many hits are held (not a GitHub total).
        total_open: u64,
        /// Every open issue is held, so a search can stay in the client.
        complete: bool,
    },
    /// The answer to `list_tickets` (#2061 M4c3).
    Tickets {
        /// Most recently updated first.
        tickets: Vec<JiraTicket>,
        /// How many tickets are held: Jira gives no total.
        total_open: u64,
        /// Every open ticket is held, so a search can stay in the client; never for a search.
        complete: bool,
    },
    /// The answer to `review_status` (#2061 M4c1): one row per worktree with a branch.
    ReviewStatus {
        /// The rows.
        rows: Vec<LocationReview>,
        /// Pull requests were read: `false` while pull request status is off on the daemon, so a
        /// row without one says nothing.
        pull_requests: bool,
        /// Issue states were read: `false` while GitHub issues are off on the daemon.
        issues: bool,
    },
    /// The answer to `list_changes` (#2098): the header and the rows from one read.
    #[serde(rename = "change_list")]
    ChangeList {
        /// The checked-out branch; absent when detached.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        /// What the files are compared with.
        base: ChangeBase,
        /// Commits ahead of the base's branch; only with a merge-base.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ahead: Option<u32>,
        /// Commits behind the base's branch; only with a merge-base.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        behind: Option<u32>,
        /// The changed files, sorted by path.
        files: Vec<ChangedFile>,
        /// Every changed file.
        total: u32,
        /// `total` minus the rows sent.
        omitted: u32,
    },
    /// The answer to `list_pr_changes` (#2061 M5e5): a pull request's files.
    #[serde(rename = "pr_change_list")]
    PrChangeList {
        /// The changed files, sorted by path.
        files: Vec<ChangedFile>,
        /// Every changed file.
        total: u32,
        /// `total` minus the rows sent.
        omitted: u32,
    },
    /// The answer to `file_diff` (#2098).
    FileDiff {
        /// The file's diff.
        diff: FileDiff,
    },
    /// The answer to `pr_file_diff` (#2061 M5e6b): the file's diff and the pull request as it
    /// was when the diff was read.
    PrFileDiff {
        /// The file's diff.
        diff: FileDiff,
        /// The pull request; a comment on the diff's lines is anchored on it.
        pr: PrHead,
    },
    /// The answer to `get_review`, `edit_review`, `set_reviewed` and `send_review` (#2061 M5e2): the location's comments after
    /// the change, and whether a send is in progress.
    Review {
        /// Every comment, pending and sent, in the order the daemon keeps them.
        comments: Vec<ReviewComment>,
        /// A send of the pending comments to the location's session is in progress.
        sending: bool,
        /// Every reviewed mark (#2061 M5e3).
        marks: Vec<ReviewMark>,
    },
    /// The answer to `get_settings` and `update_settings` (#2061 M5c).
    Settings {
        /// The daemon's settings.
        settings: Settings,
    },
    /// The answer to `render_prompt_template` (#2061 M6c3).
    RenderedPrompt {
        /// The rendered prompt; absent when the daemon has no template, it does not parse, or it
        /// renders blank.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// The answer to `refresh_claude_state` (#1952).
    ClaudeState {
        /// The daemon's Claude state after the check.
        report: crate::sessions::claude_state::ClaudeStateReport,
    },
    /// The answer to `get_plan_usage` (#2061 M6c2).
    PlanUsage {
        /// The usage the daemon holds, or absent while plan usage is off or nothing is read yet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<PlanUsage>,
    },
    /// The answer to `get_token_use` (#3141).
    TokenUse {
        /// What was asked for.
        view: Box<super::token_use::TokenUseView>,
    },
    /// The answer to `mark_suggestion` (#3141).
    SuggestionMarked,
    /// The answer to `get_startup` (#2061 M6a3).
    Startup {
        /// The daemon's start script and last run.
        startup: StartupState,
    },
    /// The answer to `get_startup_script` and `set_startup_script` (#2061 M6a3b).
    StartupScript {
        /// The daemon may change its start script: it started with a configuration file that its
        /// image or chart does not fix (a pod daemon's does).
        editable: bool,
        /// The start script, `null` when the daemon has none.
        script: Option<crate::platform::protocol::messages::StartupScriptForm>,
    },
    /// The answer to `get_daemon_env_allowlist` and `set_daemon_env_allowlist` (#2175, FR-045).
    DaemonEnvAllowlist {
        /// The daemon may change it: it started with a configuration file that its image or chart
        /// does not fix (a pod daemon's does).
        editable: bool,
        /// The names, sorted.
        names: Vec<String>,
    },
    /// The answer to `create_coordinator` and `set_coordinator_projects` (#2451).
    Coordinator {
        /// The coordinator as stored.
        coordinator: CoordinatorRow,
    },
    /// The answer to `preview_approval` (#3247).
    ApprovalPreview {
        /// What the change reaches.
        preview: ApprovalPreview,
    },
    /// A change of the approval whose confirmation is missing or names something else than it
    /// reaches now (#3247, FR-014): nothing was changed.
    ConfirmationOutdated {
        /// What it reaches now.
        preview: ApprovalPreview,
    },
    /// A value outside its setting's choices (#3247, FR-005): nothing was changed.
    InvalidSetting {
        /// The setting.
        setting: String,
        /// What it can be.
        choices: Vec<String>,
    },
    /// The answer to `set_default_model` (#2992).
    DefaultModels {
        /// The pair as stored.
        default_models: DefaultModelsWire,
    },
    /// The answer to `list_coordinators` (#2778, FR-001): every coordinator but `implicit` and the
    /// removed ones, by name.
    Coordinators {
        /// The coordinators.
        coordinators: Vec<CoordinatorView>,
    },
    /// The answer to `list_project_warnings` (#2778, FR-095), newest first.
    ProjectWarnings {
        /// The warnings.
        warnings: Vec<ProjectWarning>,
    },
    /// The answer to `list_questions` (#2778 M3), oldest first.
    Questions {
        /// The questions.
        questions: Vec<QuestionRow>,
    },
    /// The answer to `list_children` (#2778 M4).
    Children {
        /// The children of this page.
        children: Vec<ChildRow>,
        /// The cursor of the next page; absent on the last.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next: Option<String>,
    },
    /// The answer to `list_queue` (#2778 M5), in position order.
    Queue {
        /// The tasks.
        tasks: Vec<TaskRow>,
    },
    /// The answer to `reorder_queue_task`, `cancel_queue_task` (#2778 M5) and `remove_task_dependency`.
    Task {
        /// The task as stored now.
        task: TaskRow,
    },
    /// The answer to `get_first_room` (#2956).
    FirstRoom {
        /// What the task lacks.
        room: FirstRoom,
    },
    /// The answer to `get_task_plan` (#2814).
    TaskPlan {
        /// The task's id.
        task: String,
        /// The plan, Markdown.
        body: String,
        /// When it was recorded, Unix seconds.
        recorded_at: i64,
    },
    /// The answer to `get_task_steps` (#3061).
    TaskSteps {
        /// Another one once a step of the task changed.
        version: String,
        /// The steps, as the worker's daemon told them last.
        steps: crate::platform::client_api::task_steps::StepsView,
    },
    /// The answer to `get_project_flow` (#3061).
    ProjectFlow {
        /// The flow, or why there is none.
        flow: crate::platform::client_api::project_flow::ProjectFlow,
    },
    /// The answer to `list_prs` (#2778 M6), in registration order.
    Prs {
        /// The monitors.
        prs: Vec<PrRow>,
    },
    /// The answer to `answer_question` and `dismiss_question` (#2778 M3).
    Question {
        /// The question as stored now.
        question: QuestionRow,
    },
    /// The answer to `answer_worker_proposal` (#2996).
    WorkerProposalAnswered {
        /// What came of it.
        outcome: ProposalOutcome,
        /// The proposal's question as stored now.
        question: QuestionRow,
    },
    /// The answer to `get_proposal_room` (#3079).
    ProposalRoom {
        /// The proposal's id.
        proposal: String,
        /// Whether there is room now. It reserves nothing.
        answer: RoomAnswer,
        /// When that was, Unix seconds.
        at: i64,
    },
    /// The answer to `worker_settings` (#2996).
    WorkerSettings {
        /// How the project's workers run.
        settings: Box<WorkerSettingsView>,
    },
    /// The answer to `list_state_files` (#3160).
    StateFiles {
        /// By path.
        files: Vec<crate::platform::area_files::AreaFile>,
    },
    /// The answer to `read_state_file` (#3160).
    StateFile {
        /// The text; absent when it is too large or not text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        /// Its version, which a write names.
        version: String,
        /// Whether the user may write it.
        editable: bool,
    },
    /// The answer to `write_state_file` (#3160).
    StateFileWritten {
        /// What came of it.
        outcome: StateFileWrite,
    },
    /// The answer to `get_implementation_rules` (#3160).
    ImplementationRules {
        /// The rules now.
        rules: ImplementationRules,
    },
    /// The answer to `set_implementation_rules` (#3160).
    ImplementationRulesSaved {
        /// Whether the text is stored; `false` when the rules changed since `base`.
        saved: bool,
        /// The rules now: the stored text, or the one that was not seen.
        rules: ImplementationRules,
    },
    /// The answer to `revert_worker_change` (#2996).
    WorkerChangeReverted {
        /// What came of it.
        outcome: RevertOutcome,
    },
    /// The answer to `start_coordinator_session`, `remove_coordinator` and
    /// `get_coordinator_runtime` (#2460).
    CoordinatorRuntime {
        /// The coordinator's runtime.
        runtime: CoordinatorRuntimeView,
    },
    /// The answer to `get_jira_token` and `set_jira_token` (#2061 M5c2).
    JiraToken {
        /// A token is stored for the project.
        saved: bool,
    },
    /// The answer to `get_github_tokens`, `set_github_tokens` and `set_github_token` (#2061
    /// M5d2). Never carries the token.
    GithubTokens {
        /// The opt-in is on.
        enabled: bool,
        /// A token is stored.
        saved: bool,
    },
    /// The answer to `get_held_tokens` (#2126 M6, FR-017): in task order, never a value.
    HeldTokens {
        /// The held tokens.
        tokens: Vec<crate::platform::protocol::messages::HeldToken>,
    },
    /// The orchestrator's named GitHub tokens, in name order (#2126, FR-001). Never a value.
    GithubTokenList {
        /// The tokens.
        tokens: Vec<GithubTokenRow>,
    },
    /// The orchestrator's upstream credentials, in name order (#2175 M16). Never a value.
    UpstreamCredentialList {
        /// The credentials.
        upstreams: Vec<UpstreamCredentialRow>,
    },
    /// The tasks a restart of their daemon interrupted (#2126 M9, FR-023), in daemon and task order.
    InterruptedTasks {
        /// The tasks.
        tasks: Vec<InterruptedTask>,
    },
    /// The orchestrator's project registry, in identity order (#2126 M4, FR-023).
    ProjectRegistry {
        /// The projects.
        projects: Vec<RegistryProject>,
    },
    /// `remove_github_token` without `confirm` for a token projects are mapped to: these lose
    /// their token when it is removed (#2126, US1-3).
    ConfirmRequired {
        /// The mapped projects' identities.
        projects: Vec<String>,
    },
    /// The answer to `get_label_mapping` and `set_label_mapping` (#2061 M5c2).
    LabelMapping {
        /// The mapping, in order.
        entries: Vec<crate::trackers::issue_types::LabelTypeEntry>,
    },
    /// A project's setup command, `None` when it has none (#2061 M6a2).
    ProjectSetup {
        /// The command line.
        command: Option<String>,
    },
    /// The answer to `open_setup`: the latest run's state (none when there is no record) and the
    /// output lines it keeps from `first_line` (#2061 M6a2).
    SetupOpened {
        /// The location's id.
        location: String,
        /// The latest run, `None` when the location has no record.
        run: Option<SetupRunView>,
        /// The index of `lines[0]`.
        first_line: u64,
        /// The output lines kept, oldest first.
        lines: Vec<String>,
        /// How many of the run's earliest lines the daemon no longer keeps.
        dropped: u64,
    },
    /// A followed location's setup run changed state, unsolicited (#2061 M6a2).
    SetupChanged {
        /// The location's id.
        location: String,
        /// The run, `None` when its record went away.
        run: Option<SetupRunView>,
    },
    /// A batch of a followed run's output, unsolicited; a gap from the lines held means lines
    /// were dropped (#2061 M6a2).
    SetupOutput {
        /// The location's id.
        location: String,
        /// The run the lines belong to.
        run: u64,
        /// The index of `lines[0]`.
        first_line: u64,
        /// The lines, oldest first.
        lines: Vec<String>,
        /// How many of the run's earliest lines the daemon no longer keeps.
        dropped: u64,
    },
    /// A followed location's setup relay ended (the daemon was lost, or this socket stopped
    /// reading), unsolicited: drop what is held and open it again (#2061 M6a2).
    SetupReset {
        /// The location's id.
        location: String,
    },
    /// Every agent confirmation waiting for the user across all daemons, unsolicited and whole:
    /// sent when the set changes and once when the socket is ready (#2284). Each is answered with
    /// `answer_confirmation`; one that leaves the list was answered, expired or withdrawn.
    Confirmations {
        /// The pending confirmations, oldest first per daemon.
        items: Vec<PendingConfirmation>,
    },
    /// The answer to `create_worktree`: the new location's id (#2061 M4a).
    WorktreeCreated {
        /// The location.
        location: String,
    },
    /// A typed error; the connection stays open (FR-008).
    Error {
        /// What went wrong, for the client to map to its own copy.
        code: ErrorCode,
        /// The daemon's refusal kind, snake_case, for `refused` (#2061).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// For logs; never shown to a user.
        message: String,
    },
}

/// Why a resume cannot be served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResyncReason {
    /// The orchestrator restarted since.
    EpochChanged,
    /// The changes after the position were dropped from the log.
    TooOld,
    /// The position is beyond anything this orchestrator sent.
    Ahead,
}

/// A typed error (data-model.md *ErrorCode*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Not a JSON request object, or a binary frame.
    Malformed,
    /// A `type` this API does not have.
    UnknownType,
    /// The session is a terminal one; its bytes are not offered here (FR-006).
    TerminalNotSupported,
    /// No such daemon, project or session.
    NotFound,
    /// The owning daemon is not linked.
    DaemonUnreachable,
    /// The owning daemon did not answer in time.
    Timeout,
    /// The orchestrator failed.
    Internal,
    /// The daemon answered that another client holds the project.
    ProjectBusy,
    /// Any other daemon refusal; the message names it.
    Refused,
    /// The signed-in user may not change this (#2126, FR-004: settings-write is Owner only).
    Forbidden,
    /// A GitHub token of this name exists (#2126).
    DuplicateName,
    /// A GitHub token name is blank, too long or has a control character (#2126).
    InvalidName,
    /// A GitHub token owner is not a GitHub login (#2126).
    InvalidOwner,
    /// A GitHub token value is blank or has whitespace inside (#2126).
    InvalidToken,
    /// An allowlist name is set by the daemon or carries a credential (#2175, FR-045).
    EnvReserved,
    /// An allowlist name is not `[A-Za-z_][A-Za-z0-9_]*` (#2175).
    EnvNameInvalid,
    /// An upstream credential of this name exists (#2175 M16).
    UpstreamNameTaken,
    /// An upstream credential name is not 1 to 64 of letters, digits, `.`, `_` and `-` (#2175).
    InvalidUpstreamName,
    /// An upstream URL is not https (http for localhost), or has userinfo, a query or a fragment.
    InvalidUpstreamUrl,
    /// An upstream auth header is not an HTTP header name with an optional scheme.
    InvalidUpstreamAuth,
    /// An upstream value is blank or has whitespace inside.
    InvalidUpstreamValue,
    /// The project's daemon has no `mcp-relay/1`: per-project upstream credentials need a newer
    /// daemon (#2175 M16, contracts/client-api.md).
    UpstreamUnsupported,
    /// The connection is over its request limit (#1742, FR-004); `reason` names the limit, the
    /// connection stays open.
    RateLimited,
}

/// How an upstream credential's value is sent: in `header`, after `scheme` and a space when there
/// is one (#2175 M16, FR-038).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpstreamAuthSpec {
    /// The header's name, such as `Authorization` or `X-Api-Key`.
    pub header: String,
    /// The scheme before the value, such as `Bearer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
}

/// One upstream credential as a client sees it: never its value (#2175 M16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpstreamCredentialRow {
    /// Its unique name.
    pub name: String,
    /// The upstream's base URL.
    pub url: String,
    /// How the value is sent.
    pub auth: UpstreamAuthSpec,
    /// Its value is stored (false: the row lost its file and is never handed over).
    pub saved: bool,
    /// The identities of the projects mapped to it.
    pub mapped_projects: Vec<String>,
}

/// The model and effort a coordinator's own session starts on, and the default of its workers
/// (#2811). Absent or `null` is "Default".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorChoicesWire {
    /// Its own model, one of the session pickers' names.
    #[serde(default)]
    pub model: Option<String>,
    /// Its own effort level.
    #[serde(default)]
    pub effort: Option<String>,
    /// The model of a worker whose start names none.
    #[serde(default)]
    pub worker_model: Option<String>,
    /// The effort level of a worker whose start names none.
    #[serde(default)]
    pub worker_effort: Option<String>,
}

/// A coordinator as a client sees it (#2451, contracts/coordinator-api.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorRow {
    /// Its id.
    pub id: String,
    /// Its name, unique per tenant.
    pub name: String,
    /// The projects it may use, sorted.
    pub projects: Vec<String>,
    /// What its session and its workers start on (#2811).
    #[serde(default)]
    pub choices: CoordinatorChoicesWire,
    /// Whether its workers fix failed checks and conflicts without being asked, for the tasks that
    /// set nothing of their own (#3072). Absent: they do.
    #[serde(default = "fixes_itself")]
    pub auto_fix: bool,
    /// Its values of the settings, and what its tasks get per project (#3247, FR-017).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<CoordinatorSettingsRow>,
}

/// What `auto_fix` is where nobody said.
fn fixes_itself() -> bool {
    true
}

/// What an owner confirmed, as the preview named it (#3247, FR-014).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalConfirmation {
    /// The identities of the projects reached.
    #[serde(default)]
    pub projects: Vec<String>,
    /// The ids of the tasks named; compared only where a "required" of linked tasks is lifted.
    #[serde(default)]
    pub tasks: Vec<String>,
}

/// The setting and value of a `set_coordinator_setting`; an absent value removes it. One variant
/// per setting with a coordinator level, so another one is not a request (#3247, FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "setting", content = "value", rename_all = "snake_case")]
pub enum CoordinatorSettingChange {
    /// Whether merges need the owner's approval. Text, so that another choice is answered
    /// `invalid_setting` with the choices.
    Approval(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Approval>")]
        Option<String>,
    ),
    /// How often failed checks return a task before a user is asked. A JSON value, so that another
    /// one is answered `invalid_setting` with the range.
    MaxCiBounces(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<u32>")]
        Option<serde_json::Value>,
    ),
    /// Whether queued tasks start by themselves.
    AutoStart(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<OnOff>")]
        Option<String>,
    ),
    /// The most items of a project that wait in PLAN before its tasks stop starting.
    MaxWaitingInPlan(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<u32>")]
        Option<serde_json::Value>,
    ),
    /// Hours in REVIEW/SHIP after which the user is reminded of a task.
    ReviewReminderHours(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<u32>")]
        Option<serde_json::Value>,
    ),
}

/// The choices of `auto_start`.
#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum OnOff {
    On,
    Off,
}

/// The value of the pace setting `name` that `value` names, none without one; the error is what it
/// can be.
fn pace_of_wire(
    name: &str,
    value: Option<String>,
) -> Result<Option<CoordinatorSetting>, Vec<&'static str>> {
    let choices = || match name {
        "auto_start" => vec!["on", "off"],
        "max_waiting_in_plan" => vec!["1..100"],
        "review_reminder_hours" => vec!["1..720"],
        _ => vec!["1..20"],
    };
    value
        .map(|text| CoordinatorSetting::parse(name, &text).ok_or_else(choices))
        .transpose()
}

impl CoordinatorSettingChange {
    /// The setting's name.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Approval(_) => "approval",
            Self::MaxCiBounces(_) => "max_ci_bounces",
            Self::AutoStart(_) => "auto_start",
            Self::MaxWaitingInPlan(_) => "max_waiting_in_plan",
            Self::ReviewReminderHours(_) => "review_reminder_hours",
        }
    }

    /// The value to store, `None` to remove the stored one; the error is what it can be.
    pub fn value(&self) -> Result<Option<CoordinatorSetting>, Vec<&'static str>> {
        match self {
            Self::Approval(text) => {
                Ok(approval_of(text.as_deref())?.map(CoordinatorSetting::Approval))
            }
            Self::AutoStart(text) => pace_of_wire(self.name(), text.clone()),
            Self::MaxCiBounces(number)
            | Self::MaxWaitingInPlan(number)
            | Self::ReviewReminderHours(number) => {
                let text = number.as_ref().map(serde_json::Value::to_string);
                pace_of_wire(self.name(), text)
            }
        }
    }
}

/// The approval that `text` names, none without a text; the error is what it can be.
fn approval_of(text: Option<&str>) -> Result<Option<Approval>, Vec<&'static str>> {
    let choices = || vec![Approval::Required.as_str(), Approval::NotRequired.as_str()];
    text.map(|text| Approval::parse(text).ok_or_else(choices))
        .transpose()
}

/// The setting and choice of a `set_task_setting`; no value is "default". One variant per setting
/// with a task level that is stored here, so another one is not a request (#3247, FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "setting", content = "value", rename_all = "snake_case")]
pub enum TaskSettingChange {
    /// Whether its merge needs the owner's approval. Text, so that another choice is answered
    /// `invalid_setting` with the choices.
    Approval(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<Approval>")]
        Option<String>,
    ),
    /// How often failed checks return it before a user is asked. A JSON value, so that another one
    /// is answered `invalid_setting` with the range.
    MaxCiBounces(
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<u32>")]
        Option<serde_json::Value>,
    ),
}

impl TaskSettingChange {
    /// The setting's name.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Approval(_) => "approval",
            Self::MaxCiBounces(_) => "max_ci_bounces",
        }
    }

    /// The choice to store, `None` for "default"; the error is what it can be.
    pub fn value(&self) -> Result<Option<TaskSetting>, Vec<&'static str>> {
        match self {
            Self::Approval(text) => Ok(approval_of(text.as_deref())?.map(TaskSetting::Approval)),
            Self::MaxCiBounces(number) => number
                .as_ref()
                .map(|number| {
                    TaskSetting::parse(self.name(), &number.to_string())
                        .ok_or_else(|| vec!["1..20"])
                })
                .transpose(),
        }
    }
}

/// A value in force and where it comes from (#3247, FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingInForce<T> {
    /// The value.
    pub in_force: T,
    /// Its level.
    pub source: SettingSource,
}

/// What a coordinator's tasks of one project get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingInProject<T> {
    /// The project's registry identity.
    pub project: String,
    /// The value.
    pub in_force: T,
    /// Its level.
    pub source: SettingSource,
}

/// One setting of a coordinator.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorSettingRow<T> {
    /// The coordinator's own value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
    /// What its tasks get per project it may use.
    pub projects: Vec<SettingInProject<T>>,
}

/// See [`CoordinatorRow::settings`]: one field per setting with a coordinator level.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorSettingsRow {
    /// Whether merges need the owner's approval.
    pub approval: CoordinatorSettingRow<Approval>,
    /// Whether workers fix failed checks and conflicts without being asked; `value` is absent
    /// while on.
    pub auto_fix: CoordinatorSettingRow<bool>,
    /// How often failed checks return a task before a user is asked.
    #[serde(default)]
    pub max_ci_bounces: CoordinatorSettingRow<u32>,
    /// Whether queued tasks start by themselves.
    #[serde(default)]
    pub auto_start: CoordinatorSettingRow<bool>,
    /// The most items of a project that wait in PLAN before its tasks stop starting.
    #[serde(default)]
    pub max_waiting_in_plan: CoordinatorSettingRow<u32>,
    /// Hours in REVIEW/SHIP after which the user is reminded of a task.
    #[serde(default)]
    pub review_reminder_hours: CoordinatorSettingRow<u32>,
}

/// One setting of a task: what its control shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskSettingRow<T> {
    /// The choice shown; absent is "default". A "required" of a linked task is shown here too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<T>,
    /// The value in force.
    pub in_force: T,
    /// Its level.
    pub source: SettingSource,
    /// What choosing "default" would put in force.
    pub default: SettingInForce<T>,
}

/// See [`TaskRow::settings`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskSettingsRow {
    /// Whether its merge needs the owner's approval.
    pub approval: TaskSettingRow<Approval>,
    /// How often failed checks return it before a user is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ci_bounces: Option<TaskSettingRow<u32>>,
}

/// A coordinator that has a value of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingCoordinator {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// See [`ProjectBoard::overridden_by`]: per project setting, who goes before the project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OverriddenBy {
    /// Coordinators of the project with their own approval.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approval: Vec<SettingCoordinator>,
    /// Those with their own limit of failed attempts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub max_ci_bounces: Vec<SettingCoordinator>,
    /// Those with their own automatic start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto_start: Vec<SettingCoordinator>,
    /// Those with their own number of waiting tasks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub max_waiting_in_plan: Vec<SettingCoordinator>,
    /// Those with their own hours until a reminder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review_reminder_hours: Vec<SettingCoordinator>,
}

impl OverriddenBy {
    /// Nobody goes before the project.
    pub fn is_empty(&self) -> bool {
        let lists = [
            &self.approval,
            &self.max_ci_bounces,
            &self.auto_start,
            &self.max_waiting_in_plan,
            &self.review_reminder_hours,
        ];
        lists.iter().all(|list| list.is_empty())
    }
}

/// A coordinator in the client's list and feed (#2778, FR-001, FR-007): its row and runtime, and no
/// daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorView {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The projects it may use, sorted.
    pub projects: Vec<String>,
    /// What its session and its workers start on (#2811).
    #[serde(default)]
    pub choices: CoordinatorChoicesWire,
    /// Whether its workers fix failed checks and conflicts without being asked, for the tasks that
    /// set nothing of their own (#3072). Absent: they do.
    #[serde(default = "fixes_itself")]
    pub auto_fix: bool,
    /// Its values of the settings, and what its tasks get per project (#3247, FR-017).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<CoordinatorSettingsRow>,
    /// Its runtime, daemon-free.
    pub runtime: CoordinatorRuntime,
}

/// A coordinator's runtime in the client's list and feed (#2778, data-model.md): the built
/// [`CoordinatorRuntimeView`] without `cause_detail`, `placement` or `backup`, which can name a
/// daemon or a pod, and with its cause as a [`CoordinatorCause`] in place of the raw key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorRuntime {
    /// `not_started`, `starting`, `running`, `recovering`, `failed`, `removing` or `removed`.
    pub state: String,
    /// Why it is not running, when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<CoordinatorCause>,
    /// Failed attempts in the current series.
    pub attempts: u32,
    /// Its session's id, when one is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

impl CoordinatorRuntime {
    /// The daemon-free projection of `view` (#2778, FR-007).
    pub fn of(view: &CoordinatorRuntimeView) -> Self {
        Self {
            state: view.state.clone(),
            cause: view.cause.as_deref().map(CoordinatorCause::of),
            attempts: view.attempts,
            session: view.session.clone(),
        }
    }
}

/// Why a coordinator is not running, in words a client translates (#2778, data-model.md *Cause
/// strings*); the raw `coordinator.pod.*` key never reaches a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoordinatorCause {
    /// It could not start.
    StartFailed,
    /// It was lost and is recovering.
    Lost,
    /// Its start is waiting.
    Waiting,
    /// It waits: every place for a daemon is taken (#2915 FR-015).
    NoPlace,
    /// It waits: no node of the cluster has room for its pod.
    NoNode,
    /// It waits: the quota of the cluster is used up.
    Quota,
    /// It runs under another owner.
    Owned,
    /// Its session ended.
    SessionEnded,
    /// It cannot start right now.
    Unavailable,
    /// A key this build does not know.
    Unknown,
}

impl CoordinatorCause {
    /// The cause of runtime key `key`.
    pub fn of(key: &str) -> Self {
        match key {
            "coordinator.pod.not_enrolled"
            | "coordinator.pod.failed"
            | "coordinator.pod.no_template" => Self::StartFailed,
            "coordinator.pod.lost" => Self::Lost,
            "coordinator.pod.listener_not_running" | "coordinator.pod.rollout" => Self::Waiting,
            "coordinator.pod.no_place" => Self::NoPlace,
            "coordinator.pod.unschedulable" => Self::NoNode,
            "coordinator.pod.quota_exceeded" => Self::Quota,
            "coordinator.pod.owned" => Self::Owned,
            "coordinator.pod.session_ended" => Self::SessionEnded,
            "coordinator.pod.retention_keep" => Self::Unavailable,
            _ => Self::Unknown,
        }
    }
}

/// A project settings warning (#2778, FR-095): a skill clash, a file that did not parse or an
/// ignored item. Names repositories by label, never a daemon or a path outside the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectWarning {
    /// `skill_clash`, `unparsed_file` or `ignored_item`.
    pub kind: String,
    /// The repository labels, skill or file names it concerns.
    pub args: Vec<String>,
    /// When a workspace last produced it, in Unix seconds.
    pub last_seen: u64,
}

/// One repository of a registry project (#2778, FR-080).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepositoryView {
    /// Its id within the project.
    pub id: String,
    /// Its label, unique in the project.
    pub label: String,
    /// Its URL; absent for a migrated project that had none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Its default branch; absent: the repository's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// It is the project's harness (FR-090).
    pub harness: bool,
}

/// A registry project's repositories as the feed carries them (#2778, FR-041, SC-014): keyed by
/// the project's identity, so a repository change in one window reaches every other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectRepositories {
    /// The project's identity in the registry.
    pub id: String,
    /// Its repositories in the order they were added; exactly one is the harness.
    pub repositories: Vec<RepositoryView>,
}

/// Who answered a question (#2778 M3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Answerer {
    /// `coordinator` or `user`.
    pub kind: String,
    /// The user's name; absent for the coordinator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A worker's question to its coordinator as the client sees it (#2778 M3, FR-032): keyed by
/// `request_id`; the asker is a session id the client joins to the snapshot (D5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QuestionRow {
    /// The question's request id.
    pub request_id: String,
    /// The coordinator it was asked of.
    pub coordinator: String,
    /// The asking worker's session.
    pub asker_session: String,
    /// The asking worker's unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asker_unit: Option<String>,
    /// One line.
    pub subject: String,
    /// The detail.
    pub body: String,
    /// The answers to pick from; empty: free text. A `user_only` question takes free text beside them.
    pub options: Vec<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// The coordinator escalated it to the user.
    pub escalated: bool,
    /// Only the user answers it: the runtime asked, not a worker (#2936). Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_only: bool,
    /// Its status.
    pub status: QuestionStatus,
    /// Who answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_by: Option<Answerer>,
    /// The answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// What a coordinator proposes to change, when that is the question (#2996):
    /// `answer_worker_proposal` answers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<Box<WorkerProposal>>,
    /// The failed checks and conflicts it is about, while it asks whether the worker fixes them
    /// (#3072): `options` are its only answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go_ahead: Option<Box<GoAheadQuestion>>,
}

/// What a question for the user's go-ahead is about (#3072).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoAheadQuestion {
    /// The task's id.
    pub task: String,
    /// Its title.
    pub title: String,
    /// Its pull requests that have a failed check or a conflict.
    pub prs: Vec<GoAheadPr>,
}

/// A pull request with a failed check or a conflict (#3072).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoAheadPr {
    /// The repository's label and the number, `web#12`.
    pub pr: String,
    /// Its page, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The commit.
    pub head: String,
    /// The failed checks GitHub named.
    #[serde(default)]
    pub checks: Vec<CheckLink>,
    /// A check failed, named or not.
    pub failed: bool,
    /// It conflicts with its base.
    pub conflict: bool,
    /// Its base branch, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// A user's answer to a proposal (#2996 FR-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProposalAnswer {
    /// The change is stored for the project's workers.
    Confirm,
    /// Nothing changes.
    Decline,
}

/// Whether the cluster has room for a proposed larger size now (#3079 FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoomAnswer {
    /// There is room. No version answers this yet (FR-021).
    Room,
    /// There is none.
    NoRoom,
    /// It is not known.
    Unknown,
}

/// What came of a user's answer to a proposal (#2996 FR-016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ProposalOutcome {
    /// Its value is in the cluster: every next pod of the project's workers has it.
    Confirmed,
    /// It is declined.
    Declined,
    /// A user answered it before.
    AlreadyAnswered {
        /// Who.
        by: String,
        /// How.
        answer: ProposalState,
    },
    /// A newer one took its place, which this answer does not count for.
    Replaced {
        /// The newer one's id.
        by_proposal: String,
    },
    /// Its coordinator took it back, was removed, or lost the project.
    Withdrawn,
    /// What it was made for no longer holds: it changes nothing any more.
    Outdated {
        /// What is different now.
        why: String,
    },
    /// The value could not be stored. Nothing changed and it stays open.
    NotWritten {
        /// Why not.
        why: String,
    },
    /// A confirmation of it is being stored, and it is not known yet whether it was: it shows as
    /// `applying` until that is settled. It takes no other answer meanwhile.
    Settling,
}

/// The workers that a proposed change reaches (#2996 FR-009).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProposalAffects {
    /// The workers of the project now: each has the new value from its next pod on.
    pub workers: u32,
    /// How many of them ran out of memory and are started again for it.
    pub restarts: u32,
}

/// A coordinator's proposal to change one setting of a project's workers (#2996 FR-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerProposal {
    /// Its id, which is its question's request id.
    pub id: String,
    /// The project's registry identity.
    pub project: String,
    /// `memory`, `memory_request`, `cpu`, `model`, `effort`, `startup_script`, `instructions`,
    /// `env:<name>`, `skill:<name>`, `hook:<name>` or `mcp_server:<name>`.
    pub setting: String,
    /// The value in force when it was made; absent for the default of the CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_value: Option<String>,
    /// The new value; absent to go back to the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_value: Option<String>,
    /// The difference between the two, of a start-up script.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<FileDiff>,
    /// Why, in the coordinator's words: plain text.
    pub reason: String,
    /// The measurements it rests on, as they were then.
    pub evidence: Vec<Cited>,
    /// No measurement supports it: the coordinator says that a user asked for it.
    pub user_asked: bool,
    /// The administrator's largest limit, when the new value is above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above_limit: Option<String>,
    /// The new value of the open proposal whose place it took; `default` when that removed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces_value: Option<String>,
    /// The proposal whose place it took removed the value: `default` is then no value of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replaces_removal: bool,
    /// The memory of the next pods without it and with it: of an open one for `memory` or
    /// `memory_request`, once the cluster was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<PodMemoryChange>,
    /// Whom it reaches; nobody once it is not open.
    pub affects: ProposalAffects,
    /// The coordinator that made it.
    pub coordinator: String,
    /// How far it is.
    pub state: ProposalState,
    /// The user's note; of an outdated one, why it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
}

/// One setting of a project's workers as the client shows it (#2996 FR-031).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSettingRow {
    /// `memory`, `memory_request`, `cpu`, `model`, `effort`, `startup_script`, `instructions`,
    /// `env:<name>`, `skill:<name>`, `hook:<name>` or `mcp_server:<name>`.
    pub setting: String,
    /// The value that the next worker gets. `default`: the CLI's own; `none`: no script or no
    /// variable that a worker can get; `unknown`: the cluster cannot
    /// be read now; `unavailable`: this installation makes no pods for workers.
    pub value: String,
    /// Where it comes from; `cluster` when it was changed there. Absent when that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// How the project's value stands to the administrator's limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// Why the project's value is not in effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
    /// The administrator's limits, of a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed: Option<SizeRange>,
    /// How the script that is the value ran last, of the newest worker that has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<ScriptRun>,
}

impl From<SettingView> for WorkerSettingRow {
    fn from(view: SettingView) -> Self {
        Self {
            setting: view.setting,
            value: view.value,
            source: view.source,
            mark: view.mark,
            because: view.because,
            allowed: view.allowed,
            script: view.script,
        }
    }
}

/// A change of how a project's workers run, which a user confirmed or made by a revert (#2996
/// FR-031).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerChangeRow {
    /// Its id.
    pub id: String,
    /// `memory`, `memory_request`, `cpu`, `model`, `effort`, `startup_script`, `instructions`,
    /// `env:<name>`, `skill:<name>`, `hook:<name>` or `mcp_server:<name>`.
    pub setting: String,
    /// The project's value before it; absent when it had none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_value: Option<String>,
    /// The limit that `old_value` was confirmed above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_above_limit: Option<String>,
    /// The project's value after it; absent when it removed the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_value: Option<String>,
    /// The limit that `new_value` was confirmed above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_above_limit: Option<String>,
    /// The coordinator that proposed it; absent for a revert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinator: Option<String>,
    /// The change that this one took back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverts: Option<String>,
    /// The user who confirmed or reverted.
    pub by: String,
    /// Why, in the coordinator's words: plain text. Of a revert, what it took back.
    pub reason: String,
    /// Unix seconds.
    pub at: i64,
    /// Its value is still in force: `revert_worker_change` takes it.
    pub in_force: bool,
}

/// The most changes one `worker_settings` answer carries (contracts/client-api.md).
pub const WORKER_CHANGES_PAGE: usize = 50;

/// How the workers of a project run, and how that came about (#2996 FR-031).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSettingsView {
    /// The project's registry identity.
    pub project: String,
    /// What its next worker gets: memory, cpu, model, effort.
    pub settings: Vec<WorkerSettingRow>,
    /// The open proposals, the oldest first.
    pub proposals: Vec<WorkerProposal>,
    /// The changes, the newest first: at most [`WORKER_CHANGES_PAGE`].
    pub changes: Vec<WorkerChangeRow>,
    /// There are older ones: ask with the last one's id as `before`.
    pub more_changes: bool,
}

/// What came of a user's revert of a change (#2996 FR-032).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RevertOutcome {
    /// The value before the change is in the cluster: every next pod has it. It is a change itself.
    Reverted,
    /// The change is not what the cluster has any more: a later one, or an edit in the cluster, took
    /// its place. Nothing changed.
    NotInForce,
    /// The value could not be stored. Nothing changed.
    NotWritten {
        /// Why not.
        why: String,
    },
    /// Another change of the setting is being stored, or it is not known yet whether this one was.
    Settling,
}

/// That how a project's workers run is not what it was (#2996): a window that shows it asks for
/// `worker_settings` again. Keyed by `project`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSettingsMark {
    /// The project's registry identity.
    pub project: String,
    /// Another one for other values, limits or changes; it says nothing else.
    pub revision: String,
}

/// What came of a user's write of a state area file (#3160).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum StateFileWrite {
    /// Stored and committed.
    Written {
        /// The new version.
        version: String,
    },
    /// The file is not the version the text was made from: nothing was written.
    Conflict {
        /// The text there now; absent when the file is gone, too large or not text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        /// Its version; absent when the file is gone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
}

/// The longest implementation rules, in bytes (#3160).
pub const MAX_RULES_BYTES: usize = 16 * 1024;

/// A project's implementation rules (#3160): the user's binding text on how its tasks are done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImplementationRules {
    /// The project's registry identity.
    pub project: String,
    /// The text; empty for no rules.
    pub text: String,
    /// The version of `text`, which a change names.
    pub version: String,
    /// Who changed them last; absent while nobody did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<String>,
    /// When, in unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

/// The most rows one `list_children` answer carries (contracts/client-api.md).
pub const CHILDREN_PAGE: usize = 200;

/// A pull request of a child: its repository's label and number (#2778 M4, FR-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChildPr {
    /// The repository's label within the child's project.
    pub repository: String,
    /// The pull request number.
    pub number: u64,
}

/// A worker that would lose work (#2915, contracts/client-api.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLoss {
    /// The unit's id.
    pub unit: String,
    /// The project's registry identity.
    pub project: String,
    /// Its branch.
    pub branch: String,
    /// Its session is in a turn, which would be cut off.
    pub in_turn: bool,
    /// What is unsaved.
    pub unsaved: UnsavedWork,
    /// Names `unsaved`, for `discard_worker_pod`.
    pub digest: String,
}

/// How far a worker's pod is (#2915).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkerPodState {
    /// Its worker does not run yet.
    Starting,
    /// Its worker runs, or its unit is not over.
    Running,
    /// Its worker cannot be reached; its unit is not over, and nothing of it is deleted.
    Unreachable,
    /// Its unit is over; its last turn ends and its work is checked.
    Checking,
    /// Its unit is over and something in it is unsaved.
    Kept,
    /// It is being deleted.
    Releasing,
}

/// The pod of a worker as the client sees it (#2915 FR-027): never which daemon it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerPodView {
    /// How far it is.
    pub state: WorkerPodState,
    /// Which attempt of the start this is, from the second on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    /// Why it waits or what failed last, an i18n key (`worker.pod.*`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    /// More of `cause`, in the cluster's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause_detail: Option<String>,
    /// What is unsaved in a kept pod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsaved: Option<UnsavedWork>,
    /// `discard_worker_pod` may release it, for a user who may change a coordinator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_discard: bool,
    /// Its pod was given back, or comes back: its files are kept and take no place (#2968).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_pod: Option<WithoutPod>,
    /// What a worker that waits for room can go on at, and how far that got (#3079).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_size: Option<LastSizeView>,
}

/// Where a worker is with its last size (#3079).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LastSizeStage {
    /// It waits for room for a larger pod.
    Waits,
    /// A user chose its last size, and that pod is on its way.
    Starting,
    /// Its larger pod got a node before that.
    HadRoom,
}

/// The size of a worker's pod, as quantities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PodSize {
    /// The memory limit.
    pub memory: String,
    /// The memory request.
    pub memory_request: String,
    /// The processor limit.
    pub cpu: String,
    /// The processor request.
    pub cpu_request: String,
}

/// The last size of a worker that waits or waited for room (#3079).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LastSizeView {
    /// How far it is.
    pub stage: LastSizeStage,
    /// The last size; absent when it is not known, and then there is no choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<PodSize>,
    /// The size of the next pod, while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<PodSize>,
    /// The last choice was not stored; it waits and can be chosen for again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_stored: bool,
    /// It ran out of memory at `size`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out_of_memory: bool,
    /// The choice is offered, to who may change a coordinator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_choose: bool,
}

/// A worker whose files are kept without a pod (#2968 FR-012).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WithoutPod {
    /// Since when it has had none, Unix seconds.
    pub since: i64,
    /// When it last worked, where that is known, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active: Option<i64>,
    /// When `unsaved` was read, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<i64>,
    /// How far its come-back is; none while nobody asks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coming_back: Option<ComingBack>,
}

/// How far a worker that comes back is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComingBack {
    /// It waits for a free place, or for room in the cluster.
    WaitingForRoom,
    /// Its pod starts.
    Starting,
}

/// How the last start of a task ended without a worker (#2915 FR-010, FR-013).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartEnd {
    /// The cluster had no room, which is no failure.
    pub no_room: bool,
    /// Why, an i18n key (`worker.pod.*`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

/// A coordinator's child as the client sees it (#2778 M4, FR-020): keyed by `unit`; no daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChildRow {
    /// The unit's id.
    pub unit: String,
    /// The coordinator that started it.
    pub coordinator: String,
    /// The session the unit runs as, once started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The project's registry identity.
    pub project: String,
    /// The repositories' labels, in label order.
    pub workspace: Vec<String>,
    /// Its state (FR-025).
    pub state: ChildState,
    /// Unix seconds of its latest message, or 0.
    pub last_activity: i64,
    /// Its pull requests, one per repository where known.
    pub prs: Vec<ChildPr>,
    /// The unit may be closed (FR-076, M6); false before.
    pub ready_to_close: bool,
    /// The request id of its pending question, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    /// Its pod, when it has one of its own (#2915).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pod: Option<WorkerPodView>,
}

/// Where a task is on its project's board (#2814 FR-001): a phase, or how it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskPhase {
    /// Waits for the coordinator's `start_task`.
    Todo,
    /// Its worker plans.
    Plan,
    /// Its worker implements.
    Implement,
    /// The checks of its pull requests run.
    Ci,
    /// Green; waits for a review and its merge.
    ReviewShip,
    /// Merged; its worker says whether the task is complete (#3159).
    Handoff,
    /// Merged and handed off, or done without a pull request.
    Done,
    /// Its worker failed or stopped, or it was closed without its work being merged.
    Failed,
    /// Cancelled by the coordinator or the user before it started.
    Cancelled,
    /// Rejected in the review.
    Rejected,
}

/// Why a task is BLOCKED (#2814 FR-036).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskBlock {
    /// The cause.
    pub cause: crate::coordination::board::BlockCause,
    /// More on it, when there is more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The GitHub issue a task works on (#2814 FR-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskIssue {
    /// The repository's label.
    pub repository: String,
    /// The issue's number.
    pub number: u64,
    /// Its page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The recorded plan of a task (#2814 FR-021); its text is read with `get_task_plan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskPlanRow {
    /// When, Unix seconds.
    pub recorded_at: i64,
    /// Whether the latest plan is on the issue.
    pub posted: bool,
    /// The class of the last failed post (a reason of `PrRow.reason`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_error: Option<String>,
}

/// A coordinator's task as the client sees it (#2778 M5, FR-064; #2814): an item of its project's
/// board, keyed by `id`; no brief, no daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskRow {
    /// The task's id.
    pub id: String,
    /// The coordinator whose queue holds it.
    pub coordinator: String,
    /// Its title.
    pub title: String,
    /// The project's registry identity.
    pub project: String,
    /// Its phase, or how it ended.
    pub phase: TaskPhase,
    /// Since when, Unix seconds.
    pub phase_since: i64,
    /// Whether it is counted in its phase; false while it is paused for the task it comes after.
    pub holds_slot: bool,
    /// It gave its place up because its worker is dead, and holds none until that runs again (#2904).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slot_released: bool,
    /// Why it is BLOCKED; empty when it is not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<TaskBlock>,
    /// What it waits for; absent when nothing outside its worker holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<crate::coordination::board::WaitCause>,
    /// The issue it works on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<TaskIssue>,
    /// It skipped PLAN.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast_path: bool,
    /// It comes back to an earlier phase and waits for room there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returning: bool,
    /// How often its checks sent it back since the user last answered.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bounces: u32,
    /// Its worker is stopped until the item needs it again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parked: bool,
    /// Its recorded plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<TaskPlanRow>,
    /// The task it waits for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Its place in the queue, 0 first (a priority hint).
    pub position: u32,
    /// The unit its start created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Its worker's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What the project missed when its last start was refused (#2816); absent when it was not, and
    /// once it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_refusal: Option<crate::access::worker_access::AccessRefusal>,
    /// Why the flow of its project kept it from starting (#3060); it goes once the task starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_refusal: Option<Box<super::flow_refusal::FlowRefusal>>,
    /// The decision about it that holds, or the last one that was carried out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<TaskDecisionRow>,
    /// It waits in REVIEW/SHIP longer than its project allows (FR-046).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub review_overdue: bool,
    /// It was merged on GitHub past the approval its project requires (FR-047).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub merged_without_approval: bool,
    /// Its worker's pod, when it has one of its own (#2915).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pod: Option<Box<WorkerPodView>>,
    /// How its last start ended, while it waits in TODO after one without a worker (#2915).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_cause: Option<StartEnd>,
    /// It is on hold until a user resumes it (#2956).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<Box<TaskHold>>,
    /// It was resumed and waits for room since then, Unix seconds (#2956); `waiting` says for which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_since: Option<i64>,
    /// It runs before the tasks without this mark (#2956).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Box<TaskFirst>>,
    /// Whether its worker fixes failed checks and conflicts without being asked (#3072).
    #[serde(default)]
    pub auto_fix: TaskAutoFix,
    /// It waits for the user's go-ahead to fix failed checks or a conflict (#3072).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go_ahead: Option<Box<TaskGoAhead>>,
    /// The values in force for this task and their sources (#3247); absent once it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Box<TaskSettingsRow>>,
    /// What its worker last reported after the merge (#3159).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<Box<Handoff>>,
    /// It is done, and its worker gave no handoff report after the merge (#3159).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub handoff_missing: bool,
    /// How far the steps of its flow are (#3061); absent while it never started. `get_task_steps` has each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Box<TaskStepsRow>>,
    /// Its pull requests that were not accepted, as steps did not pass for them (#3061).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused_reports: Vec<RefusedReport>,
}

/// The steps of a task in one line (#3061).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskStepsRow {
    /// Whether its worker's daemon told them. The rest is empty when not.
    pub known: bool,
    /// Another one once a step changed; that of `get_task_steps`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The step in hand, or the one its flow stopped at; absent between two steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<crate::platform::client_api::task_steps::ShortStanding>,
    /// How many passed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub passed: u32,
    /// Of how many, those that are left out not counted.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total: u32,
}

/// The report of a pull request that was not accepted and stands (#3061 FR-016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RefusedReport {
    /// The label of its repository in the project.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// The commit it was refused for.
    pub commit: String,
    /// The steps that did not pass for it.
    pub missing: Vec<crate::platform::client_api::task_steps::MissingStep>,
}

/// What the worker says of the task's issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueAnswer {
    /// The worker closed it: the task is complete.
    Closed,
    /// It stays open, or closing it is only recommended: `remaining` says why.
    Open,
    /// The task has no issue.
    None,
}

/// The three answers of a handoff report, with what is left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    /// Whether all of its pull requests are merged.
    pub prs_merged: bool,
    /// Changes of the task's own scope that are still needed; they send it back to IMPLEMENT.
    #[serde(default)]
    pub changes_needed: Vec<String>,
    /// The issue: closed, open or none.
    pub issue: IssueAnswer,
    /// What else is left: follow-up issues, why the issue stays open.
    #[serde(default)]
    pub remaining: Vec<String>,
}

/// A failing check and its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PrCheck")]
pub struct CheckLink {
    /// Its name.
    pub name: String,
    /// Its page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Whether the worker of an item fixes failed checks and conflicts without being asked: the user's
/// override of its coordinator's value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoFix {
    /// As its coordinator says.
    #[default]
    Default,
    /// The worker fixes them.
    On,
    /// The user decides first.
    Off,
}

impl AutoFix {
    /// Its text in the store, on the wire and in the audit log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    /// The value of `text`; one that is no name reads as the default.
    pub fn parse(text: Option<&str>) -> Self {
        match text {
            Some("on") => Self::On,
            Some("off") => Self::Off,
            _ => Self::Default,
        }
    }

    /// The task's own value; `None` for [`Self::Default`]. What holds is
    /// [`resolve`](crate::coordination::settings::resolve)'s.
    pub fn own(self) -> Option<bool> {
        match self {
            Self::Default => None,
            Self::On => Some(true),
            Self::Off => Some(false),
        }
    }
}

impl From<bool> for AutoFix {
    fn from(on: bool) -> Self {
        if on {
            Self::On
        } else {
            Self::Off
        }
    }
}

/// See [`TaskRow::go_ahead`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskGoAhead {
    /// Since when, Unix seconds.
    pub since: i64,
    /// Who picked **Leave it**; none while the question is open or not asked yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_by: Option<String>,
}

/// See [`TaskRow::auto_fix`]; the default is that of a task and a coordinator nobody set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskAutoFix {
    /// What the task itself says.
    pub value: AutoFix,
    /// What holds for it: its own value, or the one of its coordinator.
    pub in_force: bool,
}

impl Default for TaskAutoFix {
    fn default() -> Self {
        Self {
            value: AutoFix::Default,
            in_force: fixes_itself(),
        }
    }
}

/// The mark of a [`TaskRow`] that runs first (#2956 FR-025).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskFirst {
    /// Its order among the first tasks, 1 goes first.
    pub place: u32,
    /// Since when, Unix seconds.
    pub since: i64,
    /// Who gave it.
    pub by: OrderedBy,
    /// Why it does not go on, or start, yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lacks: Option<FirstLacks>,
}

/// What a task that runs first waits for (#2956 FR-018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "cause", rename_all = "snake_case")]
pub enum FirstLacks {
    /// Room, which is kept for it as it gets free.
    Room {
        /// The kinds of room without a free place.
        full: Vec<FullRoom>,
        /// The tasks that have it.
        takers: Vec<Taker>,
    },
    /// The task it comes after.
    Dependency {
        /// That one is on hold.
        on_hold: bool,
    },
    /// It is BLOCKED.
    Blocked,
    /// Its coordinator does not run.
    CoordinatorStopped,
    /// Its last start failed; started by hand or marked again it is tried again.
    StartFailed,
    /// The cluster had no space for its worker's pod.
    NoSpace {
        /// When it is tried again, Unix seconds.
        next_try: i64,
    },
    /// A coordinator that waits gets the next pod.
    CoordinatorFirst,
    /// Its worker's machine does not answer.
    Unreachable,
}

/// A kind of room (#2956).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomKind {
    /// The places of a phase of a project.
    Phase {
        /// The project's identity.
        project: String,
        /// The phase.
        phase: crate::coordination::board::Phase,
    },
    /// The places in PLAN and IMPLEMENT over all projects.
    AllProjects,
    /// The sessions of a machine.
    Machine,
    /// The places for pods of workers.
    Pods,
}

/// A kind of room without a free place (#2956 FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FullRoom {
    /// The kind.
    pub room: RoomKind,
    /// The places that are taken.
    pub count: u32,
    /// The most there may be, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// How many places have to be given back.
    pub short: u32,
    /// What has places and is no task on the board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<crate::coordination::board::Outside>,
}

/// A task with a place of a full kind of room (#2956 FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Taker {
    /// Its id.
    pub task: String,
    /// Its title.
    pub title: String,
    /// Its project's identity.
    pub project: String,
    /// Its coordinator's id.
    pub coordinator: String,
    /// Its phase.
    pub phase: TaskPhase,
    /// Its worker's session runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub busy: bool,
    /// It is marked first itself: a hold takes the mark away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
    /// It goes on only when a person does something: answers, decides, repairs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_person: bool,
    /// The kinds, as indices into `full`, that a hold of it gives a place of.
    pub frees: Vec<u32>,
    /// Whether it can be put on hold for the chosen task, which may come after it.
    pub pickable: bool,
}

/// The room a task lacks to run first (#2956 FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FirstRoom {
    /// The chosen task.
    pub task: String,
    /// The kinds without a free place; empty when there is room.
    pub full: Vec<FullRoom>,
    /// Every task with a place of one of them.
    pub takers: Vec<Taker>,
    /// The task it comes after, while it waits for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<TaskName>,
}

/// A task as another one names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskName {
    /// Its id.
    pub task: String,
    /// Its title.
    pub title: String,
    /// It is on hold.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_hold: bool,
}

/// The hold of a [`TaskRow`] (#2956 FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskHold {
    /// Since when, Unix seconds.
    pub since: i64,
    /// Who gave it.
    pub by: OrderedBy,
    /// The task that was run first with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_task: Option<String>,
    /// Its worker could not be stopped yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
}

/// Who put a task on hold, or made it run first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OrderedBy {
    /// A user.
    User {
        /// The name shown.
        name: String,
    },
    /// The task's coordinator, on the user's word.
    Coordinator,
}

/// What a user decides about an item in REVIEW/SHIP (#2814 FR-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskDecision {
    /// Merge it at these commits.
    Approve,
    /// Back to its worker with the note.
    RequestChanges,
    /// Close its pull requests and end it.
    RejectClose,
    /// Close its pull requests and start it over.
    RejectTodo,
}

/// A pull request at the commit the user saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DecidedHead {
    /// The repository's label within the project.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// The whole commit.
    pub head: String,
}

/// The decision of a [`TaskRow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDecisionRow {
    /// What was decided; `auto` is the runtime's own, in a project without approval.
    pub kind: crate::coordination::board::DecisionKind,
    /// The user's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When, Unix seconds.
    pub at: i64,
    /// A merge request is under way.
    pub merging: bool,
    /// Why it could not be carried out yet, in GitHub's words or as a reason code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Whether an open has no number.
#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference.
fn no_stream(stream: &u64) -> bool {
    *stream == 0
}

/// Whether `n` is left out of a row.
#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference.
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A failing check of a pull request (#2814).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailingCheck {
    /// Its name.
    pub name: String,
    /// Its page, when GitHub gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The limits of the phases of a project (#2814 FR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardLimits {
    /// PLAN.
    pub plan: u32,
    /// IMPLEMENT.
    pub implement: u32,
    /// CI.
    pub ci: u32,
    /// REVIEW/SHIP.
    pub review_ship: u32,
}

/// The rules of a project's board (#2814 FR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardRules {
    /// Failed checks before the user is asked.
    pub max_ci_bounces: u32,
    /// Places above the limit of IMPLEMENT for items that come back.
    pub return_overflow: u32,
    /// Hours in REVIEW/SHIP before the user is reminded.
    pub review_reminder_hours: u32,
    /// The issue label that skips PLAN.
    pub fast_path_label: String,
    /// Whether a pull request without checks counts as green.
    pub no_checks_green: bool,
    /// Whether the daemon starts the next queued task by itself when the board has room (#2910).
    pub auto_start: bool,
    /// Items of the project waiting in PLAN for IMPLEMENT before auto-start stops.
    pub max_waiting_in_plan: u32,
}

/// The board of a registry project (#2814 FR-012, FR-054): what holds in it now. Keyed by
/// `project`. The items are the `Task` rows; nothing here counts them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectBoard {
    /// The project's registry identity.
    pub project: String,
    /// The limits.
    pub limits: BoardLimits,
    /// The rules.
    pub rules: BoardRules,
    /// What the project sets itself; a missing value is the install's default.
    pub own: crate::coordination::kanban::KanbanOverride,
    /// The most items in PLAN and IMPLEMENT over all projects.
    pub global_cap: u32,
    /// Whether a merge needs the owner's approval (FR-049). The project's own value: a
    /// coordinator or a task may say otherwise.
    pub require_approval: bool,
    /// The coordinators whose own value goes before the project's (#3247, FR-020).
    #[serde(default, skip_serializing_if = "OverriddenBy::is_empty")]
    pub overridden_by: OverriddenBy,
}

/// A monitored pull request as the client sees it (#2778 M6, FR-071, FR-079): keyed by `key`
/// (`<project>/<repository>#<number>`); no token, no daemon. Read only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrRow {
    /// `<project>/<repository>#<number>`.
    pub key: String,
    /// The coordinator that watches it.
    pub coordinator: String,
    /// The project's registry identity.
    pub project: String,
    /// The repository's label within the project.
    pub repository: String,
    /// The pull request number.
    pub number: u64,
    /// Open, merged or closed.
    pub state: crate::coordination::pr_monitor::PrState,
    /// The CI of its head.
    pub ci: crate::coordination::pr_monitor::Ci,
    /// Why `ci` is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_reason: Option<crate::coordination::pr_monitor::CiReason>,
    /// The failing checks' names when `ci` is failing.
    #[serde(default)]
    pub failing_checks: Vec<String>,
    /// The same checks with their pages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<FailingCheck>,
    /// The review decision.
    pub review: crate::coordination::pr_monitor::Review,
    /// The head commit, short.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The whole head commit: the one a decision names (#2814 FR-042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_full: Option<String>,
    /// The PR's GitHub page, once read (FR-079).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The units it is linked to.
    #[serde(default)]
    pub units: Vec<String>,
    /// The monitor ended (merged, closed, or its units done, FR-075).
    #[serde(default)]
    pub ended: bool,
}

/// A coordinator's runtime as a client sees it (#2460, contracts/coordinator-api.md): no daemon
/// and no instance, so no answer names where the coordinator runs (SC-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorRuntimeView {
    /// The coordinator's id.
    pub coordinator: String,
    /// Its name.
    pub name: String,
    /// `dedicated` (a pod of its own) or `none`.
    pub placement: String,
    /// `not_started`, `starting`, `running`, `recovering`, `failed`, `removing` or `removed`.
    pub state: String,
    /// The last failure's cause, an i18n key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    /// The cause in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause_detail: Option<String>,
    /// Failed attempts in the current series.
    pub attempts: u32,
    /// Its session, once started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The first prompt of its last started session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub briefing: Option<String>,
    /// The stored backup of its state area (#2460 M4, FR-023), absent when there is none. Never
    /// the bundle's bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<CoordinatorBackupView>,
}

/// A coordinator's area backup as a client sees it (#2460 M4, contracts/coordinator-api.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorBackupView {
    /// The `state` commit the backup holds.
    pub head: String,
    /// The stored bundle's size in bytes.
    pub size: u64,
    /// When the stored bundle arrived, unix seconds.
    pub received_at: i64,
    /// Why the backup is out of date, an i18n key: `coordinator.backup.over_cap`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

/// One of the orchestrator's GitHub tokens as a client sees it (#2126, contracts/client-api.md):
/// never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubTokenRow {
    /// Its stable id.
    pub id: String,
    /// Its unique name.
    pub name: String,
    /// The repository owner it is declared for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Its value is stored (false: the row lost its file and is never handed over).
    pub saved: bool,
    /// The identities of the projects mapped to it.
    pub mapped_projects: Vec<String>,
}

/// A task its daemon's restart interrupted (#2126 M9, FR-023): ids and names, never a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InterruptedTask {
    /// The daemon that held it.
    pub daemon: String,
    /// The task's id.
    pub task: String,
    /// The project's id.
    pub project: String,
    /// The location's directory, empty for the project's own checkout.
    pub dir: String,
}

/// One project of the orchestrator's registry as a client sees it (#2126 M4, FR-023).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RegistryProject {
    /// Its identity, the registry's key.
    pub identity: String,
    /// Its display name.
    pub name: String,
    /// The repository URL to clone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    /// The default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// The git author for its commits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_identity: Option<crate::workspaces::project_registry::GitIdentity>,
    /// The id of the token it is mapped to (FR-005).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// The names of the daemon variables its sessions and setup scripts also get (#2175, FR-044).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_allowlist: Vec<String>,
    /// Its Jira settings (#2126 M8, FR-026), once migration step 2 or an edit stored them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<crate::workspaces::project_registry::ProjectJira>,
    /// Its default prompt (#2277, FR-016): the text a new session there starts from, in place of
    /// the daemon-wide one; absent when none is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_prompt: Option<String>,
    /// The longest default prompt it may hold, in characters (FR-018), so the page shows the limit.
    #[serde(default)]
    pub default_prompt_max: u32,
    /// Its issue tracker (#2341); absent: not set yet, the serving daemon's switches apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker: Option<crate::workspaces::project_registry::ProjectTracker>,
    /// A Jira API token is saved for it (#2341, FR-006); never the value.
    #[serde(default)]
    pub jira_token_saved: bool,
    /// The daemons that may run it and did not announce `issue-tracker/1` (#2341): they cannot
    /// follow its `tracker` and keep their own switches. Empty while no tracker is set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracker_lagging: Vec<String>,
    /// Which token it would use (FR-006): `mapped`, `by_owner`, `ambiguous` or `none`.
    pub token_choice: String,
    /// The daemons that may run it, in daemon order.
    pub placements: Vec<crate::workspaces::project_registry::Placement>,
    /// Its repositories in the order they were added; exactly one is the harness (#2778,
    /// FR-080). Empty from an orchestrator that predates it.
    #[serde(default)]
    pub repositories: Vec<RepositoryView>,
}

/// A change to one registry project (#2126 M4): an absent field is kept; `null` clears `token`
/// and `git_identity`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectPatch {
    /// The token id to map it to; `null` clears the mapping.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub token: Option<Option<String>>,
    /// The repository URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    /// The default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// The git author; `null` clears it.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub git_identity: Option<Option<crate::workspaces::project_registry::GitIdentity>>,
    /// Every placement, replacing the old ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placements: Option<Vec<crate::workspaces::project_registry::Placement>>,
    /// The project's own limits and rules of its board, replacing the old ones whole (#2814,
    /// FR-012); `{}` returns to the defaults. A value out of its range is refused
    /// `invalid_kanban` naming the field, and nothing is saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kanban: Option<crate::coordination::kanban::KanbanOverride>,
    /// Whether an item of the project is merged only after the owner approved it (#2814 FR-049).
    /// Owner only: from anybody else the whole patch is refused `forbidden`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_approval: Option<bool>,
    /// The environment allowlist, replacing the old one; a reserved or malformed name is refused
    /// `env_reserved` or `env_name_invalid` and nothing is saved (#2175, FR-045).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_allowlist: Option<Vec<String>>,
    /// The Jira settings, replacing the old ones (#2126 M8, FR-026). Once stored, every placement
    /// daemon applies them on its next order, so `{}` (both parts unset) makes each remove its own
    /// Jira settings for the project; leave the field out to keep what is stored (review A F1, F6).
    /// A part the daemon would refuse is refused `refused` and nothing is saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<crate::workspaces::project_registry::ProjectJira>,
    /// The default prompt (#2277, FR-016); `null` or an empty text clears it. A text that does
    /// not parse as a prompt template, or is over `default_prompt_max`, is refused `refused` with
    /// the reason `unknown_placeholder`, `unbalanced_brace` or `too_long` and nothing is saved.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub default_prompt: Option<Option<String>>,
    /// The issue tracker, replacing the old one whole, in the same write as `jira` (#2341). Stored
    /// with `origin` `user` and no notice whatever is sent; refused `refused` with the reason
    /// `invalid_input` and the message naming `missing_jira_field:<field>`, `bad_repository` or
    /// `other_host`, and nothing is saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker: Option<crate::workspaces::project_registry::ProjectTracker>,
}

/// A field that is present, `null` included: `Some(value)`; serde's `default` gives `None` when
/// it is absent.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Everything the client shows, in the orchestrator's stable order (FR-012).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Snapshot {
    /// The feed's epoch.
    pub epoch: u64,
    /// The last change this snapshot includes.
    pub seq: u64,
    /// Daemons.
    pub daemons: Vec<Daemon>,
    /// Projects.
    pub projects: Vec<Project>,
    /// Locations (the project root and its worktrees).
    pub locations: Vec<Location>,
    /// Sessions.
    pub sessions: Vec<Session>,
    /// Provisioned daemons (#1957).
    #[serde(default)]
    pub provisioned: Vec<ProvisionedSummary>,
    /// Coordinators but `implicit` and the removed ones, by name (#2778, FR-001); never a daemon.
    #[serde(default)]
    pub coordinators: Vec<CoordinatorView>,
    /// Each registry project's repositories, by identity (#2778, SC-014).
    #[serde(default)]
    pub project_repositories: Vec<ProjectRepositories>,
    /// The coordinators' questions, oldest first (#2778 M3, FR-032).
    #[serde(default)]
    pub questions: Vec<QuestionRow>,
    /// The coordinators' children (#2778 M4, FR-020).
    #[serde(default)]
    pub children: Vec<ChildRow>,
    /// The coordinators' queued tasks, each queue in position order (#2778 M5, FR-064).
    #[serde(default)]
    pub tasks: Vec<TaskRow>,
    /// The coordinators' PR monitors (#2778 M6, FR-071).
    #[serde(default)]
    pub prs: Vec<PrRow>,
    /// The boards of the registry's projects (#2814).
    #[serde(default)]
    pub project_boards: Vec<ProjectBoard>,
    /// The projects whose workers' settings were changed or looked at (#2996).
    #[serde(default)]
    pub worker_settings: Vec<WorkerSettingsMark>,
    /// The default models of Settings (#2992, FR-012, FR-013); absent until they were read once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_models: Option<DefaultModelsWire>,
}

/// Whose default model a `set_default_model` changes (#2992, FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DefaultModelRole {
    /// The coordinators' own sessions'.
    Coordinator,
    /// The sessions' that a coordinator starts.
    Worker,
}

impl DefaultModelRole {
    /// Its name on the wire, in the store and in the audit log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator",
            Self::Worker => "worker",
        }
    }
}

/// The two default models of Settings (#2992): a model's name, or `null` for "Default".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DefaultModelsWire {
    /// The coordinators'.
    pub coordinator: Option<String>,
    /// The workers'.
    pub worker: Option<String>,
}

/// One provisioner kind and whether this orchestrator offers it (#1957).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProvisionerKind {
    /// The kind.
    pub kind: ProvisionKind,
    /// Whether it can be used here.
    pub offered: bool,
    /// Why not, when it is not offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One step of a start attempt as the detail view shows it (#1957).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartStepRow {
    /// The step.
    pub step: Step,
    /// Whether it finished.
    pub done: bool,
    /// How long it took or has taken, milliseconds.
    pub elapsed_ms: u64,
}

/// A provisioned daemon as the client lists it: no settings detail, no secret, no path (#1957).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProvisionedSummary {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: ProvisionKind,
    /// `running` or `stopped`: what the owner last asked.
    pub desired: String,
    /// The state's name, as `ProvisionState` serializes it.
    pub state: String,
    /// The step a start is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
    /// The last failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<FailureRecord>,
    /// The version a mismatched daemon reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daemon_version: Option<String>,
    /// The versions this orchestrator supports, when a mismatch is shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supported_versions: Vec<String>,
    /// The coordinator whose dedicated daemon this is (#2460, FR-015): its state and cause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinator: Option<ProvisionedCoordinator>,
    /// For whom of `coordinator` it was made (#2915): `coordinator` for itself, `worker` for one of
    /// its workers. Absent for a daemon that an owner added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<ProvisionedRole>,
    /// This user's daemon can never link again (#3074): its access was revoked or its volume is gone,
    /// so it does not count as one that exists. Left out when `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

/// For whom a daemon was made (#2915).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProvisionedRole {
    /// For a coordinator.
    Coordinator,
    /// For one worker of a coordinator.
    Worker,
}

/// The coordinator a provisioned daemon belongs to, as its row shows it (#2460, FR-015).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProvisionedCoordinator {
    /// The coordinator's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its runtime state (`starting`, `running`, `failed`, ...).
    pub state: String,
    /// The last failure's cause, an i18n key (`coordinator.pod.*`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

/// A daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Daemon {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its link's state.
    pub status: DaemonStatus,
}

/// A daemon with what the registry holds of it (#2061 M5g3a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DaemonDetail {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its link's state.
    pub status: DaemonStatus,
    /// The runtime it registered with. Kubernetes is the only runtime (#2492): `kubernetes`, though
    /// a daemon still running a build from before #2492 reports the kind it started as.
    pub kind: String,
    /// The protocol version it announced.
    pub protocol_version: u32,
    /// Unix seconds of its last answer; 0 when it never answered.
    pub last_seen: u64,
    /// What it says it can do, sorted.
    pub capabilities: Vec<String>,
    /// The names of the variables it no longer passes on to sessions, from its one-time upgrade
    /// notice (#2175, FR-046): names only; absent when it sent none or none is pending.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_notice: Vec<String>,
    /// Its last reported memory state (#2383, FR-012); absent when it reported none or has no
    /// memory figures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<crate::platform::memory::MemorySnapshot>,
    /// Its Claude sign-in state (#1952, FR-005); absent when it never reported, which a client
    /// shows as unknown, never as signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_state: Option<crate::sessions::claude_state::ClaudeStateReport>,
    /// Its certificate, when it enrolled with one (#1729 FR-022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert: Option<DaemonCert>,
}

/// A user's role as the owner operations name it (#1733).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    /// Manages users and the orchestrator's settings.
    Owner,
    /// Drives sessions.
    Operator,
    /// Reads.
    Viewer,
}

/// The user a socket signed in as, in its `auth_ok` (#1736).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignedInUser {
    /// The user's id.
    pub id: String,
    /// The user's display name.
    pub name: String,
    /// The user's role at sign-in.
    pub role: UserRole,
}

/// An active user as the owner's users screen lists them (#1953, FR-001). Never a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UserRow {
    /// The user's id.
    pub id: String,
    /// The name shown in lists.
    pub name: String,
    /// What the user may do.
    pub role: UserRole,
    /// Unix seconds.
    pub created_at: u64,
    /// The sign-in identities linked to the user.
    pub identities: Vec<IdentityRow>,
}

/// One linked sign-in identity (#1953, FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IdentityRow {
    /// `github` or `google`.
    pub provider: String,
    /// The email the provider reported, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Whether the provider verified that email.
    pub verified: bool,
    /// The provider's id for the person: set only on the asking user's own identities, where
    /// unlinking one needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

/// A created invite: the token appears here and nowhere else (#1733, FR-012). Its `Debug` hides
/// the secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreatedInvite {
    /// The secret the invited person presents at sign-in.
    pub token: String,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
}

impl std::fmt::Debug for CreatedInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedInvite")
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A created enrollment token and what a daemon needs to use it (#1729, contracts/client-api.md).
/// Its `Debug` hides the secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreatedEnrollmentToken {
    /// The public id.
    pub token_id: String,
    /// The secret, `mce_...`: this reply is the only place it appears.
    pub token: String,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
    /// The orchestrator's public base URL; empty when it has none.
    pub url: String,
    /// The full enrollment URL a daemon posts to.
    pub enroll_url: String,
    /// SHA-256 of the CA certificate, lower-case hex: the pin a daemon checks.
    pub ca_sha256: String,
    /// The `micold-daemon enroll` command for this token.
    pub command: String,
    /// The TOML keys for the same enrollment.
    pub config_line: String,
}

impl std::fmt::Debug for CreatedEnrollmentToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedEnrollmentToken")
            .field("token_id", &self.token_id)
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// An enrollment token as the list shows it: no secret, not even a hash (#1729 FR-019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnrollmentTokenRow {
    /// The public id.
    pub token_id: String,
    /// `pending`, `redeemed`, `revoked` or `expired`.
    pub state: String,
    /// Who created it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
    /// The note, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The daemon that redeemed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_by_daemon: Option<String>,
}

/// An enrolled daemon's certificate as the Daemons list shows it (#1729 FR-022).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DaemonCert {
    /// `valid`, `expired` or `revoked`.
    pub state: String,
    /// Unix seconds its newest certificate expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
}

/// A daemon's link state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DaemonStatus {
    /// Linked.
    Online,
    /// Not linked.
    Offline,
    /// Linked, on another protocol version.
    NeedsUpdate,
}

/// A project on a daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    /// Its id, unique across daemons.
    pub id: String,
    /// The daemon holding it.
    pub daemon_id: String,
    /// Its display name.
    pub name: String,
    /// Its clone by URL while not ready; absent once ready or for a project added by path (#2081).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone: Option<CloneState>,
    /// Its identity on the daemon (`ProjectIdentity`), the key of the orchestrator's registry
    /// (#2277, FR-007); empty from an orchestrator that predates it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub identity: String,
    /// The coordinator whose state area this project is (#2778 D18, #2460 FR-018): its own
    /// session reaches the client, which never shows the project in its project tree or Settings.
    /// Absent for a user project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinator: Option<String>,
}

/// A project's clone that is not ready yet (#2081, contracts/add-project-url-ws.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CloneState {
    /// The clone is running.
    Cloning {
        /// The repository, `owner/repo`.
        repo: String,
    },
    /// The clone failed; re-adding `https://github.com/<repo>` retries it.
    Failed {
        /// The repository, `owner/repo`.
        repo: String,
        /// Why, as a class the client translates.
        reason: CloneReason,
    },
}

/// Why a clone failed (#2081, FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloneReason {
    /// The repository does not exist or the daemon's `gh` login cannot see it.
    NotFoundOrNoAccess,
    /// GitHub could not be reached.
    Unreachable,
    /// The daemon's volume is full.
    DiskFull,
    /// The daemon stopped while cloning.
    Interrupted,
    /// Anything else.
    Other,
}

impl From<&crate::platform::protocol::messages::CloneStateWire> for CloneState {
    fn from(wire: &crate::platform::protocol::messages::CloneStateWire) -> Self {
        use crate::platform::protocol::messages::{CloneReasonWire as W, CloneStateWire as S};
        match wire {
            S::Cloning { repo } => Self::Cloning { repo: repo.clone() },
            S::Failed { repo, reason } => Self::Failed {
                repo: repo.clone(),
                reason: match reason {
                    W::NotFoundOrNoAccess => CloneReason::NotFoundOrNoAccess,
                    W::Unreachable => CloneReason::Unreachable,
                    W::DiskFull => CloneReason::DiskFull,
                    W::Interrupted => CloneReason::Interrupted,
                    W::Other => CloneReason::Other,
                },
            },
        }
    }
}

/// Refusal reasons of `add_project` by URL and of work in a project not ready (#2081).
pub mod clone_refusal {
    /// The URL is not a GitHub repository URL.
    pub const INVALID_URL: &str = "invalid_url";
    /// The daemon keeps no clones: `storage.clone_root` is not set.
    pub const NO_CLONE_ROOT: &str = "no_clone_root";
    /// The project's clone is running or failed.
    pub const NOT_READY: &str = "not_ready";
    /// Neither or both of `path` and `url`.
    pub const BAD_REQUEST: &str = "bad_request";
}

/// A place sessions run in: the project root or a worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Location {
    /// Its id, unique across daemons.
    pub id: String,
    /// Its project.
    pub project_id: String,
    /// Its display name.
    pub name: String,
    /// Its branch, empty when unknown.
    pub branch: String,
    /// Whether this is the project root.
    pub is_default: bool,
    /// The worktree's state on disk; absent when clean (#2061 M4a, FR-021).
    #[serde(default, skip_serializing_if = "LocationStatus::is_clean")]
    pub status: LocationStatus,
    /// The location of the worktree this one was created from, while that worktree exists and is
    /// listed in the same project (#2174, FR-022); absent otherwise, and on the project root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

/// A worktree's state on disk (#2061 M4a).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocationStatus {
    /// Present and healthy.
    #[default]
    Clean,
    /// Its directory is gone.
    Missing,
    /// Locked by git.
    Locked,
    /// git would prune it.
    Prunable,
}

impl LocationStatus {
    /// Whether it is [`LocationStatus::Clean`].
    pub fn is_clean(&self) -> bool {
        *self == Self::Clean
    }
}

/// A session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Session {
    /// Its id.
    pub id: String,
    /// Its location.
    pub location_id: String,
    /// Its label.
    pub name: String,
    /// The name the user gave it, shown instead of `name` (#2061, FR-013).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// How its process ended, once it has (#2061, FR-007).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_status: Option<i32>,
    /// Structured or terminal.
    pub kind: SessionKind,
    /// The reasoning effort level chosen for it; absent for the agent's default (#2061 M3c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The model chosen for it: absent for the CLI's default, else the model name. Older rows
    /// without it read as the default (#2344, FR-006).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The AI CLI a structured session runs, by the id `list_providers` uses (`claude_code`);
    /// absent for a terminal session and for rows without it (#1737 M2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The permission mode of a structured session (#2206); absent for a terminal session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<ClientPermissionMode>,
    /// The CLI fell back from Auto to Default when the session launched (#2206, FR-009); absent
    /// when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_unavailable: bool,
    /// The previous run ended in an OOM kill and the user has not dismissed the marker (#2383,
    /// FR-011); absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost_to_oom: bool,
    /// Queued after a daemon restart until memory allows it to start (#2383, FR-010); absent
    /// when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting_for_memory: bool,
    /// What it is doing.
    pub state: SessionState,
    /// False while its daemon is offline (FR-014a).
    pub reachable: bool,
    /// Whether it asked for the user while no window had it in view and has not been seen since
    /// (#2061 M3d, FR-030).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attention: bool,
    /// The subagent runs it started (#2061 M3d).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<AgentRow>,
    /// The names of the allowlisted daemon variables it received (#2175, FR-047): names only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_received: Vec<String>,
    /// Why its last start left out some or all of its MCP servers (#2630, FR-010): names and
    /// files only, never a credential value; absent after a fully bound start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding_notice: Option<ClientBindingNotice>,
    /// The model its CLI last reported (#2811); absent before it has. `model` stays the choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_model: Option<String>,
    /// Why its last start failed, in the daemon's words, while `state` is `error`: the AI CLI not
    /// installed, its folder gone, the spawn refused. Without it a failed start showed only
    /// "Error" (#2205).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_failure: Option<String>,
    /// What runs behind a quiet `state`. For the orchestrator's own rules: never on the wire.
    #[serde(skip)]
    #[schemars(skip)]
    pub process: ProcessState,
    /// Unix seconds when a restart cut off its turn, until the next turn (#2995 FR-037). For the
    /// orchestrator's own rules: never on the wire.
    #[serde(skip)]
    #[schemars(skip)]
    pub interrupted_at: Option<i64>,
    /// Whether it stands at a permission prompt or a question for the user (#2995 FR-037). For the
    /// orchestrator's own rules: never on the wire.
    #[serde(skip)]
    #[schemars(skip)]
    pub paused_on_user: bool,
}

/// Whether a session's process runs: a session that starts, or that nothing runs yet, reads as
/// `idle` for the client (#2814 FR-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessState {
    /// It runs, or `state` says that it ended.
    #[default]
    Up,
    /// It starts, or starts again after it died.
    Starting,
    /// None, until somebody resumes the session.
    Down,
}

/// One subagent run of a session (#2061 M3d).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentRow {
    /// The provider's id for the run.
    pub id: String,
    /// The kind of agent (for example `Explore`), when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    /// Whether the run is still going.
    pub running: bool,
}

/// A picture sent with a prompt (#2061 M3d): its file name and its bytes as base64. Its format is
/// read from the bytes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptImage {
    /// The file name, no directory.
    pub name: String,
    /// The bytes, standard base64.
    pub data: String,
}

impl std::fmt::Debug for PromptImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptImage")
            .field("name", &self.name)
            .field("data_len", &self.data.len())
            .finish()
    }
}

/// What a finished turn used (#2061 M3d), as far as the agent reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TurnUsage {
    /// Input tokens, cache reads and writes included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    /// Output tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// The session's cost so far, in US dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

impl Eq for TurnUsage {}

/// Why a session's last start left out some or all of its MCP servers (#2630, FR-010): the
/// wire's [`BindingNotice`] as the client API names it, tagged by `kind`. Names and files only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClientBindingNotice {
    Disabled,
    Unsupported { reason: String },
    NameTaken { file: String },
    ServerUnavailable,
    WriteFailed { error: String },
    UnboundAtStart,
    RelayUnavailable { upstreams: Vec<String> },
}

impl From<&BindingNotice> for ClientBindingNotice {
    fn from(notice: &BindingNotice) -> Self {
        match notice {
            BindingNotice::Disabled => Self::Disabled,
            BindingNotice::Unsupported { reason } => Self::Unsupported {
                reason: reason.clone(),
            },
            BindingNotice::NameTaken { file } => Self::NameTaken { file: file.clone() },
            BindingNotice::ServerUnavailable => Self::ServerUnavailable,
            BindingNotice::WriteFailed { error } => Self::WriteFailed {
                error: error.clone(),
            },
            BindingNotice::UnboundAtStart => Self::UnboundAtStart,
            BindingNotice::RelayUnavailable { upstreams } => Self::RelayUnavailable {
                upstreams: upstreams.clone(),
            },
        }
    }
}

/// How a structured session asks before Claude uses a tool (#2206): the wire's
/// [`PermissionMode`](crate::sessions::session::PermissionMode) as the client API names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClientPermissionMode {
    /// The CLI's classifier approves routine requests and hands the rest to the user.
    Auto,
    /// Ask as the user's rules say.
    Default,
    /// Change files without asking.
    AcceptEdits,
    /// Investigate and propose only, until the user approves a plan.
    Plan,
    /// Never ask.
    Bypass,
}

impl From<ClientPermissionMode> for crate::sessions::session::PermissionMode {
    fn from(mode: ClientPermissionMode) -> Self {
        match mode {
            ClientPermissionMode::Auto => Self::Auto,
            ClientPermissionMode::Default => Self::Default,
            ClientPermissionMode::AcceptEdits => Self::AcceptEdits,
            ClientPermissionMode::Plan => Self::Plan,
            ClientPermissionMode::Bypass => Self::Bypass,
        }
    }
}

impl From<crate::sessions::session::PermissionMode> for ClientPermissionMode {
    fn from(mode: crate::sessions::session::PermissionMode) -> Self {
        use crate::sessions::session::PermissionMode;
        match mode {
            PermissionMode::Auto => Self::Auto,
            PermissionMode::Default => Self::Default,
            PermissionMode::AcceptEdits => Self::AcceptEdits,
            PermissionMode::Plan => Self::Plan,
            PermissionMode::Bypass => Self::Bypass,
        }
    }
}

/// How a session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    /// Over pipes; its content can be read.
    Structured,
    /// In a pseudo-terminal; its output is offered by `open_terminal` (#2061).
    Terminal,
}

/// What a session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Running a turn.
    Working,
    /// Waiting for the user.
    Waiting,
    /// Running, quiet.
    Idle,
    /// Failed.
    Error,
    /// Not running.
    Stopped,
}

/// One change of the feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Change {
    /// Strictly increasing within an epoch (FR-003).
    pub seq: u64,
    /// What changed.
    #[serde(flatten)]
    pub kind: ChangeKind,
}

/// What a [`Change`] does. A change never moves an existing row (the #1735 reducer, `order.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
// Most changes are upserts, so boxing the row would add an allocation per change and save nothing
// (#2344: the row's `model` field took it past clippy's threshold).
#[allow(clippy::large_enum_variant)]
pub enum ChangeKind {
    /// A session's state changed, nothing else.
    SessionState {
        /// The session.
        session_id: String,
        /// Its new state.
        state: SessionState,
    },
    /// A daemon's status changed, nothing else.
    DaemonStatus {
        /// The daemon.
        daemon_id: String,
        /// Its new status.
        status: DaemonStatus,
    },
    /// A row is new (placed after `after_key`, or last when absent) or replaced in place.
    Upsert {
        /// The row.
        entity: Box<Entity>,
        /// The id of the row it follows in its list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_key: Option<String>,
    },
    /// The default models of Settings changed (#2992, FR-012); replaces the pair.
    DefaultModels {
        /// The pair as stored.
        default_models: DefaultModelsWire,
    },
    /// A row is gone.
    Remove {
        /// Which.
        entity: EntityRef,
    },
    /// Token use was stored for a session: a view it touches is stale (#3141). In no snapshot.
    TokenUse {
        /// The session.
        session: String,
        /// The task it works on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
        /// Its project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        /// The coordinator whose session it is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        coordinator: Option<String>,
        /// The coordinator that handed out its task.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        handed_by: Option<String>,
    },
}

/// A row of one of the snapshot's lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
// As with `ChangeKind`: a row goes from here into its list, so boxing the largest one, a task's, saves nothing.
#[allow(clippy::large_enum_variant)]
pub enum Entity {
    /// A daemon.
    Daemon(Daemon),
    /// A project.
    Project(Project),
    /// A location.
    Location(Location),
    /// A session.
    Session(Session),
    /// A provisioned daemon.
    Provisioned(ProvisionedSummary),
    /// A coordinator (#2778, FR-001).
    Coordinator(CoordinatorView),
    /// A registry project's repositories (#2778, SC-014).
    ProjectRepositories(ProjectRepositories),
    /// A coordinator's question (#2778 M3).
    Question(QuestionRow),
    /// A coordinator's child (#2778 M4).
    Child(ChildRow),
    /// A coordinator's queued task (#2778 M5).
    Task(TaskRow),
    /// A monitored pull request (#2778 M6).
    Pr(PrRow),
    /// The board of a registry project (#2814).
    ProjectBoard(ProjectBoard),
    /// How the workers of a registry project run was changed (#2996).
    WorkerSettings(WorkerSettingsMark),
}

/// The identity of a row of one of the snapshot's lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum EntityRef {
    /// A daemon.
    Daemon(String),
    /// A project.
    Project(String),
    /// A location.
    Location(String),
    /// A session.
    Session(String),
    /// A provisioned daemon.
    Provisioned(String),
    /// A coordinator, by id (#2778).
    Coordinator(String),
    /// A registry project's repositories, by the project's identity (#2778).
    ProjectRepositories(String),
    /// A question, by request id (#2778 M3).
    Question(String),
    /// A child, by unit id (#2778 M4).
    Child(String),
    /// A queued task, by id (#2778 M5).
    Task(String),
    /// A monitored pull request, by `<project>/<repository>#<number>` (#2778 M6).
    Pr(String),
    /// The board of a registry project, by its identity (#2814).
    ProjectBoard(String),
    /// The settings of a registry project's workers, by its identity (#2996).
    WorkerSettings(String),
}

/// Who wrote a [`ContentEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The user.
    User,
    /// The model.
    Assistant,
    /// The session itself.
    System,
}

/// What a [`ContentEntry`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// Prose.
    Text,
    /// A tool the model called.
    ToolCall,
    /// What a tool returned.
    ToolResult,
    /// A turn's outcome or a notice.
    Status,
    /// The model's thinking; only with `raw` (#2061 T266).
    Thinking,
    /// A line the CLI wrote that no other entry shows, as written; only with `raw` (#2061 T266).
    Raw,
    /// The model answering from here on; `text` is the model Claude Code resolved (#1737 M2).
    ModelChanged,
    /// A model change Claude Code refused; `text` is its reason, `model` the name refused
    /// (#1737 M2).
    ModelRefused,
}

/// One entry of a structured session's content. No terminal bytes (FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ContentEntry {
    /// Its position, from 1.
    pub seq: u64,
    /// Who.
    pub role: Role,
    /// What.
    pub kind: EntryKind,
    /// The text, at most [`MAX_ENTRY_TEXT`] bytes.
    pub text: String,
    /// Whether `text` was cut.
    #[serde(default)]
    pub truncated: bool,
    /// A tool call's id: a permission prompt names it to be shown under it (#2061 M3c). A tool
    /// result names the call it answers (#2061 M6c3c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    /// The agent tool call whose subagent run produced this entry; absent for the main agent
    /// (#2061 M6c3c, the spawn tree).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_tool_use_id: Option<String>,
    /// The entry is a turn outcome (the agent's `result`), not a notice such as an unreadable
    /// line: the turn ended, so no subagent run it started goes on (#2061 M6c3c).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turn_end: bool,
    /// A turn outcome's usage (#2061 M3d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TurnUsage>,
    /// The agent's CLI answered that it is not signed in (Claude Code's `authentication_failed`):
    /// the client says how to sign it in, which a structured session cannot do itself (#2205).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sign_in_needed: bool,
    /// The agent's CLI exited mid-turn (a turn outcome with no `result`): every subagent run it
    /// started, a background one included, ended with it (#2198 FR-010).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cli_exited: bool,
    /// The turn ended because it was stopped (#3001 FR-004): `text` is empty, the client says so
    /// in its user's language. Only with `turn_end`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub interrupted: bool,
    /// A tool result the agent marked as an error, such as a refused call: the client ends the
    /// call's subagent run as failed (#2232 FR-002).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_error: bool,
    /// The name Claude Code refused, on a `model_refused` entry (#1737 M2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl ContentEntry {
    /// An entry with `text` cut to [`MAX_ENTRY_TEXT`] bytes at a character boundary.
    pub fn new(seq: u64, role: Role, kind: EntryKind, mut text: String) -> Self {
        let truncated = text.len() > MAX_ENTRY_TEXT;
        if truncated {
            let mut end = MAX_ENTRY_TEXT;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
        }
        Self {
            seq,
            role,
            kind,
            text,
            truncated,
            tool_use_id: None,
            parent_tool_use_id: None,
            turn_end: false,
            usage: None,
            sign_in_needed: false,
            cli_exited: false,
            interrupted: false,
            is_error: false,
            model: None,
        }
    }
}

fn at_least_one<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<u64>, D::Error> {
    let entries = Vec::deserialize(from)?;
    if entries.is_empty() {
        return Err(serde::de::Error::invalid_length(0, &"at least one entry"));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// #2778 data-model.md *Cause strings*: every runtime cause key has its own row, none falls
    /// back to `unknown`, and the projection drops what can name a daemon.
    #[test]
    fn every_pod_cause_maps_to_its_daemon_free_cause() {
        use crate::coordination::coordinator_pod::{PodCause, OWNED_KEY};
        let table = [
            (PodCause::Failed.key(), CoordinatorCause::StartFailed),
            (PodCause::NotEnrolled.key(), CoordinatorCause::StartFailed),
            (PodCause::NoPlace.key(), CoordinatorCause::NoPlace),
            (PodCause::Unschedulable.key(), CoordinatorCause::NoNode),
            (PodCause::QuotaExceeded.key(), CoordinatorCause::Quota),
            (PodCause::NoTemplate.key(), CoordinatorCause::StartFailed),
            (PodCause::Lost.key(), CoordinatorCause::Lost),
            (
                PodCause::ListenerNotRunning.key(),
                CoordinatorCause::Waiting,
            ),
            (PodCause::SessionEnded.key(), CoordinatorCause::SessionEnded),
            (PodCause::RetentionKeep.key(), CoordinatorCause::Unavailable),
            (OWNED_KEY, CoordinatorCause::Owned),
        ];
        for (key, cause) in table {
            assert_eq!(CoordinatorCause::of(key), cause, "{key}");
        }
        assert_eq!(
            CoordinatorCause::of("coordinator.pod.new"),
            CoordinatorCause::Unknown
        );
        let view: CoordinatorRuntimeView = serde_json::from_value(json!({
            "attempts": 2, "coordinator": "c", "name": "n", "placement": "pod-7 on daemon-x",
            "state": "failed", "cause": "coordinator.pod.lost",
            "cause_detail": "the session did not start: daemon-x refused"
        }))
        .unwrap();
        let shown = serde_json::to_string(&CoordinatorRuntime::of(&view)).unwrap();
        assert_eq!(shown, r#"{"state":"failed","cause":"lost","attempts":2}"#);
    }

    fn request(text: &str) -> ClientRequest {
        serde_json::from_str(text).expect("a request")
    }

    fn round_trips_server(value: Value) {
        let msg: ServerMessage = serde_json::from_value(value.clone()).expect("a server message");
        assert_eq!(serde_json::to_value(&msg).unwrap(), value);
    }

    #[test]
    fn a_going_away_notice_is_the_unsolicited_contract_frame() {
        let notice = ServerMessage {
            id: None,
            body: ServerBody::GoingAway,
        };
        assert_eq!(
            serde_json::to_value(&notice).unwrap(),
            json!({"type": "going_away"}),
            "contracts/client-api.md, shutdown notice"
        );
        let back: ServerMessage = serde_json::from_value(json!({"type": "going_away"})).unwrap();
        assert_eq!(back, notice);
    }

    #[test]
    fn a_rate_limited_refusal_is_the_contract_frame() {
        let refusal = ServerMessage::rate_limited(
            42,
            "session_rate",
            "session request limit: 20/s, burst 100",
        );
        assert_eq!(
            serde_json::to_value(&refusal).unwrap(),
            json!({"id": 42, "type": "error", "code": "rate_limited", "reason": "session_rate",
                   "message": "session request limit: 20/s, burst 100"}),
            "contracts/client-api.md, over the session request limit"
        );
    }

    #[test]
    fn a_pending_confirmation_carries_retained_and_defaults_it_to_false() {
        let pending = |retained: bool| PendingConfirmation {
            daemon: "d".into(),
            id: 4,
            operation: ConfirmationOperation::StopSession,
            target: "t".into(),
            target_dir: None,
            parent: None,
            requester: "r".into(),
            expires_in_ms: 599_000,
            self_targeted: false,
            unsaved_files: None,
            unpushed_commits: None,
            retained,
            issue: None,
        };
        let json = serde_json::to_value(pending(true)).unwrap();
        assert_eq!(json["retained"], true);
        assert_eq!(
            serde_json::from_value::<PendingConfirmation>(json.clone()).unwrap(),
            pending(true)
        );
        let mut older = json;
        older.as_object_mut().unwrap().remove("retained");
        assert_eq!(
            serde_json::from_value::<PendingConfirmation>(older).unwrap(),
            pending(false)
        );
    }

    #[test]
    fn list_users_and_its_rows_round_trip() {
        assert_eq!(
            request(r#"{"id":3,"type":"list_users"}"#).body,
            RequestBody::ListUsers
        );
        round_trips_server(json!({
            "id": 3,
            "type": "users",
            "rows": [{
                "id": "u1",
                "name": "Ann",
                "role": "owner",
                "created_at": 7,
                "identities": [
                    {"provider": "github", "email": "a@x.test", "verified": true, "subject": "42"},
                    {"provider": "google", "verified": false}
                ]
            }]
        }));
    }

    #[test]
    fn the_contract_requests_parse() {
        assert_eq!(
            request(r#"{"id":1,"type":"list_daemons"}"#),
            ClientRequest {
                id: 1,
                body: RequestBody::ListDaemons
            }
        );
        assert_eq!(
            request(
                r#"{"id":2,"type":"read_session","daemon":"d1","project":"p1","session":"s1"}"#
            )
            .body,
            RequestBody::ReadSession {
                daemon: "d1".into(),
                project: "p1".into(),
                session: "s1".into(),
                raw: false,
            }
        );
        assert_eq!(
            request(r#"{"id":3,"type":"subscribe","since":{"epoch":77,"seq":120}}"#).body,
            RequestBody::Subscribe {
                since: Some(Position {
                    epoch: 77,
                    seq: 120
                })
            }
        );
        assert_eq!(
            request(r#"{"id":4,"type":"subscribe"}"#).body,
            RequestBody::Subscribe { since: None }
        );
        assert_eq!(request(r#"{"id":9,"type":"ping"}"#).body, RequestBody::Ping);
    }

    #[test]
    fn an_unknown_type_does_not_parse() {
        assert!(serde_json::from_str::<ClientRequest>(r#"{"id":1,"type":"foo"}"#).is_err());
    }

    /// #2284: the user's answer to an agent's confirmation, and the list that asks for it.
    #[test]
    fn a_confirmation_is_listed_and_answered() {
        let answer = request(
            r#"{"id":2,"type":"answer_confirmation","daemon":"d1","prompt":7,"allow":false}"#,
        );
        assert!(matches!(
            answer.body,
            RequestBody::AnswerConfirmation {
                prompt: 7,
                allow: false,
                ..
            }
        ));
        round_trips_server(json!({"type":"confirmations","items":[{
            "daemon":"d1","id":7,"operation":"stop_session","target":"fix login",
            "requester":"main","expires_in_ms":59000,"self_targeted":false,"retained":false}]}));
        round_trips_server(json!({"type":"confirmations","items":[{
            "daemon":"d1","id":8,"operation":"delete_worktree","target":"fix/1",
            "requester":"main","expires_in_ms":1000,"self_targeted":true,"retained":true,
            "unsaved_files":2,"unpushed_commits":1}]}));
    }

    #[test]
    fn the_contract_replies_round_trip() {
        round_trips_server(json!({"id":9,"type":"pong"}));
        round_trips_server(
            json!({"id":1,"type":"daemons","rows":[{"id":"d1","name":"local","status":"online"}]}),
        );
        round_trips_server(json!({"id":2,"type":"session_content","session":"s1",
            "entries":[{"seq":1,"role":"user","kind":"text","text":"hi","truncated":false}]}));
        round_trips_server(json!({"id":3,"type":"subscribed","epoch":77,"seq":120}));
        round_trips_server(json!({"type":"changes","epoch":77,
            "changes":[{"seq":121,"kind":"session_state","session_id":"s1","state":"idle"}]}));
        round_trips_server(
            json!({"id":3,"type":"resync_needed","epoch":91,"seq":4,"reason":"epoch_changed"}),
        );
        round_trips_server(json!({"id":5,"type":"error","code":"unknown_type",
            "message":"no request type 'foo'"}));
    }

    /// #1736 T001: the sign-in reply and the role push are unsolicited (no `id`) and typed.
    #[test]
    fn auth_ok_and_role_changed_round_trip_without_an_id() {
        let auth_ok = json!({"type":"auth_ok","user":{"id":"u1","name":"Ada","role":"viewer"}});
        let role_changed = json!({"type":"role_changed","role":"operator"});
        round_trips_server(auth_ok.clone());
        round_trips_server(role_changed.clone());
        let parsed: ServerMessage = serde_json::from_value(auth_ok).unwrap();
        assert_eq!(parsed.id, None);
        let parsed: ServerMessage = serde_json::from_value(role_changed).unwrap();
        assert_eq!(parsed.id, None);
    }

    #[test]
    fn an_upsert_carries_its_entity_and_after_key() {
        round_trips_server(json!({"type":"changes","epoch":1,"changes":[
            {"seq":2,"kind":"upsert","entity":{"type":"daemon",
                "value":{"id":"d2","name":"two","status":"offline"}},"after_key":"d1"},
            {"seq":3,"kind":"remove","entity":{"type":"session","id":"s9"}},
            {"seq":4,"kind":"daemon_status","daemon_id":"d1","status":"needs_update"}
        ]}));
    }

    /// #2630 T005: the contract's `restart_session` example parses and serializes exactly.
    #[test]
    fn the_restart_session_request_round_trips() {
        let value = json!({"id":7,"type":"restart_session","daemon":"d1","session":"s9"});
        let parsed: ClientRequest =
            serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
    }

    /// #2061 T006: each JSON example of contracts/terminal-ws.md parses and serializes exactly.
    #[test]
    fn the_terminal_contract_requests_round_trip() {
        for value in [
            json!({"id":1,"type":"list_providers","daemon":"d1"}),
            json!({"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"}}),
            json!({"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":"terminal"}),
            json!({"id":3,"type":"end_session","daemon":"d1","session":"s9"}),
            json!({"id":4,"type":"rename_session","daemon":"d1","session":"s9","name":"fix login"}),
            json!({"id":4,"type":"rename_session","daemon":"d1","session":"s9","name":null}),
            json!({"id":4,"type":"dismiss_lost_to_oom","daemon":"d1","session":"s9"}),
            json!({"id":5,"type":"open_terminal","daemon":"d1","session":"s9",
                "from":{"epoch":3,"pos":1200}}),
            json!({"id":5,"type":"open_terminal","daemon":"d1","session":"s9"}),
            json!({"id":6,"type":"terminal_input","session":"s9","serial":17,"data":"ZWNobyBoaQ0="}),
            json!({"id":7,"type":"terminal_resize","session":"s9","cols":120,"rows":40}),
            json!({"id":8,"type":"close_terminal","session":"s9"}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        assert_eq!(
            request(
                r#"{"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1","kind":{"provider":"codex"}}"#
            )
            .body,
            RequestBody::CreateSession {
                daemon: "d1".into(),
                project: "p1".into(),
                location: "l1".into(),
                kind: NewSessionKind::Provider("codex".into()),
                structured: None,
                prompt: None,
                permission_mode: None,
                model: None,
            }
        );
    }

    /// #1737 M2 (contracts/model-ws.md): `create_session` names a model; the row names its provider.
    #[test]
    fn the_model_at_create_and_the_row_provider_round_trip() {
        for value in [
            json!({"id":1,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"},"model":"opus","prompt":"fix the login test"}),
            json!({"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"}}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        let row = json!({"id":"s9","location_id":"l1","name":"claude","kind":"structured",
            "provider":"claude_code","model":"opus","state":"idle","reachable":true});
        let session: Session =
            serde_json::from_value(row.clone()).unwrap_or_else(|e| panic!("{row}: {e}"));
        assert_eq!(session.provider.as_deref(), Some("claude_code"));
        assert_eq!(serde_json::to_value(&session).unwrap(), row);
        let old = json!({"id":"s9","location_id":"l1","name":"t","kind":"terminal","state":"idle","reachable":true});
        let session: Session = serde_json::from_value(old).unwrap();
        assert_eq!(session.provider, None);
    }

    /// #2206 contracts/client-api.md: the create with a mode, and the switch.
    #[test]
    fn the_permission_mode_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"},"structured":true}),
            json!({"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"},"structured":true,"permission_mode":"plan"}),
            json!({"id":3,"type":"set_permission_mode","daemon":"d1","session":"s9","mode":"auto"}),
            json!({"id":4,"type":"set_permission_mode","daemon":"d1","session":"s9","mode":"accept_edits"}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        for mode in crate::sessions::session::PermissionMode::ALL {
            let client = ClientPermissionMode::from(mode);
            assert_eq!(crate::sessions::session::PermissionMode::from(client), mode);
        }
        let row = json!({"id":"s1","location_id":"l1","name":"claude","kind":"structured",
            "permission_mode":"auto","auto_unavailable":true,"state":"idle","reachable":true});
        let session: Session = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(session.permission_mode, Some(ClientPermissionMode::Auto));
        assert!(session.auto_unavailable);
        assert_eq!(serde_json::to_value(&session).unwrap(), row);
    }

    #[test]
    fn the_terminal_contract_replies_round_trip() {
        round_trips_server(json!({"id":1,"type":"providers","rows":["claude_code","codex"]}));
        round_trips_server(json!({"id":2,"type":"session_created","session":"s9"}));
        round_trips_server(json!({"id":3,"type":"ok"}));
        round_trips_server(
            json!({"id":5,"type":"terminal_opened","session":"s9","epoch":3,"start":0,"pos":1200}),
        );
        round_trips_server(
            json!({"type":"terminal_output","session":"s9","epoch":3,"pos":1200,
            "data":"aGVsbG8NCg=="}),
        );
        round_trips_server(
            json!({"type":"terminal_gap","session":"s9","epoch":3,"from":1200,"to":5000}),
        );
        round_trips_server(json!({"type":"terminal_reset","session":"s9","epoch":4,"pos":0}));
        round_trips_server(json!({"type":"stream_gap","stream":"s9","frames":3,"bytes":120}));
        round_trips_server(json!({"type":"stream_gap","stream":"s9","frames":null,"bytes":null}));
        round_trips_server(json!({"type":"terminal_ended","session":"s9","exit_status":0}));
        round_trips_server(
            json!({"id":6,"type":"error","code":"refused","reason":"session_ended",
            "message":"the session has ended"}),
        );
    }

    /// #2061 T048: each JSON example of contracts/structured-ws.md parses and serializes exactly.
    #[test]
    fn the_structured_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
                "kind":{"provider":"claude_code"},"structured":true}),
            json!({"id":2,"type":"open_transcript","daemon":"d1","project":"p1","session":"s9"}),
            json!({"id":2,"type":"open_transcript","daemon":"d1","project":"p1","session":"s9",
                "raw":true}),
            json!({"id":3,"type":"close_transcript","session":"s9"}),
            json!({"id":4,"type":"send_prompt","daemon":"d1","session":"s9",
                "text":"fix the login test"}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        round_trips_server(json!({"id":2,"type":"transcript_opened","session":"s9",
            "entries":[{"seq":1,"role":"user","kind":"text","text":"hi","truncated":false}]}));
        round_trips_server(json!({"type":"transcript_entries","session":"s9",
            "entries":[{"seq":2,"role":"assistant","kind":"text","text":"hello","truncated":false}]}));
        round_trips_server(json!({"type":"transcript_entries","session":"s9",
            "entries":[{"seq":3,"role":"assistant","kind":"thinking","text":"hm","truncated":false},
                {"seq":4,"role":"system","kind":"raw","text":"{}","truncated":false}],"raw":true}));
        round_trips_server(
            json!({"id":2,"type":"transcript_opened","session":"s9","entries":[],
            "raw":true}),
        );
        round_trips_server(json!({"type":"transcript_reset","session":"s9","raw":true}));
        round_trips_server(json!({"type":"transcript_reset","session":"s9"}));
        round_trips_server(json!({"type":"setup_reset","location":"d:p#x"}));
    }

    /// #2061 T055/T056: the permission and effort examples of contracts/structured-ws.md.
    #[test]
    fn the_permission_and_effort_contract_round_trips() {
        for value in [
            json!({"id":5,"type":"answer_permission","daemon":"d1","session":"s9","prompt":7,
                "choice":{"kind":"deny","message":"use the test db"}}),
            json!({"id":6,"type":"set_effort","daemon":"d1","session":"s9","effort":"high"}),
            json!({"id":7,"type":"set_effort","daemon":"d1","session":"s9"}),
            json!({"id":8,"type":"report_view","daemon":"d1","session":"s9"}),
            json!({"id":9,"type":"report_view"}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        round_trips_server(json!({"type":"permission_requested","session":"s9",
            "prompt":{"id":7,"tool_use_id":"toolu_1","tool_name":"Bash",
            "input_preview":"{\"command\":\"ls\"}","ask":{"kind":"tool"},
            "always_allow":"Bash(ls) in this session"}}));
        round_trips_server(
            json!({"type":"permission_resolved","session":"s9","prompt":7,
            "tool_use_id":"toolu_1","resolution":"allowed"}),
        );
        round_trips_server(
            json!({"id":2,"type":"transcript_opened","session":"s9","entries":[],
            "prompts":[{"id":7,"tool_name":"ExitPlanMode","input_preview":"{}",
            "ask":{"kind":"plan_approval","plan":"1. fix"}}]}),
        );
    }

    /// #3001 (contracts/client-api.md): the turn and queue requests and their answers round-trip,
    /// and no answer's `Debug` holds a message, a picture's name or a permission input.
    #[test]
    fn the_turn_and_queue_contract_round_trips_and_is_never_printed() {
        for value in [
            json!({"id":1,"type":"stop_turn","daemon":"d1","session":"s9","turn":7}),
            json!({"id":2,"type":"stop_session","daemon":"d1","session":"s9"}),
            json!({"id":3,"type":"edit_queued","daemon":"d1","session":"s9","entry":4,
                "text":"secret","keep":[0,2],"pictures":3}),
            json!({"id":4,"type":"remove_queued","daemon":"d1","session":"s9","entry":4}),
            json!({"id":5,"type":"take_queued","daemon":"d1","session":"s9","entry":4}),
            json!({"id":6,"type":"release_queue","daemon":"d1","session":"s9"}),
            json!({"id":7,"type":"read_permission_input","daemon":"d1","session":"s9","prompt":7}),
            json!({"id":8,"type":"send_now","daemon":"d1","session":"s9","entries":[4,2]}),
            json!({"id":9,"type":"interrupt_and_send","daemon":"d1","session":"s9","turn":3,"entry":4}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"), "{value}");
        }
        let taken = json!({"id":5,"type":"queued_taken","text":"secret",
            "images":[{"name":"secret.png","data":"c2VjcmV0"}]});
        let input = json!({"id":7,"type":"permission_input","text":"{\"command\":\"secret\"}"});
        for (value, lengths) in [
            (taken, ["text_len: 6", "name_len: 10"]),
            (input, ["text_len: 20"; 2]),
        ] {
            round_trips_server(value.clone());
            let message: ServerMessage = serde_json::from_value(value).unwrap();
            let printed = format!("{message:?}");
            assert!(!printed.contains("secret"), "{printed}");
            for length in lengths {
                assert!(printed.contains(length), "{printed}");
            }
        }
    }

    /// #3218: a `send_now` of nothing is no request.
    #[test]
    fn send_now_names_at_least_one_message() {
        let empty = json!({"id":8,"type":"send_now","daemon":"d1","session":"s9","entries":[]});
        assert!(serde_json::from_value::<ClientRequest>(empty).is_err());
    }

    /// #2344 T001: `set_model` names a model, or none for the CLI's default (FR-009).
    #[test]
    fn set_model_parses_a_name_or_the_default() {
        assert_eq!(
            request(r#"{"id":7,"type":"set_model","daemon":"d1","session":"s9","model":"opus"}"#)
                .body,
            RequestBody::SetModel {
                daemon: "d1".into(),
                session: "s9".into(),
                model: Some("opus".into()),
            },
            "a named model is carried as is"
        );
        for text in [
            r#"{"id":8,"type":"set_model","daemon":"d1","session":"s9"}"#,
            r#"{"id":8,"type":"set_model","daemon":"d1","session":"s9","model":null}"#,
        ] {
            let body = request(text).body;
            assert_eq!(
                body,
                RequestBody::SetModel {
                    daemon: "d1".into(),
                    session: "s9".into(),
                    model: None,
                },
                "no model, or null, is the CLI's default: {text}"
            );
            assert_eq!(
                body.daemon(),
                Some("d1"),
                "set_model is routed by its daemon"
            );
        }
        let value = json!({"id":8,"type":"set_model","daemon":"d1","session":"s9"});
        let request: ClientRequest = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            value,
            "the default model is sent without a `model` key"
        );
    }

    /// #2344 T001: the session row carries its model choice, absent for the default.
    #[test]
    fn a_sessions_model_is_absent_for_the_default() {
        let row = json!({"id":"s9","location_id":"d1:p1#main","name":"s","kind":"structured",
            "state":"idle","reachable":true});
        let session: Session = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(
            session.model, None,
            "an older row without `model` reads as the default"
        );
        assert_eq!(
            serde_json::to_value(&session).unwrap(),
            row,
            "the default model is serialised without the key"
        );
        let mut named = row;
        named["model"] = json!("opus");
        let session: Session = serde_json::from_value(named.clone()).unwrap();
        assert_eq!(
            session.model.as_deref(),
            Some("opus"),
            "a named model reads as is"
        );
        assert_eq!(serde_json::to_value(&session).unwrap(), named);
    }

    /// #2081 T004: each JSON example of contracts/add-project-url-ws.md parses and serializes
    /// exactly.
    #[test]
    fn the_add_by_url_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"add_project","daemon":"d1","url":"https://github.com/o/r"}),
            json!({"id":2,"type":"add_project","daemon":"d1","url":"git@github.com:o/r.git"}),
        ] {
            let request: ClientRequest = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        round_trips_server(json!({"id":1,"type":"project_added","project":"d1:p7"}));
        for reason in ["invalid_url", "no_clone_root", "not_ready"] {
            round_trips_server(
                json!({"id":1,"type":"error","code":"refused","reason":reason,"message":"..."}),
            );
        }
        for value in [
            json!({"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"cloning","repo":"o/r"}}),
            json!({"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"failed","repo":"o/r",
                "reason":"not_found_or_no_access"}}),
            json!({"id":"d1:p7","daemon_id":"d1","name":"r"}),
        ] {
            let row: Project = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&row).unwrap(), value);
        }
    }

    /// #2277 T002 (FR-003, FR-007): a project row carries its identity, absent from an older
    /// orchestrator; `delete_project` round-trips.
    #[test]
    fn the_registry_sync_contract_round_trips() {
        let value = json!({"id":"d1:remote:github.com/o/r","daemon_id":"d1","name":"r",
            "identity":"remote:github.com/o/r"});
        let row: Project = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(row.identity, "remote:github.com/o/r");
        assert_eq!(serde_json::to_value(&row).unwrap(), value);
        let older: Project =
            serde_json::from_value(json!({"id":"d1:p","daemon_id":"d1","name":"p"})).unwrap();
        assert_eq!(older.identity, "");
        let value = json!({"id":3,"type":"delete_project","project":"remote:github.com/o/r",
            "remove_credentials":["jira"]});
        let asked: ClientRequest = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            asked.body,
            RequestBody::DeleteProject {
                project: "remote:github.com/o/r".to_owned(),
                remove_credentials: vec!["jira".to_owned()],
            }
        );
        assert_eq!(serde_json::to_value(&asked).unwrap(), value);
        let bare = request(r#"{"id":4,"type":"delete_project","project":"p"}"#);
        assert!(
            matches!(bare.body, RequestBody::DeleteProject { remove_credentials, .. } if remove_credentials.is_empty())
        );
    }

    /// #2061 M5g3a: the daemon connection requests and the details answer round-trip exactly.
    #[test]
    fn the_daemon_connection_messages_round_trip() {
        for value in [
            json!({"id":20,"type":"list_daemon_details"}),
            json!({"id":21,"type":"forget_daemon","daemon":"d1"}),
            json!({"id":22,"type":"reconnect_daemon","daemon":"d1"}),
        ] {
            let request: ClientRequest = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
        }
        let reply = json!({"id":20,"type":"daemon_details","rows":[{"id":"d1","name":"box",
            "status":"online","kind":"kubernetes","protocol_version":97,"last_seen":1700000000,
            "capabilities":["work-order/1"]}]});
        let message: ServerMessage = serde_json::from_value(reply.clone()).unwrap();
        assert_eq!(serde_json::to_value(&message).unwrap(), reply);
    }

    /// #2061 T064: each JSON example of contracts/projects-ws.md parses and serializes exactly.
    #[test]
    fn the_projects_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"add_project","daemon":"d1","path":"/home/u/src/app"}),
            json!({"id":2,"type":"forget_project","daemon":"d1","project":"d1:p1"}),
            json!({"id":3,"type":"list_branches","daemon":"d1","project":"d1:p1"}),
            json!({"id":4,"type":"create_worktree","daemon":"d1","project":"d1:p1",
                "branch":"fix-login","from":"new"}),
            json!({"id":5,"type":"create_worktree","daemon":"d1","project":"d1:p1",
                "branch":"feature/x","from":"local"}),
            json!({"id":6,"type":"create_worktree","daemon":"d1","project":"d1:p1",
                "branch":"feature/y","from":{"remote":"origin"}}),
            json!({"id":7,"type":"list_issues","daemon":"d1","project":"d1:p1"}),
            json!({"id":8,"type":"list_issues","daemon":"d1","project":"d1:p1","search":"login"}),
            json!({"id":9,"type":"review_status","daemon":"d1","project":"d1:p1"}),
            json!({"id":10,"type":"list_tickets","daemon":"d1","project":"d1:p1"}),
            json!({"id":12,"type":"list_changes","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix"}),
            json!({"id":13,"type":"file_diff","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","path":"b.rs"}),
            json!({"id":14,"type":"file_diff","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","path":"b.rs","from":"a.rs","force_large":true}),
            json!({"id":15,"type":"get_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix"}),
            json!({"id":16,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","edit":{"kind":"add","path":"b.rs","side":"new",
                "start":3,"end":4,"quote":["a","b"],"text":"why?"}}),
            json!({"id":17,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","edit":{"kind":"set_text",
                "id":"7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b","text":"better"}}),
            json!({"id":18,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","edit":{"kind":"delete",
                "id":"7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b"}}),
            json!({"id":19,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","edit":{"kind":"clear_sent"}}),
            json!({"id":20,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","edit":{"kind":"discard_pending","pr":12}}),
            json!({"id":21,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","edit":{"kind":"mark",
                "id":"7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b","outcome":"answered",
                "note":"not needed"}}),
            json!({"id":22,"type":"set_reviewed","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","path":"b.rs","reviewed":true}),
            json!({"id":24,"type":"set_reviewed","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#","path":"b.rs","reviewed":false,"pr":30}),
            json!({"id":25,"type":"list_pr_changes","daemon":"d1","project":"d1:p1","pr":30}),
            json!({"id":23,"type":"send_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#"}),
            json!({"id":26,"type":"send_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","pr":30}),
            json!({"id":27,"type":"pr_file_diff","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","pr":30,"path":"b.rs","force_large":true}),
            json!({"id":28,"type":"pr_file_diff","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","pr":30,"path":"b.rs"}),
            json!({"id":29,"type":"edit_review","daemon":"d1","project":"d1:p1",
                "location":"d1:p1#fix","edit":{"kind":"add","path":"b.rs","side":"new",
                "start":3,"end":3,"quote":["a"],"text":"why?","pr":{"number":30,
                "head_branch":"feat/x","head_commit":"abababababababababababababababababababab"}}}),
            json!({"id":11,"type":"list_tickets","daemon":"d1","project":"d1:p1","search":"ABC-7"}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"), "{value}");
        }
        round_trips_server(json!({"id":1,"type":"ok"}));
        round_trips_server(json!({"id":3,"type":"branches","rows":[
            {"name":"main","blocked":true},
            {"name":"feature/y","remote":"origin","blocked":false}]}));
        round_trips_server(json!({"id":4,"type":"worktree_created","location":"d1:p1#fix-login"}));
        round_trips_server(json!({"id":7,"type":"issues","issues":[{"number":12,
            "title":"Login fails","labels":["bug"],"updated_at":"2026-12-01T10:00:00Z",
            "author":"octo"}],"total_open":40,"complete":false}));
        round_trips_server(json!({"id":12,"type":"change_list","branch":"fix","base":
            {"kind":"merge_base","branch":"main"},"ahead":2,"behind":0,"files":[
            {"path":"b.rs","from":"a.rs","status":"renamed","untracked":false,"added":1,
             "removed":1,"binary":false,"large":false}],"total":1,"omitted":0}));
        round_trips_server(
            json!({"id":12,"type":"change_list","base":{"kind":"unknown",
            "reason":"no_default_branch"},"files":[],"total":0,"omitted":0}),
        );
        round_trips_server(json!({"id":25,"type":"pr_change_list","files":[
            {"path":"b.rs","status":"added","untracked":false,"added":3,"removed":0,
             "binary":false,"large":false}],"total":2,"omitted":1}));
        round_trips_server(
            json!({"id":27,"type":"pr_file_diff","diff":{"kind":"binary"},
            "pr":{"number":30,"title":"Parity","head_branch":"feat/x","state":"open",
            "head_commit":"abababababababababababababababababababab"}}),
        );
        round_trips_server(json!({"id":12,"type":"change_list","base":{"kind":"head"},
            "files":[],"total":0,"omitted":0}));
        round_trips_server(
            json!({"id":13,"type":"file_diff","diff":{"kind":"text","hunks":[
            {"old_start":1,"old_len":1,"new_start":1,"new_len":2,"section":"fn a()","lines":[
            {"kind":"context","old":1,"new":1,"text":"x"},
            {"kind":"added","new":2,"text":"y"},
            {"kind":"removed","old":3,"text":"z"}],
            "old_no_newline":false,"new_no_newline":true}]}}),
        );
        for diff in [
            json!({"kind":"binary"}),
            json!({"kind":"not_utf8"}),
            json!({"kind":"mode_only"}),
            json!({"kind":"too_large","added":9,"removed":4}),
        ] {
            round_trips_server(json!({"id":13,"type":"file_diff","diff":diff}));
        }
        round_trips_server(json!({"id":10,"type":"tickets","tickets":[{"key":"ABC-7",
            "number":7,"title":"Login fails","labels":["bug"],
            "updated_at":"2026-12-01T10:00:00.000+0000","author":"Ada","type_name":"Bug"},
            {"key":"ABC-8","number":8,"title":"Docs","labels":[],"updated_at":"","author":"Bo"}],
            "total_open":2,"complete":true}));
        round_trips_server(json!({"id":9,"type":"review_status","rows":[
            {"location":"d1:p1#fix-12_login","branch":"fix/12_login",
             "pull_request":{"number":30,"title":"Fix login",
                "url":"https://github.com/o/r/pull/30","state":"open","checks":"passing",
                "review":"approved","conflict":false},
             "issue":{"number":12,"open":true}},
            {"location":"d1:p1#spike","branch":"spike"}],"pull_requests":true,"issues":true}));
        round_trips_server(json!({"id":1,"type":"error","code":"refused",
            "reason":"not_a_repository","message":"..."}));
        let missing = json!({"id":"d1:p1#fix-login","project_id":"d1:p1","name":"fix-login",
            "branch":"fix-login","is_default":false,"status":"missing"});
        let location: Location = serde_json::from_value(missing.clone()).unwrap();
        assert_eq!(location.status, LocationStatus::Missing);
        assert_eq!(serde_json::to_value(&location).unwrap(), missing);
        let clean = json!({"id":"d1:p1#","project_id":"d1:p1","name":"app","branch":"",
            "is_default":true});
        let location: Location = serde_json::from_value(clean.clone()).unwrap();
        assert_eq!(location.status, LocationStatus::Clean);
        assert_eq!(serde_json::to_value(&location).unwrap(), clean);
    }

    /// #1952 T013: the Claude state refresh request round-trips and names its daemon.
    #[test]
    fn the_claude_state_refresh_request_round_trips_and_names_its_daemon() {
        let request = json!({"id":1,"type":"refresh_claude_state","daemon":"d1"});
        let parsed: ClientRequest = serde_json::from_value(request.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), request);
        assert_eq!(parsed.body.daemon(), Some("d1"));
    }

    /// #1952 T013: a signed-in report answer round-trips.
    #[test]
    fn a_signed_in_claude_state_answer_round_trips() {
        let report = json!({"state":"signed_in","method":"bedrock","checked_at":1_796_700_000});
        round_trips_server(json!({"id":1,"type":"claude_state","report":report}));
    }

    /// #1952 T013: an unknown report with its reason round-trips.
    #[test]
    fn an_unknown_claude_state_answer_round_trips_with_its_reason() {
        let unknown = json!({"state":"unknown","reason":"provider route not verifiable",
            "checked_at":5});
        round_trips_server(json!({"id":2,"type":"claude_state","report":unknown}));
    }

    /// #1952 T013: the report rides in the daemon detail field and round-trips there.
    #[test]
    fn the_claude_state_report_round_trips_in_the_daemon_detail() {
        let report = json!({"state":"signed_in","method":"bedrock","checked_at":1_796_700_000});
        let detail = json!({"id":"d","name":"n","status":"online","kind":"host",
            "protocol_version":113,"last_seen":1,"capabilities":[],"claude_state":report});
        let parsed: DaemonDetail = serde_json::from_value(detail.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), detail);
    }

    /// #1952 T013: identity fields in a daemon's output are dropped, never carried.
    #[test]
    fn identity_fields_in_a_claude_state_report_are_dropped() {
        let extra = json!({"state":"signed_in","method":"own_sign_in","checked_at":1,
            "email":"a@b.c"});
        let parsed: crate::sessions::claude_state::ClaudeStateReport =
            serde_json::from_value(extra).unwrap();
        assert!(!serde_json::to_string(&parsed).unwrap().contains("a@b.c"));
    }

    /// #1952 T013: an older daemon's detail has no field: absent, not signed in.
    #[test]
    fn an_older_daemon_detail_has_no_claude_state() {
        let old: DaemonDetail = serde_json::from_value(json!({"id":"d","name":"n",
            "status":"online","kind":"host","protocol_version":112,"last_seen":1,
            "capabilities":[]}))
        .unwrap();
        assert!(old.claude_state.is_none());
    }

    /// #2061 T255: each JSON example of contracts/plan-usage-ws.md parses and serializes exactly.
    #[test]
    fn the_plan_usage_contract_round_trips() {
        let value = json!({"id":1,"type":"get_plan_usage","daemon":"d1"});
        let request: ClientRequest = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), value);
        assert_eq!(request.body.daemon(), Some("d1"));
        round_trips_server(json!({"id":1,"type":"plan_usage"}));
        round_trips_server(json!({"id":2,"type":"plan_usage","usage":{"windows":[
            {"key":"five_hour","name":"5-hour","used_tenths":420,"resets_at":1_800_000_000},
            {"key":"seven_day","name":"Weekly","used_tenths":835}],
            "headline":1,"warn_percent":80,"obtained_at":1_799_990_000}}));
    }

    /// #2061 T260: each JSON example of contracts/prompt-prefill-ws.md parses and serializes
    /// exactly.
    #[test]
    fn the_prompt_prefill_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"render_prompt_template","daemon":"d1","project":"p1","location":"p1#fix-42_crash","issue_title":"Crash"}),
            json!({"id":2,"type":"render_prompt_template","daemon":"d1","project":"p1","location":"p1#spike"}),
            json!({"id":3,"type":"create_session","daemon":"d1","project":"p1","location":"p1#spike","kind":{"provider":"claude_code"},"prompt":"Fix #42"}),
        ] {
            let request: ClientRequest = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"));
        }
        round_trips_server(json!({"id":1,"type":"rendered_prompt","text":"Fix #42 Crash"}));
        round_trips_server(json!({"id":2,"type":"rendered_prompt"}));
    }

    /// #2061 T093: each JSON example of contracts/settings-ws.md parses and serializes exactly.
    #[test]
    fn the_settings_contract_round_trips() {
        for value in [
            json!({"id":1,"type":"get_settings","daemon":"d1"}),
            json!({"id":2,"type":"update_settings","daemon":"d1","pull_requests":true}),
            json!({"id":3,"type":"update_settings","daemon":"d1","github_issues":false,
                "jira":true,"worktree_guard":true,
                "save_terminal_history":true}),
            json!({"id":5,"type":"update_settings","daemon":"d1",
                "default_prompt_template":"Fix {issue}: {issue_title}"}),
            json!({"id":6,"type":"update_settings","daemon":"d1","default_prompt_template":""}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"), "{value}");
        }
        round_trips_server(json!({"id":7,"type":"error","code":"refused",
            "reason":"unknown_placeholder","message":"Unknown placeholder {issu}; valid: {issue}, \
            {issue_title}, {issue_body}, {branch}, {type}, {name}"}));
        round_trips_server(
            json!({"id":1,"type":"settings","settings":{"pull_requests":false,
            "github_issues":true,"jira":false,"worktree_guard":true,
            "save_terminal_history":false,"default_provider":"claude_code",
            "default_prompt_template":"","env_include_enabled":true,
            "env_include_script_path":"/home/u/.bashrc","env_include_timeout_secs":10}}),
        );
        let value = json!({"id":4,"type":"update_settings","daemon":"d1",
            "env_include_enabled":false,"env_include_script_path":"/home/u/.profile",
            "env_include_timeout_secs":30});
        let request: ClientRequest =
            serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert_eq!(serde_json::to_value(&request).unwrap(), value);
    }

    /// #2061 T097: each M5c2 JSON example of contracts/settings-ws.md parses and serializes
    /// exactly, and a token does not print in `Debug`.
    #[test]
    fn the_settings_write_contract_round_trips() {
        for value in [
            json!({"id":4,"type":"get_jira_token","daemon":"d1","project":"d1:p1"}),
            json!({"id":5,"type":"set_jira_token","daemon":"d1","project":"d1:p1",
                "token":"ATATT3x"}),
            json!({"id":6,"type":"set_jira_token","daemon":"d1","project":"d1:p1","token":null}),
            json!({"id":7,"type":"get_label_mapping","daemon":"d1"}),
            json!({"id":8,"type":"set_label_mapping","daemon":"d1","entries":[
                {"label":"bug","type":"fix"},{"label":"feature","type":"feat"}]}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"), "{value}");
            assert!(!format!("{request:?}").contains("ATATT3x"), "{value}");
        }
        round_trips_server(json!({"id":5,"type":"jira_token","saved":true}));
        for value in [
            json!({"id":9,"type":"get_github_tokens","daemon":"d1"}),
            json!({"id":10,"type":"set_github_tokens","daemon":"d1","enabled":true}),
            json!({"id":11,"type":"set_github_token","daemon":"d1","token":"github_pat_x1"}),
            json!({"id":12,"type":"set_github_token","daemon":"d1","token":null}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), Some("d1"), "{value}");
            assert!(!format!("{request:?}").contains("github_pat_x1"), "{value}");
        }
        round_trips_server(json!({"id":11,"type":"github_tokens","enabled":true,"saved":false}));
        for value in [
            json!({"id":20,"type":"list_github_tokens"}),
            json!({"id":21,"type":"add_github_token","name":"acme","value":"github_pat_x2",
                "owner":"acme-org"}),
            json!({"id":22,"type":"add_github_token","name":"b","value":"github_pat_x2"}),
            json!({"id":23,"type":"replace_github_token","token":"t1","value":"github_pat_x2"}),
            json!({"id":24,"type":"remove_github_token","token":"t1","confirm":true}),
            json!({"id":25,"type":"remove_github_token","token":"t1"}),
            json!({"id":26,"type":"map_project_token","project":"remote:github.com/a/b",
                "token":null}),
        ] {
            let request: ClientRequest =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), value);
            assert_eq!(request.body.daemon(), None, "{value}");
            assert!(!format!("{request:?}").contains("github_pat_x2"), "{value}");
        }
        round_trips_server(json!({"id":20,"type":"github_token_list","tokens":[
            {"id":"t1","name":"acme","owner":"acme-org","saved":true,
             "mapped_projects":["remote:github.com/acme/app"]},
            {"id":"t2","name":"b","saved":false,"mapped_projects":[]}]}));
        round_trips_server(json!({"id":25,"type":"confirm_required","projects":["remote:x/y"]}));
        round_trips_server(json!({"id":26,"type":"error","code":"duplicate_name",
            "message":"m"}));
        round_trips_server(
            json!({"id":15,"type":"review","sending":false,"comments":[],"marks":[]}),
        );
        round_trips_server(json!({"id":16,"type":"review","sending":true,"comments":[
            {"id":"7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b","path":"b.rs","side":"old","start":3,
             "end":4,"quote":["a","b"],"text":"why?","status":"answered","reply":"not needed",
             "pr":12},
            {"id":"8f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b","path":"c.rs","side":"new","start":1,
             "end":1,"quote":["x"],"text":"fix","status":"draft"}],"marks":[
            {"path":"b.rs","current":true},{"path":"c.rs","current":false},
            {"path":"d.rs","pr":12}]}));
        round_trips_server(json!({"id":8,"type":"label_mapping","entries":[
            {"label":"bug","type":"fix"},{"label":"feature","type":"feat"}]}));
    }

    #[test]
    fn a_session_row_carries_its_display_name_and_exit_status_only_when_set() {
        let row = json!({"id":"s1","location_id":"l1","name":"claude","kind":"terminal",
            "state":"stopped","reachable":true,"display_name":"fix login","exit_status":1});
        let session: Session = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(
            (session.display_name.as_deref(), session.exit_status),
            (Some("fix login"), Some(1))
        );
        assert_eq!(serde_json::to_value(&session).unwrap(), row);
        let plain = json!({"id":"s1","location_id":"l1","name":"claude","kind":"terminal",
            "state":"idle","reachable":true});
        let session: Session = serde_json::from_value(plain.clone()).unwrap();
        assert_eq!(serde_json::to_value(&session).unwrap(), plain);
        let effort = json!({"id":"s1","location_id":"l1","name":"claude","kind":"structured",
            "effort":"high","state":"idle","reachable":true});
        let session: Session = serde_json::from_value(effort.clone()).unwrap();
        assert_eq!(session.effort.as_deref(), Some("high"));
        assert_eq!(serde_json::to_value(&session).unwrap(), effort);
    }

    #[test]
    fn content_text_is_cut_at_64_kib_on_a_character_boundary() {
        let short = ContentEntry::new(1, Role::User, EntryKind::Text, "hi".into());
        assert!(!short.truncated);
        let long = ContentEntry::new(1, Role::User, EntryKind::Text, "é".repeat(MAX_ENTRY_TEXT));
        assert!(long.truncated);
        assert!(long.text.len() <= MAX_ENTRY_TEXT);
        assert!(long.text.len() > MAX_ENTRY_TEXT - 2);
    }

    /// #2351 T005: a session's commands on the wire (contracts/commands-ws.md).
    #[test]
    fn the_session_commands_contract_round_trips() {
        let opened = json!({"id":4,"type":"transcript_opened","session":"s9","entries":[],
        "commands_seq":12,"commands":[
            {"name":"greet","kind":"skill","description":"Say hello"},
            {"name":"review","kind":"skill","description":"Review the diff"},
            {"name":"review","kind":"custom","argument_hint":"<pr>"},
            {"name":"compact","kind":"built_in","description":"Clear history but keep a summary"},
            {"name":"config","kind":"built_in","aliases":["settings"],"terminal_only":"config"},
            {"name":"doctor","kind":"built_in","terminal_only":"cli"},
            {"name":"model","kind":"app","description":"Choose the model for this session"}
        ]});
        round_trips_server(opened);
        let push = json!({"type":"transcript_commands","session":"s9","seq":40,
            "commands":[{"name":"new-skill","kind":"skill"}]});
        round_trips_server(push.clone());
        let mut raw = push;
        raw["raw"] = json!(true);
        round_trips_server(raw);
    }

    #[test]
    fn an_open_without_a_list_has_neither_commands_nor_their_seq() {
        let msg: ServerMessage = serde_json::from_value(
            json!({"id":4,"type":"transcript_opened","session":"s9","entries":[]}),
        )
        .unwrap();
        let value = serde_json::to_value(&msg).unwrap();
        assert!(value.get("commands").is_none(), "{value}");
        assert!(value.get("commands_seq").is_none(), "{value}");
        assert!(value.get("models").is_none(), "{value}");
        assert!(value.get("resolved_model").is_none(), "{value}");
    }

    #[test]
    fn the_model_list_and_resolved_model_contract_round_trips() {
        let opened = json!({"id":4,"type":"transcript_opened","session":"s9","entries":[],
            "resolved_model":"claude-sonnet-5-5","models":[
            {"value":"default","display_name":"Default (recommended)","description":"Sonnet 5.5"},
            {"value":"opus"}]});
        round_trips_server(opened);
        let push = json!({"type":"transcript_models","session":"s9",
            "models":[{"value":"haiku"}],"resolved_model":"claude-haiku-5-5"});
        round_trips_server(push.clone());
        let mut raw = push;
        raw["raw"] = json!(true);
        round_trips_server(raw);
    }
}

/// #2451 (contracts/coordinator-api.md): the two coordinator requests and their answer.
#[cfg(test)]
mod coordinator_wire_tests {
    use serde_json::json;

    use super::*;

    fn request(value: serde_json::Value) -> ClientRequest {
        serde_json::from_value(value).expect("a request")
    }

    #[test]
    fn create_coordinator_is_the_contract_request() {
        let create = request(json!({"id": 1, "type": "create_coordinator", "name": "api",
            "projects": ["a", "b"]}));
        assert_eq!(
            create.body,
            RequestBody::CreateCoordinator {
                name: "api".into(),
                projects: vec!["a".into(), "b".into()],
                template: None,
                choices: None,
            }
        );
        assert_eq!(create.body.daemon(), None);
    }

    #[test]
    fn a_create_coordinator_with_a_template_is_accepted() {
        let create = request(json!({"id": 1, "type": "create_coordinator", "name": "api",
            "projects": [], "template": "default"}));
        assert!(matches!(
            create.body,
            RequestBody::CreateCoordinator { template: Some(ref t), .. } if t == "default"
        ));
    }

    #[test]
    fn set_coordinator_projects_is_the_contract_request() {
        let set = request(json!({"id": 2, "type": "set_coordinator_projects",
            "coordinator": "c1", "projects": ["a"]}));
        assert_eq!(
            set.body,
            RequestBody::SetCoordinatorProjects {
                coordinator: "c1".into(),
                projects: vec!["a".into()],
                confirm: None
            }
        );
        assert_eq!(set.body.daemon(), None);
    }

    #[test]
    fn the_answer_is_a_coordinator_frame_with_id_name_and_projects() {
        let answer = ServerMessage::reply(
            1,
            ServerBody::Coordinator {
                coordinator: CoordinatorRow {
                    id: "c1".into(),
                    name: "api".into(),
                    projects: vec!["a".into(), "b".into()],
                    choices: Default::default(),
                    auto_fix: true,
                    settings: None,
                },
            },
        );
        assert_eq!(
            serde_json::to_value(&answer).unwrap(),
            json!({"id": 1, "type": "coordinator",
                "coordinator": {"id": "c1", "name": "api", "projects": ["a", "b"],
                    "choices": {"model": null, "effort": null, "worker_model": null,
                        "worker_effort": null}, "auto_fix": true}})
        );
    }

    /// #2460 (contracts/coordinator-api.md): the three runtime requests and their answer, which
    /// names no daemon (SC-006).
    #[test]
    fn the_runtime_requests_and_answer_are_the_contract_frames() {
        assert_eq!(
            request(
                json!({"id": 3, "type": "start_coordinator_session", "coordinator": "c1",
                "daemon": "d1"})
            )
            .body,
            RequestBody::StartCoordinatorSession {
                coordinator: "c1".into(),
                daemon: Some("d1".into())
            }
        );
        assert_eq!(
            request(json!({"id": 4, "type": "remove_coordinator", "coordinator": "c1"})).body,
            RequestBody::RemoveCoordinator {
                coordinator: "c1".into(),
                accept_loss: None,
            }
        );
        assert_eq!(
            request(
                json!({"id": 4, "type": "remove_coordinator", "coordinator": "c1",
                "accept_loss": ["u1"]})
            )
            .body,
            RequestBody::RemoveCoordinator {
                coordinator: "c1".into(),
                accept_loss: Some(vec!["u1".into()]),
            }
        );
        assert_eq!(
            request(json!({"id": 6, "type": "discard_worker_pod", "unit": "u1"})).body,
            RequestBody::DiscardWorkerPod {
                unit: "u1".into(),
                seen: String::new(),
            }
        );
        assert_eq!(
            request(json!({"id": 7, "type": "start_worker_session", "unit": "u1"})).body,
            RequestBody::StartWorkerSession { unit: "u1".into() }
        );
        assert_eq!(
            request(json!({"id": 5, "type": "get_coordinator_runtime", "coordinator": "c1"})).body,
            RequestBody::GetCoordinatorRuntime {
                coordinator: "c1".into()
            }
        );
        let answer = ServerMessage::reply(
            3,
            ServerBody::CoordinatorRuntime {
                runtime: CoordinatorRuntimeView {
                    coordinator: "c1".into(),
                    name: "api".into(),
                    placement: "none".into(),
                    state: "running".into(),
                    cause: None,
                    cause_detail: None,
                    attempts: 0,
                    session: Some("s1".into()),
                    briefing: Some("You are".into()),
                    backup: None,
                },
            },
        );
        assert_eq!(
            serde_json::to_value(&answer).unwrap(),
            json!({"id": 3, "type": "coordinator_runtime", "runtime": {"coordinator": "c1",
                "name": "api", "placement": "none", "state": "running", "attempts": 0,
                "session": "s1", "briefing": "You are"}})
        );
    }

    /// #2460 M4 (contracts/coordinator-api.md): the backup's head, size, time and cause, never
    /// its bytes.
    #[test]
    fn a_runtime_view_carries_its_backup_without_bytes() {
        let view = CoordinatorRuntimeView {
            coordinator: "c1".into(),
            name: "api".into(),
            placement: "dedicated".into(),
            state: "running".into(),
            cause: None,
            cause_detail: None,
            attempts: 0,
            session: None,
            briefing: None,
            backup: Some(CoordinatorBackupView {
                head: "abc".into(),
                size: 1234,
                received_at: 1_700_000_000,
                cause: Some("coordinator.backup.over_cap".into()),
            }),
        };
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(
            json["backup"],
            json!({"head": "abc", "size": 1234, "received_at": 1_700_000_000_i64,
                "cause": "coordinator.backup.over_cap"})
        );
        assert_eq!(
            serde_json::from_value::<CoordinatorRuntimeView>(json).unwrap(),
            view
        );
    }
}
