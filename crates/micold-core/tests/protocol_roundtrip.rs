//! T012 — wire round-trip fidelity (contracts/messages.md, protocol.md §3).
//!
//! Every `ClientMsg`/`DaemonMsg` round-trips under JSON (the control plane), every grid type
//! round-trips under `postcard` (the grid plane), and a `GridFrame` survives encode→decode
//! byte-identical with its wide-char spacer and zerowidth marks intact.

use std::path::PathBuf;

use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::sessions::attention::{NotificationKind, NotificationKinds};
use micold_core::sessions::cli_reason::SpawnEnv;
use micold_core::sessions::occupancy::ExistingSession;
use micold_core::workspaces::attach::{
    AttachItem, AttachOutcome, AttachResult, AttachTarget, DiscoveryNote, DiscoveryReport,
    RefuseReason, ResumableSession, ResumableStatus, SkipReason, UnresumableReason,
};
use micold_core::workspaces::git::GitRemote;

use micold_core::platform::protocol::envelope::{
    Encoding, EnvelopeError, EnvelopeHeader, Kind, HEADER_LEN,
};
use micold_core::platform::protocol::grid::{
    CellExtras, GridFrame, LineId, StyleRun, WireColor, WireCursor, WireCursorShape, WireLine,
    WireStyle,
};
use micold_core::platform::protocol::messages::{
    ActivitySignal, BranchContainment, CatalogSnapshot, ClientIdentity, ClientInstance, ClientMsg,
    ConfirmOperation, DaemonMsg, DaemonSettings, ErrorKind, ExitStatus, LogEntry, LogSink,
    MergedBranchQuery, OperationResult, ProjectSnapshot, RefusalReason, SessionProcess,
    SessionSummary, ShellOpenFailure, TerminalRef, WireLifecycle, WorktreeSnapshot, WorktreeStatus,
};
use micold_core::platform::protocol::messages::{AdoptParent, SessionDefinition};
use micold_core::platform::protocol::messages::{
    ChangeBase, ChangeBaseUnknown, ChangeFileDiff, ChangeHunk, ChangeLine, ChangeLineKind,
    ChangeStatus, ChangedFile, PrSend,
};
use micold_core::platform::protocol::messages::{
    PermissionRequest, PromptChoice, PromptId, QuestionAnswer, Resolution, WithdrawReason,
};
use micold_core::platform::protocol::messages::{
    StartupOnFailure, StartupRunPolicy, StartupScriptForm, StartupScriptSource,
};
use micold_core::platform::theme::ColorScheme;
use micold_core::review::pull_request::BranchPrState;
use micold_core::sessions::session::PermissionMode;
use micold_core::sessions::session::{AiCli, SessionId, SessionLabel, ShellInstanceId};
use micold_core::sessions::structured::permission::{Question, QuestionOption, RequestKind};
use micold_core::workspaces::worktree::{CreateMode, CreateStage};
use uuid::Uuid;

fn sid() -> SessionId {
    SessionId::from_uuid(Uuid::from_u128(0x1234_5678_9abc_def0_1122_3344_5566_7788))
}

/// #1524 (T016a, contract §5): the daemon's `config` diagnostic section.
fn config_status() -> micold_core::platform::protocol::messages::ConfigStatus {
    micold_core::platform::protocol::messages::ConfigStatus {
        path: PathBuf::from("/run/micold/config/daemon.toml"),
        schema: 1,
        kind: "container".into(),
        applied_hash: "ab12".repeat(16),
        resolved: "daemon: sandbox (container)\n".into(),
        restart_needed: true,
        changed_restart_keys: vec!["daemon.log".into()],
        last_error: Some("daemon.toml:3:1: unknown key".into()),
        startup: Some(micold_core::platform::protocol::messages::StartupReport {
            outcome: micold_core::platform::protocol::messages::StartupOutcome::Failed,
            reason: Some(micold_core::platform::protocol::messages::StartupReason::Exit(1)),
            tail: vec!["oops".into()],
            finished_at_secs: 1_700_000_000,
        }),
        tokens: vec![micold_core::platform::protocol::messages::TokenReach {
            name: "work".into(),
            repos: vec!["acme/*".into()],
        }],
        ai_cli_tokens: vec![
            micold_core::platform::protocol::messages::AiCliTokenExpiry {
                cli: "claude_code".into(),
                expires_at_secs: 1_700_500_000,
            },
        ],
        ai_cli_sign_ins: vec![
            micold_core::platform::protocol::messages::AiCliTokenExpiry {
                cli: "codex".into(),
                expires_at_secs: 1_800_000_000,
            },
        ],
    }
}

fn json_roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let bytes = serde_json::to_vec(value).expect("json encode");
    let back: T = serde_json::from_slice(&bytes).expect("json decode");
    assert_eq!(&back, value, "json round-trip mismatch");
}

fn postcard_roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let bytes = postcard::to_stdvec(value).expect("postcard encode");
    let back: T = postcard::from_bytes(&bytes).expect("postcard decode");
    assert_eq!(&back, value, "postcard round-trip mismatch");
}

pub(crate) fn peer_identity() -> micold_core::workspaces::project_identity::ProjectIdentity {
    micold_core::workspaces::project_identity::ProjectIdentity::new("remote:github.com/o/r")
        .unwrap()
}

fn peer_list() -> micold_core::platform::mcp::peer::PeerOp {
    micold_core::platform::mcp::peer::PeerOp::List {
        kind: micold_core::platform::protocol::routing::ListKind::Sessions,
    }
}

pub(crate) fn sample_client_msgs() -> Vec<ClientMsg> {
    vec![
        ClientMsg::PeerCall {
            req: 4,
            identity: peer_identity(),
            call: peer_list(),
        },
        ClientMsg::CoordinatorCall {
            req: 6,
            session: "s1".into(),
            tool: "create_worktree".into(),
            args: r#"{"project":"p","branch":"b"}"#.into(),
        },
        ClientMsg::PeerServe {
            req: 5,
            caller_daemon: micold_core::platform::protocol::routing::WireDaemonId::new("laptop")
                .unwrap(),
            identity: peer_identity(),
            call: micold_core::platform::mcp::peer::PeerOp::ListResumable,
        },
        ClientMsg::RepoClone {
            url: "git@github.com:acme/app.git".into(),
            dest: "/data/repos/app-1a2b3c4d".into(),
        },
        ClientMsg::Hello {
            protocol_version: 1,
            schema_hash: [7u8; 32],
            client_build: "client-abc".into(),
            client_instance: micold_core::platform::protocol::messages::ClientInstance::current(),
            client_package_version: "0.4.0".into(),
            // Feature 027. `Some` here on purpose: an `Option` that is only ever encoded as `None`
            // in the round-trip sample would not prove the token survives the wire.
            auth_token: Some(
                micold_core::platform::protocol::messages::PresentedToken::new("a".repeat(64)),
            ),
            client_fingerprint: "b7f3a1c9".into(),
            require_fingerprint_match: true,
        },
        ClientMsg::Attach {
            project: PathBuf::from("/repo"),
            force: true,
        },
        ClientMsg::Detach {
            project: PathBuf::from("/repo"),
        },
        ClientMsg::Goodbye,
        // #2383: asking for the memory state.
        ClientMsg::MemoryRequest,
        // #1952: asking for a Claude state check.
        ClientMsg::ClaudeStateRefresh,
        // `006` BUG-007: both schemes, so neither is the only value the codec ever sees.
        ClientMsg::TerminalColorScheme {
            scheme: ColorScheme::Dark,
        },
        ClientMsg::TerminalColorScheme {
            scheme: ColorScheme::Light,
        },
        // Feature 039, W1.1: a session in view, nothing in view, and a window without focus.
        ClientMsg::WindowView {
            focused: true,
            in_view: Some(sid()),
        },
        ClientMsg::WindowView {
            focused: true,
            in_view: None,
        },
        ClientMsg::WindowView {
            focused: false,
            in_view: None,
        },
        ClientMsg::SessionInput {
            session: sid(),
            serial: 42,
            bytes: vec![0x1b, b'[', b'A'],
            process: None,
        },
        ClientMsg::SessionInput {
            session: sid(),
            serial: 43,
            bytes: vec![b'x'],
            process: Some(SessionProcess::Shell(ShellInstanceId(2))),
        },
        ClientMsg::SessionResize {
            session: sid(),
            cols: 120,
            rows: 40,
            process: None,
        },
        ClientMsg::SessionResize {
            session: sid(),
            cols: 80,
            rows: 24,
            process: Some(SessionProcess::Primary),
        },
        ClientMsg::SetViewedTerminals {
            project: PathBuf::from("/p"),
            terminals: vec![
                TerminalRef {
                    session: sid(),
                    process: SessionProcess::Primary,
                },
                TerminalRef {
                    session: sid(),
                    process: SessionProcess::Shell(ShellInstanceId(1)),
                },
            ],
        },
        ClientMsg::SetPaneLayout {
            project: PathBuf::from("/p"),
            layout: Some("{\"layout_version\":1}".into()),
        },
        ClientMsg::SetPaneLayout {
            project: PathBuf::from("/p"),
            layout: None,
        },
        ClientMsg::SessionStart {
            session: sid(),
            allow_additional_session: false,
        },
        ClientMsg::SessionStart {
            session: sid(),
            allow_additional_session: true,
        },
        ClientMsg::SessionRestart {
            session: sid(),
            allow_additional_session: false,
        },
        ClientMsg::SessionRestart {
            session: sid(),
            allow_additional_session: true,
        },
        ClientMsg::SessionStop { session: sid() },
        ClientMsg::SessionKill { session: sid() },
        ClientMsg::SessionInterrupt { session: sid() },
        ClientMsg::SessionAttachProcess {
            session: sid(),
            process: micold_core::platform::protocol::messages::SessionProcess::Shell(
                micold_core::sessions::session::ShellInstanceId(3),
            ),
        },
        ClientMsg::SessionOpenShell {
            session: sid(),
            instance: micold_core::sessions::session::ShellInstanceId(3),
        },
        ClientMsg::SessionCloseShell {
            session: sid(),
            instance: micold_core::sessions::session::ShellInstanceId(3),
        },
        ClientMsg::SessionRestartShell {
            session: sid(),
            instance: micold_core::sessions::session::ShellInstanceId(3),
        },
        ClientMsg::SetViewedSession {
            project: PathBuf::from("/repo"),
            session: Some(sid()),
        },
        ClientMsg::ScrollbackRequest {
            session: sid(),
            req: 9,
            ranges: vec![LineId(10)..LineId(20), LineId(100)..LineId(150)],
        },
        ClientMsg::ProjectAdd {
            req: 1,
            path: PathBuf::from("/a"),
        },
        ClientMsg::ProjectAddUrl {
            req: 1,
            url: "https://github.com/o/r".into(),
        },
        ClientMsg::ProjectActivate {
            req: 1,
            path: PathBuf::from("/a"),
        },
        ClientMsg::ProjectRemove {
            req: 2,
            path: PathBuf::from("/a"),
        },
        ClientMsg::ProjectRename {
            req: 3,
            path: PathBuf::from("/a"),
            display_name: "Alpha".into(),
        },
        ClientMsg::WorktreeCreate {
            req: 4,
            project: PathBuf::from("/a"),
            branch: "feat/x".into(),
            dir_name: "feat-x".into(),
            mode: CreateMode::NewBranch,
            session: None,
        },
        // Feature 776: a definition travels whole.
        ClientMsg::WorktreeCreate {
            req: 40,
            project: PathBuf::from("/a"),
            branch: "feat/x".into(),
            dir_name: "feat-x".into(),
            mode: CreateMode::NewBranch,
            session: Some(SessionDefinition {
                ai_cli: AiCli::ClaudeCode,
                prompt: Some("fix it".into()),
            }),
        },
        // Feature 016: the non-default modes and both read-only branch queries must survive the
        // wire too — `TrackRemote` carries a payload, so it is the interesting one.
        ClientMsg::WorktreeCreate {
            req: 41,
            project: PathBuf::from("/a"),
            branch: "feat/x".into(),
            dir_name: "feat-x".into(),
            mode: CreateMode::ReuseLocal,
            session: None,
        },
        ClientMsg::WorktreeCreate {
            req: 42,
            project: PathBuf::from("/a"),
            branch: "feat/x".into(),
            dir_name: "feat-x".into(),
            mode: CreateMode::TrackRemote {
                remote: "origin".into(),
            },
            session: None,
        },
        ClientMsg::BranchPreflight {
            req: 43,
            project: PathBuf::from("/a"),
            branch: "feat/x".into(),
            dir_name: "feat-x".into(),
        },
        ClientMsg::BranchList {
            req: 44,
            project: PathBuf::from("/a"),
        },
        ClientMsg::RemoteList {
            req: 45,
            project: PathBuf::from("/a"),
        },
        // #2061 M4c1: the GitHub reads, listed and searched.
        ClientMsg::IssueList {
            req: 145,
            project: PathBuf::from("/a"),
            search: None,
        },
        ClientMsg::IssueList {
            req: 146,
            project: PathBuf::from("/a"),
            search: Some("login bug".into()),
        },
        ClientMsg::ReviewStatus {
            req: 147,
            project: PathBuf::from("/a"),
        },
        // #2098: the changes reads, for a worktree and for the project root, with a rename.
        ClientMsg::ChangeList {
            req: 150,
            project: PathBuf::from("/a"),
            worktree: Some("fix-12-login".into()),
        },
        ClientMsg::ChangeList {
            req: 151,
            project: PathBuf::from("/a"),
            worktree: None,
        },
        ClientMsg::ChangeDiff {
            req: 152,
            project: PathBuf::from("/a"),
            worktree: Some("fix-12-login".into()),
            path: "src/new name.rs".into(),
            from: Some("src/old.rs".into()),
            force_large: true,
        },
        ClientMsg::ChangeDiff {
            req: 153,
            project: PathBuf::from("/a"),
            worktree: None,
            path: "a.rs".into(),
            from: None,
            force_large: false,
        },
        // #2061 M5e3: a location's change ids.
        ClientMsg::ChangeIds {
            req: 172,
            project: PathBuf::from("/a"),
            worktree: Some("fix-12-login".into()),
        },
        ClientMsg::ChangeIds {
            req: 173,
            project: PathBuf::from("/a"),
            worktree: None,
        },
        // #2061 M5e6a: a pull request's head and one file's diff.
        ClientMsg::PrHead {
            req: 175,
            project: PathBuf::from("/a"),
            worktree: "wt".into(),
            number: 2061,
        },
        ClientMsg::PrFileDiff {
            req: 176,
            project: PathBuf::from("/a"),
            worktree: "wt".into(),
            number: 2061,
            path: "src/a.rs".into(),
            force_large: true,
        },
        // #2061 M5e4: a pull request's files.
        ClientMsg::PrChanges {
            req: 174,
            project: PathBuf::from("/a"),
            number: 2061,
        },
        // #2061 M5e: an entry's review comments and marks, read without attaching.
        ClientMsg::ReviewRead {
            req: 170,
            project: PathBuf::from("/a"),
            worktree_dir: "fix-12-login".into(),
        },
        ClientMsg::ReviewRead {
            req: 171,
            project: PathBuf::from("/a"),
            worktree_dir: String::new(),
        },
        // #2061 M4c3: the Jira reads, listed and searched.
        ClientMsg::TicketList {
            req: 148,
            project: PathBuf::from("/a"),
            search: None,
        },
        ClientMsg::TicketList {
            req: 149,
            project: PathBuf::from("/a"),
            search: Some("ABC-7".into()),
        },
        // #2061 M5c2: the Jira token and the label mapping.
        ClientMsg::JiraTokenState {
            req: 150,
            project: PathBuf::from("/a"),
        },
        ClientMsg::JiraTokenSet {
            req: 151,
            project: PathBuf::from("/a"),
            token: Some(micold_core::platform::protocol::messages::SecretText::new(
                "ATATT3x",
            )),
        },
        ClientMsg::JiraTokenSet {
            req: 152,
            project: PathBuf::from("/a"),
            token: None,
        },
        // #2061 M5d2: the GitHub tokens opt-in and token.
        ClientMsg::GithubTokensState { req: 160 },
        ClientMsg::GithubTokensEnable {
            req: 161,
            enabled: true,
        },
        ClientMsg::GithubTokenSet {
            req: 162,
            token: Some(micold_core::platform::protocol::messages::SecretText::new(
                "github_pat_x",
            )),
        },
        ClientMsg::GithubTokenSet {
            req: 163,
            token: None,
        },
        // #2061 M6a3b: the start script read and write, inline and by path, and its removal.
        ClientMsg::StartupScriptGet { req: 170 },
        ClientMsg::StartupScriptSet {
            req: 171,
            script: Some(startup_form(StartupScriptSource::Inline(
                "echo hi\n".into(),
            ))),
        },
        ClientMsg::StartupScriptSet {
            req: 172,
            script: Some(StartupScriptForm {
                shell: None,
                timeout_secs: None,
                ..startup_form(StartupScriptSource::File("/srv/start.sh".into()))
            }),
        },
        ClientMsg::StartupScriptSet {
            req: 173,
            script: None,
        },
        ClientMsg::LabelMappingGet { req: 153 },
        ClientMsg::LabelMappingSet {
            req: 154,
            entries: micold_core::trackers::issue_types::default_mapping(),
        },
        // Feature 040 (FR-015): one query per merged branch, and the form with none.
        ClientMsg::MergedBranchCheck {
            req: 46,
            project: PathBuf::from("/a"),
            checks: merged_branch_queries(),
        },
        ClientMsg::MergedBranchCheck {
            req: 47,
            project: PathBuf::from("/a"),
            checks: vec![],
        },
        ClientMsg::WorktreeDelete {
            req: 5,
            project: PathBuf::from("/a"),
            dir_name: "feat-x".into(),
            stop_sessions: false,
            delete_branch: true,
        },
        ClientMsg::WorktreeRename {
            req: 6,
            project: PathBuf::from("/a"),
            dir_name: "feat-x".into(),
            display_name: "X".into(),
        },
        // Feature 029: the user-initiated re-read. Correlated like the read-only RPCs above,
        // because its reply is the only thing that ends the button's busy state (029 FR-007).
        ClientMsg::WorktreeRefresh {
            req: 45,
            project: PathBuf::from("/a"),
        },
        // #1475: the aliases of github.com the user's machine resolved, and none.
        ClientMsg::SshHostAliases {
            github_hosts: vec!["github-micold".into(), "gh-work".into()],
        },
        ClientMsg::SshHostAliases {
            github_hosts: Vec::new(),
        },
        // Feature 582 (T003): the attach messages, with both item kinds on the wire.
        ClientMsg::AttachDiscover {
            req: 82,
            project: PathBuf::from("/a"),
        },
        ClientMsg::AttachApply {
            req: 83,
            project: PathBuf::from("/a"),
            targets: vec![
                AttachItem::Session {
                    id: Uuid::nil(),
                    replace: true,
                    allow_additional_session: false,
                },
                AttachItem::Session {
                    id: Uuid::nil(),
                    replace: false,
                    allow_additional_session: true,
                },
            ],
        },
        ClientMsg::SessionCreate {
            req: 7,
            project: PathBuf::from("/a"),
            worktree_dir: "feat-x".into(),
            provider: AiCli::ClaudeCode,
            kind: Default::default(),
            permission_mode: Default::default(),
            first_prompt: None,
            allow_additional_session: false,
            model: Default::default(),
            effort: Default::default(),
        },
        // The same message on the second provider (feature 026, T021). Both variants ride the
        // wire, not just the default one — an encoding that only ever saw `ClaudeCode` would
        // round-trip fine and still lose `Copilot`.
        ClientMsg::SessionCreate {
            req: 71,
            project: PathBuf::from("/a"),
            worktree_dir: "feat-y".into(),
            provider: AiCli::Copilot,
            kind: Default::default(),
            permission_mode: Default::default(),
            first_prompt: None,
            allow_additional_session: true,
            model: Default::default(),
            effort: Default::default(),
        },
        ClientMsg::SessionDelete {
            req: 8,
            session: sid(),
        },
        ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 9,
            scrollback_lines: Some(50_000),
            env_include_enabled: Some(false),
            env_include_script_path: Some("/custom/rc".into()),
            env_include_timeout_secs: Some(20),
            default_ai_cli: Some(AiCli::Copilot),
            pi_activity_component: Some(false),
            save_terminal_history: Some(false),
            // Feature 034 (FR-004): turning the binding off must cross the wire as `false`.
            tool_server_enabled: Some(false),
            // Feature 034 (FR-016): the option crosses the wire as the value chosen.
            cross_session_access: Some(CrossSessionAccess::ConfirmEachSend),
            default_prompt_template: None,
            pr_status_enabled: Some(true),
            // Feature 1210 (FR-008): turning the guard off must cross the wire as `false`.
            worktree_guard_enabled: Some(false),
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: Some(false),
            jira_base_url: None,
            desktop_notifications: Some(false),
            // Feature 613 (W5.4, W5.6): the whole set of kinds, and the threshold in seconds.
            notification_kinds: Some(NotificationKinds {
                needs_permission: false,
                session_error: true,
                long_task_finished: false,
                turn_finished: true,
            }),
            long_task_threshold_secs: Some(20),
            diff_layout: None,
        },
        // And the "leave it unchanged" form, which is what every settings save that is not about
        // the AI CLI sends.
        ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 91,
            scrollback_lines: Some(50_000),
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            pi_activity_component: None,
            save_terminal_history: None,
            tool_server_enabled: None,
            cross_session_access: None,
            default_prompt_template: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: None,
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: None,
        },
        ClientMsg::LogLocationRequest { req: 10 },
        ClientMsg::ConfigRequest { req: 13 },
        ClientMsg::RecentErrorsRequest { req: 11, limit: 20 },
        ClientMsg::SetLogLevel {
            req: 12,
            directives: "micold_daemon=debug".into(),
        },
        ClientMsg::TurnInterrupt {
            session: sid(),
            turn: micold_core::sessions::structured::TurnId(9),
        },
        ClientMsg::QueueEdit {
            req: 90,
            session: sid(),
            entry: micold_core::sessions::structured::QueueEntryId(1),
            text: "edited".into(),
            keep: vec![1],
        },
        ClientMsg::QueueRemove {
            req: 91,
            session: sid(),
            entry: micold_core::sessions::structured::QueueEntryId(2),
        },
        ClientMsg::QueueTake {
            req: 92,
            session: sid(),
            entry: micold_core::sessions::structured::QueueEntryId(3),
        },
        ClientMsg::QueueRelease {
            req: 93,
            session: sid(),
        },
        ClientMsg::Ping { nonce: 0xdead_beef },
        ClientMsg::LinkPong { nonce: 0xfeed },
        ClientMsg::LinkAck {
            conn: micold_core::platform::protocol::routing::ConnectionId(3),
            seq: 41,
        },
        ClientMsg::RenewRequest {
            csr_pem: "-----BEGIN CERTIFICATE REQUEST-----".into(),
        },
        // Feature 034 M5 (FR-014): a window's answer to an agent's destructive request.
        ClientMsg::ConfirmationAnswer { id: 7, allow: true },
        ClientMsg::ConfirmationAnswer {
            id: 8,
            allow: false,
        },
    ]
}

