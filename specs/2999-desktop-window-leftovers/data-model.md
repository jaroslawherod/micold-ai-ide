# Data model: Remove what desktop windows left in the daemon

## Settings file

**Kept** (value, effect and key unchanged): `settings_version`, `env_include_enabled`, `env_include_script_path`,
`env_include_timeout_secs`, `default_prompt_template`, `save_terminal_history`, `issue_label_types`, `pr_status_enabled`,
`worktree_guard_enabled`, `jira_enabled`, `jira_connections`, `jira_base_urls`, `github_issues_enabled`.

**Owned by #2492, untouched**: `daemons`, `next_daemon_id`, `legacy_default_daemon`, the old `daemon` block (read once, never
written), and the refused `sandbox`, `container_name`, `image`.

**Removed** (`REMOVED_SETTINGS_KEYS`, 21):

| Group | Keys |
|---|---|
| Display, never read (FR-004) | `theme`, `reduce_motion`, `suggestion_chips`, `show_raw_events`, `folded_origins`, `filter_open`, `composer_options_open`, `dismissed_offers`, `review_single_keys`, `diff_layout`, `setup_commands` |
| Desktop notifications (FR-005) | `desktop_notifications`, `notification_kinds`, `long_task_threshold_secs` |
| Fixed (FR-006) | `scrollback_lines`, `pi_activity_component`, `tool_server_enabled`, `cross_session_access`, `default_ai_cli`, `plan_usage_enabled`, `plan_usage_warn_percent` |

The key names are those `StoredSettings` serialises; the task that adds the list checks each against a file written by the
version before the change.

**State of a removed key**: in the file, ignored → (first save) → gone. No other transition.

## Fixed values

| Constant | Value | Read by |
|---|---|---|
| `DEFAULT_SCROLLBACK_LINES` (exists) | 10 000 | every terminal start, history load |
| Pi activity component | always loaded | session start of a Pi session |
| Tool server | always bound | session start |
| Cross-session access | allowed; no parameter in the policy | `mcp/policy.rs` |
| `DEFAULT_AI_CLI` | `AiCli::ClaudeCode` | session create without an agent; reported |
| Plan usage | always read; reported `true` | status route, structured sessions |
| `PLAN_USAGE_WARN_PERCENT` | 80 | reported only |

## In view

`Views`: connection → session in view (`Option`). Set by `WindowView`, removed with the connection. A session is in view while any
connection names it. Nothing else about a connection's screen is kept.

## Sender check

- **Message**: enum (`ClientMsg`, `DaemonMsg`, `OperationResult`) and variant.
- **Sender**: file and line of an expression that builds it in product code.
- **Exception**: message and reason, both required.

## Tests

**Ported** (behaviour stays, FR-015), in `crates/micold-daemon/tests/` unless named:

- helpers `support/{conn,structured,attention}.rs`
- `connection/{busy_connection,stream_view,unread_state,framing}.rs`, `history_restart_in_run.rs`
- `sessions/{busy_session_start,daemon_lifecycle,mutation_atomicity,mutation_semantics,attention_events,attention_write_retry,shell_open_refused_reported,shell_instances}.rs`
- `structured_{lifecycle,input,effort,permission}.rs`, `one_session_per_worktree.rs`, `refused_mutations_are_logged.rs`
- `mcp/{review_edit,setup_run,env_include_restart_refresh,mcp_confirmations}.rs`
- `log_events.rs`, `log_redaction.rs`, `ai_cli_availability.rs`, `resume_failure_reported.rs`, `claude_state_start.rs`
- the parts of `settings/settings_desktop_notifications.rs` about `unread`, into `connection/unread_state.rs`
- `micold-orchestrator/tests/`: `orchestrator_route/{link_drop,streams}.rs`, `orchestrator_dial/outage.rs`, `orchestrator_resume/`

**Moved** (kept behaviour inside a file that is deleted; moved in T006 to T008, before anything goes):

