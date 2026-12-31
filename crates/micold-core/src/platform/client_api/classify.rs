//! The one table that says whether a client message reads or changes (FR-011, research R4), for
//! authorization (#1734). An exhaustive `match` with no wildcard: a new request kind does not
//! compile until it is classified here, and [`KINDS`] is checked against the schema.

use super::messages::{ClientRequest, RequestBody};

/// Whether a request only reads or changes something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Reads only.
    Read,
    /// Changes something: drives a session (#2061); `authz::may_drive` guards it.
    Write,
    /// Follows a session without changing its content: opens or closes its transcript stream,
    /// closes the caller's own terminal or setup stream, reports the caller's own view, which marks
    /// the session read as any focused window does (#1736 FR-006). A viewer may;
    /// `authz::may_drive` still guards the daemon.
    Follow,
    /// Changes the orchestrator's own settings, such as its GitHub tokens (#2126, FR-004), or is
    /// Owner only for another reason, as every enrollment request is (#1729 FR-019, even the
    /// list); `authz::may_write_settings` guards it.
    SettingsWrite,
}

/// Every request `type`, as on the wire.
pub const KINDS: &[&str] = &[
    "ping",
    "list_daemons",
    "list_daemon_details",
    "forget_daemon",
    "reconnect_daemon",
    "list_sessions",
    "read_session",
    "subscribe",
    "list_providers",
    "create_session",
    "end_session",
    "restart_session",
    "rename_session",
    "dismiss_lost_to_oom",
    "open_terminal",
    "close_terminal",
    "terminal_input",
    "terminal_resize",
    "open_transcript",
    "close_transcript",
    "send_prompt",
    "stop_turn",
    "stop_session",
    "edit_queued",
    "remove_queued",
    "take_queued",
    "release_queue",
    "send_now",
    "interrupt_and_send",
    "read_permission_input",
    "answer_permission",
    "answer_confirmation",
    "set_effort",
    "set_model",
    "set_permission_mode",
    "report_view",
    "add_project",
    "forget_project",
    "list_branches",
    "create_worktree",
    "get_project_setup",
    "set_project_setup",
    "run_setup",
    "stop_setup",
    "open_setup",
    "close_setup",
    "list_issues",
    "review_status",
    "list_changes",
    "list_pr_changes",
    "file_diff",
    "pr_file_diff",
    "get_review",
    "edit_review",
    "set_reviewed",
    "send_review",
    "list_tickets",
    "get_settings",
    "get_plan_usage",
    "get_token_use",
    "mark_suggestion",
    "render_prompt_template",
    "get_startup",
    "get_startup_script",
    "set_startup_script",
    "get_daemon_env_allowlist",
    "set_daemon_env_allowlist",
    "dismiss_env_notice",
    "refresh_claude_state",
    "update_settings",
    "get_jira_token",
    "set_jira_token",
    "get_label_mapping",
    "set_label_mapping",
    "get_github_tokens",
    "set_github_tokens",
    "set_github_token",
    "list_github_tokens",
    "add_github_token",
    "replace_github_token",
    "remove_github_token",
    "map_project_token",
    "list_upstream_credentials",
    "add_upstream_credential",
    "replace_upstream_credential",
    "remove_upstream_credential",
    "map_project_upstreams",
    "list_project_registry",
    "list_coordinators",
    "add_project_repository",
    "remove_project_repository",
    "set_project_harness",
    "list_project_warnings",
    "list_questions",
    "list_children",
    "list_queue",
    "list_prs",
    "reorder_queue_task",
    "cancel_queue_task",
    "remove_task_dependency",
    "hold_task",
    "set_task_auto_fix",
    "set_task_setting",
    "resume_task",
    "run_task_first",
    "clear_task_first",
    "decide_task",
    "send_task_feedback",
    "withdraw_approval",
    "retry_merge",
    "get_task_plan",
    "get_task_steps",
    "get_project_flow",
    "get_first_room",
    "answer_question",
    "answer_worker_proposal",
    "worker_settings",
    "get_proposal_room",
    "revert_worker_change",
    "list_state_files",
    "read_state_file",
    "write_state_file",
    "get_implementation_rules",
    "set_implementation_rules",
    "dismiss_question",
    "update_project",
    "delete_project",
    "set_project_jira_token",
    "dismiss_tracker_notice",
    "create_coordinator",
    "set_coordinator_choices",
    "set_coordinator_auto_fix",
    "set_coordinator_setting",
    "preview_approval",
    "set_default_model",
    "set_coordinator_projects",
    "start_coordinator_session",
    "start_coordinator",
    "remove_coordinator",
    "discard_worker_pod",
    "continue_at_last_size",
    "start_worker_session",
    "get_coordinator_runtime",
    "create_enrollment_token",
    "list_enrollment_tokens",
    "revoke_enrollment_token",
    "revoke_daemon",
    "list_users",
    "invite_create",
    "user_set_role",
    "user_remove",
    "identity_unlink",
    "get_held_tokens",
    "list_interrupted_tasks",
    "restart_task",
    "list_provisioners",
    "list_provisioned_daemons",
    "add_provisioned_daemon",
    "edit_provisioned_daemon",
    "start_provisioned_daemon",
    "stop_provisioned_daemon",
    "remove_provisioned_daemon",
    "get_start_attempt",
    "replace_provisioned_daemon",
];