fn sample_summary() -> SessionSummary {
    SessionSummary {
        daemon: Default::default(),
        id: sid(),
        worktree_dir: Some("feat-x".into()),
        provider: AiCli::Copilot,
        kind: Default::default(),
        // Not the default, so a field that never encoded would read back `Default` (#942).
        permission_mode: PermissionMode::AcceptEdits,
        model: micold_core::sessions::structured::model::ModelChoice::Named(
            micold_core::sessions::structured::model::ModelName::parse("haiku").unwrap(),
        ),
        effort: micold_core::sessions::structured::effort::EffortChoice::Level(
            micold_core::sessions::structured::effort::EffortLevel::parse("high").unwrap(),
        ),
        // `true` on purpose: a field that never encoded would read back `false` (#2206).
        auto_unavailable: true,
        env_received: Vec::new(),
        binding_notice: None,
        // `true` on purpose, as above (#2383).
        lost_to_oom: true,
        context_tokens: None,
        last_activity_at: None,
        compactions: 0,
        reported_model: None,
        title: SessionLabel::Named("Fix login".into()),
        lifecycle: WireLifecycle::Failed {
            reason: "crash loop".into(),
            attempts: 3,
        },
        activity: ActivitySignal::AwaitingInput,
        // Non-zero on purpose: a summary for a session the daemon has already accepted input for is
        // the case that matters (FR-028a), and a zero here would let a dropped field round-trip.
        input_serial: 4_096,
        // Two, for the same reason: an empty vec would survive a field that never encoded
        // (`012` FR-008, BUG-003).
        live_shells: vec![ShellInstanceId(1), ShellInstanceId(7)],
        // Non-zero, as above: a field that never encoded would read back as `0` (feature 039).
        attention_seq: 5,
        // `true`, for the same reason: a field that never encoded would read back as `false`.
        unread: true,
        // Present on purpose: a field that never encoded would read back as `None` (feature 551).
        origin: Some(micold_core::sessions::origin::SessionOrigin {
            id: SessionId::from_uuid(Uuid::from_u128(0xabcd)),
            status: micold_core::sessions::origin::OriginStatus::Removed,
        }),
        // One run no default produces: a field that never encoded would read back empty (552).
        agents: vec![micold_core::sessions::agent_run::AgentRun {
            agent_id: "a15f822c8aa66a621".into(),
            agent_type: Some("Explore".into()),
            transcript: None,
            state: micold_core::sessions::agent_run::AgentRunState::Running,
            provider: AiCli::ClaudeCode,
        }],
        main: false,
        paused_on_user: false,
        hook_activity: None,
        interrupted_at: None,
        state_since: None,
    }
}

fn sample_catalog() -> CatalogSnapshot {
    CatalogSnapshot {
        schema_version: 1,
        last_active: Some(PathBuf::from("/a")),
        projects: vec![ProjectSnapshot {
            area: None,
            daemon: Default::default(),
            identity: Default::default(),
            pane_layout: Some("{\"layout_version\":1}".into()),
            github_repo: micold_core::trackers::github::GithubRepo::from_remote_url(
                "https://github.com/o/r",
            ),
            clone: Some(
                micold_core::platform::protocol::messages::CloneStateWire::Failed {
                    repo: "o/r".into(),
                    reason: micold_core::platform::protocol::messages::CloneReasonWire::DiskFull,
                },
            ),
            path: PathBuf::from("/a"),
            display_name: "Alpha".into(),
            is_git_repo: true,
            available: true,
            worktrees: vec![WorktreeSnapshot {
                parent: None,
                daemon: Default::default(),
                dir_name: "feat-x".into(),
                branch: Some("feat/x".into()),
                display_name: "X".into(),
                status: WorktreeStatus::Clean,
                path: PathBuf::from("/a/.claude/worktrees/feat-x"),
                included: false,
                parent_dir: None,
            }],
            sessions: vec![sample_summary()],
        }],
        // Empty here: the per-directory failures have their own round-trip test below (BUG-454).
        env_include_failures: Vec::new(),
    }
}

fn wide_char_line() -> WireLine {
    // A wide char (CJK '世') occupies two cells: the char cell + a spacer sentinel. An emoji with a
    // combining ZWJ sequence rides in `extras`.
    WireLine {
        id: LineId(3),
        text: "世\u{0}a".to_string(), // '世', WIDE_CHAR_SPACER sentinel, 'a'
        runs: vec![StyleRun { len: 3, style: 0 }],
        extras: vec![CellExtras {
            col: 2,
            zerowidth: vec!['\u{200d}', '\u{2764}'],
            hyperlink: Some(0),
        }],
        wrapped: true,
    }
}

pub(crate) fn sample_grid_frame() -> GridFrame {
    GridFrame {
        session: sid(),
        process: SessionProcess::Primary,
        seq: 7,
        generation: 2,
        full: true,
        viewport_top: LineId(0),
        oldest_available: LineId(-5),
        cols: 80,
        rows: 24,
        cursor: WireCursor {
            line: LineId(3),
            col: 4,
            shape: WireCursorShape::Beam,
            visible: true,
            blinking: false,
        },
        styles: vec![WireStyle {
            fg: WireColor::Rgb(200, 100, 50),
            bg: WireColor::Named(0),
            flags: 0b0000_0011,
            underline_color: Some(WireColor::Indexed(9)),
        }],
        hyperlinks: vec!["https://example.com".into()],
        lines: vec![wide_char_line()],
        mode: 0x0000_00ff,
        input_serial: Some(41),
    }
}

fn change_line(kind: ChangeLineKind, old: Option<u32>, new: Option<u32>, text: &str) -> ChangeLine {
    ChangeLine {
        kind,
        old,
        new,
        text: text.into(),
    }
}

/// #2098: a change list with one row of each status.
fn change_list_result(base: ChangeBase, counts: Option<(u32, u32)>) -> OperationResult {
    let file = |path: &str, status, untracked, binary| ChangedFile {
        path: path.into(),
        from: None,
        status,
        untracked,
        added: 4,
        removed: 1,
        binary,
        large: false,
    };
    let mut renamed = file("b.rs", ChangeStatus::Renamed, false, false);
    renamed.from = Some("a b.rs".into());
    OperationResult::ChangeList {
        branch: Some("fix/12-login".into()),
        base,
        ahead: counts.map(|(ahead, _)| ahead),
        behind: counts.map(|(_, behind)| behind),
        files: vec![
            file("a.rs", ChangeStatus::Added, false, false),
            renamed,
            file("c.rs", ChangeStatus::Modified, false, false),
            file("d.rs", ChangeStatus::Deleted, false, true),
            file("e.rs", ChangeStatus::ModeOnly, false, false),
            file("f.rs", ChangeStatus::Added, true, false),
        ],
        total: 1200,
        omitted: 1194,
    }
}