| From | Case | To |
|---|---|---|
| `connection/scrollback_range.rs` | `plain_tail_*` (8 cases, read by `read_session_output`) | NEW `connection/session_history.rs` |
| `connection/frame_coalescing.rs` | `each_session_keeps_its_own_capped_history_under_a_flood` | `connection/session_history.rs` |
| `connection/pane_terminals.rs` | input and resize act on one process only; a restarted terminal streams again; sessions stay isolated | NEW `connection/terminal_input.rs` |
| `sessions/diagnostics.rs` | `the_config_section_is_served_and_a_rejected_file_is_pushed` | NEW `sessions/config_section.rs` |
| `mcp/worktree_refresh.rs` | a worktree made behind the daemon's back is found; a project that is no repository any more is emptied | NEW `mcp/worktree_discovery.rs`, calling `refresh_worktrees_and_broadcast` |
| `sessions/attention_claims.rs` | which turns, waits and refusals count (`attention_seq`), without the grant | `sessions/attention_events.rs` |
| `settings/settings_default_ai_cli.rs` | a session records its agent and keeps it across a restart | `ai_cli_availability.rs` |
| `connection/{two_viewers,reattach_snapshot}.rs` | framer cases, while the framer has the call they use | `connection/session_history.rs` |

`attach_apply.rs`, `structured_switch.rs`, `structured_single_view.rs` and `mcp/{merged_branch_check,remote_list}.rs` are read case
by case in the task that deletes them: a case whose function still has a product caller moves, the others go.

**Adjusted** (they only set a removed setting on the way; behaviour and expectations stay), in `crates/micold-daemon/tests/`:

- another trigger for the refusal they need: `mcp_audit_log.rs` (a session the caller cannot see)
- drop the cases about "off", keep the rest: `mcp_binding_spawn.rs`, `activity_pipeline.rs`, `pi_launch_wiring.rs`,
  `plan_usage_route.rs`, `mcp_cross_session.rs`, `mcp/mcp_adopt_worktree.rs`, `mcp/mcp_worktree_parent_visibility.rs`
- name the agent in the create, use another kept setting, or a `test-env` setter for the scrollback: `history_service_restart.rs`,
  `history_timing.rs`, `mcp_session_parameters.rs`, `mcp_create_session.rs`, `codex_opencode_start.rs`,
  `mcp/{mcp_depth_limit,mcp_stored_role}.rs`,
  `settings/{catalog_adoption,settings_default_prompt_template,settings_service_write_refuses_failed_read}.rs`
- with T014 (`scrollback_lines` as the example of a setting): `settings/{github_issues,jira,jira_base_url,pr_status}_setting.rs`, to
  `save_terminal_history`; `session_start.rs` (`pi_activity_component` off)
- with T016 (`LongTaskFinished`, `with_threshold`, claims): `plan_usage_structured.rs`, `sessions/{copilot,pi}_activity.rs`
- with T017 (attachment): `review_reports.rs`, `review_send.rs` (`review_pushes_on_attach`, `:698`),
  `connection/vt_color_queries.rs`, `secret_mask.rs` and core `{store_roundtrip,store_fault_isolation,workspace}.rs`
  (`foreground_by_project`); orchestrator `read_structured_events.rs` (`connect_and_attach`)
- with T018: `history_damaged.rs` (`recent_errors`; the captured warning is still asserted)
- with T019: `secret_mask.rs` (`attach_apply`)
- `micold-orchestrator/tests/orchestrator/{ws_stateless_restart,ws_session_token,ws_plan_usage}.rs`; core settings tests that name
  a removed field

**Deleted** (the behaviour goes), each only when no case in it checks something that stays; such a case is moved first:

- attachments and views: `exclusivity.rs`, `connection/{two_viewers,pane_terminals,reattach_snapshot,frame_coalescing,scrollback_range,viewed_session_memory,terminal_color_scheme}.rs`, `structured_single_view.rs`, `settings/pane_layout_store.rs`, core `pane_layout_store.rs`
- notifications: `attention_error_notice.rs`, `settings_notification_kinds.rs`, `settings/settings_long_task_threshold.rs`, `sessions/{attention_claims,session_reveal}.rs`, core `settings_long_task_threshold.rs`
- messages without a screen: `attach_apply.rs`, `run_group_{create,persist,pick}.rs`, `support/runs.rs`, `structured_switch.rs`, `mcp/{merged_branch_check,remote_list,worktree_refresh}.rs`, `sessions/diagnostics.rs`, core `runs_{integrate,summary}.rs` (what tests `parse_merge_tree_conflicts` moves with it)
- settings: `settings/{diff_layout_setting,plan_usage_setting,settings_default_ai_cli,settings_desktop_notifications}.rs`, core `settings_{scrollback,ai_cli,plan_usage}.rs`

`structured_switch.rs` also checks that a session keeps its history across a change of kind; the kind change goes, the restart
that keeps the history is checked by `structured_lifecycle.rs` and `restore_keeps_kind.rs`.