/// Whether `request` reads or changes.
pub fn classify(request: &ClientRequest) -> Access {
    match request.body {
        RequestBody::Ping
        | RequestBody::ListDaemons
        | RequestBody::ListProvisioners
        | RequestBody::ListProvisionedDaemons
        | RequestBody::ListDaemonDetails
        | RequestBody::ListSessions
        | RequestBody::ReadSession { .. }
        | RequestBody::Subscribe { .. }
        | RequestBody::ListProviders { .. }
        | RequestBody::ListBranches { .. }
        | RequestBody::ListIssues { .. }
        | RequestBody::ReviewStatus { .. }
        | RequestBody::ListChanges { .. }
        | RequestBody::ListPrChanges { .. }
        | RequestBody::FileDiff { .. }
        | RequestBody::PrFileDiff { .. }
        | RequestBody::GetReview { .. }
        | RequestBody::ListTickets { .. }
        | RequestBody::GetSettings { .. }
        | RequestBody::GetPlanUsage { .. }
        | RequestBody::GetTokenUse { .. }
        | RequestBody::RenderPromptTemplate { .. }
        | RequestBody::GetStartup { .. }
        | RequestBody::GetJiraToken { .. }
        | RequestBody::GetDaemonEnvAllowlist { .. }
        | RequestBody::GetGithubTokens { .. }
        | RequestBody::GetHeldTokens { .. }
        | RequestBody::ListInterruptedTasks
        | RequestBody::ListGithubTokens
        | RequestBody::ListUpstreamCredentials
        | RequestBody::ListProjectRegistry
        // #2778: the coordinator list and a project's warnings are reads, a viewer's too.
        | RequestBody::ListCoordinators
        | RequestBody::ListProjectWarnings { .. }
        | RequestBody::ListQuestions { .. }
        | RequestBody::ListChildren { .. }
        | RequestBody::ListQueue { .. }
        | RequestBody::GetTaskPlan { .. }
        | RequestBody::GetTaskSteps { .. }
        // What a project's flow combines to (#3061, FR-023): every role reads it.
        | RequestBody::GetProjectFlow { .. }
        | RequestBody::GetFirstRoom { .. }
        | RequestBody::ListPrs { .. }
        | RequestBody::GetLabelMapping { .. }
        | RequestBody::GetProjectSetup { .. }
        // How a project's workers run (#2996, FR-031): every role reads it.
        | RequestBody::WorkerSettings { .. }
        | RequestBody::GetProposalRoom { .. }
        | RequestBody::GetCoordinatorRuntime { .. }
        // A coordinator's state area and a project's rules (#3160): every role reads them.
        | RequestBody::ListStateFiles { .. }
        | RequestBody::ReadStateFile { .. }
        | RequestBody::GetImplementationRules { .. } => Access::Read,
        // What a viewer may do beyond reading (#1736 FR-006): follow a transcript, close its own
        // streams, report its own view. None of them changes a session's content; a reported view
        // does mark the session read, as any focused window does (a follow-up of #1736).
        RequestBody::OpenTranscript { .. }
        | RequestBody::ReadPermissionInput { .. }
        | RequestBody::CloseTranscript { .. }
        | RequestBody::CloseTerminal { .. }
        | RequestBody::CloseSetup { .. }
        | RequestBody::ReportView { .. } => Access::Follow,
        // `open_terminal` reads output, but it is the stream a user drives a session through, so
        // it takes the same check as input (contracts/terminal-ws.md *Authorization*).
        RequestBody::CreateSession { .. }
        | RequestBody::EndSession { .. }
        | RequestBody::RestartSession { .. }
        | RequestBody::RenameSession { .. }
        | RequestBody::DismissLostToOom { .. }
        | RequestBody::OpenTerminal { .. }
        // Provisioning (#1957): owner-only through `authz::may_provision`, never a viewer.
        | RequestBody::AddProvisionedDaemon { .. }
        | RequestBody::EditProvisionedDaemon { .. }
        | RequestBody::StartProvisionedDaemon { .. }
        | RequestBody::StopProvisionedDaemon { .. }
        | RequestBody::RemoveProvisionedDaemon { .. }
        | RequestBody::GetStartAttempt { .. }
        | RequestBody::ReplaceProvisionedDaemon { .. }
        | RequestBody::TerminalInput { .. }
        | RequestBody::TerminalResize { .. }
        | RequestBody::SendPrompt { .. }
        | RequestBody::StopTurn { .. }
        | RequestBody::StopSession { .. }
        | RequestBody::EditQueued { .. }
        | RequestBody::RemoveQueued { .. }
        | RequestBody::TakeQueued { .. }
        | RequestBody::ReleaseQueue { .. }
        | RequestBody::SendNow { .. }
        | RequestBody::InterruptAndSend { .. }
        | RequestBody::AnswerPermission { .. }
        | RequestBody::AnswerConfirmation { .. }
        | RequestBody::SetEffort { .. }
        | RequestBody::SetModel { .. }
        | RequestBody::SetPermissionMode { .. }
        | RequestBody::AddProject { .. }
        | RequestBody::ForgetProject { .. }
        | RequestBody::ForgetDaemon { .. }
        | RequestBody::ReconnectDaemon { .. }
        | RequestBody::DismissEnvNotice { .. }
        | RequestBody::RefreshClaudeState { .. }
        | RequestBody::RestartTask { .. }
        | RequestBody::EditReview { .. }
        | RequestBody::SetReviewed { .. }
        | RequestBody::SendReview { .. }
        | RequestBody::UpdateSettings { .. }
        | RequestBody::SetJiraToken { .. }
        | RequestBody::SetGithubTokens { .. }
        | RequestBody::SetGithubToken { .. }
        | RequestBody::SetLabelMapping { .. }
        // The inline text may hold what the script needs: reading it is a write (M6a3b).
        | RequestBody::GetStartupScript { .. }
        | RequestBody::SetStartupScript { .. }
        | RequestBody::SetProjectSetup { .. }
        | RequestBody::MarkSuggestion { .. }
        | RequestBody::RunSetup { .. }
        | RequestBody::StopSetup { .. }
        | RequestBody::OpenSetup { .. }
        | RequestBody::CreateWorktree { .. }
        // User-only coordinator requests (#2451, FR-012): owner and operator, never a viewer.
        | RequestBody::CreateCoordinator { .. }
        | RequestBody::SetCoordinatorProjects { .. }
        | RequestBody::SetCoordinatorChoices { .. }
        | RequestBody::SetCoordinatorAutoFix { .. }
        // #3247: an operator's write; the handler refuses the approval to all but an owner.
        | RequestBody::SetCoordinatorSetting { .. }
        | RequestBody::SetTaskSetting { .. }
        | RequestBody::SetDefaultModel { .. }
        // The coordinator runtime (#2460): starting a session and removing are user-only writes.
        | RequestBody::StartCoordinatorSession { .. }
        | RequestBody::StartCoordinator { .. }
        | RequestBody::RemoveCoordinator { .. }
        // A worker's pod (#2915, FR-019): owner and operator, never a viewer.
        | RequestBody::DiscardWorkerPod { .. }
        | RequestBody::ContinueAtLastSize { .. }
        | RequestBody::StartWorkerSession { .. }
        // A user's answer to a worker's question (#2778 M3, FR-033): owner and operator.
        | RequestBody::AnswerQuestion { .. }
        | RequestBody::AnswerWorkerProposal { .. }
        | RequestBody::RevertWorkerChange { .. }
        | RequestBody::DismissQuestion { .. }
        // Only the owner and operators change them (#3160); no agent has a request for it.
        | RequestBody::WriteStateFile { .. }
        | RequestBody::SetImplementationRules { .. }
        // #2778 M5: the user reorders and cancels; a viewer is refused `forbidden` (FR-065).
        | RequestBody::ReorderQueueTask { .. }
        | RequestBody::CancelQueueTask { .. }
        | RequestBody::RemoveTaskDependency { .. }
        | RequestBody::HoldTask { .. }
        | RequestBody::SetTaskAutoFix { .. }
        | RequestBody::ResumeTask { .. }
        | RequestBody::RunTaskFirst { .. }
        | RequestBody::ClearTaskFirst { .. }
        | RequestBody::DecideTask { .. }
        | RequestBody::SendTaskFeedback { .. }
        | RequestBody::WithdrawApproval { .. }
        | RequestBody::RetryMerge { .. } => Access::Write,
        // The orchestrator's token store (#2126, FR-004): settings writes, Owner only.
        RequestBody::AddGithubToken { .. }
        // #3247: what a change of the approval reaches is read by who may make it.
        | RequestBody::PreviewApproval { .. }
        | RequestBody::ReplaceGithubToken { .. }
        | RequestBody::RemoveGithubToken { .. }
        | RequestBody::MapProjectToken { .. }
        | RequestBody::AddUpstreamCredential { .. }
        | RequestBody::ReplaceUpstreamCredential { .. }
        | RequestBody::RemoveUpstreamCredential { .. }
        | RequestBody::MapProjectUpstreams { .. }
        | RequestBody::UpdateProject { .. }
        | RequestBody::DeleteProject { .. }
        // A project's repositories (#2778): the project-settings permission.
        | RequestBody::AddProjectRepository { .. }
        | RequestBody::RemoveProjectRepository { .. }
        | RequestBody::SetProjectHarness { .. }
        // A project's Jira token and tracker notice (#2341, FR-016).
        | RequestBody::SetProjectJiraToken { .. }
        | RequestBody::DismissTrackerNotice { .. }
        // The orchestrator's CA (#1729, FR-019): Owner only, the list included.
        | RequestBody::CreateEnrollmentToken { .. }
        | RequestBody::ListEnrollmentTokens
        | RequestBody::RevokeEnrollmentToken { .. }
        | RequestBody::RevokeDaemon { .. }
        // The orchestrator's users (#1733, FR-012, FR-018): Owner only.
        | RequestBody::ListUsers
        | RequestBody::InviteCreate { .. }
        | RequestBody::UserSetRole { .. }
        | RequestBody::UserRemove { .. }
        | RequestBody::IdentityUnlink { .. }
        // The daemon-wide default decides what every session of the daemon inherits (#2175).
        | RequestBody::SetDaemonEnvAllowlist { .. } => Access::SettingsWrite,
    }
}