fn sample_daemon_msgs() -> Vec<DaemonMsg> {
    vec![
        DaemonMsg::Welcome {
            daemon_build: "daemon-abc".into(),
            catalog: sample_catalog(),
            settings: DaemonSettings {
                jira_enabled: false,
                jira_connections: Default::default(),
                github_issues_enabled: true,
                jira_base_urls: Default::default(),
                plan_usage_enabled: true,
                plan_usage_warn_percent: 80,
                scrollback_lines: 10_000,
                env_include_enabled: true,
                env_include_script_path: "/home/user/.bashrc".into(),
                env_include_timeout_secs: 10,
                default_ai_cli: AiCli::ClaudeCode,
                pi_activity_component: true,
                save_terminal_history: true,
                tool_server_enabled: true,
                cross_session_access: CrossSessionAccess::Auto,
                default_prompt_template: String::new(),
                pr_status_enabled: true,
                worktree_guard_enabled: true,
                desktop_notifications: true,
                notification_kinds: NotificationKinds {
                    turn_finished: true,
                    ..NotificationKinds::default()
                },
                long_task_threshold_secs: 120,
                diff_layout: Default::default(),
            },
            plan_usage: Some(sample_usage_reading()),
        },
        DaemonMsg::Refused {
            reason: RefusalReason::ProjectBusy {
                project: PathBuf::from("/a"),
                holder: ClientIdentity::new("other", ClientInstance::current()),
                since_secs: 120,
            },
        },
        // Feature 027's two refusals. `AuthRejected` is fieldless on purpose — a refusal that
        // described *how* wrong the token was would be an oracle for recovering it.
        DaemonMsg::Refused {
            reason: RefusalReason::AuthRejected,
        },
        DaemonMsg::Refused {
            reason: RefusalReason::StaleDevImage {
                client_fingerprint: "b7f3a1c9".into(),
                daemon_fingerprint: "0011223344556677".into(),
                image: "micold-daemon:dev".into(),
            },
        },
        DaemonMsg::Attached {
            project: PathBuf::from("/a"),
            sessions: vec![sample_summary()],
        },
        DaemonMsg::Displaced {
            project: PathBuf::from("/a"),
            by: ClientIdentity::new("other-client", ClientInstance::current()),
        },
        DaemonMsg::Pong { nonce: 5 },
        DaemonMsg::LinkPing { nonce: 6 },
        DaemonMsg::LinkAck {
            conn: micold_core::platform::protocol::routing::ConnectionId(4),
            seq: 9,
        },
        DaemonMsg::LinkResume {
            conns: vec![micold_core::platform::protocol::routing::ConnResume {
                conn: micold_core::platform::protocol::routing::ConnectionId(4),
                last_seq: 8,
            }],
        },
        DaemonMsg::StreamGap {
            frames: Some(3),
            bytes: Some(120),
        },
        DaemonMsg::StreamGap {
            frames: None,
            bytes: None,
        },
        DaemonMsg::RenewReply {
            certificate_pem: "-----BEGIN CERTIFICATE-----".into(),
            not_after: 1_800_000_000,
        },
        DaemonMsg::RenewRefused {
            error: "revoked".into(),
        },
        DaemonMsg::OperationProgress {
            req: 7,
            stage: CreateStage::CreatingWorktree,
            detail: None,
        },
        // The detail-carrying shape too (BUG-009, T123): a live line rides the same frame, so both
        // variants have to survive the round trip.
        DaemonMsg::OperationProgress {
            req: 7,
            stage: CreateStage::SettingUpSubmodules,
            detail: Some("Receiving objects:  47% (470/1000)".into()),
        },
        DaemonMsg::CatalogChanged {
            catalog: sample_catalog(),
        },
        DaemonMsg::SessionChanged {
            session: sid(),
            summary: sample_summary(),
        },
        DaemonMsg::SettingsChanged {
            settings: DaemonSettings {
                jira_enabled: false,
                jira_connections: Default::default(),
                github_issues_enabled: true,
                jira_base_urls: Default::default(),
                plan_usage_enabled: true,
                plan_usage_warn_percent: 80,
                scrollback_lines: 1_000,
                env_include_enabled: false,
                env_include_script_path: String::new(),
                env_include_timeout_secs: 5,
                default_ai_cli: AiCli::Pi,
                pi_activity_component: false,
                save_terminal_history: false,
                tool_server_enabled: false,
                cross_session_access: CrossSessionAccess::Off,
                default_prompt_template: String::new(),
                pr_status_enabled: false,
                worktree_guard_enabled: false,
                desktop_notifications: true,
                notification_kinds: NotificationKinds {
                    turn_finished: true,
                    ..NotificationKinds::default()
                },
                long_task_threshold_secs: 120,
                diff_layout: Default::default(),
            },
        },
        DaemonMsg::SessionTitleChanged {
            session: sid(),
            title: Some("t".into()),
        },
        DaemonMsg::SessionBell { session: sid() },
        DaemonMsg::SessionExited {
            session: sid(),
            status: ExitStatus {
                code: Some(1),
                signal: None,
            },
            restarting: true,
        },
        DaemonMsg::ClipboardStore {
            session: sid(),
            content: "clip".into(),
        },
        // BUG-592 (feature 010): both refusal reasons.
        DaemonMsg::ShellOpenFailed {
            session: sid(),
            instance: ShellInstanceId(2),
            reason: ShellOpenFailure::WorkingDirMissing,
        },
        DaemonMsg::ShellOpenFailed {
            session: sid(),
            instance: ShellInstanceId(3),
            reason: ShellOpenFailure::Other("no such session in the catalog".into()),
        },
        DaemonMsg::ScrollbackResponse {
            session: sid(),
            req: 9,
            oldest_available: LineId(-5),
            newest: LineId(100),
            lines: vec![wide_char_line()],
            styles: vec![],
            hyperlinks: vec!["https://example.com".into()],
            more: true,
        },
        DaemonMsg::OperationOk {
            req: 7,
            result: OperationResult::SessionCreated { session: sid() },
        },
        // Feature 582 (T003): the discovery answer and the per-target attach results.
        DaemonMsg::AttachReport {
            req: 82,
            report: DiscoveryReport {
                sessions: vec![ResumableSession {
                    id: Uuid::nil(),
                    provider: AiCli::Pi,
                    title: Some("t".into()),
                    last_activity: std::time::UNIX_EPOCH + std::time::Duration::from_secs(5),
                    target: AttachTarget::Worktree {
                        dir_name: "w".into(),
                    },
                    status: ResumableStatus::Unresumable(UnresumableReason::NoLocation),
                }],
                notes: vec![DiscoveryNote {
                    provider: None,
                    path: Some(PathBuf::from("/x")),
                    reason: SkipReason::SandboxStoreNotReadable,
                }],
            },
        },
        DaemonMsg::OperationOk {
            req: 44,
            result: OperationResult::WorktreeCreated {
                dir_name: "feat-x".into(),
                session: Some(sid()),
            },
        },
        DaemonMsg::OperationOk {
            req: 83,
            result: OperationResult::AttachApplied {
                results: vec![
                    AttachResult {
                        item: AttachItem::Session {
                            id: Uuid::nil(),
                            replace: false,
                            allow_additional_session: false,
                        },
                        outcome: AttachOutcome::AlreadyAttached,
                        existing: None,
                    },
                    AttachResult {
                        item: AttachItem::Session {
                            id: Uuid::nil(),
                            replace: false,
                            allow_additional_session: false,
                        },
                        outcome: AttachOutcome::Refused(RefuseReason::LocationHasSession),
                        existing: Some(ExistingSession {
                            id: sid(),
                            name: "Fix login".into(),
                        }),
                    },
                ],
            },
        },
        DaemonMsg::OperationOk {
            req: 8,
            result: OperationResult::RemoteList {
                remotes: vec![
                    GitRemote {
                        name: "origin".into(),
                        url: "git@github.com:o/r.git".into(),
                    },
                    GitRemote {
                        name: "upstream".into(),
                        url: "https://gitlab.com/u/r.git".into(),
                    },
                ],
            },
        },
        DaemonMsg::OperationOk {
            req: 9,
            result: OperationResult::RemoteList { remotes: vec![] },
        },
        // #2061 M5e3: change ids, none and one.
        DaemonMsg::OperationOk {
            req: 172,
            result: OperationResult::ChangeIds { ids: Vec::new() },
        },
        DaemonMsg::OperationOk {
            req: 173,
            result: OperationResult::ChangeIds {
                ids: vec![micold_core::platform::protocol::messages::FileChangeId {
                    path: "src/a.rs".into(),
                    change: micold_core::review::marks::ChangeId::parse(&"ab".repeat(20)).unwrap(),
                }],
            },
        },
        // #2061 M5e6a: a pull request's head and one file's diff.
        DaemonMsg::OperationOk {
            req: 175,
            result: OperationResult::PrHead {
                pr: sample_pr_send(),
            },
        },
        DaemonMsg::OperationOk {
            req: 176,
            result: OperationResult::PrFileDiff {
                diff: micold_core::platform::protocol::messages::ChangeFileDiff::Binary,
                pr: sample_pr_send(),
            },
        },
        // #2061 M5e4: a pull request's files and their ids.
        DaemonMsg::OperationOk {
            req: 174,
            result: OperationResult::PrChanges {
                files: vec![micold_core::platform::protocol::messages::ChangedFile {
                    path: "src/a.rs".into(),
                    from: None,
                    status: micold_core::platform::protocol::messages::ChangeStatus::Modified,
                    untracked: false,
                    added: 2,
                    removed: 1,
                    binary: false,
                    large: false,
                }],
                total: 1,
                omitted: 0,
                ids: vec![micold_core::platform::protocol::messages::FileChangeId {
                    path: "src/a.rs".into(),
                    change: micold_core::review::marks::ChangeId::parse(&"cd".repeat(20)).unwrap(),
                }],
            },
        },
        // #2061 M5e: an entry's review, empty and with a comment and a mark.
        DaemonMsg::OperationOk {
            req: 170,
            result: OperationResult::Review {
                comments: Vec::new(),
                sending: false,
                marks: Vec::new(),
            },
        },
        DaemonMsg::OperationOk {
            req: 171,
            result: OperationResult::Review {
                comments: vec![micold_core::review::comment::ReviewComment {
                    id: micold_core::review::comment::CommentId::new(),
                    path: micold_core::review::RelPath::from_native("src/a.rs").unwrap(),
                    side: micold_core::review::Side::New,
                    range: micold_core::review::LineRange::new(3, 4).unwrap(),
                    quote: vec!["a".into(), "b".into()],
                    text: "why?".into(),
                    state: micold_core::review::comment::CommentState::Draft,
                    created: 5,
                    pr: None,
                }],
                sending: true,
                marks: vec![micold_core::review::marks::ReviewMark {
                    scope: micold_core::review::comment::Scope::WorkingTree,
                    path: micold_core::review::RelPath::from_native("src/a.rs").unwrap(),
                    change: micold_core::review::marks::ChangeId::parse(
                        &"0123456789abcdef".repeat(3)[..40],
                    )
                    .unwrap(),
                }],
            },
        },
        // #2061 M5d2: the GitHub tokens' state.
        DaemonMsg::OperationOk {
            req: 162,
            result: OperationResult::GithubTokens {
                enabled: true,
                saved: false,
            },
        },
        // #2061 M6a3b: the start script as the file has it.
        DaemonMsg::OperationOk {
            req: 171,
            result: OperationResult::StartupScript {
                editable: true,
                script: Some(startup_form(StartupScriptSource::Inline(
                    "echo hi\n".into(),
                ))),
            },
        },
        DaemonMsg::OperationOk {
            req: 173,
            result: OperationResult::StartupScript {
                editable: false,
                script: None,
            },
        },
        // #2061 M5c2: the Jira token's state and the label mapping.
        DaemonMsg::OperationOk {
            req: 151,
            result: OperationResult::JiraToken { saved: true },
        },
        DaemonMsg::OperationOk {
            req: 154,
            result: OperationResult::LabelMapping {
                entries: micold_core::trackers::issue_types::default_mapping(),
            },
        },
        // #2061 M4c3: a ticket list.
        DaemonMsg::OperationOk {
            req: 148,
            result: OperationResult::Tickets {
                tickets: vec![micold_core::platform::protocol::messages::TicketRow {
                    key: "ABC-7".into(),
                    number: 7,
                    title: "Login fails".into(),
                    labels: vec!["bug".into()],
                    updated_at: "2026-12-01T10:00:00.000+0000".into(),
                    author: "Ada".into(),
                    type_name: Some("Bug".into()),
                }],
                total_open: 1,
                complete: true,
            },
        },
        // #2061 M4c1: an issue list and a review status with and without a pull request.
        DaemonMsg::OperationOk {
            req: 145,
            result: OperationResult::Issues {
                issues: vec![micold_core::platform::protocol::messages::IssueRow {
                    number: 12,
                    title: "Login fails".into(),
                    labels: vec!["bug".into()],
                    updated_at: "2026-12-01T10:00:00Z".into(),
                    author: "octo".into(),
                    body: "It crashes.\nSteps below.".into(),
                }],
                total_open: 40,
                complete: false,
            },
        },
        DaemonMsg::OperationOk {
            req: 150,
            result: change_list_result(
                ChangeBase::MergeBase {
                    branch: "origin/main".into(),
                },
                Some((3, 1)),
            ),
        },
        DaemonMsg::OperationOk {
            req: 151,
            result: change_list_result(ChangeBase::Head, None),
        },
        DaemonMsg::OperationOk {
            req: 154,
            result: change_list_result(
                ChangeBase::Unknown {
                    reason: ChangeBaseUnknown::NoDefaultBranch,
                },
                None,
            ),
        },
        DaemonMsg::OperationOk {
            req: 155,
            result: change_list_result(
                ChangeBase::Unknown {
                    reason: ChangeBaseUnknown::NoCommonHistory,
                },
                None,
            ),
        },
        DaemonMsg::OperationOk {
            req: 152,
            result: OperationResult::ChangeDiff {
                diff: ChangeFileDiff::Text {
                    hunks: vec![ChangeHunk {
                        old_start: 1,
                        old_len: 2,
                        new_start: 1,
                        new_len: 2,
                        section: "fn a()".into(),
                        lines: vec![
                            change_line(ChangeLineKind::Context, Some(1), Some(1), "x"),
                            change_line(ChangeLineKind::Removed, Some(2), None, "old"),
                            change_line(ChangeLineKind::Added, None, Some(2), "new"),
                        ],
                        old_no_newline: false,
                        new_no_newline: true,
                    }],
                },
            },
        },
        DaemonMsg::OperationOk {
            req: 156,
            result: OperationResult::ChangeDiff {
                diff: ChangeFileDiff::Binary,
            },
        },
        DaemonMsg::OperationOk {
            req: 157,
            result: OperationResult::ChangeDiff {
                diff: ChangeFileDiff::NotUtf8,
            },
        },
        DaemonMsg::OperationOk {
            req: 158,
            result: OperationResult::ChangeDiff {
                diff: ChangeFileDiff::ModeOnly,
            },
        },
        DaemonMsg::OperationOk {
            req: 159,
            result: OperationResult::ChangeDiff {
                diff: ChangeFileDiff::TooLarge {
                    added: 9000,
                    removed: 12,
                },
            },
        },
        DaemonMsg::OperationOk {
            req: 147,
            result: OperationResult::ReviewStatus {
                rows: vec![
                    micold_core::platform::protocol::messages::WorktreeReview {
                        dir_name: "fix-12-login".into(),
                        branch: "fix/12-login".into(),
                        pull_request: Some(micold_core::platform::protocol::messages::PullRequestRow {
                            number: 30,
                            title: "Fix login".into(),
                            url: "https://github.com/o/r/pull/30".into(),
                            state: micold_core::platform::protocol::messages::PullRequestState::Draft,
                            checks: micold_core::platform::protocol::messages::ChecksState::Failing,
                            review: micold_core::platform::protocol::messages::ReviewDecision::ReviewRequired,
                            conflict: true,
                        }),
                        issue: Some(micold_core::platform::protocol::messages::IssueState {
                            number: 12,
                            open: false,
                        }),
                    },
                    micold_core::platform::protocol::messages::WorktreeReview {
                        dir_name: "spike".into(),
                        branch: "spike".into(),
                        pull_request: None,
                        issue: None,
                    },
                ],
                pull_requests: true,
                issues: false,
            },
        },
        // Feature 040 (FR-015, FR-017): every answer the daemon can give, in one reply.
        DaemonMsg::OperationOk {
            req: 46,
            result: OperationResult::MergedBranchCheck {
                answers: vec![
                    BranchContainment::Contained,
                    BranchContainment::Beyond,
                    BranchContainment::Unknown,
                ],
            },
        },
        DaemonMsg::OperationError {
            req: 4,
            kind: ErrorKind::GitFailed,
            message: "worktree create failed".into(),
            detail: Some("fatal: branch 'feat/x' already exists".into()),
        },
        // Feature 034 M5 (FR-014): the prompt every window shows, once per operation kind, and
        // its withdrawal.
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 1,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::DeleteWorktree {
                stop_sessions: true,
                delete_branch: false,
            },
            target_label: "feat-x".into(),
            expires_in_ms: 60_000,
            loss: Some(micold_core::platform::protocol::messages::LossSummary {
                files: vec!["src/a.rs".into()],
                files_more: 3,
                commits: vec![micold_core::platform::protocol::messages::LossCommit {
                    short_hash: "abc1234".into(),
                    subject: "wip".into(),
                }],
                commits_more: 0,
                unreadable: false,
            }),
            self_targeted: true,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 2,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::DeleteSession,
            target_label: "reviewer".into(),
            expires_in_ms: 59_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 3,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::StopSession,
            target_label: "reviewer".into(),
            expires_in_ms: 1,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 4,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::InterruptSession,
            target_label: "reviewer".into(),
            expires_in_ms: 0,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 5,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::SendInput,
            target_label: "reviewer".into(),
            expires_in_ms: 30_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::ConfirmationRequested {
            issue: None,
            id: 8,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::AdoptWorktree {
                dir_name: "feat-x".into(),
                parent: AdoptParent::Worktree {
                    dir_name: "w".into(),
                    display_name: "default".into(),
                },
            },
            target_label: "feat-x".into(),
            expires_in_ms: 30_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        // #2816: an issue write names all of what is sent.
        DaemonMsg::ConfirmationRequested {
            issue: Some(micold_core::platform::protocol::messages::IssueDraft {
                repository: "octo/app".into(),
                number: None,
                title: "Broken door".into(),
                body: "It sticks".into(),
            }),
            id: 6,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::CreateIssue,
            target_label: "octo/app".into(),
            expires_in_ms: 30_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        // #2816: an issue write names all of what is sent.
        DaemonMsg::ConfirmationRequested {
            issue: Some(micold_core::platform::protocol::messages::IssueDraft {
                repository: "octo/app".into(),
                number: Some(41),
                title: "Broken door".into(),
                body: "It sticks".into(),
            }),
            id: 7,
            project: PathBuf::from("/a"),
            caller: sid(),
            caller_label: "planner".into(),
            operation: ConfirmOperation::CommentOnIssue,
            target_label: "octo/app".into(),
            expires_in_ms: 30_000,
            loss: None,
            self_targeted: false,
            target_daemon: None,
            retained: false,
        },
        DaemonMsg::DeferredActionFailed {
            project: PathBuf::from("/a"),
            subject: "Feat X".into(),
            reason: "directory in use".into(),
        },
        DaemonMsg::ConfirmationWithdrawn { id: 1 },
        DaemonMsg::SessionErrorNotice {
            project: PathBuf::from("/a"),
            session: sid(),
        },
        DaemonMsg::LogLocation {
            req: 10,
            path: Some(PathBuf::from("/var/log/micold/daemon.log")),
            sink: LogSink::File,
        },
        DaemonMsg::Config {
            req: 13,
            status: Some(config_status()),
        },
        DaemonMsg::Config {
            req: 14,
            status: None,
        },
        DaemonMsg::ConfigChanged {
            status: Some(config_status()),
        },
        DaemonMsg::RecentErrors {
            req: 11,
            entries: vec![LogEntry {
                timestamp_secs: 1_700_000_000,
                level: "ERROR".into(),
                target: "micold_daemon::sessions::supervisor".into(),
                message: "session gave up after 3 attempts".into(),
            }],
        },
        DaemonMsg::RepoCloned {
            dest: "/data/repos/app-1a2b3c4d".into(),
        },
        DaemonMsg::RepoCloneFailed {
            dest: "/data/repos/app-1a2b3c4d".into(),
            failure: micold_core::platform::protocol::messages::CloneFailureWire::Other("fatal: x".into()),
        },
        DaemonMsg::RepoCloneFailed {
            dest: "/data/repos/app-1a2b3c4d".into(),
            failure: micold_core::platform::protocol::messages::CloneFailureWire::DiskFull,
        },
        DaemonMsg::StructuredInput {
            session: sid(),
            phase: micold_core::platform::protocol::messages::TurnPhase::Busy {
                turn: micold_core::sessions::structured::TurnId(4),
                interrupt: micold_core::sessions::structured::InterruptAsk::Asked,
            },
            hold: false,
            queue: vec![micold_core::sessions::structured::QueuedSummary {
                id: micold_core::sessions::structured::QueueEntryId(1),
                text: "queued".into(),
                attachments: vec![],
            }],
        },
        // #2383: the memory state, and its absence.
        DaemonMsg::Memory {
            snapshot: Some(micold_core::platform::memory::MemorySnapshot {
                limit_mib: 6144,
                current_mib: 5632,
                reclaimable_mib: 205,
                available_mib: 717,
                percent_used: 91,
                events: micold_core::platform::memory::MemoryEvents {
                    oom: 1,
                    oom_kill: 2,
                    max: 3,
                    high: 4,
                },
                taken_at: 1_700_000_000,
            }),
        },
        DaemonMsg::Memory { snapshot: None },
        DaemonMsg::PeerAnswer {
            req: 4,
            result: Ok(micold_core::platform::mcp::peer::PeerReply::Done(
                micold_core::platform::mcp::peer::JsonBlob::new(&serde_json::json!({"ok": true})),
            )),
        },
        DaemonMsg::CoordinatorAnswer {
            req: 6,
            result: Err(micold_core::platform::protocol::messages::CoordinatorCallError::new(
                "project_not_assigned",
                "project p is not assigned",
            )),
        },
        DaemonMsg::PeerServed {
            req: 5,
            result: Err(micold_core::platform::mcp::peer::PeerError {
                category: micold_core::platform::mcp::errors::ErrorCategory::NotFound,
                message: "no such session".into(),
                daemon: None,
            }),
        },
        DaemonMsg::PeerHidden { req: 6 },
        // #1952: the Claude state, signed in and unknown.
        DaemonMsg::ClaudeState {
            report: micold_core::sessions::claude_state::ClaudeStateReport {
                state: micold_core::sessions::claude_state::ClaudeSignIn::SignedIn,
                method: Some(micold_core::sessions::claude_state::ClaudeMethod::OwnSignIn),
                reason: None,
                checked_at: 1_796_700_000,
            },
        },
        DaemonMsg::ClaudeState {
            report: micold_core::sessions::claude_state::ClaudeStateReport::not_reported(),
        },
    ]
}

/// #1952 T013: the wire names of the Claude state messages, and no account field in the report.
#[test]
fn claude_state_messages_have_the_contract_wire_names() {
    let msg = DaemonMsg::ClaudeState {
        report: micold_core::sessions::claude_state::ClaudeStateReport::not_reported(),
    };
    let json = serde_json::to_value(&msg).unwrap();
    assert_eq!(json["ClaudeState"]["report"]["state"], "unknown");
    assert_eq!(json["ClaudeState"]["report"]["reason"], "not checked");
    assert_eq!(
        json["ClaudeState"]["report"].as_object().unwrap().len(),
        3,
        "state, reason and checked_at only"
    );
    assert_eq!(
        serde_json::to_value(ClientMsg::ClaudeStateRefresh).unwrap(),
        "ClaudeStateRefresh"
    );
}

#[test]
fn peer_messages_round_trip_on_the_postcard_wire_and_find_their_req() {
    for msg in sample_client_msgs().iter().filter(|m| {
        matches!(
            m,
            ClientMsg::PeerCall { .. }
                | ClientMsg::PeerServe { .. }
                | ClientMsg::CoordinatorCall { .. }
        )
    }) {
        postcard_roundtrip(msg);
    }
    for msg in sample_daemon_msgs().iter().filter(|m| {
        matches!(
            m,
            DaemonMsg::PeerAnswer { .. }
                | DaemonMsg::CoordinatorAnswer { .. }
                | DaemonMsg::PeerServed { .. }
                | DaemonMsg::PeerHidden { .. }
        )
    }) {
        postcard_roundtrip(msg);
        let value = serde_json::to_value(msg).unwrap();
        assert!(micold_core::platform::protocol::routing::message_req(&value).is_some());
    }
    let call = serde_json::to_value(ClientMsg::PeerCall {
        req: 4,
        identity: peer_identity(),
        call: peer_list(),
    })
    .unwrap();
    assert_eq!(
        micold_core::platform::protocol::routing::message_req(&call),
        Some(4)
    );
}

#[test]
fn a_confirmation_without_target_daemon_reads_back_none() {
    let mut value = serde_json::to_value(DaemonMsg::ConfirmationRequested {
        issue: None,
        id: 1,
        project: PathBuf::from("/a"),
        caller: sid(),
        caller_label: "p".into(),
        operation: ConfirmOperation::DeleteSession,
        target_label: "t".into(),
        expires_in_ms: 1,
        loss: None,
        self_targeted: false,
        target_daemon: Some("box".into()),
        retained: false,
    })
    .unwrap();
    value["ConfirmationRequested"]
        .as_object_mut()
        .unwrap()
        .remove("target_daemon");
    let DaemonMsg::ConfirmationRequested { target_daemon, .. } =
        serde_json::from_value(value).unwrap()
    else {
        panic!("wrong variant");
    };
    assert_eq!(target_daemon, None);
}

#[test]
fn the_minimum_compatible_version_stays_97() {
    assert_eq!(
        micold_core::platform::protocol::version::MIN_COMPATIBLE_PROTOCOL_VERSION,
        97
    );
}

#[test]
fn the_protocol_version_is_the_one_the_schema_hash_pins() {
    assert_eq!(
        micold_core::platform::protocol::version::PROTOCOL_VERSION,
        132
    );
}

/// #943 T006: the daemon's command, model and kind notes and the new CLI events ride a
/// `StructuredEvents` frame unchanged on both wires (contracts/wire.md *Events*).
#[test]
fn the_command_model_and_kind_events_round_trip_in_a_structured_events_frame() {
    use micold_core::sessions::session::SessionKind;
    use micold_core::sessions::structured::effort::{EffortChoice, EffortLevel, EffortSupport};
    use micold_core::sessions::structured::{
        parse_line, ReportedCommand, ReportedModel, SequencedEvent, StructuredEvent,
    };
    let events = [
        StructuredEvent::CommandsReported {
            commands: vec![
                ReportedCommand {
                    name: "config".into(),
                    description: Some("Set a setting by key".into()),
                    argument_hint: Some("key=value".into()),
                    aliases: vec!["settings".into()],
                    builtin: true,
                },
                ReportedCommand {
                    name: "greet".into(),
                    description: None,
                    argument_hint: None,
                    aliases: vec![],
                    builtin: false,
                },
            ],
            models: vec![
                ReportedModel {
                    value: "haiku".into(),
                    display_name: Some("Haiku".into()),
                    description: None,
                    effort: None,
                },
                // #1554 T008: a model's effort support rides the frame too.
                ReportedModel {
                    value: "default".into(),
                    display_name: None,
                    description: None,
                    effort: Some(EffortSupport {
                        supported: true,
                        levels: vec![
                            EffortLevel::parse("low").unwrap(),
                            EffortLevel::parse("max").unwrap(),
                        ],
                    }),
                },
            ],
        },
        StructuredEvent::EffortChanged {
            effort: EffortChoice::Level(EffortLevel::parse("high").unwrap()),
        },
        StructuredEvent::EffortChanged {
            effort: EffortChoice::Default,
        },
        StructuredEvent::EffortRefused {
            effort: EffortChoice::Level(EffortLevel::parse("max").unwrap()),
            message: "apply_flag_settings is not supported in this context".into(),
        },
        StructuredEvent::ModelChanged {
            model: "claude-haiku-5-5".into(),
        },
        StructuredEvent::ModelRefused {
            model: "x".into(),
            message: "Model 'x' not found".into(),
        },
        StructuredEvent::KindSwitched {
            to: SessionKind::Terminal,
        },
        StructuredEvent::KindSwitched {
            to: SessionKind::Structured,
        },
        parse_line(
            r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"manual","pre_tokens":3,"post_tokens":1}}"#,
        ),
        parse_line(r#"{"type":"conversation_reset","trigger":"clear"}"#),
        parse_line(
            r#"{"type":"system","subtype":"init","session_id":"s","slash_commands":["a"],"skills":["a"],"terminal_slash_commands":["b"]}"#,
        ),
        parse_line(
            r#"{"type":"assistant","error":"authentication_failed","message":{"model":"<synthetic>","content":[]}}"#,
        ),
        parse_line(r#"{"type":"user","isSynthetic":true,"message":{"content":"summary"}}"#),
    ];
    let msg = DaemonMsg::StructuredEvents {
        session: sid(),
        omitted: 0,
        events: events
            .into_iter()
            .enumerate()
            .map(|(seq, event)| SequencedEvent {
                seq: seq as u64,
                event,
            })
            .collect(),
        live: true,
    };
    json_roundtrip(&msg);
    postcard_roundtrip(&msg);
}

/// #942 M4 (FR-013, FR-015): a summary and a create carry the session's permission mode on both
/// wires, and an older frame without it decodes as `Default`.
#[test]
fn the_permission_mode_rides_the_summary_and_the_create_and_defaults_when_absent() {
    for mode in PermissionMode::ALL {
        let summary = SessionSummary {
            daemon: Default::default(),
            permission_mode: mode,
            model: Default::default(),
            effort: Default::default(),
            ..sample_summary()
        };
        json_roundtrip(&summary);
        postcard_roundtrip(&summary);
        let create = ClientMsg::SessionCreate {
            req: 3,
            project: "/p".into(),
            worktree_dir: "wt".into(),
            provider: AiCli::ClaudeCode,
            allow_additional_session: false,
            kind: micold_core::sessions::session::SessionKind::Structured,
            permission_mode: mode,
            first_prompt: None,
            model: Default::default(),
            effort: Default::default(),
        };
        json_roundtrip(&create);
        postcard_roundtrip(&create);
    }

    let mut old = serde_json::to_value(sample_summary()).expect("a summary encodes");
    old.as_object_mut()
        .expect("an object")
        .remove("permission_mode")
        .expect("the summary carries its mode");
    let back: SessionSummary = serde_json::from_value(old).expect("an older summary decodes");
    assert_eq!(back.permission_mode, PermissionMode::Default);

    let create: ClientMsg = serde_json::from_str(
        r#"{"SessionCreate":{"req":1,"project":"/a","worktree_dir":"d","provider":"ClaudeCode","kind":"Structured"}}"#,
    )
    .expect("an older create decodes");
    let ClientMsg::SessionCreate {
        permission_mode, ..
    } = create
    else {
        panic!("not a SessionCreate: {create:?}");
    };
    assert_eq!(permission_mode, PermissionMode::Default);
}

/// #1737 M2: the model rides the create (JSON and postcard) and an older create without it reads as
/// the CLI's default; the version that carries it stays 129.
#[test]
fn the_model_rides_the_session_create_and_defaults_when_absent() {
    use micold_core::sessions::structured::model::{ModelChoice, ModelName};
    for model in [
        ModelChoice::Default,
        ModelChoice::Named(ModelName::parse("opus").unwrap()),
    ] {
        let create = ClientMsg::SessionCreate {
            req: 3,
            project: "/p".into(),
            worktree_dir: "wt".into(),
            provider: AiCli::ClaudeCode,
            allow_additional_session: false,
            kind: micold_core::sessions::session::SessionKind::Structured,
            permission_mode: PermissionMode::Default,
            first_prompt: None,
            model,
            effort: Default::default(),
        };
        json_roundtrip(&create);
        postcard_roundtrip(&create);
    }
    let old: ClientMsg = serde_json::from_str(
        r#"{"SessionCreate":{"req":1,"project":"/a","worktree_dir":"d","provider":"ClaudeCode","kind":"Structured"}}"#,
    )
    .expect("an older create decodes");
    let ClientMsg::SessionCreate { model, .. } = old else {
        panic!("not a SessionCreate: {old:?}");
    };
    assert_eq!(model, ModelChoice::Default);
    assert_eq!(
        micold_core::platform::protocol::version::MODEL_AT_CREATE_PROTOCOL_VERSION,
        129
    );
}

/// A pending tool request, as every client is shown it (#942 contracts/wire.md).
fn permission_request(kind: RequestKind) -> PermissionRequest {
    PermissionRequest {
        id: PromptId(3),
        session: sid(),
        tool_use_id: Some("toolu_1".into()),
        tool_name: "Bash".into(),
        input_preview: r#"{"command":"npm test"}"#.into(),
        input_bytes: 22,
        kind,
        always_allow: Some("Bash: \"npm test\"".into()),
    }
}

/// #942 M2 (T026, contracts/wire.md): the permission messages of both directions round-trip with
/// every request kind, choice and resolution.
#[test]
fn the_permission_messages_round_trip() {
    let question = Question {
        header: "DB".into(),
        text: "Which database?".into(),
        options: vec![
            QuestionOption {
                label: "Postgres".into(),
                description: "".into(),
            },
            QuestionOption {
                label: "SQLite".into(),
                description: "file".into(),
            },
        ],
        multi_select: true,
    };
    let kinds = [
        RequestKind::Tool,
        RequestKind::PlanApproval {
            plan: "1. do it".into(),
        },
        RequestKind::Question {
            questions: vec![question],
        },
    ];
    let mut daemon: Vec<DaemonMsg> = kinds
        .into_iter()
        .map(|kind| DaemonMsg::PermissionRequested {
            request: permission_request(kind),
        })
        .collect();
    for resolution in [
        Resolution::Allowed,
        Resolution::AllowedAlways,
        Resolution::Denied,
        Resolution::PlanApproved {
            mode: PermissionMode::AcceptEdits,
        },
        Resolution::KeptPlanning,
        Resolution::Answered,
        Resolution::Declined,
        Resolution::Withdrawn {
            reason: WithdrawReason::AgentHungUp,
        },
    ] {
        daemon.push(DaemonMsg::PermissionResolved {
            session: sid(),
            id: PromptId(3),
            tool_use_id: Some("toolu_1".into()),
            resolution,
        });
    }
    daemon.push(DaemonMsg::PermissionResolved {
        session: sid(),
        id: PromptId(4),
        tool_use_id: None,
        resolution: Resolution::Denied,
    });
    daemon.push(DaemonMsg::PermissionInputText {
        req: 9,
        text: r#"{"file_path":"/a","content":"x"}"#.into(),
    });
    for msg in &daemon {
        json_roundtrip(msg);
    }

    let choices = [
        PromptChoice::Allow,
        PromptChoice::AlwaysAllow,
        PromptChoice::Deny { message: None },
        PromptChoice::Deny {
            message: Some("not now".into()),
        },
        PromptChoice::ApprovePlan { accept_edits: true },
        PromptChoice::KeepPlanning {
            note: Some("more".into()),
        },
        PromptChoice::Answer {
            answers: vec![QuestionAnswer {
                labels: vec!["SQLite".into()],
                other: Some("and a cache".into()),
            }],
        },
        PromptChoice::DeclineQuestion,
    ];
    for (req, choice) in choices.into_iter().enumerate() {
        json_roundtrip(&ClientMsg::PermissionDecision {
            req: req as u64,
            session: sid(),
            id: PromptId(3),
            choice,
        });
    }
    json_roundtrip(&ClientMsg::PermissionInput {
        req: 20,
        session: sid(),
        id: PromptId(3),
    });
    // #942 M5 (FR-017): every mode a running session can be changed to, on both wires.
    for (req, mode) in (21u64..).zip(PermissionMode::ALL) {
        let change = ClientMsg::SetPermissionMode {
            req,
            session: sid(),
            mode,
        };
        json_roundtrip(&change);
        postcard_roundtrip(&change);
    }
}

/// Two merged branches and the last commit of each one's pull request (feature 040).
fn merged_branch_queries() -> Vec<MergedBranchQuery> {
    vec![
        MergedBranchQuery {
            branch: "feat/a".into(),
            head: "1111111111111111111111111111111111111111".into(),
        },
        MergedBranchQuery {
            branch: "fix/b".into(),
            head: "2222222222222222222222222222222222222222".into(),
        },
    ]
}

/// U56 (feature 040, FR-015): the merged-branch question keeps its queries in order with each
/// branch beside its head, and the reply keeps one answer per query in that order — the order is
/// the only thing that ties an answer to its branch.
#[test]
fn a_merged_branch_check_and_its_answers_round_trip_in_order() {
    let asked = ClientMsg::MergedBranchCheck {
        req: 46,
        project: PathBuf::from("/a"),
        checks: merged_branch_queries(),
    };
    let bytes = serde_json::to_vec(&asked).unwrap();
    match serde_json::from_slice::<ClientMsg>(&bytes).unwrap() {
        ClientMsg::MergedBranchCheck {
            req,
            project,
            checks,
        } => {
            assert_eq!((req, project), (46, PathBuf::from("/a")));
            assert_eq!(checks, merged_branch_queries());
        }
        other => panic!("expected MergedBranchCheck, got {other:?}"),
    }

    let answers = vec![
        BranchContainment::Beyond,
        BranchContainment::Contained,
        BranchContainment::Unknown,
    ];
    let answered = DaemonMsg::OperationOk {
        req: 46,
        result: OperationResult::MergedBranchCheck {
            answers: answers.clone(),
        },
    };
    let bytes = serde_json::to_vec(&answered).unwrap();
    match serde_json::from_slice::<DaemonMsg>(&bytes).unwrap() {
        DaemonMsg::OperationOk {
            req: 46,
            result: OperationResult::MergedBranchCheck { answers: back },
        } => assert_eq!(back, answers),
        other => panic!("expected a MergedBranchCheck result, got {other:?}"),
    }
}

/// Feature 776, FR-006/FR-007: an older frame lacks every new field, and decodes with the old
/// behaviour.
#[test]
fn frames_without_the_feature_776_fields_decode_with_the_defaults() {
    let create: ClientMsg = serde_json::from_str(
        r#"{"WorktreeCreate":{"req":1,"project":"/a","branch":"b","dir_name":"d","mode":"NewBranch"}}"#,
    )
    .expect("decode WorktreeCreate without session");
    assert!(matches!(
        create,
        ClientMsg::WorktreeCreate { session: None, .. }
    ));

    let created: DaemonMsg = serde_json::from_str(
        r#"{"OperationOk":{"req":1,"result":{"WorktreeCreated":{"dir_name":"d"}}}}"#,
    )
    .expect("decode WorktreeCreated without session");
    assert!(matches!(
        created,
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { session: None, .. },
            ..
        }
    ));

    let item: AttachItem =
        serde_json::from_str(&format!(r#"{{"Session":{{"id":"{}"}}}}"#, Uuid::nil()))
            .expect("decode Session item without replace");
    assert_eq!(
        item,
        AttachItem::Session {
            id: Uuid::nil(),
            replace: false,
            allow_additional_session: false,
        }
    );

    // Feature 776, amendment 2026-10-13 (v42): the explicit request is absent from an older frame
    // and decodes to the refusal.
    for (frame, expect) in [
        (
            r#"{"SessionStart":{"session":"00000000-0000-0000-0000-000000000000"}}"#,
            "SessionStart",
        ),
        (
            r#"{"SessionRestart":{"session":"00000000-0000-0000-0000-000000000000"}}"#,
            "SessionRestart",
        ),
        (
            r#"{"SessionCreate":{"req":1,"project":"/a","worktree_dir":"d","provider":"ClaudeCode"}}"#,
            "SessionCreate",
        ),
    ] {
        match serde_json::from_str::<ClientMsg>(frame).unwrap_or_else(|e| panic!("{expect}: {e}")) {
            ClientMsg::SessionStart {
                allow_additional_session,
                ..
            }
            | ClientMsg::SessionRestart {
                allow_additional_session,
                ..
            }
            | ClientMsg::SessionCreate {
                allow_additional_session,
                ..
            } => assert!(!allow_additional_session, "{expect}"),
            other => panic!("{expect}: {other:?}"),
        }
    }

    let result: AttachResult = serde_json::from_str(&format!(
        r#"{{"item":{{"Session":{{"id":"{}"}}}},"outcome":"AlreadyAttached"}}"#,
        Uuid::nil()
    ))
    .expect("decode AttachResult without existing");
    assert_eq!(result.existing, None);
}

#[test]
fn a_blank_prompt_in_a_definition_is_none() {
    assert_eq!(
        SessionDefinition::new(AiCli::ClaudeCode, Some("  \n".into())).prompt,
        None
    );
    assert_eq!(
        SessionDefinition::new(AiCli::ClaudeCode, Some("go".into())).prompt,
        Some("go".into())
    );
}

#[test]
fn every_client_message_json_round_trips() {
    for msg in sample_client_msgs() {
        json_roundtrip(&msg);
    }
}

#[test]
fn every_daemon_message_json_round_trips() {
    for msg in sample_daemon_msgs() {
        json_roundtrip(&msg);
    }
}

/// Feature 613, wire W5.1: the grant carries the kind the service decided, as a snake-case string,
/// and every awaiting-input kind survives both wires.
#[test]
fn an_attention_grant_carries_its_kind_as_a_snake_case_string() {
    for (kind, encoded) in [
        (NotificationKind::NeedsPermission, "needs_permission"),
        (NotificationKind::LongTaskFinished, "long_task_finished"),
        (NotificationKind::TurnFinished, "turn_finished"),
    ] {
        let grant = DaemonMsg::AttentionGranted {
            session: sid(),
            seq: 7,
            kind,
        };
        let json = serde_json::to_value(&grant).expect("json encode");
        assert_eq!(
            json["AttentionGranted"]["kind"],
            serde_json::Value::String(encoded.into()),
            "the kind travels as its snake-case name (W5.1)"
        );
        json_roundtrip(&grant);
        postcard_roundtrip(&grant);
    }
}

/// Feature 613, wire W5.2: the error notice names the project and the session, carries no `req`
/// (it is not an operation and is never answered), and survives both wires.
#[test]
fn a_session_error_notice_round_trips_without_a_req() {
    let notice = DaemonMsg::SessionErrorNotice {
        project: PathBuf::from("/repo"),
        session: sid(),
    };
    let json = serde_json::to_value(&notice).expect("json encode");
    let fields = json["SessionErrorNotice"]
        .as_object()
        .expect("a struct variant");
    let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["project", "session"], "no `req` (W5.2)");
    json_roundtrip(&notice);
    postcard_roundtrip(&notice);
}

/// U79 (feature 034, FR-016): every value of the cross-session option survives both directions,
/// and "leave it unchanged" stays distinct from each of them.
#[test]
fn the_cross_session_option_round_trips_in_daemon_settings_and_settings_set() {
    for access in CrossSessionAccess::ALL {
        let settings = DaemonSettings {
            jira_enabled: false,
            jira_connections: Default::default(),
            github_issues_enabled: true,
            jira_base_urls: Default::default(),
            plan_usage_enabled: true,
            plan_usage_warn_percent: 80,
            scrollback_lines: 10_000,
            env_include_enabled: true,
            env_include_script_path: String::new(),
            env_include_timeout_secs: 10,
            default_ai_cli: AiCli::ClaudeCode,
            pi_activity_component: true,
            save_terminal_history: true,
            tool_server_enabled: true,
            cross_session_access: access,
            default_prompt_template: String::new(),
            pr_status_enabled: false,
            worktree_guard_enabled: false,
            desktop_notifications: true,
            notification_kinds: NotificationKinds {
                turn_finished: true,
                ..NotificationKinds::default()
            },
            long_task_threshold_secs: 120,
            diff_layout: Default::default(),
        };
        json_roundtrip(&DaemonMsg::SettingsChanged {
            settings: settings.clone(),
        });
        let set = ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 3,
            scrollback_lines: None,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            pi_activity_component: None,
            save_terminal_history: None,
            tool_server_enabled: None,
            cross_session_access: Some(access),
            default_prompt_template: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: None,
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: None,
        };
        json_roundtrip(&set);
        let bytes = serde_json::to_vec(&set).unwrap();
        match serde_json::from_slice::<ClientMsg>(&bytes).unwrap() {
            ClientMsg::SettingsSet {
                jira_enabled: None,
                jira_connection: None,
                github_issues_enabled: None,
                jira_base_url: None,
                cross_session_access,
                ..
            } => assert_eq!(cross_session_access, Some(access)),
            other => panic!("expected SettingsSet, got {other:?}"),
        }
    }
    assert_eq!(
        CrossSessionAccess::ALL,
        [
            CrossSessionAccess::Auto,
            CrossSessionAccess::ConfirmEachSend,
            CrossSessionAccess::Off
        ],
        "the three values FR-016 names, in the order Settings offers them"
    );
}

/// U57 (feature 040, FR-029, FR-030): the pull request switch survives both directions — on and
/// off in what the daemon reports, and on, off and "leave it as it is" in what a client sets,
/// each distinct from the other two.
#[test]
fn the_pull_request_switch_round_trips_in_daemon_settings_and_settings_set() {
    for on in [true, false] {
        let settings = DaemonSettings {
            jira_enabled: false,
            jira_connections: Default::default(),
            github_issues_enabled: true,
            jira_base_urls: Default::default(),
            plan_usage_enabled: true,
            plan_usage_warn_percent: 80,
            scrollback_lines: 10_000,
            env_include_enabled: true,
            env_include_script_path: String::new(),
            env_include_timeout_secs: 10,
            default_ai_cli: AiCli::ClaudeCode,
            pi_activity_component: true,
            save_terminal_history: true,
            tool_server_enabled: true,
            cross_session_access: CrossSessionAccess::Auto,
            default_prompt_template: String::new(),
            pr_status_enabled: on,
            worktree_guard_enabled: true,
            desktop_notifications: true,
            notification_kinds: NotificationKinds {
                turn_finished: true,
                ..NotificationKinds::default()
            },
            long_task_threshold_secs: 120,
            diff_layout: Default::default(),
        };
        let bytes = serde_json::to_vec(&DaemonMsg::SettingsChanged { settings }).unwrap();
        match serde_json::from_slice::<DaemonMsg>(&bytes).unwrap() {
            DaemonMsg::SettingsChanged { settings } => assert_eq!(settings.pr_status_enabled, on),
            other => panic!("expected SettingsChanged, got {other:?}"),
        }
    }
    for chosen in [Some(true), Some(false), None] {
        let set = ClientMsg::SettingsSet {
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: None,
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 3,
            scrollback_lines: None,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            pi_activity_component: None,
            save_terminal_history: None,
            tool_server_enabled: None,
            cross_session_access: None,
            default_prompt_template: None,
            pr_status_enabled: chosen,
            worktree_guard_enabled: None,
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: None,
        };
        let bytes = serde_json::to_vec(&set).unwrap();
        match serde_json::from_slice::<ClientMsg>(&bytes).unwrap() {
            ClientMsg::SettingsSet {
                jira_enabled: None,
                jira_connection: None,
                github_issues_enabled: None,
                jira_base_url: None,
                pr_status_enabled,
                ..
            } => assert_eq!(pr_status_enabled, chosen),
            other => panic!("expected SettingsSet, got {other:?}"),
        }
    }
}

#[test]
fn grid_types_postcard_round_trip() {
    postcard_roundtrip(&LineId(-42));
    postcard_roundtrip(&WireColor::Rgb(1, 2, 3));
    postcard_roundtrip(&WireCursorShape::HollowBlock);
    postcard_roundtrip(&wide_char_line());
    postcard_roundtrip(&sample_grid_frame());
}

#[test]
fn grid_frame_survives_postcard_encode_decode_byte_identical() {
    let frame = sample_grid_frame();
    let once = postcard::to_stdvec(&frame).expect("encode");
    let decoded: GridFrame = postcard::from_bytes(&once).expect("decode");
    let twice = postcard::to_stdvec(&decoded).expect("re-encode");
    assert_eq!(
        once, twice,
        "grid frame not byte-identical across a round-trip"
    );
    assert_eq!(
        decoded, frame,
        "grid frame value changed across a round-trip"
    );

    // The wide-char spacer sentinel and the zerowidth marks specifically survive.
    let line = &decoded.lines[0];
    assert_eq!(
        line.text.chars().count(),
        3,
        "spacer cell must be preserved"
    );
    assert_eq!(
        line.text.chars().nth(1),
        Some('\u{0}'),
        "spacer sentinel lost"
    );
    assert_eq!(line.extras[0].zerowidth, vec!['\u{200d}', '\u{2764}']);
}

#[test]
fn grid_frame_also_json_round_trips_for_the_debug_wire() {
    // `MICOLD_WIRE=json` serializes the same GridFrame type as JSON; it must round-trip too.
    json_roundtrip(&sample_grid_frame());
}

#[test]
fn envelope_header_round_trips_and_rejects_garbage() {
    for (enc, kind) in [
        (Encoding::Json, Kind::Control),
        (Encoding::Postcard, Kind::Grid),
        (Encoding::PostcardLz4, Kind::Grid),
    ] {
        let header = EnvelopeHeader::new(enc, kind);
        let mut frame = header.to_bytes().to_vec();
        frame.extend_from_slice(b"payload");
        let (parsed, payload) = EnvelopeHeader::parse(&frame).expect("parse");
        assert_eq!(parsed, header);
        assert_eq!(payload, b"payload");
    }

    // A non-zero reserved field is rejected loudly.
    let mut bad = EnvelopeHeader::new(Encoding::Json, Kind::Control)
        .to_bytes()
        .to_vec();
    bad[2] = 1; // reserved low byte
    assert!(matches!(
        EnvelopeHeader::parse(&bad),
        Err(EnvelopeError::NonZeroReserved(1))
    ));

    // Unknown tags and short headers are specific errors, never silent defaults.
    assert!(matches!(
        EnvelopeHeader::parse(&[9, 0, 0, 0]),
        Err(EnvelopeError::UnknownEncoding(9))
    ));
    assert!(matches!(
        EnvelopeHeader::parse(&[0, 9, 0, 0]),
        Err(EnvelopeError::UnknownKind(9))
    ));
    assert!(matches!(
        EnvelopeHeader::parse(&[0, 0]),
        Err(EnvelopeError::ShortHeader(2))
    ));
    assert_eq!(HEADER_LEN, 4);
}

#[test]
fn an_availability_answer_round_trips_with_and_without_the_environment_state() {
    // Feature 037, contract A1: `env` says why a CLI is missing, and `None` says the service could
    // not tell. The two must still differ after the wire, or "unknown" would read as a reason.
    let answer = |env| DaemonMsg::AiCliAvailability {
        req: 7,
        available: vec![AiCli::ClaudeCode],
        env,
    };
    let known = answer(Some(SpawnEnv::ScriptTimedOut));
    let unknown = answer(None);
    json_roundtrip(&known);
    json_roundtrip(&unknown);

    let decode = |msg: &DaemonMsg| -> DaemonMsg {
        serde_json::from_slice(&serde_json::to_vec(msg).unwrap()).unwrap()
    };
    assert_ne!(
        decode(&known),
        decode(&unknown),
        "a known state and no state are different answers on the wire"
    );
}

#[test]
fn a_session_summary_carrying_a_derived_label_round_trips_on_both_wires() {
    // Feature 032: a label derived from the first turn rides `SessionSummary.title` as itself, never
    // as a title, so a client can tell the two apart after a restart (C8.4).
    let summary = SessionSummary {
        daemon: Default::default(),
        title: SessionLabel::Derived("/speckit-autopilot".into()),
        ..sample_summary()
    };
    json_roundtrip(&summary);
    postcard_roundtrip(&summary);
}

#[test]
fn a_send_input_confirmation_has_no_field_that_can_carry_the_input_text() {
    // Feature 034 (FR-018): the prompt names the operation and its target only. `SendInput` is a
    // unit variant, so there is nowhere on the wire for the text an agent wants to type.
    assert_eq!(
        serde_json::to_value(ConfirmOperation::SendInput).expect("encode"),
        serde_json::json!("SendInput")
    );
    let with_text = r#"{"SendInput":{"text":"rm -rf /"}}"#;
    assert!(
        serde_json::from_str::<ConfirmOperation>(with_text).is_err(),
        "a SendInput carrying text must not decode"
    );
}

/// 011 FR-022, BUG-454: the service's per-directory environment-include failures ride in the catalog
/// snapshot, each with its category and the script's captured output, so the Settings page can say
/// which session directories got no environment and why.
#[test]
fn per_directory_env_include_failures_round_trip_in_the_catalog_snapshot() {
    use micold_core::platform::protocol::messages::EnvIncludeFailure;
    use micold_core::workspaces::env_include::EnvIncludeOutcome;

    let mut catalog = sample_catalog();
    catalog.env_include_failures = vec![
        EnvIncludeFailure {
            dir: PathBuf::from("/a/.claude/worktrees/feat-x"),
            outcome: EnvIncludeOutcome::NonZeroExit {
                code: 3,
                diagnostic: "mise: config not trusted".into(),
            },
        },
        EnvIncludeFailure {
            dir: PathBuf::from("/b"),
            outcome: EnvIncludeOutcome::TimedOut {
                diagnostic: "still waiting".into(),
            },
        },
        EnvIncludeFailure {
            dir: PathBuf::from("/c"),
            outcome: EnvIncludeOutcome::MissingScript,
        },
    ];
    json_roundtrip(&DaemonMsg::CatalogChanged { catalog });
}

/// The list is optional in the encoding (`serde(default)`): a snapshot with no failures carries no
/// field, and one encoded without the field reads back with an empty list. That keeps every
/// catalog frame of a service with nothing to report as it was; it does not make an older peer
/// compatible, which the handshake's version and schema check refuses anyway.
#[test]
fn a_catalog_snapshot_without_env_include_failures_reads_back_with_none() {
    let catalog = sample_catalog();
    let encoded = serde_json::to_value(&catalog).expect("json encode");
    assert!(
        encoded.get("env_include_failures").is_none(),
        "an empty list is not encoded: {encoded}"
    );
    let back: CatalogSnapshot = serde_json::from_value(encoded).expect("json decode");
    assert!(back.env_include_failures.is_empty());
    assert_eq!(back, catalog);
}

/// Feature 482 (T007, contracts/review-wire.md): every review message and the diff layout setting
/// survive both wires.
#[test]
fn the_review_messages_and_the_diff_layout_round_trip_on_both_wires() {
    use micold_core::platform::protocol::messages::ReviewEditOp;
    use micold_core::platform::settings::DiffLayout;
    use micold_core::review::comment::{
        CommentId, CommentState, Move, Outcome, PrAnchor, ReviewComment, Scope,
    };
    use micold_core::review::{LineRange, RelPath, Side};

    let id = CommentId(Uuid::from_u128(0x0123_4567_89ab_4def_8123_4567_89ab_cdef));
    let edits = [
        ReviewEditOp::Add {
            path: "src/a b é.rs".into(),
            side: Side::Old,
            start: 3,
            end: 4,
            quote: vec!["x".into(), "y".into()],
            text: "why?".into(),
            pr: None,
        },
        // Feature 1149 (W18, W19).
        ReviewEditOp::Add {
            path: "src/a.rs".into(),
            side: Side::New,
            start: 1,
            end: 1,
            quote: vec!["x".into()],
            text: "on a pull request".into(),
            pr: Some(PrAnchor {
                number: 7,
                head_branch: "feat/x".into(),
                head_commit: "a".repeat(40),
            }),
        },
        ReviewEditOp::ClearSent {
            scope: Scope::PullRequest(7),
        },
        ReviewEditOp::DiscardPending {
            scope: Scope::WorkingTree,
        },
        ReviewEditOp::SetText {
            id,
            text: "changed".into(),
        },
        ReviewEditOp::Delete { id },
        ReviewEditOp::ClearSent {
            scope: Scope::WorkingTree,
        },
        ReviewEditOp::DiscardPending {
            scope: Scope::PullRequest(8),
        },
        // Feature 946 (W14, W15).
        ReviewEditOp::Mark {
            id,
            outcome: Outcome::Answered,
            note: "kept: see R4".into(),
        },
        ReviewEditOp::Mark {
            id,
            outcome: Outcome::Applied,
            note: String::new(),
        },
        ReviewEditOp::Reanchor {
            moves: vec![Move::new(
                id,
                LineRange::new(3, 4).unwrap(),
                LineRange::new(7, 8).unwrap(),
            )
            .unwrap()],
        },
        ReviewEditOp::Reanchor { moves: Vec::new() },
    ];
    for edit in edits {
        let msg = ClientMsg::ReviewEdit {
            req: 7,
            project: PathBuf::from("/p"),
            worktree_dir: "feature".into(),
            edit,
        };
        json_roundtrip(&msg);
        postcard_roundtrip(&msg);
    }
    let send = ClientMsg::ReviewSend {
        req: 8,
        project: PathBuf::from("/p"),
        worktree_dir: String::new(),
        outdated: vec![id],
        pr: None,
    };
    json_roundtrip(&send);
    postcard_roundtrip(&send);
    // Feature 1149 (W20): a pull request's send, every state of it.
    for state in [
        BranchPrState::Open,
        BranchPrState::Draft,
        BranchPrState::Merged,
        BranchPrState::Closed,
    ] {
        let send = ClientMsg::ReviewSend {
            req: 9,
            project: PathBuf::from("/p"),
            worktree_dir: "feature".into(),
            outdated: Vec::new(),
            pr: Some(PrSend {
                number: 7,
                title: "Fix é".into(),
                head_branch: "feat/x".into(),
                state,
                current_head: "c".repeat(40),
            }),
        };
        json_roundtrip(&send);
        postcard_roundtrip(&send);
    }

    // Feature 946 (W13): a comment in each state, and a report by each kind of reporter. A
    // `Report` has no public constructor, so the reported states come from their stored form.
    let reported = |by: serde_json::Value| -> CommentState {
        serde_json::from_value(serde_json::json!({ "reported": {
            "sent_at": 9, "outcome": "answered", "reply": "line 1\nline 2",
            "first_at": 10, "last_at": 11, "by": by
        } }))
        .expect("a reported state parses")
    };
    let states = [
        CommentState::Draft,
        CommentState::Sent { at: 9 },
        reported(serde_json::json!({ "agent": "00000000-0000-0000-0000-0000000000aa" })),
        reported(serde_json::json!("user")),
    ];
    for state in states {
        let comment = ReviewComment {
            id,
            path: RelPath::from_native("src/a.rs").unwrap(),
            side: Side::New,
            range: LineRange::new(1, 2).unwrap(),
            quote: vec!["a".into(), "b".into()],
            text: "t".into(),
            state,
            created: 1,
            pr: Some(PrAnchor {
                number: 7,
                head_branch: "feat/x".into(),
                head_commit: "a".repeat(40),
            }),
        };
        let changed = DaemonMsg::ReviewChanged {
            project: PathBuf::from("/p"),
            worktree_dir: "feature".into(),
            comments: vec![comment],
            sending: true,
            marks: Vec::new(),
        };
        json_roundtrip(&changed);
        postcard_roundtrip(&changed);
    }
    for started in [true, false] {
        let sent = OperationResult::ReviewSent {
            session: sid(),
            started,
        };
        json_roundtrip(&sent);
        postcard_roundtrip(&sent);
    }

    for layout in [DiffLayout::Unified, DiffLayout::SideBySide] {
        let settings = DaemonSettings {
            jira_enabled: false,
            jira_connections: Default::default(),
            github_issues_enabled: true,
            jira_base_urls: Default::default(),
            plan_usage_enabled: true,
            plan_usage_warn_percent: 80,
            scrollback_lines: 10_000,
            env_include_enabled: true,
            env_include_script_path: String::new(),
            env_include_timeout_secs: 10,
            default_ai_cli: AiCli::ClaudeCode,
            pi_activity_component: true,
            save_terminal_history: true,
            tool_server_enabled: true,
            cross_session_access: CrossSessionAccess::Auto,
            default_prompt_template: String::new(),
            pr_status_enabled: false,
            worktree_guard_enabled: false,
            desktop_notifications: true,
            notification_kinds: NotificationKinds::default(),
            long_task_threshold_secs: 60,
            diff_layout: layout,
        };
        let pushed = DaemonMsg::SettingsChanged { settings };
        json_roundtrip(&pushed);
        postcard_roundtrip(&pushed);
    }
    for chosen in [
        Some(DiffLayout::SideBySide),
        Some(DiffLayout::Unified),
        None,
    ] {
        let set = ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 3,
            scrollback_lines: None,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            pi_activity_component: None,
            save_terminal_history: None,
            tool_server_enabled: None,
            cross_session_access: None,
            default_prompt_template: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: None,
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: chosen,
        };
        json_roundtrip(&set);
        postcard_roundtrip(&set);
    }
}

