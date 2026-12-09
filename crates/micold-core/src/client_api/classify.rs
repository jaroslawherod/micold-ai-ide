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
    "rename_session",
    "open_terminal",
    "close_terminal",
    "terminal_input",
    "terminal_resize",
    "open_transcript",
    "close_transcript",
    "send_prompt",
    "answer_permission",
    "answer_confirmation",
    "set_effort",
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
    "render_prompt_template",
    "get_startup",
    "get_startup_script",
    "set_startup_script",
    "get_daemon_env_allowlist",
    "set_daemon_env_allowlist",
    "dismiss_env_notice",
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
    "update_project",
    "delete_project",
    "create_enrollment_token",
    "list_enrollment_tokens",
    "revoke_enrollment_token",
    "revoke_daemon",
    "invite_create",
    "user_set_role",
    "user_remove",
    "identity_unlink",
    "get_held_tokens",
    "list_interrupted_tasks",
    "restart_task",
];

/// Whether `request` reads or changes.
pub fn classify(request: &ClientRequest) -> Access {
    match request.body {
        RequestBody::Ping
        | RequestBody::ListDaemons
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
        | RequestBody::GetLabelMapping { .. }
        | RequestBody::GetProjectSetup { .. } => Access::Read,
        // What a viewer may do beyond reading (#1736 FR-006): follow a transcript, close its own
        // streams, report its own view. None of them changes a session's content; a reported view
        // does mark the session read, as any focused window does (a follow-up of #1736).
        RequestBody::OpenTranscript { .. }
        | RequestBody::CloseTranscript { .. }
        | RequestBody::CloseTerminal { .. }
        | RequestBody::CloseSetup { .. }
        | RequestBody::ReportView { .. } => Access::Follow,
        // `open_terminal` reads output, but it is the stream a user drives a session through, so
        // it takes the same check as input (contracts/terminal-ws.md *Authorization*).
        RequestBody::CreateSession { .. }
        | RequestBody::EndSession { .. }
        | RequestBody::RenameSession { .. }
        | RequestBody::OpenTerminal { .. }
        | RequestBody::TerminalInput { .. }
        | RequestBody::TerminalResize { .. }
        | RequestBody::SendPrompt { .. }
        | RequestBody::AnswerPermission { .. }
        | RequestBody::AnswerConfirmation { .. }
        | RequestBody::SetEffort { .. }
        | RequestBody::SetPermissionMode { .. }
        | RequestBody::AddProject { .. }
        | RequestBody::ForgetProject { .. }
        | RequestBody::ForgetDaemon { .. }
        | RequestBody::ReconnectDaemon { .. }
        | RequestBody::DismissEnvNotice { .. }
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
        | RequestBody::RunSetup { .. }
        | RequestBody::StopSetup { .. }
        | RequestBody::OpenSetup { .. }
        | RequestBody::CreateWorktree { .. } => Access::Write,
        // The orchestrator's token store (#2126, FR-004): settings writes, Owner only.
        RequestBody::AddGithubToken { .. }
        | RequestBody::ReplaceGithubToken { .. }
        | RequestBody::RemoveGithubToken { .. }
        | RequestBody::MapProjectToken { .. }
        | RequestBody::AddUpstreamCredential { .. }
        | RequestBody::ReplaceUpstreamCredential { .. }
        | RequestBody::RemoveUpstreamCredential { .. }
        | RequestBody::MapProjectUpstreams { .. }
        | RequestBody::UpdateProject { .. }
        | RequestBody::DeleteProject { .. }
        // The orchestrator's CA (#1729, FR-019): Owner only, the list included.
        | RequestBody::CreateEnrollmentToken { .. }
        | RequestBody::ListEnrollmentTokens
        | RequestBody::RevokeEnrollmentToken { .. }
        | RequestBody::RevokeDaemon { .. }
        // The orchestrator's users (#1733, FR-012, FR-018): Owner only.
        | RequestBody::InviteCreate { .. }
        | RequestBody::UserSetRole { .. }
        | RequestBody::UserRemove { .. }
        | RequestBody::IdentityUnlink { .. }
        // The daemon-wide default decides what every session of the daemon inherits (#2175).
        | RequestBody::SetDaemonEnvAllowlist { .. } => Access::SettingsWrite,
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
        "set_effort" => r#","daemon":"d","session":"s","effort":"high""#,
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
        "end_session" | "open_terminal" => r#","daemon":"d","session":"s""#,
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

    /// One request of `kind`, read from its JSON as a client sends it.
    fn sample(kind: &str) -> ClientRequest {
        let fields = match kind {
            "read_session" | "open_transcript" => r#","daemon":"d","project":"p","session":"s""#,
            "send_prompt" => r#","daemon":"d","session":"s","text":"t""#,
            "answer_permission" => {
                r#","daemon":"d","session":"s","prompt":1,"choice":{"kind":"allow"}"#
            }
            "answer_confirmation" => r#","daemon":"d","prompt":1,"allow":true"#,
            "set_effort" => r#","daemon":"d","session":"s","effort":"high""#,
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
            "end_session" | "open_terminal" => r#","daemon":"d","session":"s""#,
            "rename_session" => r#","daemon":"d","session":"s","name":"n""#,
            "close_terminal" | "close_transcript" => r#","session":"s""#,
            "terminal_input" => r#","session":"s","serial":1,"data":"AA==""#,
            "terminal_resize" => r#","session":"s","cols":80,"rows":24"#,
            "add_project" => r#","daemon":"d","path":"/r""#,
            "forget_daemon" | "reconnect_daemon" => r#","daemon":"d""#,
            "forget_project" | "list_branches" | "list_issues" | "review_status"
            | "list_tickets" | "get_project_setup" | "set_project_setup" => {
                r#","daemon":"d","project":"p""#
            }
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
            _ => "",
        };
        let text = format!(r#"{{"id":1,"type":"{kind}"{fields}}}"#);
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{kind} does not parse: {e}"))
    }

    /// What a viewer may do beyond reading (#1736 FR-006): follow a transcript and report its own
    /// view. The one list US2, FR-006, FR-007 and SC-002 use.
    const FOLLOW: &[&str] = &[
        "open_transcript",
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

    #[test]
    fn kinds_match_the_schema() {
        let kinds: BTreeSet<String> = KINDS.iter().map(|k| (*k).to_owned()).collect();
        assert_eq!(kinds, schema_kinds());
    }

    #[test]
    fn every_kind_is_classified_and_only_the_session_drivers_write() {
        const READ: &[&str] = &[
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
            "list_interrupted_tasks",
        ];
        const SETTINGS: &[&str] = &[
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
            "create_enrollment_token",
            "list_enrollment_tokens",
            "revoke_enrollment_token",
            "revoke_daemon",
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
}