/// What a request changes about a daemon (#2915 FR-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changes<'a> {
    /// This daemon: whether it runs, its projects, its worktrees or sessions of a user's own.
    Daemon(&'a str),
    /// On which daemons this project is to be, all of them named.
    Placements(
        &'a str,
        &'a [crate::workspaces::project_registry::Placement],
    ),
}

/// Which daemon `request` changes in a way that a worker's daemon does not allow
/// (contracts/client-api.md, *Refused on a worker's daemon*). Exhaustive like [`classify`]: a new
/// request does not compile until somebody says whether it does.
pub fn changes_daemon(request: &RequestBody) -> Option<Changes<'_>> {
    match request {
        RequestBody::StopProvisionedDaemon { daemon, .. }
        | RequestBody::RemoveProvisionedDaemon { daemon, .. }
        | RequestBody::ReplaceProvisionedDaemon { daemon, .. }
        | RequestBody::EditProvisionedDaemon { daemon, .. }
        | RequestBody::StartProvisionedDaemon { daemon, .. }
        | RequestBody::ForgetDaemon { daemon, .. }
        | RequestBody::AddProject { daemon, .. }
        | RequestBody::ForgetProject { daemon, .. }
        | RequestBody::CreateWorktree { daemon, .. }
        | RequestBody::CreateSession { daemon, .. } => Some(Changes::Daemon(daemon)),
        RequestBody::RevokeDaemon { daemon_id, .. } => Some(Changes::Daemon(daemon_id)),
        RequestBody::StartCoordinatorSession { daemon, .. } => {
            daemon.as_deref().map(Changes::Daemon)
        }
        RequestBody::UpdateProject { project, patch } => patch
            .placements
            .as_deref()
            .map(|placements| Changes::Placements(project, placements)),
        RequestBody::Ping
        | RequestBody::ListDaemons
        | RequestBody::ListDaemonDetails
        | RequestBody::ReconnectDaemon { .. }
        | RequestBody::CreateEnrollmentToken { .. }
        | RequestBody::ListEnrollmentTokens
        | RequestBody::RevokeEnrollmentToken { .. }
        | RequestBody::ListUsers
        | RequestBody::ListProvisioners
        | RequestBody::ListProvisionedDaemons
        | RequestBody::AddProvisionedDaemon { .. }
        | RequestBody::GetStartAttempt { .. }
        | RequestBody::InviteCreate { .. }
        | RequestBody::UserSetRole { .. }
        | RequestBody::UserRemove { .. }
        | RequestBody::IdentityUnlink { .. }
        | RequestBody::ListSessions
        | RequestBody::ReadSession { .. }
        | RequestBody::Subscribe { .. }
        | RequestBody::ListProviders { .. }
        | RequestBody::EndSession { .. }
        | RequestBody::RestartSession { .. }
        | RequestBody::DismissLostToOom { .. }
        | RequestBody::RenameSession { .. }
        | RequestBody::OpenTerminal { .. }
        | RequestBody::CloseTerminal { .. }
        | RequestBody::TerminalInput { .. }
        | RequestBody::TerminalResize { .. }
        | RequestBody::OpenTranscript { .. }
        | RequestBody::CloseTranscript { .. }
        | RequestBody::SendPrompt { .. }
        | RequestBody::StopTurn { .. }
        | RequestBody::StopSession { .. }
        | RequestBody::EditQueued { .. }
        | RequestBody::RemoveQueued { .. }
        | RequestBody::TakeQueued { .. }
        | RequestBody::ReleaseQueue { .. }
        | RequestBody::SendNow { .. }
        | RequestBody::InterruptAndSend { .. }
        | RequestBody::ReadPermissionInput { .. }
        | RequestBody::AnswerPermission { .. }
        | RequestBody::AnswerConfirmation { .. }
        | RequestBody::SetPermissionMode { .. }
        | RequestBody::SetEffort { .. }
        | RequestBody::SetModel { .. }
        | RequestBody::ReportView { .. }
        | RequestBody::ListBranches { .. }
        | RequestBody::ListIssues { .. }
        | RequestBody::ReviewStatus { .. }
        | RequestBody::ListChanges { .. }
        | RequestBody::ListPrChanges { .. }
        | RequestBody::PrFileDiff { .. }
        | RequestBody::GetReview { .. }
        | RequestBody::EditReview { .. }
        | RequestBody::SetReviewed { .. }
        | RequestBody::SendReview { .. }
        | RequestBody::FileDiff { .. }
        | RequestBody::ListTickets { .. }
        | RequestBody::GetSettings { .. }
        | RequestBody::GetPlanUsage { .. }
        | RequestBody::GetTokenUse { .. }
        | RequestBody::RefreshClaudeState { .. }
        | RequestBody::RenderPromptTemplate { .. }
        | RequestBody::UpdateSettings { .. }
        | RequestBody::GetStartup { .. }
        | RequestBody::GetStartupScript { .. }
        | RequestBody::SetStartupScript { .. }
        | RequestBody::GetDaemonEnvAllowlist { .. }
        | RequestBody::SetDaemonEnvAllowlist { .. }
        | RequestBody::DismissEnvNotice { .. }
        | RequestBody::GetJiraToken { .. }
        | RequestBody::SetJiraToken { .. }
        | RequestBody::GetGithubTokens { .. }
        | RequestBody::GetHeldTokens { .. }
        | RequestBody::ListInterruptedTasks
        | RequestBody::RestartTask { .. }
        | RequestBody::SetGithubTokens { .. }
        | RequestBody::SetGithubToken { .. }
        | RequestBody::ListGithubTokens
        | RequestBody::AddGithubToken { .. }
        | RequestBody::ReplaceGithubToken { .. }
        | RequestBody::RemoveGithubToken { .. }
        | RequestBody::MapProjectToken { .. }
        | RequestBody::ListUpstreamCredentials
        | RequestBody::AddUpstreamCredential { .. }
        | RequestBody::ReplaceUpstreamCredential { .. }
        | RequestBody::RemoveUpstreamCredential { .. }
        | RequestBody::MapProjectUpstreams { .. }
        | RequestBody::ListProjectRegistry
        | RequestBody::ListCoordinators
        | RequestBody::AddProjectRepository { .. }
        | RequestBody::RemoveProjectRepository { .. }
        | RequestBody::SetProjectHarness { .. }
        | RequestBody::ListProjectWarnings { .. }
        | RequestBody::ListQuestions { .. }
        | RequestBody::ListChildren { .. }
        | RequestBody::ListQueue { .. }
        | RequestBody::ReorderQueueTask { .. }
        | RequestBody::CancelQueueTask { .. }
        | RequestBody::RemoveTaskDependency { .. }
        | RequestBody::HoldTask { .. }
        | RequestBody::SetTaskAutoFix { .. }
        | RequestBody::ResumeTask { .. }
        | RequestBody::RunTaskFirst { .. }
        | RequestBody::ClearTaskFirst { .. }
        | RequestBody::DecideTask { .. }
        | RequestBody::SendTaskFeedback { .. }
        | RequestBody::WithdrawApproval { .. }
        | RequestBody::RetryMerge { .. }
        | RequestBody::GetTaskPlan { .. }
        | RequestBody::GetTaskSteps { .. }
        | RequestBody::GetProjectFlow { .. }
        | RequestBody::GetFirstRoom { .. }
        | RequestBody::ListPrs { .. }
        | RequestBody::AnswerQuestion { .. }
        | RequestBody::AnswerWorkerProposal { .. }
        | RequestBody::WorkerSettings { .. }
        | RequestBody::GetProposalRoom { .. }
        | RequestBody::ListStateFiles { .. }
        | RequestBody::ReadStateFile { .. }
        | RequestBody::WriteStateFile { .. }
        | RequestBody::GetImplementationRules { .. }
        | RequestBody::SetImplementationRules { .. }
        | RequestBody::RevertWorkerChange { .. }
        | RequestBody::DismissQuestion { .. }
        | RequestBody::DeleteProject { .. }
        | RequestBody::SetProjectJiraToken { .. }
        | RequestBody::CreateCoordinator { .. }
        | RequestBody::SetCoordinatorProjects { .. }
        | RequestBody::SetCoordinatorChoices { .. }
        | RequestBody::SetCoordinatorAutoFix { .. }
        | RequestBody::SetCoordinatorSetting { .. }
        | RequestBody::SetTaskSetting { .. }
        | RequestBody::PreviewApproval { .. }
        | RequestBody::SetDefaultModel { .. }
        | RequestBody::StartCoordinator { .. }
        | RequestBody::RemoveCoordinator { .. }
        | RequestBody::DiscardWorkerPod { .. }
        | RequestBody::ContinueAtLastSize { .. }
        | RequestBody::StartWorkerSession { .. }
        | RequestBody::GetCoordinatorRuntime { .. }
        | RequestBody::DismissTrackerNotice { .. }
        | RequestBody::GetLabelMapping { .. }
        | RequestBody::SetLabelMapping { .. }
        | RequestBody::GetProjectSetup { .. }
        | RequestBody::SetProjectSetup { .. }
        | RequestBody::RunSetup { .. }
        | RequestBody::StopSetup { .. }
        | RequestBody::OpenSetup { .. }
        | RequestBody::MarkSuggestion { .. }
        | RequestBody::CloseSetup { .. } => None,
    }
}