/// Feature 483 (contracts/run-group-wire.md): a run group with a run in every status, as the
/// daemon pushes it.
fn sample_run_group() -> micold_core::coordination::runs::RunGroup {
    use micold_core::coordination::runs::{GroupId, Run, RunGroup, RunStatus, RunStep};
    use micold_core::workspaces::naming::{ConventionalType, DerivedNames, WorktreeNaming};
    let statuses = [
        RunStatus::Creating,
        RunStatus::Starting,
        RunStatus::Prompted,
        RunStatus::PromptNotDelivered {
            reason: "the CLI never became ready".into(),
        },
        RunStatus::Failed {
            step: RunStep::Worktree,
            reason: "the branch exists".into(),
        },
        RunStatus::Failed {
            step: RunStep::Session,
            reason: "copilot is not installed".into(),
        },
        RunStatus::Picked,
    ];
    RunGroup {
        id: GroupId(Uuid::from_u128(0x483)),
        name: "login page".into(),
        naming: WorktreeNaming {
            type_: Some(ConventionalType::Feat),
            ticket: Some("ABC-1".into()),
            name: "login page".into(),
        },
        prompt: "Add a login page".into(),
        base_branch: "main".into(),
        base_commit: "0123456789abcdef0123456789abcdef01234567".into(),
        created: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000),
        runs: statuses
            .into_iter()
            .enumerate()
            .map(|(i, status)| Run {
                number: i as u8 + 1,
                provider: if i % 2 == 0 {
                    AiCli::ClaudeCode
                } else {
                    AiCli::Copilot
                },
                names: DerivedNames {
                    dir_name: format!("feat-abc-1_login-page-{}", i + 1),
                    branch: format!("feat/abc-1_login-page-{}", i + 1),
                },
                session: (i % 2 == 0).then(sid),
                status,
            })
            .collect(),
        winner: Some(7),
    }
}