#[cfg(any(test, feature = "test-support"))]
/// One minimal valid request of `kind` (its `id` 1), read from its JSON as a client sends it.
/// For tests that cover every kind, here and in the daemon's socket tests.
pub fn sample(kind: &str) -> ClientRequest {
    let fields = match kind {
        "read_session" | "open_transcript" => r#","daemon":"d","project":"p","session":"s""#,
        "send_prompt" => r#","daemon":"d","session":"s","text":"t""#,
        "answer_permission" => {
            r#","daemon":"d","session":"s","prompt":1,"choice":{"kind":"allow"}"#
        }
        "get_token_use" => r#","subject":{"kind":"task","id":"t"}"#,
        "mark_suggestion" => {
            r#","subject":{"kind":"project","id":"p"},"rule":"read_again","key":"k","state":"open""#
        }
        "stop_turn" => r#","daemon":"d","session":"s","turn":1"#,
        "edit_queued" => {
            r#","daemon":"d","session":"s","entry":1,"text":"t","keep":[],"pictures":0"#
        }
        "remove_queued" | "take_queued" => r#","daemon":"d","session":"s","entry":1"#,
        "read_permission_input" => r#","daemon":"d","session":"s","prompt":1"#,
        "stop_session" | "release_queue" => r#","daemon":"d","session":"s""#,
        "send_now" => r#","daemon":"d","session":"s","entries":[1]"#,
        "interrupt_and_send" => r#","daemon":"d","session":"s","turn":1,"entry":1"#,
        "answer_confirmation" => r#","daemon":"d","prompt":1,"allow":true"#,
        "set_effort" => r#","daemon":"d","session":"s","effort":"high""#,
        "set_model" => r#","daemon":"d","session":"s","model":"opus""#,
        "set_permission_mode" => r#","daemon":"d","session":"s","mode":"auto""#,
        "report_view" => r#","daemon":"d","session":"s""#,
        "list_providers"
        | "get_settings"
        | "get_plan_usage"
        | "get_startup"
        | "get_startup_script"
        | "update_settings"
        | "get_label_mapping"
        | "get_daemon_env_allowlist"
        | "dismiss_env_notice"
        | "refresh_claude_state"
        | "get_github_tokens"
        | "get_held_tokens" => r#","daemon":"d""#,
        "restart_task" => r#","daemon":"d","task":"t""#,
        "set_startup_script" => r#","daemon":"d","script":null"#,
        "set_daemon_env_allowlist" => r#","daemon":"d","names":[]"#,
        "set_label_mapping" => r#","daemon":"d","entries":[]"#,
        "set_github_tokens" => r#","daemon":"d","enabled":true"#,
        "set_github_token" => r#","daemon":"d","token":null"#,
        "get_jira_token" => r#","daemon":"d","project":"p""#,
        "set_jira_token" => r#","daemon":"d","project":"p","token":null"#,
        "create_session" => r#","daemon":"d","project":"p","location":"l","kind":"terminal""#,
        "render_prompt_template" => r#","daemon":"d","project":"p","location":"l""#,
        "end_session" | "restart_session" | "open_terminal" | "dismiss_lost_to_oom" => {
            r#","daemon":"d","session":"s""#
        }
        "rename_session" => r#","daemon":"d","session":"s","name":"n""#,
        "close_terminal" | "close_transcript" => r#","session":"s""#,
        "terminal_input" => r#","session":"s","serial":1,"data":"AA==""#,
        "terminal_resize" => r#","session":"s","cols":80,"rows":24"#,
        "add_project" => r#","daemon":"d","path":"/r""#,
        "forget_daemon" | "reconnect_daemon" => r#","daemon":"d""#,
        "forget_project" | "list_branches" | "list_issues" | "review_status" | "list_tickets"
        | "get_project_setup" | "set_project_setup" => r#","daemon":"d","project":"p""#,
        "run_setup" | "stop_setup" | "open_setup" => {
            r#","daemon":"d","project":"p","location":"p#""#
        }
        "close_setup" => r#","location":"p#""#,
        "list_changes" | "get_review" | "send_review" => {
            r#","daemon":"d","project":"p","location":"p#""#
        }
        "set_reviewed" => {
            r#","daemon":"d","project":"p","location":"p#","path":"a","reviewed":true"#
        }
        "edit_review" => {
            r#","daemon":"d","project":"p","location":"p#","edit":{"kind":"clear_sent"}"#
        }
        "file_diff" => r#","daemon":"d","project":"p","location":"p#","path":"a""#,
        "list_pr_changes" => r#","daemon":"d","project":"p","pr":1"#,
        "pr_file_diff" => r#","daemon":"d","project":"p","location":"p#","pr":1,"path":"a""#,
        "create_worktree" => r#","daemon":"d","project":"p","branch":"b","from":"new""#,
        "add_github_token" => r#","name":"n","value":"v""#,
        "replace_github_token" => r#","token":"i","value":"v""#,
        "remove_github_token" => r#","token":"i""#,
        "map_project_token" => r#","project":"remote:x/y","token":null"#,
        "update_project" => r#","project":"remote:x/y","patch":{}"#,
        "delete_project" => r#","project":"remote:x/y""#,
        "set_project_jira_token" => r#","project":"remote:x/y","token":null"#,
        "dismiss_tracker_notice" | "list_project_warnings" => r#","project":"remote:x/y""#,
        "add_project_repository" => r#","project":"remote:x/y","url":"https://x.example/r""#,
        "remove_project_repository" | "set_project_harness" => {
            r#","project":"remote:x/y","repository":"r1""#
        }
        "list_questions" => "",
        "list_children" | "list_queue" | "list_prs" => r#","coordinator":"c""#,
        "reorder_queue_task" => r#","task":"t","position":0"#,
        "run_task_first" => r#","task":"t","hold":[]"#,
        "send_task_feedback" => r#","task":"t","note":"n""#,
        "decide_task" => r#","task":"t","decision":"request_changes","heads":[],"note":"n""#,
        "cancel_queue_task"
        | "remove_task_dependency"
        | "hold_task"
        | "resume_task"
        | "clear_task_first"
        | "get_first_room"
        | "withdraw_approval"
        | "retry_merge"
        | "get_task_plan"
        | "get_task_steps" => r#","task":"t""#,
        "answer_question" => r#","request_id":"q","text":"yes""#,
        "answer_worker_proposal" => r#","proposal":"p","answer":"decline""#,
        "worker_settings" => r#","project":"remote:x/y""#,
        "get_proposal_room" => r#","proposal":"p""#,
        "revert_worker_change" => r#","change":"h1""#,
        "list_state_files" => r#","coordinator":"c""#,
        "read_state_file" => r#","coordinator":"c","path":"memory.md""#,
        "write_state_file" => r#","coordinator":"c","path":"memory.md","content":"x""#,
        "get_implementation_rules" | "get_project_flow" => r#","project":"remote:x/y""#,
        "set_implementation_rules" => r#","project":"remote:x/y","text":"x","base":"v""#,
        "dismiss_question" => r#","request_id":"q""#,
        "create_coordinator" => r#","name":"api","projects":["a"]"#,
        "set_coordinator_choices" => r#","coordinator":"c1","choices":{"model":"opus"}"#,
        "set_coordinator_auto_fix" => r#","coordinator":"c1","on":false"#,
        "set_coordinator_setting" => r#","coordinator":"c1","setting":"approval""#,
        "preview_approval" => r#","change":{"kind":"project","project":"a","required":false}"#,
        "set_task_auto_fix" => r#","task":"t","value":"off""#,
        "set_task_setting" => r#","task":"t","setting":"approval""#,
        "set_default_model" => r#","role":"worker","model":"haiku""#,
        "set_coordinator_projects" => r#","coordinator":"c","projects":["a"]"#,
        "start_coordinator_session" => r#","coordinator":"c","daemon":"d""#,
        "discard_worker_pod" | "start_worker_session" | "continue_at_last_size" => r#","unit":"u""#,
        "remove_coordinator" | "get_coordinator_runtime" | "start_coordinator" => {
            r#","coordinator":"c""#
        }
        "revoke_enrollment_token" => r#","token_id":"i""#,
        "revoke_daemon" => r#","daemon_id":"d","reason":"r""#,
        "invite_create" => r#","role":"viewer""#,
        "user_set_role" => r#","user":"u","role":"viewer""#,
        "user_remove" => r#","user":"u""#,
        "identity_unlink" => r#","provider":"github","subject":"1""#,
        "add_upstream_credential" => {
            r#","name":"n","url":"https://x.example/mcp","auth":{"header":"h"},"value":"v""#
        }
        "replace_upstream_credential" | "remove_upstream_credential" => r#","name":"n""#,
        "map_project_upstreams" => r#","project":"remote:x/y","names":[]"#,
        "add_provisioned_daemon" => {
            r#","name":"n","settings":{"kind":"kubernetes","image":"i","storage_size":"1Gi","cpu_milli":1,"memory_bytes":1}"#
        }
        "edit_provisioned_daemon" => {
            r#","daemon":"d","settings":{"kind":"kubernetes","image":"i","storage_size":"1Gi","cpu_milli":1,"memory_bytes":1}"#
        }
        "start_provisioned_daemon" | "get_start_attempt" | "replace_provisioned_daemon" => {
            r#","daemon":"d""#
        }
        "stop_provisioned_daemon" => r#","daemon":"d","confirm_sessions":[]"#,
        "remove_provisioned_daemon" => r#","daemon":"d","confirm":false"#,
        _ => "",
    };
    let text = format!(r#"{{"id":1,"type":"{kind}"{fields}}}"#);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{kind} does not parse: {e}"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use serde_json::Value;

    /// Every `type` constant the schema of `ClientRequest` names.
    fn schema_kinds() -> BTreeSet<String> {
        fn walk(value: &Value, out: &mut BTreeSet<String>) {
            match value {
                Value::Object(map) => {
                    if let Some(Value::Object(ty)) =
                        map.get("properties").and_then(|p| p.get("type"))
                    {
                        if let Some(Value::String(kind)) = ty.get("const") {
                            out.insert(kind.clone());
                        }
                        if let Some(Value::Array(kinds)) = ty.get("enum") {
                            out.extend(kinds.iter().filter_map(|k| k.as_str().map(str::to_owned)));
                        }
                    }
                    map.values().for_each(|v| walk(v, out));
                }
                Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let schema = serde_json::to_value(schemars::schema_for!(ClientRequest)).unwrap();
        let mut out = BTreeSet::new();
        walk(&schema, &mut out);
        out
    }

    /// What a viewer may do beyond reading (#1736 FR-006): follow a transcript and report its own
    /// view. The one list US2, FR-006, FR-007 and SC-002 use.
    const FOLLOW: &[&str] = &[
        "open_transcript",
        "read_permission_input",
        "close_transcript",
        "close_terminal",
        "close_setup",
        "report_view",
    ];

    #[test]
    fn only_following_a_transcript_and_reporting_a_view_are_follow() {
        let follow: BTreeSet<&str> = KINDS
            .iter()
            .copied()
            .filter(|kind| classify(&sample(kind)) == Access::Follow)
            .collect();
        assert_eq!(follow, FOLLOW.iter().copied().collect());
        for kind in [
            "open_terminal",
            "terminal_input",
            "terminal_resize",
            "open_setup",
            "get_startup_script",
            "dismiss_env_notice",
        ] {
            assert_eq!(classify(&sample(kind)), Access::Write, "{kind}");
        }
    }

    /// #1952 T014a (FR-010): no request carries a Claude credential, and a refresh is a write
    /// (operator and owner), never a read for a viewer.
    #[test]
    fn claude_state_requests_carry_no_credential_and_refresh_is_a_write() {
        // By field, not by operation name: no request of any kind has a field that names a
        // Claude credential. (`token` of the GitHub and Jira operations is not a Claude one.)
        const CREDENTIAL_FIELDS: &[&str] = &[
            "api_key",
            "api_key_file",
            "sign_in_file",
            "token_file",
            "provider_file",
            "oauth_token",
            "credential",
            "credentials",
            "secret",
            "password",
        ];
        for kind in KINDS {
            let value = serde_json::to_value(sample(kind)).unwrap();
            for key in value.as_object().unwrap().keys() {
                assert!(
                    !CREDENTIAL_FIELDS.contains(&key.as_str()) && !key.starts_with("claude_"),
                    "{kind} carries the field {key}, which would be a Claude credential"
                );
            }
        }
        let request = sample("refresh_claude_state");
        assert_eq!(classify(&request), Access::Write);
        let value = serde_json::to_value(&request).unwrap();
        let keys: BTreeSet<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, BTreeSet::from(["id", "type", "daemon"]));
    }

    #[test]
    fn kinds_match_the_schema() {
        let kinds: BTreeSet<String> = KINDS.iter().map(|k| (*k).to_owned()).collect();
        assert_eq!(kinds, schema_kinds());
    }

    #[test]
    fn every_kind_is_classified_and_only_the_session_drivers_write() {
        const READ: &[&str] = &[
            "list_state_files",
            "read_state_file",
            "get_implementation_rules",
            "ping",
            "list_daemons",
            "list_daemon_details",
            "list_sessions",
            "read_session",
            "subscribe",
            "list_providers",
            "list_branches",
            "list_issues",
            "review_status",
            "list_changes",
            "list_pr_changes",
            "file_diff",
            "pr_file_diff",
            "get_review",
            "list_tickets",
            "get_project_setup",
            "get_settings",
            "get_plan_usage",
            "get_token_use",
            "render_prompt_template",
            "get_startup",
            "get_jira_token",
            "get_label_mapping",
            "get_daemon_env_allowlist",
            "get_github_tokens",
            "get_held_tokens",
            "list_github_tokens",
            "list_upstream_credentials",
            "list_project_registry",
            "list_coordinators",
            "list_project_warnings",
            "list_questions",
            "list_children",
            "get_task_plan",
            "get_task_steps",
            "get_project_flow",
            "get_first_room",
            "list_queue",
            "list_prs",
            "list_interrupted_tasks",
            "list_provisioners",
            "list_provisioned_daemons",
            "get_coordinator_runtime",
            "worker_settings",
            "get_proposal_room",
        ];
        const SETTINGS: &[&str] = &[
            // #3247: the preview of an approval change is the owner's read.
            "preview_approval",
            "add_github_token",
            "replace_github_token",
            "remove_github_token",
            "map_project_token",
            "add_upstream_credential",
            "replace_upstream_credential",
            "remove_upstream_credential",
            "map_project_upstreams",
            "update_project",
            "delete_project",
            "add_project_repository",
            "remove_project_repository",
            "set_project_harness",
            "set_project_jira_token",
            "dismiss_tracker_notice",
            "create_enrollment_token",
            "list_enrollment_tokens",
            "revoke_enrollment_token",
            "revoke_daemon",
            "list_users",
            "invite_create",
            "user_set_role",
            "user_remove",
            "identity_unlink",
            "set_daemon_env_allowlist",
        ];
        for kind in KINDS {
            let expected = if READ.contains(kind) {
                Access::Read
            } else if FOLLOW.contains(kind) {
                Access::Follow
            } else if SETTINGS.contains(kind) {
                Access::SettingsWrite
            } else {
                Access::Write
            };
            assert_eq!(classify(&sample(kind)), expected, "{kind}");
        }
    }

    /// #2451 (FR-006, FR-012): both coordinator requests are writes, so a viewer is refused as
    /// `forbidden` before any handler runs and owner and operator pass; neither is a daemon's.
    #[test]
    fn the_coordinator_requests_are_writes_for_no_daemon() {
        for kind in [
            "create_coordinator",
            "set_coordinator_projects",
            "set_coordinator_choices",
            "set_coordinator_auto_fix",
            "set_default_model",
        ] {
            let request = sample(kind);
            assert_eq!(classify(&request), Access::Write, "{kind}");
            assert_eq!(request.body.daemon(), None, "{kind}");
        }
    }

    /// #2992 FR-010 (T004): changing a default is a write, so a viewer is refused `forbidden` before
    /// the handler; it names no daemon. Both fields are required and the role is one of two.
    #[test]
    fn default_models_are_changed_by_a_write_with_both_fields() {
        let request = sample("set_default_model");
        assert_eq!(classify(&request), Access::Write);
        assert_eq!(request.body.daemon(), None);
        for bad in [
            r#"{"id":1,"type":"set_default_model","role":"worker"}"#,
            r#"{"id":1,"type":"set_default_model","model":"opus"}"#,
            r#"{"id":1,"type":"set_default_model","role":"boss","model":"opus"}"#,
            r#"{"id":1,"type":"set_default_model","role":"worker","model":null}"#,
        ] {
            assert!(serde_json::from_str::<ClientRequest>(bad).is_err(), "{bad}");
        }
    }

    /// #2778 M3 (T037): answering and dismissing a question are writes, so a viewer is refused
    /// `forbidden`; listing them is a read. None names a daemon.
    #[test]
    fn the_question_requests_are_classified() {
        for kind in [
            "answer_question",
            "answer_worker_proposal",
            "revert_worker_change",
            "write_state_file",
            "set_implementation_rules",
            "dismiss_question",
            "reorder_queue_task",
            "cancel_queue_task",
            "remove_task_dependency",
            "hold_task",
            "set_task_auto_fix",
            "set_task_setting",
            "resume_task",
            "run_task_first",
            "clear_task_first",
            "decide_task",
            "send_task_feedback",
            "withdraw_approval",
            "retry_merge",
        ] {
            assert_eq!(classify(&sample(kind)), Access::Write, "{kind}");
            assert_eq!(sample(kind).body.daemon(), None, "{kind}");
        }
        for kind in [
            "list_questions",
            "worker_settings",
            "get_proposal_room",
            "list_state_files",
            "read_state_file",
            "get_implementation_rules",
        ] {
            assert_eq!(classify(&sample(kind)), Access::Read, "{kind}");
            assert_eq!(sample(kind).body.daemon(), None, "{kind}");
        }
    }

    /// #2460 (contracts/coordinator-api.md): starting a coordinator session and removing a
    /// coordinator are writes, reading its runtime a read; only the start names a daemon, so the
    /// socket must be allowed to drive it.
    #[test]
    fn the_coordinator_runtime_requests_are_classified() {
        let start = sample("start_coordinator_session");
        assert_eq!(classify(&start), Access::Write);
        assert_eq!(start.body.daemon(), Some("d"));
        let restart = sample("start_coordinator");
        assert_eq!(classify(&restart), Access::Write);
        assert_eq!(restart.body.daemon(), None);
        let remove = sample("remove_coordinator");
        assert_eq!(classify(&remove), Access::Write);
        assert_eq!(remove.body.daemon(), None);
        let get = sample("get_coordinator_runtime");
        assert_eq!(classify(&get), Access::Read);
        assert_eq!(get.body.daemon(), None);
    }

    /// #2915 FR-028: the requests of the contract, and no other, change a daemon; discarding a pod
    /// and starting its session are a user's writes.
    #[test]
    fn what_changes_a_daemon_is_the_list_of_the_contract() {
        const CHANGE: &[&str] = &[
            "stop_provisioned_daemon",
            "remove_provisioned_daemon",
            "replace_provisioned_daemon",
            "edit_provisioned_daemon",
            "start_provisioned_daemon",
            "forget_daemon",
            "revoke_daemon",
            "add_project",
            "forget_project",
            "create_worktree",
            "create_session",
            "start_coordinator_session",
        ];
        for kind in KINDS {
            let request = sample(kind);
            let changed = changes_daemon(&request.body);
            let daemon = matches!(changed, Some(Changes::Daemon(_)));
            assert_eq!(daemon, CHANGE.contains(kind), "{kind}");
        }
        let moved = serde_json::from_str::<ClientRequest>(
            r#"{"id":1,"type":"update_project","project":"p","patch":{"placements":[]}}"#,
        );
        assert_eq!(
            changes_daemon(&moved.unwrap().body),
            Some(Changes::Placements("p", &[]))
        );
        let named = sample("update_project");
        assert_eq!(changes_daemon(&named.body), None, "the placements stay");
        for kind in [
            "discard_worker_pod",
            "start_worker_session",
            "continue_at_last_size",
        ] {
            assert_eq!(classify(&sample(kind)), Access::Write, "{kind}");
        }
    }

    /// #2630 T005 (contracts/client-api.md): restarting a session takes what ending it takes.
    #[test]
    fn restart_session_takes_the_same_access_as_end_session() {
        assert!(
            KINDS.contains(&"restart_session"),
            "restart_session is a known request kind"
        );
        assert_eq!(
            classify(&sample("restart_session")),
            classify(&sample("end_session"))
        );
    }

    /// #2344 T002 (research R7): picking a model drives the session as effort and mode do.
    #[test]
    fn set_model_takes_the_same_write_access_as_effort_and_mode() {
        assert!(
            KINDS.contains(&"set_model"),
            "set_model is a known request kind"
        );
        for kind in ["set_effort", "set_permission_mode"] {
            assert_eq!(
                classify(&sample("set_model")),
                classify(&sample(kind)),
                "set_model needs what {kind} needs"
            );
        }
    }

    /// #3001 (contracts/client-api.md): what changes a turn or its queue is a write; the whole
    /// permission input is read by whoever follows the transcript.
    #[test]
    fn a_reader_reads_a_permission_input_and_changes_no_turn_or_queue() {
        for kind in [
            "stop_turn",
            "stop_session",
            "edit_queued",
            "remove_queued",
            "take_queued",
            "release_queue",
            "send_now",
            "interrupt_and_send",
        ] {
            assert!(KINDS.contains(&kind), "{kind} is a known request kind");
            assert_eq!(classify(&sample(kind)), Access::Write, "{kind}");
        }
        assert!(KINDS.contains(&"read_permission_input"));
        assert_eq!(classify(&sample("read_permission_input")), Access::Follow);
    }
}