/// Feature 483 (T008): the run-group messages and results survive both wires.
#[test]
fn the_run_group_messages_round_trip_on_both_wires() {
    use micold_core::coordination::runs::{GroupId, Integration};
    use micold_core::workspaces::naming::{ConventionalType, WorktreeNaming};
    let group = sample_run_group();
    let client = vec![
        ClientMsg::RunGroupCreate {
            req: 60,
            project: PathBuf::from("/a"),
            naming: WorktreeNaming {
                type_: Some(ConventionalType::Feat),
                ticket: None,
                name: "login page".into(),
            },
            prompt: "Add a login page".into(),
            base_branch: "main".into(),
            providers: vec![AiCli::ClaudeCode, AiCli::ClaudeCode, AiCli::Copilot],
        },
        ClientMsg::RunGroupPick {
            req: 61,
            project: PathBuf::from("/a"),
            group: group.id,
            run: 2,
        },
        ClientMsg::RunGroupDismiss {
            req: 62,
            project: PathBuf::from("/a"),
            group: GroupId(Uuid::from_u128(1)),
        },
    ];
    for msg in &client {
        json_roundtrip(msg);
        postcard_roundtrip(msg);
    }
    let daemon = vec![
        DaemonMsg::RunGroupsChanged {
            project: PathBuf::from("/a"),
            groups: vec![group.clone()],
        },
        DaemonMsg::RunGroupsChanged {
            project: PathBuf::from("/a"),
            groups: vec![],
        },
        DaemonMsg::OperationOk {
            req: 60,
            result: OperationResult::RunGroupCreated { group: group.id },
        },
        DaemonMsg::OperationOk {
            req: 61,
            result: OperationResult::RunPicked {
                group: group.id,
                run: 2,
                integration: Integration::FastForward {
                    base_tip: "aaaa".into(),
                },
            },
        },
        DaemonMsg::OperationOk {
            req: 61,
            result: OperationResult::RunPicked {
                group: group.id,
                run: 3,
                integration: Integration::MergeCommit {
                    commit: "bbbb".into(),
                },
            },
        },
    ];
    for msg in &daemon {
        json_roundtrip(msg);
        postcard_roundtrip(msg);
    }
}

/// U89, U90, U91 (feature 041, contracts/setting.md §2): the setting reaches the window as the
/// service holds it, `SettingsSet` carries the choice, and `None` leaves it.
#[test]
fn the_save_terminal_history_setting_round_trips_on_the_wire() {
    for chosen in [Some(false), Some(true), None] {
        let asked = ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 1,
            scrollback_lines: None,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            pi_activity_component: None,
            save_terminal_history: chosen,
            tool_server_enabled: None,
            cross_session_access: None,
            default_prompt_template: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: None,
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: None,
        };
        let json = serde_json::to_string(&asked).unwrap();
        match serde_json::from_str::<ClientMsg>(&json).unwrap() {
            ClientMsg::SettingsSet {
                jira_enabled: None,
                jira_connection: None,
                github_issues_enabled: None,
                jira_base_url: None,
                save_terminal_history,
                ..
            } => assert_eq!(save_terminal_history, chosen),
            other => panic!("expected SettingsSet, got {other:?}"),
        }
    }
}

#[test]
fn a_grid_frame_carries_its_process_under_postcard() {
    let mut frame = sample_grid_frame();
    assert_eq!(frame.process, SessionProcess::Primary);
    frame.process = SessionProcess::Shell(ShellInstanceId(3));
    postcard_roundtrip(&frame);
}

fn plan_usage_settings_set(
    plan_usage_enabled: Option<bool>,
    plan_usage_warn_percent: Option<u8>,
) -> ClientMsg {
    ClientMsg::SettingsSet {
        req: 1,
        scrollback_lines: None,
        env_include_enabled: None,
        env_include_script_path: None,
        env_include_timeout_secs: None,
        default_ai_cli: None,
        pi_activity_component: None,
        save_terminal_history: None,
        tool_server_enabled: None,
        cross_session_access: None,
        default_prompt_template: None,
        pr_status_enabled: None,
        worktree_guard_enabled: None,
        jira_enabled: None,
        jira_connection: None,
        github_issues_enabled: None,
        jira_base_url: None,
        desktop_notifications: None,
        notification_kinds: None,
        long_task_threshold_secs: None,
        diff_layout: None,
        plan_usage_enabled,
        plan_usage_warn_percent,
    }
}

fn sample_usage_reading() -> micold_core::sessions::plan_usage::UsageReading {
    use micold_core::sessions::plan_usage::{LimitWindow, UsageReading};
    UsageReading {
        windows: vec![
            LimitWindow {
                key: "five_hour".into(),
                used_tenths: 420,
                resets_at: Some(1_791_552_600),
            },
            LimitWindow {
                key: "seven_day".into(),
                used_tenths: 180,
                resets_at: Some(1_791_849_600),
            },
        ],
        obtained_at: 1_791_547_320,
    }
}

/// Feature 490 (contracts/plan-usage-wire.md W1, W2, W4): the stored reading rides `Welcome`,
/// and `PlanUsageChanged` carries a reading or `None`.
#[test]
fn the_plan_usage_messages_round_trip_on_both_wires() {
    let DaemonMsg::Welcome {
        daemon_build,
        catalog,
        settings,
        ..
    } = sample_daemon_msgs().remove(0)
    else {
        panic!("the first sample is Welcome");
    };
    for plan_usage in [Some(sample_usage_reading()), None] {
        let welcome = DaemonMsg::Welcome {
            daemon_build: daemon_build.clone(),
            catalog: catalog.clone(),
            settings: settings.clone(),
            plan_usage,
        };
        // The catalog's defaulted fields are JSON-only, as every control message is.
        json_roundtrip(&welcome);
    }
    for reading in [Some(sample_usage_reading()), None] {
        let changed = DaemonMsg::PlanUsageChanged { reading };
        json_roundtrip(&changed);
        postcard_roundtrip(&changed);
    }
}

/// W4: the contract's example decodes verbatim.
#[test]
fn the_plan_usage_contract_example_decodes_as_written() {
    let example = r#"{"PlanUsageChanged":{"reading":{"windows":[
  {"key":"five_hour","used_tenths":420,"resets_at":1791552600},
  {"key":"seven_day","used_tenths":180,"resets_at":1791849600}],
  "obtained_at":1791547320}}}"#;
    assert_eq!(
        serde_json::from_str::<DaemonMsg>(example).unwrap(),
        DaemonMsg::PlanUsageChanged {
            reading: Some(sample_usage_reading())
        }
    );
}

/// W3: the service settings carry both fields, and `SettingsSet` carries a choice or `None`.
#[test]
fn the_plan_usage_settings_round_trip_in_daemon_settings_and_settings_set() {
    let DaemonMsg::Welcome { settings, .. } = sample_daemon_msgs().remove(0) else {
        panic!("the first sample is Welcome");
    };
    for (enabled, percent) in [(true, 80), (false, 50)] {
        let pushed = DaemonMsg::SettingsChanged {
            settings: DaemonSettings {
                jira_enabled: false,
                jira_connections: Default::default(),
                github_issues_enabled: true,
                jira_base_urls: Default::default(),
                plan_usage_enabled: enabled,
                plan_usage_warn_percent: percent,
                ..settings.clone()
            },
        };
        json_roundtrip(&pushed);
        postcard_roundtrip(&pushed);
    }
    for (enabled, percent) in [(Some(false), Some(65)), (Some(true), None), (None, None)] {
        let asked = plan_usage_settings_set(enabled, percent);
        json_roundtrip(&asked);
        match serde_json::from_str::<ClientMsg>(&serde_json::to_string(&asked).unwrap()).unwrap() {
            ClientMsg::SettingsSet {
                jira_enabled: None,
                jira_connection: None,
                github_issues_enabled: None,
                jira_base_url: None,
                plan_usage_enabled,
                plan_usage_warn_percent,
                ..
            } => {
                assert_eq!(plan_usage_enabled, enabled);
                assert_eq!(plan_usage_warn_percent, percent);
            }
            other => panic!("expected SettingsSet, got {other:?}"),
        }
    }
}

#[test]
fn a_session_summary_without_an_origin_decodes_to_none() {
    // Feature 551, FR-013: a payload written before protocol 47 has no `origin` key.
    let mut value = serde_json::to_value(sample_summary()).expect("encode");
    value.as_object_mut().expect("object").remove("origin");
    let decoded: SessionSummary = serde_json::from_value(value).expect("decodes without the field");
    assert_eq!(decoded.origin, None);
}

#[test]
fn an_origin_survives_a_session_changed_and_a_snapshot() {
    let summary = sample_summary();
    json_roundtrip(&DaemonMsg::SessionChanged {
        session: summary.id,
        summary: summary.clone(),
    });
    let mut catalog = sample_catalog();
    catalog.projects[0].sessions = vec![summary];
    json_roundtrip(&catalog);
}

/// Feature 552: the agent runs travel on the summary, and a frame from before them decodes empty.
#[test]
fn a_session_summary_carries_its_agent_runs_and_defaults_to_none() {
    let summary = sample_summary();
    let json = serde_json::to_string(&summary).unwrap();
    let back: SessionSummary = serde_json::from_str(&json).unwrap();
    assert_eq!(back.agents, summary.agents);
    assert_eq!(back.agents.len(), 1);

    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("agents");
    let older: SessionSummary = serde_json::from_value(value).unwrap();
    assert!(older.agents.is_empty());
}

/// Feature 776, amendment 2026-10-14 (v44): the main marker rides the catalog snapshot, an older
/// record without it decodes `false`, and `SessionSetMain` round-trips.
#[test]
fn the_main_marker_and_set_main_round_trip() {
    use micold_core::platform::protocol::messages::{
        ActivitySignal, SessionSummary, WireLifecycle,
    };
    use micold_core::sessions::session::{AiCli, SessionLabel};

    let summary = SessionSummary {
        daemon: Default::default(),
        id: SessionId::new(),
        worktree_dir: Some("a".into()),
        title: SessionLabel::Pending,
        lifecycle: WireLifecycle::Idle,
        activity: ActivitySignal::Unknown,
        provider: AiCli::ClaudeCode,
        kind: Default::default(),
        permission_mode: Default::default(),
        model: Default::default(),
        effort: Default::default(),
        auto_unavailable: false,
        env_received: Vec::new(),
        binding_notice: None,
        lost_to_oom: false,
        context_tokens: None,
        last_activity_at: None,
        compactions: 0,
        reported_model: None,
        input_serial: 0,
        live_shells: Vec::new(),
        attention_seq: 0,
        unread: false,
        agents: Vec::new(),
        origin: None,
        main: true,
        paused_on_user: false,
        hook_activity: None,
        interrupted_at: None,
        state_since: None,
    };
    let json = serde_json::to_value(&summary).expect("encode");
    assert_eq!(json["main"], true);
    let back: SessionSummary = serde_json::from_value(json.clone()).expect("decode");
    assert!(back.main);
    let mut older = json;
    older.as_object_mut().expect("object").remove("main");
    let older: SessionSummary = serde_json::from_value(older).expect("decode without main");
    assert!(!older.main);

    postcard_roundtrip(&ClientMsg::SessionSetMain {
        id: SessionId::new(),
    });
}

/// Feature 905 (W1): `paused_on_user` rides the summary, and a frame without it decodes `false`.
#[test]
fn paused_on_user_round_trips_and_defaults_to_false() {
    let summary = SessionSummary {
        daemon: Default::default(),
        paused_on_user: true,
        hook_activity: None,
        interrupted_at: None,
        state_since: None,
        ..sample_summary()
    };
    json_roundtrip(&summary);
    postcard_roundtrip(&summary);
    let mut json = serde_json::to_value(&summary).expect("encode");
    assert_eq!(json["paused_on_user"], true);
    json.as_object_mut()
        .expect("object")
        .remove("paused_on_user");
    let older: SessionSummary = serde_json::from_value(json).expect("decode without the field");
    assert!(!older.paused_on_user);
}

/// Feature 533 (T006): the Jira switch and one project's connection change cross the wire, both
/// ways, and the echo carries the whole map.
#[test]
fn the_jira_switch_and_a_connection_change_round_trip() {
    use micold_core::platform::settings::{JiraChange, JiraConnectionChange};
    use micold_core::trackers::jira::JiraConnection;

    let connection =
        JiraConnection::parse("https://acme.atlassian.net", "ABC", "me@acme.com").unwrap();
    for change in [
        JiraConnectionChange {
            project: "/work/app".into(),
            change: JiraChange::Upsert(connection.clone()),
        },
        JiraConnectionChange {
            project: "/work/app".into(),
            change: JiraChange::Remove,
        },
    ] {
        let mut asked = sample_client_msgs()
            .into_iter()
            .find(|m| matches!(m, ClientMsg::SettingsSet { .. }))
            .expect("a SettingsSet sample");
        if let ClientMsg::SettingsSet {
            jira_enabled,
            jira_connection,
            ..
        } = &mut asked
        {
            *jira_enabled = Some(true);
            *jira_connection = Some(change.clone());
        }
        json_roundtrip(&asked);
    }

    let mut settings = sample_daemon_msgs()
        .into_iter()
        .find_map(|m| match m {
            DaemonMsg::SettingsChanged { settings } => Some(settings),
            _ => None,
        })
        .expect("a SettingsChanged sample");
    settings.jira_enabled = true;
    settings
        .jira_connections
        .insert("/work/app".into(), connection.clone());
    json_roundtrip(&DaemonMsg::SettingsChanged { settings });
}

/// Feature 813 (W1): `hook_activity` rides the summary, and a frame without it decodes `None`.
#[test]
fn hook_activity_round_trips_and_defaults_to_none() {
    use micold_core::sessions::hook_activity::{HookActivity, Todo, TodoStatus};
    let summary = SessionSummary {
        daemon: Default::default(),
        hook_activity: Some(HookActivity {
            todos: vec![Todo {
                text: "write".into(),
                active: Some("writing".into()),
                status: TodoStatus::InProgress,
            }],
            prompt: Some("fix the bug".into()),
        }),
        ..sample_summary()
    };
    json_roundtrip(&summary);
    postcard_roundtrip(&summary);
    let mut json = serde_json::to_value(&summary).expect("encode");
    assert_eq!(json["hook_activity"]["prompt"], "fix the bug");
    json.as_object_mut()
        .expect("object")
        .remove("hook_activity");
    let older: SessionSummary = serde_json::from_value(json).expect("decode without the field");
    assert_eq!(older.hook_activity, None);
}

/// Feature 686: the pod clone messages arrived with protocol 51 (`main` was at 50).
#[test]
fn the_repo_clone_messages_are_protocol_51_or_later() {
    assert!(std::hint::black_box(micold_core::platform::protocol::version::PROTOCOL_VERSION) >= 51);
}

/// Feature 1102 (W1, W2): the GitHub issues switch crosses the wire both ways, off and unchanged.
#[test]
fn the_github_issues_switch_round_trips() {
    for chosen in [None, Some(true), Some(false)] {
        let mut asked = sample_client_msgs()
            .into_iter()
            .find(|m| matches!(m, ClientMsg::SettingsSet { .. }))
            .expect("a SettingsSet sample");
        if let ClientMsg::SettingsSet {
            github_issues_enabled,
            ..
        } = &mut asked
        {
            *github_issues_enabled = chosen;
        }
        json_roundtrip(&asked);
    }
    let mut settings = sample_daemon_msgs()
        .into_iter()
        .find_map(|m| match m {
            DaemonMsg::SettingsChanged { settings } => Some(settings),
            _ => None,
        })
        .expect("a SettingsChanged sample");
    settings.github_issues_enabled = false;
    json_roundtrip(&DaemonMsg::SettingsChanged { settings });
}

// #942 T013 — the permission-prompt wire types (contracts/wire.md). No message carries them yet
// (M2 adds `PermissionRequested`), so each type round-trips on its own, under JSON (the control
// plane) and postcard.

fn permission_roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    json_roundtrip(value);
    postcard_roundtrip(value);
}

#[test]
fn the_permission_prompt_wire_types_round_trip() {
    use micold_core::platform::protocol::messages::{
        PermissionRequest, PromptChoice, PromptId, QuestionAnswer, Resolution, WithdrawReason,
    };
    use micold_core::sessions::session::PermissionMode;
    use micold_core::sessions::structured::permission::{Question, QuestionOption, RequestKind};

    permission_roundtrip(&PromptId(u64::MAX));
    let question = Question {
        header: "Color".into(),
        text: "Which color?".into(),
        options: vec![
            QuestionOption {
                label: "red".into(),
                description: String::new(),
            },
            QuestionOption {
                label: "blue".into(),
                description: "the sky".into(),
            },
        ],
        multi_select: true,
    };
    for (kind, always_allow) in [
        (RequestKind::Tool, Some("Bash: \"npm test\"".to_string())),
        (
            RequestKind::PlanApproval {
                plan: "1. é\n2. b".into(),
            },
            None,
        ),
        (
            RequestKind::Question {
                questions: vec![question],
            },
            None,
        ),
    ] {
        permission_roundtrip(&PermissionRequest {
            id: PromptId(7),
            session: sid(),
            tool_use_id: Some("toolu_1".into()),
            tool_name: "Bash".into(),
            input_preview: r#"{"command":"npm test"}"#.into(),
            input_bytes: 22,
            kind,
            always_allow,
        });
    }
    permission_roundtrip(&PermissionRequest {
        id: PromptId(0),
        session: sid(),
        tool_use_id: None,
        tool_name: String::new(),
        input_preview: String::new(),
        input_bytes: 0,
        kind: RequestKind::Tool,
        always_allow: None,
    });

    let answers = vec![
        QuestionAnswer {
            labels: vec!["red".into(), "blue".into()],
            other: None,
        },
        QuestionAnswer {
            labels: vec![],
            other: Some("teal".into()),
        },
    ];
    let choices = [
        PromptChoice::Allow,
        PromptChoice::AlwaysAllow,
        PromptChoice::Deny { message: None },
        PromptChoice::Deny {
            message: Some("not that".into()),
        },
        PromptChoice::ApprovePlan { accept_edits: true },
        PromptChoice::ApprovePlan {
            accept_edits: false,
        },
        PromptChoice::KeepPlanning {
            note: Some("smaller".into()),
        },
        PromptChoice::Answer { answers },
        PromptChoice::DeclineQuestion,
    ];
    for choice in &choices {
        permission_roundtrip(choice);
    }

    let reasons = [
        WithdrawReason::TurnEnded,
        WithdrawReason::ProcessEnded,
        WithdrawReason::SessionStopped,
        WithdrawReason::SessionRemoved,
        WithdrawReason::AgentHungUp,
    ];
    let mut resolutions = vec![
        Resolution::Allowed,
        Resolution::AllowedAlways,
        Resolution::Denied,
        Resolution::KeptPlanning,
        Resolution::Answered,
        Resolution::Declined,
    ];
    resolutions.extend(
        PermissionMode::ALL
            .into_iter()
            .map(|mode| Resolution::PlanApproved { mode }),
    );
    resolutions.extend(reasons.map(|reason| Resolution::Withdrawn { reason }));
    for resolution in &resolutions {
        permission_roundtrip(resolution);
    }
    for mode in PermissionMode::ALL {
        permission_roundtrip(&mode);
    }
}

/// Feature 1122 (D4, contracts/wire.md W1, W2): each project's Jira base URL in `DaemonSettings`,
/// and one project's change in `SettingsSet`, survive both wires.
fn settings_with_base_urls(
    jira_base_urls: std::collections::BTreeMap<String, micold_core::trackers::jira::JiraBaseUrl>,
) -> DaemonSettings {
    DaemonSettings {
        jira_enabled: true,
        jira_connections: Default::default(),
        github_issues_enabled: true,
        jira_base_urls,
        plan_usage_enabled: true,
        plan_usage_warn_percent: 80,
        scrollback_lines: 10_000,
        env_include_enabled: true,
        env_include_script_path: String::new(),
        env_include_timeout_secs: 10,
        default_ai_cli: AiCli::ClaudeCode,
        default_prompt_template: String::new(),
        pi_activity_component: true,
        save_terminal_history: true,
        tool_server_enabled: true,
        cross_session_access: CrossSessionAccess::Auto,
        pr_status_enabled: false,
        worktree_guard_enabled: false,
        desktop_notifications: true,
        notification_kinds: NotificationKinds::default(),
        long_task_threshold_secs: 120,
        diff_layout: Default::default(),
    }
}

fn base_url(url: &str) -> micold_core::trackers::jira::JiraBaseUrl {
    micold_core::trackers::jira::JiraBaseUrl::parse(url).expect("valid base URL")
}

#[test]
fn jira_base_urls_round_trip_in_daemon_settings() {
    let empty = settings_with_base_urls(Default::default());
    json_roundtrip(&empty);
    postcard_roundtrip(&empty);
    let two = settings_with_base_urls(
        [
            ("/work/a".to_owned(), base_url("https://a.atlassian.net")),
            (
                "/work/b".to_owned(),
                base_url("https://jira.example.com/jira"),
            ),
        ]
        .into(),
    );
    json_roundtrip(&two);
    postcard_roundtrip(&two);
}

#[test]
fn a_daemon_settings_entry_that_does_not_parse_fails_to_decode() {
    let two = settings_with_base_urls(
        [("/work/a".to_owned(), base_url("https://a.atlassian.net"))].into(),
    );
    let mut json = serde_json::to_value(&two).expect("json encode");
    json["jira_base_urls"]["/work/a"] = serde_json::json!("http://a.atlassian.net");
    assert!(serde_json::from_value::<DaemonSettings>(json).is_err());
}

#[test]
fn a_jira_base_url_change_round_trips_in_settings_set() {
    use micold_core::platform::settings::JiraBaseUrlChange;
    for change in [
        None,
        Some(JiraBaseUrlChange {
            project: "/work/a".into(),
            url: Some(base_url("https://a.atlassian.net")),
        }),
        Some(JiraBaseUrlChange {
            project: "/work/a".into(),
            url: None,
        }),
    ] {
        let set = ClientMsg::SettingsSet {
            plan_usage_enabled: None,
            plan_usage_warn_percent: None,
            req: 5,
            scrollback_lines: None,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_ai_cli: None,
            default_prompt_template: None,
            pi_activity_component: None,
            save_terminal_history: None,
            tool_server_enabled: None,
            cross_session_access: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: None,
            github_issues_enabled: None,
            jira_base_url: change.clone().map(Box::new),
            desktop_notifications: None,
            notification_kinds: None,
            long_task_threshold_secs: None,
            diff_layout: None,
        };
        json_roundtrip(&set);
        postcard_roundtrip(&set);
        match serde_json::from_slice::<ClientMsg>(&serde_json::to_vec(&set).unwrap()).unwrap() {
            ClientMsg::SettingsSet { jira_base_url, .. } => {
                assert_eq!(jira_base_url.map(|c| *c), change)
            }
            other => panic!("expected SettingsSet, got {other:?}"),
        }
    }
}

/// #943 T032 (FR-013, FR-017): a summary carries the session's model choice and `SetSessionModel`
/// rides both wires; an older summary without it decodes as `Default`, and a name the app does not
/// accept does not decode at all.
#[test]
fn the_model_choice_rides_the_summary_and_set_session_model() {
    use micold_core::sessions::structured::model::{ModelChoice, ModelName};
    for model in [
        ModelChoice::Default,
        ModelChoice::Named(ModelName::parse("haiku").unwrap()),
    ] {
        let summary = SessionSummary {
            daemon: Default::default(),
            model: model.clone(),
            ..sample_summary()
        };
        json_roundtrip(&summary);
        postcard_roundtrip(&summary);
        let set = ClientMsg::SetSessionModel {
            req: 4,
            session: sid(),
            model,
        };
        json_roundtrip(&set);
        postcard_roundtrip(&set);
    }
    let mut old = serde_json::to_value(sample_summary()).expect("a summary encodes");
    old.as_object_mut()
        .expect("an object")
        .remove("model")
        .expect("the summary carries its model");
    let back: SessionSummary = serde_json::from_value(old).expect("an older summary decodes");
    assert_eq!(back.model, ModelChoice::Default);
    let bad = format!(
        r#"{{"SetSessionModel":{{"req":1,"session":{},"model":{{"Named":"two words"}}}}}}"#,
        serde_json::to_string(&sid()).unwrap()
    );
    assert!(
        serde_json::from_str::<ClientMsg>(&bad).is_err(),
        "an invalid name never reaches the daemon"
    );
}

/// #1554 T011 (FR-010, FR-012): a summary carries the session's effort choice and
/// `SetSessionEffort` rides both wires; an older summary without it decodes as `Default`, and a
/// level the app does not accept does not decode at all.
#[test]
fn the_effort_choice_rides_the_summary_and_set_session_effort() {
    use micold_core::sessions::structured::effort::{EffortChoice, EffortLevel};
    for effort in [
        EffortChoice::Default,
        EffortChoice::Level(EffortLevel::parse("xhigh").unwrap()),
    ] {
        let summary = SessionSummary {
            daemon: Default::default(),
            effort: effort.clone(),
            ..sample_summary()
        };
        json_roundtrip(&summary);
        postcard_roundtrip(&summary);
        let set = ClientMsg::SetSessionEffort {
            req: 5,
            session: sid(),
            effort,
        };
        json_roundtrip(&set);
        postcard_roundtrip(&set);
    }
    let mut old = serde_json::to_value(sample_summary()).expect("a summary encodes");
    old.as_object_mut()
        .expect("an object")
        .remove("effort")
        .expect("the summary carries its effort");
    let back: SessionSummary = serde_json::from_value(old).expect("an older summary decodes");
    assert_eq!(back.effort, EffortChoice::Default);
    let bad = format!(
        r#"{{"SetSessionEffort":{{"req":1,"session":{},"effort":{{"Level":"ultracode"}}}}}}"#,
        serde_json::to_string(&sid()).unwrap()
    );
    assert!(
        serde_json::from_str::<ClientMsg>(&bad).is_err(),
        "a level the app does not accept never reaches the daemon"
    );
}

/// #943 T043 (FR-019–FR-025): `SessionSwitchKind` rides both wires, with and without a command and
/// confirmed or not, and its `NeedsConfirmation` refusal does too (contracts/wire.md).
#[test]
fn a_kind_switch_and_its_confirmation_refusal_ride_both_wires() {
    use micold_core::sessions::session::SessionKind;
    for (to, command, confirmed) in [
        (SessionKind::Terminal, Some("/mcp".to_string()), false),
        (SessionKind::Terminal, None, true),
        (SessionKind::Structured, None, false),
    ] {
        let switch = ClientMsg::SessionSwitchKind {
            req: 9,
            session: sid(),
            to,
            command,
            confirmed,
        };
        json_roundtrip(&switch);
        postcard_roundtrip(&switch);
    }
    let refused = DaemonMsg::OperationError {
        req: 9,
        kind: ErrorKind::NeedsConfirmation,
        message: "a turn is in progress; switching ends it".into(),
        detail: None,
    };
    json_roundtrip(&refused);
    postcard_roundtrip(&refused);
}

/// Feature 1271 (T018, contracts/marks-wire.md RM1, RM3): a mark set and removed, and a push
/// carrying marks of both sources, survive both wires; a change id that is not 40 hex characters
/// fails to decode.
#[test]
fn the_reviewed_marks_round_trip_on_both_wires_and_a_bad_change_id_fails_to_decode() {
    use micold_core::platform::protocol::messages::ReviewEditOp;
    use micold_core::review::comment::Scope;
    use micold_core::review::marks::{ChangeId, ReviewMark};
    use micold_core::review::RelPath;

    let id = ChangeId::parse(&"0123456789abcdef".repeat(3)[..40]).unwrap();
    for (scope, change) in [
        (Scope::WorkingTree, Some(id)),
        (Scope::WorkingTree, None),
        (Scope::PullRequest(7), Some(id)),
        (Scope::PullRequest(7), None),
    ] {
        let msg = ClientMsg::ReviewEdit {
            req: 3,
            project: PathBuf::from("/p"),
            worktree_dir: "feature".into(),
            edit: ReviewEditOp::SetReviewed {
                scope,
                path: "src/a b é.rs".into(),
                change,
            },
        };
        json_roundtrip(&msg);
        postcard_roundtrip(&msg);
    }

    let path = |p: &str| RelPath::from_native(p).unwrap();
    let changed = DaemonMsg::ReviewChanged {
        project: PathBuf::from("/p"),
        worktree_dir: "feature".into(),
        comments: Vec::new(),
        sending: false,
        marks: vec![
            ReviewMark {
                scope: Scope::WorkingTree,
                path: path("src/a.rs"),
                change: id,
            },
            ReviewMark {
                scope: Scope::PullRequest(7),
                path: path("src/b.rs"),
                change: id,
            },
        ],
    };
    json_roundtrip(&changed);
    postcard_roundtrip(&changed);

    // The same edit with its change id swapped for text that is not 40 hex characters.
    let good = serde_json::to_string(&ClientMsg::ReviewEdit {
        req: 3,
        project: PathBuf::from("/p"),
        worktree_dir: String::new(),
        edit: ReviewEditOp::SetReviewed {
            scope: Scope::WorkingTree,
            path: "a.rs".into(),
            change: Some(id),
        },
    })
    .unwrap();
    // On postcard the id is a length-prefixed string after the `Some` tag.
    let postcard_with = |text: &str| {
        let edit = ReviewEditOp::SetReviewed {
            scope: Scope::WorkingTree,
            path: "a.rs".into(),
            change: None,
        };
        let mut bytes = postcard::to_stdvec(&edit).unwrap();
        bytes.pop(); // the `None` tag
        bytes.push(1);
        bytes.extend(postcard::to_stdvec(&text.to_owned()).unwrap());
        postcard::from_bytes::<ReviewEditOp>(&bytes)
    };
    assert!(
        matches!(
            postcard_with(&id.to_string()),
            Ok(ReviewEditOp::SetReviewed { change: Some(c), .. }) if c == id
        ),
        "the hand-built postcard frame must decode with a good id"
    );
    for bad in ["0123", &"g".repeat(40), &"0".repeat(41)] {
        let text = good.replace(&id.to_string(), bad);
        assert_ne!(text, good);
        assert!(
            serde_json::from_str::<ClientMsg>(&text).is_err(),
            "{bad:?} decoded as a change id"
        );
        assert!(
            postcard_with(bad).is_err(),
            "{bad:?} decoded as a change id on postcard"
        );
    }
}

/// #1533: the start script's report rides `ConfigStatus.startup`, and a daemon without a
/// `[startup]` table sends `None`.
#[test]
fn startup_report_round_trips_in_every_outcome_and_none_stays_none() {
    use micold_core::platform::protocol::messages::{StartupOutcome, StartupReason, StartupReport};
    for (outcome, reason) in [
        (StartupOutcome::Ok, None),
        (StartupOutcome::Skipped, None),
        (StartupOutcome::Warned, Some(StartupReason::Timeout)),
        (StartupOutcome::Failed, Some(StartupReason::Signal(9))),
        (
            StartupOutcome::Failed,
            Some(StartupReason::Spawn("no such shell".into())),
        ),
        (
            StartupOutcome::Failed,
            Some(StartupReason::FileMissing("/s.sh".into())),
        ),
    ] {
        let report = StartupReport {
            outcome,
            reason,
            tail: vec!["a".into(), String::new()],
            finished_at_secs: 7,
        };
        json_roundtrip(&report);
        postcard_roundtrip(&report);
    }
    let mut status = config_status();
    status.startup = None;
    json_roundtrip(&status);
    postcard_roundtrip(&status);
}

// ---- #1723: daemon-qualified refs ---------------------------------------------------------------

fn daemon(id: &str) -> micold_core::platform::protocol::routing::WireDaemonId {
    id.parse().expect("a valid daemon id")
}

fn sample_worktree() -> WorktreeSnapshot {
    WorktreeSnapshot {
        parent: None,
        daemon: Default::default(),
        dir_name: "feat-x".into(),
        branch: Some("feat/x".into()),
        display_name: "X".into(),
        status: WorktreeStatus::Clean,
        path: PathBuf::from("/a/.claude/worktrees/feat-x"),
        included: false,
        parent_dir: None,
    }
}

/// #2174 T036 (FR-022, contracts/location-parent.md Hop 1): the live parent's directory rides a
/// `WorktreeSnapshot` on both wires when there is one, is null when there is none, and an older
/// peer's JSON without it reads as no parent directory.
#[test]
fn a_worktree_snapshot_carries_its_live_parent_dir_only_when_it_has_one() {
    let mut with = sample_worktree();
    with.parent = Some(micold_core::workspaces::worktree::ParentLabel {
        name: "Auth".into(),
        removed: false,
    });
    with.parent_dir = Some("feature-auth".into());
    json_roundtrip(&with);
    postcard_roundtrip(&with);
    let json = serde_json::to_value(&with).expect("json encode");
    assert_eq!(json["parent_dir"], "feature-auth", "{json}");

    let without = sample_worktree();
    json_roundtrip(&without);
    postcard_roundtrip(&without);
    let mut json = serde_json::to_value(&without).expect("json encode");
    assert_eq!(json["parent_dir"], serde_json::Value::Null, "{json}");

    json.as_object_mut()
        .expect("an object")
        .remove("parent_dir");
    let older: WorktreeSnapshot = serde_json::from_value(json).expect("json decode");
    assert_eq!(older.parent_dir, None);
}

#[test]
fn rows_and_qualified_refs_round_trip_and_the_ref_equals_the_decoded_ref() {
    use micold_core::platform::protocol::routing::{ProjectRef, SessionRef, WorktreeRef};
    let mut summary = sample_summary();
    summary.daemon = daemon("dev-box");
    let mut worktree = sample_worktree();
    worktree.daemon = daemon("dev-box");
    json_roundtrip(&summary);
    postcard_roundtrip(&summary);
    json_roundtrip(&worktree);
    postcard_roundtrip(&worktree);

    let project = std::path::Path::new("/a");
    let session_ref: SessionRef = summary.qualified();
    let worktree_ref: WorktreeRef = worktree.qualified(project);
    let project_ref = ProjectRef {
        daemon: daemon("dev-box"),
        path: project.to_path_buf(),
    };
    json_roundtrip(&session_ref);
    postcard_roundtrip(&session_ref);
    json_roundtrip(&worktree_ref);
    postcard_roundtrip(&worktree_ref);
    json_roundtrip(&project_ref);
    postcard_roundtrip(&project_ref);

    let decoded: SessionSummary =
        serde_json::from_str(&serde_json::to_string(&summary).unwrap()).unwrap();
    assert_eq!(decoded.qualified(), session_ref);
    assert_eq!(session_ref.daemon.as_str(), "dev-box");
}

#[test]
fn the_same_local_ref_under_two_daemons_is_unequal_and_hashes_apart() {
    let mut a = sample_summary();
    let mut b = sample_summary();
    a.daemon = daemon("a");
    b.daemon = daemon("b");
    assert_ne!(a.qualified(), b.qualified());
    let refs: std::collections::HashSet<_> = [a.qualified(), b.qualified()].into_iter().collect();
    assert_eq!(refs.len(), 2);
    let project = std::path::Path::new("/a");
    let (mut wa, mut wb) = (sample_worktree(), sample_worktree());
    wa.daemon = daemon("a");
    wb.daemon = daemon("b");
    assert_ne!(wa.qualified(project), wb.qualified(project));
}

#[test]
fn a_project_row_carries_its_daemon_and_identity_and_its_ref_survives_both_wires() {
    use micold_core::platform::protocol::routing::ProjectRef;
    use micold_core::workspaces::project_identity::ProjectIdentity;

    let mut project = sample_catalog().projects.remove(0);
    project.daemon = daemon("dev-box");
    project.identity = ProjectIdentity::new("remote:host/o/r").unwrap();
    json_roundtrip(&project);
    postcard_roundtrip(&project);

    let decoded: ProjectSnapshot =
        serde_json::from_str(&serde_json::to_string(&project).unwrap()).unwrap();
    assert_eq!(decoded.identity.as_str(), "remote:host/o/r");
    let expected = ProjectRef {
        daemon: daemon("dev-box"),
        path: project.path.clone(),
    };
    assert_eq!(project.qualified(), expected);
    assert_eq!(decoded.qualified(), expected);
    json_roundtrip(&decoded.qualified());
    postcard_roundtrip(&decoded.qualified());
}

// #1732: the read-only content request and its refusals round-trip on both wires.
#[test]
fn the_structured_read_messages_round_trip_on_both_wires() {
    use micold_core::platform::protocol::messages::StructuredReadRefusal;
    let session = SessionId::new();
    for follow in [false, true] {
        let request = ClientMsg::ReadStructuredEvents {
            project: PathBuf::from("/p"),
            session,
            follow,
        };
        json_roundtrip(&request);
        postcard_roundtrip(&request);
    }
    for reason in [
        StructuredReadRefusal::NotFound,
        StructuredReadRefusal::TerminalSession,
    ] {
        let refused = DaemonMsg::StructuredEventsRefused { session, reason };
        json_roundtrip(&refused);
        postcard_roundtrip(&refused);
    }
}

// #1726: the client-routing messages round-trip on both wires.
#[test]
fn the_client_routing_messages_round_trip_on_both_wires() {
    use micold_core::platform::protocol::routing::{
        ListKind, MissingDaemon, MissingReason, StreamEndReason,
    };
    let daemon: micold_core::platform::protocol::routing::WireDaemonId = "box".parse().unwrap();
    for kind in [ListKind::Projects, ListKind::Worktrees, ListKind::Sessions] {
        let msg = ClientMsg::OrchList { req: 3, kind };
        json_roundtrip(&msg);
        postcard_roundtrip(&msg);
    }
    let listed = DaemonMsg::OrchListed {
        req: 3,
        rows: micold_core::platform::protocol::messages::ListRows::Sessions(vec![sample_summary()]),
        missing: vec![
            MissingDaemon {
                daemon: daemon.clone(),
                reason: MissingReason::Error("x".into()),
            },
            MissingDaemon {
                daemon,
                reason: MissingReason::Timeout,
            },
        ],
        no_daemons: false,
    };
    json_roundtrip(&listed);
    postcard_roundtrip(&listed);
    for reason in [
        StreamEndReason::DaemonOffline,
        StreamEndReason::SlowConsumer,
        StreamEndReason::ClientGone,
        StreamEndReason::Closed,
    ] {
        json_roundtrip(&DaemonMsg::StreamEnded { reason });
        postcard_roundtrip(&DaemonMsg::StreamEnded { reason });
    }
    json_roundtrip(&DaemonMsg::OutcomeUnknown { req: 9 });
    postcard_roundtrip(&DaemonMsg::OutcomeUnknown { req: 9 });
}

/// #2061 M5c2: a Jira token on the wire does not print in `Debug`.
#[test]
fn a_jira_token_does_not_print() {
    let msg = ClientMsg::JiraTokenSet {
        req: 1,
        project: PathBuf::from("/a"),
        token: Some(micold_core::platform::protocol::messages::SecretText::new(
            "ATATT3x-secret",
        )),
    };
    assert!(!format!("{msg:?}").contains("ATATT3x-secret"));
}

/// #2061 M5d2: a GitHub token on the wire does not print in `Debug`.
#[test]
fn a_github_token_does_not_print() {
    let msg = ClientMsg::GithubTokenSet {
        req: 1,
        token: Some(micold_core::platform::protocol::messages::SecretText::new(
            "github_pat_secret",
        )),
    };
    assert!(!format!("{msg:?}").contains("github_pat_secret"));
}

/// The pull request head the M5e6a samples carry.
fn sample_pr_send() -> micold_core::platform::protocol::messages::PrSend {
    micold_core::platform::protocol::messages::PrSend {
        number: 2061,
        title: "Parity".into(),
        head_branch: "feat/x".into(),
        state: micold_core::review::pull_request::BranchPrState::Open,
        current_head: "ab".repeat(20),
    }
}

/// #2126 (FR-018): a project row from a daemon that predates `github_repo` still decodes, with no
/// repository, so the orchestrator falls back to the identity's remote.
#[test]
fn a_project_row_without_a_github_repository_decodes_with_none() {
    let mut row = serde_json::to_value(&sample_catalog().projects[0]).unwrap();
    assert_eq!(
        row["github_repo"],
        serde_json::json!({"owner":"o","name":"r"})
    );
    row.as_object_mut().unwrap().remove("github_repo");
    let decoded: ProjectSnapshot = serde_json::from_value(row).unwrap();
    assert_eq!(decoded.github_repo, None);
}

/// A start script form with every key set (#2061 M6a3b).
fn startup_form(source: StartupScriptSource) -> StartupScriptForm {
    StartupScriptForm {
        source,
        shell: Some("/bin/bash".into()),
        timeout_secs: Some(300),
        on_failure: StartupOnFailure::Warn,
        run: StartupRunPolicy::OncePerContainer,
        export_env: false,
    }
}

/// #2206 T006 (FR-011): the capability's value is the one daemons announce, and Auto, the fifth
/// mode, rides a `SessionCreate`, a `SetPermissionMode` and a summary on both wires.
#[test]
fn auto_and_its_capability_and_flag_round_trip() {
    assert_eq!(
        micold_core::coordination::work_order::CAP_PERMISSION_AUTO,
        "permission-auto/1"
    );
    postcard_roundtrip(&ClientMsg::SetPermissionMode {
        req: 1,
        session: sid(),
        mode: PermissionMode::Auto,
    });
    let summary = SessionSummary {
        permission_mode: PermissionMode::Auto,
        auto_unavailable: true,
        ..sample_summary()
    };
    let json = serde_json::to_value(&summary).unwrap();
    assert_eq!(json["permission_mode"], "Auto");
    assert_eq!(json["auto_unavailable"], true);
    let back: SessionSummary = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, summary);
    let mut older = json;
    older.as_object_mut().unwrap().remove("auto_unavailable");
    let older: SessionSummary = serde_json::from_value(older).unwrap();
    assert!(
        !older.auto_unavailable,
        "a frame without the flag reads false"
    );
    let bytes = postcard::to_stdvec(&summary).unwrap();
    assert_eq!(
        postcard::from_bytes::<SessionSummary>(&bytes).unwrap(),
        summary
    );
}

/// #2630 T017 (FR-010, contracts/client-api.md): a summary carries why its last start left out MCP
/// servers on both wires, and an older frame without it decodes as no notice.
#[test]
fn the_binding_notice_rides_the_summary_and_is_none_when_absent() {
    use micold_core::platform::mcp::binding::BindingNotice;
    let summary = SessionSummary {
        binding_notice: Some(BindingNotice::RelayUnavailable {
            upstreams: vec!["github".into()],
        }),
        ..sample_summary()
    };
    json_roundtrip(&summary);
    postcard_roundtrip(&summary);

    let mut old = serde_json::to_value(sample_summary()).expect("a summary encodes");
    old.as_object_mut()
        .expect("an object")
        .remove("binding_notice")
        .expect("the summary carries its notice");
    let back: SessionSummary = serde_json::from_value(old).expect("an older summary decodes");
    assert_eq!(back.binding_notice, None);
}

/// #2999 (P4.4): a `SettingsSet` carries only what a daemon of the oldest supported version (97)
/// knows, so every daemon in range accepts it.
#[test]
fn a_settings_change_holds_only_names_that_version_97_knew() {
    const KNOWN_TO_97: [&str; 23] = [
        "req",
        "scrollback_lines",
        "env_include_enabled",
        "env_include_script_path",
        "env_include_timeout_secs",
        "default_ai_cli",
        "default_prompt_template",
        "pi_activity_component",
        "save_terminal_history",
        "tool_server_enabled",
        "cross_session_access",
        "pr_status_enabled",
        "worktree_guard_enabled",
        "jira_enabled",
        "jira_connection",
        "github_issues_enabled",
        "jira_base_url",
        "desktop_notifications",
        "notification_kinds",
        "long_task_threshold_secs",
        "diff_layout",
        "plan_usage_enabled",
        "plan_usage_warn_percent",
    ];
    // Every field but `req` is optional, on both sides.
    let empty: ClientMsg = serde_json::from_str(r#"{"SettingsSet":{"req":1}}"#).unwrap();
    let sent = serde_json::to_value(&empty).unwrap();
    for name in sent["SettingsSet"].as_object().unwrap().keys() {
        assert!(KNOWN_TO_97.contains(&name.as_str()), "{name}");
    }
}
